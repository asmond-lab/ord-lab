# Why run #44482450381's PPO updates degrade: the batch, measured

Diagnosis of the 40-update easy/off run in `artifacts/44482450381` (`main` at `72a9b48`,
`kl` never above 0.0098 against a 0.02 valve, rollouts 30 → 13 wins per 320 episodes, mean rounds
35.1 → 26.4, its own greedy read 4/20 → 0/20 clears). Every number below is a command run in this
session on the artifact or on the checkpoint it started from; nothing was tuned, and no map rule,
reward or seed band was touched.

The fix this note accompanies is `ppo.rs`'s `AdvantageNormalisation` plus
`batch::Payload::weights`; what it does **not** fix is in §6, and it is most of the story.

## 1. Verdict

The update is not moving a policy that knows how to win; it is moving a policy that samples almost
uniformly over ~100 legal actions, on the strength of **two to ten ±1 outcomes per update**, and
the batch's advantage is not a comparison between those actions. Three measured facts:

| # | Fact | Number |
|---|---|---|
| 1 | The sampled policy is a near-uniform draw | legal set 102.0, entropy 4.097 (`ln 102 = 4.625`), **top probability 0.100**, `P(advance) = 0.0064` |
| 2 | So the rollouts are random play, and most of them do not finish | 16 sampled episodes on train seeds `2000..=2015`: **2 wins, 8 losses, 6 truncated** at the 6,000-step cap; 116 decisions per round (the argmax read needs 24-41) |
| 3 | The advantage the update acts on is offset by the value head | over the 10 gradable episodes `V = +0.489` against outcomes averaging `-0.60`, so **`A = R - V` averages -1.089** (sd 0.816) |

At `γ = 1` every decision of an episode carries that episode's terminal `±1`, so what the loss adds up
is one bit of information repeated once per decision. On a batch of 10 gradable episodes the
surrogate's gradient mass — `Σ_decisions A`, the thing the clipped objective is a monotone function of
— splits:

```text
wins   2002 (1,286 decisions, A = +0.765)  +984
       2007 (3,951 decisions, A = -0.124)  -490   ->   +494
losses 2000 (1,333) -1,476     2001 (4,726) -7,221
       2003 (2,902) -3,770     2005 (749)   -787
       2010 (5,686) -9,513     2013 (3,435) -4,442
       2014 (1,395) -1,681     2015 (4,583) -10,876 ->  -39,764
total                                               -39,270
```

**The side that unlearns what the policy did outweighs the side that learns from a win 80.5 : 1.** A
surrogate whose net is `-39,270` lowers every action it sampled; what is left of the update is a drift
in the logit differences, and those differences *are* the greedy read (`top probability 0.100` — the
checkpoint's competence is a razor's edge over a near-uniform softmax).

Two more properties of the same batch:

* **A long episode outvotes a short one** because the loss averages over decisions. The batch above
  mixes a 749-decision loss with a 5,686-decision loss and a 3,951-decision win; the linear lane has
  normalised this away since it existed (`reinforce.rs`: "the per-episode `1 / steps_i` keeps a
  200-step episode from producing a gradient ~200x larger than a one-step one").
* **The episodes that dither are the ones that never train.** A truncated episode is dropped whole
  (`train_with`), so an episode that stalls in the shop costs the run 6,000 decisions of rollout and
  contributes nothing — including no penalty. At update 1, 12 of 32 episodes were truncated; by update
  40, 26 of 32 were, and 22,097 of 178,097 decisions (12%) trained.

## 2. What the extra 40 updates did to the policy

Measured on the run's own files, `eval-mlp --selection argmax --keep-actions`, seeds `4000..=4007`,
6,000 steps:

| | clears | mean rounds | decisions per round | free-action-guard steps | 창고 round trips |
|---|---|---|---|---|---|
| `easy-off-44219973651.json` (the run's start) | 2/8 | 38.2 | 24-41 | 9,760 | 8,521 |
| `train-mlp-easy-final.json` (40 updates later) | 0/8 | 31.8 | 100-207 | 40,678 | 32,216 |

The trained greedy read spends **92% of its steps in the guard**, blocking a 창고 `store`/`take` cycle
it re-enters: it reaches round 29-34 in the 6,000 steps the starting policy needed to finish round 41.
The "dies faster" the run's rounds report is this: the policy stops playing rounds, not that it loses
them.

## 3. What this commit changes

1. **The advantage is centred and scaled per update** (`AdvantageNormalisation`): mean and deviation
   taken over the update's *episodes* (`1 / T_episode` weighted), `A ← (A - mean) / deviation`. The
   same rules the linear lane has always had (`Baseline::Mean`, `AdvantageScale::Unit`), and no reward
   term: `R` is still the map's `±1`.
2. **A batch with one outcome does not move the policy.** `R - mean(R)` is exactly zero when every
   episode ended the same way, and a spread alone is not a signal — a value head that varies by state
   gives an all-loss batch a spread too, and normalising by it would turn the head's own noise into a
   direction. So the update tests its episodes' *outcomes* for contrast, not its advantages for
   variance. The line says `(one outcome: no comparison, the policy did not move)`; the value head
   still trains.
3. **A decision weighs `1 / T_episode`**, rescaled to a batch mean of `1.0` so the surrogate stays on
   the scale of the plain mean and `lr`/`target_kl` keep meaning what they were measured as.
4. Every update line reports the batch's uncorrected `adv=<mean>/<deviation>`, and
   `PpoUpdateReport` carries `mean_advantage`, `advantage_std` and `one_outcome`.

## 4. A/B on the real map (CPU, this machine)

`train-mlp`, easy/off, seeds `2000..=2007`, 8 episodes per update, 6,000 steps, `lr 1e-4`,
`epochs 4`, `minibatch 256`, `--init checkpoints/easy-off-44219973651.json`:

**A batch with a win in it (2 wins, 4 losses, 2 truncated)** — same rollout, both binaries:

| | policy_loss | kl | |θ| | 16-seed probe after the update |
|---|---|---|---|---|
| before | +0.8466 | 0.0031 | 20.773 → 20.741 | **1 win**, 9 truncated, 143 decisions/round, `P(advance)` 0.0053 |
| after | +0.0508 | 0.0035 | 20.773 → 20.789 | **3 wins**, 8 truncated, 121 decisions/round, `P(advance)` 0.0058 |

**The next batch, which held no win at all (0 wins, 5 losses, 3 truncated)** — `--init` the
checkpoint the 8-episode run above left behind, so both binaries saw the identical batch:

| | policy_loss | kl | weights the policy head moved |
|---|---|---|---|
| before | +0.5414 | 0.0070 | 57,287 of 283,906 |
| after | **0.0000** | 0.0000 | **0 of 141,953** (the value head trained 17,284) |

That is the regression `a_batch_with_one_outcome_in_it_leaves_the_policy_where_it_is` pins.

## 5. How this was measured

A throwaway harness (`ppo_probe`, kept out of the tree like `sim-opt-bench`) drives `EpisodeEnv`
through `or_ordr_learn::Sim` exactly as a sampled rollout does — `decision_features`, `CpuPolicy`,
`softmax_into`, `sample_index`, `seed_stream` — and reports, per episode: decisions, rounds, the mean
`V` and mean `A = R - V`, the mean entropy; and overall: legal-set size, entropy against `ln(legal)`,
top probability, `P(advance)`, the share of decisions that chose `advance`, and the advantage
distribution. The argmax numbers come from `eval-mlp --keep-actions`, which also reports the
free-action-guard steps and how many of them were 창고 round trips.

## 6. What this does not fix (and is most of the story)

* **The sampler is near-uniform.** `top probability 0.100` over 102 actions means the rollouts the
  lane learns from are essentially random play with a ~12% win rate; two to ten outcomes per update is
  not enough to justify `lr × optimizer steps` on 283,906 parameters. This is why the run cannot learn
  much, and why the greedy read — which is *only* the ordering of those near-tied logits — reshuffles
  on any update.
* **The greedy read is a razor's edge at this checkpoint.** Perturbing the starting weights with
  Gaussian noise of the same size as one update's parameter change (rms 0.00125, 3.2% of a typical
  weight's sd) gives 2/8, 3/8 and 1/8 clears on the same seeds the start scores 2/8 on. A trained step
  of that size gives 0/8 in both arms above, so a single update is worse than noise for the greedy
  metric — the two clears the start has both finish at round 41, i.e. they are marginal.
* **Truncation is free.** Dropping truncated episodes means the behaviour that stalls is the behaviour
  no update ever grades. The correct PPO treatment is to bootstrap from `V(s_T)` instead of discarding
  the episode; the lane's contract ("a truncated episode has no map outcome, so no step of it may
  train") is why it does not, and changing it is a design decision, not this fix.
* **`--episodes-per-update` is the information budget.** The two defects above both shrink as it
  grows; at 32 episodes an update still held only 6 gradable episodes by update 40 because the policy
  had learned to stall.

## 7. Reproduce

```sh
# the batch's own numbers, from the run's start
ordr eval-mlp --policy ../checkpoints/easy-off-44219973651.json --difficulty easy \
      --seed-start 4000 --episodes 8 --max-steps 6000 --selection argmax --keep-actions --out eval.jsonl
ordr eval-mlp --policy ../artifacts/44482450381/ord-lab-train-40/train-mlp-easy-final.json \
      --difficulty easy --seed-start 4000 --episodes 8 --max-steps 6000 --selection argmax \
      --keep-actions --out eval-final.jsonl

# §4, both arms
ordr train-mlp --difficulty easy --seed-start 2000 --episodes 8 --updates 1 --episodes-per-update 8 \
      --max-steps 6000 --lr 1e-4 --epochs 4 --minibatch 256 --device cpu \
      --init ../checkpoints/easy-off-44219973651.json --out arm.json --best-seeds 8 --best-seed-start 4000
```
