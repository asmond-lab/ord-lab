# Modelled scope gaps

## Action-feature collapse: measured, NOT the normal-gate cause (2026-11-14)

`feature_values` writes 18 `action:kind:*` one-hots, so every `fuse:<ability>` token sets the
same slot and every `research:<uid>` token sets `action:kind:research`. At round 8 on normal,
134 legal tokens produce only 44 distinct feature vectors; `warehouse:store:1..19` collapse into one
group of 19, `research:*` into one, `fuse:*` into one.

Priced on 20 normal seeds from `ck_norm10` with `Lcg::new(99)` (the eval stream):

| tokens | wins | mean boss hp left | mean fusions |
|---|---|---|---|
| all (125 distinct) | 1/20 | 2,522,367 | 76.8 |
| one representative per collapsed group | 2/20 | 2,843,310 | 78.7 |

Pruning the collapse does not raise wins and leaves more boss hit points. The uniform draw over
collapsed options is not the bottleneck, so the 16% residue is not a representation limit and no
schema widening is warranted on this evidence. Whether to close the gap anyway is an open modelling
question, not a measured gate dependency.

`EpisodeConfig::golden(seed)` is easy/41-round/compat and is the wrong base for a normal probe:
a probe built on it reported 10/10 wins where the gate logs 4/100. `EpisodeConfig::default()` with
`max_rounds = 66`, `profile = autonomous`, `control_mode = policy`, `story_track = cited-route`,
`hidden_track = cited-air`, and the `Lcg::new(99)` stream reproduces the gate's 1/10 shape.

## R00H is reachable, and reached (correction, 2026-11-14)

An earlier note in this session claimed `have_r00h` was never set in running code. That was wrong:
`episode.rs:5118` sets it from `boss_reward`'s tech field, and `boss_reward` maps `o01W` to
`(1500, 2, Some("R00H"))`. `hp[20]=$6f303157` = `o01W` (script :13424), so the round-20 boss is
the grant site. Measured on 20 normal seeds with `ck_norm10` and argmax selection:
**`have_r00h` was true in 20/20 runs.** `can_research` (`upgrades.rs:428`) therefore does not
block level 13+ in practice, and `R000`/`R002` are not locked out.

The research levels those runs reached (mean over 12 sampled runs) put `R000` at **8.8 of 21**
while gold peaked at a mean 8,870. Level 1..12 of `R000` costs 4,140 gold total (70 + 50 per level),
so the binding constraint is gold spent on other things, not the `R00H` gate.

## Round-50 boss bar is 20,800,000, not 2,900,000 (correction, 2026-11-14)

`round_spawn_units` on normal returns, per `diag_spawn50`:

| round | boss | hp | armor |
|---|---|---|---|
| 10 | o01V | 14,500 | 13 |
| 20 | o01W | 85,000 | 29 |
| 30 | o01X | 750,000 | 115 |
| 40 | o01Y | 2,900,000 | 170 |
| 50 | o01Z | **20,800,000** | 350 |
| 51 | 35 x o01U | 6,270,000 each | 58 |

Every earlier note in this session that divided `boss_hp_left` by 2,900,000 used the round-40 bar.
Against the real round-50 bar the residue distribution over the 96 logged losses is
min 0.1% / p25 13.4% / median 15.2% / p75 16.4% / max 18.1%, with 3 runs under 5%, 9 under 10% and
45 under 15%. The nearest loss (seed 680) left 0.13%, i.e. ~27,000 hp of 20.8M.

Consequences for the diagnosis: this is a tight band of near-misses, not a structural wall, so a
modest damage gain flips a non-trivial number of runs. The 4 logged wins all reached round 51, and
all 96 losses carry `boss_timeout=true` with `deaths=20/20` never consumed and `line` at 25..43
well under `line_limit(50)=100`, so the loss cause is exactly the surviving round-50 boss.
