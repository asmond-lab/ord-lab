//! Helpers every command shares: the difficulty/mode words, the one production `EpisodeConfig`,
//! the fidelity and ordering gates, the thread pool and the memory plan.

use std::error::Error;
use std::path::Path;

use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_core::unpack::decode_lossy;
use or_ordr_learn::{DifficultyLabel, Stage, backend_status};
use or_ordr_learn::eval::{PER_EPISODE_MB, Selection, memory_plan};

/// `--selection`: which behaviour of the loaded policy the log measures.
///
/// `sample` (the default) is the stochastic softmax draw a policy-gradient update differentiates.
/// `argmax` is the deterministic priority order CEM and the hand ladder score, so auditing a
/// searched checkpoint requires `argmax`: the two numbers describe different policies and are not
/// comparable.
pub(crate) fn parse_selection(value: Option<&str>) -> Result<Selection, Box<dyn Error>> {
    match value {
        None => Ok(Selection::Sample),
        Some(text) if text.eq_ignore_ascii_case("sample") => Ok(Selection::Sample),
        Some(text) if text.eq_ignore_ascii_case("argmax") => Ok(Selection::Argmax),
        Some(other) => Err(format!("unknown selection {other:?}; expected sample or argmax").into()),
    }
}

pub(crate) fn parse_difficulty(value: &str) -> Result<Difficulty, Box<dyn Error>> {    for stage in Stage::LADDER {
        let difficulty = stage.difficulty();
        if value.eq_ignore_ascii_case(&format!("{difficulty:?}"))
            || value == difficulty.difficulty_name()
            || value == stage.korean_label()
        {
            return Ok(difficulty);
        }
    }
    Err(format!(
        "unknown difficulty {value:?}; expected one of easy, normal, hard, hell, god, nightmare \
         or the map's labels 쉬움, 보통, 어려움, 지옥, 신(이세계), 악몽(이세계)"
    )
    .into())
}

pub(crate) trait DifficultyName {
    fn difficulty_name(self) -> &'static str;
}
impl DifficultyName for Difficulty {
    fn difficulty_name(self) -> &'static str {
        match self {
            Difficulty::Easy => "쉬움",
            Difficulty::Normal => "보통",
            Difficulty::Hard => "어려움",
            Difficulty::Hell => "지옥",
            Difficulty::God => "신",
            Difficulty::Nightmare => "악몽",
        }
    }
}

/// Rounds the map can ever reach (the unit-count-0 snapshot is taken on entering round 65).
pub(crate) const MAX_MAP_ROUNDS: u32 = 66;

pub(crate) fn order_config(difficulty: Difficulty, seed: u64) -> EpisodeConfig {
    order_config_with_shaping(difficulty, seed, false)
}

/// `order_config` with the potential-based shaping switch set.
///
/// Shaping is a **training** signal only, so `train` takes the flag and `eval` never does: an eval
/// log measures the map's win/loss, and letting shaping leak into it would make a logged number
/// depend on a reward the map does not pay.
pub(crate) fn order_config_with_shaping(difficulty: Difficulty, seed: u64, shaping: bool) -> EpisodeConfig {
    EpisodeConfig {
        difficulty,
        seed,
        max_rounds: MAX_MAP_ROUNDS,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        shaping,
        // `ordr/autonomous_rl.py:71,75-79` `autonomous_config`: the autonomous profile forces the
        // simulated story and the cited-air hidden mission, not the FidelityConfig defaults.
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        // Easy and Normal committed holdout logs predate cumulative `eE` (`clear_count = 0`);
        // Hard through Nightmare reflect accumulated account clears (`eE = 300`, saturating
        // `r5t` at >=25, `u5t` at >=40, and Lucci TR `CP.0` at <=300).
        clear_count: if matches!(difficulty, Difficulty::Easy | Difficulty::Normal) {
            0
        } else {
            300
        },
        ..EpisodeConfig::default()
    }
}

/// The objective's ordering rule: no training or promotion at a difficulty whose map rules are not
/// fully implemented and verified. The gate is unconditional: there is no flag that skips it, and a
/// family gap is a hard refusal that names the blocking family ids.
pub(crate) fn require_family_gaps(
    difficulty: or_ordr_core::episode::Difficulty,
) -> Result<(), Box<dyn Error>> {
    or_ordr_core::audit::require_eval_ready(difficulty, or_ordr_core::audit::Mode::Off).map_err(
        |error| {
            let blocking = error.gaps();
            let names = if blocking.is_empty() {
                "the action-family catalog is not evaluable".to_owned()
            } else {
                format!(
                    "{} families not full at this difficulty: {}",
                    blocking.len(),
                    blocking.join(", ")
                )
            };
            format!(
                "refusing {}: training and promotion require the map rules to be fully \
                 implemented; {names} ({error})",
                difficulty.stage_label()
            )
            .into()
        },
    )
}

pub(crate) fn require_backend(backend: &str) -> Result<(), Box<dyn Error>> {
    match backend {
        "bandit" => Ok(()),
        "ordr" => {
            // Derived at build time from the core sources: this refusal disappears by itself when
            // the episode lane removes the last stub.
            let status = backend_status();
            if status.is_ready() {
                Ok(())
            } else {
                Err(status.refusal("ordr").into())
            }
        }
        other => Err(format!("unknown backend {other:?}; expected bandit or ordr").into()),
    }
}

/// Default rollout threads: half this host's 16 physical cores.
///
/// A host-tuning default, not a map rule. The fan-out is embarrassingly parallel, so taking every
/// logical processor (rayon's own default) would make the desktop unusable during a training run.
/// Eight leaves real headroom for interactive work; `--threads 32` still asks for full speed.
pub(crate) const DEFAULT_THREADS: usize = 16;

/// Clears at round 41 need far more than the old 2,500-step cap, which truncated every clear.
pub(crate) const EPISODE_MAX_STEPS: usize = 12_000;

/// Resolve `--threads` against the machine: never below 1, never above the logical CPU count, so
/// `--threads 99` cannot ask rayon for a pool larger than the host.
pub(crate) fn resolve_threads(requested: usize) -> std::io::Result<(usize, usize)> {
    let available = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1);
    Ok((requested.clamp(1, available), available))
}

/// Build the pool the fan-out runs in, so the flag controls the parallelism instead of rayon's
/// process-wide default.
pub(crate) fn training_pool(threads: usize) -> Result<rayon::ThreadPool, Box<dyn Error>> {
    Ok(rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()?)
}

/// Resolve the memory plan and print it before anything is allocated.
///
/// Refuses only when chunking cannot help -- a single episode already exceeds the budget, which
/// on this host means a budget below the measured 480 MB per episode. A seed count larger than
/// one chunk is not refused: it is the case chunking exists for, and the message says so.
pub(crate) fn resolve_memory_plan(
    episodes: usize,
    memory_budget_gb: u64,
    chunked_note: &str,
) -> Result<(), Box<dyn Error>> {
    let plan = memory_plan(episodes, memory_budget_gb);
    if !plan.within_budget() {
        let needed_gb = PER_EPISODE_MB.div_ceil(1024).max(1);
        return Err(format!(
            "refusing to start: projected peak {} MB for one episode exceeds the {} MB \
             --memory-budget-gb budget; chunking cannot split a single episode, so raise the \
             budget to at least --memory-budget-gb {needed_gb}",
            plan.projected_mb, plan.budget_mb
        )
        .into());
    }
    eprintln!("{plan}");
    if plan.is_chunked() {
        eprintln!(
            "memory: {} seeds exceed one chunk of {} (a single batch would project to {} MB), so {}",
            plan.episodes,
            plan.chunk,
            plan.episodes as u64 * PER_EPISODE_MB,
            chunked_note
        );
    }
    Ok(())
}

pub(crate) fn read_prior_log(path: Option<&Path>) -> Result<Option<Vec<String>>, Box<dyn Error>> {
    match path {
        Some(path) => Ok(Some(
            std::fs::read_to_string(path)?
                .lines()
                .map(str::to_owned)
                .collect(),
        )),
        None => Ok(None),
    }
}

/// `order_config` with the episode mode set (`off` or `isekai`).
///
/// The BC path trains against the config `train`/`eval` use, except that the corpus was recorded in
/// the map's `isekai` mode: that is the only switch that opens `isekai_gamble`
/// (`or-ordr-core/src/env/mask.rs::build_mask_with`), so a clone trained on those replays can be asked to
/// run in the mode they were played in. Keep `--mode` equal between `train-bc` and `eval`, or the
/// checkpoint is measured in a mode it did not learn.
pub(crate) fn order_config_with_mode(difficulty: Difficulty, seed: u64, mode: &str) -> EpisodeConfig {
    let mut config = order_config(difficulty, seed);
    config.mode = mode.to_owned();
    config
}

/// `require_mode` with the map's difficulty rule applied: the 이세계 toggle is not on the map's
/// start picker below 지옥 (HELL) (`or_ordr_core::audit::ISEKAI_FROM`, map `:17827-:17830`), so
/// `--mode isekai --difficulty easy` names a game the map cannot start and is refused here instead
/// of being simulated.
pub(crate) fn require_mode(mode: &str, difficulty: Difficulty) -> Result<(), Box<dyn Error>> {
    let parsed = or_ordr_core::audit::Mode::from_token(mode).ok_or_else(|| {
        format!("unknown --mode {mode:?}; expected off or isekai").to_owned()
    })?;
    if let Err(error) = parsed.require_selectable(difficulty) {
        return Err(format!(
            "refusing --mode {mode} at {}: {error} (use --mode {} or --difficulty {} / nightmare)",
            difficulty.stage_label(),
            or_ordr_core::audit::Mode::Off.token(),
            or_ordr_core::audit::ISEKAI_FROM.difficulty_name(),
        )
        .into());
    }
    Ok(())
}

pub(crate) fn read_text(path: &Path) -> Result<String, Box<dyn Error>> {
    Ok(decode_lossy(&std::fs::read(path)?))
}
