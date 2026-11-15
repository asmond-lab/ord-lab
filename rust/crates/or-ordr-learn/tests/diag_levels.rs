//! Record the research levels a trained policy actually reaches on normal, and what each level is
//! worth in attack.
//!
//! `can_research` blocks level 13+ of any upgrade whose `req13` is `R00H` unless `has_r00h`, and
//! nothing in the running simulator sets `have_r00h`, so level 12 is the highest reachable. If the
//! policy stops far below 12 on `R000` (+7,250 attack per level) that is a lever worth pulling;
//! if it already reaches 12, the remaining gap is not research.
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
fn diag_research_levels() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");

    let mut rng = Lcg::new(99);
    let mut level_totals: BTreeMap<String, i64> = BTreeMap::new();
    let mut gold_earned: Vec<i64> = Vec::new();
    let mut wood_earned: Vec<i64> = Vec::new();
    let mut wins = 0usize;

    for seed in 600..612u64 {
        let mut env = EpisodeEnv::new(order_config(seed));
        Sim::reset(&mut env, seed);
        let mut max_gold = 0i64;
        let mut max_wood = 0i64;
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
            let (index, _, _) = policy.sample(&phis, rng.next_f64()).expect("sample");
            let step = Sim::step(&mut env, legal[index].clone());
            max_gold = max_gold.max(env.state.gold as i64);
            max_wood = max_wood.max(env.state.lumber as i64);
            if step.done {
                wins += usize::from(step.info.won);
                break;
            }
        }
        gold_earned.push(max_gold);
        wood_earned.push(max_wood);
        for (uid, level) in env.state.levels.0.iter() {
            *level_totals.entry(uid.clone()).or_insert(0) += *level;
        }
    }

    let n = gold_earned.len() as f64;
    println!(
        "wins={wins}/12  mean max gold={:.0}  mean max wood={:.0}",
        gold_earned.iter().sum::<i64>() as f64 / n,
        wood_earned.iter().sum::<i64>() as f64 / n
    );
    println!("mean research level reached over 12 runs:");
    let mut rows: Vec<(i64, String)> = level_totals.into_iter().map(|(k, v)| (v as f64 as i64, k)).collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    for (total, uid) in rows.iter().take(18) {
        if *total == 0 {
            continue;
        }
        let mean = *total as f64 / n;
        let max = env_max_level(uid);
        println!("  {uid}: mean level {mean:.1} / cap {max}");
    }
}

fn env_max_level(uid: &str) -> i64 {
    match uid {
        "R000" => 21,
        "R001" | "R002" | "R00F" => 21,
        _ => 21,
    }
}
