//! Which tokens does the trained policy actually choose, and how much of a run's progress do the
//! collapsed tokens account for?
//!
//! `diag_action_collapse` shows 134 legal tokens sharing 44 feature vectors, so a sampled `fuse:*`
//! or `research:*` is uniform over options the policy cannot tell apart. This probe counts the
//! chosen tokens on a real normal run to price that collapse: if fusions dominate the action stream,
//! the uniform choice is the largest single source of lost damage.
use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy};
use or_ordr_learn::sim::Sim;
use std::collections::BTreeMap;
use std::path::Path;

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
fn diag_chosen_tokens() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&repo).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    let mut per_run_fuse: Vec<usize> = Vec::new();
    let mut per_run_research: Vec<usize> = Vec::new();
    let mut wins = 0usize;
    let mut rng = or_ordr_learn::sim::Lcg::new(99);

    for seed in 600..610u64 {
        let mut env = EpisodeEnv::new(order_config(seed));
        Sim::reset(&mut env, seed);
        let mut local: BTreeMap<String, usize> = BTreeMap::new();
        for _ in 0..4000 {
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
            let token = legal[index].as_str().to_owned();
            *local.entry(token.clone()).or_insert(0) += 1;
            let step = Sim::step(&mut env, legal[index].clone());
            if step.done {
                if step.info.won {
                    wins += 1;
                }
                break;
            }
        }
        per_run_fuse.push(local.iter().filter(|(k, _)| k.starts_with("fuse:")).map(|(_, v)| *v).sum());
        per_run_research.push(
            local
                .iter()
                .filter(|(k, _)| k.starts_with("research:"))
                .map(|(_, v)| *v)
                .sum(),
        );
        for (token, count) in local {
            *totals.entry(token).or_insert(0) += count;
        }
    }

    println!("wins={wins}/10  fuse_actions_per_run={per_run_fuse:?}  research_actions_per_run={per_run_research:?}");
    let mut rows: Vec<(usize, String)> = totals.into_iter().map(|(k, v)| (v, k)).collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    println!("top chosen tokens (4 runs, greedy-off sampling):");
    for (count, token) in rows.iter().take(22) {
        println!("  {count:>5}  {token}");
    }
    println!("distinct tokens chosen: {}", rows.len());
}
