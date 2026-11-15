//! Diagnostic: does `select_wisp:miss_gain` separate the nine commons the way `choose_common` does?
//!
//! The slot exists to end a policy choice that could only ever learn one fixed favourite. If the
//! new value is equal across all nine raw at a state where the map's own `choose_common` has a
//! strict preference, the slot carries no signal and the fix is cosmetic. This prints the value for
//! every offered common at a round where the army holds two of `A01A`'s three inputs, so the slot is
//! checked against the mechanic it ports rather than against a feature index.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{feature_vector, ActionId, LinearSoftmaxPolicy};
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

#[test]
#[ignore = "manual diagnostic; run with --ignored"]
fn diag_miss_gain_signal() {
    let schema = or_ordr_learn::linear::FeatureSchema::v28();
    let slot = schema.index("select_wisp:miss_gain").expect("slot exists");
    let held = schema.index("select_wisp:held_frac").expect("slot exists");
    println!("miss_gain at {slot}, held_frac at {held}");
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm16.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    let mut sim = EpisodeEnv::new(normal_config(600));
    Sim::reset(&mut sim, 600);
    let mut step = 0u32;
    let mut shown = 0u32;
    while !sim.state.terminated() && step < 12_000 {
        step += 1;
        let observation = Sim::observe(&mut sim);
        let actions = Sim::legal_actions(&mut sim);
        if actions.is_empty() {
            break;
        }
        let wisps: Vec<&ActionId> = actions
            .iter()
            .filter(|a| a.as_str().starts_with("select_wisp:"))
            .collect();
        if !wisps.is_empty() && shown < 6 && sim.state.round >= 5 {
            shown += 1;
            println!("  step {step} r{}:", sim.state.round);
            let mut rows: Vec<(String, f64, f64)> = Vec::new();
            for action in &wisps {
                let vector = feature_vector(&observation, action);
                rows.push((
                    action.as_str().to_owned(),
                    vector[slot],
                    vector[held],
                ));
            }
            for (name, gain, have) in &rows {
                println!("    {name:<22} miss_gain {gain:.3} held_frac {have:.3}");
            }
            let distinct: std::collections::BTreeSet<String> =
                rows.iter().map(|(_, g, _)| format!("{g:.6}")).collect();
            println!("    distinct miss_gain values: {}", distinct.len());
        }
        let phis: Vec<Vec<f64>> = actions
            .iter()
            .map(|action| feature_vector(&observation, action).to_vec())
            .collect();
        let Ok(choice) = policy.act_argmax(&phis) else {
            break;
        };
        let _ = Sim::step(&mut sim, actions[choice].clone());
    }
}
