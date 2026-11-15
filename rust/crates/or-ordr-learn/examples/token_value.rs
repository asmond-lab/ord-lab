//! Rank one action token at a time by the round the simulator reaches when a policy prefers it.
//!
//! A single-token policy cannot clear the map, so the signal is rounds reached. No ordering is
//! written by hand: the rank is a measurement.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{schema_names, LinearSoftmaxPolicy, FEATURE_WIDTH};
use or_ordr_learn::sim::Sim;
use or_ordr_learn::Observation;
use rayon::prelude::*;

const DEFAULT_SEEDS: u64 = 3;
const MAX_STEPS: usize = 12000;

fn config(seed: u64) -> EpisodeConfig {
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

fn make_env(seed: u64) -> EpisodeEnv {
    let mut env = EpisodeEnv::new(config(seed));
    Sim::reset(&mut env, seed);
    env
}

fn play(seed: u64, policy: &LinearSoftmaxPolicy) -> (u32, bool) {
    let mut env = make_env(seed);
    let mut round = 0u32;
    for _ in 0..MAX_STEPS {
        let observation: Observation = Sim::observe(&mut env);
        round = observation.round as u32;
        if env.state.terminated() {
            break;
        }
        let legal = Sim::legal_actions(&mut env);
        if legal.is_empty() {
            break;
        }
        let phis: Vec<Vec<f64>> = legal
            .iter()
            .map(|action| or_ordr_learn::linear::feature_vector(&observation, action).to_vec())
            .collect();
        let index = match policy.act_argmax(&phis) {
            Ok(index) => index,
            Err(_) => break,
        };
        let outcome = Sim::step(&mut env, legal[index].clone());
        if outcome.info.won {
            return (round, true);
        }
        if !outcome.info.accepted {
            break;
        }
    }
    (round, false)
}

fn main() {
    let seeds: u64 = std::env::var("SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_SEEDS);

    let advance_slot = or_ordr_learn::linear::feature_index("action:kind:advance")
        .expect("advance is an action:kind token");
    let tokens: Vec<(usize, String)> = schema_names()
        .iter()
        .enumerate()
        .filter(|(slot, name)| name.starts_with("action:kind:") && *slot != advance_slot)
        .map(|(slot, name)| (slot, name.trim_start_matches("action:kind:").to_owned()))
        .collect();
    println!("tokens = {} (action:kind slots, advance excluded)", tokens.len());

    let baseline_rounds = {
        let mut weights = vec![0.0; FEATURE_WIDTH];
        weights[advance_slot] = 1.0;
        let policy = LinearSoftmaxPolicy::with_weights(weights).expect("width");
        let mut total = 0.0;
        let mut clears = 0u32;
        for seed in 0..seeds {
            let (round, won) = play(9000 + seed, &policy);
            total += f64::from(round);
            if won {
                clears += 1;
            }
        }
        let mean = total / seeds as f64;
        println!("baseline (advance only) mean rounds = {mean:.2}, clears = {clears}");
        mean
    };

    let results: Vec<(String, f64, u32)> = tokens
        .par_iter()
        .map(|(slot, token)| {
        let mut weights = vec![0.0; FEATURE_WIDTH];
        weights[advance_slot] = 1.0;
        weights[*slot] = 2.0;
        let policy = LinearSoftmaxPolicy::with_weights(weights).expect("width");
        let mut total = 0.0;
        let mut clears = 0u32;
        for seed in 0..seeds {
            let (round, won) = play(9000 + seed, &policy);
            total += f64::from(round);
            if won {
                clears += 1;
            }
        }
        (token.clone(), total / seeds as f64, clears)
        })
        .collect();
    let mut rows: Vec<(String, f64, f64, u32)> = results
        .into_iter()
        .map(|(token, mean, clears)| (token, mean, mean - baseline_rounds, clears))
        .collect();

    rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    println!(
        "\n{:24} {:>8} {:>8} {:>6}",
        "token", "rounds", "delta", "clears"
    );
    for (token, mean, delta, clears) in &rows {
        println!("{token:24} {mean:8.2} {delta:+8.2} {clears:6}");
    }

    if let Ok(path) = std::env::var("OUT") {
        let json = format!(
            "{{\"baseline_rounds\":{baseline_rounds},\"seeds\":{seeds},\"rows\":[{}]}}",
            rows.iter()
                .map(|(token, mean, delta, clears)| format!(
                    "{{\"token\":\"{token}\",\"rounds\":{mean},\"delta\":{delta},\"clears\":{clears}}}"
                ))
                .collect::<Vec<_>>()
                .join(",")
        );
        std::fs::write(&path, json).expect("write token values");
        println!("\nwrote {path}");
    }
}
