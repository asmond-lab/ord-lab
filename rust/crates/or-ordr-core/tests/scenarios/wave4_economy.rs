//! Wave 4 Group A: economy, wisps, bundle/token, dig & active items (`war3map-recovered.j`).

use or_ordr_core::env::{apply_action, build_mask, executable, Action, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeState};
use or_ordr_core::rng::SharedOi;
use or_ordr_core::spell::type_id;

fn autonomous(seed: u64) -> EpisodeEnv {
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

fn compat(seed: u64) -> EpisodeEnv {
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(seed));
    env.reset(seed, Difficulty::Easy);
    env
}

fn step(env: &mut EpisodeEnv, token: &str) -> or_ordr_core::episode::StepOutcome {
    let action = Action::from_token(token).expect("action token");
    env.step(&action)
}

fn oi_with_first_mto(lo: i32, hi: i32, pred: impl Fn(i32) -> bool) -> SharedOi {
    for seed in 1i32..100_000 {
        let mut probe = SharedOi::new(seed);
        let value = probe.mto(lo, hi);
        if pred(value) {
            return SharedOi::new(seed);
        }
    }
    panic!("no SharedOi seed found for [{lo}, {hi}]");
}

#[test]
fn combine_token_requires_three_h06g_and_pays_e016_or_e019() {
    // `dvF` :49677-:49751 (`A0K9`): 3x h06G -> mto(1,100) <= 80 ? e016 : e019.
    let mut c_env = compat(500);
    for _ in 0..3 {
        let u = c_env.state.make_unit("h06G");
        c_env.state.army.add(u).unwrap();
    }
    assert_eq!(c_env.mask().status("combine_token"), None);
    assert!(!step(&mut c_env, "combine_token").accepted);

    let mut env = autonomous(500);
    for _ in 0..2 {
        let u = env.state.make_unit("h06G");
        env.state.army.add(u).unwrap();
    }
    assert_eq!(env.mask().status("combine_token"), Some("unavailable"));
    assert!(!step(&mut env, "combine_token").accepted);

    // 3rd token makes combine_token legal; roll <= 80 pays e016.
    let u = env.state.make_unit("h06G");
    env.state.army.add(u).unwrap();
    let u4 = env.state.make_unit("h06G");
    env.state.army.add(u4).unwrap();
    assert_eq!(env.mask().status("combine_token"), Some("allowed"));
    env.state.shared = oi_with_first_mto(1, 100, |v| v <= 80);
    let outcome = step(&mut env, "combine_token");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(
        env.state.army.units.iter().filter(|u| u.raw == "h06G").count(),
        1,
        "exactly 3 h06G consumed"
    );
    assert_eq!(env.state.held_e016, 1);
    assert_eq!(env.state.held_e019, 0);
    assert_eq!(env.mask().status("combine_token"), Some("unavailable"));

    // Roll > 80 pays e019.
    let mut env2 = autonomous(501);
    for _ in 0..3 {
        let u = env2.state.make_unit("h06G");
        env2.state.army.add(u).unwrap();
    }
    env2.state.shared = oi_with_first_mto(1, 100, |v| v > 80);
    assert!(step(&mut env2, "combine_token").accepted);
    assert_eq!(env2.state.held_e016, 0);
    assert_eq!(env2.state.held_e019, 1);
}

#[test]
fn h069_stamps_a09g_on_h00h_only_under_autonomous() {
    // `mnF` :61124-:61125: `h00H` receives dynamic `A09G` under autonomous.
    let find_h00h_seed = |profile: &str| {
        for seed in 1u64..1000 {
            let mut e = if profile == "autonomous" {
                autonomous(seed)
            } else {
                compat(seed)
            };
            e.state.gold = 50_000;
            e.state.lumber = 500;
            e.state.mission_techs.insert("R01N".to_owned());
            let before = e.state.army.len();
            assert!(step(&mut e, "gamble_h069").accepted);
            if e.state.army.units[before].raw == "h00H" {
                return e;
            }
        }
        panic!("no h00H seed");
    };

    let mut auto = find_h00h_seed("autonomous");
    let spawned = auto.state.army.units.last().unwrap();
    assert_eq!(spawned.raw, "h00H");
    assert!(
        spawned.has_ability("A09G"),
        "autonomous h069 h00H must carry dynamic A09G"
    );
    auto.state.config.sell_units = true;
    auto.state.ensure_ids();
    let uid = auto.state.army.units.last().unwrap().uid;
    assert_eq!(
        auto.mask().status(&format!("recycle:{uid}")),
        Some("allowed")
    );

    let comp = find_h00h_seed("compat");
    let c_spawned = comp.state.army.units.last().unwrap();
    assert_eq!(c_spawned.raw, "h00H");
    assert!(
        !c_spawned.has_ability("A09G"),
        "compat h069 h00H must stay unchanged"
    );
}

#[test]
fn lumber_gamble_consumes_held_wisp_bumps_ej_and_rolls_lumber_or_gold() {
    // `lcF` :58903-:58929: 1 e0IX -> EJ += 1, >33 -> +1 lumber else +75*round gold.
    let mut c_env = compat(500);
    c_env.state.held_wisps = 2;
    assert_eq!(c_env.mask().status("lumber_gamble"), None);
    assert!(!step(&mut c_env, "lumber_gamble").accepted);

    let mut env = autonomous(500);
    env.state.held_wisps = 0;
    assert_eq!(env.mask().status("lumber_gamble"), Some("unavailable"));
    assert!(!step(&mut env, "lumber_gamble").accepted);

    // Roll > 33 -> +1 lumber.
    env.state.held_wisps = 2;
    env.state.round = 12;
    env.state.shared = oi_with_first_mto(1, 100, |v| v > 33);
    let lumber_before = env.state.lumber;
    let gold_before = env.state.gold;
    assert!(step(&mut env, "lumber_gamble").accepted);
    assert_eq!(env.state.held_wisps, 1);
    assert_eq!(env.state.lumber_gathered, 1, "EJ[p] increments for Q002");
    assert_eq!(env.state.lumber, lumber_before + 1);
    assert_eq!(env.state.gold, gold_before);

    // Roll <= 33 -> +75 * round gold.
    env.state.shared = oi_with_first_mto(1, 100, |v| v <= 33);
    assert!(step(&mut env, "lumber_gamble").accepted);
    assert_eq!(env.state.held_wisps, 0);
    assert_eq!(env.state.lumber_gathered, 2);
    assert_eq!(env.state.lumber, lumber_before + 1);
    assert_eq!(env.state.gold, gold_before + 75 * 12);
    assert_eq!(env.mask().status("lumber_gamble"), Some("unavailable"));
}

#[test]
fn open_bundle_applies_item_effect_flag_and_archaeologist_and_bundle_gold_pays() {
    // `uyo` :23214-:23246: open_bundle inserts item_flags, runs apply_item_effect & pay_archaeologist.
    let mut env = autonomous(700);
    env.state.archaeologist_assigned[0] = true;
    env.state.hv[0] = 1;
    let box1 = env.state.make_unit("h0BR");
    let box2 = env.state.make_unit("h0BR");
    env.state.army.add(box1).unwrap();
    env.state.army.add(box2).unwrap();

    // A14A -> AI02: adds item_flags, A0NZ regen aura (not item_dmg), hv -> 2 triggers Q000!
    assert_eq!(env.mask().status("open_bundle:A14A"), Some("allowed"));
    let dmg_before = env.state.item_dmg;
    let select_before = env.state.select_wisps;
    let held_before = env.state.held_wisps;
    assert!(step(&mut env, "open_bundle:A14A").accepted);
    assert!(env.state.item_flags.contains("AI02"));
    assert!((env.state.item_dmg - dmg_before).abs() < 1e-12);
    assert!(env
        .state
        .item_regen_auras
        .iter()
        .any(|(id, aura)| id == "A0NZ" && (aura.life_regen - 0.5).abs() < 1e-12));
    assert!(env.state.archaeologist_done[0]);
    assert_eq!(env.state.select_wisps, select_before + 2);
    assert_eq!(env.state.held_wisps, held_before + 1);

    // `Nbo` :21630-:21642: bundle_gold removes 1 h0BR, pays 15000..=30000 gold + 14..=20 lumber.
    assert_eq!(env.mask().status("bundle_gold"), Some("allowed"));
    let mut probe = env.state.shared;
    let exp_gold = probe.mto(15_000, 30_000);
    let exp_lumber = probe.mto(14, 20);
    let g_before = env.state.gold;
    let l_before = env.state.lumber;
    assert!(step(&mut env, "bundle_gold").accepted);
    assert_eq!(env.state.gold, g_before + exp_gold);
    assert_eq!(env.state.lumber, l_before + exp_lumber);
    assert_eq!(env.state.shared.state(), probe.state());
    assert_eq!(env.mask().status("bundle_gold"), Some("unavailable"));

    // Compat never sees bundle_gold.
    let mut c_env = compat(500);
    let c_box = c_env.state.make_unit("h0BR");
    c_env.state.army.add(c_box).unwrap();
    assert_eq!(c_env.mask().status("bundle_gold"), None);
    assert!(!step(&mut c_env, "bundle_gold").accepted);
}

#[test]
fn dig_uses_shared_oi_swap_remove_under_autonomous_and_convert_dig_converts_four_to_one() {
    // `jyo` :56168 under autonomous uses SharedOi mto + swap-remove (`unique_pool_take`).
    let mut env = autonomous(700);
    env.state.dig_stack = 1;
    let mut probe = env.state.shared;
    let roll = probe.mto(1, 100);
    let use_normal = roll <= 90;
    let pool_before = if use_normal {
        env.state.item_pool_normal.clone()
    } else {
        env.state.item_pool_unique.clone()
    };
    let idx = probe.mto(0, pool_before.len() as i32 - 1) as usize;
    let mut expected_pool = pool_before.clone();
    let expected_item = expected_pool.swap_remove(idx);

    assert!(step(&mut env, "dig").accepted);
    assert_eq!(env.state.shared.state(), probe.state());
    assert!(env.state.item_flags.contains(&expected_item));
    if use_normal {
        assert_eq!(env.state.item_pool_normal, expected_pool);
    } else {
        assert_eq!(env.state.item_pool_unique, expected_pool);
    }

    // `Mpo` :20893-:20925: convert_dig requires dig_stack >= 4 and unique_dig_stack < 10.
    env.state.dig_stack = 3;
    env.state.unique_dig_stack = 0;
    assert_eq!(env.mask().status("convert_dig"), Some("unavailable"));
    assert!(!step(&mut env, "convert_dig").accepted);

    env.state.dig_stack = 4;
    assert_eq!(env.mask().status("convert_dig"), Some("allowed"));
    assert!(step(&mut env, "convert_dig").accepted);
    assert_eq!(env.state.dig_stack, 0);
    assert_eq!(env.state.unique_dig_stack, 1);

    env.state.dig_stack = 4;
    env.state.unique_dig_stack = 10;
    assert_eq!(env.mask().status("convert_dig"), Some("unavailable"));
    assert!(!step(&mut env, "convert_dig").accepted);

    let mut c_env = compat(500);
    c_env.state.dig_stack = 4;
    assert_eq!(c_env.mask().status("convert_dig"), None);
    assert!(!step(&mut c_env, "convert_dig").accepted);
}

#[test]
fn dig_passive_items_apply_exact_auras_under_autonomous_and_preserve_compat() {
    // AI02: compat keeps +0.14 item_dmg; autonomous grants A0NZ (+0.5 HP/s) without item_dmg.
    let mut c_env = compat(500);
    c_env.state.dig_stack = 1;
    c_env.state.item_pool_normal.clear();
    c_env.state.item_pool_unique = vec!["AI02".to_owned()];
    assert!(step(&mut c_env, "dig").accepted);
    assert!((c_env.state.item_dmg - 0.14).abs() < 1e-12);
    assert!(c_env.state.item_regen_auras.is_empty());

    // Autonomous: AI02, AI04, AI07, AI08, AI09, AI14 via open_bundle / dig.
    let mut env = autonomous(500);
    let mut claim_unique = |item: &str| {
        env.state.unique_dig_stack = 1;
        env.state.item_pool_unique = vec![item.to_owned()];
        assert!(step(&mut env, "unique_dig").accepted);
    };
    claim_unique("AI02");
    claim_unique("AI04");
    claim_unique("AI07");
    claim_unique("AI08");
    claim_unique("AI09");
    claim_unique("AI14");

    assert!((env.state.item_dmg - 0.0).abs() < 1e-12);
    assert!(env
        .state
        .item_regen_auras
        .iter()
        .any(|(id, aura)| id == "A0NZ" && (aura.life_regen - 0.5).abs() < 1e-12));
    for ab in ["A0O1", "A0O4", "A0O5", "A0O6"] {
        assert!(
            env.state.item_aura_extents.iter().any(|(id, _, _)| id == ab),
            "missing extent aura {ab}"
        );
    }
    assert!(env.state.item_auras.iter().any(|aura| {
        aura.ability == "A0O7"
            && (aura.armor + 3.0).abs() < 1e-12
            && (aura.radius - 1850.0).abs() < 1e-12
            && aura.buff == type_id("B04S")
    }));
}

#[test]
fn active_dig_items_offer_use_item_and_execute_exact_map_effects() {
    // AI11 / AI12 / AI16 / AI17 / AI21
    let mut env = autonomous(700);
    for item in ["AI11", "AI12", "AI16", "AI17", "AI21"] {
        env.state.unique_dig_stack = 1;
        env.state.item_pool_unique = vec![item.to_owned()];
        assert!(step(&mut env, "unique_dig").accepted);
        assert!(env.state.active_items.contains(item));
        assert_eq!(env.mask().status(&format!("use_item:{item}")), Some("allowed"));
    }

    // AI11 (`Wvo` :32643): 3x mto(1,3).
    let mut probe11 = env.state.shared;
    let (mut exp_held, mut exp_sel, mut exp_e017) = (0i64, 0i32, 0i64);
    for _ in 0..3 {
        match probe11.mto(1, 3) {
            1 => exp_held += 1,
            2 => exp_sel += 1,
            _ => exp_e017 += 1,
        }
    }
    let (h0, s0, e0) = (
        env.state.held_wisps,
        env.state.select_wisps,
        env.state.held_e017,
    );
    assert!(step(&mut env, "use_item:AI11").accepted);
    assert_eq!(env.state.shared.state(), probe11.state());
    assert_eq!(env.state.held_wisps, h0 + exp_held);
    assert_eq!(env.state.select_wisps, s0 + exp_sel);
    assert_eq!(env.state.held_e017, e0 + exp_e017);
    assert!(!env.state.active_items.contains("AI11"));
    assert!(!step(&mut env, "use_item:AI11").accepted);

    // AI12 (`cvo` :38574): +mto(2,4) lumber.
    let mut probe12 = env.state.shared;
    let exp_lumber = probe12.mto(2, 4);
    let l0 = env.state.lumber;
    assert!(step(&mut env, "use_item:AI12").accepted);
    assert_eq!(env.state.shared.state(), probe12.state());
    assert_eq!(env.state.lumber, l0 + exp_lumber);

    // AI16 (`Qvo` :25526): spawns h060 + h05Y.
    let n0 = env.state.army.len();
    assert!(step(&mut env, "use_item:AI16").accepted);
    assert_eq!(env.state.army.len(), n0 + 2);
    assert_eq!(env.state.army.units[n0].raw, "h060");
    assert_eq!(env.state.army.units[n0 + 1].raw, "h05Y");

    // AI17 (`Jvo` :17634): +1 e016 + 2x (pvo=mto(1,3), vvo=mto(1,100)).
    let mut probe17 = env.state.shared;
    let (mut exp_16, mut exp_19, mut exp_sel17, mut exp_17) = (1i64, 0i64, 0i32, 0i64);
    for _ in 0..2 {
        let pvo = probe17.mto(1, 3);
        let vvo = probe17.mto(1, 100);
        if vvo <= 5 {
            exp_19 += 1;
        } else if pvo == 1 {
            exp_16 += 1;
        } else if pvo == 2 {
            exp_sel17 += 1;
        } else {
            exp_17 += 1;
        }
    }
    let (b16, b19, bsel, b17) = (
        env.state.held_e016,
        env.state.held_e019,
        env.state.select_wisps,
        env.state.held_e017,
    );
    assert!(step(&mut env, "use_item:AI17").accepted);
    assert_eq!(env.state.shared.state(), probe17.state());
    assert_eq!(env.state.held_e016, b16 + exp_16);
    assert_eq!(env.state.held_e019, b19 + exp_19);
    assert_eq!(env.state.select_wisps, bsel + exp_sel17);
    assert_eq!(env.state.held_e017, b17 + exp_17);

    // AI21 (`Bpo` :7294): spawns h089 with A0BZ at level 3.
    assert!(step(&mut env, "use_item:AI21").accepted);
    let h089 = env.state.army.units.last().unwrap();
    assert_eq!(h089.raw, "h089");
    assert_eq!(h089.ability_levels.get("A0BZ").copied(), Some(3));
    assert!(env.state.active_items.is_empty());

    // Compat refuses use_item even if active_items is populated.
    let mut c_state = EpisodeState::new(EpisodeConfig::golden(500));
    c_state.reset(500);
    c_state.active_items.insert("AI12".to_owned());
    assert_eq!(build_mask(&mut c_state).status("use_item:AI12"), None);
    assert!(!executable(&mut c_state, "use_item:AI12"));
    assert!(!apply_action(&mut c_state, &Action::from_token("use_item:AI12").unwrap()).accepted);
}
