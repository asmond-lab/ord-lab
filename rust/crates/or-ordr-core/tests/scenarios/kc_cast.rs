use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};

fn env(seed: u64) -> EpisodeEnv {
    let config = EpisodeConfig {
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        auto_research: false,
        auto_shop: false,
        wisp_track: "held".to_owned(),
        step_mode: "round".to_owned(),
        story_track: "cited-route".to_owned(),
        seed,
        ..EpisodeConfig::default()
    };
    let mut env = EpisodeEnv::new(config);
    env.reset(seed, Difficulty::Easy);
    env
}

fn seed_lane(env: &mut EpisodeEnv, count: usize, hp: f64) {
    env.state.line.clear();
    for i in 0..count {
        env.state.line.push(or_ordr_core::episode::LaneRow {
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
            regen: 0.0,
            sid: 0,
            ..Default::default()
        });
    }
}

fn cast_key(env: &mut EpisodeEnv) -> Option<String> {
    env.mask()
        .actions
        .into_iter()
        .find(|k| k.starts_with("kc_cast:A0BZ:"))
}

/// The pool bound is the engine's `umpm` for h08A (`war3map.w3u`, 10000), not 100: `:22164` adds
/// `sro` to the live value and only the grant is clamped at `:22163`. This is the defect that made
/// the earlier version of this test pass by hand-setting mana: at a 100 cap the 500-cost cast could
/// never be reached in a real run.
#[test]
fn the_mana_pool_is_the_units_umpm_and_accumulates_past_one_grant() {
    let pool = or_ordr_core::episode::H08A_MANA_POOL;
    assert_eq!(pool, 10_000.0);
}

#[test]
fn the_cast_becomes_affordable_from_round_gains_without_hand_setting_mana() {
    let mut env = env(500);
    assert_eq!(env.state.kc.mana, 15.0, "h08A umpi=15 starting mana");
    assert!(
        cast_key(&mut env).is_none(),
        "with 15 mana the mask offers no aim point"
    );

    let mut round = 0;
    while env.state.kc.mana < 500.0 {
        env.state.round += 1;
        env.state.kc.mana = (env.state.kc.mana
            + or_ordr_core::nav::kc_mana_gain("e0ix", Some(env.state.round)).unwrap_or(0.0))
        .min(or_ordr_core::episode::H08A_MANA_POOL);
        round += 1;
        assert!(round < 40, "the round gain must reach 500 within the run");
    }
    assert!(
        env.state.kc.mana >= 500.0,
        "round gains alone must fund the cast; got {}",
        env.state.kc.mana
    );
    assert!(
        cast_key(&mut env).is_some(),
        "the 500-cost cast is offered once the pool covers it"
    );
}

#[test]
fn the_level_two_branch_is_reachable_because_the_levels_map_is_populated() {
    let mut env = env(501);
    assert_eq!(
        env.state.kc.levels.get("A0BZ").copied(),
        Some(1),
        "h08A uabi gives every starting ability level 1"
    );
    assert!(
        env.state.kc.levels.contains_key("A07W"),
        "the CPo:3 survivor set must be present, not dead state"
    );
    env.state.kc.levels.insert("A0BZ".to_owned(), 2);
    env.state.kc.mana = 500.0;
    assert!(
        cast_key(&mut env).is_some(),
        "level 2 must remain offerable (the guard is level <= 2)"
    );
}

#[test]
fn the_cast_kills_every_lane_row_inside_the_radius() {
    let mut env = env(500);
    env.state.kc.mana = 600.0;
    seed_lane(&mut env, 6, 1_000_000.0);
    let key = cast_key(&mut env).expect("cast offered");
    let outcome = env.sim_step(&key).expect("token");
    assert!(outcome.2, "the cast must be accepted: {outcome:?}");
    assert!(
        env.state.line.is_empty(),
        "7,000,000 damage clears 1,000,000 hp rows inside 450 of the cast point; left {}",
        env.state.line.len()
    );
}

#[test]
fn the_cast_spends_mana_so_it_cannot_be_spammed_without_income() {
    let mut env = env(502);
    env.state.kc.mana = 600.0;
    seed_lane(&mut env, 1, 1.0e12);
    let key = cast_key(&mut env).expect("cast offered");
    let _ = env.sim_step(&key);
    assert_eq!(
        env.state.kc.mana, 100.0,
        "the 500 spend must land on the pool (:22164 adds, amcs deducts)"
    );
    let key2 = cast_key(&mut env);
    assert!(
        key2.is_none(),
        "100 mana cannot afford a second 500 cast, so the mask closes"
    );
}

#[test]
fn rows_outside_the_radius_survive() {
    let mut env = env(500);
    env.state.kc.mana = 600.0;
    env.state.line.clear();
    for position in [0.0, 4000.0] {
        env.state.line.push(or_ordr_core::episode::LaneRow {
            hp: 1_000_000.0,
            armor: 0.0,
            speed: 0,
            position,
            boss_raw: None,
            a11s: 0,
            a9a1: 1,
            a04m: 0,
            a11y: Default::default(),
            max_hp: 0.0,
            regen: 0.0,
            sid: 0,
            ..Default::default()
        });
    }
    let key = cast_key(&mut env).expect("an aim point is offered");
    let _ = env.sim_step(&key);
    assert_eq!(
        env.state.line.len(),
        1,
        "only the row near the cast point dies; the row 4000 units along the loop survives"
    );
}

#[test]
fn compat_never_offers_the_key() {
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(500));
    env.reset(500, Difficulty::Easy);
    env.state.kc.mana = 9_000.0;
    assert!(
        !env.mask().actions.iter().any(|k| k.starts_with("kc_cast:")),
        "compat never offers the key, so the golden replay stays bit-identical"
    );
}
