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
//! Weights are copied device→host once per update into one flat [`CpuPolicy`], and every rollout
//! thread reads that same immutable copy (`&CpuPolicy`), so no tensor is shared across threads and
//! no episode rebuilds the network. Each thread keeps a [`PolicyScratch`] for its forward passes, so
//! scoring a decision allocates nothing (`notes/ROLLOUT_MEMORY_20261119.md`).
//!
//! # How far one update may move the policy
//!
//! A rollout pays only the map's terminal `±1`, so with `--episodes-per-update 4` a single win among
//! three losses *is* the advantage scale of the whole update, and Adam turns any consistent sign into
//! a step of `lr` on every parameter it touches: `lr × optimizer steps` is the distance the update can
//! travel, whatever the gradient norm was. Measured on run #44296388841, continuing from
//! `checkpoints/easy-off-44219973651.json` (easy/off, argmax 6/20 clears, 37.9 rounds) with `lr = 3e-4`
//! and ~150 optimizer steps per update moved `|θ|` by 13% in 20 updates and took argmax from 6/20 to
//! 1/20; a further 60 updates took the sampled band from 6/20 to 0/20 as well (`|θ| +34%`). The
//! sampled rollouts kept their 6/20 at the 20-update mark, so the policy still knew a winning path —
//! only its greedy read had broken.
//!
//! Two things follow, and both are defaults here:
//!
//! * `lr = 1e-4` ([`PpoConfig::learning_rate`]): the same run moves `|θ|` by ~4% in 20 updates.
//! * [`PpoConfig::target_kl`]: an update stops as soon as its measured KL from the behaviour policy
//!   passes `1.5 × target_kl`, so a batch that would push the policy far is cut short instead of
//!   running every epoch of every minibatch.
//!
//! Neither is a reward term, and neither chooses between actions: the map's win/loss is still the
//! only learning signal, and the update bound is a step size, not a heuristic.
//!
//! # What the advantage is compared against, and what an episode weighs
//!
//! A step size is not enough on its own, and run #44482450381 (32 episodes × 40 updates from
//! `checkpoints/easy-off-44219973651.json`) measured why. Its `kl` never passed `0.0098` against a
//! 0.02 valve, yet its rollouts walked from 30 wins per 320 episodes to 13 and its rounds from 35.1
//! to 26.4, and its own greedy read ended in a 창고 `store`/`take` loop. Two things about the batch
//! it was learning from, both measured on that checkpoint (`notes/PPO_SIGNAL_20261119.md`):
//!
//! * `A = R - V` averaged to **-1.089** over the ten episodes an update could train on, because the
//!   value head sat at `+0.489` while those episodes' outcomes averaged `-0.60`. A negative mean
//!   advantage is not a comparison between actions, it is the whole batch saying "what I did lost":
//!   the clipped surrogate then lowers **every** sampled action, and on that batch the gradient mass
//!   of the defeats (39,764) outweighed the wins' (494) by **80 to one**. What survives an update
//!   like that is a drift in the tiny logit differences that are the greedy read — the checkpoint
//!   samples with a top probability of `0.100` over 102 legal actions.
//! * the batch mixed episodes of 749 and 6,000 decisions, and every decision carried one vote. A
//!   loss that spent 6,000 decisions outvoted a win that spent 749 by eight to one, even though both
//!   are one observation of the map's win or loss.
//!
//! So an update now measures its advantage once, over its **episodes** ([`AdvantageNormalisation`]),
//! subtracts that mean and divides by that spread: `A_t = (R - V(s_t) - mean) / deviation`. The
//! objective does not move — `R` is still the map's terminal `±1`, and no term was added — but the
//! comparison the update acts on is now between its actions, and a batch whose episodes all ended the
//! same way has no comparison in it at all: its advantage is exactly `0.0` and the update leaves the
//! policy where it is instead of moving it on a direction it cannot know. That case cannot be found
//! from the spread alone — a value head that varies by state gives an all-loss batch a spread too,
//! and dividing by it would turn the head's own noise into a direction — so the update tests its
//! episodes' outcomes for contrast, not its advantages for variance. This is the same statement
//! as `or-ordr-learn`'s mean baseline at `γ = 1`, where `A_i = R_i - mean(R)` rather than `R_i`, and
//! the same scaling the linear lane has always had (`reinforce.rs`: "the per-episode `1 / steps_i`
//! keeps a 200-step episode from producing a gradient ~200x larger than a one-step one").
//!
//! A decision therefore weighs `1 / T_episode` ([`crate::batch::Payload::weights`]), rescaled to a
//! mean of `1.0` per minibatch so the surrogate stays on the scale of the plain mean it replaces and
//! `lr` keeps meaning what it was measured as. Every update's line reports the batch's uncorrected
//! `adv=<mean>/<deviation>` beside its losses, so a batch that is mostly offset is legible while the
//! run is still going rather than from a post-mortem.
//!
//! # The best checkpoint
//!
//! A run also scores its own greed (`Selection::Argmax`) on the reserved model-selection band at its
//! starting point, every [`SelectionSpec::every`]-th update and after the last one, and keeps the
//! weights that scored best ([`TrainOutcome::best`]). Run #44296388841 is why: the run that lost 6/20
//! to 1/20 held the 6/20 policy only inside its own weights at an earlier update, and the file it
//! wrote said nothing about it. The score is the promotion unit first (clears), then wins, then mean
//! rounds, and a tie keeps the earlier checkpoint — so a run that improves nothing emits exactly what
//! it was handed.
//!
//! Keeping the best weights in the returned [`TrainOutcome`] is not enough on the machine this runs on:
//! a `train-mlp` job is capped at 240 minutes, and a cancelled job returns nothing at all. So a run
//! also hands each new best to [`TrainHooks::on_best`] *as it happens*, with the weights that scored
//! it, and the caller writes them where a later stage will look.
//!
//! # What a minibatch costs
//!
//! Padding is masked out of the softmax, so the width of a minibatch's `actions` axis is a cost and
//! not a choice of objective — but it is a real cost: the payload is `batch × max(actions) × 1,043`
//! floats, and a batch drawn at random pays the widest legal set of its members for every one of them.
//! Each epoch's shuffled samples are therefore sorted by legal-set size before they are cut into
//! minibatches ([`minibatch_chunks`]), which brings a batch's `max(actions)` down to about its own
//! mean. What the update optimises does not move: the same samples, the same epochs, the same KL
//! valve, the same loss — only the rows it uploads to pad them.

use std::borrow::Cow;
use std::time::Instant;

#[cfg(test)]
use burn::optim::{GradientsParams, Optimizer};
use burn::prelude::*;
#[cfg(test)]
use burn::tensor::activation::log_softmax;
use burn::tensor::backend::AutodiffBackend;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use or_ordr_core::episode::Difficulty;
use or_ordr_learn::eval::Selection;
use or_ordr_learn::reinforce::seed_stream;
use or_ordr_learn::DifficultyLabel;
use or_ordr_learn::{
    compute_state_features, ActionId, DecisionKey, Lcg, LoopWatch, Observation, Sim, Verdict,
};

pub use crate::batch::Payload;
use crate::batch::{
    argmax_with_priority, argmax_with_priority_allowed, decision_features, episode_weight,
    log_prob_of, minibatch_chunks, sample_index, softmax_into, FeatureRows, StepSample,
};
use crate::fast_train::HostTrainer;
use crate::gpu_train::GpuTrainer;
use crate::net::{
    Checkpoint, CpuAutodiff, CpuPolicy, GpuAutodiff, ParamRow, PolicyScratch, PolicyValueNet,
    SelectionRecord, TrainProvenance,
};
use crate::{MlpError, ResolvedDevice};

mod advantage;
mod config;
mod report;
mod rollout;
mod selection;
mod sil;
#[cfg(test)]
mod tests;
mod update;

pub use advantage::*;
pub use config::*;
pub use report::*;
pub(crate) use rollout::*;
pub use selection::*;
pub(crate) use sil::*;
pub(crate) use update::*;

/// Train a policy/value network with PPO.
///
/// `make` builds a fresh simulator per episode (seeded), so the fan-out owns its simulators. It is
/// also what builds the simulators of the run's own selection scores ([`SelectionSpec`]), which are
/// the same map on the model-selection band. `hooks` is what the caller hears about while the run is
/// still going ([`TrainHooks`]); `&mut TrainHooks::default()` hears nothing.
pub fn train_ppo<S, F>(
    spec: &MlpTrainSpec,
    config: &PpoConfig,
    pool: &rayon::ThreadPool,
    device: &ResolvedDevice,
    init: Option<&Checkpoint>,
    hooks: &mut TrainHooks<'_>,
    make: F,
) -> Result<TrainOutcome, MlpError>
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
    if let Some(selection) = &spec.selection {
        if selection.episodes == 0 {
            return Err(MlpError::Config(
                "a selection score needs at least one episode; drop the spec to score nothing"
                    .to_owned(),
            ));
        }
        if selection.every == 0 {
            return Err(MlpError::Config("--best-every must be >= 1".to_owned()));
        }
    }
    match device {
        ResolvedDevice::Cpu => train_with::<CpuAutodiff, S, F>(
            spec,
            config,
            pool,
            "cpu (ndarray)",
            false,
            init,
            hooks,
            make,
        ),
        ResolvedDevice::Gpu { adapter } => train_with::<GpuAutodiff, S, F>(
            spec,
            config,
            pool,
            &format!("gpu (wgpu): {adapter}"),
            true,
            init,
            hooks,
            make,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn train_with<B, S, F>(
    spec: &MlpTrainSpec,
    config: &PpoConfig,
    pool: &rayon::ThreadPool,
    device_label: &str,
    use_gpu: bool,
    init: Option<&Checkpoint>,
    hooks: &mut TrainHooks<'_>,
    make: F,
) -> Result<TrainOutcome, MlpError>
where
    B: AutodiffBackend,
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let mut trainer = match init {
        Some(checkpoint) => {
            let mut t = TrainerEngine::from_params(&checkpoint.params, use_gpu)?;
            if (config.init_logit_scale - 1.0).abs() > f32::EPSILON {
                t.scale_policy_logits(config.init_logit_scale);
            }
            t.clamp_qout_range(config.min_qout_norm, config.max_qout_norm);
            t
        }
        None => {
            let device = Device::<B>::default();
            let init_params = PolicyValueNet::<B>::new(&device).params();
            let mut t = TrainerEngine::from_params(&init_params, use_gpu)?;
            t.clamp_qout_range(config.min_qout_norm, config.max_qout_norm);
            t
        }
    };
    let mut updates = Vec::with_capacity(spec.updates);
    let mut shuffle = Lcg::new(config.seed);
    let mut selections: Vec<PpoSelectionReport> = Vec::new();
    let mut elite_buffer = EliteBuffer::new(config.sil_top_k);
    let mut adv_buf: Vec<f32> = Vec::with_capacity(config.minibatch);
    // Everything the files this run writes have to say about the run is known before the first
    // update: its difficulty, its mode, its seed band, its device and the clone it started from. It
    // is assembled once here so a best checkpoint handed over mid-run (`TrainHooks::on_best`) says
    // exactly what the one the run returns says - a file written under a 240-minute cap has to read
    // like the file the run would have written, or the cap costs it its provenance.
    let mut base_provenance = TrainProvenance::now("train-mlp");
    base_provenance.difficulty = spec.difficulty.stage_label().to_owned();
    base_provenance.mode = spec.mode.clone();
    base_provenance.seed_start = spec.seeds.first().copied().unwrap_or(0);
    base_provenance.episodes = spec.seeds.len();
    base_provenance.updates = spec.updates;
    base_provenance.learning_rate = Some(config.learning_rate);
    base_provenance.device = device_label.to_owned();
    base_provenance.diagnostic_only = spec.diagnostic_only;
    // The warm start's own record travels with the weights: a PPO run that began on a clone is a
    // different artefact from one that began from nothing, and the run's own report is not what a
    // reader of the file has. `--init <a PPO checkpoint>` carries its ancestor's clone forward, so
    // the lineage is never lost by a second stage.
    if let Some(init) = init {
        base_provenance.bc_episodes = init.provenance.bc_episodes;
        base_provenance.bc_epochs = init.provenance.bc_epochs;
        base_provenance.bc_dataset = init.provenance.bc_dataset.clone();
        base_provenance.diagnostic_only |= init.provenance.diagnostic_only;
        base_provenance.unordered |= init.provenance.unordered;
    }
    // The best score so far, with the weights that took it: update `0` is the run's starting point,
    // so `--init <the kept policy>` can never emit something worse than the file it was handed.
    let mut best: Option<BestSelection> = None;
    if let Some(selection) = &spec.selection {
        let params: Vec<ParamRow> = trainer.params();
        let (score, argmax_clears) = score_selection_band(
            &params,
            selection.seed_start,
            selection.episodes,
            spec.max_steps,
            config.best_sample_passes,
            config.sample_temp,
            pool,
            &make,
        )?;
        let report = PpoSelectionReport {
            update: 0,
            score: score.clone(),
            best: true,
            sample_passes: config.best_sample_passes,
            argmax_clears,
            argmax_episodes: argmax_clears.map(|_| selection.episodes),
        };
        hooks.selection(&report);
        selections.push(report);
        let candidate = best_checkpoint(0, &score, params, &base_provenance, selection);
        hooks.best(&candidate);
        best = Some(candidate);
    }

    // When continuing from an `--init` checkpoint with SIL enabled, pre-seed `elite_buffer` on a
    // slice of the training seeds (strictly inside `spec.seeds`, never selection/holdout) at low
    // temperature so update 1 starts with the incumbent policy's own winning / unit-count-0
    // trajectories already in the elite replay buffer.
    if init.is_some()
        && (config.init_logit_scale - 1.0).abs() <= f32::EPSILON
        && config.sil_top_k > 0
        && config.sil_steps > 0
        && config.sil_lr_scale > 0.0
    {
        let preseed_count = config.sil_top_k.max(16).min(spec.seeds.len());
        let preseed_seeds = &spec.seeds[..preseed_count];
        let preseed_temp = config.sample_temp.min(0.5);
        let init_params: Vec<ParamRow> = trainer.params();
        let init_policy = CpuPolicy::from_params(&init_params)?;
        let mut preseed_runs: Vec<EpisodeRun> = pool.install(|| {
            preseed_seeds
                .par_iter()
                .map(|seed| {
                    let mut sim = make(*seed);
                    let sample_seed =
                        seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x517c_c1b7_2722_0a95;
                    run_episode_with_rng_seed(
                        &mut sim,
                        &init_policy,
                        *seed,
                        sample_seed,
                        spec.max_steps,
                        Selection::Sample,
                        true,
                        preseed_temp,
                    )
                })
                .collect::<Result<Vec<_>, MlpError>>()
        })?;
        apply_leaky_win_reward(&mut preseed_runs, config.leaky_win_reward);
        for (seed, run) in preseed_seeds.iter().zip(preseed_runs.iter()) {
            elite_buffer.consider(*seed, run);
        }
    }

    // The update loop runs inside a thread scope so the next update's rollout can be played on the
    // CPU while this update's GPU-resident optimizer steps run (`PpoConfig::overlap_rollouts`,
    // `docs/design/2026-11-23-honest-eval-pipeline.md` 4). With the flag off nothing is spawned and
    // the loop is the sequential one.
    std::thread::scope(|scope| -> Result<(), MlpError> {
        let mut prefetched_handle: Option<
            std::thread::ScopedJoinHandle<'_, Result<Vec<EpisodeRun>, MlpError>>,
        > = None;
        let mut prefetched_ready: Option<Vec<EpisodeRun>> = None;
        for update in 0..spec.updates {
            // Timed per update and printed per update by the CLI, so a tee'd stdout is enough to split
            // rollout from backprop: the machine that runs this is a Windows box whose `Tee-Object`
            // keeps the lines but no wall clock around them.
            let started = Instant::now();
            let use_grpo = config.grpo_group >= 2;
            let seeds: Vec<u64> = update_seeds(spec, config, update);
            let update_temp = config.sample_temp_at(update, spec.updates);
            let update_config = PpoConfig {
                sample_temp: update_temp,
                ..config.clone()
            };
            // The rollout this update trains on: prefetched cleanly on `prefetch_pool` when
            // `overlap_rollouts` is on (played by the weights one update behind; the behaviour
            // log-probs recorded with it keep the PPO ratio exact and the clip bounds the gap),
            // otherwise played here synchronously on `pool`.
            let mut runs: Vec<EpisodeRun> = if let Some(ready) = prefetched_ready.take() {
                ready
            } else if let Some(handle) = prefetched_handle.take() {
                handle.join().map_err(|_| {
                    MlpError::Config("the prefetched rollout thread panicked".to_owned())
                })??
            } else {
                // Host weights once per update: the rollout threads share one flattened CPU copy
                // of the weights, so nothing tensor-shaped crosses a thread boundary and no
                // episode rebuilds it.
                let params: Vec<ParamRow> = trainer.params();
                let policy = CpuPolicy::from_params(&params)?;
                collect_rollouts(spec, &update_config, update, &seeds, &policy, pool, &make)?
            };
            apply_leaky_win_reward(&mut runs, config.leaky_win_reward);
            // With `overlap_rollouts` this is the time the update waited for its prefetched rollout,
            // i.e. the part of the rollout the optimizer steps did not hide.
            let rollout_s = started.elapsed().as_secs_f64();
            let training_started = Instant::now();
            let value_only = update < config.value_warmup_updates;

            let episodes = runs.len();
            let wins = runs.iter().filter(|run| run.won).count();
            let losses = runs.iter().filter(|run| run.lost).count();
            let truncated = runs.iter().filter(|run| run.truncated).count();
            let clears_unit_zero = runs
                .iter()
                .filter(|run| run.won && run.line_count == 0.0)
                .count();
            let mean_rounds = if episodes == 0 {
                0.0
            } else {
                runs.iter().map(|run| f64::from(run.rounds)).sum::<f64>() / episodes as f64
            };
            let forced_advances: usize = runs.iter().map(|run| run.forced_advances).sum();
            let reversal_blocks: usize = runs.iter().map(|run| run.reversal_blocks).sum();
            if config.sil_top_k > 0 && config.sil_steps > 0 && config.sil_lr_scale > 0.0 {
                // Admit completed elite episodes before consuming `runs` by value so step samples
                // move without full-batch cloning.
                for (seed, run) in seeds.iter().zip(&runs) {
                    elite_buffer.consider(*seed, run);
                }
            }

            let mut usable: Vec<StepSample> = Vec::new();
            let mut decisions = 0usize;
            let mut return_sum = 0.0f64;
            if use_grpo {
                let group = config.grpo_group;
                let mut runs_iter = runs.into_iter();
                loop {
                    let chunk: Vec<EpisodeRun> = runs_iter.by_ref().take(group).collect();
                    if chunk.is_empty() {
                        break;
                    }
                    let group_has_win =
                        config.flat_defeat_on_win && chunk.iter().any(|r| !r.truncated && r.won);
                    let mut scores: Vec<Option<f64>> = Vec::with_capacity(chunk.len());
                    for run in &chunk {
                        decisions += run.steps;
                        let non_win_ret = if group_has_win {
                            DEFEAT_REWARD
                        } else {
                            defeat_reward(run.rounds)
                        };
                        let (include, outcome) = if !run.truncated {
                            let ret = if run.won {
                                run.terminal_reward
                            } else {
                                non_win_ret
                            };
                            (true, ret)
                        } else if config.grade_truncated && !run.samples.is_empty() {
                            (true, non_win_ret)
                        } else {
                            (false, run.terminal_reward)
                        };
                        return_sum += if include { outcome } else { 0.0 };
                        scores.push(include.then_some(outcome));
                    }
                    let valid: Vec<f64> = scores.iter().copied().flatten().collect();
                    if valid.len() < 2 {
                        continue;
                    }
                    let low = valid.iter().copied().fold(f64::INFINITY, f64::min);
                    let high = valid.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    if high - low < MIN_CONTRAST_SPREAD {
                        continue;
                    }
                    let mean = valid.iter().sum::<f64>() / valid.len() as f64;
                    let var = valid.iter().map(|r| (r - mean) * (r - mean)).sum::<f64>()
                        / valid.len() as f64;
                    let std = var.sqrt().max(0.1);
                    for (run, score) in chunk.into_iter().zip(scores.into_iter()) {
                        let Some(r) = score else {
                            continue;
                        };
                        let adv = ((r - mean) / std) as f32;
                        let mut ep_samples: Vec<StepSample> = run
                            .samples
                            .into_iter()
                            .filter(|sample| !sample.forced)
                            .collect();
                        if ep_samples.is_empty() {
                            continue;
                        }
                        let ep_decisions = ep_samples.len() as u32;
                        for sample in &mut ep_samples {
                            sample.episode_return = r;
                            sample.usable = true;
                            sample.episode_decisions = ep_decisions;
                            sample.gae_advantage = Some(adv);
                        }
                        usable.extend(ep_samples);
                    }
                }
            } else {
                let batch_has_win =
                    config.flat_defeat_on_win && runs.iter().any(|r| !r.truncated && r.won);
                for run in runs {
                    decisions += run.steps;
                    let non_win_ret = if batch_has_win {
                        DEFEAT_REWARD
                    } else {
                        defeat_reward(run.rounds)
                    };
                    let (include, episode_return) = if !run.truncated {
                        let ret = if run.won {
                            run.terminal_reward
                        } else {
                            non_win_ret
                        };
                        (true, ret)
                    } else if config.grade_truncated && !run.samples.is_empty() {
                        (true, non_win_ret)
                    } else {
                        (false, run.terminal_reward)
                    };
                    return_sum += episode_return;
                    if !include {
                        continue;
                    }
                    let mut ep_samples: Vec<StepSample> = run
                        .samples
                        .into_iter()
                        .filter(|sample| !sample.forced)
                        .collect();
                    if ep_samples.is_empty() {
                        continue;
                    }
                    if run.truncated || (batch_has_win && !run.won) {
                        let ep_decisions = ep_samples.len() as u32;
                        for sample in &mut ep_samples {
                            sample.episode_return = episode_return;
                            sample.usable = true;
                            sample.episode_decisions = ep_decisions;
                        }
                    }
                    compute_gae(&mut ep_samples, config.gae_lambda);
                    usable.extend(ep_samples);
                }
            }
            let mean_return = if episodes == 0 {
                0.0
            } else {
                return_sum / episodes as f64
            };

            let usable_decisions = usable.len();
            // Measured on the rollout's own value predictions (`StepSample::value`, recorded when the
            // decision was played) against the outcome the update trains towards.
            let value_explained = explained_variance(&usable);
            // How this update's advantage is centred and scaled, measured once over the episodes it
            // trains on. See [`AdvantageNormalisation`]: an advantage that carries the batch's own
            // offset ("most of what I did lost") is not a comparison between actions, and an update
            // built on one pushes every sampled action down.
            let normalisation = AdvantageNormalisation::of(&usable);
            let one_outcome = if use_grpo {
                usable.iter().all(|s| s.advantage() == 0.0)
            } else {
                !normalisation.has_contrast()
            };
            let usable_legal_lens: Vec<usize> = usable.iter().map(|s| s.features.len()).collect();
            let mut aggregate = UpdateAggregate::default();
            let mut epochs_run = 0usize;
            let mut optimizer_steps = 0usize;
            let mut early_stop = false;
            let mut kl_total = 0.0f64;
            // The padding this update's minibatches carried, in row slots: `padded_slots` counts
            // `batch × max(actions)` and `real_rows` the rows the decisions actually have. Reported as
            // `padding_ratio`, the one place the bucketing is visible.
            let mut padded_slots = 0usize;
            let mut real_rows = 0usize;
            let (gpu_resident, sample_advantages) = if !usable.is_empty() {
                match &mut trainer {
                    TrainerEngine::Gpu(gpu) => {
                        let advs: Vec<f32> = usable
                            .iter()
                            .map(|sample| {
                                if use_grpo {
                                    sample.advantage()
                                } else {
                                    normalisation.apply(sample.advantage())
                                }
                            })
                            .collect();
                        let res = gpu.prepare_ppo_update(&usable, pool)?;
                        (res, advs)
                    }
                    TrainerEngine::Host(_) => (false, Vec::new()),
                }
            } else {
                (false, Vec::new())
            };
            if gpu_resident {
                let to_drop = std::mem::take(&mut usable);
                pool.install(|| to_drop.into_par_iter().for_each(drop));
            }
            // Start the next update's rollout on the single `pool` only after `prepare_ppo_update`
            // has uploaded everything into VRAM and host sample buffers have been freed.
            if config.overlap_rollouts && gpu_resident && update + 1 < spec.updates {
                let next_params: Vec<ParamRow> = trainer.params();
                let next_policy = CpuPolicy::from_params(&next_params)?;
                let next_seeds = update_seeds(spec, config, update + 1);
                let next_config = PpoConfig {
                    sample_temp: config.sample_temp_at(update + 1, spec.updates),
                    ..config.clone()
                };
                let make_ref = &make;
                prefetched_handle = Some(scope.spawn(move || {
                    collect_rollouts(
                        spec,
                        &next_config,
                        update + 1,
                        &next_seeds,
                        &next_policy,
                        pool,
                        make_ref,
                    )
                }));
            }
            if usable_decisions > 0 {
                // `target_kl` is the only bound on this update that reads what the update did rather
                // than what it was told: once the mean KL from the behaviour policy passes the valve,
                // the remaining epochs and minibatches are skipped and the weights stand.
                'update: for epoch in 0..config.epochs {
                    epochs_run += 1;
                    let mut order: Vec<usize> = (0..usable_decisions).collect();
                    shuffle_permutation(&mut order, &mut shuffle);
                    // The shuffle decides what each minibatch is made of; the sort decides how much
                    // padding it pays for it. Both are needed: without the shuffle the same samples
                    // would meet in every epoch, without the sort a batch pads every decision to the
                    // widest legal set among them (`batch::minibatch_chunks`).
                    let chunks = minibatch_chunks(
                        &mut order,
                        config.minibatch,
                        |index| usable_legal_lens[index],
                        &mut shuffle,
                    );
                    match &mut trainer {
                        TrainerEngine::Gpu(gpu) => {
                            let (step_metrics, p_slots, r_rows, stopped) = if gpu_resident {
                                gpu.run_ppo_resident_epoch(
                                    &order,
                                    &chunks,
                                    &sample_advantages,
                                    &update_config,
                                    kl_total,
                                    optimizer_steps,
                                    value_only,
                                )?
                            } else {
                                let mut raw_batches = Vec::with_capacity(chunks.len());
                                for range in chunks {
                                    let batch: Vec<&StepSample> = order[range.clone()]
                                        .iter()
                                        .map(|index| &usable[*index])
                                        .collect();
                                    let advs: Vec<f32> = order[range]
                                        .iter()
                                        .map(|index| sample_advantages[*index])
                                        .collect();
                                    raw_batches.push((batch, advs));
                                }
                                gpu.run_ppo_epoch(
                                    raw_batches,
                                    &update_config,
                                    kl_total,
                                    optimizer_steps,
                                    pool,
                                    value_only,
                                )?
                            };
                            padded_slots += p_slots;
                            real_rows += r_rows;
                            for m in step_metrics {
                                optimizer_steps += 1;
                                kl_total += m.kl;
                                aggregate.absorb(&m, epoch);
                            }
                            if stopped {
                                early_stop = true;
                                break 'update;
                            }
                        }
                        TrainerEngine::Host(host) => {
                            for range in chunks {
                                let batch: Vec<&StepSample> = order[range.clone()]
                                    .iter()
                                    .map(|index| &usable[*index])
                                    .collect();
                                let widest = batch
                                    .iter()
                                    .map(|sample| sample.features.len())
                                    .max()
                                    .unwrap_or(0);
                                padded_slots += batch.len() * widest;
                                real_rows += batch
                                    .iter()
                                    .map(|sample| sample.features.len())
                                    .sum::<usize>();
                                adv_buf.clear();
                                for sample in &batch {
                                    adv_buf.push(if use_grpo {
                                        sample.advantage()
                                    } else {
                                        normalisation.apply(sample.advantage())
                                    });
                                }
                                let metrics = pool.install(|| {
                                    host.step_ppo(&batch, &adv_buf, &update_config, value_only)
                                })?;
                                optimizer_steps += 1;
                                kl_total += metrics.kl;
                                aggregate.absorb(&metrics, epoch);
                                if let Some(target) = config.target_kl {
                                    if kl_total / optimizer_steps as f64
                                        > EARLY_STOP_KL_FACTOR * target
                                    {
                                        early_stop = true;
                                        break 'update;
                                    }
                                }
                            }
                        }
                    }
                }
                aggregate.normalise();
            }

            let mut sil_episodes = 0usize;
            let mut sil_loss = 0.0f64;
            if !value_only && config.sil_top_k > 0 && config.sil_steps > 0 && config.sil_lr_scale > 0.0 {
                let sil_threshold = if elite_buffer.has_clear_zero()
                    && config.leaky_win_reward < CLEAR_REWARD - 1e-9
                {
                    mean_return.max(config.leaky_win_reward)
                } else {
                    mean_return
                };
                let elites = elite_buffer.better_than(sil_threshold);
                sil_episodes = elites.len();
                if !elites.is_empty() {
                    let elite_samples: Vec<&StepSample> =
                        elites.iter().flat_map(|ep| ep.samples.iter()).collect();
                    let mut order: Vec<usize> = (0..elite_samples.len()).collect();
                    shuffle_permutation(&mut order, &mut shuffle);
                    let chunks = minibatch_chunks(
                        &mut order,
                        config.minibatch,
                        |index| elite_samples[index].features.len(),
                        &mut shuffle,
                    );
                    let sil_lr = config.learning_rate * config.sil_lr_scale;
                    let min_adv = if elite_buffer.has_win() {
                        0.0f32
                    } else {
                        0.05f32
                    };
                    let mut sil_loss_sum = 0.0f64;
                    let mut sil_steps_run = 0usize;
                    for range in chunks.into_iter().take(config.sil_steps) {
                        let batch: Vec<&StepSample> = order[range]
                            .iter()
                            .map(|index| elite_samples[*index])
                            .collect();
                        let loss = match &mut trainer {
                            TrainerEngine::Host(host) => pool.install(|| {
                                let l = host.step_sil(
                                    &batch,
                                    sil_lr,
                                    update_temp,
                                    config.value_coef * 0.5,
                                    min_adv,
                                    config.max_qout_norm,
                                )?;
                                host.clamp_qout_range(
                                    config.min_qout_norm,
                                    config.max_qout_norm,
                                );
                                Ok::<f64, MlpError>(l)
                            })?,
                            TrainerEngine::Gpu(gpu) => {
                                let l = gpu.step_sil(
                                    &batch,
                                    sil_lr,
                                    update_temp,
                                    config.value_coef * 0.5,
                                    min_adv,
                                    config.max_qout_norm,
                                )?;
                                gpu.clamp_qout_range(
                                    config.min_qout_norm,
                                    config.max_qout_norm,
                                );
                                l
                            }
                        };
                        sil_loss_sum += loss;
                        sil_steps_run += 1;
                    }
                    if sil_steps_run > 0 {
                        sil_loss = sil_loss_sum / sil_steps_run as f64;
                    }
                }
            }
            let train_s = training_started.elapsed().as_secs_f64();

            // Host weights once: the same rows name this update's `|θ|` and, when the run scores
            // itself here, are what a later score would have to beat to become the best.
            let current_params: Vec<ParamRow> = trainer.params();
            let params_l2 = current_params
                .iter()
                .flat_map(|row| row.values.iter())
                .map(|value| f64::from(*value) * f64::from(*value))
                .sum::<f64>()
                .sqrt();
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
                mean_advantage: f64::from(normalisation.mean),
                advantage_std: f64::from(normalisation.deviation),
                one_outcome,
                mean_ratio: aggregate.mean_ratio,
                clip_fraction: aggregate.clip_fraction,
                params_l2,
                rollout_s,
                train_s,
                elapsed_s: started.elapsed().as_secs_f64(),
                optimizer_steps,
                epochs_run,
                padding_ratio: if padded_slots == 0 {
                    0.0
                } else {
                    1.0 - real_rows as f64 / padded_slots as f64
                },
                mean_kl: if optimizer_steps == 0 {
                    f64::NAN
                } else {
                    kl_total / optimizer_steps as f64
                },
                early_stop,
                forced_advances,
                reversal_blocks,
                sil_episodes,
                sil_loss,
                value_explained,
            });
            // The update's line, now, not at the end of the run: a 40-update job on the 3080 Ti prints
            // one line every few minutes, and a plot of `wins`/`kl` while it runs is the only way to see
            // a divergence before hour four.
            if let Some(report) = updates.last() {
                hooks.update(report);
            }
            if config.save_every > 0 && (update + 1) % config.save_every == 0 {
                let snapshot = Checkpoint::new(current_params.clone(), base_provenance.clone());
                hooks.snapshot(update + 1, &snapshot);
            }
            if let Some(selection) = &spec.selection {
                // Every `every`-th update, and always the last one: a run has to score the weights it
                // would emit, or "the best" is only the best of the ones it happened to look at.
                let due = (update + 1) % selection.every == 0 || update + 1 == spec.updates;
                if due {
                    // Finish any in-flight prefetched rollout before using the full `pool` for
                    // selection scoring so CPU threads are not oversubscribed.
                    if let Some(handle) = prefetched_handle.take() {
                        prefetched_ready = Some(handle.join().map_err(|_| {
                            MlpError::Config("the prefetched rollout thread panicked".to_owned())
                        })??);
                    }
                    let scored = update + 1;
                    let (score, argmax_clears) = score_selection_band(
                        &current_params,
                        selection.seed_start,
                        selection.episodes,
                        spec.max_steps,
                        config.best_sample_passes,
                        config.sample_temp,
                        pool,
                        &make,
                    )?;
                    let improved = match &best {
                        Some(incumbent) => score.better_than(&incumbent.score),
                        None => true,
                    };
                    let report = PpoSelectionReport {
                        update: scored,
                        score: score.clone(),
                        best: improved,
                        sample_passes: config.best_sample_passes,
                        argmax_clears,
                        argmax_episodes: argmax_clears.map(|_| selection.episodes),
                    };
                    hooks.selection(&report);
                    selections.push(report);
                    if improved {
                        let candidate = best_checkpoint(
                            scored,
                            &score,
                            current_params.clone(),
                            &base_provenance,
                            selection,
                        );
                        // Handed over before the next rollout starts: this is the file the run would
                        // otherwise only write after its last update, and the cap does not wait for it.
                        hooks.best(&candidate);
                        best = Some(candidate);
                    } else if update + 1 < spec.updates {
                        // Catastrophic-only rollback: never reset weights or Adam momentum on binomial
                        // band noise; roll back only when the clear rate fell by at least three pooled
                        // standard errors (`SelectionScore::is_catastrophic_drop_to`), keeping the
                        // enriched `elite_buffer` (`SIL`).
                        if let Some(incumbent) = &best {
                            if incumbent.score.is_catastrophic_drop_to(&score) {
                                trainer = TrainerEngine::from_params(
                                    &incumbent.checkpoint.params,
                                    use_gpu,
                                )?;
                                // A rollout prefetched by the collapsed weights is not what the
                                // rolled-back policy would play: drop it and play the next update
                                // afresh from the restored weights.
                                prefetched_ready = None;
                                if let Some(handle) = prefetched_handle.take() {
                                    let _ = handle.join();
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    })?;

    let params: Vec<ParamRow> = trainer.params();
    let final_checkpoint = Checkpoint::new(params, base_provenance);
    let best_update = best.as_ref().map(|best| best.update);
    Ok(TrainOutcome {
        final_checkpoint,
        best,
        report: PpoReport {
            device: device_label.to_owned(),
            updates,
            selections,
            best_update,
        },
    })
}

/// Apply configured pure-terminal `leaky_win_reward` to non-truncated leaky wins
/// (`won && line_count > 0.0`) so `EliteBuffer`, GAE, value regression, and PPO advantages
/// share the exact same terminal scalar while keeping `eval-mlp` unchanged.
pub(crate) fn apply_leaky_win_reward(runs: &mut [EpisodeRun], leaky_win_reward: f64) {
    if (leaky_win_reward - LEAKY_WIN_REWARD).abs() <= f64::EPSILON {
        return;
    }
    for run in runs {
        if !run.truncated && run.won && run.line_count > 0.0 {
            run.terminal_reward = leaky_win_reward;
            for sample in &mut run.samples {
                if !sample.forced {
                    sample.episode_return = leaky_win_reward;
                }
            }
        }
    }
}
