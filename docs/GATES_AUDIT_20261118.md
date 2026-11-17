# The three training gates, item by item (2026-11-18)

`audit.rs` refuses training and evaluation while any action family is not `Full`. When this audit was
written (at `64269bd`, replay-probe #58 on top of the spell layer's CP55 #57) the refusing set was
three families - `advance`, `story_portal`, `trait` - and `EXPECTED_OFF_GAPS` pinned exactly those.
**Checkpoint 57 (2026-11-18) closed `story_portal`'s second item and promoted that family to
`EngineApprox` (§2.4). Checkpoint 58 (2026-11-18) did the same for `trait` (§3.4), so the refusing
set was then one family - `advance` - and the census 65 / 38 Full / 4 Partial / 21 EngineApprox / 2
Alias. Checkpoint 59 (2026-11-18) closed `advance` itself (§5): `EXPECTED_OFF_GAPS` is empty, the Off
gate admits all six difficulties, and the census is 65 / 38 Full / 3 Partial / 22 EngineApprox / 2
Alias. §2 and §3 as written below are the checkpoint-56/57 readings that produced the items; each
subsection's own checkpoint-58 record says where its item went.**
This document reads every item those three entries carry, one by one, and sorts each into one of
three piles:

* **A - a real divergence** the port still has, in code the port owns;
* **B - stale bookkeeping**: the code already does the thing, and the entry was written before it did;
* **C - legitimately outside the port**: engine runtime no registered source states, or object data
  the map and this checkout do not carry.

At checkpoint 56 nothing here was a gate change: the three families stayed `Partial` because each
kept at least one **A** or **C** item, and the census stayed 65 / 38 Full / 6 Partial / 19
EngineApprox / 2 Alias. Checkpoint 57 then closed `story_portal`'s **A** item and moved that family
(§2.4).

## 0. What was measured first

| check | result |
|---|---|
| `family_gaps_for(Easy, Mode::Off)` | `["advance", "story_portal", "trait"]` at checkpoint 56; `["advance", "trait"]` after 57; `["advance"]` after 58 |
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

### 1.3 Checkpoint 58: two measurements this family gained (not `trait`'s)

While the `trait` item that said "a lane row's own cadence and pool are numbers this port does not
keep" was re-read, two things about the lane model were measured that belong to **this** family:

* **the row's own regeneration is never charged.** Four of the 68 raws the lane spawns carry their
  own nonzero `uhpr` and they are the bosses - `o001` 50,000/s (12,297,000 life), `o026` 45,000/s
  (13,582,115), `o02B` 50,000/s (13,595,000) and `o02C` 50,000/s (12,750,000)
  (`tests/diagnostic/diag_lane_row_terms.rs`). The lane model has no regeneration term at all: a
  row's `hp` only falls (`episode/combat.rs` `row.hp -= amount`, `env/events.rs`), so a boss that
  survives a tick heals nothing in this port. That is a real divergence in a lane number and it is
  `advance`'s, not `trait`'s - no aura the map admits reaches a lane row (§3.4).
* **the pool membership behind the Step43 argument is now measured exactly.** "all 97 player-pool
  units carry `Avul` with `uhpm=10`" reads, at this checkout, as **all 173** distinct members of the
  14 pools the tree reads carrying `Avul` (so no row's attack can damage any of them - the argument
  holds), of which **8** carry a `uhpm` other than 10 (`h02D` 25, `h02P` 35, `h02T` 25, `h02U` 40,
  `h037` 120, `h03B` 115, `h03S` 35, `h09Z` 30). The count and the hp value are not the argument's
  load-bearing parts (`Avul` is), but the record now says what the table says.

## 2. `story_portal` - four items, three of them one sentence

The entry carried four strings: the pathfinding item **three times verbatim**, and a `Def5` item
whose own first clause is "CLOSED as a map-data gap by checkpoint 51".

| # | item (short) | pile | what the code says |
|---|---|---|---|
| 0, 1, 3 | engine pathfinding detail for story travel | **C**, now one item | `story::story_route_walk_on` charges the `war3map.wpm` corridor (2,922.3465 units against the oracle's 2,766.5160 chord), and the search under `crate::pathing` is the metric optimum (checkpoint 51). Engine search/collision/repath is the same registered residual `move_stop` carries |
| 2 | `Def5` spell damage at the stage | **B** (the label) + **A** (its tail) | closed by checkpoint 51: `Aliq` liquid fire and `Aspo` slow poison are the map's own spell sources at the stage. The tail the item still carried - nine army-carried actives and `Apxf`/`AIfb`/`Atdg` - was never counted as a gap because it sat inside a CLOSED label. It is now its own item |

### 2.1 What `story_portal` stood on at checkpoint 56

* **C** - the pathfinding residual above (one item instead of three);
* **A** - the army's unissued casts: nine actives need an order the episode never issues and three
  more need a geometry or a per-body tick the episode does not hold for an army body. This was a
  real missing stage hit, not a detail: it was the only reason the family was not `EngineApprox` on
  the pathfinding evidence every other travel family already uses.

Closing it needed an action space for per-unit casts (or a registered statement that these rows are
never auto-cast). Checkpoint 57 took the first road: §2.4.

### 2.4 Checkpoint 57 (2026-11-18): the item, measured and closed

The item named twelve bases. Read against `war3map.w3u`/`w3a` and the script
(`tests/diagnostic/diag_army_active_carriers.rs`, pinned by
`episode::tests::the_army_active_rows_are_the_ones_the_map_defines`), **twenty-four army-shaped rows
carry one of them and only six carry a number**:

| row | base | number | how it fires |
|---|---|---|---|
| `h01G` `A0EQ` | `AHtb` | `Htb1` 10,000 | an order (`acdn` 25, `amcs` 0, `aran` 750) |
| `h017` `A0EA` | `Apxf` | `pxf1` 150 | by itself every 0.2 s in the base's `Area1` 600 |
| `h043` `A0GZ`/`A0H0` | `Apxf` | `pxf1` 132,500 | by itself every 2.13 s in `aare` 755 |
| `h02D` `A03T` | `AIfb` | `Idam` 2,500 | rides the swing, splash in `aare` 225 |
| `h03P` `A0BQ` | `Atdg` | `Tdg1` 20,000 | a 1 s building-only pulse in `aare` 900 |
| `h04J` `A0WJ` | `Atdg` | `Tdg1` 100,000 | the same, in `aare` 750 |

The other eighteen rows write **0** in their own damage field (`AEfk` `Efk1` x4, `AHtc` `Htc1` x4,
`AOws` `Wrs1` x3, `ACfb` `Htb1` x4, `Afod` `Nfd1` x1), so a cast of one answers true and changes no
number - the reading the zero-damage `AHbz` row already takes. Four of those carriers (`h0CN`,
`h0A8`, `h0BR`, `h06G`) sit on no pool, are no recipe's result and are named by no script site, so no
modelled action can own them either. Three of the nine bases (`ACbz`, `AOeq`, `ANcs`) have **zero**
army carriers at all - they exist on script dummies only.

What was implemented (`or-ordr-core`, `autonomous` only):

* `episode::army_kit` - `ARMY_ACTIVE_ROWS` (nine bases, each with its damage field, damage type, order,
  and the base row's `Area1`/`Cool1`/`Rng1`/`Dur1`/`HeroDur1`/`targs1`), `ArmyKits::build` for the four
  self-firing/castable tables, and `RoundCombat::run_army_kit`;
* `cast:<uid>[:<ability>]` (`ActionKind::Cast`) - the player's press for an order-only active, served by
  the round on the engine's terms, with the row's `acdn` charged on the game clock;
* the **phoenix volley** from an army body (`engine-external:phoenix-fire`, base-then-row for `A0EA`'s
  missing `aare`/`acdn`);
* the **orb of fire**'s flat bonus on every swing and its splash (`engine-external:orb-of-fire`);
* the **tornado's** 1 s pulse (`engine-external:tornado-damage`, building-only).

Two hits that cannot land are pinned as impossible instead of dropped: the bolt's stun has no body it
can affect (a lane row deals no damage in this model and the stage cannot attack, `uaen` 0), and the
tornado needs a building while the episode holds none - the live stage (`nfgo`) is not one and neither
is any round unit or boss
(`episode::tests::the_tornado_pulse_lands_on_a_building_and_the_episode_holds_none`).

**Verdict.** The family is `EngineApprox` on two registered residuals: the engine's search over the
`war3map.wpm` grid (`engine-external:w3x-format-wpm`, the entry `move_stop` already carries) and an
ordered cast's own clock (`engine-external:army-cast-timeline`: the `acas` cast point and where `acdn`
starts). Nothing map-data-shaped is left: `EXPECTED_OFF_GAPS` is `["advance", "trait"]` and
`family_gaps_for(Easy, Mode::Off)` returns exactly that at all six difficulties.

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

### 3.3 What `trait` still stood on at checkpoint 56

Four items, each one thing. Checkpoint 58's record is §3.4; this list is kept as the reading that
produced it.

1. **C** - engine runtime the priced rows leave: the blizzard's shard-fall delay, the rockets'
   scatter and launch frames, the engine's group order inside a wave, the chain's 0.25 s jump
   spacing and the acid's ticks landing with the cast, `silence`'s flag bits beyond 0 and 8;
2. **C** (with a port-side cause) - a lane row keeps no attack cadence and no pool, so the friendly
   `AOae` rows are priced on the carrier and on an army body only;
3. **C** - the two regeneration rows' shape follows the vendored field names while the map's tooltip
   reads `Uau2` as a flat +2; no registered source settles it;
4. **A** - a hero army body's pool (§3.2), which is the last piece of `dropped_army_hits`.

### 3.4 Checkpoint 58 (2026-11-18): the four items, measured - one implemented, one dissolved, two registered

**Item 4 (the only A) - implemented.** The engine gives a hero a pool like any other body: its
type's `uhpm` plus `round(StrHitPointBonus * STR)`, and `StrRegenBonus * STR` on the rate
(`engine-external:warsmash-hero-attributes`, `CAbilityHero.recalculateAllStats`). Both halves are map
data the port already holds, so the item's premise ("the port keeps it nowhere") had gone stale in the
same way §1's `uacq` premise had:

| check | result |
|---|---|
| hero-shaped rows in `war3map.w3u` | **70**, every one with `hero_stats` and a type life row (`spell_life`), measured over the whole table (`episode::tests::every_hero_row_the_map_defines_carries_a_pool`) |
| the map's own STR constants | `StrHitPointBonus=0`, `StrRegenBonus=0`, `IntManaBonus=0` (`war3mapMisc.txt`), so a hero's pool and rate are the type row |

What was built (`or-ordr-core`, `autonomous` only):

* `MapData::spell_life_row` (the type row, without the hero guard), `MapData::spell_life_hero`
  (that row plus the hero model's STR terms at the body's current Strength) and
  `MapData::spell_life_start` (a `CreateUnit` body's own level-1 pool);
* `hero::HeroStats::max_life` / `life_regen` - `recalculateAllStats`' arithmetic, including its
  rounding, so a map that sets the constants is priced instead of refused;
* `EpisodeState::spell_life_init` / `spell_life_now` and the presentation carry the body's hero
  state, so `life_known` is true for a hero army body and a script hit lands on it
  (`Effect::Damage` -> `spell_damage` -> the pool, dropping the unit at 0 through `army_dead` /
  `reap_army_dead`, the route `KillUnit` takes).

* `RoundCombat::run_spell_dots` gains the army arm it used to refuse, so a blizzard wave that lands
  on an army body ticks its pool instead of being dropped (the map's damaging `A03N` has no target
  filter) - the same rule the one-hit arm takes.

Pinned by `episode::tests::a_script_hit_on_a_hero_army_body_lands_on_its_pool_and_kills_at_zero`
(the pool, the dealt amount, the death, and the body no longer being a damage site),
`episode::tests::every_hero_row_the_map_defines_carries_a_pool` (all 70 rows) and
`hero::tests::the_pool_adds_the_str_terms_and_this_map_keeps_the_type_row` (the arithmetic under the
map's constants and under the engine's stock ones) and
`episode::tests::a_wave_channel_lands_on_an_army_bodys_pool` (a tick channel on one).

**Item 2 - dissolved: its premise is a state the map does not produce.** The item said "a lane row
inside `aare` takes no speed term". An aura reaches the bodies its `atar` names, and the port admits
a row only when its `atar` matches the payload's side (`episode::parse::spell_dummy_auras`). Measured
over every admitted row: **58** friendly rows (`AOae` attack-speed, `AUau`/`AHab` regeneration,
`ACac` command) all name `friend`/`self` and **none** names an enemy, and the enemy rows (movement
slow, `AHad` armour) name `enemies` alone
(`episode::tests::the_admitted_aura_rows_name_only_the_bodies_the_port_prices`). A lane row is
`Player(6)` - an enemy of every carrier the episode places - so it is not a body any friendly row
names, and the enemy rows are already priced on the walk (`spell_aura_move`) and on
`lane_armor`. The item's second half was real but narrower than its words: a **script dummy**
standing inside a *neighbouring* carrier's area took no term. That is now priced - the swing step is
the weapon interval divided by `1 + the dummy's own rows + every friendly area covering it, its own
aura excepted` (`ScriptAttacker::self_attack_speed`,
`EpisodeState::spell_aura_attack_speed_but`) - because the engine applies an aura to every friendly
body its `atar` names, the carrier included. (What the old item also gestured at - four boss rows
carry an own regeneration rate the lane never charges - is `advance`'s item; §1.3.)

**Items 1 and 3 - registered, not closed, and that is the honest end of them.** Neither is a field:
each is the engine's own runtime, and `docs/engine-external-evidence.md` §checkpoint 58 registers a
source for each (the ScrewTheTrees observation for the blizzard's delay and the `silenceFlags` bits,
OpenWarcraft3's Tinker page and Warsmash's chain-lightning constant for the rockets and the chain,
Warsmash's `CWorldCollision.enumUnitsInRect` for the quadtree an area cast walks, and the CASC
`AbilityData.slk` rows for the two regeneration auras' shape). The port lands its waves on its own
clock, takes the bodies in the world's own order and follows the field name over the tooltip, and
each of those is now a sentence with a registered source behind it rather than a paragraph.

**Verdict.** `trait` is `EngineApprox`: no **A** item is left, and its three remaining sentences are
engine runtime with a registered source each. `EXPECTED_OFF_GAPS` is `["advance"]` and
`family_gaps_for(Easy, Mode::Off)` returns exactly that at all six difficulties. The census moves to
65 / 38 Full / 4 Partial / 21 EngineApprox / 2 Alias.

## 4. What these batches changed, and what they did not

Checkpoint 56 implemented: `lane_acquire` (the `uacq` step and the walk, autonomous only),
`unit::BASE_WEAPON_TARGETS` + `ArmedDummy::targets` + `WorldHost::weapon_allows` (the weapon's own
`targs1`), and the non-hero army pool (`dropped_army_hits`). Checkpoint 57 implemented the army's
own kit (`cast:<uid>`, the phoenix volley, the orb of fire, the tornado's pulse) and moved
`story_portal` to `EngineApprox`. Checkpoint 58 implemented the hero half of `dropped_army_hits`
(`MapData::spell_life_hero`, `hero::HeroStats::max_life`/`life_regen`, the episode's and the
presentation's pool reads), a script dummy's swing inside a neighbouring friendly attack-speed area
(`ScriptAttacker::self_attack_speed`, `EpisodeState::spell_aura_attack_speed_but`), and moved `trait`
to `EngineApprox`.

Re-read and rewritten: the three families' `remaining` lists (11 items -> 8, no duplicate sentences,
no CLOSED label carried as a gap), their `reason` entries (each gets the checkpoint-56 paragraph),
and `EXPECTED_OFF_GAPS`' comment.

Not changed at checkpoint 56: the gate's verdict. All three families kept at least one **A** or **C**
item, the refusing set stayed `["advance", "story_portal", "trait"]`, and no evidence was invented to
move one of them to `EngineApprox`. Checkpoint 57 closed `story_portal` (§2.4) - the army's casts
were the only **A** left in it. Checkpoint 58 closed `trait` (§3.4) - the hero pool was its only
**A**, and the other three items were measured into registered engine-runtime sentences. Closing
`advance` is a different road: object data (the 72 attack types, `DestructableData.slk`), the engine's
own finder, and now the lane model's own row regeneration (§1.3). Checkpoint 59 (§5) walked it: the
regeneration is charged, the 72 attack types read from their own call sites, the destructable item
dissolved, and one engine sentence is left.

## 5. Checkpoint 59 (2026-11-18): `advance` - two items implemented, one dissolved, one sentence left

`advance` stood on two items at checkpoint 58: a map-data item (the 72 `SKILL_ROWS` attack types and
the destructables' missing `bdty`) and the engine's own finder and path inside the new `lane_acquire`
step. Checkpoint 58 had also measured a third thing that belongs to this family - a lane row's own
regeneration rate, which the lane model never charged. Each ended in a different pile.

### 5.1 The lane model's missing regeneration - **A**, implemented

| check | result |
|---|---|
| the raws the lane spawns | 68 distinct, over 65 rounds x 6 difficulties (`tests/diagnostic/diag_lane_row_terms.rs`) |
| those with a nonzero own rate | **4**: the boss rounds' bodies `o001` (`hp[55]`, 50,000/s on 12,297,000), `o02C` (`hp[60]`, 50,000/s on 12,750,000), `o02B` (`hp[65]`, 50,000/s on 13,595,000), and round 61's **wave** body `o026` (`mv[61]` :13418, 45,000/s on 13,582,115, 35 of them a round) |
| what the code did | nothing: `row.hp` only ever fell (`episode/combat.rs`, `env/events.rs`), and `spell_life`'s rate was read only by the spell layer's aura term |

The field's own sentence is the rule: the World Editor reference says "Defines the number of hit
points the unit/building/hero will regenerate per second", and `uhrt` names the condition (the port
charges `always` and refuses `night`/`blight`, as `MapData::spell_life` already did). What was built
(`or-ordr-core`, `autonomous` only): `LaneRow::regen` carries the spawn's rate (`MapData::spell_life`
at the round spawn, and `buy_mission` reads the same row for a 미션 boss), `RoundCombat::tick` credits
`regen * dt` once a tick capped at the spawn pool. The map's line upgrades add a hit-point percentage
(`rhpo`), which scales the pool and not the rate. `compat` keeps 0 on every row, so the frozen golden
replay is bit-identical. Pinned by
`episode::tests::a_lane_row_regenerates_at_its_own_rate_on_the_round_tick` (the four rows, one tick's
credit, the cap) and `episode::tests::the_compat_profile_charges_no_lane_regeneration`.

### 5.2 The 72 `SKILL_ROWS` attack types - **A**, implemented

The item said the rows "carry only their `DAMAGE_TYPE_*` and no `ATTACK_TYPE_*`, because the damage
is often an expression and where a literal does match several call sites disagree on the type". The
first half is what the extractor did (`ordr/skills_extract.py`, git `7900ee7`: it read argument 2 for
the amount and argument 6 for the damage type, and argument 5 - the attack type - only for its
legacy `spell` flag); the second half is measured wrong. The two arguments sit next to each other at
every site (`aVo` :4479, `IHo` :5325), and an expression amount does not hide its attack type, which
is a literal on the same line. Re-read across all 72 rows:

| type | rows | which |
|---|---|---|
| `ATTACK_TYPE_NORMAL` (the object editor's `spells` column) | **61** | every row not listed below |
| `ATTACK_TYPE_CHAOS` | **10** | `H09D`, `H0BL`, `H0BO`, `h028`, `h031`, `h03M`, `h04A`, `h05C`, `h05W`, `h06X` |
| `ATTACK_TYPE_SIEGE` | **1** | `h02K`'s primary (the 23 AoE action damages add 20 `spells`, 4 `chaos` and 1 `siege`) |

Where several sites pay the same amount they agree on the type; the four rows whose number is the
map author's tooltip (`H090`, `H096`, `H09H`, `H0B4`) and the four that are the trait table's
tooltip rows (`h04A`, `h04G`, `h04Q`, `h0CJ`) are cited at the site that pays the same effect, tied
by the row's own amount, radius and chance. `h01Y`'s primary is the stored roll
`I2R(LoadInteger(RR,0,as*$1f4+2))` at `qZo` :66042 (no literal of its amount exists anywhere);
`h0CK` pays 177777 `ATTACK_TYPE_NORMAL` at `Vqt` :31648 with its 2.5 %-of-life boss extra in
`ATTACK_TYPE_CHAOS` at :31656. `h05C`'s row is the hand-written `SCRIPT_PROCS` entry, whose own note
names both sites: 850,000 CHAOS at :76936 and the flat 250,000 NORMAL at :76935.

What was built: `ProcRow::attack` / `secondary_attack` / `flat_attack` hold each row's constant and
`SKILL_ATTACK_CITES` holds the line that pays it with which slot; `MapData::type_multiplier_kind`
turns the constant into the map's attack x defence column for **each body the proc lands on** (a
lane's AoE proc reads one factor per row), and `proc_combat_damage_typed`/`proc_amount_typed` apply
it. `compat` keeps 1.0, so its arithmetic is the frozen one. The constant is a **JASS** attack type,
so `ATTACK_TYPE_NORMAL` is the `spells` column and `ATTACK_TYPE_MELEE` is the object editor's
`normal` (`AttackKind::from_jass`, `engine-external:ability-damage-type`); the A0II rider's site
(`CPF` :8190, also `ATTACK_TYPE_NORMAL`) used to take the melee row and now reads `spells`, which is
the same correction this audit applied to all 72 rows. Pinned by
`episode::tests::the_skill_rows_attack_types_are_their_call_sites` (72 primary cites + 23 secondary +
`h05C`'s flat + `h0CK`'s boss extra, each checked against the script line it names) and
`episode::tests::a_proc_rows_attack_type_multiplies_the_lane_defence_row`.

### 5.3 The destructables' `bdty` - **C**, and its premise was wrong

The item said the destructables' defence type "lives in `Units/DestructableData.slk`, which the tree
does not ship". Measured:

* `war3map.w3b` writes no `bdty` for `B004`/`B005`/`B008`, and all three are custom rows over one
  base, `ZTsg` (this port's own container parser).
* The CASC mirror this tree already registers for `AbilityData.slk`/`UnitWeapons.slk` **does** carry
  `DestructableData.slk` (`theQuazz/wc3-devkit@d1d0ba87`, fetched 2026-11-18, HTTP 200): its
  `armor` column over 247 rows carries exactly two values, Wood 97 / Stone 150 - and `ZTsg` is
  Stone. Those are not the eight `DEFENSE_TYPE_*` words the damage table is keyed by.
* Eric's Warcraft III damage tutorial (the classic wc3c-era measurement) says of exactly this field:
  "This parameter can be set to one of five settings - Ethereal; Flesh; Metal; Stone; or Wood. It
  does not appear, however, that this setting has any affect whatsoever on the amount of damage
  suffered during an attack. The only difference appears to be the sound set used when the unit is
  attacked."

So the field the item named is the **impact sound set**, not a defence type: a destructable has no
`DEFENSE_TYPE_*` column at all, and no registered source states a damage table for one. The port's
1.0 factor is the engine's answer, not a missing number. Registered as
`engine-external:destructable-armor`.

### 5.4 What is left: one engine sentence

The finder and the path inside `lane_acquire` stay engine-side: the engine takes the **first**
candidate its world enumeration yields (`AutoAttackTargetFinderEnum`, "it never compares distances,
so \"nearest\" is not the engine's rule"), walks it over its own search with collision, crowding and
repatch (the `move_stop` residual, `engine-external:w3x-format-wpm`), and retargets on its own
cadence; the port takes the nearest row and walks it in a straight line every tick. Registered as
`engine-external:lane-acquire-finder` and kept as the family's one remaining sentence.

**Verdict.** `advance`: `Fidelity::Partial` -> `Fidelity::EngineApprox` on that one registered
sentence. `EXPECTED_OFF_GAPS`: `["advance"]` -> `[]`, at all six difficulties, in both the Rust
catalog and the learn-side mirror (`curriculum::HONEST_OFF_GAPS`), so `require_eval_ready` now admits
every difficulty and the census is 65 / 38 Full / 3 Partial / 22 EngineApprox / 2 Alias (33
registered engine-external entries). The compat profile reads none of this batch's numbers, so the
golden replay is bit-identical.

### 5.5 Verification

| command | result |
|---|---|
| `cargo test --release -p or-ordr-core --lib` (the 272 x 400 pin needs release on this host) | 466 passed, 0 failed, 37 ignored |
| `cargo test --release -p or-ordr-core --test scenarios` | 305 passed, 0 failed |
| `cargo test -p or-ordr-learn` | 165 lib + 1 + 11 + 26 + 14 passed, 0 failed |
| `cargo test -p or-ordr-core --lib audit::` | 19 passed |
