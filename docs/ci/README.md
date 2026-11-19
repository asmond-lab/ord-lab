# CI and the self-hosted runner

Two pure-Rust workflows live in this directory:

| File | Where it runs | What it does |
|---|---|---|
| `github-actions-ci.yml` | GitHub-hosted `ubuntu-latest` | `cargo test --workspace --locked --no-fail-fast` on every push and pull request |
| `github-actions-train.yml` | a **self-hosted Windows runner** on your own PC | `cargo test --workspace --locked`, then the learner(s) with the inputs you pick — `train` (linear, CEM/REINFORCE), `train-bc` (replay clone), `train-mlp` (neural lane, PPO with GPU updates), or `train-bc-then-mlp` (clone, warm-start the neural lane on that clone, then score it, all in one job) — then the `eval` / `eval-mlp` measurement on the band you pick, and uploads the checkpoints, the dataset and the logs as an artifact |

Neither workflow runs Python. There is no Python left in the repository: the simulator, the learner,
the CLI, the replay probe and the CI itself are Rust.

## Why they are here and not in `.github/workflows/`

The GitHub App that commits to this repository does not hold the `workflows` permission, and GitHub
refuses any push that creates or updates a workflow file without it:

```
! [remote rejected] feat/improve-learner-and-ci -> feat/improve-learner-and-ci
  (refusing to allow a GitHub App to create or update workflow `.github/workflows/ci.yml`
   without `workflows` permission)
error: failed to push some refs to 'https://github.com/asmond-lab/ord-lab.git'
```

So the files are authored here, and installed into place by an account that may write workflows —
your own machine's git identity, or the GitHub web UI. Grants are not needed for that; a normal
push from your PC is enough.

### Installing a workflow

```sh
mkdir -p .github/workflows
cp docs/ci/github-actions-train.yml .github/workflows/train.yml
git add .github/workflows/train.yml
git commit -m "Update the training workflow from docs/ci"
git push
```

`cp`, not `git mv`: the copy under `docs/ci/` stays, so the installed workflow and the one a pull
request can review remain the same file. (`.github/workflows/ci.yml` came in the same way and has no
counterpart here any more.)

Or, in the web UI: **Add file → Create new file**, name it `.github/workflows/train.yml`, and paste
the file's contents. Either way, keep the copy in `docs/ci/` in step with what is installed, so the
workflow stays reviewable in the pull request that changed it. To update a lane the GitHub App
already authored — the case for `train-mlp` — that one `cp` plus a push from your own PC is all it
takes; the App itself must not be the one pushing a workflow file.

### The 25-input limit

GitHub accepts at most **25** `workflow_dispatch` inputs. A file with more does not load at all: the
Actions list shows it under its path (`.github/workflows/train.yml`) instead of its `name`, no job is
created for a push that touches it, and a dispatch from the web UI is refused with
`maxProperties: got 26, want 25`. Commit `8f90ac1` added two inputs (`bc_ability_orders`,
`bc_army_orders`) to the 24 the form had and produced exactly that.

So a preference that no run would sensibly turn *off* is a flag in the script, not an input. The two
that were removed are back as fixed flags on the `train-bc` half:

- `--ability-orders` — the command-card presses the map's own handlers name (`A05D` search, `A09G`/
  `A0BA`/`A0B8` the three sales, `AG01` dig, `A0KQ` the chest, `A082` the KC trait cast), 2,289 of the
  corpus' 18,763 presses.
- `--army-orders` — the player's own unit orders, 3,982 of the corpus' 40,019 numeric records
  (`holdposition`/`stop` as themselves, a ground `smart` click within 100 units of one of the four army
  order points as `smart:<region>`). Those are **movement** rows: read only where no purchase, research
  or ability row is legal, so they can add labels but never change one.

Both stay opt-in in the CLI, so a bare `cargo run … train-bc` still reads the 10,111-order table; this
workflow is where the wider corpus is what a run is for. The form carries **24** inputs, one of them
room for the next knob — count them before adding one:

```sh
grep -c '^      [a-z_]*:$' docs/ci/github-actions-train.yml
```

## Installing the runner on a Windows PC

The runner is the machine that actually builds and trains, so it needs the same toolchain a local
`cargo` run needs: **git**, **Rust 1.93.1 via rustup**, and the **Visual Studio Build Tools** (MSVC
linker). Give it disk space — `rust/target` for a release build is several GB.

1. Open <https://github.com/asmond-lab/ord-lab/settings/actions/runners/new> and choose
   **Windows** / **x64**.
2. The page shows a download block pinned to the current runner version. **Copy it as-is** (the
   version number changes with every runner release, so this document does not repeat it). It is
   roughly:

   ```powershell
   mkdir actions-runner; cd actions-runner
   # copy the exact Invoke-WebRequest line from the page (version-pinned .zip)
   Add-Type -AssemblyName System.IO.Compression.FileSystem
   [System.IO.Compression.ZipFile]::ExtractToDirectory("$PWD/actions-runner-win-x64-<version>.zip", "$PWD")
   ```

3. Register it. The page generates the token; it expires in an hour.

   ```powershell
   .\config.cmd --url https://github.com/asmond-lab/ord-lab --token <TOKEN>
   ```

   Accept the default runner name and the default label set — the train workflow targets
   `[self-hosted, Windows, X64]`, which is what a default Windows runner gets. If you add a custom
   label, change `runs-on` in `github-actions-train.yml` to match.

4. Start it. `.\run.cmd` runs it in the foreground, which is the right way to watch the first run.
   For a machine that should keep it running, register it as a service from an **elevated**
   PowerShell instead:

   ```powershell
   .\svc.cmd install
   .\svc.cmd start
   .\svc.cmd status
   ```

5. Back on the runners page, the runner shows as **Idle** with a green dot. If it stays **Offline**,
   the process is not running (or the token expired and `config.cmd` must be re-run).

The runner keeps its checkouts under `actions-runner\_work\ord-lab\ord-lab`. Deleting that folder is
always safe; the next run clones again.

## Running a training job

**Actions → Train (self-hosted) → Run workflow**, then pick:

| Input | Default | Notes |
|---|---|---|
| `command` | `train` | `train` (pure RL from the zero policy), `train-bc` (behaviour-clone the committed clear-replay corpus), `train-mlp` (PPO on the neural lane, gradient updates on the GPU) or `train-bc-then-mlp` (the clone, then the neural lane warm-started on the clone's play-through, then `eval-mlp` — see [The one-shot warm start](#the-one-shot-warm-start-train-bc-then-mlp)). The inputs below marked *train-bc only* / *train-mlp only* are ignored by the other lanes, and the ones `train-bc` does not read (`algorithm`, `seed_start`, `episodes`, `generations`, `passes`, `threads`, `prior_log`, `max_steps`) are ignored by it |
| `difficulty` | `easy` | `easy` … `nightmare`. The map offers its 이세계 toggle only from `hell` (지옥) up, so `--mode isekai` below it is refused ([the mode rule](#the-이세계-mode-is-a-지옥-difficulty-mode)) |
| `algorithm` | `cem` | `cem` learns from the zero policy; `reinforce` needs a non-zero starting signal and is for diagnosis |
| `replays` | `../replays/nightmare_isekai_clears` | *train-bc only*: the `.w3g` corpus, as a path inside the checkout |
| `mode` | `off` | the episode mode: `off` or `isekai`. `train-bc` records the corpus in it, `train-mlp` replays a `mlp_bc_dataset` in it and trains in it, `eval-mlp` measures in it — keep it equal across the whole run, or a dataset's tokens are no longer legal where they were recorded. `isekai` needs `difficulty` `hell` (지옥) or above ([the mode rule](#the-이세계-mode-is-a-지옥-difficulty-mode)) |
| `bc_epochs` | `4` | passes over the corpus the lane is cloning from: *train-bc*'s replay corpus (`train-bc --epochs`), and — when the neural lane runs with a warm start, i.e. `train-mlp` with `mlp_bc_dataset` or the second half of `train-bc-then-mlp` — that dataset too (`train-mlp --bc-epochs`, whose CLI default is `3`). One number for both halves, because they are the same act on the same corpus |
| `allow_open_gates` | `false` | *train-bc and train-mlp*: run as a **diagnostic** although the fidelity families are not all full (`--allow-open-gates`). The run then warns loudly, its summary carries `diagnostic_only: true` (and a `train-mlp` checkpoint records the same flag in its provenance), and the checkpoint is not promotion evidence. Leave it off unless you know you want a diagnostic |
| `device` | `auto` | *train-mlp only*: `auto` uses the RTX 3080 Ti when WGPU answers and falls back to the CPU; `gpu` **refuses** instead of falling back, which is how you prove the GPU is the thing training; `cpu` never probes. The log prints the resolved device and adapter |
| `mlp_updates` | `50` | *train-mlp only*: PPO updates; each one collects `mlp_episodes_per_update` fresh episodes |
| `mlp_episodes_per_update` | `4` | *train-mlp only*: episodes rolled out per update (the CPU fan-out width) |
| `mlp_epochs` | `4` | *train-mlp only*: passes over each collected batch |
| `mlp_max_steps` | `1200` | *train-mlp only*: step cap per episode, the lane's own default. It is lower than `train`'s `2500` on purpose: a capped episode is truncated and never trains |
| `mlp_bc_dataset` | empty | *train-mlp only*: optional warm start — a JSON-lines action log that an earlier `train-mlp --dump-actions` wrote (for example `train-mlp-easy-actions.jsonl` from a previous run's artifact), or `train-bc-<difficulty>-dataset.jsonl` from a `train-bc` run with `bc_dump_mlp_dataset` on. It must have been recorded in the same `mode`. `train-bc-then-mlp` ignores this input: it warm-starts on the dataset its own first half writes, and says so in the log |
| `bc_dump_mlp_dataset` | `false` | *train-bc only*: also write the clone's own play-through of the train seeds as `train-bc-<difficulty>-dataset.jsonl` — one JSON line per seed, with a `labels` mask so the decisions the corpus did not label (filler that only played a round) do not train. That file is the `mlp_bc_dataset` of the next `train-mlp` run — which has to be the *same job*, since `actions/checkout` starts every job on a clean workspace. `train-bc-then-mlp` always writes it |
| `mlp_init` | empty | *neural lanes only*: continue from an MLP checkpoint instead of the zero policy (or a fresh start), as a path **relative to the `rust/` working directory** — the rule `replays` already follows, so the kept starting point is `../checkpoints/easy-off-44219973651.json` (see `checkpoints/README.md`). The new checkpoint records `provenance.init_checkpoint` and keeps the BC lineage it inherited; with `mlp_bc_dataset` also set, the clone is replayed on top of that starting point. This is the lane's first genuine signal: a policy that wins some seeds still has a non-zero advantage under the map's +1/−1 reward, which a from-zero policy that loses every rollout does not |
| `mlp_dump_actions` | `false` | *train-mlp only*: also write the trained policy's own argmax play-through as `train-mlp-<difficulty>-actions.jsonl`, i.e. the `mlp_bc_dataset` of the next run |
| `episodes` | `20` | episodes per pass (`train-mlp`: train seeds cycled) |
| `generations` | `30` | CEM generations (`reinforce` ignores it) |
| `passes` | `3` | passes over the episode set |
| `seed_start` | `2000` | training seeds. `3000..=3019` is the holdout and `0..300`, `500..700`, `10000..10300` are refused, so leave this at the default unless you know why you are moving it |
| `threads` | `16` | rollout threads |
| `max_steps` | `2500` | *`train` only*: step cap per episode (`train-mlp` has `mlp_max_steps`) |
| `prior_log` | empty | **required for any difficulty above `easy`**: a repo-relative path to a passing evaluation log of the previous stage. The promotion gate refuses `normal` and up without it (`PriorStageNotPassed`), by design. `train` and `train-mlp` both read it, and it must be a **linear** `eval` log (`kind: "summary"`, the whole holdout `3000..3019`): the log verifier refuses an `eval-mlp` log, so the neural lane cannot yet serve as its own promotion evidence |
| `evaluate` | `true` | also score the checkpoint on `eval_seed_start`: `eval --selection argmax` for `train`, `eval-mlp --selection argmax` for `train-mlp` |
| `eval_seed_start` | `4000` | `4000` is the model-selection split (`4000..4019`). `3000` is the **final holdout** (`3000..3019`): the contract reads it once per promotion decision, so pick it only when this run is that decision |

As a `train-mlp` warm start's pass count, `bc_epochs` is passed explicitly (`--bc-epochs`) and not left
to the CLI default of `3`: run
[#44219973651](https://github.com/asmond-lab/ord-lab/actions/runs/44219973651) cloned the corpus 4
times and then cloned the clone's own dataset 3 times, although the form said 4 for the lane. A
`train-mlp` run with no warm start does not receive the flag at all.

#### The 이세계 mode is a 지옥 difficulty mode

The 이세계 toggle is part of the map's start-of-game screen, not a flag of this project: the map
refuses to switch it on until the host has picked a high enough difficulty, and ORDR 2.331 puts that
line at 지옥. `war3map-recovered.j` states it twice and both agree:

- `:17827-:17830`, the click handler `K1t` for the toggle bodies:
  `if Lp<4 then` → `지옥 난이도 이상에서만 모드를 선택할 수 있습니다.` → `return`. `Lp` is the map's
  difficulty (1 쉬움 … 4 지옥, 5 신, 6 악몽), so the toggle cannot be set below 지옥.
- `:25764-:25782`, the difficulty picker: after a difficulty is chosen, the whole toggle group is
  animated to `"Death"` when `Lp<4` and to `"Stand"` otherwise — 변질 (`Ps`, `u007`, `:28209`) and
  이세계 (`Ls`, `u00C`, `:28213`) together (the 연구소 unit `ms` is never created in this version).

The recorded ladder labels only the top two rungs `신(이세계)` / `악몽(이세계)`
(`or-ordr-learn/src/curriculum.rs`) because those are the rungs the 15 committed clears were played
on, not because the toggle is absent at 지옥. The simulator follows the script:
`or-ordr-core`'s `audit::ISEKAI_FROM` is `Difficulty::Hell`, and that one constant is where the
reading lives.

What that means for a run, in every lane that takes `mode`:

- `--mode isekai` with `--difficulty easy`, `normal` or `hard` is **refused** by the CLI
  (`refusing --mode isekai at 쉬움: the map cannot be in mode isekai at 쉬움 …`), by the core's
  `EpisodeConfig::validate`, and by the fidelity gate (`GateError::ModeNotSelectable`). Before this
  rule the workflow's defaults sent exactly that pair (`difficulty: easy` + `mode: isekai`) to the
  PC runner, i.e. a game the map cannot start.
- `hell`, `god` and `nightmare` accept the mode. The committed corpus
  (`replays/nightmare_isekai_clears/`, 15 clears) was played at **악몽 with the toggle on**, so the
  lane that clones it is `difficulty: nightmare` + `mode: isekai`. The form's defaults are the
  map-valid `easy` + `off` pair, because `train` (the default command) starts the curriculum at
  `easy`; set both inputs by hand for a clone of the isekai corpus.
- `mode: off` is admitted at all six difficulties: the `rp[2]` block and the `dx` branch it sets
  simply never run (`:5173-:5181`, `set dx=true` `:5180`).

The promotion gate is not a formality: `easy` trains from nothing, and every stage above it needs
proof that the stage below cleared its holdout. To train `normal`, first run this workflow on `easy`
with `evaluate` on and `eval_seed_start` at `3000`, download `eval-easy.jsonl`, put it in the
runner's checkout (or commit it), and pass its path as `prior_log`. Ordinary runs should leave
`eval_seed_start` at `4000` and read the holdout only when the question really is "does this stage
promote".

### The neural lane (`train-mlp`)

`train-mlp` is the GPU lane: a 1043 → 128 → 64 → 1 MLP with a value head, behaviour cloning as an
optional warm start, and PPO whose reward is still the map's win/loss only. The rollouts run on
`threads` CPU threads (`feature_vector` writes 1,043 numbers per legal action per decision, so a
rollout cannot be batched into one call); the minibatch forward/backward runs on `device` through
WGPU — Vulkan or DX12, no CUDA Toolkit. On the 3080 Ti the run's own `gpu:` line names the adapter
it picked, and `device: gpu` refuses rather than dropping to the CPU. Nothing is shared with the
linear lane: a `train-mlp` checkpoint (`kind: "ordr-mlp-policy-value-v1"`) is refused by
`eval --policy`, and a linear checkpoint is refused by `eval-mlp`. The PPO knobs the form does not
expose stay at the CLI defaults — Adam `1e-4` with the `0.02` KL valve, clip `0.2`, minibatch `128`,
value coefficient `0.5`, entropy `0.0` — and are changed in `or-ordr-cli` when a run needs different
ones. Each update prints its own line (and the run flushes it) as it finishes, so the log a cancelled
job leaves behind still holds its history, and each new best is written to
`train-mlp-<difficulty>-best.json` the moment it is scored rather than at the end of the run.

`eval-mlp` scores the checkpoint's deterministic policy: it takes `--selection argmax` (or `sample`),
defaults to `argmax`, and the workflow passes it explicitly on both eval paths, as it does for the
linear `eval`. That is not an input on purpose — the band is a model-selection band, so measuring the
softmax draw instead would answer a different question, and the `sample` option stays a local choice.

**The gate.** `train-mlp` runs the same `require_family_gaps` as `train`, in the same order. With a
fidelity family open — `advance`, `story_portal` and `trait`, at every difficulty with 이세계 mode
off — the default run refuses before its first step, exactly as `train` does.

`allow_open_gates` is the one labelled exception, on `train-bc` and on `train-mlp`:
`--allow-open-gates` turns the refusal into a diagnostic. The run warns on stderr with the open
family names, its `summary` line carries `diagnostic_only: true` and the gap list, and (for the
neural lane) the checkpoint's `provenance.diagnostic_only` records it, so a checkpoint produced
against an incomplete simulator cannot be read later as promotion evidence. Nothing else changes:
same seeds, same ordering gate, same win/loss reward. It exists so the 3080 Ti lane can be
pre-flighted end to end — GPU adapter, rollout fan-out, checkpoint round trip — before the spell
layer closes those three families.

Two honest limits to know before relying on its numbers:

- **`eval-mlp` is not promotion evidence.** It takes no `prior_log`, and the ordering gate reads only
a linear `eval` log (`kind: "summary"` over the whole holdout), so a stage promoted by the neural
lane still needs a linear `eval` holdout log as the prior for the stage above it.
- **A capped episode does not train.** An episode that hits `mlp_max_steps` is truncated, has no map
outcome, and none of its decisions enter a gradient, so a run whose episodes mostly hit the cap
learns almost nothing. `1200` is the lane's default; raise it only with a reason.

When it finishes, the run page's **Artifacts** section holds `ord-lab-train-<run number>` with:

- `train-<difficulty>-<algorithm>.json` — the policy checkpoint
- `train-<difficulty>-<algorithm>.log` — the training output, verbatim
- `train-bc-<difficulty>.json` / `train-bc-<difficulty>.log` / `train-bc-<difficulty>-report.json` —
  the BC clone's checkpoint, its verbatim output and its per-epoch report, when `command` was
  `train-bc` or `train-bc-then-mlp`
- `train-bc-<difficulty>-dataset.jsonl` — the clone's play-through in the neural lane's action-log
  format, when `bc_dump_mlp_dataset` was on or the command was `train-bc-then-mlp`
- `train-mlp-<difficulty>.json` / `train-mlp-<difficulty>.log` — the neural lane's checkpoint
  (`kind: "ordr-mlp-policy-value-v1"`, which no other lane can load) and its verbatim output, when
  `command` was `train-mlp`
- `train-mlp-<difficulty>-actions.jsonl` — the trained policy's own play-through, when
  `mlp_dump_actions` was on
- `eval-<difficulty>.jsonl` / `eval-<difficulty>.log` — per-episode rows and the eval output, when
  `evaluate` was on
- `eval-mlp-<difficulty>.jsonl` / `eval-mlp-<difficulty>.log` — the same for a neural checkpoint,
  whose rows carry `kind: "mlp-episode"` / `mlp-summary`

Download the artifact and pass the checkpoint back to `cargo run -p or-ordr-cli -- eval --policy
<file>` (or `eval-mlp --policy <file>` for a `train-mlp` checkpoint, or `--episode --policy <file>`)
locally; checkpoints are plain JSON and the schema hash is recorded next to the weights.

### The one-shot warm start (`train-bc-then-mlp`)

The first GPU pre-flights showed what the neural lane was missing: a freshly initialised MLP puts
almost all of its mass on one token. In run
[#44173035332](https://github.com/asmond-lab/ord-lab/actions/runs/44173035332) (its artifact holds
`train-mlp-easy-actions.jsonl`), the argmax chose `noop` on 23,130 of 23,210 decisions (99.66%),
`eval-mlp` cleared 0/20 seeds, and 15 PPO updates moved `|theta|` from 11.594 to 11.693 — there was
nothing for the gradient to follow. What moves a policy off that token is recorded play, and the replay clone
produces exactly that. `command: train-bc-then-mlp` produces it and consumes it in one job:

1. `train-bc --replays … --difficulty … --mode … --epochs … --seed-start … --episodes … --out train-bc-<difficulty>.json --report … --dump-mlp-dataset train-bc-<difficulty>-dataset.jsonl`
   — clone the linear policy from the `.w3g` corpus, then play the train seeds out and write the
   sequences in the neural lane's action-log format.
2. `train-mlp --bc-dataset train-bc-<difficulty>-dataset.jsonl --bc-epochs <bc_epochs> … --device gpu`
   — behaviour-clone the MLP on those sequences (the warm start, over the same pass count the clone
   itself used), then run the PPO updates from that checkpoint.
3. `eval-mlp --policy train-mlp-<difficulty>.json --selection argmax` — score the result on
   `eval_seed_start`, exactly as a plain `train-mlp` run is scored.

**Why one job and not two runs.** `actions/checkout` starts every job on a clean workspace
(`git clean -ffdx`), and `--bc-dataset` only accepts a path inside the checkout, so a dataset written
by one run is gone before the next one starts — this is what blocked the two-run warm-start
comparison in the pre-flight. Inside one job the file never leaves `rust/`.

**The two halves cannot drift.** Both read the same `difficulty`, `mode`, `seed_start` and
`episodes`, so the dataset was recorded in the mode it is replayed in (`train-mlp` refuses a dataset
whose recorded mode disagrees, and counts — with a warning — any episode whose tokens stopped being
legal on this build as `skipped`), and it covers the same band and the same train seeds the PPO run
cycles.

**Inputs.** `evaluate` behaves as usual. `mlp_bc_dataset` is ignored, and the log says so, because
the lane has its own warm start; `mlp_dump_actions` still works and writes the trained policy's own
play-through, so a later run can warm-start from *that*. `bc_epochs` feeds both halves: the clone's
passes over the replay corpus and the MLP's passes over the clone's dataset. `allow_open_gates` is
passed to both halves, so the whole lane can be pre-flighted as a labelled diagnostic while fidelity
families are open — and the `train-bc` half needs it just as much as the neural half does.

**What comes back.** The artifact holds both checkpoints (`train-bc-<difficulty>.json`,
`train-mlp-<difficulty>.json`), both logs, the BC report, the dataset
(`train-bc-<difficulty>-dataset.jsonl`) and the `eval-mlp` log and rows. The `train-mlp` summary line
records the warm start as `bc_warm_start` — the dataset path, episodes, target and filler decisions,
skipped episodes, and the cross-entropy it reached — so a reader of the log can tell a run that began
on the clone's play-through from one that began on nothing.

**Cost.** It is the two lanes one after another: the `train-bc` half is the corpus clone plus one
play-through of `episodes` seeds, the `train-mlp` half is the PPO run (a 15-update run took 3 m 25 s
of a 9 m job on the 3080 Ti). Budget for the sum, and note the job timeout is 240 minutes. The
`episodes` input sizes both the export and the neural lane's seed cycle, which is why the one-shot
lane passes it to `train-bc` where the `train-bc` lane leaves the CLI default (8).

## What the ubuntu workflow runs

`cargo test --workspace --locked --no-fail-fast` from `rust/`, on the `rust-toolchain.toml` pin
(1.93.1). It builds and runs everything the default feature set contains: the learning contract
(`tests/learning_contract.rs`), the evaluation contract, the curriculum gates, the map citation
checks, and the spell-layer pins. The map unpack it needs is committed
(`waves/ordr-2331-rules/unpack`), so the corpus-dependent tests run rather than skipping:
`citation_parity` walks up from the crate directory to find it, the same path a local run uses.

## When a run fails

- **`cargo is not on PATH`** — install rustup on the runner machine, then
  `rustup toolchain install 1.93.1`. The workflow checks this before it does anything expensive.
- **`No runner matching the specified labels`** — the job waits for a label set that no runner has.
  Check the labels on <https://github.com/asmond-lab/ord-lab/settings/actions/runners> against
  `runs-on` in `github-actions-train.yml`.
- **Tests fail on the runner but pass locally** — the runner checks out the ref the workflow ran on.
  A local `main` that is ahead of `origin/main` is the usual cause.
- **The job hangs on the first step** — the runner service is running as a different user than the
  one that installed Rust, so `cargo` is not on its `PATH`. Re-run `config.cmd` (or `svc.cmd
  install`) from the account that owns the toolchain.
