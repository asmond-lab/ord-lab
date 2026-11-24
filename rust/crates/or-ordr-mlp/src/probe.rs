//! Value-forecast probe (`docs/design/2026-11-23-honest-eval-pipeline.md` 9-2).
//!
//! Plays the greedy policy on a band of seeds exactly as `eval-mlp --selection argmax` does
//! ([`crate::ppo::run_episode`], loop guards and round clock included) and records, for every step,
//! the value head's forecast `V(s)` next to the episode's final outcome `R` and a caller-chosen set
//! of simulator scalars read from the same observation the policy saw. It is a diagnostic: nothing
//! here trains, and the scalars are only *candidates* for the feature list. A candidate enters the
//! observation only after it is shown to improve the value forecast on held-out seeds, and only
//! with the owner's approval (9-4).

use or_ordr_learn::linear::Observation;
use or_ordr_learn::{ActionId, Sim, StepResult};
use rayon::prelude::*;

use crate::net::{CpuPolicy, ParamRow};
use crate::ppo::run_episode;
use crate::MlpError;
use or_ordr_learn::Selection;

/// One decision of a probed episode.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeDecision {
    pub round: u32,
    /// `V(s)` as the rollout recorded it.
    pub value: f32,
    /// The round clock's step, not the policy's.
    pub forced: bool,
    pub token: String,
    /// The caller's scalars for the observation this decision was taken on.
    pub extra: Vec<f64>,
}

/// One probed episode.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeEpisode {
    pub seed: u64,
    pub won: bool,
    pub lost: bool,
    pub truncated: bool,
    pub rounds: u32,
    pub line_count: f64,
    /// The terminal return the trainer pays this outcome (`ppo::terminal_reward_of`).
    pub terminal_reward: f64,
    pub decisions: Vec<ProbeDecision>,
}

/// Wraps a simulator and keeps the caller's scalars for the observation each step was taken on.
/// The episode loop observes once before every step, so the recorded rows line up one to one with
/// the run's samples (checked after the episode).
struct Recording<'a, S, X> {
    inner: S,
    extract: &'a X,
    last: Option<Vec<f64>>,
    rows: Vec<Vec<f64>>,
}

impl<S, X> Sim for Recording<'_, S, X>
where
    S: Sim,
    X: Fn(&Observation) -> Vec<f64>,
{
    fn observe(&mut self) -> Observation {
        let observation = self.inner.observe();
        self.last = Some((self.extract)(&observation));
        observation
    }

    fn legal_actions(&mut self) -> Vec<ActionId> {
        self.inner.legal_actions()
    }

    fn step(&mut self, action: ActionId) -> StepResult {
        self.rows.push(self.last.take().unwrap_or_default());
        self.inner.step(action)
    }

    fn reset(&mut self, seed: u64) {
        self.rows.clear();
        self.last = None;
        self.inner.reset(seed);
    }
}

/// Probe `params` greedily on `seeds`.
pub fn probe_argmax_values<S, F, X>(
    params: &[ParamRow],
    seeds: &[u64],
    max_steps: usize,
    pool: &rayon::ThreadPool,
    make: &F,
    extract: &X,
) -> Result<Vec<ProbeEpisode>, MlpError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
    X: Fn(&Observation) -> Vec<f64> + Sync,
{
    let policy = CpuPolicy::from_params(params)?;
    pool.install(|| {
        seeds
            .par_iter()
            .map(|seed| {
                let mut sim = Recording {
                    inner: make(*seed),
                    extract,
                    last: None,
                    rows: Vec::new(),
                };
                let run = run_episode(&mut sim, &policy, *seed, max_steps, Selection::Argmax, false)?;
                if sim.rows.len() != run.samples.len() {
                    return Err(MlpError::Config(format!(
                        "probe misaligned on seed {seed}: {} recorded rows for {} steps",
                        sim.rows.len(),
                        run.samples.len()
                    )));
                }
                let decisions = run
                    .samples
                    .iter()
                    .zip(sim.rows)
                    .map(|(sample, extra)| ProbeDecision {
                        round: sample.round,
                        value: sample.value,
                        forced: sample.forced,
                        token: sample.chosen_token.clone(),
                        extra,
                    })
                    .collect();
                Ok(ProbeEpisode {
                    seed: *seed,
                    won: run.won,
                    lost: run.lost,
                    truncated: run.truncated,
                    rounds: run.rounds,
                    line_count: run.line_count,
                    terminal_reward: run.terminal_reward,
                    decisions,
                })
            })
            .collect::<Result<Vec<_>, MlpError>>()
    })
}