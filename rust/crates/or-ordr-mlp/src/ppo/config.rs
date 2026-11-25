//! What a PPO run is told: [`MlpTrainSpec`], [`SelectionSpec`], [`PpoConfig`] and its validation.
//!
//! Part of [`super`] (docs/design/2026-11-23-honest-eval-pipeline.md 10).

use super::*;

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
    /// First check-band seed. The CLI accepts a band inside `SELECTION_SPLIT` or inside
    /// `TRAIN_SPLIT`; a train-split band is removed from the run's train seeds before the run starts
    /// (`docs/design/2026-11-23-honest-eval-pipeline.md` 1-1), so the run never scores itself on a
    /// seed it trained on.
    pub seed_start: u64,
    pub episodes: usize,
    /// Score after every `every`-th update. The start and the last update are always scored.
    pub every: usize,
}

/// PPO and optimiser hyper-parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct PpoConfig {
    pub learning_rate: f64,
    /// Optional separate Adam step size for the value head (`v1`/`ln_v1`/`v2`/`ln_v2`/`v_out`).
    /// When `None`, the value head shares [`Self::learning_rate`].
    pub value_lr: Option<f64>,
    /// Number of initial updates (`0..value_warmup_updates`) that update only the value head while
    /// keeping the policy weights, policy Adam state, and SIL frozen. Allows calibrating `V(s)`
    /// against current outcomes before moving the policy.
    pub value_warmup_updates: usize,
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
    /// Optional final softmax temperature for linear annealing across updates (`None` keeps
    /// `sample_temp` constant). When `Some(end)` and `updates > 1`, update `u` uses
    /// `sample_temp + (u / (updates - 1)) * (end - sample_temp)` for both rollout sampling and
    /// PPO/SIL log-probability scoring so on-policy ratios stay exact. Selection scoring keeps the
    /// fixed `sample_temp` across updates for apples-to-apples comparisons.
    pub sample_temp_end: Option<f32>,
    /// Maximum number of elite completed episodes kept for Self-Imitation Learning (SIL). `0`
    /// disables SIL.
    pub sil_top_k: usize,
    /// Maximum number of SIL cross-entropy minibatches run after each PPO update.
    pub sil_steps: usize,
    /// Multiplier on `learning_rate` for SIL steps (`lr_sil = learning_rate * sil_lr_scale`).
    pub sil_lr_scale: f64,
    /// Same-seed Group Relative Policy Optimization (GRPO) group size (`0` or `1` = standard
    /// cross-seed PPO). When `>= 2`, each train seed in the batch is
    /// rolled out `grpo_group` times independently on the exact same RNG seed and advantages are
    /// normalized strictly WITHIN each seed's own group (`(r_i - mean_g) / std_g`), canceling
    /// 100% of cross-seed map-RNG variance while explicitly rewarding `win && line_count == 0`
    /// (`1.0`) over non-zero wins (`0.5`) and defeats (`defeat_reward`).
    pub grpo_group: usize,
    /// Play update `n + 1`'s rollout on the CPU while update `n` trains (`false` by default,
    /// `docs/design/2026-11-23-honest-eval-pipeline.md` 4). The prefetched episodes are played by
    /// the weights from before update `n`'s optimizer steps, one update behind the weights they
    /// train; their recorded behaviour log-probs are what the PPO ratio is taken against, so the
    /// ratio stays exact, and the clip bounds the gap.
    pub overlap_rollouts: bool,
    /// Positive factor applied once to `q_out.weight` and `q_out.bias` when loading `--init`
    /// (`1.0` = unchanged). Preserves exact `argmax` action rankings at update 0 while shrinking
    /// saturated logit gaps to reopen stochastic exploration.
    pub init_logit_scale: f32,
    /// Optional L2 norm floor on `q_out.weight` (`0.0` = disabled). Prevents negative-advantage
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
    /// Pure terminal return for surviving the final round with leaked lane creeps
    /// (`won && line_count > 0.0`). Must lie in `(DEFEAT_REWARD, CLEAR_REWARD]` so strict outcome
    /// ordering (`defeat < leaky win <= clear`) is preserved without per-step shaping. Defaults to
    /// [`LEAKY_WIN_REWARD`] (`0.5`).
    pub leaky_win_reward: f64,
    /// Extra `Selection::Sample` passes (at `sample_temp`) added on top of the deterministic
    /// `Selection::Argmax` pass over the check band (`0` = pure argmax, unchanged). Reduces
    /// selection variance from picking a single 200-seed argmax peak across many updates.
    pub best_sample_passes: usize,
    /// Emit periodic checkpoint snapshots via `TrainHooks::on_snapshot` every `N` updates (`0` =
    /// disabled).
    pub save_every: usize,
}

impl Default for PpoConfig {
    fn default() -> Self {
        Self {
            learning_rate: 1.0e-4,
            value_lr: None,
            value_warmup_updates: 0,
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
            sample_temp_end: None,
            sil_top_k: 8,
            sil_steps: 2,
            sil_lr_scale: 0.5,
            grpo_group: 0,
            overlap_rollouts: false,
            init_logit_scale: 1.0,
            min_qout_norm: 0.0,
            max_qout_norm: 0.0,
            flat_defeat_on_win: false,
            leaky_win_reward: LEAKY_WIN_REWARD,
            best_sample_passes: 0,
            save_every: 0,
        }
    }
}

/// PPO's usual KL safety valve, and the factor an update has to pass to be cut short.
pub const DEFAULT_TARGET_KL: f64 = 0.02;
pub const EARLY_STOP_KL_FACTOR: f64 = 1.5;

impl PpoConfig {
    /// Effective Adam step size applied to the value head.
    pub fn effective_value_lr(&self) -> f64 {
        self.value_lr.unwrap_or(self.learning_rate)
    }

    /// Effective rollout/PPO/SIL softmax temperature for 0-based `update` out of `total_updates`.
    pub fn sample_temp_at(&self, update: usize, total_updates: usize) -> f32 {
        let Some(end) = self.sample_temp_end else {
            return self.sample_temp;
        };
        if total_updates <= 1 {
            return self.sample_temp;
        }
        let frac = (update.min(total_updates - 1) as f64) / ((total_updates - 1) as f64);
        (f64::from(self.sample_temp) + frac * (f64::from(end) - f64::from(self.sample_temp)))
            as f32
    }

    pub fn validate(&self) -> Result<(), MlpError> {
        if !(self.learning_rate.is_finite() && self.learning_rate > 0.0) {
            return Err(MlpError::Config(
                "--lr must be a positive finite number".to_owned(),
            ));
        }
        if let Some(vlr) = self.value_lr {
            if !(vlr.is_finite() && vlr > 0.0) {
                return Err(MlpError::Config(
                    "--value-lr must be a positive finite number".to_owned(),
                ));
            }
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
        if let Some(end_temp) = self.sample_temp_end {
            if !(end_temp.is_finite() && end_temp > 0.0) {
                return Err(MlpError::Config(
                    "--sample-temp-end must be a positive finite number (0 disables annealing)"
                        .to_owned(),
                ));
            }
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
        if !(self.leaky_win_reward.is_finite()
            && self.leaky_win_reward > DEFEAT_REWARD
            && self.leaky_win_reward <= CLEAR_REWARD)
        {
            return Err(MlpError::Config(
                "--leaky-win-reward must be a finite number in (-1.0, 1.0]".to_owned(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn value_lr_validation_rejects_non_positive_and_non_finite() {
        for bad in [0.0, -1e-4, f64::NAN, f64::INFINITY] {
            let cfg = PpoConfig {
                value_lr: Some(bad),
                ..PpoConfig::default()
            };
            assert!(cfg.validate().is_err(), "value_lr {bad} must fail");
        }
        let default_cfg = PpoConfig::default();
        assert_eq!(default_cfg.effective_value_lr(), default_cfg.learning_rate);
        let ok = PpoConfig {
            value_lr: Some(3.0e-4),
            value_warmup_updates: 2,
            ..PpoConfig::default()
        };
        assert!(ok.validate().is_ok());
        assert_eq!(ok.effective_value_lr(), 3.0e-4);
    }

    #[test]
    fn leaky_win_reward_validation_requires_open_lower_and_closed_upper_bound() {
        for bad in [-1.0, -1.5, 1.01, f64::NAN, f64::INFINITY] {
            let cfg = PpoConfig {
                leaky_win_reward: bad,
                ..PpoConfig::default()
            };
            assert!(
                cfg.validate().is_err(),
                "leaky_win_reward {bad} must be refused"
            );
        }
        for good in [-0.5, 0.0, 0.5, 1.0] {
            let cfg = PpoConfig {
                leaky_win_reward: good,
                ..PpoConfig::default()
            };
            assert!(
                cfg.validate().is_ok(),
                "leaky_win_reward {good} should be accepted"
            );
        }
    }

    #[test]
    fn sample_temp_annealing_validates_and_interpolates_linearly() {
        for bad in [0.0f32, -0.5, f32::NAN, f32::INFINITY] {
            let cfg = PpoConfig {
                sample_temp_end: Some(bad),
                ..PpoConfig::default()
            };
            assert!(
                cfg.validate().is_err(),
                "sample_temp_end {bad} must be refused"
            );
        }
        let constant = PpoConfig {
            sample_temp: 0.6,
            sample_temp_end: None,
            ..PpoConfig::default()
        };
        assert!(constant.validate().is_ok());
        assert_eq!(constant.sample_temp_at(0, 5), 0.6);
        assert_eq!(constant.sample_temp_at(4, 5), 0.6);

        let anneal = PpoConfig {
            sample_temp: 0.5,
            sample_temp_end: Some(0.3),
            ..PpoConfig::default()
        };
        assert!(anneal.validate().is_ok());
        assert!((anneal.sample_temp_at(0, 1) - 0.5).abs() < 1e-6);
        assert!((anneal.sample_temp_at(0, 5) - 0.5).abs() < 1e-6);
        assert!((anneal.sample_temp_at(2, 5) - 0.4).abs() < 1e-6);
        assert!((anneal.sample_temp_at(4, 5) - 0.3).abs() < 1e-6);
    }
}
