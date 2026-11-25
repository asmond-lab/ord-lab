//! Regression tests for Scope 1 Findings #1–#11 (`or-ordr-core` simulator parity vs WC3 map).
//!
//! Each test pins the exact `war3map-recovered.j` / `war3map.w3a` / `war3map.w3u` / `war3map.w3q`
//! contract under `autonomous` while confirming `compat` stays untouched.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{
    advance_end, Difficulty, EpisodeConfig, EpisodeState, LaneRow, MapData, RoundCombat,
};
use or_ordr_core::spell::{body_key, type_id, Body};
use or_ordr_core::story::{IncomingAttack, LANE_HOLD as LC};

fn autonomous_state(difficulty: Difficulty, seed: u64) -> EpisodeState {
    let config = EpisodeConfig {
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        auto_research: false,
        auto_shop: false,
        wisp_track: "held".to_owned(),
        step_mode: "round".to_owned(),
        story_track: "cited-route".to_owned(),
        difficulty,
        seed,
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(seed);
    state
}

fn step_one_tick(combat: &mut RoundCombat, state: &mut EpisodeState) {
    let target = combat.t + 0.05;
    combat.advance_to(state, target);
}

fn seed_dummy_lane(state: &mut EpisodeState, position: f64, armor: f64, speed: i64) {
    state.line.push(LaneRow {
        hp: 1.0e12,
        armor,
        speed,
        position,
        boss_raw: None,
        a11s: 21,
        a9a1: 1,
        a04m: 0,
        a11y: Default::default(),
        max_hp: 1.0e12,
        regen: 0.0,
        sid: {
            state.lane_sid += 1;
            state.lane_sid
        },
        ..Default::default()
    });
}

/// Finding #1: `ACac` flat damage (`Ear4=1`) adds a flat bonus before multipliers rather than a
/// `20,001x` multiplier; `atar` (`self_only`/`not_self`/`targets_enemies`), carrier position, and
/// ability levels are honored.
#[test]
fn finding_1_flat_acac_adds_flat_bonus_not_multiplier() {
    let map = MapData::global().expect("map");

    // Verify `w3a` parsing of Ear4=1 flat ACac rows, multi-level rows, and atar flags.
    let (a0ay, a0ay_r) = map.aura_ext_rows.get("A0AY").copied().expect("A0AY");
    assert_eq!(a0ay.flat_damage, 20_000.0, "A0AY Ear4=1 is +20,000 flat");
    assert_eq!(
        a0ay.damage_taken, 0.0,
        "A0AY must NOT be a 20000x percent multiplier"
    );
    assert_eq!(a0ay_r, 850.0);
    assert!(!a0ay.self_only && !a0ay.targets_enemies);

    let (a0nl_1, _) = map.aura_ext_at("A0NL", 1).expect("A0NL lv1");
    let (a0nl_6, _) = map.aura_ext_at("A0NL", 6).expect("A0NL lv6");
    assert_eq!(a0nl_1.flat_damage, 10_000.0);
    assert_eq!(a0nl_6.flat_damage, 15_000.0);
    assert_eq!(a0nl_6.damage_taken, 0.0);

    let (a0o6, _) = map.aura_ext_rows.get("A0O6").copied().expect("A0O6");
    assert_eq!(a0o6.flat_damage, 5_000.0);
    assert_eq!(a0o6.damage_taken, 0.0);

    let (a0q1_1, _) = map.aura_ext_at("A0Q1", 1).expect("A0Q1 lv1");
    let (a0q1_2, _) = map.aura_ext_at("A0Q1", 2).expect("A0Q1 lv2");
    assert!((a0q1_1.damage_taken + 0.30).abs() < 1e-6);
    assert!((a0q1_2.damage_taken + 0.60).abs() < 1e-6);
    assert!(!a0q1_1.targets_enemies);

    let (a1cu, _) = map.aura_ext_rows.get("A1CU").copied().expect("A1CU");
    assert!(a1cu.self_only, "A1CU atar is self-only");
    let (a0ks, _) = map.aura_ext_rows.get("A0KS").copied().expect("A0KS");
    assert!(a0ks.targets_enemies, "A0KS atar targets enemies");

    // Live combat check: `h003` beside `H098` (A0AY +20,000 flat) gains ~20k flat, NOT 20,001x!
    let measure = |carrier: Option<(&str, (f64, f64), Option<(&str, u32)>)>| -> f64 {
        let mut state = autonomous_state(Difficulty::Easy, 701);
        state.army.units.clear();
        let mut attacker = state.make_unit("h003");
        attacker.ready = 0.0;
        state.army.add(attacker).unwrap();
        if let Some((raw, pos, ab_lv)) = carrier {
            let mut c = state.make_unit(raw);
            c.ready = 999.0; // carrier does not swing; only projects aura
            c.position = pos;
            if let Some((ab, lv)) = ab_lv {
                c.ability_levels.insert(ab.to_owned(), lv);
            }
            state.army.add(c).unwrap();
        }
        seed_dummy_lane(&mut state, 2176.0, 0.0, 0);
        let before = state.line[0].hp;
        let mut combat = RoundCombat::new(&mut state);
        if state.army.units.len() > 1 {
            // Suppress the carrier's own swing AFTER RoundCombat::new (which zeroes `ready`).
            state.army.units[1].ready = 999.0;
        }
        step_one_tick(&mut combat, &mut state);
        before - state.line[0].hp
    };

    let bare = measure(None);
    let with_a0ay = measure(Some(("H098", LC, None)));
    let delta = with_a0ay - bare;
    // H098 brings A0AY (+20,000 flat) + A0B0 (-45 armor => ~1.60x armor factor), so h003's swing
    // jumps from ~31 to ~32,000 (NOT ~620,000+ from the old 20,001x bug!).
    assert!(
        (15_000.0..=50_000.0).contains(&delta),
        "H098 A0AY must add ~20k flat damage (typed), NOT 20,001x: bare={bare}, with={with_a0ay}, delta={delta}"
    );

    // Carrier outside 850 radius from attacker adds 0.
    let far_a0ay = measure(Some(("H098", (LC.0 + 1000.0, LC.1), None)));
    assert!(
        (far_a0ay - bare).abs() < 1e-6,
        "A0AY carrier 1000 away (>850) must not buff attacker: {far_a0ay} vs {bare}"
    );

    // Self-only aura carrier (`h0CP` with `A1CU`) must NOT buff `h003`'s attack speed.
    let mut s_plain = autonomous_state(Difficulty::Easy, 702);
    s_plain.army.units.clear();
    let mut a1 = s_plain.make_unit("h003");
    a1.ready = 0.0;
    s_plain.army.add(a1).unwrap();
    seed_dummy_lane(&mut s_plain, 2176.0, 0.0, 0);
    let mut c_plain = RoundCombat::new(&mut s_plain);
    step_one_tick(&mut c_plain, &mut s_plain);
    let ready_plain = s_plain.army.units[0].ready;

    let mut s_self = autonomous_state(Difficulty::Easy, 702);
    s_self.army.units.clear();
    let mut a2 = s_self.make_unit("h003");
    a2.ready = 0.0;
    s_self.army.add(a2).unwrap();
    let mut carrier = s_self.make_unit("h0CP");
    carrier.ready = 999.0;
    s_self.army.add(carrier).unwrap();
    seed_dummy_lane(&mut s_self, 2176.0, 0.0, 0);
    let mut c_self = RoundCombat::new(&mut s_self);
    step_one_tick(&mut c_self, &mut s_self);
    assert!(
        (s_self.army.units[0].ready - ready_plain).abs() < 1e-9,
        "self-only A1CU on h0CP must not buff h003 attack speed"
    );

    // Multi-level A0NL on h05A: lv6 (+15,000) > lv1 (+10,000).
    let with_a0nl_lv1 = measure(Some(("h05A", LC, Some(("A0NL", 1)))));
    let with_a0nl_lv6 = measure(Some(("h05A", LC, Some(("A0NL", 6)))));
    assert!(
        with_a0nl_lv6 > with_a0nl_lv1 + 2_000.0,
        "A0NL lv6 (+15k) must deal strictly more flat damage than lv1 (+10k): {with_a0nl_lv6} vs {with_a0nl_lv1}"
    );
}

/// Finding #2: Story Stage HP scales on Hard/Hell/God/Nightmare; R50 `M0o` retires `H0AO..H0AU`,
/// grants `Gp` `e015` wisps (`2/2/1/0`); God/Nightmare R51+ Gorosei `Fft` applies `uQ=1..3`
/// modifiers until Nika `ET02` (`nv == 2`).
#[test]
fn finding_2_story_hp_r50_m0o_and_gorosei_modifiers() {
    // Wano `n00B` (uhpm=190M, udef=275, udup=-28) & Egghead `n009` (uhpm=288.8M, udef=300, udup=-32)
    // carry `R02I` (-0.25) and `R02Y` (`udup`), plus `b9o` `R01H/R01I/R01F/R02N`.
    let expected_mult = [
        (Difficulty::Easy, 0.20),
        (Difficulty::Normal, 0.30),
        (Difficulty::Hard, 0.53),
        (Difficulty::Hell, 0.91),
        (Difficulty::God, 1.07),
        (Difficulty::Nightmare, 1.08),
    ];
    for (diff, mult) in expected_mult {
        let state = autonomous_state(diff, 710);
        let (wano_hp, wano_armor) = state.story_stats(12);
        let (egg_hp, egg_armor) = state.story_stats(13);
        assert!(
            (wano_hp - 190_000_000.0 * mult).abs() < 1.0,
            "{diff:?} Wano HP expected {}, got {wano_hp}",
            190_000_000.0 * mult
        );
        assert!(
            (egg_hp - 288_800_000.0 * mult).abs() < 1.0,
            "{diff:?} Egghead HP expected {}, got {egg_hp}",
            288_800_000.0 * mult
        );
        assert_eq!(wano_armor, 247.0, "{diff:?} Wano armor = 275 - 28");
        assert_eq!(egg_armor, 268.0, "{diff:?} Egghead armor = 300 - 32");
    }

    // R50 M0o: retires H0AO..H0AU and grants held_e015 += 2/2/1/0 on Hard/Hell/God/Nightmare.
    for (diff, gp) in [
        (Difficulty::Hard, 2),
        (Difficulty::Hell, 2),
        (Difficulty::God, 1),
        (Difficulty::Nightmare, 0),
    ] {
        let mut state = autonomous_state(diff, 711);
        state.round = 50;
        state.gorosei_drawn = 1;
        let e015_before = state.held_e015;
        advance_end(&mut state);
        assert_eq!(state.round, 51);
        assert_eq!(state.deaths, 0);
        assert_eq!(state.held_e015 - e015_before, gp, "{diff:?} R50 Gp e015 grant");
        for ticket in ["H0AO", "H0AP", "H0AQ", "H0AR", "H0AS", "H0AT", "H0AU"] {
            assert!(
                state.mission_retired.contains(ticket),
                "{diff:?} R50 must retire {ticket}"
            );
        }
    }

    // Gorosei uQ=1 (Warcury), uQ=2 (Saturn), uQ=3 (Nusjuro) on God & Nightmare + ET02 clear.
    for (diff, warcury_iv, warcury_armor, saturn_lp, saturn_dmg, nusjuro_as, nusjuro_ms) in [
        (Difficulty::God, 10, 10.0, 7, -0.20, -0.10, 0.10),
        (Difficulty::Nightmare, 15, 15.0, 10, -0.30, -0.15, 0.15),
    ] {
        // Warcury (uQ=1)
        let mut w = autonomous_state(diff, 712);
        let iv0 = w.iv[0];
        let rv0 = w.effective_rv();
        w.gorosei_drawn = 1;
        w.activate_gorosei();
        assert_eq!(w.gorosei_active, 1);
        assert_eq!(w.iv[0], iv0 - warcury_iv);
        assert_eq!(w.effective_rv(), (rv0 as i32 - warcury_iv as i32).max(1) as u32);
        assert_eq!(w.gorosei_enemy_armor(), warcury_armor);
        assert!(w.gorosei_flat_hp("o024") >= 5_000_000.0);
        assert!(w.gorosei_flat_hp("o001") >= 15_000_000.0);
        w.clear_gorosei();
        assert_eq!(w.gorosei_active, 0);
        assert_eq!(w.iv[0], iv0);
        assert_eq!(w.effective_rv(), rv0);
        assert_eq!(w.gorosei_enemy_armor(), 0.0);

        // Saturn (uQ=2)
        let mut s = autonomous_state(diff, 713);
        let lp0 = s.a11s_level;
        s.gorosei_drawn = 2;
        s.activate_gorosei();
        assert_eq!(s.a11s_level, lp0 - saturn_lp);
        assert!((s.gorosei_player_damage() - saturn_dmg).abs() < 1e-9);
        assert!(s.gorosei_enemy_regen() >= 500_000.0);
        s.clear_gorosei();
        assert_eq!(s.a11s_level, lp0);
        assert_eq!(s.gorosei_player_damage(), 0.0);

        // Nusjuro (uQ=3)
        let mut n = autonomous_state(diff, 714);
        let base_gf = n.gf_enemy_speed();
        n.gorosei_drawn = 3;
        n.activate_gorosei();
        assert!((n.gorosei_player_as() - nusjuro_as).abs() < 1e-9);
        assert!((n.gf_enemy_speed() - (base_gf + nusjuro_ms)).abs() < 1e-9);
        n.clear_gorosei();
        assert_eq!(n.gorosei_player_as(), 0.0);

        // Nika already fused before R50 (nv == 2): Emet banishes Gorosei.
        let mut nika = autonomous_state(diff, 715);
        nika.nv = 2;
        nika.gorosei_drawn = 1;
        nika.activate_gorosei();
        assert_eq!(nika.gorosei_active, 0, "nv==2 must prevent Gorosei activation");
    }
}

/// Finding #3: `buy_mission` spawns mission bosses (`o00J` Burgess etc.) with `boss_raw`,
/// `is_mission = true`, `a11s = 1`, `A911` in `spell_world`, and triggers Sabo's 5M anti-Burgess hit.
#[test]
fn finding_3_mission_boss_burgess_carries_a911_and_triggers_sabo_5m() {
    let mut state = autonomous_state(Difficulty::Easy, 720);
    state.a11s_level = 35;
    state.mission_techs.insert("R00I".to_owned());
    assert!(state.buy_mission("H0AO"), "buy Burgess ticket");
    let row = state.line.last().expect("Burgess row");
    assert_eq!(row.boss_raw.as_deref(), Some("o00J"));
    assert!(row.is_mission);
    assert_eq!(row.a11s, 1, "YZo does not set A11S to lp");
    assert_eq!(row.a04q, state.iv[0]);

    // Sabo Hidden (`h03M` `J4o` `:16656-16662`) attacking Burgess (`o00J`) must trigger the
    // 5,000,000 CHAOS/UNIVERSAL anti-Burgess hit (requires both `A911` and `type_id == o00J`!).
    state.army.units.clear();
    let mut sabo = state.make_unit("h03M");
    sabo.ready = 0.0;
    state.army.add(sabo).unwrap();
    state.line[0].position = 2176.0;
    state.line[0].hp = 50_000_000.0;
    state.line[0].max_hp = 50_000_000.0;
    state.line[0].regen = 0.0;
    state.line[0].speed = 0;

    let mut combat = RoundCombat::new(&mut state);
    let mut max_hit = 0.0f64;
    for _ in 0..80 {
        state.line[0].hp = 50_000_000.0;
        state.army.units[0].ready = 0.0;
        let before = state.line[0].hp;
        step_one_tick(&mut combat, &mut state);
        let dealt = before - state.line[0].hp;
        if dealt > max_hit {
            max_hit = dealt;
        }
        if max_hit >= 5_000_000.0 {
            break;
        }
    }
    assert!(
        max_hit >= 5_000_000.0,
        "Sabo Hidden (h03M) must trigger its 5,000,000 anti-Burgess (o00J) hit, got max_hit={max_hit}"
    );
}

/// Finding #4: `Iv` (`A04Q`) initializes by difficulty (26/21/16), scales lane magic hits, and
/// `A04R` (`AIsr`) amplifies magic damage (`1.0 - isr2`, lv26 => `1.25x`) on lane & Story Stage.
#[test]
fn finding_4_a04r_amplifies_magic_and_iv_scales_lane_magic() {
    let easy = autonomous_state(Difficulty::Easy, 732);
    let hell = autonomous_state(Difficulty::Hell, 732);
    let mut nm = autonomous_state(Difficulty::Nightmare, 732);
    assert_eq!(easy.iv[0], 26);
    assert_eq!(hell.iv[0], 21);
    assert_eq!(nm.iv[0], 16);

    seed_dummy_lane(&mut nm, 2176.0, 0.0, 0);
    nm.line[0].a04q = nm.iv[0];
    let nm_scale = nm.lane_taken_scale(nm.map, 0, IncomingAttack::Magic);
    assert!(
        (nm_scale - 0.90).abs() < 1e-6,
        "Nightmare Iv=16 must give 0.90x magic taken on lane, got {nm_scale}"
    );

    // Stamp A04R lv26 on lane row -> 0.90 * (1.0 - (-0.25)) = 0.90 * 1.25 = 1.125!
    let key = or_ordr_core::spell::lane_key(0, nm.line[0].sid);
    nm.spell_ability_levels
        .entry(key)
        .or_default()
        .insert(or_ordr_core::spell::A04R, 26);
    let amp_scale = nm.lane_taken_scale(nm.map, 0, IncomingAttack::Magic);
    assert!(
        (amp_scale - 0.90 * 1.25).abs() < 1e-6,
        "A04R lv26 must amplify magic by 1.25x (not 0.75x): expected 1.125, got {amp_scale}"
    );

    // Stamp A04R lv26 on Story Stage -> stage_a04r_scale == 1.25!
    let stage_key = or_ordr_core::spell::stage_body_key(0);
    nm.spell_ability_levels
        .entry(stage_key)
        .or_default()
        .insert(or_ordr_core::spell::A04R, 26);
    let stage_amp = nm.stage_a04r_scale(nm.map, IncomingAttack::Magic);
    assert!(
        (stage_amp - 1.25).abs() < 1e-6,
        "A04R lv26 must amplify Story Stage magic by 1.25x, got {stage_amp}"
    );
}

/// Finding #5: R55/60/65 bosses carry `A0RR` (+10 armor) & `A12E` (+500k HP/s regen);
/// R51+ God/Nightmare spawns `Xk==15` enraged creep (`A08S`/`A08T`/`A128`/`A0RT`);
/// `GF` applies `+12%` (Hell) / `+25%` (God/Nightmare) enemy move speed.
#[test]
fn finding_5_new_world_boss_auras_enraged_creeps_and_gf_speed() {
    // R55 boss (`o001`): +10 armor aura (`A0RR`) and +500,000/s regen (`A12E`, 550,000/s total).
    let mut s55 = autonomous_state(Difficulty::God, 740);
    s55.round = 55;
    s55.army.units.clear();
    let mut c55 = RoundCombat::new(&mut s55);
    c55.advance_to(&mut s55, 1.2);
    assert!(s55.line.len() >= 2, "R55 boss + wave creep spawned");
    assert!(s55.line[0].has_boss_auras, "R55 boss carries A0RR + A12E");
    let boss_base_armor = s55.line[0].armor;
    assert!(
        (s55.lane_armor(s55.map, 0, c55.t) - (boss_base_armor + 10.0)).abs() < 1e-6,
        "R55 boss lane_armor must include +10 from A0RR"
    );
    let creep_base_armor = s55.line[1].armor;
    assert!(
        (s55.lane_armor(s55.map, 1, c55.t) - (creep_base_armor + 10.0)).abs() < 1e-6,
        "wave creep within 900 of R55 boss must receive +10 armor from A0RR"
    );

    // R51 God & Nightmare: enraged creep at Xk==15 (t=7.5s) carries A08T/A08S or A0RT/A128.
    for (diff, expected_armor_bonus, expected_regen) in [
        (Difficulty::God, 5.0, 1_000_000.0),
        (Difficulty::Nightmare, 10.0, 1_200_000.0),
    ] {
        let mut s51 = autonomous_state(diff, 741);
        s51.round = 51;
        s51.army.units.clear();
        let mut c51 = RoundCombat::new(&mut s51);
        c51.advance_to(&mut s51, 7.6);
        let enraged_idx = s51
            .line
            .iter()
            .position(|row| row.is_enraged)
            .expect("enraged creep must spawn at Xk==15 on R51");
        assert_eq!(s51.line[enraged_idx].a11s, 1);
        let base_armor = s51.line[enraged_idx].armor;
        assert!(
            (s51.lane_armor(s51.map, enraged_idx, c51.t) - (base_armor + expected_armor_bonus))
                .abs()
                < 1e-6,
            "{diff:?} enraged creep must add +{expected_armor_bonus} armor aura"
        );
        let pool = s51.line[enraged_idx].max_hp;
        s51.line[enraged_idx].hp = pool - 2_000_000.0;
        let before = s51.line[enraged_idx].hp;
        let dt = s51.config.dt;
        step_one_tick(&mut c51, &mut s51);
        let healed = s51.line[enraged_idx].hp - before;
        assert!(
            (healed - expected_regen * dt).abs() < 1.0,
            "{diff:?} enraged creep regen expected {}, got {healed}",
            expected_regen * dt
        );
    }

    // GF move speed aura: +12% Hell, +25% God/Nightmare.
    for (diff, mult) in [
        (Difficulty::Easy, 1.0),
        (Difficulty::Hell, 1.12),
        (Difficulty::God, 1.25),
        (Difficulty::Nightmare, 1.25),
    ] {
        let mut s = autonomous_state(diff, 742);
        s.army.units.clear();
        seed_dummy_lane(&mut s, 0.0, 0.0, 200);
        let dt = s.config.dt;
        let mut c = RoundCombat::new(&mut s);
        step_one_tick(&mut c, &mut s);
        let moved = s.line[0].position;
        assert!(
            (moved - 200.0 * mult * dt).abs() < 1e-6,
            "{diff:?} GF speed expected {}, got {moved}",
            200.0 * mult * dt
        );
    }
}

/// Finding #6: `h0C8` `A0II` rider uses `AttackKind::Chaos` (1.0x vs boss/hero armor), Lv2 4th-hit
/// applies `1.6s` AoE stun (`A0Q6`), Story Stage takes `0.33x` rider damage, and `spell_user_data`
/// stays synced with `a0ii_hits`.
#[test]
fn finding_6_h0c8_a0ii_chaos_lv2_stun_story_hit_and_userdata_sync() {
    // 1. Lv2 4th hit stuns enemies in 650 radius for 1.6s and syncs `spell_user_data`.
    let mut state = autonomous_state(Difficulty::Easy, 750);
    state.army.units.clear();
    let mut leo = state.make_unit("h0C8");
    leo.static_abilities.retain(|ab| ab != "A0QF" && ab != "A0VI");
    leo.ability_levels.insert("A0II".to_owned(), 2);
    leo.a0ii_hits = 3; // next hit is the 4th-hit finisher!
    leo.ready = 0.0;
    let uid = state.army.add(leo).unwrap();
    seed_dummy_lane(&mut state, 2176.0, 0.0, 200);
    state.line[0].boss_raw = Some("o01V".to_owned()); // boss armor type

    let before_hp = state.line[0].hp;
    let mut combat = RoundCombat::new(&mut state);
    step_one_tick(&mut combat, &mut state);
    let dealt = before_hp - state.line[0].hp;
    // Chaos 1.0x on 1,200,000 finisher (vs Spells 0.70x = 840,000).
    assert!(
        dealt >= 1_200_000.0,
        "Lv2 4th-hit A0II rider must use AttackKind::Chaos (1.0x => >=1.2M), got {dealt}"
    );
    assert!(
        state.line[0].a11y.stunned_until >= 1.6 - 1e-6,
        "Lv2 4th-hit A0II must apply 1.6s AoE stun, got {}",
        state.line[0].a11y.stunned_until
    );
    assert_eq!(state.army.units[0].a0ii_hits, 0);
    assert_eq!(
        state.spell_user_data.get(&body_key(Body::Army(uid))).copied(),
        Some(0),
        "a0ii_hits must sync with spell_user_data"
    );

    // 2. Story Stage hit: Lv1 `h0C8` deals `300,000 * 0.33 = 99,000` rider damage on Story Stage.
    let mut story_s = autonomous_state(Difficulty::Easy, 751);
    story_s.army.units.clear();
    let mut leo_s = story_s.make_unit("h0C8");
    leo_s.static_abilities.retain(|ab| ab != "A0QF" && ab != "A0VI");
    leo_s.ability_levels.insert("A0II".to_owned(), 1);
    leo_s.ready = 0.0;
    story_s.army.add(leo_s).unwrap();
    story_s.story_travel = 999.0; // already arrived at Story Stage
    story_s.story_hp = 10_000_000.0;
    let hp_before = story_s.story_hp;
    let mut story_c = RoundCombat::new(&mut story_s);
    // At t = 0.0 (before SPAWN_TICK = 0.5), lane is empty so Leo hits Story Stage.
    step_one_tick(&mut story_c, &mut story_s);
    let story_dealt = hp_before - story_s.story_hp;
    assert!(
        story_dealt >= 99_000.0,
        "h0C8 A0II Lv1 must deal 0.33x (99,000) Chaos/Universal rider on Story Stage, got {story_dealt}"
    );
}

/// Finding #7: `AUau` adds flat HP/s (`regen + aura_life`), army/item `AHab` & `AUau` auras
/// (respecting `notself` on `A0E3`) feed `spell_aura_mana_regen` / `spell_aura_life_regen`, and
/// `AI15`/`AI18` grant `h08A` passive mana regen.
#[test]
fn finding_7_auau_flat_regen_army_item_auras_notself_and_ai15_ai18() {
    let mut state = autonomous_state(Difficulty::Easy, 760);
    state.army.units.clear();
    // `h08M` carries `A10K` (`AUau` +2.0/s flat HP regen) and has `uhpr == 0.0`.
    let h08m = state.make_unit("h08M");
    state.army.add(h08m).unwrap();
    // `H0BV` carries `A0E3` (`AHab` +5.0/s mana regen, `atar` = `notself`).
    let h0bv = state.make_unit("H0BV");
    state.army.add(h0bv).unwrap();
    // `H0AY` carries `A0P5` (`AHab` +3.0/s mana regen, `atar` = `self,friend`).
    let h0ay = state.make_unit("H0AY");
    state.army.add(h0ay).unwrap();
    state.army.assign_ids().unwrap();
    let uid_m = state.army.units[0].uid;
    let uid_bv = state.army.units[1].uid;
    let uid_ay = state.army.units[2].uid;

    // `spell_life_now` on `h08M` (uhpr = 0): flat +2.0/s from A10K yields +20 HP over 10s!
    state.spell_life.insert(uid_m, (1.0, 0.0));
    let (life_after, _) = state
        .spell_life_now(state.map, uid_m, "h08M", LC.0, LC.1, 10.0, None)
        .expect("h08M life");
    assert!(
        (f64::from(life_after) - 21.0).abs() < 1e-4,
        "AUau A10K must add +2.0/s flat HP regen even when uhpr==0: expected 21.0, got {life_after}"
    );

    // `A0E3` (`notself`, +5.0/s) must buff `H0AY`, NOT its own carrier `H0BV`!
    // (Note: `h08M` also carries `A10M` +1.75/s mana regen, so baseline is 3.0 + 1.75 = 4.75.)
    let mana_for_bv = state.spell_aura_mana_regen_for(LC.0, LC.1, 0.0, Some(uid_bv));
    let mana_for_ay = state.spell_aura_mana_regen_for(LC.0, LC.1, 0.0, Some(uid_ay));
    assert!(
        (mana_for_bv - 4.75).abs() < 1e-6,
        "H0BV gets only A0P5 (+3.0) + A10M (+1.75), NOT its own notself A0E3: got {mana_for_bv}"
    );
    assert!(
        (mana_for_ay - 9.75).abs() < 1e-6,
        "H0AY gets A0P5 (+3.0) + A10M (+1.75) + H0BV's A0E3 (+5.0) = 9.75: got {mana_for_ay}"
    );

    // Item `AI15` (+0.2/s `R035`) and `AI18` (+0.5/s `R03A`) credit `h08A` mana at round end.
    let mut env_plain = EpisodeEnv::new(EpisodeConfig {
        profile: "autonomous".to_owned(),
        ..EpisodeConfig::default()
    });
    env_plain.reset(761, Difficulty::Easy);
    env_plain.state.kc.mana = 0.0;
    advance_end(&mut env_plain.state);
    let plain_kc = env_plain.state.kc.mana;

    let mut env_items = EpisodeEnv::new(EpisodeConfig {
        profile: "autonomous".to_owned(),
        ..EpisodeConfig::default()
    });
    env_items.reset(761, Difficulty::Easy);
    env_items.state.kc.mana = 0.0;
    env_items.state.techs.insert("R035".to_owned());
    env_items.state.techs.insert("R03A".to_owned());
    advance_end(&mut env_items.state);
    let expected_extra = 0.7 * f64::from(env_items.state.config.round_seconds(1));
    assert!(
        ((env_items.state.kc.mana - plain_kc) - expected_extra).abs() < 1e-6,
        "AI15+AI18 must add +0.7/s * round_seconds to h08A mana: {} vs {}",
        env_items.state.kc.mana - plain_kc,
        expected_extra
    );
}

/// Finding #8: `AHad` reads carrier's own ability level (`A0QJ` lv11 = -50) and live position,
/// and is folded into `EpisodeState::lane_armor`.
#[test]
fn finding_8_ahad_carrier_level_pos_and_lane_armor() {
    let mut state = autonomous_state(Difficulty::Easy, 770);
    state.army.units.clear();
    let mut carrier = state.make_unit("h0C2"); // carries A0QJ (lv1=0 .. lv11=-50)
    carrier.ability_levels.insert("A0QJ".to_owned(), 11);
    state.army.add(carrier).unwrap();
    let attacker = state.make_unit("h003"); // has NO A0QJ
    state.army.add(attacker).unwrap();
    seed_dummy_lane(&mut state, 2176.0, 100.0, 0);

    let armor_in = state.lane_armor(state.map, 0, 0.0);
    assert!(
        (armor_in - 50.0).abs() < 1e-6,
        "A0QJ lv11 carrier at LC must reduce lane_armor by -50 (100 -> 50), got {armor_in}"
    );

    // Move carrier far away -> shred disappears.
    state.army.units[0].position = (LC.0 + 3000.0, LC.1);
    let armor_out = state.lane_armor(state.map, 0, 0.0);
    assert!(
        (armor_out - 100.0).abs() < 1e-6,
        "A0QJ carrier outside radius must not shred lane_armor, got {armor_out}"
    );
}

/// Finding #9: `A11S` (`lp`) does NOT multiply basic auto-attacks under `autonomous` (only under
/// `compat`), and `h041`/`h048` grant `a11s_level += 10` on any army entry under `autonomous`.
#[test]
fn finding_9_a11s_compat_only_and_h041_entry_grants_lp() {
    let swing_damage = |profile: &str, a11s: i64| -> f64 {
        let mut state = EpisodeState::new(EpisodeConfig {
            profile: profile.to_owned(),
            seed: 780,
            ..EpisodeConfig::default()
        });
        state.reset(780);
        state.army.units.clear();
        let mut u = state.make_unit("h003");
        u.ready = 0.0;
        state.army.add(u).unwrap();
        seed_dummy_lane(&mut state, 2176.0, 0.0, 0);
        state.line[0].hp = 1.0e6;
        state.line[0].max_hp = 1.0e6;
        state.line[0].a11s = a11s;
        let before = state.line[0].hp;
        let mut combat = RoundCombat::new(&mut state);
        step_one_tick(&mut combat, &mut state);
        before - state.line[0].hp
    };

    let auto_21 = swing_damage("autonomous", 21);
    let auto_41 = swing_damage("autonomous", 41);
    assert!(
        (auto_41 - auto_21).abs() < 1e-9,
        "autonomous basic auto-attacks must NOT scale with A11S: {auto_41} vs {auto_21}"
    );

    let compat_21 = swing_damage("compat", 21);
    let compat_41 = swing_damage("compat", 41);
    assert!(
        (compat_41 - compat_21 * 1.20).abs() < 1e-6,
        "compat basic auto-attacks must preserve 1.20x A11S scaling for golden parity: {compat_41} vs {}",
        compat_21 * 1.20
    );

    // Non-fusion entry of `h041` and `h048` grants `+10` to `a11s_level` under `autonomous`.
    let mut state = autonomous_state(Difficulty::Easy, 781);
    let lp0 = state.a11s_level;
    let u1 = state.make_unit("h041");
    state.grant_army_unit(u1).unwrap();
    assert_eq!(state.a11s_level, lp0 + 10);
    let u2 = state.make_unit("h048");
    state.grant_army_unit(u2).unwrap();
    assert_eq!(state.a11s_level, lp0 + 20);
}

/// Finding #10: `army_orb_splash` (`AIfb` Orb of Fire on `h02D` `A03T`) queries the attacker's
/// rawcode so splash damage actually fires on neighboring lane enemies.
#[test]
fn finding_10_h02d_orb_of_fire_splash_fires() {
    let mut state = autonomous_state(Difficulty::Easy, 790);
    state.army.units.clear();
    let mut h02d = state.make_unit("h02D");
    h02d.ready = 0.0;
    state.army.add(h02d).unwrap();
    // Two lane units within 225 radius (`A03T` aare = 225) near `LC`.
    seed_dummy_lane(&mut state, 2176.0, 0.0, 0);
    seed_dummy_lane(&mut state, 2100.0, 0.0, 0);
    let before_neighbor = state.line[1].hp;
    let mut combat = RoundCombat::new(&mut state);
    step_one_tick(&mut combat, &mut state);
    assert!(
        state.line[1].hp < before_neighbor,
        "h02D A03T Orb of Fire splash must damage neighboring lane enemy within 225: before={before_neighbor}, after={}",
        state.line[1].hp
    );
}

/// Finding #11: `parse.rs` `AEme` morph maps `normal = Emeu` and `alternate = Eme1`, and
/// `hidden_hp` scales by `Player(5)` difficulty techs under `autonomous`.
#[test]
fn finding_11_aeme_normal_alternate_and_hidden_hp_difficulty_scaling() {
    let map = MapData::global().expect("map");
    let a0on = map.morphs.get(&type_id("A0ON")).expect("A0ON morph");
    // In `war3map.w3a`, A0ON@1 has `Emeu = H0B6` (normal) and `Eme1 = H091` (alternate).
    assert_eq!(a0on.levels[0].normal, type_id("H0B6"), "normal must read Emeu");
    assert_eq!(
        a0on.levels[0].alternate,
        type_id("H091"),
        "alternate must read Eme1"
    );

    let easy = autonomous_state(Difficulty::Easy, 795);
    let god = autonomous_state(Difficulty::God, 795);
    let compat = EpisodeState::new(EpisodeConfig::golden(795));
    // Dressrosa (`n00C`, uhpm = 140,000,000): 0.45x on Easy (63M), 1.32x on God with R01F +0.14 (184.8M).
    assert!(
        (easy.hidden_hp["dressrosa"] - 140_000_000.0 * 0.45).abs() < 1.0,
        "Easy dressrosa hidden_hp expected 63M, got {}",
        easy.hidden_hp["dressrosa"]
    );
    assert!(
        (god.hidden_hp["dressrosa"] - 140_000_000.0 * 1.32).abs() < 1.0,
        "God dressrosa hidden_hp expected 184.8M, got {}",
        god.hidden_hp["dressrosa"]
    );
    assert_eq!(
        compat.hidden_hp["dressrosa"], 140_000_000.0,
        "compat hidden_hp must remain static for golden parity"
    );
}

/// Finding #12: WC3 `Avul` (Invulnerable) units cannot be damaged by `UnitDamagePoint` or
/// `UnitDamageTarget`. All 441 player army/hero towers carry `Avul` with `uhpm = 10`, so player
/// AoE spells (198 `UnitDamagePointLoc` call sites such as `h0A2` Ryogi / `h035` Shanks / `h03B`
/// Whitebeard) must damage nearby lane enemies without killing any `Avul` allied units.
#[test]
fn finding_12_avul_invulnerable_army_survives_unit_damage_point() {
    let mut state = autonomous_state(Difficulty::Hard, 2501);
    state.army.units.clear();
    for raw in ["h0A2", "h05Y", "h0C8", "h035"] {
        let u = state.make_unit(raw);
        state.grant_army_unit(u).expect("grant unit");
    }
    state.army.assign_ids().expect("ids");
    let before_count = state.army.units.len();
    assert_eq!(before_count, 4);

    // Place a vulnerable lane enemy right next to the army station (`LC`, track position 2176.0).
    seed_dummy_lane(&mut state, 2176.0, 0.0, 0);
    let hp_before = state.line[0].hp;

    let mut combat = RoundCombat::new(&mut state);
    // Run 6 seconds (120 ticks of 0.05s) so h0A2/h035 `UnitDamagePoint` timers fire repeatedly.
    for _ in 0..120 {
        step_one_tick(&mut combat, &mut state);
    }

    assert!(
        state.army_dead.is_empty(),
        "Avul player units must never be killed by UnitDamagePoint/UnitDamageTarget: dead={:?}",
        state.army_dead
    );
    assert_eq!(
        state.army.units.len(),
        before_count,
        "all 4 Avul player units (including h05Y ship, h0C8, h0A2, h035) must survive"
    );
    assert!(
        state.line[0].hp < hp_before,
        "vulnerable lane enemy must still take full damage from attacks and UnitDamagePoint"
    );
}

/// Finding #13: Story Stage (`Body::Stage`, `n000..n009` with `udef = 10..300` and `uabi`
/// `A04M..A04P`) must fold `AHad` devotion/shred auras and `A04M..A04P` ladders into
/// `stage_armor`, apply attacker-side friendly `ACac`/`AOae`/`item_dmg` buffs even when the lane
/// is empty, and exclude `h0BR` bundle boxes / `umvs <= 50` stand bodies from slowing
/// `story_walk_seconds` when mobile combatants exist.
#[test]
fn finding_13_story_stage_armor_shred_friendly_auras_and_walk_filter() {
    let map = MapData::global().expect("map");

    // 1) `stage_armor` applies `A04M` ladder and engaged `AHad` shred (`H091` `-50` armor).
    let mut state = autonomous_state(Difficulty::Hard, 2505);
    state.army.units.clear();
    let h091 = state.make_unit("H091");
    state.grant_army_unit(h091).expect("grant H091");
    state.army.assign_ids().expect("ids");
    state.story_hp = 1.0e12;
    let base_armor = state.story_armor;
    let need = state.story_walk_seconds().expect("walk need");
    state.story_travel = need;
    let stage_key = or_ordr_core::spell::stage_body_key(state.story_stage as usize);
    state
        .spell_ability_levels
        .entry(stage_key)
        .or_default()
        .insert(or_ordr_core::spell::A04M, 5);
    let eff_armor = state.stage_armor(map, 10.0);
    assert!(
        eff_armor <= base_armor - 50.0,
        "engaged H091 (-50 AHad) + A04M@5 must shred Story Stage armor: base={base_armor}, eff={eff_armor}"
    );

    // 2) `story_walk_seconds` ignores `h0BR` bundle box (`umvs=300`) and `h09S` stand (`umvs=1`)
    // when a `522`-speed combatant (`H091`) is in the army.
    let fast_walk = state.story_walk_seconds().expect("fast walk");
    let box_unit = state.make_unit("h0BR");
    let stand_unit = state.make_unit("h09S");
    state.army.add(box_unit).expect("add h0BR");
    state.army.add(stand_unit).expect("add h09S");
    let walk_with_box_and_stand = state.story_walk_seconds().expect("walk with box/stand");
    assert!(
        (walk_with_box_and_stand - fast_walk).abs() < 1e-6,
        "h0BR/h09S must not freeze story_walk_seconds: fast={fast_walk}, got={walk_with_box_and_stand}"
    );

    // 3) Empty-lane Story Stage swing applies `item_dmg`, `AHad` shred, and friendly `ACac` aura.
    let mut plain = autonomous_state(Difficulty::Hard, 2510);
    plain.army.units.clear();
    let mut attacker1 = plain.make_unit("h001");
    attacker1.dmg = 10_000;
    attacker1.dice = 0;
    attacker1.sides = 1;
    plain.grant_army_unit(attacker1).expect("attacker1");
    plain.army.assign_ids().expect("ids");
    plain.line.clear();
    plain.story_hp = 1.0e12;
    let need1 = plain.story_walk_seconds().expect("need1");
    plain.story_travel = need1;
    let mut c1 = RoundCombat::new(&mut plain);
    let hp_before_1 = plain.story_hp;
    step_one_tick(&mut c1, &mut plain);
    let dealt_plain = hp_before_1 - plain.story_hp;

    let mut buffed = autonomous_state(Difficulty::Hard, 2510);
    buffed.army.units.clear();
    let mut attacker2 = buffed.make_unit("h001");
    attacker2.dmg = 10_000;
    attacker2.dice = 0;
    attacker2.sides = 1;
    buffed.grant_army_unit(attacker2).expect("attacker2");
    let mut carrier = buffed.make_unit("H091"); // -50 AHad + friendly ACac/AOae aura!
    carrier.dmg = 0;
    carrier.dice = 0;
    carrier.sides = 1;
    carrier.ready = 1.0e9; // keep H091 from swinging so only attacker2 hits!
    buffed.grant_army_unit(carrier).expect("carrier");
    buffed.item_dmg = 0.50;
    buffed.army.assign_ids().expect("ids");
    buffed.line.clear();
    buffed.story_hp = 1.0e12;
    let need2 = buffed.story_walk_seconds().expect("need2");
    buffed.story_travel = need2;
    let mut c2 = RoundCombat::new(&mut buffed);
    let hp_before_2 = buffed.story_hp;
    step_one_tick(&mut c2, &mut buffed);
    let dealt_buffed = hp_before_2 - buffed.story_hp;

    assert!(
        dealt_buffed > dealt_plain * 2.5,
        "Story Stage swing with H091 shred/ACac + item_dmg must deal >2.5x plain swing: plain={dealt_plain}, buffed={dealt_buffed}"
    );
}

#[test]
fn wave2_ratt_gglb_rarm_and_wc3_stat_caps() {
    let map = MapData::global().expect("map");
    assert!((map.upgrades.ratt["R003"].base - 2.15).abs() < 1e-6);
    assert!((map.upgrades.ratt["R00E"].base - 0.25).abs() < 1e-6);
    assert!(!map.upgrades.ratt.contains_key("R00F"));

    assert_eq!(map.upgrades.next_cost_for("R002", 0, true).unwrap(), (100, 0));
    assert_eq!(map.upgrades.next_cost_for("R002", 0, false).unwrap(), (0, 0));
    assert_eq!(map.upgrades.next_cost_for("R003", 0, true).unwrap(), (100, 0));
    assert_eq!(map.upgrades.next_cost_for("R003", 0, false).unwrap(), (0, 0));

    let k = map.misc.defense_armor();
    assert!(
        (or_ordr_core::misc::armor_multiplier_with(-20.0, k)
            - or_ordr_core::misc::armor_multiplier_with(-50.0, k))
            .abs()
            < 1e-9,
        "negative armor must cap at -20.0"
    );

    // Attack speed cap [-80%, +400%] -> min rate 0.2x (5x cd), max rate 5.0x (0.2x cd).
    let mut fast = autonomous_state(Difficulty::Easy, 901);
    fast.army.units.clear();
    let mut u_fast = fast.make_unit("h05C"); // ua1c = 0.74
    u_fast.abilities.insert("A0VI".to_owned()); // +5.0 AS
    fast.item_as = 1.0;
    fast.army.add(u_fast).expect("fast unit");
    seed_dummy_lane(&mut fast, 2176.0, 0.0, 0);
    let mut cf = RoundCombat::new(&mut fast);
    step_one_tick(&mut cf, &mut fast);
    let ready_fast = fast.army.units[0].ready;
    assert!(
        (ready_fast - 0.74 / 5.0).abs() < 1e-5,
        "attack speed bonus must clamp at +400% (cd/5): {ready_fast}"
    );

    let mut slow = autonomous_state(Difficulty::Easy, 902);
    slow.army.units.clear();
    let u_slow = slow.make_unit("h05C");
    slow.item_as = -0.95;
    slow.army.add(u_slow).expect("slow unit");
    seed_dummy_lane(&mut slow, 2176.0, 0.0, 0);
    let mut cs = RoundCombat::new(&mut slow);
    step_one_tick(&mut cs, &mut slow);
    let ready_slow = slow.army.units[0].ready;
    assert!(
        (ready_slow - 0.74 / 0.2).abs() < 1e-5,
        "attack speed penalty must clamp at -80% (cd/0.2): {ready_slow}"
    );

    // Movement speed clamp [MinUnitSpeed=89, MaxUnitSpeed=490].
    let mut mv = autonomous_state(Difficulty::Easy, 903);
    mv.army.units.clear();
    seed_dummy_lane(&mut mv, 2176.0, 0.0, 600);
    let p0 = mv.line[0].position;
    let mut cmv = RoundCombat::new(&mut mv);
    let dt = mv.config.dt;
    step_one_tick(&mut cmv, &mut mv);
    let moved_max = mv.line[0].position - p0;
    assert!(
        (moved_max - 490.0 * dt).abs() < 1e-6,
        "movement speed must clamp at MaxUnitSpeed=490: {moved_max}"
    );
}

#[test]
fn wave2_aura_abuf_dedup_atar_filter_and_ahad_default_radius() {
    let map = MapData::global().expect("map");
    let default_900_count = map
        .auras
        .values()
        .flatten()
        .filter(|a| a.radius == 0.0)
        .count();
    assert!(
        default_900_count >= 12,
        "expected >= 12 AHad rows omitting aare (defaulting to 900.0 radius), got {default_900_count}"
    );
    // Verify a 0-aare `item_auras` entry uses 900.0 radius in `lane_armor` (applies at 850, not at 950).
    let mut rad_state = autonomous_state(Difficulty::Easy, 914);
    rad_state.army.units.clear();
    rad_state.item_auras.push(or_ordr_core::episode::DataAura {
        ability: "TSTD".to_owned(),
        armor: -6.0,
        radius: 0.0,
        armor_levels: Vec::new(),
        radius_levels: Vec::new(),
        buff: type_id("BHad"),
        effective_radius_levels: Vec::new(),
        requires_sapper: false,
        excludes_sapper: false,
        excludes_ancient: false,
    });
    seed_dummy_lane(&mut rad_state, 2176.0 - 850.0, 20.0, 0);
    seed_dummy_lane(&mut rad_state, 2176.0 - 950.0, 20.0, 0);
    assert!(
        (rad_state.lane_armor(map, 0, rad_state.game_time) - 14.0).abs() < 1e-6,
        "omitted aare AHad must apply at ~850 from LC (within 900.0 default)"
    );
    assert!(
        (rad_state.lane_armor(map, 1, rad_state.game_time) - 20.0).abs() < 1e-6,
        "omitted aare AHad must not apply past 900.0 default"
    );

    // Shared `abuf` (`BHad`) deduplication + `requires_sapper`.
    let mut state = autonomous_state(Difficulty::Easy, 904);
    state.army.units.clear();
    let bhad = type_id("BHad");
    state.item_auras.push(or_ordr_core::episode::DataAura {
        ability: "TST1".to_owned(),
        armor: -5.0,
        radius: 900.0,
        armor_levels: Vec::new(),
        radius_levels: Vec::new(),
        buff: bhad,
        effective_radius_levels: Vec::new(),
        requires_sapper: false,
        excludes_sapper: false,
        excludes_ancient: false,
    });
    state.item_auras.push(or_ordr_core::episode::DataAura {
        ability: "TST2".to_owned(),
        armor: -12.0,
        radius: 900.0,
        armor_levels: Vec::new(),
        radius_levels: Vec::new(),
        buff: bhad,
        effective_radius_levels: Vec::new(),
        requires_sapper: false,
        excludes_sapper: false,
        excludes_ancient: false,
    });
    // Also check sapper filtering: -7 armor only for sapper/enraged rows.
    state.item_auras.push(or_ordr_core::episode::DataAura {
        ability: "TSTS".to_owned(),
        armor: -7.0,
        radius: 900.0,
        armor_levels: Vec::new(),
        radius_levels: Vec::new(),
        buff: type_id("B099"),
        effective_radius_levels: Vec::new(),
        requires_sapper: true,
        excludes_sapper: false,
        excludes_ancient: false,
    });
    seed_dummy_lane(&mut state, 2176.0, 20.0, 0);
    seed_dummy_lane(&mut state, 2176.0, 20.0, 0);
    state.line[1].is_enraged = true;
    let normal_armor = state.lane_armor(map, 0, state.game_time);
    let enraged_armor = state.lane_armor(map, 1, state.game_time);
    assert!(
        (normal_armor - 8.0).abs() < 1e-6,
        "shared BHad dedup takes max shred (-12, not -17): {normal_armor}"
    );
    assert!(
        (enraged_armor - 1.0).abs() < 1e-6,
        "requires_sapper applies -7 only to enraged/sapper unit: {enraged_armor}"
    );
}

#[test]
fn wave2_additive_white_pct_vs_green_flat_a11p_a08r_and_apxf_single_target() {
    let map = MapData::global().expect("map");
    // 1) White % scales only white base (10k * 2 = 20k), green flat (+25k) stays unscaled -> 45k * tm.
    let mut state = autonomous_state(Difficulty::Easy, 905);
    state.army.units.clear();
    let mut u = state.make_unit("h001");
    u.dmg = 10_000;
    u.dice = 0;
    u.sides = 1;
    u.abilities.insert("A0VQ".to_owned()); // +25,000 green flat
    state.item_dmg = 1.0; // +100% white damage
    state.army.add(u).expect("add h001");
    seed_dummy_lane(&mut state, 2176.0, 0.0, 0);
    state.line[0].boss_raw = Some("o02D".to_owned());
    let hp_before = state.line[0].hp;
    let tm = map.type_multiplier("h001", "o02D");
    let mut combat = RoundCombat::new(&mut state);
    step_one_tick(&mut combat, &mut state);
    let dealt = hp_before - state.line[0].hp;
    let expected = 45_000.0 * tm;
    assert!(
        (dealt - expected).abs() < 1e-3,
        "additive white % + green flat must deal {expected}, got {dealt}"
    );

    // 2) A11P level 2 gives -25 armor.
    let key0 = or_ordr_core::spell::lane_key(0, state.line[0].sid);
    state
        .spell_ability_levels
        .entry(key0)
        .or_default()
        .insert(or_ordr_core::spell::A11P, 2);
    assert!((state.lane_armor(map, 0, state.game_time) + 25.0).abs() < 1e-6);

    // 3) Enraged creep on R51+ carries B013 (+50% damage taken).
    let mut r51 = autonomous_state(Difficulty::Hard, 906);
    r51.army.units.clear();
    r51.round = 51;
    let mut c51 = RoundCombat::new(&mut r51);
    while c51.t < 8.5 && !c51.loop_done {
        step_one_tick(&mut c51, &mut r51);
    }
    let (enr_idx, enr_row) = r51
        .line
        .iter()
        .enumerate()
        .find(|(_, row)| row.is_enraged)
        .expect("R51 must spawn enraged creep at spawn 15");
    let inc = r51.spell_damage_increase(
        or_ordr_core::spell::lane_key(enr_idx, enr_row.sid),
        c51.round_game_t0 + c51.t,
    );
    assert!(
        (inc - 0.5).abs() < 1e-6,
        "enraged creep must carry A08R/B013 +50% damage taken, got {inc}"
    );

    // 4) Apxf hits strictly 1 nearest valid target inside radius.
    let mut px = autonomous_state(Difficulty::Easy, 907);
    px.army.units.clear();
    seed_dummy_lane(&mut px, 100.0, 0.0, 0);
    seed_dummy_lane(&mut px, 150.0, 0.0, 0);
    let hp0 = px.line[0].hp;
    let hp1 = px.line[1].hp;
    let (x, y) = or_ordr_core::episode::pos_at(100.0);
    let t0 = px.game_time;
    px.spell_phoenix.push(or_ordr_core::episode::PhoenixFire {
        unit: 0,
        type_id: type_id("h0F5"),
        x,
        y,
        radius: 800.0,
        next: t0 + 0.2,
        until: t0 + 0.2,
        interval: 0.2,
        amount: 1_000.0,
    });
    let mut cpx = RoundCombat::new(&mut px);
    for _ in 0..6 {
        step_one_tick(&mut cpx, &mut px);
    }
    assert!(px.line[0].hp < hp0, "nearest target must take Apxf hit");
    assert_eq!(
        px.line[1].hp, hp1,
        "second target inside radius must not take single-target Apxf volley"
    );
}

#[test]
fn wave3_hidden_raids_blink_unarmed_story_triggers_seq_and_rewards() {
    use or_ordr_core::env::EpisodeEnv;
    use or_ordr_core::episode::{Difficulty, EpisodeConfig, MapData};

    let map = MapData::global().expect("map");
    assert!(
        map.blink_abilities.len() >= 20 && map.blink_abilities.contains("AEbl"),
        "MapData must parse AEbl + custom Blink abilities"
    );

    let make_hidden_env = |seed: u64| {
        EpisodeEnv::new(EpisodeConfig {
            difficulty: Difficulty::Easy,
            seed,
            profile: "autonomous".to_owned(),
            control_mode: "policy".to_owned(),
            hidden_track: "cited-air".to_owned(),
            story_track: "cited-route".to_owned(),
            wisp_track: "held".to_owned(),
            ..EpisodeConfig::default()
        })
    };

    // 1) Unarmed units (`h06G`, `h05P`, `h08A`) never qualify for hidden raids.
    let mut unarmed = make_hidden_env(3001);
    unarmed.state.army.units.clear();
    for raw in ["h06G", "h05P", "h08A"] {
        let u = unarmed.make_unit(raw);
        unarmed.state.army.add(u).expect("unarmed");
    }
    let m_unarmed = unarmed.mask();
    assert_ne!(m_unarmed.status("hidden:bell"), Some("allowed"));
    assert_ne!(m_unarmed.status("hidden:ghosts"), Some("allowed"));
    let hp_bell_before = unarmed.state.hidden_hp["bell"];
    assert!(!unarmed.step(&or_ordr_core::env::Action::from_token("hidden:bell").unwrap()).accepted);
    assert_eq!(unarmed.state.hidden_hp["bell"], hp_bell_before);

    // 2) Pure flyer without Blink cannot raid `ghosts`; Blink carrier unlocks `ghosts`.
    let pure_flyer = map
        .entries
        .iter()
        .map(|e| e.new_id.as_str())
        .find(|raw| {
            map.unit_is_armed(raw)
                && map.umvs_or(raw, 0.0) > 0.0
                && (map.text(raw, "umvt").trim() == "fly"
                    || map.unit_abilities(raw).iter().any(|a| a == "A1BE"))
                && !map
                    .unit_abilities(raw)
                    .iter()
                    .any(|a| map.blink_abilities.contains(a))
        })
        .expect("armed pure flyer without Blink");
    let blink_raider = map
        .entries
        .iter()
        .map(|e| e.new_id.as_str())
        .find(|raw| {
            map.unit_is_armed(raw)
                && map.umvs_or(raw, 0.0) > 0.0
                && map
                    .unit_abilities(raw)
                    .iter()
                    .any(|a| map.blink_abilities.contains(a))
        })
        .expect("armed Blink unit");

    let mut ghost_env = make_hidden_env(3002);
    ghost_env.state.army.units.clear();
    let f = ghost_env.make_unit(pure_flyer);
    ghost_env.state.army.add(f).expect("flyer");
    assert_ne!(ghost_env.mask().status("hidden:ghosts"), Some("allowed"));
    assert_eq!(ghost_env.mask().status("hidden:bell"), Some("allowed"));

    let b = ghost_env.make_unit(blink_raider);
    ghost_env.state.army.add(b).expect("blink");
    assert_eq!(ghost_env.mask().status("hidden:ghosts"), Some("allowed"));

    // 3) Sequential gates & forbidden standalone `alabasta`/`dressrosa`.
    let m = ghost_env.mask();
    assert_ne!(m.status("hidden:alabasta"), Some("allowed"));
    assert_ne!(m.status("hidden:dressrosa"), Some("allowed"));
    assert_eq!(m.status("hidden:creep1"), Some("allowed"));
    assert_ne!(m.status("hidden:creep2"), Some("allowed"));
    assert_ne!(m.status("hidden:creep3"), Some("allowed"));
    assert_eq!(m.status("hidden:door"), Some("allowed"));
    assert_ne!(m.status("hidden:admiral"), Some("allowed"));

    // 4) Alabasta (`n002`, R<9) and Dressrosa (`n00C`, R<30) auto-trigger on Story death.
    let mut story_trig = make_hidden_env(3003);
    story_trig.state.story_stage = 1;
    story_trig.state.story_hp = 1.0;
    story_trig.state.round = 5;
    let pw0 = story_trig.state.pending_wisps;
    let uo0 = story_trig.state.shared_missions;
    assert!(story_trig.state.damage_story_at(
        10_000.0,
        or_ordr_core::story::IncomingAttack::Other,
        0.0
    ));
    assert!(story_trig.state.hidden_done.contains("alabasta"));
    assert_eq!(
        story_trig.state.pending_wisps,
        pw0 + 2 + 1,
        "Stage 1 STORY_REWARDS[1] (y_et=2) + pqt Alabasta (+1)"
    );
    assert_eq!(story_trig.state.shared_missions, uo0 + 1);

    story_trig.state.story_stage = 10;
    story_trig.state.story_hp = 1.0;
    story_trig.state.round = 20;
    let lum0 = story_trig.state.lumber;
    let dig0 = story_trig.state.dig_stack;
    assert!(story_trig.state.damage_story_at(
        10_000.0,
        or_ordr_core::story::IncomingAttack::Other,
        1.0
    ));
    assert!(story_trig.state.hidden_done.contains("dressrosa"));
    assert_eq!(
        story_trig.state.lumber,
        lum0 + 4 + 2,
        "Stage 10 STORY_REWARDS[10] (wood=4) + ilt Dressrosa (+2)"
    );
    assert_eq!(story_trig.state.dig_stack, dig0 + 1);
    assert_eq!(story_trig.state.shared_missions, uo0 + 2);

    // 5) Travel cannot be banked across targets or non-raid rounds; partial creep2 regens `uhpr=25000`.
    let mut bank_env = make_hidden_env(3004);
    bank_env.state.army.units.clear();
    let mut fast_air = bank_env.make_unit(pure_flyer);
    fast_air.dmg = 1_000_000;
    fast_air.cd = 0.5;
    bank_env.state.army.add(fast_air).expect("fast_air");
    bank_env.step(&or_ordr_core::env::Action::from_token("hidden:bell").unwrap());
    let bell_rem = bank_env.state.hidden_travel.get("bell").copied();
    // Switching target clears prior `hidden_travel` for `bell`, and next non-raid `advance` clears active target.
    bank_env.step(&or_ordr_core::env::Action::from_token("hidden:seaking").unwrap());
    assert!(
        !bank_env.state.hidden_travel.contains_key("bell"),
        "switching targets must clear banked travel on prior target (had {bell_rem:?})"
    );
    bank_env.step(&or_ordr_core::env::Action::from_token("advance").unwrap());
    assert!(bank_env.state.hidden_travel.is_empty());

    // Partial creep2 damage regenerates on non-raid `advance` (`n00F` `uhpr = 25000/s`).
    bank_env.state.hidden_done.insert("creep1".to_owned());
    let max_c2 = bank_env.state.hidden_max_hp("creep2");
    bank_env.state.hidden_hp.insert("creep2".to_owned(), max_c2 - 500_000.0);
    bank_env.step(&or_ordr_core::env::Action::from_token("advance").unwrap());
    assert!(
        bank_env.state.hidden_hp["creep2"] > max_c2 - 500_000.0,
        "damaged living creep2 must regenerate during non-raid rounds"
    );

    // 6) Corrected rewards: `bell` (`pending_wisps`), `seaking` (`8000g` + `dig_stack`), `admiral` (`A0KX/KW/KY`).
    let mut rw = make_hidden_env(3005);
    let mut big_air = rw.make_unit(pure_flyer);
    big_air.dmg = 1_000_000_000;
    big_air.cd = 0.1;
    rw.state.army.units.clear();
    rw.state.army.add(big_air).expect("big_air");
    rw.state.hidden_travel.insert("seaking".to_owned(), 0.0);
    let g0 = rw.state.gold;
    let d0 = rw.state.dig_stack;
    rw.step(&or_ordr_core::env::Action::from_token("hidden:seaking").unwrap());
    assert!(rw.state.hidden_done.contains("seaking"));
    assert!(rw.state.gold >= g0 + 8000, "seaking must pay 3000 + 5000 ubba");
    assert_eq!(rw.state.dig_stack, d0 + 1, "seaking must pay +1 dig_stack");

    // Admiral permanently adds one of A0KX / A0KW / A0KY to item_aura_extents.
    rw.state.hidden_done.insert("door".to_owned());
    rw.state.hidden_travel.insert("admiral".to_owned(), 0.0);
    rw.step(&or_ordr_core::env::Action::from_token("hidden:admiral").unwrap());
    assert!(rw.state.hidden_done.contains("admiral"));
    assert!(
        rw.state
            .item_aura_extents
            .iter()
            .any(|(id, _, _)| matches!(id.as_str(), "A0KX" | "A0KW" | "A0KY")),
        "admiral must push permanent global A0KX/A0KW/A0KY onto item_aura_extents"
    );
}

#[test]
fn wave3_boss_blocks_story_dual_zone_isolation_regen_and_proc_typing() {
    let map = MapData::global().expect("map");

    // 1) Round boss (`boss_raw.is_some()`) blocks Story travel & recalls `Oc` units (`RiF :26940`).
    let mut boss_block = autonomous_state(Difficulty::Easy, 3101);
    boss_block.army.units.clear();
    let mut fighter = boss_block.make_unit("h05C");
    fighter.rng = 0.0; // idle wrt lane so only boss gate controls Story travel
    boss_block.army.add(fighter).expect("fighter");
    boss_block.army.assign_ids().expect("ids");
    let need = boss_block.story_walk_seconds().expect("need");
    boss_block.story_hp = 1.0e12;
    let hp_before = boss_block.story_hp;
    seed_dummy_lane(&mut boss_block, 100.0, 0.0, 0);
    boss_block.line[0].boss_raw = Some("o01V".to_owned());
    boss_block.story_travel = need; // was at Oc, must recall!
    let mut cb = RoundCombat::new(&mut boss_block);
    for _ in 0..5 {
        step_one_tick(&mut cb, &mut boss_block);
    }
    assert!(
        !boss_block.unit_at_oc(&boss_block.army.units[0]),
        "live boss must recall unit from Oc"
    );
    assert_eq!(
        boss_block.story_hp, hp_before,
        "boss must block Story Stage hits after recall"
    );

    // 2) Dual-zone isolation (8.1): unit at `LC` neither shreds `stage_armor` nor advances `story_travel`;
    // unit at `Oc` does NOT shred `lane_armor` or slow lane creeps!
    let mut iso = autonomous_state(Difficulty::Easy, 3102);
    iso.army.units.clear();
    let mut lc_unit = iso.make_unit("H091"); // -50 AHad + friendly aura + rng > 0
    lc_unit.cd = 10.0;
    let mut oc_unit = iso.make_unit("H091");
    oc_unit.rng = 0.0;
    oc_unit.dmg = 0;
    oc_unit.dice = 0;
    oc_unit.sides = 1;
    oc_unit.cd = 10.0;
    iso.army.add(lc_unit).expect("lc");
    iso.army.add(oc_unit).expect("oc");
    iso.army.assign_ids().expect("ids");
    let uid_lc = iso.army.units[0].uid;
    let uid_oc = iso.army.units[1].uid;
    let need_iso = iso.story_walk_seconds().expect("need");
    // Place `uid_oc` at Oc, keep `uid_lc` at LC.
    iso.unit_story_travel.insert(uid_oc, need_iso);
    iso.unit_story_travel.insert(uid_lc, 0.0);
    seed_dummy_lane(&mut iso, 2176.0, 20.0, 0);
    // `lc_unit` is at LC -> lane gets -50 shred (`20 - 50 = -30`, not double -50 because BHad deduplicates, and definitely not from `oc_unit` when `lc_unit` is absent).
    iso.army.units.remove(0); // keep ONLY oc_unit (at Oc)!
    assert!(iso.unit_at_oc(&iso.army.units[0]));
    let lane_a = iso.lane_armor(map, 0, iso.game_time);
    assert!(
        (lane_a - 20.0).abs() < 1e-6,
        "unit at Oc must NOT shred lane_armor at LC: {lane_a}"
    );
    let stage_a = iso.stage_armor(map, iso.game_time);
    assert!(
        stage_a < iso.story_armor,
        "unit at Oc MUST shred stage_armor at Oc: {stage_a} vs {}",
        iso.story_armor
    );

    // 3) Stage 9..=14 (`n00A` at index 8) regenerates `1000 HP/s`.
    let mut reg = autonomous_state(Difficulty::Easy, 3103);
    reg.army.units.clear();
    reg.story_stage = 8; // `n00A`
    let (max8, _) = reg.story_stats(8);
    reg.story_hp = max8 - 10_000.0;
    let hp_r0 = reg.story_hp;
    let mut cr = RoundCombat::new(&mut reg);
    step_one_tick(&mut cr, &mut reg);
    assert!(
        (reg.story_hp - (hp_r0 + 1_000.0 * reg.config.dt)).abs() < 1e-3,
        "Stage 9 (n00A) must regenerate 1000 HP/s: {} -> {}",
        hp_r0,
        reg.story_hp
    );

    // 4) Non-spell-layer Story proc uses `skill.attack` (`Chaos`/`Normal` -> `IncomingAttack::Other`,
    // NOT amplified by `A04R`, whereas `Spells`/`Magic` is).
    let chaos_unit_raw = map
        .skills
        .iter()
        .find(|(_, s)| s.attack.as_deref() == Some("ATTACK_TYPE_CHAOS") && s.chance > 0.0 && s.damage > 0.0)
        .map(|(k, _)| k.clone())
        .expect("a CHAOS proc unit in SKILL_ROWS");
    let mut st_proc = autonomous_state(Difficulty::Easy, 3104);
    st_proc.army.units.clear();
    let mut u = st_proc.make_unit(&chaos_unit_raw);
    u.dmg = 0;
    u.dice = 0;
    u.sides = 1;
    u.rng = 0.0;
    st_proc.army.add(u).expect("chaos proc unit");
    st_proc.army.assign_ids().expect("ids");
    st_proc.story_hp = 1.0e12;
    let stage0_key = or_ordr_core::spell::stage_body_key(0);
    st_proc
        .spell_ability_levels
        .entry(stage0_key)
        .or_default()
        .insert(or_ordr_core::spell::A04R, 26); // max A04R (-0.25 -> 1.25x Magic ONLY)
    let scale_other = st_proc.stage_a04r_scale(map, or_ordr_core::story::IncomingAttack::Other);
    let scale_magic = st_proc.stage_a04r_scale(map, or_ordr_core::story::IncomingAttack::Magic);
    assert!((scale_other - 1.0).abs() < 1e-9);
    assert!((scale_magic - 1.25).abs() < 1e-9);
}

#[test]
fn wave3_physical_move_stop_and_a0tj_warehouse_exclusion() {
    use or_ordr_core::env::{Action, EpisodeEnv};
    use or_ordr_core::episode::{Difficulty, EpisodeConfig, RoundCombat};

    // 1) `move:<uid>:oc` queues walked polyline instead of teleporting in 0.0s; `stop:<uid>` halts it.
    let mut env = EpisodeEnv::new(EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 3201,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        wisp_track: "held".to_owned(),
        ..EpisodeConfig::default()
    });
    env.state.army.units.clear();
    let walker = env.make_unit("h001"); // mobile (522 umvs)
    let immobile = env.make_unit("h08A"); // umvs == 0 (hbla parent)
    env.state.army.add(walker).expect("walker");
    env.state.army.add(immobile).expect("immobile");
    env.state.ensure_ids();
    let w_uid = env.state.army.units[0].uid;
    let i_uid = env.state.army.units[1].uid;

    // Immobile unit cannot receive `move:` order.
    let mask = env.mask();
    assert_ne!(mask.status(&format!("move:{i_uid}:oc")), Some("allowed"));
    assert_eq!(mask.status(&format!("move:{w_uid}:oc")), Some("allowed"));
    assert!(!env.step(&Action::from_token(&format!("move:{i_uid}:oc")).unwrap()).accepted);

    let start_pos = env.state.army.units[0].position;
    let oc_pt = or_ordr_core::env::ARMY_ORDER_POINTS[2];
    assert!(env.step(&Action::from_token(&format!("move:{w_uid}:oc")).unwrap()).accepted);
    assert_eq!(
        env.state.army.units[0].position, start_pos,
        "move:<uid>:<target> must NOT teleport instantaneously"
    );
    assert!(env.observe().units[0].order_move);

    // Advance one combat round partially or a few ticks -> moves gradually along path.
    let mut combat = RoundCombat::new(&mut env.state);
    combat.advance_to(&mut env.state, 0.5);
    let mid_pos = env.state.army.units[0].position;
    assert_ne!(mid_pos, start_pos, "unit must walk progressively during combat");
    assert_ne!(mid_pos, oc_pt, "unit must not finish full walk in 0.5s");
    // Drop round and stop unit: `stop:<uid>` must cancel the active walk without teleporting.
    assert!(env.step(&Action::from_token(&format!("stop:{w_uid}")).unwrap()).accepted);
    assert!(!env.observe().units[0].order_move);

    // 2) `A0TJ` warehoused common unit is excluded from `move:`, `cast:`, `lane_armor`, `stage_armor`, and `army_kit`.
    let mut wh = EpisodeEnv::new(EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 3202,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        wisp_track: "held".to_owned(),
        order_actions: true,
        ..EpisodeConfig::default()
    });
    wh.state.army.units.clear();
    let mut aura_common = wh.make_unit("H091"); // -50 AHad
    aura_common.abilities.insert("A07Y".to_owned());
    aura_common.abilities.insert("A0TJ".to_owned()); // simulate stored in warehouse
    wh.state.army.add(aura_common).expect("stored unit");
    wh.state.ensure_ids();
    let stored_uid = wh.state.army.units[0].uid;
    assert!(
        !wh.state.order_army_cast(stored_uid, None),
        "A0TJ unit must reject cast orders"
    );
    assert!(
        !wh.step(&Action::from_token(&format!("move:{stored_uid}:oc")).unwrap()).accepted,
        "A0TJ unit must reject move orders"
    );
    seed_dummy_lane(&mut wh.state, 2176.0, 20.0, 0);
    assert!(
        (wh.state.lane_armor(wh.state.map, 0, wh.state.game_time) - 20.0).abs() < 1e-6,
        "A0TJ unit must NOT emit lane_armor shred"
    );
}


