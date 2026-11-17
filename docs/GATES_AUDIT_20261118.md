# The three training gates, item by item (2026-11-18)

`audit.rs` refuses training and evaluation while any action family is not `Full`. At the latest
`main` (`64269bd`, replay-probe #58 on top of the spell layer's CP55 #57) the refusing set is still
three families - `advance`, `story_portal`, `trait` - and `EXPECTED_OFF_GAPS` pins exactly those.
This document reads every item those three entries carry, one by one, and sorts each into one of
three piles:

* **A - a real divergence** the port still has, in code the port owns;
* **B - stale bookkeeping**: the code already does the thing, and the entry was written before it did;
* **C - legitimately outside the port**: engine runtime no registered source states, or object data
  the map and this checkout do not carry.

Nothing here is a gate change. The three families stay `Partial` because each keeps at least one
**A** or **C** item, and the census stays 65 / 38 Full / 6 Partial / 19 EngineApprox / 2 Alias.

## 0. What was measured first

| check | result |
|---|---|
| `family_gaps_for(Easy, Mode::Off)` | `["advance", "story_portal", "trait"]` (unchanged) |
| `spell::SAMPLED_CLEAN` length (the 272-handler pin) | 272, and re-measured slice by slice at this commit: every one of the 272 reaches 400 of 400 clean, no rollback, no runtime error, same order |
| `advance`'s old `uacq` numbers, re-measured from the table | 1,408 `w3u` rows: 853 weaponless, 318 `uacq == ua1r`, 134 `uacq > ua1r`, 103 `uacq < ua1r` (`episode::tests::the_acquire_and_attack_ranges_split_the_unit_table`) |
| `war3map.w3b` for the three destructables | `B004`, `B005`, `B008` carry `bhps` and no `bdty`: the object file writes no defence type for any of them |

## 1. `advance` - three items, one of them the same sentence twice

`advance` shipped three residual strings. Items 1 and 2 were **the same `uacq` sentence** in two
wordings, and item 0 was a 7,946-character diary whose own tail says the walk "is not modelled
because the lane model has no per-attacker position to walk from".

| # | item (short) | pile | what the code says |
|---|---|---|---|
| 0a | the four XP paths (`QhF`, `Mgo`, `Teo`, `Cqt`) | **B** | closed by checkpoint 50; the item records the closure itself |
| 0b | hero attributes, levels, pools, the group rule | **B** | closed by checkpoints 11, 14-C, 18 |
| 0c | the 72 `SKILL_ROWS` proc rows carry no `ATTACK_TYPE_*` | **C** | object data: the damage is an expression at most sites and literals disagree between call sites, so the 1.0 factor is the only honest reading |
| 0d | a destructable target's defence type (`B004`/`B005`/`B008`) | **C**, and its premise was wrong | the item said the type "lives in `war3map.w3b`"; measured: `war3map.w3b` writes no `bdty` for any of the three. The base row is `Units/DestructableData.slk`, which this tree does not ship |
| 0e | "the walk is not modelled because the lane model has no per-attacker position" | **B** (claim) + **A** (the work it named) | `Attacker::position` exists and the round already keeps `bpos` for the boss chase, so the premise had gone stale. The work itself was real: **implemented** (below) |
| 1 | `uacq` acquisition + walk | **A**, now modelled | same as 0e |
| 2 | `uacq`/`ua1r` the other way round ("a cap inside the acquisition radius") | **A**, now modelled | same as 0e |

### 1.1 What was implemented: `lane_acquire`

`episode::combat::lane_acquire` is the engine's own exchange, in one function:

1. the candidate is the **nearest** line row (the port's choice among candidates, see §1.2);
2. it must be inside the unit's **`uacq`** - its own `w3u` row, else its parent's weapon row
   (`MapData::spell_acquire_range`), else its `ua1r`;
3. inside `ua1r` it swings now; between `ua1r` and `uacq` it **walks** toward the row at `umvs`
   (`speed * dt` a tick, stopping `ua1r` short) and swings on the tick the walk arrives.

`compat` keeps the oracle's reading exactly: the acquisition radius is `ua1r`, the origin is `LC`,
and no walk is ever charged, so the frozen golden replay is bit-identical. The autonomous profile
reads `uacq` and walks. A body whose `ua1r` is 0 never engages (that is what `rng == 0` meant before
this batch, and what the story fixtures rely on).

Pinned by `episode::tests::the_lane_acquire_step_walks_a_row_between_the_two_ranges` (the six cases:
in range, walk, arrive, out of acquisition, narrower acquisition, immobile, nearest-not-first) and
`episode::tests::the_acquire_and_attack_ranges_split_the_unit_table` (the map's own split).

### 1.2 What `advance` still stands on

Two items, both now precise:

* **C** - the two map-data absences of §1 (0c, 0d);
* **C** - the engine's own target choice and path inside the new step: the port takes the nearest
  row, and walks it in a straight line; the engine's finder (`engine-external:auto-acquire`, a
  reimplementation) is applied by the port only to a script dummy, and the engine's search,
  collision, crowding, repath and retarget cadence are its own runtime (the residual `move_stop`
  registers as `engine-external:w3x-format-wpm`).

## 2. `story_portal` - four items, three of them one sentence

The entry carried four strings: the pathfinding item **three times verbatim**, and a `Def5` item
whose own first clause is "CLOSED as a map-data gap by checkpoint 51".

| # | item (short) | pile | what the code says |
|---|---|---|---|
| 0, 1, 3 | engine pathfinding detail for story travel | **C**, now one item | `story::story_route_walk_on` charges the `war3map.wpm` corridor (2,922.3465 units against the oracle's 2,766.5160 chord), and the search under `crate::pathing` is the metric optimum (checkpoint 51). Engine search/collision/repath is the same registered residual `move_stop` carries |
| 2 | `Def5` spell damage at the stage | **B** (the label) + **A** (its tail) | closed by checkpoint 51: `Aliq` liquid fire and `Aspo` slow poison are the map's own spell sources at the stage. The tail the item still carried - nine army-carried actives and `Apxf`/`AIfb`/`Atdg` - was never counted as a gap because it sat inside a CLOSED label. It is now its own item |

### 2.1 What `story_portal` still stands on

* **C** - the pathfinding residual above (one item instead of three);
* **A** - the army's unissued casts: nine actives need an order the episode never issues and three
  more need a geometry or a per-body tick the episode does not hold for an army body. This is a
  real missing stage hit, not a detail: it is the only reason the family is not `EngineApprox` on
  the pathfinding evidence every other travel family already uses.

The family therefore still blocks, and this document does not claim otherwise. Closing it needs an
action space for per-unit casts (or a registered statement that these rows are never auto-cast).

## 3. `trait` - one 26,532-character item, of which three walls were already answered

The `trait` entry was a checkpoint diary from 44 to 55. Its own text ends with the sentence "the
`trait`/`advance` families' own spell-layer list is empty and the sample is 272 of 272", and it
still named as open three things the code had already answered:

| claim inside the old item | pile | what the code says |
|---|---|---|
| the spell layer keeps handlers unported / the sample short | **B** | `SAMPLED_CLEAN` is 272 of 272 over 400 dispatches, re-measured at this commit |
| "`SetUnitX` of a lane row ... a one-number track cannot hold an off-track write" | **B** | checkpoint 52 predicts it: `Caps::lane_position` + `EpisodeState::lane_point` (the offset is carried and every distance read shares it) |
| "`KillUnit` of an army body" / "`dreadlordinferno` out of range" | **B** | checkpoints 49/50: `Caps::army_kill`, `Caps::inferno_approach` |
| the engine's group order inside `GroupEnumUnitsInRangeOfLoc` | **C** | no registered source states it; the port takes world order and says so |
| a blast's HP change landing at the next combat tick | **C** | a `<= dt` granularity the port records rather than invents |
| `targs1` "the column its weapon rows do not carry" | **A**, now modelled | see §3.1 |
| "an army body has no hit points in this port" (`dropped_army_hits`) | **A**, now modelled for non-hero bodies | see §3.2 |
| the map-data tables are not gated by `Caps` | not a gap | a design note about how the layer is configured, dropped from the list |

### 3.1 `targs1`: the weapon's own target list

The engine asks the attack what it may hit (`unit.canBeTargetedBy(..., attack.getTargetsAllowed())`)
before it acquires. The list is `UnitWeapons.slk`'s `targs1`, which the object editor does not let a
`war3map.w3u` row override - so it is the base row of the type's parent, and only the sixteen base
rows matter. `unit::BASE_WEAPON_TARGETS` now states all sixteen, read from the same public mirror
`theQuazz/wc3-devkit@d1d0ba87 tools/widgetizer/Input/UnitWeapons.slk` that `BASE_ATTACK_TYPE_ROWS`
was already cross-checked against (the six armed rows' cells are transcribed in
`docs/engine-external-evidence.md` `engine-external:weapon-targets`):

| parent | `targs1` |
|---|---|
| `hrif`, `nfgo`, `otbk` | ground, structure, debris, **air**, item, ward |
| `Hvwd` | the same plus **wall** |
| `hfoo`, `hpea`, `ogru` | ground, structure, debris, item, ward (**no air**) |
| `ewsp`, `hbla`, `hhou`, `hvlt`, `ncp2`, `ndog`, `nfro`, `nrac`, `ushd` | `_` (weaponless; no restriction to apply) |

`ArmedDummy` carries the list and `WorldHost::weapon_allows` applies the same `targets_allow`
predicate the script's casts use, on both paths of the engine's acquisition (the explicit
`goalentity`, which the engine keeps "while legal", and the search). A type whose parent is outside
the sixteen has no stated list and is not admitted as an armed dummy at all, so no swing is ever
aimed by a list the port does not hold. Pinned by
`spell::tests::an_armed_dummy_acquires_only_the_bodies_its_weapon_lists` (a `wall` body is refused
by an `hrif` child's weapon and the next body is taken) and
`unit::tests::the_base_weapon_targets_are_the_mirrors_targs1_cells`.

Recorded limitation: the mirror is the stock SLK, while `BASE_WEAPON_ROWS`' numbers were read from
CASC 3.0.1.24371 with `_Balance/Custom_V0`/`V1` merged over the base. A layer override of `targs1`
would not be seen; no registered source states one.

### 3.2 `dropped_army_hits`: a non-hero army body has a pool

`WorldHost::damage` used to count a script hit on `Body::Army` and drop it, because the port gave an
army body no hit points. The pool is map data - the type's `uhpm` through `MapData::spell_life`,
which is also the row `spell_life_now` reads - so:

* the presentation reports it (`spell_bridge` presents `uhpm` when nothing has written the body's
  life), `life_known` is true, and the host emits `Effect::Damage` instead of counting;
* the episode reduces the pool with the one damage rule every hit shares (`spell_damage`: the
  attack-type x defence-type row, then armour for `DAMAGE_TYPE_NORMAL`) and drops the unit at 0
  through the same `army_dead`/`reap_army_dead` route `KillUnit` takes.

Pinned by `episode::tests::a_script_hit_on_an_army_body_lands_on_its_pool_and_kills_at_zero`.

Two consequences are recorded rather than smoothed over:

* a **hero** army body's pool is the hero model's (level HP plus `war3mapMisc.txt` bonuses), which
  the port keeps nowhere, so a hit on one is still counted as dropped - that is the remaining item;
* an army body's **armour** is a number the port prices nowhere (no lane row deals it damage), so a
  normal-damage hit takes the map's `DefenseArmor` at armour 0, a multiplier of 1.0.

The 600-tick handler run shows the change where it lands: `h05A`'s machine (`put` :65055) builds
`h076`s and orders them at the row, and `h076`'s handler `fvo` (:52177) blasts
`UnitDamagePointLoc(Hvo,0.,500.,qvo,100000.,...)` around the body it struck - a point damage with no
ally filter, so the sample's own army body, 176 units away, takes 100,000 and dies. `h05A` therefore
leaves `with_timers` in `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick`,
with the reason written into the pin. The map's own friendly fire is what the port now models; the
alternative was to keep dropping it.

### 3.3 What `trait` still stands on

Four items, each one thing:

1. **C** - engine runtime the priced rows leave: the blizzard's shard-fall delay, the rockets'
   scatter and launch frames, the engine's group order inside a wave, the chain's 0.25 s jump
   spacing and the acid's ticks landing with the cast, `silence`'s flag bits beyond 0 and 8;
2. **C** (with a port-side cause) - a lane row keeps no attack cadence and no pool, so the friendly
   `AOae` rows are priced on the carrier and on an army body only;
3. **C** - the two regeneration rows' shape follows the vendored field names while the map's tooltip
   reads `Uau2` as a flat +2; no registered source settles it;
4. **A** - a hero army body's pool (§3.2), which is the last piece of `dropped_army_hits`.

## 4. What this batch changed, and what it did not

Implemented: `lane_acquire` (the `uacq` step and the walk, autonomous only),
`unit::BASE_WEAPON_TARGETS` + `ArmedDummy::targets` + `WorldHost::weapon_allows` (the weapon's own
`targs1`), and the non-hero army pool (`dropped_army_hits`).

Re-read and rewritten: the three families' `remaining` lists (11 items -> 8, no duplicate sentences,
no CLOSED label carried as a gap), their `reason` entries (each gets the checkpoint-56 paragraph),
and `EXPECTED_OFF_GAPS`' comment.

Not changed: the gate's verdict. All three families keep at least one **A** or **C** item, the
refusing set is still `["advance", "story_portal", "trait"]`, and no evidence was invented to move
one of them to `EngineApprox`. Closing `story_portal` now needs the army's unissued casts; closing
`trait` needs a hero pool and the engine-side timings; closing `advance` needs object data (the 72
attack types, `DestructableData.slk`) or the engine's own finder.
