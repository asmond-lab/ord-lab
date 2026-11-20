//! Requirement (2), unit-data half: `war3map.w3u` weapon rows, the base-SLK rows, and the damage curve.
//!
//! Ported from:
//!
//! * `tests/test_advance_engine_approx.py::WeaponFieldFallback` - h011/h05P sentinels and the
//!   missing-weapon registry, h001 complete, the map really does not carry the inherited value.
//! * the same file's `AdvanceLabel` / engine rows: h011 damage 400 and cooldown 0.55 come from the
//!   map, range is absent (the engine-parent policy of `unit.rs` fills 400 from `hrif`).
//! * `tests/test_cited_rules.py::test_round_clock_and_luffy_attack_come_from_the_map` - h003/H0C4
//!   attack rows, h003 range 420, H0C4 range 625.
//! * `tests/test_proc_armor_source.py::ArmorOnlyAppliesToPhysical` - the armor curve: armour 48
//!   yields exactly 0.25773195876288657 and never moves UNIVERSAL damage.
//! * `tests/test_a11s_damage_scale.py::DamageScaleFormula` - `damage_scale(21) = 1.0`, 41 -> 1.2,
//!   51 -> 1.3, starting level 21 (`set lp[Aoo]=21` at war3map-recovered.j:57269).
//! * `tests/test_line_unit_hp_source.py` - the round-46 unit `o01H` really ships 1,880,000 HP.
//! * `tests/test_cited_rules.py::test_round_one_unit_id_and_hp_come_from_the_map` - the round/boss
//!   id tables (`set mv[1]`, `set hp[10]`, `set hp[60]`).
//!
//! Citations are `war3map.w3u` rawcode + field, `war3map-recovered.j:LINE`, and the base-SLK row
//! names recorded in `unit::BASE_WEAPON_ROWS`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::OnceLock;

use or_ordr_core::episode::{
    armor_multiplier, damage_scale, effective_a11s_level, Difficulty, LaneRow, MapData,
};
use or_ordr_core::lane::{
    stun_seconds, LaneStuns, Stun, A11S_START_LEVEL, STUN_HERO_SECONDS, STUN_NON_HERO_SECONDS,
};
use or_ordr_core::objects::{read_unit_entries, FieldValue, UnitEntry};
use or_ordr_core::unit::{
    Attacker, BaseUnits, MissingWeaponFields, UnitBuilder, WeaponDefect, WeaponDefectKind,
    WeaponField, WeaponKind, WeaponSource, UA1B_MISSING, UA1R_MISSING,
};
use or_ordr_core::unpack::{h, load_script, SCRIPT_FILE};

struct Fixture {
    script: String,
    entries: Vec<UnitEntry>,
    base: BaseUnits,
}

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

fn load() -> Option<Fixture> {
    let unpack = unpack_dir()?;
    let script = load_script(&unpack).ok()?;
    let w3u = std::fs::read(unpack.join("war3map.w3u")).ok()?;
    let entries = read_unit_entries(&w3u).ok()?;
    Some(Fixture {
        script,
        entries,
        base: BaseUnits::builtin(),
    })
}

fn map() -> Option<&'static Fixture> {
    static FIX: OnceLock<Option<Fixture>> = OnceLock::new();
    FIX.get_or_init(load).as_ref()
}

fn skip(test: &str) {
    eprintln!("SKIP {test}: map unpack not found (waves/ is local); set ORDR_UNPACK to run it");
}

fn entry<'a>(entries: &'a [UnitEntry], raw: &str) -> &'a UnitEntry {
    entries
        .iter()
        .find(|entry| entry.new_id == raw)
        .unwrap_or_else(|| panic!("{raw} in war3map.w3u"))
}

fn int_field(entries: &[UnitEntry], raw: &str, field: &str) -> i64 {
    match entry(entries, raw).fields.get(field) {
        Some(FieldValue::Int(value)) => i64::from(*value),
        Some(FieldValue::Float(value)) => *value as i64,
        Some(FieldValue::Str(value)) => value.parse().expect("integer field"),
        None => panic!("{raw}.{field} is absent"),
    }
}

fn text_field(entries: &[UnitEntry], raw: &str, field: &str) -> String {
    match entry(entries, raw).fields.get(field) {
        Some(FieldValue::Str(value)) => value.clone(),
        Some(FieldValue::Int(value)) => value.to_string(),
        Some(FieldValue::Float(value)) => value.to_string(),
        None => panic!("{raw}.{field} is absent"),
    }
}

fn defects(missing: &MissingWeaponFields, raw: &str) -> Vec<(WeaponField, WeaponDefectKind)> {
    missing
        .get(raw)
        .unwrap_or_else(|| panic!("{raw} must be in the defect registry"))
        .iter()
        .map(|WeaponDefect { field, kind }| (*field, *kind))
        .collect()
}

fn compat(
    entries: &[UnitEntry],
    base: &BaseUnits,
    raw: &str,
) -> (or_ordr_core::unit::Attacker, MissingWeaponFields) {
    let mut builder = UnitBuilder::python_compat(entries, base);
    let attacker = builder
        .make(raw)
        .unwrap_or_else(|error| panic!("{raw}: {error}"));
    let missing = builder.take_missing();
    (attacker, missing)
}

fn parent_chain(
    entries: &[UnitEntry],
    base: &BaseUnits,
    raw: &str,
) -> (or_ordr_core::unit::Attacker, MissingWeaponFields) {
    let mut builder = UnitBuilder::new(entries, base);
    let attacker = builder
        .make(raw)
        .unwrap_or_else(|error| panic!("{raw}: {error}"));
    let missing = builder.take_missing();
    (attacker, missing)
}

#[test]
fn weapon_sentinels_are_the_documented_constants() {
    // episode.UA1R_MISSING / UA1B_MISSING.
    assert_eq!(UA1R_MISSING, 0.0);
    assert_eq!(UA1B_MISSING, 0);
}

#[test]
fn h011_and_h05p_use_the_compat_sentinels() {
    let Some(map) = map() else {
        return skip("h011_and_h05p_use_the_compat_sentinels");
    };
    // h011: `war3map.w3u` carries ua1b=400 and ua1c=0.55 but no ua1r.
    let (h011, missing) = compat(&map.entries, &map.base, "h011");
    assert_eq!(h011.dmg, 400, "h011 ua1b@0");
    // The w3u stores an f32; the oracle widens it, so the exact f64 of that f32 is the pinned value.
    assert_eq!(h011.cd, f64::from(0.55f32), "h011 ua1c@0");
    assert_eq!(h011.rng, UA1R_MISSING, "h011 has no ua1r in the map");
    assert_eq!(
        defects(&missing, "h011"),
        vec![(WeaponField::Ua1r, WeaponDefectKind::FieldAbsent)]
    );

    // h05P: no ua1b and no ua1r.
    let (h05p, missing) = compat(&map.entries, &map.base, "h05P");
    assert_eq!(h05p.dmg, UA1B_MISSING);
    assert_eq!(h05p.rng, UA1R_MISSING);
    assert_eq!(
        defects(&missing, "h05P"),
        vec![
            (WeaponField::Ua1b, WeaponDefectKind::FieldAbsent),
            (WeaponField::Ua1r, WeaponDefectKind::FieldAbsent),
        ]
    );
}

#[test]
fn a_complete_unit_is_untouched() {
    let Some(map) = map() else {
        return skip("a_complete_unit_is_untouched");
    };
    let (h001, missing) = compat(&map.entries, &map.base, "h001");
    assert_eq!(h001.rng, 420.0, "h001 ua1r@0");
    assert_eq!(h001.dmg, 24, "h001 ua1b@0");
    assert!(
        !missing.contains("h001"),
        "a complete weapon row is not flagged"
    );
}

#[test]
fn absent_fields_are_not_invented() {
    let Some(map) = map() else {
        return skip("absent_fields_are_not_invented");
    };
    // tests/test_advance_engine_approx.py::test_absent_fields_are_not_invented.
    let h011 = entry(&map.entries, "h011");
    assert!(!h011.fields.contains_key("ua1r"), "h011 has no ua1r");
    assert_eq!(int_field(&map.entries, "h011", "ua1b"), 400);
    let h05p = entry(&map.entries, "h05P");
    assert!(!h05p.fields.contains_key("ua1b"), "h05P has no ua1b");
    assert!(!h05p.fields.contains_key("ua1r"), "h05P has no ua1r");
}

#[test]
fn the_parent_chain_fills_hrif_and_blanks_hbla() {
    let Some(map) = map() else {
        return skip("the_parent_chain_fills_hrif_and_blanks_hbla");
    };
    // h011/h05P derive from `hrif` (damage 16, cooldown 1.5, range 400); h08A derives from `hbla`,
    // which has `rangeN1 = "-"` and therefore no weapon at all.
    let (h011, missing) = parent_chain(&map.entries, &map.base, "h011");
    assert_eq!(h011.rng, 400.0, "hrif range fills the absent ua1r");
    assert_eq!(h011.dmg, 400, "the map's own ua1b still wins");
    assert_eq!(h011.weapon.kind, WeaponKind::Armed);
    assert_eq!(h011.weapon.source, WeaponSource::Parent("hrif".to_owned()));
    assert!(
        missing.get("h011").is_none(),
        "nothing is missing after inheriting"
    );

    let (h05p, _) = parent_chain(&map.entries, &map.base, "h05P");
    assert_eq!(h05p.dmg, 16, "hrif base damage");
    assert_eq!(h05p.rng, 400.0, "hrif range");
    assert_eq!(h05p.weapon.source, WeaponSource::Parent("hrif".to_owned()));

    let (h08a, missing) = parent_chain(&map.entries, &map.base, "h08A");
    assert_eq!(h08a.weapon.kind, WeaponKind::None, "hbla is weaponless");
    assert_eq!(
        h08a.weapon.source,
        WeaponSource::NoWeaponParent("hbla".to_owned())
    );
    assert_eq!(
        defects(&missing, "h08A"),
        vec![
            (WeaponField::Ua1b, WeaponDefectKind::NoWeaponByParent),
            (WeaponField::Ua1r, WeaponDefectKind::NoWeaponByParent),
        ]
    );
}

#[test]
fn the_hrif_base_row_is_the_balance_layers_merged_value() {
    let Some(map) = map() else {
        return skip("the_hrif_base_row_is_the_balance_layers_merged_value");
    };
    // Units/UnitWeapons.slk merged base -> Custom_V0 -> Custom_V1; later layer wins.
    let hrif = map.base.get("hrif").expect("hrif base row");
    assert_eq!(hrif.damage, Some(16));
    assert_eq!(hrif.cooldown, Some(1.5), "cool1");
    assert_eq!(hrif.dice, Some(2));
    assert_eq!(hrif.sides, Some(4));
    assert_eq!(hrif.range, Some(400.0));
    assert_eq!(hrif.acquire, Some(600.0));
    let hbla = map.base.get("hbla").expect("hbla base row");
    assert!(hbla.is_weaponless(), "hbla has no attack");
    assert_eq!(map.base.len(), 16, "the 16 w3u parents this map references");
}

#[test]
fn armor_only_reduces_positive_armor_and_the_curve_is_exact() {
    // tests/test_proc_armor_source.py: game constant 0.06; 1 - 0.06*48/(1+0.06*48).
    // The same IEEE-754 operations run in both languages, so the literal is compared exactly.
    assert_eq!(armor_multiplier(0.0), 1.0);
    assert_eq!(armor_multiplier(48.0), 0.25773195876288657);
    // Negative armor is the map's other branch: 2 - 0.94^-a.
    assert_eq!(armor_multiplier(-10.0), 2.0 - 0.94_f64.powf(10.0));
}

#[test]
fn a11s_damage_scale_is_the_cited_multiplier() {
    // tests/test_a11s_damage_scale.py: 0.79 + 0.01*level.
    assert_eq!(damage_scale(21), 1.0, "the starting level is exactly 1.0");
    // Python asserts places=12; 0.79 + 0.41 is not representable, so 1e-12 is the honest tolerance.
    assert!((damage_scale(41) - 1.2).abs() < 1e-12);
    assert!((damage_scale(51) - 1.3).abs() < 1e-12);
    assert_eq!(
        A11S_START_LEVEL, 21,
        "set lp[Aoo]=21 at war3map-recovered.j:57269"
    );
    // A11S has 46 levels; the stamped level is clamped.
    assert_eq!(effective_a11s_level(0), 0);
    assert_eq!(effective_a11s_level(46), 46);
    assert_eq!(effective_a11s_level(47), 46);
}

#[test]
fn the_starting_level_is_cited_in_the_script() {
    let Some(map) = map() else {
        return skip("the_starting_level_is_cited_in_the_script");
    };
    assert!(map.script.contains("set lp[Aoo]=21"), ":57269");
    assert!(
        map.script.contains("set X0o=lp[m0o]"),
        ":52244/:52271 stamp"
    );
    assert!(
        map.script
            .contains("900000.*(.79+.01*I2R(GetUnitAbilityLevel("),
        "the 900000 scripted hit multiplies by the A11S scale"
    );
    assert!(map
        .script
        .contains("300000.*(.79+.01*I2R(GetUnitAbilityLevel("));
}

#[test]
fn the_bought_and_starting_units_come_from_the_map() {
    let Some(map) = map() else {
        return skip("the_bought_and_starting_units_come_from_the_map");
    };
    // h003 (Luffy) and H0C4 (starting tower) rows from test_cited_rules.py.
    let (h003, _) = compat(&map.entries, &map.base, "h003");
    assert_eq!(h003.dmg, 28);
    assert_eq!(h003.rng, 420.0);
    assert_eq!(h003.cd, f64::from(1.02f32));
    let (tower, _) = compat(&map.entries, &map.base, "H0C4");
    assert_eq!(tower.dmg, 42525);
    assert_eq!(tower.rng, 625.0);
    assert_eq!(tower.cd, f64::from(0.8f32));
    assert_eq!(int_field(&map.entries, "h012", "ua1b"), 580);
    assert_eq!(int_field(&map.entries, "h012", "ua1r"), 450);
    assert_eq!(int_field(&map.entries, "o00I", "uhpm"), 135);
    assert_eq!(int_field(&map.entries, "o00I", "umvs"), 300);
    assert_eq!(int_field(&map.entries, "h003", "umvs"), 522);
}

#[test]
fn the_round_and_boss_id_tables_are_the_script_assignments() {
    let Some(map) = map() else {
        return skip("the_round_and_boss_id_tables_are_the_script_assignments");
    };
    // `episode.read_id_map` reads `set mv[` / `set hp[`; these are the pinned rows.
    let rows = [
        ("set mv[1]=$6f303049", "o00I", 135),
        ("set hp[10]=$6f303156", "o01V", 14_500),
        ("set mv[60]=$6f303247", "o02G", 0),
        ("set hp[60]=$6f303243", "o02C", 0),
    ];
    for (line, raw, hp) in rows {
        assert!(map.script.contains(line), "script line {line}");
        let hex = line
            .split('$')
            .nth(1)
            .expect("rawcode literal is `$`-prefixed");
        assert_eq!(h(hex).expect("rawcode hex"), raw, "{line} decodes to {raw}");
        if hp > 0 {
            assert_eq!(int_field(&map.entries, raw, "uhpm"), hp, "{raw} uhpm");
        }
    }
}

#[test]
fn the_round_46_line_unit_ships_1880k_hp() {
    let Some(map) = map() else {
        return skip("the_round_46_line_unit_ships_1880k_hp");
    };
    // tests/test_line_unit_hp_source.py: the 2.07M per-unit HP is o01H's own w3u value times 1.1.
    let o01h = entry(&map.entries, "o01H");
    assert_eq!(o01h.original, "ogru");
    assert_eq!(int_field(&map.entries, "o01H", "uhpm"), 1_880_000);
    let upgr = text_field(&map.entries, "o01H", "upgr");
    assert!(
        upgr.split(',').any(|token| token == "R00A"),
        "o01H lists the rhpo source R00A: {upgr}"
    );
    // The map's HP multiplier is exactly the rhpo row (1.1); R00O is armour and never moves HP.
    assert_eq!((1_880_000.0f64 * 1.1).round(), 2_068_000.0);
}

#[test]
fn h08a_is_the_weaponless_helpshop_helper() {
    let Some(map) = map() else {
        return skip("h08a_is_the_weaponless_helpshop_helper");
    };
    let h08a = entry(&map.entries, "h08A");
    assert_eq!(h08a.original, "hbla");
    assert_eq!(text_field(&map.entries, "h08A", "upgr"), "R037,R035,R03A");
    assert!(
        !h08a.fields.contains_key("uman"),
        "max mana is base SLK, absent"
    );
    let uabi = text_field(&map.entries, "h08A", "uabi");
    let tokens: Vec<&str> = uabi.split(',').collect();
    assert_eq!(tokens.len(), 11, "eleven static abilities: {uabi}");
}

#[test]
fn the_weapon_registry_is_keyed_by_the_map_rawcode() {
    let Some(map) = map() else {
        return skip("the_weapon_registry_is_keyed_by_the_map_rawcode");
    };
    // Both defects are reachable raws; every other playable unit has both fields. h08A is excluded
    // on purpose: it is the 도움소 helper, never an army unit, so Python's reachable set skips it even
    // though the compat policy would flag its absent weapon block.
    let mut flagged = BTreeMap::new();
    for raw in ["h011", "h05P", "h001", "h003", "h012", "H0C4"] {
        let (_, missing) = compat(&map.entries, &map.base, raw);
        if let Some(entry) = missing.get(raw) {
            flagged.insert(raw, entry.len());
        }
    }
    assert_eq!(
        flagged,
        BTreeMap::from([("h011", 1usize), ("h05P", 2usize)]),
        "the compat policy flags exactly the two incomplete rows"
    );
}

// ---------------------------------------------------------------------------------------------
// War Stomp stun state (`A0JW`, base `AOws`).
// ---------------------------------------------------------------------------------------------

/// The port's hero predicate: a non-empty `war3map.w3u` `upro` means hero (`env::is_hero_unit`,
/// oracle `episode.is_hero_unit`). `uher` is absent from this map, so it cannot be the flag.
fn hero_flag(map: &MapData, raw: &str) -> bool {
    match map.field(raw, "upro") {
        Some(FieldValue::Str(text)) => !text.is_empty(),
        Some(FieldValue::Int(value)) => *value != 0,
        Some(FieldValue::Float(value)) => *value != 0.0,
        None => false,
    }
}

#[test]
fn the_stomp_stun_is_three_seconds_on_a_non_hero_and_one_and_a_half_on_a_hero() {
    // A0JW keeps ahdu@1 = 1.5 and the base non-hero Dur1 = 3; Wrs1@1 = 0.0 only removes damage.
    assert_eq!(STUN_NON_HERO_SECONDS, 3.0, "base AOws Dur1");
    assert_eq!(STUN_HERO_SECONDS, 1.5, "A0JW ahdu@1");
    assert_eq!(stun_seconds(false), 3.0);
    assert_eq!(stun_seconds(true), 1.5);
}

#[test]
fn a_stun_expires_exactly_at_the_stomp_duration() {
    let mut stun = Stun::at(4.0);
    assert!(!stun.is_stunned(4.0), "a fresh actor is not stunned");
    assert_eq!(stun.expires_at(), None);
    assert_eq!(stun.apply_for(false), Some(7.0), "4 + 3");
    assert!(stun.is_stunned(4.0));
    assert!(stun.is_stunned(6.999));
    assert!(
        !stun.is_stunned(7.0),
        "the end instant itself is not stunned"
    );
    assert_eq!(stun.expires_at(), Some(7.0));
    assert_eq!(stun.remaining(6.0), 1.0);
    assert_eq!(stun.remaining(8.0), 0.0);
    assert_eq!(
        stun.apply_for(true),
        Some(7.0),
        "1.5 is shorter than what is left"
    );
}

#[test]
fn a_later_stun_extends_the_end_and_never_stacks() {
    let mut stun = Stun::at(0.0);
    assert_eq!(stun.apply_for(false), Some(3.0));
    assert_eq!(
        stun.apply_for(false),
        Some(3.0),
        "a refresh at the same instant replaces, never adds"
    );
    stun.tick(2.0);
    assert_eq!(stun.apply_for(false), Some(5.0), "t=2 + 3 extends 3 to 5");
    assert_eq!(
        stun.apply_for(true),
        Some(5.0),
        "a shorter hero stun never shortens an active one"
    );
    stun.tick(1.0);
    assert_eq!(stun.apply_for(true), Some(5.0), "t=3 + 1.5 = 4.5 < 5");
    assert!(stun.is_stunned(4.9));
    assert!(!stun.is_stunned(5.0));
    stun.clear();
    assert_eq!(stun.expires_at(), None);
    assert!(!stun.is_stunned(0.0));
}

#[test]
fn stun_queries_are_pure_and_ticking_only_moves_the_clock() {
    let mut stun = Stun::at(1.0);
    stun.apply_for(false);
    let before = stun;
    assert!(stun.is_stunned(2.0));
    let _ = stun.expires_at();
    let _ = stun.remaining(2.0);
    let _ = stun.now();
    assert_eq!(stun, before, "queries must not mutate the state");
    stun.tick(0.5);
    assert_eq!(stun.now(), 1.5);
    assert_eq!(
        stun.expires_at(),
        Some(4.0),
        "ticking never moves the end instant"
    );
    assert!(stun.is_stunned(3.999));
    assert!(!stun.is_stunned(4.0));
}

#[test]
fn lane_stuns_follow_line_pushes_and_removals() {
    let mut stuns = LaneStuns::new();
    assert!(stuns.is_empty());
    stuns.push();
    stuns.push();
    stuns.push();
    assert_eq!(stuns.len(), 3);
    assert_eq!(stuns.apply(1, false), Some(3.0));
    assert_eq!(stuns.apply(2, false), Some(3.0));
    assert!(!stuns.is_stunned(0, 0.0));
    assert!(stuns.is_stunned(1, 0.0));
    assert!(stuns.is_stunned(2, 0.0));
    assert_eq!(stuns.apply(9, false), None, "out of range");
    assert_eq!(stuns.apply_seconds(9, 3.0), None);
    assert!(!stuns.is_stunned(9, 0.0));
    assert_eq!(stuns.remaining(9, 0.0), 0.0);

    stuns.tick(2.0);
    stuns.remove(0);
    assert_eq!(stuns.len(), 2);
    assert!(stuns.is_stunned(0, 2.0), "the old row 1 is now row 0");
    assert_eq!(stuns.expires_at(0), Some(3.0));
    assert_eq!(stuns.remaining(0, 2.0), 1.0);
    stuns.tick(1.0);
    assert!(!stuns.is_stunned(0, 3.0));

    stuns.push();
    assert!(
        !stuns.is_stunned(2, 3.0),
        "a row pushed later starts unstunned at the current clock"
    );
    assert_eq!(stuns.apply(2, true), Some(4.5), "t=3 + 1.5");
    assert_eq!(stuns.row(2).map(Stun::now), Some(3.0));
    stuns.clear(2);
    assert!(!stuns.is_stunned(2, 3.0));

    stuns.sync(5);
    assert_eq!(stuns.len(), 5, "sync grows, never shrinks");
    stuns.sync(2);
    assert_eq!(stuns.len(), 5);
    assert_eq!(stuns.now(), 3.0);
}

#[test]
fn a_stunned_lane_row_is_still_readable_by_every_lane_reader() {
    // The shape every reader of `LaneRow` sees today: hp, armor, speed, position, boss_raw, a11s,
    // a9a1. The stun lives beside the row, so nothing here moves.
    let row = LaneRow {
        hp: 135.0,
        armor: 0.0,
        speed: 300,
        position: 0.5,
        boss_raw: None,
        a11s: A11S_START_LEVEL as i64,
        a9a1: 1,
        a04m: 0,
        a11y: Default::default(),
        max_hp: 0.0,
        regen: 0.0,
        sid: 0,
        ..Default::default()
    };
    let mut stuns = LaneStuns::new();
    stuns.push();
    stuns.apply(0, false);
    assert!(stuns.is_stunned(0, 0.0));

    assert_eq!(row.hp, 135.0, "damage arithmetic still reads hp");
    assert_eq!(row.armor, 0.0);
    assert_eq!(row.speed, 300);
    assert_eq!(row.position, 0.5);
    assert_eq!(row.boss_raw, None);
    assert_eq!(row.a11s, 21);
    assert_eq!(row.a9a1, 1, "the bounty tag still reads a9a1");
    assert_eq!(damage_scale(effective_a11s_level(row.a11s)), 1.0);
    assert_eq!(row.clone(), row, "the row does not carry the stun");

    // Pinned serialized shape: a new field is only safe as `#[serde(skip)]`/`#[serde(default)]`.
    let json = serde_json::to_value(&row).expect("LaneRow serializes");
    let keys: BTreeSet<&str> = json
        .as_object()
        .expect("LaneRow is an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        BTreeSet::from(["a11s", "a9a1", "armor", "boss_raw", "hp", "position", "speed"]),
        "the golden snapshot shape is exactly these seven fields"
    );
    let round_trip: LaneRow = serde_json::from_value(json).expect("LaneRow deserializes");
    assert_eq!(round_trip, row);

    // A boss row is the same shape with its tag.
    let boss = LaneRow {
        boss_raw: Some("o01V".to_owned()),
        ..row
    };
    assert_eq!(boss.boss_raw.as_deref(), Some("o01V"));
    assert_eq!(boss.hp, 135.0);
}

#[test]
fn an_attacker_stun_is_invisible_to_serialization() {
    let mut unit = Attacker::new("h003", 28, 1, 1, 1.02, 420.0);
    assert_eq!(unit.stun, Stun::new(), "a new attacker is unstunned");
    let before = serde_json::to_string(&unit).expect("attacker serializes");
    unit.stun.apply_for(false);
    assert!(unit.stun.is_stunned(0.0));
    assert_eq!(
        serde_json::to_string(&unit).expect("attacker serializes"),
        before,
        "the stun is skipped, so the golden snapshot shape cannot move"
    );
    let restored: Attacker = serde_json::from_str(&before).expect("attacker deserializes");
    assert_eq!(restored.stun, Stun::new());
    assert_eq!(restored.raw, "h003");
}

#[test]
fn every_lane_row_is_a_non_hero_so_the_lane_stun_is_three_seconds() {
    let Some(_) = map() else {
        return skip("every_lane_row_is_a_non_hero_so_the_lane_stun_is_three_seconds");
    };
    let global = MapData::global().expect("map tables load");

    // Positive control: the predicate really does find heroes in this table (61 w3u rows).
    assert!(hero_flag(global, "H0BX"), "H0BX carries upro");
    let heroes = global
        .units
        .keys()
        .filter(|raw| hero_flag(global, raw))
        .count();
    assert_eq!(heroes, 61, "the 61 w3u rows that override upro");

    // Every rawcode the lane spawns (60 mv[] rows, 8 hp[] boss rows) lacks upro.
    let mut raws: BTreeSet<String> = BTreeSet::new();
    for round in 1..=60 {
        for (raw, _, _, _) in global
            .round_spawn_units(round, Difficulty::Easy)
            .expect("round spawns")
        {
            raws.insert(raw);
        }
    }
    for raw in global.boss_ids.values() {
        raws.insert(raw.clone());
    }
    assert_eq!(raws.len(), 63, "the distinct rawcodes mv[] and hp[] name");
    for raw in &raws {
        assert!(!hero_flag(global, raw), "{raw} must not carry upro");
    }
    assert_eq!(
        stun_seconds(false),
        3.0,
        "every lane row takes the non-hero 3 s"
    );
}
