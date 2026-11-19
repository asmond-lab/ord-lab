# What an update costs, and what a killed run keeps (2026-11-19)

Three changes to the neural lane's update path, measured on the `easy/off` lane and on unit tests.
None of them touches what the update optimises: the reward is still the map's terminal `+1`/`-1`, the
KL valve, the seed bands and the gates are unchanged, and the padding they remove was already masked
out of the softmax.

## 1. Minibatches are built from decisions of similar legal-set size

`build_payload` pads every decision in a batch to the widest legal set in that batch. The payload is
`batch × max(actions) × 1,043` floats and the padding slots are filled with `-1e9` before
`log_softmax`, so they carry probability `~0` and contribute `~0` to the loss — free of meaning, and
paid for in full.

A batch drawn from a shuffle pays the widest decision in it for every member. On the ORDR map the
spread is wide (a quiet round offers a handful of actions, a shop phase with a big army offers
hundreds), so an update now sorts each epoch's shuffled samples by legal-set size before it cuts them
into minibatches (`batch::minibatch_chunks`): the shuffle still decides *what* each batch is made of,
the sort decides what it costs. The chunk sequence is shuffled as well, so an update does not always
start with the shortest legal sets, and the sort is stable so equal sizes keep the shuffled order.

Measured on one update of the `easy/off` lane (`--minibatch 32`, 1,489 usable decisions, seed band
`2000..2001`, CPU), the same shuffle cut both ways:

| cut | row slots uploaded | padding |
|---|---|---|
| plain `chunks(32)` (before) | 199,505 | 39.2% |
| `minibatch_chunks(32)` (now) | 123,141 | 1.6% |

38.3% fewer rows for the same decisions, and 96% of the padding gone. The unit test pins the
arithmetic on a synthetic spread (12 decisions of 6, 60 and 300 actions: 3,600 rows → 1,464).

The report now carries `padding_ratio` per update (`pad=` in the run line), because the padding is
masked out of the loss and is invisible in every other number.

## 2. `--minibatch` 64 → 128

A minibatch is a burst of Vulkan kernel launches whose fixed cost is paid per step, not per sample.
With the batches bucketed, doubling the batch does not double the rows it carries — the measured
update above uploads `123,141 × 128/32 ≈ 492,564` rows for a 128-decision batch, against the
`~199,505 × 128/32 ≈ 798,020` a random cut would have carried — so `128` is fewer steps for
comparable upload. `--epochs` stays at 4: the number of optimizer steps per update halves, which moves
the policy *less* per update at the same `lr`, in the same direction the measured collapse
(`notes/BEST_CHECKPOINT_20261118.md`) already argued for.

## 3. A new best is written the moment it is scored, and the log is live

`train-mlp` is capped at 240 minutes by the workflow and piped through Windows `Tee-Object`. It used
to print its update lines only after the last update, and it wrote `<stem>-best.json` only at the end
of the run: a cancelled job left a log with no progress in it and no file holding the best policy it
had found. Now `train_ppo` takes `TrainHooks`:

* `on_update` — one line per update, printed and flushed as the update finishes;
* `on_selection` — every selection score, including the run's starting point;
* `on_best` — the new best weights, written to `<stem>-best.json` (or `--best-out`) with
  `Checkpoint::save_atomic` (sibling temporary file, then rename), so the file is never half written
  even if the process is killed mid-save.

The provenance of a mid-run best is the same as the one the run returns: the run's difficulty, mode,
seed band, device and clone are assembled before the first update, so the file a timeout leaves behind
reads exactly like the file the run would have written.

`--best-every` defaults to `10` (was `5`): a score is 20 argmax episodes of the map on the CPU
fan-out, and at `5` half of a run's wall clock could go to choosing between checkpoints rather than to
learning. The start and the last update are always scored, so the file a run emits is still chosen the
same way.

## What was verified

* `cargo test --release -p or-ordr-core --lib` — 466 passed.
* `cargo test -p or-ordr-learn` — 184 + 26 + 14 + 11 + 3 passed (1 ignored, as before).
* `cargo test -p or-ordr-mlp` — 55 passed, including the new bucketing, hook-order, mid-run-best and
  atomic-save tests.
* `cargo test -p or-ordr-cli --release` — 13 passed.
* `cargo check --workspace --locked` — clean (one pre-existing warning in `or-ordr-core`'s
  `spell/host.rs`).
* End to end on the CPU backend: `train-mlp --difficulty easy --allow-open-gates --max-steps 2500`
  printed its selection, update and `best saved:` lines as they happened, wrote `-best.json` at
  update 0 and `-final.json` at the end, and reported `pad=0.016`.

## What to watch on the next GPU run

1. `pad=` on the first update: a few percent means the buckets are finding the sizes; tens of percent
   would mean the legal-set spread inside one size is still large (`feature_vector` length varies with
   the map's action list, so this is the number to read).
2. `best saved: update n` lines: the update at which the argmax band peaked is now visible while the
   run is going, and the file is on disk before the next rollout starts.
3. `steps=` per update: at `--minibatch 128` it should be about half of what `64` produced for the
   same batch, with `train_s` down by more than the row count if the GPU was launch-bound.
