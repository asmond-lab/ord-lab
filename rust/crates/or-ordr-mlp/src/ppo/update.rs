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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::batch::{Payload, StepSample, build_factored_payload_into, build_payload_into};
    use crate::fast_train::HostTrainer;
    use crate::net::{CpuPolicy, ParamRow, PolicyValueNet};
    use crate::ppo::config::PpoConfig;
    use crate::ppo::rollout::run_episode_with_temp;
    use burn::module::AutodiffModule;
    use burn::prelude::Device;
    use or_ordr_learn::eval::Selection;

    #[test]
    fn sample_temp_keeps_rollout_and_forward_batch_strictly_on_policy() {
        use or_ordr_learn::BanditSim;
        let device = Device::<CpuAutodiff>::default();
        let net: PolicyValueNet<CpuAutodiff> = PolicyValueNet::new(&device);
        let params: Vec<ParamRow> = net.clone().valid().params();
        let policy = CpuPolicy::from_params(&params).expect("cpu policy");
        let temp = 0.45f32;
        let mut sim = BanditSim::new();
        let run = run_episode_with_temp(&mut sim, &policy, 2000, 4, Selection::Sample, true, temp)
            .expect("rollout");
        assert!(!run.samples.is_empty());
        let refs: Vec<&StepSample> = run.samples.iter().collect();
        let mut payload = Payload::empty();
        build_payload_into(&refs, &mut payload).expect("payload");
        let tensors = forward_batch_with_temp(&net, &payload, temp, &device);
        let new_lp = host_values(chosen_log_prob(&tensors.log_probs, &payload, &device));
        for (idx, (&old_lp, &nlp)) in payload.old_log_prob.iter().zip(&new_lp).enumerate() {
            assert!(
                (old_lp - nlp).abs() < 1e-4,
                "step {idx}: temperature-scaled rollout log_prob ({old_lp}) must match \
                 forward_batch_with_temp ({nlp}) for strictly on-policy PPO/GRPO"
            );
        }
    }

    #[test]
    fn factored_update_matches_dense_update_and_gradients() {
        use burn::optim::AdamConfig;
        use or_ordr_learn::BanditSim;
        let device = Device::<CpuAutodiff>::default();
        let net_dense: PolicyValueNet<CpuAutodiff> = PolicyValueNet::new(&device);
        let params0: Vec<ParamRow> = net_dense.clone().valid().params();
        let net_factored: PolicyValueNet<CpuAutodiff> =
            PolicyValueNet::from_params(&params0, &device).expect("clone net");
        let policy = CpuPolicy::from_params(&params0).expect("cpu policy");

        let mut samples: Vec<StepSample> = Vec::new();
        for seed in 2000..2004 {
            let mut sim = BanditSim::new();
            let mut run =
                run_episode_with_temp(&mut sim, &policy, seed, 4, Selection::Sample, true, 0.7)
                    .expect("rollout");
            samples.append(&mut run.samples);
        }
        // Make the batch ragged by trimming one sample's action list to 1 legal action.
        samples[0].features = samples[0].features.select_rows(&[samples[0].chosen]);
        samples[0].chosen = 0;

        let refs: Vec<&StepSample> = samples.iter().collect();
        let mut dense_payload = Payload::empty();
        let mut factored_payload = Payload::empty();
        build_payload_into(&refs, &mut dense_payload).expect("dense");
        build_factored_payload_into(&refs, &mut factored_payload).expect("factored");

        let config = PpoConfig::default();
        let mut opt_dense = AdamConfig::new().init();
        let mut opt_factored = AdamConfig::new().init();
        let (out_dense, m_dense) =
            update_once(net_dense, &mut opt_dense, &dense_payload, &config, &device)
                .expect("dense step");
        let (out_factored, m_factored) = update_once(
            net_factored,
            &mut opt_factored,
            &factored_payload,
            &config,
            &device,
        )
        .expect("factored step");

        assert!((m_dense.policy_loss - m_factored.policy_loss).abs() < 1e-5);
        assert!((m_dense.value_loss - m_factored.value_loss).abs() < 1e-5);
        assert!((m_dense.entropy - m_factored.entropy).abs() < 1e-5);
        assert!((m_dense.kl - m_factored.kl).abs() < 1e-5);

        let p_dense = out_dense.valid().params();
        let p_factored = out_factored.valid().params();
        for (a, b) in p_dense.iter().zip(&p_factored) {
            assert_eq!(a.name, b.name);
            for (va, vb) in a.values.iter().zip(&b.values) {
                assert!(
                    (va - vb).abs() < 1e-5,
                    "param {} diverged: {} vs {}",
                    a.name,
                    va,
                    vb
                );
            }
        }
    }

    #[test]
    fn host_trainer_matches_burn_autodiff_ppo_sil_and_soft_bc() {
        use crate::batch::{SoftBcSample, build_soft_payload_into};
        use burn::optim::AdamConfig;
        use or_ordr_learn::BanditSim;

        let device = Device::<CpuAutodiff>::default();
        let mut net: PolicyValueNet<CpuAutodiff> = PolicyValueNet::new(&device);
        let params0: Vec<ParamRow> = net.clone().valid().params();
        let mut host = HostTrainer::from_params(&params0).expect("host trainer");
        let mut opt = AdamConfig::new().init::<CpuAutodiff, PolicyValueNet<CpuAutodiff>>();
        let policy = CpuPolicy::from_params(&params0).expect("cpu policy");

        let mut samples: Vec<StepSample> = Vec::new();
        for seed in 2000..2006 {
            let mut sim = BanditSim::new();
            let mut run =
                run_episode_with_temp(&mut sim, &policy, seed, 4, Selection::Sample, true, 0.35)
                    .expect("rollout");
            samples.append(&mut run.samples);
        }
        // Make legal-set sizes ragged and episode weights heterogeneous.
        samples[0].features = samples[0].features.select_rows(&[samples[0].chosen]);
        samples[0].chosen = 0;
        samples[1].episode_decisions = 17;
        samples[2].episode_decisions = 5;

        let refs: Vec<&StepSample> = samples.iter().collect();
        let config = PpoConfig {
            sample_temp: 0.35,
            entropy_coef: 0.01,
            learning_rate: 3e-4,
            ..Default::default()
        };

        let mut payload = Payload::empty();
        // Step 1 & Step 2: two PPO steps (second exercises clipped ratios + Adam momentum t=2).
        for step in 0..2 {
            build_payload_into(&refs, &mut payload).expect("dense payload");
            let advs = payload.advantage.clone();
            let (next_net, m_burn) =
                update_once(net, &mut opt, &payload, &config, &device).expect("burn ppo");
            net = next_net;
            let m_host = host.step_ppo(&refs, &advs, &config, false).expect("host ppo");

            assert!(
                (m_burn.policy_loss - m_host.policy_loss).abs() < 1e-5,
                "step {step} policy_loss: {} vs {}",
                m_burn.policy_loss,
                m_host.policy_loss
            );
            assert!(
                (m_burn.value_loss - m_host.value_loss).abs() < 1e-5,
                "step {step} value_loss: {} vs {}",
                m_burn.value_loss,
                m_host.value_loss
            );
            assert!(
                (m_burn.entropy - m_host.entropy).abs() < 1e-5,
                "step {step} entropy: {} vs {}",
                m_burn.entropy,
                m_host.entropy
            );
            assert!(
                (m_burn.kl - m_host.kl).abs() < 1e-5,
                "step {step} kl: {} vs {}",
                m_burn.kl,
                m_host.kl
            );
        }

        // Step 3: hard-label SIL step (touches policy slabs 0..10 only, leaves value slabs 10..20 at t=2).
        build_payload_into(&refs, &mut payload).expect("sil payload");
        let (next_net, sil_burn) =
            bc_loss_once(net, &mut opt, &payload, 1.5e-4, &device).expect("burn sil");
        net = next_net;
        let sil_host = host.step_bc_hard(&refs, 1.5e-4).expect("host sil");
        assert!(
            (sil_burn - sil_host).abs() < 1e-5,
            "sil loss: {sil_burn} vs {sil_host}"
        );

        // Step 4: soft-label Replay-DAgger step followed by one more PPO step (proves value-head Adam t stayed synchronised!).
        let soft_samples: Vec<SoftBcSample> = samples
            .iter()
            .filter(|s| s.features.len() >= 2)
            .map(|s| SoftBcSample {
                features: s.features.clone(),
                targets: vec![(0, 0.7), (1, 0.3)],
            })
            .collect();
        let soft_refs: Vec<&SoftBcSample> = soft_samples.iter().collect();
        build_soft_payload_into(&soft_refs, &mut payload).expect("soft payload");
        let (next_net, soft_burn) =
            bc_loss_once(net, &mut opt, &payload, 2.0e-4, &device).expect("burn soft");
        net = next_net;
        let soft_host = host.step_bc_soft(&soft_refs, 2.0e-4).expect("host soft");
        assert!(
            (soft_burn - soft_host).abs() < 1e-5,
            "soft bc loss: {soft_burn} vs {soft_host}"
        );

        // Step 5: final PPO step after SIL + soft-BC to verify value-head Adam t=3 matches Burn!
        build_payload_into(&refs, &mut payload).expect("final ppo payload");
        let advs = payload.advantage.clone();
        let (next_net, _) =
            update_once(net, &mut opt, &payload, &config, &device).expect("burn final ppo");
        net = next_net;
        host.step_ppo(&refs, &advs, &config, false)
            .expect("host final ppo");

        let p_burn = net.valid().params();
        let p_host = host.params();
        for (a, b) in p_burn.iter().zip(&p_host) {
            assert_eq!(a.name, b.name);
            // `q_out.bias` shifts all action logits equally, so its analytical softmax gradient is
            // identically zero; `f32` cancellation residue (~1e-7) normalized by `ADAM_EPS = 1e-5`
            // across 5 steps can differ by ~1-2e-5 while all 1,406,465 active weights stay < 1e-5.
            let tol = if a.name == "q_out.bias" { 5e-5 } else { 1e-5 };
            for (idx, (va, vb)) in a.values.iter().zip(&b.values).enumerate() {
                assert!(
                    (va - vb).abs() < tol,
                    "param {}[{idx}] diverged after 5 mixed PPO/SIL/SoftBC steps: {} vs {}",
                    a.name,
                    va,
                    vb
                );
            }
        }
    }
}
