//! The replay BC -> neural-lane bridge, end to end on the real simulator.
//!
//! The two behaviour-cloning lanes share no checkpoint: `or-ordr-learn`'s `train-bc` clones the
//! linear policy from a `.w3g` order timeline, and this crate's `--bc-dataset` warm start clones the
//! MLP from action tokens. What crosses the boundary is an action sequence, and the whole bridge
//! rests on one property: replaying those tokens through the same seeded simulator reconstructs the
//! same states, so a token is legal exactly where it was taken.
//!
//! So this test does the crossing the way the CLI does — clone the linear policy, export the clone's
//! play-through, write it, read it back, warm-start the MLP on it — and lets the replay refuse
//! anything that disagrees. A token that is not legal at its decision skips its whole episode, which
//! is counted, so `skipped_episodes == 0` is the assertion that the two lanes read the same map.
//!
//! The corpus is synthetic and small on purpose: the point is the seam, not the clone's quality. The
//! committed Nightmare corpus is measured by `train-bc --dump-mlp-dataset` (see
//! `notes/BC_MLP_BRIDGE_20261116.md`).

use std::path::PathBuf;

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::bc::{
    collect_rollouts, train_bc as clone_linear, BcConfig as LinearBcConfig, OrderMap, ReplayOrder,
    ReplayTimeline,
};
use or_ordr_learn::{DifficultyLabel, LinearSoftmaxPolicy};
use or_ordr_mlp::{
    load_action_log, train_bc, write_action_log, ActionLog, BcConfig, ResolvedDevice,
};

/// The mode the committed corpus was recorded in, and therefore the mode the bridge runs in.
const MODE: &str = "isekai";

/// The production episode config the CLI builds (`common::order_config_with_mode`), without a
/// dependency on the CLI crate.
fn episode_config(difficulty: Difficulty, seed: u64) -> EpisodeConfig {
    EpisodeConfig {
        difficulty,
        seed,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        mode: MODE.to_owned(),
        ..EpisodeConfig::default()
    }
}

/// A corpus covering round 1, 2 and 3 of the map's clock (`episode::round_seconds`).
fn corpus() -> Vec<ReplayTimeline> {
    let orders = [
        (0u32, "h06F"),
        (0u32, "R000"),
        (40_000u32, "H0AZ"),
        (40_000u32, "h06B"),
        (80_000u32, "H0AO"),
    ]
    .into_iter()
    .map(|(time_ms, order)| ReplayOrder {
        time_ms,
        player_id: 0,
        order: order.to_owned(),
    })
    .collect();
    vec![ReplayTimeline::from_orders("bridge-fixture", orders)]
}

fn linear_config() -> LinearBcConfig {
    LinearBcConfig {
        epochs: 2,
        learning_rate: 0.05,
        seeds: vec![2000, 2001],
        max_steps: 2500,
        max_decisions: 48,
        bucket_window: 3,
        weight_decay: 0.0,
        player: None,
        bucket_ranking: Default::default(),
        order_map: OrderMap::simulator(),
    }
}

#[test]
fn a_cloned_trajectory_warm_starts_the_neural_lane_episode_for_episode() {
    // 1. the clone: the linear policy learns from the corpus, as `train-bc` does.
    let timelines = corpus();
    let config = linear_config();
    let mut policy = LinearSoftmaxPolicy::new();
    let clone = clone_linear(&mut policy, &timelines, &config, |seed| {
        EpisodeEnv::new(episode_config(Difficulty::Hell, seed))
    })
    .expect("the linear clone runs");
    assert_eq!(clone.replays, 1);
    assert!(!clone.mapped_orders.is_empty(), "the fixture must map");

    // 2. the export: the clone's own play-through of the train seeds.
    let rollouts = collect_rollouts(&policy, &timelines, &config, |seed| {
        EpisodeEnv::new(episode_config(Difficulty::Hell, seed))
    })
    .expect("the export runs");
    assert_eq!(rollouts.len(), config.seeds.len(), "one rollout per seed");
    let decisions: usize = rollouts.iter().map(|rollout| rollout.actions.len()).sum();
    let labels: usize = rollouts.iter().map(|rollout| rollout.label_count()).sum();
    assert!(decisions > 0, "the export must record decisions");
    assert!(
        labels > 0,
        "at least one decision must be a replay label, or there is nothing to warm-start from"
    );
    for rollout in &rollouts {
        assert_eq!(rollout.actions.len(), rollout.labelled.len());
        assert_eq!(rollout.actions.len(), rollout.rounds.len());
    }

    // 3. the file: one JSON line per episode, in the lane's own dataset format.
    let path = temp_path();
    let logs: Vec<ActionLog> = rollouts
        .iter()
        .map(|rollout| ActionLog {
            difficulty: Difficulty::Hell.stage_label().to_owned(),
            mode: MODE.to_owned(),
            seed: rollout.seed,
            actions: rollout.actions.clone(),
            labels: Some(rollout.labelled.clone()),
        })
        .collect();
    write_action_log(&path, &logs).expect("write");
    let loaded = load_action_log(&path).expect("read");
    let _ = std::fs::remove_file(&path);
    assert_eq!(loaded, logs, "the dataset round-trips through its file");

    // 4. the warm start: the MLP lane replays the tokens through its own simulator.
    let (_checkpoint, report) = train_bc(
        &loaded,
        &BcConfig {
            learning_rate: 1.0e-3,
            epochs: 1,
            minibatch: 8,
            ..BcConfig::default()
        },
        &ResolvedDevice::Cpu,
        None,
        |seed| EpisodeEnv::new(episode_config(Difficulty::Hell, seed)),
    )
    .expect("the neural lane warm-starts on the exported trajectory");

    // The replay reconstructed every decision: one illegal token would have skipped its episode.
    assert_eq!(report.episodes, rollouts.len());
    assert_eq!(
        report.skipped_episodes, 0,
        "the two lanes must read the same simulator"
    );
    assert_eq!(report.decisions, decisions, "every decision was replayed");
    assert_eq!(report.samples, labels, "only the labels train");
    assert_eq!(report.filler, decisions - labels, "the rest is masked");
    assert_eq!(report.loss_by_epoch.len(), 1);
    assert!(
        report.last_loss().is_finite() && report.last_loss() > 0.0,
        "cross-entropy must be a real number: {:?}",
        report.loss_by_epoch
    );
}

/// The loader refuses a mask that is not one entry per action, by line number.
#[test]
fn a_dataset_the_bridge_cannot_have_written_is_refused() {
    let path = temp_path();
    let line = "{\"difficulty\":\"hell\",\"mode\":\"isekai\",\"seed\":2000,\
                \"actions\":[\"advance\",\"advance\"],\"labels\":[true]}\n";
    std::fs::write(&path, line).expect("write");
    let error = load_action_log(&path).unwrap_err();
    let _ = std::fs::remove_file(&path);
    let message = error.to_string();
    assert!(
        message.contains("label mask"),
        "the refusal must name the mask: {message}"
    );
}

fn temp_path() -> PathBuf {
    std::env::temp_dir().join(format!("ordr-mlp-bridge-{}.jsonl", std::process::id()))
}
