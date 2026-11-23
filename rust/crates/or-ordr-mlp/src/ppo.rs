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
use burn::module::AutodiffModule;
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
#[cfg(test)]
use crate::batch::{build_factored_payload_into, build_payload_into};
use crate::batch::{
    argmax_with_priority, argmax_with_priority_allowed, decision_features, episode_weight,
    log_prob_of, minibatch_chunks, sample_index, softmax_into, FeatureRows, StepSample,
};
use crate::fast_train::HostTrainer;
use crate::gpu_train::GpuTrainer;

enum TrainerEngine {
    Host(HostTrainer),
    Gpu(GpuTrainer),
}

impl TrainerEngine {
    fn from_params(rows: &[ParamRow], use_gpu: bool) -> Result<Self, MlpError> {
        if use_gpu {
            Ok(Self::Gpu(GpuTrainer::from_params(rows)?))
        } else {
            Ok(Self::Host(HostTrainer::from_params(rows)?))
        }
    }

    fn params(&self) -> Vec<ParamRow> {
        match self {
            Self::Host(h) => h.params(),
            Self::Gpu(g) => g.params(),
        }
    }

    fn scale_policy_logits(&mut self, scale: f32) {
        match self {
            Self::Host(h) => h.scale_policy_logits(scale),
            Self::Gpu(g) => g.scale_policy_logits(scale),
        }
    }

    fn clamp_qout_norm(&mut self, max_norm: f32) {
        match self {
            Self::Host(h) => h.clamp_qout_norm(max_norm),
            Self::Gpu(g) => g.clamp_qout_norm(max_norm),
        }
    }

    fn clamp_qout_range(&mut self, min_norm: f32, max_norm: f32) {
        match self {
            Self::Host(h) => h.clamp_qout_range(min_norm, max_norm),
            Self::Gpu(g) => g.clamp_qout_range(min_norm, max_norm),
        }
    }

    fn step_bc_hard(&mut self, batch: &[&StepSample], lr: f64) -> Result<f64, MlpError> {
        match self {
            Self::Host(h) => h.step_bc_hard(batch, lr),
            Self::Gpu(g) => g.step_bc_hard(batch, lr),
        }
    }

    fn step_sil(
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
use crate::net::{
    Checkpoint, CpuAutodiff, CpuPolicy, GpuAutodiff, ParamRow, PolicyScratch, PolicyValueNet,
    SelectionRecord, TrainProvenance,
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
    /// Where the run scores its own greed while it trains, and which weights it keeps as its best.
    /// `None` scores nothing and emits the last update's weights only, which is what every run did
    /// before [`SelectionSpec`] existed.
    pub selection: Option<SelectionSpec>,
}

/// The band a run scores itself on while it trains, and how often.
///
/// `train-mlp` used to keep only the last update's weights. Run #44296388841 measured what that
/// costs: continuing from `checkpoints/easy-off-44219973651.json` (easy/off argmax 6/20 clears, 37.9
/// rounds) for 20 updates left the sampled band at 6/20 but took the argmax read to 1/20, and 80
/// updates took both to 0/20. Nothing in the written file said a better policy had existed earlier in
/// the run, and the run that could still clear 6/20 was gone.
///
/// So a run now scores the argmax policy on the reserved model-selection band
/// (`or_ordr_learn::curriculum::SELECTION_SPLIT`, `4000..4020`) at its starting point, after every
/// `every`-th update, and after the last one, and keeps the weights of the best score seen
/// ([`TrainOutcome::best`]). The band is the selection split, not the holdout: choosing between
/// checkpoints is exactly what it is reserved for, and the holdout (`3000..3020`) is read once per
/// promotion decision, never mid-run.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectionSpec {
    /// First selection seed; the band must stay inside `SELECTION_SPLIT` (the CLI refuses the rest).
    pub seed_start: u64,
    pub episodes: usize,
    /// Score after every `every`-th update. The start and the last update are always scored.
    pub every: usize,
}

/// One argmax score on the selection band.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SelectionScore {
    pub episodes: usize,
    /// Wins with an empty line: the promotion unit, `eval-mlp`'s `clears`.
    pub clears: usize,
    pub wins: usize,
    pub mean_rounds: f64,
}

impl SelectionScore {
    /// Strictly better than `other`: clears, then wins, then mean rounds. A tie is not better, so a
    /// later update has to actually win more to take the file from an earlier one.
    pub fn better_than(&self, other: &SelectionScore) -> bool {
        match (self.clears, self.wins).cmp(&(other.clears, other.wins)) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => self.mean_rounds.total_cmp(&other.mean_rounds).is_gt(),
        }
    }

    /// Whether `candidate` is a catastrophic collapse relative to `self` (`self` has at least 6
    /// clears, `candidate` loses strictly more than half of them, AND mean survival depth drops by
    /// at least `4.5` rounds so normal 20-seed greedy tie-flip variance at steady survival depth
    /// never triggers a false-alarm weight/momentum reset).
    pub fn is_catastrophic_drop_to(&self, candidate: &SelectionScore) -> bool {
        self.clears >= 6
            && candidate.clears.saturating_mul(2) < self.clears
            && (self.mean_rounds - candidate.mean_rounds) >= 4.5
            && self.better_than(candidate)
    }
}

/// One score the run took while it trained, as its log reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PpoSelectionReport {
    /// `0` is the run's starting point (the `--init` policy or the BC warm start); `n` is after
    /// update `n`.
    pub update: usize,
    pub score: SelectionScore,
    /// True when this score became the run's best. The first score always does, so the starting
    /// point is a candidate and nothing later can be worse than it.
    pub best: bool,
}

/// The best score a run measured, with the weights that scored it.
#[derive(Debug, Clone, PartialEq)]
pub struct BestSelection {
    /// `0` is the run's starting point; `n` is after update `n`.
    pub update: usize,
    pub score: SelectionScore,
    pub checkpoint: Checkpoint,
}

/// What a run reports while it is still running.
///
/// The three things a reader of a long run needs before it ends, each at the moment it happens:
///
/// * [`TrainHooks::on_update`] — one line per update, once its rollout and its optimizer steps are
///   final, with its losses and its k/l numbers. A job that prints nothing until the last update
///   leaves a cancelled log with no progress in it at all.
/// * [`TrainHooks::on_selection`] — every selection score, including the run's starting point, so the
///   band that the best is chosen on is visible as it is measured.
/// * [`TrainHooks::on_best`] — the new best weights, as they become the best. The caller writes them
///   to disk (`train-mlp` -> `<stem>-best.json`), which is what makes a 240-minute timeout cost the
///   run nothing: the best policy it found is already on disk when the process is killed.
///
/// The crate writes no files and prints nothing itself; these are the caller's, and the order is the
/// order the run produces them in (`on_selection` before `on_best` for the same score). A hook gets
/// the report by reference and is free to record it, print it or ignore it.
#[derive(Default)]
pub struct TrainHooks<'a> {
    pub on_update: Option<&'a mut dyn FnMut(&PpoUpdateReport)>,
    pub on_selection: Option<&'a mut dyn FnMut(&PpoSelectionReport)>,
    pub on_best: Option<&'a mut dyn FnMut(&BestSelection)>,
}

impl TrainHooks<'_> {
    fn update(&mut self, report: &PpoUpdateReport) {
        if let Some(hook) = self.on_update.as_mut() {
            (**hook)(report);
        }
    }

    fn selection(&mut self, report: &PpoSelectionReport) {
        if let Some(hook) = self.on_selection.as_mut() {
            (**hook)(report);
        }
    }

    fn best(&mut self, best: &BestSelection) {
        if let Some(hook) = self.on_best.as_mut() {
            (**hook)(best);
        }
    }
}

/// What a training run produced.
#[derive(Debug, Clone, PartialEq)]
pub struct TrainOutcome {
    /// The last update's weights, always.
    pub final_checkpoint: Checkpoint,
    /// The best-measured weights, when the run scored itself at all (`MlpTrainSpec::selection`).
    pub best: Option<BestSelection>,
    pub report: PpoReport,
}

/// PPO and optimiser hyper-parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct PpoConfig {
    pub learning_rate: f64,
    /// PPO's clip range `ε`.
    pub clip: f64,
    /// Passes over each collected batch.
    pub epochs: usize,
    /// Samples per optimizer step. `128` by default: a minibatch's payload is
    /// `batch × max(actions) × 1,043` floats and every step is a burst of Vulkan kernel launches whose
    /// fixed cost is paid per step, not per sample. The batches are built from decisions with similar
    /// legal-set sizes ([`minibatch_chunks`]), so doubling the batch does not double the padding it
    /// carries — measured on the `easy/off` lane, a 128-decision bucketed batch uploads about what a
    /// 64-decision random one did, for half the steps.
    pub minibatch: usize,
    pub value_coef: f64,
    /// `0.0` by default: the reward stays the map's win/loss only.
    pub entropy_coef: f64,
    /// Seed for the minibatch shuffle and for the CPU initialisation, so a run replays its own
    /// order. The weights themselves come from the framework's initialiser.
    pub seed: u64,
    /// Stop an update once the KL from the behaviour policy, averaged over the minibatches it has
    /// measured so far, passes `EARLY_STOP_KL_FACTOR × target_kl`; the rest of that update's epochs
    /// are skipped and its weights kept. `None` runs every epoch of every update.
    ///
    /// This is the second half of the step-size bound `lr` sets (see the module docs): it is the
    /// only thing here that reacts to *how far* the update actually moved the policy, and it is the
    /// reason a batch with one win among three losses cannot spend four epochs pushing that win.
    pub target_kl: Option<f64>,
    /// GAE decay `λ ∈ (0, 1]` with `γ = 1.0` and pure terminal return (no per-step reward shaping).
    /// `1.0` recovers exact Monte Carlo `R - V(s_t)`.
    pub gae_lambda: f64,
    /// When `true` (default), episodes that hit `max_steps` are graded with
    /// `defeat_reward(run.rounds)` instead of being silently dropped from training.
    pub grade_truncated: bool,
    /// Softmax temperature applied during `Selection::Sample` rollouts (`1.0` = unscaled).
    /// `old_log_prob` is still recorded from the unscaled `T = 1.0` policy so PPO ratios start at
    /// `1.0`.
    pub sample_temp: f32,
    /// Maximum number of elite completed episodes kept for Self-Imitation Learning (SIL). `0`
    /// disables SIL.
    pub sil_top_k: usize,
    /// Maximum number of SIL cross-entropy minibatches run after each PPO update.
    pub sil_steps: usize,
    /// Multiplier on `learning_rate` for SIL steps (`lr_sil = learning_rate * sil_lr_scale`).
    pub sil_lr_scale: f64,
    /// Hard-seed Best-of-N Expert Iteration (Rejection-Sampled Fine-Tuning, RFT) attempts per
    /// train seed. `0` (default) runs standard PPO + SIL. When `> 0`, each train seed first runs
    /// a near-greedy check (`T = 0.01`); if it does not achieve `win && line_count == 0`, up to
    /// `rft_attempts` stochastic rollouts at `sample_temp` search for a unit-count-0 clear, and
    /// the update distills verified unit-count-0 clears (2x weight on rescued hard seeds) via
    /// supervised cross-entropy without negative-advantage gradient noise.
    pub rft_attempts: usize,
    /// Same-seed Group Relative Policy Optimization (GRPO) group size (`0` or `1` = standard
    /// cross-seed PPO). When `>= 2` (and `rft_attempts == 0`), each train seed in the batch is
    /// rolled out `grpo_group` times independently on the exact same RNG seed and advantages are
    /// normalized strictly WITHIN each seed's own group (`(r_i - mean_g) / std_g`), canceling
    /// 100% of cross-seed map-RNG variance while explicitly rewarding `win && line_count == 0`
    /// (`1.0`) over non-zero wins (`0.5`) and defeats (`defeat_reward`).
    pub grpo_group: usize,
    /// Same-seed Greedy-vs-Exploratory Contrastive PPO search attempts per seed (`0` = disabled).
    /// When `> 0` (and `rft_attempts == 0`), each seed runs a deterministic greedy trajectory
    /// first; if it already achieves `won && line_count == 0`, zero search rollouts are spent and
    /// its policy gradient is zeroed to preserve the solved seed. Otherwise up to
    /// `contrast_attempts` stochastic rollouts at `sample_temp` search for a better trajectory
    /// (stopping early on `won && line_count == 0`), and any rescuing trajectory is paired `+w` vs
    /// `-w` against the failed greedy trajectory on the exact same seed under clipped PPO.
    pub contrast_attempts: usize,
    /// Positive factor applied once to `q_out.weight` and `q_out.bias` when loading `--init`
    /// (`1.0` = unchanged). Preserves exact `argmax` action rankings at update 0 while shrinking
    /// saturated logit gaps to reopen stochastic exploration.
    pub init_logit_scale: f32,
    /// Optional L2 norm floor on `q_out.weight` (`0.0` = disabled). Prevents contrastive `-w`
    /// updates from shrinking `q_out` into high-entropy uniform noise while preserving `argmax`.
    pub min_qout_norm: f32,
    /// Optional L2 norm ceiling on `q_out.weight` (`0.0` = unbounded). Projects `q_out` by a
    /// positive scalar after each optimizer step, preventing unbounded logit growth without
    /// changing `argmax`.
    pub max_qout_norm: f32,
    /// When `true` and the current batch (or GRPO group) contains at least one win, non-winning
    /// episodes receive the map's pure terminal `DEFEAT_REWARD` (`-1.0`) instead of
    /// `defeat_reward(rounds)` (`-0.2` at R66), removing the deep-defeat local-optimum trap while
    /// preserving `defeat_reward` bootstrap on zero-win batches.
    pub flat_defeat_on_win: bool,
}

impl Default for PpoConfig {
    fn default() -> Self {
        Self {
            learning_rate: 1.0e-4,
            clip: 0.2,
            epochs: 4,
            minibatch: 128,
            value_coef: 0.5,
            entropy_coef: 0.0,
            seed: 0x0d15_ea5e_5bad_5eed,
            target_kl: Some(DEFAULT_TARGET_KL),
            gae_lambda: 0.95,
            grade_truncated: true,
            sample_temp: 1.0,
            sil_top_k: 8,
            sil_steps: 2,
            sil_lr_scale: 0.5,
            rft_attempts: 0,
            grpo_group: 0,
            contrast_attempts: 0,
            init_logit_scale: 1.0,
            min_qout_norm: 0.0,
            max_qout_norm: 0.0,
            flat_defeat_on_win: false,
        }
    }
}

/// PPO's usual KL safety valve, and the factor an update has to pass to be cut short.
pub const DEFAULT_TARGET_KL: f64 = 0.02;
pub const EARLY_STOP_KL_FACTOR: f64 = 1.5;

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
        if let Some(target) = self.target_kl {
            if !(target.is_finite() && target > 0.0) {
                return Err(MlpError::Config(
                    "--target-kl must be a positive finite number (0 disables it in the CLI)"
                        .to_owned(),
                ));
            }
        }
        if !(self.gae_lambda.is_finite() && self.gae_lambda > 0.0 && self.gae_lambda <= 1.0) {
            return Err(MlpError::Config(
                "--gae-lambda must be a finite number in (0, 1]".to_owned(),
            ));
        }
        if !(self.sample_temp.is_finite() && self.sample_temp > 0.0) {
            return Err(MlpError::Config(
                "--sample-temp must be a positive finite number".to_owned(),
            ));
        }
        if !(self.sil_lr_scale.is_finite() && self.sil_lr_scale >= 0.0) {
            return Err(MlpError::Config(
                "--sil-lr-scale must be a finite number >= 0".to_owned(),
            ));
        }
        if !(self.init_logit_scale.is_finite() && self.init_logit_scale > 0.0) {
            return Err(MlpError::Config(
                "--init-logit-scale must be a positive finite number".to_owned(),
            ));
        }
        if !(self.min_qout_norm.is_finite() && self.min_qout_norm >= 0.0) {
            return Err(MlpError::Config(
                "--min-qout-norm must be a finite number >= 0".to_owned(),
            ));
        }
        if !(self.max_qout_norm.is_finite() && self.max_qout_norm >= 0.0) {
            return Err(MlpError::Config(
                "--max-qout-norm must be a finite number >= 0".to_owned(),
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
    /// The batch's mean terminal return: `+1` per clear, [`defeat_reward`] per defeat, so a batch of
    /// defeats reads above `-1.0` in proportion to how deep they got.
    ///
    /// It is not the training signal (the update acts on the centred advantage); it is what the run's
    /// progress line prints.
    pub mean_return: f64,
    pub mean_rounds: f64,
    pub decisions: usize,
    pub usable_decisions: usize,
    pub policy_loss: f64,
    pub value_loss: f64,
    pub entropy: f64,
    /// What the update's own `A = R - V` averaged to over the episodes it trained on, *before* it was
    /// centred: the batch's offset. A value near `0` means the value head already predicted the
    /// outcomes this policy got, and the advantages are comparisons between its actions. A strongly
    /// negative value is the head sitting above the outcomes ("nearly everything I did lost"), and
    /// the update is then mostly a constant downward push: `-1.089` is what
    /// `checkpoints/easy-off-44219973651.json` measures, with the head at `+0.489` against outcomes
    /// averaging `-0.60` (`notes/PPO_SIGNAL_20261119.md`).
    #[serde(default)]
    pub mean_advantage: f64,
    /// The spread of those per-episode advantages. `0` means the value head gave the same number to
    /// every step of every episode it kept.
    #[serde(default)]
    pub advantage_std: f64,
    /// True when every episode this update trained on ended the same way. Its advantage is then
    /// exactly `0.0` — one outcome repeated is no comparison between actions — so the policy does not
    /// move and only the value head trains. Run #44482450381 kept stepping through batches of eight
    /// losses and no win, and every one of them pushed the policy down.
    ///
    /// Since defeats pay by depth ([`defeat_reward`]), a batch of nothing but defeats is no longer
    /// one outcome: it carries the same flag only when its defeats are within [`MIN_CONTRAST_ROUNDS`]
    /// of each other, i.e. when the batch holds no depth difference worth learning from.
    #[serde(default)]
    pub one_outcome: bool,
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
    /// How many optimizer (Adam) steps this update took: all of them unless the KL valve stopped it
    /// early. With a fixed `lr`, `lr × this` is how far the update could have moved every parameter.
    #[serde(default)]
    pub optimizer_steps: usize,
    /// How many epochs of its batch the update actually ran (`0` when the batch held nothing
    /// usable).
    #[serde(default)]
    pub epochs_run: usize,
    /// Fraction of the rows this update's minibatches carried that were padding:
    /// `1 - sum(real rows) / sum(batch × widest legal set)`. `0.0` means no minibatch padded at all
    /// (one decision per batch, or every decision in a batch with the same legal-set size). It is
    /// reported because the bucketing is invisible otherwise: the padding is masked out of the loss,
    /// so the only place its cost shows is here and in `train_s`.
    #[serde(default)]
    pub padding_ratio: f64,
    /// Mean KL from the behaviour policy over the minibatches this update measured
    /// (`mean(ratio - 1 - log ratio)`), the number `target_kl` is compared against.
    #[serde(default)]
    pub mean_kl: f64,
    /// True when `target_kl` cut the update short: the rest of its epochs were skipped.
    #[serde(default)]
    pub early_stop: bool,
    /// Steps the round clock played instead of a policy decision. A sampled rollout never takes
    /// one (see [`run_episode`]), so this is the measured half of that contract.
    pub forced_advances: usize,
    /// How many of `guard_steps` removed a 창고 `store:N` / `take:N` round trip (or a second `Ao`
    /// flip from one state key) instead of a repeated token.
    #[serde(default)]
    pub reversal_blocks: usize,
    /// Number of elite episodes from [`EliteBuffer`] whose return exceeded this update's batch mean
    /// and fed Self-Imitation Learning (SIL) steps.
    #[serde(default)]
    pub sil_episodes: usize,
    /// Mean cross-entropy loss across this update's SIL steps (`0.0` when no SIL step ran).
    #[serde(default)]
    pub sil_loss: f64,
}

/// The whole run's report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PpoReport {
    pub device: String,
    pub updates: Vec<PpoUpdateReport>,
    /// Every score the run took while it trained, in order: the starting point first.
    #[serde(default)]
    pub selections: Vec<PpoSelectionReport>,
    /// The update whose weights scored best (`0` is the starting point), when the run scored itself.
    #[serde(default)]
    pub best_update: Option<usize>,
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

/// The round the map's own clock stops at (`max_rounds: 66` in every training env): `o0o` ends the
/// game at the end of round 65, so a defeat can never be deeper than this.
pub(crate) const FINAL_ROUND: f64 = 66.0;

/// What a clear pays.
pub(crate) const CLEAR_REWARD: f64 = 1.0;

/// What a defeat pays before the round term: the map's own `-1`.
pub(crate) const DEFEAT_REWARD: f64 = -1.0;

/// How much of a defeat's `-1` a defeat at [`FINAL_ROUND`] gives back (`-1.0` -> `-0.2`).
///
/// 지우 님, 2026-11-19: *"졌어도 길게 갔으면 잘한 거다"*. The map pays one outcome at the end, so a
/// defeat at round 59 and a defeat at round 7 used to be the same sample: a batch with no win in it
/// taught the policy nothing about which of the two runs was worth repeating, and once the wins run
/// out ([`AdvantageNormalisation`]) a lane that cannot tell them apart has no signal left. The
/// defeats' depth is the only information the map gives about a run that did not clear, so a defeat
/// is paid by how far it got.
///
/// This is still a *terminal* term, not shaping: it is one scalar per episode, written into the
/// episode's return exactly where the `-1` was, and no step of the episode is paid anything. `0.8`
/// keeps every defeat strictly below every clear (`-0.2 < 1.0`), so the win/loss order is untouched
/// and a policy that trades a clear for a long defeat is still moving the wrong way.
pub(crate) const DEFEAT_ROUND_BONUS: f64 = 0.8;

/// What a defeat pays at a given depth: `-1.0` at round 0 rising to `-0.2` at [`FINAL_ROUND`].
///
/// `-0.99` at round 1, `-0.60` at round 33, `-0.27` at round 60, `-0.20` at round 66 and deeper.
pub(crate) fn defeat_reward(rounds: u32) -> f64 {
    let progress = (f64::from(rounds) / FINAL_ROUND).clamp(0.0, 1.0);
    DEFEAT_REWARD + DEFEAT_ROUND_BONUS * progress
}

/// Terminal return for surviving the final round with leaked lane creeps (`line_count > 0.0`).
///
/// Pure terminal outcome at episode end (zero step-by-step shaping): a true `line_count == 0.0`
/// clear earns [`CLEAR_REWARD`] (`+1.0`), while a leaky survival earns `+0.5` — matching GRPO's
/// outcome contrast (`use_grpo`) across both `grpo_group == 0` (Batch-Wide GAE PPO) and GRPO.
pub(crate) const LEAKY_WIN_REWARD: f64 = 0.5 * CLEAR_REWARD;

/// One episode's terminal return: `+1.0` for a `line_count == 0` clear, `+0.5` for a leaky win
/// (`won && line_count > 0`), [`defeat_reward`] for a defeat, `0.0` for a truncated episode
/// (which never trains).
pub(crate) fn terminal_reward_of(won: bool, lost: bool, rounds: u32, line_count: f64) -> f64 {
    if won {
        if line_count == 0.0 {
            CLEAR_REWARD
        } else {
            LEAKY_WIN_REWARD
        }
    } else if lost {
        defeat_reward(rounds)
    } else {
        0.0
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
    pub(crate) fn observe(&mut self, observation: &Observation) -> bool {
        let round = observation.round.max(0.0) as u32;
        if round != self.round {
            self.round = round;
            self.same_round = 0;
        }
        self.same_round += 1;
        self.same_round > Self::MAX_SAME_ROUND
    }

    /// Rearm after the clock played the round, so the next round gets its own budget.
    pub(crate) fn rearm(&mut self) {
        *self = Self::default();
    }
}

/// Filter out loop-blocked actions before scoring during sampled / DAgger rollouts.
///
/// Never removes `"advance"`, and falls back to the full `legal` slice if filtering would leave
/// zero actions. Because the filtered list is what the policy scores and stores in
/// [`StepSample::features`], PPO's `new_log_prob`, `ratio`, and `kl` stay exact on-policy.
pub(crate) fn filter_allowed_actions<'a>(
    legal: &'a [ActionId],
    loops: &LoopWatch<DecisionKey>,
    key: &DecisionKey,
) -> Cow<'a, [ActionId]> {
    let any_blocked = legal
        .iter()
        .any(|action| action.as_str() != "advance" && loops.blocked(key, action.as_str()));
    if !any_blocked {
        return Cow::Borrowed(legal);
    }
    let filtered: Vec<ActionId> = legal
        .iter()
        .filter(|action| action.as_str() == "advance" || !loops.blocked(key, action.as_str()))
        .cloned()
        .collect();
    if filtered.is_empty() {
        Cow::Borrowed(legal)
    } else {
        Cow::Owned(filtered)
    }
}

/// Compute Generalized Advantage Estimation (GAE) with `γ = 1.0` and pure terminal return `R`
/// (zero per-step reward shaping) over an episode's chronological non-forced usable samples.
///
/// For non-forced usable indices `idx[0..n]`:
/// - `t = n - 1`: `delta_t = R - V(s_t)`
/// - `t < n - 1`: `delta_t = V(s_{t+1}) - V(s_t)`
/// - backward recursion: `gae = delta_t + gae_lambda * gae`
///
/// When `gae_lambda == 1.0`, the telescoping sum equals Monte Carlo `R - V(s_t)` exactly.
pub fn compute_gae(samples: &mut [StepSample], gae_lambda: f64) {
    let indices: Vec<usize> = samples
        .iter()
        .enumerate()
        .filter(|(_, sample)| !sample.forced && sample.usable)
        .map(|(index, _)| index)
        .collect();
    if indices.is_empty() {
        return;
    }
    let mut gae = 0.0f64;
    let last = indices.len() - 1;
    for pos in (0..=last).rev() {
        let idx = indices[pos];
        let v_t = f64::from(samples[idx].value);
        let delta = if pos == last {
            samples[idx].episode_return - v_t
        } else {
            let next_idx = indices[pos + 1];
            f64::from(samples[next_idx].value) - v_t
        };
        gae = delta + gae_lambda * gae;
        samples[idx].gae_advantage = Some(gae as f32);
    }
}

/// One completed, non-truncated high-return episode retained for Self-Imitation Learning (SIL).
#[derive(Debug, Clone)]
pub(crate) struct EliteEpisode {
    pub seed: u64,
    pub clears_unit_zero: bool,
    pub won: bool,
    pub rounds: u32,
    pub terminal_reward: f64,
    pub insertion_seq: u64,
    pub samples: Vec<StepSample>,
}

impl EliteEpisode {
    fn cmp_quality(&self, other: &Self) -> std::cmp::Ordering {
        (self.clears_unit_zero, self.won, self.rounds)
            .cmp(&(other.clears_unit_zero, other.won, other.rounds))
            .then_with(|| self.terminal_reward.total_cmp(&other.terminal_reward))
    }
}

/// Bounded elite replay buffer for Self-Imitation Learning (SIL).
///
/// Keeps up to `capacity` best completed non-truncated episodes seen so far, deduplicated by
/// `seed` (retaining the highest-ranked run per seed) and ranked by
/// `(clears_unit_zero, won, rounds, terminal_reward)` with recency tie-breaking so newly solved
/// seeds rotate into the buffer rather than locking on the lowest seed numbers.
#[derive(Debug, Clone)]
pub(crate) struct EliteBuffer {
    capacity: usize,
    next_seq: u64,
    episodes: Vec<EliteEpisode>,
}

impl EliteBuffer {
    /// Minimum terminal return required for a non-winning episode to qualify (~round 41+ survival).
    pub(crate) const MIN_ELITE_RETURN: f64 = -0.5;

    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity,
            next_seq: 0,
            episodes: Vec::new(),
        }
    }

    pub(crate) fn has_win(&self) -> bool {
        self.episodes.iter().any(|ep| ep.won)
    }

    pub(crate) fn has_clear_zero(&self) -> bool {
        self.episodes.iter().any(|ep| ep.clears_unit_zero)
    }

    /// Consider admitting a completed non-truncated episode.
    ///
    /// Before the first winning trajectory (`!has_win()`), deep survivals with
    /// `terminal_reward > MIN_ELITE_RETURN` (~round 41+) are admitted as bootstrap SIL targets.
    /// As soon as at least one winning trajectory (`won == true`) enters the buffer, non-winning
    /// defeats are purged and rejected so SIL never dilutes true wins with Round-50 losses.
    pub(crate) fn consider(&mut self, seed: u64, run: &EpisodeRun) -> bool {
        if self.capacity == 0 || run.truncated {
            return false;
        }
        if !run.won && (self.has_win() || run.terminal_reward <= Self::MIN_ELITE_RETURN) {
            return false;
        }
        let samples: Vec<StepSample> = run
            .samples
            .iter()
            .filter(|sample| !sample.forced && sample.usable)
            .cloned()
            .collect();
        if samples.is_empty() {
            return false;
        }
        if run.won {
            self.episodes.retain(|ep| ep.won || ep.seed == seed);
        }
        self.next_seq += 1;
        let candidate = EliteEpisode {
            seed,
            clears_unit_zero: run.won && run.line_count == 0.0,
            won: run.won,
            rounds: run.rounds,
            terminal_reward: run.terminal_reward,
            insertion_seq: self.next_seq,
            samples,
        };
        if let Some(existing) = self.episodes.iter_mut().find(|ep| ep.seed == seed) {
            if !candidate.cmp_quality(existing).is_lt() {
                *existing = candidate;
                self.sort_and_truncate();
                return true;
            }
            return false;
        }
        self.episodes.push(candidate);
        self.sort_and_truncate();
        self.episodes.iter().any(|ep| ep.seed == seed)
    }

    fn sort_and_truncate(&mut self) {
        self.episodes.sort_by(|a, b| {
            b.cmp_quality(a)
                .then_with(|| b.insertion_seq.cmp(&a.insertion_seq))
        });
        if self.episodes.len() > self.capacity {
            self.episodes.truncate(self.capacity);
        }
    }

    pub(crate) fn all(&self) -> &[EliteEpisode] {
        &self.episodes
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.episodes.len()
    }

    #[cfg(test)]
    pub(crate) fn episodes(&self) -> &[EliteEpisode] {
        &self.episodes
    }

    /// Elite episodes whose return is strictly better than `batch_mean_return` (restricted to
    /// winning trajectories once at least one win is present in the buffer).
    pub(crate) fn better_than(&self, batch_mean_return: f64) -> Vec<&EliteEpisode> {
        let only_wins = self.has_win();
        self.episodes
            .iter()
            .filter(|ep| (!only_wins || ep.won) && ep.terminal_reward > batch_mean_return + 1e-9)
            .collect()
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
    run_episode_with_temp(sim, policy, seed, max_steps, selection, collect_rows, 1.0)
}

/// Drive one episode with the CPU copy of the policy and an explicit sampling temperature.
///
/// Under `Selection::Sample`, [`LoopWatch`] filters out blocked free-action/창고 loops BEFORE
/// scoring (never removing `"advance"`), and `StepSample::features` stores that exact filtered
/// `allowed` action set, keeping PPO's `new_log_prob`, `ratio`, and `kl` exact on-policy with
/// `forced = false` and `forced_advances = 0`. When `sample_temp != 1.0`, sampling draws from
/// `softmax(logits / sample_temp)` and `log_prob` is computed from that exact temperature-scaled
/// distribution, matching `forward_batch_with_temp(..., config.sample_temp)` inside `update_once`
/// so PPO/GRPO stays strictly on-policy (`ratio = 1.0`, `kl = 0.0` before the first step) at any
/// temperature.
pub(crate) fn run_episode_with_temp<S: Sim>(
    sim: &mut S,
    policy: &CpuPolicy,
    seed: u64,
    max_steps: usize,
    selection: Selection,
    collect_rows: bool,
    sample_temp: f32,
) -> Result<EpisodeRun, MlpError> {
    run_episode_with_rng_seed(
        sim,
        policy,
        seed,
        seed,
        max_steps,
        selection,
        collect_rows,
        sample_temp,
    )
}

/// [`run_episode_with_temp`] with an explicit sampling RNG seed (`sample_seed`), decoupled from
/// the environment's episode seed (`seed`) so revisiting a train seed in a later PPO update (or
/// after a Best-Ratchet Rollback) explores a fresh stochastic trajectory rather than repeating
/// identical draws.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_episode_with_rng_seed<S: Sim>(
    sim: &mut S,
    policy: &CpuPolicy,
    seed: u64,
    sample_seed: u64,
    max_steps: usize,
    selection: Selection,
    collect_rows: bool,
    sample_temp: f32,
) -> Result<EpisodeRun, MlpError> {
    sim.reset(seed);
    let mut draw = seed_stream(sample_seed);
    let mut samples: Vec<StepSample> = Vec::new();
    // One set of forward buffers for the whole episode: scoring a decision refills them instead of
    // building a Burn tensor (and a `Vec` per legal action) for every step.
    let mut scratch = PolicyScratch::new();
    let mut scaled_logits: Vec<f32> = Vec::new();
    let mut sample_probs: Vec<f32> = Vec::new();
    let mut done = false;
    let mut won = false;
    let mut lost = false;
    let guarded = matches!(selection, Selection::Argmax);
    let use_temp = matches!(selection, Selection::Sample) && (sample_temp - 1.0).abs() > f32::EPSILON;
    let mut watch = RepeatWatch::default();
    let mut forced_advances = 0usize;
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
                let features = decision_features(&state, &observation, &legal)?;
                let token = legal[index].as_str().to_owned();
                loops.record(&key, &token);
                let step = sim.step(legal[index].clone());
                done = step.done;
                won = step.info.won;
                lost = step.info.lost;
                samples.push(StepSample {
                    features: if collect_rows {
                        features
                    } else {
                        FeatureRows::default()
                    },
                    chosen: index,
                    chosen_token: token,
                    // Nothing measured this decision under the policy: the clock took it.
                    log_prob: 0.0,
                    value: 0.0,
                    episode_return: 0.0,
                    episode_decisions: 0,
                    round,
                    usable: false,
                    forced: true,
                    gae_advantage: None,
                });
                forced_advances += 1;
                watch.rearm();
                continue;
            }
        }
        // Under `Selection::Sample`, mask loop-blocked actions BEFORE feature extraction/scoring so
        // `StepSample::features` holds the exact allowed action set PPO re-scores.
        let allowed: Cow<'_, [ActionId]> = if matches!(selection, Selection::Sample) {
            filter_allowed_actions(&legal, &loops, &key)
        } else {
            Cow::Borrowed(&legal)
        };
        // The observation-only block is the same in every action's row, so it is measured once per
        // decision and each action keeps only the slots it overrides (`FeatureRows`).
        let state = compute_state_features(&observation);
        let features = decision_features(&state, &observation, &allowed)?;
        policy.logits_into(&features, &mut scratch)?;
        softmax_into(&scratch.logits, &mut scratch.probabilities);
        let logits = &scratch.logits;
        let probabilities = &scratch.probabilities;
        let mut index = match selection {
            // A tie goes to the action that plays a round: `noop` is first in the legal order, so a
            // strict scan would keep an all-tied policy at round 1 (the linear lane's `tie_rank`).
            Selection::Argmax => argmax_with_priority(logits, &allowed),
            Selection::Sample => {
                if use_temp {
                    let inv_temp = 1.0 / sample_temp;
                    scaled_logits.clear();
                    scaled_logits.extend(logits.iter().map(|&logit| logit * inv_temp));
                    softmax_into(&scaled_logits, &mut sample_probs);
                    sample_index(&sample_probs, draw())
                } else {
                    sample_index(probabilities, draw())
                }
            }
        };
        // The free-action guard (argmax only). `blocked` is asked of the policy's own choice only,
        // and the replacement is the best-scoring action the round has not already answered with
        // twice (or undone a 창고 move with), so the guard never invents a preference - it removes
        // a loop. A step it takes is marked `forced`, exactly like the clock's, because no
        // log-probability measured it.
        let mut guided = false;
        if guarded {
            let verdict = loops.verdict(&key, allowed[index].as_str());
            if !verdict.is_open() {
                if let Some(alternative) = argmax_with_priority_allowed(logits, &allowed, |token| {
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
        let log_prob = if use_temp {
            log_prob_of(&sample_probs, index)
        } else {
            log_prob_of(probabilities, index)
        };
        let value = policy.value(&features, &mut scratch)?;
        let token = allowed[index].as_str().to_owned();
        loops.record(&key, &token);
        let step = sim.step(allowed[index].clone());
        done = step.done;
        won = step.info.won;
        lost = step.info.lost;
        samples.push(StepSample {
            features: if collect_rows {
                features
            } else {
                FeatureRows::default()
            },
            chosen: index,
            chosen_token: token,
            log_prob,
            value,
            // Filled in once the episode has an outcome; a truncated episode keeps `0.0` and is
            // marked unusable below (unless `train_with` grades it via `grade_truncated`).
            episode_return: 0.0,
            // The episode's length is not known until it ends; the fill below writes it, and an
            // update weights every decision of the episode by `1 / T_episode`.
            episode_decisions: 0,
            round,
            usable: false,
            forced: guided,
            gae_advantage: None,
        });
    }

    let observation = sim.observe();
    let rounds = observation.round.max(0.0) as u32;
    let terminal_reward = terminal_reward_of(won, lost, rounds, observation.line_count);
    // A truncated episode has no map outcome, so no step of it may train.
    let usable = done && (won || lost);
    let decisions = samples.len() as u32;
    for sample in &mut samples {
        // A forced step is the clock's, not the policy's: it carries no return and can never train,
        // even in an episode that ended.
        sample.episode_return = if sample.forced { 0.0 } else { terminal_reward };
        sample.usable = usable && !sample.forced;
        // One episode is one observation of the map's win/loss, however many decisions it took:
        // `1 / T` is the weight an update gives each of them (`batch::Payload::weights`).
        sample.episode_decisions = decisions;
    }
    Ok(EpisodeRun {
        steps: samples.len(),
        samples,
        won,
        lost,
        truncated: !done,
        rounds,
        line_count: observation.line_count,
        terminal_reward,
        forced_advances,
        guard_steps,
        reversal_blocks,
    })
}

/// Replay the deterministic `argmax` prefix for the first `prefix_steps` decisions and switch to
/// pure on-policy `Selection::Sample` (`sample_temp`) from `prefix_steps` onward, localizing
/// exploration to mid/late-game decision forks without perturbing an already-viable early build.
#[allow(clippy::too_many_arguments)]
fn run_prefix_fork_episode<S: Sim>(
    sim: &mut S,
    policy: &CpuPolicy,
    seed: u64,
    sample_seed: u64,
    max_steps: usize,
    sample_temp: f32,
    prefix_steps: usize,
) -> Result<EpisodeRun, MlpError> {
    const BURST_STEPS: usize = 20;
    sim.reset(seed);
    let mut rng = Lcg::new(sample_seed);
    let mut samples: Vec<StepSample> = Vec::new();
    let mut scratch = PolicyScratch::new();
    let mut scaled_logits: Vec<f32> = Vec::new();
    let mut sample_probs: Vec<f32> = Vec::new();
    let mut fork_probs: Vec<f32> = Vec::new();
    let mut done = false;
    let mut won = false;
    let mut lost = false;
    let use_temp = (sample_temp - 1.0).abs() > f32::EPSILON;
    let mut watch = RepeatWatch::default();
    let mut forced_advances = 0usize;
    let mut loops: LoopWatch<DecisionKey> = LoopWatch::default();
    let mut guard_steps = 0usize;
    let mut reversal_blocks = 0usize;
    let mut forked = false;
    let mut burst_remaining = 0usize;

    while !done && samples.len() < max_steps {
        let past_prefix = samples.len() >= prefix_steps;
        let observation = sim.observe();
        let legal = sim.legal_actions();
        let round = observation.round.max(0.0) as u32;
        let key = DecisionKey::of(&observation);
        loops.begin(round);
        if legal.is_empty() {
            return Err(MlpError::EmptyActions);
        }
        let in_greedy_guard = !past_prefix || (forked && burst_remaining == 0);
        if in_greedy_guard && watch.observe(&observation) {
            if let Some(index) = legal.iter().position(|action| action.as_str() == "advance") {
                let state = compute_state_features(&observation);
                let features = decision_features(&state, &observation, &legal)?;
                let token = legal[index].as_str().to_owned();
                loops.record(&key, &token);
                let step = sim.step(legal[index].clone());
                done = step.done;
                won = step.info.won;
                lost = step.info.lost;
                samples.push(StepSample {
                    features,
                    chosen: index,
                    chosen_token: token,
                    log_prob: 0.0,
                    value: 0.0,
                    episode_return: 0.0,
                    episode_decisions: 0,
                    round,
                    usable: false,
                    forced: true,
                    gae_advantage: None,
                });
                forced_advances += 1;
                watch.rearm();
                continue;
            }
        }
        let allowed = filter_allowed_actions(&legal, &loops, &key);
        if in_greedy_guard && allowed.len() < legal.len() {
            guard_steps += 1;
        }
        let state = compute_state_features(&observation);
        let features = decision_features(&state, &observation, &allowed)?;
        policy.logits_into(&features, &mut scratch)?;
        let logits = &scratch.logits;

        let probs_ref: &[f32] = if use_temp {
            let inv_temp = 1.0 / sample_temp;
            scaled_logits.clear();
            scaled_logits.extend(logits.iter().map(|&logit| logit * inv_temp));
            softmax_into(&scaled_logits, &mut sample_probs);
            &sample_probs
        } else {
            softmax_into(logits, &mut scratch.probabilities);
            &scratch.probabilities
        };

        let greedy_idx = argmax_with_priority(logits, &allowed);
        let index = if !past_prefix {
            greedy_idx
        } else if !forked {
            if allowed.len() >= 2 {
                forked = true;
                burst_remaining = BURST_STEPS.saturating_sub(1);
                fork_probs.clear();
                fork_probs.extend_from_slice(probs_ref);
                fork_probs[greedy_idx] = 0.0;
                let rem_sum: f32 = fork_probs.iter().sum();
                if rem_sum > 1e-12 {
                    let inv_s = 1.0 / rem_sum;
                    for p in &mut fork_probs {
                        *p *= inv_s;
                    }
                    sample_index(&fork_probs, rng.next_f64())
                } else {
                    let alt_pick =
                        (rng.next_u64() as usize) % (allowed.len() - 1);
                    if alt_pick < greedy_idx {
                        alt_pick
                    } else {
                        alt_pick + 1
                    }
                }
            } else {
                greedy_idx
            }
        } else if burst_remaining > 0 {
            burst_remaining -= 1;
            if burst_remaining == 0 {
                watch.rearm();
            }
            sample_index(probs_ref, rng.next_f64())
        } else {
            greedy_idx
        };
        let log_prob = log_prob_of(probs_ref, index);

        let value = policy.value(&features, &mut scratch)?;
        let token = allowed[index].as_str().to_owned();
        if loops.verdict(&key, &token) == Verdict::Reversal {
            reversal_blocks += 1;
        }
        loops.record(&key, &token);
        let step = sim.step(allowed[index].clone());
        done = step.done;
        won = step.info.won;
        lost = step.info.lost;
        samples.push(StepSample {
            features,
            chosen: index,
            chosen_token: token,
            log_prob,
            value,
            episode_return: 0.0,
            episode_decisions: 0,
            round,
            usable: false,
            forced: false,
            gae_advantage: None,
        });
    }

    let observation = sim.observe();
    let rounds = observation.round.max(0.0) as u32;
    let terminal_reward = terminal_reward_of(won, lost, rounds, observation.line_count);
    let usable = done && (won || lost);
    let decisions = samples.len() as u32;
    for sample in &mut samples {
        sample.episode_return = if sample.forced { 0.0 } else { terminal_reward };
        sample.usable = usable && !sample.forced;
        sample.episode_decisions = decisions;
    }
    Ok(EpisodeRun {
        steps: samples.len(),
        samples,
        won,
        lost,
        truncated: !done,
        rounds,
        line_count: observation.line_count,
        terminal_reward,
        forced_advances,
        guard_steps,
        reversal_blocks,
    })
}

/// Run the deterministic greedy trajectory (`argmax` over loop-filtered legal actions, matching
/// `eval-mlp` + [`LoopWatch`]) while recording `log_prob` under `softmax(logits / log_prob_temp)`
/// so PPO's `ratio = exp(new_lp - old_lp)` starts at exact `1.0` (`kl = 0.0`) when paired against
/// exploratory rollouts at `log_prob_temp`.
pub(crate) fn run_greedy_contrast_episode<S: Sim>(
    sim: &mut S,
    policy: &CpuPolicy,
    seed: u64,
    max_steps: usize,
    log_prob_temp: f32,
) -> Result<EpisodeRun, MlpError> {
    sim.reset(seed);
    let mut samples: Vec<StepSample> = Vec::new();
    let mut scratch = PolicyScratch::new();
    let mut scaled_logits: Vec<f32> = Vec::new();
    let mut sample_probs: Vec<f32> = Vec::new();
    let mut done = false;
    let mut won = false;
    let mut lost = false;
    let use_temp = (log_prob_temp - 1.0).abs() > f32::EPSILON;
    let mut watch = RepeatWatch::default();
    let mut forced_advances = 0usize;
    let mut loops: LoopWatch<DecisionKey> = LoopWatch::default();
    let mut guard_steps = 0usize;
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
        if watch.observe(&observation) {
            if let Some(index) = legal.iter().position(|action| action.as_str() == "advance") {
                let state = compute_state_features(&observation);
                let features = decision_features(&state, &observation, &legal)?;
                let token = legal[index].as_str().to_owned();
                loops.record(&key, &token);
                let step = sim.step(legal[index].clone());
                done = step.done;
                won = step.info.won;
                lost = step.info.lost;
                samples.push(StepSample {
                    features,
                    chosen: index,
                    chosen_token: token,
                    log_prob: 0.0,
                    value: 0.0,
                    episode_return: 0.0,
                    episode_decisions: 0,
                    round,
                    usable: false,
                    forced: true,
                    gae_advantage: None,
                });
                forced_advances += 1;
                watch.rearm();
                continue;
            }
        }
        let allowed = filter_allowed_actions(&legal, &loops, &key);
        if allowed.len() < legal.len() {
            guard_steps += 1;
        }
        let state = compute_state_features(&observation);
        let features = decision_features(&state, &observation, &allowed)?;
        policy.logits_into(&features, &mut scratch)?;
        let logits = &scratch.logits;
        let index = argmax_with_priority(logits, &allowed);
        let log_prob = if use_temp {
            let inv_temp = 1.0 / log_prob_temp;
            scaled_logits.clear();
            scaled_logits.extend(logits.iter().map(|&logit| logit * inv_temp));
            softmax_into(&scaled_logits, &mut sample_probs);
            log_prob_of(&sample_probs, index)
        } else {
            softmax_into(logits, &mut scratch.probabilities);
            log_prob_of(&scratch.probabilities, index)
        };
        let value = policy.value(&features, &mut scratch)?;
        let token = allowed[index].as_str().to_owned();
        if loops.verdict(&key, &token) == Verdict::Reversal {
            reversal_blocks += 1;
        }
        loops.record(&key, &token);
        let step = sim.step(allowed[index].clone());
        done = step.done;
        won = step.info.won;
        lost = step.info.lost;
        samples.push(StepSample {
            features,
            chosen: index,
            chosen_token: token,
            log_prob,
            value,
            episode_return: 0.0,
            episode_decisions: 0,
            round,
            usable: false,
            forced: false,
            gae_advantage: None,
        });
    }

    let observation = sim.observe();
    let rounds = observation.round.max(0.0) as u32;
    let terminal_reward = terminal_reward_of(won, lost, rounds, observation.line_count);
    let usable = done && (won || lost);
    let decisions = samples.len() as u32;
    for sample in &mut samples {
        sample.episode_return = if sample.forced { 0.0 } else { terminal_reward };
        sample.usable = usable && !sample.forced;
        sample.episode_decisions = decisions;
    }
    Ok(EpisodeRun {
        steps: samples.len(),
        samples,
        won,
        lost,
        truncated: !done,
        rounds,
        line_count: observation.line_count,
        terminal_reward,
        forced_advances,
        guard_steps,
        reversal_blocks,
    })
}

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
            return Err(MlpError::Config(
                "--best-every must be >= 1".to_owned(),
            ));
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

/// Score the greedy policy on the selection band: the same measurement `eval-mlp --selection argmax`
/// takes, on the seeds the band reserves for choosing between checkpoints.
fn score_selection<S, F>(
    params: &[ParamRow],
    selection: &SelectionSpec,
    max_steps: usize,
    pool: &rayon::ThreadPool,
    make: &F,
) -> Result<SelectionScore, MlpError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let seeds: Vec<u64> = (selection.seed_start..selection.seed_start + selection.episodes as u64)
        .collect();
    // Once, outside the fan-out: every rollout thread reads the same immutable policy instead of
    // each episode rebuilding it from the parameter slabs (`CpuPolicy` holds plain `Vec<f32>`, so
    // `&CpuPolicy` is `Sync`).
    let policy = CpuPolicy::from_params(params)?;
    let runs: Vec<EpisodeRun> = pool.install(|| {
        seeds
            .par_iter()
            .map(|seed| {
                let mut sim = make(*seed);
                run_episode(&mut sim, &policy, *seed, max_steps, Selection::Argmax, false)
            })
            .collect::<Result<Vec<_>, MlpError>>()
    })?;
    let episodes = runs.len();
    Ok(SelectionScore {
        episodes,
        clears: runs
            .iter()
            .filter(|run| run.won && run.line_count == 0.0)
            .count(),
        wins: runs.iter().filter(|run| run.won).count(),
        mean_rounds: if episodes == 0 {
            0.0
        } else {
            runs.iter().map(|run| f64::from(run.rounds)).sum::<f64>() / episodes as f64
        },
    })
}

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
        let score = score_selection(&params, selection, spec.max_steps, pool, &make)?;
        let report = PpoSelectionReport {
            update: 0,
            score: score.clone(),
            best: true,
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
    if config.rft_attempts == 0
        && init.is_some()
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
        let preseed_runs: Vec<EpisodeRun> = pool.install(|| {
            preseed_seeds
                .par_iter()
                .map(|seed| {
                    let mut sim = make(*seed);
                    let sample_seed = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x517c_c1b7_2722_0a95;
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
        for (seed, run) in preseed_seeds.iter().zip(preseed_runs.iter()) {
            elite_buffer.consider(*seed, run);
        }
    }

    for update in 0..spec.updates {
        // Timed per update and printed per update by the CLI, so a tee'd stdout is enough to split
        // rollout from backprop: the machine that runs this is a Windows box whose `Tee-Object`
        // keeps the lines but no wall clock around them.
        let started = Instant::now();
        let use_contrast = config.rft_attempts == 0 && config.contrast_attempts > 0;
        let use_grpo = config.rft_attempts == 0 && !use_contrast && config.grpo_group >= 2;
        let seeds: Vec<u64> = if use_grpo {
            let group = config.grpo_group;
            let num_seeds = (spec.episodes_per_update / group).max(1);
            let mut expanded = Vec::with_capacity(num_seeds * group);
            for offset in 0..num_seeds {
                let seed = spec.seeds[(update * num_seeds + offset) % spec.seeds.len()];
                for _ in 0..group {
                    expanded.push(seed);
                }
            }
            expanded
        } else {
            (0..spec.episodes_per_update)
                .map(|offset| {
                    spec.seeds[(update * spec.episodes_per_update + offset) % spec.seeds.len()]
                })
                .collect()
        };
        // Host weights once per update: the rollout threads share one flattened CPU copy of the
        // weights, so nothing tensor-shaped crosses a thread boundary and no episode rebuilds it.
        let params: Vec<ParamRow> = trainer.params();
        let policy = CpuPolicy::from_params(&params)?;
        let mut contrast_pairs: Vec<(EpisodeRun, Option<EpisodeRun>)> = Vec::new();
        let (runs, hard_rescues): (Vec<EpisodeRun>, Vec<bool>) = if use_contrast {
            contrast_pairs = pool.install(|| {
                seeds
                    .par_iter()
                    .map(|seed| {
                        let mut sim = make(*seed);
                        let greedy_run = run_greedy_contrast_episode(
                            &mut sim,
                            &policy,
                            *seed,
                            spec.max_steps,
                            config.sample_temp,
                        )?;
                        if !greedy_run.truncated
                            && greedy_run.won
                            && greedy_run.line_count == 0.0
                        {
                            return Ok((greedy_run, None));
                        }
                        let base_rng = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)
                            ^ ((update as u64)
                                .wrapping_add(1)
                                .wrapping_mul(0xbf58_476d_1ce4_e5b9));
                        let mut best_alt: Option<EpisodeRun> = None;
                        let g_steps = greedy_run.steps;
                        for attempt in 1..=config.contrast_attempts {
                            let mut sim = make(*seed);
                            let sample_seed = base_rng
                                ^ ((attempt as u64).wrapping_mul(0x94d0_49bb_1331_11eb));
                            let prefix_steps = match attempt {
                                1 => (g_steps * 86) / 100,
                                2 => (g_steps * 74) / 100,
                                3 => (g_steps * 62) / 100,
                                4 => (g_steps * 50) / 100,
                                5 => (g_steps * 38) / 100,
                                6 => (g_steps * 26) / 100,
                                7 => (g_steps * 15) / 100,
                                8 => (g_steps * 5) / 100,
                                _ => (g_steps * ((attempt * 13) % 85 + 5)) / 100,
                            };
                            let cand = run_prefix_fork_episode(
                                &mut sim,
                                &policy,
                                *seed,
                                sample_seed,
                                spec.max_steps,
                                config.sample_temp,
                                prefix_steps,
                            )?;
                            let cand_clears0 =
                                !cand.truncated && cand.won && cand.line_count == 0.0;
                            let better = match &best_alt {
                                None => true,
                                Some(cur) => {
                                    let cur_rank = (
                                        !cur.truncated && cur.won && cur.line_count == 0.0,
                                        !cur.truncated && cur.won,
                                        cur.rounds,
                                    );
                                    let cand_rank = (
                                        cand_clears0,
                                        !cand.truncated && cand.won,
                                        cand.rounds,
                                    );
                                    cand_rank > cur_rank
                                        || (cand_rank == cur_rank
                                            && cand.terminal_reward > cur.terminal_reward)
                                }
                            };
                            if better {
                                best_alt = Some(cand);
                            }
                            if cand_clears0 {
                                break;
                            }
                        }
                        Ok((greedy_run, best_alt))
                    })
                    .collect::<Result<Vec<_>, MlpError>>()
            })?;
            let summary_runs: Vec<EpisodeRun> = contrast_pairs
                .iter()
                .map(|(g, alt)| match alt {
                    Some(a) => {
                        let g_rank = (
                            !g.truncated && g.won && g.line_count == 0.0,
                            !g.truncated && g.won,
                            g.rounds,
                        );
                        let a_rank = (
                            !a.truncated && a.won && a.line_count == 0.0,
                            !a.truncated && a.won,
                            a.rounds,
                        );
                        if a_rank > g_rank
                            || (a_rank == g_rank && a.terminal_reward > g.terminal_reward)
                        {
                            a.clone()
                        } else {
                            g.clone()
                        }
                    }
                    None => g.clone(),
                })
                .collect();
            let flags = vec![false; summary_runs.len()];
            (summary_runs, flags)
        } else if config.rft_attempts > 0 {
            let pairs: Vec<(EpisodeRun, bool)> = pool.install(|| {
                seeds
                    .par_iter()
                    .map(|seed| {
                        let base_rng = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)
                            ^ ((update as u64)
                                .wrapping_add(1)
                                .wrapping_mul(0xbf58_476d_1ce4_e5b9));
                        let mut sim = make(*seed);
                        // Attempt 0: exact deterministic greedy check (`argmax` + LoopWatch).
                        let mut best_run = run_greedy_contrast_episode(
                            &mut sim,
                            &policy,
                            *seed,
                            spec.max_steps,
                            config.sample_temp,
                        )?;
                        let attempt0_clears0 =
                            best_run.won && best_run.line_count == 0.0 && !best_run.truncated;
                        if attempt0_clears0 {
                            return Ok((best_run, false));
                        }
                        // Hard seed: search multi-horizon prefix forks (`70%, 50%, 30%, 15%, 0%`)
                        // for a verified `unit-count-0` clear, stopping early on hit.
                        let g_steps = best_run.steps;
                        for attempt in 1..=config.rft_attempts {
                            let mut sim = make(*seed);
                            let sample_seed = base_rng
                                ^ ((attempt as u64).wrapping_mul(0x94d0_49bb_1331_11eb));
                            let prefix_steps = if config.rft_attempts >= 4 {
                                match attempt {
                                    1 => (g_steps * 70) / 100,
                                    2 => (g_steps * 50) / 100,
                                    3 => (g_steps * 30) / 100,
                                    4 => (g_steps * 15) / 100,
                                    _ => 0,
                                }
                            } else {
                                0
                            };
                            let candidate = run_prefix_fork_episode(
                                &mut sim,
                                &policy,
                                *seed,
                                sample_seed,
                                spec.max_steps,
                                config.sample_temp,
                                prefix_steps,
                            )?;
                            let cand_rank = (
                                !candidate.truncated && candidate.won && candidate.line_count == 0.0,
                                !candidate.truncated && candidate.won,
                                candidate.rounds,
                            );
                            let best_rank = (
                                !best_run.truncated && best_run.won && best_run.line_count == 0.0,
                                !best_run.truncated && best_run.won,
                                best_run.rounds,
                            );
                            if cand_rank > best_rank
                                || (cand_rank == best_rank
                                    && candidate.terminal_reward > best_run.terminal_reward)
                            {
                                best_run = candidate;
                            }
                            if !best_run.truncated && best_run.won && best_run.line_count == 0.0 {
                                return Ok((best_run, true));
                            }
                        }
                        Ok((best_run, false))
                    })
                    .collect::<Result<Vec<_>, MlpError>>()
            })?;
            pairs.into_iter().unzip()
        } else {
            let runs: Vec<EpisodeRun> = pool.install(|| {
                seeds
                    .par_iter()
                    .enumerate()
                    .map(|(slot, seed)| {
                        let mut sim = make(*seed);
                        if use_grpo && config.grpo_group >= 4 && slot % config.grpo_group == 0 {
                            return run_greedy_contrast_episode(
                                &mut sim,
                                &policy,
                                *seed,
                                spec.max_steps,
                                config.sample_temp,
                            );
                        }
                        let sample_seed = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)
                            ^ ((update as u64)
                                .wrapping_add(1)
                                .wrapping_mul(0xbf58_476d_1ce4_e5b9))
                            ^ ((slot as u64).wrapping_mul(0x94d0_49bb_1331_11eb));
                        run_episode_with_rng_seed(
                            &mut sim,
                            &policy,
                            *seed,
                            sample_seed,
                            spec.max_steps,
                            Selection::Sample,
                            true,
                            config.sample_temp,
                        )
                    })
                    .collect::<Result<Vec<_>, MlpError>>()
            })?;
            let flags = vec![false; runs.len()];
            (runs, flags)
        };
        let rollout_s = started.elapsed().as_secs_f64();
        let training_started = Instant::now();

        let mut usable: Vec<StepSample> = Vec::new();
        let mut decisions = 0usize;
        let mut return_sum = 0.0f64;
        if use_contrast {
            let eval_ret = |run: &EpisodeRun| -> Option<f64> {
                if !run.truncated {
                    Some(run.terminal_reward)
                } else if config.grade_truncated && !run.samples.is_empty() {
                    Some(defeat_reward(run.rounds))
                } else {
                    None
                }
            };
            for (greedy_run, alt_opt) in &contrast_pairs {
                decisions += greedy_run.steps;
                if let Some(alt) = alt_opt {
                    decisions += alt.steps;
                }
                let r_greedy_opt = eval_ret(greedy_run);
                let r_alt_opt = alt_opt.as_ref().and_then(eval_ret);
                let best_ret_for_seed = match (r_greedy_opt, r_alt_opt) {
                    (Some(rg), Some(ra)) => rg.max(ra),
                    (Some(rg), None) => rg,
                    (None, Some(ra)) => ra,
                    (None, None) => 0.0,
                };
                return_sum += best_ret_for_seed;

                let mut paired = false;
                if let (Some(alt), Some(rg), Some(ra)) = (alt_opt, r_greedy_opt, r_alt_opt) {
                    if ra - rg >= MIN_CONTRAST_SPREAD {
                        let k_fork_raw = greedy_run
                            .samples
                            .iter()
                            .zip(alt.samples.iter())
                            .take_while(|(gs, as_)| gs.chosen_token == as_.chosen_token)
                            .count();
                        if k_fork_raw < greedy_run.samples.len() && k_fork_raw < alt.samples.len() {
                            let w_pair = if !alt.truncated && alt.won && alt.line_count == 0.0 {
                                1.0f32
                            } else if !alt.truncated && alt.won {
                                0.65f32
                            } else {
                                0.30f32
                            };
                            if !alt.samples[k_fork_raw].forced {
                                let mut a_head = alt.samples[k_fork_raw].clone();
                                a_head.episode_return = ra;
                                a_head.usable = true;
                                a_head.episode_decisions = 1;
                                a_head.gae_advantage = Some(w_pair);
                                usable.push(a_head);
                            }
                            if !greedy_run.samples[k_fork_raw].forced {
                                let mut g_head = greedy_run.samples[k_fork_raw].clone();
                                g_head.episode_return = rg;
                                g_head.usable = true;
                                g_head.episode_decisions = 1;
                                g_head.gae_advantage = Some(-w_pair);
                                usable.push(g_head);
                            }
                            paired = true;
                        }
                    }
                }
                if !paired {
                    if let Some(rg) = r_greedy_opt {
                        let already_c0 = !greedy_run.truncated
                            && greedy_run.won
                            && greedy_run.line_count == 0.0;
                        if already_c0 {
                            for sample_ref in &greedy_run.samples {
                                if !sample_ref.forced && sample_ref.log_prob < -0.30 {
                                    let mut s = sample_ref.clone();
                                    s.episode_return = rg;
                                    s.usable = true;
                                    s.episode_decisions = 4;
                                    s.gae_advantage = Some(0.10f32);
                                    usable.push(s);
                                }
                            }
                        }
                    }
                }
            }
        } else if use_grpo {
            let group = config.grpo_group;
            for chunk in runs.chunks(group) {
                let group_has_win =
                    config.flat_defeat_on_win && chunk.iter().any(|r| !r.truncated && r.won);
                let mut scores: Vec<Option<f64>> = Vec::with_capacity(chunk.len());
                for run in chunk {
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
                let var = valid
                    .iter()
                    .map(|r| (r - mean) * (r - mean))
                    .sum::<f64>()
                    / valid.len() as f64;
                let std = var.sqrt().max(0.1);
                for (run, score) in chunk.iter().zip(scores.iter()) {
                    let Some(r) = score else {
                        continue;
                    };
                    let adv = ((*r - mean) / std) as f32;
                    let mut ep_samples: Vec<StepSample> = run
                        .samples
                        .iter()
                        .filter(|sample| !sample.forced)
                        .cloned()
                        .collect();
                    if ep_samples.is_empty() {
                        continue;
                    }
                    let ep_decisions = ep_samples.len() as u32;
                    for sample in &mut ep_samples {
                        sample.episode_return = *r;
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
            for run in &runs {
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
                    .iter()
                    .filter(|sample| !sample.forced)
                    .cloned()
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
        let usable_decisions = usable.len();
        // How this update's advantage is centred and scaled, measured once over the episodes it
        // trains on. See [`AdvantageNormalisation`]: an advantage that carries the batch's own
        // offset ("most of what I did lost") is not a comparison between actions, and an update
        // built on one pushes every sampled action down.
        let normalisation = AdvantageNormalisation::of(&usable);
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
        if config.rft_attempts == 0 && !usable.is_empty() {
            let (gpu_resident, sample_advantages) = match &mut trainer {
                TrainerEngine::Gpu(gpu) => {
                    let advs: Vec<f32> = usable
                        .iter()
                        .map(|sample| {
                            if use_grpo || use_contrast {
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
            };
            // `target_kl` is the only bound on this update that reads what the update did rather
            // than what it was told: once the mean KL from the behaviour policy passes the valve,
            // the remaining epochs and minibatches are skipped and the weights stand.
            'update: for epoch in 0..config.epochs {
                epochs_run += 1;
                let mut order: Vec<usize> = (0..usable.len()).collect();
                shuffle_permutation(&mut order, &mut shuffle);
                // The shuffle decides what each minibatch is made of; the sort decides how much
                // padding it pays for it. Both are needed: without the shuffle the same samples
                // would meet in every epoch, without the sort a batch pads every decision to the
                // widest legal set among them (`batch::minibatch_chunks`).
                let chunks = minibatch_chunks(
                    &mut order,
                    config.minibatch,
                    |index| usable[index].features.len(),
                    &mut shuffle,
                );
                match &mut trainer {
                    TrainerEngine::Gpu(gpu) => {
                        let (step_metrics, p_slots, r_rows, stopped) = if gpu_resident {
                            gpu.run_ppo_resident_epoch(
                                &order,
                                &chunks,
                                &sample_advantages,
                                config,
                                kl_total,
                                optimizer_steps,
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
                                config,
                                kl_total,
                                optimizer_steps,
                                pool,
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
                            real_rows +=
                                batch.iter().map(|sample| sample.features.len()).sum::<usize>();
                            adv_buf.clear();
                            for sample in &batch {
                                adv_buf.push(if use_grpo || use_contrast {
                                    sample.advantage()
                                } else {
                                    normalisation.apply(sample.advantage())
                                });
                            }
                            let metrics =
                                pool.install(|| host.step_ppo(&batch, &adv_buf, config))?;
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

        let episodes = runs.len();
        let mean_return = if episodes == 0 {
            0.0
        } else {
            return_sum / episodes as f64
        };
        // Admit completed elite episodes into the replay buffer (both PPO+SIL and RFT modes).
        for (seed, run) in seeds.iter().zip(&runs) {
            elite_buffer.consider(*seed, run);
        }
        let mut sil_episodes = 0usize;
        let mut sil_loss = 0.0f64;
        if config.rft_attempts > 0 {
            // Hard-Seed Best-of-N Expert Iteration (RFT): distill verified unit-count-0 clears
            // (with 2x emphasis on rescued hard seeds where greedy failed) plus elite-buffer clears
            // via supervised cross-entropy without negative-advantage PPO noise.
            let mut rft_samples: Vec<&StepSample> = Vec::new();
            let mut batch_seeds = std::collections::BTreeSet::new();
            let mut batch_rft_eps = 0usize;
            for ((seed, run), &rescued) in seeds.iter().zip(&runs).zip(&hard_rescues) {
                if !run.truncated && run.won && run.line_count == 0.0 {
                    batch_seeds.insert(*seed);
                    batch_rft_eps += 1;
                    let copies = if rescued { 2 } else { 1 };
                    for _ in 0..copies {
                        rft_samples.extend(
                            run.samples
                                .iter()
                                .filter(|sample| !sample.forced && sample.usable),
                        );
                    }
                }
            }
            for ep in elite_buffer.all() {
                if ep.clears_unit_zero && !batch_seeds.contains(&ep.seed) {
                    batch_rft_eps += 1;
                    rft_samples.extend(ep.samples.iter());
                }
            }
            // Fallback on harder difficulties before the first unit-count-0 clear: distill wins,
            // or the top-half deepest surviving non-truncated runs in this batch.
            if rft_samples.is_empty() {
                for run in &runs {
                    if !run.truncated && run.won {
                        batch_rft_eps += 1;
                        rft_samples.extend(
                            run.samples
                                .iter()
                                .filter(|sample| !sample.forced && sample.usable),
                        );
                    }
                }
            }
            if rft_samples.is_empty() {
                let mut ranked: Vec<&EpisodeRun> =
                    runs.iter().filter(|run| !run.truncated).collect();
                ranked.sort_by(|a, b| {
                    b.rounds
                        .cmp(&a.rounds)
                        .then_with(|| b.terminal_reward.total_cmp(&a.terminal_reward))
                });
                let keep = (ranked.len() / 2).max(1);
                for run in ranked.into_iter().take(keep) {
                    batch_rft_eps += 1;
                    rft_samples.extend(
                        run.samples
                            .iter()
                            .filter(|sample| !sample.forced && sample.usable),
                    );
                }
            }
            sil_episodes = batch_rft_eps;
            if !rft_samples.is_empty() {
                let mut sil_loss_sum = 0.0f64;
                let mut sil_steps_run = 0usize;
                for _epoch in 0..config.epochs.max(1) {
                    epochs_run += 1;
                    let mut order: Vec<usize> = (0..rft_samples.len()).collect();
                    shuffle_permutation(&mut order, &mut shuffle);
                    let chunks = minibatch_chunks(
                        &mut order,
                        config.minibatch,
                        |index| rft_samples[index].features.len(),
                        &mut shuffle,
                    );
                    let step_cap = if config.sil_steps > 0 {
                        config.sil_steps
                    } else {
                        usize::MAX
                    };
                    for range in chunks.into_iter().take(step_cap) {
                        let batch: Vec<&StepSample> = order[range]
                            .iter()
                            .map(|index| rft_samples[*index])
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
                        let loss = pool.install(|| {
                            let l = trainer.step_bc_hard(&batch, config.learning_rate)?;
                            trainer.clamp_qout_norm(config.max_qout_norm);
                            Ok::<f64, MlpError>(l)
                        })?;
                        sil_loss_sum += loss;
                        sil_steps_run += 1;
                        optimizer_steps += 1;
                    }
                }
                if sil_steps_run > 0 {
                    sil_loss = sil_loss_sum / sil_steps_run as f64;
                }
            }
        } else if config.sil_top_k > 0 && config.sil_steps > 0 && config.sil_lr_scale > 0.0 {
            let sil_threshold = if elite_buffer.has_clear_zero() {
                mean_return.max(LEAKY_WIN_REWARD)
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
                let min_adv = if elite_buffer.has_win() { 0.0f32 } else { 0.05f32 };
                let mut sil_loss_sum = 0.0f64;
                let mut sil_steps_run = 0usize;
                for range in chunks.into_iter().take(config.sil_steps) {
                    let batch: Vec<&StepSample> = order[range]
                        .iter()
                        .map(|index| elite_samples[*index])
                        .collect();
                    let loss = pool.install(|| {
                        let l = trainer.step_sil(
                            &batch,
                            sil_lr,
                            config.sample_temp,
                            config.value_coef * 0.5,
                            min_adv,
                            config.max_qout_norm,
                        )?;
                        trainer.clamp_qout_range(config.min_qout_norm, config.max_qout_norm);
                        Ok::<f64, MlpError>(l)
                    })?;
                    sil_loss_sum += loss;
                    sil_steps_run += 1;
                }
                if sil_steps_run > 0 {
                    sil_loss = sil_loss_sum / sil_steps_run as f64;
                }
            }
        }
        let train_s = training_started.elapsed().as_secs_f64();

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
            one_outcome: if use_grpo || use_contrast {
                usable.iter().all(|s| s.advantage() == 0.0)
            } else {
                !normalisation.has_contrast()
            },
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
            forced_advances: runs.iter().map(|run| run.forced_advances).sum(),
            reversal_blocks: runs.iter().map(|run| run.reversal_blocks).sum(),
            sil_episodes,
            sil_loss,
        });
        // The update's line, now, not at the end of the run: a 40-update job on the 3080 Ti prints
        // one line every few minutes, and a plot of `wins`/`kl` while it runs is the only way to see
        // a divergence before hour four.
        if let Some(report) = updates.last() {
            hooks.update(report);
        }
        if let Some(selection) = &spec.selection {
            // Every `every`-th update, and always the last one: a run has to score the weights it
            // would emit, or "the best" is only the best of the ones it happened to look at.
            let due = (update + 1) % selection.every == 0 || update + 1 == spec.updates;
            if due {
                let scored = update + 1;
                let score = score_selection(
                    &current_params,
                    selection,
                    spec.max_steps,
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
                    // Catastrophic-only rollback: never reset weights or Adam momentum on minor
                    // 20-seed binomial selection noise or early low-clear incumbents (`< 6/20`,
                    // where e.g. `2 -> 0` is normal binomial variance); once a solid incumbent
                    // (`>= 6` clears) is saved, roll back only on a genuine collapse (>50% clear
                    // drop) while keeping the enriched `elite_buffer` (`SIL`).
                    if let Some(incumbent) = &best {
                        if incumbent.score.is_catastrophic_drop_to(&score) {
                            trainer =
                                TrainerEngine::from_params(&incumbent.checkpoint.params, use_gpu)?;
                        }
                    }
                }
            }
        }
    }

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

/// The weights that took `score`, with the provenance that says which update they are and what band
/// they were measured on.
///
/// The file a run's best becomes has to read on its own: `updates` still describes the whole run, so
/// "update 5 of a 20-update run, measured on seeds 4000..4019" is what its provenance says.
fn best_checkpoint(
    update: usize,
    score: &SelectionScore,
    params: Vec<ParamRow>,
    base: &TrainProvenance,
    selection: &SelectionSpec,
) -> BestSelection {
    let mut provenance = base.clone();
    provenance.best_update = Some(update);
    provenance.best_selection = Some(SelectionRecord {
        seed_start: selection.seed_start,
        episodes: score.episodes,
        clears: score.clears,
        wins: score.wins,
        mean_rounds: score.mean_rounds,
    });
    BestSelection {
        update,
        score: score.clone(),
        checkpoint: Checkpoint::new(params, provenance),
    }
}

fn shuffle_permutation(order: &mut [usize], rng: &mut Lcg) {
    for index in (1..order.len()).rev() {
        let pick = (rng.next_u64() % (index as u64 + 1)) as usize;
        order.swap(index, pick);
    }
}

/// How far apart two defeats must be before the batch may compare them, in rounds.
///
/// [`DEFEAT_ROUND_BONUS`] pays a defeat by its depth, so two defeats of different depth now carry
/// different returns and a batch of nothing but defeats can hold a comparison. What it must not hold
/// is a comparison between two runs that are the same run to within the map's own noise: a 40-round
/// defeat and a 42-round defeat are two draws from one distribution, and `(A - mean) / deviation`
/// would turn that two-round difference into a full-scale advantage - the same failure the
/// two-outcome gate fixed, one level down. Ten rounds is a tenth of the map's 66 and six or seven
/// minutes of play on the easy lane (rounds run 35-40 s), so the gate lets through "survived to
/// round 55" against "died at round 15" and refuses "38 against 35".
pub(crate) const MIN_CONTRAST_ROUNDS: f64 = 10.0;

/// [`MIN_CONTRAST_ROUNDS`] in the units the returns are in.
pub(crate) const MIN_CONTRAST_SPREAD: f64 = DEFEAT_ROUND_BONUS * MIN_CONTRAST_ROUNDS / FINAL_ROUND;

/// How one update turns its batch's `A = R - V` into a comparison between its actions.
///
/// The update acts on `(A - mean) / deviation` rather than on `A`, so what reaches the policy is which
/// of its actions did better than the others in this batch and not how the batch as a whole did. The
/// mean and the deviation are taken over the update's *episodes*; a batch whose episodes all ended
/// the same way is refused outright ([`Self::has_contrast`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AdvantageNormalisation {
    mean: f32,
    deviation: f32,
    /// False when the update's episodes hold no outcome difference worth comparing: every episode
    /// ended the same way, or the defeats it holds are all within [`MIN_CONTRAST_ROUNDS`] of each
    /// other. The batch then holds one bit of information repeated, and there is no comparison
    /// between its actions to learn from.
    contrast: bool,
}

/// Below this the batch's advantages have no spread at all, so the scaling above is undefined.
///
/// The one-outcome case is decided by the outcomes themselves, not by this: a value head that varies
/// by state gives an all-loss batch a spread too.
pub(crate) const MIN_ADVANTAGE_DEVIATION: f32 = 1.0e-6;

impl AdvantageNormalisation {
    /// Measure one update's advantages. Mean and deviation are taken over the update's *episodes*,
    /// not over its decisions: at `γ = 1` every decision of an episode carries that episode's
    /// outcome, so a decision-weighted moment would count a 6,000-decision loss eight times a
    /// 749-decision win — the same length bias [`crate::batch::Payload::weights`] removes from the
    /// loss itself. `1 / T_episode` is exactly the weight that makes each episode count once.
    fn of(samples: &[StepSample]) -> Self {
        let mut weight_total = 0.0f64;
        let mut weighted = 0.0f64;
        for sample in samples {
            let weight = f64::from(episode_weight(sample));
            weight_total += weight;
            weighted += weight * f64::from(sample.advantage());
        }
        if weight_total <= 0.0 {
            return Self {
                mean: 0.0,
                deviation: 0.0,
                contrast: false,
            };
        }
        // One outcome in the batch is one bit repeated: `R - mean(R)` is exactly zero for every
        // episode, whatever the value head says about their states. The spread below would still be
        // positive — a value head that varies by state always gives it one — and normalising by it
        // would turn the head's own noise into a direction to move the policy.
        //
        // Two defeats now differ by their depth (`defeat_reward`), so a batch of losses can carry a
        // comparison the batch of `-1`s never could. It counts only once the depth difference is
        // worth learning from (`MIN_CONTRAST_ROUNDS`): a spread of one or two rounds is the map's own
        // variance and normalising it would be the same noise, at full scale.
        let (low, high) = samples.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), sample| {
            (low.min(sample.episode_return), high.max(sample.episode_return))
        });
        let mean = weighted / weight_total;
        let mut variance = 0.0f64;
        for sample in samples {
            let weight = f64::from(episode_weight(sample));
            let delta = f64::from(sample.advantage()) - mean;
            variance += weight * delta * delta;
        }
        Self {
            mean: mean as f32,
            deviation: (variance / weight_total).sqrt() as f32,
            contrast: high - low >= MIN_CONTRAST_SPREAD,
        }
    }

    /// True when the update's episodes hold a comparison worth acting on: two different map
    /// outcomes, or two defeats at least [`MIN_CONTRAST_ROUNDS`] apart.
    fn has_contrast(&self) -> bool {
        self.contrast
    }

    /// `(A - mean) / deviation`: the same advantage, as a comparison between the batch's actions.
    ///
    /// A batch whose episodes all ended the same way normalises to `0.0` — no comparison, no
    /// update — which is the honest answer: `A = R - mean(R)` is exactly zero for every episode when
    /// every `R` is equal, and `or-ordr-learn`'s mean baseline is the same statement. Measured on the
    /// easy/off lane, that is the difference between an update that moved 57,287 of 283,906 weights on
    /// a batch of five defeats and no win, and one that moved none of the policy's 141,953. Defeats
    /// pay by depth ([`defeat_reward`]), so a batch of five defeats *does* compare its episodes now -
    /// but only when they are at least [`MIN_CONTRAST_ROUNDS`] apart.
    fn apply(&self, advantage: f32) -> f32 {
        if !self.contrast || self.deviation <= MIN_ADVANTAGE_DEVIATION {
            return 0.0;
        }
        (advantage - self.mean) / self.deviation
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
#[cfg(test)]
pub(crate) struct BatchTensors<B: Backend> {
    log_probs: Tensor<B, 2>,
    values: Tensor<B, 1>,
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
fn mean_of(values: &[f32]) -> f64 {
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

    fn run(spec: &MlpTrainSpec, config: &PpoConfig) -> TrainOutcome {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        train_ppo(
            spec,
            config,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            &mut TrainHooks::default(),
            |_seed| ToggleSim { decided: false },
        )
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
        assert_eq!(run.samples[0].features.len(), 2);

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
            selection: None,
        };
        let config = PpoConfig {
            minibatch: 2,
            epochs: 2,
            ..PpoConfig::default()
        };
        let outcome = run(&spec, &config);
        let (checkpoint, report) = (&outcome.final_checkpoint, &outcome.report);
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
            selection: None,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let outcome = train_ppo(
            &spec,
            &PpoConfig::default(),
            &pool,
            &ResolvedDevice::Cpu,
            Some(&clone),
            &mut TrainHooks::default(),
            |_seed| ToggleSim { decided: false },
        )
        .expect("train");
        let checkpoint = &outcome.final_checkpoint;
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
            selection: None,
        };
        let outcome = run(&spec, &PpoConfig::default());
        let checkpoint = &outcome.final_checkpoint;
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
            selection: None,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let outcome = train_ppo(
            &spec,
            &PpoConfig::default(),
            &pool,
            &ResolvedDevice::Cpu,
            None,
            &mut TrainHooks::default(),
            |_seed| Loser,
        )
        .expect("train");
        let report = &outcome.report;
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
        assert_eq!(params.len(), 20);
        assert_eq!(policy.logits_of_rows(&rows).expect("logits").len(), 3);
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
            // When `drift` is true, offer a state-moving action (`buy_supply`) instead of `noop`,
            // because `noop` is capped per round independent of `DecisionKey`.
            let non_advance = if self.drift { "buy_supply" } else { "noop" };
            vec![ActionId::from(non_advance), ActionId::from("advance")]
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
        let noop = or_ordr_learn::feature_vector_with_state(&state, &observation, &ActionId::from("noop"));
        let advance =
            or_ordr_learn::feature_vector_with_state(&state, &observation, &ActionId::from("advance"));
        let slot = (0..or_ordr_learn::FEATURE_WIDTH)
            .find(|slot| advance[*slot] != 0.0 && noop[*slot] == 0.0)
            .expect("a feature slot only the advance row sets");
        let mut rows = CpuPolicy::fresh().expect("policy").params();
        for row in &mut rows {
            let fill = if row.name.ends_with(".gamma") { 1.0 } else { 0.0 };
            for value in &mut row.values {
                *value = fill;
            }
        }
        // `q1.weight` is `[FEATURE_WIDTH, 512]`: row-major, input-major.
        let q1 = rows
            .iter_mut()
            .find(|row| row.name == "q1.weight")
            .expect("q1.weight");
        let hidden = q1.shape[1];
        q1.values[slot * hidden] = 1.0;
        // `q2.weight` is `[512, 256]`: unit 0 of the first layer reaches unit 0 of the second.
        rows.iter_mut()
            .find(|row| row.name == "q2.weight")
            .expect("q2.weight")
            .values[0] = 1.0;
        // `q_out.weight` is `[256, 1]`: the negated read is the logit.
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
            selection: None,
        };
        let report = run(&spec, &PpoConfig::default()).report;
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

    /// The step size is a measurement, not a taste: run #44296388841 moved `|θ|` by 13% in 20 updates
    /// at `3e-4` and took the greedy read from 6/20 clears to 1/20, so the lane's default is a
    /// decade below it and the KL valve is on. A future change to either has to say so here.
    #[test]
    fn the_default_step_is_the_one_the_measured_run_asked_for() {
        let config = PpoConfig::default();
        assert_eq!(config.learning_rate, 1.0e-4);
        assert_eq!(config.target_kl, Some(DEFAULT_TARGET_KL));
        assert_eq!(config.clip, 0.2, "PPO's clip range is unchanged");
    }

    /// Clears first, then wins, then rounds — and a tie is not an improvement, which is what makes
    /// the starting point win every tie.
    #[test]
    fn a_selection_score_orders_by_clears_then_wins_then_rounds() {
        let score = |clears, wins, mean_rounds| SelectionScore {
            episodes: 20,
            clears,
            wins,
            mean_rounds,
        };
        assert!(score(6, 8, 20.0).better_than(&score(5, 19, 60.0)));
        assert!(score(6, 9, 20.0).better_than(&score(6, 8, 60.0)));
        assert!(score(6, 8, 30.0).better_than(&score(6, 8, 29.9)));
        assert!(!score(6, 8, 30.0).better_than(&score(6, 8, 30.0)), "a tie is not an improvement");
        assert!(!score(6, 8, 30.0).better_than(&score(6, 9, 10.0)));
    }

    /// The starting point is scored before the first update, every `every`-th update after it, and
    /// always the last one: a run has to score the weights it would emit.
    ///
    /// Which of those updates wins is deliberately *not* asserted here. The network this test trains
    /// is randomly initialised, and on a bandit this small (`max_steps` 4, two selection seeds) a
    /// fresh init sometimes reads a later update as better than the start, so `Some(0)` was a coin
    /// flip that failed on the Windows runner (#44331516763). The tie rule that keeps the start is
    /// covered deterministically by `a_run_that_never_improves_keeps_its_starting_weights_as_the_best`;
    /// what belongs to this test is the schedule and the reporting that follows from it.
    #[test]
    fn the_selection_band_is_scored_at_the_start_and_on_the_updates_it_is_due() {
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000, 2001],
            episodes_per_update: 1,
            updates: 3,
            max_steps: 4,
            diagnostic_only: false,
            selection: Some(SelectionSpec {
                seed_start: 4000,
                episodes: 2,
                every: 2,
            }),
        };
        let outcome = run(&spec, &PpoConfig::default());
        let scored: Vec<usize> = outcome
            .report
            .selections
            .iter()
            .map(|score| score.update)
            .collect();
        assert_eq!(scored, vec![0, 2, 3], "start, every 2nd, and the last update");
        assert!(outcome.report.selections[0].best, "the start is a candidate");
        assert_eq!(
            outcome.report.selections[0].score.episodes, 2,
            "two selection seeds, not the train seeds"
        );
        // The run reports the update that scored best, that update is one it actually scored, and
        // nothing it scored beats it — the ordering the checkpoint is chosen by.
        let best_update = outcome
            .report
            .best_update
            .expect("a scored run reports its best update");
        assert!(
            scored.contains(&best_update),
            "the best is one of the scored updates: {best_update} not in {scored:?}"
        );
        let best_score = &outcome
            .report
            .selections
            .iter()
            .find(|score| score.update == best_update)
            .expect("the best update was scored")
            .score;
        for selection in &outcome.report.selections {
            assert!(
                !selection.score.better_than(best_score),
                "nothing the run scored beats the best it reports: {selection:?}"
            );
        }
        let best = outcome.best.expect("a scored run reports its best");
        assert_eq!(best.update, best_update, "the emitted weights are the best score's");
        assert_eq!(best.checkpoint.provenance.best_update, Some(best_update));
        let record = best
            .checkpoint
            .provenance
            .best_selection
            .expect("the best file names the band it was measured on");
        assert_eq!(record.seed_start, 4000);
        assert_eq!(record.episodes, 2);
    }

    /// Run #44296388841 lost a policy that cleared 6/20 by overwriting it with a worse last update.
    /// A run that improves nothing must therefore emit exactly the weights it was handed, and the
    /// file has to say which update that is.
    #[test]
    fn a_run_that_never_improves_keeps_its_starting_weights_as_the_best() {
        let mut initial = Checkpoint::new(
            CpuPolicy::fresh().expect("policy").params(),
            TrainProvenance::now("init"),
        );
        initial.provenance.mode = "off".to_owned();
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000],
            episodes_per_update: 1,
            updates: 2,
            max_steps: 4,
            diagnostic_only: false,
            selection: Some(SelectionSpec {
                seed_start: 4000,
                episodes: 2,
                every: 1,
            }),
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        // Every episode loses on this bandit, so every score ties at 0 clears and 0 wins. A loss is
        // not a map outcome a policy can be selected on, which is exactly the tie this test needs.
        struct AlwaysLoses;
        impl Sim for AlwaysLoses {
            fn observe(&mut self) -> Observation {
                Observation::default()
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
        let outcome = train_ppo(
            &spec,
            &PpoConfig::default(),
            &pool,
            &ResolvedDevice::Cpu,
            Some(&initial),
            &mut TrainHooks::default(),
            |_seed| AlwaysLoses,
        )
        .expect("train");
        let best = outcome.best.expect("a scored run reports its best");
        assert_eq!(best.update, 0, "a tie keeps the earlier checkpoint");
        assert_eq!(best.score.clears, 0);
        assert_eq!(best.checkpoint.params, initial.params, "the start, weight for weight");
        assert_ne!(
            outcome.final_checkpoint.params, initial.params,
            "the last update did move; it simply scored no better"
        );
        assert_eq!(outcome.report.best_update, Some(0));
    }

    /// The KL valve is the second half of the step-size bound: an update that has already moved the
    /// policy past `1.5 × target_kl` does not go on spending epochs on the same batch.
    #[test]
    fn the_kl_valve_stops_an_update_after_the_minibatch_that_passed_it() {
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000, 2001, 2002, 2003],
            episodes_per_update: 4,
            updates: 1,
            max_steps: 4,
            diagnostic_only: false,
            selection: None,
        };
        let config = PpoConfig {
            learning_rate: 0.5,
            clip: 0.2,
            epochs: 4,
            minibatch: 1,
            value_coef: 0.5,
            entropy_coef: 0.0,
            seed: 7,
            target_kl: Some(1.0e-6),
            ..PpoConfig::default()
        };
        let outcome = run(&spec, &config);
        let update = &outcome.report.updates[0];
        assert!(update.early_stop, "a valve this small has to trip: {update:?}");
        assert!(
            (1..=4).contains(&update.optimizer_steps),
            "it stops inside the first epoch's four minibatches: {update:?}"
        );
        assert_eq!(update.epochs_run, 1);
        assert!(update.mean_kl > 1.5e-6, "{update:?}");
        assert!(update.params_l2.is_finite());

        // Without the valve the same batch spends every epoch it was given.
        let unvalved = PpoConfig {
            target_kl: None,
            ..config
        };
        let outcome = run(&spec, &unvalved);
        let update = &outcome.report.updates[0];
        assert!(!update.early_stop);
        assert_eq!(update.epochs_run, 4);
        assert_eq!(update.optimizer_steps, 16, "4 usable decisions x 4 epochs");
    }

    /// A new best has to reach the caller *when it happens*, not when the run ends: a 240-minute cap
    /// kills the process, and a file written after the last update is a file that never exists.
    ///
    /// The bandit's score is a coin flip, so which updates improve is not asserted here — what is
    /// asserted is the contract: every score the run marked `best` is handed over, in order, and the
    /// first one is the run's starting point at the weights it was handed.
    #[test]
    fn a_new_best_is_handed_over_as_it_arrives() {
        let initial = Checkpoint::new(
            CpuPolicy::fresh().expect("policy").params(),
            TrainProvenance::now("init"),
        );
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000, 2001],
            episodes_per_update: 1,
            updates: 3,
            max_steps: 4,
            diagnostic_only: false,
            selection: Some(SelectionSpec {
                seed_start: 4000,
                episodes: 2,
                every: 1,
            }),
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let mut handed: Vec<(usize, usize, Vec<ParamRow>)> = Vec::new();
        let mut record = |best: &BestSelection| {
            handed.push((best.update, best.score.clears, best.checkpoint.params.clone()));
        };
        let mut hooks = TrainHooks {
            on_update: None,
            on_selection: None,
            on_best: Some(&mut record),
        };
        let outcome = train_ppo(
            &spec,
            &PpoConfig::default(),
            &pool,
            &ResolvedDevice::Cpu,
            Some(&initial),
            &mut hooks,
            |_seed| ToggleSim { decided: false },
        )
        .expect("train");
        drop(hooks);

        let marked: Vec<usize> = outcome
            .report
            .selections
            .iter()
            .filter(|score| score.best)
            .map(|score| score.update)
            .collect();
        let seen: Vec<usize> = handed.iter().map(|(update, _, _)| *update).collect();
        assert_eq!(
            seen, marked,
            "every score marked best is handed over, in the order it was scored"
        );
        assert_eq!(seen.first().copied(), Some(0), "the starting point comes first");
        assert_eq!(
            handed[0].2, initial.params,
            "and it is the weights the run was handed, weight for weight"
        );
        assert_eq!(
            handed.last().map(|(update, _, _)| *update),
            outcome.report.best_update,
            "the last thing handed over is the best the run reports"
        );
        // The file the caller writes carries the same answer as the file the run returns, which is
        // what makes an interrupted run's best readable: same update, same score, same band.
        let best = outcome.best.expect("a scored run reports its best");
        let record = best
            .checkpoint
            .provenance
            .best_selection
            .expect("the best file names its band");
        assert_eq!(best.checkpoint.provenance.best_update, Some(best.update));
        assert_eq!(record.seed_start, 4000);
        assert_eq!(record.episodes, 2);
    }

    /// The run's progress is reported update by update, in the order the run makes it, so a tee'd
    /// log holds the history of a job that never reaches its last update.
    #[test]
    fn every_update_and_score_is_reported_once_in_order() {
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000, 2001],
            episodes_per_update: 1,
            updates: 3,
            max_steps: 4,
            diagnostic_only: false,
            selection: Some(SelectionSpec {
                seed_start: 4000,
                episodes: 1,
                every: 2,
            }),
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let mut reported_updates: Vec<usize> = Vec::new();
        let mut reported_scores: Vec<usize> = Vec::new();
        let mut on_update = |report: &PpoUpdateReport| reported_updates.push(report.update);
        let mut on_selection = |report: &PpoSelectionReport| reported_scores.push(report.update);
        let mut hooks = TrainHooks {
            on_update: Some(&mut on_update),
            on_selection: Some(&mut on_selection),
            on_best: None,
        };
        let outcome = train_ppo(
            &spec,
            &PpoConfig::default(),
            &pool,
            &ResolvedDevice::Cpu,
            None,
            &mut hooks,
            |_seed| ToggleSim { decided: false },
        )
        .expect("train");
        drop(hooks);
        assert_eq!(reported_updates, vec![1, 2, 3], "one line per update, in order");
        assert_eq!(
            reported_scores,
            outcome
                .report
                .selections
                .iter()
                .map(|score| score.update)
                .collect::<Vec<_>>(),
            "every score, including the starting point, as it is measured"
        );
    }

    /// The padding a minibatch carries is reported, because it is the only place the bucketing shows:
    /// the padded rows are masked out of the loss, so the work they cost is invisible in every other
    /// number. One decision per batch pads nothing by construction, which pins the metric.
    #[test]
    fn the_update_reports_the_padding_its_minibatches_carried() {
        /// Legal sets of 2, 22, 42, 62 and 82 actions, a twelve-step episode: the spread a random
        /// minibatch would pad every decision to.
        struct VariedSim {
            step: usize,
        }
        impl Sim for VariedSim {
            fn observe(&mut self) -> Observation {
                let mut observation = Observation::default();
                observation.round = self.step as f64;
                observation
            }
            fn legal_actions(&mut self) -> Vec<ActionId> {
                let count = 2 + (self.step % 5) * 20;
                (0..count)
                    .map(|index| ActionId::new(format!("a{index:03}")))
                    .collect()
            }
            fn step(&mut self, _action: ActionId) -> or_ordr_learn::StepResult {
                self.step += 1;
                let done = self.step >= 12;
                or_ordr_learn::StepResult {
                    reward: if done { 1.0 } else { 0.0 },
                    done,
                    info: or_ordr_learn::StepInfo {
                        accepted: true,
                        won: done,
                        lost: false,
                    },
                }
            }
            fn reset(&mut self, _seed: u64) {
                self.step = 0;
            }
        }
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000, 2001],
            episodes_per_update: 2,
            updates: 1,
            max_steps: 12,
            diagnostic_only: false,
            selection: None,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let train = |minibatch: usize| {
            let config = PpoConfig {
                minibatch,
                epochs: 1,
                ..PpoConfig::default()
            };
            train_ppo(
                &spec,
                &config,
                &pool,
                &ResolvedDevice::Cpu,
                None,
                &mut TrainHooks::default(),
                |_seed| VariedSim { step: 0 },
            )
            .expect("train")
            .report
            .updates[0]
            .clone()
        };
        // Each group of twelve decisions shares one legal-set size and a minibatch of two never
        // straddles two groups, so the bucketed split pads nothing at all.
        let bucketed = train(2);
        assert_eq!(bucketed.usable_decisions, 24);
        assert_eq!(
            bucketed.padding_ratio, 0.0,
            "sorted by size, every batch is one size: {bucketed:?}"
        );
        let single = train(1);
        assert_eq!(single.padding_ratio, 0.0, "one decision per batch pads nothing");
        // The update trains either way: the padding is a cost, never a term.
        assert!(bucketed.policy_loss.is_finite());
        assert!(single.policy_loss.is_finite());
    }

    /// One decision's sample, built by hand: `legal` actions whose rows differ only in their own
    /// slot, and an advantage of `episode_return - value`.
    fn fixture(legal: usize, chosen: usize, episode_return: f64, value: f32, decisions: u32) -> StepSample {
        let rows: Vec<Vec<f32>> = (0..legal)
            .map(|action| {
                let mut row = vec![0.0f32; or_ordr_learn::FEATURE_WIDTH];
                row[1016 + action] = 1.0;
                row
            })
            .collect();
        StepSample {
            features: FeatureRows::from_rows(&rows).expect("features"),
            chosen,
            chosen_token: "advance".to_owned(),
            log_prob: -0.7,
            value,
            episode_return,
            episode_decisions: decisions,
            round: 1,
            usable: true,
            forced: false,
            gae_advantage: None,
        }
    }

    /// A map that pays only a defeat, at the same round (twelve) in every episode however it is
    /// played: the one-outcome batch this lane kept training on when its wins ran out. Its state is
    /// not constant — `reset` writes the seed into the observation — so the value head has something
    /// to differ about, which is exactly the case a spread-only rule normalises into a direction.
    /// The round is held constant because a defeat now pays by its depth
    /// ([`defeat_reward`]): episodes that died at different rounds are no longer one outcome.
    struct NeverWins {
        mark: f64,
    }

    /// Where every [`NeverWins`] episode dies: a real easy-lane defeat, deep enough that `-1` and
    /// `defeat_reward(12)` are clearly different numbers.
    const NEVER_WINS_ROUND: f64 = 12.0;

    impl Sim for NeverWins {
        fn observe(&mut self) -> Observation {
            Observation {
                round: NEVER_WINS_ROUND,
                gold: self.mark * 2.0,
                ..Observation::default()
            }
        }
        fn legal_actions(&mut self) -> Vec<ActionId> {
            vec![ActionId::from("advance"), ActionId::from("hold")]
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
        fn reset(&mut self, seed: u64) {
            self.mark = seed as f64;
        }
    }

    /// The advantage an update acts on is a comparison between its actions, not the batch's own
    /// average: mean and spread are taken over the *episodes*, with `1 / T_episode` as the weight, so
    /// ten decisions of one episode count once and two decisions of another count once as well.
    #[test]
    fn the_advantage_is_centred_on_the_episodes_not_on_the_decisions() {
        let mut samples = Vec::new();
        for (returned, decisions) in [(1.0, 10u32), (-1.0, 2u32)] {
            for step in 0..decisions {
                samples.push(fixture(2, step as usize % 2, returned, 0.0, decisions));
            }
        }
        let normalisation = AdvantageNormalisation::of(&samples);
        assert!(normalisation.has_contrast());
        // Ten decisions of a win and two of a loss: a decision-weighted mean would be
        // (10·1 + 2·-1)/12 = 0.667, the episode-weighted one is exactly zero.
        assert!(normalisation.mean.abs() < 1e-6, "{normalisation:?}");
        assert!((normalisation.deviation - 1.0).abs() < 1e-5, "{normalisation:?}");
        // A win is +1σ from the mean and a loss -1σ, whoever was longer.
        assert!((normalisation.apply(1.0) - 1.0).abs() < 1e-5);
        assert!((normalisation.apply(-1.0) + 1.0).abs() < 1e-5);
    }

    /// A batch whose episodes all ended the same way carries no comparison in it, so it must not move
    /// the policy at all. Run #44482450381 kept training through batches of eight losses and no win,
    /// and every one of them lowered every action the policy had taken.
    #[test]
    fn a_batch_with_one_outcome_in_it_leaves_the_policy_where_it_is() {
        let one_outcome = [
            fixture(2, 0, -1.0, 0.0, 900),
            fixture(2, 1, -1.0, 0.0, 12),
            fixture(2, 0, -1.0, 0.0, 3_000),
        ];
        let normalisation = AdvantageNormalisation::of(&one_outcome);
        assert!(!normalisation.has_contrast(), "{normalisation:?}");
        assert_eq!(normalisation.apply(-1.0), 0.0, "no comparison, no update");
        // A spread alone is not a signal: give the same losses different values and the deviation is
        // positive, which is what a value head always does, and the outcome gate is what still holds
        // the advantage at zero.
        let varied = [
            fixture(2, 0, -1.0, 0.0, 900),
            fixture(2, 1, -1.0, 1.8, 12),
            fixture(2, 0, -1.0, -1.4, 3_000),
        ];
        let varied = AdvantageNormalisation::of(&varied);
        assert!(varied.deviation > 0.1, "{varied:?}");
        assert!(!varied.has_contrast());
        assert_eq!(varied.apply(1.0), 0.0, "one outcome is still no comparison");

        let mut init_params = CpuPolicy::fresh().expect("policy").params();
        // Start V(s) at 0.0 so update 1's raw advantage equals the negative terminal return
        // deterministically regardless of random LayerNorm head initialisation.
        for row in &mut init_params {
            if row.name == "v_out.weight" || row.name == "v_out.bias" {
                row.values.fill(0.0);
            }
        }
        let mut initial = Checkpoint::new(init_params, TrainProvenance::now("init"));
        initial.provenance.mode = "off".to_owned();
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000, 2001],
            episodes_per_update: 2,
            updates: 2,
            max_steps: 4,
            diagnostic_only: false,
            selection: None,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let outcome = train_ppo(
            &spec,
            &PpoConfig::default(),
            &pool,
            &ResolvedDevice::Cpu,
            Some(&initial),
            &mut TrainHooks::default(),
            |seed| NeverWins {
                mark: seed as f64,
            },
        )
        .expect("train");
        assert!(
            outcome.report.updates[0].mean_advantage < -0.5,
            "first update starts with a strongly negative raw advantage: {:?}",
            outcome.report.updates[0]
        );
        for update in &outcome.report.updates {
            assert_eq!(update.wins, 0);
            assert!(update.one_outcome, "{update:?}");
            assert_eq!(update.policy_loss, 0.0, "{update:?}");
            assert!(update.mean_return < -0.5, "{update:?}");
        }
        // The policy head is untouched, weight for weight; the value head still learns that this map
        // pays -1 (a separate head, a separate sum).
        let mut value_moved = false;
        for (before, after) in initial.params.iter().zip(&outcome.final_checkpoint.params) {
            assert_eq!(before.shape, after.shape, "{}", before.name);
            if before.name.starts_with('q') || before.name.starts_with("ln_q") {
                assert_eq!(
                    before.values, after.values,
                    "{} must not move on a batch with no outcome in it",
                    before.name
                );
            } else if before.values != after.values {
                value_moved = true;
            }
        }
        assert!(value_moved, "the value head still trains on a one-outcome batch");
    }

    /// One episode is one observation of the map's win/loss, so its decisions weigh `1 / T`, rescaled
    /// so the minibatch's mean weight is `1.0`.
    #[test]
    fn a_long_episode_does_not_outvote_a_short_one_in_the_payload() {
        let long = fixture(2, 0, -1.0, 0.0, 1_000);
        let short = fixture(2, 1, 1.0, 0.0, 2);
        let payload = crate::batch::build_payload(&[&long, &short]).expect("payload");
        // 1/1,000 against 1/2, rescaled to a mean of 1.0: the short episode weighs 500x the long one,
        // which is the ratio of their lengths.
        assert!(
            payload.weights[1] > 400.0 * payload.weights[0],
            "{:?}",
            payload.weights
        );
        let mean = (payload.weights[0] + payload.weights[1]) / 2.0;
        assert!((mean - 1.0).abs() < 1e-6, "the scale is the plain mean's");
        // And the weighted surrogate of a short win against a long loss is *positive*: the update
        // learns from the win instead of unlearning a thousand losing decisions.
        let weighted = (payload.weights[0] * payload.advantage[0]
            + payload.weights[1] * payload.advantage[1])
            / 2.0;
        assert!(weighted > 0.0, "weighted advantage {weighted}");
    }

    /// 지우 님, 2026-11-19: *"졌어도 길게 갔으면 잘한 거다"*. A defeat pays by how far it got, and no
    /// defeat - however deep - ever pays as much as a clear.
    #[test]
    fn a_defeat_pays_by_how_long_it_survived() {
        assert_eq!(defeat_reward(0), DEFEAT_REWARD, "round zero is the unshaped defeat");
        assert!((defeat_reward(1) + 0.99).abs() < 0.005, "{}", defeat_reward(1));
        assert!((defeat_reward(33) + 0.60).abs() < 0.005, "{}", defeat_reward(33));
        assert!((defeat_reward(60) + 0.27).abs() < 0.005, "{}", defeat_reward(60));
        assert!((defeat_reward(66) + 0.2).abs() < 1e-12, "{}", defeat_reward(66));
        assert_eq!(defeat_reward(200), defeat_reward(66), "deeper than the clock clamps");
        let mut previous = f64::NEG_INFINITY;
        for rounds in 0..=80 {
            let reward = defeat_reward(rounds);
            assert!(reward >= previous, "round {rounds}: {reward} < {previous}");
            assert!(reward < CLEAR_REWARD, "round {rounds}: a defeat outpaid a clear");
            previous = reward;
        }
        assert_eq!(terminal_reward_of(true, false, 65, 0.0), CLEAR_REWARD);
        assert_eq!(terminal_reward_of(true, false, 66, 35.0), LEAKY_WIN_REWARD);
        assert_eq!(terminal_reward_of(false, true, 65, 45.0), defeat_reward(65));
        assert_eq!(
            terminal_reward_of(false, false, 65, 10.0),
            0.0,
            "a truncated episode is not a defeat and never trains"
        );
    }

    /// One episode's samples: `decisions` of them, all carrying the same terminal return. An update
    /// weighs each by `1 / T`, so an episode counts once however long it was - a fixture of one
    /// sample from a 40-decision episode would weigh 1/40 of one.
    fn episode_samples(legal: usize, returned: f64, decisions: u32) -> Vec<StepSample> {
        (0..decisions)
            .map(|step| fixture(legal, step as usize % legal, returned, 0.0, decisions))
            .collect()
    }

    /// The point of the depth term: with no win in the batch, two defeats 40 rounds apart are a
    /// comparison the update can act on - the long one becomes a positive advantage and the short one
    /// a negative one, exactly as a win against a loss would.
    #[test]
    fn defeats_at_different_depths_are_a_comparison() {
        let deep = defeat_reward(55);
        let shallow = defeat_reward(15);
        let mut samples = episode_samples(2, deep, 40);
        samples.extend(episode_samples(2, deep, 30));
        samples.extend(episode_samples(2, shallow, 9));
        samples.extend(episode_samples(2, shallow, 11));
        let normalisation = AdvantageNormalisation::of(&samples);
        assert!(normalisation.has_contrast(), "{normalisation:?}");
        assert!(
            normalisation.apply(deep as f32) > 0.9,
            "the round-55 defeat must be the batch's positive sample: {normalisation:?}"
        );
        assert!(
            normalisation.apply(shallow as f32) < -0.9,
            "the round-15 defeat must be the batch's negative sample: {normalisation:?}"
        );
        // And the win/loss ordering still dominates: a clear in the same batch is further above the
        // mean than the deepest defeat is.
        let mut mixed = episode_samples(2, CLEAR_REWARD, 900);
        mixed.extend(episode_samples(2, deep, 600));
        let mixed = AdvantageNormalisation::of(&mixed);
        assert!(
            mixed.apply(CLEAR_REWARD as f32) > mixed.apply(deep as f32),
            "{mixed:?}"
        );
    }

    /// The other side of the same gate: defeats that are the same run to within the map's own noise
    /// must not become a direction. 35, 38 and 41 rounds are one distribution, not a comparison.
    #[test]
    fn defeats_within_noise_of_each_other_are_not_a_comparison() {
        let mut samples = episode_samples(2, defeat_reward(38), 40);
        samples.extend(episode_samples(2, defeat_reward(35), 30));
        samples.extend(episode_samples(2, defeat_reward(41), 44));
        let normalisation = AdvantageNormalisation::of(&samples);
        assert!(!normalisation.has_contrast(), "{normalisation:?}");
        assert_eq!(
            normalisation.apply(defeat_reward(41) as f32),
            0.0,
            "a six-round spread is noise, not a comparison"
        );
        // Past the floor it counts: eleven rounds is more than `MIN_CONTRAST_ROUNDS`.
        let mut wide = episode_samples(2, defeat_reward(15), 9);
        wide.extend(episode_samples(2, defeat_reward(26), 30));
        assert!(
            AdvantageNormalisation::of(&wide).has_contrast(),
            "eleven rounds apart is a comparison"
        );
    }

    /// A map that dies at the depth its seed names: an even seed survives to round 55, an odd one dies
    /// at round 8. That is the shape of a real easy-lane batch with no win in it, which is the batch
    /// the lane has to be able to learn from.
    struct DiesAt {
        target: u32,
        round: u32,
    }

    impl DiesAt {
        fn target_of(seed: u64) -> u32 {
            if seed % 2 == 0 { 55 } else { 8 }
        }
    }

    impl Sim for DiesAt {
        fn observe(&mut self) -> Observation {
            Observation {
                round: f64::from(self.round),
                gold: f64::from(self.round) * 7.0,
                ..Observation::default()
            }
        }
        fn legal_actions(&mut self) -> Vec<ActionId> {
            vec![ActionId::from("advance"), ActionId::from("hold")]
        }
        fn step(&mut self, _action: ActionId) -> or_ordr_learn::StepResult {
            self.round += 1;
            let done = self.round >= self.target;
            or_ordr_learn::StepResult {
                reward: -1.0,
                done,
                info: or_ordr_learn::StepInfo {
                    accepted: true,
                    won: false,
                    lost: done,
                },
            }
        }
        fn reset(&mut self, seed: u64) {
            self.target = Self::target_of(seed);
            self.round = 1;
        }
    }

    /// Train one update of two episodes on [`DiesAt`].
    fn train_two_deaths(seeds: [u64; 2]) -> (Checkpoint, TrainOutcome) {
        let mut initial = Checkpoint::new(
            CpuPolicy::fresh().expect("policy").params(),
            TrainProvenance::now("init"),
        );
        initial.provenance.mode = "off".to_owned();
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: seeds.to_vec(),
            episodes_per_update: 2,
            updates: 1,
            max_steps: 120,
            diagnostic_only: false,
            selection: None,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let outcome = train_ppo(
            &spec,
            &PpoConfig::default(),
            &pool,
            &ResolvedDevice::Cpu,
            Some(&initial),
            &mut TrainHooks::default(),
            |seed| DiesAt {
                target: DiesAt::target_of(seed),
                round: 1,
            },
        )
        .expect("train");
        (initial, outcome)
    }

    /// The interaction with the one-outcome gate (PR #92): a batch of two defeats - round 55 and
    /// round 8 - is not "one outcome" any more, and the update moves the policy toward the run that
    /// lasted.
    #[test]
    fn a_batch_of_defeats_at_different_depths_moves_the_policy() {
        let (initial, outcome) = train_two_deaths([2000, 2001]);
        let update = outcome
            .report
            .updates
            .first()
            .expect("one update was asked for");
        assert_eq!(update.wins, 0);
        assert_eq!(update.losses, 2);
        assert!(!update.one_outcome, "{update:?}");
        assert!((update.mean_rounds - 31.5).abs() < 0.01, "{update:?}");
        let expected = (defeat_reward(55) + defeat_reward(8)) / 2.0;
        assert!(
            (update.mean_return - expected).abs() < 1e-9,
            "{update:?} vs {expected}"
        );
        let policy_moved = initial
            .params
            .iter()
            .zip(&outcome.final_checkpoint.params)
            .any(|(before, after)| {
                (before.name.starts_with('q') || before.name.starts_with("ln_q"))
                    && before.values != after.values
            });
        assert!(
            policy_moved,
            "two defeats 47 rounds apart are a comparison; the policy head must move"
        );
    }

    /// The same two episodes at the same depth stay exactly what PR #92 made them: one outcome, no
    /// comparison, and a policy head that does not move a single weight.
    #[test]
    fn defeats_at_the_same_depth_are_still_one_outcome() {
        // `2000` and `2002` both survive to round 55; the state still differs by seed.
        let (initial, outcome) = train_two_deaths([2000, 2002]);
        let update = outcome
            .report
            .updates
            .first()
            .expect("one update was asked for");
        assert_eq!(update.losses, 2);
        assert!(update.one_outcome, "{update:?}");
        for (before, after) in initial.params.iter().zip(&outcome.final_checkpoint.params) {
            assert_eq!(before.shape, after.shape, "{}", before.name);
            if before.name.starts_with('q') || before.name.starts_with("ln_q") {
                assert_eq!(
                    before.values, after.values,
                    "{} must not move without a depth difference",
                    before.name
                );
            }
        }
    }

    /// A simulator that offers a 창고 store/take round-trip alongside `advance` until round 5.
    struct WarehouseLoopSim {
        round: u32,
        stored: bool,
    }

    impl Sim for WarehouseLoopSim {
        fn observe(&mut self) -> Observation {
            Observation {
                round: f64::from(self.round),
                army_size: 4.0,
                ..Observation::default()
            }
        }
        fn legal_actions(&mut self) -> Vec<ActionId> {
            let toggle = if self.stored {
                "warehouse:take:1"
            } else {
                "warehouse:store:1"
            };
            vec![
                ActionId::from(toggle),
                ActionId::from("noop"),
                ActionId::from("advance"),
            ]
        }
        fn step(&mut self, action: ActionId) -> or_ordr_learn::StepResult {
            match action.as_str() {
                "warehouse:store:1" => self.stored = true,
                "warehouse:take:1" => self.stored = false,
                "advance" => self.round += 1,
                _ => {}
            }
            let done = self.round >= 5;
            or_ordr_learn::StepResult {
                reward: if done { 1.0 } else { 0.0 },
                done,
                info: or_ordr_learn::StepInfo {
                    accepted: true,
                    won: done,
                    lost: false,
                },
            }
        }
        fn reset(&mut self, _seed: u64) {
            self.round = 1;
            self.stored = false;
        }
    }

    /// On-policy `LoopWatch` masking prevents sampled rollouts from stalling in warehouse/free-action
    /// loops while keeping `forced = false`, `forced_advances = 0`, and exact on-policy `log_prob`.
    #[test]
    fn sampled_rollout_masks_loops_on_policy_without_forced_clock_steps() {
        let policy = a_policy_that_never_advances();
        let mut sim = WarehouseLoopSim {
            round: 1,
            stored: false,
        };
        let run = run_episode(&mut sim, &policy, 2000, 64, Selection::Sample, true)
            .expect("episode");
        assert!(run.won && !run.truncated, "must finish instead of stalling: {run:?}");
        assert_eq!(run.forced_advances, 0);
        assert!(run.samples.iter().all(|sample| !sample.forced));
        assert!(
            run.steps < 40,
            "loop masking must keep round decisions bounded, took {} steps",
            run.steps
        );
        // Every recorded `log_prob` must match re-scoring `sample.features` under the same policy:
        // that is the exact on-policy PPO guarantee.
        let mut scratch = PolicyScratch::new();
        for (step, sample) in run.samples.iter().enumerate() {
            policy
                .logits_into(&sample.features, &mut scratch)
                .expect("logits");
            softmax_into(&scratch.logits, &mut scratch.probabilities);
            let recomputed = log_prob_of(&scratch.probabilities, sample.chosen);
            assert!(
                (recomputed - sample.log_prob).abs() < 1e-6,
                "step {step}: stored {} vs recomputed {}",
                sample.log_prob,
                recomputed
            );
        }
        // Verify the warehouse reversal rule actually fired: no round can store body 1 and then
        // take body 1 back out in the same round.
        let mut round_stored = std::collections::BTreeSet::new();
        for sample in &run.samples {
            if sample.chosen_token == "warehouse:store:1" {
                round_stored.insert(sample.round);
            } else if sample.chosen_token == "warehouse:take:1" {
                assert!(
                    !round_stored.contains(&sample.round),
                    "warehouse round-trip in round {} should have been masked",
                    sample.round
                );
            }
        }
    }

    /// Truncated episodes are graded with `defeat_reward(run.rounds)` when `grade_truncated` is
    /// enabled, and dropped when disabled.
    #[test]
    fn grade_truncated_grades_capped_episodes_at_defeat_reward() {
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000, 2001],
            episodes_per_update: 2,
            updates: 1,
            max_steps: 10,
            diagnostic_only: false,
            selection: None,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let graded_cfg = PpoConfig {
            grade_truncated: true,
            sil_top_k: 0,
            epochs: 1,
            minibatch: 4,
            ..PpoConfig::default()
        };
        let graded = train_ppo(
            &spec,
            &graded_cfg,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            &mut TrainHooks::default(),
            |_seed| ClockSim {
                round: 1,
                drift: false,
                moves: 0,
            },
        )
        .expect("graded train");
        let u = &graded.report.updates[0];
        assert_eq!(u.truncated, 2);
        assert_eq!(u.usable_decisions, u.decisions);
        assert!(u.usable_decisions > 0);
        // Graded truncated episodes carry `defeat_reward(rounds)` (< 0), not 0.0.
        assert!(
            u.mean_return < -0.5 && u.mean_return >= DEFEAT_REWARD,
            "expected defeat_reward(rounds), got {}",
            u.mean_return
        );

        let dropped_cfg = PpoConfig {
            grade_truncated: false,
            ..graded_cfg
        };
        let dropped = train_ppo(
            &spec,
            &dropped_cfg,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            &mut TrainHooks::default(),
            |_seed| ClockSim {
                round: 1,
                drift: false,
                moves: 0,
            },
        )
        .expect("dropped train");
        let u_drop = &dropped.report.updates[0];
        assert_eq!(u_drop.truncated, 2);
        assert_eq!(u_drop.usable_decisions, 0);
        assert_eq!(u_drop.mean_return, 0.0);
    }

    /// GAE with `λ = 1.0` telescopes identically to Monte Carlo `R - V(s_t)`, while `λ = 0.95`
    /// blends TD residuals `V(s_{t+1}) - V(s_t)`.
    #[test]
    fn compute_gae_telescopes_to_monte_carlo_at_lambda_one_and_uses_next_value_at_095() {
        let values = [0.1f32, -0.35, 0.6, 0.25];
        let ret = 1.0f64;
        let mut mc_samples: Vec<StepSample> = values
            .iter()
            .enumerate()
            .map(|(i, &v)| fixture(2, i % 2, ret, v, values.len() as u32))
            .collect();
        compute_gae(&mut mc_samples, 1.0);
        for (i, sample) in mc_samples.iter().enumerate() {
            let expected = (ret as f32) - values[i];
            let actual = sample.advantage();
            assert!(
                (actual - expected).abs() < 1e-5,
                "step {i}: lambda=1.0 GAE {actual} must equal MC {expected}"
            );
        }

        // Now verify λ = 0.95 against hand-computed backward recursion.
        let mut gae_samples: Vec<StepSample> = values
            .iter()
            .enumerate()
            .map(|(i, &v)| fixture(2, i % 2, ret, v, values.len() as u32))
            .collect();
        let lambda = 0.95f64;
        compute_gae(&mut gae_samples, lambda);
        let d3 = ret - f64::from(values[3]);
        let d2 = f64::from(values[3]) - f64::from(values[2]);
        let d1 = f64::from(values[2]) - f64::from(values[1]);
        let d0 = f64::from(values[1]) - f64::from(values[0]);
        let a3 = d3;
        let a2 = d2 + lambda * a3;
        let a1 = d1 + lambda * a2;
        let a0 = d0 + lambda * a1;
        for (i, expected) in [a0, a1, a2, a3].iter().enumerate() {
            let actual = f64::from(gae_samples[i].advantage());
            assert!(
                (actual - expected).abs() < 1e-5,
                "step {i}: lambda=0.95 GAE {actual} vs expected {expected}"
            );
        }
        // Forced samples are skipped and do not break the chain between usable steps.
        let mut with_forced = vec![
            fixture(2, 0, ret, 0.1, 3),
            {
                let mut f = fixture(2, 0, 0.0, 99.0, 3);
                f.forced = true;
                f.usable = false;
                f
            },
            fixture(2, 1, ret, 0.4, 3),
        ];
        compute_gae(&mut with_forced, 1.0);
        assert!(with_forced[1].gae_advantage.is_none());
        assert!((with_forced[0].advantage() - (ret as f32 - 0.1)).abs() < 1e-5);
        assert!((with_forced[2].advantage() - (ret as f32 - 0.4)).abs() < 1e-5);
    }

    /// `EliteBuffer` deduplicates by seed, keeps the best clears/rounds, rejects weak or truncated
    /// runs, and SIL executes cleanly inside `train_ppo`.
    #[test]
    fn elite_buffer_deduplicates_ranks_and_drives_sil_in_train_ppo() {
        let make_run = |won: bool, truncated: bool, rounds: u32, line_count: f64| -> EpisodeRun {
            let terminal_reward = if truncated {
                0.0
            } else {
                terminal_reward_of(won, !won, rounds, line_count)
            };
            EpisodeRun {
                samples: vec![fixture(2, 0, terminal_reward, 0.0, 1)],
                won,
                lost: !won && !truncated,
                truncated,
                rounds,
                steps: 1,
                line_count,
                terminal_reward,
                forced_advances: 0,
                guard_steps: 0,
                reversal_blocks: 0,
            }
        };

        let mut buf = EliteBuffer::new(2);
        // Truncated and weak defeats (<= -0.5) are rejected.
        assert!(!buf.consider(2000, &make_run(false, true, 60, 0.0)));
        assert!(!buf.consider(2000, &make_run(false, false, 20, 0.0)));
        assert_eq!(buf.len(), 0);

        // Deep defeat (> -0.5, e.g. round 50) is admitted.
        assert!(buf.consider(2000, &make_run(false, false, 50, 5.0)));
        assert_eq!(buf.len(), 1);
        // Better run on the SAME seed replaces it (deduplication by seed).
        assert!(buf.consider(2000, &make_run(true, false, 66, 2.0)));
        assert_eq!(buf.len(), 1);
        assert!(buf.episodes()[0].won);
        // Worse run on the same seed is ignored.
        assert!(!buf.consider(2000, &make_run(false, false, 55, 0.0)));
        assert!(buf.episodes()[0].won);

        // Unit-0 clear outranks a win with line_count > 0.
        assert!(buf.consider(2001, &make_run(true, false, 66, 0.0)));
        assert_eq!(buf.len(), 2);
        assert_eq!(buf.episodes()[0].seed, 2001);
        assert!(buf.episodes()[0].clears_unit_zero);

        // Capacity = 2 evicts the lowest-ranked seed when a better third seed arrives.
        assert!(buf.consider(2002, &make_run(true, false, 66, 0.0)));
        assert_eq!(buf.len(), 2);
        assert!(buf.episodes().iter().all(|ep| ep.clears_unit_zero));
        assert_eq!(buf.better_than(0.0).len(), 2);
        assert_eq!(buf.better_than(1.0).len(), 0);

        // End-to-end SIL inside `train_ppo` on `DiesAt` (seed 2000 survives to 55, 2001 dies at 8).
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000, 2001],
            episodes_per_update: 2,
            updates: 1,
            max_steps: 120,
            diagnostic_only: false,
            selection: None,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let cfg = PpoConfig {
            sil_top_k: 4,
            sil_steps: 2,
            sil_lr_scale: 0.5,
            minibatch: 16,
            epochs: 1,
            ..PpoConfig::default()
        };
        let outcome = train_ppo(
            &spec,
            &cfg,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            &mut TrainHooks::default(),
            |seed| DiesAt {
                target: DiesAt::target_of(seed),
                round: 1,
            },
        )
        .expect("train with SIL");
        let u = &outcome.report.updates[0];
        assert_eq!(u.sil_episodes, 1, "seed 2000 (round 55) beats batch mean");
        assert!(u.sil_loss.is_finite() && u.sil_loss > 0.0, "{u:?}");
    }

    #[test]
    fn elite_buffer_purges_and_rejects_defeats_once_a_win_exists_even_below_capacity() {
        let make_run = |won: bool, rounds: u32, line_count: f64| -> EpisodeRun {
            let terminal_reward = terminal_reward_of(won, !won, rounds, line_count);
            EpisodeRun {
                samples: vec![fixture(2, 0, terminal_reward, 0.0, 1)],
                won,
                lost: !won,
                truncated: false,
                rounds,
                steps: 1,
                line_count,
                terminal_reward,
                forced_advances: 0,
                guard_steps: 0,
                reversal_blocks: 0,
            }
        };

        // Large buffer (capacity 64): before any win arrives, deep survivals (> -0.5) fill slots.
        let mut buf = EliteBuffer::new(64);
        assert!(buf.consider(2000, &make_run(false, 50, 45.0)));
        assert!(buf.consider(2001, &make_run(false, 55, 45.0)));
        assert!(buf.consider(2002, &make_run(false, 60, 45.0)));
        assert_eq!(buf.len(), 3);
        assert!(!buf.has_win());
        assert_eq!(buf.better_than(-0.8).len(), 3);

        // First win (even a leaky +0.5 survival) purges all fallback defeats immediately.
        let leaky_win = make_run(true, 66, 35.0);
        assert_eq!(leaky_win.terminal_reward, LEAKY_WIN_REWARD);
        assert!(buf.consider(2010, &leaky_win));
        assert!(buf.has_win());
        assert_eq!(buf.len(), 1);
        assert_eq!(buf.episodes()[0].seed, 2010);

        // Subsequent deep defeats on new seeds are rejected even though len (1) << capacity (64).
        assert!(!buf.consider(2003, &make_run(false, 65, 45.0)));
        assert_eq!(buf.len(), 1);
        assert_eq!(buf.better_than(-0.8).len(), 1);

        // A true unit-count-0 clear (+1.0) outranks the leaky win (+0.5), and `better_than(0.5)`
        // selects only the true clear!
        let true_clear = make_run(true, 66, 0.0);
        assert_eq!(true_clear.terminal_reward, CLEAR_REWARD);
        assert!(buf.consider(2011, &true_clear));
        assert_eq!(buf.len(), 2);
        assert_eq!(buf.episodes()[0].seed, 2011);
        assert_eq!(buf.better_than(0.5).len(), 1);
        assert_eq!(buf.better_than(0.5)[0].seed, 2011);
    }

    #[test]
    fn invalid_gae_lambda_and_sample_temp_are_refused() {
        for bad_lambda in [0.0, -0.1, 1.01, f64::NAN] {
            let cfg = PpoConfig {
                gae_lambda: bad_lambda,
                ..PpoConfig::default()
            };
            assert!(cfg.validate().is_err(), "lambda {bad_lambda} must fail");
        }
        for bad_temp in [0.0f32, -1.0, f32::NAN, f32::INFINITY] {
            let cfg = PpoConfig {
                sample_temp: bad_temp,
                ..PpoConfig::default()
            };
            assert!(cfg.validate().is_err(), "temp {bad_temp} must fail");
        }
        let ok = PpoConfig {
            gae_lambda: 1.0,
            sample_temp: 1.25,
            ..PpoConfig::default()
        };
        assert!(ok.validate().is_ok());
    }

    #[test]
    fn best_ratchet_and_update_varied_sampling_seed_run_cleanly() {
        use or_ordr_learn::BanditSim;
        use rayon::ThreadPoolBuilder;
        let pool = ThreadPoolBuilder::new().num_threads(2).build().unwrap();
        // Start from a trained BanditSim checkpoint that already clears 100% of selection seeds.
        let init_spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: (2000..2004).collect(),
            episodes_per_update: 4,
            updates: 12,
            max_steps: 4,
            diagnostic_only: false,
            selection: None,
        };
        let init_cfg = PpoConfig {
            learning_rate: 1e-2,
            epochs: 2,
            minibatch: 4,
            sil_top_k: 0,
            ..PpoConfig::default()
        };
        let init_out = train_ppo(
            &init_spec,
            &init_cfg,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            &mut TrainHooks::default(),
            |_| BanditSim::new(),
        )
        .expect("initial bandit train");

        // Now run with SIL pre-seeding + Best-Ratchet selection enabled.
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: (2000..2004).collect(),
            episodes_per_update: 4,
            updates: 3,
            max_steps: 4,
            diagnostic_only: false,
            selection: Some(SelectionSpec {
                seed_start: 4000,
                episodes: 2,
                every: 1,
            }),
        };
        let cfg = PpoConfig {
            learning_rate: 1e-3,
            epochs: 2,
            minibatch: 4,
            sil_top_k: 4,
            sil_steps: 2,
            sample_temp: 0.7,
            ..PpoConfig::default()
        };
        let outcome = train_ppo(
            &spec,
            &cfg,
            &pool,
            &ResolvedDevice::Cpu,
            Some(&init_out.final_checkpoint),
            &mut TrainHooks::default(),
            |_| BanditSim::new(),
        )
        .expect("ratchet train");
        assert!(outcome.best.is_some());
        assert_eq!(outcome.report.updates.len(), 3);
    }

    #[test]
    fn rft_best_of_n_distills_unit_zero_clears_on_bandit() {
        use or_ordr_learn::BanditSim;
        use rayon::ThreadPoolBuilder;
        let pool = ThreadPoolBuilder::new().num_threads(2).build().unwrap();
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: (2000..2008).collect(),
            episodes_per_update: 8,
            updates: 4,
            max_steps: 4,
            diagnostic_only: false,
            selection: Some(SelectionSpec {
                seed_start: 4000,
                episodes: 4,
                every: 2,
            }),
        };
        let cfg = PpoConfig {
            learning_rate: 5e-3,
            epochs: 2,
            minibatch: 4,
            sil_top_k: 16,
            sil_steps: 0,
            rft_attempts: 6,
            sample_temp: 1.0,
            ..PpoConfig::default()
        };
        let outcome = train_ppo(
            &spec,
            &cfg,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            &mut TrainHooks::default(),
            |_| BanditSim::new(),
        )
        .expect("rft train");
        let last = outcome.report.updates.last().expect("updates");
        assert!(last.sil_episodes > 0 && last.sil_loss.is_finite());
        assert_eq!(
            outcome.best.expect("best").score.clears,
            4,
            "RFT must solve BanditSim to 4/4 clears"
        );
    }

    #[test]
    fn grpo_same_seed_group_relative_solves_bandit() {
        use or_ordr_learn::BanditSim;
        use rayon::ThreadPoolBuilder;
        let pool = ThreadPoolBuilder::new().num_threads(2).build().unwrap();
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: (2000..2008).collect(),
            episodes_per_update: 16,
            updates: 10,
            max_steps: 4,
            diagnostic_only: false,
            selection: Some(SelectionSpec {
                seed_start: 4000,
                episodes: 4,
                every: 5,
            }),
        };
        let cfg = PpoConfig {
            learning_rate: 1e-2,
            epochs: 2,
            minibatch: 8,
            sil_top_k: 0,
            grpo_group: 4,
            ..PpoConfig::default()
        };
        let outcome = train_ppo(
            &spec,
            &cfg,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            &mut TrainHooks::default(),
            |_| BanditSim::new(),
        )
        .expect("grpo train");
        assert_eq!(
            outcome.best.expect("best").score.clears,
            4,
            "GRPO must solve BanditSim to 4/4 clears"
        );
    }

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
        use burn::optim::AdamConfig;
        use crate::batch::{build_soft_payload_into, SoftBcSample};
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
        let mut config = PpoConfig::default();
        config.sample_temp = 0.35;
        config.entropy_coef = 0.01;
        config.learning_rate = 3e-4;

        let mut payload = Payload::empty();
        // Step 1 & Step 2: two PPO steps (second exercises clipped ratios + Adam momentum t=2).
        for step in 0..2 {
            build_payload_into(&refs, &mut payload).expect("dense payload");
            let advs = payload.advantage.clone();
            let (next_net, m_burn) =
                update_once(net, &mut opt, &payload, &config, &device).expect("burn ppo");
            net = next_net;
            let m_host = host.step_ppo(&refs, &advs, &config).expect("host ppo");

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
        host.step_ppo(&refs, &advs, &config).expect("host final ppo");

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

    #[test]
    fn catastrophic_selection_drop_requires_at_least_six_incumbent_clears() {
        let score = |clears: usize, mean_rounds: f64| SelectionScore {
            episodes: 20,
            clears,
            wins: clears,
            mean_rounds,
        };
        // Early low-clear incumbents (`< 6/20`) never trigger catastrophic rollback even on `0` clears.
        for low in 0..6 {
            assert!(
                !score(low, 50.0).is_catastrophic_drop_to(&score(0, 35.0)),
                "incumbent with {low} clears must not trigger catastrophic rollback"
            );
        }
        // At `>= 6` clears, strictly more than 50% clear loss triggers rollback; `<= 50%` does not.
        assert!(score(6, 55.0).is_catastrophic_drop_to(&score(2, 50.0)));
        assert!(!score(6, 55.0).is_catastrophic_drop_to(&score(3, 50.0)));
        assert!(score(7, 55.0).is_catastrophic_drop_to(&score(3, 50.0)));
        assert!(!score(7, 55.0).is_catastrophic_drop_to(&score(4, 50.0)));
        assert!(score(18, 66.0).is_catastrophic_drop_to(&score(8, 52.0)));
        assert!(!score(18, 66.0).is_catastrophic_drop_to(&score(9, 52.0)));
        // Steady survival depth (`< 4.5` round drop) is normal 20-seed argmax variance, not collapse.
        assert!(!score(10, 60.8).is_catastrophic_drop_to(&score(3, 59.3)));
        assert!(score(10, 60.8).is_catastrophic_drop_to(&score(3, 54.0)));
    }

    #[test]
    fn logit_rescaling_and_qout_norm_projection_preserve_argmax_and_advantage_sil_skips_saturated_value() {
        use or_ordr_learn::BanditSim;

        let policy0 = CpuPolicy::fresh().expect("fresh");
        let params0 = policy0.params();
        let mut host = HostTrainer::from_params(&params0).expect("host");
        host.scale_policy_logits(4.0);
        let inflated_params = host.params();
        let inflated_policy = CpuPolicy::from_params(&inflated_params).expect("inflated");

        host.scale_policy_logits(0.20);
        host.clamp_qout_norm(0.35);
        let cooled_params = host.params();
        let qout_w = cooled_params
            .iter()
            .find(|r| r.name == "q_out.weight")
            .expect("q_out.weight");
        let norm = qout_w
            .values
            .iter()
            .map(|&v| v * v)
            .sum::<f32>()
            .sqrt();
        assert!(norm <= 0.35 + 1e-5, "q_out norm {norm} exceeded cap");

        let cooled_policy = CpuPolicy::from_params(&cooled_params).expect("cooled");
        for seed in 2000..2010 {
            let mut sim_a = BanditSim::new();
            let mut sim_b = BanditSim::new();
            let run_a =
                run_episode(&mut sim_a, &inflated_policy, seed, 4, Selection::Argmax, false)
                    .expect("a");
            let run_b =
                run_episode(&mut sim_b, &cooled_policy, seed, 4, Selection::Argmax, false)
                    .expect("b");
            assert_eq!(
                run_a.samples.iter().map(|s| &s.chosen_token).collect::<Vec<_>>(),
                run_b.samples.iter().map(|s| &s.chosen_token).collect::<Vec<_>>(),
                "positive q_out scaling/projection must preserve exact argmax on seed {seed}"
            );
        }

        // Advantage-gated SIL: when R <= V(s) and min_adv == 0.0, loss and parameter move are 0.
        let mut low_sample = fixture(3, 1, -2.0, -0.5, 1);
        low_sample.episode_return = -2.0;
        low_sample.usable = true;
        let before = host.params();
        let sil_zero = host
            .step_sil(&[&low_sample], 1e-3, 1.0, 0.25, 0.0, 0.35)
            .expect("sil zero");
        assert_eq!(sil_zero, 0.0);
        assert_eq!(host.params(), before, "R <= V(s) must not inflate logits");

        let mut high_sample = fixture(3, 1, 1.0, -0.5, 1);
        high_sample.episode_return = 2.0;
        high_sample.usable = true;
        let v_before: Vec<ParamRow> = host.params().into_iter().skip(10).collect();
        let sil_pos = host
            .step_sil(&[&high_sample], 1e-3, 0.85, 0.25, 0.0, 0.35)
            .expect("sil pos");
        assert!(sil_pos > 0.0 && sil_pos.is_finite());
        let v_after: Vec<ParamRow> = host.params().into_iter().skip(10).collect();
        assert_eq!(
            v_before, v_after,
            "step_sil must never mutate on-policy value-head parameters"
        );

        // Contrastive greedy-vs-exploratory PPO runs cleanly and preserves exact ratio=1 on step 0.
        let spec = MlpTrainSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seeds: vec![2000, 2001, 2002, 2003],
            episodes_per_update: 4,
            updates: 4,
            max_steps: 4,
            diagnostic_only: false,
            selection: Some(SelectionSpec {
                seed_start: 4000,
                episodes: 4,
                every: 2,
            }),
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .expect("pool");
        let cfg = PpoConfig {
            learning_rate: 3e-3,
            contrast_attempts: 4,
            sample_temp: 1.0,
            minibatch: 4,
            epochs: 2,
            sil_top_k: 4,
            sil_steps: 1,
            ..PpoConfig::default()
        };
        let outcome = train_ppo(
            &spec,
            &cfg,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            &mut TrainHooks::default(),
            |_seed| BanditSim::new(),
        )
        .expect("contrastive ppo");
        assert_eq!(outcome.report.updates.len(), 4);
        for u in &outcome.report.updates {
            assert!(u.policy_loss.is_finite() && u.value_loss.is_finite());
        }
    }
}
