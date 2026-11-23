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
}
