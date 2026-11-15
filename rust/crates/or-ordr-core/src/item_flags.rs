//! 조합 아이템 flags (`vN`) and the Nv trait-enhancement gate.
//!
//! ITEM means the held 조합 아이템 ability (`AI00`/`AI01`/`AI02`), not item fusion.
//!
//! ```text
//! :15227 call SaveBoolean(vN,GetPlayerId(Yvo),Mvo,true)
//! :56192 call SaveBoolean(vN,GetPlayerId(Ayo),Oyo,true)
//! :23241 call SaveBoolean(vN,GetPlayerId(Gyo),ryo,true)
//! :69229 if ulo(Pxo,Lxo) then
//! :69230 set Gxo=mxo-1
//! :69232 if Gxo>0 then
//! :69234 set yj=1
//! :73823 call SaveBoolean(vN,GetPlayerId(Tvo),Kvo,false)
//! ```
//!
//! `ulo` (:69218-:69223) reads the per-player flag; `rxo` (:69224-:69236) is the `tk[1]` ITEM
//! check bound at :80540 `set nst=function rxo`: the requirement count `wj` is reduced by exactly
//! one when the flag holds, and the cast is rejected only when the remainder is still positive.
//! `vNo` (:73840) is the `tk[2]` spend (`:80541 set Cst=function vNo`): `Blo` (:73825-:73838)
//! errors only when the flag is already clear and otherwise calls `bvo` (:73821-:73824), which
//! clears the flag. `Gvo`, the item's aura/effect, is not removed by the spend.
//!
//! # Nv
//!
//! `Nv[p]` gates the ET02 특성강화 recipe: `:28756 if Nv[GetPlayerId(ceo)]==0 then` rejects before
//! `l0t`, and `:28787 set Nv[GetPlayerId(ceo)]=2` raises it after the fusion. Two abilities set it
//! to 1 and cost 4 FOOD_USED: `A186` (`WxF` :32666-:32680) and the `H08Z` ability the oracle calls
//! `A0DE` (`nmo` :62047-:62065). The map registers `nmo` for the cast `A04E`
//! (`:81906 call Kdt(12,$41303445,p2)`), while `A0DE` is the raw on `H08Z`'s `uabi` and the name
//! the oracle's action key uses; both are cited below so the naming gap is explicit.
//!
//! Both setters stop on `PLAYER_STATE_RESOURCE_FOOD_USED<4` (:32668, :62051) and subtract 4 on
//! success (:32678, :62062).

use std::collections::BTreeSet;

use crate::cite::Cite;
use crate::fusion::Recipe;
use crate::unpack::{h, SCRIPT_FILE};

/// Where each ITEM surface lives, as the oracle records it.
pub const ITEM_FLAG_SOURCES: [(&str, &str); 3] = [
    (
        "grant",
        "evo :15225-:15229 / dig :56191-:56193 / uyo :23240-:23242 SaveBoolean(vN,p,item,true)",
    ),
    ("check", "rxo :69224-:69236 via tk[1] ITEM nst :80540"),
    (
        "spend",
        "vNo :73840 -> Blo :73825 -> bvo :73821-:73824 via tk[2] ITEM Cst :80541",
    ),
];

/// The 한 조합 아이템 requirement costs one flag. `rxo` subtracts exactly 1 (`:69230`).
pub const ITEM_FLAG_CREDIT: i64 = 1;

/// FOOD_USED one Nv trait application needs and spends (:32668 / :62051, -4 at :32678 / :62062).
pub const NV_TRAIT_COST: i64 = 4;

/// `Nv[p]` after either trait setter (:32674 / :62058).
pub const NV_AFTER_TRAIT: i64 = 1;

/// How an Nv trait writes its ability level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvApply {
    /// `IncUnitAbilityLevel` (:32676): missing reads as level 1, then +1.
    Inc,
    /// `SetUnitAbilityLevel(...,2)` (:62059).
    Set,
}

/// One Nv-setting trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NvTrait {
    /// Action-key spell id used by the oracle (`A186` / `A0DE`).
    pub spell: &'static str,
    /// Caster rawcode the handler requires (`H0B2` / `H08Z`).
    pub caster: &'static str,
    /// Ability whose level is written (`A0X4` / `A04B`).
    pub ability: &'static str,
    pub how: NvApply,
    pub value: u32,
    /// `true` disables the spell for the whole player (`SetPlayerAbilityAvailable(...,false)`);
    /// `false` removes the ability from the casting unit only (`UnitRemoveAbility`).
    pub player_wide: bool,
    /// First and last line of the handler body.
    pub cite: (u32, u32),
}

/// The oracle's `NV_TRAITS` table.
pub const NV_TRAITS: [NvTrait; 2] = [
    NvTrait {
        spell: "A186",
        caster: "H0B2",
        ability: "A0X4",
        how: NvApply::Inc,
        value: 1,
        player_wide: true,
        cite: (32666, 32680),
    },
    NvTrait {
        spell: "A0DE",
        caster: "H08Z",
        ability: "A04B",
        how: NvApply::Set,
        value: 2,
        player_wide: false,
        cite: (62047, 62065),
    },
];

/// Recipes gated on `Nv[p] != 0` (`Teo :28756`).
pub const NV_GATED_RECIPES: [&str; 1] = ["ET02"];

/// `Nv[p]` written by the fusion itself (`Teo :28787`).
pub const NV_AFTER: [(&str, i64); 1] = [("ET02", 2)];

/// Look up an Nv trait by its oracle spell id.
pub fn nv_trait(spell: &str) -> Option<&'static NvTrait> {
    NV_TRAITS.iter().find(|row| row.spell == spell)
}

/// Python's `_raw`: decode an 8-digit hex rawcode, otherwise keep the literal.
pub fn decode_raw(value: &str) -> String {
    if value.len() == 8 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        if let Ok(decoded) = h(value) {
            return decoded;
        }
    }
    value.to_owned()
}

/// `item_flags.item_need`: the recipe's ITEM rows as `(item rawcode, count)`.
pub fn item_need(recipe: &Recipe) -> Vec<(String, i64)> {
    recipe
        .req
        .iter()
        .filter(|row| row.kind == "ITEM")
        .map(|row| (decode_raw(&row.value), row.count))
        .collect()
}

/// `item_flags.grant`: the `vN` flag is set (`:15227`, `:56192`, `:23241`).
pub fn grant(flags: &mut BTreeSet<String>, item: &str) {
    flags.insert(item.to_owned());
}

/// `rxo` :69224-:69236: reject only while `wj - 1(flag held)` stays positive.
pub fn check(flags: &BTreeSet<String>, items: &[(String, i64)]) -> bool {
    items.iter().all(|(item, count)| {
        let held = if flags.contains(item) {
            ITEM_FLAG_CREDIT
        } else {
            0
        };
        count - held <= 0
    })
}

/// `bvo` :73821-:73824: clear the flag. `Blo` errors only when it is already clear, which
/// [`check`] rules out; this port therefore discards unconditionally like the oracle.
pub fn spend(flags: &mut BTreeSet<String>, items: &[(String, i64)]) {
    for (item, _count) in items {
        flags.remove(item);
    }
}

/// `nv_trait_usable`: caster raw, a live uid, the 4-point gate, the player-wide disable and the
/// per-unit removal all have to allow the cast.
pub fn nv_trait_usable(
    spell: &str,
    unit_uid: u32,
    unit_raw: &str,
    points: i64,
    player_disabled: &BTreeSet<String>,
    removed: &BTreeSet<String>,
) -> bool {
    let Some(spec) = nv_trait(spell) else {
        return false;
    };
    if unit_uid == 0 || unit_raw != spec.caster || points < NV_TRAIT_COST {
        return false;
    }
    if spec.player_wide && player_disabled.contains(spell) {
        return false;
    }
    !removed.contains(spell)
}

/// One applied Nv trait: the ability level to store and which disable the handler applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NvApplied {
    pub spell: &'static str,
    pub ability: &'static str,
    pub level: u32,
    pub player_wide: bool,
}

/// `apply_nv_trait`: `inc` reads a missing level as 1 (:32676), `set` writes 2 (:62059).
pub fn apply_nv_trait(
    spell: &str,
    ability_levels: &std::collections::BTreeMap<String, u32>,
) -> Option<NvApplied> {
    let spec = nv_trait(spell)?;
    let level = match spec.how {
        NvApply::Inc => ability_levels.get(spec.ability).copied().unwrap_or(1) + spec.value,
        NvApply::Set => spec.value,
    };
    Some(NvApplied {
        spell: spec.spell,
        ability: spec.ability,
        level,
        player_wide: spec.player_wide,
    })
}

/// `Teo` :28756: an Nv-gated recipe needs `Nv[p] != 0`; every other recipe passes.
pub fn nv_gate_ok(recipe: &str, nv: i64) -> bool {
    !NV_GATED_RECIPES.contains(&recipe) || nv != 0
}

/// `Teo` :28787: `Nv[p]` after the fusion, when the recipe writes it.
pub fn nv_after_fusion(recipe: &str) -> Option<i64> {
    NV_AFTER
        .iter()
        .find(|(code, _)| *code == recipe)
        .map(|(_, value)| *value)
}

/// The citations this module encodes.
pub fn cites() -> Vec<Cite> {
    vec![
        Cite::new(
            SCRIPT_FILE,
            15225,
            "function evo takes player Yvo,integer Mvo returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            15227,
            "call SaveBoolean(vN,GetPlayerId(Yvo),Mvo,true)",
        ),
        Cite::new(SCRIPT_FILE, 15228, "call Gvo(Yvo,Mvo)"),
        Cite::new(
            SCRIPT_FILE,
            56192,
            "call SaveBoolean(vN,GetPlayerId(Ayo),Oyo,true)",
        ),
        Cite::new(
            SCRIPT_FILE,
            23241,
            "call SaveBoolean(vN,GetPlayerId(Gyo),ryo,true)",
        ),
        Cite::new(
            SCRIPT_FILE,
            69218,
            "function ulo takes player glo,integer Zlo returns boolean",
        ),
        Cite::new(
            SCRIPT_FILE,
            69224,
            "function rxo takes nothing returns nothing",
        ),
        Cite::new(SCRIPT_FILE, 69229, "if ulo(Pxo,Lxo) then"),
        Cite::new(SCRIPT_FILE, 69230, "set Gxo=mxo-1"),
        Cite::new(SCRIPT_FILE, 69232, "if Gxo>0 then"),
        Cite::new(SCRIPT_FILE, 69234, "set yj=1"),
        Cite::new(
            SCRIPT_FILE,
            73821,
            "function bvo takes player Tvo,integer Kvo returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            73822,
            "call SetPlayerAbilityAvailable(Tvo,Kvo,false)",
        ),
        Cite::new(
            SCRIPT_FILE,
            73823,
            "call SaveBoolean(vN,GetPlayerId(Tvo),Kvo,false)",
        ),
        Cite::new(
            SCRIPT_FILE,
            73825,
            "function Blo takes player llo,integer alo returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            73840,
            "function vNo takes nothing returns nothing",
        ),
        Cite::new(SCRIPT_FILE, 80540, "set nst=function rxo"),
        Cite::new(SCRIPT_FILE, 80541, "set Cst=function vNo"),
        Cite::new(SCRIPT_FILE, 28756, "if Nv[GetPlayerId(ceo)]==0 then"),
        Cite::new(SCRIPT_FILE, 28787, "set Nv[GetPlayerId(ceo)]=2"),
        Cite::new(
            SCRIPT_FILE,
            32668,
            "if GetPlayerState(GetOwningPlayer(GetTriggerUnit()),PLAYER_STATE_RESOURCE_FOOD_USED)<4 then",
        ),
        Cite::new(
            SCRIPT_FILE,
            32674,
            "set Nv[GetPlayerId(GetOwningPlayer(GetTriggerUnit()))]=1",
        ),
        Cite::new(
            SCRIPT_FILE,
            32676,
            "call IncUnitAbilityLevel(NxF,$41305834)",
        ),
        Cite::new(
            SCRIPT_FILE,
            32677,
            "call SetPlayerAbilityAvailable(GetOwningPlayer(GetTriggerUnit()),$41313836,false)",
        ),
        Cite::new(
            SCRIPT_FILE,
            62051,
            "if GetPlayerState(jmo,PLAYER_STATE_RESOURCE_FOOD_USED)<4 then",
        ),
        Cite::new(SCRIPT_FILE, 62058, "set Nv[GetPlayerId(jmo)]=1"),
        Cite::new(
            SCRIPT_FILE,
            62059,
            "call SetUnitAbilityLevel(Omo,$41303442,2)",
        ),
        Cite::new(SCRIPT_FILE, 62061, "call UnitRemoveAbility(Omo,kmo)"),
        Cite::new(SCRIPT_FILE, 82194, "call Kdt(12,$41313836,q1)"),
        Cite::new(SCRIPT_FILE, 81906, "call Kdt(12,$41303445,p2)"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(rows: &[(&str, &str, i64)]) -> Recipe {
        Recipe {
            results: vec![("h000".to_owned(), 1)],
            req: rows
                .iter()
                .map(|(kind, value, count)| crate::fusion::Req {
                    kind: (*kind).to_owned(),
                    value: (*value).to_owned(),
                    count: *count,
                    hex_literal: false,
                })
                .collect(),
        }
    }

    #[test]
    fn check_subtracts_one_credit_per_flag() {
        let items = vec![("AI00".to_owned(), 1)];
        let mut flags = BTreeSet::new();
        assert!(!check(&flags, &items));
        grant(&mut flags, "AI00");
        assert!(check(&flags, &items));
        assert!(!check(&flags, &[("AI00".to_owned(), 2)]));
        spend(&mut flags, &items);
        assert!(!check(&flags, &items));
    }

    #[test]
    fn item_rows_are_latin1_decoded() {
        let parsed = recipe(&[
            ("UNIT", "h035", 1),
            ("ITEM", "41493030", 1),
            ("WOOD", "574f4f44", 5),
        ]);
        assert_eq!(item_need(&parsed), vec![("AI00".to_owned(), 1)]);
    }

    #[test]
    fn inc_reads_missing_as_level_one() {
        let levels = std::collections::BTreeMap::new();
        let applied = apply_nv_trait("A186", &levels).expect("A186 is in the table");
        assert_eq!(applied.level, 2);
        assert!(applied.player_wide);
        let applied = apply_nv_trait("A0DE", &levels).expect("A0DE is in the table");
        assert_eq!(applied.level, 2);
        assert!(!applied.player_wide);
    }
}
