# CI and the self-hosted runner

Two pure-Rust workflows live in this directory:

| File | Where it runs | What it does |
|---|---|---|
| `github-actions-ci.yml` | GitHub-hosted `ubuntu-latest` | `cargo test --workspace --locked --no-fail-fast` on every push and pull request |
| `github-actions-train.yml` | a **self-hosted Windows runner** on your own PC | `cargo test --workspace --locked`, then `cargo run --release -p or-ordr-cli -- train` with the inputs you pick, then the holdout `eval`, and uploads the checkpoint and logs as an artifact |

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
git mv docs/ci/github-actions-ci.yml    .github/workflows/ci.yml
git mv docs/ci/github-actions-train.yml .github/workflows/train.yml
git commit -m "Run the test suite and the training loop in Actions"
git push
```

Or, in the web UI: **Add file → Create new file**, name it `.github/workflows/train.yml`, and paste
the file's contents. Either way, keep the copy in `docs/ci/` in step with what is installed, so the
workflow stays reviewable in the pull request that changed it.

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
| `command` | `train` | `train` (pure RL from the zero policy) or `train-bc` (behaviour-clone the committed clear-replay corpus). The inputs below marked *train-bc only* are ignored by `train`, and the ones `train-bc` does not read (`algorithm`, `seed_start`, `episodes`, `generations`, `passes`, `threads`, `prior_log`) are ignored by it |
| `difficulty` | `easy` | `easy` … `nightmare` |
| `algorithm` | `cem` | `cem` learns from the zero policy; `reinforce` needs a non-zero starting signal and is for diagnosis |
| `replays` | `../replays/nightmare_isekai_clears` | *train-bc only*: the `.w3g` corpus, as a path inside the checkout |
| `mode` | `isekai` | *train-bc only*: the episode mode the corpus was recorded in. Keep it equal to the mode the clone will be measured in |
| `bc_epochs` | `4` | *train-bc only*: passes over the replay corpus |
| `allow_open_gates` | `false` | *train-bc only*: run as a **diagnostic** although the fidelity families are not all full (`--allow-open-gates`). The run then warns loudly, its summary carries `diagnostic_only: true`, and the checkpoint is not promotion evidence. Leave it off unless you know you want a diagnostic |
| `episodes` | `20` | episodes per pass |
| `generations` | `30` | CEM generations (`reinforce` ignores it) |
| `passes` | `3` | passes over the episode set |
| `seed_start` | `2000` | training seeds. `3000..=3019` is the holdout and `0..300`, `500..700`, `10000..10300` are refused, so leave this at the default unless you know why you are moving it |
| `threads` | `16` | rollout threads |
| `max_steps` | `2500` | step cap per episode |
| `prior_log` | empty | **required for any difficulty above `easy`**: a repo-relative path to a passing evaluation log of the previous stage. The promotion gate refuses `normal` and up without it (`PriorStageNotPassed`), by design |
| `evaluate` | `true` | also run `eval --selection argmax` on the checkpoint |
| `eval_seed_start` | `4000` | `4000` is the model-selection split (`4000..4019`). `3000` is the **final holdout** (`3000..3019`): the contract reads it once per promotion decision, so pick it only when this run is that decision |

The promotion gate is not a formality: `easy` trains from nothing, and every stage above it needs
proof that the stage below cleared its holdout. To train `normal`, first run this workflow on `easy`
with `evaluate` on and `eval_seed_start` at `3000`, download `eval-easy.jsonl`, put it in the
runner's checkout (or commit it), and pass its path as `prior_log`. Ordinary runs should leave
`eval_seed_start` at `4000` and read the holdout only when the question really is "does this stage
promote".

When it finishes, the run page's **Artifacts** section holds `ord-lab-train-<run number>` with:

- `train-<difficulty>-<algorithm>.json` — the policy checkpoint
- `train-<difficulty>-<algorithm>.log` — the training output, verbatim
- `train-bc-<difficulty>.json` / `train-bc-<difficulty>.log` / `train-bc-<difficulty>-report.json` —
  the BC clone's checkpoint, its verbatim output and its per-epoch report, when `command` was
  `train-bc`
- `eval-<difficulty>.jsonl` / `eval-<difficulty>.log` — per-episode rows and the eval output, when
  `evaluate` was on

Download the artifact and pass the checkpoint back to `cargo run -p or-ordr-cli -- eval --policy
<file>` or `--episode --policy <file>` locally; checkpoints are plain JSON and the schema hash is
recorded next to the weights.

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
