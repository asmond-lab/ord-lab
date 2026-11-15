# `unit_count_zero` under the winning priority policy (easy)

**Answer: `unit_count_zero = 10/10`.** Every one of the ten `wisp_probe` winning seeds also wins
with `line.len() == 0`. The strict metric is reachable with a *fixed* policy on easy, and the 10/10
is not an artefact of the win condition — it is a measured zero on ten runs that also had to survive
a boss round that turns any surviving lane row into a loss.

Requirement (3) ("unit-count-0 clear >= 90% on easy") is therefore attainable in principle: a policy
exists that scores 10/10. The remaining work is making the learner find it, not moving the goal.

- Command: `cargo run --release -p or-ordr-learn --example ucz_probe` (cwd `rust/`)
- Raw output: `rust/notes/ucz_probe_output.txt` (92 lines, verbatim)
- Structural checks: `cargo run --release -p or-ordr-learn --example ucz_round40_check`
- Seeds: 2000..2009, the same population and the same config and the same priority order as
  `examples/wisp_probe.rs` (`SEEDS`, `probe_config`, `choose`). `wisp_probe.rs` is untouched.

## 1. Where the number comes from

`wisp_probe` reports `won=true` for all ten seeds but never looks at the lane, so it cannot say
whether a win is also a `unit_count_zero` win. `ucz_probe` is a separate example that reuses
`wisp_probe`'s exact `probe_config` and `choose` (the two functions are byte-identical apart from
one comment) and only *observes*: it records `line.len()` after every `advance` and prints
`line_count_at_win=`, `ucz_strict=`, and a `unit_count_zero=<n>/10` tally. It does not alter the
policy, the map, a rule, a constant, or the damage model.

`ucz_strict` is `result.win && line.len() == 0` — the same predicate as
`curriculum::unit_count_zero_live` (`!lost && round >= end_round && line_len == 0`) and as
`notes/unit_count_zero.md` §5. No `qp` variant is used anywhere in this measurement.

### Reproducibility and one trap

The first run of this probe reported numbers that disagreed with a *stale* `target/release` binary
of `wisp_probe` (army 30 / gold 4029 vs army 32 / gold 8085 for seed 2000). Rebuilding both examples
from source made them agree exactly on all ten seeds:

| seed | 2000 | 2001 | 2002 | 2003 | 2004 | 2005 | 2006 | 2007 | 2008 | 2009 |
|---|---|---|---|---|---|---|---|---|---|---|
| wisp_probe army | 32 | 34 | 37 | 35 | 28 | 35 | 30 | 24 | 31 | 34 |
| ucz_probe army | 32 | 34 | 37 | 35 | 28 | 35 | 30 | 24 | 31 | 34 |

Identical output across repeated runs (`diff` of two consecutive runs: empty). Anyone reproducing
this must `cargo run` (or rebuild first); executing a leftover `target/release/examples/*.exe`
silently measures old code.

## 2. The tally

```
royal-first clears=10/10
unit_count_zero=10/10
```

Per seed, at the terminal step:

| seed | rounds | won | line_count_at_win | army | gold | story_stage | deaths_left | max line (round) |
|---|---|---|---|---|---|---|---|---|
| 2000 | 41 | true | 0 | 32 | 8085 | 6 | 20 | 15 (r1) |
| 2001 | 41 | true | 0 | 34 | 4023 | 5 | 20 | 5 (r1) |
| 2002 | 41 | true | 0 | 37 | 4073 | 6 | 20 | 29 (r19) |
| 2003 | 41 | true | 0 | 35 | 8070 | 6 | 20 | 12 (r19) |
| 2004 | 41 | true | 0 | 28 | 4094 | 6 | 20 | 17 (r19) |
| 2005 | 41 | true | 0 | 35 | 4158 | 5 | 20 | 9 (r19) |
| 2006 | 41 | true | 0 | 30 | 4084 | 5 | 20 | 46 (r19) |
| 2007 | 41 | true | 0 | 24 | 4019 | 6 | 20 | 0 (none) |
| 2008 | 41 | true | 0 | 31 | 8056 | 6 | 20 | 17 (r19) |
| 2009 | 41 | true | 0 | 34 | 4063 | 5 | 20 | 54 (r19) |

`deaths_left = 20` on every seed means *no death credit was ever spent* (`episode.rs:2827-2836`:
`deaths` is remaining credits, initialised to 20; `deaths_lost` counts credits actually spent and is
what `wisp_probe`'s `deaths=20` line has been misread as). The lane never reached the easy cap of 100
(`Difficulty::line_limit`: easy/normal 100), so credit exhaustion was never close.

`rounds=41` is the terminal round number after the increment; the winning round *played* is 40,
which is the easy `end_round` from the map (`notes/unit_count_zero.md` §1). `first_empty_run` is
40 of 40 for every seed except 2001 (39) and 2007 (1): the lane is empty for the entire back half of
every run.

## 3. Characterisation: what distinguishes these winners

Outcome "10/10 have line 0", so §2 of the brief applies rather than §3. The interesting fact is not
that they are all zero at the end — it is *where the lane lived and why it went away*.

### 3.1 The lane empties mid-game, well before the win

Rounds with a non-zero lane, per seed (`line_nonzero` lines in the raw output):

| seed | rounds with `line > 0` | last non-zero round | first permanently empty round |
|---|---|---|---|
| 2000 | r1:15, r2:3, r18:1, r19:3 | 19 | 20 |
| 2001 | r1:5, r18:3 | 18 | 19 |
| 2002 | r16:16, r17:15, r18:20, r19:29 | 19 | 20 |
| 2003 | r15:2, r16:6, r17:7, r18:6, r19:12 | 19 | 20 |
| 2004 | r18:6, r19:17 | 19 | 20 |
| 2005 | r17:4, r19:9 | 19 | 20 |
| 2006 | r1:8, r16:13, r17:27, r18:39, r19:46 | 19 | 20 |
| 2007 | none | — | 1 |
| 2008 | r17:7, r18:12, r19:17 | 19 | 20 |
| 2009 | r2:3, r16:9, r17:30, r18:42, r19:54 | 19 | 20 |

So the lane is *not* empty early in general: seeds 2002/2006/2009 carry 29-54 live units through
round 19, i.e. the army is visibly behind the wave from r15-r19. It then goes to zero and stays
zero for the final 20 rounds. The win is not "cleared the last wave"; it is "cleared the danger
window that was about to overflow the cap, then out-scaled the spawns".

Rounds 21-39 never show a single live unit in any of the ten runs. That span is 19 normal rounds of
35 spawns each (`round_spawns` / `round_spawn_units`: 35 identical units, or the boss alone on
`round % 10 == 0`), so the army at r20+ kills the entire wave inside its round. That is the
mechanism: the ramp is front-loaded.

### 3.2 Why those survivors are not "the last round's spawns"

`notes/unit_count_zero.md` §3.1 is correct that a round ends on its spawn budget, not on an empty
lane — but that is not how these winners leave a non-zero lane. Two independent checks
(`examples/ucz_round40_check.rs`, both asserted, both able to fail):

1. **Round 40 spawns exactly one unit, and it is the boss.** `round_spawn_units` returns
   `vec![boss_id(round)]` on `round <= 50 && round % 10 == 0`; measured:
   `round40 spawns=1 raws=[o01Y] hp_total=2465000`.
2. **A boss still in the line at the round's end is a loss, not a win.** `combat.finish`
   (`episode.rs:5271-5288`) sets `boss_timeout` and `lost` when a `boss_raw` row survives, citing
   `Vfo` (`:31503-:31515`). Measured with an empty army at round 40:
   `status=Lost lost=true boss_timeout=true line=1`. So a win can never carry the final round's
   spawn: if the boss lives, the episode is lost. The brief's hypothesis "surviving lane units are
   the last round's spawns that were never killed" is *impossible* on easy — it would be a loss.

Therefore any non-zero line at a win would have to be a unit from an earlier round that survived
both its own round and round 40. That is representable (`ucz_round40_check` claim 3: injecting one
unkillable leftover before the final `advance` yields `won=true ... line=1`), so the metric is not
vacuous — the 0 is a real 0 and not forced by the definition. It just does not happen under this
policy on these seeds.

### 3.3 What the surviving rounds would have taken to clear

`capacity` rows give, for each round that kept a live unit, the round's total spawn HP and the
army's single-target round damage entering that round (army swings for that round's clock against
the first spawn's armour):

```
r19 seed=2002: spawn_hp=196000 round_dmg=146927 ratio=1.33
r19 seed=2006: spawn_hp=196000 round_dmg=110473 ratio=1.77
r19 seed=2009: spawn_hp=196000 round_dmg=113183 ratio=1.73
r19 seed=2001: spawn_hp=173950 round_dmg=278569 ratio=0.62
r19 seed=2003: spawn_hp=196000 round_dmg=272699 ratio=0.72
```

`ratio > 1` means the army could not have cleared that round even with every swing on one target,
i.e. those rounds were capacity-bound, not mis-prioritised. `ratio < 1` (2000 r18/r19 at 0.80/0.88,
2001 r18 at 0.62, 2003 all of r15-r19 at 0.33-0.72) means the army *could* have cleared and did not:
target selection spent swings across 35 units rather than finishing them, and overkill was wasted.
Both regimes exist in the same ten seeds, which is the honest answer to "did the priority policy
not prioritise clearing": for some seeds yes, for others the round was unwinnable at that army size.

The spike is transient either way. Every one of those seeds is empty from the next round onward
because 35 spawns/round of the same raw is a linear ramp while the army's damage compounds through
the shop/fusion/research order; once the army passes the wave's HP it stays past it.

Note also that on easy the round clock is generous: `round_seconds` (`episode.rs:137-144`) is 60 s on
boss rounds (`round % 10 == 0 && round <= 50`) and 35 s on rounds 1-49. Round 19 has 35 s for 35
spawns of 5,600 HP each (`spawn_hp=196000`). The 35-unit wave is not time-starved; the army's DPS
is the binding constraint.

## 4. Wider sweep (same policy, more seeds)

To check that 10/10 is not a lucky ten, the same probe was run over seeds 0..1000 via its optional
`argv[1] argv[2]` range (default remains the `wisp_probe` ten):

```
royal-first clears=1000/1000
unit_count_zero=1000/1000
```

`last_nonzero_round` over those 1000 runs: `none` 96, r1 37, r2 12, r3 3, r4 9, r5 1, r15 1, r16 2,
r17 8, r18 38, **r19 793**. Never later than 19. That is the shape of the finding: the lane is a
round-15-to-19 phenomenon on easy, and it is always resolved by round 20.

## 5. What this does and does not establish

Establishes:
- Under the fixed `royal-first` policy, `unit_count_zero` is 10/10 on seeds 2000..2009 and 1000/1000
  on seeds 0..1000. Requirement (3) is attainable; no structural obstacle exists.
- The strict metric is not vacuous: `win && line > 0` is representable on easy and was constructed.
- A surviving final-round boss is a loss, so "win by leaving the last wave alive" is not a thing on
  easy.

Does not establish:
- That the *learner* will find such a policy. The 0/100 untrained baseline is unaffected by this
  measurement; the gap between the untrained policy and this fixed policy is the real work.
- Anything about normal/hard+, where `end_round` is 50 and 65, boss rounds after 50 add a boss on
  top of 35 spawns (`round_spawn_units`: `round > 50 && round % 5 == 0` inserts the boss), and the
  lane limit tightens. The easy result must not be extrapolated.
- That `ratio < 1` rounds are "the policy's fault" in a scoring sense — the probe measures damage
  capacity, not whether clearing earlier would have cost army growth elsewhere.

## 6. Files

- `crates/or-ordr-learn/examples/ucz_probe.rs` — the measurement (reuses `wisp_probe`'s config and
  priority order verbatim; adds `line_count_at_win`, `ucz_strict`, per-round lane/army/gold,
  capacity, royal timeline, and the `unit_count_zero=` tally; optional `lo hi` seed range).
- `crates/or-ordr-learn/examples/ucz_round40_check.rs` — three deterministic assertions backing §3.2
  and the non-vacuity claim. No timing, no wall-clock dependence.
- `crates/or-ordr-learn/examples/wisp_probe.rs` — untouched.
- `notes/ucz_probe_output.txt` — verbatim output of the ten-seed run.
