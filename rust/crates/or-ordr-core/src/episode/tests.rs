//! The episode's tests: the golden parity path, the round loop, the shop rules, the spell
//! bridge, and the lanes.

use super::*;

fn map() -> &'static MapData {
    MapData::global().expect("map unpack present")
}

#[test]
fn py_random_matches_cpython_312() {
    let mut rng = PyRandom::new(500);
    let rints: Vec<i64> = (0..10).map(|_| rng.randint(1, 100)).collect();
    assert_eq!(rints, vec![60, 68, 75, 60, 33, 82, 97, 90, 49, 28]);

    let mut rng = PyRandom::new(500);
    let small: Vec<i64> = (0..10).map(|_| rng.randint(0, 8)).collect();
    assert_eq!(small, vec![7, 8, 7, 4, 6, 3, 1, 5, 1, 0]);

    let mut rng = PyRandom::new(500);
    let big: Vec<i64> = (0..5).map(|_| rng.randint(1, 10_000)).collect();
    assert_eq!(big, vec![7563, 8630, 9475, 7677, 4189]);

    let mut rng = PyRandom::new(500);
    let floats: Vec<f64> = (0..4).map(|_| rng.random()).collect();
    assert_eq!(
        floats,
        vec![
            0.7973375876367403,
            0.9494675437116505,
            0.5782985647658192,
            0.25563752379639615
        ]
    );

    let mut rng = PyRandom::new(500);
    let choices: Vec<i64> = (0..5)
        .map(|_| rng.choice(&(0..13).collect::<Vec<i64>>()))
        .collect();
    assert_eq!(choices, vec![12, 7, 8, 9, 7]);

    let mut rng = PyRandom::new((500u64.wrapping_mul(2_654_435_761)) & 0xffff_ffff);
    assert_eq!(rng.randint(1, 1_000_000), 698_911);
    let mut rng = PyRandom::new((501u64.wrapping_mul(2_654_435_761)) & 0xffff_ffff);
    assert_eq!(rng.randint(1, 1_000_000), 938_146);
}

#[test]
fn initial_wisps_match_the_golden_army() {
    let config = EpisodeConfig::golden(500);
    let state = EpisodeState::new(config);
    let mut raws: Vec<String> = state
        .army
        .units
        .iter()
        .map(|unit| unit.raw.clone())
        .collect();
    raws.sort();
    assert_eq!(raws, vec!["h006", "h007", "h007", "h008", "h009"]);
    assert_eq!(state.gold, 60);
    assert_eq!(state.deaths, 20);
}

/// `Zyt` (:34977-:34978) makes the 1-in-10000 special `$68303630` = `h060`, never `h06C`.
/// Seed 906's first `randint(1, 10000)` is inside the `<= 24` band, so the first draw takes the
/// special branch without any timing or randomness in the assertion.
#[test]
fn wisp_pick_honours_the_special_argument() {
    let mut rng = PyRandom::new(906);
    let mut counts = BTreeMap::new();
    let mut picks = 0;
    assert_eq!(wisp_pick(&mut rng, &mut counts, &mut picks, "h060"), "h060");
    // The special branch returns before the parity counter moves (:34977-:35001).
    assert_eq!(picks, 0);
    assert!(counts.is_empty());

    let mut rng = PyRandom::new(906);
    let mut counts = BTreeMap::new();
    let mut picks = 0;
    assert_eq!(wisp_pick(&mut rng, &mut counts, &mut picks, "h06C"), "h06C");
}

/// `EpisodeState::wisp_pick` picks the special from the profile: `compat` keeps the oracle's
/// documented known-wrong `h06C` decode (`ordr/episode.py:542-543`) so the goldens stay pinned;
/// `autonomous` uses the map's `h060` ship. The draw source is profile-dependent too: `compat`
/// draws `PyRandom`, `autonomous` draws the shared `OI` (`:4111-:4119`).
#[test]
fn wisp_pick_special_follows_the_profile() {
    let mut autonomous = EpisodeState::new(EpisodeConfig {
        seed: 906,
        ..EpisodeConfig::default()
    });
    // Shared OI seed 1 takes the special branch on its first step (`mto(1, 10000)` = 1).
    autonomous.shared = SharedOi::new(1);
    autonomous.counts.clear();
    autonomous.picks = 0;
    assert_eq!(autonomous.config.profile, "autonomous");
    assert_eq!(autonomous.wisp_pick(), "h060");

    let mut compat = EpisodeState::new(EpisodeConfig::golden(906));
    compat.rng = PyRandom::new(906);
    compat.counts.clear();
    compat.picks = 0;
    assert_eq!(compat.config.profile, "compat");
    assert_eq!(compat.wisp_pick(), "h06C");
}

/// FOUNDATION 2026-11-17: `cO[gv[p]]` membership is `xWo`'s own test, not an approximation.
///
/// `xWo` (`war3map-recovered.j` :77014-:77022) adds a unit to the player's hero group exactly when
/// `GetUnitAbilityLevel(u,$4130374f) > 0 and IsUnitType(u,UNIT_TYPE_HERO)` - `A07O` **and** a hero,
/// with `tWo = GetPlayerId(NI) < 4` (the port runs `Player(0)`). Every other write to `cO` in the
/// script is one of the four re-create bodies' `GroupAddUnit` (`:13153`, `:37955`, `:53973`,
/// `:76880`), which the port replays through `hero_group`. So
/// [`EpisodeState::hero_xp_group`] is the map's rule, not a stand-in for it: a hero without `A07O`
/// is out (unless a re-create put it in), and an `A07O` carrier that is not a hero is out.
#[test]
fn the_hero_group_is_xwos_a07o_hero_rule_plus_the_recreate_adds() {
    let map = map();
    let probe = EpisodeState::new(EpisodeConfig {
        seed: 7,
        ..EpisodeConfig::default()
    });
    let hero_with = map
        .units
        .keys()
        .find(|raw| {
            crate::hero::is_hero_id(raw) && probe.make_unit(raw).has_ability("A07O")
        })
        .cloned()
        .expect("a hero carrying A07O");
    let hero_without = map
        .units
        .keys()
        .find(|raw| {
            crate::hero::is_hero_id(raw) && !probe.make_unit(raw).has_ability("A07O")
        })
        .cloned()
        .expect("a hero without A07O");
    let mut state = EpisodeState::new(EpisodeConfig {
        seed: 7,
        ..EpisodeConfig::default()
    });
    let push = |state: &mut EpisodeState, raw: &str| {
        let unit = state.make_unit(raw);
        state.army.add(unit).expect("add")
    };
    push(&mut state, &hero_with);
    state.army.assign_ids().expect("ids");
    let in_group = state.army.units.last().expect("unit").uid;
    push(&mut state, &hero_without);
    state.army.assign_ids().expect("ids");
    let no_flag = state.army.units.last().expect("unit").uid;
    state.hero_xp_group(100.0);
    let xp = |state: &EpisodeState, uid: u32| state.army.get(uid).and_then(|u| u.hero.as_ref()).map_or(0.0, |h| h.xp);
    assert_eq!(xp(&state, in_group), 100.0, "{hero_with}: A07O + hero");
    assert_eq!(xp(&state, no_flag), 0.0, "{hero_without}: a hero without A07O is not in cO");

    // A re-create body's own `GroupAddUnit` puts its unit in even after the flag is gone.
    state.hero_group.insert(no_flag);
    state.hero_xp_group(50.0);
    assert_eq!(
        xp(&state, no_flag),
        50.0,
        "the four re-create adds (``:13153``/``:37955``/``:53973``/``:76880``) are membership too"
    );
    // A non-hero that carries `A07O` is not a member: `IsUnitType(UNIT_TYPE_HERO)` fails.
    if let Some(non_hero) = map
        .units
        .keys()
        .find(|raw| !crate::hero::is_hero_id(raw) && probe.make_unit(raw).has_ability("A07O"))
        .cloned()
    {
        push(&mut state, &non_hero);
        state.army.assign_ids().expect("ids");
        let uid = state.army.units.last().expect("unit").uid;
        state.hero_xp_group(25.0);
        assert_eq!(xp(&state, uid), 0.0, "{non_hero}: A07O alone is not membership");
    }
}

/// FOUNDATION checkpoint 50: the `H`-rows split by what the map and the base SLK actually state.
///
/// `war3map.w3u` carries 70 upper-case rawcodes, split by parent: 50 `hrif`, 10 `hfoo`, 10 `Hvwd`.
/// Only the ten `Hvwd` children write `ustr`/`uagi`/`uint`; 48 `hrif` children write the three gains
/// (`ustp`/`uagp`/`uinp` = one 0.85 and two 0.21) and no start value; 2 `hrif` children and all 10
/// `hfoo` children write neither. The base rows those 60 inherit carry `-` in all six attribute
/// columns and `Primary` `_` (CASC 3.0.1.24371 `Units/UnitBalance.slk`), so they start 0/0/0 with
/// the map's own `upra` as primary and grow by the map's gains - which is what
/// `unit::BASE_HERO_ROWS` now states row by row instead of leaving to the absent-row fallback.
#[test]
fn the_hero_rows_split_into_the_attr_carrying_and_the_parent_zeros() {
    let map = map();
    let mut by_parent: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let (mut start_rows, mut gain_rows, mut bare_rows) = (0, 0, 0);
    let mut heroes = 0;
    for raw in map.units.keys().filter(|raw| crate::hero::is_hero_id(raw)) {
        heroes += 1;
        let parent = map.parent(raw).expect("a w3u parent").to_owned();
        *by_parent.entry(parent).or_insert(0) += 1;
        let has_start = ["ustr", "uagi", "uint"]
            .iter()
            .any(|field| map.field(raw, field).is_some());
        let has_gain = ["ustp", "uagp", "uinp"]
            .iter()
            .any(|field| map.field(raw, field).is_some());
        match (has_start, has_gain) {
            (true, _) => start_rows += 1,
            (false, true) => gain_rows += 1,
            (false, false) => bare_rows += 1,
        }
    }
    assert_eq!(heroes, 70, "the map's H-rows");
    assert_eq!(
        by_parent,
        std::collections::BTreeMap::from([
            ("Hvwd".to_owned(), 10),
            ("hfoo".to_owned(), 10),
            ("hrif".to_owned(), 50),
        ])
    );
    assert_eq!((start_rows, gain_rows, bare_rows), (10, 48, 12));

    // The base rows the 60 zero rows inherit: the SLK's `-` is 0, and it is written per parent.
    assert_eq!(crate::unit::BASE_HERO_ROWS.len(), 16);
    for (parent, start, gain, primary) in crate::unit::BASE_HERO_ROWS {
        if *parent == "Hvwd" {
            assert_eq!((*start, *gain, *primary), ([18.0, 19.0, 15.0], [1.9, 1.5, 2.6], "AGI"));
        } else {
            assert_eq!(*start, [0.0; 3], "{parent} carries `-` in STR/AGI/INT");
            assert_eq!(*gain, [0.0; 3], "{parent} carries `-` in the gains");
            assert_eq!(*primary, "_", "{parent} carries `_` as primary");
        }
    }

    // `H090`: gains only, AGI/INT 0.21 and STR 0.85, primary STR (`upra`), start 0/0/0.
    let stats = map.hero_stats("H090").expect("H090 is a hero");
    assert_eq!(
        [stats.attribute(0), stats.attribute(1), stats.attribute(2)],
        [0, 0, 0],
        "a non-hero parent states no start attribute"
    );
    for (gain, want) in stats.gain.iter().zip([0.85f64, 0.21, 0.21]) {
        assert!((gain - want).abs() < 1e-6, "{gain} != {want}");
    }
    assert_eq!(stats.primary, Some(crate::hero::Primary::Str));

    // A `Hvwd` child writes its own attributes, which win over the base row's 18/19/15: the base
    // row is only the fallback for a row that omits them, which is the 60 zero rows above.
    let hvwd = map
        .units
        .keys()
        .find(|raw| crate::hero::is_hero_id(raw) && map.parent(raw) == Some("Hvwd"))
        .cloned()
        .expect("an Hvwd child");
    let own = [
        map.real_or(&hvwd, "ustr", 0.0),
        map.real_or(&hvwd, "uagi", 0.0),
        map.real_or(&hvwd, "uint", 0.0),
    ];
    assert!(own.iter().any(|value| *value > 0.0), "{hvwd} writes its own attributes");
    let stats = map.hero_stats(&hvwd).expect("hero");
    assert_eq!(stats.start, own, "the map's own attribute values win over the base row");
    assert!(stats.primary.is_some(), "{hvwd} names a primary`");
}

/// FOUNDATION checkpoint 50: a damage site that states its `ATTACK_TYPE_*` applies the map's
/// attack x defence row before the damage type decides armour. The rider's own call site is `CPF`
/// (`:8190`, NORMAL/UNIVERSAL) and the royal proc's is `sPo` (`:69689`, CHAOS/UNIVERSAL); the
/// hidden raid reads the raider's `ua1t` against the target's `udty`. A target whose defence does
/// not resolve (`B004`, a destructable the map defines in `war3map.w3b` only) keeps 1.0.
#[test]
fn a_typed_proc_multiplies_the_attack_defence_row() {
    let map = map();
    // `n002` (alabasta) is `udty` `fort`; `o02N` (seaking) is `large`. The columns are common.j's
    // DEFENSE_TYPE ids (LIGHT 0, MEDIUM 1, LARGE 2, FORTIFIED 3, NORMAL 4, HERO 5, DIVINE 6, NONE 7),
    // so `DamageBonusNormal=1.00,1.00,1.00,0.75,...` takes 0.75 against `fort` and
    // `DamageBonusSiege=1.00,1.00,0.75,1.25,...` takes 0.75 against `large`.
    assert_eq!(
        map.type_multiplier_kind(Some(crate::misc::AttackKind::Normal), "n002"),
        0.75,
        "Normal against alabasta's `fort` defence is DamageBonusNormal's fortified column"
    );
    assert_eq!(
        map.type_multiplier_kind(Some(crate::misc::AttackKind::Siege), "o02N"),
        0.75,
        "Siege against the seaking's `large` defence is DamageBonusSiege's large column"
    );
    assert_eq!(
        map.type_multiplier_kind(Some(crate::misc::AttackKind::Chaos), "n002"),
        1.0,
        "the chaos row is 1.00 across every defence but the last column"
    );
    assert_eq!(
        map.type_multiplier_kind(Some(crate::misc::AttackKind::Normal), "B004"),
        1.0,
        "a destructable has no `udty` and no parent row"
    );
    assert_eq!(
        map.type_multiplier_kind(None, "o02N"),
        1.0,
        "no attack type states no factor"
    );
    // `DAMAGE_TYPE_UNIVERSAL` bypasses armour, so the typed UNIVERSAL proc is the factor alone.
    let factor = map.type_multiplier_kind(Some(crate::misc::AttackKind::Normal), "n002");
    assert_eq!(
        proc_amount_typed(1000.0, 29.0, Some("DAMAGE_TYPE_UNIVERSAL"), 0.02, factor),
        750.0
    );
    // The NORMAL damage type keeps the armour reduction, now after the type factor.
    let normal = proc_amount_typed(1000.0, 29.0, Some("DAMAGE_TYPE_NORMAL"), 0.02, factor);
    assert!(
        (normal - 750.0 * crate::misc::armor_multiplier_with(29.0, 0.02)).abs() < 1e-9,
        "{normal}"
    );
    // The untyped path is unchanged: the factor is exactly 1.0.
    assert_eq!(
        proc_amount_with(1000.0, 29.0, Some("DAMAGE_TYPE_UNIVERSAL"), 0.02),
        1000.0
    );
}

/// FOUNDATION 2026-11-17: a proc reduces with the run's `DefenseArmor` constant, not the engine's
/// stock 0.06. The map's `war3mapMisc.txt` sets 0.02, and the direct lane and story hits already
/// reduce with it ([`crate::misc::armor_multiplier_with`]); the proc arithmetic was the port's own
/// stock reading. `compat` keeps 0.06 so the frozen golden does not move.
#[test]
fn a_proc_reduces_with_the_profiles_armor_constant() {
    let map = map();
    assert_eq!(map.misc.defense_armor(), 0.02, "the map's DefenseArmor");
    let armor = 40.0;
    let with_map = proc_amount_with(1000.0, armor, Some("DAMAGE_TYPE_NORMAL"), map.misc.defense_armor());
    let with_stock = proc_amount(1000.0, armor, Some("DAMAGE_TYPE_NORMAL"));
    assert!((with_map - 1000.0 * crate::misc::armor_multiplier_with(armor, 0.02)).abs() < 1e-9);
    assert!((with_stock - 1000.0 * crate::episode::armor_multiplier(armor)).abs() < 1e-9);
    assert!(
        with_map > with_stock,
        "the map's 0.02 armour constant cuts less than the stock 0.06: {with_map} vs {with_stock}"
    );
    // `DAMAGE_TYPE_UNIVERSAL` bypasses armour under either constant, the shape the oracle pins.
    assert_eq!(proc_amount_with(1000.0, armor, Some("DAMAGE_TYPE_UNIVERSAL"), 0.02), 1000.0);
    assert_eq!(proc_amount(1000.0, armor, Some("DAMAGE_TYPE_UNIVERSAL")), 1000.0);
    // A proc row whose call site states no damage type keeps the fail-closed armour reduction.
    assert!(proc_amount_with(1000.0, armor, None, 0.02) < 1000.0);
}

/// `EpisodeState::make_unit` picks the weapon policy by profile: a policy run resolves an absent
/// `ua1b`/`ua1r` through the unit's `w3u` parent (`WeaponPolicy::ParentChain`, the installed
/// game's reading - `hrif` carries `rangeN1` 400 and damage 16 in CASC `Units/UnitWeapons.slk`),
/// while compat keeps the frozen oracle's sentinel so the golden replay does not move.
///
/// The two map rows this decides (`war3map.w3u`):
/// * `h011` (parent `hrif`) writes `ua1b` 400 and `ua1c` 0.55 and **no** `ua1r`: the engine gives
///   it the parent's 400 range, so it fights at its own 400 damage over 400 units. Under the
///   sentinel its range was 0 and it could only hit a row standing exactly on its station.
/// * `h05P` (parent `hrif`) writes neither field: the engine gives it the parent's 16 damage and
///   400 range. Under the sentinel it dealt nothing.
#[test]
fn the_unit_weapon_fields_follow_the_profile() {
    let map = map();
    let compat = EpisodeState::new(EpisodeConfig::golden(500));
    assert_eq!(compat.config.profile, "compat");
    let h011 = compat.make_unit("h011");
    assert_eq!((h011.dmg, h011.rng), (400, crate::unit::UA1R_MISSING));
    let h05p = compat.make_unit("h05P");
    assert_eq!(
        (h05p.dmg, h05p.rng),
        (crate::unit::UA1B_MISSING, crate::unit::UA1R_MISSING)
    );

    let autonomous = EpisodeState::new(EpisodeConfig {
        seed: 500,
        ..EpisodeConfig::default()
    });
    assert_eq!(autonomous.config.profile, "autonomous");
    let h011 = autonomous.make_unit("h011");
    assert_eq!(h011.dmg, 400, "the map's own ua1b");
    assert_eq!(h011.rng, 400.0, "hrif's rangeN1");
    assert_eq!(
        h011.weapon.source,
        crate::unit::WeaponSource::Parent("hrif".to_owned())
    );
    let h05p = autonomous.make_unit("h05P");
    assert_eq!((h05p.dmg, h05p.rng), (16, 400.0), "both fields from hrif");
    assert_eq!(
        h05p.weapon.source,
        crate::unit::WeaponSource::Parent("hrif".to_owned())
    );
    // Every weapon field the row omits resolves through the parent: `h05P` writes `ua1c` 1.0 and
    // `ua1d` 1, so its damage, range and sides are `hrif`'s (16 / 400 / 4) and its cooldown stays
    // the row's own 1.0.
    assert_eq!(
        (h05p.dice, h05p.sides, h05p.cd),
        (1, 4, 1.0),
        "h05P keeps its own ua1d/ua1c and takes hrif's sides"
    );
    assert_eq!(map.make_attacker("h011").expect("h011").rng, 0.0, "the compat entry point is unchanged");
}

/// `wisp_pick_shared` mirrors `Zyt` `:34977-:35006` draw for draw on the shared `OI`.
#[test]
fn wisp_pick_shared_follows_zyt_draw_order() {
    const PO: [&str; 9] = [
        "h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006",
    ];
    // Special gate: exactly one draw, and neither counter moves (:34977-:34978).
    let mut shared = SharedOi::new(1);
    let after_first = {
        let mut probe = SharedOi::new(1);
        probe.step();
        probe.state()
    };
    let mut counts = BTreeMap::new();
    let mut picks = 0;
    assert_eq!(
        wisp_pick_shared(&mut shared, &mut counts, &mut picks, "h060"),
        "h060"
    );
    assert_eq!(shared.state(), after_first);
    assert_eq!(picks, 0);
    assert!(counts.is_empty());

    // Shared OI 1022923 clears the special gate (its first `mto(1, 10000)` is 9001); the odd
    // branch then costs exactly one `mto(0, 8)` and moves the parity counter (:35002-:35006).
    let mut shared = SharedOi::new(1_022_923);
    let mut counts = BTreeMap::new();
    let mut picks = 0;
    let pick = wisp_pick_shared(&mut shared, &mut counts, &mut picks, "h060");
    assert!(PO.contains(&pick.as_str()));
    assert_eq!(picks, 1);
    assert_eq!(counts.get(&pick).copied(), Some(1));
    let mut probe = SharedOi::new(1_022_923);
    probe.step();
    probe.step();
    assert_eq!(shared.state(), probe.state());
}

#[test]
fn a_fresh_easy_reset_grants_the_maps_starting_gold() {
    let config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        ..EpisodeConfig::default()
    };
    let state = EpisodeState::new(config);
    assert_eq!(START_GOLD, 50 + 10);
    assert_eq!(state.gold, START_GOLD);
    assert_eq!(state.lumber, START_LUMBER);
}

#[test]
fn spawn_tables_match_the_oracle() {
    let map = map();
    let first = map.round_spawn_units(1, Difficulty::Easy).expect("r1");
    assert_eq!(first.len(), 35);
    assert_eq!(first[0], ("o00I".to_owned(), 135.0, 0.0, 300));
    let boss = map.round_spawn_units(10, Difficulty::Easy).expect("r10");
    assert_eq!(boss.len(), 1);
    assert_eq!(boss[0], ("o01V".to_owned(), 12325.0, 13.1, 275));
}

#[test]
fn data_skills_match_the_oracle_counts() {
    let map = map();
    assert_eq!(map.hits.len(), 0.max(map.hits.len()));
    // The oracle has 143 unit rows carrying at least one data skill.
    let units: BTreeSet<&str> = map
        .hits
        .keys()
        .chain(map.auras.keys())
        .chain(map.multis.keys())
        .map(String::as_str)
        .collect();
    assert_eq!(units.len(), 143);
    assert_eq!(map.skills.len(), 72);
    assert_eq!(map.recipes.len(), 232);
    assert_eq!(map.recipes[0].0, "A00D");
}

#[test]
fn evolution_timer_fires_on_the_101st_callback() {
    let mut timer = EvolutionTimer::start(0.0);
    timer.advance_to(1.98);
    assert!(!timer.replacement_due(), "not at 1.98 s");
    timer.advance_to(1.99);
    assert!(!timer.replacement_due(), "not at 1.99 s");
    assert!(
        timer.python_shortcut_due(2.0),
        "Python's 2.0 s is one tick early"
    );
    timer.advance_to(2.0);
    assert!(!timer.replacement_due(), "2.00 s is still 100 callbacks");
    timer.advance_to(2.019);
    assert!(!timer.replacement_due());
    timer.advance_to(2.02);
    assert!(timer.replacement_due(), "the 101st callback is 2.02 s");
    assert_eq!(timer.callbacks, 101);
}

/// `ddt` `:49371-:49377`: `Vdt = A9A1 level - 1`; 0 is untagged and the four array slots are all
/// a stamp site can reach (`:36712` guards `CJt>=4`).
#[test]
fn evolution_lane_is_the_tag_minus_one() {
    assert_eq!(evolution_lane(0), None);
    for level in 1..=4u8 {
        assert_eq!(evolution_lane(level), Some(usize::from(level) - 1));
    }
    assert_eq!(evolution_lane(5), None);
    assert_eq!(evolution_lane(255), None);
    assert_eq!(EVOLUTION_LANES, 4);
    assert_eq!(EVOLUTION_EXP_TARGET, 140);
    assert_eq!(LANE_ZERO_TAG, 1);
}

fn evolution_state() -> EpisodeState {
    // The e0HP is a `held`-track unit; the golden auto-open track consumes e0IX immediately.
    let mut config = EpisodeConfig::golden(500);
    config.wisp_track = "held".to_owned();
    let mut state = EpisodeState::new(config);
    state.open_evolution();
    // Lanes 1-3 are the other CO players' opens (`:22048` qdt); this model has one player, so
    // the test seeds their bodies directly.
    for lane in 1..EVOLUTION_LANES {
        state.evolution[lane].body = Some("h00M".to_owned());
    }
    state
}

/// The four `JQ/UQ/CQ` arrays are independent: a level-2 death pays lane 1 only.
#[test]
fn each_a9a1_tag_pays_its_own_lane() {
    let mut state = evolution_state();
    for level in 1..=4u8 {
        state.evolution_kill(level);
        state.evolution_kill(level);
    }
    let exp: Vec<i64> = (0..EVOLUTION_LANES)
        .map(|lane| state.evolution[lane].exp)
        .collect();
    assert_eq!(exp, vec![2, 2, 2, 2]);

    // An untagged death and a tag no stamp site can write pay nothing and disturb no lane.
    state.evolution_kill(0);
    state.evolution_kill(5);
    let exp_after: Vec<i64> = (0..EVOLUTION_LANES)
        .map(|lane| state.evolution[lane].exp)
        .collect();
    assert_eq!(exp_after, exp);
}

/// `:49378-:49383`: no body or an activated lane pays nothing; `:49385` is equality, so 140 is
/// also the cap.
#[test]
fn activation_is_at_exactly_140_and_then_stops() {
    let mut state = evolution_state();
    for _ in 0..139 {
        state.evolution_kill(3); // lane 2
    }
    assert_eq!(state.evolution[2].exp, 139);
    assert!(!state.evolution[2].activated);
    assert!(state.evolution[2].timer.is_none());
    assert_eq!(state.evolution[1].exp, 0);

    state.evolution_kill(3);
    assert_eq!(state.evolution[2].exp, 140);
    assert!(state.evolution[2].activated);
    assert!(state.evolution[2].timer.is_some());

    // A 141st tagged death is refused by the `CQ` guard (`:49381`).
    state.evolution_kill(3);
    assert_eq!(state.evolution[2].exp, 140);

    // Lane 0 has no body after the open drew one? It does: the open sets it. A death still pays.
    state.evolution_kill(1);
    assert_eq!(state.evolution[0].exp, 1);
}

/// `adt` `:35816-35842`: each lane's 0.02 s timer replaces only its own paused body, and the
/// replacement is the 101st callback - 2.02 s after the 140th death.
#[test]
fn each_lane_replaces_its_own_body_at_2_02_seconds() {
    let mut state = evolution_state();
    let lane0_body = state.evolution[0].body.clone().expect("open drew a body");
    for _ in 0..140 {
        state.evolution_kill(1); // lane 0
        state.evolution_kill(3); // lane 2
    }
    let army_before = state.army.len();
    state.game_time = 2.0;
    state.advance_evolution();
    assert_eq!(state.army.len(), army_before, "2.00 s is one tick early");
    assert!(state.evolution[0].body.is_some());

    state.game_time += 0.02;
    state.advance_evolution();
    assert_eq!(state.army.len(), army_before + 2, "both active lanes");
    assert!(state.evolution[0].body.is_none());
    assert!(state.evolution[2].body.is_none());
    assert!(state.evolution[0].timer.is_none());
    assert!(state.evolution[2].timer.is_none());
    // Lane 1 never activated, so its body is untouched.
    assert!(state.evolution[1].body.is_some());
    // The replacement unit is the body's type (`:35827` GetUnitTypeId(UQ[wdt])).
    let added: Vec<&str> = state.army.units[army_before..]
        .iter()
        .map(|unit| unit.raw.as_str())
        .collect();
    assert_eq!(added, vec![lane0_body.as_str(), "h00M"]);
}

/// `Rqt` `:22067-:22072`: one e0HP is consumed, one `tO[Mto(0,12)]` unit is created and the body
/// is one of the 32 `hQ` pool members.
#[test]
fn open_draws_the_body_from_the_hq_pool() {
    let map = map();
    let pool = map.pool("hQ");
    assert_eq!(pool.len(), 32, ":83572-:83603 add exactly 32 types");
    let golden = EpisodeState::new(EpisodeConfig::golden(500));
    assert_eq!(
        golden.evolution_wisps, 0,
        "auto-open compat has no held e0HP (env.py reset: only wisp_track='held' grants it)"
    );
    let mut held = EpisodeConfig::golden(500);
    held.wisp_track = "held".to_owned();
    let mut state = EpisodeState::new(held);
    assert_eq!(
        state.evolution_wisps, 1,
        "b9o :36427 grants one e0HP on the held track"
    );
    let army = state.army.len();
    state.open_evolution();
    assert_eq!(state.evolution_wisps, 0);
    assert_eq!(state.army.len(), army + 1, "one tO unit :22069");
    let body = state.evolution[0].body.clone().expect("body :22070");
    assert!(pool.contains(&body), "{body} is not in the hQ pool");
    assert_eq!(state.evolution[0].exp, 0, ":22077 JQ[qdt]=0");
    assert!(!state.evolution[0].activated);
    // No second e0HP exists (the script's only grant is :36427).
    let army = state.army.len();
    state.open_evolution();
    assert_eq!(state.army.len(), army);
}

/// `Ult` `:30465-:30477`: elimination kills the body, sets `CQ` and resets `JQ`.
#[test]
fn elimination_tears_the_lane_down() {
    let mut state = evolution_state();
    state.evolution_kill(1);
    state.evolution_eliminate(0);
    assert!(state.evolution[0].body.is_none());
    assert!(state.evolution[0].activated);
    assert_eq!(state.evolution[0].exp, 0);
    state.evolution_kill(1);
    assert_eq!(state.evolution[0].exp, 0, "CQ blocks any later gain");
    // Out-of-range lane is a no-op, not a panic.
    state.evolution_eliminate(9);
}

/// `ddt` `:49385-:49403` + `adt` `:35822`: a timer started mid-round keeps its real 2.02 s
/// offset on the game clock instead of being measured from the round boundary.
#[test]
fn a_mid_round_timer_keeps_its_real_offset() {
    let mut state = evolution_state(); // opens lane 0
    let army_before = state.army.len();
    for _ in 0..140 {
        state.evolution_kill_at(1, 12.5);
    }
    assert!(state.evolution[0].activated);
    state.advance_evolution_to(14.51);
    assert_eq!(state.army.len(), army_before, "2.01 s is 100 callbacks");
    state.advance_evolution_to(14.52);
    assert_eq!(state.army.len(), army_before + 1, "the 101st callback");
    assert!(state.evolution[0].body.is_none());
}

/// Contract UNKNOWN 2: the script never sets `CQ` false (`:30470` and `:49386` are the only
/// writes and both set it true) and the open body only writes `JQ` (`:22077`), so a re-opened
/// lane stays blocked. The map has no second e0HP grant site (`:36427` is the only one), so the
/// state is unreachable; this pins the rule, not a reachable path.
#[test]
fn reopening_does_not_clear_the_activation_flag() {
    let mut state = evolution_state();
    state.evolution_eliminate(0);
    state.evolution_wisps = 1;
    state.open_evolution();
    assert!(state.evolution[0].body.is_some(), "a second body exists");
    assert!(state.evolution[0].activated, "CQ is never set false");
    state.evolution_kill(1);
    assert_eq!(state.evolution[0].exp, 0, "the stale CQ blocks exp");
}

/// `acas@1` is exposed on the map data but charged by nothing (no cast-time budget).
#[test]
fn recipe_cast_times_match_the_measured_acas_distribution() {
    let map = map();
    for ability in ["A00D", "A005", "A037", "A011"] {
        let cast = map
            .recipe_cast_times
            .get(ability)
            .copied()
            .unwrap_or_else(|| panic!("{ability} must be a recipe ability"));
        assert!(
            (cast - 0.06).abs() < 1e-6,
            "{ability} declares acas@1 0.06, got {cast}"
        );
    }
    assert_eq!(
        map.recipe_cast_times.len(),
        267,
        "every parsed recipe ability"
    );
    let fast = map
        .recipe_cast_times
        .values()
        .filter(|cast| (**cast - 0.06).abs() < 1e-6)
        .count();
    let slow = map
        .recipe_cast_times
        .values()
        .filter(|cast| (**cast - 10.0).abs() < 1e-3)
        .count();
    assert_eq!(fast, 146, "146 abilities declare the 0.06 s cast");
    assert_eq!(slow, 4, "4 abilities declare the 10.0 s cast");
    assert_eq!(fast + slow, 150, "150 abilities declare any cast time");
}

/// The map's War Stomp stun: a stunned unit skips its attack for the stun duration and attacks
/// again once it expires.
#[test]
fn a_stunned_unit_skips_its_attack_until_the_stun_expires() {
    let mut state = map_rule_state(Difficulty::Easy);
    state.army.units.clear();
    let mut unit = state.make_unit("h003");
    unit.ready = 0.0;
    state.army.add(unit).expect("army unit");
    // `pos_at(2176.0)` is `LC` (`DC.y - LC.y`), the waypoint the lane walks to.
    state.line.push(LaneRow {
        hp: 1.0e12,
        armor: 0.0,
        speed: 0,
        position: 2176.0,
        boss_raw: None,
        a11s: 21,
        a9a1: 1,
        a04m: 0,
        a11y: Default::default(),
        max_hp: 0.0,
        regen: 0.0,
        sid: 0,
        ..Default::default()
    });
    let mut combat = RoundCombat::new(&mut state);
    let hp_before = state.line[0].hp;
    state.army.units[0].stun.apply(3.0);
    while combat.t < 3.0 - 1e-9 {
        combat.tick(&mut state);
    }
    assert_eq!(
        state.line[0].hp, hp_before,
        "a stunned unit does not attack"
    );
    assert_eq!(
        state.army.units[0].ready, 0.0,
        "a skipped unit spends no cooldown"
    );
    // `is_stunned` is strict: t == until is already free.
    combat.tick(&mut state);
    assert!(
        state.line[0].hp < hp_before,
        "the unit attacks once the stun expires"
    );
    assert!(
        state.army.units[0].ready > 0.0,
        "the attack spent the cooldown"
    );
}

#[test]
fn a_non_stunned_unit_is_unaffected() {
    let mut state = map_rule_state(Difficulty::Easy);
    state.army.units.clear();
    let mut unit = state.make_unit("h003");
    unit.ready = 0.0;
    state.army.add(unit).expect("army unit");
    state.line.push(LaneRow {
        hp: 1.0e12,
        armor: 0.0,
        speed: 0,
        position: 2176.0,
        boss_raw: None,
        a11s: 21,
        a9a1: 1,
        a04m: 0,
        a11y: Default::default(),
        max_hp: 0.0,
        regen: 0.0,
        sid: 0,
        ..Default::default()
    });
    let mut combat = RoundCombat::new(&mut state);
    let hp_before = state.line[0].hp;
    assert!(!state.army.units[0].stun.is_stunned(combat.t));
    combat.tick(&mut state);
    assert!(
        state.line[0].hp < hp_before,
        "an unstunned unit attacks on the first tick"
    );
}

fn map_rule_state(difficulty: Difficulty) -> EpisodeState {
    let mut config = EpisodeConfig::golden(500);
    // `golden()` replays the oracle's known deviations; these tests pin the map rule.
    config.oracle_compat = false;
    config.difficulty = difficulty;
    let mut state = EpisodeState::new(config);
    state.reset(500);
    state
}

#[test]
fn oracle_compat_keeps_the_oracles_32_second_clock() {
    let golden = EpisodeConfig::golden(500);
    assert!(golden.oracle_compat);
    assert_eq!(golden.round_seconds(1), 32, "ordr/rules.py:round_seconds");
    let map_config = EpisodeConfig::default();
    assert!(!map_config.oracle_compat);
    assert_eq!(map_config.round_seconds(1), 35, "integer Gv=35 :639");
    assert_eq!(map_config.round_seconds(49), 35);
    assert_eq!(map_config.round_seconds(50), 60, "boss round :15418");
    assert_eq!(map_config.round_seconds(51), 32, "set Gv=32 :19881");
}

#[test]
fn boss_surviving_its_round_ends_the_run() {
    // `Vfo` :31503-:31515: a boss round that ends with `Ct != 0` eliminates the player.
    let mut state = map_rule_state(Difficulty::Easy);
    state.round = 10;
    let mut combat = RoundCombat::new(&mut state);
    let boss = combat.boss_raw.clone().expect("round 10 is a boss round");
    state.line.push(LaneRow {
        hp: 1.0,
        armor: 0.0,
        speed: 1,
        position: 0.0,
        boss_raw: Some(boss),
        a11s: 21,
        a9a1: 1,
        a04m: 0,
        a11y: Default::default(),
        max_hp: 0.0,
        regen: 0.0,
        sid: 0,
        ..Default::default()
    });
    combat.loop_done = true;
    combat.finish(&mut state);
    assert!(combat.boss_timeout);
    assert!(state.lost, "a live boss at round end is a defeat");

    // Killing it (`Ct` back to 0, :74252) leaves the run alive.
    let mut state = map_rule_state(Difficulty::Easy);
    state.round = 10;
    let mut combat = RoundCombat::new(&mut state);
    assert!(combat.boss_raw.is_some());
    combat.loop_done = true;
    combat.finish(&mut state);
    assert!(!combat.boss_timeout);
    assert!(!state.lost);
}

#[test]
fn round_35_deadline_eliminates_hard_and_up_only() {
    // `o0o` `ffo==35` (:62253-:62302), thresholds :62255/:62267/:62279/:62291.
    for (difficulty, threshold) in [
        (Difficulty::Hard, 9),
        (Difficulty::Hell, 11),
        (Difficulty::God, 12),
        (Difficulty::Nightmare, 13),
    ] {
        let mut state = map_rule_state(difficulty);
        state.config.story_track = "cited-route".to_owned();
        state.round = 35;
        state.story_rv = threshold;
        advance_end(&mut state);
        assert!(state.lost, "{difficulty:?}: rv<= {threshold} at round 35");

        let mut state = map_rule_state(difficulty);
        state.config.story_track = "cited-route".to_owned();
        state.round = 35;
        state.story_rv = threshold + 1;
        advance_end(&mut state);
        assert!(
            !state.lost,
            "{difficulty:?}: rv above the threshold survives"
        );
    }
    // Easy and normal have no branch at all.
    for difficulty in [Difficulty::Easy, Difficulty::Normal] {
        let mut state = map_rule_state(difficulty);
        state.config.story_track = "cited-route".to_owned();
        state.round = 35;
        advance_end(&mut state);
        assert!(!state.lost, "{difficulty:?} has no round-35 branch");
    }
    // With the story off the deadline is inert (no stage can ever be cleared).
    let mut state = map_rule_state(Difficulty::Nightmare);
    state.round = 35;
    advance_end(&mut state);
    assert!(!state.lost, "story off: the deadline cannot fire");
}

#[test]
fn round_50_zeroes_the_credits_on_hard_and_up() {
    // `M0o` :19844-:19859 / `yk` :84045: at end of Dk==50 (`played == 50`) and `gp` (Lp>=3) `set wp[u0o]=0`.
    let mut pre = map_rule_state(Difficulty::Hard);
    pre.round = 49;
    pre.deaths = 20;
    advance_end(&mut pre);
    assert_eq!(pre.round, 50);
    assert_eq!(pre.deaths, 20, "entering round 50 must not fire M0o early");
    for difficulty in [
        Difficulty::Hard,
        Difficulty::Hell,
        Difficulty::God,
        Difficulty::Nightmare,
    ] {
        let mut state = map_rule_state(difficulty);
        state.round = 50;
        state.deaths = 20;
        advance_end(&mut state);
        assert_eq!(state.round, 51);
        assert_eq!(state.deaths, 0, "{difficulty:?}: 신세계 zeroes the credits at end of R50");
    }
    for difficulty in [Difficulty::Easy, Difficulty::Normal] {
        let mut state = map_rule_state(difficulty);
        state.round = 50;
        state.deaths = 20;
        advance_end(&mut state);
        assert_eq!(state.deaths, 20, "{difficulty:?}: `gp` is false");
    }
}

#[test]
fn deaths_suffered_counts_spent_credits_across_the_reset() {
    let mut state = map_rule_state(Difficulty::Hard);
    state.deaths_lost = 0;
    state.round = 50;
    state.deaths = 20;
    advance_end(&mut state);
    assert_eq!(state.deaths, 0);
    assert_eq!(state.deaths_suffered(), 0, "a reset is not a death");
    state.deaths_lost = 4;
    assert_eq!(state.deaths_suffered(), 4);
    assert_eq!(state.deaths_remaining(), 0);
}

#[test]
fn cumulative_clear_count_grants_r5t_at_round_10_and_u5t_at_round_31() {
    // Compare `clear_count == 300` directly against `clear_count == 0` so regular per-round
    // `income()` wisps (+2/round) cancel out and the exact `r5t` / `u5t` deltas are pinned.
    let mut base = EpisodeState::new(EpisodeConfig {
        difficulty: Difficulty::Hard,
        clear_count: 0,
        ..EpisodeConfig::default()
    });
    let mut full = EpisodeState::new(EpisodeConfig {
        difficulty: Difficulty::Hard,
        clear_count: 300,
        ..EpisodeConfig::default()
    });

    base.round = 9;
    full.round = 9;
    advance_end(&mut base);
    advance_end(&mut full);
    assert_eq!(base.round, 10);
    assert_eq!(full.round, 10);
    assert_eq!(full.traits, base.traits + 3, "r5t: +3 trait points at >=25 clears");
    assert_eq!(full.held_wisps, base.held_wisps + 1, "r5t: +1 e0IX wisp at >=10 clears");
    assert_eq!(full.lumber, base.lumber + 1, "r5t: +1 lumber at >=20 clears");

    base.round = 30;
    full.round = 30;
    let base_before_31 = base.held_wisps;
    let full_before_31 = full.held_wisps;
    advance_end(&mut base);
    advance_end(&mut full);
    assert_eq!(base.round, 31);
    assert_eq!(full.round, 31);
    let base_gain_31 = base.held_wisps - base_before_31;
    let full_gain_31 = full.held_wisps - full_before_31;
    assert_eq!(full_gain_31, base_gain_31 + 3, "u5t: +3 e0IX wisps at >=40 clears");
}

/// One lane body at `position`, one army unit, autonomous profile: the shape every aura test
/// below needs. `item_as` is zero so the only attack-speed term is the aura sum.
fn aura_state(unit_raw: &str) -> EpisodeState {
    let mut state = map_rule_state(Difficulty::Easy);
    // `map_rule_state` keeps Golden's `compat` profile; the aura consumers are autonomous-only.
    state.config.profile = "autonomous".to_owned();
    state.army.units.clear();
    let mut unit = state.make_unit(unit_raw);
    unit.ready = 0.0;
    state.army.add(unit).expect("army unit");
    state
}

fn lane_at(state: &mut EpisodeState, position: f64) {
    state.line.push(LaneRow {
        hp: 1.0e12,
        armor: 0.0,
        speed: 0,
        position,
        boss_raw: None,
        a11s: 21,
        a9a1: 1,
        a04m: 0,
        a11y: Default::default(),
        max_hp: 0.0,
        regen: 0.0,
        sid: 0,
        ..Default::default()
    });
}

/// FOUNDATION checkpoint 15: `h013`'s map handler `S2o` (:27158-:27170) runs through the
/// interpreted script on every lane attack: `Mto(1,100)<=20` on the shared `OI` stream, then
/// `aVo(...,500.,...,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)`. Spells against the lane
/// defence, armour ignored (universal), and no fixed `SKILL_ROWS` proc on top.
#[test]
fn a_ported_map_handler_damages_the_lane_through_the_interpreted_script() {
    use crate::misc::AttackKind;
    use crate::spell::Body;
    let map = MapData::global().expect("map");
    let mut state = aura_state("h013");
    lane_at(&mut state, 2176.0);
    state.line[0].armor = 40.0;
    state.shared = SharedOi::new(12_345);
    let mut replay = SharedOi::new(12_345);
    let mut combat = RoundCombat::new(&mut state);
    let lane_raw = map.round_unit(combat.r).expect("round unit");
    let bonus = map.misc.damage_bonus(AttackKind::Spells, map.defense_kind(&lane_raw).expect("defence"));
    let mut fired = 0;
    for _ in 0..200 {
        let mut hits = BTreeMap::new();
        assert!(combat.spell_on_attack(&mut state, 0, Body::Lane(0), &mut hits, 0.0));
        let expect = replay.mto(1, 100) <= 20;
        if expect {
            // `aVo` (:4479) draws once more: `yto(1.,1.)` (:4470) steps `OI` for its factor.
            replay.step();
        }
        match hits.get(&0) {
            Some(amount) => {
                assert!(expect, "a hit without the map's roll");
                assert!((amount - 500.0 * bonus).abs() < 1e-6, "{amount} vs 500 x {bonus}");
                fired += 1;
            }
            None => assert!(!expect, "the map's roll fired but no hit landed"),
        }
    }
    assert_eq!(state.shared, replay, "the handler draws exactly once per attack");
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
    assert_eq!(state.spell_dispatches, 200);
    assert_eq!(state.procs, fired);
    assert!(fired > 20 && fired < 70, "{fired}");
}

/// FOUNDATION checkpoint 16: every dispatched handler runs from `RoundCombat::tick` on a lane
/// for 60 s of game time without a runtime fault, and the handlers that start timers or
/// delay their damage have them fire on the game clock inside the tick.
#[test]
fn dispatched_handlers_run_their_timers_through_the_lane_tick() {
    let mut with_timers = Vec::new();
    let mut with_buffs: Vec<(&str, String)> = Vec::new();
    let mut residual: std::collections::BTreeMap<(String, String), u64> = std::collections::BTreeMap::new();
    for unit in crate::spell::SAMPLED_CLEAN {
        let mut state = aura_state(unit);
        lane_at(&mut state, 2176.0);
        state.shared = SharedOi::new(4_321);
        let mut combat = RoundCombat::new(&mut state);
        for _ in 0..600 {
            if state.line.is_empty() {
                lane_at(&mut state, 2176.0);
            }
            combat.tick(&mut state);
        }
        for (native, count) in &state.spell_rollbacks {
            *residual.entry((unit.to_owned(), native.clone())).or_insert(0) += count;
        }
        assert!(state.spell_errors.is_empty(), "{unit}: {:?}", state.spell_errors);
        // FOUNDATION 2026-11-17: `h07G` used to be the one handler that never reached its own
        // dispatch on this lane - its type left `ua1r` to `hrif` and the compat policy read that
        // as a 0 range, so it could not attack the row at 2176. The parent-chain policy the
        // autonomous profile runs now gives every one of the 213 handlers its row's real range,
        // so each of them attacks and dispatches here.
        assert!(state.spell_dispatches > 0, "{unit}: no dispatch on the lane");
        if state.spell_timer_fires > 0 {
            with_timers.push(unit);
        }
        if !state.spell_buffs.is_empty() {
            let kinds: BTreeSet<String> = state.spell_buffs.values().flat_map(|m| m.iter().map(|(id, b)| format!("{}:{:?}", crate::spell::rawcode(*id), b.kind))).collect();
            with_buffs.push((unit, kinds.into_iter().collect::<Vec<_>>().join(",")));
        }
    }
    // FOUNDATION checkpoint 30: the dispatched set is a 400-dispatch *sample* (two targets, four
    // mana configurations, 30 s of timers each); the 600-tick run here reaches deeper into one
    // machine than the sample does. Every rollback is recorded
    // (`EpisodeState::spell_rollbacks`), never silently dropped, and which ones remain is pinned
    // exactly - so a new one cannot appear unnoticed. `h0A1` (`Wmt` :32380) is the one: it writes
    // `A04Q` on a body that is not the stage (the row is the stage's damage-taken ability: on
    // another body it is only a marker level, and the port refuses it there) and gives a dummy an
    // `A141` base the port does not model.
    // FOUNDATION checkpoint 31: `A141` is an `AOae` row, so a dummy may now carry it and
    // `h0A1`'s timer no longer rolls back there; the write it still cannot make is `A04Q` on a
    // body that is not the stage (a row whose `Def5` this batch did not take up), 44 of the
    // 600 ticks instead of 56.
    // FOUNDATION checkpoint 37: `h0A1`'s 44 `A04Q` rollbacks are gone - the row is admitted on a
    // world body now and its `Def5` is a term of the lane's damage. The 600-tick run reaches two
    // different ones instead: `h0AD` (`pko` :64648), whose machine gets through its `A04O` write
    // to `IssueTargetOrder(Mo,"innerfire",u)` (`:12079`) on an `Ainf` row the port refuses at the
    // order, and `h0CB` (`vFo` :73681), whose dash machine ends by killing the body it moved.
    // FOUNDATION checkpoint 49: `h0CB`'s 290 `KillUnit of an army body` rollbacks are gone - the
    // kill is the unit's death now (`Caps::army_kill`), so that machine runs to its end and the
    // surviving rollback list is the four below.
    // FOUNDATION checkpoint 40: the wave's damage is modelled, so two machines that used to stop on
    // `carrionswarm damage` now reach the cast's own range check on this lane - `h01J` (`JEt`
    // :16795) 75 and `h023` (`mko` :61087) 109 of the 600 ticks. The distance is the port's own
    // presentation: a body stands at its lane station while the row it attacks is drawn at
    // `pos_at(row.position)`, which can be farther apart than the `AUcs` cast's 1700 units.
    // FOUNDATION checkpoint 45: `h01R` (`IEo` :15868) joins the dispatched set, so its own machine
    // now runs on this lane and 86 of the 600 ticks find the `AOcl` cast's 1600 units short of the
    // row - the same presentation gap the two `carrionswarm` entries record.
    let expected: std::collections::BTreeMap<(String, String), u64> = [
        (("h0AD".to_owned(), "IssueTargetOrder innerfire on an ability the port does not model".to_owned()), 45),
        (("h01J".to_owned(), "carrionswarm out of range".to_owned()), 75),
        (("h023".to_owned(), "carrionswarm out of range".to_owned()), 109),
        (("h01R".to_owned(), "chainlightning out of range".to_owned()), 86),
        // FOUNDATION checkpoint 55: four machines now run past the walls they used to stop on and
        // reach their own cast's range check on this lane - `H099`/`H0C9` (`gmo` :53242) 145 each,
        // whose `A0ST` cluster rockets is aimed at a point farther than the row's 1,500 `aran`, and
        // `h00Q`/`h024` 28/56, whose `A086`/`A03O` forked wave is aimed at a body farther than
        // 1,750. It is the same presentation gap the `carrionswarm` and `chainlightning` entries
        // record: a body stands at its lane station while the row it attacks is drawn at
        // `pos_at(row.position)`.
        (("H099".to_owned(), "clusterrockets out of range".to_owned()), 145),
        (("H0C9".to_owned(), "clusterrockets out of range".to_owned()), 145),
        // Running `yaF` (`:78381`, the `0.0s` YDWE init timer scheduled by `pfF` `:86498` that
        // appends the `yBF` frame-pop epilogue to all 358 YDWE triggers) pops `as` back to `0`
        // after each trigger body, so `h00Q`'s overlapping procs allocate independent instances
        // (`39` range checks vs `28` when `as` stayed stuck) and `h0A2`'s YDWE instance completes
        // cleanly without re-entering a stale frame (`0` `timer:SetUnitX` rollbacks).
        (("h00Q".to_owned(), "forkedlightning out of range".to_owned()), 39),
        (("h024".to_owned(), "forkedlightning out of range".to_owned()), 56),
    ]
    .into_iter()
    .collect();
    assert_eq!(residual, expected, "every dispatched handler's remaining rollbacks, pinned");
    // `h01T`/`h033`/`h071`/`h09K`/`h09L` start timers or delay point damage; checkpoint 17
    // adds `h0CF`; checkpoint 18 (hero pools, sound presentation, `GetLocalPlayer`, start
    // locations) adds `H08W`, `h03J`, `h05S`, `h05V`; checkpoint 22 (unit events, body state,
    // `umvs`) dispatches 19 more handlers and the ones that run a timer on this lane are
    // `h01Y`, `h02Q`, `h02T`, `h02X`, `h02Y`, `h03S`, `h043`, `h04U`, `h077`, `h07I`, `h07R`,
    // `h08I`, `h0BI`, `h0BQ`, `h0C8`, `h0CP`; checkpoint 23 (the trigger object, ownership) adds
    // `H0BV`, `h09Q` and `h0CM`. Checkpoint 28 adds the two handlers the `MathRound` tie
    // finishes - `H05N` and `H0A5`, one `lWF` :58764 body - which dispatch on this lane and
    // start their own timers. Checkpoint 29 adds `h012`, `h058`, `h07Z` (their only stop was a
    // body's `BlzPauseUnitEx`, now accepted), `h07J` (an `A11S` level write) and `h0BF`.
    // 78 of the 148 dispatch and start a timer on this lane (FOUNDATION checkpoint 30: the
    // inferno and level-row handlers are most of the 41 new ones); checkpoint 31 adds the five
    // it finishes - `h02E` (the `stop` order), `h03B` and `h09M`/`h0CE` (an `AOae` aura row) and
    // `h03Z` - of which four start a timer here, for 82 of the 153. Checkpoint 32 adds the five
    // of its thirteen that reach a timer on this lane - `H095` (`Eht` :10670, the flying dummy's
    // 60-unit test) and the hero-bonus readers `H09A`/`H0AY`, `H09D`, `H09E` and `H0AE`, plus
    // `h05I`/`h0A6`/`h0BC` from the `e01J` creation - for 91 of the 166. Checkpoint 33 adds
    // `h0AC` (its `SetPlayerState` reward runs on a timer), for 92 of the 168. Checkpoint 34
    // adds the nine it finishes - `H08J`/`H0B5` (the stat-free `e0EB` kit), `H0B2`/`H0B3` (the
    // parent `spd` row behind `GetUnitMoveSpeed`), `H0B4` (the stat-free `e0N6`/`e0N0` kits),
    // `H0BL`/`H0BO` (the null charge of the `on` counter), `h04F` (the stat-free `e0HQ` kit)
    // and `h04Q` (the null charge of the `st` counter) - and every one of the nine starts a
    // timer on this lane, for 101 of the 177. Checkpoint 35 adds the two the `AHtb`
    // `thunderbolt` cast finishes - `h01X` and `h02F`, each ordering an `e01J`/`e01T` dummy's
    // bolt at the row - and both start a timer, for 103 of the 179. Checkpoint 36 adds the three
    // of its four that start a timer here - `H08X` (a body's `SetUnitFacingTimed`), `h09R` and
    // `h0CJ` (the null-location creation; `H09C`, the same native's other site, runs no timer on
    // this lane) - for 106 of the 183. Checkpoint 37 adds nine: `h057` (the bone-look pair),
    // `h05E`/`h07M`/`h0AD`/`h0BW` (the `A04Q`/`A04O` writes), `h09N`/`h09W`/`h0A2` (a body's
    // move) and `h0CB` (the move and then the immediate turn), for 115 of the 194; `h031` and
    // `h03X`, the other two the `A04Q` write finishes, run no timer on this lane. Checkpoint 38
    // adds the three of its six that start a timer here - `H092`/`H094` (the buff count) and
    // `h0CI` (the `A0H9` armour-aura write) - for 118 of the 200; `h03N` (the `A0GN` write),
    // `h09O` (the text tags) and `H0AA` (`UNIT_TYPE_SAPPER`) run no timer on this lane.
    // Checkpoint 40 adds the two of its five that start a timer here - `h02M` (`sLt` :69630) and
    // `h03R` (`OJF` :22481), the bolts whose damage now lands - for 120 of the 213; `h04C` (a
    // firebolt) and the two wave handlers run no timer on this lane, and `h01J`/`h023` dispatch but
    // roll back on the cast's range (see the rollback pin above).
    // FOUNDATION checkpoint 45 adds the two of its nine that start a timer here - `h08O` (`cro`
    // :38429, whose fanofknives comes from a timer) and `h0AI` (`pSo` :64254, the acid machine) -
    // for 122 of the 224; `h00T`/`h022`/`h03E`/`h036`/`h06X`/`h0AH`/`h01R` run no timer on this
    // lane, and `h01R` dispatchs but rolls back on its cast's range (the pin above).
    // FOUNDATION checkpoint 47 adds the two of its three that start a timer here - `h037` (`VNF`
    // :31071, whose bash dummy `QWF` :25114 builds on a timer) and `h083` (`n7o` :61326, the
    // helper unit's `A10X` sleep) - for 124 of the 227; `h014` (`XMt` :33030, the `A08O` carrier)
    // runs no timer on this lane.
    // FOUNDATION checkpoint 48 adds the one of its two that starts a timer here - `h0C2` (`nLF`
    // :61694, the machine whose timer reads `BlzGetUnitArmor`) - for 125 of the 229; `h027` (`AWF`
    // :5973, the self-destruct) lands its blast inside the attack and runs no timer on this lane.
    // FOUNDATION checkpoint 53 adds the one type whose timers now run from a **script dummy's**
    // swing rather than from its own attack: `h05A` (`put` :65051) leaves an armed dummy swinging at
    // the row, and that swing fires the dummy type's own on-attack handler
    // (`Caps::dummy_on_attack`), whose machine starts a timer - for 135 of the 259.
    // Checkpoint 56 removes `h05A` from this list, and the reason is the family's own truth moving:
    // `put` (:65055) builds `h076`s and orders them at the row, and `h076`'s own handler `fvo`
    // (:52177) blasts `UnitDamagePointLoc(Hvo,0.,500.,qvo,100000.,...)` around the body it struck -
    // a point damage with no ally filter, so the sample's own army body (176 units from the row)
    // takes it. With an army pool (`dropped_army_hits` closed) that 100,000 kills the 100-hp body,
    // the attacker disappears, and the machine has nothing left to swing with inside the run.
    // Measured, not dropped: the handler still dispatches (`spell_dispatches > 0` above) and the
    // kill is the map's own friendly fire.
    // FOUNDATION checkpoint 52 adds the nine of its twelve that start a timer here - `H08B`/`H08V`
    // (the zero-damage blizzard), `H090`/`h02U`/`h021` (the lane row's own position write), `H096`/
    // `H0BN` (the purge), `H0CO` (the `h0CP` armed dummy) and `h04B` (the marching dummy) - for 134
    // of the 259; `h02V`, `h03C` and `h04J` land their purge inside the attack and run no timer on
    // this lane.
    assert_eq!(
        with_timers,
        [
            "H05N", "H08B", "H08E", "H08J", "H08U", "H08V", "H08W", "H08X", "H08Y", "H090", "H092", "H093", "H094", "H095", "H096", "H097", "H098", "H099", "H09A", "H09B", "H09D", "H09E", "H09F",
            "H09G", "H09H", "H09I", "H0A5", "H0AE", "H0AY", "H0B1", "H0B2", "H0B3", "H0B4", "H0B5", "H0BD", "H0BE", "H0BK", "H0BL", "H0BN", "H0BO", "H0BT", "H0BV", "H0BX", "H0BY", "H0BZ",
            "H0C0", "H0C1", "H0C9", "H0CO", "h012", "h01Q", "h01T", "h01X", "h01Y", "h021", "h02E", "h02F", "h02M", "h02N", "h02Q", "h02S", "h02T", "h02U", "h02X", "h02Y", "h02Z", "h032",
            "h033", "h037", "h03B", "h03G", "h03J", "h03R", "h03S", "h03V", "h040", "h043", "h046", "h048", "h049", "h04A", "h04B", "h04C", "h04D", "h04E", "h04F", "h04G", "h04I", "h04P", "h04Q", "h04U",
            "h057", "h058", "h059", "h05A", "h05C", "h05D", "h05E", "h05F", "h05I", "h05S", "h05V", "h067", "h06A", "h06V", "h071", "h077", "h07I", "h07J", "h07M", "h07R", "h07Z", "h081", "h083",
            "h084", "h087", "h088", "h08F", "h08I", "h08M", "h08O", "h08P", "h08Q", "h08R", "h09J", "h09K", "h09L", "h09M", "h09N", "h09O", "h09Q", "h09R", "h09U", "h09V", "h09W", "h09X", "h09Y", "h0A0", "h0A1", "h0A2", "h0A3",
            "h0A6", "h0AC", "h0AD", "h0AF", "h0AI", "h0AV", "h0B7", "h0BC", "h0BF", "h0BI", "h0BM", "h0BQ", "h0BW", "h0C2", "h0C8", "h0CB", "h0CC", "h0CD", "h0CE", "h0CF", "h0CI", "h0CJ",
            "h0CK", "h0CM", "h0CP",
        ]
    );
    // Dummy casts on this lane: `h02G` (`nmF` :62035) `A0F1` bloodlust on the attacker;
    // `h02O` (`kEt` :56457) and `h02S` have an `e03V`-style kit dummy bolt the row (`Awfb`,
    // no `abuf`: an unnamed stun).
    let stun = "\0\0\0\0:Stun".to_owned();
    // Checkpoint 18: `h05G` and `h072` reach their `h04V` (`hhou`, attacks off) dummies: an
    // unnamed `Awfb` stun and an `Aslo` slow. Checkpoint 22 adds `h07I` (`B05S` bloodlust) and
    // `h08I` (`B06O` frost armor, `Ufa2` 0 armour - the map's row carries no armour term).
    // Checkpoint 25 adds `H0CL` (`wLo` :74791) and `h00U` (`vmo` :74266): both cast bloodlust by
    // id (`IssueTargetOrderById(dummy,OrderId("bloodlust"),target)`), which the order-id arms
    // only decode once the script's own literals are in the table. `H0CL`'s row carries
    // `Blo1` 0 (a bloodlust whose only content is the buff) and `h00U`'s 3.6. Checkpoint 28 adds
    // `H05N`/`H0A5` (`lWF` :58764), the two the `MathRound` tie finishes: they reach an `Awfb`
    // row with no `abuf`, i.e. the unnamed stun the port already models. Checkpoint 31 adds the
    // five it finishes: `h02E` (`Mjo` :20743) reaches an unnamed stun, `h03Z` (`tht` :70912) the
    // same, `h03B` (`CBt` :7739) a `Bslo` slow beside its `A06N` aura, and `h09M` (`t1o`
    // :70129) / `h0CE` (`F1o` :11114) a `B07E` frost armour beside `A109`, for 60 of the 153.
    // Checkpoint 32 adds nine: `H09A`/`H0AY`/`H09D`/`H09E` reach a `Bslo` slow (the two `XOo`
    // bodies 0.5, `vat`/`Qat` 2.5), `H095` an unnamed stun, `h03Y`/`h076` an unnamed stun,
    // `h05I` a `Bslo` slow and `h0BC` an unnamed stun, for 69 of the 166. Checkpoint 33 adds
    // `H08Z`, whose dummy's `A0UE` `AHtb` row is ordered at a body for an unnamed stun, for 70
    // of the 168; `h0AC`'s own reward is beside it, a `B02X` bloodlust. Checkpoint 34 adds
    // nine: `H08J`/`H0B3`/`H0B4`/`H0B5` reach an unnamed stun, `H0B2` the same beside a `B08I`
    // frost armour, `H0BL`/`H0BO` a `Bslo` slow (0.25), `h04F` the unnamed stun beside a `B08G`
    // frost armour, and `h04Q` a `B05Y` bloodlust (1.75) - for 80 of the 177. Checkpoint 35 adds
    // `h01X` and `h02F`: each reaches the unnamed stun its `AHtb` bolt lands on the row, for 82
    // of the 179. Checkpoint 36 adds `h0CJ`, whose `S8o` body - once the null-location creation
    // stops rolling it back - casts its `B09B` frost armour on the row, for 83 of the 183.
    // Checkpoint 37 adds eight: `h031`/`h07M`/`h09W`/`h0A2`/`h0AD`/`h0BW` reach an unnamed stun,
    // `h03X` a `Bslo` slow (0.3) and `h057` an unnamed stun beside a `B03P` frost armour, for 91
    // of the 194 (`h09N`, `h05E` and `h0CB` land no buff on this lane). Checkpoint 38 adds three
    // more - `H092` (a stun plus its own `B042` frost armour and `Bslo` slow), `H094` and `h0CI`
    // (unnamed stuns) - for 94 of the 200. Checkpoint 40 adds three: `h02M` and `h03R` reach the
    // unnamed stun their `AHtb` bolt lands now that the bolt's damage is modelled, and `h04C` a
    // `B064` bloodlust (0.45) from the machine's own `Ablo` cast - for 97 of the 213. Checkpoint 44
    // adds `H09F` and `H0BT`, each reaching the unnamed stun the `A0VF`/`Y4o` machine lands on the
    // row once its armed dummy is admitted and ordered - for 99 of the 215. Checkpoint 45 adds five:
    // `h036` (a `B06Z` damage-dealt fraction, the map's own `A075` roar row), `h06X` (a `Bfae` -50
    // armour cut), `h08O` (an unnamed stun from its own machine beside the fan of knives), and
    // `h0AH`/`h0AI` (a `B06Y` -20 armour cut from the acid cast) - for 104 of the 224.
    // FOUNDATION checkpoint 47 adds `h083`, whose `A10X` sleep lands on the body it names, for
    // 105 of the 227: the row's own `Usl1` is the stun and the port keeps it as its own kind.
    // FOUNDATION checkpoint 48 adds `h0C2`, whose machine casts a `B07I` frost armour and a `B08N`
    // bloodlust on the row once its timer's armour read is answered, for 106 of the 229.
    // FOUNDATION checkpoint 50 adds ten: seven unnamed `A0VF`-style stuns from the dummy machines
    // (`h039`, `h042`, `h067`, `h0A8`, `h0AF`, `h084` and `h049`, whose `B038` frost armour rides
    // beside it), `h05A` a `B071` -33% damage-dealt fraction from its `A0NM` bash machine, `h08M` a
    // `Bslo` 0.3 slow and `h0CC` a `B078` frost armour with a 0.5 slow - for 116 of the 247.
    // `h01Z` lands nothing on this lane: its `e01C` only carries the self-fired volley.
    // FOUNDATION checkpoint 52 adds ten: `H08B`/`H08V` a `B031` frost armour from their zero-damage
    // blizzard's own machine, `H090`/`h02U`/`h04B` an unnamed stun, and the purge's five casts the
    // row's own `Bprg` movement hold (`H096`/`H0BN` beside a `Bslo` slow, `h02V`, `h03C` and
    // `h04J`) - for 126 of the 259.
    assert_eq!(
        with_buffs,
        [
            ("H05N", stun.clone()),
            ("H08B", "B031:FrostArmor { armor: 0.0 }".to_owned()),
            ("H08E", stun.clone()),
            ("H08J", stun.clone()),
            ("H08U", "\0\0\0\0:Stun,B03N:FrostArmor { armor: 0.0 }".to_owned()),
            ("H08V", "B031:FrostArmor { armor: 0.0 }".to_owned()),
            ("H08Z", stun.clone()),
            ("H090", "\0\0\0\0:Stun,Bslo:Slow { move_speed: 0.75, attack_speed: 0.0 }".to_owned()),
            ("H092", "\0\0\0\0:Stun,B042:FrostArmor { armor: 0.0 },Bslo:Slow { move_speed: 0.3, attack_speed: 0.0 }".to_owned()),
            ("H094", stun.clone()),
            ("H095", stun.clone()),
            ("H096", "Bprg:Purge { initial: 0.8333333, pause: 1.25 },Bslo:Slow { move_speed: 0.4, attack_speed: 0.0 }".to_owned()),
            ("H097", stun.clone()),
            ("H098", stun.clone()),
            ("H099", stun.clone()),
            ("H09A", "Bslo:Slow { move_speed: 0.5, attack_speed: 0.0 }".to_owned()),
            ("H09D", "Bslo:Slow { move_speed: 2.5, attack_speed: 0.0 }".to_owned()),
            ("H09E", "Bslo:Slow { move_speed: 2.5, attack_speed: 0.0 }".to_owned()),
            ("H09F", stun.clone()),
            ("H09G", "Bslo:Slow { move_speed: 0.5, attack_speed: 0.0 }".to_owned()),
            ("H09H", "Bslo:Slow { move_speed: 0.5, attack_speed: 0.0 }".to_owned()),
            ("H09I", "B03W:Bloodlust { attack_speed: 1.0 }".to_owned()),
            ("H0A5", stun.clone()),
            ("H0AM", stun.clone()),
            ("H0AY", "Bslo:Slow { move_speed: 0.5, attack_speed: 0.0 }".to_owned()),
            ("H0B1", stun.clone()),
            ("H0B2", "\0\0\0\0:Stun,B08I:FrostArmor { armor: 0.0 }".to_owned()),
            ("H0B3", stun.clone()),
            ("H0B4", stun.clone()),
            ("H0B5", stun.clone()),
            ("H0BD", "\0\0\0\0:Stun,B06N:Bloodlust { attack_speed: 5.0 }".to_owned()),
            ("H0BE", "\0\0\0\0:Stun,B06N:Bloodlust { attack_speed: 5.0 }".to_owned()),
            ("H0BK", "\0\0\0\0:Stun,B06C:Bloodlust { attack_speed: -2.25 }".to_owned()),
            ("H0BL", "Bslo:Slow { move_speed: 0.25, attack_speed: 0.0 }".to_owned()),
            ("H0BN", "Bprg:Purge { initial: 0.8333333, pause: 1.25 },Bslo:Slow { move_speed: 0.4, attack_speed: 0.0 }".to_owned()),
            ("H0BO", "Bslo:Slow { move_speed: 0.25, attack_speed: 0.0 }".to_owned()),
            ("H0BT", stun.clone()),
            ("H0BX", "\0\0\0\0:Stun,B06G:FrostArmor { armor: 0.0 }".to_owned()),
            ("H0BY", "\0\0\0\0:Stun,B06G:FrostArmor { armor: 0.0 }".to_owned()),
            ("H0BZ", "\0\0\0\0:Stun,B06N:Bloodlust { attack_speed: 5.0 }".to_owned()),
            ("H0C0", "\0\0\0\0:Stun,B06N:Bloodlust { attack_speed: 5.0 }".to_owned()),
            ("H0C1", "\0\0\0\0:Stun,B03N:FrostArmor { armor: 0.0 }".to_owned()),
            ("H0C9", stun.clone()),
            ("H0CL", "B09H:Bloodlust { attack_speed: 0.0 }".to_owned()),
            ("h00U", "B00F:Bloodlust { attack_speed: 3.6 }".to_owned()),
            ("h01Q", stun.clone()),
            ("h01V", stun.clone()),
            ("h01X", stun.clone()),
            ("h02A", stun.clone()),
            ("h02B", stun.clone()),
            ("h02C", stun.clone()),
            ("h02E", stun.clone()),
            ("h02F", stun.clone()),
            ("h02G", "B02H:Bloodlust { attack_speed: 4.0 }".to_owned()),
            ("h02M", stun.clone()),
            ("h02N", "B01N:FrostArmor { armor: 0.0 },B01O:Bloodlust { attack_speed: 0.35 }".to_owned()),
            ("h02O", stun.clone()),
            ("h02S", stun.clone()),
            ("h02U", stun.clone()),
            ("h02V", "Bprg:Purge { initial: 0.8333333, pause: 0.5 }".to_owned()),
            ("h02W", stun.clone()),
            ("h02Z", stun.clone()),
            ("h030", stun.clone()),
            ("h031", stun.clone()),
            ("h032", "B01A:Bloodlust { attack_speed: 0.45 }".to_owned()),
            ("h035", stun.clone()),
            ("h036", "B06Z:Damage { fraction: 0.3 }".to_owned()),
            ("h039", stun.clone()),
            ("h03B", "\0\0\0\0:Stun,Bslo:Slow { move_speed: 0.25, attack_speed: 0.0 }".to_owned()),
            ("h03C", "Bprg:Purge { initial: 0.8, pause: 0.3 }".to_owned()),
            ("h03G", "B00M:FrostArmor { armor: 0.0 }".to_owned()),
            ("h03L", stun.clone()),
            ("h03O", stun.clone()),
            ("h03R", stun.clone()),
            ("h03V", stun.clone()),
            ("h03X", "Bslo:Slow { move_speed: 0.3, attack_speed: 0.0 }".to_owned()),
            ("h03Y", stun.clone()),
            ("h03Z", stun.clone()),
            ("h041", stun.clone()),
            ("h042", stun.clone()),
            ("h047", stun.clone()),
            ("h048", "B01S:FrostArmor { armor: 0.0 }".to_owned()),
            ("h049", "\0\0\0\0:Stun,B038:FrostArmor { armor: 0.0 }".to_owned()),
            ("h04A", "\0\0\0\0:Stun,Bslo:Slow { move_speed: 0.45, attack_speed: 0.0 }".to_owned()),
            ("h04B", stun.clone()),
            ("h04C", "B064:Bloodlust { attack_speed: 0.45 }".to_owned()),
            ("h04D", "\0\0\0\0:Stun,B03E:FrostArmor { armor: 0.0 }".to_owned()),
            ("h04F", "\0\0\0\0:Stun,B08G:FrostArmor { armor: 0.0 }".to_owned()),
            ("h04G", "B05O:Bloodlust { attack_speed: 0.0 }".to_owned()),
            ("h04J", "Bprg:Purge { initial: 0.8, pause: 0.5 }".to_owned()),
            ("h04P", "B08U:FrostArmor { armor: 0.0 }".to_owned()),
            ("h04Q", "B05Y:Bloodlust { attack_speed: 1.75 }".to_owned()),
            ("h057", "\0\0\0\0:Stun,B03P:FrostArmor { armor: 0.0 }".to_owned()),
            ("h059", "\0\0\0\0:Stun,B02Z:FrostArmor { armor: 0.0 }".to_owned()),
            // FOUNDATION checkpoint 53: `h05A`'s own buff is its `B071` damage mark; the leading
            // unnamed stun is the one a **script dummy it leaves swinging** lands - that swing's
            // on-attack handler is a `AHbh` bash row, and the port rolls it on the channel
            // (`Caps::dummy_on_attack`, `run_script_attackers`).
            ("h05A", "\0\0\0\0:Stun,B071:Damage { fraction: -0.33 }".to_owned()),
            ("h05B", stun.clone()),
            ("h05C", "\0\0\0\0:Stun,B04I:Bloodlust { attack_speed: -0.15 },Bslo:Slow { move_speed: 0.6, attack_speed: 0.0 }".to_owned()),
            ("h05F", stun.clone()),
            ("h05G", stun.clone()),
            ("h05I", "Bslo:Slow { move_speed: 0.6, attack_speed: 0.0 }".to_owned()),
            ("h067", stun.clone()),
            ("h06A", "\0\0\0\0:Stun,B07O:FrostArmor { armor: 0.0 }".to_owned()),
            ("h06H", stun.clone()),
            ("h06U", "\0\0\0\0:Stun,B077:Bloodlust { attack_speed: 4.0 }".to_owned()),
            ("h06V", stun.clone()),
            ("h06X", "Bfae:Armor { delta: -50.0 }".to_owned()),
            ("h072", "Bslo:Slow { move_speed: 0.7, attack_speed: 0.0 }".to_owned()),
            ("h076", stun.clone()),
            ("h07I", "B05S:Bloodlust { attack_speed: 4.0 }".to_owned()),
            ("h07M", stun.clone()),
            ("h083", "\0\0\0\0:Sleep".to_owned()),
            ("h084", stun.clone()),
            ("h08F", "B01S:FrostArmor { armor: 0.0 }".to_owned()),
            ("h08I", "B06O:FrostArmor { armor: 0.0 }".to_owned()),
            ("h08M", "Bslo:Slow { move_speed: 0.3, attack_speed: 0.0 }".to_owned()),
            ("h08O", stun.clone()),
            ("h09J", stun.clone()),
            ("h09M", "\0\0\0\0:Stun,B07E:FrostArmor { armor: 0.0 }".to_owned()),
            ("h09U", "\0\0\0\0:Stun,B04I:Bloodlust { attack_speed: -0.15 },Bslo:Slow { move_speed: 0.6, attack_speed: 0.0 }".to_owned()),
            ("h09W", stun.clone()),
            ("h09Y", "B01A:Bloodlust { attack_speed: 0.45 }".to_owned()),
            ("h0A1", "\0\0\0\0:Stun,B081:FrostArmor { armor: 0.0 },B08E:Bloodlust { attack_speed: 0.0 }".to_owned()),
            ("h0A2", stun.clone()),
            ("h0A3", "B07Z:FrostArmor { armor: 0.0 }".to_owned()),
            ("h0A8", stun.clone()),
            ("h0AC", "B02X:Bloodlust { attack_speed: 5.0 }".to_owned()),
            ("h0AD", stun.clone()),
            ("h0AF", stun.clone()),
            ("h0AH", "B06Y:Armor { delta: -20.0 }".to_owned()),
            ("h0AI", "B06Y:Armor { delta: -20.0 }".to_owned()),
            ("h0AV", "\0\0\0\0:Stun,Bslo:Slow { move_speed: 0.45, attack_speed: 0.0 }".to_owned()),
            ("h0BB", stun.clone()),
            ("h0BC", stun.clone()),
            ("h0BM", stun.clone()),
            ("h0BW", stun.clone()),
            ("h0C2", "B07I:FrostArmor { armor: 0.0 },B08N:Bloodlust { attack_speed: 2.5 }".to_owned()),
            ("h0CC", "B078:FrostArmor { armor: 0.0 },Bslo:Slow { move_speed: 0.5, attack_speed: 0.0 }".to_owned()),
            ("h0CD", "Bslo:Slow { move_speed: 0.5, attack_speed: 0.0 }".to_owned()),
            ("h0CE", "\0\0\0\0:Stun,B07E:FrostArmor { armor: 0.0 }".to_owned()),
            ("h0CI", stun.clone()),
            ("h0CJ", "B09B:FrostArmor { armor: 0.0 }".to_owned()),
        ]
    );
}

/// FOUNDATION checkpoint 27: a live `metamorphosis` form is what the layer sees of the body -
/// the form's own type id and its own `uabi` - for as long as the row's `ahdu` says. `A0ON`
/// swaps `H091` and `H0B6`, both of which carry the row itself.
#[test]
fn a_morph_presents_its_form_to_the_spell_layer() {
    use crate::spell::{body_key, type_id, Body, MorphForm};
    let mut state = aura_state("H091");
    lane_at(&mut state, 2176.0);
    let key = body_key(Body::Army(state.army.units[0].uid));
    state.spell_morphs.insert(key, MorphForm { type_id: type_id("H0B6"), back_to: type_id("H091"), until: Some(100.0) });
    let combat = RoundCombat::new(&mut state);
    let layer = state.map.spell_layer().expect("layer");
    let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 10.0);
    assert_eq!(units[0].type_id, type_id("H0B6"), "the form is the body's type");
    assert_eq!(units[0].abilities.get(&type_id("A0ON")), Some(&1), "the form's own uabi");
    assert_eq!(state.spell_morph_raw(key, "H091", 10.0), "H0B6");
    // Past the row's `ahdu` the body is its own type again, and the presentation follows.
    assert_eq!(state.spell_morph_raw(key, "H091", 100.0), "H091");
    let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 100.0);
    assert_eq!(units[0].type_id, type_id("H091"));
}

/// FOUNDATION checkpoint 37: the two episode-side numbers this checkpoint adds. An army body's
/// `SetUnitX`/`SetUnitY` moves its own station, so the next dispatch presents (and reads) it
/// where the script put it; a lane row's `A04N`/`A04O` ladder joins its armour and its `A04Q`
/// level scales a spells/magic hit by the same `Def5` column the stage body uses.
#[test]
fn a_moved_body_and_a_lane_rows_ladders_reach_the_episode() {
    use crate::spell::{body_key, lane_key, Effect, Body, A04N, A04O};
    let mut state = aura_state("h013");
    lane_at(&mut state, 2176.0);
    let mut combat = RoundCombat::new(&mut state);
    let layer = state.map.spell_layer().expect("layer");
    let uid = state.army.units[0].uid;
    let key = body_key(Body::Army(uid));
    // A move lands on the unit's own station, which is what `spell_world` presents.
    combat.spell_apply(
        &mut state,
        vec![Effect::Position { target: Body::Army(uid), key, x: -3100.0, y: 77.0 }],
        &mut BTreeMap::new(),
        10.0,
        "test",
        None,
    );
    assert_eq!(state.army.units[0].position, (-3100.0, 77.0));
    let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 10.0);
    assert_eq!((units[0].x, units[0].y), (-3100.0, 77.0), "the presentation follows the station");
    // A lane row's armour ladders: `A04N` -3 a level, `A04O` -70 at level 2.
    let lane = lane_key(0, state.line[0].sid);
    // `DAMAGE_TYPE_NORMAL` (4) is the one type armour reduces.
    let hit = || vec![Effect::Damage { target: Body::Lane(0), amount: 100000.0, attack: 0, damage: 4 }];
    let mut plain = BTreeMap::new();
    combat.spell_apply(&mut state, hit(), &mut plain, 10.0, "test", None);
    for (ability, level) in [(A04N, 2), (A04O, 2)] {
        combat.spell_apply(
            &mut state,
            vec![Effect::Level { target: Body::Lane(0), key: lane, ability, level }],
            &mut BTreeMap::new(),
            10.0,
            "test",
            None,
        );
    }
    let mut stacked = BTreeMap::new();
    combat.spell_apply(&mut state, hit(), &mut stacked, 10.0, "test", None);
    assert!(stacked[&0] > plain[&0], "-73 armour takes more: {:?} vs {:?}", plain, stacked);
    // `A04Q` at level 1 is `Def5` 0.75 for a spells hit (attack type 0) and `Def1` 1.0 for a
    // piercing one (attack type 2).
    let mut spell = BTreeMap::new();
    combat.spell_apply(&mut state, vec![Effect::Damage { target: Body::Lane(0), amount: 100000.0, attack: 0, damage: 0 }], &mut spell, 10.0, "test", None);
    let mut pierce = BTreeMap::new();
    combat.spell_apply(&mut state, vec![Effect::Damage { target: Body::Lane(0), amount: 100000.0, attack: 2, damage: 0 }], &mut pierce, 10.0, "test", None);
    combat.spell_apply(
        &mut state,
        vec![Effect::Level { target: Body::Lane(0), key: lane, ability: crate::spell::A04Q, level: 1 }],
        &mut BTreeMap::new(),
        10.0,
        "test",
        None,
    );
    let mut spell_q = BTreeMap::new();
    combat.spell_apply(&mut state, vec![Effect::Damage { target: Body::Lane(0), amount: 100000.0, attack: 0, damage: 0 }], &mut spell_q, 10.0, "test", None);
    let mut pierce_q = BTreeMap::new();
    combat.spell_apply(&mut state, vec![Effect::Damage { target: Body::Lane(0), amount: 100000.0, attack: 2, damage: 0 }], &mut pierce_q, 10.0, "test", None);
    assert!((spell_q[&0] - spell[&0] * 0.75).abs() < 1e-3, "Def5 0.75 at level 1: {:?} vs {:?}", spell, spell_q);
    assert_eq!(pierce_q[&0], pierce[&0], "Def1 is 1.0 at every level");
}

/// FOUNDATION checkpoint 31: the two numbers this checkpoint adds reach the episode. A body's
/// `berserk` buff raises the spell damage it takes (the `bsk3` term), and a script dummy's
/// `AOae` row is an area the lane walk reads at the dummy's own point for its timed life.
#[test]
fn a_berserk_buff_and_a_dummy_aura_are_read_by_the_episode() {
    use crate::spell::{lane_key, type_id, AuraSource, Body, Buff, BuffKind, Effect};
    let mut state = aura_state("h013");
    lane_at(&mut state, 2176.0);
    let mut combat = RoundCombat::new(&mut state);
    let key = lane_key(0, state.line[0].sid);
    let hit = || vec![Effect::Damage { target: Body::Lane(0), amount: 1000.0, attack: 0, damage: 0 }];
    let mut plain = BTreeMap::new();
    combat.spell_apply(&mut state, hit(), &mut plain, 10.0, "test", None);
    assert!(plain[&0] > 0.0, "a plain hit lands something to compare with");
    combat.spell_apply(
        &mut state,
        vec![Effect::Buff {
            target: Body::Lane(0),
            key,
            id: type_id("B06J"),
            buff: Buff { kind: BuffKind::Berserk { damage_taken: 0.1 }, level: 1, from: 10.0, until: 310.0 },
        }],
        &mut BTreeMap::new(),
        10.0,
        "test",
        None,
    );
    let mut berserked = BTreeMap::new();
    combat.spell_apply(&mut state, hit(), &mut berserked, 10.0, "test", None);
    // `damage_taken` is an f32, so the factor is 0.1 as the engine would hold it; compare
    // against the same f32 value rather than a decimal literal.
    assert!((berserked[&0] - plain[&0] * (1.0 + f64::from(0.1f32))).abs() < 1e-6, "{:?} vs {:?}", plain, berserked);
    assert!((state.spell_damage_increase(key, 10.0) - f64::from(0.1f32)).abs() < 1e-9);
    // Past the buff's expiry the hit is the plain one again.
    let mut expired = BTreeMap::new();
    combat.spell_apply(&mut state, hit(), &mut expired, 400.0, "test", None);
    assert!((expired[&0] - plain[&0]).abs() < 1e-6);
    // The aura: a dummy's area around (1500, 3000) with an 800 radius, alive for 2 s.
    combat.spell_apply(
        &mut state,
        vec![Effect::Aura {
            unit: 7,
            source: AuraSource { x: 1500.0, y: 3000.0, radius: 800.0, move_speed: -0.1, attack_speed: 0.0, armor: 0.0, damage: 0.0, life_regen: 0.0, mana_regen: 0.0, until: 12.0 },
        }],
        &mut BTreeMap::new(),
        10.0,
        "test",
        None,
    );
    assert!((state.spell_aura_move(1500.0, 3500.0, 10.0) + 0.1).abs() < 1e-9, "inside the radius");
    assert_eq!(state.spell_aura_move(3000.0, 3500.0, 10.0), 0.0, "outside it");
    assert_eq!(state.spell_aura_move(1500.0, 3500.0, 12.5), 0.0, "past the dummy's timed life");
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
}

/// FOUNDATION checkpoint 38: an `AHad` carrier's armour aura reaches the lane damage model. The
/// map's five rows are all negative (`A0GN` `Had1` -15 in `aare` 600), so a body inside one loses
/// that much armour and a dispatch hit lands harder; a body outside the radius, or past the carrier's
/// timed life, takes the plain hit.
#[test]
fn an_armor_aura_row_lowers_the_armour_of_the_bodies_inside_it() {
    use crate::spell::{lane_key, AuraSource, Body, Effect};
    let mut state = aura_state("h013");
    lane_at(&mut state, 2176.0);
    let mut combat = RoundCombat::new(&mut state);
    let key = lane_key(0, state.line[0].sid);
    let _ = key;
    // `DAMAGE_TYPE_NORMAL` (4) is the one type armour reduces, so it is the type this test needs.
    let hit = || vec![Effect::Damage { target: Body::Lane(0), amount: 1000.0, attack: 0, damage: 4 }];
    let mut plain = BTreeMap::new();
    combat.spell_apply(&mut state, hit(), &mut plain, 10.0, "test", None);
    assert!(state.spell_aura_armor(2176.0, 0.0, 10.0) == 0.0, "no carrier yet");
    // A carrier at the body's own station, -15 armour, 600 radius, alive for 2 s.
    let p = crate::episode::pos_at(state.line[0].position);
    combat.spell_apply(
        &mut state,
        vec![Effect::Aura {
            unit: 9,
            source: AuraSource { x: p.0, y: p.1, radius: 600.0, move_speed: 0.0, attack_speed: 0.0, armor: -15.0, damage: 0.0, life_regen: 0.0, mana_regen: 0.0, until: 12.0 },
        }],
        &mut BTreeMap::new(),
        10.0,
        "test",
        None,
    );
    assert!((state.spell_aura_armor(p.0, p.1, 10.0) + 15.0).abs() < 1e-9, "inside the radius");
    let mut broken = BTreeMap::new();
    combat.spell_apply(&mut state, hit(), &mut broken, 10.0, "test", None);
    let plain_armor = crate::misc::armor_multiplier_with(state.line[0].armor, 0.02);
    let broken_armor = crate::misc::armor_multiplier_with(state.line[0].armor - 15.0, 0.02);
    assert!(broken_armor > plain_armor, "15 less armour takes more of the same hit");
    assert!((broken[&0] / plain[&0] - broken_armor / plain_armor).abs() < 1e-6, "{:?} vs {:?}", plain, broken);
    // Past the timed life the aura is gone and the hit is the plain one again.
    let mut expired = BTreeMap::new();
    combat.spell_apply(&mut state, hit(), &mut expired, 12.5, "test", None);
    assert!((expired[&0] - plain[&0]).abs() < 1e-6);
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
}

/// FOUNDATION checkpoint 48: the lane model's armour is **one** number, and the engine's own getter
/// is that number. The row's `A04M`/`A04N`/`A04O`/`A04P` ladders, an armour-cut buff and a covering
/// `AHad` aura all join it, a spell hit reduces by exactly `armor_multiplier_with(lane_armor)`, and
/// `BlzGetUnitArmor` answers the same value through the world snapshot - which is what makes the
/// map's own armour formulas and the port's damage agree on one body.
#[test]
fn one_armour_sum_is_what_the_spell_hit_and_the_armour_getter_share() {
    use crate::spell::{lane_key, type_id, A04N, A04O, A04P, AuraSource, Body, Buff, BuffKind, Effect};
    let mut state = aura_state("h013");
    lane_at(&mut state, 2176.0);
    let mut combat = RoundCombat::new(&mut state);
    let layer = state.map.spell_layer().expect("layer");
    let key = lane_key(0, state.line[0].sid);
    let p = crate::episode::pos_at(state.line[0].position);
    // `A04M` is the row's own field; the three ladders and the row's cuts are the rest of the sum.
    for (ability, level) in [(A04N, 2), (A04O, 2), (A04P, 41)] {
        combat.spell_apply(
            &mut state,
            vec![Effect::Level { target: Body::Lane(0), key, ability, level }],
            &mut BTreeMap::new(),
            10.0,
            "test",
            None,
        );
    }
    combat.spell_apply(
        &mut state,
        vec![Effect::Buff {
            target: Body::Lane(0),
            key,
            id: type_id("B05L"),
            buff: Buff { kind: BuffKind::Armor { delta: -4.0 }, level: 1, from: 10.0, until: 20.0 },
        }],
        &mut BTreeMap::new(),
        10.0,
        "test",
        None,
    );
    combat.spell_apply(
        &mut state,
        vec![Effect::Aura {
            unit: 9,
            source: AuraSource { x: p.0, y: p.1, radius: 600.0, move_speed: 0.0, attack_speed: 0.0, armor: -15.0, damage: 0.0, life_regen: 0.0, mana_regen: 0.0, until: 20.0 },
        }],
        &mut BTreeMap::new(),
        10.0,
        "test",
        None,
    );
    let map = state.map;
    let (row_armor, row_a04m) = (state.line[0].armor, state.line[0].a04m);
    let expected = row_armor
        + map.a04m_armor(row_a04m)
        + map.ladder_armor(A04N, 2)
        + map.ladder_armor(A04O, 2)
        + map.ladder_armor(A04P, 41)
        - 4.0
        - 15.0;
    assert!((state.lane_armor(map, 0, 10.0) - expected).abs() < 1e-9, "every term in one sum");
    assert_eq!(state.body_armor(map, Body::Lane(0), 10.0), Some(expected));
    assert_eq!(state.body_armor(map, Body::Army(1), 10.0), None, "an army body's defence is unpriced");
    // The one damage site that used to carry its own copy (`spell_bridge`) reads the same number.
    let expected_hit = {
        let raw = state.line[0]
            .boss_raw
            .as_deref()
            .unwrap_or_else(|| map.round_unit(1).unwrap_or_default());
        crate::episode::spell_damage(map, 1000.0, 0, 4, raw, expected)
    };
    let mut hit = BTreeMap::new();
    combat.spell_apply(&mut state, vec![Effect::Damage { target: Body::Lane(0), amount: 1000.0, attack: 0, damage: 4 }], &mut hit, 10.0, "test", None);
    assert!((hit[&0] - expected_hit).abs() < 1e-6, "{:?} vs {}", hit, expected_hit);
    // The world snapshot the handlers see carries the same value (`BlzGetUnitArmor`).
    let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 10.0);
    let presented = units.iter().find(|u| u.body == Body::Lane(0)).expect("lane row");
    assert_eq!(presented.armor, Some(expected), "the presentation is the same number");
    let army = units.iter().find(|u| matches!(u.body, Body::Army(_))).expect("army body");
    assert_eq!(army.armor, None, "an army body presents no armour");
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
}

/// FOUNDATION checkpoint 28: `SetUnitPropWindow` is a body's own state, so the write has to/// outlive the dispatch that made it. The map's eight write sites are its busy flag
/// (`SetUnitPropWindowBJ(u,64.)` beside `GetUnitPropWindow(u)*bj_RADTODEG != 64.`), and the guard
/// that matters is the *next* attack's, i.e. a later dispatch over a freshly built world.
#[test]
fn a_prop_window_write_survives_into_the_next_attack() {
    use crate::spell::{lane_key, Body, Effect};
    let mut state = aura_state("h013");
    lane_at(&mut state, 2176.0);
    let mut combat = RoundCombat::new(&mut state);
    let layer = state.map.spell_layer().expect("layer");
    let key = lane_key(0, state.line[0].sid);
    let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 10.0);
    let row = units.iter().find(|u| u.body == Body::Lane(0)).expect("lane row");
    assert_eq!(row.prop_window, Some(65.0f32.to_radians()), "a fresh row stands in its own `uprw`");
    let mut lane = BTreeMap::new();
    let busy = 64f32.to_radians();
    combat.spell_apply(&mut state, vec![Effect::PropWindow { target: Body::Lane(0), key, value: busy }], &mut lane, 10.0, "test", None);
    let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 40.0);
    let row = units.iter().find(|u| u.body == Body::Lane(0)).expect("lane row");
    assert_eq!(row.prop_window, Some(busy), "the next attack's guard reads the write");
    let army = units.iter().find(|u| matches!(u.body, Body::Army(_))).expect("army body");
    assert_eq!(army.prop_window, Some(60.0f32.to_radians()), "and no other body follows it");
    assert_eq!(state.spell_prop_windows.len(), 1);
}

/// FOUNDATION checkpoint 29: an ability level a dispatch writes on a world body belongs to the
/// body, so the *next* attack's world has to present it. `A11S` is the case that matters: the
/// row is stamped with it at round start (`:57269`) and `damage_scale` = `0.79+0.01*level` is
/// the damage the row takes, so `qEt`'s stack (`:13056`) is a modelled engine effect, not just a
/// counter; `A04P` is a counter the script reads back (`GetUnitAbilityLevel(HXt,$41303450)-1==40`
/// in `Fgt` `:12605`) and whose own armour ladder this checkpoint does not apply (a residual).
#[test]
fn an_ability_level_write_survives_into_the_next_attack() {
    use crate::spell::{lane_key, type_id, Body, Effect};
    let mut state = aura_state("h013");
    lane_at(&mut state, 2176.0);
    let mut combat = RoundCombat::new(&mut state);
    let layer = state.map.spell_layer().expect("layer");
    let key = lane_key(0, state.line[0].sid);
    let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 10.0);
    let row = units.iter().find(|u| u.body == Body::Lane(0)).expect("lane row");
    assert_eq!(row.abilities.get(&type_id("A11S")), Some(&21), "the round's own stamp");
    assert!(!row.abilities.contains_key(&type_id("A04P")));
    let mut lane = BTreeMap::new();
    combat.spell_apply(
        &mut state,
        vec![
            Effect::Level { target: Body::Lane(0), key, ability: crate::spell::A11S, level: 31 },
            Effect::Level { target: Body::Lane(0), key, ability: crate::spell::A04P, level: 41 },
        ],
        &mut lane,
        10.0,
        "test",
        None,
    );
    assert!(lane.is_empty() && state.spell_errors.is_empty());
    assert_eq!(state.line[0].a11s, 31, "the stack lands on the row the lane model reads");
    let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 40.0);
    let row = units.iter().find(|u| u.body == Body::Lane(0)).expect("lane row");
    assert_eq!(row.abilities.get(&type_id("A11S")), Some(&31), "the next attack reads the new level");
    assert_eq!(row.abilities.get(&type_id("A04P")), Some(&41));
    // The body the write did not name keeps its own level.
    let other = units.iter().find(|u| u.body == Body::Lane(1));
    if let Some(other) = other {
        assert_eq!(other.abilities.get(&type_id("A11S")), Some(&21));
    }
}

/// FOUNDATION checkpoint 17: a dummy `firebolt` stun on a lane row stops its walk until it
/// expires, and `UnitRemoveBuffs(u, false, true)` (the A11Y `N3o` strip, `:21005`) lifts it.
#[test]
fn a_negative_buff_strip_lifts_a_lane_stun() {
    use crate::spell::{lane_key, Body, Buff, BuffKind, Effect};
    let mut state = aura_state("h013");
    lane_at(&mut state, 2176.0);
    let mut combat = RoundCombat::new(&mut state);
    let key = lane_key(0, state.line[0].sid);
    // A bolt that left at 10 s and lands at 10.5 s.
    let stun = Buff { kind: BuffKind::Stun, level: 1, from: 10.5, until: 50.0 };
    let mut lane = BTreeMap::new();
    combat.spell_apply(&mut state, vec![Effect::Buff { target: Body::Lane(0), key, id: 0, buff: stun }], &mut lane, 10.0, "test", None);
    assert!(!state.spell_stunned(key, 10.2), "still in flight");
    assert!(state.spell_stunned(key, 20.0) && !state.spell_stunned(key, 50.0));
    state.line[0].a11y.stunned_until = 500.0;
    combat.spell_apply(&mut state, vec![Effect::Unbuff { target: Body::Lane(0), key, positive: false, negative: true }], &mut lane, 20.0, "test", None);
    assert!(!state.spell_stunned(key, 20.0) && !state.line[0].a11y.stunned(20.0));
    assert!(state.spell_buffs_now(key, 20.0).is_empty());
    assert!(lane.is_empty() && state.spell_errors.is_empty());
}

/// FOUNDATION checkpoint 17: `nmF` (`:62035-:62045`, `h02G`) creates an `h0F5` at the attacker,
/// adds `A0F1` (`Ablo`, `Blo1` 4, `Blo2` 0, `adur` 3, `aran` 9999, `amcs` 0, buff `B02H`) and
/// orders `bloodlust` on the attacker on `Mto(1,100) <= 10`. The dummy's owner `go` =
/// `Player(4)` is allied to the user after `koo`, so the `friend` target passes; the buff lands
/// for 3 s and its +400% holds the summed bonus to the engine's cap of +4 (x5 attack rate).
#[test]
fn a_dummy_bloodlust_lands_on_the_attacker_and_speeds_its_attacks() {
    use crate::spell::{body_key, rawcode, Body, BuffKind};
    let mut state = aura_state("h02G");
    lane_at(&mut state, 2176.0);
    state.shared = SharedOi::new(4_321);
    let mut combat = RoundCombat::new(&mut state);
    for _ in 0..600 {
        if state.line.is_empty() {
            lane_at(&mut state, 2176.0);
        }
        combat.tick(&mut state);
        if !state.spell_buffs.is_empty() {
            break;
        }
    }
    let uid = state.army.units[0].uid;
    let (id, buff) = state.spell_buffs[&body_key(Body::Army(uid))].iter().next().map(|(i, b)| (*i, *b)).expect("a buff");
    assert_eq!(rawcode(id), "B02H");
    assert_eq!(buff.kind, BuffKind::Bloodlust { attack_speed: 4.0 });
    let landed = buff.until - 3.0;
    assert_eq!(state.spell_attack_speed(uid, landed), 4.0);
    assert_eq!(state.spell_attack_speed(uid, buff.until), 0.0);
    let unit = &state.army.units[0];
    assert!(!unit.has_ability("A0IW") && !unit.has_ability("A0VI") && !unit.has_ability("A0QF"));
    assert!((attack_interval(unit, 1.0, 0.0, 0.0, 4.0, true) - 0.2).abs() < 1e-12);
    assert!((attack_interval(unit, 1.0, 0.5, 0.0, 4.0, true) - 0.2).abs() < 1e-12, "capped at +4");
    assert!((attack_interval(unit, 1.0, 0.5, 0.0, 0.0, true) - 1.0 / 1.5).abs() < 1e-12);
}

/// The same handler runs from `RoundCombat::tick` in the autonomous profile, and never in
/// `compat` (Golden fixtures keep the fixed proc rows).
#[test]
fn the_lane_tick_dispatches_the_handler_only_in_the_autonomous_profile() {
    let mut state = aura_state("h013");
    lane_at(&mut state, 2176.0);
    state.shared = SharedOi::new(99);
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    assert!(state.army.units[0].ready > 0.0, "the unit attacked");
    assert_eq!(state.spell_dispatches, 1);
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);

    let mut compat = aura_state("h013");
    compat.config.profile = "compat".to_owned();
    lane_at(&mut compat, 2176.0);
    compat.shared = SharedOi::new(99);
    let mut combat = RoundCombat::new(&mut compat);
    combat.tick(&mut compat);
    assert_eq!(compat.spell_dispatches, 0);
}

/// `ILt` (:85270-:85282) registers the attack event for `Player(5)` too, and `Z7F` (:34048)
/// creates the stage as `Player(5)`: attacking the stage runs the same handler, and its
/// spells-type damage arrives as magic, so `A04Q`'s `Def5` scales it (`damage_story_at`).
#[test]
fn a_ported_map_handler_hits_the_player_five_stage_through_def5() {
    use crate::misc::AttackKind;
    use crate::spell::Body;
    let map = MapData::global().expect("map");
    let config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        story_track: "cited-route".to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(500);
    state.config.profile = "autonomous".to_owned();
    state.army.units.clear();
    let unit = state.make_unit("h013");
    state.army.add(unit).expect("army unit");
    assert!(state.story_enabled() && state.story_pending < 0, "stage {} pending {}", state.story_stage, state.story_pending);
    let stage = state.story_stage as usize;
    state.story_hp = 1.0e12;
    state.shared = SharedOi::new(777);
    let mut replay = SharedOi::new(777);
    let raw = crate::story::STAGES[stage].unit;
    let bonus = map.misc.damage_bonus(AttackKind::Spells, map.defense_kind(raw).expect("defence"));
    let mut combat = RoundCombat::new(&mut state);
    let mut fired = 0;
    for _ in 0..100 {
        let before = state.story_hp;
        let mut magic = state.clone();
        magic.damage_story_at(500.0 * bonus, IncomingAttack::Magic, 0.0);
        let mut other = state.clone();
        other.damage_story_at(500.0 * bonus, IncomingAttack::Other, 0.0);
        assert!((magic.story_hp - other.story_hp).abs() > 1e-6, "Def5 must matter here");
        let mut lane = BTreeMap::new();
        assert!(combat.spell_on_attack(&mut state, 0, Body::Stage, &mut lane, 0.0));
        assert!(lane.is_empty());
        if replay.mto(1, 100) <= 20 {
            replay.step();
            assert!((state.story_hp - magic.story_hp).abs() < 1e-3, "{} vs {} (other {})", state.story_hp, magic.story_hp, other.story_hp);
            fired += 1;
        } else {
            assert_eq!(state.story_hp, before);
        }
    }
    assert_eq!(state.shared, replay);
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
    assert!(fired > 5, "{fired}");
}

/// A0IW (`AIsx`, `Isx1@1` 0.25) is an attack-speed item row: a carrier spends `cd / 1.25`.
/// FOUNDATION checkpoint 30 moved this claim here from
/// `scenarios::a0ii::a0vq_adds_its_25000_attack_and_a0iw_adds_25_percent_attack_speed`, whose
/// whole-round hit count stopped isolating the attack clock once the map's own on-attack handler
/// for `h05C` runs (`xQo` :76893: `UnitDamagePointLoc` 250000 in 650, plus the delayed `IHo`) and
/// its damage lands in the same `combat_log`.
#[test]
fn an_a0iw_carrier_spends_a_quarter_shorter_cooldown() {
    let mut plain = aura_state("h003");
    lane_at(&mut plain, 2176.0);
    let mut plain_combat = RoundCombat::new(&mut plain);
    plain_combat.tick(&mut plain);
    let base_ready = plain.army.units[0].ready;

    let mut hasted = aura_state("h003");
    hasted.army.units[0].abilities.insert("A0IW".to_owned());
    lane_at(&mut hasted, 2176.0);
    let mut hasted_combat = RoundCombat::new(&mut hasted);
    hasted_combat.tick(&mut hasted);
    let hasted_ready = hasted.army.units[0].ready;

    let cd = hasted.army.units[0].cd;
    assert!(base_ready > 0.0 && hasted_ready > 0.0, "both must attack");
    assert!((base_ready - cd).abs() < 1e-9, "no A0IW: {base_ready} == cd {cd}");
    assert!((hasted_ready - cd / 1.25).abs() < 1e-6, "A0IW: {hasted_ready} == cd/1.25 {}", cd / 1.25);
}

/// `AOae` `Oae2` +0.3 (A0KT): a faster attacker spends a smaller cooldown.
#[test]
fn one_piece_attack_speed_aura_shortens_the_attack_interval() {
    let mut plain = aura_state("h003");
    lane_at(&mut plain, 2176.0);
    let mut plain_combat = RoundCombat::new(&mut plain);
    plain_combat.tick(&mut plain);
    let base_ready = plain.army.units[0].ready;

    let mut hasted = aura_state("h003");
    lane_at(&mut hasted, 2176.0);
    hasted.apply_one_piece_auras();
    let mut hasted_combat = RoundCombat::new(&mut hasted);
    hasted_combat.tick(&mut hasted);
    let hasted_ready = hasted.army.units[0].ready;

    let cd = hasted.army.units[0].cd;
    assert!(base_ready > 0.0, "the unit attacked and spent its cooldown");
    assert!(
        hasted_ready < base_ready,
        "A0KT +0.3 attacks per second must shrink the cooldown: {hasted_ready} < {base_ready}"
    );
    // h003 carries no A0IW/A0VI/A0QF, so the autonomous interval is `cd / 1.3` with A0KT and
    // `cd / 1.0` without it; both A0KR and A0KS contribute no attack-speed term.
    assert!(
        (base_ready - cd).abs() < 1e-9,
        "no aura: {base_ready} == cd {cd}"
    );
    assert!(
        (hasted_ready - cd / 1.3).abs() < 1e-7,
        "+0.3: {hasted_ready} == cd/1.3"
    );
}

/// A0KS (`AOae`, `Oae1` -0.3) is an enemy MOVEMENT slow, not an attack-speed row: the port has
/// no enemy attack clock, so it must leave the attacker's interval alone. Its consumer is the
/// lane body's step (`a0ks_slows_lane_bodies_inside_its_radius` below).
#[test]
fn one_piece_enemy_slow_aura_does_not_touch_the_attack_interval() {
    let map = map();
    let (extent, radius) = map
        .aura_ext_rows
        .get("A0KS")
        .copied()
        .expect("A0KS is an AOae row in war3map.w3a");
    assert!(
        (extent.movement_speed + 0.3).abs() < 1e-7,
        "Oae1@1 is -0.3 (f32 in w3a): {}",
        extent.movement_speed
    );
    assert_eq!(extent.attack_speed, 0.0, "A0KS Oae2@1 is zero");
    assert_eq!(extent.damage_taken, 0.0, "A0KS is not an ACac row");
    assert_eq!(radius, 1850.0, "aare@1");

    let mut state = aura_state("h003");
    lane_at(&mut state, 2176.0);
    state.apply_one_piece_auras();
    let mut combat = RoundCombat::new(&mut state);
    let cd = state.army.units[0].cd;
    combat.tick(&mut state);
    // A0KT's +0.3 is the only attack-speed term in the One Piece set.
    assert!(
        (state.army.units[0].ready - cd / 1.3).abs() < 1e-7,
        "A0KS must not add an attack-speed term: {}",
        state.army.units[0].ready
    );
}

/// One lane body with a live speed, for the `A0KS` movement-slow tests. `lane_at` above pins
/// speed 0 because the aura tests only need a stationary target.
fn moving_lane_at(state: &mut EpisodeState, position: f64, speed: i64) {
    state.line.push(LaneRow {
        hp: 1.0e12,
        armor: 0.0,
        speed,
        position,
        boss_raw: None,
        a11s: 21,
        a9a1: 1,
        a04m: 0,
        a11y: Default::default(),
        max_hp: 0.0,
        regen: 0.0,
        sid: 0,
        ..Default::default()
    });
}

/// `A0KS` (`AOae` `Oae1` -0.3, `aare` 1850): a lane body inside the radius advances at 70% of
/// its base speed. The probe sits at `pos_at(2176)`, ~0.2 from `LC`, and the radius test is the
/// attack-speed sum's `dist(pos_at(position), LC) <= radius`.
#[test]
fn a0ks_slows_lane_bodies_inside_its_radius() {
    let mut state = aura_state("h003");
    moving_lane_at(&mut state, 2176.0, 100);
    state.apply_one_piece_auras();
    let probe = dist(pos_at(2176.0), LC);
    assert!(probe <= 1850.0, "the probe is inside the radius: {probe}");

    let start = state.line[0].position;
    let dt = state.config.dt;
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    let moved = state.line[0].position - start;
    let base = 100.0 * dt;
    // `Oae1` is an f32 in `war3map.w3a`, so -0.3 is -0.30000001192092896: the expected step is
    // 70% of base to within that representation, not to within an f64 1e-9.
    assert!(
        (moved - base * 0.7).abs() < 1e-6,
        "A0KS -0.3 moves at 70%: {moved} == {base} * 0.7"
    );
}

/// The same body outside the 1850 radius advances at its full base speed.
#[test]
fn a0ks_leaves_lane_bodies_outside_its_radius_alone() {
    let mut state = aura_state("h003");
    moving_lane_at(&mut state, 0.0, 100);
    state.apply_one_piece_auras();
    // `pos_at(0)` is DC, 2176.235 from LC: outside the 1850 radius.
    let probe = dist(pos_at(0.0), LC);
    assert!(probe > 1850.0, "the probe is outside the radius: {probe}");

    let start = state.line[0].position;
    let dt = state.config.dt;
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    let moved = state.line[0].position - start;
    assert!(
        (moved - 100.0 * dt).abs() < 1e-12,
        "outside 1850 nothing applies: {moved} == {} * {dt}",
        100
    );
}

/// The multiplier bottoms out at the 10% safety floor, so a stacked slow can never stop or
/// reverse a body (the map clamps movement speed engine-side; this is not that constant).
#[test]
fn the_a0ks_multiplier_cannot_stop_a_lane_body() {
    let mut state = aura_state("h003");
    moving_lane_at(&mut state, 2176.0, 100);
    state.apply_one_piece_auras();
    // Far past -1.0: the real table is single-field -0.3, so this only exercises the floor.
    state.item_aura_extents.push((
        "STACK".to_owned(),
        DataAuraExtent {
            movement_speed: -5.0,
            ..DataAuraExtent::default()
        },
        1850.0,
    ));

    let start = state.line[0].position;
    let dt = state.config.dt;
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    let moved = state.line[0].position - start;
    let base = 100.0 * dt;
    assert!(moved > 0.0, "a slowed body still advances: {moved}");
    assert!(
        (moved - base * 0.1).abs() < 1e-9,
        "the floor is 10% of base: {moved} == {base} * 0.1"
    );
}

/// `h0C8` carries its own `A0II` extent row (`Oae1` -0.1 at 850). It is a unit-carried aura,
/// keyed by ability id with no carrier position, so it must never slow a lane body: only the
/// One Piece item grants (`item_aura_extents`) are charged to the line.
#[test]
fn a_unit_carried_extent_never_slows_the_lane() {
    let map = map();
    let h0c8 = map
        .aura_extents
        .get("h0C8")
        .and_then(|rows| rows.first())
        .cloned()
        .expect("h0C8 carries an A0II extent row");
    assert_eq!(h0c8.0, "A0II");
    assert!((h0c8.1.movement_speed + 0.1).abs() < 1e-7, "Oae1@1 is -0.1");
    assert_eq!(h0c8.2, 850.0, "aare@1");

    // The row exists in the attack-side table once an h0C8 carrier joins the army, and the
    // lane body sits inside its radius, yet the body still advances at full speed.
    let mut state = aura_state("h0C8");
    moving_lane_at(&mut state, 2176.0, 100);
    assert!(dist(pos_at(2176.0), LC) <= h0c8.2, "probe inside 850");

    let start = state.line[0].position;
    let dt = state.config.dt;
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    // The tick may consume the body or advance it; if it survived, the step is full speed.
    if let Some(step) = state.line.first().map(|row| row.position - start) {
        assert!(
            (step - 100.0 * dt).abs() < 1e-12,
            "a unit-carried A0II must not slow the lane: {step} == {} * {dt}",
            100
        );
    }
}

/// Compat keeps `row.position += row.speed as f64 * dt` exactly, so the goldens stay identical
/// even with the One Piece grants present.
#[test]
fn compat_advances_lane_bodies_unslowed_under_a0ks() {
    let mut state = map_rule_state(Difficulty::Easy);
    assert_eq!(state.config.profile, "compat");
    state.army.units.clear();
    state.apply_one_piece_auras();
    assert_eq!(state.item_aura_extents.len(), 3, "the grants are present");
    moving_lane_at(&mut state, 2176.0, 100);

    let start = state.line[0].position;
    let dt = state.config.dt;
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    let moved = state.line[0].position - start;
    assert!(
        (moved - 100.0 * dt).abs() < 1e-12,
        "compat is speed * dt: {moved} == {} * {dt}",
        100
    );
}

/// `ACac` `Cac1` +0.3 (A0KR): the same attacker, same unit, same tick deals 30% more to a lane
/// body inside the radius.
#[test]
fn one_piece_damage_aura_raises_the_damage_taken() {
    let mut plain = aura_state("h003");
    lane_at(&mut plain, 2176.0);
    let hp_plain = plain.line[0].hp;
    let mut plain_combat = RoundCombat::new(&mut plain);
    plain_combat.tick(&mut plain);
    let plain_damage = hp_plain - plain.line[0].hp;

    let mut buffed = aura_state("h003");
    lane_at(&mut buffed, 2176.0);
    buffed.apply_one_piece_auras();
    let hp_buffed = buffed.line[0].hp;
    let mut buffed_combat = RoundCombat::new(&mut buffed);
    buffed_combat.tick(&mut buffed);
    let buffed_damage = hp_buffed - buffed.line[0].hp;

    assert!(plain_damage > 0.0, "the unit hit the lane body");
    assert!(
        buffed_damage > plain_damage,
        "A0KR +0.3 must raise damage: {buffed_damage} > {plain_damage}"
    );
    assert!(
        (buffed_damage - plain_damage * 1.3).abs() < 1e-3,
        "the bonus is exactly Cac1: {buffed_damage} == {plain_damage} * 1.3"
    );
}

/// The radius gate is inclusive, measured from carrier to attacker (`dist(attacker_pos,
/// carrier_pos) <= radius`), and `self_only` auras (`A0WQ`, `atar = invulnerable,self`) apply only
/// to their carrier, never to other units.
#[test]
fn auras_outside_their_radius_leave_the_target_untouched() {
    let map = map();
    let (a0wq, a0wq_radius) = map.aura_ext_rows.get("A0WQ").copied().expect("A0WQ row");
    assert!((a0wq.damage_taken - 0.05).abs() < 1e-7, "Cac1@1");
    assert_eq!(a0wq_radius, 50.0, "aare@1");
    assert!(a0wq.self_only, "A0WQ atar is invulnerable,self");

    // 1. A self-only aura (`A0WQ`) carried by `y[0]` (`item_aura_extents`) must NOT buff `h003`.
    let mut self_only = aura_state("h003");
    lane_at(&mut self_only, 2176.0);
    self_only
        .item_aura_extents
        .push(("A0WQ".to_owned(), a0wq, a0wq_radius));
    let hp_so = self_only.line[0].hp;
    let mut so_combat = RoundCombat::new(&mut self_only);
    so_combat.tick(&mut self_only);
    let self_only_damage = hp_so - self_only.line[0].hp;

    // 2. A friendly 50-radius aura at `LC` buffs `h003` at `LC` (dist = 0 <= 50),
    //    and leaves `h003` untouched when `h003` stands 100 units away from `LC` (dist = 100 > 50).
    let ally_50 = DataAuraExtent {
        damage_taken: 0.05,
        ..DataAuraExtent::default()
    };

    let mut plain = aura_state("h003");
    lane_at(&mut plain, 2176.0);
    let hp_plain = plain.line[0].hp;
    let mut plain_combat = RoundCombat::new(&mut plain);
    plain_combat.tick(&mut plain);
    let plain_damage = hp_plain - plain.line[0].hp;

    let mut inside = aura_state("h003");
    lane_at(&mut inside, 2176.0);
    inside
        .item_aura_extents
        .push(("ALLY50".to_owned(), ally_50, 50.0));
    let hp_inside = inside.line[0].hp;
    let mut inside_combat = RoundCombat::new(&mut inside);
    inside_combat.tick(&mut inside);
    let inside_damage = hp_inside - inside.line[0].hp;

    let mut outside = aura_state("h003");
    outside.army.units[0].position = (LC.0 + 100.0, LC.1);
    lane_at(&mut outside, 2176.0);
    outside
        .item_aura_extents
        .push(("ALLY50".to_owned(), ally_50, 50.0));
    let hp_outside = outside.line[0].hp;
    let mut outside_combat = RoundCombat::new(&mut outside);
    outside_combat.tick(&mut outside);
    let outside_damage = hp_outside - outside.line[0].hp;

    assert!(plain_damage > 0.0, "the unit reaches the lane body");
    assert!(
        (self_only_damage - plain_damage).abs() < 1e-9,
        "self-only A0WQ on y[0] must not buff h003: {self_only_damage} == {plain_damage}"
    );
    assert!(
        (inside_damage - plain_damage * 1.05).abs() < 1e-3,
        "inside radius 50 the 5% applies: {inside_damage} == {plain_damage} * 1.05"
    );
    assert!(
        (outside_damage - plain_damage).abs() < 1e-9,
        "outside radius 50 nothing applies: {outside_damage} == {plain_damage}"
    );
}

/// The compat profile never fills either aura list and `attack_interval` short-circuits before
/// the autonomous terms, so a compat round must produce the exact pre-change cooldown.
#[test]
fn compat_round_ignores_the_one_piece_auras() {
    let mut state = EpisodeState::new(EpisodeConfig::golden(500));
    assert_eq!(state.config.profile, "compat");
    state.army.units.clear();
    let mut unit = state.make_unit("h003");
    unit.ready = 0.0;
    state.army.add(unit).expect("army unit");
    lane_at(&mut state, 2176.0);
    // Grant the auras anyway: the compat path must not read them.
    state.apply_one_piece_auras();
    assert_eq!(state.item_aura_extents.len(), 3, "the grants are present");
    let cd = state.army.units[0].cd;
    let hp_before = state.line[0].hp;
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    assert!(
        (state.army.units[0].ready - cd).abs() < 1e-9,
        "compat is cd/(1+0)"
    );
    assert!(state.line[0].hp < hp_before, "compat still attacks");
}

/// `IUt` `:4645-:4650`: `if pv[FUt]==1 then set QUt=QUt+1 endif` before `Hx[FUt]=Hx[FUt]+QUt`.
///
/// `pv==1` is the 카지노 항법 (`PPo` :5580), so one ticket becomes two there and stays one under
/// every other 항법; the `AddUnitToStock(...,Hx,16)` argument is `currentStock` and is taken as
/// given, so the counter is not clamped at the shop's `usma=16`.
#[test]
fn every_isekai_ticket_grant_carries_the_casino_bonus() {
    let mut state = EpisodeState::new(EpisodeConfig::golden(500));
    state.pv = 2;
    assert_eq!(state.grant_h0aw_tickets(1), 1, "리스크헷지 adds nothing");
    assert_eq!(state.h0aw_tickets, 1);
    state.pv = 1;
    assert_eq!(state.grant_h0aw_tickets(1), 2, "카지노 grants one more");
    assert_eq!(state.h0aw_tickets, 3);
    // The map's own `Hx` is the shop's current stock, so a counter already at the `usma=16`
    // ceiling of the native's fourth argument keeps counting instead of saturating.
    state.h0aw_tickets = 16;
    state.pv = 0;
    assert_eq!(state.grant_h0aw_tickets(1), 1);
    assert_eq!(state.h0aw_tickets, 17);
}

/// FOUNDATION checkpoint 44: the channel an armed dummy's attack order opens
/// (`EpisodeState::script_attackers`, `RoundCombat::run_script_attackers`) lands one swing per
/// interval on the lane row it was ordered at, for as long as its timed life holds.
///
/// The numbers are `h077`'s own row: `ua1b` 40,500 with `ua1d` 1 die of `ua1s` 1 side (so one
/// certain pip), `ua1c` 0.83 s, `ua1r` 900. The row stands 100 units away with armour 0 and `A11S`
/// 21, so `damage_scale` is exactly 1.0 and the armour factor 1.0; what is left is the attack-type x
/// defence-type table for the dummy's own `ua1t` (`hrif`'s base is `pierce`, `BASE_ATTACK_TYPE_ROWS`)
/// against the round unit's defence. Three seconds of timed life with a 0.83 s interval is four
/// swings at 0, 0.83, 1.66 and 2.49 s; the fifth (3.32 s) is past the life.
#[test]
fn a_script_dummy_swings_on_the_lane_at_its_weapon_interval() {
    use crate::spell::Body;
    let map = MapData::global().expect("map");
    let mut state = aura_state("h013");
    // No army: the row must take the dummy's swings alone.
    state.army.units.clear();
    lane_at(&mut state, 100.0);
    let row = &state.line[0];
    let raw = map.round_unit(1).unwrap_or_default();
    let swing = (40_500 + 1) as f64 * map.type_multiplier("h077", &raw) * damage_scale(effective_a11s_level(row.a11s));
    let hp = row.hp;
    let armed = map.armed.get(&crate::spell::type_id("h077")).expect("h077").clone();
    let t0 = state.game_time;
    state.script_attackers.push(ScriptAttacker {
        unit: 0,
        type_id: crate::spell::type_id("h077"),
        x: crate::episode::pos_at(100.0).0,
        y: crate::episode::pos_at(100.0).1,
        target: Body::Lane(0),
        target_sid: 0,
        next: t0,
        until: t0 + 3.0,
        interval: armed.interval(),
        self_attack_speed: 0.0,
        range: armed.range,
        dmg: armed.dmg,
        dice: armed.dice,
        sides: armed.sides,
                bashes: Vec::new(),
            orb: None,
            ordered: true,
        });
    let mut combat = RoundCombat::new(&mut state);
    // One tick: the first swing is due at the order's own time.
    combat.tick(&mut state);
    let after_one = state.line[0].hp;
    assert!((hp - after_one - swing).abs() < 1e-6, "first swing {} vs {}", hp - after_one, swing);
    // The second swing is one interval later, not on the next tick.
    combat.tick(&mut state);
    assert!((state.line[0].hp - after_one).abs() < 1e-9, "the interval has not elapsed");
    for _ in 0..400 {
        combat.tick(&mut state);
    }
    let dealt = hp - state.line[0].hp;
    let swings = (dealt / swing).round();
    assert!((swings - 4.0).abs() < 1e-6, "{swings} swings, {} dealt", dealt);
}

/// FOUNDATION checkpoint 45: the damage-over-time channel an acid cast opens
/// (`EpisodeState::spell_dots`, `RoundCombat::run_spell_dots`) lands one tick per interval, from one
/// interval after the cast until the cast's own duration runs out, and then stops.
///
/// The numbers are `A0S7`'s row: `Nab5` 80,000 a tick every `Nab6` 0.27 s for `adur` 2.7 s, typed
/// `Shadow Strike` (armour-bypassing), so ten ticks - `R2I(2.7 / 0.27)` - are charged on the row.
#[test]
fn an_acid_dot_charges_one_tick_per_interval_on_the_lane() {
    use crate::spell::{Body, DAMAGE_TYPE_SHADOW_STRIKE};
    use crate::episode::SpellDot;
    // `ATTACK_TYPE_NORMAL` (common.j :2227) is the engine's "Spells" attack type.
    const SPELLS: i32 = crate::spell::ATTACK_TYPE_SPELLS;
    let map = MapData::global().expect("map");
    let mut state = aura_state("h013");
    state.army.units.clear();
    lane_at(&mut state, 100.0);
    let raw = map.round_unit(1).unwrap_or_default();
    let row = &state.line[0];
    let per_tick = crate::episode::spell_damage(map, 80_000.0, SPELLS, DAMAGE_TYPE_SHADOW_STRIKE, &raw, row.armor);
    let hp = row.hp;
    let t0 = state.game_time;
    state.spell_dots.push(SpellDot {
        target: Body::Lane(0),
        key: crate::spell::lane_key(0, state.line[0].sid),
        next: t0 + 0.27,
        until: t0 + 2.7,
        interval: 0.27,
        amount: 80_000.0,
        attack: SPELLS,
        damage: DAMAGE_TYPE_SHADOW_STRIKE,
    });
    let mut combat = RoundCombat::new(&mut state);
    // The first tick is one interval after the cast, so the very first tick deals nothing.
    combat.tick(&mut state);
    assert!((state.line[0].hp - hp).abs() < 1e-9, "no tick before the first interval");
    for _ in 0..400 {
        combat.tick(&mut state);
    }
    let dealt = hp - state.line[0].hp;
    let ticks = (dealt / per_tick).round();
    assert!((ticks - 10.0).abs() < 1e-6, "{ticks} ticks, {} dealt", dealt);
    assert!(state.spell_dots.is_empty(), "the channel ended with its duration");
}

/// FOUNDATION checkpoint 46: an `ACac` carrier's damage aura reaches the port where it prices an
/// attack on the carrier's own side. The map's `A0QD` writes `Cac1` 0.2 at `aare` 825, so a body
/// standing inside it deals 20% more; a body outside the radius, or past the carrier's timed life,
/// reads the plain 0.
#[test]
fn a_command_aura_raises_the_damage_dealt_inside_it() {
    use crate::spell::{AuraSource, Effect};
    let mut state = aura_state("h013");
    lane_at(&mut state, 2176.0);
    let mut combat = RoundCombat::new(&mut state);
    let p = crate::episode::pos_at(state.line[0].position);
    assert_eq!(state.spell_aura_damage(p.0, p.1, 10.0), 0.0, "no carrier yet");
    combat.spell_apply(
        &mut state,
        vec![Effect::Aura {
            unit: 11,
            source: AuraSource { x: p.0, y: p.1, radius: 825.0, move_speed: 0.0, attack_speed: 0.0, armor: 0.0, damage: 0.2, life_regen: 0.0, mana_regen: 0.0, until: 15.0 },
        }],
        &mut BTreeMap::new(),
        10.0,
        "test",
        None,
    );
    assert!((state.spell_aura_damage(p.0, p.1, 10.0) - 0.2).abs() < 1e-9, "inside the radius");
    assert_eq!(state.spell_aura_damage(p.0 + 900.0, p.1, 10.0), 0.0, "outside it");
    assert_eq!(state.spell_aura_damage(p.0, p.1, 15.5), 0.0, "past the dummy's timed life");
    // Two carriers add, the way the armour deltas do.
    combat.spell_apply(
        &mut state,
        vec![Effect::Aura {
            unit: 12,
            source: AuraSource { x: p.0, y: p.1, radius: 200.0, move_speed: 0.0, attack_speed: 0.0, armor: 0.0, damage: -0.05, life_regen: 0.0, mana_regen: 0.0, until: 15.0 },
        }],
        &mut BTreeMap::new(),
        10.0,
        "test",
        None,
    );
    assert!((state.spell_aura_damage(p.0, p.1, 10.0) - 0.15).abs() < 1e-9, "a negative carrier subtracts");
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
}

/// FOUNDATION checkpoint 47: a **sleep** on a lane row stops it exactly as a stun does, and the wake
/// rule ends it on the first hit the row takes (Warsmash `CUnitDefaultSleepListener`:
/// `engine-external:sleep`).
#[test]
fn a_sleeping_row_stops_and_wakes_on_the_first_hit() {
    use crate::spell::{Buff, BuffKind, Body, Effect};
    let mut state = aura_state("h013");
    state.army.units.clear();
    lane_at(&mut state, 100.0);
    state.line[0].speed = 100;
    let key = crate::spell::lane_key(0, state.line[0].sid);
    let now = state.game_time;
    let mut combat = RoundCombat::new(&mut state);
    combat.spell_apply(
        &mut state,
        vec![Effect::Buff { target: Body::Lane(0), key, id: 0, buff: Buff { kind: BuffKind::Sleep, level: 1, from: now, until: now + 2.75 } }],
        &mut BTreeMap::new(),
        now,
        "test",
        None,
    );
    assert!(state.spell_stunned(key, now + 0.5), "a sleep is a stun");
    let before = state.line[0].position;
    combat.tick(&mut state);
    assert!((state.line[0].position - before).abs() < 1e-9, "a sleeping row does not walk");
    // Any hit wakes it: the port drops the sleeping buffs where it lands damage.
    let hit_at = state.game_time;
    combat.spell_apply(
        &mut state,
        vec![Effect::Damage { target: Body::Lane(0), amount: 1.0, attack: crate::spell::ATTACK_TYPE_SPELLS, damage: 0 }],
        &mut BTreeMap::new(),
        hit_at,
        "test",
        None,
    );
    assert!(!state.spell_stunned(key, hit_at + 0.1), "a hit ends the sleep");
    let before = state.line[0].position;
    combat.tick(&mut state);
    assert!(state.line[0].position > before, "awake, the row walks again");
}

/// FOUNDATION checkpoint 47: an armed dummy's `AHbh` proc rolls on each swing it charges
/// (`RoundCombat::run_script_attackers`): `Hbh1` 50 % of the swings land a 0.5 s stun on the row the
/// dummy hit, and the swing itself is unchanged (the map's `A0CX` carries no bonus damage).
#[test]
fn a_bash_proc_stuns_the_row_the_script_dummy_hits() {
    use crate::spell::{BashSpec, Body};
    let map = MapData::global().expect("map");
    let mut state = aura_state("h013");
    state.army.units.clear();
    lane_at(&mut state, 100.0);
    let armed = map.armed.get(&crate::spell::type_id("h06N")).expect("h06N").clone();
    let hp = state.line[0].hp;
    let t0 = state.game_time;
    let key = crate::spell::lane_key(0, state.line[0].sid);
    state.script_attackers.push(ScriptAttacker {
        unit: 0,
        type_id: crate::spell::type_id("h06N"),
        x: crate::episode::pos_at(100.0).0,
        y: crate::episode::pos_at(100.0).1,
        target: Body::Lane(0),
        target_sid: 0,
        next: t0,
        until: t0 + 10.0,
        interval: armed.interval(),
        self_attack_speed: 0.0,
        range: armed.range,
        dmg: armed.dmg,
        dice: armed.dice,
        sides: armed.sides,
        bashes: vec![BashSpec { chance: 50.0, multiplier: 0.0, bonus: 0.0, duration: 0.5, hero_duration: 0.5 }],
            orb: None,
            ordered: true,
    });
    let mut combat = RoundCombat::new(&mut state);
    for _ in 0..400 {
        combat.tick(&mut state);
    }
    let buffs = state.spell_buffs.get(&key).expect("the proc's stun landed at least once").clone();
    assert_eq!(buffs.len(), 1);
    let buff = buffs.values().next().expect("one stun");
    assert_eq!(buff.kind, crate::spell::BuffKind::Stun);
    assert!((buff.until - buff.from - 0.5).abs() < 1e-9, "`adur` 0.5 s");
    // The swing itself is the weapon's, unchanged: no bonus damage, no multiplier.
    assert!(state.line[0].hp < hp);
}

/// FOUNDATION checkpoint 50: an `AIcb` orb row rides on the swings the script **ordered**
/// (`RoundCombat::run_script_attackers`): its `Iarp` 40 armour penalty lands on the row it struck as
/// a `BuffKind::Armor { delta: -40 }` for `adur` 200 s, and its `Idic` 0 adds nothing. The same row
/// on a channel the engine's own acquisition opened lands nothing - an orb effect only applies to a
/// swing the unit was told to make (Hive 340840).
#[test]
fn an_orb_row_leaves_its_armour_penalty_only_on_an_ordered_swing() {
    use crate::spell::Body;
    let map = MapData::global().expect("map");
    let armed = map.armed.get(&crate::spell::type_id("h0CD")).expect("h0CD is an armed dummy").clone();
    assert!(armed.auto_acquire, "an `AIcb` row says nothing about acquisition");
    let orb = map.orbs.get(&crate::spell::type_id("A0ZM")).expect("the map's `AIcb` row").to_owned();
    assert_eq!((orb.armor, orb.damage, orb.duration), (40.0, 0.0, 200.0));
    for (ordered, lands) in [(true, true), (false, false)] {
        let mut state = aura_state("h013");
        state.army.units.clear();
        lane_at(&mut state, 100.0);
        let key = crate::spell::lane_key(0, state.line[0].sid);
        let t0 = state.game_time;
        state.script_attackers.push(ScriptAttacker {
            unit: 0,
            type_id: crate::spell::type_id("h0CD"),
            x: crate::episode::pos_at(100.0).0,
            y: crate::episode::pos_at(100.0).1,
            target: Body::Lane(0),
            target_sid: 0,
            next: t0,
            until: t0 + 10.0,
            interval: armed.interval(),
            self_attack_speed: 0.0,
            range: armed.range,
            dmg: armed.dmg,
            dice: armed.dice,
            sides: armed.sides,
            bashes: Vec::new(),
            orb: Some(orb),
            ordered,
        });
        let mut combat = RoundCombat::new(&mut state);
        combat.tick(&mut state);
        let buffs = state.spell_buffs.get(&key).cloned().unwrap_or_default();
        if lands {
            let buff = buffs.values().find(|b| matches!(b.kind, crate::spell::BuffKind::Armor { .. })).expect("the armour penalty");
            assert_eq!(buff.kind, crate::spell::BuffKind::Armor { delta: -40.0 });
            assert!((buff.until - buff.from - 200.0).abs() < 1e-9, "`adur` 200 s");
        } else {
            assert!(buffs.is_empty(), "an acquired swing carries no orb effect");
        }
    }
}

/// FOUNDATION checkpoint 47: the **ethereal** state an `Abanish` row lands (`BuffKind::Ethereal`)
/// is read by the movement reader and by the engine's damage table: spells and magic take
/// `EtherealDamageBonus` (1.66 on the stock row the map does not override, so +66 %), and a
/// normal-damage-type physical hit deals nothing.
#[test]
fn an_ethereal_body_moves_slower_and_takes_the_engine_damage_table() {
    use crate::misc::AttackKind;
    use crate::spell::{Buff, BuffKind, Body, Effect};
    let map = MapData::global().expect("map");
    let mut state = aura_state("h013");
    state.army.units.clear();
    lane_at(&mut state, 100.0);
    state.line[0].speed = 100;
    let key = crate::spell::lane_key(0, state.line[0].sid);
    let now = state.game_time;
    let mut combat = RoundCombat::new(&mut state);
    combat.spell_apply(
        &mut state,
        vec![Effect::Buff { target: Body::Lane(0), key, id: 0, buff: Buff { kind: BuffKind::Ethereal { move_speed: 0.2 }, level: 1, from: now, until: now + 3600.0 } }],
        &mut BTreeMap::new(),
        now,
        "test",
        None,
    );
    assert!((state.spell_move_slow(key, now + 1.0) - 0.2).abs() < 1e-6, "`Hbn1` 0.2");
    assert_eq!(
        state.spell_ethereal_taken(map, key, now + 1.0, Some(AttackKind::Spells), crate::spell::DAMAGE_TYPE_ENHANCED),
        1.66,
        "spells take the stock +66 %"
    );
    assert_eq!(
        state.spell_ethereal_taken(map, key, now + 1.0, Some(AttackKind::Magic), 0),
        1.66,
        "magic takes the stock +66 %"
    );
    assert_eq!(
        state.spell_ethereal_taken(map, key, now + 1.0, Some(AttackKind::Pierce), crate::episode::SPELL_DAMAGE_TYPE_NORMAL),
        0.0,
        "a physical normal-damage hit deals nothing to an ethereal body"
    );
    assert_eq!(state.spell_ethereal_taken(map, key, now + 4000.0, Some(AttackKind::Spells), 0), 1.0, "past its duration");
}

/// FOUNDATION checkpoint 47: the **self-fired volley** an `Apxf` row opens (`EpisodeState::spell_phoenix`,
/// `RoundCombat::run_phoenix_fires`) lands one hit per `acdn` on every lane row inside `aare`, from
/// the first interval after the write until the carrier's timed life ends.
///
/// The map's `A08O` row is `pxf1` 250 at `aare` 800 with `acdn` 0.2, and `XMt` (:33030) gives the
/// carrier a 1.2 s timed life: six volleys. The row stands 100 units away with armour 0 and `A11S` 21,
/// so what is left is the armour factor at the map's `DefenseArmor` and the carrier's attack-type x
/// defence-type table (`h0F5`'s `ua1t` through `hrif`).
#[test]
fn a_phoenix_fire_carrier_fires_a_volley_per_cooldown_at_the_rows_around_it() {
    let map = MapData::global().expect("map");
    let mut state = aura_state("h013");
    state.army.units.clear();
    lane_at(&mut state, 100.0);
    let raw = map.round_unit(1).unwrap_or_default();
    let (x, y) = crate::episode::pos_at(100.0);
    let armor = state.line[0].armor + map.a04m_armor(state.line[0].a04m);
    let volley = 250.0
        * crate::misc::armor_multiplier_with(armor, map.misc.defense_armor())
        * map.type_multiplier("h0F5", &raw);
    let hp = state.line[0].hp;
    let t0 = state.game_time;
    state.spell_phoenix.push(crate::episode::PhoenixFire {
        unit: 0,
        type_id: crate::spell::type_id("h0F5"),
        x,
        y,
        radius: 800.0,
        next: t0 + 0.2,
        until: t0 + 1.2,
        interval: 0.2,
        amount: 250.0,
    });
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    assert!((state.line[0].hp - hp).abs() < 1e-9, "no volley before the first interval");
    for _ in 0..400 {
        combat.tick(&mut state);
    }
    let dealt = hp - state.line[0].hp;
    let volleys = (dealt / volley).round();
    // Six volleys: 0.2, 0.4, 0.6, 0.8, 1.0 and 1.2 s, the last one at the timed life's edge.
    assert!((volleys - 6.0).abs() < 1e-6, "{volleys} volleys, {} dealt", dealt);
    assert!(state.spell_phoenix.is_empty(), "the channel ended with the carrier's timed life");
}

/// FOUNDATION checkpoint 49: `KillUnit` of an army body is the unit's death, and the port's army
/// knows no life of its own - the body leaves the army. The kill is recorded where it lands (a
/// dispatch runs inside the attack loop, which indexes `army.units` for the whole tick) and the unit
/// is dropped before the next tick's attacks (`EpisodeState::reap_army_dead`).
#[test]
fn a_killed_army_body_leaves_the_army_before_the_next_ticks_attacks() {
    let mut state = EpisodeState::new(EpisodeConfig::golden(500));
    state.army.assign_ids().expect("ids");
    let before = state.army.len();
    let uid = state.army.units[1].uid;
    assert_ne!(uid, 0, "the army hands out real ids before a kill can be recorded");
    state.army_dead.insert(uid);
    state.reap_army_dead();
    assert_eq!(state.army.len(), before - 1);
    assert!(state.army.get(uid).is_none(), "the killed body is gone");
    // Idempotent: a round with no kill keeps every unit.
    state.reap_army_dead();
    assert_eq!(state.army.len(), before - 1);
}

// ---------------------------------------------------------------------------
// FOUNDATION checkpoint 51: the army body's own engine damage abilities
// ---------------------------------------------------------------------------

/// FOUNDATION checkpoint 51: the two engine damage abilities an army body's own `uabi` list carries
/// are read out of `war3map.w3a` row by row - `Aliq` liquid fire's `liq1`, `Aspo` slow poison's `Spo1`
/// per second for `adur` - each with the damage type Hive 316271's tested table gives its base and the
/// row's own `atar` words. Nothing else on the map's army rows is priced, and a row without its number
/// is not carried at all.
#[test]
fn the_army_engine_damage_abilities_are_the_rows_the_map_gives_them() {
    let map = map();
    // h0AH (킹 - 전설) carries `A05U`: `liq1` 250,000 on the `Aliq` base, one hit with the swing.
    let king = &map.army_abilities["h0AH"];
    assert_eq!(king.len(), 1, "{king:?}");
    assert_eq!(king[0].ability, "A05U");
    assert_eq!(king[0].base, "Aliq");
    assert_eq!(king[0].amount, 250_000.0);
    assert_eq!(king[0].damage, crate::spell::DAMAGE_TYPE_FIRE);
    assert_eq!(king[0].interval, 1.0, "a per-second channel");
    assert_eq!(king[0].duration, 3.0, "the base row's own `Dur1`, the row writes no `adur`");
    assert!(king[0].targets.iter().any(|word| word == "ground"), "{:?}", king[0].targets);
    // h033 (빈스모크 레이쥬) carries `A093`: `Spo1` 200,000 a second for `adur` 6.
    let reiju = &map.army_abilities["h033"];
    assert_eq!(reiju.len(), 1, "{reiju:?}");
    assert_eq!(reiju[0].ability, "A093");
    assert_eq!(reiju[0].base, "Aspo");
    assert_eq!(reiju[0].amount, 200_000.0);
    assert_eq!(reiju[0].damage, crate::spell::DAMAGE_TYPE_SLOW_POISON);
    assert_eq!(reiju[0].interval, 1.0);
    assert_eq!(reiju[0].duration, 6.0);
    // The commons and the evolution tier carry bash (`AHbh`, already charged on the swing) and the
    // `Aroc` multi-target row (`multis`), not one of the two priced bases.
    for raw in ["h001", "h003", "h00M", "h00O", "h00Q", "h060"] {
        assert!(
            !map.army_abilities.contains_key(raw),
            "{raw} carries an engine damage ability the port prices"
        );
    }
    // The four carriers of the map's other `Aliq`/`Aspo` rows, so the census is not one body wide.
    for raw in ["h01Z", "h08L", "h0AH", "h0AI", "h00Z"] {
        assert!(map.army_abilities.contains_key(raw), "{raw} is missing");
    }
    // `A0GI` (h03N) and `A15I` (H0BL/H0BO) write `Spo1` but leave `adur` to the `Aspo` base row, so
    // they take the base's `Dur1` 5 - the reading `A15I`'s own tooltip confirms ("5초 동안 ...
    // 초당 85만 마법데미지"). Their `ahdu` (the *hero* duration) is not read: these bodies are not
    // heroes, and the base-then-row rule never asks for it.
    for raw in ["h03N", "H0BL", "H0BO"] {
        let hit = &map.army_abilities[raw][0];
        assert_eq!(hit.duration, 5.0, "{raw} inherits the base's 5 s");
    }
}

/// FOUNDATION checkpoint 51: an army body's own ability hit can only land on a body its row's `atar`
/// words allow. The stage body (`nfgo`, targeted as `ground`) is what a `structure`-only row cannot
/// reach; a row that writes a word the categorised check does not know is refused rather than guessed.
#[test]
fn an_army_ability_lands_only_where_its_targets_allowed_says() {
    let map = map();
    let stage_raw = crate::story::STAGES[0].unit;
    let hit = |targets: &[&str]| ArmyAbilityHit {
        ability: "A0EG".to_owned(),
        base: "Aliq",
        amount: 150.0,
        damage: crate::spell::DAMAGE_TYPE_FIRE,
        interval: 0.0,
        duration: 0.0,
        targets: targets.iter().map(|word| (*word).to_owned()).collect(),
    };
    assert!(army_ability_allows(map, &hit(&["structure", "air", "enemies", "neutral", "ground"]), stage_raw));
    assert!(army_ability_allows(map, &hit(&["air", "ground", "organic"]), stage_raw));
    assert!(!army_ability_allows(map, &hit(&["structure", "tree"]), stage_raw), "the stage is not a structure");
    assert!(!army_ability_allows(map, &hit(&["nonsense"]), stage_raw), "an unknown word is refused");
    assert!(!army_ability_allows(map, &hit(&["air"]), stage_raw), "the stage does not fly");
}

/// FOUNDATION checkpoint 51: liquid fire is the stage's first **map-data** source of `A04Q`'s `Def5`.
///
/// `h0AH` carries `A05U` (`liq1` 250,000, `Aliq`, damage type Fire, `atar` including `ground`), so a
/// swing that lands on the stage also lands the ability's own damage there - priced as ability damage
/// (`ATTACK_TYPE_NORMAL` with the base's damage type: the attack x defence table, no armour) and then
/// scaled by `Def5` at the live `Rv`. The swing itself is zeroed here so the difference is the
/// ability's alone.
#[test]
fn liquid_fire_is_a_map_data_spell_source_at_the_stage_and_def5_scales_it() {
    use crate::spell::{Body, ATTACK_TYPE_SPELLS, DAMAGE_TYPE_FIRE};
    let map = MapData::global().expect("map");
    let config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        story_track: "cited-route".to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(500);
    state.config.profile = "autonomous".to_owned();
    state.army.units.clear();
    let mut unit = state.make_unit("h0AH");
    unit.dmg = 0;
    unit.dice = 0;
    unit.sides = 1;
    state.army.add(unit).expect("army unit");
    assert!(state.story_enabled() && state.story_pending < 0);
    state.story_hp = 1.0e12;
    let stage = state.story_stage as usize;
    let stage_raw = crate::story::STAGES[stage].unit;
    let rv = crate::story::rv_level(Difficulty::Easy);
    let ability = map.army_abilities["h0AH"][0].clone();
    assert_eq!(ability.ability, "A05U");
    let per_tick = crate::episode::spell_damage(
        map,
        ability.amount as f32,
        ATTACK_TYPE_SPELLS,
        DAMAGE_TYPE_FIRE,
        stage_raw,
        state.story_armor,
    ) * crate::story::a04q_magic_taken(rv);
    assert!(per_tick > 0.0);
    // No researched line upgrades and no dice: the swing's own number is exactly zero, so what the
    // stage loses is the ability's alone.
    state.levels = LevelState::default();
    let scout = RoundCombat::new(&mut state);
    let need = scout.story_need.expect("the story walk");
    drop(scout);
    let mut combat = RoundCombat::new(&mut state);
    state.story_travel = need;
    let before = state.story_hp;
    combat.tick(&mut state);
    // Liquid fire is a per-second channel: the swing arms it on the stage it struck, and the tick is
    // one second away, so the swing itself charges nothing.
    assert!((before - state.story_hp).abs() < 1e-3, "no tick at the swing");
    assert_eq!(state.spell_dots.len(), 1);
    assert_eq!(state.spell_dots[0].target, Body::Stage);
    assert_eq!(state.spell_dots[0].key, crate::spell::stage_body_key(stage));
    assert_eq!(state.spell_dots[0].damage, DAMAGE_TYPE_FIRE);
    let before = state.story_hp;
    combat.run_spell_dots(&mut state, 1.0);
    let dealt = before - state.story_hp;
    assert!((dealt - per_tick).abs() < 1e-3, "the stage took {dealt}, the ability prices {per_tick}");
    // `Def5` is what makes the number: the same tick read as `Other` would not be scaled.
    let unscaled = crate::story::stage_damage(
        per_tick / crate::story::a04q_magic_taken(rv),
        rv,
        IncomingAttack::Other,
    );
    assert!((unscaled - per_tick).abs() > 1e-3, "the multiplier would be untested if Def5 were 1.0");
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
}

/// FOUNDATION checkpoint 51: slow poison is a **channel** - `Spo1` a second for `adur` - and a second
/// application refreshes it (one buff id on the row) instead of stacking a second one. Each tick is the
/// ability's own damage type (`Slow Poison`, armour-bypassing), and at the stage each tick takes `Def5`.
#[test]
fn slow_poison_ticks_once_a_second_and_a_second_hit_refreshes_it() {
    use crate::spell::{Body, DAMAGE_TYPE_SLOW_POISON};
    let map = MapData::global().expect("map");
    let config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        story_track: "cited-route".to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(500);
    state.config.profile = "autonomous".to_owned();
    state.army.units.clear();
    let unit = state.make_unit("h033");
    state.army.add(unit).expect("army unit");
    state.story_hp = 1.0e12;
    let stage = state.story_stage as usize;
    let stage_raw = crate::story::STAGES[stage].unit;
    let rv = crate::story::rv_level(Difficulty::Easy);
    let poison = map.army_abilities["h033"][0].clone();
    let per_tick = crate::episode::spell_damage(
        map,
        poison.amount as f32,
        crate::spell::ATTACK_TYPE_SPELLS,
        DAMAGE_TYPE_SLOW_POISON,
        stage_raw,
        state.story_armor,
    ) * crate::story::a04q_magic_taken(rv);
    let t0 = state.game_time;
    let key = crate::spell::stage_body_key(stage);
    let mut combat = RoundCombat::new(&mut state);
    state.army_ability_channel(key, Body::Stage, &poison, t0);
    assert_eq!(state.spell_dots.len(), 1);
    // No tick before the first second.
    combat.run_spell_dots(&mut state, 0.5);
    assert!((state.story_hp - 1.0e12).abs() < 1e-3, "a tick before the interval");
    let before = state.story_hp;
    combat.run_spell_dots(&mut state, 1.0);
    assert!((before - state.story_hp - per_tick).abs() < 1e-3, "{} vs {per_tick}", before - state.story_hp);
    // A second hit refreshes the channel: still one channel, restarted at that moment.
    state.army_ability_channel(key, Body::Stage, &poison, t0 + 1.0);
    assert_eq!(state.spell_dots.len(), 1, "one buff, one channel");
    let before = state.story_hp;
    combat.run_spell_dots(&mut state, 1.5);
    assert!((before - state.story_hp).abs() < 1e-3, "the refreshed channel has not ticked yet");
    let before = state.story_hp;
    combat.run_spell_dots(&mut state, 2.0);
    assert!((before - state.story_hp - per_tick).abs() < 1e-3, "the refreshed tick");
    // The channel ends with its own `adur`: six ticks from the refresh, then nothing.
    for second in 3..=12 {
        combat.run_spell_dots(&mut state, f64::from(second));
    }
    assert!(state.spell_dots.is_empty(), "the channel ended with its duration");
}

/// FOUNDATION checkpoint 51: the army's swing **arms** the channel - the ability is fired by the body's
/// own `uabi` list, not by a script order - and the channel is addressed by the stage body it started
/// on, so a stage that dies under it ends it instead of burning the next one.
#[test]
fn an_army_swing_arms_the_poison_channel_on_the_stage_it_struck() {
    use crate::spell::Body;
    let config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        story_track: "cited-route".to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(500);
    state.config.profile = "autonomous".to_owned();
    state.army.units.clear();
    let mut unit = state.make_unit("h033");
    unit.dmg = 0;
    unit.dice = 0;
    unit.sides = 1;
    state.army.add(unit).expect("army unit");
    state.story_hp = 1.0e12;
    let stage = state.story_stage as usize;
    let scout = RoundCombat::new(&mut state);
    let need = scout.story_need.expect("the story walk");
    drop(scout);
    let mut combat = RoundCombat::new(&mut state);
    state.story_travel = need;
    combat.tick(&mut state);
    assert_eq!(state.spell_dots.len(), 1, "the swing arms one channel");
    assert_eq!(state.spell_dots[0].target, Body::Stage);
    assert_eq!(state.spell_dots[0].key, crate::spell::stage_body_key(stage));
    assert_eq!(state.spell_dots[0].interval, 1.0);
    assert!(state.spell_dots[0].until > state.spell_dots[0].next);
    // A tick on a stage the channel was not started on does not land: the key no longer matches.
    state.story_stage = stage as i64 + 1;
    let before = state.story_hp;
    combat.run_spell_dots(&mut state, 100.0);
    assert!((state.story_hp - before).abs() < 1e-3, "the channel followed the stage it was cast on");
    assert!(state.spell_dots.is_empty(), "and ended");
}

/// FOUNDATION checkpoint 51: the lane path prices the same ability the same way. Liquid fire is ability
/// damage - the attack x defence table with **no** armour - so a row's armour does not touch it, and the
/// carrier's own swing (zeroed here, like the stage test) is the only other term.
#[test]
fn liquid_fire_lands_on_the_lane_row_with_no_armour_term() {
    use crate::misc::AttackKind;
    let map = MapData::global().expect("map");
    let mut state = aura_state("h0AH");
    state.army.units[0].dmg = 0;
    state.army.units[0].dice = 0;
    state.levels = LevelState::default();
    lane_at(&mut state, 2176.0);
    state.line[0].armor = 40.0;
    let lane_raw = map.round_unit(1).unwrap_or_default();
    let bonus = map
        .misc
        .damage_bonus(AttackKind::Spells, map.defense_kind(&lane_raw).expect("defence"));
    let ability = map.army_abilities["h0AH"][0].clone();
    let hp = state.line[0].hp;
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    assert!((state.line[0].hp - hp).abs() < 1e-3, "the swing is zeroed and the channel has not ticked");
    assert_eq!(state.spell_dots.len(), 1, "the swing armed it on the row it struck");
    combat.run_spell_dots(&mut state, 1.0);
    let dealt = hp - state.line[0].hp;
    let expect = ability.amount * bonus;
    assert!((dealt - expect).abs() < 1e-3, "{dealt} vs {expect}");
    assert_eq!(state.line[0].armor, 40.0, "the row's armour is untouched");
}

/// FOUNDATION checkpoint 53: a **script dummy's swing** fires the map's on-attack handler for its
/// type, the way an army body's swing does, and the weapon swing lands on top of the handler's
/// payload.
///
/// `h05J`'s handler is `RHo` (`:25949-:25970`), which the map registers on the type's attack:
/// `IHo(PHo,0.,400.,GHo,75000.,1.,1.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)` - one universal
/// point hit of 75,000 on the body it struck - then a 5 % `Mto` roll of 200,000 direct plus 300,000
/// in 550. The row stands at the dummy's own point with `A11S` 21, so both numbers take the same
/// attack-type x defence-type row the port reads for every script hit (`spell_damage`,
/// `h05J`'s weapon row against the round unit's defence): the weapon is `ua1b` 72,500 plus its die,
/// and the handler adds exactly 75,000 raw - universal bypasses armour, not the type row.
#[test]
fn a_script_dummies_swing_fires_the_maps_on_attack_handler_for_its_type() {
    use crate::spell::Body;
    let map = MapData::global().expect("map");
    let mut state = aura_state("h013");
    state.army.units.clear();
    lane_at(&mut state, 0.0);
    let armed = map.armed.get(&crate::spell::type_id("h05J")).expect("h05J is an armed type").clone();
    assert!(
        map.spell_layer().expect("layer").handlers.contains_key("h05J"),
        "the map registers an on-attack handler for the type"
    );
    let (x, y) = crate::episode::pos_at(0.0);
    let t0 = state.game_time;
    state.script_attackers.push(ScriptAttacker {
        unit: 0,
        type_id: crate::spell::type_id("h05J"),
        x,
        y,
        target: Body::Lane(0),
        target_sid: 0,
        next: t0,
        until: t0 + 3.0,
        interval: armed.interval(),
        self_attack_speed: 0.0,
        range: armed.range,
        dmg: armed.dmg,
        dice: armed.dice,
        sides: armed.sides,
        bashes: Vec::new(),
        orb: None,
        ordered: true,
    });
    let hp = state.line[0].hp;
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    assert_eq!(state.spell_dispatches, 1, "the swing dispatched the handler once");
    assert!(state.spell_rollbacks.is_empty(), "no native rolled back: {:?}", state.spell_rollbacks);
    assert!(state.spell_errors.is_empty(), "no runtime fault: {:?}", state.spell_errors);
    let round_raw = map.round_unit(1).unwrap_or_default();
    // The two hits read two different rows, and the map's own numbers say so:
    // * the weapon swing is the dummy's `ua1t` against the row's defence - the type x type row
    //   (`spell_damage`'s lane arm, `map.type_multiplier`), `UA1D` 1 die of `UA1S` 1 side, so
    //   exactly 72,500 + 1;
    // * the handler's `aVo` names its attack type in the call (`ATTACK_TYPE_NORMAL`, 0) and its
    //   damage type `DAMAGE_TYPE_UNIVERSAL` (26), so it takes the attack-type row that pair states -
    //   universal, i.e. no armour term and no type row - and lands its 75,000 whole.
    let weapon = (armed.dmg + 1) as f64 * map.type_multiplier("h05J", &round_raw);
    let dealt = hp - state.line[0].hp;
    assert!(
        (dealt - (weapon + 75_000.0)).abs() < 1e-6,
        "the weapon's {weapon} plus the handler's 75,000 (dealt {dealt})"
    );
}

/// FOUNDATION checkpoint 53: a script dummy whose type has **no** on-attack handler swings exactly
/// its weapon - the same number it had before the checkpoint. `h078` is one of the armed types with
/// no registered body, so nothing dispatches and nothing is added.
#[test]
fn a_script_dummy_without_a_handler_swings_only_its_weapon() {
    use crate::spell::Body;
    let map = MapData::global().expect("map");
    let mut state = aura_state("h013");
    state.army.units.clear();
    lane_at(&mut state, 0.0);
    assert!(
        !map.spell_layer().expect("layer").handlers.contains_key("h078"),
        "the type carries no handler"
    );
    let armed = map.armed.get(&crate::spell::type_id("h078")).expect("h078 is an armed type").clone();
    let (x, y) = crate::episode::pos_at(0.0);
    let t0 = state.game_time;
    state.script_attackers.push(ScriptAttacker {
        unit: 0,
        type_id: crate::spell::type_id("h078"),
        x,
        y,
        target: Body::Lane(0),
        target_sid: 0,
        next: t0,
        until: t0 + 3.0,
        interval: armed.interval(),
        self_attack_speed: 0.0,
        range: armed.range,
        dmg: armed.dmg,
        dice: armed.dice,
        sides: armed.sides,
        bashes: Vec::new(),
        orb: None,
        ordered: true,
    });
    let hp = state.line[0].hp;
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    assert_eq!(state.spell_dispatches, 0, "no handler to fire");
    let round_raw = map.round_unit(1).unwrap_or_default();
    let scale = map.type_multiplier("h078", &round_raw) * damage_scale(effective_a11s_level(21));
    let weapon = (hp - state.line[0].hp) / scale;
    assert!(
        (armed.dmg as f64 + 1.0..=armed.dmg as f64 + armed.sides as f64).contains(&weapon),
        "the weapon's own {weapon} and nothing else"
    );
}

/// FOUNDATION checkpoint 53: the presented body's **pools** are the dummy's own, so the counter a
/// handler keeps in `GetUnitState`/`SetUnitState` advances from swing to swing.
///
/// `VPF` (`:31097-:31129`) is `h0CC`'s handler and uses the attacker's mana as a charge counter:
/// `if GetUnitState(yPF,UNIT_STATE_MANA)==120. then set ...=0. and TriggerExecute(gJ) else set ...=
/// ... +1.` `h0CC`'s row starts at `umpi` 0 with a maximum of 120, so the first swing takes it to 1
/// and the second to 2 - which is only possible if the presentation answers the write back
/// ([`RoundCombat::script_attacker_unit`], the episode's own store for the presented id).
#[test]
fn a_script_dummies_own_mana_is_the_counter_its_handler_advances() {
    use crate::spell::Body;
    let map = MapData::global().expect("map");
    let mut state = aura_state("h013");
    state.army.units.clear();
    lane_at(&mut state, 0.0);
    let (init, max, _) = map.spell_mana("h0CC").expect("h0CC has a mana pool");
    assert_eq!((init, max), (0.0, 120.0), "the row's own `umpi`/`umpm`");
    let armed = map.armed.get(&crate::spell::type_id("h0CC")).expect("h0CC is an armed type").clone();
    let interval = armed.interval();
    let (x, y) = crate::episode::pos_at(0.0);
    let t0 = state.game_time;
    state.script_attackers.push(ScriptAttacker {
        unit: 0,
        type_id: crate::spell::type_id("h0CC"),
        x,
        y,
        target: Body::Lane(0),
        target_sid: 0,
        next: t0,
        until: t0 + 30.0,
        interval,
        self_attack_speed: 0.0,
        range: armed.range,
        dmg: armed.dmg,
        dice: armed.dice,
        sides: armed.sides,
        bashes: Vec::new(),
        orb: None,
        ordered: true,
    });
    let present = crate::episode::script_body(0);
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    let first = state.spell_mana.get(&present).map(|(v, _)| *v).expect("the write landed");
    assert!((first - 1.0).abs() < 1e-9, "one swing, one charge: {first}");
    // One interval later the second swing charges it again.
    for _ in 0..20 {
        combat.tick(&mut state);
        if state.spell_mana.get(&present).map(|(v, _)| *v).unwrap_or(0.0) > first + 0.5 {
            break;
        }
    }
    let second = state.spell_mana.get(&present).map(|(v, _)| *v).expect("still tracked");
    assert!(second > first, "the counter advanced: {first} -> {second}");
}

/// FOUNDATION checkpoint 54: `h049`'s swing reaches the map's five `A04M` stacks.
///
/// `cHo` (:37738-:37854) reads the **attacker's** mana as its charge counter: `if
/// GetUnitState(WHo,UNIT_STATE_MANA)==115.` it resets the counter, creates its effect bodies, orders
/// the `dreadlordinferno` and then calls `hft(CHo,800.,kHo,Condition(HV),BV)`, whose body `KHo`
/// (:18111-:18117) is `aVo(...,1250000,NORMAL/UNIVERSAL)`, `aVo(...,2750000,CHAOS/NORMAL)` and
/// `LEt(GetEnumUnit(),5)` - five `A04M` levels on **every enemy inside 800 of the body it struck**.
///
/// The type could not be placed before this checkpoint (`A11O` is an `Arsg` trait button), so the
/// channel never formed. With the row settled as an order-only active, the body swings, `cHo` runs
/// on its own mana counter and the stacks land on the lane rows the port presents.
#[test]
fn a_swinging_h049_body_lands_the_map_five_a04m_stacks_on_the_lane() {
    use crate::spell::{lane_key, type_id, A04M, Body};
    let map = MapData::global().expect("map");
    assert!(map.armed.get(&type_id("h049")).is_some(), "h049's `A11O` is settled");
    let mut state = aura_state("h013");
    state.army.units.clear();
    lane_at(&mut state, 0.0);
    lane_at(&mut state, 600.0);
    let armed = map.armed.get(&type_id("h049")).expect("armed").clone();
    let (x, y) = crate::episode::pos_at(0.0);
    let t0 = state.game_time;
    // The counter `cHo` tests: the row's `umpi` is 0 and the machine charges it one per swing.
    let present = crate::episode::script_body(0);
    state.spell_mana.insert(present, (115.0, t0));
    state.script_attackers.push(ScriptAttacker {
        unit: 0,
        type_id: type_id("h049"),
        x,
        y,
        target: Body::Lane(0),
        target_sid: 0,
        next: t0,
        until: t0 + 3.0,
        interval: armed.interval(),
        self_attack_speed: 0.0,
        range: armed.range,
        dmg: armed.dmg,
        dice: armed.dice,
        sides: armed.sides,
        bashes: Vec::new(),
        orb: None,
        ordered: true,
    });
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    assert!(state.spell_dispatches > 0, "the body's own handler ran");
    assert!(state.spell_rollbacks.is_empty(), "no rollback: {:?}", state.spell_rollbacks);
    assert_eq!(state.spell_mana.get(&present).map(|(v, _)| *v), Some(0.0), "the counter reset");
    for index in 0..2 {
        let key = lane_key(index, state.line[index].sid);
        let stack = state
            .spell_ability_levels
            .get(&key)
            .and_then(|levels| levels.get(&A04M))
            .copied();
        assert_eq!(
            stack,
            Some(6),
            "row {index} took the map's five `A04M` levels on its own level 1: {stack:?}"
        );
    }
}

/// FOUNDATION checkpoint 54: `h08M`'s swing reaches the map's `A04R` stack.
///
/// `sct` (:69863-:69890) keeps two counters in the attacker's own pools: at `UNIT_STATE_LIFE == 45.`
/// (the row's whole life, `uhpm` 45) it resets the body to 1 life and `TriggerExecute(g)`, a
/// multi-stage attack machine. Its `A04R` branch is the third line, `if Mto(1,16)==1 then
/// TriggerExecute(Z) endif`: the `Z` trigger's action is `Lct` (:19447), which stores the pair,
/// schedules a 0.4 s stage (`NdF(as,.4)`) and then walks `hft(Pct,600.,...)` with `xT`=`GsF`
/// (:14244) - `aVo(...,300000,NORMAL/UNIVERSAL)` and `oUt(GetEnumUnit(),1)`, one `A04R` level on
/// every enemy inside 600 of the body it struck.
///
/// The type carries `A10K`/`A10J`/`A10M`/`A10O` beside its weapon; this checkpoint prices the four
/// (a friendly life- and mana-regeneration aura, a friendly attack-speed aura and the engine's own
/// Channel), so the body is placed and its handler runs on its own pools.
#[test]
fn a_swinging_h08m_body_lands_the_map_a04r_stack_on_the_lane() {
    use crate::spell::{lane_key, type_id, A04R, Body};
    let map = MapData::global().expect("map");
    assert!(map.armed.get(&type_id("h08M")).is_some(), "h08M's four rows are settled");
    let mut state = aura_state("h013");
    state.army.units.clear();
    lane_at(&mut state, 0.0);
    let armed = map.armed.get(&type_id("h08M")).expect("armed").clone();
    let (x, y) = crate::episode::pos_at(0.0);
    let t0 = state.game_time;
    state.script_attackers.push(ScriptAttacker {
        unit: 0,
        type_id: type_id("h08M"),
        x,
        y,
        target: Body::Lane(0),
        target_sid: 0,
        next: t0,
        until: t0 + 300.0,
        interval: armed.interval(),
        self_attack_speed: 0.0,
        range: armed.range,
        dmg: armed.dmg,
        dice: armed.dice,
        sides: armed.sides,
        bashes: Vec::new(),
        orb: None,
        ordered: true,
    });
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    assert!(state.spell_dispatches > 0, "the body's own handler ran");
    assert!(state.spell_rollbacks.is_empty(), "no rollback: {:?}", state.spell_rollbacks);
    // `Lct` (`:19447`, the trigger `g` runs) stores the pair and schedules its blast 0.4 s later
    // (`NdF(as,.4)`), so the `A04R` write lands on the map's own timer rather than inside the swing.
    let key = lane_key(0, state.line[0].sid);
    let mut stack = None;
    for _ in 0..400 {
        combat.tick(&mut state);
        stack = state
            .spell_ability_levels
            .get(&key)
            .and_then(|levels| levels.get(&A04R))
            .copied();
        if stack.is_some() {
            break;
        }
    }
    assert_eq!(
        stack,
        Some(2),
        "the row took the map's one `A04R` level on its own level 1: {stack:?}"
    );
}

/// FOUNDATION checkpoint 54 report: every unit type the armed table places, and - for every type it
/// still refuses - the one `uabi` row that keeps it out.
///
/// ```text
/// cargo test -p or-ordr-core --lib script_armed_cp54_report -- --ignored --nocapture
/// ```
///
/// The checkpoint's question is map-data, so the report reads the map's own tables through the same
/// per-row verdict [`super::parse::armed_row`] gives `spell_armed_dummies`, and names the row rather
/// than only the type for every refusal.
#[test]
#[ignore]
fn script_armed_cp54_report() {
    use super::parse::{armed_row, find_unpack_dir, parse_w3a};
    let map = MapData::global().expect("map");
    let unpack = find_unpack_dir().expect("unpack");
    let abilities = parse_w3a(&std::fs::read(unpack.join("war3map.w3a")).expect("w3a")).expect("w3a parse");
    let mut armed = 0;
    let mut refused: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
    for raw in map.units.keys() {
        if map.field(raw, "uabi").is_none() {
            continue;
        }
        if matches!(map.field(raw, "uaen"), Some(crate::objects::FieldValue::Int(0))) {
            continue;
        }
        if map.armed.contains_key(&crate::spell::type_id(raw)) {
            armed += 1;
            continue;
        }
        let mut reason = String::new();
        for row in map.text(raw, "uabi").split(',').map(str::trim).filter(|row| !row.is_empty()) {
            if let Err(why) = armed_row(row, &abilities, &map.dummy_auras, &map.self_auras, &map.bashes, &map.orbs, &map.morphs) {
                reason = why;
                break;
            }
        }
        if reason.is_empty() {
            reason = "no weapon".to_owned();
        }
        refused.entry(reason).or_default().push(raw.clone());
    }
    // What the checkpoint itself opened: a type that is armed now but carries a row of a class this
    // checkpoint settled (an `Arsg`/`ANcl` order-only row, a metamorphosis pair, the stock Inventory
    // marker, a friendly attack-speed aura or one of the two regeneration auras).
    let cp54_class = |row: &str| -> bool {
        if row == crate::spell::INVENTORY_ROW {
            return true;
        }
        let base = abilities.get(row).map(|(base, _)| base.as_str());
        matches!(base, Some("Arsg") | Some("ANcl") | Some("AEme") | Some("AUau") | Some("AHab"))
            || map
                .dummy_auras
                .get(&crate::spell::type_id(row))
                .is_some_and(|spec| spec.attack_speed > 0.0 || spec.life_regen > 0.0 || spec.mana_regen > 0.0)
    };
    let mut opened: Vec<String> = Vec::new();
    for raw in map.units.keys() {
        if !map.armed.contains_key(&crate::spell::type_id(raw)) || map.field(raw, "uabi").is_none() {
            continue;
        }
        if map.text(raw, "uabi").split(',').map(str::trim).any(cp54_class) {
            opened.push(raw.clone());
        }
    }
    println!("armed types: {armed} (opened by this checkpoint: {})", opened.len());
    println!("CP54_OPENED {}", opened.join(","));
    for raw in ["h049", "h08M", "h067", "h0AF", "h0CC", "h05J", "h056", "h0CG", "h04O", "h05A"] {
        let id = crate::spell::type_id(raw);
        match map.armed.get(&id) {
            Some(d) => println!(
                "{raw}: armed dmg {} cd {:.3} interval {:.3} range {} x{:.2} acquire {} auto {} rows {:?}",
                d.dmg,
                d.cd,
                d.interval(),
                d.range,
                d.attack_speed,
                d.acquire,
                d.auto_acquire,
                d.abilities.iter().map(|id| crate::spell::rawcode(*id)).collect::<Vec<_>>()
            ),
            None => {
                let rows: Vec<String> = map
                    .text(raw, "uabi")
                    .split(',')
                    .map(str::trim)
                    .filter(|row| !row.is_empty())
                    .map(|row| match armed_row(row, &abilities, &map.dummy_auras, &map.self_auras, &map.bashes, &map.orbs, &map.morphs) {
                        Ok(_) => format!("{row} ok"),
                        Err(why) => format!("{row} REFUSED ({why})"),
                    })
                    .collect();
                println!("{raw}: refused - {rows:?}");
            }
        }
    }
    for (reason, types) in &refused {
        println!("{reason}: {} types {:?}", types.len(), types);
    }
}

/// FOUNDATION checkpoint 53 report: every armed script dummy type whose swing now dispatches its
/// own on-attack handler, and the outcome of the first swing under the episode (`n=1`, the row at
/// the dummy's own point, `Caps::CP53`).
///
/// ```text
/// cargo test -p or-ordr-core --lib script_swing_cp53_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn script_swing_cp53_report() {
    use crate::spell::Body;
    let map = MapData::global().expect("map");
    let layer = map.spell_layer().expect("layer");
    let mut clean = 0;
    let mut rolled: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    let mut bare = 0;
    for (id, armed) in map.armed.clone() {
        let raw = crate::spell::rawcode(id);
        let Some(handler) = layer.handlers.get(&raw) else {
            bare += 1;
            continue;
        };
        let mut state = aura_state("h013");
        state.army.units.clear();
        lane_at(&mut state, 0.0);
        let (x, y) = crate::episode::pos_at(0.0);
        let t0 = state.game_time;
        state.script_attackers.push(ScriptAttacker {
            unit: 0,
            type_id: id,
            x,
            y,
            target: Body::Lane(0),
            target_sid: 0,
            next: t0,
            until: t0 + 3.0,
            interval: armed.interval(),
            self_attack_speed: 0.0,
            range: armed.range,
            dmg: armed.dmg,
            dice: armed.dice,
            sides: armed.sides,
            bashes: Vec::new(),
            orb: None,
            ordered: true,
        });
        let hp = state.line[0].hp;
        let mut combat = RoundCombat::new(&mut state);
        combat.tick(&mut state);
        let dealt = hp - state.line.first().map(|r| r.hp).unwrap_or(0.0);
        let plain = (armed.dmg as f64 + (1 + armed.sides) as f64 / 2.0)
            * map.type_multiplier(&raw, &map.round_unit(1).unwrap_or_default())
            * damage_scale(effective_a11s_level(21));
        if state.spell_dispatches == 0 {
            bare += 1;
            println!("{raw} {}: no dispatch, dealt {dealt}", handler.name);
        } else if state.line.is_empty() {
            clean += 1;
            println!("{raw} {}: clean, the row died (dealt {dealt:.1})", handler.name);
        } else if state.spell_rollbacks.is_empty() && state.spell_errors.is_empty() {
            clean += 1;
            println!("{raw} {}: clean, dealt {dealt:.1} (plain ~{plain:.1})", handler.name);
        } else {
            for (native, n) in &state.spell_rollbacks {
                *rolled.entry(native.clone()).or_insert(0) += *n as u32;
            }
            println!("{raw} {}: {:?} {:?}", handler.name, state.spell_rollbacks, state.spell_errors.first());
        }
    }
    println!("clean {clean}, no handler {bare}");
    println!("rollback natives: {rolled:?}");
}

/// Checkpoint 56: the engine's own attack step, one function, on the three shapes the map has.
///
/// `lane_acquire` is the exchange the lane model was missing: the target is chosen inside `uacq`,
/// the swing needs `ua1r`, and a row between the two is walked to at `umvs` until the attack range
/// covers it. The four cases below are the whole rule - inside the attack range, inside the
/// acquisition range only (walk, then arrive), outside the acquisition range (never acquired), and
/// a narrower acquisition than attack range (the row between them is not a target).
#[test]
fn the_lane_acquire_step_walks_a_row_between_the_two_ranges() {
    let me = (0.0, 0.0);
    let row = |d: f64| vec![(d, 0.0)];
    // Inside `ua1r`: the swing lands now, and the body does not move.
    let hit = lane_acquire(me, &row(300.0), 400.0, 600.0, 300.0, 0.1);
    assert_eq!(hit.target, Some(0));
    assert_eq!(hit.position, None);
    // Between `ua1r` and `uacq`: 30 units of walk this tick, no swing yet.
    let walk = lane_acquire(me, &row(500.0), 400.0, 600.0, 300.0, 0.1);
    assert_eq!(walk.target, None, "500 is outside the 400 attack range");
    assert_eq!(walk.position, Some((30.0, 0.0)), "300 units a second for a tenth, toward the row");
    // The walk converges on `ua1r` and swings on the tick it arrives.
    let mut at = me;
    let mut ticks = 0;
    loop {
        let step = lane_acquire(at, &row(500.0), 400.0, 600.0, 300.0, 0.1);
        if let Some(position) = step.position {
            at = position;
        }
        ticks += 1;
        if step.target.is_some() {
            break;
        }
        assert!(ticks < 10, "the walk never arrived");
    }
    assert_eq!(ticks, 4, "100 units of gap at 30 a tick, arriving on the fourth");
    assert!((at.0 - 100.0).abs() < 1e-9, "it stops 400 short of the row: {at:?}");
    // Outside `uacq` there is nothing to walk to.
    let none = lane_acquire(me, &row(700.0), 400.0, 600.0, 300.0, 0.1);
    assert_eq!(none.target, None);
    assert_eq!(none.position, None);
    // `uacq < ua1r`: the acquisition, not the attack range, decides (the row at 350 is inside the
    // attack range but the engine never selects it).
    let narrow = lane_acquire(me, &row(350.0), 400.0, 300.0, 300.0, 0.1);
    assert_eq!(narrow.target, None);
    // An immobile body cannot close the gap.
    let still = lane_acquire(me, &row(500.0), 400.0, 600.0, 0.0, 0.1);
    assert_eq!(still.target, None);
    assert_eq!(still.position, None);
    // The nearest row is the target, not the first one in line order.
    let two = lane_acquire(me, &[(500.0, 0.0), (390.0, 0.0)], 400.0, 600.0, 300.0, 0.1);
    assert_eq!(two.target, Some(1));
    // No rows at all.
    assert_eq!(lane_acquire(me, &[], 400.0, 600.0, 300.0, 0.1).target, None);
}

/// Checkpoint 56: the residual's own numbers, re-measured from the table in the tree.
///
/// The `advance` family carried `uacq` as an unmodelled engine step with the split written into its
/// text; this pins the split so a later change to either reader is visible. Of the 1,408 `w3u` rows,
/// 853 carry no weapon at all, 318 have `uacq == ua1r`, 134 acquire farther than they strike (the
/// walk case) and 103 acquire nearer than they strike.
#[test]
fn the_acquire_and_attack_ranges_split_the_unit_table() {
    let Some(unpack) = super::parse::find_unpack_dir() else {
        eprintln!("SKIP the_acquire_and_attack_ranges_split_the_unit_table: unpack not found");
        return;
    };
    let bytes = std::fs::read(unpack.join("war3map.w3u")).expect("w3u");
    let entries = crate::objects::read_unit_entries(&bytes).expect("w3u parses");
    let map = map();
    let (mut none, mut equal, mut wider, mut narrower) = (0, 0, 0, 0);
    for entry in &entries {
        let raw = &entry.new_id;
        // The parent-chain reading, which is what the lane model fights with under the autonomous
        // profile (`EpisodeState::make_unit`); the compat reading keeps the sentinel and would
        // count every parent-resolved row as weaponless.
        let Ok(attacker) = map.make_attacker_with(raw, crate::unit::WeaponPolicy::ParentChain) else { continue };
        if attacker.rng <= 0.0 {
            none += 1;
            continue;
        }
        // The row's own `uacq`, else the base row's `acquire` - the chain `spell_acquire_range`
        // reads, which is also what the lane step uses.
        let Some(acquire) = map.spell_acquire_range(raw) else { continue };
        let acquire = f64::from(acquire);
        if (acquire - attacker.rng).abs() < 1e-9 {
            equal += 1;
        } else if acquire > attacker.rng {
            wider += 1;
        } else {
            narrower += 1;
        }
    }
    assert_eq!((none, equal, wider, narrower), (853, 318, 134, 103));
    assert_eq!(none + equal + wider + narrower, entries.len());
}

/// Checkpoint 56: `dropped_army_hits` closed on the episode side - a script hit on a non-hero army
/// body lands on that body's own pool (its `w3u` `uhpm`, the row the presentation reads) and a
/// pool that reaches 0 is a death, the same route `KillUnit` takes.
///
/// The hit's own numbers go through [`spell_damage`]: the attack-type x defence-type row for the
/// target's `udty`, and the armour term for `DAMAGE_TYPE_NORMAL`. An army body's armour is a number
/// the port prices nowhere (no lane row deals it damage), so the armour term is 0 and the map's
/// `DefenseArmor` leaves the multiplier at 1.0 - the residual this test records is the armour, not
/// the landing.
#[test]
fn a_script_hit_on_an_army_body_lands_on_its_pool_and_kills_at_zero() {
    use crate::spell::{Body, Effect};
    let mut state = aura_state("h013");
    lane_at(&mut state, 2176.0);
    let mut combat = RoundCombat::new(&mut state);
    let uid = state.army.units[0].uid;
    let raw = state.army.units[0].raw.clone();
    let (max, _regen) = map().spell_life(&raw).expect("the map states h013's pool");
    assert!(max > 0.0);
    // A hit under the pool: the pool loses exactly the dealt amount and the unit survives.
    let hit = |amount: f32| vec![Effect::Damage { target: Body::Army(uid), amount, attack: 1, damage: 26 }];
    let small = (max / 2.0) as f32;
    combat.spell_apply(&mut state, hit(small), &mut BTreeMap::new(), 10.0, "test", None);
    let (life, _at) = state.spell_life[&uid];
    assert_eq!(life, max - f64::from(small), "the map's pool, less the hit");
    assert!(state.army_dead.is_empty(), "a hit under the pool does not kill the body");
    // A hit past the pool: 0 life and a death, before the next tick's attacks.
    combat.spell_apply(&mut state, hit(1.0e9), &mut BTreeMap::new(), 10.0, "test", None);
    assert_eq!(state.spell_life[&uid].0, 0.0);
    assert!(state.army_dead.contains(&uid), "the body left the army");
    state.reap_army_dead();
    assert!(state.army.units.is_empty());
    // A body that is no longer in the army is not a damage site at all: the effect is skipped, and
    // no number is invented for it.
    combat.spell_apply(&mut state, hit(10.0), &mut BTreeMap::new(), 10.0, "test", None);
    assert_eq!(state.spell_life[&uid].0, 0.0);
}

/// FOUNDATION checkpoint 58: the `trait` family's last **A** item - a hero army body's pool.
///
/// The engine gives a hero a pool like any other body: its type's `uhpm` plus
/// `StrHitPointBonus * STR` (and `StrRegenBonus * STR` on the rate), the two terms
/// `engine-external:warsmash-hero-attributes` states. Both halves are map data the port holds
/// (`MapData::spell_life_row` and `hero::HeroStats`), so a script hit on a hero body has somewhere
/// to land instead of being counted as dropped, and the number is the one a script-visible
/// `GetUnitState` read answers. This map sets both constants to 0 (`war3mapMisc.txt`), so the pool
/// is the type row - the arithmetic that *would* add them is pinned in `hero::tests`.
#[test]
fn a_script_hit_on_a_hero_army_body_lands_on_its_pool_and_kills_at_zero() {
    use crate::spell::{Body, Effect};
    let raw = "H0CO";
    let mut state = aura_state(raw);
    assert!(state.army.units[0].hero.is_some(), "a hero rawcode carries hero state");
    lane_at(&mut state, 2176.0);
    let mut combat = RoundCombat::new(&mut state);
    let uid = state.army.units[0].uid;
    let hero = state.army.units[0].hero.clone().expect("hero state");
    let (max, _regen) = map().spell_life_hero(raw, &hero).expect("the map states H0CO's pool");
    assert!(max > 0.0);
    let (type_max, type_regen) = map().spell_life(raw).expect("the type row behind the hero");
    assert_eq!(map().misc.str_hit_point_bonus(), 0.0);
    assert_eq!(map().misc.str_regen_bonus(), 0.0);
    assert_eq!((max, _regen), (type_max, type_regen), "this map adds no STR term");
    // A hit under the pool: the pool loses exactly the dealt amount (`spell_damage`, the one rule
    // every hit shares) and the body survives.
    let hit = |amount: f32| vec![Effect::Damage { target: Body::Army(uid), amount, attack: 1, damage: 26 }];
    let small = (max / 2.0) as f32;
    let dealt = super::combat::spell_damage(map(), small, 1, 26, raw, 0.0);
    combat.spell_apply(&mut state, hit(small), &mut BTreeMap::new(), 10.0, "test", None);
    let (life, _at) = state.spell_life[&uid];
    assert_eq!(life, max - dealt, "the hero's own pool, less the hit");
    assert!(state.army_dead.is_empty(), "a hit under the pool does not kill the body");
    // A hit past the pool: 0 life and a death, the same route `KillUnit` takes.
    combat.spell_apply(&mut state, hit(1.0e9), &mut BTreeMap::new(), 10.0, "test", None);
    assert_eq!(state.spell_life[&uid].0, 0.0);
    assert!(state.army_dead.contains(&uid), "the hero body left the army");
    state.reap_army_dead();
    assert!(state.army.units.is_empty());
}

/// The map half of the same item: every hero row `war3map.w3u` defines has a type-life row behind
/// it, so no hero body's pool is a number the port lacks.
#[test]
fn every_hero_row_the_map_defines_carries_a_pool() {
    let map = map();
    let mut heroes = 0;
    for raw in map.units.keys() {
        if !raw.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
            continue;
        }
        heroes += 1;
        let hero = map.hero_stats(raw).unwrap_or_else(|| panic!("{raw} carries hero state"));
        let row = map.spell_life_row(raw).unwrap_or_else(|| panic!("{raw} carries a type life row"));
        assert_eq!(map.spell_life_hero(raw, &hero), Some(row), "{raw}: this map adds no STR term");
        assert_eq!(map.spell_life_start(raw), Some(row), "{raw}: the starting pool is the same row");
    }
    assert_eq!(heroes, 70, "the hero-shaped rows in war3map.w3u");
}

/// FOUNDATION checkpoint 58: the `trait` residual that said "a lane row inside `aare` takes no speed
/// term" - measured against the rows the port admits.
///
/// An aura is applied by the engine to every body its `atar` names. The port admits a row only when
/// its `atar` matches the side the payload belongs to (`episode::parse::spell_dummy_auras`), so an
/// admitted **friendly** row (an `AOae` attack-speed term, an `AUau` `Uau2` rate, an `AHab` `Hab1`
/// rate, an `ACac` command term) names `friend`/`self` and never `enemies`, and an admitted
/// **enemy** row (an `AOae` movement slow, an `AHad` armour cut) names `enemies`. A lane row is
/// `Player(6)`, an enemy of every carrier the episode places, so it is not a body the friendly rows
/// name at all - the premise of the old item ("a lane row inside `aare`") is not a state the map
/// produces. What the two sides do price is pinned separately: the enemy rows on the lane walk and
/// on `lane_armor`, the friendly ones on the carrier's own swing, an army body's cadence and pool,
/// and (checkpoint 58) a script dummy's swing inside a neighbouring carrier's area.
#[test]
fn the_admitted_aura_rows_name_only_the_bodies_the_port_prices() {
    use super::data::AbilValue;
    use super::parse::{find_unpack_dir, parse_w3a};
    let map = map();
    let unpack = find_unpack_dir().expect("unpack");
    let abilities = parse_w3a(&std::fs::read(unpack.join("war3map.w3a")).expect("w3a")).expect("w3a parse");
    let mut friendly = 0;
    let mut enemy = 0;
    for (id, spec) in &map.dummy_auras {
        let raw = crate::spell::rawcode(*id);
        let (_, fields) = abilities.get(&raw).unwrap_or_else(|| panic!("{raw} is an admitted row, so a map row"));
        let own = fields
            .get(&("atar".to_owned(), 1))
            .map(AbilValue::as_str)
            .unwrap_or_default();
        let targets = if own.trim().is_empty() {
            // An `AUau`/`AHab` row that writes no `atar` takes the base row's `targs1`
            // (`air,ground,friend,self,vuln,invu`), the fallback the parser applies.
            "air,ground,friend,self,vuln,invu".to_owned()
        } else {
            own
        };
        let friendly_shape = spec.attack_speed > 0.0
            || spec.life_regen > 0.0
            || spec.mana_regen > 0.0
            || spec.damage > 0.0;
        if friendly_shape {
            friendly += 1;
            assert!(
                targets.contains("friend") || targets.contains("self"),
                "{raw}: a friendly payload on `atar` \"{targets}\""
            );
            assert!(
                !targets.contains("enemies") && !targets.contains("enemy"),
                "{raw}: a friendly payload that also names enemies: \"{targets}\""
            );
        } else {
            enemy += 1;
            assert!(spec.move_speed < 0.0 || spec.armor != 0.0, "{raw}: an enemy payload with no number");
            assert!(targets.contains("enemies"), "{raw}: an enemy payload on `atar` \"{targets}\"");
        }
    }
    // The map's own counts at this commit: 58 rows carry a friendly payload (`AOae` attack-speed,
    // `AUau`/`AHab` regeneration and `ACac` command rows) and every one of them names `friend`/`self`
    // only, so no lane row - a `Player(6)` body - is a body any of them names.
    assert_eq!(friendly, 58, "friendly aura rows admitted, none naming an enemy");
    assert!(enemy >= 1, "the enemy rows the lane prices");
}

/// FOUNDATION checkpoint 58: a **tick channel** on an army body. Checkpoint 56 gave a non-hero army
/// body its pool and checkpoint 58 the hero half, so a wave that lands on one (the map's damaging
/// blizzard has no target filter) reduces it instead of being dropped. Two ticks of `H` a second for
/// two seconds: the pool falls by two `spell_damage` amounts and a lethal channel kills the body.
#[test]
fn a_wave_channel_lands_on_an_army_bodys_pool() {
    use crate::episode::SpellDot;
    use crate::spell::{Body, ATTACK_TYPE_SPELLS};
    let raw = "H0CO";
    let mut state = aura_state(raw);
    let uid = state.army.units[0].uid;
    let hero = state.army.units[0].hero.clone().expect("hero state");
    let (max, _regen) = map().spell_life_hero(raw, &hero).expect("the map states H0CO's pool");
    let amount = (max / 4.0) as f32;
    let dealt = super::combat::spell_damage(map(), amount, ATTACK_TYPE_SPELLS, 27, raw, 0.0);
    let mut combat = RoundCombat::new(&mut state);
    let t0 = state.game_time;
    state.spell_dots.push(SpellDot {
        target: Body::Army(uid),
        key: crate::spell::body_key(Body::Army(uid)),
        next: t0,
        until: t0 + 5.0,
        interval: 0.5,
        amount,
        attack: ATTACK_TYPE_SPELLS,
        damage: 27,
    });
    combat.tick(&mut state);
    assert!(
        (state.spell_life.get(&uid).copied().unwrap_or((max, t0)).0 - (max - dealt)).abs() < 1e-6,
        "one tick lands on the hero pool"
    );
    assert!(state.army_dead.is_empty());
    // A lethal amount kills: the body leaves the army through `army_dead`.
    state.spell_life.insert(uid, (dealt / 2.0, state.game_time));
    for _ in 0..40 {
        combat.tick(&mut state);
        if state.army_dead.contains(&uid) {
            break;
        }
    }
    assert_eq!(state.spell_life[&uid].0, 0.0);
    assert!(state.army_dead.contains(&uid));
}

/// FOUNDATION checkpoint 58: a script dummy's swing step takes a **neighbouring** carrier's friendly
/// attack-speed area, and not its own (its own rows are already the `self_attack_speed` term).
#[test]
fn a_script_dummys_swing_takes_a_neighbouring_carriers_area_and_not_its_own() {
    use crate::spell::{AuraSource, Body};
    let mut state = aura_state("h0CC");
    lane_at(&mut state, 0.0);
    let (x, y) = crate::episode::pos_at(0.0);
    let t0 = state.game_time;
    // Two carriers stand on the same point: the dummy itself (VM unit 7) and a neighbour (unit 9).
    let aura = |attack_speed: f64| AuraSource {
        x,
        y,
        radius: 800.0,
        move_speed: 0.0,
        attack_speed,
        armor: 0.0,
        damage: 0.0,
        life_regen: 0.0,
        mana_regen: 0.0,
        until: f64::INFINITY,
    };
    state.spell_auras.insert(7, aura(0.45));
    state.spell_auras.insert(9, aura(0.30));
    // Its own aura (7) is excluded, the neighbour's (9) is not.
    assert!((state.spell_aura_attack_speed(x, y, t0) - 0.75).abs() < 1e-12);
    assert!((state.spell_aura_attack_speed_but(x, y, t0, Some(7)) - 0.30).abs() < 1e-12);
    // The step: interval / (1 + own rows + the neighbour's area).
    let armed = map().armed.get(&crate::spell::type_id("h0CC")).expect("an armed type").clone();
    state.script_attackers.push(ScriptAttacker {
        unit: 7,
        type_id: crate::spell::type_id("h0CC"),
        x,
        y,
        target: Body::Lane(0),
        target_sid: 0,
        next: t0,
        until: t0 + 30.0,
        interval: armed.interval(),
        self_attack_speed: 0.2,
        range: armed.range,
        dmg: armed.dmg,
        dice: armed.dice,
        sides: armed.sides,
        bashes: Vec::new(),
        orb: None,
        ordered: true,
    });
    let mut combat = RoundCombat::new(&mut state);
    combat.tick(&mut state);
    let step = state.script_attackers[0].next - t0;
    let want = armed.interval() / (1.0 + 0.2 + 0.30);
    assert!((step - want).abs() < 1e-9, "step {step} != {want}");
}

// ---------------------------------------------------------------------------
// FOUNDATION checkpoint 57: the army's own order-only actives, the phoenix volley, the orb and the
// tornado's pulse
// ---------------------------------------------------------------------------

/// The twelve bases `story_portal`'s residual named, read off the map's own rows.
///
/// Twenty-four army-shaped `w3u` rows carry one of them; **six** carry a number that lands. Every
/// other row writes 0 in its own damage field (measured, not assumed), which is why a cast of one
/// answers true and changes no number. The four carriers no modelled action can own
/// (`h0CN` `Afod`, `h0A8`/`h0BR`/`h06G`) are pinned here too: they sit on no pool, are no recipe's
/// result and the script never names their rawcode (`docs/GATES_AUDIT_20261118.md` §2.3).
#[test]
fn the_army_active_rows_are_the_ones_the_map_defines() {
    use crate::spell::{DAMAGE_TYPE_FIRE, DAMAGE_TYPE_SONIC};
    let map = map();
    // `h01G` `A0EQ`: the one damaging active - `Htb1` 10,000, `acdn` 25, `aran` 750, `amcs` 0,
    // `adur` 2 (the bolt's stun on a non-hero; it lands nowhere, see `army_cast`).
    let bolt = &map.army_actives["h01G"][0];
    assert_eq!(bolt.ability, "A0EQ");
    assert_eq!(bolt.base, "AHtb");
    assert_eq!(bolt.damage, 10_000.0);
    assert_eq!(bolt.damage_type, Some(DAMAGE_TYPE_SONIC));
    assert_eq!(bolt.cooldown, 25.0);
    assert_eq!(bolt.range, 750.0);
    assert_eq!(bolt.cost, 0.0);
    assert_eq!(bolt.stun, 2.0);
    assert!(bolt.lands() && bolt.admitted());
    // `ACfb` is the creep Fire Bolt (`code` `ANfb`), which the registered damage-type table puts
    // under **Fire**; the map's three army rows carry it and every one writes `Htb1` 0.
    for raw in ["h05O", "h08S", "h09T"] {
        let row = &map.army_actives[raw][0];
        assert_eq!(row.base, "ACfb");
        assert_eq!(row.damage_type, Some(DAMAGE_TYPE_FIRE));
        assert_eq!(row.damage, 0.0, "{raw} writes no number");
        assert!(row.admitted() && !row.lands());
    }
    // `AEfk`, `AHtc`, `AOws` and `Afod`: four, four, three and one army rows, every one 0.
    // Their bases *are* typed by the registered table - Hive 316271 puts Thunder Clap and War Stomp
    // under `Sonic`, Fan of Knives under `Enhanced` - and every army row of them writes 0, so the
    // type is carried and never used. `Afod` is the one base the table types (`Magic`) without a
    // constant this port carries, so it stays `None`; its single row writes 0 either way.
    for (raw, base, damage_type) in [
        ("h042", "AEfk", Some(crate::spell::DAMAGE_TYPE_ENHANCED)),
        ("h05A", "AEfk", Some(crate::spell::DAMAGE_TYPE_ENHANCED)),
        ("h0BG", "AEfk", Some(crate::spell::DAMAGE_TYPE_ENHANCED)),
        ("h04U", "AHtc", Some(crate::spell::DAMAGE_TYPE_SONIC)),
        ("h08G", "AHtc", Some(crate::spell::DAMAGE_TYPE_SONIC)),
        ("h0BR", "AHtc", Some(crate::spell::DAMAGE_TYPE_SONIC)),
        ("H08Y", "AOws", Some(crate::spell::DAMAGE_TYPE_SONIC)),
        ("h04P", "AOws", Some(crate::spell::DAMAGE_TYPE_SONIC)),
        ("h0CM", "AOws", Some(crate::spell::DAMAGE_TYPE_SONIC)),
        ("h0CN", "Afod", None),
    ] {
        let row = &map.army_actives[raw][0];
        assert_eq!(row.base, base, "{raw}");
        assert_eq!(row.damage, 0.0, "{raw} writes no number");
        assert_eq!(row.damage_type, damage_type, "{raw}");
        assert!(row.admitted() && !row.lands(), "{raw}");
    }
    // No army body carries `ACbz`, `AOeq` or `ANcs` at all: those three exist on script dummies
    // only, so no army cast of theirs can be ordered.
    for base in ["ACbz", "AOeq", "ANcs"] {
        assert!(
            !map.army_actives
                .values()
                .flatten()
                .any(|row| row.base == base),
            "{base} has no army carrier"
        );
    }
    // The reachability half: the four rows no pool, no recipe and no script site can produce.
    for raw in ["h0CN", "h0A8", "h0BR", "h06G"] {
        assert!(
            !map.pool("DQ").contains(&raw.to_owned()) && !map.pool("cW").contains(&raw.to_owned()),
            "{raw}"
        );
        assert!(
            map.recipes.iter().all(|(_, recipe)| recipe
                .results
                .iter()
                .all(|(result, _)| result != raw)),
            "{raw} is no recipe's result"
        );
    }
}

/// `Apxf` fires by itself: `pxf1` every `acdn` at every body inside `aare` its `atar` allows, from
/// the carrier's own point (`engine-external:phoenix-fire`). `h043`'s two rows both write 132,500 at
/// 2.13 s in 755; `h017`'s 150 at 0.2 s leaves `aare` alone and takes the base row's `Area1` 600.
#[test]
fn the_phoenix_rows_are_base_then_row() {
    let map = map();
    let pair = &map.army_phoenix["h043"];
    assert_eq!(pair.len(), 2, "two `Apxf` rows on one body: {pair:?}");
    for row in pair {
        assert_eq!(row.damage, 132_500.0);
        assert_eq!(row.radius, 755.0);
        assert!((row.cooldown - 2.13).abs() < 1e-6, "{row:?}");
    }
    let small = &map.army_phoenix["h017"][0];
    assert_eq!(small.damage, 150.0);
    assert_eq!(small.radius, 600.0, "the base row's `Area1`, the row writes no `aare`");
    assert!((small.cooldown - 0.2).abs() < 1e-6, "{small:?}");
    // The table is per row, not per base: a script dummy's `A0FE` keeps its own 1,250 at 0.09 s in
    // 1,000. It is keyed there too, and the volley only ever fires for a body in `state.army` - a
    // script dummy is not one.
    let dummy = &map.army_phoenix["e01C"][0];
    assert_eq!(dummy.damage, 1_250.0);
    assert_eq!(dummy.radius, 1_000.0);
    // The orb and the tornado, likewise.
    let orb = &map.army_orb_fires["h02D"][0];
    assert_eq!(orb.bonus, 2_500.0);
    assert_eq!(orb.radius, 225.0);
    assert_eq!(map.army_tornadoes["h03P"][0].dps, 20_000.0);
    assert_eq!(map.army_tornadoes["h03P"][0].radius, 900.0);
    assert_eq!(map.army_tornadoes["h04J"][0].dps, 100_000.0);
    assert_eq!(map.army_tornadoes["h04J"][0].radius, 750.0);
}

/// A `cast:<uid>` order is **the** missing half of the item: the engine runs an order-only ability
/// from an order, and the player is the one who orders it. The bolt lands `Htb1` as ability damage -
/// `ATTACK_TYPE_NORMAL`/`Sonic`, armour-bypassing - so the stage takes it through `A04Q`'s `Def5`
/// column.
#[test]
fn an_ordered_bolt_lands_its_number_on_the_stage() {
    use crate::spell::{ATTACK_TYPE_SPELLS, DAMAGE_TYPE_SONIC};
    let map = map();
    let config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        story_track: "cited-route".to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(500);
    state.config.profile = "autonomous".to_owned();
    state.army.units.clear();
    let mut unit = state.make_unit("h01G");
    unit.dmg = 0;
    unit.dice = 0;
    unit.sides = 1;
    state.army.add(unit).expect("army unit");
    state.levels = LevelState::default();
    state.story_hp = 1.0e12;
    let stage = state.story_stage as usize;
    let stage_raw = crate::story::STAGES[stage].unit;
    let rv = crate::story::rv_level(Difficulty::Easy);
    let uid = state.army.units[0].uid;
    let row = map.army_actives["h01G"][0].clone();
    assert!(state.order_army_cast(uid, None), "the body carries the row");
    assert_eq!(state.army_cast_orders.get(&uid), Some(&row.ability));

    let scout = RoundCombat::new(&mut state);
    let need = scout.story_need.expect("the story walk");
    drop(scout);
    let mut combat = RoundCombat::new(&mut state);
    state.story_travel = need;
    let before = state.story_hp;
    combat.tick(&mut state);
    let dealt = before - state.story_hp;
    let expected = crate::episode::spell_damage(
        map,
        row.damage as f32,
        ATTACK_TYPE_SPELLS,
        DAMAGE_TYPE_SONIC,
        stage_raw,
        state.story_armor,
    ) * crate::story::a04q_magic_taken(rv);
    assert!(expected > 0.0);
    assert!(
        (dealt - expected).abs() < 1e-3,
        "the stage took {dealt}, the bolt prices {expected}"
    );
    // The order is served once and the row's `acdn` is charged on the game clock.
    assert!(state.army_cast_orders.is_empty(), "the order is served");
    let next = state.army_kit_ready_at(uid, "A0EQ").expect("a cooldown");
    assert!((next - (state.game_time + row.cooldown)).abs() < 1e-9);
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
}

/// A cast of a row that writes **0** answers true and changes no number: `h05O`'s `A0DI` (`ACfb`,
/// `Htb1` 0, `aran` 99999) is served at the stage, is spent, and the stage loses nothing.
#[test]
fn a_zero_damage_active_is_a_cast_that_lands_nothing() {
    let config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        story_track: "cited-route".to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(500);
    state.config.profile = "autonomous".to_owned();
    state.army.units.clear();
    // `h06X`'s `A0YR` is an `AHtb` row that writes `Htb1` 0 and targets ground/organic enemies, so
    // the stage is a legal target and the cast is served - and lands nothing.
    let mut unit = state.make_unit("h06X");
    unit.dmg = 0;
    unit.dice = 0;
    unit.sides = 1;
    state.army.add(unit).expect("army unit");
    state.levels = LevelState::default();
    state.story_hp = 1.0e12;
    let uid = state.army.units[0].uid;
    assert!(state.order_army_cast(uid, Some("A0YR")));
    let scout = RoundCombat::new(&mut state);
    let need = scout.story_need.expect("the story walk");
    drop(scout);
    let mut combat = RoundCombat::new(&mut state);
    state.story_travel = need;
    let before = state.story_hp;
    combat.tick(&mut state);
    assert!((before - state.story_hp).abs() < 1e-6, "the row writes no number");
    assert!(state.army_cast_orders.is_empty(), "the cast is still served and spent");
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
}

/// The phoenix volley on an army body: `h017`'s 150 every 0.2 s from the carrier's own point at
/// every body inside 600 - the stage included once the story contact is open - priced as the
/// carrier's own attack (armour applies, `ua1t` through the parent chain).
#[test]
fn an_army_phoenix_fires_from_its_carriers_own_point() {
    let map = map();
    let config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        story_track: "cited-route".to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(500);
    state.config.profile = "autonomous".to_owned();
    state.army.units.clear();
    let mut unit = state.make_unit("h017");
    unit.dmg = 0;
    unit.dice = 0;
    unit.sides = 1;
    state.army.add(unit).expect("army unit");
    state.levels = LevelState::default();
    state.story_hp = 1.0e12;
    let stage = state.story_stage as usize;
    let stage_raw = crate::story::STAGES[stage].unit;
    let rv = crate::story::rv_level(Difficulty::Easy);
    let row = map.army_phoenix["h017"][0].clone();
    // The carrier stands at the stage body's own point, so the volley covers it; the round's line
    // rows are far away at their track positions.
    let layer = map.spell_layer().expect("the layer");
    let stage_point = (f64::from(layer.stage_xy.0), f64::from(layer.stage_xy.1));
    state.army.units[0].position = stage_point;
    let scout = RoundCombat::new(&mut state);
    let need = scout.story_need.expect("the story walk");
    drop(scout);
    let mut combat = RoundCombat::new(&mut state);
    state.story_travel = need;
    let before = state.story_hp;
    combat.tick(&mut state);
    let dealt = before - state.story_hp;
    let amount = row.damage
        * crate::misc::armor_multiplier_with(state.story_armor, map.misc.defense_armor())
        * map.type_multiplier("h017", stage_raw);
    let expected = crate::story::stage_damage(
        amount,
        rv,
        crate::story::incoming_for_attack_type(&map.attack_type("h017")),
    );
    assert!(expected > 0.0);
    assert!(
        (dealt - expected).abs() < 1e-3,
        "the stage took {dealt}, the volley prices {expected}"
    );
    // One `acdn` later the volley fires again; the clock is the game clock.
    let uid = state.army.units[0].uid;
    let next = state.army_kit_ready_at(uid, &row.ability).expect("a cadence");
    assert!((next - (state.game_time + row.cooldown)).abs() < 1e-9);
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
}

/// The tornado's pulse is **building-only** (`engine-external:tornado-damage`), and the episode
/// holds no building: the live stage body (`nfgo`) is not one, and no round unit or boss is. The
/// pulse is therefore priced and lands nowhere - the shape a zero-damage row already takes.
#[test]
fn the_tornado_pulse_lands_on_a_building_and_the_episode_holds_none() {
    let map = map();
    // The stage body's own classification.
    let stage_raw = crate::story::STAGES[0].unit;
    assert!(
        !crate::episode::body_is_structure(map, stage_raw),
        "the stage is {stage_raw}"
    );
    // Every round unit and boss the map defines.
    for round in 1..=65u32 {
        if let Ok(raw) = map.round_unit(round) {
            assert!(
                !crate::episode::body_is_structure(map, &raw),
                "round {round} is {raw}"
            );
        }
        if let Ok(raw) = map.boss_id(round) {
            assert!(
                !crate::episode::body_is_structure(map, &raw),
                "boss {round} is {raw}"
            );
        }
    }
    // The rows themselves are what the pulse reads.
    assert_eq!(map.army_tornadoes["h03P"][0].ability, "A0BQ");
    assert_eq!(map.army_tornadoes["h04J"][0].ability, "A0WJ");
}

/// An orb's `Idam` rides the carrier's swing: `h02D`'s 2,500 joins `base` before every multiplier,
/// so a zero-damage carrier still deals the orb's number - and the splash finds no neighbour in a
/// line that holds one row.
#[test]
fn an_orb_adds_its_bonus_to_every_swing() {
    let map = map();
    assert_eq!(crate::episode::army_orb_bonus(map, "h02D"), 2_500.0);
    assert_eq!(crate::episode::army_orb_bonus(map, "h01G"), 0.0);
    let config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        story_track: "cited-route".to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(500);
    state.config.profile = "autonomous".to_owned();
    state.army.units.clear();
    let mut unit = state.make_unit("h02D");
    unit.dmg = 0;
    unit.dice = 0;
    unit.sides = 1;
    state.army.add(unit).expect("army unit");
    state.levels = LevelState::default();
    state.story_hp = 1.0e12;
    let stage = state.story_stage as usize;
    let stage_raw = crate::story::STAGES[stage].unit;
    let rv = crate::story::rv_level(Difficulty::Easy);
    let scout = RoundCombat::new(&mut state);
    let need = scout.story_need.expect("the story walk");
    drop(scout);
    let mut combat = RoundCombat::new(&mut state);
    state.story_travel = need;
    let before = state.story_hp;
    combat.tick(&mut state);
    let dealt = before - state.story_hp;
    let expected = crate::story::stage_damage(
        2_500.0
            * crate::misc::armor_multiplier_with(state.story_armor, map.misc.defense_armor())
            * map.type_multiplier("h02D", stage_raw),
        rv,
        crate::story::incoming_for_attack_type(&map.attack_type("h02D")),
    );
    assert!(expected > 0.0);
    assert!(
        (dealt - expected).abs() < 1e-3,
        "the stage took {dealt}, the orb prices {expected}"
    );
    assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
}

/// Checkpoint 59: a lane row's own `uhpr`/`uhrt` regeneration is charged on the round tick.
///
/// The lane model had no regeneration term at all - `row.hp` only ever fell - so a boss that
/// survived a tick healed nothing while the engine credits its rate every frame. Four of the 68
/// raws the lane spawns carry a nonzero rate (`tests/diagnostic/diag_lane_row_terms.rs`); the table
/// below is that measurement, read back through the map's own `war3map.w3u` rows.
#[test]
fn a_lane_row_regenerates_at_its_own_rate_on_the_round_tick() {
    let map = map();
    let mut raws: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for round in 1..=65u32 {
        for difficulty in Difficulty::ALL {
            for (raw, _, _, _) in map.round_spawn_units(round, difficulty).unwrap_or_default() {
                raws.insert(raw);
            }
        }
    }
    assert_eq!(raws.len(), 68, "the distinct raws the lane spawns");
    let regen_rows: Vec<(String, f64)> = raws
        .iter()
        .filter_map(|raw| map.spell_life(raw).map(|(_, regen)| (raw.clone(), regen)))
        .filter(|(_, regen)| *regen > 0.0)
        .collect();
    assert_eq!(
        regen_rows,
        vec![
            ("o001".to_owned(), 50_000.0),
            ("o026".to_owned(), 45_000.0),
            ("o02B".to_owned(), 50_000.0),
            ("o02C".to_owned(), 50_000.0),
        ],
        "the map's four regenerating lane rows, read from `uhpr`/`uhrt`"
    );
    let (boss_raw, rate) = regen_rows[0].clone();
    let round = (1..=65u32)
        .find(|round| {
            map.round_spawn_units(*round, Difficulty::Easy)
                .unwrap_or_default()
                .iter()
                .any(|(raw, _, _, _)| *raw == boss_raw)
        })
        .expect("the round that spawns it");
    let mut state = map_rule_state(Difficulty::Easy);
    // `map_rule_state` keeps Golden's `compat` profile; the regeneration is autonomous-only.
    state.config.profile = "autonomous".to_owned();
    state.round = round;
    state.army.units.clear();
    let mut combat = RoundCombat::new(&mut state);
    let dt = combat.dt;
    while state.line.is_empty() {
        combat.tick(&mut state);
    }
    let index = state
        .line
        .iter()
        .position(|row| row.boss_raw.as_deref() == Some(boss_raw.as_str()))
        .or_else(|| {
            // A wave body carries no `boss_raw`; the row is still the round's own unit.
            state
                .line
                .iter()
                .position(|_| true)
                .filter(|_| map.round_unit(round).ok().as_deref() == Some(boss_raw.as_str()))
        })
        .expect("the row spawned");
    let pool = state.line[index].hp;
    assert_eq!(state.line[index].max_hp, pool, "the spawn pool is the cap");
    assert_eq!(state.line[index].regen, rate);
    assert_eq!(
        map.spawn_row(&boss_raw, Difficulty::Easy).map(|(_, hp, _, _)| hp),
        Ok(pool),
        "the spawn pool is the type's `uhpm` with the rung's line upgrades applied, and the rate \
         itself is unscaled: the map's hp upgrade adds a hit-point percentage (`rhpo`), not a \
         regeneration term"
    );
    // A hit the row survives is healed back at its own rate plus `A12E` (+500,000/s on R55/60/65
    // bosses, `:52249`) for one tick.
    let expected_rate = rate + if state.line[index].has_boss_auras { 500_000.0 } else { 0.0 };
    state.line[index].hp = pool - 1_000_000.0;
    let before = state.line[index].hp;
    combat.tick(&mut state);
    let healed = state.line[index].hp - before;
    assert!(
        (healed - expected_rate * dt).abs() < 1e-6,
        "one {dt} s tick credits {expected_rate}/s, got {healed}"
    );
    // The rate caps at the spawn pool and never overfills it.
    state.line[index].hp = pool - expected_rate * dt / 2.0;
    combat.tick(&mut state);
    assert_eq!(state.line[index].hp, pool, "regeneration stops at `max_hp`");
}

/// The other half of the same change: `compat` keeps a rate of 0 on every row, so the frozen
/// golden replay cannot move.
#[test]
fn the_compat_profile_charges_no_lane_regeneration() {
    let mut state = map_rule_state(Difficulty::Easy);
    state.round = 10;
    let mut combat = RoundCombat::new(&mut state);
    let mut ticks = 0;
    while state.line.is_empty() && ticks < 100 {
        combat.tick(&mut state);
        ticks += 1;
    }
    assert_eq!(state.line.len(), 1, "the round's first body spawned");
    assert_eq!(state.line[0].regen, 0.0, "compat reads no `uhpr`");
}

/// Checkpoint 59: every one of the 72 `SKILL_ROWS` proc rows records the `ATTACK_TYPE_*` its own
/// call site pays it with, and the cited line in `war3map-recovered.j` really carries that
/// constant.
///
/// The extractor that built the table read the damage argument but never the attack-type argument,
/// so the gate carried "the 72 rows carry no `ATTACK_TYPE_*`" for three checkpoints. The two
/// arguments sit next to each other at every site: `aVo(unit, target, amount, lo, hi, attack,
/// damage)` (:4479) and `UnitDamagePointLoc(who, delay, radius, loc, amount, attack, damage)`
/// through `IHo` (:5325). Pinning the lines (not just the table) is what keeps the row's number and
/// its type tied to the same site.
#[test]
fn the_skill_rows_attack_types_are_their_call_sites() {
    use crate::misc::AttackKind;
    let script = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../waves/ordr-2331-rules/unpack")
            .join(crate::unpack::SCRIPT_FILE),
    )
    .expect("the recovered script");
    let lines: Vec<&str> = script.lines().collect();
    let map = map();
    // Every row of the table states a type, and that type is a JASS attack type the engine knows.
    let mut seen = std::collections::BTreeSet::new();
    for (unit, row) in crate::episode::data::SKILL_ROWS {
        let attack = row.attack.expect(unit);
        assert!(
            AttackKind::from_jass(attack).is_some(),
            "{unit}: {attack} is not an ATTACK_TYPE_* constant"
        );
        assert!(
            map.skills[*unit].attack.as_deref() == Some(attack),
            "{unit}: the table and the catalog disagree"
        );
        seen.insert(unit);
    }
    assert_eq!(seen.len(), 72, "all 72 proc rows");
    for (unit, line, attack, kind) in crate::episode::data::SKILL_ATTACK_CITES {
        let text = lines
            .get(*line as usize - 1)
            .unwrap_or_else(|| panic!("{unit}: line {line} is past the end of the script"));
        assert!(
            text.contains(attack),
            "{unit} ({kind}) cites line {line}, which does not carry {attack}: {text}"
        );
        assert!(
            text.trim_start().starts_with("call ")
                || text.contains("aVo(")
                || text.contains("IHo(")
                || text.contains("UnitDamagePoint"),
            "{unit} ({kind}) cites line {line}, which is not a damage call: {text}"
        );
    }
}

/// The attack type reaches the number. The deciding piece is the constant mapping: a JASS
/// `ATTACK_TYPE_NORMAL` is the object editor's `spells` column and `ATTACK_TYPE_MELEE` is its
/// `normal` (`engine-external:ability-damage-type`), and the map's own `DamageBonus*` rows separate
/// the two often enough that the factor is a number, not a label.
#[test]
fn a_proc_rows_attack_type_multiplies_the_lane_defence_row() {
    use crate::misc::AttackKind;
    let map = map();
    assert_eq!(
        AttackKind::from_jass("ATTACK_TYPE_NORMAL"),
        Some(AttackKind::Spells),
        "`ATTACK_TYPE_NORMAL` is `CAttackType.SPELLS`, not the melee row"
    );
    assert_eq!(
        AttackKind::from_jass("ATTACK_TYPE_MELEE"),
        Some(AttackKind::Normal),
        "the object editor's `normal` is `ATTACK_TYPE_MELEE`"
    );
    // `H09D` pays its 400,000 with ATTACK_TYPE_CHAOS; `H097`'s 2,250,000 is ATTACK_TYPE_NORMAL
    // (`spells`), and the two calls are the rows' own (:37142 and :13847).
    assert_eq!(map.skills["H09D"].attack.as_deref(), Some("ATTACK_TYPE_CHAOS"));
    assert_eq!(map.skills["H097"].attack.as_deref(), Some("ATTACK_TYPE_NORMAL"));
    // `n002` (alabasta) is `fort`: the map's `DamageBonusSpells` column is 0.90 there while
    // `DamageBonusChaos` is 1.00, so the two rows' own attack types price differently on one body.
    let spells = map.type_multiplier_kind(AttackKind::from_jass("ATTACK_TYPE_NORMAL"), "n002");
    let chaos = map.type_multiplier_kind(AttackKind::from_jass("ATTACK_TYPE_CHAOS"), "n002");
    assert_eq!(spells, 0.90, "DamageBonusSpells' fortified column");
    assert_eq!(chaos, 1.0, "DamageBonusChaos' fortified column");
    assert_ne!(spells, chaos, "the factor is a number, not a label");
    // The lane row's own defence type resolves, which is what the per-row factor needs.
    for round in 1..=65u32 {
        let Ok(raw) = map.round_unit(round) else {
            continue;
        };
        assert!(
            map.defense_kind(&raw).is_some(),
            "round {round}'s {raw} has no defence type, so no factor could be read"
        );
    }
}

/// FOUNDATION 2026-11-19: a stage that falls inside the tick's army loop ends the tick's story
/// phase, so the loop never re-reads the stage table at an index that has moved.
///
/// Run #44464977752 (`easy/off`, 16 episodes per update, update 7 of 40) landed the last stage's
/// killing hit on the *spell* side of an attacker's swing, inside the loop: `story_stage` went to
/// `STAGES.len()`, `damage_story_at` then refused (it guards the same bound), so the loop's own
/// `killed` flag stayed false, the next attacker read `STAGES[14]` for its armour scaling, and the
/// process died with `index out of bounds: the len is 14 but the index is 14`.
#[test]
fn a_stage_that_falls_inside_the_army_loop_ends_the_story_phase() {
    let config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        story_track: "cited-route".to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(500);
    assert!(state.story_enabled() && state.story_pending < 0);
    let tick_stage = state.story_stage;
    assert!(
        story_phase_open(&state, tick_stage),
        "the stage the tick started on is the one it fights"
    );
    // The last completion (`damage_story_at`'s `13` arm): no body remains to index.
    state.story_stage = crate::story::STAGES.len() as i64;
    assert!(
        !story_phase_open(&state, tick_stage),
        "the last completion closes the phase"
    );
    // A mid-track completion on god/nightmare parks the phase on the Egghead timer instead of
    // advancing the walk, so `story_pending` closes it just the same.
    state.story_stage = tick_stage;
    state.story_pending = 13;
    assert!(
        !story_phase_open(&state, tick_stage),
        "a pending completion closes the phase"
    );
    // ... and the next tick's walk is the new stage, which opens again.
    state.story_pending = -1;
    state.story_stage = tick_stage + 1;
    assert!(story_phase_open(&state, tick_stage + 1));
}

#[test]
fn spell_world_stamps_a911_on_mission_boss_and_a04r_amplifies_lane_and_stage_magic() {
    use crate::spell::{lane_key, stage_body_key, type_id, Body, Effect, A04R, ATTACK_TYPE_SPELLS, DAMAGE_TYPE_UNIVERSAL};

    // 1. Mission boss (`o00J` Burgess) gets `A911` (not `A902`) and `type_id == o00J` in `spell_world`.
    let mut state = aura_state("h03M");
    state.mission_techs.insert("R00I".to_owned());
    assert!(state.buy_mission("H0AO"));
    let layer = state.map.spell_layer().expect("layer");
    let combat = RoundCombat::new(&mut state);
    let world = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 0.0);
    let burgess = world.iter().find(|u| u.body == Body::Lane(0)).expect("Burgess");
    assert_eq!(burgess.type_id, type_id("o00J"));
    assert!(burgess.abilities.get(&type_id("A911")).copied().unwrap_or(0) > 0);
    assert!(!burgess.abilities.contains_key(&type_id("A902")));

    // 2. `spell_apply` with `A04R` lv26 (`isr2 = -0.25`) amplifies magic damage by `1.25x` on BOTH
    // `Body::Lane` and `Body::Stage` (NOT `0.75x`).
    let mut plain = aura_state("h003");
    plain.config.story_track = "cited-route".to_owned();
    plain.story_spawn(0);
    lane_at(&mut plain, 2176.0);
    let mut c_plain = RoundCombat::new(&mut plain);
    let mut lane_plain = BTreeMap::new();
    let hp_stage_0 = plain.story_hp;
    c_plain.spell_apply(
        &mut plain,
        vec![
            Effect::Damage { target: Body::Lane(0), amount: 100_000.0, attack: ATTACK_TYPE_SPELLS, damage: DAMAGE_TYPE_UNIVERSAL },
            Effect::Damage { target: Body::Stage, amount: 10_000.0, attack: ATTACK_TYPE_SPELLS, damage: DAMAGE_TYPE_UNIVERSAL },
        ],
        &mut lane_plain,
        0.0,
        "plain",
        None,
    );
    let stage_plain = hp_stage_0 - plain.story_hp;

    let mut amp = aura_state("h003");
    amp.config.story_track = "cited-route".to_owned();
    amp.story_spawn(0);
    lane_at(&mut amp, 2176.0);
    let lkey = lane_key(0, amp.line[0].sid);
    amp.spell_ability_levels.entry(lkey).or_default().insert(A04R, 26);
    amp.spell_ability_levels.entry(stage_body_key(0)).or_default().insert(A04R, 26);
    let mut c_amp = RoundCombat::new(&mut amp);
    let mut lane_amp = BTreeMap::new();
    let hp_stage_1 = amp.story_hp;
    c_amp.spell_apply(
        &mut amp,
        vec![
            Effect::Damage { target: Body::Lane(0), amount: 100_000.0, attack: ATTACK_TYPE_SPELLS, damage: DAMAGE_TYPE_UNIVERSAL },
            Effect::Damage { target: Body::Stage, amount: 10_000.0, attack: ATTACK_TYPE_SPELLS, damage: DAMAGE_TYPE_UNIVERSAL },
        ],
        &mut lane_amp,
        0.0,
        "amp",
        None,
    );
    let stage_amp = hp_stage_1 - amp.story_hp;

    assert!(
        (lane_amp[&0] - lane_plain[&0] * 1.25).abs() < 1e-3,
        "A04R lv26 must deal 1.25x on Body::Lane: {} vs {}",
        lane_amp[&0],
        lane_plain[&0] * 1.25
    );
    assert!(
        (stage_amp - stage_plain * 1.25).abs() < 1e-3,
        "A04R lv26 must deal 1.25x on Body::Stage: {} vs {}",
        stage_amp,
        stage_plain * 1.25
    );
}
