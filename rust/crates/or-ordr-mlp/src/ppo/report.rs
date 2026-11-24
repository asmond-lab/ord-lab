//! What a run reports: the per-update and per-score reports, the hooks that carry them while the run is still going, and the log lines `train-mlp` prints from them.
//!
//! Part of [`super`] (docs/design/2026-11-23-honest-eval-pipeline.md 10).

use super::*;

fn is_zero_usize(value: &usize) -> bool {
    *value == 0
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
    /// Extra `Selection::Sample` passes averaged alongside the 1 deterministic `Argmax` pass
    /// (`0` = pure argmax).
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pub sample_passes: usize,
    /// Separate argmax-only clear count on the base band when `sample_passes > 0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argmax_clears: Option<usize>,
    /// Number of base seeds in the check band when `sample_passes > 0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argmax_episodes: Option<usize>,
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
/// Callback invoked periodically when `--save-every` / `PpoConfig::save_every` emits a snapshot.
pub type SnapshotHook<'a> = &'a mut dyn FnMut(usize, &Checkpoint);

#[derive(Default)]
pub struct TrainHooks<'a> {
    pub on_update: Option<&'a mut dyn FnMut(&PpoUpdateReport)>,
    pub on_selection: Option<&'a mut dyn FnMut(&PpoSelectionReport)>,
    pub on_best: Option<&'a mut dyn FnMut(&BestSelection)>,
    pub on_snapshot: Option<SnapshotHook<'a>>,
}

impl TrainHooks<'_> {
    pub(super) fn update(&mut self, report: &PpoUpdateReport) {
        if let Some(hook) = self.on_update.as_mut() {
            (**hook)(report);
        }
    }

    pub(super) fn selection(&mut self, report: &PpoSelectionReport) {
        if let Some(hook) = self.on_selection.as_mut() {
            (**hook)(report);
        }
    }

    pub(super) fn best(&mut self, best: &BestSelection) {
        if let Some(hook) = self.on_best.as_mut() {
            (**hook)(best);
        }
    }

    pub(super) fn snapshot(&mut self, update: usize, checkpoint: &Checkpoint) {
        if let Some(hook) = self.on_snapshot.as_mut() {
            (**hook)(update, checkpoint);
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
    /// Explained variance of the value head over this update's usable decisions,
    /// `1 - Var(R - V) / Var(R)` ([`explained_variance`]): `1` a perfect forecast, `0` no better
    /// than the batch mean, negative worse. GAE hands out per-decision credit through this
    /// forecast, so it is reported rather than assumed (`docs/design/2026-11-23-honest-eval-pipeline.md`
    /// 3). `NaN` when the batch holds no spread to forecast.
    #[serde(default)]
    pub value_explained: f64,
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

/// `72/200 (36.0%, 95% 29.7-42.9%)`: a clear count with its rate and its 95% Wilson interval
/// ([`crate::stats::wilson_interval`]). Every clear count a log prints goes through this, so none
/// is printed without its spread (`docs/design/2026-11-23-honest-eval-pipeline.md` 1-3).
pub fn clears_with_interval(clears: usize, episodes: usize) -> String {
    let (lo, hi) = crate::stats::wilson_interval(clears, episodes);
    let rate = if episodes == 0 {
        0.0
    } else {
        clears as f64 / episodes as f64
    };
    format!(
        "{clears}/{episodes} ({:.1}%, 95% {:.1}-{:.1}%)",
        rate * 100.0,
        lo * 100.0,
        hi * 100.0
    )
}

impl PpoUpdateReport {
    /// The `update N: ...` line `train-mlp` prints for this update: counts, losses, the KL valve,
    /// timings and the value head's explained variance (`value_ev`, design doc 3).
    pub fn log_line(&self) -> String {
        let stop_note = match (self.early_stop, self.one_outcome) {
            (true, _) => " (stopped by --target-kl)",
            (false, true) => " (one outcome: no comparison, the policy did not move)",
            (false, false) => "",
        };
        let sil = if self.sil_episodes > 0 {
            format!(" sil={}/{:.4}", self.sil_episodes, self.sil_loss)
        } else {
            String::new()
        };
        format!(
            "update {:>4}: episodes={} wins={} losses={} truncated={} clears0={} mean_return={:+.2} mean_rounds={:.1} decisions={}/{} policy_loss={:.4} value_loss={:.4} entropy={:.4} adv={:+.3}/{:.3} ratio={:.3} clipped={:.3} |theta|={:.3} steps={} epochs={} pad={:.3} kl={:.4}{} rollout_s={:.2} train_s={:.2} elapsed_s={:.2} value_ev={:.3}{}",
            self.update,
            self.episodes,
            self.wins,
            self.losses,
            self.truncated,
            self.clears_unit_zero,
            self.mean_return,
            self.mean_rounds,
            self.usable_decisions,
            self.decisions,
            self.policy_loss,
            self.value_loss,
            self.entropy,
            self.mean_advantage,
            self.advantage_std,
            self.mean_ratio,
            self.clip_fraction,
            self.params_l2,
            self.optimizer_steps,
            self.epochs_run,
            self.padding_ratio,
            self.mean_kl,
            stop_note,
            self.rollout_s,
            self.train_s,
            self.elapsed_s,
            self.value_explained,
            sil
        )
    }
}

impl PpoSelectionReport {
    /// The `selection N: ...` line `train-mlp` prints for this score, the clear count with its
    /// Wilson interval ([`clears_with_interval`]).
    pub fn log_line(&self) -> String {
        let interval = clears_with_interval(self.score.clears, self.score.episodes);
        let note = if self.update == 0 {
            " | the run's starting point"
        } else if self.best {
            " | new best"
        } else {
            ""
        };
        if self.sample_passes == 0 {
            format!(
                "selection {:>4}: argmax clears={} wins={}/{} mean_rounds={:.1}{}",
                self.update,
                interval,
                self.score.wins,
                self.score.episodes,
                self.score.mean_rounds,
                note
            )
        } else {
            let argmax_note = match (self.argmax_clears, self.argmax_episodes) {
                (Some(c), Some(n)) => format!(" [argmax {c}/{n}]"),
                _ => String::new(),
            };
            format!(
                "selection {:>4}: argmax+{}xSample clears={}{} wins={}/{} mean_rounds={:.1}{}",
                self.update,
                self.sample_passes,
                interval,
                argmax_note,
                self.score.wins,
                self.score.episodes,
                self.score.mean_rounds,
                note
            )
        }
    }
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

/// `1 - Var(R - V) / Var(R)` weighted per episode (`1 / T_episode`) over an update's usable
/// decisions: how much of the spread in the outcomes the value head saw coming when the rollout
/// played them. `1` is a perfect forecast, `0` no better than predicting the batch mean, negative
/// worse than that. `NaN` when there are fewer than two decisions or the outcomes do not vary.
pub(crate) fn explained_variance(samples: &[StepSample]) -> f64 {
    if samples.len() < 2 {
        return f64::NAN;
    }
    let w_sum: f64 = samples
        .iter()
        .map(|s| f64::from(episode_weight(s)))
        .sum();
    if w_sum <= 0.0 {
        return f64::NAN;
    }
    let mean_r = samples
        .iter()
        .map(|s| f64::from(episode_weight(s)) * s.episode_return)
        .sum::<f64>()
        / w_sum;
    let var_r = samples
        .iter()
        .map(|s| f64::from(episode_weight(s)) * (s.episode_return - mean_r).powi(2))
        .sum::<f64>()
        / w_sum;
    if var_r <= 1e-12 {
        return f64::NAN;
    }
    let resid = |s: &StepSample| s.episode_return - f64::from(s.value);
    let mean_e = samples
        .iter()
        .map(|s| f64::from(episode_weight(s)) * resid(s))
        .sum::<f64>()
        / w_sum;
    let var_e = samples
        .iter()
        .map(|s| f64::from(episode_weight(s)) * (resid(s) - mean_e).powi(2))
        .sum::<f64>()
        / w_sum;
    1.0 - var_e / var_r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ppo::tests::fixture;

    #[test]
    fn a_clear_count_is_printed_with_its_wilson_interval() {
        assert_eq!(
            clears_with_interval(72, 200),
            "72/200 (36.0%, 95% 29.7-42.9%)"
        );
        assert_eq!(clears_with_interval(0, 0), "0/0 (0.0%, 95% 0.0-100.0%)");
        let start = PpoSelectionReport {
            update: 0,
            score: SelectionScore {
                episodes: 200,
                clears: 80,
                wins: 124,
                mean_rounds: 61.67,
            },
            best: true,
            sample_passes: 0,
            argmax_clears: None,
            argmax_episodes: None,
        };
        assert_eq!(
            start.log_line(),
            "selection    0: argmax clears=80/200 (40.0%, 95% 33.5-46.9%) wins=124/200 mean_rounds=61.7 | the run's starting point"
        );
        let later = PpoSelectionReport {
            update: 5,
            best: false,
            ..start.clone()
        };
        assert!(later.log_line().ends_with("mean_rounds=61.7"));
        let multi = PpoSelectionReport {
            update: 10,
            score: SelectionScore {
                episodes: 600,
                clears: 270,
                wins: 390,
                mean_rounds: 62.0,
            },
            best: true,
            sample_passes: 2,
            argmax_clears: Some(92),
            argmax_episodes: Some(200),
        };
        assert_eq!(
            multi.log_line(),
            "selection   10: argmax+2xSample clears=270/600 (45.0%, 95% 41.1-49.0%) [argmax 92/200] wins=390/600 mean_rounds=62.0 | new best"
        );
    }

    #[test]
    fn explained_variance_reads_perfect_mean_and_worse_forecasts() {
        let make = |pairs: &[(f64, f32)]| -> Vec<StepSample> {
            pairs
                .iter()
                .map(|(ret, value)| fixture(2, 0, *ret, *value, 1))
                .collect()
        };
        let perfect = make(&[(1.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (-0.5, -0.5)]);
        assert!((explained_variance(&perfect) - 1.0).abs() < 1e-6);
        // Predicting the batch mean everywhere explains nothing.
        let mean = make(&[(1.0, 0.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 0.0)]);
        assert!(explained_variance(&mean).abs() < 1e-6);
        // Predicting the opposite outcome is worse than the mean.
        let wrong = make(&[(1.0, -1.0), (-1.0, 1.0)]);
        assert!(explained_variance(&wrong) < 0.0);
        // No spread to forecast, or too few decisions: undefined.
        assert!(explained_variance(&make(&[(1.0, 0.3), (1.0, 0.9)])).is_nan());
        assert!(explained_variance(&make(&[(1.0, 0.3)])).is_nan());
    }

    #[test]
    fn explained_variance_weights_episodes_equally_across_lengths() {
        let mut samples = Vec::new();
        for _ in 0..10 {
            samples.push(fixture(2, 0, 1.0, 1.0, 10));
            samples.push(fixture(2, 0, -1.0, -1.0, 10));
        }
        samples.push(fixture(2, 0, -1.0, 0.0, 1));
        samples.push(fixture(2, 0, 1.0, 0.0, 1));
        assert!((explained_variance(&samples) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn every_update_reports_its_own_seconds() {
        use crate::ppo::config::{MlpTrainSpec, PpoConfig};
        use crate::ppo::tests::run;
        use or_ordr_core::episode::Difficulty;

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

    /// The run's progress is reported update by update, in the order the run makes it, so a tee'd
    /// log holds the history of a job that never reaches its last update.
    #[test]
    fn every_update_and_score_is_reported_once_in_order() {
        use crate::device::ResolvedDevice;
        use crate::ppo::config::{MlpTrainSpec, PpoConfig, SelectionSpec};
        use crate::ppo::tests::ToggleSim;
        use crate::ppo::{TrainHooks, train_ppo};
        use or_ordr_core::episode::Difficulty;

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
        let outcome = {
            let mut on_update = |report: &PpoUpdateReport| reported_updates.push(report.update);
            let mut on_selection = |report: &PpoSelectionReport| reported_scores.push(report.update);
            let mut hooks = TrainHooks {
                on_update: Some(&mut on_update),
                on_selection: Some(&mut on_selection),
                on_best: None,
                on_snapshot: None,
            };
            train_ppo(
                &spec,
                &PpoConfig::default(),
                &pool,
                &ResolvedDevice::Cpu,
                None,
                &mut hooks,
                |_seed| ToggleSim { decided: false },
            )
            .expect("train")
        };
        assert_eq!(
            reported_updates,
            vec![1, 2, 3],
            "one line per update, in order"
        );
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
        use crate::device::ResolvedDevice;
        use crate::ppo::config::{MlpTrainSpec, PpoConfig};
        use crate::ppo::{Sim, TrainHooks, train_ppo};
        use or_ordr_core::episode::Difficulty;
        use or_ordr_learn::{ActionId, Observation};

        /// Legal sets of 2, 22, 42, 62 and 82 actions, a twelve-step episode: the spread a random
        /// minibatch would pad every decision to.
        struct VariedSim {
            step: usize,
        }
        impl Sim for VariedSim {
            fn observe(&mut self) -> Observation {
                Observation {
                    round: self.step as f64,
                    ..Default::default()
                }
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
        assert_eq!(
            single.padding_ratio, 0.0,
            "one decision per batch pads nothing"
        );
        // The update trains either way: the padding is a cost, never a term.
        assert!(bucketed.policy_loss.is_finite());
        assert!(single.policy_loss.is_finite());
    }
}
