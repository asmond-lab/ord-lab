//! Evaluation and training drivers shared by the CLI and the tests.
//!
//! # Eval log schema (JSON Lines, one object per line)
//!
//! The log is the requirement-(3) deliverable: a fresh evaluation produced by the Rust simulator.
//! Every line has `kind` (`"episode"` or `"summary"`), `schema` (currently `1`) and `backend`
//! (`"ordr"` for the real simulator, `"bandit"` for the deterministic mechanics check).
//!
//! Episode record (`kind: "episode"`):
//!
//! | field | type | meaning |
//! |---|---|---|
//! | `schema` | `u32` | log schema version, `2` |
//! | `profile_requested` | `string` | profile the caller asked for |
//! | `profile_ran` | `string` | profile core actually implements |
//! | `backend` | `string` | simulator backend name |
//! | `difficulty` | `string` | the map's Korean label, e.g. `"쉬움"`, `"신(이세계)"` |
//! | `difficulty_id` | `u8` | `1..6`, the map's `Lp` |
//! | `seed` | `u64` | episode seed |
//! | `episode` | `usize` | 1-based position in this run |
//! | `win` | `bool` | map clear |
//! | `lost` | `bool` | map defeat |
//! | `truncated` | `bool` | runner step budget hit; not a map outcome |
//! | `line_count` | `u32` | final line units (`len(env.line)`) |
//! | `deaths` | `f64` | death credits left (`obs.deaths`, `env.py:500`) |
//! | `army_size` | `f64` | army length (`obs.army_size`, `env.py:517`) |
//! | `unit_count_zero` | `bool` | `win && line_count == 0`, from [`crate::curriculum::unit_count_zero`] |
//! | `rounds_reached` | `u32` | final round |
//! | `gold` | `f64` | gold at the end |
//! | `wood` | `f64` | wood at the end |
//! | `held_wisps` | `f64` | wisps still held at the end (unopened `wisp_track = "held"` stock) |
//! | `opened_wisps` | `usize` | accepted `open_wisp` decisions, the diagnostic's `opened` count |
//! | `reward` | `f64` | the environment's terminal reward (+1/-1/0), informational only |
//! | `steps` | `usize` | decisions taken |
//! | `valid_action_rate` | `f64` | accepted decisions / decisions |
//!
//! Summary record (`kind: "summary"`):
//!
//! | field | type | meaning |
//! |---|---|---|
//! | `difficulty`, `difficulty_id`, `backend`, `schema` | as above | |
//! | `seed_start`, `episodes` | `u64`, `usize` | the run's seed range |
//! | `clears` | `usize` | unit-count-0 episodes |
//! | `clear_rate` | `f64` | `clears / episodes`, the promotion metric |
//! | `win_rate` | `f64` | plain win rate |
//! | `mean_rounds` | `f64` | mean `rounds_reached` |
//! | `threshold` | `f64` | [`requirement_threshold`]: `0.90`, or `0.99` for Nightmare (이세계) |
//! | `passes_threshold` | `bool` | `clear_rate >= threshold` |
//! | `forbidden_ranges` | `[[u64; 2]; 3]` | `[[0,299],[500,699],[10000,10299]]`, refused by the runner |
//!
//! Seeds are validated before any simulator is created; a forbidden seed aborts the run.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use std::path::PathBuf;
use std::sync::OnceLock;

use or_ordr_core::episode::Difficulty;

use crate::curriculum::{
    unit_count_zero, EpisodeOutcome, Stage, FORBIDDEN_SEED_RANGES, HOLDOUT_SEEDS, THRESHOLD,
    TRAIN_SPLIT,
};
use crate::linear::LinearSoftmaxPolicy;
use crate::reinforce::{
    reinforce_batch, rollout, seed_stream, EpisodeRollout, EpisodeTrace, ReinforceConfig,
    ReinforceUpdate,
};
use crate::sim::Sim;
use crate::LearnError;

pub const LOG_SCHEMA_VERSION: u32 = 2;

/// One evaluation request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalSpec {
    pub difficulty: Difficulty,
    pub seed_start: u64,
    pub episodes: usize,
    pub backend: String,
    pub max_steps: usize,
    /// Profile the caller asked for (`autonomous` for the or-ordr backend).
    pub profile_requested: String,
    /// Profile core actually implements (`or_ordr_core::env::IMPLEMENTED_PROFILE`).
    pub profile_ran: String,
    /// `--allow-unordered`: the ordering gate was explicitly skipped for this run.
    pub unordered: bool,
    /// How an action is picked at each step. A searched candidate is scored by its argmax
    /// ([`crate::cem::argmax_episode`]); an evaluation that samples would be measuring a different
    /// policy, so the choice is recorded on the summary and is not a display detail.
    /// `#[serde(default)]` keeps pre-field logs loadable as [`Selection::Sample`], which is what
    /// they were.
    #[serde(default)]
    pub selection: Selection,
}

/// One training request.
#[derive(Debug, Clone, PartialEq)]
pub struct TrainSpec {
    pub difficulty: Difficulty,
    pub seeds: Vec<u64>,
    pub passes: usize,
    pub max_steps: usize,
    pub config: ReinforceConfig,
    pub initial_mean: Option<Vec<f64>>,
}

/// One JSONL line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EvalLine {
    Episode(EpisodeRecord),
    Summary(SummaryRecord),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpisodeRecord {
    pub schema: u32,
    pub backend: String,
    pub difficulty: String,
    pub difficulty_id: u8,
    pub seed: u64,
    pub episode: usize,
    pub win: bool,
    pub lost: bool,
    pub truncated: bool,
    pub line_count: u32,
    pub deaths: f64,
    pub army_size: f64,
    pub unit_count_zero: bool,
    pub rounds_reached: u32,
    pub gold: f64,
    pub wood: f64,
    /// Wisps still held at the end of the episode. `serde(default)` keeps logs written before
    /// this field loadable.
    #[serde(default)]
    pub held_wisps: f64,
    /// Accepted `open_wisp` decisions in the episode: the count the wisp diagnostic prints, so a
    /// scale fix can be told apart from a policy that never sampled the action. `serde(default)`
    /// keeps logs written before this field loadable.
    #[serde(default)]
    pub opened_wisps: usize,
    pub high_made: f64,
    pub select_wisps: f64,
    pub qt: f64,
    pub kompu: f64,
    pub graduated: bool,
    pub high_stock: f64,
    pub lumber_gathered: f64,
    pub fusions_total: f64,
    pub fusion_counters: std::collections::BTreeMap<String, i64>,
    pub held_e01a: f64,
    pub trait_points: f64,
    pub ships_sold: f64,
    pub story_stage: f64,
    pub army: Vec<String>,
    pub navigation: String,
    pub reward: f64,
    pub steps: usize,
    pub valid_action_rate: f64,
    /// `boss_timeout`: a boss row survived to its round end, the elimination `Vfo` (:31503-:31515)
    /// applies. Recorded so a defeat can be attributed to the boss timer instead of to line
    /// pressure: `deaths` is the *remaining* credit count, so it stays at 20 on a boss timeout.
    #[serde(default)]
    pub boss_timeout: bool,
    /// Boss HP left at the timeout, so a boss defeat reports the shortfall instead of only a bool.
    #[serde(default)]
    pub boss_hp_left: Option<f64>,
    /// `(auto-attack, proc)` damage the army put on the final boss row; see
    /// `EpisodeResult::boss_damage_split`.
    #[serde(default)]
    pub boss_auto_damage: f64,
    #[serde(default)]
    pub boss_proc_damage: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummaryRecord {
    pub schema: u32,
    pub backend: String,
    pub profile_requested: String,
    pub profile_ran: String,
    pub difficulty: String,
    pub difficulty_id: u8,
    pub seed_start: u64,
    pub episodes: usize,
    pub clears: usize,
    pub clear_rate: f64,
    pub win_rate: f64,
    pub mean_rounds: f64,
    pub threshold: f64,
    pub passes_threshold: bool,
    pub forbidden_ranges: [[u64; 2]; 3],
    /// sha256 of `rust/oracle/golden.json` at run time (`<missing>`/`<unreadable>` otherwise).
    pub golden_sha256: String,
    /// sha256 of `waves/ordr-2331-rules/map.w3x` at run time.
    pub map_sha256: String,
    /// sha256 of `docs/engine-external-evidence.md` at run time.
    pub evidence_sha256: String,
    /// `[full, partial, engine-approx, alias]` counts of the audit catalog at run time.
    pub catalog_census: [usize; 4],
    /// `--allow-unordered` was used: the log says the ordering gate was skipped.
    pub unordered: bool,
    /// Episode mode the run measured (`"off"` or `"isekai"`).
    #[serde(default)]
    pub mode: String,
    /// `true` when the run or evaluated checkpoint bypassed fidelity gates (`--allow-open-gates`).
    #[serde(default)]
    pub diagnostic_only: bool,
    /// Which behaviour this number measures. `"sample"` is the stochastic policy a policy-gradient
    /// update differentiates; `"argmax"` is the deterministic priority order CEM and the hand
    /// ladder score. Without this field a clear rate cannot be compared with the number that
    /// selected the weights, so it is part of the record rather than of the caller's log line.
    #[serde(default = "selection_sample_name")]
    pub selection: String,
    /// Unix seconds when the summary was produced.
    pub created_unix_s: u64,
}

/// Refuse contaminated or held-out seeds. Fail closed: the first bad seed aborts.
pub fn validate_eval_seeds(seeds: &[u64]) -> Result<(), LearnError> {
    for seed in seeds {
        if FORBIDDEN_SEED_RANGES
            .iter()
            .any(|range| range.contains(seed))
        {
            return Err(LearnError::SeedRefused {
                seed: *seed,
                reason: "contaminated range 0..300, 500..700 or 10000..10300".to_owned(),
            });
        }
    }
    Ok(())
}

/// Refuse a train seed outside the train split.
pub fn validate_train_seeds(seeds: &[u64]) -> Result<(), LearnError> {
    validate_eval_seeds(seeds)?;
    for seed in seeds {
        if !TRAIN_SPLIT.contains(seed) {
            return Err(LearnError::SeedRefused {
                seed: *seed,
                reason: format!("outside the train split {TRAIN_SPLIT:?}"),
            });
        }
    }
    Ok(())
}

/// Locate a project file by walking up from the crate manifest and the process cwd.
fn locate_project_file(relative: &str) -> Option<PathBuf> {
    let mut starts = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR"))];
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        let mut here = start;
        loop {
            let candidate = here.join(relative);
            if candidate.is_file() {
                return Some(candidate);
            }
            if !here.pop() {
                break;
            }
        }
    }
    None
}

fn sha256_file(relative: &str) -> String {
    match locate_project_file(relative) {
        Some(path) => match std::fs::read(&path) {
            Ok(bytes) => crate::sha256::hex(&bytes),
            Err(_) => "<unreadable>".to_owned(),
        },
        None => "<missing>".to_owned(),
    }
}

/// The run's self-description: the bytes it measured, not a git commit.
struct Provenance {
    golden_sha256: String,
    map_sha256: String,
    evidence_sha256: String,
    catalog_census: [usize; 4],
}

fn provenance() -> &'static Provenance {
    static PROVENANCE: OnceLock<Provenance> = OnceLock::new();
    PROVENANCE.get_or_init(|| {
        use or_ordr_core::audit::Fidelity as AuditFidelity;
        let families = or_ordr_core::audit::catalog();
        let count = |fidelity: AuditFidelity| {
            families
                .iter()
                .filter(|family| family.fidelity == fidelity)
                .count()
        };
        Provenance {
            golden_sha256: sha256_file("rust/oracle/golden.json"),
            map_sha256: sha256_file("waves/ordr-2331-rules/map.w3x"),
            evidence_sha256: sha256_file("docs/engine-external-evidence.md"),
            catalog_census: [
                count(AuditFidelity::Full),
                count(AuditFidelity::Partial),
                count(AuditFidelity::EngineApprox),
                count(AuditFidelity::Alias),
            ],
        }
    })
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}
pub fn run_eval<S, F>(
    policy: &LinearSoftmaxPolicy,
    spec: &EvalSpec,
    uniform: &mut dyn FnMut() -> f64,
    mut make_sim: F,
) -> Result<(Vec<EvalLine>, SummaryRecord), LearnError>
where
    S: Sim,
    F: FnMut(u64) -> S,
{
    let seed_start = spec.seed_start;
    let episodes = spec.episodes;
    let max_steps = spec.max_steps;
    if episodes == 0 {
        return Err(LearnError::BadEpisodeCount(episodes));
    }
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    validate_eval_seeds(&seeds)?;

    let mut lines = Vec::with_capacity(episodes + 1);
    let mut clears = 0usize;
    let mut wins = 0usize;
    let mut rounds_total = 0.0f64;

    for (index, seed) in seeds.iter().copied().enumerate() {
        let mut sim = make_sim(seed);
        sim.reset(seed);
        // The behaviour that is measured is the caller's choice, recorded on the summary: a
        // searched candidate is its argmax, a policy-gradient policy is its softmax draw.
        let episode = match spec.selection {
            Selection::Sample => rollout(&mut sim, policy, uniform, max_steps)?,
            Selection::Argmax => crate::reinforce::rollout_argmax(&mut sim, policy, max_steps)?,
        };
        let (record, zero, won) = episode_record(spec, index, seed, &episode);
        clears += usize::from(zero);
        wins += usize::from(won);
        rounds_total += episode.observation.round;
        lines.push(EvalLine::Episode(record));
    }

    let summary = summarize(spec, clears, wins, rounds_total);
    lines.push(EvalLine::Summary(summary.clone()));
    Ok((lines, summary))
}

/// The one row a finished episode contributes, plus the two flags the summary accumulates.
///
/// Shared by the serial [`run_eval`] and the parallel [`run_eval_parallel`] so the two paths cannot
/// drift: `unit_count_zero` is still the gate's own function, never a re-derived predicate.
fn episode_record(
    spec: &EvalSpec,
    index: usize,
    seed: u64,
    episode: &EpisodeRollout,
) -> (EpisodeRecord, bool, bool) {
    let observation = &episode.observation;
    let line_count = observation.line_count.max(0.0) as u32;
    let zero = unit_count_zero(&EpisodeOutcome {
        seed,
        win: episode.won,
        lost: episode.lost,
        rounds: observation.round.max(0.0) as u32,
        final_count: line_count,
        ucz_strict: episode.won && line_count == 0,
    });
    (
        EpisodeRecord {
            schema: LOG_SCHEMA_VERSION,
            backend: spec.backend.clone(),
            difficulty: Stage::from_difficulty(spec.difficulty)
                .korean_label()
                .to_owned(),
            difficulty_id: spec.difficulty as u8,
            seed,
            episode: index + 1,
            win: episode.won,
            lost: episode.lost,
            truncated: episode.truncated(),
            line_count,
            deaths: observation.deaths,
            army_size: observation.army_size,
            unit_count_zero: zero,
            rounds_reached: observation.round.max(0.0) as u32,
            gold: observation.gold,
            wood: observation.wood,
            held_wisps: observation.held_wisps,
            opened_wisps: episode.action_counts.get("open_wisp").copied().unwrap_or(0),
            high_made: observation.high_made,
            select_wisps: observation.select_wisps,
            qt: observation.qt,
            kompu: observation.kompu,
            graduated: observation.graduated,
            high_stock: observation.high_stock,
            lumber_gathered: observation.lumber_gathered,
            fusions_total: observation.fusions_total,
            fusion_counters: observation.fusion_counters.clone(),
            held_e01a: observation.held_e01a,
            trait_points: observation.trait_points,
            ships_sold: observation.ships_sold,
            story_stage: observation.story_stage,
            army: observation.army.clone(),
            navigation: observation.navigation.clone(),
            reward: episode.trace.reward,
            steps: episode.steps,
            valid_action_rate: episode.valid_action_rate(),
            boss_timeout: episode.observation.boss_timeout,
            boss_hp_left: episode.observation.boss_hp_left,
            boss_auto_damage: episode.observation.boss_auto_damage,
            boss_proc_damage: episode.observation.boss_proc_damage,
        },
        zero,
        episode.won,
    )
}

/// The summary line, derived only from the rows' own counters.
fn summarize(spec: &EvalSpec, clears: usize, wins: usize, rounds_total: f64) -> SummaryRecord {
    let difficulty = spec.difficulty;
    let episodes = spec.episodes;
    let clear_rate = clears as f64 / episodes as f64;
    let threshold = requirement_threshold(difficulty as u8);
    SummaryRecord {
        schema: LOG_SCHEMA_VERSION,
        backend: spec.backend.clone(),
        profile_requested: spec.profile_requested.clone(),
        profile_ran: spec.profile_ran.clone(),
        difficulty: Stage::from_difficulty(difficulty).korean_label().to_owned(),
        difficulty_id: difficulty as u8,
        seed_start: spec.seed_start,
        episodes,
        clears,
        clear_rate,
        win_rate: wins as f64 / episodes as f64,
        mean_rounds: rounds_total / episodes as f64,
        threshold,
        passes_threshold: clear_rate >= threshold,
        forbidden_ranges: [[0, 299], [500, 699], [10000, 10299]],
        golden_sha256: provenance().golden_sha256.clone(),
        map_sha256: provenance().map_sha256.clone(),
        evidence_sha256: provenance().evidence_sha256.clone(),
        catalog_census: provenance().catalog_census,
        unordered: spec.unordered,
        mode: if difficulty as u8 >= 5 {
            "isekai".to_owned()
        } else {
            "off".to_owned()
        },
        diagnostic_only: false,
        selection: spec.selection.as_str().to_owned(),
        created_unix_s: unix_now(),
    }
}

/// Parallel evaluation: the same rows [`run_eval`] produces, with each episode on its own seeded
/// uniform stream instead of one shared sequential stream.
///
/// `run_eval` keeps its `&mut dyn FnMut()` argument because the oracle's shared stream is what its
/// callers pin. This entry point is the threaded one: `seed_stream(seed)` makes every episode's
/// draws a function of its own seed, so the rows and the summary are independent of the pool size,
/// and `par_iter().collect()` keeps them in seed order.
pub fn run_eval_parallel<S, F>(
    policy: &LinearSoftmaxPolicy,
    spec: &EvalSpec,
    make_sim: F,
) -> Result<(Vec<EvalLine>, SummaryRecord), LearnError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let (lines, summary, _plan) =
        run_eval_parallel_capped(policy, spec, DEFAULT_MEMORY_BUDGET_GB, make_sim)?;
    Ok((lines, summary))
}

/// [`run_eval_parallel`] with an explicit host memory budget, in GB, plus the resolved plan.
///
/// Episodes are rolled out in chunks of at most [`batch_cap_for_budget`]`(memory_budget_gb)`; each
/// chunk's rollouts are turned into log records and dropped before the next chunk starts, so only
/// the small records survive the run. One evaluation chunk holds no traces past its own join, which
/// is the same bound training's chunk gets from [`PER_EPISODE_MB`]. The chunk boundaries do not
/// change a row, the order of the rows, or the summary's arithmetic: counters still accumulate in
/// seed order.
pub fn run_eval_parallel_capped<S, F>(
    policy: &LinearSoftmaxPolicy,
    spec: &EvalSpec,
    memory_budget_gb: u64,
    make_sim: F,
) -> Result<(Vec<EvalLine>, SummaryRecord, MemoryPlan), LearnError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let seed_start = spec.seed_start;
    let episodes = spec.episodes;
    let max_steps = spec.max_steps;
    if episodes == 0 {
        return Err(LearnError::BadEpisodeCount(episodes));
    }
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    validate_eval_seeds(&seeds)?;
    let plan = memory_plan(episodes, memory_budget_gb);

    let mut lines = Vec::with_capacity(episodes + 1);
    let mut clears = 0usize;
    let mut wins = 0usize;
    let mut rounds_total = 0.0f64;
    for (chunk_index, chunk_seeds) in seeds.chunks(plan.chunk).enumerate() {
        let offset = chunk_index * plan.chunk;
        let episodes_run: Vec<(usize, u64, EpisodeRollout)> = chunk_seeds
            .par_iter()
            .enumerate()
            .map(|(index, seed)| {
                let mut sim = make_sim(*seed);
                sim.reset(*seed);
                let mut uniform = seed_stream(*seed);
                let episode = match spec.selection {
                    Selection::Sample => rollout(&mut sim, policy, &mut uniform, max_steps)?,
                    Selection::Argmax => {
                        crate::reinforce::rollout_argmax(&mut sim, policy, max_steps)?
                    }
                };
                Ok((offset + index, *seed, episode))
            })
            .collect::<Result<Vec<_>, LearnError>>()?;
        for (index, seed, episode) in episodes_run {
            let (record, zero, won) = episode_record(spec, index, seed, &episode);
            clears += usize::from(zero);
            wins += usize::from(won);
            rounds_total += episode.observation.round;
            lines.push(EvalLine::Episode(record));
        }
        // `episodes_run` ends here: the chunk's traces are dropped before the next chunk runs.
    }
    let summary = summarize(spec, clears, wins, rounds_total);
    lines.push(EvalLine::Summary(summary.clone()));
    Ok((lines, summary, plan))
}

/// [`run_eval_parallel`] with the JSON-lines rendering [`run_eval_jsonl`] performs.
pub fn run_eval_parallel_jsonl<S, F>(
    policy: &LinearSoftmaxPolicy,
    spec: &EvalSpec,
    make_sim: F,
    sink: &mut Vec<String>,
) -> Result<SummaryRecord, LearnError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let (summary, _plan) =
        run_eval_parallel_jsonl_capped(policy, spec, DEFAULT_MEMORY_BUDGET_GB, make_sim, sink)?;
    Ok(summary)
}

/// [`run_eval_parallel_jsonl`] with an explicit host memory budget; the resolved plan comes back so
/// the caller can print it before the first episode built -- the plan is always resolved before the
/// first simulator is constructed.
pub fn run_eval_parallel_jsonl_capped<S, F>(
    policy: &LinearSoftmaxPolicy,
    spec: &EvalSpec,
    memory_budget_gb: u64,
    make_sim: F,
    sink: &mut Vec<String>,
) -> Result<(SummaryRecord, MemoryPlan), LearnError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let (lines, summary, plan) =
        run_eval_parallel_capped(policy, spec, memory_budget_gb, make_sim)?;
    let mut rendered = Vec::with_capacity(lines.len());
    for line in &lines {
        rendered.push(
            serde_json::to_string(line)
                .map_err(|error| LearnError::Serialization(error.to_string()))?,
        );
    }
    sink.extend(rendered);
    Ok((summary, plan))
}

/// Run an evaluation and append its JSON-lines records to `sink`.
///
/// Seeds are validated inside [`run_eval`] before any simulator is constructed or any episode
/// runs, so a forbidden seed leaves `sink` untouched. Lines are only appended after the whole run
/// succeeds, which makes partial output impossible.
pub fn run_eval_jsonl<S, F>(
    policy: &LinearSoftmaxPolicy,
    spec: &EvalSpec,
    uniform: &mut dyn FnMut() -> f64,
    make_sim: F,
    sink: &mut Vec<String>,
) -> Result<SummaryRecord, LearnError>
where
    S: Sim,
    F: FnMut(u64) -> S,
{
    let (lines, summary) = run_eval(policy, spec, uniform, make_sim)?;
    let mut rendered = Vec::with_capacity(lines.len());
    for line in &lines {
        rendered.push(
            serde_json::to_string(line)
                .map_err(|error| LearnError::Serialization(error.to_string()))?,
        );
    }
    sink.extend(rendered);
    Ok(summary)
}

/// One JSONL line of an `eval-mlp` log (`kind: "mlp-episode"` or `"mlp-summary"`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind")]
enum MlpEvalLine {
    #[serde(rename = "mlp-episode")]
    Episode(MlpEpisodeRecord),
    #[serde(rename = "mlp-summary")]
    Summary(MlpSummaryRecord),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct MlpEpisodeRecord {
    schema: u32,
    backend: String,
    difficulty: String,
    difficulty_id: u8,
    seed: u64,
    win: bool,
    lost: bool,
    truncated: bool,
    rounds: u32,
    line_count: f64,
    unit_count_zero: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct MlpSummaryRecord {
    schema: u32,
    backend: String,
    difficulty: String,
    difficulty_id: u8,
    #[serde(default)]
    mode: String,
    selection: String,
    seed_start: u64,
    episodes: usize,
    wins: usize,
    clears: usize,
    clear_rate: f64,
    win_rate: f64,
    mean_rounds: f64,
    threshold: f64,
    passes_threshold: bool,
    #[serde(default)]
    unordered: bool,
    #[serde(default)]
    diagnostic_only: bool,
    #[serde(default)]
    golden_sha256: String,
    #[serde(default)]
    map_sha256: String,
    #[serde(default)]
    evidence_sha256: String,
    #[serde(default)]
    catalog_census: [usize; 4],
}

impl MlpSummaryRecord {
    fn into_summary_record(self) -> SummaryRecord {
        SummaryRecord {
            schema: LOG_SCHEMA_VERSION,
            backend: self.backend,
            profile_requested: "autonomous".to_owned(),
            profile_ran: "autonomous".to_owned(),
            difficulty: self.difficulty,
            difficulty_id: self.difficulty_id,
            seed_start: self.seed_start,
            episodes: self.episodes,
            clears: self.clears,
            clear_rate: self.clear_rate,
            win_rate: self.win_rate,
            mean_rounds: self.mean_rounds,
            threshold: self.threshold,
            passes_threshold: self.passes_threshold,
            forbidden_ranges: [[0, 299], [500, 699], [10000, 10299]],
            golden_sha256: self.golden_sha256,
            map_sha256: self.map_sha256,
            evidence_sha256: self.evidence_sha256,
            catalog_census: self.catalog_census,
            unordered: self.unordered,
            mode: self.mode,
            diagnostic_only: self.diagnostic_only,
            selection: self.selection,
            created_unix_s: 0,
        }
    }
}

fn is_mlp_log(lines: &[String]) -> bool {
    lines
        .iter()
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|v| {
                    v.get("kind")
                        .and_then(|k| k.as_str())
                        .map(|k| k == "mlp-episode" || k == "mlp-summary")
                })
                .unwrap_or(false)
        })
}

fn is_summary_line(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line)
        .ok()
        .and_then(|v| v.get("kind").and_then(|k| k.as_str()).map(|k| k == "summary" || k == "mlp-summary"))
        .unwrap_or(false)
}

fn verify_mlp_log(lines: &[String]) -> Result<VerifyReport, LearnError> {
    let mut decoded = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        decoded.push(serde_json::from_str::<MlpEvalLine>(line).map_err(|error| {
            log_bad(format!(
                "line {} is not a valid mlp log record: {error}",
                index + 1
            ))
        })?);
    }
    if decoded
        .iter()
        .filter(|line| matches!(line, MlpEvalLine::Summary(_)))
        .count()
        != 1
    {
        return Err(log_bad("the log must contain exactly one summary line"));
    }
    let Some(MlpEvalLine::Summary(summary)) = decoded.last() else {
        return Err(log_bad("the last line must be the summary"));
    };
    let summary = summary.clone();
    let mut rows: Vec<&MlpEpisodeRecord> = Vec::with_capacity(decoded.len().saturating_sub(1));
    for line in &decoded[..decoded.len() - 1] {
        match line {
            MlpEvalLine::Episode(row) => rows.push(row),
            MlpEvalLine::Summary(_) => return Err(log_bad("the summary must be the last line")),
        }
    }
    if rows.is_empty() {
        return Err(log_bad("the log has no episode rows"));
    }
    if summary.schema != 1 {
        return Err(log_bad(format!("mlp summary schema {} != 1", summary.schema)));
    }
    if summary.backend != "ordr" {
        return Err(log_bad(format!(
            "mlp summary backend {:?} != \"ordr\" (non-ordr logs are not promotion evidence)",
            summary.backend
        )));
    }
    if summary.unordered {
        return Err(log_bad(
            "mlp summary is marked unordered (--allow-unordered): not promotion evidence",
        ));
    }
    if summary.diagnostic_only {
        return Err(log_bad(
            "mlp summary is marked diagnostic_only (--allow-open-gates): not promotion evidence",
        ));
    }
    if summary.difficulty_id >= 5 && !summary.mode.eq_ignore_ascii_case("isekai") {
        return Err(log_bad(format!(
            "mlp summary for difficulty {} requires mode \"isekai\", got {:?}",
            summary.difficulty_id, summary.mode
        )));
    }
    if summary.episodes != rows.len() {
        return Err(log_bad(format!(
            "summary episodes {} != {} rows",
            summary.episodes,
            rows.len()
        )));
    }
    let required = requirement_threshold(summary.difficulty_id);
    if summary.threshold != required {
        return Err(log_bad(format!(
            "threshold {} != {required} for difficulty {}",
            summary.threshold, summary.difficulty_id
        )));
    }
    for (index, row) in rows.iter().enumerate() {
        if row.schema != 1 {
            return Err(log_bad(format!("row {index} schema {} != 1", row.schema)));
        }
        if row.backend != summary.backend || row.difficulty != summary.difficulty {
            return Err(log_bad(format!(
                "row {index} backend/difficulty disagrees with summary"
            )));
        }
        validate_eval_seeds(&[row.seed])?;
        if row.seed != summary.seed_start + index as u64 {
            return Err(log_bad(format!(
                "row {index} seed {} != {}",
                row.seed,
                summary.seed_start + index as u64
            )));
        }
        if row.difficulty_id != summary.difficulty_id {
            return Err(log_bad(format!(
                "row {index} difficulty_id {} != {}",
                row.difficulty_id, summary.difficulty_id
            )));
        }
        if row.unit_count_zero != (row.win && row.line_count == 0.0) {
            return Err(log_bad(format!(
                "row {index} unit_count_zero disagrees with win && line_count == 0"
            )));
        }
        let _ = (row.lost, row.truncated);
    }
    let clears = rows.iter().filter(|row| row.unit_count_zero).count();
    let wins = rows.iter().filter(|row| row.win).count();
    let mean_rounds = rows
        .iter()
        .map(|row| f64::from(row.rounds))
        .sum::<f64>()
        / rows.len() as f64;
    if summary.clears != clears {
        return Err(log_bad(format!(
            "summary clears {} != {clears} rows",
            summary.clears
        )));
    }
    if summary.wins != wins {
        return Err(log_bad(format!(
            "summary wins {} != {wins} rows",
            summary.wins
        )));
    }
    if (summary.clear_rate - clears as f64 / rows.len() as f64).abs() > 1e-12 {
        return Err(log_bad(format!(
            "summary clear_rate {} != {}",
            summary.clear_rate,
            clears as f64 / rows.len() as f64
        )));
    }
    if (summary.win_rate - wins as f64 / rows.len() as f64).abs() > 1e-12 {
        return Err(log_bad(format!(
            "summary win_rate {} != {}",
            summary.win_rate,
            wins as f64 / rows.len() as f64
        )));
    }
    if (summary.mean_rounds - mean_rounds).abs() > 1e-9 {
        return Err(log_bad(format!(
            "summary mean_rounds {} != {mean_rounds}",
            summary.mean_rounds
        )));
    }
    if summary.passes_threshold != (summary.clear_rate >= summary.threshold) {
        return Err(log_bad("passes_threshold is not clear_rate >= threshold"));
    }
    Ok(VerifyReport {
        episodes: rows.len(),
        clears,
        difficulty_id: summary.difficulty_id,
        unordered: summary.unordered,
    })
}

fn decode_segment_summaries(
    segment: &[String],
    out: &mut Vec<SummaryRecord>,
) -> Result<(), LearnError> {
    if segment.is_empty() {
        return Ok(());
    }
    if is_mlp_log(segment) {
        for line in segment {
            let decoded: MlpEvalLine = serde_json::from_str(line)
                .map_err(|error| LearnError::Serialization(error.to_string()))?;
            if let MlpEvalLine::Summary(summary) = decoded {
                out.push(summary.into_summary_record());
            }
        }
    } else {
        for line in segment {
            let decoded: EvalLine = serde_json::from_str(line)
                .map_err(|error| LearnError::Serialization(error.to_string()))?;
            if let EvalLine::Summary(summary) = decoded {
                out.push(summary);
            }
        }
    }
    Ok(())
}

/// Decode the `summary` (or `mlp-summary`) lines of a JSONL eval log (including mixed linear+MLP
/// concatenated logs and logs with blank lines).
pub fn summaries_from_log(lines: &[String]) -> Result<Vec<SummaryRecord>, LearnError> {
    let non_empty: Vec<String> = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .cloned()
        .collect();
    let mut summaries = Vec::new();
    let mut start = 0usize;
    for (idx, line) in non_empty.iter().enumerate() {
        if is_summary_line(line) {
            decode_segment_summaries(&non_empty[start..=idx], &mut summaries)?;
            start = idx + 1;
        }
    }
    if start < non_empty.len() {
        decode_segment_summaries(&non_empty[start..], &mut summaries)?;
    }
    Ok(summaries)
}

/// Requirement (3) ordering: every lower difficulty must have a passing evaluation before
/// `difficulty` may be evaluated or trained.
///
/// `summaries` are the summaries read back from eval logs (see [`summaries_from_log`]). A lower
/// stage with no log, or with `passes_threshold == false`, refuses the target. The lowest stage
/// needs no priors; `Nightmare` needs all five below it.
pub fn require_prior_stages_passed(
    difficulty: Difficulty,
    summaries: &[SummaryRecord],
) -> Result<(), LearnError> {
    for stage in Difficulty::ALL {
        if (stage as u8) >= (difficulty as u8) {
            break;
        }
        // A promotion log must be the holdout itself (FOUNDATION 2026-11-15): a passing number on
        // training or selection seeds is not evidence, and neither is an unordered run.
        let passed = summaries.iter().any(|summary| {
            summary.difficulty_id == stage as u8
                && summary.backend == "ordr"
                && summary.passes_threshold
                && !summary.unordered
                && !summary.diagnostic_only
                && (summary.difficulty_id < 5 || summary.mode.eq_ignore_ascii_case("isekai"))
                && summary_is_on_the_holdout(summary)
        });
        if !passed {
            return Err(LearnError::PriorStageNotPassed {
                target: difficulty as u8,
                prior: stage as u8,
                detail: format!(
                    "no evaluation log for difficulty {} has clear_rate >= its threshold",
                    stage as u8
                ),
            });
        }
    }
    Ok(())
}

/// True when a summary covers the final-judgement holdout `3000..=3019` (or `3000..=3099` for
/// 100-seed Nightmare evaluation at the 99% threshold).
pub fn summary_is_on_the_holdout(summary: &SummaryRecord) -> bool {
    let exact_20 = summary.episodes as u64
        == crate::curriculum::HOLDOUT_END_EXCLUSIVE - crate::curriculum::HOLDOUT_START;
    let nightmare_100 = summary.difficulty_id >= 6 && summary.episodes == 100;
    summary.seed_start == crate::curriculum::HOLDOUT_START && (exact_20 || nightmare_100)
}

/// One-line warning printed when `--allow-unordered` skips the ordering gate.
pub const UNORDERED_WARNING: &str = "WARNING: --allow-unordered skipped requirement (3)'s difficulty ordering; this run is NOT promotion evidence";

/// What the ordering gate decided, plus the prior summaries it read.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderDecision {
    pub prior_summaries: Vec<SummaryRecord>,
    pub unordered: bool,
}

/// CLI-facing ordering gate: `prior_log` is the raw JSONL of the prior evaluation log.
///
/// Above `EASY`, a missing or failing prior log refuses; `allow_unordered` is the only way to skip
/// the check, and it is recorded in the decision so the summary can carry `unordered: true`.
pub fn require_ordered_start(
    difficulty: Difficulty,
    prior_log: Option<&[String]>,
    allow_unordered: bool,
) -> Result<OrderDecision, LearnError> {
    let prior_summaries = match prior_log {
        Some(lines) => {
            let non_empty: Vec<String> = lines
                .iter()
                .filter(|line| !line.trim().is_empty())
                .cloned()
                .collect();
            if non_empty.is_empty() {
                return Err(log_bad("the log is empty"));
            }
            let mut all = Vec::new();
            let mut start = 0usize;
            for (idx, line) in non_empty.iter().enumerate() {
                if is_summary_line(line) {
                    let segment = &non_empty[start..=idx];
                    verify_log(segment)?;
                    all.extend(summaries_from_log(segment)?);
                    start = idx + 1;
                }
            }
            if start < non_empty.len() {
                verify_log(&non_empty[start..])?;
                all.extend(summaries_from_log(&non_empty[start..])?);
            }
            all
        }
        None => Vec::new(),
    };
    if allow_unordered && !cfg!(feature = "diagnostic") {
        return Err(LearnError::Contract(
            "--allow-unordered is not available: the difficulty ordering gate cannot be skipped \
             outside the `diagnostic` feature build (FOUNDATION 2026-11-15)"
                .to_owned(),
        ));
    }
    if allow_unordered {
        return Ok(OrderDecision {
            prior_summaries,
            unordered: true,
        });
    }
    if difficulty as u8 > 1 && prior_log.is_none() {
        return Err(LearnError::PriorStageNotPassed {
            target: difficulty as u8,
            prior: 1,
            detail: "no --prior-log was passed; pass --prior-log <PATH> with a passing evaluation log for this stage"
                .to_owned(),
        });
    }
    require_prior_stages_passed(difficulty, &prior_summaries)?;
    Ok(OrderDecision {
        prior_summaries,
        unordered: false,
    })
}

/// What a verified log contains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyReport {
    pub episodes: usize,
    pub clears: usize,
    pub difficulty_id: u8,
    pub unordered: bool,
}

fn log_bad(detail: impl Into<String>) -> LearnError {
    LearnError::BadLog(detail.into())
}

fn is_placeholder_hash(hash: &str) -> bool {
    hash.starts_with('<') || hash.len() != 64
}

/// Re-read a JSONL eval log and check that it is internally consistent.
///
/// Checks: exactly one summary as the last line; row count equals `episodes`; every seed is
/// allowed and matches the seed range; every `unit_count_zero` is `win && line_count == 0`; the
/// summary's counters are recomputable from the rows; the threshold and `passes_threshold` are
/// consistent; the content hashes and catalog census are present and well-formed.
pub fn verify_log(lines: &[String]) -> Result<VerifyReport, LearnError> {
    let non_empty: Vec<String> = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .cloned()
        .collect();
    if non_empty.is_empty() {
        return Err(log_bad("the log is empty"));
    }
    if is_mlp_log(&non_empty) {
        return verify_mlp_log(&non_empty);
    }
    let mut decoded = Vec::with_capacity(non_empty.len());
    for (index, line) in non_empty.iter().enumerate() {
        decoded.push(serde_json::from_str::<EvalLine>(line).map_err(|error| {
            log_bad(format!(
                "line {} is not a valid log record: {error}",
                index + 1
            ))
        })?);
    }
    if decoded
        .iter()
        .filter(|line| matches!(line, EvalLine::Summary(_)))
        .count()
        != 1
    {
        return Err(log_bad("the log must contain exactly one summary line"));
    }
    let Some(EvalLine::Summary(summary)) = decoded.last() else {
        return Err(log_bad("the last line must be the summary"));
    };
    let summary = summary.clone();
    let mut rows: Vec<EpisodeRecord> = Vec::with_capacity(decoded.len().saturating_sub(1));
    for line in &decoded[..decoded.len() - 1] {
        match line {
            EvalLine::Episode(row) => rows.push(row.clone()),
            EvalLine::Summary(_) => return Err(log_bad("the summary must be the last line")),
        }
    }
    if rows.is_empty() {
        return Err(log_bad("the log has no episode rows"));
    }
    if summary.schema != LOG_SCHEMA_VERSION {
        return Err(log_bad(format!(
            "summary schema {} != {LOG_SCHEMA_VERSION}",
            summary.schema
        )));
    }
    if summary.backend != "ordr" {
        return Err(log_bad(format!(
            "summary backend {:?} != \"ordr\" (non-ordr logs are not promotion evidence)",
            summary.backend
        )));
    }
    if summary.diagnostic_only {
        return Err(log_bad(
            "summary is marked diagnostic_only (--allow-open-gates): not promotion evidence",
        ));
    }
    if summary.difficulty_id >= 5 && !summary.mode.eq_ignore_ascii_case("isekai") {
        return Err(log_bad(format!(
            "summary for difficulty {} requires mode \"isekai\", got {:?}",
            summary.difficulty_id, summary.mode
        )));
    }
    if summary.episodes != rows.len() {
        return Err(log_bad(format!(
            "summary episodes {} != {} rows",
            summary.episodes,
            rows.len()
        )));
    }
    let required = requirement_threshold(summary.difficulty_id);
    if summary.threshold != required {
        return Err(log_bad(format!(
            "threshold {} != {required} for difficulty {}",
            summary.threshold, summary.difficulty_id
        )));
    }
    if is_placeholder_hash(&summary.golden_sha256)
        || is_placeholder_hash(&summary.map_sha256)
        || is_placeholder_hash(&summary.evidence_sha256)
    {
        return Err(log_bad(
            "the summary's content hashes are missing or malformed",
        ));
    }
    if summary.catalog_census.iter().sum::<usize>() != or_ordr_core::audit::FAMILY_COUNT {
        return Err(log_bad(format!(
            "catalog census {:?} does not sum to {}",
            summary.catalog_census,
            or_ordr_core::audit::FAMILY_COUNT
        )));
    }
    for (index, row) in rows.iter().enumerate() {
        if row.backend != summary.backend {
            return Err(log_bad(format!(
                "row {index} backend {:?} disagrees with summary {:?}",
                row.backend, summary.backend
            )));
        }
        validate_eval_seeds(&[row.seed])?;
        if row.episode != index + 1 {
            return Err(log_bad(format!(
                "row {index} has episode {} != {}",
                row.episode,
                index + 1
            )));
        }
        if row.seed != summary.seed_start + index as u64 {
            return Err(log_bad(format!(
                "row {index} seed {} != {}",
                row.seed,
                summary.seed_start + index as u64
            )));
        }
        if row.difficulty_id != summary.difficulty_id {
            return Err(log_bad(format!(
                "row {index} difficulty_id {} != {}",
                row.difficulty_id, summary.difficulty_id
            )));
        }
        if row.unit_count_zero != (row.win && row.line_count == 0) {
            return Err(log_bad(format!(
                "row {index} unit_count_zero disagrees with win && line_count == 0"
            )));
        }
    }
    let clears = rows.iter().filter(|row| row.unit_count_zero).count();
    let wins = rows.iter().filter(|row| row.win).count();
    let mean_rounds = rows
        .iter()
        .map(|row| f64::from(row.rounds_reached))
        .sum::<f64>()
        / rows.len() as f64;
    if summary.clears != clears {
        return Err(log_bad(format!(
            "summary clears {} != {clears} rows",
            summary.clears
        )));
    }
    if summary.clear_rate != clears as f64 / rows.len() as f64 {
        return Err(log_bad(format!(
            "summary clear_rate {} != {}",
            summary.clear_rate,
            clears as f64 / rows.len() as f64
        )));
    }
    if summary.win_rate != wins as f64 / rows.len() as f64 {
        return Err(log_bad(format!(
            "summary win_rate {} != {}",
            summary.win_rate,
            wins as f64 / rows.len() as f64
        )));
    }
    if summary.mean_rounds != mean_rounds {
        return Err(log_bad(format!(
            "summary mean_rounds {} != {mean_rounds}",
            summary.mean_rounds
        )));
    }
    if summary.passes_threshold != (summary.clear_rate >= summary.threshold) {
        return Err(log_bad("passes_threshold is not clear_rate >= threshold"));
    }
    Ok(VerifyReport {
        episodes: rows.len(),
        clears,
        difficulty_id: summary.difficulty_id,
        unordered: summary.unordered,
    })
}

/// Requirement (3)'s bar for a difficulty: `0.99` for Nightmare (이세계), `0.90` otherwise.
pub const NIGHTMARE_THRESHOLD: f64 = 0.99;

pub fn requirement_threshold(difficulty_id: u8) -> f64 {
    if difficulty_id >= 6 {
        NIGHTMARE_THRESHOLD
    } else {
        THRESHOLD
    }
}

/// The verdict for one rung of the ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusVerdict {
    /// A verified log exists and its clear rate meets the requirement.
    Pass,
    /// A verified log exists and its clear rate is below the requirement.
    Fail,
    /// No verified log, or a lower rung has not passed. This is the ordering rule working.
    Blocked,
}

impl StatusVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::Blocked => "BLOCKED",
        }
    }
}

/// The best verified log for one difficulty.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusLog {
    pub file: String,
    pub difficulty_id: u8,
    pub episodes: usize,
    pub clears: usize,
    pub clear_rate: f64,
    pub unordered: bool,
    pub catalog_census: [usize; 4],
    pub golden_sha256: String,
    pub created_unix_s: u64,
}

/// One ladder rung's status row.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusRow {
    pub difficulty_id: u8,
    pub label: String,
    pub threshold: f64,
    pub verdict: StatusVerdict,
    pub log: Option<StatusLog>,
    /// The first lower rung that is not `Pass`, for a `Blocked` row.
    pub blocked_by: Option<u8>,
    /// Logs claiming this difficulty that failed `verify_log`, with the reason.
    pub rejected: Vec<(String, String)>,
}

impl StatusRow {
    pub fn is_isekai(&self) -> bool {
        self.difficulty_id >= 6
    }
}

/// The whole scoreboard.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusReport {
    pub rows: Vec<StatusRow>,
    /// Verified logs whose difficulty could not be attributed.
    pub rejected_files: Vec<(String, String)>,
    /// The highest-difficulty verified log, for the provenance line.
    pub best: Option<StatusLog>,
    /// True only when every rung up to the highest one with a verified log is `Pass`.
    pub pass: bool,
}

fn difficulty_label(id: u8) -> String {
    let difficulty = match id {
        1 => Difficulty::Easy,
        2 => Difficulty::Normal,
        3 => Difficulty::Hard,
        4 => Difficulty::Hell,
        5 => Difficulty::God,
        6 => Difficulty::Nightmare,
        _ => Difficulty::Easy,
    };
    Stage::from_difficulty(difficulty).korean_label().to_owned()
}

fn summary_of(lines: &[String]) -> Option<SummaryRecord> {
    for line in lines.iter().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(EvalLine::Summary(summary)) = serde_json::from_str::<EvalLine>(trimmed) {
            return Some(summary);
        }
        if let Ok(MlpEvalLine::Summary(summary)) = serde_json::from_str::<MlpEvalLine>(trimmed) {
            return Some(summary.into_summary_record());
        }
    }
    None
}

/// Build the scoreboard from `(file name, raw JSONL lines)` pairs.
///
/// Only logs that pass [`verify_log`] are counted; a rejected log is attributed to its claimed
/// difficulty when it parses, and its reason is kept so it is never silently skipped.
pub fn status_from_logs(logs: &[(String, Vec<String>)]) -> StatusReport {
    #[derive(Default)]
    struct Bucket {
        best: Option<StatusLog>,
        rejected: Vec<(String, String)>,
    }
    let mut buckets: Vec<Bucket> = (0..6).map(|_| Bucket::default()).collect();
    let mut rejected_files = Vec::new();

    for (file, lines) in logs {
        match verify_log(lines) {
            Ok(_) => {
                let Some(summary) = summary_of(lines) else {
                    rejected_files.push((file.clone(), "no summary line".to_owned()));
                    continue;
                };
                let id = summary.difficulty_id;
                if !(1..=6).contains(&id) {
                    rejected_files.push((file.clone(), format!("difficulty_id {id} out of range")));
                    continue;
                }
                let candidate = StatusLog {
                    file: file.clone(),
                    difficulty_id: id,
                    episodes: summary.episodes,
                    clears: summary.clears,
                    clear_rate: summary.clear_rate,
                    unordered: summary.unordered,
                    catalog_census: summary.catalog_census,
                    golden_sha256: summary.golden_sha256.clone(),
                    created_unix_s: summary.created_unix_s,
                };
                let bucket = &mut buckets[(id - 1) as usize];
                let better = match &bucket.best {
                    None => true,
                    Some(current) => {
                        (
                            candidate.clear_rate,
                            candidate.episodes,
                            candidate.created_unix_s,
                        ) > (current.clear_rate, current.episodes, current.created_unix_s)
                    }
                };
                if better {
                    bucket.best = Some(candidate);
                }
            }
            Err(error) => {
                let reason = error.to_string();
                match summary_of(lines) {
                    Some(summary) if (1..=6).contains(&summary.difficulty_id) => {
                        buckets[(summary.difficulty_id - 1) as usize]
                            .rejected
                            .push((file.clone(), reason));
                    }
                    _ => rejected_files.push((file.clone(), reason)),
                }
            }
        }
    }

    let mut rows = Vec::with_capacity(6);
    let mut first_blocker: Option<u8> = None;
    for (index, bucket) in buckets.into_iter().enumerate() {
        let id = index as u8 + 1;
        let threshold = requirement_threshold(id);
        let (verdict, blocked_by) = match (&bucket.best, first_blocker) {
            (_, Some(prior)) => (StatusVerdict::Blocked, Some(prior)),
            (None, None) => {
                first_blocker = Some(id);
                (StatusVerdict::Blocked, None)
            }
            (Some(log), None) => {
                if log.clear_rate >= threshold {
                    (StatusVerdict::Pass, None)
                } else {
                    first_blocker = Some(id);
                    (StatusVerdict::Fail, None)
                }
            }
        };
        rows.push(StatusRow {
            difficulty_id: id,
            label: difficulty_label(id),
            threshold,
            verdict,
            log: bucket.best,
            blocked_by,
            rejected: bucket.rejected,
        });
    }

    let highest_with_log = rows
        .iter()
        .filter(|row| row.log.is_some())
        .map(|row| row.difficulty_id)
        .max();
    let pass = highest_with_log.is_some_and(|highest| {
        rows.iter()
            .filter(|row| row.difficulty_id <= highest)
            .all(|row| row.verdict == StatusVerdict::Pass)
    });
    let best = rows
        .iter()
        .filter_map(|row| row.log.clone())
        .max_by_key(|log| log.difficulty_id);

    StatusReport {
        rows,
        rejected_files,
        best,
        pass,
    }
}

/// Measured host constant, not a map rule: peak RSS divided by episodes at `--threads 4
/// --passes 1` on this machine -- 8 episodes 3,441 MB, 16 8,041 MB, 32 13,878 MB, 64 30,775 MB,
/// i.e. roughly 480 MB per episode held in the pass batch. The slope is essentially independent of
/// `--threads` (8 episodes at 1 thread = 3,398 MB), so the batch, not the worker count, is what the
/// budget has to bound. The figure covers the batch's simulator lifetime and its retained rollout
/// traces together.
pub const PER_EPISODE_MB: u64 = 480;

/// Default `--memory-budget-gb`: 45 of this host's 61.7 GB leaves ~16 GB for the operator's own
/// work while still holding a 96-episode batch (`45 * 1024 / 480`).
pub const DEFAULT_MEMORY_BUDGET_GB: u64 = 45;

/// The resolved memory plan a run prints before its first episode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryPlan {
    /// Episodes the run rolls out in total.
    pub episodes: usize,
    /// Largest batch rolled out before an update (training) and a drop; at most
    /// [`batch_cap_for_budget`]`(budget)` and at most `episodes`.
    pub chunk: usize,
    /// `chunk * PER_EPISODE_MB`: the batch's projected peak, not the whole process's RSS.
    pub projected_mb: u64,
    pub budget_mb: u64,
}

impl MemoryPlan {
    /// Updates per pass (training) or chunks (evaluation) the run performs.
    pub fn chunk_count(&self) -> usize {
        self.episodes.div_ceil(self.chunk.max(1))
    }

    /// True when the batch had to be split, i.e. when the update cadence changes.
    pub fn is_chunked(&self) -> bool {
        self.episodes > self.chunk
    }

    /// False only when even one episode exceeds the budget: chunking cannot help, so the caller
    /// must refuse before the first simulator exists.
    pub fn within_budget(&self) -> bool {
        self.projected_mb <= self.budget_mb
    }
}

impl std::fmt::Display for MemoryPlan {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "memory: {} episodes, chunk {}, projected peak <= {} MB of {} MB budget",
            self.episodes, self.chunk, self.projected_mb, self.budget_mb
        )
    }
}

/// Largest batch a budget allows: `(budget_gb * 1024) / PER_EPISODE_MB`, never below one episode.
///
/// One episode always passes through, so a caller with a sub-episode budget still makes progress;
/// [`memory_plan`] is what refuses a budget that cannot hold even that one.
pub fn batch_cap_for_budget(memory_budget_gb: u64) -> usize {
    let budget_mb = memory_budget_gb.saturating_mul(1024);
    usize::try_from((budget_mb / PER_EPISODE_MB).max(1)).unwrap_or(usize::MAX)
}

/// The plan for a run. `chunk` is never below one: a single episode is the smallest batch there is,
/// so a budget below [`PER_EPISODE_MB`] reports `within_budget() == false` instead of pretending a
/// chunk could be made smaller.
pub fn memory_plan(episodes: usize, memory_budget_gb: u64) -> MemoryPlan {
    let chunk = batch_cap_for_budget(memory_budget_gb).min(episodes.max(1));
    MemoryPlan {
        episodes,
        chunk,
        projected_mb: chunk as u64 * PER_EPISODE_MB,
        budget_mb: memory_budget_gb.saturating_mul(1024),
    }
}

/// What one training pass changed.
#[derive(Debug, Clone, PartialEq)]
pub struct PassReport {
    pub pass: usize,
    /// Policy updates applied in this pass: 1 unless the memory budget forced chunking.
    pub chunks: usize,
    pub update: ReinforceUpdate,
    /// Mean `observation.round` over the pass's rollouts: the surviving-round trend. It is the only
    /// learner-side number that shows survival improving while the clear rate is still 0.
    pub mean_rounds: f64,
    /// Episodes whose rollout ended in a clear.
    pub clears: usize,
}

/// REINFORCE passes over train-split seeds, exactly `autonomous_rl.train_passes`.
///
/// This is the production default: seeds are rolled out in chunks of at most
/// [`batch_cap_for_budget`]`(`[`DEFAULT_MEMORY_BUDGET_GB`]`)`, one update per chunk (see
/// [`run_training_capped`]). Use that entry point to pick another budget.
///
/// # Threading
///
/// Episodes are independent, so a pass fans its rollouts out over the current rayon pool and joins
/// before the update. Two things keep the result independent of the pool size:
///
/// * each episode's uniforms come from [`seed_stream`] seeded by that episode's seed, so no draw
///   depends on which thread ran which episode or in what order;
/// * the fan-out returns results in seed order (`par_iter().collect()` is order-preserving) and the
///   per-pass totals are summed serially in that order, so `mean_rounds` is bit-for-bit the same
///   float at any thread count. [`reinforce_batch`] stays serial and ordered: its arithmetic is a
///   float reduction whose order is part of the pinned update.
pub fn run_training<S, F>(
    policy: &mut LinearSoftmaxPolicy,
    spec: &TrainSpec,
    make_sim: F,
) -> Result<Vec<PassReport>, LearnError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    run_training_capped(policy, spec, DEFAULT_MEMORY_BUDGET_GB, make_sim)
}

/// Learning contract (FOUNDATION 2026-11-15): a training trace's return is the terminal win/loss
/// reward only, `+1` clear, `-1` defeat, `0` truncation. A shaped return (any other value, e.g. a
/// `EpisodeConfig::shaping` simulator) is refused unless built with the `diagnostic` feature.
pub fn check_win_loss_reward(trace: &EpisodeTrace) -> Result<(), LearnError> {
    if cfg!(feature = "diagnostic") {
        return Ok(());
    }
    let reward = trace.reward;
    let ok = if trace.truncated {
        reward == 0.0
    } else {
        reward == 1.0 || reward == -1.0 || reward == 0.0
    };
    if ok {
        Ok(())
    } else {
        Err(LearnError::Contract(format!(
            "training return {reward} (truncated: {}) is not a win/loss reward in {{-1, 0, +1}}; \
             reward shaping is refused (FOUNDATION 2026-11-15)",
            trace.truncated
        )))
    }
}

/// [`run_training`] with an explicit host memory budget, in GB.
///
/// # Batching
///
/// Each pass rolls its seeds out in chunks of at most [`batch_cap_for_budget`]`(memory_budget_gb)`.
/// A chunk is joined, updated with [`reinforce_batch`], and then dropped -- its simulators, its
/// traces and its gradient -- before the next chunk starts, so the batch peak is one chunk instead
/// of every seed at once. The projection uses [`PER_EPISODE_MB`], a measured host constant.
///
/// # Update cadence
///
/// The policy is updated once per chunk, not once per pass. That is the deliberate consequence of
/// a memory-capped run: holding every seed's trace until the end of the pass is what the measured
/// 480 MB/episode buys, and the advantage arithmetic (batch mean baseline, `V(round)`, unit scale)
/// is defined over the batch, so a bounded batch is a bounded update. A run whose seed count is at
/// or below the cap is a single chunk, and its arithmetic is bit-identical to the pre-chunking
/// runner. Determinism is unaffected: the chunk boundaries are a pure function of the seed count
/// and the budget, so two runs with the same budget do the same splits and the same updates.
pub fn run_training_capped<S, F>(
    policy: &mut LinearSoftmaxPolicy,
    spec: &TrainSpec,
    memory_budget_gb: u64,
    make_sim: F,
) -> Result<Vec<PassReport>, LearnError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let seeds = spec.seeds.as_slice();
    let passes = spec.passes;
    let max_steps = spec.max_steps;
    let config = &spec.config;
    validate_train_seeds(seeds)?;
    if seeds.is_empty() {
        return Err(LearnError::BadEpisodeCount(0));
    }
    if passes == 0 {
        return Err(LearnError::BadPassCount(passes));
    }
    let chunk = batch_cap_for_budget(memory_budget_gb);
    let mut reports = Vec::with_capacity(passes);
    // The outer pass loop is serial: pass N+1 rolls out under the weights pass N produced.
    for pass in 0..passes {
        let weights_before = policy.weights.clone();
        let mut updates = Vec::with_capacity(seeds.len().div_ceil(chunk));
        let mut total_rounds = 0.0;
        let mut clears = 0usize;
        for chunk_seeds in seeds.chunks(chunk) {
            let outcomes: Vec<(EpisodeTrace, f64, bool)> = chunk_seeds
                .par_iter()
                .map(|seed| {
                    let mut sim = make_sim(*seed);
                    sim.reset(*seed);
                    let mut uniform = seed_stream(*seed);
                    let episode = rollout(&mut sim, policy, &mut uniform, max_steps)?;
                    Ok((episode.trace, episode.observation.round, episode.won))
                })
                .collect::<Result<Vec<_>, LearnError>>()?;
            let mut batch = Vec::with_capacity(outcomes.len());
            for (trace, rounds, won) in outcomes {
                check_win_loss_reward(&trace)?;
                total_rounds += rounds;
                if won {
                    clears += 1;
                }
                batch.push(trace);
            }
            let update = reinforce_batch(policy, &batch, config)?;
            // The chunk's traces and their per-episode gradients end here, inside the budget.
            drop(batch);
            updates.push(update);
        }
        reports.push(fold_pass(
            pass,
            updates,
            &weights_before,
            policy,
            total_rounds / seeds.len() as f64,
            clears,
        ));
    }
    Ok(reports)
}

/// How a CEM candidate's episode is played when it is scored.
///
/// CEM orders candidates by their score, so the score has to measure the thing the candidate
/// actually is. A linear policy whose weights sit on action-identity slots has a state-independent
/// logit, so under [`Selection::Argmax`] it is a fixed priority order - the form a hand-written
/// clearing policy takes. Under [`Selection::Sample`] the same weights instead give a nearly
/// uniform random walk, which is a different objective and, at a binary clear reward, an
/// almost-always-losing one. CEM training therefore scores with `Argmax`; `Sample` is kept for
/// callers that deliberately want the stochastic policy (REINFORCE needs the log-prob).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Selection {
    /// Draw an action from the softmax, as `rollout` does.
    Sample,
    /// Take the highest-scoring legal action, so the policy plays its own preferred order.
    Argmax,
}

impl Default for Selection {
    /// [`Selection::Sample`]: the behaviour every pre-field log was produced with.
    fn default() -> Self {
        Self::Sample
    }
}

impl Selection {
    /// The name this selection is recorded under on a summary line.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sample => "sample",
            Self::Argmax => "argmax",
        }
    }
}

/// `serde` default for [`SummaryRecord::selection`]: a log written before the field existed was a
/// sampled run.
fn selection_sample_name() -> String {
    Selection::Sample.as_str().to_owned()
}

/// Score one weight vector by its unit-count-0 clear rate over `seeds`, then by its win rate.
///
/// The map's promotion metric is `unit_count_zero` - a win whose lane is also empty - so a strict
/// clear has to outrank a plain win here. This score used to read the win flag alone, which was
/// measured on normal to buy the wrong ending: the held policy won 18 of 100 seeds and met the gate
/// on 1, because 17 of those wins still had 28-35 units alive on the lane at the final round. No
/// amount of search could promote on a signal that ignored the gate.
///
/// Rounds reached, army size, story stage, fusions, `boss_progress` and every other counter stay out
/// of the ordering entirely (FOUNDATION 2026-11-15 removed the former `boss_progress` tie-break):
/// the fitness is a pure function of `(unit-count-0 clears, wins)`. The project contract is a
/// win/loss reward with no reward shaping. The shaped variant exists only in the non-default
/// `diagnostic` feature build and is unreachable from the training CLI.
pub fn cem_score<S, F>(
    weights: &[f64],
    seeds: &[u64],
    max_steps: usize,
    difficulty: Difficulty,
    selection: Selection,
    make_sim: &F,
) -> Result<f64, LearnError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let policy = LinearSoftmaxPolicy::with_weights(weights.to_vec())?;
    if seeds.is_empty() {
        return Err(LearnError::BadEpisodeCount(0));
    }
    let outcomes = seeds
        .par_iter()
        .map(|seed| {
            let mut sim = make_sim(*seed);
            sim.reset(*seed);
            match selection {
                Selection::Sample => {
                    let mut uniform = seed_stream(*seed);
                    rollout(&mut sim, &policy, &mut uniform, max_steps).map(|episode| {
                        (
                            episode.won,
                            boss_progress(&episode.observation),
                            strict_clear(episode.won, &episode.observation),
                        )
                    })
                }
                Selection::Argmax => crate::reinforce::rollout_argmax(&mut sim, &policy, max_steps)
                    .map(|episode| {
                        (
                            episode.won,
                            boss_progress(&episode.observation),
                            strict_clear(episode.won, &episode.observation),
                        )
                    }),
            }
        })
        .collect::<Result<Vec<(bool, f64, bool)>, LearnError>>()?;
    let wins = outcomes.iter().filter(|(won, _, _)| *won).count() as f64;
    let strict = outcomes.iter().filter(|(_, _, s)| *s).count() as f64;
    let _ = difficulty;
    // The ladder promotes on `unit_count_zero` - a win whose lane is ALSO empty - but this score
    // used to read only the win flag. That mismatch was measured on normal: the held policy won 18
    // of 100 seeds and met the gate on 1, because 17 of those 18 wins still had 28-35 units alive on
    // the lane at the final round. Optimising wins therefore bought an ending the gate does not
    // count, so no amount of CEM could promote.
    //
    // The two counts are folded lexicographically rather than as a weighted sum: `strict` outranks
    // `wins` exactly, and `wins` still outranks every loss. `wins <= n` and `strict <= wins`, so
    // `strict * (n + 1) + wins` orders candidates by strict clears first, then by wins, and the
    // whole thing divided by `n * (n + 1)` keeps it on a 0..1 scale. A weighted sum would have let
    // enough plain wins outweigh a strict clear (at n = 8, `strict/n + wins/n * 0.5` scores one
    // strict clear equal to two plain wins), which is the same defect in a new form.
    //
    // `wins` stays in the score on purpose: strict clears are rare on normal (1 in 100), so a
    // strict-only objective would hand the search a nearly flat surface and throw away the win
    // signal that already separates candidates.
    //
    // No other term: candidates with equal (strict, wins) tie exactly (FOUNDATION 2026-11-15).
    let n = seeds.len() as f64;
    let rank = (strict * (n + 1.0) + wins) / (n * (n + 1.0));
    Ok(rank)
}

/// CEM score that reads the step reward instead of only the win flag.
///
/// [`cem_score`] counts wins, so a shaped reward is discarded before it can order candidates and
/// `--shaping` is inert under `--algorithm cem`. This variant reads the episode's accumulated
/// shaped reward (`EpisodeRollout.trace.reward`) and the round it reached.
///
/// The terms are ordered so an unproductive candidate can never outrank a productive one:
///
/// 1. **Clear rate** dominates (weight 1000). The map's win/loss is the promotion rule; the other
///    terms only order the candidates a win flag cannot separate.
/// 2. **Rounds reached** comes next (weight 10). This term exists because potential-based shaping
///    alone has an inaction attractor: `shape_potential` falls when the army takes losses, so an
///    episode that does nothing scores exactly `0` while every episode that advances and loses
///    units scores negative. Without a monotone progress term the search converges on `noop`,
///    which is the observed `best_score == 0.0000` with a negative `mean_score`.
/// 3. **Shaped return** breaks ties inside one round band (weight 1).
///
/// The shaped term is `φ(s_T) − φ(s_0)` by construction (the correction telescopes over the
/// episode), so it measures how far the episode moved the potential, not what it collected.
///
/// DIAGNOSTIC ONLY (FOUNDATION 2026-11-15): compiled only with `--features diagnostic`. It mixes
/// boss damage, rounds and a shaped return into the fitness, which the learning contract forbids.
#[cfg(feature = "diagnostic")]
pub fn cem_score_shaped<S, F>(
    weights: &[f64],
    seeds: &[u64],
    max_steps: usize,
    difficulty: Difficulty,
    selection: Selection,
    make_sim: &F,
) -> Result<f64, LearnError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    let policy = LinearSoftmaxPolicy::with_weights(weights.to_vec())?;
    if seeds.is_empty() {
        return Err(LearnError::BadEpisodeCount(0));
    }
    let last_round = last_round_of(difficulty);
    let outcomes = seeds
        .par_iter()
        .map(|seed| {
            let mut sim = make_sim(*seed);
            sim.reset(*seed);
            match selection {
                Selection::Sample => {
                    let mut uniform = seed_stream(*seed);
                    rollout(&mut sim, &policy, &mut uniform, max_steps).map(|episode| {
                            let over = f64::from(episode.observation.line_count)
                                / f64::from(difficulty.line_limit(episode.observation.round as u32)).max(1.0);
                            (episode.won, episode.trace.reward, episode.observation.round, episode.stalled, over, boss_progress(&episode.observation))
                        })
                }
                Selection::Argmax => {
                    crate::reinforce::rollout_argmax(&mut sim, &policy, max_steps).map(|episode| {
                        let over = f64::from(episode.observation.line_count)
                            / f64::from(difficulty.line_limit(episode.observation.round as u32)).max(1.0);
                        (episode.won, episode.trace.reward, episode.observation.round, episode.stalled, over, boss_progress(&episode.observation))
                    })
                }
            }
        })
        .collect::<Result<Vec<(bool, f64, f64, bool, f64, f64)>, LearnError>>()?;
    let count = outcomes.len() as f64;
    let wins = outcomes.iter().filter(|(won, _, _, _, _, _)| *won).count() as f64;
    // Reaching a round is not progress by itself: the measured failure is lane overflow
    // (`episode.rs:4684-4692`, `line_limit` 100 on easy against a measured 100..119 lane), so the
    // round is only credited in proportion to how far the lane stayed under its cap. Without this
    // factor a candidate that advances with a saturated lane scores the same as one that advances
    // with room to spare, and a policy that keeps calling `advance` is rewarded for exactly the
    // overflow that ends its episode.
    // A stall is a policy that revisits the same round >400 times, so it is a failure -- but it is
    // not the *same* failure as doing nothing, and scoring both as exactly 0.0 destroys the only
    // ordering a from-zero generation has. Measured: a `sigma=3.0` draw reached round 5 with
    // `line_count 34` (worth `(5/41)*(1-0.34)*10 = 0.80`) and scored 0.0, bit-identical to a
    // candidate that never left round 1, so every generation tied and CEM could only flare sigma to
    // its 8.0 ceiling. The round term therefore keeps its value and pays a stall penalty instead of
    // being zeroed; the penalty is below one round of progress so a non-stalled candidate always
    // outranks a stalled one at equal depth.
    const STALL_PENALTY: f64 = 0.5;
    let round_frac = outcomes
        .iter()
        .map(|(_, _, round, stalled, over, _)| {
            let headroom = (1.0 - over).clamp(0.0, 1.0);
            let reached = (*round / last_round).clamp(0.0, 1.0) * headroom;
            if *stalled {
                (reached - STALL_PENALTY).max(0.0)
            } else {
                reached
            }
        })
        .sum::<f64>()
        / count;
    // The shaped term is a potential difference accumulated along a *complete* episode, so it is
    // only comparable between episodes that ran to the same kind of end; a truncated stall keeps
    // its accumulated reward, which is what gives near-miss candidates a gradient.
    let shaped_mean = outcomes
        .iter()
        .map(|(_, reward, _, _, _, _)| *reward)
        .sum::<f64>()
        / count;
    // A clear is the only promotion term. Everything else orders candidates inside the
    // non-clearing band, and the ordering has to point at the failure the run actually shows:
    // an episode that only advances loses on lane overflow (`episode.rs:4684-4692`, `line_limit`
    // 100 on easy against a measured 100..119 lane), so *reaching a round* is not progress by
    // itself -- reaching it with a shorter lane is. The round term is therefore weighted by the
    // fraction of the episode's own life that the lane spent under the cap, and the shaped term
    // keeps only its positive part: potential shaping here falls whenever the army takes losses
    // (`shape_potential` reads `dmg`, `env.rs:3005-3018`), so its negative tail punishes exactly
    // the fighting a clearing policy must do.
    // The requirement's metric is `unit_count_zero = win && line_count == 0` (the map's
    // `최종 유닛 카운트 0`, `war3map-recovered.j:56387` with `qp` written from `iv` at `:62332`). A plain
    // clear does not satisfy it: measured on Normal, the encoded vector clears 5/100 with
    // `line_count` 13..31. So the unit-count-0 rate is promoted ahead of the clear rate, and
    // the headroom term is replaced by a `line == 0` fraction -- `(2.0 - over).clamp(0,1)`
    // scored an empty lane and a saturated one identically at `over >= 1`, which gave the
    // search no reason to empty the lane.
    let zero = outcomes
        .iter()
        .filter(|(won, _, _, _, over, _)| *won && *over <= f64::EPSILON)
        .count() as f64;
    // The shaped term's docstring calls it a tie-break `inside one round band (weight 1)`, but its
    // measured magnitude on Normal is ~125 (`shape_potential` reads army `dmg`, `env.rs:3005-3018`),
    // so it dominated every term except a clear: `ck_norm1/2/3` all parked at a shaped score of
    // 131..385 while the lane stayed at 32..37 units. Clamping it to [0, 1] restores the ordering
    // the weights already declare -- unit-count-0 first, clears second, rounds third, shaping last.
    Ok(zero / count * 10_000.0
        + wins / count * 1000.0
        // Boss damage dominates the failing band. Measured: `round_frac` scores every Normal
        // boss-round defeat identically (all reach round 50), so with a boss weight below the
        // round weight the band stayed flat and 30 generations moved the residue by nothing
        // (`ck_norm7`/`ck_norm8` both 3,244,935). At 200.0 one point of bar removed is worth
        // twenty rounds of progress, which is what makes the residue the thing the search optimises
        // - and a clear still outranks it by 5x through `wins`/`zero`.
        + outcomes.iter().map(|(_, _, _, _, _, bp)| *bp).sum::<f64>() / count * 200.0
        + round_frac * 10.0
        + shaped_mean.max(0.0).min(1.0))
}

/// The fraction of a boss's health bar the army removed, on a 0..1 scale.
///
/// `round_frac` alone cannot tell two boss defeats apart: a Normal episode that reaches round 50
/// and leaves 15% of the bar scores exactly what one leaving 85% scores, so the search had no
/// reason to spend a gold on boss damage. Measured on Normal (`ck_norm2`, 8 seeds) the army already
/// removed 82..85% of the bar and still failed, which means every improvement available to the
/// policy was invisible to the CEM band. This term makes the shortfall visible without touching
/// the promotion terms: a boss kill still enters the score through `wins`/`zero`, and this term
/// only orders candidates inside the failing band, below one round of progress (`1.0 * 10.0`).
///
/// Zero when no boss stood at the end of the episode: an episode that never reached a boss round
/// must not be scored as if it had removed a whole bar.
/// The ladder's own promotion test, applied to a rollout: a win whose lane is also empty.
///
/// `curriculum::unit_count_zero` (`curriculum.rs:297-302`) is `win && ucz_strict`, and the eval log
/// computes `unit_count_zero` as `win && line_count == 0` (`eval.rs:35-40`). The CEM score has to
/// read the same predicate, or the search is paid for an ending the gate does not count. Both
/// halves are on the rollout's final observation, so this needs no extra simulator state.
fn strict_clear(won: bool, observation: &crate::linear::Observation) -> bool {
    won && observation.line_count == 0.0
}

fn boss_progress(observation: &crate::linear::Observation) -> f64 {    let Some(left) = observation.boss_hp_left else {
        return 0.0;
    };
    let max_hp = observation.boss_max_hp;
    if max_hp <= 0.0 {
        return 0.0;
    }
    ((max_hp - left) / max_hp).clamp(0.0, 1.0)
}

/// The last round of a difficulty, used to put "which round did this reach" on a 0..1 scale.
///
/// Mirrors `EpisodeState::end_round` (`episode.rs:3996-4002`), which is Easy 41, Normal 51, and 66
/// for every harder difficulty. Kept as a local copy because the learner never holds an
/// `EpisodeState`; a drift here only changes the CEM tie-break scale, never the win condition.
/// Used only by the `diagnostic`-feature shaped score.
#[cfg(feature = "diagnostic")]
fn last_round_of(difficulty: Difficulty) -> f64 {
    match difficulty {
        Difficulty::Easy => 41.0,
        Difficulty::Normal => 51.0,
        Difficulty::Hard | Difficulty::Hell | Difficulty::God | Difficulty::Nightmare => 66.0,
    }
}

/// The model-selection band `4000..=4019` (FOUNDATION 2026-11-15): pick between checkpoints or
/// CEM runs here. It is disjoint from the train split `2000..3000`, from the final holdout
/// `3000..3020`, and from every forbidden range. It is never a fitness signal inside a run and
/// never promotion evidence.
///
/// History: CEM used to score candidates on `600..=619` (exactly the old holdout, i.e.
/// selection-on-test) and then on `2400..=2419`, a fixed band chosen independently of the run's
/// own training seeds. CEM now scores on the run's own validated training seeds.
pub const VALIDATION_BAND: [u64; 20] = [
    4000, 4001, 4002, 4003, 4004, 4005, 4006, 4007, 4008, 4009, 4010, 4011, 4012, 4013, 4014, 4015,
    4016, 4017, 4018, 4019,
];

/// Compile-time pin: the selection band is exactly `SELECTION_SPLIT` and never touches the
/// holdout or the train split. A future edit that re-points it cannot compile.
const _: () = {
    let mut index = 0; // `while` because `const fn` iterators are not available on the pinned MSRV.
    while index < VALIDATION_BAND.len() {
        let seed = VALIDATION_BAND[index];
        assert!(
            !(seed >= crate::curriculum::HOLDOUT_START
                && seed < crate::curriculum::HOLDOUT_END_EXCLUSIVE),
            "the selection band must not contain a holdout seed"
        );
        assert!(
            seed >= crate::curriculum::SELECTION_SPLIT.start
                && seed < crate::curriculum::SELECTION_SPLIT.end,
            "the selection band must live in SELECTION_SPLIT"
        );
        index += 1;
    }
};

/// Train by cross-entropy search over the policy weights.
///
/// Learning contract (FOUNDATION 2026-11-15):
/// * fitness is [`cem_score`] only: unit-count-0 clears, then wins. `shaped = true` is refused
///   unless the crate is built with the non-default `diagnostic` feature;
/// * the search starts from the zero mean: `spec.initial_mean` (a hand-written, encoded or
///   replay-derived prior) is refused unless built with `diagnostic`;
/// * candidates are scored on the run's own training seeds (`spec.seeds`, validated against the
///   train split), never on the selection band or the holdout.
pub fn run_cem_training<S, F>(
    spec: &TrainSpec,
    cem: &crate::cem::CemConfig,
    generations: usize,
    shaped: bool,
    make_sim: F,
) -> Result<(LinearSoftmaxPolicy, Vec<crate::cem::GenerationReport>), LearnError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    if spec.seeds.is_empty() {
        return Err(LearnError::BadEpisodeCount(0));
    }
    validate_train_seeds(&spec.seeds)?;
    if shaped && !cfg!(feature = "diagnostic") {
        return Err(LearnError::Contract(
            "shaped CEM fitness is refused: reward is win/loss only (FOUNDATION 2026-11-15)"
                .to_owned(),
        ));
    }
    if spec.initial_mean.is_some() && !cfg!(feature = "diagnostic") {
        return Err(LearnError::Contract(
            "a CEM initial mean is refused: training starts from zero (no hand, encoded or replay \
             prior; FOUNDATION 2026-11-15)"
                .to_owned(),
        ));
    }
    let width = crate::linear::FEATURE_WIDTH;
    let initial = spec.initial_mean.as_deref().unwrap_or(&[]);
    // Every candidate is scored on the SAME seeds, and the seed set does not drift as the search
    // advances, so a candidate's score is comparable with its siblings'. The seeds are the run's
    // own (validated) training seeds, cycled to `episodes_per_candidate`.
    let picked: Vec<u64> = spec
        .seeds
        .iter()
        .copied()
        .cycle()
        .take(cem.episodes_per_candidate)
        .collect();
    crate::cem::run_cem(width, cem, spec.seeds[0], generations, initial, |weights| {
        #[cfg(feature = "diagnostic")]
        if shaped {
            return cem_score_shaped(
                weights,
                &picked,
                spec.max_steps,
                spec.difficulty,
                Selection::Argmax,
                &make_sim,
            );
        }
        cem_score(
            weights,
            &picked,
            spec.max_steps,
            spec.difficulty,
            Selection::Argmax,
            &make_sim,
        )
    })
}

/// Fold a pass's chunk updates into the single row the pass prints.
///
/// A single-chunk pass is reported verbatim, so a run at or below the batch cap prints exactly the
/// numbers it printed before chunking existed.
fn fold_pass(
    pass: usize,
    updates: Vec<ReinforceUpdate>,
    weights_before: &[f64],
    policy: &LinearSoftmaxPolicy,
    mean_rounds: f64,
    clears: usize,
) -> PassReport {
    let chunks = updates.len();
    let update = if chunks <= 1 {
        updates
            .into_iter()
            .next()
            .expect("a pass runs at least one chunk")
    } else {
        fold_updates(&updates, weights_before, &policy.weights)
    };
    PassReport {
        pass,
        chunks,
        update,
        mean_rounds,
        clears,
    }
}

/// One `ReinforceUpdate` for a chunked pass.
///
/// Counters are summed, `baseline` is the pass mean return weighted by each chunk's `n_used`,
/// `advantages` are concatenated in seed order, `param_delta_l2` is the net movement over the pass,
/// and `grad_l2` is the L2 norm of the chunk gradients stacked -- a diagnostic only, since it is
/// not the norm of the net step the chunked cadence actually took.
fn fold_updates(
    updates: &[ReinforceUpdate],
    weights_before: &[f64],
    weights_after: &[f64],
) -> ReinforceUpdate {
    let n_used: usize = updates.iter().map(|update| update.n_used).sum();
    let baseline = if n_used == 0 {
        None
    } else {
        let weighted: f64 = updates
            .iter()
            .filter_map(|update| update.baseline.map(|value| value * update.n_used as f64))
            .sum();
        Some(weighted / n_used as f64)
    };
    ReinforceUpdate {
        applied: updates.iter().any(|update| update.applied),
        n_used,
        n_truncated_excluded: updates
            .iter()
            .map(|update| update.n_truncated_excluded)
            .sum(),
        no_return_variation: updates.iter().all(|update| update.no_return_variation),
        baseline,
        baseline_mode: updates[0].baseline_mode,
        advantage_scale: updates[0].advantage_scale,
        advantages: updates
            .iter()
            .flat_map(|update| update.advantages.iter().copied())
            .collect(),
        param_delta_l2: l2_difference(weights_before, weights_after),
        grad_l2: updates
            .iter()
            .map(|update| update.grad_l2 * update.grad_l2)
            .sum::<f64>()
            .sqrt(),
        param_l2: weights_after
            .iter()
            .map(|value| value * value)
            .sum::<f64>()
            .sqrt(),
        all_finite: updates.iter().all(|update| update.all_finite)
            && weights_after.iter().all(|value| value.is_finite()),
    }
}

fn l2_difference(before: &[f64], after: &[f64]) -> f64 {
    before
        .iter()
        .zip(after)
        .map(|(left, right)| (right - left) * (right - left))
        .sum::<f64>()
        .sqrt()
}

/// Convenience: the evaluation holdout's 20 seeds (`3000..=3019`), for when no explicit range is
/// given. The validation band is wider than the holdout, so this returns the holdout constant rather
/// than the whole band.
pub fn validation_seeds() -> Vec<u64> {
    HOLDOUT_SEEDS.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{BanditSim, Lcg};

    #[test]
    fn forbidden_seeds_fail_closed() {
        for seed in [0, 299, 500, 600, 699, 10000, 10299] {
            assert!(validate_eval_seeds(&[seed]).is_err(), "seed {seed}");
        }
        for seed in [300, 499, 700, 3000, 4000, 9999, 10300] {
            assert!(validate_eval_seeds(&[seed]).is_ok(), "seed {seed}");
        }
        assert!(validate_train_seeds(&[500]).is_err());
        assert!(validate_train_seeds(&[2000]).is_ok());
        assert!(validate_train_seeds(&[2999]).is_ok());
        assert!(validate_train_seeds(&[3000]).is_err(), "holdout is not a train seed");
        assert!(validate_train_seeds(&[4000]).is_err(), "selection is not a train seed");
    }

    #[test]
    fn the_cem_scoring_band_is_disjoint_from_the_holdout() {
        // `VALIDATION_BAND` is the model-selection band 4000..=4019: disjoint from the holdout and
        // from the train split, so neither selection-on-test nor selection-on-train.
        for seed in VALIDATION_BAND {
            assert!(!HOLDOUT_SEEDS.contains(&seed), "seed {seed} is a holdout seed");
            assert!(!crate::curriculum::TRAIN_SPLIT.contains(&seed), "seed {seed} is a train seed");
            assert!(crate::curriculum::SELECTION_SPLIT.contains(&seed), "seed {seed}");
        }
        assert_eq!(VALIDATION_BAND.to_vec(), (4000..4020).collect::<Vec<u64>>());
    }

    #[test]
    fn the_log_schema_is_complete_and_typed() {
        let policy = LinearSoftmaxPolicy::new();
        let mut rng = Lcg::new(7);
        let mut uniform = move || rng.next_f64();
        let spec = EvalSpec {
            difficulty: Difficulty::Easy,
            seed_start: 3000,
            episodes: 3,
            backend: "bandit".to_owned(),
            max_steps: 4,
            profile_requested: "bandit".to_owned(),
            profile_ran: "bandit".to_owned(),
            unordered: false,
            selection: Selection::Sample,
        };
        let (lines, summary) =
            run_eval(&policy, &spec, &mut uniform, |_seed| BanditSim::new()).expect("eval");
        assert_eq!(lines.len(), 4);
        let EvalLine::Episode(record) = &lines[0] else {
            panic!("first line is an episode");
        };
        assert_eq!(record.schema, 2);
        assert_eq!(record.backend, "bandit");
        assert_eq!(record.difficulty, "쉬움");
        assert_eq!(record.difficulty_id, 1);
        assert_eq!(record.seed, 3000);
        assert_eq!(record.episode, 1);
        let json = serde_json::to_value(record).expect("json");
        for field in [
            "seed",
            "deaths",
            "army_size",
            "difficulty",
            "win",
            "line_count",
            "unit_count_zero",
            "rounds_reached",
            "gold",
            "wood",
        ] {
            assert!(json.get(field).is_some(), "missing {field}");
        }
        assert_eq!(summary.episodes, 3);
        assert_eq!(summary.threshold, THRESHOLD);
        assert_eq!(summary.forbidden_ranges, [[0, 299], [500, 699], [10000, 10299]]);
        assert!((0.0..=1.0).contains(&summary.clear_rate));
        let EvalLine::Summary(echo) = lines.last().unwrap() else {
            panic!("last line is the summary");
        };
        assert_eq!(echo, &summary);
    }

    #[test]
    fn the_jsonl_log_round_trips_and_the_summary_matches_the_rows() {
        let policy = LinearSoftmaxPolicy::new();
        let mut rng = Lcg::new(5);
        let mut uniform = move || rng.next_f64();
        let spec = EvalSpec {
            difficulty: Difficulty::Easy,
            seed_start: 3000,
            episodes: 12,
            backend: "bandit".to_owned(),
            max_steps: 4,
            profile_requested: "bandit".to_owned(),
            profile_ran: "bandit".to_owned(),
            unordered: false,
            selection: Selection::Sample,
        };
        let mut sink = Vec::new();
        let summary = run_eval_jsonl(
            &policy,
            &spec,
            &mut uniform,
            |_seed| BanditSim::new(),
            &mut sink,
        )
        .expect("eval");
        assert_eq!(sink.len(), spec.episodes + 1);
        let decoded: Vec<EvalLine> = sink
            .iter()
            .map(|line| serde_json::from_str(line).expect("every line is JSON"))
            .collect();
        let rows: Vec<&EpisodeRecord> = decoded
            .iter()
            .filter_map(|line| match line {
                EvalLine::Episode(record) => Some(record),
                EvalLine::Summary(_) => None,
            })
            .collect();
        assert_eq!(rows.len(), spec.episodes);
        let clears = rows.iter().filter(|row| row.unit_count_zero).count();
        assert_eq!(summary.clears, clears);
        assert_eq!(summary.clear_rate, clears as f64 / spec.episodes as f64);
        assert_eq!(summary.difficulty, "쉬움");
        for row in &rows {
            let expected = row.win && row.line_count == 0;
            assert_eq!(row.unit_count_zero, expected);
            let outcome = crate::curriculum::EpisodeOutcome {
                seed: row.seed,
                win: row.win,
                lost: row.lost,
                rounds: row.rounds_reached,
                final_count: row.line_count,
                ucz_strict: expected,
            };
            assert_eq!(
                row.unit_count_zero,
                crate::curriculum::unit_count_zero(&outcome),
                "the log must derive unit_count_zero through curriculum.unit_count_zero"
            );
        }
        match decoded.last().expect("summary line") {
            EvalLine::Summary(echo) => assert_eq!(echo, &summary),
            EvalLine::Episode(_) => panic!("the last line is the summary"),
        }
    }

    #[test]
    fn a_forbidden_seed_aborts_before_any_episode_line() {
        let policy = LinearSoftmaxPolicy::new();
        let mut rng = Lcg::new(3);
        let mut uniform = move || rng.next_f64();
        let spec = EvalSpec {
            difficulty: Difficulty::Normal,
            seed_start: 10000,
            episodes: 3,
            backend: "bandit".to_owned(),
            max_steps: 4,
            profile_requested: "bandit".to_owned(),
            profile_ran: "bandit".to_owned(),
            unordered: false,
            selection: Selection::Sample,
        };
        let mut sink = Vec::new();
        let result = run_eval_jsonl(
            &policy,
            &spec,
            &mut uniform,
            |_seed| BanditSim::new(),
            &mut sink,
        );
        assert!(result.is_err());
        assert!(sink.is_empty(), "a refused range emits no records");
        let episode_needle = format!("\"kind\":{}", "\"episode\"");
        assert_eq!(
            sink.iter()
                .filter(|line| line.contains(&episode_needle))
                .count(),
            0
        );
    }

    #[test]
    fn eval_refuses_a_forbidden_range_before_creating_a_simulator() {
        let policy = LinearSoftmaxPolicy::new();
        let mut rng = Lcg::new(1);
        let mut uniform = move || rng.next_f64();
        let mut made = 0usize;
        let spec = EvalSpec {
            difficulty: Difficulty::Easy,
            seed_start: 10000,
            episodes: 2,
            backend: "bandit".to_owned(),
            max_steps: 4,
            profile_requested: "bandit".to_owned(),
            profile_ran: "bandit".to_owned(),
            unordered: false,
            selection: Selection::Sample,
        };
        let result = run_eval(&policy, &spec, &mut uniform, |_seed| {
            made += 1;
            BanditSim::new()
        });
        assert!(result.is_err());
        assert_eq!(made, 0, "seeds are validated before a simulator exists");
    }

    #[test]
    fn training_reports_every_pass_and_moves_the_weights() {
        let mut policy = LinearSoftmaxPolicy::new();
        let config = ReinforceConfig::default();
        let spec = TrainSpec {
            difficulty: Difficulty::Easy,
            seeds: (2000..2010).collect(),
            passes: 2,
            max_steps: 4,
            initial_mean: None,
            config,
        };
        let reports = run_training(&mut policy, &spec, |_seed| BanditSim::new()).expect("train");
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].pass, 0);
        assert!(policy.weights.iter().any(|weight| *weight != 0.0));
        let mut check = BanditSim::new();
        check.reset(0);
        assert_eq!(check.observe().round, 0.0);
        let phis: Vec<Vec<f64>> = check
            .legal_actions()
            .iter()
            .map(|action| crate::linear::feature_vector(&check.observe(), action).to_vec())
            .collect();
        let (_, probabilities) = policy.probabilities(&phis).expect("softmax");
        assert_eq!(
            policy.act_argmax(&phis).expect("argmax"),
            check.optimal(),
            "training moved the policy toward the reward-paying action"
        );
        assert!(probabilities[check.optimal()] > 0.33);
    }

    /// A one-step simulator whose only varying property is the round it reports.
    struct RoundScript {
        round: f64,
    }

    impl Sim for RoundScript {
        fn observe(&mut self) -> crate::linear::Observation {
            crate::linear::Observation {
                round: self.round,
                ..crate::linear::Observation::default()
            }
        }

        fn legal_actions(&mut self) -> Vec<crate::linear::ActionId> {
            vec![crate::linear::ActionId::from("advance")]
        }

        fn step(&mut self, _action: crate::linear::ActionId) -> crate::sim::StepResult {
            crate::sim::StepResult {
                reward: -1.0,
                done: true,
                info: crate::sim::StepInfo {
                    accepted: true,
                    won: false,
                    lost: true,
                },
            }
        }

        fn reset(&mut self, _seed: u64) {}
    }

    /// The pass table must show each pass on its own: a cumulative average would report 12.5 for the
    /// second pass here and hide a real trend.
    #[test]
    fn mean_rounds_is_per_pass_not_cumulative() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let births = Arc::new(AtomicUsize::new(0));
        let make = {
            let births = Arc::clone(&births);
            move |_seed: u64| {
                let index = births.fetch_add(1, Ordering::SeqCst);
                RoundScript {
                    round: if index < 3 { 5.0 } else { 20.0 },
                }
            }
        };
        let spec = TrainSpec {
            difficulty: Difficulty::Easy,
            seeds: vec![2000, 2001, 2002],
            passes: 2,
            max_steps: 4,
            initial_mean: None,
            config: ReinforceConfig::default(),
        };
        // The fixture's rounds come from a birth-order counter, so the rollouts must run in seed
        // order for the script to mean what it says. A one-thread pool pins that order without
        // changing the assertion; the parallel path's ordering contract has its own test below.
        let reports = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool")
            .install(|| {
                let mut policy = LinearSoftmaxPolicy::new();
                run_training(&mut policy, &spec, make).expect("training")
            });
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].mean_rounds, 5.0, "pass 0 sees rounds 5,5,5");
        assert_eq!(
            reports[1].mean_rounds, 20.0,
            "pass 1 sees 20,20,20; the cumulative 12.5 would be wrong"
        );
    }

    /// The budget arithmetic is the only thing standing between a 200-episode request and a dead
    /// machine: 45 GB must resolve to a chunk of 96 episodes, 8 seeds must fit in one chunk, and
    /// 200 seeds must be split.
    #[test]
    fn batch_cap_derives_from_the_measured_per_episode_cost() {
        assert_eq!(PER_EPISODE_MB, 480);
        assert_eq!(DEFAULT_MEMORY_BUDGET_GB, 45);
        let cap = batch_cap_for_budget(45);
        assert_eq!(cap, 96, "45 * 1024 / 480 = 96 episodes per chunk");
        assert!(
            (48..=128).contains(&cap),
            "the default budget must chunk a plausible batch, got {cap}"
        );

        let small = memory_plan(8, 45);
        assert!(
            8 * PER_EPISODE_MB <= small.budget_mb,
            "8 * 480 MB must fit in the 45 GB budget"
        );
        assert_eq!(small.chunk, 8, "8 episodes fit, so nothing is split");
        assert!(!small.is_chunked());
        assert_eq!(small.projected_mb, 3_840);

        let large = memory_plan(200, 45);
        assert!(
            200 * PER_EPISODE_MB > large.budget_mb,
            "200 * 480 MB projects past the 45 GB budget and must be chunked"
        );
        assert_eq!(large.chunk, 96);
        assert_eq!(large.chunk_count(), 3, "96 + 96 + 8");
        assert!(large.is_chunked());
        assert!(large.within_budget());
        assert_eq!(
            large.to_string(),
            "memory: 200 episodes, chunk 96, projected peak <= 46080 MB of 46080 MB budget"
        );

        // A budget below one measured episode cannot be made safe by chunking: refuse, do not
        // silently roll a chunk of one.
        let impossible = memory_plan(8, 0);
        assert_eq!(impossible.chunk, 1);
        assert!(!impossible.within_budget());
    }

    /// Chunking changes the update cadence, not the episode schedule: both budgets roll out every
    /// seed exactly once per pass. The weights are expected to differ because the policy is now
    /// updated per chunk, and that difference is asserted rather than hidden.
    #[test]
    fn chunked_training_runs_every_seed_once_per_pass_and_says_weights_differ() {
        let spec = TrainSpec {
            difficulty: Difficulty::Easy,
            seeds: (2000..2006).collect(),
            passes: 2,
            max_steps: 4,
            initial_mean: None,
            config: ReinforceConfig::default(),
        };
        let (uncapped, uncapped_weights) = {
            let mut policy = LinearSoftmaxPolicy::new();
            let reports = run_training_capped(&mut policy, &spec, 45, |_seed| BanditSim::new())
                .expect("uncapped train");
            (reports, policy.weights)
        };
        let (chunked, chunked_weights) = {
            let mut policy = LinearSoftmaxPolicy::new();
            // 1 GB -> 2 episodes per chunk, so 6 seeds become 3 updates per pass.
            let reports = run_training_capped(&mut policy, &spec, 1, |_seed| BanditSim::new())
                .expect("chunked train");
            (reports, policy.weights)
        };
        assert_eq!(uncapped.len(), 2);
        assert_eq!(chunked.len(), 2);
        for (report, chunked_report) in uncapped.iter().zip(&chunked) {
            assert_eq!(report.chunks, 1);
            assert_eq!(chunked_report.chunks, 3);
            assert_eq!(
                report.update.n_used,
                spec.seeds.len(),
                "an unchunked pass uses every seed"
            );
            assert_eq!(
                chunked_report.update.n_used,
                spec.seeds.len(),
                "a chunked pass uses every seed exactly once; only the update cadence changed"
            );
            assert_eq!(report.mean_rounds, chunked_report.mean_rounds);
            assert_eq!(report.clears, chunked_report.clears);
        }
        assert!(
            uncapped_weights != chunked_weights,
            "chunked passes apply one update per chunk, so the weights differ; if this ever \
             matches, the chunking silently stopped happening"
        );
        // Chunked runs are deterministic across pool sizes too: the chunk boundaries depend only on
        // the seed count and the budget, never on scheduling.
        for threads in [1usize, 4] {
            let (reports, weights) = rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .expect("pool")
                .install(|| {
                    let mut policy = LinearSoftmaxPolicy::new();
                    let reports =
                        run_training_capped(&mut policy, &spec, 1, |_seed| BanditSim::new())
                            .expect("chunked train");
                    (reports, policy.weights)
                });
            assert_eq!(reports, chunked, "chunked run at {threads} thread(s)");
            assert_eq!(
                weights, chunked_weights,
                "chunked weights at {threads} thread(s)"
            );
        }
        // The default entry point is the 45 GB plan, so it must reproduce the uncapped run bit for
        // bit; that is what keeps the existing determinism tests meaningful.
        let (default_reports, default_weights) = train_in_pool(4, &spec);
        assert_eq!(default_reports, uncapped);
        assert_eq!(default_weights, uncapped_weights);
    }

    /// Chunked evaluation must not change a single row or the summary: only the batch peak does.
    #[test]
    fn chunked_eval_matches_the_unchunked_rows() {
        let policy = LinearSoftmaxPolicy::new();
        let spec = EvalSpec {
            difficulty: Difficulty::Easy,
            seed_start: 3000,
            episodes: 7,
            backend: "bandit".to_owned(),
            max_steps: 4,
            profile_requested: "bandit".to_owned(),
            profile_ran: "bandit".to_owned(),
            unordered: false,
            selection: Selection::Sample,
        };
        let (whole_lines, whole_summary, whole_plan) =
            run_eval_parallel_capped(&policy, &spec, DEFAULT_MEMORY_BUDGET_GB, |_seed| {
                BanditSim::new()
            })
            .expect("whole eval");
        let (split_lines, mut split_summary, split_plan) =
            run_eval_parallel_capped(&policy, &spec, 1, |_seed| BanditSim::new())
                .expect("chunked eval");
        assert_eq!(whole_plan.chunk, 7);
        assert_eq!(split_plan.chunk, 2);
        assert_eq!(split_plan.chunk_count(), 4, "2 + 2 + 2 + 1");
        // `created_unix_s` is a wall-clock stamp, not a function of the rollouts.
        split_summary.created_unix_s = whole_summary.created_unix_s;
        assert_eq!(whole_lines.len(), spec.episodes + 1);
        assert_eq!(split_lines.len(), spec.episodes + 1);
        let strip = |lines: Vec<EvalLine>| -> Vec<EpisodeRecord> {
            lines
                .into_iter()
                .filter_map(|line| match line {
                    EvalLine::Episode(record) => Some(record),
                    EvalLine::Summary(_) => None,
                })
                .collect()
        };
        assert_eq!(strip(whole_lines), strip(split_lines));
        assert_eq!(whole_summary, split_summary);
    }

    /// Run one training spec inside a pool of exactly `threads` threads.
    fn train_in_pool(threads: usize, spec: &TrainSpec) -> (Vec<PassReport>, Vec<f64>) {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("pool")
            .install(|| {
                let mut policy = LinearSoftmaxPolicy::new();
                let reports =
                    run_training(&mut policy, spec, |_seed| BanditSim::new()).expect("train");
                (reports, policy.weights)
            })
    }

    /// Determinism is the acceptance criterion for the fan-out: the same spec at 1 thread and at 8
    /// must produce bit-identical PassReports and identical weights.
    ///
    /// It fails if run_training shares one uniform stream across seeds (draws would then depend on
    /// scheduling), or if the per-pass totals are reduced in completion order instead of seed order.
    #[test]
    fn training_is_identical_across_pool_sizes() {
        let spec = TrainSpec {
            difficulty: Difficulty::Easy,
            seeds: (2000..2012).collect(),
            passes: 3,
            max_steps: 4,
            initial_mean: None,
            config: ReinforceConfig::default(),
        };
        let (serial, serial_weights) = train_in_pool(1, &spec);
        let (parallel, parallel_weights) = train_in_pool(8, &spec);
        assert_eq!(serial.len(), 3);
        assert_eq!(
            serial, parallel,
            "1 thread and 8 threads must produce identical PassReports (mean_rounds, clears, update)"
        );
        assert_eq!(
            serial_weights, parallel_weights,
            "the policy after training must be bit-identical at any pool size"
        );
        // Guard the test itself: an all-zero gradient would make the comparison vacuous.
        assert!(
            serial.iter().any(|report| report.update.applied),
            "the fixture must actually move the weights"
        );
        // The bandit is one decision per episode, so rounds are 0 by construction; a nonzero clear
        // count is the signal that rollouts really ran and were sampled, not that the schedule was.
        assert!(
            serial.iter().any(|report| report.clears > 0),
            "the fixture must actually clear episodes"
        );
    }

    /// The CLI's pool is chosen from --threads; the threaded evaluator must return the same rows and
    /// the same summary at any pool size, so --threads cannot change an eval result.
    #[test]
    fn parallel_eval_matches_across_pool_sizes() {
        let policy = LinearSoftmaxPolicy::new();
        let spec = EvalSpec {
            difficulty: Difficulty::Easy,
            seed_start: 3000,
            episodes: 6,
            backend: "bandit".to_owned(),
            max_steps: 4,
            profile_requested: "bandit".to_owned(),
            profile_ran: "bandit".to_owned(),
            unordered: false,
            selection: Selection::Sample,
        };
        let (serial_lines, serial_summary) = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool")
            .install(|| run_eval_parallel(&policy, &spec, |_seed| BanditSim::new()))
            .expect("serial");
        let (mut parallel_lines, mut parallel_summary) = rayon::ThreadPoolBuilder::new()
            .num_threads(8)
            .build()
            .expect("pool")
            .install(|| run_eval_parallel(&policy, &spec, |_seed| BanditSim::new()))
            .expect("parallel");
        // created_unix_s is a wall-clock stamp, not a function of the rollouts.
        parallel_summary.created_unix_s = serial_summary.created_unix_s;
        if let Some(EvalLine::Summary(last)) = parallel_lines.last_mut() {
            last.created_unix_s = serial_summary.created_unix_s;
        }
        assert_eq!(serial_lines, parallel_lines);
        assert_eq!(serial_summary, parallel_summary);
        let rows = serial_lines
            .iter()
            .filter(|line| matches!(line, EvalLine::Episode(_)))
            .count();
        assert_eq!(rows, spec.episodes);
    }

    /// A one-step simulator whose counters are scripted by the action the policy picks.
    ///
    /// `advance` ends the run on a lean branch, `wait` on a rich one: round, army, story and fusion
    /// counters differ, while `won` comes from the seed alone. Two weight vectors that force the two
    /// actions therefore win exactly the same games and must score exactly the same.
    struct CounterScript {
        won: bool,
        rich: bool,
        line: f64,
    }

    #[derive(Clone, Copy)]
    struct Branch {
        round: f64,
        army: f64,
        story: f64,
        fusions: f64,
    }

    const LEAN: Branch = Branch {
        round: 6.0,
        army: 12.0,
        story: 1.0,
        fusions: 0.0,
    };
    const RICH: Branch = Branch {
        round: 39.0,
        army: 44.0,
        story: 9.0,
        fusions: 30.0,
    };

    impl CounterScript {
        fn branch(&self) -> Branch {
            if self.rich {
                RICH
            } else {
                LEAN
            }
        }
    }

    impl Sim for CounterScript {
        fn observe(&mut self) -> crate::linear::Observation {
            let branch = self.branch();
            crate::linear::Observation {
                round: branch.round,
                army_size: branch.army,
                story_stage: branch.story,
                fusions_total: branch.fusions,
                line_count: self.line,
                ..crate::linear::Observation::default()
            }
        }

        fn legal_actions(&mut self) -> Vec<crate::linear::ActionId> {
            vec![
                crate::linear::ActionId::from("advance"),
                crate::linear::ActionId::from("wait"),
            ]
        }

        fn step(&mut self, action: crate::linear::ActionId) -> crate::sim::StepResult {
            self.rich = action.as_str() == "wait";
            crate::sim::StepResult {
                reward: if self.won { 1.0 } else { -1.0 },
                done: true,
                info: crate::sim::StepInfo {
                    accepted: true,
                    won: self.won,
                    lost: !self.won,
                },
            }
        }

        fn reset(&mut self, _seed: u64) {
            self.rich = false;
        }
    }

    /// Weights that force one of the two scripted actions. The coordinate is found at run time, so
    /// the fixture never pins a schema index.
    fn forcing_weights(choose_advance: bool) -> Vec<f64> {
        let mut probe = CounterScript {
            won: true,
            rich: false, line: 0.0,
        };
        let observation = probe.observe();
        let advance =
            crate::linear::feature_vector(&observation, &crate::linear::ActionId::from("advance"));
        let wait =
            crate::linear::feature_vector(&observation, &crate::linear::ActionId::from("wait"));
        let index = advance
            .iter()
            .zip(wait.iter())
            .position(|(left, right)| (*left - *right).abs() > 1e-9)
            .expect("the two scripted actions must differ in at least one feature");
        let advance_is_larger = advance[index] > wait[index];
        let mut weights = vec![0.0; crate::linear::FEATURE_WIDTH];
        weights[index] = if advance_is_larger == choose_advance {
            1e9
        } else {
            -1e9
        };
        weights
    }

    #[test]
    fn cem_fitness_ignores_counters_when_the_ending_matches() {
        let seeds: Vec<u64> = (2000..2004).collect();
        let make = |seed: u64| CounterScript {
            won: seed.is_multiple_of(2),
            rich: false, line: 0.0,
        };

        // Guard the fixture: the two vectors must really drive different rollouts, or the score
        // comparison below would be vacuous.
        let mut sim = CounterScript {
            won: true,
            rich: false, line: 0.0,
        };
        sim.reset(2000);
        let mut uniform = seed_stream(2000);
        let lean_policy =
            LinearSoftmaxPolicy::with_weights(forcing_weights(true)).expect("lean weights");
        let lean = rollout(&mut sim, &lean_policy, &mut uniform, 4).expect("lean rollout");
        let mut sim = CounterScript {
            won: true,
            rich: false, line: 0.0,
        };
        sim.reset(2000);
        let mut uniform = seed_stream(2000);
        let rich_policy =
            LinearSoftmaxPolicy::with_weights(forcing_weights(false)).expect("rich weights");
        let rich = rollout(&mut sim, &rich_policy, &mut uniform, 4).expect("rich rollout");
        assert!(lean.won && rich.won, "both branches win the same game");
        for (name, left, right) in [
            ("round", lean.observation.round, rich.observation.round),
            (
                "army",
                lean.observation.army_size,
                rich.observation.army_size,
            ),
            (
                "story",
                lean.observation.story_stage,
                rich.observation.story_stage,
            ),
            (
                "fusions",
                lean.observation.fusions_total,
                rich.observation.fusions_total,
            ),
        ] {
            assert_ne!(left, right, "the fixture must differ in {name}");
        }

        let lean_score = cem_score(
            &forcing_weights(true),
            &seeds,
            4,
            Difficulty::Easy,
            Selection::Sample,
            &make,
        )
        .expect("lean score");
        let rich_score = cem_score(
            &forcing_weights(false),
            &seeds,
            4,
            Difficulty::Easy,
            Selection::Sample,
            &make,
        )
        .expect("rich score");
        assert_eq!(
            lean_score, rich_score,
            "the score reads the ending, not the counters: both vectors win 2 of 4 games with an \
             empty lane, so they must score identically, got {lean_score} vs {rich_score}"
        );
        let n = seeds.len() as f64;
        let expected = (2.0 * (n + 1.0) + 2.0) / (n * (n + 1.0));
        assert!(
            (lean_score - expected).abs() < 1e-12,
            "two of four seeds are strict clears, so the rank is {expected}, got {lean_score}"
        );
    }

    #[test]
    fn cem_fitness_counts_every_win() {
        let seeds: Vec<u64> = (2000..2008).collect();
        let make = |seed: u64| CounterScript {
            won: seed.is_multiple_of(2),
            rich: false, line: 0.0,
        };
        let weights = vec![0.0; crate::linear::FEATURE_WIDTH];
        let score = cem_score(
            &weights,
            &seeds,
            4,
            Difficulty::Easy,
            Selection::Sample,
            &make,
        )
        .expect("score");
        let n = seeds.len() as f64;
        let expected = (4.0 * (n + 1.0) + 4.0) / (n * (n + 1.0));
        assert!(
            (score - expected).abs() < 1e-12,
            "four of eight seeds are strict clears, so the rank is {expected}, got {score}"
        );
    }

    #[test]
    fn cem_fitness_ranks_one_strict_clear_above_plain_wins() {
        let seeds: Vec<u64> = (2000..2008).collect();
        let weights = vec![0.0; crate::linear::FEATURE_WIDTH];
        let strict = |seed: u64| CounterScript {
            won: seed == 2000,
            rich: false,
            line: 0.0,
        };
        let plain = |seed: u64| CounterScript {
            won: seed < 2006,
            rich: false,
            line: 30.0,
        };
        let strict_score = cem_score(
            &weights,
            &seeds,
            4,
            Difficulty::Easy,
            Selection::Sample,
            &strict,
        )
        .expect("strict score");
        let plain_score = cem_score(
            &weights,
            &seeds,
            4,
            Difficulty::Easy,
            Selection::Sample,
            &plain,
        )
        .expect("plain score");
        assert!(
            strict_score > plain_score,
            "one strict clear must outrank six plain wins: {strict_score} vs {plain_score}"
        );
    }

    fn make_mlp_log_with(
        backend: &str,
        difficulty: &str,
        difficulty_id: u8,
        mode: &str,
        seed_start: u64,
        episodes: usize,
        clears: usize,
        unordered: bool,
        diagnostic_only: bool,
    ) -> Vec<String> {
        let mut lines = Vec::with_capacity(episodes + 1);
        for i in 0..episodes {
            let win = i < clears;
            lines.push(
                serde_json::json!({
                    "kind": "mlp-episode",
                    "schema": 1,
                    "backend": backend,
                    "difficulty": difficulty,
                    "difficulty_id": difficulty_id,
                    "mode": mode,
                    "selection": "argmax",
                    "device": "gpu",
                    "seed": seed_start + i as u64,
                    "win": win,
                    "lost": !win,
                    "truncated": false,
                    "rounds": if win { 41 } else { 30 },
                    "steps": 400,
                    "line_count": if win { 0.0 } else { 101.0 },
                    "reward": if win { 1.0 } else { -0.5 },
                    "unit_count_zero": win,
                    "forced_advances": 0,
                    "guard_steps": 0,
                    "reversal_blocks": 0,
                    "actions": [],
                    "forced": [],
                    "final_army": {},
                })
                .to_string(),
            );
        }
        let clear_rate = clears as f64 / episodes as f64;
        let threshold = requirement_threshold(difficulty_id);
        let mean_rounds = (clears * 41 + (episodes - clears) * 30) as f64 / episodes as f64;
        lines.push(
            serde_json::json!({
                "kind": "mlp-summary",
                "schema": 1,
                "backend": backend,
                "difficulty": difficulty,
                "difficulty_id": difficulty_id,
                "mode": mode,
                "selection": "argmax",
                "device": "gpu",
                "seed_start": seed_start,
                "episodes": episodes,
                "wins": clears,
                "losses": episodes - clears,
                "truncated": 0,
                "clears": clears,
                "clear_rate": clear_rate,
                "win_rate": clear_rate,
                "mean_rounds": mean_rounds,
                "threshold": threshold,
                "passes_threshold": clear_rate >= threshold,
                "unordered": unordered,
                "diagnostic_only": diagnostic_only,
                "forced_advances": 0,
                "guard_steps": 0,
                "reversal_blocks": 0,
            })
            .to_string(),
        );
        lines
    }

    fn make_mlp_log(
        difficulty: &str,
        difficulty_id: u8,
        seed_start: u64,
        episodes: usize,
        clears: usize,
    ) -> Vec<String> {
        let mode = if difficulty_id >= 5 { "isekai" } else { "off" };
        make_mlp_log_with(
            "ordr",
            difficulty,
            difficulty_id,
            mode,
            seed_start,
            episodes,
            clears,
            false,
            false,
        )
    }

    #[test]
    fn mlp_holdout_prior_log_verifies_and_enforces_contract() {
        // 1) Valid 18/20 Easy holdout log unlocks Normal.
        let easy_pass = make_mlp_log("쉬움", 1, 3000, 20, 18);
        let report = verify_log(&easy_pass).expect("valid mlp holdout log must verify");
        assert_eq!(report.episodes, 20);
        assert_eq!(report.clears, 18);
        assert_eq!(report.difficulty_id, 1);
        require_ordered_start(Difficulty::Normal, Some(&easy_pass), false)
            .expect("18/20 Easy holdout must unlock Normal");

        // 2) Non-holdout 20/20 Easy log (train band 2000..=2019) is REFUSED.
        let easy_train = make_mlp_log("쉬움", 1, 2000, 20, 20);
        assert!(
            require_ordered_start(Difficulty::Normal, Some(&easy_train), false).is_err(),
            "non-holdout mlp log must NOT unlock Normal"
        );

        // 3) Failing 17/20 Easy holdout log is REFUSED.
        let easy_fail = make_mlp_log("쉬움", 1, 3000, 20, 17);
        assert!(
            require_ordered_start(Difficulty::Normal, Some(&easy_fail), false).is_err(),
            "17/20 Easy holdout must NOT unlock Normal"
        );

        // 4) Tampered mlp-summary (claiming 18 clears on 17 cleared rows) is REFUSED.
        let mut tampered = make_mlp_log("쉬움", 1, 3000, 20, 17);
        let summary_line = tampered.last_mut().unwrap();
        *summary_line = summary_line
            .replace("\"clears\":17", "\"clears\":18")
            .replace("\"clear_rate\":0.85", "\"clear_rate\":0.9")
            .replace("\"passes_threshold\":false", "\"passes_threshold\":true");
        assert!(
            verify_log(&tampered).is_err(),
            "tampered mlp-summary must be refused"
        );

        // 5) Multi-stage concatenated MLP holdout logs (Easy + Normal) unlock Hard!
        let mut combined = easy_pass.clone();
        combined.extend(make_mlp_log("보통", 2, 3000, 20, 19));
        require_ordered_start(Difficulty::Hard, Some(&combined), false)
            .expect("verified Easy + Normal holdout logs must unlock Hard");

        // 6) Finding #12: backend != "ordr", unordered, diagnostic_only, and non-isekai God/Nightmare
        //    are ALL refused by verify_log and require_ordered_start.
        let bandit_mlp = make_mlp_log_with("bandit", "쉬움", 1, "off", 3000, 20, 20, false, false);
        assert!(
            verify_log(&bandit_mlp).is_err(),
            "bandit-backend mlp log must be refused"
        );
        assert!(
            require_ordered_start(Difficulty::Normal, Some(&bandit_mlp), false).is_err(),
            "bandit-backend mlp log must not unlock Normal"
        );

        let unordered_mlp = make_mlp_log_with("ordr", "쉬움", 1, "off", 3000, 20, 20, true, false);
        assert!(
            verify_log(&unordered_mlp).is_err(),
            "unordered mlp log must be refused"
        );

        let diag_mlp = make_mlp_log_with("ordr", "쉬움", 1, "off", 3000, 20, 20, false, true);
        assert!(
            verify_log(&diag_mlp).is_err(),
            "diagnostic_only mlp log must be refused"
        );

        let god_off = make_mlp_log_with("ordr", "신(이세계)", 5, "off", 3000, 20, 20, false, false);
        assert!(
            verify_log(&god_off).is_err(),
            "God (difficulty_id 5) with mode=off must be refused"
        );
        let god_empty_mode =
            make_mlp_log_with("ordr", "신(이세계)", 5, "", 3000, 20, 20, false, false);
        assert!(
            verify_log(&god_empty_mode).is_err(),
            "God (difficulty_id 5) with missing/empty mode must be refused"
        );
        let god_isekai =
            make_mlp_log_with("ordr", "신(이세계)", 5, "isekai", 3000, 20, 19, false, false);
        verify_log(&god_isekai).expect("God with mode=isekai must verify");

        let nm_off =
            make_mlp_log_with("ordr", "악몽(이세계)", 6, "off", 3000, 100, 100, false, false);
        assert!(
            verify_log(&nm_off).is_err(),
            "Nightmare (difficulty_id 6) with mode=off must be refused"
        );
        let nm_isekai =
            make_mlp_log_with("ordr", "악몽(이세계)", 6, "isekai", 3000, 100, 99, false, false);
        verify_log(&nm_isekai).expect("Nightmare with mode=isekai must verify");

        // 7) Finding #14: status_from_logs accepts verified eval-mlp logs and attributes rejected
        //    eval-mlp logs to their difficulty row instead of `rejected_files`.
        let status = status_from_logs(&[
            ("easy-mlp.jsonl".to_owned(), easy_pass.clone()),
            ("god-off.jsonl".to_owned(), god_off),
        ]);
        assert!(status.rejected_files.is_empty(), "mlp logs must not fall into rejected_files: {:?}", status.rejected_files);
        assert_eq!(status.rows[0].verdict, StatusVerdict::Pass);
        assert!(status.rows[0].log.is_some());
        assert_eq!(status.rows[4].rejected.len(), 1, "rejected God MLP log must attach to God row");

        // 8) Finding #14: trailing/interleaved blank lines in concatenated prior logs are skipped cleanly.
        let mut with_blanks = vec![String::new(), "   ".to_owned()];
        with_blanks.extend(easy_pass);
        with_blanks.push(String::new());
        with_blanks.extend(make_mlp_log("보통", 2, 3000, 20, 19));
        with_blanks.push("  \t  ".to_owned());
        let parsed = summaries_from_log(&with_blanks).expect("summaries with blanks");
        assert_eq!(parsed.len(), 2);
        require_ordered_start(Difficulty::Hard, Some(&with_blanks), false)
            .expect("concatenated MLP logs with blank lines must unlock Hard");
    }

    #[test]
    fn mixed_linear_and_mlp_logs_parse_and_verify_per_segment() {
        // Construct a minimal linear summary + episode segment concatenated with an MLP segment.
        let policy = LinearSoftmaxPolicy::new();
        let spec = EvalSpec {
            difficulty: Difficulty::Easy,
            seed_start: 3000,
            episodes: 20,
            backend: "ordr".to_owned(),
            max_steps: 4,
            profile_requested: "autonomous".to_owned(),
            profile_ran: "autonomous".to_owned(),
            unordered: false,
            selection: Selection::Sample,
        };
        let mut uniform = || 0.5;
        let mut mixed = Vec::new();
        run_eval_jsonl(
            &policy,
            &spec,
            &mut uniform,
            |_seed| BanditSim::new(),
            &mut mixed,
        )
        .expect("linear eval");
        mixed.push(String::new());
        mixed.extend(make_mlp_log("보통", 2, 3000, 20, 19));
        mixed.push("   ".to_owned());

        let summaries = summaries_from_log(&mixed).expect("mixed linear+MLP summaries");
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].difficulty_id, 1);
        assert_eq!(summaries[1].difficulty_id, 2);
        assert_eq!(summaries[0].backend, "ordr");
        assert_eq!(summaries[1].backend, "ordr");
    }
}
