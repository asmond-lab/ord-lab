# The round loop rebuilt its own scratch every tick (2026-11-19)

`HOT_PATH_20261119.md` measured a decision and named the round loop as the next largest cost: "each
of its ~350 ticks re-parses `trait_effect_track`, rebuilds the walk's `scales`, `ds` and
`row_positions` `Vec`s, clones each army body's rawcode, and materialises `map.round_unit(r)` as a
`String` per hit and per proc row." This pass takes the first three of those (the per-tick
`Vec`s, the per-tick parse and the per-site `String`), leaves the army body's own rawcode alone (it
is cloned once per body per tick into a `BTreeMap` key that a later pass can borrow), and keeps every
value and every draw exactly where it was.

## What was measured

`round_loop_bench` (throwaway harness, kept out of the tree like `sim-opt-bench`): easy seeds
500-502 through `or_ordr_core::env::EpisodeEnv`, one fixed pseudo-random legal pick per decision,
12,000 decisions - 7,465 steps, **89 rounds, 33,150 ticks**. A step that moves `state.round` is the
step that runs `episode::advance`, so its time is the round loop's (a decision step is ~0.4% of
that) and its heap traffic is the loop's. Heap traffic comes from a counting `GlobalAlloc` in the
harness, not from a guess.

Same machine (2 vCPU), same base (`3a95aed`), release build, the two binaries run **interleaved**
(before, after, before, after, ... x6) so a noisy neighbour cannot land on one side only:

| per round | before | after |
|---|---|---|
| allocations | 76,603 | 73,864 (-3.6%) |
| heap bytes | 7,206.0 KB | 6,936.0 KB (-3.7%) |
| time (best of 6) | 9,756 us | 9,563 us (-2.0%) |
| time (mean of 6) | 9,926 us | 9,776 us (-1.5%) |
| per tick (best) | 26.2 us | 25.7 us (-2.0%) |

The whole 12,000-decision run: 1,071.0 ms -> 1,047.9 ms (best), -2.2%.

The 2,739 blocks a round no longer allocates are the loop's own scratch: 4 per tick (two `scales`
builds, `ds` and `row_positions`) is 1,488 at this round length, and the remaining ~1,250 are the
`mv[r]` `String`s the attack sites used to build per hit and per proc row.

## What changed

### 1. `mv[r]` is borrowed, not rebuilt (`map_data.rs`, `combat.rs`, `army_kit.rs`, `spell_bridge.rs`)

`MapData::round_unit` returned `Result<String, _>` and every attack site called it inside the tick:
`map.round_unit(r).unwrap_or_default()` per lane body per swing, per proc row, per phoenix volley, per
DoT tick, per world snapshot. It now returns `Result<&str, _>` - the row lives in the map table, and
`RoundCombat::map` is `&'static MapData`, so the borrow is good for the whole round. `RoundCombat`
keeps it as `lane_raw` (`self.lane_raw`), and the per-site `match row.boss_raw { Some(boss) =>
boss.clone(), None => ... }` became `row.boss_raw.as_deref().unwrap_or(lane_raw)`. Where a mutation of
the state would have outlived the borrow (`army_ability_channel`, `note_hit`, the `A04M` write in the
A11Y blast), the map read is priced into a local first - same number, same order.

### 2. The walk's buffers are round scratch (`combat.rs`)

`scales`, `ds` and `row_positions` are `Vec` fields of `RoundCombat`, cleared and refilled in place
(`std::mem::take` in the lane phase, handed back at its end, since a dying row removes from both
`ds` and `row_positions`). The two `scales` builds (aura branch / buff branch) share one buffer; the
values, their order and their read are unchanged. One allocation per round instead of four per tick.

### 3. `trait_effect_track` is parsed at round start (`combat.rs`)

`FidelityConfig.trait_effect_track` is a fidelity field, not a per-tick input: `RoundCombat::new`
parses it once into `RoundCombat::trait_track` and `tick` reads the value. The oracle reads the same
string, so compatibility and the tooltip track behave exactly as before; nothing in the simulator
rewrites the field mid-round.

### 4. The warning, and the fixed-table audit (`spell/host.rs`, `combat.rs`)

`WorldHost::purge` never read its `spec` (`Purge` prices itself from `lv`/`w`), so the parameter is
`_spec` and `cargo check --workspace --locked` is clean.

Every direct index into a fixed table was walked on this base:

* `STAGES[…]` - `story::STAGES` has 14 rows and `story_stage: i64` reaches 14 (story cleared) and
  `-1` (no live stage). Every read is guarded: `run_spell_dots`'s stage arm, `run_phoenix_fires`'s,
  `spell_apply`'s, the world snapshot's and the army kit's all test
  `(0..14).contains(&state.story_stage)` first, and the tick's army loop was the one gap: PR #86
  (`story_phase_open`) closed both of its `story_stage >= 0` / `story_stage < 14` reads to
  `(0..14).contains(..)`. Nothing else was missing.
* `EVOLUTION_TABLE`, `PO`, `UV` are indexed by a draw whose own range is the table's length, and the
  `jass_vm` tables are indexed by ids the loader minted. No unguarded read was found.

## Left for a later pass

The remaining ~74,000 blocks a round are not the walk: each attacker's `hits`/`auto_hits`
`BTreeMap::new()` per attack, `raw.clone()` per body per tick (into `self.ub`'s key and the `type`
lookups), `indices` per attack and the `combat_log`/`lane` maps. They are a per-attack rewrite, not a
per-tick one, and each carries a borrow the loop's own mutation makes awkward; they belong together
in one pass with a trained policy's rounds on the wire, the way this one belonged with the decision
harness that named it.

## Verification

Rebased on `main` at `3a95aed` (#86, #87, #88), local (hosted CI is payment-blocked):

* `cargo test --release -p or-ordr-core --lib` - 467 passed
* `cargo test --release -p or-ordr-core --test scenarios` - 305 passed
* `cargo test -p or-ordr-learn` - lib 184, `bc_ability_corpus`/`bc_unit_orders_corpus` 1 each,
  `bc_contract` 11, `eval_contract` 26, `learning_contract` 14 (1 ignored), `story_observation` 3
* `cargo test --release -p or-ordr-cli` - 13 passed
* `cargo check --workspace --locked` - clean, no warnings

Every change is value-preserving by construction (the same row, the same string, the same
arithmetic, the same order) and the suite - including the golden episode replay and the frozen
scenarios - agrees.
