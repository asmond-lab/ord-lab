# Engine-external evidence (NOT from the map)

The only rules source of this project is the `.w3x` map (SHA256 d79290d3...1976) and `war3map-recovered.j`
(SHA256 e0f193b1...cbbcb). The items below come from OUTSIDE the map. They are allowed only because the user
decided so (dates below) and each one is labelled `engine-external:` in code (`ordr/eval_preflight.py`
`ENGINE_EXTERNAL_EVIDENCE`). Quotes are verbatim from the pages as fetched on 2026-11-10 (KST).

## 1. PlaceRandomUnit sampling (user decision t30, 2026-11-10 04:00 KST)

Map half (pinned by `tests/test_fidelity_blockers_are_evidenced.py`): 0 `SetRandomSeed`; 382
`UnitPoolAddUnitType` adds, all weight `1.`; 14 pools, 13 drawn by the 13 `PlaceRandomUnit` call sites (SU never
drawn); 368 members over the drawn pools; no rawcode added twice to a pool; every call site passes only
player/x/y/`bj_UNIT_FACING`.

### engine-external:jassdoc-random
- URL: https://github.com/lep/jassdoc/blob/master/common.j (commit 509c14dd0f23e6847516b8a813478974268e9f44)
- GetRandomInt: "@note **Desyncs!** The random number generator is a global, shared resource."
- SetRandomSeed: "Sets the internal [PRNG's](https://en.wikipedia.org/wiki/Pseudorandom_number_generator) seed."
- PlaceRandomUnit / UnitPoolAddUnitType: signature only ("native PlaceRandomUnit takes unitpool whichPool,
  player forWhichPlayer, real x, real y, real facing returns unit"); jassdoc documents no sampling semantics.

### engine-external:wc3c-unitpools
- URL: https://wc3c.hiveworkshop.com/showthread.php?t=97706 (Pyrogasm, "Unitpools Tutorial", 11-06-2007)
- "keep in mind that the bigger the number the more often the unit will be picked."
- "As far as I know, weight should scale linearly. Thus, 15.00:100.00 is the same as 0.15:1.00."
- Its example calls `UnitPoolRemoveUnitType(RandomPool, GetUnitTypeId(U))` after `PlaceRandomUnit` so the same hero
  is not picked twice: a draw does not remove the entry (sampling with replacement).

### engine-external:hive-random
- URL: https://www.hiveworkshop.com/threads/random.286109/ (2016; linked from jassdoc GetRandomInt)
- Hex-Rays decompile of GetRandomInt: "result = a1 + ((unsigned int)v3 * (unsigned __int64)(unsigned int)sub_6F011390(dword_6FAB73D8) >> 32);"
- LeP: "Also notice that `SetRandomSeed` does stuff to init seed1 and seed2 which i have no idea about."

### What this establishes, and what it does not
- Established: per call, a weighted pick over the pool's entries, chance proportional to weight, entry not consumed;
  one global engine PRNG that only `SetRandomSeed` seeds. With every weight `1.` that is a uniform draw.
- Not established: the engine's state table / seeding, i.e. the exact sequence. No source documents
  PlaceRandomUnit's internals directly; the weight semantics come from a community tutorial that hedges
  ("As far as I know"). These are community sources, not Blizzard documentation.
- Because the map never calls `SetRandomSeed`, no real game's draw sequence is reproducible either. The faithful
  target is the distribution. The env draws `rng.choice(ep.pool(name))` over the full add-order pool list from its
  seeded RNG on every call (independent, with replacement), which matches it.
- Result: the `rng:` FIDELITY_BLOCKER moved to `RESOLVED_BLOCKERS` (text kept verbatim as `was`).

## 2. ModuloInteger (user decision 2026-11-10 04:17 KST)

### engine-external:blizzard-j-modulointeger
- Source: Blizzard.j, the engine library shipped with Warcraft III (not part of the .w3x). `war3map-recovered.j`
  calls ModuloInteger at 46 sites and never defines it.
- Definition used: `local integer modulus = dividend - (dividend / divisor) * divisor`,
  `if (modulus < 0) then set modulus = modulus + divisor endif`, `return modulus`
  (ordr/combat.py `modulo_integer`). Accepted by the user; no behaviour change.

## 3. Q005 / Player(7) board scope (user decision t30, 2026-11-10 04:00 KST)
Map-only, listed here because it is a scope decision: the Player(7) board is filled by ISF :15993 only when dx is
true (:5180), dx comes only from the 이세계 mode, and that mode needs difficulty HELL+ (:17827). Declared out of
scope for EASY and NORMAL (`QUEST_OUT_OF_SCOPE`); HARD, HELL, GOD, NIGHTMARE and any `mode='isekai'` stay blocked.

## Step36: the 'engine-approx' status (decision record)

- 'engine-approx' is NOT 'full'. It is allowed only for a family whose map-data parts (w3u/w3a/w3t/war3map.j) are all modelled
  and whose remaining residual is pure engine runtime behaviour (target acquisition, pathing, order semantics).
- Each such family must list `engine_external` entries `{url, quote (verbatim), residual}`; the preflight family gate
  (ordr/eval_preflight.py engine_approx_evidenced) treats the label as a gap otherwise (tests/test_step36_engine_approx.py).
- Per user t32 (05:06 KST) the target engine is Warcraft III Reforged; each future entry must state the engine version
  its source documents (e.g. "Reforged 1.3x" / "classic 1.26"), or "version not stated".
- Step36 added no engine-external entries: no family's residual is engine-only yet (the open residuals are map data:
  w3a casting time / cooldown, or env structure).

## Step38: game clock for spell casts (decision record, 2026-11-10 KST)

Verification note (2026-11-10, re-fetch from this host): both Hive URLs in this section
(`casting-events-guide.228472`, `unit-immobilized-after-using-custom-ability.353857`) return **HTTP 403**, so their
quotes cannot be re-verified now. They stay registered as the earlier fetch, but the Rust fidelity catalog does NOT
carry them in `engine_external`: each clock family's `reason` marks those quotes **UNVERIFIED (403)** and the family
rests on the `wc3-devkit` base-SLK mirror (re-fetched 2026-11-10, HTTP 200, 828,697 bytes) alone.

Map half: every modelled cast handler is a Kdt(12, ability, ...) registration dispatched by gdt :53120-:53122 from a
trigger on EVENT_PLAYER_UNIT_SPELL_EFFECT (:85466-:85467, Yb=gdt :79185), so the script body runs at SPELL_EFFECT.
w3a gives acas (casting time) / acdn (cooldown) per ability; w3u gives the caster's ucpt (cast point) for 442 units.

Engine half (quotes verbatim, fetched 2026-11-10; also in ordr/game_clock.ENGINE_EXTERNAL):
- https://www.hiveworkshop.com/threads/casting-events-guide.228472/ (comment, Map Designer 2019) - version not stated:
  "I learned from this tutorial that (Begins Channeling an ability) takes effect before cast time, while (begins casting
  an ability) only takes effect after cast time has already finished." -> residual: acas precedes the effect.
- same page: "2) Stop Order: This immediately stops/cancels the spell casting and can be issued at any time after "Begins
  Channeling" and before "Finishes Casting"" -> residual: a stop/move order cancels a pending cast.
- https://www.hiveworkshop.com/threads/unit-immobilized-after-using-custom-ability.353857/ (Uncle, 2024-05-15; Reforged
  era, patch not stated): "Stage 1: A unit Begins casting an ability. ... The time spent doing this is tied directly to a
  unit's Art - Animation - Cast Point field." and "Stage 2: A unit Starts the effect of an ability. The unit has finished
  it's cast animation, the mana cost has been spent, the cooldown has started, and the effects of the ability SHOULD take
  place." -> residuals: ucpt elapses before the effect; the cooldown starts at the effect.
- https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/
  AbilityData.slk (Cast1) and UnitWeapons.slk (castpt) - a game-data mirror, patch NOT labelled (not verified against
  Reforged CASC): Cast1 AHpx 0, ANcl 0, AHta 0, Arsg 0, ANsg 0, AHtc 0; castpt Hvwd/hfoo/hpea/hrif/ogru 0.3, nfgo/ushd
  0.5, others 0. Used only where the map has no override (A080 acas, ANcl/AHta acas, 966 units without ucpt).
- Residual it documents (verbatim, the sentence the Rust catalog carries): "base values for fields the map does not override"

Decisions: effect time = order + acas + caster ucpt; cooldown per (caster, ability) from the effect; move/stop on the
caster and a new order to the same caster cancel the pending cast; a casting unit does not attack until the effect;
production (autonomous_rl.make_env) uses event step mode and a `wait` action that advances to the next landing or
cooldown end on the 0.1 s tick grid; compat is unchanged. Mana is exact (amcs 0 or base Cost1 0). The Step38 clock
evidence labelled recycle_uid, sell_rare/special/uncommon/loot, search and exchange:A0CI/A0DB/A0EZ/A0IY/A0JR
engine-approx; the catalog as of 2026-11-10 (checked against the code) also carries advance, reroll, wildcard,
exchange:A0BV and exchange:A0MA as engine-approx, on the Step43 A09C/order evidence. `trait` stays partial (unsupported
traits); `wildcard` is no longer "kept partial" - that Step38 line is superseded by the promotion.


## Step42: unit orders / movement (decision record, 2026-11-10 KST)
User policy: labelled engine-external sources are allowed for advance/move_stop. Target: Warcraft III Reforged.

### engine-external:jassdoc-order-ids
- URL: https://github.com/lep/jassdoc/blob/master/common.j (fetched 2026-11-10 KST; engine version not stated on the order-id notes; file comments cite patches through 3.0.0.24268)
- Verbatim (EVENT_UNIT_ISSUED_ORDER): `Hold aka "holdposition", 851993` / `Stop current action aka "stop", 851972`
- Verbatim (EVENT_UNIT_ISSUED_POINT_ORDER): `Move somewhere on the map aka "move", 851986` / `Right click to move somewhre aka "smart", 851971` / `Patrol aka "patrol", 851990`
- Verbatim (EVENT_UNIT_ISSUED_TARGET_ORDER): `Attack aka "attack", 851983` / also smart/patrol/move when the target is a widget
- Also: `OrderId("humanbuild") == 851995` documents OrderId string→int; `OrderId2String` reverse.
- Code table: `ordr/orders.py` ORDER_IDS / ORDER_EVIDENCE.

### Map object data (NOT engine-external — war3map.w3u)
- `umvs` movement speed, `umvt`/`umvr`/`ucol`: `ordr/world.motion_fields` (modified fields only; no base SLK inheritance).
- `ua1r` attack 1 range: `ordr/episode` combat helpers from `_fields()`.
- Env spatial move already advances along waypoints at `umvs * dt` (`env._speed` → `WORLD.advance_along`).

### What this establishes, and what it does not
- Established: numeric order IDs and which event class (ORDER / POINT / TARGET) each string belongs to; per-unit speeds/ranges from the map's w3u.
- Not established / still missing for earned engine-approx:
  1. **Engine pathfinding** (walkability mesh, collision, repath): no complete public Reforged algorithm cite matching runtime behaviour. move_stop still uses catalog waypoints, not IssuePointOrder pathing.
  2. **attack / attack-move / patrol / smart as env actions**: IDs cited but not exposed; move_stop catalog is entry/exit/oc/start + stop only.
  3. **advance native attack orders**: combat remains abstract lane DPS (`attack_in_range_lane` folded into advance), not IssueTargetOrder(attack)/acquisition. Replacing that is a combat-model change, not a citation gap alone.

### Family status after Step42 evidence pack
- `move_stop`: remains **partial**. Evidence recorded; residuals narrowed to `pathing (engine navmesh/collision uncited)`, `attack/patrol/smart orders (IDs cited, actions not modelled)`.
- `advance`: remains **partial**. Order ID for attack cited; residual `native attack orders (abstract lane ≠ IssueTargetOrder acquisition)`.
- Neither promoted to engine-approx: map halves are not complete for those residuals, and engine pathing/acquisition lack citable full semantics.

## Step43 lane E: story ability base metadata (decision record, 2026-11-10 KST)

Map half: `war3map.w3a` stores only modifications over a base ability. A904 has base `AId1` and `Idef` level 1 = 0;
A04Q has base `Aegr`, 41 levels and `Def1/Def2/Def5/Def7/Def8` values (Def5 0.75 at level 1 .. 1.15 at level 41).

Engine-external mirror (same file already cited in Step38; version/patch NOT labelled by the mirror):
- URL: https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk
- Verbatim rows: alias `AId1`, code `AIde`, comments `DefenseBonus (+1)`, `DataA1 = 1`; alias `Aegr`, code `AIdd`,
  comments `Elune's Grace`, `DataA1 = 0.65`, `DataB1 = 1`, `DataE1 = 0.8`.
- Field mapping URL (same commit): .../Input/AbilityMetaData.slk, rows `Idef` (`data = 1`, `useSpecific =
  AIde,AId1,...`) and `Def1`/`Def2`/`Def5` (`data = 1/2/5`, `useSpecific = Adef,Amdf,AIdd`).

What this establishes: A904's map value 0 is a DefenseBonus level of +0 (marker only). A04Q's Def* fields are the
base ability's data slots 1/2/5/7/8; the mirror does not state their in-game meaning, so the story-unit ability is
NOT modelled and stays a residual of `story_portal`. The family is not promoted to engine-approx.

## Step43: order inventory, round clock, acquisition semantics (decision record, 2026-11-10 KST)

### Map half (NOT engine-external)
- Full `Issue*Order` inventory of `war3map-recovered.j`, parsed by `ordr/orders.py` (`inventory()` /
  `summary()`; CSV at `scratch/step43/B/order_inventory.csv`): **571 call sites, 35 distinct order names**.
  Native functions: IssueImmediateOrder 163, IssueTargetOrder 145, IssuePointOrderById 130, IssueTargetOrderById 55,
  IssuePointOrder 29, IssueImmediateOrderById 16, IssueTargetOrderBJ 10, IssuePointOrderByIdLoc 9, IssuePointOrderLoc 9,
  IssueImmediateOrderBJ 5. `IssuedOrderId` is a getter, not an issue call, and is excluded.
- Player-command orders the map itself issues: `move` 33 (one `IssuePointOrder(GetTriggerUnit(),"move",...)` per
  loop rect, e.g. LGt :19088), `stop` 105, `holdposition` 51, `attack` 21 + `attackonce` 1 (all inside ability
  handlers / summoned units: fPt :5234, :11883-:11903, :22145, :25137, :32595, ...), `berserk` 4 (including the
  enraged late-wave spawn :52287). The map issues **no** `patrol` and **no** `smart` (0 sites): those exist only
  as player orders (or engine behaviour).
- Round clock (`ordr/orders.py` `ROUND_CLOCK`; every cite is asserted by `tests/test_step43_advance_move_orders.py`):
  rounds 1-50 use `set Tk=35` :28078 (boss rounds `set Tk=1` :28070), spent by `l0o` (`set Tk=Tk-1` :58286) on
  `TimerStart(Kk,.5,true,SH)` :28079 with `SH=l0o` :79525; at `Tk==0` :58279 the timer pauses, `lk` drops and
  `TriggerEvaluate(nQ)` :58282 runs; the tick ends with `TriggerEvaluate(WQ)` :58329 (WQ condition jH=n0o :84039).
  Rounds 51-65 use the independent `uk`/`Yk` system: `set uk=35` :18899, `TimerStart(Yk,.5,true,nH)` :18900,
  `nH=g0o` :79523, `set uk=uk-1` :52229, tick end :52306. The only round scheduler is `e9o` .5 s :36588 -> `H0o`
  :14324, which starts a new round only while `lk==0`. Round-start bonus `n0o` :29287 runs from `Rk`'s action
  :16551/:16553 (enabled by `s0o` :69246 via the nQ condition :80835) and from WQ :58329.
- Wave unit data (war3map.w3u): all 60 `mv[]` wave units have `umvs` 300 and an `uacq` equal to the round number,
  but **no `ua1r`/`ua1b`/`ua1c` override** - their attack fields inherit from a base SLK that is not in the .w3x.
  Player line units h001-h009 carry `ua1r` 420 / `uacq` 420 / `umvs` 522.
- Player-order reads: :6050/:6053 compare `GetIssuedOrderId()` with `OrderId("stop")`/`OrderId("smart")` and
  `EVENT_UNIT_ISSUED_ORDER` listeners are registered per ability unit (e.g. :7869); no lane-combat handler
  reacts to orders.
- Pathing: `SetUnitPathing(w0o,false)` :58317 disables pathing for early wave units only; late waves g0o :52265 do
  not disable it. 28 of the 33 move orders are rect-entry point orders on GetTriggerUnit (e.g. LGt :19088); the
  other five are ability-handler moves on a loaded unit (CFF :7957-:7993).

### engine-external:jassdoc-acquire-range
- URL: https://github.com/lep/jassdoc/blob/master/common.j (fetched 2026-11-10 KST; native `SetUnitAcquireRange` @patch 1.00)
- Verbatim: "Sets a unit's acquire range.  This is the value that a unit uses to choose targets to engage with.
  Note that this is not the attack range.  When acquisition range is greater than attack range, the unit will
  attempt to move towards acquired targets, and then attack."
- Residual it documents: native target selection is an engine runtime using the unit's acquire range, distinct from
  `ua1r`; no script order is involved.
- Residual it documents (verbatim, the sentence the Rust catalog carries): "acquisition is a separate uacq-driven engine step from attack range: the engine selects targets by uacq and walks the unit when uacq > ua1r; the env selects the nearest line unit within ua1r from the unit's station, with no uacq term and no chase"

### engine-external:helper-uniteditor
- URL: https://world-editor-tutorials.thehelper.net/uniteditor.php (fetched 2026-11-10 from this host, HTTP 200,
  82,553 bytes; not part of the .w3x)
- Verbatim (the `Combat - Acquisition Range (Real)` field entry): "Combat - Acquisition Range (Real) The range at
  which a unit/building/hero will automatically look for targets, and move or attack the target as necessary. Note
  that the attacking range of a unit/building/hero can never be greater than its acquisition range (see Unit Editor
  field \"Combat - Attack x - Range\")."
- Residual it documents: `ua1r` is a cap inside the acquisition radius rather than the engagement radius - the
  page states the attack range can never exceed the acquisition range, which is the same relation the env omits when
  it applies `ua1r` alone and never reads `uacq`.
- Residual it documents (verbatim, the sentence the Rust catalog carries): "ua1r is a cap inside the acquisition radius rather than the engagement radius: the env applies ua1r alone and never reads uacq (ordr.orders.MAP_ACQUIRE_RANGE_FIELD), so retarget cadence and the uacq > ua1r walk-to-target branch stay unmodelled"
- Version risk: **version-silent**. The page documents the World Editor's field text, not a Warcraft III patch, and
  states no engine version. It establishes the field's meaning, not Reforged runtime numbers; the tooltip is the
  same text the Unit Editor ships, so the risk is that a later editor build rewords it, not that it names a patch.
- Authority: `ordr/action_audit.py` labels `advance` `engine-approx`; the "advance stays partial" lines in the
  Step42/Step43 sections below are superseded by that label, whose only residual is the acquisition entry above.

### engine-external:jassdoc-prop-window
- URL: https://github.com/lep/jassdoc/blob/master/common.j (fetched 2026-11-10 KST; native `SetUnitPropWindow` @patch 1.00)
- Verbatim: "The propulsion window determines at which facing angle difference to the target command's location
  (move, attack, patrol, smart) a unit will begin to move if movement is required to fulfil the command, or if it
  will turn without movement."
- Residual it documents: move/attack/patrol/smart share one engine movement gate (facing/prop window); the env's
  abstraction has no facing or propulsion model.

### What this establishes, and what it does not
- Established: which orders the map issues and where; the map's two 0.5 s round-tick systems and their budgets;
  per-unit speed/range from w3u; that acquisition and propulsion are engine-side (quoted above).
- Not established: `SetUnitPathing` semantics (jassdoc gives only the signature) and any Reforged navmesh/collision
  algorithm; wave-unit attack range (base SLK absent from the map); facing/prop-window and true target acquisition.
- Family status: `advance` and `move_stop` stay **partial**. `advance` combat is the env's abstract lane model
  (episode station distances + `ua1r`), not `IssueTargetOrder("attack")` acquisition, and wave attack data is absent
  from the .w3x. `move_stop` exposes only catalog move/stop: the map's own moves are scripted point orders, and
  player `attack`/`patrol`/`smart` are not env actions. No promotion is claimed and no preflight entry is added.

## Step46: fuse_recipe engine-approx promotion (decision record, 2026-11-10 KST)

Map half. `fuse_recipe` is complete on the map side: 267 recipes parse from the `SaveBoolean` heads, the UNIT/GOLD/WOOD/CHCT/IFCT/ITEM requirements and the gated/PICK paths are wired, and `MapData::recipe_cast_times` reads `acas@1` from `war3map.w3a` for all 267 recipe abilities (150 declare it: 146 at 0.06 s, 4 at 10.0 s; 117 declare none; `episode::tests::recipe_cast_times_match_the_measured_acas_distribution`). The only residual is the engine cast timeline: the cast is held open for the declared casting time, and the Rust env's `fuse:` action has no such clock.

### engine-external:helper-ability-casting-time
- URL: https://world-editor-tutorials.thehelper.net/cat_usersubmit.php?view=48088 (fetched 2026-11-10 from this host, HTTP 200; version not stated)
- Verbatim (raw data `Cast1`): "Stats- Casting Time" time what is waited before ability is activated.
- Residual it documents: a declared casting time is a wait the engine inserts before the ability activates; an instantaneous action does not charge it.
- Residual it documents (verbatim, the sentence the Rust catalog carries): "engine cast timeline: `MapData::recipe_cast_times` reads `acas@1` for all 267 recipe abilities (150 declare it - 146 at 0.06 s and 4 at 10.0 s - while 117 declare none), but the env's `fuse:` action has no clock to hold a cast open and applies the recipe instantaneously, so every declared casting time is uncharged."

## Step46 review: move_stop and story_portal stay partial

- `move_stop`: its first two residuals are engine-side (the wpm/w3e pathing grid and the engine's collision-driven crossing; the combat half is engine acquisition, and the map never issues `patrol` - 0 occurrences - while its five `GetIssuedOrderId` reads are cast/teleport helpers, test `clock::lane_combat_has_no_order_id_consumer_and_the_map_never_patrols`). It is NOT promoted because the third residual is an action-space gap: the port keeps one `army_xy` anchor and no per-unit traced position, so `move:<uid>`/`stop:<uid>` parse but are refused. That is a station-model limitation, not engine runtime evidenced outside the map, so the family stays partial.
- `story_portal`: the pathing residual is engine-side (same wpm/w3e evidence), and every Easy-reachable payout is modelled. It is NOT promoted because the missing magic-damage source is map data: the story loop's stage hits come from `ua1t` as `IncomingAttack::Piercing`/`Other`, and the only `IncomingAttack::Magic` call is the `attacker_skill` trait-proc branch, not a map ability cast. Def5 is decoded in `story::apply_a04q` and covered by `story::tests`, but no map-sourced cast exercises it. The family stays partial.

## Foundation 2026-11-15: out-of-episode re-audit (decision record, ORD LAB, 2026-11-15 KST)

Engine-runtime residuals must not be tagged `out-of-episode` (that tag is only for map behaviour proven to have zero
episode effect). `hidden` and `move_stop` were re-labelled `EngineApprox` on the entries below; `story_portal` and
`trait` stay `Partial` and block (see rust/notes/FOUNDATION_20261115.md).

### engine-external:jassdoc-enter-region
- URL: https://github.com/lep/jassdoc/blob/master/common.j (commit 509c14dd0f23e6847516b8a813478974268e9f44, fetched 2026-11-15 KST; native `TriggerRegisterEnterRegion` @patch 1.00; engine version of the note not stated)
- Verbatim (@note): "Units can enter a region by walking, being dispositioned by other game mechanisms, or programmatically (`SetUnitX`, `SetUnitY`, `SetUnitPosition`), or when they are created. Hidden, dead, and locust units can enter as well."
- Verbatim (summary): "Registers when a unit enters a region."
- Residual it documents (verbatim, the sentence the Rust catalog carries): "region-entry dispatch is engine runtime: the engine fires the `ei` enter-region event once per entering unit and the handler reads that unit, while the port gates `env::parse_glyph` on the single army anchor inside `ei` and picks the decoder from the mask"
- Family: `hidden`. Map half: `ScF` :4070-:4077 is `TriggerRegisterEnterRegion`; :83451 `call ScF(ei,gNt)`; `ei` :81332.

### engine-external:w3x-format-wpm
- URL: https://867380699.github.io/blog/2019/05/09/W3X_Files_Format (fetched 2026-11-15 KST from the ORD LAB box, HTTP 200; the page states "I did document here the current version used by Warcraft III Reforged"; last update 03/02/2020)
- Verbatim: "Only one of these two file is used for pathing. Old War3 beta versions (<=1.21) use the "war3mapPath.tga". Since beta 1.30, Warcraft 3 uses a new file format instead: "war3map.wpm"."
- Residual it documents (verbatim, the sentence the Rust catalog carries): "engine pathfinding: the engine routes unit movement over the `war3map.wpm` walk grid with collision and repath, while the port routes over the same grid with its own corner-safe search and no collision, and an order whose destination the grid cannot route keeps one straight leg"
- What it does NOT establish: the engine's pathfinding algorithm, collision radius or repath timing. It establishes that walkability is
  engine input read from `war3map.wpm` (the port parses the same grid in `pathing::PathGrid` and, since FOUNDATION 2026-11-17, routes
  army orders and the story walk over it with `walk_route`), so routing over it is engine runtime. What remains approximate is the
  search itself: the corner-safe breadth-first search, the straightening and the absence of collision are this simulator's choice,
  which is what `EngineApprox` means; it is NOT Full.
- Family: `move_stop`, and `story_portal`'s story walk (`story::story_route_walk_on` measures the two legs on the same grid).
  Until checkpoint 57 `story_portal` stayed Partial for a **map-data** reason, not for this one; that reason (the army's own
  casts) is now modelled, so the family is `EngineApprox` on this entry and `engine-external:army-cast-timeline`.

### engine-external:jassdoc-acquire-range / jassdoc-prop-window (re-used for move_stop)
- Same URLs and verbatim quotes as the Step43 entries above.
- Residual it documents (verbatim, the sentence the Rust catalog carries): "engine order semantics: target acquisition by acquire range and the chase toward acquired targets, the patrol return leg and smart's contextual target are engine runtime for `attack`/`patrol`/`smart`, while the port moves only the army station and lane combat stays the `advance` model"

## Foundation checkpoint 11: hero attributes, XP and the map's gameplay constants (ORD LAB, 2026-11-15 KST)

Map-side source (not engine-external, recorded for provenance): `war3mapMisc.txt` was missing from the unpack. It was
extracted read-only from the truth map (SHA256 D79290D342F941B486052762F32180FDCA17C9E38562E51767859F0301581976) with the
existing `StormLib.dll` (scratch/mpq_probe/extract_misc.py); a `war3map.w3i` re-extract through the same path is
byte-identical to the unpack's copy. Its `[Misc]` values replace the stock `MiscGame.txt` defaults wherever present
(`misc::GameplayConstants`): StrAttackBonus=800, AgiAttackSpeedBonus=0.01, DefenseArmor=0.02, MaxHeroLevel=24,
NeedHeroXP=33,75,116,152 with NeedHeroXPFormulaA=1.03/B=15, HeroExpRange=0 and the eight DamageBonus rows.

### engine-external:hive-hero-rawcode-case
- URL: https://www.hiveworkshop.com/threads/lua-script-keeps-making-unit-a-hero.246699/ (fetched 2026-11-15 KST)
- Verbatim: "WC3 uses the First letter to determine hero or non hero."
- Use: `hero::is_hero_id` (the 58 `H0xx` rows on the non-hero parent `hrif` are heroes).

### engine-external:warsmash-hero-attributes
- URL: https://raw.githubusercontent.com/Retera/WarsmashModEngine/main/core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/abilities/hero/CAbilityHero.java (fetched 2026-11-15 KST, HTTP 200; an open-source reimplementation, not Blizzard code)
- Verbatim: "this.currentBase = this.base + (int) ((level - 1) * this.perLevelFactor);"
- Verbatim: "(int) (primaryAttributeBase * gameplayConstants.getStrAttackBonus()));"
- Verbatim: "final float agiAttackSpeedBonus = gameplayConstants.getAgiAttackSpeedBonus() * currentAgility;"
- Use: `hero::HeroStats::attribute` / `primary_damage` / `attack_speed_bonus`.
- CONTRARY note recorded honestly: the same file scales every `addXp` by the player's XP handicap
  ("this.xp += xp * simulation.getPlayer(unit.getPlayerIndex()).getHandicapXP();"). The port does NOT apply the map's
  `SetPlayerHandicapXP(Player(Aoo),.0)` (:57216) to scripted `AddHeroXP`/`SetHeroXP`; see the next entry for why.

### engine-external:handicap-xp-kills-only
- URL: https://thegenmaps.forumotion.net/t18-gui-jass-glossary-of-functions-names-commands (GUI action text, fetched 2026-11-15 KST)
- Verbatim: "Hero - Make Player X Heroes gain 100.00% experience from future kills"
- URL: https://github.com/lep/jassdoc/blob/master/common.j (native `AddHeroXP`)
- Verbatim: "Adds the input value of experience to the hero unit specified."
- Map consistency (map-side): with the handicap at 0 and `HeroExpRange=0` there is no kill XP at all, yet `AIF`
  (:5394-:5411) grants abilities at hero levels 16/20/24 and `MaxHeroLevel` is 24; those levels are reachable only if the
  scripted `AddHeroXP` (15 sites) and `SetHeroXP` (9 sites) are not zeroed by the handicap.
- Residual: if the engine did scale scripted XP by the handicap, every scripted XP source would be zero; the port takes
  the kill-only reading above and records the Warsmash disagreement.

### engine-external:liquipedia-hero-experience
- URL: https://liquipedia.net/warcraft/Experience (read through api.php wikitext 2026-11-15 KST; WebFetch is blocked)
- Verbatim: "The experience needed to achieve a level is (Previous level's xp needed) + (100*Level)"
- Use: the stock defaults (A=1, B=100, C=0, table 200) reproduce it in `misc::tests`; the map's own table and A/B
  replace them through `GameplayConstants::need_hero_xp` (cumulative thresholds).

### engine-external:liquipedia-armor
- URL: https://liquipedia.net/warcraft/Armor (api.php wikitext, 2026-11-15 KST)
- Verbatim: "Reduction = armor * 0.06 / (1 + 0.06 * armor)"
- Verbatim: "Amplification = 2 - 0.94^armor"
- Use: `misc::armor_multiplier_with(armor, k)` with k = the map's `DefenseArmor` (0.02); the stock k = 0.06 reproduces the
  legacy curve (`misc::tests::stock_constants_reproduce_the_legacy_armour_curve`).
### Foundation checkpoint 14-C - hero XP engine semantics (Warsmash, commit f9e0aeed4be372d6016519d0e97b384aa873f374)

- URL: https://raw.githubusercontent.com/Retera/WarsmashModEngine/f9e0aeed4be372d6016519d0e97b384aa873f374/core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/abilities/hero/CAbilityHero.java
- Verbatim (setXp): "// In the original engine setXp is only called if the passed xp value > the" / "// hero's current xp." /
  "// setXp cannot be used to decrease the hero's xp or level." followed by `if (newXpVal > this.xp) {` `addXp(...)`.
- Verbatim (levelUpHero): `while ((this.heroLevel < gameplayConstants.getMaxHeroLevel())` ... `this.heroLevel++;` ...
  `simulation.unitGainLevelEvent(unit, showEffect);` (the level event fires once per level inside the loop).
- Use: `hero::HeroStats::raise_xp` (SetHeroXP raise-only; CQF :8210-:8211 with `AA<0` is therefore a no-op) and
  `EpisodeState::hero_add_xp_at` (AIF :5394-:5411 once per level crossed). Pin:
  `env::handler_tests::a_multi_level_gain_matches_the_stepwise_aif_and_set_hero_xp_never_lowers`.
- Caveat: Warsmash is a reimplementation; the setXp comment states the original engine's behaviour. jassdoc
  (commit 509c14dd) documents no semantics for `SetHeroXP` beyond its signature.
## Foundation checkpoint 15 (2026-11-15): spell layer

* `common.j` and `Blizzard.j`: jassdoc (lep/jassdoc) commit `97aa8c57c2d519eeda6cb09e34a599f76d34bcdd`,
  vendored at `rust/crates/or-ordr-core/vendor/common.j` (SHA256 `DDA830E2…5CA3`) and `Blizzard.j`
  (SHA256 `EF6DBC58…3632`). Used for native signatures and return types, constants
  (`ATTACK_TYPE_NORMAL = ConvertAttackType(0)`, jassdoc: "Spell-damage is `ATTACK_TYPE_NORMAL`";
  `DAMAGE_TYPE_NORMAL = ConvertDamageType(4)`, `DAMAGE_TYPE_UNIVERSAL = ConvertDamageType(26)`;
  `EVENT_PLAYER_UNIT_ATTACKED = ConvertPlayerUnitEvent(18)`) and the Blizzard.j bodies the map calls.
* JASS grammar and operator precedence: Warsmash `Jass.g4` (or < and < ==,!= < relational < +,- <
  *,/ < unary not/negation).
* Triggered damage and armour: Hive "WC3's Damage System" (hiveworkshop threads/wc3s-damage-system.279673)
  and Liquipedia "Damage Calculation": only `DAMAGE_TYPE_NORMAL` is reduced by armour; enhanced,
  universal and magic types ignore it. Conflict noted: compat `proc_amount` reduces enhanced damage;
  compat left unchanged.
* `UnitDamagePoint` damages every unit in the radius, allies included: Hive threads 206958, 33908,
  25534, 123000.
* Classic player constants for the VM (`GetBJMaxPlayers` 12, victim 13, extra 14, slots 16, passive 15,
  aggressive 12): the map's `war3map.w3i` is format 25 with editor version 0 (< 6060), i.e. a
  pre-1.29 player layout.
* Dummy inertness: `ewsp` base `weapsOn` 0 (CASC 3.0.1.24371 `Units/UnitWeapons.slk`, already
  registered for `unit::BASE_ATTACK_TYPE_ROWS`); `Aloc` (Locust) and `Avul` (Invulnerable) are the only
  own abilities accepted on a script-created dummy.

## Foundation checkpoint 16 citations (paid at checkpoint 17, 2026-11-15)

All line numbers are in the vendored jassdoc `common.j` (commit `97aa8c57…`).
* Locust exclusion from spatial enumeration: `GroupEnumUnitsInRect`: "Does not consider locust units.
  Locust units cannot be spatially enumerated." (:13170). `GroupEnumUnitsInRange` "Does not include:
  Hidden units; locust units, they cannot be spatially enumerated." (:13241). (`GroupEnumUnitsOfType`
  and `OfTypeCounted` do enumerate locust units, :13090/:13120; the map's handlers do not call them.)
* The same `GroupEnumUnitsInRange` note says "The origin of the unit must be within the area of the circle
  to be considered. The collision size of the unit does not matter", so the port's origin-distance test
  is the engine rule and the "collision radius not added" residual is withdrawn. It also documents
  the filter order (256x256 sectors, bottom-to-top, then left-to-right, reverse insertion order within a
  sector) and that dead units (corpses) are included. The port still offers bodies in world order with
  no corpses, so the order residual now reads "documented, not modelled".
* `GetRandomReal` (:21236): "The random number generator is a global, shared resource". It is the same
  generator as `GetRandomInt`. The port draws it from the episode RNG. The engine algorithm and seed are
  not documented in any registered source, so stream identity stays engine-approx (unverifiable).
* Timers: `TimerStart(whichTimer, timeout, periodic, handlerFunc)` (:12931) and the timer/trigger tick
  table above it. The port fires due callbacks in expiry order on the game clock. The tie order (start
  order) is not documented.
* Alliances: `SetPlayerAlliance(sourcePlayer, otherPlayer, setting, value)` (:12747) is directional
  (source's setting toward other). `IsUnitAlly`/`IsUnitEnemy` (:18560-:18566) carry no text beyond
  their signatures; the port reads `ALLIANCE_PASSIVE`, the same flag `SetPlayerAllianceStateAllyBJ`
  sets in Blizzard.j. Targets-allowed alliance is read from the caster owner's side (Warsmash
  `CUnit.canBeTargetedBy`: `sourcePlayer.hasAlliance(this.playerIndex, CAllianceType.PASSIVE)`).
* Hashtables: `InitHashtable`/`Save*`/`Load*` (:20657-) document no storage semantics beyond the
  255-table cap. The per-kind stores (integer, real, boolean, string, handle) are inferred from the
  API split (`HaveSavedInteger/Real/Boolean/String/Handle`, `RemoveSaved*` per kind; every handle type
  shares `HaveSavedHandle`/`RemoveSavedHandle`). Handle-id retention while a table still references a
  destroyed handle is engine-approx (no registered source).

## Foundation checkpoint 17 (2026-11-15): dummy casts

* Script start order: the map's `config` (players, teams and alliances, war3map-recovered.j
  :84090-) runs before `main`. `Noo` registers `koo` on a one-shot 0.02 s timer (:85366-:85368), which
  every episode starts after. `koo` allies `go` = `Player(4)` with each playing user and un-allies it
  from `Player(5)`/`Player(6)` (:57204-). `GetPlayerSlotState`/`GetPlayerController` answer from
  `config`'s `SetPlayerController` (:84125-) with the simulator's single user `Player(0)` (common.j
  `MAP_CONTROL_USER` 0, `PLAYER_SLOT_STATE_PLAYING` 1).
* Targets allowed: Hive "Targets Allowed - Categorized" (hiveworkshop threads 370653, fetched
  2026-11-15). Categories are ANDed and the flags within a category are ORed; an empty category takes
  its default (type ground|air|structure; alliance all; vulnerable; hero both; alive; organic and
  mechanical; suicidal both; ancient both). Friend = Allied | Player Units; Not-self = Enemy | Neutral
  | Allied | Player Units. Invulnerability comes from `Avul`. Warsmash treats `PLAYERUNITS` as
  must-own; that contradicts the Hive table and is not used.
* Ability fields: CASC 3.0.1.24371 `AbilityMetaData.slk` (`Htb1` = Awfb DataA, `Ufa1/2` = AUfa
  DataA/B, `Slo1/2` = Aslo DataA/B, `Blo1/2` = Ablo DataA/B, `adur` Dur, `ahdu` HeroDur, `amcs` Cost,
  `aran` Rng, `atar` targs, `abuf` BuffID, `alev` levels). Base values come from `AbilityData.slk`
  (`base_abilities.json`: Awfb code ANfb, Cost 75, DataA 100, Dur/HeroDur 2, Rng 800; AUfa 3 levels,
  DataA 45, DataB 3/5/7, Cost 40, Rng 800, buff BUfa; Ablo DataA .4, DataB .25, Dur/HeroDur 60, Cost
  40, Rng 600, buff Bblo; Aslo DataA .6, DataB .25, Dur 60, HeroDur 10, Cost 50, Rng 700, buff Bslo).
* Data meaning: koKR tooltips `OrcAbilityStrings.txt [Ablo]` :274 (DataA attack speed, DataB move
  speed), `HumanAbilityStrings.txt [Aslo]` :276 (DataA move, DataB attack reduction),
  `UndeadAbilityStrings.txt [AUfa]` :586 (DataA duration, DataB armour; Dur slows melee attackers),
  `NeutralAbilityStrings.txt [Amrf]` :1472 (Crow Form). Warsmash commit `f9e0aeed`:
  `CAbilityThunderBolt` (ANfb/Awfb: DataA damage, stun buff of Dur/HeroDur, missile at `amsp`) and
  `humanUnitActives.json` Aslo (`MVSPDPCT` -DataA, `ATKSPD` -DataB).
* Attack speed cap: Warsmash `CUnitAttack.java:186` clamps the summed bonus to [-0.9, 4]. The port
  applies it only while a dummy `Ablo` buff is active (residual: `A0VI`'s +5 alone is uncapped).
* Buff removal: common.j `UnitRemoveBuffs` (= `UnitRemoveBuffsEx(u, pos, neg, false, false, true, true,
  false)`, mental-model SQL). Buff polarity (stun/slow negative; bloodlust/frost armour positive) is
  engine-approx: no registered source tabulates it. A positive strip stays unmodelled.

## Foundation checkpoint 18 (2026-11-15): hero pools, hero natives, StringHash, start locations, presentation natives

- Hero life/mana: Warsmash `CAbilityHero.recalculateAllStats` (:385-:406) and `CUnit` (:1063, :1086) give max life += round(StrHitPointBonus x STR), max mana += IntManaBonus x INT, life regen += STR x StrRegenBonus, mana regen += INT x IntRegenBonus. The map's own `war3mapMisc.txt` (truth unpack) sets StrHitPointBonus=0, StrRegenBonus=0, IntManaBonus=0, IntRegenBonus=0.08 (AgiAttackSpeedBonus=0.01, StrAttackBonus=800, AgiDefenseBonus=0). `misc.rs` defaults (25, 0.05, 15, 0.05) are the engine's stock values, used only when the map does not override them. Engine-approx residual: an INT change is applied over the whole regen interval.
- CASC 3.0.1.24371 `Hvwd` base row: uhpm 100, uhpr 0.25, uhrt always, umpi 200, umpm 0, umpr 0.01.
- Unarmed parents (`UNARMED_PARENTS`): CASC UnitWeapons `uaen` is 0 for `hhou`, `hbla`, `hvlt`, `ewsp`, `ncp2` (1 for `hrif`), so a dummy on those parents without its own `uaen` cannot attack.
- `GetHeroStr`/`GetHeroAgi`/`GetHeroInt`/`GetHeroLevel` (common.j): read from the hero model; `includeBonuses=true` stays unsupported (item/aura bonuses not modelled).
- `StringHash`: SStrHash2 = upper-case a-z, '/' -> '\\', then Bob Jenkins lookup2 `hash(k,len,0)` (algorithm: Hive thread 213272); the empty string is 0. Vectors pinned from Hive thread 331097: "case" = 1865766789, "path/to" = -1197512958, "\"" = 633424007. Non-ASCII is unsupported (the multibyte rule changed in 1.30/1.31).
- `GetPlayerStartLocation`/`GetStartLocationX/Y/Loc` (common.j/jassdoc): read from the map's own `config` `DefineStartLocation`/`SetPlayerStartLocation`; an undefined index is unsupported.
- `GetSoundFileDuration` (jassdoc: @async): its only use (`DGo` :4183) feeds only `SetSoundDuration` (:4188/:4198), and the script has 0 `GetSoundDuration` calls, so the value cannot reach game state; it returns 0. The sound natives (`CreateSound`, `SetSound*`, `AttachSoundToUnit`, `StartSound`, `StopSound`, `KillSoundWhenDone`) are presentation no-ops.
- `GetLocalPlayer` (jassdoc: @async): the sim is a solo game of `Player(0)`, so it is `Player(0)`.
- `MathRound` (core): the engine's handling of an exact .5 is not evidenced, so an exact half is unsupported (rolled back), everything else rounds to nearest.
## Foundation checkpoint 22 (2026-11-15): unit events, body state, move speed

All citations are from the vendored engine library (`rust/crates/or-ordr-core/vendor/common.j`,
jassdoc commit 97aa8c57c2d519eeda6cb09e34a599f76d34bcdd) unless marked "map half". Each is answered
only under `spell::Caps::CP22`; the measured configuration (`Caps::PINNED`) answers none of them.

- `TriggerRegisterUnitEvent(trigger, unit, event)` :15715. The event fires for that one unit; the
  trigger's own conditions decide whether the actions run. All 22 map call sites are `call`
  statements, so the returned `event` handle is never read (`:4174`, `:7514`, `:7849`, `:10079`,
  `:12327`, `:12328`, `:34055`, `:34071`, ...).
- `GetEventDamage` :15724 and `GetEventDamageSource` :15731 (`@event EVENT_UNIT_DAMAGED`).
- `GetIssuedOrderId` :15185, `GetOrderPointX` :15203, `GetOrderTargetUnit` :15296 (`@event`
  `EVENT_PLAYER_UNIT_ISSUED_*`; the unit-event forms are the same getters).
- `GetOrderedUnit` :15068: "Same as `GetTriggerUnit` in this context."
- `GetTriggerPlayer` is **not** answered for a unit event: common.j/jassdoc document the getter for
  player-unit events, so the port returns null there rather than guess.
- `SetUnitUserData` :19426 with the doc at :19417-:19424: "Sets a single custom integer for a unit.
  ... This value is not used by any standard mechanisms in Warcraft III nor in the blizzard.j, so it
  is free to be harnessed." That sentence is the ground for storing it per world body without it
  being able to change a unit number. `GetUnitUserData` :19414.
- `SetUnitX` :16905 / `SetUnitY` :16920: "This is a low level call and ignores all pathing";
  "This does not cancel orders of the unit. `SetUnitPosition` does cancel orders." Hence the write is
  exact for a unit whose position the port owns (a script dummy) and refused for a world body, whose
  position is the episode's.
- `GetUnitMoveSpeed` :18439 - signature only, no behavioural note. The value therefore comes from
  the map's own data, and only where that data is complete (below).
- `GetUnitCurrentOrder` :19184 - signature only. The port answers it only for a script dummy, whose
  order it issued itself.
- `GetUnitPropWindow` :17079: "Returns a unit's propulsion window angle in radians." **Corrected at
  checkpoint 28** (this bullet read the .w3u field `ucpt` as the window and held the native back
  because `0.225` is not degrees): `ucpt` is a `UnitWeapons` timing, not the window. See the
  checkpoint-28 block at the end of this file for the field ids, the base rows and the answer.

### Map half (NOT engine-external): `war3map.w3u` / `war3map.w3a`

- `umvs` (Movement - Speed Base) is the type's own value in `war3map.w3u`: 522 for the line units and
  the handlers' own types, 300 for the wave units (the Step43 measurement), and absent for the stage
  bodies (`n000`, `n002`), which inherit a base SLK row the .w3x does not carry. `MapData::spell_move_speed`
  therefore answers `None` for a type without its own `umvs`, and `GetUnitMoveSpeed` rolls back.
- The six damage bases the checkpoint-18 list named, measured over `war3map.w3a`: `Awfb` 44 rows (40
  with `Htb1@1` 0 or absent), `AUin` 96 rows (every `Uin1@1` 0 - the inferno damage is scripted),
  `AUcs` 8, `ACfl` 3, `AOcl` 1, `ANfl` 0. Recorded in `rust/notes/SPELL_LAYER_20261115.md`
  checkpoint 22 with the per-row values; none is modelled yet.

## Foundation checkpoint 23 (2026-11-15): the trigger object, a dummy's lifecycle, ownership, camera presentation

Same sources as the checkpoint-22 block (`vendor/common.j`, jassdoc commit
97aa8c57c2d519eeda6cb09e34a599f76d34bcdd; `vendor/Blizzard.j`), each answered only under the matching
`spell::Caps` field, except the trigger group, which is a VM-level correction stated first.

- **The trigger object (VM-level, no `Caps` switch).** `TriggerAddAction` :15839 and
  `TriggerAddCondition` :15809 return `triggeraction` / `triggercondition`; the map stores both
  (`triggeraction array br` :1515, `triggercondition array uP` :1307) and passes them back to
  `TriggerRemoveAction` :15849 (:70256) and `TriggerRemoveCondition` :15814 (:25155, :36625).
  `DestroyTrigger` :13959 destroys the trigger's registrations with it. Before checkpoint 23 the add
  natives returned nothing, so the map's stored handles were null and the removals were no-ops.
  Identity is the value added (the code / the boolexpr handle); common.j allows the same function
  twice on one trigger (:15827) and this script does not do that, so no site can tell the difference.
- **A script dummy's lifecycle (`Caps::dummy_lifecycle`).** `KillUnit` :16810, `RemoveUnit` :16820
  (with the `ReplaceUnitBJ` note at :16814, "it's sometimes unsafe to remove hidden units" and the
  `KillUnit`-then-`RemoveUnit` workaround), `ShowUnit` :16825, `PauseUnit` :17887, `BlzPauseUnitEx`
  :28729 ("This does not update `IsUnitPaused` and keeps the command card visible").
  Answered only for a dummy the VM created. A world body keeps refusing all five: its death,
  removal, freeze and visibility are the episode's. The two consequences common.j states for a pause
  (:17879-:17884) - buffs/effects suspended, orders stored and fired on unpause - have nothing to act
  on in a dummy, whose cast the port makes instantaneous.
- **Ownership (`Caps::ownership`).** `IsUnitOwnedByPlayer` :18556 is the owner comparison
  `GetOwningPlayer(whichUnit) == whichPlayer`; both sides are the port's own values.
- **Camera noise and queued animation (`Caps::presentation`).** `CameraSetTargetNoise` :23900,
  `CameraSetSourceNoise` :23914 ("This will not affect the camera's target coordinates"),
  `CameraSetTargetNoiseEx` :23933, `CameraSetSourceNoiseEx` :23946, `QueueUnitAnimation` :17237.
  Blizzard.j wraps each camera call in `if GetLocalPlayer() == whichPlayer` to keep it off the wire
  (`CameraSetSourceNoiseForPlayer` :4045-:4052, `CameraSetEQNoiseForPlayer` :4069-:4081), i.e. it is
  the client's own view. **Map half:** the script holds no `GetCamera*` and no `GetUnitAnimation*`
  call, so no site can read one back; `QueueUnitAnimation` is the queued form of the
  `SetUnitAnimation` already accepted as presentation.
- **A dummy's fly height (`Caps::fly_height`).** `GetUnitFlyHeight` :17084, paired with the
  `SetUnitFlyHeight` already accepted. **Map half:** the map's only reads are the arc at `:13743`
  (`SetUnitFlyHeight(u, GetUnitFlyHeight(u) - k, 0)`) and `:13789-:13794`, all on script dummies; the
  dummy types carry `umvh` 30..150 with `umvt` `fly`, and the port starts a dummy at 0 rather than
  reading that row (recorded as a residual).

## Foundation checkpoint 24 (2026-11-15): the script's own stage body and its damage event

Same sources as the checkpoint-22/23 blocks (`vendor/common.j`, jassdoc commit
97aa8c57c2d519eeda6cb09e34a599f76d34bcdd; `vendor/Blizzard.j`), each answered only under the matching
`spell::Caps` field.

- **`GetPlayerController` (`Caps::player_controller`)** :18690, with `MAP_CONTROL_USER` 0 and
  `MAP_CONTROL_COMPUTER` 1 (common.j). The stage body's damage meter `b7F` branches on
  `GetPlayerController(GetOwningPlayer(GetEventDamageSource()))` (:36271, :36289), so the first
  handler the map itself registers on a body the port simulates needs this answer. **Map half:** the
  value is the map's own `SetPlayerController` writes in `config` (`:84125`-`:84134`); the port
  carries them on `VmState` instead of only in its initialisation host.
- **`CreateUnit` of a stage body (`Caps::stage_script`)** :16835 - no behavioural note beyond the
  signature. **Map half:** every one of the fourteen stage spawn functions creates its body with
  `CreateUnit(Player(5),$6e30..,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)` (`Z7F` :34048,
  `A1F` :4167, `T1F` :28083, `n5F` :61311, `f5F` :51201, `Y9Q` :33476, `vtQ` :74379, `VtQ` :31765,
  `ioQ` :55366, `Z8F` :34064, `W4F` :31796, `e4F` :49814, `C2F` :7507, `d2F` :38659), so the port
  lets that one call designate the body it is presenting. Every other `CreateUnit` keeps the
  inert-dummy rule.
- **`UnitAddAbility` :16725 / `SetUnitAbilityLevel` :16739 on a stage body**: the two literals are
  `A904` (:34051) and `A04Q` (:34052). The port answers them and leaves the body's presented level
  alone, because the map's `Rv` is what it is presented at (21 = `story::rv_level`); see the
  `Rv` finding in the notes for why stage k's engine value would be 21+k.
- **`TriggerRegisterUnitEvent` :15715** (already checkpoint 22) is what makes the stage's handler
  reachable: `Z7F` :34055 registers `EVENT_UNIT_DAMAGED` on the body it just created, with `MCt`
  (:81121 `set MCt=function b7F` inside `mrF`, called from `main` :81169) as the condition. The port
  fires that same registration (`roundcombat::spell_stage_damaged`) with `GetEventDamage` :15724 and
  `GetEventDamageSource` :15731.
- **Ordering.** The damage event precedes the damage in the engine (it is the hook that can modify
  the incoming amount), so the port fires the subscription before it applies the hit and hands the
  handler the body's pre-hit life. **Residual:** which side of the attack/defence multiplier the
  reported amount sits on is not established by any registered source; the only subscribed handler
  writes no unit number and emits no effect (measured), so no simulated number can depend on it.
- **Not modelled, recorded:** `TimerStart` on a timer the initialisation created. `KMo` :4152 hands
  out a timer from the `qr[]` pool that `uvF` :85886 filled during `main`, and the port's
  initialisation host allocates `CreateTimer` as an opaque handle, so the spawn's 1 s `eCt` tick
  (`j7F` :55646, `aY` only) does not run. Fixing it means making `main`'s timers real timer objects,
  which changes which handlers finish the 400-dispatch sample, so it needs its own measurement.

## Foundation checkpoint 25 (2026-11-15): the order-id natives, and JASS case sensitivity

### engine-external:jass-case-sensitive (decision record)

The checkpoint-24 `Rv` finding assumed JASS identifiers are case-insensitive, and therefore that the
decompiled script's `rv` (:640) and `Rv` (:641) are one variable in the engine. That premise is
wrong; this is the record of the check.

External sources (all read 2026-11-15):

* warcraft.wiki.gg `JASS` (https://warcraft.wiki.gg/wiki/JASS): "It has a syntax similar to Delphi,
  although, unlike that language, it is case sensitive."
* Vexorian, "An Introduction to Jass"
  (https://world-editor-tutorials.thehelper.net/tutorials/jassintro/): "It is time to say that JASS
  is case sensitive, so typing A is not the same as typing a."
* Hive Workshop thread 364579 ("Local Variables in GUI", post 2025-09-11): "The variables are
  case-sensitive, so `udg_myeffect` is different from `udg_MyEffect`."

**Map half (NOT engine-external — the map's own data), which is the decisive one here** because it
does not rest on any community statement:

* `war3map-recovered.j` declares 4,032 globals. Folding case, 1,327 names collide, and **630 of those
  collisions are pairs of different types**: `a` `boolean` vs `A` `hashtable`, `p` `boolean` vs `P`
  `integer`, `t` `hashtable` vs `T` `trigger`, `f` `boolean array` vs `F` `unit array`. One storage
  slot cannot hold a boolean and a hashtable, so the script's own declaration block requires
  case-sensitive resolution.
* The script's logic requires it too. `rv` is the stage counter (`set rv=rv+1` closes each of the 14
  spawn functions, :4178 ... :74390) and the round-35 defeat check reads it (:62255-:62291
  `if rv<=9` / `<=11` / `<=12` / `<=13`). `Rv` starts at 21 (:641; re-set by the difficulty blocks
  :5001, :5061, :5094, and 16 at :5129) and is the `A04Q` level every spawn body is given
  (`SetUnitAbilityLevel(R7F,$41303451,Rv)` :34052 and thirteen more sites). Merging the two would
  make the defeat check unreachable and give stage *k* level 21+*k*.

Consequence for the port: the parser's case-sensitive resolution is the engine's, `Rv` is 21 (16 on
nightmare) for every stage body, and that is what `story::rv_level` presents and
`story::stage_damage` scales by. No model changed at checkpoint 25 - the checkpoint-24 paragraph that
claimed otherwise is corrected in `rust/notes/SPELL_LAYER_20261115.md`, and
`spell::tests::globals_that_differ_only_in_case_are_different_globals` pins the property.

### The order-id family (`Caps::order_ids`)

Same sources as the earlier blocks (`vendor/common.j`, jassdoc commit
97aa8c57c2d519eeda6cb09e34a599f76d34bcdd; `vendor/Blizzard.j`):

* `OrderId` :1749 - "Returns an internal ID for the unit order string", with the engine-table
  example `OrderId("humanbuild") == 851995`; the encoding and its injectivity argument are
  checkpoint 21's (`engine-external:jassdoc-order-ids`).
* `String2OrderIdBJ` (`Blizzard.j` :7636-:7653) - the order id, else the unit id, else 0.
* `UnitId` :1777 - the FourCC encoding, which `UnitId2String(FourCC("hfoo")) --> "footman"`
  documents.
* `OrderId2String` :1772 and `UnitId2String` :1790 - both carry `@bug Always returns null after the
  game is loaded/if the game is a replay`, and `OrderId2String` adds "Not all order IDs have a
  corresponding text string. Returns empty string in this case." A dispatch runs after the map is
  loaded, so the empty string is the documented answer.
* `IssueImmediateOrderById` :19053, `IssuePointOrderById` :19083, `IssueTargetOrderById` :19103 -
  the order is looked up by id. The immediate form's own doc example is
  `IssueImmediateOrderById(barracks, FourCC("hfoo"))`, i.e. the same integer space also carries
  unit-type ids (the `String2OrderIdBJ` fallback), so the port decodes only the six ids its
  registered order table names and rolls back for every other id instead of inventing a name.

## Foundation checkpoint 26 (2026-11-15): a world body's current order, and its acquisition range

### engine-external:hive-getunitcurrentorder (decision record)

Sources read 2026-11-15:

* Hive Workshop thread 300401, "GetUnitCurrentOrder not detecting automated orders"
  (https://www.hiveworkshop.com/threads/getunitcurrentorder-not-detecting-automated-orders.300401/,
  posts 2017-10-27). Verbatim: "So I've noticed that if you right-click on a target and your unit
  begins to attack, the order that is caught it smart, rather than attack. Similarly, if the target
  was acquired automatically, the order id returned is 0, meaning there wasn't even an order event
  that fired. It's only after specifically telling the unit to attack by pressing the attack icon
  and clicking on a target that the order will return 851983, the order id for attack." And, after
  a test: "From my tests, attacking upon auto-acquisition returns 0 on the attacker."
  The thread's own test is this map's read shape exactly - a trigger on
  `EVENT_PLAYER_UNIT_ATTACKED` whose action is `BJDebugMsg(I2S(GetUnitCurrentOrder(GetAttacker())))`.
* Hive Workshop thread 84533, "Interesting discovery" (2008-05-24): "if you right click then its
  current order is smart", and, quoting the two natives, "the order of a unit that is not doing
  anything is orderid 0".
* XGM thread 243550, "Текущий приказ юнита" (2020-03-25): `GetUnitCurrentOrder` answers 0 when the
  unit does nothing, is dead or does not exist, and "if the unit is executing an order, it usually
  returns exactly that order".

Established: 0 is the answer for a unit attacking on acquisition and for a unit with no order; an
explicitly issued order answers its own id (`holdposition` 851993, `move` 851986, `attack` 851983,
`smart` 851971 - `engine-external:jassdoc-order-ids`).

Not established, and therefore refused rather than guessed: what a body answers **while it walks
under a player order** (the port's own army order), and what it answers after that order completes.
`WorldUnit::order = None` covers both - a read or an order write on such a body stays unmodelled.

### Map half (NOT engine-external - `war3map-recovered.j`)

* `fPt` (:5224-:5234) is the map's restore-the-previous-order helper, called at the end of the
  metamorphosis handlers after `IssueImmediateOrder(u,"metamorphosis")`:

  ```text
  function fPt takes unit VPt,unit HPt,integer BPt returns nothing
  local real dPt=GetUnitX(VPt)-GetUnitX(HPt)
  local real qPt=GetUnitY(VPt)-GetUnitY(HPt)
  set dPt=SquareRoot(dPt*dPt+qPt*qPt)
  set qPt=GetUnitAcquireRange(VPt)+200.
  if BPt==0 or dPt>qPt or BPt==OrderId("holdposition") then
  call IssueImmediateOrder(VPt,"holdposition")
  return
  endif
  if (not IsUnitType(HPt,UNIT_TYPE_DEAD))and GetWidgetLife(HPt)>.405 and BPt==OrderId("attack") or(BPt==OrderId("smart") and IsUnitEnemy(HPt,GetOwningPlayer(VPt))) then
  call IssueTargetOrder(VPt,"attack",HPt)
  return
  endif
  call IssueImmediateOrder(VPt,"holdposition")
  endfunction
  ```

* `VPt` is always the attacker: `:11075` `local integer fft=GetUnitCurrentOrder(lft)` -> `:11085
  fPt(lft,aft,fft)` and `:19436` `local integer Pbt=GetUnitCurrentOrder(ibt)` -> `:19440
  fPt(ibt,cbt,Pbt)` read `GetAttacker()` directly, and the instanced family stores the same read
  (`call dHF(as,10,GetUnitCurrentOrder(LoadUnitHandle(KR,0,as*$1f4)))`, ~65 sites) and passes it back
  through `LoadInteger(RR,0,as*$1f4+10)`.
* The map's own expectation versus the engine: the author wrote the `attack`/`smart` branches for
  what a *player-issued* attack answers, but every one of these handlers fires from an attack the
  engine acquired, so the engine answers 0 and `fPt`'s first branch (`holdposition`) is the one
  taken. The port follows the engine's answer, not the author's expectation.
* `GetUnitAcquireRange` (:5228) is the read on the next line. It is the script's only acquisition
  native - one read, and **no** `SetUnitAcquireRange` anywhere in the script - so it is a static
  per-type value.

### The acquisition-range value

* common.j :17065 carries the signature only; the field's meaning is the object-editor definition
  already registered in the Step43 block of this document: "Combat - Acquisition Range (Real) The
  range at which a unit/building/hero will automatically look for targets, and move or attack the
  target as necessary."
* The value is the type's `war3map.w3u` `uacq` when it overrides it, else the base row of its `w3u`
  parent (`unit.rs` `BASE_WEAPON_ROWS`, the installed Warcraft III 3.0.1.24371
  `Units/UnitWeapons.slk`, merged base -> `_Balance/Custom_V0` -> `_Balance/Custom_V1`; the same
  table Step43 quotes `hrif` acquire 600 from). Unlike `umvs`, that base row is in the port, so a
  type that overrides nothing still resolves.
* A parent whose row carries no `acquire` (a weaponless base such as `ewsp`, which is the parent of
  every script dummy) answers nothing: the read is unmodelled rather than guessed.

## Foundation checkpoint 27 (2026-11-15): the metamorphosis cast

### engine-external:metamorphosis-forms (decision record)

Sources read 2026-11-15:

* The field-name list of the vendored 1.31 JASS hints,
  https://github.com/Leginion/wc3-131-jass-hints-for-lua `common.lua` (fetched 2026-11-15,
  176,104 bytes), verbatim:

  ```text
  ABILITY_ILF_MORPHING_FLAGS = ConvertAbilityIntegerLevelField('Eme2')
  ABILITY_ILF_ALTERNATE_FORM_UNIT_EMEU = ConvertAbilityIntegerLevelField('Emeu')
  ABILITY_RLF_ALTITUDE_ADJUSTMENT_DURATION = ConvertAbilityRealLevelField('Eme3')
  ABILITY_RLF_LANDING_DELAY_TIME = ConvertAbilityRealLevelField('Eme4')
  ABILITY_RLF_ALTERNATE_FORM_HIT_POINT_BONUS = ConvertAbilityRealLevelField('Eme5')
  ABILITY_SLF_NORMAL_FORM_UNIT_EME1 = ConvertAbilityStringLevelField('Eme1')
  ```

  So `Eme1` is the row's **normal** form unit and `Emeu` its **alternate** form unit. Tasyen's
  `AbilityMetaData.slk` test table (https://www.hiveworkshop.com/pastebin/b2769ab71109c3634b3115937deaa34a.24187,
  2021-12-28) lists the same ids with the same meanings (`Eme1 | Normal Form`, `Eme2 | MorphFlags`,
  `Eme3 | Height Time`, `Eme4 | Landing Delay`, `Eme5 | Life Bonus`), and its row for `Emeu` is the
  second unit-code field of `AEme`. The field-id to editor-name mapping is therefore established;
  the *direction* a cast goes is not, and the map does not need it (see the map half below).
* Hive Workshop thread 351077, "Unit shapeshift but unit dies" (2023-09-29), Remixer quoting his
  own draft tutorial: "In order for transformation abilities to work the 'Alternate Form Unit' must
  have the ability. If the 'Normal Form Unit' has the ability, but the other unit form does not, the
  unit will die upon casting. Alternate Form Unit does not need the 'Normal Form Unit' to have the
  ability - it just works as a one-way-shape-shift only then." The map follows it: every one of its
  15 `AEme` rows is carried by the `Emeu` side, and the four whose `Eme1` side is a lowercase `h…`
  type (`A0OG`, `A0PS`, `A188`, `A1CE`) do not carry it there at all (`A188` is on `H0BV` = its
  `Emeu`@1 and not on `H08Y` = its `Eme1`@1).
* Hive Workshop threads 37025 ("Hero Shapeshifting", 2007-07-18: "when you set the duration to 0, it
  gives it a permanent duration, so it doesn't revert back to normal form after a minute"; "Go to
  Gameplay Constants and change Can Deactivate Metamorphosis to True"), 45306 ("Need helpl !",
  2007-12-22: "The Metamorphosis with 0 duration lasts forever"), 192263 ("Custom Druid
  Transformation", 2011-03-25: "metamorph with 0 duration will last until its reused"), 178232
  (2010-09-08) and 250693 (2014-04-16). Five separate posters over seven years give the same rule:
  **a `0` morph duration means the morph lasts until the ability is used again**, and a nonzero one
  is how long the morph lasts. 213249 (2012-03-16) settles the other half: the hero and normal
  durations are independent, not additive ("False. It's independent.").
* The take-off hold: 194259 (2011-04-26): "you should only set the hero duration to the duration of
  the morph that you like, the normal duration is the duration on which the transformation occurs
  ... Duration - Hero: 30.00 Duration - Normal: .3 --> The morph will last 30.00 seconds and will
  take .3 seconds to take effect", and 178232: "Duration - Hero: this is how long the transformation
  will last, set to 0 to last infinitely; Duration - Normal: this is the time it needs for the unit
  to transform". 285589 quotes the same reading from "The Warcraft III Weird Ability Guide"
  (darkwulfv): "Metamorphosis: The Duration - Normal field determines how long the user 'holds'
  until the morph takes place." So for `AEme`, `ahdu` is the morph's length and `adur` is the
  take-off hold - not the two audiences the field names suggest.
* common.j (vendored, jassdoc `97aa8c57`) documents the order's return: `IssueImmediateOrderById`
  (:19025-:19052): "Returns: true if basic requirements were met and the order was issued, false if
  order was not issued", and `IssueImmediateOrder` (:19025-:19030) is the string form. An order a
  unit has no ability for is therefore `false`, not a fault.

Established: an `AEme` row names two units (`Eme1` normal, `Emeu` alternate), its `ahdu` is the
morph's length with `0` meaning "until used again", its `adur` is the take-off hold, and the order
returns false when it cannot be issued.

Not established, and therefore refused rather than guessed: which side the cast swaps *to* (the port
swaps to the side the caster is not, which is both readings at once, and the map's own pair table is
symmetric - `Zco` :13080-:13106, `Co` :85544-:85550), what the engine does when a **non-hero** body
carries an `AEme` row (the port answers only hero-types, see below), and whether the engine copies a
unit's learned ability levels onto the new form (the port keeps the unit's own levels and adds the
form's own `uabi`, see the residual in the checkpoint-27 note).

### Map half (NOT engine-external - `war3map.w3a` / `w3u` / `war3map-recovered.j`)

* `war3map.w3a` holds 15 rows on the `AEme` base. All of them carry both form units and `adur@1` = 0
  (instant take-off); their `ahdu@1` is A188 6.0, A0ON 4.0, A12B/A0OC 3.5, A15F 7.0, A0BM 4.5,
  A0XH 2.5, A0ZS 6.2, A0OY 5.0, A14L 8.0, A1CE 15.0, A0OG 15.0, and 0.0 on A172/A0PS/A0K7 (a morph
  that lasts until it is used again). `A15F` costs 130 mana (`amcs@1`), the rest cost none.
* The map's own form table is symmetric and it is what the script itself uses to pair the forms:
  `call SaveInteger(Co,$48304256,0,$48303859)` (:85550, `H0BV` -> `H08Y`) and `Zco`
  (:13080-:13106) mapping each side to the other. Both sides of a pair carry the row's ability
  (`H08Y` is the one exception: it is the `Eme1` side of `A188`, and Remixer's rule is exactly why
  it does not need the ability).
* The cast sites are ten, and every one is `IssueImmediateOrder(u,"metamorphosis")` or the by-id
  form: :11084 (`F0t`), :19439 (`Lbt`), :25195 (`Qat`), :30869 (`UxF`), :52436 (`g6o`), :76829
  (`xPF`, four unit types), :5288, :25371, :64678, :70151. `fPt` (:5224) restores the order
  immediately after, which is the checkpoint-26 chain.
* What the counters are: `F0t` adds 1 mana per attack and casts at `GetUnitState(lft,MANA) == 150`
  (`umpm` 150), `Lbt` the same, `g6o` casts at `>= 130` (the row's own cost) and otherwise adds 1,
  `xPF` casts when `GetUnitState(BcF,LIFE) >= 95` and then writes life back to 1. `A188`'s carrier
  `H0BV` carries the row on its `Emeu` side, so `F0t`'s other branch (mana 0) is the one H08Y takes.

### The pause/unpause pair (why `PauseUnit`/`BlzPauseUnitEx` of a body still refuses)

The checkpoint-26 note deferred pausing "until the whole machine runs". Checked, and it still
refuses:

* The script has 132 `BlzPauseUnitEx` calls (68 `true`, 64 `false`) and 23 `PauseUnit` calls (13
  `true`, 10 `false`), and the pairs sit in **different phases of one instance machine**, not in one
  statement: `GX[as]==1` pauses (:6209) and `GX[as]==4` unpauses (:6238) with two `NdF`-scheduled
  phases between them, and the phase bodies create dummies, write fly heights and start region
  triggers - paths that can reach a native the port does not model.
* Because a dispatch and each timer callback are journaled whole, a pause that *lands* in a callback
  whose later native rolls back is dropped with it, but a pause that lands in one callback and whose
  unpause is in a *later* callback that rolls back would freeze the body for the rest of the
  episode. That is a number the port would invent, not a map rule (a paused lane row also stops
  walking, which the lane model would have to learn as a new claim).
* The measurement says this is not hypothetical: 27 handlers stop on `timer:BlzPauseUnitEx of a
  world unit` and 3 on `PauseUnit of a world unit`, and the four `xPF` bodies stop there *after*
  their metamorphosis cast now succeeds - i.e. the pause is inside the very cast machines this
  checkpoint opened. So the answer stays `Unsupported`, and the metamorphosis cast is complete
  without it.

## Foundation checkpoint 28 (2026-11-15): the prop window, and what a `MathRound` tie can reach

### The prop window: which field carries it, in which unit

- `common.j` (vendored, jassdoc commit 97aa8c57) :17073-:17079 `GetUnitPropWindow`: "Returns a unit's
  propulsion window angle in radians." :17014-:17037 `SetUnitPropWindow(u, newPropWindowAngle)`:
  "Sets a unit's propulsion window to the specified angle (in radians). The propulsion window
  determines at which facing angle difference to the target command's location (move, attack,
  patrol, smart) a unit will begin to move ... A propulsion window of 0 makes the unit unable to move
  at all. A propulsion window of 180 will force it to start moving as soon as the command is given
  ... In practice, this means that setting a unit's prop window to 0 will prevent it from attacking."
- `common.j` :17098-:17108 `GetUnitDefaultPropWindow`: "Returns a unit's default propulsion window
  angle **in degrees**", with jassdoc's own note: "This native is the odd case in the asymmetric prop
  window API, since the other prop window natives use radians."
- Blizzard.j :8380-:8390 `SetUnitPropWindowBJ(u, degrees)`: clamps to [1, 359] and calls
  `SetUnitPropWindow(u, angle * bj_DEGTORAD)`; `GetUnitPropWindowBJ` :8396 multiplies back by
  `bj_RADTODEG`. So the native pair is radians and the BJ pair degrees, on both sides.
- URL: https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87/tools/widgetizer/Input/UnitMetaData.slk
  (fetched 2026-11-15 KST, HTTP 200; the same mirror `unit.rs::BASE_WEAPON_ROWS` already
  cross-checks `UnitWeapons.slk` against). The field ids, read from that table's `ID`/`slk`/`field`
  columns: `uprw` -> `slk=UnitData`, `field=propWin` (the window); `ucpt` -> `slk=UnitWeapons`
  (a cast/weapon timing, `WESTRING_UEVAL_UCPT`), `ucbs` -> `slk=UnitWeapons`, `uacq` ->
  `slk=UnitWeapons`, `field=acquire`. This is what corrects checkpoints 22 and 23, which read
  `ucpt` as the prop window.
- URL: https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87/tools/widgetizer/Input/UnitData.slk
  (fetched 2026-11-15 KST, HTTP 200): the `propWin` column, 836 rows - 60 for 731, 61 for 76 (the
  `u`-prefixed undead units, `ushd` among them), 15 for 15, 30 for 13, 170 once. Values are degrees,
  which is what the BJ wrapper converts from. `crate::unit::BASE_PROP_WINDOW_ROWS` records the 16
  `w3u` parents this map uses: 60 for all but `ushd` 61.
- Map half: `war3map.w3u` `uprw` overrides are degrees too - 65 for 89 of the map's types, 180 for 3,
  1 for 1. A type without the field stands in its parent's `propWin`.
- The map's own use is a busy flag, not movement: all 8 reads are
  `GetUnitPropWindow(u)*bj_RADTODEG != 64.` (`:7749`, `:17235`, `:27600`, `:31079`, `:32920`,
  `:74553`, `:77516`, `:77572`; three of them on `GetTriggerUnit()`), and all 8 writes are
  `SetUnitPropWindowBJ(u,64.)` in the taken branch. A fresh body answers 60 (or 65, or 61), never
  64, so the first branch is "not busy yet".

### `MathRound`'s tie: what the port still cannot evidence, and why it answers anyway

- `common.j` (vendored) :12025-:12030: `constant native MathRound takes real r returns integer`, with
  only `@patch 1.32.0.14411` and `@pure` - no behaviour, no tie rule. jassdoc carries no note either.
  The engine's handling of an exact `.5` is therefore still **not evidenced**, which is why
  checkpoint 18 refused the tie.
- What makes the answer safe is the payload, not the rule: the script's six `MathRound` sites
  (`:16100`, `:16137`, `:32443`, `:35799`, `:53855`, `:74159`) each compute `K*255*.01`, clamp the
  result to 0..255 and pass it as the **alpha** of `SetUnitVertexColor`
  (`call SetUnitVertexColor(u,0,0,0,X)` / `,X)` with the row's other channels). Nothing in the script
  reads a vertex colour back, and the port models `SetUnitVertexColor` as a presentation no-op
  (checkpoint 18), so neither reading of a tie can move a simulated number. The port rounds a tie
  away from zero (the `R2I(r + 0.5)` / `R2I(r - 0.5)` idiom), and
  `spell::tests::the_math_round_sites_feed_only_the_vertex_colour` pins all six sites so a seventh,
  or one whose value reaches a number, fails the test rather than silently widening the claim.

## Step CP29 (2026-11-15 KST): default-value natives, and the level-carrying ability rows

### engine-external:get-unit-default — the `GetUnitDefault*` family

- `common.j` (vendored, jassdoc commit `97aa8c57c2d519eeda6cb09e34a599f76d34bcdd`) :17090
  `native GetUnitDefaultAcquireRange takes unit whichUnit returns real` - no doc comment, no note;
  only `@patch 1.00`. Next to it :17073-:17079 `GetUnitAcquireRange`/`GetUnitPropWindow` are the
  *current* value.
- The family's own documentation says what "default" means, on its sibling:
  :17098-:17108 `GetUnitDefaultPropWindow` "Returns a unit's default propulsion window angle in
  degrees" with the note "to reset a unit's prop window you need the explicit conversion, i.e.
  `SetUnitPropWindow(u, GetUnitDefaultPropWindow(u) * bj_DEGTORAD)`" - i.e. the default is the value
  a reset *returns to*, unaffected by the setter. :18444 makes the speed the same claim by
  construction: `constant native GetUnitDefaultMoveSpeed`.
- Community check: Hive thread 197142 ("[Snippet] Unit") stores `GetUnitDefaultAcquireRange`,
  `GetUnitDefaultMoveSpeed`, `GetUnitDefaultTurnSpeed` and `GetUnitDefaultFlyHeight` in one `run`
  method as "constant unit data", beside the mutable `range` operator that calls
  `SetUnitAcquireRange`.
- Map half: two reads, `:36777` `set TJt=GetUnitDefaultAcquireRange(GJt)` / `set XJt=R2I(TJt)-2` and
  `:74648` `set vJt=GetUnitDefaultAcquireRange(AJt)` / `set OJt=R2I(vJt)-Mto(3,5)`, both of a group
  member and both turned into a spawn-row index, and the script holds **no** `SetUnitAcquireRange`
  call. So for this map a body's current and default acquisition range are the same number, and the
  port answers the type's `uacq` (else its base weapon row) for both.

### engine-external:ability-level-rows — `A04P`, `A04R`, `A11S`

- `AbilityData.slk` + `AbilityMetaData.slk` (`theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/`,
  the mirror already registered in Step43):
  - base `AId1`, code `AIde`, comments `DefenseBonus (+1)`, `DataA1 = 1`; `AbilityMetaData` row
    `Idef` (`data = 1`, `useSpecific = AIde,AId1,...`). The map's `A04P` is that base with `alev` 41
    and `Idef` written at **every** level `0, -1, ... -40`; `A11S` is the same base with `alev` 46 and
    `Idef` written only at level 1 (`0`), so its levels 2..46 are the base row's and are **not
    established** here.
  - base `AIsr`, code `AIsr`, comments `Runed Bracers`, `DataA1 = 0`, `DataB1 = 0.33`; `AbilityMetaData`
    row `isr2` (`data = 2`, `useSpecific = AIsr`, `type = unreal`). The map's `A04R` is that base with
    `alev` 26 and `isr2` written `0, -0.01, ... -0.25`.
- Script half (each row's role is its level, read back with `GetUnitAbilityLevel`):
  `oUt` `:8094-:8100` adds `A04R` at level 1 when absent and then stacks it, and `:10151` reads the
  stack as `1+.01*(GetUnitAbilityLevel(kGF,$41303452)-1)`; `qEt` `:13056` adds `A11S` when absent
  (unless `$41393033` is carried) and stacks `+dEt`, with `Fyo` `:13058` computing
  `300000*(.79+.01*GetUnitAbilityLevel(...))`; `lXt` `:58798` and `Fgt` `:12605` stack `A04P` `+10`
  and branch on `GetUnitAbilityLevel(HXt,$41303450)-1==40`.
- What the port claims from this, and what it does not: the **level** (clamped to the row's `alev`
  from `war3map.w3a`) is recorded per body and answered by a later read; `A04M`'s and `A11S`'s writes
  also land on the lane row the port's damage model reads (`row.a04m`, `row.a11s`). The rows' own
  engine effects - `A04P`'s armour ladder, `A04R`'s `isr2` magic-damage ladder, and `A11S`'s Idef at
  levels 2..46 - are **not** applied, because a second armour term needs an established stacking
  rule the port has not registered and `A11S`'s upper levels are not in the map's data at all.
## Step CP30 (2026-11-15 KST): the targeted-as column, the inferno point cast, and the level natives

### engine-external:inferno — what an `AUin` cast does, field by field

Source: OpenWarcraft3's ability notes, `corepunch.github.io/open-realm` `games/warcraft-3/inferno/`
(fetched 2026-11-15, HTTP 200). It is a reimplementation note in the same role as the Warsmash
`CAbility*` sources this repository already cites, and it documents the retail data as authoritative
where the two disagree.

- Contract: TFT `AUin` is `CAbilityDreadLordInferno` (parent `ANin`, ROC), a **point-target** simple
  spell with no channel, whose blast is owned by a delayed impact thinker.
- Field meaning (the table the note gives, in `war3map.w3a` ids):
  - `Uin1` / `DataA` - impact damage;
  - `Uin2` / `DataB` - the summoned Infernal's timed life (**not** `Dur`);
  - `Uin3` / `DataC` - seconds of impact delay before the blast and the summon (0 = immediate, "no
    thinker");
  - `Dur` / `HeroDur` - the **stun** lengths, applied as the shared `Bstu` buff ("Storm Bolt /
    Volcano"), not as summon life;
  - `Area` - blast radius; `UnitID` - the summoned unit; `BuffID` (`BNin`) - the infernal's
    presentation buff and explicitly **not** the stun buff.
- Data flow: `S_InfernoLand` -> `S_SpellDamage(DataA) + Bstu(Dur/HeroDur) in Area` -> `S_SummonAt(
  UnitID, DataB) + BTLF`. "Missing UnitID logs and skips the summon; damage/stun still apply."
- Stock `ANin` L1: `DataA` 50, `DataB` 360, `DataC` 1, `Dur` 4, `HeroDur` 2, `Area` 250, cost 175,
  range 900. The CASC `AbilityData.slk` row (`AUin`: `Area1` 250, `Rng1` 900, `Dur1` 4, `HeroDur1` 2,
  `Cost1` 175, `DataA1` 50, `DataB1` 180, `DataC1` 1, `UnitID1` `ninf`, `BuffID1` `BNin`) agrees with
  it on every field the port reads.

Map half (`war3map.w3a`, `war3map-recovered.j` - **not** engine-external): all **96** `AUin` rows this
map ships set `Uin1` 0 (no damage), `Uin3` 0 (immediate), `Uin4` `h0C5` and `Uin2` 0.01 (a 0.01 s
summon), with `aare` 405..1100 and `adur` 0.2..3.5 (`ahdu` a tenth of it), and `abuf` `BPSE`. The
script's cast sites are all one shape: a `Player(4)` dummy created at the target point and ordered
`IssuePointOrderById(d,OrderId("dreadlordinferno"),x,y)` (`:7121`, `:9782`, `:9845`, ...). So the map
uses the ability as an area stun with no damage and no lasting summon, which is exactly the shape the
port models: the stun in `aare` for `adur`/`ahdu`, the inert `h0C5` summon with its timed life, and a
refusal when a row would need impact damage, a delay or a weapon-carrying summon.

### engine-external:ability-level-natives — `UnitRemoveAbility`, `IncUnitAbilityLevel`

- `common.j` :18739 `native UnitRemoveAbility takes unit whichUnit, integer abilityId returns
  boolean` - "true if the removal was successful (hero did have this ability before), false
  otherwise"; documented exceptions: building ability codes are treated as equivalent (`AHbu`/`ANbu`),
  and removing a non-interrupt ability while it is being cast can leave the caster unresponsive.
  Neither applies to the rows a handler removes here.
- `common.j` :17785 `native IncUnitAbilityLevel takes unit whichUnit, integer abilcode returns
  integer`, with `@bug IncUnitAbilityLevel can increase an abilities level to maxlevel+1` (:17774) and
  the level natives' own note that they "cannot be used to add/learn or remove/unlearn an ability"
  (:17788, on `SetUnitAbilityLevel`).
- The map's uses: `lXt` `:58822-:58823` / `Fgt` `:12620-:12621` add and immediately remove the
  `Abrf`-based pair `A0V2`/`A0V3` (the two forms of the `H0BX`/`H0BY` boss; **no** `bearform` order
  exists anywhere in the script), `IncUnitAbilityLevel(u,$41305638)` at `:13908` raises the `Aimp`
  row `A0V8` (`alev` 2) that five reads test with `==2`, and `SetUnitAbilityLevel` writes the
  write-only `A0V9` (`alev` 3) at `:12622`, `:58826`, `:58828`.

### The targeted-as column: `UnitData.slk` `targType`

- The row is the object editor's "Combat - Targeted As" (`war3map.w3u` `utar`), one of eight words
  over the table's 836 rows. Read from the installed CASC 3.0.1.24371 `Units/UnitData.slk`
  (`scratch/unitdata.slk`, column `targType`) and cross-checked against the public mirror
  `theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/UnitData.slk`: `ground` for `Hvwd` `ewsp`
  `hfoo` `hpea` `hrif` `ndog` `nfgo` `nfro` `nrac` `ogru` `otbk` `ushd`, `structure` for `hbla` `hhou`
  `hvlt` `ncp2` - the same dump whose `propWin` column checkpoint 28 already reads (and agrees with on
  all 16 parents).
- Why it matters: `targets_allow` (Hive 370653) reads the target's targ words, so a body whose type
  has none cannot be the target of any cast. Checkpoints 17-29 read the parent word from an inline
  list that omitted `Hvwd` - the hero base of every `H###` body - which is why `lXt`/`Fgt`'s
  `IssueTargetOrder(t,"frostarmor",<attacker>)` answered `target's targeted-as is unknown`.

## Foundation checkpoint 31 (2026-11-16): the berserk fields and the dummy aura rows

### engine-external:ability-data-rows (decision record)

Sources read 2026-11-16:

* The object-editor data sheet at the commit Step43 (story ability base metadata) already cites -
  https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk
  (fetched 2026-11-16, 828,697 bytes, kept at `scratch/cp31/AbilityData.slk`). Verbatim columns for
  the two rows this checkpoint reads:

  | alias | code | comments | levels | Area1 | DataA1 | DataB1 | DataC1 | Dur1 | HeroDur1 | BuffID1 | targs1 |
  |---|---|---|---|---|---|---|---|---|---|---|---|
  | `Absk` | `Absk` | `Beserk` | 1 | - | 0.2 | 0.5 | 0.5 | 12 | 12 | `Bbsk` | `_` |
  | `AOae` | `AOae` | `Chieftain - Endurance Aura` | 3 | 900 | 0.1 | 0.05 | - | 0 | 0 | `BOae` | `air,ground,friend,self,vuln,invu` |

* The field names, from the vendored 1.31 JASS hints this document already cites for `AEme`
  (`https://github.com/Leginion/wc3-131-jass-hints-for-lua` `common.lua`, fetched 2026-11-16, kept
  at `scratch/cp31/common.lua`), verbatim:

  ```text
  ABILITY_RLF_MOVEMENT_SPEED_INCREASE_BSK1 = ConvertAbilityRealLevelField('bsk1')
  ABILITY_RLF_ATTACK_SPEED_INCREASE_BSK2 = ConvertAbilityRealLevelField('bsk2')
  ABILITY_RLF_DAMAGE_TAKEN_INCREASE = ConvertAbilityRealLevelField('bsk3')
  ```

What this establishes: `Absk`'s `bsk1`/`bsk2`/`bsk3` are movement speed, attack speed and **damage
taken**, in that order, and the base row's numbers are 0.2 / 0.5 / 0.5 for 12 seconds with the buff
`Bbsk`; the `DataC1` 0.5 the port already holds as `episode::A11Z_DAMAGE_TAKEN` is therefore the
damage-taken field, not an unnamed slot. For `AOae`, the pair `DataA1`/`DataB1` is the movement and
attack-speed delta the wurstlang reference `episode.rs` cites names in that order, `Area1` 900 is the
base area, and `BuffID1` `BOae` the base buff.

What it does not: `AbilityMetaData.slk`'s per-ability `data` column (`Idef`, `Def*`, `bsk*`) is not
restated here; the A/B/C order is taken from the JASS hint names (BSK1/BSK2/BSK3) together with the
stock numbers, which agree row for row. The sheet's version is not labelled by the mirror (the same
caveat Step43 recorded).

### engine-external:stop-order

No new source: `engine-external:jassdoc-order-ids` already quotes the engine's own wording,
`Stop current action aka "stop", 851972`. Checkpoint 31's use is that "stop current action" is the
whole of what the order does - it cancels the unit's order and moves nothing - which is why a body's
recorded order becomes 0 (`Effect::Order` id 0) and a dummy's `GetUnitCurrentOrder` answers 0.

## Foundation checkpoint 32 (2026-11-16 KST): the range natives' collision term, and the attribute-bonus sources a map can hold

### engine-external:isunitinrange-collision

Sources read 2026-11-16:

* Hive "Disparity between AoE" (thread 311344, Dr Super Good, 2018-12-30), verbatim: "The unit in
  range of point function does factor in the passed unit's collision size when performing the test
  and hence can be used to perfectly emulate area of effect mechanics", and, in the same post, the w
  list of the three natives that do: `IsUnitInRange`, `IsUnitInRangeXY`, `IsUnitInRangeLoc`.
  https://www.hiveworkshop.com/threads/disparity-between-aoe.311344/
* Hive "[Trigger] Range Indicator! [Solved]" (thread 347895, 2023-03-03): the recipe given there is
  "Pick every unit in ((Your AOE value) + (Maximum Collision size in gameplayconstants))" and then
  filter with `if IsUnitInRangeLoc(GetEnumUnit(), udg_TempPoint, udg_Your_Aoe_Value) then`. That is
  a **loc**ation test whose radius is raised by the *enumerated* unit's collision size only - the
  posting's own summary says `IsUnitInRange` "accounts for the collision size of both units
  automatically" while the `Loc` form is called with `aoe + source collision`.
  https://www.hiveworkshop.com/threads/range-indicator-solved.347895/
* Hive "Size Of Units" (thread 216553, WaterKnight) and "IsUnitInRange performancewise" (thread
  235433, WaterKnight): "Those functions consider collision size." The same threads establish the
  contrast that matters here: `GroupEnumUnitsInRange`/`Pick every unit in range` do **not** (they
  test the unit's origin), which is the rule `docs/engine-external-evidence.md`'s checkpoint-16 note
  already records from jassdoc (":13241 The collision size of the unit does not matter").

What this establishes: `IsUnitInRangeLoc(whichUnit, whichLocation, distance)` is
`distance(origin(whichUnit), whichLocation) <= distance + collision(whichUnit)`. A location carries no
radius, so only the unit's own term enters; the two-unit form `IsUnitInRange` would add both.

What it does not: the engine's comparison is not quoted from a disassembly, and the boundary
(<= vs <) is not stated by any registered source. The port takes `<=`, the same inclusive reading its
`GroupEnumUnitsInRange` arm already uses, and the only two map sites test against 60 with a 30-unit
step, so a one-unit difference at the boundary cannot change which branch runs.

### The collision radius: `ucol` and `UnitBalance.slk` `collision`

* The object editor's "Collision Size" is `war3map.w3u` **`ucol`**: wurstscript `WurstStdlib2`
  `wurst/objediting/UnitObjEditing.wurst` spells the mapping out in code -
  `function setCollisionSize(real data)  def.setUnreal("ucol", data)`.
  https://github.com/wurstscript/WurstStdlib2/blob/master/wurst/objediting/UnitObjEditing.wurst
* OpenWarcraft3's WC3 data model names the row `UNIT_COLLISION` `ucol`: "collision radius for
  unit-vs-unit separation (e.g. Peasant=16)", and records that "TFT stores it in `UnitBalance.slk`".
  https://corepunch.github.io/open-realm/wc3-data-model/
* The stock value: CASC 3.0.1.24371 `Units/UnitBalance.slk` column `collision` (local extraction
  `scratch/UnitBalance.slk`, 836 rows). `hpea` reads 16 - the value the OpenWarcraft3 note prints for
  the Peasant - and the file agrees row for row with the committed `defType`/`def`, `HP`/`regenHP`/
  `regenType` and hero `STR`/`AGI`/`INT` tables (`unit::BASE_DEFENSE_ROWS`, `episode::spell_life`,
  `unit::BASE_HERO_ROWS`), which is what makes it the same dump. The 16 `w3u` parents read: `hbla`
  144, `hhou` 72, `hvlt` 50, `nfgo` 50, `Hvwd`/`hrif`/`ogru`/`otbk` 32, `hfoo` 31,
  `ewsp`/`hpea`/`ncp2`/`ndog`/`nfro`/`nrac`/`ushd` 16.
* What the map does with it: 1,386 of its 1,408 types write `ucol`, 1,015 of those 0 (every script
  dummy), 15 on its lane and army bodies, 12 on `h026`/`h03J`/`h07M`/`h081`/`h0BW` and 31 on
  `h09S`/`e0K0`. The two `IsUnitInRangeLoc` sites (`Fht` :12746, `Interp` :54049) test `e032`, whose
  own `ucol` is 0, so the collision term is modelled but does not move either answer.
* What it does not: the 22 types whose row leaves `ucol` alone and whose parent is not one of the 16
  bases (the in-place standard rows, `hpea` among them) have no radius here; a read of one rolls back
  rather than borrowing a stock number the repository does not carry.

### engine-external:no-attribute-bonus-source (decision record)

`GetHeroStr`/`GetHeroAgi`/`GetHeroInt(u, includeBonuses)` adds the attribute bonuses of the hero's
items, abilities and buffs to the base attribute. This map has no such source, and the checkpoint's
test (`spell::tests::no_source_in_the_map_adds_a_hero_attribute_bonus`) pins all three routes over
the map's own files:

* **Items** - none of the 15 `war3map.w3t` rows sets an attribute field (`Istr`/`Iagi`/`Iint`), and all
  15 derive from the charge-counter `soul` row whose base row the Step43 decode already records
  ("uses '-', usable 0, abilList '_'", `audit.rs`'s I009 entry).
* **Abilities** - no `war3map.w3a` row derives from an attribute-bonus base. The bases are the
  `AbilityData.slk` comments: `AIa1`/`AIa3`/`AIa4`/`AIa6` "AgilityBonus", `AIam` "AgilityMod",
  `AIaz`/`AIgm`, `AIi1`/`AIi3`/`AIi4`/`AIi6` "IntelligenceBonus", `AIim`, `AInm`/`AIs1`/`AIs3`/
  `AIs4`/`AIs6`/`AIsm` "StrengthMod", `AItm`, and `Aamk` "Attribute Modifier Skill" (`DataA/B/C` 3,
  6, 9, 12 by level, the same value in all three slots).
* **Script** - the script calls no `SetHeroStr`/`SetHeroAgi`/`SetHeroInt`. It does call
  `ModifyHeroStat` 24 times, but those set (or add to) the **base** attributes - `SET` from another
  hero at `:13154-:13156`, `:21883-:21885`, `:28833-:28835`, `:37956-:37958`, `:53974-:53976`,
  `:70069-:70071`, `:76881-:76883`, and `AIF`'s `ADD 10` at `:5402-:5404` - which both forms of the
  read see.

What it does not: a bonus an engine-granted source could add outside the map's own files (an item
handed out by an engine system, a buff from an engine ability) is not excluded by a file scan. The
port gives a body no inventory and casts no engine buff, so the term it can establish is 0; that is
recorded as the checkpoint's residual rather than as an engine guarantee.

### engine-external:order-only-ability (decision record)

`AHtb` and `AUcs` are the engine's own actives: CASC 3.0.1.24371 `AbilityData.slk` comments
"Mountain King - Thunder Bolt" and "Dreadlord - Carrion Swarm" (`scratch/cp31/AbilityData.slk`, the
sheet `engine-external:ability-data-rows` already registers). Both are instant-cast actives
(`Cast1` 0) whose whole payload is their blast (`Htb1` damage + `Dur`/`HeroDur` stun for `AHtb`;
`Ucs1` damage in `aare` over `Ucs3` distance for `AUcs`), with no auto-cast or aura behaviour, so a
unit that carries one does nothing until it is ordered. The map's carriers are `e01J`
(`uabi` `A0MN,A0TP`: an `AHtb` row with `Htb1` 0 and a 2 s stun, and an `AUcs` row with `Ucs1` 6000 in
`aare` 250 over 1,050), `e01H` (`A0MO`, `AHtb`), `e0EU` (`A0EU`, `AHtb`) and `e0HU` (`A0SI`, `AUcs`),
all `ewsp` children with `ucol` 0 that the script places as effect dummies. The script orders one in
ten places - `carrionswarm` at `:16806`, `:19376`, `:26269`, `:49303` and `:55348` (`ioF`, the one
on-attack site), `thunderbolt` at `:21310`, `:21397`, `:27458`, `:38415` and `:49664` - and the port
refuses every one of those orders instead of answering `false`, which is what keeps it from dropping
a 6000-damage wave or a 2 s stun while telling the script the cast happened. Four of the ten are
reached inside the measured on-attack sample (`IssueTargetOrder thunderbolt` twice, and once each in
a timer).

What it does not: the wave's geometry (a 1,050-long widening line, `aare` 250 to `Ucs4` 375) has no
registered engine source, so the cast's damage is not modelled - only its refusal - and `AHtb`'s
stun is refused on the same ground rather than modelled as the zero-damage stun the `Awfb` arm
already knows, because that arm's shape is a *unit-target* cast the port admits only for the rows it
has established.

### engine-external:null-location-is-origin

A `location` handle that holds no object reads as the map origin, not as a fault. Hive "What can
remove your location without you even knowing of it?" (thread 274152), Dr Super Good: "null is a
valid value and will be returned by many natives when a reasonable location is not possible (eg the
position of a null unit). For robustness most natives treat null as a location of (0,0) which is
usually the middle of the playfield." The same post separates the *variable* case that does abort a
thread ("you never initialize it (only applies to arrays as non-array variables cause a thread crash
in this case)") from the handle case that does not.

What the port takes from it:

* `GetLocationX(null)` and `GetLocationY(null)` answer `0.0`. That is what makes the map's own
  machine-store reads work: `AngleBetweenPoints` (`Blizzard.j` :3050) and `DistanceBetweenPoints`
  (:3059) call those two on the `ZR` slots a stage did not write (`oGt` :62789, `UxF` :30585,
  `cxF` :38605), and the port's earlier refusal was its own gap rather than the script's.
* `GetUnitLoc(null)` answers a null location - the post's own example ("the position of a null
  unit").
* `IsUnitInRangeLoc(u, null, distance)` tests against `(0,0)` for the same reason.

What it does not: the post says "most natives", not which ones, so `CreateUnitAtLoc(..., null, ...)`
keeps refusing. Placing a dummy at the origin is a number the port would be inventing; a *read* of
`(0,0)` is the one the citation names. The map has three such creations in the remaining handlers
(`mEF` :60497, `pjo` :24631, `Ogo` :38063) and they stay recorded as residuals.

#### Checkpoint 36 extension: the creation keeps the unit

A second Hive thread answers the creation half. Thread 352045 ("Why are these triggers spawning the
Orcs in the center of the map?", 2023-12-27) is a spawn trigger creating units at `Center of
BaseOrcSpawn` where that region variable was never set: the units appear in the map's centre anyway.
Uncle: "Then when you attempt to create a Unit at a Point that doesn't exist (the center of a
non-existent region) it'll instead default to the center of the map. **This is a safety precaution
that ensures that you always Create the unit even if you fail to provide a valid Point to create it
at**." Gnuoy, same thread: "Not sure I fully understand the problem but if it's in the middle of the
map then the point variable is null." The asker reproduced it on the latest patch, and the responder
who tested the surrounding trigger shape confirmed region arrays themselves work - so the observed
centre-of-map placement is the null point, not a broken trigger.

What the port takes from it: `CreateUnitAtLoc(p, id, null, face)` **creates the unit**, at the same
`(0,0)` a null location reads as above, so the two citations agree on one point. Under
`Caps::null_create` (checkpoint 36) the four sites this map reaches (`mEF` :60497, `pjo` :24631,
`Ogo` :38063, `S8o` :27180's later branch) answer that way, and the note records the residual that
"the centre of the map" is the engine's own words rather than a coordinate: this map's terrain is
193x193 tiles whose left/bottom edges are `(-12800, -13312)`, so its geometric centre is
`(-448, -1216)` and the origin is 1,296 units from it, inside the same playfield. No sampled
dispatch reads the position of a dummy created this way.

### engine-external:player-state-store

`GetPlayerState`/`SetPlayerState` are the engine's per-player counters, and common.j fixes the two
the port owns: `PLAYER_STATE_RESOURCE_GOLD = ConvertPlayerState(1)` (:3366) and
`PLAYER_STATE_RESOURCE_LUMBER = ConvertPlayerState(2)` (:3371), `ConvertPlayerState` being an
identity (:13008). A counter nothing wrote reads 0 - the same "unset means the type's zero" rule the
port already applies to an unsaved hashtable key (`LoadInteger` of a missing key is 0, jassdoc
common.j).

`PLAYER_STATE_RESOURCE_FOOD_USED` (:3386, `ConvertPlayerState(5)`) is a *derived* number, not a
counter: the engine recomputes it from the units a player owns (common.j :17833 spells the same
identity for a revive: "PLAYER_STATE_RESOURCE_FOOD_USED + unit's food cost"). The map reads it 142
times, always as a depth (`:6248` `if GetPlayerState(...,FOOD_USED)<4 then`), so a store seeded at 0
would answer every one of those tests wrongly. It stays refused, and so does every other state the
script names (`PLAYER_STATE_GOLD_GATHERED` in `b9o` :36400 is the one other).

What the port does with a write: the value lands in the VM's store (so a later read in the same
dispatch sees it, and a rollback restores it) and comes back as `Effect::PlayerState`. The episode
mirrors it on the purse it owns - `Player(0)`, the army's owner - and presents that purse into the
store before every dispatch, so a `GetPlayerState` of player 0's gold is the episode's gold and not
a second, drifting counter.

### engine-external:order-only-ability (checkpoint 33 extension)

Two more bases are order-only in the same sense as `AHtb`/`AUcs`: `Ainf` and `Arej`, CASC
3.0.1.24371 `AbilityData.slk` comments "Inner Fire" and "Rejuvination" (`scratch/cp31/AbilityData.slk`).
Both are unit-target actives (`X11` 1 = normal target) whose payload is their buff (`B02D` on the
map's `A0PW` row with `Inf1` 0.35 and `adur` 11; a heal over time for `A0PU`), with no aura behaviour,
so a unit carrying one does nothing until it is ordered. The map orders them - `innerfire` at
`:25368`, `:50956`, `:50959`, `:50962`, `:64675`, `rejuvination` at `:35980`, `:35983`, `:35986`,
`:77391` - and the port refuses each of those orders instead of answering `false`, the checkpoint-32
rule. What is different is *how the row arrives*: `jko` (:21549-:21555) and `DJF` (:18183-:18188)
create the map's per-player helper `h068` and add the rows with `UnitAddAbility`, so the row is a
runtime write on a dummy rather than part of a `uabi` kit. That write is admitted; the row's own
effect stays unmodelled with the order that would carry it.

One residual the two rows share with the four castable bases: auto-cast. Inner Fire and Frost Armor
are both auto-castable in the engine, and the port has never modelled auto-cast for any base
(`Awfb`/`AUfa`/`Ablo`/`Aslo` are answered only as ordered casts, checkpoint 17). A dummy that stands
for a second holding one could in principle fire it on its own; the port drops that, as it always
has.

> Windows workspace note (checkpoint 33): the Fast Test (self-hosted) runner cannot build the
> workspace (`cargo test --workspace`) today - `wgpu-hal` 29.0.4 fails to compile against the
> windows crate versions `gpu-allocator` 0.28 resolves on that host (`dx12/suballocation.rs:83`,
> `ID3D12Device`/`ID3D12Heap` trait bounds), an upstream dependency conflict of the
> `or-ordr-mlp` lane, not of this checkpoint. The checkpoint's own measurement is `or-ordr-core`
> (56 passed / 0 failed / 12 ignored under `spell::`, plus the rest of the crate through the CI
> workflow's full run). The final gate is the Ubuntu `CI` workflow, which builds the whole
> workspace on the pinned 1.93.1 toolchain.

## Foundation checkpoint 34 (2026-11-16): the parent's `spd` row, a dummy's speed write, and the charges of no item

Same sources as the checkpoint-33 block (`vendor/common.j`, jassdoc commit
97aa8c57c2d519eeda6cb09e34a599f76d34bcdd; CASC 3.0.1.24371 `Units/UnitBalance.slk`, local extraction
`scratch/UnitBalance.slk`), each answered only under `spell::Caps::CP34`; the measured configuration
(`Caps::CP33` at authoring time) answers none of them.

- `GetUnitMoveSpeed` :18439 with the **base row** behind it. Hive "Movement Speed Issues" (thread
  256128, Ezekiel12) names the composition the engine runs: "ms = (base + x + flatBonus) * (1 +
  percentageBonus...) ... base: spd value in the object editor ... `GetUnitDefaultMoveSpeed` returns
  base, `GetUnitMoveSpeed` returns ms, `SetUnitMoveSpeed` with parameter y sets x to (y - base)".
  A body that carries no slow and no write reads its base - and a type that leaves
  `war3map.w3u` `umvs` alone stands in its parent's `UnitBalance.slk` `spd` column
  (`scratch/UnitBalance.slk`, column `spd`): `Hvwd`/`ushd` 350, `ewsp`/`hfoo`/`hrif`/`ogru`/`otbk`
  270, `hpea`/`ndog` 190, `nfro`/`nrac` 100. Five rows store **no number** - `hbla`, `hhou`, `hvlt`,
  `ncp2`, `nfgo`, each `isbldg 1` - and the port answers those 0.0: a building cannot move, a unit
  moves only above speed 0 (Hive "Forbidding movement to a unit", thread 160119, Berb: "A unit will
  only be allowed to move if its movement speed is above 0"), and Hive 256128's "Exceptions are units
  with base 0" is exactly that row. `rust/crates/or-ordr-core/src/unit.rs` `BASE_SPEED_ROWS`.
- `SetUnitMoveSpeed` :17006 (no doc comment in jassdoc beyond the note above): the engine keeps the
  write as the `x` term over the base. All five map sites (`CFF` :7955-:7991) write effect dummies
  they created lines earlier, and all nine `GetUnitMoveSpeed` sites read a world body (pinned by
  `spell::tests::every_move_speed_read_site_targets_a_world_body`), so a dummy's speed write is
  accepted and read by nothing. A world body's write stays refused: the port does not hold the
  episode's movement, and no map site asks for one.
- `GetItemCharges` :16634 / `SetItemCharges` :16641 (no behavioural note in jassdoc; jassdoc issue
  220 records that setting a perishable item's charges to 0 destroys it - none of the map's counter
  items is perishable). The engine's reading of a **null** item is the load-bearing one here: the
  map's per-player counters are items (`st`/`on`/`KN`/`mn`/`Yp`, created by `CreateItem` in the
  exchange handlers, :7556, :25831, :54910, :5630, :66300) and no sampled dispatch has run one of
  those sites, so the read a dispatch makes is the charge of no item. Hive "Zero Item Charges"
  (thread 352363), Nichilus: the GUI read "will be evaluated as '(Charges remaining in (No item))'
  which will evaluate as 0". The port answers `GetItemCharges(null)` 0 and makes
  `SetItemCharges(null, n)` a no-op; a read or write of an item the port actually holds refuses
  until `CreateItem` itself is a dispatch answer (it is not one today, and the census never names
  it). The same thread also records the created-item reading: "items with unlimited charges will
  also return zero".

## Foundation checkpoint 35 (2026-11-16): a player's tech levels, and the `AHtb` bolt

Same sources as the checkpoint-33/34 blocks (`vendor/common.j`, jassdoc commit
97aa8c57c2d519eeda6cb09e34a599f76d34bcdd; CASC 3.0.1.24371 `AbilityData.slk`, local extraction
`scratch/cp31/AbilityData.slk`), each answered only under `spell::Caps::CP35`; the measured
configuration (`Caps::CP34` at authoring time) answers none of them.

### engine-external:tech-levels — the `GetPlayerTech*` family

- common.j :19733 `GetPlayerTechCount` with the whole of its documentation (:19699-:19726): "Returns
  level of player's tech. This can be an upgrade, a unit type or an equivalent as selected in tech
  requirement fields. - For an upgrade: returns player's upgrade level, or 0 if the player has not
  researched the upgrade at all. - For unit type: returns amount of units of this type (or their
  type equivalents) under player's control." `specificonly` "true: only exact matches are
  considered / false: also counts dependency equivalents", the equivalents being the upgrade's
  "Techtree - Dependency Equivalents" `udep` (:19724-:19729).
- common.j :19698 `GetPlayerTechResearched` - the same lookup as a boolean: "returns boolean" with
  the note "For explanation of specificonly see GetPlayerTechCount", and a declaration with no
  other behavioural note. Two independent implementations read it as "level > 0": Blizzard's own
  `Blizzard.j` :725-:735 (`InitSummonableCaps`) tests `if (not GetPlayerTechResearched(Player(index),
  'Rhrt', true))` before capping a unit type, and the clean-room reimplementation `open-realm`
  (`corepunch/open-realm`, `games/warcraft-3/game/tests/t_jass_map.c`,
  `player_technology_roundtrip_uses_declared_types`) asserts it over one store:
  `SetPlayerTechResearched(Player(0), 123456, 1)` then `AddPlayerTechResearched(..., 1)` answers
  `GetPlayerTechResearched(..., true)` true and `GetPlayerTechCount(..., true) == 2`, and
  `SetPlayerTechResearched(..., 0)` makes `not GetPlayerTechResearched(..., false)`.
- common.j :19692 `SetPlayerTechResearched` (no doc comment beyond the patch line) and :19687
  `AddPlayerTechResearched` ("adds the number of levels to the current research level").
- What the port takes from it: the level of an upgrade **is** the player's stored research level, a
  level nothing granted is 0, and `GetPlayerTechResearched` is `level > 0` over the same store. Every
  map row of the `war3map.w3q` table is an upgrade with no `udep` at all (pinned by
  `spell::tests::no_upgrade_in_the_map_has_dependency_equivalents`), so `specificonly` cannot change
  an answer in this map. A rawcode that is not one of the table's 110 upgrades keeps refusing: for a
  unit type the native counts units, which the port does not hold (no building is created by the
  script and the lane/stage bodies are the episode's own).

### engine-external:thunderbolt-rows — the `AHtb` unit-target cast

- CASC 3.0.1.24371 `AbilityData.slk` `AHtb`: comment "Mountain King - Thunder Bolt", `Cast1` 0
  (instant cast, no auto-cast and no aura), level-1 `targs` "air,ground,debris,enemy,neutral,organic",
  `Dur1` 5 / `HeroDur1` 3, `Cool1` 9, `Cost1` 75, `Rng1` 600, `DataA1` 100 ("Thunder Bolt" damage) and
  `Buff1` `BPSE` - a stock buff this map never defines (`war3map.w3h` has no `BPSE`) and the script
  never names (0 mentions of the rawcode). Level 2 and 3 repeat the same numbers with `DataA1`
  225/350.
- The map defines 17 `AHtb` rows, and 12 of them zero the damage: `A0MN` (`e01J`'s row) `Htb1` 0 with
  `adur` 2.0/`ahdu` 1.0, `A0EU` (`e01T`) the same, `A0UE` 0 with 3.0/1.5, `A202`/`A201` 0 with 3.0,
  `A118` 0 with 1.5/1.5, `A0FG` 0 with 1.5/0.75, `A0ZR` 0 with 2.5/2.5, `A0YR` 0 with 1.0/1.0,
  `A13A`/`A0LQ` 0 with a 0.01 s stun, and `A081` 0 with no stun at all (`adur` 0). Where the damage is
  0 the whole payload
  is the stun, which is the `Awfb` shape the port already models (`Firebolt`'s "damage must be 0,
  then a `Dur`/`HeroDur` stun"), and the buff the row would name is the base's `BPSE` - the stock
  buff the inferno block above already declines to claim as a stun id - so the port lands the
  unnamed stun (id 0) for `adur`/`ahdu` seconds. A row that carries damage keeps refusing: `A0MO`
  (`e01H`) writes `Htb1` 1.0, `A0DR` 1.0, `A0EQ` 10000, and `A0DT`/`A0BS` leave the base's 100 while
  naming their own `atar`/`abuf`; dropping a damage number is what the port's own rule forbids, and
  an ability's damage typing has no registered source.
- What it does **not** take: the `AUcs` wave. The map's 8 rows all carry a channel - `A0TP` 6000 in
  `aare` 250 widening to `Ucs4` 375 over `Ucs3` 1,050, `A0ES` 850, `A0VS` 150, `A08D` 600, `A07K`
  8000, `A0H1` 0 with a 70,000,000 cap, `A0SI` 0, `A07J` 0 with only `atar` `ground` - whose geometry
  (a widening line from the caster toward the ordered point) and whose damage typing (spell damage
  against `Def5`, the same term `audit.rs` records as unmodelled for every ability-damage source)
  have no registered source, so a cast stays refused exactly as checkpoint 32 recorded. The zero-
  damage rows would be the only ones whose payload is nothing, but no map site orders one: the five
  `carrionswarm` sites (`:16806`, `:19376`, `:26269`, `:49303`, `:55348`) name `A0ES` 850, `A0VS` 150,
  `A08D` 600, `A0H1` 0/70,000,000 and `A0TP` 6000. Only the bolt is modelled.

### engine-external:unit-visibility (decision record)

No new source: the answer rests on the **absence** of a reader, not on an engine citation. The port
answers `ShowUnit` of a world body with nothing stored under `Caps::body_show` (checkpoint 36) because
(a) the port holds no visibility state for any unit - a `WorldUnit` has life, mana, position, facing,
abilities, buffs and an order, and no visibility flag - and (b) the map's script never asks for one:
`IsUnitHidden`, `IsUnitVisible`, `IsUnitDetected`, `IsUnitFogged` and `IsVisibleToPlayer` appear **0**
times in `war3map-recovered.j`, pinned by `spell::tests::no_site_reads_a_units_visibility`. The
citation for the *call* itself is common.j :16825 (`ShowUnit`), and the map's own use is the pair
`BlzPauseUnitEx(body,true)` + `ShowUnit(body,false)` at `:54367`-`:54368` with the re-show at
`:54392` - the same "take the body off the field while a spell's animation owns it" shape checkpoint
29 accepted for the pause.

What the port does **not** take: the engine's own consequences of hiding (a hidden unit is not seen,
is not selected and stops being attacked). Those are unmodelled rather than denied - every site that
hides a body either kills it, removes it or shows it again, and a body's death still refuses
(`KillUnit of a world unit`). A future checkpoint that needs the consequence would have to model a
visibility flag and its targeting effect, and this record is what would have to be reopened.

The same shape covers a body's facing write (`Caps::body_facing`, `Effect::Facing`): `SetUnitFacing`
is common.j :16963 and `SetUnitFacingTimed` :17001, and the value the engine keeps is the one the port
now carries per body key - no new citation is needed because the native's own answer is the value
written, which `GetUnitFacing` (:18434) reads back.

### engine-external:unit-motion — `SetUnitX`/`SetUnitY` of a body (checkpoint 37)

- common.j :16905 `native SetUnitX takes unit whichUnit, real newX returns nothing`, whose block
  (:16843-:16845) reads "Sets unit's X map coordinate. This is a low level call and ignores all
  pathing (until unit moves again or is issued a movement order)." :16920 is the same for `newY`, and
  the block's own note (:16852) separates it from the pathing-aware sibling: "This does not cancel
  orders of the unit. `SetUnitPosition` does cancel orders."
- Established: the unit is at the new coordinate afterwards - "ignores all pathing (until unit moves
  again or is issued a movement order)" describes a placement, not a walk - so the write is motion,
  not presentation, and the port's own walk continues from the new point.
- What the port does with it (checkpoint 37, `Caps::body_motion`): an **army body**'s coordinate is
  a two-number station the port already owns (`crate::unit::Attacker::position`, the point
  `spell_world` presents and the walk continues from), so the write lands there and comes back as
  `Effect::Position`; the episode moves the station and the next dispatch presents it. A **lane
  row**'s position is a one-number track (`LaneRow::position` -> `pos_at`), and the **stage body**
  stands at the layer's own point, so neither takes an arbitrary (x, y): both keep refusing, and the
  refusal names which body it was. Nothing outside common.j is claimed, and the port models no
  pathing or collision, so the block's "until unit moves again" is the engine's own resume point
  rather than a number the port holds.

### engine-external:unit-facing-immediate — `BlzSetUnitFacingEx` (checkpoint 37)

- common.j :28738 `native BlzSetUnitFacingEx takes unit whichUnit, real facingAngle returns nothing`,
  `@patch 1.32.0.14481`, documented as "Same as `SetUnitFacing`, but turns the unit around
  immediately"; :16945 (the `SetUnitFacing` block) says the same from the other side ("To make the
  unit turn immediately, use `BlzSetUnitFacingEx`").
- Established: it is the facing write with no turn interpolation. That is exactly the answer
  checkpoint 36's `body_facing` already gives (`Effect::Facing`, read back by `GetUnitFacing`
  :18434), so the native adds no number - only the name. `SetUnitFacing`/`SetUnitFacingTimed`'s own
  `duration` argument was already recorded as unmodelled for the same reason.

### engine-external:unit-look-at — `SetUnitLookAt` / `ResetUnitLookAt` (checkpoint 37)

- common.j :17447 `native SetUnitLookAt takes unit whichUnit, string whichBone, unit lookAtTarget,
  real offsetX, real offsetY, real offsetZ returns nothing`: aims a bone of `whichUnit` at a point
  relative to `lookAtTarget`; ":17439 @note SetUnitLookAt is affected by animation speed and blend
  time." :17456 `ResetUnitLookAt` "unlocks the bone oriented by `SetUnitLookAt`, allowing it to move
  in accordance to the unit's regular animations."
- Established: both orient a bone for an animation; neither carries a game number.
- The two are answered with nothing stored (`Caps::unit_look`), the shape checkpoint 36's `ShowUnit`
  took: the port holds no bone state and the script holds no reader of one (the two sites are
  :54712/:68364 with the unlocks at :54724/:68384, and no `ResetUnitLookAt`-and-query sequence
  exists). What is **not** claimed is the pose itself - the engine's bone matching (the token rules
  common.j spells out at :17426-:17438) is animation, not simulation state.

### engine-external:lane-damage-ladders — the rows a lane row stacks (checkpoint 37)

No new external source: the numbers are `war3map.w3a` and the base behaviour is CASC 3.0.1.24371
`AbilityData.slk`'s, the same table checkpoints 12, 13 and 29 read.

- `A04N` / `A04O` / `A04P` are `AId1` (`DefenseBonus`, stock `AIde`): each level's `Idef` is the
  armour the bearer gains, so a negative `Idef` is armour taken away. The rows' ladders are written
  per level in the map's own file: `A04N` 0, -3, ... -30 (11 levels), `A04O` 0, -70, -75, ... -115
  (11), `A04P` 0, -1, ... -40 (41), joining `A04M`'s 0, -1, ... -75 (76, checkpoint 12).
- `A04R` is `AIsr` (`Runed Bracers`, stock `AIrd`): `isr2` per level is the **magic** damage taken
  delta, 0, -0.01, ... -0.25 over 26 levels.
- `A04Q` is `Aegr` (`Elune's Grace`, checkpoint 13): `Def1` 1.0 flat for piercing attacks, `Def5`
  0.75 -> 1.15 over 41 levels for spells/magic.
- What the port claims: the lane row's armour is the sum of its own `udef`-derived number and every
  `Idef` ladder at the level a dispatch wrote, and a spells/magic hit is scaled by `Def5` and
  `1 + isr2`. What it does not claim: `A11S` - its row writes `Idef` only at level 1 (= 0), so the
  engine row has no effect at all; the `damage_scale` reading of its level is the map's own script
  arithmetic, applied where the script applies it.

### engine-external:unit-count-buffs — a count, not a removal (checkpoint 38)

Source: the repository's vendored `common.j` (`rust/crates/or-ordr-core/vendor/common.j`, the sheet
the `jassdoc`/1.32 line numbers throughout this file refer to).

- :18888 `native UnitCountBuffsEx takes unit whichUnit, boolean removePositive, boolean
  removeNegative, boolean magic, boolean physical, boolean timedLife, boolean aura, boolean
  autoDispel returns integer`.
- Its note (:18873-:18882) states the result as a query, which is what the port implements:
  `SELECT COUNT(*) FROM whichUnit.buffs WHERE ((removePositive = FALSE AND removeNegative = FALSE) OR
  POSITIVE = removePositive OR NEGATIVE = removeNegative) AND ((magic = FALSE AND physical = FALSE)
  OR ...) AND (TIMED_LIFE = timedLife OR TIMED_LIFE = FALSE) AND (AURA = aura OR AURA = FALSE) AND
  (DISPELABLE = autoDispel OR DISPELABLE = TRUE)`.
- :18884 `@bug The criteria work differently than in UnitRemoveBuffsEx.` - i.e. this call does not
  take buffs off; `UnitRemoveBuffsEx` is the one that does (the port already answers
  `UnitRemoveBuffs`, checkpoint 17).
- Established: the answer is a count over the buffs a unit carries, narrowed by the parameters, and
  the call changes nothing. The port's buffs are the ones a dispatch landed on a body
  ([`crate::spell::Buff`]), all of them magical and none timed-life or aura.
- Not established: a polarity or magic/physical classification of a buff the *engine* keeps besides
  the ones the port lands, and the `autoDispel` class (the port holds no dispel-ability
  classification), which is why a call setting `autoDispel` rolls back.

### engine-external:text-tags — floating text is the client's (checkpoint 38)

Source: the same `common.j`.

- :15110 `native CreateTextTag takes nothing returns texttag`; :15124-:15224 are the writes
  (`SetTextTagText`, `SetTextTagPos`, `SetTextTagPosUnit`, `SetTextTagColor`, `SetTextTagVelocity`,
  `SetTextTagVisibility`, `SetTextTagSuspended`, `SetTextTagPermanent`, `SetTextTagAge`,
  `SetTextTagLifespan`, `SetTextTagFadepoint`); :15237 `DestroyTextTag`.
- Established: a text tag is a drawn overlay - its own doc comments describe position, colour,
  velocity and lifespan in screen terms - and **no** native in `common.j` reads any of those values
  back (there is no `GetTextTag*` at all), so nothing a script computes can depend on one.
- Therefore the creation answers an opaque handle and every write is accepted and stores nothing, the
  shape checkpoint 23's camera-noise and `QueueUnitAnimation` answers took.

### engine-external:armor-aura — `Had1` on a dummy carrier (checkpoint 38)

No new source: the same CASC 3.0.1.24371 `AbilityData.slk` (`scratch/cp31/AbilityData.slk`, the sheet
`engine-external:ability-data-rows` registers) and the map's own `war3map.w3a`.

- `AHad`'s comment column reads `Paladin - Devotion Aura`; the row's data field is `Had1`, the armour
  the aura grants (or, negative, removes), with `aare` the radius and `atar` the targets.
- The map's five rows are all the enemy-debuff shape: `A0GN` -15 at 600, `A0H9` -20 at 450, `A0GU`
  -18 at 600, `A05Y` -10 at 450, `A0DF` -11 at 850, each `atar` `air,enemies,ground`.
- Established: the payload is an armour delta over an area, so it is a number the lane damage model can
  hold (`crate::misc::armor_multiplier_with`), unlike a damage or a buff the port has no term for.
- The port's carriers are the effect dummies the map stands in a lane - `e03D` (`A0GU`), `e05Q`
  (`A05Y`), `h076` (`A0DF`) - and the `h0F5` carriers `p6o` :64066 (`A0GN`) and `SVo` :27581
  (`A0H9`) write onto before giving them a timed life, so the area expires with the carrier the same
  way checkpoint 31's `AOae` areas do.
- Not claimed: an aura on the **stage** body (the port gives it no point to measure from) and an
  **army** unit's own armour (the port holds none); and a row whose `atar` does not name enemies.

### engine-external:unit-type-sapper — a `utyp` word (checkpoint 38)

- common.j :4687 `constant unittype UNIT_TYPE_SAPPER = ConvertUnitType(17)`; the `war3map.w3u` `utyp`
  column carries the same five words the map uses - `mechanical` 869, `giant` 341, `sapper` 56,
  `ancient` 31, `undead` 9 - and the `IsUnitType` table already answers four of them.
- Established: `IsUnitType(u, UNIT_TYPE_SAPPER)` is the unit type's own `utyp` word, which the world
  already presents as its class set, so this is a table entry rather than a native to model.

## Foundation checkpoint 39 (2026-11-16): the by-id location order, a carrier's own life, and the actives a kit only carries

### engine-external:order-by-id-loc — the fourth by-id form

- common.j :19093 `native IssuePointOrderByIdLoc takes unit whichUnit, integer order, location whichLocation returns boolean`,
  beside :19053 `IssueImmediateOrderById(unit, integer order)`, :19083
  `IssuePointOrderById(unit, integer order, real x, real y)` and :19103
  `IssueTargetOrderById(unit, integer order, widget targetWidget)`. The four differ **only** in how
  the target travels: one point arrives as a location handle where the other takes two reals.
- What each child form is, is stated by the parent it mirrors (:19038 `IssueTargetOrder`,
  :19063 `IssuePointOrder`, :19068 `IssuePointOrderLoc`, :19043 `IssueImmediateOrder`), and the
  engine looks the order up by id in all four - common.j :1749's note on `OrderId` ("Do not use this
  in a global initialisation (map init) as it returns 0 there") is the same id space.
- Established: the port's decoder can route `IssuePointOrderByIdLoc` to `IssuePointOrderLoc` with the
  id replaced by its name, exactly as it already routes the other three. No new model follows from
  it: the point arm of `IssuePointOrderLoc` is the one `carrionswarm` and `dreadlordinferno` already
  read a location handle from.
- Map sites: `:26269` (`RLo`, `carrionswarm`), `:55348` (`ioF`, `carrionswarm`), `:11827` (`FFF`,
  `carrionswarm`), `:35582` (`silence`), `:49303` (`carrionswarm`), and five `move` orders at
  `:7957`-`:7993`.

### engine-external:aura-carrier-life — an aura lasts as long as the unit that carries it

- common.j :27058 `BlzUnitEnableAuras takes unit whichUnit, boolean enable, boolean affectsUI` - the
  engine treats auras as a **per-unit** state that can be switched on and off, not as a cast with a
  duration of its own; :26996 (`BlzGetUnitArmor`) names "bonus (green) armor from auras, buffs,
  agility and items" as the same per-unit sum.
- The map's own carriers are built the same way: create the dummy, write the row onto it, and - only
  when the map wants it to end - `UnitApplyTimedLife` (`:23556`-`:23558` `A0SK`, `:25216`-`:25218`
  `A0CH`, `:20659`-`:20661` `A0IA`, `:64066` `A0GN`, `:27581` `A0H9`). Three machines never give the
  carrier a timed life at all: `OYo` :22944 (`e00K` `A089`), `oYo` :63024 (`e03Y` `A045`) and `GhF`
  :13955 (`e03D` `A0GU`), and none of the three removes or kills the dummy afterwards.
- Established: for a carrier with no timed life the aura's bound is the carrier's own life, so the
  port's `until` is `f64::INFINITY` - the engine's answer stated exactly. What is *not* claimed: a
  carrier the script takes away later (`RemoveUnit`/`KillUnit`) would keep its area, because the
  episode keeps what a dispatch emitted (`EpisodeState::spell_auras`) rather than re-deriving it; no
  sampled path reaches that residual.

### engine-external:order-only-ability (checkpoint 39 extension)

- Fourteen more bases are order-only in the checkpoint-32 sense: an **active** whose payload is
  landed only when it is ordered, so a unit that carries one does nothing (`AHtb`/`AUcs`'s ground).
  Each is named by the script's own order site, which is what the refusal is matched on:
  `ANst` `stampede` (:65608, :10278), `ACpa` `parasite` (its payload is the `ipmu` unit it spawns),
  `AOcl` `chainlightning` (:15876), `AEfk` `fanofknives` (:76969), `AHbz` `blizzard` (:72136, :20671,
  :20677), `Aprg` `purge` (:78603), `Acht` `howlofterror` (:32857), `ANab` `acidbomb` (:9067),
  `Afae` `faeriefire` (:55423), `Aroa` `roar` (:36369), `ANcs` `clusterrockets` (:57070), `Asds`
  `selfdestruct` (:5982), `Aimp` `impale` (the stock Crypt Lord active, the map's `A065` row), `ANsi`
  `silence` (:35582).
- What is deliberately **not** in the set, and the reason each one is a different class:
  `Apxf` (Phoenix Fire) fires by itself, so a carrier would deal damage the port does not model;
  `AIsx`/`AIcb`/`AId1` write a stat when the unit is created (attack speed, item damage, armour);
  and the armed `hrif` children (`h077`, `h078`, `h079`, `h0A9`, `h056`, `h05J`, `h0CP`, `h086`)
  fight with their own auto-attack. A base the map's `war3map.w3a` does not define (`Agho`) cannot be
  classified at all and keeps refusing.
- Established: placing a kit of these rows changes no number the port holds, and every order naming
  one of their rows is refused instead of answered `false` - the checkpoint-32 shape, now covering
  the fifteen `ewsp` kit types the census still listed.

## Foundation checkpoint 40 (2026-11-16): an ability's own damage, and the wave's channel

Two registrations, each answered only under `spell::Caps::CP40`; the measured configuration before
it (`Caps::CP39`) answers neither.

### engine-external:ability-damage-type — what an ability's damage is, in the engine

- common.j :27290-:27294 (`BlzGetEventAttackType`, patch 1.31.0.11889): "Returns attacktype of the
  damage being taken. **Spell-damage is `ATTACK_TYPE_NORMAL`.**" - and its sibling :27301-:27304
  (`BlzGetEventDamageType`): "Returns damagetype of the damage being taken. **Regular attack is
  `DAMAGE_TYPE_NORMAL`.**" Two halves of one statement, from Blizzard's own header: a spell's damage
  is the `Spells` attack type and is *not* the damage type a regular attack uses. `ATTACK_TYPE_NORMAL`
  is `ConvertAttackType(0)` (:2227), the column the object editor calls "Spells";
  `DAMAGE_TYPE_NORMAL` is `ConvertDamageType(4)` (:2268).
- Hive "WC3's Damage System" (thread 279673, Wareditor, 2016-05-30, crediting the wc3c.net damage
  table) gives the order of operations and which damage type takes armour: "Step 1: Attacker's attack
  value gets multiplied with its AT bonus/penalty against the target's Defense Type. Step 2:
  Attacker's DT is checked. If the DT is one that ignores armor, the multiplied damage from Step 1
  is applied. Otherwise, the multiplied damage is further reduced by the target's Defense Value
  before applying." It also names the attack type: "**Spells** ... It's an attack type for SPELLS.
  Understandably, it's used by all default spells in this game ... JASS value `ATTACK_TYPE_NORMAL`",
  and separates "Normal Physical (Normal): Physical damage type which takes Defense Value into
  account" from the rest.
- Hive "Spell/Ability Damage Types and what they mean" (thread 316271, Wareditor/Bribe, 2019-06-13)
  fixes the **per-base** damage type, and that a row cannot choose one: "Ability damage types cannot
  be changed via Object Editor tweaks". Its table's rows for the bases this map casts -
  `Carrion Swarm` and `Storm Bolt` (= `AHtb`, the Mountain King's Thunder Bolt) under **Sonic**,
  `Firebolt` under **Fire** - all read "Same as Magic: **bypasses Armor**". (The same table puts
  `Phoenix Fire` under Fire, `Cluster Rockets` and `Impale` under Force, `Chain Lightning` under
  Lightning, `Blizzard` under Cold - every one of them in the armour-bypassing family.)
- What the port takes from it, and only this: an ability's own damage is
  `ATTACK_TYPE_NORMAL` (`spell::ATTACK_TYPE_SPELLS` = 0) with a damage type that is **not**
  `DAMAGE_TYPE_NORMAL`, so `episode::spell_damage` applies the attack-vs-defence multiplier and **no**
  armour multiplier, and `episode::spell_incoming` reads it as the magic/spells column (`Def5` on a
  lane row or the stage, `A04R`'s `isr2` delta). The type the port carries per base is the engine's
  own: `spell::DAMAGE_TYPE_FIRE` (8, common.j :2278) for `Awfb`, `spell::DAMAGE_TYPE_SONIC` (15,
  :2313) for `AHtb`/`AUcs`. Nothing in the pipeline distinguishes those two, which is the point: the
  port asks the column only "is it `DAMAGE_TYPE_NORMAL`".
- What it still does **not** say: how much a target resists through *spell damage reduction* items
  or auras (`AIsr` and friends) - the port holds no such term for any body - and whether an
  ethereal or spell-immune body would take it (the map's targets are creeps and the stage, and the
  port models neither class). Both are residuals rather than claims.

### engine-external:carrion-wave — the `AUcs` channel's geometry

- The vendored 1.31 JASS hints (`scratch/cp31/common.lua`, the same file the checkpoint-31/29 blocks
  cite) name the four fields the map writes:
  `ABILITY_RLF_DAMAGE_UCS1` (:1105), `ABILITY_RLF_MAX_DAMAGE_UCS2` (:1106),
  `ABILITY_RLF_DISTANCE_UCS3` (:1107), `ABILITY_RLF_FINAL_AREA_UCS4` (:1108). So `Ucs1` is the
  damage, `Ucs2` a **maximum damage** for the wave as a whole, `Ucs3` the distance it travels and
  `Ucs4` its final area.
- CASC 3.0.1.24371 `AbilityData.slk` (local extraction `scratch/cp31/AbilityData.slk`) `AUcs`
  ("Dreadlord - Carrion Swarm"): `Area1` 100, `Rng1` 700, `DataA1` 75, `DataB1` 300, `DataC1` 800,
  `DataD1` 300 - the base's numbers for the fields a map row leaves alone (`DataA`..`DataD` are
  `Ucs1`..`Ucs4` by `AbilityMetaData.slk`). The base's `DataB1` 300 is four hits of its `DataA1` 75,
  i.e. the total bound, which is why the port reads `Ucs2` as a bound **across bodies**.
- What the two areas mean, in Blizzard's own words (Warcraft III: Reforged patch notes 2.0.3,
  2025-07-17, on the same widening-channel family): "The area of effect parameter controls the
  initial width of the Breath, while the **final area of effect controls the radius at the tail end
  of the spell**." So the wave starts at `aare` and widens to `Ucs4` by the end of `Ucs3`.
- Direction: Hive "Making Carrion Swarm an air attack" (thread 172936) describes the shape from the
  mapping side ("`Change 700 for the distance the swarm will "fly"`"; the trigger builds the angle
  from the caster to the target point), and Hive "Need a spell that uses MissileArt and targets a
  point" (thread 251939, aple): "Shockwave and Carrion Swarm are 'Wave' spells ... they just send
  something out that **travels as long as it can in the direction of the target point**."
- A wave ordered onto the caster's **own** point: Hive "Spell that not required turning" (thread
  301397, -Manuel-, 2017-12-06) is a mapper debugging exactly this shape: a dummy moved with
  `SetUnitPosition` and then ordered to `carrionswarm` "always throws it the current facing". The
  map relies on the same reading at four of its six sites (`y0t` :77797-:77800, `LXt`
  :19368-:19376 and their two siblings): it creates the dummy with `GetUnitFacing(attacker)` and
  then orders the wave at the dummy's own location. (A contrary report exists for a *portrait* cast -
  Hive 227832, "the angle is null, the angle will be set to 0, hence east" - which is a different
  path: the portrait sends no point at all.) The port takes the facing, which the script itself
  wrote, and records the disagreement here rather than hiding it.
- What the port takes: a corridor from the caster toward the ordered point (or along the caster's
  facing when that point is its own location), `Ucs3` long, its radius growing linearly from `aare`
  to `Ucs4`; every body whose centre is inside takes `Ucs1` once, and the total is bounded by
  `Ucs2` (a wave that would exceed the bound is refused: what the engine does when the bound bites
  is not registered, and no map row's bound can bite).
- What it does **not** claim: the wave's travel time (the hits land with the cast, so a body that
  walks into the corridor afterwards is not hit), the engine's per-tick sweep, and a body whose
  position the port holds only abstractly. The map's damage numbers are far above every lane body's
  own life, so the difference between "once, at the cast" and "once, as the wave arrives" is a
  timing residual rather than a term that changes a sampled number.

## Step47: the 이세계 (isekai) rule re-read (decision record, 2026-11-17 KST)

Four families carried an 이세계 tag as their only block in `Mode::Isekai` (`buy_h0aw`, `fuse`,
`navi:PPo:1`, `navi:PPo:2`). This pass re-read each residual against the code and the map. Nothing
here is a new gate entry: `fuse` is the one family that moves to `EngineApprox`, and it is covered by
the Step46 casting-time entry above verbatim, so the registered entry census moves by one reference
and not by one sentence.

Map half, per family:

- `buy_h0aw`: the one residual was `A0YZ`'s cast handler, `RCF` :25858-:25895, and it is modelled
  (`env::isekai_reroll`, token `isekai_reroll:<uid>`). The family's own shop row is `war3map.w3u
  H0AW`: `usma=16`, `usrg=3600`, `ureq=R00P`.
- `navi:PPo:1`: the dx branch :5593-:5595 doubles `Hx` and adds `iE`; the `IUt` helper :4645-:4650
  grants `+1` under `pv==1` at all eight of its sites. Both are modelled.
- `navi:PPo:2`: the `RCF` token waiver (:25869-:25871) is part of the modelled `RCF`; `wnF`'s `Bx`
  threshold (:75134-:75136, :75147-:75148) is `EpisodeState::isekai_bx`.
- `fuse`: `PICK` x6 is modelled (`Zxo` :34938-:34948, `sk=$41383030` = `A800` on all six rows), and
  `RDUN` x14 is board data nothing in the map evaluates (`IS01`..`IS14` are not `w3a` abilities, not
  literal `set pI=` values, and have no `tk` trigger).

### engine-external:add-unit-to-stock-current-stock
- URL: https://corepunch.github.io/open-realm/games/warcraft-3/neutral-shops/ (fetched 2026-11-17
  from this host; a Warcraft III reimplementation's design document, **not** Blizzard's source and
  not patch-labelled)
- Verbatim: "Add natives use their explicit `currentStock` and `stockMax` immediately, intentionally
  bypassing an authored `stockStart` delay for that runtime entry."
- What it supports, and what it does not: the `AddUnitToStock` calls at `IUt` :4650 and `PPo` :5595
  hand the script's `Hx` in as `currentStock`, so the port adds to `Hx` as given and reads the map's
  16 as the native's `stockMax` (the `war3map.w3u H0AW` `usma=16`, i.e. the ceiling the shop's
  `usrg=3600` replenish tops up to). It is **not** registered as gate evidence: no family's
  `engine_external` cites it, and the `fuse` promotion rests on the Step46 casting-time entry.
- What it does not claim: whether the engine trims a `currentStock` above `stockMax` at the call
  itself. The port reads the argument as given, which is the only reading under which the map's own
  `Hx` arithmetic (a script variable the map never clamps) and the shop agree.

## Foundation checkpoint 45 (2026-11-17): six order payloads, and the rows that stay refused

One registration per payload, each answered only under `spell::Caps::CP45` (`Caps::order_payloads`);
`Caps::CP44` answers none of them and keeps the checkpoint-32 refusal string, so the census does not
move for a handler the new caps do not finish.

### engine-external:ability-damage-type (extended) — the three types this batch fires

No new source: Hive "Spell/Ability Damage Types and what they mean" (thread 316271, Bribe with
Tasyen, 2019-06-13, last edited 2022-05-09; fetched 2026-11-17 from
https://www.hiveworkshop.com/threads/spell-ability-damage-types-and-what-they-mean.316271/), the same
thread `engine-external:ability-damage-type` already cites. Its table's rows, verbatim:

| Damage Type | Used by Abilities | Behavior |
|---|---|---|
| Magic | ... Dispel/Devour Magic/Purge/Abolish Magic (Damage Summon) | Cannot damage spell immune; bypasses Armor. |
| Lightning | Chain Lightning Forked Lightning Mana Flare Lightning Shield (proxy damage source: shield wielder) Healing Wave (when set to negative) | Same as Magic |
| Shadow Strike | Shadow Strike Acid Bomb | Same as Magic |
| Enhanced | Cleaving Attack (subsequent targets only) Pulverize Fan of Knives Bladestorm Burning Oil | Same as Normal, but bypasses Armor. |

common.j's constants (`vendor/common.j`, jassdoc `97aa8c57`): `DAMAGE_TYPE_ENHANCED` = 
`ConvertDamageType(5)` (:2273), `DAMAGE_TYPE_LIGHTNING` = `ConvertDamageType(10)` (:2288) and
`DAMAGE_TYPE_SHADOW_STRIKE` = `ConvertDamageType(25)` (:2364, `@patch 1.17a`).

What this establishes, and only this: the damage `AEfk`, `AOcl` and `ANab` deal bypasses armour, so
the port carries the base's own type and `episode::spell_damage` applies the attack-type x
defence-type multiplier with no armour factor (the reading checkpoint 40 registered). What it does
not: whether an ethereal or spell-immune body would take it (the map's targets are creeps and the
stage, and the port models neither class).

### engine-external:chain-lightning — the jump's multiplier, radius and count

* Warsmash (an open reimplementation the repository already cites for `CAbilityThunderBolt`)
  `CAbilityChainLightning`, at commit `8277a517ab7ffda72ff6f96334cb0671d1a2bcda`
  (`core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/abilities/skills/orc/farseer/CAbilityChainLightning.java`,
  fetched 2026-11-17), verbatim:

  ```java
  this.damagePerTarget = worldEditorAbility.getFieldAsFloat(AbilityFields.ChainLightning.DAMAGE_PER_TARGET, level);
  this.damageReductionPerTarget =
      worldEditorAbility.getFieldAsFloat(AbilityFields.ChainLightning.DAMAGE_REDUCTION_PER_TARGET, level);
  this.numberOfTargetsHit =
      worldEditorAbility.getFieldAsInteger(AbilityFields.ChainLightning.NUMBER_OF_TARGETS_HIT, level);
  this.areaOfEffect = worldEditorAbility.getFieldAsFloat(AbilityFields.AREA_OF_EFFECT, level);
  ...
  targetUnit.damage(simulation, caster, CAttackType.SPELLS, CDamageType.LIGHTNING,
          CWeaponSoundTypeJass.WHOKNOWS.name(), damagePerTarget);
  float remainingDamageJumpMultiplier = 1.0f - damageReductionPerTarget;
  ...
  simulation.registerEffect(new CEffectChainLightningBolt(..., damagePerTarget * remainingDamageJumpMultiplier,
          remainingDamageJumpMultiplier, ..., this.areaOfEffect, this.numberOfTargetsHit - 1, previousTargets));
  ```

  and, in the bolt's own `update`, the jump target is drawn at random from the candidates inside
  `jumpRadius` of the body it last hit:

  ```java
  game.getWorldCollision().enumUnitsInRange(targetUnit.getX(), targetUnit.getY(), jumpRadius,
          (enumUnit) -> { if (enumUnit.canBeTargetedBy(game, caster, jumpTargetsAllowed) && !previousTargets.contains(enumUnit)) { possibleJumpTargets.add(enumUnit); } ... });
  CUnit nextJumpTarget = possibleJumpTargets.get(game.getSeededRandom().nextInt(possibleJumpTargets.size()));
  nextJumpTarget.damage(game, caster, CAttackType.SPELLS, CDamageType.LIGHTNING, ..., remainingDamage);
  ```

* The field ids, from the vendored 1.31 JASS hints (`scratch/cp31/common.lua`):
  `ABILITY_RLF_DAMAGE_PER_TARGET_OCL1` (:1112), `ABILITY_RLF_DAMAGE_REDUCTION_PER_TARGET` (`Ocl3`,
  :1113).

What this establishes: `Ocl1` is the first body's damage, `Ocl2` the total number of bodies the chain
may hit (so `Ocl2 - 1` jumps), `Ocl3` the fraction each jump is scaled by (`1 - Ocl3`, geometric
rather than linear: the bolt passes `remainingDamage * multiplier` on), `aare` the jump radius, the
damage is `ATTACK_TYPE_NORMAL` ("Spells") with the `Lightning` type, and the jump target is a random
candidate rather than the nearest. The map's `A054` writes `Ocl3` **-0.1**, so each jump is 1.1x the
one before it. What it does not: the engine's 0.25 s spacing between jumps (Warsmash's own
`SECONDS_BETWEEN_JUMPS` constant is a reimplementation, not a documented number); the port lands the
chain with the cast and records that as a residual.

### engine-external:fan-of-knives — a radial hit with a target count and a total bound

* CASC 3.0.1.24371 `AbilityData.slk` (`scratch/cp31/AbilityData.slk`, the sheet
  `engine-external:ability-data-rows` registers) `AEfk`: comment "Warden - Fan of Knives", 3 levels,
  `Area1` 400, `Cost1` 100, `DataA1` 75, `DataB1` 300, `targs1` "air,ground,enemy,organic".
* The field ids, from the same JASS hints: `ABILITY_RLF_DAMAGE_PER_TARGET_EFK1` (:1353),
  `ABILITY_RLF_MAXIMUM_TOTAL_DAMAGE` (`Efk2`, :1354) and
  `ABILITY_ILF_MAXIMUM_NUMBER_OF_TARGETS_EFK3` (`Efk3`, :992, an **integer** field).

What this establishes: `Efk1` is the damage each body inside `aare` takes, `Efk3` how many bodies the
cast may hit, and `Efk2` a bound across the whole cast. The port refuses a cast that would exceed
`Efk2` (what the engine does when the bound bites is not registered, and no map row's 800,000,000 can
bite) and takes the bodies in the world's own order, which is the reading the `A11Y` blast already
records for the engine's undocumented group order.

### engine-external:acid-bomb — the impact, the tick and the armour penalty

* CASC 3.0.1.24371 `AbilityData.slk` `ANab`: comment "Alchemist - Acid Bomb", 3 levels, `Dur1` 15,
  `Area1` 200, `Rng1` 700, `Cost1` 75, `DataA1` 0, `DataB1` 0, `DataC1` 3, `DataD1` 5, `DataE1` 3,
  `DataF1` 1, `BuffID1` `BNab`, `targs1` "ground,enemy,neutral,organic,air".
* The field ids, from the same hints: `ABILITY_ILF_ARMOR_PENALTY_NAB3` (:1017),
  `ABILITY_RLF_PRIMARY_DAMAGE` (`Nab4`, :1434), `ABILITY_RLF_SECONDARY_DAMAGE` (`Nab5`, :1435),
  `ABILITY_RLF_DAMAGE_INTERVAL_NAB6` (`Nab6`, :1436), `ABILITY_RLF_MOVEMENT_SPEED_REDUCTION_PERCENT_NAB1`
  (:1432), `ABILITY_RLF_ATTACK_SPEED_REDUCTION_PERCENT_NAB2` (:1433).

What this establishes: `Nab4` is damage at the cast, `Nab5` the damage of each `Nab6`-second tick for
the ability's `adur`/`ahdu`, `Nab3` an armour penalty for the same duration, and `Nab1`/`Nab2` the
movement/attack-speed reductions - which the base row leaves at 0 and every map row leaves alone, so
the payload the port lands is the three numbers above and nothing else. The tick count `R2I(adur /
Nab6)` is the reading `crate::traits::A0s7Dot::tick_count` already takes for the same ability's
`A0S7` row. What it does not state: the engine's own tick phase (the port lands the first tick one
interval after the cast, the trait model's shape).

### engine-external:faerie-fire — one armour number, no damage

* CASC 3.0.1.24371 `AbilityData.slk` `Afae`: comment "Faerie Fire", 1 level, `Dur1` 120, `HeroDur1`
  60, `Rng1` 700, `Cost1` 45, `DataA1` 4, `BuffID1` `Bfae`, `targs1` "air,ground,enemy,neutral".
* `ABILITY_ILF_DEFENSE_REDUCTION` (`Fae1`, an **integer** field, the same hints :904).

What this establishes: the whole payload is `Fae1` armour removed for `adur` (`ahdu` on a hero) - no
damage, so the Hive table lists no damage type for it. The map's only row is `A10I`: `Fae1` 50,
`adur` 60, `aran` 5000, `atar` "air,enemies,ground".

### engine-external:roar-family — `Roa1` as a damage-dealt fraction

* CASC 3.0.1.24371 `AbilityData.slk` `Acht` ("Howl of Terror", 1 level, `Dur1` 10, `Area1` 800,
  `Cost1` 100, `DataA1` 0.25, `BuffID1` `BNht`, `targs1` "air,ground,enemy,neutral") and `Aroa`
  (comment "null roar (summoner)", 1 level, `Area1` 50, `Cost1` 50, `DataA1` 0, `targs1` "notself").
* `ABILITY_RLF_DAMAGE_INCREASE_PERCENT_ROA1` (`Roa1`, :1253), with `Roa2`
  (`ABILITY_ILF_DEFENSE_INCREASE_ROA2`, :931) and `Roa7` (`ABILITY_ILF_MAX_UNITS_ROA7`, :932) the
  row's other two channels - both 0 on every map row.

What this establishes: `Roa1` is the fraction added to the target's own attack damage while the buff
lives, which is why the map's howl rows write it **negative** (a reduction) and its roar row a
positive 0.6. The port lands it as a damage-dealt fraction and reads it where it computes an army
body's attack; a lane row's own attack is not a number the port computes at all, which is a residual
recorded rather than a claim. The `atar` reading follows `targets_allow`: both map rows name
`invulnerable`, which replaces the vulnerability category's default, so the buff lands on the map's
army bodies (whose own `targ` words carry `invulnerable`) and not on a vulnerable lane row.

### What this batch does not claim (each payload named with its own missing source)

* `purge` (`Aprg`, 5 handlers): the slow's magnitude is the base buff `Bprg`'s, not the ability row's -
  `Prg1`/`Prg2` are the *update frequencies*, `Prg3` the damage to a summoned unit (0 on every map
  row), `Prg4`/`Prg5` a pause duration. The map's own `war3map.w3h` rows override only presentation
  columns (e.g. `B06Y`: `frac`, `ftip`, `fube`), and no registered source tabulates `Bprg`'s movement
  factor, so the cast cannot be priced.
* `blizzard` (`AHbz`, 3 handlers): the base's `targs1` is `_` and no map row writes `atar`, so the
  bodies a wave hits are not stated by any registered source; the wave interval is the ability's
  casting time plus a constant only a reimplementation states.
* `stampede` (`ANst`, 3), `clusterrockets` (`ANcs`, 2) and `silence` (`ANsi`, 1): their field sets
  (`Nst1`-`Nst5`; `Ncs1`-`Ncs4`; `Nsi1`/`Nsi3`) are decoded by no registered source, and a silence's
  own effect (a body cannot cast) has no term in a port whose lane rows cast nothing.
* `selfdestruct` (`Asds`, 1): the map's rows write `Dda1`-`Dda4`, a field set no registered source
  decodes.
* The eight `UnitAddAbility` rows that still stop a handler: `A0QD` (`ACac` "Aura - Command (Creep)",
  `Cac1` 0.2 at 825 - an army damage aura the port has no channel for), `A0SL` (`ANbr` "Battle Roar",
  `Nbr1`), `A086`/`A03O` (`ACfl`, whose code is `ANfl` "Forked Lightning (creep)": the rows write
  `Ocl1`/`Ocl2`, fields that base does not carry, so the numbers the engine reads are the base's),
  `A08O` (`Apxf` Phoenix Fire, passive and self-firing), `A0SG` (`AHbn` "Blood Mage - Banish"),
  `A0CA`/`A10X` (`AUsl` "Dreadlord - Sleep") and `A0CX` (`AHbh` "Mountain King - Bash").
* And the standing one: the `base_abilities.json` dump the `spell_casts` base rows were first read
  from (`scratch/step43/wc3data/base/base_abilities.json`) is not in the tree, so a row whose payload
  needs a base number the map does not write is refused rather than filled in. The six payloads above
  read their base numbers from the sheet named here, row by row.

### engine-external:command-aura — `Cac1` on a dummy carrier (checkpoint 46)

* `vendor/common.j` :8781 - the map's own `common.j` (the same file the port vendors):

  ```text
  constant abilityreallevelfield ABILITY_RLF_ATTACK_DAMAGE_INCREASE_CAC1 = ConvertAbilityRealLevelField('Cac1')
  ```

  `Cac1` is the row's **attack-damage increase**, the number the object editor calls "*Damage
  Increase*" for a Command Aura.
* CASC 3.0.1.24371 `AbilityData.slk`, base `ACac` ("Aura - Command (Creep)" family): `DataA1` 0.1 -
  a fraction, which is how `episode::data::DataAura` already reads it for the One Piece grants
  (`A0KR` `Cac1` 0.3, whose tooltip reads 아군의 공격력이 30% 증가) and how the lane's army attack has
  carried it since checkpoint 12.
* `war3map.w3a` `A0QD`: `Cac1@1` 0.2, `aare@1` 825, `atar@1`
  `air,invulnerable,organic,self,ground,vulnerable,friend`, `abuf@1` `B036`, single level; the site
  that writes it is `gJo` :52700-:52712 - a `h0F5` dummy at `GetUnitLoc(attacker)`, `UnitAddAbility(A0QD)`
  and `UnitApplyTimedLife` 5 s.

What this establishes: a dummy carrying an `ACac` row of that shape grants the carrier's **own side**
`1 + Cac1` on its damage while inside `aare`, and the port's existing damage-fraction channel
(`BuffKind::Damage`, `EpisodeState::spell_damage_dealt`) is that number. `Caps::dummy_command_aura`
lands it as `AuraSource::damage` and reads it at the two places the port prices an attack on that
side - an army body's own attack and a script dummy's swing. The enemy-side shape (`Cac1` negative on
`atar` `enemies`) is not admitted: the number it would move is a lane row's own attack damage, which,
the same section records, the port computes nowhere.

### engine-external:script-unit-calls — `KillUnit` of a lane row, `holdposition` on a dummy

No new source; both read natives already registered:

* `KillUnit` (common.j :16810, "Kills the unit"): the unit's life becomes 0 and the death is its own -
  no killer, no bounty. The port's lane death route *is* that write (`Effect::Life` 0 on a
  `Body::Lane`, which the caller's death handling lands), so `Caps::body_kill` adds no number of its
  own. An army body and the stage keep refusing: an army body's life is a presented number with no
  death route, and killing the stage is the story's own path (`story_stage`/`story_hp`).
* `holdposition` on a script dummy: checkpoint 26's rule for a world body (`Caps::body_order`) is
  unchanged - a held unit stands and still attacks what is in range, and the port models no chase to
  cancel - so the order is recorded and nothing else moves. The site is `XVt` :33104-:33156, whose
  last statement is `fPt(PVt,cVt,GetUnitCurrentOrder(iVt))`, and `fPt` (:5224-:5239) issues
  `IssueImmediateOrder(VPt,"holdposition")`.

### What checkpoint 46 does not claim (the field names it found, and why a name is not a number)

The map's vendored `common.j` names several of the walls' fields. Each name settles *what kind of
quantity* the field is, and none settles the arithmetic the engine does with it, so none of them is
priced here:

| field | constant (vendor/common.j) | what is still missing |
|---|---|---|
| `Usl1` | `ABILITY_RLF_STUN_DURATION_USL1` :7841 | a `Sleep` is a stun that **ends when the unit takes damage**; the map's rows write `Usl1` and `adur` to the same value, and the wake rule is in no registered source |
| `Hbh1`/`Hbh2`/`Hbh3` | `CHANCE_TO_BASH` :8021 / `DAMAGE_MULTIPLIER_HBH2` :8026 / `DAMAGE_BONUS_HBH3` :8031 | a `Bash` is a **proc on the attacker's swing**; the port has no proc channel on a script dummy's swing, and the map's rows write two different shapes of the same three fields (`A07E` `Hbh3` 172500 with `adur` 0, `A0CX` `Hbh1` 50 with `Hbh3` 0) |
| `Hbn1` | `ABILITY_RLF_MOVEMENT_SPEED_REDUCTION_PERCENT_HBN1` :9401 | `Banish`'s ethereal half (spell damage taken, no attack) has no term in the port |
| `pxf1`/`pxf2` | `INITIAL_DAMAGE_PXF1` :9441 / `DAMAGE_PER_SECOND_PXF2` :9446 | `Phoenix Fire` fires by itself; which body it fires at is the engine's acquisition, unregistered |
| `Nbr1` | `ABILITY_RLF_DAMAGE_INCREASE` :8606 | `ANbr` ("Battle Roar", `AbilityData.slk` `DataA1` 10, `targs1` `air,ground,friend,self`) - 10 cannot be a fraction for a +damage roar, but no registered source says the engine adds it flat, and the port's only damage-increase channel is a fraction |

## Foundation checkpoint 47 (2026-11-17): sleep, bash, banish, and the phoenix's own volley

The four field names checkpoint 46 found in the map's own `common.j` are now priced, each against a
public reimplementation of the engine's abilities. Every URL below was fetched 2026-11-17 KST with
HTTP 200; the classes are Java (Warsmash is an open reimplementation, not Blizzard code), and where
the arithmetic is Warsmash's own reading rather than a Blizzard document, the text says so.

### engine-external:sleep — `AUsl`, a stun that ends on damage

* URL: https://raw.githubusercontent.com/Retera/WarsmashModEngine/main/core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/combat/attacks/listeners/CUnitDefaultSleepListener.java

  ```java
  public void onDamage(final CSimulation simulation, CUnit attacker, CUnit target, boolean isAttack,
          boolean isRanged, CDamageType damageType, float damage, float bonusDamage, float trueDamage) {
      target.removeAllStateModBuffs(StateModBuffType.SLEEPING);
      target.computeUnitState(simulation, StateModBuffType.SLEEPING);
  }
  ```

  A sleeping unit's state is a `StateModBuffType.SLEEPING`, and **any** damage event clears it - the
  wake rule the port needed. `vendor/common.j` :7841 names the row's own duration:
  `constant abilityreallevelfield ABILITY_RLF_STUN_DURATION_USL1 = ConvertAbilityRealLevelField('Usl1')`.
* `war3map.w3a`: `A0CA` `Usl1@1` 2.75, `adur`/`ahdu` 2.75, `amcs` 0, `aran` 99999, `atar`
  `air,invulnerable,ground`; `A10X` the same with 3.0. The two rows write `Usl1` and the ability's own
  duration to the same number, so the port can state the duration without choosing between them.
* Sites: `A6F` :5296-:5299 (a `h0F5` dummy, `UnitAddAbility(A0CA)`, `UnitApplyTimedLife` 4 s,
  `IssueTargetOrder(...,"sleep",attacker)`) and `n7o` :61382-:61384 (the per-player helper `h04V`
  given `A10X`, then `IssueTargetOrderById(...,OrderId("sleep"),attacker)`).

What this establishes: the cast lands a **stun** of `Usl1` seconds on the body it names and the stun
ends on the first damage that body takes. The port keeps it as its own `BuffKind::Sleep` (read by
every reader a stun is read by - the lane walk and the army's own attack gate) and wakes it in
`EpisodeState::note_hit`, which every site that lands damage on a body calls.

### engine-external:bash — `AHbh`, a proc on the carrier's swing

* URL: https://raw.githubusercontent.com/Retera/WarsmashModEngine/main/core/assets/abilityBehaviors/generalPassives.json
  (entry 1: `{"ids": [{"id": "AHbh"}, {"id": "AOcr"}, {"id": "ANdb"}], "type": "PASSIVE"}`)

  Its `onAddAbility` creates an attack **pre-damage listener** whose condition is
  `isUnitValidTarget(getAttackedUnit()) and randomBoundedFloat(100) < getAbilityDataAsFloat("A")`, and
  whose actions are, in order:

  * `if getAbilityDataAsFloat("B") != 0 then addDamageDealtMultiplier(getAbilityDataAsFloat("B"))`;
  * `addBonusDamageDealt(getAbilityDataAsFloat("C"))`;
  * `addStunBuff(getAttackedUnit(), getFirstBuffId(), getAbilityDuration(getAttackedUnit()))`.

  `AbilityFields.DATA_A/B/C` are the row's `DataA`/`DataB`/`DataC`, which for `AHbh` are `Hbh1`/
  `Hbh2`/`Hbh3` - and the map's own `common.j` names them: `ABILITY_RLF_CHANCE_TO_BASH` :8021,
  `ABILITY_RLF_DAMAGE_MULTIPLIER_HBH2` :8026, `ABILITY_RLF_DAMAGE_BONUS_HBH3` :8031.
* `war3map.w3a`: `A0CX` `Hbh1` 50 (percent), `Hbh3` 0, `adur`/`ahdu` 0.5 - a pure stun; `A07E`
  `Hbh3` 172500 with `adur` 0 - a damage-only bash.
* Site: `QWF` :25127-:25136 - a `h06N` dummy created 200 units off the attacker, given `A0CX` and a
  10 s timed life, then `IssueTargetOrder(...,"attack",trigger unit)`.

What this establishes: the roll is `[0,100)` against `Hbh1`, a proc multiplies the swing by
`1 + Hbh2` and adds `Hbh3`, then stuns the body for `adur`/`ahdu`. The port prices exactly that on
the channel it already charges for an armed dummy's swing (`run_script_attackers`), and admits the
write only for the **pure stun** shape (`Hbh2` = `Hbh3` = 0, chance > 0, `adur` > 0) - the map's
`A0CX`. `A07E`'s shape is not admitted as a write: no handler writes such a row onto a dummy, and the
bonus number's damage type is the carrier's own attack, which the port would have to carry as a
second number on the same swing.

### engine-external:banish — `AHbn`, the ethereal state

* URL: https://raw.githubusercontent.com/Retera/WarsmashModEngine/main/core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/combat/attacks/listeners/CUnitDefaultEtherealDamageModListener.java

  ```java
  if (!allied || (allied && game.getGameplayConstants().isEtherealDamageBonusAlly())) {
      if (attackType == CAttackType.MAGIC) previousDamage.addDamageMultiplier(getEtherealDamageBonusMagic());
      if (attackType == CAttackType.SPELLS) previousDamage.addDamageMultiplier(getEtherealDamageBonusSpells());
  }
  if (damageType == CDamageType.NORMAL && attackType != CAttackType.MAGIC) {
      previousDamage.setBaseDamage(0); previousDamage.setBonusDamage(0); previousDamage.setDamageMultiplier(0);
  }
  ```

* URL: https://raw.githubusercontent.com/Retera/WarsmashModEngine/main/core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/CGameplayConstants.java
  (:184-:211) - the table is read from the `Misc` field `EtherealDamageBonus`, whose **index 3 is the
  MAGIC column and index 5 the SPELLS column**, plus `EtherealDamageBonusAlly`.
* The stock row, for a map that does not write the key: Hive "Changing Gameplay Constants for RoC
  maps" (thread 149065) quotes the TFT `war3mapMisc.txt` scaffold with
  `// Combat - Damage Bonus Table - Ethereal [] EtherealDamageBonus=0.00,0.00,0.00,1.66,0.00,1.66,0.00`,
  the same comment spelling the columns `NORMAL, PIERCE, SIEGE, MAGIC, CHAOS, SPELLS, HERO`; Hive
  "Individual Interface" (thread 186583) prints the same line, and the widely quoted GVN answer
  ("Banish ... nhận thêm 66% dmg phép ... vì nó cộng thêm 66% nên tổng là 1.66") says the same number in
  words. **The map's own `war3mapMisc.txt` writes the seven `DamageBonus*` rows but not this one**, so
  1.66/1.66 and `EtherealDamageBonusAlly` 0 are the engine's answers here, not the port's.
* `vendor/common.j` :9401 names the row's own slow:
  `ABILITY_RLF_MOVEMENT_SPEED_REDUCTION_PERCENT_HBN1`.
* `war3map.w3a` `A0SG`: `Hbn1` 0.2, `adur`/`ahdu` 3600, `abuf` `B08P`, `atar`
  `air,invulnerable,ground,vulnerable,player`, `amcs` 0, `aran` 99999. Site: `rLF` :20282-:20288 gives
  the per-player helper `h04V` the row, and `hLF` :53654 orders it at the player's **own** unit.
* `CAttackType` (same repository) numbers `SPELLS` 4 and `MAGIC` 6 with `nameForJass` mapping `SPELLS`
  to `"NORMAL"`, i.e. the JASS `ConvertAttackType(0)` the port calls `AttackKind::Spells` and
  `ConvertAttackType(4)` its `AttackKind::Magic` - the two columns above.

What this establishes: an ethereal body moves at `1 - Hbn1`, takes `1.66x` from spells and magic, and
takes **nothing** from a normal-damage-type hit whose attack type is not magic. The port keeps it as
`BuffKind::Ethereal` (the movement reader and the army's attack gate) and applies the table in
`EpisodeState::spell_ethereal_taken`, called where it prices a hit on a body.

What it does not claim: the map's only banish site targets the player's **own army body**, whose
damage the port does not model at all (an army body's hit points are a presented number), so the
damage-table half has no landing site in this map's own use; and the port's lane hit is one
accumulated number that also carries procs of other damage types, so the army's own attack on an
ethereal lane row is not zeroed - a residual, since banish is never aimed at a lane row here.

### engine-external:phoenix-fire — `Apxf`, a volley the carrier fires by itself

* URL: https://raw.githubusercontent.com/Retera/WarsmashModEngine/main/core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/abilities/skills/human/bloodmage/phoenix/CAbilityPhoenixFire.java

  `onTick` fires when `gameTurnTick > lastAttackTurnTick + cooldownTicks`, enumerates the units in the
  rectangle `(x - area, y - area, 2*area, 2*area)` around the carrier, and for **every** unit with
  `unit.canReach(enumUnit, areaOfEffect) && enumUnit.canBeTargetedBy(game, unit, targetsAllowed)` it
  calls `unit.getCurrentAttacks().get(0).launch(game, unit, enumUnit, initialDamage, DO_NOTHING)` -
  the carrier's own first attack at that unit, for the row's initial damage. `Damage Per Second` is
  loaded by `CAbilityTypePhoenixFire` and never used by the tick, and the map's row leaves `pxf2` 0
  anyway.
* `vendor/common.j` :9441/:9446 name the two numbers: `ABILITY_RLF_INITIAL_DAMAGE_PXF1`,
  `ABILITY_RLF_DAMAGE_PER_SECOND_PXF2`.
* `war3map.w3a` `A08O`: `pxf1` 250, `pxf2` 0, `aare` 800, `acdn` 0.2, `adur`/`ahdu` 0.05, `atar`
  `air,enemies,neutral,ground`. Site: `XMt` :33030-:33040 - a `h0F5` dummy at `GetUnitLoc(attacker)`,
  `UnitAddAbility(A08O)`, `UnitApplyTimedLife` 1.2 s.

What this establishes: no order is involved; the carrier fires once per `acdn` at **every** body
inside `aare` that its `atar` allows, for `pxf1`. The port keeps that as a channel on the episode's
clock (`Effect::PhoenixFire` -> `EpisodeState::spell_phoenix` -> `RoundCombat::run_phoenix_fires`),
priced as the carrier's own attack (`ua1t` through the `w3u` parent chain, `DAMAGE_TYPE_NORMAL`) from
one `acdn` after the write until the timed life ends.

What it does not claim: the volley also reaches the **army body** the carrier is placed on (the
carrier stands at `GetUnitLoc(attacker)` and the hero is an enemy of `Player(4)`), and the episode
holds no army hit points - the same residual every script damage to an army body has
(`dropped_army_hits`). A row that carries `pxf2`, and a carrier with no timed life, are refused.

### What checkpoint 47 does not claim

* `h05B` (`CTt` :8386) still stops, now at `armed dummy h06H never ordered to attack` in its timer:
  the `A0CA` write and the `sleep` order are modelled, and the wall behind them is checkpoint 44's
  fail-closed acquisition rule for an armed dummy the script never orders.
* `h0C2` (`nLF` :61694) still stops at `BlzGetUnitArmor` (528 of 600 ticks): the `A0SG` write is now
  admitted, and a world body's armour is still the lane model's sum rather than a value the
  presentation carries.
* `A0SL` (`ANbr`, `Nbr1` 70000): unchanged from checkpoint 46 - the field cannot be a fraction for a
  +damage roar, and no registered source says the engine adds it flat.
* `A03O`/`A086` (`ACfl`: rows that write `Ocl1`/`Ocl2` on a base that does not carry them),
  `purge`, `blizzard`, `stampede`, `clusterrockets`, `silence`, `selfdestruct`: unchanged, each for
  the reason checkpoint 45 recorded.

## Foundation checkpoint 48 (2026-11-17): the engine's armour getter, and the sapper's own blast

Two answers this batch, each with its own source. Every URL below was fetched 2026-11-17 KST with
HTTP 200. The first needs no reimplementation at all: the map ships the native's own documentation.

### engine-external:unit-armor — `BlzGetUnitArmor` is the number the damage uses

* `vendor/common.j` :26991-:27000 (the registered 1.31 `common.j`, the file this repository includes
  as `spell::COMMON_J`):

  ```text
  /**
  Get the current unit armor of a specific unit.

  *Returns TOTAL amount of armor a unit has, including bonus (green) armor from auras, buffs, agility and items. If you need just base or bonus armor, you need to calculate base armor yourself (for heroes: -2 + agility (excluding bonuses) * 0.3). Agility bonus also counts as bonus armor, e.g. +1 agility will be displayed as + 0.3 armor with default gameplay constants.*

  @patch 1.29.2.9231
  */
  native BlzGetUnitArmor                             takes unit whichUnit returns real
  ```

  The sentence that matters is "**TOTAL** amount of armor ... including bonus (green) armor from
  auras, buffs, agility and items": the getter is the engine's own armour stat, the same value its
  reduction uses, so a port that answers it from anything other than its damage model's number would
  be giving the script a second, disagreeing copy.
* The map's four call sites, and what each does with the number:
  * `uLF` :71761-:71771 (`h0C2`'s `TriggerExecute(TJ)` machine): `ZLF = -armor` when the body's
    armour is negative (`ZLF = armor` clamped to 0 otherwise), `ZLF = ZLF*.04+1`, an `LEt(gLF,12)`
    stack when it exceeds 1, then two `aVo` hits of `ZLF*2250000` (CHAOS/NORMAL and
    CHAOS/UNIVERSAL) - the map's own "the softer the body, the harder this hits";
  * `KLF` :18241 (`h0C2`'s sibling in the same family): the same shape with `.05` and `LEt(...,20)`
    and `ZLF*3750000`;
  * `aLF` :35385: `ZLF*.03+1` times `(250000. + LoadReal(...))`;
  * `xTo` :15900-:15939: a damage **scale** helper - `1/(1+armor*.02)` for a non-negative armour and
    `2 - .94^(-armor)` capped at 1.71 for a negative one, divided into the caller's amount.
* What this establishes: `BlzGetUnitArmor` answers the total the engine reduces with, and the map's
  own formulas divide through it - so the port must answer exactly the sum its damage sites use. The
  refactor this checkpoint lands is that one sum (`EpisodeState::lane_armor`: the row's own
  `udef`-derived number, its `A04M`/`A04N`/`A04O`/`A04P` ladders, an `ANab`/`Afae` armour-cut buff
  and any dummy's `AHad` aura), read by all six damage sites *and* by the getter.

What it does not claim: an **army body**'s total. The port prices no army body's defence anywhere (a
lane row deals it no damage in this model), so the read refuses rather than inventing the number; a
**script unit**'s armour would be its type's `udef` through a base-SLK fallback this tree does not
carry, so that read refuses too. Neither shape appears at the map's four sites (each reads a body its
handler was handed). The `xTo` scale helper's own `2 - .94^(-armor)` branch is the map's script
arithmetic, not the engine's curve: the port does not run `xTo` (no handler in the sample reaches it)
and does not read it as a second armour rule.

### engine-external:self-destruct — `Asds`, a blast centred on the caster

* URL: https://raw.githubusercontent.com/Retera/WarsmashModEngine/main/core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/abilities/skills/neutral/sappers/CAbilityKaboom.java

  ```java
  public void populateData(final GameObject worldEditorAbility, final int level) {
      fullDamageAmount = worldEditorAbility.getFieldAsFloat(AbilityFields.DATA_B + level, 0);
      fullDamageRadius = worldEditorAbility.getFieldAsFloat(AbilityFields.DATA_A + level, 0);
      partialDamageAmount = worldEditorAbility.getFieldAsFloat(AbilityFields.DATA_D + level, 0);
      partialDamageRadius = worldEditorAbility.getFieldAsFloat(AbilityFields.DATA_C + level, 0);
      explodesOnDeath = worldEditorAbility.getFieldAsBoolean(AbilityFields.DATA_F + level, 0);
      buildingDamageFactor = worldEditorAbility.getFieldAsFloat(AbilityFields.DATA_E + level, 0);
      setCastRange(getCastRange() + 128);
  }

  public boolean doEffect(...) { exploding = true; caster.kill(simulation); return false; }

  private void explode(final CSimulation simulation, final CUnit caster) {
      final float radius = StrictMath.max(partialDamageRadius, fullDamageRadius);
      simulation.getWorldCollision().enumUnitsInRange(caster.getX(), caster.getY(), radius, (enumUnit) -> {
          if (enumUnit.canBeTargetedBy(simulation, caster, getTargetsAllowed())) {
              float damageAmount;
              if (caster.canReach(enumUnit, fullDamageRadius)) damageAmount = fullDamageAmount;
              else damageAmount = partialDamageAmount;
              if (enumUnit.isBuilding()) damageAmount *= buildingDamageFactor;
              enumUnit.damage(simulation, caster, false, true, CAttackType.SPELLS, CDamageType.DEMOLITION,
                      CWeaponSoundTypeJass.WHOKNOWS.name(), damageAmount);
          }
          return false;
      });
  }
  ```

* `vendor/common.j` :8266-:8286 names the six fields the same way, in the same order:
  `ABILITY_RLF_FULL_DAMAGE_RADIUS_DDA1` (`Dda1`), `:FULL_DAMAGE_AMOUNT_DDA2` (`Dda2`),
  `:PARTIAL_DAMAGE_RADIUS` (`Dda3`), `:PARTIAL_DAMAGE_AMOUNT` (`Dda4`),
  `:BUILDING_DAMAGE_FACTOR_SDS1` (`Sds1`), and `SDS6` as `ABILITY_BLF_EXPLODES_ON_DEATH` (:10235).
  Two independent sources agreeing on the order is what makes `DataA..F` = `Dda1..Dda4`/`Sds1`/`Sds6`
  a reading rather than a guess.
* `war3map.w3a`: `A03A` (the row `h06O` carries) writes `Dda1` 500, `Dda2` 10000, `Dda3`/`Dda4` 0,
  `Sds1` 1, `adur`/`ahdu` 0.01, `atar` `air,enemies,ground`; `A07D` (the row `h06P` carries) writes
  `Dda1` 500, `Dda2` 500000, no partial zone and **no** `Sds1` (a building in that blast would refuse
  rather than be priced at nothing). Site: `AWF` :5973-:5981 - the `h06O` carrier is created at
  `GetUnitLoc(attacker)`, given a 3.5 s timed life and ordered
  `IssueTargetOrderById(xWF,OrderId("selfdestruct"),sWF)` at the body its attacker hit.
* `CDamageType.DEMOLITION` is the JASS `DAMAGE_TYPE_DEMOLITION` (common.j :2348,
  `ConvertDamageType(22)`), and `CAttackType.SPELLS` the JASS `ATTACK_TYPE_NORMAL` (the same mapping
  the checkpoint-40 ability-damage block records) - outside `DAMAGE_TYPE_NORMAL`, so the port's
  `spell_damage` applies the defence-type multiplier and no armour.

What this establishes: the cast's payload is the area around the **caster** (the ordered body is only
the engine's targeting check), `Dda2` inside `Dda1` and `Dda4` outside it, times `Sds1` on a
building, with the caster killed as `doEffect` does. The port keeps it as
`CastKind::SelfDestruct` -> `WorldHost::self_destruct`, which lands an `Effect::Damage` per body the
row's `atar` allows inside `max(Dda1, Dda3)` and marks the caster dead.

What it does not claim: the engine's cast-range check on the order (the row carries no `aran`; the
base `Asds` row is not in this tree and Warsmash adds a hardcoded 128 to it), so the port accepts the
order and lands the blast where the caster stands; the `canReach` collision term of the blast (the
port measures point distance, as every other area cast records); and a blast hit on an **army** body,
which is the same `dropped_army_hits` residual every script damage to an army body has.

### What checkpoint 48 does not claim

* `A0SL` (`ANbr`, `Nbr1` 70000): **two readings disagree by five orders of magnitude**, and neither
  is the engine's own base row. `vendor/common.j` :8606 names `Nbr1`
  `ABILITY_RLF_DAMAGE_INCREASE`; Warsmash's `core/assets/abilityBehaviors/nightElfUnitActives.json`
  entry 0 (`Aroa`/`ANbr`, `onEndCasting`) creates a `createNonStackingStatBuff` of type
  `ALLATKPCT` from `getAbilityDataAsFloat("A")` and applies it to every valid target for
  `getAbilityDuration`, i.e. a **fraction**; but the field's own stock value is 10 (a creep roar that
  grants "+10 damage") and this map's row writes 70000, which as a fraction would be +7,000,000%.
  A `/anbr` row (`A0J3`) writes `Nbr1` 0 and `Roa3` 50 instead, so the map's two roar rows do not even
  use the same fields. The port refuses the write and the cast rather than pick a shape.
* `AIsr`: `SetUnitAbilityLevel(u,AIsr,+3)` (`YpF` :33909) writes the **base** row's level, whose
  ladder (`isr2` per level) is not in this tree - `A04R` is the map's 26-level copy and the map's own
  arithmetic reads `1+.01*(level-1)`, but a copy's rows are not the base's. A level clamped to 1 would
  be a number the script then reads back.
* `purge` (5), `blizzard` (3), `stampede` (3), `clusterrockets` (2), `silence` (1): unchanged, and
  the rows now sharpen the reasons. `A0Q0` (`ANst`) writes `Nst3` (damage) 0 and spawns beasts the
  port has no march for; `A0BZ` (`ANcs`) writes `Ncs1` 0 (no damage) and a 500 mana cost; `A097`/
  `A0I9` (`AHbz`) write no `atar`, no damage and no wave interval; `A0YU` (`ANsi`) writes `Nsi1` 0
  (attacks *not* prevented) yet Warsmash's silence behavior adds `DISABLE_MELEE_ATTACK`/
  `DISABLE_RANGED_ATTACK`/`DISABLE_SPELLS` unconditionally - the field's own name and the
  reimplementation's reading contradict each other, so neither is the engine's answer the port could
  price.
* `KillUnit` of an **army body**, `SetUnitX` of a lane row, `IssuePointOrderLoc move` to a dummy and
  `dreadlordinferno out of range`: unchanged from checkpoint 46/47, each for the reason recorded
  there.

## Foundation checkpoint 49 (2026-11-17): the engine's own acquisition, a cast that walks into range, and the level write that is a no-op

### engine-external:auto-acquire — what a unit with no order attacks

Source: Warsmash `Retera/WarsmashModEngine`, `main` (fetched 2026-11-17, HTTP 200, the same
reimplementation every `CAbility*` entry above cites):
`core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/CUnit.java`

* `autoAcquireTargets` (:2362-:2370) runs only while the unit has no order - the engine's own main
  loop calls it when the unit is on its default/stop behavior (:2263-:2264, "check to auto acquire
  targets").
* `autoAcquireAttackTargets` (:2406-:2423) builds a rect of `getCollisionRectangle` (or the unit's own
  point) grown by `acquisitionRange` on each side and enumerates the world's units in it
  (`game.getWorldCollision().enumUnitsInRect(tempRect, autoAttackTargetFinderEnum.reset(...))`). The
  range is the unit's `uacq` (`CUnitData` `acquire`).
* The finder (`AutoAttackTargetFinderEnum`, :3671-:3726) takes the **first** candidate that passes,
  and returns immediately when it finds one - it never compares distances, so "nearest" is not the
  engine's rule. Its tests, in order:
  * `!game.getPlayer(source.getPlayerIndex()).hasAlliance(unit.getPlayerIndex(), CAllianceType.PASSIVE)`
    - not a passive ally;
  * `!unit.isDead()`, `!unit.isInvulnerable()`, `!unit.isUnitType(CUnitTypeJass.SLEEPING)`;
  * `source.canReach(unit, source.acquisitionRange)` - inside the acquisition range;
  * `unit.canBeTargetedBy(game, source, attack.getTargetsAllowed())` - the weapon's own target list
    (`UnitWeapons.slk` `targs1`);
  * `source.distance(unit) >= source.getUnitType().getMinimumAttackRange()` - read from the `minRange`
    field with a **0** default (`CUnitData.java` :145 `MINIMUM_ATTACK_RANGE = "minRange"`, :555
    `getFieldAsInteger(MINIMUM_ATTACK_RANGE, 0)`);
  * not `(ethereal target and a non-MAGIC/non-SPELLS attack)` and not `(magic-immune target and a MAGIC
    attack with `isMagicImmuneResistsDamage`)`;
  * then `beginBehavior(attackBehavior.reset(game, OrderIds.attack, attack, unit, disableMove,
    DO_NOTHING))` - the attack itself.
* The enumeration order is the world's own unit list. The port's analogue is its presentation order
  (the same reading its `Efk3` bound and its `A11Y` blast already record for engine group order).

What the port does with it: `Caps::dummy_acquire` - an armed script dummy the handler never ordered
takes the first body of the presented world that is not an ally, not dead, not `invulnerable` (the
`Avul` marker `MapData::spell_classes` sets), not carrying a live `BuffKind::Sleep`, and within
`ArmedDummy::acquire`; it then opens the swing channel checkpoint 44 built. Two terms are stated rather
than skipped: the minimum-attack-range term is 0 for every type (the retail `Units/UnitData.slk` in this
tree, `scratch/unitdata.slk`, has no `minRange` column; no `war3map.w3u` row writes `uamn`), and the
`targs1` filter is **not** applied (the port's `UnitWeapons.slk` extract carries no target list), which
is the answer's recorded residual.

### engine-external:cast-into-range — an order past the ability's range is a walk, not a refusal

Source: the same Warsmash `main`:

* `core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/behaviors/CAbstractRangedBehavior.java`
  - `isWithinRange(simulation)` compares `unit.canReach(target, ability.getCastRange())`;
* `.../behaviors/CBehaviorMoveIntoRangeFor.java` (:37-:70) - the behavior that runs when the target is
  **not** in range: it moves the unit (`CBehaviorMove`) toward the target and only then issues the
  ordered ability (`unit.order(simulation, new COrderTargetWidget(partnerAbility.getHandleId(),
  OrderIds.smart, ...))`), i.e. the engine turns an out-of-range order into a walk followed by the cast
  - it never rejects the order for range.

What the port does with it: `Caps::inferno_approach` - a `dreadlordinferno` point order whose point is
outside the row's `aran` charges the walk as a straight line at the caster's own resolved `umvs`
(`MapData::spell_move_speed_resolved` through `SpellLayer::speeds`) and lands the row's stun at
`now + (dist - aran) / umvs` (`Buff::from` carries it). A caster whose resolved speed is 0 never
arrives: the order is accepted and the cast never happens (the engine leaves it standing). Residuals:
the engine's own path search (the port has no grid walk for a script body), and the blast is priced on
the bodies' positions at the cast rather than at the arrival.

### engine-external:ability-level-natives (checkpoint 49 extension) — the write that is a no-op

common.j :17788, on the level natives: "cannot be used to add/learn or remove/unlearn an ability". A
`SetUnitAbilityLevel(unit, abilcode, level)` on a unit that does **not** carry the ability therefore
changes nothing and answers 0 - the number `GetUnitAbilityLevel` already answers for the same row.

The map's one site is `SetUnitAbilityLevelSwapped($41497372 = AIsr, u, GetUnitAbilityLevelSwapped(...)+3)`
(:33913, inside `YpF`), and no body of this map carries `AIsr`:

* `war3map.w3a` holds exactly **one** `AIsr` byte sequence, and it is the base id of the map's custom
  copy `A04R` (`AUin`-style entry `AIsr` -> `A04R`, `isr2` written at 26 levels). `AIsr` itself is not
  overridden.
* `war3map.w3u` holds **no** `AIsr` at all (0 occurrences) while `A04R` appears 105 times, so no unit
  type's `uabi` lists the row.
* The CASC 3.0.1.24371 `AbilityData.slk` row (`scratch/cp31/AbilityData.slk`) is `alias` `AIsr`,
  `levels` 1, `comments` "Runed Bracers" - so even the base row would have one level.

What the port does with it: `Caps::level_noop` - the write is admitted, writes nothing and answers 0;
the refusal it replaces was asking for `AIsr`'s per-level ladder, which the level never reaches because
the ability is not on the body.

### What checkpoint 49 does not claim

* `SetUnitX`/`SetUnitY` of a **lane row** (3 handlers): a lane row's position is one number on the lane
  track, and the map's own writes are deliberately off-track (`PolarProjectionBJ` 115-300 units off a
  body's point), so projecting an (x, y) onto the track loses the term the write exists for.
* `IssuePointOrderLoc move` to a script dummy: a free march needs a per-dummy tick the port does not
  have (the one walk this batch priced is the *cast* walk above).
* `IssueTargetOrder(u,"attack",stage)`: the port's army has no per-unit attack order, and the story
  path that moves it is `EpisodeState`'s own.
* `KillUnit` of the **stage** body: the stage's death is the story's completion path, not a unit death.
* The acquisition's `targs1` filter (above) and the engine's enumeration order.

## Foundation checkpoint 50 (2026-11-17): the visibility booleans, the orb's armour penalty, and `summonphoenix`

Three new sources, and one reading that was already registered but not applied (a `war3map.w3a` row
stores only its modifications). Each closes a dummy-kit row the `trait` family's four `A04M` writers
were stopping on.

### engine-external:ghost-rows — `Agho` and `Apiv`

* Field: `AbilityMetaData.slk` (the mirror Step43 registers,
  `theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/AbilityMetaData.slk`) row `Gho1`:
  `field` `Data`, `slk` `AbilityData`, `index` `-1`, `repeat` `4`, `data` `1`, `type` **`bool`**,
  `useSpecific` **`Agho,Apiv`** (verbatim). `Gho2` (`data` 2) and `Gho3` (`data` 3) are the same
  shape with `useSpecific` `Agho` alone.
* Names: the map's own `vendor/common.j` :10340 `ABILITY_BLF_AUTO_ACQUIRE_ATTACK_TARGETS =
  ConvertAbilityBooleanLevelField('Gho1')`, :10345 `..._IMMUNE_TO_MORPH_EFFECTS_GHO2`, :10350
  `ABILITY_BLF_DO_NOT_BLOCK_BUILDINGS = ...('Gho3')`; the same three lines in the 1.31 JASS hints
  (`scratch/cp31/common.lua` :1517-:1519, the file checkpoint 31 registers).
* Base rows (CASC 3.0.1.24371 `AbilityData.slk`, `scratch/cp31/AbilityData.slk`): `Agho`
  comments "Ghost", `levels` 1, `targs1` `_`, `DataA1` 1 / `DataB1` 1 / `DataC1` 0, `Dur1` 0,
  `HeroDur1` 0; `Apiv` comments "Permanent Invisibility", `levels` 1, `targs1` `_`, `DataA1` 1,
  `Dur1` 2, `HeroDur1` 2.
* Map half: `h04O`'s `uabi` is `A0D9,A0DA,Avul,Aloc,A07O`; `A0DA` is an `Apiv` row writing `Gho1`
  **0**, `adur`/`ahdu` -1, `aite` 1. `h05J`, `h085`, `h0A9`, `h086` carry the bare `Agho` code,
  which the map's `war3map.w3a` does not define (the stock row is the base).
* What the port does with it: `Caps::ghost_rows`. The port models no visibility state (no native
  reads one, and no body of this map ever targets a script dummy) and `Gho2`/`Gho3` are the morph
  immunity and the building-block rule a script dummy never meets, so the one field priced is
  `Gho1`: whether the engine picks targets for the body on its own. `h04O`'s row says no, which is
  exactly why its 38,000-damage weapon deals nothing on the path `vUF` (:73878) builds - the body is
  created and never ordered. Residual: two visibility rows on one body would need the engine's own
  precedence between two `Gho1` writes; no type of this map has that shape.
* Independently corroborated: Hive "Permanent Invisibility" is a passive that leaves the unit
  invisible while it does not attack, and the object editor's "Stats - Auto Acquire Attack Targets"
  boolean is that row's first data field (the `useSpecific` column is the sheet's own statement that
  only `Agho`/`Apiv` carry it).

### engine-external:orb-corruption — `AIcb`

* Fields: `AbilityMetaData.slk` rows `Idic` (`data` 1, `type` `int`, `useSpecific`
  `AIcb,AIlb,AIpb`), `Iarp` (`data` 2, `type` `int`, `useSpecific` **`AIcb`**), `Iob5` (`data` 5,
  `type` `int`).
* Names: Tasyen's field test of `AbilityMetaData.slk` on 1.31.1 (Hive pastebin
  `b2769ab71109c3634b3115937deaa34a.24187`, fetched 2026-11-17) lists `Idic` -> "damage" (int),
  `Iarp` -> **"Armor"** (int, `useSpecific` `AIcb`), `Iob5` -> "Attack Index" (int). The JASS enum
  `wc3-ts-declarations` (`wc3ts.github.io/wc3-ts-declarations`,
  `abilityintegerlevelfield.html`) names the same code `ABILITY_ILF_ARMOR_PENALTY_IARP =
  ConvertAbilityIntegerLevelField('Iarp')`.
* Base row (CASC `AbilityData.slk`): `AIcb` comments "Orb of Corruption", `item` 1, `levels` 1,
  `targs1` `ground,air,ward`, `Dur1` 5, `HeroDur1` 5, `DataA1` 5, `DataB1` 5, `DataE1` 2,
  `BuffID1` `BIcb`. The stock item tooltip names `DataA1` as bonus damage and `Dur1` as the seconds
  the armour stays down ("Attacks reduce armor"), and the buff `BIcb`'s text is "This unit was hit by
  an Orb of Corruption; its armor is temporarily reduced".
* Behaviour: Hive thread 340840 (Pyrogasm, 2022) - "Corruption can't have a chance associated with
  it, it always fires. Corruption can't stack, it only refreshes the duration of the debuff.
  Corruption (because it's an orb effect) also will not apply when the unit auto-acquires a target
  instead of being told to attack".
* Map half: five `AIcb` rows, every one writing `Idic` 0 and `Iarp` 20/40/60/70 with a 20 s or 200 s
  duration (`A0ZM` 40/200 on `h0CD`, `A0IH` 70, `A0IG` 60, `A062` 40, `A061` 20).
* What the port does with it: `Caps::orb_corruption`. A carrier's **ordered** swing adds `Idic` to
  the swing and leaves `BuffKind::Armor { delta: -Iarp }` on the row it hit for `adur` (a lane row is
  never a hero), refreshed rather than stacked. A swing the engine's own acquisition opened carries
  nothing - the `ordered` flag on `Effect::ScriptAttack` is that distinction. Residual: `Iob5`
  selects which of a unit's attacks carries the orb and is read nowhere (every carrier here has one
  attack).

### engine-external:summon-phoenix — `AHpx` as an order-only active

* Row: CASC `AbilityData.slk` `AHpx`, comments "Blood Mage - Phoenix", `hero` 1, `levels` 1,
  `targs1` `_`, `Cast1` 0 (instant, no target), `Cool1` 180, `Cost1` 175, `Area1` 200, `DataA1` 1,
  `UnitID1` `hphx`. Its whole payload is the cast: a summoned unit.
* Order: the Hive order-id table (thread 350361, WaterKnight's list, row
  `0xD0209 | 852489 | summonphoenix | AHpx | summonphoenix`) names `AHpx`'s order string; a Hive
  thread about ordering the ability (250801) says the same ("It has to be summonphoenix"). Warsmash
  has `CAbilitySummonPhoenix` for the same ability (commit 8277a51).
* Map half: the script's own `Issue*Order` inventory is 571 call sites over 35 order names, and
  **none** of them is `summonphoenix` (0 occurrences of "phoenix" as an order), so no site of this
  map can cast the row. The two dummy kits that carry it are `h056` (`Avul` + `A080`, the decoy
  `cHo` :37775/:37804 builds) and `h0CG` (`A10P` + `Avul`, the one `sct` :69863's machine builds).
* What the port does with it: `ORDER_ONLY_BASES` gains `("AHpx", "summonphoenix")`, so a carrying
  dummy is placed and an order naming it is refused rather than answered `false`.

### The bash numbers a `war3map.w3a` row does not write

Checkpoint 47's `engine-external:bash` entry reads `Hbh1`/`Hbh2`/`Hbh3`/`adur` off the map's row.
A `war3map.w3a` entry stores only its **modifications** (the rule Step43 registers for `A904`/`A04Q`),
so a row that omits a field takes the base row's: CASC `AbilityData.slk` `AHbh` is `DataA1` 20
(chance), `DataB1` 0 (multiplier), `DataC1` 25 (bonus), `Dur1` 2, `HeroDur1` 1. Over checkpoints
47-49 the port read the omitted fields as 0, which made `A07E` (`Hbh3` 172,500, no `Hbh1`) a proc
that never fires and `A13P` (`Hbh3` 30,000, no `Hbh1`) the same. Checkpoint 50 resolves the four
numbers base-then-row (`crate::episode::spell_bashes`), the shape `spell_berserks` already takes for
its `bsk*` fields.

## Foundation checkpoint 51 (2026-11-17): the army's own ability damage, and the search's metric

Two registrations this batch, both re-reads of sources the document already cites - no new thread and no
new repository file. Both URLs were fetched again on 2026-11-17 KST with HTTP 200.

### engine-external:ability-damage-type (checkpoint 51 extension) — the two on-attack channels

No new source: Hive "Spell/Ability Damage Types and what they mean" (thread 316271, Bribe with Tasyen,
2019-06-13, last edited 2022-05-09), the same thread `engine-external:ability-damage-type` already cites and
the same table `engine-external:ability-damage-type (extended)` quotes. Its rows, verbatim:

| Damage Type | Used by Abilities | Behavior |
|---|---|---|
| Fire | ... Firebolt Immolation **Liquid Fire** Soul Burn Phoenix Fire ... | Same as Magic |
| Slow Poison | **Slow Poison** | Same as Enhanced |

What this establishes, and only this: an `Aliq` row's damage is *Fire* and an `Aspo` row's damage carries
the `Slow Poison` type - both outside `DAMAGE_TYPE_NORMAL`, so both bypass armour while keeping the
attack-type x defence-type multiplier, and neither is reduced by the target's armour value. common.j names
the two constants the port carries: `DAMAGE_TYPE_FIRE` `ConvertDamageType(8)` (:2278) and
`DAMAGE_TYPE_SLOW_POISON` `ConvertDamageType(23)` (:2353).

What it does not say: how many seconds a tick lasts or how often it lands - that is the row's own `adur`
and the base's `Dur1` (next entry).

### engine-external:ability-data-rows (checkpoint 51 extension) — `Aliq` and `Aspo`

No new source: the mirror `engine-external:ability-data-rows` already registers
(https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk,
fetched 2026-11-17, 828,697 bytes, md5 `e40541dc763c24d605a86794da9db2b3`). Its two rows, verbatim:

| alias | code | comments | levels | Area1 | Rng1 | DataA1 | DataB1 | DataC1 | DataD1 | Dur1 | HeroDur1 | Cool1 | Cost1 | Cast1 | BuffID1 | targs1 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `Aliq` | `Aliq` | Liquid Fire | 1 | 0 | - | 8 | 0 | 0.8 | 0 | 3 | 3 | 0 | 0 | 0 | `Bliq` | `structure,enemy,neutral` |
| `Aspo` | `Aspo` | Slow Poison | 1 | - | - | 4 | 0.5 | 0.25 | 1 | 5 | 1 | 0 | 0 | 0 | `Bspo,Bssd` | `air,ground,organic` |

What this establishes: `Cast1` 0, `Cool1` 0 and `Cost1` 0 on both bases - no cast time, no cooldown, no mana,
i.e. nothing the engine waits for an order to spend - and their `Dur1` 3 / 5, the duration a map row that
writes no `adur` inherits. The field identity comes from the vendored 1.31 JASS hints the document already
cites (`common.j` :8661 `ABILITY_RLF_DAMAGE_PER_SECOND_SPO1`, :8666 `..._MOVEMENT_SPEED_FACTOR_SPO2`, :8671
`..._ATTACK_SPEED_FACTOR_SPO3`, :9211 `..._MOVEMENT_SPEED_REDUCTION_LIQ2`, :9216
`..._ATTACK_SPEED_REDUCTION_LIQ3`), which name `Spo1` as damage per second and leave `liq1` as the one
number the slows are not.

What it does not: the sheet's game version is not labelled by the mirror (the caveat
`engine-external:ability-data-rows` already records), and it says nothing about *when* the engine fires an
on-attack passive - that is the map's own half: no `acdn`/`amcs`/`acas` on any `Aliq` row, and the map's own
tooltips read "공격시 매초마다 150 마법데미지 / 지속시간 3초" (`A0EG`) and "기본 공격시 단일 적 4초간 초당
2500 마법데미지" (`A0FF`).

### engine-external:path-grid-search (decision record)

No source registers this one, deliberately: the port's search over `war3map.wpm` is its own deterministic
choice (`crate::pathing`'s module document says so), and **no public source describes the engine's
pathfinder** - neither its cost function, nor its collision handling, nor its repath. Checkpoint 51 changed
that choice from a breadth-first sweep to an A* search in the grid's own metric (orthogonal 1, diagonal
`sqrt(2)`, octile heuristic), which makes the port's claim "the shortest walk over this grid" true without
claiming anything about the engine. It is recorded here so a later batch does not mistake the port's
metric for an engine citation: the engine's own route is still unmodelled, and §16 of
`rust/notes/GATE_RESEARCH_20261117.md` keeps that residual.
## Foundation checkpoint 52 (2026-11-17): the undefined rawcode, a lane row's own position, a self attack-speed aura, two bash rows, a marching dummy, and two spell payloads

### engine-external:purge — `Aprg`, the dispel loop and the row's own slow

* Source: **OpenWarcraft3 (corepunch/open-realm) "Purge" contract**, `games/warcraft-3/purge/`
  (fetched 2026-11-17, HTTP 200):
  "`CAbilityPurge` ... Casting strips every timed status from the target and deals `DataC` damage
  when `target->owner` is set (summoned). The movement slow/pause is applied only to hostile
  targets. A friendly cast still performs its dispel without adding `Bprg` or stopping movement."
  Its authored-field table: `DataA` "Movement Update Frequency" (runtime: "the initial slow"), `DataC`
  "Summoned Unit Damage", `DataD` "Unit Pause Duration", `DataE` "Hero Pause Duration", `Dur`/`HeroDur`
  the buff lifetime, `BuffID` `Bprg` (an empty `BuffID` falls back to it). Its "DataA slow" section:
  "Ubertip 'factor of DataA' means stock `DataA=5` starts at speed `1/5` ... `DataA <= 0` is a full
  stop", and "reduction lerps from that initial value down to `0` over the remaining buff lifetime".
* Field names, independently: Tasyen's `AbilityMetaData` field test on Warcraft III v1.31.1 (Hive
  pastebin `b2769ab71109c3634b3115937deaa34a`, "TasAbilityField Test", 2021-12-28): `Prg1` "Move
  Speed" (int), `Prg2` "Attack speed" (int), `Prg3` "Summoned Damage" (unreal), `Prg4` "Unit Pause",
  `Prg5` "Hero Pause", `Prg6` "Mana lose", `useSpecific` `Aprg,ACpu,AIlp,AIpg`.
* Map half: the four rows the handlers cast are `A0MP` (`Prg1` 6, `Prg3` 0, `Prg4`/`Prg5` 0.5,
  `adur`/`ahdu` 2.25, `aran` 9999), `A10W` (`Prg1` 6, `Prg4`/`Prg5` 1.25, `adur` 3), `A05R`/`A05S`
  (`Prg3` 0, `Prg4`/`Prg5` 0.3, `adur` 0.85) and `A0JS` (`Prg4`/`Prg5` 0.5, `adur` 1). Every one
  writes `Prg3` 0 or leaves it, so no cast of this map damages a summoned body.
* What the port does: `CastKind::Purge` strips every buff the port holds on the body (both
  polarities, as the `UnitRemoveBuffs` arm already records them) and, on a **hostile** body only,
  lands `BuffKind::Purge { initial, pause }` - a full stop for `Prg4` seconds, then `initial`
  (1 - 1/Prg1 for a `Prg1` above 1, 1 - Prg1 for a value in (0,1], a full stop for `Prg1 <= 0`)
  lerped to 0 over the rest of `adur`/`ahdu`. `EpisodeState::spell_move_slow` reads it beside the
  `Aslo` slow. Residuals: the engine's **positive** buffs (a bloodlust, an aura) are not held by the
  port as `Buff`s, so their strip is no number here - no body this map purges carries one; `Prg3`
  damage to a summoned body refuses (the port classifies no body as summoned); and `Prg6` (mana
  loss) is 0 on every row.

### engine-external:blizzard — `AHbz`, and the row pair that deals nothing

* Source: Tasyen's `AbilityMetaData` field test on Warcraft III v1.31.1 (Hive pastebin
  `b2769ab71109c3634b3115937deaa34a`, 2021-12-28), `AHbz` rows: `Hbz1` "Amount Waves" (int), `Hbz2`
  "Damage" (unreal), `Hbz3` "Amount Shards" (int), `Hbz4` "Factor Structure" (unreal), `Hbz5`
  "Damage over Time" (unreal), `Hbz6` "Max Wave Damage" (unreal), `useSpecific` exactly
  `AHbz,ACbz,ANrf,ACrf`. `acas` ("castTime", the sheet's own note is "(Blizzard = 1)") is the
  ability's cast point, not an inter-wave interval.
* Map half: the two rows the handlers place are `A097` (`Hbz1` 2, `Hbz2` 0, `Hbz6` 0, `aare` 500,
  `acas` absent, no `atar`) and `A0I9` (the same with `aare` 500). Both are **two waves that deal
  nothing**, with no DoT and no cap. `A03N` (`Hbz1` 2, `Hbz2` 4000, `Hbz6` 7,000,000, `aare` 800) is
  the damaging shape and keeps refusing.
* What the port does: `CastKind::Blizzard` answers a point cast whose level writes `Hbz2` 0,
  `Hbz5` 0 and `Hbz6` 0 - the cast happens and no number moves - and refuses a row with any damage
  term: neither the engine's inter-wave interval nor the bodies a base `targs1` of `_` allows is
  stated by a registered source.

### engine-external:undefined-create — `CreateUnit` of the empty rawcode

* Source: Hive thread 236196 ("Unit Won't Be Created"), Spartipilo: "'du00' isn't any valid object,
  so it returns null"; and the Troll-Brain `IsUnitTypeId` library (worldedit.free.fr forum, thread
  76329), whose whole existence is the test `set u = CreateUnit(Player(13), unitid, 0., 0., 0.)` /
  `if u != null then call RemoveUnit(u)`: an id no unit row names creates nothing and answers null.
* Map half: `iJt` (:36708) calls `CreateUnit(Player(6),mv[SJt],...)`, where `SJt` is
  `R2I(GetUnitDefaultAcquireRange(u))-2` (:36775). A body whose `uacq` is 0-2 yields a **negative**
  index; a JASS array read below 0 answers element 0, and `G9o` (:13363) never writes `mv[0]`. Every
  statement after the call (`SetUnitPathing`, `SetUnitLifePercentBJ`, `UnitAddAbility`,
  `SetUnitAbilityLevel`, `H9F`) is the engine's own no-op on a null unit, and `iJt` returns early
  for `CJt>=4`.
* What the port does: `CreateUnit`/`CreateUnitAtLoc` with rawcode 0 answers `Value::Null` and makes
  no VM unit, and `SetUnitPathing` of a null unit is the same no-op (a real unit's pathing flag stays
  refused - the port models no collision for a script body and a lane row's walk is the lane model's).

### engine-external:endurance-aura-self — the `AOae` row that reaches only its carrier

* Rows: CASC `AbilityData.slk` `AOae` ("Chieftain - Endurance Aura") - `Oae1` "Movement Speed",
  `Oae2` "Attack speed" (Tasyen's field test, `useSpecific` `AOae,AIae,SCae`). The map's `A1CU`
  (carried by `h0CP`, `dEo` :38851) writes `Oae1` 0 on all six levels and `Oae2` 0.07 per level
  (0.07 ... 0.42), `aare` **1** on every level, and `atar` "air,invulnerable,self,ground" - an
  attack-speed aura that reaches nothing but the carrier itself.
* What the port does: `MapData::spell_self_auras` admits an `AOae` row whose every level has
  `Oae1` 0 and a positive `Oae2`, with an `atar` naming `self` and neither `friend`/`player`/
  `allied`; the carrier's own swing interval (`Effect::ScriptAttack`) is
  `ua1c / (1 + Σ Isx1) / (1 + Oae2)`, and a `UnitAddAbility`/`SetUnitAbilityLevel` of such a row on a
  dummy is admitted at its own six-level ladder. The row is **not** an area aura: with `atar` naming
  no ally, the port has no body but the carrier to price it on, which is why it is not in
  `MapData::spell_dummy_auras`.

### engine-external:bash (checkpoint 52 extension) — more than one row on one carrier

* Source: Warsmash `generalPassives.json` registers a listener **per passive ability instance**
  (`AHbh`/`AOcr`/`ANdb` share one entry, and Hive 350361's bash table lists the rows as separate
  abilities), so a body carrying two bash rows rolls both on the same swing.
* Map half: `h0BH` (`A13R` `Hbh1` 35 + `A13P` `Hbh3` 30,000), `h0BI` (`A13Q` + `A13O`) and `h07I`
  (`A0RM` + `A0RQ`) all carry two. Checkpoint 50 refused them; checkpoint 52 carries the rows as a
  list (`Effect::ScriptAttack.bashes`) and rolls each, each proc adding its own `1 + Hbh2`/`Hbh3`
  and its own stun.

### engine-external:dummy-march — `move` to a script dummy, charged on the clock

* Source: common.j :15203-:15220's point-order natives name the order only; the walk itself is the
  engine's own. Warsmash's `CBehaviorMove`/`CBehaviorMoveIntoRangeFor` (already registered for
  `engine-external:cast-into-range`) are the reimplementation's statement that a unit given a point
  moves toward it at its own speed until it arrives.
* What the port does: `Caps::dummy_march` records `(from, to, speed, start)` on `VmState::marches`
  when a handler orders a script dummy to `move`/`smart` at a point, and
  `VmState::advance_marches` charges the straight line at the dummy's own speed - its
  `SetUnitMoveSpeed` write (kept on `VmUnit::move_speed`) else its type's `umvs` - before each
  timer call, so a later `GetUnitX`/`GetUnitY`/`IsUnitInRangeLoc` reads the marching position. A
  dummy whose speed is 0 never arrives and keeps standing (which is what the map's `e0J8` at :7957
  would be without its `SetUnitMoveSpeed(u,522)`). Residual: the engine's pathing search, the same
  one the point cast records.

### engine-external:lane-position — a lane row's `SetUnitX`/`SetUnitY`

* Source: common.j :16905/:16920 - "This is a low level call and ignores all pathing" - the write is
  an exact coordinate, whatever the body is. Warsmash's `CUnit.setPosition` is the same assignment.
* Map half: `WMF` (:32054-:32057) is a per-tick **slide**: `SetUnitX(u,GetUnitX(u)+Hm[i])`,
  `SetUnitY(u,GetUnitY(u)+Bm[i])`, `dm[i]=dm[i]+1` until `dm[i]>=lm[i]`, on a unit the machine
  holds - and the three handlers whose timer reaches it (`H090`/`h02U`/`h021`) hold the **lane row**
  they hit. The write is deliberately **off** the lane track.
* What the port does: `Caps::lane_position` carries the row's track number **and** an across-track
  offset (`EpisodeState::spell_offsets`, `EpisodeState::lane_point`); the presentation, a cast's
  distance, an aura's coverage and a swung dummy's range all read the pair, so the script's own
  `GetUnitX(u)+delta` arithmetic stays exact. `compat` goldens are unchanged (the episode's compat
  path dispatches no spell handler). Residual: the engine's re-pathing from an off-track point -
  the port keeps advancing the row along the track with the offset it was given.

### engine-external:cast-into-range (checkpoint 52 extension) — a unit-target order past `aran`

* Source: the same Warsmash `CAbstractRangedBehavior`/`CBehaviorMoveIntoRangeFor` pair checkpoint 49
  registered; nothing in it distinguishes a point target from a unit target.
* Map half: `h04V` (`hhou` child, no `umvs`, so the base building's 0) is ordered
  `IssueTargetOrderById(CW[EJo],OrderId("purge"),OJo)` (:52781) at a body 10,009 units away from a
  row whose `aran` is 9,999. A caster that cannot move never arrives, so the order stands and the
  cast never happens - the checkpoint-49 reading, widened from the point cast to a unit target.
  A **moving** caster still refuses: the port prices no walk-then-cast for a unit target.

## Foundation checkpoint 54 (2026-11-17): three armed types' kits - a trait button, a Channel row, a morph pair, an inventory marker, and two friendly regeneration auras

The `trait` family's three remaining `A04M` writers (`h049`'s `cHo`, `h08M`'s `sct`, `h067`/`h0AF`'s
`vUF`) are blocked one layer before their handler: `MapData::spell_armed_dummies` refuses to place the
type because of six `uabi` rows. This checkpoint settles each row from the row itself, the map's own
text (`war3map.wts`) and the registered engine data below, and prices the two that carry numbers.

### engine-external:trait-button-row - `Arsg` is an active summon the map uses as a trait button

* Sources read 2026-11-17:
  - The stock ability-function row `[Arsg] Order=spiritwolf` - the `warpack-stock-data` crate's
    mirror of `data/units/campaignabilityfunc.txt`
    (https://docs.rs/crate/warpack-stock-data/latest/source/data/units/campaignabilityfunc.txt,
    fetched 2026-11-17): `// Summon Grizzly (campaign) [Arsg] Buttonpos=0,2 Researchbuttonpos=0,0
    Order=spiritwolf`.
  - OpenWarcraft3's ability-implementation note (https://corepunch.github.io/open-realm/games/warcraft-3/ability-implementation/,
    fetched 2026-11-17): "Rexxar learns campaign ability `Arsg`, whose AbilityData base is Feral
    Spirit `AOsf` ... `Arsg` summons one `ngzc`; the base `AOsf` row summons two Spirit Wolves" -
    i.e. `Arsg` is an **active summon**, and its order is inherited from `AOsf` (`spiritwolf`).
  - Hive thread 319484's ability-code list (fetched 2026-11-17) contains `Arsg` among the
    `AbilityData.slk` codes, and Blizzard's Reforged forum thread 24826 lists "[arsg] Summon Misha".
  - The map's own text: `war3map.wts` TRIGSTR_3467 `A11O` = "T특성강화", TRIGSTR_3474 "특성강화 ::
    피안화", TRIGSTR_3475 "- 코스트 : 특성포인트 4 필요"; TRIGSTR_3113/3137 `A14M` the same row for
    "나는야 최강".
* Map half: 71 `war3map.w3a` rows have base `Arsg`; the shape is `BTNStatUp.blp` art, `aare` 0,
  `amcs` 0, `acdn` 5, `alev` 1 and an `Osf1` set to the empty rawcode - a button, not a payload. The
  three registered trait rows are `Kdt(12,$4131314f,Xtt)` (:82462), `Kdt(12,$4131344d,d9t)` (:82398)
  and `Kdt(12,$4131304f,ZIt)` (:82849) - the map's trait-use table, whose handlers the port runs
  through `TraitBook`/`env::use_trait`. No site issues `spiritwolf`
  (`grep -c spiritwolf war3map-recovered.j` is 0).
* What the port does: `ORDER_ONLY_BASES` gains `("Arsg","spiritwolf")` - checkpoint 32's rule, "a unit
  carrying an active does nothing until it is ordered, and an order naming one is refused". Placing an
  armed type that carries one therefore changes no number, and the type keeps refusing anything else.

### engine-external:channel-row - `ANcl` is the engine's own do-nothing active

* Source: the CASC `AbilityData.slk` row `ANcl`, comment "Illidan - Channel", whose only per-level
  data column is `DataF1` `channel` with `targs1` `_` (`scratch/cp31/AbilityData.slk`, the sheet
  `engine-external:ability-data-rows` registers), plus the vendored JASS hints' names for its option
  fields (`ABILITY_ILF_TARGET_TYPE` = `Ncl2`, `ABILITY_ILF_OPTIONS` = `Ncl3`,
  `scratch/cp31/common.lua`). Its order string is the stock ability-function row's
  (`[ANcl] ... Order=channel`, the same `warpack-stock-data` mirror).
* Map half: `A10O` (on `h08M`) writes `Ncl1` 0.95, `Ncl3` 1, `Ncl4` 0.95 and `acdn` 75; its payload
  is the map's own trigger (`war3map.wts` TRIGSTR_3586: "사용시 '선물상자'를 하나 획득합니다 ... 로이드,
  요르가 3초간 소환됩니다"). No site issues `channel`.
* What the port does: `ORDER_ONLY_BASES` gains `("ANcl","channel")`. The row's cast deals no damage,
  buffs nothing and moves no number, but its follow-through holds the caster (a state the port does
  not model), so an order naming it is refused - fail-closed - and the carried row itself changes
  nothing.

### engine-external:inventory-row - `AInv` is the stock Inventory marker

* Source: the `AbilityData.slk` rows whose `code` is `AInv` (`alias` `AInv` "Inventory", `Apak`
  "Inventory (Pack Mule)", `Aion`/`Aihn`/`Aien`/`Aiun` "Inventory(2 slot ...)"), each with **no**
  per-level data column at all (`scratch/cp31/AbilityData.slk`). The row grants a unit item slots;
  it has no damage, buff, aura or timer field.
* Map half: `h067`/`h0AF` carry it beside `Avul` and no `war3map.w3a` row of this map defines it (so
  the rawcode itself is the row). The port models no item and no inventory state at all - the
  checkpoint-34 item store is the map's own charge counters, not an item - so the row adds no number
  to any body the port prices.
* What the port does: the row is a **marker** in `spell_armed_dummies` (`INVENTORY_ROW`), like `Avul`
  and `Aloc`: a body carrying it carries no number.

### engine-external:regen-auras - `AUau`/`AHab` on a script dummy's own side

* Sources: the `AbilityData.slk` rows - `AUau` "Death Knight - Unholy Aura", `targs1`
  `air,ground,friend,self,vuln,invu`, `BuffID1` `BUau`; `AHab` "Arch Mage - Brilliance Aura", the same
  `targs1`, `BuffID1` `BHab`. The field names are the vendored 1.31 JASS hints
  (`scratch/cp31/common.lua`): `ABILITY_RLF_MOVEMENT_SPEED_INCREASE_PERCENT_UAU1` = `Uau1`,
  `ABILITY_RLF_LIFE_REGENERATION_INCREASE_PERCENT` = `Uau2`,
  `ABILITY_RLF_MANA_REGENERATION_INCREASE` = `Hab1`.
* What the fields mean, read as the names state them: `Hab1` is a **flat** mana per second added to
  the body's own regeneration; `Uau2` is a **fraction** by which the body's own life-regeneration rate
  is increased (`2.0` = three times the rate). The port holds each body's own rate
  (`MapData::spell_life`'s `uhpr` and `spell_mana`'s `umpr` through the parent chain), so both terms
  are exact numbers rather than invented ones.
* Map half: `A10K` (on `h08M`) writes `Uau1` 0 / `Uau2` 2.0 with `aare` 800 and `atar`
  `air,invulnerable,organic,self,ground,vulnerable,friend`; `A10M` (same type) writes `Hab1` 1.75 and
  leaves `atar` to the base row. The carrier's own tooltip (`war3map.wts` TRIGSTR_3600) states the
  three effects the same kit carries: "체력재생 +2 / 마나재생 +1.75 / 공격속도 +30%" - the numbers the
  rows hold, read by the author as flat where the engine's field name says percent; the port follows
  the field name, which is the only registered statement of the *shape*.
* What the port does: `Caps::dummy_regen_aura` admits the two bases as `AuraSpec`/`AuraSource` deltas
  and prices them where the port keeps a pool - `EpisodeState::spell_life_now`/`spell_mana_now` for an
  army body and `spell_bridge`'s script-body presentation for a dummy's own counters (which is what
  `sct` reads). A row whose `Uau1` is non-zero, or whose payload is not positive, stays out.

### engine-external:friendly-attack-aura - an `AOae` row on the carrier's own side

* Sources: the same `AOae` pair (`Oae1` movement, `Oae2` attack speed) checkpoint 31/52 registered,
  read on the other side of the target filter. `AbilityData.slk`'s stock `AOae` `targs1` is
  `air,ground,friend,self,vuln,invu`, and Warsmash's aura behavior applies a row to every unit its
  `targs` allows - the carrier included.
* Map half: three of the four types this checkpoint places carry one: `A0J8` (`h049`: `Oae1` 0,
  `Oae2` 0.45, `aare` 825), `A10J` (`h08M`: 0.3, 800), `A0D1` (`h067`/`h0AF`: 0.15, 1,250), each with
  `atar` `air,invulnerable,self,ground,vulnerable,friend`. `A0VM` (`e0AE`'s only row, 0.25, 800) is the
  same shape. A **self-only** row (`atar` naming `self` and no `friend`, the map's `A1CU`) is not this
  class: it stays `spell_self_auras`' row and is priced on the carrier's own swing alone.
* What the port does: `Caps::friendly_attack_aura` admits the friendly shape as
  `AuraSpec::attack_speed`, read in two places where the port prices a body on the carrier's side -
  the carrier's own swing interval (`interval / (1 + Σ Oae2)`, `WorldHost::attack`) and an army
  body's attack cadence inside `aare` (`EpisodeState::spell_aura_attack_speed`, the same term
  `attack_interval` takes for an item aura). A lane row's own attack is no number this port computes,
  so an enemy-side shape stays out - the residual `Caps::dummy_command_aura` already records.

## Foundation checkpoint 55 (2026-11-17 KST): the thirteen walls checkpoint 52 left, source by source

This is the research half of checkpoint 55, kept as written before the code existed (its findings
are what the code half then implemented - the ledger at the end of this section records what moved).
It takes the thirteen walls `rust/notes/GATE_RESEARCH_20261117.md` §17.3 lists (`stampede` 3,
`clusterrockets` 2, `silence` 1, a damaging `blizzard` 1, `UnitAddAbility` 4, `h040`'s
`MultiboardGetItem` 1, `h06H`'s `attack` order 1) and asks, for each, whether a **public** source
states the rule the port needs - and if it does, what the rule is.

Five sources are registered here that the tree did not have before. All were fetched on
2026-11-17 (KST); quotes are verbatim from the pages as fetched.

* **OpenWarcraft3** (corepunch, `https://corepunch.github.io/open-realm/`) - one page per ability
  family, each stating the authored field, its consumer, and the retail comparison the author made.
  The tree already cites this project for `engine-external:purge`.
* **ScrewTheTrees' Warcraft III editor ability insight document**, 2023-11-14, retail-tested on
  1.28.5.7680, mirrored at
  `https://github.com/Cokemonkey11/wc3-ability-doc/blob/main/sources/screwthetrees-wc3-editor-ability-insight-document/2023-11-14.md`.
  It states **behaviour** (what a field does in the game), not just a name - which is what the
  checkpoint-46 note called "a row's own field name is not a statement of the shape the engine
  applies it in".
* **Tasyen's `AbilityMetaData` field test**, same repository,
  `.../sources/tasyen-abilitymetadata-slk/2024-03-26.md` - the same v1.31.1 table the tree already
  cites as the Hive pastebin, but as text: `id`, editor label, type, `useSpecific`.
* **Blizzard's own `AbilityData.slk` / `AbilityMetaData.slk`**, as mirrored in
  `https://github.com/theQuazz/wc3-devkit` (`tools/widgetizer/Input/`), for the **base rows** -
  the file the audit has been calling "the `base_abilities.json` dump the tree does not ship". The
  base rows settle what a map row does not write: `targs1`, `BuffID`, `Dur`, `Area`, and the stock
  value of every `Data` field.
* The vendored `common.j` (already registered) names every RLF id the batch needs; line numbers
  below are from `rust/crates/or-ordr-core/vendor/common.j`.

The verdict table first, then one entry per wall.

| §17.3 wall | map rows (script site) | verdict | what it lands on the port's own bodies |
|---|---|---|---|
| `stampede` (`H08U`, `H0C1`, `h03G`) | `A069`, `A0L2`, `A0L3`, `A0Q0`; ordered at `:65608`/`:65617` and `:10279` | **source found** | **nothing**: every one of the four rows writes `Nst3` (damage per lizard) **0** and `Nst2` (collision radius) 0 |
| `clusterrockets` (`H0AM`, `h04P`) | `A0ST` `:53345`, `A0TZ` `:54832`, `A000` `:57068`; `A0BZ` (player row, 500 mana at level 1) | **source found** | `A000`: nothing (0 damage, 0 budget, `adur` 0); `A0ST`: a `adur`-length stun, 0 damage; `A0TZ`: 10 damage per interval capped at 10 per interval, plus the stun; a 500-mana row on a body without the mana is refused at the order |
| `silence` (`h08R`) | `A0YU` `:35582` | **source found, with one inference** | nothing it silences (`Nsi1` 0 = no channel blocked), and +20 % movement speed (`Nsi3` 0.2) for 3.25 s on the bodies its base `targs1` allows (enemies, organic) |
| damaging `blizzard` (`h01P`) | `A03N` `:72136`, `:20670`/`:20676` | **source found** | 2 waves of 4,000 magical spell damage, one wave every `acas` = 0.1 s, every body in 800 (no target filter), **0** to a structure (`Hbz4` 0) |
| `UnitAddAbility` (`H099`, `H0C9`, `h00Q`, `h024`) | `A0SL` (`ANbr`) `:53327` `battleroar`; `A086` (`ACfl`) `:19493`; `A03O` (`ACfl`) `:50718` | **source found** | `A0SL`: **+70,000 flat** attack damage for 3.5 s on the caster's own units in 99,999; `A086`: 1,500 to at most 4 bodies through a 1,700-long widening corridor (125 -> 500); `A03O`: 7,000 to at most 9 (125 -> 525) |
| `h040`'s `MultiboardGetItem` | `h040`'s own timer machine | **source found: it is not a simulation object** | nothing - the native returns a *view* handle over a cell that lives on the board |
| `h06H`'s `IssueTargetOrder attack` | the story's stage body | **source found** | the ordered body keeps that target while it is legal and closes to its own weapon range; automatic acquisition is a separate path |

What this batch does **not** claim, stated rather than implied: the exact frames of a stampede
lizard's spawn and of a cluster-rockets rocket's launch, the scatter distribution of either, which
bodies a forked wave's target count leaves out when more are in the corridor, the engine's
hard-coded ~0.9 s blizzard damage delay, and the bit values of `silenceFlags` beyond the two the
base rows exhibit (0 and 8). Each is named at the end of its entry.

### engine-external:stampede - `ANst` is a channel of lizards that are projectiles

* Source: OpenWarcraft3, "Beastmaster Stampede (`ANst` / `Arsp`)",
  https://corepunch.github.io/open-realm/games/warcraft-3/stampede/ (fetched 2026-11-17), verbatim:
  "Both are point-targeted channels, not summons." Its authored-field table:

  | field | consumer (verbatim) |
  |---|---|
  | `DataA` | "Lizards emitted per second (stock: 2)" |
  | `DataB` | "Collision radius (stock ANst rank 1: 55)" |
  | `DataC` | "Damage per lizard (stock: 60; Arsp rank 1: 80, rank 2: 130)" |
  | `DataD` | "Explosion damage radius (stock: 275)" |
  | `DataE` | "Collision-to-explosion delay (stock: 0.2 s)" |
  | `Area` | "Length of the spawn line and forward travel distance (stock: 1000)" |
  | `Dur` | "Length of emission, not lizard lifetime (stock: 30 s)" |

  and the lifecycle: "`stampede_channel_think` emits lizards at the `DataA` cadence while
  `S_SpellChannelActive()` remains true and the authored duration has not expired." - "Each lizard
  is a modelled, fixed-target server projectile with a captured caster generation." - "A per-frame
  segment sweep catches first contact with eligible non-air enemy/neutral units and authored
  debris. On contact, the projectile stops moving; after `DataE`, the blast damages all eligible
  units and debris inside `DataD` once" - "A lizard that reaches the end of its travel without
  contact disappears harmlessly." - "Stopping, moving, stunning, silencing or killing the caster
  ends future emission and the loop sound."

* The field ids, twice over: Tasyen's field test (version above) - `Nst1` "Summoned Count" (int),
  `Nst2` "Coli" (unreal), `Nst3` "Damage", `Nst4` "Aoe", `Nst5` "Delay", `useSpecific` exactly
  `ANst`; common.j :7323 `ABILITY_ILF_BEASTS_PER_SECOND` = `'Nst1'`, :9456 `BEAST_COLLISION_RADIUS`
  = `'Nst2'`, :9461 `DAMAGE_AMOUNT_NST3` = `'Nst3'`, :9466 `DAMAGE_RADIUS` = `'Nst4'`, :9471
  `DAMAGE_DELAY` = `'Nst5'`.
* The base row (`AbilityData.slk`, `alias` `ANst`, comment "Beast Master - Stampede"):
  `DataA1` 2, `DataB1` 55, `DataC1` 60, `DataD1` 275, `DataE1` 0.2, `Area1` 1000, `Dur1` 30,
  `Cost1` 150, `Cast1` 0, `targs1` `ground,structure,debris,enemy,neutral`.
* Map half: the four `ANst` rows the census can place are `A069` (`Nst1` 10, `Nst2` 0, **`Nst3`
  0**, `Nst4` 285, `Nst5` 0, `adur` 2.0, `aare` 750, `atar` structure,air,debris,enemies,neutral,
  ground), `A0L2` (7, 0, 0, 350, 0, `adur` 2.5, `aare` 950, air,ground), `A0L3` (4, 0, 0, 450, 0,
  `adur` 2.25) and `A0Q0` (the same as `A0L3` without `aare`). **Every one writes `Nst3` 0**: a
  lizard that collides deals 0 in `Nst4`, and with `Nst2` 0 the collision itself is the point
  contact. The cast is a spawn of presentation projectiles (`asat` "NagaDeath.mdl" on two rows) and
  no number.
* What the port can now do: answer an `ANst` **point** cast true with no damage when the level's
  `Nst3` is 0 (the shape `Caps::blizzard` already prices for the zero-damage rows), and keep
  refusing a row that carries `Nst3`. Residuals: the emission cadence and the spawn line's
  distribution are OpenRealm's own model, which its page itself lists as "Not proven to be exact
  retail: the spawn distribution ..., the exact frame of the first beast, whether retail allows
  explosions on travel expiry"; none of them is a number the port would need while `Nst3` is 0.

### engine-external:cluster-rockets - `ANcs` is an interval budget, and the rockets are presentation

* Source: OpenWarcraft3, "Goblin Tinker: Cluster Rockets ...",
  https://corepunch.github.io/open-realm/games/warcraft-3/goblin-tinker/ (fetched 2026-11-17),
  verbatim:

  ```text
  - `DataA`: damage per damage interval, 11.25/18.75/27.5 at spell ranks 1/2/3.
  - `DataB`: 0.25-second interval.
  - `DataC`: the presentation-only number of rockets, 6/12/18. Each rocket does not independently apply `DataA` damage.
  - `DataD`: shared damage budget per interval, 105/195/300. Damage is scaled to this budget before integer distribution and capped after rounding.
  - `DataE`: structure damage multiplier, 1 in stock TFT.
  - `DataF`: 1.01-second damage-sequence window, yielding four 0.25-second pulses.
  - `BNcs`: 1.01-second stun applied to eligible ground victims; air targets can take damage when allowed by `targs` but are not stunned.
  ```

* The same shape, independently, in Warsmash's `CAbilityClusterRockets`
  (`core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/abilities/skills/neutral/tinker/CAbilityClusterRockets.java`,
  fetched 2026-11-17): `populateData` reads `DATA_A` -> `damage`, `DATA_B` -> `damageInterval`,
  `DATA_C` -> `missileCount`, `DATA_D` -> `maximumDamagePerWave`, `DATA_E` -> `buildingReduction`,
  `DATA_F` -> `effectDuration`, and `doChannelTick` stuns only in the **first** wave and damages
  every later one:

  ```java
  if (currentWave == 1) {
      // stun
      for (final CUnit damageTarget : damageTargets) {
          damageTarget.add(simulation, new CBuffStun(..., getDurationForTarget(damageTarget)));
      }
  } else {
      float damagePerTarget = this.damage;
      if ((damagePerTarget * damageTargets.size()) > maximumDamagePerWave) {
          damagePerTarget = maximumDamagePerWave / damageTargets.size();
      }
      final float damagePerTargetBuilding = damagePerTarget * (buildingReduction);
      ...
      damageTarget.damage(simulation, unit, false, true, CAttackType.SPELLS, CDamageType.FIRE, ...);
  ```

* Field ids: Tasyen - `Ncs1` "Damage", `Ncs2` "Intervale", `Ncs3` "Missiles" (int), `Ncs4` "Max
  Dmg", `Ncs5` "Factor", `Ncs6` "Duration", `useSpecific` `ANhs,ANcs,ANc1,ANc2,ANc3` (`Ncs6` without
  `ANhs`); common.j :9531 `DAMAGE_AMOUNT_NCS1`, :9536 `DAMAGE_INTERVAL_NCS2`, :7353
  `MISSILE_COUNT` = `'Ncs3'`, :9541 `MAX_DAMAGE_NCS4`, :9546 `BUILDING_DAMAGE_FACTOR_NCS5`, :9551
  `EFFECT_DURATION` = `'Ncs6'`.
* The stun is a buff, not a data number: ScrewTheTrees tags Cluster Rockets "[Damage Over Time]
  [AOE Disable] [Healing Over Time] [Healing]", and its "Healing Spray" entry (a copy of the same
  ability) says "If enemies are part of targets allowed, they will be stunned." The base row names
  `BuffID1` `BNcs` with `Dur1` 1.01, so a row that writes no `abuf` stuns for the row's own `adur`.
* Base row: `ANcs` "Tinkerer - Cluster Rockets (Level 0)", `DataA1` 8.75, `DataB1` 0.25, `DataC1`
  6, `DataD1` 105, `DataE1` 1, `DataF1` 1.01, `Area1` 200, `Cost1` 70, `targs1`
  ground,enemy,neutral,structure.
* Map half (five rows, three cast by the script, one the player's):

  | row | `Ncs1` | `Ncs2` | `Ncs3` | `Ncs4` | `Ncs6` | `aare` | `adur` | `amcs` | what a cast does |
  |---|---|---|---|---|---|---|---|---|---|
  | `A000` `:57068` | 0 | 0.15 | 10 | 0 | 2.1 | 400 | **0** | 0 | nothing: 0 damage, 0 budget, a 0-second stun |
  | `A0ST` `:53345` | 0 | 0.14 | 26 | 0 | 2.1 | 450 | 1.0 | 0 | a 1.0 s stun, 0 damage |
  | `A0TZ` `:54832` | 10 | 0.06 | 10 | 10 | 1.0 | 400 | 1.0 | 0 | 10 per interval, capped at 10 per interval, plus the 1.0 s stun |
  | `A04D` | 0 | 0.14 | 26 | 0 | 2.1 | 450 | 1.0 | 0 | the same shape as `A0ST` |
  | `A0BZ` | 0 | 0.2 | 28 | 700,000,000 | 2.0 | 450 | 1.0 | **500 / 333 / 0** | a 1.0 s stun, 0 damage, and a **500-mana** first level |

  All five write `atar` `structure,air,enemies,neutral,ground`; `A0BZ` is the map's own player row
  (`SetUnitAbilityLevel(...,2)`/`3` at `:5519`/`:7299`), and its 500-mana level 1 is the one number in
  this family that can refuse a cast outright - which the port's `amcs` rule already answers
  (`CastSpec::levels[].cost`; "With less mana than that the engine refuses the order").
* What the port can now do: price a `clusterrockets` **point** cast as `Ncs1` per body per `Ncs2`
  second for `Ncs6` seconds, per-wave total bounded by `Ncs4` (0 = uncapped, the base's own
  convention), a structure multiplied by `Ncs5`, then a stun of `adur` on the ground bodies, with
  `Ncs3` missiles as presentation only. A row with `Ncs1` 0 and `adur` 0 (`A000`) is the "cast
  answers true and changes no number" shape. Residuals: the rocket scatter and launch frames are
  Warsmash's `MISSILE_ARRIVAL_DELAY`/`PER_ROCKET_DELAY` constants (a reimplementation, not a
  documented number), and whether a per-wave budget rounds before or after the split is the
  integer-distribution detail OpenRealm states but the port does not need while `Ncs1` is 10 with a
  10 cap on one body.

### engine-external:silence-flags - `Nsi1` is a flag set, and `Nsi3`/`Nsi4` are signed fractions

* Field ids: Tasyen - `Nsi1` (**no editor label**) with the type **`silenceFlags`**, `Nsi2` "Miss
  Chance", `Nsi3` "Move Speed", `Nsi4` "Attack speed", `useSpecific`
  `ANsi,ACsi,ANdh,Aclf,AIse,AIfg`; common.j :7208 `ABILITY_ILF_ATTACKS_PREVENTED` = `'Nsi1'` (an
  **integer** level field), :9026 `ABILITY_RLF_CHANCE_TO_MISS_PERCENT` = `'Nsi2'`, :9031
  `MOVEMENT_SPEED_MODIFIER` = `'Nsi3'`, :9036 `ATTACK_SPEED_MODIFIER` = `'Nsi4'`.
* What each field does, from the ability family that shares the four ids. ScrewTheTrees' "Silence"
  entry (`ANsi ACsi AIse`) says: "This is like “Cloud” except it’s not a channel." and "Same notes
  from the “Data - xxx” field in Cloud apply." Its "Cloud" entry (`Aclf`) then states, verbatim:

  ```text
  - “Attack Speed Modifier” and “Movement Speed Modifier”
      - At any value over 0.0 the speed increases by that amount (i.e. at 1.0 the attacks are twice as fast), this includes the animation.
      - At any value below 0.0 the speed decreases by that amount (i.e. at -.5 the attacks should be twice as slow) includes the animation.
  - Attacks Prevented turns off all kinds of the defined attack types, i.e. “Melee” would be melee attacks from footmen and ”Ranged” would be ranged attacks from archers and "Special" disables attacks that only have "Tree", "Debris" or "Wall" in the "Combat - Attack x - Targets Allowed" field ...
      - Spells refer to the casting of spells, effectively it’s an AOE channeled “silence”.
  - Chance To Miss is essentially just a value between 0.0 and 1.0 where it all units affected by the cloud (not units outside) gets a chance to miss on their attacks.
      - A 0.40 chance to miss would be a 40% chance to miss.
  ```

  So `Nsi1` is a **set** of channels to block (attacks by type, and spells), `Nsi2` a miss chance,
  and `Nsi3`/`Nsi4` are **signed fractions**: positive raises the speed, negative lowers it.
* The base row (`ANsi` "Dark Ranger - Silence"): `DataA1` **8**, `DataB1`/`DataC1`/`DataD1` 0,
  `Area1` 200, `Dur1` 16, `HeroDur1` 8, `Cost1` 75, `targs1` air,ground,enemy,organic,neutral.
  The stock ability silences spells and nothing else, so **8 is the stock flag word for "spells"**
  (the inference this entry carries; the flags' individual bit values are not stated by any of the
  sources above) and **0 blocks no channel at all**.
* Map half: `A0YU` ("!0807_꺼지지않는상처", ordered at `:35582`
  `IssuePointOrderByIdLoc(...,OrderId("silence"),...)`) writes `Nsi1` **0**, `Nsi2` 0, `Nsi3`
  **0.2**, `Nsi4` 0, `aare` 600, `adur`/`ahdu` 3.25, `abuf` `B05L`, and no `atar` (so the base's
  air,ground,enemy,organic,neutral applies). Read against the two sources above: the cast blocks
  **no** channel and gives the affected bodies **+20 %** movement speed for 3.25 s.
* What the port can now do: a `silence` point cast whose level writes `Nsi1` 0 lands no spell
  silence (so the "a silence has no term in a port whose lane rows cast nothing" refusal no longer
  applies to this row) and a `Nsi3`/`Nsi4` fraction as a **speed** modification on the bodies the
  row's `atar` (else its base `targs1`) allows, for `adur`/`ahdu` - `Nsi3` 0.2 raising a lane row's
  speed by a fifth while the buff lives. Residuals: the flag bits (only 0 and 8 are observed), and
  whether a positive `Nsi3` on a lane row should also scale the port's own track slide rather than
  only a script dummy's `SetUnitMoveSpeed` - the engine states the fraction, not which of the port's
  two movement models it lands on.

### engine-external:blizzard-waves (checkpoint 55 extension) - the interval is `acas`, the cap is per wave, the building factor is a multiplier, and `_` is no filter

* Source: ScrewTheTrees' "Blizzard" entry (`AHbz`, 1.28.5.7680), verbatim:

  ```text
  - "Value - Cast Time" is the interval between waves.
      - Setting this value to 0.01 or below triggers only 1 Wave ...
      - Setting this value to 0.02 or above causes it to trigger correctly.
      - Has a Hardcoded damage delay (ca. 0.9 seconds) to fit the default Blizzard Shard falling.
  - "Data - Damage" Defines Wave-Damage
      - Heals with Damage equal to 0 or below and does not trigger Damage-Events in that Case.
      - Deals magical spell-damage with Damage above 0.
  - "Value - Max Damage" Defines the maximum Damage of one Wave
      - At 0 a Wave can deal Unlimited Damage.
      - Above 0 Damage will be split equally to all affected targets, if a Wave would deal to much damage.
  - "Data - Building Reduction":
      - Blizzard gave it a wrong Name. It's a simple Multiplier.
      - Setting it to 0 -> No damage/Healing to buildings.
      - Setting it between 0 and 1 -> buildings take reduced damage/Healing.
      - ...
      - Does only work on the Wave-Damage.
  - "Data - Damage a second" Defines Buff DpS
      - Deals magical Spelldamage.
      - First hit is instantly applied at Wave Impact.
  ```

* The same rule in Warsmash's `CAbilityBlizzard` (fetched 2026-11-17): `populateData` reads
  `DATA_A` -> `waveCount`, `DATA_B` -> `damage`, `DATA_C` -> `shardCount`, `DATA_D` ->
  `buildingReduction`, `DATA_E` -> `damagePerSecond`, `DATA_F` -> `maximumDamagePerWave`, and then

  ```java
  this.waveDelay = getCastingTime();
  setCastingTime(0); // dont use the casting time field normally
  ```

  so a reimplementation and a retail test agree on the one number this wall was missing: **the
  inter-wave interval is the ability's own cast time**. (The fan table that lists Blizzard's own
  rank 1 as "6 waves at 30 damage each" - `http://lovewarcraft3.blogspot.com/2011/03/human-class-1the-noble-heros.html`
  - is the same statement: the stock 1.0 s cast time and six waves is a six-second Blizzard.)
* `targs1`: the base `AHbz` row writes `_`, and so does `ANrf` (Rain of Fire) - 341 of the 799 rows
  in `AbilityData.slk` do, including every ability whose targeting is not authored
  (`AHwe` Water Elemental, `AHpx` Phoenix). The table the port needs is a fan table's own "Allowed
  Targets" column for Blizzard, which reads **"N/A"**, beside "Blizzard is an area effect spell.
  This spell will damage all units including friendly units." The port already reads `_` that way
  (`targets_allow_parts` skips an empty/`_` word and falls back to the category defaults, i.e. every
  type and every relation), so `_` needs no new rule - only the note that the map's rows write no
  `atar` and therefore inherit it.
* Base row (`AHbz` "Arch Mage - Blizzard"): `DataA1` 6, `DataB1` 30, `DataC1` 6, `DataD1` 0.5,
  `DataE1` 0, `DataF1` 150, `Area1` 200, `Cast1` 1, `BuffID1` `BHbd,BHbz`, `targs1` `_`.
* Map half: `A03N` ("!0227_유성화산", ordered at `:72136` `IssuePointOrderLoc(ght,"blizzard",Xht)`
  and by id at `:20670`/`:20676`) writes `Hbz1` 2, `Hbz2` **4000**, `Hbz4` **0**, `Hbz6`
  7,000,000, `Hbz3` 0, `Hbz5` 0, `acas` **0.1**, `aare` 800, `acdn` 0, `abuf` none, `atar` none.
* What the port can now do: two waves, each 4,000, `acas` (0.1 s) apart, capped per wave at
  `Hbz6` (7,000,000 - no effect at 4,000 a body), **0 to a structure** because `Hbz4` is the
  multiplier, every body inside 800 (the `_` reading above), typed magical (`ATTACK_TYPE_SPELLS`).
  Residual: the hard-coded ~0.9 s shard-fall delay before a wave's damage lands, which
  ScrewTheTrees states as an observation ("ca. 0.9 seconds") rather than a field - the port lands
  the waves on the clock and records it, the way it does for the chain's jump spacing.

### engine-external:battle-roar - `Nbr1` is a **flat** damage increase, not a fraction

* Source: ScrewTheTrees' "Battle Roar" entry (`ANbr`, 1.28.5.7680), verbatim: tags
  "[Copy] [Unused] [Flat Damage Increase] [Flat Damage Decrease] [Flat Armor Increase] [Flat Armor
  Decrease] [Healing Over Time]"; notes "Judging by the 4 levels it was very likely intended for the
  rexxar campaign."; and three behaviours:

  ```text
  - It’s a copy of Roar, except it has a separate order string and buff.
  - Stacks with “Roar”
  - Unlike roar, it provides a flat damage increase.
  ```

  The contrast is the entry's own: its "Roar" entry (`Aroa Ara2 ACr1 ACro`) carries the tags
  "[Percent Damage Increase] [Percent Damage Decrease] ..." and its field is "Data - Damage/Defense
  Increase". So the tree's `engine-external:roar-family` reading of `Roa1` as a **fraction** stands
  for `Aroa`/`Acht`, and `Nbr1` is the **flat** sibling.
* Field ids: Tasyen - `Nbr1` "Damage" (unreal), `useSpecific` exactly `ANbr`; common.j :8606
  `ABILITY_RLF_DAMAGE_INCREASE` = `'Nbr1'`.
* Base row (`ANbr` "Battle Roar"): `DataA1` **10**, `Area1` 650, `Dur1`/`HeroDur1` 10, `Cost1` 50,
  `Cool1` 25, `BuffID1` `BNbr`, `targs1` air,ground,friend,self - a stock +10 flat damage for ten
  seconds, which is what a "flat increase" looks like on a stock row (a fraction would sit at 1.10).
* Map half: `A0SL` ("E_0705_호크개틀링") writes `Nbr1` **70000**, `aare`
  99,999, `adur`/`ahdu` 3.5, `acdn` 0, `abuf` `B062`, `atar` `invulnerable,sapper,ground,player`,
  and is cast by the map's per-player helper `FA[Gmo]` - created with `A0SL` at `:53290` and
  ordered `battleroar` at `:53327` (`IssueImmediateOrderById(FA[Gmo],OrderId("battleroar"))`), the
  creation block repeated in each neighbouring branch (`:53309`, `:53322`, `:53337`). Read against
  the source: **+70,000 flat attack damage for 3.5 s on the caster's own ground units in 99,999**
  - not a 70,000-fold multiplier, which is the reading the checkpoint-52 note left open ("a fraction
  and a flat amount still differ by five orders of magnitude").
* What the port can now do: a `battleroar` **immediate** cast whose payload is a [`BuffKind`]
  carrying a **flat** damage term (the existing one is the `Roa1` fraction) on the bodies `atar`
  names inside `aare` for `adur`/`ahdu`. Residual: none of the buff's own presentation, and
  "Stacks with Roar" is untestable here because no body of this map holds both.

### engine-external:forked-lightning - `ANfl` is the same travelling wave as `AUcs`, with a target count instead of a damage cap

* Field ids: Tasyen - `Ocl1` "Damage" (unreal), `Ocl2` "Target Count" (**int**), `Ucs3` "Distance
  Traveled", `Ucs4` "Final Area", and all four name **`ANfl`** in `useSpecific`
  (`AOcl,AOhw,ACcl,AChv,ANfl` for `Ocl1`/`Ocl2`; `AUcs,ANbf,ACbc,ACbf,ACca,ACcv,ANfl` for
  `Ucs3`/`Ucs4`) - which answers the checkpoint-46 doubt ("fields the `ANfl` base does not carry"):
  the base does carry them. common.j :7886 `DAMAGE_PER_TARGET_OCL1`, :6688
  `NUMBER_OF_TARGETS_HIT` = `'Ocl2'`, :7861 `DISTANCE_UCS3`, :7866 `FINAL_AREA_UCS4`.
* `ANfl`'s identity and the meaning of its damage: ScrewTheTrees' "Forked Lightning" entry - RawCode
  "ANfl ACfl", "Casting by AI: Spammed on enemy heroes and/or clusters of 2+ enemy units.", and
  "”Data - Damage per target” - Negative values cause healing instead." (`ACfl` is therefore the
  map's own alias of this base, not a foreign row.)
* The geometry, from the wave the same fields belong to: OpenWarcraft3, "Travelling Carrion Swarm
  and Crushing Wave", https://corepunch.github.io/open-realm/games/warcraft-3/carrion-wave/
  (fetched 2026-11-17), verbatim: "The clicked point determines direction only. Ability `DataC`
  determines the travelled distance, `Area` the initial half-width, `DataD` the final half-width,
  `DataA` damage per eligible target, and `DataB` the total damage cap (zero means uncapped)." -
  "Eligible target centres must project within the current finite swept interval; the lateral test
  includes the target collision radius." - "Targets already hit are remembered by saveable `CWht`
  identity markers and cannot be hit again by later segments of the same wave."
  For `ANfl` the same field **positions** carry `Ocl1` (data A, damage per target), `Ocl2` (data B,
  **target count**) and `Ucs3`/`Ucs4` (data C/D, distance and final half-width) - so a forked wave
  differs from a carrion swarm in exactly one term: it stops after `Ocl2` bodies instead of after a
  total-damage cap, and it must therefore **not** read its data-B as a cap.
* Base row (`ANfl` "Sea Witch - Forked Lightning"): `DataA1` 85, `DataB1` 3, `DataC1` 900,
  `DataD1` 300, `Area1` 125, `Cost1` 110, `Cool1` 11, `Dur1` 0.7, `targs1`
  air,ground,enemy,neutral,organic (organic, i.e. a structure is not a candidate).
* Map half: `A086` ("U_0102_에넬특별더미") `Ocl1` 1500, `Ocl2` 4, `Ucs3` 1700, `Ucs4` 500, `adur`
  0.55, `aran` 1750, `atar` none; `A03O` ("U_0229_리젝트 다이얼") `Ocl1` 7000, `Ocl2` 9, `Ucs3`
  1700, `Ucs4` 525, `adur` 0.55, `aran` 1750, `atar` none. Both are added to a fresh `h0F5` dummy
  and cast at the struck body in the same block: `UnitAddAbility(Pdt,$41303836)` `:19490` then
  `IssueTargetOrder(Pdt,"forkedlightning",hdt)` `:19493`; `UnitAddAbility(McF,$4130334F)` `:50717`
  then `IssueTargetOrderById(McF,OrderId("forkedlightning"),gcF)` `:50718`. Note the order shape: a
  **unit**-target order on a point-target base, i.e. "cast it at that body's point", and a dummy
  whose `aran` 1750 the target is already inside.
* What the port can now do: a `forkedlightning` cast from the caster toward the ordered body's
  point, the corridor `Ucs3` long and its half-width interpolating from `aare` (else the base 125)
  to `Ucs4`, every organic enemy body whose centre projects inside the swept interval hit **once**
  for `Ocl1`, at most `Ocl2` of them, typed magical - the port's existing
  [`CastKind::CarrionSwarm`] corridor with one new term (`max_targets` `/Ocl2/`) and no data-B cap.
  Residual: which bodies the count leaves out when more are in the corridor (the engine's group
  order, the same residual `Efk3` already carries), and the wave's travel time (the port lands the
  hits with the cast, as it does for the carrion wave).

### engine-external:multiboard-item - a cell view, not a number

* Source: the vendored `common.j` (:23455), verbatim from its doc comment: "Acquires and returns a
  new handle for the multiboard cell." - "Because a new handle is created each time, the handle
  must be freed with `MultiboardReleaseItem`. The handle is different even if you retrieve the same
  cell of the multiboard (v1.32.10, Lua)." - "The parameter order of `row` and `column` is (y,x) if
  you think of coordinates."
* The object model, from OpenWarcraft3's "Multiboard And TextTag JASS Natives"
  (https://corepunch.github.io/open-realm/games/warcraft-3/multiboard-and-texttag/, fetched
  2026-11-17), verbatim: "`multiboarditem` | `level.multiboard_items[]` | Refcounted view into one
  cell; `ReleaseItem` frees the view" - "Destroying a multiboard sets `item->board = -1` so
  outstanding item handles no longer mutate cells. **Cell data lives on the board, not on the item
  view.**" - and of the display: "`MultiboardDisplay` / `MultiboardMinimize` / `SetTextTagVisibility`
  follow the leaderboard local model".
* What the port can now do: answer `MultiboardGetItem` with an opaque handle (a new value per call,
  as the doc states) and `MultiboardReleaseItem`/`MultiboardSetItem*` as writes to the board's own
  store, none of which is a body or a number. `h040`'s remaining six rollbacks are this native
  inside its own timer machine - a presentation object, which is what §17.3 already called it; the
  difference now is that the record states it, so the port can hand back a handle instead of
  refusing the dispatch. Residual: no multiboard is ever *displayed* by this map's lane model, so
  the port keeps no cell contents it would need to answer a later `MultiboardGetItem` read - the
  one gap a wider `h040` fix would hit if the handler read a cell it had written.

### engine-external:attack-order - an explicit target is the target

* Source: the vendored `common.j` :19098 `native IssueTargetOrder takes unit whichUnit, string
  order, widget targetWidget returns boolean`; the order is accepted with the widget as its target.
* The rule that makes it more than a no-op, from OpenWarcraft3, "Warcraft III Group Attack And
  Chase Gaps" (https://corepunch.github.io/open-realm/games/warcraft-3/group-attack-chase-gaps/,
  fetched 2026-11-17), verbatim: "Each unit owns an independent Attack order and resolves the
  current compatible Attack 1/Attack 2 profile at use sites. **The explicit `goalentity` remains the
  target while legal; automatic target search is a separate path.**" - "`attack_target_distance()` is
  shared by maximum- and minimum-range checks. It measures from the attacker's collision edge to a
  unit/destructable collision edge".
  And of when the order exists: OpenWarcraft3's "Warcraft III Issued Target and Point Order Events"
  (https://corepunch.github.io/open-realm/games/warcraft-3/issued-target-order-events/) -
  "`G_IssueUnitTargetOrder()` publishes accepted movement/combat/repair target orders at submission
  time."
* Map half: `h06H`'s order names the story's stage body - a world unit the port presents as
  `Body::Stage`, which the port's army has no per-unit attack order for (§17.3). The engine's
  reading is: the ordered body becomes the order's target and stays it while it is a legal target,
  and the attacker closes to its own weapon range before swinging.
* What the port can now do: carry an explicit target on a world body's order (`VmUnit::order`
  already holds the order id; the target is the new term), read it before the checkpoint-49
  auto-acquire candidate (`Caps::dummy_acquire`), and charge the approach through the existing
  `cast_range_stand` walk. Residual: the engine's attack-facing tolerance and its surround
  allocation, which OpenWarcraft3 itself lists as gaps.

### What the code half of CP55 would need, per base

Stated so the next batch starts from numbers rather than a search. Every value below is the
**stock** `AbilityData.slk` row, i.e. what a map row that leaves a field alone inherits - the
"base row" the audit has been calling missing.

| base | stock row the parse table must carry | the map rows that write no field of their own |
|---|---|---|
| `ANst` "Beast Master - Stampede" | 1 level; `Nst1` 2, `Nst2` 55, `Nst3` 60, `Nst4` 275, `Nst5` 0.2; `Area` 1000; `Dur` 30; `Cost` 150; `Cast` 0; buff `BNst`; `targs1` ground,structure,debris,enemy,neutral | `A0Q0` (no `aare`) |
| `ANcs` "Tinkerer - Cluster Rockets (Level 0)" | `Ncs1` 8.75, `Ncs2` 0.25, `Ncs3` 6, `Ncs4` 105, `Ncs5` 1, `Ncs6` 1.01; `Area` 200; `Dur` 1.01; `Cost` 70; buff `BNcs`; `targs1` ground,enemy,neutral,structure | `A0BZ` writes no `Ncs5` (the structure factor is the base's 1) |
| `ANsi` "Dark Ranger - Silence" | 1 level; `Nsi1` 8, `Nsi2` 0, `Nsi3` 0, `Nsi4` 0; `Area` 200; `Dur` 16; `HeroDur` 8; `Cost` 75; buff `BNsi`; `targs1` air,ground,enemy,organic,neutral | `A0YU` writes **no `atar`** - without the base `targs1` the port's empty word set allows every relation and the buff would land on the caster's own bodies |
| `ANbr` "Battle Roar" | 1 level; `Nbr1` 10; `Area` 650; `Dur`/`HeroDur` 10; `Cost` 50; buff `BNbr`; `targs1` air,ground,friend,self | `A0SL` writes its own `atar`, `adur`, `ahdu` and `aare` |
| `ANfl` "Sea Witch - Forked Lightning" | `Ocl1` 85, `Ocl2` 3, `Ucs3` 900, `Ucs4` 300; `Area` 125; `Dur` 0.7; `Cost` 110; no `BuffID`; `targs1` air,ground,enemy,neutral,organic | `A086`/`A03O` write no `atar` and no `aare` - both the filter and the corridor's near half-width are the base's |
| `AHbz` "Arch Mage - Blizzard" | already in the tree as `AHBZ_ROW`; the base's `targs1` is `_`, which the parse table's `""` already expresses, and its `BuffID` `BHbd,BHbz` is presentation only | `A03N` writes no `atar` (and needs none) |

Three shapes are new to `CastLevel` rather than to a base row: a **flat** damage buff (`Nbr1`, beside
the `Roa1` fraction the tree already carries), a **target count** on a travelling wave (`Ocl2`,
beside the `Ucs2` damage cap the carrion wave carries - and a forked wave must not read its data-B
as that cap), and a **per-interval damage budget** with a structure factor (`Ncs1`/`Ncs2`/`Ncs4`/
`Ncs5`/`Ncs6`). The `stampede`, `silence` and `multiboard`/`attack` walls need no new field: the
first two are casts whose numbers are 0 on the map's rows except `Nsi3`, and the last two are a
presentation handle and an order target.

### What the code half did (2026-11-17, `Caps::CP55`)

The eight `Caps` fields this section's bases needed, one per refusal, and what each answers:

| field | base | answer |
|---|---|---|
| `Caps::stampede` | `ANst` | a point cast whose `Nst3` is 0 answers true and changes no number; a row carrying `Nst3` refuses |
| `Caps::cluster_rockets` | `ANcs` | `Ncs1` per body per `Ncs2` for `Ncs6`, a wave held to `Ncs4 / n`, a structure multiplied by `Ncs5`, then `adur` of stun on the **ground** victims of the first wave |
| `Caps::silence` | `ANsi` | `Nsi3`/`Nsi4` as signed speed fractions for `adur`/`ahdu`; a row writing `Nsi1` refuses (a channel block has no term in this port) |
| `Caps::blizzard_damage` | `AHbz` | `Hbz1` waves of `Hbz2`, `acas` apart, capped per wave by `Hbz6`, `Hbz4` on a building, every body in `aare` (`_` = no filter) |
| `Caps::battle_roar` | `ANbr` | `Nbr1` as a **flat** attack-damage increase on the bodies `atar` names |
| `Caps::forked_lightning` | `ANfl`/`ACfl` | the `AUcs` corridor with `Ocl2` as a **target count** (never as a damage cap) |
| `Caps::multiboard_item` | - | `MultiboardGetItem` answers a new view handle per call; the family's writes are presentation |
| `Caps::body_attack_order` | - | `IssueTargetOrder(body,"attack",target)` keeps the explicit `goalentity` on the body's order |

The layer's dispatch with that configuration (`LAYER_CAPS = Caps::CP55`) completes **all 272**
handlers of the 400-dispatch sample - `SAMPLED_CLEAN` is 272 long, nothing dropped, the same order -
which is the gate this tree has been counting towards. The thirteen the note above names are exactly
the ones that moved: `H08U`/`H0C1` (`stampede`), `H0AM`/`h04P` (`clusterrockets`), `h08R` (`silence`),
`h01P` (the damaging `blizzard`), `H099`/`H0C9` (`A0SL`), `h00Q`/`h024` (`A086`/`A03O`), `h040`
(`MultiboardGetItem`) and `h06H` (the `attack` order). The 272 x 400 pin was measured in slices over
every index (0-20, 20-36, 36, 37, 38-60, 60-100, 100-140, 140-180, 180-220, 220-272): 272 handlers,
`clean=272`, `order_ok=true` in every slice, no dispatch error, no drop.

Residuals this batch records rather than guesses:

* the map's own `atar` on `A0SL` (`invulnerable,sapper,ground,player`) requires the **sapper** class,
  which no army type of this map carries (`h013` is `giant`/`invulnerable`), so the roar lands on no
  body the port presents - the payload is priced, its landing site in this map's own world is empty;
* `A0YU`'s `atar` is absent, so the base's `air,ground,enemy,organic,neutral` applies - and the port's
  lane rows are `air` (`o00I`'s `utar` is `air` alone), so the cluster rockets' stun ("air targets ...
  are not stunned") and the silence's speed buff are read against that class set;
* the engine's own ~0.9 s shard fall before a blizzard wave lands, and the rocket scatter/launch
  frames - the port lands waves on its clock, the residual the chain's jump spacing already carries;
* the script's own `A0ST` cluster rockets and `A086`/`A03O` forked wave are aimed across the
  port's presentation gap in four machines (`H099`/`H0C9` 145 of 600 ticks, `h00Q`/`h024` 28/56), the
  same `carrionswarm`/`chainlightning` out-of-range entries `episode::tests` pins.

## Checkpoint 56 (2026-11-18): the weapon's own targets-allowed column, and the three gate lists re-read

### engine-external:weapon-targets

- URL: https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87/tools/widgetizer/Input/UnitWeapons.slk
  (fetched 2026-11-18 KST from the ORD LAB box, HTTP 200; the page is the Syndicate-of-Sylk text form of
  `Units/UnitWeapons.slk`, the same mirror `unit::BASE_ATTACK_TYPE_ROWS` is cross-checked against)
- Verbatim (the header row, as the file writes it): `C;X1;Y1;K"unitWeapID"` ... `C;X17;K"targs1"` ...
  `C;X22;K"atkType1"` - i.e. `targs1` is a column of the base weapon table, and it sits beside
  `weapType1`/`rangeN1`/`atkType1`, not among the fields the object editor writes.
- Cell values for the sixteen rows `unit::BASE_WEAPON_ROWS` carries (transcribed from the same file,
  column `targs1`):
  `Hvwd` ground,structure,debris,air,item,ward,wall;
  `hfoo` / `hpea` / `ogru` ground,structure,debris,item,ward;
  `hrif` / `nfgo` / `otbk` ground,structure,debris,air,item,ward;
  `ewsp` / `hbla` / `hhou` / `hvlt` / `ncp2` / `ndog` / `nfro` / `nrac` / `ushd` `_` (with `weapsOn` 0).
  The same read cross-checks `atkType1` and `weapType1` against `BASE_ATTACK_TYPE_ROWS`.
- Residual it documents (verbatim, the sentence the Rust catalog carries): "the weapon's own
  targets-allowed list: the engine asks the attack what it may hit before it acquires, and the list is
  the base row's `targs1`, which no `war3map.w3u` row overrides; a body the list excludes is not a
  candidate"
- What it does NOT establish: nothing about *when* the engine re-runs the test, and nothing about the
  `_Balance/Custom_V0`/`V1` layers the tree's other weapon columns were read from - the mirror is the
  stock SLK, so a layer override of `targs1` would not be visible here. No registered source states one.
- Family: `trait` (a script dummy's own acquisition, `Caps::dummy_acquire`). The table is in
  `unit::BASE_WEAPON_TARGETS`; the test that reads it is
  `unit::tests::the_base_weapon_targets_are_the_mirrors_targs1_cells`, and the behavioural pin is
  `spell::tests::an_armed_dummy_acquires_only_the_bodies_its_weapon_lists`.

### The three gate lists, re-read (no verdict moved)

`advance`, `story_portal` and `trait` were read item by item against this tree; the audit is
`docs/GATES_AUDIT_20261118.md`. What moved inside them:

* `advance`: the `uacq` step is modelled (`episode::combat::lane_acquire`), so its remaining list is
  map data (the 72 `SKILL_ROWS` attack types, the destructables' missing `bdty` - measured: `war3map.w3b`
  writes none for `B004`/`B005`/`B008`) plus the engine's own finder and path. The old "no per-attacker
  position to walk from" premise had gone stale when `Attacker::position` and the round's `bpos` landed.
* `story_portal`: one pathfinding item was carried **three times verbatim**, and a `Def5` item labelled
  CLOSED was still listed as a gap while its own tail (nine army-carried actives, `Apxf`/`AIfb`/`Atdg`)
  was a real missing hit. Now two items: the engine path (`move_stop`'s registered residual) and the
  unissued casts.
* `trait`: the entry had become a checkpoint diary that still named three already-answered walls
  (`SetUnitX` of a lane row -> `Caps::lane_position`; `KillUnit` of an army body -> `Caps::army_kill`;
  the inferno walk -> `Caps::inferno_approach`). Four items remain: engine timings, a lane row's missing
  cadence for the friendly auras, the regeneration rows' shape, and a **hero** army body's pool.

## Checkpoint 57 (2026-11-18 KST): the army's own kit - the cast surface, the phoenix volley, the orb and the tornado pulse

The item `docs/GATES_AUDIT_20261118.md` §2.1 left - "the army's own unissued casts at the stage" - is
closed by four pieces of evidence, and the family moves `Partial` -> `EngineApprox`. The measurement
that made the list tractable is in `tests/diagnostic/diag_army_active_carriers.rs` and pinned by
`episode::tests::the_army_active_rows_are_the_ones_the_map_defines`: of the twenty-four army-shaped
`w3u` rows that name one of the twelve bases, six carry a number and eighteen write 0.

### engine-external:army-cast-timeline - an ordered active's own clock

- URL: https://world-editor-tutorials.thehelper.net/cat_usersubmit.php?view=48088 (the page
  `engine-external:helper-ability-casting-time` already registers; fetched 2026-11-10 from this host,
  HTTP 200, version not stated)
- Verbatim (raw data `Cast1`): "Stats- Casting Time" time what is waited before ability is activated.
- The order half: `engine-external:order-only-ability` already states that an `AHtb`/`AUcs` carrier
  "does nothing until it is ordered", and Hive 316271's per-base table types the same rows. Together
  they are what a `cast:<uid>` token is: the player's order, not an auto-cast cadence.
- Residual it documents (verbatim, the sentence the Rust catalog carries): "engine order timeline for
  an army body's ordered active: a declared casting time (`acas`) is a wait the engine inserts before
  the ability activates and the row's `acdn` starts at the effect, while the port serves the
  `cast:<uid>` order at the first tick a legal target exists and starts the cooldown there"
- What it does NOT establish: how long the engine holds a cast open for a body that is stunned or
  moved during `acas` (the two Hive pages that state it answer 403 from this host and are not counted),
  and the engine's own retarget cadence after a cast. Both stay inside the residual above.
- Family: `story_portal`.

### engine-external:orb-of-fire - `AIfb`, a flat bonus and its splash

- URL: https://corepunch.github.io/open-realm/games/warcraft-3/item-orbs/ (fetched 2026-11-18 KST,
  HTTP 200)
- Verbatim: "The six `AIDB`-parent attack orbs (`AIfb` fire, `AIlb` lightning, `AIob` frost, `AIpb`
  poison, `AIcb` corruption, `AIzb` freeze) share one data shape: `DataA` bonus damage, single level,
  self `code=`."
- Verbatim: "All six rows use `CAbilityAttackBonus` with flags `0`, exactly like `AIat`: pickup applies
  `DataA` to `temporaryDamageBonus`, drop reverses it."
- Verbatim: "Orb of Fire (`AIfb`) uses its authored `Area` radius to splash the primary attack's damage
  to nearby enemies. The splash is applied on both melee and missile hits, excludes allies and
  out-of-radius units, and follows the normal attack damage path."
- Damage type: Hive 316271's table (the entry `engine-external:ability-damage-type` registers) reads
  "Universal | Earthquake Doom Stampede Starfall Death and Decay Monsoon Orb of Fire (splash only) |
  Can affect both Ethereal and Spell Immune when using ATTACK_TYPE_NORMAL (Spells in GUI), bypasses
  Armor", so the splash is `DAMAGE_TYPE_UNIVERSAL` (`ConvertDamageType(26)`) with the spell attack type.
- The amount: the two retail readings place the splash on the **orb's own** number, not on the
  carrier's attack - Hive "How to give a unit splash damage" (thread 311818, Bennoloth, 2019-01-15):
  "the Warcraft 3 Orb of Fire that is in the melee game does not actually give a Hero true splash
  damage; rather, it merely does a paltry 5 damage to enemy units in a 140 radius, regardless of the
  Hero's actual damage", and NamuWiki's orb page: "the splash damage is attached to the Fire Orb's own
  attack power rather than the hero's, the splash damage is a mere 5". The reimplementation above says
  "the primary attack's damage" instead; the port carries the two retail readings (`Idam`), and records
  the third rather than averaging them.
- Map half: one carrier, `h02D` `A03T` (`Idam` 2,500, `Iob5` 1, `aare` 225, `atar` air,enemies,ground),
  a `hrif` child in the `nU`/`CU`/`HE` pools and a recipe result.
- What the port does with it: `episode::army_orb_bonus` adds `Idam` to the swing before every
  multiplier (the `ANbr` flat-damage shape) and `episode::army_orb_splash` lands `Idam` at
  `DAMAGE_TYPE_UNIVERSAL` on the other enemies inside `aare` of the struck body. `autonomous` only.
- Residual it documents (verbatim, the sentence the Rust catalog carries): "the orb of fire's splash
  amount: the three registered readings disagree (two retail readings put the splash on the orb's own
  `DataA`, a reimplementation puts it on the primary attack's damage), so the port carries the orb's
  own `Idam` and records the third reading instead of averaging them"
- Family: `story_portal`.

### engine-external:tornado-damage - `Atdg`, a 1 s building-only pulse

- URL: https://corepunch.github.io/open-realm/games/warcraft-3/tornado/ (fetched 2026-11-18 KST, HTTP
  200)
- Verbatim: "`Atdg`: 1-second building-only damage pulses. The `Area` outer radius uses DataA DPS,
  DataB/DataC the medium radius/DPS, DataD/DataE the direct small-radius/DPS. The bands are mutually
  exclusive and honor enemy targeting; the normal spell-damage pipeline owns combat/death side effects."
- The base row (`AbilityData.slk` mirror, `engine-external:ability-data-rows`): `Atdg` comments
  "TornadoDamage", `targs1` "structure,enemy", `Area1` 650, `DataA1` 7, `DataB1` 125, `DataC1` 50 -
  i.e. the outer band is 7 DPS in 650 for the stock row, which is what the same page's validation list
  calls "50 and 7 HP/s near/outer building bands".
- Damage type: Hive 316271's table, "Force | Cluster Rockets Impale Bash Tornado (building) Inferno |
  Same as Magic" - the same row `engine-external:ability-damage-type` already registers for
  `Cluster Rockets`, so `DAMAGE_TYPE_FORCE` (`ConvertDamageType(17)`). The parenthetical "(building)"
  is the second source for the building-only class, beside the pulse sentence above.
- Map half: two carriers, `h03P` `A0BQ` (`Tdg1` 20,000, `Tdg2`/`Tdg3` 0, `aare` 900 - one band only)
  and `h04J` `A0WJ` (`Tdg1` 100,000, `aare` 750). Both are army-shaped; `h03P` is in the `cW` pool and
  both are recipe results.
- What the port does with it: `RoundCombat::run_army_kit` pulses `Tdg1` a second inside `aare` at
  `DAMAGE_TYPE_FORCE` on a body that is **both** `structure`-classified and allowed by the row's
  `atar`, and it never finds one: the live stage body (`nfgo`) is not a structure and no round unit or
  boss is (`episode::tests::the_tornado_pulse_lands_on_a_building_and_the_episode_holds_none`). The
  row's numbers are priced; nothing in this episode can be their target.
- Residual it documents (verbatim, the sentence the Rust catalog carries): "the tornado's pulse target
  class: `Atdg`'s `Tdg1` a second in `aare` is building-only, and the episode holds no building body -
  the live stage (`nfgo`) is not one and neither is any round unit - so the pulse is priced and lands
  nowhere in this episode"
- Family: `story_portal`.

### The army's order surface, and what it replaces

`cast:<uid>[:<ability>]` (`ActionKind::Cast`) is the port's own statement of what a player does with
an order-only active: the engine runs it from an order (`engine-external:order-only-ability`) and the
map's script issues its casts to script-created helpers only, so no map site can order a player's
body. `episode::ARMY_ACTIVE_ROWS` holds the nine bases with the numbers a row inherits from its base
(`Area1`, `Cool1`, `Rng1`, `Dur1`, `HeroDur1`, `targs1`), the damage type each base fires, and the one
admission rule: no mana cost (the army has no pool), no radial row, and no number whose base the
registered table does not type - so a row can never land a number the evidence does not name.

## Checkpoint 58 (2026-11-18): the `trait` family's four residuals, one per kind

This checkpoint closes `trait`'s last **A** item - a hero army body's pool - and re-reads the three
**C** items so each is a statement a registered source backs rather than a sentence carried forward.
The gate record is `docs/GATES_AUDIT_20261118.md` §3.4; the notes are `rust/notes/GATE_58_20261118.md`.

### engine-external:hero-army-pool - a hero body's pool is its type's row plus the STR terms

* Sources, both already registered and neither re-fetched for this batch:
  `engine-external:warsmash-hero-attributes` (the `CAbilityHero` file) and the FOUNDATION
  checkpoint-11 block's gameplay-constant reading. The sentence that carries the arithmetic, verbatim
  from that block: "Hero life/mana: Warsmash `CAbilityHero.recalculateAllStats` (:385-:406) and `CUnit`
  (:1063, :1086) give max life += round(StrHitPointBonus x STR), max mana += IntManaBonus x INT, life
  regen += STR x StrRegenBonus, mana regen += INT x IntRegenBonus."
  - URL: https://raw.githubusercontent.com/Retera/WarsmashModEngine/main/core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/abilities/hero/CAbilityHero.java (fetched 2026-11-15 KST, HTTP 200; an open-source reimplementation, not Blizzard code)
* Map half: `war3mapMisc.txt` sets `StrHitPointBonus=0`, `StrRegenBonus=0`, `IntManaBonus=0` and
  `IntRegenBonus=0.08` (the truth unpack, `waves/ordr-2331-rules/unpack/war3mapMisc.txt`), so on this
  map a hero's pool and rate are its type's own row and the STR terms add nothing. All 70
  upper-case rows `war3map.w3u` defines have a type row behind them
  (`episode::tests::every_hero_row_the_map_defines_carries_a_pool`).
* What the port does: `MapData::spell_life_row` is the type row, `MapData::spell_life_hero` adds
  `round(StrHitPointBonus * STR)` and `StrRegenBonus * STR` at the body's own current Strength
  (`hero::HeroStats::max_life` / `life_regen`), `EpisodeState::spell_life_init`/`spell_life_now` and
  the presentation read it for an army body, and a script `UnitDamageTarget`/`UnitDamagePoint` on one
  now lands as `Effect::Damage` and drops the body at 0 through the same `army_dead`/
  `reap_army_dead` route `KillUnit` takes
  (`episode::tests::a_script_hit_on_a_hero_army_body_lands_on_its_pool_and_kills_at_zero`), and a
  tick channel on one (`RoundCombat::run_spell_dots`' army arm) reduces the same pool. A script
  dummy's swing step also takes a neighbouring carrier's friendly attack-speed area now
  (`ScriptAttacker::self_attack_speed`, `EpisodeState::spell_aura_attack_speed_but`), its own aura
  excepted so the carrier term is not counted twice.
* Residual it documents (verbatim, the sentence the Rust catalog carries): "the residual this closes
  was `dropped_army_hits`' hero half: a body the port gave no pool, so every script hit on one was
  counted instead of landing - the map states the row, the hero model states the arithmetic, and this
  map's two constants are 0, so the pool is the type's own".

### engine-external:wave-clock - a wave or a blast lands on the engine's own clock

* Sources, three of them registered before this batch:
  - ScrewTheTrees' Blizzard entry (1.28.5.7680), verbatim: "- Has a Hardcoded damage delay (ca. 0.9
    seconds) to fit the default Blizzard Shard falling."
    URL: https://github.com/Cokemonkey11/wc3-ability-doc/blob/main/sources/screwthetrees-wc3-editor-ability-insight-document/2023-11-14.md (fetched 2026-11-17 KST when checkpoint 55 registered it)
  - OpenWarcraft3's Goblin Tinker page for the rockets: "`DataC`: the presentation-only number of
    rockets, 6/12/18. Each rocket does not independently apply `DataA` damage."
    URL: https://corepunch.github.io/open-realm/games/warcraft-3/goblin-tinker/ (fetched 2026-11-17 KST)
  - Warsmash `CAbilityChainLightning` for the chain's own `SECONDS_BETWEEN_JUMPS` constant (the
    `engine-external:chain-lightning` block above), which that block already records as "a
    reimplementation, not a documented number".
* What the port does: it lands each wave on its own clock - a blizzard's waves `acas` apart from the
  cast, a cluster-rocket budget `Ncs2` apart, a chain's jumps with the cast, an acid's first tick one
  interval after it - and records the difference rather than inventing a delay the field tables do
  not carry.
* Residual it documents (verbatim, the sentence the Rust catalog carries): "the engine's own clock
  behind a wave or a blast: the blizzard's ~0.9 s shard-fall delay, the cluster-rockets scatter and
  launch frames, the chain's 0.25 s jump spacing, and the acid's ticks landing with the cast rather
  than at the engine's own interval - none of them is a field a registered source states, so the port
  lands each on its own clock".

### engine-external:area-enum-order - which bodies an area cast walks

* Source: Warsmash `CWorldCollision.enumUnitsInRect`, verbatim (the body that every area enumeration
  in that reimplementation goes through):

  ```java
  this.anyUnitEnumerableCollision.intersect(rect, (unit) -> {
   if (unit.isHidden() || !intersectedUnits.add(unit)) {
    return false;
   }
   return callback.call(unit);
  });
  ```

  - URL: https://raw.githubusercontent.com/Retera/WarsmashModEngine/main/core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/CWorldCollision.java (fetched 2026-11-18 KST, HTTP 200; an open-source reimplementation, not Blizzard code)
* What this establishes: the bodies an area cast walks come out of a **quadtree intersection**
  (`anyUnitEnumerableCollision.intersect`), i.e. spatial, not the world's unit list and not distance
  order. The engine's own rule is therefore not a rule a registered source states; the port walks its
  presentation order and says so.
* Residual it documents (verbatim, the sentence the Rust catalog carries): "which bodies a bounded
  wave leaves out when more stand inside its area - the engine walks a quadtree
  (`anyUnitEnumerableCollision.intersect`), an order no registered source states, so the port takes
  the world's own order, the reading the `A11Y` blast and the `Efk3` bound already record".

### engine-external:silence-flags-beyond - the bit values no source names

* Source: ScrewTheTrees' "Cloud" entry (`Aclf`), which is what the `ANsi` family's note points at,
  verbatim: "Attacks Prevented turns off all kinds of the defined attack types ... Spells refer to the
  casting of spells, effectively it’s an AOE channeled “silence”."
  - URL: https://github.com/Cokemonkey11/wc3-ability-doc/blob/main/sources/screwthetrees-wc3-editor-ability-insight-document/2023-11-14.md (fetched 2026-11-17 KST)
* Map half: the base `ANsi` writes `DataA1` 8 and the map's `A0YU` writes 0, so the two values the
  tree can name are "spells" (8, inferred) and "no channel" (0). No source names the other bits.
* What the port does: a `silence` cast whose `Nsi1` is 0 lands no channel block, and a row that writes
  any other value refuses the dispatch instead of guessing which channel the bit means.
* Residual it documents (verbatim, the sentence the Rust catalog carries): "`silence`'s flag bits
  beyond 0 and 8, which no registered source names, so a row that writes one refuses the dispatch".

### engine-external:regen-aura-shape - the field's name against the map's tooltip

* Source: the CASC `AbilityData.slk` base rows, as mirrored at
  https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/AbilityData.slk,
  whose comments the `engine-external:regen-auras` block already transcribes: `AUau` "Death Knight -
  Unholy Aura" and `AHab` "Arch Mage - Brilliance Aura".
* The shape, and what disagrees about it: the vendored 1.31 JASS hints name the two fields
  `ABILITY_RLF_LIFE_REGENERATION_INCREASE_PERCENT` (`Uau2`, and the vendored `common.j` :7771 carries
  the same name) and `ABILITY_RLF_MANA_REGENERATION_INCREASE` (`Hab1`, `common.j` :7681) - so a
  **fraction** of the body's own rate and a **flat** mana a second. The map's own tooltip
  (`war3map.wts` TRIGSTR_3600) reads the same two numbers as flat: "체력재생 +2 / 마나재생 +1.75 /
  공격속도 +30%".
* What the port does: it follows the field name - `Uau2` 2.0 scales a body's own `uhpr` by three,
  `Hab1` 1.75 adds 1.75 mana a second - because the name is the only registered statement of the
  shape. The tooltip is the map author's reading of the same numbers; the two readings differ by a
  factor of the body's own rate and no registered source says which the engine applies.
* Residual it documents (verbatim, the sentence the Rust catalog carries): "the two regeneration
  rows' shape: the vendored 1.31 JASS hints name `Uau2` `ABILITY_RLF_LIFE_REGENERATION_INCREASE_PERCENT`
  and `Hab1` `ABILITY_RLF_MANA_REGENERATION_INCREASE`, while the map's own tooltip reads `Uau2` 2.0 as
  a flat +2 - the two readings differ and no registered source states the formula the engine applies,
  so the port follows the field name, which is the only registered statement of the shape".

## Checkpoint 59 (2026-11-18): the `advance` family's three residuals - a lane row's own regeneration, 72 attack types, and a destructable's armour

This checkpoint closes the last gate family. The three residuals ended in three different piles:
the lane model's missing regeneration was a real **A** and is implemented, the 72 `SKILL_ROWS`
attack types were an **A** whose data was there all along (they are now read per row and
implemented), and the destructables' `bdty` turns out not to be a defence type at all (**C**, with
a premise that was wrong). What is left is the engine's own finder inside `lane_acquire`, registered
below. The gate record is `docs/GATES_AUDIT_20261118.md` §5; the notes are
`rust/notes/GATE_59_20261118.md`.

### engine-external:lane-row-regen - a lane row's own rate, and the condition it names

* Source: the World Editor reference this tree already registers for acquisition range,
  `https://world-editor-tutorials.thehelper.net/tutorials/uniteditor/` (fetched 2026-11-18 KST,
  HTTP 200 after the bare `uniteditor.php` path's 301), verbatim: "Stats - Hit Points Regeneration
  Rate (Real) Defines the number of hit points the unit/building/hero will regenerate per second.
  Stats - Hit Points Regeneration Type (Regeneration Type) Defines under what conditions the
  unit/building/hero will regenerate hit points."
* Map half: `war3map.w3u` `uhpr`/`uhrt` through `MapData::spell_life` (the same read FOUNDATION
  checkpoint 16 built against CASC `Units/UnitBalance.slk` `regenHP`/`regenType`). Of the 68 raws the
  lane spawns, exactly four carry a nonzero rate (`tests/diagnostic/diag_lane_row_terms.rs`): the
  boss rounds' bodies `o001` (`hp[55]`, 50,000 a second on 12,297,000), `o02C` (`hp[60]`, 50,000 on
  12,750,000) and `o02B` (`hp[65]`, 50,000 on 13,595,000), plus round 61's **wave** body `o026`
  (`mv[61]` :13418, 45,000 on 13,582,115) - a rung that spawns 35 of them. The map's line upgrades add a hit-point percentage
  (`rhpo`), which scales the pool and not the rate.
* What the port does: `LaneRow::regen` carries the rate from the spawn (`MapData::spell_life`, and
  `buy_mission` reads the same row for a 미션 boss), `RoundCombat::tick` credits `regen * dt` once per
  tick capped at the spawn pool, and the `autonomous` profile is the only one that fills it - `compat`
  keeps 0 on every row, so the frozen golden replay is bit-identical. Pinned by
  `episode::tests::a_lane_row_regenerates_at_its_own_rate_on_the_round_tick` (the four rows, the
  per-tick credit, the cap) and `episode::tests::the_compat_profile_charges_no_lane_regeneration`.
* Residual it documents: none. The rate is map data and the rule is the field's own sentence; what
  the port records rather than invents is the tick granularity it charges on (`<= dt`, the same
  reading the `A11Y` blast and a wave's clock already carry).

### engine-external:skill-attack-types - the 72 proc rows read their own `ATTACK_TYPE_*`

* Sources, both registered before this batch and neither re-fetched for it:
  - Blizzard's common.j, `ATTACK_TYPE_NORMAL` is `ConvertAttackType(0)` and the object editor calls
    that column **Spells**: the `engine-external:ability-damage-type` block above quotes
    "Spell-damage is `ATTACK_TYPE_NORMAL`." and Hive thread 279673's "JASS value
    `ATTACK_TYPE_NORMAL`" for the Spells row, and the same block records that
    `ATTACK_TYPE_MELEE` is the object editor's `normal`.
  - The map's own script, `war3map-recovered.j`: `aVo(unit, target, amount, lo, hi, attack, damage)`
    at :4479 and `IHo(unit, delay, radius, loc, amount, lo, hi, attack, damage)` at :5325, whose
    bodies forward the attack type to `UnitDamageTarget`/`UnitDamagePointLoc` unchanged.
* What the audit found, one row at a time: the extractor that built `SKILL_ROWS`
  (`ordr/skills_extract.py`, git 7900ee7) read the **damage** argument and never the attack-type
  argument, so the gate carried "the 72 rows carry no `ATTACK_TYPE_*`" for three checkpoints. The two
  arguments sit side by side at every site, and a row whose amount is an expression still names its
  attack type as a literal beside it. Measured across all 72 primary hits: **61 pay `ATTACK_TYPE_NORMAL`**
  (the Spells column), **10 pay `ATTACK_TYPE_CHAOS`** (`H09D`, `H0BL`, `H0BO`, `h028`, `h031`,
  `h03M`, `h04A`, `h05C`, `h05W`, `h06X`) and **1 pays `ATTACK_TYPE_SIEGE`** (`h02K`). The 23 AoE
  action damages the `hft` callbacks pay add 20 `NORMAL`, 4 `CHAOS` and `h01Q`'s one `SIEGE`. Where several sites pay the same amount they agree on the type; the
  eight rows whose number is the map author's tooltip rather than a script literal (`H090`, `H096`,
  `H09H`, `H0B4`, `h04A`, `h04G`, `h04Q`, `h0CJ`) are cited at the site that pays the same effect,
  tied by the row's own amount, radius and chance. `h01Y`'s primary is the stored roll
  `I2R(LoadInteger(RR,0,as*$1f4+2))` at `qZo` :66042, which is why no literal of its amount exists;
  `h0CK` pays 177777 `ATTACK_TYPE_NORMAL` at `Vqt` :31648 with its 2.5 %-of-life boss extra in
  `ATTACK_TYPE_CHAOS` at :31656.
* What the port does: `ProcRow::attack` / `secondary_attack` / `flat_attack` carry each row's
  constant, `MapData::type_multiplier_kind` turns it into the map's attack x defence column per body
  the proc lands on, and `proc_amount_typed`/`proc_combat_damage_typed` apply it - `autonomous`
  only, so `compat` keeps the 1.0 factor and the frozen replay. The constant is a **JASS** attack
  type, so `ATTACK_TYPE_NORMAL` is the `spells` column: the A0II rider's site (`CPF` :8190, also
  `ATTACK_TYPE_NORMAL`) now reads `AttackKind::Spells` where it used to take the melee `normal` row,
  which is the same correction this audit applied to all 72 rows. Pinned by
  `episode::tests::the_skill_rows_attack_types_are_their_call_sites` (every row states a constant the
  engine knows, and every cited line in `war3map-recovered.j` really carries it: 72 primary cites, 23
  secondary cites, `h05C`'s flat hit and `h0CK`'s boss extra) and
  `episode::tests::a_proc_rows_attack_type_multiplies_the_lane_defence_row`.
* Residual it documents: none. Each row is a field the map states.

### engine-external:destructable-armor - `bdty` is the impact sound set, not a defence type

* Sources:
  - The same CASC mirror this tree already registers for `AbilityData.slk`/`UnitWeapons.slk`,
    `https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/tools/widgetizer/Input/DestructableData.slk`
    (fetched 2026-11-18 KST, HTTP 200, 209,563 bytes), column `armor`: its 247 rows carry exactly two
    values, **Wood 97 / Stone 150** - not the eight `DEFENSE_TYPE_*` words the damage table is keyed
    by.
  - Eric's Warcraft III damage tutorial (2004, `clashpanda.com`'s copy of the classic wc3c-era
    measurement), verbatim: "This parameter can be set to one of five settings - Ethereal; Flesh;
    Metal; Stone; or Wood. It does not appear, however, that this setting has any affect whatsoever
    on the amount of damage suffered during an attack. The only difference appears to be the sound
    set used when the unit is attacked. ... Be careful not to confuse Combat - Armor Type with
    Combat - Defense Type".
* Map half: `war3map.w3b` writes no `bdty` for `B004`/`B005`/`B008` (measured by this port's own
  container parser), and all three are custom rows over the same base, `ZTsg`, whose mirror row reads
  `armor` Stone, `targType` debris, `HP` 00.
* What the port does: keeps the 1.0 factor for a destructable target. A destructable has no
  `DEFENSE_TYPE_*` column, the field the item named is the impact sound set, and no registered source
  states a damage table for one; 1.0 is therefore the engine's answer rather than a missing number.
  The hidden air raid's `type_multiplier(&unit.raw, target_raw)` reads it as before.
* Residual it documents: none. The item's premise ("the base row lives in `Units/DestructableData.slk`
  and states the defence type") is measured wrong: the file states `Wood`/`Stone`.

### engine-external:lane-acquire-finder - what stays engine-side inside the `uacq` step

* Source: Warsmash `CUnit.java` (the `engine-external:auto-acquire` block above),
  `https://raw.githubusercontent.com/Retera/WarsmashModEngine/main/core/src/com/etheller/warsmash/viewer5/handlers/w3x/simulation/CUnit.java`
  (fetched 2026-11-17 KST, HTTP 200), verbatim: "takes
  the first candidate that passes, and returns immediately when it finds one - it never compares
  distances, so "nearest" is not the engine's rule." Its enumeration is the world's own unit list
  (`game.getWorldCollision().enumUnitsInRect(...)`), and its walk is the unit's own behavior with
  collision, crowding and repath - the residual `move_stop` already registers as
  `engine-external:w3x-format-wpm`.
* What the port does: `episode::combat::lane_acquire` reads `uacq`, walks a candidate at `umvs` a
  tick and swings when it arrives; among candidates it takes the **nearest** row and walks it in a
  straight line to the row's point, and it retargets every tick.
* Residual it documents (verbatim, the sentence the Rust catalog carries): "the engine's own finder
  and path inside `lane_acquire` - the port takes the nearest row inside `uacq` and walks it in a
  straight line, where the engine takes the first candidate its world enumeration yields and routes
  the walk over its own search with collision, crowding and repath, retargeting on its own cadence".
