# The replay BC -> neural-lane bridge, 2026-11-16

Two behaviour-cloning lanes exist and until now they did not meet. `train-bc` clones the **linear**
softmax policy from the `.w3g` order timeline of the fifteen committed Nightmare(이세계) clears;
`train-mlp --bc-dataset` clones the **MLP** from a JSON-lines action log. `train-mlp --dump-actions`
could already write the neural lane's *own* play-through in that format, so a `train-mlp` run could
warm-start the next one — but nothing carried the replay corpus across. This is that carrier.

Notation: "the clone" is `train-bc`'s linear policy, "the lane" is `train-mlp`, "the corpus" is
`replays/nightmare_isekai_clears/`.

## 1. What the two formats are, and why tokens are enough

| | `train-bc` (linear) | `train-mlp --bc-dataset` (neural) |
|---|---|---|
| supervision | per-round order bucket -> highest-ranked *legal* action | one action token per decision |
| state source | the seeded simulator, walked at train time | the same simulator, re-walked at train time |
| objective | softmax cross-entropy, one SGD step per label | cross-entropy over a minibatch, value head untouched |
| checkpoint | `LinearSoftmaxPolicy` JSON | `ordr-mlp-policy-value-v1` |

Both sides already rebuild the state from a seed: a decision's feature rows are 1,043 floats **per
legal action**, and the simulator is their only authority. So the only thing that has to cross the
boundary is the ordered list of action tokens — which is exactly what `train-mlp --bc-dataset` reads.

## 2. The export: `train-bc --dump-mlp-dataset <path>`

```
train-bc --replays ../replays/nightmare_isekai_clears --mode isekai --epochs 8 \
         --out logs/bc.json --dump-mlp-dataset logs/bc-dataset.jsonl
```

After the clone is trained and written, the run plays the clone out on the same train seeds and
records each episode:

```json
{"difficulty":"악몽(이세계)","mode":"isekai","seed":2000,
 "actions":["buy_h06f","advance","advance","gamble_h06B", "..."],
 "labels":[true,false,false,true, "..."]}
```

* `actions` — the token the rollout actually drove the simulator with, in order.
* `labels` — `true` where that action is the replay label; `false` where it only kept the episode
  moving (the policy's argmax, or the `advance` the stall guard forces). **Masked decisions move the
  simulator but do not train**, because a round the corpus had no legal order for still had to be
  played by *some* action, and imitating that filler would teach the lane nothing about the map.
* `mode` — the episode mode the rollout ran under. The lane replays the tokens through its own
  simulator, so a sequence recorded with `isekai_gamble` open contains decisions an `off` mask never
  offers; `train-mlp` refuses that mismatch (and `--mode` is now a `train-mlp`/`eval-mlp` flag).

The rollout is `or_ordr_learn::bc::collect_rollouts`, which walks the same teacher-forced trajectory
`train_bc` walks (label when legal, else the policy's argmax, with a stalled state forced onto
`advance`) and updates nothing. Replaying the tokens through the same simulator and seed therefore
reconstructs the same states — that is the property the whole bridge rests on, and
`an_exported_rollout_replays_back_without_an_illegal_token` pins it on a fixture whose legality
depends only on state.

## 3. The import: unchanged, plus two optional fields

```
train-mlp --difficulty nightmare --mode isekai --bc-dataset logs/bc-dataset.jsonl \
          --bc-epochs 3 --device auto --updates 50 --out logs/mlp.json
```

`ActionLog` gained `mode` (`skip_serializing_if` empty) and `labels` (`skip_serializing_if` `None`),
both `serde(default)`, so every earlier `--dump-actions` file still loads and still means "every
action is a target". A `labels` mask whose length is not the action list is refused by line number.
The report now carries `decisions` (replayed), `samples` (targets trained on) and `filler` (replayed,
masked out), and `--dump-actions` writes through the same `or_ordr_mlp::write_action_log`, so the two
writers cannot drift.

## 4. Why the sequence is a demonstration and not a policy's opinion

The clone's trajectory is teacher-forced: at every decision where the corpus had a legal label, the
label *is* the action taken. So the exported sequence is the replay's own play wherever the corpus
can speak, and the clone's argmax only where it cannot — and those decisions are the ones masked out
of the lane's objective. What the lane imitates is therefore the corpus, through the linear clone's
round buckets, with the filler marked apart. It is not the linear weights being copied: no weight of
one lane is readable by the other, and the checkpoint formats stay incompatible.

## 5. Measured on this tree (Linux, debug, authoring container)

The container has 2 vCPUs and no `cc`, so a Rust 1.93.1 toolchain was used with a `zig cc` linker
shim. Everything below is a real run on this checkout, not an estimate.

| run | result |
|---|---|
| `cargo test -p or-ordr-learn --lib` | 155 passed, 0 failed (152 before; the three new ones are the export tests) |
| `cargo check -p or-ordr-learn -p replay-probe -p or-ordr-core --all-targets` | ok |
| `cargo check -p or-ordr-mlp --all-targets` | ok (unit tests and `tests/bridge.rs` included) |
| `cargo check -p or-ordr-cli --all-targets` | ok |
| `cargo run -p replay-probe -- ../replays/nightmare_isekai_clears` | 15 replays, 4,360 named orders, 32 distinct rawcodes (§4 tally) |

`cargo check`/`cargo test` for `or-ordr-mlp` **link** only in CI: the burn + WGPU dependency tree does
not finish codegen inside this container's limits, so `crates/or-ordr-mlp/tests/bridge.rs` — the
end-to-end crossing on the real `EpisodeEnv` — is written to run in `cargo test --workspace` on the
ubuntu runner, and the PR is merged only after that job is green.

What the end-to-end test asserts, so the CI run is not a formality:

1. the linear clone runs on a five-order fixture corpus;
2. `collect_rollouts` exports at least one labelled decision per seed;
3. the file round-trips (`write_action_log` -> `load_action_log` -> identical);
4. the MLP lane replays the tokens with `skipped_episodes == 0` (one illegal token would skip the
   whole episode), `report.samples == labels`, `report.filler == decisions - labels`, and a finite
   cross-entropy.

A one-off probe on the real simulator (a temporary test, since removed) with a five-order fixture and
`Difficulty::Easy`/`mode isekai` produced 22 decisions per episode and 1 replay label, identical for
seeds 2000 and 2001 — small, but it is what showed that the export drives the real `EpisodeEnv` and
that the filler share is worth watching: with a corpus that speaks to one round, most decisions are
filler by construction.

### The order tally behind §2

`replay-probe` over the committed corpus, 4,360 named orders, 32 distinct rawcodes:

| rawcode(s) | orders | mapped to |
|---|---|---|
| `h06F` | 726 | `buy_h06f` |
| `h06B` | 558 | `gamble_h06B` |
| `R000`, `R004`, `R008`, `R00E`, `R003`, `R00F`, `R002`, `R015`, `R014`, `R019` | 1,650 | `research:<id>` |
| `H0AZ` | 398 | `buy_h0az` |
| `h06C` / `h06D` / `h069` | 364 | `gamble_h06C` / `gamble_h06D` / `gamble_h069` |
| `h0AK` | 122 | `buy_wood` |
| `h0AX` | 40 | `buy_h0ax` |
| `H0AO`..`H0AU` | 140 | `mission:<ticket>` (7 x 20) |
| `H0B0` | 20 | `buy_rare` |
| `h0AL` | 20 | `buy_h0al` |
| `H0AW` | 4 | `buy_h0aw` |
| **`Rhra`, `Rhfc`, `Rhpt`, `Rhgb`** | **47 (1.08 %)** | **unmapped: hero-ability orders** |

All 28 other rawcodes map, so the residual 2.1 % the 2026-11-15 note recorded is closed: those 216
orders were the seven 미션 tickets, and they now map to `mission:<ticket>` (the family
`or-ordr-core::mission` implements). What is left is 47 orders, all `R` + an ability rawcode
(`Rhra` = a hero's ability cast), and the action catalog has no hero-ability family
(`or-ordr-core::env::action.rs::ActionKind`: shops, research, missions, wisp/fusion/story, move/stop
— nothing that casts). Mapping one would be inventing an action the simulator cannot run, so the
table stays as it is and `--order-map` remains the documented door for a caller that knows better.

## 6. What is still unverified

| item | how to settle it |
|---|---|
| a clear rate from the bridge | the same gate as every trainer: `easy` is still refused with "3 families not full" unless `--allow-open-gates` marks the run diagnostic |
| the GPU path | CI runs `cargo test --workspace` on a GPU-less ubuntu runner; the WGPU adapter path is verified on the 3080 Ti by the `Train (self-hosted)` lane, not here |
| a sensible `--bc-epochs`/`--bc-lr` for a replay-derived dataset | one full `train-mlp` run once the spell layer closes `advance`, `story_portal` and `trait`; the filler share measured in §5 is the number to watch, because a dataset that is mostly filler has little left to imitate |
