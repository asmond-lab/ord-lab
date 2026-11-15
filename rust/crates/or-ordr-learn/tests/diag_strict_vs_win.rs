//! Why does a normal win still leave 28-35 units on the lane, when the gate counts only a win with
//! an empty lane?
//!
//! The recorded normal result is 18 wins out of 100 seeds but 1 strict unit-count-0 clear, so the
//! gate and the win are measuring different endings. This prints, for one strict win and one raw win,
//! the line size at each round from 45 on and the enemy composition left standing, which is what
//! decides whether the strict bar is reachable on this difficulty at all or whether the lane is
//! refilled faster than any army can clear it.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeStatus};
use or_ordr_learn::linear::LinearSoftmaxPolicy;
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

fn trace(seed: u64, policy: &LinearSoftmaxPolicy) {
    let mut sim = EpisodeEnv::new(normal_config(seed));
    Sim::reset(&mut sim, seed);
    let mut step = 0u32;
    let mut last_round = 0u32;
    let mut per_round: BTreeMap<u32, (u32, i32)> = BTreeMap::new();
    while !sim.state.terminated() && step < 12_000 {
        step += 1;
        let round = sim.state.round;
        let observation = Sim::observe(&mut sim);
        if round != last_round {
            last_round = round;
            per_round.insert(round, (sim.state.line.len() as u32, sim.state.gold));
        }
        let actions = Sim::legal_actions(&mut sim);
        if actions.is_empty() {
            break;
        }
        let phis: Vec<Vec<f64>> = actions
            .iter()
            .map(|action| or_ordr_learn::linear::feature_vector(&observation, action).to_vec())
            .collect();
        let Ok(choice) = policy.act_argmax(&phis) else {
            break;
        };
        let _ = Sim::step(&mut sim, actions[choice].clone());
    }
    let status = sim.state.status;
    println!(
        "seed {seed}: status {:?}, round {}, line {}, army {}",
        status,
        sim.state.round,
        sim.state.line.len(),
        sim.state.army.units.len()
    );
    let tail: Vec<String> = per_round
        .iter()
        .filter(|(round, _)| **round >= 43)
        .map(|(round, (line, gold))| format!("r{round}:{line}({gold}g)"))
        .collect();
    println!("  line size by round: {}", tail.join(" "));
    let mut enemy: BTreeMap<String, u32> = BTreeMap::new();
    for row in &sim.state.line {
        *enemy.entry(row.boss_raw.clone().unwrap_or_default()).or_insert(0) += 1;
    }
    let mut rows: Vec<(&String, &u32)> = enemy.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(a.1));
    println!("  surviving line: {rows:?}");
    let cleared = status == EpisodeStatus::Cleared;
    println!("  strict unit_count_zero: {}", cleared && sim.state.line.is_empty());
    let mut mine: BTreeMap<String, u32> = BTreeMap::new();
    for unit in &sim.state.army.units {
        *mine.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    let mut rows: Vec<(&String, &u32)> = mine.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(a.1));
    println!("  army: {rows:?}");
}

#[test]
#[ignore = "manual diagnostic; run with --ignored"]
fn diag_strict_vs_win() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm16.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    // 610 is the one seed of the 18 that ends with an empty lane; 601 is a raw win with a full one.
    for seed in [610u64, 601, 605, 624] {
        trace(seed, &policy);
    }
}
