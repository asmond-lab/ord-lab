use or_ordr_core::episode::{run_round, EpisodeConfig, EpisodeState, RoundCombat};

fn state_with(profile: &str, seed: u64) -> EpisodeState {
    let config = EpisodeConfig {
        profile: profile.to_owned(),
        control_mode: "policy".to_owned(),
        auto_research: false,
        auto_shop: false,
        wisp_track: "held".to_owned(),
        step_mode: "round".to_owned(),
        story_track: "cited-route".to_owned(),
        seed,
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(seed);
    state
}

fn seed_lane(state: &mut EpisodeState, count: usize, hp: f64) {
    state.line.clear();
    for i in 0..count {
        state.line.push(or_ordr_core::episode::LaneRow {
            hp,
            armor: 0.0,
            speed: 0,
            position: (i as f64) * 40.0,
            boss_raw: None,
            a11s: 0,
            a9a1: 1,
            a04m: 0,
            a11y: Default::default(),
            max_hp: 0.0,
            sid: 0,
        });
    }
}

fn army_with_carrier(state: &mut EpisodeState, level: u32) {
    state.army.units.clear();
    let mut unit = state.make_unit("h0C8");
    // Drop A0QF and A0VI so the carrier attacks on its own cooldown. A0QF pins the interval to a flat
    // 1.0 s and A0VI adds +500% attack speed, either of which lets several attacks land inside one
    // round and makes the per-round counter reading unreadable.
    for drop in ["A0QF", "A0VI"] {
        unit.static_abilities.retain(|entry| entry != drop);
    }
    if level == 0 {
        unit.static_abilities.retain(|entry| entry != "A0II");
        unit.abilities.remove("A0II");
    } else {
        unit.ability_levels.insert("A0II".to_owned(), level);
    }
    state.army.add(unit).expect("army slot");
}

fn tick(state: &mut EpisodeState) {
    run_round(state);
}

/// One attack window against the seeded row only: the row sits at `LC` (2176.0, in range at
/// t = 0, see [`first_attack_interval`]) and the combat runs to t = 0.05, so exactly the first
/// attack lands. A whole `run_round` also spawns the round's waves and the story body, and which
/// of those the carrier hits depends on the lane damage model (FOUNDATION checkpoint 11 moved it
/// to the map's `DefenseArmor` and damage table), so the per-hit claims below are measured here.
fn one_attack(state: &mut EpisodeState) {
    state.line[0].position = 2176.0;
    let mut combat = RoundCombat::new(state);
    combat.advance_to(state, 0.05);
}

/// One 0.1 s tick at t = 0, which is enough for the first attack and its cooldown charge.
/// The row sits at the first loop segment's length (2176.0), which is exactly `LC`, so the
/// seeded target is in range at t = 0.
fn first_attack_interval(state: &mut EpisodeState) -> f64 {
    seed_lane(state, 1, 1.0e12);
    state.line[0].position = 2176.0;
    let mut combat = RoundCombat::new(state);
    combat.advance_to(state, 0.05);
    state.army.units[0].ready
}

#[test]
fn the_level_two_counter_advances_and_resets_on_the_finisher() {
    let mut state = state_with("autonomous", 700);
    army_with_carrier(&mut state, 2);
    assert_eq!(state.army.units[0].a0ii_hits, 0, "fresh carrier");

    seed_lane(&mut state, 1, 1.0e12);
    let mut seen = Vec::new();
    for _ in 0..5 {
        state.line[0].hp = 1.0e12;
        state.army.units[0].ready = 0.0;
        one_attack(&mut state);
        seen.push(state.army.units[0].a0ii_hits);
    }
    // One lane hit per window (see `one_attack`): hits 1-3 count up, the fourth is the finisher
    // and resets, the fifth starts the next cycle. The earlier whole-round reading counted every
    // lane hit a round produced (the first round lands dozens against spawned waves), so its values
    // tracked the wave/story outcome rather than one hit per step.
    assert_eq!(
        seen,
        vec![1, 2, 3, 0, 1],
        "the counter cycles one per hit and the fourth lands the finisher, which resets it"
    );
}

#[test]
fn a_level_one_carrier_never_advances_the_counter() {
    let mut state = state_with("autonomous", 701);
    army_with_carrier(&mut state, 1);
    seed_lane(&mut state, 1, 1.0e12);
    for _ in 0..5 {
        state.line[0].hp = 1.0e12;
        state.army.units[0].ready = 0.0;
        tick(&mut state);
        assert_eq!(state.army.units[0].a0ii_hits, 0);
    }
}

#[test]
fn a_level_one_carrier_deals_more_damage_than_the_same_carrier_without_it() {
    let damage_with = |level: u32| {
        let mut state = state_with("autonomous", 702);
        army_with_carrier(&mut state, level);
        state.army.units[0].ready = 0.0;
        tick(&mut state);
        state
            .combat_log
            .iter()
            .map(|hit| f64::from(hit.damage))
            .sum::<f64>()
    };
    let rider = damage_with(1);
    let bare = damage_with(0);
    assert!(
        rider > bare,
        "the A0II rider must add damage on top of the plain attack: {rider} vs {bare}"
    );
    assert!(
        rider - bare >= 300_000.0 * 0.9,
        "the level-1 rider alone pays 300000 per hit over 550 radius; delta was {}",
        rider - bare
    );
}

#[test]
fn compat_pays_no_rider_even_with_the_ability_present() {
    let mut compat = state_with("compat", 702);
    army_with_carrier(&mut compat, 1);
    compat.army.units[0].ready = 0.0;
    tick(&mut compat);
    assert_eq!(
        compat.army.units[0].a0ii_hits, 0,
        "compat never advances the counter, so the oracle's golden replay stays bit-identical"
    );
}

#[test]
fn a_carrier_without_the_ability_pays_no_rider() {
    let mut state = state_with("autonomous", 703);
    army_with_carrier(&mut state, 0);
    seed_lane(&mut state, 1, 1.0e12);
    for _ in 0..2 {
        state.line[0].hp = 1.0e12;
        state.army.units[0].ready = 0.0;
        tick(&mut state);
    }
    assert_eq!(state.army.units[0].a0ii_hits, 0);
}

#[test]
fn an_a0iw_carrier_pays_more_over_a_long_fight_and_compat_pays_none() {
    let damage_with = |profile: &str, ability: bool| {
        let mut state = state_with(profile, 704);
        state.army.units.clear();
        let mut unit = state.make_unit("h05C");
        if ability {
            unit.abilities.insert("A0IW".to_owned());
        } else {
            unit.abilities.remove("A0IW");
            unit.static_abilities.retain(|entry| entry != "A0IW");
        }
        state.army.add(unit).expect("army slot");
        state.rng = or_ordr_core::episode::PyRandom::new(11);
        state.shared = or_ordr_core::rng::SharedOi::new(1);
        seed_lane(&mut state, 1, 1.0e12);
        for _ in 0..200 {
            if state.line.is_empty() {
                break;
            }
            state.line[0].hp = 1.0e12;
            state.army.units[0].ready = 0.0;
            one_attack(&mut state);
        }
        state
            .combat_log
            .iter()
            .map(|hit| f64::from(hit.damage))
            .sum::<f64>()
    };

    let with_proc = damage_with("autonomous", true);
    let without = damage_with("autonomous", false);
    assert!(
        with_proc > without,
        "the A0IW royal proc must add damage over 200 attack ticks: {with_proc} vs {without}"
    );

    let compat = damage_with("compat", true);
    assert!(
        (compat - damage_with("compat", false)).abs() < 1.0,
        "compat never rolls the royal proc, so the golden replay stays bit-identical"
    );
}

#[test]
fn a0vq_adds_its_25000_attack_and_a0iw_adds_25_percent_attack_speed() {
    let measure = |ability: Option<&str>| {
        let mut state = state_with("autonomous", 705);
        state.army.units.clear();
        let mut unit = state.make_unit("h05C");
        if let Some(raw) = ability {
            unit.abilities.insert(raw.to_owned());
        }
        state.army.add(unit).expect("army slot");
        seed_lane(&mut state, 1, 1.0e12);
        state.army.units[0].ready = 0.0;
        run_round(&mut state);
        let dealt: f64 = state
            .combat_log
            .iter()
            .map(|hit| f64::from(hit.damage))
            .sum();
        (state.combat_log.len(), dealt)
    };

    let (_, bare_damage) = measure(None);
    let (_, attack_damage) = measure(Some("A0VQ"));
    assert!(
        attack_damage - bare_damage >= 25_000.0 * 0.9,
        "A0VQ carries Iatt@1 = 25000, so the attack must rise by that much; {} vs {}",
        attack_damage,
        bare_damage
    );

    // The attack clock is `episode::attack_interval`; a whole round's hit count no longer isolates
    // it, because since FOUNDATION checkpoint 30 the map's own on-attack handler runs for `h05C`
    // (`xQo` :76893, `UnitDamagePointLoc` 250000 in 650 around the row plus the delayed `IHo`), and
    // its damage lands in the same `combat_log`. Compare the cooldown one attack spends instead, the
    // way `episode::tests::one_piece_attack_speed_aura_shortens_the_attack_interval` reads it.
    let spent = |ability: Option<&str>| -> f64 {
        let mut state = state_with("autonomous", 705);
        state.army.units.clear();
        let mut unit = state.make_unit("h05C");
        if let Some(raw) = ability {
            unit.abilities.insert(raw.to_owned());
        }
        state.army.add(unit).expect("army slot");
        seed_lane(&mut state, 1, 1.0e12);
        state.army.units[0].ready = 0.0;
        let mut combat = RoundCombat::new(&mut state);
        combat.advance_to(&mut state, 0.5);
        state.army.units[0].ready
    };
    let bare_ready = spent(None);
    assert!(bare_ready > 0.0, "the unit must attack and spend a cooldown");
    let fast_ready = spent(Some("A0IW"));
    assert!(
        fast_ready < bare_ready,
        "A0IW carries Isx1@1 = 0.25, so the cooldown it spends must be shorter: {fast_ready} vs {bare_ready}"
    );
    let ratio = bare_ready / fast_ready;
    assert!(
        (ratio - 1.25).abs() < 0.02,
        "the cooldown must shrink by the 25% Isx1 grants: {bare_ready} / {fast_ready} = {ratio}"
    );
}

#[test]
fn an_a0qf_carrier_attacks_every_second_even_with_an_attack_speed_bonus() {
    let mut state = state_with("autonomous", 706);
    state.army.units.clear();
    let unit = state.make_unit("h0C8");
    assert!(
        unit.has_ability("A0QF"),
        "the w3u h0C8 uabi row carries A0QF"
    );
    state.army.add(unit).expect("army slot");
    // The unit's own ua1c is 5.0, and a +100% item attack speed would halve it to 2.5 s. A0QF's
    // wts ubertip pins the interval at one attack per second and ignores both terms.
    state.item_as = 1.0;
    let interval = first_attack_interval(&mut state);
    assert_eq!(
        interval, 1.0,
        "A0QF must hold a flat 1.0 s interval regardless of ua1c, item_as or A0VI"
    );
}

#[test]
fn compat_ignores_a0qf_and_a0vi_so_the_golden_replay_stays_bit_identical() {
    let mut state = state_with("compat", 707);
    state.army.units.clear();
    let unit = state.make_unit("h0C8");
    assert!(unit.has_ability("A0QF") && unit.has_ability("A0VI"));
    state.army.add(unit).expect("army slot");
    state.item_as = 1.0;
    let interval = first_attack_interval(&mut state);
    assert_eq!(
        interval, 2.5,
        "compat keeps ua1c/(1 + item_as) = 5.0/2 and never applies the ability rows"
    );
}

#[test]
fn a0vi_grants_its_500_percent_attack_speed_under_autonomous() {
    let measure = |raw: Option<&str>| {
        let mut state = state_with("autonomous", 708);
        state.army.units.clear();
        let mut unit = state.make_unit("h05C");
        if let Some(raw) = raw {
            unit.abilities.insert(raw.to_owned());
        }
        state.army.add(unit).expect("army slot");
        first_attack_interval(&mut state)
    };

    let bare = measure(None);
    let fast = measure(Some("A0VI"));
    assert!(bare > 0.7 && bare < 0.75, "h05C ua1c is 0.74: {bare}");
    assert!(
        (fast * 6.0 - bare).abs() < 1.0e-6,
        "A0VI carries Isx1@1 = 5.0, so it divides the interval by 6: {fast} vs {bare}"
    );
}
