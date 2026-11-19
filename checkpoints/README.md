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
