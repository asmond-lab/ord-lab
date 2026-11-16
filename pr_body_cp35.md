## What this adds

Three answers for the on-attack spell layer, each behind its own `Caps::CP35` field, plus the
measurement that pins them.

### 1. The tech family: `GetPlayerTechCount` / `GetPlayerTechResearched` / `SetPlayerTechResearched`

The levels are the VM's own per-player store (`VmState::player_techs`, journaled): the map's `main`
writes a player's starting techs there (the difficulty block `:5009`-`:5120`), a dispatch's write
lands there and comes back as `Effect::Tech`, and the episode presents the level table it owns
(`LevelState`: `b9o`'s 28 starting grants plus every research it ran) for `Player(0)` before every
dispatch and timer run, the way checkpoint 33 presents the purse.

common.j :19703 fixes the semantics ("For an upgrade: returns player's upgrade level, or 0 if the
player has not researched the upgrade at all"; for a unit type the same native counts units, so a
rawcode outside the map's `war3map.w3q` keeps refusing). `GetPlayerTechResearched` is that lookup as
a boolean, and `specificonly` cannot move an answer here because no `w3q` row of this map writes
`udep` at all - pinned by a test, which also pins that all 24 rawcodes the script's tech reads name
are upgrades of that table.

### 2. `AHtb` `thunderbolt`: the bolt the map zeroed

The map's 17 `AHtb` rows leave 12 of them at `Htb1` 0, and where the damage is 0 the whole payload is
the `adur`/`ahdu` stun - the shape `Awfb` already lands. `CastKind::Thunderbolt` reuses it (the row's
`atar`, the unnamed stun id 0, the base's `BPSE` not claimed as a buff). A row that carries damage
(`A0MO` 1.0, `A0DR` 1.0, `A0EQ` 10000, `A0DT`/`A0BS` the base's 100) still refuses, and so does a
stun on an army body.

### 3. `AUcs` `carrionswarm`: the wave whose damage is zero

The wave's channel geometry and damage typing have no registered source, so a damaging wave stays
refused. The two map rows that leave `Ucs1` at 0 (`A0SI`, `A0H1`; no `abuf`, no other payload) land
nothing, so such a cast answers true and changes no number; the mana cost and range are still
checked.

### The measurement

* The 400-dispatch sample goes **177 -> 179** under `Caps::CP35`: `added = ["h01X", "h02F"]`,
  `dropped = []`. The report's attribution probe re-samples each addition under one cap at a time:
  both are the bolt (336/376 with only the tech pair, 400 with only `thunderbolt`, unchanged from
  `CP34` with only the wave).
* `h0CJ` (`S8o` :27180) moves **0 -> 380**: the tech pair answers, and it now stops at the
  `CreateUnitAtLoc` of a null location its next branch makes.
* The lane-tick pins move honestly: `with_timers` 101 -> **103** and `with_buffs` 80 -> **82**; the
  pinned rollback map is unchanged (`h0A1`'s 44 `UnitAddAbility A04Q on a world unit`).
* `spell::` tests: **64 passed, 0 failed, 14 ignored** (checkpoint 34's 60 plus four).

`docs/engine-external-evidence.md` carries the new `engine-external:tech-levels` and
`engine-external:thunderbolt-rows` blocks; `rust/notes/SPELL_LAYER_20261115.md` carries the
checkpoint-35 note with what moved, what did not, and every residual.
