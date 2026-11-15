//! Pins the 광폭화 (berserk) spawn rule the round lane timer adds.
//!
//! The map text is `war3map-recovered.j`. `g0o` is the 0.5 s lane timer started each round
//! (`:18894-:18900`); `Xk` counts its firings (`:52256-:52257`) and `gk` counts the bodies already
//! added. At `Xk==15` while `gk<=4` (`:52274`) the map creates a SECOND unit of the round's own raw
//! (`mv[Dk]`, `:52277`) at the alternate rect `q[m0o]`, announces 광폭화 몬스터가 소환되었습니다
//! (`:52280`), and tags it with `$41313031`(A901)/`$41313033`(A903)/`$41303852`(A08R)/
//! `$41303851`(A08Q), sets fly height 10 and scale 2.82, issues the `berserk` immediate order, then
//! `gk=gk+1`. `uk=35` (`:18899`) resets `Xk`/`gk` every round, so the rule adds exactly one body per
//! round on EVERY difficulty, capped at five.
//!
//! This file records what the abilities actually do, so the "does it affect Easy/Normal?" question
//! is answered from the object data instead of from the trigger's shape.

use or_ordr_core::objects::{parse_w3a, ObjectTable, ObjectValue};

const W3A: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../waves/ordr-2331-rules/unpack/war3map.w3a"
);

fn table() -> ObjectTable {
    let bytes = std::fs::read(W3A).expect("war3map.w3a is part of the map fixture");
    parse_w3a(&bytes).expect("w3a parses")
}

fn entry<'a>(table: &'a ObjectTable, raw: &str) -> &'a or_ordr_core::objects::ObjectEntry {
    table
        .entries
        .iter()
        .find(|entry| entry.new_id == raw || entry.original == raw)
        .unwrap_or_else(|| panic!("{raw} is defined in w3a"))
}

fn numeric(value: &ObjectValue) -> Option<i64> {
    match value {
        ObjectValue::Int(value) => Some(i64::from(*value)),
        ObjectValue::Real(value) | ObjectValue::Unreal(value) => Some(*value as i64),
        _ => None,
    }
}

fn field(table: &ObjectTable, raw: &str, name: &str) -> Option<i64> {
    let entry = entry(table, raw);
    entry
        .fields
        .get(name)
        .or_else(|| entry.fields.get(&format!("{name}@1")))
        .and_then(numeric)
}

/// The berserk the map applies on Easy and Normal has zero magnitude.
///
/// `A08R` is base `Absk` (the map's berserk) with `bsk1=0`/`bsk2=0`. `bsk1` is the damage-taken
/// multiplier and `bsk2` the movement-speed multiplier, so a zero pair means the buff changes
/// neither: the body is the round's own unit, once more.
#[test]
fn a08r_is_a_zero_magnitude_berserk() {
    let table = table();
    assert_eq!(entry(&table, "A08R").original, "Absk");
    assert_eq!(field(&table, "A08R", "bsk1"), Some(0));
    assert_eq!(field(&table, "A08R", "bsk2"), Some(0));
}

/// The armour tags on the berserk body carry no armour value.
///
/// `A901`/`A902`/`A903`/`A11S` are all base `AId1` with `Idef=0`. An item-armour row with zero
/// armour adds nothing, so the tag cannot change the body's `udef`.
#[test]
fn the_berserk_armour_tags_add_no_armour() {
    let table = table();
    for raw in ["A901", "A902", "A903", "A11S"] {
        assert_eq!(entry(&table, raw).original, "AId1", "{raw} must be an item-armour row");
        assert_eq!(field(&table, raw, "Idef"), Some(0), "{raw} adds no armour");
    }
}

/// The damage arms are reserved for the top two difficulties.
///
/// `A08S`/`A12E`/`A128` are base `ACnr` with 1,000,000 / 500,000 / 1,200,000 point damage, and
/// `A08T`/`A0RT`/`A0RR` are base `ACav`. The trigger adds `A08S`+`A08T` only at `Lp==5` and
/// `A128`+`A0RT` only at `Lp==6` (`:52288-:52300`), so Easy and Normal take neither arm.
#[test]
fn the_damage_arms_belong_to_the_top_difficulties() {
    let table = table();
    for (raw, expected) in [("A08S", 1_000_000), ("A12E", 500_000), ("A128", 1_200_000)] {
        assert_eq!(entry(&table, raw).original, "ACnr", "{raw} must be the point-damage row");
        assert_eq!(field(&table, raw, "Oar1"), Some(expected), "{raw} point damage");
    }
    for raw in ["A08T", "A0RT", "A0RR"] {
        assert_eq!(entry(&table, raw).original, "ACav", "{raw} must be the cleave row");
    }
}

/// The simulator does not add the body yet, and this test says so out loud.
///
/// `MapData::round_spawn_units` builds 35 bodies and inserts the round>50 boss; it does not append
/// the `Xk==15` copy. Adding it would change every `env::tests` snapshot and the `golden-episodes`
/// replay against `rust/oracle/golden.json`, because the Python oracle does not model it either.
/// The rule therefore has to land in the oracle first, in the same change; until then this test
/// keeps the gap visible instead of letting the doc comment be the only record.
#[test]
fn the_simulator_does_not_yet_add_the_berserk_body() {
    let map = or_ordr_core::episode::MapData::global().expect("map unpack present");
    let wave = map
        .round_spawn_units(3, or_ordr_core::episode::Difficulty::Easy)
        .expect("round 3");
    assert_eq!(
        wave.len(),
        35,
        "the map adds a 36th body at the 15th lane tick; this asserts the simulator still does not, \
         so this test must be deleted (not edited) when the oracle learns the rule"
    );
}
