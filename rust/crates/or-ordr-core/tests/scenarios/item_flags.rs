//! Requirement (2), ITEM/Nv half: the `wj - (1 if flagged)` arithmetic, the spend, the ITEM rows the
//! three 조합 recipes actually carry, and the Nv table with its FOOD_USED<4 gate.
//!
//! Values come from the frozen oracle (`ordr/item_flags.py`) and `war3map-recovered.j`:
//!
//! ```text
//! :69229 if ulo(Pxo,Lxo) then
//! :69230 set Gxo=mxo-1
//! :69232 if Gxo>0 then
//! :73823 call SaveBoolean(vN,GetPlayerId(Tvo),Kvo,false)
//! :28756 if Nv[GetPlayerId(ceo)]==0 then
//! :28787 set Nv[GetPlayerId(ceo)]=2
//! :32668 if GetPlayerState(GetOwningPlayer(GetTriggerUnit()),PLAYER_STATE_RESOURCE_FOOD_USED)<4 then
//! :62051 if GetPlayerState(jmo,PLAYER_STATE_RESOURCE_FOOD_USED)<4 then
//! ```
//!
//! The three gated recipes and their ITEM rows (oracle `parse_recipes`): `A011` -> `AI02` x1,
//! `ET02` -> `AI01` x1, `ET07` -> `AI00` x1. `TEST` also carries ITEM rows but has no carrier.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::OnceLock;

use or_ordr_core::fusion::{parse_recipes, Recipe};
use or_ordr_core::item_flags::{
    apply_nv_trait, check, grant, item_need, nv_after_fusion, nv_gate_ok, nv_trait_usable, spend,
    NV_AFTER, NV_GATED_RECIPES, NV_TRAITS, NV_TRAIT_COST,
};
use or_ordr_core::unpack::{load_script, SCRIPT_FILE};

fn unpack_dir() -> Option<PathBuf> {
    if let Some(configured) = std::env::var_os("ORDR_UNPACK") {
        let path = PathBuf::from(configured);
        return path.join(SCRIPT_FILE).is_file().then_some(path);
    }
    let mut here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let candidate = here.join("waves").join("ordr-2331-rules").join("unpack");
        if candidate.join(SCRIPT_FILE).is_file() {
            return Some(candidate);
        }
        if !here.pop() {
            return None;
        }
    }
}

fn recipes() -> Option<&'static BTreeMap<String, Recipe>> {
    static RECIPES: OnceLock<Option<BTreeMap<String, Recipe>>> = OnceLock::new();
    RECIPES
        .get_or_init(|| {
            let unpack = unpack_dir()?;
            let script = load_script(&unpack).ok()?;
            parse_recipes(&script).ok()
        })
        .as_ref()
}

fn skip(test: &str) {
    eprintln!("SKIP {test}: map unpack not found (waves/ is local); set ORDR_UNPACK to run it");
}

#[test]
fn check_is_the_map_arithmetic() {
    // rxo :69224-:69236. The flag subtracts exactly one from `wj`; the cast fails only when the
    // remainder is positive. Oracle test_step38_item_flags::ItemFlags::test_check_semantics.
    let mut flags: BTreeSet<String> = BTreeSet::new();
    let need_one = vec![("AI00".to_owned(), 1)];
    let need_two = vec![("AI00".to_owned(), 2)];
    assert!(!check(&flags, &need_one), "no flag, wj=1 -> reject");
    grant(&mut flags, "AI00");
    assert!(check(&flags, &need_one), "1-1=0 -> allowed");
    assert!(!check(&flags, &need_two), "2-1=1 -> reject");
    spend(&mut flags, &need_one);
    assert!(!check(&flags, &need_one), "spend clears the flag");
    // A different item's flag does not pay for AI00.
    grant(&mut flags, "AI01");
    assert!(!check(&flags, &need_one));
    // Zero-count rows never block (`wj - 0 <= 0`).
    assert!(check(&BTreeSet::new(), &[("AI02".to_owned(), 0)]));
}

#[test]
fn spend_is_bvo_and_leaves_other_flags() {
    // bvo :73821-:73824 clears exactly the flag of the spent item; `Gvo` is not undone.
    let mut flags: BTreeSet<String> = BTreeSet::new();
    grant(&mut flags, "AI00");
    grant(&mut flags, "AI02");
    spend(&mut flags, &[("AI00".to_owned(), 1)]);
    assert_eq!(flags, BTreeSet::from(["AI02".to_owned()]));
    // Spending an unheld flag is a no-op here (Blo only errors, :73828).
    spend(&mut flags, &[("AI00".to_owned(), 1)]);
    assert_eq!(flags, BTreeSet::from(["AI02".to_owned()]));
}

#[test]
fn the_three_gated_recipes_carry_their_item_rows() {
    let Some(map) = recipes() else {
        return skip("the_three_gated_recipes_carry_their_item_rows");
    };
    // Oracle `gated_recipes()[ab][7]`: A011 -> (('AI02',1),), ET02 -> (('AI01',1),), ET07 -> (('AI00',1),).
    let cases = [("A011", "AI02"), ("ET02", "AI01"), ("ET07", "AI00")];
    for (ability, item) in cases {
        let recipe = map
            .get(ability)
            .unwrap_or_else(|| panic!("{ability} must parse"));
        assert_eq!(
            item_need(recipe),
            vec![(item.to_owned(), 1)],
            "{ability} needs one {item} flag"
        );
    }
    // TEST carries ITEM rows but has no carrier and is not a gated recipe in the oracle.
    let test = map.get("TEST").expect("TEST parses");
    assert_eq!(item_need(test).len(), 2, "TEST is the two-ITEM recipe");
}

#[test]
fn nv_traits_are_the_oracle_table() {
    assert_eq!(NV_TRAITS.len(), 2);
    let a186 = &NV_TRAITS[0];
    assert_eq!(
        (
            a186.spell,
            a186.caster,
            a186.ability,
            a186.value,
            a186.player_wide
        ),
        ("A186", "H0B2", "A0X4", 1, true)
    );
    let a0de = &NV_TRAITS[1];
    assert_eq!(
        (
            a0de.spell,
            a0de.caster,
            a0de.ability,
            a0de.value,
            a0de.player_wide
        ),
        ("A0DE", "H08Z", "A04B", 2, false)
    );
    assert_eq!(NV_TRAIT_COST, 4);
    assert_eq!(NV_GATED_RECIPES, ["ET02"]);
    assert_eq!(NV_AFTER, [("ET02", 2)]);
}

#[test]
fn the_food_used_gate_needs_four_points() {
    let no_disables: BTreeSet<String> = BTreeSet::new();
    let no_removed: BTreeSet<String> = BTreeSet::new();
    // WxF :32668 / nmo :62051: `<4` stops before any write.
    assert!(!nv_trait_usable(
        "A186",
        1,
        "H0B2",
        3,
        &no_disables,
        &no_removed
    ));
    assert!(nv_trait_usable(
        "A186",
        1,
        "H0B2",
        4,
        &no_disables,
        &no_removed
    ));
    // The caster raw and a live uid are both required (`attacker.uid <= 0`).
    assert!(!nv_trait_usable(
        "A186",
        1,
        "H08Z",
        4,
        &no_disables,
        &no_removed
    ));
    assert!(!nv_trait_usable(
        "A186",
        0,
        "H0B2",
        4,
        &no_disables,
        &no_removed
    ));
    // A186 sets the player-wide disable (:32677); A0DE removes only from the unit (:62061).
    let disabled = BTreeSet::from(["A186".to_owned()]);
    assert!(!nv_trait_usable(
        "A186",
        1,
        "H0B2",
        4,
        &disabled,
        &no_removed
    ));
    assert!(nv_trait_usable(
        "A0DE",
        1,
        "H08Z",
        4,
        &disabled,
        &no_removed
    ));
    let removed = BTreeSet::from(["A0DE".to_owned()]);
    assert!(!nv_trait_usable(
        "A0DE",
        1,
        "H08Z",
        4,
        &no_disables,
        &removed
    ));
    // Unknown spell ids are never usable.
    assert!(!nv_trait_usable(
        "A999",
        1,
        "H0B2",
        99,
        &no_disables,
        &no_removed
    ));
}

#[test]
fn applying_the_trait_writes_the_oracle_level() {
    // A186 `IncUnitAbilityLevel($41305834)` (:32676): a missing level reads as 1, so first use
    // lands on 2 (oracle test: ability_levels['A0X4'] == 2 at level 1).
    let levels = BTreeMap::new();
    let applied = apply_nv_trait("A186", &levels).expect("A186");
    assert_eq!((applied.ability, applied.level), ("A0X4", 2));
    assert!(applied.player_wide);
    let mut second = BTreeMap::new();
    second.insert("A0X4".to_owned(), 2);
    assert_eq!(apply_nv_trait("A186", &second).expect("A186").level, 3);
    // A0DE `SetUnitAbilityLevel(Omo,$41303442,2)` (:62059) is an absolute set.
    let mut high = BTreeMap::new();
    high.insert("A04B".to_owned(), 7);
    let applied = apply_nv_trait("A0DE", &high).expect("A0DE");
    assert_eq!((applied.ability, applied.level), ("A04B", 2));
    assert!(!applied.player_wide);
}

#[test]
fn the_nv_gate_is_et02_only() {
    // Teo :28756 rejects ET02 while Nv==0; :28787 writes Nv=2 after the fusion.
    assert!(!nv_gate_ok("ET02", 0));
    assert!(nv_gate_ok("ET02", 1));
    assert!(nv_gate_ok("ET07", 0), "only ET02 is Nv-gated");
    assert_eq!(nv_after_fusion("ET02"), Some(2));
    assert_eq!(nv_after_fusion("A011"), None);
}
