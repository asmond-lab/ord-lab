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
fn diag_a12c_reach() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");
    let mut ever_offered = false;
    let mut ever_cast = false;
    for seed in 600..603u64 {
        let mut rng = Lcg::new(99);
        let mut env = EpisodeEnv::new(config(seed));
        Sim::reset(&mut env, seed);
        for _ in 0..12_000 {
            let legal: Vec<ActionId> = Sim::legal_actions(&mut env);
            if legal.is_empty() {
                break;
            }
            for action in &legal {
                let text = action.as_str();
                if text.contains("A12C") {
                    ever_offered = true;
                    println!("seed {seed} round {}: offered {text}", env.state.round);
                }
            }
            let observation = Sim::observe(&mut env);
            let phis: Vec<Vec<f64>> = legal
                .iter()
                .map(|a| {
                    or_ordr_learn::linear::feature_vector_str(&observation, a.as_str()).to_vec()
                })
                .collect();
            let (_i, _, probs) = policy.sample(&phis, rng.next_f64()).expect("sample");
            let best = probs
                .iter()
                .enumerate()
                .fold((0usize, f64::NEG_INFINITY), |acc, (i, p)| {
                    if *p > acc.1 { (i, *p) } else { acc }
                })
                .0;
            let chosen = legal[best].as_str().to_owned();
            if chosen.contains("A12C") {
                ever_cast = true;
                println!("seed {seed} round {}: CAST {chosen}", env.state.round);
            }
            let step = Sim::step(&mut env, legal[best].clone());
            if step.done {
                break;
            }
        }
        let carriers = env
            .state
            .army
            .units
            .iter()
            .filter(|u| u.raw == "h0BC")
            .count();
        println!("seed {seed}: h0BC in army = {carriers}, final round = {}", env.state.round);
    }
    println!("A12C offered at least once: {ever_offered}");
    println!("A12C chosen at least once: {ever_cast}");
}