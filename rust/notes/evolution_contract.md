# Evolution subsystem contract (Python `ordr` -> Rust `or-ordr-core`)

Authority: read from the live tree after the Step43 lane E patch. Map citations are
`waves/ordr-2331-rules/unpack/war3map-recovered.j:<line>` (written `map:<line>` below). Python citations are
`ordr/<file>.py:<line>`. If a behaviour is not established from those two sources it is marked **UNKNOWN** with the
check that would settle it. A wrong contract is worse than a gap: the Rust agent implements what is written here.

Scope: the e0HP evolution wisp (`:65304850`), the hQ body, A9A1-tagged line deaths, the 140-exp threshold, the 0.02 s
activation timer. Not covered: story rewards, the rest of env/episode (see `episode_env_contract.md`).

## 0. Behaviour in one paragraph

Opening the evolution wisp consumes one e0HP, creates one `tO[Mto(0,12)]` unit at the player's Oj rect
(`map:22067-:22069`), then draws one unit from the 32-member `hQ` pool as the paused *body* `UQ[p]`, with Ane2 and a
zero exp counter (`map:22070-:22073`, `map:22077`). Every death of a Player(6) unit carrying A9A1 pays one exp to the
lane `Vdt = A9A1 level - 1` (`map:49371-:49384`). At 140, that lane's `CQ[Vdt]` becomes true and a 0.02 s repeating
timer starts (`map:49385-:49403`). The timer recolours the body for 100 callbacks and then hides/kills it and creates a
real unit of the same type at its position (`map:35816-:35842`). The Python port models only lane 0 and keeps one
global counter; the map has four independent lanes.

## 1. The four per-lane arrays (`JQ`, `UQ`, `CQ`, and the timer slot)

The map stores evolution state per lane, indexed by `Vdt` derived from the dead unit's A9A1 ability level:

| state | holds | writes | reads |
|---|---|---|---|
| `JQ[Vdt]` | integer exp, UI `"N / 140"` | 0 at open `map:22077` (keyed by `qdt`); `+1` on a tagged death `map:49384`; 0 on player elimination `map:30476-30478` | threshold `map:49385`; text tag `map:49405`; open text `map:22084` |
| `UQ[Vdt]` | the paused hQ body unit handle | open `map:22070`; null at activation `map:35830`; null on elimination `map:30465-30467` | exp guard `map:49378`; activation position `map:35819-35821`; activation type `map:35827`; open text `map:22085-22087` |
| `CQ[Vdt]` | boolean "activated / no more exp" | `true` at 140 `map:49386`; `true` on elimination `map:30469-30471` | exp guard `map:49381` |
| timer slot `Jg[Bdt]`, `ig[Bdt]`, `hg[Bdt]` | timer handle, fade tick, lane | allocated and started at 140 `map:49387-49403` | callback `map:35818-35819` |

Index derivation (`ddt`, `map:49370-49377`):

```
Vdt = GetUnitAbilityLevel(GetTriggerUnit(), $41393031)   // A9A1, map:49371
if Vdt == 0 then return endif                            // map:49374-49376
Vdt = Vdt - 1                                            // map:49377  <-- lane index 0..3
```

Every Player(6) line unit is stamped A9A1 = lane+1 at creation: `map:8592-8593` (`gZo`, lane `mZo`),
`map:36720-36721` (`hJt`, lane `CJt`), `map:52241-52242` (`r0o`), `map:58298-58299` (`w0o`, lane `K0o`). `mZo`,
`CJt`, `K0o` are the 0..3 lane loops (`map:58286-58330` is the clearest loop). The open handler keys the same arrays by
`qdt = GetPlayerId(owner of the e0HP)` (`map:22048`), which equals the lane index for the four CO players.

`CQ` is never set false anywhere in the script (writes found: `map:30470`, `map:49386`). The open body does not reset
it. **UNKNOWN**: whether an e0HP can be re-obtained after elimination and then be permanently blocked by the stale
`CQ=true`; settle by tracing every e0HP grant site and the elimination/revive flow.

Python approximation: one global triple — `evolution_exp`, `evolution_active`, `evolution_body`/`evolution_activate_at`
(`env.py:181-187`), reset at open (`env.py:1353-1360`). There is no lane index and no array. This is the `partial`
reason in `action_audit`.

## 2. The activation timer

Start (`ddt`, `map:49385-49403`):

```
if JQ[Vdt] == $8c (140) then
    set CQ[Vdt] = true                    // map:49386
    // allocate a timer slot from the free list iZ/JZ or hZ+1: map:49387-49399
    set Jg[Bdt] = KMo(Bdt)                // timer handle, map:49400
    set ig[Bdt] = 0                       // fade counter, map:49401
    set hg[Bdt] = Vdt                      // lane, map:49402
    call TimerStart(Jg[Bdt], .02, true, Mb)  // map:49403; Mb = adt, map:79186
```

Callback (`adt`, `map:35816-35842`): load timer -> slot -> lane `wdt = hg[ydt]` (`map:35818-35819`); read
`Ddt/ldt = GetUnitX/Y(UQ[wdt])` (`map:35820-35821`).

- If `ig[ydt] == $64` (100) (`map:35822`): `tso(UQ[wdt])` = `ShowUnit(false)` + `KillUnit` (`map:35823`,
  `tso` at `map:5239-5242`), destroy the effect and text tag, recycle the timer (`map:35824-35826`), then
  `CreateUnit(Player(wdt), GetUnitTypeId(UQ[wdt]), Ddt, ldt, bj_UNIT_FACING)` (`map:35827`), level-up effect
  (`map:35828`), message (`map:35829`), `UQ[wdt] = null` (`map:35830`), return the slot to the free list
  (`map:35831-35836`).
- Else `SetUnitVertexColor(UQ[wdt], PercentTo255(ig), ..., $ff)` and `ig = ig + 1` (`map:35838-35839`).

Timing consequence: the timer is started at the 140th death; there are 100 non-replacement callbacks (ig 0..99) at
0.02 s each, so the fade colours for 2.00 s and the replacement callback is the **101st** at about **2.02 s** after the
start. Python uses `ACTIVATION_SECONDS = 2.0` (`evolution.py:27-29`), schedules `activate_at = game_now() + 2.0`
(`env.py:1714`) and grants at `game_now() >= activate_at` (`env.py:1725-1731`). That is one 0.02 s timer tick early
relative to the map; on the 0.1 s env tick grid the observable grant usually lands on the same decision tick, but a
bit-exact Rust timer should fire the replacement on the 101st callback, not at 2.00 s.

Every place Python advances the timer (all three must exist in Rust; the `wait` entry is why):

| site | Python | meaning |
|---|---|---|
| combat step | `env.py:2305` (`_combat_step`, after `rc.advance_to`) | `advance` action in event mode, 5 s decision interval |
| round end | `env.py:2375` (`_advance_end`, after `game_t0 += round_seconds`) | round-mode `advance` and any round close; `game_now()` is the round-end clock only after the increment |
| wait | `env.py:2408-2411` (`_event_step`, `effective == 'wait'`, after `rc.advance_to`) | wait advances real game time to the next cast/cooldown event; the 0.02 s timer must fire during it |

The map has no player "wait" input, but the map timer runs on game time; a Rust port that checks activation only on the
`advance` action would reproduce the same clock bug the Python `wait` fix removed.

## 3. The exp model

Source of exp: one Player(6) unit death. The trigger `rF` is registered for
`EVENT_PLAYER_UNIT_DEATH` on Player(6) (`map:85458`), its condition is `fWt = ddt` (`map:80728`, added at
`map:83605`), and `ddt` is `map:49370-49405`. The gate order is exact:

```
Vdt = A9A1 level; if 0 -> return            map:49371-49376
Vdt = Vdt - 1                               map:49377
if UQ[Vdt] == null -> return                map:49378-49380
if CQ[Vdt] -> return                        map:49381-49383
JQ[Vdt] = JQ[Vdt] + 1                       map:49384
if JQ[Vdt] == $8c -> activate               map:49385
```

140 is `$8c`; the test is equality, not `>=`. Exp exists only while the body exists and the lane has not activated.

Python grant path: `episode.py:2291-2296` — every `line[j][0] <= 0` death pops the row and calls
`ctx.evolution_kill(getattr(dead, 'a9a1', 1))`. `env.evolution_kill` (`env.py:1716-1721`) gates with
`EV.counts_for_exp(tag_level, lane=0)` (`evolution.py:68-75`), then `gain_evolution_exp` (`env.py:1702-1714`):
`+1`, cap at 140, set active, schedule activation. It does not model `UQ == null`/`CQ` as separate arrays; those
collapse into `_evolution_opened` / `evolution_active`.

Exact behavioural difference vs the map:

- Map: four independent counters/bodies/activation booleans/timers, indexed by `Vdt = A9A1 level - 1`. A death with
  A9A1 level 2 pays lane 1, level 3 pays lane 2, level 4 pays lane 3. Each lane can reach 140 and activate its own
  `UQ[Vdt]` for `Player(Vdt)`.
- Python: one counter. `counts_for_exp(tag_level, lane=0)` accepts only A9A1 level 1; deaths tagged level 2..4 are
  dropped, not paid to another lane. A level-5+ tag is also dropped (`lane_index` returns 4+, never 0).
- In scope (single-player lane 0, mode off) this matches the map. Out of scope it is wrong.
- Both cap at 140 and both stop paying once activated. Python uses `>=` with an explicit cap (`env.py:1711-1713`);
  with a +1 increment this is equivalent to the map's `==`.

## 4. `LineRow.a9a1`

`LineRow` is `[hp, armor, speed, position, boss_raw]` plus two attributes (`episode.py:1966-1982`):
`a11s` = A11S line-damage ability level (`map:52244-52245`, `map:52301`), and `a9a1` = the A9A1 tag level stamped at
creation, default 1. The field was missing because the model only carried A11S; every modelled line row was lane 0, so
the lane tag was an implicit constant. The death hook passes it explicitly (`episode.py:2294-2296`).

Rust must store the tag (or the derived lane index) on every line unit, copied from its creation site, and must not
silently default an unknown tag to lane 0. `ddt` itself treats A9A1 level 0 as "untagged" and returns
(`map:49374-49376`); a row with an unknown tag should carry 0/None and never pay exp. The Python `getattr(..., 1)`
fallback exists only for old fixtures that predate the field.

## 5. The hQ evolution body

Open (`Nqt`, `map:22047-22094`): the trigger unit must be `$65304850` = e0HP (`map:22059`); it is hidden and killed
(`map:22067-22068`); one `tO[Mto(0,12)]` unit is created at `GetRectCenter(Oj[qdt])` (`map:22069`); then

```
UQ[qdt] = PlaceRandomUnit(hQ, Player(PLAYER_NEUTRAL_PASSIVE), tqt, oqt, bj_UNIT_FACING)   // map:22070
BlzPauseUnitEx(UQ[qdt], true)                                                            // map:22071
UnitAddAbility(UQ[qdt], $416e6532)   // Ane2                                             // map:22072
JQ[qdt] = 0                                                                              // map:22077
```

`tqt/oqt` are the player's start location (`map:22050`, `map:22058`), not the Oj rect. The body is not a fighter: it is
paused, recoloured/activated by the timer, and only the `CreateUnit` at `map:35827` produces the real army unit.

Pool: `hQ` is filled by exactly 32 `UnitPoolAddUnitType(hQ, $..., 1.)` calls at `map:83572-83603`, in add order, all
weight `1.`. Python reads that order from the script (`episode.pool`, used by `evolution.body_pool`,
`evolution.py:32-36`) and draws `rng.choice(pool)` (`evolution.py:39-41`).

RNG stream and order:

- `PlaceRandomUnit` uses the engine's global PRNG. The map calls `SetRandomSeed` zero times, so the sequence is not
  reproducible in any real game; the accepted target is the distribution: uniform over the full 32-entry add-order
  pool, one entry per draw, with replacement. Evidence: `docs/engine-external-evidence.md` sections 1 and Step34.
- **UNKNOWN**: how many engine random values one `PlaceRandomUnit` consumes internally and whether the engine can
  return null for an empty/invalid cell. Python models it as one `choice`; settle with an engine trace/debug build.
- Order inside the open action must be: `tO[Mto(0,12)]` first (shared map OI, `env.py:1348`), then `hQ`
  `PlaceRandomUnit` (engine RNG, `env.py:1358`), matching `map:22069` then `map:22070`. Rust must keep that order.
- Relative to other engine draws in the same tick (combat dice/procs), the map's global stream order is unobservable
  and unseeded; do not invent a cross-subsystem order. Keep `env.rng` draw sites in the same action order as Python
  for oracle parity, and treat the map-side sequence as distribution-only.

## 6. What is still `partial`, and what `full` would require

The live `action_audit` row (line 261) is `partial` with exactly this residual:

1. `per-lane state for the hQ evolution body: UQ[Vdt] is the PlaceRandomUnit(hQ) body (:22070), JQ[Vdt] its exp and
   CQ[Vdt] its activation (Vdt = A9A1 level - 1, :49372-:49385, :49403); the single-player model keeps one global
   counter for lane 0 and does not model lanes 1-3`
2. `A9A1 gate on line rows: modelled LineRow defaults to tag level 1 (lane 0); the map stamps mZo+1 / K0o+1 per lane
   (:8592, :36720, :58298)`

A `full` label would require all of:

- four independent `JQ/UQ/CQ` and timer slots indexed by `Vdt`, not one global triple;
- every line row carrying its real A9A1 tag/lane from creation, not a default;
- per-lane activation units created for `Player(Vdt)` at that lane's `UQ[Vdt]` position;
- the player-elimination teardown `Ult` (`map:30458-30492`, reached via `qeo` `map:29273-29275` from `Xlo`
  `map:29277-29285`): it hides/kills `UQ`, sets `CQ=true`, resets `JQ`, destroys the effect/text tag. Python does not
  model it; in a terminal episode it cannot change a subsequent action, but the Rust baseline should state it.
- a two-lane test proving independent counters and independent activation;
- the 0.02 s replacement boundary (101st callback) if the Rust timer is bit-exact.

Additional details not in the audit residual but relevant to a port: `Ult` does not stop a pending `Jg` timer (no
`DestroyTimer`/`PauseTimer` in `map:30458-30492`), and `tso` is `ShowUnit(false)+KillUnit` (`map:5239-5242`).

## 7. UNKNOWN list (do not guess)

1. **Engine PRNG sequence / internal draw count** for `PlaceRandomUnit`; the map never seeds it. Settle with an engine
   trace or published decompile; current contract is distribution-only.
2. **`CQ` reset**: no `set CQ[...] = false` exists; whether a second e0HP can be opened after elimination and whether
   the stale `CQ=true` blocks it. Settle by tracing e0HP grant sites and the elimination flow.
3. **Timer phase**: the first callback is 0.02 s after `TimerStart`, but how the engine scheduler interleaves it with
   the 0.1 s combat tick and the `wait` stop is not observable from the map. Python schedules from `game_now()` at the
   kill; settle with a replay/engine trace if bit-exact scheduling is required.
4. **A9A1 levels above 4**: all stamp sites use lane 0..3 + 1; if any site can write 5+, the JASS arrays are indexed
   out of range and the map's behaviour is undefined. Settle by auditing every `$41393031` `SetUnitAbilityLevel`.
5. **`PlaceRandomUnit` null return**: `map:22070` uses the handle immediately (`UQ[qdt]`); null handling is not
   specified. Python never returns null.
6. **Player/lane identity outside the four CO players**: `map:35827` creates for `Player(wdt)` where `wdt` is the lane
   index; for CO[0..3] that is the player id, but other modes/owners are not traced. Python assumes 0.

## 8. Rust port invariants (short)

- Store `a9a1_tag: u8` (0 = untagged) on every line unit; derive lane at death; never default to 1 in new code.
- Keep four lanes of `{exp: u32, body: Option<UnitId>, activated: bool, timer: Option<TimerSlot>}` until `full`.
- On a line death: if tag==0 or body none or activated, return; else exp+=1; if exp==140, activated=true and start the
  0.02 s timer.
- On every clock advance (combat step, wait-to-event, round end), run due timer callbacks in 0.02 s steps; at callback
  101 hide/kill the body and create the real unit at its position; at 0..99 recolour.
- Open action order: tO shared-OI draw, then one hQ engine draw; body at the player start location, paused, Ane2.
- Do not use the Python 2.0 s shortcut if the Rust timer is exact; 2.02 s is the map's replacement time.
