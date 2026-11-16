//! Per-boss-round outcome on the gate's own argmax selection.
//!
//! The gate logs a single `boss_hp_left` value, which is whichever boss was alive at the losing
//! round. That hides which boss round first goes unfinished, and the residue figure differs by an
//! order of magnitude depending on which boss it is. This probe records, for each of rounds
//! 10/20/30/40/50, whether the boss row survived to round end and what fraction of its bar was left.
use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy};
use or_ordr_learn::sim::{Lcg, Sim};
use std::collections::BTreeMap;

fn order_config(seed: u64) -> EpisodeConfig {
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

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_boss_rounds() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");

    let mut rng = Lcg::new(99);
    let mut dead: BTreeMap<u32, usize> = BTreeMap::new();
    let mut alive: BTreeMap<u32, usize> = BTreeMap::new();
    let mut frac_sum: BTreeMap<u32, f64> = BTreeMap::new();
    let mut frac_n: BTreeMap<u32, usize> = BTreeMap::new();
    let mut wins = 0usize;

    for seed in 600..610u64 {
        let mut env = EpisodeEnv::new(order_config(seed));
        Sim::reset(&mut env, seed);
        let mut current_round: Option<u32> = None;
        let mut boss_max = 0.0f64;
        for _ in 0..12_000 {
            let legal: Vec<ActionId> = Sim::legal_actions(&mut env);
            if legal.is_empty() {
                break;
            }
            let observation = Sim::observe(&mut env);
            let phis: Vec<Vec<f64>> = legal
                .iter()
                .map(|a| or_ordr_learn::linear::feature_vector_str(&observation, a.as_str()).to_vec())
                .collect();
            let (_i, _, probs) = policy.sample(&phis, rng.next_f64()).expect("sample");
            let best = probs
                .iter()
                .enumerate()
                .fold((0usize, f64::NEG_INFINITY), |acc, (i, p)| {
                    if *p > acc.1 { (i, *p) } else { acc }
                })
                .0;

            if env.state.round != current_round.unwrap_or(u32::MAX) {
                if let Some(round) = current_round {
                    if env.state.boss_max_hp > 0.0 && round != env.state.round {
                        let survived = env.state.boss_hp_left.is_some();
                        if survived {
                            *alive.entry(round).or_insert(0) += 1;
                            let left = env.state.boss_hp_left.unwrap_or(0.0);
                            // boss_max_hp of the round just ended is the previous value observed.
                            if boss_max > 0.0 {
                                *frac_sum.entry(round).or_insert(0.0) += left / boss_max;
                                *frac_n.entry(round).or_insert(0) += 1;
                            }
                        } else {
                            *dead.entry(round).or_insert(0) += 1;
                        }
                    }
                    boss_max = env.state.boss_max_hp.max(boss_max);
                }
                current_round = Some(env.state.round);
            }
            let step = Sim::step(&mut env, legal[best].clone());
            if step.done {
                wins += usize::from(step.info.won);
                break;
            }
        }
    }

    println!("wins={wins}/10 (argmax, Lcg 99)");
    let rounds: Vec<u32> = dead.keys().chain(alive.keys()).copied().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    for round in rounds {
        let d = dead.get(&round).copied().unwrap_or(0);
        let a = alive.get(&round).copied().unwrap_or(0);
        let f = frac_sum.get(&round).copied().unwrap_or(0.0);
        let n = frac_n.get(&round).copied().unwrap_or(0).max(1);
        println!(
            "  round {round:>2}: boss killed {d:>2}/10, survived {a:>2}/10, mean left {:.1}%",
            100.0 * f / n as f64
        );
    }
}
