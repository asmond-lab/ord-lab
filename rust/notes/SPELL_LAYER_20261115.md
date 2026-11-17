# Spell layer (FOUNDATION checkpoint 15, 2026-11-15)

Truth source: `ORDR_S2_2.331[R].w3x` -> `war3map-recovered.j` (line cites `:N`), plus engine-external
evidence in `../docs/engine-external-evidence.md` (block "Foundation checkpoint 15").

## 1. Decision: interpret the map's JASS, do not hand-port handlers

Options weighed:

| option | fidelity | tractability |
|---|---|---|
| per-handler Rust ports with `:LINE` cites | only as good as each port; 272 on-attack bodies plus their closures (2,074 damage sites, 897 `Mto` draws, 1,871 timer sites) means thousands of hand transcriptions, each a drift risk | linear in handler count, never finishes |
| **JASS-subset interpreter running the map's own code** | the map's arithmetic, control flow, `OI` draws, hashtable dispatch and wrappers (`aVo`, `IHo`, `LEt`, `yto`, `Mto`) run as written; only engine natives are modelled | one VM plus a growing native set; each native unlocks many handlers at once |

**Chosen: the interpreter** (`crates/or-ordr-core/src/jass_vm.rs`) plus a world bridge
(`crates/or-ordr-core/src/spell.rs`). No handler logic is written in Rust.

* Parses `common.j` + `Blizzard.j` (jassdoc commit `97aa8c57c2d519eeda6cb09e34a599f76d34bcdd`, vendored
  under `crates/or-ordr-core/vendor/`) and the map script: 3,751 functions, 6,425 globals.
* Expression precedence is Warsmash `Jass.g4`; integers are i32 wrapping, reals f32 (the engine's
  width). `$hex`, `0x`, octal and `'rawcode'` literals.
* Initialisation runs the map's own `main` under a permissive init host (unknown natives return their
  declared zero value), then snapshots the VM (`Arc<VmState>`); each episode clones it on first use.
* Dispatch is the map's own: `ILt` (:85270-:85282) registers `EVENT_PLAYER_UNIT_ATTACKED` for
  `Player(5)` and `Player(6)` with condition `tLt` (:70779), which looks up the attacker type's trigger
  in hashtable `b` (`LoadTriggerHandle(b,0,typeid)`); `OcF` (:4064) stored 272 per-type triggers during
  `main`. The VM fires that event; it never picks a handler itself.
* `Mto`/`yto` (:4111/:4470) run in the VM against the episode's shared `OI`
  (`SharedOi`); 0 disagreements against the f64 port over 200k draws, and the test
  `the_interpreted_mto_matches_the_shared_oi_stream` pins it.

### Porting gate (what "ported" means)

A handler runs only if a static closure over everything reachable from it (calls, `function X`
references, code/trigger/boolexpr values held in globals after `main`; an over-approximation)
uses no native outside the core VM set or `WORLD_NATIVES`, and its literals pass:

* every created dummy is inert: a `w3u` child of `ewsp` (base `weapsOn` 0, CASC `UnitWeapons.slk`),
  no own `uaen` override, own `uabi` only `Aloc`/`Avul`;
* `UnitAddAbility`/`SetUnitAbilityLevel` literals are `A04M` only;
* `IHo`/`UnitDamagePointLoc`/`UnitDamagePoint` delay is literal 0.

Anything else stays unported and the fixed `SKILL_ROWS` proc keeps running for it. Runtime faults
(an `Unsupported` native on an unexpected path) are recorded in `EpisodeState::spell_errors`, never
silently dropped. The layer runs only in the `autonomous` profile; compat goldens are unchanged.

## 2. Why the stage is an enemy target (Player(5))

`Z7F` (:34047-:34062) creates each stage body with `CreateUnit(Player(5), ...)` at the `Oc` centre
(:34048; VM-resolved `(-6768, -5072)`), adds `A904` and sets `A04Q` to `Rv` (:34050-:34051). `ILt`
registers the attacked event for `Player(5)` as well as the lane owner `Player(6)`, so every army
attack on the stage fires the same `tLt` lookup and the attacker type's handler, exactly as on the
lane. The bridge places the attacker at the stage and facing it on the story path; damage to the
stage body goes to `EpisodeState::damage_story_at`, where spells/magic attack types take `A04Q`
`Def5`, pierce takes `Def1`.

## 3. World bridge

* Bodies: the attacker (`Army`), every lane row (`Player(6)`, `A901`, `A11S`, `A902` on bosses, `A04M`)
  and the live stage (`Player(5)`, `A904`, `A04Q`).
* Damage model (triggered damage): amount x `DamageBonus[attack][defence]` from `war3mapMisc`, then
  armour only for `DAMAGE_TYPE_NORMAL` (Hive "WC3's Damage System"; Liquipedia "Damage
  Calculation"). `ATTACK_TYPE_NORMAL` is the spell type (`ConvertAttackType(0)`). Lane hits join the
  tick's `hits`, which the existing loop multiplies by the row's `A11Y` damage-taken.
* `UnitDamagePoint` hits every unit in radius including allies (Hive threads 206958, 33908, 25534,
  123000); hits on army units are dropped and counted because the port has no army HP.
* `A04M` level writes land on the lane row (`LaneRow::a04m`).
## 4. Inventory (on-attack handlers)

Source: VM layer (`spell_inventory_report`, dump `scratch/spell_inventory_cp15.tsv`) plus the box
closure counts (`dmg` = damage call sites, `LEt` = `A04M` stack writers, `herostat` =
`GetHeroStatBJ`/`GetHeroStr/Agi/Int` terms). Reachability = recipe depth from the Easy starting
units `h001`-`h009` over unit requirements (1 + max over inputs); `none` = no recipe path found
(may be script-created). Recipe availability is not difficulty-gated as far as the script shows
(difficulty changes lane spawns); this is an assumption to re-check.

| depth | handlers | ported | dmg | LEt | herostat | Mto | timer | enum |
|---|---|---|---|---|---|---|---|---|
| 1 | 18 | 3 | 29 | 3 | 0 | 25 | 18 | 8 |
| 2 | 6 | 0 | 2 | 0 | 0 | 6 | 3 | 1 |
| 3 | 35 | 6 | 42 | 1 | 0 | 38 | 27 | 8 |
| 4 | 53 | 5 | 239 | 10 | 2 | 94 | 113 | 57 |
| 5 | 31 | 1 | 325 | 18 | 2 | 119 | 320 | 122 |
| 6 | 2 | 0 | 42 | 0 | 1 | 18 | 44 | 9 |
| none | 127 | 5 | 1395 | 33 | 70 | 597 | 1346 | 472 |
| **total** | **272** | **20** | **2074** | **65** | **75** | **897** | **1871** | **677** |

Batch 1 (20 handlers, all damage-only, 50 damage sites, 0 `LEt`, 0 hero-stat terms):
`h013 S2o`, `h05H VZo`, `h073 rho` (depth 1); `h01S emt`, `h01W BLt`, `h028 l9F`, `h02H RDt`,
`h02I Q7o`, `h04H xgo` (3); `h02R PLo`, `h034 j2o`, `h03H wwt`, `h045 JCo`, `h055 TNF` (4);
`h03U mdo` (5); `h06N fNF`, `h086 OsF`, `h0A7 TNF`, `h0BJ WFF`, `h0CA yTo` (none).

### Remaining blockers (252 handlers; a handler can have several)

| blocker | handlers | next step |
|---|---|---|
| dummy with own abilities (mostly the `h0F5` caster) | 633 dummy mentions | model the dummy-cast pattern: `UnitAddAbility` + `Issue*Order` on an `h0F5` dummy means "cast engine ability X"; needs per-ability engine effect data |
| `UnitAddAbility` other than `A04M` | 355 mentions | same as above, plus buff abilities (`A04R`, `A11S`) on lane rows |
| timers (`CreateTimer`/`TimerStart`/`GetExpiredTimer`) | 172 | add a timer queue on the combat clock; the over-approximate closure then also pulls 171 event-response natives through global trigger arrays, which must be narrowed to the actual callbacks |
| `GroupEnumUnitsInRangeOfLoc` + `IsUnitEnemy` | many depth-1/2 handlers (`h00W`, `h06T`, `h072`, `h08G`) | add group enumeration over the world bodies with player alliance (`Player(0)` vs 5/6) |
| `IssueOrder`/`OrderId` | depth-1 `h00A`, `h00M`, `h00Q`, `h00R`, `h00T`, `h00U` | tied to the dummy-cast model |
| `GetRandomReal` | `h06U`, `h08G`, `h09L`, `h0BC` | engine RNG stream, not `OI`; needs a decision |
| delayed point damage | `h01T`, `h06V` | needs the timer queue |

Depth 1-2 handlers are the next priority: of the 24, three are ported; the other 21 need the
`h0F5` dummy-cast model (8: `h00A`, `h00M`, `h00Q`, `h00R`, `h00T`, `h00U`, `h014`, `h01J`), group
enumeration (5: `h00W`, `h06T`, `h072`, `h08G`, `h06U`), timers (6: `h012`, `h06V`, `h071`, `h09K`,
`h09L`, `h0BC`), or another dummy ability (2: `h00P` `e00K`+`A089`, `h06X` `e0LE`+`A10I`).

## 5. Tests (real episode path, autonomous)

* `spell::tests::main_builds_the_maps_on_attack_dispatch`: 272 handlers, one `ILt` trigger on
  `Player(5)` and `Player(6)` with condition `tLt` :70779, stage at `Oc`, `h013` -> `S2o` :27158.
* `spell::tests::the_interpreted_mto_matches_the_shared_oi_stream`: 10,000 draws.
* `spell::tests::batch_one_ports_exactly_the_fully_modelled_handlers`: pins the 20.
* `episode::tests::a_ported_map_handler_damages_the_lane_through_the_interpreted_script`: `S2o`
  draws `Mto(1,100)<=20` and then `yto` inside `aVo` (:4479, :4470) on the shared `OI`; 500 x the
  spells bonus against the lane defence, armour ignored (universal), `procs` counted.
* `episode::tests::the_lane_tick_dispatches_the_handler_only_in_the_autonomous_profile`.
* `episode::tests::a_ported_map_handler_hits_the_player_five_stage_through_def5`: the same handler
  hits the `Player(5)` stage through `damage_story_at` with `Def5`.

## 6. Residuals recorded in the audit

`story_portal` and `trait` stay `Partial`; the gate stays `["advance","story_portal","trait"]`.
`story_portal` now has a real `Def5` source (20 handlers) but 252 on-attack handlers plus all
cast/periodic spells remain. `trait`'s ~60 other `LEt` writers are unchanged (none of batch 1 is an
`LEt` writer). Known conflict: the compat `proc_amount` reduces `DAMAGE_TYPE_ENHANCED` by armour,
which the cited sources say it ignores; compat is left unchanged.
## Checkpoint 16 (2026-11-15, KST)

### Shared machinery landed
- **Dynamic gating with an undo journal** (`jass_vm::VmState::{begin,commit,rollback}`). Every global, array element, handle, hashtable entry and host-unit write is journaled. A dispatch or timer callback that reaches an unmodelled native (`VmError::Unsupported`) is rolled back completely, with the OI draws included. The static `missing` list is kept for reporting only, because the thread framework (`kHF` :4079 / `lBF` :4493 `TriggerEvaluate(Zg[GetHandleId(ER[DBF])])`) statically drags in about 171 event-response natives.
- **Episode gating** (`SpellLayer::enabled`): a handler dispatches only if it is statically complete (28) or in `spell::SAMPLED_CLEAN` (36; pinned by `sampled_dispatch_is_clean_for_exactly_these_handlers`). The sample is 100 lane + 100 stage attacks, each at initial and at full army mana, with timers run for 30 s.
  - Per-attack fallback was rejected. Falling back to the fixed `SKILL_ROWS` proc only when the handler's own proc branch rolled back would square the proc chance. The `a0ii` A0IW scenario test caught this.
- **Timers** (CreateTimer/TimerStart/Pause/Resume/Destroy/GetExpiredTimer/TimerGet*) run on the game clock. Firing order is earliest due, then start order. They are not live during `main` (map-wide init timers are unmodelled). They fire from `RoundCombat::tick` (`spell_timers`) before the lane attacks.
- **Alliances** are recorded from `main`'s `SetPlayerAlliance` calls. `IsPlayerAlly/Enemy` and `IsUnitAlly/Enemy` use ALLIANCE_PASSIVE. Player(0) is an enemy of Player(5) and Player(6) (test).
- **Group enumeration** (`GroupEnumUnitsInRange[OfLoc]`, `InRect`, `OfPlayer`) runs over army + lane + stage in world order, with filters through the VM.
  - Residuals: collision radius is not added, enumeration order is undocumented, and Locust (`Aloc`) dummies are excluded (engine-external cite still owed).
  - *Corrected at checkpoint 17:* jassdoc documents the enumeration order (sectors), so the residual is "documented, not modelled". Not adding the collision radius is the engine rule (:13241). The Locust exclusion is cited (:13170/:13241). Dead units are included by the engine but not by the port. See `docs/engine-external-evidence.md`.
- **`GetRandomReal`** draws from the episode engine RNG (`state.rng`), not OI. This is engine-approx: the stream identity is not verified.
- **Delayed `UnitDamagePoint`** is queued and fired by the timer pass.
- **Army mana and life pools** come from own `umpi/umpm/umpr` and `uhpm/uhpr/uhrt`, else the CASC 3.0.1.24371 UnitBalance parent row. Regeneration runs only for `always`; `none` gives 0.
  - Upper-case rawcodes (engine heroes, pools from attributes) and `night`/`blight` regen types are unmodelled, so a read rolls back.
  - Life is used by the map as an attack counter (e.g. `Bqo` :7304, `oGt`).
- **`SetUnitState` LIFE** is modelled on lane rows (set, not damage; deaths go through the normal path) and on army counters (kept alive). On the stage it is unmodelled.
- **Hashtables** now keep separate integer/real/boolean/string/handle stores per key (common.j API; all handle types share one store).
  - A destroyed handle that is still referenced from a hashtable keeps its id (engine handle-reference semantics), so stale `Load*Handle` reads no longer alias new objects.
- **Null location/rect reads** (globals filled by unmodelled init paths, e.g. `PW[p]` at :70143) are treated as unmodelled (rollback), not faults.

### Counts
- Handlers dispatched: 36/272.
  - Statically complete: 28 (was 20).
  - Sampled clean: 36; superset of the static 28.
- Easy-reachable: 29/145 dispatched. By depth: 1:6, 3:12, 4:10, 5:1. No depth-2 handler is clean yet.
- Handlers that fire timers or delayed damage through `tick`: h01T, h033, h071, h09K, h09L (test `dispatched_handlers_run_their_timers_through_the_lane_tick`).

### Not done (largest remaining blockers, sampled)
- (a) **h0F5/h0C5 dummy-caster model.** UnitAddAbility of non-A04M abilities, plus IssueOrder, needs per-base engine semantics: Awfb firebolt 41 handlers, AUfa frostarmor 35, Aslo 16, Ablo 14, AUcs carrionswarm, ANfl forkedlightning, ... `dummy ... carries abilities` remains the dominant blocker. IssueOrder is only meaningful together with it.
- `TriggerRegisterUnitEvent`: 34 handlers (dynamic damage/unit events).
- `GetUnitCurrentOrder`: 17.
- `SetUnitUserData` on world units: 6.
- `GetPlayerStartLocation`, `GetSoundFileDuration`, `MathRound`, hero pools (`GetHeroStr/Agi/Int`, hero mana/life).
- **Residuals unchanged.** No newly dispatched handler writes `LEt`/A04M beyond batch 1, reads `GetHeroStatBJ`, or adds a Def5 source. The advance/trait/story_portal residual texts and the gate stay as at checkpoint 15.
## Checkpoint 17 (2026-11-15, KST): dummy casts and buffs

- **Script start order**: `config` (:84090-), then `main`, then `koo` (`Noo` one-shot 0.02 s timer, :85366-:85368). This gives the map's final alliances: `go` = Player(4) is allied with the user, and Player(4) is not allied with Player(5)/(6). `GetPlayerSlotState`/`GetPlayerController` answer from `config`'s `SetPlayerController`.
- **Dummy-caster model**: `CreateUnit*` admits inert types and kit dummies (`ewsp`/`uaen` 0 types whose `uabi` is castables plus `Aloc`/`Avul`/`Amrf`; their abilities start at level 1). `UnitAddAbility`/`SetUnitAbilityLevel` admit castable bases on a dummy. A null location in `CreateUnitAtLoc` is now unmodelled (rollback), not a fault; `H09C` always rolls back for this reason.
- **`IssueTargetOrder`** (`IssuePointOrder[Loc]`/`IssueImmediateOrder` return false when they have no modelled base) casts the dummy's ability for the order string. The cast passes only after the categorised targets-allowed check (Hive 370653), range (`aran`), zero cost and a positive duration; otherwise it is unmodelled.
- **Bases implemented** (w3a level data, CASC fallbacks; see the evidence doc):

  | Base | Target | Effect | Notes |
  |---|---|---|---|
  | `Awfb` | enemy lane unit or stage | 0-damage stun buff for Dur/HeroDur | The buff lands after a missile travel of dist/`amsp`. Nonzero damage or the army as target is unmodelled. |
  | `AUfa` | army | armour buff | Read as an ability-level buff id. |
  | `Ablo` | army | attack-speed buff | Clamp [-0.9, 4] (Warsmash CUnitAttack:186) while active. A nonzero move-speed term is unmodelled. |
  | `Aslo` | lane | move-speed and attack-speed slow | Reached only via kit dummy `e0L2` (A0HA); no `h0F5` site. |

- **Buffs** live in `EpisodeState::spell_buffs` per world key. They are active in [from, until). A same id replaces the previous one. Stunned lane rows do not walk, and slow scales lane movement. Landed buff ids are readable via `GetUnitAbilityLevel`.
- **A11Y negative-buff strip** (`UnitRemoveBuffs(u,false,true)`, N3o phase 1 :21005) now removes landed negative buffs and lifts stuns. A positive strip is unmodelled.
- **Counts**:
  - Dispatched: 48/272. Statically complete: 32 (was 28). Sampled clean: 47 (was 36).
  - Easy-reachable: 35/145. By depth: 1:7, 3:14, 4:13, 5:1.
  - Tests: 748 passed, 0 failed, 68 ignored.
  - Census (65: 35/10/18/2) and gate `["advance","story_portal","trait"]` unchanged. The story_portal residual text is updated (Def5 sources now run in 48 handlers).
- **Not done**:
  - `AUcs`/`ANfl`/`AOcl`/`AUin` need damage, area and travel semantics.
  - `TriggerRegisterUnitEvent` (36 handlers): the HbF/JHF instance machinery registers DAMAGED/ISSUED_ORDER events. Without real event dispatch this cannot be honest: damage events fire on every lane hit.
  - `GetUnitCurrentOrder` (29): the army's current order (auto-acquire attack) has no engine-external source.
- **Residuals**:
  - No cast turn time.
  - The attack-speed clamp is not applied to non-spell terms (A0VI +5).
  - Stun buffs with no `abuf` are unreadable by id.
  - Expired buffs of dead lane keys are kept.
  - Buff polarity is engine-approx.
  - Enumeration order is documented but not modelled.

## Checkpoint 18 (2026-11-15, batch A-C)

- Ranking: 194 of the 225 not-clean handlers carry LEt, GetHeroStatBJ or ATTACK_TYPE_NORMAL terms, so nearly all are Def5-relevant. The top scores are h09N, H0B4, h059, H05N/H0A5, H095, H08U/H0C1, h0CJ, H0BY and H090.
- Ported: hero life/mana pools (Warsmash + map Misc), GetHero* natives, StringHash (SStrHash2), start locations, sound no-ops, GetSoundFileDuration=0, GetLocalPlayer=Player(0), MathRound (tie unsupported), and UNARMED_PARENTS for dummies.
- Coverage: 54/272 sample-clean (was 47); static 33 (+h05J); 55 dispatch, 217 remain. Newly clean: H08W, h03J, h05G, h05J, h05S, h05V, h072.
- Lane-tick pins: timers now also run for H08W, h03J, h05S and h05V; buffs now include h05G (Awfb stun) and h072 (Aslo slow).
- Tests: 751 passed / 0 failed / 68 ignored.
- Next: TriggerRegisterUnitEvent dispatch (43 handlers blocked; DAMAGED with GetEventDamage/Source, ISSUED_ORDER), GetUnitCurrentOrder (33), SetUnitUserData on world units (10), timer SetUnitX (8), OrderId (7), GetUnitPropWindow (6; all 8 writes are inside handlers), and the AUin/AUcs/ACfl/AOcl/ANfl/nonzero-Awfb dummy bases.

## Checkpoint 19 (2026-11-15)
- 광폭화 ability 행을 w3a에서 실측해 고정했다: `A08R`=Absk(bsk1@1=0, bsk2@1=0, adur@1=300), `A901`/`A902`/`A903`/`A11S`=AId1(Idef@1=0), `A08S`/`A12E`/`A128`=ACnr(Oar1@1=1000000/500000/1200000, aare@1=900), `A08T`/`A0RT`/`A0RR`=ACav, `A08Q`=ACrk(areq=R01R).
- `ACnr`의 `atar@1`은 `air,nonancient,self,ground,vulnerable,friend`로 아군까지 포함하므로, 상위 난이도의 광폭화 폭발은 아군에게도 들어간다.
- Tests: 757 passed / 0 failed / 68 ignored.
- Next: 순서대로 TriggerRegisterUnitEvent dispatch(43), GetUnitCurrentOrder/OrderId(33), 더미 피해 base(AUin/AUcs/ACfl/ANfl/AOcl/nonzero Awfb), SetUnitUserData(10), 타이머 내 SetUnitX(8), GetUnitPropWindow(6), GetHeroStatBJ 보너스(~50), 정확한 .5 MathRound.

## Checkpoint 20 (2026-11-15): TriggerRegisterUnitEvent 22 registrations audited
- The map calls `TriggerRegisterUnitEvent` 22 times (the directive's "43 handlers" is the population these registrations open). By event: EVENT_UNIT_DAMAGED 17, EVENT_UNIT_HERO_LEVEL 1, EVENT_UNIT_DEATH 1, EVENT_UNIT_ISSUED_ORDER 1, EVENT_UNIT_ISSUED_POINT_ORDER 1, and one variable `OyF`.
- Registration is doubly indirect: `set N1F=KCt` then `set KCt=function C1F` (:81124). Searching `function N1F` fails, so the real body only appears after the `TriggerAddCondition`/`TriggerAddAction` argument is resolved through its assignment chain. All 22 are resolved.
- 13 of the 17 DAMAGED registrations are copies of one function (C1F/L2F/a1F/ooQ/n4F/w9Q/b7F/b8F/I7F/l4F/x9Q/RoQ/i5F/EtQ; only the locals differ). The body accumulates `GetEventDamage()` into `oM[]` (per player) and a `GetUnitUserData` slot, rescaling by `QM*(k1F/tM)` when max life moves: a damage meter. Its only consumers are :16575 (a percentage display) and :63929-:63937 (top-damage tracking); it writes no unit number, so modelling it cannot change a simulation result.
- Only two registrations change numbers: (a) `ip` -> `Ept` -> `IDt` (:83974/:80798/:10080/:73617), the `GX[as]` state machine that reflects/protects damage on another player's creep and uses `SetUnitState(LIFE)`, `UnitAddAbility`, `UnitRemoveAbility`, `GetUnitCurrentOrder` and `BlzPauseUnitEx`; (b) `XC` -> `O7` -> `AIF` (:82012/:80080), HERO_LEVEL, already implemented.
- `EVENT_UNIT_DEATH` `kj` -> `GV` -> `vao` (:77143/:79484) aborts the ponegryph ritual on death and is already modelled on the `berry::ponegryph` side.
- `ht`'s ISSUED_ORDER/ISSUED_POINT_ORDER (:12327-:12328) belong to the same family as item 2 (`GetUnitCurrentOrder`/OrderId).
- Conclusion: item 1's real remaining work is `IDt` (creep damage protection) plus the two issued-order registrations, not the 13 meter copies. The meter family is closed by the "writes no unit number" ground.
- Tests: 757 passed / 0 failed / 68 ignored.

## Checkpoint 21 (2026-11-15): the order-id encoding, and why no native was added

- `OrderId` was answering the first four bytes of the order string (a FourCC). That is `UnitId`'s
  encoding, not `OrderId`'s: `engine-external:jassdoc-order-ids` registers `stop` 851972,
  `holdposition` 851993, `move` 851986, `smart` 851971, `patrol` 851990, `attack` 851983, and
  `OrderId("humanbuild") == 851995` shows the values come from an engine table. Two defects came
  with the FourCC: `slow` is three bytes and read 0 (the script compares
  `GetIssuedOrderId()==OrderId("slow")` twelve times, and a zero id matches every order), and
  `attack`/`attackground` share `atta`.
- Now: the six registered orders answer the engine's id; every other order string (the ~30 ability
  orders) answers FNV-1a over the whole string, which is injective, never 0 and cited as an
  approximation of the *value* only. The only observable of an id in this script is equality
  against another `OrderId(...)`/`GetIssuedOrderId()` (217 call sites, no literal comparison), so
  injectivity is the property that has to hold.
- `String2OrderIdBJ` follows the vendored `Blizzard.j:7636-7653`: order id, else unit id
  (`UnitId` = FourCC, per `UnitId2String(FourCC("hfoo"))`), else 0.
- `main` is the map's initialisation and common.j marks `OrderId` there ("returns 0 there"), so the
  init host answers 0 for `OrderId`/`String2OrderIdBJ`/`UnitId` and `""` for
  `OrderId2String`/`UnitId2String` instead of computing an id.
- Not attempted, deliberately: adding a *world* native (`GetUnitMoveSpeed`, `SetUnitUserData` on
  world units, timer `SetUnitX`, `GetUnitPropWindow`) or the runtime arms for the four order
  natives that are already in `WORLD_NATIVES` but still fall through to `Unsupported`. Each of
  those changes which handlers the 400-dispatch sample completes, so it changes `SAMPLED_CLEAN`,
  which is an exact-set pin (`sampled_dispatch_is_clean_for_exactly_these_handlers`) and needs the
  sample rerun to update. There is no `cargo` in the authoring container, so that pin cannot be
  refreshed here; shipping the change blind would either red the pin or silently drop a handler
  from it.
- Tests added: `order_ids_never_merge_two_different_orders`, `the_order_natives_answer_zero_during_map_init`.

## Checkpoint 22 (2026-11-15): unit events, body state, and a capability gate that cannot move a pin

### The problem this batch had to solve first

Every native that a handler can newly reach changes which handlers finish the 400-dispatch sample,
and `sampled_dispatch_is_clean_for_exactly_these_handlers` compares that outcome to the exact array
`SAMPLED_CLEAN`. Checkpoint 21 therefore declined to add any world native. That reasoning holds for
this batch too, so the batch is built so that the *measured configuration* is untouched:

* `Caps` (`spell::Caps`) says which checkpoint-22 natives the host answers. `Caps::PINNED` (the
  `Default`) answers none of them, i.e. exactly the behaviour every pin was measured under.
* `LAYER_CAPS = Caps::PINNED` is what `build()` stores in `SpellLayer::caps`, and the episode keeps
  calling `SpellLayer::on_attack` / `run_timers`, which dispatch with `self.caps`. So the episode's
  behaviour, `SAMPLED_CLEAN`, the static `ported` set and the gate are byte-for-byte what they were.
* `CP22_NATIVES` + `world_natives_cp22()` are separate from `WORLD_NATIVES`, and
  `OnAttackHandler::missing_cp22` / `ported_cp22()` report the extended static verdict. Reported,
  never dispatched.
* `on_attack_with(caps, ..)`, `run_timers_with(caps, ..)` and `on_unit_event(caps, ..)` are the
  explicit-caps entry points the new tests use.

The flip is one line (`LAYER_CAPS`), and it has been done: the sample was re-measured through CI (see
"The measurement, and the flip" below), `SAMPLED_CLEAN` now holds the 73 handlers measured under
`Caps::CP22`, and `LAYER_CAPS` selects `Caps::CP22`. To re-measure later, `spell_cp22_report` (ignored)
prints both caps side by side per handler:

```
cargo test -p or-ordr-core --lib spell_cp22_report -- --ignored --nocapture
```

Reverting to `Caps::PINNED` restores the checkpoint-16 behaviour (54 handlers), and the pin test will
say so because it samples under the layer's own caps.

### What was implemented

1. **Unit-event dispatch** (`jass_vm.rs`). `TriggerRegisterUnitEvent(trigger, unit, event)` (common.j
   :15715) is stored on the trigger object (`TriggerObj::unit_events`), so the undo journal restores it
   with the handle. `Exec::unit_triggers(st, unit, event)` finds the registrations for one unit and
   `Exec::fire_unit_event(..)` runs them through the same `fire_triggers` the player-unit path uses.
   `EventCtx` gained the event data: `damage`, `damage_source` (`EVENT_UNIT_DAMAGED`) and `order`,
   `order_target`, `order_point` (`EVENT_UNIT_ISSUED_ORDER` / `_POINT_ORDER` / `_TARGET_ORDER`).
   Natives: `GetEventDamage` (:15724), `GetEventDamageSource` (:15731), `GetIssuedOrderId` (:15185),
   `GetOrderTargetUnit` (:15296), `GetOrderPointX`/`GetOrderPointY` (:15203), `GetOrderedUnit`
   (:15068, "Same as `GetTriggerUnit` in this context").
   `SpellLayer::on_unit_event` is the journaled entry point (rollback on an unmodelled native, like
   `on_attack`).
2. **`SetUnitUserData` / `GetUnitUserData` on a world body.** common.j :19417-:19426: "This value is
   not used by any standard mechanisms in Warcraft III nor in the blizzard.j, so it is free to be
   harnessed." The write is carried back as `Effect::UserData { target, key, value }` and stored per
   world key in `EpisodeState::spell_user_data`, so it survives across dispatches and reads back inside
   the same one. The 13 damage meters of checkpoint 20 index `oM[...]` with it.
3. **`SetUnitX` / `SetUnitY`** (:16905/:16920, "low level call ... ignores all pathing") on a script
   dummy: the VM's own position moves, so a later `IssueTargetOrder` range check sees it. A world body
   is refused - its position is the episode's (`spell_world`), so a script write would fight the lane
   model, and which `KR`/`ZR` instance slots hold a body rather than a dummy is not established.
4. **`GetUnitCurrentOrder`** (:19184) on a script dummy: `VmUnit::order` is set when the port's
   `order()` accepts a cast order. A world body is refused, with the reason recorded in the code: the
   two map reads on a body (`:11075`, `:19436`) pass the result to `fPt` (:5224), which then *orders
   that body* - and an order to a world body is unmodelled, so there is no port state to answer from
   and jassdoc gives only the signature.
5. **`GetUnitMoveSpeed`** (:18439): the type's own `umvs` from `war3map.w3u` (`MapData::spell_move_speed`;
   the line units h001-h009 and the handlers' own types carry 522, the wave units 300 - Step43's
   measurement). Refused when (a) the type does not override `umvs`, because the base SLK row is not in
   the .w3x - the same gap Step43 records for the wave units' attack range - or (b) the port holds an
   active `Aslo` slow on the body, because then the engine's composed value is not the base.
6. **Tests** (all in `spell::tests`):
   * `the_pinned_caps_are_the_configuration_the_sample_runs_under` - `layer.caps == Caps::PINNED ==
     Caps::default()`, `world_natives_cp22()` adds and never repeats, `ported => ported_cp22`.
   * `the_checkpoint_22_natives_are_unanswered_under_the_pinned_caps` - every `CP22_NATIVES` name still
     answers `Unsupported` with the pinned caps (the property that keeps the sample where it is).
   * `a_unit_event_runs_only_the_triggers_registered_on_that_unit` - registration is per unit; the
     action damages `GetEventDamageSource()` by `GetEventDamage()`, so one `Effect::Damage` pins the
     amount and the source at once.
   * `an_issued_order_event_carries_its_order_target_and_point` - the action sums
     `GetOrderPointX()+GetOrderPointY()+I2R(GetIssuedOrderId())` (1.5 + 2.5 + 4 = 8.0) and damages
     `GetOrderTargetUnit()`, pinning all four order reads in one number.
   * `a_dummy_moves_and_keeps_its_own_user_data_while_a_body_refuses`, and
     `a_body_user_data_write_is_carried_back_as_an_effect` (also asserts the pinned refusal).
   * `move_speed_comes_from_the_types_own_umvs` - 522 for `h013`, refusal for `n000` (no `umvs`) and for
     a body carrying a `Slow` buff.
   * `spell_cp22_report` (ignored) - the measurement command above.

### The measurement, and the flip

The authoring container has no Rust toolchain and no way to link one, but the repository's `CI`
workflow does run the suite, and a push to the branch makes it run there. So the sample was measured
through CI:

1. The first run compiled the library and failed only in the new test target (unit handles passed
   where jass values were expected) - fixed.
2. The second run was green except a test of this batch (a `SetUnitUserData` write on a world body is
   *allowed* under `Caps::CP22`) and the pre-existing `order_ids_never_merge_two_different_orders`
   failure that the first CI run ever surfaced (see the checkpoint-21 correction below).
3. A probe run measured the 400-dispatch sample under `Caps::CP22`: **73 handlers reach 400/400**,
   19 more than checkpoint 16's 54 - `h01Y`, `h02Q`, `h02T`, `h02X`, `h02Y`, `h03S`, `h043`, `h04I`,
   `h04U`, `h05D`, `h077`, `h07I`, `h07R`, `h08I`, `h09X`, `h0BI`, `h0BQ`, `h0C8`, `h0CP`. The probe
   also exposed two handlers (`h067`, `h0AF`) faulting on `SetUnitX of a non-unit`: the map passes a
   unit local that a failed creation left null (`:5201`).
4. `SAMPLED_CLEAN` is that set, `LAYER_CAPS` is `Caps::CP22`, `sample_handler` samples under
   `SpellLayer::caps` (so the pin describes what the episode runs), and null-unit writes are no-ops.
5. Dispatching 19 more handlers moved two episode pins, which were updated from the observed values:
   the lane-tick timer list (16 of the new handlers run a timer there) and the lane buffs (`h07I`
   `B05S` bloodlust, `h08I` `B06O` frost armor with `Ufa2` 0).
6. `h08I`'s timer then hit `GetRandomInt with OI==0`, which turned out **not** to be an unmodelled
   corner: `Mto`/`yto` (`:4115`, `:4474`) seed `OI` with `GetRandomInt(1,1000000)` when it is 0, and
   the map's LCG (`OI = ModuloInteger(0x10dcd*OI+1, 0x7fffffff)`) has exactly one zero preimage, so a
   draw can land on 0. The host now draws `GetRandomInt` from the episode's engine rng - the same
   engine-approx `GetRandomReal` carries (residual: the stream identity is unverified) - and only the
   map's seed moves; every later draw is the map's own arithmetic.
7. Final state of `or-ordr-core`: **304 passed, 0 failed, 3 ignored** (run 43695079973), including
   `sampled_dispatch_is_clean_for_exactly_these_handlers` against the refreshed 73-name set.

The rest of the workspace is still red in `crates/or-ordr-core/tests/citation_parity.rs`
(`war3map.wts: raw size`, 1757911 vs 1830662) and the `or-ordr-learn` `eval_contract` batch ("the
summary's content hashes are missing or malformed"); both are **pre-existing on `main`** (main's run
43691101354 fails the same tests) and are not from this batch.

### Deliberately not done, and why

* **Wiring a DAMAGED dispatch into the episode.** `Z7F` :34047-:34062 creates the stage body and
  registers its DAMAGED trigger, `A1F` :4166-:4175 and `C2F` :7506 add the same for the other bodies,
  and `nyF` :7845-:7852 is the instance helper. The port does not run any of them: it presents its own
  stage body from `story::STAGES`. Firing the meter family on the stage would commit handler state on
  every stage hit for a handler that was never "registered" by the script, which is invention rather
  than fidelity. The honest next step is to let the script create those bodies (`Z7F`) and take the
  handle from it.
* **`GetUnitPropWindow` / `SetUnitPropWindow`.** The 8 reads are all of the shape
  `GetUnitPropWindow(u)*bj_RADTODEG != 64.` (`:7749`, `:17235`, `:27600`, `:31079`, `:32920`,
  `:74553`, `:77516`, `:77572`), i.e. "is this unit still frozen?" - the map freezes units by
  `SetUnitPropWindowBJ(u,64.)`/`0`. The value the engine reports for a fresh unit would be the type's
  `ucpt`, which the .w3u carries as `0.225` for h001/h013/h02U and `0` for `h0F5`; whether the engine
  reads that row as degrees or radians is not established (common.j says the getter is in radians,
  which 0.225 is not if the field is degrees). Freezing is not modelled at all, so a read cannot be
  answered either way; it stays out until the CASC `UnitData.slk` `ucpt` row and its unit are cited.
* **The damage-bearing dummy bases** (`AUcs`, `ANfl`, `AUin`, `ACfl`, `AOcl`, nonzero `Awfb`). Measured
  from `war3map.w3a` (152 map abilities over those six bases; `ANfl` has **0** rows in this map) so the
  next batch starts from data:
  * `Awfb` damage is **not** the blocker it looked like: 44 rows, 40 of them with `Htb1@1` 0 or absent.
    The damage-bearing ones are `A071` (1.0, `acdn` 85), `A11H` (1.0, `acdn` 70), `A0SW` (5000, `aare`
    5000) and `A07W` (22500@1 / 50000@2 with `amcs` 100 - a mana cost, which the cast model already
    refuses).
  * `AUin` (96 rows: `A001`, `A0NU`, `A0Q6`, `A12Y`...) has `Uin1@1 = 0.0` in **every** row: the
    inferno's damage in this map is scripted (`IHo`), not the ability's. So `AUin` is blocked by the
    art/area path, not by damage.
  * `AUcs` (`Ucs1` damage, 8 rows): `A07K` 8000, `A0TP` 6000, `A0ES` 850 (`Ucs3` 925), `A08D` 600,
    `A0VS` 150, `A07J`/`A0H1`/`A0SI` 0; `aare` 200-250, `amsp` 1650-3500.
  * `AOcl` chain lightning: `A054` only (`Ocl1` 6000, `Ocl2` 8 = decay, `Ocl3` -0.1, `aare` 1250,
    `atar` air/enemies/neutral/ground).
  * `ACfl` cluster rockets: 3 rows, `A03O`/`A085` (7000) and `A086` (1500), but they override
    `Ocl1`/`Ocl2` and `Ucs3` - field ids that are not this base's own data fields - so what the engine
    reads for them is not established. That is a mapping question, not a modelling one.
  Each of these needs area/chain target selection over the port's bodies (which lane rows a cone, a
  chain or an area hit), and that would change episode numbers. It cannot be validated in this
  container, and it is inert until `SAMPLED_CLEAN` is re-measured, so it waits for a batch that can run
  the suite.

### Residuals recorded

* A unit event's `GetTriggerPlayer` is null: common.j/jassdoc document the getter for player-unit
  events, so the port does not claim an answer.
* Enumeration order for a multi-target base is still documented-not-modelled (checkpoint 16).
* `GetUnitCurrentOrder` of a dummy is left at the order it accepted; the engine clears it when the cast
  finishes. Its world-body refusal is unchanged.
* `SetUnitX`/`SetUnitY` move a dummy without the engine's "does not cancel orders" nuance being
  observable (the port has no walking model for a dummy); a null unit is a no-op.
* `GetUnitMoveSpeed` does not apply the engine's clamp or any aura/item term, and refuses a slowed
  body.
* `GetRandomInt` reseeds `OI` from the episode's engine rng (engine-approx: stream identity
  unverified). It fires only when the map's LCG lands exactly on 0, but if the engine's seed differed
  the whole subsequent `OI` stream would differ - the same exposure `GetRandomReal` already carries.
* The `oM[...]` damage meters write no unit number (checkpoint 20), so dispatching them cannot change
  a simulation result; their value is the `SetUnitUserData` plumbing being pinned.

### Correction to checkpoint 21 (found by the first CI run, checkpoint 22)

The first CI run on this branch (`docs/ci/github-actions-ci.yml` only reached the repository after
checkpoint 21 merged) failed `order_ids_never_merge_two_different_orders` on
`assert_eq!(unit_id("slow"), 0)`: `slow` is **four** bytes, not three, so a FourCC reads its bytes
(`0x736C6F77`) and the checkpoint-21 note's claim that "`slow` is three bytes and read 0" was wrong.
What actually holds, measured over the map's 34 distinct order strings: none is shorter than four
bytes, and `attack`/`attackonce` share `atta`, so the FourCC encoding merged two orders the script
issues and compares separately. The FNV-1a fallback stays (it is what makes the encoding injective),
the test now asserts the true property (`unit_id("hfoo") == type_id("hfoo")`,
`unit_id("slow") == type_id("slow")`, `unit_id("abc") == 0`), and the doc comments no longer repeat
the three-byte claim.

The same run showed the rest of the new code green: 302 passed / 2 failed before the fix, where one
failure was the order-id assertion above and the other was a test of this batch (a `SetUnitUserData`
write on a world body is *allowed* under `Caps::CP22`, so the "body refuses" list had to drop it).
The critical pin - `sampled_dispatch_is_clean_for_exactly_these_handlers` - passed, i.e. the pinned
configuration really is untouched. `loaders_match_python_line_for_line` and the `or-ordr-learn`
`eval_contract` failures are pre-existing on `main` (same failures in main's run 43691101354) and are
not from this batch.

## Checkpoint 23 (2026-11-15): the trigger object, ownership, and what a body refuses

### What was implemented

Checkpoint 22 ended with a list of things it deliberately did not do. This batch takes the parts of
that list that could be finished from evidence already in the repository, and measures the rest
instead of guessing. Four groups, each behind its own [`Caps`] field, plus one VM-level correction:

1. **The trigger object** (`jass_vm.rs`, no `Caps` switch — it is the VM's own object, not a world
   native). `TriggerAddAction` returned nothing, so the `triggeraction` the map stores (`triggeraction
   array br` :1515) was null and `TriggerRemoveAction(lr[f6F],br[f6F])` (:70256) could never have
   worked. `TriggerAddCondition` had the same gap (`triggercondition array uP` :1307). Both now
   return the handle common.j declares (:15839/:15809), and `TriggerRemoveAction` :15849,
   `TriggerRemoveCondition` :15814 and `DestroyTrigger` :13959 act on the trigger's own lists.
   Identity is the value added (the code, or the boolexpr handle); the script adds and removes each
   value once, so no site can tell it from a per-add object.
2. **A script dummy's lifecycle** (`dummy_lifecycle`): `KillUnit` :16810, `RemoveUnit` :16820,
   `ShowUnit` :16825, `PauseUnit` :17887, `BlzPauseUnitEx` :28729. `KillUnit` sets a new `VmUnit.dead`
   (read by `IsUnitType(UNIT_TYPE_DEAD)`), `RemoveUnit` sets the existing `removed` flag (so a later
   order answers false), and a pause or a hide is recorded nowhere because the port's dummy carries no
   buff, effect or visibility state and the script reads none of them back.
3. **Ownership** (`ownership`): `IsUnitOwnedByPlayer` :18556 is `GetOwningPlayer(u) == p`.
4. **Camera noise and queued animation** (`presentation`): `CameraSetSourceNoise` :23914,
   `CameraSetTargetNoise` :23900, `CameraSetSourceNoiseEx` :23946, `CameraSetTargetNoiseEx` :23933,
   `QueueUnitAnimation` :17237. The camera calls are the client's own view (common.j :23911: "This will
   not affect the camera's target coordinates"; Blizzard.j wraps every one in `if GetLocalPlayer() ==
   whichPlayer`, :4045-:4052) and nothing in the script reads a camera or animation value back.
5. **A dummy's fly height** (`fly_height`): `GetUnitFlyHeight` :17084, with `SetUnitFlyHeight` (already
   accepted as presentation) now writing a `VmUnit.fly_height` the script can read back: the map's
   `:13743` arc is `SetUnitFlyHeight(u, GetUnitFlyHeight(u) - k, 0)`.

### The measurement, and the flip

Same two-step as checkpoint 22, and the same tool: the authoring container has no `cargo`, so a
temporary in-suite probe printed the 400-dispatch sample under `Caps::CP23` through CI (run
43699164095), and the pin was written from that output:

* **78 handlers reach 400/400** under `Caps::CP23`, 5 more than checkpoint 22's 73: `H093`
  (`TriggerRemoveAction`), `h08P`, `h09Q`, `h0CM` (the same, and `h09Q`'s `TriggerRemoveCondition`)
  and `H0BV` (`IsUnitOwnedByPlayer`).
* `SAMPLED_CLEAN` is that set and `LAYER_CAPS` is now `Caps::CP23`.
* One episode pin moved with the five: the lane-tick timer list gained `H0BV`, `h09Q`, `h0CM`
  (`episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick`). The lane-buff pin
  did not move.

### What the probe measured about the rest, and why nothing more was claimed

The same run printed every rollback the sample still hits. These are the honest reasons the batch
stops where it does - each number is a count of handlers, not of call sites:

| blocker | handlers | why it stays open |
|---|---|---|
| `GetUnitCurrentOrder` of a world body | 38 | The map's two body reads (`:11075`, `:19436`) pass the result straight into `fPt` (:5224), which then issues `holdposition`/`attack` **to that body**. An order to a body is unmodelled, so answering the read would only move the rollback one native later. Modelling it means modelling a body's order, i.e. the lane/army movement model. |
| `PauseUnit` of a world body | 3 | The three handlers pause a **body**, not a dummy: the batch answers only the dummy case by design. |
| `UnitAddAbility`/`SetUnitAbilityLevel` on a world unit (`A11S`, `A04R`, `A04P`, `A04Q`) | 12 | These are not inert rows: `A04P` is `Idef` 0..-31 over 32 levels, `A04R` is `isr2` 0..-0.25 over 26, `A11S` is an `AId1`/`Idef` ladder with `alev` 46. Admitting them means modelling armour and attack-speed terms on a body, which is a bigger claim than this batch can pin. |
| `MathRound` of an exact half | 11 | No registered source states the tie rule (checkpoint 22 left it for the same reason). |
| `GetUnitPropWindow` | 6 | Still needs the CASC `UnitData.slk` `ucpt` row and its unit. |
| `dummy <type> carries abilities` | ~40 types | The dominant cluster, and it is the damage-bearing base family: these dummies carry exactly one non-standard ability (`e04G` `A136`, `e023` `A054` = `AOcl`, `e00K` `A089`, `e03Y` `A045`, ...) on top of `Aloc`/`Avul`. Checkpoint 22 already measured the six bases (`AUcs`, `AOcl`, `ACfl`, `A11...`); what is missing is area/chain target selection over the port's bodies, which changes episode numbers, so it needs a batch that can run the whole suite. |
| `GetHeroStr/Agi/Int with bonuses` | 11 | Attribute-bonus sources (items, auras) are not modelled. |

### Residuals recorded

* A `triggeraction`/`triggercondition` is identified by the value added, not by a per-add object
  (common.j allows the same function twice on one trigger; this script does not).
* `DestroyTrigger` clears the registrations, conditions and actions and disables the trigger; the
  handle stays allocated, and the map nulls its global right after (:25156-:25157).
* A paused dummy's "orders are stored when paused and fired on unpause" (common.j :17882) has
  nothing to act on: the port's dummy cast is instantaneous.
* A killed dummy answers `IsUnitType(UNIT_TYPE_DEAD)` true; `GetWidgetLife` of a dummy is still the
  pre-checkpoint-23 answer (0.0), so the map's `Npo`-style alive test reads a dummy as not alive
  whichever side of the kill it is on. That gap predates this batch and is not widened by it.
* A dummy's fly height starts at 0; the type's own `umvh`/movement height is not read (the map's
  dummies carry `umvh` 30..150 and `umvt` `fly`).
* Camera noise is not applied to any per-player state (there is one local client, `Player(0)`).

## Checkpoint 24 (2026-11-15): the script creates the stage body, and its damage event fires

Checkpoint 22 stopped here on purpose: "Firing the meter family on the stage would commit handler
state on every stage hit for a handler that was never 'registered' by the script, which is invention
rather than fidelity. The honest next step is to let the script create those bodies (`Z7F`) and take
the handle from it." This batch takes that step.

### What runs now, in the map's own order

1. `EpisodeState::story_spawn` sets `spell_stage_script = Some(k)` instead of only writing the port's
   own body numbers. A reset has neither a game clock nor a VM, so the script cannot run there.
2. The next combat tick's first act (`RoundCombat::spell_stage_spawn`, before `spell_timers` and
   before any lane attack) calls `SpellLayer::run_stage_spawn`, which runs `STAGES[k].spawn_fn`
   (`Z7F` :34047 for `n000`, `A1F` :4166 for `n002`, ... `d2F` :38655 for `n009`) under
   `Caps::CP24`, journaled like every other entry point.
3. Inside that call:
   * `CreateUnit(Player(5),$6e30..,GetRectCenterX/Y(Oc),bj_UNIT_FACING)` (:34048) adopts the body the
     episode is presenting - it interns `stage_body_key(k)` and returns that handle, so the script's
     local `R7F` **is** the simulated body. (All fourteen spawn sites use `CreateUnit` with the rect
     centre; `CreateUnitAtLoc` keeps its old path.)
   * `UnitAddAbility(R7F,$41393034)` (`A904`) and `SetUnitAbilityLevel(R7F,$41303451,Rv)` (`A04Q`)
     (:34051-:34052) are answered on a stage body, the only world body a non-`A04M` ability write is
     allowed on, and only while that body's own spawn function runs.
   * `CreateTrigger` / `TriggerRegisterUnitEvent(g7F,R7F,EVENT_UNIT_DAMAGED)` / `TriggerAddCondition`
     with `MCt` (:81121 `set MCt=function b7F` inside `mrF`, called from `main` :81169) are the VM's
     own objects, so the subscription is the script's.
   * `KMo(0)` (:4152) takes a timer from the pool (`dS` 1024 after `main`, measured), and
     `TimerStart(VY,1.,true,eCt)` arms nothing (see residuals).
4. Every hit the port lands on the stage fires that subscription first, in
   `RoundCombat::spell_stage_damaged`: `EVENT_UNIT_DAMAGED` with `GetEventDamage` = the hit's amount
   and `GetEventDamageSource` = the attacking army unit's handle, from the three places the port
   damages a stage body - the story phase's own attack (`:6813`-era `hit`), a handler's spell damage
   (`Effect::Damage` on `Body::Stage`), and the fixed proc row. The event runs **before**
   `damage_story_at`, the way the engine's damage event precedes the damage.

`Caps` grew two fields and one const (`Caps::CP24`, which `LAYER_CAPS` now selects):

| field | what it admits | why it is not invention |
|---|---|---|
| `stage_script` | `CreateUnit` of the spawning stage's type adopts the presented body; `UnitAddAbility`/`SetUnitAbilityLevel` of `A904`/`A04Q` on a stage body | the call is the map's own creation line, and the body it names is the one the episode simulates; the port adds no ability the script did not write |
| `player_controller` | `GetPlayerController` :18690 from the `config` writes (`:84125`-`:84134`, now carried on `VmState`) | the meter `b7F` :36289 branches on it; the value is the map's own write |

### The measurement (CI run 43702299107 and the run that follows it)

* All fourteen spawn functions run to their end under `Caps::CP24` (`SPELLCP24STAGE`: `fired` 1,
  one `EVENT_UNIT_DAMAGED` trigger on the body it created, no unmodelled native, no runtime error).
* A stage hit fires exactly that trigger: `lY` (the meter's running total, `:36286`
  `set lY=lY+GetEventDamage()`) goes 0 -> 1234 for a 1234 hit, with no effect emitted.
* `SAMPLED_CLEAN` is **unchanged at 78**. The stage-script answers are not on any on-attack
  handler's path, so this batch adds no dispatched handler: what it adds is that the stage body's
  `EVENT_UNIT_DAMAGED` handler is now reached the way the map reaches it, from the map's own
  registration, instead of not at all.
* The episode pins did not move either (the only failures in the first run were this batch's own two
  tests, one of which pinned `Rv` from an assumption instead of a measurement - corrected below).
* Map state after `main`, measured: `Rv` 21, `rv` 0, `HS` true, `dS` 1024, `OI` 0.

### The `Rv` finding, recorded with its consequence

*Corrected at checkpoint 25: the premise below - that JASS identifiers are case-insensitive, so `rv`
and `Rv` are one variable in the engine - is wrong. JASS variable names are case-sensitive, so the
engine keeps `Rv` at 21 for every stage body and `rv` as the spawn counter, which is what this port
already does. The paragraph is left as it was written, with the correction and its evidence in the
checkpoint-25 section; no model changed.*

The decompiled script declares **both** `integer rv=0` (:640) and `integer Rv=21` (:641), and every
spawn function ends with `set rv=rv+1` (`:34059`, `:4178`, `:28094`, ...). JASS identifiers are
case-insensitive, so in the engine those are **one** variable: `Rv` is 21 when `Z7F` runs, so the
`n000` body carries `A04Q` at 21, then `Rv` becomes 22 and the `n002` body carries 22, and so on -
stage k carries 21+k. This port's parser resolves identifiers case-sensitively, so `rv` and `Rv` are
two slots: `Rv` stays 21 (measured) and `rv` counts 1, 2, 3 ... as the spawns run.

Consequence, and why nothing was changed here: the port presents every stage body's `A04Q` at
`story::rv_level(difficulty)` (21, or 16 on nightmare) and `story::stage_damage` scales magic damage
by that same level, so the two agree with each other and the script's write is a no-op on the body
it just created (measured: the spawn produces no `Effect::Level` at all). Against the engine every
stage after the first is under-scaled by 0.01 per stage in `Def5` (1% of magic damage per stage).
Following it means making the story damage model read a per-stage level, which moves every
autonomous story golden and needs its own measurement - it belongs to the story-damage model, not to
this wiring, and it is the first item of the next batch.

### Residuals recorded

* **The spawn's 1 s timer does not run.** `KMo(0)` hands back a `qr[]` timer that `uvF` (`:85886`)
  created during `main`, and the initialisation host allocates `CreateTimer` as an opaque handle, so
  `TimerStart(VY,1.,true,eCt)` finds no timer object and does nothing. `eCt` = `j7F` (:55646) only
  does `set aY=aY+1`, and `aY` is read once (`WS[0]=aY` at :71422, the `n000` kill handler). The
  same is true of the `.25 s` display timer `KY`/`TCt` the meter starts on its first hit.
* **The event's amount is the port's pre-modifier damage.** `GetEventDamage` carries the amount the
  port dispatched (the attack's damage before its own `DamageBonus`/armour step, or the handler's
  `UnitDamageTarget` amount as written). Which side of the attack/defence multiplier the engine
  reports is not established; nothing can depend on it here, because the only registered handler
  (the meter `b7F`) writes no unit number (checkpoint 20) and emits no effect (measured).
* **The port's own meter still runs.** `story_credit` (the reward share's numerator,
  `story.rs:1220`) is the port's computation of the same quantity the map's `lY` now holds. The two
  are not unified: `story_credit` feeds payouts, and reading `lY` instead would change every reward
  number, so that is a later, measured step.
* **A damage effect from the stage event does not open a second event** (`spell_stage_event_open`).
  The engine recurses (with its own guard); no handler in this map deals damage from a stage damage
  event, so the difference is not observable here. A lane effect from a stage event is recorded as
  `spell_errors` instead of being landed, which is also unreachable today.
* **Other `Player(5)` bodies are still not created by the script.** `:8473`/`:8475`/`:8477`
  (`o02Q`/`o02M`/`o02R` at `oc`), `:10076` `n00G`, `:19046` `n00E`, `:36495` `o02N`, `:73613` `n00F`
  register their own damage handlers (the `IDt` creep-protection family of checkpoint 20) and none
  of them is a story stage. They are the next batch's target, and the machinery is now in place for
  them.
* A spawn that rolls back (an unmodelled native inside the spawn function) leaves the body with the
  presentation `spell_world` gives it and **no** subscription; it is recorded as
  `spell_rollbacks["stage-spawn:<native>"]` and `spell_stage_subscribed` stays false, so no hit can
  fire an invented handler. Nothing rolls back today (measured).

## Checkpoint 25 (2026-11-15): the order-id runtime arms, and the `Rv` premise corrected

### The gap this batch closed

Checkpoint 21 gave `OrderId` an engine value plus an injective fallback, but only the *initialisation*
host answered it. `OrderId` and `String2OrderIdBJ` were listed in `WORLD_NATIVES`, so a handler whose
closure reached them counted as statically complete, while the runtime `WorldHost` had no arm for
either: every dispatch that got there rolled back as `Unsupported("OrderId")`. `Caps::order_ids`
(`CP25_NATIVES`) adds the arms:

| native | answer | source |
|---|---|---|
| `OrderId` | `order_id` (the engine table, then the injective fallback) | common.j :1749; checkpoint-21 note |
| `String2OrderIdBJ` | `string2_order_id` (order id, else unit id, else 0) | `Blizzard.j` :7636-:7653 |
| `UnitId` | `unit_id` (FourCC) | common.j :1777 |
| `OrderId2String`, `UnitId2String` | the empty string | common.j :1772/:1790 carry `@bug Always returns null after the game is loaded`; `OrderId2String` adds "Returns empty string in this case" |
| `IssueTargetOrderById` | the decoded order string, then the checkpoint-17 target-cast path | common.j :19103 |
| `IssuePointOrderById`, `IssueImmediateOrderById` | unmodelled - their string forms already are | common.j :19083/:19053 |

Every id a by-id order can carry is one this port computed, so it decodes exactly: the six registered
engine orders from the table, and everything else from the script's own string literals
(`jass_vm::string_literals` → `SpellLayer::order_names`, first literal wins, engine ids inserted
first). That second half is what the measurement turned on - the sample's remaining by-id rollbacks
are `OrderId("frostarmor")` = -1091679636 and `OrderId("bloodlust")` = 1032884251, both ability
orders the port already models, so `IssueTargetOrderById(dummy,OrderId("frostarmor"),target)` casts
the `AUfa` the cast model knows. An id the script never writes (the unit-id form
`IssueImmediateOrderById(barracks,FourCC("hfoo"))`, or a value read back from the engine) still rolls
back rather than being guessed.

### The measurement, and the flip (CI runs 43705920408 and 43706741742)

* With the arms but **without** the literal table (run 43705920408) the 400-dispatch sample stayed
  **78** and no `OrderId` rollback remained in it: the arms closed every one, but each handler that
  had one also reaches a native the port does not model, so closing it moved no handler over the
  line. That is the honest reading of the checkpoint-18/21 "`OrderId` (7)" line: seven handlers *name*
  it, none was one native away from finishing.
* With the literal decode as well (run 43706741742) the sample reaches **80**: `H0CL` and `h00U` are
  new, nothing dropped. Both were one native short: run 43705920408 sampled them at 368/400 and
  332/400, rolling back on `IssueTargetOrderById of the id 1032884251` (`bloodlust`) - `H0CL` is
  `wLo` (:74774, the cast at :74791) and `h00U` is `vmo` (:74257, the cast at :74266).
* `SAMPLED_CLEAN` is those 80, `LAYER_CAPS` is `Caps::CP25`. One episode pin moved with the two:
  `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick` gained their bloodlust
  buffs (`H0CL` `B09H` `attack_speed` 0.0 - the row's `Blo1` is 0, so the cast is the buff alone -
  and `h00U` `B00F` 3.6). No story golden and no other number moved: neither handler fires in the
  story path the suite walks.
* Map state after `main`, unchanged: `Rv` 21, `rv` 0.

### What still blocks the handlers that name a checkpoint-25 native (run 43705920408, grouped)

| blocker (any rollback of the handler, timers included) | handlers |
|---|---|
| `dummy <type> carries abilities` (38 distinct types) | 52 |
| `UnitAddAbility <base> on a dummy` | 43 |
| `GetUnitCurrentOrder` of a world body | 39 |
| `GetHeroStr/Agi/Int with bonuses` | 11 |
| `IssueTargetOrderById` of an id the script never writes | 8 |
| an ability write on a world body (`A11S` 7, `A04Q` 3, `A04P` 2, ...) | 8 |
| `MathRound` of an exact half (in a timer) | 6 |
| `GetUnitPropWindow` | 4 |
| `UnitCountBuffsEx` | 3 |
| a read of a null location / `CreateUnitAtLoc` of one | 3 + 2 |
| `PauseUnit` / `BlzPauseUnitEx` of a world body | 2 + 1 |
| `SetUnitX` / `KillUnit` of a world body | 2 + 1 |

### The `Rv` correction, with its evidence

Checkpoint 24 recorded that `rv` (:640) and `Rv` (:641) are one variable in the engine because "JASS
identifiers are case-insensitive", and that stage *k* would therefore carry `A04Q` at 21+*k*. The
premise is wrong. JASS is case-sensitive - warcraft.wiki.gg `JASS`: "unlike that language [Delphi], it
is case sensitive"; Vexorian's "An Introduction to Jass": "typing A is not the same as typing a" - and
the map's own data settles it without any community source: of its 4,032 globals, 1,327 names collide
when case is folded and **630 of those collisions are pairs of different types** (`a` `boolean` vs
`A` `hashtable`, `p` `boolean` vs `P` `integer`, `t` `hashtable` vs `T` `trigger`). One slot cannot
hold a boolean and a hashtable.

The script's logic agrees: `rv` is the stage counter (`set rv=rv+1` closes each of the 14 spawn
functions) and the round-35 defeat check reads it (:62255-:62291 `if rv<=9` / `<=11` / `<=12` /
`<=13`), which could never hold if `rv` started at `Rv`'s 21. So the engine keeps `Rv` at 21 (16 on
nightmare) for every stage body - the level `story::rv_level` presents and `story::stage_damage`
scales by. **No model changed at this checkpoint**; the checkpoint-24 paragraph above is annotated,
the two code comments that repeated the claim are corrected, `docs/engine-external-evidence.md` gains
`engine-external:jass-case-sensitive`, and
`spell::tests::globals_that_differ_only_in_case_are_different_globals` pins the property.

### The brief's third priority (another handler cluster): measured, not taken

The census above is the answer to "which cluster can be added without invention". Each candidate the
directive named is now a number, and each needs a model the port does not have:

* **`GetHeroStr/Agi/Int with bonuses`** (11): needs the attribute-bonus sources the map's items and
  auras apply, which no registered source gives at row granularity.
* **`A11S` on a body** (7): measured from `war3map.w3a`, `A11S` is `AId1` with `alev` 46 but `Idef`
  written only at level 1 (= 0), so what the base ladder leaves at levels 2..46 is not established;
  and its script role is settled (`.79 + .01 * level`, `LaneRow.a11s`), so admitting the write would
  land in `LaneRow.a11s` and move every lane damage number - a story-damage model question, not a
  native one.
* **The damage-bearing dummy bases** (52 handlers over 38 types): area/chain target selection over the
  port's bodies, as checkpoint 22 measured.
* **`GetUnitCurrentOrder` of a world body** (39, the largest single blocker): the map's two body reads
  feed `fPt` (:5224), which then orders that body, so answering the read only moves the rollback one
  native later (checkpoint 23's reason, now quantified).

Nothing in this list is a one-line answer, so this batch stops at the order-id family rather than
claiming a cluster it cannot pin.

### Residuals recorded

* `OrderId2String`/`UnitId2String` answer `""` for every id: common.j's post-load behaviour is null
  and the empty string is the API's own answer for an id with no text form. No site reads either.
* An id computed at runtime from a non-literal string (e.g. `SubString`) is not in `order_names`, so a
  by-id order of it rolls back. The sample shows only `frostarmor` and `bloodlust` as live by-id ids,
  plus the two unwritten values above.
* `IssuePointOrderById`/`IssueImmediateOrderById` stay unmodelled even for a decoded id, as their
  string counterparts are.
* `String2OrderIdBJ` never reaches its unit-id step, because `order_id` never answers 0 (checkpoint
  21's injectivity requirement). A handler that relied on the fallback would read the hash instead;
  none does today.
* The literal table is keyed by the whole script's string literals, so a hash collision between two
  literals would keep the first. Measured over this script's literals with the same hash: no pair
  collides, so every id the script can compute decodes to exactly one string.

## Checkpoint 26 (2026-11-15): a world body's current order, and the acquisition range behind it

### The lever this batch was aimed at

Checkpoint 23 and 25 both ended on the same line: `GetUnitCurrentOrder` of a world body blocked 39
handlers, "the largest single blocker", and answering it "would only move the rollback one native
later" because the map's two body reads (`:11075`, `:19436`) feed `fPt` (`:5224`), which then *orders
that body*. This batch takes that whole chain instead of the read alone: the read, the acquisition
range `fPt` reads on its next line, and the one order `fPt` issues.

### What the map actually does (`war3map-recovered.j`)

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
  fPt(lft,aft,fft)`, `:19436` `local integer Pbt=GetUnitCurrentOrder(ibt)` -> `:19440
  fPt(ibt,cbt,Pbt)`; the instanced family does the same through the instance table
  (`call dHF(as,10,GetUnitCurrentOrder(LoadUnitHandle(KR,0,as*$1f4)))`, ~65 sites, read back as
  `LoadInteger(RR,0,as*$1f4+10)`). Every read in the script is of `GetAttacker()` inside the attack
  event.
* `fPt` runs after `IssueImmediateOrder(u,"metamorphosis")`: it restores the order the unit had
  before it transformed.
* `GetUnitAcquireRange` (`:5228`) is the script's only acquisition native - one read, and **no**
  `SetUnitAcquireRange` anywhere - so it is a static per-type value.

### What the engine answers (the point this batch turns on)

`GetUnitCurrentOrder` of a unit that is **attacking on acquisition is 0**, not `attack`. Hive thread
300401 ("GetUnitCurrentOrder not detecting automated orders", 2017-10-27) is that measurement, made
with exactly this map's read shape - a trigger on `EVENT_PLAYER_UNIT_ATTACKED` printing
`GetUnitCurrentOrder(GetAttacker())`: "Similarly, if the target was acquired automatically, the order
id returned is 0, meaning there wasn't even an order event that fired", and "From my tests, attacking
upon auto-acquisition returns 0 on the attacker." A unit with no order also answers 0 (same thread;
Hive 84533). Full quotes in `docs/engine-external-evidence.md`
(`engine-external:hive-getunitcurrentorder`).

So the map's own two `attack`/`smart` branches in `fPt` are written for a *player-issued* attack; the
handlers that reach `fPt` all fire from an acquired attack, so the branch the engine takes is the
first one, `holdposition`. The port follows the engine's answer, not the author's expectation.

### What was implemented

| piece | answer | why it is not invention |
|---|---|---|
| `GetUnitCurrentOrder` of a world body under `Caps::body_order` | the order the episode holds for that body (`WorldUnit::order`): the script's own last write to it, else 0 | the port issues no attack order to a body - its lane and stage attacks are the engine's auto-acquisition, whose answer is cited above. A body the episode is *walking* under the player's own order answers `None` (rollback): the engine would report that order's id and the port does not hold it. A lane row answers `None` for the same reason (its walk is the lane model, not an order). |
| `IssueImmediateOrder(body,"holdposition")` under `Caps::body_order` | recorded as the body's order (`Effect::Order` -> `EpisodeState::spell_body_orders`) and `true` | a held unit stands and still attacks what is in range, and the port models no chase for a body, so the order changes no simulated number; the recorded id is what `fPt`'s own `BPt==OrderId("holdposition")` branch then reads back. |
| `GetUnitAcquireRange` under `Caps::acquire_range` (the one new native name, `CP26_NATIVES`) | the type's `w3u` `uacq`, else the base weapon row of its `w3u` parent (`unit::BASE_WEAPON_ROWS`, CASC 3.0.1.24371 `UnitWeapons.slk`) | the object-editor definition registered in Step43 ("the range at which a unit/building/hero will automatically look for targets"); a parent whose row carries no `acquire` (`ewsp`, every script dummy) is refused. |
| every other order to a body | still unmodelled | in particular `IssueTargetOrder(body,"attack",...)` (the alternative `fPt` branch) and the movement orders, which would need a per-body chase the port does not have. |
| `PauseUnit`/`BlzPauseUnitEx` of a body | still unmodelled - and now with a measured reason | the metamorphosis machines pause the body in one timer phase and unpause it in a later one (`:54450` `BlzPauseUnitEx(..,true)` / `:54481` `false`). A pause the port holds state for would freeze a lane row or an army unit for the rest of the episode whenever the *unpause* phase is itself unmodelled - so the state has to wait until the whole machine runs. |

`Caps::CP26` is `Caps::CP25` plus `body_order` and `acquire_range`; `LAYER_CAPS` selects it.

### The measurement (CI run 43710743676, probe `spell_cp26_report`)

* The 400-dispatch sample: **81** handlers never roll back, one more than checkpoint 25's 80
  (`h09V`); nothing dropped.
* The pair is closed for every handler that names it - `GetUnitCurrentOrder of a world body` and
  `GetUnitAcquireRange` no longer appear in the rollback census at all. What it bought the rest is
  *depth*, not a finish:

  | handler | function | line | CP25 | CP26 | next blocker |
  |---|---|---|---|---|---|
  | H08Y | `F0t` | :11068 | 0 | **360** | `dummy e03O carries abilities` |
  | h01X | `sGo` | :69523 | 0 | **336** | `timer:BlzPauseUnitEx of a world unit` |
  | H091 | `Lbt` | :19433 | 0 | **200** | `IssueImmediateOrder metamorphosis to a world unit` |
  | h08Q | `Lit` | :19645 | 0 | **200** | `timer:IssuePointOrderById dreadlordinferno` |
  | H0B2 | `UxF` | :30838 | 0 | **176** | metamorphosis, `GetUnitMoveSpeed` in a timer, a null location |
  | H0BL | `g6o` | :52419 | 0 | **160** | metamorphosis, `UnitAddAbility A14Z on a dummy` |
  | H09E | `Qat` | :25178 | 0 | **140** | `GetHeroStr with bonuses`, metamorphosis, `A0CH on a dummy` |

  (`F0t` and `Lbt` are the two direct reads; `sGo`, `UxF`, `g6o` and `Qat` are instanced-family
  handlers whose first read was the same one.)
* So the honest reading is the checkpoint-25 result one level deeper: **39 handlers named the pair,
  one is finished by it, and the rest are blocked by the metamorphosis cast**
  (`IssueImmediateOrder(body,"metamorphosis")`, 8 handlers, and 23 more by the pause/unpause of the
  same machine). That cast is a unit *replacement* - the unit's type, stats and therefore its handler
  change - and it is the next checkpoint's item, not a native.
* Episode pins did not move: no handler that newly dispatches in the sample fires in the story or lane
  path the suite walks, and `h09V` adds no lane tick timer or buff.

### Residuals recorded

* A body's order is the one the script wrote, or 0. The port does not model "the order stays `move`
  after the player's order completes": reads during a live army order are refused, and after it
  completes the answer is 0 again.
* `holdposition` on a body changes no episode number because the port has no chase to cancel; a held
  lane row would be a different claim and lane rows refuse every order (their walk is the lane model).
* The recorded order survives until the *player* issues an army order (`issue_army_order` clears it,
  the way a new order replaces a unit's current one) - but not until a script `stop`, which the port
  does not model on a body.
* `GetUnitAcquireRange` is the type's static value: the engine's aura/buff terms and any
  `SetUnitAcquireRange` (none in this script) are unmodelled.
* A script dummy's acquisition range stays unmodelled (`ewsp` carries no `acquire`), so the one path
  that calls `fPt` with a *dummy* as `VPt` (`:33144`) still rolls back there.

## Checkpoint 27 (2026-11-15): the metamorphosis cast

### The lever this batch was aimed at

Checkpoint 26 closed with the next item named: "That cast is a unit *replacement* - the unit's
type, stats and therefore its handler change - and it is the next checkpoint's item, not a native."
The 400-dispatch sample named it eight times: `IssueImmediateOrder metamorphosis` once (`Lbt`
:19433, `H091`) and `IssueImmediateOrderById metamorphosis` seven times (`Qat` `H09E`, `UxF`
`H0B2`, `g6o` `H0BL`, and the four `xPF` :76810 bodies `H0BD`/`H0BE`/`H0BZ`/`H0C0`).

### What the engine answers (`engine-external:metamorphosis-forms`)

* An `AEme` row names **two units**: `Eme1` its normal form and `Emeu` its alternate form
  (`Leginion/wc3-131-jass-hints-for-lua` `common.lua`: `ABILITY_SLF_NORMAL_FORM_UNIT_EME1` /
  `ABILITY_ILF_ALTERNATE_FORM_UNIT_EMEU`; Tasyen's `AbilityMetaData.slk` test table agrees). The
  row's `Eme2`/`Eme3`/`Eme4`/`Eme5` are the morph flags, altitude-adjustment duration, landing
  delay and the alternate form's hit-point bonus.
* The cast **swaps the unit's type**: from the normal form it becomes the alternate form, and from
  the alternate form it is the revert. The map's own pair table is symmetric (`Zco` :13080-:13106,
  `Co` :85544-:85550), so which side the engine calls the target does not reach the port: a cast
  goes to the side the caster is not, and a caster that is neither is unmodelled.
* `ahdu` (\"Duration - Hero\") is how long the other form lasts, and **0 means until the ability is
  used again**; `adur` (\"Duration - Normal\") is the **take-off hold** - how long the unit stands
  before the swap - not the morph's length (194259, 178232, 285589 quoting the Weird Ability Guide;
  37025/45306/192263 for the zero case; 213249 that the two are independent). Every one of the
  map's 15 rows sets `adur` to 0, i.e. instant.
* `amcs` is the cast's mana cost (`A15F` 130; the rest 0).
* The order returns false when it cannot be issued (common.j :19025-:19052: "true if basic
  requirements were met and the order was issued, false if order was not issued"), so a body
  without the ability - or short of the mana - answers false and nothing happens.

### What the map actually does (`war3map-recovered.j`)

* Ten cast sites, all `IssueImmediateOrder(u,"metamorphosis")` or the by-id form, and every one
  followed by `fPt` (:5224) restoring the previous order: :11084 (`F0t`), :19439 (`Lbt`), :25195
  (`Qat`), :30869 (`UxF`), :52436 (`g6o`), :76829 (`xPF`), plus :5288, :25371, :64678 and :70151 on
  bodies the sampled handlers do not own.
* The counters that drive them are the map's own: `F0t` adds 1 mana per attack and casts at
  `GetUnitState(lft,MANA) == 150`, `Lbt` the same, `g6o` casts at `>= 130` (its row's cost) and
  otherwise adds 1, and `xPF` casts when `GetUnitState(BcF,LIFE) >= 95`, writing life back to 1.
* Six of the eight sampled caster types are the `Eme1` (normal) side of their row and morph into
  their alternate form; `H0BE` and `H0C0` are the `Emeu` side and morph back. Both sides of a pair
  carry the row, which is exactly Remixer's rule ("the Alternate Form Unit must have the ability",
  Hive 351077) and why one symmetric swap covers both directions.

### What was implemented

| piece | answer | why it is not invention |
|---|---|---|
| `IssueImmediateOrder(body,"metamorphosis")` and `IssueImmediateOrderById(...,OrderId("metamorphosis"))` under `Caps::body_metamorphosis` | a body carrying an `AEme` row swaps to the other side of that row's pair; a body without one answers `false`; a caster whose type is neither side of its row, a row with a nonzero `adur`, or a non-hero caster is unmodelled | the order's own return is the cited engine behaviour, and every branch the port does not hold is refused instead of guessed. The by-id form now routes as its string counterpart (checkpoint 25 decoded the id; checkpoint 27 is the first order a body answers through it) |
| the duration | `until = now + ahdu@level`, or `None` (until used again) when `ahdu` is 0 | the cited duration rule; `adur` is read but only checked to be 0, because it is the take-off hold |
| the mana cost | `amcs` paid through the `SetUnitState` channel ([`Effect::Mana`]); a body short of it answers `false` | `g6o` (:52419) gates its cast on `GetUnitState(...MANA) >= 130`, which is the row's own cost, so the payment is what the script's counter is counting down |
| what a form brings | the form's own `uabi` at level 1, then the unit's own ability levels on top | a `CreateUnit` of a type starts with its `uabi` at level 1 (the dummy rule of checkpoint 17), and a hero keeps the abilities it already had |
| what the episode presents while the form is live | `EpisodeState::spell_morphs` per world key: the type id, and through `spell_morph_raw` the form's abilities, `utyp`/`utar` classes, pools, `umvs`, `uacq` and the on-attack handler the map's `tLt` lookup (:70779) answers | the type swap is the engine's, and every one of those reads is the map's own read of a body (`.w3u` fields already in the port); the script reads the type back itself (`xPF` :76821 `GetUnitTypeId(BcF)`) |
| `PauseUnit`/`BlzPauseUnitEx` of a body | still unmodelled | checked, not deferred: the pause and its unpause sit in different phases of one instance machine (`GX[as]==1` :6209 pauses, `GX[as]==4` :6238 unpauses, two `NdF`-scheduled phases apart) and a phase in between can roll back, which would leave the body frozen for the rest of the episode. 27 handlers stop on exactly that timer native. See `engine-external:metamorphosis-forms` |

### The measurement (probe runs 43715181023 / 43715266707, spell tests 43716341802)

* The 400-dispatch sample goes **81 -> 82**, `added=["H091"]`, `dropped=[]`.
* The census no longer names the metamorphosis order at all: the pair is closed for every handler
  that named it, and what is left is *depth*.

  | handler | function | line | CP26 | CP27 | next blocker |
  |---|---|---|---|---|---|
  | H091 | `Lbt` | :19433 | 200 | **400** | - (clean) |
  | H09E | `Qat` | :25178 | 140 | **280** | `GetHeroStr with bonuses`, `UnitAddAbility A0CH on a dummy` |
  | H0B2 | `UxF` | :30838 | 176 | **193** | `timer:GetUnitMoveSpeed` of a type with no `umvs`, `timer:location read of null` |
  | H0BL | `g6o` | :52419 | 160 | 160 | its cast branch now runs; it stops on `GetItemCharges` and `UnitAddAbility A14Z on a dummy` |
  | H0BD/H0BE/H0BZ/H0C0 | `xPF` | :76810 | 0 | 0 | the post-cast `TriggerExecute` machine: `timer:BlzPauseUnitEx of a world unit`, `UnitAddAbility A16L on a dummy` |

* So the honest reading is the checkpoint-26 result one step further: **eight handlers named the
  cast, one is finished by it, and the rest now stop on the machine that follows the cast** - a
  trigger chain (`LJ`/`mJ`) whose phases pause the body, hand it dummies and read its attributes.
* Episode pins did not move: no handler that newly dispatches fires in the story or lane path the
  suite walks, and the full `or-ordr-core` suite is green (613 passed, 0 failed, 39 ignored).

### Inside an episode

* The sample presents one fixed world for all 400 dispatches, so a morph it makes cannot be read
  back by the next dispatch; the cross-dispatch behaviour is pinned by its own tests instead: the
  layer test (`a_body_swaps_to_the_other_form_of_its_metamorphosis_row`) for the swap, the cost
  (`a_metamorphosis_cast_pays_the_rows_mana_cost`) and the refusals
  (`a_metamorphosis_cast_claims_nothing_it_cannot_read`), and the episode test
  (`a_morph_presents_its_form_to_the_spell_layer`) for what `spell_world` shows and when the form
  expires.
* No army body the episode fields carries an `AEme` row today - the shop/UV/wisp lists are the
  lowercase `h0xx` families, and all eight `AEme` handlers are uppercase hero bodies - so no episode
  number moves.

### Residuals recorded

* `RoundCombat`'s own damage and armour terms still read the purchased type: a morphed body's
  attack damage in the lane model does not follow its form. No port army type reaches an `AEme`
  handler, so no number moves today; if one ever does, those terms are the next thing to price.
* A form's mana and life pools are read from the form's `.w3u` row while the current value is the
  one the counter wrote: a form with a smaller maximum clamps the counter. The engine's carry-over
  of a pool across a morph is not cited.
* Ability levels across a morph: the port adds the form's `uabi` at level 1 and keeps the unit's
  own levels; whether the engine carries a hero's learned levels onto the new form is not cited.
  (`xPF` :76821 reads `A12A`'s level after the cast, and both `H0BD`/`H0BE` carry it, so the port's
  answer there does not depend on this.)
* A morph is instantaneous: no cast animation, no turn time, no cost to the order itself.
* The cast does not become the body's recorded order: an instant cast has finished by the time
  `fPt` reads it, which is what the recorded `holdposition` already says.
* `IssuePointOrderById` stays refused (checkpoint 25's shape), and the immediate form's other order
  strings stay unmodelled.
* The non-hero side of the duration rule is refused: `ahdu` is the morph's length only for a
  hero-type caster in both cited readings, so a non-hero caster rolls back.
## Checkpoint 28 (2026-11-15): the window a body stands in, and a tie that cannot reach a number

### The lever this batch was aimed at

Checkpoint 27 closed on depth rather than completions: 82 handlers of the 400-dispatch sample never
roll back, and the census's two largest *small* items were `MathRound of an exact half` (12 mentions,
checkpoint 18 had refused the tie for want of evidence) and `GetUnitPropWindow` (6 mentions, held
back at checkpoint 23 for want of the row that carries it). This batch takes both, plus the
correction the second one forced.

### 1. `GetUnitPropWindow` / `SetUnitPropWindow`: the map's own busy flag

**What the engine answers** (`engine-external:prop-window`). common.j :17073-:17079: "Returns a
unit's propulsion window angle in radians"; :17014-:17037 `SetUnitPropWindow(u, radians)`: "A
propulsion window of 0 makes the unit unable to move at all. A propulsion window of 180 will force
it to start moving as soon as the command is given ... setting a unit's prop window to 0 will
prevent it from attacking." :17098-:17108 is the odd one out - `GetUnitDefaultPropWindow` returns
the default **in degrees**, and jassdoc says so explicitly ("the odd case in the asymmetric prop
window API"). Blizzard.j :8380-:8390 `SetUnitPropWindowBJ(u, degrees)` clamps its argument to
[1, 359] and multiplies by `bj_DEGTORAD`; `GetUnitPropWindowBJ` :8396 multiplies back by
`bj_RADTODEG`. The pair is therefore radians at the native and degrees at the BJ wrapper.

**The correction.** Checkpoints 22 and 23 read the `war3map.w3u` field `ucpt` as the prop window and
stopped there because "0.225 is not degrees". `ucpt` is not the window at all: it is the unit's
**cast point**, the animation delay before a spell leaves (`ucbs`, "cast backswing", sits beside it
in the same rows). This map's `ucpt` values are 0.0, 0.1, 0.125, 0.2 and 0.225 s - timings, and
`h0F5`, a casting dummy that never turns or moves, carries `ucpt` 0.0 while `h013` carries 0.225.
The window's field is **`uprw`**, which 93 of this map's types override: 65° for 89 of them, 180°
for 3 and 1° for 1. `UnitMetaData.slk` (same mirror, `tools/widgetizer/Input/UnitMetaData.slk`)
settles both ids: the row `ID=uprw` carries `slk=UnitData`, `field=propWin` - the very column
`UnitData.slk` holds the window in - while `ID=ucpt` carries `slk=UnitWeapons`, a weapon/cast
timing, as does `ucbs`. A type that overrides nothing stands in its parent's
`propWin`, the `UnitData.slk` column (`crate::unit::BASE_PROP_WINDOW_ROWS`, public mirror
`theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/UnitData.slk`, the repository
`BASE_WEAPON_ROWS` already cross-checks `UnitWeapons.slk` against): 60° for 731 of the table's 836
rows, 61° for the 76 `u`-prefixed undead ones, and all 16 of this map's parents are 60° except
`ushd` at 61°. Both sources are degrees, so `MapData::spell_prop_window` converts once and answers
radians - the native's unit.

**What the map does with it.** All 8 reads are the same guard, `GetUnitPropWindow(u)*bj_RADTODEG !=
64.` (`:7749`, `:17235`, `:27600`, `:31079`, `:32920`, `:74553`, `:77516`, `:77572`), three of them
on the body being attacked (`GetTriggerUnit()`: a lane row or the stage); and all 8 writes are
`SetUnitPropWindowBJ(u,64.)` on the next line of the taken branch. So the map keeps a per-unit busy
flag in the engine's own field: a fresh body answers 60° (not 64), the script sets 64° while its
animation machine runs, and the next attack's guard reads 64 and takes the other branch.

| piece | answer | why it is not invention |
|---|---|---|
| `GetUnitPropWindow` of a world body (`Caps::prop_window`) | the value a write in this dispatch set, else the body's own: `uprw`, or the parent's `propWin`, in radians | the cited native; the data is the map's own row plus the engine's base row |
| `SetUnitPropWindow` of a world body | recorded as the body's window and reported as [`Effect::PropWindow`]; the episode keeps it per body key so a later dispatch reads it | the engine keeps the value on the unit, and the map's own guard is what reads it back |
| a script dummy | still refused, both natives | a dummy has no movement gate in the port and the script reads no dummy's window (all 8 reads are `GetTriggerUnit()`) |
| the movement gate itself | not modelled | a 0° window stops a unit attacking *in the engine*; the port's lane damage is not per-attack, so a body's attack contribution does not read the window. Residual, recorded below |

### 2. `MathRound` of an exact half

Checkpoint 18 left the tie unmodelled because no registered source states the engine's rule, and
that is still true. What changed is what the value can reach. The script has exactly six `MathRound`
sites (`:16100`, `:16137`, `:32443`, `:35799`, `:53855`, `:74159`), and every one is the same
shape: `set X=MathRound(K*I2R($ff)*.01)`, then `if X<0 ... elseif X>$ff ...` clamp, then `X` as the
**alpha** argument of `SetUnitVertexColor`. Nothing reads a vertex colour back, the port models
`SetUnitVertexColor` as a presentation no-op, and no other value flows from those locals. So neither
reading of the tie can move a simulated number, which is the argument checkpoint 18 already used to
answer `GetSoundFileDuration` with 0. The tie rounds away from zero (the `R2I(r + 0.5)` /
`R2I(r - 0.5)` idiom the community's `Round` libraries use), and
`tests::the_math_round_sites_feed_only_the_vertex_colour` pins all six sites - a seventh, or one
whose value reaches a damage number, would make the answer a different claim. The change is in the
VM (`jass_vm.rs`), so no `Caps` field switches it: the checkpoint-27 column of the same measurement
already contains it.

### The measurement (probe run 43719471847, spell tests 43719745138)

* The 400-dispatch sample goes **82 -> 84**, `added=["H05N","H0A5"]`, `dropped=[]`. Both are the
  same `lWF` :58764 body, whose only rollback was `MathRound of an exact half` inside a timer.
* Two blockers leave the census without finishing a handler - the same *depth* shape checkpoints 25
  and 26 recorded:

  | handler | function | line | CP27 | CP28 | next blocker |
  |---|---|---|---|---|---|
  | H090 | `xpF` | :77495 | 0 | **270** | `UnitAddAbility A0SK on a dummy`, `timer:UnitAddAbility A04R on a world unit` |
  | h02U | `wAF` | :74534 | 0 | **310** | `timer:UnitAddAbility A04R on a world unit` |
  | h03L | `JWF` | :17210 | 0 | **360** | `dummy e03O carries abilities` |
  | h0CI | `SVo` | :27581 | 0 | **284** | `UnitAddAbility A0H9 on a dummy`, `timer:dummy e0L3 carries abilities` |
  | h040 | `oJt` | :62793 | 324 | **394** | `timer:GetUnitDefaultAcquireRange` (6) |
  | h058 / h07Z | `nXo` | :61752 | 168 | **200** | `timer:BlzPauseUnitEx of a world unit` |
  | h0A2 | `X3o` | :32699 | 54 | **368** | `timer:BlzPauseUnitEx of a world unit` (32) |
  | h032 / h09Y | `XFo` / `BsF` | :32874 / :7349 | 360 | 360 | `timer:dummy e04T carries abilities` - a base they never reached before |
  | h09W | `Ogo` | :23368 | 372 | 372 | `timer:UnitAddAbility A17P on a dummy` and two more |
  | h0A6 | `tmF` | :71034 | 200 | 200 | `timer:dummy e01J carries abilities` |
  | h03B / h084 | `CBt` / `xsF` | :7739 / :77555 | 0 | 0 | `timer:BlzPauseUnitEx` + a dummy base, i.e. earlier in the same handler |

* The census's `timer:BlzPauseUnitEx of a world unit` rises 27 -> 28 (H090/h03B/h084/h058/h07Z/h0A2
  reach it further in), and `GetUnitDefaultAcquireRange` appears for the first time (h040) - the next
  two small items, named rather than guessed.
* Episode pins moved, and honestly: `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick`
  gains `H05N` and `H0A5` in both of its lists, because the two handlers the tie finishes are lane
  handlers (`lWF` :58764) that dispatch on the counted lane, start their own timers and land an
  unnamed `Awfb` stun on the row - a buff the port already models, now reached by two more bodies.
  No other pin moved (story/lane numbers and goldens unchanged), and the full `or-ordr-core` suite
  is green (324 passed, 0 failed, 9 ignored; corrected at checkpoint 29 from this note's 323, which
  was read off the spell-only run).

### Inside an episode

* `Effect::PropWindow` is applied per body key (`EpisodeState::spell_prop_windows`), and
  `spell_world` presents `spell_prop_now` - the write if there is one, else the type's window, with
  a live morph's form type deciding the base. `episode::tests::a_prop_window_write_survives_into_the_next_attack`
  pins that the *next* attack's world shows the value, and that another body does not.
* The layer test `a_bodys_prop_window_is_read_and_the_scripts_write_lands_on_it` pins both data
  paths in one world: the lane row is `mv[1]` = `o00I`, which carries its own `uprw` 65°, and the
  stage is `n000`, whose parent `nfgo` gives the 60° base row. It also pins the write (64° comes
  back as 64°) and the refusal under `Caps::CP27`;
  `the_prop_window_is_the_types_uprw_or_its_parents_propwin` pins the data itself: `h013` -> `hrif`
  60°, `o032`'s own `uprw` 65°, `ushd` 61° at the table, and `ucpt` read as the cast point it is.

### Residuals recorded

* The window's own effect is not modelled: a 0° window prevents a unit from attacking in the
  engine, and the port's lane damage is not a per-attack model, so a body the script freezes still
  contributes to the lane. The value is a script-owned number the port answers, not a gate it
  applies.
* `SetUnitPropWindow` on a script dummy is refused (nothing in this script writes one, and a dummy
  has no movement gate to apply it to), as is `GetUnitPropWindow` of one.
* A body's window is per body *instance*: the stage key is per stage body (`stage_body_key`), so a
  new stage starts at its type's window, and a morph reads its form's `uprw`/`propWin`.
* `GetUnitDefaultPropWindow` is still unmodelled; the port could answer it from the same table in
  degrees, but nothing in this script reads it.
* `MathRound`'s tie rule is still not evidenced for the engine. The answer is safe only by the
  site argument above; a handler that rounds a tie into a number would have to be refused, and none
  exists in this script.
* A tie is answered for every configuration, including the pinned one, because the change is in the
  VM rather than behind a `Caps` field (the same shape as checkpoint 23's trigger object).

## Checkpoint 29 (2026-11-15): the default values, three level-carrying rows, and a body's pause

### The lever this batch was aimed at

Checkpoint 28 closed with the census's next items named: `GetUnitDefaultAcquireRange` (first
appearing, `h040` at 394 of 400), `BlzPauseUnitEx of a world unit` (28 mentions, the largest single
item) and, held back since checkpoint 23, the `UnitAddAbility`/`SetUnitAbilityLevel` rows
`A04P`/`A04R`/`A11S` on a world body (13 mentions of the write itself). This batch takes all three
and reports what each one moved.

### 1. The default-value pair: `GetUnitDefaultAcquireRange`, `GetUnitDefaultPropWindow`

**What the engine answers** (`engine-external:get-unit-default`). `common.j` :17090
`GetUnitDefaultAcquireRange` carries no doc comment at all; the family's own documentation settles
what "default" means on its sibling, :17098-:17108 `GetUnitDefaultPropWindow` ("Returns a unit's
**default** propulsion window angle in degrees", with the note that a reset is
`SetUnitPropWindow(u, GetUnitDefaultPropWindow(u) * bj_DEGTORAD)`), and :18444 makes the same claim
for speed by construction (`constant native GetUnitDefaultMoveSpeed`). Hive thread 197142 stores
`GetUnitDefaultAcquireRange`, the move speed, the turn speed and the fly height in one `run` method
as "constant unit data", beside the mutable `range` operator that calls `SetUnitAcquireRange`. So
the default is the **unit type's** value, unaffected by the setter - and this map's script holds no
`SetUnitAcquireRange` call at all, so for every body here the current and the default range are the
same number. The port says that rather than inventing a difference: both reads answer
[`WorldUnit::acquire_range`] (the type's own `uacq`, else its base weapon row).

**What the map does with it.** Two reads, and both turn the number into an index:
`:36777` `set TJt=GetUnitDefaultAcquireRange(GJt)` / `set XJt=R2I(TJt)-2` and `:74648`
`set vJt=GetUnitDefaultAcquireRange(AJt)` / `set OJt=R2I(vJt)-Mto(3,5)`, on a group member, feeding
`iJt`'s spawn-row choice. The value is therefore load-bearing, not a presentation read.

**The second native.** `GetUnitDefaultPropWindow` (:17109) is that same row in **degrees** - the odd
unit of the prop-window API that checkpoint 28 recorded. Nothing in this script reads it; it is
answered from the row the checkpoint-28 pair already resolves (the type's `uprw`, else the parent's
`propWin`, held in [`WorldUnit::prop_window_default`]) so the family is not left half-modelled.

### 2. Three level-carrying rows on a world body: `A04P`, `A04R`, `A11S`

Checkpoint 23 refused these with "admitting them means modelling armour and attack-speed terms on a
body, which is a bigger claim than this batch can pin", and checkpoint 25 added the reason `A11S`'s
own data does not answer: `AId1` with eleven levels written only at level 1. This batch separates
what the script does with each row from what the engine's row does, and takes the part the port can
carry without inventing a term (`engine-external:ability-level-rows`).

| row | `war3map.w3a` | script role | what the port claims |
|---|---|---|---|
| `A04P` | base `AId1` (`DefenseBonus (+1)`, `AIde`), `alev` 41, `Idef` written at every level `0..-40` | `lXt` :58798 and `Fgt` :12605 add it and stack `+10`; `Fgt` branches on `GetUnitAbilityLevel(HXt,$41303450)-1==40` | the level only (the branch, and the reads that follow) |
| `A04R` | base `AIsr` (`Runed Bracers`), `alev` 26, `isr2` `0..-0.25` | `oUt` :8094-:8100 adds at level 1 and stacks; :10151 reads `1+.01*(level-1)` as a max-life multiplier | the level only |
| `A11S` | base `AId1`, `alev` 46, `Idef` written **only** at level 1 (`0`) | `qEt` :13056 adds when absent and stacks `+dEt`; every damage site multiplies by `.79+.01*level` | the level, and the row's own damage-taken scale (the port already reads it) |

So a write is answered as the **level** it is: `UnitAddAbility` lands level 1 once (false when the
body already has the row), `SetUnitAbilityLevel` clamps to the row's `alev` from the same `w3a` the
map ships, and the level is kept per body key (`EpisodeState::spell_ability_levels`) so the next
dispatch's world presents it - which is where these handlers' own arithmetic reads it. `A04M`'s and
`A11S`'s writes also land on the lane row the port's damage model reads (`row.a04m`, `row.a11s`).

What is **not** applied, and why:

* `A04P`'s `Idef` ladder: a second armour term means claiming that two `DefenseBonus` abilities sum
  on a body, a stacking rule this repository has not registered, so the row's own effect stays a
  residual (the level is answered; the ladder is not applied).
* `A04R`'s `isr2` ladder: the port has no magic-damage reduction term at all (its damage model is
  the `war3mapMisc` attack x defence table plus armour for `DAMAGE_TYPE_NORMAL`).
* `A11S`'s `Idef` at levels 2..46: the map writes only level 1, so what the base row leaves above it
  is checkpoint 25's open question and stays one.

### 3. A body's `PauseUnit` / `BlzPauseUnitEx`

The 28 mentions are the map's GX phase machines: a handler pauses the body a spell's animation
machine owns (`:6209`, `:7221`, `:7900`, `:8941`, `:9770`, ... - the list is one pair per phase
machine) and unpauses it at phase 4 (`:6238`, `:7289`, `:7924`, `:9003`, `:9797`, ...), with
`PauseUnit(...,false)`/`true` forms at `:6064`, `:8028`/`:8083`, `:21685`/`:21687`. `common.j`
:17879-:17884 says what a paused unit is: buffs/effects suspended, orders stored and fired on
unpause, no powerups accepted; :28725 adds that `BlzPauseUnitEx` "does not update `IsUnitPaused`".

The brief asked whether a structure exists in which a mid-phase rollback cannot leave a body
permanently frozen, and to hold the item if it takes invention. It exists here, and it is the empty
one: **the port stores nothing.** A world body has no activity gate for a pause to switch off - the
lane damage is not per-attack, the same residual checkpoint 28 recorded for the movement gate - so
the call is accepted and changes no number the port holds, and there is no state a rolled-back
dispatch could strand. That is also why nothing is answered afterwards: the script's only two
`IsUnitPaused` reads (`:27133`, `:27142`) sit inside the group-enum action `S1o`, and no handler in
the 400-dispatch sample reaches one - the census never names `IsUnitPaused` - so there is no value to
answer; the native itself stays unmodelled, so a path that did read a body's pause state rolls back
rather than being told a guess. `ShowUnit` of a body stays refused for the reason
checkpoint 23 gave - hiding one takes a simulated body out of the world - which is what `h040` and
`h088` now stop on.

### The measurement (probe run 43723296024, CI run 43723752670)

* The 400-dispatch sample goes **84 -> 92**, `added=["h012","h058","h06T","h07J","h07L","h07Z","h08G","h0BF"]`,
  `dropped=[]`:
  * a body's pause: `h012` (`fxF` :52200), `h058` and `h07Z` (one `nXo` :61752 body);
  * `A04R`: `h06T` (`Sbo` :27716), `h07L` (`eet` :50729);
  * `A11S`: `h07J` (`Bet` :7142, a timer), `h08G` (`Zoo` :34728), and `h0BF` (`dMo` :38911), which
    was 0 of 400 before - every one of its dispatches stopped at the write.
* The census no longer names any of the three items. Two of the batch's four natives moved a
  handler's *stop* rather than finishing it, which is the depth shape earlier checkpoints recorded:

  | handler | function | line | CP28 | CP29 | what it stops on now |
  |---|---|---|---|---|---|
  | `h040` | `oJt` | :62793 | 394 | 394 | `timer:ShowUnit of a world unit` (6) - the default range answered, the stop moved one native later |
  | `h088` | `nUF` | :61730 | 200 | 200 | `timer:ShowUnit of a world unit` (200) - same |
  | `H0BX` | `lXt` | :58798 | 0 | **154** | `UnitAddAbility A0V2 on a world unit`, `target's targeted-as is unknown` |
  | `H0BY` | `Fgt` | :12605 | 0 | **132** | `UnitAddAbility A0V3 on a world unit`, `target's targeted-as is unknown` |
  | `h048` / `h08F` | `abo` | :35750 | 0 | **200** | `timer:dummy e068 carries abilities` |
  | `H090` | `xpF` | :77495 | 270 | **306** | `timer:UnitAddAbility A0A1 on a world unit` |
  | `h02U` | `wAF` | :74534 | 310 | **346** | `timer:UnitAddAbility A0A1 on a world unit` |
  | `h067` | `vUF` | :73878 | 158 | **223** | `UnitAddAbility A04Q on a world unit` and a dummy base |

* The sample's `A04M` clamp now comes from the row's `alev` (76) through
  [`crate::spell::SpellLayer::body_ability_levels`] instead of the test helper's literal 41, so the
  sample and the episode clamp alike. The checkpoint-28 column of the same probe run still measures
  84, so that change moved nothing.
* One pin moved, honestly: `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick`
  gains `h012`, `h058`, `h07J`, `h07Z`, `h0BF` in its timer list (the handlers the pause and the
  `A11S` write finish that dispatch on the counted lane). No story or lane number moved, and the
  full `or-ordr-core` suite is green (328 passed, 0 failed, 10 ignored: checkpoint 28's 324 plus
  this checkpoint's three layer tests and one episode test, and one more ignored report).

### Inside an episode

* `Effect::Level` now carries the body key, so the episode keeps the level per body
  (`EpisodeState::spell_ability_levels`) and `spell_world` merges it into every presentation of that
  body; `episode::tests::an_ability_level_write_survives_into_the_next_attack` pins that the *next*
  attack's world shows the new `A11S` and `A04P` levels while an unnamed row keeps its own stamp.
* A lane row's `A11S` write lands on `LaneRow::a11s`, the field `damage_scale` (`0.79+0.01*level`)
  already reads for the damage that row takes; a row's `A04M` write still lands on `row.a04m`.

### Residuals recorded

* `A04P`'s armour ladder and `A04R`'s `isr2` ladder are not applied to any number; the writes' levels
  are answered and read back, nothing more.
* `A11S`'s `Idef` above level 1 is still not established, so nothing reads it as armour.
* `IsUnitPaused` is unmodelled for every unit, and no body's pause state is stored. A path that read
  one would roll back rather than be answered; the sample reaches none (the two script sites are
  inside `S1o`'s group-enum action).
* `ShowUnit` of a world body stays refused; that is `h040`'s and `h088`'s remaining stop, and 3
  more mentions in the census (`timer:ShowUnit of a world unit`).
* The static literal rule still lists a non-`A04M` ability write as a violation, so `ported()` -
  the pinned static notion - does not move; the dispatchable set is the measurement, as at every
  checkpoint since 22.
* `GetUnitDefaultAcquireRange` and `GetUnitDefaultPropWindow` of a **script dummy** stay unmodelled
  (a dummy's type is `ewsp`, weaponless, and nothing reads one).

## Checkpoint 30 (2026-11-15): the hero base's targeted-as, the level natives, and the inferno point cast

### The levers this batch was aimed at

Checkpoint 29 closed with three items named: `target's targeted-as is unknown` (`H0BX`, `H0BY`),
`UnitAddAbility A0V2/A0V3/A0A1 on a world unit` (`H0BX`, `H0BY`, `H090`, `h02U`) and the
`dummy ... carries abilities` cluster, whose census entry names 78 dummy types. This batch takes the
first two, finds the third's dominant shape (`AUin`, 34 of the 78), and reports what each moved.

### 1. `targets allowed` completed: the `Hvwd` hero base

`UnitAddAbility`'s categorised targets-allowed check reads the **target's** targ words, and
checkpoints 17-29 resolved a target's parent word from an inline list that named eleven `ground`
parents and left out `Hvwd` - this map's hero base and the parent of every `H###` body. So a hero
body could not be the target of *any* cast: `lXt` (`:58885`) and `Fgt` (`:12703`)
`IssueTargetOrder(dummy,"frostarmor",<attacker>)` answered `target's targeted-as is unknown` and both
handlers stopped there.

The list is now the CASC `UnitData.slk` column itself: [`crate::unit::BASE_TARGETED_AS_ROWS`], all 16
parents, `ground` for twelve and `structure` for the four buildings, from the same installed dump
(`scratch/unitdata.slk`) whose `propWin` column checkpoint 28 reads - the two columns agree with the
public mirror `theQuazz/wc3-devkit@d1d0ba87` row for row. `spell_classes` still prefers a type's own
`utar` (`h088` names `air,ground` itself), so nothing else moves.

### 2. Four script-owned ability rows on a body, and the two level natives

The `A0V2`/`A0V3` pair is the two-form `H0BX`/`H0BY` boss's `Abrf` (Bear Form) row per side - its
`Eme1`/`Emeu` name the other form - but the script never casts it: each site is
`UnitAddAbility(u,row)` on one line and `UnitRemoveAbility(u,row)` on the next (`:58822-:58823`,
`:12620-:12621`), and the map holds no `bearform` order at all. Both bodies' own `uabi` name neither
row, so the pair leaves the ability set exactly as it was.

| row | `war3map.w3a` | script role | what the port claims |
|---|---|---|---|
| `A0V2` / `A0V3` | `Abrf`, `Eme1`/`Emeu` the two forms, `alev` 1 | add then remove, in one breath | the two levels (1, then 0) - no transform |
| `A0V8` | `Aimp`, `alev` 2 | `IncUnitAbilityLevel` at `:13908`; five reads test `==2` | the level, starting at the 1 the type's own `uabi` gives it |
| `A0V9` | `Aimp`, `alev` 3 | `SetUnitAbilityLevel` to 1/2/3, never read | the clamped level |
| `A0A1` | `Absk`, 300 s buff `B06J` | a one-shot marker (`:58497-:58498`, `:64824`) | the level only; the buff's own numbers are a residual |

`UnitRemoveAbility` (common.j :18739) and `IncUnitAbilityLevel` (:17785) are the batch's two new
native names. Both are exact where the port holds the level: a body's rows live per body key
(`Effect::Level`), a dummy's in the VM unit. A removal of a row the episode's damage model reads
([`crate::spell::DAMAGE_MODEL_ROWS`]: `A04M`, `A11S`, `A04Q`, `A901`, `A902`, `A904`) would have to
unwind that model, so it stays unmodelled instead of being reported as a level 0 the port does not
apply. `IncUnitAbilityLevel` clamps to the row's `alev`, does not raise an absent row, and does not
model common.j's documented `maxlevel+1` bug (`:17774`) - the map's one site raises a `alev` 2 row
from 1 to 2.

**The `A0V8` read needs the body's own `uabi`.** `GetUnitAbilityLevel(attacker,$41305638)==2` is the
branch `Fgt`/`lXt` take their 2.5x and 3x damage multipliers through, and the engine starts that row at
level 1 because the type's `uabi` lists it. The port presented no `uabi` level for an army body until
now, so the read answered 0 and the increment would have reached 1 instead of 2 - a wrong branch in a
handler this batch *finishes*. `spell_world` now starts an army body's abilities at its type's own
`uabi` at level 1 (the rule checkpoint 27 already applied to a morph form's `uabi`). This is also
what the sample harness has always done (`sample_world` presents `text(attacker,"uabi")` at level 1),
so the change makes the episode match the pin that measures it.

### 3. The dummy cluster's dominant shape: the `AUin` point cast

78 dummy types are refused for a kit ability the port does not model, and **34 of them carry a single
`AUin` row**. `AUin` is the TFT Dreadlord's Inferno: a point-target blast whose field meanings are
`DataA` damage, `DataB` the summon's timed life, `DataC` the impact delay, `Dur`/`HeroDur` the
**stun** (`engine-external:inferno`, OpenWarcraft3's ability note, in the role the Warsmash sources
this repository already cites play). Every one of the map's **96** `AUin` rows sets damage 0, delay 0,
a 0.01 s summon of `h0C5` and a 0.2-3.5 s stun in an `aare` of 405-1100, so the cast's only effect is
the stun - which the port already models ([`BuffKind::Stun`], the buff `Awfb` lands).

The port now answers `IssuePointOrder(dummy,"dreadlordinferno",x,y)` (and its by-id form, which the
map actually uses at all 96 sites: `IssuePointOrderById(d,OrderId("dreadlordinferno"),x,y)`) with: the
stun on every **enemy** body inside the row's `aare` through the same `targets_allow` check a
unit-target cast runs, for `adur` or `ahdu` on a hero; and the row's `UnitID` summon as an inert
dummy with its timed life. A row with nonzero impact damage, a nonzero delay, or a summon type that is
not inert stays unmodelled - the port has no spell-damage typing to attach to an ability's own blast,
and a weapon-carrying summon would be a world body it cannot place. The row's `abuf` (`BPSE`) is *not*
claimed as the stun buff: the engine's stun is the shared `Bstu`, so the landing is the unnamed id 0.

### 4. A dummy's facing write

`SetUnitFacing`/`SetUnitFacingTimed` of a **script dummy** now lands the facing the same dummy's
`GetUnitFacing` answers (4 census mentions, and the timer `H0BK`'s machine reaches at 600 ticks but
not inside the sample's 30 s window). A world body keeps refusing it, the checkpoint-23 fly-height
split: a body's facing is the episode's geometry. The `duration` argument is a turn interpolation the
port does not animate.

### The measurement (probe runs 43728761165 and 43730492143, full crate run 43731982128)

* The 400-dispatch sample goes **92 -> 146** (checkpoint 29's number to checkpoint 30's), `added` =
  the 41 named in [`SAMPLED_CLEAN`]'s note, `dropped=[]`. `H0BX` and `H0BY` - the batch's item 1 - are
  among them, as are `h048`/`h08F` (the `e068`-cluster) and the four `xPF` bodies. Lever 4 then adds
  `h087` and `h0B7`, for **148**.
* The **checkpoint-29 column of the same run reads 105, not 92**: the ability tables (`casts`,
  `dummy_kits`, the presented `uabi`) are not behind a [`Caps`] field - the shape checkpoint 17's four
  bases also had - so the 34 `AUin`-only dummy types open under *every* configuration, and 13
  handlers (`H08Y`, `H09G`, `H09H`, `h01Q`, `h032`, `h046`, `h04E`, `h08Q`, `h09Y`, `h0A0`, `h0A3`,
  `h0CD`, `h0CK`) leave the census because of the table alone. Only the two native answers and the
  point-cast path are gated by [`Caps::CP30`].
* The census loses every `AUin` entry and the two `target's targeted-as is unknown` mentions. What it
  names next is the same depth shape earlier checkpoints recorded: `UnitAddAbility A0SK on a dummy`
  (the `AOae` rows) is now the largest single dummy-base entry, `timer:UnitAddAbility A0L2 on a dummy`
  likewise, `IssueImmediateOrder berserk to a world unit` appears for the first time (**not**
  modelled - a body's Berserk needs an attack-speed term the port does not apply), and `ShowUnit of a
  world unit` stays where checkpoint 29 left it (3 mentions).
* Three pins moved, all honestly:
  * `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick` - `H0BK` reached
    `timer:SetUnitFacingTimed` in the episode's 600-tick run, which is why lever 4 exists; it is clean
    again. The test's "a dispatched handler never rolls back" invariant was **narrowed to a pinned
    set**: a 400-dispatch sample cannot promise what a 600-tick episode reaches, and exactly one
    handler now goes further than the sample - `h0A1` (`Wmt` :32380), which writes `A04Q` on a body
    that is not the stage (the stage's damage-taken row; on another body it is only a marker level,
    and the port refuses it there) and gives a dummy an `A141` base the port does not model. Both are
    pinned with their counts, so a new one cannot appear unnoticed, and the `with_timers` (78) and
    `with_buffs` (55) lists were re-measured.
  * `scenarios::a0ii::a0vq_adds_its_25000_attack_and_a0iw_adds_25_percent_attack_speed` - its
    A0IW half counted a whole round's `combat_log` entries, and since `h05C`'s own handler now runs
    (`xQo` :76893, `UnitDamagePointLoc` 250000 in 650 plus the delayed `IHo`) that log carries the
    handler's spell damage too, so the count no longer isolates the attack clock (35 vs 35 with the
    bonus still applied). It reads the cooldown one attack spends instead, one round-advance in, the
    way `episode::tests::one_piece_attack_speed_aura_shortens_the_attack_interval` does: the ratio is
    the row's `1 + Isx1 = 1.25`.
* Full `or-ordr-core` suite green after the two: **332 passed, 0 failed, 11 ignored** (checkpoint
  29's 328 plus this checkpoint's four new tests - the targeted-as table, the bear-form pair with the
  `A0V8` read, the inferno cast, and
  `episode::tests::an_a0iw_carrier_spends_a_quarter_shorter_cooldown`, which took over the A0IW
  claim the scenario test could no longer make - and one more ignored report); full crate run
  43731982128.

### Inside an episode

* `Effect::Level` with `level` 0 is a removal: the episode stores the 0 per body key, so a later
  `GetUnitAbilityLevel` answers 0 without touching the lane-row fields (a removal of `A04M`/`A11S`
  never reaches the episode - it is refused at the native).
* An army body now presents its type's own `uabi` at level 1, so a handler's
  `GetUnitAbilityLevel(attacker,<own row>)` starts where the engine starts it.
* A landed inferno stun is an ordinary `Effect::Buff` with id 0, so a lane row it hits stops walking
  for `adur` seconds exactly as an `Awfb` stun does, and `UnitRemoveBuffs(negative)` lifts it.

### Residuals recorded

* `A0V2`/`A0V3`'s own `Abrf` transform is not modelled as a transform: the script adds and removes the
  row without ever casting it, so the port claims only the levels. A future batch that finds a
  `bearform` order would have to model the pair as morphs.
* `A0A1`'s `Absk` buff (300 s, `bsk3` 0.10) is not applied to any number; only its level is answered.
* The inferno's impact damage and delay are refused, not approximated; no map row needs them (all 96
  are 0), so the refusal is a guard rather than a live path.
* The stun's buff id is 0 (the engine's shared `Bstu`), so a script read of the row's `abuf` `BPSE`
  would not see the stun.
* `SetUnitFacing` of a **world body** stays refused, so a handler that turns the body it attacks
  (`:14732`) still rolls back there.
* The static literal rule still lists a non-`A04M` ability write as a violation, so `ported()` - the
  pinned static notion - does not move; the dispatchable set is the measurement, as at every
  checkpoint since 22.
* `ShowUnit` of a world body stays refused (checkpoint 29's reason: hiding one takes a simulated body
  out of the world), which is what `h040` and `h088` still stop on.

## Checkpoint 31 (2026-11-16): a body's berserk, a dummy's aura, and the stop order

### The levers this batch was aimed at

Checkpoint 30 closed with the census naming `UnitAddAbility A0SK on a dummy` (the `AOae` family's
largest single row), `timer:UnitAddAbility A0L2 on a dummy`, `IssueImmediateOrder berserk to a world
unit` - appearing for the first time, and **not** modelled: "a body's Berserk needs an attack-speed
term the port does not apply" - and `ShowUnit of a world unit` (3). This batch takes the first and
the second, finds what the `AOae` family actually *is* (an area, not a marker), adds the `stop` order
the same census had been carrying since checkpoint 16, and reports what each moved.

### 1. A world body's `berserk` cast (`Absk`)

**What the engine's row holds.** `Absk` is the engine's Berserk. Its three data fields are named by
the vendored 1.31 JASS hints this repository already cites for `AEme` (`common.lua`, fetched
2026-11-16), verbatim:

```text
ABILITY_RLF_MOVEMENT_SPEED_INCREASE_BSK1 = ConvertAbilityRealLevelField('bsk1')
ABILITY_RLF_ATTACK_SPEED_INCREASE_BSK2 = ConvertAbilityRealLevelField('bsk2')
ABILITY_RLF_DAMAGE_TAKEN_INCREASE = ConvertAbilityRealLevelField('bsk3')
```

and the base row they fill is the stock Berserk: `AbilityData.slk` `Absk` `DataA1` 0.2, `DataB1` 0.5,
`DataC1` 0.5, `Dur1`/`HeroDur1` 12, `BuffID1` `Bbsk` (the public mirror this repository cites for
`Aegr`, `theQuazz/wc3-devkit@d1d0ba87`, fetched 2026-11-16; the row is kept at
`scratch/cp31/AbilityData.slk`). `DataC1` is the field this repository already holds as
`A11Z_DAMAGE_TAKEN` (0.5), so the mapping `bsk3` = damage taken is the same claim checkpoint 14-D
made, now with the field's own name beside it.

**What the map does.** `:58497-:58499` and `:64824-:64830` are the same two statements:

```text
call UnitAddAbility(u,$41304131)            ; A0A1, an Absk row
call IssueImmediateOrder(u,"berserk")
```

guarded by `GetUnitAbilityLevel(u,A11R)<1 and GetUnitAbilityLevel(u,A0A1)<1`. `N3o` (:21011) is the
A11Y phase machine's own berserk, which `env` already models as the `A11Z`/`B07S` mark. The map's
`Absk` rows and their numbers (`war3map.w3a`, base fallbacks from the slk row above):

| row | bsk1 move | bsk2 attack | bsk3 damage taken | `adur`/`ahdu` | `abuf` | script role |
|---|---|---|---|---|---|---|
| `A0A1` | 0 | 0 | **0.1** | 300 | `B06J` | the enrage `:58498` |
| `A11Z` | 0 | 0 | *(base 0.5)* | 300 | `B07S` | the A11Y mark (`N3o` :21011) |
| `A08R` | 0 | 0 | *(base 0.5)* | 300 | `B013` | the spawned wave body `:52287` |
| `A1BD` | 0 | 0 | 0 | 0.01 | none | a marker on `h0CJ` |
| `A11R` | 0 | **0.25** | 0 | 300 | `B04W` | the guard's row, never ordered |

**What the port claims.** `IssueImmediateOrder(body,"berserk")` answers the body's **own** `Absk`
row (the `metamorphosis` rule: an order for an ability the unit does not carry returns false), and
the cast lands the row's buff on the body for `adur` (`ahdu` on a hero) as
[`BuffKind::Berserk`] with the row's `bsk3`. `EpisodeState::spell_damage_increase` then multiplies
every hit the body takes (`1 + bsk3`) wherever the port lands damage on it: a lane row's share of
the tick (`spell_apply`) and the stage's `damage_story_at` input. A row with a **movement or
attack-speed delta** is refused rather than half-applied (the port has no term for either on this
path, and every row that can be cast here writes 0 for both), as is a row with no `abuf` (the
episode keys a body's buffs by id, and an unnamed berserk would collide with the unnamed stun a
`dreadlordinferno` lands as id 0).

The buff is **negative** for `UnitRemoveBuffs`: `N3o` (:21005) strips the body's negative buffs and
then re-orders `berserk` on it, which is only coherent if the engine classifies the buff as harm.
That also makes `:58496`'s `UnitRemoveBuffsBJ(bj_REMOVEBUFFS_NEGATIVE,u)` one statement before the
cast a strip of the previous berserk, exactly as the script reads.

### 2. A script dummy's `AOae` aura (`AuraSource`)

**What the carrier is.** Every one of the map's aura carriers is the same four statements: a `h0F5`
dummy at a point, an `AOae` row written onto it, and a `UnitApplyTimedLife` - `:23556-:23558`
(`A0SK`, 2 s), `:25216-:25218` (`A0CH`, 2 s), `:20659-:20661` (`A0IA`, 2.5 s), `:35187-:35189`
(`A14Z`, 3 s), `:12759-:12762` (`A0GF`, 2 s), `:55213-:55215` (`A0BN`, 2 s), `:7766-:7768` (`A06N`,
2 s), `:64055-:64058` (`A0GL`, 3 s), `:23485-:23487` (`A141`, 4 s), and the `h0F5` slab at
`:62640-:62642`. Checkpoint 30 read `AOae` as "the largest single dummy-base entry" and did not open
it; what it is, is Endurance Aura: `Oae1` movement speed, `Oae2` attack speed (the wurstlang
object-editing reference `episode.rs` already cites for the pair), `aare` its area, and the base row
`Area1` 900, `DataA1` 0.1, `DataB1` 0.05, `BuffID1` `BOae`.

**Admission (`MapData::spell_dummy_auras`).** Only a row whose `Oae1` is **negative**, whose `Oae2`
is **0**, and whose `atar` names `enemies` is a dummy aura: the map's carriers are all area movement
slows aimed at enemies. An `AHad` (armour) or `ACac` (command) aura on a dummy, a *friendly* `AOae`
buff aura (`Oae2` positive, `Oae2` would need the attack-speed term the lane model does not carry),
and any row with a nonzero attack-speed delta stay refused - `A0GN` (`AHad`) is what `h03N` still
stops on. The same rows are a third kind of **dummy kit** entry
(`MapData::spell_dummy_kits`): `e03Y` (`A045`), `e00K` (`A089`) and `e03U` (`A0J0`) are unit types
whose whole `uabi` is one admitted aura.

**What the port claims.** The engine re-applies an aura to whatever is inside `aare` while the
carrier lives, so the port keeps the **area**, not a buff on the units that happened to be inside it
at the instant of the cast: `Effect::Aura` carries the dummy's point, the row's radius and its
movement delta, and its expiry is the dummy's timed life. `EpisodeState::spell_auras` holds them by
the dummy's identity, and the lane walk adds `spell_aura_move(pos)` to the same `delta` the item
aura extents feed, so a row inside the area advances at `speed * (1 + delta) * dt`. Only the dummies
**the dispatch itself created** are scanned (`VmUnit::born`): a dummy from an earlier dispatch is
still in the VM (the port never expires a timed life) and its aura already ended, so re-emitting it
would restart a slow the engine has long ended.

**What stays refused.** A carrier with **no** timed life (`h00P`'s `e00K` at `:22950`, `h02P`'s
`e03Y` at `:63034`) is refused rather than given an unbounded area: the script keeps 57 `RemoveUnit`
sites, several on stored handles, so "it lives forever" is not a claim the port can make. That is
`h00P`'s and `h02P`'s remaining stop and is recorded below. Four of the carrier rows leave `aare`
alone in `war3map.w3a` (`A0GF`, `A0GL`, `A06N`, `A0CH`) and take the base row's 900; a row with
`aare` unset therefore answers 900, not 0.

### 3. The `stop` order

`IssueImmediateOrder(u,"stop")` is the engine's "stop current action":
`docs/engine-external-evidence.md` `engine-external:jassdoc-order-ids` quotes it verbatim
(`Stop current action aka "stop", 851972`), and that id is already in the port's
[`ENGINE_ORDER_IDS`]. It moves nothing, so the whole effect on a unit the port gives no movement
order is that its recorded current order is cancelled: a script dummy's `u.order` becomes 0, and a
world body's recorded order becomes 0 (`Effect::Order` with id 0, the field checkpoint 26
introduced). The map's use is `Mko` (:20748, the order at `:20757`): a player short of trait points has the
unit's order cancelled.

### The measurement (probe runs 43736489293 / 43736720801, pin probe 43737053918, crate run 43737214918)

* The 400-dispatch sample goes **148 -> 153**, `added = ["h02E", "h03B", "h03Z", "h09M", "h0CE"]`,
  `dropped = []`:
  * the aura: `h03B` (`CBt` :7739, `A06N`), `h03Z` (`tht` :70912, `A0GF`), `h09M` (`t1o` :70129)
    and `h0CE` (`F1o` :11114) (both `A109`);
  * `stop`: `h02E` (`Mjo` :20743), whose only rollback was the timer's `stop` and which was 44 of
    400 before.
* The census no longer names `UnitAddAbility A0SK/A0CH/A0IA/A14Z/A0GF/A0GL/A0BN/A06N/A109 on a
  dummy` or `IssueImmediateOrder stop to a dummy`. What it names next is the depth shape every
  checkpoint since 25 has recorded - the same handler, one native further:

  | handler | function | line | CP30 | CP31 | what it stops on now |
  |---|---|---|---|---|---|
  | `h02U` | `wAF` | :74534 | 346 | 346 | `timer:SetUnitX on a world unit` (54) - the berserk order is answered, the stop moves on |
  | `H090` | `xpF` | :77495 | 306 | **346** | `timer:SetUnitX on a world unit` (54) - the `A0SK` aura and the berserk both answered |
  | `h0AV` | `XHt` | :32906 | 174 | **200** | `dreadlordinferno out of range` (200) - the `A0SK` timer now runs |
  | `H095` | `Eht` :10670 | 166 | **364** | `timer:IsUnitInRangeLoc` (36) - the `A0BN` aura answered |
  | `H09E` | `Qat` :25178 | 280 | **348** | `GetHeroStr with bonuses` (52) - the `A0CH` aura answered |
  | `h03N` | `p6o` :64034 | 180 | **200** | `UnitAddAbility A0GN on a dummy` (200) - `A0GL` answered, `A0GN` is an `AHad` armour aura |
  | `h00P` | `OYo` :22944 | 360 | 360 | `aura A089 on a dummy with no timed life` (40) |
  | `h02P` | `oYo` :63034 | 0 | 0 | `aura A045 on a dummy with no timed life` (400) |
  | `h03B` / `h084` | `CBt` / `xsF` | :7739 / :77555 | 356 | **400** | clean (the `A06N` aura) |

* `h0A1` (`Wmt` :32380), the handler checkpoint 30 pinned as the one that reaches further inside a
  600-tick episode than the sample does, no longer rolls back on `timer:UnitAddAbility A141 on a
  dummy` (it is an `AOae` row now): its pinned rollback set is `{A04Q on a world unit: 44}`, down
  from 56 + 5.
* Three pins moved, all honestly:
  * `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick` - `with_timers`
    78 -> **82** (`h02E`, `h03B`, `h09M`, `h0CE` start a timer on the counted lane) and
    `with_buffs` 55 -> **60** (the same five land a buff: an unnamed stun for `h02E`/`h03Z`, a
    `Bslo` slow beside its aura for `h03B`, a `B07E` frost armour beside `A109` for
    `h09M`/`h0CE`), and the pinned rollback map above.
  * `spell::tests::the_layer_dispatches_under_the_caps_the_sample_uses` now pins
    `LAYER_CAPS == Caps::CP31`.
* Full `or-ordr-core` suite green after those: **337 passed, 0 failed, 11 ignored** (checkpoint
  30's 332 plus this checkpoint's five tests - the berserk cast, the stop order, the aura carrier,
  the kit table and `episode::tests::a_berserk_buff_and_a_dummy_aura_are_read_by_the_episode` -
  and one more ignored report); full crate run 43737214918.

### Inside an episode

* `Effect::Aura` lands in `EpisodeState::spell_auras` by the dummy's VM identity, and
  `spell_aura_move` sums the movement deltas of every source covering a point; the lane walk's
  autonomous branch now runs when either the item aura extents or the dummy auras are non-empty, so
  a slow aura cannot be lost to the branch condition.
* `Effect::Buff` with `BuffKind::Berserk` is an ordinary per-body buff: `spell_damage_increase`
  reads it wherever the episode lands damage on that body (a lane row's `spell_apply` share and the
  stage's `damage_story_at` input), and `UnitRemoveBuffs(negative)` lifts it like a stun or a slow.
* `IssueImmediateOrder(body,"stop")` writes order 0 through `Effect::Order`, so a later
  `GetUnitCurrentOrder` answers 0 - the value the script's own `fPt` (:5224) treats as "no order".

### Residuals recorded

* A **dummy's** `stop` clears the order the port records and nothing else: a dummy never walks in
  the port, so there is no move to cancel.
* A **world body's** `SetUnitX`/`SetUnitY` stays refused (the body's position is the episode's: a
  lane row's is an arc length, which a world coordinate cannot be inverted to without inventing a
  projection). That is what `h02U` and `H090` now stop on, and 5 census mentions.
* An aura carrier with **no timed life** is refused, so `h00P` and `h02P` stay out (see above).
* A dummy aura's `abuf` is not landed as a buff: the episode keeps the *area*, so a script read of
  the buff id on an affected unit answers nothing. The attack-speed delta (`Oae2`), the armour
  (`AHad`) and command (`ACac`) auras, and a positive `Oae1` buff aura on a dummy stay unmodelled.
* An army body is not moved by an aura in this model: the port's army units hold no traced position
  in the lane model, so only lane rows (and the stage, which does not walk) are measured against
  `spell_auras`.
* `SetUnitAbilityLevel` of an aura row on a dummy clamps to 1, because the aura table carries level
  1 only; no map row uses a second level on a carrier.
* A berserk row with a movement or attack-speed delta, or with no buff id, is refused at the cast -
  a guard, since no row the script can cast at a body has one.
* The static literal rule still lists a non-`A04M` ability write and a dummy with abilities as
  violations, so `ported()` - the pinned static notion - does not move; the dispatchable set is the
  measurement, as at every checkpoint since 22.
* `UnitAddAbility A04Q` on a body that is not the stage stays refused: the row's `Def1/Def2/Def5`
  meanings are not established (`Step43` recorded exactly that), and its `Def5` ladder is not 1.0,
  so admitting it would be a claim about spell damage taken the port has no term for.

## Checkpoint 32 (2026-11-16): the range natives' collision term, the attribute reads with bonuses, and an order-only dummy

### The levers this batch was aimed at

Checkpoint 31 closed with the census naming `timer:SetUnitX on a world unit` (the two handlers `h02U`
and `H090`), `GetHeroStr with bonuses` (`H09E`, 348 of 400), `timer:IsUnitInRangeLoc` (`H095`, 364 of
400) and `dreadlordinferno out of range`. This batch takes the last two of those, finds what the
`dummy e01J carries abilities` cluster actually *is* (a unit whose kit is two engine actives, one of
them ordered), and reports what each moved. The three items the directive asked to check but not
necessarily to open - `GetItemCharges`, `UnitCountBuffsEx`, `SetUnitX` of a world body - are answered
in section 4 with the reason each stays refused.

### 1. `IsUnitInRangeLoc`, with the collision term

**What the engine does.** `IsUnitInRangeLoc(whichUnit, whichLocation, distance)` is true when the
unit's **origin** is within `distance` **plus the unit's own collision size** of the location. The
registered sources are Hive 311344 (Dr Super Good: "The unit in range of point function does factor in
the passed unit's collision size when performing the test"), Hive 347895 (the same author's recipe
calls `IsUnitInRangeLoc(GetEnumUnit(), point, aoe)` after enumerating `aoe + maximum collision`, i.e.
the *enumerated* unit's radius is the one added) and Hive 216553/235433 (WaterKnight: "Those
functions consider collision size"), with the contrast that `GroupEnumUnitsInRange` tests the origin
and ignores size - the rule jassdoc's :13241 already fixes for the port's enumeration arm. See
`docs/engine-external-evidence.md` `engine-external:isunitinrange-collision`.

**The radius.** The object editor's "Collision Size" is `war3map.w3u` `ucol` (wurstscript
`UnitObjEditing.wurst`: `setCollisionSize` writes `ucol`; OpenWarcraft3's data model calls the row
`UNIT_COLLISION` `ucol`, "collision radius ... e.g. Peasant=16"). A row that leaves it alone stands in
its parent's `UnitBalance.slk` `collision` ([`crate::unit::BASE_COLLISION_ROWS`], the same CASC
3.0.1.24371 dump [`BASE_DEFENSE_ROWS`] comes from, which agrees with every committed column).

**What the port claims.** `dist(origin(u), loc) <= distance + collision(u)`, inclusive at the
boundary, over a script dummy (whose position is the VM's own) or a world body (whose position is the
episode's). A location with no handle stays unmodelled, like every other location read, and a unit of
a type with no resolvable radius rolls back rather than borrowing a stock number.

**What it moved.** `H095` (`Eht` :10670): its 36 failing samples were `Fht`'s (:12746) flying-dummy
march - the machine tests `IsUnitInRangeLoc(dummy, target, 60.)` every 0.01 s, moves the dummy 30
units with `SetUnitX`/`SetUnitY`, and lands when it is inside. The dummy is `e032`, a `ewsp` child
with `ucol` 0, so the collision term is modelled but does not move this answer; the `.5`-free
arithmetic is unaffected.

**Residuals.** The boundary is not quoted by any registered source (the port takes `<=`, and the two
sites step 30 against a 60 radius, so it cannot matter there); the 22 types whose row leaves `ucol`
alone and whose parent is not one of the 16 bases (the in-place standard rows, `hpea` among them) have
no radius, so a read of one rolls back; `IsUnitInRange(u, v, d)` - both units' radii - is not
answered, because nothing in the script calls it and the two-unit sum has no second source.

### 2. `GetHeroStr`/`GetHeroAgi`/`GetHeroInt` with `includeBonuses`

**What the engine adds.** The bonuses of the hero's items, abilities and buffs, on top of the base
attribute `includeBonuses=false` already answers (the level's natural value plus permanent script
changes).

**What this map holds.** Nothing, on any of the three routes, and the test
`spell::tests::no_source_in_the_map_adds_a_hero_attribute_bonus` pins each over the map's own files:
no `war3map.w3t` item sets an attribute field (`Istr`/`Iagi`/`Iint`; all 15 derive from the
charge-counter `soul` row), no `war3map.w3a` row derives from an attribute-bonus base (the
`AIam`/`AIsm`/`AIi*`/`Aamk` family), and the script calls no `SetHeroStr`/`SetHeroAgi`/`SetHeroInt`.
`ModifyHeroStat`, which it does call 24 times, writes the **base** - a `SET` from another hero, or
`AIF`'s `ADD 10` - so both forms of the read see it.

**What it moved.** Six handlers finish: `H09A`/`H0AY` (`XOo` :33047, a timer), `H09D` (`vat` :74001),
`H09E` (`Qat` :25178), `H0AB` (`gJF` :52632) and `H0AE` (`PJF` :24130). The rest of the readers still
stop elsewhere (`H09F`/`H0BT` on `h07G`, `H08J`/`H0B5` on `e0EB`, `H0AM` on `A0PU`, `H08B`/`H08V` on
`e099`).

**Residuals.** A bonus the engine grants outside the map's files (an item an engine system hands out, a
buff from an engine ability) is not excluded by a file scan, and the port gives a body no inventory and
casts no engine buff; that is the term it cannot establish. `AIsr` (`Runed Bracers`, magic damage
reduction) is levelled by the script (`:33913`) and is *not* an attribute bonus - it is a damage
modifier the port does not apply, recorded here so the two are not conflated.

### 3. The `e01J` cluster: a dummy whose kit is an order-only active

**What the type is.** `e01J` is an `ewsp` child (`ucol` 0, `uabi` `A0MN,A0TP,Aloc,Avul`) whose two
rows are `A0MN` (an `AHtb` storm bolt: `Htb1` 0 damage, `adur` 2.0 / `ahdu` 1.0) and `A0TP` (an `AUcs`
carrion swarm: `Ucs1` 6000, `aare` 250, `Ucs3` 1,050). `AHtb` and `AUcs` are the engine's Thunder Bolt
and Carrion Swarm by the `AbilityData.slk` comment column; both are instant-cast actives with no
auto-cast or aura behaviour, so a unit carrying one does nothing until it is ordered.

**The admission.** `MapData::spell_order_only_kits` admits a type whose kit is castable rows, an
admitted aura row or an `ORDER_ONLY_BASES` row, and nothing else: type -> its rows at level 1. That is
`e01J`, `e01H` (`A0MO`), `e0EU` (`A0EU`) and `e0HU` (`A0SI`), and with them out of the census the 38
dummy types it still names are all refused on creation because their rows are the ones the port cannot
call inert: an `AId1` armour bonus (`e099`'s `A0ZQ`, `h0CD`'s `A0ZL`), an `AIsx` attack-speed item
(`h0CD`'s `A13I`, `h07F`'s `A051`), an `AHad` aura (`e03D`'s `A0GU`, `e05Q`'s `A05Y`), an
`Aimp`/`Aprg`/`Acht`/`ANst`/`Ainf` active the port has no base for (`h07G`'s `A090`, `e051`'s
`A0MP`, `e05N`'s `A05V`, `e0FY`'s `A0Q0`, `h086`'s `A0UB`), and so on.

**The order.** The refused-cast arm is the point. A dummy that carries `A0TP` ordered to
`carrionswarm` must **not** be answered `false` - the script would go on as if the wave had fired and
the port would have dropped 6000 damage. So `order` checks the caster's own rows against
`SpellLayer::order_only_rows` (row -> order string from the row's `aord`, else the base's order) and
rolls back with `carrionswarm on an ability the port does not model` (and the same for
`thunderbolt`). The script names one of the two in ten places (`:16806`, `:19376`, `:26269`, `:49303`,
`:55348` for `carrionswarm`; `:21310`, `:21397`, `:27458`, `:38415`, `:49664` for `thunderbolt`).

**What it moved.** Six handlers finish - `h03M` (`J4o` :16644), `h03Y`/`h076` (`fvo` :52165),
`h05I` (`Oio` :23399), `h0A6` (`tmF` :71034) and `h0BC` (`nAF` :61401) - every one of which only
scales, floats and time-limits the dummy. `h029` (`ioF` :55337) is the site that *orders* it and now
stops at the refusal instead of at the creation, which is the honest place to stop.

**Residuals.** The wave's geometry has no registered source, so `A0TP`'s damage is not modelled and
neither is `A0MN`'s stun (a unit-target `AHtb` cast the port could have modelled as the `Awfb` shape,
but `A0MN` is only ever ordered `thunderbolt` inside machines the sample reaches four times and the
port refuses rather than half-claiming). A `thunderbolt`/`carrionswarm` order the port cannot name
(an `aord` the script does not carry) keeps the ordinary `false`.

### 4. The three items the directive asked to check, and why each stays refused

* **`GetItemCharges`** (4 handlers: `H0BO` 368 of 400, `H0BL` 188, `h083` 174, `H0B4` 0). The items
  these handlers read (`Yp[player]` souls, `mn[player]`, `on[player]`, `st[player]`) are created in
  `main` by `CreateItem` and then only written by `SetItemCharges`. The port models no item: the init
  host answers `CreateItem` with the declared zero, so those globals are null, and `SetItemCharges`
  during `main` is a no-op. Modelling a charges counter is easy; what is not easy is that the same
  counter is the **soul** economy the episode already carries separately (`EpisodeState`'s income and
  `env`'s `EXCHANGE`), and a VM item would start at 0 and never see the episode's own soul flow - a
  handler's `GetItemCharges(Yp[pid])` would answer 0 while the episode holds 12. Closing it means
  unifying the two counters (one owner for the soul count), which is a checkpoint of its own; answering
  the VM item's value today would be a wrong number rather than a missing one.
* **`UnitCountBuffsEx`** (4 handlers: `h04C` 200 of 400, `H092`, `H094`, `H0CO`). The call is
  `UnitCountBuffsExBJ(bj_BUFF_POLARITY_EITHER, bj_BUFF_RESIST_EITHER, u, true, true)`, i.e.
  `UnitCountBuffsEx(u, true, true, true, true, true, true, false)` - every polarity, every resist kind,
  timed and aura, hidden excluded. The port's buff set per body holds only the buffs **its own cast
  model landed** (`spell_buffs`); the engine's count also includes every buff from a source the port
  does not model (an item aura, a hero's own passive, any cast of the ~30 unmodelled bases), and the
  flags select by magic/physical and timed/permanent, which the port's `BuffKind` does not classify.
  A count would therefore be a lower bound, and the four readers use it as a multiplier
  (`:33417`, `:58378`, `:21522`, `:38830`). Refused, not approximated.
* **`SetUnitX`/`SetUnitY` of a world body** (7 handlers; `h0CB` 0 of 400, `h06H`, `h057`, `H090`,
  `h02U`, `h0A2`, `h09W`). Checkpoint 31's reason stands: a lane row's position in the port is an arc
  length along the lane, and a world coordinate cannot be inverted back to it without inventing a
  projection, while the stage's and the army's positions are the episode's own geometry. The two
  handlers it is now the *first* stop of (`h02U`, `H090`, both `timer:SetUnitX` 54 of 400) are also the
  two checkpoint 31 moved off the berserk order, so the sequence continues in the same place.
  `timer:SetUnitFacingTimed of a world unit` (2) is the same class and stays refused with
  `SetUnitFacing`.

### The measurement (probe run 43740805351, full crate run 43741415507)

* The 400-dispatch sample goes **153 -> 166** under `Caps::CP32`: `added = ["H095", "H09A", "H09D",
  "H09E", "H0AB", "H0AE", "H0AY", "h03M", "h03Y", "h05I", "h076", "h0A6", "h0BC"]`, `dropped = []`.
* The checkpoint-31 column of the same run still reads **153**, so each of the three answers is behind
  its own `Caps` field and no ability table leaked into the older columns (the shape checkpoint 30's
  `AUin` table had).
* The census behind the 106 remaining handlers: `dummy ... carries abilities` over 38 distinct types,
  `UnitAddAbility <base> on a dummy` over 29 distinct bases, `UnitCountBuffsEx` (1,072 mentions),
  `GetPlayerState` (800, two handlers), `timer:UnitAddAbility A0PW on a dummy` (800), `location read of
  null` (696), `timer:ShowUnit of a world unit` (606), `SetUnitX of a world unit` (600) and the
  `carrionswarm`/`thunderbolt` refusals this batch added (5 mentions).
* Two pins moved, both honestly:
  * `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick` - `with_timers` 82
    -> **91** (`H095`, the four hero-bonus readers that arm a timer, and `h05I`/`h0A6`/`h0BC`),
    `with_buffs` 60 -> **69** (`H09A`/`H0AY`/`H09D`/`H09E` reach a `Bslo` slow, `H095`, `h03Y`,
    `h076`, `h0BC` an unnamed stun and `h05I` a `Bslo` slow). The pinned rollback map is unchanged -
    `h0A1`'s `A04Q` write is still the only one - so no new handler rolls back deeper inside a 600-tick
    episode than the sample says.
  * `spell::tests::the_layer_dispatches_under_the_caps_the_sample_uses` now pins
    `LAYER_CAPS == Caps::CP32`, and `IsUnitInRangeLoc` is asserted *not* to be in [`WORLD_NATIVES`]
    (it is answered behind the cap, the checkpoint-22 shape).
* Full `or-ordr-core` suite green after those: **341 passed, 0 failed, 11 ignored** (checkpoint 31's
  337 plus this checkpoint's four tests - the range native, the attribute-source scan, the hero-bonus
  read and the order-only kit - and one more ignored report); full crate run 43741415507.

### Inside an episode

* `IsUnitInRangeLoc` answers from the VM's own unit list (a script dummy's live position after its
  `SetUnitX`/`SetUnitY` writes) and from the collision table by type, so the flying-dummy machine's
  march, its 30-unit step and its 60-unit test run entirely in the interpreter.
* The hero attribute reads' two forms answer the same number for every body the episode presents, and
  the reads still refuse a body with no hero state (a lane row, the stage).
* An `e01J`-class dummy is a placed dummy that does nothing: no aura, no buff, no damage, and no order
  of its own rows is ever answered `false`.

### Residuals recorded

* `IsUnitInRangeLoc`: the boundary (`<=` vs `<`) has no registered source; a type whose row leaves
  `ucol` alone off the 16 bases has no radius and rolls back; `IsUnitInRange(u, v, d)` (both radii) is
  not answered.
* The attribute reads: an engine-granted attribute source outside the map's own files would be missed;
  the port's bodies hold no inventory, so an item bonus could not be applied even if one appeared.
* The order-only kit: `A0TP`'s wave and `A0MN`'s stun are refused, not modelled; the 34 other dummy
  types the census names are refused on creation; `UnitAddAbility` of a non-castable row on a dummy
  (`A0PW` 800 mentions, `A0QD`, `A069`, `A176`, ...) is unchanged.
* The three checked-and-refused items (§4): item charges would need the soul counter unified,
  `UnitCountBuffsEx` would need the full engine buff set and a magic/physical classification, and a
  world body's `SetUnitX` would need a world-to-lane projection.
* The static literal rule still lists a non-`A04M` ability write and a dummy with abilities as
  violations, so `ported()` - the pinned static notion - does not move; the dispatchable set is the
  measurement, as at every checkpoint since 22.

## Checkpoint 33 (2026-11-16): the player's purse, the rows a runtime adds, and a null location

### The levers this batch was aimed at

Checkpoint 32 closed with the census naming `GetPlayerState` (800 mentions over two handlers),
`timer:UnitAddAbility A0PW on a dummy` (800) and `location read of null` (696) as the three largest
items left, and the brief for this checkpoint named exactly those three. Each one turned out to be a
gap of the port's rather than a refusal the map earned: the JASS line each remaining handler stops at
(a temporary probe, commit `c8c97b3`, run 43743870868) put all three on script lines that are not
doing anything exotic.

### 1. `GetPlayerState` / `SetPlayerState`: the player's purse

**What the engine does.** `GetPlayerState(whichPlayer, whichPlayerState)` (common.j :18665) reads one
of the engine's per-player counters and `SetPlayerState` (:18679) writes it; `ConvertPlayerState` is
an identity (:13008), so the constants in common.j are the integers the script passes. The map's
263 mentions are all three of `PLAYER_STATE_RESOURCE_GOLD` (47), `.._LUMBER` (80) and
`.._FOOD_USED` (142).

**Why only two of the three are modelled.** Gold and lumber are *counters*: the script's own
`SetPlayerState` writes are their whole story (`b9o`'s launch grant is `episode::START_GOLD`, and
the port already owned that number through the oracle). Food is a *derived* number: the engine
recomputes it from the units a player owns (common.j :17833 spells the identity out for a revive),
so it is not a counter at all, and the map's 142 reads are all stack depths (`:6248`
`if GetPlayerState(...,FOOD_USED)<4`) that a store seeded at 0 would answer wrongly on every call.
`PLAYER_STATE_GOLD_GATHERED` (`b9o` :36400) is the one other state the script names; it is a
statistic, refused with the rest. See `docs/engine-external-evidence.md`
`engine-external:player-state-store`.

**What the port claims.** The store is the VM's own ([`VmState::player_states`]), seeded from the
episode before every dispatch (`Player(0)`, the army's owner, gets the episode's gold and lumber)
and written back through the new [`Effect::PlayerState`] when a dispatch lands. A read answers the
store's value, an unwritten counter reads 0, and a rolled-back dispatch restores the purse like any
other write. A write to any other player is the map's own computer player's purse: stored, mirrored
in the effect, and ignored by the episode.

**What it moved.** `h0AC` (`Gso` :14248) finishes - its 400 failures were `GetPlayerState(Lso,
PLAYER_STATE_RESOURCE_LUMBER)` at :14264, the attacker's own kill reward, and the handler is now in
the timer pin (92) and the buff pin (a `B02X` bloodlust of 5.0 attack speed beside the stun).
`h06A` (`ypF` :78547) does **not** finish: its `GetPlayerState` (:7212, `dHF(as,2,...)`) was one arm
of a machine whose deeper path still stops at the `e0MB` dummy its timer creates.

**Residuals.** `PLAYER_STATE_RESOURCE_FOOD_USED` and every other state keep refusing, with the
number in the reason (`GetPlayerState of state 5`). A player-local the script leaves null (`p = -1`)
refuses rather than storing under a key no player has.

### 2. A runtime `UnitAddAbility` of an order-only row on a dummy

**What the map does.** `jko` (:21549-:21555) creates the map's per-player helper `h068` (an `hrif`
child, `uaen` 0, `uabi` `Aloc,Avul` - inert) and gives it five rows with `UnitAddAbility`;
`DJF` (:18183-:18188) and `wtF` (:18771-:18775) do the same for two more helpers. The rows are
written at runtime, so checkpoint 32's `uabi`-kit admission never saw them: every one of these
handlers was refused at the *write* (`UnitAddAbility A0PW on a dummy`, 800 census mentions),
not at the order.

**What the rows are.** `A0PW` is an `AHtb` row (`abuf` `B02D`, `Inf1` 0.35, `adur` 11) and `A0PU`
an `Arej` row - and `AHtb` is already an order-only base ([`ORDER_ONLY_BASES`]), while `Arej`
("Rejuvination", CASC `AbilityData.slk` comment column) is a unit-target active whose payload is its
heal-over-time buff, order-only in the same sense. `A0UE` (an `AHtb` row) and `A0VS` (an `AUcs` row)
were already covered by their bases; `A0QD` (`ACac`, an aura), `A069` (`ANst`), `A176` (`AEfk`),
`A0PU` (`Arej`), `A0PW`/`A11L`/`A0PV` (`AUfa`) and the rest of the census's bases are a passive or an
unmodelled active, and stay refused. `Ainf` and `Arej` join [`ORDER_ONLY_BASES`]; the admission is
the same one checkpoint 32 gave a `uabi` kit ([`Caps::dummy_order_add`]), and every order that names
one of the rows is refused by [`Caps::dummy_order_only`] exactly as before.

**What it moved.** `H08Z` (`KtF` :18790) finishes - its 200 failures were `UnitAddAbility A0UE on a
dummy`, and the handler is now in the buff pin (an unnamed stun from the row's `AHtb` order). The
800-mention `A0PW` cluster itself does **not** finish: `h07M`/`h0BW` (`Qko` :25346) stop at the
`innerfire` order the row exists for (`IssueTargetOrder(Fko,"innerfire",qjo)` :25368), which is the
honest place - the buff's armour/agreement term is not modelled.

**Residuals.** Auto-cast: Inner Fire and Frost Armor are both auto-castable in the engine, and the
port has never modelled auto-cast for any base (`Awfb`/`AUfa`/`Ablo`/`Aslo` are answered only as
ordered casts, checkpoint 17). A dummy that stands for a second holding one could in principle fire
it on its own; the port drops that, as it always has. The two rows' own effects (the `B02D` buff's
agreement/armour, the heal) stay unmodelled with the orders that would carry them.

### 3. A null location reads as the map origin

**What the engine does.** Hive "What can remove your location without you even knowing of it?"
(thread 274152), Dr Super Good: "null is a valid value and will be returned by many natives when a
reasonable location is not possible (eg the position of a null unit). For robustness most natives
treat null as a location of (0,0) which is usually the middle of the playfield." See
`docs/engine-external-evidence.md` `engine-external:null-location-is-origin`.

**What the port claims.** `GetLocationX(null)`/`GetLocationY(null)` answer `0.0` (which is what
`AngleBetweenPoints`, `Blizzard.j` :3050, and `DistanceBetweenPoints`, :3059, are made of),
`GetUnitLoc(null)` answers a null location, and `IsUnitInRangeLoc(u, null, d)` tests against (0,0) -
all three with the same reading. The citation says "most natives", not which ones, so
`CreateUnitAtLoc(..., null, ...)` keeps refusing: placing a dummy at the origin is a number the port
would be inventing, not reading.

**What it moved.** `h04Q` (`oGt` :62764) moves from `location read of null` (its `GetUnitLoc` at
:62789) to `GetItemCharges` (:61557), `H0B2`/`H0B3` (`UxF` :30838, `cxF` :38588) to a
`GetUnitMoveSpeed` of a type with no `umvs`, and `h04B` (`FFF` :11827) to `SetUnitMoveSpeed` and the
`h0BH` dummy. None of the four finishes; all four move deeper, the shape every checkpoint since 25
recorded. The `location read of null` census key is gone entirely.

**Residuals.** The three `CreateUnitAtLoc of a null location` sites stay refused (`mEF` :60497,
`pjo` :24631, `Ogo` :38063).

### The measurement (probe run 43749722880, spell tests 43752227002)

* The 400-dispatch sample goes **166 -> 168** under `Caps::CP33`:
  `added = ["H08Z", "h0AC"]`, `dropped = []`. The remaining census is the 64 keys the
  `spell_cp33_report` probe prints (run 43749722880), headed by `dummy <type> carries abilities`
  (31 types), `UnitAddAbility <base> on a dummy` (18 bases), `UnitCountBuffsEx` (4),
  `GetItemCharges` (5), `dreadlordinferno out of range` (2) and the two `carrionswarm`/`thunderbolt`
  refusal keys.
* The sample's timer window is **1.5 s of game time**, down from checkpoint 32's 30 s
  ([`SAMPLE_WINDOW`]). The window is not what makes a handler clean or dirty - it is how long after
  the attack the port pumps the machine's own timers - but the null-location answer of this
  checkpoint lets the map's stage machines run to their own end, and at a 0.02-0.05 s cadence 30 s
  cost up to 1,500 callbacks per dispatch, which put the sample over seven minutes per handler
  (`H0B2` 271 s measured, run 43749178662). A dispatch that rolls back also stops the pump at once
  now, which it never needed not to before. Every handler counted clean was clean through the whole
  path it can reach in the episode's own 600-tick lane tick (the `dispatched_handlers_...` pin, next).
* Two pins moved, both honestly:
  * `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick` - `with_timers` 82
    -> **92** (`h0AC`, whose reward runs on a timer), `with_buffs` 69 -> **71** (`H08Z` an unnamed
    stun from its dummy's `A0UE` order, `h0AC` a `B02X` bloodlust of 5.0). The pinned rollback map
    is unchanged, so no new handler rolls back deeper inside a 600-tick episode than the sample
    says.
  * `spell::tests::the_layer_dispatches_under_the_caps_the_sample_uses` now pins
    `LAYER_CAPS == Caps::CP33`, with the native chain one link longer ([`CP33_NATIVES`] =
    `GetPlayerState`, `SetPlayerState`).
* The spell tests are green after those: **56 passed, 0 failed, 12 ignored** under `spell::`
  (checkpoint 32's 53 plus this checkpoint's three - the player-state pair, the null-location
  origin, and the runtime order-only row; checkpoint 32's `IsUnitInRangeLoc` test now also covers
  the origin reading), run 43752227002.
* Windows note: the self-hosted runner cannot build the workspace today (`wgpu-hal` 29.0.4 fails
  against the `windows` crate versions `gpu-allocator` 0.28 resolves, an upstream conflict of the
  `or-ordr-mlp` lane, not of this checkpoint); the final gate is the Ubuntu `CI` workflow, which
  builds the whole workspace on the pinned 1.93.1.

### Inside an episode

* The purse a script sees is the episode's own: gold spent by `SetPlayerState` is gold the episode
  no longer has, and a read of player 0's gold is the number the oracle tracks.
* A helper dummy (`h068`) is placed, takes its rows, and stands there; the one thing its rows are
  for is refused, not dropped.
* A machine slot nobody wrote reads as the map origin, and the angle between it and anything else is
  the answer the script computes - not a rollback.

### Residuals recorded

* The player-state pair: food and every other state refused; a null player refused; a write to a
  computer player's purse is stored but read by nothing.
* The runtime order-only row: auto-cast is not modelled (as at checkpoint 17); the two new rows'
  own effects are unmodelled with their orders; the 18 other bases in the census stay refused at the
  write.
* The null location: `CreateUnitAtLoc(..., null, ...)` stays refused; the coordinate readers
  (`GetUnitX/Y/Facing`) of a null unit stay refused (the citation covers the location, not the
  coordinate readers).
* The three checked-and-refused items of checkpoint 32 (§4 there) stand: item charges would need the
  soul counter unified, `UnitCountBuffsEx` the full engine buff set, and a world body's `SetUnitX` a
  world-to-lane projection.
* The static literal rule still lists a non-`A04M` ability write and a dummy with abilities as
  violations, so `ported()` - the pinned static notion - does not move; the dispatchable set is the
  measurement, as at every checkpoint since 22.

## Checkpoint 34 (2026-11-16): the parent's spd row, a dummy's speed write, and the charge of no item

### The levers this batch was aimed at

Checkpoint 33 closed with the census naming `GetUnitMoveSpeed` of a type with no `umvs`
(`H0B2`/`H0B3`), `GetItemCharges` (five handlers), `SetUnitMoveSpeed` (`h04B`) and the dummy
carries-abilities clusters as the largest items left, and the brief named exactly those three.

### 1. `GetUnitMoveSpeed`: the parent's `spd` row

**What the engine does.** Hive "Movement Speed Issues" (thread 256128, Ezekiel12) spells the
composition out: "ms = (base + x + flatBonus) * (1 + percentageBonus...)", "base: spd value in the
object editor", "`GetUnitDefaultMoveSpeed` returns base, `GetUnitMoveSpeed` returns ms,
`SetUnitMoveSpeed` with parameter y sets x to (y - base)". A body with no slow and no write reads
its base - and a type that leaves `war3map.w3u` `umvs` alone stands in its parent's
`UnitBalance.slk` `spd` column, the same CASC 3.0.1.24371 table
([`BASE_SPEED_ROWS`], built the way [`BASE_COLLISION_ROWS`] was): `Hvwd`/`ushd` 350,
`ewsp`/`hfoo`/`hrif`/`ogru`/`otbk` 270, `hpea`/`ndog` 190, `nfro`/`nrac` 100. Five rows store no
number - `hbla`/`hhou`/`hvlt`/`ncp2`/`nfgo`, each `isbldg 1` - and the port answers those 0.0: a
building cannot move, a unit moves only above speed 0 (Hive "Forbidding movement to a unit",
160119, Berb), and Hive 256128's "Exceptions are units with base 0" is exactly that row. The stage
bodies (`n000`.., all `nfgo` children) are the readers this lands for: `H0B2`'s and `H0B3`'s timer
reads `GetUnitMoveSpeed(LoadUnitHandle(KR,0,as*$1f4+1))` on the defender they stored
(`BBF(as,1,GetTriggerUnit())`, :4399). See `docs/engine-external-evidence.md`, the checkpoint-34
block.

**What it moved.** `H0B2` (`UxF` :30838) and `H0B3` (`cxF` :38588) finish - their 14 and 21 timer
rollbacks were that read - and both are in the timer pin (each lands the `B08I` frost-armour pair's
unnamed stun beside their damage machine).

**Residuals.** A slowed body still refuses the read (the engine's composition over the port's own
`Aslo` slows is not established); a type whose parent is not one of the 16 bases still rolls back.

### 2. `SetUnitMoveSpeed`: a dummy's write, read by nothing

All five map sites (`CFF` :7955-:7991) write the effect dummies they created lines earlier
(`BBF(as,10,CreateUnitAtLoc(...))` then `SetUnitMoveSpeed(slot+10,522.)`), and all nine
`GetUnitMoveSpeed` sites read a world body - pinned by
`spell::tests::every_move_speed_read_site_targets_a_world_body` over the script's own text. So the
write is accepted under `Caps::speed_write` and read by nothing, the shape checkpoint 29's body
pause took. A world body keeps refusing the write: its speed is the episode's geometry, and no map
site names one. **What it moved:** `h04B` (`FFF` :11827) past the write - to `IssuePointOrderByIdLoc`
(the dummy's `move` order, refused as every move-to-a-dummy is) and the `h0BH` kit, which stay.

### 3. `GetItemCharges` / `SetItemCharges`: the charge of no item

**What the map does.** The per-player counters `st`/`on`/`KN`/`mn`/`Yp` are **items**: `CreateItem`
in the exchange handlers (:7556 `on`, :25831 `mn`, :54910 `st`, :5630 `Yp`, :66300 `KN`), their
charge count the counter, `UnitAddItemSwapped` onto the player's helper. No creation site is
dispatched, so every read a sampled dispatch makes is the charge of **no item**.

**What the engine does.** Hive "Zero Item Charges" (thread 352363), Nichilus: the GUI read "will be
evaluated as '(Charges remaining in (No item))' which will evaluate as 0" - the same thread records
"items with unlimited charges will also return zero". The port answers `GetItemCharges(null)` 0
([`Caps::item_charges`]) and makes `SetItemCharges(null, n)` a no-op; a read or write of an item the
port actually holds refuses until `CreateItem` itself is a dispatch answer (it is not one today, and
the census never names it). The jassdoc issue 220 rule that setting a perishable item's charges to 0
destroys it does not bite: none of the counters is perishable, and the writes the sample reaches are
on a null item.

**What it moved.** `h04Q` (`oGt` :62764, was 0/400), `H0BL` (`g6o` :52419) and `H0BO` (`b6o` :36219)
finish - `h04Q` lands a `B05Y` bloodlust (1.75), `H0BL`/`H0BO` a `Bslo` slow (0.25) beside the
damage their 0-charge formula prices; `H0B4` (`mno` :61136) past its `KN` read; `h083` (`n7o`)
174 -> 200 on its `mn` read. The `GetItemCharges` census key is gone entirely.

### 4. The stat-free dummy kits

The census's biggest dummy key, `dummy e0N6/e0N0/e0EB/e0MB/e0HQ carries abilities`, is a row with no
number in it: `A106`/`A104`/`A0X5`/`A0IQ`/`A127` are all `AId1` rows (the stock "Item Defense Bonus"
item skill, CASC `AbilityData.slk` Y617: one level, `DataA1` the bonus) whose every level's `Idef`
is **0** and whose remaining fields are attachment art (`atat` the model path -
`AZ-Ice-Zhendi3.mdx`, `YellowBolt.mdx` - `ata0`/`ata1` the points, `atac` the count). The row exists
to hang art on the dummy; a row with no number does not change the unit
([`MapData::spell_noop_kits`], [`Caps::dummy_noop_kit`]). `h0C7` (a `uaen 0` `hrif` child) joins the
same table. A kit with any row that carries a data field stays refused: `e099`'s `A097` is an `AHbz`
**Blizzard** row (the map zeroed its damage, but the row is still an active), `h088`'s `A0D9` an
`AIsx` row whose `Isx1` is 4.0, `h086` names `Agho`, which is not in this map's `w3a` at all.

**What it moved.** `H08J`/`H0B5` (`YSo` :33592, the `e0EB` kit), `H0B4` (`mno`, the `e0N6`/`e0N0`
kits) and `h04F` (`t1t` :70174, the `e0HQ` kit) finish - `h04F` lands an unnamed stun beside a
`B08G` frost armour; `H0B4` an unnamed stun. `h06A` and `h0CJ` move past their dummy keys but stay
(their `dreadlordinferno out of range` and tech reads remain).

### The measurement (CI run 43772599245, probe 43766898553)

* The 400-dispatch sample goes **168 -> 177** under `Caps::CP34`:
  `added = ["H08J", "H0B2", "H0B3", "H0B4", "H0B5", "H0BL", "H0BO", "h04F", "h04Q"]`, `dropped = []`.
* [`LAYER_CAPS`] is `Caps::CP34` and [`SAMPLED_CLEAN`] the measured 177. The lane-tick pin moved
  honestly: `with_timers` 92 -> **101** (all nine start a timer here) and `with_buffs` 71 -> **80**
  (the nine's entries above); the pinned rollback map is unchanged - still exactly `h0A1`'s 44
  `UnitAddAbility A04Q on a world unit` - so no new handler rolls back deeper inside a 600-tick
  episode than the sample says.
* `spell::tests::the_layer_dispatches_under_the_caps_the_sample_uses` pins
  [`LAYER_CAPS`] `== Caps::CP34`, with the native chain one link longer ([`CP34_NATIVES`] =
  `GetItemCharges`, `SetItemCharges`, `SetUnitMoveSpeed`).
* The spell tests are green after those: **60 passed, 0 failed, 12 ignored** under `spell::`
  (checkpoint 33's 56 plus this checkpoint's four: the base `spd` rows, the checkpoint-34 answers
  over CP33 and their shutdown under it, the read-site pin, and the stat-free kit table), CI run
  43772599245, the Ubuntu workspace-wide **100% PASS**.
* Windows note: per the 2026-11-16 decision the self-hosted `Fast Test` runner is reserved for the
  training lane; every probe and the final gate in this checkpoint ran on the Ubuntu `CI` workflow
  alone.

### Inside an episode

* A stage body's speed is its parent building's empty `spd` row: the damage formulas
  (`(GetUnitMoveSpeed(u) - 90.) / 393.` and friends) now compute on the number the engine would
  read, 0, instead of rolling the machine back.
* A counter read is the charge of no item: 0, and the write that follows stores nothing - the same
  state the script would be in had the exchange never run.
* The visual dummies stand where they stood, now carrying the art row that names their .mdx.

### Residuals recorded

* `SetUnitMoveSpeed` on a world body, `GetUnitMoveSpeed` of a slowed body and of a base-less parent
  type refuse; the engine's composition of slows over the base is not established here.
* The item counters' creation sites (`CreateItem` + `UnitAddItemSwapped` in the exchange handlers)
  are not dispatched, so the counters stay null in every sampled state; a read of an item the port
  holds refuses until `CreateItem` is a dispatch answer.
* The dummy clusters: 24 `dummy <type> carries abilities` keys and 18 `UnitAddAbility <base>` keys
  remain, every one carrying a row with a data field (`AHbz` Blizzard actives, `AIsx` attack-speed
  rows, `AHad`/`ANab`/`Aprg`/`ANst`/... payloads, the unlisted `Agho`), plus `UnitCountBuffsEx`,
  the `carrionswarm`/`thunderbolt` orders, `SetUnitX`/`ShowUnit`/`SetUnitFacingTimed` of a world
  body, `CreateUnitAtLoc` of a null location and the tech reads.
* The static literal rule still lists a non-`A04M` ability write and a dummy with abilities as
  violations, so `ported()` - the pinned static notion - does not move; the dispatchable set is the
  measurement, as at every checkpoint since 22.

## Checkpoint 35 (2026-11-16): a player's tech levels, and the two casts the map zeroed

### The levers this batch was aimed at

Checkpoint 34 closed with the census naming the tech reads, the `carrionswarm`/`thunderbolt` orders
of the checkpoint-32 order-only dummies and `UnitCountBuffsEx` as what is left, and the brief named
exactly those. Three of them turned out to be a gap of the port's rather than a refusal the map
earned; the fourth (`UnitCountBuffsEx`) keeps the checkpoint-32 reason and is recorded again below.

### 1. `GetPlayerTechCount` / `GetPlayerTechResearched` / `SetPlayerTechResearched`

**What the engine does.** common.j :19733 `GetPlayerTechCount` documents both questions the native
answers: "For an upgrade: returns player's upgrade level, or 0 if the player has not researched the
upgrade at all. For unit type: returns amount of units of this type (or their type equivalents)
under player's control" (:19703-:19704). `specificonly` selects whether the upgrade's "Techtree -
Dependency Equivalents" `udep` count too (:19720-:19729). `GetPlayerTechResearched` (:19698) is the
same lookup as a boolean: Blizzard's own `Blizzard.j` :725-:735 tests it as "has this upgrade"
before capping a unit type, and the clean-room reimplementation `open-realm`
(`games/warcraft-3/game/tests/t_jass_map.c`) asserts the pair over one store - level 1 plus one
added level answers `GetPlayerTechResearched` true and `GetPlayerTechCount` 2, and setting the level
back to 0 answers false. `SetPlayerTechResearched` (:19692) is the write. See
`docs/engine-external-evidence.md` `engine-external:tech-levels`.

**Why the whole family is answerable here.** The map's upgrades are `war3map.w3q` (110 rows), the
script grants levels in exactly two places - `b9o` (:36400-:36530, the 28 starting upgrades every
occupied player gets) and `main`'s difficulty block (`:5009`-`:5120`, `Player(5)`/`Player(6)`'s) -
and `MSF` (:20438-:20465) raises one plus its cascade children on a research. No `w3q` row in this
map writes `udep` at all (pinned by `spell::tests::no_upgrade_in_the_map_has_dependency_equivalents`),
so `specificonly` cannot change an answer, and the same test pins that all 24 rawcodes the script's
tech reads name are upgrades of that table.

**What the port claims.** The levels are the VM's own store (`VmState::player_techs`, journaled like
every other write): the initialisation host records what `main` writes, a dispatch's
`SetPlayerTechResearched` lands there and comes back as [`Effect::Tech`], and a read answers the
stored level (0 for an upgrade nothing granted). The episode presents the level table it owns
(`LevelState`: the map's start-level function's grants plus every research the episode ran) for
`Player(0)` before every dispatch and timer run, the way checkpoint 33 presents the purse, and
applies a write to `Player(0)` back on that table - a write to the stage's or the lane's table is
the map's own. A rawcode outside the `w3q` table keeps refusing on both sides: for a unit type the
native counts units, which the port does not hold.

**What it moved.** `h0CJ` (`S8o` :27180) goes **0 -> 380** of 400: its first stop was the
`GetPlayerTechCount(O8o,"R03D",true)`/`GetPlayerTechResearched(O8o,"R03F",false)` pair at :27201 and
:27207 (the samurai's soul-stack machine, which reads the attacker's owner = `Player(0)`), and it now
stops at the `CreateUnitAtLoc` of a null location its next branch makes. No handler *finishes* on
the tech pair alone - the attribution probe in the report says so handler by handler.

**Residuals.** A unit-type `techid` refuses (the count semantics); `MSF`'s clamp question is not
modelled - `SetPlayerTechResearched` stores the number the script wrote, and the engine may clamp it
to the row's `glvl` (the script's own constants never exceed it: `R00O` 3 of 6, `R00R` 1 of 2,
`R02J` 1 of 21, `R01G`'s `GetPlayerTechCount+1` the one unbound expression); `b9o`'s grants to
`Player(1..3)` are not presented, because the episode is `Player(0)`'s alone; `AddPlayerTechResearched`
is not answered. The **sample** seeds the store from `main` only, so a handler whose branch turns on
a level the episode researched can run deeper inside an episode than the 400-dispatch sample says -
the same split the checkpoint-33 purse has.

### 2. `AHtb` `thunderbolt`: the bolt the map zeroed

**What the map and the engine hold.** CASC `AbilityData.slk` `AHtb` ("Mountain King - Thunder Bolt")
is an instant unit-target cast whose payload is `Htb1` damage and a `Dur`/`HeroDur` stun. The map
defines 17 `AHtb` rows and 12 of them zero the damage; the two carriers a sampled machine orders are
`e01J`'s `A0MN` (`Htb1` 0, `adur` 2.0/`ahdu` 1.0) and `e01T`'s `A0EU` (the same). Where the damage is
0 the whole payload is the stun, which is the shape the `Awfb` arm already lands, so
[`CastKind::Thunderbolt`] reuses it: the target must pass the row's `atar` (the base's
"air,ground,debris,enemy,neutral,organic"), the stun is `adur`/`ahdu` seconds, and the buff is the
unnamed id 0 - the row's base `Buff1` is `BPSE`, a stock buff the map never defines and the script
never names, the same presentation buff the inferno arm declines to claim.

**What stays refused.** A row that carries damage: `A0MO` (`e01H`) writes `Htb1` 1.0, `A0DR` 1.0,
`A0EQ` 10000, `A0DT`/`A0BS` leave the base's 100 - dropping a damage number is what the port forbids
and an ability's damage typing has no registered source. That is where `h02M` (`sLt` :69630) and
`h03R` (`OJF` :22481) still stop (`thunderbolt damage`, 64 and 216 of their dispatches), and why a
stun on an army body still refuses (the `Awfb` arm's own rule).

### 3. `AUcs` `carrionswarm`: the wave whose damage is zero

The checkpoint-32 order-only cluster orders `carrionswarm` from five places. The `AUcs` payload is a channel -
`Ucs1` damage to everything it passes, `aare` widening to `Ucs4` over `Ucs3` - whose geometry and
damage typing have no registered source, so a damaging wave stays refused (the four handlers that
reach one stop there: `h00A` 360, `h00M` 360, `h01J` 340, `h023` 344). Two map rows leave `Ucs1` at
**0** (`A0SI` 0/0, `A0H1` 0 with a 70,000,000 cap) and no row writes an `abuf` or any other payload,
so such a wave lands nothing: [`CastKind::CarrionSwarm`] answers the cast true, records the dummy's
current order, and changes no number. The three checks the engine makes before the channel runs
(mana `amcs`, range `aran`) are still made.

### The measurement (CI run 43781215150, probe `spell_cp35_report`)

* The 400-dispatch sample goes **177 -> 179** under `Caps::CP35`: `added = ["h01X", "h02F"]`,
  `dropped = []`. The same probe re-sampled both additions under one cap at a time and they are the
  bolt and nothing else: with only `tech_reads` on they read 336 and 376 (their stop is still
  `timer:IssueTargetOrder thunderbolt on an ability the port does not model`), with only `thunderbolt`
  on they read 400, and with only `carrion_wave` on they read the same as `Caps::CP34`.
* The lane-tick pin moved honestly: `with_timers` 101 -> **103** (`h01X`, `h02F`) and `with_buffs`
  80 -> **82** (each lands the unnamed stun its bolt puts on the row); the pinned rollback map is
  unchanged - still exactly `h0A1`'s 44 `UnitAddAbility A04Q on a world unit`.
* [`LAYER_CAPS`] is `Caps::CP35` and [`SAMPLED_CLEAN`] the measured 179.
* The census behind the handlers that remain (the same run): `dummy <type> carries abilities` over 30
  types at the attack (7 more only inside a timer), `UnitAddAbility <base> on a dummy` over 21 bases
  (17 at the attack, 6 more inside a timer), `UnitCountBuffsEx` (4 handlers, one of them also in a
  timer), `SetUnitX` of a world body (2 at the attack and 5 in a timer), `CreateUnitAtLoc` of a null
  location (2 at the attack and 2 in a timer), `UnitAddAbility A04Q on a world unit` (4 at the attack
  and 1 in a timer), `ShowUnit`/`SetUnitFacingTimed` of a world body, `KillUnit of a world unit`,
  `dreadlordinferno out of range`, the two new damage refusals (`thunderbolt damage` 2,
  `carrionswarm damage` 4), and the smaller timer natives (`BlzGetUnitArmor`, `CreateTextTag`,
  `IsUnitType 17`, `SetUnitAbilityLevel AIsr`).
* The spell tests are green after the pin: **64 passed, 0 failed, 14 ignored** under `spell::`
  (checkpoint 34's 60 plus this checkpoint's four - the tech pair, the `udep`/read-site pin, the bolt
  and the wave - and the report probe back behind `#[ignore]`); the crate's own run reports 352
  passed / 14 ignored. CI run 43781215150 measured the sample, 43787814483 ran the whole suite
  against the pin (the one failure there is this checkpoint's own report probe, which printed and
  then failed on purpose while it was still un-ignored). Runs 43790804470 and 43792373666 are green
  on this change - the Ubuntu workspace-wide **100% PASS** on the whole suite and on the pin.
* Windows note: per the 2026-11-16 decision the self-hosted `Fast Test` runner is reserved for the
  training lane; every probe and the final gate in this checkpoint ran on the Ubuntu `CI` workflow
  alone.

### Inside an episode

* A handler that asks "has this upgrade" gets the answer the episode's own research table implies,
  and a write it makes to `Player(0)`'s levels lands on the table the attack bonus reads.
* An `e01J` or `e01T` dummy ordered `thunderbolt` at the stage lands its 2 s stun there; a dummy
  ordered `carrionswarm` with `A0H1` answers true and the board does not move.

### Residuals recorded

* The tech family: a unit-type `techid`, `AddPlayerTechResearched`, a clamp to `glvl`, `Player(1..3)`'s
  starting grants, and the sample/episode seed difference (§1).
* The bolt: a damaging `AHtb` row, a stun on an army body.
* The wave: every damaging `AUcs` row - the channel's geometry and the ability's damage typing stay
  unestablished, so its 6000-damage wave is refused rather than approximated.
* `UnitCountBuffsEx` keeps the checkpoint-32 reason: the count is over every buff the engine holds
  (`spell_buffs` holds only what the port's own casts landed) and the flags select by magic/physical
  and timed/permanent, which `BuffKind` does not classify. Its four readers use it as a multiplier,
  so a lower bound would be a wrong number rather than a missing one.
* The static literal rule still lists a non-`A04M` ability write and a dummy with abilities as
  violations, so `ported()` - the pinned static notion - does not move; the dispatchable set is the
  measurement, as at every checkpoint since 22.

## Checkpoint 36 (2026-11-16): a creation with no location, a body's hide, and a body's facing

### The levers this batch was aimed at

Checkpoint 35 closed with the census naming `dummy <type> carries abilities` over 30 types,
`UnitAddAbility <base> on a dummy` over 21 bases, `UnitCountBuffsEx`, `SetUnitX` of a world body,
`CreateUnitAtLoc` of a null location, `UnitAddAbility A04Q on a world unit`, `ShowUnit` /
`SetUnitFacingTimed` of a world body, `KillUnit of a world unit` and the two new damage refusals.
This checkpoint took the three of those that a citation closes exactly, and left the two big
clusters - the dummy kits and the ability writes - with a reason recorded below.

### 1. `CreateUnitAtLoc(p, id, null, face)`: the creation the engine keeps

**What the engine does.** A `location` handle that holds no object is a value, not a fault, and a
creation is not one of the natives that drops the call: Hive thread 352045 (Uncle) answers a map
whose spawn trigger creates units at the centre of a region variable that was never set - "when you
attempt to create a Unit at a Point that doesn't exist (the center of a non-existent region) it'll
instead default to the center of the map. **This is a safety precaution that ensures that you always
Create the unit even if you fail to provide a valid Point to create it at**", confirmed in the same
thread by Gnuoy ("if it's in the middle of the map then the point variable is null") and reproduced
by the asker on the latest patch. Hive thread 274152 (Dr Super Good) is the general statement the
port already cites for reads: "null is a valid value and will be returned by many natives when a
reasonable location is not possible (eg the position of a null unit). For robustness most natives
treat null as a location of (0,0) which is usually the middle of the playfield." See
`docs/engine-external-evidence.md` `engine-external:null-location-is-origin`, which this checkpoint
extends from the reads to the creation.

**Why the map reaches one.** The map's effect system stores points in hashtable `ZR` (`ABF`
:4590-:4593, `SaveLocationHandle(ZR,0,index*500+slot,loc)`) and its stage machines refresh a slot
with `jBF(as,2,GetUnitLoc(LoadUnitHandle(KR,0,as*500+1)))` - and `GetUnitLoc` of a **null** unit is a
null location (checkpoint 33, the same Hive post). So a slot is overwritten with null whenever the
unit handle it reads is null, and the next `CreateUnitAtLoc(..., LoadLocationHandle(ZR,0,...), ...)`
passes null. The census names the four sites that actually get there: `mEF` :60497 (the on-attack
handler `H09C`, 400 of 400 rollbacks), `pjo` :24631, `Ogo` :38063 and the branch `S8o` :27180 takes
after its tech reads (`h0CJ` stopped at 380 of 400 on exactly this). Every one of them is a
presentation dummy: it is created, given a timed life, animated, scaled, given a vertex colour and
read by nothing that depends on where it stands.

**What the port claims.** Under `Caps::null_create` the dummy is created at `(0.0, 0.0)` - the
origin, which is the point a null location already answers to a read (checkpoint 33) - and the
handle is returned as usual. A location that holds a point is unchanged. The residual: the engine's
fallback is named as "the centre of the map", and the port takes the origin as that centre rather
than deriving it from the map's bounds (this map's terrain is 193x193 tiles with its left/bottom
edges at `(-12800, -13312)`, so its geometric centre is `(-448, -1216)` and the origin sits 1,296
units from it inside the same playfield). No sampled dispatch reads the position of a dummy created
this way, which is what makes the difference unobservable in the model rather than merely small.

**What it moved.** `H09C` (`mEF` :60494) goes **0 -> 400**, `h0CJ` (`S8o` :27180) **380 -> 400** and
`h09R` (`pjo` :64598) **392 -> 400**. `h09W` (`Ogo` :23368) is the one of the four that stays short:
396 -> 396, because its next stop is a body's `SetUnitX` (below).

### 2. `ShowUnit(u, false)` of a world body: the hide with nothing behind it

**What the map does with it.** The phase machines take a body off the field while a spell's
animation owns it: `LQo`'s phase 1 calls `BlzPauseUnitEx(body,true)` and then
`ShowUnit(body,false)` (`:54367`-`:54368`), shows it again at `:54392`, and two more handlers reach
the same pair (`h088` `nUF` :61730, `h0AD` `pko` :64648). Checkpoint 29 already accepts the pause
half of that pair and stores nothing, for the reason that no body has an activity gate to switch off.

**Why the hide half is the same shape.** The port holds no visibility state for any unit and the
script has no reader of one at all: `IsUnitHidden`, `IsUnitVisible`, `IsUnitDetected`, `IsUnitFogged`
and `IsVisibleToPlayer` appear **0** times in `war3map-recovered.j` (pinned by
`spell::tests::no_site_reads_a_units_visibility`). So under `Caps::body_show` the call is accepted
and stores nothing - no `Effect`, no per-body field - and a mid-machine rollback cannot leave a body
hidden. What the port does *not* claim is recorded where the answer sits: the engine's own
consequences of hiding (a hidden unit is not seen, not selected and not attacked) are outside the
model, and the map re-shows or kills every body it hides.

**What it moved.** Not one handler finished, and the census says exactly why: `h040` (`oJt` :62793)
stays at 394 of 400 and its six remaining rollbacks are now the `KillUnit of a world unit` in the same
machine, `h088` (`nUF` :61730) stays at 200 and its 200 are that same `KillUnit`, and `h0AD` (`pko`
:64648) moves on to `UnitAddAbility A04N on a world unit` (`:9950`). The answer buys the native, not a
clean handler - which is the honest account of a call that sits beside ones the port still refuses.

### 3. `SetUnitFacing` / `SetUnitFacingTimed` of a world body: carried, not refused

**What the map does with it.** The machines turn a body toward a spell's own direction while the
animation runs: `lgt` :58959 writes the angle from one point to another on each phase (`h09N`), and
`LWo`'s timer (:19335) writes `SetUnitFacingTimed` on the attacker `H08X`. Checkpoint 30 already
answers the write for a **script dummy** (the VM's own value) and refused a body's with "its facing
is the episode's geometry".

**What the port claims.** Under `Caps::body_facing` the write takes checkpoint 28's prop-window
shape: the host keeps the value per world key (`WorldHost::facing_set`), `GetUnitFacing` answers it
for the rest of the dispatch (`WorldHost::xy`), the write comes back as [`Effect::Facing`], the
episode keeps it (`EpisodeState::spell_facings`) and `spell_world` presents it to the next dispatch,
so a body the script turned keeps facing that way. The `duration` argument is the engine's turn
interpolation, which the port does not animate - the write lands at once, the reading checkpoint 30
already recorded for a dummy. A body the script never wrote is unchanged: the geometry still aims the
attacking army at its target. `GetUnitFacing` of a dummy is untouched.

**What it moved.** `H08X` (`LWo` :19335) goes **200 -> 400**; `h09N` (`lgt` :58959) is 308 -> 308 and
its next stop is a body's `SetUnitX`, which stays refused.

### The measurement (probe `spell_cp36_report`)

* The 400-dispatch sample goes **179 -> 183** under `Caps::CP36`: `added = ["H08X", "H09C", "h09R",
  "h0CJ"]`, `dropped = []`. A handler the checkpoint-35 set holds cannot call one of these three
  natives without rolling back, so its path is byte-identical - which is why the additions were
  measured over the 93 handlers the previous set does not hold (the probe's `CP36_SHORT_ONLY` slice,
  deterministic like the whole run) and the full sample is re-measured by the pin itself on CI.
* The lane-tick pins moved honestly: `with_timers` 103 -> **106** (`H08X`, `h09R`, `h0CJ`; `H09C`
  starts no timer on that lane) and `with_buffs` 82 -> **83** (`h0CJ`'s `S8o` body casts its `B09B`
  frost armour on the row once its null-location branch runs). The pinned rollback map is unchanged -
  still exactly `h0A1`'s 44 `UnitAddAbility A04Q on a world unit`.
* [`LAYER_CAPS`] is `Caps::CP36` and [`SAMPLED_CLEAN`] the measured 183.
* Four new tests: the null creation (with a real point unchanged), the body's hide beside a kill
  that still refuses, the facing write read back and carried, and the static pin that no site reads a
  unit's visibility.
* Windows note: per the 2026-11-16 decision the self-hosted `Fast Test` runner is reserved for the
  training lane; every measurement and the final gate in this checkpoint ran on the Ubuntu `CI`
  workflow alone.

### Inside an episode

* An effect dummy whose slot was never written exists at the origin instead of destroying the
  dispatch, so the map's own presentation machines run their whole phase ladder.
* A body the map turns toward a spell keeps that facing for the next dispatch, and a body it hides
  behaves exactly as before - the port has no visibility to lose.

### Residuals recorded

* The engine's fallback point for a null location is "the centre of the map", and the port answers
  the origin (§1). A dispatch that read the position of a dummy created this way would see the
  difference; none in the sample does.
* The kit clusters this checkpoint did **not** open, and why:
  * `dummy <type> carries abilities` (30 types). Dumping each type's kit from `war3map.w3u`/`w3a`
    shows they are almost all **cast kits**, not stat-free kits: `e099` carries `A097` (an `AHbz`
    Blizzard, `Hbz1` 2), `e023` an `AOcl` chain lightning (`Ocl1` 6,000), `e00U` an `AEfk` fan of
    knives (`Efk1` 10,000), `e0FY` an `ANst` stampede the script orders at :65608, `h0CG`/`h056` an
    `AHpx` phoenix. Two carry an **aura** (`e05Q`'s `A05Y` and `e03D`'s `A0GU` are `AHad` devotion
    auras at -10 and -18 armour): admitting the creation without modelling the aura would silently
    drop a real armour change, which is the one thing a dummy admission must never do. The rest are
    split by whether the dummy can act on its own at all - a `hrif` child with no `uaen 0` keeps its
    weapon and auto-acquires (the reason `spell_inert` demands attacks off), so `h07G`, `h088`,
    `h04O`, `h086`, `h06N`, `h06O`, `h05J` and `h0CD` are refused on that ground, not on the kit's.
    Opening them needs a cast model per base (the shape checkpoints 30 and 35 took one at a time).
  * `UnitAddAbility <base> on a dummy` (21 bases). The sites are the cast-kit pattern itself -
    `Ldt` :19489-:19493 creates `h0465`, adds `A086`, gives it a timed life and orders
    `forkedlightning` - so admitting the write alone only moves the rollback to the order, and the
    row's own payload is unmodelled either way.
  * `SetUnitX`/`SetUnitY` of a world body: the map's sites teleport the body it attacks with (`rTt`
    :68545-:68546 moves the attacker 300 units to a random angle; `vFo` :37719 moves a lane body),
    which is the episode's geometry, not a presentation value. A carried write would fight the lane
    model, so it stays refused.
  * `KillUnit` of a world body (`rTt` :68534). Killing a body is a life write the episode's death
    handling would have to own for the army, the lane and the stage alike; `Effect::Life` exists for
    a lane row only, and the port has no army-death path to route it through.
  * `UnitAddAbility A04Q on a world unit` (5 handlers), `UnitAddAbility A04N on a world unit`,
    `SetUnitAbilityLevel AIsr`, `BlzGetUnitArmor`, `CreateTextTag`, `IsUnitType 17`,
    `dreadlordinferno out of range`, `thunderbolt damage`, `carrionswarm damage` and
    `UnitCountBuffsEx` keep the reasons checkpoints 30, 32, 34 and 35 recorded.

## Checkpoint 37 (2026-11-16): a body the script moves, and the rows a lane row stacks

### The levers this batch was aimed at

Checkpoint 36 closed with three named blockers: `SetUnitX`/`SetUnitY` of a world body (which it had
refused with "a carried write would fight the lane model"), the 30 dummy cast kits with their 21
`UnitAddAbility <base> on a dummy` bases, and `UnitAddAbility A04Q`/`KillUnit` of a world unit. This
checkpoint takes the first and the third where a citation closes them, and records what the second
still needs.

### 1. `SetUnitX` / `SetUnitY` of an **army body**: the write is motion, and the split is by body

**What the engine does.** common.j :16905/:16920: "This is a low level call and ignores all pathing" -
the unit is *at* the new point for every later read, and its own walk continues from there.

**What the map does with it.** The script holds 137 `SetUnitX`/`SetUnitY` calls, nearly all in the
`KR`/`ZR` effect machines, whose slot 0 is the unit the machine animates. The sites the sample
actually reaches move the attacker: `cFo` :37719-:37720 steps it to a point 200 units behind its
target (`jBF(as,2,PolarProjectionBJ(loc_1,-200.,GetRandomReal(0.,360.)))`, :37718), `OZt` :22994-:22995
walks it 15 units + `YR..+1`/7.25 along a heading on every phase, `cgo` :38081-:38082 and
:38095-:38096 do the same at 300, and `rTt` :68534-:68535 ("the boss's flicker") moves it 300 units
off its target and then re-orders the attack (`IssueTargetOrderById(JTt,OrderId("attack"),hTt)`,
:68540). None of them is presentation: the body really stands somewhere else afterwards.

**What the port claims.** Under `Caps::body_motion` the write lands where the port holds a two-number
coordinate - an **army body**'s station (`crate::unit::Attacker::position`, the point `spell_world`
presents and the point its walk continues from) - and comes back as [`Effect::Position`]; the episode
moves that station, so the next dispatch presents and reads the body where the script put it. The
other coordinate of the pair is the body's *current* one, which may itself be a write earlier in the
same dispatch (`cFo` writes X at :37719 and Y at :37720).

**What it does not claim.** A **lane row**'s position is a one-number track (`LaneRow::position` ->
`pos_at`), so an arbitrary (x, y) has no representation there, and recovering track coordinate from a
point is a guess; the **stage body** stands at the layer's own stage point. Both keep refusing, and
each refusal names the body so the census can tell the three cases apart. The two handlers the census
still shows are exactly that case: `H090` (`xpF` :77495) and `h02U` (`wAF` :74534) are the same
machine family, and their timer moves the *victim* - `wAF` reads `GetUnitPropWindow(eAF)` of
`eAF=GetTriggerUnit()` (the lane row) at :74553 and runs `TriggerExecute(gS)` (:74560), whose machine
nudges that row. 54 of 400 dispatches each stay rolled back there.

**What it moved.** `h09N` (`lgt` :58959) **308 -> 400**, `h09W` (`Ogo` :23368) **396 -> 400**,
`h0A2` (`X3o` :32699) **368 -> 400** and `h0CB` (`vFo` :73681) **0 -> 400** (with §2's facing call);
`h06H` (`rTt` :68504) moves off the write to `IssueTargetOrder attack to a world unit` and the
`KillUnit` of its own mana-20 branch (below), and `h057` (`AiF` :6263) - whose `SetUnitX` was already
an army body's - moves to `SetUnitLookAt`.

### 2. `BlzSetUnitFacingEx`, and the `SetUnitLookAt`/`ResetUnitLookAt` pair: two presentation natives

`cFo` writes the attacker's facing one line after moving it (`BlzSetUnitFacingEx`, :37721 and :37734),
`vUo` does the same (:73960), and two machines aim a bone at a target (`SetUnitLookAt`, :54712,
:68364) and later unlock it (`ResetUnitLookAt`, :54724, :68384).

* common.j :28738 `BlzSetUnitFacingEx` - "Same as `SetUnitFacing`, but turns the unit around
  immediately" (:16945). That is exactly the write checkpoint 36 carries: the value answers the rest
  of the dispatch, comes back as [`Effect::Facing`], and the episode presents it. A dummy's facing is
  the VM's own value, as before. No turn interpolation is claimed (`Ex` has none to interpolate).
* common.j :17447 `SetUnitLookAt` / :17456 `ResetUnitLookAt` - a bone orientation whose own note is
  that it "is affected by animation speed and blend time". The port holds no bone state and the script
  holds no reader of one, so both are accepted and store nothing - the shape checkpoint 36's
  `ShowUnit` took.

**What it moved.** `h0CB`'s last 400 rollbacks were this pair (its 600-tick lane run still reaches a
`KillUnit` of the body it moved, see §4), and `h057` **200 -> 400**.

### 3. `A04N` / `A04O` / `A04Q` on a lane row: the ladders the shop's helpers stack

The map's armour-break and damage-taken writes are four copies of one helper - `LEt` (:5994,
`A04M`), `lEt` (:9948, `A04N`), `HEt` (:12234, `A04O`) and `OUt` (:8513, `A04Q`) - each of the shape
`if amount>0 and GetUnitAbilityLevel(u,row)==0 then UnitAddAbility(u,row) endif; SetUnitAbilityLevel(u,row,GetUnitAbilityLevel(u,row)+amount)`.
Every call site enumerates the attacker's enemies (`DuF` :9954, `CWo` :8519, `DsF` :9944), so the
body they land on is a lane row. What each row *is* is `war3map.w3a`:

| row | base | `alev` | ladder |
|-----|------|--------|--------|
| `A04M` | `AId1` | 76 | `Idef` 0, -1, ... -75 (checkpoint 12) |
| `A04N` | `AId1` | 11 | `Idef` 0, -3, ... -30 |
| `A04O` | `AId1` | 11 | `Idef` 0, -70, -75, ... -115 |
| `A04P` | `AId1` | 41 | `Idef` 0, -1, ... -40 |
| `A04R` | `AIsr` | 26 | `isr2` 0, -0.01, ... -0.25 |
| `A04Q` | `Aegr` | 41 | `Def1` 1.0 flat, `Def5` 0.75, 0.76, ... 1.15 |

`A04Q` is the row the **stage body** already carries (`story::a04q_damage_scale`, checkpoint 13): a
piercing hit is scaled by `Def1` and a spells/magic hit by `Def5`.

**What the port claims.** Under `Caps::lane_stacks` the write of any of the three rows this batch
admits (`A04N`, `A04O`, `A04Q`) lands as the level it is ([`Effect::Level`], kept per body key and
presented to the next dispatch), and the lane's damage model reads the rows' own numbers:

* armour = `row.armor + Idef(A04M, row.a04m) + Idef(A04N) + Idef(A04O) + Idef(A04P)`;
* a spells/magic hit is scaled by `A04Q`'s `Def5` at that level and by `1 + isr2(A04R)`;
* a piercing hit is scaled by `A04Q`'s `Def1` (1.0 at every level, i.e. no change).

The same batch therefore moves checkpoint 29's two residual rows (`A04P`'s ladder, `A04R`'s `isr2`)
into the model: they are the same shape of write, and leaving them out while reading `A04N`/`A04O`
would be a silent drop of the same number. `A11S` stays out deliberately: its row writes `Idef` only
at level 1 (= 0), so the *engine* row has no effect at all, and the `0.79+0.01*level` reading is the
map's own script arithmetic (`damage_scale`), which the abstract lane model already applies where the
script does.

**What it moved.** `h031` (`kWo` :56723) 370 -> 400, `h03X` (`gRo` :52948) 300 -> 400, `h05E` (`DBt`
:9015) 300 -> 400 (`A04Q`); `h07M`/`h0BW` (`Qko` :25346) and `h0AD` (`pko` :64648) 0 -> 400 (`A04O`);
`h09W` finishes as well (its last rollback was one `A04Q`). `h067` (`vUF` :73878) 274 -> 356 and
`h0AF` 275 -> 357, both now on the `h04O`/`h088` dummies their timers create.

### 4. `KillUnit` of a world body: still refused, with the sites named

The census names three handlers (`h06H`, `h088`, `h040`) and the sites are `rTt` :68515 - the mana-20
branch **kills the attacker it is animating** and spawns three units in its place - and the
`tso` helper (:5239-:5242, `ShowUnit(fIo,false)` then `KillUnit(fIo)`) called with the machine's own
slot 0 at :12481 and :12944. Every one of them kills an *army* body, and the port has no army-death
path: `Effect::Life` exists for a lane row, `spell_life` holds an army body's life value for a read,
but nothing removes a unit from `Army`, reports the death to the mask or runs the death handling the
map's own `EVENT_UNIT_DEATH` triggers would. Answering the call with a life of 0 would leave a dead
body in the army that keeps attacking - a lie in the other direction - so it stays refused until the
army's own death path exists. The 600-tick lane run of `h0CB` reaches the same refusal (290 of its
ticks), which is the honest place for that machine to stop after its move and its turn.

### The measurement (probe `spell_cp37_report`)

* The 400-dispatch sample goes **183 -> 194** under `Caps::CP37`: `added = ["h031", "h03X", "h057",
  "h05E", "h07M", "h09N", "h09W", "h0A2", "h0AD", "h0BW", "h0CB"]`, `dropped = []`. The additions
  were measured over the 93 handlers the checkpoint-36 set does not hold (the probe's
  `CP37_SHORT_ONLY` slice, deterministic like the whole run) and attributed one answer at a time
  (`CP37_ATTR`): the body's move finishes `h09N`, `h09W`, `h0A2` and `h0CB`; the three stack rows
  finish `h031`, `h03X`, `h05E`, `h07M`, `h0AD` and `h0BW`; the facing/bone pair finishes `h057` and
  `h0CB`. The full sample is re-measured by the pin itself on CI.
* The lane-tick pins moved honestly: `with_timers` 106 -> **115** and `with_buffs` 83 -> **91**. The
  pinned rollback map changed in both directions: `h0A1`'s 44 `UnitAddAbility A04Q on a world unit`
  are gone (the write is admitted), and two deeper stops appear in their place - `h0AD`'s 45
  `IssueTargetOrder innerfire on an ability the port does not model` (:64675, an `Ainf` row) and
  `h0CB`'s 290 `KillUnit of a world unit` (its machine's last act).
* [`LAYER_CAPS`] is `Caps::CP37` and [`SAMPLED_CLEAN`] the measured 194.
* Four new tests: the body's move (with the lane and stage refusals and a dummy unchanged), the
  immediate turn with the bone-look pair, the three stack rows' levels and ladders against
  `war3map.w3a`, and the episode side (a moved station presented to the next dispatch, the two
  armour ladders raising a hit, `Def5` 0.75 at `A04Q` level 1 against `Def1` 1.0 for a piercing one).
* Windows note: per the 2026-11-16 decision the self-hosted `Fast Test` runner is reserved for the
  training lane; every measurement and the final gate in this checkpoint ran on the Ubuntu `CI`
  workflow alone.

### Inside an episode

* A hero whose spell steps it 200-300 units off its target really is there for the next dispatch: the
  range tests and the stored points its machine computes answer from the new station, and the army
  walks on from it.
* A lane row the shop's helpers stack takes 3 or 70 more armour break per stack and 1% more magic
  damage per `A04Q` level - the same numbers the stage body's `Def5` already carried.

### Residuals recorded

* A **lane row** moved by `SetUnitX`/`SetUnitY` stays refused (2 handlers, 54 of 400 dispatches
  each): the row's coordinate is the lane's one-number track, and a point-to-track conversion is not
  cited. A **stage body**'s write stays refused for the same reason (it stands at the layer's point);
  no site reaches one.
* `KillUnit`/`RemoveUnit` of a world body keeps refusing (§4): the army has no death path.
  `IssueTargetOrder(body,"attack",u)` - `rTt` :68540's re-order after its move - keeps refusing too:
  checkpoint 26 admits only `holdposition`, and the port models no per-body chase to record.
* The dummy kits (30 types) and the runtime `UnitAddAbility <base> on a dummy` writes (21 bases) keep
  checkpoint 36's reason: each is a cast kit whose payload needs a cast model per base. This batch's
  new census shows how deep they now run - `h067`'s timer stops on `h04O`/`h088` (an `ANab`/`AHad`
  kit), `h0CI` on an `A0H9` write - and the next batch should take one base the way checkpoint 35 took
  `AHtb`.

## Checkpoint 38 (2026-11-16): a buff count, floating text, and the `AHad` armour aura

### The levers this batch was aimed at

Checkpoint 37 closed at 194 of 272 and named the dummy kits (30 types) and the runtime
`UnitAddAbility <base> on a dummy` writes (21 bases) as the next batch, suggesting one base be taken
the way checkpoint 35 took `AHtb`. Re-reading the checkpoint-37 census with that in view split the
78 remaining handlers in two: the **kits whose machines also order the row** (create the dummy, then
`Issue*Order` the row at it - `purge` at `:78603`, `blizzard` at `:72136`, `fanofknives` at `:62942`)
and the ones where the row is only *carried*. Admitting a base as an order-only row moves the first
group's stop from the creation to the order and finishes none of them, so this batch took the
carried rows that actually land something, plus three gaps of the port's own that the same census
named.

### 1. `UnitCountBuffsEx`: the count of a body's buffs, and nothing else

**What the engine does.** common.j :18888 declares
`UnitCountBuffsEx(unit, removePositive, removeNegative, magic, physical, timedLife, aura, autoDispel)`
and its own note (:18873-:18882) is the answer's definition: a `SELECT COUNT(*)` over the unit's
buffs on those criteria. The two polarity parameters are **filters**, not a removal - `@bug` :18884
records that "the criteria work differently than in `UnitRemoveBuffsEx`", which is the call that
takes buffs off. The map reaches it through Blizzard.j :8685-:8692, whose body passes
`UnitCountBuffsEx(u, bPos, bNeg, bMagic, bPhys, bTLife, bAura, false)`, and its one call site is
`Y4o` :33422: `UnitCountBuffsExBJ(bj_BUFF_POLARITY_EITHER, bj_BUFF_RESIST_EITHER, G4o, true, true)`
- "both polarities, both resist classes, timed-life and aura included" - scaling a hit by
`500000 + 50000 * count`.

**What the port claims.** The count reads the buffs the episode holds for that body
(`EpisodeState::spell_buffs`, presented per world key), so every criterion the map's own arguments
pass is a criterion the port can evaluate:

* polarity: `both false` includes everything (:18857) and `both true` does too, so the word only
  narrows when exactly one is set;
* magic/physical: `both false` includes everything, `magic` alone keeps only magical buffs,
  `physical` alone only physical ones and `both true` includes nothing (:18859-:18863). Every buff
  the port lands is a dummy cast's, i.e. magical, so `physical` without `magic` counts 0;
* timed life / aura: the port's buffs are neither, and both `true`/`false` on those words includes
  or excludes exactly that class, so no counted buff moves either way;
* `autoDispel` is the one narrowing the port cannot evaluate (it holds no dispel classification of
  a buff), and a call that sets it rolls back instead of guessing.

**What it moved.** `H092` (`Y4o` :33365) **0 -> 400** and `H094` (`bso` :37457) **0 -> 400**. `H0CO`
(`dEo` :38823) goes **0 -> 392** and now stops on the `h0CP` dummy its machine creates - the depth
shape every checkpoint since 25 recorded.

### 2. The floating-text family: the client's own drawing

common.j :15110 `CreateTextTag` makes the tag and :15124-:15224 are its writes - text, position,
unit, colour, velocity, visibility, suspend, permanence, age, lifespan, fade point - with :15237
`DestroyTextTag` taking it away. The script uses the whole family (45 creations, 38 `SetTextTagText`,
33 `SetTextTagVisibility`, 30 `SetTextTagPos`, 27 `SetTextTagColor`), and common.j declares **no**
reader of any of it: there is no `GetTextTag*` native at all. So the creation answers a handle and
every write is accepted and stores nothing - the shape checkpoint 23's camera-noise and
`QueueUnitAnimation` answers took, and the reason `Caps::text_tag` is one field with the answer
`Caps::presentation`'s.

**What it moved.** `h09O` (`WEF` :31846) **300 -> 400**; its remaining 100 dispatches were the
`CreateTextTag` of a damage number.

### 3. `AHad` on a dummy: the armour aura the map's carriers stand in a lane with

**What the engine holds.** CASC 3.0.1.24371 `AbilityData.slk` comment "Paladin - Devotion Aura"
(`scratch/cp31/AbilityData.slk`): the row's payload is `Had1`, the armour its side gains or, negative,
its enemies lose, inside `aare` for whatever `atar` names. The map defines five rows and all five are
the negative shape - `A0GN` -15 at `aare` 600, `A0H9` -20 at 450, `A0GU` -18 at 600, `A05Y` -10 at
450, `A0DF` -11 at 850, each `atar` `air,enemies,ground`. Its carriers are the effect dummies
`e03D` (`A0GU`), `e05Q` (`A05Y`) and `h076` (`A0DF`), and two machines write the row onto an `h0F5`
carrier they then give a timed life - `p6o` :64066 `UnitAddAbility(x6o,A0GN)` with
`UnitApplyTimedLife(...,3.)` (:64068) and `SVo` :27581 `A0H9` - which is exactly the shape
checkpoint 31's `AOae` carriers have.

**What the port claims.** It is the *third* kind of dummy aura and the same area model: an `AuraSpec`
gains an `armor` channel (`Had1`, 0 on every `AOae` row), `WorldHost::collect_auras` carries it into
the `AuraSource` beside the movement slow, and `EpisodeState::spell_aura_armor` sums it for whatever
point is inside a live carrier's radius. The delta lands where the port computes a **lane row's**
armour: the army's auto-attack (`RoundCombat`, beside the army's own `AHad` term) and a dispatch's
spell damage (`RoundCombat::spell_apply`, the checkpoint-37 ladder sum). A body inside a -15 aura
therefore takes the hit at 15 less armour, which is the number the map put the carrier there for.

**What it does not claim.** The stage body has no point in the port ("a stage body has no distance in
this port", the checkpoint-11 note on the same armour read), so an aura cannot be measured against it
and none is. An army unit's own armour is not a number the port holds either: the aura's negative
rows are the enemy's debuff, and the only bodies the port charges armour to are lane rows. A row whose
`atar` does not name enemies, or whose `Had1` is 0, stays out of the table.

**What it moved.** `h03N` (`p6o` :64034) **200 -> 400** and `h0CI` (`SVo` :27581) **340 -> 400**, the
two `UnitAddAbility A0GN`/`A0H9` writes. `h03W` (`GhF` :13955) stays at 200 for a different reason
than before: its `e03D` is now a dummy the port may place (its two rows are an `AUin` cast and this
aura), but the machine creates that carrier with **no** timed life, so its 200 rollbacks are
`aura A0GU on a dummy with no timed life` - checkpoint 31's rule that an unbounded area is refused
rather than invented, the same one `h00P`/`h02P` keep.

### 4. `UNIT_TYPE_SAPPER`: a `utyp` word the table was missing

common.j :4687 `UNIT_TYPE_SAPPER = ConvertUnitType(17)`. The map writes the word on 56 of its 1,408
types (`war3map.w3u` `utyp`: mechanical 869, giant 341, sapper 56, ancient 31, undead 9 - five words,
four of which the `IsUnitType` table already answered), and `mJF`'s machine (:60532) tests it before
its mana-200 branch. `IsUnitType` answers a `utyp` word from the class set the world already presents
(`MapData::spell_classes`), so this is one table entry, not a native.

**What it moved.** `H0AA` (`mJF` :60532) **200 -> 400**.

### The measurement (probe `spell_cp38_report`)

* The 400-dispatch sample goes **194 -> 200** under `Caps::CP38`: `added = ["H092", "H094", "H0AA",
  "h03N", "h09O", "h0CI"]`, `dropped = []`. The additions were measured over the 78 handlers the
  checkpoint-37 set does not hold and attributed one answer at a time (`CP38_ATTR`): the buff count
  finishes `H092` and `H094`, the text tags `h09O`, the armour aura `h03N` and `h0CI`, and
  `UNIT_TYPE_SAPPER` `H0AA`. The full sample is re-measured by the pin itself on CI.
* The lane-tick pins moved honestly: `with_timers` 115 -> **118** and `with_buffs` 91 -> **94**
  (`H092`, `H094` and `h0CI` dispatch and start a timer on that lane; `h03N`, `h09O` and `H0AA` run
  no timer there).
* [`LAYER_CAPS`] is `Caps::CP38` and [`SAMPLED_CLEAN`] the measured 200.
* Five new tests: the `AHad` carrier's area (with the checkpoint-37 refusal of the same write), the
  buff count's polarity/magic-physical criteria with the no-removal check and the `autoDispel`
  rollback, the text-tag family as presentation (and its refusal under checkpoint 37), the `sapper`
  word against the map's own 56 types, and the episode side (a -15 aura inside the radius making the
  same hit land harder, and the plain hit again past the timed life).
* Windows note: per the 2026-11-16 decision the self-hosted `Fast Test` runner is reserved for the
  training lane; every measurement and the final gate in this checkpoint ran on the Ubuntu `CI`
  workflow alone.

### Inside an episode

* A body standing in an `AHad` carrier's field takes every hit at that much less armour for the
  carrier's timed life - the map's own reason for placing it (`p6o`'s second branch does it once per
  target it hits).
* A machine that scales a hit by the attacker's buff count now reads the count the port holds, so a
  body carrying a stun, a frost armour and a slow takes the `500000 + 50000*3` version.

### Residuals recorded

* The dummy kits (30 types) and the runtime `UnitAddAbility <base> on a dummy` writes (21 bases) keep
  checkpoint 36's reason for the **active** rows, and this batch's census shows exactly why: each of
  those machines creates the dummy and then orders it (`purge` :78603, `blizzard` :72136,
  `fanofknives` :62942), so admitting the row only moves the stop to the order. What is left on that
  list are the payloads with no model at all - `ANab` (Acid Bomb), `ACpa` (Parasite), `Apxf` (Phoenix
  Fire), `AHpx`, `Agho`, `AIsx`/`AIcb` (item stat rows on an *armed* `hrif` child the port will not
  place).
* `IssuePointOrderByIdLoc` has **no arm** - the by-id decoder covers `IssuePointOrderById`, whose
  point arrives as two reals, but not the `Loc` variant. Three handlers stop there (`h00R` :26269,
  `h029` :55348, `h04B` :11827), and two of the three then order a `carrionswarm`. That is a gap of
  the port's, not a refusal the map earned, and it is the next batch's cheapest answer.
* A **lane row** moved by `SetUnitX`/`SetUnitY` (`H090`, `h02U`, 54 dispatches each),
  `KillUnit`/`RemoveUnit` of an army body (`h040`, `h088`, `h06H`), `IssueTargetOrder attack` on one
  (`h06H`), `BlzGetUnitArmor` (`h0C2`), `SetUnitAbilityLevel AIsr` of a world unit (`h021`),
  `CreateUnit... of a null location` in the `e03T`/`e05S` kits, and the three cast payloads the port
  refuses by design (`thunderbolt damage`, `carrionswarm damage`, `dreadlordinferno out of range`)
  keep the reasons checkpoints 35-37 recorded.
* `UnitCountBuffsEx` with `autoDispel` true refuses: the port holds no dispel classification of the
  buffs it lands, and common.j's note (:18881) makes that word a filter rather than a count of one
  class.
* The `UNIT_TYPE_*` table is a table, not a native (the shape checkpoint 30 recorded for the ability
  tables): the `sapper` entry answers under **every** configuration, so the checkpoint-37 column of
  the same probe no longer reads 194 but **195** - the pin plus `H0AA`, which is the one handler that
  entry finishes with the field off. The two columns were measured together in the same run, and the
  five `Caps`-gated answers are exactly the 195 -> 200 gap.

## Checkpoint 39 (2026-11-16): the by-id location order, an aura that has no timed life, and the actives a kit only carries

### The levers this batch was aimed at, and what the census answered

Checkpoint 38 closed at 200 of 272 and named "`IssuePointOrderByIdLoc` has **no** arm" as the next
batch's cheapest answer, expecting three handlers (`h00R` :26269, `h029` :55348, `h04B` :11827).
The census first, and it said something the expectation did not: **all three stop there because of a
row that deals damage**, not because the native is missing for its own sake. Decoding the id moves
each of them one step - `h00R` and `h04B` order `carrionswarm` on a `h0F5` dummy carrying `A08D`
(`AUcs`, `Ucs1` 600), `h029`'s `e01J` carries `A0TP` (`Ucs1` 6000) - so the three land on
`carrionswarm damage`, the wave model checkpoints 35-38 refused to invent because the wave's
corridor geometry and its damage typing have no registered engine source. The decode is still the
right thing to have (a gap of the port's, not a refusal the map earned) but it finishes nothing, and
this note says so rather than claiming three.

The second read of the same census found the batch's real levers: the `aura <row> on a dummy with no
timed life` refusals (3 handlers), and a dummy-kit class the port had been refusing wholesale - the
**actives a kit only carries** (14 bases, 15 kit types), which checkpoint 32's rule already covers.

### 1. `IssuePointOrderByIdLoc`: the fourth by-id form

common.j declares four by-id order natives that differ only in how the target travels - an id plus a
unit (:19103 `IssueTargetOrderById`), an id plus two reals (:19083 `IssuePointOrderById`), an id plus
a **location** (:19093 `IssuePointOrderByIdLoc`) and an id alone (:19053 `IssueImmediateOrderById`).
Checkpoint 25's decoder covered the three that existed in the census then; the `Loc` form fell
through to the bare-native refusal, which is why the census counts it as a native name rather than a
reason.

**What the port claims.** The id is decoded by the same lookup (the six registered engine orders from
`order_name`, every other id from the script's own literals in `order_names`) and the decoded name
runs the **string** form's path - `IssuePointOrderLoc`, whose point arm `WorldHost::carrion_wave` and
`WorldHost::inferno` already read a location handle from. Nothing new is modelled: this is a widening
of the decoder, the shape checkpoints 26, 27, 31 and 36 used, and it is behind its own
[`Caps::point_order_loc`] so the checkpoint-38 column keeps the bare-name refusal.

**What it moved.** Nothing finished, and the note above says why: `h00R` (`RLo` :26259) 360 -> 360,
`h029` (`ioF` :55337) 360 -> 360 and `h04B` (`FFF` :11827) 192 -> 192, their stop now the
`carrionswarm damage` of the row their machine orders. One handler's message moved without a count
change: the `CFI`-shaped sites at `:7957`-`:7993` order `move` on a dummy, which is still the
`IssuePointOrderLoc move to a dummy` refusal (a dummy's walk is not modelled).

### 2. An aura whose carrier has no timed life: the engine's bound is the carrier

Checkpoints 31 and 38 refused `aura <row> on a dummy with no timed life` as "an unbounded area ...
invented". Re-read against the engine, that is not what the map says: an aura is a **property of the
unit that carries it** (common.j :27058 `BlzUnitEnableAuras` is the same per-unit switch; the port's
own checkpoint-31 note already models it as "the engine re-applies the aura to whatever is inside
`aare` while the carrier lives"), and the map's carriers are `h0F5`/effect dummies that it gives a
timed life only when it wants them to end. A carrier with **no** timed life is a carrier the map
leaves standing - so the aura's expiry is the carrier's own life, and for a dummy the port created
and never expires that is the episode's whole horizon. `until = f64::INFINITY` states exactly that;
no duration, radius or channel is guessed.

**What it moved.** `h00P` (`OYo` :22944) **360 -> 400**, `h02P` (`oYo` :63024) **0 -> 400** and
`h03W` (`GhF` :13955) **200 -> 400**, the three handlers that create such a carrier (`e00K` `A089`,
`e03Y` `A045`, `e03D` `A0GU`; `:22944`/`:63024`/`:13955` are the creations, none of them ever
removes or kills the carrier).

**What it does not claim.** A carrier the script **takes away later** (`RemoveUnit`/`KillUnit` after
the aura was read) would keep its area in the port, because the episode keeps what a dispatch emitted
(`EpisodeState::spell_auras`) and does not re-derive it. None of the three handlers above removes its
carrier - the creation is the whole life the map gives it - so no sampled path reaches the residual,
which is recorded here rather than modelled.

### 3. The actives a dummy kit only carries: fourteen bases, fifteen types

Checkpoint 32's rule is that "a unit carrying an active does nothing until it is ordered", and that an
order naming such a row is **refused** rather than answered `false` (which would tell the script a
cast happened). It admitted four bases that way (`AHtb`, `AUcs`, `Ainf`, `Arej`) and the census shows
the rest of the same class: fifteen `ewsp` kit types whose whole kit is one active the port does not
model, each with the script's own order site to name it -

| base | order | script site | kit types |
|---|---|---|---|
| `ANst` | `stampede` | `:65608`, `:10278` | `e0FY` |
| `ACpa` | `parasite` | (unit-target; payload is its `ipmu` spawn) | `e03T` |
| `AOcl` | `chainlightning` | `:15876` | `e023` |
| `AEfk` | `fanofknives` | `:76969` | `e00U` |
| `AHbz` | `blizzard` | `:72136`, `:20671`, `:20677` | (`e099` stays out: its second row is a stat row) |
| `Aprg` | `purge` | `:78603` | `e051`, `e05S`, `e05T` |
| `Acht` | `howlofterror` | `:32857` | `e05N` |
| `ANab` | `acidbomb` | `:9067` | `e05P`, `e05Q` |
| `Afae` | `faeriefire` | `:55423` | `e0LE` |
| `Aroa` | `roar` | `:36369` | `e050` |
| `ANcs` | `clusterrockets` | `:57070` | (`A000`, `A0TZ` runtime writes) |
| `Asds` | `selfdestruct` | `:5982` | `h06O` |
| `Aimp` | `impale` | (stock Crypt Lord active) | `h05D` |
| `ANsi` | `silence` | `:35582` | `e0MC` |

Each row's own `aord` wins over the base's order string when it writes one
([`MapData::spell_order_only_rows`]), so a row that names its order is refused on the name the script
actually uses.

**What stays out, and why.** A row that acts **without** an order is not order-only: `Apxf` (Phoenix
Fire) fires by itself (`e01C`), `AIsx`/`AIcb`/`AId1` write a stat the moment the unit is created
(`h07F`, `h0CD`, `h0BH`, `h04O`, `h088`), and the armed `hrif` children (`h077`, `h078`, `h079`,
`h0A9`, `h056`, `h05J`, `h0CP`, `h086`) fight with their own auto-attack - placing one would drop a
damage term the port does not model at all. A row whose base the map's `war3map.w3a` does not define
(`Agho` on `h085`/`h0A9`/`h086`) cannot be classified and keeps refusing. The classes are asserted in
`spell::tests::every_admitted_active_row_names_the_order_its_script_write_uses`.

**What it moved.** `h01M` (`lFo` :58562) **0 -> 400** (`e023`'s alone-row). It is a table entry, not a
`Caps` field, so it answers under every configuration and the checkpoint-38 column of the same probe
reads **201** rather than 200. The rest of the class moves *deeper* rather than finishing, which is
the honest shape: `h02N` (`puo` :65014) 0 -> 0 now stops on the `h05D` dummy its timer creates,
`h08R` (`gTo` :52999) 0 -> 200 on `e0MC`, and five handlers stop on `IssueTargetOrder purge on an
ability the port does not model` (`h02V`, `h03C`, `h04J`, `h0C9`, ...) instead of on the dummy's
creation. `e03T` and `e051` (which two checkpoints recorded as refused types) are placed now.

### The measurement (probe `spell_cp39_report`)

* The 400-dispatch sample goes **200 -> 204** under `Caps::CP39`: `added = ["h00P", "h01M", "h02P",
  "h03W"]`, `dropped = []`. Three are `Caps::lasting_aura`, one is the order-only table.
* Nothing dropped, and the one candidate was re-sampled: `h08Q` (`Lit` :19645) is the only
  previously-clean handler whose reachable calls name a newly admitted order string, and its path
  never orders one (400 of 400 under `Caps::CP39`).
* The lane-tick pins are unchanged: `with_timers` 118 and `with_buffs` 94 - none of the four starts a
  timer or lands a buff on that lane.
* [`LAYER_CAPS`] is `Caps::CP39` and [`SAMPLED_CLEAN`] the measured 204.
* Three new tests: the by-id location order (the wave arm answers it, `move` keeps its refusal, and
  `Caps::CP38` keeps the bare-name refusal), the carrier with no timed life (`until` = infinity, and
  the checkpoint-38 refusal), and the admitted actives (each row's order name, the stat rows'
  exclusion, the placed `ewsp` kits and the refused armed children). Two existing expectations moved
  with the truth: `e03T`/`e051` are placed now, and `e05Q` comes in through the order-only table.

### Residuals recorded

* The wave's damage is now the stop for **six** handlers (`carrionswarm damage`), the largest single
  reason left. It stays refused: the corridor's geometry (`aare` width widening to `Ucs4` over `Ucs3`)
  and an ability's damage typing have no registered engine source, and guessing either would move
  every lane number that follows it.
* An ability's own damage is still refused for `thunderbolt damage` (2), `firebolt damage` (1) and
  `dreadlordinferno out of range` (3, where the engine walks the unit into range and casts later).
* `KillUnit` of a world body (4 handlers) is a death the episode owns, not the spell layer: the two
  sites that reach it kill the carrying body itself (`h088`, `h06H`) or an `o00I` structure (`h040`,
  394 of 400 - six rollbacks from finishing).
* `BlzGetUnitArmor` (`h0C2`, 112) reads an **army** body's armour, which the port does not hold (the
  episode's armour terms are the lane row's and the `AHad`/`AOae` auras), and `SetUnitAbilityLevel
  AIsr` of a world body (`h021`, 52) would level a stock row whose `isr2` numbers the map does not
  carry.
* `SetUnitX` of a lane body (`H090`, `h02U`, 54 each) stays refused: a lane row walks a one-number
  track, so an arbitrary (x, y) would have to be guessed back into it.
* The armed `hrif` children (12 kit types) and the stat-row kits (`AIsx`/`AIcb`/`AId1`) stay out for
  the reasons section 3 lists, and `e099` stays out because its kit is an active **plus** a stat row -
  a mixed kit is admitted only when every row is one of the admitted classes.

## Checkpoint 40 (2026-11-16): an ability's own damage, and the wave's channel

### The levers this batch was aimed at, and what the census answered

Checkpoint 39 named three groups for this batch: the `thunderbolt`/`firebolt` damage and
`dreadlordinferno out of range` (6 candidates), the `carrionswarm` wave (6), and the armed `hrif`
children (12). The census first, and it said the three groups are **one wall with two faces**: every
candidate in them stops because the port cannot state what an *engine* ability's damage does - which
attack type and damage type it is applied with, and for the wave, what shape its channel is. The
`hrif` children's face is a different one (an auto-attack model the port has no terms for) and is
left standing, with the reason recorded below.

Both faces of the first wall now have a registered source
(`docs/engine-external-evidence.md` `engine-external:ability-damage-type` and
`engine-external:carrion-wave`), so the batch lands the bolts and the wave. `dreadlordinferno out of
range` is **not** one of them and stays refused: it is the engine's "walk the caster into range and
cast later", which needs a body's walk, not a damage typing.

### 1. An ability's damage: the bolt that carries it

`common.j` itself names the two halves: "Spell-damage is `ATTACK_TYPE_NORMAL`" (:27294) and "Regular
attack is `DAMAGE_TYPE_NORMAL`" (:27304). The per-base damage types and the fact that a `w3a` row
cannot choose one come from Hive 316271; the order of operations and "only a Normal Physical damage
type takes Defence Value" from Hive 279673. The port takes exactly one thing from it -
`episode::spell_damage`'s existing pipeline with `attack` 0 and a `damage` that is not 4 - so
`thunderbolt` and `firebolt` rows that carry `Htb1` land it through [`Effect::Damage`] instead of
refusing:

* `Awfb` carries `Fire` (common.j :2278), `AHtb` `Sonic` (:2313), the two the Hive table names for
  those bases; the pipeline only asks whether the damage type is `DAMAGE_TYPE_NORMAL`, so the exact
  column costs nothing and is what the record states (`CastKind::ability_damage_type`).
* What the port still does not schedule is the bolt's **flight**: the stun lands at `now + travel`
  (`Buff::from`, the shape checkpoint 35 set) and the damage lands with the dispatch. On this map
  the difference is at most `dist / amsp` under half a second on a hit that is already fatal to the
  row it lands on, and it is recorded rather than hidden.

**What it moved.** `h02M` (`sLt` :69630) **336 -> 400**, `h03R` (`OJF` :22481) **184 -> 400** (both
`thunderbolt damage`) and `h04C` (`f9o` :51439) **200 -> 400** (`firebolt damage`). The `AHtb` rows
that carry it are `A0EQ` 10000, `A0DR` 1.0, `A0MO` 1.0 and `A0DT`/`A0BS` at the base's 100;
`Awfb`'s are `A0SW` 5000, `A07W` 22500 and `A11H`/`A071` 1.0. Every zero-damage row the port already
answered is unchanged.

### 2. The `AUcs` wave: the corridor and its four numbers

The 1.31 hints name the fields (`ABILITY_RLF_DAMAGE_UCS1`, `MAX_DAMAGE_UCS2`, `DISTANCE_UCS3`,
`FINAL_AREA_UCS4`), the CASC row fills the ones the map leaves alone (100 wide, 800 long, 300 at the
tail, 300 total for 4 hits), and Blizzard's own 2.0.3 patch note says what the two areas are: "area
of effect ... the initial width ... final area of effect ... the radius at the tail end". So the
wave is a corridor from the caster toward the ordered point, `Ucs3` long, its radius growing from
`aare` to `Ucs4`, and every body inside takes `Ucs1` **once**, bounded by `Ucs2`.

Two things this batch had to decide, and both are stated rather than assumed:

* **the aim when the ordered point is the caster's own location.** Four of the map's six sites do
  exactly that (`y0t` :77800, `LXt` :19376, `RLo` :26269-:26269, `ioF` :55348): they create the dummy
  with `GetUnitFacing(attacker)` and then order the wave at the dummy's own point. The engine takes
  the caster's facing there (Hive 301397, a mapper's own report of the same shape), which is the
  number the script itself wrote - so the port takes it, and the record also holds the contrary
  report for a *portrait* cast (Hive 227832).
* **the bound that bites.** A wave whose hits would exceed `Ucs2` is refused. What the engine does at
  that point (truncate the last hit, or stop) is not registered; no map row's bound can bite (they
  are 70,000,000 against at most 8,000 a hit), so the branch is unreachable on this map and stated
  for a future one.

**What it moved.** `h01J` (`JEt` :16795) **340 -> 400** and `h023` (`mko` :61087) **344 -> 400**
(their dummy casts at the body it attacks), and `h00A` (`y0t` :77790), `h00M` (`LXt` :19366),
`h00R` (`RLo` :26259) and `h029` (`ioF` :55337) **360 -> 400** each (the facing shape). The six
`carrionswarm` handlers checkpoint 39 recorded as the largest single reason left are gone.

### 3. The stat-free `AId1` row in a mixed kit

Checkpoint 34 admitted a kit whose rows are **all** stat-free `AId1` rows; checkpoint 39 admitted a
kit of order-only actives. `e099` is neither: its kit is `A097` (an `AHbz` Blizzard) plus `A0ZQ` (an
`AId1` whose every level writes `Idef` 0 and the attachment art the dummy hangs on itself). A
stat-free row is inert wherever it sits - it changes no number the port holds - so
`MapData::spell_order_only_kits` now accepts one beside an admitted active. `e099` is placed instead
of refused, and its `blizzard` order (which the port refuses) is what stops `H08B`/`H08V` now.

**What it moved.** No count: the two handlers that create `e099` moved from its creation
(0 of 400) to its order (0 of 400). The same rule places `o032`, `o031`, `o02E`, `h089`, `h06P`,
`e09A` and `e08B`, none of which a sampled handler creates.

### The measurement (probe `spell_cp40_report`)

* The 400-dispatch sample goes **204 -> 213** under `Caps::CP40`: `added = ["h00A", "h00M", "h00R",
  "h029", "h01J", "h023", "h02M", "h03R", "h04C"]`, `dropped = []`.
* Nothing dropped, by construction and by check: both widenings can only *admit* (a bolt's damage, a
  wave's sweep, a kit's creation), and no previously-clean handler can reach a
  `thunderbolt`/`firebolt`/`carrionswarm` cast - checked over two call levels of the script's call
  graph - or create a kit the `AId1` rule adds.
* The lane-tick pins move with the truth: `with_timers` 118 -> 120 (`h02M`, `h03R` now reach their
  timers on that lane), `with_buffs` 94 -> 97 (`h02M`/`h03R`'s unnamed stun, `h04C`'s `B064`
  bloodlust), and the episode's rollback pin gains `h01J` 75 and `h023` 109
  (`carrionswarm out of range`: the episode presents a body at its own lane station while the row it
  attacks is drawn at `pos_at`, so the two can be farther apart than the cast's 1700 units).
* [`LAYER_CAPS`] is `Caps::CP40` and [`SAMPLED_CLEAN`] the measured 213.
* Two new tests: the bolt (`AHtb`'s damage lands as `ATTACK_TYPE_NORMAL`/`Sonic`, the checkpoint-39
  caps keep the checkpoint-35 refusal, and the two bases' damage types), and the wave (two bodies in
  the corridor, the channel's `Ucs3` length, the facing shape, and the checkpoint-39 refusal).

### Residuals recorded

* `dreadlordinferno out of range` (`h04A`, `h0AV`, `h06A`; 3 handlers, 200/200/222 of 400) is the
  engine walking the caster into range and casting later. It needs a body's walk, not a typing.
* The armed `hrif` children (12 kit types, `h076`-`h079`, `h056`, `h05J`, `h0A9`, `h0CP`, `h086`,
  `h04O`, `h088`, `h05D`, `h0CD`, `h06O`, `h08H`, `h06N`, `h07F`, `h085`, `h07G`) still refuse at
  their creation: their payload is their own auto-attack (`ua1b` 30,000-250,000 damage, `ua1c` a
  0.17-1.85 s cooldown, `uacq` 400-900), and the port has no auto-attack model for a *script* unit.
  That is the next wall, and it is bigger than this batch.
* The cast payloads behind the refused orders are untouched: `fanofknives` ×3, `purge` ×5,
  `howlofterror` ×3, `stampede` ×3, `clusterrockets` ×2, `acidbomb` ×2, `blizzard` ×2, `roar`,
  `chainlightning`, `silence`, `faeriefire`, `selfdestruct`, `impale`, `paralysis`'s `A0QD`/`A0SL`/
  `A086`/`A08O`/`A0CA`/`A0SG`/`A10X`/`A03O` writes. Each is a payload the port would have to model
  (a per-wave barrage, a jump count, a channel) rather than a typing, and checkpoint 40's typing
  registration is what a future batch needs to start on them.
* `BlzGetUnitArmor` (`h0C2`, 112) and `SetUnitAbilityLevel AIsr` (`h021`, 52) are body *stats* the
  port does not hold for an army body (armour, spell resistance); the lane and stage bodies' armour
  terms are the row's own ladders.
* `KillUnit of a world unit` (3 handlers), `IssueTargetOrder attack to a world unit` (1),
  `IssuePointOrderLoc move to a dummy` (1) and `SetUnitX on a lane body` (2) are the movement/death
  model of a script unit, not the spell layer.
* The brief's target for this batch was 215; the measured result is **213**. The two-handler gap is
  `H08B`/`H08V` and their `blizzard` order: `AHbz`'s payload is `Hbz1` waves of `Hbz2` damage over a
  duration (`A097`: 2 × 4000 in `aare` 800, `Hbz6` 7,000,000 total), which needs the same
  scheduling the wave's flight residual names - a batch of its own rather than a number guessed here.

## 6. Where checkpoints 41-45 are written down

This note stops at checkpoint 40 (the ability's own damage and the wave's channel). Checkpoints 41
and 42 (`GATE_RESEARCH_20261117.md` §1-§3), 43, 44 (§7) and 45 (§8, the order payloads) are recorded
there instead: they are gate-family work as much as spell-layer work, and the measurement every one
of them reports (`spell_cp4x_report` next to the previous cap) is in the same place.
