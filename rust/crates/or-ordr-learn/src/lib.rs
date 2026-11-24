//! The ord-lab learner: linear softmax policy, REINFORCE, and the six-stage curriculum.
//!
//! The policy is deliberately small: one `f64` per feature slot, no matrix crate. Add one only when
//! a lane proves the dense representation is the bottleneck.
//!
//! The crate is self-contained: the oracle's feature schema, action catalogue, recipe costs, unit
//! stats and upgrade bonuses are embedded as generated data (`data/learner_v28.json`) so the
//! learner never reads simulator internals. The only simulator dependency is the [`sim::Sim`]
//! trait, which the episode/environment lane implements.

#![forbid(unsafe_code)]

pub mod backend;
pub mod bc;
pub mod cem;
pub mod curriculum;
pub mod eval;
pub mod linear;
pub mod reinforce;
pub mod replay_prior;
pub mod sha256;
pub mod sim;
pub mod stall;

use thiserror::Error;

pub use backend::{backend_status, BackendStatus, Stub as BackendStub};
pub use bc::{
    collect_rollouts, estimated_round, train_bc, BcConfig, BcEpochReport, BcReport, BcRollout,
    MatchedOrderStats, OrderMap, ReplayOrder, ReplayTimeline, RoundBucket, TimelineBuckets,
    DEFAULT_ADVANCE_RESERVE, DEFAULT_BC_DECISIONS, DEFAULT_BC_EPOCHS, DEFAULT_BC_LEARNING_RATE,
    DEFAULT_BUCKET_WINDOW, EXTENDED_ABILITY_ORDERS,
};
pub use curriculum::{
    can_promote, default_preflight, evaluate_stage, frontier, frontier_with, require_stage_ready,
    run_curriculum, stage_gaps, unit_count_zero, unit_count_zero_live, unit_count_zero_map,
    validate_seeds, AuditPreflight, ClosedPreflight, CurriculumError, CurriculumOutcome,
    DifficultyLabel, EpisodeOutcome, FamilyGap, Fidelity, Preflight, PreflightRefused, Purpose,
    SeedRow, Stage, StageEvaluation, StageRecord, HOLDOUT_SEEDS, THRESHOLD,
};
pub use eval::{
    require_ordered_start, require_prior_stages_passed, requirement_threshold, run_eval,
    run_eval_jsonl, run_training, status_from_logs, summaries_from_log, validate_eval_seeds,
    validate_train_seeds, verify_log, EpisodeRecord, EvalLine, EvalSpec, OrderDecision, PassReport,
    Selection, StatusLog, StatusReport, StatusRow, StatusVerdict, SummaryRecord, TrainSpec,
    VerifyReport, LOG_SCHEMA_VERSION, NIGHTMARE_THRESHOLD, UNORDERED_WARNING,
};
pub use linear::{
    action_cost, action_dependent_slots, action_supported, army_demand, army_depth_deep,
    army_depth_max, army_potential, army_power, army_strong, army_top, compute_state_features,
    feature_index, feature_vector, feature_vector_with_state, feature_vector_with_state_str,
    fill_action_slots_with_state, fill_feature_vector_with_state, fill_state_features, line_limit,
    prioritize, python_schema_json, research_benefits_army, schema_names, schema_sha256,
    shown_damage, ActionId,
    Checkpoint, FeatureSchema, LinearSoftmaxPolicy, Observation, QuestSlot, ReplayBuildPlanSet,
    StateFeatures, UnitObs, FEATURE_WIDTH, SCHEMA_VERSION, STATE_SCALARS,
};
pub use reinforce::{
    discounted_return, reinforce_batch, rollout, rollout_argmax, step_advantage, step_return,
    AdvantageScale, Baseline, EpisodeRollout, EpisodeTrace, ReinforceConfig, ReinforceUpdate,
    Transition, DEFAULT_DISCOUNT, LEARNING_RATE, UPDATE_DEFAULT_LEARNING_RATE,
};
pub use sim::{BanditSim, Lcg, Sim, StepInfo, StepResult};
pub use stall::{DecisionKey, LoopWatch, Verdict, MAX_TAKES};

/// Errors shared by the learner's components.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LearnError {
    #[error("the legal action list is empty")]
    EmptyActions,
    #[error("feature vector has {features} values but the schema has {schema}")]
    FeatureMismatch { features: usize, schema: usize },
    #[error("policy has {actions} actions but {weights} weight values")]
    ActionMismatch { actions: usize, weights: usize },
    #[error("action index {index} is out of range for {actions} actions")]
    ActionIndex { index: usize, actions: usize },
    #[error("weight vector has {weights} values but the schema has {schema}")]
    Dimension { weights: usize, schema: usize },
    #[error("the gradient update produced non-finite weights; the previous weights were restored")]
    NonFiniteWeights,
    #[error("checkpoint could not be read: {0}")]
    BadCheckpoint(String),
    #[error("checkpoint schema does not match (expected sha256 {expected}, found {found})")]
    SchemaMismatch { expected: String, found: String },
    #[error("seed {seed} refused: {reason}")]
    SeedRefused { seed: u64, reason: String },
    #[error("episodes must be >= 1, got {0}")]
    BadEpisodeCount(usize),
    #[error("passes must be >= 1, got {0}")]
    BadPassCount(usize),
    #[error("discount must be in (0, 1], got {0}")]
    BadDiscount(String),
    #[error("the eval log could not be serialised: {0}")]
    Serialization(String),
    #[error(
        "difficulty {target} refused: lower stage {prior} has no passing evaluation ({detail})"
    )]
    PriorStageNotPassed {
        target: u8,
        prior: u8,
        detail: String,
    },
    #[error("eval log refused: {0}")]
    BadLog(String),
    /// A replay corpus that cannot supervise a run: no order at all, or no order the simulator has
    /// an action for. Separate from [`LearnError::Contract`] because the corpus is an input, not a
    /// rule violation (`bc::train_bc`).
    #[error("replay corpus refused: {0}")]
    Replay(String),
    /// A learning-contract violation (FOUNDATION 2026-11-15): shaping, a non-zero initial policy,
    /// a skipped ordering gate, or a non-win/loss training return.
    #[error("learning contract refused: {0}")]
    Contract(String),
}
