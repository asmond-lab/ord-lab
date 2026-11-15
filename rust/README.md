# ord-lab Rust workspace

Synchronous simulator and learner for the ord-lab map, in pure Rust. The workspace is the whole
implementation: the map's rules, the JASS semantics they run on, the learner, and the CLI. The
frozen JSON fixtures under `oracle/` are the parity authority for the map rounds they recorded.

## Build and check

Run from `rust/`:

```sh
cargo build --workspace
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo fmt --all -- --check
```

The toolchain is pinned by `rust-toolchain.toml` (1.93.1, MSVC target). `Cargo.lock` is committed;
every dependency is pinned with an exact `=` version in the workspace manifest.

## Audit

Every rule the port encodes carries a citation into the recovered map script:

```sh
cargo run -p or-ordr-cli -- audit
cargo run -p or-ordr-cli -- audit --script ../waves/ordr-2331-rules/unpack/war3map-recovered.j
cargo run -p or-ordr-cli -- audit --rules my-rules.json
```

The default script path is relative to `rust/`. `--rules` takes a JSON array of
`{"text": "...", "cites": [{"source": "...", "line": 4117, "snippet": "..."}]}`. The command
exits non-zero if any cited line no longer contains its snippet.

## Golden fixtures

`oracle/golden.json` and `oracle/golden_actions.json` are the frozen record of the original oracle's
behaviour, and they are replayed by the Rust simulator on every test run:

```sh
cargo run -p or-ordr-cli -- golden-episodes        # five layer3 episodes, every round snapshot
cargo run -p or-ordr-cli -- golden-actions         # layer4 action-coverage episodes
cargo run -p or-ordr-cli -- diff --expected a.json --actual b.json
cargo run -p or-ordr-cli -- golden --seed 1 --out golden-1.json
```

`golden-episodes` and `golden-actions` compare against the frozen files and fail on any divergence.
`golden` emits a new fixture in the same shape for one seed; its `meta.source_sha256` block names the
old Python oracle's port surface and records `null` for each of them, because those sources are no
longer in the repository.

## Layout

```
crates/or-ordr-core/   simulator: JASS semantics, shared-OI stream, citations, map rules, env
crates/or-ordr-learn/  linear softmax policy, CEM, REINFORCE, BC, six-stage curriculum
crates/or-ordr-mlp/    MLP policy/value net: BC pretraining + PPO, CPU rollouts, WGPU updates
crates/or-ordr-cli/    audit, golden, diff, episode, train, eval, play, status,
                       replay-timeline, train-bc, train-mlp, eval-mlp
crates/replay-probe/   .w3g replay order tallies and timeline extraction (w3grs)
oracle/                frozen golden fixtures (JSON) and their provenance notes
notes/                 FOUNDATION, spell-layer, and scope-gap notes
```

Nothing outside `rust/` is written by this workspace; `waves/` and `replays/` are read-only inputs.

## Replay behaviour cloning (BC)

`replays/nightmare_isekai_clears/` holds fifteen real Nightmare(이세계) clears. A replay cannot be
replayed step by step here (the map reads the engine RNG and a `.w3g` carries no seed), but its
order log is time-stamped, so it can supervise the same linear policy the RL path trains. The
pipeline is three commands:

```sh
# 1. what the corpus actually ordered, bucketed on the map's own round clock
cargo run -p or-ordr-cli -- replay-timeline \
  --replays ../replays/nightmare_isekai_clears --out logs/bc_timeline.json

# 2. behaviour-clone from zero: softmax cross-entropy on those round buckets
cargo run --release -p or-ordr-cli -- train-bc \
  --replays ../replays/nightmare_isekai_clears --epochs 8 --out logs/bc_easy.json

# 3. score the clone on the holdout exactly as any other policy is scored
cargo run --release -p or-ordr-cli -- eval --difficulty easy \
  --seed-start 3000 --episodes 20 --policy logs/bc_easy.json

# optional: continue the clone with REINFORCE on the train seeds
cargo run --release -p or-ordr-cli -- train-bc-ft \
  --checkpoint logs/bc_easy.json --passes 3 --out logs/bc_easy_ft.json
```

How the label is formed, and why this is not a shaped reward:

- **Round bucket.** `episode.rs::round_seconds` is the map's clock (35 s per round, 60 s on the boss
  rounds that are multiples of ten), so a command time maps to the round the clearer was playing.
  Each round's orders are counted and ranked, and its first-appearance order is kept as the round's
  priority sequence.
- **Label.** At a simulator decision the observation gives the round; the corpus gives that round's
  ranked orders; the orders are mapped to action tokens (`OrderMap`, §`or-ordr-learn/src/bc.rs`) and
  the highest-ranked token that is legal *right now* is the label. A round the corpus never reached
  falls back to the nearest recorded round inside `--bucket-window`, then to the corpus-wide bucket.
- **Update.** `dL/dw = sum_i (p_i - y_i) * phi_i` for the legal rows, applied as a gradient-descent
  step. The supervision is a recorded order, not a hand-written preference and not a reward term:
  the return is never read.
- **What is untouched.** `train` still starts from the zero policy, CEM still refuses an initial
  mean, and the training reward is still the map's win/loss only (`tests/learning_contract.rs`).
  `train` has no flag that loads a BC checkpoint; the BC entry points are separate subcommands, and
  a BC checkpoint is a plain policy JSON so `eval --policy` scores it without a second loader.

`--order-map path.json` (an object of `{"rawcode": "action token"}`) extends the order table, which
is how an unmapped rawcode gets covered without a rebuild: `train-bc` and `replay-timeline` print the
unmapped orders with their corpus counts. On the committed corpus 97.9 % of orders (9,895 of 10,111)
already map to an action; the rest are `H0AO`..`H0AU`, items the port has no handler for. See
`notes/REPLAY_BC_20261115.md` for the measured table and for the single gate that still stops a BC
run from producing a clear rate: `audit::require_eval_ready` refuses `easy` (3 families not full),
exactly as it refuses `train`.

## Neural lane (GPU MLP + PPO)

`crates/or-ordr-mlp` is a second learner beside the linear one: a 1043 -> 128 -> 64 -> 1 MLP with a
value head, behaviour cloning from an action log, and PPO, with rollouts on the CPU (`--threads`) and
gradient updates on the GPU. It shares the linear lane's `feature_vector`, its reward (the map's
win/loss only) and its seed and difficulty gates, and it never reads or writes a linear checkpoint.

```sh
cargo run -p or-ordr-cli -- train-mlp --difficulty easy --updates 50 --device auto --out mlp.json
cargo run -p or-ordr-cli -- eval-mlp --policy mlp.json --seed-start 3000 --episodes 20 --selection argmax
```

`--device auto` uses the RTX 3080 Ti through WGPU (Vulkan/DX12, no CUDA Toolkit) and falls back to
the pure-Rust `NdArray` backend when no adapter answers, which is what CI and the unit tests run on.
Full design, PPO objective and checkpoint format: `notes/GPU_MLP_PPO_20261115.md`.

The two BC entries are different tools and do not share a checkpoint: `train-bc` clones the linear
policy from a `.w3g` order corpus (session A), `train-mlp --bc-dataset` warm-starts the MLP from a
JSON-lines action log (session B, see `--dump-actions`).

## Dependency policy

No async runtime, no `rand`, no `ndarray`. The RNG is the map's own LCG, hand-written, because a
differently-seeded stream anywhere breaks parity with the frozen fixtures. Allowed crates are
`serde` + `serde_json`, `clap`, and `thiserror`, pinned exactly.

Two documented exceptions, each confined to one crate:

- `w3grs` stays inside `crates/replay-probe/`: that crate reads a `.w3g` replay and nothing else
  does. The learner takes extracted orders (`ReplayOrder`) and never a parser dependency, and
  `or-ordr-cli` depends on `replay-probe`'s library for `replay-timeline`/`train-bc`, so the parser
  cannot leak into `or-ordr-core` or `or-ordr-learn`.
- `burn` (`=0.21.0`, `default-features = false`, features `std`, `ndarray`, `wgpu`, `autodiff`) for
  the neural lane. It is the only way to reach the GPU from pure Rust without a CUDA Toolkit, and it
  is confined to `or-ordr-mlp`: the simulator, the linear learner, the BC pipeline and their parity
  tests do not depend on it. `burn` keeps its own RNG for weight initialisation; nothing in this
  workspace's parity paths consumes it.

## Fidelity notes

- `jass.rs` reproduces Blizzard.j's `ModuloInteger`, including the negative-remainder guard.
- `rng.rs` reproduces `Mto(lo,hi)` and notes the map's short orbit (62,856 states from seed 1:
  25,134-step tail, 37,722-state cycle).
- `rng::mto_from_oi` evaluates the quotient in `f64` to match the frozen `oracle/golden.json`
  values. The engine itself uses single-precision reals; the width question is a tracked fidelity
  item, not settled here.
