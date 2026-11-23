//! The optimizer side: the trainer engine (GPU or host), the minibatch shuffle, the update aggregate, and the burn-autodiff reference helpers the tests compare against.
//!
//! Part of [`super`] (docs/design/2026-11-23-honest-eval-pipeline.md 10).

use super::*;

pub(super) enum TrainerEngine {
    Host(HostTrainer),
    Gpu(GpuTrainer),
}

impl TrainerEngine {
    pub(super) fn from_params(rows: &[ParamRow], use_gpu: bool) -> Result<Self, MlpError> {
        if use_gpu {
            Ok(Self::Gpu(GpuTrainer::from_params(rows)?))
        } else {
            Ok(Self::Host(HostTrainer::from_params(rows)?))
        }
    }

    pub(super) fn params(&self) -> Vec<ParamRow> {
        match self {
            Self::Host(h) => h.params(),
            Self::Gpu(g) => g.params(),
        }
    }

    pub(super) fn scale_policy_logits(&mut self, scale: f32) {
        match self {
            Self::Host(h) => h.scale_policy_logits(scale),
            Self::Gpu(g) => g.scale_policy_logits(scale),
        }
    }

    pub(super) fn clamp_qout_range(&mut self, min_norm: f32, max_norm: f32) {
        match self {
            Self::Host(h) => h.clamp_qout_range(min_norm, max_norm),
            Self::Gpu(g) => g.clamp_qout_range(min_norm, max_norm),
        }
    }

    pub(super) fn step_sil(
        &mut self,
        batch: &[&StepSample],
        lr: f64,
        sample_temp: f32,
        value_coef: f64,
        min_adv: f32,
        max_qout_norm: f32,
    ) -> Result<f64, MlpError> {
        match self {
            Self::Host(h) => h.step_sil(batch, lr, sample_temp, value_coef, min_adv, max_qout_norm),
            Self::Gpu(g) => g.step_sil(batch, lr, sample_temp, value_coef, min_adv, max_qout_norm),
        }
    }
}

pub(super) fn shuffle_permutation(order: &mut [usize], rng: &mut Lcg) {
    for index in (1..order.len()).rev() {
        let pick = (rng.next_u64() % (index as u64 + 1)) as usize;
        order.swap(index, pick);
    }
}

#[derive(Debug, Clone)]
pub(crate) struct UpdateMetrics {
    pub(crate) policy_loss: f64,
    pub(crate) value_loss: f64,
    pub(crate) entropy: f64,
    pub(crate) mean_ratio: f64,
    pub(crate) clip_fraction: f64,
    /// `mean(ratio - 1 - log ratio)`: PPO's estimator of the KL from the behaviour policy.
    pub(crate) kl: f64,
}

#[derive(Debug, Clone, Default)]
pub(super) struct UpdateAggregate {
    pub(super) policy_loss: f64,
    pub(super) value_loss: f64,
    pub(super) entropy: f64,
    pub(super) mean_ratio: f64,
    pub(super) clip_fraction: f64,
    pub(super) steps: usize,
}

impl UpdateAggregate {
    pub(super) fn absorb(&mut self, metrics: &UpdateMetrics, _epoch: usize) {
        self.policy_loss += metrics.policy_loss;
        self.value_loss += metrics.value_loss;
        self.entropy += metrics.entropy;
        self.mean_ratio += metrics.mean_ratio;
        self.clip_fraction += metrics.clip_fraction;
        self.steps += 1;
    }

    pub(super) fn normalise(&mut self) {
        if self.steps == 0 {
            return;
        }
        let n = self.steps as f64;
        self.policy_loss /= n;
        self.value_loss /= n;
        self.entropy /= n;
        self.mean_ratio /= n;
        self.clip_fraction /= n;
    }
}

/// The tensors one update reads.
#[cfg(test)]
pub(crate) struct BatchTensors<B: Backend> {
    pub(super) log_probs: Tensor<B, 2>,
    pub(super) values: Tensor<B, 1>,
}

#[cfg(test)]
pub(crate) fn forward_batch<B: Backend>(
    model: &PolicyValueNet<B>,
    payload: &Payload,
    device: &Device<B>,
) -> BatchTensors<B> {
    forward_batch_with_temp(model, payload, 1.0, device)
}

#[cfg(test)]
pub(crate) fn forward_batch_with_temp<B: Backend>(
    model: &PolicyValueNet<B>,
    payload: &Payload,
    sample_temp: f32,
    device: &Device<B>,
) -> BatchTensors<B> {
    let [batch, actions, width] = payload.shape();
    let state: Tensor<B, 2> = Tensor::from_data(
        TensorData::new(payload.state.clone(), [batch, width]),
        device,
    );
    let logits = model.logits_payload(payload, device);
    let logits = if (sample_temp - 1.0).abs() > f32::EPSILON {
        logits.div_scalar(sample_temp)
    } else {
        logits
    };
    let pad: Tensor<B, 2, Bool> = Tensor::from_bool(
        TensorData::new(payload.pad.clone(), [batch, actions]),
        device,
    );
    let logits = logits.mask_fill(pad, -1.0e9f32);
    let log_probs = log_softmax(logits, 1);
    let values = model.value(state).reshape([batch]);
    BatchTensors { log_probs, values }
}

/// `log π(a|s)` for the taken action of every row.
#[cfg(test)]
pub(crate) fn chosen_log_prob<B: Backend>(
    log_probs: &Tensor<B, 2>,
    payload: &Payload,
    device: &Device<B>,
) -> Tensor<B, 1> {
    let [batch, actions] = [payload.batch, payload.actions];
    let one_hot: Tensor<B, 2> = Tensor::from_data(
        TensorData::new(payload.chosen_one_hot.clone(), [batch, actions]),
        device,
    );
    (log_probs.clone() * one_hot).sum_dim(1).reshape([batch])
}

#[cfg(test)]
pub(super) fn update_once<B, O>(
    model: PolicyValueNet<B>,
    optimizer: &mut O,
    payload: &Payload,
    config: &PpoConfig,
    device: &Device<B>,
) -> Result<(PolicyValueNet<B>, UpdateMetrics), MlpError>
where
    B: AutodiffBackend,
    O: Optimizer<PolicyValueNet<B>, B>,
{
    let tensors = forward_batch_with_temp(&model, payload, config.sample_temp, device);
    let batch = payload.batch;
    let new_log_prob = chosen_log_prob(&tensors.log_probs, payload, device);
    let old_log_prob: Tensor<B, 1> = Tensor::from_data(
        TensorData::new(payload.old_log_prob.clone(), [batch]),
        device,
    );
    let advantage: Tensor<B, 1> =
        Tensor::from_data(TensorData::new(payload.advantage.clone(), [batch]), device);
    let returns: Tensor<B, 1> =
        Tensor::from_data(TensorData::new(payload.returns.clone(), [batch]), device);
    // One episode is one observation of the map's win/loss, so its decisions weigh `1 / T_episode`
    // and not one each: `batch::build_payload_into` writes those weights rescaled to a mean of `1.0`,
    // so the surrogate below is on the scale of the plain mean it replaces.
    let weights: Tensor<B, 1> =
        Tensor::from_data(TensorData::new(payload.weights.clone(), [batch]), device);

    let ratio = (new_log_prob - old_log_prob).exp();
    let clipped = ratio.clone().clamp(1.0 - config.clip, 1.0 + config.clip);
    let surrogate = (ratio.clone() * advantage.clone()).min_pair(clipped * advantage.clone());
    let policy_loss = (surrogate * weights).mean().neg();
    let value_loss = (tensors.values.clone() - returns).powi_scalar(2).mean();
    let probabilities = tensors.log_probs.clone().exp();
    let entropy = (probabilities * tensors.log_probs.clone())
        .sum_dim(1)
        .mean()
        .neg();

    let loss = policy_loss.clone() + value_loss.clone().mul_scalar(config.value_coef)
        - entropy.clone().mul_scalar(config.entropy_coef);

    // Pack all 4 scalar diagnostics + `ratio` into a single 1D readout and record `loss.backward()`
    // before reading back to host memory, reducing WGPU command-queue syncs from 6 per minibatch to 1.
    let packed = Tensor::cat(
        vec![
            policy_loss.reshape([1]),
            value_loss.reshape([1]),
            entropy.reshape([1]),
            loss.clone().reshape([1]),
            ratio,
        ],
        0,
    );
    let raw_grads = loss.backward();
    let packed_values = host_values(packed);
    if packed_values.len() < 4 {
        return Err(MlpError::Config(
            "the PPO loss readout was truncated; the update was refused and the weights kept"
                .to_owned(),
        ));
    }
    let policy_loss_val = f64::from(packed_values[0]);
    let value_loss_val = f64::from(packed_values[1]);
    let entropy_val = f64::from(packed_values[2]);
    let loss_val = f64::from(packed_values[3]);
    let ratio_values = &packed_values[4..];
    let mean_ratio = mean_of(ratio_values);
    let (kl, clip_fraction) = if ratio_values.is_empty() {
        (f64::NAN, f64::NAN)
    } else {
        let high = (1.0 + config.clip) as f32;
        let low = (1.0 - config.clip) as f32;
        let mut kl_sum = 0.0f64;
        let mut clipped_cnt = 0usize;
        for &r in ratio_values {
            kl_sum += f64::from(r - 1.0 - r.ln());
            if r > high || r < low {
                clipped_cnt += 1;
            }
        }
        (
            kl_sum / ratio_values.len() as f64,
            clipped_cnt as f64 / ratio_values.len() as f64,
        )
    };
    let metrics = UpdateMetrics {
        policy_loss: policy_loss_val,
        value_loss: value_loss_val,
        entropy: entropy_val,
        mean_ratio,
        clip_fraction,
        kl,
    };

    if !loss_val.is_finite() {
        return Err(MlpError::Config(
            "the PPO loss became non-finite; the update was refused and the weights kept"
                .to_owned(),
        ));
    }
    let gradients = GradientsParams::from_grads(raw_grads, &model);
    let model = optimizer.step(config.learning_rate, model, gradients);
    Ok((model, metrics))
}

/// Every value of a tensor as host `f32`.
#[cfg(test)]
pub(crate) fn host_values<B: Backend, const D: usize>(tensor: Tensor<B, D>) -> Vec<f32> {
    tensor
        .into_data()
        .convert::<f32>()
        .to_vec::<f32>()
        .unwrap_or_default()
}

#[cfg(test)]
pub(super) fn mean_of(values: &[f32]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.iter().map(|value| f64::from(*value)).sum::<f64>() / values.len() as f64
}

/// First value of a tensor as `f64`.
#[cfg(test)]
pub(crate) fn host_scalar<B: Backend, const D: usize>(tensor: Tensor<B, D>) -> f64 {
    tensor
        .into_data()
        .convert::<f32>()
        .to_vec::<f32>()
        .ok()
        .and_then(|values| values.first().copied())
        .map(f64::from)
        .unwrap_or(f64::NAN)
}

/// Loss for one behaviour-cloning minibatch: cross-entropy on the taken action.
#[cfg(test)]
pub(crate) fn bc_loss_once<B, O>(
    model: PolicyValueNet<B>,
    optimizer: &mut O,
    payload: &Payload,
    learning_rate: f64,
    device: &Device<B>,
) -> Result<(PolicyValueNet<B>, f64), MlpError>
where
    B: AutodiffBackend,
    O: Optimizer<PolicyValueNet<B>, B>,
{
    let tensors = forward_batch(&model, payload, device);
    let new_log_prob = chosen_log_prob(&tensors.log_probs, payload, device);
    let loss = new_log_prob.mean().neg();
    let value = host_scalar(loss.clone());
    if !value.is_finite() {
        return Err(MlpError::Config(
            "the cross-entropy loss became non-finite; the update was refused".to_owned(),
        ));
    }
    let gradients = GradientsParams::from_grads(loss.backward(), &model);
    let model = optimizer.step(learning_rate, model, gradients);
    Ok((model, value))
}
