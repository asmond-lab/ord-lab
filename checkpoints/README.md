# Checkpoints kept as starting points

A checkpoint here is not evidence and not a promotion record: it is a *starting point* a run may
continue from (`train-mlp --init <path>`, the workflow's `mlp_init` input). Keeping it in the tree
is what lets a self-hosted run read it at all — `actions/checkout` cleans the workspace
(`git clean -ffdx`) before every job, so a file dropped on the runner by hand is gone by the time
`train-mlp` runs.

`checkpoints/easy-off-44219973651.json` — `train-mlp`, 쉬움/`off`, 50 updates, trained from the zero
policy (no BC warm start), run
[`44219973651`](https://github.com/asmond-lab/ord-lab/actions/runs/44219973651) on 2026-11-18. It is
the strongest 이지/`off` policy the lane has produced and the first one that wins: with the stall
rules merged in PR #77 (`51cf8e0`) it scores **6/20 clear, 6/20 win, 37.9 mean rounds** on the
model-selection band (seeds 4000–4019, `--selection argmax --max-steps 6000`), with 5.6% of its
argmax decisions in the 창고 family (`warehouse:store`/`take` 750/1,294) and 2,358 decisions per
episode. Before PR #77 the same file scored 3/20 clear, 36.6 rounds, 15.7% 창고 — the store→take
round trip was what held it back. Its `provenance` carries no `mode` (the field arrived with PR
#77's `serde(default)`), which reads as `off`.

The measurement behind those numbers is `wh-loop/REPORT.md` in the working copy of the session that
merged PR #77; the eval logs are `prev-cap-argmax.jsonl` (this file, 6/20) and
`baseline-argmax.jsonl` (the same file before the fix, 3/20).

**Re-measured 2026-11-19 (PR #86, `998ac3da`): `4/20` clear, 4/20 win, 37.5 mean rounds.** PR #86
makes a stage that falls *inside* a tick's army loop end that tick's story phase — the map's own rule
(`ordr/episode.py:2348-2352`, `:2374`, at most one stage falls per tick), which the loop used to
apply only to a completion its direct hit reported, so a stage the body's damage event or a stage-side
proc finished let the rest of the army hit the next stage in the same tick. The old 6/20 is
reproducible byte for byte on a tree without that guard (run
[`44471298329`](https://github.com/asmond-lab/ord-lab/actions/runs/44471298329) on `ac0bbe6`: 6/20,
37.9 rounds, 36,882 free-action steps of which 31,302 are the 창고 store/take round trip), so the two
clears are the rule, not the rollout and update cost work of PR #83/#84. **4/20 is the number to
beat**; a `-best` that does not exceed it is not a better starting point.

The first batch from this file on the optimized lane (run
[`44467378890`](https://github.com/asmond-lab/ord-lab/actions/runs/44467378890): 16 episodes per
update, 40 updates, 640 episodes in 23 min 12 s on the RTX 3080 Ti) did not beat it: the best-scoring
weights were update 0 itself, and the selection band slid 4 → 2 → 2 → 2 → 0/20, with the KL valve
(0.02) never reached (`kl` 0.0007–0.0087). Its `-best` artifact is this file's weights unchanged, so
nothing was kept from it.

The second batch, twice the size and on the split batch (run
[`44482450381`](https://github.com/asmond-lab/ord-lab/actions/runs/44482450381), `main` `57a4f69`
with PR #88/#89): 32 episodes per update × 40 updates = **1,280 episodes in 44 min 52 s** on the same
card, `--threads 32`, `--lr` at the CLI default `1e-4`. It did not beat it either, and the numbers say
why better than the score does: the selection band slid **4 → 2 → 3 → 0 → 0/20** (37.5 → 32.7 mean
rounds), the rollouts' own wins per 10 updates fell block by block (30 of 320 episodes → 27 → 16 →
13, i.e. 9.4% down to 4.1%) while their mean rounds fell 35.1 → 26.4, and `|θ|` travelled 20.70 →
24.75 (**+19.6%**) over the
40 updates. `kl` stayed at 0.001–0.010, a fifth to a half of the valve, so no single update pushed
hard — the drift is the accumulation of 47,444 optimizer steps, and the policy was reading its own
start as 4/20 while the batch it collected was mostly losses. `pad=` fell to 0.0046 mean (0.0107 on
the 640-episode batch, PR #85/#88) and `train_s` scaled with decisions (2.11× for 2.07× the
decisions), so the optimization work is in the numbers; the learning signal is what is missing. Its
`-best` artifact is again this file's weights unchanged (provenance `best_update: 0`).

That makes the next step a step size, not a batch: **`--lr 5e-5`** (the workflow's `mlp_lr` input)
halves the distance the same number of optimizer steps can travel, to roughly +10% over 40 updates.
The file to keep from that run is its `-best` only if it beats 4/20 — the run emits what it scored,
so a `-best` at 4/20 means nothing moved.

**Updated 2026-11-20 (`14/20` clear / `70.0%`, `14/20` win, `40.15` mean rounds — PR #95):** Fixing two root causes doubled the selection-band clear rate in a single 30-update run (`exp7_mc_gae1`, 480 episodes, 0 truncations, RTX 3080 Ti):
1. `LoopWatch` (`stall.rs`) now requires `held_wisps == 0` before launching a round-ending `hidden:*` raid and caps each `hidden:<target>` at `MAX_HIDDEN_RAIDS_PER_TARGET = 1`, eliminating the 25-round `hidden:door` skip loop (`6/20 -> 8/20`, `11/20` wins, `39.6` mean rounds before retraining).
2. Switching long-horizon (`~1,100`-step sparse-reward) PPO from `gae_lambda = 0.95` (which decayed terminal returns by `0.95^1000 ≈ 0`, amplifying untrained value-head differences `std ≈ 0.08`) to **exact Monte Carlo (`--gae-lambda 1.0`, `adv_std ≈ 0.73`)** with Update-0 SIL pre-seeding (`--sil-top-k 32 --sil-steps 16`), update-varied rollout RNG seeds, and Best-Ratchet Rollback drove `4000..=4019` argmax from `8/20` → `13/20` (update 2, `14/20` wins, `40.4` mean rounds) → **`14/20` unit-count-0 clears (`70.0%`), `14/20` wins, `40.15` mean rounds** (update 22, sampled batches up to `10/16 = 62.5%` wins). `checkpoints/easy-off-44219973651.json` now holds those `14/20` weights (`provenance.best_update: 22`).

**Previous 2026-11-20 (`6/20` clear, `8/20` win, `38.1` mean rounds — PR #94):** With on-policy `LoopWatch` action filtering during sampled rollouts (plus per-round positioning caps `MAX_ROUND_POSITION_ORDERS = 8`), truncated-episode depth grading, GAE (`γ = 1.0`, `λ = 0.95`), and Self-Imitation Learning (`EliteBuffer`, `--sil-top-k 16 --sil-steps 4`), truncations fell from 85–97% to **0.0%** (`0/400` across 25 updates on the RTX 3080 Ti) and the selection-band score climbed from `2/20` (the old file re-measured under `Q004..Q006` `dealt.opo` quest parity) → `4/20` (after 10 updates at `--lr 3e-5` on seeds `2000..2031`) → `6/20` clear, `8/20` win, `38.1` mean rounds (update 5 of 15 on seeds `2032..2095`).

A `train-mlp` run now writes two more files beside its checkpoint (PR #80): `<out stem>-best.json` is
the weights that scored best on the model-selection band (`4000..4019`) while the run trained, and
`<out stem>-final.json` is the last update's, written only when it is not what `<out>` already holds.
`<out>` itself is the best-scoring policy (a run scores its own starting point first, so it can no
longer overwrite a 6/20 policy with a 1/20 one and leave the better one nowhere). The file to keep
here after a run is therefore its `-best` artifact — or `<out>` when the run scored nothing
(`--best-seeds 0`). `provenance.best_update` says which update it holds (`0` is the starting point it
was handed) and `provenance.best_selection` says what it scored, so a kept file states its own case.

To continue from it, dispatch the training workflow with:

    command=train-mlp
    difficulty=easy
    mode=off
    mlp_init=../checkpoints/easy-off-44219973651.json

and the same `seed_start`/`episodes`/`mlp_updates`/`mlp_max_steps` the run is meant to hold to. The
new checkpoint records `provenance.init_checkpoint`, so a chain of continuations stays legible.

`mlp_init` is read from the workflow's `rust/` working directory, like `replays` (whose default is
`../replays/nightmare_isekai_clears`): from the repository root the file is
`checkpoints/easy-off-44219973651.json`, from `rust/` it is `../checkpoints/easy-off-44219973651.json`,
and the form takes the second form. Run #44296388841 is the first to carry it.
