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

use std::time::Instant;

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
use or_ordr_learn::{
    compute_state_features, feature_vector_with_state, DecisionKey, Lcg, LoopWatch, Observation, Sim,
    Verdict,
};

pub use crate::batch::Payload;
use crate::batch::{
    argmax_with_priority, argmax_with_priority_allowed, build_payload, log_prob_of, sample_index,
    softmax, StepSample,
};
use crate::net::{
    state_summary, Checkpoint, CpuAutodiff, CpuPolicy, GpuAutodiff, ParamRow, PolicyValueNet,
    TrainProvenance,
};
use crate::{MlpError, ResolvedDevice};

/// What a training run is told: which difficulty, which train seeds, how long.
#[derive(Debug, Clone, PartialEq)]
pub struct MlpTrainSpec {
    pub difficulty: Difficulty,
    /// The episode mode the rollout drives (`off` or `isekai`), stamped into the checkpoint's
    /// provenance so an eval can be read against the game the policy learned (`net::TrainProvenance`).
    pub mode: String,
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
    /// Seconds the update spent rolling the episodes out (the CPU half).
    pub rollout_s: f64,
    /// Seconds it spent on the minibatch forward/backward passes (the device half), excluding the
    /// rollout and the final weight copy.
    pub train_s: f64,
    /// Seconds from the start of this update to its log line, so a reader of a tee'd stdout can
    /// total the run without timing the process around it.
    pub elapsed_s: f64,
    /// Steps the round clock played instead of a policy decision. A sampled rollout never takes
    /// one (see [`run_episode`]), so this is the measured half of that contract.
    pub forced_advances: usize,
    /// How many of `guard_steps` removed a 창고 `store:N` / `take:N` round trip (or a second `Ao`
    /// flip from one state key) instead of a repeated token.
    #[serde(default)]
    pub reversal_blocks: usize,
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
    /// How many of `steps` were the round clock playing the round (the argmax stall guard).
    pub forced_advances: usize,
    /// How many of `steps` the free-action guard took instead of the policy: the greedy choice was
    /// the third take of one token at one state key in a round (see [`LoopWatch`]).
    pub guard_steps: usize,
    /// How many of `guard_steps` removed a 창고 round trip (`store:N` then `take:N` inside one round,
    /// or a second `Ao` flip from one key).
    pub reversal_blocks: usize,
}

/// The per-round decision budget behind the argmax stall guard.
///
/// The map's round clock is a periodic timer, not a player action: `:28071` and `:28079` both
/// `call TimerStart(Kk,.5,true,SH)`, and `l0o` decrements `Tk` once per tick (`:58286 set
/// Tk=Tk-1`) until `Tk==0` (`:58279`) pauses it and evaluates the round trigger (`:58282 call
/// TriggerEvaluate(nQ)`). A player who buys nothing still sees the round end. Only `advance`
/// (`episode.rs:4445`) plays a round, so a deterministic policy that keeps choosing a
/// non-advancing action parks the episode: measured on `#44072617381`, all 20 `eval-mlp` argmax
/// episodes sat at `rounds: 1, steps: 1200` while the same checkpoint's sampled rollouts played to
/// round 19-25 in about 60 decisions a round. The linear lane proved the same failure and fixes it
/// the same way (`or-ordr-learn/src/reinforce.rs` `RepeatWatch`, `MAX_SAME_ROUND = 400`: a round's
/// combat plus its shop phase fits well inside this), so the guard is mirrored here rather than
/// invented: exhausting the round's decision budget plays the round with the timer's own action.
///
/// The watch counts decisions *within one round*, not repeated states. A full state key is not a
/// safe cycle detector (consecutive `advance`s differ in bookkeeping the policy never chose, and
/// the linear lane measured keys that missed real loops and keys that reported false ones), while
/// "the round did not move" is exactly what a non-advancing loop looks like.
#[derive(Debug, Default)]
pub(crate) struct RepeatWatch {
    round: u32,
    same_round: usize,
}

impl RepeatWatch {
    /// The linear lane's budget (`reinforce.rs` `RepeatWatch::MAX_SAME_ROUND`).
    pub(crate) const MAX_SAME_ROUND: usize = 400;

    /// True once this round has spent its decision budget: the caller must play the round.
    fn observe(&mut self, observation: &Observation) -> bool {
        let round = observation.round.max(0.0) as u32;
        if round != self.round {
            self.round = round;
            self.same_round = 0;
        }
        self.same_round += 1;
        self.same_round > Self::MAX_SAME_ROUND
    }

    /// Rearm after the clock played the round, so the next round gets its own budget.
    fn rearm(&mut self) {
        *self = Self::default();
    }
}

/// Drive one episode with the CPU copy of the policy.
///
/// Sampling is the policy's own softmax over the legal actions only, with the uniform draw coming
/// from [`seed_stream`] — the same per-seed stream the linear lane uses, so a seed's action sequence
/// does not depend on the order episodes ran in.
///
/// # The round clock under `argmax`
///
/// A deterministic policy has no way out of a non-advancing loop: the same state yields the same
/// action, and only `advance` plays a round. So the eval of an argmax policy carries the linear
/// lane's stall guard ([`RepeatWatch`]): when a round has spent its decision budget, the map's own
/// timer plays it with a forced `advance`, and the step is recorded with [`StepSample::forced`] so
/// no reader can mistake it for a policy choice.
///
/// A sampled rollout gets no guard. Its exploration is what leaves a round, and a forced step inside
/// a training episode would be a step the behaviour policy did not take: PPO would be regressing on
/// an action the log-probability was never measured for. A sampled episode that does stall stays
/// truncated, and a truncated episode never trains.
///
/// # The free-action guard under `argmax`
///
/// The round clock alone is too coarse for what run #44219973651 measured: 15 of 20 `eval-mlp`
/// episodes burned all 6,000 steps at round 15, because the policy spent each round's 400-decision
/// budget on one non-advancing token (79.7% of the whole action dump) and the clock was the only
/// thing that ever played a round. So an argmax decision is also checked against
/// [`LoopWatch`](or_ordr_learn::LoopWatch): a token this state key has already answered with twice
/// is not chosen a third time, and the replacement is the policy's own best remaining action. A
/// step the guard takes is recorded with [`StepSample::forced`] as well, for the same reason the
/// clock's step is - no log-probability measured it, so it can never be cloned or trained on.
pub(crate) fn run_episode<S: Sim>(
    sim: &mut S,
    policy: &CpuPolicy,
    seed: u64,
    max_steps: usize,
    selection: Selection,
    // Keep every step's per-action feature rows. Training needs them (the PPO update re-scores
    // `rows` under the new weights); an evaluation does not, and a 6,000-step episode with a large
    // legal set kept them for the whole run - measured as an out-of-memory abort on the after-fix
    // eval, where an episode now reaches round 35+ with a big army. `false` keeps the simulation
    // identical and only drops the retained copies.
    collect_rows: bool,
) -> Result<EpisodeRun, MlpError> {
    sim.reset(seed);
    let mut draw = seed_stream(seed);
    let mut samples: Vec<StepSample> = Vec::new();
    let mut done = false;
    let mut won = false;
    let mut lost = false;
    let guarded = matches!(selection, Selection::Argmax);
    let mut watch = RepeatWatch::default();
    let mut forced_advances = 0usize;
    // The free-action guard: a greedy policy that has taken one token twice from the same state key
    // in this round is in a loop, not deciding (`or-ordr-learn/src/stall.rs`). Only the argmax lane
    // carries it; a sampled rollout's exploration is what leaves a round.
    let mut loops: LoopWatch<DecisionKey> = LoopWatch::default();
    let mut guard_steps = 0usize;
    // How many of `guard_steps` removed a 창고 round trip rather than a repeated token, so a report
    // can say which rule the run needed (`or-ordr-learn/src/stall.rs`).
    let mut reversal_blocks = 0usize;

    while !done && samples.len() < max_steps {
        let observation = sim.observe();
        let legal = sim.legal_actions();
        let round = observation.round.max(0.0) as u32;
        let key = DecisionKey::of(&observation);
        loops.begin(round);
        if legal.is_empty() {
            return Err(MlpError::EmptyActions);
        }
        // The round clock, not a decision: see the doc comment above and [`RepeatWatch`]. `advance`
        // is legal whenever the episode is running (`env/mask.rs:23`), so the fallthrough only
        // happens on a build that hides it, and then the policy's own choice stands.
        if guarded && watch.observe(&observation) {
            if let Some(index) = legal.iter().position(|action| action.as_str() == "advance") {
                let state = compute_state_features(&observation);
                let rows: Vec<Vec<f32>> = legal
                    .iter()
                    .map(|action| {
                        feature_vector_with_state(&state, &observation, action)
                            .iter()
                            .map(|value| *value as f32)
                            .collect()
                    })
                    .collect();
                let token = legal[index].as_str().to_owned();
                loops.record(&key, &token);
                let step = sim.step(legal[index].clone());
                done = step.done;
                won = step.info.won;
                lost = step.info.lost;
                samples.push(StepSample {
                    rows: if collect_rows { rows } else { Vec::new() },
                    chosen: index,
                    chosen_token: token,
                    // Nothing measured this decision under the policy: the clock took it.
                    log_prob: 0.0,
                    value: 0.0,
                    episode_return: 0.0,
                    round,
                    usable: false,
                    forced: true,
                });
                forced_advances += 1;
                watch.rearm();
                continue;
            }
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
        let mut index = match selection {
            // A tie goes to the action that plays a round: `noop` is first in the legal order, so a
            // strict scan would keep an all-tied policy at round 1 (the linear lane's `tie_rank`).
            Selection::Argmax => argmax_with_priority(&logits, &legal),
            Selection::Sample => sample_index(&probabilities, draw()),
        };
        // The free-action guard. `blocked` is asked of the policy's own choice only, and the
        // replacement is the best-scoring action the round has not already answered with twice (or
        // undone a 창고 move with), so the guard never invents a preference - it removes a loop. A
        // step it takes is marked `forced`, exactly like the clock's, because no log-probability
        // measured it.
        let mut guided = false;
        if guarded {
            let verdict = loops.verdict(&key, legal[index].as_str());
            if !verdict.is_open() {
                if let Some(alternative) = argmax_with_priority_allowed(&logits, &legal, |token| {
                    !loops.blocked(&key, token)
                }) {
                    index = alternative;
                    guided = true;
                    guard_steps += 1;
                    if verdict == Verdict::Reversal {
                        reversal_blocks += 1;
                    }
                }
            }
        }
        let log_prob = log_prob_of(&probabilities, index);
        let value = policy.value(&state_summary(&rows))?;
        let token = legal[index].as_str().to_owned();
        loops.record(&key, &token);
        let step = sim.step(legal[index].clone());
        done = step.done;
        won = step.info.won;
        lost = step.info.lost;
        samples.push(StepSample {
            rows: if collect_rows { rows } else { Vec::new() },
            chosen: index,
            chosen_token: token,
            log_prob,
            value,
            // Filled in once the episode has an outcome; a truncated episode keeps `0.0` and is
            // marked unusable below, so it can never train.
            episode_return: 0.0,
            round,
            usable: false,
            forced: guided,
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
        // A forced step is the clock's, not the policy's: it carries no return and can never train,
        // even in an episode that ended.
        sample.episode_return = if sample.forced { 0.0 } else { terminal_reward };
        sample.usable = usable && !sample.forced;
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
        forced_advances,
        guard_steps,
        reversal_blocks,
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
        // Timed per update and printed per update by the CLI, so a tee'd stdout is enough to split
        // rollout from backprop: the machine that runs this is a Windows box whose `Tee-Object`
        // keeps the lines but no wall clock around them.
        let started = Instant::now();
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
                    run_episode(&mut sim, &policy, *seed, spec.max_steps, Selection::Sample, true)
                })
                .collect::<Result<Vec<_>, MlpError>>()
        })?;
        let rollout_s = started.elapsed().as_secs_f64();
        let training_started = Instant::now();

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
        let train_s = training_started.elapsed().as_secs_f64();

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
            rollout_s,
            train_s,
            elapsed_s: started.elapsed().as_secs_f64(),
            forced_advances: runs.iter().map(|run| run.forced_advances).sum(),
            reversal_blocks: runs.iter().map(|run| run.reversal_blocks).sum(),
        });
    }

    let params: Vec<ParamRow> = model.clone().valid().params();
    let mut provenance = TrainProvenance::now("train-mlp");
    provenance.difficulty = spec.difficulty.stage_label().to_owned();
    provenance.mode = spec.mode.clone();
    provenance.seed_start = spec.seeds.first().copied().unwrap_or(0);
    provenance.episodes = spec.seeds.len();
    provenance.updates = spec.updates;
    provenance.device = device_label.to_owned();
    provenance.diagnostic_only = spec.diagnostic_only;
    // The warm start's own record travels with the weights: a PPO run that began on a clone is a
    // different artefact from one that began from nothing, and the run's own report is not what a
    // reader of the file has. `--init <a PPO checkpoint>` carries its ancestor's clone forward, so
    // the lineage is never lost by a second stage.
    if let Some(init) = init {
        provenance.bc_episodes = init.provenance.bc_episodes;
        provenance.bc_epochs = init.provenance.bc_epochs;
        provenance.bc_dataset = init.provenance.bc_dataset.clone();
    }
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
        let run = run_episode(&mut sim, &policy, 2000, 4, Selection::Sample, true).expect("episode");
        assert_eq!(run.steps, 1);
        assert!(run.won || run.lost);
        assert!(!run.truncated);
        assert!(run.samples[0].usable);
        assert_eq!(run.samples[0].episode_return, run.terminal_reward);
        assert_eq!(run.samples[0].rows.len(), 2);

        let truncated = run_episode(&mut sim, &policy, 2001, 0, Selection::Sample, true)
            .expect("an empty cap is not an error");
        assert_eq!(truncated.steps, 0);
        assert!(truncated.truncated);
    }

    #[test]
    fn ppo_updates_and_records_a_finite_loss() {
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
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

    /// The checkpoint has to say which game it learned and what taught it before the reward did:
    /// run #44262291808's `train-mlp-easy.json` recorded `bc_episodes: 0`, `bc_epochs: 0` and no
    /// mode at all, so a reader of the file could not tell a warm-started `isekai` run from a bare
    /// `off` one.
    #[test]
    fn the_checkpoint_records_its_mode_and_its_clone() {
        let mut clone = Checkpoint::new(
            CpuPolicy::fresh().expect("policy").params(),
            TrainProvenance::now("train-mlp --bc"),
        );
        clone.provenance.bc_episodes = 20;
        clone.provenance.bc_epochs = 4;
        clone.provenance.bc_dataset = Some("train-bc-easy-dataset.jsonl".to_owned());
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "isekai".to_owned(),
            seeds: vec![2000],
            episodes_per_update: 1,
            updates: 1,
            max_steps: 4,
            diagnostic_only: false,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let (checkpoint, _) = train_ppo(
            &spec,
            &PpoConfig::default(),
            &pool,
            &ResolvedDevice::Cpu,
            Some(&clone),
            |_seed| ToggleSim { decided: false },
        )
        .expect("train");
        assert_eq!(checkpoint.provenance.command, "train-mlp");
        assert_eq!(checkpoint.provenance.mode, "isekai");
        assert_eq!(checkpoint.provenance.bc_episodes, 20);
        assert_eq!(checkpoint.provenance.bc_epochs, 4);
        assert_eq!(
            checkpoint.provenance.bc_dataset.as_deref(),
            Some("train-bc-easy-dataset.jsonl")
        );
        // And it survives the file, which is the only way a later stage or an eval reads it.
        let reloaded =
            Checkpoint::from_json(&checkpoint.to_json().expect("json")).expect("reload");
        assert_eq!(reloaded.provenance.mode, "isekai");
        assert_eq!(reloaded.provenance.bc_episodes, 20);
        assert_eq!(reloaded.provenance.bc_epochs, 4);
    }

    /// A run with no clone says so with zeros rather than leaving the reader to guess, and a
    /// checkpoint written before the fields existed still loads.
    #[test]
    fn a_bare_run_records_no_clone_and_an_old_file_still_loads() {
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000],
            episodes_per_update: 1,
            updates: 1,
            max_steps: 4,
            diagnostic_only: false,
        };
        let (checkpoint, _) = run(&spec, &PpoConfig::default());
        assert_eq!(checkpoint.provenance.mode, "off");
        assert_eq!(checkpoint.provenance.bc_episodes, 0);
        assert_eq!(checkpoint.provenance.bc_epochs, 0);
        assert!(checkpoint.provenance.bc_dataset.is_none());
        let mut value: serde_json::Value =
            serde_json::from_str(&checkpoint.to_json().expect("json")).expect("json");
        let provenance = value["provenance"].as_object_mut().expect("provenance");
        provenance.remove("mode");
        provenance.remove("bc_episodes");
        provenance.remove("bc_epochs");
        let old = Checkpoint::from_json(&value.to_string()).expect("an older file loads");
        assert_eq!(old.provenance.mode, "");
        assert_eq!(old.provenance.bc_episodes, 0);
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
            mode: "off".to_owned(),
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

    /// A round clock only `advance` can move: `noop` is legal, is accepted, and changes nothing.
    /// This is the shape `#44072617381` measured — 1200 decisions at round 1, never a round played.
    struct ClockSim {
        round: u32,
        /// Whether a `noop` moves the gold counter. `false` gives a state that stands still (the
        /// free-action guard can see the loop); `true` gives one that moves on every decision, so
        /// no token ever repeats at a key and only the round's own budget can play the round.
        drift: bool,
        moves: i64,
    }

    impl Sim for ClockSim {
        fn observe(&mut self) -> or_ordr_learn::Observation {
            or_ordr_learn::Observation {
                round: f64::from(self.round),
                gold: if self.drift { self.moves as f64 } else { 0.0 },
                ..or_ordr_learn::Observation::default()
            }
        }
        fn legal_actions(&mut self) -> Vec<ActionId> {
            // `prioritize` puts `noop` first and `advance` second, exactly as the map's mask does.
            vec![ActionId::from("noop"), ActionId::from("advance")]
        }
        fn step(&mut self, action: ActionId) -> or_ordr_learn::StepResult {
            if action.as_str() == "advance" {
                self.round += 1;
            } else if self.drift {
                self.moves += 1;
            }
            or_ordr_learn::StepResult {
                reward: 0.0,
                done: false,
                info: or_ordr_learn::StepInfo {
                    accepted: true,
                    won: false,
                    lost: false,
                },
            }
        }
        fn reset(&mut self, _seed: u64) {
            self.round = 1;
            self.moves = 0;
        }
    }

    /// A policy hard-wired to prefer `noop`, so a round can only move if the clock plays it.
    ///
    /// The network is `relu`-based, so a hand-built weight vector with one live path is enough:
    /// `q1` reads the one feature slot that only the `advance` row sets, and `q_out` negates it.
    /// Every other weight is zero, so `advance`'s logit is `-1` and `noop`'s is `0` in every state.
    /// This is the fixture the measured stall needs — a policy that cannot leave round 1 — and it is
    /// not a trained prior: it exists only inside this test.
    fn a_policy_that_never_advances() -> CpuPolicy {
        let observation = Observation::default();
        let state = compute_state_features(&observation);
        let noop = feature_vector_with_state(&state, &observation, &ActionId::from("noop"));
        let advance = feature_vector_with_state(&state, &observation, &ActionId::from("advance"));
        let slot = (0..or_ordr_learn::FEATURE_WIDTH)
            .find(|slot| advance[*slot] != 0.0 && noop[*slot] == 0.0)
            .expect("a feature slot only the advance row sets");
        let mut rows = CpuPolicy::fresh().expect("policy").params();
        for row in &mut rows {
            for value in &mut row.values {
                *value = 0.0;
            }
        }
        // `q1.weight` is `[FEATURE_WIDTH, 128]`: row-major, input-major.
        let q1 = rows
            .iter_mut()
            .find(|row| row.name == "q1.weight")
            .expect("q1.weight");
        let hidden = q1.shape[1];
        q1.values[slot * hidden] = 1.0;
        // `q2.weight` is `[128, 64]`: unit 0 of the first layer reaches unit 0 of the second.
        rows.iter_mut()
            .find(|row| row.name == "q2.weight")
            .expect("q2.weight")
            .values[0] = 1.0;
        // `q_out.weight` is `[64, 1]`: the negated read is the logit.
        rows.iter_mut()
            .find(|row| row.name == "q_out.weight")
            .expect("q_out.weight")
            .values[0] = -1.0;
        CpuPolicy::from_params(&rows).expect("policy")
    }

    #[test]
    fn the_watch_fires_only_after_a_full_round_budget() {
        let at = |round: u32| Observation {
            round: f64::from(round),
            ..Observation::default()
        };
        let mut watch = RepeatWatch::default();
        for _ in 0..RepeatWatch::MAX_SAME_ROUND {
            assert!(!watch.observe(&at(1)), "a round's budget is not spent yet");
        }
        assert!(
            watch.observe(&at(1)),
            "the decision after the budget plays the round"
        );
        watch.rearm();
        assert!(
            !watch.observe(&at(2)),
            "the played round starts a fresh budget"
        );
        for _ in 1..RepeatWatch::MAX_SAME_ROUND {
            assert!(!watch.observe(&at(2)));
        }
        assert!(watch.observe(&at(2)));
        assert!(
            !watch.observe(&at(3)),
            "a round that moved counts from zero"
        );
    }

    /// A greedy policy that never chooses `advance` still plays its rounds, because the free-action
    /// guard takes the round's clock when the policy's own choice has answered twice at one state.
    #[test]
    fn the_free_action_guard_plays_the_round_a_greedy_policy_cannot() {
        let policy = a_policy_that_never_advances();
        let mut sim = ClockSim {
            round: 1,
            drift: false,
            moves: 0,
        };
        let run = run_episode(&mut sim, &policy, 4000, 12, Selection::Argmax, false)
            .expect("episode");
        assert!(run.rounds > 1, "the guard must leave round 1: {run:?}");
        assert_eq!(run.forced_advances, 0, "the round's budget was never spent");
        assert!(run.guard_steps > 0, "the guard is what took the round here");
        assert!(
            run.samples
                .iter()
                .all(|sample| sample.chosen_token == "noop" || sample.forced),
            "the policy's own choice is `noop` every time"
        );
        let forced: Vec<_> = run.samples.iter().filter(|sample| sample.forced).collect();
        assert_eq!(forced.len(), run.guard_steps);
        for sample in forced {
            assert_eq!(sample.chosen_token, "advance");
            assert!(!sample.usable);
            assert_eq!(sample.episode_return, 0.0);
        }
    }

    /// The round's own decision budget, with the guard unable to help: a state that moves on every
    /// decision never repeats a `(key, token)` pair, so only the clock can end the round.
    #[test]
    fn the_round_clock_plays_the_round_even_when_every_token_is_fresh() {
        let policy = a_policy_that_never_advances();
        let mut sim = ClockSim {
            round: 1,
            drift: true,
            moves: 0,
        };
        let steps = RepeatWatch::MAX_SAME_ROUND + 3;
        let run =
            run_episode(&mut sim, &policy, 4000, steps, Selection::Argmax, false).expect("episode");
        assert_eq!(
            run.forced_advances, 1,
            "the spent budget plays exactly one round"
        );
        assert_eq!(run.guard_steps, 0, "nothing repeated, so nothing to guard");
        assert_eq!(run.rounds, 2);
        for sample in run.samples.iter().filter(|sample| sample.forced) {
            assert_eq!(sample.chosen_token, "advance");
            assert!(!sample.usable);
            assert_eq!(sample.episode_return, 0.0);
        }
    }

    #[test]
    fn a_sampled_rollout_never_takes_a_clock_step() {
        let policy = a_policy_that_never_advances();
        let mut sim = ClockSim {
            round: 1,
            drift: false,
            moves: 0,
        };
        let run = run_episode(
            &mut sim,
            &policy,
            2000,
            2 * RepeatWatch::MAX_SAME_ROUND + 5,
            Selection::Sample,
            true,
        )
        .expect("episode");
        // A forced step in a training rollout would be a step the behaviour policy never took, so a
        // stalling sampled episode is left alone and discarded as truncated instead.
        assert_eq!(run.forced_advances, 0);
        assert!(run.samples.iter().all(|sample| !sample.forced));
        assert!(run.truncated);
    }

    #[test]
    fn an_exactly_tied_policy_advances_instead_of_parking_on_noop() {
        let mut rows = CpuPolicy::fresh().expect("policy").params();
        for row in &mut rows {
            for value in &mut row.values {
                *value = 0.0;
            }
        }
        let policy = CpuPolicy::from_params(&rows).expect("policy");
        let mut sim = ClockSim {
            round: 1,
            drift: false,
            moves: 0,
        };
        let run = run_episode(&mut sim, &policy, 4000, 1, Selection::Argmax, false).expect("episode");
        assert_eq!(run.samples[0].chosen_token, "advance");
        assert!(
            !run.samples[0].forced,
            "a tie is a policy choice, not the clock's"
        );
        assert_eq!(run.rounds, 2);
    }

    #[test]
    fn every_update_reports_its_own_seconds() {
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000, 2001],
            episodes_per_update: 1,
            updates: 2,
            max_steps: 4,
            diagnostic_only: false,
        };
        let (_, report) = run(&spec, &PpoConfig::default());
        for update in &report.updates {
            assert!(
                update.elapsed_s.is_finite() && update.elapsed_s >= 0.0,
                "{update:?}"
            );
            assert!(update.rollout_s >= 0.0, "{update:?}");
            assert!(update.train_s >= 0.0, "{update:?}");
            assert!(
                update.rollout_s + update.train_s <= update.elapsed_s + 1e-6,
                "the two halves are measured inside the update: {update:?}"
            );
            assert_eq!(
                update.forced_advances, 0,
                "a training rollout samples, so the clock never plays for it"
            );
        }
    }
}
