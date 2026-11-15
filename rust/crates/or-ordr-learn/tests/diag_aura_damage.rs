//! Round-50 damage delivered before and after the level-aware `AHad` aura path.
use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy};
use or_ordr_learn::sim::{Lcg, Sim};

fn config(seed: u64) -> EpisodeConfig {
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
fn diag_aura_damage() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");
    let mut total = 0.0f64;
    let mut boss_hits = 0usize;
    for seed in 600..604u64 {
        let mut rng = Lcg::new(99);
        let mut env = EpisodeEnv::new(config(seed));
        Sim::reset(&mut env, seed);
        let mut seen = 0usize;
        for _ in 0..12_000 {
            let legal: Vec<ActionId> = Sim::legal_actions(&mut env);
            if legal.is_empty() {
                break;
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
                break;
            }
            if env.state.round == 50 {
                seen += 1;
            }
        }
        if seen > 0 {
            boss_hits += 1;
        }
        total += env.state.combat_log.iter().map(|row| f64::from(row.damage)).sum::<f64>();
    }
    println!("total logged damage over 4 seeds: {total:.0}");
    println!("seeds that reached round 50: {boss_hits}/4");
}