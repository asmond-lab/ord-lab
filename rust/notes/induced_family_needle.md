# Does an INDUCED family grouping preserve the win? (2026-11-13)

## Why this question exists

`family_needle` measures 15% density for random **family** orders, but its families come from
`rank_of(token, false)` - a hand-transcription of `wisp_probe::choose`'s priority list. That is
the grouping of the hand-written answer. So 15% answers "if you know the right grouping, can you
find the order?", not the question a learner faces.

This note measures the honest version: group tokens by **action prefix** (the part before the
`:`, which the environment exposes), and ask whether a random permutation of *those* groups can
still clear. Ambiguity in "the prefix" is real - `navi:gPo:2` has one prefix (`navi`) or two
(`navi:gPo`) - so the measurement sweeps the granularity.

Implemented in `crates/or-ordr-learn/examples/induced_family_needle.rs`, `--segments k`.

## Harness validation (this is the load-bearing part)

Two arms run inside every invocation so a 0/10 can never be mistaken for a finding:

1. **SELF-CHECK** - the known-good hand order expressed at the grouping under test
   (`weight = CEILING - rank_of(token, false)`, ties preserved so the mask breaks them).
   If this cannot clear, the grouping cannot express the win at all.
2. **DIAGNOSTIC** - the same hand order at full TOKEN granularity
   (`rank_of(token, true)`). This must be 10/10 at every `--segments` setting; it is the
   invariance check. If it moves when the grouping moves, the harness is broken, not the grouping.

Two earlier revisions of this file failed its own self-check and were fixed rather than
reinterpreted - and the failures were all construction errors in my code, not facts about the map:

| bug | symptom | fix |
|---|---|---|
| uniqueness check rejected any other token claiming a slot | 42/53 tokens unencodable | allow same-family sharing, as the reference does |
| alphabetical order demanded to clear | 0/10 at every granularity | an arbitrary order proves nothing; use the known-good order |
| weights re-ranked families densely by sort position | `navi:gPo:1` outranked `gPo:3`, 0/10 everywhere | `CEILING - hand_rank`, preserving ties |

## Results

Seeds 2004..2014 (the band `family_needle` uses, so densities are comparable).
`--count 1` for the arms; the 400-candidate density is the last row.

| grouping | families | SELF-CHECK | DIAGNOSTIC | verdict |
|---|---:|---:|---:|---|
| 1 segment (`navi`) | 31 | **0/10** | 10/10 | cannot express the win |
| 2 segments (`navi:gPo`) | 348 | 10/10 | 10/10 | can express the win |
| 3 segments | 1143 | 10/10 | 10/10 | can express the win |

The DIAGNOSTIC column is 10/10 at all three settings, so the harness is sound and the 1-segment
0/10 is a property of the grouping.

## What the 1-segment failure means

`navi:*` collapsing into one family is fatal. The hand plan needs `navi:gPo:3` before
`navi:gPo:2` before `navi:gPo:1` - the royal ladder - and a one-segment grouping gives all three
the same weight, so their relative order falls back to the mask's order. That ladder is not
decoration: without it the run does not clear in 10 seeds.

So "the action prefix" is **not** a grouping a learner can adopt blindly. It has to be at least
two segments, and the choice of depth is itself a modelling decision with a large effect on
whether the win is reachable at all. That is a real constraint on the search design and it was
not visible before this measurement.


## 400-candidate density at 2 segments (measured, 2026-11-13)

The table above used `--count 1` per arm. The density question needs the same budget
`family_needle` was measured at, so the run was repeated at `--segments 2 --count 400`:

    induced families that the hand order ranks = 117, unranked = 212   (348 total)
    encodable tokens = 1100/1147
    SELF-CHECK: hand-written order at induced-family granularity = 10/10
    DIAGNOSTIC: hand order at TOKEN granularity = 10/10
    REPLICA of family_needle family-flat arm = 10/10
    random INDUCED-family orders (348 families): 0/400 clear all 10 seeds,
                                                 0/400 clear at least one
    density = 0.00%
    max round reached histogram: {"<=2": 333, "3-9": 54, "20-40": 5, "10-19": 8}

**This is the sharpest result in the file, and it is negative for the induced grouping.**
All three validity arms pass in the same process, so the 0/400 is not a harness fault:
the grouping *can* express the win (self-check 10/10) and the harness is grouping-invariant
(diagnostic 10/10), yet 400 uniform draws from the 348-family permutation space found
**not one order that clears even a single seed**. 333 of 400 candidates never passed round 2.

### What this rules out

Supporting a uniform random family order over the *induced* 2-segment grouping is not a
reachable search problem at this budget. `family_needle`'s 15% density does **not** transfer
from the hand grouping (13 families) to the induced grouping (348 families): 15% -> 0%.
The hand grouping is small because it encodes the answer; the induced one is 27x larger and
buys nothing, because 212 of its 348 families are unranked by the hand plan and therefore
compete with the 117 that matter.

### What it does NOT rule out

- `family_cem`'s CEM result is unaffected and still stands: over the **hand** 13-family
  parametrisation it reached train 20/20 and holdout 100/100 ucz, with a family-order density
  of 15% (60/400). That search is reachable.
- A *learned* grouping could still work; what is dead is the specific cheap shortcut of
  "group by action prefix, then permute the groups uniformly".
- Nothing here says the win is unreachable by an actual learner - only that the induced
  grouping at uniform density does not expose it to random search.

### Consequence for the design

Grouping depth is a modelling decision that decides reachability (§ above), and the cheap
inductive bias (action prefix) is not the right one. The defensible next step is to stop
treating "group tokens" as a free parameter and either (a) let the learner rank *tokens*
directly (1146-dim, the `priority_encode` space), or (b) derive the grouping from data the
environment exposes rather than from the hand plan - and measure its density before
building any search on top of it.
