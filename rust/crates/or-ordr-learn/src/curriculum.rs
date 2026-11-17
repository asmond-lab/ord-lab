//! The six-stage curriculum ladder, ported from `ordr/curriculum.py`.
//!
//! Ladder order is the map's own picker: `EASY -> NORMAL -> HARD -> HELL -> GOD(이세계) ->
//! NIGHTMARE(이세계)` (`ordr/curriculum.py:5`). `이세계` is a start-of-game mode (`ordr/env.py:42`),
//! not a seventh difficulty, so the ladder is six rungs and the last two carry the mode label.
//!
//! A stage may promote only when its unit-count-0 clear rate on the holdout seeds is `>= 0.90`
//! **and** no action family is still open at that stage. Every gate starts with
//! [`Preflight::require_eval_ready`]; there is no path into a stage that skips it. The gap set itself
//! comes from [`or_ordr_core::audit::family_gaps_for`] - the 65-family catalog with the newest
//! evidence. This module keeps no family list of its own, so the learner cannot drift from the
//! simulator's census.
//!
//! # Unit-count-0
//!
//! The map's ending handler (`uBt`, `:71648`) announces `유닛 카운트 0` when
//! `qp[ZBt]==0` and the slot is still playing. `qp` is a one-time copy of the line count `iv`,
//! written only on entering round 65 (`:62327 if ffo==65 then`, `:62332 set qp[t0o]=iv[t0o]`).
//! Below round 65 `qp` stays at its reset default 0, so the literal test is vacuously true for
//! every winner; easy clears on entering round 41 and normal on round 50. The strict reading is
//! therefore **a win with `line_count == 0`** ([`unit_count_zero`]); the literal `qp == 0` reading
//! remains available as [`unit_count_zero_map`] for callers that need it.
//!
//! Reward is win/loss only. Nothing here reads a reward, shapes it, or scores rounds, gold or unit
//! count; `evaluate_stage` returns counts, never a return.

use std::ops::Range;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use or_ordr_core::audit::{self, Mode as FidelityMode};
use or_ordr_core::episode::Difficulty;

/// The objective's promotion bar.
pub const THRESHOLD: f64 = 0.90;
/// Holdout start: the first seed of the final-judgement band (FOUNDATION 2026-11-15).
pub const HOLDOUT_START: u64 = 3000;
/// Holdout end (exclusive): the 20-seed holdout, `3000..=3019`.
pub const HOLDOUT_END_EXCLUSIVE: u64 = 3020;
/// `3000..=3019`: the 20 final-judgement holdout seeds.
///
/// History: 500..=519 was consumed by the planner runs, and 600..=699 was then used for repeated
/// evaluation and model selection (`INVALID-EVIDENCE.md`, 2026-11-15), so both are contaminated.
/// The holdout is read once per promotion decision; model selection uses [`SELECTION_SPLIT`].
pub const HOLDOUT_SEEDS: [u64; 20] = [
    3000, 3001, 3002, 3003, 3004, 3005, 3006, 3007, 3008, 3009, 3010, 3011, 3012, 3013, 3014,
    3015, 3016, 3017, 3018, 3019,
];
/// Seeds that may never be trained, selected or judged on: the legacy band `0..300`, the
/// planner/selection-contaminated `500..700`, and the old held-out final band `10000..10300`.
pub const FORBIDDEN_SEED_RANGES: [Range<u64>; 3] = [0..300, 500..700, 10000..10300];
/// Evaluation split for promotion: exactly the holdout band `3000..3020`.
///
/// `run_curriculum`/`evaluate_stage` only accept seeds from here, so a promotion number can only
/// come from the holdout.
pub const VALIDATION_SPLIT: Range<u64> = HOLDOUT_START..HOLDOUT_END_EXCLUSIVE;
/// Model-selection split `4000..4020`: choose between checkpoints here, never on the holdout and
/// never on training seeds. Not promotion evidence.
pub const SELECTION_SPLIT: Range<u64> = 4000..4020;
/// Train split `2000..3000`: the only seeds a training run may roll out or score candidates on.
pub const TRAIN_SPLIT: Range<u64> = 2000..3000;
/// Gate entry name recorded with every preflight call.
pub const ENTRY: &str = "curriculum.require_stage_ready";
/// Isekai scoping for the preflight (`ordr/curriculum.py:58`); the player-7 board is mode `isekai` only.
pub const MODE: &str = "off";

/// Citation of the literal unit-count-0 test in the map.
pub const UCZ_ENDING_SITE: &str = ":71648";
pub const UCZ_SNAPSHOT_ROUND_SITE: &str = ":62327";
pub const UCZ_SNAPSHOT_WRITE_SITE: &str = ":62332";
pub const UCZ_ENDING_SCRIPT: &str =
    "if CO[ZBt] and qp[ZBt]==0 and GetPlayerSlotState(Player(ZBt))==PLAYER_SLOT_STATE_PLAYING";
pub const UCZ_ENDING_TEXT: &str = "유닛 카운트 0";

/// One rung of the curriculum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum Stage {
    Easy = 1,
    Normal = 2,
    Hard = 3,
    Hell = 4,
    God = 5,
    Nightmare = 6,
}

impl Stage {
    pub const LADDER: [Stage; 6] = [
        Stage::Easy,
        Stage::Normal,
        Stage::Hard,
        Stage::Hell,
        Stage::God,
        Stage::Nightmare,
    ];

    pub const fn difficulty(self) -> Difficulty {
        match self {
            Self::Easy => Difficulty::Easy,
            Self::Normal => Difficulty::Normal,
            Self::Hard => Difficulty::Hard,
            Self::Hell => Difficulty::Hell,
            Self::God => Difficulty::God,
            Self::Nightmare => Difficulty::Nightmare,
        }
    }

    pub fn from_difficulty(difficulty: Difficulty) -> Self {
        match difficulty {
            Difficulty::Easy => Self::Easy,
            Difficulty::Normal => Self::Normal,
            Difficulty::Hard => Self::Hard,
            Difficulty::Hell => Self::Hell,
            Difficulty::God => Self::God,
            Difficulty::Nightmare => Self::Nightmare,
        }
    }

    /// Zero-based ladder position.
    pub const fn index(self) -> usize {
        self as usize - 1
    }

    pub const fn next(self) -> Option<Stage> {
        match self {
            Self::Easy => Some(Self::Normal),
            Self::Normal => Some(Self::Hard),
            Self::Hard => Some(Self::Hell),
            Self::Hell => Some(Self::God),
            Self::God => Some(Self::Nightmare),
            Self::Nightmare => None,
        }
    }

    /// The map's own label, with the `(이세계)` mode suffix on the last two rungs.
    pub const fn korean_label(self) -> &'static str {
        match self {
            Self::Easy => "쉬움",
            Self::Normal => "보통",
            Self::Hard => "어려움",
            Self::Hell => "지옥",
            Self::God => "신(이세계)",
            Self::Nightmare => "악몽(이세계)",
        }
    }
}

/// The map's Korean label for a difficulty (the ladder's `(이세계)` suffix included).
pub trait DifficultyLabel {
    fn stage_label(self) -> &'static str;
}

impl DifficultyLabel for Difficulty {
    fn stage_label(self) -> &'static str {
        Stage::from_difficulty(self).korean_label()
    }
}

/// Preflight purpose: `'train'` or `'eval'`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Purpose {
    Train,
    Eval,
}

/// Fidelity of one action family.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fidelity {
    Full,
    Partial,
    EngineApprox,
    Other(String),
}

impl Fidelity {
    pub fn is_full(&self) -> bool {
        matches!(self, Self::Full)
    }
}

/// An action family that is not full at a difficulty, with what remains in scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyGap {
    pub stable_id: String,
    pub fidelity: Fidelity,
    pub remaining: Vec<String>,
}

/// The preflight refusal (`eval_preflight.PreflightRefused`).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{reason}")]
pub struct PreflightRefused {
    pub reason: String,
}

impl PreflightRefused {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }
}

/// The simulator lane owns the production-reset probe; the learner only asks.
///
/// [`ClosedPreflight`] is the fail-closed default: it refuses every entry, so an unwired simulator
/// cannot silently train or evaluate. Action-family fidelity is NOT part of this trait any more:
/// it comes from [`audit_stage_gaps`], which reads the Rust catalog.
pub trait Preflight {
    fn require_eval_ready(
        &self,
        entry: &str,
        purpose: Purpose,
        difficulty: Difficulty,
    ) -> Result<(), PreflightRefused>;
}

/// Refuses everything. The only honest default until the action-family audit is ported.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClosedPreflight;

impl Preflight for ClosedPreflight {
    fn require_eval_ready(
        &self,
        entry: &str,
        purpose: Purpose,
        difficulty: Difficulty,
    ) -> Result<(), PreflightRefused> {
        Err(PreflightRefused::new(format!(
            "{entry} ({purpose:?}) refused: the action-family preflight is not wired; \
             refusing to train or evaluate {}",
            difficulty.stage_label()
        )))
    }
}

/// The wired preflight: the action-family gate is [`or_ordr_core::audit::require_eval_ready`].
///
/// This is the default non-[`ClosedPreflight`] path ([`default_preflight`]). It adds only the
/// learner's entry/purpose label; the gap decision, the fail-closed catalog check and the mode
/// scoping stay in the simulator crate, so the learner cannot drift from the audit.
#[derive(Debug, Clone, Copy, Default)]
pub struct AuditPreflight;

impl Preflight for AuditPreflight {
    fn require_eval_ready(
        &self,
        entry: &str,
        purpose: Purpose,
        difficulty: Difficulty,
    ) -> Result<(), PreflightRefused> {
        audit::require_eval_ready(difficulty, FidelityMode::Off).map_err(|error| {
            PreflightRefused::new(format!("{entry} ({purpose:?}) refused: {error}"))
        })
    }
}

/// The non-closed default: a caller that has the simulator wires this one.
pub fn default_preflight() -> AuditPreflight {
    AuditPreflight
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CurriculumError {
    #[error("preflight refused: {0}")]
    Preflight(#[from] PreflightRefused),
    #[error("{}: {} action families not full: {:?}", .stage.stage_label(), .gaps.len(), .gaps)]
    NotReady {
        stage: Difficulty,
        gaps: Vec<FamilyGap>,
    },
    #[error("{}: refused - above the covered frontier ({:?})", .stage.stage_label(), .frontier.map(|difficulty| difficulty.stage_label()))]
    AboveFrontier {
        stage: Difficulty,
        frontier: Option<Difficulty>,
    },
    #[error("a stage needs at least one holdout seed")]
    NoSeeds,
    #[error("seed {seed} is in a contaminated/held-out range or the wrong split: {reason}")]
    BadSeed { seed: u64, reason: String },
    #[error("episodes must be >= 1, got {0}")]
    BadEpisodeCount(usize),
    #[error("max_stages must be >= 1, got {0}")]
    BadMaxStages(usize),
}

/// One seed's structural outcome; no reward, no shaping.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpisodeOutcome {
    pub seed: u64,
    pub win: bool,
    pub lost: bool,
    pub rounds: u32,
    /// `env.line` length at the end of the run.
    pub final_count: u32,
    /// `env.result().ucz_strict`: `win and len(env.line) == 0`.
    pub ucz_strict: bool,
}

impl EpisodeOutcome {
    /// Win with an empty line.
    pub fn unit_count_zero(&self) -> bool {
        self.win && self.ucz_strict
    }
}

/// Aggregated result of [`evaluate_stage`]. Contains no reward term.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageEvaluation {
    pub difficulty: Difficulty,
    pub seeds: Vec<u64>,
    pub n: usize,
    pub clears: usize,
    pub ucz_rate: f64,
    pub mean_rounds: f64,
    pub per_seed: Vec<SeedRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeedRow {
    pub seed: u64,
    pub win: bool,
    pub unit_count_zero: bool,
    pub rounds: u32,
}

/// One rung's record in [`run_curriculum`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageRecord {
    pub difficulty: Difficulty,
    pub ready: bool,
    pub evaluation: Option<StageEvaluation>,
    pub promoted: bool,
    pub refusal: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurriculumOutcome {
    pub stages: Vec<StageRecord>,
    pub promoted: Vec<Difficulty>,
    pub stopped_at: Option<Difficulty>,
    pub holdout_seeds: Vec<u64>,
}

/// Strict reading: a WIN with `line_count == 0`. Uses the result's `ucz_strict` flag, exactly like
/// `curriculum.unit_count_zero` when the result carries one.
pub fn unit_count_zero(outcome: &EpisodeOutcome) -> bool {
    outcome.unit_count_zero()
}

/// Live-env shape: `not lost and r >= end_round and len(line) == 0`.
pub fn unit_count_zero_live(lost: bool, round: u32, end_round: u32, line_len: usize) -> bool {
    !lost && round >= end_round && line_len == 0
}

/// The literal `qp == 0` reading (`rules.unit_count_zero_map`), kept separately. Meaningful only at
/// round 65+; below it, `qp` is still the reset default for every winner.
pub fn unit_count_zero_map(qp: u32) -> bool {
    qp == 0
}

/// Forbidden-range and split validation (`autonomous_rl.validate_seeds`).
pub fn validate_seeds(
    seeds: &[u64],
    split: Option<&Range<u64>>,
) -> Result<Vec<u64>, CurriculumError> {
    for seed in seeds {
        if FORBIDDEN_SEED_RANGES
            .iter()
            .any(|range| range.contains(seed))
        {
            return Err(CurriculumError::BadSeed {
                seed: *seed,
                reason: "contaminated range 0..300, 500..700 or 10000..10300".to_owned(),
            });
        }
        if let Some(split) = split {
            if !split.contains(seed) {
                return Err(CurriculumError::BadSeed {
                    seed: *seed,
                    reason: format!("outside {split:?}"),
                });
            }
        }
    }
    Ok(seeds.to_vec())
}

/// Map the Rust catalog's fidelity onto the learner's view.
fn catalog_fidelity(fidelity: audit::Fidelity) -> Fidelity {
    match fidelity {
        audit::Fidelity::Full => Fidelity::Full,
        audit::Fidelity::Partial => Fidelity::Partial,
        audit::Fidelity::EngineApprox => Fidelity::EngineApprox,
        audit::Fidelity::Alias => Fidelity::Other("alias".to_owned()),
    }
}

/// The learner-side gap set, read from the single source of truth:
/// [`or_ordr_core::audit::family_gaps_for`] with `Mode::Off` (the curriculum runs dx off).
pub fn audit_stage_gaps(difficulty: Difficulty) -> Vec<FamilyGap> {
    let families = audit::catalog();
    audit::family_gaps_for(difficulty, FidelityMode::Off)
        .into_iter()
        .filter_map(|id| {
            let family = families.iter().find(|family| family.id == id)?;
            Some(FamilyGap {
                stable_id: family.id.to_owned(),
                fidelity: catalog_fidelity(family.fidelity),
                remaining: family.remaining_unmodelled.clone(),
            })
        })
        .collect()
}

/// `curriculum.stage_gaps`: families not full at this difficulty, from the audit catalog.
pub fn stage_gaps(difficulty: Difficulty) -> Vec<FamilyGap> {
    audit_stage_gaps(difficulty)
}

/// Highest stage reachable by covering the ladder in order (a contiguous prefix), or `None`.
pub fn frontier_with<F>(mut gaps_for: F) -> Option<Difficulty>
where
    F: FnMut(Difficulty) -> Vec<FamilyGap>,
{
    let mut best = None;
    for difficulty in Difficulty::ALL {
        if !gaps_for(difficulty).is_empty() {
            break;
        }
        best = Some(difficulty);
    }
    best
}

pub fn frontier() -> Option<Difficulty> {
    frontier_with(stage_gaps)
}

fn require_at_or_below_frontier<F>(
    difficulty: Difficulty,
    mut gaps_for: F,
) -> Result<(), CurriculumError>
where
    F: FnMut(Difficulty) -> Vec<FamilyGap>,
{
    let top = frontier_with(&mut gaps_for);
    if top.is_none_or(|top| difficulty > top) {
        return Err(CurriculumError::AboveFrontier {
            stage: difficulty,
            frontier: top,
        });
    }
    Ok(())
}

/// Raise unless this stage has zero open gaps. The preflight call is the first statement, exactly
/// like the oracle, and its refusal propagates unchanged. The gap set is the Rust catalog's.
pub fn require_stage_ready<P: Preflight + ?Sized>(
    preflight: &P,
    difficulty: Difficulty,
) -> Result<(), CurriculumError> {
    require_stage_ready_with_gaps(preflight, difficulty, stage_gaps)
}

/// The gate over an explicit gap source. The public entry always passes [`stage_gaps`] (the Rust
/// catalog); tests inject a per-stage map so the ladder arithmetic stays exercisable.
fn require_stage_ready_with_gaps<P, F>(
    preflight: &P,
    difficulty: Difficulty,
    gaps_for: F,
) -> Result<(), CurriculumError>
where
    P: Preflight + ?Sized,
    F: Fn(Difficulty) -> Vec<FamilyGap>,
{
    preflight.require_eval_ready(ENTRY, Purpose::Train, difficulty)?;
    let gaps = gaps_for(difficulty);
    if !gaps.is_empty() {
        return Err(CurriculumError::NotReady {
            stage: difficulty,
            gaps,
        });
    }
    require_at_or_below_frontier(difficulty, gaps_for)
}

/// Promotion rule: a next stage exists, no gap is open, and the rate clears the threshold.
pub fn can_promote(
    difficulty: Difficulty,
    ucz_rate: f64,
    gaps: &[FamilyGap],
    threshold: f64,
) -> bool {
    if Stage::from_difficulty(difficulty) == Stage::Nightmare {
        return false;
    }
    if !gaps.is_empty() {
        return false;
    }
    ucz_rate >= threshold
}

/// Evaluate one stage over holdout seeds. Seeds are validated and the gate is run before any
/// episode; the runner is injectable for tests only.
pub fn evaluate_stage<P: Preflight + ?Sized>(
    preflight: &P,
    difficulty: Difficulty,
    seeds: &[u64],
    episodes: Option<usize>,
    runner: &mut dyn FnMut(u64, Difficulty) -> EpisodeOutcome,
) -> Result<StageEvaluation, CurriculumError> {
    evaluate_stage_gated(preflight, difficulty, seeds, episodes, runner, stage_gaps)
}

fn evaluate_stage_gated<P, F>(
    preflight: &P,
    difficulty: Difficulty,
    seeds: &[u64],
    episodes: Option<usize>,
    runner: &mut dyn FnMut(u64, Difficulty) -> EpisodeOutcome,
    gaps_for: F,
) -> Result<StageEvaluation, CurriculumError>
where
    P: Preflight + ?Sized,
    F: Fn(Difficulty) -> Vec<FamilyGap>,
{
    let mut seeds = validate_seeds(seeds, Some(&VALIDATION_SPLIT))?;
    if let Some(episodes) = episodes {
        if episodes < 1 {
            return Err(CurriculumError::BadEpisodeCount(episodes));
        }
        seeds.truncate(episodes);
    }
    if seeds.is_empty() {
        return Err(CurriculumError::NoSeeds);
    }
    require_stage_ready_with_gaps(preflight, difficulty, &gaps_for)?;

    let mut rows = Vec::with_capacity(seeds.len());
    for seed in seeds.iter().copied() {
        let outcome = runner(seed, difficulty);
        rows.push(SeedRow {
            seed,
            win: outcome.win,
            unit_count_zero: unit_count_zero(&outcome),
            rounds: outcome.rounds,
        });
    }
    let n = rows.len();
    let clears = rows.iter().filter(|row| row.unit_count_zero).count();
    let mean_rounds = rows.iter().map(|row| f64::from(row.rounds)).sum::<f64>() / n as f64;
    Ok(StageEvaluation {
        difficulty,
        seeds,
        n,
        clears,
        ucz_rate: clears as f64 / n as f64,
        mean_rounds,
        per_seed: rows,
    })
}

/// Walk the ladder from EASY. Never trains across a gap: an ungated or above-frontier stage is
/// recorded with its refusal reason and the walk ends, with no episode run there.
pub fn run_curriculum<P: Preflight + ?Sized>(
    preflight: &P,
    holdout_seeds: &[u64],
    max_stages: Option<usize>,
    runner: &mut dyn FnMut(u64, Difficulty) -> EpisodeOutcome,
) -> Result<CurriculumOutcome, CurriculumError> {
    run_curriculum_gated(preflight, holdout_seeds, max_stages, runner, stage_gaps)
}

fn run_curriculum_gated<P, F>(
    preflight: &P,
    holdout_seeds: &[u64],
    max_stages: Option<usize>,
    runner: &mut dyn FnMut(u64, Difficulty) -> EpisodeOutcome,
    gaps_for: F,
) -> Result<CurriculumOutcome, CurriculumError>
where
    P: Preflight + ?Sized,
    F: Fn(Difficulty) -> Vec<FamilyGap>,
{
    let seeds = validate_seeds(holdout_seeds, Some(&VALIDATION_SPLIT))?;
    if seeds.is_empty() {
        return Err(CurriculumError::NoSeeds);
    }
    let stages: Vec<Difficulty> = if let Some(max_stages) = max_stages {
        if max_stages < 1 {
            return Err(CurriculumError::BadMaxStages(max_stages));
        }
        Difficulty::ALL[..max_stages.min(Difficulty::ALL.len())].to_vec()
    } else {
        Difficulty::ALL.to_vec()
    };

    let mut records = Vec::new();
    let mut promoted = Vec::new();
    let mut stopped_at = None;

    for (index, difficulty) in stages.iter().copied().enumerate() {
        let mut record = StageRecord {
            difficulty,
            ready: false,
            evaluation: None,
            promoted: false,
            refusal: None,
        };
        match require_stage_ready_with_gaps(preflight, difficulty, &gaps_for).and_then(|()| {
            record.ready = true;
            evaluate_stage_gated(preflight, difficulty, &seeds, None, runner, &gaps_for)
        }) {
            Ok(evaluation) => {
                record.evaluation = Some(evaluation);
                let gaps = gaps_for(difficulty);
                let rate = record
                    .evaluation
                    .as_ref()
                    .map(|evaluation| evaluation.ucz_rate)
                    .unwrap_or(0.0);
                let advance =
                    can_promote(difficulty, rate, &gaps, THRESHOLD) && index + 1 < stages.len();
                record.promoted = advance;
                records.push(record);
                if !advance {
                    stopped_at = Some(difficulty);
                    break;
                }
                promoted.push(difficulty);
            }
            Err(error) => {
                record.refusal = Some(error.to_string());
                records.push(record);
                stopped_at = Some(difficulty);
                break;
            }
        }
    }
    if stopped_at.is_none() {
        stopped_at = records.last().map(|record| record.difficulty);
    }

    Ok(CurriculumOutcome {
        stages: records,
        promoted,
        stopped_at,
        holdout_seeds: seeds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn open(stable_id: &str) -> FamilyGap {
        FamilyGap {
            stable_id: stable_id.to_owned(),
            fidelity: Fidelity::Partial,
            remaining: vec!["unmodelled story payout".to_owned()],
        }
    }

    struct FakePreflight {
        calls: RefCell<Vec<String>>,
        last_call: RefCell<Option<(String, Purpose, Difficulty)>>,
        refuse: Option<String>,
    }

    impl FakePreflight {
        fn ok() -> Self {
            Self {
                calls: RefCell::new(Vec::new()),
                last_call: RefCell::new(None),
                refuse: None,
            }
        }

        fn refusing(reason: &str) -> Self {
            Self {
                calls: RefCell::new(Vec::new()),
                last_call: RefCell::new(None),
                refuse: Some(reason.to_owned()),
            }
        }
    }

    impl Preflight for FakePreflight {
        fn require_eval_ready(
            &self,
            entry: &str,
            purpose: Purpose,
            difficulty: Difficulty,
        ) -> Result<(), PreflightRefused> {
            self.calls.borrow_mut().push("preflight".to_owned());
            *self.last_call.borrow_mut() = Some((entry.to_owned(), purpose, difficulty));
            match &self.refuse {
                Some(reason) => Err(PreflightRefused::new(reason.clone())),
                None => Ok(()),
            }
        }
    }

    fn outcome(
        seed: u64,
        writes: &mut Vec<(Difficulty, u64)>,
        difficulty: Difficulty,
        zero: bool,
    ) -> EpisodeOutcome {
        writes.push((difficulty, seed));
        EpisodeOutcome {
            seed,
            win: true,
            lost: false,
            rounds: 40,
            final_count: if zero { 0 } else { 3 },
            ucz_strict: zero,
        }
    }

    #[test]
    fn stages_are_the_map_picker_order() {
        assert_eq!(
            Stage::LADDER.map(Stage::difficulty),
            [
                Difficulty::Easy,
                Difficulty::Normal,
                Difficulty::Hard,
                Difficulty::Hell,
                Difficulty::God,
                Difficulty::Nightmare
            ]
        );
        assert_eq!(
            Stage::LADDER.map(Stage::korean_label),
            [
                "쉬움",
                "보통",
                "어려움",
                "지옥",
                "신(이세계)",
                "악몽(이세계)"
            ]
        );
    }

    #[test]
    fn stages_are_contiguous_difficulty_values() {
        assert_eq!(
            Stage::LADDER.map(|stage| stage.difficulty() as u8),
            [1, 2, 3, 4, 5, 6]
        );
        assert_eq!(
            Stage::LADDER.len(),
            Stage::LADDER
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
        );
    }

    #[test]
    fn holdout_range_is_the_validation_split() {
        assert_eq!(HOLDOUT_START, 3000);
        assert_eq!(HOLDOUT_END_EXCLUSIVE, 3020);
        assert_eq!(HOLDOUT_SEEDS.len(), 20);
        assert_eq!(
            HOLDOUT_SEEDS.to_vec(),
            (HOLDOUT_START..HOLDOUT_END_EXCLUSIVE).collect::<Vec<_>>()
        );
        assert_eq!(VALIDATION_SPLIT, 3000..3020, "promotion is judged on the holdout only");
        assert!(HOLDOUT_SEEDS.iter().all(|seed| VALIDATION_SPLIT.contains(seed)));
    }

    /// FOUNDATION 2026-11-15 seed contract: train `2000..3000`, model selection `4000..4020`,
    /// final holdout `3000..3020`; `0..300`, `500..700` and `10000..10300` are refused everywhere.
    #[test]
    fn train_and_holdout_ranges_are_disjoint() {
        fn disjoint(a: &Range<u64>, b: &Range<u64>) -> bool {
            a.end <= b.start || b.end <= a.start
        }
        assert_eq!(TRAIN_SPLIT, 2000..3000);
        assert_eq!(SELECTION_SPLIT, 4000..4020);
        let holdout = HOLDOUT_START..HOLDOUT_END_EXCLUSIVE;
        assert!(disjoint(&TRAIN_SPLIT, &holdout));
        assert!(disjoint(&TRAIN_SPLIT, &SELECTION_SPLIT));
        assert!(disjoint(&SELECTION_SPLIT, &holdout));
        for band in [&TRAIN_SPLIT, &SELECTION_SPLIT, &holdout] {
            for forbidden in &FORBIDDEN_SEED_RANGES {
                assert!(disjoint(band, forbidden), "{band:?} overlaps {forbidden:?}");
            }
        }
        assert_eq!(FORBIDDEN_SEED_RANGES, [0..300, 500..700, 10000..10300]);
        for seed in [0u64, 299, 500, 599, 600, 619, 699, 10000, 10299] {
            assert!(validate_seeds(&[seed], None).is_err(), "seed {seed} must be refused");
        }
        for seed in [300u64, 499, 700, 2000, 3000, 4000] {
            assert!(validate_seeds(&[seed], None).is_ok(), "seed {seed}");
        }
    }

    #[test]
    fn threshold_boundary() {
        assert!(!can_promote(Difficulty::Easy, 0.8999, &[], THRESHOLD));
        assert!(can_promote(Difficulty::Easy, 0.90, &[], THRESHOLD));
        assert!(can_promote(Difficulty::Easy, 0.934, &[], THRESHOLD));
        assert!(can_promote(Difficulty::Easy, 9.0 / 10.0, &[], THRESHOLD));
        assert!(!can_promote(
            Difficulty::Easy,
            899.0 / 1000.0,
            &[],
            THRESHOLD
        ));
        assert!(!can_promote(Difficulty::Nightmare, 1.0, &[], THRESHOLD));
    }

    #[test]
    fn open_gaps_block_promotion_even_at_a_perfect_rate() {
        assert!(!can_promote(
            Difficulty::Easy,
            1.0,
            &[open("story_portal")],
            THRESHOLD
        ));
    }

    /// A closed catalog admits promotion, which is the state the Off gate is now in.
    #[test]
    fn no_open_gaps_admits_promotion_at_the_threshold() {
        assert!(can_promote(Difficulty::Easy, THRESHOLD, &[], THRESHOLD));
        assert!(!can_promote(
            Difficulty::Easy,
            THRESHOLD - 0.001,
            &[],
            THRESHOLD
        ));
    }

    /// The Off-mode gap set recorded by the FOUNDATION 2026-11-15 re-audit (see
    /// `or_ordr_core::audit` `fidelity_gate_tests::EXPECTED_OFF_GAPS`). Engine residuals are no longer
    /// scoped away as `out-of-episode`, so `trait` blocks every difficulty. FOUNDATION checkpoint 7
    /// added `advance` (no hero attribute/XP model in lane combat). Checkpoint 57 (2026-11-18)
    /// removed `story_portal`, which is `EngineApprox` now that the army's own casts are modelled, and
    /// checkpoint 58 (2026-11-18) removed `trait`, which is `EngineApprox` now that a hero army body's
    /// pool is priced and its three remaining items are registered engine runtime. Checkpoint 59
    /// (2026-11-18) removed `advance` - the last `Partial` family - on measured work: a lane row now
    /// charges its own `uhpr`/`uhrt`, the 72 `SKILL_ROWS` proc rows carry the `ATTACK_TYPE_*` their own
    /// call sites pay them with, and a destructable's `bdty` is the impact sound set rather than a
    /// defence type. The set is empty, so the Off gate opens at every difficulty.
    const HONEST_OFF_GAPS: [&str; 0] = [];

    #[test]
    fn gaps_come_from_the_audit_catalog() {
        let gaps = stage_gaps(Difficulty::Easy);
        // Derived from the single source of truth, `audit::family_gaps_for`, so an honest fidelity
        // change in the catalog moves this test with it instead of breaking on a transcribed count.
        let expected = audit::family_gaps_for(Difficulty::Easy, FidelityMode::Off);
        assert_eq!(gaps.len(), expected.len());
        assert_eq!(expected, HONEST_OFF_GAPS.to_vec(), "the Easy Off gate is the honest set");
        assert!(
            gaps.is_empty(),
            "checkpoint 59 closed the last Partial family, so nothing blocks Easy"
        );
        assert!(
            can_promote(Difficulty::Easy, THRESHOLD, &gaps, THRESHOLD),
            "with the catalog closed a run at the threshold promotes"
        );
    }

    #[test]
    fn stage_gaps_match_the_catalog_at_every_difficulty() {
        for difficulty in Difficulty::ALL {
            let gaps = stage_gaps(difficulty);
            let ids: Vec<&str> = gaps.iter().map(|gap| gap.stable_id.as_str()).collect();
            assert_eq!(
                ids,
                audit::family_gaps_for(difficulty, FidelityMode::Off),
                "{difficulty:?} gaps must be the Rust catalog's"
            );
            assert_eq!(ids, HONEST_OFF_GAPS.to_vec(), "{difficulty:?} open families");
        }
    }

    /// Checkpoint 59 (2026-11-18): the real catalog is closed, so the preflight admits Easy. The
    /// refusal this test used to pin needed a `Partial` family, and none is left; what still refuses
    /// is a preflight whose evidence does not hold (`every_engine_approx_family_is_evidenced`).
    #[test]
    fn audit_preflight_admits_easy_once_the_catalog_is_closed() {
        let preflight = default_preflight();
        assert!(
            require_stage_ready(&preflight, Difficulty::Easy).is_ok(),
            "the real catalog has no open Off family"
        );
    }

    #[test]
    fn learn_gap_count_equals_the_rust_catalog() {
        for difficulty in Difficulty::ALL {
            let catalog = audit::family_gaps_for(difficulty, FidelityMode::Off);
            let gaps = audit_stage_gaps(difficulty);
            assert_eq!(
                gaps.iter()
                    .map(|gap| gap.stable_id.as_str())
                    .collect::<Vec<_>>(),
                catalog,
                "{difficulty:?} drifted from the Rust catalog"
            );
            assert_eq!(gaps.len(), catalog.len());
        }
        let easy = audit::family_gaps_for(Difficulty::Easy, FidelityMode::Off);
        assert_eq!(easy, HONEST_OFF_GAPS.to_vec());
        assert_eq!(audit_stage_gaps(Difficulty::Easy).len(), easy.len());
    }

    #[test]
    fn a_passing_fixture_admits_every_difficulty_and_a_refusing_fixture_does_not() {
        let preflight = FakePreflight::ok();
        // A fixture preflight that passes admits every difficulty; the refusal below proves the
        // preflight is still consulted rather than bypassed.
        for difficulty in Difficulty::ALL {
            require_stage_ready_with_gaps(&preflight, difficulty, |_| Vec::new())
                .unwrap_or_else(|error| panic!("{difficulty:?} must be admitted, got {error}"));
            // Checkpoint 59 closed the catalog, so the real gap set admits the same difficulties the
            // empty fixture does; the refusal below proves the preflight is still consulted.
            require_stage_ready(&preflight, difficulty).unwrap_or_else(|error| {
                panic!("{difficulty:?}: the real catalog must be admitted, got {error}")
            });
        }
        for difficulty in Difficulty::ALL {
            let error =
                require_stage_ready(&FakePreflight::refusing("fixture refusal"), difficulty)
                    .unwrap_err();
            match error {
                CurriculumError::Preflight(refusal) => assert!(
                    refusal.reason.contains("fixture refusal"),
                    "the preflight reason must propagate: {refusal:?}"
                ),
                other => panic!(
                    "a refusing preflight must surface as Preflight at {difficulty:?}, got {other:?}"
                ),
            }
        }
    }

    #[test]
    fn require_stage_ready_returns_when_the_gap_set_is_empty() {
        let preflight = FakePreflight::ok();
        assert_eq!(
            require_stage_ready_with_gaps(&preflight, Difficulty::Easy, |_d: Difficulty| Vec::new(
            )),
            Ok(())
        );
    }

    #[test]
    fn preflight_is_the_first_call() {
        let preflight = FakePreflight::ok();
        require_stage_ready_with_gaps(&preflight, Difficulty::Easy, |_d: Difficulty| Vec::new())
            .expect("ready");
        let calls = preflight.calls.borrow();
        assert_eq!(calls[0], "preflight", "preflight must be the first call");
        assert_eq!(
            *preflight.last_call.borrow(),
            Some((ENTRY.to_owned(), Purpose::Train, Difficulty::Easy))
        );
    }

    #[test]
    fn require_stage_ready_propagates_the_preflight_refusal_unchanged() {
        let preflight = FakePreflight::refusing("production reset blocked: 1000");
        let error = require_stage_ready(&preflight, Difficulty::Easy).unwrap_err();
        assert!(error.to_string().contains("production reset blocked: 1000"));
    }

    #[test]
    fn evaluate_stage_runs_when_the_catalog_has_no_gap() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        // The gate is injected as empty: the test is about the runner admitting the stage when the
        // gate is closed, not about the real catalog (which checkpoint 59 left with none).
        let evaluation = evaluate_stage_gated(
            &preflight,
            Difficulty::Easy,
            &[3000],
            None,
            &mut |seed, d| outcome(seed, &mut writes, d, true),
            |_d: Difficulty| Vec::new(),
        )
        .expect("a closed gate must let the stage run");
        assert_eq!(evaluation.difficulty, Difficulty::Easy);
        assert_eq!(evaluation.n, 1);
        assert_eq!(writes.len(), 1, "one episode ran for one seed");
        let mut blocked = Vec::new();
        let error = evaluate_stage_gated(
            &FakePreflight::refusing("fixture refusal"),
            Difficulty::Easy,
            &[3000],
            None,
            &mut |seed, d| outcome(seed, &mut blocked, d, true),
            |_d: Difficulty| Vec::new(),
        )
        .unwrap_err();
        assert!(matches!(error, CurriculumError::Preflight(_)));
        assert!(blocked.is_empty(), "no episode may run behind a refusal");
    }

    #[test]
    fn stages_are_only_reachable_through_the_prefix() {
        let mut by_stage = |difficulty: Difficulty| match difficulty {
            Difficulty::Easy => Vec::new(),
            _ => vec![open("x")],
        };
        assert_eq!(frontier_with(&mut by_stage), Some(Difficulty::Easy));
    }

    #[test]
    fn no_covered_stage_means_no_frontier() {
        assert_eq!(
            frontier_with(|_difficulty: Difficulty| vec![open("x")]),
            None
        );
    }

    #[test]
    fn all_covered_means_the_last_stage() {
        assert_eq!(
            frontier_with(|_difficulty: Difficulty| Vec::new()),
            Some(Difficulty::Nightmare)
        );
    }

    #[test]
    fn above_the_frontier_is_refused_with_the_injected_gaps() {
        let preflight = FakePreflight::ok();
        let error = require_stage_ready_with_gaps(
            &preflight,
            Difficulty::Hard,
            |difficulty: Difficulty| {
                if difficulty == Difficulty::Easy || difficulty == Difficulty::Hard {
                    Vec::new()
                } else {
                    vec![open("x")]
                }
            },
        )
        .unwrap_err();
        assert!(matches!(error, CurriculumError::AboveFrontier { .. }));
    }

    #[test]
    fn counts_and_rate() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        let report = evaluate_stage_gated(
            &preflight,
            Difficulty::Easy,
            &(3000..3010).collect::<Vec<_>>(),
            None,
            &mut |seed, difficulty| outcome(seed, &mut writes, difficulty, true),
            |_d: Difficulty| Vec::new(),
        )
        .expect("evaluate");
        assert_eq!(report.n, 10);
        assert_eq!(report.clears, 10);
        assert_eq!(report.ucz_rate, 1.0);
        assert_eq!(
            writes.iter().map(|(_, seed)| *seed).collect::<Vec<_>>(),
            (3000..3010).collect::<Vec<_>>()
        );
        assert!(writes
            .iter()
            .all(|(difficulty, _)| *difficulty == Difficulty::Easy));
    }

    #[test]
    fn nine_of_ten_is_exactly_the_threshold() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        let report = evaluate_stage_gated(
            &preflight,
            Difficulty::Easy,
            &(3000..3010).collect::<Vec<_>>(),
            None,
            &mut |seed, difficulty| outcome(seed, &mut writes, difficulty, seed < 3009),
            |_d: Difficulty| Vec::new(),
        )
        .expect("evaluate");
        assert_eq!(report.clears, 9);
        assert_eq!(report.ucz_rate, 0.9);
        assert!(can_promote(
            Difficulty::Easy,
            report.ucz_rate,
            &[],
            THRESHOLD
        ));
    }

    #[test]
    fn mean_rounds_and_per_seed() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        let report = evaluate_stage_gated(
            &preflight,
            Difficulty::Easy,
            &[3000, 3001],
            None,
            &mut |seed, difficulty| outcome(seed, &mut writes, difficulty, seed == 3000),
            |_d: Difficulty| Vec::new(),
        )
        .expect("evaluate");
        assert_eq!(report.per_seed.len(), 2);
        assert_eq!(report.mean_rounds, 40.0);
        assert_eq!(report.per_seed[0].seed, 3000);
        assert_eq!(report.per_seed[1].seed, 3001);
        assert_eq!(
            report
                .per_seed
                .iter()
                .map(|row| row.unit_count_zero)
                .collect::<Vec<_>>(),
            [true, false]
        );
        assert!((report.ucz_rate - 0.5).abs() < 1e-12);
    }

    #[test]
    fn episodes_caps_the_seed_list() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        let report = evaluate_stage_gated(
            &preflight,
            Difficulty::Easy,
            &(3000..3010).collect::<Vec<_>>(),
            Some(3),
            &mut |seed, difficulty| outcome(seed, &mut writes, difficulty, true),
            |_d: Difficulty| Vec::new(),
        )
        .expect("evaluate");
        assert_eq!(report.n, 3);
        assert_eq!(
            writes.iter().map(|(_, seed)| *seed).collect::<Vec<_>>(),
            [3000, 3001, 3002]
        );
    }

    #[test]
    fn empty_seed_list_is_refused() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        let error = evaluate_stage_gated(
            &preflight,
            Difficulty::Easy,
            &[],
            None,
            &mut |seed, d| outcome(seed, &mut writes, d, true),
            |_d: Difficulty| Vec::new(),
        )
        .unwrap_err();
        assert_eq!(error, CurriculumError::NoSeeds);
    }

    #[test]
    fn contaminated_seeds_are_refused() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        for seed in [0, 299, 10000, 10299, 10300] {
            let error = evaluate_stage_gated(
                &preflight,
                Difficulty::Easy,
                &[seed],
                None,
                &mut |s, d| outcome(s, &mut writes, d, true),
                |_d: Difficulty| Vec::new(),
            )
            .unwrap_err();
            assert!(matches!(error, CurriculumError::BadSeed { seed: bad, .. } if bad == seed));
        }
        let run = |seeds: &[u64]| {
            run_curriculum_gated(
                &preflight,
                seeds,
                None,
                &mut |s, d| outcome(s, &mut Vec::new(), d, true),
                |_d: Difficulty| Vec::new(),
            )
        };
        assert!(run(&[0]).is_err());
        assert!(run(&[10000]).is_err());
        assert!(
            run(&[2999]).is_err(),
            "train split is not the holdout split"
        );
    }

    #[test]
    fn report_carries_no_reward_or_bonus_terms() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        let report = evaluate_stage_gated(
            &preflight,
            Difficulty::Easy,
            &[3000],
            None,
            &mut |seed, d| outcome(seed, &mut writes, d, true),
            |_d: Difficulty| Vec::new(),
        )
        .expect("evaluate");
        let json = serde_json::to_value(&report).expect("json");
        let object = json.as_object().expect("object");
        for banned in ["reward", "bonus", "shaping", "return"] {
            assert!(!object.contains_key(banned));
        }
        let row = report.per_seed[0].clone();
        let row_json = serde_json::to_value(row).expect("json");
        assert!(!row_json.as_object().expect("object").contains_key("reward"));
    }

    #[test]
    fn unit_count_zero_strict_reading() {
        assert!(unit_count_zero(&EpisodeOutcome {
            seed: 500,
            win: true,
            lost: false,
            rounds: 41,
            final_count: 0,
            ucz_strict: true
        }));
        assert!(!unit_count_zero(&EpisodeOutcome {
            seed: 500,
            win: true,
            lost: false,
            rounds: 41,
            final_count: 3,
            ucz_strict: false
        }));
        assert!(!unit_count_zero(&EpisodeOutcome {
            seed: 500,
            win: false,
            lost: true,
            rounds: 41,
            final_count: 0,
            ucz_strict: true
        }));
    }

    #[test]
    fn unit_count_zero_live_shape_uses_the_live_line() {
        assert!(unit_count_zero_live(false, 41, 41, 0));
        assert!(!unit_count_zero_live(false, 41, 41, 1));
        assert!(!unit_count_zero_live(false, 40, 41, 0));
        assert!(!unit_count_zero_live(true, 41, 41, 0));
    }

    #[test]
    fn the_literal_qp_reading_is_available_separately() {
        assert!(unit_count_zero_map(0));
        assert!(!unit_count_zero_map(1));
        assert_eq!(UCZ_ENDING_SITE, ":71648");
        assert_eq!(UCZ_SNAPSHOT_ROUND_SITE, ":62327");
        assert_eq!(UCZ_SNAPSHOT_WRITE_SITE, ":62332");
        assert!(UCZ_ENDING_SCRIPT.contains("qp[ZBt]==0"));
        assert_eq!(UCZ_ENDING_TEXT, "유닛 카운트 0");
    }

    #[test]
    fn run_curriculum_walks_stages_when_the_catalog_has_no_gap() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        // Injected empty gate: the real catalog has none open since checkpoint 59, so the runner's
        // admit path is exercised with the gate it is meant to see when everything is settled.
        let report = run_curriculum_gated(
            &preflight,
            &[3000, 3001],
            None,
            &mut |seed, difficulty| outcome(seed, &mut writes, difficulty, true),
            |_d: Difficulty| Vec::new(),
        )
        .expect("walk");
        assert!(!writes.is_empty(), "a closed gate must let the stages run");
        assert!(!report.stages.is_empty());
        assert!(report.stages[0].refusal.is_none(), "the gate is closed");
    }

    #[test]
    fn run_curriculum_surfaces_the_preflight_refusal() {
        let preflight = FakePreflight::refusing("fidelity blockers: quest: ...");
        let report = run_curriculum(&preflight, &[3000], None, &mut |seed, _difficulty| {
            EpisodeOutcome {
                seed,
                win: true,
                lost: false,
                rounds: 40,
                final_count: 0,
                ucz_strict: true,
            }
        })
        .expect("walk");
        assert!(report.promoted.is_empty());
        assert!(report.stages[0]
            .refusal
            .as_deref()
            .unwrap()
            .contains("fidelity blockers"));
    }

    #[test]
    fn run_curriculum_walks_the_ladder_when_every_stage_is_ready() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        let seeds = (3000..3010).collect::<Vec<_>>();
        let report = run_curriculum_gated(
            &preflight,
            &seeds,
            None,
            &mut |seed, difficulty| outcome(seed, &mut writes, difficulty, true),
            |_d: Difficulty| Vec::new(),
        )
        .expect("walk");
        assert_eq!(
            report
                .stages
                .iter()
                .map(|record| record.difficulty)
                .collect::<Vec<_>>(),
            Difficulty::ALL.to_vec()
        );
        assert_eq!(
            report.promoted,
            vec![
                Difficulty::Easy,
                Difficulty::Normal,
                Difficulty::Hard,
                Difficulty::Hell,
                Difficulty::God
            ]
        );
        assert_eq!(report.stopped_at, Some(Difficulty::Nightmare));
        assert_eq!(writes.len(), 60);
    }

    #[test]
    fn run_curriculum_max_stages_limits_the_walk() {
        let preflight = FakePreflight::ok();
        let report = run_curriculum_gated(
            &preflight,
            &[3000],
            Some(2),
            &mut |seed, difficulty| outcome(seed, &mut Vec::new(), difficulty, true),
            |_d: Difficulty| Vec::new(),
        )
        .expect("walk");
        assert_eq!(
            report
                .stages
                .iter()
                .map(|record| record.difficulty)
                .collect::<Vec<_>>(),
            [Difficulty::Easy, Difficulty::Normal]
        );
        assert_eq!(report.promoted, vec![Difficulty::Easy]);
    }

    #[test]
    fn run_curriculum_stops_below_the_threshold() {
        let preflight = FakePreflight::ok();
        let mut writes = Vec::new();
        let seeds = (3000..3010).collect::<Vec<_>>();
        let report = run_curriculum_gated(
            &preflight,
            &seeds,
            None,
            &mut |seed, difficulty| outcome(seed, &mut writes, difficulty, seed >= 3002),
            |_d: Difficulty| Vec::new(),
        )
        .expect("walk");
        assert_eq!(
            report
                .stages
                .iter()
                .map(|record| record.difficulty)
                .collect::<Vec<_>>(),
            [Difficulty::Easy]
        );
        assert!(report.promoted.is_empty());
        assert_eq!(report.stages[0].evaluation.as_ref().unwrap().clears, 8);
        assert_eq!(
            writes.len(),
            10,
            "a stopped stage is not re-run on the next one"
        );
    }

    #[test]
    fn run_curriculum_refuses_seeds_outside_the_validation_split() {
        let preflight = FakePreflight::ok();
        let run = |seeds: &[u64]| {
            run_curriculum_gated(
                &preflight,
                seeds,
                None,
                &mut |seed, difficulty| outcome(seed, &mut Vec::new(), difficulty, true),
                |_d: Difficulty| Vec::new(),
            )
        };
        assert!(run(&[2999]).is_err());
        assert!(run(&[0]).is_err());
        assert!(run(&[10000]).is_err());
        assert!(
            run(&[599]).is_err(),
            "the planner-contaminated 500s are refused"
        );
        assert!(run(&[]).is_err());
    }

    #[test]
    fn user_facing_difficulty_names_are_the_maps_korean_labels() {
        let expected = [
            "쉬움",
            "보통",
            "어려움",
            "지옥",
            "신(이세계)",
            "악몽(이세계)",
        ];
        assert_eq!(Stage::LADDER.map(Stage::korean_label), expected);
        for (stage, label) in Stage::LADDER.iter().zip(expected) {
            assert_eq!(stage.difficulty().stage_label(), label);
            assert!(
                label
                    .chars()
                    .any(|character| ('가'..='힣').contains(&character)),
                "{label} must be Korean"
            );
        }
        let english: Vec<String> = [
            ("eas", "y"),
            ("nor", "mal"),
            ("har", "d"),
            ("he", "ll"),
            ("g", "od"),
            ("night", "mare"),
        ]
        .into_iter()
        .map(|(head, tail)| format!("{head}{tail}"))
        .collect();
        for (name, source) in [
            ("curriculum.rs", include_str!("curriculum.rs")),
            ("eval.rs", include_str!("eval.rs")),
        ] {
            let lowered = source.to_ascii_lowercase();
            for word in &english {
                let needle = format!("\"{word}\"");
                assert!(
                    !lowered.contains(&needle),
                    "{name} contains the quoted English difficulty name {word}"
                );
            }
        }
    }

    #[test]
    fn the_preflight_reports_the_catalogs_answer_not_a_constant() {
        let preflight = ClosedPreflight;
        let error = require_stage_ready(&preflight, Difficulty::Easy).unwrap_err();
        assert!(matches!(error, CurriculumError::Preflight(_)));
        let ids: Vec<String> = stage_gaps(Difficulty::Easy)
            .into_iter()
            .map(|gap| gap.stable_id)
            .collect();
        assert_eq!(
            ids,
            audit::family_gaps_for(Difficulty::Easy, FidelityMode::Off),
            "the stage gaps are the catalog's, not a constant"
        );
    }

    #[test]
    fn module_imports_nothing_from_the_teacher_and_no_reward_constant() {
        let teacher = ["heuristic", "_teacher"].concat();
        let clear = ["REWARD", "_CLEAR"].concat();
        let defeat = ["REWARD", "_DEFEAT"].concat();
        let step = ["env.", "step("].concat();
        for source in [include_str!("curriculum.rs"), include_str!("reinforce.rs")] {
            assert!(!source.contains(&teacher));
            assert!(!source.contains(&clear));
            assert!(!source.contains(&defeat));
            assert!(!source.contains(&step));
        }
    }
}
