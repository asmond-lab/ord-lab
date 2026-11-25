use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig, H08A_MANA_POOL};

fn env_with_cpo(choice: &str) -> EpisodeEnv {
    let mut env = env();
    // `ILo` `:15968-:15973` opens navigation only once `Dk >= 20`, so the round has to pass first.
    env.state.round = 20;
    let outcome = env.sim_step(choice).expect("cpo token");
    assert!(outcome.2, "{choice} must be accepted: {outcome:?}");
    env
}

fn env() -> EpisodeEnv {
    let config = EpisodeConfig {
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        auto_research: false,
        auto_shop: false,
        wisp_track: "held".to_owned(),
        step_mode: "round".to_owned(),
        story_track: "cited-route".to_owned(),
        seed: 900,
        ..EpisodeConfig::default()
    };
    let mut env = EpisodeEnv::new(config);
    env.reset(900, Difficulty::Easy);
    env
}

fn keys(env: &mut EpisodeEnv, prefix: &str) -> Vec<String> {
    env.mask()
        .actions
        .into_iter()
        .filter(|key| key.starts_with(prefix))
        .collect()
}

#[test]
fn uabi_abilities_exist_before_any_navigation_choice() {
    let env = env();
    for raw in ["A0BZ", "A0BY", "A07W", "A07X", "A07U", "A082", "A081"] {
        assert!(
            env.state.kc.levels.contains_key(raw),
            "{raw} is in h08A uabi, so it is held from the start"
        );
    }
    for raw in ["A0UY", "A095"] {
        assert!(
            !env.state.kc.levels.contains_key(raw),
            "{raw} is granted only by the CPo:1 branch (:5524-:5525)"
        );
    }
}

#[test]
fn the_cpo1_branch_grants_the_potion_and_the_level_two_casts() {
    let env = env_with_cpo("navi:CPo:1");
    for raw in ["A0UY", "A095"] {
        assert!(
            env.state.kc.levels.contains_key(raw),
            "{raw} is added at :5524-:5525"
        );
    }
    for raw in ["A0BZ", "A0BY", "A07X", "A07W"] {
        assert_eq!(
            env.state.kc.levels.get(raw).copied(),
            Some(2),
            "{raw} is raised to level 2 at :5519-:5522"
        );
    }
    assert!(
        env.state.kc.removed.contains("A07T"),
        "A07T is removed at :5523"
    );
}

#[test]
fn the_cpo3_branch_removes_the_expensive_casts() {
    let env = env_with_cpo("navi:CPo:3");
    for raw in ["A0BZ", "A0BY", "A07X", "A07T", "A07U"] {
        assert!(
            env.state.kc.removed.contains(raw),
            "{raw} is removed by the CPo:3 branch (:5550-:5554)"
        );
    }
    for raw in ["A07W", "A082", "A081"] {
        assert!(
            !env.state.kc.removed.contains(raw),
            "{raw} survives CPo:3, so the cheap cast set stays legal"
        );
    }
}

#[test]
fn the_potion_costs_nothing_and_funds_the_nuke() {
    let mut env = env_with_cpo("navi:CPo:1");
    assert_eq!(env.state.kc.mana, 15.0);
    let potion = keys(&mut env, "kc_cast:A0UY");
    assert_eq!(
        potion.len(),
        1,
        "the 0-cost potion is offerable even from the starting pool"
    );

    let outcome = env.sim_step("kc_cast:A0UY").expect("token");
    assert!(outcome.2, "the potion must be accepted: {outcome:?}");
    assert_eq!(env.state.kc.mana, 315.0, "15 umpi + :25510 pays 300");
}

#[test]
fn the_potion_removes_itself_after_the_third_use() {
    let mut env = env_with_cpo("navi:CPo:1");
    for expected in [1u32, 2, 3] {
        env.state.kc.mana = 0.0;
        let outcome = env.sim_step("kc_cast:A0UY").expect("token");
        assert!(outcome.2);
        assert_eq!(
            env.state.kc.levels.get("A0UY").copied(),
            if expected >= 3 {
                None
            } else {
                Some(expected + 1)
            },
            "the level steps each use and the third removes it (:25504-:25508)"
        );
    }
    assert!(env.state.kc.removed.contains("A0UY"));
    assert!(
        keys(&mut env, "kc_cast:A0UY").is_empty(),
        "a removed ability must stop being offered"
    );
}

#[test]
fn three_potions_fund_the_nuke_which_then_needs_income_again() {
    let mut env = env_with_cpo("navi:CPo:1");
    for _ in 0..3 {
        let outcome = env.sim_step("kc_cast:A0UY").expect("token");
        assert!(outcome.2, "each potion use must be accepted");
    }
    let before = env.state.kc.mana;
    assert_eq!(
        before, 915.0,
        "15 starting mana + three potions pay 300 each (:25510)"
    );

    let nuke = keys(&mut env, "kc_cast:A0BZ:");
    assert_eq!(nuke.len(), 8, "eight aim points are offered");
    let outcome = env.sim_step(&nuke[0]).expect("token");
    assert!(outcome.2);
    assert_eq!(
        env.state.kc.mana,
        before - 333.0,
        "CPo:1 raises A0BZ to level 2 whose war3map.w3a amcs is 333"
    );
}

#[test]
fn the_nuke_is_refused_when_the_pool_cannot_cover_it() {
    let mut env = env();
    env.state.kc.mana = 499.0;
    assert!(
        keys(&mut env, "kc_cast:A0BZ:").is_empty(),
        "499 mana cannot cover a 500 cast"
    );
    env.state.kc.mana = 500.0;
    assert_eq!(keys(&mut env, "kc_cast:A0BZ:").len(), 8);
}

#[test]
fn the_trait_point_wisp_needs_a_trait_point_and_80_mana() {
    let mut env = env_with_cpo("navi:CPo:1");
    env.state.kc.mana = 80.0;
    env.state.mission_techs.insert("R009".to_owned());
    env.state.traits = 0;
    assert!(
        keys(&mut env, "kc_cast:A082").is_empty(),
        "dwt refuses on zero FOOD_USED (:49755-:49759)"
    );

    env.state.traits = 1;
    assert_eq!(keys(&mut env, "kc_cast:A082").len(), 1);

    let before = env.state.wisp_grants;
    let before_selects = env.state.select_wisps;
    let outcome = env.sim_step("kc_cast:A082").expect("token");
    assert!(outcome.2);
    assert_eq!(env.state.wisp_grants, before + 1, "XEt pays one wisp");
    assert_eq!(
        env.state.select_wisps,
        before_selects + 1,
        "XEt grants one select wisp"
    );
    assert_eq!(env.state.traits, 0, "one trait point is spent");
    assert_eq!(env.state.kc.mana, 0.0, "80 mana is spent");
}

#[test]
fn the_attack_cast_needs_level_two_and_its_cost() {
    let mut env = env_with_cpo("navi:CPo:1");
    env.state.kc.mana = H08A_MANA_POOL;
    env.state.kc.levels.insert("A07W".to_owned(), 1);
    let at_level_one = keys(&mut env, "kc_cast:A07W:");
    assert!(
        at_level_one
            .iter()
            .all(|key| { env.mask().status(key) == Some("unavailable") }),
        "gvF does nothing below level 2 (:53407), so every aim point is closed"
    );

    env.state.kc.levels.insert("A07W".to_owned(), 2);
    let offered = keys(&mut env, "kc_cast:A07W:");
    assert_eq!(offered.len(), 8);
    let outcome = env.sim_step(&offered[0]).expect("token");
    assert!(outcome.2);
    assert_eq!(env.state.kc.mana, H08A_MANA_POOL - 100.0, "A07W costs 100");
}

#[test]
fn compat_offers_none_of_the_help_shop_casts() {
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(900));
    env.reset(900, Difficulty::Easy);
    env.state.kc.mana = H08A_MANA_POOL;
    assert!(
        keys(&mut env, "kc_cast:").is_empty(),
        "the oracle has no help-shop cast action, so compat must offer none"
    );
}

#[test]
fn cpo1_removes_a07t_and_cpo3_keeps_the_cheap_set() {
    let mut cpo1 = env_with_cpo("navi:CPo:1");
    cpo1.state.kc.mana = H08A_MANA_POOL;
    assert!(
        keys(&mut cpo1, "kc_cast:A07T:").is_empty(),
        "the CPo:1 branch removes A07T at :5523, so the key must be gone"
    );

    let mut plain = env();
    plain.state.round = 20;
    plain.state.kc.mana = H08A_MANA_POOL;
    assert_eq!(
        keys(&mut plain, "kc_cast:A07T:").len(),
        8,
        "A07T is in h08A uabi, so before any navigation choice it is offered at 320 mana"
    );
}

#[test]
fn the_a07t_nuke_clears_lane_rows_inside_625_and_spares_the_rest() {
    let mut env = env();
    env.state.round = 20;
    env.state.kc.mana = H08A_MANA_POOL;
    env.state.line.clear();
    for position in [0.0, 6000.0] {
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
    let key = keys(&mut env, "kc_cast:A07T:")
        .into_iter()
        .next()
        .expect("an aim point is offered");
    let before = env.state.kc.mana;
    let outcome = env.sim_step(&key).expect("token");
    assert!(outcome.2, "the cast must be accepted: {outcome:?}");
    assert_eq!(before - env.state.kc.mana, 320.0, "A07T costs 320");
    assert_eq!(
        env.state.line.len(),
        1,
        "2250000 over 625 radius kills the near row and spares the row 6000 units along the loop"
    );
}
