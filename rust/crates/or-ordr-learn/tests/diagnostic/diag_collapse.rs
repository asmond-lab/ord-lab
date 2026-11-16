//! Count how many distinct legal actions collapse onto one feature vector.
//!
//! `feature_values` writes 18 action-kind one-hots, so every `fuse:<ability>` token sets the same
//! `action:kind:fuse` slot and every `research:<uid>` token sets `action:kind:research`. If the
//! counts are large, the policy cannot express a choice between them at all, and the 16% boss-hp
//! shortfall is a representation limit rather than a training limit.
use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::feature_vector_str;
use or_ordr_learn::linear::ActionId;
use or_ordr_learn::sim::Sim;
use std::collections::BTreeMap;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_action_collapse() {
    let mut config = EpisodeConfig::golden(612);
    config.difficulty = Difficulty::Normal;
    config.max_rounds = 51;
    config.profile = "autonomous".to_owned();
    config.control_mode = "policy".to_owned();
    config.story_track = "cited-route".to_owned();
    config.hidden_track = "cited-air".to_owned();
    let mut env = EpisodeEnv::new(config);
    Sim::reset(&mut env, 612);

    for round in [1u32, 3, 5, 8, 12, 20, 30, 40, 50] {
        loop {
            let observation = Sim::observe(&mut env);
            if observation.round >= f64::from(round) {
                break;
            }
            let legal = Sim::legal_actions(&mut env);
            let Some(advance) = legal.iter().find(|a| a.as_str() == "advance").cloned() else {
                return;
            };
            if !Sim::step(&mut env, advance).info.accepted {
                return;
            }
        }
        let tokens: Vec<String> = Sim::legal_actions(&mut env)
            .into_iter()
            .map(|a: ActionId| a.as_str().to_owned())
            .collect();
        let observation = Sim::observe(&mut env);
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for token in &tokens {
            let phi = feature_vector_str(&observation, token);
            groups.entry(format!("{phi:?}")).or_default().push(token.clone());
        }
        let fused = tokens.iter().filter(|t| t.starts_with("fuse:")).count();
        let researched = tokens.iter().filter(|t| t.starts_with("research:")).count();
        let biggest = groups.values().map(Vec::len).max().unwrap_or(0);
        let collisions = groups.values().filter(|g| g.len() > 1).count();
        println!(
            "round {round:>2}: legal={:<4} fuse_tokens={:<3} research_tokens={:<3} \
             distinct_vectors={:<4} collisions={:<3} biggest_group={}",
            tokens.len(),
            fused,
            researched,
            groups.len(),
            collisions,
            biggest
        );
        if biggest > 1 {
            if let Some(group) = groups.values().find(|g| g.len() == biggest) {
                println!(
                    "    group of {biggest}: {}",
                    group.iter().take(14).cloned().collect::<Vec<_>>().join(" ")
                );
            }
        }
    }
}
