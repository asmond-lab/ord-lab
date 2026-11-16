//! Diagnostic: at which rounds does `select_wisp:miss_gain` actually separate the nine commons?
//!
//! Early-round samples read 0.000 for every candidate, which is consistent with two very different
//! situations: the slot is wired to a constant, or the army is simply too sparse for one common to
//! reduce the missing-material count. This scans every step of one losing seed and reports only the
//! states where the nine values differ, together with the round, so a permanently constant slot can
//! be told apart from a slot that is informative only once a recipe is close.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{feature_vector, ActionId, FeatureSchema, LinearSoftmaxPolicy};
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
fn diag_miss_gain_scan() {
    let schema = FeatureSchema::v28();
    let slot = schema.index("select_wisp:miss_gain").expect("slot");
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm16.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    let mut sim = EpisodeEnv::new(normal_config(600));
    Sim::reset(&mut sim, 600);
    let mut step = 0u32;
    let mut informative = 0u32;
    let mut checked = 0u32;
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
        if !wisps.is_empty() {
            checked += 1;
            let mut rows: Vec<(String, f64)> = Vec::new();
            for action in &wisps {
                rows.push((
                    action.as_str().to_owned(),
                    feature_vector(&observation, action)[slot],
                ));
            }
            let max = rows.iter().map(|(_, v)| *v).fold(f64::MIN, f64::max);
            let min = rows.iter().map(|(_, v)| *v).fold(f64::MAX, f64::min);
            if (max - min).abs() > 1e-9 {
                informative += 1;
                if informative <= 10 {
                    println!("  r{:>2} step {step}: spread {:.3}", sim.state.round, max - min);
                    let mut best: Vec<&(String, f64)> = rows.iter().collect();
                    best.sort_by(|a, b| b.1.total_cmp(&a.1));
                    for (name, value) in best.iter().take(3) {
                        println!("      {name:<22} {value:.3}");
                    }
                }
            }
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
    println!("wisp-offering steps: {checked}, informative: {informative}");
}
