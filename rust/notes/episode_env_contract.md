# episode + env port contract (Python `ordr` -> Rust `or-ordr-core`)

Derived by reading the live tree, not from lane reports. Every claim carries `file:line` at the hashes in
section 0.1; constructs whose line moved during concurrent lane edits are cited by **name** plus the anchor
table, not by a bare number. Anything not established from the source is marked **UNKNOWN** with what would
settle it. The Rust port is correct only when it reproduces `rust/oracle/golden.json`.

## 0. Provenance and the golden path

### 0.1 Hashes the line numbers below were verified against (sha256, first 16)

| file | sha256[:16] |
|---|---|
| `ordr/env.py` | `79e6b1132b548f4e` |
| `ordr/episode.py` | `68aa053352f55a56` |
| `ordr/linear_policy.py` | `3aab1cbc00e4a2b5` |
| `ordr/action_audit.py` | `d351ca98fff60d71` |
| `ordr/navigation.py` | `3273f48761c2ded3` |
| `ordr/game_clock.py` | `740d2edb6abc0bd8` |
| `ordr/fusion.py` | `42c0214576a62c93` |
| `ordr/combat.py` | `a76b922f6f934e48` |
| `ordr/quest_source.py` | `10e0aee3fe4d9ac6` |
| `ordr/skills.py` | `035209c7b79fc78e` |
| `ordr/wildcard_board.py` | `600bd4a3306df7e9` |

`ordr/env.py`, `ordr/episode.py` and `ordr/action_audit.py` were rewritten by a concurrent lane at
11:30:40 KST while this file was being written, so numbers drifted by +1 to +30. If a hash above no longer
matches, re-grep the construct name before trusting a number.

### 0.2 Verified anchor table (current tree)

| construct | line |
|---|---|
| `env.reset`: `self.rng = random.Random(seed)` | `env.py:147` |
| `env.reset`: `_oi0 = random.Random((seed*2654435761)&0xFFFFFFFF).randint(1,1000000)` | `env.py:150` |
| `env.reset`: guarded / compat roll state | `env.py:154` / `env.py:156` |
| `env.reset`: five initial wisps | `env.py:159` |
| `env.reset`: `self.quest_state = (QS.QuestState(...) if profile == 'autonomous' else None)` | `env.py:270` |
| `env.reset`: `self._apply_income()` (round-1 income) | `env.py:307` |
| `env._ensure_ids` / `env._sync_world` / `_spawn` pop | `env.py:321` / `325` / `336` |
| `env.MOVE_TARGETS` | `env.py:345` |
| `env.observe` | `env.py:490` |
| `env.mask` | `env.py:655` |
| `env.mask`: `wildcard_board:<raw>` keys | `env.py:909` |
| `env.step` / `_step_impl` / first branch (`noop`) / last branch (`hidden:`) | `env.py:1049` / `1134` / `1149` / `1367` |
| `env._warehouse` Pho gate | `env.py:1969` |
| `env._berry_shop` title branch | `env.py:1928` |
| `env._mto` | `env.py:2244` |
| `env._apply_income` | `env.py:2250` |
| `env._event_step` / `wait` branch | `env.py:2279` / `2297` |
| `env._combat_step` / `_combat_close` | `env.py:2372` / `2380` |
| `env._advance` / `_advance_end` / mco hook | `env.py:2393` / `2402` / `2418` |
| `env._advance_end`: income call | `env.py:2430-2432` |
| `episode.SPAWN_TICK` / `armor_mult` / `DECISION_INTERVAL` | `episode.py:53` / `465` / `1963` |
| `episode.wisp_pick_mto` / `_shared_mto` / `gamble_pick_mto` | `episode.py:514` / `558` / `567` |
| `isekai_draw_mto` / `mid_gamble_mto` / `highunit_gamble_branch_mto` / `rare_pick_branch_mto` / `rare_reroll_pick_mto` | `911` / `969` / `978` / `990` / `1020` |
| `class RoundCombat` | `episode.py:1986` |
| `RoundCombat`: `auras`/`_multi_cache` / `story_force` | `2090-2091` / `2101` |
| `RoundCombat.advance_to` / `_tick` | `2115` / `2129` |
| `_tick`: spawn pop / cap check / line advance / story gate | `2139` / `2173` / `2180` / `2189` |
| `_tick`: lane dice / story dice / sorted hits / death roll | `2247` / `2337` / `2290` / `2306` |
| `_tick`: `self.t = t + dt` | `2393` |
| `_source_story_reward` | `2396` |
| `RoundCombat.finish` / `simulate_round_combat` | `2451` / `2501` |
| `linear_policy.STATE_SCALARS` / `feature_vector` / `FEATURE_SCHEMA` | `158` / `427` / `419` |
| `combat.ROLL_MULTIPLIER` / `damage_scale` / `modulo_integer` | `49` / `54` / `97` |
| `quest_source.GuardedRollState.step` / `mto_value` | `68` / `99` |

### 0.3 What the golden exercises

`rust/oracle/golden.py:10-12` defines `layer1` (parsers), `layer2` (the shared OI LCG, `OI_SEED=500`,
10,000 draws, pairs `(0,8),(0,13),(0,41),(1,2),(1,3),(1,4),(1,9),(1,100)`), `layer3` (episodes on
`(500,501,502,503,504)`, 96 actions). `golden.py:342-352` runs layer3 with **`profile="compat"`,
`control_mode="legacy"`, `step_mode="round"`, `mode="off"`**.

Consequences a port agent will get wrong if it assumes autonomous:

* `quest_state` is `None` in compat (`env.py:270`), so the golden draws **no** quest deal/reroll.
* `_mto` goes to `self.rng.randint` in compat (`env.py:2244-2248`), i.e. the **CPython Mersenne Twister**.
* `yto_state` still exists (`RollState`, `env.py:156`) and is consumed by proc damage
  (`skills.py:122-128` with `state=ctx.yto_state`), so the LCG is exercised even in compat.
* `EPISODE_CYCLE` = `advance, fuse, advance, buy_supply, advance, buy_h0ax, advance, gamble` ×12
  (`golden.py:126-137`): only those five families plus `advance` are on the parity path.

Rust therefore needs **two** RNGs to byte parity: CPython `random.Random` and the map OI LCG.

## A. RNG call order

### A0. Streams and seeding

| stream | construction | used by |
|---|---|---|
| `env.rng` | `random.Random(seed)` (`env.py:147`) | every compat draw; every combat draw (shared by reference: `RoundCombat.rng = ctx.rng`) |
| `env.yto_state` (map OI) | `_oi0 = random.Random((seed*2654435761)&0xFFFFFFFF).randint(1,1000000)` (`env.py:150`), then `RollState(_oi0)` compat (`env.py:156`) / `GuardedRollState(_oi0)` autonomous (`env.py:154`) | autonomous `Mto` sites, **and** proc damage in every profile |

The OI seed uses a **second, independent** `random.Random` built from the mixed seed; it must be reproduced
exactly, including `randint(1, 1000000)`.

LCG arithmetic (`combat.py:49-51, 90-129`; `quest_source.py:68-72, 99-112`):

```
ROLL_MULTIPLIER = 0x10DCD; ROLL_MODULUS = 0x7FFFFFFF
jass_int(v): v &= 0xFFFFFFFF; if v >= 0x80000000: v -= 0x100000000
modulo_integer(d, m): r = d - (d // m) * m; if r < 0: r += m        # truncating division; Python // floors
RollState.step(): seed = modulo_integer(jass_int(0x10DCD*seed + 1), 0x7FFFFFFF); return seed
mto_value(oi, lo, hi) = int(oi / 0x7FFFFFFF * (abs(hi-lo)+1)) + min(lo, hi)   # float division, then truncate
mto(roll, lo, hi) = mto_value(roll.step(), lo, hi)
_shared_mto(roll, lo, hi) = one step + the same expression, with a range assert (`episode.py:558`)
```

`GuardedRollState.step` adds `0 <= v < 2^31-1` or raise. `rolled_factor` (`combat.py:132-137`) =
`start + span * (step()/0x7FFFFFFF)`: **one LCG step per rolled proc per target**.

### A1. Draw order in one full round (round mode)

`env.step('advance')` → `_advance` (`env.py:2393`) → `simulate_round_combat` (`episode.py:2501`) =
`RoundCombat(ctx)` + `advance_to(inf)` + `finish()`; then `_advance_end` (`env.py:2402`).

**Reset** (`env.py:140-308`), before any action:
1. `_oi0` on its own Random (`env.py:150`).
2. five initial wisps, list comprehension, each `wisp_pick` = one `randint(0,8)` (`env.py:159`).
3. `_apply_income()` (`env.py:307`) — see R below; round 1 income precedes the first action.

**RoundCombat constructor** (`episode.py:1986-2113`):
4. round 50 on HARD+ only: `ctx.deaths = 0` and `WISP_GRANT[difficulty]` × `rng.choice(legend_pool())`.
5. compat auto-research / auto-shop (no RNG).

**Each tick** (`_tick`, `episode.py:2129-2394`), in this exact order:
6. spawns whose `next_spawn <= t` are appended (`:2139`, `SPAWN_TICK = 0.5`).
7. `ctx.cast_tick(rc, t)` — pending casts land (no RNG).
8. `ctx.spatial_tick(rc, t, dt)` — opt-in movement (no RNG).
9. `max_count` diagnostic sample (no RNG).
10. cap cadence at `:2173`: every 0.5 s, `len(line) >= unit_count_limit` → `deaths -= 1`, loss at 0.
11. line advance `u[3] += speed*dt` (`:2180`).
12. story gate (`:2189`): **`rng.random() < STORY_DUTY`** only when `story_enabled` and
    `story_track != 'cited-route'`; default track is `'off'`, so the golden draws none.
13. distances, aura-table rebuild (`:2193-2207`).
14. **for `a` in `army` (list order)**: skip warehouse / air-raid / spatial-skipped; pick target;
    `base = a.dmg + ub[raw] + sum(rng.randint(1, a.sides) for _ in range(a.dice))` (`:2247`); per
    `data_skills` handler in list order `if rng.random() < h.chance` (`:2248`); `hit = base * armor_mult(...)
    * damage_scale(...)`; multi-target extension; skill proc `if sk and rng.random() < sk.chance` then
    per-target `proc_*_damage(..., yto_state)` draws.
15. apply `hits` in `sorted(hits, reverse=True)` order (`:2290`); per death `if rng.randint(1,4) == 3`
    (`:2306`) pays lane gold; boss reward table (no RNG).
16. story units (army order, then spatial-appended): same dice/proc draws (`:2337`); payouts may draw
    `rng.choice(pool('oS'))`, `rng.choice(pool('KE'))` or the story item grants.
17. shops: `high_gamble(rng)` / `cheap_gamble(rng)` when `auto_shop` (compat only).
18. `self.t = t + dt` (`:2393`).

**finish()** (`episode.py:2451-2500`): no RNG; writes scalars back; boss timeout and the round-35 story
deadline can set `lost`.

**`_advance_end`** (`env.py:2402-2431`): ledger records; early return if lost; `game_t0 +=
round_seconds(r)`; `_quest_round_end()`; `r += 1`; `fuses_this_round = 0`; mco at `r == 25`
(`env.py:2418`, no draw); `qz` snapshot at round 66.
**R** `if self.r < end_round: self._apply_income()` (`env.py:2430-2432`): `+2` wisps (T0o
`:28058-:28065` for Dk 1..50, L0o `:18885-:18892` for 51..66); with `wisp_track='held'` they become
`held_wisps`; otherwise, **per pending wisp**, if `r >= max(LUMBER_FROM, LUMBER_SCHEDULE_FROM)` and
`to_lumber > 0` → `_mto(1,100) > 33` → `+1 wood` else `+75*r gold` (lcF `:58916`), else
`make_attacker(_wisp_pick())` = **one `randint(0,8)`**.

### A2. Draw sites outside the round loop

| action | draws | site |
|---|---|---|
| `gamble[_h06B/_h06C/_h06D/_h069]` | compat `ep.gamble_pick(self.rng,…)`; autonomous `gamble_pick_mto` | `_named_gamble`, `env.py:1813`; `episode.py:567-579` |
| `buy_h0aw` | `randint(0,len(pool)-1)` then `randint(1,100)` — two draws, left to right | `_buy_h0aw`, `env.py:2185` |
| `search` | `_mto(1,2)` (or forced 1), `_mto(1,100)`, `_mto(1,1000)` | `_search`, `env.py:1653` |
| `recycle[:uid]` | `_mto(1,100)` ≤35 → wisp, then `_mto(1,1000)` ≤35 → lumber | `_recycle`, `env.py:2097` |
| `sell:*` | `_mto(1,100)` ×0 (rare) / ×1 (special) / ×2 (uncommon, loot nested) | `_sell`, `env.py:2118` |
| `exchange:A0CI` / `A0EZ` / `A0DB` / `A0MA` | `_mto(1,10)` / `_mto(1,2)` / `_mto(1,100)` / `pool[_mto(0,13)]` | `_exchange`, `env.py:2004` |
| `open_wisp` / `open_evolution` / `reroll:<uid>` | `_wisp_pick` (`randint(0,8)`) / `evolution_pick_mto` or `randint(0,12)` **then** `EV.draw_body(self.rng)` (hQ body, `env.py:1350-1358`) / redraw loop until `oO[w] != raw` | dispatch chain `env.py:1149-1371`; `episode.py:1020` |
| `navi:random` | `randint(1,2)`; plus `randint(1,100) > 33` | `env.py:1434`, `env.py:1558` |
| `wildcard:*`, `wildcard_board:*`, `dig`, `trait:*`, `warehouse:*`, `berry_shop:*` | none | dispatch |

Each `_mto` site is exactly one draw on whichever stream is selected. Do not pre-draw or reserve.

### A3. Loops that draw, and the order they rely on

| loop | order | Rust |
|---|---|---|
| initial wisps | list order | `Vec` |
| per-tick army attacks (`_tick`, army loop) | **`army` list order**, mutated (appends) within the round | `Vec<Attacker>` |
| dice | left-to-right, `a.dice` times | loop, not `sum` over a set |
| data skills | parser order of `unit_data_skills()[raw][0]` | `Vec` |
| area proc targets | `for j, v in enumerate(line)` | `Vec` |
| hit application | `sorted(hits, reverse=True)` | sort explicitly |
| **aura armor sum** | **dict insertion order** (see trap 3) | insertion-ordered map |
| story units | army order, then spatial append | `Vec` |
| income wisps | count loop | scalar |

**Set/dict-ordering traps (3 real, 2 benign):**

1. `episode.py:2091` `self._multi_cache = {_r: multi_targets(_r) for _r in {a.raw for a in army}}` — a
   **`set` comprehension over rawcodes**. Values are pure per raw and the dict is read with `.get(raw)`, so
   results are safe; the construction order is undefined. Build from a `Vec`/`BTreeSet` of raws.
2. `episode.py:2101` `self.story_force = set()` — membership only (`id(a) not in story_force`). Port as a
   `HashSet<usize>` or `Vec`; note the ids are **Python object identities**, so the Rust equivalent must key
   on something stable (uid or index).
3. **`episode.py:2090/2196` `self.auras` is a dict iterated in the armor sum.** Duplicate ability ids
   overwrite in army order, and the sum at the hit line iterates `auras.values()`. Float addition is not
   associative, so a Rust `HashMap` changes the last bits of `armor_mult`'s argument and therefore damage.
   **Port as IndexMap/Vec with first-writer-wins and insertion order preserved.**
4. `env_smoke.py:28-40` `legal_actions` iterates `obs['mask'].items()`; the policy sorts afterwards, so it is
   order-independent, but the mask order is observable through `obs['mask']`. Build `mask` in the same
   insertion order as `env.mask()`.
5. Benign: `techs`, `item_flags`, `exchange_used`, `otama_used`, `hidden_done` are membership-only and only
   iterated through `sorted(...)` in `observe()`.

Range/fill traps: `mto_value` uses `abs(hi-lo)+1` with `min(lo,hi)`, so a reversed range is legal on the map
path; `randint(lo,hi)` is inclusive and must not be implemented as `randrange`.

### A4. `_sync_world` / `RoundCombat` boundary

`RoundCombat.__init__` binds `army`, `res`, `line`, `levels` **by reference** (docstring
`episode.py:1986-1996`); `advance_to`/`_tick` mutate those containers live; `finish()` writes back only
scalars (`episode.py:2451-2500`). `_ensure_ids` (`env.py:321`) assigns `uid`s from a monotone counter;
`_sync_world` (`env.py:325`) **pops** the one-shot `_spawn` (`env.py:336`) into the per-uid position record
and drops world entries for uids no longer in the army. Rust: the world is **mutated, not rebuilt**; `_spawn`
is a consumed field; `uid` is monotone.

`line` is a `Vec<LineRow>`, where `LineRow` is `[hp, armor, speed, position, boss_raw]` plus the A11S level;
combat pops dead rows in descending index order, so vector indices are part of the algorithm.

## B. Tick order within a round

A round is `RoundCombat(ctx)` (round-50 grant, compat auto-research/shop, spawn table from `round_units`,
boss row, `length = round_seconds(r)`), then `_tick` at `t = 0, 0.1, 0.2 …` until `t >= length`, then
`finish()`. Each tick runs: **spawn pop** on the 0.5 s grid (`SPAWN_TICK = 0.5`, `episode.py:53`; the map's
`.5` timer `T0o :28052` → `Tk=35` spawn budget → `l0o :58286`), **pending-cast landing**, **spatial
movement**, the `max_count` sample, the **0.5 s death-credit cap** (`n0o :29287-:29346`, evaluated at round
start and every 0.5 s), **line advance**, the **story duty roll** (uncited track only), **per-army-unit
attacks** (dice → data-skill procs → skill proc → area/secondary → hit application descending → boss reward
→ death gold), **story-unit attacks and payouts**, then **in-combat shops** and `t += dt`. `finish()` writes
scalars and may lose the round (boss timeout, round-35 story deadline). `env.step('advance')` = one whole
round in `step_mode='round'` (`_advance`, `env.py:2393`); in `step_mode='event'` the same round is split by
`DECISION_INTERVAL = 5.0` (`episode.py:1963`) via `_combat_step` (`env.py:2372`) and `_combat_close`
(`env.py:2380`), with `wait` (`env.py:2297`) advancing to the next clock event. Economy runs in
`_advance_end` **after** `r += 1`, i.e. after the round it pays for.

## C. Action dispatch

`env.step` (`env.py:1049`) → `_step_impl` (`env.py:1134`); in event mode with a live round, `_event_step`
(`env.py:2279`) intercepts `advance`/`wait`, re-checks the mask for everything else, and delegates back to
the same `_step_impl`. The round-mode chain is `env.py:1149-1371`; `wait` exists only in event mode.
**55 distinct action forms** (54 in round mode).

Fixed: `noop` `:1149`, `buy_supply` `:1151`, `gamble`/`gamble_h06B`/`gamble_h06C`/`gamble_h06D`/`gamble_h069`,
`fuse`, `fuse:<ability>`, `research:<uid>`, `select_wisp`, `select_wisp:<raw>`, `sell_ship`,
`recycle:<uid>`, `recycle`, `sell:<rarity>:<uid>`, `buy_wood`, `buy_rare`, `buy_h0az`, `buy_h06f`,
`buy_h0al`, `buy_h0ax`, `buy_h0aw`, `advance`, `search`, `open_e017`, `open_e019`, `open_e016`,
`open_e01A:<mc|Gc|rc>`, `dig`, `trait:<spell>@<uid>`, `navi:random`, `navi:UPo:1/2/3`, `navi:PPo:1/2/3`,
`navi:CPo:1..3`, `navi:gPo:1..3`, `exchange:<A0CI|A0EZ|A0DB|A0IY|A0JR|A0BV|A0MA>`, `warehouse:ao_toggle`,
`trait_engineering`, `open_wisp`, `open_evolution`, `quest:<code>`, `quest_swap:<slot>`, `hidden:<name>`,
`isekai_gamble`, `wait` (event only).
Per-unit: `warehouse:store:<uid>`, `warehouse:take:<uid>`, `berry_shop:skin:<raw>:<id>`,
`berry_shop:title:<id>`, `move:<uid>:<entry|exit|oc|start>`, `stop:<uid>`, `reroll:<uid>`, `wildcard:<uid>`,
`wildcard_board:<raw>`.

Side effects are the ones in the row of `env._step_impl` for each form; every dispatch line is in
`env.py:1149-1371` except `wait` (`:2297`).

`move_to` does **not** exist in the live tree: the move family is `move:<uid>:<target>` with
`MOVE_TARGETS = ('entry','exit','oc','start')` (`env.py:345`). A Rust CLI expecting `move_to` is a naming
mismatch to resolve before porting the CLI.

`sell:` rarity tags come from `episode.SELL_TAGS` (`episode.py:314`, resolved by `sell_tag`, `:333`), taken
from the unit's own w3u `uabi`. `SELL_RARITIES = ("rare","special","uncommon","loot")` (`episode.py:342`);
the common faucet is `recycle` (G5o `:13251`).

## D. Observation and mask

### D1. `env.observe()` (`env.py:490-634`)

A dict whose insertion order is observable. Keys: `round`, `gold`, `wood`, `deaths`, `berries`,
`story_stage`, `story_hp_frac`, `game_time`, `pending_casts`, `casting_uids`, `on_cooldown`, `army`
(rawcodes), `army_size`, `stock_supply`, `select_wisps`, `wood_stock`, `rare_left`, `chct_charges`,
`item_flags` (sorted), `nv`, `ifct_lv`, `line_count`, `fuses_this_round`, `fusions_total`,
`fusion_counters` (9 keys, insertion order `Uv,dp,Dp,tv,sv,Bp,fp,Hp,bp`, `env.py:203`),
`fusion_counter_contract`, `high_made`, `upgrades`, `graduated`, `lost`, `terminated`, `story_track`,
`armor_track`, `control_mode`, `in_combat_shop_purchases`, **`mask`** (`:550`), `trait_points`,
`held_wisps`, `wildcard_charges`, `isekai`, `isekai_contract`, `bx`, `pv`, `recycle_count`, `sold`,
`sell_contract`, `recycle_contract`, `quest_slots`, `rng_contract`, `quest_unpaid_rewards`, `qt`,
`quest_swap_used`, `quest_contract`, `kompu`, `exchange_contract`, `vv`, `top_tier`, `kc`, `techs`,
`unique_dig_stack`, `ao`, `helper_contract`, `paewang_contract`, `rare_reroll_charges`, `autonomy`,
`navigation_catalog`, `navigation`, `units`, `spatial`, `ct`, `la`; in event mode also `next_event` and
`combat_supported_actions`. `units` entries are
`{id, raw, ability_levels, abilities(sorted), position, speed}`.
The `*_contract` keys are documentation strings; they are part of the dict/JSON but carry no state.

### D2. The feature vector

`linear_policy.feature_vector(obs, action)` (`:427`) returns `f64[][]` of
**`len(FEATURE_SCHEMA) = 1016`** (`FEATURE_SCHEMA_V27` 1015 + 1 hidden entry; measured by import).
Prefix order: `STATE_SCALARS` (10, each `float(obs[name])/scale`: `round/50`, `gold/1000`, `wood/20`,
`deaths/20`, `army_size/50`, `stock_supply/2`, `select_wisps/10`, `wood_stock/5`, `rare_left/1`,
`line_count/20`, `:158-169`), `STATE_RAW`, four state flags, upgrade one-hots, unit one-hots, action-kind
one-hots, hidden/research one-hots, four action cost/growth scalars, eight ingredient scalars,
need/have one-hots, four power scalars, then the append-only blocks V2…V28 (`:399-419`). Deprecated slots
(V19/V20) are **kept with value 0**. Never renumber: the weights are positional.
Pinned? Partially — the schema list is asserted in policy/serialisation tests; the 1,016 width is measured
here, and the pinning test is **UNKNOWN** (see H).

### D3. The mask (`env.mask()`, `env.py:655-937`)

`dict[str, str]` with values `allowed|unavailable|cooldown|casting`; copied into the observation
(`env.py:493-550`). Illegality is per handler (gold, wood, stock, charges, carried ability, phase), cited
next to each gate. Families: the fixed keys listed in C, plus per-unit keys
(`move:<uid>:<t>`, `stop:<uid>`, `sell:<rarity>:<uid>`, `recycle:<uid>`, `reroll:<uid>`, `wildcard:<uid>`,
`trait:<spell>@<uid>`, `warehouse:store/take:<uid>`, `select_wisp:<raw>`, `exchange:<ab>`), plus
**`wildcard_board:<raw>` × 32** (`env.py:909`) whenever `wildcard_charges > 0` — one per
`wildcard_board.BOARD` raw in index order, `h010` absent (no A0BA, not the h01C/h015 exception; list at
`wildcard_board.py:18-26`), plus `berry_shop:skin:<raw>:<id>` per army raw × 7 skins and
`berry_shop:title:<id>` for 39/40/42. `mask` insertion order is observable (A3 trap 4).

### D4. Float/integer hazards

* `mto_value` uses **float** `oi/0x7FFFFFFF*(|hi-lo|+1)` then truncation; integer math differs at boundaries.
* `armor_mult` (`episode.py:465-466`): `1 - 0.06a/(1+0.06a)` for `a>=0`, else `2 - 0.94**(-a)`; `f64`.
* `damage_scale` (`combat.py:54-55`): `0.79 + 0.01*level`.
* epsilon comparisons: cap `t + 1e-9 >= cap_t` (`episode.py:2173`) and cooldown `t > now + 1e-9`
  (`observe().on_cooldown`). Keep the epsilons.
* `modulo_integer` is truncating, not flooring.
* `unit_count_limit` / `cap_for` are integer comparisons; keep them integer.

## E. Resource and damage math

Income (`env._apply_income`, `env.py:2250-2276`): `+2` wisps for `1 < r <= 50` (T0o `:28058`) and for
`r > 50` (L0o `:18885`); held-track keeps them in hand; otherwise per wisp `_mto(1,100) > 33` → `+1 wood`
else `+75*r gold` (lcF `:58916`), or a Zyt unit (`_wisp_pick` = `randint(0,8)`).

Lane combat (`RoundCombat._tick`):
* damage `a.dmg + UP.bonus(raw, levels) + Σ rng.randint(1, a.sides)` over `a.dice` (`:2247`).
* data-skill transform `base = base*h.mult + h.bonus` when `rng.random() < h.chance`.
* hit `base * armor_mult(line_armor + Σ aura.armor) * (1+item_dmg) * damage_scale(a11s_level)`;
  `a.ready = t + a.cd/(1+item_as)`.
* multi-target: `_mt` extra targets within `_mrad` each take the same `hit`.
* skill proc: `rng.random() < sk.chance`; area via `proc_area_damage` (one LCG step per target),
  otherwise `proc_combat_damage`; secondary via `proc_amount`.
* death gold: `rng.randint(1,4) == 3` → `int(int(1 + 2*(r/5) + 3*(r/6) - r/10) * 2 * (1+line_gold_mult))`
  (`:2306`); boss reward table pays gold/wood and can set `have_r00h`/`search_unlocked`/`dig_stack`.
* cap: every 0.5 s `len(line) >= unit_count_limit(difficulty, r)` → `deaths -= 1`, loss at 0
  (`:2173`; map n0o `:29300-:29322`).
* story: `story_stats(stage, difficulty)`; `damage = base * armor_mult(story_arm)`; credit clamped to the
  stage max life, which drives the threshold/MVP reward table.

`env` resolves economy, legality, creation, quest/berry/warehouse state and the round boundary;
`episode` resolves everything inside a round (spawn, attacks, damage, deaths, in-round shops, story) and the
write-back of round scalars.

## F. Known deltas the Rust port must decide about

Authority: `rust/oracle/POST_SNAPSHOT_DELTA.md` (measured against the frozen golden) plus checks here.
Rule: **match the golden for byte parity first; then implement the live behaviour as a documented
post-parity change — except where the live behaviour is a map-fidelity repair, where Rust implements the
repair and the divergence is expected.**

| # | golden (frozen) | live tree | Rust |
|---|---|---|---|
| F1 | `env.py f82c62cea85d` | `79e6b1132b54` (and rising): `wildcard_board` import, 32 mask keys, dispatch, `spend_wildcard` board guard, reroll-death comment | post-parity (golden never issues it) |
| F2 | `episode.py 4ca36d454029` | `68aa053352f5`: `UA1R_MISSING`/`UA1B_MISSING` sentinels + `missing_weapon_fields()`, A25 note, A23 wording, `lCF` docstring cites | post-parity; sentinels return the same numbers as the old `or 0` |
| F3 | `navigation.py 06a688bfd87c` | `3273f48761c2`: `navi:UPo:2` `partial→full`, residual = Hv board | label projection only |
| F4 | `linear_policy.py 851f1bc97ee1` | `3aab1cbc00e4`: `wildcard_board:` legal, sort slot `(7, 1000+idx)`, counts as `wild` | post-parity |
| F5 | `game_clock.py 44d87c0db241` | `740d2edb6abc`: `cast_spec('wildcard_board:…') == ('A09C','wW',None,1)` | post-parity (shares A09C's 5.0 s cooldown) |
| F6 | `action_audit.py bdfb4d78c63d` | `d351ca98fff6`: `normalize` knows `wildcard_board:<raw>`; `wildcard` in `STEP38_CLOCK_FAMILIES`; `ADVANCE_ENGINE_EXTERNAL`; `wildcard`/`advance` `partial→engine-approx` | label set only |
| F7 | `fusion.py` frozen pre-fix | `_REQ` accepts `\$?[0-9a-fA-F]+`, `_jass_int` decodes (`fusion.py:28-33`) | **map-fidelity repair**: 25 hex `fj` rows (`$1388`×9, `$2710`×15, `$7530`×1; 1,574 rows = 1,549 decimal + 25 hex) were dropped whole, making 25 recipes free. Implement the repair; layer1/2/3 unaffected (they do not project recipe costs) |
| F8 | `PASS_CHECKS={"KING","UBAN"}` (`usable()=228`) | `PASS_CHECKS` also `PICK` (`usable()=234`, `ep.recipes()` 226→232) | post-parity **if** layer1 does not project `usable()`; **UNKNOWN** — see H |
| F9 | `hpea` absent from the parsed unit table, pinned `tests/test_trait_handlers.py:124` | same | keep absent; the `\x00\x00\x00\x00` keying path is **UNKNOWN** (see H) |
| F10 | `wildcard` residual = ISF-only board | board modelled, `engine-approx` with a clock residual | implement the board; emit the new labels |
| F11 | `fixtures/round_*_groundtruth.json` recorded `episode_module_sha256 4ca36d45…` | regenerated against `060136de…`; **all 7 + 13 case values byte-identical**, only provenance changed | no behavioural delta; Rust does not consume these fixtures |

## G. Census as a Rust checklist (EASY/off, 15 families)

Measured: `family_gaps_for(EASY,'off')` = 15, identical at GOD and NIGHTMARE; isekai adds exactly four
(`buy_h0aw`, `fuse`, `navi:PPo:1`, `navi:PPo:2`) → 19.

| family | missing rule | citation | closed by gathered evidence? |
|---|---|---|---|
| `berry_shop` | title shop (account/clear gates), 포네그리프/원피스/clear earns, save-code berries | aDo `:35332`; `:6074`, `:62565`, `:56384`, `:51359` | no |
| `fuse_recipe` | QI quest grants, UBAN 변질모드 ban draw | QI `:83017`, `xWo :77014`; `pit :64593` | no |
| `hidden` | uncited legacy track, spatial pathing to remote rects, destructable HP exactness | `:7694` region | no |
| `move_stop` | engine pathing (navmesh/collision), attack/patrol/smart as actions | order IDs in `ordr/orders.py` | no |
| `navi:CPo:1` | 도움소 skill casts + mana — missing **actions**, not data | `:36423`; `h08A uman/amnr` absent from w3u | no — explicitly not a data problem |
| `navi:CPo:2` | A0J2 alchemy cast action | `:63174-:63244` | no |
| `navi:CPo:3` | unique-dig use action, `h05X` A0F8 | `:30898-:30931`; `:83311-:83321` | no |
| `navi:PPo:3` | I009 inventory surface (base `soul` item) | `:5615-:5645`; ItemData row Y166 | **yes** — `soul` published (ItemData.slk Y166: `C;X5;K"Miscellaneous"`, `C;X11;K"-"`, `C;X21;K1`, `C;X26;K75`), `h08A` mana in w3u (`umpm=10000`, `umpr=0.3`; UnitMetaData `umpm→manaN`, `umpr→regenMana`); staged `patch_data_absent` takes EASY to 14 |
| `navi:UPo:1` | hero test (upro proxy), compat auto-fuse | `:5731` region | provisional (CASC `heroAbilList` evidence) |
| `navi:gPo:1` | h0C8 effects (A0II rider, A0QF, A0VI/A0OV base SLK), A0II lv2, hero test | `:21444-:21467` | provisional |
| `navi:gPo:2` | same + bounty p0o roll (h075, Zp pity) + hero test | `:63841-:63865` | provisional |
| `navi:gPo:3` | same + A0IW/A0VQ stats + yW/OcF hD + sPo proc + hero test | `:69669-:69695` | provisional |
| `open_evolution` | per-lane state only: `UQ[Vdt]`/`JQ[Vdt]`/`CQ[Vdt]` with `Vdt = A9A1 level - 1`; the single-player model keeps one global counter for lane 0 and does not model lanes 1-3, and the A9A1 tag defaults to 1 | `:22059-:22080`, `ddt :49370-:49405`, `adt :35827`, `:8592/:36720/:58298` | no — the rule is now **wired** (lane E's patch landed at 11:30:40); only per-lane state stays open |
| `trait` | A0TE `hio :6324-:6338` (`Mto(1,$64)<=2`), `cSo :37952`/`hbt :53970` unit recreate with hero stat copy, `A11Y` body, `A04E` `Nv[p]=1`; plus the 34 `state_only` rows whose granted abilities are undecoded | `US.SUPPORTED_TRAITS`; w3a | no |
| `story_portal` | `A04Q` `Def1..Def8` class-specific semantics (engine metadata absent from the map), engine pathing (wpm 32×32 BFS), fusion output position when the caster position is unknown | `:34052`, `v6t :72546`; values in `ordr/portals.py` | no |

**1 of 15 closed** (`navi:PPo:3`), **4 provisional** (`navi:UPo:1`, `navi:gPo:1/2/3`), **10 open**.

## H. UNKNOWN (and what would settle each)

1. **Where `hpea` comes from.** It is absent from `ep._fields()` (pinned `tests/test_trait_handlers.py:124`)
   and appears in `ordr/` only as a base-SLK `castpt` row (`game_clock.py:31`, `:59`). The brief's
   "`\x00\x00\x00\x00` keying affects exactly one rawcode" is a parser-level claim not located here. Settle
   by reading `ordr/objects.read_unit_fields` and the w3u entry whose rawcode bytes are zero.
2. **Whether layer1 projects `usable()` / recipe cost** (F8). `grep -n "usable\|recipes\|PASS_CHECKS"
   rust/oracle/golden.py`.
3. **The test that pins `len(FEATURE_SCHEMA) == 1016`.** `grep -rn "FEATURE_SCHEMA" tests/`.
4. **`LUMBER_FROM` / `LUMBER_SCHEDULE_FROM` / `WISPS_TO_LUMBER` values.** Read the `episode`/`rules`
   constants near `episode.py:53-70`.
5. **`unit_data_skills()` list order** (an A3 draw-order input). Read `ordr/data_skills.py` and the w3a/w3u
   ordering it preserves.
6. **`pool()` / `legend_pool()` contents and order** (round-50 grant, story payouts). Read the `episode`
   tables; `rng.choice` order is their order.
7. **Whether compat consumes `yto_state` outside procs.** No reference exists in `episode.py` except the four
   proc calls (`:2273, :2281, :2283, :2287` old numbering; re-grep `yto_state`), so the answer is "only
   procs" — confirm against `combat.py`'s `rolled_factor` callers.
8. **Which exact lines the 11:30:40 concurrent edit touched** in `env.py`/`episode.py`/`action_audit.py`.
   The hashes in 0.1 pin what this file describes; a diff against `rust/oracle/frozen_sources/ordr/` would
   name every change. This contract cites constructs by name because of that edit.
