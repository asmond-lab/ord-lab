# Lead findings, 2026-11-13: feasibility, learning signal, and the gate

Every number below was produced by a command run in this session. The command is quoted beside it.
Nothing here is inherited from a prior note without a fresh run.

## 1. Easy is winnable, and the win is linearly expressible

```
cargo run --release -p or-ordr-learn --example wisp_probe
  -> royal-first clears=10/10   (seeds 2000..2009, every one rounds=41 won=true lost=false)

cargo run --release -p or-ordr-learn --example priority_encode
  -> EQVIVALENCE: replay of the probe order on its own band 2000..2010 = 10/10
  -> probe-exact (sub-order kept): clears = 10/10, stalled = 0/10, end rounds = [41 x10]
  -> family-flat:                 clears = 10/10, stalled = 0/10, end rounds = [41 x10]
```

`family-flat` is the load-bearing result. It is a **pure linear weight vector over
`FEATURE_WIDTH`**, built as `weights[slot] = CEILING - rank_of(token, /*with_sub_order=*/false)`
(`examples/priority_encode.rs`), i.e. 17 family ranks with no per-token sub-order. It clears
10/10 with `stalled = 0`.

**Consequence.** The class the learner optimises over — linear argmax on `feature_vector` —
contains a point that clears Easy 10/10. The 0/100 baseline is therefore **not** an expressivity
limit and **not** a "the map cannot be won" limit. It is a search / objective / parametrisation
problem.

### What wins

The probe's order, reduced to its families (first legal wins):

1. `open_evolution`
2. any `fuse:*`
3. `open_wisp`
4. any `select_wisp:*`
5. any `trait:*`
6. any `research:*`
7. `buy_h0ax`, `buy_h0aw`
8. `buy_h0az` / `buy_h06f`
9. `buy_supply`, `buy_wood`
10. `wildcard*` / `dig*`
11. `open_e01A:{Gc,mc,rc}`, then `open_e0*`
12. `navi:gPo:3` -> `:2` -> `:1`, then any `navi:*`
13. `advance` — last, and it is always legal

Two documented reasons this order matters (`examples/wisp_probe.rs` header, verified):

- **GOLD-FIRST.** An earlier revision put `advance` ahead of the gold sinks. Because `advance` is
  always legal, the run advanced past every shop and died holding 7,292-14,240 unspent gold.
- **ROYAL-FIRST.** `navi:*` is inserted in family order, so `navi:UPo:1` used to win. `navi:gPo:3`
  (로얄로더) is the only armour-ignoring path: `A0VQ` adds a flat **25,000** per attack
  (`episode.rs:4801-4806`, read directly: `if ... has_ability("A0VQ") { base += 25_000.0; }`) and
  `A0IW` rolls an 8% 255,000 CHAOS proc over 400 radius (`episode.rs:4910-4929`).

## 2. The needle is order-shaped and CEM cannot see it

```
cargo run --release -p or-ordr-learn --example cem_bootstrap -- \
  --needle 400 --needle-seeds 2 --generations 1 --population 2 --episodes 1
  -> needle: 0/400 uniform random priority vectors clear both seeds [2100, 2101] (0.00%)

cargo run --release -p or-ordr-learn --example cem_bootstrap      (defaults)
  -> measured 150 decision-relevant slots of 1041 (14.4% of the width)
  -> gen 0..7: best=0.0000 mean=0.0000 elite=0.0000, sigma 2 -> 3 -> 4.5 -> 6.75 -> 8.0 (ceiling)
  -> scored 192 episodes in 2.56s
  -> FINAL EVALUATION (holdout 600..=610): 0/11 cleared = 0.0000
```

Three facts together:

1. A **specific** ordering wins 10/10.
2. An ordering drawn **uniformly at random** clears 0/400.
3. The CEM score (clear rate) is **flat zero** across 192 episodes, so every generation is
   `tied` and `run_cem` (`cem.rs:317-336`) answers a tie by flaring sigma to the 8.0 ceiling and
   staying there. No ranking information ever reaches `refit_masked`.

### The parametrisation mismatch

`cem_bootstrap` restricts sampling to `discriminative_slots`, measured at **150 of 1041 slots**.
Those are per-token identity slots, so a candidate is effectively a priority order over the
~1,143 distinct legal tokens the probe sees. The known solution lives at **~17 family ranks**.
CEM is searching a strictly larger and far sparser space than the one that contains the answer.

`priority_encode` also reports `encodable tokens = 1094/1143`, with 49 tokens having no unique
`1.0` slot, by prefix: `{"alchemy": 12, "available_fuses": 1, "available_research": 1, "gamble": 1,
"kc_cast": 32, "open_chest": 1, "story_attack": 1}`. Those are left at weight 0.0 and are never
preferred over `advance` — and the run still clears 10/10, so their absence does not block a win.

### Independent structural finding: mask/learner vocabulary mismatch

`env.rs` emits action tokens with the prefixes
`accepted, alchemy, berry_shop, exchange, fuse, hidden, kc_cast, move, navi, quest, quest_swap,
recycle, rejected, reroll, research, select_wisp, sell, stop, trait, warehouse, wildcard,
wildcard_board`.

`or-ordr-learn/src/linear.rs::action_supported` recognises only
`berry_shop, exchange, fuse, hidden, move, navi, quest_swap, recycle, reroll, research,
select_wisp, sell, stop, trait, warehouse, wildcard, wildcard_board` plus a fixed literal list.

**`kc_cast:` and `alchemy:` appear in no branch of `action_supported` and nowhere in `linear.rs`
(0 occurrences of either string in the file).** Those are the two autonomous-only mechanisms
registered at `env.rs:2500` (`kc_cast:A0BZ:<x>:<y>`, 8 aim points, 500 mana) and `env.rs:2594`
(`alchemy:<uid>` per legal own unit). `prioritize()` filters through `action_supported`
(`linear.rs:1024`), so **both families are structurally unreachable for any trained policy**, no
matter what the mask offers. This is a real defect, independent of the search diagnosis.

## 3. The untrained baseline, classified exclusively

`logs/eval_easy_untrained_100_seed500.jsonl`, 100 episodes, `win=0 ucz=0 lost=98 truncated=2`.
Classified by the credit counter (`deaths` is **remaining** credits, starts at 20 —
`episode.rs:3325`; a credit is spent at `episode.rs:4654-4663` when `line.len() >= line_limit`,
and `lost` is set when the count reaches 0):

| bucket | count | signature |
|---|---|---|
| credit exhaustion | **90** | `deaths == 0` — all 20 credits spent; rounds 4-29, line up to 119 (limit 100) |
| round 30, no credit spent | **8** | `deaths == 20`, `rounds_reached == 30`, `lost == true` (seeds 508, 529, 531, 532, 541, 547, 577, 591) |
| step cap, no credit spent | **2** | `truncated=true`, `steps=2500` (seeds 530 at r28, 582 at r25) |

The three buckets are exclusive and sum to 100. Overall: `win=0`, `lost=98`, neither=2 (the two
truncated runs). `unit_count_zero` is `false` on all 100.

**The `deaths` field means REMAINING credits, not deaths suffered.** Verified at
`episode.rs:2827` ("Remaining death credits - NOT deaths suffered. Initialised to 20
(`set wp[Aoo]=20`, :57267)") and `episode.rs:3943`; `env.py:500` names the same remaining count
`deaths`. So `deaths == 0` is the exhausted case (90 rows) and `deaths == 20` is the untouched case
(10 rows). An earlier draft in this note said "credit exhaustion (`deaths < 20`)" and framed
`deaths == 20` as "death exhaustion" — both inverted. The counts were right; the label was not.

Note on the field: this JSONL has **no** `boss_timeout` key. The 8 round-30 rows are identified by
`rounds_reached == 30 && deaths == 20 && lost == true`; `boss_timeout` exists only in the episode
trace, so it is not used as evidence here.

Correlations with survival (`rounds_reached`), recomputed on all 100 episodes:
`story_stage` 0.919, `fusions_total` 0.862, `opened_wisps` 0.800, `army_size` 0.792,
`held_wisps` 0.721, `deaths` 0.436, `gold` 0.306, `line_count` -0.404. The policy that survives is
the one that **opens and fuses**; the policy that dies early holds wisps and advances.

Quartiles by survival (n=25 each, recomputed):

| | opened_wisps | fusions_total | deaths | mean round |
|---|---|---|---|---|
| longest-surviving quartile | 27.6 | 25.4 | 7.2 | 28.2 |
| shortest-surviving quartile | 7.8 | 7.9 | 0.0 | 14.0 |

(A previous draft printed 29.3/27.3 for the top quartile and 1.1/1.6 plus "round 6.5" for the
bottom. Those were not recomputed from this log and are superseded by the table above.)

So the learner's failure is not a damage shortfall. It is an **unspent-resource** failure whose
single strongest correlate is `fusions_total`.

## 4. The round-30 boss is a real wall, but not a DPS wall

Boss HP from `war3map.w3u` (`units-dump`): R10 `o01V` 12,325 / R20 `o01W` 72,250 /
R30 `o01X` 637,500 / R40 `o01Y` 2,465,000. Round length 60 s on `round % 10 == 0 && round <= 50`,
35 s otherwise (`episode.rs::round_seconds`).

On a **winning** run the round-30 boss reads
`spawn_hp=637500 armor=115.10 hp_left=0 killed=true` with `round_dmg` 125,903-284,425 and
`dmg_ratio` 0.197-0.446. (`dmg_ratio` there is `round_dmg / spawn_hp` — damage over the *whole*
round against **spawn** HP.) Those figures come from `wisp_probe`'s fixed-order winning runs, not
from `eval_easy_untrained_100_seed500.jsonl`, which contains **no wins**.

**Therefore `dmg_ratio < 1` is not evidence of a DPS shortfall and must not be reported as one.**

The 8 round-30 losses are round 30 with `deaths == 20` **unspent**. What the log actually shows
about them is that the lane was **full** at the end — `line_count` 40, 41, 55, 57, 57, 67, 69, 88
against a limit of 100 — while `army_size` was only 15-27. So the failure signature is *lane
saturated with army behind*, which is a positional/army-size reading and is consistent with §3's
`fusions_total` correlation. It is **not** shown here that the army "never engaged": the log records
no per-target engagement, so that stronger claim is withdrawn. No damage constant is implicated.

## 5. RNG stream: `Mto` takes bounds, not a player

`Zyt` (`:34969-35011`) draws the 1/10000 special and the parity pick. Both go through `Mto`:

```jass
4111: function Mto takes integer gto,integer Zto returns integer
4112: local integer uto=ERo(gto,Zto)
4113: local integer Yto=jRo(Zto-gto)
4114: if OI==0 then
4115: set OI=GetRandomInt(1,$f4240)
4116: endif
4117: set OI=ModuloInteger($10dcd*OI+1,$7fffffff)
4118: return R2I(I2R(OI)/I2R($7fffffff)*(Yto+1))+uto
4119: endfunction
```

`gto, Zto` are the two **bounds**; `ERo` is min and `jRo` is the absolute span. There is no player
parameter, so `Mto(1,$2710)` at `:34977` is `lo=1, hi=10000`. **Every `Mto` call consumes the one
global `OI` LCG**, in call order, shared by wisp opens, evolution, shops, kill gold and dice.

`EpisodeState::wisp_pick` (`episode.rs:3483`) currently draws from `self.rng` (the Python
`PyRandom`) on **every** profile, while `env.rs::mto` already switches on the profile
(`profile == "autonomous"` -> `state.shared.mto`, else `rng.randint`). On autonomous, wisp opens
should consume `OI`. This is assigned to a lane; it is a fidelity defect, not a cause of the 0/100
(the `wisp_probe` grid clears 10/10 under either stream because its order does not depend on the
draw).

## 6. The gate reports 0 while the honest set is 3

`cargo test --workspace --release` currently: **250 passed, 4 failed** in `or-ordr-core`, all four
in `audit::fidelity_gate_tests`, all with the identical assertion
`left: ["berry_shop", "navi:gPo:2", "story_portal"]  right: []` at `audit.rs:1294`, `:1313`,
`:1490`, `:1503`.

`EXPECTED_OFF_GAPS` is declared `[&str; 0] = []` (`audit.rs:1246`) while `family_gaps_for(Easy,
Off)` returns three families. A prior audit (`notes/gate_zero_audit.md`, 24 KB) established that
those three carry **5 unearned tags** and that at least one of them — `berry_shop`'s claim that it
"changes no number" — is independently false, because the 3 extra treasure spawn points *are*
modelled (`env.rs:1230-1236` pushes `TREASURE_MAP_ENTRIES`, `hidden::treasure_walk` charges
`treasure_searches`, `env.rs:790` trips `2*SS+6=14` and pays 2 lumber at `:58683`).

Also from that audit, unfixed: `MODELLED_SCOPE_GAPS` (`env.rs:53-57`) is read by no code, and
`move` is a dead write (two identical seeds, one issuing a move every round, agree 6/6 rounds on
round/gold/lumber/line/army/deaths/hp).

## 7. The REINFORCE deadlock: a batch with no win has an exactly-zero gradient

This is stronger than the CEM parametrisation story in §2, and it is arithmetic, not a measurement.
`crates/or-ordr-learn/src/reinforce.rs`:

- `DEFAULT_DISCOUNT = 1.0` (`:71`, pinned by `tests::the_default_discount_has_no_survival_signal`).
- `discounted_return` at γ=1 returns `episode.reward` verbatim (`:289-291`).
- `step_return` returns `episode.reward * 1^remaining = episode.reward` (`:222-225`).
- `step_advantage = step_return - baseline` (`:215-219`), and `baseline` is `mean(returns)`
  (`Baseline::Mean`, `:298-300`).

So with terminal reward `R ∈ {+1, -1}` and γ=1, **every step of every episode in a batch receives
the identical value `A = R_i - mean(R)`**. If the batch contains no win, `R_i = -1` for all `i`,
`mean(R) = -1`, and `A = 0` exactly — not approximately. `report.no_return_variation` is set and
the function returns **before** touching a single weight (`:326-333`).

Consequence: **0/100 is a mathematical absorbing state for REINFORCE as configured.** The policy
cannot acquire information from a batch in which it never wins, so it cannot discover the first
win by gradient ascent, no matter the budget. `no_return_variation: true` on every pass of
`scratch/*/replay_audit/train_runs/20261106-0918/metrics.json` is this exact code path, recorded.

Three ways out exist and all are legitimate; none is a hand-written policy:

1. **Exploration that can reach a win without gradient signal** — e.g. sampling at a temperature
   high enough that some episode wins, then the batch has variation. Requires the winning order to
   lie inside the sampled support.
2. **A non-terminal signal that is still the map's own** — not a shaping term invented by me.
   This is the constrained option: the map pays terminal ±1 only, so any dense reward would be
   mine, not the map's, and is exactly what §5's rule forbids.
3. **Search that does not need gradient** (CEM / random shooting) at the *right* granularity —
   which is §2's family-rank finding, and is still 0/400 at token granularity.

What is NOT a way out: keeping γ=1, terminal-only reward, and adding passes. The gradient is
identically zero, so passes are free and useless.

## 8. The granularity measurement that makes option 3 concrete

§2 said CEM searches ~1147 per-token priorities where the answer is a family ordering. A lane then
measured both densities directly (`examples/family_needle.rs`, same needle seeds):

| sampled order granularity | clears |
|---|---|
| per-token random orders | **0/400 = 0.00%** |
| per-family random orders | **56/400 = 14.00%** |

The mechanism behind the zero is blunt: at token granularity **398 of 400 orders never leave round
1** — the clock does not advance, so the episode cannot terminate at all. That is why CEM scored
`best=0.0000` in all 8 generations: there was no ranking signal to find, not merely a weak one.

Two supporting facts about the family map (`rank_of(_, false)`): it has 18 buckets of which **13
are populated**, and 975 of 1100 encodable tokens land in bucket 99 at weight 0.0, below
`advance`. So the solution is *ordering 13 things*, and the 14% density is the honest measure of how
searchable that is.

This does not by itself mean family-granularity CEM converges — the rate was not measured. It means
the 
search space should be 13-17 ranks, not 1147 tokens, before any convergence claim is made.

### The honest limit of the 14% figure

`rank_of(token, false)` in `priority_encode.rs` is a hand-transcription of `wisp_probe::choose`'s
priority list - the same order that was written by hand. So the 13 families are **the families of
the hand-written answer, not a structure discovered from the map or the environment.** The 14%
density therefore means: "if you already know the right *grouping* and only have to find the right
*order within it*, random search succeeds 14% of the time." It does **not** mean a learner that must
discover the grouping itself faces a 14% problem.

A grouping derived from the action vocabulary instead (the token prefix before `:`, e.g. `fuse`,
`trait`, `navi`, `open_e01A`) is available without the hand-written order, and is what a learner
could actually construct. Whether that induced grouping is as searchable as the hand-written one is
**unmeasured**, and it is the honest next question after convergence.

### The `kc_cast`/`alchemy` vocabulary defect is real but NOT a win blocker

`env.rs` emits `kc_cast:A0BZ:<x>:<y>` (8 aim points, 500 mana), `kc_cast:<ability>` for the key
cooldowns and `alchemy:<uid>` per legal own unit, and `Action::from_token` decodes both
(`token.starts_with("kc_cast:") => ActionKind::KcCast`, `token.starts_with("alchemy:") =>
ActionKind::Alchemy`). The learner never sees either, because `prioritize`
(`linear.rs:1020-1029`) filters through `action_supported` (`linear.rs:798`), which has no
branch for them, and `learner_v28.json`'s `action_kinds` is 18 entries with neither.

`alchemy` is `oit` `:63190-:63244` — destroy one owned special/rare unit and create the **unit
ingredients of every recipe that produces its rawcode** — and §3 measured `fusions_total` as the
single strongest correlate of survival (0.862). So the action that manufactures fusion material
is invisible to the policy. That is a real **capability ceiling**.

**But it is not a reachability blocker, and I measured that rather than assuming it.**
`crates/or-ordr-learn/examples/learner_reach_probe.rs` (new, 376 lines) replays the identical
`wisp_probe` order but chooses only from `Sim::legal_actions` (filtered + `prioritize`-sorted)
and steps with `Sim::step`, tracking `raw` only to count pick divergences:

```
cargo run --release -p or-ordr-learn --example learner_reach_probe
  -> seed 2000..2009: won=true round=41 stalled=false steps=337..382
  -> pick_divergences=0 on all ten seeds
  -> dropped_by_prioritize=97565 over 3515 states, 43 distinct tokens
       kc_cast 84664, open_chest 3421, available_fuses 3515,
       available_research 3515, gamble 1636, alchemy 814
  -> learner-reachable clears=10/10
```

`pick_divergences=0` over 3,515 steps is the load-bearing number: the filtered and raw lists
ever disagree on what this order wants, because none of `choose`'s 17 clauses names a dropped
family and `advance` is unconditionally legal as the last resort. **Easy is winnable inside the
learner's own action class.** The missing vocabulary caps what a policy *could* learn (no
learner can ever pick `kc_cast:A0BZ`'s 7,000,000 damage), but it does not prevent the win.


## 9. Unit-count-0 is REACHABLE, and the fixed order achieves it 100/100

This is the answer to requirement (3)'s open question, and it is a measurement, not an inference.
`crates/or-ordr-learn/examples/ucz_probe.rs` replays the identical `wisp_probe` config and order and
records `state.line.len()` at termination:

```
cargo run --release -p or-ordr-learn --example ucz_probe
  -> every seed 2000..2009: won=true, line_count_at_win=0, ucz_strict=true, rounds=41
  -> royal-first clears=10/10
  -> unit_count_zero=10/10

cargo run --release -p or-ordr-learn --example ucz_probe -- 2000 2100
  -> royal-first clears=100/100
  -> unit_count_zero=100/100
```

Re-confirmed **after** the `wisp_pick` shared-`OI` change landed (that change moves the draw
source on `autonomous`, so the earlier run was on the previous stream): the same command still
prints `clears=100/100` and `unit_count_zero=100/100` on the current tree.

The falsifiability check is `examples/ucz_round40_check.rs`, which asserts three claims that can
fail:

```
round40 spawns=1 raws=[o01Y] hp_total=2465000
empty-army round40: status=Lost lost=true boss_timeout=true line=1
OK   claim 1: round 40 has one spawn; leaving it alive is a loss with line=1
boundary r39->r40: round=40 line=36 lost=false
OK   claim 2: the lane persists across the boundary (line=36)
injected-final-round: won=true lost=false boss_timeout=false round=41 line=1 army=32 injected=true
OK   claim 3: win=true with line=1 is representable, so `unit_count_zero` is a real predicate
failures=0
```

So `line == 0` is measured, not forced by the definition: a win carrying `line=1` is reachable.

Seeds 2000..2100 are outside both contaminated bands (0..299 and 10000..10299).

**So the strict metric is not vacuous and not unreachable.** The lane's earlier suspicion that
`line == 0` might be structurally forced is answered by the per-round history: the lane is *live*
mid-game and empties. Seed 2009 carries `line=54` at round 19 (57 at peak) and is 0 by round 20;
seed 2008 goes 7/12/17 at rounds 17-19 then 0. On these winning runs the last nonzero round is
never beyond 19, and the round-40 boss round plays with `line=0` throughout.

| seed | peak line | peak round | last nonzero round | line at win | army |
|---|---|---|---|---|---|
| 2007 | 0 | 40 | none | 0 | 24 |
| 2008 | 17 | 19 | 19 | 0 | 31 |
| 2009 | 54 | 19 | 19 | 0 | 34 |

`seed 2007` has `max_line=0` across the whole game, i.e. its lane never carried a live unit at a
round boundary. Others clear theirs by round 20.

### What this does NOT establish

**It does not satisfy requirement (3).** The requirement is a unit-count-0 clear rate produced by a
*learner*. This 100/100 is the hand-written `wisp_probe` priority order, which the standing
agreement forbids as the deliverable: "정책·전략을 손으로 짜지 말고 ... AI 학습기가 스스로 학습하도록".
What it establishes is the **feasibility premise** the learner was missing: a unit-count-0 clear
exists in this environment, in quantity, and the metric can be moved off zero. The learner's own
rate remains **0/100** (§3), and §7 explains why no amount of extra passes changes that.

## 10. The remaining RNG-stream gap (verified, scoped, NOT fixed)

`wisp_pick` now draws from `shared` on `autonomous` (`episode.rs::wisp_pick_shared`, verified on
disk), and `compat` keeps `self.rng` so the goldens stay byte-exact — `golden-episodes` reads
`5/5 OK` and `golden-actions` `1091/1091 matched` after the change. But consuming `OI` on wisp
opens only orders the stream correctly if **every** autonomous consumer draws from `shared`.

I verified the highest-value class myself, against both sides:

| Rust site | draws from | oracle |
|---|---|---|
| `env.rs:3047` (`h06B` gamble) | `state.rng` | `env.py:1775` -> `gamble_pick_mto(self.yto_state, ...)` |
| `env.rs:3204` (`Reroll`) | `state.rng.randint(0, 41)` | `env.py:1309` -> `rare_reroll_pick_mto(...)` |
| `env.rs:3009` (`high_gamble`) | `state.rng` | `env.py:2167`, also `self.rng` |
| `env.rs:2992`/`:2999` (`supply_pick`, `roll_h0ax`) | `state.rng` | `env.py:2196` family, also `self.rng` |

`env.py:1777` (`mid_gamble_mto`) and `:1779` (`highunit_gamble_branch_mto`) are the same shape as
`:1775`. So there is a well-defined set where **the oracle already migrated to `OI` and the Rust
side still has not**: `h06B`, `h06C` mid, `h06D` high, and `Reroll`. Those are the follow-up with a
byte-level reference available (the oracle's own output), so they are cheap to prove. The other
group (`supply_pick`, `roll_h0ax`, `high_gamble`, `h069`) is unmigrated on **both** sides and needs
a map read first.

Correctly staying on `rng`: `PlaceRandomUnit` sites and pure engine rolls.

**Consequence for every autonomous number in this note.** Until that follow-up lands, an
autonomous episode is a *mixed* stream — wisp opens correct, gambles and rerolls not — so
absolute gold/army trajectories (`gold=4029` vs `8085`, the `army=30` vs `32` disagreement that
confused a lane earlier) are not yet trustworthy at the individual-seed level. The **aggregate**
unit-count-0 result is robust to this because it was re-measured after the wisp change and still
reads `100/100`; a stream shift moves which units are drawn, not whether the fixed order can clear.

## 11. What is NOT established here

- ~~Whether any of the 10 winning runs is a unit-count-0 win.~~ **Resolved in §9:** 100/100, and the
  predicate is provably non-vacuous (§9, `ucz_round40_check`).
- Requirement (3) by a **learner**: remains **0/100**. The 100/100 in §9 is the hand-written
  priority order, which is not the deliverable (standing agreement; see §9 "What this does NOT
  establish").
- The 90-episode credit-exhaustion bucket is established as a count, not yet as a mechanism-level
  cause beyond the `fusions_total` correlation.
- Any per-seed autonomous gold/army trajectory, until the RNG-stream follow-up in §10 lands.

## 12. The round-30 group (8 of 100), measured

§4 established that `dmg_ratio < 1` on a winning run is **not** a DPS shortfall. The round-30
group is a separate bucket, and the log fields do **not** include `boss_timeout` (that flag lives
in the episode trace, not in this JSONL), so nothing below rests on it:

- 8 of 100 episodes end at `rounds_reached == 30` with `deaths == 20` and `lost == true` —
  seeds 508, 529, 531, 532, 541, 547, 577, 591. All eight read `truncated == false`.
- Boss HP at R30 is `o01X` **637,500** (`units-dump`), round length 60 s.
- On *winning* runs that same boss reads `hp_left=0 killed=true` with `round_dmg`
  125,903-284,425 and `dmg_ratio` 0.197-0.446.

So the round-30 boss is killable by a winning army with 2.5x headroom on the worst seed, and these
8 runs died to credit exhaustion mid-army, not to a damage constant.

### The fusion correlation, stated correctly

The honest numbers from `logs/eval_easy_untrained_100_seed500.jsonl` (100 episodes, all losses):

```
corr(fusions_total, rounds_reached) = 0.862
corr(fusions_total, story_stage)    = 0.812
corr(story_stage,   rounds_reached) = 0.919
corr(fusions_total, gold)           = 0.160

rounds_reached -> n, mean fusions_total
   4:     1 ->  2.0        19:  19 -> 12.2        27: 7 -> 24.0
   6:     2 ->  1.0        22:   3 -> 12.7        28: 7 -> 25.6
   9:     1 ->  3.0        23:   6 -> 18.7        30: 8 -> 27.3
  17:     5 -> 10.2        24:  10 -> 19.9
  18:    13 -> 11.3        25:   7 -> 22.1
```

**Correction to an earlier line in this note.** A previous draft said "the losing quartile fuses
1.6 times against the winning quartile's 27.3". That was wrong twice: this log contains **zero
wins**, so no win quartile exists, and 27.3 is the mean of the *round-30 group* (the furthest
reaching), not of winners. The defensible statement is the monotone one above: mean fusions rises
with rounds reached, 1.0-3.0 at rounds 4-9 up to 27.3 at round 30, with `r = 0.862`.

That is a **capacity** reading, not a recipe: more fusions correlate with surviving longer, which is
consistent with fusion being the army-building bottleneck, but the correlation alone does not show
that maximising fusions wins. **No map constant should be moved on the strength of these 8
episodes.**
