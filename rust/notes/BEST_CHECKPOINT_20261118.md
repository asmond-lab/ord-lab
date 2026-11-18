# The kept best checkpoint, and the step that stopped digging (2026-11-18)

Two runs on 2026-11-18 measured the same failure twice: continuing from
`checkpoints/easy-off-44219973651.json` (easy/off, argmax **6/20 clears**, 37.9 rounds) with `train-mlp`
made the policy worse, and the lane had no way to keep what it started with.

| run | updates | argmax clears | sample clears | `\|θ\|` | entropy |
|---|---|---|---|---|---|
| start (`easy-off-44219973651`) | 0 | **6/20** (37.9R) | — | 20.97 | 3.699 |
| `#44296388841` | 80 | 0/20 | 0/20 | 28.08 (+34%) | 3.280 |
| `#44305750187` | 20 | 1/20 (31.1R) | **6/20** (36.1R) | 23.76 (+13%) | 4.075 (up) |

`#44305750187` was the dose experiment (`replays`-free, same start, same seeds, same batch, only
`mlp_updates` 80 → 20) and it settles the cause: **the checkpoint loses its greedy read after a single
update's worth of gradients**, not because 80 updates were too many. The sampled band still cleared
6/20 at 20 updates, so the policy still knew a winning path — only its argmax read had broken, and the
file written at the end was the broken one.

## What changed

### 1. A run scores itself and keeps the best weights

`MlpTrainSpec::selection` (`SelectionSpec`) makes `train_ppo` score the **argmax** policy on the
reserved model-selection band — `curriculum::SELECTION_SPLIT`, seeds `4000..4020` — at three points:

* the run's **starting point** (the `--init` policy or the BC warm start), before the first update;
* every `--best-every`-th update (default 5);
* the **last** update, always, because a run has to score the weights it would emit.

The score is lexicographic: **clears** (win with an empty line — the promotion unit) → **wins** →
**mean rounds**. A tie is not an improvement, so the earlier checkpoint keeps the file; a run that
improves nothing emits exactly the weights it was handed. The holdout (`3000..3020`) is never read
here: choosing between a run's own checkpoints is what the selection split is for, and the CLI
refuses a `--best-seed-start` band outside it.

`TrainOutcome` now carries `final_checkpoint`, `best: Option<BestSelection>` (update, score, weights)
and the `PpoReport`. `train-mlp` writes:

| file | contents |
|---|---|
| `<out>` (`train-mlp-<difficulty>.json`) | the policy the run **emits**: the best-scoring weights when they beat the last update's |
| `<out stem>-best.json` | the best-scoring weights, always (identical to `<out>` when the last update won) |
| `<out stem>-final.json` | the last update's weights, written when it is *not* what `<out>` holds |

The point of putting the best weights in `<out>` rather than only beside it is that every reader
downstream — the workflow's `eval-mlp` step, `--dump-actions`, the next run's `--init` — already
reads `<out>`. A run can no longer overwrite a policy that cleared 6/20 with one that clears 1/20 and
leave the better one nowhere.

The best file's provenance records `best_update` and `best_selection` (band, episodes, clears, wins,
mean rounds), so the file alone reads as "update 5 of a 20-update run, measured on seeds
`4000..4019`". `updates` still describes the whole run.

### 2. The update moves in smaller steps

`lr` default `3e-4` → **`1e-4`**, and a KL valve (`--target-kl`, default `0.02`) that ends an update
once its measured KL from the behaviour policy passes `1.5 × target_kl`; `--target-kl 0` runs every
epoch as before.

Why the learning rate and not gradient clipping: Adam's step is `≈ lr` for every parameter whose
gradient keeps its sign, so the distance an update travels is `lr × optimizer steps`, not the
gradient norm. At `lr = 3e-4` a 20-update run measured ~150 optimizer steps per update (4 episodes ×
~2,000 usable decisions ÷ 64 per minibatch × 4 epochs), i.e. ~0.045 of absolute movement per parameter
per update, which is what the `|θ| +13%` in 20 updates is made of. `1e-4` cuts that to ~0.015, and the
valve cuts it further on exactly the batches the brief is about: with `--episodes-per-update 4`, one
win among three losses *is* the advantage scale of the whole update.

Both are reported per update (`steps=` optimizer steps, `epochs=`, `kl=`, and `(stopped by
--target-kl)`) and summarised (`learning_rate`, `target_kl`, `optimizer_steps`, `early_stops`,
`selection_start`, `best`, `emitted_update`).

## What this does not change

* The learning contract: reward is still the map's terminal `+1`/`-1` only, no shaping, no entropy by
  default, the same seed bands and the same ordering/fidelity gates.
* The CLI surface is additive: `--best-seeds` (default 20, `0` switches the measurement off),
  `--best-seed-start` (4000), `--best-every` (5), `--best-out`, `--target-kl` (0.02), and `--lr`'s
  default. The training workflow's 25 `workflow_dispatch` inputs are untouched — the defaults are the
  behaviour a workflow run gets, and `rust/train-*.json` already uploads the `-best`/`-final` files.

## What to watch on the next run

1. `selection 0:` (the starting point's score) must reproduce the 6/20 the committed checkpoint
   measures on the same band. If it does not, the run is not continuing from what we think it is.
2. `emitted: the best-scoring weights (update n ...)`: the update at which the argmax band peaked is
   the number this change exists to recover. `#44305750187` peaked somewhere at or before update 20 —
   its argmax was already 1/20 at the end.
3. `steps=` and `kl=` per update: with `lr = 1e-4` and the valve on, the collapse that took 6/20 to
   1/20 in 20 updates should need more updates than that, or not happen at all.
