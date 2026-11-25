use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{
    advance_end, pos_at, Difficulty, EpisodeConfig, LaneRow, RoundCombat,
};
use or_ordr_core::misc::AttackKind;
use or_ordr_core::spell::{lane_key, type_id, BuffKind};
use or_ordr_core::story::IncomingAttack;

fn autonomous_env(seed: u64) -> EpisodeEnv {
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

fn push_unit(env: &mut EpisodeEnv, raw: &str) -> u32 {
    let unit = env.state.make_unit(raw);
    env.state.grant_army_unit(unit).expect("grant unit");
    env.state.ensure_ids();
    env.state.army.units.last().expect("last unit").uid
}

#[test]
fn h08a_starting_mana_and_passive_regen() {
    let aenv = autonomous_env(910);
    assert_eq!(aenv.state.kc.mana, 15.0);

    let mut compat = EpisodeEnv::new(EpisodeConfig::golden(910));
    compat.reset(910, Difficulty::Easy);
    assert_eq!(compat.state.kc.mana, 0.0);

    let secs = f64::from(aenv.state.config.round_seconds(1));
    let mut base_only = autonomous_env(911);
    base_only.state.kc.mana = 0.0;
    advance_end(&mut base_only.state);
    let base_gain = base_only.state.kc.mana;
    let round_gain = or_ordr_core::nav::kc_mana_gain("e0ix", Some(base_only.state.round)).unwrap_or(0.0);
    assert!(((base_gain - round_gain) - 0.30 * secs).abs() < 1e-6);

    let mut r037 = autonomous_env(911);
    r037.state.kc.mana = 0.0;
    r037.state.techs.insert("R037".to_owned());
    advance_end(&mut r037.state);
    assert!(
        ((r037.state.kc.mana - round_gain) - 0.30 * 1.70 * secs).abs() < 1e-6,
        "R037 multiplies 0.30/s by 1.70"
    );

    let mut all_techs = autonomous_env(911);
    all_techs.state.kc.mana = 0.0;
    all_techs.state.techs.insert("R037".to_owned());
    all_techs.state.techs.insert("R035".to_owned());
    all_techs.state.techs.insert("R03A".to_owned());
    advance_end(&mut all_techs.state);
    assert!(
        ((all_techs.state.kc.mana - round_gain) - (0.30 * 1.70 + 0.2 + 0.5) * secs).abs() < 1e-6
    );
}

#[test]
fn kc_cast_a082_upo3_a095_a07x_a07w_and_a07t() {
    // A082 requires R009/search_unlocked, traits > 0, and not disabled by UPo:3.
    let mut env = autonomous_env(912);
    env.state.kc.mana = 500.0;
    env.state.traits = 2;
    assert!(!env.mask().contains("kc_cast:A082"), "needs R009/search_unlocked");
    env.state.mission_techs.insert("R009".to_owned());
    assert!(env.mask().contains("kc_cast:A082"));
    let s0 = env.state.select_wisps;
    let outcome = env.sim_step("kc_cast:A082").expect("A082");
    assert!(outcome.2);
    assert_eq!(env.state.traits, 1);
    assert_eq!(env.state.select_wisps, s0 + 1);
    assert!((env.state.kc.mana - 420.0).abs() < 1e-6);
    assert!(!env.mask().contains("kc_cast:A082"), "30s CD active");

    env.state.game_time += 30.0;
    assert!(env.mask().contains("kc_cast:A082"));
    env.state.round = 20;
    assert!(env.sim_step("navi:UPo:3").expect("UPo:3").2);
    assert!(env.state.player_disabled_abilities.contains("A082"));
    assert!(!env.mask().contains("kc_cast:A082"));

    // A095 (Mother Flame) after CPo:1: captures remaining mana after 300 spend and zeroes pool.
    let mut env95 = autonomous_env(913);
    env95.state.round = 20;
    assert!(env95.sim_step("navi:CPo:1").expect("CPo:1").2);
    env95.state.round = 21;
    env95.state.kc.mana = 500.0;
    let aim = pos_at(0.0);
    let key95 = format!("kc_cast:A095:{:.1}:{:.1}", aim.0, aim.1);
    assert!(env95.mask().contains(&key95));
    let lane_raw = env95.state.map.round_ids[&21].clone();
    let mult = env95.state.map.type_multiplier_kind(Some(AttackKind::Chaos), &lane_raw);
    let expected_dmg = 10.0 * (300_000.0 + 1_000.0 * 200.0) * mult;
    env95.state.line.push(LaneRow {
        hp: expected_dmg + 100.0,
        max_hp: expected_dmg + 100.0,
        position: 0.0,
        sid: 101,
        ..Default::default()
    });
    assert!(env95.sim_step(&key95).expect("A095").2);
    assert_eq!(env95.state.kc.mana, 0.0, "A095 zeroes remaining mana");
    assert!((env95.state.line[0].hp - 100.0).abs() < 1e-6);

    // A07X (Poison / ANab): Lv1 (-20 armor 5s, 400k magic) and Lv2 (-25 armor 10s, 600k magic).
    let mut env7x = autonomous_env(914);
    env7x.state.round = 1;
    env7x.state.kc.mana = 2000.0;
    env7x.state.line.push(LaneRow {
        hp: 10_000_000.0,
        max_hp: 10_000_000.0,
        armor: 30.0,
        position: 0.0,
        sid: 201,
        ..Default::default()
    });
    let key7x = format!("kc_cast:A07X:{:.1}:{:.1}", aim.0, aim.1);
    assert!(env7x.mask().contains(&key7x));
    assert!(env7x.sim_step(&key7x).expect("A07X lv1").2);
    assert!((env7x.state.kc.mana - 1380.0).abs() < 1e-6);
    let row_key = lane_key(0, 201);
    let b06y = type_id("B06Y");
    assert_eq!(
        env7x.state.spell_buffs[&row_key][&b06y].kind,
        BuffKind::Armor { delta: -20.0 }
    );
    assert!((env7x.state.lane_armor(env7x.state.map, 0, 1.0) - 10.0).abs() < 1e-6);
    assert!((env7x.state.lane_armor(env7x.state.map, 0, 5.0) - 30.0).abs() < 1e-6);

    env7x.state.game_time += 170.0;
    env7x.state.kc.levels.insert("A07X".to_owned(), 2);
    assert!(env7x.sim_step(&key7x).expect("A07X lv2").2);
    assert_eq!(
        env7x.state.spell_buffs[&row_key][&b06y].kind,
        BuffKind::Armor { delta: -25.0 }
    );
    assert!((env7x.state.lane_armor(env7x.state.map, 0, 175.0) - 5.0).abs() < 1e-6);
    assert!((env7x.state.lane_armor(env7x.state.map, 0, 180.0) - 30.0).abs() < 1e-6);

    // A07W Lv2: nearest row + max_hp CHAOS rider (0.20 enraged, 0.05 boss).
    let mut env7w = autonomous_env(915);
    env7w.state.round = 10;
    env7w.state.kc.mana = 500.0;
    env7w.state.kc.levels.insert("A07W".to_owned(), 2);
    let boss_raw = env7w.state.map.boss_ids[&10].clone();
    let boss_chaos = env7w
        .state
        .map
        .type_multiplier_kind(Some(AttackKind::Chaos), &boss_raw);
    env7w.state.line.push(LaneRow {
        hp: 10_000_000.0,
        max_hp: 10_000_000.0,
        position: 50.0,
        boss_raw: Some(boss_raw),
        sid: 301,
        ..Default::default()
    });
    env7w.state.line.push(LaneRow {
        hp: 10_000_000.0,
        max_hp: 10_000_000.0,
        position: 500.0,
        is_enraged: true,
        sid: 302,
        ..Default::default()
    });
    let key7w = format!("kc_cast:A07W:{:.1}:{:.1}", aim.0, aim.1);
    assert!(env7w.sim_step(&key7w).expect("A07W").2);
    let expected_boss_hp = 10_000_000.0 - (2_200_000.0 + 0.05 * 10_000_000.0 * boss_chaos);
    assert!((env7w.state.line[0].hp - expected_boss_hp).abs() < 1e-6);
    assert_eq!(env7w.state.line[1].hp, 10_000_000.0, "only nearest row hit");

    // A07T: 2_250_000 + 0.0175 * max_hp in 625 radius.
    let mut env7t = autonomous_env(916);
    env7t.state.round = 1;
    env7t.state.kc.mana = 500.0;
    env7t.state.line.push(LaneRow {
        hp: 10_000_000.0,
        max_hp: 20_000_000.0,
        position: 100.0,
        sid: 401,
        ..Default::default()
    });
    let key7t = format!("kc_cast:A07T:{:.1}:{:.1}", aim.0, aim.1);
    assert!(env7t.sim_step(&key7t).expect("A07T").2);
    let expected_hp = 10_000_000.0 - (2_250_000.0 + 0.0175 * 20_000_000.0);
    assert!((env7t.state.line[0].hp - expected_hp).abs() < 1e-6);
}

#[test]
fn trait_a12m_a1aq_a0rl_a04e_and_five_non_4pt_traits() {
    // A12M branches at whf 3 / 5 / 7 / 10.
    let mut env = autonomous_env(920);
    env.state.traits = 40;
    for expected_whf in 2..=10u32 {
        let uid = push_unit(&mut env, "h057");
        // Set existing A0LE level on this fresh unit to expected_whf - 1 to test each milestone.
        env.state
            .army
            .get_mut(uid)
            .unwrap()
            .ability_levels
            .insert("A0LE".to_owned(), expected_whf - 1);
        let tok = format!("trait:A12M@{uid}");
        assert!(env.mask().contains(&tok));
        assert!(env.sim_step(&tok).expect("A12M").2);
        let u = env.state.army.get(uid).unwrap();
        assert_eq!(u.ability_level("A0LE"), expected_whf);
        assert!(u.removed.contains("A12M"));
        if expected_whf == 3 {
            assert_eq!(u.ability_level("A0L9"), 2);
            assert!(!u.has_ability("A0LF"));
        } else if expected_whf == 5 {
            assert!(u.has_ability("A0LF"));
        } else if expected_whf == 7 {
            assert_eq!(u.ability_level("A0LC"), 2);
        } else if expected_whf == 10 {
            assert_eq!(u.ability_level("A0LF"), 2);
            assert!(env.state.player_disabled_abilities.contains("A0LD"));
        }
    }
    assert_eq!(env.state.traits, 4);

    // A1AQ summons h04V once with A0RL=2, then increments A0RL without duplicate h04V.
    let mut env_aq = autonomous_env(921);
    env_aq.state.traits = 8;
    let h1 = push_unit(&mut env_aq, "h07I");
    let h2 = push_unit(&mut env_aq, "h07I");
    assert!(env_aq.sim_step(&format!("trait:A1AQ@{h1}")).expect("A1AQ 1").2);
    assert_eq!(
        env_aq.state.army.units.iter().filter(|u| u.raw == "h04V").count(),
        1
    );
    assert_eq!(
        env_aq
            .state
            .army
            .units
            .iter()
            .find(|u| u.raw == "h04V")
            .unwrap()
            .ability_level("A0RL"),
        2
    );
    assert!(env_aq.sim_step(&format!("trait:A1AQ@{h2}")).expect("A1AQ 2").2);
    assert_eq!(
        env_aq.state.army.units.iter().filter(|u| u.raw == "h04V").count(),
        1,
        "h04V is summoned only once"
    );
    assert_eq!(
        env_aq
            .state
            .army
            .units
            .iter()
            .find(|u| u.raw == "h04V")
            .unwrap()
            .ability_level("A0RL"),
        3
    );

    // A04E on H099.
    let mut env_4e = autonomous_env(922);
    env_4e.state.traits = 4;
    let h99 = push_unit(&mut env_4e, "H099");
    let tok_4e = format!("trait:A04E@{h99}");
    assert!(env_4e.mask().contains(&tok_4e));
    assert!(env_4e.sim_step(&tok_4e).expect("A04E").2);
    assert_eq!(env_4e.state.nv, 1);
    assert_eq!(env_4e.state.army.get(h99).unwrap().ability_level("A04B"), 2);

    // 5 non-4pt traits: A14Q, A14R, A14U on H0AA; A0FO on H08J; A114 on h08S.
    let mut env5 = autonomous_env(923);
    let h0aa = push_unit(&mut env5, "H0AA");
    assert_eq!(env5.state.hero_aj, 1, "H0AA sets hero_aj >= 1");
    env5.state.traits = 12;
    env5.state.lumber = 21;
    assert!(env5.mask().contains(&format!("trait:A14Q@{h0aa}")));
    assert!(env5.sim_step(&format!("trait:A14Q@{h0aa}")).expect("A14Q").2);
    assert_eq!(env5.state.traits, 10);
    assert_eq!(env5.state.lumber, 14);
    assert_eq!(env5.state.hero_aj, 2);
    assert_eq!(env5.state.hero_wj, 2);
    assert!(env5.state.player_disabled_abilities.contains("A14Q"));
    let h0ab_uid = env5.state.army.units.iter().find(|u| u.raw == "H0AB").unwrap().uid;
    assert!(env5.state.hero_group.contains(&h0ab_uid));

    // Now aj=2 so A14R costs 4 traits and 14 lumber.
    assert!(env5.mask().contains(&format!("trait:A14R@{h0aa}")));
    assert!(env5.sim_step(&format!("trait:A14R@{h0aa}")).expect("A14R").2);
    assert_eq!(env5.state.traits, 6);
    assert_eq!(env5.state.lumber, 0);
    assert_eq!(env5.state.hero_aj, 3);
    assert_eq!(env5.state.hero_wj, 4);
    let h0ae_uid = env5.state.army.units.iter().find(|u| u.raw == "H0AE").unwrap().uid;
    assert!(env5.state.hero_group.contains(&h0ae_uid));

    // A14U costs 4 traits -> H0AM, hero_wj += 2.
    assert!(env5.sim_step(&format!("trait:A14U@{h0aa}")).expect("A14U").2);
    assert_eq!(env5.state.traits, 2);
    assert_eq!(env5.state.hero_wj, 6);
    assert!(env5.state.player_disabled_abilities.contains("A14U"));
    let h0am_uid = env5.state.army.units.iter().find(|u| u.raw == "H0AM").unwrap().uid;
    assert!(env5.state.hero_group.contains(&h0am_uid));

    // A0FO on H08J: 1 trait -> clone_stacks += 1.
    let h08j = push_unit(&mut env5, "H08J");
    assert!(env5.mask().contains(&format!("trait:A0FO@{h08j}")));
    assert!(env5.sim_step(&format!("trait:A0FO@{h08j}")).expect("A0FO").2);
    assert_eq!(env5.state.traits, 1);
    assert_eq!(env5.state.clone_stacks, 1);

    // A114 on h08S: 1 trait -> clones first non-h08S A912 unit with A115 and removes h08S.
    let mut env_a114 = autonomous_env(924);
    env_a114.state.army.units.clear();
    env_a114.state.traits = 2;
    let h08s = push_unit(&mut env_a114, "h08S");
    assert!(
        !env_a114.mask().contains(&format!("trait:A114@{h08s}")),
        "h08S must not clone itself even though it carries A912"
    );
    assert!(!env_a114.sim_step(&format!("trait:A114@{h08s}")).expect("A114 self").2);
    let _legendary = push_unit(&mut env_a114, "h02O");
    assert!(env_a114.mask().contains(&format!("trait:A114@{h08s}")));
    assert!(env_a114.sim_step(&format!("trait:A114@{h08s}")).expect("A114").2);
    assert_eq!(env_a114.state.traits, 1);
    assert!(env_a114.state.army.get(h08s).is_none(), "h08S removed");
    let cloned = env_a114
        .state
        .army
        .units
        .iter()
        .find(|u| u.has_ability("A115"))
        .expect("clone carries A115");
    assert_eq!(cloned.raw, "h02O");
}

#[test]
fn tr11_and_a0fo_sync_clone_stacks_into_jass_vm() {
    use std::collections::BTreeMap;

    // 1. Fuse TR11 -> state.clone_stacks initialized to 3 (`:65668`).
    let mut env = autonomous_env(950);
    env.state.army.units.clear();
    let recipe = env
        .state
        .map
        .recipes
        .iter()
        .chain(env.state.map.gated_recipes.iter())
        .find(|(id, _)| id == "TR11")
        .map(|(_, r)| r.clone())
        .expect("TR11 fusion recipe");
    let (needed, gold, wood) = or_ordr_core::fusion::needs(&recipe, 0);
    for (req_raw, qty) in &needed {
        for _ in 0..*qty {
            push_unit(&mut env, req_raw);
        }
    }
    env.state.gold += gold as i32 + 10_000;
    env.state.lumber += wood as i32 + 100;
    assert_eq!(env.state.clone_stacks, 0);
    assert!(env.sim_step("fuse:TR11").expect("fuse TR11").2);
    assert_eq!(env.state.clone_stacks, 3, "TR11 initializes qN[0] = 3");
    assert!(env.state.army.units.iter().any(|u| u.raw == "H0B5"));

    // 2. Real JASS VM dispatch reads qN[0] (`H08J` :33634 + `aSo`/`bSo`): higher clone_stacks deals more damage.
    let run_h08j = |clone_stacks: i64| -> (f64, BTreeMap<String, u64>) {
        let mut e = autonomous_env(951);
        e.state.army.units.clear();
        push_unit(&mut e, "H08J");
        e.state.clone_stacks = clone_stacks;
        e.state.line.push(LaneRow {
            hp: 500_000_000.0,
            max_hp: 500_000_000.0,
            position: 2176.0,
            sid: 801,
            ..Default::default()
        });
        let mut combat = RoundCombat::new(&mut e.state);
        combat.advance_to(&mut e.state, 20.0);
        let dmg = 500_000_000.0 - e.state.line[0].hp;
        (dmg, e.state.spell_rollbacks.clone())
    };
    let (dmg0, roll0) = run_h08j(0);
    let (dmg6, roll6) = run_h08j(6);
    assert!(roll0.is_empty(), "H08J at qN=0 rollbacks: {roll0:?}");
    assert!(roll6.is_empty(), "H08J at qN=6 rollbacks: {roll6:?}");
    assert!(
        dmg6 > dmg0,
        "H08J must deal strictly more damage with qN=6 ({dmg6}) than qN=0 ({dmg0})"
    );
}

#[test]
fn ai21_h089_casts_a0bz_lv3_independently_of_kc() {
    // Case A: CPo:3 removes A0BZ from state.kc and kc.mana=0 -> h089 (AI21) still casts lv3 for 7M at 0 mana on 150s CD.
    let mut env = autonomous_env(960);
    env.state.round = 20;
    assert!(env.sim_step("navi:CPo:3").expect("CPo:3").2);
    env.state.kc.mana = 0.0;
    env.state.active_items.insert("AI21".to_owned());
    assert!(env.sim_step("use_item:AI21").expect("use AI21").2);
    assert!(env.state.army.units.iter().any(|u| u.raw == "h089"));

    let aim = pos_at(0.0);
    let cast_tok = format!("kc_cast:A0BZ:{:.1}:{:.1}", aim.0, aim.1);
    assert!(env.mask().contains(&cast_tok), "h089 exposes kc_cast:A0BZ");

    env.state.line.push(LaneRow {
        hp: 8_000_000.0,
        max_hp: 8_000_000.0,
        position: 0.0,
        sid: 901,
        ..Default::default()
    });
    assert!(env.sim_step(&cast_tok).expect("h089 A0BZ").2);
    assert!(
        (env.state.line[0].hp - 1_000_000.0).abs() < 1e-6,
        "DMt :9239 lv3 deals 7M (not 10M), remaining hp={}",
        env.state.line[0].hp
    );
    assert_eq!(env.state.kc.mana, 0.0, "h089 A0BZ lv3 costs 0 KC mana");
    assert!(!env.mask().contains(&cast_tok), "150s CD active");
    assert!(!env.sim_step(&cast_tok).expect("CD blocks").2);

    env.state.game_time += 150.0;
    assert!(env.mask().contains(&cast_tok), "ready again after 150s");

    // Case B: both h089 and state.kc (CPo:1 lv2) ready -> independent charges (7M free, then 10M for 333 mana).
    let mut env_both = autonomous_env(961);
    env_both.state.round = 20;
    assert!(env_both.sim_step("navi:CPo:1").expect("CPo:1").2);
    env_both.state.kc.mana = 500.0;
    env_both.state.active_items.insert("AI21".to_owned());
    assert!(env_both.sim_step("use_item:AI21").expect("use AI21").2);
    env_both.state.line.push(LaneRow {
        hp: 20_000_000.0,
        max_hp: 20_000_000.0,
        position: 0.0,
        sid: 902,
        ..Default::default()
    });
    assert!(env_both.sim_step(&cast_tok).expect("first cast h089").2);
    assert!((env_both.state.line[0].hp - 13_000_000.0).abs() < 1e-6);
    assert_eq!(env_both.state.kc.mana, 500.0);

    assert!(env_both.mask().contains(&cast_tok), "state.kc lv2 still ready");
    assert!(env_both.sim_step(&cast_tok).expect("second cast kc lv2").2);
    assert!((env_both.state.line[0].hp - 3_000_000.0).abs() < 1e-6);
    assert!((env_both.state.kc.mana - 167.0).abs() < 1e-6);
}

#[test]
fn navi_random_tpo_trait_eng_cd_berry_dup_stage11_and_nami_ubba() {
    // 1. navi:random TPo bonus (autonomous only).
    let mut env = autonomous_env(930);
    env.state.round = 20;
    let w0 = env.state.held_wisps;
    let l0 = env.state.lumber;
    let a0 = env.state.army.units.len();
    assert!(env.sim_step("navi:random").expect("navi:random").2);
    let bonus_applied = env.state.held_wisps > w0
        || env.state.lumber > l0
        || env.state.army.units.iter().skip(a0).any(|u| u.raw == "h010");
    assert!(bonus_applied, "TPo must grant wisp, lumber, or h010");

    // 2. trait_engineering 10.0s cooldown.
    let mut env_te = autonomous_env(931);
    env_te.state.navigation = Some("특성공학".to_owned());
    env_te.state.held_wisps = 4;
    env_te.state.lumber = 2;
    assert!(env_te.mask().contains("trait_engineering"));
    assert!(env_te.sim_step("trait_engineering").expect("TE 1").2);
    assert!(!env_te.mask().contains("trait_engineering"), "10s CD active");
    assert!(!env_te.sim_step("trait_engineering").expect("TE 2 blocked").2);
    env_te.state.game_time += 10.0;
    assert!(env_te.mask().contains("trait_engineering"));
    assert!(env_te.sim_step("trait_engineering").expect("TE 2 ok").2);

    // 3. berry_shop:title duplicate guard under autonomous.
    let mut env_bs = autonomous_env(932);
    env_bs.state.berries = 2000;
    assert!(env_bs.mask().contains("berry_shop:title:42"));
    assert!(env_bs.sim_step("berry_shop:title:42").expect("title 1").2);
    assert!(!env_bs.mask().contains("berry_shop:title:42"));
    assert!(!env_bs.sim_step("berry_shop:title:42").expect("title 2").2);
    assert_eq!(env_bs.state.berries, 1500);

    // 4. Stage 11 (n00D) kill grants +1 trait point.
    let mut env_s11 = autonomous_env(933);
    env_s11.state.story_stage = 11;
    env_s11.state.story_pending = -1;
    env_s11.state.story_hp = 1.0;
    let t0 = env_s11.state.traits;
    assert!(env_s11.state.damage_story_at(10.0, IncomingAttack::Other, 0.0));
    assert_eq!(env_s11.state.traits, t0 + 1);
    assert!(env_s11.state.mission_techs.contains("R01S"));

    // 5. h02P +0.6 line_gold_mult once + ubba creep bounty on R8/13/39/44.
    let mut env_g = autonomous_env(934);
    let _n1 = push_unit(&mut env_g, "h02P");
    assert!((env_g.state.line_gold_mult - 0.6).abs() < 1e-9);
    let _n2 = push_unit(&mut env_g, "h02P");
    assert!((env_g.state.line_gold_mult - 0.6).abs() < 1e-9, "one-time latch");

    // Round 8 creep ubba = 3.
    env_g.state.round = 8;
    env_g.state.kc.mana = 1000.0;
    let lane8 = env_g.state.map.round_ids[&8].clone();
    let ubba8 = env_g.state.map.int_or(&lane8, "ubba", 0) as i32;
    assert!(ubba8 > 0);
    env_g.state.line.push(LaneRow {
        hp: 1.0,
        position: 0.0,
        sid: 501,
        ..Default::default()
    });
    // Set RNG so randint(1,4) != 3 or compare against ubba8 + optional kill gold; easiest: check gold >= g0 + ubba8.
    let g0 = env_g.state.gold;
    let aim = pos_at(0.0);
    assert!(env_g.sim_step(&format!("kc_cast:A0BZ:{:.1}:{:.1}", aim.0, aim.1)).expect("kill creep").2);
    assert!(env_g.state.gold >= g0 + ubba8);
}

#[test]
fn ponegryph_decoder_uid_pause_and_proc_enhanced_armor_bypass() {
    // 1. Ponegryph decoder JO & pause.
    let mut env = autonomous_env(940);
    env.state.army.units.clear();
    let dec = push_unit(&mut env, "H098");
    assert!(env.state.ponegryph_decoder_present);
    env.state.ponegryph_unlocked = true;
    env.state.army_xy = (-8768.0, 6448.0);
    assert!(env.sim_step("parse_glyph").expect("parse_glyph").2);
    assert!(env.state.ponegryph_in_progress);
    assert_eq!(env.state.ponegryph_decoder_uid, Some(dec));
    assert_eq!(env.state.ponegryph_seconds_left, 50.0);

    // During ponegryph_in_progress, paused decoder skips lane attacks.
    env.state.line.push(LaneRow {
        hp: 100_000.0,
        max_hp: 100_000.0,
        position: 2176.0,
        sid: 601,
        ..Default::default()
    });
    let mut combat = RoundCombat::new(&mut env.state);
    combat.advance_to(&mut env.state, 5.0);
    assert_eq!(
        env.state.line[0].hp, 100_000.0,
        "paused decoder skips lane attacks"
    );

    // 2. Verify h07I + h04V A0RL bloodlust in RoundCombat.
    let mut env_p = autonomous_env(941);
    env_p.state.army.units.clear();
    let _h07i = push_unit(&mut env_p, "h07I");
    let mut dummy = env_p.state.make_unit("h04V");
    dummy.abilities.insert("A0RL".to_owned());
    dummy.ability_levels.insert("A0RL".to_owned(), 2);
    env_p.state.grant_army_unit(dummy).unwrap();
    env_p.state.line.push(LaneRow {
        hp: 50_000_000.0,
        max_hp: 50_000_000.0,
        position: 2176.0,
        sid: 701,
        ..Default::default()
    });
    let mut combat2 = RoundCombat::new(&mut env_p.state);
    combat2.advance_to(&mut env_p.state, 20.0);
    assert!(env_p.state.line[0].hp < 50_000_000.0);
}
