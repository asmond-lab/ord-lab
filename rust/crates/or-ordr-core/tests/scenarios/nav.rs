//! Requirement (2), 항법 half: the navigation rolls and the auxiliary roll sites' map numbers.
//!
//! Ported from:
//!
//! * `tests/test_step38_navi_random.py::AloPure` and `RandomNavid` - the exact `Mto` draw order and
//!   dispatch for `Ev = 0/1/2` (`ALo :5878-:5916`).
//! * `tests/test_navi_step43_sources.py::KcMana::test_gain_rule` - `20 + int(1.5*round)`, cap 100,
//!   potion 300 (`:22165`, `:25510`).
//! * `tests/test_navi_step43_sources.py::TimeoutDefault` - only round 24 with no navigation
//!   (`mco :62207-:62222`).
//! * `tests/test_navi_step43_sources.py::H0c8::test_a0ii_rider` - the A0II rider/finisher table
//!   (`:21444-:21467`).
//! * `tests/test_navi_step43_sources.py::H0c8::test_royal_proc` - the 8% royal proc (`:69683`) and
//!   `sPo`'s cooldown curve.
//! * `tests/test_navi_step43_sources.py::Bounty` - `p0o :63841-:63865`.
//! * `tests/test_navi_step43_sources.py::Alchemy` - `alchemy_ingredients` over the real recipes in
//!   script order, and the A0J2 gates (`:63198`, `:83278`).
//! * `tests/test_navi_step43_sources.py::UniqueDig` - `AG20..AG30` (`:83311-:83321`).
//!
//! Citations are `war3map-recovered.j:LINE`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use or_ordr_core::env::{build_mask, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_core::fusion::{needs, parse_recipes, usable, Recipe};
use or_ordr_core::nav::{
    a0ii_rider, alchemy_ingredients, alo_dispatch, alo_reroll_nlo, alo_roll, archaeologist_payout,
    bounty_roll, hv_after_grant, kc_mana_gain, royal_proc_damage, timeout_default, AloDraw,
    ArchaeologistPayout, BountyRoll, A0II_FINISHER_HITS, A0II_LV2_FINISHER, A0II_RIDER,
    ALCHEMY_TARGET_ABILITIES, ALCHEMY_TARGET_RAWS, ALO_FAMILY, ARCHAEOLOGIST_HELD_WISPS,
    ARCHAEOLOGIST_QUEST, ARCHAEOLOGIST_SELECT_WISPS, ARCHAEOLOGIST_UNIQUES, BOUNTY_DENOMINATOR,
    BOUNTY_PITY_STEP, HELD_WISP_RAW, KC_POTION_MANA, KC_ROUND_MANA_BASE, KC_ROUND_MANA_CAP,
    KC_ROUND_MANA_PER_ROUND, ROYAL_PROC_BASE_CD, ROYAL_PROC_FLAT, ROYAL_PROC_PCT,
    ROYAL_PROC_RADIUS, ROYAL_PROC_SLOPE, SELECT_WISP_RAW, TIMEOUT_DEFAULT_ACTION, TIMEOUT_ROUND,
    UNIQUE_DIG_USES,
};
use or_ordr_core::objects::{
    parse_w3a, read_unit_entries, read_unit_fields_python_compat, FieldValue, ObjectEntry,
    ObjectTable, ObjectValue, UnitEntry,
};
use or_ordr_core::unpack::{h, load_script, load_wts, SCRIPT_FILE};

struct Fixture {
    lines: Vec<String>,
    script: String,
    recipes: BTreeMap<String, Recipe>,
    /// `episode.recipes()` in script order, which `alchemy_ingredients` depends on.
    kept: Vec<Recipe>,
    w3a: ObjectTable,
    units: Vec<UnitEntry>,
    wts: BTreeMap<u32, String>,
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

fn script_order(script: &str) -> Vec<String> {
    const NEEDLE: &str = "call SaveBoolean(ok,$";
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = script[pos..].find(NEEDLE) {
        let start = pos + rel + NEEDLE.len();
        let Some(raw) = script.get(start..start + 8) else {
            break;
        };
        if let Ok(ability) = h(raw) {
            if seen.insert(ability.clone()) {
                out.push(ability);
            }
        }
        pos = start;
    }
    out
}

fn load() -> Option<Fixture> {
    let unpack = unpack_dir()?;
    let script = load_script(&unpack).ok()?;
    let w3u = std::fs::read(unpack.join("war3map.w3u")).ok()?;
    let units = read_unit_fields_python_compat(&w3u).ok()?;
    let recipes = parse_recipes(&script).ok()?;
    let mut kept = Vec::new();
    for ability in script_order(&script) {
        let Some(recipe) = recipes.get(&ability) else {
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
                .all(|(raw, _)| units.contains_key(raw))
        {
            continue;
        }
        kept.push(recipe.clone());
    }
    let lines = script.split('\n').map(str::to_owned).collect();
    let w3a = parse_w3a(&std::fs::read(unpack.join("war3map.w3a")).ok()?).ok()?;
    let entries = read_unit_entries(&w3u).ok()?;
    let wts = or_ordr_core::upgrades::parse_wts(&load_wts(&unpack).ok()?);
    Some(Fixture {
        lines,
        script,
        recipes,
        kept,
        w3a,
        units: entries,
        wts,
    })
}

fn map() -> Option<&'static Fixture> {
    static FIX: OnceLock<Option<Fixture>> = OnceLock::new();
    FIX.get_or_init(load).as_ref()
}

fn skip(test: &str) {
    eprintln!("SKIP {test}: map unpack not found (waves/ is local); set ORDR_UNPACK to run it");
}

fn line(map: &Fixture, number: usize) -> &str {
    map.lines[number - 1].trim()
}

fn draw(lo: i32, hi: i32, value: i32) -> AloDraw {
    AloDraw { lo, hi, value }
}

/// Feed a fixed draw sequence into `alo_roll`.
fn roll(values: &[i32], ev: i32) -> or_ordr_core::nav::AloRoll {
    let mut seq = values.iter().copied();
    alo_roll(
        |lo, hi| {
            let value = seq.next().expect("draw sequence exhausted");
            assert!(
                (lo..=hi).contains(&value),
                "draw {value} outside {lo}..={hi}"
            );
            value
        },
        ev,
    )
    .expect("known family")
}

#[test]
fn alo_draws_two_dice_and_dispatches_the_family() {
    // Ev=0: NLo=1 (UPo), WLo=3 -> navi:UPo:3.
    let zero = roll(&[1, 3], 0);
    assert_eq!(zero.draws, vec![draw(1, 4, 1), draw(1, 3, 3)]);
    assert_eq!(zero.action, "navi:UPo:3");

    // Ev>=2: NLo=2 gPo rerolls the category with Mto(1,3); 2 -> +1 = PPo.
    let rerolled = roll(&[2, 1, 2], 2);
    assert_eq!(
        rerolled.draws,
        vec![draw(1, 4, 2), draw(1, 3, 1), draw(1, 3, 2)]
    );
    assert_eq!(rerolled.action, "navi:PPo:1");

    // Ev==1 with NLo=2, WLo=1: only WLo rerolls, with Mto(2,3).
    let hedged = roll(&[2, 1, 3], 1);
    assert_eq!(
        hedged.draws,
        vec![draw(1, 4, 2), draw(1, 3, 1), draw(2, 3, 3)]
    );
    assert_eq!(hedged.action, "navi:gPo:3");
}

#[test]
fn alo_dispatch_and_reroll_tables() {
    // ALO_FAMILY = [(1,"UPo"),(2,"gPo"),(3,"PPo"),(4,"CPo")].
    assert_eq!(ALO_FAMILY, [(1, "UPo"), (2, "gPo"), (3, "PPo"), (4, "CPo")]);
    assert_eq!(alo_dispatch(1, 2).expect("family"), "navi:UPo:2");
    assert_eq!(alo_dispatch(2, 3).expect("family"), "navi:gPo:3");
    assert_eq!(alo_dispatch(3, 1).expect("family"), "navi:PPo:1");
    assert_eq!(alo_dispatch(4, 2).expect("family"), "navi:CPo:2");
    assert!(alo_dispatch(0, 1).is_err(), "ALo only draws 1..4");
    assert!(alo_dispatch(5, 1).is_err());
    assert_eq!(alo_reroll_nlo(1), 1);
    assert_eq!(alo_reroll_nlo(2), 3);
    assert_eq!(alo_reroll_nlo(3), 4);
}

#[test]
fn the_alo_citations_are_the_cited_lines() {
    let Some(map) = map() else {
        return skip("the_alo_citations_are_the_cited_lines");
    };
    assert!(line(map, 5_878).starts_with("function ALo takes nothing returns nothing"));
    assert_eq!(line(map, 5_881), "local integer NLo=Mto(1,4)");
    assert_eq!(line(map, 5_882), "local integer WLo=Mto(1,3)");
    assert_eq!(line(map, 5_890), "if NLo==2 then");
    assert_eq!(line(map, 5_891), "if Ev[xLo]>=2 then");
    assert_eq!(line(map, 5_892), "set NLo=Mto(1,3)");
    assert_eq!(line(map, 5_894), "set NLo=NLo+1");
    assert_eq!(line(map, 5_897), "set WLo=Mto(2,3)");
}

#[test]
fn kc_mana_gain_truncates_the_product_only() {
    // `KC_ROUND_MANA = (22165, 20.0, 1.5, 100.0)`: min(100, 20 + R2I(1.5*Dk)).
    assert_eq!(KC_ROUND_MANA_BASE, 20.0);
    assert_eq!(KC_ROUND_MANA_PER_ROUND, 1.5);
    assert_eq!(KC_ROUND_MANA_CAP, 100.0);
    assert_eq!(KC_POTION_MANA, 300.0);
    // 20 R2I(1.5*20) = 30, so 50.
    assert_eq!(kc_mana_gain("e0ix", Some(20)), Some(50.0));
    // 1.5*33 = 49.5 -> R2I truncates the product to 49, not the total 69.5.
    assert_eq!(kc_mana_gain("e0ix", Some(33)), Some(69.0));
    assert_eq!(kc_mana_gain("e0ix", Some(34)), Some(71.0));
    // 1.5*100 = 150 -> capped.
    assert_eq!(kc_mana_gain("e0ix", Some(100)), Some(100.0));
    assert_eq!(kc_mana_gain("potion", None), Some(300.0));
    assert_eq!(kc_mana_gain("e0ix", None), None);
    assert_eq!(kc_mana_gain("spend", Some(20)), None);
}

#[test]
fn kc_mana_citations_are_gains_only() {
    let Some(map) = map() else {
        return skip("kc_mana_citations_are_gains_only");
    };
    assert!(line(map, 22_165).contains(
        "SetUnitState(KC[Iro],UNIT_STATE_MANA,(GetUnitState(KC[Iro],UNIT_STATE_MANA)+sro)*1.)"
    ));
    assert!(line(map, 25_510).contains("+300."));
    let mana_lines: Vec<usize> = map
        .lines
        .iter()
        .enumerate()
        .filter(|(_, text)| text.contains("UNIT_STATE_MANA") && text.contains("KC["))
        .map(|(index, _)| index + 1)
        .collect();
    assert_eq!(mana_lines, vec![22_165, 22_166, 25_510, 25_511]);
}

#[test]
fn timeout_default_fires_once_at_round_24_without_a_navigation() {
    assert_eq!(TIMEOUT_ROUND, 24);
    assert_eq!(TIMEOUT_DEFAULT_ACTION, "navi:UPo:1");
    assert_eq!(timeout_default(Some(24), false, true), Some("navi:UPo:1"));
    assert_eq!(
        timeout_default(Some(24), true, true),
        None,
        "Wv already set"
    );
    assert_eq!(
        timeout_default(Some(23), false, true),
        None,
        "only round 24"
    );
    assert_eq!(timeout_default(Some(25), false, true), None);
    assert_eq!(timeout_default(None, false, true), None);
    assert_eq!(
        timeout_default(Some(24), false, false),
        None,
        "CO[p] false means inactive"
    );
}

#[test]
fn timeout_citations_are_the_cited_lines() {
    let Some(map) = map() else {
        return skip("timeout_citations_are_the_cited_lines");
    };
    assert!(line(map, 62_207).starts_with("function mco takes integer Lco returns nothing"));
    assert!(line(map, 62_208).contains("if DW[Lco]then"));
    assert!(line(map, 62_213).contains("set Av[Lco]=1"));
    assert!(line(map, 62_234).contains("elseif ffo==24 then"));
    assert!(line(map, 62_238).contains("if (not Wv[t0o])and CO[t0o]then"));
    assert!(line(map, 62_239).contains("call mco(t0o)"));
}

#[test]
fn a0ii_rider_counts_three_hits_then_finishes() {
    assert_eq!(A0II_RIDER, [(1, 550.0, 300_000.0), (2, 650.0, 500_000.0)]);
    assert_eq!(A0II_LV2_FINISHER, (650.0, 1_200_000.0));
    assert_eq!(A0II_FINISHER_HITS, 3);
    assert_eq!(a0ii_rider(0, 0), None, "level 0 has no A0II");
    assert_eq!(a0ii_rider(1, 0), Some((550.0, 300_000.0, 0)));
    assert_eq!(
        a0ii_rider(1, 3),
        Some((550.0, 300_000.0, 0)),
        "level 1 never counts"
    );
    assert_eq!(
        (0..4).map(|hits| a0ii_rider(2, hits)).collect::<Vec<_>>(),
        vec![
            Some((650.0, 500_000.0, 1)),
            Some((650.0, 500_000.0, 2)),
            Some((650.0, 500_000.0, 3)),
            Some((650.0, 1_200_000.0, 0)),
        ]
    );
    if let Some(map) = map() {
        assert!(line(map, 21_451).contains("$41304949)==1 then"));
        assert!(line(map, 21_453).contains("300000."));
        assert!(line(map, 21_458).contains("500000."));
        assert!(line(map, 21_463).contains("1200000."));
    }
}

#[test]
fn royal_proc_damage_is_the_cited_curve() {
    assert_eq!(ROYAL_PROC_PCT, 8, "Mto(1,$64)<=8 at :69683");
    assert_eq!(ROYAL_PROC_RADIUS, 400.0);
    assert_eq!(ROYAL_PROC_FLAT, 255_000.0);
    assert_eq!(ROYAL_PROC_SLOPE, 671_052.6);
    assert_eq!(ROYAL_PROC_BASE_CD, 0.38);
    // acd=1.0: min(flat + slope*(1.0-0.38), 1.0*flat/0.38). The same expression as the oracle.
    let expected = (255_000.0f64 + 671_052.6 * 0.62).min(255_000.0 / 0.38);
    assert_eq!(royal_proc_damage(Some(1.0)), Some(expected));
    // acd=0.2: the cap binds, `acd * flat / base_cd`.
    assert_eq!(royal_proc_damage(Some(0.2)), Some(0.2 * (255_000.0 / 0.38)));
    assert_eq!(royal_proc_damage(None), None);
    assert_eq!(royal_proc_damage(Some(0.0)), None);
    if let Some(map) = map() {
        assert!(line(map, 69_683).contains("Mto(1,$64)<=8"));
        assert!(line(map, 69_683).contains("$41304957"));
        assert!(line(map, 79_325).contains("set hD=function sPo"));
    }
}

#[test]
fn bounty_is_a_10000_roll_with_a_pity_counter() {
    assert_eq!(BOUNTY_DENOMINATOR, 10_000, "Mto(1,$2710) at :63858");
    assert_eq!(BOUNTY_PITY_STEP, 8, "Zp += 8 at :63863");
    assert_eq!(
        bounty_roll(1, 0),
        BountyRoll {
            success: true,
            next_pity: 0,
        }
    );
    assert_eq!(
        bounty_roll(2, 0),
        BountyRoll {
            success: false,
            next_pity: 8,
        }
    );
    assert_eq!(
        bounty_roll(2, 1),
        BountyRoll {
            success: true,
            next_pity: 0,
        },
        "1 + Zp = 2 passes"
    );
    assert_eq!(
        bounty_roll(10_000, 1249),
        BountyRoll {
            success: false,
            next_pity: 1257,
        }
    );
    if let Some(map) = map() {
        assert!(line(map, 63_857)
            .contains("if vv[N0o]==2 and GetUnitAbilityLevel(x0o,$41393133)==0 then"));
        assert!(line(map, 63_858).contains("Mto(1,$2710)<=1+Zp[N0o]"));
        assert!(line(map, 63_860).contains("$68303735"));
        assert!(line(map, 63_861).contains("$416d6f76"));
        assert!(line(map, 63_863).contains("set Zp[N0o]=Zp[N0o]+8"));
    }
}

#[test]
fn unique_dig_uses_are_the_eleven_cited_abilities() {
    assert_eq!(
        UNIQUE_DIG_USES,
        ["AG20", "AG21", "AG22", "AG23", "AG24", "AG25", "AG26", "AG27", "AG28", "AG29", "AG30"]
    );
    let Some(map) = map() else {
        return skip("unique_dig_uses_are_the_eleven_cited_abilities");
    };
    // Kdt(12,AG20..AG30) registrations at :83311-:83321.
    let mut decoded = Vec::new();
    for number in 83_311..=83_321 {
        let text = line(map, number);
        let token = text
            .split('$')
            .nth(1)
            .and_then(|rest| rest.split(',').next())
            .expect("registration carries a rawcode literal");
        decoded.push(h(token).expect("rawcode hex"));
    }
    assert_eq!(decoded, UNIQUE_DIG_USES);
}

#[test]
fn alchemy_walks_the_recipes_in_script_order() {
    let Some(map) = map() else {
        return skip("alchemy_walks_the_recipes_in_script_order");
    };
    assert_eq!(ALCHEMY_TARGET_ABILITIES, ["A0BA", "A0B9"]);
    assert_eq!(ALCHEMY_TARGET_RAWS, ["h01C", "h015"]);
    let refs: Vec<&Recipe> = map.kept.iter().collect();
    assert_eq!(
        alchemy_ingredients("h01C", &refs),
        vec![
            ("h00A".to_owned(), 1),
            ("h009".to_owned(), 1),
            ("h005".to_owned(), 1),
        ]
    );
    assert_eq!(
        alchemy_ingredients("h015", &refs),
        vec![("h005".to_owned(), 3)]
    );
    assert!(alchemy_ingredients("h0ZZ", &refs).is_empty());
    // The reverse walk only sees recipe outputs, and h01C is one of them.
    assert!(map
        .recipes
        .values()
        .any(|recipe| recipe.results.iter().any(|(raw, _)| raw == "h01C")));
    assert!(line(map, 83_278).contains("Kdt(12,$41304a32"));
    let gate = line(map, 63_198);
    for code in ["$41304241", "$41304239", "$68303143", "$68303135"] {
        assert!(gate.contains(code), "A0J2 gate contains {code}");
    }
}

// ---------------------------------------------------------------------------
// navi residuals: A07X is not a cast, U5o cannot bite, RNF's stomp has no lane
// state, and A0QF's flight is the carrier's own move type.
// ---------------------------------------------------------------------------

fn ability<'a>(map: &'a Fixture, raw: &str) -> &'a ObjectEntry {
    map.w3a
        .get(raw)
        .unwrap_or_else(|| panic!("{raw} must be in war3map.w3a"))
}

fn unit_entry<'a>(map: &'a Fixture, raw: &str) -> &'a UnitEntry {
    map.units
        .iter()
        .find(|entry| entry.new_id == raw || entry.original == raw)
        .unwrap_or_else(|| panic!("{raw} must be in war3map.w3u"))
}

fn real(entry: &ObjectEntry, key: &str) -> f32 {
    match entry.fields.get(key) {
        Some(ObjectValue::Real(value)) | Some(ObjectValue::Unreal(value)) => *value,
        other => panic!("{} {key} is not real: {other:?}", entry.original),
    }
}

fn int(entry: &ObjectEntry, key: &str) -> i32 {
    match entry.fields.get(key) {
        Some(ObjectValue::Int(value)) => *value,
        other => panic!("{} {key} is not int: {other:?}", entry.original),
    }
}

fn text<'a>(entry: &'a ObjectEntry, key: &str) -> &'a str {
    match entry.fields.get(key) {
        Some(ObjectValue::String(value)) => value.as_str(),
        other => panic!("{} {key} is not a string: {other:?}", entry.original),
    }
}

fn unit_text<'a>(entry: &'a UnitEntry, key: &str) -> &'a str {
    match entry.fields.get(key) {
        Some(FieldValue::Str(value)) => value.as_str(),
        other => panic!("{} {key} is not a string: {other:?}", entry.original),
    }
}

fn unit_int(entry: &UnitEntry, key: &str) -> u32 {
    match entry.fields.get(key) {
        Some(FieldValue::Int(value)) => *value,
        other => panic!("{} {key} is not an int: {other:?}", entry.original),
    }
}

fn uabi(entry: &UnitEntry) -> Vec<&str> {
    unit_text(entry, "uabi").split(',').collect()
}

/// 1-based numbers of every script line that contains `needle`.
fn occurrences(map: &Fixture, needle: &str) -> Vec<usize> {
    map.lines
        .iter()
        .enumerate()
        .filter(|(_, text)| text.contains(needle))
        .map(|(index, _)| index + 1)
        .collect()
}

fn autonomous_env() -> EpisodeEnv {
    let mut config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 500,
        ..EpisodeConfig::default()
    };
    config.profile = "autonomous".to_owned();
    config.control_mode = "policy".to_owned();
    let mut env = EpisodeEnv::new(config);
    env.reset(500, Difficulty::Easy);
    env
}

fn compat_env() -> EpisodeEnv {
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(500));
    env.reset(500, Difficulty::Easy);
    env
}

/// `A07X` is a 도움소 ability the CPo:1 branch raises to level 2 (`:5521`) and A07T's removal
/// takes away (`:5552`); it has no `Kdt(12,...)` registration, so casting it runs no handler and
/// the simulator correctly exposes no action for it. The four script sites are pinned so a future
/// registration cannot appear unnoticed.
#[test]
fn a07x_is_not_a_registered_cast() {
    let Some(map) = map() else {
        return skip("a07x_is_not_a_registered_cast");
    };
    assert_eq!(
        occurrences(map, "41303758"),
        vec![5_521, 5_552, 85_102, 85_103]
    );
    for number in [5_521, 5_552, 85_102, 85_103] {
        assert!(
            !line(map, number).contains("Kdt("),
            ":{number} is not a registration"
        );
    }
    assert!(line(map, 5_521).contains("SetUnitAbilityLevel(KC[OPo],$41303758,2)"));
    assert!(line(map, 5_552).contains("UnitRemoveAbility(KC[OPo],$41303758)"));
    assert!(!map.script.contains("Kdt(12,$41303758"));
}

/// `U5o` :29480-:29488 is A0BY's `Kdt(12,$41304259,Ext)` :83288 / `set Ext=function U5o` :80594
/// body: it damages `E5o` (the trigger unit) for its own max life, 10% at A0BY level 2 and 7%
/// otherwise. The trigger unit is the h08A helper, whose `war3map.w3u` row has no `uhpm` override
/// and whose `uabi` carries `Avul` (invulnerable), so the damage cannot land on the map; the
/// simulator's `KcState` carries mana only and nothing to bite.
#[test]
fn u5o_only_damages_the_invulnerable_helper() {
    let Some(map) = map() else {
        return skip("u5o_only_damages_the_invulnerable_helper");
    };
    assert!(line(map, 29_480).starts_with("function U5o takes nothing returns nothing"));
    assert_eq!(line(map, 29_481), "local unit E5o=GetTriggerUnit()");
    assert!(line(map, 29_482).contains("if GetUnitAbilityLevel(E5o,$41304259)==2 then"));
    assert!(line(map, 29_483).contains("call aVo(E5o,E5o,"));
    assert!(line(map, 29_483).contains("UNIT_STATE_MAX_LIFE)*.1"));
    assert!(line(map, 29_485).contains("call aVo(E5o,E5o,"));
    assert!(line(map, 29_485).contains("UNIT_STATE_MAX_LIFE)*.07"));
    assert!(map.script.contains("set Ext=function U5o"));
    assert!(map.script.contains("call Kdt(12,$41304259,Ext)"));

    let helper = unit_entry(map, "h08A");
    assert_eq!(helper.original, "hbla");
    assert!(
        !helper.fields.contains_key("uhpm"),
        "h08A has no life override; the base hbla pool stands"
    );
    let held = uabi(helper);
    assert!(
        held.contains(&"Avul"),
        "the helper is invulnerable: {held:?}"
    );
    assert!(
        held.contains(&"A0BY"),
        "the helper carries its own self-damage ability: {held:?}"
    );
}

/// `RNF` :26299-:26309 is A07U's `Kdt(12,$41303755,Uxt)` :83289 / `set Uxt=function RNF`
/// :80595 body. It summons `h0F5`, adds `A0JW` and orders `stomp`; the summon carries `Aloc`, so
/// :26305-:26307 give it a one-second timed life. `war3map.w3a` A0JW (base `AOws`) overrides the
/// War Stomp damage field `Wrs1@1` with `0.0`, so the stomp deals no damage, but it keeps
/// `aare@1 = 600.0`, `ahdu@1 = 1.5`, `acdn@1 = 0`, `amcs@1 = 0` and the base non-hero 3 s `Dur1`.
/// A zero-damage 3 s stun is not a no-op: `Attacker::stun` now carries it, so the cast is offered.
#[test]
fn rnf_stomp_is_zero_damage_but_stuns_the_army() {
    let Some(map) = map() else {
        return skip("rnf_stomp_is_zero_damage_but_stuns_the_army");
    };
    assert!(line(map, 26_299).starts_with("function RNF takes nothing returns nothing"));
    assert_eq!(
        line(map, 26_302),
        "local unit rNF=CreateUnit(go,$68304635,mNF,GNF,bj_UNIT_FACING)"
    );
    assert_eq!(line(map, 26_303), "call UnitAddAbility(rNF,$41304a57)");
    assert_eq!(line(map, 26_304), "call IssueImmediateOrder(rNF,\"stomp\")");
    assert!(line(map, 26_305).contains("GetUnitAbilityLevel(rNF,$416c6f63)>0"));
    assert!(line(map, 26_306).contains("UnitApplyTimedLife(rNF,$42487765,1.)"));
    assert!(map.script.contains("set Uxt=function RNF"));
    assert!(map.script.contains("call Kdt(12,$41303755,Uxt)"));

    let summon = unit_entry(map, "h0F5");
    assert_eq!(summon.original, "hfoo");
    assert_eq!(unit_int(summon, "uhpm"), 20, "the summon's whole life pool");
    assert_eq!(
        unit_int(summon, "umpm"),
        1000,
        "enough for the 0-cost stomp"
    );
    assert!(uabi(summon).contains(&"Aloc"), "one-second locust life");
    assert_eq!(unit_text(summon, "umvt"), "fly");

    let stomp = ability(map, "A0JW");
    assert_eq!(stomp.original, "AOws");
    assert_eq!(real(stomp, "Wrs1@1"), 0.0, "War Stomp damage override");
    assert_eq!(real(stomp, "aare@1"), 600.0);
    assert_eq!(
        real(stomp, "ahdu@1"),
        1.5,
        "hero duration; non-hero Dur1 stays base 3"
    );
    assert_eq!(real(stomp, "acdn@1"), 0.0);
    assert_eq!(int(stomp, "amcs@1"), 0);
    assert_eq!(int(stomp, "alev"), 1);
    assert_eq!(text(stomp, "atar@1"), "air,enemies,ground");

    // The helper holds A07U (`KcState::default`) and the stun now has actor state, so the mask
    // offers the aim points at 200 mana.
    let mut env = autonomous_env();
    env.state.kc.mana = 10_000.0;
    assert!(env.state.kc.levels.contains_key("A07U"));
    assert!(!env.state.kc.removed.contains("A07U"));
    let mask = build_mask(&mut env.state);
    assert!(
        mask.entries
            .iter()
            .filter(|(key, _)| key.starts_with("kc_cast:A07U"))
            .all(|(_, status)| status.as_str() == "allowed"),
        "A07U is offered once the stun has actor state"
    );
    assert!(
        mask.entries
            .iter()
            .any(|(key, _)| key.starts_with("kc_cast:A07U")),
        "A07U is in the autonomous mask"
    );
}

/// `A0QF` is an `Aimp` tooltip row (no data fields) whose ubertip, `war3map.wts` STRING 11001,
/// fixes the attack interval at one per second and adds 공중이동 가능. The carrier `h0C8` already
/// has `umvt = fly` in `war3map.w3u`, so the movement clause is the unit's own move type; the
/// interval half is modelled by `episode::attack_interval`. Nothing in the lane or order model
/// reads walkability, so the clause adds no state to charge.
#[test]
fn a0qf_air_movement_is_the_carrier_move_type() {
    let Some(map) = map() else {
        return skip("a0qf_air_movement_is_the_carrier_move_type");
    };
    let carriers: Vec<&str> = map
        .units
        .iter()
        .filter(|entry| entry.fields.contains_key("uabi"))
        .filter(|entry| uabi(entry).contains(&"A0QF"))
        .map(|entry| entry.new_id.as_str())
        .collect();
    assert_eq!(carriers, ["h0C8"], "the only A0QF carrier");

    let carrier = unit_entry(map, "h0C8");
    assert_eq!(unit_text(carrier, "umvt"), "fly");
    assert!(uabi(carrier).contains(&"A0QF"));

    let flight = ability(map, "A0QF");
    assert_eq!(flight.original, "Aimp");
    let tip = map
        .wts
        .get(&11_001)
        .expect("STRING 11001 is A0QF's ubertip");
    assert!(tip.contains("공중이동 가능"), "the movement clause");
    assert!(
        tip.contains("공격속도 초당 1 고정"),
        "the interval clause the sim already applies"
    );
}

/// A07U's `RNF` body is the spawned-object model's only 도움소 call: the handler creates one
/// `h0F5` (`:26302`) and the port records it under the autonomous profile, so the summon is no
/// longer a hole. Compat carries no body.
#[test]
fn a07u_leaves_one_h0f5_body_under_autonomous_only() {
    let Some(map) = map() else {
        return skip("a07u_leaves_one_h0f5_body_under_autonomous_only");
    };
    assert_eq!(
        line(map, 26_302),
        "local unit rNF=CreateUnit(go,$68304635,mNF,GNF,bj_UNIT_FACING)"
    );

    let mut env = autonomous_env();
    env.state.kc.mana = 10_000.0;
    assert!(env.state.spawns.is_empty(), "no body before the cast");
    let key = env
        .legal_tokens()
        .into_iter()
        .find(|token| token.starts_with("kc_cast:A07U:"))
        .expect("the aim points are offered");
    let point: (f64, f64) = {
        let mut parts = key.rsplit(':');
        let y: f64 = parts.next().expect("y").parse().expect("y value");
        let x: f64 = parts.next().expect("x").parse().expect("x value");
        (x, y)
    };
    let outcome = env.sim_step(&key).expect("token");
    assert!(outcome.2, "the cast must be accepted: {outcome:?}");
    assert_eq!(
        env.state.spawns.len(),
        1,
        "one h0F5 body per A07U cast (`:26302`)"
    );
    let body = env.state.spawns.find("h0F5").expect("the summon exists");
    assert_eq!(body.owner, 4, "CreateUnit(go,...), go = Player(4)");
    assert_eq!(body.position, point, "the spell target");
    assert_eq!(body.remaining_life, Some(1.0), "`:26306` timed life");

    let mut compat = compat_env();
    compat.state.kc.mana = 10_000.0;
    assert!(
        !compat
            .legal_tokens()
            .iter()
            .any(|token| token.starts_with("kc_cast:A07U")),
        "compat offers no 도움소 cast at all (golden layers)"
    );
    assert_eq!(compat.state.spawn_h0f5((0.0, 0.0)), None);
    assert!(
        compat.state.spawns.is_empty(),
        "compat never creates a body (golden layers)"
    );
}

/// `hv` counts unique-pool acquisitions only, and it is per player: `:633` `integer array hv`
/// is indexed by `GetPlayerId` at every writer. The four writers are the unique arms of the four
/// item grants; the ordinary dig's normal arm writes `jv` on the line above its unique arm.
#[test]
fn hv_counts_unique_pool_grants_only() {
    let Some(map) = map() else {
        return skip("hv_counts_unique_pool_grants_only");
    };
    assert_eq!(line(map, 633), "integer array hv");
    // `myo` :15230 (story/quest item found in the unique pool).
    assert_eq!(line(map, 15_254), "set hv[iyo]=hv[iyo]+1");
    // `uyo` :23214 (꾸러미상자, unique pool only).
    assert_eq!(line(map, 23_239), "set hv[Ryo]=hv[Ryo]+1");
    // `Uyo` :30898 (the unique-dig use).
    assert_eq!(line(map, 30_921), "set hv[Cyo]=hv[Cyo]+1");
    // `jyo` :56151 (ordinary dig): normal draw -> jv, unique draw -> hv.
    assert_eq!(line(map, 56_176), "set jv[pyo]=jv[pyo]+1");
    assert_eq!(line(map, 56_185), "set hv[pyo]=hv[pyo]+1");

    let mut hv = 0;
    hv = hv_after_grant(hv, false);
    assert_eq!(hv, 0, "a normal-pool item is jv, not hv");
    hv = hv_after_grant(hv, true);
    assert_eq!(hv, 1);
    hv = hv_after_grant(hv, true);
    assert_eq!(hv, 2);
    assert_eq!(hv_after_grant(hv, false), 2);
}

/// Q000 고고학자 completes at `hv` = 2 and pays the two raws `NkF` spawns; the quest closes
/// itself, so the payout can fire once per player.
#[test]
fn the_archaeologist_pays_two_select_wisps_and_one_held_wisp_once() {
    let Some(map) = map() else {
        return skip("the_archaeologist_pays_two_select_wisps_and_one_held_wisp_once");
    };
    assert_eq!(ARCHAEOLOGIST_QUEST, "Q000");
    assert_eq!(ARCHAEOLOGIST_UNIQUES, 2);
    assert_eq!(ARCHAEOLOGIST_SELECT_WISPS, 2);
    assert_eq!(ARCHAEOLOGIST_HELD_WISPS, 1);
    assert_eq!(SELECT_WISP_RAW, "e018");
    assert_eq!(HELD_WISP_RAW, "e0IX");

    // Completion guard and count gate.
    assert_eq!(
        line(map, 64_634),
        "if (not aE[WkF])or(not opo($51303030,WkF,lE[WkF])) then"
    );
    assert_eq!(line(map, 64_637), "if hv[WkF]>=2 then");
    assert_eq!(line(map, 64_638), "set aE[WkF]=false");
    assert_eq!(line(map, 64_639), "set dA[WkF*3+AkF]=true");
    // Payout body.
    assert_eq!(
        line(map, 64_627),
        "function NkF takes integer xkF returns nothing"
    );
    assert_eq!(line(map, 64_628), "call XEt(Player(xkF),2)");
    assert_eq!(line(map, 64_629), "call yEt(Player(xkF),1)");
    assert_eq!(
        line(map, 4_748),
        "call DUt(mEt,$65303138,GEt,rEt,REt,bj_UNIT_FACING)"
    );
    assert_eq!(
        line(map, 4_758),
        "call DUt(eEt,$65304958,TEt,KEt,bEt,bj_UNIT_FACING)"
    );
    assert_eq!(line(map, 4_741), "call CreateUnit(MUt,eUt,KUt,bUt,yUt)");

    let payout = ArchaeologistPayout {
        select_wisps: 2,
        held_wisps: 1,
    };
    assert_eq!(archaeologist_payout(1, true, false), None);
    assert_eq!(archaeologist_payout(2, true, false), Some(payout));
    assert_eq!(
        archaeologist_payout(2, true, true),
        None,
        "aE/dA are written on completion (:64638/:64639)"
    );
    assert_eq!(archaeologist_payout(2, false, false), None);
}
