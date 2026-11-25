//! Wave 4 Group B: 1-per-player fusion caps, `CHCT` `R00G` gate, `ET02` `KNo` alias,
//! `PICK` 2nd `A800` sacrifice, `greedy_fuse` autonomous gates, fusion side effects, and `h06S` Lab
//! researches (`Rhra`/`Rhfc`/`Rhgb`/`Rhpt`).

use std::collections::BTreeSet;

use or_ordr_core::env::{
    available_fuses, available_research, can_fuse, executable, fuse_one, fuse_recipe, greedy_fuse,
    Action, EpisodeEnv,
};
use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeState};
use or_ordr_core::fusion::PICK_TARGET_ABILITY;
use or_ordr_core::upgrades::LAB_RESEARCHES;

fn auto_env() -> EpisodeEnv {
    let mut env = EpisodeEnv::new(EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 700,
        ..EpisodeConfig::default()
    });
    env.reset(700, Difficulty::Easy);
    env.state.army.units.clear();
    env
}

fn compat_env() -> EpisodeEnv {
    let mut env = EpisodeEnv::new(EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 700,
        profile: "compat".to_owned(),
        control_mode: "legacy".to_owned(),
        ..EpisodeConfig::default()
    });
    env.reset(700, Difficulty::Easy);
    env.state.army.units.clear();
    env
}

fn add_units(state: &mut EpisodeState, raws: &[&str]) {
    for raw in raws {
        let unit = state.make_unit(raw);
        state.army.add(unit).expect("add unit");
    }
}

#[test]
fn wave4_one_per_player_fusion_caps_block_second_craft_in_autonomous_only() {
    let cases: [(&str, &[&str], i32, i32); 3] = [
        ("IM05", &["h033", "h03H", "h03S"], 0, 10),
        ("ET04", &["h03C", "h03J", "h044"], 0, 5),
        (
            "A10V",
            &["h065", "h03W", "h041", "h0CK", "h06G"],
            10_000,
            7,
        ),
    ];

    for (ability, ingredients, gold, wood) in cases {
        let mut env = auto_env();
        env.state.gold = gold * 2 + 1000;
        env.state.lumber = wood * 2 + 10;
        add_units(&mut env.state, ingredients);
        assert!(available_fuses(&env.state).contains(&ability.to_owned()));
        assert_eq!(fuse_recipe(&mut env.state, ability), 1);
        assert!(
            env.state.fused_once.contains(ability),
            "{ability} must record in fused_once"
        );

        // Re-stock ingredients + resources: second craft must be blocked everywhere.
        add_units(&mut env.state, ingredients);
        assert!(
            !available_fuses(&env.state).contains(&ability.to_owned()),
            "{ability} must be excluded from available_fuses after first craft"
        );
        assert!(
            !can_fuse(&env.state),
            "{ability} must not satisfy can_fuse after first craft"
        );
        assert_eq!(
            greedy_fuse(&mut env.state),
            0,
            "{ability} must be skipped by greedy_fuse after first craft"
        );
        assert_eq!(
            fuse_one(&mut env.state, ability),
            0,
            "{ability} must fail in fuse_one after first craft"
        );

        // Compat keeps the frozen oracle path uncapped.
        let mut cenv = compat_env();
        cenv.state.gold = gold * 2 + 1000;
        cenv.state.lumber = wood * 2 + 10;
        add_units(&mut cenv.state, ingredients);
        assert_eq!(fuse_one(&mut cenv.state, ability), 1);
        assert!(!cenv.state.fused_once.contains(ability));
        add_units(&mut cenv.state, ingredients);
        assert!(available_fuses(&cenv.state).contains(&ability.to_owned()));
        assert_eq!(fuse_one(&mut cenv.state, ability), 1);
    }
}

#[test]
fn wave4_chct_recipes_require_r00g_or_round_15_in_autonomous() {
    let cases: [(&str, &str); 4] = [
        ("A0K2", "h01L"),
        ("A0K3", "h02M"),
        ("A0K4", "h01O"),
        ("A0K6", "h023"),
    ];

    for (ability, ingredient) in cases {
        let mut env = auto_env();
        env.state.round = 10;
        env.state.lumber = 50;
        env.state.chct = 3;
        add_units(&mut env.state, &[ingredient]);

        assert!(
            !available_fuses(&env.state).contains(&ability.to_owned()),
            "{ability} blocked before R15 without R00G"
        );
        assert!(!can_fuse(&env.state));
        assert_eq!(greedy_fuse(&mut env.state), 0);
        assert_eq!(fuse_one(&mut env.state, ability), 0);

        // Unlock via R00G mission tech before R15.
        env.state.mission_techs.insert("R00G".to_owned());
        assert!(available_fuses(&env.state).contains(&ability.to_owned()));
        assert!(can_fuse(&env.state));
        assert_eq!(fuse_one(&mut env.state, ability), 1);

        // Unlock via round >= 15 without R00G.
        let mut r15_env = auto_env();
        r15_env.state.round = 15;
        r15_env.state.lumber = 50;
        r15_env.state.chct = 3;
        add_units(&mut r15_env.state, &[ingredient]);
        assert!(available_fuses(&r15_env.state).contains(&ability.to_owned()));
        assert_eq!(greedy_fuse(&mut r15_env.state), 1);

        // Compat does not gate on R00G / round 15.
        let mut cenv = compat_env();
        cenv.state.round = 1;
        cenv.state.lumber = 50;
        cenv.state.chct = 3;
        add_units(&mut cenv.state, &[ingredient]);
        assert!(available_fuses(&cenv.state).contains(&ability.to_owned()));
        assert_eq!(fuse_one(&mut cenv.state, ability), 1);
    }
}

#[test]
fn wave4_et02_kno_alias_accepts_h099_and_h0b2_with_teo_capture_restore() {
    for alias_raw in ["H099", "H0B2"] {
        let mut env = auto_env();
        env.state.lumber = 10;
        env.state.item_flags = BTreeSet::from(["AI01".to_owned()]);
        env.state.nv = 1;
        add_units(&mut env.state, &[alias_raw, "h03C", "h02D", "h00K"]);
        let misc = env.state.map.misc.clone();
        {
            let hero = env.state.army.units[0]
                .hero
                .as_mut()
                .expect("alias unit is a hero");
            hero.raise_xp(1200.0, &misc);
            hero.set_attribute(0, 77);
        }

        assert!(
            available_fuses(&env.state).contains(&"ET02".to_owned()),
            "ET02 must accept {alias_raw} as H08T alias"
        );
        assert_eq!(fuse_recipe(&mut env.state, "ET02"), 1);
        assert!(
            !env.state.army.units.iter().any(|u| u.raw == alias_raw),
            "{alias_raw} must be consumed"
        );
        let h0bk = env
            .state
            .army
            .units
            .iter()
            .find(|u| u.raw == "H0BK")
            .expect("H0BK created");
        let h0bk_hero = h0bk.hero.as_ref().expect("H0BK is hero");
        assert!(
            h0bk_hero.xp >= 1200.0,
            "teo_capture must run before consumption and restore XP"
        );
        assert_eq!(h0bk_hero.attribute(0), 77);
    }

    // Priority order: H08T first, then H099, then H0B2.
    let mut prio_env = auto_env();
    prio_env.state.lumber = 10;
    prio_env.state.item_flags = BTreeSet::from(["AI01".to_owned()]);
    prio_env.state.nv = 1;
    add_units(
        &mut prio_env.state,
        &["H0B2", "H099", "H08T", "h03C", "h02D", "h00K"],
    );
    assert_eq!(fuse_recipe(&mut prio_env.state, "ET02"), 1);
    assert!(!prio_env.state.army.units.iter().any(|u| u.raw == "H08T"));
    assert!(prio_env.state.army.units.iter().any(|u| u.raw == "H099"));
    assert!(prio_env.state.army.units.iter().any(|u| u.raw == "H0B2"));

    // Compat does not alias H099 -> H08T.
    let mut cenv = compat_env();
    cenv.state.lumber = 10;
    cenv.state.item_flags = BTreeSet::from(["AI01".to_owned()]);
    cenv.state.nv = 1;
    add_units(&mut cenv.state, &["H099", "h03C", "h02D", "h00K"]);
    assert_eq!(fuse_one(&mut cenv.state, "ET02"), 0);
}

#[test]
fn wave4_pick_recipes_require_and_sacrifice_second_a800_unit_in_autonomous() {
    // A19V: UNIT h09K, h03I, h05W, h06G; GOLD 10000; WOOD 7; PICK A800 -> h0CC
    let ingredients = ["h09K", "h03I", "h05W", "h06G"];

    // 1. Only 1 A800 carrier (h09K itself): blocked everywhere under autonomous.
    let mut env = auto_env();
    env.state.gold = 20_000;
    env.state.lumber = 20;
    add_units(&mut env.state, &ingredients);
    assert_eq!(
        env.state
            .army
            .units
            .iter()
            .filter(|u| u.has_ability(PICK_TARGET_ABILITY))
            .count(),
        1
    );
    assert!(!available_fuses(&env.state).contains(&"A19V".to_owned()));
    assert!(!executable(&mut env.state, "fuse:A19V"));
    assert!(!can_fuse(&env.state));
    assert_eq!(greedy_fuse(&mut env.state), 0);
    assert_eq!(fuse_one(&mut env.state, "A19V"), 0);

    // 2. Add a 2nd A800 carrier (h06T): now legal and sacrifices both h09K and h06T.
    add_units(&mut env.state, &["h06T"]);
    assert!(available_fuses(&env.state).contains(&"A19V".to_owned()));
    assert!(executable(&mut env.state, "fuse:A19V"));
    assert_eq!(fuse_recipe(&mut env.state, "A19V"), 1);
    assert!(env.state.army.units.iter().any(|u| u.raw == "h0CC"));
    assert!(
        !env.state.army.units.iter().any(|u| u.raw == "h06T"),
        "the 2nd A800 carrier must be sacrificed (jNo :55768)"
    );
    assert_eq!(
        env.state
            .army
            .units
            .iter()
            .filter(|u| u.has_ability(PICK_TARGET_ABILITY))
            .count(),
        0
    );

    // 3. Compat only requires 1 A800 carrier and does not sacrifice a 2nd one.
    let mut cenv = compat_env();
    cenv.state.gold = 20_000;
    cenv.state.lumber = 20;
    add_units(&mut cenv.state, &ingredients);
    assert!(available_fuses(&cenv.state).contains(&"A19V".to_owned()));
    assert_eq!(fuse_one(&mut cenv.state, "A19V"), 1);
    assert!(cenv.state.army.units.iter().any(|u| u.raw == "h0CC"));
}

#[test]
fn wave4_greedy_fuse_enforces_king_block_and_runs_on_fusion_under_autonomous() {
    // ET05 carries KING and sets line_gold_mult += 0.3 in on_fusion.
    let et05_ingredients = ["h02P", "h03Y", "h029", "h01Z", "h015", "h014", "h010"];

    let mut blocked = auto_env();
    blocked.state.lumber = 10;
    blocked.state.vv = 1;
    add_units(&mut blocked.state, &et05_ingredients);
    assert_eq!(
        greedy_fuse(&mut blocked.state),
        0,
        "autonomous greedy_fuse must enforce king_blocked_recipe"
    );

    let mut allowed = auto_env();
    allowed.state.lumber = 10;
    add_units(&mut allowed.state, &et05_ingredients);
    assert_eq!(greedy_fuse(&mut allowed.state), 1);
    assert!(
        (allowed.state.line_gold_mult - 0.3).abs() < 1e-9,
        "autonomous greedy_fuse must invoke on_fusion"
    );

    // Compat greedy_fuse ignores king_blocked_recipe and skips autonomous on_fusion side effects.
    let mut cenv = compat_env();
    cenv.state.lumber = 10;
    cenv.state.vv = 1;
    add_units(&mut cenv.state, &et05_ingredients);
    assert_eq!(greedy_fuse(&mut cenv.state), 1);
    assert_eq!(cenv.state.line_gold_mult, 0.0);
}

#[test]
fn wave4_fusion_side_effects_for_et05_tr02_tr30_et10() {
    let mut env = auto_env();
    env.state.lumber = 50;

    // ET05 -> line_gold_mult += 0.3
    add_units(
        &mut env.state,
        &["h02P", "h03Y", "h029", "h01Z", "h015", "h014", "h010"],
    );
    assert_eq!(fuse_recipe(&mut env.state, "ET05"), 1);
    assert!((env.state.line_gold_mult - 0.3).abs() < 1e-9);

    // TR02 -> ponegryph_decoder_present = true
    let mut env_tr02 = auto_env();
    add_units(
        &mut env_tr02.state,
        &["h02X", "h02R", "h01A", "h00O", "h04S"],
    );
    assert_eq!(fuse_recipe(&mut env_tr02.state, "TR02"), 1);
    assert!(env_tr02.state.ponegryph_decoder_present);

    // TR30 -> hero_aj = hero_aj.max(1) and ponegryph_decoder_present = true
    let mut env_tr30 = auto_env();
    add_units(&mut env_tr30.state, &["h0AN", "h055", "h01R", "h04S"]);
    assert_eq!(fuse_recipe(&mut env_tr30.state, "TR30"), 1);
    assert_eq!(env_tr30.state.hero_aj, 1);
    assert!(env_tr30.state.ponegryph_decoder_present);

    // ET10 -> ponegryph_decoder_present = true
    let mut env_et10 = auto_env();
    env_et10.state.lumber = 10;
    add_units(&mut env_et10.state, &["h087", "h042", "h046", "h022"]);
    assert_eq!(fuse_recipe(&mut env_et10.state, "ET10"), 1);
    assert!(env_et10.state.ponegryph_decoder_present);

    // Compat does not trigger autonomous side effects.
    let mut cenv = compat_env();
    add_units(&mut cenv.state, &["h0AN", "h055", "h01R", "h04S"]);
    assert_eq!(fuse_recipe(&mut cenv.state, "TR30"), 1);
    assert_eq!(cenv.state.hero_aj, 0);
    assert!(!cenv.state.ponegryph_decoder_present);
}

#[test]
fn wave4_h06s_lab_researches_and_global_auras() {
    let mut env = auto_env();

    // Verify map w3a parsed A0P8..A0PB with expected magnitudes.
    let (a0p8, r8) = env
        .state
        .map
        .aura_ext_rows
        .get("A0P8")
        .copied()
        .expect("A0P8 in map.aura_ext_rows");
    assert!((a0p8.damage_taken - 0.12).abs() < 1e-6);
    assert_eq!(r8, 99_999.0);

    let (a0p9, r9) = env
        .state
        .map
        .aura_ext_rows
        .get("A0P9")
        .copied()
        .expect("A0P9 in map.aura_ext_rows");
    assert!((a0p9.movement_speed - (-0.10)).abs() < 1e-6);
    assert!(a0p9.targets_enemies);
    assert_eq!(r9, 1850.0);

    let a0pa = env
        .state
        .map
        .regen_aura_rows
        .get("A0PA")
        .copied()
        .expect("A0PA in map.regen_aura_rows");
    assert!((a0pa.life_regen - 0.45).abs() < 1e-6);
    assert_eq!(a0pa.radius, 99_999.0);

    let a0pb = env
        .state
        .map
        .regen_aura_rows
        .get("A0PB")
        .copied()
        .expect("A0PB in map.regen_aura_rows");
    assert!((a0pb.mana_regen - 0.80).abs() < 1e-6);
    assert_eq!(a0pb.radius, 99_999.0);

    // Unaffordable at start.
    assert!(available_research(&env.state)
        .iter()
        .all(|id| !LAB_RESEARCHES.iter().any(|r| r.id == id)));

    // Fund all 4 researches: 15k+15k+25k+25k = 80k gold, 1+2+2+3 = 8 wood.
    env.state.gold = 80_000;
    env.state.lumber = 8;
    let avail = available_research(&env.state);
    for r in &LAB_RESEARCHES {
        assert!(
            avail.contains(&r.id.to_owned()),
            "{} must be in available_research",
            r.id
        );
        let tok = format!("research:{}", r.id);
        assert!(executable(&mut env.state, &tok));
        assert_eq!(env.mask().status(&tok), Some("allowed"));
    }

    let base_life_regen = env.state.spell_aura_life_regen(0.0, 0.0, 0.0);
    let base_mana_regen = env.state.spell_aura_mana_regen(0.0, 0.0, 0.0);

    for (idx, r) in LAB_RESEARCHES.iter().enumerate() {
        let action = Action::from_token(&format!("research:{}", r.id)).expect("research token");
        let outcome = env.step(&action);
        assert!(outcome.accepted, "research {} must be accepted", r.id);
        assert!(env.state.techs.contains(r.id));
        assert_eq!(env.state.levels.get(r.id), 1);
        assert_eq!(env.state.researched, (idx + 1) as i64);
        assert!(!available_research(&env.state).contains(&r.id.to_owned()));
        assert!(!executable(&mut env.state, &format!("research:{}", r.id)));
    }

    assert_eq!(env.state.gold, 0);
    assert_eq!(env.state.lumber, 0);
    assert_eq!(env.state.item_aura_extents.len(), 2);
    assert_eq!(env.state.item_regen_auras.len(), 2);
    assert!((env.state.spell_aura_life_regen(0.0, 0.0, 0.0) - (base_life_regen + 0.45)).abs() < 1e-6);
    assert!((env.state.spell_aura_mana_regen(0.0, 0.0, 0.0) - (base_mana_regen + 0.80)).abs() < 1e-6);

    // Compat does not expose Lab researches.
    let mut cenv = compat_env();
    cenv.state.gold = 100_000;
    cenv.state.lumber = 20;
    let cavail = available_research(&cenv.state);
    for r in &LAB_RESEARCHES {
        assert!(!cavail.contains(&r.id.to_owned()));
    }
}
