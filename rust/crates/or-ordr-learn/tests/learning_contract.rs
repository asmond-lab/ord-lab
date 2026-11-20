//! FOUNDATION 2026-11-15 learning contract, enforced in code.
//!
//! 1. Reward is the map's win/loss only: a shaped training return is refused, and CEM fitness is
//!    `(unit-count-0 clears, wins)` with no other term.
//! 2. Training starts from zero: a CEM initial mean (hand/encoded/replay prior) is refused.
//! 3. The difficulty ordering gate cannot be skipped, and a prior stage only counts when it was
//!    judged on the exact final holdout `3000..=3019` and was not an unordered run.
//! 4. Seed bands: train `2000..3000`, model selection `4000..4020`, final holdout `3000..3020`;
//!    `0..300`, `500..700`, `10000..10300` are refused everywhere.
//! 5. The observation feature list is stable and documented
//!    (`rust/notes/OBSERVATION_FEATURES_20261115.md`); any change must update the pin here.
//!
//! These tests run in the default build. The `diagnostic` feature relaxes rules 1-3 for offline
//! diagnosis only, so this file is skipped under it.
#![cfg(not(feature = "diagnostic"))]

use or_ordr_core::episode::Difficulty;
use or_ordr_learn::cem::CemConfig;
use or_ordr_learn::curriculum::{
    FORBIDDEN_SEED_RANGES, HOLDOUT_END_EXCLUSIVE, HOLDOUT_START, SELECTION_SPLIT, TRAIN_SPLIT,
    VALIDATION_SPLIT,
};
use or_ordr_learn::eval::{cem_score, run_cem_training, run_training_capped, VALIDATION_BAND};
use or_ordr_learn::{
    require_ordered_start, require_prior_stages_passed, validate_eval_seeds, validate_train_seeds,
    ActionId, BanditSim, FeatureSchema, LearnError, LinearSoftmaxPolicy, Observation,
    ReinforceConfig, Selection, Sim, StepInfo, StepResult, SummaryRecord, TrainSpec,
    FEATURE_WIDTH, LOG_SCHEMA_VERSION, THRESHOLD,
};

/// Pinned `FeatureSchema::v28().fingerprint()`. The list it hashes is written out in
/// `rust/notes/OBSERVATION_FEATURES_20261115.md`. Changing an observation feature is a contract
/// change: update the note, this pin and the width together, and re-audit for leaks.
const PINNED_FEATURE_FINGERPRINT: &str =
    "3857a5ed4a6501b260ebdb9d05d2c6e531d11cd6eaf7de3c74f21494c50b2e57";
const PINNED_FEATURE_COUNT: usize = 1114;

fn train_spec(seeds: Vec<u64>, initial_mean: Option<Vec<f64>>) -> TrainSpec {
    TrainSpec {
        difficulty: Difficulty::Easy,
        seeds,
        passes: 1,
        max_steps: 4,
        config: ReinforceConfig::default(),
        initial_mean,
    }
}

fn small_cem() -> CemConfig {
    CemConfig {
        population: 2,
        episodes_per_candidate: 2,
        ..CemConfig::default()
    }
}

fn summary(difficulty_id: u8, seed_start: u64, episodes: usize, unordered: bool) -> SummaryRecord {
    let clears = episodes; // a perfect pass, so only the seed band / ordering can refuse it
    SummaryRecord {
        schema: LOG_SCHEMA_VERSION,
        backend: "ordr".to_owned(),
        profile_requested: "autonomous".to_owned(),
        profile_ran: "autonomous".to_owned(),
        difficulty: "fixture".to_owned(),
        difficulty_id,
        seed_start,
        episodes,
        clears,
        clear_rate: 1.0,
        win_rate: 1.0,
        mean_rounds: 1.0,
        threshold: THRESHOLD,
        passes_threshold: true,
        forbidden_ranges: [[0, 299], [500, 699], [10000, 10299]],
        golden_sha256: "0".repeat(64),
        map_sha256: "0".repeat(64),
        evidence_sha256: "0".repeat(64),
        catalog_census: [35, 9, 19, 2],
        unordered,
        mode: if difficulty_id >= 5 {
            "isekai".to_owned()
        } else {
            "off".to_owned()
        },
        diagnostic_only: false,
        selection: "sample".to_owned(),
        created_unix_s: 0,
    }
}

/// A one-step simulator whose terminal reward is a shaped value, not win/loss.
struct ShapedSim;

impl Sim for ShapedSim {
    fn observe(&mut self) -> Observation {
        Observation::default()
    }
    fn legal_actions(&mut self) -> Vec<ActionId> {
        vec![ActionId::from("advance")]
    }
    fn step(&mut self, _action: ActionId) -> StepResult {
        StepResult {
            reward: 0.37,
            done: true,
            info: StepInfo {
                accepted: true,
                won: false,
                lost: true,
            },
        }
    }
    fn reset(&mut self, _seed: u64) {}
}

// ---- rule 1: win/loss reward only -------------------------------------------------------------

#[test]
fn a_shaped_training_return_is_refused() {
    let mut policy = LinearSoftmaxPolicy::new();
    let error = run_training_capped(&mut policy, &train_spec(vec![2000, 2001], None), 4, |_| {
        ShapedSim
    })
    .unwrap_err();
    assert!(matches!(error, LearnError::Contract(_)), "{error:?}");
}

#[test]
fn a_win_loss_training_return_is_accepted() {
    let mut policy = LinearSoftmaxPolicy::new();
    run_training_capped(&mut policy, &train_spec(vec![2000, 2001], None), 4, |_| {
        BanditSim::new()
    })
    .expect("a +1/0 reward trains");
}

#[test]
fn shaped_cem_fitness_is_refused() {
    let error = run_cem_training(&train_spec(vec![2000], None), &small_cem(), 1, true, |_| {
        BanditSim::new()
    })
    .unwrap_err();
    assert!(matches!(error, LearnError::Contract(_)), "{error:?}");
}

#[test]
fn cem_fitness_is_exactly_the_clears_then_wins_rank() {
    // With n seeds the score is (strict*(n+1) + wins) / (n*(n+1)): multiplying back must give an
    // integer, i.e. there is no fractional tie-break term (boss damage, rounds, shaped return).
    let seeds = [2000u64, 2001, 2002, 2003];
    let n = seeds.len() as f64;
    for scale in [0.0, 1.0, -1.0] {
        let weights = vec![scale; FEATURE_WIDTH];
        let score = cem_score(
            &weights,
            &seeds,
            4,
            Difficulty::Easy,
            Selection::Argmax,
            &|_seed: u64| BanditSim::new(),
        )
        .expect("score");
        let scaled = score * n * (n + 1.0);
        assert!(
            (scaled - scaled.round()).abs() < 1e-9,
            "fitness {score} carries a non-rank term"
        );
    }
}

// ---- rule 2: zero init only --------------------------------------------------------------------

#[test]
fn a_cem_initial_mean_is_refused() {
    let prior = vec![0.5; FEATURE_WIDTH];
    let error = run_cem_training(
        &train_spec(vec![2000], Some(prior)),
        &small_cem(),
        1,
        false,
        |_| BanditSim::new(),
    )
    .unwrap_err();
    assert!(matches!(error, LearnError::Contract(_)), "{error:?}");
}

#[test]
fn a_zero_init_cem_run_on_train_seeds_is_accepted() {
    run_cem_training(&train_spec(vec![2000, 2001], None), &small_cem(), 1, false, |_| {
        BanditSim::new()
    })
    .expect("zero-init CEM on train seeds runs");
}

// ---- rule 3: ordering gate ---------------------------------------------------------------------

#[test]
fn the_ordering_gate_cannot_be_skipped() {
    for difficulty in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
        let error = require_ordered_start(difficulty, None, true).unwrap_err();
        assert!(matches!(error, LearnError::Contract(_)), "{difficulty:?}: {error:?}");
    }
    // Without a prior log, Normal is refused by the ordering itself.
    assert!(require_ordered_start(Difficulty::Normal, None, false).is_err());
}

#[test]
fn a_prior_stage_counts_only_when_judged_on_the_holdout() {
    let holdout = (HOLDOUT_END_EXCLUSIVE - HOLDOUT_START) as usize;
    assert!(
        require_prior_stages_passed(Difficulty::Normal, &[summary(1, 3000, holdout, false)])
            .is_ok()
    );
    for (start, episodes, unordered, why) in [
        (2000u64, holdout, false, "train seeds"),
        (4000, holdout, false, "selection seeds"),
        (3000, 10, false, "a partial holdout"),
        (3000, 100, false, "beyond the holdout"),
        (3000, holdout, true, "an unordered run"),
    ] {
        let result = require_prior_stages_passed(
            Difficulty::Normal,
            &[summary(1, start, episodes, unordered)],
        );
        assert!(
            matches!(result, Err(LearnError::PriorStageNotPassed { .. })),
            "{why} must not admit Normal: {result:?}"
        );
    }
}

// ---- rule 4: seed bands ------------------------------------------------------------------------

#[test]
fn the_seed_bands_are_the_contract() {
    assert_eq!(TRAIN_SPLIT, 2000..3000);
    assert_eq!(SELECTION_SPLIT, 4000..4020);
    assert_eq!(HOLDOUT_START..HOLDOUT_END_EXCLUSIVE, 3000..3020);
    assert_eq!(VALIDATION_SPLIT, 3000..3020);
    assert_eq!(VALIDATION_BAND.to_vec(), (4000..4020).collect::<Vec<u64>>());
    assert_eq!(FORBIDDEN_SEED_RANGES, [0..300, 500..700, 10000..10300]);
}

#[test]
fn training_accepts_only_train_seeds() {
    for seed in [2000u64, 2500, 2999] {
        assert!(validate_train_seeds(&[seed]).is_ok(), "{seed}");
    }
    for seed in [0u64, 299, 500, 600, 699, 1999, 3000, 3019, 4000, 4019, 10000, 10299] {
        assert!(validate_train_seeds(&[seed]).is_err(), "{seed} must not be trained on");
    }
    let error = run_cem_training(&train_spec(vec![3000], None), &small_cem(), 1, false, |_| {
        BanditSim::new()
    })
    .unwrap_err();
    assert!(matches!(error, LearnError::SeedRefused { .. }), "{error:?}");
    let mut policy = LinearSoftmaxPolicy::new();
    let error = run_training_capped(&mut policy, &train_spec(vec![4000], None), 4, |_| {
        BanditSim::new()
    })
    .unwrap_err();
    assert!(matches!(error, LearnError::SeedRefused { .. }), "{error:?}");
}

#[test]
fn contaminated_seeds_are_refused_for_evaluation() {
    for seed in [0u64, 299, 500, 619, 699, 10000, 10299] {
        assert!(validate_eval_seeds(&[seed]).is_err(), "{seed}");
    }
    for seed in [3000u64, 3019, 4000, 4019] {
        assert!(validate_eval_seeds(&[seed]).is_ok(), "{seed}");
    }
}

// ---- rule 5: observation feature list ----------------------------------------------------------

#[test]
fn the_observation_feature_list_is_pinned() {
    let schema = FeatureSchema::v28();
    assert_eq!(schema.len(), FEATURE_WIDTH);
    assert_eq!(schema.len(), PINNED_FEATURE_COUNT);
    assert_eq!(schema.fingerprint(), PINNED_FEATURE_FINGERPRINT);
    let mut seen = std::collections::BTreeSet::new();
    for name in &schema.names {
        assert!(seen.insert(name.as_str()), "duplicate feature {name}");
    }
}

/// Writes the documented list: `cargo test -p or-ordr-learn --test learning_contract -- --ignored`
/// prints one `index<TAB>name` row per feature.
#[test]
#[ignore = "documentation dump, run on demand"]
fn dump_observation_feature_list() {
    let schema = FeatureSchema::v28();
    println!("fingerprint\t{}", schema.fingerprint());
    for (index, name) in schema.names.iter().enumerate() {
        println!("{index}\t{name}");
    }
}

// ---- rule 6: hand-policy code is quarantined -----------------------------------------------------

/// Examples that may build without `diagnostic`: they construct no policy and no shaped return.
const UNGATED_EXAMPLES: [&str; 1] = ["skin_ft_abilities"];

#[test]
fn every_policy_example_requires_the_diagnostic_feature() {
    let manifest = include_str!("../Cargo.toml").replace("\r\n", "\n");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut gated = 0usize;
    for entry in std::fs::read_dir(&dir).expect("examples dir") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).expect("stem").to_owned();
        let source = std::fs::read_to_string(&path).expect("example source");
        let needle = format!("name = \"{stem}\"\nrequired-features = [\"diagnostic\"]");
        if UNGATED_EXAMPLES.contains(&stem.as_str()) {
            for marker in ["with_weights", "initial_mean", "shaping", "rank_of", "priority"] {
                assert!(!source.contains(marker), "ungated example {stem} uses {marker}");
            }
            continue;
        }
        assert!(manifest.contains(&needle), "example {stem} must require the diagnostic feature");
        gated += 1;
    }
    assert!(gated >= 14, "only {gated} examples gated");
}

#[test]
fn the_cli_train_path_has_no_prior_shaping_or_designer_scope() {
    // The CLI is one crate over one module per command family, so every source file is embedded:
    // a restored flag or a hand-written start could otherwise sit in a file this test cannot see.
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
    for forbidden in [
        "init_policy: Option",
        "replay_prior: Option",
        "allow_unordered: bool",
        "shaping: bool,",
        "replay_prior::prior_policy",
        "action.as_str() == \"open_wisp\"",
    ] {
        assert!(!cli.contains(forbidden), "the CLI still carries `{forbidden}`");
    }
    assert!(cli.contains("let search_slots: Option<Vec<usize>> = None;"));
    assert!(cli.contains("let seeded_weights: Option<Vec<f64>> = None;"));
    for module in ["priority_encode", "wisp_probe", "family_cem", "cem_bootstrap"] {
        assert!(!cli.contains(module), "the CLI references the diagnostic example {module}");
    }
}
