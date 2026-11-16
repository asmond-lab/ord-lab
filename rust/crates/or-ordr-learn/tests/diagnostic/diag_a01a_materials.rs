//! Diagnostic: why does a losing seed never hold `h019`?
//!
//! `A00C` needs `h00R`, `h019`, `h00S` (the UPUN rows are display-only), and `h019` itself comes from
//! `A01A` = `h00M` + `h00A` + `h008`. `diag_a00c_materials` shows a losing seed holds `h00R` from
//! round 3 and never holds `h019` across 50 rounds, so the block is one of `A01A`'s three inputs.
//! This prints those three counts plus every legal `fuse:` action carrying a base rawcode at each
//! round boundary, so a missing base is named with the recipe that would have made it.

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
fn diag_a01a_materials() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm16.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    for seed in [600u64, 601] {
        println!("\n=== seed {seed} ===");
        let mut sim = EpisodeEnv::new(normal_config(seed));
        Sim::reset(&mut sim, seed);
        let mut last_round = 0u32;
        let mut step = 0u32;
        while !sim.state.terminated() && step < 12_000 {
            step += 1;
            if sim.state.round != last_round {
                let state = &sim.state;
                println!(
                    "  r{:>2} h00M {} h00A {} h008 {} -> h019 {} | h00O {} | dead {} army {}",
                    state.round,
                    held(state, "h00M"),
                    held(state, "h00A"),
                    held(state, "h008"),
                    held(state, "h019"),
                    held(state, "h00O"),
                    state.deaths,
                    state.army.units.len()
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
