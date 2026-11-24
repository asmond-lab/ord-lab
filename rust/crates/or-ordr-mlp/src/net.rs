//! The two-headed MLP and its on-disk checkpoint.
//!
//! ```text
//! observation + action  ->  phi(s, a) : [W = 1045]
//!     policy head: phi         -> Linear(1045,512) -> LayerNorm(512) -> ReLU -> Linear(512,256) -> LayerNorm(256) -> ReLU -> Linear(256,1) -> logit
//!     value head : mean_a phi  -> Linear(1045,512) -> LayerNorm(512) -> ReLU -> Linear(512,256) -> LayerNorm(256) -> ReLU -> Linear(256,1) -> V(s)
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
use burn::nn::{LayerNorm, LayerNormConfig, Linear, LinearConfig};
use burn::prelude::*;
use burn::tensor::activation::relu;
use serde::{Deserialize, Serialize};

use or_ordr_learn::{FeatureSchema, FEATURE_WIDTH, SCHEMA_VERSION};

use crate::batch::FeatureRows;
use crate::MlpError;

/// Hidden widths, `1045 -> 512 -> 256 -> 1`.
pub const HIDDEN: [usize; 2] = [512, 256];

/// Marker written into every checkpoint, so a linear (`weights`-shaped) or legacy v1 file is
/// refused on purpose instead of misinterpreting shapes.
pub const CHECKPOINT_KIND: &str = "ordr-mlp-policy-value-v2";

/// Epsilon used by Burn's `LayerNormConfig` default and matched by `CpuLayerNorm`.
const LAYER_NORM_EPS: f32 = 1e-5;

/// Total parameter slabs in a v2 checkpoint:
/// 6 linear weights + 6 linear biases + 4 LayerNorm gammas + 4 LayerNorm betas.
const PARAM_SLAB_COUNT: usize = 20;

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
    pub(crate) q1: Linear<B>,
    pub(crate) ln_q1: LayerNorm<B>,
    pub(crate) q2: Linear<B>,
    pub(crate) ln_q2: LayerNorm<B>,
    pub(crate) q_out: Linear<B>,
    pub(crate) v1: Linear<B>,
    pub(crate) ln_v1: LayerNorm<B>,
    pub(crate) v2: Linear<B>,
    pub(crate) ln_v2: LayerNorm<B>,
    pub(crate) v_out: Linear<B>,
}

impl<B: Backend> PolicyValueNet<B> {
    /// Fresh initialisation: the framework's small-variance uniform weights, so the mean policy is
    /// uniform over the legal actions.
    pub fn new(device: &Device<B>) -> Self {
        let raw = Self {
            q1: LinearConfig::new(FEATURE_WIDTH, HIDDEN[0]).init(device),
            ln_q1: LayerNormConfig::new(HIDDEN[0]).init(device),
            q2: LinearConfig::new(HIDDEN[0], HIDDEN[1]).init(device),
            ln_q2: LayerNormConfig::new(HIDDEN[1]).init(device),
            q_out: LinearConfig::new(HIDDEN[1], 1).init(device),
            v1: LinearConfig::new(FEATURE_WIDTH, HIDDEN[0]).init(device),
            ln_v1: LayerNormConfig::new(HIDDEN[0]).init(device),
            v2: LinearConfig::new(HIDDEN[0], HIDDEN[1]).init(device),
            ln_v2: LayerNormConfig::new(HIDDEN[1]).init(device),
            v_out: LinearConfig::new(HIDDEN[1], 1).init(device),
        };
        // Burn's `LinearConfig::init` leaves parameters lazily uninitialized until first read, so
        // cloning before materialization would draw independent random weights for CPU rollout vs
        // Burn update. Materialize eagerly once here.
        let params = raw.params();
        Self::from_params(&params, device).expect("fresh PolicyValueNet params match own layout")
    }

    /// Rebuild the network from host parameters: a checkpoint load, or the CPU copy of the
    /// trainer's weights.
    pub fn from_params(rows: &[ParamRow], device: &Device<B>) -> Result<Self, MlpError> {
        Ok(Self {
            q1: linear_from(rows, "q1", FEATURE_WIDTH, HIDDEN[0], device)?,
            ln_q1: layer_norm_from(rows, "ln_q1", HIDDEN[0], device)?,
            q2: linear_from(rows, "q2", HIDDEN[0], HIDDEN[1], device)?,
            ln_q2: layer_norm_from(rows, "ln_q2", HIDDEN[1], device)?,
            q_out: linear_from(rows, "q_out", HIDDEN[1], 1, device)?,
            v1: linear_from(rows, "v1", FEATURE_WIDTH, HIDDEN[0], device)?,
            ln_v1: layer_norm_from(rows, "ln_v1", HIDDEN[0], device)?,
            v2: linear_from(rows, "v2", HIDDEN[0], HIDDEN[1], device)?,
            ln_v2: layer_norm_from(rows, "ln_v2", HIDDEN[1], device)?,
            v_out: linear_from(rows, "v_out", HIDDEN[1], 1, device)?,
        })
    }

    /// Legal-action logits, shape `[batch, actions, 1]`, from action-conditioned rows
    /// `[batch, actions, W]`.
    pub fn logits(&self, rows: Tensor<B, 3>) -> Tensor<B, 3> {
        let hidden = relu(self.ln_q1.forward(self.q1.forward(rows)));
        let hidden = relu(self.ln_q2.forward(self.q2.forward(hidden)));
        self.q_out.forward(hidden)
    }

    /// Factored legal-action logits, shape `[batch, actions]`, exploiting
    /// `row_{b,a} = template_b + override_{b,a}` and running `ln_q1 -> q2 -> ln_q2 -> q_out` as
    /// coalesced 2D `[batch * actions, D]` matrices.
    pub fn logits_payload(&self, payload: &crate::Payload, device: &Device<B>) -> Tensor<B, 2> {
        let [batch, actions, width] = payload.shape();
        if !payload.is_factored {
            let rows: Tensor<B, 3> = Tensor::from_data(
                TensorData::new(payload.rows.clone(), [batch, actions, width]),
                device,
            );
            return self.logits(rows).reshape([batch, actions]);
        }
        let templates: Tensor<B, 2> = Tensor::from_data(
            TensorData::new(payload.templates.clone(), [batch, width]),
            device,
        );
        let base_h = self.q1.forward(templates);
        let active_k = payload.active_cols.len();
        let h1_3d = if active_k > 0 {
            let active_cols: Tensor<B, 1, Int> = Tensor::from_ints(
                TensorData::new(payload.active_cols.clone(), [active_k]),
                device,
            );
            let ov_2d: Tensor<B, 2> = Tensor::from_data(
                TensorData::new(payload.overrides.clone(), [batch * actions, active_k]),
                device,
            );
            let w_sub = self.q1.weight.val().select(0, active_cols);
            let delta = ov_2d.matmul(w_sub).reshape([batch, actions, HIDDEN[0]]);
            base_h.unsqueeze_dim::<3>(1) + delta
        } else {
            base_h.unsqueeze_dim::<3>(1).repeat_dim(1, actions)
        };
        let flat = h1_3d.reshape([batch * actions, HIDDEN[0]]);
        let hidden = relu(self.ln_q1.forward(flat));
        let hidden = relu(self.ln_q2.forward(self.q2.forward(hidden)));
        self.q_out.forward(hidden).reshape([batch, actions])
    }

    /// The state value, shape `[batch, 1]`, from a state vector `[batch, W]`.
    pub fn value(&self, state: Tensor<B, 2>) -> Tensor<B, 2> {
        let hidden = relu(self.ln_v1.forward(self.v1.forward(state)));
        let hidden = relu(self.ln_v2.forward(self.v2.forward(hidden)));
        self.v_out.forward(hidden)
    }

    /// Every parameter as a named host slab, in a fixed order.
    pub fn params(&self) -> Vec<ParamRow> {
        let mut rows = Vec::with_capacity(PARAM_SLAB_COUNT);
        push_linear(&mut rows, "q1", &self.q1);
        push_layer_norm(&mut rows, "ln_q1", &self.ln_q1);
        push_linear(&mut rows, "q2", &self.q2);
        push_layer_norm(&mut rows, "ln_q2", &self.ln_q2);
        push_linear(&mut rows, "q_out", &self.q_out);
        push_linear(&mut rows, "v1", &self.v1);
        push_layer_norm(&mut rows, "ln_v1", &self.ln_v1);
        push_linear(&mut rows, "v2", &self.v2);
        push_layer_norm(&mut rows, "ln_v2", &self.ln_v2);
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
    if weight.shape != expected || weight.values.len() != inputs * outputs {
        return Err(MlpError::BadShape {
            name: format!("{prefix}.weight"),
            shape: weight.shape.clone(),
            expected,
        });
    }
    if bias.shape != vec![outputs] || bias.values.len() != outputs {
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

fn layer_norm_from<B: Backend>(
    rows: &[ParamRow],
    prefix: &str,
    d_model: usize,
    device: &Device<B>,
) -> Result<LayerNorm<B>, MlpError> {
    let gamma = find(rows, &format!("{prefix}.gamma"))?;
    let beta = find(rows, &format!("{prefix}.beta"))?;
    let expected = vec![d_model];
    if gamma.shape != expected || gamma.values.len() != d_model {
        return Err(MlpError::BadShape {
            name: format!("{prefix}.gamma"),
            shape: gamma.shape.clone(),
            expected,
        });
    }
    if beta.shape != vec![d_model] || beta.values.len() != d_model {
        return Err(MlpError::BadShape {
            name: format!("{prefix}.beta"),
            shape: beta.shape.clone(),
            expected: vec![d_model],
        });
    }
    let gamma: Tensor<B, 1> = Tensor::from_data(
        TensorData::new(gamma.values.clone(), gamma.shape.clone()),
        device,
    );
    let beta: Tensor<B, 1> = Tensor::from_data(
        TensorData::new(beta.values.clone(), beta.shape.clone()),
        device,
    );
    let mut layer = LayerNormConfig::new(d_model).init(device);
    layer.gamma = Param::from_tensor(gamma);
    layer.beta = Some(Param::from_tensor(beta));
    Ok(layer)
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

fn push_layer_norm<B: Backend>(rows: &mut Vec<ParamRow>, prefix: &str, layer: &LayerNorm<B>) {
    let gamma = layer.gamma.val();
    rows.push(ParamRow {
        name: format!("{prefix}.gamma"),
        shape: gamma.dims().to_vec(),
        values: host_values(gamma),
    });
    if let Some(beta) = &layer.beta {
        let beta = beta.val();
        rows.push(ParamRow {
            name: format!("{prefix}.beta"),
            shape: beta.dims().to_vec(),
            values: host_values(beta),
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

/// One dense layer flattened for the CPU policy.
///
/// `weight` is row-major `[inputs][outputs]` — the layout Burn's `Linear` keeps
/// (`weight.dims() == [inputs, outputs]`) — so [`CpuPolicy::params`] hands back exactly the slab it
/// was given, and a checkpoint round trip cannot change a weight.
#[derive(Debug, Clone, PartialEq)]
struct CpuLayer {
    weight: Vec<f32>,
    bias: Vec<f32>,
    inputs: usize,
    outputs: usize,
}

impl CpuLayer {
    fn from_rows(
        rows: &[ParamRow],
        prefix: &str,
        inputs: usize,
        outputs: usize,
    ) -> Result<Self, MlpError> {
        let weight = find(rows, &format!("{prefix}.weight"))?;
        let bias = find(rows, &format!("{prefix}.bias"))?;
        let expected = vec![inputs, outputs];
        if weight.shape != expected || weight.values.len() != inputs * outputs {
            return Err(MlpError::BadShape {
                name: format!("{prefix}.weight"),
                shape: weight.shape.clone(),
                expected,
            });
        }
        if bias.shape != vec![outputs] || bias.values.len() != outputs {
            return Err(MlpError::BadShape {
                name: format!("{prefix}.bias"),
                shape: bias.shape.clone(),
                expected: vec![outputs],
            });
        }
        Ok(Self {
            weight: weight.values.clone(),
            bias: bias.values.clone(),
            inputs,
            outputs,
        })
    }

    fn push_rows(&self, prefix: &str, rows: &mut Vec<ParamRow>) {
        rows.push(ParamRow {
            name: format!("{prefix}.weight"),
            shape: vec![self.inputs, self.outputs],
            values: self.weight.clone(),
        });
        rows.push(ParamRow {
            name: format!("{prefix}.bias"),
            shape: vec![self.outputs],
            values: self.bias.clone(),
        });
    }

    /// `out = bias + Wᵀ x` for a sparse `x`; `out` is exactly `outputs` long.
    #[inline]
    fn matvec_sparse(&self, x: impl Iterator<Item = (usize, f32)>, out: &mut [f32]) {
        out.copy_from_slice(&self.bias);
        for (slot, value) in x {
            if value == 0.0 {
                continue;
            }
            let row = &self.weight[slot * self.outputs..(slot + 1) * self.outputs];
            for (unit, weight) in out.iter_mut().zip(row) {
                *unit += value * *weight;
            }
        }
    }

    /// `out = bias + Wᵀ x` for a dense `x`; `out` is exactly `outputs` long.
    #[inline]
    fn linear_forward(&self, input: &[f32], out: &mut [f32]) {
        out.copy_from_slice(&self.bias);
        for (index, value) in input.iter().enumerate() {
            if *value == 0.0 {
                continue;
            }
            let row = &self.weight[index * self.outputs..(index + 1) * self.outputs];
            for (unit, weight) in out.iter_mut().zip(row) {
                *unit += value * *weight;
            }
        }
    }

    /// `bias + Wᵀ x` for a one-output layer: the scalar head.
    #[inline]
    fn scalar(&self, input: &[f32]) -> f32 {
        let mut total = self.bias[0];
        for (index, value) in input.iter().enumerate() {
            if *value == 0.0 {
                continue;
            }
            total += value * self.weight[index];
        }
        total
    }
}

/// One flattened `LayerNorm` over the last dimension for the CPU policy.
#[derive(Debug, Clone, PartialEq)]
struct CpuLayerNorm {
    gamma: Vec<f32>,
    beta: Vec<f32>,
    eps: f32,
}

impl CpuLayerNorm {
    fn from_rows(rows: &[ParamRow], prefix: &str, size: usize) -> Result<Self, MlpError> {
        let gamma = find(rows, &format!("{prefix}.gamma"))?;
        let beta = find(rows, &format!("{prefix}.beta"))?;
        let expected = vec![size];
        if gamma.shape != expected || gamma.values.len() != size {
            return Err(MlpError::BadShape {
                name: format!("{prefix}.gamma"),
                shape: gamma.shape.clone(),
                expected,
            });
        }
        if beta.shape != vec![size] || beta.values.len() != size {
            return Err(MlpError::BadShape {
                name: format!("{prefix}.beta"),
                shape: beta.shape.clone(),
                expected: vec![size],
            });
        }
        Ok(Self {
            gamma: gamma.values.clone(),
            beta: beta.values.clone(),
            eps: LAYER_NORM_EPS,
        })
    }

    fn push_rows(&self, prefix: &str, rows: &mut Vec<ParamRow>) {
        let size = self.gamma.len();
        rows.push(ParamRow {
            name: format!("{prefix}.gamma"),
            shape: vec![size],
            values: self.gamma.clone(),
        });
        rows.push(ParamRow {
            name: format!("{prefix}.beta"),
            shape: vec![size],
            values: self.beta.clone(),
        });
    }

    /// Normalize `buf` in place using population variance (`/ n`) and `self.eps`, matching Burn's
    /// `LayerNorm`: `x_i = (x_i - mean) / sqrt(var + eps) * gamma_i + beta_i`.
    #[inline]
    fn apply_in_place(&self, buf: &mut [f32]) {
        debug_assert_eq!(buf.len(), self.gamma.len());
        let inv_n = 1.0f32 / buf.len() as f32;
        let mut sum = 0.0f32;
        for &x in buf.iter() {
            sum += x;
        }
        let mean = sum * inv_n;
        let mut var_sum = 0.0f32;
        for &x in buf.iter() {
            let diff = x - mean;
            var_sum += diff * diff;
        }
        let inv_std = 1.0f32 / (var_sum * inv_n + self.eps).sqrt();
        for ((x, &gamma), &beta) in buf.iter_mut().zip(&self.gamma).zip(&self.beta) {
            *x = (*x - mean) * inv_std * gamma + beta;
        }
    }
}

#[inline]
fn relu_in_place(buf: &mut [f32]) {
    for unit in buf.iter_mut() {
        if *unit < 0.0 {
            *unit = 0.0;
        }
    }
}

const LOGIT_TILE: usize = 8;

#[inline]
fn overrides_bits_eq(a: &[(u16, f32)], b: &[(u16, f32)]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((s0, v0), (s1, v1))| s0 == s1 && v0.to_bits() == v1.to_bits())
}

#[inline]
fn hash_overrides(ov: &[(u16, f32)]) -> usize {
    let mut h: u64 = 0x9e37_79b9_7f4a_7c15 ^ (ov.len() as u64);
    for &(slot, val) in ov {
        let word = ((slot as u64) << 32) | (val.to_bits() as u64);
        h = (h ^ word).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    h ^= h >> 30;
    (h.wrapping_mul(0x94d0_49bb_1331_11eb) ^ (h >> 31)) as usize
}

/// The buffers one rollout thread reuses for every decision.
///
/// A 6,000-step episode makes that many decisions, and each used to build a Burn tensor for the rows
/// and another for the state (`Tensor::from_data`), on top of the `Vec<Vec<f32>>` the rows arrived
/// in. These buffers are sized once and refilled in place, so scoring a decision allocates nothing.
#[derive(Debug, Default, Clone)]
pub struct PolicyScratch {
    /// `[HIDDEN[0]]`: the state pass's first layer, scored once per decision and copied per action.
    base: Vec<f32>,
    h1: Vec<f32>,
    h2: Vec<f32>,
    vh1: Vec<f32>,
    vh2: Vec<f32>,
    dedup_table: Vec<u32>,
    unique_actions: Vec<u32>,
    action_to_unique: Vec<u32>,
    unique_logits: Vec<f32>,
    /// `[actions]` the last decision's logits.
    pub logits: Vec<f32>,
    /// `[actions]` its softmax, filled by [`crate::batch::softmax_into`].
    pub probabilities: Vec<f32>,
    /// `[W]` the value head's state input.
    summary: Vec<f32>,
}

impl PolicyScratch {
    pub fn new() -> Self {
        Self::default()
    }

    fn prepare_logits(&mut self, actions: usize) {
        if self.base.len() != HIDDEN[0] {
            self.base = vec![0.0; HIDDEN[0]];
        }
        if self.h1.len() != LOGIT_TILE * HIDDEN[0] {
            self.h1 = vec![0.0; LOGIT_TILE * HIDDEN[0]];
            self.h2 = vec![0.0; LOGIT_TILE * HIDDEN[1]];
        }
        if self.logits.len() != actions {
            self.logits = vec![0.0; actions];
        }
    }

    fn prepare_value(&mut self) {
        if self.vh1.len() != HIDDEN[0] {
            self.vh1 = vec![0.0; HIDDEN[0]];
            self.vh2 = vec![0.0; HIDDEN[1]];
        }
        if self.summary.len() != FEATURE_WIDTH {
            self.summary = vec![0.0; FEATURE_WIDTH];
        }
    }
}

/// A CPU copy of the policy, used by rollouts and evaluation.
///
/// Rollouts run on the CPU because the simulator is CPU-bound: one `feature_vector` per legal action
/// per decision already dominates, so shipping every decision to the GPU and back would only add
/// round trips. Weights are copied from the device to this network once per update, and one policy is
/// shared by every rollout thread (`&CpuPolicy`), so an episode no longer rebuilds it.
///
/// # Why the weights are flat `f32`
///
/// This used to be a `PolicyValueNet<NdArray>` and every decision went through
/// `Tensor::from_data(..)`: one allocation for the rows, one for the state, and one `Vec<f32>` per
/// legal action on the way in. The layers here are plain row-major slabs and a decision is scored by
/// loops over them with [`PolicyScratch`] the caller reuses.
///
/// It is the same network, not an approximation: [`CpuPolicy::logits`] and [`CpuPolicy::value`] are
/// checked against the Burn `PolicyValueNet` on the same parameters to `1e-5`
/// (`the_flat_cpu_policy_matches_the_burn_net`).
pub struct CpuPolicy {
    q1: CpuLayer,
    ln_q1: CpuLayerNorm,
    q2: CpuLayer,
    ln_q2: CpuLayerNorm,
    q_out: CpuLayer,
    v1: CpuLayer,
    ln_v1: CpuLayerNorm,
    v2: CpuLayer,
    ln_v2: CpuLayerNorm,
    v_out: CpuLayer,
}

impl CpuPolicy {
    pub fn from_params(rows: &[ParamRow]) -> Result<Self, MlpError> {
        Ok(Self {
            q1: CpuLayer::from_rows(rows, "q1", FEATURE_WIDTH, HIDDEN[0])?,
            ln_q1: CpuLayerNorm::from_rows(rows, "ln_q1", HIDDEN[0])?,
            q2: CpuLayer::from_rows(rows, "q2", HIDDEN[0], HIDDEN[1])?,
            ln_q2: CpuLayerNorm::from_rows(rows, "ln_q2", HIDDEN[1])?,
            q_out: CpuLayer::from_rows(rows, "q_out", HIDDEN[1], 1)?,
            v1: CpuLayer::from_rows(rows, "v1", FEATURE_WIDTH, HIDDEN[0])?,
            ln_v1: CpuLayerNorm::from_rows(rows, "ln_v1", HIDDEN[0])?,
            v2: CpuLayer::from_rows(rows, "v2", HIDDEN[0], HIDDEN[1])?,
            ln_v2: CpuLayerNorm::from_rows(rows, "ln_v2", HIDDEN[1])?,
            v_out: CpuLayer::from_rows(rows, "v_out", HIDDEN[1], 1)?,
        })
    }

    pub fn from_checkpoint(checkpoint: &Checkpoint) -> Result<Self, MlpError> {
        Self::from_params(&checkpoint.params)
    }

    /// A freshly initialised CPU policy, for the first update of a run.
    ///
    /// The initialisation is the framework's own (small-variance uniform), drawn once on the CPU
    /// backend and then flattened — a zero init would be dead through `ReLU` (see the crate docs).
    pub fn fresh() -> Result<Self, MlpError> {
        let device = Device::<CpuBackend>::default();
        Self::from_params(&PolicyValueNet::<CpuBackend>::new(&device).params())
    }

    pub fn params(&self) -> Vec<ParamRow> {
        let mut rows = Vec::with_capacity(PARAM_SLAB_COUNT);
        self.q1.push_rows("q1", &mut rows);
        self.ln_q1.push_rows("ln_q1", &mut rows);
        self.q2.push_rows("q2", &mut rows);
        self.ln_q2.push_rows("ln_q2", &mut rows);
        self.q_out.push_rows("q_out", &mut rows);
        self.v1.push_rows("v1", &mut rows);
        self.ln_v1.push_rows("ln_v1", &mut rows);
        self.v2.push_rows("v2", &mut rows);
        self.ln_v2.push_rows("ln_v2", &mut rows);
        self.v_out.push_rows("v_out", &mut rows);
        rows
    }

    /// One logit per legal action of the decision in `features`, into `scratch.logits`.
    ///
    /// The state pass is shared by every action's row, so its first layer is scored once and each
    /// action only adds the handful of slots it overrides. That is why the rollout no longer pays
    /// `actions × FEATURE_WIDTH × HIDDEN[0]` multiplies per decision.
    pub fn logits_into(
        &self,
        features: &FeatureRows,
        scratch: &mut PolicyScratch,
    ) -> Result<(), MlpError> {
        let actions = features.len();
        if actions == 0 {
            return Err(MlpError::EmptyActions);
        }
        if features.width() != FEATURE_WIDTH {
            return Err(MlpError::FeatureWidth {
                found: features.width(),
                expected: FEATURE_WIDTH,
            });
        }
        scratch.prepare_logits(actions);
        let PolicyScratch {
            base,
            h1,
            h2,
            dedup_table,
            unique_actions,
            action_to_unique,
            unique_logits,
            logits,
            ..
        } = scratch;
        self.q1.matvec_sparse(
            features
                .template()
                .iter()
                .enumerate()
                .filter(|(_, value)| **value != 0.0)
                .map(|(slot, value)| (slot, *value)),
            base,
        );
        // Deduplicate bit-identical action override slices (`move:<uid>:*`, `warehouse:store:<uid>`,
        // `kc_cast:*`, etc.) in O(actions) via open-addressed hash table so `ln_q1 -> q2 (512x256)
        // -> ln_q2 -> q_out` runs once per distinct action feature row with bit-identical `f32` results.
        unique_actions.clear();
        action_to_unique.clear();
        action_to_unique.reserve(actions);
        let table_cap = (actions * 2).next_power_of_two().max(64);
        if dedup_table.len() < table_cap {
            dedup_table.resize(table_cap, 0);
        }
        let table = &mut dedup_table[..table_cap];
        table.fill(0);
        let mask = table_cap - 1;
        for action_idx in 0..actions {
            let ov = features.overrides(action_idx);
            let mut slot_idx = hash_overrides(ov) & mask;
            let u_idx = loop {
                let entry = table[slot_idx];
                if entry == 0 {
                    let idx = unique_actions.len() as u32;
                    unique_actions.push(action_idx as u32);
                    table[slot_idx] = idx + 1;
                    break idx;
                }
                let u_pos = (entry - 1) as usize;
                let rep_idx = unique_actions[u_pos] as usize;
                if overrides_bits_eq(ov, features.overrides(rep_idx)) {
                    break u_pos as u32;
                }
                slot_idx = (slot_idx + 1) & mask;
            };
            action_to_unique.push(u_idx);
        }
        unique_logits.resize(unique_actions.len(), 0.0);

        let d0 = HIDDEN[0];
        let d1 = HIDDEN[1];
        for (tile_idx, out_chunk) in unique_logits.chunks_mut(LOGIT_TILE).enumerate() {
            let base_u = tile_idx * LOGIT_TILE;
            let k = out_chunk.len();
            for b in 0..k {
                let action_idx = unique_actions[base_u + b] as usize;
                let h1_b = &mut h1[b * d0..(b + 1) * d0];
                h1_b.copy_from_slice(base);
                for (slot, value) in features.overrides(action_idx) {
                    if *value == 0.0 {
                        continue;
                    }
                    let slot = *slot as usize;
                    let row = &self.q1.weight[slot * d0..(slot + 1) * d0];
                    for (unit, weight) in h1_b.iter_mut().zip(row) {
                        *unit += *value * *weight;
                    }
                }
                self.ln_q1.apply_in_place(h1_b);
                relu_in_place(h1_b);
                h2[b * d1..(b + 1) * d1].copy_from_slice(&self.q2.bias);
            }
            if k == LOGIT_TILE {
                let (s0, rest) = h2.split_at_mut(d1);
                let (s1, rest) = rest.split_at_mut(d1);
                let (s2, rest) = rest.split_at_mut(d1);
                let (s3, rest) = rest.split_at_mut(d1);
                let (s4, rest) = rest.split_at_mut(d1);
                let (s5, rest) = rest.split_at_mut(d1);
                let (s6, rest) = rest.split_at_mut(d1);
                let s7 = &mut rest[..d1];
                let h2_0: &mut [f32; 256] = s0.try_into().unwrap();
                let h2_1: &mut [f32; 256] = s1.try_into().unwrap();
                let h2_2: &mut [f32; 256] = s2.try_into().unwrap();
                let h2_3: &mut [f32; 256] = s3.try_into().unwrap();
                let h2_4: &mut [f32; 256] = s4.try_into().unwrap();
                let h2_5: &mut [f32; 256] = s5.try_into().unwrap();
                let h2_6: &mut [f32; 256] = s6.try_into().unwrap();
                let h2_7: &mut [f32; 256] = s7.try_into().unwrap();
                for i in 0..d0 {
                    let v0 = h1[i];
                    let v1 = h1[d0 + i];
                    let v2 = h1[2 * d0 + i];
                    let v3 = h1[3 * d0 + i];
                    let v4 = h1[4 * d0 + i];
                    let v5 = h1[5 * d0 + i];
                    let v6 = h1[6 * d0 + i];
                    let v7 = h1[7 * d0 + i];
                    if (v0 != 0.0)
                        | (v1 != 0.0)
                        | (v2 != 0.0)
                        | (v3 != 0.0)
                        | (v4 != 0.0)
                        | (v5 != 0.0)
                        | (v6 != 0.0)
                        | (v7 != 0.0)
                    {
                        let row: &[f32; 256] =
                            self.q2.weight[i * d1..(i + 1) * d1].try_into().unwrap();
                        if v0 != 0.0 {
                            for j in 0..256 {
                                h2_0[j] += v0 * row[j];
                            }
                        }
                        if v1 != 0.0 {
                            for j in 0..256 {
                                h2_1[j] += v1 * row[j];
                            }
                        }
                        if v2 != 0.0 {
                            for j in 0..256 {
                                h2_2[j] += v2 * row[j];
                            }
                        }
                        if v3 != 0.0 {
                            for j in 0..256 {
                                h2_3[j] += v3 * row[j];
                            }
                        }
                        if v4 != 0.0 {
                            for j in 0..256 {
                                h2_4[j] += v4 * row[j];
                            }
                        }
                        if v5 != 0.0 {
                            for j in 0..256 {
                                h2_5[j] += v5 * row[j];
                            }
                        }
                        if v6 != 0.0 {
                            for j in 0..256 {
                                h2_6[j] += v6 * row[j];
                            }
                        }
                        if v7 != 0.0 {
                            for j in 0..256 {
                                h2_7[j] += v7 * row[j];
                            }
                        }
                    }
                }
            } else {
                for i in 0..d0 {
                    let row: &[f32; 256] =
                        self.q2.weight[i * d1..(i + 1) * d1].try_into().unwrap();
                    for b in 0..k {
                        let v = h1[b * d0 + i];
                        if v != 0.0 {
                            let h2_b: &mut [f32; 256] =
                                (&mut h2[b * d1..(b + 1) * d1]).try_into().unwrap();
                            for j in 0..256 {
                                h2_b[j] += v * row[j];
                            }
                        }
                    }
                }
            }
            for (b, logit) in out_chunk.iter_mut().enumerate() {
                let h2_b = &mut h2[b * d1..(b + 1) * d1];
                self.ln_q2.apply_in_place(h2_b);
                relu_in_place(h2_b);
                *logit = self.q_out.scalar(h2_b);
            }
        }
        for (a, &u_idx) in action_to_unique.iter().enumerate() {
            logits[a] = unique_logits[u_idx as usize];
        }
        Ok(())
    }

    /// [`CpuPolicy::logits_into`], returning the buffer.
    pub fn logits<'a>(
        &self,
        features: &FeatureRows,
        scratch: &'a mut PolicyScratch,
    ) -> Result<&'a [f32], MlpError> {
        self.logits_into(features, scratch)?;
        Ok(scratch.logits.as_slice())
    }

    /// `V(s)` for the decision: the mean of its legal rows, through the value head.
    pub fn value(&self, features: &FeatureRows, scratch: &mut PolicyScratch) -> Result<f32, MlpError> {
        if features.width() != FEATURE_WIDTH {
            return Err(MlpError::FeatureWidth {
                found: features.width(),
                expected: FEATURE_WIDTH,
            });
        }
        scratch.prepare_value();
        let PolicyScratch {
            vh1,
            vh2,
            summary,
            ..
        } = scratch;
        features.mean_into(summary);
        self.v1.linear_forward(summary, vh1);
        self.ln_v1.apply_in_place(vh1);
        relu_in_place(vh1);
        self.v2.linear_forward(vh1, vh2);
        self.ln_v2.apply_in_place(vh2);
        relu_in_place(vh2);
        Ok(self.v_out.scalar(vh2))
    }

    /// [`CpuPolicy::logits_into`] over explicit rows, allocating: for tests and diagnostics.
    pub fn logits_of_rows(&self, rows: &[Vec<f32>]) -> Result<Vec<f32>, MlpError> {
        if rows.is_empty() {
            return Err(MlpError::EmptyActions);
        }
        let features = FeatureRows::from_rows(rows)?;
        let mut scratch = PolicyScratch::new();
        self.logits_into(&features, &mut scratch)?;
        Ok(scratch.logits.clone())
    }

    /// `V(s)` of the mean of `rows`, allocating: for tests and diagnostics.
    pub fn value_of_rows(&self, rows: &[Vec<f32>]) -> Result<f32, MlpError> {
        let features = FeatureRows::from_rows(rows)?;
        let mut scratch = PolicyScratch::new();
        self.value(&features, &mut scratch)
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
    /// The Adam step size the run trained with, when the file was written by a run that set one
    /// (`train-mlp`, which always has one). `|θ|` moves by roughly `lr × optimizer steps`, so two
    /// checkpoints from the same starting point and batch are not the same artefact at `1e-4` and at
    /// `5e-5`; the field is what lets a kept file say which one it is, the same way `mode` and
    /// `init_checkpoint` do. `None` on every checkpoint written before the field existed and on the
    /// clone (`train-mlp --bc`), whose learning rate is a different knob (`--bc-lr`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learning_rate: Option<f64>,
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
    /// `true` when `--allow-unordered` skipped requirement (3)'s difficulty ordering gate: the
    /// checkpoint is not promotion evidence. `#[serde(default)]` keeps every earlier checkpoint
    /// loadable.
    #[serde(default)]
    pub unordered: bool,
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
            learning_rate: None,
            init_checkpoint: None,
            device: "cpu".to_owned(),
            created_unix_s,
            diagnostic_only: false,
            unordered: false,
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

    /// Refuse a checkpoint whose feature schema is not the one this binary scores against (or a
    /// strict prefix of it).
    ///
    /// An older checkpoint whose `feature_width < FEATURE_WIDTH` and whose `feature_sha256` matches
    /// the fingerprint of `FeatureSchema::v28().names[..old_width]` is upgraded on load by
    /// zero-padding the newly appended `(FEATURE_WIDTH - old_width) * HIDDEN[0]` input weights at
    /// the tail of `q1.weight` and `v1.weight`, keeping logits and values bit-identical.
    ///
    /// A linear checkpoint has `weights` and no `params`, so it fails to parse and is refused as a
    /// bad checkpoint rather than silently training a policy from the wrong numbers.
    pub fn from_json(text: &str) -> Result<Self, MlpError> {
        let mut checkpoint: Self = serde_json::from_str(text)
            .map_err(|error| MlpError::BadCheckpoint(error.to_string()))?;
        checkpoint.upgrade_prefix()?;
        checkpoint.validate()?;
        Ok(checkpoint)
    }

    fn upgrade_prefix(&mut self) -> Result<(), MlpError> {
        if self.kind != CHECKPOINT_KIND {
            return Err(MlpError::BadCheckpointKind {
                expected: CHECKPOINT_KIND,
                found: self.kind.clone(),
            });
        }
        let current = FeatureSchema::v28();
        let current_sha = current.fingerprint();
        if self.feature_width == FEATURE_WIDTH && self.feature_sha256 == current_sha {
            return Ok(());
        }
        let old_width = self.feature_width;
        if old_width == 0 || old_width >= FEATURE_WIDTH {
            return Ok(());
        }
        let prefix_sha = FeatureSchema::new(current.names[..old_width].to_vec()).fingerprint();
        if self.feature_sha256 != prefix_sha {
            return Err(MlpError::SchemaMismatch {
                expected: current_sha,
                found: self.feature_sha256.clone(),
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
        for name in ["q1.weight", "v1.weight"] {
            let row = self
                .params
                .iter_mut()
                .find(|row| row.name == name)
                .ok_or_else(|| {
                    MlpError::BadCheckpoint(format!("checkpoint is missing the parameter {name:?}"))
                })?;
            let expected_old = vec![old_width, HIDDEN[0]];
            if row.shape != expected_old || row.values.len() != old_width * HIDDEN[0] {
                return Err(MlpError::BadShape {
                    name: name.to_owned(),
                    shape: row.shape.clone(),
                    expected: expected_old,
                });
            }
            row.values.resize(FEATURE_WIDTH * HIDDEN[0], 0.0);
            row.shape = vec![FEATURE_WIDTH, HIDDEN[0]];
        }
        self.feature_width = FEATURE_WIDTH;
        self.feature_sha256 = current_sha;
        Ok(())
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
        // Rebuild the network once so a malformed or missing slab (6 linear weights + 6 linear
        // biases + 4 LayerNorm gammas + 4 LayerNorm betas) is refused at load, not mid-run.
        let device = Device::<CpuBackend>::default();
        PolicyValueNet::<CpuBackend>::from_params(&self.params, &device)?;
        if self.params.len() != PARAM_SLAB_COUNT {
            return Err(MlpError::BadCheckpoint(format!(
                "checkpoint has {} parameter slabs, expected {PARAM_SLAB_COUNT}",
                self.params.len()
            )));
        }
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, MlpError> {
        Ok(serde_json::to_string(self)?)
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), MlpError> {
        std::fs::write(path, self.to_json()?)?;
        Ok(())
    }

    /// [`Checkpoint::save`], but the file at `path` is either the old one or the whole new one:
    /// the bytes go to a sibling temporary file and are renamed into place.
    ///
    /// A `train-mlp` run saves its best weights while it is still training
    /// ([`crate::ppo::TrainHooks::on_best`]) and can be killed at the workflow's 240-minute cap. A
    /// plain write interrupted half-way leaves a file no later stage can read — which would turn the
    /// guarantee this save exists for into a worse failure than not saving at all.
    pub fn save_atomic(&self, path: &std::path::Path) -> Result<(), MlpError> {
        let json = self.to_json()?;
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "checkpoint.json".to_owned());
        // A sibling of the target, so the rename stays on one filesystem (a rename across devices is
        // a copy, and a copy is not atomic).
        let temporary = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
        if let Err(error) = std::fs::write(&temporary, json) {
            let _ = std::fs::remove_file(&temporary);
            return Err(MlpError::Io(error.to_string()));
        }
        if let Err(error) = std::fs::rename(&temporary, path) {
            let _ = std::fs::remove_file(&temporary);
            return Err(MlpError::Io(error.to_string()));
        }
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
        let logits = policy.logits_of_rows(&rows).expect("logits");
        assert_eq!(logits.len(), 4);
        assert!(logits.iter().all(|value| value.is_finite()));
        let value = policy
            .value_of_rows(&vec![vec![0.0f32; FEATURE_WIDTH]; 1])
            .expect("value");
        assert!(value.is_finite());
    }

    #[test]
    fn an_empty_legal_set_is_refused() {
        let policy = CpuPolicy::fresh().expect("fresh");
        assert_eq!(policy.logits_of_rows(&[]).unwrap_err(), MlpError::EmptyActions);
    }

    #[test]
    fn a_row_of_the_wrong_width_is_refused() {
        let policy = CpuPolicy::fresh().expect("fresh");
        let error = policy.logits_of_rows(&[vec![0.0f32; 7]]).unwrap_err();
        assert!(matches!(error, MlpError::FeatureWidth { found: 7, .. }));
    }

    /// The flat CPU policy is the Burn network, not an approximation of it.
    ///
    /// The rollout path no longer builds a tensor per decision, so this is the test that keeps the
    /// two implementations honest against each other: same parameters, the same 1,043-wide rows (a
    /// state block plus a handful of action slots, which is the shape a decision really has), and
    /// both heads compared to `1e-5`.
    #[test]
    fn the_flat_cpu_policy_matches_the_burn_net() {
        let fresh = CpuPolicy::fresh().expect("fresh");
        let mut params = fresh.params();
        // Perturb LayerNorm gamma and beta away from the fresh (1, 0) init so the equivalence
        // test exercises non-trivial scale and shift as well as mean/variance normalization.
        for row in &mut params {
            if row.name.ends_with(".gamma") {
                for (i, v) in row.values.iter_mut().enumerate() {
                    *v = 0.75 + ((i % 13) as f32) * 0.05;
                }
            } else if row.name.ends_with(".beta") {
                for (i, v) in row.values.iter_mut().enumerate() {
                    *v = -0.3 + ((i % 11) as f32) * 0.06;
                }
            }
        }
        let policy = CpuPolicy::from_params(&params).expect("cpu policy");
        let device = Device::<CpuBackend>::default();
        let net = PolicyValueNet::<CpuBackend>::from_params(&params, &device).expect("burn net");

        // A template with the ten state scalars plus a few army slots, and five actions that differ
        // only in their own slots — exactly what `FeatureRows` holds.
        let mut template = vec![0.0f32; FEATURE_WIDTH];
        for (slot, value) in [0.42f32, 1.5, -0.7, 3.25, 0.125].into_iter().enumerate() {
            template[slot] = value;
        }
        template[37] = 2.0;
        template[1016] = 1.0;
        let mut rows: Vec<Vec<f32>> = Vec::new();
        for (slot, value) in [(20usize, 1.0f32), (21, 0.5), (22, -1.5), (1017, 0.25), (1030, 2.0)]
            .into_iter()
        {
            let mut row = template.clone();
            row[slot] = value;
            rows.push(row);
        }
        rows.push(template.clone());

        let flat: Vec<f32> = rows.iter().flatten().copied().collect();
        let tensor: Tensor<CpuBackend, 3> = Tensor::from_data(
            TensorData::new(flat, [1, rows.len(), FEATURE_WIDTH]),
            &device,
        );
        let expected = host_values(net.logits(tensor).reshape([rows.len()]));
        let found = policy.logits_of_rows(&rows).expect("logits");
        assert_eq!(found.len(), expected.len());
        for (index, (found, expected)) in found.iter().zip(expected.iter()).enumerate() {
            assert!(
                (found - expected).abs() < 1e-5,
                "logit {index}: {found} vs {expected}"
            );
        }

        let mean = state_summary(&rows);
        let state_tensor: Tensor<CpuBackend, 2> = Tensor::from_data(
            TensorData::new(mean.clone(), [1, FEATURE_WIDTH]),
            &device,
        );
        let expected_value = host_values(net.value(state_tensor).reshape([1]))[0];
        let found_value = policy.value_of_rows(&rows).expect("value");
        assert!(
            (found_value - expected_value).abs() < 1e-5,
            "value: {found_value} vs {expected_value}"
        );
    }

    /// The scratch path (`logits_into` / `value` on a [`FeatureRows`]) and the allocating one must
    /// agree: a rollout uses the first and the tests above pin the second to Burn.
    #[test]
    fn the_shared_scratch_buffer_gives_the_same_numbers_every_time() {
        let policy = CpuPolicy::fresh().expect("fresh");
        let mut rows = vec![vec![0.0f32; FEATURE_WIDTH]; 3];
        rows[0][3] = 1.0;
        rows[1][1016] = 2.0;
        rows[2][1020] = -0.5;
        let features = FeatureRows::from_rows(&rows).expect("features");
        let mut scratch = PolicyScratch::new();
        let first: Vec<f32> = policy.logits(&features, &mut scratch).expect("logits").to_vec();
        let value = policy.value(&features, &mut scratch).expect("value");
        // A second decision of a different width through the same scratch: the buffers are resized
        // and refilled, never grown by accident.
        let smaller = FeatureRows::from_rows(&rows[..2]).expect("features");
        let second: Vec<f32> = policy.logits(&smaller, &mut scratch).expect("logits").to_vec();
        assert_eq!(&first[..2], second.as_slice());
        assert_eq!(first, policy.logits_of_rows(&rows).expect("logits"));
        assert!((value - policy.value_of_rows(&rows).expect("value")).abs() < 1e-6);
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
                "ln_q1.gamma",
                "ln_q1.beta",
                "q2.weight",
                "q2.bias",
                "ln_q2.gamma",
                "ln_q2.beta",
                "q_out.weight",
                "q_out.bias",
                "v1.weight",
                "v1.bias",
                "ln_v1.gamma",
                "ln_v1.beta",
                "v2.weight",
                "v2.bias",
                "ln_v2.gamma",
                "ln_v2.beta",
                "v_out.weight",
                "v_out.bias",
            ]
        );
        let reloaded = CpuPolicy::from_checkpoint(&loaded).expect("cpu policy");
        let rows = vec![vec![1.0f32; FEATURE_WIDTH]; 3];
        assert_eq!(
            policy.logits_of_rows(&rows).expect("a"),
            reloaded.logits_of_rows(&rows).expect("b"),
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

    /// The save a 240-minute cap depends on: the target is replaced whole, and no temporary file is
    /// left behind for the next reader to mistake for a checkpoint.
    #[test]
    fn an_atomic_save_replaces_the_file_and_leaves_no_temporary() {
        let path = std::env::temp_dir().join(format!(
            "ordr-mlp-atomic-{}-best.json",
            std::process::id()
        ));
        let checkpoint = Checkpoint::new(
            CpuPolicy::fresh().expect("policy").params(),
            TrainProvenance::now("test"),
        );
        checkpoint.save_atomic(&path).expect("saved");
        let reloaded = Checkpoint::load(&path).expect("reload");
        assert_eq!(reloaded.params, checkpoint.params);

        // A second save over the first one, which is what a run does every time its score improves.
        let mut moved = checkpoint.clone();
        moved.provenance.best_update = Some(7);
        moved.save_atomic(&path).expect("replaced");
        assert_eq!(
            Checkpoint::load(&path).expect("reload").provenance.best_update,
            Some(7)
        );
        let temporary = path.with_file_name(format!(
            ".{}.{}.tmp",
            path.file_name().expect("name").to_string_lossy(),
            std::process::id()
        ));
        assert!(!temporary.exists(), "no temporary file survives the rename");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_prefix_checkpoint_pads_to_current_width_with_bit_identical_outputs() {
        const OLD_WIDTH: usize = FEATURE_WIDTH - 2;
        let policy = CpuPolicy::fresh().expect("fresh");
        let mut full_params = policy.params();
        // Give LayerNorm params non-default values so we also verify they survive prefix upgrade
        // completely untouched.
        for row in &mut full_params {
            if row.name.ends_with(".gamma") {
                for (i, v) in row.values.iter_mut().enumerate() {
                    *v = 0.8 + ((i % 7) as f32) * 0.05;
                }
            } else if row.name.ends_with(".beta") {
                for (i, v) in row.values.iter_mut().enumerate() {
                    *v = -0.2 + ((i % 5) as f32) * 0.1;
                }
            }
        }
        // Zero the tail rows in the reference network so it represents the exact prefix-width
        // network before schema growth.
        for row in &mut full_params {
            if row.name == "q1.weight" || row.name == "v1.weight" {
                for v in &mut row.values[OLD_WIDTH * HIDDEN[0]..] {
                    *v = 0.0;
                }
            }
        }
        let ref_cpu = CpuPolicy::from_params(&full_params).expect("ref cpu");
        let device = Device::<CpuBackend>::default();
        let ref_net = PolicyValueNet::<CpuBackend>::from_params(&full_params, &device)
            .expect("ref burn net");

        // Build a genuine v2 prefix-width checkpoint JSON whose feature_sha256 matches the prefix.
        let mut old_params = full_params.clone();
        for row in &mut old_params {
            if row.name == "q1.weight" || row.name == "v1.weight" {
                row.shape = vec![OLD_WIDTH, HIDDEN[0]];
                row.values.truncate(OLD_WIDTH * HIDDEN[0]);
            }
        }
        let prefix_sha = FeatureSchema::new(
            FeatureSchema::v28().names[..OLD_WIDTH].to_vec(),
        )
        .fingerprint();
        let old_checkpoint = Checkpoint {
            kind: CHECKPOINT_KIND.to_owned(),
            schema_version: SCHEMA_VERSION,
            feature_width: OLD_WIDTH,
            feature_sha256: prefix_sha.clone(),
            hidden: HIDDEN.to_vec(),
            params: old_params,
            provenance: TrainProvenance::now("test-prefix"),
        };
        let old_json = serde_json::to_string(&old_checkpoint).expect("serialize");

        // Loading upgrades width, fingerprint, and zero-pads q1.weight and v1.weight while keeping
        // all LayerNorm parameters untouched.
        let loaded = Checkpoint::from_json(&old_json).expect("prefix checkpoint loads");
        assert_eq!(loaded.feature_width, FEATURE_WIDTH);
        assert_eq!(loaded.feature_sha256, FeatureSchema::v28().fingerprint());
        assert_eq!(loaded.params.len(), PARAM_SLAB_COUNT);
        for name in ["q1.weight", "v1.weight"] {
            let row = loaded.params.iter().find(|r| r.name == name).expect(name);
            assert_eq!(row.shape, vec![FEATURE_WIDTH, HIDDEN[0]]);
            assert_eq!(row.values.len(), FEATURE_WIDTH * HIDDEN[0]);
            assert!(
                row.values[OLD_WIDTH * HIDDEN[0]..].iter().all(|v| *v == 0.0),
                "{name} padded tail must be exact 0.0"
            );
        }
        for name in [
            "ln_q1.gamma",
            "ln_q1.beta",
            "ln_q2.gamma",
            "ln_q2.beta",
            "ln_v1.gamma",
            "ln_v1.beta",
            "ln_v2.gamma",
            "ln_v2.beta",
        ] {
            let before = full_params.iter().find(|r| r.name == name).expect(name);
            let after = loaded.params.iter().find(|r| r.name == name).expect(name);
            assert_eq!(before, after, "{name} must be untouched by prefix upgrade");
        }

        let loaded_cpu = CpuPolicy::from_checkpoint(&loaded).expect("cpu policy");
        let loaded_net = PolicyValueNet::<CpuBackend>::from_params(&loaded.params, &device)
            .expect("burn net");

        // Construct rows with non-zero values in the newly padded tail slots.
        let mut rows_with_tail = vec![vec![0.0f32; FEATURE_WIDTH]; 4];
        for (i, row) in rows_with_tail.iter_mut().enumerate() {
            row[0] = 0.25 * (i as f32 + 1.0);
            row[10] = -0.5 + 0.3 * i as f32;
            row[1016] = 0.75;
            row[OLD_WIDTH - 1] = 1.0;
            row[OLD_WIDTH] = 0.4 * (i as f32 + 1.0);
            row[OLD_WIDTH + 1] = 0.9 * (i as f32 + 1.0);
        }
        let mut rows_zero_tail = rows_with_tail.clone();
        for row in &mut rows_zero_tail {
            row[OLD_WIDTH] = 0.0;
            row[OLD_WIDTH + 1] = 0.0;
        }

        // CpuPolicy: bit-identical logits and value with or without tail features.
        let cpu_logits_ref = ref_cpu.logits_of_rows(&rows_zero_tail).expect("ref logits");
        let cpu_logits_padded = loaded_cpu
            .logits_of_rows(&rows_with_tail)
            .expect("padded logits");
        assert_eq!(
            cpu_logits_ref.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            cpu_logits_padded.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "CpuPolicy logits must be bit-identical"
        );
        let cpu_val_ref = ref_cpu.value_of_rows(&rows_zero_tail).expect("ref value");
        let cpu_val_padded = loaded_cpu.value_of_rows(&rows_with_tail).expect("padded value");
        assert_eq!(
            cpu_val_ref.to_bits(),
            cpu_val_padded.to_bits(),
            "CpuPolicy value must be bit-identical"
        );

        // PolicyValueNet (Burn): bit-identical logits and value with or without tail features.
        let flat_ref: Vec<f32> = rows_zero_tail.iter().flatten().copied().collect();
        let flat_pad: Vec<f32> = rows_with_tail.iter().flatten().copied().collect();
        let burn_logits_ref = host_values(
            ref_net
                .logits(Tensor::from_data(
                    TensorData::new(flat_ref, [1, rows_zero_tail.len(), FEATURE_WIDTH]),
                    &device,
                ))
                .reshape([rows_zero_tail.len()]),
        );
        let burn_logits_padded = host_values(
            loaded_net
                .logits(Tensor::from_data(
                    TensorData::new(flat_pad, [1, rows_with_tail.len(), FEATURE_WIDTH]),
                    &device,
                ))
                .reshape([rows_with_tail.len()]),
        );
        assert_eq!(
            burn_logits_ref.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            burn_logits_padded.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "PolicyValueNet logits must be bit-identical"
        );
        let burn_val_ref = host_values(
            ref_net
                .value(Tensor::from_data(
                    TensorData::new(state_summary(&rows_zero_tail), [1, FEATURE_WIDTH]),
                    &device,
                ))
                .reshape([1]),
        )[0];
        let burn_val_padded = host_values(
            loaded_net
                .value(Tensor::from_data(
                    TensorData::new(state_summary(&rows_with_tail), [1, FEATURE_WIDTH]),
                    &device,
                ))
                .reshape([1]),
        )[0];
        assert_eq!(
            burn_val_ref.to_bits(),
            burn_val_padded.to_bits(),
            "PolicyValueNet value must be bit-identical"
        );

        // Foreign prefix-width schema (non-prefix fingerprint) is still refused.
        let mut foreign = old_checkpoint.clone();
        foreign.feature_sha256 = "f".repeat(64);
        assert!(matches!(
            Checkpoint::from_json(&serde_json::to_string(&foreign).expect("json")),
            Err(MlpError::SchemaMismatch { .. })
        ));

        // Prefix checkpoint with mismatched q1.weight width is still refused.
        let mut bad_shape = old_checkpoint;
        if let Some(q1) = bad_shape.params.iter_mut().find(|r| r.name == "q1.weight") {
            q1.shape = vec![OLD_WIDTH - 1, HIDDEN[0]];
            q1.values.truncate((OLD_WIDTH - 1) * HIDDEN[0]);
        }
        assert!(matches!(
            Checkpoint::from_json(&serde_json::to_string(&bad_shape).expect("json")),
            Err(MlpError::BadShape { .. })
        ));
    }

    #[test]
    fn committed_v1_checkpoint_is_refused_with_a_clear_kind_mismatch() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../checkpoints/easy-off-44219973651.json");
        let raw_text = std::fs::read_to_string(&path).expect("committed v1 checkpoint exists");
        let raw_ck: Checkpoint = serde_json::from_str(&raw_text).expect("raw json parses");
        assert_eq!(raw_ck.kind, "ordr-mlp-policy-value-v1");

        let err = Checkpoint::load(&path).expect_err("legacy v1 checkpoint must be refused");
        assert_eq!(
            err,
            MlpError::BadCheckpointKind {
                expected: CHECKPOINT_KIND,
                found: "ordr-mlp-policy-value-v1".to_owned(),
            }
        );
        let msg = err.to_string();
        assert!(
            msg.contains("ordr-mlp-policy-value-v1") && msg.contains(CHECKPOINT_KIND),
            "helpful error message must name both v1 and v2 kinds: {msg}"
        );
    }

    #[test]
    fn a_checkpoint_missing_or_duplicating_layernorm_slabs_is_refused() {
        let policy = CpuPolicy::fresh().expect("fresh");
        let checkpoint = Checkpoint::new(policy.params(), TrainProvenance::now("test"));

        // Removing any LayerNorm slab fails validation.
        let mut missing_ln = checkpoint.clone();
        missing_ln.params.retain(|row| row.name != "ln_q1.gamma");
        assert!(matches!(
            missing_ln.validate(),
            Err(MlpError::BadCheckpoint(ref msg)) if msg.contains("ln_q1.gamma")
        ));

        // Extra unexpected parameter slab fails the 20-slab validation check.
        let mut extra_slab = checkpoint;
        extra_slab.params.push(ParamRow {
            name: "extra.bias".to_owned(),
            shape: vec![1],
            values: vec![0.0],
        });
        assert!(matches!(
            extra_slab.validate(),
            Err(MlpError::BadCheckpoint(ref msg)) if msg.contains("expected 20")
        ));
    }

    #[test]
    fn provenance_lineage_fields_round_trip_and_v5_checkpoint_loads_cleanly() {
        let policy = CpuPolicy::fresh().expect("fresh");
        let mut prov = TrainProvenance::now("lineage-test");
        prov.mode = "isekai".to_owned();
        prov.unordered = true;
        prov.diagnostic_only = true;
        let checkpoint = Checkpoint::new(policy.params(), prov);
        let json = checkpoint.to_json().expect("serialize");
        let decoded = Checkpoint::from_json(&json).expect("deserialize");
        assert_eq!(decoded.provenance.mode, "isekai");
        assert!(decoded.provenance.unordered);
        assert!(decoded.provenance.diagnostic_only);

        // Existing v5 (1079-wide) checkpoint without `unordered` loads and zero-pads to 1114.
        let v5_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("checkpoints")
            .join("easy-off-v5.json");
        if v5_path.is_file() {
            let v5 = Checkpoint::load(&v5_path).expect("easy-off-v5.json must load cleanly");
            assert_eq!(v5.feature_width, FEATURE_WIDTH);
            assert_eq!(v5.provenance.mode, "off");
            assert!(!v5.provenance.unordered);
            assert!(!v5.provenance.diagnostic_only);
        }
    }

    #[test]
    fn logits_into_deduplicates_identical_action_overrides_bit_identically() {
        let policy = CpuPolicy::fresh().expect("fresh");
        let mut template = vec![0.0f32; FEATURE_WIDTH];
        template[0] = 0.4;
        template[1] = 1.25;
        let mut row_move = template.clone();
        row_move[50] = 1.0;
        row_move[820] = 0.57;
        let mut row_store = template.clone();
        row_store[1009] = 1.0;
        let mut row_adv = template.clone();
        row_adv[49] = 1.0;

        let mut rows = Vec::new();
        for _ in 0..12 {
            rows.push(row_move.clone());
        }
        rows.push(row_adv.clone());
        for _ in 0..10 {
            rows.push(row_store.clone());
        }
        let mut compressed = FeatureRows::from_template(template).expect("template");
        for r in &rows {
            compressed.push_row(r).expect("push");
        }
        let mut scratch = PolicyScratch::new();
        policy.logits_into(&compressed, &mut scratch).expect("logits");
        let got = scratch.logits.clone();

        let single_logits = policy.logits_of_rows(&[row_move, row_adv, row_store]).expect("single");
        for &g in &got[..12] {
            assert_eq!(g.to_bits(), single_logits[0].to_bits());
        }
        assert_eq!(got[12].to_bits(), single_logits[1].to_bits());
        for &g in &got[13..23] {
            assert_eq!(g.to_bits(), single_logits[2].to_bits());
        }
    }
}
