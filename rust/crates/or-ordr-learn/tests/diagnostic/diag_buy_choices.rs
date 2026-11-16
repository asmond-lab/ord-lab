//! Diagnostic: what does the policy actually buy while it holds the `A01A` gap?
//!
//! Seeds 600 and 601 both gather `h00A` and `h008` early, but only 601 keeps all three of `A01A`'s
//! inputs at once and reaches `h019`; 600 holds two of three in disjoint rounds for 50 rounds. The
//! open question is whether the shop offers the missing common as a `buy` action 600 declines, or
//! whether the action space never exposes it. This counts every chosen action token by prefix and
//! prints the buy tokens for `h006`, `h008`, `h009` with the gold the run held at that step.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{feature_vector, LinearSoftmaxPolicy};
use or_ordr_learn::sim::Sim;
use std::collections::BTreeMap;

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

#[test]
#[ignore = "manual diagnostic; run with --ignored"]
fn diag_buy_choices() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm16.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    for seed in [600u64, 601] {
        println!("\n=== seed {seed} ===");
        let mut sim = EpisodeEnv::new(normal_config(seed));
        Sim::reset(&mut sim, seed);
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut basals: BTreeMap<String, Vec<(u32, i32)>> = BTreeMap::new();
        let mut step = 0u32;
        while !sim.state.terminated() && step < 12_000 {
            step += 1;
            let observation = Sim::observe(&mut sim);
            let actions = Sim::legal_actions(&mut sim);
            if actions.is_empty() {
                break;
            }
            let phis: Vec<Vec<f64>> = actions
                .iter()
                .map(|action| feature_vector(&observation, action).to_vec())
                .collect();
            let Ok(choice) = policy.act_argmax(&phis) else {
                break;
            };
            let token = actions[choice].as_str().to_owned();
            let key = token.split(':').next().unwrap_or(&token).to_owned();
            *counts.entry(key).or_default() += 1;
            for raw in ["h006", "h008", "h009", "h00M", "h00A", "h019"] {
                if token.contains(raw) {
                    basals
                        .entry(raw.to_owned())
                        .or_default()
                        .push((sim.state.round, sim.state.gold));
                }
            }
            let _ = Sim::step(&mut sim, actions[choice].clone());
        }
        println!("  chosen action prefixes: {counts:?}");
        for raw in ["h006", "h008", "h009", "h00M", "h00A", "h019"] {
            match basals.get(raw) {
                Some(rows) => println!("  {raw}: {} chosen, first {:?}", rows.len(), &rows[..rows.len().min(6)]),
                None => println!("  {raw}: never chosen"),
            }
        }
        println!("  END r{} won {}", sim.state.round, !sim.state.lost && sim.state.round >= sim.state.end_round());
    }
}
