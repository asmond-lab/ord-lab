# The rollout's heap, and what a decision costs (2026-11-19)

The neural lane rolls episodes out on the CPU, and every decision used to pay for that in the
allocator: one `Vec<f32>` per legal action, a Burn tensor for the `[1, actions, W]` rows, another for
the state vector, and the host copy back out of each. A 6,000-step episode over a late round's legal
set (60+ actions, 400+ rounds) is hundreds of thousands of heap blocks, and the `폭 32` abort on the
after-fix eval was that heap, not the map.

Two changes, both inside `or-ordr-mlp`, neither of them touching what the policy learns.

## 1. `CpuPolicy` is flat weights and a scratch buffer

`CpuPolicy` was a `PolicyValueNet<NdArray>` and `logits`/`value` built a tensor per call. It is now
six row-major `f32` slabs (`[inputs][outputs]`, the layout Burn's `Linear` keeps, so a checkpoint
round trip is byte for byte) and a [`PolicyScratch`] the caller reuses:

* the state pass is shared by every action's row, so its first layer is scored **once** per decision
  and each action only adds the slots it overrides — a decision costs `actions × overrides × 128`
  multiplies instead of `actions × 1,043 × 128`;
* `logits` and `value` write into `scratch`, so scoring a decision allocates nothing
  (`softmax_into` fills the probability buffer the same way);
* the ReLU layers and the scalar heads are plain loops over `f32`, no tensor, no `TensorData`.

`train_with`, `score_selection` and `run_eval` build **one** policy outside `par_iter` and share
`&CpuPolicy` (it holds only `Vec<f32>`, so it is `Sync`); an episode no longer rebuilds the network
from the parameter slabs.

## 2. `StepSample` keeps the state pass once

`StepSample.rows: Vec<Vec<f32>>` held `actions × 1,043` floats per decision. `linear.rs` `fill` runs
twice per decision — once with `ACTION_PASS = false` (the template: the state block) and once per
action with `ACTION_PASS = true` — and the two passes write **disjoint** slot sets, so
`row = template + that action's non-zero slots` exactly. `FeatureRows` stores exactly that:

| per decision | before | after |
|---|---|---|
| 60 actions, 40 override slots each | 60 × 4,172 B = **250,320 B** in 61 heap blocks | 4,172 B template + 60 spans + 2,400 slots = **23,852 B** in 3 |
| allocation calls per decision | 219 | 0 (the decision is built from one template `Vec` and one slot list) |

`build_payload` expands the compressed form once per minibatch (one `memcpy` of the template per
action plus a handful of writes) and takes the value head's state input as
`template + mean(overrides)`, which is the same mean without the `actions × W` sum. A decision that
received no rows (`collect_rows == false`, the eval path) holds nothing at all.

## Measured

`cargo run -p or-ordr-mlp --example policy_bench` (dev profile, one decision of 60 actions with 40
overrides each, 300 iterations):

| path | ms/decision | allocations/decision | heap held per decision |
|---|---|---|---|
| Burn tensor (`Vec<Vec<f32>>` + 2 tensors) | 11.70 | 219 | 250,320 B |
| flat `CpuPolicy` + `PolicyScratch` | 4.71 | 0 | 23,852 B |

Worst logit difference between the two paths on that data: **2.2e-8**.

End to end, `eval-mlp` on `checkpoints/easy-off-44219973651.json` (easy/off, argmax, seeds
`4000..4007`, step cap 1,200, 2 threads — identical results: 0/8 clears, mean rounds 27.0, 4,973
guard steps):

| | wall | peak RSS |
|---|---|---|
| before | 20.31 s | 150.4 MB |
| after | 19.56 s | 159.9 MB |

The eval keeps no rows, so it measures only the forward; the simulator's `feature_vector` per legal
action still dominates, which is why the end-to-end gain is small there. A training rollout keeps
every decision, and that is where the heap went: `train-mlp` (easy/off, 2 episodes/update, step cap
3,000, 2 threads) peaked at **353.9 MB before and 312.3 MB after**. Those two runs draw different
sampled trajectories (see below), so the memory number there is indicative rather than paired.

## What this does not change

* The learning contract: reward is the map's terminal `+1`/`-1` only, no shaping, same seeds, same
  gates, same checkpoint format (`feature_sha256`, `hidden`, the same twelve slabs in the same order).
* The network: `the_flat_cpu_policy_matches_the_burn_net` builds the Burn `PolicyValueNet` from the
  same parameters and checks both heads to `1e-5` on a decision-shaped input.
* The measured floats are the same function but not the same bit stream: adding a row's overrides
  after its template changes the summation order, so a logit moves by ~1e-8. On a two-action bandit
  that never matters; on a 60-action decision a sampled draw can land on a different action, and the
  two batches above are evidence of it (`1,389` vs `1,159` decisions before the step cap). Nothing in
  the lane is defined by a bit-exact float stream — the map outcome is what trains.

## Reproducing

    cargo run -p or-ordr-mlp --example policy_bench
    cargo test -p or-ordr-mlp            # 49 unit + 2 integration, incl. the Burn equivalence test
