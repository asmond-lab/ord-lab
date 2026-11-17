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
    train_bc, BcConfig, BucketRanking, OrderMap, ReplayOrder, ReplayTimeline, TimelineBuckets,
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
        bucket_ranking: BucketRanking::Count,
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

// ---- why a decision went unlabelled ------------------------------------------------------------

/// A simulator that can afford nothing: its legal set holds only the two rows every state carries,
/// so the corpus' `h06F` label can never be legal.
struct PoorSim {
    observation: Observation,
    legal: Vec<ActionId>,
}

impl PoorSim {
    fn new() -> Self {
        Self {
            observation: Observation {
                round: 1.0,
                ..Observation::default()
            },
            legal: vec![ActionId::from("noop"), ActionId::from("advance")],
        }
    }
}

impl Sim for PoorSim {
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

#[test]
fn the_report_says_why_each_decision_went_unlabelled() {
    let report = train_bc(
        &mut LinearSoftmaxPolicy::new(),
        &corpus(),
        &config(),
        |_seed| PoorSim::new(),
    )
    .expect("BC run");
    let epoch = &report.epochs[0];
    assert_eq!(epoch.labelled, 0, "nothing mappable is ever legal here");
    let drops = &epoch.label_drops;
    // Exhaustive: every unlabelled decision lands in exactly one drop row.
    assert_eq!(drops.dropped(), epoch.unlabelled);
    assert_eq!(drops.no_bucket, 0, "the corpus bucket always exists");
    assert_eq!(
        drops.bucket_without_mapped_order, 0,
        "round 1's bucket holds `h06F`, which maps"
    );
    assert_eq!(drops.mapped_but_illegal_now, epoch.unlabelled);
    // The state is the culprit here, not the round window: nothing mapped is legal at all.
    assert_eq!(
        drops.mapped_but_illegal_now_without_any_mapped_legal,
        epoch.unlabelled
    );
    assert_eq!(drops.mapped_but_illegal_now_with_other_mapped_legal, 0);
    assert_eq!(drops.corpus_bucket_would_have_labelled, 0);
    assert_eq!(drops.bucket_round, epoch.decisions);
    // And the same rows name where and what: every decision sat in round 1, and round 1's bucket
    // ranked `h06F` (the only mappable order it holds), which this state never offers.
    assert_eq!(
        drops.decisions_by_round,
        std::collections::BTreeMap::from([(1, epoch.decisions)])
    );
    assert_eq!(
        drops.illegal_orders_by_round,
        std::collections::BTreeMap::from([(
            1,
            std::collections::BTreeMap::from([("h06F".to_owned(), epoch.unlabelled)])
        )])
    );
    // And the same rows are what a run writes into its JSON report.
    let json = serde_json::to_value(&report).expect("report json");
    let reported = &json["epochs"][0]["label_drops"];
    assert_eq!(
        reported["mapped_but_illegal_now"].as_u64(),
        Some(epoch.unlabelled as u64)
    );
    assert_eq!(
        reported["mapped_but_illegal_now_without_any_mapped_legal"].as_u64(),
        Some(epoch.unlabelled as u64)
    );
    assert_eq!(reported["no_bucket"].as_u64(), Some(0));
    assert_eq!(
        reported["decisions_by_round"]["1"].as_u64(),
        Some(epoch.decisions as u64)
    );
    assert_eq!(
        reported["illegal_orders_by_round"]["1"]["h06F"].as_u64(),
        Some(epoch.unlabelled as u64)
    );
}

#[test]
fn the_seven_mission_tickets_map_to_the_mission_family() {
    // `war3map.w3u` `h07A`'s `useu` row sells these seven, `war3map.wts` names them 미션 - ... and
    // `YZo` (:8561) spawns the target into the buyer's lane for 60 s. `or-ordr-core::mission`
    // models that purchase, so each order is `mission:<ticket>` -- a mission row, never a shop row
    // (`h06F`-shaped): the ticket is free (`ugol=0`), one in stock (`usma=1`) and spawns a boss
    // rather than a purchase.
    let map = OrderMap::simulator();
    for order in ["H0AO", "H0AP", "H0AQ", "H0AR", "H0AS", "H0AT", "H0AU"] {
        let expected = format!("mission:{order}");
        assert_eq!(
            map.lookup(order).as_deref(),
            Some(expected.as_str()),
            "{order} is a mission purchase"
        );
        assert!(map.action_is_reachable(&expected));
        // The core parses the mapped token into the mission family, so a label built from this row
        // is an action the simulator can actually run.
        let action = or_ordr_core::env::Action::from_token(&expected).expect("the token parses");
        assert_eq!(action.kind, or_ordr_core::env::ActionKind::Mission);
        // No shop row may claim a ticket, and no ticket may name a shop action.
        assert!(!map.action_is_reachable(&format!("buy_{order}")));
    }
    // A rawcode that is not one of the seven stays unmapped even with the mission prefix (`o02D` is
    // 깅's boss, the unit `YZo` spawns), so the family cannot be widened by a typo in a replay.
    assert_eq!(map.lookup("o02D"), None);
    assert!(or_ordr_core::env::Action::from_token("mission:o02D").is_err());
    // The shops the mask really gates stay mapped, so the rows above are not a blanket rewrite.
    assert_eq!(map.lookup("h06F").as_deref(), Some("buy_h06f"));
    assert_eq!(map.lookup("H0B0").as_deref(), Some("buy_rare"));
}

// ---- the CLI keeps the two doors apart ---------------------------------------------------------
#[test]
fn the_cli_has_no_bc_door_into_the_pure_train_path() {
    // `or-ordr-cli` is one crate spread over one module per command family (the grammar in `cli`,
    // the commands in `*_cmd`, the shared gates in `common`), so the scan embeds every source file:
    // a door could otherwise hide in a file this test does not read.
    let cli = concat!(
        include_str!("../../or-ordr-cli/src/main.rs"),
        include_str!("../../or-ordr-cli/src/cli.rs"),
        include_str!("../../or-ordr-cli/src/common.rs"),
        include_str!("../../or-ordr-cli/src/train_cmd.rs"),
        include_str!("../../or-ordr-cli/src/eval_cmd.rs"),
        include_str!("../../or-ordr-cli/src/mlp_cmd.rs"),
        include_str!("../../or-ordr-cli/src/bc_cmd.rs"),
        include_str!("../../or-ordr-cli/src/golden_cmd.rs"),
        include_str!("../../or-ordr-cli/src/audit_cmd.rs"),
        include_str!("../../or-ordr-cli/src/dump_cmd.rs"),
        include_str!("../../or-ordr-cli/src/status_cmd.rs"),
        include_str!("../../or-ordr-cli/src/play.rs"),
    );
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
