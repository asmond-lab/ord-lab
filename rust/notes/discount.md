# Discounting: a survival signal without reward shaping

Learner-side change in `rust/crates/or-ordr-learn/src/reinforce.rs`. The simulator's reward
contract is untouched.

## 0. Why 0.99 (read this first)

The discount is chosen so that **survival is visible but the terminal outcome is not erased**:

```text
0.99^6  = 0.941   a 6-round run keeps 94% of its terminal value
0.99^20 = 0.818   a 20-round run keeps 82%
0.99^66 = 0.515   a full 66-round run keeps about half
```

Because the map pays only one terminal ±1, the discounted return of a defeat is `-γ^R` and of a clear
is `+γ^R`. The gap between dying at round 6 and round 20 is therefore 0.12 in return units — small,
but strictly ordered, which is all a mean baseline needs to produce a non-zero advantage.

## 1. Why the learner had no signal

REINFORCE over episodes with a terminal-only reward uses

```text
A_i  = r_i - mean(r)
grad = (1/|used|) · sum_i (1/T_i) · sum_t A_i · (φ[a_t] - Σ_k p_k φ_k)
```

With the easy eval at 0 wins out of 100, every `R_i = -1`, so `mean(R) = -1` and `A_i = 0` for every
episode. The gradient is exactly zero: the learner is not broken, it is receiving no signal. That is
arithmetic, not a simulator defect, and no gate or handler fix can move it.

## 2. What changed

- `ReinforceConfig.discount` (γ), default `DEFAULT_DISCOUNT = 0.99`. `γ = 1.0` reproduces the
  oracle's update exactly.
- The return of an episode is `r_i = γ^{rounds_i} · R_i`, where `rounds_i` is the number of map rounds
  the episode survived (`EpisodeTrace::rounds`, filled from `observation.round` at the end). With a
  terminal-only reward the discounted sum is the last term, `Σ_round γ^round r_round = γ^rounds R`, so
  this is the ordinary discounted return evaluated at the first decision, not a heuristic.
- **The horizon is rounds, not decisions.** The first version discounted by decision count; measured
  on easy it rewarded stalling: the trained policy took 84.8 decisions per episode but survived only
  5.47 rounds, against 25.5 decisions and 8.06 rounds untrained. The map's survival unit is the
  round, and the requirement is stated in rounds ("dies at round 20 beats dies at round 6"), so the
  horizon is `rounds`.
- Everything downstream (baseline, advantage, the load-bearing `1/T_i` and `1/|used|` scalings,
  `apply_gradient`) is unchanged. At γ=1 the arithmetic is bit-identical to the oracle's.
- `discounted_return(episode, γ)` is public so the ordering property can be tested directly.
- `LearnError::BadDiscount` refuses γ outside `(0, 1]` (NaN included).
- CLI: `train --discount` (default 0.99); `PassReport` carries `mean_rounds` (per pass, not
  cumulative) and `clears`, printed for every pass.

## 3. Is this shaping?

No. Shaping changes `r` — it adds intermediate rewards that the map never pays, which changes what the
agent is optimising. Discounting changes only how a fixed sequence of rewards is aggregated over time;
`R` stays the map's terminal ±1, the simulator's reward function is unchanged, and nothing is read
from the observation that was not already exposed (the round counter is part of `observe()`). The
policy gradient still maximises the discounted return of the same terminal reward.

**Per-step advantages are credit assignment, not a reward change.** `A_{i,t}` decides *which step*
receives the terminal signal; it does not add a reward term, does not change `R`, and leaves the
simulator untouched. At γ=1 every step keeps the oracle's `R - b`.

## 6. Hypotheses eliminated

| hypothesis | measurement that eliminated it |
|---|---|
| the discount horizon (round vs step) | step horizon paired delta **-0.52** (29 better / 12 same / 59 worse); round horizon **-1.24** (15/15/70). Both worse; the round version did not improve on the step version. |
| the learning rate | lr 0.1 to 4.0 with **identical `|grad|` (~3e-4)** per pass; `mean_rounds` flat and noise-dominated at 0.1 exactly as at 4.0. |
| the step size | `|w|` grows 4.7x over 5 passes at lr=4 (below the 10x warning) yet no upward trend; the lr only scales an already-wrong direction. |
| policy capacity (1,016 linear features) | the simple survival environment is learned to P(advance) > 0.9, so the linear family can represent the needed rule; capacity is not the first-order problem. |

## 4. Proofs

All in `reinforce.rs` tests:

| test | asserts |
|---|---|
| `return_of_a_longer_episode_is_strictly_better` | `γ^20·(-1) > γ^6·(-1)`, and both are `-1` at γ=1 |
| `an_all_loss_batch_has_no_signal_at_gamma_one` | all-loss batch: `no_return_variation`, `applied = false`, `param_delta_l2 = 0` |
| `discount_gives_the_same_all_loss_batch_a_signal` | same batch at γ=0.99: applied, `param_delta_l2 > 0`, advantages monotone in rounds (6 > 0 > 1) |
| `a_discount_outside_the_unit_interval_is_refused` | 0, −0.5, 1.5, NaN are errors |
| `discounting_converges_to_the_longer_survival` | synthetic `SurvivalSim` (advance survives up to 4 rounds, everything else ends at 1; every ending pays −1): 400 passes move P(advance) above 0.9 |
| `without_discounting_the_same_environment_cannot_be_learned` | same environment at γ=1: the policy never moves (weights stay 0, P = 1/3) |
| `buys_and_advances_are_credited_by_round` | a buy-buy-advance trace: round-1 steps carry a better (less negative) advantage than round-2 steps, and buy/advance inside one round share that round's credit |
| `an_extra_round_makes_the_same_step_strictly_better` | the same step (round 3) in a run ending at round 6 vs round 7: the longer run is better by `γ^4 (1-γ) = 0.0096`, and both collapse to `R - b` at γ=1 |
| `the_sparse_action_cost_route_is_not_learned_yet` | known-limit pin: even with per-step credit, a buy-buy-advance route moves only 1.125 -> ~1.4 rounds in 600 passes |

## 7. Per-step advantages

`A_{i,t} = γ^{rounds_i - round_t + 1} · R_i - b`. The `+1` keeps the first decision's return equal to
the episode return `γ^rounds R`, so the baseline and the step values share one scale (without it, a
one-step episode has `γR - b ≠ 0` and the update acquires a constant bias).

* At γ=1 every step is exactly `R_i - b`, so `the_effective_step_is_pinned` (2.828427),
  `the_per_episode_length_division_is_kept` and `leave_one_out_baseline_excludes_the_episode_itself`
  pass unchanged.
* The sign: the same step in a run that survived one more round is better by `γ^k (1 - γ) > 0` for
  `R = -1`. That is `an_extra_round_makes_the_same_step_strictly_better`.
* **Within one round the credit is necessarily equal** — a round-level discount is a function of the
  round, so a buy and the advance taken in the same round cannot be separated. The separation is
  across rounds, and the test states this rather than pretending otherwise.
* Credit assignment, not shaping: `R` is still the map's ±1 and the simulator is untouched; only
  which step receives the terminal signal changes.

### 7.1 Causality check on the real simulator

(Filled from the run below.)
| `without_discounting_the_action_cost_environment_cannot_be_learned` | the same environment at γ=1 stays at exactly the initial rounds |
| `the_effective_step_is_pinned`, `the_per_episode_length_division_is_kept`, `leave_one_out_baseline_excludes_the_episode_itself` | unchanged, pinned at γ=1 via `oracle_config()` |
| `mean_rounds_is_per_pass_not_cumulative` (`eval.rs`) | a pass with rounds 5,5,5 reports 5.0 and the next with 20,20,20 reports 20.0, never 12.5 |

The paired rows are the proof that the discount does real work: identical environment, identical
rewards, identical passes — γ=1 cannot learn it, γ=0.99 does.

## 5. Measured on the real environment

Command:

```
cargo run -p or-ordr-cli -- train --difficulty easy --seed-start 1000 --episodes 100 --passes 5 \
  --backend ordr --discount 0.99 --out ../scratch/policy_easy_rounds.json
```

Pass table, verbatim:

```text
pass 0: used=100 truncated=0 delta_l2=0.001448 baseline=Some(-0.9464786701999572) mean_rounds=5.48 clears=0
pass 1: used=100 truncated=0 delta_l2=0.001754 baseline=Some(-0.9476603022085137) mean_rounds=5.36 clears=0
pass 2: used=100 truncated=0 delta_l2=0.001675 baseline=Some(-0.9473883305975250) mean_rounds=5.39 clears=0
pass 3: used=100 truncated=0 delta_l2=0.001619 baseline=Some(-0.9476445393142852) mean_rounds=5.36 clears=0
pass 4: used=100 truncated=0 delta_l2=0.001821 baseline=Some(-0.9478254258088786) mean_rounds=5.34 clears=0
```

`delta_l2` is non-zero (the pre-discount run printed exactly `0.000000`), so the gradient now exists.
`mean_rounds` is **flat** (5.48 -> 5.34), not rising.

Trained vs untrained on the same 100 eval seeds and the same binary:

| metric | untrained | trained (5 passes) |
|---|---|---|
| clears | 0/100 | 0/100 |
| mean rounds | 5.99 | 4.75 |
| median army at death | 15 | 13 |
| episodes >= round 20 | 0 | 0 |
| mean decisions per episode | 15.26 | 60.67 |

Control caveat: the untrained policy on these seeds measured 8.06 earlier in the day. A concurrent lane
edited `episode.rs`/`env.rs` between the two runs; re-running the **identical** policy file and seed
set on the current binary yields 5.99. Only numbers measured on the same binary are comparable, so
the table above is the valid pair.

Paired per seed (trained minus control): **better 15, same 15, worse 70; mean -1.24, median -1,
min -5, max +4.**

**Reading: rounds fell, and the mechanism is the credit structure, not the discount.** The discount
removed the zero gradient, but the update made the policy take four times as many decisions (15 -> 61)
while surviving fewer rounds (6.0 -> 4.75). The retained oracle update applies **one advantage per
episode** to the episode's **average** action, so a long episode credits whatever action dominates it —
here economy/buy actions — instead of the decision that advanced the round. The policy learned to
stall: more decisions per round, fewer rounds.

The standard fix (not implemented here) is per-step advantages, `A_{i,t} = γ^{rounds_i - round_t} · R_i
- b`, which keep the same terminal reward and the same discount but assign credit to the steps closer
to survival. At γ=1 that collapses to the oracle's `R - b` exactly, so the pinned update is untouched.

### 5.1 Gradient, step size, and the learning-rate sweep

At `lr=4.0` over 5 passes: `|grad|` stays at `2.7e-4 .. 4.2e-4` and `|w|` grows `0.0011 -> 0.0052`
(4.7x). The step is not exploding, but it is compounding on a direction that does not help.

Sweep (`--episodes 50 --passes 5`, seeds 1000-1049, γ=0.99, round horizon; `mean_rounds` per pass):

| lr | pass 0 | pass 1 | pass 2 | pass 3 | pass 4 | `|w|` 0 -> 4 |
|---|---|---|---|---|---|---|
| 0.1 | 4.60 | 4.80 | 4.62 | 4.50 | 4.60 | 0.0000 -> 0.0001 |
| 0.3 | 4.60 | 4.80 | 4.62 | 4.50 | 4.60 | 0.0001 -> 0.0004 |
| 0.5 | 4.60 | 4.80 | 4.62 | 4.50 | 4.60 | 0.0001 -> 0.0007 |
| 1.0 | 4.60 | 4.80 | 4.62 | 4.50 | 4.60 | 0.0003 -> 0.0013 |
| 4.0 | 4.60 | 4.80 | 4.62 | 4.50 | 4.74 | 0.0011 -> 0.0052 |

`|grad|` is identical across lr (`2.68e-4, 3.93e-4, 1.50e-4, 2.71e-4, 4.12e-4`): the lr only scales
the step. **No lr produces a rising `mean_rounds`**; the trend is flat and noise-dominated
(4.60 -> 4.80 -> 4.62 -> 4.50 -> 4.60). Lowering the step slows the drift but does not change its
direction, which is the signature of a wrong gradient direction, not a tuning problem.
