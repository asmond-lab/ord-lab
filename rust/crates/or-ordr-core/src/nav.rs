//! 항법 (navigation) and the auxiliary roll sites that share the map's `OI` stream.
//!
//! Ported from `ordr/navigation.py`, **simulation half only**. That file also carries `CHOICES`,
//! `coverage()`, `implemented()` and `partial()`: the family status catalogue that
//! `action_audit.families()` projects into layer 1. Those are gate bookkeeping, not simulation, and
//! they belong to `audit.rs`; none of them is ported here.
//!
//! What the simulator actually calls from the Python module is `alo_roll` (`env.py:1234`, once per
//! `navi:random` action) and, through `fusion_quest.mco_timeout`, the round-24 default
//! (`timeout_default`). The rest of this module is the map's own pure rules for branches the env
//! has no action for yet (`a0ii_rider`, `royal_proc_damage`, `bounty_roll`,
//! `alchemy_ingredients`, `kc_mana_gain`); they are ported because they are map rules with no
//! label text, and each is pinned by a test against the oracle's measured output.
//!
//! # RNG
//!
//! Exactly one function draws: [`alo_roll`]. Its order is fixed by `ALo :5878-:5916`:
//!
//! 1. `Mto(1, 4)` -> `nlo`,
//! 2. `Mto(1, 3)` -> `wlo`,
//! 3. only when `nlo == 2`: `Mto(1, 3)` re-rolling `nlo` if `ev >= 2`, **else** `Mto(2, 3)`
//!    re-rolling `wlo` when `ev == 1 and wlo == 1`.
//!
//! There is no loop and no container iteration: the draws are three straight-line calls on the
//! caller-injected stream. The Python signature takes the `Mto(lo, hi)` callable so the same code
//! runs on the compat Mersenne Twister and the map LCG; this port keeps that seam
//! ([`alo_roll`] takes any `FnMut(i32, i32) -> i32`) instead of hard-coding a stream.
//!
//! # Ordering
//!
//! [`alchemy_ingredients`] is the one function whose output order is observable: Python extends a
//! list while walking `episode.recipes()` (script order) and, inside each recipe, the requirement
//! rows in file order. It therefore takes an **ordered slice**. `fusion::parse_recipes` returns a
//! `BTreeMap` keyed by ability, so a caller that passes `values()` gets ability-sorted order, not
//! script order. `episode.rs` must supply the script order when it ports `episode.recipes()`; the
//! function cannot recover it here.
//!
//! # UNKNOWN
//!
//! Nothing here touches `LUMBER_FROM`, `LUMBER_SCHEDULE_FROM` or `WISPS_TO_LUMBER`; those live in
//! the income loop (`episode.rs`). No value is guessed for them in this module.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fusion::Recipe;

/// `ALO_FAMILY`: the four `ALo` category indices and their family prefix (`:5902-:5909`:
/// `:5902` `if NLo==1 then`, `:5903` `call UPo(WLo,xLo)`).
pub const ALO_FAMILY: [(i32, &str); 4] = [(1, "UPo"), (2, "gPo"), (3, "PPo"), (4, "CPo")];

/// `KC_ROUND_MANA = (22153, 20.0, 1.5, 100.0)`:
/// `:22153` `local integer sro=20+R2I(I2R(Dk)*1.5)`, capped at 100 by `:22162` `if sro>$64 then`,
/// and applied by `:22165` `call SetUnitState(KC[Iro],UNIT_STATE_MANA,`.
pub const KC_ROUND_MANA_BASE: f64 = 20.0;
pub const KC_ROUND_MANA_PER_ROUND: f64 = 1.5;
pub const KC_ROUND_MANA_CAP: f64 = 100.0;

/// `KC_POTION_MANA = (25510, 300.0)`: the 마나포션 A0UY grant.
pub const KC_POTION_MANA: f64 = 300.0;

/// `TIMEOUT_ROUND = 24`: `mco :62207-:62222` fires when round 24 ends without a navigation.
/// The fallback is `:62207` `function mco takes integer Lco returns nothing`, and an existing
/// pick returns early at `:62208` `if DW[Lco]then`.
pub const TIMEOUT_ROUND: u32 = 24;

/// The default the round-24 timeout applies (`navi:UPo:1`, 일석이조).
pub const TIMEOUT_DEFAULT_ACTION: &str = "navi:UPo:1";

/// `A0II_RIDER = {1: (550, 300000), 2: (650, 500000)}`: `:21451-:21458`, with the level-1 pair at
/// `:21452` `call hBF(as,2,550.)` / `:21453` `call hBF(as,3,300000.)` and the level-2 pair at
/// `:21457` `call hBF(as,2,650.)` / `:21458` `call hBF(as,3,500000.)`.
pub const A0II_RIDER: [(u32, f64, f64); 2] = [(1, 550.0, 300_000.0), (2, 650.0, 500_000.0)];

/// `A0II_LV2_FINISHER = (650.0, 1200000.0)`: `:21461-:21464`, the counter reset at
/// `:21461` `call SetUnitUserData(LoadUnitHandle(KR,0,as*$1f4),0)` and the hit at
/// `:21463` `call hBF(as,3,1200000.)`.
pub const A0II_LV2_FINISHER: (f64, f64) = (650.0, 1_200_000.0);

/// `A0II_FINISHER_HITS = 3`: `SetUnitUserData` counts three normal hits before the finisher.
pub const A0II_FINISHER_HITS: u32 = 3;

/// `ROYAL_PROC_PCT = 8`: `:69683` `Mto(1,$64)<=8` for an `A0IW` carrier.
pub const ROYAL_PROC_PCT: i32 = 8;
/// `ROYAL_PROC_RADIUS = 400.0`: the radius argument in `:69689` `,0.,400.,oPo,FPo,`.
pub const ROYAL_PROC_RADIUS: f64 = 400.0;
/// `ROYAL_PROC_FLAT = 255000.0`: `:69672` `local real FPo=255000.`.
pub const ROYAL_PROC_FLAT: f64 = 255_000.0;
/// `ROYAL_PROC_SLOPE = 671052.6`: `:69678` `set FPo=255000.+671052.6*(QPo-.38)`.
pub const ROYAL_PROC_SLOPE: f64 = 671_052.6;
/// `ROYAL_PROC_BASE_CD = 0.38`: `:69677` `if QPo>.38 then`.
pub const ROYAL_PROC_BASE_CD: f64 = 0.38;

/// `BOUNTY_DENOMINATOR = 10000`: `:63858` `Mto(1,$2710)`.
pub const BOUNTY_DENOMINATOR: i32 = 10_000;
/// `BOUNTY_PITY_STEP = 8`: `:63863` `set Zp[N0o]=Zp[N0o]+8`.
pub const BOUNTY_PITY_STEP: i32 = 8;

/// `ALCHEMY_TARGET_ABILITIES`: the A0J2 cast needs `A0BA` or `A0B9` on the target:
/// `:63198` `GetUnitAbilityLevel(GetSpellTargetUnit(),$41304241)<=0`, and the same line's
/// `:63198` `GetUnitAbilityLevel(GetSpellTargetUnit(),$41304239)<=0`.
pub const ALCHEMY_TARGET_ABILITIES: [&str; 2] = ["A0BA", "A0B9"];
/// `ALCHEMY_TARGET_RAWS`: or the target is one of these two raws.
pub const ALCHEMY_TARGET_RAWS: [&str; 2] = ["h01C", "h015"];

/// `UNIQUE_DIG_USES`: `AG20..AG29` plus `AG30` (`:83311-:83321`), registered one rawcode per
/// line: `:83311` `call Kdt(12,$41473230,gxt)` through `:83321` `call Kdt(12,$41473330,gxt)`.
pub const UNIQUE_DIG_USES: [&str; 11] = [
    "AG20", "AG21", "AG22", "AG23", "AG24", "AG25", "AG26", "AG27", "AG28", "AG29", "AG30",
];

/// `UNIQUE_DIG_FAILURE = "AG20"`: the first registered rawcode is `Uyo`'s failure sentinel, not a
/// usable stack level: `:30904` `if GetSpellAbilityId()==$41473230 then` displays
/// `유니크 아이템 발굴 스택이 부족합니다.` and returns before any draw, stack spend or `hv` count.
/// The ability table writes it at level 0 (`:85701` `call SaveInteger(vN,1,0,$41473230)`), i.e. the
/// icon that is shown while `Jv == 0`.
pub const UNIQUE_DIG_FAILURE: &str = "AG20";

/// `UNIQUE_DIG_STACK_MAX = 10`: `DAo` kind 1 rejects `Jv + index > 10` (`:5463`
/// `if Jv[TAo]+MAo>10 then`), and `Uyo` spends one level per cast (:30919).
pub const UNIQUE_DIG_STACK_MAX: i64 = 10;

/// `Uyo :30911-:30916` decidability: the action exists only with a stack to spend and an entry to
/// draw. `pN` is the per-player unique pool; `Vvo(player,index,1)` swap-removes one entry per cast,
/// so the pool strictly shrinks and the empty-pool arm (`Eyo = 0` :30913) grants nothing. The
/// simulator's mask therefore reports the action unavailable instead of spending a stack for no item.
pub fn unique_dig_legal(stack: i64, pool_remaining: usize) -> bool {
    stack > 0 && pool_remaining > 0
}

/// `nN[]` `:85736-85755`: the unique item pool every player starts with, in fill order. `kN` counts
/// the ten `set nN[kN]=` lines; `:72413` copies them into `AN[player*500+i]` with size `pN`.
pub const UNIQUE_ITEM_POOL: [&str; 10] = [
    "AI00", "AI01", "AI02", "AI03", "AI16", "AI17", "AI18", "AI19", "AI20", "AI21",
];

/// One `Vvo(...,1)` draw: swap-remove `index` from the pool and return the item plus the shrunken
/// pool. `:15169` `set lvo=pN[yvo]-1`, `:15170` `set avo=AN[yvo*$1f4+wvo]`, `:15171`
/// `set AN[yvo*$1f4+wvo]=AN[yvo*$1f4+lvo]`, `:15172` `set pN[yvo]=lvo`.
/// `None` when the pool is already empty (`:30911-:30913` takes the no-reward branch).
pub fn unique_pool_take(pool: &mut Vec<String>, index: usize) -> Option<String> {
    if pool.is_empty() || index >= pool.len() {
        return None;
    }
    let taken = pool[index].clone();
    let last = pool.len() - 1;
    pool[index] = pool[last].clone();
    pool.pop();
    Some(taken)
}

// ---------------------------------------------------------------------------
// Q000 고고학자: the `hv` unique-item counter and its completion payout
// ---------------------------------------------------------------------------
//
// `hv` is a per-player integer array (`:633` `integer array hv`) counting **unique-pool item
// acquisitions**, not digs and not kills. Every one of its four writers is the unique arm of an
// item grant; the normal arms increment `jv` instead (`:56176` `set jv[pyo]=jv[pyo]+1` against
// `:56185` `set hv[pyo]=hv[pyo]+1`).
//
// The counter has one reader, Q000 (`$51303030` = ASCII Q000): `pkF` :64631-:64647 completes
// the quest when `hv` reaches two. `pkF` is one of the quest handlers `sQ` evaluates after every
// grant (`:30928` `call TriggerEvaluate(sQ)`, `:15263`, `:23244`, `:56195`), and `Gd` is bound
// to it at `:79637` `set Gd=function pkF`.

/// `ARCHAEOLOGIST_QUEST = "Q000"`: the code `opo($51303030,...)` tests at `:64634`, i.e. the
/// ASCII raw `Q000`.
pub const ARCHAEOLOGIST_QUEST: &str = "Q000";

/// `ARCHAEOLOGIST_UNIQUES = 2`: `:64637` `if hv[WkF]>=2 then`.
pub const ARCHAEOLOGIST_UNIQUES: u32 = 2;

/// `ARCHAEOLOGIST_SELECT_WISPS = 2`: `:64628` `call XEt(Player(xkF),2)`, and `XEt` spawns that
/// count of `$65303138` (`:4748` `call DUt(mEt,$65303138,GEt,rEt,REt,bj_UNIT_FACING)`); each
/// `DUt` iteration is a `CreateUnit` (`:4741` `call CreateUnit(MUt,eUt,KUt,bUt,yUt)`). The raw
/// is `e018`, the select wisp the map names at `:8471` `GetObjectName($65303138)`.
pub const ARCHAEOLOGIST_SELECT_WISPS: u32 = 2;

/// `ARCHAEOLOGIST_HELD_WISPS = 1`: `:64629` `call yEt(Player(xkF),1)`, and `yEt` spawns that
/// count of `$65304958` (`:4758` `call DUt(eEt,$65304958,TEt,KEt,bEt,bj_UNIT_FACING)`) through
/// the same `CreateUnit` loop. The raw is `e0IX`, the wisp the map pays as 1기 (one unit) at
/// `:7665`, not an item: the payout line at `:64629` is a unit spawn, so this is a held wisp.
pub const ARCHAEOLOGIST_HELD_WISPS: u32 = 1;

/// The select-wisp unit rawcode `$65303138`.
pub const SELECT_WISP_RAW: &str = "e018";

/// The held-wisp unit rawcode `$65304958`.
pub const HELD_WISP_RAW: &str = "e0IX";

/// One Q000 고고학자 payout: what `NkF` spawns (`:64627-:64630`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchaeologistPayout {
    /// `e018` units (`:64628`).
    pub select_wisps: u32,
    /// `e0IX` units (`:64629`).
    pub held_wisps: u32,
}

/// `hv` after one item grant. Only a unique-pool item counts.
///
/// The four writers are `:15254` `set hv[iyo]=hv[iyo]+1` (`myo` :15230, a story/quest item that
/// was found in the unique pool), `:23239` `set hv[Ryo]=hv[Ryo]+1` (`uyo` :23214, the
/// 꾸러미상자 box, which searches only the unique pool), `:30921` `set hv[Cyo]=hv[Cyo]+1` (`Uyo`
/// :30898, the unique-dig use) and `:56185` `set hv[pyo]=hv[pyo]+1` (`jyo` :56151, the ordinary
/// dig, in the branch that drew `Vvo(pyo,vyo,1)`). A normal-pool grant increments `jv` and must
/// not move this counter.
pub fn hv_after_grant(hv: u32, unique_pool: bool) -> u32 {
    if unique_pool {
        hv + 1
    } else {
        hv
    }
}

/// Q000 completion and payout, or `None`.
///
/// `assigned` is `aE[player]` (the quest is open) and `done` is `dA[player*3+slot]` (its slot
/// is already completed); the map's guard at `:64634`
/// `if (not aE[WkF])or(not opo($51303030,WkF,lE[WkF])) then` returns when the quest is not open or
/// its own slot no longer holds Q000, and `:64637` is the count gate.
///
/// The map completes once: `:64638` `set aE[WkF]=false` closes the quest and `:64639`
/// `set dA[WkF*3+AkF]=true` marks the slot, so a second call with the same `hv` pays nothing.
/// The only reward writes are the two spawns in `NkF`; `:64643` `call gVo(AkF+1)` is the quest
/// frame toggle (`:8645-:8647`) and moves no resource or unit.
pub fn archaeologist_payout(hv: u32, assigned: bool, done: bool) -> Option<ArchaeologistPayout> {
    if assigned && !done && hv >= ARCHAEOLOGIST_UNIQUES {
        Some(ArchaeologistPayout {
            select_wisps: ARCHAEOLOGIST_SELECT_WISPS,
            held_wisps: ARCHAEOLOGIST_HELD_WISPS,
        })
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NavError {
    #[error("alo category {0} is outside 1..=4; ALo only draws 1..4")]
    UnknownGroup(i32),
    #[error("navigation group {0:?} has no entry")]
    UnknownGroupName(String),
}

/// One `Mto(lo, hi)` draw, in the order it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AloDraw {
    pub lo: i32,
    pub hi: i32,
    pub value: i32,
}

/// Result of one `navi:random`: the resolved action and the draws that produced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AloRoll {
    pub action: String,
    pub draws: Vec<AloDraw>,
}

/// One bounty draw result (`(success, next_pity)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BountyRoll {
    /// `true` spawns `h075` and resets the pity counter.
    pub success: bool,
    pub next_pity: i32,
}

/// `navigation.alo_dispatch`: map `(nlo, wlo)` to the direct action key (`:5902-:5909`).
///
/// The family index must be 1..=4 (`ALO_FAMILY[nlo]` raises `KeyError` otherwise); the sub-choice
/// is formatted unchecked, because the script writes it straight into the key.
pub fn alo_dispatch(nlo: i32, wlo: i32) -> Result<String, NavError> {
    let family = ALO_FAMILY
        .iter()
        .find(|(index, _)| *index == nlo)
        .map(|(_, family)| *family)
        .ok_or(NavError::UnknownGroup(nlo))?;
    Ok(format!("navi:{family}:{wlo}"))
}

/// `navigation.alo_reroll_nlo`: after `Ev >= 2` (`:5891` `if Ev[xLo]>=2 then`), `:5892`
/// `set NLo=Mto(1,3)`; a result `>= 2` becomes `+1` at `:5894` `set NLo=NLo+1`.
pub fn alo_reroll_nlo(draw: i32) -> i32 {
    if draw >= 2 {
        draw + 1
    } else {
        draw
    }
}

/// `navigation.alo_roll`: the source-faithful `ALo` draw sequence (`:5878-:5916`):
/// `:5881` `local integer NLo=Mto(1,4)`, then `:5882` `local integer WLo=Mto(1,3)`.
///
/// `mto` is the caller's `Mto(lo, hi)` stream: the compat Mersenne Twister or the map LCG. Three
/// draws at most, left to right, exactly as listed in the module docs.
pub fn alo_roll<F>(mut mto: F, ev: i32) -> Result<AloRoll, NavError>
where
    F: FnMut(i32, i32) -> i32,
{
    let mut draws = Vec::with_capacity(3);
    let mut draw = |lo: i32, hi: i32| {
        let value = mto(lo, hi);
        draws.push(AloDraw { lo, hi, value });
        value
    };

    let mut nlo = draw(1, 4);
    let mut wlo = draw(1, 3);
    if nlo == 2 {
        if ev >= 2 {
            nlo = alo_reroll_nlo(draw(1, 3));
        } else if ev == 1 && wlo == 1 {
            wlo = draw(2, 3);
        }
    }
    Ok(AloRoll {
        action: alo_dispatch(nlo, wlo)?,
        draws,
    })
}

/// `navigation.kc_mana_gain`: 도움소 gains; `None` for any other kind or a missing round.
///
/// `e0ix` is `min(100, 20 + int(1.5 * round))`: the map's `R2I` truncates the product only, then
/// the integer is added to the real base. The `.5` boundary therefore truncates down.
pub fn kc_mana_gain(kind: &str, round: Option<u32>) -> Option<f64> {
    match kind {
        "potion" => Some(KC_POTION_MANA),
        "e0ix" => round.map(|round| {
            let scaled = (KC_ROUND_MANA_PER_ROUND * f64::from(round)) as i32;
            (KC_ROUND_MANA_BASE + f64::from(scaled)).min(KC_ROUND_MANA_CAP)
        }),
        _ => None,
    }
}

/// `navigation.timeout_default`: the round-24 default, or `None`.
///
/// `round_finished` is the round that just ended (`self.r`, 1-based) or `None` when no round has
/// finished; only round [`TIMEOUT_ROUND`] fires, and only when no navigation was chosen.
pub fn timeout_default(
    round_finished: Option<u32>,
    has_navigation: bool,
    active: bool,
) -> Option<&'static str> {
    if active && !has_navigation && round_finished == Some(TIMEOUT_ROUND) {
        Some(TIMEOUT_DEFAULT_ACTION)
    } else {
        None
    }
}

/// `oit :63190-:63198`: an A0J2 target must be the caster's own unit (`:63190`) carrying `A0BA`
/// (`$41304241`) or `A0B9` (`$41304239`), or be one of the two exception raws `h01C`/`h015`.
/// Ownership lives in the caller, which holds the army.
pub fn alchemy_target_legal(raw: &str, abilities: &[String]) -> bool {
    alchemy_target_legal_any(raw, abilities.iter().map(String::as_str))
}

/// [`alchemy_target_legal`] over a borrowed ability set, so a caller holding the unit's own
/// `BTreeSet<String>` does not have to clone it into a `Vec` first (the mask used to, once per unit
/// per build, for a predicate that only ever needs `A0BA`/`A0B9`).
pub fn alchemy_target_legal_any<'a>(raw: &str, abilities: impl Iterator<Item = &'a str>) -> bool {
    ALCHEMY_TARGET_RAWS.contains(&raw)
        || abilities
            .into_iter()
            .any(|have| ALCHEMY_TARGET_ABILITIES.contains(&have))
}

/// `navigation.alchemy_ingredients`: the UNIT rows of every 조합 recipe that produces `raw`.
///
/// Returns `(rawcode, count)` pairs in the oracle's order: recipes in the caller's slice order,
/// then the recipe's own requirement rows (a duplicate rawcode inside one recipe is summed at its
/// first position; duplicates across recipes stay separate, exactly like `list.extend`).
///
/// The caller must pass the recipes `episode.recipes()` keeps (usable, non-empty units, every
/// result present in `w3u`) in **script order**; see the module note.
pub fn alchemy_ingredients(raw: &str, recipes: &[&Recipe]) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    for recipe in recipes {
        if !recipe.results.iter().any(|(result, _)| result == raw) {
            continue;
        }
        let mut units: Vec<(String, i64)> = Vec::new();
        for row in &recipe.req {
            if row.kind != "UNIT" {
                continue;
            }
            match units.iter_mut().find(|(unit, _)| *unit == row.value) {
                Some((_, count)) => *count += row.count,
                None => units.push((row.value.clone(), row.count)),
            }
        }
        out.extend(units);
    }
    out
}

/// `navigation.a0ii_rider`: `(radius, damage, next_counter)` for one `h0C8` attack.
///
/// `None` when the unit has no A0II (`level == 0`). Level 1 never advances the counter; level 2
/// counts three normal hits (`:21455` `GetUnitUserData(LoadUnitHandle(KR,0,as*$1f4))<3`) and then
/// lands the finisher (`:21444-:21467`, the damage at `:21463` `call hBF(as,3,1200000.)`).
pub fn a0ii_rider(level: u32, hits_since_big: u32) -> Option<(f64, f64, u32)> {
    if level == 0 {
        return None;
    }
    if level == 1 {
        let (_, radius, damage) = A0II_RIDER[0];
        return Some((radius, damage, 0));
    }
    if hits_since_big < A0II_FINISHER_HITS {
        let (_, radius, damage) = A0II_RIDER[1];
        return Some((radius, damage, hits_since_big + 1));
    }
    Some((A0II_LV2_FINISHER.0, A0II_LV2_FINISHER.1, 0))
}

/// `navigation.royal_proc_damage`: `sPo :69672-:69682`, with the flat `:69672`
/// `local real FPo=255000.` and the slope branch `:69678` `set FPo=255000.+671052.6*(QPo-.38)`.
///
/// `min(flat + slope*(acd - 0.38) if acd > 0.38 else flat, acd*flat/0.38)`; `None` for a missing or
/// non-positive cooldown.
pub fn royal_proc_damage(attack_cooldown: Option<f64>) -> Option<f64> {
    let attack_cooldown = attack_cooldown?;
    if attack_cooldown <= 0.0 {
        return None;
    }
    let damage = if attack_cooldown > ROYAL_PROC_BASE_CD {
        ROYAL_PROC_FLAT + ROYAL_PROC_SLOPE * (attack_cooldown - ROYAL_PROC_BASE_CD)
    } else {
        ROYAL_PROC_FLAT
    };
    Some(damage.min(attack_cooldown * (ROYAL_PROC_FLAT / ROYAL_PROC_BASE_CD)))
}

/// `navigation.bounty_roll`: `(success, next_pity)` for one counted kill (`:63857-:63865`,
/// `:63857` `if vv[N0o]==2 and GetUnitAbilityLevel(x0o,$41393133)==0 then`).
pub fn bounty_roll(roll: i32, pity: i32) -> BountyRoll {
    if roll <= 1 + pity {
        BountyRoll {
            success: true,
            next_pity: 0,
        }
    } else {
        BountyRoll {
            success: false,
            next_pity: pity + BOUNTY_PITY_STEP,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fusion::Req;

    fn unit_row(raw: &str, count: i64) -> Req {
        Req {
            kind: "UNIT".to_owned(),
            value: raw.to_owned(),
            count,
            hex_literal: false,
        }
    }

    fn gold_row(count: i64) -> Req {
        Req {
            kind: "GOLD".to_owned(),
            value: "474f4c44".to_owned(),
            count,
            hex_literal: false,
        }
    }

    fn recipe(results: &[(&str, i64)], req: Vec<Req>) -> Recipe {
        Recipe {
            results: results
                .iter()
                .map(|(raw, count)| ((*raw).to_owned(), *count))
                .collect(),
            req,
        }
    }

    /// A scripted `Mto`: each call returns the next value, and the sequence is asserted empty.
    fn scripted(values: Vec<i32>) -> impl FnMut(i32, i32) -> i32 {
        let mut values = values.into_iter();
        move |_, _| {
            values
                .next()
                .expect("the oracle draws no more than the script")
        }
    }

    #[test]
    fn dispatch_follows_the_family_table() {
        assert_eq!(alo_dispatch(1, 2).unwrap(), "navi:UPo:2");
        assert_eq!(alo_dispatch(2, 1).unwrap(), "navi:gPo:1");
        assert_eq!(alo_dispatch(3, 3).unwrap(), "navi:PPo:3");
        assert_eq!(alo_dispatch(4, 3).unwrap(), "navi:CPo:3");
        assert_eq!(alo_dispatch(0, 1), Err(NavError::UnknownGroup(0)));
        assert_eq!(alo_dispatch(5, 1), Err(NavError::UnknownGroup(5)));
    }

    #[test]
    fn reroll_skips_gpo() {
        assert_eq!(alo_reroll_nlo(1), 1);
        assert_eq!(alo_reroll_nlo(2), 3);
        assert_eq!(alo_reroll_nlo(3), 4);
    }

    #[test]
    fn alo_roll_draws_in_the_map_order() {
        // nlo=4, wlo=1: nlo is not 2, so no re-roll.
        let roll = alo_roll(scripted(vec![4, 1]), 0).unwrap();
        assert_eq!(roll.action, "navi:CPo:1");
        assert_eq!(
            roll.draws,
            vec![
                AloDraw {
                    lo: 1,
                    hi: 4,
                    value: 4
                },
                AloDraw {
                    lo: 1,
                    hi: 3,
                    value: 1
                },
            ]
        );

        // ev >= 2 re-rolls nlo on Mto(1,3); 2 -> 3 skips gPo.
        let roll = alo_roll(scripted(vec![2, 2, 2]), 2).unwrap();
        assert_eq!(roll.action, "navi:PPo:2");
        assert_eq!(roll.draws.len(), 3);
        assert_eq!(
            roll.draws[2],
            AloDraw {
                lo: 1,
                hi: 3,
                value: 2
            }
        );

        // ev == 1 and wlo == 1 re-rolls wlo on Mto(2,3) instead.
        let roll = alo_roll(scripted(vec![2, 1, 3]), 1).unwrap();
        assert_eq!(roll.action, "navi:gPo:3");
        assert_eq!(
            roll.draws[2],
            AloDraw {
                lo: 2,
                hi: 3,
                value: 3
            }
        );

        // ev == 1 but wlo != 1: no third draw.
        let roll = alo_roll(scripted(vec![2, 2]), 1).unwrap();
        assert_eq!(roll.action, "navi:gPo:2");
        assert_eq!(roll.draws.len(), 2);
    }

    #[test]
    fn an_out_of_range_draw_is_the_oracle_keyerror() {
        assert_eq!(
            alo_roll(scripted(vec![5, 1]), 0),
            Err(NavError::UnknownGroup(5))
        );
    }

    #[test]
    fn kc_mana_gain_matches_the_map() {
        assert_eq!(kc_mana_gain("potion", None), Some(300.0));
        assert_eq!(kc_mana_gain("e0ix", Some(1)), Some(21.0));
        assert_eq!(kc_mana_gain("e0ix", Some(3)), Some(24.0));
        assert_eq!(kc_mana_gain("e0ix", Some(5)), Some(27.0));
        assert_eq!(kc_mana_gain("e0ix", Some(100)), Some(100.0));
        assert_eq!(kc_mana_gain("e0ix", None), None);
        assert_eq!(kc_mana_gain("other", Some(3)), None);
    }

    #[test]
    fn the_round_twenty_four_default() {
        assert_eq!(
            timeout_default(Some(24), false, true),
            Some(TIMEOUT_DEFAULT_ACTION)
        );
        assert_eq!(timeout_default(Some(24), true, true), None);
        assert_eq!(timeout_default(Some(25), false, true), None);
        assert_eq!(timeout_default(Some(24), false, false), None);
        assert_eq!(timeout_default(None, false, true), None);
    }

    #[test]
    fn a0ii_rider_cycles_the_finisher() {
        assert_eq!(a0ii_rider(0, 0), None);
        assert_eq!(a0ii_rider(1, 0), Some((550.0, 300_000.0, 0)));
        assert_eq!(a0ii_rider(2, 0), Some((650.0, 500_000.0, 1)));
        assert_eq!(a0ii_rider(2, 3), Some((650.0, 1_200_000.0, 0)));
        assert_eq!(a0ii_rider(2, 4), Some((650.0, 1_200_000.0, 0)));
    }

    #[test]
    fn royal_proc_damage_matches_the_measured_values() {
        assert_eq!(royal_proc_damage(None), None);
        assert_eq!(royal_proc_damage(Some(0.0)), None);
        assert_eq!(royal_proc_damage(Some(0.2)), Some(134_210.526_315_789_5));
        assert_eq!(royal_proc_damage(Some(0.38)), Some(255_000.0));
        assert_eq!(royal_proc_damage(Some(0.5)), Some(335_526.312));
        assert_eq!(royal_proc_damage(Some(1.0)), Some(671_052.612));
    }

    #[test]
    fn bounty_pity_matches_the_map() {
        assert_eq!(
            bounty_roll(1, 0),
            BountyRoll {
                success: true,
                next_pity: 0
            }
        );
        assert_eq!(
            bounty_roll(2, 0),
            BountyRoll {
                success: false,
                next_pity: 8
            }
        );
        assert_eq!(
            bounty_roll(9, 8),
            BountyRoll {
                success: true,
                next_pity: 0
            }
        );
        assert_eq!(
            bounty_roll(10, 8),
            BountyRoll {
                success: false,
                next_pity: 16
            }
        );
    }

    #[test]
    fn hv_counts_unique_pool_grants_only() {
        // The unique arm of every grant increments `hv`; the normal arm increments `jv` instead.
        assert_eq!(hv_after_grant(0, false), 0);
        assert_eq!(hv_after_grant(0, true), 1);
        assert_eq!(hv_after_grant(1, true), 2);
        assert_eq!(hv_after_grant(2, false), 2);
    }

    #[test]
    fn the_archaeologist_pays_at_two_uniques_and_only_once() {
        let payout = ArchaeologistPayout {
            select_wisps: 2,
            held_wisps: 1,
        };
        // `:64637` `if hv[WkF]>=2 then` is the only threshold.
        assert_eq!(archaeologist_payout(0, true, false), None);
        assert_eq!(archaeologist_payout(1, true, false), None);
        assert_eq!(archaeologist_payout(2, true, false), Some(payout));
        assert_eq!(archaeologist_payout(3, true, false), Some(payout));
        // `:64634` refuses when the quest is closed or its slot no longer holds Q000.
        assert_eq!(archaeologist_payout(2, false, false), None);
        // `:64638`/`:64639` close and mark the quest, so the run pays once.
        assert_eq!(archaeologist_payout(2, true, true), None);
    }

    #[test]
    fn alchemy_ingredients_walk_recipe_order() {
        let recipes = [
            recipe(&[("h00M", 1)], vec![unit_row("h009", 2), gold_row(5000)]),
            recipe(
                &[("h00M", 1)],
                vec![unit_row("h00A", 1), unit_row("h009", 3)],
            ),
            recipe(&[("h001", 1)], vec![unit_row("hZZZ", 1)]),
            recipe(
                &[("h00M", 1)],
                vec![unit_row("h00B", 1), gold_row(1), unit_row("h00A", 2)],
            ),
        ];
        let refs: Vec<&Recipe> = recipes.iter().collect();
        assert_eq!(
            alchemy_ingredients("h00M", &refs),
            vec![
                ("h009".to_owned(), 2),
                ("h00A".to_owned(), 1),
                ("h009".to_owned(), 3),
                ("h00B".to_owned(), 1),
                ("h00A".to_owned(), 2),
            ]
        );
        assert!(alchemy_ingredients("hZZY", &refs).is_empty());
    }
}
