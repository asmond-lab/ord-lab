//! Diagnostic: round-by-round gold on a policy-driven normal run.
//!
//! `logs/norm_n16_100.jsonl` splits perfectly on end gold: the 18 wins finish at 4,921..5,515 and
//! all 82 losses finish at 1,356 or less, while fusion counts (82 vs 80) and army size (31 vs 32)
//! are equal. The `A00C` recipe costs 5,000 gold, so the losses must be spending below that
//! threshold before it is affordable. This walks the real policy and prints gold, carried
//! `h023`/`h0CK` and the live `A00C`/`A0K6` availability at each round boundary, so the round where
//! the reservation is broken is a measurement rather than an inference from the end state.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{feature_vector, LinearSoftmaxPolicy};
use or_ordr_learn::sim::Sim;

fn normal_config(seed: u64) -> EpisodeConfig {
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

fn held(state: &or_ordr_core::episode::EpisodeState, raw: &str) -> usize {
    state.army.units.iter().filter(|u| u.raw == raw).count()
}

#[test]
#[ignore = "manual diagnostic; run with --ignored"]
fn diag_gold_trace() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm16.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    for seed in [601u64, 600] {
        println!("\n=== seed {seed} ===");
        let mut sim = EpisodeEnv::new(normal_config(seed));
        Sim::reset(&mut sim, seed);
        let mut last_round = 0u32;
        let mut step = 0u32;
        while !sim.state.terminated() && step < 12_000 {
            step += 1;
            if sim.state.round != last_round {
                let state = &sim.state;
                let a00c = state.gold >= 5_000;
                println!(
                    "  step {step:>5} r{:>2} gold {:>5} wood {:>3} h023 {} h0CK {} line {:>2} a00c_affordable {a00c}",
                    state.round,
                    state.gold,
                    state.lumber,
                    held(state, "h023"),
                    held(state, "h0CK"),
                    state.line.len()
                );
                last_round = state.round;
            }
            let observation = Sim::observe(&mut sim);
            let actions = Sim::legal_actions(&mut sim);
            if actions.is_empty() {
                break;
            }
            let phis: Vec<Vec<f64>> = actions
                .iter()
                .map(|action| feature_vector(&observation, action).to_vec())
                .collect();
            match policy.act_argmax(&phis) {
                Ok(choice) => {
                    let _ = Sim::step(&mut sim, actions[choice].clone());
                }
                Err(_) => break,
            }
        }
        println!(
            "  END round {} win {} gold {} h0CK {} line {}",
            sim.state.round,
            !sim.state.lost && sim.state.round >= sim.state.end_round(),
            sim.state.gold,
            held(&sim.state, "h0CK"),
            sim.state.line.len()
        );
    }
}
