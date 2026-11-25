//! The `clap` surface: one `Command` per family, and the dispatch table in `main.rs` reads it.

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use or_ordr_learn::eval::DEFAULT_MEMORY_BUDGET_GB;

use crate::common::{DEFAULT_THREADS, EPISODE_MAX_STEPS};

#[derive(Debug, Parser)]
#[command(
    name = "or-ordr-cli",
    version,
    about = "ord-lab simulator, learner, and citation auditor"
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum Command {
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
        /// Feed the decoded unit and ability orders into the round buckets exactly as they are decoded
        /// (`smart`, `attack`, `stop`, ...). No row names those raw labels, so they land in
        /// `unmapped_orders`; the flag exists to measure that distribution, and `--army-orders` is the
        /// one that feeds the orders a row *does* name.
        #[arg(long)]
        unit_orders: bool,
        /// Feed the command-card presses into the round buckets as their own orders, and extend the
        /// table with the seven abilities whose cast the simulator implements (`A05D` search,
        /// `A09G`/`A0BA`/`A0B8` the three sales, `AG01` dig, `A0KQ` the chest, `A082` the KC trait
        /// cast). Those 2,813 presses have no order record of their own, so without this flag they
        /// cannot label anything; with it, the committed 10,111-order baseline gains them.
        #[arg(long)]
        ability_orders: bool,
        /// Feed the player's own unit orders into the round buckets, each as the label
        /// `army_order_label` derives: `holdposition`/`stop` as themselves, and a ground `smart`
        /// click that lands within 100 units of one of the four army order points as `smart:<region>`.
        /// The rows are movement rows, so they are read only where no shop, research or ability row is
        /// legal — the run's existing labels cannot change, and this can only add.
        #[arg(long)]
        army_orders: bool,
        /// Feed the full Replay-DAgger supervision surface (`OrderMap::simulator_full`: shop/research
        /// orders + `ABILITY_ORDERS` + `EXTENDED_ABILITY_ORDERS` + all `A0..`/`YY..`/`IF..`/`TR..`/
        /// `IM..`/`ET..` fusions from `0x7B` & `ocF` `0x60` chat triggers + `BlzSync` `NAVI_*IDX`/
        /// `QUST_INDX` triggers + `UNIT_ORDERS`, expanded per finisher slot in team clears).
        #[arg(long)]
        full_orders: bool,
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
        /// Feed the command-card presses as orders and add the seven ability rows
        /// (`ORDER_MAP`'s `ABILITY_ORDERS`) to the table. Off by default: the committed 10,111-order
        /// corpus and every number measured against it stay what they are without it.
        #[arg(long)]
        ability_orders: bool,
        /// Feed the player's own unit orders as orders and add the movement rows
        /// (`ORDER_MAP`'s `UNIT_ORDERS`) to the table. Those rows are read only where no purchase,
        /// research or ability row is legal, so this flag can add labels but never change one.
        #[arg(long)]
        army_orders: bool,
        /// Map difficulty the clone is trained against: English identifier or the map's label.
        #[arg(long, default_value = "easy")]
        difficulty: String,
        /// Episode mode: `off` (the config `train`/`eval` use) or `isekai` (the mode the corpus was
        /// recorded in, which opens `isekai_gamble`). The map offers its 이세계 toggle only from
        /// 지옥 (`hell`) up (`or_ordr_core::audit::ISEKAI_FROM`), so `isekai` needs a difficulty of
        /// at least that.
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
        /// How a round's orders are ranked into the label preference: `count` (every issue counts,
        /// the corpus frequency), `replay` (one per replay per round, so click spam cannot outrank
        /// breadth) or `sequence` (the order the round first issued them in).
        #[arg(long, default_value = "count")]
        bucket_ranking: String,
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
        /// Also write the clone's own play-through of the train seeds as a `train-mlp
        /// --bc-dataset` file: the bridge from the replay clone to the neural lane.
        ///
        /// One JSON line per seed, in `train-mlp`'s action-log format, with the episode mode the
        /// rollout ran under and a `labels` mask marking which decisions were replay labels rather
        /// than filler the teacher forcing needed to keep the episode moving. Replayed through the
        /// same simulator, the tokens reconstruct the same states, so `train-mlp` can warm-start on
        /// the recorded play and continue with PPO from that checkpoint.
        #[arg(long)]
        dump_mlp_dataset: Option<PathBuf>,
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
        /// Episode mode: `off` or `isekai`; use the one the clone was trained under. `isekai` needs
        /// a difficulty of 지옥 (`hell`) or above.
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
        /// Episode mode: `off` (the config `train`/`eval` use) or `isekai` (the mode the clear
        /// corpus was recorded in, which opens `isekai_gamble`). A `--bc-dataset` recorded in one
        /// mode has to be replayed in that mode: the tokens were legal there. `isekai` needs a
        /// difficulty of 지옥 (`hell`) or above.
        #[arg(long, default_value = "off")]
        mode: String,
        /// First train seed; the band must stay inside `2000..3000`.
        #[arg(long, default_value_t = 2000)]
        seed_start: u64,
        /// How many train seeds to cycle through.
        #[arg(long, default_value_t = 20)]
        episodes: usize,
        /// Optional comma-separated train seed half-open intervals inside `2000..3000`
        /// (e.g. `2000..2500,2600..3000`); overrides `--seed-start`/`--episodes` when set.
        #[arg(long)]
        seed_bands: Option<String>,
        /// PPO updates; each one collects `--episodes-per-update` fresh episodes.
        #[arg(long, default_value_t = 50)]
        updates: usize,
        /// Episodes rolled out per update (the CPU fan-out width of one update).
        #[arg(long, default_value_t = 4)]
        episodes_per_update: usize,
        /// `auto` (GPU when WGPU answers, else CPU), `gpu`, or `cpu`.
        #[arg(long, default_value = "auto")]
        device: String,
        /// Adam step size. `1e-4` by default: with ~150 optimizer steps per update, `3e-4` moved
        /// `|θ|` by 13% in 20 updates on run #44296388841 and took argmax from 6/20 clears to 1/20.
        #[arg(long, default_value_t = 0.0001)]
        lr: f64,
        /// Optional separate Adam step size for the value head (`0` shares `--lr`).
        #[arg(long, default_value_t = 0.0)]
        value_lr: f64,
        /// Number of initial updates that calibrate only the value head while keeping policy weights
        /// frozen (`PpoConfig::value_warmup_updates`).
        #[arg(long, default_value_t = 0)]
        value_warmup_updates: usize,
        /// KL valve for one update: once the mean KL from the behaviour policy passes
        /// `1.5 × this`, the update's remaining epochs are skipped. `0` runs every epoch.
        #[arg(long, default_value_t = 0.02)]
        target_kl: f64,
        /// PPO clip range `ε`; must be in `(0, 1)`.
        #[arg(long, default_value_t = 0.2)]
        clip: f64,
        /// Passes over each collected batch.
        #[arg(long, default_value_t = 4)]
        epochs: usize,
        /// Samples per optimizer step. The run groups decisions with similar legal-set sizes into a
        /// batch, so `128` uploads about the rows `64` used to for half the GPU steps.
        #[arg(long, default_value_t = 128)]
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
        /// `.w3g` replay file or directory for direct MLP soft-label Replay-DAgger warm start
        /// before PPO (mutually compatible with `--init`).
        #[arg(long)]
        replay_bc: Option<PathBuf>,
        /// Optional `ord-recommend-*.csv` `unit-count-0` clear combo table (paired with sibling
        /// `ord-units.csv`) for coherent build-tree guidance during `--replay-bc` warm start.
        #[arg(long)]
        combo_csv: Option<PathBuf>,
        /// Exponent applied to replay order counts in `TimelineBuckets::soft_distribution`.
        #[arg(long, default_value_t = 0.75)]
        replay_bc_power: f64,
        /// Initial teacher-forcing probability for `ReplayDaggerConfig::teacher_force_prob`.
        #[arg(long, default_value_t = 0.5)]
        replay_bc_tf: f64,
        #[arg(long, default_value_t = 3)]
        bc_epochs: usize,
        #[arg(long, default_value_t = 0.001)]
        bc_lr: f64,
        /// GAE decay λ ∈ (0, 1] (`PpoConfig::gae_lambda`).
        #[arg(long, default_value_t = 0.95)]
        gae_lambda: f64,
        /// Softmax temperature for sampled training rollouts (`PpoConfig::sample_temp`).
        #[arg(long, default_value_t = 1.0)]
        sample_temp: f32,
        /// Optional final softmax temperature for linear annealing across updates (`0` disables;
        /// `PpoConfig::sample_temp_end`).
        #[arg(long, default_value_t = 0.0)]
        sample_temp_end: f32,
        /// Self-Imitation Learning elite buffer capacity (`PpoConfig::sil_top_k`; `0` disables).
        #[arg(long, default_value_t = 8)]
        sil_top_k: usize,
        /// Self-Imitation Learning minibatches per PPO update (`PpoConfig::sil_steps`).
        #[arg(long, default_value_t = 2)]
        sil_steps: usize,

        /// Same-seed Group Relative Policy Optimization (GRPO) group size
        /// (`PpoConfig::grpo_group`; `0` runs standard cross-seed PPO).
        #[arg(long, default_value_t = 0)]
        grpo_group: usize,

        /// Drop truncated episodes instead of grading them by survival depth
        /// (`PpoConfig::grade_truncated = false`).
        #[arg(long)]
        no_grade_truncated: bool,
        /// Scale factor `(0, 1]` applied once to `q_out` when loading `--init` (`1.0` = unchanged).
        #[arg(long, default_value_t = 1.0)]
        init_logit_scale: f32,
        /// Optional L2 norm floor on `q_out.weight` (`0.0` = disabled).
        #[arg(long, default_value_t = 0.0)]
        min_qout_norm: f32,
        /// Optional L2 norm ceiling on `q_out.weight` (`0.0` = unbounded).
        #[arg(long, default_value_t = 0.0)]
        max_qout_norm: f32,
        /// Score non-winning episodes as pure `-1.0` whenever a batch/group has at least one win.
        #[arg(long)]
        flat_defeat_on_win: bool,
        /// Pure terminal return for surviving the final round with leaked creeps (`line_count > 0`,
        /// strictly in `(-1.0, 1.0]`; `PpoConfig::leaky_win_reward`).
        #[arg(long, default_value_t = 0.5)]
        leaky_win_reward: f64,
        /// Continue from an MLP checkpoint instead of a fresh initialisation.
        #[arg(long)]
        init: Option<PathBuf>,
        /// Where to write the trained MLP checkpoint. This is the policy the run emits: the
        /// best-scoring one when the run scored itself (see `--best-seeds`), otherwise the last
        /// update's — so a run can no longer overwrite a better policy with a degraded one.
        #[arg(long)]
        out: PathBuf,
        /// Score the argmax policy on the check band while training and keep the weights that
        /// scored best: how many check seeds to score, `0` to score nothing. The run's own starting
        /// point is scored too, so a run that improves nothing emits what it was handed. `200`
        /// because one game of this map is close to a lottery: 20 seeds cannot tell 34% from 50%
        /// (`docs/design/2026-11-23-honest-eval-pipeline.md` 1-1).
        #[arg(long, default_value_t = 200)]
        best_seeds: usize,
        /// First check-band seed. The band may sit inside the model-selection split `4000..4020` or
        /// inside the train split `2000..3000`; a train-split band is removed from the train seeds
        /// automatically (and the removal is printed), so the run never scores itself on a seed it
        /// trained on. The holdout `3000..3020` is never accepted.
        #[arg(long, default_value_t = 2800)]
        best_seed_start: u64,
        /// Score after every Nth update. The start and the last update are always scored.
        #[arg(long, default_value_t = 5)]
        best_every: usize,
        /// Extra sampled evaluation passes averaged alongside 1 deterministic argmax pass over
        /// `--best-seed-start..` when choosing the best checkpoint (`0` = pure argmax).
        #[arg(long, default_value_t = 0)]
        best_sample_passes: usize,
        /// Save periodic checkpoint snapshots (`<stem>-uNNNN.json`) every N updates (`0` = off).
        #[arg(long, default_value_t = 0)]
        save_every: usize,
        /// First confirm-band seed: after the run, the emitted checkpoint is scored once more here.
        /// The best of several check scores is biased upward; a band it was not chosen on is not.
        /// Removed from the train seeds like the check band; must not overlap the check band.
        #[arg(long, default_value_t = 2600)]
        confirm_seed_start: u64,
        /// How many confirm seeds to score after the run; `0` skips the confirmation.
        #[arg(long, default_value_t = 200)]
        confirm_seeds: usize,
        /// Play update n+1's rollout on the CPU while update n trains (`PpoConfig::overlap_rollouts`).
        /// The prefetched episodes are played by weights one update behind; their recorded
        /// behaviour log-probs keep the PPO ratio exact and the clip bounds the gap.
        #[arg(long)]
        overlap_rollouts: bool,
        /// Where to write the best-scoring checkpoint; `<out>` with `-best` on the stem when
        /// omitted. The last update's weights are kept beside it as `-final` when the two differ.
        #[arg(long)]
        best_out: Option<PathBuf>,
        /// Prior evaluation log (JSONL) proving every lower difficulty passed.
        #[arg(long)]
        prior_log: Option<PathBuf>,
        /// Also write the trained policy's own play-through as a BC-format action log.
        #[arg(long)]
        dump_actions: Option<PathBuf>,
        /// Diagnostic only: run although the map's fidelity families are not all full. Every number
        /// then describes the pipeline, not the map, so the checkpoint is not promotion evidence:
        /// the run warns, its summary carries `diagnostic_only: true`, and the checkpoint's
        /// provenance records the same flag. Without this flag a family gap stays a hard refusal.
        /// The `allow_open_gates` input of `docs/ci/github-actions-train.yml` sets it for the
        /// pre-flight of the 3080 Ti GPU lane.
        #[arg(long)]
        allow_open_gates: bool,
    },
    /// Evaluate an MLP checkpoint and emit a JSON-lines log plus a clear-rate summary.
    EvalMlp {
        /// MLP checkpoint produced by `train-mlp`.
        #[arg(long)]
        policy: PathBuf,
        #[arg(long, default_value = "easy")]
        difficulty: String,
        /// Episode mode: keep it equal to the `--mode` the checkpoint was trained under. `isekai`
        /// needs a difficulty of 지옥 (`hell`) or above.
        #[arg(long, default_value = "off")]
        mode: String,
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
        /// `argmax` (the deterministic policy), `sample`, or `both` (argmax first, then the sampled
        /// band beside it). `both` is how one call separates a greedy collapse from the policy's
        /// skill; the argmax band stays the promotion number.
        #[arg(long, default_value = "argmax")]
        selection: String,
        /// Record each episode's action tokens in the log.
        #[arg(long)]
        keep_actions: bool,
        /// JSON-lines log destination; stdout when omitted.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Diagnostic for the observation audit (design doc 9-2): play an MLP checkpoint greedily on a
    /// band and write one JSON line per policy decision with the value forecast `V`, the episode's
    /// final return `R` and a fixed set of simulator scalars read from the observation the policy
    /// saw. Nothing trains; the scalars are candidates, not features.
    ValueProbe {
        #[arg(long)]
        policy: PathBuf,
        #[arg(long, default_value = "hard")]
        difficulty: String,
        #[arg(long, default_value = "off")]
        mode: String,
        /// The confirm band by default; must sit inside the train or model-selection split.
        #[arg(long, default_value_t = 2600)]
        seed_start: u64,
        #[arg(long, default_value_t = 200)]
        episodes: usize,
        #[arg(long, default_value_t = 2500)]
        max_steps: usize,
        #[arg(long, default_value_t = DEFAULT_THREADS)]
        threads: usize,
        #[arg(long)]
        out: PathBuf,
    },
    /// Compare two `eval-mlp` logs seed by seed: a paired McNemar test on the unit-count-0 clears
    /// and the 95% interval of the clear-rate difference (`b - a`). Only seeds both logs played
    /// are compared (`docs/design/2026-11-23-honest-eval-pipeline.md` 5).
    CompareEvals {
        /// The baseline `eval-mlp` JSON-lines log.
        #[arg(long)]
        a: PathBuf,
        /// The candidate `eval-mlp` JSON-lines log.
        #[arg(long)]
        b: PathBuf,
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
