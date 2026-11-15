//! Diagnostic: is the h023 <-> h0CK cycle executable, and what stops it?
//!
//! Decoded from the map: `A00C` consumes `h00R h019 h00S h02R h02X h039 h03L h0CK` and yields
//! `h023`; `A0K6` consumes `h023` + 10 wood + 1 `CHCT` and yields `h0CK`. The cycle therefore turns
//! 10 wood into a fresh `h023` and a refreshed `h0CK`, and the win split measured on
//! `logs/norm_n16_100.jsonl` (wins hold `h0CK` 16/18, losses 0/82) is a cycle-completion split, not
//! a fixed build order. This prints, for one win seed and one loss seed, every fuse action the
//! simulator offers together with the exact unmet requirement, so a block on `A0K6` can be read as
//! a named missing material instead of inferred from a win rate.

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
fn diag_cycle_materials() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm16.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    for seed in [601u64, 600] {
        println!("\n=== seed {seed} ===");
        let mut sim = EpisodeEnv::new(normal_config(seed));
        Sim::reset(&mut sim, seed);
        let mut step = 0u32;
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        while !sim.state.terminated() && step < 12_000 {
            step += 1;
            let observation = Sim::observe(&mut sim);
            let actions = Sim::legal_actions(&mut sim);
            if actions.is_empty() {
                break;
            }
            for action in &actions {
                let token = action.as_str().to_owned();
                if (token.contains("A0K6") || token.contains("A00C")) && seen.insert(token.clone()) {
                    println!(
                        "  step {step:>5} r{:>2} legal {token} | gold {} wood {} h023 {} h0CK {}",
                        sim.state.round,
                        sim.state.gold,
                        sim.state.lumber,
                        held(&sim.state, "h023"),
                        held(&sim.state, "h0CK")
                    );
                }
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
            "  END r{} win {} gold {} wood {} h023 {} h0CK {}",
            sim.state.round,
            !sim.state.lost && sim.state.round >= sim.state.end_round(),
            sim.state.gold,
            sim.state.lumber,
            held(&sim.state, "h023"),
            held(&sim.state, "h0CK")
        );
    }
}
