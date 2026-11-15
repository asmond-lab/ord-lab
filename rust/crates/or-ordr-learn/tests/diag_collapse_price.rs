//! Price the collapsed action slots: run the same seeds with `fuse:<ability>` and
//! `research:<uid>` pruned to one representative each (what the policy's 18 one-hot features can
//! actually distinguish) versus the full token set, and compare boss hit points left.
//!
//! A larger residue with the pruned set means the collapse costs real damage, and the fix is a
//! feature that separates the options rather than more training.
use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy};
use or_ordr_learn::sim::{Lcg, Sim};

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

fn run(seed: u64, policy: &LinearSoftmaxPolicy, rng: &mut Lcg, prune: Option<&str>) -> (bool, f64, f64, i64) {
    let mut env = EpisodeEnv::new(order_config(seed));
    Sim::reset(&mut env, seed);
    for _ in 0..12_000 {
        let mut legal: Vec<ActionId> = Sim::legal_actions(&mut env);
        if legal.is_empty() {
            break;
        }
        if prune == Some("fuse") || prune == Some("both") {
            let mut seen = false;
            legal.retain(|a| {
                if a.as_str().starts_with("fuse:") {
                    if seen {
                        return false;
                    }
                    seen = true;
                }
                true
            });
        }
        if prune == Some("research") || prune == Some("both") {
            let mut seen = false;
            legal.retain(|a| {
                if a.as_str().starts_with("research:") {
                    if seen {
                        return false;
                    }
                    seen = true;
                }
                true
            });
        }
        if prune == Some("research_r000") {
            let mut seen = false;
            legal.retain(|a| {
                if a.as_str().starts_with("research:") && a.as_str() != "research:R000" {
                    if seen {
                        return false;
                    }
                    seen = true;
                }
                true
            });
        }
        let observation = Sim::observe(&mut env);
        let phis: Vec<Vec<f64>> = legal
            .iter()
            .map(|a| or_ordr_learn::linear::feature_vector_str(&observation, a.as_str()).to_vec())
            .collect();
        let (index, _, _) = policy.sample(&phis, rng.next_f64()).expect("sample");
        let step = Sim::step(&mut env, legal[index].clone());
        if step.done {
            let left = env.state.boss_hp_left.unwrap_or(0.0).max(0.0);
            return (step.info.won, left, env.state.fusions as f64, env.state.levels.get("R000"));
        }
    }
    (false, env.state.boss_hp_left.unwrap_or(0.0).max(0.0), env.state.fusions as f64, env.state.levels.get("R000"))
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_collapse_price() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");

    for mode in [None, Some("fuse"), Some("research"), Some("both")] {
        let mut rng = Lcg::new(99);
        let mut wins = 0;
        let mut left_sum = 0.0;
        let mut fuse_sum = 0.0;
        let mut r000_sum = 0i64;
        for seed in 600..620u64 {
            let (won, left, fusions, r000) = run(seed, &policy, &mut rng, mode);
            wins += usize::from(won);
            left_sum += left;
            fuse_sum += fusions;
            r000_sum += r000;
        }
        println!(
            "mode={:<10} wins={wins}/20 mean_boss_hp_left={:>12.0} mean_fusions={:>6.1} mean_R000_level={:.1}",
            format!("{mode:?}"),
            left_sum / 20.0,
            fuse_sum / 20.0,
            r000_sum as f64 / 20.0
        );
    }
}
