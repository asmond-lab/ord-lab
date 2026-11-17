//! Unit tests for the mask, the step, and the shop rules.

use super::*;
use std::path::PathBuf;

/// Shaping must be additive and off by default.
///
/// Three properties, each checkable without a full episode:
/// 1. With `shaping = false` the reward of a step that does not end the episode stays exactly
///    `0.0`, i.e. the map's terminal-only reward is untouched.
/// 2. With `shaping = true` the same step reports a non-zero reward only when the potential
///    actually moved, and the sum of the shaped rewards over an episode telescopes to
///    `terminal + phi(s_T) - phi(s_0)` - which is what makes the shaping policy-preserving.
#[test]
fn shaping_is_off_by_default_and_telescopes_when_on() {
    let mut off = EpisodeState::new(EpisodeConfig {
        seed: 2004,
        ..EpisodeConfig::default()
    });
    let flat = apply_action(&mut off, &Action::from_token("advance").unwrap());
    assert!(
        !off.config.shaping,
        "shaping must default to false so recorded rewards stay byte-identical"
    );
    // The first advance may end nothing; either way an unshaped non-terminal step is 0.0.
    if !flat.done {
        assert_eq!(flat.reward, 0.0, "unshaped non-terminal reward must stay 0.0");
    }

    let mut on = EpisodeState::new(EpisodeConfig {
        seed: 2004,
        shaping: true,
        ..EpisodeConfig::default()
    });
    let start = shape_potential(&on);
    let mut shaped_total = 0.0f32;
    let mut steps = 0u32;
    for _ in 0..8 {
        let outcome = apply_action(&mut on, &Action::from_token("advance").unwrap());
        shaped_total += outcome.reward;
        steps += 1;
        if outcome.done {
            break;
        }
    }
    let end = shape_potential(&on);
    let terminal = if on.terminated() && !on.lost { 1.0 } else if on.lost { -1.0 } else { 0.0 };
    assert!(steps > 0);
    let expected = terminal + end - start;
    assert!(
        (shaped_total - expected).abs() < 1e-4,
        "shaped rewards must telescope: sum {shaped_total} vs terminal {terminal} + phi(s_T) {end}              - phi(s_0) {start} = {expected}"
    );
    assert!(
        shaped_total.abs() > 1e-6,
        "shaping produced no signal at all; the learner would still see a flat return"
    );
}

fn fixture_path() -> Option<PathBuf> {
    let mut here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let candidate = here.join("rust/oracle/golden.json");
        if candidate.is_file() {
            return Some(candidate);
        }
        if !here.pop() {
            return None;
        }
    }
}

fn golden_episode(seed: u64) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(fixture_path()?).ok()?;
    let mut golden: serde_json::Value = serde_json::from_str(&text).ok()?;
    let episodes = golden
        .get_mut("layer3")?
        .get_mut("episodes")?
        .as_array_mut()?;
    episodes
        .iter()
        .find(|episode| episode["seed"].as_u64() == Some(seed))
        .cloned()
}

/// The oracle's gated filter yields exactly five recipes, and none of them leaks into the compat
/// recipe list.
#[test]
fn gated_recipes_are_the_oracle_five() {
    let state = EpisodeState::new(EpisodeConfig::default());
    let mut ids: Vec<&str> = state
        .map
        .gated_recipes
        .iter()
        .map(|(id, _)| id.as_str())
        .collect();
    ids.sort_unstable();
    assert_eq!(ids, vec!["A011", "A18P", "A1A6", "ET02", "ET07"]);
    assert!(
        state
            .map
            .recipes
            .iter()
            .all(|(id, _)| !ids.contains(&id.as_str())),
        "the compat recipe list must not gain a gated row"
    );
}

/// A PICK recipe is legal only while the army owns an A800 carrier; no priority ordering is
/// invented (`Zxo` :34938-:34948 only names the ability requirement).
#[test]
fn pick_recipes_refuse_without_an_owned_a800_target() {
    let mut state = EpisodeState::new(EpisodeConfig::default());
    let ability = state
        .map
        .recipes
        .iter()
        .find(|(_, recipe)| crate::fusion::requires_pick(recipe))
        .map(|(ability, _)| ability.clone())
        .expect("a PICK recipe is in the usable list");
    assert!(!pick_target_available(&state));
    assert!(!crate::fusion::cast_checks_ok(
        recipe_of(&state, &ability).expect("recipe"),
        pick_target_available(&state)
    ));
    let mut unit = state.make_unit("h003");
    unit.abilities
        .insert(crate::fusion::PICK_TARGET_ABILITY.to_owned());
    state.army.add(unit).expect("A800 carrier");
    assert!(pick_target_available(&state));
    assert!(crate::fusion::cast_checks_ok(
        recipe_of(&state, &ability).expect("recipe"),
        pick_target_available(&state)
    ));
}

/// The policy path offers a gated recipe, `fuse_one` spends its gate (SKPT + resources + UNIT
/// rows) and a legacy/prospective control mode does not see it at all.
#[test]
fn policy_offers_and_spends_a_gated_recipe() {
    let mut state = EpisodeState::new(EpisodeConfig::default());
    state.army.units.clear();
    state.gold = 5000;
    state.lumber = 5;
    state.traits = 4;
    for raw in ["h02X", "h02H", "h04H", "h015"] {
        let unit = state.make_unit(raw);
        state.army.add(unit).expect("ingredient");
    }
    assert_eq!(state.config.control_mode, "policy");
    assert!(available_fuses(&state).contains(&"A18P".to_owned()));
    state.config.control_mode = "legacy".to_owned();
    assert!(!available_fuses(&state).contains(&"A18P".to_owned()));
    state.config.control_mode = "policy".to_owned();
    assert!(available_fuses(&state).contains(&"A18P".to_owned()));
    assert_eq!(fuse_recipe(&mut state, "A18P"), 1);
    assert_eq!(state.traits, 0, "SKPT 4 is spent");
    assert_eq!(state.gold, 0);
    assert_eq!(state.lumber, 0);
    assert!(state.army.units.iter().any(|unit| unit.raw == "h08Q"));
}

fn snapshot(state: &EpisodeState) -> serde_json::Value {
    let mut army: BTreeMap<String, i64> = BTreeMap::new();
    for unit in &state.army.units {
        *army.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    serde_json::json!({
        "round": state.round,
        "line_count": state.line.len(),
        "gold": state.gold,
        "wood": state.lumber,
        "army": army,
        "deaths": state.deaths,
    })
}

struct Replay {
    executed: usize,
    rounds: Vec<serde_json::Value>,
    state: EpisodeState,
}

fn replay(seed: u64) -> Replay {
    let golden = golden_episode(seed).expect("golden layer3");
    let actions: Vec<String> = {
        let text = std::fs::read_to_string(fixture_path().unwrap()).unwrap();
        let document: serde_json::Value = serde_json::from_str(&text).unwrap();
        document["layer3"]["config"]["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_owned())
            .collect()
    };
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(seed));
    env.reset(seed, crate::episode::Difficulty::Easy);
    let mut rounds = Vec::new();
    let mut executed = 0;
    for token in &actions {
        if env.state.terminated() {
            break;
        }
        let before = env.state.round;
        let action = Action::from_token(token).expect("token");
        env.step(&action);
        executed += 1;
        if env.state.round != before {
            rounds.push(snapshot(&env.state));
        }
    }
    let _ = golden;
    Replay {
        executed,
        rounds,
        state: env.state,
    }
}

#[test]
fn golden_episode_counts_match() {
    let Some(_) = fixture_path() else {
        eprintln!("SKIP golden_episode_counts_match: golden.json not found");
        return;
    };
    let expected_counts = [
        (500u64, 55usize, 27usize),
        (501, 75, 37),
        (502, 51, 25),
        (503, 63, 31),
        (504, 55, 27),
    ];
    for (seed, executed, rounds) in expected_counts {
        let golden = golden_episode(seed).expect("episode");
        let result = replay(seed);
        let want_executed = golden["actions_executed"].as_u64().unwrap() as usize;
        let want_rounds = golden["rounds"].as_array().unwrap().len();
        assert_eq!(want_executed, executed);
        assert_eq!(want_rounds, rounds);
        assert_eq!(result.executed, want_executed, "seed {seed} actions");
        assert_eq!(result.rounds.len(), want_rounds, "seed {seed} snapshots");
    }
}

#[test]
fn seed_500_snapshots_match_field_for_field() {
    let Some(_) = fixture_path() else {
        eprintln!("SKIP seed_500_snapshots_match_field_for_field");
        return;
    };
    let golden = golden_episode(500).expect("episode");
    let expected = golden["rounds"].as_array().unwrap();
    let result = replay(500);
    for (index, want) in expected.iter().enumerate() {
        let got = result
            .rounds
            .get(index)
            .unwrap_or_else(|| panic!("missing round snapshot {index}"));
        assert_eq!(got, want, "round snapshot {index} diverged");
    }
    assert_eq!(result.rounds.len(), expected.len());
    let res = result.state.result();
    assert_eq!(
        res.final_count,
        golden["result"]["final_count"].as_i64().unwrap()
    );
    assert_eq!(
        res.deaths_left,
        golden["result"]["deaths_left"].as_i64().unwrap()
    );
    assert_eq!(res.gold, golden["result"]["gold"].as_i64().unwrap());
    assert_eq!(res.wood, golden["result"]["wood"].as_i64().unwrap());
    assert_eq!(res.fusions, golden["result"]["fusions"].as_i64().unwrap());
    assert_eq!(res.procs, golden["result"]["procs"].as_i64().unwrap());
    assert_eq!(
        res.researched,
        golden["result"]["researched"].as_i64().unwrap()
    );
    assert_eq!(
        res.max_count,
        golden["result"]["max_count"].as_i64().unwrap()
    );
    assert_eq!(
        res.boss_timeout,
        golden["result"]["boss_timeout"].as_bool().unwrap()
    );
}

#[test]
fn every_seed_snapshot_matches_field_for_field() {
    let Some(_) = fixture_path() else {
        eprintln!("SKIP every_seed_snapshot_matches_field_for_field");
        return;
    };
    for seed in [500u64, 501, 502, 503, 504] {
        let golden = golden_episode(seed).expect("episode");
        let expected = golden["rounds"].as_array().unwrap();
        let result = replay(seed);
        assert_eq!(result.rounds.len(), expected.len(), "seed {seed} count");
        for (index, want) in expected.iter().enumerate() {
            assert_eq!(result.rounds[index], *want, "seed {seed} snapshot {index}");
        }
        let res = result.state.result();
        let want = &golden["result"];
        assert_eq!(res.final_count, want["final_count"].as_i64().unwrap());
        assert_eq!(res.deaths_left, want["deaths_left"].as_i64().unwrap());
        assert_eq!(res.gold, want["gold"].as_i64().unwrap());
        assert_eq!(res.wood, want["wood"].as_i64().unwrap());
        assert_eq!(res.fusions, want["fusions"].as_i64().unwrap());
        assert_eq!(res.procs, want["procs"].as_i64().unwrap());
        assert_eq!(res.researched, want["researched"].as_i64().unwrap());
        assert_eq!(res.max_count, want["max_count"].as_i64().unwrap());
        assert_eq!(res.boss_timeout, want["boss_timeout"].as_bool().unwrap());
    }
}

#[test]
fn deaths_are_remaining_credits_and_move_the_right_way() {
    let Some(_) = fixture_path() else {
        eprintln!("SKIP deaths_are_remaining_credits_and_move_the_right_way");
        return;
    };
    let result = replay(500);
    let values: Vec<i64> = result
        .rounds
        .iter()
        .map(|snapshot| snapshot["deaths"].as_i64().unwrap())
        .collect();
    assert_eq!(values.first().copied(), Some(20), "wp[p] starts at 20");
    assert_eq!(
        values.last().copied(),
        Some(15),
        "the last round snapshot is r28 with five credits already spent"
    );
    assert!(
        values.windows(2).all(|pair| pair[0] >= pair[1]),
        "death credits only fall: {values:?}"
    );
    assert!(
        values.contains(&15),
        "round 28 spends five credits: {values:?}"
    );
    assert!(result.state.lost, "the episode is lost");
    assert_eq!(result.state.deaths_remaining(), 0);
    assert_eq!(result.state.deaths_suffered(), 20);
}

#[test]
fn move_family_parses_and_move_to_is_refused() {
    for target in MOVE_TARGETS {
        let action = Action::from_token(&format!("move:7:{target}")).expect("move target");
        assert_eq!(action.kind, ActionKind::Move);
        assert_eq!(action.uid_argument(), Some(7));
    }
    assert_eq!(
        Action::from_token("move_to"),
        Err(ActionError::Unknown("move_to".to_owned()))
    );
    assert_eq!(
        Action::from_token("move_to:3"),
        Err(ActionError::Unknown("move_to:3".to_owned()))
    );
    assert!(Action::from_token("move:3:nowhere").is_err());
    assert!(Action::from_token("move:0:entry").is_err());
    assert!(Action::from_token("move:3").is_err());
}

fn autonomous_env(seed: u64) -> EpisodeEnv {
    let mut config = EpisodeConfig::golden(seed);
    config.profile = "autonomous".to_owned();
    config.control_mode = "policy".to_owned();
    config.auto_research = false;
    config.auto_shop = false;
    config.wisp_track = "held".to_owned();
    // The movement-only order tokens are withheld by default because twelve armed slots dilute
    // `advance`; the tests that pin the mechanic opt in, and
    // `player_orders_are_off_by_default` checks the production default stays closed.
    config.order_actions = true;
    let mut env = EpisodeEnv::new(config);
    env.reset(seed, crate::episode::Difficulty::Easy);
    env
}

#[test]
fn player_orders_are_off_by_default() {
    let mut config = EpisodeConfig::golden(11);
    config.profile = "autonomous".to_owned();
    config.control_mode = "policy".to_owned();
    config.auto_research = false;
    config.auto_shop = false;
    config.wisp_track = "held".to_owned();
    let mut env = EpisodeEnv::new(config);
    env.reset(11, crate::episode::Difficulty::Easy);
    add_mobile_unit(&mut env);
    assert!(!env.state.config.order_actions);
    for family in ["attack", "patrol", "smart"] {
        let (x, y) = ARMY_ORDER_POINTS[1];
        let key = format!("{family}:{x:.1}:{y:.1}");
        assert_eq!(
            env.mask().status(&key),
            None,
            "{key} must not dilute the default training mask"
        );
    }
}

#[test]
fn an_army_order_walks_the_corridor_not_the_chord() {
    // `Dc` (-4960, 5632) is the station the army starts on and (-3776, 4480) is the start location
    // the mask offers (`ARMY_ORDER_POINTS[3]`). The walk grid detours around the lane's ridge, so
    // the order carries a corner and the army covers 1,873.47 units, not the 1,652.0 chord
    // (`pathing::the_routed_walk_is_the_grid_corridor`).
    let mut env = autonomous_env(14);
    add_mobile_unit(&mut env);
    assert_eq!(env.state.army_xy, ARMY_ORDER_POINTS[0], "Dc's centre");
    let destination = ARMY_ORDER_POINTS[3];
    env.state
        .issue_army_order(crate::episode::OrderKind::Attack, destination);
    let order = env.state.army_order.clone().expect("order recorded");
    assert_eq!(
        order.points,
        vec![
            (-4960.0, 5632.0),
            (-4080.0, 5392.0),
            (-3776.0, 4480.0)
        ],
        "the grid's corner, not one chord"
    );
    assert_eq!(order.points.first(), Some(&env.state.army_xy));
    assert_eq!(order.points.last(), Some(&destination));

    let speed = env.state.army_speed().expect("mobile army");
    assert_eq!(speed, 522.0, "h003 umvs");
    let tick = 0.1_f64;
    let mut ticks = 0usize;
    while env.state.army_order.is_some() && ticks < 1_000 {
        env.state.advance_army_order(tick);
        ticks += 1;
    }
    assert_eq!(env.state.army_xy, destination, "the order completes exactly");
    // 1,873.47 / 52.2 = 35.89 ticks; the 1,652.0 chord would have completed in 32.
    assert_eq!(ticks, 36, "the corridor walk, not the chord");
}

#[test]
fn an_order_off_the_walk_grid_keeps_its_straight_leg() {
    // The engine's own repath for an unreachable order is uncited, so the port keeps the straight
    // leg it had before the grid (`EpisodeState::issue_army_order`). This is the documented
    // fallback, pinned so it cannot silently become "no order" or a walk into a different cell.
    let mut env = autonomous_env(15);
    add_mobile_unit(&mut env);
    let start = env.state.army_xy;
    assert!(
        env.state.map.pathing().is_some(),
        "the unpack carries the grid"
    );
    let destination = (start.0, start.1 + 10_000.0);
    assert!(
        env.state.map.pathing().unwrap().cell_of(destination.0, destination.1).is_none(),
        "the point is off the map"
    );
    env.state
        .issue_army_order(crate::episode::OrderKind::Smart, destination);
    let order = env.state.army_order.clone().expect("order recorded");
    assert_eq!(order.points, vec![start, destination]);
}

fn add_mobile_unit(env: &mut EpisodeEnv) {
    let unit = env.state.make_unit("h003");
    env.state.army.add(unit).expect("h003");
}

#[test]
fn player_order_tokens_parse() {
    for (token, kind) in [
        ("attack:1.5:-2.5", ActionKind::AttackOrder),
        ("patrol:-4960.0:5632.0", ActionKind::PatrolOrder),
        ("smart:0:0", ActionKind::SmartOrder),
    ] {
        let action = Action::from_token(token).expect(token);
        assert_eq!(action.kind, kind, "{token}");
        assert_eq!(action.uid_argument(), None);
    }
    for bad in [
        "attack",
        "attack:1",
        "attack:1:two",
        "attack:1:2:3",
        "patrol:nan:0",
        "smart:inf:0",
    ] {
        assert!(Action::from_token(bad).is_err(), "{bad} must not parse");
    }
}

#[test]
fn player_orders_are_autonomous_only() {
    let (x, y) = ARMY_ORDER_POINTS[1];
    let mut auto = autonomous_env(11);
    add_mobile_unit(&mut auto);
    for family in ["attack", "patrol", "smart"] {
        let key = format!("{family}:{x:.1}:{y:.1}");
        assert_eq!(auto.mask().status(&key), Some("allowed"), "{key}");
    }
    let mut compat = EpisodeEnv::new(EpisodeConfig::golden(11));
    compat.reset(11, crate::episode::Difficulty::Easy);
    add_mobile_unit(&mut compat);
    for family in ["attack", "patrol", "smart"] {
        let key = format!("{family}:{x:.1}:{y:.1}");
        assert_eq!(compat.mask().status(&key), None, "{key} leaked into compat");
    }
}

#[test]
fn player_orders_walk_at_the_slowest_umvs() {
    for (family, kind) in [
        ("attack", crate::episode::OrderKind::Attack),
        ("patrol", crate::episode::OrderKind::Patrol),
        ("smart", crate::episode::OrderKind::Smart),
    ] {
        let mut env = autonomous_env(12);
        add_mobile_unit(&mut env);
        let speed = env.state.army_speed().expect("mobile army");
        assert_eq!(speed, 522.0, "h003 umvs");
        let start = env.state.army_xy;
        let destination = (start.0, start.1 + 10_000.0);
        env.state.issue_army_order(kind, destination);
        env.state.advance_army_order(1.0);
        assert!((env.state.army_xy.0 - start.0).abs() < 1e-9, "{family}");
        assert!(
            (env.state.army_xy.1 - (start.1 + speed)).abs() < 1e-9,
            "{family} moved {} not {speed}",
            env.state.army_xy.1 - start.1
        );
        assert!(env.state.army_order.is_some(), "{family} still walking");
    }
}

#[test]
fn player_order_token_moves_the_army_through_a_round() {
    let destination = ARMY_ORDER_POINTS[1];
    for family in ["attack", "patrol", "smart"] {
        let mut env = autonomous_env(13);
        add_mobile_unit(&mut env);
        let token = format!("{family}:{:.1}:{:.1}", destination.0, destination.1);
        let action = Action::from_token(&token).expect("token");
        let outcome = env.step(&action);
        assert!(outcome.accepted, "{token}: {}", outcome.info);
        assert!(env.state.army_order.is_some(), "{token} recorded");
        let advance = Action::from_token("advance").expect("advance");
        let outcome = env.step(&advance);
        assert!(outcome.accepted, "advance: {}", outcome.info);
        assert_eq!(env.state.army_xy, destination, "{token} arrived");
        assert!(env.state.army_order.is_none(), "{token} finished");
    }
}

#[test]
fn mask_insertion_order_is_stable() {
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(500));
    env.reset(500, crate::episode::Difficulty::Easy);
    let first = env.mask();
    let second = env.mask();
    assert_eq!(first.entries, second.entries);
    assert_eq!(
        first.entries.first().map(|(key, _)| key.as_str()),
        Some("noop")
    );
    assert_eq!(
        first.status("buy_supply"),
        Some("unavailable"),
        "60 gold is below the 100 gold supply price at reset"
    );
    assert_eq!(first.status("advance"), Some("allowed"));
}

/// FOUNDATION checkpoint 57: `cast:<uid>` is the player's press for an army body's order-only
/// active. It parses with and without the ability name, is refused for a body that carries none,
/// and is offered by the mask only under the `order_actions` switch the other player orders take.
#[test]
fn a_cast_token_orders_an_army_bodys_own_active() {
    let action = Action::from_token("cast:7").expect("the short form");
    assert_eq!(action.kind, ActionKind::Cast);
    assert_eq!(action.uid_argument(), Some(7));
    let action = Action::from_token("cast:7:A0EQ").expect("the named form");
    assert_eq!(action.kind, ActionKind::Cast);
    assert_eq!(action.uid_argument(), Some(7));
    for bad in ["cast", "cast:0", "cast:7:A0EQ:1", "cast:notanumber"] {
        assert!(Action::from_token(bad).is_err(), "{bad}");
    }

    let mut env = autonomous_env(31);
    let mut belt = env.state.make_unit("h01G");
    belt.dmg = 0;
    belt.dice = 0;
    belt.sides = 1;
    env.state.army.add(belt).expect("h01G");
    // `build_mask` is what assigns the episode ids, so the mask is read first.
    let mask = env.mask();
    let uid = env
        .state
        .army
        .units
        .iter()
        .find(|unit| unit.raw == "h01G")
        .expect("the bolt carrier")
        .uid;
    assert_ne!(uid, 0);

    // The mask offers the token while `order_actions` is on, and not once it is off.
    assert_eq!(mask.status(&format!("cast:{uid}")), Some("allowed"));
    env.state.config.order_actions = false;
    let mask = env.mask();
    assert_eq!(mask.status(&format!("cast:{uid}")), None);
    env.state.config.order_actions = true;

    // A body with no priced active is refused rather than silently retargeted; a body that carries
    // one records the order.
    let other = env
        .state
        .army
        .units
        .iter()
        .find(|unit| unit.raw != "h01G")
        .map(|unit| unit.uid)
        .expect("another body");
    let outcome = env.step(&Action::from_token(&format!("cast:{other}")).expect("token"));
    assert!(!outcome.accepted, "{}", outcome.info);
    let outcome = env.step(&Action::from_token(&format!("cast:{uid}")).expect("token"));
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.army_cast_orders.get(&uid), Some(&"A0EQ".to_owned()));
}
