# Reachability of unit-count-0 on easy (≥90% of 100 episodes)

Analysis only. No training was run and no source was changed; every number below is
computed from the map tables in `waves/ordr-2331-rules/unpack/` and the simulator in
`rust/crates/or-ordr-core/src/{env,episode}.rs`, or read from the frozen oracle
(`ordr/`) where it matches the map. Citations are `war3map-recovered.j:<line>` unless a
file is named.

## Verdict first

**(b) — reachable only in a narrow strategy window. Not (c): the cap/spawn numbers leave
room. Not (a) "with good play" in the ordinary sense: the median good build wins the
episode but not unit-count-0. And as the code stands today it is effectively (c),
because the Rust mask hides the one action the target needs (select-wisp choice).**

- The cap/spawn numbers are *not* miscalibrated: an army that reaches the deep fusion
  tier clears every round of the game, including round 40. The DPS ceiling is ~2.6M for
  one 42-wisp unit (`h03M`, recipe `YY11`, no gold, no lumber, no CHTC).
- The reason 0/100 is measured is that the policies do not fuse. A hoard-only army dies
  at round 13 in this model — the exact measured median — because 2 random wisps per
  round cannot keep up with 35 units per round. A greedy shallow fuser dies around
  round 21. Neither is a structural wall; both are DPS-per-unit failures.
- The one place the numbers are genuinely tight is round 40: the last boss
  (`o01Y`, 2,465,000 HP, 170.1 armour) is only in range for about 8 s in the 60 s round,
  and only the `h03M` class of unit kills it in that window. Every other top-tier unit is
  2–10× short on boss damage. So a UCZ win is effectively a "did you build `h03M` (or an
  equivalent 6.8M-damage combination)" check.
- `h03M` needs 42 specific base wisps. With 83 random wisps (the whole-game supply) the
  chance that the inventory covers that multiset is **22.5%**. With **5 chosen
  (select) wisps** to fill deficits it is **91.4%**; with 10 it is 99.9%. Select wisps are
  earned from quests/chests, and the oracle exposes `select_wisp:<raw>` so the player can
  choose the type.
- **The Rust mask does not.** `build_mask` inserts only the bare `select_wisp`
  (`env.rs:1433`), whose handler picks the unit itself (`choose_common`,
  `env.rs:2029-2039`); `env.py:837` exposes one key per base wisp. So the 91.4% path is
  not expressible in the current simulator: the reachable ceiling is the random-draw
  **22.5%**. That single missing mask entry is the difference between "impossible today"
  and "reachable with a planner".
- So: a planner that targets `YY11` from round 1, budgets the leaf types with select
  wisps, and defends the mid-game **can** clear at ≥90% in principle once the mask
  exposes the choice. A reactive policy cannot, and that is what the two 100-episode
  runs show. Positional control (`Move`/`Stop`) is *not* the missing ingredient (see §6).

The rest of this note is the arithmetic behind those statements.

---

## 1. The action budget: a policy choice, not a ceiling

`EpisodeState::step` (`env.rs:373`) dispatches one token; only `advance`
(`env.rs:1809` -> `episode::advance`, `episode.rs:3496`) runs a round
(`run_round` + `advance_end`). Every other action is an instantaneous state change.

- **No per-round decision budget exists.** There is no counter in `env.rs`/`episode.rs`
  that limits non-`advance` steps. The only ceilings are:
  - individual action cooldowns modelled by the handlers (search A05D 100 s, wildcard
    A09C 5 s, reroll A0YE), which reduce the *useful* count but are not a per-round
    budget;
  - the runner budget (`--max-steps`, default 2500) — 2500 / 40 rounds = **62 steps per
    round** available in training;
  - resource gates (gold/wood/charge/stock) checked by `executable` (`env.rs:1688`) and
    the mask;
  - shop stock, which regenerates on **game time** and therefore only when `advance`
    runs: `h06F` 1 stock / 11 s (`w3u usrg=11`) and `h0AZ` 7 stock / 9 s
    (`episode.rs` HIGH_STOCK/HIGH_RESTOCK), i.e. roughly 4 and 10 purchases inside a
    35 s round; `h0AX`/`h0AL` are 2/1 total (`usma=2/1`, `usrg=3600`).
- Fusion (`fuse:<ability>`) and research are limited only by units/gold, not by a
  clock: **all fusions a round can afford can be taken before that round's `advance`**.

Measured `~2.8 steps/round` is therefore **entirely policy**. The simulator lets the
agent take dozens of fusions/opens/sells per round; it is not taking them.

## 2. Income and unit cost

**Unit faucets**

| source | amount | cite |
|---|---|---|
| starting army | 5 random base wisps | `env.reset`; oracle `env.py:159` |
| per round | 2 e0IX wisps (`yEt(Player,2)`) | `T0o` :28052-:28065 |
| shops | supply/h0AX 100 g (2 total), h06B 200 g+1 wood, h069 500 g+1 wood, h06C 1000 g+2, h06D 2000 g+4, rare 5000 g (after graduation) | w3u `ugol/ulum/usma` |
| fusion | any craftable recipe; the deep chain `YY11` costs **0 gold, 0 lumber, 0 CHTC** | recipe table (:45245+) |

**Gold faucets**

- Kill gold: 1-in-4 chance per line death of
  `int(1 + 2·(r/5) + 3·(r/6) − r/10)·2` gold (`ordr/economy.py:76`; the Rust tick
  `episode.rs` mirrors it). Per kill expectation: ~2.5 g at r6, 5.5 g at r13, 12.5 g at
  r30, 16.5 g at r40. At 35 kills/round: **~87 g/round at r6, ~192 at r13, ~437 at
  r30**.
- Boss rewards: 600 (r10), 1500 (r20), 2500 (r30), 4000 (r40).
- `h0AZ` high gamble: 500 g ticket, 70% pays 500–4500, 30% pays 300–400 — **EV +1355
  per ticket**, ~10 tickets per round once 500 g of capital exists, until the 35,000
  accumulated-win graduation. This is a gold printer, not a unit faucet.
- Wood is the scarce resource: no per-round income; it comes from sells/recycles
  (≈35% on a recycle, 20–100% by sell rarity) and quest/story payouts. Early game
  effectively has 0 wood.

**Units per round / army size**

- Free: **2/round**.
- Gold: at r6 ~87 g/round buys 0.4 h06B-class units (200 g); at r13 ~1; at r30 ~2. So
  bought units ≈ **0.5–2 per round**, and the 100-g supply shop is only 2 units total.
- Army bound at the start of round 6: **5 + 5×2 = 15 free units**, plus at most ~2–4
  bought (~400 g of kill gold, or 2 supply h0AX at 100 g), i.e. **≈17–19 units**. Getting
  to 35 by r6 requires the `h0AZ` snowball (needs ~500 g of capital and a 70% roll before
  round 6) or opening held wisps; it is not reachable from the free stream plus shop
  stock.
- At r13: ~29 free + ~10 bought ≈ **35–40 units**; at r40: ~83 free + bought.
- But *count* is not the metric that matters: 35 plain wisps deliver 35×31.5 ≈
  **1.1k DPS**, while the r13 wave needs 2.76k and the r15 wave 4.6k.

**Gold per round ÷ cheapest useful unit cost**: at r6, 87 g ÷ 200 g ≈ 0.44 units; at
r13, 192 ÷ 200 ≈ 0.96; at r30, 437 ÷ 200 ≈ 2.2. Add the 2 free wisps. **The free wisp
stream, not gold, is the main unit supply** — which is exactly why fusion (multiplying
DPS per wisp) is the only way to keep up.

## 3. How the line fills: kills are needed from round 5

Mechanics: `Tk=1` on rounds 1–50 divisible by 10, else `Tk=35` (:28066-:28082); one unit
per 0.5 s tick (:58285-:58330), so **35 units per non-boss round**, 1 boss on boss
rounds. The cap is `Xp=100` on easy/normal (:5007/:5019; 80 hard, 70 hell+); `n0o` runs
every 0.5 s (`Rk`, :16553) and charges **one death credit per 0.5 s while
`iv >= Xp`** (:29285-:29322). Credits start at 20 (:57267): **once the line sits at 100,
the player is dead in 10 s** unless kills pull it back under.

Round length: 35 s normally, 60 s on boss rounds (`Gv=35` :639; boss timer :15418-:15423).

With a plain hoard (5 starting + 2/round, no fusion), damage per round vs the wave's
effective HP:

| round | army | damage | wave need | line after |
|---|---|---|---|---|
| 1 | 5 | 5,512 | 4,725 | 0 |
| 4 | 11 | 12,100 | 11,220 | 0 |
| 5 | 13 | 14,332 | 15,694 | +3 |
| 6 | 15 | 16,538 | 21,063 | +8 |
| 10 | 23 | 43,470 | 22,012 (boss) | +65 |
| 12–13 | 29 | 31,972 | 96,481 | **116 → dead** |

The two measured death clusters are reproduced by the two failure modes:

| army held constant | line at r5 | line at r6 | death |
|---|---|---|---|
| **5 units** (held/undeployed wisps) | 55 | 81 | **r7** |
| **15 units** (auto-open, never fused) | 0 | 8 | **r12** |

The first is the measured "median round 6–7"; the second is the measured "median round
13". In both cases the map is behaving exactly as designed: 35 units/round arrive and
the army's kill rate is below 2 units/s at the start and below 1 unit/s by mid-game.
The answer to "does the agent need kills early?": **not in rounds 1–4** (the 100-unit
buffer absorbs them), but from round 5 the deficit compounds and reaches 100 around
round 12–13 because the arrival rate (2 units/s during the 17.5 s spawn window) exceeds
the kill rate. A transient deficit is survivable; a persistent one is not.

A *greedy* fuser (best immediate DPS gain, the policy the oracle's `fuse` action
implements) tracks: 1.2k DPS at r5, 3.8k at r13, 6.5k at r20 — it clears to r21 and then
dies to the r21 wave (needs 13.9k). This is the measured "median round 15" shape.

## 4. Required DPS vs achievable

Effective HP = wave HP / armour multiplier (`armor_mult(a)=1−0.06a/(1+0.06a)`); "reqDPS"
is effective HP ÷ round seconds, i.e. the sustained raw DPS that kills the whole round's
spawns in that round.

| r | spawns | HP/unit | armour | mult | wave eff HP | secs | reqDPS |
|---|---|---|---|---|---|---|---|
| 1 | 35 | 135 | 0 | 1.000 | 4,725 | 35 | 135 |
| 5 | 35 | 380 | 3 | 0.847 | 15,694 | 35 | 448 |
| 6 | 35 | 510 | 3 | 0.847 | 21,063 | 35 | 602 |
| 10 | 1 | 12,325 | 13.1 | 0.560 | 22,012 | 60 | 367 |
| 13 | 35 | 1,790 | 9 | 0.649 | 96,481 | 35 | 2,757 |
| 18 | 35 | 4,970 | 17 | 0.495 | 351,379 | 35 | 10,039 |
| 21 | 35 | 6,500 | 19 | 0.467 | 486,850 | 35 | 13,910 |
| 25 | 35 | 15,850 | 23 | 0.420 | 1,320,305 | 35 | 37,723 |
| 30 | 1 | 637,500 | 115.1 | 0.126 | 5,040,075 | 60 | 84,001 |
| 31 | 35 | 54,500 | 31 | 0.350 | 5,455,450 | 35 | 155,870 |
| 34 | 35 | 90,300 | 37 | 0.311 | 10,176,810 | 35 | 290,766 |
| 38 | 35 | 145,000 | 44 | 0.275 | 18,473,000 | 35 | 527,800 |
| 39 | 35 | 1 | 39 | 0.299 | 117 | 35 | 3 |
| 40 | 1 | 2,465,000 | 170.1 | 0.089 | 27,622,790 | 60 | 460,380 |

Round 39 is a deliberate joke/breather round (35 units of `o015`, 1 HP each). The
binding wave rounds are 35–38.

**What the player can field.** Fusion DPS per wisp is superlinear:

| unit | raw DPS | wisp leaves | wood | CHTC |
|---|---|---|---|---|
| wisp (base) | 27–40 | 1 | 0 | 0 |
| `h00G` (TO tier) | 171 | ~3 | 0 | 0 |
| `h01Y` | 37,501 | 13 | 0 | 0 |
| `h02K` | 24,843 | 14 | 0 | 0 |
| `h05W` | 122,974 | 13 | **10** | **1** |
| `h0CK` | 179,376 | 15 | **10** | **1** |
| `h055` | 183,337 | 40 | 0 | 0 |
| `h03I` | 356,352 | 42 | 3 | 0 |
| `h02R` | 442,407 | 42 | 3 | 0 |
| `h031` | 423,291 | 42 | 3 | 0 |
| **`h03M` (`YY11`)** | **2,600,906** | **42** | **0** | **0** |

A type-aware builder using the whole wisp supply (83 by r40) reaches these single-unit
DPS values (median over 400 random inventories):

| round | median best buildable | p10 | p90 |
|---|---|---|---|
| 6 | ~1,000 | 800 | 2,000 |
| 13 | 24,600 | 7,750 | 179,000 |
| 20 | 123,000 | 24,800 | 179,000 |
| 30 | 179,000 | 179,000 | 423,000 |
| 38 | 423,000 | 193,000 | 2,600,000 |
| 40 | 442,000 | 218,000 | 2,600,000 |

So the median build is **sufficiently over** the early/mid requirements (r6 602, r13
2.8k, r21 13.9k) but **short of the r38 wave (528k) and the r40 boss**. Only the upper
tail — the `h03M` builds — clears the endgame.

## 5. Round 40 is the real gate: boss in-range time

`o01Y` on easy: 2,900,000 × 0.85 = **2,465,000 HP**, armour 170 (+0.1 tech) →
physical damage multiplier **0.0892**; speed 275. The loop is 9,184 units long, so the
boss passes the player's station at t ≈ 7.9 s and 41.3 s, and is within `ua1r` of the
station for `2·rng/275` seconds per pass. With the top units' ranges:

| unit | rng | on-target per pass | effective single-target DPS | damage in 2 passes | kills boss? |
|---|---|---|---|---|---|
| `h03M` | 550 | 4.0 s | 855,000 | 6,840,000 | **yes** |
| `h02R` | 500 | 3.6 s | 104,000 | 756,000 | no (31%) |
| `h03I` | 725 | 5.3 s | 83,500 | 881,000 | no (36%) |
| `h055` | 800 | 5.8 s | 74,000 | 860,000 | no (35%) |
| `h0CK` | 850 | 6.2 s | 57,000 | 707,000 | no (29%) |

(`h03M` is 98.8% proc damage; its 14% × 5,000,000 **universal** proc bypasses the
boss's armour. That is why it alone clears the check.)

Best non-`h03M` combinations from 83 wisps: `h05V` (61 wisps, 3 wood) + `h0CK` (15
wisps, 10 wood) ≈ 2.20M damage — **11% short**. Two 42-wisp units are 84 wisps, one more
than the game gives. The map is tuned so `h03M` (or an equivalent) is the key.

## 6. Why 90% is a planner problem, and why `Move`/`Stop` would not fix it

**Is `h03M` reachable?** Its leaf multiset is
`h001×1 h002×8 h003×9 h004×6 h005×2 h006×1 h007×3 h008×8 h009×4` (42 leaves, no wood, no
CHTC). 83 uniform random draws (5 initial + 2/round × 39) cover it with probability
**22.5%**. Select wisps are chosen (`select_wisp:<raw>`), so each one removes one unit of
deficit:

| free draws | chosen select wisps | P(cover `h03M`) |
|---|---|---|
| 83 | 0 | 22.5% |
| 83 | 5 | **91.4%** |
| 83 | 10 | 99.9% |
| 93 | 5 | 97.7% |

Select-wisp grants exist (quests: up to 11 across the 7 `QUEST_SPECS`; search/chest,
recycle quest, story). Five is a realistic target.

**But the current Rust mask cannot choose the type.** `build_mask` inserts only the bare
`select_wisp` key (`env.rs:1433`), whose handler picks a wisp with `choose_common`
(`env.rs:2029-2039`). The oracle exposes `select_wisp:<raw>` per base wisp (`env.py:837`),
and the Rust handler already accepts the parameterised token (`env.rs:2032`) — but
`executable` rejects it because the token is not in the mask. So **today** the
fill-the-deficit path is not expressible: the reachable probability is the random-draw
~22.5%, not 91.4%. Exposing the nine `select_wisp:<raw>` keys is a mask change, not a
simulator change, and it is the precondition for the 90% argument below.

**The tension that keeps this narrow:** `h03M`'s 42 leaves produce no DPS until the
three intermediates (`h020`, `h02L`, `h05L`) are built, and they are only worth ~27k DPS
together. From r21 to r33 the wave requirement rises from 14k to ~200k, so the player
must field *other* DPS (shop rares from the `h0AZ` gold engine, or a sacrificial
mid-tier unit) while holding the `h03M` plan, and then spend 42 leaves at once. With
2 wisps/round this is a tight scheduling problem; it is why "good play" in the ordinary
sense still lands at r13–r21, and why the 90% number only appears with a
target-directed build order plus select-wisp budgeting.

**Positional control is not the missing mechanic.** Every lane unit walks the same loop
and passes the player's station; the simulator already lets every army unit attack any
line unit within its `ua1r` of the station. `Move`/`Stop` could put units at a second
station to extend on-target time, but the failure mode measured here is *DPS per wisp*
(1.1k vs 2.8k at r13, 179k vs 528k at r38), not coverage. The endgame boss is killed by
`h03M` in ~3 s of a 4 s pass. Implementing `Move`/`Stop` first would not move the 0%
number; implementing a fusion planner would.

## 7. What would make this (a), concretely

1. **Expose `select_wisp:<raw>` (9 keys) in the Rust mask**, mirroring `env.py:837`. The
   handler is already implemented; only the mask entry is missing. Without this the type
   lottery caps the `h03M` path at ~22.5%, below the 90% target, regardless of policy
   quality.
2. **A target-directed fusion planner.** The action set already exposes
   `available_fuses` and `fuse:<ability>`; the policy needs to execute a plan
   (`YY11`/`h03M` and its three subtrees) instead of the greedy one-recipe heuristic.
   This is the single biggest lever: it moves the median build from ~442k (short of the
   r38 wave) to 2.6M (kills everything).
3. **Select-wisp budgeting.** Reserve `select_wisp:<raw>` picks to complete the leaf
   multiset (5 picks ⇒ 91.4% buildability). Without this, a target plan succeeds only
   ~23% of the time.
4. **A mid-game DPS source independent of the plan.** The `h0AZ` engine (EV +1355 per
   500 g ticket) funds rare buys (5,000 g, `nU` units at 3k–37.5k DPS); those defend
   r21–r33 while the `h03M` leaves accumulate.
5. **Defence of the buffer, not perfection.** The 100-unit cap and 20 credits give ~10 s
   of grace; the policy needs the *average* kill rate at ~35/round, not zero overflow.

If the project requires 90% **from the current reactive policy class**, the honest read
is that it is effectively impossible: the policy never builds the one unit that can kill
the r40 boss. If it can adopt a planner for the fusion/select-wisp subproblem, the
arithmetic leaves the target reachable, with a thin margin.

## 8. Caveats and uncertainty

- The kill-gold expression is taken from the model (`ordr/economy.py:76-84`, mirrored by
  the Rust tick); the map line that drives it was not located in this pass. The boss
  rewards and shop costs are map data (w3u/`episode.rs` constants).
- DPS figures use the oracle's expected (mean) proc rolls and single-target damage for
  the boss; multi-target area procs would raise wave throughput but not the boss number.
- The trajectory model treats damage as continuously applied. That is optimistic for
  waves (some units are out of range) and pessimistic for the boss (modelled separately
  as two discrete passes), so the r13/r21 death rounds are a shape check, not a
  bit-exact prediction.
- "Type-feasible buildable" ignores wood and CHTC for the plan check; this is valid for
  `h03M`/`h055` (no wood, no CHTC) and optimistic for `h05W`/`h0CK` (10 wood each), which
  the early game cannot afford anyway.
- The mid-game scheduling tension (defend while reserving 42 leaves) is argued
  qualitatively; a planner rollout would be needed to measure the final success rate.
  The 91.4% figure is an upper bound on buildability, not a predicted clear rate.
