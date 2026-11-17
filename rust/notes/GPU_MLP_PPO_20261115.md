# GPU MLP + PPO lane (2026-11-15)

The linear lane (`or-ordr-learn`) learns one `f64` per feature slot. This note documents the neural
lane added beside it: a two-hidden-layer MLP with a value head, behaviour cloning, and PPO, with
rollouts on the CPU and the gradient updates on the GPU.

## Where it lives

```
crates/or-ordr-mlp/src/net.rs      the MLP, the CPU copy used by rollouts, the checkpoint format
crates/or-ordr-mlp/src/batch.rs    padded batching, softmax, sampling, argmax
crates/or-ordr-mlp/src/ppo.rs      rollout driver, PPO update, the trainers
crates/or-ordr-mlp/src/bc.rs       action-log replay and cross-entropy training
crates/or-ordr-mlp/src/eval.rs     evaluation and the `mlp-*` JSON-lines log
crates/or-ordr-mlp/src/device.rs   `--device auto|gpu|cpu` and the WGPU probe
crates/or-ordr-cli/src/main.rs     `train-mlp`, `eval-mlp`
```

`or-ordr-learn` and `or-ordr-core` do not depend on it; the dependency arrow is
`or-ordr-cli -> or-ordr-mlp -> {or-ordr-learn, or-ordr-core, burn}`.

## The network

```text
phi(s, a) : [1043]                       (the linear lane's own feature_vector, unchanged)
policy head: 1043 -> 128 -> ReLU -> 64 -> ReLU -> 1   = logit(a)
value head : 1043 -> 128 -> ReLU -> 64 -> ReLU -> 1   = V(s)
```

`p(a|s) = softmax over the legal actions of logit(a)`, exactly as the linear policy defines it.

**Value input.** `phi` is action-conditioned, so it has no state vector by itself. The value head's
input is the mean of the legal rows. The action-conditioned features are mostly an action one-hot
plus state scalars, so the mean over the legal set varies only with observable state and is invariant
to the order the simulator lists actions in. This is the one derived input in the lane, and it is
recorded here rather than left implicit.

## Devices

`--device auto|gpu|cpu`:

- `auto` probes WGPU and falls back to `NdArray` (the default; CI and every unit test use the CPU).
- `gpu` probes and refuses rather than silently training on the CPU.
- `cpu` never probes.

The probe is a 2×2 tensor round trip inside `catch_unwind`. Without it, the failure mode is a
`cubecl` worker panic plus a `RecvError` on the calling thread in the middle of a run. On the
Windows PC (RTX 3080 Ti) WGPU picks `WgpuDevice::DefaultDevice`, which is the high-power adapter —
Vulkan or DX12, no CUDA Toolkit involved.

## PPO

```text
ratio    = exp(log π_new(a|s) - log π_old(a|s))
L_policy = -mean( min(ratio·A, clamp(ratio, 1-ε, 1+ε)·A) )
L_value  =  mean( (V(s) - R)^2 )
L        =  L_policy + c_v·L_value - c_ent·H(π)
```

- `R` is the map's terminal `+1` clear / `-1` defeat. There is no shaping term. With `γ = 1` the
  return of every decision in an episode is that same terminal reward, so `A_t = R - V(s_t)`.
- A step-capped episode is truncated, has no map outcome, and its decisions never enter a gradient
  (the linear lane excludes truncated episodes for the same reason).
- `c_ent` defaults to `0.0`. An entropy bonus is not a reward, but leaving it off by default keeps
  the run's only learning signal the map's win/loss; `--entropy-coef` raises it deliberately.
- Defaults: Adam `3e-4`, `ε = 0.2`, 4 epochs per batch, minibatch 64, `c_v = 0.5`.

**Why the rollouts are on the CPU.** `feature_vector` writes 1,043 `f64` per legal action per
decision, and a rollout is a sequential chain of those decisions, so batching cannot amortise it.
The episodes are independent, so they fan out over `rayon`; the GPU gets the minibatch
forward/backward. Weights are copied device→host once per update and each rollout thread builds its
own CPU copy from those parameters, so no tensor crosses a thread boundary.

## Behaviour cloning

Opt-in, `--bc-dataset <file.jsonl>`. One episode per line:

```json
{"difficulty":"easy","seed":2000,"actions":["advance","buy_supply","advance"]}
```

The actions are replayed through the same seeded simulator, which reconstructs the exact legal set
and feature rows of every decision, so the dataset carries tokens instead of 1,043 floats per
decision. A token that is not legal at its step ends that episode and is counted as skipped: a
partial replay would label the remaining decisions with the previous state's actions. BC trains the
policy head with cross-entropy; the value head is untouched because an action log carries no reward,
and inventing one is exactly the designer signal the learning contract forbids.

`train-mlp --dump-actions <file>` writes the trained policy's own argmax play-through of the train
seeds in that same format, so one run can warm-start the next.

## What this lane keeps from the learning contract

- Reward: the map's win/loss only (`or-ordr-learn/tests/learning_contract.rs` rule 1).
- Seeds: `2000..3000` for training, `3000..3020` for the holdout, refused elsewhere
  (`curriculum::validate_seeds`, `validate_eval_seeds`).
- Ordering: `require_ordered_start` and `require_family_gaps`, exactly as `train` runs them.

### The one rule that reads differently

The linear lane trains from an all-zero policy, because a CEM search restarted from a hand, encoded
or replay-derived mean is a designer prior. A zero-weight MLP is a different object: with `ReLU`
hidden layers every first-layer gradient is exactly zero, so a zero-initialised MLP can never leave
the uniform policy. This lane therefore uses the framework's small-variance random initialisation
(whose mean policy is uniform over the legal actions), and keeps every *policy* prior out: no hand
weights, no encoded table, and no replay checkpoint unless the caller explicitly asks for BC.

## Checkpoints

`kind: "ordr-mlp-policy-value-v1"`, the feature schema's sha256, the hidden widths, and every
parameter as a named `f32` slab. A linear checkpoint (`weights`/`dim`) fails to parse and is refused
as a bad checkpoint; a checkpoint whose feature fingerprint differs is refused by
`MlpError::SchemaMismatch` before a single step runs.

## Running it

```sh
# 3080 Ti (auto): 4 episodes per update, 50 updates, easy
cargo run -p or-ordr-cli -- train-mlp --difficulty easy --seed-start 2000 --episodes 20 \
    --updates 50 --episodes-per-update 4 --device auto --out mlp-easy.json

# holdout evaluation of the checkpoint (argmax, the promotion-style number)
cargo run -p or-ordr-cli -- eval-mlp --policy mlp-easy.json --difficulty easy \
    --seed-start 3000 --episodes 20 --selection argmax --out mlp-easy-eval.jsonl
```

The eval log's `kind` values are `mlp-episode` / `mlp-summary`, so `or-ordr-cli status` (which reads
`kind: "summary"`) can never mistake it for a linear-lane log.

## The round clock under `argmax`

Measured on RTX 3080 Ti run `#44072617381`: the sampled rollouts played to round 19-25, while all
20 `eval-mlp --selection argmax` episodes ended at `rounds: 1, steps: 1200, truncated: true`. Nothing
was broken about the checkpoint — the eval was measuring a policy that never played a round.

The cause is the same one the linear lane already proved and fixed. Only `advance` plays a round
(`episode.rs:4445`); the map's round timer runs on its own clock (`:28071`/`:28079`
`TimerStart(Kk,.5,true,SH)`, `l0o` `:58286`). A deterministic policy that keeps choosing a legal but
non-advancing action therefore parks the episode: the same state yields the same action forever.
The legal list is also priority-ordered with `noop` first (`linear.rs` `prioritize`), so a
strict-greater argmax over an all-tied policy picks `noop` every step.

Two pieces of `or-ordr-learn/src/reinforce.rs`'s argmax contract are mirrored here, unchanged:

- **Tie order.** `policies::argmax_with_priority` breaks an exact tie toward `advance`, then `fuse`,
  then the token's own name (`reinforce.rs` `tie_rank`). A strictly higher logit always wins, so this
  only orders candidates the policy cannot tell apart.
- **Per-round decision budget.** `ppo::RepeatWatch` counts decisions inside one round; spending
  `MAX_SAME_ROUND = 400` of them (the linear lane's number: a round's combat plus its shop phase
  fits well inside it) plays the round with a forced `advance` and rearms for the next round. The
  step is a real step of the run, counted in `steps`, and it says so: `StepSample::forced`, the eval
  row's `forced_advances`, and one flag per action in `forced`.

A forced step is not a policy decision, and the log keeps the two apart:

- it carries no policy measurement (`log_prob`/`value` are 0) and is never usable for training;
- `train-mlp --dump-actions` marks it `false` in `labels`, the same masking the replay bridge uses
  for its filler, so a BC warm start does not imitate the clock;
- `eval-mlp` prints the count (`N round(s) played by the clock, not the policy`) and the summary row
  totals it, because "the policy played badly" and "the policy never played" are different readings.

**Sampled rollouts are not guarded, on purpose.** Exploration is what leaves a round under a
stochastic policy, and inserting a step the behaviour policy did not take would give PPO a
log-probability it never measured. A sampled episode that does stall stays truncated, and a
truncated episode trains on nothing (`train_with` skips it). The invariant is asserted in the tests:
`forced_advances == 0` for every training update.

## Timing per update

`train-mlp` prints `rollout_s`, `train_s` and `elapsed_s` on every update line, measured with
`Instant` inside `train_with`, so the split is exact rather than inferred from a tee'd log on a
machine whose shell records no clock:

```text
rollout_s   the CPU rollouts of this update (the simulator's own cost)
train_s     the minibatch forward/backward passes (the device half)
elapsed_s   from the update's first statement to its log line
```

`tests` (`ppo::tests::every_update_reports_its_own_seconds`) pin `rollout_s + train_s <= elapsed_s`.

## Cost note

`burn` is the one dependency outside the workspace's usual pin list. It is pinned exactly
(`=0.21.0`, MSRV 1.92 ≤ our 1.93.1) and built with `default-features = false` plus only
`std, ndarray, wgpu, autodiff`: the umbrella `default` set would pull `burn-train` and its egui/winit
dashboard, which this lane does not use.
