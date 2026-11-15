//! How often `buy_h0az` (the 500-gold high gamble that unlocks `graduated`) is legal, chosen, and
//! why it loses to the alternative.
//!
//! The gate shows `graduated=0/100` and `high_made=0` on every run, so the shop is never used and
//! `buy_rare` stays locked for the whole game. This counts the opportunities the policy declined.
use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy};
use or_ordr_learn::sim::{Lcg, Sim};
use std::collections::BTreeMap;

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
fn diag_h0az_legal() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_cem_big_sigma.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");

    let mut legal_ticks = 0usize;
    let mut chosen = 0usize;
    let mut research_chosen = 0usize;
    let mut first_legal_round: Option<u32> = None;
    let mut prob_when_legal: BTreeMap<String, usize> = BTreeMap::new();

    for seed in 600..604u64 {
        let mut rng = Lcg::new(99);
        let mut env = EpisodeEnv::new(order_config(seed));
        Sim::reset(&mut env, seed);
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
            let has_h0az = legal.iter().position(|a| a.as_str() == "buy_h0az");
            if let Some(index) = has_h0az {
                legal_ticks += 1;
                first_legal_round.get_or_insert(env.state.round);
                let label = if env.state.gold >= 500 { "gold>=500" } else { "gold<500" };
                *prob_when_legal.entry(label.to_owned()).or_insert(0) += 1;
                let best = probs
                    .iter()
                    .enumerate()
                    .fold((0usize, f64::NEG_INFINITY), |acc, (i, p)| {
                        if *p > acc.1 { (i, *p) } else { acc }
                    })
                    .0;
                if best == index {
                    chosen += 1;
                } else if legal[best].as_str().starts_with("research:") {
                    research_chosen += 1;
                }
            }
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
        }
    }

    println!("buy_h0az legal on {legal_ticks} ticks, first legal round {first_legal_round:?}");
    println!("  chosen {chosen} times; a research token won instead {research_chosen} times");
    println!("  legality by gold: {prob_when_legal:?}");
}
