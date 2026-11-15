# family_cem -- CEM search at family granularity

Driver: `crates/or-ordr-learn/examples/family_cem.rs`.

Question: `cem_bootstrap`'s token-priority CEM scored 0.0000 for 8 generations because the needle is
not at token granularity. `family_needle` showed the winning order is a *family* order (one rank per
clause of `rank_of(_, false)`) and that a uniformly random family order clears two fixed seeds
~14% of the time. This measures whether CEM finds one, how many samples it needs versus random
shooting, and what the resulting policy scores on a band the search never saw.

## Design

Search state is `run_cem`'s weight vector, but the draw is confined to **13 carrier slots**, one per
populated family rank, via `CemConfig::search_slots`. Decode: for every token identity slot,
`weights[slot] = raw[carrier_of(rank_of(token, false))]`; unranked tokens (rank 99) stay `0.0`.

* **`rank_of` is the probe's order, transcribed once** in the driver exactly as `family_needle`
  transcribes it (byte-identical apart from a comment; verified by diffing the two functions). What
  is *derived, never typed* is the family set and the token->slot->family map below: those come from
  calling `rank_of` on observed tokens.
* **Populated ranks are derived, never typed.** `build_space` calls `rank_of(token, false)` on the
  vocabulary (every token `wisp_probe`'s own order ever sees as legal, seeds `2500..2510`) and keeps
  the ranks that own at least one encodable token. Result: `[0, 1, 2, 3, 5, 6, 8, 9, 11, 14, 15, 16,
  17]` -- 13 ranks, matching fact 4. Ranks 4, 7, 10, 12, 13 are empty over this vocabulary, so 13
  values, not 18: an empty family has no slot to carry a weight and cannot be ordered against
  anything.
* **Carrier value = `CEILING + draw`, initial mean `CEILING` (100.0).** Ranked families must sit
  above the `0.0` unranked anchor or the decode describes a different policy space (one that prefers
  an unranked action over a ranked clause). The search therefore moves each family's weight,
  dominated by but not identical to its induced order; the reference order
  `CEILING - rank_of(_, false)` lies in the space and the initial mean is an all-tied order.
* **Score** = clear count over the selection band (seeds `3000, 3001`), 0/1/2 -> `{0, .5, 1}`.
  `argmax_episode`, `MAX_STEPS = 12_000`, `STALL_LIMIT = 400` consecutive equal observations.
* CEM: `population 24`, `elite_frac .25`, `sigma 1.5`, floor `.02`, flare `1.5`, ceiling `8.0`,
  24 generations.

### Seed bands

| purpose | seeds |
| --- | --- |
| vocabulary (probe play, never scored) | `2500..2510` |
| self-check replay (instrument only) | `2004..2014` |
| selection (CEM only sees these) | `3000, 3001` |
| training report | `3000..3020` |
| **holdout (never used to select)** | **`5000..5100`** |

`600..=619` was **not** used. `cem_bootstrap` calls it the project holdout, but its claim is
contested in this tree: `notes/cem_train_lane.md` records that `600..619` was the candidate panel
(`VALIDATION_BAND`) at one point, which makes it a training set for any checkpoint produced then.
`5000..5099` is inside `curriculum::TRAIN_SPLIT` (`2000..10000`), outside the contaminated
`0..300`, `10000..10300` and the planner-contaminated `500..=599`, and no other example or note
uses it.

### Self-check (in the driver, panics loudly)

1. Structural: `decode(CEILING - rank)` equals `CEILING - rank_of(token, false)` on **every** token
   identity slot -- i.e. the family lookup agrees with `rank_of` token by token.
2. Behavioural: the reference order must clear the `family_needle` band.

```
SELF-CHECK: decode drift vs rank_of(_, false) = 0 tokens
family-flat reference order on 2004..2014 = 10/10
```

Both lines were produced in every run below; the driver `panic!`s before the search if either
fails.

### Vocabulary / encodability

```
vocabulary: probe clears on 2500..2510 = 10/10, distinct legal tokens = 1146
tokens per family rank: {0:1, 1:70, 2:1, 3:9, 5:18, 6:1, 8:2, 9:1, 11:1, 14:2, 15:3, 16:10, 17:1, 99:1026}
families populated = [0, 1, 2, 3, 5, 6, 8, 9, 11, 14, 15, 16, 17], encodable ranked tokens = 120, unencodable = 47
```

Per-family carrier slots (0-indexed feature slot, printed by the driver):

```
family  0: tokens=  1 carrier_slot= 913  open_evolution
family  1: tokens= 70 carrier_slot=  65  fuse:*
family  2: tokens=  1 carrier_slot= 912  open_wisp
family  3: tokens=  9 carrier_slot= 916  select_wisp:*
family  5: tokens= 18 carrier_slot=  66  research:*
family  6: tokens=  1 carrier_slot= 897  buy_h0ax
family  8: tokens=  2 carrier_slot=  61  buy_h06f / buy_h0az
family  9: tokens=  1 carrier_slot=  51  buy_supply
family 11: tokens=  1 carrier_slot=  64  dig / wildcard*
family 14: tokens=  2 carrier_slot= 984  open_e0**
family 15: tokens=  3 carrier_slot= 959  navi:gPo:*
family 16: tokens= 10 carrier_slot= 910  navi:*
family 17: tokens=  1 carrier_slot=  50  advance
```

The 47 unencodable tokens (no slot that is `1.0` for them alone among non-same-family tokens) stay
at `0.0`, below every ranked family -- the same treatment `priority_encode` gives them, so they are
never preferred over a ranked clause. The driver verifies they inherit nothing from the decode:

```
unencodable tokens that still read a carrier slot (inherit a family weight): 0/47
```

## Measurements

Command (both runs; the only difference is `--cem-seed`):

```
cargo run --release -p or-ordr-learn --example family_cem -- \
  --population 24 --generations 24 --budget 576 --density 400 --correlate 120 [--cem-seed N]
```

Wall clock 482 s (default CEM seed) and 440 s (`--cem-seed 424242`) on this workstation.

### 1. Convergence -- per generation (default CEM seed `0x0FA10001`)

```
gen | best | mean | elite | sigma
  0 | 1.0000 | 0.0625 | 0.2500 | 1.5000
  1 | 1.0000 | 0.3125 | 1.0000 | 0.8915
  2 | 1.0000 | 0.7500 | 1.0000 | 0.8452
  3 | 1.0000 | 0.7917 | 1.0000 | 0.7115
  4 | 1.0000 | 0.8750 | 1.0000 | 0.8179
  5 | 1.0000 | 0.8542 | 1.0000 | 0.5281
  6 | 1.0000 | 0.9375 | 1.0000 | 0.5029
  7 | 1.0000 | 0.9167 | 1.0000 | 0.5958
  8 | 1.0000 | 0.8750 | 1.0000 | 0.6183
  9 | 1.0000 | 0.9583 | 1.0000 | 0.3382
 10 | 1.0000 | 1.0000 | 1.0000 | 0.2769
 11 | 1.0000 | 1.0000 | 1.0000 | 0.4153
 12 | 1.0000 | 0.9792 | 1.0000 | 0.6230
 13 | 1.0000 | 1.0000 | 1.0000 | 0.4313
 14 | 1.0000 | 0.8333 | 1.0000 | 0.6469
 15 | 1.0000 | 1.0000 | 1.0000 | 0.5371
 16 | 1.0000 | 0.9375 | 1.0000 | 0.8056
 17 | 1.0000 | 1.0000 | 1.0000 | 0.6342
 18 | 1.0000 | 1.0000 | 1.0000 | 0.9513
 19 | 1.0000 | 0.8125 | 1.0000 | 1.4270
 20 | 1.0000 | 0.9167 | 1.0000 | 0.8702
 21 | 1.0000 | 0.9792 | 1.0000 | 0.5297
 22 | 1.0000 | 1.0000 | 1.0000 | 0.5109
 23 | 1.0000 | 1.0000 | 1.0000 | 0.7664

CEM scored 576 candidates (1152 episodes); first clear at candidate 13, first 2/2 at candidate 13
```

`best_score` is 1.0 from generation 0 because 24 draws at `sigma 1.5` already contain a 2/2 order
(15% density). `mean_score` is the informative trajectory: 0.06 -> 0.94 within six generations,
reaching 1.0 at generation 10. Sigma follows the elite spread and oscillates between 0.28 and
1.43; it never flares at the 8.0 ceiling after generation 0, because no generation is fully tied.

Second CEM draw (`--cem-seed 424242`) reaches the same endpoint on a different path: generation 0
`best=1.0, mean=0.0417`, then generations 1-5 are all-tied at 0.0 and sigma flares 1.5 -> 5.92;
generation 6 rediscovers a clear, generation 11 reaches `mean=1.0`, and the run ends at
`mean=0.9792`. First clear at candidate 23 there, i.e. 23 of 576. That is the tie path
`run_cem`'s flare guard exists for, observed live.

### 2. Sample count, and random shooting at the same budget

```
random shooting: 576 candidates, wins histogram (wins: candidates) = [493, 7, 76]
first clear at candidate 5, first 2/2 at candidate 5, best wins = 2
```

* First clear, CEM: candidate **13** on the default seed (`0x0FA10001`) and **23** on
  `--cem-seed 424242`. (An earlier revision of the driver used CEM seed `0xFA110001` and reported 5;
  that log was overwritten when the constant changed, so it is not quoted as a retained number.)
* First clear, random shooting with the identical sampler and mask: candidate **5** in every run --
  that draw is fixed by its own seed (`0xFA110BEE`).
* 576 random draws at `sigma 1.5`: 83 clear at least one selection seed, 76 clear both -> 13.2%;
  7 clear exactly one.

Density of the family-order set on `{3000, 3001}` measured with a separate draw
(`0xFA11DE05`, 400 candidates):

```
60/400 clear both (15.00%), 68/400 clear at least one
histogram = [332, 8, 60]
```

So: **CEM needs 13-23 candidates to find a clear; random shooting needs 5.** At this budget CEM buys
nothing on the time-to-first-clear axis -- the needle is dense enough that the first generation
already contains it. What CEM does buy is the *converged* policy (below). Its one visible advantage is recovery:
on `--cem-seed 424242` a fully tied generation 0 left five all-tied generations, and the sigma flare
is what found a clear again at generation 6.

### 3. Final policy: held-out clear rate and unit-count-0

```
CEM best: train 3000..3020 = 20/20 clears, 20 ucz
CEM best: holdout 5000..5100 = 100/100 clears (1.0000), 100 ucz (1.0000), 0 stalled
CEM best: end round on holdout clears min/median/max = 41/41/41
CEM best: induced family order = 9 > 3 > 14 > 11 > 15 > 2 > 16 > 8 > 1 > 5 > 17 > 0 > 6

random best: train 3000..3020 = 20/20 clears, 20 ucz
random best: holdout 5000..5100 = 100/100 clears (1.0000), 100 ucz (1.0000), 0 stalled
random best: end round on holdout clears min/median/max = 41/41/41
random best: induced family order = 3 > 14 > 15 > 16 > 6 > 0 > 2 > 1 > 11 > 8 > 5 > 9 > 17
```

`ucz` here is `EpisodeResult::ucz_strict` (`win && line.is_empty()`), the field `ucz_probe` reports
as `unit_count_zero`. The second CEM seed's best policy also scores 100/100 clears and 100/100 ucz
on `5000..5100`, with a third distinct induced order (`8 > 14 > 15 > 16 > 0 > 2 > 6 > 1 > 11 > 3 > 5
> 9 > 17`). Every run clears at round 41 exactly.

Three different orders all reach 100/100 and 100/100 ucz: the winning family orders are not unique,
and the search is not finding "the" answer but any member of a broad set.

### Selection score predicts holdout

To check the final 100/100 is not a lucky draw, 120 random family orders were scored on the
selection pair and on the holdout pair `{5000, 5001}`, then on the full holdout band:

```
selection-vs-holdout on 120 random family orders (selection [3000, 3001], holdout pair [5000, 5001]):
  both: 13, selection only: 0, holdout only: 0, neither: 107
  of the 13 drawn orders that cleared selection: mean holdout clears = 92.92/100, all-clear: 8
```

The two bands agree perfectly on the pair (0 discordant of 120). But clearing *both* selection seeds
does not guarantee the whole holdout: 8 of 13 did, the rest averaged 92.92/100. So a `best_score`
of 1.0 on a 2-seed panel is a necessary but not sufficient indicator of a 100% policy -- the CEM
result's 100/100 is stronger than its selection score implies, not weaker.

## Verdict

**Family-granularity CEM converges, and it converges immediately.** There is a clear in generation 0
of every seed tried; `mean_score` climbs to ~1.0 within 6-11 generations. On the seed where
generation 0 was fully tied (completely unlucky draw, `mean=0.0417`), sigma flared 1.5 -> 5.92 over
generations 1-5 and CEM recovered a clear at generation 6. The found policies clear 100/100 holdout
seeds with 100/100 unit-count-0, at round 41, and generalize from a 2-seed selection panel.

**It is not more sample-efficient than random shooting here, and the experiment cannot show that it
is.** The family-order density is 15%, so the first 24-candidate generation contains the needle with
probability `1 - 0.85^24 ~ 98%`. CEM's advantage would appear only where the density is much
smaller -- it is not measurable at this granularity. The one place CEM demonstrably helped is
recovery: on `--cem-seed 424242` generation 0 is a near-tie (`mean 0.0417`), generations 1-5 are
fully tied at 0.0, and the sigma flare (1.5 -> 5.92) found a clear again at generation 6; a plain
random shooter would not have adapted its sigma there.

## What this does NOT establish

* **That CEM is the right search.** Random shooting at the same budget found a policy with the same
  100/100 holdout score. The comparison shows CEM is not *worse* and that it converges and
  stabilizes, not that it is better.
* **That the order found is meaningful as strategy.** Family 9 (`buy_supply`) is first in the
  default CEM run's order and 12th in the random run's; family 3 (`select_wisp`) is first in the
  random run's order and 12th in the second CEM run's -- yet all three clear 100/100 with 0 lanes
  left. This measures reachability of the win condition, not a unique or interpretable build order.
* **Anything about token-granularity search.** The 0/400 token-level needle is untouched; this
  searches family orders only, and the 47 tokens with no identity slot (4.1% of the vocabulary) are
  frozen at weight 0.0 and cannot be ranked at all here.
* **Anything about other difficulties or tracks.** Easy, `profile=autonomous`,
  `control_mode=policy`, `story_track=cited-route`, `hidden_track=cited-air`, `wisp_track=held` only.
* **That the unranked-at-0.0 decode is necessary.** Only this decode was searched. Whether a decode
  that lets unranked tokens float would do better is unmeasured.
* **Any claim about seeds outside the bands.** `2000..2099` was not used for selection or holdout;
  `0..299` and `10000..10299` were never touched.
* **Robustness of the 15% density.** It is one draw of 400 candidates on one 2-seed panel; the
  standard error at n=400 is about +/-1.8 percentage points, unmeasured at other panels.

## Verification

```
cargo test --workspace --release    # exit 0, 691 passed across 9 targets
```

Nine targets ran with 3 + 257 + 4 + 282 + 120 + 25 tests; the two doc-test targets hold 0.

The first attempts failed for two environment reasons, neither caused by this change:

1. `LNK1104: cannot open file ... induced_family_needle.exe` -- a concurrent sibling process held
   the release artifact. Retried after it exited.
2. `error[E0433]: failed to resolve: use of undeclared type Selection` in `or-ordr-cli/src/main.rs`
   -- another agent was mid-edit on the CLI (`lib.rs` re-exported `Selection` before `main.rs`
   consumed it). Retried until that edit landed; `or-ordr-cli` then compiled.

Neither was "fixed" by editing code. The new example itself is clean under
`cargo clippy --release -p or-ordr-learn --example family_cem -- -D warnings` (exit 0).

Scratch run logs: `notes/_family_cem_run_final.txt` (default seed, the table above) and
`notes/_family_cem_run_seed2.txt` (`--cem-seed 424242`). Test log: `notes/_family_cem_tests.txt`.
