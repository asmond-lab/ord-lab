//! The GPU-accelerated MLP policy/value lane.
//!
//! The linear lane (`or-ordr-learn`) puts one `f64` on each of the 1,045 action-conditioned feature
//! slots and learns it with REINFORCE or CEM. This crate adds a **neural** lane beside it, without
//! touching the linear one:
//!
//! * a two-hidden-layer LayerNorm MLP (`1045 -> 512 -> 256 -> 1`) scores each legal action,
//!   softmaxed over the legal set, plus a value head `V(s)` for PPO's advantage;
//! * rollouts stay on the CPU (the simulator is CPU-bound and embarrassingly parallel), and the
//!   gradient updates run on the GPU when one is present;
//! * behaviour cloning (cross-entropy on a recorded action log) is available as an opt-in warm
//!   start before PPO.
//!
//! # What this lane does NOT change
//!
//! The learning contract in `or-ordr-learn/tests/learning_contract.rs` still holds for this lane:
//!
//! * the environment reward is the map's terminal `+1` clear / defeat and nothing else; there is
//!   no shaping term anywhere in the PPO objective (an entropy *regulariser* is available and is
//!   `0.0` by default, because it is not a reward). Since 2026-11-19 a defeat is paid by its depth
//!   — `-1.0` at round 0 rising to `-0.2` at round 66 (`ppo::defeat_reward`) — which is still one
//!   terminal scalar per episode and no per-step term, and keeps every defeat below every clear;
//! * training and evaluation seeds are the same bands (`2000..3000` train, `3000..3020` holdout), and
//!   the CLI refuses anything else;
//! * the difficulty ordering gate is the same one (`require_ordered_start`).
//!
//! # Why the MLP starts from a random initialisation
//!
//! The linear lane's "zero policy" rule exists because a CEM search restarted from a hand, encoded
//! or replay-derived mean is a designer prior. A zero-weight MLP is not the same object: with
//! `ReLU` hidden layers every weight gradient through the first layer is exactly zero, so a
//! zero-initialised MLP cannot leave the uniform policy at all. This lane therefore uses the
//! framework's small-variance random initialisation, whose mean policy is uniform over the legal
//! actions, and keeps every *policy* prior out: no hand weights, no encoded table, no replay
//! checkpoint unless the caller explicitly asks for BC pretraining.
//!
//! # Devices
//!
//! [`device::DeviceRequest`] resolves `auto | gpu | cpu`. `gpu` is the WGPU backend, which reaches
//! the RTX 3080 Ti through Vulkan/DX12 on Windows without a CUDA Toolkit, and `cpu` is the pure-Rust
//! `NdArray` backend used by CI and by every unit test.

#![forbid(unsafe_code)]

pub mod batch;
pub mod bc;
pub mod device;
pub mod eval;
pub mod fast_train;
pub mod gpu_train;
pub mod net;
pub mod ppo;
pub mod probe;
pub mod stats;

use thiserror::Error;

pub use batch::{
    argmax, build_factored_payload_into, build_factored_soft_payload_into, build_soft_payload_into,
    decision_features, log_prob_of, minibatch_chunks, sample_index, softmax, softmax_into,
    FeatureRows, Payload, SoftBcSample, StepSample,
};
pub use fast_train::HostTrainer;
pub use bc::{
    load_action_log, train_bc, train_replay_dagger, write_action_log, ActionLog, BcConfig,
    BcReport, ReplayDaggerConfig, ReplayDaggerEpoch, ReplayDaggerReport,
    DEFAULT_MAX_PURE_ADVANCE_FRAC,
};
pub use device::{resolve_device, DeviceRequest, ResolvedDevice};
pub use eval::{run_eval, EvalReport, EvalSpec, MlEpisodeReport};
pub use net::{
    Checkpoint, CpuPolicy, ParamRow, PolicyScratch, PolicyValueNet, SelectionRecord, TrainProvenance,
    CHECKPOINT_KIND, HIDDEN,
};
pub use ppo::{
    clears_with_interval, compute_gae, score_argmax_band, train_ppo, BestSelection, MlpTrainSpec, PpoConfig, PpoReport, PpoSelectionReport,
    PpoUpdateReport, SelectionScore, SelectionSpec, TrainHooks, TrainOutcome,
};

/// Errors raised by the MLP lane.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MlpError {
    #[error("the legal action list is empty")]
    EmptyActions,
    #[error("the checkpoint kind is {found:?}, expected {expected:?}")]
    BadCheckpointKind {
        expected: &'static str,
        found: String,
    },
    #[error("checkpoint could not be read: {0}")]
    BadCheckpoint(String),
    #[error("parameter {name} has shape {shape:?}, expected {expected:?}")]
    BadShape {
        name: String,
        shape: Vec<usize>,
        expected: Vec<usize>,
    },
    #[error("checkpoint schema does not match (expected sha256 {expected}, found {found})")]
    SchemaMismatch { expected: String, found: String },
    #[error("feature rows are {found} wide, the schema is {expected}")]
    FeatureWidth { found: usize, expected: usize },
    #[error("{0}")]
    Config(String),
    #[error("the WGPU backend is not available on this machine: {0}")]
    GpuUnavailable(String),
    #[error("the {backend} backend reported: {message}")]
    Backend { backend: String, message: String },
    #[error("nothing to train on: {0}")]
    NoSamples(String),
    #[error("{0}")]
    Learn(#[from] or_ordr_learn::LearnError),
    #[error("io: {0}")]
    Io(String),
    #[error("json: {0}")]
    Json(String),
}

impl From<std::io::Error> for MlpError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

impl From<serde_json::Error> for MlpError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error.to_string())
    }
}
