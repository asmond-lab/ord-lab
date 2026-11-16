//! Total damage the round delivers to the boss row versus the boss bar, on argmax.
//!
//! Raising `R000` to level 21 (+152,250 attack over the run) moved neither wins nor the recorded
//! residue, which means either the damage never reaches the boss row or the residue field is not the
//! boss. Measuring the combat log against the bar decides between those two.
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
fn diag_boss_damage() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");

    for seed in [600u64, 601, 602] {
        let mut rng = Lcg::new(99);
        let mut env = EpisodeEnv::new(order_config(seed));
        Sim::reset(&mut env, seed);
        for _ in 0..12_000 {
            let legal: Vec<ActionId> = Sim::legal_actions(&mut env);
            if legal.is_empty() {
                break;
            }
            if env.state.round >= 49 {
                let boss_index = env
                    .state
                    .line
                    .iter()
                    .position(|row| row.boss_raw.is_some());
                let boss_hp = boss_index.map(|i| env.state.line[i].hp);
                let dealt: f32 = env
                    .state
                    .combat_log
                    .iter()
                    .filter(|hit| Some(hit.target as usize) == boss_index)
                    .map(|hit| hit.damage)
                    .sum();
                let total_dealt: f32 = env.state.combat_log.iter().map(|h| h.damage).sum();
                println!(
                    "seed {seed} round {}: boss={} hp={:.0} dealt={:.0} army={} total={:.0} line={}",
                    env.state.round,
                    boss_index.is_some(),
                    boss_hp.unwrap_or(0.0),
                    dealt,
                    env.state.army.units.len(),
                    total_dealt,
                    env.state.line.len()
                );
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
                println!("seed {seed}: done won={} gold={} army={}", step.info.won, env.state.gold, env.state.army.units.len());
                break;
            }
        }
    }
}
