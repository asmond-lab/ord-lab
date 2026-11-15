//! Requirement (2), trait half: the 24 abilities the `state_only` rows grant.
//!
//! The `trait` residual says none of the 24 is a `TRAIT_SPECS` row and that a `war3map.w3a`
//! decode cannot reach combat because none carries a chance key. These tests dump every one of
//! them from the real `war3map.w3a` and pin the decisive values, so the negative result is
//! checked against the file instead of asserted from memory.
//!
//! Field values are the map's overrides; a missing key means the base ability's value stands.
//! The abilities were selected by `TraitBook::effect_status` (the 34 `state_only` rows), and
//! their granting handlers are `A04L .. A203` in `traits::TraitBook`.
//!
//! Citations are `war3map-recovered.j:LINE` and `war3map.w3a` rawcode + field.

use std::path::PathBuf;

use or_ordr_core::objects::{parse_w3a, ObjectEntry, ObjectTable, ObjectValue};

fn unpack_dir() -> Option<PathBuf> {
    if let Some(configured) = std::env::var_os("ORDR_UNPACK") {
        let path = PathBuf::from(configured);
        return path.join("war3map.w3a").is_file().then_some(path);
    }
    let mut here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let candidate = here.join("waves").join("ordr-2331-rules").join("unpack");
        if candidate.join("war3map.w3a").is_file() {
            return Some(candidate);
        }
        if !here.pop() {
            return None;
        }
    }
}

fn w3a() -> Option<(PathBuf, ObjectTable)> {
    let unpack = unpack_dir()?;
    let table = parse_w3a(&std::fs::read(unpack.join("war3map.w3a")).ok()?).ok()?;
    Some((unpack, table))
}

fn skip(test: &str) {
    eprintln!("SKIP {test}: map unpack not found (waves/ is local); set ORDR_UNPACK to run it");
}

/// Display/cast metadata: keys that describe the icon, tooltip, targeting or cost rather than a
/// combat magnitude. Everything else is a data field and is pinned below.
const META: &[&str] = &[
    "aart", "abpx", "abpy", "achd", "acdn", "acas", "aeat", "acat", "aher", "ahky", "alev", "alig",
    "amac", "amat", "amcs", "amsp", "anam", "aani", "aord", "aite", "arac", "aran", "areq", "atar",
    "atat", "atp1", "aub1", "abuf",
];

fn stem(key: &str) -> &str {
    key.split('@').next().unwrap_or(key)
}

fn show(value: &ObjectValue) -> String {
    match value {
        ObjectValue::Int(number) => number.to_string(),
        ObjectValue::Real(number) | ObjectValue::Unreal(number) => format!("{number}"),
        ObjectValue::String(text) => text.clone(),
        other => format!("{other:?}"),
    }
}

/// The decisive (non-metadata) fields of one entry, formatted `key=value`, in table order.
fn data_fields(entry: &ObjectEntry) -> Vec<String> {
    entry
        .fields
        .iter()
        .filter(|(key, _)| !META.contains(&stem(key)))
        .map(|(key, value)| format!("{key}={}", show(value)))
        .collect()
}

/// One row of the dump: ability, base, decisive fields.
struct Row {
    raw: &'static str,
    base: &'static str,
    data: &'static [&'static str],
}

/// The 24 abilities the 34 `state_only` rows grant, with every non-metadata field the map
/// overrides. A `Aimp` row with no data fields is a pure icon/tooltip placeholder: its whole
/// effect (if any) lives in the script, never in `war3map.w3a`.
const ROWS: &[Row] = &[
    Row {
        raw: "A03L",
        base: "Aimp",
        data: &[],
    },
    Row {
        raw: "A0B6",
        base: "ANcl",
        data: &["Ncl1@1=1.05", "Ncl3@1=1", "Ncl4@1=0"],
    },
    Row {
        raw: "A0BS",
        base: "AHtb",
        data: &["Htb1@1=0", "adur@1=1", "ahdu@1=1"],
    },
    Row {
        raw: "A0D6",
        base: "Aimp",
        data: &[],
    },
    Row {
        raw: "A0M6",
        base: "Aimp",
        data: &[],
    },
    Row {
        raw: "A0OG",
        base: "AEme",
        data: &[
            "Eme1@1=h07M",
            "Eme4@1=0.01",
            "Eme5@1=0",
            "Emeu@1=h0BW",
            "adur@1=0",
            "ahdu@1=15",
        ],
    },
    Row {
        raw: "A0PQ",
        base: "AOae",
        data: &["Oae1@1=0", "Oae2@1=0.07", "aare@1=800"],
    },
    Row {
        raw: "A0RU",
        base: "Aimp",
        data: &[],
    },
    Row {
        raw: "A0S7",
        base: "ANab",
        data: &[
            "Nab3@1=25",
            "Nab4@1=80000",
            "Nab5@1=80000",
            "Nab6@1=0.27",
            "aare@1=450",
            "adur@1=2.7",
            "ahdu@1=2.7",
        ],
    },
    Row {
        raw: "A0S8",
        base: "Aliq",
        data: &["liq1@1=300000", "liq2@1=0.45", "liq3@1=0"],
    },
    Row {
        raw: "A0T4",
        base: "Aimp",
        data: &[],
    },
    Row {
        raw: "A0YS",
        base: "Afod",
        data: &["Nfd1@1=0", "Nfd2@1=0", "Nfd3@1=0"],
    },
    Row {
        raw: "A11H",
        base: "Awfb",
        data: &["Htb1@1=1", "adur@1=5", "ahdu@1=5"],
    },
    Row {
        raw: "A11N",
        base: "Aimp",
        data: &[],
    },
    Row {
        raw: "A11T",
        base: "Aimp",
        data: &[],
    },
    Row {
        raw: "A123",
        base: "Aimp",
        data: &[],
    },
    Row {
        raw: "A12L",
        base: "Aspb",
        data: &["spb1@1=A12N,A12O,A12R,A12Q", "spb3@1=4", "spb4@1=4"],
    },
    Row {
        raw: "A131",
        base: "ACsi",
        data: &["aare@1=325", "adur@1=0", "ahdu@1=0"],
    },
    Row {
        raw: "A188",
        base: "AEme",
        data: &[
            "Eme1@1=H08Y",
            "Eme5@1=0",
            "Emeu@1=H0BV",
            "adur@1=0",
            "ahdu@1=6",
        ],
    },
    Row {
        raw: "A1AW",
        base: "Aimp",
        data: &[],
    },
    Row {
        raw: "A1CE",
        base: "AEme",
        data: &[
            "Eme1@1=H08W",
            "Eme4@1=0.01",
            "Eme5@1=0",
            "Emeu@1=H0CL",
            "adur@1=0",
            "ahdu@1=15",
        ],
    },
    Row {
        raw: "A201",
        base: "AHtb",
        data: &["Htb1@1=0", "adur@1=3"],
    },
    Row {
        raw: "A202",
        base: "AHtb",
        data: &["Htb1@1=0", "adur@1=3"],
    },
    Row {
        raw: "A207",
        base: "Aspb",
        data: &["spb1@1=A204,A205,A206", "spb2@1=0", "spb5@1=fanofknives"],
    },
];

/// The complete `war3map.w3a` dump of the 24 grants, row by row, exactly as decoded.
#[test]
fn the_twenty_four_state_only_grants_dump_their_w3a_fields() {
    let Some((_, table)) = w3a() else {
        return skip("the_twenty_four_state_only_grants_dump_their_w3a_fields");
    };
    let mut seen = Vec::new();
    for row in ROWS {
        let entry = table
            .get(row.raw)
            .unwrap_or_else(|| panic!("{} missing from war3map.w3a", row.raw));
        assert_eq!(entry.original, row.base, "{} base", row.raw);
        assert!(entry.modified, "{} is a custom entry", row.raw);
        assert_eq!(data_fields(entry), row.data, "{} fields", row.raw);
        seen.push(row.raw);
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 24, "24 distinct granted abilities");
}

/// No grant in the 24 has a chance + damage pair to hand `ProcStyle` combat.
///
/// The only damage-shaped field set is `A0S7` (`ANab`): `Nab4@1`/`Nab5@1` = 80000, `Nab6@1` =
/// 0.27 and `Nab3@1` = 25 at a 450 radius. The same-base sibling `A0S8` (`Aliq`) tooltip,
/// `war3map.wts` STRING 4668, fixes those four numbers as "20만 고정데미지 + 아머브레이크 x 10000,
/// 2.7초 동안 0.27초당 8만 마법데미지, 방어력 25 감소", so `Nab6` is the damage tick interval, not
/// a chance. The activation chance is script-side (see the A0S8 test below).
#[test]
fn the_only_damage_shaped_grant_has_no_chance_field() {
    let Some((_, table)) = w3a() else {
        return skip("the_only_damage_shaped_grant_has_no_chance_field");
    };
    let entry = table.get("A0S7").expect("A0S7");
    assert_eq!(entry.original, "ANab");
    let number = |key: &str| match entry.fields.get(key) {
        Some(ObjectValue::Int(value)) => f64::from(*value),
        Some(ObjectValue::Real(value)) | Some(ObjectValue::Unreal(value)) => f64::from(*value),
        other => panic!("{key} is {other:?}"),
    };
    assert_eq!(number("Nab4@1"), 80_000.0, "initial magic damage");
    assert_eq!(number("Nab5@1"), 80_000.0, "damage over the duration");
    assert_eq!(
        number("Nab6@1"),
        f64::from(0.27_f32),
        "tick interval, not a chance"
    );
    assert_eq!(number("Nab3@1"), 25.0, "armour reduction");
    assert_eq!(number("aare@1"), 450.0);
    assert_eq!(number("adur@1"), f64::from(2.7_f32));
    // No field id in the whole family carries a probability: NaN comparison is not the point,
    // the point is that the only decimal below 1.0 is the tick interval the tooltip names.
    for (key, value) in &entry.fields {
        if let ObjectValue::Real(v) | ObjectValue::Unreal(v) = value {
            if *v > 0.0 && *v <= 1.0 {
                assert_eq!(key, "Nab6@1", "only Nab6 is a sub-second interval");
            }
        }
    }
}

/// The closest script-side proc is h0AI's attack handler, and it is the unit's own rule, not a
/// trait grant: `pSo` rolls `Mto(1,$190)<=57` (= 57/400 = 14.25%, `:64272`) for every h0AI
/// attack, and the 200000/450 damage at `:64339` sits in the branch taken when A0S8 is ABSENT
/// (`:64276` `set dCo=false` -> `:64309` else). A0S8 only selects the summon variant (`:64282`
/// `if dCo then`) and adds `(A04M level - 1)*10000` per target (`:27634`), which is 0 at level 1.
/// So the 14.25% proc cannot be attributed to the trait, and no row belongs in `TRAIT_SPECS`.
#[test]
fn the_a0s8_attack_proc_is_the_h0ai_unit_rule_not_the_trait() {
    let Some((unpack, _)) = w3a() else {
        return skip("the_a0s8_attack_proc_is_the_h0ai_unit_rule_not_the_trait");
    };
    let script = or_ordr_core::unpack::load_script(&unpack).expect("script");
    let lines: Vec<&str> = script.lines().map(str::trim).collect();
    let line = |number: usize| lines[number - 1];
    assert_eq!(line(64_254), "function pSo takes nothing returns nothing");
    assert_eq!(line(64_272), "if Mto(1,$190)<=57 then");
    assert_eq!(
        line(64_273),
        "if GetUnitAbilityLevel(VCo,$41305338)==1 then"
    );
    assert_eq!(line(64_276), "set dCo=false");
    assert_eq!(
        line(64_305),
        "call GroupEnumUnitsInRangeOfLoc(cO[QSo],fCo,450.,sSo)"
    );
    assert_eq!(
        line(64_339),
        "call IHo(VCo,.0,450.,fCo,200000.,1.,1.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)"
    );
    assert_eq!(line(27_633), "function SYF takes nothing returns nothing");
    assert_eq!(
        line(27_634),
        "call aVo(GetAttacker(),GetEnumUnit(),$30d40+(GetUnitAbilityLevel(GetEnumUnit(),$4130344d)-1)*$2710,1.,1.,ATTACK_TYPE_CHAOS,DAMAGE_TYPE_UNIVERSAL)"
    );
    // Registration: pSo is h0AI's attack handler, and A0S8 is granted by the A0SA trait body.
    assert!(script.contains("set Q4=function pSo"));
    assert!(script.contains("call OcF($68304149,Q4)"));
    assert_eq!(line(35_311), "function aCo takes nothing returns nothing");
    assert_eq!(
        line(35_324),
        "call UnitAddAbility(GetTriggerUnit(),$41305338)"
    );
    assert!(script.contains("call Kdt(12,$41305341,s4)"));

    // The oracle-pinned proc table is keyed by carrier: h0AI must not appear.
    let rank1 = or_ordr_core::traits::trait_procs(1);
    let rank2 = or_ordr_core::traits::trait_procs(2);
    assert!(!rank1.contains_key("h0AI"));
    assert!(!rank2.contains_key("h0AI"));
}

/// Every one of the 24 grants carries a verdict, and the set is the one the map yields.
///
/// The classes are the three answers the residual asks for: (a) a map rule this crate applies,
/// (b) an engine-side effect whose numbers are map data but whose timeline or transform is the
/// engine's, (c) no trait-side effect at all (a marker another handler reads, a cosmetic, a zero
/// field, or a delegating recast).
#[test]
fn every_grant_carries_an_a_b_c_verdict() {
    use or_ordr_core::traits::{grant_verdict, GrantClass, GRANT_VERDICTS};

    let mut abilities: Vec<&str> = GRANT_VERDICTS.iter().map(|row| row.ability).collect();
    let count = abilities.len();
    abilities.sort_unstable();
    abilities.dedup();
    assert_eq!(abilities.len(), count, "one verdict per ability");
    assert_eq!(count, 24, "the 24 granted abilities");

    let count_of = |class: GrantClass| {
        GRANT_VERDICTS
            .iter()
            .filter(|row| row.class == class)
            .count()
    };
    assert_eq!(count_of(GrantClass::MapRule), 4, "(a) rows");
    assert_eq!(count_of(GrantClass::Engine), 4, "(b) rows");
    assert_eq!(count_of(GrantClass::CosmeticOrUnitRule), 16, "(c) rows");

    // The (a) rows are exactly the four bodies plus the rider.
    let modelled: Vec<&str> = GRANT_VERDICTS
        .iter()
        .filter(|row| row.class == GrantClass::MapRule)
        .map(|row| row.ability)
        .collect();
    assert_eq!(modelled, ["A0D6", "A0PQ", "A0S7", "A0S8"]);
    // The three morphs and the hero-attribute write are the engine rows.
    let engine: Vec<&str> = GRANT_VERDICTS
        .iter()
        .filter(|row| row.class == GrantClass::Engine)
        .map(|row| row.ability)
        .collect();
    assert_eq!(engine, ["A0OG", "A0RU", "A188", "A1CE"]);

    for row in GRANT_VERDICTS {
        assert_eq!(grant_verdict(row.ability).map(|v| v.line), Some(row.line));
        assert!(!row.note.is_empty(), "{} has a note", row.ability);
    }
    assert!(grant_verdict("A0ZZ").is_none());
}

/// Each verdict's citation names bytes that are actually on that line of the recovered script.
#[test]
fn grant_verdicts_cite_lines_that_say_what_they_claim() {
    let Some((unpack, _)) = w3a() else {
        return skip("grant_verdicts_cite_lines_that_say_what_they_claim");
    };
    let script = or_ordr_core::unpack::load_script(&unpack).expect("script");
    let lines: Vec<&str> = script.lines().collect();
    for row in or_ordr_core::traits::GRANT_VERDICTS {
        let line = lines
            .get(row.line as usize - 1)
            .unwrap_or_else(|| panic!("{} cites :{} past the file", row.ability, row.line));
        assert!(
            line.contains(row.snippet),
            "{} :{} does not contain {:?}; the line is {line:?}",
            row.ability,
            row.line,
            row.snippet
        );
    }
}

/// The 24 verdict bases agree with the `war3map.w3a` dump the first test pins.
#[test]
fn grant_verdict_bases_match_the_w3a_rows() {
    let Some((_, table)) = w3a() else {
        return skip("grant_verdict_bases_match_the_w3a_rows");
    };
    for row in or_ordr_core::traits::GRANT_VERDICTS {
        let base = ROWS
            .iter()
            .find(|dump| dump.raw == row.ability)
            .unwrap_or_else(|| panic!("{} missing from the dump table", row.ability));
        assert_eq!(base.base, row.base, "{} base", row.ability);
        assert_eq!(
            table.get(row.ability).map(|e| e.original.as_str()),
            Some(row.base),
            "{} w3a base",
            row.ability
        );
    }
}

/// `aCo` :35311-:35328's grants, exactly as the body writes them.
#[test]
fn aco_grants_match_the_body() {
    use or_ordr_core::traits::aco_grants;

    let grants = aco_grants();
    assert_eq!(grants.caster_removes, ["A0S3"], "UnitRemoveAbility :35318");
    assert!(grants.sets_apo_flag, "set dN[lCo]=true :35319");
    assert_eq!(
        grants.doll_removes,
        ["A05X"],
        "UnitRemoveAbility(BN..) :35321"
    );
    assert_eq!(grants.doll_adds, ["A0S7"], "UnitAddAbility(BN..) :35322");
    assert_eq!(
        grants.caster_adds,
        ["A0S8"],
        "UnitAddAbility(trigger) :35324"
    );
    assert_eq!(
        grants.animation, "alternate",
        "AddUnitAnimationProperties :35325"
    );
    assert!(grants.removes_cast, "UnitRemoveAbility(trigger,id) :35326");

    let Some((unpack, _)) = w3a() else {
        return skip("aco_grants_match_the_body");
    };
    let script = or_ordr_core::unpack::load_script(&unpack).expect("script");
    let lines: Vec<&str> = script.lines().collect();
    assert_eq!(lines[35_310], "function aCo takes nothing returns nothing");
    for (line, snippet) in [
        (
            35_318usize,
            "call UnitRemoveAbility(GetTriggerUnit(),$41305333)",
        ),
        (35_319, "set dN[lCo]=true"),
        (35_321, "call UnitRemoveAbility(BN[lCo],$41303558)"),
        (35_322, "call UnitAddAbility(BN[lCo],$41305337)"),
        (35_324, "call UnitAddAbility(GetTriggerUnit(),$41305338)"),
        (
            35_325,
            "call AddUnitAnimationProperties(GetTriggerUnit(),\"alternate\",true)",
        ),
        (
            35_326,
            "call UnitRemoveAbility(GetTriggerUnit(),GetSpellAbilityId())",
        ),
    ] {
        assert!(
            lines[line - 1].contains(snippet),
            "aCo :{line} is {:?}",
            lines[line - 1]
        );
    }

    // `BN[player]` is the paper doll `D6o` creates (:4623) and the unit that casts acidbomb.
    assert!(script.contains("set Bk[w6o]=CreateUnit(Player(w6o),$68303456,"));
    assert!(script.contains("call IssueTargetOrder(BN[oSo],\"acidbomb\",HCo)"));
}

/// `A0S8`'s rider is per target and level-scaled by the defenceless `A04M` level (:27634).
#[test]
fn a0s8_rider_matches_the_map_arithmetic() {
    use or_ordr_core::traits::{
        a0s8_rider, A0S8_RIDER_BASE, A0S8_RIDER_PER_LEVEL, A0S8_RIDER_RADIUS,
    };

    assert_eq!(A0S8_RIDER_BASE, 200_000.0, "$30d40");
    assert_eq!(A0S8_RIDER_PER_LEVEL, 10_000.0, "$2710");
    assert_eq!(A0S8_RIDER_RADIUS, 450.0);
    // `GetUnitAbilityLevel` is 0 for an absent ability, so the map can produce the -1 term.
    assert_eq!(a0s8_rider(0), 190_000.0, "absent reads 0, minus 1");
    assert_eq!(a0s8_rider(1), 200_000.0);
    assert_eq!(a0s8_rider(2), 210_000.0);
    assert_eq!(a0s8_rider(75), 940_000.0, "the A04M cap");

    let Some((unpack, _)) = w3a() else {
        return skip("a0s8_rider_matches_the_map_arithmetic");
    };
    let script = or_ordr_core::unpack::load_script(&unpack).expect("script");
    let line = script.lines().nth(27_633).expect(":27634");
    assert!(line.contains("$30d40+(GetUnitAbilityLevel(GetEnumUnit(),$4130344d)-1)*$2710"));
    assert!(line.starts_with("call aVo(GetAttacker(),GetEnumUnit(),"));
}

/// `A0S7`'s `ANab` data: one impact plus nine 0.27 s ticks over 2.7 s.
#[test]
fn a0s7_dot_decodes_the_ability_row() {
    use or_ordr_core::traits::a0s7_dot;

    let dot = a0s7_dot();
    assert_eq!(dot.impact, 80_000.0, "Nab4@1");
    assert_eq!(dot.tick, 80_000.0, "Nab5@1");
    assert_eq!(dot.interval, f64::from(0.27_f32), "Nab6@1");
    assert_eq!(dot.duration, f64::from(2.7_f32), "adur@1");
    assert_eq!(dot.armor_cut, 25, "Nab3@1");
    assert_eq!(dot.radius, 450.0, "aare@1");
    assert_eq!(dot.tick_count(), 10, "adur / Nab6 rounds to 10");
    assert_eq!(dot.total(), 80_000.0 * 11.0);

    let Some((_, table)) = w3a() else {
        return skip("a0s7_dot_decodes_the_ability_row");
    };
    let entry = table.get("A0S7").expect("A0S7");
    assert_eq!(entry.original, "ANab");
    let number = |key: &str| match entry.fields.get(key) {
        Some(ObjectValue::Int(value)) => f64::from(*value),
        Some(ObjectValue::Real(value)) | Some(ObjectValue::Unreal(value)) => f64::from(*value),
        other => panic!("{key} is {other:?}"),
    };
    assert_eq!(number("Nab4@1"), dot.impact);
    assert_eq!(number("Nab5@1"), dot.tick);
    assert_eq!(number("Nab6@1"), f64::from(dot.interval as f32));
    assert_eq!(number("adur@1"), f64::from(dot.duration as f32));
    assert_eq!(number("Nab3@1"), f64::from(dot.armor_cut));
    assert_eq!(number("aare@1"), dot.radius);

    // No script function ticks it: the only A0S7 references are the two `UnitAddAbility`
    // writes in the h0AI body and the `UTo` registration, and the cast is `acidbomb`.
    let unpack = unpack_dir().expect("unpack");
    let script = or_ordr_core::unpack::load_script(&unpack).expect("script");
    let hits: Vec<usize> = script
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains("$41305337"))
        .map(|(index, _)| index + 1)
        .collect();
    assert_eq!(hits, [35_322, 64_296, 64_333, 64_355, 85_058]);
    // Exactly one of those is a cast: the paper doll's `acidbomb`. The rest are grants/registration.
    assert!(script.contains("call IssueTargetOrder(BN[oSo],\"acidbomb\",HCo)"));
}

/// `A0PQ`'s `AOae` row and `A0D6`'s pulse are the two native rows the trait grants.
#[test]
fn a0pq_and_a0d6_decode_their_rows() {
    use or_ordr_core::traits::{a0d6_pulse_damage, a0pq_aura, A0D6_RADIUS};

    let aura = a0pq_aura();
    assert_eq!(aura.ability, "A0PQ");
    assert_eq!(aura.attack_speed, f64::from(0.07_f32), "Oae2@1");
    assert_eq!(aura.move_speed, 0.0, "Oae1@1");
    assert_eq!(aura.radius, 800.0, "aare@1");

    assert_eq!(A0D6_RADIUS, 750.0);
    // `*.1*(.79+.01*level)`: a level-0 holder is the 0.79 baseline.
    assert!((a0d6_pulse_damage(1_000_000.0, 0) - 79_000.0).abs() < 1e-9);
    assert!((a0d6_pulse_damage(1_000_000.0, 3) - 82_000.0).abs() < 1e-9);
    assert!((a0d6_pulse_damage(1_000_000.0, 46) - 125_000.0).abs() < 1e-9);

    let Some((_, table)) = w3a() else {
        return skip("a0pq_and_a0d6_decode_their_rows");
    };
    let pq = table.get("A0PQ").expect("A0PQ");
    assert_eq!(pq.original, "AOae");
    let number = |entry: &ObjectEntry, key: &str| match entry.fields.get(key) {
        Some(ObjectValue::Int(value)) => f64::from(*value),
        Some(ObjectValue::Real(value)) | Some(ObjectValue::Unreal(value)) => f64::from(*value),
        other => panic!("{key} is {other:?}"),
    };
    assert_eq!(number(pq, "Oae2@1"), aura.attack_speed);
    assert_eq!(number(pq, "Oae1@1"), aura.move_speed);
    assert_eq!(number(pq, "aare@1"), aura.radius);
}

/// `A11Y`'s body `o3o`: the phase filters, the marker/buff writes and the tenth-entry blast.
#[test]
fn a11y_pulse_is_the_o3o_phase_machine() {
    use or_ordr_core::rng::SharedOi;
    use or_ordr_core::traits::{
        a11y_admits, a11y_blast_admits, a11y_blast_damage, a11y_phase_one_writes,
        a11y_phase_two_writes, a11y_tick, apply_a11y_entry, A11yPhase, A11yPulse, A11yTarget,
        A11yWrite, A11Y_ARMOR_BREAK_GATE, A11Y_BLAST_DAMAGE, A11Y_BLAST_EVERY,
        A11Y_LOCKED_TURN_SPEED_MILLI,
    };

    // `F3o` :11173: enemy, `A04M` level 41+, turn speed not already locked.
    assert!(a11y_admits(true, A11Y_ARMOR_BREAK_GATE, 0));
    assert!(!a11y_admits(true, 40, 0), "level - 1 >= 40 means 41+");
    assert!(!a11y_admits(false, 75, 0), "enemy only");
    assert!(
        !a11y_admits(true, 75, A11Y_LOCKED_TURN_SPEED_MILLI),
        "an already locked target is skipped (:11173)"
    );
    // `y6o` :77830, the blast group: every enemy, no `A04M` or turn-speed gate.
    assert!(a11y_blast_admits(true));
    assert!(!a11y_blast_admits(false));

    // `N3o` :20994-:21014. A unit carrying `B07S` is skipped entirely; otherwise add the marker
    // when absent, strip negative buffs and order berserk.
    assert!(a11y_phase_one_writes(true, false).is_empty());
    assert_eq!(
        a11y_phase_one_writes(false, false),
        [
            A11yWrite::AddMarker,
            A11yWrite::RemoveNegativeBuffs,
            A11yWrite::Berserk
        ]
    );
    assert_eq!(
        a11y_phase_one_writes(false, true),
        [A11yWrite::RemoveNegativeBuffs, A11yWrite::Berserk],
        "an existing marker is not re-added (:20998)"
    );

    // `A3o` :4629-:4639: only a `B07S` carrier is touched.
    assert!(a11y_phase_two_writes(false, false).is_empty());
    assert_eq!(
        a11y_phase_two_writes(true, false),
        [
            A11yWrite::AddMarker,
            A11yWrite::Firebolt,
            A11yWrite::LockTurnSpeed
        ]
    );
    assert_eq!(
        a11y_phase_two_writes(true, true),
        [A11yWrite::Firebolt, A11yWrite::LockTurnSpeed]
    );

    // `RR` counts 1..10, resets only in the blast branch (:62357, :62361, :62382).
    assert_eq!(a11y_tick(0), (1, false));
    assert_eq!(a11y_tick(8), (9, false));
    assert_eq!(a11y_tick(9), (0, true));
    assert_eq!(A11Y_BLAST_EVERY, 10);
    assert_eq!(a11y_blast_damage(1.0), A11Y_BLAST_DAMAGE);
    assert_eq!(a11y_blast_damage(1.5), 525_000.0);

    // Nine quiet entries, then the tenth draws the yaw and one damage roll per target.
    let mut pulse = A11yPulse::default();
    assert_eq!(pulse.phase, A11yPhase::One);
    let mut oi = SharedOi::new(1);
    for entry in 1..=9u32 {
        let tick = pulse.phase_one_entry(&mut oi, 2);
        assert_eq!(tick.counter, entry);
        assert!(!tick.blast);
        assert!(tick.yaw.is_none());
        assert!(tick.blasts.is_empty(), "no draw before the tenth entry");
        let writes = pulse.phase_two_entry(&[(true, false)]);
        assert_eq!(writes, vec![a11y_phase_two_writes(true, false)]);
    }
    let tenth = pulse.phase_one_entry(&mut oi, 2);
    assert!(tenth.blast);
    assert_eq!(tenth.counter, 0, "the blast branch resets RR");
    assert!(tenth.yaw.is_some());
    assert_eq!(tenth.blasts.len(), 2, "I3o runs once per target");
    for blast in &tenth.blasts {
        assert!(
            (350_000.0..=525_000.0).contains(&blast.damage),
            "aVo multiplies by yto(1.,1.50): {}",
            blast.damage
        );
        assert_eq!(blast.armor_break, 1, "LEt(Q3o,1) :15486 comes first");
    }

    // The same nine entries with no targets must consume no draw at all.
    let mut quiet = A11yPulse::default();
    let mut untouched = SharedOi::new(1);
    for _ in 0..9 {
        let tick = quiet.phase_one_entry(&mut untouched, 0);
        assert!(!tick.blast);
        quiet.phase_two_entry(&[]);
    }
    assert_eq!(untouched.state(), SharedOi::new(1).state());

    // The phase machine alternates 1 -> 2 -> 1 on the two timer re-arms (:62387, :62396).
    assert_eq!(pulse.phase, A11yPhase::Two);
    pulse.phase_two_entry(&[]);
    assert_eq!(pulse.phase, A11yPhase::One);

    // The one-call integration surface `env` uses: marker write, counters and the blast gate.
    let mut pulse = A11yPulse::default();
    let mut oi = SharedOi::new(1);
    let mut targets = [
        A11yTarget {
            is_enemy: true,
            armor_break_level: 41,
            turn_speed_milli: 0,
            has_mark_buff: false,
            has_marker: false,
        },
        A11yTarget {
            is_enemy: true,
            armor_break_level: 41,
            turn_speed_milli: A11Y_LOCKED_TURN_SPEED_MILLI,
            has_mark_buff: false,
            has_marker: true,
        },
        A11yTarget {
            is_enemy: true,
            armor_break_level: 75,
            turn_speed_milli: 0,
            has_mark_buff: true,
            has_marker: false,
        },
    ];
    let entry = apply_a11y_entry(&mut pulse, &mut oi, &mut targets);
    assert_eq!(entry.counter, 1);
    assert!(targets[0].has_marker, "the first target gains A11Z :20999");
    assert!(targets[1].has_marker, "an existing marker stays :20998");
    assert!(!targets[2].has_marker, "B07S skips the unit :20997");
    assert_eq!(pulse.phase, A11yPhase::Two);

    // Every call runs one engine entry: phase 2 next, then phase 1. Eight full cycles plus the
    // tenth phase-1 entry reaches the blast; every enemy counts as a blast target (y6o :77830),
    // including the B07S carrier and the turn-speed-locked one phase 1 skips.
    for _ in 0..8 {
        let phase_two = apply_a11y_entry(&mut pulse, &mut oi, &mut targets);
        assert!(!phase_two.blast, "phase 2 never blasts (A3o :4629)");
        assert!(phase_two.yaw.is_none());
        let phase_one = apply_a11y_entry(&mut pulse, &mut oi, &mut targets);
        assert!(!phase_one.blast);
    }
    // Nine phase-1 entries have run; one phase-2 entry sits between them.
    let phase_two = apply_a11y_entry(&mut pulse, &mut oi, &mut targets);
    assert!(!phase_two.blast);
    let tenth = apply_a11y_entry(&mut pulse, &mut oi, &mut targets);
    assert!(tenth.blast, "the tenth phase-1 entry blasts (:62361)");
    assert_eq!(tenth.counter, 0, "the blast branch resets RR :62382");
    assert_eq!(tenth.blasts.len(), 3, "y6o admits every enemy");
}

/// `A11Y`'s wiring: `U6o` is the body, `o3o` is the trigger action, and the trait writes follow.
#[test]
fn a11y_wiring_is_the_shared_cast_trigger() {
    let Some((unpack, _)) = w3a() else {
        return skip("a11y_wiring_is_the_shared_cast_trigger");
    };
    let script = or_ordr_core::unpack::load_script(&unpack).expect("script");
    let lines: Vec<&str> = script.lines().collect();
    for (line, snippet) in [
        (29_489usize, "function U6o takes nothing returns nothing"),
        (29_503, "set Hk=n6o"),
        (29_504, "call TriggerExecute(tn)"),
        (29_505, "call SetUnitAbilityLevel(n6o,$4131354a,2)"),
        (29_506, "call SetPlayerAbilityAvailable(C6o,$41313159,false)"),
        (29_507, "call SetPlayerStateBJ(C6o,PLAYER_STATE_RESOURCE_FOOD_USED"),
        (62_346, "function o3o takes nothing returns nothing"),
        (62_349, "if GX[as]==0 then"),
        (62_355, "elseif GX[as]==1 then"),
        (62_389, "elseif GX[as]==2 then"),
        (62_359, "call hft(t3o,875.,LoadLocationHandle(ZR,0,as*$1f4),Condition(PH),LH)"),
        (62_380, "call hft(t3o,875.,LoadLocationHandle(ZR,0,as*$1f4),Condition(iH),mH)"),
        (62_391, "call hft(t3o,875.,LoadLocationHandle(ZR,0,as*$1f4),Condition(PH),GH)"),
        (62_387, "call tdF(as,.05,2)"),
        (62_396, "call tdF(as,.15,1)"),
        (79_532, "set PH=function F3o"),
        (79_533, "set LH=function N3o"),
        (79_530, "set iH=function y6o"),
        (79_534, "set mH=function I3o"),
        (79_535, "set GH=function A3o"),
        (80_189, "set U5=function o3o"),
        (80_190, "set J5=function U6o"),
        (82_242, "set tn=CreateTrigger()"),
        (82_244, "call TriggerAddAction(tn,U5)"),
        (82_245, "call Kdt(12,$41313159,J5)"),
        (11_173, "GetUnitAbilityLevel(GetFilterUnit(),$4130344d)-1>=40"),
        (11_173, "GetUnitTurnSpeed(GetFilterUnit())!=.49"),
        (15_487, "call aVo(LoadUnitHandle(KR,0,as*$1f4),Q3o,350000.,1.,1.50,ATTACK_TYPE_CHAOS,DAMAGE_TYPE_NORMAL)"),
        (20_999, "call UnitAddAbility(s3o,$4131315a)"),
        (21_005, "call UnitRemoveBuffs(s3o,false,true)"),
        (21_011, "call IssueImmediateOrder(s3o,\"berserk\")"),
        (4_631, "if GetUnitAbilityLevel(W3o,$42303753)>0 then"),
        (4_635, "call IssueTargetOrder(D6o(LoadInteger(RR,0,as*$1f4+8)),\"firebolt\",W3o)"),
        (4_636, "call SetUnitTurnSpeed(W3o,.49)"),
    ] {
        assert!(
            lines[line - 1].contains(snippet),
            ":{line} is {:?}",
            lines[line - 1]
        );
    }

    // The extraction already carries the two synchronous writes `U6o` makes around the trigger:
    // `A15J` -> 2 (:29505) and `A11Y` disabled for the player (:29506).
    let w3u = std::fs::read(unpack.join("war3map.w3u")).expect("w3u");
    let book = or_ordr_core::traits::TraitBook::load(&script, &w3u).expect("book");
    let row = book.handler("A11Y").expect("A11Y is a Kdt(12) row");
    assert_eq!(row.handler, "U6o");
    assert_eq!(row.handler_line, 29_489);
    assert_eq!(row.set, vec![("A15J".to_owned(), 2)]);
    assert_eq!(row.disables, vec!["A11Y".to_owned()]);
    assert_eq!(row.trigger_executes, vec!["tn".to_owned()]);
    // The row's carrier set comes from `uabi` in `war3map.w3u`, exactly one unit carries A11Y.
    assert_eq!(row.casters.len(), 1, "one uabi carrier: {:?}", row.casters);
    let carrier = row.casters.iter().next().expect("carrier").clone();
    let mut attacker = or_ordr_core::unit::Attacker::new(&carrier, 1, 1, 1, 1.0, 1.0);
    attacker.uid = 1;
    assert!(
        book.can_use(&attacker, "A11Y", 4),
        "the extracted carrier is the one the gate accepts: {carrier}"
    );
}
