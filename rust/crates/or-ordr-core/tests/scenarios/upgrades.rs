//! Requirement (2), research half: `war3map.w3q` values, the MSF cascades and the line-tech table.
//!
//! Ported from the Python oracle's pins:
//!
//! * `tests/test_episode.py::Run6::test_w3q_values` - R000/R008/R00E/R00F rows, `name`, `researchers`.
//! * `tests/test_episode.py::Run6::test_cascades_and_start` - R004's cascade, 28 start levels, `bonus`.
//! * `tests/test_line_techs_source.py` - `LINE_TECHS` round-trips against the `A5t` difficulty chain
//!   in `war3map-recovered.j` (the four extras are `rhpo` upgrades owned by Player(5); the line
//!   techs are Player(6)).
//! * `tests/test_line_unit_hp_source.py` - R00O is `rarm`, R00N is `rhpo` (round-46 HP is 1.9M base
//!   data; the HP multiplier is only the rhpo row).
//! * `tests/test_navi_step43_sources.py::KcMana::test_r037_consumer_is_h08a` - R037's w3q row.
//! * `tests/test_upgrades.py` pins (`next_cost`, `can_research`) via the real table, not a fixture.
//!
//! Citations are `war3map.w3q` field ids (`gglb@0`, `gba1@0`, ...) and `war3map-recovered.j:LINE`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use or_ordr_core::episode::{line_techs, Difficulty};
use or_ordr_core::objects::read_unit_fields_python_compat;
use or_ordr_core::unpack::{load_script, load_wts, SCRIPT_FILE, WTS_FILE};
use or_ordr_core::upgrades::{LevelState, UpgradeTable, W3qValue};

struct Fixture {
    table: UpgradeTable,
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
    let wts = load_wts(&unpack).ok()?;
    let w3u = std::fs::read(unpack.join("war3map.w3u")).ok()?;
    let w3q = std::fs::read(unpack.join("war3map.w3q")).ok()?;
    let units = read_unit_fields_python_compat(&w3u).ok()?;
    let table = UpgradeTable::load(&w3q, &units, &script, &wts).ok()?;
    Some(Fixture { table })
}

fn map() -> Option<&'static Fixture> {
    static FIX: OnceLock<Option<Fixture>> = OnceLock::new();
    FIX.get_or_init(load).as_ref()
}

fn skip(test: &str) {
    eprintln!("SKIP {test}: map unpack not found (waves/ is local); set ORDR_UNPACK to run it");
}

fn real_field(table: &UpgradeTable, id: &str, field: &str) -> f64 {
    let entry = table.get(id).unwrap_or_else(|| panic!("{id} in w3q"));
    match entry.fields.get(&(field.to_owned(), 0)) {
        Some(W3qValue::Int(value)) => f64::from(*value),
        Some(W3qValue::Real(value)) => f64::from(*value),
        Some(W3qValue::Str(value)) => value.parse().expect("real string"),
        None => panic!("{id}.{field}@0 is absent"),
    }
}

/// Python's `_tech_effect`: `gef1@0` resolved through the wts table.
fn effect(table: &UpgradeTable, code: &str) -> String {
    let entry = table.get(code).unwrap_or_else(|| panic!("{code} in w3q"));
    let Some(value) = entry.fields.get(&("gef1".to_owned(), 0)) else {
        return String::new();
    };
    match value {
        W3qValue::Str(text) => match text.strip_prefix("TRIGSTR_") {
            Some(rest) => {
                let id: u32 = rest.parse().expect("TRIGSTR_<n>");
                table
                    .strings
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| text.clone())
            }
            None => text.clone(),
        },
        other => other.to_py_str(),
    }
}

/// The `A5t` body: from its declaration to the first `endfunction` line.
fn a5t_body(script: &str) -> &str {
    let start = script
        .find("function A5t takes nothing returns nothing")
        .expect("A5t declaration");
    let rest = &script[start..];
    let mut offset = 0usize;
    for line in rest.split('\n') {
        if line.trim() == "endfunction" {
            return &rest[..offset];
        }
        offset += line.len() + 1;
    }
    panic!("A5t has no endfunction");
}

/// `Lp -> [(player, tech code, level)]`, parsed exactly like `test_line_techs_source.py`.
fn difficulty_grants(script: &str) -> BTreeMap<u8, Vec<(u8, String, i64)>> {
    let body = a5t_body(script);
    let pos = body.find("if Lp==1 then").expect("Lp==1 branch");
    let mut depth = 0u32;
    let mut lp: Option<u8> = None;
    let mut owner: Option<u8> = None;
    let mut out: BTreeMap<u8, Vec<(u8, String, i64)>> = BTreeMap::new();
    for line in body[pos..].split('\n') {
        let text = line.trim();
        let branch = text
            .strip_prefix("elseif Lp==")
            .or_else(|| text.strip_prefix("if Lp=="))
            .and_then(|rest| rest.strip_suffix(" then"));
        if let Some(digit) = branch {
            depth += 1;
            lp = Some(digit.parse().expect("single digit Lp"));
            continue;
        }
        if text == "endif" {
            depth -= 1;
            if depth == 0 {
                break;
            }
            continue;
        }
        if text.starts_with("if ") && text.ends_with(" then") {
            depth += 1;
            continue;
        }
        if text.starts_with("elseif ") {
            continue;
        }
        if let Some(rest) = text
            .strip_prefix("set W5t=Player(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            owner = Some(rest.parse().expect("player id"));
            continue;
        }
        if let Some(rest) = text
            .strip_prefix("call SetPlayerTechResearched(W5t,$")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            let (hex, level) = rest.split_once(',').expect("tech call shape");
            assert_eq!(hex.len(), 8, "tech rawcode is 8 hex digits: {text}");
            let code = or_ordr_core::h(hex).expect("tech hex");
            let level: i64 = level.parse().expect("tech level");
            let lp = lp.unwrap_or_else(|| panic!("tech call outside an Lp branch: {text}"));
            let owner = owner.unwrap_or_else(|| panic!("tech call before set W5t: {text}"));
            out.entry(lp).or_default().push((owner, code, level));
        }
    }
    out
}

fn merged(grants: &BTreeMap<u8, Vec<(u8, String, i64)>>, lp: u8) -> BTreeMap<String, i64> {
    grants
        .get(&lp)
        .expect("difficulty branch")
        .iter()
        .map(|(_, code, level)| (code.clone(), *level))
        .collect()
}

fn owners(grants: &BTreeMap<u8, Vec<(u8, String, i64)>>, lp: u8) -> BTreeMap<String, u8> {
    grants[&lp]
        .iter()
        .map(|(owner, code, _)| (code.clone(), *owner))
        .collect()
}

fn as_levels(table: &[(&str, f64)]) -> BTreeMap<String, i64> {
    table
        .iter()
        .map(|(code, level)| ((*code).to_owned(), *level as i64))
        .collect()
}

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn the_real_w3q_has_110_entries_and_40_ratx_upgrades() {
    let Some(map) = map() else {
        return skip("the_real_w3q_has_110_entries_and_40_ratx_upgrades");
    };
    assert_eq!(map.table.len(), 110, "war3map.w3q object entries");
    assert_eq!(map.table.ratx.len(), 40, "attack-damage (ratx) upgrades");
}

#[test]
fn r000_matches_its_w3q_row() {
    let Some(map) = map() else {
        return skip("r000_matches_its_w3q_row");
    };
    // `war3map.w3q` R000: gba1, gmo1, glvl, gglb, gglm, glmb, greq@13 (TRIGSTR -> R00H).
    let ratx = &map.table.ratx["R000"];
    assert_eq!(ratx.base, 7250.0, "R000 gba1@0");
    assert_eq!(ratx.increment, 725.0, "R000 gmo1@0");
    assert_eq!(ratx.max, 21, "R000 glvl@0");
    assert_eq!(ratx.gold, 70, "R000 gglb@0");
    assert_eq!(ratx.gold_inc, 50, "R000 gglm@0");
    assert_eq!(ratx.wood, 0, "R000 glmb@0");
    assert_eq!(ratx.req13.as_deref(), Some("R00H"), "R000 greq@13");
    assert_eq!(
        map.table.name("R000").as_deref(),
        Some("전설 업그레이드"),
        "R000 gnam@1 via war3map.wts"
    );
}

#[test]
fn r008_r00e_and_r00f_match_their_w3q_rows() {
    let Some(map) = map() else {
        return skip("r008_r00e_and_r00f_match_their_w3q_rows");
    };
    let r008 = &map.table.ratx["R008"];
    assert_eq!(
        (
            r008.base,
            r008.increment,
            r008.max,
            r008.gold,
            r008.gold_inc
        ),
        (200.0, 200.0, 16, 10, 20)
    );
    let r00e = &map.table.ratx["R00E"];
    assert_eq!((r00e.base, r00e.increment, r00e.max), (20.0, 30.0, 15));
    let r00f = &map.table.ratx["R00F"];
    assert_eq!((r00f.base, r00f.increment, r00f.max), (3.0, 3.0, 7));
}

#[test]
fn next_cost_is_gold_plus_increment_times_level() {
    let Some(map) = map() else {
        return skip("next_cost_is_gold_plus_increment_times_level");
    };
    // `ordr/upgrades.py::next_cost(uid, lv) = (gold + gold_inc * lv, wood)` on the real table.
    let cases = [
        ("R000", 0, (70, 0)),
        ("R000", 2, (170, 0)),
        ("R000", 3, (220, 0)),
        ("R008", 0, (10, 0)),
        ("R008", 3, (70, 0)),
        ("R00E", 0, (5, 0)),
        ("R00E", 3, (20, 0)),
        ("R00F", 3, (9, 0)),
        ("R004", 0, (90, 0)),
        ("R004", 3, (240, 0)),
        ("R002", 3, (150, 0)),
    ];
    for (id, level, expected) in cases {
        assert_eq!(
            map.table.next_cost(id, level).expect("known ratx upgrade"),
            expected,
            "{id} at level {level}"
        );
    }
    // Every ratx row on this map carries glmb@0 = 0, so the wood component is really 0.
    for (id, ratx) in &map.table.ratx {
        let (_, wood) = map.table.next_cost(id, 7).expect("known ratx upgrade");
        assert_eq!(wood, ratx.wood, "{id} wood is the w3q glmb@0 value");
    }
    assert!(
        map.table.next_cost("R999", 0).is_err(),
        "unknown id is an error"
    );
}

#[test]
fn can_research_enforces_level_max_and_the_thirteenth_level_gate() {
    let Some(map) = map() else {
        return skip("can_research_enforces_level_max_and_the_thirteenth_level_gate");
    };
    // R000 max 21, greq@13 = R00H: the level-13 research needs the r00h upgrade.
    assert!(map.table.can_research("R000", 11, false).expect("R000"));
    assert!(!map.table.can_research("R000", 12, false).expect("R000"));
    assert!(map.table.can_research("R000", 12, true).expect("R000"));
    assert!(map.table.can_research("R000", 13, true).expect("R000"));
    assert!(!map.table.can_research("R000", 21, true).expect("R000"));
    // R008 has no greq@13 and max 16.
    assert!(map.table.can_research("R008", 15, false).expect("R008"));
    assert!(!map.table.can_research("R008", 16, false).expect("R008"));
    assert!(map.table.can_research("R999", 0, true).is_err());
}

#[test]
fn cascades_are_the_msf_children() {
    let Some(map) = map() else {
        return skip("cascades_are_the_msf_children");
    };
    // `function MSF takes` at war3map-recovered.j:20433.
    assert_eq!(
        map.table.cascades["R000"],
        strs(&["R02V", "R01X", "R01J", "R01Z", "R02B", "R02S", "R01Y", "R001"]),
        "R000 grants eight children"
    );
    assert_eq!(map.table.cascades["R002"], strs(&["R023", "R020"]));
    assert_eq!(
        map.table.cascades["R003"],
        strs(&["R00C", "R005", "R02W", "R00D", "R02J"])
    );
    assert_eq!(
        map.table.cascades["R004"],
        strs(&["R022", "R006", "R02Q", "R01T", "R01U"])
    );
}

#[test]
fn applies_researchers_and_start_levels_are_the_map_tables() {
    let Some(map) = map() else {
        return skip("applies_researchers_and_start_levels_are_the_map_tables");
    };
    assert_eq!(map.table.applies.len(), 461, "units with an upgr field");
    assert_eq!(map.table.researchers.len(), 22, "upgrades with a ures list");
    assert_eq!(
        map.table.start_levels.len(),
        28,
        "upgrades granted at creation"
    );
    assert!(!map.table.start_levels.contains_key("R00F"));
    assert_eq!(map.table.start_levels.get("R00E"), Some(&1));
    assert!(map.table.start_levels.values().all(|level| *level == 1));

    assert_eq!(map.table.applies["h012"], strs(&["R00E"]));
    assert!(map.table.researchers["R000"]
        .iter()
        .any(|raw| raw == "h06Q"));
    assert!(map.table.researchers["R004"]
        .iter()
        .any(|raw| raw == "h06Q"));
}

#[test]
fn research_advances_the_cascade_and_bonus_sums_the_row() {
    let Some(map) = map() else {
        return skip("research_advances_the_cascade_and_bonus_sums_the_row");
    };
    let mut levels = LevelState::default();
    map.table.research("R004", &mut levels).expect("R004");
    assert_eq!(levels.get("R022"), 1, "R004's first cascade child");
    for child in &map.table.cascades["R004"] {
        assert_eq!(levels.get(child), 1, "{child} cascaded +1");
    }
    // h012 lists R00E (w3u upgr); base 20 + mod 30 * (L-1).
    let mut state = LevelState::default();
    state.0.insert("R00E".to_owned(), 2);
    assert_eq!(map.table.bonus("h012", &state), 50.0);
    state.0.insert("R00E".to_owned(), 15);
    assert_eq!(map.table.bonus("h012", &state), 20.0 + 30.0 * 14.0);
    state.0.insert("R00E".to_owned(), 0);
    assert_eq!(map.table.bonus("h012", &state), 0.0);
    assert_eq!(map.table.bonus("h999", &state), 0.0);
}

#[test]
fn r037_is_the_helpshop_mana_regen_upgrade() {
    let Some(map) = map() else {
        return skip("r037_is_the_helpshop_mana_regen_upgrade");
    };
    // tests/test_navi_step43_sources.py: R037 base Rugf, gef1 TRIGSTR_9705 -> rmnr, gba1 .7, gba2 250.
    let entry = map.table.get("R037").expect("R037 in w3q");
    assert_eq!(entry.original, "Rugf");
    let Some(W3qValue::Str(raw_effect)) = entry.fields.get(&("gef1".to_owned(), 0)) else {
        panic!("R037 gef1@0 must be a string");
    };
    assert_eq!(raw_effect, "TRIGSTR_9705");
    assert_eq!(effect(&map.table, "R037"), "rmnr");
    // The real is stored as f32; widened to f64 it is 0.699999988079071, so 1e-6 is the honest
    // tolerance here (the oracle asserts the same value with `places=6`).
    assert!(
        (real_field(&map.table, "R037", "gba1") - 0.7).abs() < 1e-6,
        "R037 gba1@0"
    );
    assert_eq!(real_field(&map.table, "R037", "gba2"), 250.0);
}

#[test]
fn line_techs_match_the_a5t_difficulty_chain() {
    let Some(map) = map() else {
        return skip("line_techs_match_the_a5t_difficulty_chain");
    };
    let unpack = unpack_dir().expect("unpack while fixture is live");
    let script = load_script(&unpack).expect("script");
    let grants = difficulty_grants(&script);
    assert_eq!(
        grants.keys().copied().collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 6],
        "A5t has six Lp branches (:5003-:5182)"
    );

    // tests/test_line_techs_source.py round-trips EASY and NORMAL exactly. For HARD..NIGHTMARE the
    // script's Player(5) branch also researches two HP techs for the player's own units; those are
    // `rhpo` rows `_tech_mods` applies to player-5 units, never to the line, so `LINE_TECHS` omits
    // them. Pin that instead of weakening the equality.
    for difficulty in Difficulty::ALL {
        let lp = difficulty as u8;
        let merged_grants = merged(&grants, lp);
        let expected = as_levels(line_techs(difficulty));
        let owner = owners(&grants, lp);
        for (code, level) in &expected {
            assert_eq!(
                merged_grants.get(code),
                Some(level),
                "{difficulty:?}: {code} must come from A5t"
            );
        }
        let extras: BTreeMap<&String, &i64> = merged_grants
            .iter()
            .filter(|(code, _)| !expected.contains_key(*code))
            .collect();
        match difficulty {
            Difficulty::Easy | Difficulty::Normal => {
                assert!(
                    extras.is_empty(),
                    "{difficulty:?} has no omitted extra: {extras:?}"
                )
            }
            _ => {
                assert_eq!(
                    extras.len(),
                    2,
                    "{difficulty:?} omits two Player(5) HP techs"
                );
                for (code, level) in extras {
                    assert_eq!(*level, 1, "{code} level");
                    assert_eq!(owner[code], 5, "{code} belongs to Player(5)");
                    assert_eq!(effect(&map.table, code), "rhpo", "{code} is rhpo");
                }
            }
        }
    }

    let easy = owners(&grants, 1);
    assert_eq!(
        (easy["R01D"], easy["R00Y"]),
        (5, 5),
        "the two easy extras are Player(5)'s"
    );
    assert_eq!(
        (easy["R00O"], easy["R00B"]),
        (6, 6),
        "line techs are Player(6)"
    );
    let normal = owners(&grants, 2);
    assert_eq!((normal["R01E"], normal["R00Z"]), (5, 5));
    assert_eq!((normal["R00O"], normal["R00N"], normal["R00A"]), (6, 6, 6));
}

#[test]
fn the_line_techs_are_armour_and_hp_rows() {
    let Some(map) = map() else {
        return skip("the_line_techs_are_armour_and_hp_rows");
    };
    // tests/test_line_unit_hp_source.py: R00O is rarm, R00N is rhpo; the four extras are rhpo.
    for code in ["R01D", "R00Y", "R01E", "R00Z", "R00N"] {
        assert_eq!(effect(&map.table, code), "rhpo", "{code} effect");
    }
    assert_eq!(effect(&map.table, "R00O"), "rarm", "R00O is armour, not HP");
    let unpack = unpack_dir().expect("unpack while fixture is live");
    let wts = load_wts(&unpack).expect("wts");
    // The two names live in war3map.wts comment lines, which `parse_wts` deliberately does not keep.
    assert!(wts.contains("업그레이드: R00O"), "war3map.wts names R00O");
    assert!(wts.contains("업그레이드: R00N"), "war3map.wts names R00N");
    assert!(wts.contains("rarm") && wts.contains("rhpo"));
}

#[test]
fn the_unpack_has_no_base_slk() {
    let Some(_map) = map() else {
        return skip("the_unpack_has_no_base_slk");
    };
    let unpack = unpack_dir().expect("unpack while fixture is live");
    let slk: Vec<_> = std::fs::read_dir(&unpack)
        .expect("unpack dir")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".slk"))
        .collect();
    assert!(slk.is_empty(), "no base SLK in the unpack: {slk:?}");
    assert!(unpack.join(WTS_FILE).is_file());
}
