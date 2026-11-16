//! PPO with CPU rollouts and GPU updates.
//!
//! # The objective
//!
//! The map pays only a terminal `+1` (clear) or `-1` (defeat); every other step pays `0.0`. With
//! `γ = 1` the return of every decision in an episode is that same terminal reward, so the advantage
//! is `A_t = R - V(s_t)` and the value head regresses onto `R`. Nothing else enters the loss:
//!
//! ```text
//! ratio   = exp(log π_new(a|s) - log π_old(a|s))
//! L_policy = -mean( min(ratio·A, clamp(ratio, 1-ε, 1+ε)·A) )
//! L_value  =  mean( (V(s) - R)^2 )
//! L        =  L_policy + c_v·L_value - c_ent·H(π)
//! ```
//!
//! `c_ent` defaults to `0.0`. An entropy bonus is not a reward, but leaving it off by default keeps
//! the run's only learning signal the map's win/loss, and a caller that wants exploration can raise
//! it explicitly.
//!
//! # Why rollouts are on the CPU
//!
//! The simulator is the cost: every decision evaluates `feature_vector` for each legal action, which
//! is 1,043 `f64` writes per action on the CPU no matter what. A rollout is a sequential chain of
//! those, one per step, so batching cannot amortise it. The episodes are independent of each other,
//! so they fan out over `rayon` instead, and the GPU is left to the part it is actually good at: the
//! minibatch forward/backward of the two 1,043-wide MLPs.
//!
//! Weights are copied device→host once per update, and each rollout thread builds its own CPU copy of
//! the network from those parameters, so no tensor is shared across threads.

use burn::module::AutodiffModule;
use burn::optim::{AdamConfig, GradientsParams, Optimizer};
use burn::prelude::*;
use burn::tensor::activation::log_softmax;
use burn::tensor::backend::AutodiffBackend;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use or_ordr_core::episode::Difficulty;
use or_ordr_learn::eval::Selection;
use or_ordr_learn::reinforce::seed_stream;
use or_ordr_learn::DifficultyLabel;
use or_ordr_learn::{compute_state_features, feature_vector_with_state, Lcg, Sim};

pub use crate::batch::Payload;
use crate::batch::{build_payload, log_prob_of, sample_index, softmax, StepSample};
use crate::net::{
    state_summary, Checkpoint, CpuAutodiff, CpuPolicy, GpuAutodiff, ParamRow, PolicyValueNet,
    TrainProvenance,
};
use crate::{MlpError, ResolvedDevice};

/// What a training run is told: which difficulty, which train seeds, how long.
#[derive(Debug, Clone, PartialEq)]
pub struct MlpTrainSpec {
    pub difficulty: Difficulty,
    /// Seeds from the train split (`2000..3000`). The run cycles through them; the CLI is what
    /// refuses a seed outside the band.
    pub seeds: Vec<u64>,
    /// Episodes rolled out per PPO update.
    pub episodes_per_update: usize,
    pub updates: usize,
    /// Step cap per episode. A capped episode is truncated and never trains.
    pub max_steps: usize,
    /// The caller bypassed the difficulty's fidelity gate on purpose (`train-mlp
    /// --allow-open-gates`). It changes nothing about the run; it stamps the checkpoint's provenance
    /// so a diagnostic checkpoint cannot be mistaken for promotion evidence later.
    pub diagnostic_only: bool,
}

/// PPO and optimiser hyper-parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct PpoConfig {
    pub learning_rate: f64,
    /// PPO's clip range `ε`.
    pub clip: f64,
    /// Passes over each collected batch.
    pub epochs: usize,
    pub minibatch: usize,
    pub value_coef: f64,
    /// `0.0` by default: the reward stays the map's win/loss only.
    pub entropy_coef: f64,
    /// Seed for the minibatch shuffle and for the CPU initialisation, so a run replays its own
    /// order. The weights themselves come from the framework's initialiser.
    pub seed: u64,
}

impl Default for PpoConfig {
    fn default() -> Self {
        Self {
            learning_rate: 3.0e-4,
            clip: 0.2,
            epochs: 4,
            minibatch: 64,
            value_coef: 0.5,
            entropy_coef: 0.0,
            seed: 0x0d15_ea5e_5bad_5eed,
        }
    }
}

impl PpoConfig {
    pub fn validate(&self) -> Result<(), MlpError> {
        if !(self.learning_rate.is_finite() && self.learning_rate > 0.0) {
            return Err(MlpError::Config(
                "--lr must be a positive finite number".to_owned(),
            ));
        }
        if !(self.clip.is_finite() && self.clip > 0.0 && self.clip < 1.0) {
            return Err(MlpError::Config(
                "--clip must be in (0, 1): a clip of 0 freezes the ratio and 1 disables clipping"
                    .to_owned(),
            ));
        }
        if self.epochs == 0 {
            return Err(MlpError::Config("--epochs must be >= 1".to_owned()));
        }
        if self.minibatch == 0 {
            return Err(MlpError::Config("--minibatch must be >= 1".to_owned()));
        }
        if !(self.value_coef.is_finite() && self.value_coef >= 0.0) {
            return Err(MlpError::Config(
                "--value-coef must be a finite number >= 0".to_owned(),
            ));
        }
        if !(self.entropy_coef.is_finite() && self.entropy_coef >= 0.0) {
            return Err(MlpError::Config(
                "--entropy-coef must be a finite number >= 0".to_owned(),
            ));
        }
        Ok(())
    }
}

/// One PPO update's run log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PpoUpdateReport {
    pub update: usize,
    pub episodes: usize,
    pub wins: usize,
    pub losses: usize,
    pub truncated: usize,
    /// Wins with an empty line (`win and len(line) == 0`), the linear lane's promotion metric.
    pub clears_unit_zero: usize,
    pub mean_return: f64,
    pub mean_rounds: f64,
    pub decisions: usize,
    pub usable_decisions: usize,
    pub policy_loss: f64,
    pub value_loss: f64,
    pub entropy: f64,
    pub mean_ratio: f64,
    pub clip_fraction: f64,
    pub params_l2: f64,
}

/// The whole run's report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PpoReport {
    pub device: String,
    pub updates: Vec<PpoUpdateReport>,
}

impl PpoReport {
    pub fn last(&self) -> Option<&PpoUpdateReport> {
        self.updates.last()
    }

    /// Wins over the final update's episodes, the only number a caller should read as progress.
    pub fn final_win_rate(&self) -> f64 {
        match self.last() {
            Some(report) if report.episodes > 0 => report.wins as f64 / report.episodes as f64,
            _ => 0.0,
        }
    }
}

/// One episode's rollouts and its map outcome.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EpisodeRun {
    pub samples: Vec<StepSample>,
    pub won: bool,
    pub lost: bool,
    pub truncated: bool,
    pub rounds: u32,
    pub steps: usize,
    pub line_count: f64,
    pub terminal_reward: f64,
}

/// Drive one episode with the CPU copy of the policy.
///
/// Sampling is the policy's own softmax over the legal actions only, with the uniform draw coming
/// from [`seed_stream`] — the same per-seed stream the linear lane uses, so a seed's action sequence
/// does not depend on the order episodes ran in.
pub(crate) fn run_episode<S: Sim>(
    sim: &mut S,
    policy: &CpuPolicy,
    seed: u64,
    max_steps: usize,
    selection: Selection,
) -> Result<EpisodeRun, MlpError> {
    sim.reset(seed);
    let mut draw = seed_stream(seed);
    let mut samples: Vec<StepSample> = Vec::new();
    let mut done = false;
    let mut won = false;
    let mut lost = false;

    while !done && samples.len() < max_steps {
        let observation = sim.observe();
        let legal = sim.legal_actions();
        if legal.is_empty() {
            return Err(MlpError::EmptyActions);
        }
        // The observation-only block is the same in every action's row, so it is measured once per
        // decision and copied into each row (the `f32` tensor payload is still per action).
        let state = compute_state_features(&observation);
        let rows: Vec<Vec<f32>> = legal
            .iter()
            .map(|action| {
                feature_vector_with_state(&state, &observation, action)
                    .iter()
                    .map(|v| *v as f32)
                    .collect()
            })
            .collect();
        let logits = policy.logits(&rows)?;
        let probabilities = softmax(&logits);
        let index = match selection {
            Selection::Argmax => crate::batch::argmax(&logits),
            Selection::Sample => sample_index(&probabilities, draw()),
        };
        let log_prob = log_prob_of(&probabilities, index);
        let value = policy.value(&state_summary(&rows))?;
        let round = observation.round.max(0.0) as u32;
        let token = legal[index].as_str().to_owned();
        let step = sim.step(legal[index].clone());
        done = step.done;
        won = step.info.won;
        lost = step.info.lost;
        samples.push(StepSample {
            rows,
            chosen: index,
            chosen_token: token,
            log_prob,
            value,
            // Filled in once the episode has an outcome; a truncated episode keeps `0.0` and is
            // marked unusable below, so it can never train.
            episode_return: 0.0,
            round,
            usable: false,
        });
    }

    let observation = sim.observe();
    let terminal_reward = if won {
        1.0
    } else if lost {
        -1.0
    } else {
        0.0
    };
    // A truncated episode has no map outcome, so no step of it may train.
    let usable = done && (won || lost);
    for sample in &mut samples {
        sample.episode_return = terminal_reward;
        sample.usable = usable;
    }
    Ok(EpisodeRun {
        steps: samples.len(),
        samples,
        won,
        lost,
        truncated: !done,
        rounds: observation.round.max(0.0) as u32,
        line_count: observation.line_count,
        terminal_reward,
    })
}

/// Train a policy/value network with PPO.
///
/// `make` builds a fresh simulator per episode (seeded), so the fan-out owns its simulators.
pub fn train_ppo<S, F>(
    spec: &MlpTrainSpec,
    config: &PpoConfig,
    pool: &rayon::ThreadPool,
    device: &ResolvedDevice,
    init: Option<&Checkpoint>,
    make: F,
) -> Result<(Checkpoint, PpoReport), MlpError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    config.validate()?;
    if spec.updates == 0 {
        return Err(MlpError::Config("--updates must be >= 1".to_owned()));
    }
    if spec.episodes_per_update == 0 {
        return Err(MlpError::Config(
            "--episodes-per-update must be >= 1".to_owned(),
        ));
    }
    if spec.max_steps == 0 {
        return Err(MlpError::Config("--max-steps must be >= 1".to_owned()));
    }
    if spec.seeds.is_empty() {
        return Err(MlpError::Config("the seed list is empty".to_owned()));
    }
    match device {
        ResolvedDevice::Cpu => {
            train_with::<CpuAutodiff, S, F>(spec, config, pool, "cpu (ndarray)", init, make)
        }
        ResolvedDevice::Gpu { adapter } => train_with::<GpuAutodiff, S, F>(
            spec,
            config,
            pool,
            &format!("gpu (wgpu): {adapter}"),
            init,
            make,
        ),
    }
}

fn train_with<B, S, F>(
    spec: &MlpTrainSpec,
    config: &PpoConfig,
    pool: &rayon::ThreadPool,
    device_label: &str,
    init: Option<&Checkpoint>,
    make: F,
) -> Result<(Checkpoint, PpoReport), MlpError>
where
    B: AutodiffBackend,
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let device = Device::<B>::default();
    let mut model: PolicyValueNet<B> = match init {
        Some(checkpoint) => PolicyValueNet::from_params(&checkpoint.params, &device)?,
        None => PolicyValueNet::new(&device),
    };
    let mut optimizer = AdamConfig::new().init::<B, PolicyValueNet<B>>();
    let mut updates = Vec::with_capacity(spec.updates);
    let mut shuffle = Lcg::new(config.seed);

    for update in 0..spec.updates {
        let seeds: Vec<u64> = (0..spec.episodes_per_update)
            .map(|offset| {
                spec.seeds[(update * spec.episodes_per_update + offset) % spec.seeds.len()]
            })
            .collect();
        // Device -> host once per update: the rollout threads each build their own CPU copy from
        // these parameters, so nothing tensor-shaped crosses a thread boundary.
        let params: Vec<ParamRow> = model.clone().valid().params();
        let runs: Vec<EpisodeRun> = pool.install(|| {
            seeds
                .par_iter()
                .map(|seed| {
                    let policy = CpuPolicy::from_params(&params)?;
                    let mut sim = make(*seed);
                    run_episode(&mut sim, &policy, *seed, spec.max_steps, Selection::Sample)
                })
                .collect::<Result<Vec<_>, MlpError>>()
        })?;

        let mut usable: Vec<StepSample> = Vec::new();
        let mut decisions = 0usize;
        for run in &runs {
            decisions += run.steps;
            if run.truncated {
                continue;
            }
            usable.extend(run.samples.iter().cloned());
        }
        let usable_decisions = usable.len();
        let mut aggregate = UpdateAggregate::default();
        if !usable.is_empty() {
            for epoch in 0..config.epochs {
                let mut order: Vec<usize> = (0..usable.len()).collect();
                shuffle_permutation(&mut order, &mut shuffle);
                for chunk in order.chunks(config.minibatch) {
                    let batch: Vec<&StepSample> =
                        chunk.iter().map(|index| &usable[*index]).collect();
                    let payload = build_payload(&batch)?;
                    let (next_model, metrics) =
                        update_once::<B, _>(model, &mut optimizer, &payload, config, &device)?;
                    model = next_model;
                    aggregate.absorb(&metrics, epoch);
                }
            }
            aggregate.normalise();
        }

        let episodes = runs.len();
        let wins = runs.iter().filter(|run| run.won).count();
        let losses = runs.iter().filter(|run| run.lost).count();
        let truncated = runs.iter().filter(|run| run.truncated).count();
        let clears_unit_zero = runs
            .iter()
            .filter(|run| run.won && run.line_count == 0.0)
            .count();
        let mean_return = if episodes == 0 {
            0.0
        } else {
            runs.iter().map(|run| run.terminal_reward).sum::<f64>() / episodes as f64
        };
        let mean_rounds = if episodes == 0 {
            0.0
        } else {
            runs.iter().map(|run| f64::from(run.rounds)).sum::<f64>() / episodes as f64
        };
        let params_l2 = {
            let rows: Vec<ParamRow> = model.clone().valid().params();
            rows.iter()
                .flat_map(|row| row.values.iter())
                .map(|value| f64::from(*value) * f64::from(*value))
                .sum::<f64>()
                .sqrt()
        };
        updates.push(PpoUpdateReport {
            update: update + 1,
            episodes,
            wins,
            losses,
            truncated,
            clears_unit_zero,
            mean_return,
            mean_rounds,
            decisions,
            usable_decisions,
            policy_loss: aggregate.policy_loss,
            value_loss: aggregate.value_loss,
            entropy: aggregate.entropy,
            mean_ratio: aggregate.mean_ratio,
            clip_fraction: aggregate.clip_fraction,
            params_l2,
        });
    }

    let params: Vec<ParamRow> = model.clone().valid().params();
    let mut provenance = TrainProvenance::now("train-mlp");
    provenance.difficulty = spec.difficulty.stage_label().to_owned();
    provenance.seed_start = spec.seeds.first().copied().unwrap_or(0);
    provenance.episodes = spec.seeds.len();
    provenance.updates = spec.updates;
    provenance.device = device_label.to_owned();
    provenance.diagnostic_only = spec.diagnostic_only;
    let checkpoint = Checkpoint::new(params, provenance);
    Ok((
        checkpoint,
        PpoReport {
            device: device_label.to_owned(),
            updates,
        },
    ))
}

fn shuffle_permutation(order: &mut [usize], rng: &mut Lcg) {
    for index in (1..order.len()).rev() {
        let pick = (rng.next_u64() % (index as u64 + 1)) as usize;
        order.swap(index, pick);
    }
}

#[derive(Debug, Clone)]
struct UpdateMetrics {
    policy_loss: f64,
    value_loss: f64,
    entropy: f64,
    mean_ratio: f64,
    clip_fraction: f64,
}

#[derive(Debug, Clone, Default)]
struct UpdateAggregate {
    policy_loss: f64,
    value_loss: f64,
    entropy: f64,
    mean_ratio: f64,
    clip_fraction: f64,
    steps: usize,
}

impl UpdateAggregate {
    fn absorb(&mut self, metrics: &UpdateMetrics, _epoch: usize) {
        self.policy_loss += metrics.policy_loss;
        self.value_loss += metrics.value_loss;
        self.entropy += metrics.entropy;
        self.mean_ratio += metrics.mean_ratio;
        self.clip_fraction += metrics.clip_fraction;
        self.steps += 1;
    }

    fn normalise(&mut self) {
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
pub(crate) struct BatchTensors<B: Backend> {
    log_probs: Tensor<B, 2>,
    values: Tensor<B, 1>,
}

pub(crate) fn forward_batch<B: Backend>(
    model: &PolicyValueNet<B>,
    payload: &Payload,
    device: &Device<B>,
) -> BatchTensors<B> {
    let [batch, actions, width] = payload.shape();
    let rows: Tensor<B, 3> = Tensor::from_data(
        TensorData::new(payload.rows.clone(), [batch, actions, width]),
        device,
    );
    let state: Tensor<B, 2> = Tensor::from_data(
        TensorData::new(payload.state.clone(), [batch, width]),
        device,
    );
    let logits = model.logits(rows).reshape([batch, actions]);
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

fn update_once<B, O>(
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
    let tensors = forward_batch(&model, payload, device);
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

    let ratio = (new_log_prob - old_log_prob).exp();
    let clipped = ratio.clone().clamp(1.0 - config.clip, 1.0 + config.clip);
    let surrogate = (ratio.clone() * advantage.clone()).min_pair(clipped * advantage.clone());
    let policy_loss = surrogate.mean().neg();
    let value_loss = (tensors.values.clone() - returns).powi_scalar(2).mean();
    let probabilities = tensors.log_probs.clone().exp();
    let entropy = (probabilities * tensors.log_probs.clone())
        .sum_dim(1)
        .mean()
        .neg();

    let loss = policy_loss.clone() + value_loss.clone().mul_scalar(config.value_coef)
        - entropy.clone().mul_scalar(config.entropy_coef);

    // Ratio diagnostics are read before the step, so the numbers describe this minibatch's data.
    let ratio_values = host_values(ratio);
    let mean_ratio = mean_of(&ratio_values);
    let clip_fraction = if ratio_values.is_empty() {
        f64::NAN
    } else {
        let high = (1.0 + config.clip) as f32;
        let low = (1.0 - config.clip) as f32;
        ratio_values
            .iter()
            .filter(|value| **value > high || **value < low)
            .count() as f64
            / ratio_values.len() as f64
    };
    let metrics = UpdateMetrics {
        policy_loss: host_scalar(policy_loss.clone()),
        value_loss: host_scalar(value_loss),
        entropy: host_scalar(entropy),
        mean_ratio,
        clip_fraction,
    };

    if !host_scalar(loss.clone()).is_finite() {
        return Err(MlpError::Config(
            "the PPO loss became non-finite; the update was refused and the weights kept"
                .to_owned(),
        ));
    }
    let gradients = GradientsParams::from_grads(loss.backward(), &model);
    let model = optimizer.step(config.learning_rate, model, gradients);
    Ok((model, metrics))
}

/// Every value of a tensor as host `f32`.
pub(crate) fn host_values<B: Backend, const D: usize>(tensor: Tensor<B, D>) -> Vec<f32> {
    tensor
        .into_data()
        .convert::<f32>()
        .to_vec::<f32>()
        .unwrap_or_default()
}

fn mean_of(values: &[f32]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.iter().map(|value| f64::from(*value)).sum::<f64>() / values.len() as f64
}

/// First value of a tensor as `f64`.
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
    use or_ordr_learn::ActionId;

    /// A two-action bandit: `advance` pays `+1`, `hold` pays `-1`. Not a model of ORDR; the smallest
    /// environment on which a broken PPO wiring is visible.
    struct ToggleSim {
        decided: bool,
    }

    impl Sim for ToggleSim {
        fn observe(&mut self) -> or_ordr_learn::Observation {
            or_ordr_learn::Observation::default()
        }
        fn legal_actions(&mut self) -> Vec<ActionId> {
            vec![ActionId::from("advance"), ActionId::from("hold")]
        }
        fn step(&mut self, action: ActionId) -> or_ordr_learn::StepResult {
            self.decided = true;
            let won = action.as_str() == "advance";
            or_ordr_learn::StepResult {
                reward: if won { 1.0 } else { -1.0 },
                done: true,
                info: or_ordr_learn::StepInfo {
                    accepted: true,
                    won,
                    lost: !won,
                },
            }
        }
        fn reset(&mut self, _seed: u64) {
            self.decided = false;
        }
    }

    fn run(spec: &MlpTrainSpec, config: &PpoConfig) -> (Checkpoint, PpoReport) {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        train_ppo(spec, config, &pool, &ResolvedDevice::Cpu, None, |_seed| {
            ToggleSim { decided: false }
        })
        .expect("train")
    }

    #[test]
    fn one_rollout_keeps_the_terminal_reward_and_drops_a_truncated_episode() {
        let policy = CpuPolicy::fresh().expect("policy");
        let mut sim = ToggleSim { decided: false };
        let run = run_episode(&mut sim, &policy, 2000, 4, Selection::Sample).expect("episode");
        assert_eq!(run.steps, 1);
        assert!(run.won || run.lost);
        assert!(!run.truncated);
        assert!(run.samples[0].usable);
        assert_eq!(run.samples[0].episode_return, run.terminal_reward);
        assert_eq!(run.samples[0].rows.len(), 2);

        let truncated = run_episode(&mut sim, &policy, 2001, 0, Selection::Sample)
            .expect("an empty cap is not an error");
        assert_eq!(truncated.steps, 0);
        assert!(truncated.truncated);
    }

    #[test]
    fn ppo_updates_and_records_a_finite_loss() {
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            seeds: vec![2000, 2001, 2002, 2003],
            episodes_per_update: 2,
            updates: 3,
            max_steps: 4,
            diagnostic_only: false,
        };
        let config = PpoConfig {
            minibatch: 2,
            epochs: 2,
            ..PpoConfig::default()
        };
        let (checkpoint, report) = run(&spec, &config);
        assert_eq!(report.updates.len(), 3);
        for update in &report.updates {
            assert_eq!(update.episodes, 2);
            assert_eq!(update.usable_decisions, 2);
            assert!(update.policy_loss.is_finite(), "{update:?}");
            assert!(update.value_loss.is_finite(), "{update:?}");
            assert!(update.params_l2 > 0.0);
        }
        // The bandit is deterministic, so every episode returns exactly +1 or -1 and the mean over
        // the update is bounded by 1.
        for update in &report.updates {
            assert!(update.mean_return.abs() <= 1.0, "{update:?}");
            assert_eq!(update.wins + update.losses, update.episodes, "{update:?}");
        }
        let reloaded = Checkpoint::from_json(&checkpoint.to_json().expect("json")).expect("reload");
        assert_eq!(reloaded.params, checkpoint.params);
    }

    #[test]
    fn an_all_zero_reward_bandit_still_produces_a_value_target() {
        // Both actions lose, so every advantage is `-1 - V` and the value head still has signal.
        struct Loser;
        impl Sim for Loser {
            fn observe(&mut self) -> or_ordr_learn::Observation {
                or_ordr_learn::Observation::default()
            }
            fn legal_actions(&mut self) -> Vec<ActionId> {
                vec![ActionId::from("a"), ActionId::from("b")]
            }
            fn step(&mut self, _action: ActionId) -> or_ordr_learn::StepResult {
                or_ordr_learn::StepResult {
                    reward: -1.0,
                    done: true,
                    info: or_ordr_learn::StepInfo {
                        accepted: true,
                        won: false,
                        lost: true,
                    },
                }
            }
            fn reset(&mut self, _seed: u64) {}
        }
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            seeds: vec![2000],
            episodes_per_update: 1,
            updates: 2,
            max_steps: 4,
            diagnostic_only: false,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let (_checkpoint, report) = train_ppo(
            &spec,
            &PpoConfig::default(),
            &pool,
            &ResolvedDevice::Cpu,
            None,
            |_seed| Loser,
        )
        .expect("train");
        assert_eq!(report.final_win_rate(), 0.0);
        assert!(report.updates.iter().all(|update| update.losses == 1));
    }

    #[test]
    fn a_clip_outside_the_open_unit_interval_is_refused() {
        for clip in [0.0, 1.0, -0.2, f64::NAN] {
            let config = PpoConfig {
                clip,
                ..PpoConfig::default()
            };
            assert!(config.validate().is_err(), "clip {clip} must be refused");
        }
    }

    #[test]
    fn the_cpu_backend_is_what_the_tests_run_on() {
        let policy = CpuPolicy::fresh().expect("policy");
        let rows = vec![vec![0.25f32; or_ordr_learn::FEATURE_WIDTH]; 3];
        let params: Vec<ParamRow> = policy.params();
        assert_eq!(params.len(), 12);
        assert_eq!(policy.logits(&rows).expect("logits").len(), 3);
    }
}
