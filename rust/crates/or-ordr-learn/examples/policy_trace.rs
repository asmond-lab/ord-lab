//! What does a checkpointed CEM policy actually choose at the states where a clearing policy
//! diverges from it?
//!
//! The eval record says `held_wisps=10` and `opened_wisps=0`: the token was legal for most of the
//! episode and the policy never picked it. This walks the same episode the eval walks, prints every
//! legal `open_wisp` decision point with the action the policy's argmax returns, and reports the
//! weight that token's identity slot carries.
//!
//! Run: `cargo run --release -p or-ordr-learn --example policy_trace -- <checkpoint.json>`

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{feature_vector, ActionId, LinearSoftmaxPolicy, Observation};
use or_ordr_learn::Sim;

fn probe_config(seed: u64) -> EpisodeConfig {
    EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        ..EpisodeConfig::default()
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("checkpoint path");
    let text = std::fs::read_to_string(&path).expect("checkpoint path");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("load checkpoint");

    for seed in 2000u64..2003 {
        let mut sim = EpisodeEnv::new(probe_config(seed));
        Sim::reset(&mut sim, seed);
        let mut steps = 0usize;
        let mut wisp_points = 0usize;
        let mut picked_open = 0usize;
        println!("\n=== seed {seed} ===");
        while steps < 400 {
            let observation: Observation = Sim::observe(&mut sim);
            let legal: Vec<ActionId> = Sim::legal_actions(&mut sim);
            if legal.is_empty() {
                break;
            }
            let has_open = legal.iter().any(|action| action.as_str() == "open_wisp");
            let phis: Vec<Vec<f64>> = legal
                .iter()
                .map(|action| feature_vector(&observation, action).to_vec())
                .collect();
            let index = policy.act_argmax(&phis).expect("argmax");
            let chosen = legal[index].as_str().to_owned();
            if has_open {
                wisp_points += 1;
                if chosen == "open_wisp" {
                    picked_open += 1;
                }
                let wisp_row = legal
                    .iter()
                    .position(|action| action.as_str() == "open_wisp")
                    .expect("present");
                if wisp_points == 1 {
                    let nonzero: Vec<usize> = (0..phis[wisp_row].len())
                        .filter(|slot| phis[wisp_row][*slot] != 0.0)
                        .collect();
                    let advance_row = legal
                        .iter()
                        .position(|action| action.as_str() == "advance")
                        .expect("advance legal");
                    let advance_nonzero: Vec<usize> = (0..phis[advance_row].len())
                        .filter(|slot| phis[advance_row][*slot] != 0.0)
                        .collect();
                    println!("  open_wisp nonzero slots:     {nonzero:?}");
                    println!("  open_wisp weights there:     {:?}", nonzero.iter().map(|slot| policy.weights[*slot]).collect::<Vec<_>>());
                    println!("  advance nonzero slots:       {advance_nonzero:?}");
                    println!("  advance weights there:       {:?}", advance_nonzero.iter().map(|slot| policy.weights[*slot]).collect::<Vec<_>>());
                }
                let logits: Vec<f64> = phis
                    .iter()
                    .map(|phi| {
                        phi.iter()
                            .zip(policy.weights.iter())
                            .map(|(value, weight)| value * weight)
                            .sum::<f64>()
                    })
                    .collect();
                let best = logits
                    .iter()
                    .cloned()
                    .fold(f64::NEG_INFINITY, f64::max);
                println!(
                    "  step {steps:>3} round {:>2} held {:>2} open_wisp legal, chosen={chosen:<14} logit(open)={:+.4} best={:+.4}",
                    observation.round, observation.held_wisps, logits[wisp_row], best
                );
            }
            let action = legal[index].clone();
            if Sim::step(&mut sim, action).done {
                println!("  ended at step {steps}, round {}", observation.round);
                break;
            }
            steps += 1;
        }
        println!("  open_wisp decision points: {wisp_points}, picked: {picked_open}");
    }
}