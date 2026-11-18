//! The two-headed MLP and its on-disk checkpoint.
//!
//! ```text
//! observation + action  ->  phi(s, a) : [W = 1043]
//!     policy head: phi         -> Linear(1043,128) -> ReLU -> Linear(128,64) -> ReLU -> Linear(64,1) -> logit
//!     value head : mean_a phi  -> Linear(1043,128) -> ReLU -> Linear(128,64) -> ReLU -> Linear(64,1) -> V(s)
//! ```
//!
//! The policy is action-conditioned exactly like the linear lane's: each legal action's logit is
//! scored from its own feature row and the logits are softmaxed over the legal set, so `p(a|s)` is a
//! distribution over the actions the simulator allows and nothing else.
//!
//! The value head needs a *state* vector, which an action-conditioned feature map does not have. Its
//! input here is the mean of the legal rows: the action-conditioned features are an action one-hot
//! plus the shared state scalars, so their mean over the legal set is a state summary that does not
//! depend on the order the simulator lists its actions in. That is a documented choice, not a hidden
//! one — PPO's target is the map's terminal `±1`, and a baseline only has to vary with the
//! observable state.

use burn::backend::{Autodiff, NdArray, Wgpu};
use burn::module::Param;
use burn::nn::{Linear, LinearConfig};
use burn::prelude::*;
use burn::tensor::activation::relu;
use serde::{Deserialize, Serialize};

use or_ordr_learn::{FeatureSchema, FEATURE_WIDTH, SCHEMA_VERSION};

use crate::MlpError;

/// Hidden widths, `1043 -> 128 -> 64 -> 1`.
pub const HIDDEN: [usize; 2] = [128, 64];

/// Marker written into every checkpoint, so a linear (`weights`-shaped) file is refused on purpose.
pub const CHECKPOINT_KIND: &str = "ordr-mlp-policy-value-v1";

/// The CPU backend: rollouts, evaluation and every unit test.
pub type CpuBackend = NdArray;
/// The GPU backend: WGPU (Vulkan on Windows/Linux), no CUDA Toolkit required.
pub type GpuBackend = Wgpu;
/// Autodiff-wrapped CPU backend used by the trainers.
pub type CpuAutodiff = Autodiff<NdArray>;
/// Autodiff-wrapped GPU backend used by the trainers.
pub type GpuAutodiff = Autodiff<Wgpu>;

/// One named parameter slab, in host `f32`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParamRow {
    pub name: String,
    pub shape: Vec<usize>,
    pub values: Vec<f32>,
}

impl ParamRow {
    /// Number of values, checked against the shape on load.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// The policy/value network.
#[derive(Module, Debug)]
pub struct PolicyValueNet<B: Backend> {
    q1: Linear<B>,
    q2: Linear<B>,
    q_out: Linear<B>,
    v1: Linear<B>,
    v2: Linear<B>,
    v_out: Linear<B>,
}

impl<B: Backend> PolicyValueNet<B> {
    /// Fresh initialisation: the framework's small-variance uniform weights, so the mean policy is
    /// uniform over the legal actions.
    pub fn new(device: &Device<B>) -> Self {
        Self {
            q1: LinearConfig::new(FEATURE_WIDTH, HIDDEN[0]).init(device),
            q2: LinearConfig::new(HIDDEN[0], HIDDEN[1]).init(device),
            q_out: LinearConfig::new(HIDDEN[1], 1).init(device),
            v1: LinearConfig::new(FEATURE_WIDTH, HIDDEN[0]).init(device),
            v2: LinearConfig::new(HIDDEN[0], HIDDEN[1]).init(device),
            v_out: LinearConfig::new(HIDDEN[1], 1).init(device),
        }
    }

    /// Rebuild the network from host parameters: a checkpoint load, or the CPU copy of the
    /// trainer's weights.
    pub fn from_params(rows: &[ParamRow], device: &Device<B>) -> Result<Self, MlpError> {
        Ok(Self {
            q1: linear_from(rows, "q1", FEATURE_WIDTH, HIDDEN[0], device)?,
            q2: linear_from(rows, "q2", HIDDEN[0], HIDDEN[1], device)?,
            q_out: linear_from(rows, "q_out", HIDDEN[1], 1, device)?,
            v1: linear_from(rows, "v1", FEATURE_WIDTH, HIDDEN[0], device)?,
            v2: linear_from(rows, "v2", HIDDEN[0], HIDDEN[1], device)?,
            v_out: linear_from(rows, "v_out", HIDDEN[1], 1, device)?,
        })
    }

    /// Legal-action logits, shape `[batch, actions, 1]`, from action-conditioned rows
    /// `[batch, actions, W]`.
    pub fn logits(&self, rows: Tensor<B, 3>) -> Tensor<B, 3> {
        let hidden = relu(self.q1.forward(rows));
        let hidden = relu(self.q2.forward(hidden));
        self.q_out.forward(hidden)
    }

    /// The state value, shape `[batch, 1]`, from a state vector `[batch, W]`.
    pub fn value(&self, state: Tensor<B, 2>) -> Tensor<B, 2> {
        let hidden = relu(self.v1.forward(state));
        let hidden = relu(self.v2.forward(hidden));
        self.v_out.forward(hidden)
    }

    /// Every parameter as a named host slab, in a fixed order.
    pub fn params(&self) -> Vec<ParamRow> {
        let mut rows = Vec::with_capacity(12);
        push_linear(&mut rows, "q1", &self.q1);
        push_linear(&mut rows, "q2", &self.q2);
        push_linear(&mut rows, "q_out", &self.q_out);
        push_linear(&mut rows, "v1", &self.v1);
        push_linear(&mut rows, "v2", &self.v2);
        push_linear(&mut rows, "v_out", &self.v_out);
        rows
    }
}

fn linear_from<B: Backend>(
    rows: &[ParamRow],
    prefix: &str,
    inputs: usize,
    outputs: usize,
    device: &Device<B>,
) -> Result<Linear<B>, MlpError> {
    let weight = find(rows, &format!("{prefix}.weight"))?;
    let bias = find(rows, &format!("{prefix}.bias"))?;
    let expected = vec![inputs, outputs];
    if weight.shape != expected {
        return Err(MlpError::BadShape {
            name: format!("{prefix}.weight"),
            shape: weight.shape.clone(),
            expected,
        });
    }
    if bias.shape != vec![outputs] {
        return Err(MlpError::BadShape {
            name: format!("{prefix}.bias"),
            shape: bias.shape.clone(),
            expected: vec![outputs],
        });
    }
    let weight: Tensor<B, 2> = Tensor::from_data(
        TensorData::new(weight.values.clone(), weight.shape.clone()),
        device,
    );
    let bias: Tensor<B, 1> = Tensor::from_data(
        TensorData::new(bias.values.clone(), bias.shape.clone()),
        device,
    );
    Ok(Linear {
        weight: Param::from_tensor(weight),
        bias: Some(Param::from_tensor(bias)),
    })
}

fn find<'a>(rows: &'a [ParamRow], name: &str) -> Result<&'a ParamRow, MlpError> {
    rows.iter().find(|row| row.name == name).ok_or_else(|| {
        MlpError::BadCheckpoint(format!("checkpoint is missing the parameter {name:?}"))
    })
}

fn push_linear<B: Backend>(rows: &mut Vec<ParamRow>, prefix: &str, layer: &Linear<B>) {
    let weight = layer.weight.val();
    rows.push(ParamRow {
        name: format!("{prefix}.weight"),
        shape: weight.dims().to_vec(),
        values: host_values(weight),
    });
    if let Some(bias) = &layer.bias {
        let bias = bias.val();
        rows.push(ParamRow {
            name: format!("{prefix}.bias"),
            shape: bias.dims().to_vec(),
            values: host_values(bias),
        });
    }
}

/// Read a tensor back to `f32` host memory.
fn host_values<B: Backend, const D: usize>(tensor: Tensor<B, D>) -> Vec<f32> {
    tensor
        .into_data()
        .convert::<f32>()
        .to_vec::<f32>()
        .unwrap_or_default()
}

/// A CPU copy of the policy, used by rollouts and evaluation.
///
/// Rollouts run on the CPU because the simulator is CPU-bound: one `feature_vector` per legal action
/// per decision already dominates, so shipping every decision to the GPU and back would only add
/// round trips. Weights are copied from the device to this network once per update.
pub struct CpuPolicy {
    net: PolicyValueNet<CpuBackend>,
    device: Device<CpuBackend>,
}

impl CpuPolicy {
    pub fn from_params(rows: &[ParamRow]) -> Result<Self, MlpError> {
        let device = Device::<CpuBackend>::default();
        Ok(Self {
            net: PolicyValueNet::<CpuBackend>::from_params(rows, &device)?,
            device,
        })
    }

    pub fn from_checkpoint(checkpoint: &Checkpoint) -> Result<Self, MlpError> {
        Self::from_params(&checkpoint.params)
    }

    /// A freshly initialised CPU policy, for the first update of a run.
    pub fn fresh() -> Result<Self, MlpError> {
        let device = Device::<CpuBackend>::default();
        Ok(Self {
            net: PolicyValueNet::<CpuBackend>::new(&device),
            device,
        })
    }

    pub fn params(&self) -> Vec<ParamRow> {
        self.net.params()
    }

    /// One logit per legal action, from that action's 1,043-wide feature row.
    pub fn logits(&self, rows: &[Vec<f32>]) -> Result<Vec<f32>, MlpError> {
        if rows.is_empty() {
            return Err(MlpError::EmptyActions);
        }
        let width = rows[0].len();
        if width != FEATURE_WIDTH {
            return Err(MlpError::FeatureWidth {
                found: width,
                expected: FEATURE_WIDTH,
            });
        }
        let mut flat = Vec::with_capacity(rows.len() * width);
        for row in rows {
            if row.len() != width {
                return Err(MlpError::FeatureWidth {
                    found: row.len(),
                    expected: width,
                });
            }
            flat.extend_from_slice(row);
        }
        let tensor: Tensor<CpuBackend, 3> =
            Tensor::from_data(TensorData::new(flat, [1, rows.len(), width]), &self.device);
        let logits = self.net.logits(tensor);
        Ok(host_values(logits.reshape([rows.len()])))
    }

    /// `V(s)` for one state summary.
    pub fn value(&self, state: &[f32]) -> Result<f32, MlpError> {
        if state.len() != FEATURE_WIDTH {
            return Err(MlpError::FeatureWidth {
                found: state.len(),
                expected: FEATURE_WIDTH,
            });
        }
        let tensor: Tensor<CpuBackend, 2> = Tensor::from_data(
            TensorData::new(state.to_vec(), [1, FEATURE_WIDTH]),
            &self.device,
        );
        let value = host_values(self.net.value(tensor).reshape([1]));
        Ok(value.first().copied().unwrap_or(0.0))
    }
}

/// Mean of the legal feature rows: the value head's state input.
pub fn state_summary(rows: &[Vec<f32>]) -> Vec<f32> {
    if rows.is_empty() {
        return vec![0.0; FEATURE_WIDTH];
    }
    let width = rows[0].len();
    let mut mean = vec![0.0f32; width];
    for row in rows {
        for (slot, value) in mean.iter_mut().zip(row.iter()) {
            *slot += *value;
        }
    }
    let n = rows.len() as f32;
    for slot in &mut mean {
        *slot /= n;
    }
    mean
}

/// Where a checkpoint came from. Recorded, never guessed from the file name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrainProvenance {
    pub command: String,
    pub difficulty: String,
    /// The episode mode the rollout drove: `off` or `isekai`. The flag changes which actions the
    /// map offers (`isekai_gamble`, the A0MA exchange), so an `off` checkpoint is not the same
    /// artefact as an `isekai` one and an eval has to be run in the mode its policy learned.
    /// `#[serde(default)]` keeps every checkpoint written before the field loadable, and an empty
    /// value says the run did not record it.
    #[serde(default)]
    pub mode: String,
    pub seed_start: u64,
    pub episodes: usize,
    pub updates: usize,
    /// The clone (behaviour-cloning warm start) this policy began from, when it began from one:
    /// episodes replayed, and the passes over that corpus. Zero means the policy was learned from
    /// the reward alone, which is what a `train-mlp` run without `--bc-dataset` is.
    #[serde(default)]
    pub bc_episodes: usize,
    #[serde(default)]
    pub bc_epochs: usize,
    /// The action-log file the clone replayed, when the run named one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bc_dataset: Option<String>,
    /// The checkpoint this run continued from (`--init`), when it continued from one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub init_checkpoint: Option<String>,
    pub device: String,
    pub created_unix_s: u64,
    /// `true` when the run bypassed the fidelity gate (`--allow-open-gates`): the numbers describe
    /// the pipeline, not the map, and the checkpoint is not promotion evidence. `#[serde(default)]`
    /// keeps every earlier checkpoint loadable.
    #[serde(default)]
    pub diagnostic_only: bool,
    /// The update whose weights this file holds, when it is the best-measured checkpoint of its run
    /// rather than the last one: `0` is the run's starting point (the `--init` policy or the BC warm
    /// start), `n` is after update `n`. `updates` still describes the whole run, so the file reads as
    /// "update 5 of a 20-update run". `None` only on a file whose run measured nothing
    /// (`--best-seeds 0`) and on every checkpoint written before this field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best_update: Option<usize>,
    /// What "best" was measured on, written together with [`Self::best_update`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best_selection: Option<SelectionRecord>,
}

/// One selection score, as a checkpoint records it: the band it was measured on and what it found.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SelectionRecord {
    pub seed_start: u64,
    pub episodes: usize,
    pub clears: usize,
    pub wins: usize,
    pub mean_rounds: f64,
}

impl TrainProvenance {
    pub fn now(command: &str) -> Self {
        let created_unix_s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or(0);
        Self {
            command: command.to_owned(),
            difficulty: String::new(),
            mode: String::new(),
            seed_start: 0,
            episodes: 0,
            updates: 0,
            bc_episodes: 0,
            bc_epochs: 0,
            bc_dataset: None,
            init_checkpoint: None,
            device: "cpu".to_owned(),
            created_unix_s,
            diagnostic_only: false,
            best_update: None,
            best_selection: None,
        }
    }
}

/// The on-disk policy/value checkpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub kind: String,
    pub schema_version: u32,
    pub feature_width: usize,
    pub feature_sha256: String,
    pub hidden: Vec<usize>,
    pub params: Vec<ParamRow>,
    pub provenance: TrainProvenance,
}

impl Checkpoint {
    pub fn new(params: Vec<ParamRow>, provenance: TrainProvenance) -> Self {
        Self {
            kind: CHECKPOINT_KIND.to_owned(),
            schema_version: SCHEMA_VERSION,
            feature_width: FEATURE_WIDTH,
            feature_sha256: FeatureSchema::v28().fingerprint(),
            hidden: HIDDEN.to_vec(),
            params,
            provenance,
        }
    }

    /// Refuse a checkpoint whose feature schema is not the one this binary scores against.
    ///
    /// A linear checkpoint has `weights` and no `params`, so it fails to parse and is refused as a
    /// bad checkpoint rather than silently training a policy from the wrong numbers.
    pub fn from_json(text: &str) -> Result<Self, MlpError> {
        let checkpoint: Self = serde_json::from_str(text)
            .map_err(|error| MlpError::BadCheckpoint(error.to_string()))?;
        checkpoint.validate()?;
        Ok(checkpoint)
    }

    pub fn validate(&self) -> Result<(), MlpError> {
        if self.kind != CHECKPOINT_KIND {
            return Err(MlpError::BadCheckpointKind {
                expected: CHECKPOINT_KIND,
                found: self.kind.clone(),
            });
        }
        let expected = FeatureSchema::v28().fingerprint();
        if self.feature_sha256 != expected {
            return Err(MlpError::SchemaMismatch {
                expected,
                found: self.feature_sha256.clone(),
            });
        }
        if self.feature_width != FEATURE_WIDTH {
            return Err(MlpError::FeatureWidth {
                found: self.feature_width,
                expected: FEATURE_WIDTH,
            });
        }
        if self.hidden != HIDDEN.to_vec() {
            return Err(MlpError::BadShape {
                name: "hidden".to_owned(),
                shape: self.hidden.clone(),
                expected: HIDDEN.to_vec(),
            });
        }
        for row in &self.params {
            let expected_len: usize = row.shape.iter().product();
            if expected_len != row.values.len() {
                return Err(MlpError::BadShape {
                    name: row.name.clone(),
                    shape: row.shape.clone(),
                    expected: vec![row.values.len()],
                });
            }
        }
        // Rebuild the network once so a malformed set of slabs is refused at load, not mid-run.
        let device = Device::<CpuBackend>::default();
        PolicyValueNet::<CpuBackend>::from_params(&self.params, &device)?;
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, MlpError> {
        Ok(serde_json::to_string(self)?)
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), MlpError> {
        std::fs::write(path, self.to_json()?)?;
        Ok(())
    }

    pub fn load(path: &std::path::Path) -> Result<Self, MlpError> {
        Self::from_json(&std::fs::read_to_string(path)?)
    }

    /// `|θ|` over every slab: the first thing to look at when a run diverges.
    pub fn params_l2(&self) -> f64 {
        self.params
            .iter()
            .flat_map(|row| row.values.iter())
            .map(|value| f64::from(*value) * f64::from(*value))
            .sum::<f64>()
            .sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_net_scores_every_legal_action_and_the_value_head_is_scalar() {
        let policy = CpuPolicy::fresh().expect("fresh");
        let rows = vec![vec![0.0f32; FEATURE_WIDTH]; 4];
        let logits = policy.logits(&rows).expect("logits");
        assert_eq!(logits.len(), 4);
        assert!(logits.iter().all(|value| value.is_finite()));
        let value = policy.value(&vec![0.0f32; FEATURE_WIDTH]).expect("value");
        assert!(value.is_finite());
    }

    #[test]
    fn an_empty_legal_set_is_refused() {
        let policy = CpuPolicy::fresh().expect("fresh");
        assert_eq!(policy.logits(&[]).unwrap_err(), MlpError::EmptyActions);
    }

    #[test]
    fn a_row_of_the_wrong_width_is_refused() {
        let policy = CpuPolicy::fresh().expect("fresh");
        let error = policy.logits(&[vec![0.0f32; 7]]).unwrap_err();
        assert!(matches!(error, MlpError::FeatureWidth { found: 7, .. }));
    }

    #[test]
    fn the_checkpoint_round_trips_through_json() {
        let policy = CpuPolicy::fresh().expect("fresh");
        let checkpoint = Checkpoint::new(policy.params(), TrainProvenance::now("test"));
        let text = checkpoint.to_json().expect("json");
        let loaded = Checkpoint::from_json(&text).expect("load");
        assert_eq!(checkpoint, loaded);
        assert_eq!(
            loaded
                .params
                .iter()
                .map(|row| row.name.clone())
                .collect::<Vec<_>>(),
            vec![
                "q1.weight",
                "q1.bias",
                "q2.weight",
                "q2.bias",
                "q_out.weight",
                "q_out.bias",
                "v1.weight",
                "v1.bias",
                "v2.weight",
                "v2.bias",
                "v_out.weight",
                "v_out.bias",
            ]
        );
        let reloaded = CpuPolicy::from_checkpoint(&loaded).expect("cpu policy");
        let rows = vec![vec![1.0f32; FEATURE_WIDTH]; 3];
        assert_eq!(
            policy.logits(&rows).expect("a"),
            reloaded.logits(&rows).expect("b"),
            "a round trip must not change a single logit"
        );
    }

    #[test]
    fn a_checkpoint_with_a_foreign_feature_schema_is_refused() {
        let policy = CpuPolicy::fresh().expect("fresh");
        let mut checkpoint = Checkpoint::new(policy.params(), TrainProvenance::now("test"));
        checkpoint.feature_sha256 = "0".repeat(64);
        assert!(matches!(
            checkpoint.validate(),
            Err(MlpError::SchemaMismatch { .. })
        ));
    }

    #[test]
    fn a_linear_checkpoint_is_refused_as_a_bad_checkpoint() {
        let text = serde_json::json!({"weights": [0.0, 1.0], "dim": 2}).to_string();
        assert!(matches!(
            Checkpoint::from_json(&text),
            Err(MlpError::BadCheckpoint(_))
        ));
    }

    #[test]
    fn the_state_summary_is_the_mean_of_the_legal_rows() {
        let mut a = vec![0.0f32; FEATURE_WIDTH];
        let mut b = vec![0.0f32; FEATURE_WIDTH];
        a[0] = 2.0;
        b[0] = 4.0;
        let mean = state_summary(&[a, b]);
        assert!((mean[0] - 3.0).abs() < 1e-6);
        assert!(mean[1..].iter().all(|value| *value == 0.0));
    }
}
