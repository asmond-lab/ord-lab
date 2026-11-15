# Story HP ladder (Easy) and what a story kill pays

Measured with `cem_driver dps --seed 2000` on the current build.

| stage | unit | HP | cumulative |
|---|---|---|---|
| 0 | n000 | 31,590 | 31,590 |
| 1 | n002 | 114,817 | 146,407 |
| 2 | n003 | 382,725 | 529,132 |
| 3 | n004 | 928,935 | 1,458,067 |
| 4 | n005 | 2,005,290 | 3,463,357 |
| 5 | n006 | 5,265,000 | 8,728,357 |
| 6 | n007 | 9,495,000 | 18,223,357 |
| 7 | n008 | 20,313,000 | 38,536,357 |
| 8 | n00A | 44,651,250 | 83,187,607 |
| 9 | n001 | 51,750,000 | 134,937,607 |
| 10 | n00C | 63,000,000 | 197,937,607 |
| 11 | n00D | 69,750,000 | 267,687,607 |
| 12 | n00B | 85,500,000 | 353,187,607 |
| 13 | n009 | 129,960,000 | 483,147,607 |

`story_attack` (`env.rs`, added 12:57 by a concurrent lane) charges one round of the
army's DPS: `sum(unit_dps) * round_seconds`. Lumber is only paid by boss kills and by
story rows; the stage that grants `e01a` is **stage 9 (n001)**, the tenth body, at
51,750,000 HP - cumulative 134.9M, i.e. 40% of the whole ladder.

The best checkpoint I produced peaks at **8,369 army DPS** (round 8, army 20), so one
`story_attack` is ~293k damage against that ladder. Reaching stage 9 needs ~460 such
uses at that DPS, which is more steps than the episode has.

## Where the top-tier gate actually is

`TR01..TR30` each need one `h04S`, and `h04S` has exactly one producer in the whole map:
`open_e01A:Gc` (`env.rs:1745`). So the top-tier branch is gated on a story stage whose
HP is 51.75M. That is the structural reason `high_made` stays 0.

The alternative high-damage branch (no `h04S`) exists and is reachable by depth:
`h031` (200,000 dmg, `A00H`, 3 lumber), `h09V` (287,500, `IF05`, 3 lumber),
`h04Q` (242,500, `IM05`, 10 lumber), `h081` (250,000, `IM12`, 10 lumber).
A policy that built those would still not raise `top_tier` (`env.rs:1697`
`top_tier_abilities` requires `A07O` on a hero, or A905/A906/A907/A909; h031/h09V/h04Q
carry none of those), but it could kill the 750,000 HP round-30 boss.

## Opportunity counter

`cem_driver opp --policy <ckpt> --seed 2000` walks one episode and counts the steps
where the mask legally offered a recipe whose output is a depth>=3 unit, or any TR recipe:

    deep_recipe_kinds 114
    tr_recipe_kinds 30
    steps_with_deep_recipe_offered 0
    steps_with_tr_recipe_offered 0
    max_depth_unit_held 2

On seed 2000 the mask never once offered a depth-3 or TR recipe in the whole episode.
The cross-check on other seeds is seed-dependent, not absolute:

| seed | rounds | steps with a depth>=3 recipe offered | depth-3 fusions taken | max depth held |
|---|---|---|---|---|
| 2000 | 25 | 0 | 0 | 2 |
| 2003 | 29 | 24 | 1 (`A00R` -> h01P) | 3 |
| 2005 | 28 | 0 | 0 | 2 |

`A00R` needs h01J + h01A + h00X and yields h01P (5,500). It was offered and taken once on
seed 2003, so the depth-3 tier is *reachable* but rare, and **no TR recipe was ever offered
on any seed** (`steps_with_tr_recipe_offered` = 0 everywhere) because `h04S` never enters
the army. The bottleneck is upstream of the policy: the army almost never holds a
convergent set of depth-2 ingredients at the same time.
