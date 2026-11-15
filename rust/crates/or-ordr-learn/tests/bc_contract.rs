//! The BC pipeline's own contract, next to the pure-RL one.
//!
//! `learning_contract.rs` pins what the *reinforcement* path may do: win/loss reward only, a zero
//! start, the ordering gate, the seed bands. Behaviour cloning is a second, explicitly separate
//! entry point, and this file pins what makes it separate rather than a loophole:
//!
//! 1. a BC run starts from the zero policy and moves only by gradient descent on replay labels;
//! 2. it rolls out the simulator, so it carries the same seed discipline (`2000..3000`);
//! 3. a corpus with nothing to clone, or nothing that maps to an action, is refused instead of
//!    silently training on zero labels;
//! 4. the checkpoint it writes is the existing policy JSON, so `eval --policy` can score it without a
//!    second loader;
//! 5. the CLI's pure `train` path still starts from zero: no `--init-policy` gained a BC door.

use or_ordr_learn::bc::{
    train_bc, BcConfig, OrderMap, ReplayOrder, ReplayTimeline, TimelineBuckets,
    DEFAULT_BUCKET_WINDOW,
};
use or_ordr_learn::{
    ActionId, FeatureSchema, LearnError, LinearSoftmaxPolicy, Observation, Sim, StepInfo,
    StepResult, FEATURE_WIDTH,
};

/// A one-round simulator whose legal set holds the label, so every decision is labelable.
struct LabelSim {
    observation: Observation,
    legal: Vec<ActionId>,
}

impl LabelSim {
    fn new() -> Self {
        Self {
            observation: Observation {
                round: 1.0,
                ..Observation::default()
            },
            legal: vec![
                ActionId::from("noop"),
                ActionId::from("buy_h06f"),
                ActionId::from("advance"),
            ],
        }
    }
}

impl Sim for LabelSim {
    fn observe(&mut self) -> Observation {
        self.observation.clone()
    }

    fn legal_actions(&mut self) -> Vec<ActionId> {
        self.legal.clone()
    }

    fn step(&mut self, _action: ActionId) -> StepResult {
        StepResult {
            reward: 0.0,
            done: false,
            info: StepInfo {
                accepted: true,
                won: false,
                lost: false,
            },
        }
    }

    fn reset(&mut self, _seed: u64) {}
}

fn corpus() -> Vec<ReplayTimeline> {
    vec![
        ReplayTimeline::from_orders(
            "clear-a",
            vec![
                ReplayOrder {
                    time_ms: 5_000,
                    player_id: 0,
                    order: "h06F".to_owned(),
                },
                ReplayOrder {
                    time_ms: 45_000,
                    player_id: 0,
                    order: "H0AZ".to_owned(),
                },
            ],
        ),
        ReplayTimeline::from_orders(
            "clear-b",
            vec![
                ReplayOrder {
                    time_ms: 6_000,
                    player_id: 1,
                    order: "h06F".to_owned(),
                },
                // No action covers this rawcode: it must be reported, not dropped.
                ReplayOrder {
                    time_ms: 7_000,
                    player_id: 1,
                    order: "A0IW".to_owned(),
                },
            ],
        ),
    ]
}

fn config() -> BcConfig {
    BcConfig {
        epochs: 6,
        learning_rate: 1.5,
        seeds: vec![2000, 2001],
        max_steps: 32,
        max_decisions: 16,
        bucket_window: DEFAULT_BUCKET_WINDOW,
        weight_decay: 0.0,
        player: None,
        order_map: OrderMap::simulator(),
    }
}

#[test]
fn a_bc_run_learns_every_weight_from_the_corpus_and_starts_at_zero() {
    let mut policy = LinearSoftmaxPolicy::new();
    assert!(
        policy.weights.iter().all(|weight| *weight == 0.0),
        "the clone must start from the zero policy, like `train`"
    );
    let report =
        train_bc(&mut policy, &corpus(), &config(), |_seed| LabelSim::new()).expect("BC run");
    assert_eq!(report.epochs.len(), config().epochs);
    assert!(report.labelled() > 0, "the corpus must label decisions");
    assert!(
        policy.weights.iter().any(|weight| *weight != 0.0),
        "the run must have moved the weights"
    );
    let first = &report.epochs[0];
    let last = report.epochs.last().expect("epochs");
    assert!(
        last.mean_nll < first.mean_nll,
        "cross-entropy must fall: {} -> {}",
        first.mean_nll,
        last.mean_nll
    );
}

#[test]
fn the_corpus_report_names_what_it_could_and_could_not_map() {
    let report = train_bc(
        &mut LinearSoftmaxPolicy::new(),
        &corpus(),
        &config(),
        |_seed| LabelSim::new(),
    )
    .expect("BC run");
    assert_eq!(report.replays, 2);
    assert_eq!(report.orders, 4);
    assert!(
        report.rounds >= 2,
        "two rounds are recorded: {:?}",
        report.rounds
    );
    assert!(report.mapped_orders.contains_key("h06F"));
    assert!(report.mapped_orders.contains_key("H0AZ"));
    assert_eq!(report.unmapped_orders.get("A0IW"), Some(&1));
}

#[test]
fn a_corpus_with_nothing_to_clone_or_nothing_mappable_is_refused() {
    let mut policy = LinearSoftmaxPolicy::new();
    let error = train_bc(&mut policy, &[], &config(), |_seed| LabelSim::new()).unwrap_err();
    assert!(matches!(error, LearnError::Replay(_)), "{error:?}");

    let no_actions = BcConfig {
        order_map: OrderMap::empty(),
        ..config()
    };
    let error = train_bc(&mut policy, &corpus(), &no_actions, |_seed| LabelSim::new()).unwrap_err();
    assert!(matches!(error, LearnError::Replay(_)), "{error:?}");
}

#[test]
fn bc_carries_the_same_seed_discipline_as_the_pure_rl_path() {
    let mut config = config();
    for seed in [0u64, 600, 3000, 4000, 10000] {
        config.seeds = vec![seed];
        let error = train_bc(
            &mut LinearSoftmaxPolicy::new(),
            &corpus(),
            &config,
            |_seed| LabelSim::new(),
        )
        .unwrap_err();
        assert!(
            matches!(error, LearnError::SeedRefused { .. }),
            "seed {seed} must be refused: {error:?}"
        );
    }
}

#[test]
fn the_clone_is_saved_as_the_existing_policy_json() {
    let mut policy = LinearSoftmaxPolicy::new();
    train_bc(&mut policy, &corpus(), &config(), |_seed| LabelSim::new()).expect("BC run");
    let text = policy.to_json().expect("checkpoint json");
    let loaded = LinearSoftmaxPolicy::from_json(&text).expect("checkpoint loads");
    assert_eq!(loaded.weights, policy.weights);
    assert_eq!(loaded.schema.names, policy.schema.names);
    let checkpoint = loaded.checkpoint();
    assert_eq!(checkpoint.dim, FEATURE_WIDTH);
    assert_eq!(checkpoint.weights.len(), FEATURE_WIDTH);
    assert_eq!(
        checkpoint.schema_sha256,
        FeatureSchema::v28().fingerprint(),
        "the checkpoint must carry the frozen schema fingerprint `eval --policy` checks"
    );
    // `eval --policy` reads exactly this file shape, so no second loader is involved.
    assert!(text.contains("\"feature_schema\""));
}

#[test]
fn the_round_buckets_merge_a_corpus_and_prefer_the_round_itself() {
    let buckets = TimelineBuckets::from_timelines(&corpus(), None);
    assert_eq!(buckets.replays, 2);
    // clear-a's slot 0 and clear-b's dominant slot 1 are each the clearer of its own file.
    assert_eq!(buckets.orders, 4);
    assert!(buckets.buckets.contains_key(&1));
    assert!(buckets.buckets.contains_key(&2));
    assert_eq!(
        buckets.buckets[&1].ranked[0],
        ("h06F".to_owned(), 2),
        "the cheap gamble is issued first in both clears"
    );
    assert_eq!(
        buckets.at(2, 0).map(|bucket| bucket.round),
        Some(2),
        "an exact match wins over a neighbour"
    );
}

// ---- the CLI keeps the two doors apart ---------------------------------------------------------

#[test]
fn the_cli_has_no_bc_door_into_the_pure_train_path() {
    let cli = include_str!("../../or-ordr-cli/src/main.rs");
    assert!(cli.contains("TrainBc {"), "the BC entry point must exist");
    assert!(
        cli.contains("TrainBcFt {"),
        "the fine-tune entry point must exist"
    );
    assert!(
        cli.contains("let seeded_weights: Option<Vec<f64>> = None;"),
        "`train` must still start from zero"
    );
    // The `train` comment that records the removal quotes the old flag names, so only the *field*
    // shapes are forbidden: a restored option would show up as one of these.
    for forbidden in ["init_policy: Option", "replay_prior: Option"] {
        assert!(!cli.contains(forbidden), "the CLI carries `{forbidden}`");
    }
}
