//! What happens on round 50 specifically: the boss bar at the moment the round ends, on argmax.
//!
//! The earlier per-boss probe showed rounds 10/20/30/40 dying 10/10, so the wall is the round-50
//! boss alone. Its bar and the army that faces it decide whether the shortfall is damage or time,
//! and the two imply opposite fixes, so this prints both at the round boundary.
use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy};
use or_ordr_learn::sim::{Lcg, Sim};

fn order_config(seed: u64) -> EpisodeConfig {
    EpisodeConfig {
        difficulty: Difficulty::Normal,
        seed,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        ..EpisodeConfig::default()
    }
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_round50() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");

    for seed in [600u64, 601, 602, 603, 604] {
        let mut rng = Lcg::new(99);
        let mut env = EpisodeEnv::new(order_config(seed));
        Sim::reset(&mut env, seed);
        let mut entered_50 = false;
        let mut last_left: Option<f64> = None;
        let mut max_hp = 0.0f64;
        let mut army_at_50 = 0usize;
        let mut outcome = "unfinished";
        let mut logged_spawn = false;
        for _ in 0..12_000 {
            let legal: Vec<ActionId> = Sim::legal_actions(&mut env);
            if legal.is_empty() {
                break;
            }
            if !entered_50 && env.state.round >= 50 {
                entered_50 = true;
                army_at_50 = env.state.army.units.len();
            }
            if entered_50 && max_hp == 0.0 && env.state.boss_max_hp > 0.0 {
                max_hp = env.state.boss_max_hp;
            }
            if entered_50 && !logged_spawn {
                if let Some(row) = env.state.line.iter().find(|r| r.boss_raw.is_some()) {
                    println!("  [seed {seed} r{}] first sight of round-50 boss hp={:.0} max={:.0}", env.state.round, row.hp, env.state.boss_max_hp);
                    logged_spawn = true;
                }
            }
            if entered_50 {
                if let Some(v) = env.state.boss_hp_left {
                    last_left = Some(v);
                }
            }
            let observation = Sim::observe(&mut env);
            let phis: Vec<Vec<f64>> = legal
                .iter()
                .map(|a| or_ordr_learn::linear::feature_vector_str(&observation, a.as_str()).to_vec())
                .collect();
            let (_i, _, probs) = policy.sample(&phis, rng.next_f64()).expect("sample");
            let best = probs
                .iter()
                .enumerate()
                .fold((0usize, f64::NEG_INFINITY), |acc, (i, p)| {
                    if *p > acc.1 { (i, *p) } else { acc }
                })
                .0;
            let step = Sim::step(&mut env, legal[best].clone());
            if step.done {
                outcome = if step.info.won { "win" } else { "loss" };
                if env.state.boss_hp_left.is_some() {
                    last_left = env.state.boss_hp_left;
                }
                break;
            }
        }
        let left = last_left.or(env.state.boss_hp_left).unwrap_or(-1.0);
        let pct = if max_hp > 0.0 { 100.0 * left / max_hp } else { f64::NAN };
        println!(
            "seed {seed}: outcome={outcome:<9} round={:<2} boss {left:>10.0}/{max_hp:>10.0} ({pct:>5.1}% left) army={army_at_50} final_army={}",
            env.state.round,
            env.state.army.units.len()
        );
    }
}
