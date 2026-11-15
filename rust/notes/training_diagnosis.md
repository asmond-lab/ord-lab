# Why the learner clears 0/100 on Easy: a learning-signal and parametrisation diagnosis

Diagnosis only. No source was changed to produce any number below, no hyperparameter was tuned, and
no map rule was touched. Every figure is either read from a command run in this session or is one of
the four probe results the lead established; where a figure is my own measurement of a *different*
driver it is labelled as such.

## Verdict first

Easy is winnable, and the win is reachable by a **linear argmax policy with 17 numbers**. The
0/100 is not an expressivity limit, not a DPS ceiling, and not the credit cap. It is a
**parametrisation and learning-signal failure**: the winning order lives at *family* granularity,
while the search draws *per-token* priorities, and at token granularity a random order almost never
even lets the clock move — 398 of 400 sampled orders never leave round 1.

| # | Claim | Evidence |
|---|---|---|
| 1 | Easy is winnable by a fixed priority policy | `royal-first clears=10/10`, seeds 2000..2009, every one `rounds=41 won=true lost=false boss_timeout=false` |
| 2 | The win is linearly expressible | `family-flat: clears = 10/10` — a pure linear weight vector over `FEATURE_WIDTH`, `weights[slot] = CEILING - rank_of(token, false)`, 17 family ranks, no per-token sub-order |
| 3 | A *random* token-level priority vector is not enough | `needle: 0/400 uniform random priority vectors clear both seeds [2100, 2101] (0.00%)` |
| 4 | CEM never scores a single non-zero episode | `0/192 episodes`, 8 generations, `best=0.0000 mean=0.0000 elite=0.0000` every generation, sigma flared 2 → 3 → 4.5 → 6.75 → 8.0 and pinned at the ceiling |
| 5 | The search space is the wrong granularity | `discriminative_slots` = 171 of 1041 (16.4%) measured here, 150/1041 in the lead's run; per-token identity slots, i.e. ~1147 distinct token priorities, where the solution is 17 family ranks |
| 6 | Family granularity is materially denser than token granularity | random **family** orders: **56/400 (14.00%)** clear both needle seeds; random **token** orders: 0/400 |
| 7 | The untrained policy's losses are lane leakage and boss stalls, not DPS shortfall | 91 credit exhaustion / 9 boss timeout / 0 deadline, out of 100 |

Claims 1–5 are the lead's; I re-ran 1 and 2 in this session and both reproduce exactly
(`royal-first clears=10/10`; `probe-exact (sub-order kept): clears = 10/10`;
`family-flat: clears = 10/10`). Claim 6 is measured in this session. Claim 7 is measured in this
session and disagrees in detail with an earlier reading — see §4.

## 1. Provenance, and what each driver is

Three different configs appear in this analysis and they must not be conflated.

**The learner's config** is `order_config` (`or-ordr-cli/src/main.rs:2200`): `profile =
"autonomous"`, `control_mode = "policy"`, `story_track = "cited-route"`, `hidden_track =
"cited-air"`, `max_rounds = 66`, everything else from `EpisodeConfig::default()`. That default
already sets `wisp_track: "held"` (`episode.rs:2545`), and `EpisodeConfig::validate()`
(`episode.rs:2566`) *refuses* the autonomous profile at any other value
(`AutonomousNeedsHeldWisps`). So **held-wisp is the learner's own config, not a probe-only setting**
— the probe does not differ from the learner on the wisp track.

**The winning probe config** is `probe_config` (`examples/wisp_probe.rs:70`,
`examples/priority_encode.rs:42`), which is `order_config` for Easy at `max_rounds = 66` with
`wisp_track = "held"` written out explicitly. It is the same contract as the learner's. What makes
it win is the *decision rule* — a fixed priority list, `argmax` over one-hot features — not a
different environment.

**Sampling vs argmax.** `eval` (`eval.rs:454` → `rollout`, `:487`) draws from the softmax with
`seed_stream(seed)`; it is **sampling**, not `argmax`. So the untrained 0/100 is a statement about a
*sampled* behaviour of a zero weight vector. Under `argmax`, a zero vector is worse, not better:
every logit ties at 0.0 and `argmax_episode` breaks ties by first-legal, and `prioritize`'s
`sort_key` places `noop` ahead of `advance` (the tie-order the `cem_bootstrap` probe prints at an
all-zero vector is `noop`, `advance`, ... in that order). Measured directly (`--select argmax`, seeds 500–502, `--max-steps 400`):
`chosen = {"Noop": 1200}`, `rounds = [1,1,1]`, `line = [0,0,0]`. **An all-zero argmax policy never
advances and can never win.** That is the honest baseline for "no learning at all".

## 2. The search needle is at the wrong granularity

`cem_bootstrap` restricts its draw to `discriminative_slots` (`cem.rs:159,173`), the slots on which
at least two legal actions' feature rows differ. That set is measured from real play; in this
session it reports `measured 171 decision-relevant slots of 1041 (16.4% of the width)` from 6 walk
seeds. Those 171 slots are **per-token identity one-hots**. A CEM candidate is therefore effectively
a per-token priority order over the ~1147 distinct legal tokens observed — a strictly larger and
far sparser space than the one that contains the known solution.

`priority_encode` shows where the solution actually lives: `family-flat` assigns every token of a
clause the *same* weight (`CEILING - rank_of(token, false)`, `priority_encode.rs:96` and its
`with_sub_order=false` path), 17 family ranks, no per-token sub-order — and clears 10/10. Encodable
coverage is `1094/1143` tokens, with 49 left at weight 0.0 (below `advance`, so never preferred):
`{"alchemy": 12, "available_fuses": 1, "available_research": 1, "gamble": 1, "kc_cast": 32,
"open_chest": 1, "story_attack": 1}`. The run still clears 10/10 with those unranked.

### Quantified: family needle vs token needle

I added `examples/family_needle.rs`, which draws random **permutations of the family ranks**
(`rank_of(_, false)`, derived by calling `rank_of` itself rather than re-typed), encodes them the
same way `family-flat` does, and scores them with the same `argmax_episode` on the same two seeds
`cem_bootstrap --needle` uses. The permutation is over `rank_of`'s 18 buckets (0..=17); the lead
summarises the same structure as "17 family ranks", which is the count of ranked clauses below
`advance`.

```
probe-order clears on 2004..2014 = 10/10 (reference arm)
encodable tokens at family granularity = 1100/1147, unencodable = 47
  families present over encodable tokens: {0: 1, 1: 75, 2: 1, 3: 9, 5: 18, 6: 1, 8: 2, 9: 1,
    11: 1, 14: 2, 15: 3, 16: 10, 17: 1, 99: 975}
family-flat reference order on 2004..2014 = 10/10
  max round reached: <=2: 0, 3-9: 149, 10-19: 115, 20-40: 77, 41+: 59
random FAMILY orders: 56/400 clear both seeds, 62/400 clear at least one (14.00%)
  wins histogram (wins: candidates): [338, 6, 56]
```

The family histogram makes the size concrete. `rank_of(_, false)` has 18 buckets (0..=17) but only
**13 of them are populated** over the 1100 encodable tokens, and **975 tokens fall in bucket 99**,
i.e. `rank_of` does not mention them, so they keep weight 0.0 and sit below every ranked token
(including `advance` at rank 17 → weight 83) — which is exactly why the clock keeps moving. So a
"family order" is not 17 free numbers either: it is **13 ranks plus a fixed 0.0 floor**, and 89% of
the token vocabulary is pinned at that floor. The 14% clear rate comes from ordering 13 things.

Against the token-level measurement from `cem_bootstrap --needle 400`:

```
wins histogram (wins: candidates): [400, 0, 0]
max round reached: <=2: 398, 3-9: 2, 10-19: 0, 20-40: 0, 41+: 0
sample of 48 episodes: 0 defeats, 48 stalled in a cycle, end rounds min/median/max = 1/1/2
needle: 0/400 uniform random priority vectors clear both seeds [2100, 2101] (0.00%)
```

**14.00% vs 0.00%, and the funnel explains it.** At token granularity 398/400 random orders never
leave round 1: they stall in a deterministic cycle on a non-advancing action, and
`episode_outcome`'s cycle detector catches all 48 sampled cases as `stalled`, with 0 defeats. The
problem is not that these policies lose late; most of them never start. At family granularity 0/400
stall before round 3, and 59/400 reach round 41. Family granularity is not merely a smaller search
space — it is the space in which the clock reliably moves at all.

That is a **structural finding about parametrisation, not a hand-written policy**: over family
ranks, a random draw clears 14% of the time, so CEM over 17 family ranks would have a ranking
signal on its very first generation. Over 1147 token slots it has none, which is exactly what the
flat `best=0.0000 mean=0.0000 elite=0.0000` reports.

### Why sigma flaring could not have helped

`sample_candidate_masked` (`cem.rs`) draws `mean + sigma * unit_normal(...)` per in-scope slot from
an all-zero mean. A positive rescaling of every logit cannot change an argmax, so **the candidate
distribution is uniform over priority orders whatever sigma is** — this is stated in
`random_needle`'s own doc comment, and I verified it numerically: emitting candidate 0 at sigma 2.0
and at sigma 8.0 gives `distinct ratios w(8)/w(2) = ['4.000000000']` on all 146 non-zero slots, one
single ratio. Raising sigma 2 → 8.0 explores the same order distribution at a larger numeric scale.
The pinned sigma is a *symptom* of `tied` never clearing, not a cause of failure, and no sigma value
could have found the needle.

## 3. The action-mix gap: what a winner does that a loser does not

Winning mix, `wisp_probe` seed 2000 (won, 362 steps, round 41):

```
advance x40, buy_h06f x24, buy_h0ax x1, dig x1, fuse x67, navi x1,
open_e016 x7, open_e017 x7, open_evolution x1, open_wisp x89,
research x113, select_wisp x11
```

Untrained mix, zero policy over seeds 500–599, 94,528 steps across 100 episodes
(`census --seeds 500..599 --max-steps 2500`, sampling exactly as `eval` does):

| token | chosen | share of steps | per episode | winner share |
|---|---|---|---|---|
| `move` | 70,615 | 74.70% | 706.1 | 0 (never) |
| `warehouse` | 6,987 | 7.39% | 69.9 | 0 |
| `research` | 5,631 | 5.96% | 56.3 | 31.2% |
| `noop` | 1,716 | 1.82% | 17.2 | 0 |
| `story_attack` | 1,714 | 1.81% | 17.1 | 0 |
| `advance` | 1,698 | 1.80% | 17.0 | 11.0% |
| `open_wisp` | 1,508 | 1.60% | 15.1 | 24.6% |
| `fuse` | 1,450 | 1.53% | 14.5 | 18.5% |
| `buy_h06f` | 731 | 0.77% | 7.3 | 6.6% |
| `select_wisp` | 672 | 0.71% | 6.7 | 3.0% |
| `open_e016` | 5 | 0.01% | 0.05 | 1.9% |
| `open_e017` | 130 | 0.14% | 1.3 | 1.9% |

`refused: {}`, `refusal_info: {}` — every chosen action was accepted; nothing is lost to refusals.

In plain terms: **the loser spends three quarters of its life on `move`**, an action that changes
position and nothing else, plus 7.4% on `warehouse`; the winner never takes either. The three
families whose *rate* is the win — `research` (31.2%), `open_wisp` (24.6%), `fuse` (18.5%) — are
present in the loser but at 5.96%, 1.60% and 1.53%. `open_e016` is effectively absent from the loser
(5 actions in 100 episodes). The lead's expectation is confirmed with numbers: `advance`/`noop`/
`move` dominate the loser, and `research`/`fuse`/`open_wisp` are near-zero *as a share of its
behaviour*.

Two things this refutes. First, the loser is **not** hoarding gold in this run: end-of-episode gold
has median 1,088, and only 1/100 episodes ends above 10,000. Second, `move` dominates because the
mask offers it: `move` is 74.62% of all 6,187,280 offered actions, and the policy's take-rate on
`move` (1.53%) is essentially the same as on everything else — it is sampling uniformly over a mask
whose overwhelming majority is movement. The failure is a **sampling-over-a-huge-mask** effect, not
a taste for movement.

## 4. Why the untrained policy loses: 91 credit exhaustion, 9 boss timeout, 0 deadline

I classified all 100 episodes by racing `lost` against the four places `episode.rs` can set it
(`:3875` story egghead deadline, `:4661` credit exhaustion, `:5285` boss row still on the line at a
boss round's end, `:5358` round-35 story deadline — hard+ only, so it cannot fire on Easy).
`census --loss-causes --seeds 500..599`:

```
{"boss_timeout": 9, "credit_exhaustion": 91}
```

- **credit_exhaustion: 91** — `deaths_lost = 20` (all 20 credits spent), `deaths_remaining = 0`,
  line 100–119 against Easy's `line_limit` of 100, dying at rounds 4–33, mode round 19.
- **boss_timeout: 9** — always round 30 (`o01X`), `deaths_remaining = 20`, `deaths_lost = 0`, line
  23–75. A boss row was still alive when round 30 ended.
- **deadline: 0.**

**A correction to an earlier reading.** `EpisodeState::deaths` is *remaining* death credits, not
deaths suffered (`episode.rs:2827`, `:3943`, and the eval log's own schema line: `` `deaths` |
`f64` | death credits left ``). So `deaths == 20` means **no credit was ever spent**, and the 10
rows in the baseline log with `deaths = 20` are the *opposite* of "20 lives lost": they are runs
that never reached the line cap at all. 8 of those 10 are `lost: true` (a boss row survived a boss
round); the other 2 are `truncated: true` with `lost: false`, i.e. the 2,500-step cap cut the
episode mid-run. In the same log 90 rows carry `deaths = 0`, all `lost: true` — those are the
credit-exhaustion losses, and they are the ones that mean "the line was over cap 20 times." Lane
leakage is the `deaths_remaining = 0` / `deaths_lost = 20` group, i.e. the *other 91* in my driver,
and it is the dominant failure by a wide margin.

### The boss-30 wall, framed correctly

Do not read the probe's `dmg_ratio` as a DPS shortfall. It is defined as `round_dmg / spawn_hp`,
where `round_dmg` is `est_round_damage`: per unit, `unit_hit(unit, armor_multiplier(armor)) *
(floor(round_seconds / cd) + 1)`, summed over the army — i.e. theoretical capacity over the whole
round clock (`round_seconds` is 60 s on `round % 10 == 0 && round <= 50`, 35 s otherwise,
`episode.rs::round_seconds`). On the ten *winning* seeds:

```
seed 2000 R30 o01X spawn_hp=637500 armor=115.10 hp_left=0 killed=true army=30 round_dmg=258639 dmg_ratio=0.406
seed 2005 R30 o01X spawn_hp=637500 armor=115.10 hp_left=0 killed=true army=31 round_dmg=144637 dmg_ratio=0.227
seed 2007 R30 o01X spawn_hp=637500 armor=115.10 hp_left=0 killed=true army=20 round_dmg=282160 dmg_ratio=0.443
seed 2000 R40 o01Y spawn_hp=2465000 armor=170.10 hp_left=0 killed=true army=32 round_dmg=199570 dmg_ratio=0.081
```

`dmg_ratio < 1` on all four boss windows, and `killed=true` with `hp_left=0` every time. The ratio
therefore does **not** predict survival; the boss dies anyway, through the armour-ignoring royal
path rather than through raw capacity (see the `wisp_probe` header on `A0VQ`/`A0IW`). Any statement
of the form "the boss survives because the ratio is below one" is false here.

Boss HP used, and which reading: `o01V` 12,325 (R10), `o01W` 72,250 (R20), `o01X` **637,500** (R30),
`o01Y` **2,465,000** (R40). These are the `w3u`-table `spawn_hp` values the probe reads from
`state.map.round_spawns(...)`, not the tech-scaled figures; the 637,500–750,000 and
2,465,000–2,900,000 ranges in earlier notes differ only by that reading.

What the untrained policy's 9 boss stalls actually look like (measured, not inferred — boss row HP
at the losing step):

```
seed 516 R30 line=71 hp_left=306,664 of 637,500 (48.1%)
seed 525 R30 line=70 hp_left=515,943 of 637,500 (80.9%)
seed 541 R30 line=75 hp_left=324,047 of 637,500 (50.8%)
seed 566 R30 line=48 hp_left=306,097 of 637,500 (48.0%)
seed 567 R30 line=23 hp_left= 34,569 of 637,500 ( 5.4%)
seed 569 R30 line=36 hp_left=545,963 of 637,500 (85.6%)
seed 573 R30 line=65 hp_left=212,481 of 637,500 (33.3%)
seed 584 R30 line=53 hp_left=251,022 of 637,500 (39.4%)
seed 593 R30 line=70 hp_left=401,277 of 637,500 (62.9%)
```

The bosses are 5–86% alive at the timeout, with median ≈ 48%. One seed (567) is within 5.4% of a
kill, and its line was only 23 — so its failure is not throughput on the boss at all but a thin
board. These 9 are a real but *minority* failure mode: 9% of episodes, against 91% lane leakage.

## 5. The one action that removes a lane unit is filtered out of the policy's action space

`kc_cast` demonstrably removes lane rows. `--kc-lane --seed 500 --max-steps 2500`, reading the raw
`EpisodeEnv::mask` (not `Sim::legal_actions`) and casting the first `kc_cast:A0BZ:*`:

```
cast 1: line_before 29 -> line_after 22 (rows_removed 7), mana 544 -> 44,
        accepted: true, info: "accepted:kc_cast:A0BZ:-4960.0:5632.0",
        visible_to_policy: false
cast 2: round 26, line_before 55 -> line_after 45 (rows_removed 10), visible_to_policy: false
```

But `prioritize` (`linear.rs:1020`) begins with `filter(|action| action_supported(...))`, and
`action_supported` (`linear.rs:1345`) is a fail-closed **whitelist by prefix** that does not list
`kc_cast`, `open_chest`, `gamble` or `available_*`. `Sim::legal_actions` (`backend.rs`) is the only
bridge from the mask to the policy and it applies that filter. Measured on seed 500
(`--probe-filter --seed 500 --max-steps 2500`):

```
kc_allowed_steps: 297, kc_allowed_max: 32
first_kc_allowed: [62, 5, 100.0, 8]     # step 62, round 5, mana 100, 8 aims
mask_tokens_dropped_by_action_supported: [["kc_cast", 4976], ["available_fuses", 358],
  ["available_research", 358], ["open_chest", 325], ["gamble", 72]]
```

So the mask offers the nuke on 297 of 2500 steps, and the learner's filter removes all 4976
occurrences before any policy — sampled or argmax, trained or not — sees them. I have **not**
measured whether unfiltering `kc_cast` would change the untrained clear rate; that is an open
question, listed in §7. It is not required for the headline, because the win is already reachable
without it (10/10 with `kc_cast` at weight 0.0).

## 6. Ranked constraints on the 0/100

Ordered by how much of the gap each explains, with what would have to be true for it to be the
binding one.

1. **Parametrisation / learning signal (dominant).** The solution is 17 family ranks; the search
   draws ~1147 per-token priorities. At token granularity 0/400 random orders clear and 398/400
   never leave round 1; at family granularity 56/400 clear. CEM's 8 generations of 12 candidates
   never scored a non-zero episode, so it had no ranking signal in any generation. This alone
   explains the 0/192.
2. **Behavioural gap (mechanism).** The zero policy spends 74.7% of its steps on `move` and 7.4% on
   `warehouse`, and 1.60%/1.53%/5.96% on `open_wisp`/`fuse`/`research` where the winner spends
   24.6%/18.5%/31.2%. It is sampling uniformly over a mask that is 74.6% movement actions.
3. **Lane leakage (91% of losses).** The dominant defeat is spending all 20 death credits to
   over-cap pressure at rounds 4–33 (mode 19), with a full line of 100–119.
4. **Boss stall at round 30 (9% of losses).** 5–86% of `o01X`'s 637,500 HP left at the timeout;
   one seed within 5.4%.
5. **Action-space filter (unquantified).** The only row-removing action, `kc_cast`, is invisible to
   the policy. Effect on the untrained rate not measured.

Explicitly **not** the binding constraint: DPS capacity, the credit cap, and gold hoarding. The
winners kill `o01X` and `o01Y` with `dmg_ratio` 0.227–0.443 and 0.048–0.210 respectively; the loser's
median end-gold is 1,088 with 1/100 episodes above 10,000.

## 7. Not measured

- Whether unfiltering `kc_cast` (or `open_chest`, `gamble`, `available_*`) changes the untrained
  clear rate. The probe shows the cast works and is filtered; the counterfactual is unmeasured.
- Per-kind refusal counts. On the zero-policy band the totals are `refused: {}` and
  `refusal_info: {}`, so there is nothing to break down there; they were not collected for any
  trained or CEM policy.
- Any trained autonomous checkpoint. None exists in this tree, so every statement about "the
  learner" above is about a zero or freshly-sampled weight vector, never a converged one.
- The *rate* at which family-granularity CEM converges. I measured the needle density (14%), not a
  CEM run over family ranks. A curriculum over the 17 family ranks is the obvious next measurement
  and is deliberately not proposed as a change here.
- The exact `discriminative_slots` count is seed-dependent: 171/1041 in my 6-walk-seed measurement,
  150/1041 in the lead's. Both are per-token identity slots; the argument does not depend on which.

## 8. Reproduction

All from `rust/`:

```
cargo run --release -p or-ordr-learn --example wisp_probe          # royal-first clears=10/10
cargo run --release -p or-ordr-learn --example priority_encode     # probe-exact / family-flat 10/10
cargo run --release -p or-ordr-learn --example family_needle -- --count 400
cargo run --release -p or-ordr-learn --example cem_bootstrap -- --generations 0 --episodes 1 --needle 400
```

and from `rust/scratch/train/census/` (`target/release/census.exe`), a scratch driver, not a crate:

```
census --loss-causes --seeds 500..599        # {boss_timeout: 9, credit_exhaustion: 91}
census --seeds 500..599 --max-steps 2500     # action histogram, refused/refusal_info
census --select argmax --seeds 500,501,502   # zero weights => noop forever
census --probe-filter --seed 500 --max-steps 2500
census --kc-lane --seed 500 --max-steps 2500
```

## 9. Caveats on my own measurements

- My scratch `census` driver does **not** reproduce the baseline log's per-seed trajectory. Matching
  the baseline's `observe()`-then-`legal_actions()` order and using the real `policy.sample` still
  gives different `rounds`/`deaths` per seed: the baseline log records seed 500 as
  `rounds=22 steps=923 line=116 deaths=0`, my driver gives 25. Per-seed numbers are therefore quoted
  only from `logs/eval_easy_untrained_100_seed500.jsonl`; my driver's numbers are used only for
  *aggregate* claims (the 91/9 split, the action histogram over 94,528 steps) where its own
  internal consistency is what matters. The 91/9 split is my driver's; the baseline log's own fields
  support the same shape (90 rows with `deaths = 0` i.e. credits exhausted, 8 with `deaths = 20`
  plus 2 step-cap truncations).
- `family_needle` derives its family map by calling `rank_of(token, false)` rather than re-typing it;
  an earlier revision hand-typed a 17-bucket map that merged `navi:*` and `open_e01A` tokens, which
  made its own reference arm score 0/10 and voided the comparison. The version quoted above has a
  `family-flat reference order = 10/10` self-check that fails loudly if the map drifts again.
- 4 gate tests currently fail in `cargo test --workspace` (`audit.rs:1294/1313/1490/1503`, all
  showing `left: ["berry_shop", "navi:gPo:2", "story_portal"] right: []`). That is another lane's
  `EXPECTED_OFF_GAPS` repair, not a regression from anything here, and I did not touch it.
