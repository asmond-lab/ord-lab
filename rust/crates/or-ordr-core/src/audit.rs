//! The citation verifier: run every rule's citations against the recovered script.
//!
//! This is the mechanism that keeps requirement (1) alive through the rewrite. A rule with no
//! citations, a stale line number, or a snippet the line no longer contains is a failure.

use serde::{Deserialize, Serialize};

use crate::cite::CitedRule;

/// One rule's audit outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditFinding {
    pub rule: String,
    pub ok: bool,
    pub detail: String,
}

/// The full audit result.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditReport {
    pub findings: Vec<AuditFinding>,
}

impl AuditReport {
    pub fn is_clean(&self) -> bool {
        self.findings.iter().all(|finding| finding.ok)
    }

    pub fn failures(&self) -> usize {
        self.findings.iter().filter(|finding| !finding.ok).count()
    }

    pub fn len(&self) -> usize {
        self.findings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.findings.is_empty()
    }
}

/// Verify each rule and collect one finding per rule.
pub fn audit_rules(rules: &[CitedRule], script: &str) -> AuditReport {
    let findings = rules
        .iter()
        .map(|rule| match rule.verify(script) {
            Ok(()) => AuditFinding {
                rule: rule.text.clone(),
                ok: true,
                detail: format!("{} citation(s) verified", rule.cites.len()),
            },
            Err(error) => AuditFinding {
                rule: rule.text.clone(),
                ok: false,
                detail: error.to_string(),
            },
        })
        .collect();
    AuditReport { findings }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cite::Cite;

    const SCRIPT: &str = "\
function Mto takes integer gto,integer Zto returns integer
set OI=ModuloInteger($10dcd*OI+1,$7fffffff)
endfunction
";

    #[test]
    fn audit_reports_both_clean_and_stale_rules() {
        let good = CitedRule::new(
            "shared-OI step",
            vec![Cite::new(
                "war3map-recovered.j",
                2,
                "set OI=ModuloInteger($10dcd*OI+1,$7fffffff)",
            )],
        );
        let stale = CitedRule::new(
            "stale rule",
            vec![Cite::new("war3map-recovered.j", 2, "set OI=-1")],
        );

        let report = audit_rules(&[good, stale], SCRIPT);
        assert_eq!(report.len(), 2);
        assert!(!report.is_clean());
        assert_eq!(report.failures(), 1);
        assert!(report.findings[0].ok);
        assert!(!report.findings[1].ok);
    }
}

// ---------------------------------------------------------------------------------------------
// Fidelity gate (step 43/44 port of `ordr/eval_preflight.py` + `ordr/action_audit.py`)
// ---------------------------------------------------------------------------------------------
//
// The citation verifier above keeps requirement (1) alive per rule. This second half answers a
// different question: which action families are modelled well enough that training or evaluation
// at a stage is honest. The authority is the 65-family catalog below, ported from
// `ordr/action_audit.families()`, with the four audited status changes recorded in each `reason`.
//
// The gate is fail-closed. A family blocks unless it is `Full`, or `EngineApprox` with engine-
// external evidence registered in `docs/engine-external-evidence.md`, or `Partial` whose whole
// split remainder is isekai-tagged while the run is in `Mode::Off`. No flag, environment variable
// or argument skips it, and `require_eval_ready` is meant to be the first statement of every
// promotion / training-trigger function.

use std::collections::HashSet;
use std::fmt;

use crate::episode::Difficulty;

/// The registered engine-external evidence, embedded at compile time.
///
/// R1 of [`engine_approx_evidenced`] checks every catalog URL against exactly this text; a doc edit
/// changes the gate on the next build instead of letting the catalog drift from its evidence.
pub const EVIDENCE_DOC: &str = include_str!("../../../../docs/engine-external-evidence.md");

/// Number of action families the catalog must hold.
pub const FAMILY_COUNT: usize = 65;

/// What the audit says about one action family.
///
/// `full` requires the source effect, conditions, follow-ups and timing to be modelled.
/// `engine-approx` means every map-data part is modelled and only pure engine runtime behaviour
/// (target acquisition, pathing, order timing) remains, evidenced outside the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Fidelity {
    Full,
    Partial,
    EngineApprox,
    Alias,
}

/// One engine-external statement: where it comes from, its verbatim quote, and the residual it
/// covers. The quote and residual are not decoration - R1/R2 bind the family to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineExternal {
    pub url: String,
    pub quote: String,
    pub residual: String,
}

/// One action family and its fidelity verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Family {
    pub id: &'static str,
    pub fidelity: Fidelity,
    /// Why the verdict is what it is, with the map line citations that earned it.
    pub reason: String,
    /// What is still unmodelled. For `EngineApprox` these are the leaves of the engine-external
    /// residuals: R2 refuses the family unless each one is covered by a registered residual.
    pub remaining_unmodelled: Vec<String>,
    pub engine_external: Vec<EngineExternal>,
    /// Recorded census label: every remaining item of this family is isekai-tagged. The gate does
    /// NOT read this flag - it re-derives scope with the string filter in [`is_isekai_only`], so a
    /// stale label cannot widen what the gate lets through.
    pub isekai_only: bool,
}

/// The 이세계 (isekai) mode toggle. `Off` scopes isekai-tagged residuals away; `Isekai` keeps them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mode {
    /// dx is false: the 이세계 blocks (:5173-:5181, `set dx=true` :5180) never run.
    #[default]
    Off,
    /// dx is true: every isekai-tagged residual is in scope.
    Isekai,
}

/// Why the gate refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateError {
    /// The catalog itself is not evaluable (wrong size or duplicate ids). This is an error, not a
    /// pass: an unreadable gate must never look ready.
    CatalogNotEvaluable { detail: &'static str },
    /// At least one family is not full at `difficulty` / `mode`.
    FamiliesNotReady {
        difficulty: Difficulty,
        mode: Mode,
        gaps: Vec<&'static str>,
    },
}

impl GateError {
    /// The blocking family ids, empty for a catalog error.
    pub fn gaps(&self) -> &[&'static str] {
        match self {
            Self::FamiliesNotReady { gaps, .. } => gaps,
            Self::CatalogNotEvaluable { .. } => &[],
        }
    }
}

impl fmt::Display for GateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CatalogNotEvaluable { detail } => write!(f, "catalog is not evaluable: {detail}"),
            Self::FamiliesNotReady {
                difficulty,
                mode,
                gaps,
            } => write!(
                f,
                "{} action families not full at {:?} (mode {:?}): {}",
                gaps.len(),
                difficulty,
                mode,
                gaps.join(", ")
            ),
        }
    }
}

impl std::error::Error for GateError {}

struct Spec {
    id: &'static str,
    fidelity: Fidelity,
    reason: &'static str,
    remaining: &'static [&'static str],
    engine_external: &'static [(&'static str, &'static str, &'static str)],
    isekai_only: bool,
}

const SPECS: &[Spec] = &[
    Spec {
        id: "advance",
        // FOUNDATION 2026-11-15: demoted from EngineApprox. "every map-data part is modelled" was
        // false: hero attributes (w3u + script writes) are map data the lane model never reads.
        fidelity: Fidelity::Partial,
        reason: "The env round advance. Map clocks: spawn tick set Tk=35 :28078 / l0o :58286 / :58329; round-start TriggerRegisterTimerEvent(Rk,.5,true) :16553. Step38 wait advances cast clock. Step42: attack order ID 851983 cited (jassdoc; ordr/orders.py); ua1r from war3map.w3u used in lane range helpers. Step43 claimed every map-data part is modelled and the only residual is pure engine runtime; FOUNDATION 2026-11-15 found the hero attribute/XP map data unread; checkpoint 11 modelled the hero attribute/XP state, the map's war3mapMisc constants and the reachable scripted XP flows, and the first residual lists what is still open, so the family stays Partial. The map never orders lane combat - of the 571 Issue*Order sites (docs/engine-external-evidence.md Step43) the 21 attack + 1 attackonce calls sit in ability/summon handlers and no lane-combat handler reacts to GetIssuedOrderId() (:6050/:6053), so lane attacks are left to engine acquisition: there is no map order left to transcribe. The env models that acquisition as nearest line row within the attacker's ua1r measured from its station (hits instant); it never reads uacq and never chases. DROPPED residual (Step43): 'wave ua1r/ua1b/ua1c absent' is not a gap of this family - waves are never Attackers (round_spawns -> (hp, armor, speed, raw) -> LineRow([hp, armor, speed, pos, boss]) and LineRow carries no attack data), the lane loop iterates ctx.army only, _tick has no enemy-damage path, and all 97 player-pool units carry Avul with uhpm=10, so wave attack data cannot change any modelled number. WEAPON BLOCK RESOLVED (FOUNDATION 2026-11-17): the `w3u` data defect Step43 recorded is answered in a policy run instead of being carried as a sentinel. `unit::BASE_WEAPON_ROWS` holds the 16 base rows extracted from CASC 3.0.1.24371 `Units/UnitWeapons.slk` (base -> `_Balance/Custom_V0` -> `_Balance/Custom_V1`, later layer wins; `hrif` damage 16, `cool1` 1.5, dice 2, sides 4, `rangeN1` 400, acquire 600; `hbla` `rangeN1` '-' = no weapon), and `episode::EpisodeState::make_unit` resolves an absent `ua1b`/`ua1r`/`ua1d`/`ua1s`/`ua1c` through the unit's `w3u` parent for the autonomous profile (`WeaponPolicy::ParentChain`): `h011` (parent `hrif`, recipe A01P) fights at its own 400 damage over the parent's 400 range and its own 0.55 cooldown, `h05P` (VE/kU) takes 16 damage, 400 range and 4 sides, and the 173 rows that omit `ua1c` while their parent is armed take the parent's `cool1` (episode::tests::the_unit_weapon_fields_follow_the_profile, unit::tests::defaults_follow_python_truthiness). Measured on the real table, the parent chain resolves every field for all 1,408 `w3u` rows with 0 sentinels (358 map, 197 parent, 853 weaponless parent: unit::tests::the_real_table_resolves_every_weapon_field_through_its_parent). `compat` keeps `UA1B_MISSING`/`UA1R_MISSING` (episode.missing_weapon_fields()), so the golden replay is bit-identical. Both engine_external entries are registered in docs/engine-external-evidence.md (Step43 acquire-range block): the jassdoc SetUnitAcquireRange quote and the World Editor Acquisition Range quote. Both were re-fetched HTTP 200 from this host 2026-11-10; the helper page is version-silent and documents the World Editor, not a patch. **Checkpoint 49 (2026-11-17): the spell layer's own acquisition answered, the lane's did not.** `Caps::dummy_acquire` prices a **script dummy's** acquisition from Warsmash `CUnit.autoAcquireAttackTargets`/`AutoAttackTargetFinderEnum` (`engine-external:auto-acquire`), and `Caps::army_kill` gives an army body a death (`KillUnit` of it removes the unit before the next tick's attacks). Neither touches this family's residuals: the env's lane acquisition still picks the nearest line unit within `ua1r` from a station with no `uacq` term and no chase (the two engine_external entries below stand unchanged), and the hero/proc/H-row items are env, hero and map-data work no handler can reach. The army's death route is a new modelled fact of this family and moves no residual.",
        remaining: &[
            "hero model partial (FOUNDATION 2026-11-17 re-read; blocks lane combat, not only traits). Modelled in `autonomous`: `w3u` STR/AGI/INT start, gain and `upra` with the parent `UnitBalance.slk` fallback (`MapData::hero_stats`), levels on the map's cumulative `NeedHeroXP` thresholds (`war3mapMisc.txt`, `misc::GameplayConstants`), the primary attribute times `StrAttackBonus` (800) and AGI times `AgiAttackSpeedBonus` (0.01) in the lane and story hits, and every scripted XP flow the port reaches: `CQF` :8192-:8218 (incl. the `tC` seaking hit :8203-:8206), `AIF` :5394-:5411, the `AA` tail of the eight `UO` bodies and `fwt` :52192-:52195, the `C5o`/`HUt` group grants :7717/:14635, `p0o`'s `h0o` :63866/:53501, `W2F`/`a2F` :29420/:65197, `TWF` :28641-:28642 and the re-create copies (env::handler_tests::cqf_arms_the_aa_tail_and_the_uo_bodies_pay_the_pc_hero, env::handler_tests::lane_deaths_in_a_round_feed_the_group_hero). Engine semantics are evidenced (FOUNDATION checkpoint 14-C, Warsmash `CAbilityHero`): `SetHeroXP` only raises, and the level event fires once per level crossed, which `AIF`'s `<2` guards make equal to a stepwise gain (env::handler_tests::a_multi_level_gain_matches_the_stepwise_aif_and_set_hero_xp_never_lowers). FOUNDATION checkpoint 18: hero life/mana pools follow Warsmash `CAbilityHero.recalculateAllStats` with the map's `war3mapMisc.txt` bonuses (`StrHitPointBonus`/`StrRegenBonus`/`IntManaBonus` 0, `IntRegenBonus` 0.08) and the spell layer reads `GetHeroStr`/`GetHeroAgi`/`GetHeroInt`/`GetHeroLevel` (without bonuses) from the hero model. Two former items are CLOSED and dropped here. (1) `cO[gv[p]]` membership: `xWo` (:77014-:77022) adds a unit exactly when it carries `A07O` and `IsUnitType(u,UNIT_TYPE_HERO)` (for `Player(0)`, `tWo<4`), and the only other writes are the four re-create `GroupAddUnit`s (:13153, :37955, :53973, :76880), which is what `EpisodeState::hero_xp_group` applies - pinned by episode::tests::the_hero_group_is_xwos_a07o_hero_rule_plus_the_recreate_adds; the hero test itself is the CASC-verified `upro` proxy the `navi:gPo:1` entry records. (2) the hero-spell formulas are no longer a separate gap: `GetHeroStatBJ` is a Blizzard.j function (vendor/Blizzard.j :6931-:6941) over `GetHeroStr/Agi/Int`, so a formula runs wherever its body dispatches; the 43 script functions that read it at 60 sites are outside the dispatch set only through the bodies the `trait` and `story_portal` entries count (e.g. :6576 `ArF`, :8719 `CpF`, :68789 `rpF`), which this family does not re-count. **Checkpoint 50 (2026-11-17, the `advance` batch) closed (a) and (c) and cut (b) to its last piece.** (a) The four XP paths are read. `QhF`'s tail (`:25335` `set WJ[GetPlayerId(lJF)]=WJ[GetPlayerId(lJF)]+2`, `:25337` `set AJ[GetPlayerId(lJF)]=AJ[GetPlayerId(lJF)]+1`) is `EpisodeState::hero_vegapunk_summon`, and the p0o branch now pays `h0o`'s own `1+WJ[p]` (`:53501` `call AddHeroXP(GetEnumUnit(),1+WJ[GetPlayerId(GetOwningPlayer(GetEnumUnit()))],true)`) instead of a constant 1, so a Vegapunk summons raises the per-kill group XP from 1 to 3 (env::handler_tests::the_vegapunk_tail_raises_the_per_kill_group_xp). `Mgo`'s `ForGroup(cO[gv[Ygo]],dl)` (`:20722`; `dl` is `ego` `:79403` -> `:50826` `call AddHeroXP(GetEnumUnit(),$fa,true)`) is `Mission::group_xp` 250, paid by `pay_mission_reward` and only on 모리아's ticket (env::handler_tests::the_moria_ticket_pays_the_group_two_hundred_and_fifty). The `Teo` copy is the 니카 `ET02` body's capture (`:28743-:28751`: `GetHeroStatBJ` and `GetHeroXP(Leo)` into `Geo`/`reo`/`Reo`/`Xeo`, once) and restore (`:28832-:28835`, `SetHeroXP` `/` `ModifyHeroStat ... SET` on the unit the recipe created), carried as `EpisodeState::teo_capture`/`teo_restore_into` and run by `fuse_recipe` under a policy profile only (env::handler_tests::the_nika_fusion_restores_the_captured_hero_snapshot). `Cqt` (`:8764-:8785`) is closed as **unreachable**, not modelled: its gate is `if GetUnitAbilityLevel(FirstOfGroup(vI),$41304239)>0 and Dk<8 then` (`:8771`), and `A0423` occurs in no object row (0 occurrences in `war3map.w3u`/`w3a`/`w3t`/`w3h`/`wts`) and is written by no `UnitAddAbility` site - the five script sites are four reads and the sell registration `call Kdt(12,$41304239,mWt)` (`:83546`) - so the condition cannot hold and the `AA+1` it would bank never runs. (b) The hidden-target raid now reads each target's object-data rawcode (`hidden::HIDDEN_RAWS`: `n00E`/`n00F`/`n00G`/`o02N`/`n002`/`n00C`/`o02Q` and the destructables `B004`/`B005`/`B008`), applies the map's attack-type x defence-type row per raider (`MapData::type_multiplier` over the raider's `ua1t` and the target's `udty`) and reduces with the map's `DefenseArmor` 0.02 under a policy run (`armor_multiplier_with`; `compat` keeps the stock 0.06), and its DPS is `episode::unit_dps_with(..., ParentChain)` instead of the compat sentinel; the story hit's own DPS reads the same policy (`EpisodeState::weapon_policy`), so one army cannot fight at two weapon readings in one state (env::handler_tests::a_hidden_raid_is_typed_and_reduces_at_the_maps_armor_constant). The two proc sites whose map call site names its attack type are typed through `proc_amount_typed`: the `A0II` rider is `ATTACK_TYPE_NORMAL`/`DAMAGE_TYPE_UNIVERSAL` at `CPF` (`:8190` `call aVo(LoadUnitHandle(KR,0,as*$1f4+3),GetEnumUnit(),LoadReal(YR,0,as*$1f4+3),1.,1.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)`) and the royal `A0IW` proc is `ATTACK_TYPE_CHAOS`/`DAMAGE_TYPE_UNIVERSAL` at `sPo` (`:69689`). A proc row whose call site states no damage type keeps the fail-closed armour reduction. What (b) still leaves: the 72 `SKILL_ROWS` proc rows carry only their `DAMAGE_TYPE_*`, no `ATTACK_TYPE_*`, because the embedded table records none and a value+radius walk over the script does not resolve them - the damage is often an expression (e.g. `I2R(LoadInteger(RR,0,...))*550000.`), and where a literal does match several call sites disagree on the type - so those rows keep the 1.0 factor rather than a guessed one; and a destructable target (`B004`/`B005`/`B008`) has no `udty` row in `w3u` (its armour type lives in `war3map.w3b`, which the port does not read), so its factor is 1.0. (c) CLOSED, with the count corrected: 70 `H`-rows split 50 `hrif` / 10 `hfoo` / 10 `Hvwd`, and **60** (not 46) carry no `ustr`/`uagi`/`uint` - 48 `hrif` rows write only the three gains (`ustp`/`uagp`/`uinp`: one 0.85 and two 0.21) and 12 write neither. The base rows those 60 inherit carry `-` in all six attribute columns and `Primary` `_` in CASC 3.0.1.24371 `Units/UnitBalance.slk`, and `unit::BASE_HERO_ROWS` now states all 16 parents row by row (the 15 non-hero ones as 0/0/0 with no primary) instead of leaving the reading to an absent-row fallback, so a `hrif`/`hfoo` child starts 0/0/0 with the map's own gains and the map's own `upra` as primary (episode::tests::the_hero_rows_split_into_the_attr_carrying_and_the_parent_zeros). **Review (checkpoint 50): `uacq`.** The engine acquires at the unit's `uacq` and walks it when `uacq > ua1r` (`engine-external:jassdoc-acquire-range`, `engine-external:helper-uniteditor`), while the env's lane model still picks the nearest row inside `ua1r` from a station. Measured on the map: of the 1,408 `w3u` rows, 853 carry no weapon at all (`rangeN1` `-` through the parent, so no acquisition to model), 318 have `uacq == ua1r`, 134 have `uacq > ua1r` (the walk case) and 103 have `uacq < ua1r`; of the 435 armed rows in the player pool, 318 are equal, 87 are in the walk case and 30 below range. The map's own line units `h001`-`h009` write both fields to 420, so the wave lane's own bodies never exercise the walk. The walk is not modelled because the lane model has no per-attacker position to walk from (an army body attacks from its station and has no track), which is the same reason `Caps::dummy_acquire` answers only a script dummy's acquisition; the residual therefore stays recorded, now with its size.",
            "acquisition is a separate uacq-driven engine step from attack range: the engine selects targets by uacq and walks the unit when uacq > ua1r; the env selects the nearest line unit within ua1r from the unit's station, with no uacq term and no chase",
            "ua1r is a cap inside the acquisition radius rather than the engagement radius: the env applies ua1r alone and never reads uacq (ordr.orders.MAP_ACQUIRE_RANGE_FIELD), so retarget cadence and the uacq > ua1r walk-to-target branch stay unmodelled",
        ],
        engine_external: &[
            (
                "https://github.com/lep/jassdoc/blob/master/common.j",
                "Sets a unit's acquire range.  This is the value that a unit uses to choose targets to engage with. Note that this is not the attack range.  When acquisition range is greater than attack range, the unit will attempt to move towards acquired targets, and then attack.",
                "acquisition is a separate uacq-driven engine step from attack range: the engine selects targets by uacq and walks the unit when uacq > ua1r; the env selects the nearest line unit within ua1r from the unit's station, with no uacq term and no chase",
            ),
            (
                "https://world-editor-tutorials.thehelper.net/uniteditor.php",
                "Combat - Acquisition Range (Real) The range at which a unit/building/hero will automatically look for targets, and move or attack the target as necessary. Note that the attacking range of a unit/building/hero can never be greater than its acquisition range (see Unit Editor field \"Combat - Attack x - Range\").",
                "ua1r is a cap inside the acquisition radius rather than the engagement radius: the env applies ua1r alone and never reads uacq (ordr.orders.MAP_ACQUIRE_RANGE_FIELD), so retarget cadence and the uacq > ua1r walk-to-target branch stay unmodelled",
            ),
        ],
        isekai_only: false,
    },
    Spec {
        id: "berry_shop",
        fidelity: Fidelity::Partial,
        reason: "베리 shop (UI label 베리). The catalog rows and both decision rules live in `berry.rs` as the single source (`title_row`/`buy_skin`/`claim_title`); `env.rs` only parses the token. Skin spend TDo :28427-:28450: cost `Xto(id)=dE[id][1]` (:28417-:28418), reject `gE[p]<cost` (:28438), spend (:28441), unlock `Dlo` :28392-:28396. Title purchase aDo :35332-:35382 kind 1: reject (:35363), spend (:35368); kind 0 needs the clear count and kind 2 is never purchasable, as the UI states (:15811-:15833). Catalog: skins 20-26 50/50/50/100/100/100/150 (:84696-:84702), berry titles 39/40/42 30/100/500 (:84791-:84794). Earns wired: search xjF :22743-:22744 (`berry::search_gain`, autonomous) and clear k9o :56384-:56391 (`berry::clear_gain` on the won terminal transition, `lp` = difficulty, `qp==0` and three-slot personal-mission bonuses). The clear payout now reads the map's own `qp` snapshot (`EpisodeState::qp`, written at :62332 when round 65 ends) instead of the live line. The two remaining earn triggers are modelled and startable (FOUNDATION 2026-11-15 reason fix: the older text said they could not be started, which contradicted the remaining list below): 포네그리프 needs `jj` (`iEt` :7695, 7 shared missions :7732) plus a unit in the glyph region (`xao` :77108-:77160), run by `env::parse_glyph` and `env::finish_glyph_channel`; 원피스 is `o9F` :62547-:62595, the `A0KQ` effect of `h075`, and `h075` is created only by the bounty roll (:63858-:63860), which the env counts (`EpisodeState::bounties`) and turns into an `h075` body (`episode::spawn_bounty_chest`) that `env::open_treasure_box` opens. The third `o9F` branch (:62547-:62595) sets `q5o=3` and appends three points to `AE`/`pE` (:62582-:62584); `env::open_treasure_box` pushes them via `treasures.push_rect` (env.rs:1275), `hidden::treasure_walk` consumes them, and the 14th find runs `lOF` :58663 (2 lumber per connected player :58683, `AA` +1 :58690) - modelled, so it is no longer listed as a residual (it was previously listed with an out-of-episode tag although its own text said it changes numbers). The One Piece payout (:62562-:62574) is modelled in `env::open_treasure_box` and `EpisodeState::apply_one_piece_auras` (pinned by berry::the_one_piece_reward_is_the_whole_zero_transition and env::handler_tests::the_fourteenth_search_pays_the_treasure_hunter_lumber). `cet`/`oIo` compares the runtime `GetPlayerName` (:9145) with a hardcoded name table (:85582-:85679), so no account tier exists in a run - and all five gated ids are kind 2, so the gate cannot change a purchase.",
        remaining: &[
            "out-of-episode (:8280-:8293 gate, :9145 name source, :85582-:85679 literal table, :84789/:84813-:84819 kind 2, :35344/:35360/:35380 purchase branches; pinned by test berry::the_cet_tier_cannot_change_a_purchase): registered-account tier cet :8280-:8293 / oIo :8263-:8279 is UNMODELABLE, not approximated: AO[p] is GetPlayerName(Player(p)) :9145, and oIo compares it by exact string with the compile-time literal name/tier table the map writes at :85582-:85679; there is no save code, name hash or game cache behind it, so no simulator run has a tier. The gate cannot widen the shop: all five ids it guards are dE[id][3]=2 (:84789 for id 41, :84813-:84819 for 46-49), and aDo has purchase branches only for kind 0 (:35344) and kind 1 (:35360), with no kind-2 branch before :35380, so a kind-2 title spends nothing whether or not cet passes. Only the title equip path Qao :15656 and the VIP skin unlock Uao :9514-:9516 read the tier",
            "out-of-episode (:6082-:6092 the treasure-locator sweep only reads `AE`/`pE` and writes `WE[]` = `AddSpecialEffectLoc` with the `war3mapImported/Etc Quest To Me.mdx` model, a client-side special effect; the only other `WE[]` accesses are the destroy/re-add pair at :22784-:22795, and the loop ends on one `DisplayTimedTextToForce` notice - no numeric write of any kind; pinned by berry::the_ritual_payout_is_the_only_observable_effect): the 포네그리프 ritual is implemented end to end - `berry::ponegryph_admit` (:77108-:77160 check order), `ponegryph_duration` (:77152 50 s with a decoder, :77155 150 s without), `ponegryph_payout` (:6071-:6077 one berry per connected player under the `Pp` gate at :6069), `ponegryph_unlocked_after` (:6109 `jj` is spent on success), the region entry `ei` :81332 gated in `env::parse_glyph`, and the death abort `vao` :73979-:73998",
            "out-of-episode (:51359 slot restore, :51352 save-code gate, :51269/:51307 POINT parse, :28398-:28412 splitter; pinned by test berry::save_code_and_point_boxes_have_no_input_path): save-code load :51359 / POINT boxes :51269/:51307: the simulator has no save-code, account or reward-box path, so `berry::save_code_berries`/`point_box_berries` have no call site",
            "out-of-episode (:35344/:35360/:35380 the `aDo` grant arms; :84789/:84813-:84819 the `dE` kind column; :16190-:16209 the `klo` frame refresh; pinned by berry::the_klo_frame_refresh_is_ui_only): the `Dlo` unlock :28392-:28396 IS modelled, and `klo` touches only the buyer's own frames - `e7t` :6920-:6922 is `BlzFrameSetText`, `b7t` :6933-:6935 is `BlzFrameSetVisible`, the branch bodies `gKF`/`RKF` (:16186-:16188, :16176-:16178) are the same two calls, and the loop sits under `if GetLocalPlayer()==Player(plo)` (:16194), so no shared state changes",
            "out-of-episode (:84689-:84695 `set ft[0]=$41304a58`, :25438-:25454 `MkF`, :28420-:28426 `cSF`, :28392-:28396 `Dlo`; pinned by berry::every_unit_add_ability_raw_is_defined_except_the_seventh_wing_slot and berry::the_cet_tier_cannot_change_a_purchase): `MkF` (:25449) is a real `UnitAddAbility`+`UnitMakeAbilityPermanent` grant, reached from a skin purchase through `cSF` -> `QU`=`Filter(rd=QnF)` (:85683, :79638) -> `MkF` (:25470), so the rule is modelled as the map's own grant slot rather than as presentation. `ft[0..6]` (:84689-:84695) is the seven-slot wing ladder matching `oo[0..6]`=20..26 (:84682-:84688): the six rows the map defines are `AId1` derivatives whose only data field is `Idef@1=0` (the same `AId1`/`Idef` reading already accepted for `A0OV` in `navi:gPo:1`) and whose names in `war3map.wts` are 흰색날개/검은색날개/파란색날개/물날개/불날개 and 프리미엄오라, i.e. zero-magnitude item-defense attachments. `ft[5]`=`$4158595a`=`AXYZ` (:84694) is defined in no object file, and a sweep of all 476 `UnitAddAbility` call sites in the script finds it is the ONLY one whose raw is absent from both `war3map.w3a` and `war3map.w3u` - the grant has no ability data to apply, so it cannot move an armor, damage, HP or timer value the episode reads. The remaining skin effect is therefore the berry spend and the ownership flag, both modelled (`berry::buy_skin`, `env::berry_shop`)",
        ],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "buy_h06f",
        fidelity: Fidelity::Full,
        reason: "Eoo :10747-:10763 (registration: the h06F sold-unit callback is `txt=function Eoo` :80576): ShowUnit+KillUnit consume the token; Mto(1,$64)>25 pays Mto(10,50) with a 75% chance (:10753-:10754), else Mto(3,5) (:10758). cheap_gamble draws randint(1,100)>25 then the matching range, so the branch and both intervals are identical. w3u h06F: ugol=10 (CHEAP_COST) and usrg=11 (CHEAP_RESTOCK); there is no usma, so the engine default of one item in stock is what the model encodes as CHEAP stock 1, and the env refills one per usrg of GAME time across rounds (:2257-:2259), which is the engine rule the map relies on rather than a rule the map states.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "buy_h0al",
        fidelity: Fidelity::Full,
        reason: "VMt :31061-:31070 (registration Kdt(13,$6830414c,fst) :83084, fst=VMt :80575): ShowUnit+KillUnit consume the token and PLAYER_STATE_RESOURCE_FOOD_USED +1 (:31067), announced as 특성포인트 1 획득 (:31066). The env spends one stock and one H0AL_COST of gold and adds one trait point, which is exactly FOOD_USED as a counter.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "buy_h0aw",
        // Step47 2026-11-17: Full. The one residual (`A0YZ`'s cast handler) is modelled as
        // `isekai_reroll:<uid>`; the purchase itself never carried a gap.
        fidelity: Fidelity::Full,
        reason: "wnF :75119-:75161 (registration Kdt(13,$48304157,sxt) :83228, sxt=wnF :80581): ShowUnit+KillUnit consume the ticket, Hx[p]-1 (:75132), iE[p]+1 (:75133); KnF=15 (:75128) plus Bx[p] when pv==2 (:75134-:75136). `Mto(1,$64)>KnF` (:75137) is the FAILURE branch: pv==1 and Mto(1,2)==1 -> oO[Mto(0,41)] + A0YE (:75138-:75140, 카지노), else $68303647 h06G (:75143); a pv==2 failure adds 15 to Bx (:75147-:75148). Otherwise SUCCESS: cE+1, Bx=0, wv[Mto(0,13)] + A0YZ + holdposition (:75152-:75156). Step36 audit correction: the earlier text had the success/failure labels swapped. H0AW requires R00P (w3u ureq) which only the rp[2] 이세계 block researches (:5176-:5179), so in the autonomous profile buy_h0aw now carries the isekai gate and runs the same body as isekai_gamble (ep.isekai_draw on the shared OI); compat keeps its legacy body for the fixtures. H0AW_GOLD 3500 / H0AW_WOOD 5 are w3u ugol/ulum. Step47 2026-11-17: the residual is closed. The `A0YZ` granted on the success branch (:75155) has its cast handler `RCF` :25858-:25895 (`Kdt(12,$4130595a,TWt)` :83557, `set TWt=function RCF` :80715) modelled as `isekai_reroll:<uid>` in the `reroll` family: the carrier is consumed, one 행운의 토큰 `h06G` is spent unless 리스크헷지 (`pv==2`, :25869-:25871), and `wv[Mto(0,13)]` is redrawn until it differs from the carrier's own raw (:25887-:25890), with no `A0YZ` on the result. The shop row is the other half of the family and it is map data: `war3map.w3u H0AW usma=16` (stock max) and `usrg=3600` (an hour of game time, out of reach of a run by the same arithmetic the `h0AX` row records: 41 rounds x 30 s), which is what `EpisodeState::grant_h0aw_tickets` carries - `Hx` is the stock the native is handed, plus the 카지노 `+1` of `IUt` :4645-:4649.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "buy_h0ax",
        fidelity: Fidelity::Full,
        reason: "Same OCF :22425-:22469 handler as h0AX, because h062 registers the sold-unit callback per item on the same function Wxt (:80584, :83276). The env routes it through shop_h062.roll_h0ax, whose three branches mirror OCF: SHIP_ROLL Mto(1,$3e8)<=10 -> $68303630, UV_ROLL Mto(1,$64)<=50 -> uv[Mto(1,9)], else TO_UNITS[Mto(0,12)]. Cost 100 is w3u h0AX ugol and the refund 30 is the +30 at :22435.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "buy_h0az",
        fidelity: Fidelity::Full,
        reason: "Loo :65574-:65585 (registration Kdt(13,$4830415a,oxt) :83086, oxt=Loo :80577): ShowUnit+UnitApplyTimedLife consume the token; Mto(1,$64)>30 -> Mto($1f4,$1194) gold (:19746-:19747) i.e. 70% for 500..4500, else Mto($12c,$190) i.e. 300..400 when the roll is 30 or under (:19753); the running total Vp[p] accumulates the WIN ONLY (:19758) and graduation fires at `Vp[Uoo]>=$88b8` = 35000 (:19760), which is what HIGH_CAP encodes. w3u H0AZ ugol=500 usma=7 usrg=9 match HIGH_COST/HIGH_STOCK/HIGH_RESTOCK. The env resets the restock clock when stock hits HIGH_STOCK (:1522-:1523) and clears graduated when the cap is reached (:1533-:1534), matching `set Vs[Uoo]=CreateUnit(...,$68303843,...)` shop replacement.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "buy_rare",
        fidelity: Fidelity::Full,
        reason: "JnF :17589-:17611 (registration Kdt(13,$48304230,Fxt) :83087, Fxt=JnF :80578): ShowUnit+UnitApplyTimedLife consume the token; Mto(1,$64)<=99 -> PlaceRandomUnit(nU) and, unless the result is $68303558 (h05X), UnitAddAbility($41305945 = A0YE); else PlaceRandomUnit(kU). Both branches IssueImmediateOrder holdposition and announce over ALL players. Model matches: rare_pick_branch draws randint(1,100)<=99, picks from pool nU else kU, and env stamps A0YE only on the nU branch when raw != h05X.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "buy_supply",
        fidelity: Fidelity::Full,
        reason: "OCF :22425-:22469 line-matched (registration Kdt(13,$68304158,Wxt) :83276, Wxt=OCF :80584): ShowUnit+KillUnit consume the token; PLAYER_STATE_RESOURCE_GOLD +30 (:22435) is the refund; three branches Mto(1,$3e8)<=10 -> $68303630 h060 (:22436), Mto(1,$64)<=50 -> uv[Mto(1,9)] (:22446), else tO[Mto(0,12)] (:22456); the 1-in-1000 branch announces separately (:22440) and the join announces again (:22466) - both present in source. w3u h0AX supplies ugol=100, usma=2, usrg=3600; usrg is out of scope by arithmetic (3600s >> 41 rounds x 30s), not by omission. Step37: the uv branch adds A0TJ when Ao[p] else A07Y (:22453-:22456); the autonomous env stamps A07Y (Ao false, env._stamp_commons) and the warehouse move those abilities enable is the separate warehouse family.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "buy_wood",
        fidelity: Fidelity::Full,
        reason: "qMt :65504-:65515 (registration Kdt(13,$6830414b,qst) :83083, qst=qMt :80574): ShowUnit+KillUnit consume the token, LUMBER +1 (:65511), w[BMt]-1 stock decrement (:65512). The earlier note citing Loo was WRONG: Loo is the GOLD gamble registered on $4830415a (:83086 oxt=Loo), and it only GRANTS wood stock on graduation (`set w[Uoo]=w[Uoo]+5` :19767 then `AddUnitToStock(Vs[$6830414b],w[Uoo],7)`), which is what WOOD_BUY_STOCK=5 and the max 7 encode. w3u h0AK: ugol=10000 (the shop charges it), usma=7.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "dig",
        fidelity: Fidelity::Full,
        reason: "jyo :56151-:56205 (registration Xxt=jyo :80606): the A0G0 stack guard returns early (:56157-:56161); vyo=Mto(1,$64) (:56164); the stack ability is decremented and re-added (:56165-:56167); the pool choice is `(vyo<=90 and WN[pyo]>0)or pN[pyo]==0` (:56168), i.e. NORMAL when the roll is 90 or under and the normal pool is non-empty, OR unconditionally when the unique pool is empty - which is exactly `(roll<=DIG_NORMAL_PCT and normal) or not unique` in dig_item; the index is Mto(0,pool-1) and Vvo(p,idx,0/1) picks it (:56171-:56184); jv/hv count normal and unique draws (:56176, :56183); Gvo then applies the item effect (:56194). The env decrements dig_stack, draws through dig_item and applies apply_item_effect. The jv/hv counters are not carried and are not read by any other rule.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "exchange:A0BV",
        fidelity: Fidelity::EngineApprox,
        reason: "exchange A0BV (kco, 유니크 아이템 발굴) :83328-:83329: A0BV tip 유니크 아이템 발굴 (anam 환전소_유니크아이템발굴): kco :56989-:57006 spends 6 콤푸 then DAo(p,1,1) Jv unique dig stack (cap 10) and SetPlayerAbilityAvailable false (one-time). Step38 game clock (ordr/game_clock.py, autonomous profile, event step mode): the Kdt(12) handler runs at SPELL_EFFECT (gdt :53120 on EVENT_PLAYER_UNIT_SPELL_EFFECT :85466), i.e. order + w3a acas + caster w3u ucpt (base SLK values where the map does not override, engine-external); acdn starts at the effect and gates the mask ('cooldown'); a move/stop order before the effect cancels it; 'wait' advances the clock to the next landing/cooldown end. A0BV is ANcl-based on the shop h0BU (ucpt 0): acdn 0.2 s applied; base ANcl Cast1 0 and DataB1 0 = no target, so aran 700 never applies; amcs base 0. UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "exchange:A0CI",
        fidelity: Fidelity::EngineApprox,
        reason: "exchange A0CI (Vio) :83323-:83327: cost/roll/grant modelled; native has no phase gate, so the env allows it in any phase when the mask does. Step38 game clock (ordr/game_clock.py, autonomous profile, event step mode): the Kdt(12) handler runs at SPELL_EFFECT (gdt :53120 on EVENT_PLAYER_UNIT_SPELL_EFFECT :85466), i.e. order + w3a acas + caster w3u ucpt (base SLK values where the map does not override, engine-external); acdn starts at the effect and gates the mask ('cooldown'); a move/stop order before the effect cancels it; 'wait' advances the clock to the next landing/cooldown end. A0CI is ANcl-based on the shop h0BU (ucpt 0): acdn 0.2 s applied; base ANcl Cast1 0 and DataB1 (target type) 0 = no target, so aran 700 never applies; amcs base 0. UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "exchange:A0DB",
        fidelity: Fidelity::EngineApprox,
        reason: "exchange A0DB (Eco) :83323-:83327: cost/roll/grant modelled; native has no phase gate, so the env allows it in any phase when the mask does. Step38 game clock (ordr/game_clock.py, autonomous profile, event step mode): the Kdt(12) handler runs at SPELL_EFFECT (gdt :53120 on EVENT_PLAYER_UNIT_SPELL_EFFECT :85466), i.e. order + w3a acas + caster w3u ucpt (base SLK values where the map does not override, engine-external); acdn starts at the effect and gates the mask ('cooldown'); a move/stop order before the effect cancels it; 'wait' advances the clock to the next landing/cooldown end. A0DB is ANcl-based on the shop h0BU (ucpt 0): acdn 0.2 s applied; base ANcl Cast1 0 and DataB1 (target type) 0 = no target, so aran 700 never applies; amcs base 0. UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "exchange:A0EZ",
        fidelity: Fidelity::EngineApprox,
        reason: "exchange A0EZ (ico) :83323-:83327: cost/roll/grant modelled; native has no phase gate, so the env allows it in any phase when the mask does. Step38 game clock (ordr/game_clock.py, autonomous profile, event step mode): the Kdt(12) handler runs at SPELL_EFFECT (gdt :53120 on EVENT_PLAYER_UNIT_SPELL_EFFECT :85466), i.e. order + w3a acas + caster w3u ucpt (base SLK values where the map does not override, engine-external); acdn starts at the effect and gates the mask ('cooldown'); a move/stop order before the effect cancels it; 'wait' advances the clock to the next landing/cooldown end. A0EZ is ANcl-based on the shop h0BU (ucpt 0): acdn 0.2 s applied; base ANcl Cast1 0 and DataB1 (target type) 0 = no target, so aran 700 never applies; amcs base 0. UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "exchange:A0IY",
        fidelity: Fidelity::EngineApprox,
        reason: "exchange A0IY (pco) :83323-:83327: cost/roll/grant modelled; native has no phase gate, so the env allows it in any phase when the mask does. Step38 game clock (ordr/game_clock.py, autonomous profile, event step mode): the Kdt(12) handler runs at SPELL_EFFECT (gdt :53120 on EVENT_PLAYER_UNIT_SPELL_EFFECT :85466), i.e. order + w3a acas + caster w3u ucpt (base SLK values where the map does not override, engine-external); acdn starts at the effect and gates the mask ('cooldown'); a move/stop order before the effect cancels it; 'wait' advances the clock to the next landing/cooldown end. A0IY is ANcl-based on the shop h0BU (ucpt 0): acdn 0.2 s applied; base ANcl Cast1 0 and DataB1 (target type) 0 = no target, so aran 700 never applies; amcs base 0. UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "exchange:A0JR",
        fidelity: Fidelity::EngineApprox,
        reason: "exchange A0JR (qio) :83323-:83327: cost/roll/grant modelled; native has no phase gate, so the env allows it in any phase when the mask does. Step38 game clock (ordr/game_clock.py, autonomous profile, event step mode): the Kdt(12) handler runs at SPELL_EFFECT (gdt :53120 on EVENT_PLAYER_UNIT_SPELL_EFFECT :85466), i.e. order + w3a acas + caster w3u ucpt (base SLK values where the map does not override, engine-external); acdn starts at the effect and gates the mask ('cooldown'); a move/stop order before the effect cancels it; 'wait' advances the clock to the next landing/cooldown end. A0JR is ANcl-based on the shop h0BU (ucpt 0): acdn 0.2 s applied; base ANcl Cast1 0 and DataB1 (target type) 0 = no target, so aran 700 never applies; amcs base 0. UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "exchange:A0MA",
        fidelity: Fidelity::EngineApprox,
        reason: "exchange A0MA (sco, 랜덤유닛) :83328-:83329: A0MA tip 랜덤유닛 (anam 환전소_랜덤유닛): sco :69835-:69862 spends 20 콤푸 then wv[Mto(0,13)]+A0YZ(리롤) and h06G 행운의 토큰; PPo :5625 disables unless dx :5637 (이세계). Step38 game clock (ordr/game_clock.py, autonomous profile, event step mode): the Kdt(12) handler runs at SPELL_EFFECT (gdt :53120 on EVENT_PLAYER_UNIT_SPELL_EFFECT :85466), i.e. order + w3a acas + caster w3u ucpt (base SLK values where the map does not override, engine-external); acdn starts at the effect and gates the mask ('cooldown'); a move/stop order before the effect cancels it; 'wait' advances the clock to the next landing/cooldown end. A0MA is ANcl-based on the shop h0BU (ucpt 0): acdn 0.2 s applied; base ANcl Cast1 0 and DataB1 0 = no target, so aran 700 never applies; amcs base 0. UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "fuse",
        // Step47 2026-11-17: Partial -> EngineApprox. Both residuals are closed on evidence (PICK
        // is modelled; the 14 RDUN rows are board data nothing can evaluate) and what is left is
        // the engine cast timeline `fuse_recipe` already carries.
        fidelity: Fidelity::EngineApprox,
        reason: "Source name = 조합 (combination recipe; map tip atp1=\"|cff1e90ff조합|cffffcc00(Z)|r\" on A011). Action key remains fuse:<ability> (not item-fusion). ITEM requirement type = 조합 아이템 held-flag (AI00/AI01/AI02), not \"ITEM x3\" / item fusion. MODELED = UNIT/GOLD/WOOD/CHCT/IFCT/ITEM plus display-only UPUN and the two pass-checks KING (fails only when vv[p]>0, 패왕의길) and UBAN (fails only under an active ban table). IFCT (Step33) is a lumber requirement with a per-player inflation: tk[1]=cxo :38611-:38619 rejects when wj+Lv[p] exceeds lumber, tk[2]=WNo :32092-:32097 spends wj+Lv[p] and adds Pv[p]=5 (:57282) to Lv; the env tracks Lv as res[ifct_lv], which the player sees on the recipe board (:63557). Step35: SKPT (tk[1]=yxo :78725-:78732 rejects when wj > FOOD_USED; tk[2]=SNo :27487-:27491 spends it; bound :80538-:80539/:82961-:82970) and RMAX (tk[1]=Txo :29163-:29171 rejects when Dk > wj; tk[2]=kNo :56662 empty; bound :80546-:80547/:83001-:83010) are evaluated by the autonomous env against the observed trait points and round (ep.gated_recipes: A18P needs/spends 4 trait points, A1A6 only until round 40). Step38 item 3: 조합 아이템 / ITEM tk (tk[1]=rxo :69224 via nst :80540; ulo :69218; tk[2]=vNo :73840 -> Blo :73825 / bvo :73821) is modelled as per-player item_flags: grant via evo :15227 / dig :56192 / myo, check via IF.check, spend via IF.spend (Gvo effect stays). The three 조합 carriers A011 ([제한] 마르코 via Tro/Kdt spell), ET02 (태양의신/nika et chat→Teo), ET07 (세계의가희/u-ta et chat→PUF) are in gated_recipes; ET02 also needs Nv!=0 (Teo :28756) set by A186 WxF :32674 or A0DE nmo :62058, and Teo :28787 sets Nv=2 after 조합. TEST (ITEM x2) and SPEC/GREN remain board-only. 조합 is exposed as fuse:<ability> (API key kept); blocked recipes are excluded from the legal mask rather than silently allowed. Step47 2026-11-17, the two 이세계 residuals re-read and closed: (1) PICK x6 is MODELLED - all six rows carry `sk=$41383030` = `A800`, the `war3map.w3a` tag whose `acat` reads \"이세계 도박시 |cffff000015% 확률|r로 획득\", so `Zxo` :34938-:34948 asks whether the cast target is an 이세계 draw unit; `fusion::the_six_pick_rows_gate_on_the_isekai_tag_a800` pins the value on the rows and `env::tests::pick_recipes_refuse_without_an_owned_a800_target` pins the refusal, and the targets are exactly the 14 `A800` carriers. The `A801` value (`acat` \"희귀 위습 사용시 |cffff00001% 확률|r로 획득\") belongs to the nine `SPEC` rows, which is why the two tags must not be swapped. (2) RDUN x14 is NOT a gap: the recipes are keyed `IS01`..`IS14`, and not one is a `war3map.w3a` ability, a literal `set pI=` value (all 82 literal sites decode to IM/IF/TR/YY/ET/SY keys), or a `tk` trigger kind (no `SaveTriggerHandle(tk,1,$5244554e)` or `tk,2`), so no map path can evaluate them - `l0t` :4332-:4355 is the only caller of `OBo`/`SBo`/`iBo` and it reads its key from `pI`. Their only other occurrence is the recipe-board tooltip `:63699`, and their results are the 14 `A800` units the `PICK` rows consume. `fusion::rdun_recipes_are_board_rows_nothing_can_evaluate` pins all of that, so `usable()` excludes them because they cannot be cast, not because the port gave up on them. The engine cast timeline is the only thing left, the same one `fuse_recipe` carries.",
        remaining: &[
            "engine cast timeline: `MapData::recipe_cast_times` reads `acas@1` for all 267 recipe abilities (150 declare it - 146 at 0.06 s and 4 at 10.0 s - while 117 declare none), but the env's `fuse:` action has no clock to hold a cast open and applies the recipe instantaneously, so every declared casting time is uncharged.",
        ],
        engine_external: &[(
            "https://world-editor-tutorials.thehelper.net/cat_usersubmit.php?view=48088 (raw data Cast1)",
            "\"Stats- Casting Time\" time what is waited before ability is activated.",
            "engine cast timeline: `MapData::recipe_cast_times` reads `acas@1` for all 267 recipe abilities (150 declare it - 146 at 0.06 s and 4 at 10.0 s - while 117 declare none), but the env's `fuse:` action has no clock to hold a cast open and applies the recipe instantaneously, so every declared casting time is uncharged.",
        )],
        isekai_only: false,
    },
    Spec {
        id: "fuse_recipe",
        fidelity: Fidelity::EngineApprox,
        reason: "fuse_recipe = 조합 recipes (map tip 조합(Z); not item-fusion). 267 recipes parse from the `call SaveBoolean(ok,$<ability>,1,true)` heads starting at :39007; the consumers are `lBo` :4219-4243, `OBo` :4244-4266, `Qdo` :4267-4291, `SBo` :4292-4302, `kdo` :4303-4326, `iBo` :4327-4331 and `l0t` :4332-4355 (the earlier citation ':45245 onward' was wrong; :45245 is a requirement row inside SP01). UNIT/GOLD/WOOD/CHCT/IFCT are modelled: GOLD `Uxo`/`INo`, WOOD `dxo`/`RNo`, UNIT `axo`/`iNo`, CHCT `Cxo`/`oNo` and IFCT `cxo`/`WNo` with the per-player inflation `Lv`+=`Pv`=5 (:57282, bound :82991-:83000); KING/UBAN are pass-checks (`fusion::PASS_CHECKS`, applied in `usable`); the mco round-24 항법 default is modelled by `env._advance_end` through `fusion_quest.mco_timeout` (o0o :62238-:62242 -> mco :62207-:62221 -> pPo :5679); the 25 hex-`fj` GOLD rows are parsed by `fusion.rs`. Step46 engine-approx (2026-11-10): (1) the gated path is WIRED - `MapData::gated_recipes` is built via `fusion::is_gated_recipe` (the five rows A011, A18P, A1A6, ET02, ET07), `env::available_fuses` extends with `fusion::available_gated` when `control_mode == \"policy\"`, and `fuse_one`/`on_fusion` search the gated list, re-check `gated_castable`, spend `traits` and `item_flags`, and write `nv_after_fusion` (`:28756`; tests `env::tests::policy_offers_and_spends_a_gated_recipe`, `env::tests::gated_recipes_are_the_oracle_five`); (2) PICK is WIRED - `fusion::CONDITIONAL_CHECKS` holds it, and `pick_target_available` is enforced in `executable_with` and in the `ActionKind::Fuse` dispatch: a PICK recipe is legal only while an owned unit carries `A800` (`Zxo` :34938-:34948; the six PICK abilities are `w3u` abilities of six RDUN-result units, A0QG h06T, A19S h073, A19T h071, A19U h06X, A19V h09K, A19W h06U; test `env::tests::pick_recipes_refuse_without_an_owned_a800_target`); (3) timing is decoded and exposed: `fusion::cast_time`/`recipe_cast_times` read `acas@1` from `war3map.w3a`, and of the 267 recipe abilities 150 declare it (146 at 0.06 s, 4 at 10.0 s) while 117 declare none, so no blanket 0.0 constant is correct; `MapData::recipe_cast_times` is pinned by `episode::tests::recipe_cast_times_match_the_measured_acas_distribution`, and the only remaining item is the engine cast timeline registered in Step46 (the ability's `Cast1` casting time is a wait before it activates), so the family is engine-approx. The 14 RDUN recipes are excluded consistently: they have no `w3u` carrier and no `tk` filter (the 14 `call SaveInteger(qj,Hj,dj,$5244554e)` rows at :48388-:48570 plus the board display at :63699 are the only sites).",
        remaining: &[
            "engine cast timeline: `MapData::recipe_cast_times` reads `acas@1` for all 267 recipe abilities (150 declare it - 146 at 0.06 s and 4 at 10.0 s - while 117 declare none), but the env's `fuse:` action has no clock to hold a cast open and applies the recipe instantaneously, so every declared casting time is uncharged.",
        ],
        engine_external: &[(
            "https://world-editor-tutorials.thehelper.net/cat_usersubmit.php?view=48088 (raw data Cast1)",
            "\"Stats- Casting Time\" time what is waited before ability is activated.",
            "engine cast timeline: `MapData::recipe_cast_times` reads `acas@1` for all 267 recipe abilities (150 declare it - 146 at 0.06 s and 4 at 10.0 s - while 117 declare none), but the env's `fuse:` action has no clock to hold a cast open and applies the recipe instantaneously, so every declared casting time is uncharged.",
        )],
        isekai_only: false,
    },
    Spec {
        id: "gamble",
        fidelity: Fidelity::Full,
        reason: "The bare `gamble` key is the policy-facing alias for the h06B handler dnF :49507, the same body documented under gamble_h06B: 15% fail, 2% h060, 50% uv[Mto(1,9)], else PlaceRandomUnit. The env routes both names through ep.gamble_pick, so they cannot diverge. w3u h06B ugol=200 ulum=1.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "gamble_h069",
        fidelity: Fidelity::Full,
        reason: "mnF :61110-:61136 (registration Qxt=mnF :80579): ShowUnit+KillUnit consume the token, CE[p]+1 (:61121); Mto(1,$64)<=55 sends $68303048 (h00H) and ADDS $41303947 (A09G, the sell ability) (:61122-:61125), else $68303130 (h010) with holdposition (:61129-:61130). absalom_gamble draws randint(1,100)<=55 -> h00H else h010, matching both rawcodes and the threshold. w3u h069 ugol=500 ulum=1 match ABSALOM_GOLD/WOOD.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "gamble_h06B",
        fidelity: Fidelity::Full,
        reason: "dnF :49507-:49560 (registration xxt=dnF :80582): ShowUnit+KillUnit consume the token, PE[p]+1 (:49516), then Mto(1,$64)<=15 FAIL (LE[p]+1 and a TriggerEvaluate(pQ), :49517-:49526), then Mto(1,$64)<=2 -> CreateUnit($68303630) = h060 (GE[p]+1, :49527-:49541), then Mto(1,$64)<=50 -> uv[Mto(1,9)] with holdposition (:49542-:49550), else PlaceRandomUnit. gamble_pick draws 15 / 2 / 50 in that order and falls through to pool UU. w3u h06B ugol=200 ulum=1 usma=99 match GAMBLE_GOLD/WOOD.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "gamble_h06C",
        fidelity: Fidelity::Full,
        reason: "ICF :15600-:15640 (registration Nxt=ICF :80583): rE[p]+1 (:15612); `if pv[qnF]==3` grants an item charge (:15613-:15614) and otherwise runs Mto(1,$64)<=30 FAIL then Mto(1,$3e8)<=45 ship then PlaceRandomUnit(JU). mid_gamble draws 30 then 45-of-1000 in that order and falls through to pool JU. w3u h06C ugol=1000 ulum=2 match MID_GOLD/WOOD.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "gamble_h06D",
        fidelity: Fidelity::Full,
        reason: "YnF :33784-:33852 (registration Ixt=YnF :80580): EE[p]+1 (:33798); Mto(1,$64)<=30 FAIL pays $68303647 and, when pv==2, ALSO LUMBER +1 (:33804-:33808); `pv!=1 and Mto(1,$64)<=4` pays $68303558 (h05X, :33822); `if pv[GnF]==1 then XnF=0` (:33842) else XnF stays 50, then EU when Mto(1,$64)<=XnF else CU. highunit_gamble_branch_mto implements exactly that order. w3u h06D ugol=2000 ulum=4 match HIGHU_GOLD/WOOD.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "hidden",
        fidelity: Fidelity::EngineApprox,
        reason: "히든미션. iEt :7686-:7696 prints the unlock and :7695 `set jj=true` when the shared-mission counter reaches 7 (:7732). Targets: creep1 1단계 크립 듀공 (n00E :19046), creep2 파파구 (:73613), creep3 슈슈 (:10076), seaking/bell/door/… Reachable only by air (umvt fly / A1BE). Track cited-air: air DPS raids while ground stays on lane. Under the autonomous profile the raid is charged the cited straight-line air travel from the player-0 start rect (`hidden::hidden_raid_seconds` over `hidden::HIDDEN_SPAWNS`); compat charges no travel, so its golden replay stays byte-identical. Eight of the ten `HIDDEN_TARGETS` lives are asserted equal to `war3map.w3u` `uhpm` at their rawcodes (`n00E` 360000, `n00F` 1000000, `n00G` 1200000, `o02N` 36000000, `o01N` 6500000, `n002` 255150, `n00C` 140000000, `o02R` 33700000) by `pathing::hidden_target_life_matches_the_map_object_data`. FOUNDATION 2026-11-15: the map half is implemented end to end - `UO` is `EpisodeState::shared_missions` (7 hidden-target deaths via `HIDDEN_UO_MISSIONS`) plus the eighth body `lOF` (:58663), whose `Jp >= 2*SS+6` gate (:58667, `SS`=4 at :934) is charged by `hidden::treasure_walk` on each `AE`/`pE` find (:22707), fed by the treasure-map append (:62582-:62584); `iEt` (:7695) unlocks the glyph, `env::parse_glyph` runs `berry::ponegryph_admit` and the channel, and `env::finish_glyph_channel` pays `Aao` (:6060-:6078) and spends `jj` (:6109). The single residual is engine event dispatch: `ScF` (:4070-:4077) is `TriggerRegisterEnterRegion` and :83451 `call ScF(ei,gNt)` registers a per-entering-unit event over `ei` (:81332). It was tagged out-of-episode before, which was wrong (it is engine runtime that decides which unit enters), so the family is EngineApprox on the registered jassdoc enter-region entry, not Full; the anchor gate is pinned by env::handler_tests::parse_glyph_needs_the_anchor_inside_region_ei.",
        remaining: &[
            "region-entry dispatch is engine runtime: the engine fires the `ei` enter-region event once per entering unit and the handler reads that unit, while the port gates `env::parse_glyph` on the single army anchor inside `ei` and picks the decoder from the mask",
        ],
        engine_external: &[(
            "https://github.com/lep/jassdoc/blob/master/common.j (commit 509c14dd0f23e6847516b8a813478974268e9f44, fetched 2026-11-15 KST; native `TriggerRegisterEnterRegion` @patch 1.00)",
            "Units can enter a region by walking, being dispositioned by other game mechanisms, or programmatically (`SetUnitX`, `SetUnitY`, `SetUnitPosition`), or when they are created.",
            "region-entry dispatch is engine runtime: the engine fires the `ei` enter-region event once per entering unit and the handler reads that unit, while the port gates `env::parse_glyph` on the single army anchor inside `ei` and picks the decoder from the mask",
        )],
        isekai_only: false,
    },
    Spec {
        id: "move_stop",
        fidelity: Fidelity::EngineApprox,
        reason: "Player-issued move/stop family. Order IDs are engine-external jassdoc `common.j` via ordr/orders.py: stop 851972, move 851986, attack 851983, patrol 851990, smart 851971. The map's own issue sites are attack at :22145 `IssueTargetOrderById` and stop at :5204 `IssueImmediateOrder` (the FtF teleport snap); ordr/orders.py's inventory of 571 Issue*Order calls (35 names) finds no patrol and no smart issue site in the script, so the map orders no per-unit station. Autonomous exposes three army-wide tokens - `attack:<x>:<y>`, `patrol:<x>:<y>`, `smart:<x>:<y>` - with mask points from the lane-component rect centres (Dc :81241, lc :81242, Sc :81290, player start :84095), plus per-unit `move:<uid>:<target>` and `stop:<uid>`: `Attacker::position` is fed by `unit::advance_positions` from `episode::advance_army_order` (env.rs mask near :2361-:2371, dispatch near :3512), pinned by pathing::two_units_at_different_positions_walk_the_same_polyline. Execution is the movement component only: the station walks a polyline at the slowest positive `umvs` per 0.1 s combat tick (`episode::advance_along`), and FOUNDATION 2026-11-17 routes that polyline over the map's own walk grid - `EpisodeState::issue_army_order` builds it from `crate::pathing::PathGrid::walk_route` (corner-safe search over the `war3map.wpm` cells, straightened to world waypoints), so `Dc`->start location is 1,873.5 units walked instead of the 1,652.0 chord and `lc`->`Sc` 2,491.8 instead of 2,336.0 (`pathing::the_routed_walk_is_the_grid_corridor`). Map-side facts: `Sc` :81290 has zero order sites and :68981/:68984 `hc` is a text-tag anchor (pathing::the_lane_can_walk_to_the_story_entry_but_not_to_the_exit); the :6050/:6053 `GetIssuedOrderId` reads are cast-effect side effects and the script issues `patrol` zero times (clock::lane_combat_has_no_order_id_consumer_and_the_map_never_patrols). FOUNDATION 2026-11-15: (1) the older sentence saying `move:<uid>`/`stop:<uid>` dispatch is refused was stale and is removed, and the per-unit item is no longer a residual; (2) the two remaining residuals were tagged out-of-episode, which was wrong - pathfinding over `war3map.wpm` and acquisition/patrol/smart order semantics are engine runtime that change travel time and combat - so the family is EngineApprox on the registered entries (docs/engine-external-evidence.md, Foundation 2026-11-15 section) and NOT Full. FOUNDATION 2026-11-17: the pathfinding half is implemented over the map's own grid; what stays engine-side is the engine's own search choice, collision radius, crowding and repath (the port's corner-safe BFS plus straightening is a documented simulator choice, `crate::pathing`), so the family remains EngineApprox on the two registered entries.",
        remaining: &[
            "engine pathfinding: the engine routes unit movement over the `war3map.wpm` walk grid with collision and repath, while the port routes over the same grid with its own corner-safe search and no collision, and an order whose destination the grid cannot route keeps one straight leg",
            "engine order semantics: target acquisition by acquire range and the chase toward acquired targets, the patrol return leg and smart's contextual target are engine runtime for `attack`/`patrol`/`smart`, while the port moves only the army station and lane combat stays the `advance` model",
        ],
        engine_external: &[
            (
                r#"https://867380699.github.io/blog/2019/05/09/W3X_Files_Format (fetched 2026-11-15 KST, HTTP 200; the page says it documents the current version used by Warcraft III Reforged; last update 03/02/2020)"#,
                r#"Only one of these two file is used for pathing. Old War3 beta versions (<=1.21) use the "war3mapPath.tga". Since beta 1.30, Warcraft 3 uses a new file format instead: "war3map.wpm"."#,
                "engine pathfinding: the engine routes unit movement over the `war3map.wpm` walk grid with collision and repath, while the port routes over the same grid with its own corner-safe search and no collision, and an order whose destination the grid cannot route keeps one straight leg",
            ),
            (
                "https://github.com/lep/jassdoc/blob/master/common.j (fetched 2026-11-10 KST; native `SetUnitAcquireRange` @patch 1.00)",
                "Sets a unit's acquire range.  This is the value that a unit uses to choose targets to engage with.  Note that this is not the attack range.  When acquisition range is greater than attack range, the unit will attempt to move towards acquired targets, and then attack.",
                "engine order semantics: target acquisition by acquire range and the chase toward acquired targets, the patrol return leg and smart's contextual target are engine runtime for `attack`/`patrol`/`smart`, while the port moves only the army station and lane combat stays the `advance` model",
            ),
            (
                "https://github.com/lep/jassdoc/blob/master/common.j (fetched 2026-11-10 KST; native `SetUnitPropWindow` @patch 1.00)",
                "The propulsion window determines at which facing angle difference to the target command's location (move, attack, patrol, smart) a unit will begin to move if movement is required to fulfil the command, or if it will turn without movement.",
                "engine order semantics: target acquisition by acquire range and the chase toward acquired targets, the patrol return leg and smart's contextual target are engine runtime for `attack`/`patrol`/`smart`, while the port moves only the army station and lane combat stays the `advance` model",
            ),
        ],
        isekai_only: false,
    },
    Spec {
        id: "navi:CPo:1",
        fidelity: Fidelity::Full,
        reason: "KC = h08A helper (b9o :36423, not army); ILo :15968 gates only Dk<20/DW. modelled: R037 flag, KC A0BZ/A0BY/A07X/A07W level 2, A07T removed, A095/A0UY added (state only). Step43: R037 consumer found in map data — w3u h08A upgr=R037,R035,R03A and w3q R037 (base Rugf, effect rmnr, gba1 .7, gba2 250) = 도움소 mana regen; the script writes KC on 18 lines (:5519-:5525,:5538,:5550-:5554,:22165-:22166,:25510-:25511,:36423) and its only two mana writes are GAINS (:22165 +20+R2I(1.5*Dk) cap 100, :25510 마나포션 +300) plus two displays, so there is no mana SPEND site (amcs is engine-side). The 도움소 casts are `kc_cast` keys under autonomous, priced by `navigation.HELPSHOP_MANA`: `RNF` at :26299-:26310 is A07U's `Kdt(12,$41303755,Uxt)` :83289 arm, offered at 200 mana over eight aim points, and the `A0JW` stomp is applied as a zero-damage 600-radius stun on the army (`Wrs1@1 = 0.0`, `aare@1 = 600.0`, `ahdu@1 = 1.5`, base non-hero `Dur1` = 3) through `lane::Stun`/`stun_seconds` (tests `nav::rnf_stomp_is_zero_damage_but_stuns_the_army`, `episode::tests::a_stunned_unit_skips_its_attack_until_the_stun_expires`). The h0F5 summon body is now represented as well: `episode::spawn_h0f5` records it for `RNF_OWNER` = 4, with the w3u `uabi`, `A0JW` appended, `Some(H0F5_TIMED_LIFE)` = 1.0 and `amov_stripped: None`, and `env.rs`'s `kc_cast` `\"A07U\"` arm creates it before applying the stun; pinned by `nav::a07u_leaves_one_h0f5_body_under_autonomous_only` and `entity::the_h0f5_body_keeps_amov_and_the_chest_records_the_strip`. `U5o` at :29480-:29488 damages only the caster (`aVo(E5o,E5o,...)`, 10% max life at A0BY level 2 else 7%), and the caster is the h08A helper: `war3map.w3u` h08A has no `uhpm` override and its `uabi` carries `Avul`, so the hit cannot land, and `KcState` carries mana only; the mask does not offer it (test `nav::u5o_only_damages_the_invulnerable_helper`). `A07X` has no `Kdt(12,...)` registration anywhere (`$41303758` occurs only at `:5521`, `:5552`, `:85102-:85103`), so it is not a cast and gets no action (test `nav::a07x_is_not_a_registered_cast`). h08A.uman/amnr are absent from w3u (base SLK) [:5512-:5531,:15968-:15979,:22165-:22166,:25510-:25511,:36423,war3map.w3u h08A upgr,war3map.w3q R037].",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:CPo:2",
        fidelity: Fidelity::Full,
        reason: "KC = h08A helper (b9o :36423, not army); ILo :15968 gates only Dk<20/DW. modelled: R037 flag, A0J2 added to KC (state only). Step43 decoded the cast: Kdt(12,$41304a32,oit) :83278 -> oit :63174-:63244; own-unit gate :63190-:63197; the target must have A0BA (판매::특별) or A0B9 (판매::희귀) or be raw h01C/h015 :63198; ShowUnit+KillUnit the target :63207-:63208; then for each recipe ability in Kj[target raw] every UNIT ingredient row is created dht times at the start location with holdposition (:63210-:63241, +A07Y when the ingredient is undead :63231-:63233); the pure ingredient decode is navigation.alchemy_ingredients. the A0J2 cast IS modelled: `env.rs` inserts `alchemy:<uid>` for every legal own unit under the autonomous profile (mask `:1913-1921`) and `alchemy()` `:2665-2688` applies `alchemy_target_legal` `:63190-:63197`/`:63198`, removes the target, and creates every UNIT ingredient via `nav::alchemy_ingredients` at the start location with holdposition [:5532-:5544,:83278,:63174-:63244]",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:CPo:3",
        fidelity: Fidelity::Full,
        reason: "KC=h08A helper (b9o :36423); modelled KC A0BZ/A0BY/A07X/A07T/A07U removed :5550-:5554, h05X into army :5559, DAo(p,1,1) unique dig stack Jv+1 :5561. CLOSED: h05X A0F8 명왕의 검술 - base AHbh DataA1=20 (chance in percent), DataB1=0, DataC1=25, map war3map.w3a Hbh3=60000 at alev=1 -> 20% chance for +60000, not 'chance absent'. CLOSED 2026-11-10: the unique-dig use action (Uyo :30898-:30931, registered Kdt(12,AG20..AG30) :83311-:83321). AG20 ($41473230) is the zero-stack sentinel (:30904) and level 0 in the ability table (:85701 call SaveInteger(vN,1,0,$41473230)); the body draws Syo=Mto(0,pN-1) on the shared OI (:30915), swap-removes through Vvo(...,1) (:15176) and spends one Jv (:30919). The simulator exposes that as `unique_dig` (SIMULATOR CHOICE of token name: the oracle still has no action for the rule), allowed only on profile==autonomous with Jv>0 and a non-empty pN, spending the stack and claiming one entry from the ONE item_pool_unique that myo :15230/jyo :56168 also draw from; the ten nN raws are nav::UNIQUE_ITEM_POOL (:85736-:85755) and the item is granted through the vN flag set item_flags.insert (evo :15227). The branch's KC casts are `kc_cast` keys under autonomous, including `A07U`/`RNF` (zero-damage 600-radius army stun; tests `nav::rnf_stomp_is_zero_damage_but_stuns_the_army` and `episode::tests::a_stunned_unit_skips_its_attack_until_the_stun_expires`); `U5o` is inert on the `Avul` h08A helper and `A07X` has no `Kdt(12)` registration, so neither is a residual. The `hv` counter lives on `EpisodeState` (`hv: [u32; 4]`) and increments only on a unique-pool grant: `env::unique_dig` after the swap-remove and the `!use_normal` arm of `env::dig`; the normal arm removes from `item_pool_normal` and never touches it (`:56176` `jv`). `env::pay_archaeologist` runs the Q000 rule after every unique grant: `nav::archaeologist_payout` pays at two uniques and `archaeologist_done` makes it once-only, and it is unreachable in compat because `archaeologist_assigned` is set only by `deal_quests` from the dealt `QuestState`, which `compat` never builds (`self.quest` is `None` off autonomous). The payout lands on the model's own wisp fields, `select_wisps` and `held_wisps` (tests `nav::hv_counts_unique_pool_grants_only`, `nav::the_archaeologist_pays_two_select_wisps_and_one_held_wisp_once`, `env::tests::archaeologist_pays_at_two_uniques_not_at_one`, `env::tests::archaeologist_pays_once`). The per-stack ability icon swap (vN level reload :30918/:30920) is cosmetic.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:PPo:1",
        // Step47 2026-11-17: Partial -> Full. The dx branch, the `IUt` bonus and `wnF` are all
        // modelled; nothing is left of the 이세계 half of 카지노.
        fidelity: Fidelity::Full,
        reason: "modelled: pv=1 (:5580), Cv+1 (:5583), h06B/h06C TechMaxAllowed 0 (all entrypoints, :5581-:5582), YnF(h06D) pv==1 branches (no 4% h05X, XnF=0); Cv consumed by reroll:<uid> (A0YE lCF :58516). Step47 2026-11-17, the dx branch (:5592-:5596) is modelled exactly: `set Hx[hPo]=2*Hx[hPo]+iE[hPo]` then `AddUnitToStock(Vs[hPo],$48304157,Hx[hPo],16)` - the 카지노 항법 doubles the accumulated tickets and adds every 이세계 draw so far, and the native's third argument is `currentStock`, taken as given (the 16 is `usma`, the `war3map.w3u H0AW` replenish ceiling), so `h0aw_tickets` is not saturated at 16 any more. The `IUt` helper that feeds the same counter `:4645-:4650` carries the 카지노 `+1` (`if pv[FUt]==1 then set QUt=QUt+1`) at all eight of its sites (the six story bodies and the two hidden rewards `C5o` :7718 / `fwt` :52191), which `EpisodeState::grant_h0aw_tickets` is and `episode::tests::every_isekai_ticket_grant_carries_the_casino_bonus` pins. `wnF` (:75132-:75133 `Hx-1`, `iE+1`) is the purchase, modelled in `env::isekai_gamble`.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:PPo:2",
        // Step47 2026-11-17: Partial -> Full. The token waiver is part of the modelled A0YZ
        // reroll and `Bx` is the modelled `isekai_bx` counter.
        fidelity: Fidelity::Full,
        reason: "Step41: modelled pv=2 (:5599), Cv+2 (:5600), YnF fail +1 lumber AND extra h06G 행운의 토큰 (:33804-:33807), reroll:<uid> lumber waiver (lCF wCF=0). Step47 2026-11-17: the two 이세계 items are closed. (1) The `RCF` token waiver `:25869-:25871` (`if pv[hCF]!=2 then set GCF=true`) is modelled inside `env::isekai_reroll`: under 리스크헷지 the 이세계 리롤 spends no 행운의 토큰 and the cast is offered without one (`env::handler_tests::isekai_reroll_is_free_under_risk_hedge`); A0YZ arrives only from `wnF` (:75155) and the 환전소 draw `sco` :69848, both modelled (`env::isekai_gamble`, `env::exchange`), so the branch is reachable. (2) `wnF`'s 리스크헷지 bonuses are modelled: `Bx[MnF]` raises the failure threshold to `15+Bx` (:75134-:75136) and every failure adds 15 (:75147-:75148) in `env::isekai_gamble` (`state.isekai_bx`), and the pv==2 gamble failure pays the extra h06G plus one lumber (`env::step`'s `h06D` arm, :33804-:33808).",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:PPo:3",
        fidelity: Fidelity::Full,
        reason: "Step43: pv=3 :5618, h0BU at Vs+220 :5623, I009 created with charges 0 and given to h0BU :5626-:5633, kompu=GetItemCharges(Yp); ICF +1 per h06C while pv==3 :15613-:15614; all 7 spend sites 1/3/3/5/2/6/20 (:31534,:55044,:10473,:64490,:66256,:56993,:69842) matching env.EXCHANGE; A0CI/A0EZ/A0DB/A0IY/A0JR/A0BV/A0MA grant handlers. FULL on the WC3 base-data extraction, independently decoded 2026-11-10: w3t I009 old=soul, modCount=8 overrides only iuse=250, ihtp=1, isto=0, ides='' plus name/icon/tooltip - it sets NO iusa and NO iabi, so the base soul row's usable=0 / abilList='_' stand = an inert charge counter (no use, no ability, no drop/destruct, 250 charges, 1 HP); base ItemData.slk soul row: uses '-', usable 0, abilList '_', HP 75, stockMax 1, stockRegen 120, goldcost 1000 (no usable action to model); w3u h08A umpm=10000, umpr=0.3 supplies the shop mana pool. The earlier 'base soul fields are not in the map bytes' residual is closed by that base data: the item is inert, so its engine inventory surface cannot change an outcome.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:UPo:1",
        fidelity: Fidelity::Partial,
        reason: "modelled: Av=1; pPo retro yEt(sum of xWo counters) (:5692 -> :5679); Pco +2 e0IX at Av=1 / +1 at Av=3 per counted policy 조합 with point value>100; classification xWo :77014-:77067 (unit_state has_ability; xnF/pnF add no abilities, xWo reads FirstOfGroup(vI) only, and the QI conditions before xWo are read-only: Step 19). Step43: mco :62207-:62222 is called from o0o :62234-:62242 at Dk==24 for players with Wv false and CO true (DW, Av=1, pPo); the pure rule is navigation.timeout_default. Step43: the env applies the default at the round-end hook (env._advance_end, self.r == 25, through fusion_quest.mco_timeout): DW/Wv one-shot, Av=1, pPo retro yEt. scope: the xWo tWo<4 guard is single-player-safe (the env is player 0) and preflight refuses compat. not modelled: hero test (IsUnitType(UNIT_TYPE_HERO) proxied by upro because base SLK is absent), compat auto-fuse paths (compat only) [:5686-:5698,:5679,:77014-:77067,:24486,:62207-:62222,:62234-:62242] Step43: hero test CLOSED - installed Reforged 3.0.1.24371 CASC: upro 123 = upra 123, heroAbilList (uhab) 103 is a strict subset missing 20 campaign heroes, utyp has no hero token; the map's own test only reaches A07O carriers (60 units: 58 H0xx heroes, h04S/h04O not) and the proxy agrees on all 60. The remaining item is a compat-only path that the pre-flight refuses (profile must be autonomous); it is NOT promoted because a reachability argument is not evidence.",
        remaining: &[
            "compat only: auto-fuse paths (the bare `fuse` token is gated on control_mode == \"legacy\" at env.rs mask and dispatch, so it cannot arise in a policy-profile run)",
        ],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:UPo:2",
        fidelity: Fidelity::Full,
        reason: "A09C +3 charges; wildcard:<uid> clones an owned special (RcF :26721); FXo (:69773) +1 grants are modelled through Q005 (step36 audit); Player(7) targets: Hv board from USF (every mode, 32 legal raws), modelled as wildcard_board:<raw> [:5699-:5708]",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:UPo:3",
        fidelity: Fidelity::Full,
        reason: "UPo SPo==3 :5716-:5731: Av=3; A082 unavailable (:5721); A0VD on wW enables Pqt/trait_engineering; Kp/chct+1 (:5723); A0K8 level=Kp+1 on wW (:5724); FOOD_USED+1 (:5725). [:5716-:5731]",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:gPo:1",
        fidelity: Fidelity::Full,
        reason: "rejected if Ev>=1. Ev = dco :49320 counter (+1 per counted policy 조합, never decremented; compat auto-fuse not counted). modelled: h0C8 to army at start (holdposition :5868-:5872), A0II level 2 (:5870); vxo :74416 blocks every KING recipe. Step43 decoded h0C8: w3u uabi A0OV,A0VI,A0II,Avul,A0QF; A0II attack rider = NPo GX==2 :21444-:21467 (lv1 550r/300000; lv2 650r/500000 on hits 1-3 then 1200000 on hit 4, counter in SetUnitUserData); A0QF (base Aimp) tip = fixed 1 attack/s, immune to attack-speed modifiers, air move; A0OV (base AId1, Idef=0) carries a zero item-defense field; A0VI (base AIsx, the same base as A0IW +25% AS, Isx1=5.0) is a base-SLK attack-speed field. The non-hero effects are modelled: the A0II rider cycle (`nav::a0ii_rider`, lv2 finisher on the fourth hit), the A0QF flat 1.0 s attack interval (`episode::attack_interval`), and the A0VI `Isx1@1 = 5.0` attack-speed term; A0OV `Idef@1 = 0` adds nothing. The A0QF air-movement clause adds no state: h0C8 is the only carrier, its own `war3map.w3u` row sets `umvt` = fly, and the order-token movement has no walkability term (test `nav::a0qf_air_movement_is_the_carrier_move_type`) [:5806-:5823,:5868-:5872,:74416,:49320,:21444-:21467,war3map.w3u h0C8 uabi] Step43: hero test CLOSED - upro 123 = upra 123 (3.0.1.24371), uhab 103 a strict subset (20 campaign heroes), utyp no hero token; every A07O carrier agrees (58 H0xx heroes, h04S/h04O not).",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:gPo:2",
        fidelity: Fidelity::Partial,
        reason: "rejected if Ev>=2. Ev = dco :49320 counter (+1 per counted policy 조합, never decremented; compat auto-fuse not counted). modelled: h0C8 to army at start (holdposition :5868-:5872); vxo: KING recipes blocked once Ev>=1. Step43: bounty = p0o :63841-:63865 — if vv==2 and the dying unit lacks A913 then Mto(1,10000)<=1+Zp -> Zp=0 and h075 at the vj rect centre facing 270 with Amov removed (:63858-:63861), else Zp+=8 (:63863); h0C8 effects as gPo:1. not modelled: h0C8 ability effects (A0II rider, A0QF, A0VI/A0OV base SLK are modelled as `navi:gPo:1`), hero test (upro assumption) [:5824-:5841,:5868-:5872,:74423,:63841-:63865,:21444-:21467] Step43: hero test CLOSED - upro 123 = upra 123 (3.0.1.24371), uhab 103 a strict subset (20 campaign heroes), utyp no hero token; every A07O carrier agrees (58 H0xx heroes, h04S/h04O not). The p0o bounty roll, its `h075` body and the `A0KQ` chest open are all modelled now: a lane death rolls `Mto(1,$2710)<=1+Zp[N0o]` (`nav::bounty_roll`, pity reset/increment), a success creates the `h075` body at the `vj` centre with `Amov` stripped (`episode::spawn_bounty_chest`), and `env::open_treasure_box` implements `o9F`: it refuses with no live `h075`, removes exactly one, rolls the map's `Mto(1,100)` stream and pays all five branches - wisp `e0IX` through `grant_e0ix`, lumber +1, the treasure-map counter, One Piece's ten berries at the transition to zero (`berry::one_piece_gain`), and the `Mto(2000,5000)` gold fallthrough. `treasure_maps` starts at 5 (`:57281`) and `o9F` is its only writer. Tests: `entity::a_bounty_success_creates_the_chest_at_its_rect_centre`, `env::tests::open_chest_refuses_without_a_chest`, `env::tests::open_chest_removes_one_h075_and_spends_a_treasure_map`, `env::tests::treasure_maps_zero_pays_one_piece_once`, `env::tests::open_treasure_box_one_piece_grants_the_consumable_armour_aura`, `env::tests::open_treasure_box_one_piece_records_the_guide_and_the_two_counters`. FOUNDATION 2026-11-15 reason fix (the older 'Open:' sentence was stale): the four One Piece grants are modelled - `A0KU` through `item_auras` and `A0KT`/`A0KS`/`A0KR` through `EpisodeState::apply_one_piece_auras` (:62569-:62572, magnitudes from `war3map.w3a`), `A0KV` and the berries/`lp` in `env::open_treasure_box` - and the third branch's three extra spawn points (:62582-:62584) are pushed by `env::open_treasure_box` via `treasures.push_rect` (env.rs:1275) and consumed by `hidden::treasure_walk`. The only listed residual is the `Iv` write (:62574), pinned out-of-episode below.",
        remaining: &[
            "out-of-episode (:57268 `Iv` starts 26 and every one of its seven reads feeds `H9F` :8456-:8461, which only adds and levels `$41303451` = `A0VN`; the port's own `war3map.w3a` decode shows `A0VN` is base `Aimp` with exactly seven UI/name fields and no data field, and the whole script holds only 2 `UnitAddAbility`, 16 `SetUnitAbilityLevel` and 2 `==0` guards for that raw with no level consumer; pinned by berry::iv_reaches_only_the_data_free_aimp_row_a0vn): the `Iv` write at :62574 cannot change a modelled number, so no magic-resistance input was invented",
        ],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:gPo:3",
        fidelity: Fidelity::Full,
        reason: "rejected if Ev>=2. Ev = dco :49320 counter (+1 per counted policy 조합, never decremented; compat auto-fuse not counted). modelled: h0C8 to army at start (holdposition :5868-:5872); vxo: KING blocked once Ev>=1; lPo/gCo retro + dco future: A0IW/A0VQ added (presence only) at :13115/:13116 and :49325/:49327. Step43 decoded: A0IW (base AIsx, Isx1=0.25) +25% attack speed; A0VQ (base AItn, Iatt=25000) +25000 damage; hD = sPo (:79325) is registered per top-tier unit type by OcF (:13121) and sPo :69669-:69695 procs 8% (Mto(1,100)<=8) on attacks by A0IW carriers for min(255000+671052.6*(acd-0.38) if acd>0.38, acd*255000/0.38) chaos/universal in 400 radius. The non-hero effects are modelled: A0VQ adds `war3map.w3a` `Iatt@1 = 25000` to the attack, A0IW divides the interval by `1 + Isx1@1 = 0.25`, the sPo royal proc runs (`:69668-:69690`, `Mto(1,$64)<=8` at `:69683`, 255000 flat or the cooldown slope capped by `acd*255000/.38` at `:69679-:69681`, CHAOS/UNIVERSAL over 400 radius at `:69689`), and the A0II rider runs beside it, all under autonomous; `yW`/`OcF` needs no separate dispatch because the sim checks `has_ability` for `A0IW` directly. RNF's zero-damage stun is carried by `lane::Stun` and offered as `kc_cast:A07U` (tests `nav::rnf_stomp_is_zero_damage_but_stuns_the_army`, `episode::tests::a_stunned_unit_skips_its_attack_until_the_stun_expires`) [:5842-:5862,:13110-:13124,:49323-:49337,:69669-:69695,:79325,war3map.w3a A0IW/A0VQ] Step43: hero test CLOSED - upro 123 = upra 123 (3.0.1.24371), uhab 103 a strict subset (20 campaign heroes), utyp no hero token; every A07O carrier agrees (58 H0xx heroes, h04S/h04O not).",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "navi:random",
        fidelity: Fidelity::Full,
        reason: "ALo :5878-:5916: NLo=Mto(1,4), WLo=Mto(1,3); Ev>=2 re-rolls NLo=Mto(1,3) then +1 if >=2; Ev==1&WLo==1 re-rolls WLo=Mto(2,3); DW+lW then UPo/gPo/PPo/CPo(WLo). All 12 outcomes dispatch through the same handlers as the direct choices.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "open_e016",
        fidelity: Fidelity::Full,
        reason: "Step37: e016 is created by DUt :4734-:4743 from the story bodies (n004 v5F, n005, n006, n00D: story_rewards.STAGES e016) at Qc (:81283, e.g. :70462-:70464); its handler dxF :49768-:49789 is an enter-region trigger on Fc (:81282, ScF :83702), a disjoint rect, so it is held. dxF: type guard $65303136 (:49776), ShowUnit+KillUnit (:49782-:49783), PlaceRandomUnit(oS) at the start location (:49771/:49775/:49784), holdposition (:49785). The env holds the count (obs held_e016) and open_e016 pops one oS unit by the accepted PlaceRandomUnit model at the start location.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "open_e017",
        fidelity: Fidelity::Full,
        reason: "Step37: e017 (안흔함위습) is created by mUt :4750-:4754 at Zc (:81306), and its handler BjF :7150-:7166 is an enter-region trigger on gc (:81305, ScF :83716), a disjoint rect, so the player decides when to open it. BjF: type guard $65303137 (:7155), ShowUnit+KillUnit (:7160-:7161), PlaceRandomUnit(KE) for the owner (:7162), holdposition (:7163). Grants: search FjF==2 x QjF (:22741), Q004 x1 (:22513). The env holds the count (obs held_e017) and open_e017 pops one KE unit by the accepted PlaceRandomUnit model.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "open_e019",
        fidelity: Fidelity::Full,
        reason: "Step37: e019 (희귀위습) is created by gUt :74353-:74357 at Yc (:81308); its handler ikF :55269-:55295 is an enter-region trigger on uc (:81307, ScF :83768), a disjoint rect, so it is held. ikF: type guard $65303139 (:55277), ShowUnit+KillUnit (:55283-:55284), Mto(1,$64)<=99 -> PlaceRandomUnit(HE) + A0YE (:55285-:55287) else PlaceRandomUnit(VE) (:55289), holdposition. Grant: Q006 x1 (:74372).",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "open_e01A",
        fidelity: Fidelity::Full,
        reason: "Step38: e01A (초월위습) is created by DUt :4734-:4743 from the n001 story body r8F (:71499, story_rewards n001 e01A 1) and has three enter-region handlers: ScF(mc,xAt) :83770 / ScF(Gc,NAt) :83771 / ScF(rc,WAt) :83772 with xAt=rOF, NAt=YOF, WAt=yOF (:80735-:80737). Each guards the type $65303141 (:68483/:33578/:78145), ShowUnit+KillUnit, and creates at the start location with holdposition: rOF h0BR (:68491), YOF h04S (:33586), yOF h05X + h060 (:78153/:78156). The player picks the rect, so the env holds the count (obs held_e01A) and open_e01A:<mc|Gc|rc> runs that handler. Before Step38 it was paid as a select wisp (wrong body).",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "open_evolution",
        fidelity: Fidelity::Full,
        reason: "Rqt :22047-:22094 and ddt :49370-:49407 are modelled per lane in episode.rs. Lane index is Vdt = A9A1 level - 1 (:49371, :49377); every line row carries its tag, stamped lane+1 at creation (:8592-:8593, :36720-:36721, :52241-:52242, :58298-:58299) with the lane loops guarding lane<4 (:36712 ), so tags 1..4 are exactly the four arrays and a tag of 5+ has no stamp site. Open: the script's only e0HP grant is b9o :36427, which reset now applies; the handler creates tO[Mto(0,12)] at Oj (:22069), draws the paused body by PlaceRandomUnit(hQ) (:22070) from the 32 add-order pool (:83572-:83603) and zeroes JQ (:22077). Every Player(6) line death returns on tag 0 (:49374), on a null UQ (:49378) and on CQ (:49381), otherwise pays its lane (:49384); at exactly $8c (:49385) CQ is set and a 0.02 s timer starts (:49400-:49403). adt :35816-:35842 recolours ig 0..99 and on the 101st callback (:35822 ) hides/kills UQ and creates a unit of its type (:35827) - 2.02 s, modelled bit-exactly by EvolutionTimer. Ult :30458-:30492 (elimination) nulls UQ, sets CQ and resets JQ and destroys no timer, which evolution_eliminate reproduces. Timing: advance_evolution_to runs at every 0.1 s simulated tick with the true game time (round start + t, the clock RoundCombat round_game_t0 carries), so a timer started mid-round keeps its 2.02 s offset and the replacement joins the army on the tick after its due time; advance_end advances once more after the round-length increment. The map's CQ is never set false (:30470 and :49386 are its only writes and both set true) and the open body writes only JQ (:22077), so a re-opened lane stays blocked - the port preserves activated across an open. A9A1 above 4 cannot pay: :36721 is guarded by :36712, :52242 by :52232-:52233, :58299 by :58290, and the fourth stamp :8593 keys by player id while every e0HP grant (:36427) sits inside :36391-:36392 over the four CO slots, so UQ for any other id is null and ddt returns at :49378. The body position (:35820-:35821) is not stored because the port's army has no spatial coordinate - that is the shared spatial model's gap (move_stop/hidden), not this family's. Tests: episode evolution_lane_is_the_tag_minus_one, each_a9a1_tag_pays_its_own_lane, activation_is_at_exactly_140_and_then_stops, each_lane_replaces_its_own_body_at_2_02_seconds, a_mid_round_timer_keeps_its_real_offset, reopening_does_not_clear_the_activation_flag, open_draws_the_body_from_the_hq_pool, elimination_tears_the_lane_down; env open_evolution_action_consumes_the_e0hp.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "open_wisp",
        fidelity: Fidelity::Full,
        reason: "Zyt :34970-:35016 line-matched: Mto(1,$2710)<=24 -> $68303630 h060 and the special branch returns WITHOUT advancing Oo (picks[0] untouched); parity gate ModuloInteger(Oo[hyt]+1,2)==0; even branch redraws until Gyt!=ryt and keeps the lower LoadInteger(vo,...) count (Ryt<=Xyt ties to Gyt); odd branch draws once; SaveInteger(vo,...)+1 with Oo+1 per real pick; aPt(hyt,gyt) then CreateUnit(Player(hyt),gyt) with the Ao-keyed warehouse ability add for non-h060 (:35013-:35018: A0TJ when Ao[p] else A07Y; step37 audit: the earlier text said A0TJ/A0OV). Step37: the autonomous env stamps A07Y on every common (Ao starts false; only Pho :24516 flips it) via env._stamp_commons; the ability only enables the separate warehouse family, so the pick body is unaffected. Implementation ordr/episode.py:491 wisp_pick_mto over the shared OI; the old PO[g if 0<=g<=8 else 0] clamp was removed to match po[Gyt] exactly.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "quest_reroll_slot",
        fidelity: Fidelity::Full,
        reason: "Step42: Dgo :4888 TriggerExecute(HA,code) assign bodies modelled for all 18 SOURCE quests (OkF/okF/sIo/Oro/kLo/NXo/jso/UGo/RWF/jAo/pHt/DUo/IAo/ypo/xVo/hjF/Edo/Opo). Each sets open[p]+slot_index[p]=aA and first-time once_flag -> TriggerAddCondition|JcF (env quest_dgo_open/slot/listener; UI cosmetic skipped). B1t gates/Mto/swap-remove/qA + deal t5t/x5t Mto on shared OI cited+tested. Deal order :5190-:5195 -> t5t :4906-:4914 -> x5t :4898-:4904; swap B1t :6636-:6660 draws Mto(0,a1t) :6652 BEFORE the old code returns (:6656-:6657). Family surface FULL. Scope limit, not a residual: the shared OI stream starts from the engine GetRandomInt at :4114 (no SetRandomSeed in the map) and its interleaving with other handlers is the env global action order; neither is a map rule and no family can assert it - the same ground as RESOLVED_BLOCKERS \"rng\".",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "quest_swap",
        fidelity: Fidelity::Alias,
        reason: "Not a map input: quest:<code> (accept any code) was a compat-only env shortcut. WIRED: `EpisodeEnv.quest` now holds `crate::quest::QuestState` dealt from the shared `OI` (`QuestState::deal`, t5t :4906-:4913 / x5t :4898-:4905 / A5t :5190-:5195), the autonomous mask emits `quest_swap:<slot>` for slots 0-2 while `can_swap` passes (`env.py:851-853`) and fail-closes every `quest:<code>` row (`env.py:848-849`), and dispatch calls `QuestState::swap` (`B1t` :6636-:6660). The family still audits under quest_reroll_slot; the alias label records that the token itself is not a map input.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "recycle",
        fidelity: Fidelity::Full,
        reason: "G5o :13251-:13270 (registration cWt=G5o :80701, A09G): ShowUnit+KillUnit consume the sold unit, Wo[p]+1 (:13258), and every THIRD sale (`P5o-P5o/3*3==0` :13260) pays yEt 1 random wisp (:13262) plus Mto(1,$64)<=35 -> LUMBER +1 (:13263-:13266). The env does army.remove + recycled+=1, `%3==0` -> _random_wisp() plus `_mto(1,100)<=35`, exactly that order. The separate 리사이클 quest is Cdo :8652-:8665 (`Wo[ndo]>=9` with `Wk[ndo]` active) and pays GetObjectName($65303138) x2 via `gVo(Nk[ndo]+1)`; env models it as select_wisps += 2 behind `_recycle_quest_active()`, which requires the dealt quest code Q016 (`$51303136` decodes to the four characters Q016), and checks `recycled >= 9` on EVERY sale, matching Cdo's per-sale loop. The handler keeps no profile or difficulty term: the source has none, and the earlier env-only `profile != autonomous` gate on the bare token was removed once the source was read. Availability of the per-unit rows is now a policy switch: EpisodeConfig::sell_units defaults to false, mirroring the oracle's `SELL_SHIPS = False` at ordr/episode.py:604-608, which measured easy seeds 1000-1011 at 5/12 wins and mean 37.92 rounds with selling on against 12/12 and 41.0 off, and leaves it off until a policy can sell only genuinely surplus ships.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "recycle_uid",
        fidelity: Fidelity::EngineApprox,
        reason: "Step38: A09G cast lands at order + acas + seller ucpt (game_clock). G5o :13251-:13270 on the A09G caster (Kdt(12) :83543, cWt=G5o :80701): GetTriggerUnit is the sold unit, so the player picks it (recycle:<uid>); ShowUnit+KillUnit, Wo+1 (:13258), every 3rd sale (`P5o-P5o/3*3==0` :13260) yEt 1 (:13262) + Mto(1,$64)<=35 lumber (:13263); the 9-sale Q016 quest Cdo :8652-:8665 is read on every sale. Same body as the full `recycle` family; this is its per-unit input. The row is offered only when EpisodeConfig::sell_units is set (default false): ordr/episode.py:604-608 records the measured regression that keeps the oracle's own `SELL_SHIPS = False`. Mid-combat: the env in-round dispatch runs any mask-allowed map action (env.py COMBAT_SUPPORTED mask-allowed:*), the mask has no phase term (the handler has none), and RoundCombat shares ctx.army by reference, so a mid-round sale removes the unit from the fight in progress (tests/test_step36_sell_full.py). UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "reroll",
        fidelity: Fidelity::EngineApprox,
        reason: "Step40: A0YE (희귀 리롤) cast lands at order + acas + caster ucpt (game_clock). lCF :58516-:58561 via Kdt(12,$41305945,eWt) :83556 (eWt=lCF): Cv/lumber gate (pv==2 -> wCF=0), ShowUnit+KillUnit the caster (intentional consume, same pattern as sell_*/recycle), Mto(0,41) redraw until oO[wCF]!=bCF, CreateUnit at caster TCF/KCF, UnitAddAbility A0YE, holdposition. Mid-combat: env in-round dispatch runs any mask-allowed map action (COMBAT_SUPPORTED mask-allowed:*); lCF has no phase gate; RoundCombat shares ctx.army by reference, so the KillUnit leaves the fight (tests/test_step40_reroll.py). Step38 game clock (ordr/game_clock.py, autonomous profile, event step mode): the Kdt(12) handler runs at SPELL_EFFECT (gdt :53120 on EVENT_PLAYER_UNIT_SPELL_EFFECT :85466), i.e. order + w3a acas + caster w3u ucpt (base SLK values where the map does not override, engine-external); acdn starts at the effect and gates the mask ('cooldown'); a move/stop order before the effect cancels it; 'wait' advances the clock to the next landing/cooldown end. A0YE is map-overridden acas=2.0 acdn=0 (war3map.w3a). The caster death has no handler: Zdt :34570-:34573 (gb :79182, EVENT_PLAYER_UNIT_DEATH :85456-:85457) evaluates RF row 9 for the dead type - JcF :4052-:4057 registrations (:6948-:6950, :38227, :55643, :62681, :63270, :74282, :81471, :83022-:83026, :83505-:83531, :83969-:83971) contain no oO raw, and XF :78775 has no condition/action; every A0YE carrier comes from nU/CU/HE/oO and nU == oO (:17600, :33840, :55287, :75140, :58551). Step47 2026-11-17: the family now carries BOTH 리롤 casts. `A0YZ` (이세계 리롤) is `RCF` :25858-:25895 via `Kdt(12,$4130595a,TWt)` :83557 (`set TWt=function RCF` :80715), the same SPELL_EFFECT shape as lCF: the token gate is `if pv[hCF]!=2 then set GCF=true` (:25869-:25871) so 리스크헷지 waives the 행운의 토큰, the count is the player's living `h06G` (`GroupEnumUnitsOfPlayer(cO[JCF],...)` + `Pbo` :25873-:25875; the filter `ZCF` :34127-:34134 tests the raw and `GetWidgetLife>.405`), one random token is killed (`tso` :5239) and the group cleared (`D6F` :5777), the caster is consumed (`ShowUnit`+`KillUnit` :25884-:25886), and the pool is redrawn `loop set JCF=Mto(0,13) exitwhen wv[JCF]!=PCF` (:25887-:25890) before `CreateUnit` + `holdposition` (:25891-:25893); the result receives no `A0YZ`, so one grant is one reroll. The port is `env::isekai_reroll` behind `isekai_reroll:<uid>` (env::handler_tests::isekai_reroll_spends_a_token_and_redraws_off_the_same_raw, env::handler_tests::isekai_reroll_is_free_under_risk_hedge, env::handler_tests::isekai_reroll_refuses_without_a_carrier_or_a_token). A0YZ is map-overridden `acas=2.0` `acdn=0` (war3map.w3a), the same timing gap A0YE already carries. UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "research",
        fidelity: Fidelity::Full,
        reason: "MSF :20434-:20520 (the research-finish handler): GetResearched() is the upgrade id, and `SetPlayerTechResearched(ZSF,YSF,GetPlayerTechCount(ZSF,uSF,true)+1)` raises that upgrade by one; the four `if GetResearched()==$52...` blocks that follow are CASCADES that also raise listed children (e.g. $52303034 -> five other ids). ordr/upgrades.py reads the whole w3q (110 upgrades, gold/wood/base/mod/areq/levels) and parses MSF into cascades(), and research(uid, levels) increments the researched id then every cascade child, which is exactly the handler. next_cost adds gold_inc * lv per level. The action is exposed as research:<uid> and appears in available_research only when the gold, wood and areq conditions hold. Research TIME is not modelled and research completes instantly; the w3q carries a build time but the env decision model has no clock to spend it on, and that gap is stated next to COMBAT_SUPPORTED rather than hidden.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "search",
        fidelity: Fidelity::EngineApprox,
        reason: "xjF :22702-:22748 (called from bqt :22750 as the chest-open body): Jp+1 (:22707); `if sjF<50 then FjF=Mto(1,2) else FjF=1` (:22708-:22712); an ES holder rolls `Mto(1,$64)<=35` -> QjF=1 else 2 (:22718-:22724); a US holder forces QjF=2 (:22725-:22727); FjF==1 with US and sjF<50 pays XEt(Player,QjF) = e018 select wisps (:22729-:22732, XEt :4745), FjF==1 otherwise pays yEt(Player,QjF) random wisps (:22736), FjF==2 pays mUt(Player,QjF) = e017 (:22741, mUt :4750), whose use handler BjF :7150-:7166 is PlaceRandomUnit(KE); then `if (not Pp)and Mto(1,$3e8)<=25` adds one berry gE[p] (:22743-:22744), Pp being set only on game-end paths (:11065, :62306). Step36: the autonomous profile now draws FjF/ES/berry with Mto on the shared OI (it used the python stream) and tracks gE as obs berries; spending berries is the separate berry_shop family. Cooldown is w3a A05D acdn (100.0, 80.0 at level 2 via AI10). Step37: e017 is created at Zc (:81306) and BjF fires on entering gc (:81305, ScF :83716), two disjoint rects, so the autonomous env holds it (obs held_e017) and the player opens it with open_e017 (BjF :7162 PlaceRandomUnit(KE)). Step38: the autonomous profile runs A05D on the game clock (ordr/game_clock.py): caster wW H0C4 (ucpt 0, :36411), base AHta Cast1 0 and Rng1 99999 (point target, no walk), amcs base 0; the 100 s / 80 s cooldown starts at the effect and carries across rounds via game_t0 += round_seconds (compat keeps whole rounds). UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "select_wisp",
        fidelity: Fidelity::Full,
        reason: "e018 (흔함선택위습) is granted by XEt :4745-:4749 (DUt(...,$65303138,...)), e.g. search US branch :22732, sell_ship :74471, the Q016 recycle quest :8662 (x2) and Q001 :63270 (x3). Each e018 use handler is one of the nine `GetUnitTypeId(GetTriggerUnit())!=$65303138` bodies (CKt :8135-:8160 for uv[1], then :14472, :50252, :52816, :53596, :60547, :69814, :70887, :74727): qt+1 (:8144), ShowUnit+KillUnit, CreateUnit(Player, uv[k]) with holdposition - i.e. the player chooses which of uv[1..9] to take. The env spends one select_wisp per select_wisp:<raw> over ep.UV and does qt+1 in _e018_used. Step36 correction: Q004 and Q006 were listed here as select-wisp grants; they pay e017 (random KE) and e019 (random HE/VE) and are now modelled as such under quest_reroll_slot. The uid-less `select_wisp` mask entry is only the availability probe.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "select_wisp_pick",
        fidelity: Fidelity::Alias,
        reason: "Not a separate input: this name is the linear_policy feature kind (SELECT_FEATURES at linear_policy.py:55), and the executable map action is select_wisp:<raw>. Both the mask and the env route through the same one-charge spend, so there is nothing extra to model.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "sell_loot",
        fidelity: Fidelity::EngineApprox,
        reason: "Step38: A080 cast lands at order + acas + seller ucpt (game_clock). g5o :52399 via Kdt(12,$41303830,GWt) :83547: Mto(1,$64)<=37 -> yEt 1 (:52405/:52407) and, nested inside it, Mto(1,$64)<=40 -> lumber (:52408). Rarity tag A080. Consumes exactly one unit. Mid-combat: the env in-round dispatch runs any mask-allowed map action (env.py COMBAT_SUPPORTED mask-allowed:*), the mask has no phase term (the handler has none), and RoundCombat shares ctx.army by reference, so a mid-round sale removes the unit from the fight in progress (tests/test_step36_sell_full.py). UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "sell_rare",
        fidelity: Fidelity::EngineApprox,
        reason: "Step38: A0B9 cast lands at order + acas + seller ucpt (game_clock). A9F :5312 via Kdt(12,$41304239,mWt) :83546: ShowUnit(false)+KillUnit, then yEt 2 (:5319) and +1 lumber (:5321), no roll. Rarity = the A0B9 sell ability in the unit's own w3u uabi (not a script table). Consumes exactly one unit. The h060/$41304242 ship sale is a different handler (w5o, family sell_ship). Mid-combat: the env in-round dispatch runs any mask-allowed map action (env.py COMBAT_SUPPORTED mask-allowed:*), the mask has no phase term (the handler has none), and RoundCombat shares ctx.army by reference, so a mid-round sale removes the unit from the fight in progress (tests/test_step36_sell_full.py). UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "sell_ship",
        fidelity: Fidelity::Full,
        reason: "w5o :74464-:74476 (registration rWt=w5o :80706): ShowUnit+KillUnit consume the sold h060, then XEt(Player(K5o),1) pays ONE SELECT WISP (:74471) and LUMBER +1 (:74473). The env removes the ship and adds exactly one select_wisp plus one wood. Note the contrast with recycle/sell: those pay RANDOM wisps (yEt), this one pays a SELECT wisp (XEt), and the env keeps the two grant kinds distinct.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "sell_special",
        fidelity: Fidelity::EngineApprox,
        reason: "Step38: A0BA cast lands at order + acas + seller ucpt (game_clock). V5o :31016 via Kdt(12,$41304241,LWt) :83545: yEt 1 (:31023) + Mto(1,$64)<=35 lumber (:31024). Rarity tag A0BA. Consumes exactly one unit. The h01C/h015 wildcard exception (:26741) is a RcF rule, not a sell rule. Mid-combat: the env in-round dispatch runs any mask-allowed map action (env.py COMBAT_SUPPORTED mask-allowed:*), the mask has no phase term (the handler has none), and RoundCombat shares ctx.army by reference, so a mid-round sale removes the unit from the fight in progress (tests/test_step36_sell_full.py). UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "sell_uncommon",
        fidelity: Fidelity::EngineApprox,
        reason: "Step38: A0B8 cast lands at order + acas + seller ucpt (game_clock). s9F :69309 via Kdt(12,$41304238,PWt) :83544: Mto(1,$64)<=50 -> yEt 1 (:69315/:69317), then a SECOND independent Mto(1,$64)<=20 -> lumber (:69321) that runs on both outcomes. Rarity tag A0B8. Consumes exactly one unit. Mid-combat: the env in-round dispatch runs any mask-allowed map action (env.py COMBAT_SUPPORTED mask-allowed:*), the mask has no phase term (the handler has none), and RoundCombat shares ctx.army by reference, so a mid-round sale removes the unit from the fight in progress (tests/test_step36_sell_full.py). UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
    Spec {
        id: "story_portal",
        fidelity: Fidelity::Partial,
        reason: "Step37: the story is map behaviour on every difficulty (r7F :68388 spawns stage 0 n000 at Oc; every stage body adds A904 and sets A04Q to level Rv, :34051-:34052 and :34067-:34068; o0o :62253-:62300 ends the game at the end of round 35). A04Q is fully decoded from war3map.w3a (89 mods, alev=41): Def1 is 1.0 at every level, Def5 runs 0.75 at level 1 to 1.15 at level 41 in 0.01 steps, and Def2/Def7/Def8 are single 0.0 rows. Def1..Def8 are DataA1..DataH1 (AbilityMetaData Def1..Def8: field=Data, slk=AbilityData, index 1..8) and base Aegr is DataA1 0.65 / DataE1 0.8 with the ability text 'damage taken from Piercing attacks to 65%, and spells and Magic attacks to 80%', so Def1 is the piercing-taken multiplier and Def5 the spell/Magic-taken multiplier. story.rs now models the ramp (a04q_magic_taken / a04q_damage_scale / apply_a04q), f32-exact, and its test re-reads the 41 w3a rows with an independent parser. Def2=0 stays inert because n000/n002/n00C carry uaen=0. Step43: the Rust core now has a story track. Stage 0 spawns with rv=1 (`Z7F` :34059); each stage kill pays the next spawn's rv (`:4178`, `:28094`, `:61322`, `:51212`, `:33487`, `:74390`, `:31776`, `:55377`, `:34075`, `:31807`, `:49825`, `:7518`) and the n00B completion `U2F` pays `:29454`. The live stage body takes A04Q at Rv 21 (16 on nightmare); Egghead `n009` exists only on God/Nightmare after the 120 s `O2F` timer (`:29474`) and carries the 240 s `x7F` deadline (`:38676`, elimination `:76598-:76609`). Step45: every completion payout is now paid. `EpisodeState::pay_story_reward` applies the 14-row `all` payload (76,480 gold / 32 lumber), the MVP dict once per completion (the five gold MVP rows 500+1500+2500+3000+5000 sum to the 12,500 headline; paid to `TY` after `if MY<=wY[U7F]`, :71386-:71388 / :71408-:71409), the 11 contribution thresholds (one `yEt` or one lumber per qualifying player; `t5F` :7574-:7576 and per-stage copies), the 5% AI00/AI02/AI03 rolls (:19951, :70466, :15288), the 6 `IUt` tickets (:4645-:4650, six call sites), and the n00A `h05Y` placement (:38336, autonomous only because `ordr/episode.py::_source_story_reward` never creates it). Residual: story duty/routing (only units left idle after the lane loop hit the stage). Cited-route travel is no longer straight-line: `EpisodeState::story_walk_seconds` charges the map grid's corridor (2,922.3465 units, `story::story_route_walk_on`) instead of the oracle's 2,766.5160 rect-centre chord. **Checkpoint 51 (2026-11-17) CLOSED the magic-source item**: it was a map-data gap, not an engine gap, and the map data does carry spell damage at the stage - the army bodies' own engine damage abilities (`episode::build_army_abilities`, notes/GATE_RESEARCH_20261117.md §15). The player's bodies carry two bases that fire with no order: `Aliq` liquid fire (`liq1` a second for `adur`/the base's 3 s, damage type FIRE, Hive 316271) and `Aspo` slow poison (`Spo1` a second for `adur`/the base's 5 s, DAMAGE_TYPE_SLOW_POISON 23), each priced as ability damage - `ATTACK_TYPE_NORMAL` with the base's damage type, armour-bypassing - and landed on the body the swing struck through `RoundCombat::spell_apply`, which reaches the stage as `IncomingAttack::Magic`, i.e. `A04Q`'s `Def5` (episode::tests::liquid_fire_is_a_map_data_spell_source_at_the_stage_and_def5_scales_it; the map's carriers are h00Z/h0AH/h0AI for liquid fire and h01Z/h03N/h08L/H0BL/H0BO for slow poison). The fourteen other bases §12.5 named are recorded one by one in that section and not priced: nine are actives whose `acdn`/`amcs` rows need an order this episode never issues, and `Apxf`/`AIfb`/`Atdg` need a point, a splash radius or an area tick the episode does not hold for an army body. The 10% split is deliberately not applied and is not a gap: `STORY_SPLIT` (ordr/episode.py:284) is a self-labelled 20-seed dial and the oracle applies it only when difficulty in STORY_DEADLINE (Hard/Hell/God/Nightmare, ordr/episode.py:269; gate at :2102), so Easy is every-idle-unit (`no_split_factor_sends_every_idle_unit_to_the_story`). The four dynamic Rv writers are unreachable at Easy: :12489 is in the `GX[as]==13` branch of Fft, :12506 under `elseif Lp==6 then`, and :28790/:28797 under `uQ==1` (plus Lp==6 for :28797); Fft runs only from :19889 (M0o, after `if Dk!=50 then` and `if not gp then`) and :28829 (needs `uQ!=0`), `gp` is written only at :5033/:5059/:5092/:5127 (Lp 3..6) while Easy is `set Lp=1` (:25602), and Easy clears at :62304-:62308. Pathing alone is engine runtime: it is implemented on the grid, and checkpoint 51 drew its own boundary - the search is now the metric optimum over `war3map.wpm` (§16), so what stays engine-side is the engine's own search and collision, not the port's measurement. The family stays partial on that one item.",
        remaining: &[
            "engine pathfinding detail for story travel: the two walked legs are measured on the map's own `war3map.wpm` grid - `story::story_route_walk_on` charges 2,922.3465044792547 units (`lc`->`Sc` 2,491.8305349728957 at :81242/:81290 plus `jc`->`Oc` 430.5159695063587 at :81286/:81295) against the oracle's 2,766.5159695063587 chord (ordr/portals.py:149 straight_line_not_pathing) - so the corridor is charged; what stays engine-side is the engine's own search, collision radius, crowding and repath, none of which any member file encodes. Checkpoint 51 re-read the port's own half and closed it: the search under `crate::pathing` is now the metric optimum over the grid (A* with octile costs, `pathing::the_search_returns_the_walk_with_the_least_distance`), and every measured corridor is unchanged, which shows the straightener - not the search rule - sets these lengths (notes/GATE_RESEARCH_20261117.md §16). The `Sc`->`jc` snap is still charged zero travel because it is a `SetUnitPosition` snap rather than a walk (story_combat::the_walk_the_episode_charges_is_the_grid_corridor).",
            "engine pathfinding detail for story travel: the two walked legs are measured on the map's own `war3map.wpm` grid - `story::story_route_walk_on` charges 2,922.3465044792547 units (`lc`->`Sc` 2,491.8305349728957 at :81242/:81290 plus `jc`->`Oc` 430.5159695063587 at :81286/:81295) against the oracle's 2,766.5159695063587 chord (ordr/portals.py:149 straight_line_not_pathing) - so the corridor is charged; what stays engine-side is the engine's own search, collision radius, crowding and repath, none of which any member file encodes. Checkpoint 51 re-read the port's own half and closed it: the search under `crate::pathing` is now the metric optimum over the grid (A* with octile costs, `pathing::the_search_returns_the_walk_with_the_least_distance`), and every measured corridor is unchanged, which shows the straightener - not the search rule - sets these lengths (notes/GATE_RESEARCH_20261117.md §16). The `Sc`->`jc` snap is still charged zero travel because it is a `SetUnitPosition` snap rather than a walk (story_combat::the_walk_the_episode_charges_is_the_grid_corridor).",
            "Def5 spell damage at the stage: CLOSED as a map-data gap by checkpoint 51 (supersedes the 2026-11-15 item and the earlier script-scan pin `story_combat::the_map_deals_no_magic_damage_so_def5_is_unreachable`). The stage's `A04Q` `Def5` is the spell/Magic-taken column, and the source it was missing is the army's own engine damage abilities: the player's bodies carry `Aliq` liquid fire and `Aspo` slow poison, both on-attack without an order, both priced as ability damage (`ATTACK_TYPE_NORMAL` + the base's damage type: FIRE 8, SLOW_POISON 23) and landed through `RoundCombat::spell_apply` on the body the swing struck, where the stage reads them as `IncomingAttack::Magic` (episode::tests::liquid_fire_is_a_map_data_spell_source_at_the_stage_and_def5_scales_it, slow_poison_ticks_once_a_second_and_a_second_hit_refreshes_it, liquid_fire_lands_on_the_lane_row_with_no_armour_term). Object-data ATTACKS remain closed as before (`ua1t` through the parent chain, no row resolves to magic, `Def1` 1.0 at every level). What is NOT modelled, and recorded rather than left implicit (notes/GATE_RESEARCH_20261117.md §15.4): the nine army-carried actives (`AEfk`, `AHtb`, `AHtc`, `AOws`, `AOeq`, `ANcs`, `Afod`, `ACbz`, `ACfb` - each row writes `acdn`/`amcs`, i.e. needs an order the episode never issues), and `Apxf`/`AIfb`/`Atdg` (point volley, orb splash, periodic area - each needs a geometry or a per-body tick the episode does not hold for an army body). The bash bonus stays on the swing at the carrier's attack type: Hive 316271 types `Bash` as *Force* while `engine-external:bash`'s listener adds `Hbh3` to the swing, and the two registered sources disagree, so the port records the disagreement instead of choosing,",
            "engine pathfinding detail for story travel: the two walked legs are measured on the map's own `war3map.wpm` grid - `story::story_route_walk_on` charges 2,922.3465044792547 units (`lc`->`Sc` 2,491.8305349728957 at :81242/:81290 plus `jc`->`Oc` 430.5159695063587 at :81286/:81295) against the oracle's 2,766.5159695063587 chord (ordr/portals.py:149 straight_line_not_pathing) - so the corridor is charged; what stays engine-side is the engine's own search, collision radius, crowding and repath, none of which any member file encodes. Checkpoint 51 re-read the port's own half and closed it: the search under `crate::pathing` is now the metric optimum over the grid (A* with octile costs, `pathing::the_search_returns_the_walk_with_the_least_distance`), and every measured corridor is unchanged, which shows the straightener - not the search rule - sets these lengths (notes/GATE_RESEARCH_20261117.md §16). The `Sc`->`jc` snap is still charged zero travel because it is a `SetUnitPosition` snap rather than a walk (story_combat::the_walk_the_episode_charges_is_the_grid_corridor).",
        ],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "trait",
        fidelity: Fidelity::Partial,
        reason: "Step43 lane E: all 60 Kdt(12) trait-use rows are decoded and their ability-state transition is executable (ordr/traits.py TRAIT_HANDLERS / apply_use, parsed from each handler body by ordr/trait_use.py). Shared body: FOOD_USED<4 -> stop (djo :49411, test at :49414) and FOOD_USED-4 in every body, then IncUnitAbilityLevel / SetUnitAbilityLevel(...,2) / UnitAddAbility on GetTriggerUnit(), UnitRemoveAbility or SetPlayerAbilityAvailable(...,false). 12 non-standard bodies return create/replace/disable plans. Step36/38 clock evidence for the three tooltip-proc spells is unchanged. Rust step44: `MapData::traits` is `TraitBook::from_entries(script, entries)` and `env::use_trait` applies it to every row in the autonomous profile only (compat keeps exactly the three `SUPPORTED_TRAITS` keys, so the golden replay is unchanged). `apply_use` writes inc/set/add (nmo :62047-:62065, Aio :6339-:6356), `traits::handler_lifecycle` reads the cast removal from the body itself (HFo :14459, Aio :6352), the two Nv setters and the A04E row's own body write Nv=1 (:32674, :62058), and the A0TE tail hio :6324-:6338 raises A0RF to 2 (:6328-:6329; the Mto roll at :6333 is unreachable because :6349 writes A0TA to 20 first, so no draw is consumed). Rows with RemoveUnit+CreateUnitAtLoc are re-created at the same uid (cSo :37952-:37953, hbt :53970-:53971, G2o :13151/:13163, xPt :76877-:76878) and the body's ability writes replay on the new unit (:37962, :13157-:13159). FOUNDATION checkpoint 11 closed the former hero-write residual: `Attacker::hero` carries XP and STR/AGI/INT, the re-create bodies copy them (`env::HERO_COPY_HANDLERS`: :13152-:13156, :21881-:21885, :37954-:37958, :53972-:53976, :70067-:70071, :76879-:76883), `CQF` (`A0RS`, :8192-:8218) sets `PC`, pays `270*AA` and arms `AA=-11` (:8207-:8212), `TWF` (`A0KL`, :28641-:28642) adds 3000 XP, and `AIF` (:5394-:5411) raises `A0RU` and adds 10 STR/AGI/INT at hero level 20 on the `PC` hero (env::handler_tests::aif_adds_ten_to_each_attribute_at_hero_level_twenty). The old residual's `aCo` :35311-:35328 cite was wrong: `aCo` writes no hero stat. The body's `CreateUnit` summons join the army (`A19C` :55025, `A0SO` :61817, `A0VO` :10353, `A0PF`, `A1AQ`) and `j9F`'s create+`KillUnit` (:55664-:55669) is applied as a replacement. FOUNDATION checkpoint 50 (`Caps::CP50`) closes the four `A04M` writers this entry kept naming as the family's whole remaining spell-layer work, and all four now dispatch all 400 times: `h067`/`h0AF` (`vUF` :73878, the `h04O` trap whose `Apiv` row writes `Gho1` 0 - `Caps::ghost_rows`, so the 38,000-damage body never acquires and the engine gives it no target of its own either), `h049` (`cHo` :37738, `h056`'s `AHpx` order-only kit and `h05J`'s bare `Agho` plus its `A0J4` bash - `Caps::bash_damage`, whose four numbers are now resolved base-then-row), `h08M` (`sct` :69863, `h0CG`'s `AHpx`) and `h0CC` (`VPF` :31097, `h0CD`'s `AIcb` orb - `Caps::orb_corruption`, `Iarp` as an armour penalty on an **ordered** swing only). Checkpoint 51 (`Caps::CP52`) leaves that spell-layer list empty as well and moves the census to 259 of 272 handlers over the 400-dispatch sample (13 stop): it prices an undefined rawcode's creation, a **lane row's** `SetUnitX`/`SetUnitY` (as an across-track offset the presentation and every distance read share), a self-only attack-speed aura on an armed carrier, a carrier with two bash rows, a script dummy's `move` order, an `Aprg` purge (the dispel loop plus the row's own recovering slow), a unit-target cast past `aran` from a caster that cannot move, and a zero-damage `AHbz` blizzard. What the family still stands on is not the spell layer and was already recorded: the engine's own group order inside `GroupEnumUnitsInRangeOfLoc`, a blast's HP change landing at the next combat tick, the buff strip and the `A04M`-scaled damage formulas beside the writers, and the trait book's own rows - which is why the gate's `EXPECTED_OFF_GAPS` is unchanged. **Checkpoint 53 (2026-11-17, `Caps::CP53`) closes the gap under those formulas without moving the gate.** The writers are on-attack bodies, and the engine raises the attack event for a unit whoever owns it (`:86202`/`:86417`/`:86655` register `EVENT_UNIT_ATTACKED` as the player event, and each body tests `GetAttacker()`'s type through `tLt` :70779 via `ILt` :85273-:85278), so a script dummy's swing now dispatches its type's handler in the episode (`RoundCombat::spell_script_on_attack`, `Caps::dummy_on_attack`), with the dummy presented as its own body (`RoundCombat::script_attacker_unit`, `episode::script_body`) so the mana/life counters these bodies keep in `GetUnitState`/`SetUnitState` advance swing by swing. 71 of the 86 types `MapData::armed` admits now dispatch their handler cleanly with no rollback (the other 15 have none), and of the four writers named above **one is placeable today** - `h0CC` (`VPF` :31097: its percent-of-life and stored-real machines, and the mana-120 charge at :31105) - while `h049`, `h08M` and `h067`/`h0AF` stay unplaced because their own `uabi` rows are not priced (`A11O` `Arsg`; `A10K` `AUau`, `A10M` `AHab`, `A10O` `ANcl`; `A14L` `AEme`, `AInv`). Read against the script the four are also not one shape: only `cHo`'s `KHo` (:18111-:18117, `LEt(GetEnumUnit(),5)`) writes **`A04M`**; `sct`'s `GsF` (:14244) writes **`A04R`** (`oUt` :8096-:8101); `vUF` and `VPF` write neither and scale their damage from the map's own counters (`e0F` :49806, `BGo` :6859, `oro` :63439). The two other `UnitRemoveBuffs` sites (`lAF` :58496, `ppF` :64823) sit in machines of types outside `MapData::armed`, so no swing reaches them - measured, not assumed (notes/GATE_RESEARCH_20261117.md §18).",
        remaining: &[
            "A11Y pulse and phase effects wired (FOUNDATION checkpoints 12 and 14-D), other A04M writers are not: `env::use_trait` starts `o3o` on the `U6o` caster (:29503-:29504) and `RoundCombat::run_a11y` drives it on the game clock (.03 :62354, then .05/.15 :62387/:62396; blast on every tenth phase-1 entry :62361) against the lane bodies within 875 (:62359/:62380/:62391) of `LC`, with one `A04M` stack per blast target (`LEt` :5994-:5999 via `I3o` :15486; `Idef` from `war3map.w3a`, also read by the autonomous lane armour) and `350000*yto(1.,1.50)` CHAOS/NORMAL (:15487) at the map's `DefenseArmor` and chaos row (env::handler_tests::the_a11y_trait_drives_the_o3o_pulse_through_the_combat_clock). Bodies `F3o` admits (:11173, `A04M` 41+, turn speed not .49) are berserked by phase 1 `N3o` (:20994-:21014; `A11Z` `adur` 300 from w3a, damage taken +`A11Z_DAMAGE_TAKEN` 0.5 = CASC `Absk` `DataC1` in `_Balance/Custom_V0`/`V1`) and stunned/turn-locked by phase 2 `A3o` (:4629-:4639; `A0VF` `adur` 500, base `Awfb` targets `organic`), with marks timed at the timer expiry (env::handler_tests::a11y_phase_effects_berserk_stun_and_lock_a_deep_armour_break_body). Still open, and now named precisely (FOUNDATION 2026-11-17 census, re-measured at checkpoint 45): of the 272 on-attack handlers, 236 complete the 400-dispatch sample (`spell::SAMPLED_CLEAN`) and 36 stop (checkpoint 49). **Correction (checkpoint 44): the group `hft` walks is not empty.** `hft` (:6134-:6137) is `GroupEnumUnitsInRangeOfLoc(cO[Cft], loc, radius, filter)` plus `ForGroup(cO[Cft], code)`, where `Cft` is a **pooled** group index from the map's own allocator `K6F` (:5781-:5799) - not the player's hero group - and the enumeration fills it from the world's bodies. Pinned: `spell::tests::hft_walks_the_presented_bodies_and_its_a04m_write_lands_on_them` calls the script's own `hft` with its `LEt` callback and the `A04M` stack lands on every presented body inside the radius (the army body and both lane rows; the stage, out of range, takes none). What *was* empty is the **hero group** `cO[gv[p]]`, the one `xWo` (:77018-:77025) fills with an `A07O` hero of `Player(0)`; checkpoint 44 presents it as a world snapshot (`Caps::hero_group`, `SpellLayer::seed_hero_group`, at the slot `K6F` hands out, cleared and refilled from the presented bodies) so `ForGroup(cO[gv[p]], body)` - the six sites `:7717`, `:14635`, `:20722`, `:29420`, `:63866`, `:65197`, all `AddHeroXP` bodies - now walks real members (spell::tests::the_hero_group_is_xwos_a07o_hero_rule_presented_to_the_vm, spell::tests::for_group_over_the_seeded_hero_group_writes_a04m_on_every_member). The six bodies are `AddHeroXP` calls, which the port answers with the episode's own XP rule (`EpisodeState::hero_xp_group`) rather than through the VM, so no number moves from the presentation alone. What still blocked the `A04M` writers upstream of `hft` was their own bodies; **checkpoint 50 closes the last four of them** (see the end of this entry): `h05B` `CTt` :8386 stopped at `UnitAddAbility A0CA on a dummy` (checkpoint 47's sleep write finished it) and `h067`/`h0AF` `vUF` :73878 at the `h04O` kit and an `h088` never ordered (checkpoint 45 removed this entry's third blocker: `h0AI` `pSo` :64254 now casts its `acidbomb` - `Caps::order_payloads` - and dispatches). Checkpoint 44 also models a **script dummy's own auto-attack** (`Caps::dummy_attack`): a type whose payload is its weapon (`MapData::spell_armed_dummies`; 43 types, 9 of the census's 22 armed `hrif` children - `h076`, `h077`, `h078`, `h05D`, `h06N`, `h06O`, `h07G`, `h088`, `h08H`) is created, and the `attack` order a handler gives it becomes `Effect::ScriptAttack`, a channel the episode charges one swing per `ua1c / (1 + Σ Isx1)` on the combat clock (episode::tests::a_script_dummy_swings_on_the_lane_at_its_weapon_interval). Two handlers finish (200 -> 400 each: `H09F` `uGF` :71686, `H0BT` `TGF` :28454). An armed dummy the script never orders, and an armed type whose second row the port cannot price, keep refusing - `h02N` (`puo` :65014, `h05D` never ordered), `h05A` (`put` :65051, `h076`/`h077`), `h049` (`cHo` :37738, `h056`/`h05J`'s `AHpx`/`AHbh`), `h08M`/`h0C2` (`h0CG`'s `AHpx`), `h0CC` (`h0CD`'s `AIcb`), `h039` (`e07F`'s `A051`+`A07E`), and the `Apiv` row that keeps `h04O` out - so the armed group stands at 8 handlers, down from 19. The 48 stop at (a handler can appear in more than one group, so the counts do not add up to 48): 8 on an armed dummy (named above), 10 on eight `UnitAddAbility` rows (`A0CA`, `A0QD`, `A0SL`, `A086`, `A08O`, `A03O`, `A0SG`, `A10X`), 15 on six order payloads (`purge` 5, `blizzard` 3, `stampede` 3, `clusterrockets` 2, `selfdestruct` 1, `silence` 1), 7 on a script unit's death or move (`KillUnit` of a world unit 3, `IssueTargetOrder attack` to a world unit 1, `SetUnitX` on a lane body 2, `IssuePointOrderLoc move` to a dummy 1), 3 on `dreadlordinferno out of range`, and 1 body stat (`SetUnitAbilityLevel AIsr`); the `A04M`-scaled damage formulas beside the writers (e.g. :6889, :9266-:9267, :20374-:20378, :63249) run in the same bodies and stay unmodelled with them; blast targets are taken in line order (the engine's `GroupEnumUnitsInRangeOfLoc` order is not documented in any registered source); a blast's HP change lands at the next combat tick (<= dt after the expiry); `N3o`'s `UnitRemoveBuffs(s3o,false,true)` (:21005) strips the row's landed negative buffs since FOUNDATION checkpoint 17 (an `A0VF` stun that outlived its `B07S`, dummy `firebolt` stuns and `slow`s; episode::tests::a_negative_buff_strip_lifts_a_lane_stun); FOUNDATION checkpoint 45 (`Caps::order_payloads`) prices six of the payloads that kept those handlers unported, each from its own `war3map.w3a` row and a registered engine source: `fanofknives` (`AEfk`: `Efk1` to at most `Efk3` bodies inside `aare`, a cast over `Efk2` refused, typed `Enhanced`), `chainlightning` (`AOcl`: `Ocl1`, then `Ocl2 - 1` jumps inside `aare` each times `1 - Ocl3`, the engine's own random choice among the candidates - Warsmash `CAbilityChainLightning`), `acidbomb` (`ANab`: `Nab4` at the cast, `Nab3` armour for `adur`/`ahdu`, and `Nab5` every `Nab6` for the same duration as an `Effect::Dot` channel on the combat clock), `faeriefire` (`Afae`: `Fae1` armour for `adur`/`ahdu`, no damage), and `howlofterror`/`roar` (`Acht`/`Aroa`: `Roa1` as a damage-dealt fraction on the bodies `atar` names, read where the port computes an army body's own attack). Two `BuffKind`s carry the new numbers (`Armor`, `Damage`) and the episode reads the armour one at every site it prices a row's armour. Nine handlers finish (215 -> 224, nothing dropped): `h00T` `xRo` :76961, `h022` `vRo` :73846 and `h08O` `cro` :38429 (`fanofknives`), `h01R` `IEo` :15868 (`chainlightning`), `h0AH` `DCo` :9042 and `h0AI` `pSo` :64254 (`acidbomb`), `h06X` `ipo` :55413 (`faeriefire`), `h03E` `XEo` :32831 (`howlofterror`) and `h036` `b9F` :36351 (`roar`). Residuals recorded rather than guessed: a lane row's own attack damage is no number the port computes, so a `Damage` buff on one moves nothing; which bodies an `Efk3` bound leaves out when more are in range is the engine's own group order (unregistered), so the port takes them in world order - the reading the `A11Y` blast already records; the chain's jumps and the acid's ticks land with the cast rather than at the engine's own spacing (0.25 s, `Nab6`), the timing residual the carrion wave and the bolts already record. What still keeps the other payloads out, each with the reason its row cannot be priced: `purge` (5 handlers) - the slow's magnitude is the base buff `Bprg`'s, and the map's `war3map.w3h` overrides carry only presentation fields (`frac`/`ftip`/`fube`), so no registered source states the movement factor the cast applies; `blizzard` (3) - the base's `targs1` is `_` and no map row writes `atar`, so the bodies a wave hits are not stated, and the wave interval is the ability's casting time plus an engine constant only a reimplementation states; `stampede` (3), `clusterrockets` (2) and `silence` (1) - their field sets (`Nst1`-`Nst5`, `Ncs1`-`Ncs4`, `Nsi1`/`Nsi3`) are decoded by no registered source, and a silence's own effect (a body cannot cast) has no term in a port whose lane rows cast nothing; `selfdestruct` (1) - `Asds`'s `Dda1`-`Dda4` are not a field set any registered source decodes. Checkpoint 46 removed one of them (see the checkpoint-46 note at the end of this entry). The seven `UnitAddAbility` rows that still stop a handler are the same wall: `A0SL` (`ANbr` \"Battle Roar\", whose `Nbr1` the vendored common.j names `ABILITY_RLF_DAMAGE_INCREASE` but whose base value 10 cannot be a fraction, so the port cannot say whether the engine adds it flat), `A086`/`A03O` (`ACfl`, whose rows write `Ocl1`/`Ocl2` - fields the `ANfl` base does not carry, so the numbers the engine reads are the base's and not the row's), `A08O` (`Apxf` Phoenix Fire, passive and self-firing), `A0SG` (`AHbn` Banish), `A0CA`/`A10X` (`AUsl` Sleep) and `A0CX` (`AHbh` Bash): each needs a payload (an aura channel, a sleep/ethereal state, a self-fired periodic hit, a bash roll) whose numbers or field semantics no registered source states. The `base_abilities.json` dump the `spell_casts` base rows were first read from is absent from the tree, so a row whose payload needs a base number the map does not write is refused instead of filled in; the base numbers the six payloads above do read are recorded verbatim in `docs/engine-external-evidence.md` (`engine-external:ability-data-rows`); buff polarity is engine-approx (no registered source tabulates it). FOUNDATION checkpoint 15: the spell layer applies `A04M` level writes from interpreted handlers, but none of the 20 ported on-attack handlers is an `LEt` writer (0 of the 65 `LEt` call sites in on-attack handler closures), so this count is unchanged. **Checkpoint 46 (2026-11-17, `Caps::CP46`) removed four walls and finished no handler - 224 -> 224 over the 400-dispatch sample, nothing dropped.** The three answers: (1) an `ACac` (`Cac1`) command aura on a script dummy (`Caps::dummy_command_aura`) - `Cac1` is `ABILITY_RLF_ATTACK_DAMAGE_INCREASE_CAC1` (vendor/common.j :8781) and the port already reads it as a damage-dealt fraction for the One Piece grants (`episode::data::DataAura`), so an admitted row is an `AuraSource::damage` read where the port prices an army body's own attack or a script dummy's swing; `A0QD` (:52711) is the row a handler writes; (2) `holdposition` on a script dummy (`Caps::dummy_order_hold`), the body rule checkpoint 26 took, kept on the VM's own unit (`XVt` :33104 -> `fPt` :5224); (3) `KillUnit` of a **lane row** (`Caps::body_kill`), which is the port's own lane death route (`Effect::Life` 0). Measured effects: `H096`/`H0BN` (`gJo` :52664) 168 -> 336 of 400 on their freed `A0QD` dispatch and stop on their own `purge`; `h04D` (`XVt` :33104) moves from `holdposition to a dummy` to its `h08H` never ordered; `h040`/`th088`/`h06H` move from `KillUnit of a world unit` to the kind their target actually is - `h0CB` kills an **army body** (a new, sharper message: `KillUnit of an army body`) and `h040`'s own kill is a lane row, after which its next wall is a `CreateUnitAtLoc` of rawcode 0. The remaining walls are now named one per handler in `rust/notes/GATE_RESEARCH_20261117.md` §9, and the RLF table the batch found in `vendor/common.j` (`Usl1` STUN_DURATION, `Hbh1`/`Hbh3` CHANCE_TO_BASH/DAMAGE_BONUS, `Hbn1` MOVEMENT_SPEED_REDUCTION_PERCENT, `pxf1`/`pxf2` INITIAL_DAMAGE/DAMAGE_PER_SECOND, `Nbr1` DAMAGE_INCREASE) is what the next checkpoint can read numbers from; none of those payloads is priced here because a row's own field name is not a statement of the *shape* the engine applies it in (flat or fraction) and the map writes no base row. **Checkpoint 47 (2026-11-17, `Caps::CP47`) prices the four RLF names the checkpoint-46 note left open and finishes three handlers - 224 -> 227 over the 400-dispatch sample, nothing dropped.** (1) `AUsl` Sleep (`Caps::sleep`): a stun of `Usl1` that **ends on the first damage the body takes** (Warsmash `CUnitDefaultSleepListener` removes every `SLEEPING` state-mod buff on any damage), kept as `BuffKind::Sleep`, read by the lane walk and the army's own attack gate, and woken in `EpisodeState::note_hit`; the map's `A0CA`/`A10X` write `Usl1` and `adur`/`ahdu` to the same number. (2) `AHbh` Bash (`Caps::bash`): the proc Warsmash's `generalPassives` entry rolls on the carrier's swing - `[0,100)` against `Hbh1`, `1 + Hbh2` on the swing, `Hbh3` added, then `adur`/`ahdu` of stun - admitted as a **write** only for the pure-stun shape (`A0CX`), and rolled inside `run_script_attackers` on the channel the armed dummy already charges. (3) `AHbn` Banish (`Caps::banish`): the engine's ethereal state for `adur`/`ahdu` - `1 - Hbn1` movement, no attack, the `EtherealDamageBonus` table's 1.66 on spells and magic (the stock row the map's `war3mapMisc.txt` does not override) and nothing from a normal-damage-type physical hit (Warsmash `CUnitDefaultEtherealDamageModListener`) - as `BuffKind::Ethereal` and `EpisodeState::spell_ethereal_taken`. (4) `Apxf` Phoenix Fire (`Caps::phoenix_fire`): the carrier fires by itself, once per `acdn` at **every** body inside `aare` its `atar` allows, for `pxf1` (Warsmash `CAbilityPhoenixFire.onTick`; `pxf2` is unused there and 0 on the map's row), kept as `Effect::PhoenixFire` -> `EpisodeState::spell_phoenix` -> `RoundCombat::run_phoenix_fires`. Handlers finished: `h083` (`n7o` :61326, 200 -> 400), `h037` (`VNF` :31071, 0 -> 400) and `h014` (`XMt` :33030, 348 -> 400). `h05B` (`CTt` :8386) still stops - now on its timer's own `h06H`, checkpoint 44's fail-closed acquisition rule - and `h0C2` (`nLF` :61694) on `BlzGetUnitArmor`. Residuals recorded rather than guessed: the map's banish is aimed only at the player's own army body, whose damage the port does not model, so the ethereal damage table has no landing site in the map's own use and the army's attack on a lane row is not zeroed (banish is never aimed at a lane row); a phoenix volley also reaches the army body the carrier stands on, which is the same `dropped_army_hits` residual every script damage to an army body has; and the map-data kit table (`spell_dummy_kits`) is built from `CastKind` alone, so a type whose kit carries an `AUsl`/`AHbn` row is placed even under an older cap set. **Checkpoint 48 (2026-11-17, `Caps::CP48`) answers the engine's own armour getter and prices the `Asds` self-destruct - 227 -> 229 over the 400-dispatch sample, nothing dropped.** (1) `BlzGetUnitArmor` (common.j :27000: \"Returns TOTAL amount of armor a unit has, including bonus (green) armor from auras, buffs, agility and items\") is answered from the **one** lane armour sum every damage site now reads (`EpisodeState::lane_armor`: the row's own `udef` number, its `A04M`/`A04N`/`A04O`/`A04P` ladders, an armour-cut buff and any dummy's `AHad` aura), which is also the value the world snapshot carries (`WorldUnit::armor`); the six sites that used to carry their own copy of part of that sum (the army's lane hit, the armed dummy's swing, the phoenix volley, the acid tick, the `A11Y` blast and `spell_bridge`'s lane hit) now share it, so one body can no longer be hit at two different armours on one tick. A read of an **army** body (whose defence the port prices nowhere) and of a **script unit** (whose armour would be its type's `udef` through a base-SLK fallback the port does not hold) keep refusing. `h0C2` (`nLF` :61694) finishes 0 -> 400 on it. (2) `Asds` (`Caps::self_destruct`): a unit-target order whose payload is the blast around the **caster** - `Dda2` (full damage) inside `Dda1` (full radius), `Dda4` outside it, times `Sds1` on a building - typed `CAttackType.SPELLS`/`CDamageType.DEMOLITION` (Warsmash `CAbilityKaboom`, and the vendored common.j names all five fields), with the caster killed as `doEffect` does; the map's `A03A` writes `Dda1` 500 / `Dda2` 10000 / `Sds1` 1 and `A07D` 500 / 500000 with no factor. `h027` (`AWF` :5973) finishes 360 -> 400. Residuals recorded rather than guessed: the engine's cast-range check on a self-destruct (its `aran` is the base `Asds` row this tree does not ship, and Warsmash adds a hardcoded 128 to it), the `canReach` collision term of its blast (the port measures point distance, as every other area cast does), a self-destruct hit on an army body (`dropped_army_hits`), and the six walls that stay: `purge` (5), `blizzard` (3), `stampede` (3), `clusterrockets` (2), `silence` (1) and `selfdestruct`'s siblings (`A0SL`'s `Nbr1` roar, whose DataA is `ALLATKPCT` in Warsmash and 70000 in the map row - the two readings differ by five orders of magnitude and neither is the engine's own base row), `AIsr`'s base ladder, `SetUnitX` of a lane row, `IssuePointOrderLoc move` to a dummy, `KillUnit` of an army body and `dreadlordinferno out of range`. **Checkpoint 49 (2026-11-17, `Caps::CP49`) answers four of those walls and finishes seven handlers - 229 -> 236 over the 400-dispatch sample, nothing dropped** (`rust/notes/GATE_RESEARCH_20261117.md` §12). (1) `SetUnitAbilityLevel` of a row the body does not carry is the engine's own no-op (`Caps::level_noop`, common.j :17788): the map's one `AIsr` site writes a row no body of this map has, and the refusal it replaces was chasing a per-level ladder the level never reaches. (2) A `dreadlordinferno` point order past the row's `aran` is a walk into range and then the cast (`Caps::inferno_approach`, Warsmash `CAbstractRangedBehavior`/`CBehaviorMoveIntoRangeFor`), with the walk charged straight-line at the caster's `umvs` and the stun landing at the arrival; a 0-speed caster never arrives and the cast never happens, which is the shape all three of the map's remaining inferno sites have. (3) `KillUnit` of an **army body** is a death (`Caps::army_kill`, common.j :16810): the body's presented life becomes 0 and the episode drops it from the army before the next tick's attacks, and the map's own handlers are exactly that mechanic (the attacker sacrifices itself). (4) An armed script dummy the handler never orders now acquires the **first** candidate the presentation hands it (`Caps::dummy_acquire`, Warsmash `CUnit.autoAcquireAttackTargets`/`AutoAttackTargetFinderEnum`) instead of rolling the dispatch back; the engine's `targs1` filter is the answer's named residual. Finished: `h02N` (`puo` :65014), `h04A`/`h0AV` (`XHt` :32906), `h04D` (`XVt` :33104), `h05B` (`CTt` :8386), `h06A` (`ypF` :78547) and `h088` (`nUF` :61730). The 36 that remain stop on the walls §12.3 names, and the two that stay refused on their own reasons are `SetUnitX` of a lane row (a one-number track cannot hold an off-track write) and `IssuePointOrderLoc move` to a dummy (a free march needs a per-dummy tick). What this family still needs is unchanged in kind: the `A04M` writers' own bodies among the handlers that stop (`h067`/`h0AF` on `h04O`'s `Apiv`, `h049` on `h056`/`h05J`, `h08M` on `h0CG`, `h0CC` on `h0CD`) - each a dummy kit the port does not admit, not a missing engine rule. **Checkpoint 53 re-read the same four against the script and moved the wall one step in: what they needed was not a kit but a swing.** The engine raises the attack event for a dummy; the episode did not. `Caps::dummy_on_attack` now dispatches the dummy type's handler on its swing, so `h0CC` (`VPF` :31097) runs its own machine in the combat loop - its mana counter, its percent-of-life `BGo` :6859 / `oro` :63439 branches and its stored-real `WLF` :32036 branch all reach the lane row it hit - and the three others are blocked one layer earlier, at placement: `h049` carries `A11O` (`Arsg`), `h08M` carries `A10K` (`AUau`), `A10M` (`AHab`) and `A10O` (`ANcl`), and `h067`/`h0AF` carry `A14L` (`AEme`) and `AInv`, so `MapData::spell_armed_dummies` still refuses to place them and no channel can form. Of the four, read one by one, only `cHo`'s `KHo` (:18111-:18117) writes A04M at all (`LEt(GetEnumUnit(),5)` inside `hft(CHo,800.,...)`); `sct`'s `GsF` :14244 writes **A04R** (`oUt` :8096-:8101), and `vUF`/`VPF` write neither and scale their damage with the map's own counters - so the entry's own label covered two ladders and two counter-scaled formulas, not four `A04M` writers. The two `UnitRemoveBuffs` sites outside `N3o` (`lAF` :58496, `ppF` :64823) are in machines of types outside the armed table, so no swing reaches them; that is measured by `script_swing_cp53_report` (86 armed types, 71 clean, 15 without a handler, 0 rollbacks) rather than asserted. notes/GATE_RESEARCH_20261117.md §18 has the ledger. **Checkpoint 54 (2026-11-17, `Caps::CP54`) settles the six `uabi` rows those three types carried and places them - 64 more armed types (86 -> 150), no sample movement (259, same order), and the family's two remaining stacks reach the lane.** Read one by one from the map's own text and the registered data (`docs/engine-external-evidence.md` `engine-external:trait-button-row`, `:channel-row`, `:inventory-row`, `:regen-auras`, `:friendly-attack-aura`): `A11O`/`A14M` (`h049`/`h067`) are `Arsg` **trait buttons** (`war3map.wts` TRIGSTR_3467 'T특성강화', TRIGSTR_3475 '- 코스트 : 특성포인트 4'; `Kdt(12,$4131314f,Xtt)` :82462, `Kdt(12,$4131344d,d9t)` :82398) - `Arsg` is Rexxar's Summon Misha, an active whose order is `spiritwolf` and which no site issues, so `ORDER_ONLY_BASES` gains `('Arsg','spiritwolf')`; `A10O` (`ANcl`, 'Illidan - Channel') is the engine's own do-nothing active (`DataF1` `channel`, `Ncl2`/`Ncl3` UI options, order `channel`), added the same way; `A14L` (`AEme`) is the `h067`<->`h0AF` metamorphosis pair, a cast the port already models and refuses on a non-hero body (`WorldHost::metamorphosis`), so a morph row is a kit entry; `AInv` is the stock Inventory marker (no per-level data at all) and the port models no item state; `A10K` (`AUau`, 'Death Knight - Unholy Aura') and `A10M` (`AHab`, 'Arch Mage - Brilliance Aura') are the two **friendly regeneration** auras, priced from the field names the vendored JASS hints carry - `Uau2` `ABILITY_RLF_LIFE_REGENERATION_INCREASE_PERCENT` (a fraction of the body's own `uhpr` rate) and `Hab1` `ABILITY_RLF_MANA_REGENERATION_INCREASE` (a flat mana/s) - as `AuraSpec`/`AuraSource` deltas read where the port keeps a pool (`EpisodeState::spell_life_now`/`spell_mana_now`, `spell_bridge`'s script-body presentation), under `Caps::dummy_regen_aura`; and `A10J`/`A0J8`/`A0D1` (`h08M`/`h049`/`h067`, plus `A0VM` on `e0AE`) are the **friendly attack-speed** `AOae` shape (`Oae1` 0, `Oae2` 0.3/0.45/0.15, `atar` self+friend), priced on the carrier's own interval and on an army body's cadence inside `aare` (`EpisodeState::spell_aura_attack_speed`), under `Caps::friendly_attack_aura` - a **self-only** row (`A1CU`) stays `spell_self_auras`' and is not emitted as an area. With `h049` and `h08M` placeable their swings reach the two writers: `cHo`'s `hft(CHo,800.,...)`/`KHo` lands five `A04M` levels on every lane row inside 800 of the body it struck (episode::tests::a_swinging_h049_body_lands_the_map_five_a04m_stacks_on_the_lane) and `sct`'s `Z`->`Lct`->`GsF` machine lands one `A04R` level 0.4 s later (episode::tests::a_swinging_h08m_body_lands_the_map_a04r_stack_on_the_lane). Measured: `script_armed_cp54_report` (150 armed, 64 opened by this checkpoint) and `script_swing_cp53_report` over the same table (128 clean, 22 without a handler, 0 rollbacks); the 272 x 400 pin was re-measured in slices and is unchanged (`SAMPLED_CLEAN` 259, same order) because no handler of the sample creates one of the new types. Residuals recorded: a lane row's own attack cadence and pool are no numbers this port keeps, so the friendly auras are priced on the carrier and on an army body only; the two regeneration rows' shapes follow the field names, while the map's own tooltip (TRIGSTR_3600) reads `Uau2` 2.0 as a flat +2; and the map-data tables (`ORDER_ONLY_BASES`, the aura tables, `spell_armed_dummies`) are not gated by `Caps`, so a reverted cap set still sees the new classes. notes/GATE_RESEARCH_20261117.md §19 has the ledger. **Checkpoint 55 (2026-11-17, `Caps::CP55`) closes the last thirteen walls of the 272-handler table - the `trait`/`advance` families' own spell-layer list is empty and the sample is 272 of 272, same order.** The eight answers, each behind its own field and each from a public source the tree did not have (OpenWarcraft3's `ANst`/`ANcs`/travelling-wave pages, ScrewTheTrees' retail-tested ability document, Tasyen's field test, the `AbilityData.slk` base rows and the vendored `common.j`): a `stampede` point cast with `Nst3` 0 (`Caps::stampede`); a `clusterrockets` point cast as `Ncs1` per body per `Ncs2` over `Ncs6`, a wave held to `Ncs4 / n`, `Ncs5` on a building and `adur` of stun on the ground victims (`Caps::cluster_rockets`); a `silence` whose `Nsi1` 0 blocks no channel and whose `Nsi3`/`Nsi4` are **signed** speed fractions (`Caps::silence`, `BuffKind::Speed`); a `blizzard` whose waves carry damage - `Hbz1` waves of `Hbz2`, `acas` apart, `Hbz6` per wave, `Hbz4` on a building and every body in `aare` because the base's `targs1` is `_` (`Caps::blizzard_damage`); `battleroar`'s `Nbr1` as a **flat** damage increase (`Caps::battle_roar`, `BuffKind::FlatDamage`, added to an army body's own swing before every multiplier - the reading Warsmash's `ALLATKPCT` and the retail test disagreed on, settled by the stock row's 10); a `forkedlightning` as the `AUcs` corridor with `Ocl2` as a **target count** rather than a damage cap (`Caps::forked_lightning`); `MultiboardGetItem` as a view handle and the family's writes as presentation (`Caps::multiboard_item`); and the attack order to a world body with its explicit `goalentity` kept on the body's order (`Caps::body_attack_order`, `VmUnit::order_target`, read before `Caps::dummy_acquire`). The thirteen handlers that move are the ones §17.3 named: `H08U`/`H0C1`, `H0AM`/`h04P`, `h08R`, `h01P`, `H099`/`H0C9`, `h00Q`/`h024`, `h040` and `h06H`. Residuals recorded rather than guessed: the blizzard's ~0.9 s shard-fall delay, the rockets' scatter and launch frames, the engine's group order inside a wave, the flag bits of `Nsi1` beyond 0 and 8, four machines that now reach their own cast's range check on the episode's lane presentation (`H099`/`H0C9` 145 of 600 ticks, `h00Q`/`h024` 28/56), and the fact that `A0SL`'s own `atar` requires the sapper class, which no army type of this map carries - the roar is priced and lands on no presented body. notes/GATE_RESEARCH_20261117.md §20 has the ledger.",
            "out-of-episode (:27634 the `$30d40 + (A04M level - 1) * $2710` rider is kept signed because `GetUnitAbilityLevel` reads 0 when absent, so the absent-`A0S8` case really produces 190000; pinned by traits::a0s8_rider_matches_the_map_arithmetic): the 34 state_only rows' grants/increments/summons all execute through `MapData::traits` -> `TraitBook::apply_use` plus `env::use_trait`'s create/replace branch, and the four decodable effects above now change modelled numbers instead of only granting state",
            "out-of-episode (:64272 the 14.25% roll is `if Mto(1,$190)<=57 then` inside `pSo`, registered on the unit by `OcF($68304149,Q4)` at :81793 rather than through `Kdt(12)`, and :64339 sits in the `else` of `if dCo then` where `dCo=false` at :64276 is the ABSENT-`A0S8` case; pinned by traits::the_a0s8_attack_proc_is_the_h0ai_unit_rule_not_the_trait): the seven TRAIT_SKILLS rows carry their decoded numbers and no new proc follows from them, because `trait_procs` reads only the chance/damage/radius/hits keys and none of those rows has a chance key",
        ],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "trait_engineering",
        fidelity: Fidelity::Full,
        reason: "Pqt :24731-:24775 (registration Jxt=Pqt :80596): the navigation gate is K6F() and the handler rejects when fewer than 2 random wisps are held (`if iqt<2 then` with the '필요 개수 : 2개' message, :24738-:24743) and when LUMBER < 1 (:24744-:24749); it then walks the player's units and removes two wisps plus one lumber before granting the trait point. The env requires navigation=='특성공학' with held_wisps>=2 and wood>=1 in the mask, and the action spends exactly two held wisps and one wood for one trait point.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "warehouse",
        fidelity: Fidelity::Full,
        reason: "창고로 이동 (A07Y tip) / 창고 나가기 (A0TJ tip) / 자동꺼내기 (Pho). Commons stamp A07Y or A0TJ by Ao[p] (:8153,:22453,...). WNF :32072-:32090 undead: FtF :5200 instant SetUnitX/Y to uW centre Y-225, swap to A0TJ, holdposition; jNF :55750-:55765 restores A07Y at uW centre. Env actions warehouse:store:<uid> / warehouse:take:<uid>; lane combat skips A0TJ units. warehouse:ao_toggle runs the Pho gate the map runs: Pho :24505-:24515 rejects unless the selected h06J lies inside MW[player] (:24511), then :24516 flips Ao[p]; MW is assigned in yio :85927-:85930 from Ri/Xi/gi/Zi :81235-:81238 and the selector is created at the MW centre (:10665), so the gate accepts every reachable env state. Step43: the last residual (non-undead A07Y->eW branch, WNF :32084-:32086) is modelled and provably unreachable because every raw the env can store/take is UV and every UV unit is undead in w3u utyp. Fusion nCF/v6t Oj placement for A0TJ casters already cited.",
        remaining: &[],
        engine_external: &[],
        isekai_only: false,
    },
    Spec {
        id: "wildcard",
        fidelity: Fidelity::EngineApprox,
        reason: "Step43: A09C (anam 와일드카드-특별함, tip [와일드카드]) RcF :26721-:26762 via Kdt(12). war3map.w3a A09C: aran=99999 at all 4 levels (base ANcl Rng1 500 overridden - no range check can bind), Ncl2=1 unit target, atar air,ground,invulnerable (no ownership filter), acdn=5.0, no amcs. Legality RcF :26733 (owner is Player(7) or the caster) and :26741 (A0BA>0 or raw h01C/h015). Targets: own special units AND the Player(7) Hv board (USF :29747-:30089 -> timer :85369-:85371 -> Aw=feo :79262 -> tQ :84049 -> kvt=USF :80845; no dx/pv gate): 30 Hv raws carry A0BA plus h015/h01C = 32 legal raws, h010 illegal (ordr/wildcard_board.py). Clone = CreateUnit(Player, target type, player start) :26749 + holdposition :26750, charge level-1 or UnitRemoveAbility :26753/:26755. The earlier \"board filled by ISF :15993 in dx(이세계) only\" was wrong: ISF is a different board (wv[0..13], no A0BA). Step38 game clock (ordr/game_clock.py, autonomous profile, event step mode): the Kdt(12) handler runs at SPELL_EFFECT (gdt :53120 on EVENT_PLAYER_UNIT_SPELL_EFFECT :85466), i.e. order + w3a acas + caster w3u ucpt (base SLK values where the map does not override, engine-external); acdn starts at the effect and gates the mask ('cooldown'); a move/stop order before the effect cancels it; 'wait' advances the clock to the next landing/cooldown end. A09C acas=2.0 (war3map.w3a), acdn=5.0. UNVERIFIED (403): the casting-clock quotes (acas precedes the effect, a stop/move order cancels a pending cast, ucpt elapses before the effect, acdn starts at the effect) came from two Hive pages that return HTTP 403 from this host on re-check 2026-11-10; they are not carried in engine_external and are not counted as evidence. The base-SLK mirror entry above is registered and was re-fetched HTTP 200 (828,697 bytes) on 2026-11-10, so the family stays engine-approx on that entry alone.",
        remaining: &["base values for fields the map does not override"],
        engine_external: &[(
            "https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)",
            "AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd 0.5, others 0.",
            "base values for fields the map does not override",
        )],
        isekai_only: false,
    },
];

/// The full catalog, one [`Family`] per action family (65).
pub fn catalog() -> Vec<Family> {
    SPECS
        .iter()
        .map(|spec| Family {
            id: spec.id,
            fidelity: spec.fidelity,
            reason: spec.reason.to_owned(),
            remaining_unmodelled: spec
                .remaining
                .iter()
                .map(|item| (*item).to_owned())
                .collect(),
            engine_external: spec
                .engine_external
                .iter()
                .map(|(url, quote, residual)| EngineExternal {
                    url: (*url).to_owned(),
                    quote: (*quote).to_owned(),
                    residual: (*residual).to_owned(),
                })
                .collect(),
            isekai_only: spec.isekai_only,
        })
        .collect()
}

/// True when the catalog holds exactly [`FAMILY_COUNT`] families with unique ids.
pub fn catalog_is_intact() -> bool {
    if SPECS.len() != FAMILY_COUNT {
        return false;
    }
    let mut seen = HashSet::with_capacity(SPECS.len());
    SPECS.iter().all(|spec| seen.insert(spec.id))
}

/// `isekai-only` string markers. The scope rule is a filter over the audit text, never a
/// reachability check: an item tagged with one of these is dropped from the Off-mode remainder.
const ISEKAI_ONLY_MARKERS: &[&str] = &[
    "isekai-only",
    "dx(이세계)",
    "(이세계)",
    "dx only",
    "unless dx",
];

/// `compat-only` string markers. The mirror image of [`ISEKAI_ONLY_MARKERS`]: an item reachable
/// only through the `control_mode == "legacy"` automation that the policy profile replaces. A
/// training or evaluation run is always `control_mode == "policy"` (`EpisodeConfig` validates
/// that for the autonomous profile), so these items cannot arise in the run the gate guards.
const COMPAT_ONLY_MARKERS: &[&str] = &["compat only", "compat-only"];

/// Casefold and drop every non-alphanumeric character (the R2 normal form).
fn normalize(text: &str) -> String {
    text.chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Drop all whitespace. The evidence document wraps one long URL across two lines, so a URL is
/// checked against the document with whitespace removed on both sides.
fn strip_whitespace(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

/// The first whitespace-delimited token of a `url` field (catalog fields may carry a parenthetical
/// source note after the URL).
fn url_token(url: &str) -> &str {
    url.split_whitespace().next().unwrap_or("")
}

/// Is the audit item tagged as isekai-only? A plain string filter over [`ISEKAI_ONLY_MARKERS`].
pub fn is_isekai_only(item: &str) -> bool {
    ISEKAI_ONLY_MARKERS
        .iter()
        .any(|marker| item.contains(marker))
}

/// Is the audit item reachable only through the compat profile's own automation?
///
/// Same contract as [`is_isekai_only`]: a text filter, not a reachability proof. The caller is
/// [`family_blocks`], which only consults it when a training run cannot use the compat path.
pub fn is_compat_only(item: &str) -> bool {
    COMPAT_ONLY_MARKERS
        .iter()
        .any(|marker| item.contains(marker))
}

/// Marker prefix for a residual the map executes but the episode can never observe.
///
/// The tag is not self-certifying: [`family_blocks`] only honours it through
/// [`out_of_episode_is_pinned`], which requires the catalog entry to carry a `:line` reference
/// *and* a `pinned by` clause naming a test that is registered in [`VERIFIED_PINS`], so a bare
/// label or a fabricated test name cannot scope a real gap away.
pub const OUT_OF_EPISODE_TAG: &str = "out-of-episode";

/// The tests a `pinned by` clause is allowed to name.
///
/// A pin is a symbol, not a string: every name here is checked against a real `fn` declaration by
/// [`every_registered_pin_exists_as_a_test_function`]. Adding a name to a residual's `pinned by`
/// clause without adding it here makes the residual block its family, and adding it here without a
/// real test fails the suite.
const VERIFIED_PINS: &[&str] = &[
    "berry::every_unit_add_ability_raw_is_defined_except_the_seventh_wing_slot",
    "berry::the_cet_tier_cannot_change_a_purchase",
    "berry::the_ritual_payout_is_the_only_observable_effect",
    "berry::the_one_piece_reward_is_the_whole_zero_transition",
    "berry::save_code_and_point_boxes_have_no_input_path",
    "berry::the_klo_frame_refresh_is_ui_only",
    "berry::iv_reaches_only_the_data_free_aimp_row_a0vn",
    "env::handler_tests::parse_glyph_needs_the_anchor_inside_region_ei",
    "env::handler_tests::the_fourteenth_search_pays_the_treasure_hunter_lumber",
    "story_combat::the_map_deals_no_magic_damage_so_def5_is_unreachable",
    "pathing::the_lane_can_walk_to_the_story_entry_but_not_to_the_exit",
    "clock::lane_combat_has_no_order_id_consumer_and_the_map_never_patrols",
    "pathing::two_units_at_different_positions_walk_the_same_polyline",
    "pathing::the_four_measured_legs_are_the_grid_numbers",
    "traits::a11y_pulse_is_the_o3o_phase_machine",
    "traits::aco_grants_match_the_body",
    "traits::a0s7_dot_decodes_the_ability_row",
    "traits::a0pq_and_a0d6_decode_their_rows",
    "traits::a0s8_rider_matches_the_map_arithmetic",
    "traits::the_a0s8_attack_proc_is_the_h0ai_unit_rule_not_the_trait",
];

#[cfg(test)]
mod pin_registry_tests {
    use super::*;

    /// Source of every file a pin may name, keyed by the module prefix the pin uses.
    ///
    /// `include_str!` rather than a runtime read so a pin cannot be satisfied by a file that
    /// happens to exist on the test host: the bytes are fixed at build time.
    const PIN_SOURCES: &[(&str, &str)] = &[
        (
            "berry",
            include_str!("../tests/scenarios/berry.rs"),
        ),
        (
            "berry::tests",
            include_str!("berry.rs"),
        ),
        (
            "pathing",
            include_str!("../tests/scenarios/pathing.rs"),
        ),
        (
            "clock",
            include_str!("../tests/scenarios/clock.rs"),
        ),
        (
            "traits",
            include_str!("../tests/scenarios/traits.rs"),
        ),
        (
            "story_combat",
            include_str!("../tests/scenarios/story_combat.rs"),
        ),
        (
            "env::handler_tests",
            include_str!("env/handler_tests.rs"),
        ),
    ];

    /// The registry is only worth a `pinned by` gate if every name in it is a real test.
    ///
    /// Each pin must resolve as `fn <short name>(` in the source file its module prefix names.
    /// Without this check a fabricated pin would silently scope a real gap away - which is exactly
    /// what `berry::skin_unlock_is_cosmetic_only` and
    /// `berry::the_ritual_payout_is_the_only_observable_effect` did before this test existed.
    #[test]
    fn every_registered_pin_exists_as_a_test_function() {
        for pin in VERIFIED_PINS {
            let (module, name) = pin
                .rsplit_once("::")
                .unwrap_or_else(|| panic!("{pin} is not a module::name path"));
            let source = PIN_SOURCES
                .iter()
                .find(|(prefix, _)| *prefix == module)
                .unwrap_or_else(|| panic!("{pin}: no source registered for module {module}"))
                .1;
            let declaration = format!("fn {name}(");
            assert!(
                source.contains(&declaration),
                "{pin} is registered as a pin but no `{declaration}` exists in {module}'s source"
            );
        }
    }

    /// A `pinned by` clause is parsed, not substring-matched.
    ///
    /// The adversarial case is the one the old predicate failed: a residual with a REAL test name
    /// in its prose and a FAKE name in its `pinned by` clause. The prose mention must not satisfy
    /// the pin.
    #[test]
    fn a_forged_pin_fails_even_when_real_test_names_appear_in_prose() {
        let forged = "out-of-episode (:6082 the sweep only prints a string; pinned by berry::skin_unlock_is_cosmetic_only): the ritual calls `berry::ponegryph_admit` and `env::parse_glyph`, exactly as berry::the_cet_tier_cannot_change_a_purchase and berry::the_ritual_payout_is_the_only_observable_effect show";
        assert!(
            !out_of_episode_is_pinned(forged),
            "a fake `pinned by` name must not be rescued by real test names elsewhere in the text"
        );
        assert_eq!(
            cited_pins(forged),
            vec!["berry::skin_unlock_is_cosmetic_only"],
            "only the clause after `pinned by ` is the pin"
        );

        let real = "out-of-episode (:6082 the sweep only prints a string; pinned by berry::the_cet_tier_cannot_change_a_purchase)";
        assert!(out_of_episode_is_pinned(real));

        // A residual with the tag but no `pinned by` clause at all blocks.
        assert!(!out_of_episode_is_pinned(
            "out-of-episode (:6082 a claim with no pin)"
        ));

        // The tag without a `:line:` reference blocks too - the other half of the contract.
        assert!(!out_of_episode_is_pinned(
            "out-of-episode pinned by berry::the_cet_tier_cannot_change_a_purchase"
        ));
    }
}

/// Every `module::path::name` cited by a `pinned by` clause in `item`.
///
/// A pin is the token immediately after `pinned by ` (optionally `pinned by test `), plus any
/// further names joined to it by `, ` or ` and `. The clause stops at the first other character:
/// prose later in the same parenthesis may name unrelated functions (`berry::ponegryph_admit`,
/// `env::parse_glyph`, `story::story_engage_seconds`), and those are not the pin, so they must not
/// be allowed to satisfy it.
fn cited_pins(item: &str) -> Vec<&str> {
    fn token(text: &str) -> (&str, &str) {
        let end = text
            .find(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == ':'))
            .unwrap_or(text.len());
        (&text[..end], &text[end..])
    }
    let mut pins = Vec::new();
    let mut rest = item;
    while let Some(at) = rest.find("pinned by ") {
        rest = &rest[at + "pinned by ".len()..];
        if let Some(stripped) = rest.strip_prefix("test ") {
            rest = stripped;
        }
        let (name, mut tail) = token(rest);
        if !name.contains("::") {
            continue;
        }
        pins.push(name);
        loop {
            let after = tail
                .strip_prefix(", ")
                .or_else(|| tail.strip_prefix(" and "));
            let Some(after) = after else { break };
            let (next, next_tail) = token(after);
            if !next.contains("::") {
                break;
            }
            pins.push(next);
            tail = next_tail;
        }
    }
    pins
}

/// Does this residual claim to be out of episode scope, with the evidence the tag requires?
///
/// A claim needs both halves: a map line reference that shows where the code runs, and a
/// `pinned by` clause whose every name resolves in [`VERIFIED_PINS`]. A residual carrying the tag
/// without both is treated as an ordinary blocking gap, so the tag can never be used as a shortcut.
pub fn out_of_episode_is_pinned(item: &str) -> bool {
    if !item.contains(OUT_OF_EPISODE_TAG) {
        return false;
    }
    let has_line = item.contains(':')
        && item
            .split(':')
            .nth(1)
            .is_some_and(|rest| rest.chars().next().is_some_and(|ch| ch.is_ascii_digit()));
    let pins = cited_pins(item);
    has_line && !pins.is_empty() && pins.iter().all(|pin| VERIFIED_PINS.contains(pin))
}

/// Split one audit string on top-level commas/semicolons (not inside parentheses). The audit packs
/// several gaps into one entry and only the isekai-tagged parts may be scoped away.
fn split_items(item: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut current = String::new();
    for ch in item.chars() {
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth -= 1;
                current.push(ch);
            }
            ',' | ';' if depth == 0 => {
                let trimmed = current.trim();
                if !trimmed.is_empty() {
                    parts.push(trimmed.to_owned());
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    let trimmed = current.trim();
    if !trimmed.is_empty() {
        parts.push(trimmed.to_owned());
    }
    parts
}

/// Is an `EngineApprox` family backed by the registered engine-external evidence?
///
/// The order is structural and must not be reordered:
/// 1. a family that is not `EngineApprox` is never evidenced;
/// 2. R1: every URL named by the family appears as a token in `evidence_doc`, and each entry
///    carries a URL, a verbatim quote and the residual it covers (the older shape rule, so this
///    predicate implies the old one);
/// 3. R2: every remaining-unmodelled item is covered by some entry's residual, and that residual
///    itself must appear in `evidence_doc` after casefolding and collapsing non-alphanumerics.
///    A residual sentence the document does not state is not evidence, so a catalog cannot pass R2
///    by copying its own remaining items into its own residual field.
/// 4. R3: every entry's quote must itself appear in `evidence_doc` under the same normal form.
///    A quote that keeps the URL but rewrites the source sentence is a summary, not evidence.
///
/// An empty document fails R1 and R2 for every family: the gate is fail-closed when its evidence
/// is unreadable.
pub fn engine_approx_evidenced(fam: &Family, evidence_doc: &str) -> bool {
    if fam.fidelity != Fidelity::EngineApprox {
        return false;
    }
    if fam.engine_external.is_empty() {
        return false;
    }
    let doc = strip_whitespace(evidence_doc);
    if doc.is_empty() {
        return false;
    }
    let document = normalize(evidence_doc);
    if document.is_empty() {
        return false;
    }
    for entry in &fam.engine_external {
        let token = url_token(&entry.url);
        if !token.starts_with("http")
            || entry.quote.trim().is_empty()
            || entry.residual.trim().is_empty()
        {
            return false;
        }
        if !doc.contains(token) {
            return false;
        }
    }
    // R3: the quote must be the document's own text, not a summary of it. Casefolded and
    // stripped of non-alphanumerics, it has to occur inside the evidence document.
    for entry in &fam.engine_external {
        let quote = normalize(&entry.quote);
        if quote.is_empty() || !document.contains(&quote) {
            return false;
        }
    }
    for item in &fam.remaining_unmodelled {
        let needle = normalize(item);
        if needle.is_empty() {
            return false;
        }
        let covered = fam.engine_external.iter().any(|entry| {
            let residual = normalize(&entry.residual);
            !residual.is_empty() && document.contains(&residual) && residual.contains(&needle)
        });
        if !covered {
            return false;
        }
    }
    true
}

/// Does one family block at `mode` with `evidence_doc` as the registered evidence?
fn family_blocks(fam: &Family, mode: Mode, evidence_doc: &str) -> bool {
    match fam.fidelity {
        Fidelity::Full | Fidelity::Alias => false,
        Fidelity::EngineApprox => !engine_approx_evidenced(fam, evidence_doc),
        Fidelity::Partial => {
            // An `out-of-episode` residual cannot change an episode number in ANY mode: it is a
            // claim about the map's own inputs (a chat string, a player name), not about which
            // difficulty is running. So this test runs before the mode gate.
            let all_out_of_episode = !fam.remaining_unmodelled.is_empty()
                && fam
                    .remaining_unmodelled
                    .iter()
                    .all(|item| out_of_episode_is_pinned(item));
            if all_out_of_episode {
                return false;
            }
            if mode == Mode::Off && !fam.remaining_unmodelled.is_empty() {
                let in_scope = fam
                    .remaining_unmodelled
                    .iter()
                    .filter(|item| !out_of_episode_is_pinned(item))
                    .flat_map(|item| split_items(item))
                    .filter(|part| {
                        !is_isekai_only(part)
                            && !is_compat_only(part)
                            && !out_of_episode_is_pinned(part)
                    })
                    .count();
                // Every remaining item is isekai-tagged or compat-only: out of scope for a
                // policy-profile run with dx off.
                if in_scope == 0 {
                    return false;
                }
            }
            true
        }
    }
}

/// The gate, against an explicit evidence document (the public entry point uses [`EVIDENCE_DOC`]).
fn family_gaps_with(difficulty: Difficulty, mode: Mode, evidence_doc: &str) -> Vec<&'static str> {
    // The map scopes action families by MODE only; no family appears on one difficulty and not
    // another, so `difficulty` is validated and forwarded but never used to hide a gap.
    debug_assert!(Difficulty::ALL.contains(&difficulty));
    catalog()
        .into_iter()
        .filter(|fam| family_blocks(fam, mode, evidence_doc))
        .map(|fam| fam.id)
        .collect()
}

/// Ids of every family that blocks training/evaluation at `difficulty` / `mode`.
///
/// A family blocks unless it is `Full`, or `EngineApprox` and evidenced, or `Partial` whose entire
/// split remainder is isekai-tagged while `mode` is [`Mode::Off`]. With the statuses recorded on
/// 2026-11-15 (FOUNDATION) this is 3 families at every difficulty with dx off (`advance`,
/// `story_portal`, `trait`); `Mode::Isekai` adds the four isekai-only families and the compat-scoped `navi:UPo:1`.
/// The authoritative list is `fidelity_gate_tests::EXPECTED_OFF_GAPS`.
pub fn family_gaps_for(difficulty: Difficulty, mode: Mode) -> Vec<&'static str> {
    family_gaps_with(difficulty, mode, EVIDENCE_DOC)
}

/// Refuse unless no family gap is open at `difficulty` / `mode`.
///
/// Fail-closed: a catalog that cannot be evaluated is an error, and an unreadable evidence
/// document turns every `EngineApprox` family into a gap. Call this as the first statement of any
/// promotion or training-trigger function.
pub fn require_eval_ready(difficulty: Difficulty, mode: Mode) -> Result<(), GateError> {
    if !catalog_is_intact() {
        return Err(GateError::CatalogNotEvaluable {
            detail: "the 65-family catalog is missing entries or has duplicate ids",
        });
    }
    let gaps = family_gaps_for(difficulty, mode);
    if gaps.is_empty() {
        Ok(())
    } else {
        Err(GateError::FamiliesNotReady {
            difficulty,
            mode,
            gaps,
        })
    }
}

/// The strict "unit count 0" reading: a WIN with zero line units at the end of the run.
///
/// `ordr/curriculum.py` measures this as `env.result().ucz_strict`: a win with `len(env.line) == 0`
/// under any ending, not only the map's round-65 snapshot (easy ends entering round 41).
pub fn unit_count_zero(win: bool, line_count: usize) -> bool {
    win && line_count == 0
}

/// The literal map reading of "유닛 카운트 0": a WIN whose `qp` snapshot is 0.
///
/// The map's ending handler `uBt` (:71648 `war3map-recovered.j`) prints
/// "|cffff0000유닛 카운트 0|r 을 달성하셨습니다!" when `CO[ZBt] and qp[ZBt]==0 and` the player is
/// still PLAYING. `qp` is not maintained on the fly: `o0o` copies the line count into it once,
/// only when round 65 is entered - `:62327  if ffo==65 then` / `:62332  set qp[t0o]=iv[t0o]`
/// (the file's only `set qp[` write). Below round 65 `qp` keeps its reset default 0, so `qp==0`
/// is vacuously true for every winner and this reading degenerates into the plain win rate. It is
/// kept here, separate from [`unit_count_zero`], because it is what the map literally tests.
pub fn unit_count_zero_map(win: bool, qp: i32) -> bool {
    win && qp == 0
}

#[cfg(test)]
mod fidelity_gate_tests {
    use super::*;

    /// The three families that still block a policy-profile run with dx off.
    ///
    /// This was `[]` until 2026-11-13. The empty list was earned by residuals carrying an
    /// `out-of-episode` tag whose `pinned by` clause named a test that did not exist, so the tag
    /// scoped a real gap away. Every entry below names the residual that blocks its family.
    ///
    /// * `berry_shop` - the `klo` frame refresh is UI only and is now pinned, but `MkF`
    ///   (:25438-:25454) is a real `UnitAddAbility` grant reached from the skin purchase, and one
    ///   of its seven `ft[]` raws, `AXYZ` (:84694), is defined in no object file.
    /// * `story_portal` - `Def5`'s magic multiplier has no found map-damage source; the cited
    ///   `:5103-:5105` is a research block and `ua1t` is a `w3u` field, not a script identifier.
    ///
    /// `navi:UPo:1` left this set when [`super::COMPAT_ONLY_MARKERS`] was introduced; `fuse_recipe`
    /// left on 2026-11-10 when Step46 promoted it to engine-approx on registered casting-time
    /// evidence. `navi:gPo:1`/`gPo:3` left when the wiring landed; `navi:CPo:1` when
    /// `episode::spawn_h0f5` carried the `h0F5` body; `navi:CPo:3` when `EpisodeState::hv` plus
    /// `env::pay_archaeologist` closed the Q000 counter.
    ///
    /// FOUNDATION 2026-11-15: the empty set of 2026-11-14 was earned partly by engine residuals
    /// and unproven claims tagged `out-of-episode`. After re-audit:
    /// * `hidden` and `move_stop` are `EngineApprox` on registered engine-external entries (they do
    ///   not block, but they are not `Full`).
    /// * `story_portal` blocks: the Def5 pin scans only the script, while magic attacks and spells
    ///   from object data (base-SLK attack types, unit spells) are not checked.
    /// * `trait` blocks: the `o3o` timer spacing (map literals .03/.05/.15) and the `A0RU` hero
    ///   attribute write are unmodelled map rules, not out-of-episode.
    /// * `advance` blocks (FOUNDATION checkpoint 7): the lane model has no hero attribute/XP
    ///   state, although hero attributes are map data (`w3u` + `ModifyHeroStat`/`AddHeroXP`).
    /// * `story_portal` now blocks on spell damage only (`ATTACK_TYPE_NORMAL` sources and engine
    ///   damage abilities); object-data attacks are closed by `MapData::attack_type`.
    /// * FOUNDATION checkpoint 15: the spell layer gives `Def5` a real map source (20 of 272
    ///   on-attack handlers interpreted, the stage as `Player(5)`); 82 dispatch after checkpoint
    ///   27 (78 after 23, 80 after 25, 81 after 26), 190 handlers and the cast and periodic spells
    ///   remain, so `story_portal` still blocks.
    /// * `trait` blocks on the ~60 other `LEt` `A04M` writers in unmodelled unit spell bodies (the
    ///   pulse is wired in FOUNDATION checkpoint 12, its phase effects in 14-D; the hero attribute
    ///   writes closed in checkpoint 11).
    const EXPECTED_OFF_GAPS: [&str; 3] = ["advance", "story_portal", "trait"];

    /// Families that appear only once dx is on.
    ///
    /// Step47 2026-11-17 emptied this set: the four 이세계 families it used to hold are closed on
    /// evidence. `buy_h0aw` is Full (the `A0YZ` grant's cast handler `RCF` is modelled as
    /// `isekai_reroll:<uid>`), `fuse` is EngineApprox on the same cast timeline `fuse_recipe`
    /// carries (PICK modelled, the 14 RDUN rows are board data nothing evaluates), and
    /// `navi:PPo:1` / `navi:PPo:2` are Full (the `Hx` doubling without a saturation, the `IUt`
    /// 카지노 `+1`, `wnF`'s `Bx`, and the 리스크헷지 token waiver inside the modelled `RCF`).
    const ISEKAI_ONLY_GAPS: [&str; 0] = [];

    /// Families that leave the Off set by the compat-only scope rather than by an isekai tag.
    const COMPAT_SCOPED_GAPS: [&str; 1] = ["navi:UPo:1"];

    fn census() -> (usize, usize, usize, usize, usize) {
        let families = catalog();
        let count = |fidelity: Fidelity| {
            families
                .iter()
                .filter(|family| family.fidelity == fidelity)
                .count()
        };
        (
            families.len(),
            count(Fidelity::Full),
            count(Fidelity::Partial),
            count(Fidelity::EngineApprox),
            count(Fidelity::Alias),
        )
    }

    fn family(id: &str) -> Family {
        catalog()
            .into_iter()
            .find(|family| family.id == id)
            .unwrap_or_else(|| panic!("no family {id}"))
    }

    #[test]
    fn catalog_has_sixty_five_families_with_the_measured_census() {
        // Step47 2026-11-17: `buy_h0aw`, `navi:PPo:1` and `navi:PPo:2` moved Partial -> Full and
        // `fuse` moved Partial -> EngineApprox, so the census reads 38/6/19/2.
        assert_eq!(census(), (65, 38, 6, 19, 2));
        assert!(catalog_is_intact());
    }

    /// History (the gate was reported closed on 2026-11-14 and re-opened by the FOUNDATION 2026-11-15
    /// re-audit, see `EXPECTED_OFF_GAPS`): `berry_shop` closed with the `MkF` wing grant re-read as a
    /// zero-data slot and the treasure-hunter lumber payout modelled, and `story_portal` closed
    /// with `Def5` proven unreachable (the map deals no magic damage at all). `navi:PPo:3` is
    /// `Full` because the base `ItemData.slk` `soul` row (uses '-', usable 0, abilList '_',
    /// HP 75, stockMax 1, stockRegen 120, goldcost 1000) and w3t I009 (old=soul, iuse=250,
    /// ihtp=1, no iusa/iabi override) describe an inert charge counter with no usable action.
    #[test]
    fn easy_off_gaps_are_the_honest_set() {
        let gaps = family_gaps_for(Difficulty::Easy, Mode::Off);
        assert_eq!(gaps, EXPECTED_OFF_GAPS.to_vec());
        for id in ["hidden", "move_stop"] {
            assert_eq!(
                family(id).fidelity,
                Fidelity::EngineApprox,
                "{id} is engine-approx (FOUNDATION 2026-11-15), never Full and never out-of-episode"
            );
            assert!(
                family(id)
                    .remaining_unmodelled
                    .iter()
                    .all(|item| !item.contains(OUT_OF_EPISODE_TAG)),
                "{id}: an engine residual must not carry the out-of-episode tag"
            );
        }
        assert_eq!(family("fuse_recipe").fidelity, Fidelity::EngineApprox);
        assert!(
            !gaps.contains(&"navi:PPo:3"),
            "navi:PPo:3 is Full on the base ItemData.slk `soul` extraction"
        );
        assert!(
            !gaps.contains(&"open_evolution"),
            "open_evolution is Full on the per-lane ddt :49370-:49407 model: four JQ/UQ/CQ lanes \
             indexed by Vdt = A9A1 level - 1 (:49371, :49377), the hQ body (:22070), activation at \
             exactly $8c (:49385) and the 101st 0.02 s callback at 2.02 s (:49403, :35822, :35827)"
        );
    }

    #[test]
    fn non_isekai_gaps_are_identical_at_all_six_difficulties() {
        for difficulty in Difficulty::ALL {
            assert_eq!(
                family_gaps_for(difficulty, Mode::Off),
                EXPECTED_OFF_GAPS.to_vec(),
                "difficulty {difficulty:?} must not change the Off-mode gap set"
            );
        }
    }

    #[test]
    fn isekai_adds_only_the_compat_scoped_family() {
        let off = family_gaps_for(Difficulty::Easy, Mode::Off);
        let isekai = family_gaps_for(Difficulty::Easy, Mode::Isekai);
        let added: Vec<&'static str> = isekai
            .iter()
            .copied()
            .filter(|id| !off.contains(id))
            .collect();
        // Step47: the four isekai-tagged families are closed on evidence, so the only family the
        // mode adds is the compat-scoped one whose exemption is itself mode-gated.
        assert_eq!(ISEKAI_ONLY_GAPS.len(), 0);
        assert_eq!(added.len(), COMPAT_SCOPED_GAPS.len());
        for id in COMPAT_SCOPED_GAPS.iter() {
            assert!(added.contains(id), "{id} must rejoin the Isekai set");
        }
        // Removing the isekai-tagged four gives back the Off set plus the compat-scoped family.
        let mut narrowed = isekai.clone();
        narrowed.retain(|id| !ISEKAI_ONLY_GAPS.contains(id));
        let mut expected = off.clone();
        expected.extend_from_slice(&COMPAT_SCOPED_GAPS);
        expected.sort_unstable();
        narrowed.sort_unstable();
        assert_eq!(narrowed, expected);
    }

    #[test]
    fn r1_rejects_a_url_that_is_not_in_the_document() {
        let mut fam = family("search");
        assert!(engine_approx_evidenced(&fam, EVIDENCE_DOC));
        fam.engine_external[0].url = "https://example.invalid/not-registered".to_owned();
        assert!(!engine_approx_evidenced(&fam, EVIDENCE_DOC));
    }

    #[test]
    fn r3_rejects_a_paraphrased_quote() {
        let mut fam = family("search");
        assert!(engine_approx_evidenced(&fam, EVIDENCE_DOC));
        let original = fam.engine_external[0].quote.clone();
        fam.engine_external[0].quote =
            "a summary of the source that the registered document does not state".to_owned();
        assert!(
            !engine_approx_evidenced(&fam, EVIDENCE_DOC),
            "a paraphrased quote must fail R3"
        );
        fam.engine_external[0].quote = original;
        assert!(engine_approx_evidenced(&fam, EVIDENCE_DOC));
    }

    #[test]
    fn every_catalog_quote_is_verbatim_in_the_evidence_document() {
        let document = normalize(EVIDENCE_DOC);
        let mut entries = 0usize;
        for fam in catalog() {
            for entry in &fam.engine_external {
                let quote = normalize(&entry.quote);
                assert!(!quote.is_empty(), "{} has a blank quote", fam.id);
                assert!(
                    document.contains(&quote),
                    "{} quote is not in the evidence document: {:?}",
                    fam.id,
                    entry.quote
                );
                entries += 1;
            }
        }
        assert_eq!(entries, 23, "the engine-external entry census moved");
        eprintln!("R3: {entries}/23 quotes are verbatim");
    }

    #[test]
    fn the_off_gate_has_at_most_fourteen_gaps() {
        let gaps = family_gaps_for(Difficulty::Easy, Mode::Off);
        eprintln!("EASY/Off gaps: {} {:?}", gaps.len(), gaps);
        assert!(
            gaps.len() <= 14,
            "the gate rose above the audited 14: {gaps:?}"
        );
    }

    #[test]
    fn r2_rejects_a_residual_the_document_does_not_cover() {
        let mut fam = family("search");
        assert!(engine_approx_evidenced(&fam, EVIDENCE_DOC));
        fam.remaining_unmodelled
            .push("a residual that no registered entry states".to_owned());
        assert!(!engine_approx_evidenced(&fam, EVIDENCE_DOC));
    }

    #[test]
    fn r2_rejects_a_residual_that_the_document_does_not_state() {
        // The remaining item stays covered, so only doc provenance can refuse this: the residual
        // still contains the item, but the sentence it now asserts is not in the document.
        let mut fam = family("search");
        assert!(engine_approx_evidenced(&fam, EVIDENCE_DOC));
        let item = fam.remaining_unmodelled[0].clone();
        fam.engine_external[0].residual =
            format!("{item} - a clause the registered document never states");
        assert!(
            normalize(&fam.engine_external[0].residual).contains(&normalize(&item)),
            "coverage alone would still pass"
        );
        assert!(!engine_approx_evidenced(&fam, EVIDENCE_DOC));
    }

    #[test]
    fn r1_and_r2_accept_a_registered_url_and_a_covered_residual() {
        let fam = Family {
            id: "synthetic",
            fidelity: Fidelity::EngineApprox,
            reason: "test fixture".to_owned(),
            remaining_unmodelled: vec!["uacq-driven engine step".to_owned()],
            engine_external: vec![EngineExternal {
                url: "https://github.com/lep/jassdoc/blob/master/common.j".to_owned(),
                quote: "Sets a unit's acquire range.".to_owned(),
                residual: "acquisition is a separate uacq-driven engine step from attack range: \
                           the engine selects targets by uacq and walks the unit when uacq > ua1r"
                    .to_owned(),
            }],
            isekai_only: false,
        };
        assert!(engine_approx_evidenced(&fam, EVIDENCE_DOC));

        // Same family, evidence document removed: R1 fails closed.
        assert!(!engine_approx_evidenced(&fam, ""));
        // The old shape rule still applies: a blank quote is refused.
        let mut blank = fam.clone();
        blank.engine_external[0].quote = "   ".to_owned();
        assert!(!engine_approx_evidenced(&blank, EVIDENCE_DOC));
    }

    #[test]
    fn partial_ids_are_unchanged_by_the_predicate() {
        // A Partial family is a gap, and promoting it to EngineApprox with an unregistered URL
        // keeps it one: this exercises the predicate through a path that can fail (the old
        // `!engine_approx_evidenced` loop was true by the first guard's construction).
        let mut promoted = family("trait");
        promoted.fidelity = Fidelity::Partial;
        promoted.remaining_unmodelled = vec!["fixture residual with no tag".to_owned()];
        let candidate = Family {
            remaining_unmodelled: promoted.remaining_unmodelled.clone(),
            ..promoted.clone()
        };
        assert!(
            family_blocks(&candidate, Mode::Off, ""),
            "a Partial family with a real residual must block"
        );
        promoted.fidelity = Fidelity::EngineApprox;
        promoted.engine_external = vec![EngineExternal {
            url: "https://example.invalid/not-registered".to_owned(),
            quote: "fixture quote".to_owned(),
            residual: "fixture residual".to_owned(),
        }];
        assert!(!engine_approx_evidenced(&promoted, EVIDENCE_DOC));
        assert!(
            family_blocks(&promoted, Mode::Off, EVIDENCE_DOC),
            "re-labelling a Partial family EngineApprox with an unregistered URL must block it"
        );
        // With no evidence at all only the 19 engine-approx families are added: the Partial ids
        // the gate reports are identical to the ones it reports with the registered document.
        let with_doc: Vec<&'static str> = family_gaps_for(Difficulty::Easy, Mode::Off);
        let without_doc: Vec<&'static str> = family_gaps_with(Difficulty::Easy, Mode::Off, "");
        let partial_ids = |ids: &[&'static str]| -> Vec<&'static str> {
            ids.iter()
                .copied()
                .filter(|id| family(id).fidelity == Fidelity::Partial)
                .collect()
        };
        assert_eq!(partial_ids(&with_doc), partial_ids(&without_doc));
        assert_eq!(
            partial_ids(&with_doc),
            EXPECTED_OFF_GAPS.to_vec(),
            "the blocking Partial families are exactly the expected Off gaps"
        );
        assert_eq!(
            without_doc.len(),
            EXPECTED_OFF_GAPS.len() + 19,
            "only the engine-approx families remain once the evidence document is dropped"
        );
    }

    #[test]
    fn require_eval_ready_refuses_every_difficulty_with_the_honest_gaps() {
        for difficulty in Difficulty::ALL {
            let gate = require_eval_ready(difficulty, Mode::Off);
            let error = gate.expect_err("the Off gate is open while EXPECTED_OFF_GAPS is non-empty");
            assert_eq!(error.gaps(), EXPECTED_OFF_GAPS.as_slice());
            assert_eq!(family_gaps_for(difficulty, Mode::Off), EXPECTED_OFF_GAPS);
        }
    }

    #[test]
    fn strict_unit_count_disagrees_with_the_literal_qp_reading() {
        // Easy clears entering round 41, so the round-65 snapshot never runs and qp keeps 0 while
        // 65 line units are still alive: the map's literal check would claim "unit count 0".
        assert!(!unit_count_zero(true, 65));
        assert!(unit_count_zero_map(true, 0));
        assert_ne!(unit_count_zero(true, 65), unit_count_zero_map(true, 0));
        // At and after the snapshot the two agree: qp is the line count, so qp=65 refuses both.
        assert!(!unit_count_zero_map(true, 65));
        assert!(!unit_count_zero(false, 0));
    }

    #[test]
    fn every_engine_approx_family_is_evidenced_by_the_registered_document() {
        for fam in catalog() {
            if fam.fidelity == Fidelity::EngineApprox {
                assert!(
                    engine_approx_evidenced(&fam, EVIDENCE_DOC),
                    "{} is engine-approx without registered evidence",
                    fam.id
                );
            }
        }
    }

    /// Step47 2026-11-17: the four 이세계 families are closed, so no family records the census
    /// label any more. The label was never what the gate read; this test keeps the two in step
    /// now that both are empty, and names the four ids so a regression has to re-open one.
    #[test]
    fn no_family_records_the_isekai_only_label_any_more() {
        let flagged: Vec<&'static str> = catalog()
            .iter()
            .filter(|family| family.isekai_only)
            .map(|family| family.id)
            .collect();
        assert_eq!(flagged, ISEKAI_ONLY_GAPS.to_vec());
        for id in ["buy_h0aw", "fuse", "navi:PPo:1", "navi:PPo:2"] {
            let fam = family(id);
            assert!(
                !fam.isekai_only,
                "{id} no longer carries an isekai-only residual"
            );
            let parts: Vec<String> = fam
                .remaining_unmodelled
                .iter()
                .flat_map(|item| split_items(item))
                .collect();
            assert!(
                parts.is_empty() || parts.iter().all(|part| !is_isekai_only(part)),
                "{id} must not keep an isekai-tagged residual"
            );
        }
    }
}
