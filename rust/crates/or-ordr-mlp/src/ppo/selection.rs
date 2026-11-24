//! Scoring a policy on a band: [`SelectionScore`], [`score_argmax_band`], the collapse test and the best checkpoint.
//!
//! Part of [`super`] (docs/design/2026-11-23-honest-eval-pipeline.md 10).

use super::*;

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

    /// Whether `candidate` is a catastrophic collapse relative to `self`: a two-proportion test on
    /// the clear rates, true when the drop is at least three pooled standard errors
    /// (`docs/design/2026-11-23-honest-eval-pipeline.md` 1-4). On 20 seeds that takes `10 -> 1`
    /// but not `10 -> 3` or `6 -> 2`; on 200 seeds `80 -> 50` but not `80 -> 55`. The old rule
    /// (`>= 6` incumbent clears, more than half lost, 4.5 rounds shallower) fired on what a
    /// binomial band produces by chance.
    pub fn is_catastrophic_drop_to(&self, candidate: &SelectionScore) -> bool {
        crate::stats::drop_exceeds_three_se(
            self.clears,
            self.episodes,
            candidate.clears,
            candidate.episodes,
        )
    }

    /// The 95% Wilson interval of the clear rate, as fractions.
    pub fn clear_interval(&self) -> (f64, f64) {
        crate::stats::wilson_interval(self.clears, self.episodes)
    }
}

/// The best score a run measured, with the weights that scored it.
#[derive(Debug, Clone, PartialEq)]
pub struct BestSelection {
    /// `0` is the run's starting point; `n` is after update `n`.
    pub update: usize,
    pub score: SelectionScore,
    pub checkpoint: Checkpoint,
}

/// Score the greedy policy on one band of seeds (`seed_start..seed_start + episodes`): the same
/// measurement `eval-mlp --selection argmax` takes. The run scores its check band with it while it
/// trains, and `train-mlp` scores the emitted checkpoint once more on the confirm band after the run
/// (`docs/design/2026-11-23-honest-eval-pipeline.md` 1-2), because the best of several check scores
/// is biased upward and only a band it was not chosen on reads it without that bias.
pub fn score_argmax_band<S, F>(
    params: &[ParamRow],
    seed_start: u64,
    episodes: usize,
    max_steps: usize,
    pool: &rayon::ThreadPool,
    make: &F,
) -> Result<SelectionScore, MlpError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    // Once, outside the fan-out: every rollout thread reads the same immutable policy instead of
    // each episode rebuilding it from the parameter slabs (`CpuPolicy` holds plain `Vec<f32>`, so
    // `&CpuPolicy` is `Sync`).
    let policy = CpuPolicy::from_params(params)?;
    let runs: Vec<EpisodeRun> = pool.install(|| {
        seeds
            .par_iter()
            .map(|seed| {
                let mut sim = make(*seed);
                run_episode(
                    &mut sim,
                    &policy,
                    *seed,
                    max_steps,
                    Selection::Argmax,
                    false,
                )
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

/// Score the check band with 1 deterministic `Selection::Argmax` pass plus `sample_passes`
/// `Selection::Sample` passes (at `sample_temp`) over the exact same seeds.
///
/// When `sample_passes == 0`, behaves identically to [`score_argmax_band`] and returns `None` for
/// the separate `argmax_clears` count. When `sample_passes > 0`, returns `(combined_score,
/// Some(argmax_clears))` across `(1 + sample_passes) * episodes` total episodes so checkpoint
/// selection sees lower binomial/map-RNG variance without touching more seeds.
#[allow(clippy::too_many_arguments)]
pub(super) fn score_selection_band<S, F>(
    params: &[ParamRow],
    seed_start: u64,
    episodes: usize,
    max_steps: usize,
    sample_passes: usize,
    sample_temp: f32,
    pool: &rayon::ThreadPool,
    make: &F,
) -> Result<(SelectionScore, Option<usize>), MlpError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let argmax_score = score_argmax_band(params, seed_start, episodes, max_steps, pool, make)?;
    if sample_passes == 0 {
        return Ok((argmax_score, None));
    }
    let policy = CpuPolicy::from_params(params)?;
    let mut tasks: Vec<(u64, u64)> = Vec::with_capacity(sample_passes.saturating_mul(episodes));
    for pass in 1..=sample_passes {
        let salt = (pass as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for offset in 0..episodes as u64 {
            let seed = seed_start + offset;
            tasks.push((seed, seed.wrapping_add(salt)));
        }
    }
    let sample_runs: Vec<EpisodeRun> = pool.install(|| {
        tasks
            .par_iter()
            .map(|(seed, sample_seed)| {
                let mut sim = make(*seed);
                run_episode_with_rng_seed(
                    &mut sim,
                    &policy,
                    *seed,
                    *sample_seed,
                    max_steps,
                    Selection::Sample,
                    false,
                    sample_temp,
                )
            })
            .collect::<Result<Vec<_>, MlpError>>()
    })?;
    let sample_clears = sample_runs
        .iter()
        .filter(|run| run.won && run.line_count == 0.0)
        .count();
    let sample_wins = sample_runs.iter().filter(|run| run.won).count();
    let sample_rounds_sum: f64 = sample_runs.iter().map(|run| f64::from(run.rounds)).sum();
    let argmax_rounds_sum = argmax_score.mean_rounds * argmax_score.episodes as f64;
    let total_episodes = argmax_score.episodes + sample_runs.len();
    let combined = SelectionScore {
        episodes: total_episodes,
        clears: argmax_score.clears + sample_clears,
        wins: argmax_score.wins + sample_wins,
        mean_rounds: if total_episodes == 0 {
            0.0
        } else {
            (argmax_rounds_sum + sample_rounds_sum) / total_episodes as f64
        },
    };
    Ok((combined, Some(argmax_score.clears)))
}

/// The weights that took `score`, with the provenance that says which update they are and what band
/// they were measured on.
///
/// The file a run's best becomes has to read on its own: `updates` still describes the whole run, so
/// "update 5 of a 20-update run, measured on seeds 4000..4019" is what its provenance says.
pub(super) fn best_checkpoint(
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(
            !score(6, 8, 30.0).better_than(&score(6, 8, 30.0)),
            "a tie is not an improvement"
        );
        assert!(!score(6, 8, 30.0).better_than(&score(6, 9, 10.0)));
    }

    #[test]
    fn a_catastrophic_drop_takes_three_pooled_standard_errors() {
        // The design doc's values (docs/design/2026-11-23-honest-eval-pipeline.md 1-4).
        let score = |episodes: usize, clears: usize| SelectionScore {
            episodes,
            clears,
            wins: clears,
            mean_rounds: 50.0,
        };
        // 20 seeds: 10 -> 1 is a collapse, 10 -> 3 and 6 -> 2 are not.
        assert!(score(20, 10).is_catastrophic_drop_to(&score(20, 1)));
        assert!(!score(20, 10).is_catastrophic_drop_to(&score(20, 3)));
        assert!(!score(20, 6).is_catastrophic_drop_to(&score(20, 2)));
        // 200 seeds: 80 -> 50 is a collapse, 80 -> 55 is not.
        assert!(score(200, 80).is_catastrophic_drop_to(&score(200, 50)));
        assert!(!score(200, 80).is_catastrophic_drop_to(&score(200, 55)));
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
        use crate::ppo::config::{MlpTrainSpec, PpoConfig, SelectionSpec};
        use crate::ppo::tests::run;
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
        assert_eq!(
            scored,
            vec![0, 2, 3],
            "start, every 2nd, and the last update"
        );
        assert!(
            outcome.report.selections[0].best,
            "the start is a candidate"
        );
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
        assert_eq!(
            best.update, best_update,
            "the emitted weights are the best score's"
        );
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
        use crate::net::{Checkpoint, TrainProvenance};
        use crate::device::ResolvedDevice;
        use crate::net::CpuPolicy;
        use crate::ppo::config::{MlpTrainSpec, PpoConfig, SelectionSpec};
        use crate::ppo::{Sim, TrainHooks, train_ppo};
        use or_ordr_core::episode::Difficulty;
        use or_ordr_learn::{ActionId, Observation};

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
        assert_eq!(
            best.checkpoint.params, initial.params,
            "the start, weight for weight"
        );
        assert_ne!(
            outcome.final_checkpoint.params, initial.params,
            "the last update did move; it simply scored no better"
        );
        assert_eq!(outcome.report.best_update, Some(0));
    }

    /// A new best has to reach the caller *when it happens*, not when the run ends: a 240-minute cap
    /// kills the process, and a file written after the last update is a file that never exists.
    ///
    /// The bandit's score is a coin flip, so which updates improve is not asserted here — what is
    /// asserted is the contract: every score the run marked `best` is handed over, in order, and the
    /// first one is the run's starting point at the weights it was handed.
    #[test]
    fn a_new_best_is_handed_over_as_it_arrives() {
        use crate::net::{Checkpoint, ParamRow, TrainProvenance};
        use crate::device::ResolvedDevice;
        use crate::net::CpuPolicy;
        use crate::ppo::config::{MlpTrainSpec, PpoConfig, SelectionSpec};
        use crate::ppo::tests::ToggleSim;
        use crate::ppo::{BestSelection, TrainHooks, train_ppo};
        use or_ordr_core::episode::Difficulty;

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
        let outcome = {
            let mut record = |best: &BestSelection| {
                handed.push((
                    best.update,
                    best.score.clears,
                    best.checkpoint.params.clone(),
                ));
            };
            let mut hooks = TrainHooks {
                on_update: None,
                on_selection: None,
                on_best: Some(&mut record),
                on_snapshot: None,
            };
            train_ppo(
                &spec,
                &PpoConfig::default(),
                &pool,
                &ResolvedDevice::Cpu,
                Some(&initial),
                &mut hooks,
                |_seed| ToggleSim { decided: false },
            )
            .expect("train")
        };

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
        assert_eq!(
            seen.first().copied(),
            Some(0),
            "the starting point comes first"
        );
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

    #[test]
    fn best_ratchet_and_update_varied_sampling_seed_run_cleanly() {
        use crate::device::ResolvedDevice;
        use crate::ppo::config::{MlpTrainSpec, PpoConfig, SelectionSpec};
        use crate::ppo::{TrainHooks, train_ppo};
        use or_ordr_core::episode::Difficulty;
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
    fn score_selection_band_combines_argmax_and_sample_passes() {
        use crate::net::CpuPolicy;
        use crate::ppo::Sim;
        use or_ordr_learn::{ActionId, Observation, StepResult};

        struct AlwaysClearSim;
        impl Sim for AlwaysClearSim {
            fn observe(&mut self) -> Observation {
                Observation {
                    round: 66.0,
                    line_count: 0.0,
                    ..Observation::default()
                }
            }
            fn legal_actions(&mut self) -> Vec<ActionId> {
                vec![ActionId::from("advance")]
            }
            fn step(&mut self, _action: ActionId) -> StepResult {
                StepResult {
                    reward: 1.0,
                    done: true,
                    info: or_ordr_learn::StepInfo {
                        accepted: true,
                        won: true,
                        lost: false,
                    },
                }
            }
            fn reset(&mut self, _seed: u64) {}
        }

        let policy = CpuPolicy::fresh().expect("policy");
        let params = policy.params();
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .expect("pool");
        let (pure, pure_argmax) =
            score_selection_band(&params, 2800, 4, 8, 0, 0.6, &pool, &|_| AlwaysClearSim)
                .expect("pure argmax");
        assert_eq!(pure.episodes, 4);
        assert_eq!(pure.clears, 4);
        assert!(pure_argmax.is_none());

        let (combined, some_argmax) =
            score_selection_band(&params, 2800, 4, 8, 2, 0.6, &pool, &|_| AlwaysClearSim)
                .expect("argmax + 2 sample passes");
        assert_eq!(combined.episodes, 12);
        assert_eq!(combined.clears, 12);
        assert_eq!(combined.wins, 12);
        assert_eq!(some_argmax, Some(4));
        assert!(some_argmax.unwrap() <= combined.clears);
    }
}
