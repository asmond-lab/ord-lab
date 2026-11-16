//! Requirement (2), 조합 economy half: the simulator's recipe numbers equal the map's own numbers.
//!
//! Ported from the Python oracle's pins, each named in the test that carries it:
//!
//! * `tests/test_fusion_hex_fj.py` - 267 recipes / 1574 requirement rows / 25 hex-`fj` GOLD rows /
//!   225,000 gold across every GOLD row / the 15 recipes that were free before the hex fix.
//! * `tests/test_ifct_lumber_source.py` + `tests/test_fusion_quest.py` - `IFCT` is lumber only and
//!   costs `n + inflation`, 6 recipes carry exactly one IFCT row.
//! * `tests/test_chct_requirement_source.py` - CHCT charges, the four charge recipes, A0K6.
//! * `tests/test_step35_fuse_gates.py` - SKPT 4 on A18P, RMAX 40 on A1A6, board-only kinds.
//! * `tests/test_episode.py::test_parse` - A00D and A037's exact cost rows.
//! * `ordr/episode.py::recipes()` (the filter the simulator keeps) - 232 recipes, 200,000 gold.
//!
//! Every number below is read from the real `waves/ordr-2331-rules/unpack/WAR3MAP`, not a fixture.
//! When the unpack is absent the corpus-dependent tests skip with a message, like
//! `citation_parity.rs` does.
//!
//! Citations are `war3map-recovered.j:LINE`; the recipe block's first line is the
//! `call SaveBoolean(ok,$<ability>,1,true)` head whose body carries the pinned rows.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::OnceLock;

use or_ordr_core::fusion::{
    available_gated, cast_checks_ok, cast_time, charge_cost, charge_need, gated_castable,
    ifct_rows, is_gated_recipe, needs, parse_recipe_cast_times, parse_recipes, pick_target_ok,
    requires_pick, rmax_round, skpt_need, usable, usable_gated, GateState, Recipe, BOARD_ONLY,
    CONDITIONAL_CHECKS, IFCT_LV_STEP, PASS_CHECKS, PICK_TARGET_ABILITY,
};
use or_ordr_core::jass_int;
use or_ordr_core::objects::{parse_w3a, read_unit_fields_python_compat, FieldValue, UnitFields};
use or_ordr_core::unpack::{h, load_script, SCRIPT_FILE};

struct Fixture {
    script: String,
    w3u: Vec<u8>,
    w3a: Vec<u8>,
    recipes: BTreeMap<String, Recipe>,
    units: UnitFields,
}

/// Map unpack discovery, same contract as `citation_parity.rs`: `ORDR_UNPACK`, else `waves/` above
/// the manifest directory.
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
    let w3a = std::fs::read(unpack.join("war3map.w3a")).ok()?;
    let recipes = parse_recipes(&script).ok()?;
    let units = read_unit_fields_python_compat(&w3u).ok()?;
    Some(Fixture {
        script,
        w3u,
        w3a,
        recipes,
        units,
    })
}

fn map() -> Option<&'static Fixture> {
    static FIX: OnceLock<Option<Fixture>> = OnceLock::new();
    FIX.get_or_init(load).as_ref()
}

fn skip(test: &str) {
    eprintln!("SKIP {test}: map unpack not found (waves/ is local); set ORDR_UNPACK to run it");
}

/// Every `SaveInteger(fj,Hj,dj,<literal>)` capture, in script order.
fn fj_literals(script: &str) -> Vec<&str> {
    const NEEDLE: &str = "SaveInteger(fj,Hj,dj,";
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = script[pos..].find(NEEDLE) {
        let start = pos + rel + NEEDLE.len();
        let Some(end_rel) = script[start..].find(')') else {
            break;
        };
        let end = start + end_rel;
        out.push(&script[start..end]);
        pos = end;
    }
    out
}

/// `episode.recipes()`'s script order: every recipe head's ability id, first occurrence first.
///
/// `parse_recipes` returns a `BTreeMap`, so the script order has to be recovered from the heads
/// here. Python's dict keeps first-insertion order, so a duplicate head must not move an entry.
fn script_order(script: &str) -> Vec<String> {
    const NEEDLE: &str = "call SaveBoolean(ok,$";
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = script[pos..].find(NEEDLE) {
        let start = pos + rel + NEEDLE.len();
        let Some(raw) = script.get(start..start + 8) else {
            break;
        };
        if raw.len() == 8 && raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            if let Ok(ability) = h(raw) {
                if seen.insert(ability.clone()) {
                    out.push(ability);
                }
            }
        }
        pos = start;
    }
    out
}

/// `episode.recipes()` with `REQUIRE_CASTER = False`: usable, has UNIT rows, every result exists
/// in `w3u`. This is the list the simulator actually iterates.
fn episode_recipes(fixture: &Fixture) -> Vec<(String, Recipe)> {
    let mut out = Vec::new();
    for ability in script_order(&fixture.script) {
        let Some(recipe) = fixture.recipes.get(&ability) else {
            continue;
        };
        if !usable(recipe) {
            continue;
        }
        let (units_needed, _gold, _wood) = needs(recipe, 0);
        if units_needed.is_empty()
            || !recipe
                .results
                .iter()
                .all(|(raw, _)| fixture.units.contains_key(raw))
        {
            continue;
        }
        out.push((ability, recipe.clone()));
    }
    out
}

fn gold_of(recipe: &Recipe) -> i64 {
    needs(recipe, 0).1
}

#[test]
fn the_map_has_1574_jass_integer_rows_and_25_hex_rows() {
    let Some(map) = map() else {
        return skip("the_map_has_1574_jass_integer_rows_and_25_hex_rows");
    };
    // `SaveInteger(fj,Hj,dj,(\$?[0-9a-fA-F]+))` - ordr/fusion.py::_REQ.
    let rows = fj_literals(&map.script);
    assert_eq!(rows.len(), 1574, "fj rows in war3map-recovered.j");
    let hex_rows: Vec<&str> = rows
        .iter()
        .copied()
        .filter(|r| r.starts_with('$'))
        .collect();
    assert_eq!(hex_rows.len(), 25, "25 `$`-prefixed fj rows");
    let distinct: BTreeSet<&str> = hex_rows.iter().copied().collect();
    assert_eq!(
        distinct,
        BTreeSet::from(["$1388", "$2710", "$7530"]),
        "only three literal values are written in hex"
    );
}

#[test]
fn jass_literal_base_is_hex_for_dollar_and_decimal_otherwise() {
    // :84696 `SaveInteger(dE,20,1,50)` vs :84699 `...,$64`.
    assert_eq!(jass_int("50").expect("decimal"), 50);
    assert_eq!(jass_int("$64").expect("hex"), 100);
    assert_eq!(jass_int("$1388").expect("hex"), 5000);
    assert_eq!(jass_int("$2710").expect("hex"), 10000);
    assert_eq!(jass_int("$7530").expect("hex"), 30000);
}

#[test]
fn every_recipe_and_requirement_row_is_parsed() {
    let Some(map) = map() else {
        return skip("every_recipe_and_requirement_row_is_parsed");
    };
    assert_eq!(map.recipes.len(), 267, "recipes in the script");
    let rows: usize = map.recipes.values().map(|recipe| recipe.req.len()).sum();
    assert_eq!(rows, 1574, "requirement rows (one per fj literal)");
    assert_eq!(script_order(&map.script).len(), 267, "recipe heads");
}

#[test]
fn the_hex_rows_carry_their_map_gold_cost() {
    let Some(map) = map() else {
        return skip("the_hex_rows_carry_their_map_gold_cost");
    };
    // Every pinned row is `SaveInteger(fj,Hj,dj,$1388|$2710|$7530)` inside the recipe's body.
    // HEX_GOLD from tests/test_fusion_hex_fj.py, plus the two extra rows it asserts.
    let cases = [
        (
            "A007",
            5000,
            "war3map-recovered.j:45662 head, $1388 at :45698",
        ),
        (
            "A0S0",
            30000,
            "war3map-recovered.j:45750 head, $7530 at :45791",
        ),
        (
            "A19W",
            10000,
            "war3map-recovered.j:48575 head, $2710 at :48626",
        ),
        (
            "TEST",
            10000,
            "war3map-recovered.j:49256 head, $2710 at :49277",
        ),
        ("A19U", 10000, "war3map-recovered.j:48727 head"),
        (
            "A0Y3",
            10000,
            "war3map-recovered.j:48634 head, $2710 at :48670",
        ),
    ];
    for (ability, gold, citation) in cases {
        let recipe = map
            .recipes
            .get(ability)
            .unwrap_or_else(|| panic!("{ability} must parse ({citation})"));
        assert_eq!(gold_of(recipe), gold, "{ability} gold ({citation})");
        let gold_rows: Vec<_> = recipe.req.iter().filter(|row| row.kind == "GOLD").collect();
        assert_eq!(
            gold_rows.len(),
            1,
            "{ability} has one GOLD row ({citation})"
        );
        assert!(gold_rows[0].hex_literal, "{ability} GOLD is a $hex row");
    }
    // `assertIn(f'SaveInteger(fj,Hj,dj,${gold:x})', SCRIPT_TEXT)`.
    for literal in [
        "SaveInteger(fj,Hj,dj,$1388)",
        "SaveInteger(fj,Hj,dj,$2710)",
        "SaveInteger(fj,Hj,dj,$7530)",
    ] {
        assert!(map.script.contains(literal), "script contains {literal}");
    }
}

#[test]
fn gold_requirement_coverage_is_25_recipes_and_225000_gold() {
    let Some(map) = map() else {
        return skip("gold_requirement_coverage_is_25_recipes_and_225000_gold");
    };
    // Before the hex fix these 25 GOLD rows vanished and 15 recipes were craftable for 0 gold.
    let mut gold: Vec<(String, i64)> = map
        .recipes
        .iter()
        .filter(|(_, recipe)| recipe.req.iter().any(|row| row.kind == "GOLD"))
        .map(|(ability, recipe)| (ability.clone(), gold_of(recipe)))
        .collect();
    gold.sort();
    assert_eq!(gold.len(), 25, "recipes with a GOLD row");
    let total: i64 = gold.iter().map(|(_, value)| value).sum();
    assert_eq!(total, 225_000, "30000 + 9*5000 + 15*10000");
    let count = |value: i64| gold.iter().filter(|(_, v)| *v == value).count();
    assert_eq!(count(5000), 9, "nine $1388 rows");
    assert_eq!(count(10000), 15, "fifteen $2710 rows");
    assert_eq!(count(30000), 1, "one $7530 row");
}

#[test]
fn the_fifteen_previously_free_recipes_now_cost_gold() {
    let Some(map) = map() else {
        return skip("the_fifteen_previously_free_recipes_now_cost_gold");
    };
    let free_before = [
        "A007", "A0S0", "A0UH", "A0RP", "A1A5", "A02O", "A10A", "A0Y3", "A0Y9", "A0XT", "A1AD",
        "A0Y6", "A0YK", "A10V", "A12C",
    ];
    assert_eq!(free_before.len(), 15);
    let kept: BTreeSet<String> = episode_recipes(map)
        .into_iter()
        .map(|(ability, _)| ability)
        .collect();
    for ability in free_before {
        let recipe = map
            .recipes
            .get(ability)
            .unwrap_or_else(|| panic!("{ability} must parse"));
        assert!(usable(recipe), "{ability} is usable");
        assert!(
            kept.contains(ability),
            "{ability} reaches episode.recipes()"
        );
        assert!(gold_of(recipe) > 0, "{ability} costs gold");
    }
}

#[test]
fn usable_is_234_recipes_and_pick_is_a_six_recipe_pass_check() {
    let Some(map) = map() else {
        return skip("usable_is_234_recipes_and_pick_is_a_six_recipe_pass_check");
    };
    // `usable()` is a kind filter, not a money check: it stays 234 before and after the hex fix.
    let usable_count = map.recipes.values().filter(|recipe| usable(recipe)).count();
    assert_eq!(usable_count, 234, "usable recipes (test_fusion_hex_fj.py)");
    assert!(!PASS_CHECKS.contains(&"PICK"), "PICK is not unconditional");
    assert!(CONDITIONAL_CHECKS.contains(&"PICK"));

    let pick: Vec<&String> = map
        .recipes
        .iter()
        .filter(|(_, recipe)| recipe.req.iter().any(|row| row.kind == "PICK"))
        .map(|(ability, _)| ability)
        .collect();
    assert_eq!(pick.len(), 6, "six PICK recipes");
    for ability in pick {
        let recipe = &map.recipes[ability];
        assert!(usable(recipe), "{ability} usable");
        let row = recipe
            .req
            .iter()
            .find(|row| row.kind == "PICK")
            .expect("PICK row");
        // `($5049434b)` is written as hex; the parser keeps the literal for non-UNIT kinds.
        assert_eq!(
            row.value, "41383030",
            "{ability} PICK value is the A800 hex"
        );
        assert_eq!(row.count, 1, "{ability} PICK count 1");
    }

    // RDUN recipes (IS01..IS14) have no handler and no carrier: never usable.
    for (ability, recipe) in &map.recipes {
        if recipe.req.iter().any(|row| row.kind == "RDUN") {
            assert!(!usable(recipe), "{ability} with RDUN must stay unusable");
            assert!(!usable_gated(recipe), "{ability} is not gated either");
        }
        if recipe.req.iter().any(|row| row.kind == "PICK") {
            assert!(usable(recipe), "{ability} with PICK is usable");
        }
    }

    // Board-only kinds: SPEC + GREN feed the recipe board only (13 recipes; TEST is ITEM).
    let board_only = map
        .recipes
        .values()
        .filter(|recipe| {
            recipe
                .req
                .iter()
                .any(|row| BOARD_ONLY.contains(&row.kind.as_str()))
        })
        .count();
    assert_eq!(board_only, 13, "SPEC/GREN recipe-board entries");
}

#[test]
fn episode_recipes_keep_232_recipes_and_200000_gold() {
    let Some(map) = map() else {
        return skip("episode_recipes_keep_232_recipes_and_200000_gold");
    };
    // `ordr/episode.py::recipes()` with REQUIRE_CASTER=False: usable, UNIT rows, results in w3u.
    // Measured from the map: 232 recipes, 200,000 gold (the filter drops 35 of the 267).
    let kept = episode_recipes(map);
    assert_eq!(kept.len(), 232, "recipes the simulator keeps");
    let gold: i64 = kept.iter().map(|(_, recipe)| gold_of(recipe)).sum();
    assert_eq!(gold, 200_000, "gold across episode.recipes()");
    assert!(
        kept.iter().any(|(ability, _)| ability == "A0K6"),
        "A0K6 survives the filter (CHCT recipe)"
    );
}

#[test]
fn chct_recipes_spend_charges() {
    let Some(map) = map() else {
        return skip("chct_recipes_spend_charges");
    };
    // Cxo :8798 checks `Kp>=jxo`, oNo :62878 spends; `set Kp[Aoo]=2` at :57273.
    let charge_recipes: Vec<&String> = map
        .recipes
        .iter()
        .filter(|(_, recipe)| charge_need(recipe) != 0)
        .map(|(ability, _)| ability)
        .collect();
    assert_eq!(
        charge_recipes,
        vec!["A0K2", "A0K3", "A0K4", "A0K6"],
        "the four CHCT recipes"
    );
    for ability in &charge_recipes {
        assert_eq!(charge_need(&map.recipes[*ability]), 1, "{ability} spends 1");
        assert!(usable(&map.recipes[*ability]), "{ability} is usable");
    }

    let a0k6 = &map.recipes["A0K6"]; // war3map-recovered.j:45212
    assert_eq!(a0k6.results, vec![("h0CK".to_owned(), 1)]);
    let (units, gold, wood) = needs(a0k6, 0);
    assert_eq!(units, BTreeMap::from([("h023".to_owned(), 1)]));
    assert_eq!((gold, wood), (0, 10), "h023 + 10 lumber, no gold");
    assert_eq!(charge_need(a0k6), 1);
    assert_eq!(charge_cost(&map.recipes, "A0K6"), 1);
    assert_eq!(charge_cost(&map.recipes, "A00D"), 0);
    assert!(
        map.script.contains("set Kp[Aoo]=2"),
        ":57273 initial charge"
    );
}

#[test]
fn ifct_is_lumber_only_and_inflates_by_five() {
    let Some(map) = map() else {
        return skip("ifct_is_lumber_only_and_inflates_by_five");
    };
    // cxo :38611-:38619 checks LUMBER, WNo :32092-:32097 spends `wj + Lv[p]`; Pv[Aoo]=5 :57282.
    assert_eq!(IFCT_LV_STEP, 5);
    let if01 = &map.recipes["IF01"]; // war3map-recovered.j:45362
    assert_eq!(ifct_rows(if01), 1);
    assert_eq!(needs(if01, 0).1, 0, "IFCT contributes no gold");
    assert_eq!(needs(if01, 0).2, 3, "n=3 at inflation 0");
    assert_eq!(
        needs(if01, 10).1,
        0,
        "IFCT contributes no gold under inflation"
    );
    assert_eq!(needs(if01, 10).2, 13, "n + inflation = 3 + 10");

    let ifct_recipes: Vec<&String> = map
        .recipes
        .iter()
        .filter(|(_, recipe)| ifct_rows(recipe) != 0)
        .map(|(ability, _)| ability)
        .collect();
    assert_eq!(ifct_recipes.len(), 6, "IF01..IF06 carry IFCT");
    for ability in ifct_recipes {
        let recipe = &map.recipes[ability];
        assert_eq!(ifct_rows(recipe), 1, "{ability} has exactly one IFCT row");
        let (_, gold, wood) = needs(recipe, 0);
        let gold_rows: i64 = recipe
            .req
            .iter()
            .filter(|row| row.kind == "GOLD")
            .map(|row| row.count)
            .sum();
        assert_eq!(gold, gold_rows, "{ability}: gold is the GOLD rows only");
        assert_eq!(gold, 0, "{ability} carries no gold");
        let rows: i64 = recipe
            .req
            .iter()
            .filter(|row| row.kind == "WOOD" || row.kind == "IFCT")
            .map(|row| row.count)
            .sum();
        assert_eq!(wood, rows, "{ability}: wood is WOOD + IFCT");
        assert_eq!(
            needs(recipe, 5).1,
            0,
            "{ability}: still no gold under inflation"
        );
        assert_eq!(
            needs(recipe, 5).2,
            wood + 5,
            "{ability}: n + 5 per IFCT row"
        );
    }
    assert!(
        map.script.contains("set Pv[Aoo]=5"),
        ":57282 inflation step"
    );
}

#[test]
fn skpt_and_rmax_are_player_state_gates() {
    let Some(map) = map() else {
        return skip("skpt_and_rmax_are_player_state_gates");
    };
    // SKPT: yxo :78728 / SNo :27490; RMAX: Txo :29168 / kNo :56662-:56663.
    let a18p = &map.recipes["A18P"]; // war3map-recovered.j:45892
    assert_eq!(skpt_need(a18p), 4, "A18P spends 4 trait points");
    assert_eq!(rmax_round(a18p), None);
    assert!(!usable(a18p), "SKPT keeps A18P out of usable()");
    assert!(usable_gated(a18p), "A18P is gated, not dropped");
    assert_eq!(a18p.results, vec![("h08Q".to_owned(), 1)]);

    let a1a6 = &map.recipes["A1A6"]; // war3map-recovered.j:46088
    assert_eq!(skpt_need(a1a6), 0);
    assert_eq!(rmax_round(a1a6), Some(40), "A1A6's last round is 40");
    assert!(!usable(a1a6), "RMAX keeps A1A6 out of usable()");
    assert!(usable_gated(a1a6), "A1A6 is gated, not dropped");
    assert_eq!(a1a6.results, vec![("h05G".to_owned(), 1)]);
}

#[test]
fn needs_reads_two_unrelated_recipe_rows_exactly() {
    let Some(map) = map() else {
        return skip("needs_reads_two_unrelated_recipe_rows_exactly");
    };
    // tests/test_episode.py::test_parse.
    let a00d = &map.recipes["A00D"]; // war3map-recovered.j:39007
    assert_eq!(a00d.results, vec![("h00K".to_owned(), 1)]);
    let (units, gold, wood) = needs(a00d, 0);
    assert_eq!(
        units,
        BTreeMap::from([("h003".to_owned(), 1), ("h009".to_owned(), 1)]),
        "A00D ingredient counts"
    );
    assert_eq!((gold, wood), (0, 0));

    let a037 = &map.recipes["A037"]; // war3map-recovered.j:42633
    assert_eq!(needs(a037, 0).2, 3, "A037's map wood cost");
    assert_eq!(
        needs(a037, 0).0,
        BTreeMap::from([
            ("h01T".to_owned(), 1),
            ("h01V".to_owned(), 1),
            ("h02K".to_owned(), 1),
        ]),
        "A037 ingredients (sorted map)"
    );
    assert_eq!(a037.results, vec![("h03K".to_owned(), 1)]);
}

#[test]
fn the_w3u_carrier_for_a00d_lists_it() {
    let Some(map) = map() else {
        return skip("the_w3u_carrier_for_a00d_lists_it");
    };
    // `assertIn("A00D", W3U["h003"]["uabi"])` - the cast path needs a carrier.
    let uabi = map.units["h003"].get("uabi").expect("h003 uabi").clone();
    let FieldValue::Str(uabi) = uabi else {
        panic!("h003 uabi must be a string field");
    };
    assert!(uabi.split(',').any(|token| token == "A00D"), "{uabi}");
    // The compat table is keyed by new_id, so the one in-place entry lands under NUL.
    assert!(
        !map.units.contains_key("hpea"),
        "compat keying keeps the oracle defect"
    );
}

#[test]
fn the_w3u_table_is_the_oracle_dictionary() {
    let Some(map) = map() else {
        return skip("the_w3u_table_is_the_oracle_dictionary");
    };
    // The episode.recipes() filter walks this dictionary; a different key count moves the 232.
    assert_eq!(map.units.len(), 1408, "python-compat w3u keys");
    assert_eq!(map.w3u.len(), 831_562, "war3map.w3u byte length");
}

// ---------------------------------------------------------------------------
// `fuse_recipe` is labelled `Full` in `audit.rs`. These tests pin the three
// places the Rust port is shallower than the map, so the label can be demoted
// with evidence rather than argued.
// ---------------------------------------------------------------------------

fn line(map: &Fixture, number: usize) -> &str {
    map.script
        .lines()
        .nth(number - 1)
        .unwrap_or_else(|| panic!(":{number} is inside the script"))
        .trim()
}

/// Every `w3u` rawcode whose `uabi` names `ability`.
fn carriers_of<'a>(map: &'a Fixture, ability: &str) -> Vec<&'a str> {
    map.units
        .iter()
        .filter(|(_, fields)| {
            matches!(fields.get("uabi"), Some(FieldValue::Str(list))
                if list.split(',').any(|token| token == ability))
        })
        .map(|(raw, _)| raw.as_str())
        .collect()
}

fn autonomous_env() -> or_ordr_core::env::EpisodeEnv {
    use or_ordr_core::episode::{Difficulty, EpisodeConfig};
    let mut config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 500,
        ..EpisodeConfig::default()
    };
    config.profile = "autonomous".to_owned();
    config.control_mode = "policy".to_owned();
    let mut env = or_ordr_core::env::EpisodeEnv::new(config);
    env.reset(500, Difficulty::Easy);
    env.state.gold = 1_000_000;
    env.state.lumber = 100_000;
    env.state.chct = 100;
    env.state.traits = 100;
    env
}

/// `usable_gated` keeps `SKPT`/`RMAX`/`ITEM` recipes reachable through `ep.gated_recipes()` in the
/// oracle (`oracle/frozen_sources/ordr/env.py:1845-1860` handles `gated` in `_fuse_recipe`). The
/// Rust port has no gated path: `MapData::recipes` is built with `usable()` (episode.rs) and
/// `available_fuses`/`fuse_one` only walk that list, so the six gated recipes are unreachable even
/// with every resource.
///
/// Three of them are genuinely castable on the map (a `w3u` carrier names the ability): A011
/// (h02T, h0BQ), A18P (h02X) and A1A6 (h03K). ET02/ET07 are the chat recipes (no `uabi` carrier)
/// and TEST is board-only. Their absence is the demotion evidence.
#[test]
fn the_six_gated_recipes_are_outside_the_env_action_space() {
    let Some(map) = map() else {
        return skip("the_six_gated_recipes_are_outside_the_env_action_space");
    };
    let gated = ["A011", "A18P", "A1A6", "ET02", "ET07", "TEST"];
    for ability in gated {
        let recipe = &map.recipes[ability];
        assert!(!usable(recipe), "{ability} is gated, not plain-usable");
        assert!(
            usable_gated(recipe),
            "{ability} must be kept by usable_gated() so a gate can reach it"
        );
    }

    assert_eq!(carriers_of(map, "A011"), ["h02T", "h0BQ"]);
    assert_eq!(carriers_of(map, "A18P"), ["h02X"]);
    assert_eq!(carriers_of(map, "A1A6"), ["h03K"]);
    for ability in ["ET02", "ET07", "TEST"] {
        assert!(
            carriers_of(map, ability).is_empty(),
            "{ability} is not a unit spell"
        );
    }

    let mut env = autonomous_env();
    let ids: BTreeSet<String> = env
        .state
        .map
        .recipes
        .iter()
        .map(|(ability, _)| ability.clone())
        .collect();
    for ability in gated {
        assert!(
            !ids.contains(ability),
            "{ability} is not in MapData::recipes, the only list the env walks"
        );
        assert!(
            !or_ordr_core::env::available_fuses(&env.state).contains(&ability.to_owned()),
            "{ability} is not an available fuse even with every resource"
        );
    }
    let mask = or_ordr_core::env::build_mask(&mut env.state);
    for ability in gated {
        assert!(
            !mask.contains(&format!("fuse:{ability}")),
            "fuse:{ability} must not be in the mask"
        );
    }
}

/// The PICK check is not free: `Zxo` :34938-:34948 fails unless the spell target carries A800
/// (`$41383030`). Each of the six PICK recipe abilities is a `w3u` ability of one A800 carrier
/// (the RDUN results), so the cast is possible, but the target must be another A800 carrier.
/// `fusion::PASS_CHECKS` used to treat PICK as always-true; it now lives in
/// `fusion::CONDITIONAL_CHECKS` and the env's `fuse:<ability>` token still carries no target, so
/// the check is exposed but not evaluated by the env. The 14 RDUN recipes, by contrast, have no
/// `w3u` carrier, so excluding them from `usable()` is consistent and is not part of the demotion.
#[test]
fn pick_is_a_conditional_check_whose_a800_target_the_env_does_not_carry() {
    let Some(map) = map() else {
        return skip("pick_is_a_pass_check_whose_a800_target_check_is_dropped");
    };
    assert!(line(map, 34_938).starts_with("function Zxo takes nothing returns nothing"));
    assert!(line(map, 34_942).contains("if GetUnitAbilityLevel(gxo,Xxo)==0 then"));
    assert!(line(map, 34_943).contains("선택할 수 없습니다"));
    assert!(line(map, 34_944).contains("set yj=1"));
    assert!(
        !PASS_CHECKS.contains(&"PICK"),
        "PICK is not an unconditional check"
    );
    assert!(CONDITIONAL_CHECKS.contains(&"PICK"));

    let carriers: BTreeSet<&str> = map
        .units
        .iter()
        .filter(|(_, fields)| {
            matches!(fields.get("uabi"), Some(FieldValue::Str(list))
                if list.split(',').any(|token| token == "A800"))
        })
        .map(|(raw, _)| raw.as_str())
        .collect();
    assert_eq!(
        carriers,
        BTreeSet::from([
            "h065", "h06T", "h06U", "h06V", "h06W", "h06X", "h06Y", "h06Z", "h070", "h071", "h072",
            "h073", "h09K", "h09L",
        ]),
        "A800 is carried only by the fourteen RDUN results"
    );

    let mut rdun_results: BTreeSet<&str> = BTreeSet::new();
    let mut rdun_recipes = 0;
    for recipe in map.recipes.values() {
        if recipe.req.iter().any(|row| row.kind == "RDUN") {
            rdun_recipes += 1;
            rdun_results.extend(recipe.results.iter().map(|(raw, _)| raw.as_str()));
        }
    }
    assert_eq!(rdun_recipes, 14, "fourteen RDUN recipes");
    assert_eq!(
        rdun_results, carriers,
        "each RDUN recipe yields one A800 unit"
    );

    // The map registers no `tk[1]`/`tk[2]` filter for RDUN: every occurrence is a requirement row,
    // so `TriggerEvaluate(null)` returns false and `lBo` reports 0, which `OBo` reads as a pass.
    // That is moot for reachability: none of the 14 RDUN recipe abilities is a `w3u` `uabi` token.
    for number in 1..=14 {
        assert!(
            carriers_of(map, &format!("IS{number:02}")).is_empty(),
            "IS{number:02} has no carrier"
        );
    }
    for (ability, carrier) in [
        ("A0QG", "h06T"),
        ("A19S", "h073"),
        ("A19T", "h071"),
        ("A19U", "h06X"),
        ("A19V", "h09K"),
        ("A19W", "h06U"),
    ] {
        assert_eq!(carriers_of(map, ability), [carrier], "{ability} carrier");
    }
    let rdun_sites: Vec<(usize, &str)> = map
        .script
        .lines()
        .enumerate()
        .filter(|(_, text)| text.contains("5244554e"))
        .map(|(index, text)| (index + 1, text.trim()))
        .collect();
    assert_eq!(rdun_sites.len(), 15, "14 rows plus the board display site");
    for (number, text) in &rdun_sites[..14] {
        assert_eq!(*text, "call SaveInteger(qj,Hj,dj,$5244554e)", ":{number}");
    }
    // :63699 is the recipe-board tooltip's PICK/RDUN branch, not a check or a spend.
    assert_eq!(rdun_sites[14].0, 63_699);
    assert_eq!(
        rdun_sites[14].1,
        "elseif Lwt==$53504543 or Lwt==$5244554e then"
    );
    assert!(!map.script.contains("SaveTriggerHandle(tk,1,$5244554e"));
    assert!(!map.script.contains("SaveTriggerHandle(tk,2,$5244554e"));

    // PICK recipes are usable and inside episode.recipes(), so the env offers them with no target.
    let pick: BTreeSet<&str> = map
        .recipes
        .iter()
        .filter(|(_, recipe)| recipe.req.iter().any(|row| row.kind == "PICK"))
        .map(|(ability, _)| ability.as_str())
        .collect();
    assert_eq!(pick.len(), 6);
    let kept: BTreeSet<String> = episode_recipes(map)
        .into_iter()
        .map(|(ability, _)| ability)
        .collect();
    for ability in pick {
        assert!(
            kept.contains(ability),
            "{ability} reaches episode.recipes()"
        );
    }
}

/// The `fuse_recipe` reason cites the recipe block as ":45245 onward". The block is
/// `call SaveBoolean(ok,$<ability>,1,true)` heads; the first is :39007 and there are 267 of them.
/// :45245 is a requirement row inside SP01, not a head.
#[test]
fn the_recipe_block_starts_at_39007() {
    let Some(map) = map() else {
        return skip("the_recipe_block_starts_at_39007");
    };
    let first = map
        .script
        .lines()
        .position(|text| text.starts_with("call SaveBoolean(ok,$"))
        .expect("the script has recipe heads")
        + 1;
    assert_eq!(first, 39_007);
    assert_eq!(map.script.matches("call SaveBoolean(ok,$").count(), 267);
    assert!(!line(map, 45_245).starts_with("call SaveBoolean(ok,"));
    assert_eq!(line(map, 45_245), "call SaveInteger(qj,Hj,dj,$53504543)");
}

/// Step47: the 14 `RDUN` recipes are board rows nothing in the map can evaluate.
///
/// A recipe is evaluated only by `l0t` :4332-:4355, which reads `pI` (the recipe key) and runs
/// `OBo`/`SBo`/`iBo` over that key's rows. The key reaches `pI` from exactly two places: a
/// `Set pI=GetSpellAbilityId()` cast (30 sites) or a literal `set pI=$<key>` (82 sites). So an
/// `RDUN` recipe is reachable only if its key is a `war3map.w3a` ability or a literal `pI` value -
/// and `IS01`..`IS14` are neither. What is left is the recipe board, which prints the `RDUN`/`PICK`
/// row as an effect string (:63699). `usable()` therefore excludes them for the right reason, and
/// the `fuse` family no longer carries them as an 이세계 gap.
#[test]
fn rdun_recipes_are_board_rows_nothing_can_evaluate() {
    let Some(map) = map() else {
        return skip("rdun_recipes_are_board_rows_nothing_can_evaluate");
    };
    let rdun: BTreeSet<String> = map
        .recipes
        .iter()
        .filter(|(_, recipe)| recipe.req.iter().any(|row| row.kind == "RDUN"))
        .map(|(key, _)| key.clone())
        .collect();
    let expected: BTreeSet<String> = (1..=14).map(|n| format!("IS{n:02}")).collect();
    assert_eq!(rdun, expected, "the 14 RDUN recipes are IS01..IS14");

    // (1) no `w3a` ability, so no `GetSpellAbilityId()` can ever return one.
    let abilities = parse_w3a(&map.w3a).expect("w3a parses");
    for key in &rdun {
        assert!(
            !abilities
                .entries
                .iter()
                .any(|entry| &entry.new_id == key || &entry.original == key),
            "{key} must not be a w3a ability"
        );
    }

    // (2) no literal `set pI=` site names one, so the chat/unit-event paths do not fire them.
    let literal_pi: BTreeSet<String> = map
        .script
        .lines()
        .filter_map(|text| text.trim().strip_prefix("set pI=$"))
        .filter_map(|hex| h(hex).ok())
        .collect();
    assert!(
        literal_pi.len() >= 80,
        "the literal `set pI=` census is {} sites",
        literal_pi.len()
    );
    assert!(
        literal_pi.is_disjoint(&rdun),
        "no literal pI site names an IS key: {:?}",
        literal_pi.intersection(&rdun).collect::<Vec<_>>()
    );

    // (3) the only reader of the recipe store is `l0t`, and it is reached only through `pI`.
    assert_eq!(map.script.matches("OBo(pI,").count(), 1);
    assert_eq!(map.script.matches("call SBo(pI,").count(), 1);
    assert_eq!(map.script.matches("call iBo(pI,").count(), 1);

    // (4) `spec` rows (`SP01`..`SP09`, the `A801` 희귀위습 recipes) are the same shape.
    let spec: BTreeSet<String> = map
        .recipes
        .iter()
        .filter(|(_, recipe)| recipe.req.iter().any(|row| row.kind == "SPEC"))
        .map(|(key, _)| key.clone())
        .collect();
    assert_eq!(spec.len(), 9, "nine SPEC recipes");
    assert!(spec.is_disjoint(&literal_pi));
    for key in &spec {
        assert!(!abilities
            .entries
            .iter()
            .any(|entry| &entry.new_id == key || &entry.original == key));
    }
}

/// Step47: `PICK`'s target ability is the row's own `sk` value, `A800` (`$41383030`) on all six
/// rows - the tag `war3map.w3a` gives "이세계 도박시 15% 확률로 획득", i.e. "this unit came out of
/// the 이세계 draw". `A801` is the 희귀위습 tag and belongs to the `SPEC` rows, not to `PICK`.
#[test]
fn the_six_pick_rows_gate_on_the_isekai_tag_a800() {
    let Some(map) = map() else {
        return skip("the_six_pick_rows_gate_on_the_isekai_tag_a800");
    };
    let picked: Vec<(&str, &str)> = map
        .recipes
        .iter()
        .filter_map(|(key, recipe)| {
            recipe
                .req
                .iter()
                .find(|row| row.kind == "PICK")
                .map(|row| (key.as_str(), row.value.as_str()))
        })
        .collect();
    assert_eq!(picked.len(), 6, "six PICK recipes");
    for (key, value) in &picked {
        assert_eq!(*value, "41383030", "{key} PICK value is A800");
    }
    assert_eq!(PICK_TARGET_ABILITY, "A800");
    // The targets are the 14 `RDUN` results, and the six PICK abilities ride on six of them.
    let carriers: BTreeSet<&str> = carriers_of(map, "A800").into_iter().collect();
    assert_eq!(carriers.len(), 14);
    for (key, _) in &picked {
        for carrier in carriers_of(map, key) {
            assert!(
                carriers.contains(carrier),
                "{key} rides on {carrier}, which is an A800 target"
            );
        }
    }
    // `SPEC`'s value is the other tag.
    for (key, recipe) in &map.recipes {
        if let Some(row) = recipe.req.iter().find(|row| row.kind == "SPEC") {
            assert_eq!(row.value, "41383031", "{key} SPEC value is A801");
        }
    }
}

// ---------------------------------------------------------------------------
// The gated path, the PICK target and the cast time. These are the three
// gaps that demoted `fuse_recipe`; the default `usable()` list and the compat
// goldens below are untouched.
// ---------------------------------------------------------------------------

fn have(pairs: &[(&str, i64)]) -> BTreeMap<String, i64> {
    pairs
        .iter()
        .map(|(raw, count)| ((*raw).to_owned(), *count))
        .collect()
}

/// `episode.gated_recipes()` on the real script, in rawcode order.
fn gated_on_map(map: &Fixture) -> Vec<(String, Recipe)> {
    map.recipes
        .iter()
        .filter(|(_, recipe)| is_gated_recipe(recipe, |raw| map.units.contains_key(raw)))
        .map(|(ability, recipe)| (ability.clone(), recipe.clone()))
        .collect()
}

#[test]
fn gated_recipes_are_castable_through_the_fusion_gate() {
    let Some(map) = map() else {
        return skip("gated_recipes_are_castable_through_the_fusion_gate");
    };
    let gated = gated_on_map(map);
    let names: Vec<&str> = gated.iter().map(|(ability, _)| ability.as_str()).collect();
    assert_eq!(
        names,
        ["A011", "A18P", "A1A6", "ET02", "ET07"],
        "the gated recipes with a w3u result and a UNIT row (episode.gated_recipes())"
    );
    // TEST is gated and its result exists, but it has no UNIT row, so the same filter drops it.
    assert!(usable_gated(&map.recipes["TEST"]));
    assert!(needs(&map.recipes["TEST"], 0).0.is_empty());
    assert!(!is_gated_recipe(&map.recipes["TEST"], |raw| {
        map.units.contains_key(raw)
    }));

    // A011: ITEM AI02, h02T + h03K, 5000 gold + 5 lumber.
    let ai02 = BTreeSet::from(["AI02".to_owned()]);
    let none_held = BTreeSet::new();
    let a011_have = have(&[("h02T", 1), ("h03K", 1)]);
    let a011 = GateState {
        gold: 5000,
        lumber: 5,
        autonomous: true,
        item_flags: Some(&ai02),
        ..GateState::default()
    };
    assert!(
        gated_castable(&gated, "A011", &a011, &a011_have).is_some(),
        "A011 is castable with the AI02 held flag"
    );
    assert_eq!(available_gated(&gated, &a011, &a011_have), vec!["A011"]);
    let without_flag = GateState {
        item_flags: Some(&none_held),
        ..a011
    };
    assert!(
        gated_castable(&gated, "A011", &without_flag, &a011_have).is_none(),
        "A011 needs the 조합 아이템 flag (rxo :69224-:69236)"
    );
    let compat = GateState {
        autonomous: false,
        ..a011
    };
    assert!(
        gated_castable(&gated, "A011", &compat, &a011_have).is_none(),
        "the compat profile leaves ITEM gated"
    );
    let poor = GateState { gold: 4999, ..a011 };
    assert!(gated_castable(&gated, "A011", &poor, &a011_have).is_none());

    // A18P: SKPT 4 (yxo :78728, SNo :27490), h02X + h02H + h04H + h015.
    let a18p_have = have(&[("h02X", 1), ("h02H", 1), ("h04H", 1), ("h015", 1)]);
    let a18p = GateState {
        gold: 5000,
        lumber: 5,
        traits: 4,
        ..GateState::default()
    };
    assert!(gated_castable(&gated, "A18P", &a18p, &a18p_have).is_some());
    let few_points = GateState { traits: 3, ..a18p };
    assert!(
        gated_castable(&gated, "A18P", &few_points, &a18p_have).is_none(),
        "A18P needs 4 trait points"
    );
    assert_eq!(skpt_need(&map.recipes["A18P"]), 4);

    // A1A6: RMAX 40 (Txo :29168), h03K + h02Z + h03O.
    let a1a6_have = have(&[("h03K", 1), ("h02Z", 1), ("h03O", 1)]);
    let a1a6 = GateState {
        gold: 5000,
        lumber: 5,
        round: 40,
        ..GateState::default()
    };
    assert!(gated_castable(&gated, "A1A6", &a1a6, &a1a6_have).is_some());
    let late = GateState { round: 41, ..a1a6 };
    assert!(
        gated_castable(&gated, "A1A6", &late, &a1a6_have).is_none(),
        "A1A6 expires after round 40"
    );
    assert_eq!(rmax_round(&map.recipes["A1A6"]), Some(40));

    // ET02: ITEM AI01 and the Nv gate (Teo :28756); nv 0 rejects, nv 2 allows.
    let ai01 = BTreeSet::from(["AI01".to_owned()]);
    let et02_have = have(&[("H08T", 1), ("h03C", 1), ("h02D", 1), ("h00K", 1)]);
    let et02 = GateState {
        lumber: 5,
        autonomous: true,
        item_flags: Some(&ai01),
        nv: 0,
        ..GateState::default()
    };
    assert!(
        gated_castable(&gated, "ET02", &et02, &et02_have).is_none(),
        "ET02 needs Nv[p] != 0"
    );
    let after_trait = GateState { nv: 2, ..et02 };
    assert!(gated_castable(&gated, "ET02", &after_trait, &et02_have).is_some());
    let no_ai01 = GateState {
        item_flags: Some(&none_held),
        ..after_trait
    };
    assert!(gated_castable(&gated, "ET02", &no_ai01, &et02_have).is_none());

    // ET07: ITEM AI00 + KING (vxo :74416).
    let ai00 = BTreeSet::from(["AI00".to_owned()]);
    let et07_have = have(&[
        ("h035", 1),
        ("h02N", 1),
        ("h03O", 1),
        ("h05X", 1),
        ("h01N", 1),
        ("h003", 1),
    ]);
    let et07 = GateState {
        lumber: 5,
        autonomous: true,
        item_flags: Some(&ai00),
        ..GateState::default()
    };
    assert!(gated_castable(&gated, "ET07", &et07, &et07_have).is_some());
    let banned = GateState {
        king_blocked: true,
        ..et07
    };
    assert!(gated_castable(&gated, "ET07", &banned, &et07_have).is_none());

    // TEST: two ITEM rows (cnob, brac) and 10000 gold, but no UNIT row, so the oracle's gated list
    // never offers it. The recipe itself stays in `usable_gated` and in the recipe board.
    let both = BTreeSet::from(["cnob".to_owned(), "brac".to_owned()]);
    let only_cnob = BTreeSet::from(["cnob".to_owned()]);
    let test = GateState {
        gold: 10_000,
        autonomous: true,
        item_flags: Some(&both),
        ..GateState::default()
    };
    let mut with_test = gated.clone();
    with_test.push(("TEST".to_owned(), map.recipes["TEST"].clone()));
    assert!(gated_castable(&with_test, "TEST", &test, &BTreeMap::new()).is_some());
    let half = GateState {
        item_flags: Some(&only_cnob),
        ..test
    };
    assert!(gated_castable(&with_test, "TEST", &half, &BTreeMap::new()).is_none());
    assert!(!gated.iter().any(|(ability, _)| ability == "TEST"));
}

#[test]
fn pick_casts_need_an_a800_target() {
    let Some(map) = map() else {
        return skip("pick_casts_need_an_a800_target");
    };
    assert_eq!(PICK_TARGET_ABILITY, "A800");
    let pick_abilities: Vec<&String> = map
        .recipes
        .iter()
        .filter(|(_, recipe)| requires_pick(recipe))
        .map(|(ability, _)| ability)
        .collect();
    assert_eq!(pick_abilities.len(), 6, "six PICK recipes");
    for ability in &pick_abilities {
        let recipe = &map.recipes[*ability];
        assert!(
            !cast_checks_ok(recipe, false),
            "{ability} must be refused without an A800 target"
        );
        assert!(
            cast_checks_ok(recipe, true),
            "{ability} is legal against an A800 target"
        );
    }
    // The predicate is the target's own ability: an RDUN result carries A800, a plain ingredient
    // unit does not.
    assert!(carriers_of(map, PICK_TARGET_ABILITY).contains(&"h06T"));
    assert!(!carriers_of(map, PICK_TARGET_ABILITY).contains(&"h02T"));
    assert!(pick_target_ok(true));
    assert!(!pick_target_ok(false));
    assert!(
        cast_checks_ok(&map.recipes["A00D"], false),
        "a recipe without PICK ignores the target"
    );
}

#[test]
fn recipe_cast_times_pin_the_w3a_acas_field() {
    let Some(map) = map() else {
        return skip("recipe_cast_times_pin_the_w3a_acas_field");
    };
    let abilities = parse_w3a(&map.w3a).expect("war3map.w3a parses");
    let times = parse_recipe_cast_times(&map.w3a, &map.recipes).expect("w3a parses");
    assert_eq!(times.len(), 267, "every recipe ability has a cast time");
    let near = |value: f64, want: f64| (value - want).abs() < 1e-6;
    for ability in ["A00D", "A005", "A037", "A011"] {
        assert!(
            near(times[ability], 0.06),
            "{ability} acas@1 is 0.06 s, got {}",
            times[ability]
        );
        assert!(near(cast_time(&abilities, ability), times[ability]));
    }
    // The real table is wider than the four cited: 146 recipe abilities declare 0.06 s, 4 declare
    // 10.0 s, and the other 117 declare no acas row (0.0).
    assert_eq!(
        times.values().filter(|value| near(**value, 0.06)).count(),
        146
    );
    assert_eq!(
        times.values().filter(|value| near(**value, 10.0)).count(),
        4
    );
    assert_eq!(times.values().filter(|value| **value == 0.0).count(), 117);
    assert!(near(times["A18P"], 0.06), "A18P also carries 0.06 s");
    assert!(near(times["A1A6"], 0.06), "A1A6 also carries 0.06 s");
    assert_eq!(times["ET02"], 0.0, "ET02 has no w3a entry");
    assert_eq!(times["TEST"], 0.0, "TEST has no w3a entry");
}
