//! Evaluating an MLP checkpoint.
//!
//! The eval log is JSON lines with its own `kind` names (`mlp-episode`, `mlp-summary`), so a file
//! written here can never be mistaken for a linear-lane log by `or-ordr-cli status`, which reads
//! `kind: "summary"` and its `feature_schema` provenance. The metrics are the same map facts the
//! linear lane logs: win, loss, truncated, rounds reached, and the unit-count-0 clear
//! (`win and len(line) == 0`), which is what the promotion threshold is stated in.

use std::collections::BTreeMap;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use or_ordr_core::episode::Difficulty;
use or_ordr_learn::eval::Selection;
use or_ordr_learn::DifficultyLabel;
use or_ordr_learn::{requirement_threshold, Sim};

use crate::net::{CpuPolicy, ParamRow};
use crate::ppo::run_episode;
use crate::{Checkpoint, MlpError};

/// What to evaluate.
#[derive(Debug, Clone, PartialEq)]
pub struct EvalSpec {
    pub difficulty: Difficulty,
    /// Episode mode the eval drives (`"off"` or `"isekai"`), recorded in the JSONL log.
    pub mode: String,
    pub seed_start: u64,
    pub episodes: usize,
    pub max_steps: usize,
    pub selection: Selection,
}

/// One episode's map outcome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MlEpisodeReport {
    pub seed: u64,
    pub win: bool,
    pub lost: bool,
    pub truncated: bool,
    pub rounds: u32,
    pub steps: usize,
    pub line_count: f64,
    /// The episode's terminal return: `+1` for a clear, a defeat paid by its depth (`-1` at round 0
    /// to `-0.2` at round 66, `ppo::defeat_reward`; every defeat is still below every clear), and
    /// `0.0` for a truncated episode.
    pub reward: f64,
    /// `win and len(line) == 0`: the linear lane's promotion unit.
    pub unit_count_zero: bool,
    /// Steps the map's round clock played instead of a policy choice (the argmax stall guard).
    /// A guard step is why a round moved, so an eval that needed one is telling its reader that the
    /// policy itself could not leave that round — measured, not inferred.
    pub forced_advances: usize,
    /// Steps the free-action guard took instead of the policy's own greedy choice
    /// (`or-ordr-learn/src/stall.rs`): the third take of one token at one state key in a round. A
    /// high count is the measured shape of a greedy loop that is not the round clock's business.
    #[serde(default)]
    pub guard_steps: usize,
    /// How many of `guard_steps` removed a 창고 `store:N` / `take:N` round trip inside one round (or
    /// a second `Ao` flip from one state key): the shape run #44262291808's dump asked for.
    #[serde(default)]
    pub reversal_blocks: usize,
    /// The actions the run actually took, in order (only written when `--dump-actions` asked).
    pub actions: Vec<String>,
    /// One flag per action in `actions`: true where that step was the clock's, not the policy's.
    pub forced: Vec<bool>,
    /// Final army unit counts at episode end (`rawcode -> count`), for direct composition audit.
    #[serde(default)]
    pub final_army: BTreeMap<String, usize>,
}

/// The whole evaluation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalReport {
    pub device: String,
    pub difficulty: String,
    pub difficulty_id: u8,
    /// Episode mode the eval drove (`"off"` or `"isekai"`).
    #[serde(default)]
    pub mode: String,
    pub selection: String,
    pub seed_start: u64,
    pub episodes: usize,
    pub wins: usize,
    pub losses: usize,
    pub truncated: usize,
    pub clears: usize,
    pub clear_rate: f64,
    pub win_rate: f64,
    pub mean_rounds: f64,
    pub threshold: f64,
    pub passes_threshold: bool,
    /// Inherited from the evaluated checkpoint's provenance (`--allow-unordered`).
    #[serde(default)]
    pub unordered: bool,
    /// Inherited from the evaluated checkpoint's provenance (`--allow-open-gates`).
    #[serde(default)]
    pub diagnostic_only: bool,
    /// Sum of the rows' clock plays: 0 means every step of every episode was a policy decision.
    pub forced_advances: usize,
    /// Sum of the rows' free-action guard steps.
    #[serde(default)]
    pub guard_steps: usize,
    /// Sum of the rows' 창고 round-trip removals (part of `guard_steps`).
    #[serde(default)]
    pub reversal_blocks: usize,
    pub rows: Vec<MlEpisodeReport>,
}

impl EvalReport {
    /// JSON lines: one `mlp-episode` row per episode, then one `mlp-summary` row.
    pub fn to_jsonl(&self) -> Result<String, MlpError> {
        let mut out = String::new();
        for row in &self.rows {
            out.push_str(&serde_json::to_string(&serde_json::json!({
                "kind": "mlp-episode",
                "schema": 1,
                "backend": "ordr",
                "difficulty": self.difficulty,
                "difficulty_id": self.difficulty_id,
                "mode": self.mode,
                "selection": self.selection,
                "device": self.device,
                "seed": row.seed,
                "win": row.win,
                "lost": row.lost,
                "truncated": row.truncated,
                "rounds": row.rounds,
                "steps": row.steps,
                "line_count": row.line_count,
                "reward": row.reward,
                "unit_count_zero": row.unit_count_zero,
                "forced_advances": row.forced_advances,
                "guard_steps": row.guard_steps,
                "reversal_blocks": row.reversal_blocks,
                "actions": row.actions,
                "forced": row.forced,
                "final_army": row.final_army,
            }))?);
            out.push('\n');
        }
        out.push_str(&serde_json::to_string(&serde_json::json!({
            "kind": "mlp-summary",
            "schema": 1,
            "backend": "ordr",
            "difficulty": self.difficulty,
            "difficulty_id": self.difficulty_id,
            "mode": self.mode,
            "selection": self.selection,
            "device": self.device,
            "seed_start": self.seed_start,
            "episodes": self.episodes,
            "wins": self.wins,
            "losses": self.losses,
            "truncated": self.truncated,
            "clears": self.clears,
            "clear_rate": self.clear_rate,
            "win_rate": self.win_rate,
            "mean_rounds": self.mean_rounds,
            "threshold": self.threshold,
            "passes_threshold": self.passes_threshold,
            "unordered": self.unordered,
            "diagnostic_only": self.diagnostic_only,
            "forced_advances": self.forced_advances,
            "guard_steps": self.guard_steps,
            "reversal_blocks": self.reversal_blocks,
        }))?);
        out.push('\n');
        Ok(out)
    }
}

/// Evaluate a checkpoint on the given seeds, in parallel, and keep the rows in seed order.
pub fn run_eval<S, F>(
    checkpoint: &Checkpoint,
    spec: &EvalSpec,
    pool: &rayon::ThreadPool,
    device: &str,
    keep_actions: bool,
    make: F,
) -> Result<EvalReport, MlpError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    if spec.episodes == 0 {
        return Err(MlpError::Config("--episodes must be >= 1".to_owned()));
    }
    if spec.max_steps == 0 {
        return Err(MlpError::Config("--max-steps must be >= 1".to_owned()));
    }
    checkpoint.validate()?;
    let params: Vec<ParamRow> = checkpoint.params.clone();
    // One immutable CPU policy for the whole band: an eval no longer rebuilds the network once per
    // episode (`CpuPolicy` is plain `Vec<f32>`, so `&CpuPolicy` crosses into `par_iter`).
    let policy = CpuPolicy::from_params(&params)?;
    let seeds: Vec<u64> = (spec.seed_start..spec.seed_start + spec.episodes as u64).collect();
    let rows: Vec<MlEpisodeReport> = pool.install(|| {
        seeds
            .par_iter()
            .map(|seed| {
                let mut sim = make(*seed);
                let run = run_episode(&mut sim, &policy, *seed, spec.max_steps, spec.selection, false)?;
                let final_army: BTreeMap<String, usize> = sim
                    .observe()
                    .army_counts()
                    .into_iter()
                    .map(|(raw, count)| (raw, count as usize))
                    .collect();
                let actions = if keep_actions {
                    run.samples
                        .iter()
                        .map(|sample| sample.chosen_token.clone())
                        .collect()
                } else {
                    Vec::new()
                };
                let forced = if keep_actions {
                    run.samples.iter().map(|sample| sample.forced).collect()
                } else {
                    Vec::new()
                };
                Ok(MlEpisodeReport {
                    seed: *seed,
                    win: run.won,
                    lost: run.lost,
                    truncated: run.truncated,
                    rounds: run.rounds,
                    steps: run.steps,
                    line_count: run.line_count,
                    reward: run.terminal_reward,
                    unit_count_zero: run.won && run.line_count == 0.0,
                    forced_advances: run.forced_advances,
                    guard_steps: run.guard_steps,
                    reversal_blocks: run.reversal_blocks,
                    actions,
                    forced,
                    final_army,
                })
            })
            .collect::<Result<Vec<_>, MlpError>>()
    })?;

    let episodes = rows.len();
    let wins = rows.iter().filter(|row| row.win).count();
    let losses = rows.iter().filter(|row| row.lost).count();
    let truncated = rows.iter().filter(|row| row.truncated).count();
    let clears = rows.iter().filter(|row| row.unit_count_zero).count();
    let mean_rounds = if episodes == 0 {
        0.0
    } else {
        rows.iter().map(|row| f64::from(row.rounds)).sum::<f64>() / episodes as f64
    };
    let threshold = requirement_threshold(spec.difficulty as u8);
    let clear_rate = if episodes == 0 {
        0.0
    } else {
        clears as f64 / episodes as f64
    };
    Ok(EvalReport {
        device: device.to_owned(),
        difficulty: spec.difficulty.stage_label().to_owned(),
        difficulty_id: spec.difficulty as u8,
        mode: spec.mode.clone(),
        selection: match spec.selection {
            Selection::Argmax => "argmax",
            Selection::Sample => "sample",
        }
        .to_owned(),
        seed_start: spec.seed_start,
        episodes,
        wins,
        losses,
        truncated,
        clears,
        clear_rate,
        win_rate: if episodes == 0 {
            0.0
        } else {
            wins as f64 / episodes as f64
        },
        mean_rounds,
        threshold,
        passes_threshold: clear_rate >= threshold,
        unordered: checkpoint.provenance.unordered,
        diagnostic_only: checkpoint.provenance.diagnostic_only,
        forced_advances: rows.iter().map(|row| row.forced_advances).sum(),
        guard_steps: rows.iter().map(|row| row.guard_steps).sum(),
        reversal_blocks: rows.iter().map(|row| row.reversal_blocks).sum(),
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use or_ordr_learn::{ActionId, Observation, StepInfo, StepResult};

    struct Clears;
    impl Sim for Clears {
        fn observe(&mut self) -> Observation {
            Observation {
                army: vec!["H091".to_owned(), "H091".to_owned(), "h03M".to_owned()],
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
                info: StepInfo {
                    accepted: true,
                    won: true,
                    lost: false,
                },
            }
        }
        fn reset(&mut self, _seed: u64) {}
    }

    #[test]
    fn a_perfect_run_logs_every_seed_and_passes_the_threshold() {
        let policy = CpuPolicy::fresh().expect("policy");
        let checkpoint = Checkpoint::new(
            policy.params(),
            crate::net::TrainProvenance::now("eval-test"),
        );
        let spec = EvalSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seed_start: 3000,
            episodes: 4,
            max_steps: 8,
            selection: Selection::Argmax,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .expect("pool");
        let report = run_eval(&checkpoint, &spec, &pool, "cpu (ndarray)", false, |_seed| {
            Clears
        })
        .expect("eval");
        assert_eq!(report.episodes, 4);
        assert_eq!(report.wins, 4);
        assert_eq!(report.clears, 4);
        assert!((report.clear_rate - 1.0).abs() < 1e-12);
        assert!(report.passes_threshold);
        assert_eq!(report.rows.first().map(|row| row.seed), Some(3000));
        let jsonl = report.to_jsonl().expect("jsonl");
        assert_eq!(jsonl.lines().count(), 5);
        assert!(jsonl.lines().last().unwrap().contains("mlp-summary"));
        for line in jsonl.lines() {
            let value: serde_json::Value = serde_json::from_str(line).expect("json");
            assert!(value["kind"].as_str().unwrap().starts_with("mlp-"));
            // Zero, because the only legal action is `advance` and the episode ends on it — but the
            // field has to be there: a reader has to be able to tell a policy's own play from a
            // round the map's clock had to play.
            assert_eq!(value["forced_advances"], serde_json::json!(0));
            assert_eq!(value["mode"], serde_json::json!("off"));
            if value["kind"] == "mlp-episode" {
                assert_eq!(
                    value["final_army"],
                    serde_json::json!({ "H091": 2, "h03M": 1 })
                );
            } else {
                assert_eq!(value["unordered"], serde_json::json!(false));
                assert_eq!(value["diagnostic_only"], serde_json::json!(false));
            }
        }
    }

    #[test]
    fn an_empty_seed_list_is_refused() {
        let policy = CpuPolicy::fresh().expect("policy");
        let checkpoint = Checkpoint::new(
            policy.params(),
            crate::net::TrainProvenance::now("eval-test"),
        );
        let spec = EvalSpec {
            difficulty: Difficulty::Easy,
            mode: "off".to_owned(),
            seed_start: 3000,
            episodes: 0,
            max_steps: 8,
            selection: Selection::Sample,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let error = run_eval(&checkpoint, &spec, &pool, "cpu", false, |_seed| Clears).unwrap_err();
        assert!(matches!(error, MlpError::Config(_)));
    }

    #[test]
    fn eval_report_preserves_checkpoint_lineage_and_final_army() {
        let policy = CpuPolicy::fresh().expect("policy");
        let mut prov = crate::net::TrainProvenance::now("eval-lineage-test");
        prov.mode = "isekai".to_owned();
        prov.unordered = true;
        prov.diagnostic_only = true;
        let checkpoint = Checkpoint::new(policy.params(), prov);
        let spec = EvalSpec {
            difficulty: Difficulty::God,
            mode: "isekai".to_owned(),
            seed_start: 3000,
            episodes: 2,
            max_steps: 8,
            selection: Selection::Argmax,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let report =
            run_eval(&checkpoint, &spec, &pool, "cpu (ndarray)", false, |_| Clears).expect("eval");
        assert_eq!(report.mode, "isekai");
        assert!(report.unordered);
        assert!(report.diagnostic_only);
        assert_eq!(report.rows[0].final_army.get("H091"), Some(&2));
        assert_eq!(report.rows[0].final_army.get("h03M"), Some(&1));
        let jsonl = report.to_jsonl().expect("jsonl");
        let last: serde_json::Value =
            serde_json::from_str(jsonl.lines().last().unwrap()).expect("summary json");
        assert_eq!(last["backend"], serde_json::json!("ordr"));
        assert_eq!(last["mode"], serde_json::json!("isekai"));
        assert_eq!(last["unordered"], serde_json::json!(true));
        assert_eq!(last["diagnostic_only"], serde_json::json!(true));
    }
}
