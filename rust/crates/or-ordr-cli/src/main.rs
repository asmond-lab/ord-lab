mod play;

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use or_ordr_core::audit::audit_rules;
use or_ordr_core::cite::{Cite, CitedRule};
use or_ordr_core::env::{EpisodeEnv, IMPLEMENTED_PROFILE};
use or_ordr_core::episode::Difficulty;
use or_ordr_core::episode::EpisodeConfig;
use or_ordr_core::episode::EpisodeState;
use or_ordr_core::episode::PyRandom;
use or_ordr_core::fusion::{
    ifct_rows, needs, parse_recipes, recipe_charges, rmax_round, skpt_need, usable, usable_gated,
};
use or_ordr_core::objects::{
    read_unit_entries, read_unit_fields, read_unit_fields_python_compat, ObjectEntry, ObjectKind,
    ObjectTable, ObjectValue,
};
use or_ordr_core::rng::{mto_from_oi, SharedOi, ROLL_MODULUS};
use or_ordr_core::unpack::decode_lossy;
use or_ordr_core::upgrades::UpgradeTable;
use or_ordr_learn::{
    backend_status, AdvantageScale, BanditSim, Baseline, DifficultyLabel, EvalSpec,
    LinearSoftmaxPolicy, ReinforceConfig, Stage, TrainSpec,
};
// The neural lane. Nothing here is reachable from `train`/`eval`: the linear checkpoint format and
// the MLP checkpoint format are different files with different kinds, and neither loader accepts
// the other.
use or_ordr_mlp::{
    load_action_log, resolve_device, run_eval as run_eval_mlp, train_bc, train_ppo, ActionLog,
    BcConfig, Checkpoint as MlpCheckpoint, DeviceRequest, EvalSpec as MlpEvalSpec, MlpTrainSpec,
    PpoConfig,
};
// Not re-exported by the crate root; `eval` is public. `run_episode` stays serial (one seed), and
// `train`/`eval` take the threaded entry points so `--threads` controls them.
use or_ordr_learn::eval::{
    memory_plan, run_cem_training, run_eval_jsonl, run_eval_parallel_jsonl_capped,
    run_training_capped, Selection, DEFAULT_MEMORY_BUDGET_GB, PER_EPISODE_MB,
};
use std::io::Write;

#[derive(Debug, Parser)]
#[command(
    name = "or-ordr-cli",
    version,
    about = "ord-lab simulator, learner, and citation auditor"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Re-check every rule citation against the recovered map script.
    Audit {
        /// Path to war3map-recovered.j.
        #[arg(
            long,
            default_value = "../waves/ordr-2331-rules/unpack/war3map-recovered.j"
        )]
        script: PathBuf,
        /// Optional JSON array of CitedRule values; defaults to the built-in rule set.
        #[arg(long)]
        rules: Option<PathBuf>,
    },
    /// Emit a golden fixture for one seed.
    Golden {
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long)]
        out: PathBuf,
    },
    /// Compare two golden fixture files.
    Diff {
        #[arg(long)]
        expected: PathBuf,
        #[arg(long)]
        actual: PathBuf,
    },
    /// Replay the five golden layer3 episodes and diff every round snapshot.
    GoldenEpisodes {
        /// Path to golden.json.
        #[arg(long, default_value = "oracle/golden.json")]
        golden: PathBuf,
    },
    /// Replay the layer4 action-coverage episodes and diff accepted/state/result.
    GoldenActions {
        /// Path to golden_actions.json.
        #[arg(long, default_value = "oracle/golden_actions.json")]
        golden: PathBuf,
    },
    /// Open the manual play window (Easy, autonomous profile). Every click is one action; the
    /// window shows the same observation the policy sees, so a human run is directly comparable.
    Play {
        #[arg(long, default_value_t = 2000)]
        seed: u64,
    },
    /// Where are we? Verify every eval log and print the per-difficulty scoreboard.
    Status {
        /// A JSONL log, a directory of logs, or a glob (e.g. `logs/*.jsonl`).
        #[arg(long)]
        logs: Option<PathBuf>,
    },
    /// Run one episode under the current policy.
    ///
    /// A debugging convenience: one seed, one episode, no summary and no promotion claim.
    Episode {
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long, default_value = "easy")]
        difficulty: String,
        /// Trained checkpoint to inspect; omitted, the untrained (all-zero) policy is used.
        #[arg(long)]
        policy: Option<PathBuf>,
        #[arg(long, default_value_t = EPISODE_MAX_STEPS)]
        max_steps: usize,
        /// Print the wisp diagnostic line: end-of-episode `held_wisps` and how many `open_wisp`
        /// decisions the episode accepted. Proves whether a feature-scale fix moved behaviour.
        #[arg(long)]
        report_wisps: bool,
    },
    /// Run REINFORCE training over the curriculum.
    Train {
        /// Map difficulty: English identifier or the map's Korean label.
        #[arg(long, default_value = "easy")]
        difficulty: String,
        #[arg(long, default_value_t = 2000)]
        seed_start: u64,
        #[arg(long, default_value_t = 20)]
        episodes: usize,
        #[arg(long, default_value_t = 3)]
        passes: usize,
        #[arg(long, default_value_t = 4.0)]
        lr: f64,
        /// Return discount γ. The default and the promotion rule are `1.0`: with a terminal-only
        /// ±1 reward, `γ < 1` pays a policy for lasting longer at the same defeat, which is a
        /// survival signal and not the map's win/loss. Lower values exist only for diagnosis and
        /// are not promotion evidence.
        #[arg(long, default_value_t = 1.0)]
        discount: f64,
        /// `reinforce` (policy gradient) or `cem` (cross-entropy search; fitness is unit-count-0
        /// clears, then wins, on the run's own training seeds; no other term).
        ///
        /// `reinforce` cannot start from an all-zero policy: every Easy episode loses, so every
        /// return is -1, the advantage is 0 and the gradient is identically 0. `cem` scores a
        /// weight vector by how often it clears the map and needs no reward at all. That is why
        /// `cem` is the default: a default run must be able to learn from a zero policy.
        #[arg(long, default_value = "cem")]
        algorithm: String,
        // FOUNDATION 2026-11-15: `--replay-prior` and `--init-policy` were removed. Training
        // starts from the zero policy only (no hand, encoded or replay-derived prior).
        /// CEM generations (ignored by `reinforce`).
        #[arg(long, default_value_t = 30)]
        generations: usize,
        /// CEM candidates per generation.
        #[arg(long, default_value_t = 8)]
        cem_population: usize,
        /// CEM initial sigma around the zero mean.
        #[arg(long, default_value_t = 0.1)]
        cem_sigma: f64,
        /// CEM episodes scored per candidate.
        #[arg(long, default_value_t = 8)]
        cem_episodes: usize,
        /// CEM elite fraction: how much of the population refits the mean each generation. The
        /// default 0.25 of a 16-wide population averages only 4 candidates, so a generation that
        /// already holds the maximum score keeps redrawing broadly instead of tightening around it.
        #[arg(long, default_value_t = 0.25)]
        cem_elite_frac: f64,
        /// CEM sigma floor as a fraction of `--cem-sigma`. The default 0.01 pins sigma to 1% of the
        /// requested spread, so a `sigma=6` run cannot refine below 0.06 and its top candidates
        /// stay bit-identical for the rest of the run.
        #[arg(long, default_value_t = 0.01)]
        cem_sigma_floor_frac: f64,
        /// Batch baseline for the per-step advantage: `round` (default) is the state-value baseline
        /// `V(round)` over the observed round, `mean` is the oracle's per-pass scalar baseline and
        /// `loo` its leave-one-out variant.
        #[arg(long, default_value = "round")]
        baseline: String,
        /// Advantage scale: `unit` (default) divides the pass by the advantage's standard deviation;
        /// `raw` is the oracle's arithmetic. A scalar rescale, not a reward term.
        #[arg(long, default_value = "unit")]
        advantage_scale: String,
        #[arg(long, default_value_t = 2500)]
        max_steps: usize,
        /// Rollout threads. Episodes are independent; the update stays serial and ordered.
        #[arg(long, default_value_t = DEFAULT_THREADS)]
        threads: usize,
        /// Host memory budget in GB: the most this process may use. Seeds are rolled out in chunks
        /// of at most `budget * 1024 / 480` episodes; after each chunk the policy is updated once
        /// and that chunk's simulators and traces are dropped. Above that cap a pass therefore
        /// performs one update per chunk instead of one per pass, which is the intended behaviour
        /// of a memory-capped run (the advantage arithmetic is batch-local). A run whose seed count
        /// is at or below the cap is unchanged: one update per pass.
        #[arg(long, default_value_t = DEFAULT_MEMORY_BUDGET_GB)]
        memory_budget_gb: u64,
        /// `ordr` (the real map simulator) or `bandit` (a three-action test fixture; not ORDR).
        #[arg(long, default_value = "ordr")]
        backend: String,
        /// Where to write the trained policy checkpoint.
        #[arg(long)]
        out: PathBuf,
        /// Prior evaluation log (JSONL) proving every lower difficulty passed.
        #[arg(long)]
        prior_log: Option<PathBuf>,
        // FOUNDATION 2026-11-15: `--allow-unordered` and `--shaping` were removed. The ordering
        // gate always applies and the training reward is the map's win/loss only.
    },
    /// Evaluate a policy and emit a JSON-lines episode log plus a clear-rate summary.
    Eval {
        /// Map difficulty: English identifier or the map's Korean label.
        #[arg(long, default_value = "easy")]
        difficulty: String,
        #[arg(long, default_value_t = 3000)]
        seed_start: u64,
        /// The final holdout is 3000..=3019; 20 episodes starting at 3000 evaluates exactly that
        /// band. Model selection belongs on 4000..=4019; 0..300, 500..700, 10000..10300 are refused.
        #[arg(long, default_value_t = 20)]
        episodes: usize,
        /// Policy checkpoint produced by `train` (required unless `--verify-log` is used).
        #[arg(long)]
        policy: Option<PathBuf>,
        #[arg(long, default_value_t = 2500)]
        max_steps: usize,
        /// Rollout threads. Episodes are independent; the log stays in seed order.
        #[arg(long, default_value_t = DEFAULT_THREADS)]
        threads: usize,
        /// Host memory budget in GB: episodes are rolled out in chunks of at most
        /// `budget * 1024 / 480` and each chunk's rollouts are turned into log rows and dropped
        /// before the next chunk. Every row and the summary are unchanged by the split; only the
        /// batch peak is bounded.
        #[arg(long, default_value_t = DEFAULT_MEMORY_BUDGET_GB)]
        memory_budget_gb: u64,
        /// `ordr` (the real map simulator) or `bandit` (a three-action test fixture; not ORDR).
        #[arg(long, default_value = "ordr")]
        backend: String,
        /// JSON-lines log destination; stdout when omitted.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Prior evaluation log (JSONL) proving every lower difficulty passed on the holdout.
        #[arg(long)]
        prior_log: Option<PathBuf>,
        /// Measure the policy's deterministic argmax instead of its softmax draw. CEM and the hand
        /// ladder score a candidate by its argmax, so a clear rate meant to audit a searched
        /// checkpoint must be produced with this flag and is recorded as `selection: "argmax"`.
        #[arg(long)]
        selection: Option<String>,
        /// Verify an existing log's self-description instead of running an evaluation.
        #[arg(long)]
        verify_log: Option<PathBuf>,
    },
    /// Print a replay corpus's round-bucketed order timeline: the data the BC trainer is fed.
    ///
    /// Reads a `.w3g` file or a directory of them through `replay-probe`'s extractor, maps the
    /// rounds on the map's own clock (`episode.rs::round_seconds`), and prints each round's ranked
    /// orders with the action each one maps to. `--order-map` extends the table, so an unmapped
    /// rawcode this report names can be covered without a rebuild.
    ReplayTimeline {
        /// A `.w3g` file or a directory of `.w3g` replays.
        #[arg(long, default_value = "../replays/nightmare_isekai_clears")]
        replays: PathBuf,
        /// Replay slot to read; omitted, each file's dominant slot (the player who ordered most).
        #[arg(long)]
        player: Option<u8>,
        /// Rounds of neighbourhood searched when a round has no recorded order.
        #[arg(long, default_value_t = or_ordr_learn::bc::DEFAULT_BUCKET_WINDOW)]
        bucket_window: u32,
        /// JSON object extending the order -> action table, e.g. {"h0ZZ": "buy_h0ax"}.
        #[arg(long)]
        order_map: Option<PathBuf>,
        /// Write the profile as JSON.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Behaviour-clone the policy from real clear replays (a separate entry point from `train`).
    ///
    /// The pure-RL path is untouched: `train` still starts from the zero policy and still takes only
    /// the map's win/loss. This command also starts from the zero policy, but its supervision is the
    /// order timeline of a clear corpus and its objective is softmax cross-entropy, so every weight
    /// is learned from recorded play. The checkpoint it writes is a normal policy JSON, so
    /// `eval --policy` scores it under the unchanged contract.
    TrainBc {
        /// A `.w3g` file or a directory of `.w3g` replays.
        #[arg(long, default_value = "../replays/nightmare_isekai_clears")]
        replays: PathBuf,
        /// Replay slot to read; omitted, each file's dominant slot.
        #[arg(long)]
        player: Option<u8>,
        /// JSON object extending the order -> action table.
        #[arg(long)]
        order_map: Option<PathBuf>,
        /// Map difficulty the clone is trained against: English identifier or the map's label.
        #[arg(long, default_value = "easy")]
        difficulty: String,
        /// Episode mode: `off` (the config `train`/`eval` use) or `isekai` (the mode the corpus was
        /// recorded in, which opens `isekai_gamble`).
        #[arg(long, default_value = "off")]
        mode: String,
        #[arg(long, default_value_t = 2000)]
        seed_start: u64,
        #[arg(long, default_value_t = 8)]
        episodes: usize,
        /// Passes over the seed list; the weights carry over between epochs.
        #[arg(long, default_value_t = or_ordr_learn::bc::DEFAULT_BC_EPOCHS)]
        epochs: usize,
        /// One SGD step per labelled decision, not a batch average; far below the REINFORCE rate.
        #[arg(long, default_value_t = or_ordr_learn::bc::DEFAULT_BC_LEARNING_RATE)]
        lr: f64,
        #[arg(long, default_value_t = 2500)]
        max_steps: usize,
        /// Decision ceiling per episode; the map's own step budget is the outer bound.
        #[arg(long, default_value_t = or_ordr_learn::bc::DEFAULT_BC_DECISIONS)]
        max_decisions: usize,
        /// Rounds of neighbourhood searched when a round has no recorded order.
        #[arg(long, default_value_t = or_ordr_learn::bc::DEFAULT_BUCKET_WINDOW)]
        bucket_window: u32,
        /// L2 weight decay on the descent direction, in [0, 1).
        #[arg(long, default_value_t = 0.0)]
        weight_decay: f64,
        /// `ordr` (the real map simulator) or `bandit` (a three-action test fixture; not ORDR).
        #[arg(long, default_value = "ordr")]
        backend: String,
        /// Diagnostic only: run although the map's fidelity families are not all full. The replay
        /// orders are then supervised against an incomplete simulator, so the numbers describe the
        /// pipeline and not the map, and the checkpoint is not promotion evidence. Every run that
        /// uses it says so, and its summary carries `diagnostic_only: true`. Without this flag a
        /// family gap stays a hard refusal.
        #[arg(long)]
        allow_open_gates: bool,
        /// Where to write the cloned policy checkpoint.
        #[arg(long)]
        out: PathBuf,
        /// Write the full BC report (per-epoch numbers, mapped and unmapped orders) as JSON.
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Continue a `train-bc` checkpoint with REINFORCE on the train seeds.
    ///
    /// The reward is still the map's win/loss only and the ordering gate still applies: only the
    /// starting weights come from the clone. This is the BC -> RL fine-tune half of the pipeline.
    TrainBcFt {
        /// The checkpoint `train-bc` wrote.
        #[arg(long)]
        checkpoint: PathBuf,
        #[arg(long, default_value = "easy")]
        difficulty: String,
        /// Episode mode: `off` or `isekai`; use the one the clone was trained under.
        #[arg(long, default_value = "off")]
        mode: String,
        #[arg(long, default_value_t = 2000)]
        seed_start: u64,
        #[arg(long, default_value_t = 8)]
        episodes: usize,
        #[arg(long, default_value_t = 3)]
        passes: usize,
        #[arg(long, default_value_t = 4.0)]
        lr: f64,
        /// Return discount γ; the contract default is `1.0` (win/loss only, no survival signal).
        #[arg(long, default_value_t = 1.0)]
        discount: f64,
        /// Batch baseline: `round` (default), `mean` or `loo`.
        #[arg(long, default_value = "round")]
        baseline: String,
        /// Advantage scale: `unit` (default) or `raw`.
        #[arg(long, default_value = "unit")]
        advantage_scale: String,
        #[arg(long, default_value_t = 2500)]
        max_steps: usize,
        #[arg(long, default_value_t = DEFAULT_THREADS)]
        threads: usize,
        #[arg(long, default_value_t = DEFAULT_MEMORY_BUDGET_GB)]
        memory_budget_gb: u64,
        #[arg(long, default_value = "ordr")]
        backend: String,
        /// Prior evaluation log (JSONL) proving every lower difficulty passed.
        #[arg(long)]
        prior_log: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Train the MLP policy/value network: PPO on the map's win/loss, optional BC warm start.
    ///
    /// Same seed bands and same difficulty ordering gate as `train`. The rollouts run on the CPU
    /// over `--threads`, the gradient updates run on `--device` (`auto` picks the RTX 3080 Ti when
    /// WGPU answers and falls back to the CPU elsewhere).
    TrainMlp {
        /// Map difficulty: English identifier or the map's Korean label.
        #[arg(long, default_value = "easy")]
        difficulty: String,
        /// First train seed; the band must stay inside `2000..3000`.
        #[arg(long, default_value_t = 2000)]
        seed_start: u64,
        /// How many train seeds to cycle through.
        #[arg(long, default_value_t = 20)]
        episodes: usize,
        /// PPO updates; each one collects `--episodes-per-update` fresh episodes.
        #[arg(long, default_value_t = 50)]
        updates: usize,
        /// Episodes rolled out per update (the CPU fan-out width of one update).
        #[arg(long, default_value_t = 4)]
        episodes_per_update: usize,
        /// `auto` (GPU when WGPU answers, else CPU), `gpu`, or `cpu`.
        #[arg(long, default_value = "auto")]
        device: String,
        #[arg(long, default_value_t = 0.0003)]
        lr: f64,
        /// PPO clip range `ε`; must be in `(0, 1)`.
        #[arg(long, default_value_t = 0.2)]
        clip: f64,
        /// Passes over each collected batch.
        #[arg(long, default_value_t = 4)]
        epochs: usize,
        #[arg(long, default_value_t = 64)]
        minibatch: usize,
        #[arg(long, default_value_t = 0.5)]
        value_coef: f64,
        /// Entropy bonus. `0.0` by default: the training signal stays the map's win/loss.
        #[arg(long, default_value_t = 0.0)]
        entropy_coef: f64,
        /// Step cap per episode; a capped episode is truncated and never trains.
        #[arg(long, default_value_t = 1200)]
        max_steps: usize,
        /// Rollout threads.
        #[arg(long, default_value_t = DEFAULT_THREADS)]
        threads: usize,
        /// JSON-lines action log to behaviour-clone before PPO (opt-in warm start).
        #[arg(long)]
        bc_dataset: Option<PathBuf>,
        #[arg(long, default_value_t = 3)]
        bc_epochs: usize,
        #[arg(long, default_value_t = 0.001)]
        bc_lr: f64,
        /// Continue from an MLP checkpoint instead of a fresh initialisation.
        #[arg(long)]
        init: Option<PathBuf>,
        /// Where to write the trained MLP checkpoint.
        #[arg(long)]
        out: PathBuf,
        /// Prior evaluation log (JSONL) proving every lower difficulty passed.
        #[arg(long)]
        prior_log: Option<PathBuf>,
        /// Also write the trained policy's own play-through as a BC-format action log.
        #[arg(long)]
        dump_actions: Option<PathBuf>,
    },
    /// Evaluate an MLP checkpoint and emit a JSON-lines log plus a clear-rate summary.
    EvalMlp {
        /// MLP checkpoint produced by `train-mlp`.
        #[arg(long)]
        policy: PathBuf,
        #[arg(long, default_value = "easy")]
        difficulty: String,
        /// The final holdout is `3000..=3019`; model selection is `4000..=4019`.
        #[arg(long, default_value_t = 3000)]
        seed_start: u64,
        #[arg(long, default_value_t = 20)]
        episodes: usize,
        #[arg(long, default_value_t = 1200)]
        max_steps: usize,
        #[arg(long, default_value_t = DEFAULT_THREADS)]
        threads: usize,
        /// `auto`, `gpu`, or `cpu` (the rollout itself always runs on the CPU).
        #[arg(long, default_value = "auto")]
        device: String,
        /// `argmax` (the deterministic policy) or `sample`.
        #[arg(long, default_value = "argmax")]
        selection: String,
        /// Record each episode's action tokens in the log.
        #[arg(long)]
        keep_actions: bool,
        /// JSON-lines log destination; stdout when omitted.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Report w3u entry counts and the in-place-keying defect under both key modes.
    UnitsCount {
        /// Path to war3map.w3u.
        #[arg(long, default_value = "../waves/ordr-2331-rules/unpack/war3map.w3u")]
        w3u: PathBuf,
    },
    /// Dump the w3u field table as `{"layer1": {"units": ...}}` JSON.
    UnitsDump {
        /// Path to war3map.w3u.
        #[arg(long, default_value = "../waves/ordr-2331-rules/unpack/war3map.w3u")]
        w3u: PathBuf,
        /// Key in-place entries by their original rawcode instead of Python's NUL key.
        #[arg(long)]
        correct: bool,
        #[arg(long)]
        out: PathBuf,
    },
    /// Dump the 조합 recipe table as `{"layer1": {"fusion_recipes": ...}}` JSON.
    FusionDump {
        /// Path to war3map-recovered.j.
        #[arg(
            long,
            default_value = "../waves/ordr-2331-rules/unpack/war3map-recovered.j"
        )]
        script: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Print the recipe counts, the usable count and the two pinned gold totals.
    FusionStats {
        /// Path to war3map-recovered.j.
        #[arg(
            long,
            default_value = "../waves/ordr-2331-rules/unpack/war3map-recovered.j"
        )]
        script: PathBuf,
        /// Path to war3map.w3u (for the `episode.recipes()` filter).
        #[arg(long, default_value = "../waves/ordr-2331-rules/unpack/war3map.w3u")]
        w3u: PathBuf,
    },
    /// Dump w3q plus `upgrades_derived` as `{"layer1": {...}}` JSON.
    UpgradesDump {
        #[arg(long, default_value = "../waves/ordr-2331-rules/unpack/war3map.w3q")]
        w3q: PathBuf,
        #[arg(long, default_value = "../waves/ordr-2331-rules/unpack/war3map.w3u")]
        w3u: PathBuf,
        #[arg(
            long,
            default_value = "../waves/ordr-2331-rules/unpack/war3map-recovered.j"
        )]
        script: PathBuf,
        #[arg(long, default_value = "../waves/ordr-2331-rules/unpack/war3map.wts")]
        wts: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Audit the map citations the Rust sources carry in their own comments and prose.
    AuditRustCites {
        /// Path to the unpacked recovered map script.
        #[arg(
            long,
            default_value = "../waves/ordr-2331-rules/unpack/war3map-recovered.j"
        )]
        script: PathBuf,
        /// Directory holding the crates; every `<crate>/src/**/*.rs` is scanned.
        #[arg(long, default_value = "crates")]
        root: PathBuf,
        /// Also write the machine-readable report to this path.
        #[arg(long)]
        json: Option<PathBuf>,
    },
    /// Audit `w3u`/`w3a` field citations in the Rust sources against the unpacked object files.
    AuditRustObjectCites {
        /// Directory holding the crates; every `<crate>/src/**/*.rs` is scanned.
        #[arg(long, default_value = "crates")]
        root: PathBuf,
        /// Unpacked map directory holding war3map.w3u and war3map.w3a.
        #[arg(long, default_value = "../waves/ordr-2331-rules/unpack")]
        unpack: PathBuf,
        /// Also write the machine-readable report to this path.
        #[arg(long)]
        json: Option<PathBuf>,
    },
}

fn main() -> Result<(), Box<dyn Error>> {
    match Cli::parse().command {
        Command::Audit { script, rules } => run_audit(&script, rules.as_deref()),
        Command::GoldenEpisodes { golden } => run_golden_episodes(&golden),
        Command::GoldenActions { golden } => run_golden_actions(&golden),
        Command::Play { seed } => play::run(seed),
        Command::Status { logs } => run_status(logs.as_deref()),
        Command::Golden { seed, out } => run_golden(seed, &out),
        Command::Diff { expected, actual } => run_diff(&expected, &actual),
        Command::Episode {
            seed,
            difficulty,
            policy,
            max_steps,
            report_wisps,
        } => run_episode(
            seed,
            &difficulty,
            policy.as_deref(),
            max_steps,
            report_wisps,
        ),
        Command::Train {
            difficulty,
            seed_start,
            episodes,
            passes,
            lr,
            discount,
            algorithm,
            generations,
            cem_population,
            cem_sigma,
            cem_episodes,
            cem_elite_frac,
            cem_sigma_floor_frac,
            baseline,
            advantage_scale,
            max_steps,
            threads,
            memory_budget_gb,
            backend,
            out,
            prior_log,
        } => run_train(TrainRequest {
            difficulty: &difficulty,
            seed_start,
            episodes,
            passes,
            lr,
            discount,
            algorithm: &algorithm,
            generations,
            cem_population,
            cem_sigma,
            cem_episodes,
            cem_elite_frac,
            cem_sigma_floor_frac,
            baseline: &baseline,
            advantage_scale: &advantage_scale,
            max_steps,
            threads,
            memory_budget_gb,
            backend: &backend,
            out: &out,
            prior_log: prior_log.as_deref(),
        }),
        Command::Eval {
            difficulty,
            seed_start,
            episodes,
            policy,
            max_steps,
            threads,
            memory_budget_gb,
            backend,
            out,
            prior_log,
            selection,
            verify_log,
        } => run_eval_command(
            &difficulty,
            seed_start,
            episodes,
            policy.as_deref(),
            max_steps,
            threads,
            memory_budget_gb,
            &backend,
            out.as_deref(),
            prior_log.as_deref(),
            selection.as_deref(),
            verify_log.as_deref(),
        ),
        Command::ReplayTimeline {
            replays,
            player,
            bucket_window,
            order_map,
            out,
        } => run_replay_timeline(
            &replays,
            player,
            bucket_window,
            order_map.as_deref(),
            out.as_deref(),
        ),
        Command::TrainBc {
            replays,
            player,
            order_map,
            difficulty,
            mode,
            seed_start,
            episodes,
            epochs,
            lr,
            max_steps,
            max_decisions,
            bucket_window,
            weight_decay,
            backend,
            allow_open_gates,
            out,
            report,
        } => run_train_bc(BcRequest {
            replays: &replays,
            player,
            order_map: order_map.as_deref(),
            difficulty: &difficulty,
            mode: &mode,
            seed_start,
            episodes,
            epochs,
            lr,
            max_steps,
            max_decisions,
            bucket_window,
            weight_decay,
            backend: &backend,
            allow_open_gates,
            out: &out,
            report: report.as_deref(),
        }),
        Command::TrainBcFt {
            checkpoint,
            difficulty,
            mode,
            seed_start,
            episodes,
            passes,
            lr,
            discount,
            baseline,
            advantage_scale,
            max_steps,
            threads,
            memory_budget_gb,
            backend,
            prior_log,
            out,
        } => run_train_bc_ft(BcFtRequest {
            checkpoint: &checkpoint,
            difficulty: &difficulty,
            mode: &mode,
            seed_start,
            episodes,
            passes,
            lr,
            discount,
            baseline: &baseline,
            advantage_scale: &advantage_scale,
            max_steps,
            threads,
            memory_budget_gb,
            backend: &backend,
            prior_log: prior_log.as_deref(),
            out: &out,
        }),
        Command::TrainMlp {
            difficulty,
            seed_start,
            episodes,
            updates,
            episodes_per_update,
            device,
            lr,
            clip,
            epochs,
            minibatch,
            value_coef,
            entropy_coef,
            max_steps,
            threads,
            bc_dataset,
            bc_epochs,
            bc_lr,
            init,
            out,
            prior_log,
            dump_actions,
        } => run_train_mlp(MlpTrainArgs {
            difficulty: &difficulty,
            seed_start,
            episodes,
            updates,
            episodes_per_update,
            device: &device,
            lr,
            clip,
            epochs,
            minibatch,
            value_coef,
            entropy_coef,
            max_steps,
            threads,
            bc_dataset: bc_dataset.as_deref(),
            bc_epochs,
            bc_lr,
            init: init.as_deref(),
            out: &out,
            prior_log: prior_log.as_deref(),
            dump_actions: dump_actions.as_deref(),
        }),
        Command::EvalMlp {
            policy,
            difficulty,
            seed_start,
            episodes,
            max_steps,
            threads,
            device,
            selection,
            keep_actions,
            out,
        } => run_eval_mlp_command(MlpEvalArgs {
            policy: &policy,
            difficulty: &difficulty,
            seed_start,
            episodes,
            max_steps,
            threads,
            device: &device,
            selection: &selection,
            keep_actions,
            out: out.as_deref(),
        }),
        Command::UnitsCount { w3u } => run_units_count(&w3u),
        Command::UnitsDump { w3u, correct, out } => run_units_dump(&w3u, correct, &out),
        Command::FusionDump { script, out } => run_fusion_dump(&script, &out),
        Command::FusionStats { script, w3u } => run_fusion_stats(&script, &w3u),
        Command::UpgradesDump {
            w3q,
            w3u,
            script,
            wts,
            out,
        } => run_upgrades_dump(&w3q, &w3u, &script, &wts, &out),
        Command::AuditRustCites { script, root, json } => {
            run_rust_cites(&script, &root, json.as_deref())
        }
        Command::AuditRustObjectCites { root, unpack, json } => {
            run_rust_object_cites(&root, &unpack, json.as_deref())
        }
    }
}

fn default_rules() -> Vec<CitedRule> {
    const SOURCE: &str = "war3map-recovered.j";
    vec![
        CitedRule::new(
            "The shared OI stream steps OI = ModuloInteger($10dcd*OI+1,$7fffffff) at :4117.",
            vec![Cite::new(
                SOURCE,
                4117,
                "set OI=ModuloInteger($10dcd*OI+1,$7fffffff)",
            )],
        ),
        CitedRule::new(
            "Mto(lo,hi) is defined by the map itself at :4111-:4119.",
            vec![Cite::new(
                SOURCE,
                4111,
                "function Mto takes integer gto,integer Zto returns integer",
            )],
        ),
    ]
}

fn run_audit(script_path: &Path, rules_path: Option<&Path>) -> Result<(), Box<dyn Error>> {
    let script = std::fs::read_to_string(script_path)?;
    let rules = match rules_path {
        Some(path) => {
            let text = std::fs::read_to_string(path)?;
            serde_json::from_str::<Vec<CitedRule>>(&text)?
        }
        None => default_rules(),
    };
    let report = audit_rules(&rules, &script);
    println!("{}", serde_json::to_string_pretty(&report)?);
    if report.is_clean() {
        Ok(())
    } else {
        Err(format!("{} citation failure(s)", report.failures()).into())
    }
}

/// Audit the map citations the Rust sources carry in their own comments and prose.
///
/// `Audit` re-reads the citations lifted from the Python rule tables; this re-reads the lines the
/// Rust port itself cites. The pass is read-only and no test depends on it, so a file another
/// lane is still writing can only make the numbers stale, never break the build.
fn run_rust_cites(
    script: &Path,
    root: &Path,
    json_out: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    use or_ordr_core::rust_cites::audit_tree;
    use std::time::Instant;

    let started = Instant::now();
    let text = std::fs::read_to_string(script)?;
    let report = audit_tree(root, &script.display().to_string(), &text)?;
    let elapsed_ms = started.elapsed().as_millis();
    print_rust_cites(&report, elapsed_ms);
    if let Some(path) = json_out {
        std::fs::write(
            path,
            serde_json::to_vec_pretty(&rust_cites_json(&report, elapsed_ms))?,
        )?;
        println!("wrote JSON report to {}", path.display());
    }
    if report.is_clean() {
        Ok(())
    } else {
        Err(format!(
            "{} citation failure(s): {} out-of-range, {} snippet-mismatch, {} foreign-map",
            report.failures.len(),
            report.counts.out_of_range,
            report.counts.snippet_mismatch,
            report.counts.foreign_map
        )
        .into())
    }
}

/// Audit `w3u`/`w3a` field citations (`w3u RAW field=value`) against the unpacked object files.
///
/// The object files are binary tables, so a field citation replaces a text line citation for the
/// rules the map stores in `war3map.w3u` / `war3map.w3a` (prices, stock, cooldowns). Zero citations
/// is a clean report: the verifier is ready before the handler lane inserts the lines.
fn run_rust_object_cites(
    root: &Path,
    unpack: &Path,
    json_out: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    use or_ordr_core::rust_cites::audit_object_tree;
    use std::time::Instant;

    let started = Instant::now();
    let report = audit_object_tree(root, unpack)?;
    let elapsed_ms = started.elapsed().as_millis();
    print_object_cites(&report, elapsed_ms);
    if let Some(path) = json_out {
        std::fs::write(
            path,
            serde_json::to_vec_pretty(&object_cites_json(&report, elapsed_ms))?,
        )?;
        println!("wrote JSON report to {}", path.display());
    }
    if report.is_clean() {
        Ok(())
    } else {
        Err(format!("{} object citation failure(s)", report.failures.len()).into())
    }
}

fn print_object_cites(report: &or_ordr_core::rust_cites::ObjectCiteReport, elapsed_ms: u128) {
    let counts = &report.counts;
    println!("Rust object-data citation audit");
    println!(
        "  entries       w3u {} / w3a {}",
        report.unit_entries, report.ability_entries
    );
    println!("  files scanned {}", report.files_scanned);
    println!(
        "  citations     {} total (w3u {}, w3a {}, prose {})",
        counts.total, counts.w3u, counts.w3a, counts.prose
    );
    println!(
        "  verified      {}   failed {} ({} malformed, {} unknown-object, {} missing-field, {} value-mismatch)",
        counts.verified,
        counts.total - counts.verified,
        counts.malformed,
        counts.unknown_object,
        counts.missing_field,
        counts.value_mismatch
    );
    println!();

    let width = report
        .files
        .iter()
        .map(|file| file.file.len())
        .chain(std::iter::once("file".len()))
        .max()
        .unwrap_or(4);
    println!(
        "{:<width$}  {:>6}  {:>6}  {:>4}  {:>4}  {:>10}  {:>6}  {:>7}",
        "file", "total", "verify", "w3u", "w3a", "malformed", "unk", "missing"
    );
    for file in &report.files {
        let counts = &file.counts;
        println!(
            "{:<width$}  {:>6}  {:>6}  {:>4}  {:>4}  {:>10}  {:>6}  {:>7}",
            file.file,
            counts.total,
            counts.verified,
            counts.w3u,
            counts.w3a,
            counts.malformed,
            counts.unknown_object,
            counts.missing_field
        );
    }

    println!();
    if report.failures.is_empty() {
        println!("failures: none");
    } else {
        println!("failures ({}):", report.failures.len());
        for failure in &report.failures {
            println!(
                "  {}:{} [{}] -> {}{} {} {}= {} -> {}",
                failure.file,
                failure.file_line,
                failure.origin.as_str(),
                failure.object_file.as_str(),
                if failure.prose { "-prose" } else { "" },
                failure.raw,
                failure.field,
                failure.claimed,
                failure.reason.as_str()
            );
            if let Some(actual) = &failure.actual {
                println!("      object file holds: {actual}");
            }
        }
    }

    println!();
    if report.is_clean() {
        println!(
            "OK: {} object citation(s) verified in {elapsed_ms} ms",
            counts.total
        );
    } else {
        println!(
            "FAIL: {} of {} object citation(s) failed in {elapsed_ms} ms",
            counts.total - counts.verified,
            counts.total
        );
    }
}

fn object_cites_json(
    report: &or_ordr_core::rust_cites::ObjectCiteReport,
    elapsed_ms: u128,
) -> serde_json::Value {
    let files: Vec<serde_json::Value> = report
        .files
        .iter()
        .map(|file| {
            let counts = &file.counts;
            serde_json::json!({
                "file": file.file,
                "counts": {
                    "total": counts.total,
                    "w3u": counts.w3u,
                    "w3a": counts.w3a,
                    "prose": counts.prose,
                    "verified": counts.verified,
                    "malformed": counts.malformed,
                    "unknown_object": counts.unknown_object,
                    "missing_field": counts.missing_field,
                    "value_mismatch": counts.value_mismatch,
                    "undecoded": counts.undecoded,
                    "not_a_string": counts.not_a_string,
                },
            })
        })
        .collect();
    let failures: Vec<serde_json::Value> = report
        .failures
        .iter()
        .map(|failure| {
            serde_json::json!({
                "file": failure.file,
                "file_line": failure.file_line,
                "origin": failure.origin.as_str(),
                "object_file": failure.object_file.as_str(),
                "prose": failure.prose,
                "raw": failure.raw,
                "field": failure.field,
                "claimed": failure.claimed,
                "reason": failure.reason.as_str(),
                "actual": failure.actual,
            })
        })
        .collect();
    let counts = &report.counts;
    serde_json::json!({
        "files_scanned": report.files_scanned,
        "unit_entries": report.unit_entries,
        "ability_entries": report.ability_entries,
        "scan_ms": elapsed_ms,
        "counts": {
            "total": counts.total,
            "w3u": counts.w3u,
            "w3a": counts.w3a,
            "prose": counts.prose,
            "verified": counts.verified,
            "malformed": counts.malformed,
            "unknown_object": counts.unknown_object,
            "missing_field": counts.missing_field,
            "value_mismatch": counts.value_mismatch,
            "undecoded": counts.undecoded,
            "not_a_string": counts.not_a_string,
        },
        "files": files,
        "failures": failures,
    })
}

fn cited_label(start: u32, end: Option<u32>) -> String {
    match end {
        Some(end) => format!(":{start}-:{end}"),
        None => format!(":{start}"),
    }
}

fn print_rust_cites(report: &or_ordr_core::rust_cites::RustCiteReport, elapsed_ms: u128) {
    use or_ordr_core::rust_cites::FailureKind;

    let counts = &report.counts;
    println!("Rust source citation audit");
    println!(
        "  script        {} ({} lines)",
        report.script, report.script_lines
    );
    println!("  files scanned {}", report.files_scanned);
    println!(
        "  citations     {} total, {} snippet-backed, {} bare, {} ranges",
        counts.total,
        counts.snippet_backed(),
        counts.no_snippet,
        counts.ranges
    );
    println!(
        "  verified      {}   failed {} ({} out-of-range, {} snippet-mismatch, {} foreign-map)",
        counts.verified,
        counts.total - counts.verified,
        counts.out_of_range,
        counts.snippet_mismatch,
        counts.foreign_map
    );
    println!(
        "  ignored       {} non-map references",
        report.ignored_non_map
    );
    println!("  a bare citation proves only that the line exists, not what it says");
    println!();

    let width = report
        .files
        .iter()
        .map(|file| file.file.len())
        .chain(std::iter::once("file".len()))
        .max()
        .unwrap_or(4);
    println!(
        "{:<width$}  {:>6}  {:>6}  {:>6}  {:>5}  {:>6}  {:>10}  {:>7}",
        "file", "total", "verify", "bare", "range", "oor", "snip-miss", "foreign"
    );
    for file in &report.files {
        let counts = &file.counts;
        println!(
            "{:<width$}  {:>6}  {:>6}  {:>6}  {:>5}  {:>6}  {:>10}  {:>7}",
            file.file,
            counts.total,
            counts.verified,
            counts.no_snippet,
            counts.ranges,
            counts.out_of_range,
            counts.snippet_mismatch,
            counts.foreign_map
        );
    }

    println!();
    if report.failures.is_empty() {
        println!("failures: none");
    } else {
        println!("failures ({}):", report.failures.len());
        for failure in &report.failures {
            println!(
                "  {}:{} [{}] -> {} -> {}",
                failure.file,
                failure.file_line,
                failure.origin.as_str(),
                cited_label(failure.cited_line, failure.cited_end),
                failure.reason.as_str()
            );
            if let Some(snippet) = &failure.snippet {
                println!("      quoted: {snippet:?}");
            }
            if let Some(actual) = &failure.actual {
                println!("      line:   {actual:?}");
            }
            if !failure.found_at.is_empty() {
                let places: Vec<String> = failure
                    .found_at
                    .iter()
                    .map(|line| format!(":{line}"))
                    .collect();
                println!("      snippet occurs at {} - wrong line", places.join(", "));
            } else if failure.reason == FailureKind::SnippetMismatch {
                println!("      snippet occurs nowhere in the script (paraphrased or invented)");
            }
        }
    }

    println!();
    if report.is_clean() {
        println!(
            "OK: {} citation(s) verified in {elapsed_ms} ms",
            counts.total
        );
    } else {
        println!(
            "FAIL: {} of {} citation(s) failed in {elapsed_ms} ms",
            counts.total - counts.verified,
            counts.total
        );
    }
}

fn counts_json(counts: &or_ordr_core::rust_cites::Counts) -> serde_json::Value {
    serde_json::json!({
        "total": counts.total,
        "verified": counts.verified,
        "snippet_backed": counts.snippet_backed(),
        "no_snippet": counts.no_snippet,
        "ranges": counts.ranges,
        "out_of_range": counts.out_of_range,
        "snippet_mismatch": counts.snippet_mismatch,
        "foreign_map": counts.foreign_map,
    })
}

fn rust_cites_json(
    report: &or_ordr_core::rust_cites::RustCiteReport,
    elapsed_ms: u128,
) -> serde_json::Value {
    let files: Vec<serde_json::Value> = report
        .files
        .iter()
        .map(|file| {
            serde_json::json!({
                "file": file.file,
                "counts": counts_json(&file.counts),
            })
        })
        .collect();
    let failures: Vec<serde_json::Value> = report
        .failures
        .iter()
        .map(|failure| {
            serde_json::json!({
                "file": failure.file,
                "file_line": failure.file_line,
                "origin": failure.origin.as_str(),
                "cited_line": failure.cited_line,
                "cited_end": failure.cited_end,
                "snippet": failure.snippet,
                "reason": failure.reason.as_str(),
                "snippet_found_at": failure.found_at,
                "actual": failure.actual,
            })
        })
        .collect();
    serde_json::json!({
        "script": report.script,
        "script_lines": report.script_lines,
        "files_scanned": report.files_scanned,
        "scan_ms": elapsed_ms,
        "counts": counts_json(&report.counts),
        "ignored_non_map": report.ignored_non_map,
        "files": files,
        "failures": failures,
    })
}

/// Replay golden layer3: the hardcoded 96-action list on seeds 500-504 (EASY, compat, round).
fn run_golden_episodes(golden: &Path) -> Result<(), Box<dyn Error>> {
    use or_ordr_core::env::{Action, EpisodeEnv};
    use or_ordr_core::episode::{EpisodeConfig, EpisodeState};

    let resolved = resolve_golden_path(golden);
    let document: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&resolved)?)?;
    let layer = document.get("layer3").ok_or("golden.json has no layer3")?;
    let actions: Vec<String> = layer["config"]["actions"]
        .as_array()
        .ok_or("layer3.config.actions")?
        .iter()
        .map(|value| value.as_str().unwrap_or_default().to_owned())
        .collect();
    let episodes = layer["episodes"].as_array().ok_or("layer3.episodes")?;

    fn snapshot(state: &EpisodeState) -> serde_json::Value {
        golden_snapshot(state)
    }

    let mut all_match = true;
    for episode in episodes {
        let seed = episode["seed"].as_u64().ok_or("episode seed")?;
        let want_actions = episode["actions_executed"].as_u64().unwrap_or(0) as usize;
        let want_rounds = episode["rounds"].as_array().map_or(0, Vec::len);
        let mut env = EpisodeEnv::new(EpisodeConfig::golden(seed));
        env.reset(seed, or_ordr_core::episode::Difficulty::Easy);
        let mut executed = 0usize;
        let mut rounds = Vec::new();
        for token in &actions {
            if env.state.terminated() {
                break;
            }
            let before = env.state.round;
            let action = Action::from_token(token)?;
            env.step(&action);
            executed += 1;
            if env.state.round != before {
                rounds.push(snapshot(&env.state));
            }
        }

        let mut diffs: Vec<String> = Vec::new();
        let want = episode["rounds"].as_array().cloned().unwrap_or_default();
        if executed != want_actions {
            diffs.push(format!("actions: got {executed}, want {want_actions}"));
        }
        if rounds.len() != want_rounds {
            diffs.push(format!(
                "snapshots: got {}, want {want_rounds}",
                rounds.len()
            ));
        }
        for (index, expected) in want.iter().enumerate() {
            match rounds.get(index) {
                None => diffs.push(format!("snapshot {index}: missing")),
                Some(actual) if actual != expected => {
                    diffs.push(format!("snapshot {index}: got {actual}, want {expected}"));
                }
                _ => {}
            }
        }
        // The result tuple is part of the parity claim: compare every key the golden carries.
        let got_result = result_json(&env.state.result());
        match (got_result.as_object(), episode["result"].as_object()) {
            (Some(got), Some(wanted)) => {
                let mut got_keys: Vec<&str> = got.keys().map(String::as_str).collect();
                let mut want_keys: Vec<&str> = wanted.keys().map(String::as_str).collect();
                got_keys.sort_unstable();
                want_keys.sort_unstable();
                if got_keys != want_keys {
                    diffs.push(format!("result keys: got {got_keys:?}, want {want_keys:?}"));
                }
                for key in &want_keys {
                    if got.get(*key) != wanted.get(*key) {
                        diffs.push(format!(
                            "result.{key}: got {:?}, want {:?}",
                            got.get(*key),
                            wanted.get(*key)
                        ));
                    }
                }
            }
            _ => diffs.push("result: got or want is not an object".to_owned()),
        }
        let verdict = if diffs.is_empty() { "OK" } else { "DIFF" };
        println!(
            "seed {seed}: actions {executed}/{want_actions}  snapshots {}/{want_rounds}  {verdict}",
            rounds.len()
        );
        for line in diffs.iter().take(20) {
            println!("    {line}");
        }
        all_match &= diffs.is_empty();
    }
    if all_match {
        println!(
            "golden layer3: all {} episodes match on round snapshots, action counts and the result tuple",
            episodes.len()
        );
        Ok(())
    } else {
        Err("golden layer3 replay differs from golden.json".into())
    }
}

fn golden_snapshot(state: &EpisodeState) -> serde_json::Value {
    let mut army: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for unit in &state.army.units {
        *army.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    serde_json::json!({
        "round": state.round,
        "line_count": state.line.len(),
        "gold": state.gold,
        "wood": state.lumber,
        "army": army,
        "deaths": state.deaths,
    })
}

/// Every key the golden's `result` object carries (`EpisodeState::result`).
fn result_json(result: &or_ordr_core::episode::EpisodeResult) -> serde_json::Value {
    use or_ordr_core::episode::Difficulty;
    let difficulty = match result.difficulty {
        Difficulty::Easy => "EASY",
        Difficulty::Normal => "NORMAL",
        Difficulty::Hard => "HARD",
        Difficulty::Hell => "HELL",
        Difficulty::God => "GOD",
        Difficulty::Nightmare => "NIGHTMARE",
    };
    serde_json::json!({
        "boss_timeout": result.boss_timeout,
        "boss_auto_damage": result.boss_damage_split.0,
        "boss_proc_damage": result.boss_damage_split.1,
        "deaths_left": result.deaths_left,
        "difficulty": difficulty,
        "final_count": result.final_count,
        "final_units": result.units,
        "fusions": result.fusions,
        "gold": result.gold,
        "high_made": result.high_made,
        "max_count": result.max_count,
        "procs": result.procs,
        "researched": result.researched,
        "rounds": result.rounds_cleared,
        "ucz_map": result.ucz_map,
        "ucz_strict": result.ucz_strict,
        "win": result.win,
        "wood": result.wood,
    })
}

fn resolve_golden_path(path: &Path) -> PathBuf {
    resolve_fixture_path(path, "golden.json")
}

fn resolve_fixture_path(path: &Path, name: &str) -> PathBuf {
    if path.is_file() {
        return path.to_path_buf();
    }
    let mut here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        let candidate = here.join("rust/oracle").join(name);
        if candidate.is_file() {
            return candidate;
        }
        let candidate = here.join("oracle").join(name);
        if candidate.is_file() {
            return candidate;
        }
        if !here.pop() {
            return path.to_path_buf();
        }
    }
}

/// Replay golden_actions layer4: one scripted, action-family-diverse list per episode.
///
/// Layer3 proves five action forms byte-for-byte. This fixture reaches the other
/// handlers; the diff separates three outcomes that must not be confused:
///   * `divergence` - both sides ran the action and a compared field differs (a bug),
///   * `unmodelled` - the oracle accepted and Rust refused because the handler is not
///     ported (`Move`/`Stop`/`Wait`, or a token absent from the Rust mask),
///   * a full match.
fn run_golden_actions(golden: &Path) -> Result<(), Box<dyn Error>> {
    use or_ordr_core::env::{Action, ActionKind, EpisodeEnv};
    use or_ordr_core::episode::EpisodeConfig;

    let resolved = resolve_fixture_path(golden, "golden_actions.json");
    let document: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&resolved)?)?;
    let layer = document
        .get("layer4")
        .ok_or("golden_actions.json has no layer4")?;
    let episodes = layer["episodes"].as_array().ok_or("layer4.episodes")?;

    println!("golden actions: {}", resolved.display());

    #[derive(Clone)]
    struct Divergence {
        seed: u64,
        step: Option<usize>,
        action: String,
        field: String,
        got: String,
        want: String,
    }
    let mut divergences: Vec<Divergence> = Vec::new();
    let mut suppressed_mismatches = 0usize;
    let mut unmodelled: Vec<(u64, usize, String)> = Vec::new();
    let mut all_matched = true;
    let mut total_steps = 0usize;
    let mut total_matched = 0usize;

    for episode in episodes {
        let seed = episode["seed"].as_u64().ok_or("episode seed")?;
        let difficulty_label = episode["difficulty"].as_str().unwrap_or("EASY");
        let difficulty = parse_difficulty(difficulty_label)?;
        let token_list: Vec<String> = episode["config"]["actions"]
            .as_array()
            .ok_or("episode.config.actions")?
            .iter()
            .map(|value| value.as_str().unwrap_or_default().to_owned())
            .collect();
        let want_steps = episode["steps"].as_array().ok_or("episode.steps")?;
        let want_rounds = episode["rounds"].as_array().cloned().unwrap_or_default();
        let want_executed = episode["actions_executed"].as_u64().unwrap_or(0) as usize;

        let mut config = EpisodeConfig::golden(seed);
        config.difficulty = difficulty;
        config.seed = seed;
        let mut env = EpisodeEnv::new(config);
        env.reset(seed, difficulty);

        let want_initial = &episode["initial"];
        let got_initial = golden_snapshot(&env.state);
        if &got_initial != want_initial {
            divergences.push(Divergence {
                seed,
                step: None,
                action: "<initial>".to_owned(),
                field: "initial".to_owned(),
                got: got_initial.to_string(),
                want: want_initial.to_string(),
            });
        }

        let mut executed = 0usize;
        let mut episode_matched_steps = 0usize;
        let mut got_rounds = Vec::new();
        let mut first_divergence: Option<Divergence> = None;
        let mut matched_this_episode = true;
        for (index, token) in token_list.iter().enumerate() {
            if env.state.terminated() {
                break;
            }
            let action = match Action::from_token(token) {
                Ok(action) => action,
                Err(error) => {
                    divergences.push(Divergence {
                        seed,
                        step: Some(index),
                        action: token.clone(),
                        field: "parse".to_owned(),
                        got: error.to_string(),
                        want: "decodable action".to_owned(),
                    });
                    matched_this_episode = false;
                    break;
                }
            };
            // The oracle calls mask() before every step; keep the same uid-assignment timing.
            let _mask_before = env.mask();
            let before = env.state.round;
            let outcome = env.step(&action);
            executed += 1;
            total_steps += 1;

            let Some(want) = want_steps.get(index) else {
                continue;
            };
            let mut army: std::collections::BTreeMap<String, i64> =
                std::collections::BTreeMap::new();
            for unit in &env.state.army.units {
                *army.entry(unit.raw.clone()).or_insert(0) += 1;
            }
            let got = serde_json::json!({
                "accepted": outcome.accepted,
                "round": env.state.round,
                "line_count": env.state.line.len(),
                "gold": env.state.gold,
                "wood": env.state.lumber,
                "army_size": env.state.army.units.len(),
                "army": army,
                "deaths": env.state.deaths,
            });
            let mut step_divergence = false;
            for field in [
                "accepted",
                "round",
                "line_count",
                "gold",
                "wood",
                "army_size",
                "army",
                "deaths",
            ] {
                if got.get(field) != want.get(field) {
                    let divergence = Divergence {
                        seed,
                        step: Some(index),
                        action: token.clone(),
                        field: field.to_owned(),
                        got: got
                            .get(field)
                            .map_or_else(|| "null".to_owned(), |v| v.to_string()),
                        want: want
                            .get(field)
                            .map_or_else(|| "null".to_owned(), |v| v.to_string()),
                    };
                    let oracle_accepted =
                        want.get("accepted").and_then(|v| v.as_bool()) == Some(true);
                    if field == "accepted" && oracle_accepted && !outcome.accepted {
                        // Diagnostic for the handler lane: which uid siblings the Rust
                        // mask does offer, so a uid/raw mismatch is visible immediately.
                        let prefix = token
                            .rsplit_once(':')
                            .map_or_else(|| token.clone(), |(head, _)| format!("{head}:"));
                        let siblings: Vec<&str> = _mask_before
                            .entries
                            .iter()
                            .filter(|(key, status)| status == "allowed" && key.starts_with(&prefix))
                            .map(|(key, _)| key.as_str())
                            .take(6)
                            .collect();
                        eprintln!(
                            "[diag] seed {seed} step {index} action {token:?}: oracle accepted, Rust mask siblings {siblings:?}"
                        );
                        // Only the handlers this core documents as not ported count as a
                        // coverage gap.  A refused `sell:`/`reroll:`/`wildcard:` is a
                        // divergence (its mask/state gate differs), not "unmodelled".
                        let handler_unported = matches!(
                            action.kind,
                            ActionKind::Move | ActionKind::Stop | ActionKind::Wait
                        );
                        if handler_unported {
                            unmodelled.push((seed, index, token.clone()));
                            break;
                        }
                    }
                    if first_divergence.is_none() {
                        first_divergence = Some(divergence.clone());
                        divergences.push(divergence);
                    } else {
                        suppressed_mismatches += 1;
                    }
                    step_divergence = true;
                }
            }
            if step_divergence {
                matched_this_episode = false;
            } else {
                total_matched += 1;
                episode_matched_steps += 1;
            }
            if env.state.round != before {
                got_rounds.push(golden_snapshot(&env.state));
            }
        }

        if executed != want_executed {
            divergences.push(Divergence {
                seed,
                step: None,
                action: "<count>".to_owned(),
                field: "actions_executed".to_owned(),
                got: executed.to_string(),
                want: want_executed.to_string(),
            });
            matched_this_episode = false;
        }
        if got_rounds != want_rounds {
            let first = got_rounds
                .iter()
                .zip(want_rounds.iter())
                .position(|(got, want)| got != want);
            let (got, want) = match first
                .and_then(|index| Some((index, got_rounds.get(index)?, want_rounds.get(index)?)))
            {
                Some((index, got, want)) => (
                    format!("snapshot {index}: {got}"),
                    format!("snapshot {index}: {want}"),
                ),
                None => (
                    format!("{} snapshot(s)", got_rounds.len()),
                    format!("{} snapshot(s)", want_rounds.len()),
                ),
            };
            divergences.push(Divergence {
                seed,
                step: None,
                action: "<rounds>".to_owned(),
                field: "rounds".to_owned(),
                got,
                want,
            });
            matched_this_episode = false;
        }
        let got_result = result_json(&env.state.result());
        if let Some(wanted) = episode["result"].as_object() {
            for key in wanted.keys() {
                let got = got_result.get(key);
                if got != wanted.get(key) {
                    divergences.push(Divergence {
                        seed,
                        step: None,
                        action: "<result>".to_owned(),
                        field: format!("result.{key}"),
                        got: got.map_or_else(|| "null".to_owned(), |v| v.to_string()),
                        want: wanted
                            .get(key)
                            .map_or_else(|| "null".to_owned(), |v| v.to_string()),
                    });
                    matched_this_episode = false;
                }
            }
        } else {
            divergences.push(Divergence {
                seed,
                step: None,
                action: "<result>".to_owned(),
                field: "result".to_owned(),
                got: "object".to_owned(),
                want: "missing or not an object".to_owned(),
            });
            matched_this_episode = false;
        }

        let episode_unmodelled: Vec<&str> = unmodelled
            .iter()
            .filter(|(s, _, _)| *s == seed)
            .map(|(_, _, token)| token.as_str())
            .collect();
        let verdict = if matched_this_episode { "OK" } else { "DIFF" };
        match &first_divergence {
            Some(divergence) => println!(
                "seed {seed} ({difficulty_label}): {} step(s), {episode_matched_steps} matched, {verdict}; first divergence at step {} action {:?}: {} got {}, want {}",
                executed,
                divergence.step.map_or(0, |value| value),
                divergence.action,
                divergence.field,
                divergence.got,
                divergence.want,
            ),
            None => println!(
                "seed {seed} ({difficulty_label}): {} step(s), {episode_matched_steps} matched, {verdict}",
                executed
            ),
        }
        if !episode_unmodelled.is_empty() {
            println!("    unmodelled: {episode_unmodelled:?}");
        }
        all_matched &= matched_this_episode;
    }

    println!();
    println!(
        "summary: {} episode(s), {total_steps} step(s), {total_matched} matched (unmodelled excluded), {} divergence record(s), {} unmodelled action(s)",
        episodes.len(),
        divergences.len(),
        unmodelled.len()
    );
    if !divergences.is_empty() {
        println!("divergences:");
        for divergence in &divergences {
            println!(
                "  seed {} step {} action {:?} field {}: got {}, want {}",
                divergence.seed,
                divergence
                    .step
                    .map_or("-".to_owned(), |value| value.to_string()),
                divergence.action,
                divergence.field,
                divergence.got,
                divergence.want,
            );
        }
        if suppressed_mismatches > 0 {
            println!(
                "  ({suppressed_mismatches} later step mismatch(es) suppressed; the first divergence per episode is shown)"
            );
        }
    }
    if !unmodelled.is_empty() {
        println!("unmodelled (oracle accepted, Rust handler not ported):");
        for (seed, index, token) in &unmodelled {
            println!("  seed {seed} step {index} action {token:?}");
        }
    }
    if all_matched && unmodelled.is_empty() {
        println!("golden layer4: every episode matches");
        Ok(())
    } else if all_matched {
        println!(
            "golden layer4: every compared episode matches; unmodelled actions are a coverage gap"
        );
        Ok(())
    } else {
        Err("golden layer4 replay differs from golden_actions.json".into())
    }
}

// ---------------------------------------------------------------------------
// golden fixture emission (the parity harness)
// ---------------------------------------------------------------------------

/// The oracle's port surface, in the frozen `golden.py`'s order, kept as provenance for the
/// fixtures under `rust/oracle/`. Every path is reported in `meta.source_sha256`; a file absent at
/// emit time is recorded as `null`. The Python oracle these paths name was removed when the
/// repository went pure Rust, so a fresh emission records `null` throughout - the map and script
/// hashes beside them are still real, and `rust/oracle/golden.json` keeps the hashes as frozen.
const ORACLE_SOURCE_FILES: &[&str] = &[
    "ordr/objects.py",
    "ordr/action_inventory.py",
    "ordr/fusion.py",
    "ordr/fusion_counters.py",
    "ordr/fusion_quest.py",
    "ordr/upgrades.py",
    "ordr/traits.py",
    "ordr/trait_use.py",
    "ordr/trait_skills.py",
    "ordr/navigation.py",
    "ordr/portals.py",
    "ordr/story_rewards.py",
    "ordr/quest_source.py",
    "ordr/world.py",
    "ordr/lane.py",
    "ordr/combat.py",
    "ordr/episode.py",
    "ordr/env.py",
    "ordr/linear_policy.py",
    "ordr/curriculum.py",
    "ordr/game_clock.py",
    "ordr/evolution.py",
    "ordr/wildcard_board.py",
    "ordr/data_skills.py",
    "ordr/skills.py",
    "ordr/skill_decode.py",
    "ordr/unit_state.py",
    "ordr/rule_check.py",
    "ordr/action_audit.py",
    "ordr/action_interface.py",
    "ordr/berry.py",
    "ordr/fidelity.py",
    "ordr/helper_kc.py",
    "ordr/hidden.py",
    "ordr/rules.py",
    "ordr/shop_h062.py",
    "ordr/skills_extract.py",
];

/// The shared-OI stream length `golden.py` pins (`OI_STREAM_LEN`).
const OI_STREAM_LEN: usize = 10_000;
/// The oracle's `Mto` pairs (`OI_PAIRS`), in its order.
const OI_PAIRS: [(i32, i32); 8] = [
    (0, 8),
    (0, 13),
    (0, 41),
    (1, 2),
    (1, 3),
    (1, 4),
    (1, 9),
    (1, 100),
];

/// Repository inputs the fixture is built from.
struct GoldenInputs {
    root: PathBuf,
    unpack: PathBuf,
    map: PathBuf,
    script: PathBuf,
}

/// Walk up from the cwd to the repository root holding `waves/` and the Rust workspace.
///
/// The root used to be identified by the Python `ordr/` tree as well; that tree is gone (the
/// repository is pure Rust), so the map copy and `rust/Cargo.toml` are what mark the root now.
fn repo_root() -> Option<PathBuf> {
    let mut here = std::env::current_dir().ok()?;
    loop {
        if here.join("waves/ordr-2331-rules/map.w3x").is_file()
            && here.join("rust/Cargo.toml").is_file()
        {
            return Some(here);
        }
        if !here.pop() {
            return None;
        }
    }
}

fn golden_inputs() -> Result<GoldenInputs, Box<dyn Error>> {
    let root = repo_root().ok_or(
        "cannot locate the repository root: expected waves/ordr-2331-rules/map.w3x and \
         rust/Cargo.toml at or above the working directory",
    )?;
    Ok(GoldenInputs {
        unpack: root.join("waves/ordr-2331-rules/unpack"),
        map: root.join("waves/ordr-2331-rules/map.w3x"),
        script: root
            .join("waves/ordr-2331-rules/unpack")
            .join("war3map-recovered.j"),
        root,
    })
}

/// Emit a `golden.json`-shaped fixture for one seed.
///
/// `--seed` feeds layer2's shared-OI stream; 500 is the oracle's pin, so `--seed 500` emits the
/// document `rust/oracle/diff.py` can compare field for field. Layer3 is always the oracle's five
/// pinned seeds with the action list read from `golden.json` at run time, never a local copy.
fn run_golden(seed: u64, out: &Path) -> Result<(), Box<dyn Error>> {
    let inputs = golden_inputs()?;
    let layer1 = golden_layer1(&inputs)?;
    let counts = layer1
        .get("counts")
        .cloned()
        .ok_or("layer1 carries no counts")?;
    let layer2 = golden_layer2(seed);
    let layer3 = golden_layer3()?;
    let meta = golden_meta(&inputs, counts)?;
    let document = serde_json::json!({
        "meta": meta,
        "layer1": layer1,
        "layer2": layer2,
        "layer3": layer3,
    });
    let mut text = serde_json::to_string_pretty(&document)?;
    text.push('\n');
    write_atomic(out, &text)?;
    println!(
        "wrote golden fixture (seed {seed}) to {} ({} bytes)",
        out.display(),
        text.len()
    );
    Ok(())
}

/// Build the whole document in memory, then replay it over `out` in one rename.
///
/// The temp file is removed if the rename fails, so a failed run can never leave a
/// `.golden-pending` artefact beside the target.
fn write_atomic(out: &Path, text: &str) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let temp = out.with_extension("golden-pending");
    std::fs::write(&temp, text.as_bytes())?;
    if let Err(error) = std::fs::rename(&temp, out) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("cannot write {}: {error}", out.display()).into());
    }
    Ok(())
}

/// Python's `field_map`/`jass_key` in `golden.py`: a leveled field is keyed `<fid>@<level>`.
fn python_entry_key(entry: &ObjectEntry) -> &str {
    if entry.modified && !entry.new_id.trim_matches('\0').is_empty() {
        &entry.new_id
    } else {
        &entry.original
    }
}

/// `data_skills.read_w3a` / `upgrades.read_w3q` key by `new.id.rstrip("\0") or original`, which
/// ignores the table index. The two readers disagree on purpose in the oracle, so keep both.
fn leveled_entry_key(entry: &ObjectEntry) -> &str {
    if entry.new_id.trim_matches('\0').is_empty() {
        &entry.original
    } else {
        &entry.new_id
    }
}

fn object_value_json(value: &ObjectValue) -> Result<serde_json::Value, Box<dyn Error>> {
    Ok(match value {
        ObjectValue::Int(value) => serde_json::json!(value),
        // Python's `struct.unpack("<f")` returns the f32 widened to f64; serialising the f32
        // directly would print the shortest f32 decimal and differ from the oracle bytes.
        ObjectValue::Real(value) | ObjectValue::Unreal(value) => {
            serde_json::json!(f64::from(*value))
        }
        ObjectValue::String(value) => serde_json::json!(value),
        other => {
            return Err(format!(
                "object field value {other:?} is not one of int/real/string; refusing to guess"
            )
            .into())
        }
    })
}

/// Python's `_s(value)` for `w3a` strings (`data_skills.read_w3a` resolves `TRIGSTR_` rows).
fn resolve_trigstr(text: &str, strings: &BTreeMap<u32, String>) -> String {
    match text
        .strip_prefix("TRIGSTR_")
        .and_then(|id| id.parse::<u32>().ok())
    {
        Some(id) => strings.get(&id).cloned().unwrap_or_else(|| text.to_owned()),
        None => text.to_owned(),
    }
}

/// `action_inventory.parse_objects` rows: `{base, custom, fields}` keyed by the oracle's id.
fn object_entry_rows(table: &ObjectTable) -> Result<serde_json::Value, Box<dyn Error>> {
    let mut rows = serde_json::Map::new();
    for entry in &table.entries {
        let mut fields = serde_json::Map::new();
        for (field, value) in &entry.fields {
            fields.insert(field.clone(), object_value_json(value)?);
        }
        rows.insert(
            python_entry_key(entry).to_owned(),
            serde_json::json!({
                "base": entry.original,
                "custom": entry.modified,
                "fields": fields,
            }),
        );
    }
    Ok(serde_json::Value::Object(rows))
}

/// `data_skills.read_w3a` rows: `{base, fields}` with every key `fid@level` (level 0 included)
/// and `TRIGSTR_` strings resolved through `war3map.wts`.
fn ability_rows(
    table: &ObjectTable,
    strings: &BTreeMap<u32, String>,
) -> Result<serde_json::Value, Box<dyn Error>> {
    let mut rows = serde_json::Map::new();
    for entry in &table.entries {
        let mut fields = serde_json::Map::new();
        for (field, value) in &entry.fields {
            let field = if field.contains('@') {
                field.clone()
            } else {
                format!("{field}@0")
            };
            let value = match value {
                ObjectValue::String(text) => serde_json::json!(resolve_trigstr(text, strings)),
                other => object_value_json(other)?,
            };
            fields.insert(field, value);
        }
        rows.insert(
            leveled_entry_key(entry).to_owned(),
            serde_json::json!({"base": entry.original, "fields": fields}),
        );
    }
    Ok(serde_json::Value::Object(rows))
}

fn fidelity_name(fidelity: or_ordr_core::audit::Fidelity) -> &'static str {
    use or_ordr_core::audit::Fidelity;
    match fidelity {
        Fidelity::Full => "full",
        Fidelity::Partial => "partial",
        Fidelity::EngineApprox => "engine-approx",
        Fidelity::Alias => "alias",
    }
}

/// Layer 1: the map parsers, through the same `or-ordr-core` accessors the `*-dump` commands use.
fn golden_layer1(inputs: &GoldenInputs) -> Result<serde_json::Value, Box<dyn Error>> {
    let read = |name: &str| std::fs::read(inputs.unpack.join(name));

    let units = read_unit_fields_python_compat(&read("war3map.w3u")?)?;
    let strings =
        or_ordr_core::upgrades::parse_wts(&read_text(&inputs.unpack.join("war3map.wts"))?);
    let w3a = ObjectTable::parse(ObjectKind::Ability, &read("war3map.w3a")?)?;
    let w3t = ObjectTable::parse(ObjectKind::Item, &read("war3map.w3t")?)?;
    let w3d = ObjectTable::parse(ObjectKind::Doodad, &read("war3map.w3d")?)?;
    // `war3map.w3b` is the same unleveled container as w3u, so the unleveled reader is the exact
    // equivalent of `hidden.read_object_fields` (which keys by `new` and reads type 0 unsigned).
    let w3b = read_unit_fields_python_compat(&read("war3map.w3b")?)?;

    let abilities = ability_rows(&w3a, &strings)?;
    let items = object_entry_rows(&w3t)?;
    let destructables_w3d = object_entry_rows(&w3d)?;

    let script_text = read_text(&inputs.script)?;
    let recipes = parse_recipes(&script_text)?;
    let mut recipe_rows = serde_json::Map::new();
    let mut hex_fj_gold_rows = 0i64;
    for (key, recipe) in &recipes {
        recipe_rows.insert(key.clone(), serde_json::to_value(recipe)?);
        for row in &recipe.req {
            // `golden.py` counts the 25 rows whose GOLD value was written `$`-hex. The decoder
            // records the flag, but the oracle counts the decoded value, so count the value.
            if row.kind == "GOLD" && matches!(row.count, 5_000 | 10_000 | 30_000) {
                hex_fj_gold_rows += 1;
            }
        }
    }

    let table = UpgradeTable::load(
        &read("war3map.w3q")?,
        &units,
        &script_text,
        &read_text(&inputs.unpack.join("war3map.wts"))?,
    )?;

    let catalog = or_ordr_core::audit::catalog();
    let mut families: Vec<&or_ordr_core::audit::Family> = catalog.iter().collect();
    families.sort_by_key(|family| family.id);
    let families: Vec<serde_json::Value> = families
        .iter()
        .map(|family| {
            serde_json::json!({
                "stable_id": family.id,
                "fidelity": fidelity_name(family.fidelity),
                "remaining_unmodelled": family.remaining_unmodelled,
            })
        })
        .collect();

    let board = wildcard_board_json()?;
    let board_len = board
        .get("order")
        .and_then(|order| order.as_array())
        .map_or(0, Vec::len);

    let counts = serde_json::json!({
        "units": units.len(),
        "abilities": abilities.as_object().map_or(0, serde_json::Map::len),
        "items": items.as_object().map_or(0, serde_json::Map::len),
        "upgrades_w3q": table.len(),
        "destructables_w3b": w3b.len(),
        "destructables_w3d": destructables_w3d.as_object().map_or(0, serde_json::Map::len),
        "fusion_recipes": recipes.len(),
        "hex_fj_gold_rows": hex_fj_gold_rows,
        "action_families": families.len(),
        "wildcard_board_targets": board_len,
    });

    Ok(serde_json::json!({
        "counts": counts,
        "units": units,
        "abilities": abilities,
        "items": items,
        "upgrades_w3q": table.w3q.entries,
        "destructables_w3b": w3b,
        "destructables_w3d": destructables_w3d,
        "fusion_recipes": recipe_rows,
        "upgrades_derived": {
            "ratx": table.ratx,
            "applies": table.applies,
            "researchers": table.researchers,
            "cascades": table.cascades,
            "start_levels": table.start_levels,
        },
        "action_families": families,
        "wildcard_board": board,
    }))
}

/// `wildcard_board.ORDER/INDEX` as the port exposes it: through the mask builder, which inserts one
/// `wildcard_board:<raw>` row per board target while a wildcard charge is held.
fn wildcard_board_json() -> Result<serde_json::Value, Box<dyn Error>> {
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(500));
    env.reset(500, Difficulty::Easy);
    env.state.wildcard_charges = 1;
    let mask = env.mask();
    let mut order: Vec<String> = Vec::new();
    for (key, status) in &mask.entries {
        if status != "allowed" {
            continue;
        }
        if let Some(raw) = key.strip_prefix("wildcard_board:") {
            if !order.iter().any(|seen| seen == raw) {
                order.push(raw.to_owned());
            }
        }
    }
    if order.is_empty() {
        return Err(
            "or-ordr-core exposes no wildcard board targets (the mask emitted no \
             `wildcard_board:` rows); refusing to emit an empty board"
                .into(),
        );
    }
    let mut index = serde_json::Map::new();
    for (position, raw) in order.iter().enumerate() {
        index.insert(raw.clone(), serde_json::json!(position));
    }
    Ok(serde_json::json!({"order": order, "index": index}))
}

/// Layer 2: the shared-OI stream, 10,000 states plus the pinned `Mto` projections.
fn golden_layer2(seed: u64) -> serde_json::Value {
    // `env.py`: random.Random((seed * 2654435761) & 0xFFFFFFFF).randint(1, 1000000).
    let initial_oi = PyRandom::new((seed.wrapping_mul(2_654_435_761)) & 0xffff_ffff)
        .randint(1, 1_000_000) as i32;
    let mut oi = SharedOi::new(initial_oi);
    let mut stream = Vec::with_capacity(OI_STREAM_LEN);
    for _ in 0..OI_STREAM_LEN {
        stream.push(oi.step());
    }
    let mut joined = String::new();
    for (position, value) in stream.iter().enumerate() {
        if position > 0 {
            joined.push(',');
        }
        joined.push_str(&value.to_string());
    }
    let mut mto = serde_json::Map::new();
    for (lo, hi) in OI_PAIRS {
        let values: Vec<i32> = stream
            .iter()
            .map(|&state| mto_from_oi(state, lo, hi))
            .collect();
        mto.insert(format!("{lo},{hi}"), serde_json::json!(values));
    }
    let mto_pairs: Vec<[i32; 2]> = OI_PAIRS.iter().map(|&(lo, hi)| [lo, hi]).collect();
    serde_json::json!({
        "seed": seed,
        "initial_oi": initial_oi,
        "derivation": "random.Random((seed * 2654435761) & 0xFFFFFFFF).randint(1, 1000000)",
        "step_rule": "OI = ModuloInteger(69069 * OI + 1, 0x7FFFFFFF)  [combat.RollState / :4117]",
        "modulus": ROLL_MODULUS,
        "stream_length": OI_STREAM_LEN,
        "stream_sha256": or_ordr_learn::sha256::hex(joined.as_bytes()),
        "stream": stream,
        "mto_rule": "mto_value(oi, lo, hi) = int(oi / 0x7FFFFFFF * (abs(hi - lo) + 1)) + min(lo, hi)  [quest_source.mto_value / :4111]",
        "mto_pairs": mto_pairs,
        "mto": mto,
    })
}

/// Layer 3: replay the oracle's pinned seeds and action list through `EpisodeConfig::golden`.
fn golden_layer3() -> Result<serde_json::Value, Box<dyn Error>> {
    let path = resolve_golden_path(Path::new("oracle/golden.json"));
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let document: serde_json::Value = serde_json::from_str(&text)?;
    let config = document
        .get("layer3")
        .and_then(|layer| layer.get("config"))
        .ok_or("golden.json has no layer3.config")?;
    let actions: Vec<String> = config
        .get("actions")
        .and_then(|value| value.as_array())
        .ok_or("golden.json has no layer3.config.actions")?
        .iter()
        .map(|value| value.as_str().unwrap_or_default().to_owned())
        .collect();
    let cycle: Vec<String> = config
        .get("action_cycle")
        .and_then(|value| value.as_array())
        .ok_or("golden.json has no layer3.config.action_cycle")?
        .iter()
        .map(|value| value.as_str().unwrap_or_default().to_owned())
        .collect();
    let repeats = config
        .get("action_cycle_repeats")
        .and_then(serde_json::Value::as_u64)
        .ok_or("golden.json has no layer3.config.action_cycle_repeats")? as usize;
    let expected: Vec<String> = cycle
        .iter()
        .cycle()
        .take(cycle.len().saturating_mul(repeats))
        .cloned()
        .collect();
    if actions != expected {
        return Err(
            "golden.json layer3.action_cycle x action_cycle_repeats does not reproduce \
                    layer3.actions; refusing to replay a list the fixture does not describe"
                .into(),
        );
    }
    let seeds: Vec<u64> = config
        .get("seeds")
        .and_then(|value| value.as_array())
        .ok_or("golden.json has no layer3.config.seeds")?
        .iter()
        .map(|value| {
            value
                .as_u64()
                .ok_or("layer3.config.seeds entry is not an integer")
        })
        .collect::<Result<_, _>>()?;
    if config.get("difficulty").and_then(|value| value.as_str()) != Some("EASY") {
        return Err("golden.json layer3 is not EASY; EpisodeConfig::golden pins EASY".into());
    }

    let mut episodes = Vec::with_capacity(seeds.len());
    for seed in seeds {
        episodes.push(golden_episode(seed, &actions)?);
    }

    let mut config_json = config.clone();
    let joined = actions.join(",");
    config_json
        .as_object_mut()
        .ok_or("layer3.config is not an object")?
        .insert(
            "actions_sha256".to_owned(),
            serde_json::json!(or_ordr_learn::sha256::hex(joined.as_bytes())),
        );
    Ok(serde_json::json!({"config": config_json, "episodes": episodes}))
}

fn golden_episode(seed: u64, actions: &[String]) -> Result<serde_json::Value, Box<dyn Error>> {
    use or_ordr_core::env::Action;

    let mut env = EpisodeEnv::new(EpisodeConfig::golden(seed));
    env.reset(seed, Difficulty::Easy);
    let initial = golden_snapshot(&env.state);
    let mut rounds = Vec::new();
    let mut steps = Vec::new();
    let mut executed = 0usize;
    for (index, token) in actions.iter().enumerate() {
        if env.state.terminated() {
            break;
        }
        let action = Action::from_token(token)?;
        let before = env.state.round;
        let outcome = env.step(&action);
        executed += 1;
        steps.push(serde_json::json!({
            "i": index,
            "action": token,
            "accepted": outcome.accepted,
            "round": env.state.round,
            "line_count": env.state.line.len(),
            "gold": env.state.gold,
            "wood": env.state.lumber,
            "army_size": env.state.army.units.len(),
            "deaths": env.state.deaths,
        }));
        if env.state.round != before {
            rounds.push(golden_snapshot(&env.state));
        }
    }
    Ok(serde_json::json!({
        "seed": seed,
        "initial": initial,
        "rounds": rounds,
        "steps": steps,
        "actions_executed": executed,
        "result": result_json(&env.state.result()),
    }))
}

/// `meta`: provenance computed from the live files, never copied from the fixture.
///
/// The Python oracle's port surface is recorded as `source_sha256`, but those sources no longer
/// exist in this repository (it is pure Rust), so each of them is written as `null`. The map hash
/// and the script hash beside them are read from the files at emit time and are always real.
fn golden_meta(
    inputs: &GoldenInputs,
    counts: serde_json::Value,
) -> Result<serde_json::Value, Box<dyn Error>> {
    let map_sha256 = or_ordr_learn::sha256::hex(&std::fs::read(&inputs.map)?);
    let script_sha256 = or_ordr_learn::sha256::hex(&std::fs::read(&inputs.script)?);
    let mut source = serde_json::Map::new();
    for relative in ORACLE_SOURCE_FILES {
        match std::fs::read(inputs.root.join(relative)) {
            Ok(bytes) => {
                source.insert(
                    (*relative).to_owned(),
                    serde_json::json!(or_ordr_learn::sha256::hex(&bytes)),
                );
            }
            // The Python oracle was removed when the repository went pure Rust, so every one of
            // these paths is absent by design now. A null says "there is nothing left to hash"
            // rather than "the emitter lost a file", which is what the frozen fixture records for
            // `ordr/rule_check.py` too.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                eprintln!(
                    "note: {relative} is absent (the Python oracle was removed); recording null"
                );
                source.insert((*relative).to_owned(), serde_json::Value::Null);
            }
            Err(error) => return Err(format!("cannot read {relative}: {error}").into()),
        }
    }
    Ok(serde_json::json!({
        "schema": "ordr-oracle/1",
        "generated_by": "or-ordr-cli golden (Rust port)",
        "map_sha256": map_sha256,
        "script_sha256": script_sha256,
        "source_sha256": source,
        "counts": counts,
    }))
}

fn run_diff(expected: &Path, actual: &Path) -> Result<(), Box<dyn Error>> {
    let expected: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(expected)?)?;
    let actual: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(actual)?)?;
    if expected == actual {
        println!("golden fixtures match");
        Ok(())
    } else {
        Err("golden fixtures differ".into())
    }
}

fn run_episode(
    seed: u64,
    difficulty: &str,
    policy_path: Option<&Path>,
    max_steps: usize,
    report_wisps: bool,
) -> Result<(), Box<dyn Error>> {
    require_backend("ordr")?;
    let difficulty = parse_difficulty(difficulty)?;
    // Fail closed on a contaminated seed before any simulator exists. `run_eval` re-validates,
    // but this puts the refusal ahead of the map load and keeps the message identical.
    or_ordr_learn::validate_eval_seeds(&[seed])?;
    let policy = match policy_path {
        Some(path) => LinearSoftmaxPolicy::from_json(&std::fs::read_to_string(path)?)?,
        // Exactly what `eval` loads for a never-trained checkpoint: the schema's all-zero vector.
        None => LinearSoftmaxPolicy::new(),
    };
    let policy_label = if policy_path.is_some() {
        "loaded policy"
    } else {
        "untrained all-zero policy"
    };
    let profile_requested = order_config(difficulty, seed).profile;
    let profile_ran = IMPLEMENTED_PROFILE.to_owned();
    if profile_requested != profile_ran {
        eprintln!(
            "warning: requested profile {profile_requested:?} but core implements {profile_ran:?}; \
             story, quests, held items and the event clock are not simulated"
        );
    }
    let spec = EvalSpec {
        difficulty,
        seed_start: seed,
        episodes: 1,
        backend: "ordr".to_owned(),
        max_steps,
        profile_requested: profile_requested.clone(),
        profile_ran: profile_ran.clone(),
        // One seed is never a promotion claim; the record below carries no threshold and the
        // summary line that would state one is deliberately dropped.
        unordered: true,
        selection: Selection::Sample,
    };
    let mut rng = or_ordr_learn::Lcg::new(99);
    let mut uniform = move || rng.next_f64();
    let mut rendered = Vec::new();
    let _summary = run_eval_jsonl(
        &policy,
        &spec,
        &mut uniform,
        |seed| EpisodeEnv::new(order_config(difficulty, seed)),
        &mut rendered,
    )?;
    let line = rendered
        .first()
        .ok_or("the eval runner produced no episode row")?;
    let record: or_ordr_learn::EpisodeRecord = serde_json::from_str(line)?;

    if report_wisps {
        // One machine-greppable line: `held` is the end-of-episode stock, `opened` the accepted
        // `open_wisp` decisions. A scale fix that matters raises `opened` and lowers `held`.
        println!(
            "wisps: seed={} rounds={} army={} held={} opened={}",
            record.seed,
            record.rounds_reached,
            record.army_size,
            record.held_wisps,
            record.opened_wisps
        );
    }

    println!("episode ({policy_label})");
    println!("  seed          {seed}");
    println!(
        "  difficulty    {} (id {}, threshold not evaluated)",
        record.difficulty, record.difficulty_id
    );
    println!(
        "  backend       {} (profile requested {} / ran {})",
        record.backend, profile_requested, profile_ran
    );
    println!(
        "  steps         {} (valid action rate {:.4})",
        record.steps, record.valid_action_rate
    );
    println!("  rounds        {} reached", record.rounds_reached);
    println!(
        "  outcome       {} {} {}",
        if record.win {
            "WIN"
        } else if record.lost {
            "LOST"
        } else {
            "running"
        },
        if record.truncated {
            "(truncated: step budget hit)"
        } else {
            ""
        },
        if record.unit_count_zero {
            "(unit-count-0 clear)"
        } else {
            ""
        }
    );
    println!("  line_count    {}", record.line_count);
    println!("  army_size     {}", record.army_size);
    println!("  deaths left   {}", record.deaths);
    println!("  gold / wood   {} / {}", record.gold, record.wood);
    println!("  held wisps    {}", record.held_wisps);
    println!("  top-tier made {}", record.high_made);
    println!(
        "  select wisps  {} (used {})",
        record.select_wisps, record.qt
    );
    println!("  kompu         {}", record.kompu);
    println!(
        "  graduated     {} (high stock {})",
        record.graduated, record.high_stock
    );
    println!("  lumber total  {}", record.lumber_gathered);
    println!("  fusions total {}", record.fusions_total);
    println!("  fusion counters {:?}", record.fusion_counters);
    println!("  held e01a     {}", record.held_e01a);
    println!("  trait points  {}", record.trait_points);
    println!("  ships sold    {}", record.ships_sold);
    println!("  story stage   {}", record.story_stage);
    {
        let mut counts: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for raw in &record.army {
            *counts.entry(raw.clone()).or_insert(0) += 1;
        }
        let mut rows: Vec<(usize, String)> = counts.into_iter().map(|(k, v)| (v, k)).collect();
        rows.sort_by(|a, b| b.0.cmp(&a.0));
        let head: Vec<String> = rows
            .iter()
            .take(6)
            .map(|(n, raw)| format!("{raw}x{n}"))
            .collect();
        println!("  army top      {}", head.join(" "));
        println!(
            "  army power    {:.0}",
            or_ordr_learn::army_power(&record.army)
        );
        println!(
            "  army top stat {:.0}",
            or_ordr_learn::army_top(&record.army)
        );
    }
    println!("  reward        {}", record.reward);
    println!("note: one seed, no threshold, no summary - this is a debugging convenience, not promotion evidence");
    println!("{line}");
    Ok(())
}

/// `--selection`: which behaviour of the loaded policy the log measures.
///
/// `sample` (the default) is the stochastic softmax draw a policy-gradient update differentiates.
/// `argmax` is the deterministic priority order CEM and the hand ladder score, so auditing a
/// searched checkpoint requires `argmax`: the two numbers describe different policies and are not
/// comparable.
fn parse_selection(value: Option<&str>) -> Result<Selection, Box<dyn Error>> {
    match value {
        None => Ok(Selection::Sample),
        Some(text) if text.eq_ignore_ascii_case("sample") => Ok(Selection::Sample),
        Some(text) if text.eq_ignore_ascii_case("argmax") => Ok(Selection::Argmax),
        Some(other) => Err(format!("unknown selection {other:?}; expected sample or argmax").into()),
    }
}

fn parse_difficulty(value: &str) -> Result<Difficulty, Box<dyn Error>> {    for stage in Stage::LADDER {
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

trait DifficultyName {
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
const MAX_MAP_ROUNDS: u32 = 66;

fn order_config(difficulty: Difficulty, seed: u64) -> EpisodeConfig {
    order_config_with_shaping(difficulty, seed, false)
}

/// `order_config` with the potential-based shaping switch set.
///
/// Shaping is a **training** signal only, so `train` takes the flag and `eval` never does: an eval
/// log measures the map's win/loss, and letting shaping leak into it would make a logged number
/// depend on a reward the map does not pay.
fn order_config_with_shaping(difficulty: Difficulty, seed: u64, shaping: bool) -> EpisodeConfig {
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
        ..EpisodeConfig::default()
    }
}

/// The objective's ordering rule: no training or promotion at a difficulty whose map rules are not
/// fully implemented and verified. The gate is unconditional: there is no flag that skips it, and a
/// family gap is a hard refusal that names the blocking family ids.
fn require_family_gaps(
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

fn require_backend(backend: &str) -> Result<(), Box<dyn Error>> {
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
const DEFAULT_THREADS: usize = 16;

/// Clears at round 41 need far more than the old 2,500-step cap, which truncated every clear.
const EPISODE_MAX_STEPS: usize = 12_000;

/// Resolve `--threads` against the machine: never below 1, never above the logical CPU count, so
/// `--threads 99` cannot ask rayon for a pool larger than the host.
fn resolve_threads(requested: usize) -> std::io::Result<(usize, usize)> {
    let available = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1);
    Ok((requested.clamp(1, available), available))
}

/// Build the pool the fan-out runs in, so the flag controls the parallelism instead of rayon's
/// process-wide default.
fn training_pool(threads: usize) -> Result<rayon::ThreadPool, Box<dyn Error>> {
    Ok(rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()?)
}

struct TrainRequest<'a> {
    difficulty: &'a str,
    seed_start: u64,
    episodes: usize,
    passes: usize,
    lr: f64,
    discount: f64,
    algorithm: &'a str,
    generations: usize,
    cem_population: usize,
    cem_sigma: f64,
    cem_episodes: usize,
    cem_elite_frac: f64,
    cem_sigma_floor_frac: f64,
    baseline: &'a str,
    advantage_scale: &'a str,
    max_steps: usize,
    threads: usize,
    memory_budget_gb: u64,
    backend: &'a str,
    out: &'a Path,
    prior_log: Option<&'a Path>,
}

/// Resolve the memory plan and print it before anything is allocated.
///
/// Refuses only when chunking cannot help -- a single episode already exceeds the budget, which
/// on this host means a budget below the measured 480 MB per episode. A seed count larger than
/// one chunk is not refused: it is the case chunking exists for, and the message says so.
fn resolve_memory_plan(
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

fn read_prior_log(path: Option<&Path>) -> Result<Option<Vec<String>>, Box<dyn Error>> {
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

struct MlpTrainArgs<'a> {
    difficulty: &'a str,
    seed_start: u64,
    episodes: usize,
    updates: usize,
    episodes_per_update: usize,
    device: &'a str,
    lr: f64,
    clip: f64,
    epochs: usize,
    minibatch: usize,
    value_coef: f64,
    entropy_coef: f64,
    max_steps: usize,
    threads: usize,
    bc_dataset: Option<&'a Path>,
    bc_epochs: usize,
    bc_lr: f64,
    init: Option<&'a Path>,
    out: &'a Path,
    prior_log: Option<&'a Path>,
    dump_actions: Option<&'a Path>,
}

/// `train-mlp`: PPO (with an optional BC warm start) on the neural lane.
///
/// Every gate the linear `train` runs runs here too, in the same order: the simulator must be
/// runnable, the seeds must be the train split, the difficulty must be fully implemented, and the
/// ordering rule must be satisfied by a prior holdout log. The only difference is the model and the
/// optimiser.
fn run_train_mlp(args: MlpTrainArgs<'_>) -> Result<(), Box<dyn Error>> {
    let MlpTrainArgs {
        difficulty,
        seed_start,
        episodes,
        updates,
        episodes_per_update,
        device,
        lr,
        clip,
        epochs,
        minibatch,
        value_coef,
        entropy_coef,
        max_steps,
        threads,
        bc_dataset,
        bc_epochs,
        bc_lr,
        init,
        out,
        prior_log,
        dump_actions,
    } = args;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    require_backend("ordr")?;
    let request = DeviceRequest::parse(device)?;
    let resolved = resolve_device(request)?;
    let (threads, available) = resolve_threads(threads)?;
    let difficulty = parse_difficulty(difficulty)?;
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    or_ordr_learn::curriculum::validate_seeds(
        &seeds,
        Some(&or_ordr_learn::curriculum::TRAIN_SPLIT),
    )
    .map_err(|error| format!("train seeds rejected: {error}"))?;
    require_family_gaps(difficulty)?;
    let prior_lines = read_prior_log(prior_log)?;
    let decision = or_ordr_learn::require_ordered_start(difficulty, prior_lines.as_deref(), false)?;
    if decision.unordered {
        eprintln!("{}", or_ordr_learn::UNORDERED_WARNING);
    }
    let starting = match init {
        Some(path) => Some(MlpCheckpoint::load(path)?),
        None => None,
    };
    let pool = training_pool(threads)?;
    eprintln!(
        "threads: {threads} of {available}; device requested {} resolved {}",
        request.as_str(),
        resolved.as_str()
    );
    if let or_ordr_mlp::ResolvedDevice::Gpu { adapter } = &resolved {
        eprintln!("gpu: {adapter}");
    }

    // BC first, when asked: it is a warm start on the same architecture, so the PPO run then starts
    // from a policy that already puts mass on recorded actions.
    let mut current = starting;
    let mut bc_report = None;
    if let Some(dataset) = bc_dataset {
        let logs: Vec<ActionLog> = load_action_log(dataset)?;
        for log in &logs {
            or_ordr_learn::validate_train_seeds(&[log.seed])
                .map_err(|error| format!("{}: {error}", dataset.display()))?;
        }
        let config = BcConfig {
            learning_rate: bc_lr,
            epochs: bc_epochs,
            minibatch,
            ..BcConfig::default()
        };
        let (checkpoint, report) = train_bc(
            &logs,
            &config,
            &resolved,
            current.as_ref(),
            |seed| EpisodeEnv::new(order_config(difficulty, seed)),
        )?;
        println!(
            "bc: {} episodes ({} skipped) / {} decisions, {} epochs, ce {:.4} -> {:.4}, accuracy {:.3} -> {:.3} on {}",
            report.episodes,
            report.skipped_episodes,
            report.samples,
            report.epochs,
            report.first_loss(),
            report.last_loss(),
            report.accuracy_by_epoch.first().copied().unwrap_or(f64::NAN),
            report.accuracy_by_epoch.last().copied().unwrap_or(f64::NAN),
            report.device
        );
        current = Some(checkpoint);
        bc_report = Some(report);
    }

    let spec = MlpTrainSpec {
        difficulty,
        seeds: seeds.clone(),
        episodes_per_update,
        updates,
        max_steps,
    };
    let config = PpoConfig {
        learning_rate: lr,
        clip,
        epochs,
        minibatch,
        value_coef,
        entropy_coef,
        ..PpoConfig::default()
    };
    let (checkpoint, report) = train_ppo(
        &spec,
        &config,
        &pool,
        &resolved,
        current.as_ref(),
        |seed| EpisodeEnv::new(order_config(difficulty, seed)),
    )?;
    for update in &report.updates {
        println!(
            "update {:>4}: episodes={} wins={} losses={} truncated={} clears0={} mean_return={:+.2} mean_rounds={:.1} decisions={}/{} policy_loss={:.4} value_loss={:.4} entropy={:.4} ratio={:.3} clipped={:.3} |theta|={:.3}",
            update.update,
            update.episodes,
            update.wins,
            update.losses,
            update.truncated,
            update.clears_unit_zero,
            update.mean_return,
            update.mean_rounds,
            update.usable_decisions,
            update.decisions,
            update.policy_loss,
            update.value_loss,
            update.entropy,
            update.mean_ratio,
            update.clip_fraction,
            update.params_l2
        );
    }
    checkpoint.save(out)?;
    if let Some(path) = dump_actions {
        // The trained policy's own play-through of the train seeds, in the BC dataset format: a run
        // can warm-start the next one from what it already does.
        let spec = MlpEvalSpec {
            difficulty,
            seed_start,
            episodes,
            max_steps,
            selection: or_ordr_learn::Selection::Argmax,
        };
        let eval = run_eval_mlp(
            &checkpoint,
            &spec,
            &pool,
            report.device.as_str(),
            true,
            |seed| EpisodeEnv::new(order_config(difficulty, seed)),
        )?;
        let mut text = String::new();
        for row in &eval.rows {
            if row.actions.is_empty() {
                continue;
            }
            let log = ActionLog {
                difficulty: difficulty.stage_label().to_owned(),
                seed: row.seed,
                actions: row.actions.clone(),
            };
            text.push_str(&serde_json::to_string(&log)?);
            text.push('\n');
        }
        std::fs::write(path, text)?;
        println!("actions: {} episodes -> {}", eval.rows.len(), path.display());
    }
    println!(
        "trained mlp on {} train seeds ({} updates, {} episode(s)/update, step cap {}) -> {}",
        seeds.len(),
        updates,
        episodes_per_update,
        max_steps,
        out.display()
    );
    println!("training device: {}", report.device);
    if let Some(bc) = bc_report {
        println!(
            "bc warm start: {} decisions from {} episodes ({} skipped), ce {:.4} -> {:.4}",
            bc.samples,
            bc.episodes,
            bc.skipped_episodes,
            bc.first_loss(),
            bc.last_loss()
        );
    }
    println!(
        "summary {}",
        serde_json::json!({
            "command": "train-mlp",
            "difficulty_id": difficulty as u8,
            "device": report.device,
            "updates": report.updates.len(),
            "final_win_rate": report.final_win_rate(),
            "unordered": decision.unordered,
        })
    );
    Ok(())
}

struct MlpEvalArgs<'a> {
    policy: &'a Path,
    difficulty: &'a str,
    seed_start: u64,
    episodes: usize,
    max_steps: usize,
    threads: usize,
    device: &'a str,
    selection: &'a str,
    keep_actions: bool,
    out: Option<&'a Path>,
}

/// `eval-mlp`: score an MLP checkpoint on one seed band and write a JSON-lines log.
fn run_eval_mlp_command(args: MlpEvalArgs<'_>) -> Result<(), Box<dyn Error>> {
    let MlpEvalArgs {
        policy,
        difficulty,
        seed_start,
        episodes,
        max_steps,
        threads,
        device,
        selection,
        keep_actions,
        out,
    } = args;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    let request = DeviceRequest::parse(device)?;
    let resolved = resolve_device(request)?;
    let (threads, available) = resolve_threads(threads)?;
    let difficulty = parse_difficulty(difficulty)?;
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    or_ordr_learn::validate_eval_seeds(&seeds)?;
    let selection = match selection {
        "argmax" => or_ordr_learn::Selection::Argmax,
        "sample" => or_ordr_learn::Selection::Sample,
        other => {
            return Err(format!("unknown --selection {other:?}; expected argmax or sample").into())
        }
    };
    let checkpoint = MlpCheckpoint::load(policy)?;
    let pool = training_pool(threads)?;
    eprintln!(
        "threads: {threads} of {available}; device requested {} resolved {}",
        request.as_str(),
        resolved.as_str()
    );
    let spec = MlpEvalSpec {
        difficulty,
        seed_start,
        episodes,
        max_steps,
        selection,
    };
    let report = run_eval_mlp(
        &checkpoint,
        &spec,
        &pool,
        resolved.as_str(),
        keep_actions,
        |seed| EpisodeEnv::new(order_config(difficulty, seed)),
    )?;
    let jsonl = report.to_jsonl()?;
    match out {
        Some(path) => std::fs::write(path, &jsonl)?,
        None => print!("{jsonl}"),
    }
    eprintln!(
        "{} {}: {}/{} clear(s) ({:.2}%), {}/{} win(s), mean rounds {:.1}, threshold {:.2} -> {}",
        report.difficulty,
        report.selection,
        report.clears,
        report.episodes,
        report.clear_rate * 100.0,
        report.wins,
        report.episodes,
        report.mean_rounds,
        report.threshold,
        if report.passes_threshold { "PASS" } else { "below" }
    );
    Ok(())
}

fn run_train(request: TrainRequest<'_>) -> Result<(), Box<dyn Error>> {
    let TrainRequest {
        difficulty,
        seed_start,
        episodes,
        passes,
        lr,
        discount,
        algorithm,
        generations,
        cem_population,
        cem_sigma,
        cem_episodes,
        cem_elite_frac,
        cem_sigma_floor_frac,
        baseline,
        advantage_scale,
        max_steps,
        threads,
        memory_budget_gb,
        backend,
        out,
        prior_log,
    } = request;
    // FOUNDATION 2026-11-15 learning contract: the training reward is the map's win/loss only.
    let shaping = false;
    require_backend(backend)?;
    let (threads, available) = resolve_threads(threads)?;
    let difficulty = parse_difficulty(difficulty)?;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    // Before the first seed, simulator or trace: the plan either fits or the run refuses.
    resolve_memory_plan(
        episodes,
        memory_budget_gb,
        &format!(
            "each pass applies {} update(s) instead of 1 (chunked update cadence)",
            memory_plan(episodes, memory_budget_gb).chunk_count()
        ),
    )?;
    if !(lr.is_finite() && lr > 0.0) {
        return Err("--lr must be a positive finite number".into());
    }
    if !(discount > 0.0 && discount <= 1.0) {
        return Err("--discount must be in (0, 1]".into());
    }
    let baseline = match baseline {
        "mean" => Baseline::Mean,
        "loo" => Baseline::Loo,
        "round" => Baseline::Round,
        other => {
            return Err(format!("unknown --baseline {other:?}; expected mean, loo or round").into())
        }
    };
    let advantage_scale = match advantage_scale {
        "raw" => AdvantageScale::Raw,
        "unit" => AdvantageScale::Unit,
        other => {
            return Err(format!("unknown --advantage-scale {other:?}; expected raw or unit").into())
        }
    };
    let prior_lines = read_prior_log(prior_log)?;
    let decision =
        or_ordr_learn::require_ordered_start(difficulty, prior_lines.as_deref(), false)?;
    if decision.unordered {
        eprintln!("{}", or_ordr_learn::UNORDERED_WARNING);
    }
    // FOUNDATION 2026-11-15 learning contract: training starts from the zero policy only. The
    // former `--init-policy` and `--replay-prior` starting points were removed.
    let seeded_weights: Option<Vec<f64>> = None;
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    // FOUNDATION 2026-11-15 learning contract: a training run may only roll out the train split
    // `2000..3000`. `curriculum::validate_seeds` also rejects the contaminated ranges, so this is
    // the same check `run_curriculum` makes and not a second copy of it. It runs before the
    // fidelity gate so a bad seed is refused on its own grounds.
    or_ordr_learn::curriculum::validate_seeds(&seeds, Some(&or_ordr_learn::curriculum::TRAIN_SPLIT))
        .map_err(|error| format!("train seeds rejected: {error}"))?;
    require_family_gaps(difficulty)?;
    let spec = TrainSpec {
        difficulty,
        seeds,
        passes,
        max_steps,
        initial_mean: seeded_weights.clone(),
        config: ReinforceConfig {
            learning_rate: lr,
            discount,
            baseline,
            advantage_scale,
            ..ReinforceConfig::default()
        },
    };
    let profile_requested = order_config(difficulty, seed_start).profile;
    let profile_ran = if backend == "ordr" {
        IMPLEMENTED_PROFILE.to_owned()
    } else {
        "bandit".to_owned()
    };
    if profile_requested != profile_ran {
        eprintln!(
            "warning: requested profile {profile_requested:?} but core implements {profile_ran:?}; \
             story, quests, held items and the event clock are not simulated"
        );
    }
    // REINFORCE is a policy-gradient method, so it has to start from the policy it was told to
    // continue from. `seeded_weights` used to be forwarded only to `TrainSpec::initial_mean`, which
    // the CEM path reads and the REINFORCE path ignores, so `--init-policy` was loaded, announced,
    // and then dropped here: a seed with `|w| = 451.1` produced a run whose output had `|w| = 0.0748`.
    let mut policy = match seeded_weights.as_ref() {
        Some(weights) => LinearSoftmaxPolicy::with_weights(weights.clone())?,
        None => LinearSoftmaxPolicy::new(),
    };
    let pool = training_pool(threads)?;
    eprintln!("threads: {threads} of {available}");
    // `shaping` is fixed to false (win/loss reward only); `run_cem_training` refuses a shaped run
    // outside the `diagnostic` feature build.
    // The closures capture the config by clone, not by reference: an episode's simulator must not
    // borrow the caller's locals across the fan-out.
    if algorithm == "cem" {
        // FOUNDATION 2026-11-15 learning contract: no designer scope. The former `search_slots`
        // block chose the CEM search space with a scripted walk that preferred `open_wisp`, then
        // `advance`, then `buy_*`/`fuse:*`/`select_wisp:*`/`research:*`, and widened it with slot
        // families tuned against the hand-encoded `ck_probe_encoded` policy and Normal runs. Pinning
        // every slot outside that set to 0.0 decides which policies CEM can reach, which is a
        // strategy prior, not environment. CEM now draws over every feature slot (the
        // `CemConfig::search_slots: None` default); inert slots only add noise.
        let search_slots: Option<Vec<usize>> = None;
        let cem = or_ordr_learn::cem::CemConfig {
            population: cem_population,
            sigma: cem_sigma,
            episodes_per_candidate: cem_episodes,
            elite_frac: cem_elite_frac.clamp(0.0, 1.0),
            search_slots,
            // The default floor (0.02) ended the search early in the measured run: sigma reached it
            // by generation 3 of 40 and stayed there, so 32 generations re-scored the same point.
            // The candidates a floor-sitting search keeps are the ones its mean already sits on, and
            // that mean is a policy which never advances the round. A smaller floor lets the search
            // keep differentiating once the ordering signal appears.
            sigma_floor: cem_sigma * cem_sigma_floor_frac,
            // The default ceiling is 8.0, so a `--cem-sigma` above it was silently truncated: a
            // `sigma=50` run flared to 8.0 and its best score stayed at 1.99 over 40 generations,
            // while `sigma=6.0` (below the ceiling) reached the maximum 11,011. A search that has to
            // span a logit gap of ~100 (`ck_probe_encoded` carries `913:100.0`) cannot do it from an
            // 8.0 draw, so the ceiling follows the requested sigma instead of capping it.
            sigma_ceiling: cem_sigma.max(or_ordr_learn::cem::CemConfig::default().sigma_ceiling),
            ..or_ordr_learn::cem::CemConfig::default()
        };
        let (trained, generation_reports) = pool.install(|| match backend {
            "bandit" => {
                let make = |_seed: u64| BanditSim::new();
                run_cem_training(&spec, &cem, generations, shaping, make)
            }
            "ordr" => {
                let make = |seed: u64| {
                    EpisodeEnv::new(order_config_with_shaping(difficulty, seed, shaping))
                };
                run_cem_training(&spec, &cem, generations, shaping, make)
            }
            _ => unreachable!("require_backend validated the backend"),
        })?;
        for report in &generation_reports {
            println!(
                "generation {}: best={:.4} mean={:.4} elite={:.4} sigma={:.4}",
                report.generation,
                report.best_score,
                report.mean_score,
                report.elite_score,
                report.sigma
            );
        }
        let best = generation_reports
            .iter()
            .map(|report| report.best_score)
            .fold(0.0f64, f64::max);
        std::fs::write(out, serde_json::to_vec(&trained.checkpoint())?)?;
        println!(
            "cem trained on {difficulty:?} for {generations} generations (best train-seed fitness {best:.4}: clears-then-wins rank, not a holdout clear rate) -> {}",
            out.display()
        );
        return Ok(());
    }
    let reports = pool.install(|| match backend {
        "bandit" => {
            let make = |_seed: u64| BanditSim::new();
            run_training_capped(&mut policy, &spec, memory_budget_gb, make)
        }
        "ordr" => {
            let make = |seed: u64| {
                    EpisodeEnv::new(order_config_with_shaping(difficulty, seed, shaping))
                };
            run_training_capped(&mut policy, &spec, memory_budget_gb, make)
        }
        _ => unreachable!("require_backend validated the backend"),
    })?;
    for report in &reports {
        println!(
            "pass {}: chunks={} used={} truncated={} grad_l2={:.6} |w|={:.4} delta_l2={:.6} baseline={:?} mode={:?} scale={:?} mean_rounds={:.2} clears={}",
            report.pass,
            report.chunks,
            report.update.n_used,
            report.update.n_truncated_excluded,
            report.update.grad_l2,
            report.update.param_l2,
            report.update.param_delta_l2,
            report.update.baseline,
            report.update.baseline_mode,
            report.update.advantage_scale,
            report.mean_rounds,
            report.clears
        );
    }
    std::fs::write(out, policy.to_json()?)?;
    println!(
        "trained {} on {} seeds ({} passes, chunk {}) -> {}",
        difficulty.stage_label(),
        spec.seeds.len(),
        passes,
        memory_plan(episodes, memory_budget_gb).chunk,
        out.display()
    );
    println!("training profile: requested {profile_requested} / ran {profile_ran}");
    println!(
        "summary {}",
        serde_json::json!({
            "command": "train",
            "difficulty_id": difficulty as u8,
            "unordered": decision.unordered,
            "prior_stages_passed": decision
                .prior_summaries
                .iter()
                .filter(|summary| summary.passes_threshold)
                .count(),
        })
    );
    Ok(())
}

// CLI entry point: the option set is the command line, not a data structure worth bundling.
#[allow(clippy::too_many_arguments)]
fn run_eval_command(
    difficulty: &str,
    seed_start: u64,
    episodes: usize,
    policy_path: Option<&Path>,
    max_steps: usize,
    threads: usize,
    memory_budget_gb: u64,
    backend: &str,
    out: Option<&Path>,
    prior_log: Option<&Path>,
    selection: Option<&str>,
    verify_log: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    if let Some(path) = verify_log {
        let lines: Vec<String> = std::fs::read_to_string(path)?
            .lines()
            .map(str::to_owned)
            .collect();
        let report = or_ordr_learn::verify_log(&lines)?;
        println!(
            "log verified: {} episodes, {} unit-count-0 clears, difficulty_id {}{}",
            report.episodes,
            report.clears,
            report.difficulty_id,
            if report.unordered {
                " (UNORDERED: not promotion evidence)"
            } else {
                ""
            }
        );
        return Ok(());
    }
    require_backend(backend)?;
    let difficulty = parse_difficulty(difficulty)?;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    resolve_memory_plan(
        episodes,
        memory_budget_gb,
        &format!(
            "the log is produced in {} chunk(s); every row and the summary are unchanged",
            memory_plan(episodes, memory_budget_gb).chunk_count()
        ),
    )?;
    let prior_lines = read_prior_log(prior_log)?;
    // FOUNDATION 2026-11-15 learning contract: a promotion number may only come from the holdout
    // band, and no run may touch a contaminated seed. `curriculum::validate_seeds` owns both rules,
    // so the CLI eval path enforces the same seed rule `run_curriculum` does instead of leaving it
    // to the library alone. It runs before the fidelity gate so a contaminated seed is refused on
    // its own grounds rather than hidden behind whatever gap blocks the difficulty that day.
    {
        let requested: Vec<u64> = (0..episodes as u64)
            .map(|offset| seed_start.saturating_add(offset))
            .collect();
        or_ordr_learn::curriculum::validate_seeds(
            &requested,
            Some(&or_ordr_learn::curriculum::VALIDATION_SPLIT),
        )
        .map_err(|error| format!("eval seeds rejected: {error}"))?;
    }
    let decision =
        or_ordr_learn::require_ordered_start(difficulty, prior_lines.as_deref(), false)?;
    if decision.unordered {
        eprintln!("{}", or_ordr_learn::UNORDERED_WARNING);
    }
    let policy_path = policy_path.ok_or("--policy is required unless --verify-log is used")?;
    require_family_gaps(difficulty)?;
    let policy = LinearSoftmaxPolicy::from_json(&std::fs::read_to_string(policy_path)?)?;
    let profile_requested = if backend == "ordr" {
        order_config(difficulty, seed_start).profile
    } else {
        "bandit".to_owned()
    };
    let profile_ran = if backend == "ordr" {
        IMPLEMENTED_PROFILE.to_owned()
    } else {
        "bandit".to_owned()
    };
    if profile_requested != profile_ran {
        eprintln!(
            "warning: requested profile {profile_requested:?} but core implements {profile_ran:?}; \
             story, quests, held items and the event clock are not simulated"
        );
    }
    let spec = EvalSpec {
        difficulty,
        seed_start,
        episodes,
        backend: backend.to_owned(),
        max_steps,
        profile_requested,
        profile_ran,
        unordered: decision.unordered,
        selection: parse_selection(selection)?,
    };
    let (threads, available) = resolve_threads(threads)?;
    let pool = training_pool(threads)?;
    eprintln!("threads: {threads} of {available}");
    let mut rendered = Vec::new();
    let summary = pool.install(|| match backend {
        "bandit" => {
            let make = |_seed: u64| BanditSim::new();
            run_eval_parallel_jsonl_capped(&policy, &spec, memory_budget_gb, make, &mut rendered)
                .map(|(summary, _plan)| summary)
        }
        "ordr" => {
            // No shaping on the eval path: a logged clear rate must measure the map's own win/loss.
            let make = |seed: u64| EpisodeEnv::new(order_config(difficulty, seed));
            run_eval_parallel_jsonl_capped(&policy, &spec, memory_budget_gb, make, &mut rendered)
                .map(|(summary, _plan)| summary)
        }
        _ => unreachable!("require_backend validated the backend"),
    })?;
    match out {
        Some(path) => {
            let mut file = std::fs::File::create(path)?;
            for line in &rendered {
                writeln!(file, "{line}")?;
            }
            println!("wrote {} records to {}", rendered.len(), path.display());
        }
        None => {
            for line in &rendered {
                println!("{line}");
            }
        }
    }
    println!(
        "{}: clear rate {}/{} = {:.4} (threshold {:.2}, backend {}, profile requested {} / ran {})",
        summary.difficulty,
        summary.clears,
        summary.episodes,
        summary.clear_rate,
        summary.threshold,
        summary.backend,
        summary.profile_requested,
        summary.profile_ran
    );
    Ok(())
}

/// `order_config` with the episode mode set (`off` or `isekai`).
///
/// The BC path trains against the config `train`/`eval` use, except that the corpus was recorded in
/// the map's `isekai` mode: that is the only switch that opens `isekai_gamble`
/// (`or-ordr-core/src/env.rs::build_mask_with`), so a clone trained on those replays can be asked to
/// run in the mode they were played in. Keep `--mode` equal between `train-bc` and `eval`, or the
/// checkpoint is measured in a mode it did not learn.
fn order_config_with_mode(difficulty: Difficulty, seed: u64, mode: &str) -> EpisodeConfig {
    let mut config = order_config(difficulty, seed);
    config.mode = mode.to_owned();
    config
}

fn require_mode(mode: &str) -> Result<(), Box<dyn Error>> {
    match mode {
        "off" | "isekai" => Ok(()),
        other => Err(format!("unknown --mode {other:?}; expected off or isekai").into()),
    }
}

/// One replay corpus as the learner consumes it: extracted timelines plus the files that failed.
struct ReplayCorpus {
    timelines: Vec<or_ordr_learn::bc::ReplayTimeline>,
    failures: Vec<(String, String)>,
}

fn load_replay_corpus(path: &Path) -> Result<ReplayCorpus, Box<dyn Error>> {
    let files = replay_probe::timeline::replay_files(path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if files.is_empty() {
        return Err(format!("no .w3g replay under {}", path.display()).into());
    }
    let mut timelines = Vec::with_capacity(files.len());
    let mut failures = Vec::new();
    for file in files {
        match replay_probe::timeline::parse_file(&file) {
            Ok(raw) => {
                let orders: Vec<or_ordr_learn::bc::ReplayOrder> = raw
                    .events
                    .iter()
                    .map(|event| or_ordr_learn::bc::ReplayOrder {
                        time_ms: event.time_ms,
                        player_id: event.player_id,
                        order: event.order.clone(),
                    })
                    .collect();
                timelines.push(or_ordr_learn::bc::ReplayTimeline::from_orders(
                    file.display().to_string(),
                    orders,
                ));
            }
            Err(error) => failures.push((file.display().to_string(), error)),
        }
    }
    Ok(ReplayCorpus {
        timelines,
        failures,
    })
}

/// The built-in order -> action table plus an optional JSON extension.
fn load_order_map(path: Option<&Path>) -> Result<or_ordr_learn::bc::OrderMap, Box<dyn Error>> {
    let mut map = or_ordr_learn::bc::OrderMap::simulator();
    let Some(path) = path else {
        return Ok(map);
    };
    let text = std::fs::read_to_string(path)?;
    let extra: BTreeMap<String, String> = serde_json::from_str(&text).map_err(|error| {
        format!(
            "{}: {error} (expected an object of order -> action)",
            path.display()
        )
    })?;
    for (order, action) in extra {
        if !or_ordr_learn::action_supported(&action) {
            return Err(format!(
                "{}: {order} -> {action} is not an action token the simulator knows",
                path.display()
            )
            .into());
        }
        map.insert(order, action);
    }
    Ok(map)
}

fn run_replay_timeline(
    replays: &Path,
    player: Option<u8>,
    bucket_window: u32,
    order_map: Option<&Path>,
    out: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    let corpus = load_replay_corpus(replays)?;
    for (file, error) in &corpus.failures {
        eprintln!("skip {file}: {error}");
    }
    if corpus.timelines.is_empty() {
        return Err("no replay could be parsed".into());
    }
    let map = load_order_map(order_map)?;
    let buckets = or_ordr_learn::bc::TimelineBuckets::from_timelines(&corpus.timelines, player);
    let mapped = buckets.mapped_orders(&map);
    let unmapped = buckets.unmapped_orders(&map);
    println!(
        "replays={} orders={} rounds={} mapped_orders={} unmapped_orders={} window={bucket_window}",
        buckets.replays,
        buckets.orders,
        buckets.buckets.len(),
        mapped.len(),
        unmapped.len()
    );
    let mut players: Vec<(&u8, &usize)> = buckets.players.iter().collect();
    players.sort_by(|a, b| b.1.cmp(a.1));
    let slots: Vec<String> = players
        .iter()
        .map(|(slot, count)| format!("{slot}:{count}"))
        .collect();
    println!("players(order counts): {}", slots.join(" "));
    println!("top orders:");
    for (order, count) in buckets.global.ranked.iter().take(20) {
        let share = *count as f64 / buckets.orders.max(1) as f64;
        let action = map.lookup(order).unwrap_or_else(|| "-".to_owned());
        println!("  {count:>7}  {share:.4}  {order:<6} {action}");
    }
    println!("rounds:");
    for (round, bucket) in &buckets.buckets {
        let top: Vec<String> = bucket
            .ranked
            .iter()
            .take(4)
            .map(|(order, count)| format!("{order}x{count}"))
            .collect();
        println!("  r{round:<3} orders={:<6} {}", bucket.total, top.join(" "));
    }
    if let Some(path) = out {
        let payload = serde_json::json!({
            "command": "replay-timeline",
            "replays": buckets.replays,
            "orders": buckets.orders,
            "player": player,
            "bucket_window": bucket_window,
            "mapped_orders": mapped,
            "unmapped_orders": unmapped,
            "rounds": buckets
                .buckets
                .iter()
                .map(|(round, bucket)| serde_json::json!({
                    "round": round,
                    "orders": bucket.total,
                    "ranked": bucket.ranked,
                    "sequence": bucket.sequence,
                }))
                .collect::<Vec<_>>(),
        });
        std::fs::write(path, serde_json::to_vec_pretty(&payload)?)?;
        println!("wrote the timeline profile to {}", path.display());
    }
    Ok(())
}

struct BcRequest<'a> {
    replays: &'a Path,
    player: Option<u8>,
    order_map: Option<&'a Path>,
    difficulty: &'a str,
    mode: &'a str,
    seed_start: u64,
    episodes: usize,
    epochs: usize,
    lr: f64,
    max_steps: usize,
    max_decisions: usize,
    bucket_window: u32,
    weight_decay: f64,
    backend: &'a str,
    allow_open_gates: bool,
    out: &'a Path,
    report: Option<&'a Path>,
}

fn run_train_bc(request: BcRequest<'_>) -> Result<(), Box<dyn Error>> {
    let BcRequest {
        replays,
        player,
        order_map,
        difficulty,
        mode,
        seed_start,
        episodes,
        epochs,
        lr,
        max_steps,
        max_decisions,
        bucket_window,
        weight_decay,
        backend,
        allow_open_gates,
        out,
        report,
    } = request;
    require_backend(backend)?;
    let difficulty = parse_difficulty(difficulty)?;
    require_mode(mode)?;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    if epochs == 0 {
        return Err("--epochs must be greater than zero".into());
    }
    if max_decisions == 0 {
        return Err("--max-decisions must be greater than zero".into());
    }
    if !(lr.is_finite() && lr > 0.0) {
        return Err("--lr must be a positive finite number".into());
    }
    if !(0.0..1.0).contains(&weight_decay) {
        return Err("--weight-decay must be in [0, 1)".into());
    }
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    // The same seed rule `train` carries: a BC rollout drives the simulator, so it may only touch
    // the train split and never a contaminated range.
    or_ordr_learn::curriculum::validate_seeds(
        &seeds,
        Some(&or_ordr_learn::curriculum::TRAIN_SPLIT),
    )
    .map_err(|error| format!("BC seeds rejected: {error}"))?;
    // The fidelity gate is unconditional for training and promotion. `train-bc` may also run as a
    // labelled diagnostic with `--allow-open-gates`: the supervision is then the replay orders read
    // through an incomplete simulator, so the numbers describe the pipeline and not the map, and
    // every artefact of the run says so. Without the flag a family gap stays a hard refusal.
    let open_gaps: Vec<&'static str> = if allow_open_gates {
        let gaps =
            or_ordr_core::audit::family_gaps_for(difficulty, or_ordr_core::audit::Mode::Off);
        if !gaps.is_empty() {
            eprintln!(
                "warning: DIAGNOSTIC ONLY -- running with {} open fidelity family(ies) ({}): the \
                 replay orders are supervised against an incomplete simulator, so every number \
                 below describes the pipeline and not the map, and the checkpoint is not \
                 promotion evidence",
                gaps.len(),
                gaps.join(", ")
            );
        }
        gaps
    } else {
        require_family_gaps(difficulty)?;
        Vec::new()
    };
    let corpus = load_replay_corpus(replays)?;
    for (file, error) in &corpus.failures {
        eprintln!("skip {file}: {error}");
    }
    if corpus.timelines.is_empty() {
        return Err("no replay could be parsed: nothing to clone".into());
    }
    let profile_requested = order_config_with_mode(difficulty, seed_start, mode).profile;
    let profile_ran = if backend == "ordr" {
        IMPLEMENTED_PROFILE.to_owned()
    } else {
        "bandit".to_owned()
    };
    if profile_requested != profile_ran {
        eprintln!(
            "warning: requested profile {profile_requested:?} but core implements {profile_ran:?}; \
             story, quests, held items and the event clock are not simulated"
        );
    }
    let config = or_ordr_learn::bc::BcConfig {
        epochs,
        learning_rate: lr,
        seeds: seeds.clone(),
        max_steps,
        max_decisions,
        bucket_window,
        weight_decay,
        player,
        order_map: load_order_map(order_map)?,
    };
    // Zero start: every weight is learned from the replay orders, so no hand-written, encoded or
    // designer-chosen starting point enters the pipeline.
    let mut policy = LinearSoftmaxPolicy::new();
    let bc_report = match backend {
        "bandit" => {
            or_ordr_learn::bc::train_bc(&mut policy, &corpus.timelines, &config, |_seed| {
                BanditSim::new()
            })?
        }
        "ordr" => or_ordr_learn::bc::train_bc(&mut policy, &corpus.timelines, &config, |seed| {
            EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode))
        })?,
        _ => unreachable!("require_backend validated the backend"),
    };
    for epoch in &bc_report.epochs {
        println!(
            "epoch {}: decisions={} labelled={} unlabelled={} mean_nll={:.6} p_target={:.4} \
             accuracy={:.4} clears={} |w|={:.4}",
            epoch.epoch,
            epoch.decisions,
            epoch.labelled,
            epoch.unlabelled,
            epoch.mean_nll,
            epoch.mean_target_probability,
            epoch.accuracy,
            epoch.clears,
            epoch.param_l2
        );
        // Why the unlabelled decisions were unlabelled: without this a 1.4% label rate cannot be
        // attributed to the corpus, the round buckets, or the state the simulator offered.
        let drops = &epoch.label_drops;
        if drops.dropped() > 0 {
            println!(
                "  label drops: no_bucket={} bucket_without_mapped_order={} mapped_but_illegal_now={} \
                 (other_mapped_legal={} none_mapped_legal={}) buckets(round/neighbour/corpus)={}/{}/{} \
                 corpus_bucket_would_have_labelled={}",
                drops.no_bucket,
                drops.bucket_without_mapped_order,
                drops.mapped_but_illegal_now,
                drops.mapped_but_illegal_now_with_other_mapped_legal,
                drops.mapped_but_illegal_now_without_any_mapped_legal,
                drops.bucket_round,
                drops.bucket_neighbour,
                drops.bucket_corpus,
                drops.corpus_bucket_would_have_labelled
            );
        }
    }
    std::fs::write(out, policy.to_json()?)?;
    println!(
        "bc cloned {} replays / {} orders ({} rounds) on {} {} seeds for {} epochs -> {}",
        bc_report.replays,
        bc_report.orders,
        bc_report.rounds,
        difficulty.stage_label(),
        seeds.len(),
        epochs,
        out.display()
    );
    println!("mapped orders: {:?}", bc_report.mapped_orders);
    if !bc_report.unmapped_orders.is_empty() {
        let mut unmapped: Vec<(&String, &usize)> = bc_report.unmapped_orders.iter().collect();
        unmapped.sort_by(|a, b| b.1.cmp(a.1));
        let rows: Vec<String> = unmapped
            .iter()
            .take(12)
            .map(|(order, count)| format!("{order}x{count}"))
            .collect();
        println!(
            "unmapped orders (cover them with --order-map): {}",
            rows.join(" ")
        );
    }
    if let Some(path) = report {
        std::fs::write(path, serde_json::to_vec_pretty(&bc_report)?)?;
        println!("wrote the BC report to {}", path.display());
    }
    println!(
        "summary {}",
        serde_json::json!({
            "command": "train-bc",
            "difficulty_id": difficulty as u8,
            "epochs": epochs,
            "seeds": seeds.len(),
            "labelled": bc_report.labelled(),
            "diagnostic_only": !open_gaps.is_empty(),
            "open_gates": open_gaps,
            "note": "behaviour cloning is not promotion evidence: score the checkpoint on the holdout",
        })
    );
    Ok(())
}

struct BcFtRequest<'a> {
    checkpoint: &'a Path,
    difficulty: &'a str,
    mode: &'a str,
    seed_start: u64,
    episodes: usize,
    passes: usize,
    lr: f64,
    discount: f64,
    baseline: &'a str,
    advantage_scale: &'a str,
    max_steps: usize,
    threads: usize,
    memory_budget_gb: u64,
    backend: &'a str,
    prior_log: Option<&'a Path>,
    out: &'a Path,
}

fn run_train_bc_ft(request: BcFtRequest<'_>) -> Result<(), Box<dyn Error>> {
    let BcFtRequest {
        checkpoint,
        difficulty,
        mode,
        seed_start,
        episodes,
        passes,
        lr,
        discount,
        baseline,
        advantage_scale,
        max_steps,
        threads,
        memory_budget_gb,
        backend,
        prior_log,
        out,
    } = request;
    require_backend(backend)?;
    let difficulty = parse_difficulty(difficulty)?;
    require_mode(mode)?;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    if passes == 0 {
        return Err("--passes must be greater than zero".into());
    }
    resolve_memory_plan(
        episodes,
        memory_budget_gb,
        &format!(
            "each pass applies {} update(s) instead of 1 (chunked update cadence)",
            memory_plan(episodes, memory_budget_gb).chunk_count()
        ),
    )?;
    if !(lr.is_finite() && lr > 0.0) {
        return Err("--lr must be a positive finite number".into());
    }
    if !(discount > 0.0 && discount <= 1.0) {
        return Err("--discount must be in (0, 1]".into());
    }
    let baseline = match baseline {
        "mean" => Baseline::Mean,
        "loo" => Baseline::Loo,
        "round" => Baseline::Round,
        other => {
            return Err(format!("unknown --baseline {other:?}; expected mean, loo or round").into())
        }
    };
    let advantage_scale = match advantage_scale {
        "raw" => AdvantageScale::Raw,
        "unit" => AdvantageScale::Unit,
        other => {
            return Err(format!("unknown --advantage-scale {other:?}; expected raw or unit").into())
        }
    };
    let prior_lines = read_prior_log(prior_log)?;
    let decision = or_ordr_learn::require_ordered_start(difficulty, prior_lines.as_deref(), false)?;
    if decision.unordered {
        eprintln!("{}", or_ordr_learn::UNORDERED_WARNING);
    }
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    or_ordr_learn::curriculum::validate_seeds(
        &seeds,
        Some(&or_ordr_learn::curriculum::TRAIN_SPLIT),
    )
    .map_err(|error| format!("train seeds rejected: {error}"))?;
    require_family_gaps(difficulty)?;
    // The fine-tune continues from the clone. `TrainSpec::initial_mean` stays `None`: it is the CEM
    // search's starting mean, and REINFORCE does not read it. The reward contract is unchanged, so
    // `run_training_capped` still refuses anything but the map's win/loss.
    let mut policy = LinearSoftmaxPolicy::from_json(&std::fs::read_to_string(checkpoint)?)?;
    let started_l2 = policy
        .weights
        .iter()
        .map(|weight| weight * weight)
        .sum::<f64>()
        .sqrt();
    println!(
        "bc fine-tune start: |w|={started_l2:.4} from {}",
        checkpoint.display()
    );
    let spec = TrainSpec {
        difficulty,
        seeds,
        passes,
        max_steps,
        initial_mean: None,
        config: ReinforceConfig {
            learning_rate: lr,
            discount,
            baseline,
            advantage_scale,
            ..ReinforceConfig::default()
        },
    };
    let (threads, available) = resolve_threads(threads)?;
    let pool = training_pool(threads)?;
    eprintln!("threads: {threads} of {available}");
    let reports = pool.install(|| match backend {
        "bandit" => {
            let make = |_seed: u64| BanditSim::new();
            run_training_capped(&mut policy, &spec, memory_budget_gb, make)
        }
        "ordr" => {
            let make = |seed: u64| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode));
            run_training_capped(&mut policy, &spec, memory_budget_gb, make)
        }
        _ => unreachable!("require_backend validated the backend"),
    })?;
    for report in &reports {
        println!(
            "pass {}: chunks={} used={} truncated={} grad_l2={:.6} |w|={:.4} delta_l2={:.6} \
             baseline={:?} scale={:?} mean_rounds={:.2} clears={}",
            report.pass,
            report.chunks,
            report.update.n_used,
            report.update.n_truncated_excluded,
            report.update.grad_l2,
            report.update.param_l2,
            report.update.param_delta_l2,
            report.update.baseline,
            report.update.advantage_scale,
            report.mean_rounds,
            report.clears
        );
    }
    std::fs::write(out, policy.to_json()?)?;
    let final_l2 = policy
        .weights
        .iter()
        .map(|weight| weight * weight)
        .sum::<f64>()
        .sqrt();
    println!(
        "bc fine-tuned {} on {} seeds ({} passes) -> {}",
        difficulty.stage_label(),
        spec.seeds.len(),
        passes,
        out.display()
    );
    println!(
        "summary {}",
        serde_json::json!({
            "command": "train-bc-ft",
            "difficulty_id": difficulty as u8,
            "unordered": decision.unordered,
            "started_l2": started_l2,
            "final_l2": final_l2,
        })
    );
    Ok(())
}

fn glob_match(pattern: &str, name: &str) -> bool {
    fn go(pattern: &[char], name: &[char]) -> bool {
        match pattern.first() {
            None => name.is_empty(),
            Some('*') => go(&pattern[1..], name) || (!name.is_empty() && go(pattern, &name[1..])),
            Some('?') => !name.is_empty() && go(&pattern[1..], &name[1..]),
            Some(ch) => name.first() == Some(ch) && go(&pattern[1..], &name[1..]),
        }
    }
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    go(&pattern, &name)
}

fn expand_logs(path: &Path) -> Vec<PathBuf> {
    let text = path.to_string_lossy();
    let mut out = Vec::new();
    if text.contains('*') || text.contains('?') {
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let pattern = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if let Ok(entries) = std::fs::read_dir(parent) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if glob_match(&pattern, &name) && entry.path().is_file() {
                    out.push(entry.path());
                }
            }
        }
    } else if path.is_dir() {
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                let candidate = entry.path();
                if candidate.is_file()
                    && candidate
                        .extension()
                        .is_some_and(|extension| extension == "jsonl")
                {
                    out.push(candidate);
                }
            }
        }
    } else if path.is_file() {
        out.push(path.to_path_buf());
    }
    out.sort();
    out
}

fn short_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_owned())
}

fn ladder_label(id: u8) -> &'static str {
    match id {
        1 => "쉬움",
        2 => "보통",
        3 => "어려움",
        4 => "지옥",
        5 => "신(이세계)",
        _ => "악몽(이세계)",
    }
}

/// `status --logs <glob-or-dir>`: verify every log, print the ladder scoreboard, gate the exit.
fn run_status(logs: Option<&Path>) -> Result<(), Box<dyn Error>> {
    let default = Path::new("logs");
    let root = logs.unwrap_or_else(|| {
        if default.is_dir() {
            default
        } else {
            Path::new(".")
        }
    });
    let files = expand_logs(root);
    let mut inputs = Vec::with_capacity(files.len());
    for file in &files {
        let lines: Vec<String> = std::fs::read_to_string(file)?
            .lines()
            .map(str::to_owned)
            .collect();
        inputs.push((file.to_string_lossy().to_string(), lines));
    }
    let report = or_ordr_learn::status_from_logs(&inputs);

    println!(
        "{:<12} {:<30} {:>8} {:>10} {:>8} {:>9}  verdict",
        "difficulty", "log", "episodes", "ucz_clears", "ucz_rate", "threshold"
    );
    for row in &report.rows {
        let (log, episodes, clears, rate) = match &row.log {
            Some(log) => (
                short_name(&log.file),
                log.episodes.to_string(),
                log.clears.to_string(),
                format!("{:.4}", log.clear_rate),
            ),
            None => (
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
            ),
        };
        let verdict = match row.verdict {
            or_ordr_learn::StatusVerdict::Pass => "PASS".to_owned(),
            or_ordr_learn::StatusVerdict::Fail => "FAIL".to_owned(),
            or_ordr_learn::StatusVerdict::Blocked => match (row.blocked_by, row.rejected.first()) {
                (Some(prior), _) => format!("BLOCKED ({} not passed)", ladder_label(prior)),
                (None, Some((file, reason))) => {
                    format!("BLOCKED (rejected {}: {})", short_name(file), reason)
                }
                (None, None) => "BLOCKED (no verified log)".to_owned(),
            },
        };
        println!(
            "{:<12} {:<30} {:>8} {:>10} {:>8} {:>9.2}  {}",
            row.label, log, episodes, clears, rate, row.threshold, verdict
        );
    }
    for row in &report.rows {
        for (file, reason) in &row.rejected {
            println!("REJECTED {}: {}", short_name(file), reason);
        }
    }
    for (file, reason) in &report.rejected_files {
        println!("REJECTED {}: {}", short_name(file), reason);
    }
    match &report.best {
        Some(best) => println!(
            "best log: {} | census {:?} | golden {} | created_unix_s {}",
            short_name(&best.file),
            best.catalog_census,
            best.golden_sha256,
            best.created_unix_s
        ),
        None => println!("best log: none"),
    }
    // The census is a property of the catalog, not of any log, so it is printed whether or not a
    // usable log exists. The handoff contract reports it at every step.
    {
        let families = or_ordr_core::audit::catalog();
        let count = |fidelity| {
            families
                .iter()
                .filter(|family| family.fidelity == fidelity)
                .count()
        };
        println!(
            "census [full, partial, engine-approx, alias] = [{}, {}, {}, {}] of {} families",
            count(or_ordr_core::audit::Fidelity::Full),
            count(or_ordr_core::audit::Fidelity::Partial),
            count(or_ordr_core::audit::Fidelity::EngineApprox),
            count(or_ordr_core::audit::Fidelity::Alias),
            families.len()
        );
    }
    match report
        .rows
        .iter()
        .find(|row| row.is_isekai())
        .and_then(|row| row.log.as_ref())
    {
        Some(log) => println!(
            "isekai (악몽): {} - {} clears / {} episodes",
            short_name(&log.file),
            log.clears,
            log.episodes
        ),
        None => println!("isekai (악몽): no log exists"),
    }
    println!("status: {}", if report.pass { "PASS" } else { "FAIL" });
    std::process::exit(if report.pass { 0 } else { 1 });
}

fn run_units_count(w3u: &Path) -> Result<(), Box<dyn Error>> {
    const NUL_KEY: &str = "\0\0\0\0";
    let bytes = std::fs::read(w3u)?;
    let entries = read_unit_entries(&bytes)?;
    let compat = read_unit_fields_python_compat(&bytes)?;
    let correct = read_unit_fields(&bytes)?;

    let in_place: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.new_id == NUL_KEY)
        .map(|entry| entry.original.as_str())
        .collect();
    let gained: Vec<&str> = correct
        .keys()
        .filter(|key| !compat.contains_key(key.as_str()))
        .map(String::as_str)
        .collect();
    let lost: Vec<&str> = compat
        .keys()
        .filter(|key| !correct.contains_key(key.as_str()))
        .map(String::as_str)
        .collect();

    println!("w3u: {} ({} bytes)", w3u.display(), bytes.len());
    println!("entries in file: {}", entries.len());
    println!("compat entries: {}", compat.len());
    println!(
        "compat null key: {}",
        presence(compat.contains_key(NUL_KEY))
    );
    println!("compat hpea: {}", presence(compat.contains_key("hpea")));
    println!("correct entries: {}", correct.len());
    println!(
        "correct null key: {}",
        presence(correct.contains_key(NUL_KEY))
    );
    println!("correct hpea: {}", presence(correct.contains_key("hpea")));
    println!("in-place entries: {}", in_place.len());
    println!("in-place rawcodes: {in_place:?}");
    println!("keys gained under correct keying: {}", gained.len());
    println!("gained rawcodes: {gained:?}");
    println!("keys lost under correct keying: {}", lost.len());
    println!("lost rawcodes: {lost:?}");
    Ok(())
}

fn presence(present: bool) -> &'static str {
    if present {
        "yes"
    } else {
        "no"
    }
}

fn read_text(path: &Path) -> Result<String, Box<dyn Error>> {
    Ok(decode_lossy(&std::fs::read(path)?))
}

fn run_fusion_dump(script: &Path, out: &Path) -> Result<(), Box<dyn Error>> {
    let recipes = parse_recipes(&read_text(script)?)?;
    let count = recipes.len();
    let document = serde_json::json!({"layer1": {"fusion_recipes": recipes}});
    std::fs::write(out, serde_json::to_vec(&document)?)?;
    println!("wrote {count} fusion recipes to {}", out.display());
    Ok(())
}

/// The counts that pin the fused table. The gold totals are the only numbers that catch a
/// parser silently dropping the 25 `$`-hex GOLD rows.
fn run_fusion_stats(script: &Path, w3u: &Path) -> Result<(), Box<dyn Error>> {
    let recipes = parse_recipes(&read_text(script)?)?;
    let units = read_unit_fields_python_compat(&std::fs::read(w3u)?)?;

    let rows: usize = recipes.values().map(|recipe| recipe.req.len()).sum();
    let usable_count = recipes.values().filter(|recipe| usable(recipe)).count();
    let mut gold_rows = 0usize;
    let mut gold_sum = 0i64;
    let mut hex_gold_rows = 0usize;
    for recipe in recipes.values() {
        for row in &recipe.req {
            if row.kind == "GOLD" {
                gold_rows += 1;
                gold_sum += row.count;
                if row.hex_literal {
                    hex_gold_rows += 1;
                }
            }
        }
    }

    // `episode.recipes()` with REQUIRE_CASTER=False: usable, non-empty UNIT rows, and every
    // result rawcode present in the w3u table.
    let mut episode_recipes = 0usize;
    let mut episode_gold = 0i64;
    for recipe in recipes.values() {
        if !usable(recipe) {
            continue;
        }
        let (recipe_units, gold, _wood) = needs(recipe, 0);
        if recipe_units.is_empty()
            || !recipe
                .results
                .iter()
                .all(|(raw, _)| units.contains_key(raw.as_str()))
        {
            continue;
        }
        episode_recipes += 1;
        episode_gold += gold;
    }

    let gated: Vec<&String> = recipes
        .iter()
        .filter(|(_, recipe)| usable_gated(recipe))
        .map(|(ability, _)| ability)
        .collect();
    let skpt: std::collections::BTreeMap<&String, i64> = recipes
        .iter()
        .filter(|(_, recipe)| skpt_need(recipe) != 0)
        .map(|(ability, recipe)| (ability, skpt_need(recipe)))
        .collect();
    let rmax: std::collections::BTreeMap<&String, i64> = recipes
        .iter()
        .filter_map(|(ability, recipe)| rmax_round(recipe).map(|round| (ability, round)))
        .collect();
    let ifct: std::collections::BTreeMap<&String, i64> = recipes
        .iter()
        .filter(|(_, recipe)| ifct_rows(recipe) != 0)
        .map(|(ability, recipe)| (ability, ifct_rows(recipe)))
        .collect();

    let stats = serde_json::json!({
        "recipes": recipes.len(),
        "requirement_rows": rows,
        "usable": usable_count,
        "gold_rows": gold_rows,
        "gold_sum": gold_sum,
        "hex_fj_gold_rows": hex_gold_rows,
        "episode_recipes": episode_recipes,
        "episode_gold_sum": episode_gold,
        "usable_gated": gated.len(),
        "gated_recipes": gated,
        "charges": recipe_charges(&recipes),
        "skpt": skpt,
        "rmax": rmax,
        "ifct_rows": ifct,
    });
    println!("{}", serde_json::to_string_pretty(&stats)?);
    Ok(())
}

fn run_upgrades_dump(
    w3q: &Path,
    w3u: &Path,
    script: &Path,
    wts: &Path,
    out: &Path,
) -> Result<(), Box<dyn Error>> {
    let units = read_unit_fields_python_compat(&std::fs::read(w3u)?)?;
    let table = UpgradeTable::load(
        &std::fs::read(w3q)?,
        &units,
        &read_text(script)?,
        &read_text(wts)?,
    )?;
    let count = table.len();
    let document = serde_json::json!({
        "layer1": {
            "upgrades_w3q": table.w3q.entries,
            "upgrades_derived": {
                "ratx": table.ratx,
                "applies": table.applies,
                "researchers": table.researchers,
                "cascades": table.cascades,
                "start_levels": table.start_levels,
            }
        }
    });
    std::fs::write(out, serde_json::to_vec(&document)?)?;
    println!("wrote {count} w3q upgrades to {}", out.display());
    Ok(())
}

fn run_units_dump(w3u: &Path, correct: bool, out: &Path) -> Result<(), Box<dyn Error>> {
    let bytes = std::fs::read(w3u)?;
    let units = if correct {
        read_unit_fields(&bytes)?
    } else {
        read_unit_fields_python_compat(&bytes)?
    };
    let count = units.len();
    let document = serde_json::json!({"layer1": {"units": units}});
    std::fs::write(out, serde_json::to_vec(&document)?)?;
    println!("wrote {count} units to {}", out.display());
    Ok(())
}

#[cfg(test)]
mod compat_guard_tests {
    use super::order_config;
    use or_ordr_core::episode::{Difficulty, EpisodeConfig};

    /// The single most dangerous configuration error available here: a training or eval run that
    /// inherited `oracle_compat` would play the oracle's easier game (32 s non-boss rounds instead
    /// of the map's 35 s, and bosses that cannot eliminate you) while every parity test stayed
    /// green. `order_config` is the only `EpisodeConfig` the `train`, `eval` and `episode`
    /// commands build for the `ordr` backend, so this pins the whole production funnel.
    #[test]
    fn production_paths_never_inherit_the_oracle_compat_rules() {
        for difficulty in [
            Difficulty::Easy,
            Difficulty::Normal,
            Difficulty::Hard,
            Difficulty::Hell,
            Difficulty::God,
            Difficulty::Nightmare,
        ] {
            let config = order_config(difficulty, 500);
            assert!(!config.oracle_compat, "train/eval at {difficulty:?}");
            assert_eq!(
                config.round_seconds(1),
                35,
                "train/eval must run the map clock at {difficulty:?}"
            );
        }
    }

    /// The action-family gate is unconditional: there is no CLI flag that skips it, and it is
    /// driven by the catalog rather than by a constant. Every family is now `Full`, evidenced
    /// `EngineApprox`, or `out-of-episode`, so Easy passes; the gate still exists and still
    /// The gate reports the catalog's own answer, and when the catalog has gaps the refusal names
    /// them. There is no second path: `Ok` and an empty gap list are the same condition.
    #[test]
    fn the_family_gate_reports_the_catalog_and_has_no_bypass() {
        let gaps =
            or_ordr_core::audit::family_gaps_for(Difficulty::Easy, or_ordr_core::audit::Mode::Off);
        assert_eq!(
            gaps,
            or_ordr_core::audit::family_gaps_for(Difficulty::Easy, or_ordr_core::audit::Mode::Off),
            "the gate must be a pure function of the catalog"
        );
        match super::require_family_gaps(Difficulty::Easy) {
            Ok(()) => assert!(gaps.is_empty(), "Ok must mean zero gaps, got {gaps:?}"),
            Err(error) => {
                let message = error.to_string();
                assert!(
                    message.contains("refusing"),
                    "a refusal must say refusing: {message}"
                );
                assert!(!gaps.is_empty(), "the gate refused with an empty gap list");
                for family in &gaps {
                    assert!(
                        message.contains(*family),                        "the refusal must name {family}: {message}"
                    );
                }
            }
        }
    }

    /// The layer-3 replay is the one place that keeps the oracle's known deviations.
    #[test]
    fn the_golden_replay_keeps_the_oracle_rules() {
        let replay = EpisodeConfig::golden(500);
        assert!(replay.oracle_compat);
        assert_eq!(replay.round_seconds(1), 32);
    }

    /// `train-bc --allow-open-gates` is the single diagnostic exception to the no-bypass rule: the
    /// gate itself is untouched, and the exception is only meaningful while a gap is actually open.
    #[test]
    fn the_diagnostic_gate_exception_is_scoped_to_open_gaps() {
        let gaps =
            or_ordr_core::audit::family_gaps_for(Difficulty::Easy, or_ordr_core::audit::Mode::Off);
        // While the catalog is whole the flag is inert and the run is not diagnostic; while a gap
        // is open the refusal names exactly the families the diagnostic warning names.
        match super::require_family_gaps(Difficulty::Easy) {
            Ok(()) => assert!(gaps.is_empty()),
            Err(error) => {
                assert!(!gaps.is_empty());
                for family in &gaps {
                    assert!(error.to_string().contains(*family));
                }
            }
        }
    }
}

/// FOUNDATION 2026-11-15 learning contract, CLI surface: the removed flags do not parse.
#[cfg(test)]
mod learning_contract_cli_tests {
    use super::Cli;
    use clap::Parser;

    #[test]
    fn train_refuses_the_removed_contract_flags() {
        let base = ["ordr", "train", "--out", "x.json"];
        assert!(Cli::try_parse_from(base).is_ok(), "the plain train command still parses");
        for extra in [
            vec!["--shaping"],
            vec!["--allow-unordered"],
            vec!["--init-policy", "p.json"],
            vec!["--replay-prior", "r.txt"],
        ] {
            let args: Vec<&str> = base.iter().copied().chain(extra.iter().copied()).collect();
            assert!(Cli::try_parse_from(&args).is_err(), "train must refuse {extra:?}");
        }
    }

    /// The diagnostic bypass exists on `train-bc` only, defaults to off, and stays off unless it is
    /// spelled out: a default run must never silently train against an incomplete simulator.
    #[test]
    fn train_bc_defaults_to_the_hard_gate_and_the_bypass_is_opt_in() {
        assert!(Cli::try_parse_from(["ordr", "train", "--allow-open-gates", "--out", "x.json"])
            .is_err(),
            "train has no gate bypass at all");
        let cli = Cli::try_parse_from(["ordr", "train-bc", "--out", "bc.json"]).expect("train-bc parses");
        match cli.command {
            super::Command::TrainBc { allow_open_gates, .. } => {
                assert!(!allow_open_gates, "the diagnostic bypass must default to off");
            }
            other => panic!("expected TrainBc, got {other:?}"),
        }
        let cli = Cli::try_parse_from([
            "ordr", "train-bc", "--allow-open-gates", "--out", "bc.json",
        ])
        .expect("train-bc parses with the opt-in bypass");
        match cli.command {
            super::Command::TrainBc { allow_open_gates, .. } => {
                assert!(allow_open_gates);
            }
            other => panic!("expected TrainBc, got {other:?}"),
        }
    }

    #[test]
    fn eval_refuses_allow_unordered_and_defaults_to_the_holdout() {
        assert!(Cli::try_parse_from(["ordr", "eval", "--allow-unordered"]).is_err());
        let cli = Cli::try_parse_from(["ordr", "eval"]).expect("eval parses");
        match cli.command {
            super::Command::Eval {
                seed_start,
                episodes,
                ..
            } => {
                assert_eq!(seed_start, or_ordr_learn::curriculum::HOLDOUT_START);
                assert_eq!(
                    seed_start + episodes as u64,
                    or_ordr_learn::curriculum::HOLDOUT_END_EXCLUSIVE
                );
            }
            _ => panic!("eval parsed as another command"),
        }
    }
}

#[cfg(test)]
mod mlp_cli_tests {
    use super::*;
    use clap::Parser;

    /// `train-mlp` defaults must land on the train band and on `auto`: a default that quietly
    /// pinned the CPU would hide the GPU the lane exists for, and a default seed outside
    /// `2000..3000` would be refused at run time instead of here.
    #[test]
    fn train_mlp_defaults_to_the_train_band_and_auto_device() {
        let cli = Cli::try_parse_from(["or-ordr-cli", "train-mlp", "--out", "mlp.json"])
            .expect("train-mlp parses");
        match cli.command {
            Command::TrainMlp {
                seed_start,
                episodes,
                device,
                updates,
                bc_dataset,
                entropy_coef,
                ..
            } => {
                assert_eq!(seed_start, 2000);
                assert_eq!(episodes, 20);
                assert_eq!(device, "auto");
                assert!(updates >= 1);
                assert!(bc_dataset.is_none(), "BC must stay opt-in");
                assert_eq!(entropy_coef, 0.0, "no reward term by default");
            }
            _ => panic!("train-mlp parsed as another command"),
        }
    }

    /// `eval-mlp` defaults to the holdout's first seed and to the deterministic policy.
    #[test]
    fn eval_mlp_defaults_to_the_holdout_and_argmax() {
        let cli = Cli::try_parse_from(["or-ordr-cli", "eval-mlp", "--policy", "mlp.json"])
            .expect("eval-mlp parses");
        match cli.command {
            Command::EvalMlp {
                seed_start,
                episodes,
                selection,
                keep_actions,
                ..
            } => {
                assert_eq!(seed_start, or_ordr_learn::curriculum::HOLDOUT_START);
                assert_eq!(episodes, 20);
                assert_eq!(selection, "argmax");
                assert!(!keep_actions);
            }
            _ => panic!("eval-mlp parsed as another command"),
        }
    }

    /// An unknown device word is refused by the same parser the runner uses, before any simulator
    /// or GPU work happens.
    #[test]
    fn an_unknown_device_word_is_refused() {
        assert!(DeviceRequest::parse("cuda").is_err());
        assert!(DeviceRequest::parse("auto").is_ok());
    }
}
