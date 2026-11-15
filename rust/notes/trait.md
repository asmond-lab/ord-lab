# The trait residual, settled

Scope: the `trait` family's residual, as the audit catalog states it at
`crates/or-ordr-core/src/audit.rs:823-835`. It has two halves.

* The **bodies**: `A11Y`'s effect (the shared trigger `o3o`), `aCo`'s grants, `A0S8`'s rider and
  `A0S7`'s damage over time.
* The **24 granted abilities**: nine `Aimp` rows with no data field, three `AEme` morphs, two
  `Aspb` spell books, and the ten native rows (`AOae`, `ANcl`, `Afod`, `ACsi`, `Awfb`, `AHtb`).
  Each one is settled as (a) a map rule implemented here, (b) an engine-side effect, or (c) no
  trait-side effect.

Everything below is read from `waves/ordr-2331-rules/unpack/war3map-recovered.j` (86,735 lines)
and `war3map.w3a` / `war3map.wts`. The map files are local and uncommitted, so the tests that read
them skip when `waves/` is absent and run here.

## Bodies

| Body | What the map does | Settled as | Evidence | Test |
|---|---|---|---|---|
| `A11Y` | `U6o` :29489-:29512 is the row body: `set Hk=n6o` :29503, `call TriggerExecute(tn)` :29504, `A15J` -> 2 :29505, `A11Y` disabled for the player :29506, four points spent :29507. `tn` is a trigger whose only action is `o3o` (`set tn=CreateTrigger()` :82242, `call TriggerAddAction(tn,U5)` :82244, `set U5=function o3o` :80189). | (a) for the trigger body, (b) for its cadence | see the two sections below | `a11y_pulse_is_the_o3o_phase_machine`, `a11y_wiring_is_the_shared_cast_trigger` |
| `aCo` | `A0SA`'s body :35311-:35328: removes `A0S3` from the caster :35318, sets `dN[lCo]=true` :35319, removes `A05X` and adds `A0S7` to the per-player paper doll `BN[lCo]` :35321-:35322, adds `A0S8` to the caster :35324, `AddUnitAnimationProperties(...,"alternate",true)` :35325, removes its own cast :35326. | (a) | the seven lines above; `BN[player]` is the doll `D6o` creates at :4623 | `aco_grants_match_the_body` |
| `A0S8` rider | `SYF` :27633-:27635, enumerated over 450 around the h0AI target: `aVo(GetAttacker(),GetEnumUnit(),$30d40+(GetUnitAbilityLevel(GetEnumUnit(),$4130344d)-1)*$2710,...)`. | (a) | `$30d40` = 200000, `$2710` = 10000, `$4130344d` = `A04M`; the radius is `:64305` | `a0s8_rider_matches_the_map_arithmetic` |
| `A0S7` DoT | `ANab` data only: `Nab4@1` = 80000 impact, `Nab5@1` = 80000 per tick, `Nab6@1` = 0.27 s, `adur@1` = 2.7 s, `Nab3@1` = 25 armour, `aare@1` = 450. The cast is the paper doll's `IssueTargetOrder(BN[oSo],"acidbomb",HCo)` :64301. | (a) as data, (b) for the tick clock | the ability row plus :64301; the only script references to `$41305337` are :35322, :64296, :64333, :64355 and :85058, so no map function ticks it | `a0s7_dot_decodes_the_ability_row` |
| `h0AI`'s own proc | `pSo` :64272 rolls `Mto(1,$190)<=57` (14.25%) on every h0AI attack and :64339 lands 200000 over 450 in the branch taken when `A0S8` is absent. | **NOT the trait's** | :64339 sits in the `else` of `if dCo then` (:64282), and `dCo` is set false at :64276 when the caster lacks `A0S8`; the whole body is registered on the unit (`set Q4=function pSo`, `call OcF($68304149,Q4)` :81793), not through `Kdt(12)` | `the_a0s8_attack_proc_is_the_h0ai_unit_rule_not_the_trait` |

### `A11Y`: what the trait's own body writes (a)

`U6o`'s synchronous writes are already extracted into the handler row by `trait_use.extract`, and
`env::use_trait` applies them:

* `A15J` -> level 2 (`set_abilities` :29505),
* `A11Y` disabled for the player (`disables` :29506),
* the four points (`PLAYER_STATE_RESOURCE_FOOD_USED` -4 :29507).

The trigger body `o3o` :62346-:62399 is the trait's combat effect, and it is a phase machine over
`GX[as]`:

```
:62349 if GX[as]==0 then        stores caster + owner, then NdF(as,.03) :62354
:62355 elseif GX[as]==1 then    RR+1 :62357; group 875 under Condition(PH)/LH :62359;
                                on RR==10: yaw yto(-25.,25.) :62362, e039 x6 + e0AQ :62367-:62376,
                                group 875 under Condition(iH)/mH :62380, RR=0 :62382;
                                tdF(as,.05,2) :62387
:62389 elseif GX[as]==2 then    group 875 under Condition(PH)/GH :62391; tdF(as,.15,1) :62396
```

Both effect phases enumerate with `Condition(PH)` where `PH=function F3o` :79532, and `F3o`
:11172-:11174 is the gate the task names:

```
:11173 return IsUnitEnemy(GetFilterUnit(),GetOwningPlayer(LoadUnitHandle(KR,0,as*$1f4))) and GetUnitAbilityLevel(GetFilterUnit(),$4130344d)-1>=40 and GetUnitTurnSpeed(GetFilterUnit())!=.49
```

`$4130344d` is `A04M` (armour break), so the gate is level 41 and up with turn speed not already
locked at 0.49 (`A11Y_LOCKED_TURN_SPEED_MILLI = 490`, an exact integer comparison because the map
compares a real for equality against the literal `.49`). The per-unit callbacks are:

* phase 1, `LH` = `N3o` :20994-:21014: skip a unit that carries buff `$42303753` (`B07S`), add
  `A11Z` (`$4131315a`) when absent :20998-:20999, `UnitRemoveBuffs(s3o,false,true)` :21005 (the
  `bj_REMOVEBUFFS_NEGATIVE` arm; the other three arms are dead because `x3o` is that constant at
  :21001), then `IssueImmediateOrder(s3o,"berserk")` :21011.
* the blast group uses `Condition(iH)` where `iH=function y6o` :79530, i.e. every enemy - no
  `A04M` gate - and `mH` = `I3o` :15484-:15489: `LEt(Q3o,1)` (one `A04M` stack) then
  `aVo(caster,target,350000.,1.,1.50,CHAOS,NORMAL)`.
* phase 2, `GH` = `A3o` :4629-:4639: only a `B07S` carrier, add `A11Z` when absent,
  `IssueTargetOrder(D6o(...),"firebolt",target)`, `SetUnitTurnSpeed(target,.49)`.

The `e039`/`e0AQ` spawns (:62367, :62376) are timed-life cosmetic dummies with a vertex colour, a
scale and a fly height; they deal no damage and are not modelled.

Implemented in `traits.rs` as `A11Y_*` constants, `a11y_admits`, `a11y_blast_admits`,
`a11y_phase_one_writes`, `a11y_phase_two_writes`, `a11y_tick`, `a11y_blast_damage`,
`a11y_blast_target` (`LEt(Q3o,1)` then the damage, :15486-:15487), `A11yPulse`, `A11yTarget` and
the one-call driver `apply_a11y_entry`. `A11yPulse` owns the only two `yto` draws in this module,
in map order: the debris yaw once, then one damage roll per blast target.

### `A11Y`: the `env.rs` integration point

The trigger body is not reachable from the trait row: `U6o` runs it as a *trigger action*, and
`o3o` then re-arms itself on the engine's timer for as long as the caster lives. The port has no
timer clock and no per-unit pulse field, so the wiring is one call to the rule module and nothing
else. This is the block `env::use_trait` needs once a pulse field exists on `EpisodeState`
(that field is outside this lane's files; the call below is the whole surface):

```rust
// env::use_trait, autonomous branch, after `TraitBook::apply_use` has written the row:
// `U6o` :29504 `call TriggerExecute(tn)` fires `o3o`; phase 0 only arms the timer, so the first
// effect entry is phase 1.
if spell == "A11Y" {
    let mut pulse = traits::A11yPulse::default();
    // `state.shared` is `SharedOi`; `enemies` is the 875-radius enumeration the caller already has
    // (the army model keeps only the player's units, so an empty slice is the honest default).
    let entry = traits::apply_a11y_entry(&mut pulse, &mut state.shared, &mut enemies);
    debug_assert_eq!(entry.counter, 1, "o3o :62357 increments RR first");
}
```

`apply_a11y_entry` dispatches on `A11yPulse::phase` exactly as `o3o` dispatches on `GX[as]`, so
one call is one engine entry; a caller that also wants the `.05` s / `.15` s spacing would drive it
from the engine-external clock described in the block above. That clock is the only piece this
lane cannot supply, which is why it is registered as engine-external rather than silently modelled
as a per-round step.

### `A11Y`: the trait's own writes are already live

### `A11Y`: the 0.05 s cadence (b)

`tdF(as,.05,2)` :62387 and `tdF(as,.15,1)` :62396 are `TimerStart` calls inside the shared cast
engine (`tdF` :4445-:4452 ends with `call TimerStart(Fg[dBF],qBF,false,ojt)`). The interval is the
engine's timer scheduling, not map arithmetic, so it is registered here as engine-external rather
than baked into the port as a constant. The counter rule (`RR` 1..10, reset on the blast) is the
map's and is implemented.

### engine-external:a11y-o3o-timer-cadence

- URL: https://wc3c.hiveworkshop.com/showthread.php?t=89072 (fetched 2026-11-10 from this host, HTTP 200; version not stated)
- Verbatim: "The second argument is the interval of time after which the timer callback will run. (See fourth argument)"
- Verbatim: "The third argument is a boolean asking if you want the timer to automatically repeat itself indefinitely when it finishes."
- Signature, verbatim from the same page: `native TimerStart takes timer whichTimer, real timeout, boolean periodic, code handlerFunc returns nothing`
- Residual it documents: `o3o` re-arms itself through `tdF` -> `TimerStart(Fg[..],.05,false,ojt)` and `TimerStart(Fg[..],.15,false,ojt)`, i.e. a one-shot timer per phase whose interval is executed by the engine. The Rust port has no timer clock: it exposes `A11yPulse`, which runs one phase entry per call and alternates 1 -> 2 -> 1 exactly as the two re-arms do. The wall-clock spacing between entries (0.05 s / 0.15 s) is uncharged.
- Residual it documents (verbatim, the sentence this port carries): "engine timer cadence: `o3o` :62387 re-arms phase 1 with `call tdF(as,.05,2)` and :62396 re-arms phase 2 with `call tdF(as,.15,1)`; `tdF` :4451 is `call TimerStart(Fg[dBF],qBF,false,ojt)`, so the engine schedules every entry and the port's `A11yPulse` applies one entry per call instead."

## The 24 granted abilities

Classes: **(a)** map rule implemented here, **(b)** engine-side effect whose numbers are map data,
**(c)** no trait-side effect (a marker another handler reads, a cosmetic, a zero field, or a
delegating recast). The table is `traits::GRANT_VERDICTS`; `every_grant_carries_an_a_b_c_verdict`
checks the census and `grant_verdicts_cite_lines_that_say_what_they_claim` checks that every
cited line really contains the quoted bytes.

| Ability | Base | Class | `:line` evidence | Pinning test |
|---|---|---|---|---|
| `A03L` | `Aimp` | (c) | :37301 `set Kho=GetUnitAbilityLevel(gho,$4130334c)==1` - `bho` :37276 is the carrier's own attack handler and reads the ability only as a life-refill marker | `grant_verdicts_cite_lines_that_say_what_they_claim` |
| `A0B6` | `ANcl` | (c) | :37449 `call UnitAddAbility(Tqo,$41304236)` - the trait body only grants the button; `Wfo` :32238 gates the cast trigger `Jk` | same |
| `A0D6` | `Aimp` | **(a)** | :78330 `call aVo(bXo,YXo,GetUnitState(YXo,KXo)*.1*(.79+.01*I2R(GetUnitAbilityLevel(YXo,$41313153))),...)` - `MA`'s action `uXo`/`yXo` pulses 10% max life in 750, decoded by `a0d6_pulse_damage` | `a0pq_and_a0d6_decode_their_rows` |
| `A0M6` | `Aimp` | (c) | :33424 `if GetUnitAbilityLevel(G4o,$41304d36)==1 then` - `Y4o` :33365 is the carrier's own attack handler | `grant_verdicts_cite_lines_that_say_what_they_claim` |
| `A0OG` | `AEme` | (b) | :49426 `call UnitMakeAbilityPermanent(Hjo,true,$41304f47)` - morph to `h0BW` (`Emeu@1`); the body only adds the ability | same |
| `A0PQ` | `AOae` | **(a)** | :29057 `call UnitAddAbility(GetTriggerUnit(),$41305051)` - row is `Oae2@1`=0.07 attack speed at `aare@1`=800, decoded by `a0pq_aura` | `a0pq_and_a0d6_decode_their_rows` |
| `A0RU` | `Aimp` | (b) | :5402 `call ModifyHeroStat(bj_HEROSTAT_STR,NIF,bj_MODIFYMETHOD_ADD,10)` - level 2 at hero level 20 plus +10 STR/AGI/INT; hero attributes are engine state the port's `Attacker` does not carry | `grant_verdicts_cite_lines_that_say_what_they_claim` |
| `A0S7` | `ANab` | **(a)** | :64301 `call IssueTargetOrder(BN[oSo],"acidbomb",HCo)` - the paper doll casts; data is `a0s7_dot()` | `a0s7_dot_decodes_the_ability_row` |
| `A0S8` | `Aliq` | **(a)** | :27634 `call aVo(GetAttacker(),GetEnumUnit(),$30d40+(GetUnitAbilityLevel(GetEnumUnit(),$4130344d)-1)*$2710,...)` - `a0s8_rider` | `a0s8_rider_matches_the_map_arithmetic` |
| `A0T4` | `Aimp` | (c) | :11841 `if GetUnitAbilityLevel(woF,$41305434)==4 then` - `FFF` :11827 is the carrier's own attack handler and reads the level as a stack counter | `grant_verdicts_cite_lines_that_say_what_they_claim` |
| `A0YS` | `Afod` | (c) | :55703 `call UnitRemoveAbility(GetTriggerUnit(),$41305953)` - removed when `A0T4` hits level 4; no effect of its own | same |
| `A11H` | `Awfb` | (c) | :29008 `call UnitAddAbility(MpF,$41313148)` - `TpF` only grants the button; the cast is the player's `rut` :68888 machine | same |
| `A11N` | `Aimp` | (c) | :20198 `if GetUnitAbilityLevel(LoadUnitHandle(KR,0,as*$1f4),$4131314e)>0 then` - `MHo`'s last phase increments `SetUnitUserData` | same |
| `A11T` | `Aimp` | (c) | :33054 `if GetUnitAbilityLevel(POo,$41313154)>0 then` - `XOo` :33047 gates a frost-armor branch | same |
| `A123` | `Aimp` | (c) | :8402 `if GetUnitAbilityLevel(NTt,$41313233)>0 then` - `CTt` :8386 gates a frost-armor branch | same |
| `A12L` | `Aspb` | (c) | :62695 `call UnitAddAbility(qSF,$4131324c)` - `spb1@1`=A12N,A12O,A12R,A12Q: four buttons, no shared effect | same |
| `A131` | `ACsi` | (c) | :70767 `call UnitAddAbility(qUt,$41313331)` - swaps `A130`; `adur@1`=0 so there is no duration to model | same |
| `A188` | `AEme` | (b) | :9605 `call UnitMakeAbilityPermanent(GetTriggerUnit(),true,$41313838)` - morph to `H0BV` | same |
| `A1AW` | `Aimp` | (c) | :14838 `if GetUnitAbilityLevel(Zdo,$41314157)==1 then` - `Hdo` :14823 is the carrier's own attack handler | same |
| `A1CE` | `AEme` | (b) | :52847 `call UnitMakeAbilityPermanent(GetTriggerUnit(),true,$41314345)` - morph to `H0CL` | same |
| `A201` | `AHtb` | (c) | :19784 `call UnitAddAbility(GetTriggerUnit(),$41323031)` - `AHtb` with `Htb1@1`=0: zero damage, and the cast is a player action | same |
| `A202` | `AHtb` | (c) | :54006 `call UnitAddAbility(Ufo,$41323032)` - `Htb1@1`=0 | same |
| `A207` | `Aspb` | (c) | :7394 `call UnitAddAbility(Vut,$41323037)` - `spb1@1`=A204,A205,A206: three buttons, no shared effect | same |
| `A0BS` | `AHtb` | (c) | :25522 `call UnitAddAbility(GetTriggerUnit(),$41304253)` - `Htb1@1`=0 and no body reads it | same |

Census: 4 (a), 4 (b), 16 (c). The (a) set is `A0D6`, `A0PQ`, `A0S7`, `A0S8`; the (b) set is the
three morphs plus `A0RU`.

### Why the nine `Aimp` rows are (c) and not "missing data"

An `Aimp` row carries no data field because the ability is only a button the carrier's own body
checks. For six of the nine (`A03L`, `A0M6`, `A11N`, `A11T`, `A123`, `A1AW`) the check is inside
the carrier's attack handler: `bho` :37276, `Y4o` :33365, `MHo` :20105, `XOo` :33047,
`CTt` :8386, `Hdo` :14823. Those bodies are the *unit's* rules, exactly like `h0AI`'s `pSo`, and a
trait row that grants the button does not inherit them. `A0T4` is read by `FFF` :11827 as a stack
counter. `A0RU` is a hero-attribute write at level 20 (engine state). `A0D6` is the one `Aimp`
whose consumer is a real damage rule, and it is implemented (a).

### Units the port does not carry

Two classes of engine-side effect are named (b) rather than (c) because the map genuinely does
them and the port has no field for them, not because the body is empty:

* hero attributes (`A0RU`: +10 STR/AGI/INT at level 20) - `Attacker` carries no hero stats;
* morphs (`A0OG` -> `h0BW`, `A188` -> `H0BV`, `A1CE` -> `H0CL`) - the port models stat lines and
  ability lists, not a live transform.

## What is deliberately unchanged

* **Compat goldens.** All new behaviour is data and pure functions in `traits.rs`; no code path
  reached by the compat profile changed. `env::use_trait`'s autonomous branch already applies the
  `A11Y` row through `TraitBook::apply_use` (the `set`/`disables` writes above).
* **The `A11Y` trigger body is not wired into the episode loop.** Doing so needs a per-unit pulse
  field plus a `.05`/`.15` s clock, which is exactly the engine-external residual above; the
  per-entry rules it would drive are implemented and pinned by
  `a11y_pulse_is_the_o3o_phase_machine` and the one-call `apply_a11y_entry` path in it.
* **The row's synchronous writes are applied.** `env::use_trait`'s autonomous branch already calls
  `TraitBook::apply_use`, which performs `A15J` -> 2 and disables `A11Y` for the player; no code
  change was needed for those.
* **`h0AI`'s `pSo` proc stays out of `TRAIT_SPECS`** (see the table above).
