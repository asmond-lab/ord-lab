//! Diagnostic: which of `A00C`'s three real UNIT requirements blocks a losing run?
//!
//! `UPUN` rows are display-only (`fusion::DISPLAY_ONLY`), so `A00C` really needs `h00R`, `h019` and
//! `h00S` and nothing else; the earlier reading that treated `h02R`/`h02X`/`h039`/`h03L`/`h0CK` as
//! materials was wrong. `diag_cycle_materials` shows a losing seed never reaches a legal `A00C` in
//! 50 rounds, so this prints, at each round boundary, how many of the three the army holds, so the
//! missing member is named rather than inferred from a 96% loss rate.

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
fn diag_a00c_materials() {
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
                let (a, b, c) = (
                    held(state, "h00R"),
                    held(state, "h019"),
                    held(state, "h00S"),
                );
                println!(
                    "  r{:>2} h00R {a} h019 {b} h00S {c} | gold {:>5} wood {:>3} h023 {} h0CK {}",
                    state.round,
                    state.gold,
                    state.lumber,
                    held(state, "h023"),
                    held(state, "h0CK")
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
        println!("  END r{} won {}", sim.state.round, !sim.state.lost && sim.state.round >= sim.state.end_round());
    }
}
