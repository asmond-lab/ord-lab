//! Diagnostic: does the action space expose a *targeted* wisp pick, and does the policy take it?
//!
//! `ActionKind::SelectWisp` has two forms: a bare `select_wisp` that calls `choose_common` (the
//! deterministic greedy pick over `UV_RAWS` that minimises `high_miss`) and `select_wisp:<raw>` that
//! takes the named common. A run that holds `h00A` and `h008` but never completes `A01A` is either
//! never offered a targeted pick, or is offered one and declines it three times in a row. This
//! prints, at every step where a wisp pick was available, the full set of wisp actions on offer and
//! which one was chosen.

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

#[test]
#[ignore = "manual diagnostic; run with --ignored"]
fn diag_wisp_actions() {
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
        let wisp_actions: Vec<String> = actions
            .iter()
            .map(|a| a.as_str().to_owned())
            .filter(|t| t.starts_with("select_wisp"))
            .collect();
        let phis: Vec<Vec<f64>> = actions
            .iter()
            .map(|action| feature_vector(&observation, action).to_vec())
            .collect();
        let Ok(choice) = policy.act_argmax(&phis) else {
            break;
        };
        let chosen = actions[choice].as_str().to_owned();
        if !wisp_actions.is_empty() && shown < 12 {
            shown += 1;
            println!(
                "  step {step:>4} r{:>2} gold {:>5} | offers {} | chose {chosen}",
                sim.state.round,
                sim.state.gold,
                wisp_actions.len()
            );
            if wisp_actions.len() <= 14 {
                println!("      {:?}", wisp_actions);
            } else {
                let targeted: Vec<&String> = wisp_actions
                    .iter()
                    .filter(|t| t.starts_with("select_wisp:"))
                    .collect();
                println!("      bare {} targeted {:?}", wisp_actions.len() - targeted.len(), targeted);
            }
        }
        let _ = Sim::step(&mut sim, actions[choice].clone());
    }
    println!("END r{} won {}", sim.state.round, !sim.state.lost && sim.state.round >= sim.state.end_round());
}
