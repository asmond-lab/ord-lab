//! Where the gold goes. On normal the policy ends with a mean 989 gold and `R000` stuck at level
//! 8.8 of the 12 that `R00H` unlocks, so the question is whether the shortfall is income or
//! allocation. This tallies every gold-changing accepted action and the income events behind them.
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

const ANCHORS: [(&str, &str); 12] = [
    ("research:", "research"),
    ("buy_supply", "buy_supply"),
    ("buy_h0ax", "buy_h0ax"),
    ("gamble_", "gamble"),
    ("fuse", "fuse"),
    ("open_e0", "open_evolution"),
    ("open_wisp", "open_wisp"),
    ("buy_wood", "buy_wood"),
    ("buy_rare", "buy_rare"),
    ("buy_h0al", "buy_h0al"),
    ("warehouse:store", "warehouse_store"),
    ("select_wisp", "select_wisp"),
];

fn bucket(token: &str) -> &'static str {
    for (needle, name) in ANCHORS {
        if token.contains(needle) {
            return name;
        }
    }
    "other"
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_gold_flow() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");

    let mut rng = Lcg::new(99);
    let mut spend: BTreeMap<&'static str, i64> = BTreeMap::new();
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut peak_gold = 0i64;
    let mut end_gold = 0i64;

    let mut per_seed_peak: Vec<(u64, i64)> = Vec::new();
    for seed in 600..610u64 {
        let mut env = EpisodeEnv::new(order_config(seed));
        Sim::reset(&mut env, seed);
        let mut this_peak = 0i64;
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
            let token = legal[best].as_str().to_owned();
            let before = env.state.gold;
            let step = Sim::step(&mut env, legal[best].clone());
            let after = env.state.gold;
            peak_gold = peak_gold.max(env.state.gold as i64);
            this_peak = this_peak.max(env.state.gold as i64);
            if step.info.accepted && after < before {
                *spend.entry(bucket(&token)).or_insert(0) += i64::from(before - after);
                *counts.entry(bucket(&token)).or_insert(0) += 1;
            }
            if step.done {
                break;
            }
        }
        end_gold += env.state.gold as i64;
        per_seed_peak.push((seed, this_peak));
    }

    println!("peak gold (max over runs)={peak_gold}  mean end gold={:.0}", end_gold as f64 / 10.0);
    println!("per-seed peak gold: {per_seed_peak:?}");
    let mut rows: Vec<(i64, &'static str)> = spend.into_iter().map(|(k, v)| (v, k)).collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    println!("gold spent by category (10 runs, argmax):");
    for (gold, name) in rows {
        println!(
            "  {name:<18} {gold:>8} gold   {} purchases",
            counts.get(name).copied().unwrap_or(0)
        );
    }
}
