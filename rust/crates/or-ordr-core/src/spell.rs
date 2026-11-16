//! The map spell layer (`notes/SPELL_LAYER_20261115.md`, FOUNDATION checkpoint 15).
//!
//! The army's on-attack spell bodies are executed by [`crate::jass_vm`] exactly as the map wrote
//! them. Dispatch is the map's own: `ILt` (`:85270-:85282`) registers `EVENT_PLAYER_UNIT_ATTACKED`
//! for `Player(5)` (the story stage, `Z7F` `:34048`) and `Player(6)` (the lane) with the
//! condition `tLt` (`:70779`), which evaluates `LoadTriggerHandle(b,0,GetUnitTypeId(GetAttacker()))`;
//! `OcF` (`:4064-:4069`) stored one such trigger per army unit type during `main`. The layer runs
//! `main` once under a permissive initialisation host, snapshots the interpreter state, and every
//! episode clones that snapshot.
//!
//! A handler runs only when every world native it can reach is modelled by [`WorldHost`] and its
//! literal arguments stay inside the modelled envelope ([`OnAttackHandler::missing`] lists why
//! not). Unported handlers do nothing here; the audit counts them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use crate::jass_vm::{is_core_native, EventCtx, Exec, Expr, FnId, HandleObj, Host, Program, Stmt, Value, VmError, VmState, VmUnit};

/// `common.j` and `Blizzard.j` from jassdoc commit 97aa8c57c2d519eeda6cb09e34a599f76d34bcdd
/// (registered in `docs/engine-external-evidence.md`, FOUNDATION checkpoint 15).
pub const COMMON_J: &str = include_str!("../vendor/common.j");
pub const BLIZZARD_J: &str = include_str!("../vendor/Blizzard.j");

/// World natives [`WorldHost`] models (batch 1). Everything else a handler can reach makes it
/// unported.
pub const WORLD_NATIVES: &[&str] = &[
    "GetRandomInt",
    "GetUnitLoc",
    "GetUnitX",
    "GetUnitY",
    "GetUnitFacing",
    "GetOwningPlayer",
    "GetUnitTypeId",
    "GetUnitAbilityLevel",
    "SetUnitState",
    "UnitAddAbility",
    "SetUnitAbilityLevel",
    "GetUnitState",
    "GetWidgetLife",
    "IsUnitType",
    "UnitDamageTarget",
    "UnitDamagePoint",
    "CreateUnit",
    "CreateUnitAtLoc",
    "UnitApplyTimedLife",
    "SetUnitUserData",
    "GetUnitCurrentOrder",
    "OrderId",
    "String2OrderIdBJ",
    "GetIssuedOrderId",
    "GetUnitUserData",
    // FOUNDATION checkpoint 16.
    "GetRandomReal",
    "GroupEnumUnitsInRange",
    "GroupEnumUnitsInRangeOfLoc",
    "GroupEnumUnitsInRect",
    "GroupEnumUnitsOfPlayer",
    // FOUNDATION checkpoint 17: dummy casts and the negative-buff strip.
    "IssueTargetOrder",
    "IssuePointOrder",
    "IssuePointOrderLoc",
    "IssueImmediateOrder",
    "UnitRemoveBuffs",
    // FOUNDATION checkpoint 18: start locations, sound presentation, hero attributes and level.
    "GetPlayerStartLocation",
    "GetStartLocationX",
    "GetStartLocationY",
    "GetStartLocationLoc",
    "GetSoundFileDuration",
    "StringHash",
    "GetLocalPlayer",
    "CreateSound",
    "SetSoundDuration",
    "SetSoundChannel",
    "SetSoundVolume",
    "SetSoundPitch",
    "SetSoundDistances",
    "SetSoundDistanceCutoff",
    "SetSoundConeAngles",
    "SetSoundConeOrientation",
    "SetSoundPosition",
    "AttachSoundToUnit",
    "StartSound",
    "StopSound",
    "KillSoundWhenDone",
    "GetHeroStr",
    "GetHeroAgi",
    "GetHeroInt",
    "GetHeroLevel",
    // Presentation only: no simulated state reads them back.
    "SetUnitAnimation",
    "SetUnitAnimationByIndex",
    "SetUnitFlyHeight",
    "SetUnitScale",
    "SetUnitVertexColor",
    "SetUnitTimeScale",
    "AddSpecialEffectTarget",
    "AddSpecialEffect",
    "AddSpecialEffectLoc",
    "DestroyEffect",
];

/// FOUNDATION checkpoint 33: the two `playerstate` counters the port owns, from `common.j`
/// (`:3366` `PLAYER_STATE_RESOURCE_GOLD = ConvertPlayerState(1)`, `:3371`
/// `PLAYER_STATE_RESOURCE_LUMBER = ConvertPlayerState(2)`; `ConvertPlayerState` is the identity
/// `common.j` :13008 declares). They are the two the map's on-attack script reads and writes with
/// `GetPlayerState`/`SetPlayerState` (`:7212`, `:14264` and 261 more), and the only two the engine
/// changes from outside the script in a way the port already owns: the map's own `b9o` launch
/// handler is the one that grants the starting purse (`episode::START_GOLD`).
///
/// `PLAYER_STATE_RESOURCE_FOOD_USED` (`:3386`, `ConvertPlayerState(5)`) is *not* modelled: the engine
/// computes it from the units a player owns, so its value is not a script counter at all - 142 of the
/// script's 263 `PLAYER_STATE_*` mentions read it, always as a stack depth (`:6248`
/// `if GetPlayerState(...,FOOD_USED)<4`) whose number a store seeded at 0 would answer wrongly on
/// every call. See the checkpoint-33 note in `rust/notes/SPELL_LAYER_20261115.md`.
pub const PLAYER_STATE_RESOURCE_GOLD: i32 = 1;
pub const PLAYER_STATE_RESOURCE_LUMBER: i32 = 2;

/// `A04M`, the armour-break stack `LEt` (`:5994-:5999`) writes: the only ability a handler may
/// add to or level on a world unit in batch 1.
pub const A04M: i32 = 0x4130_344d;

/// FOUNDATION checkpoint 33: the timer window the 400-dispatch sample pumps after each dispatch, in
/// game seconds. It was 30 s through checkpoint 32; the null-location answer of this checkpoint makes
/// the map's own machines run to their own end, and at a 0.02-0.05 s stage cadence 30 s costs up to
/// 1,500 callbacks per dispatch - 400 dispatches per handler over 272 handlers and two columns, which
/// put the sample over half an hour. Six seconds still spans a stage machine's whole life (a 2 s
/// channel, its impact and the aftermath), and a dispatch that rolls back stops the pump at once. See
/// `spell::tests::sample_handler_window` for the 30 s re-check of every handler this window newly
/// counts clean.
pub const SAMPLE_WINDOW: f64 = 1.5;

/// FOUNDATION checkpoint 29: the three level-carrying rows a handler also writes to a world body.
///
/// Each one's whole script role is its **level**, read back by `GetUnitAbilityLevel` and turned into
/// a number by the script's own arithmetic, so answering the write is what lets those handlers run:
///
/// * [`A04P`] `0x41303450` (`war3map.w3a` base `AId1`, the engine's `DefenseBonus (+1)` code
///   `AIde`, `alev` 41 with `Idef` written at every level 0, -1, ... -40): a second armour-break
///   ladder, stacked `+10` per hit by `lXt` (`:58798`) and `Fgt` (`:12605`), whose branch
///   `GetUnitAbilityLevel(HXt,$41303450)-1==40` is the level-41 cap.
/// * [`A04R`] `0x41303452` (base `AIsr`, the engine's `Runed Bracers` code, `alev` 26 with `isr2`
///   written 0, -0.01, ... -0.25): `oUt` (`:8094-:8100`) adds it at level 1 and then stacks it, and
///   the script reads the stack count as a multiplier (`1+.01*(level-1)`, `:10151`).
/// * [`A11S`] `0x41313153` (base `AId1`, `alev` 46, `Idef` written only at level 1 = 0): the lane
///   row's damage-taken ability (`:57269` stamps it at 21, `damage_scale` = `0.79+0.01*level`), and
///   `qEt` (`:13056`) stacks it `+dEt` on a body the handler hits.
///
/// What the port does with each write is in [`WorldHost`]'s `UnitAddAbility` arm and
/// [`Effect::Level`].
pub const A04P: i32 = 0x4130_3450;

/// See [`A04P`]: `A04R`, the `isr2` stack `oUt` (`:8094`) writes.
pub const A04R: i32 = 0x4130_3452;

/// See [`A04P`]: `A11S`, the lane row's damage-taken ability `qEt` (`:13056`) stacks.
pub const A11S: i32 = 0x4131_3153;

/// FOUNDATION checkpoint 37: `A04N` `0x4130344e`, the second armour ladder - `lEt` (`:9947-:9953`)
/// adds it at level 1 and then stacks it `+DEt`, exactly the shape [`A04M`]'s `LEt` has and the shape
/// `OUt` (`:8512-:8518`) has for [`A04Q`].
///
/// `war3map.w3a` row `A04N` on the `AId1` base (the engine's `DefenseBonus`, stock `AIde`), `alev`
/// 11, `Idef` written 0, -3, -6, ... -30: each level removes three armour. The two sites that stack
/// it (`DuF` :9955-:9963, `IIt`-family) enumerate the enemies of the attacker around a point, so the
/// body it lands on is a lane row, and the row's armour is a term of the lane damage model
/// ([`crate::episode::RoundCombat`]'s `Effect::Damage` arm) - which is why the port lands the ladder
/// there instead of keeping the level alone the way checkpoint 29 kept [`A04P`]'s.
pub const A04N: i32 = 0x4130_344e;

/// FOUNDATION checkpoint 37: `A04O` `0x4130344f`, the third `AId1` armour ladder - the same helper
/// shape one letter on (`HEt` `:12233-:12239`: add at level 1, then `SetUnitAbilityLevel` to
/// `current + VEt`).
///
/// `war3map.w3a` `A04O` on `AId1`, `alev` 11, `Idef` 0, -70, -75, ... -125: a much steeper ladder
/// than [`A04N`]'s, and it lands on the same bodies (the helpers are all called from a `ForGroup`
/// over the attacker's enemies), so it is the same armour term.
pub const A04O: i32 = 0x4130_344f;

/// FOUNDATION checkpoint 30: the bear-form pair `lXt` (`:58822-:58823`) and `Fgt` (`:12620-:12621`)
/// add and remove in the same breath.
///
/// Both are `war3map.w3a` rows on the `Abrf` base (the engine's Bear Form), whose `Eme1`/`Emeu`
/// fields name the other form of the `H0BX`/`H0BY` pair - `A0V2` normal `H0BY` / alternate `H0BX`,
/// `A0V3` the mirror - so the pair is a two-form boss's `Abrf` row per side. What the script does
/// with it is *not* a morph: each site is `UnitAddAbility(u,row)` on one line and
/// `UnitRemoveAbility(u,row)` on the next (the animation refresh the following
/// `SetUnitAnimation(u,"spell slam")` belongs to), and the map holds no `bearform` order at all
/// (`OrderId`/`Issue*Order` strings: zero `bearform`/`bearForm` occurrences in the script). Both
/// bodies' own `uabi` (`AInv,Avul,A07O,A0V8,A0V9,A0VA,A0VB,A0VC,...`) name neither row, so the
/// add lands at level 1 and the remove takes it away again: the body's ability set is what it was.
/// The port records both writes as the levels they are (1, then 0) and claims no transform.
pub const A0V2: i32 = 0x4130_5632;

/// See [`A0V2`]: the other side of the pair.
pub const A0V3: i32 = 0x4130_5633;

/// FOUNDATION checkpoint 30: `A0V8`, the level-switch row the two hero handlers read
/// (`GetUnitAbilityLevel(u,$41305638)==2` at `:12632`, `:12652`, `:12668`, `:12677`, `:58825`) and
/// `IncUnitAbilityLevel` raises (`:13908`).
///
/// `war3map.w3a` row `A0V8` on the `Aimp` base, `alev` 2; both bodies' own `uabi` list it, so a body
/// of either type starts at level 1 (the engine gives a unit its type's abilities at level 1 - the
/// rule checkpoint 27 already reads for a morph form's `uabi`). The reads are `==2`, i.e. "has the
/// one increment happened yet", so the level the port presents has to start where the engine's does.
pub const A0V8: i32 = 0x4130_5638;

/// FOUNDATION checkpoint 30: `A0V9`, the row `SetUnitAbilityLevel` writes to `1`/`2`/`3` at the same
/// three sites (`:12622`, `:58826`, `:58828`). `war3map.w3a` `A0V9` (`Aimp` base, `alev` 3) and no
/// script site ever reads its level back, so the write is the whole of its role.
pub const A0V9: i32 = 0x4130_5639;

/// FOUNDATION checkpoint 30: `A0A1`, the marker a handler adds once to a body it has not marked yet
/// (`:58497-:58498`, `:64824-:64828`: `GetUnitAbilityLevel(u,$41313152)<1 and
/// GetUnitAbilityLevel(u,$41304131)<1` then `UnitAddAbility(u,$41304131)`).
///
/// `war3map.w3a` `A0A1` is an `Absk` row (the engine's Berserk: `abuf` `B06J`, `adur`/`ahdu` 300 s,
/// `bsk3` 0.10) whose only script role is the level the guard above reads: the buff's own numbers
/// are a residual of this checkpoint, not a term of the port.
pub const A0A1: i32 = 0x4130_4131;

/// The rows a world body's removal is refused for: the abilities the episode's damage model reads
/// (`A04M`'s armour ladder, `A04N`'s second one, `A11S`'s damage-taken scale, the stage's `A04Q`,
/// the lane tags `A901`/`A902` and the stage's `A904`). `UnitRemoveAbility` of any other row is the
/// level 0 the engine leaves ([`Effect::Level`]).
pub const DAMAGE_MODEL_ROWS: [i32; 7] = [A04M, A04N, A11S, A04Q, 0x4139_3031, 0x4139_3032, A904];

/// `A904`, one of the two abilities every stage body carries: `Z7F` `:34051`
/// `call UnitAddAbility(R7F,$41393034)` (the other spawn bodies repeat it at `:4170`, `:7510`,
/// `:28086`, `:31768`, `:31799`, `:33479`, `:34067`, `:38662`, `:49817`, `:51204`, `:55369`,
/// `:61314`, `:74382`).
///
/// FOUNDATION checkpoint 24: this and [`A04Q`] are the only non-`A04M` abilities a dispatch may
/// write to a world body, and only to a **stage** body whose creator the script is running.
pub const A904: i32 = 0x4139_3034;

/// `A04Q`, the stage body's damage-taken row: `Z7F` `:34052`
/// `call SetUnitAbilityLevel(R7F,$41303451,Rv)`.
pub const A04Q: i32 = 0x4130_3451;

/// FOUNDATION checkpoint 22: the natives [`WorldHost`] answers only when the layer's [`Caps`] say
/// so. They are listed apart from [`WORLD_NATIVES`] on purpose: `WORLD_NATIVES` is the set the
/// 400-dispatch sample behind [`SAMPLED_CLEAN`] was historically measured under, so keeping the two
/// lists apart is what let the checkpoint-22 natives be implemented, compiled and tested while the
/// pins still described the old configuration. Checkpoint 22 then measured the sample under them and
/// flipped [`LAYER_CAPS`]; checkpoint 23 kept the same split for its own natives
/// ([`CP23_NATIVES`], one [`Caps`] field each) and now closes with the flip to [`Caps::CP23`], which
/// was measured the same way.
///
/// Citations for each: `TriggerRegisterUnitEvent` common.j :15715, `GetEventDamage` :15724,
/// `GetEventDamageSource` :15731, `GetIssuedOrderId` :15185, `GetOrderTargetUnit` :15296,
/// `GetOrderPointX`/`GetOrderPointY` :15203, `GetOrderedUnit` :15068 ("Same as `GetTriggerUnit` in
/// this context"), `SetUnitX`/`SetUnitY` :16905/:16920, `SetUnitUserData` :19417-:19426 ("This
/// value is not used by any standard mechanisms in Warcraft III nor in the blizzard.j"),
/// `GetUnitUserData` :19414, `GetUnitMoveSpeed` :18439, `GetUnitCurrentOrder` :19184.
pub const CP22_NATIVES: &[&str] = &[
    "TriggerRegisterUnitEvent",
    "GetEventDamage",
    "GetEventDamageSource",
    "GetIssuedOrderId",
    "GetOrderTargetUnit",
    "GetOrderPointX",
    "GetOrderPointY",
    "GetOrderedUnit",
    "SetUnitX",
    "SetUnitY",
    "SetUnitUserData",
    "GetUnitMoveSpeed",
    "GetUnitCurrentOrder",
];

/// [`WORLD_NATIVES`] with the checkpoint-22 natives added (reporting only; see
/// [`CP22_NATIVES`]). `SetUnitUserData` and `GetUnitCurrentOrder` are already in
/// [`WORLD_NATIVES`] - their *pinned* answer exists but refuses a world body, so checkpoint 22
/// widens them instead of adding them.
pub fn world_natives_cp22() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = WORLD_NATIVES.to_vec();
    for name in CP22_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// FOUNDATION checkpoint 23: the natives that a dispatch can answer from an object the port already
/// owns, or that the map cannot read a number back from. Each group is listed with what stands
/// behind it; the [`Caps`] field that switches it on is named in brackets.
///
/// * A **script dummy's lifecycle** (`dummy_lifecycle`): `KillUnit` :16810, `RemoveUnit` :16820,
///   `ShowUnit` :16825, `PauseUnit` :17887 and `BlzPauseUnitEx` :28729. The port creates those
///   dummies itself (check point 17), so killing, removing, pausing or hiding one changes nothing an
///   episode number is read from: a dummy's death is read through `IsUnitType(UNIT_TYPE_DEAD)`
///   (`Npo` :5220), and the script holds no `IsUnitPaused`/`IsUnitHidden` call at all, so a paused or
///   hidden dummy has no reader. common.j's two observable consequences of a pause ("Buffs/effects
///   are suspended", "Orders are stored when paused and fired on unpause" :17879-:17884) have
///   nothing to act on in the port: a dummy carries no buff or effect state, and its cast is
///   instantaneous. A **world body** stays refused for all five: killing a lane row or the stage is
///   the episode's own death path, pausing one is a freeze the port does not model, and hiding one
///   would take a simulated body out of the world.
/// * **Ownership** (`ownership`): `IsUnitOwnedByPlayer` :18556 is
///   `GetOwningPlayer(whichUnit) == whichPlayer`, both of which the port already answers.
/// * **Camera and queued animation** (`presentation`): `CameraSetTargetNoise` :23900,
///   `CameraSetSourceNoise` :23914, `CameraSetTargetNoiseEx` :23933, `CameraSetSourceNoiseEx` :23946
///   and `QueueUnitAnimation` :17237. The camera calls are the client's own view - common.j says the
///   source noise "will not affect the camera's target coordinates" (:23911) and Blizzard.j wraps
///   every one of them in `if GetLocalPlayer() == whichPlayer` to keep them off the wire
///   (`CameraSetSourceNoiseForPlayer` :4045-:4052) - and `QueueUnitAnimation` is the queued form of
///   the `SetUnitAnimation` already accepted as presentation. No site reads a camera or animation
///   value back (the script holds no `GetCamera*` and no `GetUnitAnimation*` native).
/// * **A dummy's fly height** (`fly_height`): `GetUnitFlyHeight` :17084. The port already accepts the
///   matching `SetUnitFlyHeight` as presentation; carrying the value the script writes lets a
///   script's `SetUnitFlyHeight(u, GetUnitFlyHeight(u) - k, 0)` arc (`:13743`) read back what it
///   wrote. A world body keeps refusing the read (its height is the episode's).
/// * **The trigger object** (`trigger_edit`, a *VM-level* change, so no [`Caps`] field switches it):
///   `TriggerRemoveAction` :15849, `TriggerRemoveCondition` :15814 and `DestroyTrigger` :13959, with
///   `TriggerAddAction` returning its `triggeraction` and `TriggerAddCondition` its `triggercondition`
///   (:15839/:15809; the map stores both: `triggeraction array br` :1515 with
///   `set br[..]=TriggerAddAction(..)`, and `triggercondition array uP` :1307 with
///   `set uP[..]=TriggerAddCondition(..)`). The trigger is the VM's own object, so removing an action
///   or condition is exact. Map sites: :70256 removes a trigger's action, :36622-:36625 adds,
///   evaluates and removes a one-shot condition, :25155-:25156 removes a dead unit's condition and
///   destroys its trigger.
pub const CP23_NATIVES: &[&str] = &[
    "KillUnit",
    "RemoveUnit",
    "PauseUnit",
    "BlzPauseUnitEx",
    "ShowUnit",
    "IsUnitOwnedByPlayer",
    "CameraSetSourceNoise",
    "CameraSetTargetNoise",
    "CameraSetSourceNoiseEx",
    "CameraSetTargetNoiseEx",
    "QueueUnitAnimation",
    "GetUnitFlyHeight",
];

/// [`world_natives_cp22`] with the checkpoint-23 natives added (reporting only; see
/// [`CP23_NATIVES`]).
pub fn world_natives_cp23() -> Vec<&'static str> {
    let mut out = world_natives_cp22();
    for name in CP23_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// [`world_natives_cp23`] with the checkpoint-24 natives added (reporting only; see
/// [`CP24_NATIVES`]).
pub fn world_natives_cp24() -> Vec<&'static str> {
    let mut out = world_natives_cp23();
    for name in CP24_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// [`world_natives_cp24`] with the checkpoint-25 natives added (reporting only; see
/// [`CP25_NATIVES`]).
pub fn world_natives_cp25() -> Vec<&'static str> {
    let mut out = world_natives_cp24();
    for name in CP25_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// FOUNDATION checkpoint 25: the order-id family (`Caps::order_ids`).
///
/// [`order_id`] has answered since checkpoint 21, but only the *initialisation* host did: a
/// dispatch that reached `OrderId` rolled back as an unmodelled native, because the runtime arm
/// was missing. That is what these arms close. Sources:
///
/// * `OrderId` (common.j :1749): "Returns an internal ID for the unit order string", with the
///   engine-table example `OrderId("humanbuild") == 851995`. The encoding and its injectivity
///   argument are [`order_id`]'s (checkpoint 21).
/// * `String2OrderIdBJ` (`Blizzard.j` :7636-:7653): the order id, else the unit id, else 0
///   ([`string2_order_id`]).
/// * `UnitId` (common.j :1777): the FourCC encoding, which `UnitId2String(FourCC("hfoo")) -->
///   "footman"` documents.
/// * `OrderId2String` (:1772) and `UnitId2String` (:1790): both carry
///   `@bug Always returns null after the game is loaded/if the game is a replay`, and
///   `OrderId2String`'s body adds "Not all order IDs have a corresponding text string. Returns
///   empty string in this case." The port runs after the map is loaded, so the documented post-load
///   answer is the empty string, which is also what the map reads if it reads at all (no site
///   does; they are admitted so an incident closure does not stay blocked on a native that cannot
///   change a number).
/// * `IssueImmediateOrderById` (:19053), `IssuePointOrderById` (:19083) and
///   `IssueTargetOrderById` (:19103): the engine looks the order up by id. The port is what produced
///   every id the script can compute, so it decodes them back: the six engine orders from the
///   registered table ([`order_name`]) and every other id the script writes as a string literal
///   ([`order_names`], which is what makes `IssueTargetOrderById(dummy,OrderId("frostarmor"),t)`
///   name the cast the port models). An id neither names - the unit-id form the
///   `IssueImmediateOrderById` doc example uses with `FourCC("hfoo")`, or a value read back from
///   the engine - is unmodelled and rolls back rather than guessing an order name.
///   `IssueTargetOrderById` then runs the checkpoint-17 target cast path with the decoded string
///   ([`WorldHost::order`]), and the other two forms stay unmodelled there as their string
///   counterparts already are.
pub const CP25_NATIVES: &[&str] = &[
    "OrderId",
    "String2OrderIdBJ",
    "OrderId2String",
    "UnitId",
    "UnitId2String",
    "IssueTargetOrderById",
    "IssuePointOrderById",
    "IssueImmediateOrderById",
];

/// FOUNDATION checkpoint 24: the natives the stage-script batch needs. The batch's other two
/// halves are not new natives but new *answers* for natives the port already lists: `CreateUnit`
/// of a stage body (`Caps::stage_script`, see [`SpellLayer::run_stage_spawn`]) and
/// `UnitAddAbility`/`SetUnitAbilityLevel` of [`A904`]/[`A04Q`] on a stage body.
///
/// * `GetPlayerController` (`Caps::player_controller`, common.j :18690, `MAP_CONTROL_USER` 0 /
///   `MAP_CONTROL_COMPUTER` 1). The stage body's damage meter `b7F` (`:36289`) branches on
///   `GetPlayerController(GetOwningPlayer(GetEventDamageSource()))`, so the first handler that can
///   be reached *because the map registered it* needs this answer. The value is the map's own
///   `SetPlayerController` write from `config` (:84125-:84134), carried on [`VmState`].
pub const CP24_NATIVES: &[&str] = &["GetPlayerController"];

/// FOUNDATION checkpoint 26: the one native name this checkpoint adds. `GetUnitCurrentOrder` and
/// `IssueImmediateOrder` are already in [`WORLD_NATIVES`] (their pinned answers refuse a world
/// body), so [`Caps::body_order`] widens them; the acquisition range is a new name, because `fPt`
/// (`:5228`) reads it immediately after the order and answering only the order would leave the same
/// handlers rolling back one native later.
pub const CP26_NATIVES: &[&str] = &["GetUnitAcquireRange"];

/// [`world_natives_cp25`] with the checkpoint-26 natives added (reporting only; see
/// [`CP26_NATIVES`]).
pub fn world_natives_cp26() -> Vec<&'static str> {
    let mut out = world_natives_cp25();
    for name in CP26_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// FOUNDATION checkpoint 27: no new native name. The metamorphosis cast is
/// `IssueImmediateOrder(u,"metamorphosis")` / `IssueImmediateOrderById(u,OrderId("metamorphosis"))`,
/// and both natives are already listed - `IssueImmediateOrder` in [`WORLD_NATIVES`] and
/// `IssueImmediateOrderById` in [`CP25_NATIVES`]. What the checkpoint adds is an *answer* for one
/// order string on a world body ([`Caps::body_metamorphosis`]), the same kind of widening as
/// checkpoint 26's `Caps::body_order`. So this list is empty and [`world_natives_cp27`] is
/// [`world_natives_cp26`]; it exists so the chain test keeps one link per checkpoint.
pub const CP27_NATIVES: &[&str] = &[];

/// [`world_natives_cp26`] with the checkpoint-27 natives added (reporting only; see
/// [`CP27_NATIVES`]).
pub fn world_natives_cp27() -> Vec<&'static str> {
    let mut out = world_natives_cp26();
    for name in CP27_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// FOUNDATION checkpoint 28: the prop-window pair (`Caps::prop_window`).
///
/// * `GetUnitPropWindow` (common.j :17073-:17079: "Returns a unit's propulsion window angle in
///   radians") is the map's own busy flag: all 8 reads are `GetUnitPropWindow(u)*bj_RADTODEG != 64.`
///   (`:7749`, `:17235`, `:27600`, `:31079`, `:32920`, `:74553`, `:77516`, `:77572`), three of them
///   on the body being attacked (`GetTriggerUnit()`), i.e. a lane row or the stage.
/// * `SetUnitPropWindow` (:17014-:17037) is written only through Blizzard.j `SetUnitPropWindowBJ`
///   (:8380-:8390), which clamps its argument to [1, 359] and multiplies by `bj_DEGTORAD`; every
///   one of the map's 8 writes is `SetUnitPropWindowBJ(u,64.)` on the next line of such a guard.
///
/// The value comes from the type's own `war3map.w3u` `uprw` (degrees) or its parent's `propWin`
/// ([`crate::unit::BASE_PROP_WINDOW_ROWS`]), and is carried in radians, the native's own unit.
pub const CP28_NATIVES: &[&str] = &["GetUnitPropWindow", "SetUnitPropWindow"];

/// [`world_natives_cp27`] with the checkpoint-28 natives added (reporting only; see
/// [`CP28_NATIVES`]).
pub fn world_natives_cp28() -> Vec<&'static str> {
    let mut out = world_natives_cp27();
    for name in CP28_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// FOUNDATION checkpoint 29: the default-value pair (`Caps::default_values`).
///
/// * `GetUnitDefaultAcquireRange` (common.j :17090, no doc comment) is the acquisition range the
///   **unit type** carries, as against `GetUnitAcquireRange` (:17065), which answers the unit's
///   current one. The `GetUnitDefault*` family is otherwise documented as the type's own value that
///   a reset returns: `GetUnitDefaultPropWindow` (:17098-:17108) is "a unit's default propulsion
///   window angle in degrees" and its note spells the reset out (`SetUnitPropWindow(u,
///   GetUnitDefaultPropWindow(u) * bj_DEGTORAD)`), and `GetUnitDefaultMoveSpeed` (:18444) is a
///   `constant native` - immune to `SetUnitMoveSpeed`/slows by construction. The Hive "Unit"
///   snippet collects the three in one `run` method as "constant unit data". The map's two reads
///   (`:36777` `R2I(TJt)-2`, `:74648` `R2I(vJt)-Mto(3,5)`) feed a spawn-row/level index, so the value
///   has to be the type's `uacq` in the same units as `GetUnitAcquireRange` - which is what
///   [`WorldUnit::acquire_range`] already holds. The port models no `SetUnitAcquireRange` (the
///   script holds none), so a body's current and default range are the same number here, and the
///   answer says so rather than guessing a difference.
/// * `GetUnitDefaultPropWindow` (:17109) is the same row in **degrees** - the odd unit of the prop
///   window API, which [`CP28_NATIVES`] recorded. Nothing in this script reads it; it is answered
///   from the row the checkpoint-28 pair already resolves (`uprw`, else the parent's `propWin`) so
///   the family is not left half-modelled.
pub const CP29_NATIVES: &[&str] = &["GetUnitDefaultAcquireRange", "GetUnitDefaultPropWindow"];

/// [`world_natives_cp28`] with the checkpoint-29 natives added (reporting only; see
/// [`CP29_NATIVES`]). The checkpoint's other two answers add no native name: `UnitAddAbility`/
/// `SetUnitAbilityLevel` are in [`WORLD_NATIVES`] and `PauseUnit`/`BlzPauseUnitEx` in
/// [`CP23_NATIVES`], and checkpoint 29 widens both pairs instead of listing them again.
pub fn world_natives_cp29() -> Vec<&'static str> {
    let mut out = world_natives_cp28();
    for name in CP29_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// [`world_natives_cp29`] with the checkpoint-30 natives added (reporting only; see
/// [`CP30_NATIVES`]).
pub fn world_natives_cp30() -> Vec<&'static str> {
    let mut out = world_natives_cp29();
    for name in CP30_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// [`world_natives_cp30`] with the checkpoint-32 natives added (reporting only; see
/// [`CP32_NATIVES`]). Checkpoint 31 named no new native ([`CP31_NATIVES`] is empty), so this is the
/// chain that carries the one name checkpoint 32 adds.
pub fn world_natives_cp32() -> Vec<&'static str> {
    let mut out = world_natives_cp30();
    for name in CP32_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// FOUNDATION checkpoint 30: the two level natives the hero handlers use (`Caps::ability_rows`).
///
/// * `UnitRemoveAbility` (common.j :18739): the `A0V2`/`A0V3` pair's second half; see the arm for
///   what the port claims and the two documented engine exceptions it does not.
/// * `IncUnitAbilityLevel` (common.j :17785): `:13908` raises `A0V8` by one level.
///
/// The checkpoint's other answer adds no native name: the `AUin` cast is a point order
/// (`IssuePointOrder`/`IssuePointOrderLoc`, both already in [`WORLD_NATIVES`]), so `Caps::inferno`
/// widens an existing pair the way checkpoints 26 and 27 widened theirs.
pub const CP30_NATIVES: &[&str] = &["UnitRemoveAbility", "IncUnitAbilityLevel"];

/// FOUNDATION checkpoint 22 (extended at checkpoint 23 and 24): which of the newer world natives
/// [`WorldHost`] answers.
///
/// The switch exists because of how the layer is gated: which handlers may run is fixed by an
/// exact sample (`SAMPLED_CLEAN`), and any native that newly lets a path finish changes that
/// sample's outcome. The authoring host has no Rust toolchain, so the sample cannot be re-measured
/// there, and shipping a native into the measured configuration blind would either fail the pin or
/// silently shrink it. So the natives were implemented behind [`Caps::PINNED`] (the configuration
/// every existing pin was measured under), the extended sample was measured through CI, and
/// [`LAYER_CAPS`] then selected the extended configuration with the refreshed [`SAMPLED_CLEAN`]:
/// [`Caps::CP22`] at checkpoint 22, [`Caps::CP23`] at checkpoint 23.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caps {
    /// `TriggerRegisterUnitEvent` and the event-data reads (`GetEventDamage`,
    /// `GetEventDamageSource`, `GetIssuedOrderId`, `GetOrderTargetUnit`, `GetOrderPointX/Y`,
    /// `GetOrderedUnit`).
    pub unit_events: bool,
    /// `SetUnitUserData` on a world body (the value is carried back as [`Effect::UserData`]).
    pub user_data: bool,
    /// `SetUnitX`/`SetUnitY` on a script dummy (a world body's position belongs to the episode).
    pub unit_position: bool,
    /// `GetUnitCurrentOrder` on a script dummy.
    pub current_order: bool,
    /// `GetUnitMoveSpeed` on a world body.
    pub move_speed: bool,
    /// FOUNDATION checkpoint 23: a script dummy's `KillUnit`/`RemoveUnit`/`PauseUnit`/
    /// `BlzPauseUnitEx`/`ShowUnit` (a world body keeps refusing all five).
    pub dummy_lifecycle: bool,
    /// `IsUnitOwnedByPlayer` of any unit.
    pub ownership: bool,
    /// The camera-noise natives and `QueueUnitAnimation` (presentation; nothing reads them back).
    pub presentation: bool,
    /// `GetUnitFlyHeight` of a script dummy (a world body keeps refusing the read).
    pub fly_height: bool,
    /// FOUNDATION checkpoint 24: the script's own stage-spawn functions create the stage body.
    /// `CreateUnit(Player(5),<stage type>,…)` adopts the episode's live stage body (returning its
    /// handle) and `UnitAddAbility`/`SetUnitAbilityLevel` of [`A904`]/[`A04Q`] are answered on a
    /// stage body. See [`SpellLayer::run_stage_spawn`].
    pub stage_script: bool,
    /// `GetPlayerController` (:18690) from the `config` writes; the stage damage meter `b7F`
    /// (:36289) reads it.
    pub player_controller: bool,
    /// FOUNDATION checkpoint 25: the order-id family ([`CP25_NATIVES`]): `OrderId`,
    /// `String2OrderIdBJ`, `UnitId`, the two `*2String` string reads, and the three
    /// `Issue*OrderById` forms (decoded only through [`ENGINE_ORDER_IDS`]).
    pub order_ids: bool,
    /// FOUNDATION checkpoint 26: a **world body's** current order - `GetUnitCurrentOrder` of an
    /// army body or the stage answers the order the script itself wrote to it (0 when it wrote
    /// none), and `IssueImmediateOrder(body,"holdposition")` is recorded instead of refused. No
    /// native name is added by this checkpoint: both natives are already in [`WORLD_NATIVES`] with
    /// a dummy-only answer, so this is a widening, like the checkpoint-22 `SetUnitUserData` and
    /// `GetUnitCurrentOrder` pair. See [`WorldUnit::order`] for what the port can and cannot claim.
    pub body_order: bool,
    /// FOUNDATION checkpoint 26: `GetUnitAcquireRange` (:17065) of a world body, from the type's
    /// own `uacq` or the base weapon row of its `w3u` parent ([`WorldUnit::acquire_range`]). This
    /// is [`CP26_NATIVES`]' one new native name; `fPt` (:5228) reads it one line after the order
    /// read, so [`Caps::body_order`] alone would only move the rollback one native later.
    pub acquire_range: bool,
    /// FOUNDATION checkpoint 27: `IssueImmediateOrder(body,"metamorphosis")` on a world body whose
    /// own abilities carry an `AEme` row. The cast swaps the body's type to the other form of that
    /// row's pair for the row's `ahdu` seconds (0 = until it is used again), pays the row's `amcs`
    /// mana, and is reported as [`Effect::Morph`]. See [`WorldHost::metamorphosis`]. No native name
    /// is added ([`CP27_NATIVES`] is empty): `IssueImmediateOrder` and `IssueImmediateOrderById` are
    /// already listed, so this is a widening like checkpoint 26's [`Caps::body_order`].
    pub body_metamorphosis: bool,
    /// FOUNDATION checkpoint 28: the prop-window pair ([`CP28_NATIVES`]) on a world body. The value
    /// is the type's `uprw` (degrees) or its parent's `propWin`
    /// ([`crate::unit::BASE_PROP_WINDOW_ROWS`]), held in radians; a write during a dispatch comes
    /// back as [`Effect::PropWindow`] and a later read answers it. See [`WorldUnit::prop_window`].
    pub prop_window: bool,
    /// FOUNDATION checkpoint 29: the default-value pair ([`CP29_NATIVES`]) on a world body. The
    /// acquisition range is the type's own (the port models no `SetUnitAcquireRange`, so current and
    /// default agree), and the default prop window is that row in degrees. See
    /// [`WorldUnit::prop_window_default`].
    pub default_values: bool,
    /// FOUNDATION checkpoint 29: `UnitAddAbility`/`SetUnitAbilityLevel` of [`A04P`], [`A04R`] and
    /// [`A11S`] on a **world body**. Each is a level the script reads back and computes with; the
    /// write lands on the body ([`Effect::Level`]) and the episode keeps it
    /// (`EpisodeState::spell_ability_levels`), so a later read answers the level the script wrote.
    /// See the `UnitAddAbility` arm for what the port does *not* claim about each row's own effect.
    pub body_ability_write: bool,
    /// FOUNDATION checkpoint 29: `PauseUnit`/`BlzPauseUnitEx` of a **world body**. The call is
    /// accepted and changes nothing the port holds: no body has an activity gate to switch off
    /// (the same residual [`Caps::prop_window`] recorded), and no script site reads a body's pause
    /// state, so nothing is stored - which is also why a mid-machine rollback cannot leave a body
    /// frozen. See the `PauseUnit` arm.
    pub body_pause: bool,
    /// FOUNDATION checkpoint 30: the four script-owned ability rows [`A0V2`], [`A0V3`], [`A0V9`] and
    /// [`A0A1`] on a **world body** (each one's script role is its level), plus the two level natives
    /// the same handlers use: `UnitRemoveAbility` (a row becomes absent, level 0) and
    /// `IncUnitAbilityLevel` (one level up, clamped to the row's `alev`). A removal of a row the
    /// episode's damage model reads ([`DAMAGE_MODEL_ROWS`]) stays unmodelled. See the
    /// `UnitRemoveAbility`/`IncUnitAbilityLevel` arms.
    pub ability_rows: bool,
    /// FOUNDATION checkpoint 30: [`CastKind::Inferno`] - an `AUin` point cast from a script dummy
    /// (`IssuePointOrder(d,"dreadlordinferno",x,y)` / `IssuePointOrderById`). The cast lands a stun
    /// in the row's `aare` and a summon of the row's `UnitID` with its `DataB` timed life; a nonzero
    /// impact damage or impact delay stays unmodelled. See [`WorldHost::inferno`].
    pub inferno: bool,
    /// FOUNDATION checkpoint 30: `SetUnitFacing`/`SetUnitFacingTimed` of a **script dummy** - the
    /// facing the port's own dummy then answers to `GetUnitFacing`. A world body keeps refusing the
    /// write (its facing is the episode's geometry), the same split checkpoint 23 made for a dummy's
    /// fly height. The `duration` argument is a turn interpolation the port does not animate.
    pub facing: bool,
    /// FOUNDATION checkpoint 31: `IssueImmediateOrder(body,"berserk")` on a world body that carries
    /// an [`BERSERK_BASE`] row. The cast lands the row's buff on the body for `adur` (`ahdu` on a
    /// hero) with the row's `bsk3` damage-taken increase; a row with a movement or attack-speed
    /// delta stays unmodelled (every map row is 0 on both). See [`WorldHost::berserk`].
    pub body_berserk: bool,
    /// FOUNDATION checkpoint 31: an [`AURA_BASE`] row a **script dummy** carries. The write is
    /// admitted and the aura becomes an [`AuraSource`](crate::spell::AuraSource) for the dummy's
    /// timed life, read by the lane walk for whatever is inside its radius while it lasts. A row
    /// that is not an enemy movement slow stays unmodelled. See [`WorldHost::collect_auras`].
    pub dummy_aura: bool,
    /// FOUNDATION checkpoint 31: `IssueImmediateOrder(u,"stop")` on any unit. The engine's order
    /// is "stop current action" (`docs/engine-external-evidence.md`
    /// `engine-external:jassdoc-order-ids`: `Stop current action aka "stop", 851972`), so a script
    /// dummy that carries no movement order has nothing to cancel but the order a script wrote - the
    /// port clears it and answers true. A world body's recorded order is cleared the same way
    /// ([`Effect::Order`] with id 0). No native name is added.
    pub stop_order: bool,
    /// FOUNDATION checkpoint 32: `IsUnitInRangeLoc(u, loc, distance)` - true when the unit's origin
    /// is within `distance` **plus the unit's own collision size** of the location. The collision
    /// term is the engine rule these natives exist for (Hive "Disparity between AoE", 311344, Dr
    /// Super Good: "The unit in range of point function does factor in the passed unit's collision
    /// size when performing the test"; "[Trigger] Range Indicator!", 347895: `IsUnitInRangeLoc` is
    /// called with `aoe + source collision`); the radius is the type's `ucol`
    /// ([`crate::unit::BASE_COLLISION_ROWS`] for a parent). A unit whose type the map does not
    /// define and whose parent is not one of the 16 bases rolls back instead of guessing a radius.
    pub unit_range: bool,
    /// FOUNDATION checkpoint 32: `GetHeroStr`/`GetHeroAgi`/`GetHeroInt` with `includeBonuses` true.
    /// The engine adds the attribute bonuses of the hero's items, abilities and buffs to the base
    /// attribute ([`WorldUnit::hero`]); this map holds no such source (no `war3map.w3a` row on an
    /// attribute-bonus base, no `war3map.w3t` row with an attribute field, and no script
    /// `SetHeroStr`/`AddHeroStat` - pinned by
    /// `spell::tests::no_source_in_the_map_adds_a_hero_attribute_bonus`), so the answer is the base
    /// and a later item/ability bonus stays a residual.
    pub hero_bonus: bool,
    /// FOUNDATION checkpoint 32: a script dummy whose kit is castable rows, an admitted aura row or
    /// an [`ORDER_ONLY_BASES`] row (`MapData::spell_order_only_kits`) may be created, and an order
    /// naming one of those order-only rows is **refused** (rather than answered `false`, which would
    /// tell the script a cast happened). See the `CreateUnit*` and `order` arms.
    pub dummy_order_only: bool,
    /// FOUNDATION checkpoint 33: `GetPlayerState`/`SetPlayerState` of the two money counters
    /// ([`PLAYER_STATE_RESOURCE_GOLD`], [`PLAYER_STATE_RESOURCE_LUMBER`]) over the VM's player-state
    /// store ([`VmState::player_states`]). A write comes back as [`Effect::PlayerState`] so the
    /// episode can mirror it on the purse it owns (`Player(0)`), and a read answers the episode's own
    /// number because the episode presents its purse into the store before every dispatch. Every
    /// other `playerstate` (notably `PLAYER_STATE_RESOURCE_FOOD_USED`) keeps refusing.
    pub player_state: bool,
    /// FOUNDATION checkpoint 33: `UnitAddAbility` of an [`ORDER_ONLY_BASES`] row on a script dummy -
    /// the runtime-added form of checkpoint 32's kit (`jko` :21551 gives the map's per-player helper
    /// `h068` an `Ainf` row, an `AUfa` row, an `Arej` row and two more). The row stays inert until it
    /// is ordered, and [`Self::dummy_order_only`] already refuses every order that names one.
    pub dummy_order_add: bool,
    /// FOUNDATION checkpoint 34: `GetUnitMoveSpeed` of a world body whose type leaves `umvs` alone
    /// answers the **parent's** `UnitBalance.slk` `spd` row ([`crate::unit::BASE_SPEED_ROWS`],
    /// [`WorldHost::speeds`]) - Hive thread 256128: "base: spd value in the object editor",
    /// "`GetUnitMoveSpeed` returns ms" over that base with no bonuses applied. A type whose parent
    /// is not one of the 16 bases still rolls back.
    pub speed_base: bool,
    /// FOUNDATION checkpoint 34: `SetUnitMoveSpeed` of a **script dummy**. All five map sites
    /// (`CFF` :7955-:7991) write the effect dummies they created lines earlier, and no site reads a
    /// dummy's speed back (all nine `GetUnitMoveSpeed` sites read a world body - pinned by
    /// `spell::tests::every_move_speed_read_site_targets_a_world_body`), so the write is accepted
    /// and read by nothing, the shape checkpoint 29's body pause took. A world body keeps refusing
    /// the write: its speed is the episode's geometry and no map site names one.
    pub speed_write: bool,
    /// FOUNDATION checkpoint 34: `GetItemCharges`/`SetItemCharges` over the VM's items. The map's
    /// counters are per-player **items** (`st`/`on`/`KN`/`mn`/`Yp`, `CreateItem` in the exchange
    /// handlers), and every read a sampled dispatch makes finds the global still null - no creation
    /// site is dispatched - so the answer is the engine's null reading: Hive "Zero Item Charges"
    /// (thread 352363), Nichilus: "will be evaluated as '(Charges remaining in (No item))' which
    /// will evaluate as 0". A write to a null item is a no-op. A read or write of an item the VM
    /// holds refuses (`CreateItem` is not a dispatch answer, so no sampled path holds one yet).
    pub item_charges: bool,
    /// FOUNDATION checkpoint 34: a script dummy whose kit carries **stat-free** rows
    /// (`MapData::spell_noop_kits` - an `AId1` row whose every level's `Idef` is 0, the attachment
    /// art the visual dummies hang on themselves) may be created, its rows recorded and read by
    /// nothing. A row with no number in it does not change the unit, so the admission invents no
    /// value. A kit that carries any row with a data field (an `AIsx` attack-speed row, an `AHbz`
    /// Blizzard row - the map's `A097` is a zero-damage visual, but the row still names an active)
    /// stays refused.
    pub dummy_noop_kit: bool,
    /// FOUNDATION checkpoint 35: the tech pair - `GetPlayerTechCount` (common.j :19733) and
    /// `GetPlayerTechResearched` (:19698) - over the VM's per-player tech store
    /// ([`VmState::player_techs`]), plus `SetPlayerTechResearched` (:19692) to write it. The engine's
    /// answer for an upgrade is the player's level in it, "or 0 if the player has not researched the
    /// upgrade at all" (common.j :19703), and the script is the only thing that grants one
    /// (`b9o` :36400-:36530 gives every player their 30 starting upgrades; `MSF` :20434-:20465 raises
    /// one and its cascade children on a research; the difficulty block at `:5009`-`:5120` sets
    /// `Player(5)`/`Player(6)`'s). A read of a rawcode the map's `war3map.w3q` does not define keeps
    /// refusing: for a **unit type** the same native counts the units a player owns (common.j
    /// :19704), which the port does not hold. See the checkpoint-35 note in
    /// `rust/notes/SPELL_LAYER_20261115.md`.
    pub tech_reads: bool,
    /// FOUNDATION checkpoint 35: an `AHtb` unit-target cast from a script dummy
    /// (`IssueTargetOrder(d,"thunderbolt",u)`) - the zero-damage stun [`CastKind::Thunderbolt`] the
    /// `Awfb` arm already knows, for the rows the map leaves a zero `Htb1` (all of them: `A0MN`, `A0MO`,
    /// `A0EU`, `A0SI`, `A0UE`). See the `order` arm.
    pub thunderbolt: bool,
    /// FOUNDATION checkpoint 35: an `AUcs` point cast from a script dummy
    /// (`IssuePointOrderLoc(d,"carrionswarm",loc)`) whose row leaves `Ucs1` (its per-target damage)
    /// at **0** - `A0SI` (0/0) and `A0H1` (0 with a 70,000,000 cap) are the map's two. A wave that
    /// deals no damage lands nothing (no `abuf` on any row, no other payload), so the cast answers
    /// true and changes nothing. A row with any damage refuses: the wave's channel geometry (a
    /// widening line, `aare` 250 to `Ucs4` 375 over `Ucs3` 1,050) and its damage typing have no
    /// registered source. See [`CastKind::CarrionSwarm`].
    pub carrion_wave: bool,
    /// FOUNDATION checkpoint 36: `CreateUnitAtLoc(p, id, null, face)` - a creation whose location
    /// handle holds no object. The engine still creates the unit and puts it at the map's centre
    /// rather than aborting the thread (Hive thread 352045, Uncle: "when you attempt to create a
    /// Unit at a Point that doesn't exist ... it'll instead default to the center of the map. This
    /// is a safety precaution that ensures that you always Create the unit"; Hive thread 274152,
    /// Dr Super Good: "most natives treat null as a location of (0,0) which is usually the middle
    /// of the playfield"). The port answers the same point its null-location *reads* already use, the
    /// origin (checkpoint 33), and records the residual that the engine's fallback point is named as
    /// "the centre of the map" rather than as a coordinate. See
    /// `docs/engine-external-evidence.md` `engine-external:null-location-is-origin`.
    pub null_create: bool,
    /// FOUNDATION checkpoint 36: `ShowUnit(u, false)` of a **world body**. The map's phase machines
    /// pause a body and hide it while a spell's animation owns it (`:54367`-`:54368`, and the two
    /// others the census names), which is the call checkpoint 29 already accepts for a pause. The
    /// port holds no visibility state for any unit and the script never asks for one (a pinned test
    /// holds that no site calls `IsUnitHidden`/`IsUnitDetected`/`IsUnitVisible`), so the call is
    /// accepted and stores nothing - the shape [`Self::body_pause`] took. What the port does *not*
    /// claim: the engine's own consequences of hiding (a hidden unit is not seen, not selected and
    /// not attacked; the map kills or re-shows every body it hides) are outside the model.
    pub body_show: bool,
    /// FOUNDATION checkpoint 36: `SetUnitFacing`/`SetUnitFacingTimed` of a **world body**. The write
    /// is carried like [`Self::prop_window`]: it answers the rest of the dispatch from the host's own
    /// table and comes back as [`Effect::Facing`], so the episode keeps it per body key and a later
    /// `GetUnitFacing` reads what the script wrote. The `duration` argument is the engine's turn
    /// interpolation, which the port does not animate: the write lands at once, the same reading
    /// checkpoint 30 took for a dummy's `SetUnitFacingTimed`.
    pub body_facing: bool,
    /// FOUNDATION checkpoint 37: `SetUnitX`/`SetUnitY` of a **world body**, which checkpoint 36 left
    /// refusing with "a carried write would fight the lane model". The census's sites write the body
    /// the script attacks or animates with - `cFo` :37719 moves the attacker 200 units behind its
    /// target, `OZt` :22994 and `cgo` :38081 walk one toward a point on a timer, `rTt` :68534 steps
    /// its attacker 300 units off its target and re-orders the attack - so the write is real motion,
    /// not presentation, and the answer splits by what the port holds for that body:
    ///
    /// * an **army body** has a two-number coordinate ([`crate::unit::Attacker::position`], the
    ///   station the player's order walks and the point `spell_world` presents), so the write lands
    ///   there ([`Effect::Position`]) and the body is presented at it from the next dispatch on;
    /// * a **lane row** walks a one-number track (`LaneRow::position` -> `pos_at`), which cannot hold
    ///   an arbitrary (x, y) - recovering a track coordinate from one would be a guess - so it keeps
    ///   refusing;
    /// * the **stage body** stands at the layer's fixed stage point (`SpellLayer::stage_xy`), so it
    ///   keeps refusing too.
    ///
    /// No native name is added: `SetUnitX`/`SetUnitY` are already in [`WORLD_NATIVES`], the shape
    /// checkpoints 26, 27, 31 and 36 used.
    pub body_motion: bool,
    /// FOUNDATION checkpoint 37: `BlzSetUnitFacingEx` (common.j :28738) - "Same as `SetUnitFacing`,
    /// but turns the unit around immediately" (:16945). The map's `cFo` (`:37721`, `:37734`) and
    /// `vUo` (:73960) write it to the body they just moved, and the body is turned the same way
    /// checkpoint 36 turns one: the host's own table answers the rest of the dispatch, the write
    /// comes back as [`Effect::Facing`], and a dummy's facing is the VM's own value. No native name
    /// outside [`CP37_NATIVES`].
    pub facing_ex: bool,
    /// FOUNDATION checkpoint 37: `SetUnitLookAt` (common.j :17447) - the bone-orientation call the
    /// map's two sites (`:54712`, `:68364`) use to aim a machine's head at its target while an
    /// animation runs - with its partner `ResetUnitLookAt` (:17456), which "unlocks the bone".
    /// Neither carries a number: common.j's own note on the pair is that the pose follows "animation
    /// speed and blend time", and the script holds no reader of it, so both are accepted and store
    /// nothing - the shape checkpoint 36's `ShowUnit` took.
    pub unit_look: bool,
    /// FOUNDATION checkpoint 37: `UnitAddAbility`/`SetUnitAbilityLevel` of [`A04N`], [`A04O`] and
    /// [`A04Q`] on a world body, with every row's own numbers landing in the lane damage model.
    ///
    /// Checkpoint 29 admitted [`A04P`], [`A04R`] and [`A11S`] as *levels only* and recorded their
    /// ladders as residuals. These three are the same shape of write (`lEt` :9947, `HEt` :12233 and
    /// `OUt` :8512 are copies of one helper), but their numbers now have a term, so admitting the
    /// write without them would be the one thing a body admission must never do - drop a real value:
    ///
    /// * [`A04N`] (`AId1`, `alev` 11) and [`A04O`] (`AId1`, `alev` 11) are the lane row's **second
    ///   and third armour ladders** (`Idef` 0,-3,...-30 and 0,-70,...-125), so the row's armour is
    ///   `row.armor + Idef(A04M) + Idef(A04N) + Idef(A04O) + Idef(A04P)`.
    /// * [`A04Q`] (`Aegr`, `alev` 41) is the row's **damage-taken row** - the same `Def1`/`Def5`
    ///   columns the stage body carries ([`crate::story::a04q_damage_scale`]).
    ///
    /// The same batch moves the two rows checkpoint 29 left out of the model into it: [`A04P`]'s
    /// `Idef` joins the armour sum above, and [`A04R`]'s `isr2` (a magic damage-taken delta) joins
    /// `A04Q`'s column, so the lane row's damage-taken rows are one mechanism rather than four
    /// exceptions. [`A11S`] stays out of it deliberately: its `war3map.w3a` row writes `Idef` only
    /// at level 1 (= 0), so the *engine* row has no effect at all - the `0.79+0.01*level` reading is
    /// the map's own script arithmetic ([`crate::episode::damage_scale`]), which the abstract lane
    /// model already applies where the script applies it.
    pub lane_stacks: bool,
}

impl Caps {
    /// The configuration [`SAMPLED_CLEAN`] and the static sets were measured under: every
    /// checkpoint-22 native keeps answering `Unsupported`, exactly as before checkpoint 22.
    pub const PINNED: Caps = Caps {
        unit_events: false,
        user_data: false,
        unit_position: false,
        current_order: false,
        move_speed: false,
        dummy_lifecycle: false,
        ownership: false,
        presentation: false,
        fly_height: false,
        stage_script: false,
        player_controller: false,
        order_ids: false,
        body_order: false,
        acquire_range: false,
        body_metamorphosis: false,
        prop_window: false,
        default_values: false,
        body_ability_write: false,
        body_pause: false,
        ability_rows: false,
        inferno: false,
        facing: false,
        body_berserk: false,
        dummy_aura: false,
        stop_order: false,
        unit_range: false,
        hero_bonus: false,
        dummy_order_only: false,
        player_state: false,
        dummy_order_add: false,
        speed_base: false,
        speed_write: false,
        item_charges: false,
        dummy_noop_kit: false,
        tech_reads: false,
        thunderbolt: false,
        carrion_wave: false,
        null_create: false,
        body_show: false,
        body_facing: false,
        body_motion: false,
        lane_stacks: false,
        facing_ex: false,
        unit_look: false,
    };
    /// Every checkpoint-22 native on, no checkpoint-23 native.
    pub const CP22: Caps = Caps {
        unit_events: true,
        user_data: true,
        unit_position: true,
        current_order: true,
        move_speed: true,
        dummy_lifecycle: false,
        ownership: false,
        presentation: false,
        fly_height: false,
        stage_script: false,
        player_controller: false,
        order_ids: false,
        body_order: false,
        acquire_range: false,
        body_metamorphosis: false,
        prop_window: false,
        default_values: false,
        body_ability_write: false,
        body_pause: false,
        ability_rows: false,
        inferno: false,
        facing: false,
        body_berserk: false,
        dummy_aura: false,
        stop_order: false,
        unit_range: false,
        hero_bonus: false,
        dummy_order_only: false,
        player_state: false,
        dummy_order_add: false,
        speed_base: false,
        speed_write: false,
        item_charges: false,
        dummy_noop_kit: false,
        tech_reads: false,
        thunderbolt: false,
        carrion_wave: false,
        null_create: false,
        body_show: false,
        body_facing: false,
        body_motion: false,
        lane_stacks: false,
        facing_ex: false,
        unit_look: false,
    };
    /// Every checkpoint-22 and checkpoint-23 native on.
    pub const CP23: Caps = Caps {
        unit_events: true,
        user_data: true,
        unit_position: true,
        current_order: true,
        move_speed: true,
        dummy_lifecycle: true,
        ownership: true,
        presentation: true,
        fly_height: true,
        stage_script: false,
        player_controller: false,
        order_ids: false,
        body_order: false,
        acquire_range: false,
        body_metamorphosis: false,
        prop_window: false,
        default_values: false,
        body_ability_write: false,
        body_pause: false,
        ability_rows: false,
        inferno: false,
        facing: false,
        body_berserk: false,
        dummy_aura: false,
        stop_order: false,
        unit_range: false,
        hero_bonus: false,
        dummy_order_only: false,
        player_state: false,
        dummy_order_add: false,
        speed_base: false,
        speed_write: false,
        item_charges: false,
        dummy_noop_kit: false,
        tech_reads: false,
        thunderbolt: false,
        carrion_wave: false,
        null_create: false,
        body_show: false,
        body_facing: false,
        body_motion: false,
        lane_stacks: false,
        facing_ex: false,
        unit_look: false,
    };
    /// Every checkpoint-22, -23 and -24 answer on: the script creates the stage body and registers
    /// its `EVENT_UNIT_DAMAGED` subscription, and the damage meter can read the source's
    /// controller.
    pub const CP24: Caps = Caps {
        unit_events: true,
        user_data: true,
        unit_position: true,
        current_order: true,
        move_speed: true,
        dummy_lifecycle: true,
        ownership: true,
        presentation: true,
        fly_height: true,
        stage_script: true,
        player_controller: true,
        order_ids: false,
        body_order: false,
        acquire_range: false,
        body_metamorphosis: false,
        prop_window: false,
        default_values: false,
        body_ability_write: false,
        body_pause: false,
        ability_rows: false,
        inferno: false,
        facing: false,
        body_berserk: false,
        dummy_aura: false,
        stop_order: false,
        unit_range: false,
        hero_bonus: false,
        dummy_order_only: false,
        player_state: false,
        dummy_order_add: false,
        speed_base: false,
        speed_write: false,
        item_charges: false,
        dummy_noop_kit: false,
        tech_reads: false,
        thunderbolt: false,
        carrion_wave: false,
        null_create: false,
        body_show: false,
        body_facing: false,
        body_motion: false,
        lane_stacks: false,
        facing_ex: false,
        unit_look: false,
    };
    /// Every checkpoint-22, -23 and -24 answer on, plus the checkpoint-25 order-id family.
    pub const CP25: Caps = Caps {
        order_ids: true,
        ..Caps::CP24
    };
    /// FOUNDATION checkpoint 26: the checkpoint-25 answers, plus a world body's order
    /// (`Caps::body_order`) and its acquisition range (`Caps::acquire_range`).
    pub const CP26: Caps = Caps {
        body_order: true,
        acquire_range: true,
        ..Caps::CP25
    };
    /// FOUNDATION checkpoint 27: the checkpoint-26 answers, plus a world body's
    /// `metamorphosis` cast (`Caps::body_metamorphosis`).
    pub const CP27: Caps = Caps {
        body_metamorphosis: true,
        ..Caps::CP26
    };
    /// FOUNDATION checkpoint 28: the checkpoint-27 answers, plus the prop-window pair
    /// (`Caps::prop_window`).
    pub const CP28: Caps = Caps {
        prop_window: true,
        ..Caps::CP27
    };
    /// FOUNDATION checkpoint 29: the checkpoint-28 answers, plus the default-value pair
    /// (`Caps::default_values`), the three body ability writes (`Caps::body_ability_write`) and a
    /// body's pause (`Caps::body_pause`).
    pub const CP29: Caps = Caps {
        default_values: true,
        body_ability_write: true,
        body_pause: true,
        ..Caps::CP28
    };
    /// FOUNDATION checkpoint 30: the checkpoint-29 answers, plus the four script-owned ability rows
    /// ([`A0V2`], [`A0V3`], [`A0V9`], [`A0A1`]) with `UnitRemoveAbility`/`IncUnitAbilityLevel`
    /// (`Caps::ability_rows`), the `AUin` point cast (`Caps::inferno`), and a script dummy's
    /// `SetUnitFacing`/`SetUnitFacingTimed` (`Caps::facing`).
    pub const CP30: Caps = Caps {
        ability_rows: true,
        inferno: true,
        facing: true,
        ..Caps::CP29
    };
    /// FOUNDATION checkpoint 31: the checkpoint-30 answers, plus a world body's `berserk` cast
    /// (`Caps::body_berserk`) and an `AOae` aura row on a script dummy (`Caps::dummy_aura`). Neither
    /// adds a native name: `IssueImmediateOrder` and `UnitAddAbility` are already listed, so this is
    /// a widening like checkpoint 26's `body_order` (and like checkpoint 27, [`CP31_NATIVES`] is
    /// empty).
    pub const CP31: Caps = Caps {
        body_berserk: true,
        dummy_aura: true,
        stop_order: true,
        ..Caps::CP30
    };
    /// FOUNDATION checkpoint 32: the checkpoint-31 answers, plus `IsUnitInRangeLoc`
    /// (`Caps::unit_range`), the hero attribute reads with `includeBonuses` (`Caps::hero_bonus`) and
    /// a dummy whose kit carries an order-only active (`Caps::dummy_order_only`).
    pub const CP32: Caps = Caps {
        unit_range: true,
        hero_bonus: true,
        dummy_order_only: true,
        ..Caps::CP31
    };
    /// FOUNDATION checkpoint 33: the checkpoint-32 answers, plus the two money counters of the
    /// player-state store (`Caps::player_state`) and a runtime-added order-only row on a dummy
    /// (`Caps::dummy_order_add`).
    pub const CP33: Caps = Caps {
        player_state: true,
        dummy_order_add: true,
        ..Caps::CP32
    };
    /// FOUNDATION checkpoint 34: the checkpoint-33 answers, plus the parent `spd` row behind
    /// `GetUnitMoveSpeed` (`Caps::speed_base`), `SetUnitMoveSpeed` of a script dummy
    /// (`Caps::speed_write`), the item-charges pair (`Caps::item_charges`) and a dummy whose kit
    /// is stat-free rows (`Caps::dummy_noop_kit`).
    pub const CP34: Caps = Caps {
        speed_base: true,
        speed_write: true,
        item_charges: true,
        dummy_noop_kit: true,
        ..Caps::CP33
    };
    /// FOUNDATION checkpoint 35: the checkpoint-34 answers, plus the tech pair over the VM's
    /// per-player tech store (`Caps::tech_reads`) and an `AHtb` `thunderbolt` cast
    /// (`Caps::thunderbolt`).
    pub const CP35: Caps = Caps {
        tech_reads: true,
        thunderbolt: true,
        carrion_wave: true,
        ..Caps::CP34
    };
    /// FOUNDATION checkpoint 36: the checkpoint-35 answers, plus the null-location creation
    /// (`Caps::null_create`), a world body's `ShowUnit` (`Caps::body_show`) and a world body's facing
    /// write (`Caps::body_facing`). None of the three adds a native name: all three widen natives
    /// [`WORLD_NATIVES`] already lists, the shape checkpoints 26, 27 and 31 used.
    pub const CP36: Caps = Caps {
        null_create: true,
        body_show: true,
        body_facing: true,
        body_motion: false,
        lane_stacks: false,
        facing_ex: false,
        unit_look: false,
        ..Caps::CP35
    };
    /// FOUNDATION checkpoint 37: the checkpoint-36 answers, plus `SetUnitX`/`SetUnitY` of an **army
    /// body** (`Caps::body_motion`). The batch's other two answers widen fields it already has (an
    /// `AHad` armour aura on a dummy under `Caps::dummy_aura`, the stage's `A04Q` row on any body
    /// under `Caps::body_ability_write`), so this is the checkpoint's only new field.
    pub const CP37: Caps = Caps {
        body_motion: true,
        lane_stacks: true,
        facing_ex: true,
        unit_look: true,
        ..Caps::CP36
    };
}

/// FOUNDATION checkpoint 31: no new native name. The two answers this checkpoint adds widen natives
/// [`WORLD_NATIVES`] already lists - `IssueImmediateOrder` (a body's `berserk`) and `UnitAddAbility`
/// (an `AOae` row on a dummy) - the shape checkpoint 27's `metamorphosis` had.
pub const CP31_NATIVES: &[&str] = &[];

/// FOUNDATION checkpoint 32: one new native name, `IsUnitInRangeLoc` (the two `Fht`/`Interp` sites
/// that chase a flying dummy to within 60 of its target point). The checkpoint's other two answers
/// widen natives already listed, the shape checkpoint 27 had: `GetHeroStr`/`GetHeroAgi`/
/// `GetHeroInt` with `includeBonuses`, and the `CreateUnit*`/`Issue*Order` pair the order-only kit
/// reads ([`Caps::unit_range`], [`Caps::hero_bonus`], [`Caps::dummy_order_only`]).
pub const CP32_NATIVES: &[&str] = &["IsUnitInRangeLoc"];

/// FOUNDATION checkpoint 33: the two native names this checkpoint adds, both over one store.
///
/// * `GetPlayerState` (common.j :18665) and `SetPlayerState` (:18679) are the engine's per-player
///   counters; `ConvertPlayerState` is an identity (:13008), so the constants in common.j are the
///   integers the script passes.
///
/// The checkpoint's other answer adds no native name: a runtime `UnitAddAbility` of an order-only
/// row ([`Caps::dummy_order_add`]) is a widening of a native [`WORLD_NATIVES`] already lists, the
/// shape checkpoints 26, 27 and 32 used.
pub const CP33_NATIVES: &[&str] = &["GetPlayerState", "SetPlayerState"];

/// FOUNDATION checkpoint 34: the native names this checkpoint adds.
///
/// * `GetItemCharges` (common.j :16634) and `SetItemCharges` (:16641) read and write an item's
///   charge count - which the map uses as its per-player counters (`st`/`on`/`KN`/`mn`/`Yp`).
/// * `SetUnitMoveSpeed` (common.j :17006) had no arm before this checkpoint, so its first answer
///   (a script dummy's write) is a new name, like checkpoint 33's pair was.
///
/// The checkpoint's other two answers add no native name: the `GetUnitMoveSpeed` base row is a
/// widening of a native [`WORLD_NATIVES`] already lists, and the stat-free dummy kit is a widening
/// of `CreateUnit*` - the shape checkpoints 26, 27, 31 and 32 used.
pub const CP34_NATIVES: &[&str] = &["GetItemCharges", "SetItemCharges", "SetUnitMoveSpeed"];

/// FOUNDATION checkpoint 35: the native names this checkpoint adds.
///
/// * `GetPlayerTechCount` (common.j :19733) and `GetPlayerTechResearched` (:19698) read a player's
///   level in an upgrade - "returns player's upgrade level, or 0 if the player has not researched the
///   upgrade at all" (:19703) - and `GetPlayerTechResearched` answers the same lookup as a boolean
///   (Blizzard.j `InitSummonableCaps` :725-:735 uses it as "has this upgrade"; `open-realm`'
///   `t_jass_map.c` asserts the pair over one store: a level of 2 answers true, a level set back to 0
///   answers false).
/// * `SetPlayerTechResearched` (:19692) is the script's write over that store; `main`'s own
///   difficulty block (`:5009`-`:5120`) and `b9o` (:36400-:36530) are where the map grants levels
///   before any dispatch runs.
///
/// The checkpoint's other two answers add no native name: an `AHtb` `thunderbolt` cast is a widening
/// of `IssueTargetOrder`/`IssueTargetOrderById`, and an `AUcs` `carrionswarm` cast one of
/// `IssuePointOrder`/`IssuePointOrderLoc` - all four [`WORLD_NATIVES`] already lists, the shape
/// checkpoints 26, 27, 31 and 32 used.
pub const CP35_NATIVES: &[&str] = &["GetPlayerTechCount", "GetPlayerTechResearched", "SetPlayerTechResearched"];

/// FOUNDATION checkpoint 36: no new native name. The three answers this checkpoint adds widen
/// natives [`WORLD_NATIVES`] already lists - `CreateUnitAtLoc` (a null location), `ShowUnit` of a
/// world body and `SetUnitFacing`/`SetUnitFacingTimed` of one - so [`CP36_NATIVES`] is empty, the
/// shape checkpoints 27 and 31 had.
pub const CP36_NATIVES: &[&str] = &[];

/// FOUNDATION checkpoint 37: two new native names, both presentation.
///
/// * `BlzSetUnitFacingEx` (common.j :28738, `@patch 1.32.0.14481`) - "Same as `SetUnitFacing`, but
///   turns the unit around immediately": the facing write checkpoint 36 answers for a world body,
///   without the turn interpolation.
/// * `SetUnitLookAt` (common.j :17447) - a bone orientation ("affected by animation speed and blend
///   time"), read by nothing in the script - with `ResetUnitLookAt` (:17456), its unlock partner.
///
/// The checkpoint's other three answers add no name - `SetUnitX`/`SetUnitY` and
/// `UnitAddAbility`/`SetUnitAbilityLevel` are all in [`WORLD_NATIVES`], the shape checkpoints 26,
/// 27, 31, 32 and 36 used.
pub const CP37_NATIVES: &[&str] = &["BlzSetUnitFacingEx", "SetUnitLookAt", "ResetUnitLookAt"];

/// [`world_natives_cp32`] with the checkpoint-33 natives added (reporting only; see
/// [`CP33_NATIVES`]).
pub fn world_natives_cp33() -> Vec<&'static str> {
    let mut out = world_natives_cp32();
    for name in CP33_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// [`world_natives_cp33`] with the checkpoint-34 natives added (reporting only; see
/// [`CP34_NATIVES`]).
pub fn world_natives_cp34() -> Vec<&'static str> {
    let mut out = world_natives_cp33();
    for name in CP34_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// [`world_natives_cp34`] with the checkpoint-35 natives added (reporting only; see
/// [`CP35_NATIVES`]).
pub fn world_natives_cp35() -> Vec<&'static str> {
    let mut out = world_natives_cp34();
    for name in CP35_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// FOUNDATION checkpoint 32: the ability bases whose only effect is an *order*, so a unit carrying
/// one is inert until it is ordered (`MapData::spell_order_only_kits`).
///
/// Both are the engine's own actives, named by the CASC 3.0.1.24371 `AbilityData.slk` comment column
/// (`scratch/cp31/AbilityData.slk`): `AHtb` "Mountain King - Thunder Bolt" and `AUcs` "Dreadlord -
/// Carrion Swarm". Neither is passive or auto-cast: `Cast1` 0 (instant), no `aaut`-style behaviour,
/// and the row's whole payload is its blast (`Htb1` damage + `Dur`/`HeroDur` stun; `Ucs1` damage in
/// `aare` over `Ucs3` distance). The dummies that carry them (`e01J`, `e01H`, `e0EU`, `e0HU`) are
/// ordered in ten places - `carrionswarm` at `:16806`, `:19376`, `:26269`, `:49303` and `:55348`
/// (`ioF`), `thunderbolt` at `:21310`, `:21397`, `:27458`, `:38415` and `:49664` - and the port
/// refuses every one of those orders rather than answering `false`, which would drop the blast while
/// telling the script the cast happened (`docs/engine-external-evidence.md`
/// `engine-external:order-only-ability`).
///
/// The second element is the base's own order string, used only to *name* the refusal.
pub const ORDER_ONLY_BASES: &[(&str, &str)] = &[
    ("AHtb", "thunderbolt"),
    ("AUcs", "carrionswarm"),
    // FOUNDATION checkpoint 33: the two targeted `buff` actives the map's own helper unit and its
    // "테소로"/trapper machines carry. `Ainf` is the engine's "Inner Fire" (CASC 3.0.1.24371
    // `AbilityData.slk` comment column `X3`: "Inner Fire"), a unit-target cast whose payload is the
    // row's agreement/armour buff for `adur`/`ahdu`; `Arej` is "Rejuvination" (same column), a
    // unit-target heal over time. Neither is passive or auto-cast (`X11` 1 = "normal" target, and
    // no auto-cast field), so a unit carrying one does nothing until it is ordered, and the map
    // does order them: `innerfire` at `:25368`, `:50956`, `:50959`, `:50962`, `:64675` and
    // `rejuvination` at `:35980`, `:35983`, `:35986`, `:77391`. The port refuses those orders (the
    // damage/armour terms they would land are not modelled); admitting the row is what lets the
    // creating and ability-writing handlers run.
    ("Ainf", "innerfire"),
    ("Arej", "rejuvination"),
];

/// The configuration the layer dispatches with. It is [`Caps::CP37`] as of checkpoint 37, because
/// `SAMPLED_CLEAN` was measured under it (see the checkpoint-37 note in
/// `rust/notes/SPELL_LAYER_20261115.md`), and the episode's dispatch must be the one the pin
/// describes. Reverting to [`Caps::CP36`], [`Caps::CP35`], [`Caps::CP34`], [`Caps::CP31`],
/// [`Caps::CP30`], [`Caps::CP29`], [`Caps::CP28`], [`Caps::CP27`], [`Caps::CP26`], [`Caps::CP25`],
/// [`Caps::CP24`], [`Caps::CP23`], [`Caps::CP22`] or [`Caps::PINNED`] restores the earlier
/// behaviour; the sample must be re-measured whenever this changes.
pub const LAYER_CAPS: Caps = Caps::CP37;

/// FOUNDATION checkpoint 17: the base abilities a script dummy (`h0F5`, `h0C5`) may be given and
/// ordered to cast. Every other ability given to a dummy stays unmodelled (the path rolls back).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastKind {
    /// `Awfb` (CASC `AbilityData.slk` `code` `ANfb`, the Warsmash `CAbilityThunderBolt`):
    /// `DataA` (`Htb1`) damage, then a stun of `Dur` (`HeroDur` on a hero).
    Firebolt,
    /// `AUfa`: `DataA` (`Ufa1`) seconds of `DataB` (`Ufa2`) armour (koKR
    /// `UndeadAbilityStrings.txt` `[AUfa]` :586); `Dur` slows melee attackers of the target.
    FrostArmor,
    /// `Ablo`: `DataA` (`Blo1`) attack speed and `DataB` (`Blo2`) move speed for `Dur`
    /// (`HeroDur` on a hero) (koKR `OrcAbilityStrings.txt` `[Ablo]` :274); `DataC` is the scale.
    Bloodlust,
    /// `Aslo`: `DataA` (`Slo1`) movement speed and `DataB` (`Slo2`) attack speed reduction for
    /// `Dur` (`HeroDur` on a hero) (koKR `HumanAbilityStrings.txt` `[Aslo]` :276; Warsmash
    /// `humanUnitActives.json` `Aslo`: `MVSPDPCT` -DataA, `ATKSPD` -DataB, non-stacking).
    Slow,
    /// FOUNDATION checkpoint 30: `AUin` (the TFT `CAbilityDreadLordInferno`, parent `ANin`): a
    /// **point** cast that lands a blast at the ordered point - `DataA` (`Uin1`) impact damage in
    /// `Area` (`aare`), a `Dur`/`HeroDur` stun, then a `UnitID` (`Uin4`) summon with `DataB`
    /// (`Uin2`) seconds of timed life after `DataC` (`Uin3`) seconds of impact delay. The stun's own
    /// buff is the engine's shared `Bstu`, not the row's `abuf` (the map's rows name `BPSE` there,
    /// which is the infernal's presentation buff), so the port lands it as the unnamed stun id 0.
    /// Sources: `docs/engine-external-evidence.md` `engine-external:inferno`.
    Inferno,
    /// FOUNDATION checkpoint 35: `AHtb` (CASC `AbilityData.slk` comment "Mountain King - Thunder
    /// Bolt"): a **unit-target** cast whose payload is `DataA` (`Htb1`) damage and a `Dur`/`HeroDur`
    /// stun. Every map row leaves the damage at 0 (`A0MN`, `A0MO`, `A0EU`, `A0SI`, `A0UE`: `Htb1` 0)
    /// and the row's own `abuf` is unwritten, so the cast is the same zero-damage stun the `Awfb`
    /// arm already lands - the row's base `BuffID` (`BPSE`, a stock buff the map does not define and
    /// the script never names) is not claimed as one, exactly as the inferno arm treats it. A row
    /// that carries damage would refuse: the port has no registered source for an ability's own
    /// damage typing (the same ground `AUin`'s non-zero impact damage refuses on).
    /// Sources: `docs/engine-external-evidence.md` `engine-external:order-only-ability` and the
    /// checkpoint-35 block.
    Thunderbolt,
    /// FOUNDATION checkpoint 35: `AUcs` (CASC `AbilityData.slk` comment "Dreadlord - Carrion Swarm"),
    /// a **point** cast - the wave travels from the caster toward the ordered point, `DataA` (`Ucs1`)
    /// damage to every enemy it passes in `aare` (`Ucs4` at the far end over `Ucs3`). Only the shape
    /// whose damage is **0** is modelled: the two map rows that leave `Ucs1` 0 (`A0SI`, `A0H1`; no
    /// `abuf`, no other payload) land nothing, so the cast answers true and changes no number. The
    /// wave's channel geometry and its damage typing are what keep a damaging row refused.
    CarrionSwarm,
}

impl CastKind {
    pub fn from_base(base: &str) -> Option<Self> {
        match base {
            "Awfb" => Some(Self::Firebolt),
            "AUfa" => Some(Self::FrostArmor),
            "Ablo" => Some(Self::Bloodlust),
            "Aslo" => Some(Self::Slow),
            "AUin" => Some(Self::Inferno),
            "AHtb" => Some(Self::Thunderbolt),
            "AUcs" => Some(Self::CarrionSwarm),
            _ => None,
        }
    }

    /// The base order string (the map's own `IssueTargetOrder` strings for these bases).
    pub fn order(self) -> &'static str {
        match self {
            Self::Firebolt => "firebolt",
            Self::FrostArmor => "frostarmor",
            Self::Bloodlust => "bloodlust",
            Self::Slow => "slow",
            Self::Inferno => "dreadlordinferno",
            Self::Thunderbolt => "thunderbolt",
            Self::CarrionSwarm => "carrionswarm",
        }
    }

    /// Whether the cast names a point (`IssuePointOrder*`), not a unit.
    pub fn is_point(self) -> bool {
        matches!(self, Self::Inferno | Self::CarrionSwarm)
    }
}

/// One level of a [`CastSpec`]: the `war3map.w3a` value, else the CASC base value.
#[derive(Debug, Clone, PartialEq)]
pub struct CastLevel {
    pub data_a: f32,
    pub data_b: f32,
    pub dur: f32,
    pub hero_dur: f32,
    pub cost: f32,
    pub range: f32,
    /// `atar` words.
    pub targets: Vec<String>,
    /// `abuf` (0 when the ability names none).
    pub buff: i32,
    /// FOUNDATION checkpoint 30: `aare` (base `Area`), the blast radius an [`CastKind::Inferno`]
    /// lands its stun in. The three unit-target bases keep their base row's `-` as 0.
    pub area: f32,
    /// FOUNDATION checkpoint 30: `Uin3` (base `DataC`), the seconds between the cast and the
    /// blast. 0 is immediate; the map's two `AUin` rows are 0.
    pub impact_delay: f32,
    /// FOUNDATION checkpoint 30: `Uin4` (base `UnitID`), the unit type the blast summons, 0 when the
    /// row names none. `DataB` ([`Self::data_b`]) is that summon's timed life.
    pub summon: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CastSpec {
    pub kind: CastKind,
    pub order: String,
    /// `amsp` when the map sets it (a missile ability's travel speed).
    pub missile_speed: Option<f32>,
    pub levels: Vec<CastLevel>,
}

/// The `war3map.w3a` base of every metamorphosis row (`AEme`, the Demon Hunter's Metamorphosis).
/// FOUNDATION checkpoint 27: the base whose `metamorphosis` order swaps a unit's type.
pub const MORPH_BASE: &str = "AEme";

/// The order string an `AEme` row answers. The map overrides `aord` on none of its 15 rows, and
/// `metamorphosis` is the order `OrderId("metamorphosis")`/`IssueImmediateOrder(u,"metamorphosis")`
/// name at all 10 of the script's cast sites (`:5288`, `:11084`, `:19439`, `:25195`, `:25371`,
/// `:30869`, `:52436`, `:64678`, `:70151`, `:76829`).
pub const MORPH_ORDER: &str = "metamorphosis";

/// One level of an `AEme` row: the two unit types it swaps between and its timing.
///
/// Field ids (`war3map.w3a`): `Eme1` is the row's **normal** form unit and `Emeu` its **alternate**
/// form (`docs/engine-external-evidence.md`, `engine-external:metamorphosis-forms`), `ahdu`/`adur`
/// its "Duration - Hero"/"Duration - Normal" numbers and `amcs` its mana cost (`Eme2` is the morph
/// flags, `Eme3` the altitude-adjustment duration, `Eme4` the landing delay and `Eme5` the alternate
/// form's hit-point bonus).
///
/// A cast swaps to whichever of the pair the caster is not: from the normal form it becomes the
/// alternate form, and from the alternate form it is the revert. Both sides are what the map's own
/// table holds (`Zco` `:13080-:13106`, `Co` `:85544-:85550`, a symmetric pair), and the map's forms
/// carry the row on both sides, which is why the symmetric swap is all the port needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MorphLevel {
    /// `Eme1`@level: the normal form unit.
    pub normal: i32,
    /// `Emeu`@level: the alternate form unit.
    pub alternate: i32,
    /// `ahdu`@level: how long the other form lasts; 0 means until the ability is used again
    /// (`engine-external:metamorphosis-forms`).
    pub duration: f32,
    /// `adur`@level: the take-off hold - how long the unit stands before the swap takes effect. The
    /// map's 15 rows all set it to 0 (instant).
    pub take_off: f32,
    /// `amcs`@level: mana the cast costs.
    pub cost: f32,
}

/// One `AEme` ability: its order string and its per-level rows.
#[derive(Debug, Clone, PartialEq)]
pub struct MorphSpec {
    pub order: String,
    pub levels: Vec<MorphLevel>,
}

/// The `war3map.w3a` base of every berserk row (`Absk`; the CASC `AbilityData.slk` row's comments
/// read `Beserk`). FOUNDATION checkpoint 31.
pub const BERSERK_BASE: &str = "Absk";

/// The order string an `Absk` row answers. The map issues it at all four of its sites
/// (`:21011`, `:52287`, `:58499`, `:64830`) as `IssueImmediateOrder(u,"berserk")`, and no site uses
/// the id form.
pub const BERSERK_ORDER: &str = "berserk";

/// The `war3map.w3a` base of every dummy aura row the port models (`AOae`, the CASC `AbilityData.slk`
/// row whose comments read `Chieftain - Endurance Aura`). FOUNDATION checkpoint 31.
pub const AURA_BASE: &str = "AOae";

/// One level of an `Absk` row.
///
/// The field names are the vendored 1.31 JASS hints this repository already cites for `AEme`
/// (`https://github.com/Leginion/wc3-131-jass-hints-for-lua` `common.lua`, fetched 2026-11-16),
/// verbatim:
///
/// ```text
/// ABILITY_RLF_MOVEMENT_SPEED_INCREASE_BSK1 = ConvertAbilityRealLevelField('bsk1')
/// ABILITY_RLF_ATTACK_SPEED_INCREASE_BSK2 = ConvertAbilityRealLevelField('bsk2')
/// ABILITY_RLF_DAMAGE_TAKEN_INCREASE = ConvertAbilityRealLevelField('bsk3')
/// ```
///
/// The stock row they describe is the WC3 Berserk: `AbilityData.slk` `Absk` carries `DataA1` 0.2,
/// `DataB1` 0.5 and `DataC1` 0.5, and `DataC1` is the number this repository already holds as
/// `A11Z_DAMAGE_TAKEN` (`episode.rs`, 0.5). `bsk1`/`bsk2`/`bsk3` are `DataA`/`DataB`/`DataC` by
/// `AbilityMetaData.slk`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BerserkLevel {
    /// `bsk1`: movement-speed delta.
    pub move_speed: f32,
    /// `bsk2`: attack-speed delta.
    pub attack_speed: f32,
    /// `bsk3`: damage-taken delta, added to `1` while the buff lives.
    pub damage_taken: f32,
    /// `adur`: seconds on a non-hero caster.
    pub dur: f32,
    /// `ahdu`: seconds on a hero caster.
    pub hero_dur: f32,
}

/// One `Absk` row: its order string, its buff and its levels.
#[derive(Debug, Clone, PartialEq)]
pub struct BerserkSpec {
    pub order: String,
    /// `abuf`, 0 when the row names none.
    pub buff: i32,
    pub levels: Vec<BerserkLevel>,
}

/// One `AOae` row a script dummy may carry: the enemy movement slow the map's dummy carriers are.
/// `MapData::spell_dummy_auras` admits only rows of that shape (a negative `Oae1`, a zero `Oae2`
/// and an `atar` that names `enemies`); everything else stays unmodelled rather than approximated.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AuraSpec {
    /// `aare`, else the base row's `Area1` 900.
    pub radius: f32,
    /// `Oae1` - negative for every admitted row (a movement slow).
    pub move_speed: f32,
    /// `Oae2` - attack-speed delta, 0 for every admitted row.
    pub attack_speed: f32,
    /// `abuf`.
    pub buff: i32,
}

/// A transient aura a script dummy carries (FOUNDATION checkpoint 31): the point the dummy stands
/// at, the row's radius and deltas, and when its timed life runs out. The engine re-applies an aura
/// to whatever is inside `aare` while the carrier lives, so the port keeps the *area*, not a buff on
/// the units that happened to be inside it at the cast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AuraSource {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub move_speed: f64,
    pub attack_speed: f64,
    pub until: f64,
}

impl AuraSource {
    pub fn active(&self, now: f64) -> bool {
        now < self.until
    }

    /// Whether a unit at `(x, y)` is inside the aura at `now`.
    pub fn covers(&self, x: f64, y: f64, now: f64) -> bool {
        self.active(now) && (self.x - x).powi(2) + (self.y - y).powi(2) <= self.radius * self.radius
    }
}

/// A body's live morph: the type it now is and when it goes back (`None` = until used again).
///
/// FOUNDATION checkpoint 27. The episode keeps one per world key and presents the form instead of
/// the body's own type while it is live ([`crate::episode::EpisodeState::spell_morph_raw`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MorphForm {
    pub type_id: i32,
    /// The type the body is again when this expires.
    pub back_to: i32,
    pub until: Option<f64>,
}

impl MorphForm {
    pub fn active(&self, now: f64) -> bool {
        self.until.is_none_or(|until| now < until)
    }
}

/// A timed buff a dummy cast left on a world unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BuffKind {
    Stun,
    FrostArmor { armor: f32 },
    Bloodlust { attack_speed: f32 },
    /// Movement and attack speed reduction fractions.
    Slow { move_speed: f32, attack_speed: f32 },
    /// FOUNDATION checkpoint 31: an `Absk` row's buff - the damage-taken increase the row's `bsk3`
    /// names, added to `1` while it lives. A row with a movement or attack-speed delta is refused at
    /// the cast (`WorldHost::berserk`), so neither is carried here.
    Berserk { damage_taken: f32 },
}

impl BuffKind {
    /// Polarity for `UnitRemoveBuffs` (engine-approx: no engine-external table lists buff
    /// polarity; a stun is the target's harm, the other two are cast on friends). A berserk buff is
    /// harm on the body it lands on, and the map's own `N3o` (:20994-:21014) does exactly this: it
    /// strips the body's negative buffs and then re-orders `berserk`.
    pub fn negative(self) -> bool {
        matches!(self, Self::Stun | Self::Slow { .. } | Self::Berserk { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Buff {
    pub kind: BuffKind,
    pub level: i32,
    /// When it lands (a missile's arrival) and when it expires, on the game clock.
    pub from: f64,
    pub until: f64,
}

impl Buff {
    pub fn active(&self, now: f64) -> bool {
        self.from <= now && now < self.until
    }
}

/// The abilities in a `uabi` string at level 1 (FOUNDATION checkpoint 30): the `uabi` list a unit
/// type carries is the set of abilities a unit of that type starts with, each at level 1. An empty
/// entry and a `_` are skipped.
pub fn uabi_levels(uabi: &str) -> BTreeMap<i32, i32> {
    uabi.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty() && *entry != "_" && entry.len() == 4)
        .map(|entry| (type_id(entry), 1))
        .collect()
}

/// One army unit type's on-attack handler.
#[derive(Debug, Clone)]
pub struct OnAttackHandler {
    pub unit: String,
    pub func: FnId,
    pub name: String,
    /// `function` line in `war3map-recovered.j`.
    pub line: usize,
    /// Why the handler is not executed (empty = ported).
    pub missing: Vec<String>,
    /// World natives the handler can reach.
    pub world: Vec<String>,
    /// FOUNDATION checkpoint 22: the same reasons against [`world_natives_cp22`], i.e. what the
    /// handler would need with every checkpoint-22 native on. Reporting only: the dispatch gate
    /// reads `missing` and [`SAMPLED_CLEAN`].
    pub missing_cp22: Vec<String>,
    /// FOUNDATION checkpoint 23: the same reasons against [`world_natives_cp23`]. Reporting only.
    pub missing_cp23: Vec<String>,
    /// FOUNDATION checkpoint 24: the same reasons against [`world_natives_cp24`]. Reporting only.
    pub missing_cp24: Vec<String>,
    /// FOUNDATION checkpoint 25: the same reasons against [`world_natives_cp25`]. Reporting only.
    pub missing_cp25: Vec<String>,
    /// FOUNDATION checkpoint 26: the same reasons against [`world_natives_cp26`]. Reporting only.
    pub missing_cp26: Vec<String>,
}

impl OnAttackHandler {
    pub fn ported(&self) -> bool {
        self.missing.is_empty()
    }

    /// Statically complete under [`Caps::CP22`] (reporting only; a superset of [`Self::ported`]).
    pub fn ported_cp22(&self) -> bool {
        self.missing_cp22.is_empty()
    }

    /// Statically complete under [`Caps::CP23`] (reporting only; a superset of [`Self::ported_cp22`]).
    pub fn ported_cp23(&self) -> bool {
        self.missing_cp23.is_empty()
    }

    /// Statically complete under [`Caps::CP24`] (reporting only; a superset of [`Self::ported_cp23`]).
    pub fn ported_cp24(&self) -> bool {
        self.missing_cp24.is_empty()
    }

    /// Statically complete under [`Caps::CP25`] (reporting only; a superset of [`Self::ported_cp24`]).
    pub fn ported_cp25(&self) -> bool {
        self.missing_cp25.is_empty()
    }

    /// Statically complete under [`Caps::CP26`] (reporting only; a superset of [`Self::ported_cp25`]).
    pub fn ported_cp26(&self) -> bool {
        self.missing_cp26.is_empty()
    }
}

/// The parsed program, the post-`main` snapshot and the on-attack handler table.
#[derive(Debug)]
pub struct SpellLayer {
    pub prog: Program,
    pub init: Arc<VmState>,
    pub handlers: BTreeMap<String, OnAttackHandler>,
    /// `EVENT_PLAYER_UNIT_ATTACKED` (common.j `ConvertPlayerUnitEvent(18)`).
    pub attacked: i32,
    /// `EVENT_UNIT_DAMAGED` (common.j `ConvertUnitEvent(52)`): the event every stage body's
    /// `TriggerRegisterUnitEvent` in the spawn functions subscribes to (`Z7F` :34055).
    pub damaged: i32,
    /// Natives the permissive initialisation host answered, with call counts.
    pub init_natives: BTreeMap<String, u32>,
    /// `GetRectCenterX/Y(Oc)`: where `Z7F` (`:34048`) creates the stage body.
    pub stage_xy: (f32, f32),
    /// Triggers registered for `EVENT_PLAYER_UNIT_ATTACKED` on `Player(5)` and `Player(6)` after
    /// `main` (`ILt` `:85273-:85278`), in registration order.
    pub attack_triggers: [Vec<u32>; 2],
    /// Every literal `CreateUnit*` type in the script that is inert (see `MapData::spell_inert`).
    pub inert_types: BTreeSet<i32>,
    /// FOUNDATION checkpoint 17: castable dummy abilities by id (`MapData::spell_casts`).
    pub casts: BTreeMap<i32, CastSpec>,
    /// Dummy types whose own `uabi` holds castable abilities and otherwise only what an inert
    /// dummy may hold (`MapData::spell_dummy_kits`): type -> those abilities (level 1).
    pub dummy_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 27: every `war3map.w3a` `AEme` row by ability id
    /// (`MapData::spell_morphs`): the two units it swaps between and its `ahdu`/`adur`/`amcs`.
    pub morphs: BTreeMap<i32, MorphSpec>,
    /// FOUNDATION checkpoint 27: the own `uabi` of every unit type an `AEme` row names, at level 1
    /// (`MapData::spell_morph_forms`). A morph presents the form's own abilities, the way a
    /// `CreateUnit` of that type starts with them.
    pub forms: BTreeMap<i32, BTreeMap<i32, i32>>,
    /// FOUNDATION checkpoint 29: the `alev` of every ability a dispatch may level on a world body
    /// (`A04M` 76, `A04N` 11, `A04O` 11, `A04P` 41, `A04Q` 41, `A04R` 26, `A11S` 46), from `war3map.w3a` via [`LayerTables`]. It is
    /// the `max_level` every host clamps a `SetUnitAbilityLevel` to.
    pub body_ability_levels: BTreeMap<i32, i32>,
    /// FOUNDATION checkpoint 31: every `war3map.w3a` `Absk` row by ability id
    /// (`MapData::spell_berserks`): the fields a `berserk` cast needs.
    pub berserks: BTreeMap<i32, BerserkSpec>,
    /// FOUNDATION checkpoint 31: the `AOae` rows an admitted dummy aura can be
    /// (`MapData::spell_dummy_auras`): an enemy movement slow, by ability id.
    pub auras: BTreeMap<i32, AuraSpec>,
    /// FOUNDATION checkpoint 32: every unit type's collision size in game units
    /// (`MapData::spell_collisions`), the radius `IsUnitInRangeLoc` adds to its distance test.
    pub collisions: BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 34: every unit type's movement speed (`MapData::spell_speeds`), the
    /// type's own `umvs` or its parent's `UnitBalance.slk` `spd` row
    /// ([`crate::unit::BASE_SPEED_ROWS`]).
    pub speeds: BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 32: dummy types whose kit carries an order-only active
    /// (`MapData::spell_order_only_kits`): type -> its rows, at level 1.
    pub order_only_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 32: the order string of every [`ORDER_ONLY_BASES`] row, by ability id
    /// (`MapData::spell_order_only_rows`). An order naming one of these is refused.
    pub order_only_rows: BTreeMap<i32, String>,
    /// FOUNDATION checkpoint 34: dummy types whose kit carries only stat-free `AId1` rows
    /// (`MapData::spell_noop_kits`).
    pub noop_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 35: every rawcode the map defines as an upgrade (`MapData::spell_upgrades`),
    /// i.e. the tech ids a `GetPlayerTechCount`/`GetPlayerTechResearched` read may answer for.
    pub upgrades: BTreeSet<i32>,
    /// FOUNDATION checkpoint 32: the configuration the layer dispatches with ([`LAYER_CAPS`]).
    pub caps: Caps,
    /// FOUNDATION checkpoint 25: every order id the script can compute, decoded back to the string
    /// it was computed from ([`order_names`]). An id outside this table is one the port cannot name,
    /// so an `Issue*OrderById` of it rolls back instead of guessing.
    pub order_names: BTreeMap<i32, String>,
}

pub fn rawcode(id: i32) -> String {
    String::from_utf8_lossy(&id.to_be_bytes()).into_owned()
}

pub fn type_id(raw: &str) -> i32 {
    raw.bytes().fold(0u32, |acc, b| (acc << 8) | u32::from(b)) as i32
}

/// `UnitId(s)` / `FourCC(s)` (common.j): the first four bytes big-endian, 0 when shorter.
///
/// common.j documents `UnitId2String(FourCC("hfoo")) --> "footman"`, and `UnitId` is the same
/// encoding: one unit-type id is exactly the type's four rawcode bytes.
pub fn unit_id(raw: &str) -> i32 {
    let b = raw.as_bytes();
    if b.len() < 4 {
        return 0;
    }
    i32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// The engine's own order ids for the orders this map issues or compares, verbatim from
/// `docs/engine-external-evidence.md` `engine-external:jassdoc-order-ids` (jassdoc `common.j`,
/// fetched 2026-11-10): `stop` 851972, `holdposition` 851993, `move` 851986, `smart` 851971,
/// `patrol` 851990, `attack` 851983. The same note records `OrderId("humanbuild") == 851995`,
/// which is what shows these are engine-table values rather than the string's bytes.
const ENGINE_ORDER_IDS: [(&str, i32); 6] = [
    ("stop", 851_972),
    ("holdposition", 851_993),
    ("move", 851_986),
    ("smart", 851_971),
    ("patrol", 851_990),
    ("attack", 851_983),
];

/// `OrderId(s)`: the engine's id where `engine-external:jassdoc-order-ids` registers it, and a
/// 32-bit id that keeps two different strings apart everywhere else.
///
/// What the script does with the value is only ever equality against another `OrderId(...)` or
/// against `GetIssuedOrderId()` (`:5233`, `:11857` ... 217 call sites) and passing it to
/// `IssueTargetOrderById` (`:11883`); no site compares it with a literal
/// (`grep -c '8519[0-9][0-9]' war3map-recovered.j` is 0). The six generic orders above are the only
/// ids the registered source gives, so the ~30 ability order strings this map also names
/// (`bloodlust`, `slow`, `firebolt`, ...) fall through to FNV-1a over the whole string.
///
/// The first four bytes are not a usable fallback: `attack` and `attackonce` share `atta`, so a
/// FourCC reads the same id for two orders the script issues and compares separately, and any order
/// name shorter than four bytes would read 0, which every `GetIssuedOrderId()` comparison would then
/// match. (Checkpoint 22 correction: this doc used to say `slow` was three bytes and read 0. `slow`
/// is four characters and reads `0x736C6F77`; the collision above is the reason that survives, and it
/// was measured over the map's 34 order strings.) The hash is deterministic, dependency-free, never 0
/// and distinct for every order string in this map (test
/// `order_ids_never_merge_two_different_orders`).
///
/// This is an approximation of the engine's *values* for the ability orders only, and it cannot be
/// avoided without an ability order-id table. Nothing outside an equality comparison can observe
/// the difference.
pub fn order_id(raw: &str) -> i32 {
    if let Some((_, id)) = ENGINE_ORDER_IDS.iter().find(|(name, _)| *name == raw) {
        return *id;
    }
    let mut hash: u32 = 0x811c_9dc5;
    for byte in raw.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash as i32
}

/// `Blizzard.j` `String2OrderIdBJ` (the vendored `Blizzard.j:7636-7653`): the order id, else the
/// unit id, else 0. The script's order strings are all generic orders, so the unit-id step is the
/// engine's documented fallback rather than a live path here.
pub fn string2_order_id(raw: &str) -> i32 {
    let id = order_id(raw);
    if id != 0 {
        return id;
    }
    unit_id(raw)
}

/// The order string an engine order id names, for the ids [`ENGINE_ORDER_IDS`] registers.
///
/// FOUNDATION checkpoint 25: the `Issue*OrderById` natives take the id form, and the port is the
/// thing that produced the id, so this is the inverse of [`order_id`] over the six generic orders
/// the registered source lists. Every other id - the ~30 ability orders the map names, and the
/// unit-id form (`IssueImmediateOrderById(barracks, FourCC("hfoo"))`, common.j :19053's own
/// example) - has no order string here; [`SpellLayer::order_names`] covers the ability orders the
/// map itself writes, and anything else rolls back instead of being guessed.
pub fn order_name(id: i32) -> Option<&'static str> {
    ENGINE_ORDER_IDS.iter().find(|(_, value)| *value == id).map(|(name, _)| *name)
}

/// [`order_id`] over every string literal the script carries, so an id the map itself computed can
/// be decoded (FOUNDATION checkpoint 25). The six engine orders are inserted first, so a hash
/// collision with a script string can never shadow them; otherwise the first literal wins.
pub fn order_names(script: &str) -> BTreeMap<i32, String> {
    let mut out = BTreeMap::new();
    for (name, id) in ENGINE_ORDER_IDS {
        out.insert(id, name.to_owned());
    }
    for text in crate::jass_vm::string_literals(script) {
        out.entry(order_id(&text)).or_insert(text);
    }
    out
}

/// The permissive host `main` runs under: world natives return their declared zero value,
/// `CreateUnit*` records a VM unit, and every call is counted for the audit.
struct InitHost {
    natives: BTreeMap<String, u32>,
}

impl Host for InitHost {
    fn native(&mut self, ex: &mut Exec, st: &mut VmState, name: &str, a: &[Value]) -> Result<Value, VmError> {
        *self.natives.entry(name.to_owned()).or_default() += 1;
        Ok(match name {
            "CreateUnit" | "CreateUnitAtLoc" => {
                let owner = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                st.new_unit(VmUnit { type_id: a.get(1).map(Value::int).unwrap_or(0), owner, ..Default::default() })
            }
            "CreateTimer" | "CreateRegion" | "CreateSound" | "AddSpecialEffect" | "CreateTextTag" | "CreateMultiboard" | "CreateLeaderboard"
            | "CreateQuest" | "DialogCreate" | "CreateTimerDialog" | "CreateFogModifierRect" | "CreateItem" => {
                Value::Handle(st.alloc(HandleObj::Opaque(name.to_owned())))
            }
            // `GetRandomInt(lo, hi)` during initialisation: the low bound. Nothing the on-attack
            // layer reads is drawn in `main` (the shared `OI` is synchronised from the episode).
            "GetRandomInt" | "GetRandomReal" => a.first().cloned().unwrap_or(Value::Int(0)),
            "SetPlayerController" => {
                // FOUNDATION checkpoint 24: the write lives on the state, so a dispatch can answer
                // `GetPlayerController` from it (the stage's damage meter asks).
                if let Some(p) = a.first().and_then(|p| st.player_index(p)) {
                    st.player_controllers.insert(p, a.get(1).map(Value::int).unwrap_or(0));
                }
                Value::Null
            }
            // FOUNDATION checkpoint 18: `config` defines the start locations (`:84095`-`:84103`) and
            // assigns them (`:84104`-`:84152`); the world host answers `GetPlayerStartLocation` and
            // `GetStartLocationX/Y/Loc` from these writes.
            // FOUNDATION checkpoint 18: `StringHash` ([`crate::jass_vm::string_hash`]); a non-ASCII
            // string keeps the permissive declared zero during initialisation (the 1.30+ multi-byte
            // rule is not modelled; the world host refuses it).
            "StringHash" => Value::Int(a.first().and_then(|s| crate::jass_vm::string_hash(&s.string())).unwrap_or(0)),
            // common.j `@bug Do not use this in a global initialisation (map init) as it returns 0
            // there.` - and the same note on `OrderId2String` says it returns null. `main` is the
            // map's initialisation, so this host answers the documented zero, not a computed id:
            // a global filled here must hold what the engine would have left in it.
            "OrderId" | "String2OrderIdBJ" | "UnitId" => Value::Int(0),
            "GetUnitCurrentOrder" | "GetIssuedOrderId" => Value::Int(0),
            "OrderId2String" | "UnitId2String" => Value::Str(Arc::from("")),
            "DefineStartLocation" => {
                st.start_locs.insert(a.first().map(Value::int).unwrap_or(-1), (a.get(1).map(Value::real).unwrap_or(0.0), a.get(2).map(Value::real).unwrap_or(0.0)));
                Value::Null
            }
            "SetPlayerStartLocation" => {
                if let Some(p) = a.first().and_then(|p| st.player_index(p)) {
                    st.player_starts.insert(p, a.get(1).map(Value::int).unwrap_or(-1));
                }
                Value::Null
            }
            // common.j `MAP_CONTROL_USER` = 0, `MAP_CONTROL_COMPUTER` = 1.
            "GetPlayerController" => {
                let p = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                Value::Enum(st.player_controllers.get(&p).copied().unwrap_or(0))
            }
            // FOUNDATION checkpoint 33: `main` is the only initialisation the port runs, so what it
            // writes to the player-state store is what a dispatch later reads; a state it does not
            // write reads 0 (`VmState::player_state`). Only the two money counters are owned by the
            // store ([`PLAYER_STATE_RESOURCE_GOLD`], `.._LUMBER`); every other state a dispatch keeps
            // refusing, and during `main` this permissive host leaves it at the layer's own write
            // like any other native it does not answer.
            "SetPlayerState" => {
                if let Some(p) = a.first().and_then(|p| st.player_index(p)) {
                    if let Some(state) = a.get(1).map(Value::int) {
                        st.set_player_state(p, state, a.get(2).map(Value::int).unwrap_or(0));
                    }
                }
                Value::Null
            }
            "GetPlayerState" => {
                let p = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                Value::Int(st.player_state(p, a.get(1).map(Value::int).unwrap_or(0)))
            }
            // FOUNDATION checkpoint 35: `main` writes a player's starting techs - the difficulty
            // block `:5009`-`:5120` sets `Player(5)`/`Player(6)`'s and `b9o` (:36400-:36530) the four
            // users' - so the store the initialisation host keeps is what a dispatch later reads
            // (`VmState::player_tech`). No id is filtered here: an id the map's `w3q` does not define
            // is one no dispatch answers for either (the world host refuses it), so a write to one is
            // simply never read.
            "SetPlayerTechResearched" => {
                if let Some(p) = a.first().and_then(|p| st.player_index(p)) {
                    let id = a.get(1).map(Value::int).unwrap_or(0);
                    st.set_player_tech(p, id, a.get(2).map(Value::int).unwrap_or(0));
                }
                Value::Null
            }
            "GetPlayerTechCount" => {
                let p = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                Value::Int(st.player_tech(p, a.get(1).map(Value::int).unwrap_or(0)))
            }
            "GetPlayerTechResearched" => {
                let p = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                Value::Bool(st.player_tech(p, a.get(1).map(Value::int).unwrap_or(0)) > 0)
            }
            // The simulator runs one user, `Player(0)`; computer slots are filled. common.j
            // `PLAYER_SLOT_STATE_EMPTY` = 0, `PLAYER_SLOT_STATE_PLAYING` = 1.
            "GetPlayerSlotState" => {
                let p = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                Value::Enum(i32::from(p == 0 || st.player_controllers.get(&p) == Some(&1)))
            }
            _ => ex.prog.native_default(name),
        })
    }
}

static LAYER: OnceLock<Result<SpellLayer, String>> = OnceLock::new();

/// The process-wide layer for `script` (the first caller's script wins; the simulator has one map).
/// `inert(type)` says whether a dummy unit type carries no gameplay ability.
#[allow(clippy::type_complexity)]
pub fn layer(script: &str, inert: &dyn Fn(&str) -> bool, tables: &dyn Fn() -> LayerTables) -> Result<&'static SpellLayer, String> {
    match LAYER.get_or_init(|| build(script, inert).map(|mut l| {
        let tables = tables();
        l.casts = tables.casts;
        l.dummy_kits = tables.dummy_kits;
        l.morphs = tables.morphs;
        l.forms = tables.forms;
        l.body_ability_levels = tables.body_ability_levels;
        l.berserks = tables.berserks;
        l.auras = tables.auras;
        l.collisions = tables.collisions;
        l.speeds = tables.speeds;
        l.order_only_kits = tables.order_only_kits;
        l.noop_kits = tables.noop_kits;
        l.order_only_rows = tables.order_only_rows;
        l.upgrades = tables.upgrades;
        l
    })) {
        Ok(l) => Ok(l),
        Err(e) => Err(e.clone()),
    }
}

/// The map-data tables the layer needs from `war3map.w3a`/`w3u` (FOUNDATION checkpoints 17 and 27).
#[derive(Debug, Clone, Default)]
pub struct LayerTables {
    pub casts: BTreeMap<i32, CastSpec>,
    pub dummy_kits: BTreeMap<i32, Vec<i32>>,
    pub morphs: BTreeMap<i32, MorphSpec>,
    pub forms: BTreeMap<i32, BTreeMap<i32, i32>>,
    /// FOUNDATION checkpoint 29: the `alev` of each ability a dispatch may level on a world body
    /// (`A04M` 76, `A04N` 11, `A04O` 11, `A04P` 41, `A04Q` 41, `A04R` 26, `A11S` 46), i.e. the clamp every host's `max_level` uses.
    pub body_ability_levels: BTreeMap<i32, i32>,
    /// FOUNDATION checkpoint 31: every `war3map.w3a` `Absk` row (`MapData::spell_berserks`).
    pub berserks: BTreeMap<i32, BerserkSpec>,
    /// FOUNDATION checkpoint 31: the `AOae` rows an admitted dummy aura can be
    /// (`MapData::spell_dummy_auras`).
    pub auras: BTreeMap<i32, AuraSpec>,
    /// FOUNDATION checkpoint 32: every unit type's collision size (`MapData::spell_collisions`).
    pub collisions: BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 34: every unit type's movement speed (`MapData::spell_speeds`).
    pub speeds: BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 34: dummy types whose kit carries only stat-free `AId1` rows
    /// (`MapData::spell_noop_kits`).
    pub noop_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 32: dummy types whose kit carries an order-only active
    /// (`MapData::spell_order_only_kits`).
    pub order_only_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 32: the order string of each such row (`MapData::spell_order_only_rows`).
    pub order_only_rows: BTreeMap<i32, String>,
    /// FOUNDATION checkpoint 35: every rawcode the map's `war3map.w3q` defines as an **upgrade**
    /// (`MapData::spell_upgrades`), i.e. the ids a tech read may answer for. common.j's
    /// `GetPlayerTechCount` answers two different questions by the rawcode it is given - "For an
    /// upgrade: returns player's upgrade level ... For unit type: returns amount of units of this
    /// type" (:19703-:19704) - and the map's 110 upgrades are the only tech ids the port can price.
    pub upgrades: BTreeSet<i32>,
}

fn build(script: &str, inert: &dyn Fn(&str) -> bool) -> Result<SpellLayer, String> {
    let prog = Program::parse(&[("common.j", COMMON_J), ("Blizzard.j", BLIZZARD_J), ("war3map-recovered.j", script)]).map_err(|e| e.to_string())?;
    let mut st = VmState::new(&prog);
    let mut host = InitHost { natives: BTreeMap::new() };
    prog.init_globals(&mut host, &mut st).map_err(|e| format!("globals: {e}"))?;
    // The game runs the map script's `config` (players, teams and the force alliances,
    // `:84090`-) when the map loads, before `main`; FOUNDATION checkpoint 17 runs it first so
    // `SetPlayerTeam`/`SetPlayerAllianceStateAllyBJ` (team 0 = `Player(0..3)`, team 1 =
    // `Player(4..8)`) reach the alliance table that `IsUnitEnemy` and targets-allowed read.
    let config = prog.func("config").ok_or("no config")?;
    Exec { prog: &prog }.call(&mut host, &mut st, config, Vec::new()).map_err(|e| format!("config: {e}"))?;
    let main = prog.func("main").ok_or("no main")?;
    Exec { prog: &prog }.call(&mut host, &mut st, main, Vec::new()).map_err(|e| format!("main: {e}"))?;
    // `Noo` registers `koo` on a one-shot 0.02 s game timer (`:85366-:85368`); every episode
    // starts after it, so its game-start setup runs here. Among other things it allies the dummy
    // owner `go` = `Player(4)` (`:78810`) with each playing user (`:57210`-) and un-allies it from
    // `Player(5)`/`Player(6)` in both directions, which decides what the dummy casters may target.
    let koo = prog.func("koo").ok_or("no koo")?;
    Exec { prog: &prog }.call(&mut host, &mut st, koo, Vec::new()).map_err(|e| format!("koo: {e}"))?;
    st.ops = 0;
    let attacked = st.global(&prog, "EVENT_PLAYER_UNIT_ATTACKED").map(|v| v.int()).ok_or("EVENT_PLAYER_UNIT_ATTACKED")?;
    let damaged = st.global(&prog, "EVENT_UNIT_DAMAGED").map(|v| v.int()).ok_or("EVENT_UNIT_DAMAGED")?;
    let oc = st.global(&prog, "Oc").ok_or("Oc")?;
    let stage_xy = match oc.handle().and_then(|h| st.handles.get(h as usize)) {
        Some(HandleObj::Rect(x0, y0, x1, y1)) => ((x0 + x1) / 2.0, (y0 + y1) / 2.0),
        _ => return Err("Oc is not a rect after main".into()),
    };
    let b = st.global(&prog, "b").and_then(|v| v.handle()).ok_or("hashtable b")?;
    let mut handlers = BTreeMap::new();
    let mut rows: Vec<(i32, u32)> = st.tables.iter().filter(|(k, _)| k.0 == b | crate::jass_vm::TABLE_STORE_HANDLE && k.1 == 0).filter_map(|(k, v)| v.handle().map(|h| (k.2, h))).collect();
    rows.sort_unstable();
    for (ty, trig) in rows {
        let Some(HandleObj::Trigger(t)) = st.handles.get(trig as usize) else { continue };
        let funcs: Vec<FnId> = t
            .conditions
            .iter()
            .filter_map(|c| match c.handle().and_then(|h| st.handles.get(h as usize)) {
                Some(HandleObj::BoolExpr(crate::jass_vm::BoolExpr::Func(f))) => Some(*f),
                _ => None,
            })
            .collect();
        let Some(&func) = funcs.first() else { continue };
        let unit = rawcode(ty);
        let (reach, natives) = prog.reachable(&st, func);
        let world: Vec<String> = natives.iter().filter(|n| !is_core_native(n)).cloned().collect();
        let mut missing: Vec<String> = world.iter().filter(|n| !WORLD_NATIVES.contains(&n.as_str())).cloned().collect();
        let violations = literal_violations(&prog, &reach, inert);
        missing.extend(violations.clone());
        // FOUNDATION checkpoint 22: the same verdict with the checkpoint-22 natives on (reporting
        // only). The literal checks are identical, so this set is a subset of `missing`.
        let cp22 = world_natives_cp22();
        let mut missing_cp22: Vec<String> = world.iter().filter(|n| !cp22.contains(&n.as_str())).cloned().collect();
        missing_cp22.extend(violations.clone());
        // FOUNDATION checkpoint 23: the same again with the checkpoint-23 natives on.
        let cp23 = world_natives_cp23();
        let mut missing_cp23: Vec<String> = world.iter().filter(|n| !cp23.contains(&n.as_str())).cloned().collect();
        missing_cp23.extend(violations.clone());
        // FOUNDATION checkpoint 24: and with the checkpoint-24 natives on.
        let cp24 = world_natives_cp24();
        let mut missing_cp24: Vec<String> = world.iter().filter(|n| !cp24.contains(&n.as_str())).cloned().collect();
        missing_cp24.extend(violations.clone());
        // FOUNDATION checkpoint 25: and with the checkpoint-25 order-id natives on.
        let cp25 = world_natives_cp25();
        let mut missing_cp25: Vec<String> = world.iter().filter(|n| !cp25.contains(&n.as_str())).cloned().collect();
        missing_cp25.extend(violations.clone());
        // FOUNDATION checkpoint 26: and with the acquisition-range native on.
        let cp26 = world_natives_cp26();
        let mut missing_cp26: Vec<String> = world.iter().filter(|n| !cp26.contains(&n.as_str())).cloned().collect();
        missing_cp26.extend(violations.clone());
        if funcs.len() != 1 {
            missing.push(format!("{} conditions", funcs.len()));
            missing_cp22.push(format!("{} conditions", funcs.len()));
            missing_cp23.push(format!("{} conditions", funcs.len()));
            missing_cp24.push(format!("{} conditions", funcs.len()));
            missing_cp25.push(format!("{} conditions", funcs.len()));
            missing_cp26.push(format!("{} conditions", funcs.len()));
        }
        let f = &prog.funcs[func as usize];
        handlers.insert(unit.clone(), OnAttackHandler { unit, func, name: f.name.clone(), line: f.line, missing, world, missing_cp22, missing_cp23, missing_cp24, missing_cp25, missing_cp26 });
    }
    let attack_triggers = [Exec::player_unit_triggers(&st, attacked, 5), Exec::player_unit_triggers(&st, attacked, 6)];
    let mut inert_types = BTreeSet::new();
    for func in &prog.funcs {
        for s in &func.body {
            walk_calls(&prog, s, &mut |name, args| {
                if matches!(name, "CreateUnit" | "CreateUnitAtLoc") {
                    if let Some(Expr::Lit(Value::Int(t))) = args.get(1) {
                        if inert(&rawcode(*t)) {
                            inert_types.insert(*t);
                        }
                    }
                }
            });
        }
    }
    // Timers started from here on are the spell layer's own; the ones `main` started are not run.
    st.timers_live = true;
    Ok(SpellLayer { prog, init: Arc::new(st), handlers, attacked, damaged, init_natives: host.natives, stage_xy, attack_triggers, inert_types, casts: BTreeMap::new(), dummy_kits: BTreeMap::new(), morphs: BTreeMap::new(), forms: BTreeMap::new(), body_ability_levels: BTreeMap::new(), berserks: BTreeMap::new(), auras: BTreeMap::new(), collisions: BTreeMap::new(), speeds: BTreeMap::new(), order_only_kits: BTreeMap::new(), order_only_rows: BTreeMap::new(), noop_kits: BTreeMap::new(), upgrades: BTreeSet::new(), caps: LAYER_CAPS, order_names: order_names(script) })
}

/// Literal checks the static native set cannot express: created dummy types must be inert,
/// abilities written must be `A04M`, point damage must be undelayed.
fn literal_violations(prog: &Program, reach: &BTreeSet<FnId>, inert: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out = BTreeSet::new();
    for f in reach {
        let func = &prog.funcs[*f as usize];
        // The wrappers forward their parameters; their callers are checked instead.
        let wrapper = matches!(func.name.as_str(), "IHo" | "UnitDamagePointLoc" | "LEt");
        let mut visit = |name: &str, args: &[Expr]| {
            let lit = |i: usize| match args.get(i) {
                Some(Expr::Lit(v)) => Some(v.clone()),
                _ => None,
            };
            match name {
                "CreateUnit" | "CreateUnitAtLoc" => match lit(1) {
                    Some(Value::Int(t)) if inert(&rawcode(t)) => {}
                    Some(Value::Int(t)) => {
                        out.insert(format!("dummy {} carries abilities", rawcode(t)));
                    }
                    _ => {
                        out.insert("dummy type not literal".to_owned());
                    }
                },
                "UnitAddAbility" | "SetUnitAbilityLevel" if !wrapper => match lit(1) {
                    Some(Value::Int(a)) if a == A04M => {}
                    Some(Value::Int(a)) => {
                        out.insert(format!("{name} {}", rawcode(a)));
                    }
                    _ => {
                        out.insert(format!("{name} non-literal"));
                    }
                },
                "IHo" | "UnitDamagePointLoc" | "UnitDamagePoint" if !wrapper => match lit(1) {
                    Some(v) if v.real() == 0.0 => {}
                    _ => {
                        out.insert("delayed point damage".to_owned());
                    }
                },
                _ => {}
            }
        };
        for s in &func.body {
            walk_calls(prog, s, &mut visit);
        }
    }
    out.into_iter().collect()
}

fn walk_calls(prog: &Program, s: &Stmt, f: &mut dyn FnMut(&str, &[Expr])) {
    fn expr(prog: &Program, e: &Expr, f: &mut dyn FnMut(&str, &[Expr])) {
        match e {
            Expr::Call(c, args) => {
                f(&callee_name(prog, *c), args);
                args.iter().for_each(|a| expr(prog, a, f));
            }
            Expr::Index(_, x) | Expr::Not(x) | Expr::Neg(x) => expr(prog, x, f),
            Expr::Bin(_, a, b) => {
                expr(prog, a, f);
                expr(prog, b, f);
            }
            _ => {}
        }
    }
    match s {
        Stmt::Set(_, i, e, _, _) => {
            if let Some(i) = i {
                expr(prog, i, f);
            }
            expr(prog, e, f);
        }
        Stmt::Call(c, args, _) => {
            f(&callee_name(prog, *c), args);
            args.iter().for_each(|a| expr(prog, a, f));
        }
        Stmt::If(arms, els, _) => {
            for (c, b) in arms {
                expr(prog, c, f);
                b.iter().for_each(|s| walk_calls(prog, s, f));
            }
            els.iter().for_each(|s| walk_calls(prog, s, f));
        }
        Stmt::Loop(b, _) => b.iter().for_each(|s| walk_calls(prog, s, f)),
        Stmt::ExitWhen(e, _) => expr(prog, e, f),
        Stmt::Return(e, _) => {
            if let Some(e) = e {
                expr(prog, e, f);
            }
        }
    }
}

fn callee_name(prog: &Program, c: crate::jass_vm::Callee) -> String {
    match c {
        crate::jass_vm::Callee::Func(f) => prog.funcs[f as usize].name.clone(),
        crate::jass_vm::Callee::Native(n) => prog.natives[n as usize].clone(),
    }
}

/// Which simulated body a world unit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    Army(u32),
    Lane(usize),
    Stage,
}

/// One unit as the episode presents it to a handler.
#[derive(Debug, Clone)]
pub struct WorldUnit {
    pub body: Body,
    /// Stable VM identity (see [`body_key`]; lane rows key by their spawn id).
    pub key: u64,
    pub type_id: i32,
    pub owner: i32,
    pub x: f32,
    pub y: f32,
    pub facing: f32,
    pub life: f32,
    pub max_life: f32,
    /// Whether `life`/`max_life` are modelled (lane rows, the stage, non-hero army units with a
    /// known pool); a life read of any other unit is unmodelled.
    pub life_known: bool,
    pub abilities: BTreeMap<i32, i32>,
    /// `utyp` classification words (`ancient`, `mechanical`, ...) plus `hero` for hero types.
    pub classes: BTreeSet<String>,
    /// Current and maximum mana when the episode models this body's pool (non-hero army units),
    /// `None` otherwise (a read is then unmodelled).
    pub mana: Option<(f32, f32)>,
    /// Dummy-cast buffs active on this body, by buff id (0 = a stun with no `abuf`). Readable ids
    /// are also in `abilities`.
    pub buffs: BTreeMap<i32, Buff>,
    /// FOUNDATION checkpoint 18: a hero body's level and current STR/AGI/INT (the level's natural
    /// attribute plus permanent script changes, `hero::HeroStats::attribute`); `None` otherwise.
    pub hero: Option<(i32, [i64; 3])>,
    /// FOUNDATION checkpoint 26: the body's current order as the port can claim it
    /// (`GetUnitCurrentOrder`, common.j :19184).
    ///
    /// `Some(id)` is the order the engine holds for this body *as far as the port can establish it*:
    /// the last order the script itself wrote to it (851993 `holdposition`), or 0 when it has
    /// written none. 0 is not a placeholder: the port issues no attack order to a body - its lane
    /// and stage attacks are the engine's auto-acquired attack - and the engine answers 0 for a unit
    /// attacking on acquisition (`engine-external:hive-getunitcurrentorder`: the thread's own test
    /// prints `GetUnitCurrentOrder(GetAttacker())` inside `EVENT_PLAYER_UNIT_ATTACKED` and gets 0;
    /// the same thread, and Hive 84533, also give 0 for a unit with no order at all).
    ///
    /// `None` means the port cannot claim one: an army body the episode is walking under the
    /// player's own order (the engine would answer that order's id, `move` 851986 or `smart`
    /// 851971), or a lane row, whose walk is the lane model rather than an order. A read of such a
    /// body stays unmodelled instead of answering a value the port does not hold.
    pub order: Option<i32>,
    /// FOUNDATION checkpoint 22: the unit's `SetUnitUserData` slot (common.j :19417: "This value is
    /// not used by any standard mechanisms in Warcraft III nor in the blizzard.j"), as the episode
    /// last saw it. A write during a dispatch comes back as [`Effect::UserData`].
    pub user_data: i32,
    /// FOUNDATION checkpoint 26: the body's acquisition range (`GetUnitAcquireRange`, common.j
    /// :17065), the type's own `uacq` or its base weapon row ([`crate::episode::MapData::spell_acquire_range`]).
    /// `None` when neither carries it (a weaponless base such as `ewsp`, which is what every script
    /// dummy is), so the read stays unmodelled instead of guessing.
    pub acquire_range: Option<f32>,
    /// FOUNDATION checkpoint 22: the type's own `umvs` movement speed (`war3map.w3u"), `None`
    /// when the type does not override it - then the base SLK row the .w3x does not carry decides
    /// the speed. Checkpoint 34 carries that row ([`SpellLayer::speeds`], the parent's
    /// `UnitBalance.slk` `spd`) and answers it under [`Caps::speed_base`]; a parent outside the 16
    /// base rows still rolls back instead of guessing.
    pub move_speed: Option<f32>,
    /// FOUNDATION checkpoint 28: the body's propulsion window in **radians**, the unit of
    /// `GetUnitPropWindow` (common.j :17073-:17079). It is the type's own `war3map.w3u` `uprw`
    /// (degrees) or its parent's `propWin` ([`crate::unit::BASE_PROP_WINDOW_ROWS`]) - both degrees,
    /// converted at the read - and the episode's last `SetUnitPropWindow` write wins over it
    /// ([`Effect::PropWindow`]). The map itself uses the value as a per-unit busy flag: it writes
    /// 64° while a scripted animation runs and tests `*bj_RADTODEG != 64.` before starting one.
    pub prop_window: Option<f32>,
    /// FOUNDATION checkpoint 29: the body's **default** propulsion window in **degrees**, the unit
    /// `GetUnitDefaultPropWindow` (common.j :17098-:17108) answers: the type's own `uprw`, else the
    /// parent's `propWin`, with no script write applied (that is [`WorldUnit::prop_window`]).
    /// Nothing in this script reads it; it is carried so the native answers the row instead of
    /// staying half-modelled. See [`Caps::default_values`].
    pub prop_window_default: Option<f32>,
}

/// Handlers whose dispatch never reached an unmodelled native over the sample
/// (`tests::sampled_dispatch_is_clean_for_exactly_these_handlers`: 100 attacks on a lane row and 100
/// on the stage, each at initial and at full army mana, timers run 30 s after each), measured under
/// [`LAYER_CAPS`]. With the statically complete handlers these are the handlers the episode
/// dispatches. A handler outside the set keeps its fixed `SKILL_ROWS` proc for every attack: falling
/// back only on the attacks whose path rolled back would make the fallback conditional on the
/// handler's own draws (a proc branch that rolls back re-rolls the fixed proc, squaring its chance).
///
/// Checkpoint 16 measured this set under `Caps::PINNED` (54). Checkpoint 22 measured it again under
/// `Caps::CP22` and found 73: the 19 added by the unit-event and body-state natives are `h01Y`,
/// `h02Q`, `h02T`, `h02X`, `h02Y`, `h03S`, `h043`, `h04I`, `h04U`, `h05D`, `h077`, `h07I`, `h07R`,
/// `h08I`, `h09X`, `h0BI`, `h0BQ`, `h0C8`, `h0CP`. Checkpoint 23 measured it under `Caps::CP23`
/// (which the layer dispatched with up to checkpoint 24) and found 78: `H093`, `H0BV`, `h08P`,
/// `h09Q` and `h0CM` are the five the trigger-object answers and `IsUnitOwnedByPlayer` added.
/// Checkpoint 24 re-measured under `Caps::CP24` and found the same 78: the stage-script answers
/// (`CreateUnit` of a stage body, `A904`/`A04Q` on one, `GetPlayerController`) are not on any
/// on-attack handler's path, so the batch's value is the stage body's real subscription, not more
/// dispatched handlers. Checkpoint 25 re-measured under `Caps::CP25` and found **80**: the order-id
/// arms close every `OrderId` rollback the sample used to hit, and the by-id decoder (which now
/// names the ids the script itself computed, not just the six registered engine orders) lets two
/// more handlers finish - `H0CL` and `h00U`, both of which ride the `frostarmor`/`bloodlust` by-id
/// casts the port already models. Every other handler that names a checkpoint-25 native still
/// reaches a native the port does not model (`GetUnitCurrentOrder` of a body, an attribute-bonus
/// read, an unmodelled dummy base), so it stays out. Checkpoint 26 re-measured under `Caps::CP26`
/// and found **81**: the body's current order (`GetUnitCurrentOrder` of an army body) and its
/// acquisition range (`GetUnitAcquireRange`, the read on the next line of `fPt` :5224) close every
/// rollback of that pair - `h09V` is the one handler they finish. The eleven handlers that name the
/// pair but still roll back (the metamorphosis family) move far further than before - `F0t` :11068
/// from 0 to 360 of 400, `sGo` from 0 to 336, `Lbt` :19433 and `Lit` from 0 to 200 - and stop at the
/// next real model: the body's own `IssueImmediateOrder(u,"metamorphosis")`, a unit replacement.
/// Checkpoint 27 modelled that replacement (the `AEme` row's other form, its `ahdu` duration and
/// its `amcs` cost) and re-measured under `Caps::CP27`, finding **82**: `H091` (`Lbt` :19433) is the
/// one handler the cast finishes - its every rollback was `IssueImmediateOrder metamorphosis`.
/// Every other handler that named the cast moves deeper but still stops on something else: `H09E`
/// (`Qat` :25178) 140 -> 280 on `GetHeroStr with bonuses` and `UnitAddAbility A0CH on a dummy`,
/// `H0B2` (`UxF` :30838) 176 -> 193 on a timer's `GetUnitMoveSpeed`/null location, `H0BL` (`g6o`
/// :52419) now runs its cast branch and stops on `GetItemCharges`, and the four `xPF` :76810 bodies
/// (`H0BD`/`H0BE`/`H0BZ`/`H0C0`) reach their post-cast `TriggerExecute` machine, whose timers hit
/// `BlzPauseUnitEx of a world unit` and `UnitAddAbility A16L on a dummy`. The census no longer
/// names the metamorphosis order at all. Checkpoint 28 answered two natives and re-measured under
/// `Caps::CP28`, finding **84**: `H05N` and `H0A5` (one `lWF` :58764 body, whose only rollback was
/// `MathRound of an exact half` in a timer) are the two the `MathRound` tie finishes. Two things
/// left the census without finishing a handler - the prop window (H090 0 -> 270, h02U 0 -> 310,
/// h03L 0 -> 360, h0CI 0 -> 284) and the tie itself (h032, h040, h09Y stop on a dummy base they had
/// never reached) - which is the same *depth* shape the earlier checkpoints recorded. Checkpoint 29
/// answered the default-value pair, the three level-carrying row writes on a body (`A04P`, `A04R`,
/// `A11S`) and a body's `PauseUnit`/`BlzPauseUnitEx`, and re-measured under `Caps::CP29`, finding
/// **92**: `h012`, `h058`, `h07Z` (their only stop was a body's pause), `h06T` (`A04R`), `h07L`
/// (`A04R`), `h07J` and `h08G` (`A11S`), and `h0BF` are the eight. Nothing dropped.
/// Checkpoint 30 answered the hero base's `targType` (`Hvwd`), the bear-form pair's two level natives
/// (`UnitRemoveAbility`, `IncUnitAbilityLevel`) with the four rows they level, and the `AUin` point
/// cast, and re-measured under `Caps::CP30`, finding **146**: `H08E`, `H097`, `H098`, `H09B`, `H09I`,
/// `H0B1`, `H0BD`, `H0BE`, `H0BK`, `H0BX`, `H0BY`, `H0BZ`, `H0C0`, `h01V`, `h02A`, `h02B`, `h02C`,
/// `h02W`, `h02Z`, `h030`, `h035`, `h03A`, `h03L`, `h03O`, `h03V`, `h041`, `h047`, `h048`, `h04G`,
/// `h059`, `h05C`, `h05F`, `h06U`, `h06V`, `h081`, `h08F`, `h09J`, `h09U`, `h0A1`, `h0BB`, `h0BM` are the
/// 41 the batch finishes, and nothing dropped; the dummy-facing lever (§4) then adds `h087` and
/// `h0B7`, for **148** (probe run 43730492143). The checkpoint-29 column of the same run reads 105,
/// not checkpoint 29's 92: the ability tables (`casts`, `dummy_kits`, the presented `uabi`) are not
/// behind a [`Caps`] field - the shape checkpoint 17's four bases also had - so the 34 dummy types
/// whose only ability is an `AUin` row open under every configuration, and the 13 handlers that
/// column gains (`H08Y`, `H09G`, `H09H`, `h01Q`, `h032`, `h046`, `h04E`, `h08Q`, `h09Y`, `h0A0`,
/// `h0A3`, `h0CD`, `h0CK`) are the ones whose dummy the table now admits. The set is pinned exactly because that is a measurement, not an assumption.
/// Checkpoint 31 answered a world body's `berserk` cast (`Absk`), an `AOae` aura row on a script
/// dummy (an area the lane walk reads) and the `stop` order, and re-measured under `Caps::CP31`,
/// finding **153**: `h03B` (`CBt` :7739, `A06N`), `h03Z` (`tht` :70912, `A0GF`), `h09M` (`t1o`
/// :70129) and `h0CE` (`F1o` :11114) (both `A109`) are the four the aura finishes, and `h02E`
/// (`Mjo` :20743) is the one `stop` finishes. Nothing dropped. The handlers the same levers moved
/// deeper rather than finishing are the depth shape every checkpoint since 25 recorded: `h02U`
/// (`wAF` :74534) 346 -> 346 but its 54 failures are now the timer's `SetUnitX of a world unit`
/// instead of the berserk order, `H090` (`xpF` :77495) 306 -> 346 likewise, `h0AV` (`XHt` :32906)
/// 174 -> 200 on `dreadlordinferno out of range`, `H095` (`Eht` :10670) 166 -> 364 on
/// `IsUnitInRangeLoc`, `H09E` (`Qat` :25178) 280 -> 348 on `GetHeroStr with bonuses`, and `h03N`
/// (`p6o` :64034) 180 -> 200 on `A0GN`, the `AHad` armour aura the dummy still carries. Two aura
/// carriers stay refused for a reason this checkpoint could not close: `h00P` (`OYo` :22944,
/// `e00K`) and `h02P` (`oYo` :63034, `e03Y`) create the carrier with **no timed life**, and the
/// script can still remove such a unit later (57 `RemoveUnit` sites, several on stored handles), so
/// the port refuses instead of giving it an unbounded area.
/// Checkpoint 32 answered `IsUnitInRangeLoc` (the collision term included), the three hero attribute
/// reads with `includeBonuses`, and the creation of a dummy whose kit carries an order-only active
/// (`e01J`'s `AHtb`/`AUcs`), and re-measured under `Caps::CP32`, finding **166**: `H095` (`Eht`
/// :10670) is the one `IsUnitInRangeLoc` finishes (its 36 rollbacks were the flying dummy's 60-unit
/// test); `H09A`/`H0AY` (`XOo` :33047, a timer), `H09D` (`vat` :74001), `H09E` (`Qat` :25178),
/// `H0AB` (`gJF` :52632) and `H0AE` (`PJF` :24130) are the six hero-bonus reads; and `h03M` (`J4o`
/// :16644), `h03Y`/`h076` (`fvo` :52165), `h05I` (`Oio` :23399), `h0A6` (`tmF` :71034) and `h0BC`
/// (`nAF` :61401) are the six handlers whose only rollback was the `e01J` creation. `h029` (`ioF`
/// :55337) does **not** finish: it is one of the two `e01J` sites that order the dummy, and its
/// `carrionswarm` is now refused at the order (`timer:IssuePointOrderLoc carrionswarm on an ability
/// the port does not model`), which is the honest place to stop rather than dropping a 6000-damage
/// wave. Nothing dropped, and the checkpoint-31 column of the same run still reads 153, so every new
/// answer is behind its own [`Caps`] field.
/// Checkpoint 33 answered the player-state pair (`GetPlayerState`/`SetPlayerState` over the two money
/// counters), a runtime `UnitAddAbility` of an order-only row on a dummy, and made a null location
/// read as the map origin, and re-measured under `Caps::CP33`, finding **168**: `h0AC` (`Gso` :14248)
/// is the one handler whose only rollback was `GetPlayerState` (:14264, the attacker's lumber), and
/// `H08Z` (`KtF` :18790) the one whose dummy is given `A0UE` - an `AHtb` row, already an order-only
/// base, but written by `UnitAddAbility` instead of carried in `uabi`, which is the write this
/// checkpoint admits. Nothing dropped. The other handlers the three answers move are the depth shape
/// every checkpoint since 25 recorded: `h04Q` (`oGt` :62764) now stops at `GetItemCharges` (:61557),
/// `H0B2`/`H0B3` (`UxF` :30838, `cxF` :38588) at a `GetUnitMoveSpeed` of a type with no `umvs`,
/// `h04B` (`FFF` :11827) at `SetUnitMoveSpeed` and the `h0BH` dummy, and `h06A` (`typF` :78547) at the
/// `e0MB` dummy its timer creates.
/// Checkpoint 37 answered `SetUnitX`/`SetUnitY` of an **army body** (`Caps::body_motion`), the two
/// ladder rows `lEt`/`HEt` stack and the `Aegr` row `OUt` stacks (`Caps::lane_stacks`), and two
/// presentation natives (`BlzSetUnitFacingEx`, `SetUnitLookAt`/`ResetUnitLookAt`,
/// `Caps::facing_ex`/`Caps::unit_look`), and re-measured under `Caps::CP37`, finding **194**:
/// `h09N` (`lgt` :58959), `h09W` (`Ogo` :23368), `h0A2` (`X3o` :32699) and `h0CB` (`vFo` :73681) are
/// the four the body's move finishes (the first three were 308/396/368 of 400 and `h0CB` 0, each
/// stopping on that one native), `h031` (`kWo` :56723), `h03X` (`gRo` :52948), `h05E` (`DBt` :9015),
/// `h07M`/`h0BW` (`Qko` :25346) and `h0AD` (`pko` :64648) the six the `A04N`/`A04O`/`A04Q` writes
/// finish, and `h057` (`AiF` :6263) the one the bone-look pair finishes. Nothing dropped. The
/// handlers the same levers moved deeper rather than finishing are the depth shape every checkpoint
/// since 25 recorded: `h06H` (`rTt` :68504) 0 -> 0, now on `IssueTargetOrder attack to a world unit`
/// and `KillUnit of a world unit` instead of the move; `h067` (`vUF` :73878) 274 -> 356 and `h0AF`
/// 275 -> 357 on the `h04O`/`h088` dummies their timers create; and `H090` (`xpF` :77495) /
/// `h02U` (`wAF` :74534) still 346, their 54 rollbacks now the same timer's `SetUnitX on a lane
/// body` (a lane row walks a one-number track, so the write stays refused).
pub const SAMPLED_CLEAN: [&str; 194] = [
    "H05N", "H08E", "H08J", "H08W", "H08X", "H08Y", "H08Z", "H091", "H093", "H095", "H097", "H098", "H09A", "H09B", "H09C", "H09D", "H09E", "H09G",
    "H09H", "H09I", "H0A5", "H0AB", "H0AE", "H0AY", "H0B1", "H0B2", "H0B3", "H0B4", "H0B5", "H0BD", "H0BE", "H0BK", "H0BL", "H0BO", "H0BV", "H0BX",
    "H0BY", "H0BZ", "H0C0", "H0CL", "h00U", "h00W", "h012", "h013", "h01L", "h01Q", "h01S", "h01T", "h01V", "h01W", "h01X", "h01Y", "h025", "h026",
    "h028", "h02A", "h02B", "h02C", "h02E", "h02F", "h02G", "h02H", "h02I", "h02J", "h02K", "h02L", "h02O", "h02Q", "h02R", "h02S", "h02T", "h02W",
    "h02X", "h02Y", "h02Z", "h030", "h031", "h032", "h033", "h034", "h035", "h03A", "h03B", "h03H", "h03I", "h03J", "h03K", "h03L", "h03M", "h03O",
    "h03S", "h03U", "h03V", "h03X", "h03Y", "h03Z", "h041", "h043", "h044", "h045", "h046", "h047", "h048", "h04E", "h04F", "h04G", "h04H", "h04I",
    "h04Q", "h04U", "h055", "h057", "h058", "h059", "h05C", "h05D", "h05E", "h05F", "h05G", "h05H", "h05I", "h05J", "h05S", "h05V", "h05W", "h06N",
    "h06T", "h06U", "h06V", "h071", "h072", "h073", "h076", "h077", "h07G", "h07I", "h07J", "h07L", "h07M", "h07N", "h07R", "h07Z", "h081", "h085",
    "h086", "h087", "h08F", "h08G", "h08H", "h08I", "h08P", "h08Q", "h09J", "h09K", "h09L", "h09M", "h09N", "h09Q", "h09R", "h09U", "h09V", "h09W",
    "h09X", "h09Y", "h09Z", "h0A0", "h0A1", "h0A2", "h0A3", "h0A6", "h0A7", "h0A9", "h0AC", "h0AD", "h0B7", "h0BA", "h0BB", "h0BC", "h0BF", "h0BI",
    "h0BJ", "h0BM", "h0BQ", "h0BW", "h0C8", "h0CA", "h0CB", "h0CD", "h0CE", "h0CF", "h0CJ", "h0CK", "h0CM", "h0CP",
];

/// What a handler did to the simulated world, in call order.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Raw `UnitDamageTarget`/`UnitDamagePoint` amount with its JASS attack and damage types
    /// (`ConvertAttackType(n)` / `ConvertDamageType(n)`).
    Damage { target: Body, amount: f32, attack: i32, damage: i32 },
    /// A world unit's ability level after an `UnitAddAbility`/`SetUnitAbilityLevel`. `key` is the
    /// body's world key, so the episode can keep the level per body
    /// (`EpisodeState::spell_ability_levels`) and present it to a later read; the lane-row arms
    /// additionally land it on the row's own field where the row has one (`A04M` `a04m`, `A11S`
    /// `a11s`). FOUNDATION checkpoint 29 widened this from `A04M` alone.
    Level { target: Body, key: u64, ability: i32, level: i32 },
    /// A world unit's mana after `SetUnitState(u, UNIT_STATE_MANA, v)` (clamped to [0, max]).
    Mana { target: Body, value: f32 },
    /// A lane body's life after `SetUnitState(u, UNIT_STATE_LIFE, v)` (not damage: no armour, no
    /// damage-taken factor; clamped to [0, max life]).
    Life { target: Body, value: f32 },
    /// A dummy cast landed a buff (FOUNDATION checkpoint 17); `id` 0 is an unnamed stun.
    Buff { target: Body, key: u64, id: i32, buff: Buff },
    /// `UnitRemoveBuffs(u, positive, negative)`.
    Unbuff { target: Body, key: u64, positive: bool, negative: bool },
    /// FOUNDATION checkpoint 26: `IssueImmediateOrder(u,"holdposition")` on a world body. The
    /// order becomes the body's current order (that is what `fPt` :5224 then reads back, and why a
    /// body that has been held answers `holdposition` to a later `GetUnitCurrentOrder`). It changes
    /// no number the episode simulates: the port models no chase for a body, and a body holding
    /// position still attacks a target in range, which is the lane attack the port already runs.
    Order { target: Body, key: u64, id: i32 },
    /// FOUNDATION checkpoint 27: `IssueImmediateOrder(u,"metamorphosis")` on a world body swapped
    /// the body's type to `to` (an `AEme` level's other form) until `until` (`None` = until the
    /// ability is used again). The episode keeps it as [`MorphForm`] and presents that type - its
    /// abilities, classes, pools, speed, acquisition range and on-attack handler - while it is live.
    Morph { target: Body, key: u64, from: i32, to: i32, until: Option<f64> },
    /// FOUNDATION checkpoint 22: `SetUnitUserData(u, value)` on a world body. It changes no unit
    /// number (common.j :19417), but the map uses the slot as an array index (the 13 damage meters
    /// of checkpoint 20), so the episode keeps it per body key.
    UserData { target: Body, key: u64, value: i32 },
    /// FOUNDATION checkpoint 28: `SetUnitPropWindow(u, radians)` on a world body. The engine keeps
    /// the value as the unit's own propulsion window, so the episode keeps it per body key and a
    /// later `GetUnitPropWindow` answers it. The map writes 64° through `SetUnitPropWindowBJ` as a
    /// busy flag (`:7755` and 7 more).
    PropWindow { target: Body, key: u64, value: f32 },
    /// FOUNDATION checkpoint 31: a script dummy carrying an [`AURA_BASE`] row. The dummy stands at
    /// `source`'s point for its timed life, so the episode keeps the area and lands its movement
    /// delta on whatever is inside it while it lasts. `unit` is the dummy's identity (its index in
    /// the VM's append-only unit list), so a later presentation of the same dummy replaces it.
    Aura { unit: u64, source: AuraSource },
    /// FOUNDATION checkpoint 33: `SetPlayerState(player, state, value)` on one of the two money
    /// counters. The VM's store already holds the write (`VmState::player_states`), so later reads in
    /// the same dispatch see it; this carries it to the episode, which mirrors it on the purse it
    /// owns (`Player(0)`, [`Body::Army`]'s owner) and ignores a write to any other player's purse
    /// (the map's own computer players, whose gold no episode number reads).
    PlayerState { player: i32, state: i32, value: i32 },
    /// FOUNDATION checkpoint 36: `SetUnitFacing`/`SetUnitFacingTimed` on a world body - the body's
    /// facing in degrees (`Effect::PropWindow`'s sibling). The host's own table already answers the
    /// rest of the dispatch; this carries the write to the episode, which keeps it per body key so a
    /// later dispatch presents the body facing what the script set.
    Facing { target: Body, key: u64, value: f32 },
    /// FOUNDATION checkpoint 37: `SetUnitX`/`SetUnitY` on an **army body** - the body's coordinate
    /// after the write (`x` and `y` are both carried, because each native writes one number and the
    /// other is the body's own). The map's effect machines move the unit they attack or animate with
    /// (`cFo` :37719 steps the attacker 200 units behind its target, `OZf`-family timers walk it, and
    /// `rTt` :68534 moves it 300 units off its target before re-ordering the attack), which is real
    /// motion in the engine: the episode moves the unit's own station, so the next dispatch presents
    /// and reads the body where the script put it. A lane row and the stage keep refusing the write
    /// ([`Caps::body_motion`]).
    Position { target: Body, key: u64, x: f32, y: f32 },
    /// FOUNDATION checkpoint 35: a `SetPlayerTechResearched` write - the player's level in an
    /// upgrade. The VM's store already holds it (`VmState::player_techs`), so a later read in the same
    /// dispatch sees it; this carries it to the episode, which mirrors a write to `Player(0)` (the
    /// army's owner, whose upgrade levels the episode already tracks as the attack-damage table it
    /// owns - `EpisodeState::levels`) and ignores a write to any other player's table (the map's own
    /// stage and lane players).
    Tech { player: i32, upgrade: i32, level: i32 },
}

/// The episode side of the bridge.
pub struct WorldHost<'w> {
    pub units: &'w [WorldUnit],
    /// Max level per ability a handler may write (`alev`).
    pub max_level: &'w BTreeMap<i32, i32>,
    pub effects: Vec<Effect>,
    /// Point-damage hits on army units: the port has no army hit points.
    pub dropped_army_hits: u32,
    /// `IsUnitType` enum values (`UNIT_TYPE_*` globals) to classification words.
    pub unit_types: &'w BTreeMap<i32, &'static str>,
    /// Dummy types a handler may create (inert: see `MapData::spell_inert`).
    pub inert: &'w BTreeSet<i32>,
    /// The engine's own random stream (`GetRandomReal`), a uniform draw in [0, 1).
    pub rng: &'w mut dyn FnMut() -> f64,
    /// Mana written during this dispatch, by unit key (later reads see it).
    pub mana_set: BTreeMap<u64, f32>,
    /// Lane life written during this dispatch, by unit key.
    pub life_set: BTreeMap<u64, f32>,
    /// Castable dummy abilities (`SpellLayer::casts`).
    pub casts: &'w BTreeMap<i32, CastSpec>,
    /// Dummy types that come with castable abilities (`SpellLayer::dummy_kits`).
    pub kits: &'w BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 27: the `AEme` rows a body's own abilities can name
    /// (`SpellLayer::morphs`).
    pub morphs: &'w BTreeMap<i32, MorphSpec>,
    /// FOUNDATION checkpoint 31: the `Absk` rows a body's own abilities can name
    /// (`SpellLayer::berserks`).
    pub berserks: &'w BTreeMap<i32, BerserkSpec>,
    /// FOUNDATION checkpoint 31: the `AOae` rows an admitted dummy aura can be
    /// (`SpellLayer::auras`).
    pub auras: &'w BTreeMap<i32, AuraSpec>,
    /// FOUNDATION checkpoint 32: every unit type's collision size in game units
    /// (`SpellLayer::collisions`), the radius `IsUnitInRangeLoc` adds to its distance test.
    pub collisions: &'w BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 34: every unit type's movement speed (`SpellLayer::speeds`), the
    /// type's own `umvs` or its parent's `UnitBalance.slk` `spd` row, the base
    /// `GetUnitMoveSpeed` answers under [`Caps::speed_base`].
    pub speeds: &'w BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 32: dummy types whose kit carries an order-only active
    /// (`SpellLayer::order_only_kits`), and which may therefore be created without the port
    /// being able to cast their rows ([`Caps::dummy_order_only`]).
    pub order_only_kits: &'w BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 34: dummy types whose kit carries only stat-free `AId1` rows
    /// ([`SpellLayer::noop_kits`]), which may be created under [`Caps::dummy_noop_kit`].
    pub noop_kits: &'w BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 32: the order string each order-only row answers
    /// (`SpellLayer::order_only_rows`); an order naming one is refused, not answered `false`.
    pub order_only_rows: &'w BTreeMap<i32, String>,
    /// FOUNDATION checkpoint 35: the rawcodes the map defines as upgrades
    /// (`SpellLayer::upgrades`). A tech read or write naming one of these is answered from the VM's
    /// tech store; anything else keeps refusing (for a unit type the native counts units, which the
    /// port does not hold).
    pub upgrades: &'w BTreeSet<i32>,
    /// FOUNDATION checkpoint 27: the own `uabi` of each morph form type, at level 1
    /// (`SpellLayer::forms`).
    pub forms: &'w BTreeMap<i32, BTreeMap<i32, i32>>,
    /// Buffs landed (`Some`) or stripped (`None`) during this dispatch, by unit key and id.
    pub buff_set: BTreeMap<u64, BTreeMap<i32, Option<Buff>>>,
    /// FOUNDATION checkpoint 28: the value a dispatch wrote with `SetUnitPropWindow`, by unit key
    /// (a later read in the same dispatch sees it, like `mana_set`/`life_set`).
    pub prop_window_set: BTreeMap<u64, f32>,
    /// FOUNDATION checkpoint 36: each world body's `SetUnitFacing`/`SetUnitFacingTimed` value, in
    /// degrees, by world key ([`Caps::body_facing`]). The host answers the rest of the dispatch from
    /// it and the write comes back as [`Effect::Facing`] for the next one.
    pub facing_set: BTreeMap<u64, f32>,
    /// FOUNDATION checkpoint 22: the `Caps` this dispatch answers under ([`LAYER_CAPS`] wins in
    /// the episode; the checkpoint-22 tests pass [`Caps::CP22`]).
    pub caps: Caps,
    /// FOUNDATION checkpoint 24: the stage body whose spawn function is running. While it is
    /// `Some(k)`, `CreateUnit(Player(5),<STAGES[k].unit>,…)` is the script creating that body and
    /// adopts the presented one ([`stage_body_key`]) instead of making a dummy.
    pub stage_index: Option<usize>,
    /// FOUNDATION checkpoint 25: the ids the script can compute, decoded to their order strings
    /// ([`SpellLayer::order_names`]).
    pub order_names: &'w BTreeMap<i32, String>,
}

/// Targets allowed (Hive "Targets Allowed - Categorized", thread 370653) of `flags` for `t`, cast
/// by a unit of `caster_owner` (never `t` itself: a dummy is never a world unit). `ally` is the
/// caster owner's alliance toward `t`'s owner. Err when a flag or a class of `t` is unknown.
pub fn targets_allow(flags: &[String], caster_owner: i32, t: &WorldUnit, ally: bool, alive: bool) -> Result<bool, String> {
    let mut set: BTreeSet<&str> = BTreeSet::new();
    for f in flags {
        let f = f.trim();
        let canon = match f {
            "" | "_" => continue,
            "enemy" | "enemies" => "enemy",
            "allies" | "allied" => "allied",
            "friend" => {
                set.insert("allied");
                "player"
            }
            "notself" => {
                set.extend(["enemy", "neutral", "allied"]);
                "player"
            }
            "air" | "ground" | "structure" | "ward" | "item" | "tree" | "wall" | "debris" | "decoration" | "bridge" | "self" | "player" | "neutral"
            | "vulnerable" | "invulnerable" | "hero" | "nonhero" | "alive" | "dead" | "organic" | "mechanical" | "sapper" | "nonsapper" | "ancient"
            | "nonancient" => f,
            other => return Err(format!("targets allowed word {other}")),
        };
        set.insert(canon);
    }
    let category = |words: &[&'static str], default: &[&'static str], have: &dyn Fn(&str) -> bool| {
        let chosen: Vec<&str> = words.iter().copied().filter(|w| set.contains(w)).collect();
        let chosen = if chosen.is_empty() { default.to_vec() } else { chosen };
        chosen.into_iter().any(have)
    };
    let targ: BTreeSet<&str> = t.classes.iter().filter_map(|c| c.strip_prefix("targ:")).collect();
    if targ.is_empty() {
        return Err("target's targeted-as is unknown".into());
    }
    let relation = if t.owner == caster_owner {
        "player"
    } else if ally {
        "allied"
    } else if (12..=15).contains(&t.owner) {
        "neutral"
    } else {
        "enemy"
    };
    let class = |c: &str| t.classes.contains(c);
    Ok(category(&["air", "ground", "structure", "ward", "item", "tree", "wall", "debris", "decoration", "bridge"], &["ground", "air", "structure"], &|w| targ.contains(w))
        && category(&["self", "player", "allied", "neutral", "enemy"], &["self", "player", "allied", "neutral", "enemy"], &|w| w == relation)
        && category(&["vulnerable", "invulnerable"], &["vulnerable"], &|w| (w == "invulnerable") == class("invulnerable"))
        && category(&["hero", "nonhero"], &["hero", "nonhero"], &|w| (w == "hero") == class("hero"))
        && category(&["alive", "dead"], &["alive"], &|w| (w == "alive") == alive)
        && category(&["organic", "mechanical"], &["organic", "mechanical"], &|w| (w == "mechanical") == class("mechanical"))
        && category(&["sapper", "nonsapper"], &["sapper", "nonsapper"], &|w| (w == "sapper") == class("sapper"))
        && category(&["ancient", "nonancient"], &["ancient", "nonancient"], &|w| (w == "ancient") == class("ancient")))
}

/// The handle every world unit gets in the VM, keyed by its body.
pub fn body_key(body: Body) -> u64 {
    match body {
        Body::Army(uid) => (1 << 40) | u64::from(uid),
        Body::Lane(i) => (2 << 40) | i as u64,
        Body::Stage => 3 << 40,
    }
}

/// One stage body's key: each spawn is a new unit (`Z7F` creates one, `A1F` the next), so the
/// index is part of the identity (FOUNDATION checkpoint 24: `CreateUnit` in the script's own spawn
/// function interns this key).
pub fn stage_body_key(index: usize) -> u64 {
    body_key(Body::Stage) | index as u64
}

/// A lane row's key: its spawn id when it has one (`LaneRow::sid`), else its index.
pub fn lane_key(index: usize, sid: u64) -> u64 {
    if sid > 0 {
        (4 << 40) | sid
    } else {
        body_key(Body::Lane(index))
    }
}

impl WorldHost<'_> {
    fn world(&self, st: &VmState, v: &Value) -> Option<&WorldUnit> {
        let key = st.unit(v)?.host_key?;
        self.units.iter().find(|u| u.key == key)
    }

    fn xy(&self, st: &VmState, v: &Value) -> Result<(f32, f32, f32), VmError> {
        match st.unit(v) {
            // FOUNDATION checkpoint 36: a `SetUnitFacing`/`SetUnitFacingTimed` this dispatch made on a
            // world body answers the rest of the dispatch ([`Caps::body_facing`]).
            Some(u) => Ok((
                u.x,
                u.y,
                u.host_key.and_then(|key| self.facing_set.get(&key).copied()).unwrap_or(u.facing),
            )),
            None => Err(st.rt("unit read of a non-unit")),
        }
    }

    /// FOUNDATION checkpoint 26: an order to a **world body**. The map's only such site is `fPt`
    /// (`:5224`), the restore-the-previous-order helper every metamorphosis handler ends with:
    ///
    /// ```text
    /// function fPt takes unit VPt,unit HPt,integer BPt returns nothing
    ///   if BPt==0 or dPt>qPt or BPt==OrderId("holdposition") then
    ///     call IssueImmediateOrder(VPt,"holdposition")
    ///     return
    /// ```
    ///
    /// `VPt` is the attacker it was just handed (`GetAttacker()`, `:11075` `fft`, `:19436` `Pbt`),
    /// `HPt` the unit it attacked and `BPt` the attacker's current order captured a moment earlier.
    /// Since that read now answers 0 for an auto-acquired attack, the branch taken is
    /// `holdposition`.
    ///
    /// `holdposition` is the one order this port can honour on a body: a held unit stands and still
    /// attacks what is in range, and the port models no chase to cancel. So it is recorded as the
    /// body's order ([`Effect::Order`]); a read after it answers `holdposition`, exactly as `fPt`'s
    /// own `BPt==OrderId("holdposition")` branch expects. Every other order form stays unmodelled:
    /// in particular `IssueTargetOrder(body,"attack",…)` (the reachable alternative branch) and the
    /// point/immediate movement orders, which would need a per-body chase the port does not have.
    fn body_order(&mut self, st: &mut VmState, caster_v: &Value, name: &str, order: &str) -> Result<Value, VmError> {
        // A lane row walks under the port's lane model, not under an order (`WorldUnit::order`).
        let Some(w) = self.world(st, caster_v).map(|w| (w.body, w.key, w.order)) else {
            return Err(VmError::Unsupported(format!("{name} {order} to a world unit")));
        };
        let (body, key, held) = w;
        // FOUNDATION checkpoint 27: the one other order a body answers, and only under
        // `Caps::body_metamorphosis` ([`Self::metamorphosis`]).
        if name == "IssueImmediateOrder" && order == MORPH_ORDER && self.caps.body_metamorphosis {
            return self.metamorphosis(st, caster_v);
        }
        // FOUNDATION checkpoint 31: a body's own `berserk` (`Caps::body_berserk`), the cast
        // `:58499`/`:64830` end with after giving the body an `Absk` row.
        if name == "IssueImmediateOrder" && order == BERSERK_ORDER && self.caps.body_berserk {
            return self.berserk(st, caster_v);
        }
        // FOUNDATION checkpoint 31: `stop` on a body - "stop current action"
        // (`engine-external:jassdoc-order-ids`). The port issues no chase to a body, so the only
        // order it holds is the one the script itself wrote (checkpoint 26); clearing it is the
        // whole effect.
        if name == "IssueImmediateOrder" && order == "stop" && self.caps.stop_order {
            if let Some(u) = st.unit_mut(caster_v) {
                u.order = 0;
            }
            self.effects.push(Effect::Order { target: body, key, id: 0 });
            return Ok(Value::Bool(true));
        }
        if name != "IssueImmediateOrder" || order != "holdposition" {
            return Err(VmError::Unsupported(format!("{name} {order} to a world unit")));
        }
        match (held, body) {
            (Some(_), Body::Army(_) | Body::Stage) => {
                let id = order_id("holdposition");
                // The VM's own unit keeps the order too, so a read later in the same dispatch sees
                // what the engine would see (the episode stores it as well, for the next one).
                if let Some(u) = st.unit_mut(caster_v) {
                    u.order = id;
                }
                self.effects.push(Effect::Order { target: body, key, id });
                Ok(Value::Bool(true))
            }
            _ => Err(VmError::Unsupported(format!("{name} {order} to a body with no modellable order"))),
        }
    }

    /// FOUNDATION checkpoint 27: `IssueImmediateOrder(u,"metamorphosis")` on a world body - the
    /// cast every metamorphosis handler ends with (`:11084`, `:19439`, `:25195`, `:30869`,
    /// `:52436`, `:70151`, `:76829`, and the two `:25371`/`:64678` bodies that order it on a unit
    /// they did not create), and the `IssueImmediateOrderById(u,OrderId("metamorphosis"))` form at
    /// seven of those ten sites (`Caps::order_ids` decodes the id to this same string).
    ///
    /// What the engine does, and what the port will therefore claim:
    ///
    /// * The order only exists when the unit **has the ability**: `AEme` is the only base with the
    ///   `metamorphosis` order, and an order for an ability the unit does not carry returns false
    ///   (`engine-external:metamorphosis-forms`). So a body without an `AEme` row answers
    ///   `Ok(false)` - the cast does not happen, and the script's `fPt` (`:5224`) runs anyway.
    /// * The cast swaps the unit's type to the **other side of that row's pair** ([`MorphLevel::normal`]
    ///   `Eme1` / [`MorphLevel::alternate`] `Emeu`): from the normal form it becomes the alternate
    ///   form for the row's duration, and from the alternate form the cast is the revert. The map's
    ///   own table of pairs (`Zco` `:13080-:13106`, `Co` `:85544-:85550`) is symmetric and its forms
    ///   carry the row on both sides, so the pair is all the port needs: a caster whose type is
    ///   neither is unmodelled rather than guessed. Six of the seven caster types are the `Eme1`
    ///   side, i.e. the normal form morphing into its alternate form.
    /// * The other form lasts `ahdu@level` seconds; **0 means until the ability is used again**
    ///   (`engine-external:metamorphosis-forms`). `adur` is the take-off hold - how long the unit
    ///   stands before the swap, not the morph's length; every one of the map's 15 rows sets it to
    ///   0, so a nonzero one is unmodelled instead of being treated as a duration. A caster that is
    ///   not a hero-type is unmodelled too: `ahdu` is the field both readings of the row give the
    ///   morph's length only for a hero (`engine-external:hive-hero-rawcode-case` is the port's rule
    ///   for which rawcodes are heroes), and every caster in this map's sampled handlers is one.
    /// * The cast costs `amcs@level` mana. With less mana than that the engine refuses the order
    ///   (false); with enough it pays it, so the body's mana is written through [`Effect::Mana`].
    /// * The new form brings its own abilities on top of the unit's own (`SpellLayer::forms`): the
    ///   VM unit's type and ability map are updated here so a read later in the same dispatch sees
    ///   the form, and the episode stores it ([`Effect::Morph`]) so the next dispatch does.
    ///
    /// The cast itself is instantaneous in the port (no cast animation, no turn time - the
    /// checkpoint-17 residual): the order is not left as the body's current order, because an
    /// instant cast has finished by the time anything could read it.
    fn metamorphosis(&mut self, st: &mut VmState, caster_v: &Value) -> Result<Value, VmError> {
        let Some(w) = self.world(st, caster_v).cloned() else {
            // No unit: the order goes nowhere (and the engine answers false).
            return Ok(Value::Bool(false));
        };
        // The order string is looked up among the unit's abilities, and the caster's type is what it
        // is *now*: the VM's own unit, so a second cast inside one dispatch - the map's pairs are
        // symmetric and both forms carry the row - reads the form the first cast produced.
        let (type_now, abilities_now, held): (i32, BTreeMap<i32, i32>, Option<(i32, i32)>) = {
            let Some(unit) = st.unit(caster_v) else {
                return Ok(Value::Bool(false));
            };
            let held = unit.abilities.iter().find(|(id, level)| **level >= 1 && self.morphs.contains_key(id)).map(|(id, level)| (*id, *level));
            (unit.type_id, unit.abilities.clone(), held)
        };
        let Some((ability, level)) = held else {
            return Ok(Value::Bool(false));
        };
        // `ahdu` is the field that carries the morph's length for a hero-type caster; a non-hero
        // caster's row would need the engine's other duration rule, which this port has not read, so
        // it rolls back instead of borrowing the hero number.
        if !crate::hero::is_hero_id(&rawcode(type_now)) {
            return Err(VmError::Unsupported(format!("metamorphosis of a non-hero body ({})", rawcode(type_now))));
        }
        let spec = self.morphs.get(&ability).cloned().expect("a morph row");
        if spec.order != MORPH_ORDER {
            // A row that renames its order would answer a different string; the port has not read
            // one, so it refuses rather than answering the wrong order's cast.
            return Err(VmError::Unsupported(format!("metamorphosis on a row whose order is {}", spec.order)));
        }
        let lv = spec.levels[(level.max(1) as usize - 1).min(spec.levels.len().saturating_sub(1))];
        if lv.take_off > 0.0 {
            return Err(VmError::Unsupported(format!("metamorphosis with a take-off hold of {}", lv.take_off)));
        }
        let to = if type_now == lv.normal {
            lv.alternate
        } else if type_now == lv.alternate {
            lv.normal
        } else {
            return Err(VmError::Unsupported(format!("metamorphosis from {} outside its own pair", rawcode(type_now))));
        };
        if to == 0 {
            return Err(VmError::Unsupported("metamorphosis to a level with no form unit".into()));
        }
        let Some(form_abilities) = self.forms.get(&to).cloned() else {
            return Err(VmError::Unsupported(format!("metamorphosis to {} whose abilities are not in w3u", rawcode(to))));
        };
        if lv.cost > 0.0 {
            // The row's mana cost: an unmodelled pool cannot be charged, and a pool that is short
            // refuses the order the way the engine does.
            let Some((mana, _max)) = w.mana else {
                return Err(VmError::Unsupported("metamorphosis mana cost on a body with no mana pool".into()));
            };
            let current = self.mana_set.get(&w.key).copied().unwrap_or(mana);
            if f64::from(current) + 1e-3 < f64::from(lv.cost) {
                return Ok(Value::Bool(false));
            }
            let left = (current - lv.cost).max(0.0);
            self.mana_set.insert(w.key, left);
            self.effects.push(Effect::Mana { target: w.body, value: left });
        }
        let until = if lv.duration > 0.0 { Some(st.now + f64::from(lv.duration)) } else { None };
        // The form's own abilities, then the unit's own levels on top (a hero keeps its learned
        // abilities through a morph; the form's own `uabi` is what it adds).
        if let Some(u) = st.unit_mut(caster_v) {
            u.type_id = to;
            let mut abilities = form_abilities;
            for (id, level) in &abilities_now {
                abilities.insert(*id, *level);
            }
            u.abilities = abilities;
        }
        self.effects.push(Effect::Morph { target: w.body, key: w.key, from: type_now, to, until });
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 31: `IssueImmediateOrder(u,"berserk")` on a world body - the line
    /// `:58499` (`:64830` in the same function's other branch) runs one statement after
    /// `UnitAddAbility(u,A0A1)`, and `N3o` (:21011) is the A11Y phase machine's own, already modelled
    /// by `env`'s `A11Z` marks.
    ///
    /// What the engine does, and what the port therefore claims:
    ///
    /// * The order only exists when the unit **has the ability**: `Absk` is the base whose order is
    ///   `berserk`, and an order for an ability the unit does not carry returns false (the same rule
    ///   [`Self::metamorphosis`] uses). A body without an `Absk` row answers `Ok(false)`.
    /// * The cast is instant and targets nothing (`Absk`'s `targs1` is `_`): it lands the row's buff
    ///   on the caster for `adur` seconds, or `ahdu` on a hero ([`BerserkLevel`]).
    /// * While the buff lives the body takes `1 + bsk3` damage (see `EpisodeState::spell_damage_increase`
    ///   for where the episode reads it). `bsk1`/`bsk2` move the body's movement and attack speed;
    ///   the port has no term for either on this path, so a row that names one is refused rather
    ///   than silently dropped. Every `Absk` row in this map writes 0 for both (`A0A1`, `A11Z`,
    ///   `A08R`, `A1BD`, `A0FO`), and the one row that does not (`A11R`, `bsk2` 0.25) is never
    ///   ordered: the script's guard reads its level to *skip* the cast.
    /// * A row with no `abuf` is refused too: the episode keys a body's buffs by id, and an unnamed
    ///   berserk would collide with the unnamed stun a `dreadlordinferno` lands as id 0.
    fn berserk(&mut self, st: &mut VmState, caster_v: &Value) -> Result<Value, VmError> {
        let Some(w) = self.world(st, caster_v).cloned() else {
            return Ok(Value::Bool(false));
        };
        let held = st.unit(caster_v).and_then(|u| {
            u.abilities
                .iter()
                .find(|(id, level)| **level >= 1 && self.berserks.contains_key(id))
                .map(|(id, level)| (*id, *level))
        });
        let Some((ability, level)) = held else {
            return Ok(Value::Bool(false));
        };
        let spec = self.berserks.get(&ability).cloned().expect("a berserk row");
        if spec.order != BERSERK_ORDER {
            return Err(VmError::Unsupported(format!("berserk on a row whose order is {}", spec.order)));
        }
        if spec.buff == 0 {
            return Err(VmError::Unsupported(format!("berserk {} with no buff id", rawcode(ability))));
        }
        let lv = spec.levels[(level.max(1) as usize - 1).min(spec.levels.len().saturating_sub(1))];
        if lv.move_speed != 0.0 {
            return Err(VmError::Unsupported(format!("berserk with a movement-speed delta of {}", lv.move_speed)));
        }
        if lv.attack_speed != 0.0 {
            return Err(VmError::Unsupported(format!("berserk with an attack-speed delta of {}", lv.attack_speed)));
        }
        let dur = if w.classes.contains("hero") { lv.hero_dur } else { lv.dur };
        if dur <= 0.0 {
            return Err(VmError::Unsupported(format!("berserk with duration {dur}")));
        }
        let now = st.now;
        self.effects.push(Effect::Buff {
            target: w.body,
            key: w.key,
            id: spec.buff,
            buff: Buff { kind: BuffKind::Berserk { damage_taken: lv.damage_taken }, level, from: now, until: now + f64::from(dur) },
        });
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 31: the auras the dummies this dispatch created carry.
    ///
    /// The map's aura carrier is a `h0F5` dummy created at a point, given an [`AURA_BASE`] row and
    /// then a `UnitApplyTimedLife` (`:23556-:23558` `A0SK` 2 s, `:25216-:25218` `A0CH` 2 s,
    /// `:20659-:20661` `A0IA` 2.5 s, `:35187-:35189` `A14Z` 3 s, `:12759-:12762` `A0GF` 2 s, ...).
    /// The engine re-applies the aura to whatever is inside `aare` while the carrier lives, so what
    /// the episode keeps is the area and its expiry, not a buff on the units that happened to be
    /// inside it at the instant of the cast ([`Effect::Aura`]).
    ///
    /// Only the dummies **this dispatch** created are scanned: a dummy from an earlier dispatch is
    /// still in the VM (the port never expires a timed life), and its aura already expired with it,
    /// so re-emitting it would restart a slow the engine has long ended. Every carrier the map
    /// builds has a timed life, so one without is refused rather than given an unbounded aura.
    fn collect_auras(&mut self, st: &VmState) -> Result<(), VmError> {
        if !self.caps.dummy_aura {
            return Ok(());
        }
        let mut i = st.units.len();
        while i > 0 {
            i -= 1;
            let unit = &st.units[i];
            if unit.born != st.now {
                break;
            }
            if unit.host_key.is_some() || unit.removed || unit.dead {
                continue;
            }
            let rows: Vec<i32> = unit
                .abilities
                .iter()
                .filter(|(id, level)| **level >= 1 && self.auras.contains_key(id))
                .map(|(id, _)| *id)
                .collect();
            for id in rows {
                let spec = *self.auras.get(&id).expect("an aura row");
                let Some(life) = unit.timed_life else {
                    return Err(VmError::Unsupported(format!("aura {} on a dummy with no timed life", rawcode(id))));
                };
                let until = st.now + f64::from(life);
                if until <= st.now {
                    continue;
                }
                self.effects.push(Effect::Aura {
                    unit: i as u64,
                    source: AuraSource {
                        x: f64::from(unit.x),
                        y: f64::from(unit.y),
                        radius: f64::from(spec.radius),
                        move_speed: f64::from(spec.move_speed),
                        attack_speed: f64::from(spec.attack_speed),
                        until,
                    },
                });
            }
        }
        Ok(())
    }

    /// FOUNDATION checkpoint 17: an order to a dummy. The engine looks the order string up among
    /// the unit's abilities; a unit-target cast is validated against the level's targets allowed
    /// (Hive "Targets Allowed - Categorized", thread 370653: AND across categories, OR within one,
    /// a category with no flag takes its default; the alliance read is the caster owner's view,
    /// Warsmash `CUnit.canBeTargetedBy`) and the order returns false when it is rejected. A cast
    /// that would need what the port does not model (mana, walking into range, missile travel,
    /// damage, a buff on a body that cannot carry it) is unmodelled.
    fn order(&mut self, st: &mut VmState, name: &str, a: &[Value]) -> Result<Value, VmError> {
        let caster_v = a.first().cloned().unwrap_or(Value::Null);
        let Some(caster) = st.unit(&caster_v).cloned() else { return Ok(Value::Bool(false)) };
        let order = a.get(1).map(Value::string).unwrap_or_default();
        if caster.host_key.is_some() {
            if self.caps.body_order {
                return self.body_order(st, &caster_v, name, &order);
            }
            return Err(VmError::Unsupported(format!("{name} {order} to a world unit")));
        }
        if caster.removed {
            return Ok(Value::Bool(false));
        }
        // FOUNDATION checkpoint 31: `stop` on a dummy - the engine's "stop current action"
        // (`engine-external:jassdoc-order-ids`). A dummy the port never gives a movement order has
        // no action to interrupt, so clearing the order a script wrote is the whole effect, and the
        // order answers true the way a generic order every unit has does.
        if order == "stop" && self.caps.stop_order {
            if let Some(u) = st.unit_mut(&caster_v) {
                u.order = 0;
            }
            return Ok(Value::Bool(true));
        }
        let held = caster.abilities.iter().find_map(|(id, level)| self.casts.get(id).filter(|s| s.order == order).map(|s| (s.clone(), *level)));
        let Some((spec, level)) = held else {
            // FOUNDATION checkpoint 32: a dummy that carries an order-only active answered with
            // `false` would tell the script the cast happened when the port dropped its whole
            // effect (a `carrionswarm` wave of 6000 is the `ioF`/`fvo` shape). So an order naming a
            // row the unit carries and the port does not model rolls back - the same ground the
            // static gate uses for a base it cannot cast.
            if self.caps.dummy_order_only && caster.abilities.keys().any(|id| self.order_only_rows.get(id) == Some(&order)) {
                return Err(VmError::Unsupported(format!("{name} {order} on an ability the port does not model")));
            }
            // The base orders every unit answers (`Amov`/`Aatk`/`Ahld`) would move the dummy.
            if matches!(order.as_str(), "move" | "smart" | "attack" | "patrol" | "holdposition" | "stop" | "attackground") {
                return Err(VmError::Unsupported(format!("{name} {order} to a dummy")));
            }
            return Ok(Value::Bool(false));
        };
        // FOUNDATION checkpoint 30: an `AUin` row is a **point** cast (`IssuePointOrder`/
        // `IssuePointOrderLoc`; the by-id form is decoded to those before this arm). Every other
        // base here is a unit-target spell, and a point order for one of them is rejected.
        // FOUNDATION checkpoint 35: an `AHtb` row is modelled only behind [`Caps::thunderbolt`];
        // under an earlier configuration the order keeps the checkpoint-32 refusal (the same
        // string, so the census key a measurement reads does not move).
        if (spec.kind == CastKind::Thunderbolt && !self.caps.thunderbolt)
            || (spec.kind == CastKind::CarrionSwarm && !self.caps.carrion_wave)
        {
            return Err(VmError::Unsupported(format!("{name} {order} on an ability the port does not model")));
        }
        if spec.kind.is_point() {
            let point_order = matches!(name, "IssuePointOrder" | "IssuePointOrderLoc");
            match spec.kind {
                CastKind::Inferno if self.caps.inferno => {
                    return if point_order { self.inferno(st, &caster_v, &order, &spec, level, a) } else { Ok(Value::Bool(false)) };
                }
                CastKind::CarrionSwarm if self.caps.carrion_wave => {
                    return if point_order { self.carrion_wave(st, &caster_v, &order, &spec, level, a) } else { Ok(Value::Bool(false)) };
                }
                _ => return Err(VmError::Unsupported(format!("{name} {order} to a dummy"))),
            }
        }
        let target_v = a.get(2).cloned().unwrap_or(Value::Null);
        let Some(target) = st.unit(&target_v).cloned() else { return Ok(Value::Bool(false)) };
        let Some(w) = target.host_key.and_then(|k| self.units.iter().find(|u| u.key == k)).cloned() else {
            // Every script dummy carries `Aloc` (Locust), which no order can target.
            return Ok(Value::Bool(false));
        };
        let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
        let ally = st.is_ally(caster.owner, w.owner);
        let life = self.life_set.get(&w.key).copied().unwrap_or(w.life);
        match targets_allow(&lv.targets, caster.owner, &w, ally, life > 0.405) {
            Ok(true) => {}
            Ok(false) => return Ok(Value::Bool(false)),
            Err(e) => return Err(VmError::Unsupported(e)),
        }
        if lv.cost > 0.0 {
            return Err(VmError::Unsupported(format!("{order} mana cost")));
        }
        let dist = ((w.x - caster.x).powi(2) + (w.y - caster.y).powi(2)).sqrt();
        if dist > lv.range {
            return Err(VmError::Unsupported(format!("{order} out of range")));
        }
        let hero = w.classes.contains("hero");
        let now = st.now;
        let (id, kind, dur) = match spec.kind {
            CastKind::Firebolt => {
                if lv.data_a > 0.0 {
                    return Err(VmError::Unsupported("firebolt damage".into()));
                }
                if matches!(w.body, Body::Army(_)) {
                    return Err(VmError::Unsupported("stun on an army unit".into()));
                }
                (lv.buff, BuffKind::Stun, if hero { lv.hero_dur } else { lv.dur })
            }
            CastKind::FrostArmor => {
                if !matches!(w.body, Body::Army(_)) || lv.buff == 0 {
                    return Err(VmError::Unsupported("frost armor off the army".into()));
                }
                (lv.buff, BuffKind::FrostArmor { armor: lv.data_b }, lv.data_a)
            }
            CastKind::Bloodlust => {
                if !matches!(w.body, Body::Army(_)) || lv.buff == 0 || lv.data_b != 0.0 {
                    return Err(VmError::Unsupported("bloodlust off the army or with move speed".into()));
                }
                (lv.buff, BuffKind::Bloodlust { attack_speed: lv.data_a }, if hero { lv.hero_dur } else { lv.dur })
            }
            CastKind::Slow => {
                // Lane rows walk (the move part applies); no lane or stage body attacks in the
                // port, so the attack part has nothing to slow. An army target would need both.
                if matches!(w.body, Body::Army(_)) || lv.buff == 0 {
                    return Err(VmError::Unsupported("slow on the army".into()));
                }
                (lv.buff, BuffKind::Slow { move_speed: lv.data_a, attack_speed: lv.data_b }, if hero { lv.hero_dur } else { lv.dur })
            }
            // A point cast never reaches this path (the `order` arm returns before it).
            CastKind::Inferno | CastKind::CarrionSwarm => {
                return Err(VmError::Unsupported(format!("{order} needs a point")));
            }
            // FOUNDATION checkpoint 35: `AHtb`'s zero-damage stun, the `Awfb` shape. A row that
            // carries damage, or a target whose body is the army, stays unmodelled: the port models
            // no stun on an army body (the `Awfb` arm's own rule) and no ability damage type.
            CastKind::Thunderbolt => {
                if lv.data_a > 0.0 {
                    return Err(VmError::Unsupported("thunderbolt damage".into()));
                }
                if matches!(w.body, Body::Army(_)) {
                    return Err(VmError::Unsupported("stun on an army unit".into()));
                }
                (lv.buff, BuffKind::Stun, if hero { lv.hero_dur } else { lv.dur })
            }
        };
        if dur <= 0.0 {
            return Err(VmError::Unsupported(format!("{order} with duration {dur}")));
        }
        // Warsmash `CAbilityThunderBolt`: the bolt is a homing missile at `amsp`; it lands after
        // the travel time (the base `Awfb` missile speed is not in the extracted CASC tables, so
        // a bolt that has to travel without an `amsp` is unmodelled). The other bases land at once.
        let travel = match spec.kind {
            CastKind::Firebolt | CastKind::Thunderbolt if dist > 1.0 => match spec.missile_speed {
                Some(s) if s > 0.0 => f64::from(dist / s),
                _ => return Err(VmError::Unsupported(format!("{order} missile without amsp"))),
            },
            _ => 0.0,
        };
        let buff = Buff { kind, level: level.max(1), from: now + travel, until: now + travel + f64::from(dur) };
        self.buff_set.entry(w.key).or_default().insert(id, Some(buff));
        if id != 0 && travel == 0.0 {
            if let Some(u) = st.unit_mut(&target_v) {
                u.abilities.insert(id, buff.level);
            }
        }
        // FOUNDATION checkpoint 22: the dummy's current order is the order it just accepted
        // (`GetUnitCurrentOrder`, common.j :19184). Residual: the engine clears it when the cast
        // finishes and this port leaves it, so a later read of a dummy that has finished casting
        // still sees the order it cast.
        if let Some(u) = st.unit_mut(&caster_v) {
            u.order = order_id(&order);
        }
        self.effects.push(Effect::Buff { target: w.body, key: w.key, id, buff });
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 30: an `AUin` point cast from a script dummy (see
    /// [`CastKind::Inferno`]).
    ///
    /// What the engine does at the ordered point (`engine-external:inferno`): `S_InfernoLand`
    /// damages every enemy in `Area` by `DataA` and stuns them for `Dur` (`HeroDur` on a hero), then
    /// summons `UnitID` with `DataB` seconds of timed life, after `DataC` seconds of impact delay.
    /// The port answers the two halves of that whose numbers the map leaves trivial and refuses the
    /// rest:
    ///
    /// * the impact damage must be 0 - all 96 of the map's `AUin` rows set `Uin1` 0, so this is the
    ///   only shape the script has, and it keeps the port clear of guessing the ability's spell
    ///   damage typing;
    /// * the impact delay must be 0 (all 96 rows: `Uin3` 0), so the blast lands with the cast;
    /// * the stun lands on every **enemy** body inside the row's `aare` for `adur`, or `ahdu` on a
    ///   hero (the map's rows are 0.2..3.5 s, `ahdu` a tenth of it), as the same unnamed stun
    ///   [`BuffKind::Stun`] `Awfb` lands - the row's own `abuf` `BPSE` is *not* the stun buff (the
    ///   engine's shared `Bstu` is), so it is not claimed as one;
    /// * the summon is a unit type the port already admits as an inert dummy (`h0C5` in all 96 rows,
    ///   `uaen` 0, `uabi` `Aloc,Amrf,Avul`) with `Uin2` seconds of timed life (0.01 in all 96), so it
    ///   can neither act nor be acted on. A summon of a type with a weapon is unmodelled.
    fn inferno(&mut self, st: &mut VmState, caster_v: &Value, order: &str, spec: &CastSpec, level: i32, a: &[Value]) -> Result<Value, VmError> {
        let (x, y) = match (a.get(2), a.get(3)) {
            (Some(point), None) => st.location(point).ok_or_else(|| VmError::Unsupported(format!("{order} of a null location")))?,
            (Some(px), Some(py)) => (px.real(), py.real()),
            _ => return Err(VmError::Unsupported(format!("{order} without a point"))),
        };
        let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
        if lv.cost > 0.0 {
            return Err(VmError::Unsupported(format!("{order} mana cost")));
        }
        if lv.impact_delay > 0.0 {
            return Err(VmError::Unsupported(format!("{order} impact delay")));
        }
        if lv.data_a != 0.0 {
            return Err(VmError::Unsupported(format!("{order} impact damage")));
        }
        if lv.area <= 0.0 || lv.dur <= 0.0 {
            return Err(VmError::Unsupported(format!("{order} without an area or a stun")));
        }
        let Some(caster) = st.unit(caster_v).cloned() else { return Ok(Value::Bool(false)) };
        let dist = ((caster.x - x).powi(2) + (caster.y - y).powi(2)).sqrt();
        if dist > lv.range {
            return Err(VmError::Unsupported(format!("{order} out of range")));
        }
        let now = st.now;
        // The map's `atar` ("air,enemies,ground" on all 96 rows) goes through the same categorised
        // check a unit-target cast does: an ally, a structure or a dead body is not hit.
        let mut hit: Vec<(Body, u64, f32)> = Vec::new();
        for w in self.units.iter() {
            if (w.x - x).powi(2) + (w.y - y).powi(2) > lv.area * lv.area {
                continue;
            }
            let ally = st.is_ally(caster.owner, w.owner);
            let life = self.life_set.get(&w.key).copied().unwrap_or(w.life);
            match targets_allow(&lv.targets, caster.owner, w, ally, life > 0.405) {
                Ok(true) => hit.push((w.body, w.key, if w.classes.contains("hero") { lv.hero_dur } else { lv.dur })),
                Ok(false) => {}
                Err(e) => return Err(VmError::Unsupported(e)),
            }
        }
        for (body, key, secs) in hit {
            if secs <= 0.0 {
                continue;
            }
            let buff = Buff { kind: BuffKind::Stun, level: level.max(1), from: now, until: now + f64::from(secs) };
            self.buff_set.entry(key).or_default().insert(0, Some(buff));
            self.effects.push(Effect::Buff { target: body, key, id: 0, buff });
        }
        if lv.summon != 0 {
            if !self.inert.contains(&lv.summon) {
                return Err(VmError::Unsupported(format!("{order} summons {}", rawcode(lv.summon))));
            }
            if lv.data_b <= 0.0 {
                return Err(VmError::Unsupported(format!("{order} summon without a timed life")));
            }
            st.new_unit(VmUnit { type_id: lv.summon, owner: caster.owner, x, y, facing: 0.0, timed_life: Some(lv.data_b), ..Default::default() });
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    /// FOUNDATION checkpoint 35: an `AUcs` point cast whose row deals no damage (see
    /// [`CastKind::CarrionSwarm`]).
    ///
    /// The wave is a channel from the caster toward the ordered point that damages every enemy in
    /// `aare` it passes; with `Ucs1` 0 there is no damage to place, and no map row writes an `abuf`
    /// or any other payload on an `AUcs` row, so nothing is left to land. What the port still checks
    /// is what the engine checks before it runs the channel at all: the mana cost (`amcs`, 0 on
    /// every row) and the range (`aran`, 1700 on the rows the map orders). The cast then answers
    /// true and records the dummy's current order, exactly as the inferno arm does.
    fn carrion_wave(&mut self, st: &mut VmState, caster_v: &Value, order: &str, spec: &CastSpec, level: i32, a: &[Value]) -> Result<Value, VmError> {
        let (x, y) = match (a.get(2), a.get(3)) {
            (Some(point), None) => st.location(point).ok_or_else(|| VmError::Unsupported(format!("{order} of a null location")))?,
            (Some(px), Some(py)) => (px.real(), py.real()),
            _ => return Err(VmError::Unsupported(format!("{order} without a point"))),
        };
        let lv = &spec.levels[(level.max(1) as usize - 1).min(spec.levels.len() - 1)];
        if lv.cost > 0.0 {
            return Err(VmError::Unsupported(format!("{order} mana cost")));
        }
        if lv.data_a != 0.0 {
            return Err(VmError::Unsupported(format!("{order} damage")));
        }
        let Some(caster) = st.unit(caster_v).cloned() else { return Ok(Value::Bool(false)) };
        let dist = ((caster.x - x).powi(2) + (caster.y - y).powi(2)).sqrt();
        if dist > lv.range {
            return Err(VmError::Unsupported(format!("{order} out of range")));
        }
        if let Some(u) = st.unit_mut(caster_v) {
            u.order = order_id(order);
        }
        Ok(Value::Bool(true))
    }

    fn damage(&mut self, target: Body, amount: f32, attack: i32, damage: i32) {
        match target {
            Body::Army(_) => self.dropped_army_hits += 1,
            _ => self.effects.push(Effect::Damage { target, amount, attack, damage }),
        }
    }
}

impl Host for WorldHost<'_> {
    fn native(&mut self, ex: &mut Exec, st: &mut VmState, name: &str, a: &[Value]) -> Result<Value, VmError> {
        let n = |i: usize| a.get(i).map(Value::int).unwrap_or(0);
        let r = |i: usize| a.get(i).map(Value::real).unwrap_or(0.0);
        let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Null);
        Ok(match name {
            // `Mto`/`yto` (`:4115`, `:4474`) seed the map's `OI` with `GetRandomInt(1,1000000)` when it
            // is 0. That is a live path, not a modelling error: the map's LCG
            // (`OI = ModuloInteger(0x10dcd*OI+1, 0x7fffffff)`) has exactly one zero preimage, so a
            // draw can land on OI == 0 and the next draw reseeds from the engine. The integer stream
            // is drawn from the episode's engine rng, the same engine-approx `GetRandomReal` below
            // carries (the identity of the stream is not verified). Only the map's seed moves; every
            // later draw is the map's own arithmetic on `OI`.
            "GetRandomInt" => {
                let (lo, hi) = (n(0), n(1));
                if hi < lo {
                    return Err(VmError::Unsupported(format!("GetRandomInt({lo},{hi})")));
                }
                let span = f64::from(hi - lo) + 1.0;
                Value::Int(lo.saturating_add(((self.rng)() * span) as i32))
            }
            // common.j `GetRandomReal`: the engine's random generator, not the map's `OI` stream.
            "GetRandomReal" => {
                let (lo, hi) = (r(0), r(1));
                Value::Real(lo + (hi - lo) * (self.rng)() as f32)
            }
            "GroupEnumUnitsInRange" | "GroupEnumUnitsInRangeOfLoc" | "GroupEnumUnitsInRect" | "GroupEnumUnitsOfPlayer" => {
                let (filter, pick): (Value, Box<dyn Fn(&WorldUnit) -> bool>) = match name {
                    "GroupEnumUnitsInRange" => {
                        let (x, y, rad) = (r(1), r(2), r(3));
                        (arg(4), Box::new(move |u: &WorldUnit| ((u.x - x).powi(2) + (u.y - y).powi(2)).sqrt() <= rad))
                    }
                    "GroupEnumUnitsInRangeOfLoc" => {
                        let (x, y) = st.location(&arg(1)).ok_or_else(|| st.rt("GroupEnumUnitsInRangeOfLoc without a location"))?;
                        let rad = r(2);
                        (arg(3), Box::new(move |u: &WorldUnit| ((u.x - x).powi(2) + (u.y - y).powi(2)).sqrt() <= rad))
                    }
                    "GroupEnumUnitsInRect" => {
                        let Some(HandleObj::Rect(x0, y0, x1, y1)) = arg(1).handle().and_then(|h| st.handles.get(h as usize)).cloned() else {
                            return Err(st.rt("GroupEnumUnitsInRect without a rect"));
                        };
                        (arg(2), Box::new(move |u: &WorldUnit| u.x >= x0 && u.x <= x1 && u.y >= y0 && u.y <= y1))
                    }
                    _ => {
                        let p = st.player_index(&arg(1)).unwrap_or(-99);
                        (arg(2), Box::new(move |u: &WorldUnit| u.owner == p))
                    }
                };
                // Candidates are the simulated bodies (army, lane, stage) in world order; the
                // script's dummies carry `Aloc`: "locust units ... cannot be spatially enumerated"
                // (common.j :13170/:13241). The origin-in-circle test is the engine's ("The
                // collision size of the unit does not matter"). Residuals: jassdoc documents a
                // 256x256-sector filter order the port does not follow, and that corpses are
                // included (the port removes dead bodies, so none is offered).
                let keys: Vec<u64> = self.units.iter().filter(|u| pick(u)).map(|u| u.key).collect();
                let cands: Vec<u32> = keys.iter().filter_map(|k| st.host_units.get(k).copied()).collect();
                ex.group_enum(self, st, &arg(0), cands, &filter)?;
                Value::Null
            }
            // FOUNDATION checkpoint 33: `GetUnitLoc(null)` answers a null location, the engine
            // behaviour Hive 274152 names ("null ... will be returned by many natives when a
            // reasonable location is not possible (eg the position of a null unit)"). The map's
            // machine stores hit it whenever a slot's unit handle was never saved
            // (`LoadUnitHandle(KR,0,as*500)`), and the location is then read as the origin by
            // `GetLocationX`/`GetLocationY`. `GetUnitX/Y/Facing` keep refusing a null unit: the
            // citation covers the location, not the coordinate readers.
            "GetUnitLoc" => match st.unit(&arg(0)) {
                Some(u) => Value::Handle(st.alloc(HandleObj::Location(u.x, u.y))),
                None if matches!(arg(0), Value::Null) => Value::Null,
                None => return Err(st.rt("unit read of a non-unit")),
            },
            "GetUnitX" => Value::Real(self.xy(st, &arg(0))?.0),
            "GetUnitY" => Value::Real(self.xy(st, &arg(0))?.1),
            "GetUnitFacing" => Value::Real(self.xy(st, &arg(0))?.2),
            "GetOwningPlayer" => match st.unit(&arg(0)) {
                Some(u) => st.player(u.owner),
                None => Value::Null,
            },
            "GetUnitTypeId" => Value::Int(st.unit(&arg(0)).map(|u| u.type_id).unwrap_or(0)),
            "SetUnitFacing" | "SetUnitFacingTimed" | "BlzSetUnitFacingEx"
                if self.caps.unit_position && (name != "BlzSetUnitFacingEx" || self.caps.facing_ex) =>
            {
                let target = arg(0);
                match st.unit(&target).map(|u| u.host_key) {
                    // FOUNDATION checkpoint 30: a **script dummy's** facing is the VM's own value, the
                    // same split checkpoint 23 made for a dummy's fly height; `GetUnitFacing` of such a
                    // dummy already answers it. A world body's facing is the episode's geometry
                    // (`spell_world` facing the attacker at its target), so a script write to it would
                    // fight the model and stays unmodelled. The `duration` argument is a turn
                    // interpolation the port does not animate: the write lands at once.
                    // FOUNDATION checkpoint 36 carries a world body's write the way checkpoint 28
                    // carried its prop window: the body keeps facing what the script set (`Caps::body_facing`,
                    // `Effect::Facing`), and the episode presents that value to the next dispatch. The
                    // map's two sites (`LWo` :19335's timer and `lgt` :58959) turn the body toward a
                    // spell's own direction while the animation runs; nothing here re-aims the lane.
                    Some(Some(key)) if self.caps.body_facing => {
                        let facing = r(1);
                        self.facing_set.insert(key, facing);
                        for u in self.units.iter() {
                            if u.key == key {
                                self.effects.push(Effect::Facing { target: u.body, key, value: facing });
                                break;
                            }
                        }
                        return Ok(Value::Null);
                    }
                    Some(Some(_)) => return Err(VmError::Unsupported(format!("{name} of a world unit"))),
                    Some(None) => {
                        if self.caps.facing {
                            let facing = r(1);
                            if let Some(u) = st.unit_mut(&target) {
                                u.facing = facing;
                            }
                        } else {
                            return Err(VmError::Unsupported(name.to_owned()));
                        }
                    }
                    None => {}
                }
                Value::Null
            }
            "GetUnitAbilityLevel" => Value::Int(st.unit(&arg(0)).and_then(|u| u.abilities.get(&n(1)).copied()).unwrap_or(0)),
            // FOUNDATION checkpoint 37: `SetUnitLookAt` (common.j :17447) aims a bone of the unit at a
            // target (`whichBone`, `lookAtTarget`, an offset); common.j's own note is that the result
            // follows "animation speed and blend time", and the script holds no reader of it, so the
            // call is accepted and stores nothing - no `Effect`, no per-unit field, the shape
            // checkpoint 36's `ShowUnit` took. A null unit is the no-op the same arm takes.
            "SetUnitLookAt" | "ResetUnitLookAt" if self.caps.unit_look => {
                if st.unit(&arg(0)).is_none() && !matches!(arg(0), Value::Null) {
                    return Err(st.rt("unit read of a non-unit"));
                }
                Value::Null
            }
            "UnitAddAbility" | "SetUnitAbilityLevel" => {
                let (ability, unit) = (n(1), arg(0));
                let Some(u) = st.unit(&unit) else { return Ok(Value::Bool(false)) };
                let have = u.abilities.get(&ability).copied().unwrap_or(0);
                let host = u.host_key.is_some();
                // FOUNDATION checkpoint 17: a dummy may hold the castable bases (`CastKind`); any
                // other ability on a dummy, and any non-`A04M` ability on a world unit, is not
                // modelled.
                let castable = !host && self.casts.contains_key(&ability);
                // FOUNDATION checkpoint 24: the two abilities a stage body carries, written by the
                // script's own spawn function (`Z7F` :34051-:34052) on the stage body it just
                // created. The body is presented with them already (`spell_world`: `A904` 1,
                // `A04Q` `story::rv_level`), and the map's `Rv` reads 21 after `main`, so the
                // script's write lands on the level the body already has and is a no-op. (`Rv` is
                // not the spawn counter: `rv` (:640) and `Rv` (:641) are two globals, because JASS
                // variable names are case-sensitive - see the checkpoint-25 correction in the
                // notes and `engine-external:jass-case-sensitive`.)
                let stage_ability = host
                    && self.caps.stage_script
                    && (ability == A904 || ability == A04Q)
                    && self.world(st, &unit).is_some_and(|w| matches!(w.body, Body::Stage));
                // FOUNDATION checkpoint 29: the three level-carrying rows a handler writes to a body
                // ([`A04P`], [`A04R`], [`A11S`]). Each one's script role is its level, so the write is
                // the whole answer: the level is clamped to the row's `alev` (from `war3map.w3a`, in the
                // caller's `max_level`), recorded as [`Effect::Level`], and kept per body key so a later
                // `GetUnitAbilityLevel` answers it. What the port does not claim is each row's own
                // engine effect - A04P's armour ladder and A11S's damage-taken scale are terms of the
                // episode's abstract lane model, which still reads only the `A04M` ladder and the round
                // stamp (checkpoint 29 residuals); A04R's `isr2` magic-damage ladder has no term at all.
                let body_level = (host && self.caps.body_ability_write && matches!(ability, A04P | A04R | A11S))
                    || (host && self.caps.lane_stacks && matches!(ability, A04N | A04O | A04Q))
                    || (host && self.caps.ability_rows && matches!(ability, A0V2 | A0V3 | A0V8 | A0V9 | A0A1));
                // FOUNDATION checkpoint 31: an `AOae` aura row on a **script dummy** - the marker the
                // map's aura carriers are built from (`UnitAddAbility(d,A0SK)` and 11 more rows). The
                // row's own effect is the area [`Self::collect_auras`] turns into an [`Effect::Aura`]
                // when the dispatch ends, so the level here is just what the dummy holds.
                let dummy_aura = !host && self.caps.dummy_aura && self.auras.contains_key(&ability);
                // FOUNDATION checkpoint 33: an [`ORDER_ONLY_BASES`] row added at runtime to a script
                // dummy - `jko` (:21549-:21555) gives the map's per-player helper `h068` an `Ainf`
                // row and an `Arej` row beside two `AUfa` rows. The row is inert until ordered, and
                // every order that names one is refused in [`Self::order`], so admitting the write
                // adds nothing the port would have to simulate; refusing it only left the creating
                // handler one row short of the ones the port already places.
                let order_only_add = !host && self.caps.dummy_order_add && self.order_only_rows.contains_key(&ability);
                if ability != A04M && !castable && !dummy_aura && !stage_ability && !body_level && !order_only_add {
                    let on = if host { "a world unit" } else { "a dummy" };
                    return Err(VmError::Unsupported(format!("{name} {} on {on}", rawcode(ability))));
                }
                let max = match self.casts.get(&ability) {
                    Some(spec) if castable => spec.levels.len().max(1) as i32,
                    _ => self.max_level.get(&ability).copied().unwrap_or(1).max(1),
                };
                let (level, ret) = if name == "UnitAddAbility" {
                    if have > 0 {
                        (have, Value::Bool(false))
                    } else {
                        (1, Value::Bool(true))
                    }
                } else if have > 0 {
                    // The engine clamps a level write to the ability's `alev`.
                    let l = n(2).clamp(1, max);
                    (l, Value::Int(l))
                } else {
                    (0, Value::Int(0))
                };
                if level > 0 && level != have {
                    if let Some(u) = st.unit_mut(&unit) {
                        u.abilities.insert(ability, level);
                    }
                    if host {
                        if let Some(w) = self.world(st, &unit) {
                            let (target, key) = (w.body, w.key);
                            self.effects.push(Effect::Level { target, key, ability, level });
                        }
                    }
                }
                ret
            }
            // FOUNDATION checkpoint 30: the two level natives the hero handlers use.
            //
            // `UnitRemoveAbility` (common.j :18739: "Removes the ability from target unit", true when
            // the unit had it, false otherwise) is exact wherever the port holds the level: a body's
            // rows are kept per body key and a dummy's on the VM unit, so the row is gone and a later
            // `GetUnitAbilityLevel` answers 0. The two documented exceptions are not modelled: the
            // name-equivalence note ("all different building ability codes like 'AHbu', 'ANbu' are
            // considered equivalent") and the removal-during-cast bug, and neither applies to the rows
            // a handler removes. A row the episode's damage model reads ([`DAMAGE_MODEL_ROWS`]) stays
            // unmodelled: removing `A04M`/`A11S` from a lane row or `A04Q` from the stage would have to
            // unwind that model, so the port refuses rather than reporting a level 0 it does not apply.
            //
            // `IncUnitAbilityLevel` (:17785) returns the new level: one level up, clamped to the row's
            // `alev`. An absent ability is not raised (the level natives cannot add one - :17788 says so
            // for `SetUnitAbilityLevel`), and the documented `maxlevel+1` bug (:17774) is not modelled;
            // the map's one site (`:13908`) raises a `alev` 2 row from 1 to 2, where neither applies.
            "UnitRemoveAbility" | "IncUnitAbilityLevel" if self.caps.ability_rows => {
                let (ability, unit) = (n(1), arg(0));
                let Some(u) = st.unit(&unit) else { return Ok(Value::Bool(false)) };
                let have = u.abilities.get(&ability).copied().unwrap_or(0);
                let host = u.host_key.is_some();
                if host && DAMAGE_MODEL_ROWS.contains(&ability) {
                    return Err(VmError::Unsupported(format!("{name} {} on a world unit", rawcode(ability))));
                }
                let level = if name == "UnitRemoveAbility" {
                    if let Some(u) = st.unit_mut(&unit) {
                        u.abilities.remove(&ability);
                    }
                    0
                } else if have == 0 {
                    return Ok(Value::Int(0));
                } else {
                    let max = self.max_level.get(&ability).copied().unwrap_or(have).max(1);
                    let level = (have + 1).min(max);
                    if let Some(u) = st.unit_mut(&unit) {
                        u.abilities.insert(ability, level);
                    }
                    level
                };
                if host && level != have {
                    if let Some(w) = self.world(st, &unit) {
                        let (target, key) = (w.body, w.key);
                        self.effects.push(Effect::Level { target, key, ability, level });
                    }
                }
                if name == "UnitRemoveAbility" {
                    Value::Bool(have > 0)
                } else {
                    Value::Int(level)
                }
            }
            // FOUNDATION checkpoint 18: common.j `GetPlayerStartLocation`: "If the player has a start
            // location on the map ... it will return the player's ID ... If the player does not have
            // a start location on the map, it will return -1"; the map's `config` assigns them.
            "GetPlayerStartLocation" => Value::Int(arg(0).handle().and_then(|_| st.player_index(&arg(0))).and_then(|p| st.player_starts.get(&p).copied()).unwrap_or(-1)),
            "GetStartLocationX" | "GetStartLocationY" | "GetStartLocationLoc" => {
                let Some(&(x, y)) = st.start_locs.get(&n(0)) else {
                    return Err(VmError::Unsupported(format!("{name} of an undefined start location")));
                };
                match name {
                    "GetStartLocationX" => Value::Real(x),
                    "GetStartLocationY" => Value::Real(y),
                    _ => Value::Handle(st.alloc(HandleObj::Location(x, y))),
                }
            }
            // FOUNDATION checkpoint 18: sounds are presentation. The script's one
            // `GetSoundFileDuration` (`DGo` :4183) feeds only `SetSoundDuration` (:4188/:4198) and no
            // site reads a duration back (no `GetSoundDuration`), so its value cannot reach the
            // simulation; jassdoc marks it `@async` (it "might return different values for different
            // players"). Pinned by `tests::the_sound_duration_feeds_only_the_sound`.
            "GetSoundFileDuration" => Value::Int(0),
            // FOUNDATION checkpoint 18: common.j `GetLocalPlayer` (`@async`) is the client's own
            // player. The simulator is a solo game of `Player(0)` (the only user slot,
            // `GetPlayerSlotState` above), so its client is `Player(0)`; a local-only block runs as
            // that one client would run it.
            "GetLocalPlayer" => st.player(0),
            // common.j `StringHash` = `SStrHash2` ([`crate::jass_vm::string_hash`]).
            "StringHash" => match crate::jass_vm::string_hash(&arg(0).string()) {
                Some(v) => Value::Int(v),
                None => return Err(VmError::Unsupported("StringHash of a non-ASCII string".into())),
            },
            "CreateSound" => Value::Handle(st.alloc(HandleObj::Opaque(name.to_owned()))),
            "SetSoundDuration" | "SetSoundChannel" | "SetSoundVolume" | "SetSoundPitch" | "SetSoundDistances" | "SetSoundDistanceCutoff"
            | "SetSoundConeAngles" | "SetSoundConeOrientation" | "SetSoundPosition" | "AttachSoundToUnit" | "StartSound" | "StopSound"
            | "KillSoundWhenDone" => Value::Null,
            // FOUNDATION checkpoint 18: common.j `GetHeroStr/Agi/Int(whichHero, includeBonuses)` and
            // `GetHeroLevel`. The base value is the level's natural attribute plus permanent script
            // changes (`hero.rs`).
            //
            // FOUNDATION checkpoint 32: `includeBonuses` is answered under [`Caps::hero_bonus`]. The
            // engine adds the attribute bonuses of the hero's items, abilities and buffs to that
            // base, and this map holds no such source: no `war3map.w3a` row is on an attribute-bonus
            // base (`AIam`/`AIsm`/`AIi*`/`Aamk`), none of the 15 `war3map.w3t` items sets an
            // attribute field (`Istr`/`Iagi`/`Iint`; all 15 are `soul`-parented, whose base row the
            // Step43 decode records as a charge counter), and the script never calls `SetHeroStr`,
            // `SetHeroAgi` or `SetHeroInt`. (`ModifyHeroStat`, which it does call 24 times, sets the
            // **base** attributes - a `SET` from another hero or `AIF`'s +10 - and both forms read
            // that base.) So the bonus the port can establish is 0 for every body, and both forms
            // answer the base; a source added later (an attribute item, an `Aamk` skill) would have
            // to be modelled here instead of silently ignored.
            "GetHeroStr" | "GetHeroAgi" | "GetHeroInt" | "GetHeroLevel" => {
                let Some((level, attrs)) = self.world(st, &arg(0)).and_then(|w| w.hero) else {
                    return Err(VmError::Unsupported(format!("{name} of a body without hero state")));
                };
                match name {
                    "GetHeroLevel" => Value::Int(level),
                    _ if arg(1).truthy() && !self.caps.hero_bonus => return Err(VmError::Unsupported(format!("{name} with bonuses"))),
                    "GetHeroStr" => Value::Int(attrs[0] as i32),
                    "GetHeroAgi" => Value::Int(attrs[1] as i32),
                    _ => Value::Int(attrs[2] as i32),
                }
            }
            "IsUnitInRangeLoc" if self.caps.unit_range => {
                // FOUNDATION checkpoint 32: `IsUnitInRangeLoc(whichUnit, whichLocation, distance)`
                // (common.j :18637) is true when the unit's **origin** is within `distance` plus the
                // unit's own collision size of the location. The collision term is the whole point
                // of the family (Hive "Disparity between AoE" 311344, Dr Super Good: "The unit in
                // range of point function does factor in the passed unit's collision size when
                // performing the test"; Hive "[Trigger] Range Indicator!" 347895 uses
                // `IsUnitInRangeLoc(u, p, aoe + source collision)`), and the radius is the type's
                // `ucol` ([`crate::unit::BASE_COLLISION_ROWS`] for a parent). FOUNDATION checkpoint
                // 33: a null location is the map origin, like every other location read
                // (`engine-external:null-location-is-origin`).
                let (x, y) = match st.location(&arg(1)) {
                    Some(point) => point,
                    None if matches!(arg(1), Value::Null) => (0.0, 0.0),
                    None => return Err(st.rt("IsUnitInRangeLoc of a non-location")),
                };
                let distance = r(2);
                let (ux, uy, radius) = match st.unit(&arg(0)) {
                    Some(u) => {
                        let radius = self
                            .collisions
                            .get(&u.type_id)
                            .copied()
                            .ok_or_else(|| VmError::Unsupported("IsUnitInRangeLoc of a type with no collision size".into()))?;
                        (u.x, u.y, radius)
                    }
                    None => return Ok(Value::Bool(false)),
                };
                let dist = ((ux - x).powi(2) + (uy - y).powi(2)).sqrt();
                Value::Bool(dist <= distance + radius)
            }
            "GetUnitState" | "GetWidgetLife" => {
                let state = if name == "GetWidgetLife" { 0 } else { n(1) };
                match self.world(st, &arg(0)) {
                    // common.j: `UNIT_STATE_LIFE` = ConvertUnitState(0), `MAX_LIFE` 1, `MANA` 2,
                    // `MAX_MANA` 3.
                    Some(w) if state <= 1 && !w.life_known => {
                        return Err(VmError::Unsupported(format!("GetUnitState {state} of an unmodelled unit")))
                    }
                    Some(w) if state == 0 => Value::Real(self.life_set.get(&w.key).copied().unwrap_or(w.life)),
                    Some(w) if state == 1 => Value::Real(w.max_life),
                    Some(w) if (state == 2 || state == 3) && w.mana.is_some() => {
                        let (mana, max) = w.mana.unwrap_or_default();
                        Value::Real(if state == 3 { max } else { self.mana_set.get(&w.key).copied().unwrap_or(mana) })
                    }
                    Some(_) => return Err(VmError::Unsupported(format!("GetUnitState {state}"))),
                    None => Value::Real(0.0),
                }
            }
            "SetUnitState" => {
                let state = n(1);
                match self.world(st, &arg(0)) {
                    Some(w) if state == 2 && w.mana.is_some() => {
                        let max = w.mana.unwrap_or_default().1;
                        let value = r(2).clamp(0.0, max.max(0.0));
                        let (key, target) = (w.key, w.body);
                        self.mana_set.insert(key, value);
                        self.effects.push(Effect::Mana { target, value });
                    }
                    // Army units only as a counter that stays alive (a kill is not modelled).
                    Some(w) if state == 0
                        && w.life_known
                        && (matches!(w.body, Body::Lane(_)) || (matches!(w.body, Body::Army(_)) && r(2) > 0.405)) =>
                    {
                        let value = r(2).clamp(0.0, w.max_life);
                        let (key, target) = (w.key, w.body);
                        self.life_set.insert(key, value);
                        self.effects.push(Effect::Life { target, value });
                    }
                    Some(_) => return Err(VmError::Unsupported(format!("SetUnitState {state}"))),
                    None => {}
                }
                Value::Null
            }
            "IsUnitType" => {
                let class = self.unit_types.get(&n(1)).copied();
                match (self.world(st, &arg(0)), class) {
                    (Some(w), Some("dead")) => Value::Bool(w.life <= 0.405),
                    (Some(w), Some(c)) => Value::Bool(w.classes.contains(c)),
                    // FOUNDATION checkpoint 23: a killed script dummy is dead (common.j :16810). Before
                    // checkpoint 23 no dummy could die, so this arm never answered differently.
                    (None, Some("dead")) => Value::Bool(st.unit(&arg(0)).is_some_and(|u| u.dead)),
                    (None, Some(_)) => Value::Bool(false),
                    (_, None) => return Err(VmError::Unsupported(format!("IsUnitType {}", n(1)))),
                }
            }
            "UnitDamageTarget" => {
                if let Some(w) = self.world(st, &arg(1)) {
                    let (body, life) = (w.body, self.life_set.get(&w.key).copied().unwrap_or(w.life));
                    if life > 0.405 {
                        self.damage(body, r(2), n(5), n(6));
                    }
                }
                Value::Bool(true)
            }
            "UnitDamagePoint" => {
                // common.j `UnitDamagePoint(source, delay, radius, x, y, amount, ...)`: the area hit
                // lands `delay` seconds later at the point; the timer queue runs it then.
                if r(1) > 0.0 {
                    st.timer_seq += 1;
                    let seq = st.timer_seq;
                    let mut args = a.to_vec();
                    args[1] = Value::Real(0.0);
                    st.delayed.push((st.now + f64::from(r(1)), seq, args));
                    return Ok(Value::Bool(true));
                }
                let (radius, x, y, amount) = (r(2), r(3), r(4), r(5));
                let hit: Vec<Body> = self
                    .units
                    .iter()
                    .filter(|u| u.life > 0.405 && ((u.x - x).powi(2) + (u.y - y).powi(2)).sqrt() <= radius)
                    .map(|u| u.body)
                    .collect();
                for body in hit {
                    self.damage(body, amount, n(8), n(9));
                }
                Value::Bool(true)
            }
            "CreateUnit" | "CreateUnitAtLoc" => {
                let ty = n(1);
                let owner = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                // FOUNDATION checkpoint 24: while the script's own spawn function for stage `k`
                // runs, its `CreateUnit(Player(5),$6e30..,GetRectCenterX(Oc),GetRectCenterY(Oc),
                // bj_UNIT_FACING)` (`Z7F` :34048 and the other thirteen, all `CreateUnit`) **is**
                // the creation of that stage body. The episode's body is already presented, so the
                // call interns its handle (`stage_body_key`) and returns it: everything the spawn
                // function then does - the two ability writes, the `EVENT_UNIT_DAMAGED`
                // registration, the `KMo` timer - happens to the body the episode simulates, and
                // the trigger the script registered is the one a stage hit fires.
                if self.caps.stage_script && name == "CreateUnit" && owner == 5 {
                    let adopts = self.stage_index.filter(|k| {
                        crate::story::STAGES.get(*k).is_some_and(|s| type_id(s.unit) == ty)
                    });
                    if let Some(index) = adopts {
                        let key = stage_body_key(index);
                        if let Some(&h) = st.host_units.get(&key) {
                            return Ok(Value::Handle(h));
                        }
                        return Ok(st.host_unit(key, VmUnit { type_id: ty, owner, x: r(2), y: r(3), facing: r(4), ..Default::default() }));
                    }
                }
                // FOUNDATION checkpoint 32: a type whose kit carries an order-only active
                // (`ORDER_ONLY_BASES`) may be placed too - it does nothing until ordered, and every
                // order for one of its rows is refused in [`Self::order`].
                let kit = self
                    .kits
                    .get(&ty)
                    .or_else(|| if self.caps.dummy_order_only { self.order_only_kits.get(&ty) } else { None })
                    .or_else(|| if self.caps.dummy_noop_kit { self.noop_kits.get(&ty) } else { None });
                if !self.inert.contains(&ty) && kit.is_none() {
                    return Err(VmError::Unsupported(format!("dummy {} carries abilities", rawcode(ty))));
                }
                let abilities: BTreeMap<i32, i32> = kit.into_iter().flatten().map(|a| (*a, 1)).collect();
                let (x, y, facing) = if name == "CreateUnit" {
                    (r(2), r(3), r(4))
                } else {
                    // A null location (a global the unmodelled init never set, e.g. `mEF`'s
                    // `LoadLocationHandle(ZR,..)` `:60497`) stays refused. FOUNDATION checkpoint 33
                    // answers a null **read** as the map origin, but the citation is about reads
                    // ("most natives treat null as a location of (0,0)"), and placing a dummy at
                    // the origin is a number the port would be guessing at, not reading.
                    // FOUNDATION checkpoint 36 answers the creation too: the engine keeps the unit
                    // and puts it at the map's centre (Hive 352045: "when you attempt to create a
                    // Unit at a Point that doesn't exist ... it'll instead default to the center of
                    // the map. This is a safety precaution that ensures that you always Create the
                    // unit"), so the port places it at the origin - the same point a null location
                    // reads as (checkpoint 33). The four sites the census names are all effect
                    // dummies whose slot units were null (`jBF(as,2,GetUnitLoc(LoadUnitHandle(..)))`
                    // writes a null location, `:24630`-`:24631`), and the dummy's position after the
                    // creation is read nowhere in those paths.
                    match st.location(&arg(2)) {
                        Some(xy) => (xy.0, xy.1, r(3)),
                        None if self.caps.null_create => (0.0, 0.0, r(3)),
                        None => return Err(VmError::Unsupported("CreateUnitAtLoc of a null location".into())),
                    }
                };
                st.new_unit(VmUnit { type_id: ty, owner, x, y, facing, abilities, ..Default::default() })
            }
            "UnitApplyTimedLife" => {
                if let Some(u) = st.unit_mut(&arg(0)) {
                    if u.host_key.is_some() {
                        return Err(VmError::Unsupported("timed life on a world unit".into()));
                    }
                    u.timed_life = Some(r(2));
                }
                Value::Null
            }
            // FOUNDATION checkpoint 22: the unit-event dispatcher and the body-state natives. Every
            // arm is gated by `Caps`, so under the pinned configuration these names keep answering
            // `Unsupported` exactly as they did before checkpoint 22 and no measured set can move.
            "TriggerRegisterUnitEvent" if self.caps.unit_events => {
                // common.j :15715 `TriggerRegisterUnitEvent(whichTrigger, whichUnit, whichEvent)`:
                // the trigger is dispatched for that one unit's event. All 22 map sites (`:4174`,
                // `:7514`, `:7849`, `:10080`, `:12327-:12328`, `:34055`, `:34071`, ...) are `call`
                // statements, so the returned `event` handle is never read; it is still allocated
                // as its declared type.
                if let (Some(t), Some(u)) = (arg(0).handle(), arg(1).handle()) {
                    let event = n(2);
                    if let Some(HandleObj::Trigger(tr)) = st.handle_mut(t) {
                        tr.unit_events.push((u, event));
                    }
                }
                Value::Handle(st.alloc(HandleObj::Opaque("unitevent".to_owned())))
            }
            "GetEventDamage" if self.caps.unit_events => Value::Real(st.ctx.damage),
            "GetEventDamageSource" if self.caps.unit_events => st.ctx.damage_source.map(Value::Handle).unwrap_or(Value::Null),
            "GetOrderedUnit" if self.caps.unit_events => st.ctx.trigger_unit.map(Value::Handle).unwrap_or(Value::Null),
            "GetIssuedOrderId" if self.caps.unit_events => Value::Int(st.ctx.order),
            "GetOrderTargetUnit" if self.caps.unit_events => st.ctx.order_target.map(Value::Handle).unwrap_or(Value::Null),
            "GetOrderPointX" if self.caps.unit_events => Value::Real(st.ctx.order_point.map_or(0.0, |p| p.0)),
            "GetOrderPointY" if self.caps.unit_events => Value::Real(st.ctx.order_point.map_or(0.0, |p| p.1)),
            "SetUnitX" | "SetUnitY" if self.caps.unit_position => {
                let target = arg(0);
                match st.unit(&target).map(|u| u.host_key) {
                    // common.j :16905 `SetUnitX`/`:16920 `SetUnitY`: "This is a low level call and
                    // ignores all pathing". A script dummy's position is the VM's own, so the write
                    // is exact. A world body's is the episode's, and the FOUNDATION checkpoint-37
                    // answer splits by body (see [`Caps::body_motion`]): an army body's coordinate is
                    // a two-number station the episode owns, so the write lands there; a lane row
                    // walks a one-number track ([`crate::spell::Body::Lane`] -> `pos_at`) and the
                    // stage stands at the layer's own point, so neither can hold an arbitrary (x, y)
                    // and both keep refusing rather than being moved to a guessed station.
                    Some(Some(key)) if self.caps.body_motion => {
                        let Some((body, x, y)) = self
                            .units
                            .iter()
                            .find(|u| u.key == key)
                            .map(|u| (u.body, u.x, u.y))
                        else {
                            return Err(VmError::Unsupported(format!("{name} on a world unit")));
                        };
                        if !matches!(body, Body::Army(_)) {
                            let what = if matches!(body, Body::Lane(_)) { "lane body" } else { "stage body" };
                            return Err(VmError::Unsupported(format!("{name} on a {what}")));
                        }
                        // The other coordinate is the body's *current* one, which may be a write
                        // earlier in this dispatch (the world list still holds the episode's own).
                        let current = st.unit(&target).map(|u| (u.x, u.y)).unwrap_or((x, y));
                        let value = r(1);
                        let (nx, ny) = if name == "SetUnitY" { (current.0, value) } else { (value, current.1) };
                        if let Some(u) = st.unit_mut(&target) {
                            u.x = nx;
                            u.y = ny;
                        }
                        self.effects.push(Effect::Position { target: body, key, x: nx, y: ny });
                    }
                    Some(Some(_)) => return Err(VmError::Unsupported(format!("{name} on a world unit"))),
                    Some(None) => {
                        let value = r(1);
                        if let Some(u) = st.unit_mut(&target) {
                            if name == "SetUnitY" {
                                u.y = value;
                            } else {
                                u.x = value;
                            }
                        }
                    }
                    // A null unit is a no-op, the way the pinned `SetUnitUserData` arm treats one:
                    // the map's `:5201` passes a unit local that a failed creation left null.
                    None => {}
                }
                Value::Null
            }
            "SetUnitUserData" if self.caps.user_data => {
                let target = arg(0);
                match st.unit(&target).map(|u| u.host_key) {
                    Some(Some(_)) => {
                        let value = n(1);
                        if let Some(u) = st.unit_mut(&target) {
                            u.user_data = value;
                        }
                        if let Some(w) = self.world(st, &target) {
                            let (body, key) = (w.body, w.key);
                            self.effects.push(Effect::UserData { target: body, key, value });
                        }
                    }
                    Some(None) => {
                        if let Some(u) = st.unit_mut(&target) {
                            u.user_data = n(1);
                        }
                    }
                    // A null unit is a no-op (the pinned arm below does the same).
                    None => {}
                }
                Value::Null
            }
            "GetUnitMoveSpeed" if self.caps.move_speed => match self.world(st, &arg(0)).map(|w| (w.type_id, w.move_speed, w.buffs.values().any(|b| matches!(b.kind, BuffKind::Slow { .. })))) {
                // The port holds its own `Aslo` slows, so a slowed body's speed is not the type's
                // base value; how the engine composes the two is not established here.
                Some((_, _, true)) => return Err(VmError::Unsupported("GetUnitMoveSpeed of a slowed body".into())),
                Some((_, Some(speed), false)) => Value::Real(speed),
                // FOUNDATION checkpoint 34: a type that leaves `umvs` alone stands in its
                // parent's `UnitBalance.slk` `spd` row (Hive "Movement Speed Issues", 256128:
                // "base: spd value in the object editor", `GetUnitMoveSpeed` returns that base
                // while no bonus applies). The 16 base rows are [`crate::unit::BASE_SPEED_ROWS`];
                // a parent outside them still rolls back.
                Some((ty, None, false)) if self.caps.speed_base => match self.speeds.get(&ty) {
                    Some(speed) => Value::Real(*speed),
                    None => return Err(VmError::Unsupported("GetUnitMoveSpeed of a type with no speed row".into())),
                },
                Some((_, None, false)) => return Err(VmError::Unsupported("GetUnitMoveSpeed of a type with no umvs".into())),
                None => return Err(VmError::Unsupported("GetUnitMoveSpeed of a non-world unit".into())),
            }
            // FOUNDATION checkpoint 34: all five map sites (`CFF` :7955-:7991) write the effect
            // dummies they created lines earlier, and no site reads a dummy's speed back (all nine
            // `GetUnitMoveSpeed` sites read a world body - pinned by
            // `spell::tests::every_move_speed_read_site_targets_a_world_body`), so the write is
            // accepted and read by nothing, the shape checkpoint 29's body pause took. A world
            // body keeps refusing: its speed is the episode's geometry, and no map site names one.
            "SetUnitMoveSpeed" if self.caps.speed_write => {
                if self.world(st, &arg(0)).is_some() {
                    return Err(VmError::Unsupported("SetUnitMoveSpeed of a world unit".into()));
                }
                if arg(0).handle().is_none() {
                    return Err(VmError::Unsupported("SetUnitMoveSpeed of a null unit".into()));
                }
                Value::Null
            }
            // FOUNDATION checkpoint 26: `GetUnitAcquireRange` (:17065) of a world body, the read
            // `fPt` (:5228) makes to turn the attacker's order into a target check.
            "GetUnitAcquireRange" if self.caps.acquire_range => match self.world(st, &arg(0)) {
                Some(w) => match w.acquire_range {
                    Some(range) => Value::Real(range),
                    None => return Err(VmError::Unsupported("GetUnitAcquireRange of a type with no uacq".into())),
                },
                // A script dummy's type is a weaponless base (`ewsp`), whose row carries no
                // acquisition range; nothing in the sample reads one either.
                None => return Err(VmError::Unsupported("GetUnitAcquireRange of a non-world unit".into())),
            },
            // FOUNDATION checkpoint 29: common.j :17090 `GetUnitDefaultAcquireRange` - the range the
            // unit *type* carries, which `:36777` (`R2I(TJt)-2`) and `:74648`
            // (`R2I(vJt)-Mto(3,5)`) turn into a spawn-row/level index. The port models no
            // `SetUnitAcquireRange` (the script holds no such call), so the body's current range and
            // its default are the same number here; the arm says that rather than inventing a
            // difference. A type with no `uacq` and no weapon row, and a script dummy, stay
            // unmodelled exactly as in the `GetUnitAcquireRange` arm above.
            "GetUnitDefaultAcquireRange" if self.caps.default_values => match self.world(st, &arg(0)) {
                Some(w) => match w.acquire_range {
                    Some(range) => Value::Real(range),
                    None => return Err(VmError::Unsupported("GetUnitDefaultAcquireRange of a type with no uacq".into())),
                },
                None => return Err(VmError::Unsupported("GetUnitDefaultAcquireRange of a non-world unit".into())),
            },
            // FOUNDATION checkpoint 29: common.j :17109 `GetUnitDefaultPropWindow`, "a unit's default
            // propulsion window angle in degrees" - the one prop-window native that is not in
            // radians (`:17105` spells the conversion out). Answered from the same row the
            // checkpoint-28 pair resolves, in that row's own unit, with no script write applied.
            "GetUnitDefaultPropWindow" if self.caps.default_values => match self.world(st, &arg(0)) {
                Some(w) => match w.prop_window_default {
                    Some(degrees) => Value::Real(degrees),
                    None => return Err(VmError::Unsupported("GetUnitDefaultPropWindow of a type with no prop window".into())),
                },
                None => return Err(VmError::Unsupported("GetUnitDefaultPropWindow of a non-world unit".into())),
            },
            // FOUNDATION checkpoint 28: common.j :17073-:17079 `GetUnitPropWindow` of a world body,
            // "a unit's propulsion window angle in radians". The eight map reads are the freeze
            // guard `GetUnitPropWindow(u)*bj_RADTODEG != 64.` (:7749, :17235, :27600, :31079,
            // :32920, :74553, :77516, :77572), so the answer is the value the episode presents: the
            // value a write in this dispatch set, else the body's own ([`WorldUnit::prop_window`],
            // the type's `uprw` or its parent's `propWin` in radians).
            "GetUnitPropWindow" if self.caps.prop_window => match self.world(st, &arg(0)) {
                Some(w) => match self.prop_window_set.get(&w.key).copied().or(w.prop_window) {
                    Some(value) => Value::Real(value),
                    None => return Err(VmError::Unsupported("GetUnitPropWindow of a type with no prop window".into())),
                },
                // A script dummy's prop window is not read anywhere in the script (all 8 reads are
                // of `GetTriggerUnit()`, a world body), so a dummy read stays unmodelled.
                None => return Err(VmError::Unsupported("GetUnitPropWindow of a non-world unit".into())),
            },
            // FOUNDATION checkpoint 28: common.j :17014-:17037 `SetUnitPropWindow(u, radians)`. The
            // map calls it only as Blizzard.j `SetUnitPropWindowBJ(u, degrees)` (:8380-:8390), which
            // clamps to [1, 359] and converts; the write lands on the body and is carried back as
            // [`Effect::PropWindow`] so a later attack's guard reads the same value.
            "SetUnitPropWindow" if self.caps.prop_window => {
                match self.world(st, &arg(0)) {
                    Some(w) => {
                        let (key, body) = (w.key, w.body);
                        let value = r(1);
                        self.prop_window_set.insert(key, value);
                        self.effects.push(Effect::PropWindow { target: body, key, value });
                    }
                    // A script dummy's window is not a state the port holds (a dummy has no
                    // movement gate to read it back from); a null unit is a no-op.
                    None if arg(0).handle().is_some() => {
                        return Err(VmError::Unsupported("SetUnitPropWindow of a non-world unit".into()))
                    }
                    None => {}
                }
                Value::Null
            }
            "GetUnitCurrentOrder" if self.caps.current_order => {
                let target = arg(0);
                match st.unit(&target).map(|u| (u.host_key, u.order)) {
                    // `GetUnitCurrentOrder` (common.j :19184) of a world body. Since checkpoint 26
                    // the answer is the order the episode holds for that body
                    // ([`WorldUnit::order`]): the script's own last write to it, or 0 when the
                    // port, which issues an attack order to nobody, has nothing else to report.
                    Some((Some(_), _)) if self.caps.body_order => {
                        match self.world(st, &target).and_then(|w| w.order) {
                            Some(id) => Value::Int(id),
                            // The episode is walking this body under the player's own order, so the
                            // engine's answer would be that order and the port does not hold its id.
                            None => return Err(VmError::Unsupported("GetUnitCurrentOrder of a body the episode is moving".into())),
                        }
                    }
                    // Under an earlier caps set a body's order is not answered at all.
                    Some((Some(_), _)) => return Err(VmError::Unsupported("GetUnitCurrentOrder of a world body".into())),
                    Some((None, order)) => Value::Int(order),
                    // A null unit has no order.
                    None => Value::Int(0),
                }
            }
            "SetUnitUserData" => {
                if let Some(u) = st.unit_mut(&arg(0)) {
                    if u.host_key.is_some() {
                        return Err(VmError::Unsupported("SetUnitUserData on a world unit".into()));
                    }
                    u.user_data = n(1);
                }
                Value::Null
            }
            "GetUnitUserData" => Value::Int(st.unit(&arg(0)).map(|u| u.user_data).unwrap_or(0)),
            // FOUNDATION checkpoint 25: the order-id family ([`CP25_NATIVES`]). The encoding is
            // [`order_id`]'s, the same one the initialisation host answers 0 for (common.j :1749:
            // "Do not use this in a global initialisation (map init) as it returns 0 there").
            "OrderId" if self.caps.order_ids => Value::Int(order_id(&arg(0).string())),
            "String2OrderIdBJ" if self.caps.order_ids => Value::Int(string2_order_id(&arg(0).string())),
            "UnitId" if self.caps.order_ids => Value::Int(unit_id(&arg(0).string())),
            // common.j :1772 / :1790: both `*2String` natives carry `@bug Always returns null after
            // the game is loaded`, and `OrderId2String`'s body adds "Returns empty string in this
            // case" for an id with no text form. A dispatch runs after the map is loaded, so the
            // empty string is the documented answer.
            "OrderId2String" | "UnitId2String" if self.caps.order_ids => Value::Str(Arc::from("")),
            "IssueTargetOrderById" | "IssuePointOrderById" | "IssueImmediateOrderById" if self.caps.order_ids => {
                let id = n(1);
                // The engine looks the order up by id. The port owns every id the script can
                // compute, so the six registered engine orders come from the table and every other
                // id from the script's own literals ([`order_names`]); an id neither names (the
                // unit-id form, or a value read back from the engine) rolls back.
                let order: String = match order_name(id) {
                    Some(name) => name.to_owned(),
                    None => match self.order_names.get(&id) {
                        Some(name) => name.clone(),
                        None => return Err(VmError::Unsupported(format!("{name} of the id {id}"))),
                    },
                };
                // Only the unit-target form has a modelled cast ([`WorldHost::order`]); the point
                // and immediate forms are unmodelled there for every order string too, so they
                // report the same reason their string counterparts do. FOUNDATION checkpoint 27:
                // the immediate form is now routed as its string counterpart, because a world
                // body answers one immediate order (`metamorphosis`, and `holdposition` since
                // checkpoint 26). FOUNDATION checkpoint 30: the point form is routed too - the map's
                // `dreadlordinferno` casts are all `IssuePointOrderById(d,OrderId("dreadlordinferno"),x,y)`.
                let plain = match name {
                    "IssueTargetOrderById" => "IssueTargetOrder",
                    "IssueImmediateOrderById" => "IssueImmediateOrder",
                    "IssuePointOrderById" => "IssuePointOrder",
                    _ => return Err(VmError::Unsupported(format!("{name} {order}"))),
                };
                let mut by_string = a.to_vec();
                by_string[1] = Value::Str(Arc::from(order.as_str()));
                self.order(st, plain, &by_string)?
            }
            "IssueTargetOrder" | "IssuePointOrder" | "IssuePointOrderLoc" | "IssueImmediateOrder" => self.order(st, name, a)?,
            "UnitRemoveBuffs" => {
                let (positive, negative) = (a.get(1).is_some_and(|v| matches!(v, Value::Bool(true))), a.get(2).is_some_and(|v| matches!(v, Value::Bool(true))));
                if let Some(w) = self.world(st, &arg(0)) {
                    // Positive buffs the port does not hold as `Buff`s (berserk, auras, item
                    // buffs) would be stripped too; only a negative strip is modelled.
                    if positive {
                        return Err(VmError::Unsupported("UnitRemoveBuffs of positive buffs".into()));
                    }
                    let (key, target) = (w.key, w.body);
                    let mut held: BTreeMap<i32, Buff> = w.buffs.clone();
                    for (id, b) in self.buff_set.get(&key).into_iter().flatten() {
                        match b {
                            Some(b) => held.insert(*id, *b),
                            None => held.remove(id),
                        };
                    }
                    let now = st.now;
                    let gone: Vec<i32> = held.iter().filter(|(_, b)| b.active(now) && b.kind.negative() && negative).map(|(id, _)| *id).collect();
                    for id in gone {
                        self.buff_set.entry(key).or_default().insert(id, None);
                        if id != 0 {
                            if let Some(u) = st.unit_mut(&arg(0)) {
                                u.abilities.remove(&id);
                            }
                        }
                    }
                    if negative {
                        self.effects.push(Effect::Unbuff { target, key, positive, negative });
                    }
                }
                Value::Null
            }
            // FOUNDATION checkpoint 23: the natives a dispatch answers from the port's own objects,
            // or that nothing in the script reads back. Each arm is gated by `Caps`, so a
            // configuration without them answers `Unsupported` exactly as before.
            "IsUnitOwnedByPlayer" if self.caps.ownership => {
                // common.j :18556: `IsUnitOwnedByPlayer(whichUnit, whichPlayer)` is the owner
                // comparison; both values are the port's own.
                match (st.unit(&arg(0)).map(|u| u.owner), st.player_index(&arg(1))) {
                    (Some(owner), Some(p)) => Value::Bool(owner == p),
                    // A null unit is owned by nobody, and a non-player cannot be an owner.
                    _ => Value::Bool(false),
                }
            }
            // FOUNDATION checkpoint 24: common.j :18690 `GetPlayerController` answers from the
            // map's own `SetPlayerController` writes in `config` (`:84125`-`:84134`); the stage
            // body's damage meter `b7F` (`:36289`) branches on it.
            "GetPlayerController" if self.caps.player_controller => {
                let p = st.player_index(&arg(0)).unwrap_or(-1);
                Value::Enum(st.player_controllers.get(&p).copied().unwrap_or(0))
            }
            // FOUNDATION checkpoint 33: the player-state store's two money counters, the only
            // `SetPlayerState`/`GetPlayerState` pair the port owns.
            //
            // `p = -1` is not a player (the map passes a player local, `Gso`'s `Lso`, that its own
            // branch always fills) - refused rather than stored under a key no player has.
            "GetPlayerState" if self.caps.player_state => {
                let p = st.player_index(&arg(0));
                let state = n(1);
                match (p, state) {
                    (Some(p), PLAYER_STATE_RESOURCE_GOLD | PLAYER_STATE_RESOURCE_LUMBER) => Value::Int(st.player_state(p, state)),
                    (Some(_), other) => {
                        return Err(VmError::Unsupported(format!("GetPlayerState of state {other}")));
                    }
                    (None, _) => return Err(VmError::Unsupported("GetPlayerState of a non-player".into())),
                }
            }
            "SetPlayerState" if self.caps.player_state => {
                let p = st.player_index(&arg(0));
                let state = n(1);
                let value = n(2);
                match (p, state) {
                    (Some(p), PLAYER_STATE_RESOURCE_GOLD | PLAYER_STATE_RESOURCE_LUMBER) => {
                        st.set_player_state(p, state, value);
                        self.effects.push(Effect::PlayerState { player: p, state, value });
                        Value::Null
                    }
                    (Some(_), other) => {
                        return Err(VmError::Unsupported(format!("SetPlayerState of state {other}")));
                    }
                    (None, _) => return Err(VmError::Unsupported("SetPlayerState of a non-player".into())),
                }
            }

            // FOUNDATION checkpoint 35: the tech pair over the VM's per-player tech store. common.j
            // `GetPlayerTechCount` (:19733) answers "For an upgrade: returns player's upgrade level, or
            // 0 if the player has not researched the upgrade at all" (:19703), and
            // `GetPlayerTechResearched` (:19698) is the same lookup as a boolean. Only a rawcode the
            // map's `war3map.w3q` defines as an upgrade is answered: for a **unit type** the same
            // native counts the units a player owns (:19704), which the port does not hold, so an id
            // outside the table keeps rolling back instead of reading 0.
            //
            // `specificonly` changes nothing here: it selects whether dependency equivalents count
            // (`udep`, common.j :19720-:19724), and no `war3map.w3q` row of this map writes `udep` at
            // all (pinned by `spell::tests::no_upgrade_in_the_map_has_dependency_equivalents`), so
            // the two values answer the same level.
            "GetPlayerTechCount" if self.caps.tech_reads => {
                let id = n(1);
                match (st.player_index(&arg(0)), self.upgrades.contains(&id)) {
                    (Some(p), true) => Value::Int(st.player_tech(p, id)),
                    (Some(_), false) => return Err(VmError::Unsupported(format!("GetPlayerTechCount of {}", rawcode(id)))),
                    (None, _) => return Err(VmError::Unsupported("GetPlayerTechCount of a non-player".into())),
                }
            }
            "GetPlayerTechResearched" if self.caps.tech_reads => {
                let id = n(1);
                match (st.player_index(&arg(0)), self.upgrades.contains(&id)) {
                    (Some(p), true) => Value::Bool(st.player_tech(p, id) > 0),
                    (Some(_), false) => return Err(VmError::Unsupported(format!("GetPlayerTechResearched of {}", rawcode(id)))),
                    (None, _) => return Err(VmError::Unsupported("GetPlayerTechResearched of a non-player".into())),
                }
            }
            // A write is the player's level in the upgrade, carried back as [`Effect::Tech`] so the
            // episode can mirror a write to `Player(0)` on the level table it owns.
            "SetPlayerTechResearched" if self.caps.tech_reads => {
                let id = n(1);
                let level = n(2);
                match (st.player_index(&arg(0)), self.upgrades.contains(&id)) {
                    (Some(p), true) => {
                        st.set_player_tech(p, id, level);
                        self.effects.push(Effect::Tech { player: p, upgrade: id, level });
                        Value::Null
                    }
                    (Some(_), false) => return Err(VmError::Unsupported(format!("SetPlayerTechResearched of {}", rawcode(id)))),
                    (None, _) => return Err(VmError::Unsupported("SetPlayerTechResearched of a non-player".into())),
                }
            }
            // FOUNDATION checkpoint 34: the item-charges pair (common.j :16634/:16641). The map's
            // per-player counters (`st`/`on`/`KN`/`mn`/`Yp`) are items, and every read a sampled
            // dispatch makes finds the global still null - the creation sites (`CreateItem` in the
            // exchange handlers, :7556, :25831, :54910, :5630, :66300) are not dispatched - so the
            // engine's null reading is what a dispatch needs: Hive "Zero Item Charges" (352363),
            // Nichilus: "will be evaluated as '(Charges remaining in (No item))' which will evaluate
            // as 0". A write to a null item does nothing the port could read back, the same no-op a
            // null unit's `SetUnitMoveSpeed` is. The dispatch holds no item handle yet (`CreateItem`
            // is not a dispatch answer), so a non-null item still refuses rather than half-answer.
            "GetItemCharges" if self.caps.item_charges => {
                if arg(0).handle().is_none() {
                    Value::Int(0)
                } else {
                    return Err(VmError::Unsupported("GetItemCharges of an item the port does not hold".into()));
                }
            }
            "SetItemCharges" if self.caps.item_charges => {
                if arg(0).handle().is_some() {
                    return Err(VmError::Unsupported("SetItemCharges of an item the port does not hold".into()));
                }
                Value::Null
            }
            "KillUnit" | "RemoveUnit" | "PauseUnit" | "BlzPauseUnitEx" | "ShowUnit" if self.caps.dummy_lifecycle => {
                let target = arg(0);
                match st.unit(&target).map(|u| u.host_key) {
                    // FOUNDATION checkpoint 29: `PauseUnit`/`BlzPauseUnitEx` of a **world body**: the
                    // map's GX phase machines pause the body a spell's animation machine owns and
                    // unpause it at phase 4 (`:6209`/`:6238`, `:7221`/`:7289`, ...), and 28 mentions in
                    // the census stop there. The port accepts the call and stores nothing, which is the
                    // safe structure the checkpoint set out to look for: a paused body has no activity
                    // gate here (the port's lane damage is not per-attack, the same residual checkpoint
                    // 28 recorded for the prop window), so there is nothing a mid-machine rollback could
                    // leave frozen; and no dispatch reads a body's pause state - the script's only two
                    // `IsUnitPaused` reads (`:27133`, `:27142`) sit inside the group-enum action `S1o`
                    // and no handler in the 400-dispatch sample reaches one (the census never names
                    // `IsUnitPaused`) - so there is no value to answer either. `IsUnitPaused` stays
                    // unmodelled, so a path that did read one would roll back rather than be told a
                    // guess.
                    Some(Some(_)) if self.caps.body_pause && matches!(name, "PauseUnit" | "BlzPauseUnitEx") => {}
                    // FOUNDATION checkpoint 36: `ShowUnit` of a world body. The map pauses a body and
                    // hides it while a spell's animation owns it (`:54367`-`:54368`), and `ShowUnit` on
                    // a body is the same kind of write the pause above already accepts: the port holds
                    // no visibility state and no script site reads one back - no `IsUnitHidden`,
                    // `IsUnitDetected` or `IsUnitVisible` call exists in the script (pinned by
                    // `spell::tests::no_site_reads_a_units_visibility`) - so the call is accepted and
                    // stores nothing. What stays outside the model is the engine's own consequence of
                    // hiding (a hidden body is not seen, not selected and not attacked; every site
                    // that hides a body also kills or re-shows it).
                    Some(Some(_)) if self.caps.body_show && name == "ShowUnit" => {}
                    // A world body's death or visibility is the episode's (`SetUnitState` above already
                    // refuses a lane row's life write), so those stay unmodelled on one.
                    Some(Some(_)) => return Err(VmError::Unsupported(format!("{name} of a world unit"))),
                    _ => {
                        if let Some(u) = st.unit_mut(&target) {
                            match name {
                                // common.j :16810: the dummy dies and its corpse stays, so
                                // `removed` is untouched; `IsUnitType(UNIT_TYPE_DEAD)` is the reader.
                                "KillUnit" => u.dead = true,
                                // common.j :16820: the dummy leaves the world, so a later order to
                                // it answers false (`WorldHost::order` reads `removed`).
                                "RemoveUnit" => u.removed = true,
                                // :17887 / :28729 / :16825: pause and hide. The port's dummy carries
                                // no buff, effect or visibility state and the script reads none of
                                // them back (no `IsUnitPaused`, no `IsUnitHidden`), so the write is
                                // recorded nowhere. Residual: common.j's "orders are stored when
                                // paused and fired on unpause" (:17882) has nothing to act on,
                                // because the port's dummy cast is instantaneous.
                                _ => {}
                            }
                        }
                    }
                }
                Value::Null
            }
            "GetUnitFlyHeight" if self.caps.fly_height => match st.unit(&arg(0)) {
                Some(u) if u.host_key.is_some() => return Err(VmError::Unsupported("GetUnitFlyHeight of a world unit".into())),
                Some(u) => Value::Real(u.fly_height),
                None => Value::Real(0.0),
            },
            "SetUnitFlyHeight" if self.caps.fly_height => {
                // common.j :17084's setter, which the pinned layer already accepts as presentation.
                // Carrying the value lets a script's own arc read back what it wrote.
                let target = arg(0);
                if st.unit(&target).is_some_and(|u| u.host_key.is_none()) {
                    let value = r(1);
                    if let Some(u) = st.unit_mut(&target) {
                        u.fly_height = value;
                    }
                }
                Value::Null
            }
            // The client's own camera view and a queued animation: nothing in the script reads any
            // of them back (see [`CP23_NATIVES`]).
            "CameraSetSourceNoise" | "CameraSetTargetNoise" | "CameraSetSourceNoiseEx" | "CameraSetTargetNoiseEx" | "QueueUnitAnimation"
                if self.caps.presentation =>
            {
                Value::Null
            }
            "AddSpecialEffectTarget" | "AddSpecialEffect" | "AddSpecialEffectLoc" => Value::Handle(st.alloc(HandleObj::Opaque(name.to_owned()))),
            "SetUnitAnimation" | "SetUnitAnimationByIndex" | "SetUnitFlyHeight" | "SetUnitScale" | "SetUnitVertexColor" | "SetUnitTimeScale" | "DestroyEffect" => {
                Value::Null
            }
            _ => return Err(VmError::Unsupported(name.to_owned())),
        })
    }
}

/// Result of one dispatch (an attack event, or the timers due in one combat tick).
#[derive(Debug, Default)]
pub struct Dispatch {
    pub effects: Vec<Effect>,
    pub dropped_army_hits: u32,
    /// A runtime fault (not an unmodelled native): the dispatch was rolled back.
    pub error: Option<String>,
    /// The unmodelled native the executed path reached; the dispatch was rolled back and left no
    /// trace in the VM (FOUNDATION checkpoint 16).
    pub unsupported: Option<String>,
    /// Timer and delayed-damage callbacks that ran and were kept.
    pub fired: u32,
    /// Callbacks rolled back, by native.
    pub rolled_back: Vec<String>,
}

impl SpellLayer {
    /// `UNIT_TYPE_*` enum values the bridge answers, read from common.j's globals.
    pub fn unit_types(&self) -> BTreeMap<i32, &'static str> {
        let mut out = BTreeMap::new();
        for (name, class) in [
            ("UNIT_TYPE_DEAD", "dead"),
            ("UNIT_TYPE_HERO", "hero"),
            ("UNIT_TYPE_ANCIENT", "ancient"),
            ("UNIT_TYPE_MECHANICAL", "mechanical"),
            ("UNIT_TYPE_STRUCTURE", "structure"),
            ("UNIT_TYPE_UNDEAD", "undead"),
            ("UNIT_TYPE_SUMMONED", "summoned"),
            ("UNIT_TYPE_GIANT", "giant"),
            ("UNIT_TYPE_TAUREN", "tauren"),
        ] {
            if let Some(v) = self.init.global(&self.prog, name) {
                out.insert(v.int(), class);
            }
        }
        out
    }

    /// Present the world units to the VM (interned by key, refreshed each call).
    fn present(vm: &mut VmState, units: &[WorldUnit]) -> BTreeMap<u64, Value> {
        let mut handles = BTreeMap::new();
        for u in units {
            let view = VmUnit {
                host_key: None,
                type_id: u.type_id,
                owner: u.owner,
                x: u.x,
                y: u.y,
                facing: u.facing,
                abilities: u.abilities.clone(),
                // FOUNDATION checkpoint 22: the body's user-data slot as the episode holds it; a
                // write during the dispatch comes back as `Effect::UserData`.
                user_data: u.user_data,
                removed: false,
                timed_life: None,
                // FOUNDATION checkpoint 26: the order the episode can claim for this body
                // (`WorldUnit::order`); `None` keeps a read unmodelled.
                order: u.order.unwrap_or(0),
                // A body's fly height is the episode's, not the VM's (checkpoint 23 refuses a
                // `GetUnitFlyHeight` read of one).
                fly_height: 0.0,
                dead: false,
                // A presented body is not a dummy the dispatch created: it is what stands in the
                // world, and the aura scan looks for the carriers a handler makes (checkpoint 31).
                born: f64::NEG_INFINITY,
            };
            let h = vm.host_unit(u.key, view);
            handles.insert(u.key, h);
        }
        handles
    }

    /// The VM handle of the world body `key`, presenting the units first (the same interned handles
    /// [`Self::on_attack`] uses). FOUNDATION checkpoint 22.
    pub fn body_handle(vm: &mut VmState, units: &[WorldUnit], key: u64) -> Option<u32> {
        Self::present(vm, units).get(&key).and_then(Value::handle)
    }

    /// Fire `EVENT_PLAYER_UNIT_ATTACKED` for `attacker` hitting `target` (a lane row or the
    /// stage), with `units[0]` the attacker. `oi` is the shared `OI` before and after. The whole
    /// dispatch is journaled: a path that reaches an unmodelled native is rolled back.
    #[allow(clippy::too_many_arguments)]
    pub fn on_attack(
        &self,
        vm: &mut VmState,
        units: &[WorldUnit],
        target: Body,
        max_level: &BTreeMap<i32, i32>,
        oi: &mut i32,
        now: f64,
        rng: &mut dyn FnMut() -> f64,
    ) -> Dispatch {
        self.on_attack_with(self.caps, vm, units, target, max_level, oi, now, rng)
    }

    /// [`Self::on_attack`] under an explicit [`Caps`]. The episode uses [`Self::on_attack`]
    /// (`LAYER_CAPS`); the checkpoint-22 tests pass [`Caps::CP22`] so the extension can be measured
    /// without moving the pinned sample.
    #[allow(clippy::too_many_arguments)]
    pub fn on_attack_with(
        &self,
        caps: Caps,
        vm: &mut VmState,
        units: &[WorldUnit],
        target: Body,
        max_level: &BTreeMap<i32, i32>,
        oi: &mut i32,
        now: f64,
        rng: &mut dyn FnMut() -> f64,
    ) -> Dispatch {
        let unit_types = self.unit_types();
        vm.now = vm.now.max(now);
        vm.begin();
        let handles = Self::present(vm, units);
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types: &unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: None, order_names: &self.order_names, berserks: &self.berserks, auras: &self.auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades };
        let attacker = units.first().map(|u| handles[&u.key].clone());
        let target_unit = units.iter().find(|u| u.body == target);
        let target_handle = target_unit.and_then(|u| handles.get(&u.key)).cloned();
        let owner = target_unit.map(|u| u.owner).unwrap_or(-1);
        vm.set_global(&self.prog, "OI", Value::Int(*oi));
        let ctx = EventCtx {
            attacker: attacker.and_then(|v| v.handle()),
            trigger_unit: target_handle.and_then(|v| v.handle()),
            ..Default::default()
        };
        vm.ops = 0;
        let triggers: &[u32] = match owner {
            5 => &self.attack_triggers[0],
            6 => &self.attack_triggers[1],
            _ => &[],
        };
        let r = Exec { prog: &self.prog }.fire_triggers(&mut host, vm, triggers, self.attacked, owner, ctx);
        // FOUNDATION checkpoint 31: a dummy the handler left carrying an aura becomes an area.
        let r = match r {
            Ok(_) => host.collect_auras(vm),
            Err(e) => Err(e),
        };
        let mut out = Dispatch::default();
        match r {
            Ok(_) => {
                *oi = vm.global(&self.prog, "OI").map(|v| v.int()).unwrap_or(*oi);
                vm.commit();
                out.effects = host.effects;
                out.dropped_army_hits = host.dropped_army_hits;
            }
            Err(VmError::Unsupported(n)) => {
                vm.rollback();
                out.unsupported = Some(n);
            }
            Err(e) => {
                vm.rollback();
                out.error = Some(e.to_string());
            }
        }
        out
    }

    /// FOUNDATION checkpoint 24: run the map's own stage-spawn function for the body the episode has
    /// just brought up (`STAGES[index].spawn_fn`: `Z7F` :34047 for `n000`, `A1F` :4166 for `n002`,
    /// ...). The function is the script's, so it is what creates the body
    /// (`CreateUnit(Player(5),…)` adopts the presented stage - `Caps::stage_script`), writes its two
    /// abilities (`A904`, `A04Q`), starts its 1 s `KMo` timer, and registers
    /// `EVENT_UNIT_DAMAGED` on it (`:34055`): that registration is the subscription
    /// [`Self::on_unit_event`] then fires whenever the episode lands damage on that body.
    ///
    /// Journaled like every other entry point: a path that reaches an unmodelled native leaves the
    /// VM exactly as it was, so the body keeps the presentation `spell_world` gives it and has no
    /// script subscription. That is a rollback the episode records, never a silent half-spawn.
    #[allow(clippy::too_many_arguments)]
    pub fn run_stage_spawn(
        &self,
        caps: Caps,
        vm: &mut VmState,
        units: &[WorldUnit],
        max_level: &BTreeMap<i32, i32>,
        index: usize,
        oi: &mut i32,
        now: f64,
        rng: &mut dyn FnMut() -> f64,
    ) -> Dispatch {
        let unit_types = self.unit_types();
        vm.now = vm.now.max(now);
        let mut out = Dispatch::default();
        let Some(spawn) = crate::story::STAGES.get(index).and_then(|s| self.prog.func(s.spawn_fn)) else {
            out.error = Some(format!("no spawn function for stage {index}"));
            return out;
        };
        vm.begin();
        Self::present(vm, units);
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types: &unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: Some(index), order_names: &self.order_names, berserks: &self.berserks, auras: &self.auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades };
        vm.set_global(&self.prog, "OI", Value::Int(*oi));
        vm.ops = 0;
        let r = Exec { prog: &self.prog }.call(&mut host, vm, spawn, Vec::new());
        let r = match r {
            Ok(_) => host.collect_auras(vm),
            Err(e) => Err(e),
        };
        match r {
            Ok(_) => {
                *oi = vm.global(&self.prog, "OI").map(|v| v.int()).unwrap_or(*oi);
                vm.commit();
                out.effects = host.effects;
                out.dropped_army_hits = host.dropped_army_hits;
                out.fired = 1;
            }
            Err(VmError::Unsupported(native)) => {
                vm.rollback();
                out.unsupported = Some(native);
            }
            Err(e) => {
                vm.rollback();
                out.error = Some(e.to_string());
            }
        }
        out
    }

    /// Fire one unit event for the VM unit `unit` (`EVENT_UNIT_DAMAGED`,
    /// `EVENT_UNIT_ISSUED_ORDER`, ...) exactly as the engine's trigger dispatch does: every trigger
    /// registered on that unit for that event (`TriggerRegisterUnitEvent`, common.j :15715)
    /// evaluates its conditions, then runs its actions, with `ctx` carrying the event data
    /// (`GetEventDamage`, `GetEventDamageSource`, `GetIssuedOrderId`, ...). Journaled like
    /// [`Self::on_attack`]: a path that reaches an unmodelled native is rolled back whole.
    ///
    /// FOUNDATION checkpoint 22 added this and did not call it from the episode; checkpoint 24 does,
    /// for the stage. No path of the map registered a unit event on a body the port simulated until
    /// the script's own spawn functions ran: the stage and creep bodies get theirs from `Z7F`
    /// :34047-:34062, `A1F` :4166-:4175 and the `nyF` instance helper :7845-:7852. Checkpoint 24
    /// runs the stage spawn functions ([`Self::run_stage_spawn`]), so a stage hit now fires the
    /// trigger the map registered on that exact handle and nothing the port invented. The creep
    /// bodies (`A1F`/`C2F`'s lane half) are still not created by the script, so their registrations
    /// do not exist yet.
    #[allow(clippy::too_many_arguments)]
    pub fn on_unit_event(
        &self,
        caps: Caps,
        vm: &mut VmState,
        units: &[WorldUnit],
        max_level: &BTreeMap<i32, i32>,
        unit: u32,
        event: i32,
        ctx: EventCtx,
        oi: &mut i32,
        now: f64,
        rng: &mut dyn FnMut() -> f64,
    ) -> Dispatch {
        let unit_types = self.unit_types();
        vm.now = vm.now.max(now);
        vm.begin();
        Self::present(vm, units);
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types: &unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: None, order_names: &self.order_names, berserks: &self.berserks, auras: &self.auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades };
        vm.set_global(&self.prog, "OI", Value::Int(*oi));
        vm.ops = 0;
        let r = Exec { prog: &self.prog }.fire_unit_event(&mut host, vm, unit, event, ctx);
        let r = match r {
            Ok(fired) => host.collect_auras(vm).map(|_| fired),
            Err(e) => Err(e),
        };
        let mut out = Dispatch::default();
        match r {
            Ok(fired) => {
                *oi = vm.global(&self.prog, "OI").map(|v| v.int()).unwrap_or(*oi);
                vm.commit();
                out.fired = fired;
                out.effects = host.effects;
                out.dropped_army_hits = host.dropped_army_hits;
            }
            Err(VmError::Unsupported(n)) => {
                vm.rollback();
                out.unsupported = Some(n);
            }
            Err(e) => {
                vm.rollback();
                out.error = Some(e.to_string());
            }
        }
        out
    }

    /// Whether the episode dispatches `unit`'s handler (statically complete or in
    /// [`SAMPLED_CLEAN`]).
    pub fn enabled(&self, unit: &str) -> bool {
        self.handlers.get(unit).is_some_and(|h| h.ported()) || SAMPLED_CLEAN.contains(&unit)
    }

    /// Whether any timer or delayed damage is pending in `vm`.
    pub fn pending(vm: &VmState) -> bool {
        !vm.armed.is_empty() || !vm.delayed.is_empty()
    }

    /// Run every timer callback and delayed `UnitDamagePoint` due at or before `until`, in expiry
    /// order (ties in start order), each journaled on its own. A callback that reaches an
    /// unmodelled native is rolled back and its timer stopped (recorded, never silent).
    pub fn run_timers(&self, vm: &mut VmState, units: &[WorldUnit], until: f64, max_level: &BTreeMap<i32, i32>, oi: &mut i32, rng: &mut dyn FnMut() -> f64) -> Dispatch {
        self.run_timers_with(self.caps, vm, units, until, max_level, oi, rng)
    }

    /// [`Self::run_timers`] under an explicit [`Caps`] (see [`Self::on_attack_with`]).
    #[allow(clippy::too_many_arguments)]
    pub fn run_timers_with(&self, caps: Caps, vm: &mut VmState, units: &[WorldUnit], until: f64, max_level: &BTreeMap<i32, i32>, oi: &mut i32, rng: &mut dyn FnMut() -> f64) -> Dispatch {
        let unit_types = self.unit_types();
        let mut out = Dispatch::default();
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types: &unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: None, order_names: &self.order_names, berserks: &self.berserks, auras: &self.auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades };
        let mut presented = false;
        for _ in 0..100_000 {
            let timer = vm.next_due(until);
            let delayed = vm
                .delayed
                .iter()
                .enumerate()
                .filter(|(_, d)| d.0 <= until + 1e-9)
                .min_by(|a, b| a.1 .0.total_cmp(&b.1 .0).then(a.1 .1.cmp(&b.1 .1)))
                .map(|(i, d)| (i, d.0, d.1));
            let use_delayed = match (timer, delayed) {
                (None, None) => break,
                (Some(_), None) => false,
                (None, Some(_)) => true,
                (Some((td, ts, _)), Some((_, dd, ds))) => (dd, ds) < (td, ts),
            };
            vm.begin();
            if !presented {
                Self::present(vm, units);
                presented = true;
            }
            vm.set_global(&self.prog, "OI", Value::Int(*oi));
            vm.ops = 0;
            let mark = host.effects.len();
            let mut ex = Exec { prog: &self.prog };
            let (r, stop): (Result<(), VmError>, Option<u32>) = if use_delayed {
                let (i, due, _) = delayed.expect("delayed");
                let (_, _, args) = vm.delayed.remove(i);
                vm.now = vm.now.max(due);
                (host.native(&mut ex, vm, "UnitDamagePoint", &args).map(|_| ()), None)
            } else {
                let t = timer.map(|x| x.2);
                (ex.fire_next_timer(&mut host, vm, until).map(|_| ()), t)
            };
            let r = match r {
                Ok(()) => host.collect_auras(vm),
                Err(e) => Err(e),
            };
            match r {
                Ok(()) => {
                    *oi = vm.global(&self.prog, "OI").map(|v| v.int()).unwrap_or(*oi);
                    vm.commit();
                    out.fired += 1;
                }
                Err(e) => {
                    vm.rollback();
                    presented = false;
                    host.effects.truncate(mark);
                    match e {
                        VmError::Unsupported(n) => out.rolled_back.push(n),
                        e => out.error = Some(e.to_string()),
                    }
                    // Stop what failed so it does not fire again every tick.
                    if let Some(t) = stop {
                        vm.armed.remove(&t);
                        if let Some(HandleObj::Timer(tm)) = vm.handles.get_mut(t as usize) {
                            tm.due = None;
                        }
                    } else if let Some((i, _, _)) = delayed {
                        if i < vm.delayed.len() {
                            vm.delayed.remove(i);
                        }
                    }
                }
            }
        }
        vm.now = vm.now.max(until);
        out.effects = host.effects;
        out.dropped_army_hits = host.dropped_army_hits;
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::episode::MapData;
    use crate::rng::SharedOi;

    fn layer_for_tests() -> &'static SpellLayer {
        MapData::global().expect("map").spell_layer().expect("spell layer")
    }

    /// FOUNDATION checkpoint 18: `GetSoundFileDuration` is answered with 0 because its value
    /// cannot reach the simulation: the script calls it once (`DGo` :4183), its local feeds only
    /// `SetSoundDuration`, and no site reads a sound duration back.
    #[test]
    fn the_sound_duration_feeds_only_the_sound() {
        let script = &MapData::global().expect("map").script;
        assert_eq!(script.matches("GetSoundFileDuration(").count(), 1);
        assert_eq!(script.matches("GetSoundDuration(").count(), 0);
        let call = script.find("local integer wGo=GetSoundFileDuration(YGo)").expect("DGo");
        let body = &script[call..call + script[call..].find("endfunction").expect("end")];
        let uses: Vec<&str> = body.lines().skip(1).filter(|l| l.contains("wGo")).map(str::trim).collect();
        assert_eq!(uses, ["call SetSoundDuration(fC,wGo)", "call SetSoundDuration(fC,wGo)"]);
    }

    /// FOUNDATION checkpoint 18: `StringHash` matches the engine values measured in Hive thread
    /// 331097 ("StringHash ASM dump"): case- and slash-insensitive, 0 for the empty string.
    #[test]
    fn string_hash_matches_the_measured_engine_values() {
        use crate::jass_vm::string_hash;
        assert_eq!(string_hash("case"), Some(1_865_766_789));
        assert_eq!(string_hash("CASE"), Some(1_865_766_789));
        assert_eq!(string_hash("path/to"), Some(-1_197_512_958));
        assert_eq!(string_hash("path\\to"), Some(-1_197_512_958));
        assert_eq!(string_hash("\""), Some(633_424_007));
        assert_eq!(string_hash(""), Some(0));
        assert_eq!(string_hash("\u{44f}"), None, "multi-byte hashing changed in 1.30/1.31");
    }

    /// FOUNDATION checkpoint 18: `config`'s start locations reach the world host: `Player(0)` is
    /// assigned location 0 at (-3776, 4480) (`:84095`, `:84104`).
    #[test]
    fn config_start_locations_are_recorded() {
        let layer = layer_for_tests();
        assert_eq!(layer.init.player_starts.get(&0), Some(&0));
        assert_eq!(layer.init.player_starts.get(&5), Some(&5));
        assert_eq!(layer.init.start_locs.get(&0), Some(&(-3776.0, 4480.0)));
        assert_eq!(layer.init.start_locs.get(&8), Some(&(-3456.0, -9728.0)));
    }

    /// `main` runs to completion and leaves the map's dispatch exactly as the script builds it:
    /// one `OcF` trigger per army unit type in hashtable `b`, and `ILt`'s single
    /// `EVENT_PLAYER_UNIT_ATTACKED` trigger on `Player(5)` and `Player(6)` whose condition is `tLt`.
    #[test]
    fn main_builds_the_maps_on_attack_dispatch() {
        let layer = layer_for_tests();
        assert_eq!(layer.handlers.len(), 272);
        assert_eq!(layer.attack_triggers[0], layer.attack_triggers[1]);
        assert_eq!(layer.attack_triggers[0].len(), 1);
        let trig = layer.attack_triggers[0][0];
        let Some(HandleObj::Trigger(t)) = layer.init.handles.get(trig as usize) else { panic!("trigger") };
        let Some(HandleObj::BoolExpr(crate::jass_vm::BoolExpr::Func(f))) = t.conditions.first().and_then(|c| c.handle()).and_then(|h| layer.init.handles.get(h as usize)) else {
            panic!("condition")
        };
        let cond = &layer.prog.funcs[*f as usize];
        assert_eq!((cond.name.as_str(), cond.line), ("tLt", 70779));
        // `Z7F` :34048 creates the stage at `GetRectCenterX/Y(Oc)`.
        assert_eq!(layer.stage_xy, (-6768.0, -5072.0));
        let h013 = &layer.handlers["h013"];
        assert_eq!((h013.name.as_str(), h013.line), ("S2o", 27158));
    }

    /// The map's `Mto` (`:4111-:4119`), interpreted with single-precision reals, draws the same
    /// values as the port's `SharedOi::mto` on the `Mto(1,100)` band the handlers use.
    #[test]
    fn the_interpreted_mto_matches_the_shared_oi_stream() {
        struct NoWorld;
        impl Host for NoWorld {
            fn native(&mut self, _: &mut Exec, _: &mut VmState, name: &str, _: &[Value]) -> Result<Value, VmError> {
                Err(VmError::Unsupported(name.to_owned()))
            }
        }
        let layer = layer_for_tests();
        let mut vm = (*layer.init).clone();
        let mto = layer.prog.func("Mto").expect("Mto");
        let mut oi = SharedOi::new(4242);
        vm.set_global(&layer.prog, "OI", Value::Int(oi.state()));
        for _ in 0..10_000 {
            let got = Exec { prog: &layer.prog }.call(&mut NoWorld, &mut vm, mto, vec![Value::Int(1), Value::Int(100)]).expect("Mto");
            assert_eq!(got, Value::Int(oi.mto(1, 100)));
        }
        assert_eq!(vm.global(&layer.prog, "OI"), Some(Value::Int(oi.state())));
    }

    /// Inventory dump for notes/SPELL_LAYER_20261115.md: one line per handler with the reasons
    /// it is not yet ported. `cargo test -p or-ordr-core --lib spell_inventory -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn spell_inventory_report() {
        let layer = layer_for_tests();
        for h in layer.handlers.values() {
            println!("SPELLINV\t{}\t{}\t{}\t{}\t{}", h.unit, h.name, h.line, h.ported(), h.missing.join(";"));
        }
        // Dummy abilities and their w3a bases (diagnostic; absolute unpack path is this machine's).
        let dir = std::env::var("ORDLAB_UNPACK").unwrap_or_else(|_| r"C:\Users\123\OmO Projects\ord-lab\scratch\ab_frozen\waves\ordr-2331-rules\unpack".to_owned());
        if let Ok(bytes) = std::fs::read(std::path::Path::new(&dir).join("war3map.w3a")) {
            if let Ok(table) = crate::objects::parse_w3a(&bytes) {
                let map = MapData::global().expect("map");
                // Abilities handlers add (UnitAddAbility literals) with their w3a base, and the
                // order strings they issue, counted per handler closure.
                let mut adds: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
                let mut orders: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
                for h in layer.handlers.values() {
                    let (reach, _) = layer.prog.reachable(&layer.init, h.func);
                    for f in reach {
                        for s in &layer.prog.funcs[f as usize].body {
                            walk_calls(&layer.prog, s, &mut |name, args| {
                                if name == "UnitAddAbility" {
                                    if let Some(Expr::Lit(Value::Int(a))) = args.get(1) {
                                        let raw = rawcode(*a);
                                        let base = table.get(&raw).map(|e| e.original.clone()).unwrap_or_else(|| "?".into());
                                        adds.entry(format!("{raw}<{base}>")).or_default().insert(h.unit.clone());
                                    }
                                }
                                if name.starts_with("Issue") {
                                    if let Some(Expr::Lit(Value::Str(o))) = args.get(1) {
                                        orders.entry(o.to_string()).or_default().insert(h.unit.clone());
                                    }
                                }
                            });
                        }
                    }
                }
                for (k, v) in &adds {
                    println!("SPELLADD\t{k}\t{}", v.len());
                }
                for (k, v) in &orders {
                    println!("SPELLORDER\t{k}\t{}", v.len());
                }
                for u in std::env::var("ORDLAB_LIFEROWS").unwrap_or_default().split(',').filter(|u| !u.is_empty()) {
                    let t = |f: &str| map.text(u, f);
                    println!("LIFEROW\t{u}\t{:?}\tuhpm={}\tuhpr={}\tuhrt={}\tustr={}\tustp={}", map.parent(u), t("uhpm"), t("uhpr"), t("uhrt"), t("ustr"), t("ustp"));
                }
                for d in ["h0F5", "h0C5"] {
                    let t = |f: &str| map.text(d, f);
                    println!("SPELLCASTER\t{d}\tuaen={}\tua1b={}\tumvs={}\tucpt={}\tumvr={}\tutar={}\tuabi={}\tumpm={}\tumpi={}", t("uaen"), t("ua1b"), t("umvs"), t("ucpt"), t("umvr"), t("utar"), t("uabi"), t("umpm"), t("umpi"));
                }
                for (p, q) in [(4, 0), (0, 4), (4, 6), (4, 5), (0, 6), (5, 6)] {
                    println!("SPELLALLY\t{p}\t{q}\t{}", layer.init.is_ally(p, q));
                }
                let mut seen = BTreeSet::new();
                for func in &layer.prog.funcs {
                    for s in &func.body {
                        walk_calls(&layer.prog, s, &mut |name, args| {
                            if matches!(name, "CreateUnit" | "CreateUnitAtLoc") {
                                if let Some(Expr::Lit(Value::Int(t))) = args.get(1) {
                                    if !layer.inert_types.contains(t) && seen.insert(*t) {
                                        let raw = rawcode(*t);
                                        let abil: Vec<String> = map
                                            .text(&raw, "uabi")
                                            .split(',')
                                            .map(str::trim)
                                            .filter(|a| !a.is_empty() && *a != "Aloc" && *a != "Avul")
                                            .map(|a| format!("{a}<{}>", table.get(a).map(|e| e.original.as_str()).unwrap_or("?")))
                                            .collect();
                                        println!("SPELLDUMMY\t{raw}\t{:?}\t{}", map.parent(&raw), abil.join(","));
                                    }
                                }
                            }
                        });
                    }
                }
            }
        }
        for (n, c) in &layer.init_natives {
            if n.contains("Alliance") || n.contains("Force") || n.contains("Ally") || n.contains("Team") {
                println!("SPELLINIT\t{n}\t{c}");
            }
        }
        for (unit, native) in [("h071", "GetClickedButton"), ("h071", "CreateTimer"), ("h09K", "GetClickedButton"), ("h0BC", "GetClickedButton")] {
            let h = &layer.handlers[unit];
            println!("SPELLPATH\t{unit}\t{native}\t{:?}", layer.prog.reach_path(&layer.init, h.func, native));
        }
    }

    /// A small fixed world for sampling a handler: the attacker beside two lane bodies, the
    /// stage at `Oc`. Positions are lane-scale (the lane path is far from `Oc`).
    pub(super) fn sample_world(layer: &SpellLayer, attacker: &str, on_stage: bool) -> Vec<WorldUnit> {
        let map = MapData::global().expect("map");
        let lane_raw = map.round_unit(1).unwrap_or_default();
        let (sx, sy) = layer.stage_xy;
        let (ax, ay) = if on_stage { (sx - 100.0, sy) } else { (2000.0, 0.0) };
        let mut att_abil = BTreeMap::new();
        for a in map.text(attacker, "uabi").split(',').map(str::trim).filter(|a| !a.is_empty()) {
            att_abil.insert(type_id(a), 1);
        }
        let unit = |body: Body, key: u64, raw: &str, owner: i32, x: f32, y: f32, abilities: BTreeMap<i32, i32>, order: Option<i32>| WorldUnit {
            body,
            key,
            type_id: type_id(raw),
            owner,
            x,
            y,
            facing: 0.0,
            life: 5.0e6,
            max_life: 5.0e6,
            life_known: true,
            abilities,
            classes: map.spell_classes(raw),
            mana: Some((10.0, 200.0)),
            buffs: BTreeMap::new(),
            hero: None,
            user_data: 0,
            // FOUNDATION checkpoint 26: only the attacker of a dispatch claims an order
            // (`WorldUnit::order`); every other body in the sample refuses the read.
            order,
            move_speed: map.spell_move_speed(raw),
            acquire_range: map.spell_acquire_range(raw),
            prop_window: map.spell_prop_window(raw),
            prop_window_default: map.spell_prop_window_degrees(raw),
        };
        let lane_abil = BTreeMap::from([(type_id("A901"), 1), (type_id("A11S"), 21)]);
        let stage_abil = BTreeMap::from([(type_id("A904"), 1), (type_id("A04Q"), 21)]);
        let mut att = unit(Body::Army(1), body_key(Body::Army(1)), attacker, 0, ax, ay, att_abil, Some(0));
        att.mana = map.spell_mana(attacker).map(|(i, m, _)| (i as f32, m as f32));
        att.hero = map.hero_stats(attacker).map(|h| (h.level as i32, [h.attribute(0), h.attribute(1), h.attribute(2)]));
        match map.spell_life(attacker) {
            Some((max, _)) => (att.life, att.max_life) = (max as f32, max as f32),
            None => att.life_known = false,
        }
        let no_mana = |mut u: WorldUnit| {
            u.mana = None;
            u
        };
        vec![
            att,
            no_mana(unit(Body::Lane(0), lane_key(0, 1), &lane_raw, 6, 2100.0, 0.0, lane_abil.clone(), None)),
            no_mana(unit(Body::Lane(1), lane_key(1, 2), &lane_raw, 6, 2150.0, 50.0, lane_abil, None)),
            // The stage body never moves, so "no order" is the whole claim.
            no_mana(unit(Body::Stage, body_key(Body::Stage), crate::story::STAGES[0].unit, 5, sx, sy, stage_abil, Some(0))),
        ]
    }

    /// Sample one handler `n` times per target (lane, stage) with fresh `OI` seeds, running the
    /// timers it starts for 30 s of game time after each attack. Returns (clean attacks, rolled
    /// back natives with counts, runtime errors).
    /// FOUNDATION checkpoint 22: the sample is taken under the configuration the layer dispatches
    /// with (`SpellLayer::caps`), so `SAMPLED_CLEAN` describes what the episode actually runs.
    pub(super) fn sample_handler(layer: &SpellLayer, unit: &str, n: u32) -> (u32, BTreeMap<String, u32>, Vec<String>) {
        sample_handler_with(layer, layer.caps, unit, n)
    }

    /// [`sample_handler`] under an explicit [`Caps`] (FOUNDATION checkpoint 22).
    pub(super) fn sample_handler_with(layer: &SpellLayer, caps: Caps, unit: &str, n: u32) -> (u32, BTreeMap<String, u32>, Vec<String>) {
        sample_handler_window(layer, caps, unit, n, SAMPLE_WINDOW)
    }

    /// [`Self::sample_handler_with`] with an explicit timer window, so a report can re-check a
    /// handler at the length checkpoint 32 used.
    pub(super) fn sample_handler_window(layer: &SpellLayer, caps: Caps, unit: &str, n: u32, window: f64) -> (u32, BTreeMap<String, u32>, Vec<String>) {
        // FOUNDATION checkpoint 29: the clamp each row's `SetUnitAbilityLevel` uses comes from
        // `war3map.w3a` (`A04M` 76, `A04N` 11, `A04O` 11, `A04P` 41, `A04Q` 41, `A04R` 26, `A11S` 46) rather than a literal here, so the
        // sample and the episode clamp alike.
        let max_level = layer.body_ability_levels.clone();
        let mut clean = 0;
        let mut rolled = BTreeMap::new();
        let mut errors = Vec::new();
        let mut seed = 0x2545_f491u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        // Both targets, each with the army's mana at its initial value and at its maximum (the
        // episode regenerates mana between attacks, so a handler's full-mana branch must be seen).
        for (on_stage, full) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut units = sample_world(layer, unit, on_stage);
            if full {
                for u in units.iter_mut().filter(|u| matches!(u.body, Body::Army(_))) {
                    if let Some((_, max)) = u.mana {
                        u.mana = Some((max, max));
                    }
                }
            }
            let target = if on_stage { Body::Stage } else { Body::Lane(0) };
            let mut vm = (*layer.init).clone();
            for i in 0..n {
                let mut oi = 1 + (i as i32).wrapping_mul(7_919_123).rem_euclid(2_000_000_000);
                let now = f64::from(i) * 40.0;
                let d = layer.on_attack_with(caps, &mut vm, &units, target, &max_level, &mut oi, now, &mut rng);
                let mut ok = d.unsupported.is_none() && d.error.is_none();
                if let Some(u) = d.unsupported {
                    *rolled.entry(u).or_insert(0) += 1;
                }
                if let Some(e) = d.error {
                    errors.push(e);
                }
                let mut tt = now;
                // FOUNDATION checkpoint 33: the timer window is six seconds of game time, and it runs
                // only while the dispatch is still clean.
                //
                // The window was 30 s through checkpoint 32. That was affordable while a machine died
                // at its first unmodelled native; the null-location answer of this checkpoint lets
                // machines run to their own end, and a stage cadence of 0.02-0.05 s then costs up to
                // 1,500 callbacks per dispatch - 400 dispatches per handler, 272 handlers, two
                // columns, which put the sample over half an hour. Six seconds still spans every
                // stage the map's machines have (a 2 s channel plus its impact plus the aftermath),
                // and a dispatch that rolls back stops the pump at once, so the set a handler is
                // judged on is unchanged: a handler counted clean here is one whose whole readable
                // path completed in every sampled dispatch. What the shorter window can no longer see
                // is a rollback that would only be reached after six seconds, so the newly-clean
                // handlers were re-sampled at 30 s as well (see the checkpoint-33 note).
                while ok && tt < now + window && SpellLayer::pending(&vm) {
                    tt += 0.1;
                    let td = layer.run_timers_with(caps, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                    for u in td.rolled_back {
                        ok = false;
                        *rolled.entry(format!("timer:{u}")).or_insert(0) += 1;
                    }
                    if let Some(e) = td.error {
                        ok = false;
                        errors.push(format!("timer: {e}"));
                    }
                }
                if ok {
                    clean += 1;
                }
            }
        }
        (clean, rolled, errors)
    }

    /// Coverage report: `cargo test -p or-ordr-core --lib spell_coverage -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn spell_coverage_report() {
        let layer = layer_for_tests();
        for h in layer.handlers.values() {
            let (clean, rolled, errors) = sample_handler(layer, &h.unit, 100);
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            println!("SPELLCOV\t{}\t{}\t{}\t{}\t{}\t{}", h.unit, h.name, clean, rolled.join(";"), errors.len(), errors.first().cloned().unwrap_or_default());
        }
    }

    /// Batch 1 is the set of handlers whose every reachable world native is modelled.
    #[test]
    fn batch_one_ports_exactly_the_fully_modelled_handlers() {
        let layer = layer_for_tests();
        let ported: Vec<&str> = layer.handlers.values().filter(|h| h.ported()).map(|h| h.unit.as_str()).collect();
        for h in layer.handlers.values().filter(|h| h.ported()) {
            assert!(h.world.iter().all(|n| WORLD_NATIVES.contains(&n.as_str())), "{} {:?}", h.unit, h.world);
        }
        let why: Vec<(&str, &Vec<String>)> = layer.handlers.values().filter(|h| !h.ported()).map(|h| (h.unit.as_str(), &h.missing)).collect();
        let _ = why;
        // Checkpoint 16 (timers, alliances, GetRandomReal, group enumeration, unit state) widens
        // the static set from 20 to 28; checkpoint 17 (dummy orders, `h0F5`/`h0C5` inert) to 32.
        assert_eq!(
            ported,
            [
                "H09C", "h00W", "h013", "h01L", "h01S", "h01W", "h025", "h026", "h028", "h02H",
                "h02I", "h02K", "h02L", "h02R", "h034", "h03H", "h03I", "h03K", "h03U", "h045",
                "h04H", "h055", "h05H", "h05J", "h06N", "h073", "h07G", "h07N", "h086", "h08H", "h0A7",
                "h0BJ", "h0CA"
            ]
        );
        // `OYo` creates `e00K`, whose own `uabi` adds `A089`: an unmodelled dummy ability.
        assert!(!layer.handlers["h00P"].ported());
        assert!(!layer.handlers["h014"].ported(), "XMt adds A08O to an h0F5 dummy");
        assert!(layer.handlers["h02K"].ported(), "ybt's GetRandomReal is modelled");
    }

    /// FOUNDATION checkpoint 17: targets allowed per Hive thread 370653 (AND across categories,
    /// OR within one, defaults when a category is empty), read from the caster owner's side.
    #[test]
    fn targets_allowed_follow_the_categorised_flags() {
        let unit = |owner: i32, classes: &[&str]| WorldUnit {
            body: Body::Army(1),
            key: 1,
            type_id: 0,
            owner,
            x: 0.0,
            y: 0.0,
            facing: 0.0,
            life: 1.0,
            max_life: 1.0,
            life_known: true,
            abilities: BTreeMap::new(),
            classes: classes.iter().map(|c| (*c).to_owned()).collect(),
            mana: None,
            buffs: BTreeMap::new(),
            hero: None,
            user_data: 0,
            order: None,
            move_speed: None,
            acquire_range: None,
            prop_window: None,
            prop_window_default: None,
        };
        let words = |s: &str| s.split(',').map(str::to_owned).collect::<Vec<_>>();
        let a096 = words("air,invulnerable,organic,self,neutral,ground,friend,player");
        // An allied, invulnerable, organic ground unit passes; a vulnerable one does not
        // (`invulnerable` alone replaces the `vulnerable` default).
        assert_eq!(targets_allow(&a096, 4, &unit(0, &["targ:ground", "invulnerable"]), true, true), Ok(true));
        assert_eq!(targets_allow(&a096, 4, &unit(0, &["targ:ground"]), true, true), Ok(false));
        // An enemy fails the alliance category; a mechanical body fails `organic`.
        assert_eq!(targets_allow(&a096, 4, &unit(6, &["targ:ground", "invulnerable"]), false, true), Ok(false));
        assert_eq!(targets_allow(&a096, 4, &unit(0, &["targ:ground", "invulnerable", "mechanical"]), true, true), Ok(false));
        // Base `Awfb`: an enemy organic ground unit, alive; not a structure, not a dead one.
        let awfb = words("air,ground,organic,enemy,neutral");
        assert_eq!(targets_allow(&awfb, 4, &unit(6, &["targ:ground"]), false, true), Ok(true));
        assert_eq!(targets_allow(&awfb, 4, &unit(6, &["targ:structure"]), false, true), Ok(false));
        assert_eq!(targets_allow(&awfb, 4, &unit(6, &["targ:ground"]), false, false), Ok(false));
        // No targeted-as class, or an unknown word, is unmodelled.
        assert!(targets_allow(&awfb, 4, &unit(6, &[]), false, true).is_err());
        assert!(targets_allow(&words("ground,frobnicate"), 4, &unit(6, &["targ:ground"]), false, true).is_err());
    }

    /// FOUNDATION checkpoint 20, order ids: the encoding has to be injective, because that is the
    /// only property the script can observe.
    ///
    /// common.j gives `OrderId` an engine-table value (`OrderId("humanbuild") == 851995`), and the
    /// port has no such table. Every use in this map is an equality test against another
    /// `OrderId(...)` or against `GetIssuedOrderId()` (`:5233`), so two different order strings
    /// must never read the same id, and no name may fold to 0 and match every unmatched order.
    #[test]
    fn order_ids_never_merge_two_different_orders() {
        let strings = [
            "attack",
            "attackground",
            "slow",
            "stop",
            "smart",
            "move",
            "holdposition",
            "patrol",
            "bloodlust",
            "frostarmor",
            "firebolt",
            "dreadlordinferno",
        ];
        for (index, first) in strings.iter().enumerate() {
            assert_ne!(order_id(first), 0, "{first} must have an id");
            for second in &strings[index + 1..] {
                assert_ne!(
                    order_id(first),
                    order_id(*second),
                    "{first} and {second} read the same order id"
                );
            }
        }
        // The six generic orders come from the registered engine source, not from a hash.
        // `docs/engine-external-evidence.md` `engine-external:jassdoc-order-ids`.
        for (order, id) in [
            ("stop", 851_972),
            ("holdposition", 851_993),
            ("move", 851_986),
            ("smart", 851_971),
            ("patrol", 851_990),
            ("attack", 851_983),
        ] {
            assert_eq!(order_id(order), id, "{order} must keep the engine's id");
        }
        // `UnitId` keeps the rawcode encoding (`UnitId2String(FourCC("hfoo"))` in common.j), so
        // a four-byte name is its rawcode and anything shorter has no unit id at all.
        assert_eq!(unit_id("hfoo"), type_id("hfoo"));
        assert_eq!(unit_id("slow"), type_id("slow"), "`slow` is four bytes");
        assert_eq!(unit_id("use"), 0, "three bytes is shorter than a rawcode");
        // Blizzard.j `String2OrderIdBJ` only reaches the unit-id step when the order id is 0.
        assert_eq!(string2_order_id("slow"), order_id("slow"));
        assert_eq!(string2_order_id("hfoo"), order_id("hfoo"));
    }

    /// `main` is the map's initialisation, and common.j marks `OrderId` there: "Do not use this in a
    /// global initialisation (map init) as it returns 0 there".
    #[test]
    fn the_order_natives_answer_zero_during_map_init() {
        let mut host = InitHost { natives: BTreeMap::new() };
        let prog = Program::parse(&[("test", "globals\n    integer i\nendglobals\n")]).expect("program");
        let mut vm = VmState::new(&prog);
        let mut ex = Exec { prog: &prog };
        let who = Value::Str(Arc::from("attack"));
        for native in ["OrderId", "String2OrderIdBJ"] {
            let value = host
                .native(&mut ex, &mut vm, native, &[who.clone()])
                .expect("permissive host");
            assert_eq!(value, Value::Int(0), "{native} at init");
        }
        let text = host
            .native(&mut ex, &mut vm, "OrderId2String", &[Value::Int(851_983)])
            .expect("permissive host");
        assert_eq!(text, Value::Str(Arc::from("")), "OrderId2String at init");
    }

    /// FOUNDATION checkpoint 17: the castable dummy abilities read from `war3map.w3a`, with the
    /// CASC base filling what the map leaves alone (`A04K` keeps the base `Dur` 2).
    #[test]
    fn dummy_cast_specs_come_from_the_map_data() {
        let layer = layer_for_tests();
        let a0f1 = &layer.casts[&type_id("A0F1")];
        assert_eq!((a0f1.kind, a0f1.order.as_str()), (CastKind::Bloodlust, "bloodlust"));
        let l = &a0f1.levels[0];
        assert_eq!((l.data_a, l.data_b, l.dur, l.cost, l.range, l.buff), (4.0, 0.0, 3.0, 0.0, 9999.0, type_id("B02H")));
        let a04k = &layer.casts[&type_id("A04K")];
        assert_eq!((a04k.kind, a04k.missile_speed), (CastKind::Firebolt, Some(99999.0)));
        assert_eq!((a04k.levels[0].data_a, a04k.levels[0].dur, a04k.levels[0].hero_dur), (0.0, 2.0, 1.0));
        assert_eq!(a04k.levels[0].targets, ["air", "ground", "organic", "enemy", "neutral"]);
        let a148 = &layer.casts[&type_id("A148")];
        assert_eq!((a148.kind, a148.levels.len(), a148.levels[0].data_a, a148.levels[0].data_b), (CastKind::FrostArmor, 1, 3.5, 0.0));
        // `A069` is `ANst` and `A0GF` `AOae`: not castable bases.
        assert!(!layer.casts.contains_key(&type_id("A069")) && !layer.casts.contains_key(&type_id("A0GF")));
    }

    /// The undo journal restores every write of a rolled-back dispatch: handles, hashtable
    /// entries and the free list.
    #[test]
    fn a_rolled_back_journal_leaves_the_interpreter_untouched() {
        let layer = layer_for_tests();
        let mut vm = (*layer.init).clone();
        let (handles, tables, free) = (vm.handles.len(), vm.tables.len(), vm.free.clone());
        let key = (1u32 | crate::jass_vm::TABLE_STORE_HANDLE, 7, 9);
        vm.begin();
        let h = vm.alloc(HandleObj::Location(1.0, 2.0));
        vm.table_insert(key, Value::Handle(h));
        vm.release(h);
        vm.rollback();
        assert_eq!((vm.handles.len(), vm.tables.len(), vm.free.clone()), (handles, tables, free));
        assert!(!vm.tables.contains_key(&key));
    }

    /// A hashtable keeps integer, real, boolean, string and handle values apart; every handle
    /// type shares one store.
    #[test]
    fn hashtable_stores_are_separate_per_value_kind() {
        use crate::jass_vm::table_store;
        let stores: Vec<u32> = ["SaveInteger", "LoadReal", "HaveSavedBoolean", "SaveStr", "HaveSavedString", "LoadUnitHandle", "SaveBooleanExprHandle", "RemoveSavedHandle"]
            .iter()
            .map(|n| table_store(n) >> 28)
            .collect();
        assert_eq!(stores, [0, 1, 2, 3, 3, 4, 4, 4]);
    }

    /// `main`'s `SetPlayerAlliance` calls leave the army (`Player(0)`) an enemy of the lane
    /// (`Player(6)`) and the stage (`Player(5)`), which `IsUnitEnemy` filters read.
    #[test]
    fn main_leaves_the_army_an_enemy_of_the_lane_and_the_stage() {
        let layer = layer_for_tests();
        assert!(layer.init.is_ally(0, 0));
        assert!(!layer.init.is_ally(0, 5) && !layer.init.is_ally(0, 6));
        // `config` teams (`:84135`-) then `koo` at 0.02 s: the dummy owner `Player(4)` treats the
        // user as an ally and the lane/stage owners as enemies; 5 and 6 stay allied.
        assert!(layer.init.is_ally(4, 0));
        assert!(!layer.init.is_ally(4, 5) && !layer.init.is_ally(4, 6) && !layer.init.is_ally(6, 4));
        assert!(layer.init.is_ally(5, 6) && layer.init.is_ally(6, 5));
    }

    /// Army life and mana pools: non-hero types only (an upper-case rawcode is a hero to the
    /// engine); `h02U` counts attacks in its life (40 max, 0.5/s `always` regeneration).
    #[test]
    fn army_life_and_mana_pools_follow_the_unit_data() {
        let map = MapData::global().expect("map");
        assert_eq!(map.spell_life("h02U"), Some((40.0, 0.5)));
        // FOUNDATION checkpoint 18: heroes too (this map's StrHitPointBonus/StrRegenBonus/IntManaBonus are 0):
        // H08E own uhpm 40 / uhpr 0.5 (uhrt from parent hrif: always); H09B own umpm 140, umpi/umpr from hrif (0).
        assert_eq!(map.spell_life("H08E"), Some((40.0, 0.5)));
        assert_eq!(map.spell_mana("H09B"), Some((0.0, 140.0, 0.0)));
        assert_eq!(map.spell_mana("H05N"), Some((0.0, 135.0, 0.0)), "Hvwd parent, own umpi/umpm/umpr");
        assert_eq!(map.spell_life("H05N"), Some((100.0, 0.25)), "Hvwd base life");
    }

    /// Checkpoint 16 dynamic gating: every handler dispatches, and a path that reaches an
    /// unmodelled native is rolled back. Sampled over 100 attacks on a lane row and 100 on the
    /// stage, each with the army's mana at its initial value and at its maximum (timers run 30 s\r
    /// after each), exactly these handlers never roll back, and no handler
    /// raises a runtime fault.
    #[test]
    fn sampled_dispatch_is_clean_for_exactly_these_handlers() {
        let layer = layer_for_tests();
        let mut clean = Vec::new();
        for h in layer.handlers.values() {
            let (ok, _, errors) = sample_handler(layer, &h.unit, 100);
            assert!(errors.is_empty(), "{} {:?}", h.unit, errors.first());
            if ok == 400 {
                clean.push(h.unit.as_str());
            }
        }
        assert_eq!(clean, SAMPLED_CLEAN);
        for h in layer.handlers.values().filter(|h| h.ported()) {
            assert!(layer.enabled(&h.unit), "{}", h.unit);
        }
    }

    /// A [`WorldHost`] over a fixed world, for the checkpoint-22 unit tests. The caller keeps
    /// `unit_types` and `max_level` alive so the borrows can be made.
    fn world_host<'a>(
        layer: &'a SpellLayer,
        units: &'a [WorldUnit],
        unit_types: &'a BTreeMap<i32, &'static str>,
        max_level: &'a BTreeMap<i32, i32>,
        rng: &'a mut dyn FnMut() -> f64,
        caps: Caps,
    ) -> WorldHost<'a> {
        WorldHost {
            units,
            max_level,
            effects: Vec::new(),
            dropped_army_hits: 0,
            unit_types,
            inert: &layer.inert_types,
            rng,
            mana_set: BTreeMap::new(),
            life_set: BTreeMap::new(),
            casts: &layer.casts,
            kits: &layer.dummy_kits,
            morphs: &layer.morphs,
            forms: &layer.forms,
            buff_set: BTreeMap::new(),
            prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(),
            caps,
            stage_index: None,
            order_names: &layer.order_names,
            berserks: &layer.berserks,
            auras: &layer.auras,
            collisions: &layer.collisions,
            speeds: &layer.speeds,
            order_only_kits: &layer.order_only_kits,
            noop_kits: &layer.noop_kits,
            order_only_rows: &layer.order_only_rows,
            upgrades: &layer.upgrades,
        }
    }

    /// FOUNDATION checkpoint 22: `SAMPLED_CLEAN` is measured under the configuration the layer
    /// dispatches with, the extended static set only adds natives, and the pinned configuration still
    /// exists as the default (so a revert is one line).
    #[test]
    fn the_layer_dispatches_under_the_caps_the_sample_uses() {
        let layer = layer_for_tests();
        assert_eq!(layer.caps, LAYER_CAPS, "the episode dispatches under LAYER_CAPS");
        assert_eq!(Caps::default(), Caps::PINNED, "the pinned configuration is the conservative default");
        assert_eq!(LAYER_CAPS, Caps::CP37);
        let ext = world_natives_cp24();
        let mut unique = ext.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ext.len(), "world_natives_cp24 repeats a name");
        for name in WORLD_NATIVES.iter().chain(CP22_NATIVES.iter()).chain(CP23_NATIVES.iter()).chain(CP24_NATIVES.iter()) {
            assert!(ext.contains(name), "{name} is missing from the extended set");
        }
        for name in world_natives_cp23() {
            assert!(ext.contains(&name), "{name} is missing from the checkpoint-24 set");
        }
        // FOUNDATION checkpoint 25: the same for the order-id set, one link further out.
        let cp25 = world_natives_cp25();
        let mut cp25_unique = cp25.clone();
        cp25_unique.sort_unstable();
        cp25_unique.dedup();
        assert_eq!(cp25_unique.len(), cp25.len(), "world_natives_cp25 repeats a name");
        for name in world_natives_cp24() {
            assert!(cp25.contains(&name), "{name} is missing from the checkpoint-25 set");
        }
        for name in CP25_NATIVES {
            assert!(cp25.contains(name), "{name} is missing from the checkpoint-25 set");
        }
        // FOUNDATION checkpoint 26: the acquisition-range name, one link further out still.
        let cp26 = world_natives_cp26();
        let mut cp26_unique = cp26.clone();
        cp26_unique.sort_unstable();
        cp26_unique.dedup();
        assert_eq!(cp26_unique.len(), cp26.len(), "world_natives_cp26 repeats a name");
        for name in world_natives_cp25() {
            assert!(cp26.contains(&name), "{name} is missing from the checkpoint-26 set");
        }
        for name in CP26_NATIVES {
            assert!(cp26.contains(name), "{name} is missing from the checkpoint-26 set");
        }
        for h in layer.handlers.values() {
            assert!(!h.ported() || h.ported_cp22(), "{} {:?}", h.unit, h.missing_cp22);
            assert!(!h.ported_cp22() || h.ported_cp23(), "{} {:?}", h.unit, h.missing_cp23);
            assert!(!h.ported_cp23() || h.ported_cp24(), "{} {:?}", h.unit, h.missing_cp24);
            assert!(!h.ported_cp24() || h.ported_cp25(), "{} {:?}", h.unit, h.missing_cp25);
            assert!(!h.ported_cp25() || h.ported_cp26(), "{} {:?}", h.unit, h.missing_cp26);
        }
        // FOUNDATION checkpoint 27: no new native name (the metamorphosis cast rides
        // `IssueImmediateOrder` and `IssueImmediateOrderById`, both already listed), so the chain's
        // last link is the same name set as checkpoint 26.
        let cp27 = world_natives_cp27();
        assert_eq!(cp27, cp26, "checkpoint 27 adds no native name");
        for name in CP27_NATIVES {
            assert!(cp27.contains(name), "{name} is missing from the checkpoint-27 set");
        }
        // FOUNDATION checkpoint 28: the prop-window pair, one link further out.
        let cp28 = world_natives_cp28();
        let mut cp28_unique = cp28.clone();
        cp28_unique.sort_unstable();
        cp28_unique.dedup();
        assert_eq!(cp28_unique.len(), cp28.len(), "world_natives_cp28 repeats a name");
        for name in world_natives_cp27() {
            assert!(cp28.contains(&name), "{name} is missing from the checkpoint-28 set");
        }
        for name in CP28_NATIVES {
            assert!(cp28.contains(name), "{name} is missing from the checkpoint-28 set");
        }
        // FOUNDATION checkpoint 29: the default-value pair. Its other two answers (`A04P`/`A04R`/
        // `A11S` writes and a body's pause) add no name: `UnitAddAbility`/`SetUnitAbilityLevel` are in
        // `WORLD_NATIVES` and `PauseUnit`/`BlzPauseUnitEx` in `CP23_NATIVES`.
        let cp29 = world_natives_cp29();
        let mut cp29_unique = cp29.clone();
        cp29_unique.sort_unstable();
        cp29_unique.dedup();
        assert_eq!(cp29_unique.len(), cp29.len(), "world_natives_cp29 repeats a name");
        for name in world_natives_cp28() {
            assert!(cp29.contains(&name), "{name} is missing from the checkpoint-29 set");
        }
        for name in CP29_NATIVES {
            assert!(cp29.contains(name), "{name} is missing from the checkpoint-29 set");
        }
        // FOUNDATION checkpoint 30: the two level natives, one link further out. Its `AUin` answer
        // adds no name (`IssuePointOrder`/`IssuePointOrderLoc` are already in `WORLD_NATIVES`).
        let cp30 = world_natives_cp30();
        let mut cp30_unique = cp30.clone();
        cp30_unique.sort_unstable();
        cp30_unique.dedup();
        assert_eq!(cp30_unique.len(), cp30.len(), "world_natives_cp30 repeats a name");
        for name in world_natives_cp29() {
            assert!(cp30.contains(&name), "{name} is missing from the checkpoint-30 set");
        }
        for name in CP30_NATIVES {
            assert!(cp30.contains(name), "{name} is missing from the checkpoint-30 set");
        }
        // FOUNDATION checkpoint 31 added no name; checkpoint 32 adds `IsUnitInRangeLoc`, and its
        // other two answers widen natives already listed.
        let cp32 = world_natives_cp32();
        let mut cp32_unique = cp32.clone();
        cp32_unique.sort_unstable();
        cp32_unique.dedup();
        assert_eq!(cp32_unique.len(), cp32.len(), "world_natives_cp32 repeats a name");
        for name in world_natives_cp30() {
            assert!(cp32.contains(&name), "{name} is missing from the checkpoint-32 set");
        }
        for name in CP32_NATIVES {
            assert!(cp32.contains(name), "{name} is missing from the checkpoint-32 set");
        }
        assert!(!WORLD_NATIVES.contains(&"IsUnitInRangeLoc"), "checkpoint 32 answers it behind its cap, not in the pinned set");
        // FOUNDATION checkpoint 33: the player-state pair, one link further out. Its other answer
        // (`UnitAddAbility` of an order-only row on a dummy) widens a native already listed.
        let cp33 = world_natives_cp33();
        let mut cp33_unique = cp33.clone();
        cp33_unique.sort_unstable();
        cp33_unique.dedup();
        assert_eq!(cp33_unique.len(), cp33.len(), "world_natives_cp33 repeats a name");
        for name in world_natives_cp32() {
            assert!(cp33.contains(&name), "{name} is missing from the checkpoint-33 set");
        }
        for name in CP33_NATIVES {
            assert!(cp33.contains(name), "{name} is missing from the checkpoint-33 set");
        }
        assert!(!WORLD_NATIVES.contains(&"GetPlayerState"), "checkpoint 33 answers it behind its cap");
        assert!(!WORLD_NATIVES.contains(&"SetPlayerState"), "checkpoint 33 answers it behind its cap");
        // FOUNDATION checkpoint 34: the item-charges pair and the dummy speed write, one link
        // further out. Its other two answers widen natives already listed (`GetUnitMoveSpeed`,
        // `CreateUnit*`).
        let cp34 = world_natives_cp34();
        let mut cp34_unique = cp34.clone();
        cp34_unique.sort_unstable();
        cp34_unique.dedup();
        assert_eq!(cp34_unique.len(), cp34.len(), "world_natives_cp34 repeats a name");
        for name in world_natives_cp33() {
            assert!(cp34.contains(&name), "{name} is missing from the checkpoint-34 set");
        }
        for name in CP34_NATIVES {
            assert!(cp34.contains(name), "{name} is missing from the checkpoint-34 set");
        }
        assert!(!WORLD_NATIVES.contains(&"GetItemCharges"), "checkpoint 34 answers it behind its cap");
        assert!(!WORLD_NATIVES.contains(&"SetItemCharges"), "checkpoint 34 answers it behind its cap");
        assert!(!WORLD_NATIVES.contains(&"SetUnitMoveSpeed"), "checkpoint 34 answers it behind its cap");
        // FOUNDATION checkpoint 35: the same for the tech pair and its write, one link further out.
        let cp35 = world_natives_cp35();
        let mut cp35_unique = cp35.clone();
        cp35_unique.sort_unstable();
        cp35_unique.dedup();
        assert_eq!(cp35_unique.len(), cp35.len(), "world_natives_cp35 repeats a name");
        for name in world_natives_cp34() {
            assert!(cp35.contains(&name), "{name} is missing from the checkpoint-35 set");
        }
        for name in CP35_NATIVES {
            assert!(cp35.contains(name), "{name} is missing from the checkpoint-35 set");
            assert!(!WORLD_NATIVES.contains(name), "checkpoint 35 answers it behind its cap");
        }
        let pinned: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported()).map(|h| h.unit.as_str()).collect();
        let extended: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported_cp22()).map(|h| h.unit.as_str()).collect();
        let widest: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported_cp23()).map(|h| h.unit.as_str()).collect();
        let latest: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported_cp24()).map(|h| h.unit.as_str()).collect();
        let order: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported_cp25()).map(|h| h.unit.as_str()).collect();
        assert!(pinned.is_subset(&extended) && extended.is_subset(&widest) && widest.is_subset(&latest));
        assert!(latest.is_subset(&order), "the order-id set is the widest of the chain");
        let widest: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported_cp26()).map(|h| h.unit.as_str()).collect();
        assert!(order.is_subset(&widest), "the checkpoint-26 set is the widest of the chain");
    }

    /// FOUNDATION checkpoint 22: under the pinned caps every checkpoint-22 answer stays shut, which
    /// is what keeps the 400-dispatch sample where it was measured. The two natives that predate
    /// checkpoint 22 (`SetUnitUserData`, `GetUnitCurrentOrder`) keep their pinned answers.
    #[test]
    fn the_checkpoint_22_natives_are_unanswered_under_the_pinned_caps() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::PINNED);
        let mut ex = Exec { prog: &layer.prog };
        for name in CP22_NATIVES {
            let answer = host.native(&mut ex, &mut vm, name, &[]);
            match answer {
                // `SetUnitUserData` predates checkpoint 22 with a dummy-only answer, and with no
                // unit argument it answers without touching one. Every other name stays unmodelled
                // under the pinned caps, `GetUnitCurrentOrder` included (it had no pinned answer at
                // all).
                Ok(_) if *name == "SetUnitUserData" => {}
                Ok(value) => panic!("{name} answered {value:?} under the pinned caps"),
                Err(VmError::Unsupported(reached)) => assert_eq!(reached, *name),
                Err(e) => panic!("{name} faulted under the pinned caps: {e}"),
            }
        }
    }

    /// FOUNDATION checkpoint 25: the order-id family answers under `Caps::CP25` and stays shut under
    /// the pinned caps, which is what keeps the 400-dispatch sample where checkpoint 24 measured it.
    /// The *values* are checkpoint 21's encoding (`order_ids_never_merge_two_different_orders`), so
    /// this pins the runtime arm: before this batch the natives were in [`WORLD_NATIVES`] with no arm
    /// and every dispatch that reached one rolled back.
    #[test]
    fn the_order_id_natives_answer_only_under_the_checkpoint_25_caps() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut ex = Exec { prog: &layer.prog };
        let text = |s: &str| Value::Str(Arc::from(s));
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP25);
        // `OrderId` (common.j :1749): the engine's table where `engine-external:jassdoc-order-ids`
        // registers the order, and the checkpoint-21 encoding everywhere else.
        assert_eq!(host.native(&mut ex, &mut vm, "OrderId", &[text("attack")]).expect("OrderId"), Value::Int(851_983));
        assert_eq!(host.native(&mut ex, &mut vm, "OrderId", &[text("bloodlust")]).expect("OrderId"), Value::Int(order_id("bloodlust")));
        assert_eq!(host.native(&mut ex, &mut vm, "UnitId", &[text("hfoo")]).expect("UnitId"), Value::Int(type_id("hfoo")));
        // `String2OrderIdBJ` (Blizzard.j :7636-7653) is the order id first; the checkpoint-21
        // encoding never answers 0, so the unit-id step stays the documented fallback rather than a
        // live one (`String2OrderIdBJ("hfoo")` is `OrderId("hfoo")` here, not `UnitId("hfoo")`).
        assert_eq!(host.native(&mut ex, &mut vm, "String2OrderIdBJ", &[text("stop")]).expect("String2OrderIdBJ"), Value::Int(851_972));
        assert_eq!(host.native(&mut ex, &mut vm, "String2OrderIdBJ", &[text("hfoo")]).expect("String2OrderIdBJ"), Value::Int(string2_order_id("hfoo")));
        // common.j :1772 / :1790: after the map is loaded both `*2String` natives are documented to
        // return null, and `OrderId2String` returns the empty string for an id with no text form.
        assert_eq!(host.native(&mut ex, &mut vm, "OrderId2String", &[Value::Int(851_983)]).expect("OrderId2String"), text(""));
        assert_eq!(host.native(&mut ex, &mut vm, "UnitId2String", &[Value::Int(type_id("hfoo"))]).expect("UnitId2String"), text(""));
        // The by-id forms decode an id the port itself handed out; `attack` is a registered engine
        // order with no point form the port models, so the call answers the way its string
        // counterpart does with no caster: false. (Since FOUNDATION checkpoint 30 the point form is
        // routed as its string counterpart - the map's `dreadlordinferno` casts are all
        // `IssuePointOrderById` - where checkpoints 25-29 refused it outright.)
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssuePointOrderById", &[Value::Null, Value::Int(851_983)]).expect("IssuePointOrderById"),
            Value::Bool(false)
        );
        // FOUNDATION checkpoint 27 routes the immediate form as its string counterpart (a world body
        // answers `metamorphosis` and `holdposition`), so with no caster it answers the way
        // `IssueImmediateOrder` does: no unit, no order, false.
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssueImmediateOrderById", &[Value::Null, Value::Int(851_983)]).expect("IssueImmediateOrderById"),
            Value::Bool(false)
        );
        // The script's own literals decode too, so an `OrderId("frostarmor")` the map passes to the
        // by-id form names the ability the port models (the sample's remaining by-id rollbacks are
        // exactly `frostarmor` and `bloodlust`).
        assert_eq!(layer.order_names.get(&order_id("frostarmor")).map(String::as_str), Some("frostarmor"));
        assert_eq!(layer.order_names.get(&order_id("bloodlust")).map(String::as_str), Some("bloodlust"));
        // The six engine orders come from the registered table, not from a literal.
        assert_eq!(layer.order_names.get(&851_983).map(String::as_str), Some("attack"));
        // An id the map never writes is not decoded, so the by-id form refuses it.
        assert!(layer.order_names.get(&12345).is_none());
        match host.native(&mut ex, &mut vm, "IssueTargetOrderById", &[Value::Null, Value::Int(12345)]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("IssueTargetOrderById of an unwritten id: {other:?}"),
        }
        // A registered id with a null caster answers the way the string form does (no unit, no cast).
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssueTargetOrderById", &[Value::Null, Value::Int(851_983)]).expect("by id"),
            Value::Bool(false)
        );
        let mut pinned = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::PINNED);
        for name in CP25_NATIVES {
            match pinned.native(&mut ex, &mut vm, name, &[]) {
                Err(VmError::Unsupported(reached)) => assert_eq!(reached, *name),
                other => panic!("{name} under the pinned caps: {other:?}"),
            }
        }
    }

    /// FOUNDATION checkpoint 26: a world body answers its current order and the script's
    /// `holdposition` is recorded, and both stay shut under the checkpoint-25 caps (which is what
    /// keeps the 400-dispatch sample where checkpoint 25 measured it).
    ///
    /// The value 0 for the attacker is not a placeholder: the port issues no attack order to a
    /// body, and the engine answers 0 for an attack made on acquisition
    /// (`engine-external:hive-getunitcurrentorder`, whose own test prints
    /// `GetUnitCurrentOrder(GetAttacker())` inside `EVENT_PLAYER_UNIT_ATTACKED`).
    #[test]
    fn a_body_answers_the_order_the_script_wrote_and_nothing_else() {
        let layer = layer_for_tests();
        let mut units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
        let mut ex = Exec { prog: &layer.prog };
        let hold = Value::Str(Arc::from("holdposition"));
        {
            let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP26);
            // The attacker holds no order the port could report, so it answers 0.
            assert_eq!(host.native(&mut ex, &mut vm, "GetUnitCurrentOrder", &[Value::Handle(army)]).expect("order"), Value::Int(0));
            // `fPt` (:5224) then issues `holdposition`; the order is recorded for the body.
            assert_eq!(
                host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), hold.clone()]).expect("holdposition"),
                Value::Bool(true)
            );
            assert_eq!(host.effects, [Effect::Order { target: Body::Army(1), key: body_key(Body::Army(1)), id: 851_993 }]);
            // A lane row walks under the lane model, so an order to it is not claimed.
            for (name, args) in [
                ("GetUnitCurrentOrder", vec![Value::Handle(lane)]),
                ("IssueImmediateOrder", vec![Value::Handle(lane), hold.clone()]),
            ] {
                match host.native(&mut ex, &mut vm, name, &args) {
                    Err(VmError::Unsupported(_)) => {}
                    other => panic!("{name} on a lane row: {other:?}"),
                }
            }
            // The stage never moves, so "no order" is the whole claim it makes.
            assert_eq!(host.native(&mut ex, &mut vm, "GetUnitCurrentOrder", &[Value::Handle(stage)]).expect("stage order"), Value::Int(0));
            // Every other order form on a body is still unmodelled: the reachable `attack` branch of
            // `fPt` would need a per-body chase the port does not have.
            match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[Value::Handle(army), Value::Str(Arc::from("attack")), Value::Handle(lane)]) {
                Err(VmError::Unsupported(_)) => {}
                other => panic!("attack order to a body: {other:?}"),
            }
        }
        // An army body the episode is walking under the player's own order answers nothing: the
        // engine would report that order's id, and the port does not hold it.
        units[0].order = None;
        {
            let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP26);
            match host.native(&mut ex, &mut vm, "GetUnitCurrentOrder", &[Value::Handle(army)]) {
                Err(VmError::Unsupported(_)) => {}
                other => panic!("order of a moved body: {other:?}"),
            }
        }
        // Under the checkpoint-25 caps a body's order stays unmodelled, which is what keeps the
        // pinned sample where it was measured.
        units[0].order = Some(0);
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP25);
        for (name, args) in [
            ("GetUnitCurrentOrder", vec![Value::Handle(army)]),
            ("IssueImmediateOrder", vec![Value::Handle(army), hold]),
        ] {
            match host.native(&mut ex, &mut vm, name, &args) {
                Err(VmError::Unsupported(_)) => {}
                other => panic!("{name} under the checkpoint-25 caps: {other:?}"),
            }
        }
    }

    /// FOUNDATION checkpoint 27: a world body answers `metamorphosis` with the `AEme` row its own
    /// abilities carry, and the cast is a **type swap** - the other form of that row's pair, for the
    /// row's `ahdu` seconds (4.0 on `A0ON`), with the row's mana cost paid.
    ///
    /// `H091` is the `Eme1` side of `A0ON@1` and `H0B6` the `Emeu` side (both carry the row, which is
    /// why the map's own table `Co` :85544-:85550 and `Zco` :13080-:13106 is a symmetric pair). A
    /// second cast from the form swaps back, and the VM's own unit carries the swap so a read later
    /// in the same dispatch - `xPF`'s `GetUnitTypeId(BcF)` at :76821, say - sees the form.
    #[test]
    fn a_body_swaps_to_the_other_form_of_its_metamorphosis_row() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "H091", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let key = body_key(Body::Army(1));
        let mut ex = Exec { prog: &layer.prog };
        let morph = Value::Str(Arc::from(MORPH_ORDER));
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP27);
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph.clone()]).expect("cast"),
            Value::Bool(true)
        );
        assert_eq!(
            host.effects,
            [Effect::Morph { target: Body::Army(1), key, from: type_id("H091"), to: type_id("H0B6"), until: Some(4.0) }]
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitTypeId", &[Value::Handle(army)]).expect("type"),
            Value::Int(type_id("H0B6"))
        );
        // The form's own `uabi` is what the unit carries now; `H0B6` still names the pair's row.
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitAbilityLevel", &[Value::Handle(army), Value::Int(type_id("A0ON"))]).expect("level"),
            Value::Int(1)
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph]).expect("cast back"),
            Value::Bool(true)
        );
        assert_eq!(
            host.effects[1],
            Effect::Morph { target: Body::Army(1), key, from: type_id("H0B6"), to: type_id("H091"), until: Some(4.0) },
            "a body back on the other side of the pair"
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitTypeId", &[Value::Handle(army)]).expect("type"),
            Value::Int(type_id("H091"))
        );
    }

    /// FOUNDATION checkpoint 27: the row's mana cost. `A15F` (the `g6o` `:52419` machine's row) costs
    /// 130 and its carrier `H0BL` has a 130 maximum, so the cast is the unit's whole pool: with less
    /// mana the order is refused (the engine's answer for an order a unit cannot perform, which is
    /// why the script's own mana counter gates the cast) and nothing is emitted; with enough it pays
    /// the cost through `SetUnitState`'s channel ([`Effect::Mana`]).
    #[test]
    fn a_metamorphosis_cast_pays_the_rows_mana_cost() {
        let layer = layer_for_tests();
        let mut units = sample_world(layer, "H0BL", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let key = body_key(Body::Army(1));
        let mut ex = Exec { prog: &layer.prog };
        let morph = Value::Str(Arc::from(MORPH_ORDER));
        // `H0BL` starts at 0 mana (`umpi` 0), so the order cannot be paid.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP27);
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph.clone()]).expect("short"),
            Value::Bool(false)
        );
        assert!(host.effects.is_empty(), "a refused order changes nothing");
        units[0].mana = Some((130.0, 130.0));
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP27);
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph]).expect("paid"),
            Value::Bool(true)
        );
        assert_eq!(
            host.effects,
            [
                Effect::Mana { target: Body::Army(1), value: 0.0 },
                Effect::Morph { target: Body::Army(1), key, from: type_id("H0BL"), to: type_id("H0BO"), until: Some(7.0) },
            ]
        );
    }

    /// FOUNDATION checkpoint 27: what the cast refuses to claim. A body without an `AEme` row cannot
    /// perform the order (the engine answers false for an ability it does not have), a body whose
    /// type is neither side of its row's pair is unmodelled rather than guessed, and under the
    /// checkpoint-26 caps the whole order stays unmodelled - which is what keeps the pinned sample
    /// where checkpoint 26 measured it.
    #[test]
    fn a_metamorphosis_cast_claims_nothing_it_cannot_read() {
        let layer = layer_for_tests();
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut ex = Exec { prog: &layer.prog };
        let morph = Value::Str(Arc::from(MORPH_ORDER));
        // `h013` carries no `AEme` row.
        let plain = sample_world(layer, "h013", false);
        let handles = SpellLayer::present(&mut vm, &plain);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        {
            let mut host = world_host(layer, &plain, &unit_types, &max_level, &mut rng, Caps::CP27);
            assert_eq!(
                host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph.clone()]).expect("no ability"),
                Value::Bool(false)
            );
            assert!(host.effects.is_empty());
        }
        // A body that carries the row but is neither of its two forms.
        let mut odd = sample_world(layer, "H091", false);
        odd[0].type_id = type_id("h013");
        let handles = SpellLayer::present(&mut vm, &odd);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        {
            let mut host = world_host(layer, &odd, &unit_types, &max_level, &mut rng, Caps::CP27);
            match host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph.clone()]) {
                Err(VmError::Unsupported(_)) => {}
                other => panic!("a type outside its pair: {other:?}"),
            }
        }
        // Under the checkpoint-26 caps the order is not answered at all.
        let units = sample_world(layer, "H091", false);
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP26);
        match host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("metamorphosis under the checkpoint-26 caps: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 28: the propulsion window the engine reports is the type's own
    /// `war3map.w3u` `uprw` (degrees) or, when the row leaves it alone, its `w3u` parent's
    /// `propWin` ([`crate::unit::BASE_PROP_WINDOW_ROWS`], `UnitData.slk`, which is 60° for 731 of
    /// its 836 rows and 61° for the 76 `u`-prefixed undead ones). Checkpoints 22 and 23 read the
    /// field `ucpt` as the window; `ucpt` is the unit's **cast point** (0.0-0.225 s here, beside
    /// `ucbs`, the cast backswing), and the window is `uprw`.
    #[test]
    fn the_prop_window_is_the_types_uprw_or_its_parents_propwin() {
        let map = MapData::global().expect("map");
        // `h013` overrides no window; its parent `hrif` is the 60° base row.
        assert!(map.field("h013", "uprw").is_none());
        assert_eq!(map.spell_prop_window("h013"), Some(60.0f32.to_radians()));
        // ... and what it does carry as `ucpt` is a cast point, not an angle: `UnitMetaData.slk`
        // (`theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/UnitMetaData.slk`) maps `uprw` to
        // `UnitData`'s `propWin` and `ucpt` to `UnitWeapons`, and its values here are 0.0-0.225 s.
        assert!(map.field("h013", "uprw").is_none() && map.field("h013", "ucpt").is_some());
        let ucpt = map.real_or("h013", "ucpt", -1.0);
        assert!((0.0..1.0).contains(&ucpt), "ucpt {ucpt} is an animation timing");
        // The map's own overrides are degrees: 65° for 89 types, 180° for 3, 1° for 1.
        assert_eq!(map.spell_prop_window("o032"), Some(65.0f32.to_radians()));
        // The undead base row is the one parent that is not 60°.
        assert_eq!(crate::unit::BASE_PROP_WINDOW_ROWS.len(), 16);
        assert_eq!(crate::unit::base_prop_window("ushd"), Some(61.0));
        // The stage body's type has no row of its own either: its parent `nfgo` decides.
        assert_eq!(map.spell_prop_window(crate::story::STAGES[0].unit), Some(60.0f32.to_radians()));
        assert_eq!(map.spell_prop_window("nope"), None, "a type that is not in the .w3u");
    }

    /// FOUNDATION checkpoint 28: `GetUnitPropWindow` answers the body's window in radians and
    /// `SetUnitPropWindow` lands on the body as [`Effect::PropWindow`], which the same dispatch then
    /// reads back. The map's own write is `SetUnitPropWindowBJ(u,64.)` - 64° as the native takes it -
    /// and its next guard is `GetUnitPropWindow(u)*bj_RADTODEG != 64.`, i.e. the type's own window
    /// (65° for the lane type, 60° for the stage's base row) on a body nothing has written.
    #[test]
    fn a_bodys_prop_window_is_read_and_the_scripts_write_lands_on_it() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
        let mut ex = Exec { prog: &layer.prog };
        let map = MapData::global().expect("map");
        // The lane row is the round-1 lane type (`mv[1]` = `o00I`), which carries its own `uprw`
        // 65°; the stage is `n000`, whose parent `nfgo` gives the 60° base row. Both are degrees in
        // the .w3u and radians at the native, so the read converts once.
        let lane_window = map.spell_prop_window(&map.round_unit(1).expect("lane type")).expect("lane window");
        assert_eq!(lane_window, 65.0f32.to_radians());
        {
            let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP28);
            assert_eq!(
                host.native(&mut ex, &mut vm, "GetUnitPropWindow", &[Value::Handle(lane)]).expect("window"),
                Value::Real(lane_window),
                "the lane row's own uprw"
            );
            assert_eq!(
                host.native(&mut ex, &mut vm, "GetUnitPropWindow", &[Value::Handle(stage)]).expect("window"),
                Value::Real(60.0f32.to_radians()),
                "the stage body stands in its parent's base row"
            );
            // `call SetUnitPropWindowBJ(pBt,64.)`: Blizzard.j :8380-:8390 clamps and converts.
            let busy = Value::Real(64f32.to_radians());
            host.native(&mut ex, &mut vm, "SetUnitPropWindow", &[Value::Handle(lane), busy.clone()]).expect("write");
            assert_eq!(host.effects, [Effect::PropWindow { target: Body::Lane(0), key: lane_key(0, 1), value: 64f32.to_radians() }]);
            assert_eq!(
                host.native(&mut ex, &mut vm, "GetUnitPropWindow", &[Value::Handle(lane)]).expect("re-read"),
                busy,
                "the write is the next read's answer, the value the map's guard tests against 64"
            );
            assert_eq!(
                host.native(&mut ex, &mut vm, "GetUnitPropWindow", &[Value::Handle(stage)]).expect("the other body"),
                Value::Real(60.0f32.to_radians()),
                "a write to one body says nothing about another"
            );
        }
        // Under the checkpoint-27 configuration the pair is not answered at all.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP27);
        match host.native(&mut ex, &mut vm, "GetUnitPropWindow", &[Value::Handle(lane)]) {
            Err(VmError::Unsupported(name)) => assert_eq!(name, "GetUnitPropWindow"),
            other => panic!("the prop window under the checkpoint-27 caps: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 29: the default-value pair answers the unit **type**'s own row -
    /// `GetUnitDefaultAcquireRange` the `uacq`/base weapon row `GetUnitAcquireRange` already
    /// resolves (the port models no `SetUnitAcquireRange`, so the two agree here), and
    /// `GetUnitDefaultPropWindow` that same `uprw`/`propWin` in **degrees**, the odd unit of the
    /// prop-window API. The map's two reads (`:36777`, `:74648`) turn the range into a spawn-row
    /// index, so the number matters.
    #[test]
    fn the_default_values_are_the_types_own_row() {
        let map = MapData::global().expect("map");
        // `h013` carries its own `uacq` 485 and inherits its 60° `propWin` from `hrif`; a type that
        // overrides neither reads the base row (`hrif` acquisition 600, `nfgo` 60°).
        assert_eq!(map.spell_acquire_range("h013"), Some(485.0));
        assert_eq!(map.spell_prop_window_degrees("h013"), Some(60.0));
        assert!(map.field("n000", "uacq").is_none());
        assert_eq!(map.spell_acquire_range("n000"), Some(650.0), "the stage's `nfgo` weapon row");
        // An own `uprw` override wins: `o032` carries 65°.
        assert_eq!(map.spell_prop_window_degrees("o032"), Some(65.0));

        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", true);
        let unit_types = layer.unit_types();
        let max_level = layer.body_ability_levels.clone();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
        let mut ex = Exec { prog: &layer.prog };
        let lane_range = units.iter().find(|u| u.body == Body::Lane(0)).and_then(|u| u.acquire_range).expect("lane range");
        let stage_window = units.iter().find(|u| u.body == Body::Stage).and_then(|u| u.prop_window_default).expect("stage window");
        assert_eq!(stage_window, 60.0, "the stage's `nfgo` parent row");
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP29);
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitDefaultAcquireRange", &[Value::Handle(lane)]).expect("range"),
            Value::Real(lane_range)
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitDefaultPropWindow", &[Value::Handle(stage)]).expect("window"),
            Value::Real(stage_window)
        );
        // Under the checkpoint-28 caps neither is answered.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP28);
        match host.native(&mut ex, &mut vm, "GetUnitDefaultAcquireRange", &[Value::Handle(lane)]) {
            Err(VmError::Unsupported(name)) => assert_eq!(name, "GetUnitDefaultAcquireRange"),
            other => panic!("the default range under the checkpoint-28 caps: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 29: the three level-carrying rows a handler writes on a world body
    /// (`A04P`, `A04R`, `A11S`). Each one's script role is its level, so the answer is the level
    /// itself: `UnitAddAbility` lands level 1 once, `SetUnitAbilityLevel` clamps to the row's `alev`
    /// and a read answers what was written. The clamp is the map's own (`war3map.w3a`: 41, 26, 46),
    /// not a number chosen here.
    #[test]
    fn a_body_ability_write_is_a_level_the_script_can_read_back() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = layer.body_ability_levels.clone();
        assert_eq!(max_level.get(&A04P), Some(&41), "A04P `alev`");
        assert_eq!(max_level.get(&A04R), Some(&26), "A04R `alev`");
        assert_eq!(max_level.get(&A11S), Some(&46), "A11S `alev`");
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        let key = body_key(Body::Army(1));
        let mut ex = Exec { prog: &layer.prog };
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP29);
        assert_eq!(
            host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(army), Value::Int(A04P)]).expect("add"),
            Value::Bool(true)
        );
        assert_eq!(host.effects, [Effect::Level { target: Body::Army(1), key, ability: A04P, level: 1 }]);
        assert_eq!(
            host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(army), Value::Int(A04P)]).expect("again"),
            Value::Bool(false),
            "the engine answers false for an ability the unit already has"
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(army), Value::Int(A04P), Value::Int(99)]).expect("level"),
            Value::Int(41),
            "a level write is clamped to the row's `alev`"
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitAbilityLevel", &[Value::Handle(army), Value::Int(A04P)]).expect("read"),
            Value::Int(41)
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(army), Value::Int(A04R), Value::Int(3)]).expect("absent"),
            Value::Int(0),
            "a body without the ability has no level to write"
        );
        // A lane row already carries `A11S` (the round stamp), so adding it answers false and the
        // level write lands on the level it has.
        assert_eq!(
            host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(lane), Value::Int(A11S)]).expect("lane add"),
            Value::Bool(false)
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(lane), Value::Int(A11S), Value::Int(30)]).expect("lane level"),
            Value::Int(30)
        );
        // Under the checkpoint-28 caps the three rows stay unmodelled, which is what keeps that
        // checkpoint's sample where it was measured.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP28);
        match host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(army), Value::Int(A04R)]) {
            Err(VmError::Unsupported(name)) => assert_eq!(name, "UnitAddAbility A04R on a world unit"),
            other => panic!("a checkpoint-29 write under the checkpoint-28 caps: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 29: a world body's `PauseUnit`/`BlzPauseUnitEx` is accepted and claims
    /// nothing. The map's GX phase machines pause the body a spell's animation machine owns and
    /// unpause it at phase 4; the port has no per-body activity gate for a pause to switch off (the
    /// lane damage is not per-attack - the residual checkpoint 28 recorded for the prop window), and
    /// no script site reads a body's pause state, so nothing is stored and a rolled-back dispatch
    /// cannot leave a body frozen. `IsUnitPaused` stays unmodelled and `ShowUnit` of a body stays
    /// refused: hiding one would take a simulated body out of the world.
    #[test]
    fn a_bodys_pause_is_accepted_and_claims_nothing() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", true);
        let unit_types = layer.unit_types();
        let max_level = layer.body_ability_levels.clone();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
        let mut ex = Exec { prog: &layer.prog };
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP29);
        assert_eq!(
            host.native(&mut ex, &mut vm, "PauseUnit", &[Value::Handle(army), Value::Bool(true)]).expect("pause"),
            Value::Null
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "BlzPauseUnitEx", &[Value::Handle(stage), Value::Bool(false)]).expect("unpause"),
            Value::Null
        );
        assert!(host.effects.is_empty(), "a pause changes no number the port holds");
        match host.native(&mut ex, &mut vm, "IsUnitPaused", &[Value::Handle(army)]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("a body's pause state read: {other:?}"),
        }
        match host.native(&mut ex, &mut vm, "ShowUnit", &[Value::Handle(army), Value::Bool(false)]) {
            Err(VmError::Unsupported(name)) => assert_eq!(name, "ShowUnit of a world unit"),
            other => panic!("ShowUnit on a body: {other:?}"),
        }
        // Under the checkpoint-28 caps a body's pause is still refused.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP28);
        match host.native(&mut ex, &mut vm, "PauseUnit", &[Value::Handle(army), Value::Bool(true)]) {
            Err(VmError::Unsupported(name)) => assert_eq!(name, "PauseUnit of a world unit"),
            other => panic!("a body's pause under the checkpoint-28 caps: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 28: `MathRound` answers an exact half rather than refusing it. The
    /// engine's own tie rule is still unevidenced (checkpoint 18 held the native back for exactly
    /// that reason), so the answer is safe only because of where this script's values can go: all
    /// six call sites compute `K*255*0.01`, clamp the result to 0..255 and pass it as the **alpha**
    /// of `SetUnitVertexColor`, a presentation write the port models as a no-op and nothing reads
    /// back. This test pins all six: a seventh site, or one whose value reaches a number, would make
    /// the answer a different claim.
    #[test]
    fn the_math_round_sites_feed_only_the_vertex_colour() {
        let script = &MapData::global().expect("map").script;
        let sites: Vec<usize> = script.match_indices("MathRound(").map(|(at, _)| at).collect();
        assert_eq!(sites.len(), 6, "the script's MathRound sites");
        for at in sites {
            let start = script[..at].rfind('\n').map_or(0, |i| i + 1);
            let end = script[at..].find('\n').map_or(script.len(), |i| at + i);
            let line = &script[start..end];
            // `set FYt=MathRound(tYt)` - the integer local the site writes.
            let local = line
                .starts_with("set ")
                .then(|| line["set ".len()..].split('=').next())
                .flatten()
                .unwrap_or_else(|| panic!("site shape: {line}"));
            let rest = &script[end..];
            let stop = rest.find("endfunction").unwrap_or(rest.len());
            let body = &rest[..stop];
            assert!(body.contains(format!("if {local}<0 then").as_str()), "{line}");
            assert!(body.contains(format!("elseif {local}>$ff then").as_str()), "{line}");
            let call = body.find("call SetUnitVertexColor(").unwrap_or_else(|| panic!("no vertex colour after {line}"));
            let call_line = &body[call..body[call..].find('\n').map_or(body.len(), |i| call + i)];
            assert!(call_line.ends_with(format!(",{local})").as_str()), "{call_line}");
        }
    }

    /// FOUNDATION checkpoint 25: JASS variable names are case-sensitive, so the map's `rv` (:640)
    /// and `Rv` (:641) are two globals and `set rv=rv+1` at the end of each spawn function cannot
    /// move the `A04Q` level. The parser has always resolved names this way; checkpoint 24 recorded
    /// the opposite, so this test pins the property the correction rests on.
    ///
    /// The reading is not merely legal, it is the only one the map admits: of its 4,032 global
    /// names, 1,327 collide when case is folded and 630 of those collisions are pairs of different
    /// types (`a` boolean / `A` hashtable, `p` boolean / `P` integer, `t` hashtable / `T` trigger),
    /// and one slot cannot hold both. The script's own logic agrees: `rv` is the stage counter the
    /// round-35 defeat check reads (:62255-:62291 `if rv<=9` ...), which could never hold if `rv`
    /// started at `Rv`'s 21.
    #[test]
    fn globals_that_differ_only_in_case_are_different_globals() {
        let layer = layer_for_tests();
        let script = &MapData::global().expect("map").script;
        assert!(script.contains("integer rv=0"), "the spawn counter declaration");
        assert!(script.contains("integer Rv=21"), "the A04Q level declaration");
        let index = |name: &str| *layer.prog.global_index.get(name).expect(name) as usize;
        let ty = |name: &str| layer.prog.globals[index(name)].ty;
        for (lower, upper) in [("a", "A"), ("p", "P"), ("t", "T"), ("rv", "Rv")] {
            assert_eq!(layer.prog.globals[index(lower)].name, lower);
            assert_eq!(layer.prog.globals[index(upper)].name, upper);
            assert_ne!(index(lower), index(upper), "{lower} and {upper} share one slot, which is a case-folding lookup");
        }
        // The three pairs the count above leans on, by declaration: one slot cannot hold both.
        assert_ne!(ty("a"), ty("A"), "boolean vs hashtable");
        assert_ne!(ty("p"), ty("P"), "boolean vs integer");
        assert_eq!(ty("rv"), ty("Rv"), "both counters are integers; the slot is what differs");
    }

    /// FOUNDATION checkpoint 22: a trigger registered on one unit (`TriggerRegisterUnitEvent`, the
    /// registration `ht` `:12327` and the stage/creep damage meters make) runs from that unit's
    /// event and from no other, with `GetEventDamage`, `GetEventDamageSource` and `GetTriggerUnit`
    /// carrying the event data. The action damages `GetEventDamageSource()` (the stage body) by
    /// `GetEventDamage()`, so the amount and the source are both visible in one effect.
    #[test]
    fn a_unit_event_runs_only_the_triggers_registered_on_that_unit() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let prog = Program::parse(&[(
            "t.j",
            "function ondamage takes nothing returns nothing\n\
             call UnitDamageTarget(GetTriggerUnit(),GetEventDamageSource(),GetEventDamage(),false,false,0,0,null)\n\
             endfunction\n",
        )])
        .expect("program");
        let undamaged = layer.init.global(&layer.prog, "EVENT_UNIT_DAMAGED").map(|v| v.int()).expect("EVENT_UNIT_DAMAGED");
        let mut vm = VmState::new(&prog);
        let handles = SpellLayer::present(&mut vm, &units);
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let action = prog.func("ondamage").expect("action");
        vm.alloc(HandleObj::Trigger(crate::jass_vm::TriggerObj {
            enabled: true,
            actions: vec![action],
            unit_events: vec![(lane, undamaged)],
            ..Default::default()
        }));
        // The registration is on the lane body only.
        assert_eq!(Exec::unit_triggers(&vm, lane, undamaged).len(), 1);
        assert!(Exec::unit_triggers(&vm, army, undamaged).is_empty());
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
        let ctx = EventCtx { trigger_unit: Some(lane), damage: 250.0, damage_source: Some(stage), ..Default::default() };
        let fired = Exec { prog: &prog }.fire_unit_event(&mut host, &mut vm, lane, undamaged, ctx).expect("dispatch");
        assert_eq!(fired, 1);
        assert_eq!(host.effects, [Effect::Damage { target: Body::Stage, amount: 250.0, attack: 0, damage: 0 }]);
        // The same event on another unit runs nothing.
        let other = EventCtx { trigger_unit: Some(army), damage: 250.0, damage_source: Some(stage), ..Default::default() };
        let fired = Exec { prog: &prog }.fire_unit_event(&mut host, &mut vm, army, undamaged, other).expect("dispatch");
        assert_eq!(fired, 0);
        assert_eq!(host.effects.len(), 1);
    }

    /// FOUNDATION checkpoint 22: an issued order event carries its order id, its target unit and its
    /// point (`GetIssuedOrderId` :15185, `GetOrderTargetUnit` :15296, `GetOrderPointX/Y` :15203), and
    /// `GetOrderedUnit` is the event's unit (common.j :15045). The action sums the three reads into
    /// the damage it deals, so one number pins all four.
    #[test]
    fn an_issued_order_event_carries_its_order_target_and_point() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let prog = Program::parse(&[(
            "t.j",
            "function onorder takes nothing returns nothing\n\
             call UnitDamageTarget(GetOrderedUnit(),GetOrderTargetUnit(),GetOrderPointX()+GetOrderPointY()+I2R(GetIssuedOrderId()),false,false,0,0,null)\n\
             endfunction\n",
        )])
        .expect("program");
        let issued = layer.init.global(&layer.prog, "EVENT_UNIT_ISSUED_ORDER").map(|v| v.int()).expect("EVENT_UNIT_ISSUED_ORDER");
        let mut vm = VmState::new(&prog);
        let handles = SpellLayer::present(&mut vm, &units);
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
        let action = prog.func("onorder").expect("action");
        vm.alloc(HandleObj::Trigger(crate::jass_vm::TriggerObj {
            enabled: true,
            actions: vec![action],
            unit_events: vec![(lane, issued)],
            ..Default::default()
        }));
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
        let ctx = EventCtx { trigger_unit: Some(lane), order: 4, order_target: Some(stage), order_point: Some((1.5, 2.5)), ..Default::default() };
        let fired = Exec { prog: &prog }.fire_unit_event(&mut host, &mut vm, lane, issued, ctx).expect("dispatch");
        assert_eq!(fired, 1);
        assert_eq!(host.effects, [Effect::Damage { target: Body::Stage, amount: 8.0, attack: 0, damage: 0 }]);
    }

    /// FOUNDATION checkpoint 22: a script dummy is the VM's own unit, so `SetUnitX`/`SetUnitY` move
    /// it and its `SetUnitUserData` slot is its own (common.j :16905/:16920, :19426). A world body
    /// refuses a script move and an order read: its position and its order are the episode's. The
    /// one checkpoint-22 answer that is allowed on a body is the user-data write (it changes no unit
    /// number); `a_body_user_data_write_is_carried_back_as_an_effect` pins that side.
    #[test]
    fn a_dummy_moves_and_keeps_its_own_user_data_while_a_body_refuses() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let player = vm.player(0);
        let inert = *layer.inert_types.iter().next().expect("an inert dummy type");
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
        let mut ex = Exec { prog: &layer.prog };
        let dummy = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(inert), Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)])
            .expect("dummy");
        assert!(dummy.handle().is_some());
        host.native(&mut ex, &mut vm, "SetUnitX", &[dummy.clone(), Value::Real(123.0)]).expect("SetUnitX");
        host.native(&mut ex, &mut vm, "SetUnitY", &[dummy.clone(), Value::Real(-45.0)]).expect("SetUnitY");
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitX", &[dummy.clone()]).expect("GetUnitX"), Value::Real(123.0));
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitY", &[dummy.clone()]).expect("GetUnitY"), Value::Real(-45.0));
        host.native(&mut ex, &mut vm, "SetUnitUserData", &[dummy.clone(), Value::Int(7)]).expect("user data");
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitUserData", &[dummy.clone()]).expect("GetUnitUserData"), Value::Int(7));
        // A dummy the port never ordered has no current order.
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitCurrentOrder", &[dummy.clone()]).expect("order"), Value::Int(0));
        for (name, args) in [
            ("SetUnitX", vec![Value::Handle(army), Value::Real(0.0)]),
            ("GetUnitCurrentOrder", vec![Value::Handle(army)]),
        ] {
            match host.native(&mut ex, &mut vm, name, &args) {
                Err(VmError::Unsupported(_)) => {}
                other => panic!("{name} on a world body: {other:?}"),
            }
        }
    }

    /// FOUNDATION checkpoint 22: a `SetUnitUserData` write on a world body comes back as
    /// [`Effect::UserData`] (the episode stores it in `EpisodeState::spell_user_data`), and the read
    /// inside the same dispatch sees the new value. Under the pinned caps the write is still refused.
    #[test]
    fn a_body_user_data_write_is_carried_back_as_an_effect() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        {
            let mut rng = || 0.5;
            let mut pinned = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::PINNED);
            let mut ex = Exec { prog: &layer.prog };
            match pinned.native(&mut ex, &mut vm, "SetUnitUserData", &[Value::Handle(lane), Value::Int(12)]) {
                Err(VmError::Unsupported(_)) => {}
                other => panic!("pinned write on a body: {other:?}"),
            }
        }
        let mut rng = || 0.5;
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
        let mut ex = Exec { prog: &layer.prog };
        host.native(&mut ex, &mut vm, "SetUnitUserData", &[Value::Handle(lane), Value::Int(12)]).expect("write");
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitUserData", &[Value::Handle(lane)]).expect("read"), Value::Int(12));
        assert_eq!(host.effects, [Effect::UserData { target: Body::Lane(0), key: lane_key(0, 1), value: 12 }]);
    }

    /// FOUNDATION checkpoint 22: `GetUnitMoveSpeed` reads the type's own `umvs` (`war3map.w3u`; the
    /// line units h001-h009 carry 522, `docs/engine-external-evidence.md` Step43). A body whose type
    /// does not override `umvs` (the stage bodies `n000`, the same missing-base-row gap as the wave
    /// units' attack range) and a body the port has slowed are unmodelled rather than guessed.
    #[test]
    fn move_speed_comes_from_the_types_own_umvs() {
        let map = MapData::global().expect("map");
        assert_eq!(map.spell_move_speed("h013"), Some(522.0));
        assert_eq!(map.spell_move_speed(crate::story::STAGES[0].unit), None);
        let layer = layer_for_tests();
        let mut units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let army_key = body_key(Body::Army(1));
        {
            let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
            let handles = SpellLayer::present(&mut vm, &units);
            let army = handles[&army_key].handle().expect("army handle");
            let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
            let mut rng = || 0.5;
            let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
            let mut ex = Exec { prog: &layer.prog };
            assert_eq!(host.native(&mut ex, &mut vm, "GetUnitMoveSpeed", &[Value::Handle(army)]).expect("speed"), Value::Real(522.0));
            match host.native(&mut ex, &mut vm, "GetUnitMoveSpeed", &[Value::Handle(stage)]) {
                Err(VmError::Unsupported(_)) => {}
                other => panic!("a type with no umvs: {other:?}"),
            }
        }
        // The port holds the slow itself (`spell_move_slow`), so the base value would be wrong.
        units[0].buffs.insert(type_id("B000"), Buff { kind: BuffKind::Slow { move_speed: 0.6, attack_speed: 0.0 }, level: 1, from: 0.0, until: 1.0e9 });
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&army_key].handle().expect("army handle");
        let mut rng = || 0.5;
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
        let mut ex = Exec { prog: &layer.prog };
        match host.native(&mut ex, &mut vm, "GetUnitMoveSpeed", &[Value::Handle(army)]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("a slowed body: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 34: the base `spd` rows ([`crate::unit::BASE_SPEED_ROWS`]) behind a
    /// type that leaves `umvs` alone. The stage bodies (`n000`.., parent `nfgo`) inherit a
    /// building's empty speed - the row stores `isbldg 1` and no number - and the parent rows are
    /// what `GetUnitMoveSpeed` then answers: 0.0 for the building row, 350 for the two hero bases,
    /// and the eleven mobile rows in between.
    #[test]
    fn a_type_without_umvs_reads_its_parents_spd_row() {
        let map = MapData::global().expect("map");
        // Own `umvs` still wins (checkpoint 22's answer, unchanged).
        assert_eq!(map.spell_move_speed("h013"), Some(522.0));
        assert_eq!(map.spell_move_speed_resolved("h013"), Some(522.0));
        // The stage: no `umvs`, parent `nfgo`, whose `UnitBalance.slk` `spd` cell is empty.
        let stage = crate::story::STAGES[0].unit;
        assert_eq!(map.parent(stage), Some("nfgo"));
        assert_eq!(map.spell_move_speed(stage), None);
        assert_eq!(map.spell_move_speed_resolved(stage), Some(0.0));
        assert_eq!(crate::unit::base_speed("nfgo"), Some(0.0));
        assert_eq!(crate::unit::base_speed("Hvwd"), Some(350.0));
        assert_eq!(crate::unit::base_speed("ushd"), Some(350.0));
        assert_eq!(crate::unit::base_speed("hpea"), Some(190.0));
        assert_eq!(crate::unit::base_speed("nfro"), Some(100.0));
        assert_eq!(crate::unit::base_speed("otbk"), Some(270.0));
        // Every dash row is a building row; every number row is not.
        for (parent, speed) in crate::unit::BASE_SPEED_ROWS {
            let dash = matches!(*parent, "hbla" | "hhou" | "hvlt" | "ncp2" | "nfgo");
            assert_eq!(*speed == 0.0, dash, "{parent}");
        }
    }

    /// FOUNDATION checkpoint 34: `GetUnitMoveSpeed` answers the parent row under
    /// [`Caps::speed_base`] (the stage reads 0.0), `SetUnitMoveSpeed` of a script dummy is
    /// accepted and read by nothing while a world body still refuses, and the item-charges pair
    /// answers the engine's null reading (Hive 352363: charges of no item evaluate as 0).
    #[test]
    fn checkpoint_34_answers_the_base_row_the_dummy_speed_write_and_the_null_charges() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", true);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP34);
        let mut ex = Exec { prog: &layer.prog };
        // The stage's parent `nfgo` stores no `spd`; the engine's answer for it is 0.
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitMoveSpeed", &[Value::Handle(stage)]).expect("speed"),
            Value::Real(0.0)
        );
        // The charges pair over a null item.
        assert_eq!(host.native(&mut ex, &mut vm, "GetItemCharges", &[Value::Null]).expect("charges"), Value::Int(0));
        assert_eq!(host.native(&mut ex, &mut vm, "SetItemCharges", &[Value::Null, Value::Int(3)]).expect("write"), Value::Null);
        // A dummy write is accepted; a world write still refuses.
        let mut vm2 = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles2 = SpellLayer::present(&mut vm2, &units);
        let inert = *layer.inert_types.iter().next().expect("an inert dummy type");
        let dummy = vm2.new_unit(crate::jass_vm::VmUnit { type_id: inert, owner: 0, ..Default::default() });
        let mut rng = || 0.5;
        let mut host2 = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP34);
        let mut ex2 = Exec { prog: &layer.prog };
        host2.native(&mut ex2, &mut vm2, "SetUnitMoveSpeed", &[dummy, Value::Real(522.0)]).expect("dummy write accepted");
        let stage2 = handles2[&body_key(Body::Stage)].handle().expect("stage handle");
        match host2.native(&mut ex2, &mut vm2, "SetUnitMoveSpeed", &[Value::Handle(stage2), Value::Real(522.0)]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("a world write: {other:?}"),
        }
        // Under CP33 (and every earlier configuration) the three answers stay shut.
        let mut rng = || 0.5;
        let mut host3 = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP33);
        let mut ex3 = Exec { prog: &layer.prog };
        match host3.native(&mut ex3, &mut vm, "GetItemCharges", &[Value::Null]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("under cp33: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 34: the pin behind the `SetUnitMoveSpeed` admission - every
    /// `GetUnitMoveSpeed` site in the map's own script reads a **world body**, never a script
    /// dummy, so a dummy's speed is read by nothing. The nine sites read either a hashtable slot
    /// the dispatch stored a world body in (`BBF(as,1,GetTriggerUnit())`, :4399) or the unit a
    /// group enumeration offers (enumeration offers only the simulated bodies).
    #[test]
    fn every_move_speed_read_site_targets_a_world_body() {
        let script = MapData::global().expect("map").script.clone();
        let mut sites = 0;
        for (index, _) in script.match_indices("GetUnitMoveSpeed(") {
            let arg = &script[index + "GetUnitMoveSpeed(".len()..];
            let world_body = arg.starts_with("LoadUnitHandle(KR,0,as*$1f4+1)") || arg.starts_with("GetEnumUnit()");
            assert!(world_body, "site at byte {index} reads {:#?}", arg.split(')').next());
            sites += 1;
        }
        assert_eq!(sites, 9, "the nine reads the checkpoint recorded");
    }

    /// FOUNDATION checkpoint 34: the stat-free kit table. Every row in these kits is an `AId1`
    /// whose every level's `Idef` is 0 - the attachment-art carrier the visual dummies hang on
    /// themselves - beside the trivial `Aloc`/`Avul` pair. A kit with any row that carries a data
    /// field stays out (`e099`'s `A097` is an `AHbz` Blizzard row: the map zeroed its damage, but
    /// the row is still an active; `h088`'s `A0D9` is an `AIsx` row whose `Isx1` is 4.0).
    #[test]
    fn stat_free_kits_are_exactly_the_zero_idef_rows() {
        let map = MapData::global().expect("map");
        let noop = map.spell_noop_kits();
        let id = |raw: &str| type_id(raw);
        for raw in ["e0N6", "e0N0", "e0EB", "e0MB", "e0HQ", "h0C7"] {
            assert!(noop.contains_key(&id(raw)), "{raw} should be admitted");
        }
        for raw in ["e099", "h088", "h086", "e0FY", "h04O"] {
            assert!(!noop.contains_key(&id(raw)), "{raw} should stay refused");
        }
    }

    /// FOUNDATION checkpoint 23: under the pinned caps every checkpoint-23 answer stays shut, which
    /// is what keeps the checkpoint-22 sample reproducible for the two-step.
    #[test]
    fn the_checkpoint_23_natives_are_unanswered_under_the_pinned_caps() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::PINNED);
        let mut ex = Exec { prog: &layer.prog };
        for name in CP23_NATIVES {
            match host.native(&mut ex, &mut vm, name, &[]) {
                Err(VmError::Unsupported(reached)) => assert_eq!(reached, *name),
                other => panic!("{name} answered {other:?} under the pinned caps"),
            }
        }
    }

    /// FOUNDATION checkpoint 23: a script dummy is the VM's own unit, so it can die, leave the world
    /// and carry the fly height the script gives it (common.j :16810, :16820, :17084). A world
    /// body's death, removal, freeze, visibility and height belong to the episode, so all of them
    /// stay unmodelled on one.
    #[test]
    fn a_dummy_dies_is_removed_and_falls_while_a_body_refuses() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let player = vm.player(0);
        let dead = layer.init.global(&layer.prog, "UNIT_TYPE_DEAD").map(|v| v.int()).expect("UNIT_TYPE_DEAD");
        let inert = *layer.inert_types.iter().next().expect("an inert dummy type");
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP23);
        let mut ex = Exec { prog: &layer.prog };
        let dummy = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(inert), Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)])
            .expect("dummy");
        assert_eq!(host.native(&mut ex, &mut vm, "IsUnitType", &[dummy.clone(), Value::Int(dead)]).expect("alive"), Value::Bool(false));
        host.native(&mut ex, &mut vm, "KillUnit", &[dummy.clone()]).expect("KillUnit");
        assert_eq!(host.native(&mut ex, &mut vm, "IsUnitType", &[dummy.clone(), Value::Int(dead)]).expect("dead"), Value::Bool(true));
        // The dummy's fly height is what the script last wrote (`:13743` reads it back to keep the
        // arc going); it starts at 0.
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitFlyHeight", &[dummy.clone()]).expect("height"), Value::Real(0.0));
        host.native(&mut ex, &mut vm, "SetUnitFlyHeight", &[dummy.clone(), Value::Real(250.0), Value::Real(0.0)]).expect("SetUnitFlyHeight");
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitFlyHeight", &[dummy.clone()]).expect("height"), Value::Real(250.0));
        // A pause and a hide are recorded nowhere (nothing in the script reads either back).
        host.native(&mut ex, &mut vm, "PauseUnit", &[dummy.clone(), Value::Bool(true)]).expect("PauseUnit");
        host.native(&mut ex, &mut vm, "BlzPauseUnitEx", &[dummy.clone(), Value::Bool(true)]).expect("BlzPauseUnitEx");
        host.native(&mut ex, &mut vm, "ShowUnit", &[dummy.clone(), Value::Bool(false)]).expect("ShowUnit");
        host.native(&mut ex, &mut vm, "RemoveUnit", &[dummy.clone()]).expect("RemoveUnit");
        assert!(vm.unit(&dummy).expect("dummy").removed, "a removed dummy leaves the world");
        for name in ["KillUnit", "RemoveUnit", "PauseUnit", "BlzPauseUnitEx", "ShowUnit", "GetUnitFlyHeight"] {
            let args = if name == "GetUnitFlyHeight" { vec![Value::Handle(army)] } else { vec![Value::Handle(army), Value::Bool(true)] };
            match host.native(&mut ex, &mut vm, name, &args) {
                Err(VmError::Unsupported(_)) => {}
                other => panic!("{name} on a world body: {other:?}"),
            }
        }
    }

    /// FOUNDATION checkpoint 23: `IsUnitOwnedByPlayer` (common.j :18556) is the owner comparison the
    /// port already holds; the army is `Player(0)`, the lane `Player(6)` and the stage `Player(5)`.
    #[test]
    fn ownership_is_the_owner_comparison() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
        let (p0, p5) = (vm.player(0), vm.player(5));
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP23);
        let mut ex = Exec { prog: &layer.prog };
        assert_eq!(host.native(&mut ex, &mut vm, "IsUnitOwnedByPlayer", &[Value::Handle(army), p0.clone()]).expect("owner"), Value::Bool(true));
        assert_eq!(host.native(&mut ex, &mut vm, "IsUnitOwnedByPlayer", &[Value::Handle(army), p5.clone()]).expect("other"), Value::Bool(false));
        assert_eq!(host.native(&mut ex, &mut vm, "IsUnitOwnedByPlayer", &[Value::Handle(stage), p5.clone()]).expect("stage"), Value::Bool(true));
        // A null unit is owned by nobody.
        assert_eq!(host.native(&mut ex, &mut vm, "IsUnitOwnedByPlayer", &[Value::Null, p0]).expect("null"), Value::Bool(false));
    }

    /// FOUNDATION checkpoint 23: the camera-noise natives and `QueueUnitAnimation` are the client's
    /// own view, answered with nothing; under the pinned caps they stay unmodelled.
    #[test]
    fn the_camera_and_the_queued_animation_are_presentation() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP23);
        let mut ex = Exec { prog: &layer.prog };
        for name in ["CameraSetSourceNoise", "CameraSetTargetNoise"] {
            assert_eq!(host.native(&mut ex, &mut vm, name, &[Value::Real(3.0), Value::Real(4.0)]).expect(name), Value::Null);
        }
        for name in ["CameraSetSourceNoiseEx", "CameraSetTargetNoiseEx"] {
            assert_eq!(host.native(&mut ex, &mut vm, name, &[Value::Real(3.0), Value::Real(4.0), Value::Bool(true)]).expect(name), Value::Null);
        }
        assert_eq!(
            host.native(&mut ex, &mut vm, "QueueUnitAnimation", &[Value::Handle(army), Value::Str(Arc::from("stand"))]).expect("QueueUnitAnimation"),
            Value::Null
        );
    }

    /// FOUNDATION checkpoint 24: under the pinned caps every checkpoint-24 answer stays shut, which
    /// is what keeps the earlier samples reproducible for the two-step.
    #[test]
    fn the_checkpoint_24_natives_are_unanswered_under_the_pinned_caps() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::PINNED);
        let mut ex = Exec { prog: &layer.prog };
        for name in CP24_NATIVES {
            match host.native(&mut ex, &mut vm, name, &[]) {
                Err(VmError::Unsupported(reached)) => assert_eq!(reached, *name),
                other => panic!("{name} answered {other:?} under the pinned caps"),
            }
        }
    }

    /// FOUNDATION checkpoint 24: the script's own spawn function (`Z7F` :34047-:34062) is what
    /// creates the stage body the episode simulates. `CreateUnit(Player(5),'n000',…)` interns the
    /// presented body's handle instead of making a dummy, the two ability writes are answered, and
    /// the `EVENT_UNIT_DAMAGED` trigger the function registers on that handle is the map's own
    /// (`MCt` = `b7F`, `:81121` inside `mrF`, called from `main` :81169). Under the checkpoint-23
    /// caps the same call is unmodelled, which is the two-step's pinned side.
    #[test]
    fn the_script_creates_the_stage_body_and_registers_its_damage_event() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", true);
        let max_level = BTreeMap::from([(A04M, 41), (A04Q, 41)]);
        let mut seed = 0x1234_5678u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        // The pinned side: without `Caps::stage_script` the stage type is not a dummy the port may
        // create, so the spawn cannot run.
        {
            let mut vm = (*layer.init).clone();
            let mut oi = 12_345;
            let d = layer.run_stage_spawn(Caps::CP23, &mut vm, &units, &max_level, 0, &mut oi, 0.0, &mut rng);
            assert_eq!(d.unsupported.as_deref(), Some("dummy n000 carries abilities"));
            let stage = SpellLayer::body_handle(&mut vm, &units, stage_body_key(0)).expect("stage handle");
            assert!(
                Exec::unit_triggers(&vm, stage, layer.damaged).is_empty(),
                "a rolled-back spawn registers nothing"
            );
        }
        let mut vm = (*layer.init).clone();
        let mut oi = 12_345;
        let d = layer.run_stage_spawn(Caps::CP24, &mut vm, &units, &max_level, 0, &mut oi, 0.0, &mut rng);
        assert!(d.unsupported.is_none(), "{:?}", d.unsupported);
        assert!(d.error.is_none(), "{:?}", d.error);
        assert_eq!(d.fired, 1, "the spawn function ran to its end");
        let stage = SpellLayer::body_handle(&mut vm, &units, stage_body_key(0)).expect("stage handle");
        let triggers = Exec::unit_triggers(&vm, stage, layer.damaged);
        assert_eq!(triggers.len(), 1, "one damage trigger, registered on the body the script created");
        let Some(HandleObj::Trigger(t)) = vm.handles.get(triggers[0] as usize) else { panic!("trigger") };
        let condition = t.conditions.first().and_then(|c| c.handle()).and_then(|h| vm.handles.get(h as usize));
        let Some(HandleObj::BoolExpr(crate::jass_vm::BoolExpr::Func(f))) = condition else { panic!("condition") };
        assert_eq!(layer.prog.funcs[*f as usize].name, "b7F");
        // The map's `Rv` is 21 after `main` (the difficulty block `:5001`), which is exactly the
        // level `spell_world` presents the body with (`story::rv_level`), so the script's own
        // `UnitAddAbility(A904)` answers false (the body already has it) and
        // `SetUnitAbilityLevel(…,A04Q,21)` writes the level it already has: no effect to apply.
        assert_eq!(vm.global(&layer.prog, "Rv").map(|v| v.int()), Some(21));
        assert_eq!(vm.global(&layer.prog, "rv").map(|v| v.int()), Some(1), "the spawn's `set rv=rv+1`");
        assert!(d.effects.is_empty(), "the script writes what the body already carries: {:?}", d.effects);
        assert!(
            SpellLayer::present(&mut vm, &units).contains_key(&stage_body_key(0)),
            "the body stays presented under the script's own key"
        );
        // Residual, pinned with numbers: `rv` and `Rv` are two globals in the engine too. The map
        // declares both (:640 `integer rv=0`, :641 `integer Rv=21`), and its own logic needs them
        // apart: `rv` is the stage counter the round-35 defeat check reads (:62255-:62291
        // `if rv<=9` / `<=11` / `<=12` / `<=13`), which can never hold if `rv` starts at `Rv`'s 21.
        // JASS variable names are case-sensitive (warcraft.wiki.gg `JASS`: "unlike that language
        // [Delphi], it is case sensitive"; `docs/engine-external-evidence.md`
        // `engine-external:jass-case-sensitive`), which is also the only reading the map's globals
        // block admits: 630 of its 1,327 case-colliding names are pairs of *different* types (`a`
        // boolean vs `A` hashtable, `t` hashtable vs `T` trigger), and one slot cannot hold both.
        // So `Rv` stays 21 and every stage body carries `A04Q` at 21 - the level `story::rv_level`
        // presents and `story::stage_damage` scales by. Checkpoint 24 recorded the opposite (that
        // the engine merges the two and stage k would carry 21+k); checkpoint 25 corrected it.
        let mut second = sample_world(layer, "h013", true);
        for u in second.iter_mut().filter(|u| matches!(u.body, Body::Stage)) {
            u.key = stage_body_key(1);
            u.type_id = type_id(crate::story::STAGES[1].unit);
        }
        let d1 = layer.run_stage_spawn(Caps::CP24, &mut vm, &second, &max_level, 1, &mut oi, 0.0, &mut rng);
        assert!(d1.unsupported.is_none() && d1.error.is_none(), "{:?} {:?}", d1.unsupported, d1.error);
        assert!(d1.effects.is_empty(), "{:?}", d1.effects);
        assert_eq!(vm.global(&layer.prog, "Rv").map(|v| v.int()), Some(21), "`rv` and `Rv` are separate slots here");
        assert_eq!(vm.global(&layer.prog, "rv").map(|v| v.int()), Some(2));
    }

    /// FOUNDATION checkpoint 24: a stage hit now fires the trigger the map registered on that body.
    /// The meter `b7F` reads the event data (`GetEventDamage` :15724, `GetEventDamageSource` :15731)
    /// and adds the amount to `lY` (`:36286`, "set lY=lY+GetEventDamage()"), so one number pins that
    /// the event carries the hit's amount. Its `wY[GetPlayerId]` branch needs `GetPlayerController`
    /// (:18690), which is the checkpoint-24 native.
    #[test]
    fn a_stage_hit_fires_the_script_registered_damage_event() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", true);
        let max_level = BTreeMap::from([(A04M, 41), (A04Q, 41)]);
        let mut seed = 0xabcdef01u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut vm = (*layer.init).clone();
        let mut oi = 12_345;
        let spawned = layer.run_stage_spawn(Caps::CP24, &mut vm, &units, &max_level, 0, &mut oi, 0.0, &mut rng);
        assert!(spawned.unsupported.is_none() && spawned.error.is_none(), "{:?} {:?}", spawned.unsupported, spawned.error);
        let stage = SpellLayer::body_handle(&mut vm, &units, stage_body_key(0)).expect("stage handle");
        let army = SpellLayer::body_handle(&mut vm, &units, body_key(Body::Army(1))).expect("army handle");
        let before = vm.global(&layer.prog, "lY").map(|v| v.real()).unwrap_or(0.0);
        let ctx = EventCtx { trigger_unit: Some(stage), damage: 250.0, damage_source: Some(army), ..Default::default() };
        let d = layer.on_unit_event(Caps::CP24, &mut vm, &units, &max_level, stage, layer.damaged, ctx, &mut oi, 0.5, &mut rng);
        assert!(d.unsupported.is_none(), "{:?}", d.unsupported);
        assert!(d.error.is_none(), "{:?}", d.error);
        assert_eq!(d.fired, 1, "the body's own trigger ran");
        let after = vm.global(&layer.prog, "lY").map(|v| v.real()).unwrap_or(0.0);
        assert!((after - before - 250.0).abs() < 1e-3, "lY {before} -> {after}");
        // Under the checkpoint-23 caps the same event reaches `GetPlayerController` and rolls back.
        let mut vm = (*layer.init).clone();
        let mut oi = 12_345;
        let _ = layer.run_stage_spawn(Caps::CP24, &mut vm, &units, &max_level, 0, &mut oi, 0.0, &mut rng);
        let stage = SpellLayer::body_handle(&mut vm, &units, stage_body_key(0)).expect("stage handle");
        let army = SpellLayer::body_handle(&mut vm, &units, body_key(Body::Army(1))).expect("army handle");
        let ctx = EventCtx { trigger_unit: Some(stage), damage: 250.0, damage_source: Some(army), ..Default::default() };
        let d = layer.on_unit_event(Caps::CP23, &mut vm, &units, &max_level, stage, layer.damaged, ctx, &mut oi, 0.5, &mut rng);
        assert_eq!(d.unsupported.as_deref(), Some("GetPlayerController"));
    }

    /// FOUNDATION checkpoint 23: the trigger object is the VM's own, so `TriggerAddAction` and
    /// `TriggerAddCondition` return the `triggeraction`/`triggercondition` the map stores, and
    /// `TriggerRemoveAction`/`TriggerRemoveCondition`/`DestroyTrigger` take it away again
    /// (common.j :15809-:15849, :13959; map sites :70256, :36622-:36625, :25155-:25156).
    #[test]
    fn a_trigger_action_and_condition_can_be_removed_and_the_trigger_destroyed() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::from([(A04M, 41)]);
        let mut rng = || 0.5;
        let prog = Program::parse(&[(
            "common.j",
            COMMON_J,
        ), ("Blizzard.j", BLIZZARD_J), ("t.j", "globals\n    integer hits=0\n    integer gates=0\nendglobals\n\
             function act takes nothing returns nothing\n    set hits=hits+1\nendfunction\n\
             function gate takes nothing returns boolean\n    set gates=gates+1\n    return true\nendfunction\n\
             function run takes nothing returns nothing\n\
             local trigger t=CreateTrigger()\n\
             local triggercondition c=TriggerAddCondition(t,Condition(function gate))\n\
             call TriggerEvaluate(t)\n\
             call TriggerRemoveCondition(t,c)\n\
             call TriggerEvaluate(t)\n\
             local triggeraction a=TriggerAddAction(t,function act)\n\
             call TriggerExecute(t)\n\
             call TriggerRemoveAction(t,a)\n\
             call TriggerExecute(t)\n\
             call TriggerAddAction(t,function act)\n\
             call DestroyTrigger(t)\n\
             call TriggerExecute(t)\n\
             endfunction\n")])
        .expect("program");
        let mut vm = VmState::new(&prog);
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP23);
        let mut ex = Exec { prog: &prog };
        let run = prog.func("run").expect("run");
        ex.call(&mut host, &mut vm, run, Vec::new()).expect("run");
        let hits = vm.global(&prog, "hits").map(|v| v.int()).expect("hits");
        let gates = vm.global(&prog, "gates").map(|v| v.int()).expect("gates");
        // The condition ran once (the second evaluate had it removed); the action ran once (the
        // second execute had it removed, the third had the trigger destroyed with it).
        assert_eq!((hits, gates), (1, 1));
    }

    /// FOUNDATION checkpoint 24 report: the 400-dispatch sample under [`Caps::CP24`] next to the
    /// checkpoint-23 one, per handler, plus what the stage script does. `cargo test -p or-ordr-core
    /// --lib spell_cp24_report -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn spell_cp24_report() {
        let layer = layer_for_tests();
        for h in layer.handlers.values() {
            let (cp23, _, _) = sample_handler_with(layer, Caps::CP23, &h.unit, 100);
            let (cp24, rolled, errors) = sample_handler_with(layer, Caps::CP24, &h.unit, 100);
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            println!(
                "SPELLCP24\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                h.unit,
                h.name,
                h.line,
                cp23,
                cp24,
                errors.len(),
                h.ported_cp24(),
                h.missing_cp24.join(";"),
                rolled.join(";")
            );
        }
        // The map state the spawn functions read: the difficulty setup `A5t` (:4916) is reached
        // through the dialog code variable `Gpt` (:80807), so the port never runs it.
        for name in ["Rv", "dS", "HS", "OI"] {
            println!("SPELLCP24GLOBAL\t{name}\t{:?}", layer.init.global(&layer.prog, name));
        }
        let units = sample_world(layer, "h013", true);
        let max_level = BTreeMap::from([(A04M, 41), (A04Q, 41)]);
        let mut seed = 0x5eedu64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut vm = (*layer.init).clone();
        let mut oi = 4_242;
        for index in 0..crate::story::STAGES.len() {
            let mut units = sample_world(layer, "h013", true);
            for u in units.iter_mut().filter(|u| matches!(u.body, Body::Stage)) {
                u.key = stage_body_key(index);
                u.type_id = type_id(crate::story::STAGES[index].unit);
            }
            let d = layer.run_stage_spawn(Caps::CP24, &mut vm, &units, &max_level, index, &mut oi, 0.0, &mut rng);
            let triggers = SpellLayer::body_handle(&mut vm, &units, stage_body_key(index));
            let triggers = triggers.map(|stage| Exec::unit_triggers(&vm, stage, layer.damaged).len());
            println!(
                "SPELLCP24STAGE\t{}\t{}\t{:?}\t{:?}\t{:?}\t{:?}\tRv={:?}\trv={:?}",
                index,
                crate::story::STAGES[index].spawn_fn,
                d.fired,
                triggers,
                d.unsupported,
                d.error,
                vm.global(&layer.prog, "Rv").map(|v| v.int()),
                vm.global(&layer.prog, "rv").map(|v| v.int())
            );
            for effect in &d.effects {
                println!("SPELLCP24EFFECT\t{index}\t{effect:?}");
            }
        }
        let units = sample_world(layer, "h013", true);
        let stage = SpellLayer::body_handle(&mut vm, &units, stage_body_key(0)).expect("stage handle");
        let army = SpellLayer::body_handle(&mut vm, &units, body_key(Body::Army(1))).expect("army handle");
        let before = vm.global(&layer.prog, "lY").map(|v| v.real()).unwrap_or(0.0);
        let ctx = EventCtx { trigger_unit: Some(stage), damage: 1234.0, damage_source: Some(army), ..Default::default() };
        let d = layer.on_unit_event(Caps::CP24, &mut vm, &units, &max_level, stage, layer.damaged, ctx, &mut oi, 1.0, &mut rng);
        let after = vm.global(&layer.prog, "lY").map(|v| v.real()).unwrap_or(0.0);
        println!("SPELLCP24EVENT\t{:?}\t{:?}\t{}\t{}\t{}\t{:?}", d.unsupported, d.error, d.fired, before, after, d.effects);
    }

    /// FOUNDATION checkpoint 23 coverage report: the 400-dispatch sample under [`Caps::CP23`] next to
    /// the checkpoint-22 one, per handler. `cargo test -p or-ordr-core --lib spell_cp23_report --
    /// --ignored --nocapture`
    #[test]
    #[ignore]
    fn spell_cp23_report() {
        let layer = layer_for_tests();
        for h in layer.handlers.values() {
            let (cp22, _, _) = sample_handler_with(layer, Caps::CP22, &h.unit, 100);
            let (cp23, rolled, errors) = sample_handler_with(layer, Caps::CP23, &h.unit, 100);
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            println!(
                "SPELLCP23\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                h.unit,
                h.name,
                h.line,
                cp22,
                cp23,
                errors.len(),
                h.ported_cp23(),
                h.missing_cp23.join(";"),
                rolled.join(";")
            );
        }
    }

    /// FOUNDATION checkpoint 33 report: the 400-dispatch sample under [`Caps::CP33`] next to
    /// [`Caps::CP32`], the census of the rollbacks that remain, and - for each handler still short
    /// of 400 - the JASS line its first rollback stops at, so a later batch can go straight to the
    /// call site.
    ///
    /// ```text
    /// cargo test -p or-ordr-core --lib spell_cp33_report -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore]
    fn spell_cp33_report() {
        let layer = layer_for_tests();
        let mut clean32: Vec<&str> = Vec::new();
        let mut clean33: Vec<&str> = Vec::new();
        let mut census: BTreeMap<String, u32> = BTreeMap::new();
        let mut lines = String::new();
        for h in layer.handlers.values() {
            let (cp32, _, _) = sample_handler_with(layer, Caps::CP32, &h.unit, 100);
            let (cp33, rolled, errors) = sample_handler_with(layer, Caps::CP33, &h.unit, 100);
            if cp32 == 400 {
                clean32.push(h.unit.as_str());
            }
            if cp33 == 400 {
                clean33.push(h.unit.as_str());
            }
            if cp33 != 400 {
                for key in rolled.keys() {
                    *census.entry(key.clone()).or_insert(0) += 1;
                }
                let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
                lines.push_str(&format!(
                    "SPELLCP33\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                    h.unit,
                    h.name,
                    h.line,
                    cp32,
                    cp33,
                    errors.len(),
                    errors.first(),
                    rolled.join(";")
                ));
            }
        }
        let added: Vec<&str> = clean33.iter().copied().filter(|u| !clean32.contains(u)).collect();
        let dropped: Vec<&str> = clean32.iter().copied().filter(|u| !clean33.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP33ALL clean32={} clean33={} added={added:?} dropped={dropped:?} census={}",
            clean32.len(),
            clean33.len(),
            census.join(" | ")
        );
        print!("{lines}");
    }

    /// FOUNDATION checkpoint 34 report: the 400-dispatch sample under [`Caps::CP34`] next to
    /// [`Caps::CP33`], the census of the rollbacks that remain, and - for each handler still short
    /// of 400 - the JASS line its first rollback stops at.
    ///
    /// ```text
    /// cargo test -p or-ordr-core --lib spell_cp34_report -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore]
    fn spell_cp34_report() {
        let layer = layer_for_tests();
        let mut clean33: Vec<&str> = Vec::new();
        let mut clean34: Vec<&str> = Vec::new();
        let mut census: BTreeMap<String, u32> = BTreeMap::new();
        let mut lines = String::new();
        for h in layer.handlers.values() {
            let (cp33, _, _) = sample_handler_with(layer, Caps::CP33, &h.unit, 100);
            let (cp34, rolled, errors) = sample_handler_with(layer, Caps::CP34, &h.unit, 100);
            if cp33 == 400 {
                clean33.push(h.unit.as_str());
            }
            if cp34 == 400 {
                clean34.push(h.unit.as_str());
            }
            if cp34 != 400 {
                for key in rolled.keys() {
                    *census.entry(key.clone()).or_insert(0) += 1;
                }
                let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
                lines.push_str(&format!(
                    "SPELLCP34\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                    h.unit,
                    h.name,
                    h.line,
                    cp33,
                    cp34,
                    errors.len(),
                    errors.first(),
                    rolled.join(";")
                ));
            }
        }
        let added: Vec<&str> = clean34.iter().copied().filter(|u| !clean33.contains(u)).collect();
        let dropped: Vec<&str> = clean33.iter().copied().filter(|u| !clean34.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP34ALL clean33={} clean34={} added={added:?} dropped={dropped:?} census={}",
            clean33.len(),
            clean34.len(),
            census.join(" | ")
        );
        print!("{lines}");
    }

    /// FOUNDATION checkpoint 37 report: the 400-dispatch sample under [`Caps::CP37`] next to
    /// [`Caps::CP36`], the census of the rollbacks that remain, the JASS line each remaining handler
    /// stops at, and - for each handler the configuration newly finishes - which answer it needed.
    ///
    /// ```text
    /// cargo test -p or-ordr-core --lib spell_cp37_report -- --ignored --nocapture
    /// ```
    ///
    /// The knobs are the checkpoint-36 probe's, under its own prefix: `CP37_SHORT_ONLY=1` visits only
    /// the handlers [`SAMPLED_CLEAN`] does not already hold, `CP37_FROM`/`CP37_TO` bound the visited
    /// handlers by index and `CP37_ATTR=1` adds the per-answer attribution. With no knob set the run
    /// is the whole sample.
    #[test]
    #[ignore]
    fn spell_cp37_report() {
        let layer = layer_for_tests();
        let max_level = layer.body_ability_levels.clone();
        let mut seed = 0x2545_f491u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let env_num = |name: &str, default: usize| {
            std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
        };
        let (from, to) = (env_num("CP37_FROM", 0), env_num("CP37_TO", usize::MAX));
        let short_only = std::env::var("CP37_SHORT_ONLY").is_ok();
        let clean_only = std::env::var("CP37_CLEAN_ONLY").is_ok();
        let one_column = std::env::var("CP37_ONE").is_ok();
        let attr = std::env::var("CP37_ATTR").is_ok();
        let whole = from == 0 && to == usize::MAX && !short_only;
        let mut clean36: Vec<&str> = Vec::new();
        let mut clean37: Vec<&str> = Vec::new();
        let mut added: Vec<&str> = Vec::new();
        let mut census: BTreeMap<String, u32> = BTreeMap::new();
        let mut index = 0usize;
        for h in layer.handlers.values() {
            if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
                continue;
            }
            if clean_only && !SAMPLED_CLEAN.contains(&h.unit.as_str()) {
                continue;
            }
            if index < from || index >= to {
                index += 1;
                continue;
            }
            index += 1;
            let cp36 = if one_column { 0 } else { sample_handler_with(layer, Caps::CP36, &h.unit, 100).0 };            let (cp37, rolled, errors) = sample_handler_with(layer, Caps::CP37, &h.unit, 100);
            if cp36 == 400 {
                clean36.push(h.unit.as_str());
            }
            if cp37 == 400 {
                clean37.push(h.unit.as_str());
                if cp36 != 400 {
                    added.push(h.unit.as_str());
                    println!("SPELLCP37ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp36, cp37);
                    if attr {
                        for (label, caps) in [
                            ("motion", Caps { body_motion: false, ..Caps::CP37 }),
                            ("stacks", Caps { lane_stacks: false, ..Caps::CP37 }),
                            ("facing", Caps { facing_ex: false, unit_look: false, ..Caps::CP37 }),
                            ("none", Caps::CP36),
                        ] {
                            let (n, _, _) = sample_handler_with(layer, caps, &h.unit, 100);
                            println!("SPELLCP37ATTR\t{}\t{}\t{}", h.unit, label, n);
                        }
                    }
                }
                continue;
            }
            for key in rolled.keys() {
                *census.entry(key.clone()).or_insert(0) += 1;
            }
            let units = sample_world(layer, &h.unit, false);
            let mut vm = (*layer.init).clone();
            let mut oi = 1;
            let d = layer.on_attack_with(Caps::CP37, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
            let (mut where_, mut line) = ("attack", vm.line);
            if d.unsupported.is_none() && d.error.is_none() {
                let mut tt = 0.0;
                while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                    tt += 0.1;
                    let td = layer.run_timers_with(Caps::CP37, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                    if td.rolled_back.first().is_some() {
                        where_ = "timer";
                        line = vm.line;
                        break;
                    }
                }
            }
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            println!("SPELLCP37\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp36, cp37, where_, line, errors.first(), rolled.join(";"));
        }
        if whole {
            let dropped: Vec<&str> = clean36.iter().copied().filter(|u| !clean37.contains(u)).collect();
            let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
            println!(
                "SPELLCP37ALL clean36={} clean37={} added={added:?} dropped={dropped:?} census={}",
                clean36.len(),
                clean37.len(),
                census.join(" | ")
            );
        } else {
            println!("SPELLCP37SLICE from={from} to={to} short_only={short_only} clean37={} added={added:?} census={census:?}", clean37.len());
        }
    }

    /// FOUNDATION checkpoint 36 report: the 400-dispatch sample under [`Caps::CP36`] next to
    /// [`Caps::CP35`], the census of the rollbacks that remain, the JASS line each remaining handler
    /// stops at, and - for each handler the configuration newly finishes - which of the three answers
    /// it needed.
    ///
    /// ```text
    /// cargo test -p or-ordr-core --lib spell_cp36_report -- --ignored --nocapture
    /// ```
    ///
    /// The sample is deterministic (one `OI` seed per dispatch index, the same fresh world per
    /// target), so a partial run measures the same numbers the full one would. Two environment knobs
    /// exist so the authoring host - which has less memory than a runner - can take it in slices:
    /// `CP36_SHORT_ONLY=1` visits only the handlers [`SAMPLED_CLEAN`] does not already hold (a
    /// handler the checkpoint-35 set holds cannot call one of these three natives without rolling
    /// back, so its path is unchanged), and `CP36_FROM`/`CP36_TO` bound the visited handlers by
    /// index. `CP36_ATTR=1` adds the per-answer attribution. With no knob set the run is the whole
    /// sample.
    #[test]
    #[ignore]
    fn spell_cp36_report() {
        let layer = layer_for_tests();
        let max_level = layer.body_ability_levels.clone();
        let mut seed = 0x2545_f491u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let env_num = |name: &str, default: usize| {
            std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
        };
        let (from, to) = (env_num("CP36_FROM", 0), env_num("CP36_TO", usize::MAX));
        let short_only = std::env::var("CP36_SHORT_ONLY").is_ok();
        let attr = std::env::var("CP36_ATTR").is_ok();
        let whole = from == 0 && to == usize::MAX && !short_only;
        let mut clean35: Vec<&str> = Vec::new();
        let mut clean36: Vec<&str> = Vec::new();
        let mut added: Vec<&str> = Vec::new();
        let mut census: BTreeMap<String, u32> = BTreeMap::new();
        let mut index = 0usize;
        for h in layer.handlers.values() {
            if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
                continue;
            }
            if index < from || index >= to {
                index += 1;
                continue;
            }
            index += 1;
            let (cp35, _, _) = sample_handler_with(layer, Caps::CP35, &h.unit, 100);
            let (cp36, rolled, errors) = sample_handler_with(layer, Caps::CP36, &h.unit, 100);
            if cp35 == 400 {
                clean35.push(h.unit.as_str());
            }
            if cp36 == 400 {
                clean36.push(h.unit.as_str());
                if cp35 != 400 {
                    added.push(h.unit.as_str());
                    println!("SPELLCP36ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp35, cp36);
                    if attr {
                        for (label, caps) in [
                            ("null", Caps { body_show: false, body_facing: false, ..Caps::CP36 }),
                            ("show", Caps { null_create: false, body_facing: false, ..Caps::CP36 }),
                            ("facing", Caps { null_create: false, body_show: false, ..Caps::CP36 }),
                            ("none", Caps::CP35),
                        ] {
                            let (n, _, _) = sample_handler_with(layer, caps, &h.unit, 100);
                            println!("SPELLCP36ATTR\t{}\t{}\t{}", h.unit, label, n);
                        }
                    }
                }
                continue;
            }
            for key in rolled.keys() {
                *census.entry(key.clone()).or_insert(0) += 1;
            }
            let units = sample_world(layer, &h.unit, false);
            let mut vm = (*layer.init).clone();
            let mut oi = 1;
            let d = layer.on_attack_with(Caps::CP36, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
            let (mut where_, mut line) = ("attack", vm.line);
            if d.unsupported.is_none() && d.error.is_none() {
                let mut tt = 0.0;
                while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                    tt += 0.1;
                    let td = layer.run_timers_with(Caps::CP36, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                    if td.rolled_back.first().is_some() {
                        where_ = "timer";
                        line = vm.line;
                        break;
                    }
                }
            }
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            println!("SPELLCP36\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp35, cp36, where_, line, errors.first(), rolled.join(";"));
        }
        if whole {
            let dropped: Vec<&str> = clean35.iter().copied().filter(|u| !clean36.contains(u)).collect();
            let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
            println!(
                "SPELLCP36ALL clean35={} clean36={} added={added:?} dropped={dropped:?} census={}",
                clean35.len(),
                clean36.len(),
                census.join(" | ")
            );
        } else {
            println!("SPELLCP36SLICE from={from} to={to} short_only={short_only} short={} clean36={} added={added:?} census={:?}",
                clean35.len() + clean36.len() - added.len(), clean36.len(), census);
        }
    }

    /// FOUNDATION checkpoint 35 report: the 400-dispatch sample under [`Caps::CP35`] next to
    /// [`Caps::CP34`], the census of the rollbacks that remain, the JASS line each remaining handler
    /// first stops at, and - for each handler the configuration newly finishes - which of the three
    /// answers it needed.
    ///
    /// ```text
    /// cargo test -p or-ordr-core --lib spell_cp35_report -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore]
    fn spell_cp35_report() {
        let layer = layer_for_tests();
        let max_level = layer.body_ability_levels.clone();
        let mut seed = 0x2545_f491u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut clean34: Vec<&str> = Vec::new();
        let mut clean35: Vec<&str> = Vec::new();
        let mut census: BTreeMap<String, u32> = BTreeMap::new();
        let mut lines = String::new();
        for h in layer.handlers.values() {
            let (cp34, _, _) = sample_handler_with(layer, Caps::CP34, &h.unit, 100);
            let (cp35, rolled, errors) = sample_handler_with(layer, Caps::CP35, &h.unit, 100);
            if cp34 == 400 {
                clean34.push(h.unit.as_str());
            }
            if cp35 == 400 {
                clean35.push(h.unit.as_str());
            }
            if cp35 != 400 {
                for key in rolled.keys() {
                    *census.entry(key.clone()).or_insert(0) += 1;
                }
                let units = sample_world(layer, &h.unit, false);
                let mut vm = (*layer.init).clone();
                let mut oi = 1;
                let d = layer.on_attack_with(Caps::CP35, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
                let (mut where_, mut line) = ("attack", vm.line);
                if d.unsupported.is_none() && d.error.is_none() {
                    let mut tt = 0.0;
                    while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                        tt += 0.1;
                        let td = layer.run_timers_with(Caps::CP35, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                        if td.rolled_back.first().is_some() {
                            where_ = "timer";
                            line = vm.line;
                            break;
                        }
                    }
                }
                let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
                lines.push_str(&format!("SPELLCP35\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n", h.unit, h.name, h.line, cp34, cp35, where_, line, errors.first(), rolled.join(";")));
            }
        }
        let added: Vec<&str> = clean35.iter().copied().filter(|u| !clean34.contains(u)).collect();
        let dropped: Vec<&str> = clean34.iter().copied().filter(|u| !clean35.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!("SPELLCP35ALL clean34={} clean35={} added={added:?} dropped={dropped:?} census={}", clean34.len(), clean35.len(), census.join(" | "));
        print!("{lines}");
        // Which of the three answers each newly clean handler needed.
        for unit in added.iter() {
            for (label, caps) in [
                ("tech", Caps { thunderbolt: false, carrion_wave: false, ..Caps::CP35 }),
                ("bolt", Caps { tech_reads: false, carrion_wave: false, ..Caps::CP35 }),
                ("wave", Caps { tech_reads: false, thunderbolt: false, ..Caps::CP35 }),
                ("none", Caps::CP34),
            ] {
                let (n, rolled, _) = sample_handler_with(layer, caps, unit, 100);
                let keys: Vec<&String> = rolled.keys().collect();
                println!("CP35ATTR\t{unit}\t{label}\t{n}\t{keys:?}");
            }
        }
    }

    /// FOUNDATION checkpoint 22 coverage report: the 400-dispatch sample under [`Caps::CP22`], the
    /// configuration checkpoint 22 measured [`SAMPLED_CLEAN`] under, printed per handler next to the
    /// pinned measurement so a native's effect on the set is one run away.
    /// `cargo test -p or-ordr-core --lib spell_cp22_report -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn spell_cp22_report() {
        let layer = layer_for_tests();
        for h in layer.handlers.values() {
            let (pinned, _, _) = sample_handler_with(layer, Caps::PINNED, &h.unit, 100);
            let (cp22, rolled, errors) = sample_handler_with(layer, Caps::CP22, &h.unit, 100);
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            println!(
                "SPELLCP22\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                h.unit,
                h.name,
                h.line,
                pinned,
                cp22,
                errors.len(),
                h.ported_cp22(),
                h.missing_cp22.join(";"),
                rolled.join(";")
            );
        }
    }

    /// FOUNDATION checkpoint 25 coverage report: the 400-dispatch sample under [`Caps::CP25`]
    /// against the pinned and checkpoint-24 columns, with every rollback that is still hit.
    /// `cargo test -p or-ordr-core --lib spell_cp25_report -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn spell_cp25_report() {
        let layer = layer_for_tests();
        for h in layer.handlers.values() {
            let (cp24, _, _) = sample_handler_with(layer, Caps::CP24, &h.unit, 100);
            let (cp25, rolled, errors) = sample_handler_with(layer, Caps::CP25, &h.unit, 100);
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            println!(
                "SPELLCP25\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                h.unit,
                h.name,
                h.line,
                cp24,
                cp25,
                errors.len(),
                h.ported_cp25(),
                h.missing_cp25.join(";"),
                rolled.join(";")
            );
        }
    }

    /// FOUNDATION checkpoint 26 report: the same 400-dispatch sample under [`Caps::CP26`] next to
    /// [`Caps::CP25`], with the rollbacks that remain.
    ///
    /// ```text
    /// cargo test -p or-ordr-core --lib spell_cp26_report -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore]
    fn spell_cp26_report() {
        let layer = layer_for_tests();
        let mut clean25: Vec<&str> = Vec::new();
        let mut clean26: Vec<&str> = Vec::new();
        let mut census: BTreeMap<String, u32> = BTreeMap::new();
        let mut lines = String::new();
        for h in layer.handlers.values() {
            let (cp25, _, _) = sample_handler_with(layer, Caps::CP25, &h.unit, 100);
            let (cp26, rolled, errors) = sample_handler_with(layer, Caps::CP26, &h.unit, 100);
            if cp25 == 400 {
                clean25.push(h.unit.as_str());
            }
            if cp26 == 400 {
                clean26.push(h.unit.as_str());
            }
            if cp26 != 400 {
                for key in rolled.keys() {
                    *census.entry(key.clone()).or_insert(0) += 1;
                }
                let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
                lines.push_str(&format!(
                    "SPELLCP26\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                    h.unit,
                    h.name,
                    h.line,
                    cp25,
                    cp26,
                    errors.len(),
                    errors.first(),
                    rolled.join(";")
                ));
            }
        }
        let added: Vec<&str> = clean26.iter().copied().filter(|u| !clean25.contains(u)).collect();
        let dropped: Vec<&str> = clean25.iter().copied().filter(|u| !clean26.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP26 clean25={} clean26={} added={added:?} dropped={dropped:?} census={}",
            clean25.len(),
            clean26.len(),
            census.join(" | ")
        );
        print!("{lines}");
    }

    /// FOUNDATION checkpoint 29 report: the same 400-dispatch sample under [`Caps::CP29`] next to
    /// [`Caps::CP28`], with the rollbacks that remain.
    ///
    /// ```text
    /// cargo test -p or-ordr-core --lib spell_cp29_report -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore]
    fn spell_cp29_report() {
        let layer = layer_for_tests();
        let mut clean28: Vec<&str> = Vec::new();
        let mut clean29: Vec<&str> = Vec::new();
        let mut census: BTreeMap<String, u32> = BTreeMap::new();
        let mut lines = String::new();
        for h in layer.handlers.values() {
            let (cp28, _, _) = sample_handler_with(layer, Caps::CP28, &h.unit, 100);
            let (cp29, rolled, errors) = sample_handler_with(layer, Caps::CP29, &h.unit, 100);
            if cp28 == 400 {
                clean28.push(h.unit.as_str());
            }
            if cp29 == 400 {
                clean29.push(h.unit.as_str());
            }
            if cp29 != 400 {
                for key in rolled.keys() {
                    *census.entry(key.clone()).or_insert(0) += 1;
                }
                let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
                lines.push_str(&format!(
                    "SPELLCP29\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                    h.unit,
                    h.name,
                    h.line,
                    cp28,
                    cp29,
                    errors.len(),
                    errors.first(),
                    rolled.join(";")
                ));
            }
        }
        let added: Vec<&str> = clean29.iter().copied().filter(|u| !clean28.contains(u)).collect();
        let dropped: Vec<&str> = clean28.iter().copied().filter(|u| !clean29.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP29 clean28={} clean29={} added={added:?} dropped={dropped:?} census={}",
            clean28.len(),
            clean29.len(),
            census.join(" | ")
        );
        print!("{lines}");
    }

    /// FOUNDATION checkpoint 28 report: the same 400-dispatch sample under [`Caps::CP28`] next to
    /// [`Caps::CP27`], with the rollbacks that remain.
    ///
    /// ```text
    /// cargo test -p or-ordr-core --lib spell_cp28_report -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore]
    fn spell_cp28_report() {
        let layer = layer_for_tests();
        let mut clean27: Vec<&str> = Vec::new();
        let mut clean28: Vec<&str> = Vec::new();
        let mut census: BTreeMap<String, u32> = BTreeMap::new();
        let mut lines = String::new();
        for h in layer.handlers.values() {
            let (cp27, _, _) = sample_handler_with(layer, Caps::CP27, &h.unit, 100);
            let (cp28, rolled, errors) = sample_handler_with(layer, Caps::CP28, &h.unit, 100);
            if cp27 == 400 {
                clean27.push(h.unit.as_str());
            }
            if cp28 == 400 {
                clean28.push(h.unit.as_str());
            }
            if cp28 != 400 {
                for key in rolled.keys() {
                    *census.entry(key.clone()).or_insert(0) += 1;
                }
                let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
                lines.push_str(&format!(
                    "SPELLCP28\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                    h.unit,
                    h.name,
                    h.line,
                    cp27,
                    cp28,
                    errors.len(),
                    errors.first(),
                    rolled.join(";")
                ));
            }
        }
        let added: Vec<&str> = clean28.iter().copied().filter(|u| !clean27.contains(u)).collect();
        let dropped: Vec<&str> = clean27.iter().copied().filter(|u| !clean28.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP28 clean27={} clean28={} added={added:?} dropped={dropped:?} census={}",
            clean27.len(),
            clean28.len(),
            census.join(" | ")
        );
        print!("{lines}");
    }

    /// FOUNDATION checkpoint 27 coverage report: the same 400-dispatch sample under [`Caps::CP27`]
    /// next to [`Caps::CP26`], with the rollbacks that remain.
    ///
    /// ```text
    /// cargo test -p or-ordr-core --lib spell_cp27_report -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore]
    fn spell_cp27_report() {
        let layer = layer_for_tests();
        let mut clean26: Vec<&str> = Vec::new();
        let mut clean27: Vec<&str> = Vec::new();
        let mut census: BTreeMap<String, u32> = BTreeMap::new();
        let mut lines = String::new();
        for h in layer.handlers.values() {
            let (cp26, _, _) = sample_handler_with(layer, Caps::CP26, &h.unit, 100);
            let (cp27, rolled, errors) = sample_handler_with(layer, Caps::CP27, &h.unit, 100);
            if cp26 == 400 {
                clean26.push(h.unit.as_str());
            }
            if cp27 == 400 {
                clean27.push(h.unit.as_str());
            }
            if cp27 != 400 {
                for key in rolled.keys() {
                    *census.entry(key.clone()).or_insert(0) += 1;
                }
                let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
                lines.push_str(&format!(
                    "SPELLCP27\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                    h.unit,
                    h.name,
                    h.line,
                    cp26,
                    cp27,
                    errors.len(),
                    errors.first(),
                    rolled.join(";")
                ));
            }
        }
        let added: Vec<&str> = clean27.iter().copied().filter(|u| !clean26.contains(u)).collect();
        let dropped: Vec<&str> = clean26.iter().copied().filter(|u| !clean27.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP27 clean26={} clean27={} added={added:?} dropped={dropped:?} census={}",
            clean26.len(),
            clean27.len(),
            census.join(" | ")
        );
        print!("{lines}");
    }

    /// FOUNDATION checkpoint 30: `targets allowed` reads every parent's `targType` from the CASC
    /// `UnitData.slk` column ([`crate::unit::BASE_TARGETED_AS_ROWS`]). `Hvwd` - the parent of every
    /// `H###` hero body - is the one the inline list had left out, which is why a cast at a hero body
    /// answered `target's targeted-as is unknown` and `H0BX`/`H0BY` stopped there.
    #[test]
    fn every_parent_answers_its_unit_data_targeted_as_word() {
        assert_eq!(crate::unit::BASE_TARGETED_AS_ROWS.len(), 16);
        assert_eq!(crate::unit::base_targeted_as("Hvwd"), Some("ground"));
        assert_eq!(crate::unit::base_targeted_as("hbla"), Some("structure"));
        assert_eq!(crate::unit::base_targeted_as("nope"), None);
        let map = MapData::global().expect("map");
        // The four bodies whose handlers cast at a world unit.
        for raw in ["H0BX", "H0BY", "H090", "h02U"] {
            assert!(map.spell_classes(raw).contains("targ:ground"), "{raw} {raw}");
        }
        // A type's own `utar` still wins over its parent's word, and may name two.
        assert!(map.spell_classes("h088").contains("targ:air") && map.spell_classes("h088").contains("targ:ground"));
        // The dummy types name `air` themselves.
        assert!(map.spell_classes("e068").contains("targ:air") && !map.spell_classes("e068").contains("targ:ground"));
    }

    /// FOUNDATION checkpoint 30: the bear-form pair `lXt`/`Fgt` add and remove in two consecutive
    /// statements. The add lands the row at level 1, the remove takes it away, and the body's own
    /// `uabi` row `A0V8` starts where the engine starts it (level 1), so the script's
    /// `IncUnitAbilityLevel` reaches the 2 its `==2` tests look for.
    #[test]
    fn the_bear_form_pair_adds_and_removes_a_row_on_a_body() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "H0BX", false);
        let unit_types = layer.unit_types();
        let max_level = layer.body_ability_levels.clone();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army");
        let mut ex = Exec { prog: &layer.prog };
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP30);
        fn level(host: &mut WorldHost, ex: &mut Exec, vm: &mut VmState, unit: u32, ability: i32) -> Value {
            host.native(ex, vm, "GetUnitAbilityLevel", &[Value::Handle(unit), Value::Int(ability)]).expect("level")
        }
        assert_eq!(level(&mut host, &mut ex, &mut vm, army, A0V2), Value::Int(0), "neither body's uabi names the pair");
        assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(army), Value::Int(A0V2)]).expect("add"), Value::Bool(true));
        assert_eq!(level(&mut host, &mut ex, &mut vm, army, A0V2), Value::Int(1));
        assert_eq!(host.native(&mut ex, &mut vm, "UnitRemoveAbility", &[Value::Handle(army), Value::Int(A0V2)]).expect("remove"), Value::Bool(true));
        assert_eq!(level(&mut host, &mut ex, &mut vm, army, A0V2), Value::Int(0), "the pair leaves the body as it was");
        // The second removal finds nothing to remove (common.j :18739 returns false then).
        assert_eq!(host.native(&mut ex, &mut vm, "UnitRemoveAbility", &[Value::Handle(army), Value::Int(A0V2)]).expect("remove"), Value::Bool(false));
        assert!(host.effects.iter().any(|e| matches!(e, Effect::Level { ability, level: 1, .. } if *ability == A0V2)));
        assert!(host.effects.iter().any(|e| matches!(e, Effect::Level { ability, level: 0, .. } if *ability == A0V2)));
        // `A0V8` is in `H0BX`'s own `uabi` (level 1), and the handler's increment makes it 2.
        assert_eq!(level(&mut host, &mut ex, &mut vm, army, A0V8), Value::Int(1));
        assert_eq!(host.native(&mut ex, &mut vm, "IncUnitAbilityLevel", &[Value::Handle(army), Value::Int(A0V8)]).expect("inc"), Value::Int(2));
        assert_eq!(level(&mut host, &mut ex, &mut vm, army, A0V8), Value::Int(2), "the branch `Fgt`/`lXt` test for");
        // `A0V9` is write-only; `SetUnitAbilityLevel` clamps to the row's `alev` 3.
        assert_eq!(
            host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(army), Value::Int(A0V9), Value::Int(9)]).expect("level"),
            Value::Int(3)
        );
        // Under the checkpoint-29 caps neither native answers at all.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP29);
        match host.native(&mut ex, &mut vm, "UnitRemoveAbility", &[Value::Handle(army), Value::Int(A0V2)]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("remove under the checkpoint-29 caps: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 30: an `AUin` point cast, the map's `dreadlordinferno` dummy. All 96 of
    /// the map's `AUin` rows set damage 0, impact delay 0 and a 0.01 s summon of `h0C5`, so what the
    /// cast does is stun every enemy body in its `aare` for `adur` (`ahdu` on a hero).
    #[test]
    fn an_inferno_point_cast_stuns_the_enemies_in_its_area() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut ex = Exec { prog: &layer.prog };
        let cast = layer.casts.get(&type_id("A0Q6")).expect("A0Q6").clone();
        assert_eq!((cast.kind, cast.order.as_str()), (CastKind::Inferno, "dreadlordinferno"));
        let lv = &cast.levels[0];
        assert_eq!((lv.data_a, lv.impact_delay, lv.area), (0.0, 0.0, 650.0));
        assert!((lv.dur - 1.6).abs() < 1e-6 && (lv.hero_dur - 0.32).abs() < 1e-6);
        assert_eq!(lv.summon, type_id("h0C5"));
        let lane = units.iter().find(|u| u.body == Body::Lane(0)).expect("lane");
        let (x, y) = (lane.x, lane.y);
        // `CreateUnitAtLoc(go,$65303638,...)`: a `Player(4)` dummy at the point, holding the row.
        let dummy = vm.new_unit(VmUnit {
            type_id: type_id("e068"),
            owner: 4,
            x,
            y,
            facing: 0.0,
            abilities: BTreeMap::from([(type_id("A0Q6"), 1)]),
            ..Default::default()
        });
        let args = [dummy, Value::Str(Arc::from("dreadlordinferno")), Value::Real(x), Value::Real(y)];
        let before = vm.handles.len();
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP30);
        assert_eq!(host.native(&mut ex, &mut vm, "IssuePointOrder", &args).expect("cast"), Value::Bool(true));
        // Both lane rows are inside 650 of the point and are enemies of `Player(4)`; the army is its
        // ally and the stage is out of range.
        let stuns: Vec<(u64, f64)> = host.effects.iter().filter_map(|e| match e {
            Effect::Buff { key, id: 0, buff, .. } if matches!(buff.kind, BuffKind::Stun) => Some((*key, buff.until - buff.from)),
            _ => None,
        }).collect();
        assert_eq!(stuns.len(), 2, "{stuns:?}");
        assert_eq!(stuns.iter().map(|(k, _)| *k).collect::<BTreeSet<_>>(), BTreeSet::from([lane_key(0, 1), lane_key(1, 2)]));
        assert!(stuns.iter().all(|(_, secs)| (*secs - 1.6).abs() < 1e-4));
        assert!(vm.handles.len() > before, "the row's `h0C5` summon");
        // Under the checkpoint-29 caps the cast is not answered.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP29);
        match host.native(&mut ex, &mut vm, "IssuePointOrder", &args) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("inferno under the checkpoint-29 caps: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 30 report: the same 400-dispatch sample under [`Caps::CP30`] next to
    /// [`Caps::CP29`], with the rollbacks that remain.
    ///
    /// ```text
    /// cargo test -p or-ordr-core --lib spell_cp30_report -- --ignored --nocapture
    /// ```
    ///
    /// The checkpoint-29 column is not checkpoint 29's 92: the ability tables are not behind a
    /// [`Caps`] field, so the 34 dummy types whose only ability is an `AUin` row open in both
    /// columns (see the [`SAMPLED_CLEAN`] note).
    #[test]
    #[ignore]
    fn spell_cp30_report() {
        let layer = layer_for_tests();
        let mut clean29: Vec<&str> = Vec::new();
        let mut clean30: Vec<&str> = Vec::new();
        let mut census: BTreeMap<String, u32> = BTreeMap::new();
        let mut lines = String::new();
        for h in layer.handlers.values() {
            let (cp29, _, _) = sample_handler_with(layer, Caps::CP29, &h.unit, 100);
            let (cp30, rolled, errors) = sample_handler_with(layer, Caps::CP30, &h.unit, 100);
            if cp29 == 400 {
                clean29.push(h.unit.as_str());
            }
            if cp30 == 400 {
                clean30.push(h.unit.as_str());
            }
            for key in rolled.keys() {
                *census.entry(key.clone()).or_insert(0) += 1;
            }
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            lines.push_str(&format!(
                "CP30\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                h.unit,
                h.name,
                h.line,
                cp29,
                cp30,
                errors.len(),
                errors.first(),
                rolled.join(";")
            ));
        }
        let added: Vec<&str> = clean30.iter().copied().filter(|u| !clean29.contains(u)).collect();
        let dropped: Vec<&str> = clean29.iter().copied().filter(|u| !clean30.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP30 clean29={} clean30={} added={added:?} dropped={dropped:?} census={}",
            clean29.len(),
            clean30.len(),
            census.join(" | ")
        );
        print!("{lines}");
    }

    /// FOUNDATION checkpoint 31: a body's own `Absk` row is what a `berserk` order casts. The map's
    /// shape is `UnitAddAbility(u,A0A1)` one statement before `IssueImmediateOrder(u,"berserk")`
    /// (`:58497-:58499`, and `:64824-:64830` in the same function's other branch), and the row's own
    /// numbers are the `bsk3` damage-taken increase for its `adur` seconds.
    #[test]
    fn a_berserk_order_lands_the_absks_damage_taken() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "H0BX", false);
        let unit_types = layer.unit_types();
        let max_level = layer.body_ability_levels.clone();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
        let mut ex = Exec { prog: &layer.prog };
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
        let order = || Value::Str(Arc::from("berserk"));
        // A body that does not carry an `Absk` row does not answer the order: the engine refuses a
        // cast for an ability the unit does not have (the rule `metamorphosis` already follows).
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), order()]).expect("no row"),
            Value::Bool(false)
        );
        assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(army), Value::Int(A0A1)]).expect("add"), Value::Bool(true));
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), order()]).expect("cast"),
            Value::Bool(true)
        );
        let landed: Vec<(i32, Buff)> = host
            .effects
            .iter()
            .filter_map(|e| match e {
                Effect::Buff { id, buff, .. } if matches!(buff.kind, BuffKind::Berserk { .. }) => Some((*id, *buff)),
                _ => None,
            })
            .collect();
        assert_eq!(landed.len(), 1, "{landed:?}");
        assert_eq!(landed[0].0, type_id("B06J"), "the row's own `abuf`");
        assert_eq!(landed[0].1.kind, BuffKind::Berserk { damage_taken: 0.1 }, "A0A1's `bsk3`");
        assert!((landed[0].1.until - landed[0].1.from - 300.0).abs() < 1e-6, "A0A1's `adur`");
        // Under the checkpoint-30 caps the cast is not answered at all.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP30);
        match host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), order()]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("berserk under the checkpoint-30 caps: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 31: `stop` is the engine's "stop current action"
    /// (`docs/engine-external-evidence.md` `engine-external:jassdoc-order-ids`, `Stop current action
    /// aka "stop", 851972`), so a dummy the port gave no movement order answers it and its recorded
    /// order is cleared. `Mko` (:20748) is the script's own use, the order at :20757: a player short
    /// of trait points has the unit's order cancelled.
    #[test]
    fn a_stop_order_cancels_the_order_and_nothing_else() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        SpellLayer::present(&mut vm, &units);
        let mut ex = Exec { prog: &layer.prog };
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
        let player = vm.player(4);
        let dummy = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)])
            .expect("dummy");
        let stop = || Value::Str(Arc::from("stop"));
        assert_eq!(host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[dummy.clone(), stop()]).expect("stop"), Value::Bool(true));
        assert!(host.effects.is_empty(), "a dummy's stop changes no number: {:?}", host.effects);
        // Under the checkpoint-30 caps it is still the refused base order.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP30);
        match host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[dummy, stop()]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("stop under the checkpoint-30 caps: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 31: the map's aura carrier is a `h0F5` dummy at a point, an `AOae` row
    /// written onto it and a `UnitApplyTimedLife` (`:23556-:23558` for `A0SK`), so the port keeps an
    /// area that expires with the dummy rather than a buff on whatever stood inside it then.
    #[test]
    fn an_aoae_row_on_a_timed_dummy_is_an_aura_area() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        SpellLayer::present(&mut vm, &units);
        let mut ex = Exec { prog: &layer.prog };
        let row = type_id("A0SK");
        let spec = *layer.auras.get(&row).expect("A0SK is an admitted dummy aura");
        assert_eq!(spec.radius, 800.0, "the row's own `aare`");
        assert!((spec.move_speed + 0.1).abs() < 1e-6 && spec.attack_speed == 0.0, "{spec:?}");
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
        let player = vm.player(4);
        let dummy = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
            .expect("carrier");
        assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(row)]).expect("aura row"), Value::Bool(true));
        assert_eq!(
            host.native(&mut ex, &mut vm, "UnitApplyTimedLife", &[dummy, Value::Int(type_id("Bwhe")), Value::Real(2.0)]).expect("timed life"),
            Value::Null
        );
        host.collect_auras(&vm).expect("auras");
        let sources: Vec<AuraSource> = host
            .effects
            .iter()
            .filter_map(|e| match e {
                Effect::Aura { source, .. } => Some(*source),
                _ => None,
            })
            .collect();
        assert_eq!(sources.len(), 1, "{sources:?}");
        assert_eq!((sources[0].x, sources[0].y, sources[0].radius), (100.0, 50.0, 800.0));
        assert!(sources[0].covers(300.0, 50.0, 1.0) && !sources[0].covers(1000.0, 50.0, 1.0), "the row's radius");
        assert!(sources[0].active(1.9) && !sources[0].active(2.1), "the dummy's timed life");
    }

    /// FOUNDATION checkpoint 31: the three unit types whose whole kit is one admitted aura row are
    /// dummies the port can place (`e03Y` `A045`, `e00K` `A089`, `e03U` `A0J0`). A type that also
    /// carries an unmodelled row stays out - `e03D`'s `A0GU` is an `AHad` armour aura, and
    /// `e0AE`'s `A0VM` is a friendly `AOae` buff aura, neither of which this model carries.
    #[test]
    fn a_unit_whose_kit_is_one_aura_row_is_a_dummy_the_port_places() {
        let map = MapData::global().expect("map");
        let kits = map.spell_dummy_kits();
        assert_eq!(kits.get(&type_id("e03Y")), Some(&vec![type_id("A045")]));
        assert_eq!(kits.get(&type_id("e00K")), Some(&vec![type_id("A089")]));
        assert_eq!(kits.get(&type_id("e03U")), Some(&vec![type_id("A0J0")]));
        for refused in ["e03D", "e0AE", "e05Q"] {
            assert!(!kits.contains_key(&type_id(refused)), "{refused}");
        }
        assert!(!map.dummy_auras.contains_key(&type_id("A0VM")), "a friendly buff aura");
        assert!(!map.dummy_auras.contains_key(&type_id("A0GN")), "an `AHad` armour aura");
    }

    /// FOUNDATION checkpoint 32: `IsUnitInRangeLoc(u, loc, d)` is true when the unit's origin is
    /// within `d` **plus the unit's own collision size** of the location, so the same point is in
    /// range for a 15-radius body and out of range for a zero-radius projectile dummy. The radius is
    /// the type's own `ucol` (a body: 15), `0` for the `ewsp`-child dummies the script chases, and
    /// the parent's `UnitBalance.slk` `collision` when the row writes none (`hfoo` 31).
    #[test]
    fn the_range_native_adds_the_units_own_collision_size() {
        let layer = layer_for_tests();
        let map = MapData::global().expect("map");
        assert_eq!(map.spell_collision("e032"), Some(0.0), "the projectile dummy the 60-unit test chases");
        assert_eq!(map.spell_collision("e01J"), Some(0.0));
        assert_eq!(map.spell_collision("h0A1"), Some(15.0), "a body's own `ucol`");
        // `h0C8` is one of the 22 types whose row leaves `ucol` alone: its parent's `collision`.
        assert_eq!(map.spell_collision("h0C8"), Some(32.0), "a `hrif` child with no `ucol`");
        // An in-place entry (`hpea`'s parent is itself) whose standard row is not one of the 16
        // bases the map's own types derive from has no row here: the read rolls back rather than
        // guessing the standard unit's collision.
        assert_eq!(map.spell_collision("hpea"), None, "an in-place entry off the 16 bases");
        assert_eq!(map.spell_collision("zzzz"), None, "a type with no row and no known parent");

        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let wide = vm.new_unit(VmUnit { type_id: type_id("h0A1"), owner: 4, x: 0.0, y: 0.0, facing: 0.0, ..Default::default() });
        let narrow = vm.new_unit(VmUnit { type_id: type_id("e032"), owner: 4, x: 0.0, y: 0.0, facing: 0.0, ..Default::default() });
        let unknown = vm.new_unit(VmUnit { type_id: type_id("zzzz"), owner: 4, x: 0.0, y: 0.0, facing: 0.0, ..Default::default() });
        let near = Value::Handle(vm.alloc(HandleObj::Location(74.0, 0.0)));
        let edge = Value::Handle(vm.alloc(HandleObj::Location(76.0, 0.0)));
        let mut ex = Exec { prog: &layer.prog };
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP32);
        let range = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, unit: &Value, loc: &Value| {
            host.native(ex, vm, "IsUnitInRangeLoc", &[unit.clone(), loc.clone(), Value::Real(60.0)])
        };
        // 74 <= 60 + 15, and 76 > 75: the collision term is the difference between the two bodies.
        assert_eq!(range(&mut host, &mut vm, &mut ex, &wide, &near).expect("74 within 75"), Value::Bool(true));
        assert_eq!(range(&mut host, &mut vm, &mut ex, &wide, &edge).expect("76 past 75"), Value::Bool(false));
        assert_eq!(range(&mut host, &mut vm, &mut ex, &narrow, &near).expect("74 past 60"), Value::Bool(false));
        match range(&mut host, &mut vm, &mut ex, &unknown, &near) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("no collision size"), "{why}"),
            other => panic!("a type with no radius: {other:?}"),
        }
        // FOUNDATION checkpoint 33: a null location is the map origin, the same reading every
        // other location native gives it. The wide body stands at (0,0), so the origin test is true.
        assert_eq!(range(&mut host, &mut vm, &mut ex, &wide, &Value::Null).expect("the origin"), Value::Bool(true));
        // Under the checkpoint-31 caps the native is not answered at all.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
        match range(&mut host, &mut vm, &mut ex, &wide, &near) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("IsUnitInRangeLoc under the checkpoint-31 caps: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 32: `GetHeroStr/Agi/Int(u, true)` answers the base attribute because
    /// this map holds no attribute-bonus source at all.
    ///
    /// The three sources the engine's `includeBonuses` reads are pinned empty here over the map's
    /// own files: no `war3map.w3a` row derives from an attribute-bonus base (`AIam`/`AIsm`/`AIi*`/
    /// `Aamk`), no `war3map.w3t` item sets an attribute field (`Istr`/`Iagi`/`Iint`), and the script
    /// calls none of `SetHeroStr`/`SetHeroAgi`/`SetHeroInt`. An attribute item or skill added later
    /// would need its own term here.
    ///
    /// `ModifyHeroStat` is **not** a bonus source: its 24 sites (8 x the three stats) either set a
    /// unit's three attributes to another hero's (`bj_MODIFYMETHOD_SET`: `:13154-:13156`,
    /// `:21883-:21885`, `:28833`, `:37956`, `:53974`, `:70069`, `:76881`) or add ten
    /// (`:5402-:5404`, `AIF`), and both forms of the reads see a base-attribute change.
    #[test]
    fn no_source_in_the_map_adds_a_hero_attribute_bonus() {
        let map = MapData::global().expect("map");
        for call in ["SetHeroStr(", "SetHeroAgi(", "SetHeroInt("] {
            assert_eq!(map.script.matches(call).count(), 0, "{call}");
        }
        assert_eq!(map.script.matches("ModifyHeroStat(").count(), 24, "the base-attribute writes");
        let Some(unpack) = unpack_dir() else {
            eprintln!("SKIP no_source_in_the_map_adds_a_hero_attribute_bonus: unpack missing");
            return;
        };
        let abilities = crate::objects::parse_w3a(&std::fs::read(unpack.join("war3map.w3a")).expect("w3a")).expect("w3a");
        const ATTRIBUTE_BASES: &[&str] = &[
            "AIa1", "AIa3", "AIa4", "AIa6", "AIam", "AIaz", "AIgm", "AIi1", "AIi3", "AIi4", "AIi6",
            "AIim", "AInm", "AIs1", "AIs3", "AIs4", "AIs6", "AIsm", "AItm", "Aamk",
        ];
        let bonus_rows: Vec<&str> = abilities
            .entries
            .iter()
            .filter(|entry| ATTRIBUTE_BASES.contains(&entry.original.as_str()))
            .map(|entry| entry.new_id.as_str())
            .collect();
        assert!(bonus_rows.is_empty(), "attribute-bonus rows in w3a: {bonus_rows:?}");
        let items = crate::objects::parse_w3t(&std::fs::read(unpack.join("war3map.w3t")).expect("w3t")).expect("w3t");
        let attribute_fields = ["Istr", "Iagi", "Iint", "istr", "iagi", "iint", "str", "agi", "int"];
        let items_with_attributes: Vec<&str> = items
            .entries
            .iter()
            .filter(|entry| attribute_fields.iter().any(|field| entry.fields.contains_key(*field)))
            .map(|entry| entry.new_id.as_str())
            .collect();
        assert!(items_with_attributes.is_empty(), "items with an attribute field: {items_with_attributes:?}");
        // Every one of the 15 items derives from the charge-counter `soul` row.
        assert!(items.entries.iter().all(|entry| entry.original == "soul"), "an item off another base");
    }

    /// FOUNDATION checkpoint 32: the bonus form answers the base value (the map has no bonus
    /// source), the reading body must still be a hero, and the checkpoint-31 caps keep refusing it.
    #[test]
    fn hero_stat_bonus_reads_answer_the_base_and_only_under_the_new_caps() {
        let layer = layer_for_tests();
        // `H09E` is a hero type, so the sample's attacker carries hero state.
        let units = sample_world(layer, "H09E", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = Value::Handle(handles[&body_key(Body::Army(1))].handle().expect("army handle"));
        let plain = Value::Handle(handles[&lane_key(0, 1)].handle().expect("lane handle"));
        let mut ex = Exec { prog: &layer.prog };
        let base = units.iter().find(|u| matches!(u.body, Body::Army(_))).and_then(|u| u.hero).expect("hero state");
        let read = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, name: &str, unit: &Value, bonus: bool| {
            host.native(ex, vm, name, &[unit.clone(), Value::Bool(bonus)])
        };
        for (name, index) in [("GetHeroStr", 0usize), ("GetHeroAgi", 1), ("GetHeroInt", 2)] {
            let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP32);
            assert_eq!(read(&mut host, &mut vm, &mut ex, name, &army, true).expect("with bonuses"), Value::Int(base.1[index] as i32));
            assert_eq!(read(&mut host, &mut vm, &mut ex, name, &army, false).expect("without"), Value::Int(base.1[index] as i32));
            // A body with no hero state still refuses both forms.
            match read(&mut host, &mut vm, &mut ex, name, &plain, true) {
                Err(VmError::Unsupported(why)) => assert!(why.contains("without hero state"), "{why}"),
                other => panic!("{name} of a lane row: {other:?}"),
            }
            let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
            match read(&mut host, &mut vm, &mut ex, name, &army, true) {
                Err(VmError::Unsupported(why)) => assert!(why.contains("with bonuses"), "{why}"),
                other => panic!("{name} with bonuses under the checkpoint-31 caps: {other:?}"),
            }
        }
    }

    /// FOUNDATION checkpoint 32: `e01J` (`A0MN` `AHtb` + `A0TP` `AUcs`) is a dummy the port can
    /// place - eight of its ten handler sites only scale, float and time-limit it - and the one thing
    /// it can be ordered to do, `carrionswarm`, is refused rather than answered `false` (the wave's
    /// 6000 damage must not be dropped silently). A type whose kit carries a passive row stays out:
    /// `e099`'s `A0ZQ` is an `AId1` armour bonus, `h07G`'s `A090` an `Aimp`.
    #[test]
    fn a_dummy_carrying_an_order_only_active_is_placed_but_its_cast_is_refused() {
        let layer = layer_for_tests();
        let map = MapData::global().expect("map");
        let kits = map.spell_order_only_kits();
        // FOUNDATION checkpoint 35: `e01J`'s two rows are both castable bases now (`A0MN` an `AHtb`
        // stun, `A0TP` an `AUcs` wave), so the type is admitted by the *castable* kit table instead
        // - the same creation, one table over - and no order-only row is left in it.
        assert_eq!(map.spell_dummy_kits().get(&type_id("e01J")), Some(&vec![type_id("A0MN"), type_id("A0TP")]));
        assert!(!kits.contains_key(&type_id("e01J")), "both of e01J's rows are castable bases now");
        assert_eq!(kits.get(&type_id("e0HU")), None, "e0HU's A0SI is an AUcs row");
        for refused in ["e099", "h07G", "h06N", "e03T", "e051"] {
            assert!(!kits.contains_key(&type_id(refused)), "{refused}");
        }
        assert_eq!(map.order_only_rows.get(&type_id("A0TP")).map(String::as_str), Some("carrionswarm"));
        assert_eq!(map.order_only_rows.get(&type_id("A0MN")).map(String::as_str), Some("thunderbolt"));

        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        SpellLayer::present(&mut vm, &units);
        let mut ex = Exec { prog: &layer.prog };
        let player = vm.player(4);
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP32);
        let dummy = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("e01J")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
            .expect("the carrier is placed");
        let point = Value::Handle(vm.alloc(HandleObj::Location(100.0, 50.0)));
        match host.native(&mut ex, &mut vm, "IssuePointOrder", &[dummy.clone(), Value::Str(Arc::from("carrionswarm")), point.clone()]) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
            other => panic!("carrionswarm: {other:?}"),
        }
        match host.native(&mut ex, &mut vm, "IssuePointOrder", &[dummy.clone(), Value::Str(Arc::from("thunderbolt")), point]) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
            other => panic!("thunderbolt: {other:?}"),
        }
        // Under the checkpoint-31 caps the order is the pre-checkpoint-32 rollback (the cap is what
        // makes the two bases answerable), and the type is still placed - its kit is two castable
        // rows, which is the checkpoint-17 table that was never behind a `Caps` field (the shape the
        // checkpoint-30 `AUin` rows had).
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
        let dummy = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e01J")), Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)])
            .expect("a kit of castable rows is the checkpoint-17 admission");
        for order in ["carrionswarm", "thunderbolt"] {
            match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from(order)), Value::Null]) {
                Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{order}: {why}"),
                other => panic!("{order} under the checkpoint-31 caps: {other:?}"),
            }
        }
    }

    /// FOUNDATION checkpoint 33: `GetPlayerState`/`SetPlayerState` own the two money counters of a
    /// player's purse, refuse every other `playerstate`, and roll back like any other write.
    ///
    /// The store is the VM's (`VmState::player_states`): a counter nothing wrote reads 0, a write is
    /// what a later read answers, and a rolled-back dispatch leaves the store as it was. The two ids
    /// are common.j's (`:3366` `PLAYER_STATE_RESOURCE_GOLD = ConvertPlayerState(1)`, `:3371`
    /// `.._LUMBER = 2`); `PLAYER_STATE_RESOURCE_FOOD_USED` (`:3386`, `ConvertPlayerState(5)`) is the
    /// engine's own count of a player's units, not a script counter, and keeps refusing.
    #[test]
    fn the_player_state_pair_owns_the_two_money_counters() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut ex = Exec { prog: &layer.prog };
        let player = vm.player(4);
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP33);
        let read = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, state: i32| {
            host.native(ex, vm, "GetPlayerState", &[vm.player(4), Value::Int(state)])
        };
        let write = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, state: i32, value: i32| {
            host.native(ex, vm, "SetPlayerState", &[vm.player(4), Value::Int(state), Value::Int(value)])
        };
        assert_eq!(read(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_GOLD).expect("unwritten"), Value::Int(0));
        assert_eq!(write(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_GOLD, 500).expect("write"), Value::Null);
        assert_eq!(read(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_GOLD).expect("gold"), Value::Int(500));
        assert_eq!(write(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_LUMBER, 7).expect("write"), Value::Null);
        assert_eq!(read(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_LUMBER).expect("lumber"), Value::Int(7));
        // The write is carried to the episode, which owns `Player(0)`'s purse.
        assert!(host.effects.contains(&Effect::PlayerState { player: 4, state: PLAYER_STATE_RESOURCE_GOLD, value: 500 }), "{:?}", host.effects);
        // Any other state is refused on both sides, with the number in the reason.
        const FOOD_USED: i32 = 5;
        match read(&mut host, &mut vm, &mut ex, FOOD_USED) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("state 5"), "{why}"),
            other => panic!("GetPlayerState of food used: {other:?}"),
        }
        match write(&mut host, &mut vm, &mut ex, FOOD_USED, 3) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("state 5"), "{why}"),
            other => panic!("SetPlayerState of food used: {other:?}"),
        }
        // A rolled-back dispatch leaves the purse as it was.
        vm.begin();
        assert_eq!(write(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_GOLD, 900).expect("write"), Value::Null);
        vm.rollback();
        assert_eq!(read(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_GOLD).expect("gold"), Value::Int(500));
        // Under the checkpoint-32 caps neither native is answered.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP32);
        for name in CP33_NATIVES {
            match host.native(&mut ex, &mut vm, name, &[player.clone(), Value::Int(PLAYER_STATE_RESOURCE_GOLD)]) {
                Err(VmError::Unsupported(_)) => {}
                other => panic!("{name} under the checkpoint-32 caps: {other:?}"),
            }
        }
    }

    /// FOUNDATION checkpoint 33: a null location reads as the map origin - `GetLocationX`/
    /// `GetLocationY` answer 0 - and `GetUnitLoc` of a null unit answers a null location, which is
    /// what the map's machine stores hold when their slot was never written.
    #[test]
    fn a_null_location_reads_as_the_map_origin() {
        let prog = Program::parse(&[(
            "t.j",
            "globals\n    location p = null\nendglobals\nfunction f takes nothing returns real\n    return GetLocationX(p) + GetLocationY(p) * 2.\nendfunction\n",
        )])
        .expect("program");
        let mut vm = VmState::new(&prog);
        let mut host = InitHost { natives: BTreeMap::new() };
        let mut ex = Exec { prog: &prog };
        prog.init_globals(&mut host, &mut vm).expect("globals");
        let f = prog.func("f").expect("f");
        assert_eq!(ex.call(&mut host, &mut vm, f, vec![]).expect("null reads"), Value::Real(0.0));

        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut ex = Exec { prog: &layer.prog };
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP33);
        // The position of a null unit is a null location (Hive 274152), not a fault.
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitLoc", &[Value::Null]).expect("null unit"), Value::Null);
    }

    /// FOUNDATION checkpoint 36: a creation at a location handle that holds no object. The engine
    /// keeps the unit and puts it at the map's centre (Hive 352045: "when you attempt to create a Unit
    /// at a Point that doesn't exist ... it'll instead default to the center of the map. This is a
    /// safety precaution that ensures that you always Create the unit"), so the dummy exists at the
    /// same origin a null location reads as (checkpoint 33). Under the checkpoint-35 caps the call
    /// keeps its refusal.
    #[test]
    fn a_null_location_still_creates_the_dummy() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut ex = Exec { prog: &layer.prog };
        let player = vm.player(6);
        let args = [player.clone(), Value::Int(type_id("e01J")), Value::Null, Value::Real(270.0)];
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
        match host.native(&mut ex, &mut vm, "CreateUnitAtLoc", &args) {
            Err(VmError::Unsupported(name)) => assert_eq!(name, "CreateUnitAtLoc of a null location"),
            other => panic!("a null creation under the checkpoint-35 caps: {other:?}"),
        }
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
        let handle = host.native(&mut ex, &mut vm, "CreateUnitAtLoc", &args).expect("null creation");
        let dummy = vm.unit(&handle).expect("the dummy exists");
        assert_eq!((dummy.x, dummy.y, dummy.facing), (0.0, 0.0, 270.0));
        assert_eq!(dummy.type_id, type_id("e01J"));
        assert_eq!(dummy.owner, 6);
        // A location that holds a point is unchanged: the dummy lands where the point is.
        let point = vm.alloc(HandleObj::Location(-6768.0, -5072.0));
        let args = [player, Value::Int(type_id("e01J")), Value::Handle(point), Value::Real(90.0)];
        let handle = host.native(&mut ex, &mut vm, "CreateUnitAtLoc", &args).expect("a real point");
        let dummy = vm.unit(&handle).expect("the dummy exists");
        assert_eq!((dummy.x, dummy.y, dummy.facing), (-6768.0, -5072.0, 90.0));
    }

    /// FOUNDATION checkpoint 36: `ShowUnit` of a world body. The map pauses a body and hides it while
    /// a spell's animation owns it (`:54367`-`:54368`), and the port has no visibility state to switch
    /// and no site that reads one back, so the call is accepted and stores nothing - the shape
    /// checkpoint 29's body pause took. A kill or a removal of a body still refuses.
    #[test]
    fn a_body_show_is_accepted_and_the_kill_still_refuses() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        let mut ex = Exec { prog: &layer.prog };
        let args = [Value::Handle(lane), Value::Bool(false)];
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
        match host.native(&mut ex, &mut vm, "ShowUnit", &args) {
            Err(VmError::Unsupported(name)) => assert_eq!(name, "ShowUnit of a world unit"),
            other => panic!("a body's hide under the checkpoint-35 caps: {other:?}"),
        }
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
        assert_eq!(host.native(&mut ex, &mut vm, "ShowUnit", &args).expect("hide"), Value::Null);
        assert_eq!(host.native(&mut ex, &mut vm, "ShowUnit", &[Value::Handle(lane), Value::Bool(true)]).expect("show"), Value::Null);
        assert!(host.effects.is_empty(), "a show stores nothing: {:?}", host.effects);
        // The body's death stays unmodelled.
        for name in ["KillUnit", "RemoveUnit"] {
            match host.native(&mut ex, &mut vm, name, &[Value::Handle(lane)]) {
                Err(VmError::Unsupported(message)) => assert_eq!(message, format!("{name} of a world unit")),
                other => panic!("{name} of a body: {other:?}"),
            }
        }
    }

    /// FOUNDATION checkpoint 36: a facing written to a world body is answered for the rest of the
    /// dispatch and carried to the episode, exactly as checkpoint 28 carries a body's prop window.
    /// Under the checkpoint-35 caps the write keeps its refusal.
    #[test]
    fn a_body_facing_write_is_read_back_and_carried() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        let key = lane_key(0, 1);
        let mut ex = Exec { prog: &layer.prog };
        let args = [Value::Handle(lane), Value::Real(137.0), Value::Real(0.5)];
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
        match host.native(&mut ex, &mut vm, "SetUnitFacingTimed", &args) {
            Err(VmError::Unsupported(name)) => assert_eq!(name, "SetUnitFacingTimed of a world unit"),
            other => panic!("a body's facing under the checkpoint-35 caps: {other:?}"),
        }
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
        assert_eq!(host.native(&mut ex, &mut vm, "SetUnitFacingTimed", &args).expect("turn"), Value::Null);
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitFacing", &[Value::Handle(lane)]).expect("facing"),
            Value::Real(137.0)
        );
        assert_eq!(host.effects, [Effect::Facing { target: Body::Lane(0), key, value: 137.0 }]);
        // Another body is untouched: it keeps the facing the sample world gave it.
        let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitFacing", &[Value::Handle(stage)]).expect("stage facing"), Value::Real(0.0));
        // A script dummy's write is the VM's own, unchanged by this checkpoint.
        let dummy = vm.new_unit(VmUnit { type_id: type_id("e01J"), owner: 6, ..Default::default() });
        host.native(&mut ex, &mut vm, "SetUnitFacing", &[dummy.clone(), Value::Real(20.0)]).expect("dummy turn");
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitFacing", &[dummy]).expect("dummy facing"), Value::Real(20.0));
    }

    /// FOUNDATION checkpoint 37: `SetUnitX`/`SetUnitY` of an **army body**. The write is real motion
    /// (`cFo` :37719 steps the attacker 200 units behind its target), so it lands on the body's own
    /// coordinate and comes back as [`Effect::Position`]; a lane row's one-number track and the
    /// stage's fixed point keep refusing. Under the checkpoint-36 caps every body still refuses.
    #[test]
    fn an_army_body_is_moved_where_the_script_puts_it() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army_key = body_key(Body::Army(1));
        let army = handles[&army_key].handle().expect("army handle");
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
        let (x0, y0) = (units[0].x, units[0].y);
        let mut ex = Exec { prog: &layer.prog };
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
        match host.native(&mut ex, &mut vm, "SetUnitX", &[Value::Handle(army), Value::Real(-300.0)]) {
            Err(VmError::Unsupported(name)) => assert_eq!(name, "SetUnitX on a world unit"),
            other => panic!("a body's move under the checkpoint-36 caps: {other:?}"),
        }
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP37);
        host.native(&mut ex, &mut vm, "SetUnitX", &[Value::Handle(army), Value::Real(-300.0)]).expect("move x");
        host.native(&mut ex, &mut vm, "SetUnitY", &[Value::Handle(army), Value::Real(47.0)]).expect("move y");
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitX", &[Value::Handle(army)]).expect("x"), Value::Real(-300.0));
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitY", &[Value::Handle(army)]).expect("y"), Value::Real(47.0));
        assert_eq!(
            host.effects,
            [
                Effect::Position { target: Body::Army(1), key: army_key, x: -300.0, y: y0 },
                Effect::Position { target: Body::Army(1), key: army_key, x: -300.0, y: 47.0 },
            ]
        );
        let _ = x0;
        // A lane row walks a one-number track and the stage stands at the layer's own point: both
        // keep refusing, and each refusal names the body so a later census can tell them apart.
        for (handle, what) in [(lane, "lane"), (stage, "stage")] {
            match host.native(&mut ex, &mut vm, "SetUnitY", &[Value::Handle(handle), Value::Real(1.0)]) {
                Err(VmError::Unsupported(message)) => assert_eq!(message, format!("SetUnitY on a {what} body")),
                other => panic!("a {what} body's move: {other:?}"),
            }
        }
        // A script dummy is the VM's own unit, unchanged by this checkpoint.
        let dummy = vm.new_unit(VmUnit { type_id: type_id("e01J"), owner: 6, ..Default::default() });
        host.native(&mut ex, &mut vm, "SetUnitX", &[dummy.clone(), Value::Real(11.0)]).expect("dummy move");
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitX", &[dummy]).expect("dummy x"), Value::Real(11.0));
    }

    /// FOUNDATION checkpoint 37: `BlzSetUnitFacingEx` - "Same as `SetUnitFacing`, but turns the unit
    /// around immediately" (common.j :28738, note at :16945) - on a world body, and the
    /// `SetUnitLookAt`/`ResetUnitLookAt` pair that carries no number at all.
    #[test]
    fn a_body_turns_without_the_turn_animation_and_a_bone_look_stores_nothing() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        let key = lane_key(0, 1);
        let mut ex = Exec { prog: &layer.prog };
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
        let turn = [Value::Handle(lane), Value::Real(251.0)];
        match host.native(&mut ex, &mut vm, "BlzSetUnitFacingEx", &turn) {
            Err(VmError::Unsupported(name)) => assert_eq!(name, "BlzSetUnitFacingEx"),
            other => panic!("the immediate turn under the checkpoint-36 caps: {other:?}"),
        }
        let look = [
            Value::Handle(lane),
            Value::Str("bone_head".into()),
            Value::Handle(lane),
            Value::Real(100.0),
            Value::Real(0.0),
            Value::Real(0.0),
        ];
        for name in ["SetUnitLookAt", "ResetUnitLookAt"] {
            match host.native(&mut ex, &mut vm, name, &look) {
                Err(VmError::Unsupported(native)) => assert_eq!(native, name),
                other => panic!("{name} under the checkpoint-36 caps: {other:?}"),
            }
        }
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP37);
        assert_eq!(host.native(&mut ex, &mut vm, "BlzSetUnitFacingEx", &turn).expect("turn"), Value::Null);
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitFacing", &[Value::Handle(lane)]).expect("facing"), Value::Real(251.0));
        assert_eq!(host.effects, [Effect::Facing { target: Body::Lane(0), key, value: 251.0 }]);
        for name in ["SetUnitLookAt", "ResetUnitLookAt"] {
            assert_eq!(host.native(&mut ex, &mut vm, name, &look).expect(name), Value::Null);
        }
        assert_eq!(host.effects.len(), 1, "a bone look stores nothing: {:?}", host.effects);
    }

    /// FOUNDATION checkpoint 37: the ladder rows `lEt` (`:9947`), `HEt` (`:12233`) and `OUt`
    /// (`:8512`) stack on a world body are levels the port keeps, and their numbers are map data -
    /// `Idef` per level for `A04N`/`A04O`/`A04P`, `isr2` for `A04R`, and the `Aegr` columns for
    /// `A04Q`. Under the checkpoint-36 caps every one of them still refuses.
    #[test]
    fn a_lane_rows_stack_rows_are_levels_the_damage_model_reads() {
        let layer = layer_for_tests();
        let map = MapData::global().expect("map");
        // The rows' own numbers, from `war3map.w3a`: 0 at level 1, then the ladder.
        assert_eq!(map.ladder_armor(A04N, 0), 0.0);
        assert_eq!(map.ladder_armor(A04N, 1), 0.0);
        assert_eq!(map.ladder_armor(A04N, 2), -3.0);
        assert_eq!(map.ladder_armor(A04N, 11), -30.0);
        assert_eq!(map.ladder_armor(A04O, 2), -70.0);
        assert_eq!(map.ladder_armor(A04O, 11), -115.0);
        assert_eq!(map.ladder_armor(A04P, 2), -1.0);
        assert_eq!(map.ladder_armor(A04P, 41), -40.0);
        assert_eq!(map.a04r_taken(1), 0.0);
        assert_eq!(map.a04r_taken(26), -0.25);
        // `A04Q`'s columns: `Def1` is 1.0 at every level, `Def5` ramps 0.75 -> 1.15 over the 41 rows.
        assert_eq!(crate::story::a04q_damage_scale(1, crate::story::IncomingAttack::Piercing), 1.0);
        assert_eq!(crate::story::a04q_magic_taken(1), 0.75);
        assert_eq!(crate::story::a04q_magic_taken(41), f64::from(1.15f32));
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = layer.body_ability_levels.clone();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
        let key = lane_key(0, 1);
        let mut ex = Exec { prog: &layer.prog };
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
        match host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(lane), Value::Int(A04N)]) {
            Err(VmError::Unsupported(name)) => assert_eq!(name, format!("UnitAddAbility {} on a world unit", rawcode(A04N))),
            other => panic!("an `A04N` write under the checkpoint-36 caps: {other:?}"),
        }
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP37);
        assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(lane), Value::Int(A04N)]).expect("add"), Value::Bool(true));
        // `lEt`: add at level 1, then `SetUnitAbilityLevel(current + 1)` = 2.
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitAbilityLevel", &[Value::Handle(lane), Value::Int(A04N)]).expect("level"), Value::Int(1));
        host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(lane), Value::Int(A04N), Value::Int(2)]).expect("stack");
        host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(lane), Value::Int(A04Q), Value::Int(3)]).expect("absent row");
        assert_eq!(
            host.effects,
            [
                Effect::Level { target: Body::Lane(0), key, ability: A04N, level: 1 },
                Effect::Level { target: Body::Lane(0), key, ability: A04N, level: 2 },
            ],
            "a level write to a row the row does not carry is the engine's 0"
        );
        // `A04Q` at level 1 then 2 - the `OUt` shape.
        assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(lane), Value::Int(A04Q)]).expect("add a04q"), Value::Bool(true));
        assert_eq!(host.effects.last(), Some(&Effect::Level { target: Body::Lane(0), key, ability: A04Q, level: 1 }));
        // The level clamps to the row's `alev` (`A04N` 11, `A04Q` 41).
        assert_eq!(max_level.get(&A04N), Some(&11));
        assert_eq!(max_level.get(&A04O), Some(&11));
    }

    /// FOUNDATION checkpoint 36: the premise behind answering `ShowUnit` of a world body with nothing
    /// stored - the script has no reader of a unit's visibility at all.
    #[test]
    fn no_site_reads_a_units_visibility() {
        let script = &MapData::global().expect("map").script;
        for native in ["IsUnitHidden", "IsUnitVisible", "IsUnitDetected", "IsUnitFogged", "IsVisibleToPlayer"] {
            assert_eq!(script.matches(native).count(), 0, "{native}");
        }
        // The hides the census hits are the body's own phase machines (`:54368` hides the body and
        // `:54392` shows it again), which is what makes the call answerable with nothing stored.
        assert!(script.lines().nth(54367).expect("line").contains("ShowUnit(LoadUnitHandle(KR,0,as*$1f4),false)"));
        assert!(script.lines().nth(54391).expect("line").contains("ShowUnit(LoadUnitHandle(KR,0,as*$1f4),true)"));
    }

    /// FOUNDATION checkpoint 33: a runtime `UnitAddAbility` of an order-only row on a script dummy
    /// is admitted (`jko` :21551-:21555, `DJF` :18186-:18188), and every order that names the row is
    /// still refused rather than answered `false`.
    #[test]
    fn a_dummy_takes_an_order_only_row_and_its_order_stays_refused() {
        let layer = layer_for_tests();
        assert_eq!(layer.order_only_rows.get(&type_id("A0PW")).map(String::as_str), Some("innerfire"));
        assert_eq!(layer.order_only_rows.get(&type_id("A0PU")).map(String::as_str), Some("rejuvination"));
        assert_eq!(layer.order_only_rows.get(&type_id("A0TP")).map(String::as_str), Some("carrionswarm"));
        // The map defines no `A0ZZ` row at all: it stays out, so its write keeps refusing.
        assert!(!layer.order_only_rows.contains_key(&type_id("A0ZZ")));

        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut ex = Exec { prog: &layer.prog };
        let player = vm.player(4);
        let handles = SpellLayer::present(&mut vm, &units);
        let target = Value::Handle(handles[&body_key(Body::Army(1))].handle().expect("army handle"));
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP33);
        // `jko` :21550 creates the per-player helper `h068` (an `hrif` child, `uaen` 0, `uabi`
        // `Aloc,Avul`): inert, so the creation is admitted.
        let dummy = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h068")), Value::Real(-9440.0), Value::Real(4488.0), Value::Real(0.0)])
            .expect("h068 is placed");
        for row in ["A0PW", "A0PU"] {
            assert_eq!(
                host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id(row))]).expect(row),
                Value::Bool(true),
                "{row}"
            );
            assert_eq!(
                host.native(&mut ex, &mut vm, "GetUnitAbilityLevel", &[dummy.clone(), Value::Int(type_id(row))]).expect(row),
                Value::Int(1),
                "{row} reads back"
            );
        }
        // `A0ZZ` has no row in this map: the write is not admitted.
        match host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A0ZZ"))]) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("A0ZZ on a dummy"), "{why}"),
            other => panic!("A0ZZ: {other:?}"),
        }
        // The order each row exists for is refused, not answered false.
        for order in ["innerfire", "rejuvination"] {
            match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from(order)), target.clone()]) {
                Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{order}: {why}"),
                other => panic!("{order}: {other:?}"),
            }
        }
        // Under the checkpoint-32 caps the write is refused.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP32);
        let dummy = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h068")), Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)])
            .expect("h068");
        match host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy, Value::Int(type_id("A0PW"))]) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("A0PW on a dummy"), "{why}"),
            other => panic!("A0PW under the checkpoint-32 caps: {other:?}"),
        }
    }

    /// FOUNDATION checkpoint 35: the tech pair answers the player's levels in the map's own
    /// `war3map.w3q` upgrades - `GetPlayerTechCount` the level ("0 if the player has not researched
    /// the upgrade at all", common.j :19703), `GetPlayerTechResearched` the same lookup as a boolean
    /// (Blizzard.j `InitSummonableCaps` uses it as "has this upgrade"; `open-realm`'s `t_jass_map.c`
    /// asserts the pair over one store, level 2 true and level 0 false) - and a write is what a later
    /// read answers, journaled like every other write.
    #[test]
    fn the_tech_pair_answers_a_players_upgrade_levels() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", false);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut ex = Exec { prog: &layer.prog };
        let player = vm.player(4);
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
        let id = type_id("R00R");
        let count = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, p: Value, specific: bool, id: i32| {
            host.native(ex, vm, "GetPlayerTechCount", &[p, Value::Int(id), Value::Bool(specific)])
        };
        let researched = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, p: Value, specific: bool, id: i32| {
            host.native(ex, vm, "GetPlayerTechResearched", &[p, Value::Int(id), Value::Bool(specific)])
        };
        let write = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, p: Value, id: i32, level: i32| {
            host.native(ex, vm, "SetPlayerTechResearched", &[p, Value::Int(id), Value::Int(level)])
        };
        // An upgrade nothing granted reads 0 (count) and false (researched).
        assert_eq!(count(&mut host, &mut vm, &mut ex, player.clone(), true, id).expect("unwritten"), Value::Int(0));
        assert_eq!(researched(&mut host, &mut vm, &mut ex, player.clone(), true, id).expect("unwritten"), Value::Bool(false));
        // A write is what the next read answers, both flags the same (no `udep` in this map).
        assert_eq!(write(&mut host, &mut vm, &mut ex, player.clone(), id, 2).expect("write"), Value::Null);
        assert_eq!(count(&mut host, &mut vm, &mut ex, player.clone(), true, id).expect("level"), Value::Int(2));
        assert_eq!(count(&mut host, &mut vm, &mut ex, player.clone(), false, id).expect("level"), Value::Int(2));
        assert_eq!(researched(&mut host, &mut vm, &mut ex, player.clone(), true, id).expect("level"), Value::Bool(true));
        // The write is carried to the episode, which owns `Player(0)`'s upgrade table.
        assert!(
            host.effects.contains(&Effect::Tech { player: 4, upgrade: id, level: 2 }),
            "{:?}",
            host.effects
        );
        // A level set back to 0 answers false (the `t_jass_map.c` round trip).
        assert_eq!(write(&mut host, &mut vm, &mut ex, player.clone(), id, 0).expect("write"), Value::Null);
        assert_eq!(researched(&mut host, &mut vm, &mut ex, player.clone(), false, id).expect("cleared"), Value::Bool(false));
        // A rolled-back dispatch leaves the table as it was.
        vm.begin();
        assert_eq!(write(&mut host, &mut vm, &mut ex, player.clone(), id, 7).expect("write"), Value::Null);
        vm.rollback();
        assert_eq!(count(&mut host, &mut vm, &mut ex, player.clone(), true, id).expect("level"), Value::Int(0));
        // A rawcode the map does not define as an upgrade is not answered on either side: for a unit
        // type the same native counts the units a player owns (common.j :19704).
        let unit_type = type_id("h013");
        for name in ["GetPlayerTechCount", "GetPlayerTechResearched"] {
            match host.native(&mut ex, &mut vm, name, &[player.clone(), Value::Int(unit_type), Value::Bool(true)]) {
                Err(VmError::Unsupported(why)) => assert!(why.contains("h013"), "{name}: {why}"),
                other => panic!("{name} of a unit type: {other:?}"),
            }
        }
        match write(&mut host, &mut vm, &mut ex, player.clone(), unit_type, 1) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("h013"), "{why}"),
            other => panic!("SetPlayerTechResearched of a unit type: {other:?}"),
        }
        // A non-player is refused rather than stored under a key no player has.
        for name in ["GetPlayerTechCount", "GetPlayerTechResearched", "SetPlayerTechResearched"] {
            let args = [Value::Null, Value::Int(id), Value::Bool(true)];
            match host.native(&mut ex, &mut vm, name, &args) {
                Err(VmError::Unsupported(why)) => assert!(why.contains("non-player"), "{name}: {why}"),
                other => panic!("{name} of a non-player: {other:?}"),
            }
        }
        // Under the checkpoint-34 caps none of the three is answered.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP34);
        for name in CP35_NATIVES {
            let args = [player.clone(), Value::Int(id)];
            match host.native(&mut ex, &mut vm, name, &args) {
                Err(VmError::Unsupported(_)) => {}
                other => panic!("{name} under the checkpoint-34 caps: {other:?}"),
            }
        }
    }

    /// FOUNDATION checkpoint 35: an `AUcs` row whose `Ucs1` is 0 lands nothing and answers true; a
    /// row with any damage refuses (the wave's channel geometry and damage typing are not modelled),
    /// and under the checkpoint-34 caps both keep the checkpoint-32 refusal.
    #[test]
    fn a_zero_damage_carrion_swarm_lands_nothing() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", true);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut ex = Exec { prog: &layer.prog };
        SpellLayer::present(&mut vm, &units);
        let player = vm.player(0);
        let point = Value::Handle(vm.alloc(HandleObj::Location(-100.0, 0.0)));
        // `e03E` carries `A0H1` (Ucs1 0, Ucs2 70000000): a wave that deals no damage.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
        let quiet = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("e03E")), Value::Real(-100.0), Value::Real(0.0), Value::Real(0.0)])
            .expect("e03E is placed");
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[quiet.clone(), Value::Str(Arc::from("carrionswarm")), point.clone()]).expect("quiet wave"),
            Value::Bool(true)
        );
        // Nothing landed: no damage, no buff.
        assert!(host.effects.is_empty(), "{:?}", host.effects);
        // `e01J` carries `A0TP` (Ucs1 6000): the wave's damage is not modelled.
        let loud = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e01J")), Value::Real(-100.0), Value::Real(0.0), Value::Real(0.0)])
            .expect("e01J is placed");
        match host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[loud.clone(), Value::Str(Arc::from("carrionswarm")), point.clone()]) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("carrionswarm damage"), "{why}"),
            other => panic!("carrionswarm: {other:?}"),
        }
        // Under the checkpoint-34 caps both are the checkpoint-32 refusal.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP34);
        for dummy in [quiet, loud] {
            match host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[dummy, Value::Str(Arc::from("carrionswarm")), point.clone()]) {
                Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
                other => panic!("carrionswarm under the checkpoint-34 caps: {other:?}"),
            }
        }
    }

    /// FOUNDATION checkpoint 35: `specificonly` selects whether dependency equivalents count
    /// (`udep`, common.j :19720-:19724). No `war3map.w3q` row of this map writes `udep` at all, so
    /// the flag cannot change an answer here - and every rawcode the script's tech reads name is one
    /// of the table's 110 upgrades, which is what the world host's refusal of anything else rests on.
    #[test]
    fn no_upgrade_in_the_map_has_dependency_equivalents() {
        let map = MapData::global().expect("map");
        let udep = "udep".to_owned();
        let with_equivalents: Vec<&String> = map
            .upgrades
            .w3q
            .entries
            .iter()
            .filter(|(_, entry)| entry.fields.keys().any(|(field, _)| *field == udep))
            .map(|(id, _)| id)
            .collect();
        assert!(with_equivalents.is_empty(), "{with_equivalents:?}");
        // The script's own read sites: 24 distinct rawcodes, every one an upgrade of the table.
        let mut named: Vec<String> = Vec::new();
        let mut rest = map.script.as_str();
        for needle in ["GetPlayerTechCount(", "GetPlayerTechResearched("] {
            let mut from = 0;
            while let Some(at) = rest[from..].find(needle) {
                let start = from + at + needle.len();
                let tail = &rest[start..];
                let Some(comma) = tail.find(",$") else { break };
                let raw = &tail[comma + 2..];
                let code = raw.get(..8).filter(|c| c.chars().all(|ch| ch.is_ascii_hexdigit()));
                if let Some(code) = code {
                    let id = crate::unpack::h(code).expect("rawcode");
                    if !named.contains(&id) {
                        named.push(id);
                    }
                }
                from = start;
            }
        }
        assert_eq!(named.len(), 24, "{named:?}");
        let upgrades = map.spell_upgrades();
        for id in &named {
            assert!(upgrades.contains(&type_id(id)), "{id} is not an upgrade of the w3q table");
        }
    }

    /// FOUNDATION checkpoint 35: an `AHtb` row is the zero-damage stun the `Awfb` arm already knows -
    /// `Htb1` 0 on every map row, the row's `adur`/`ahdu` the stun's length - so a dummy ordered
    /// `thunderbolt` lands it instead of rolling the machine back. Under the checkpoint-34 caps the
    /// order keeps the checkpoint-32 refusal (the same string, so the census does not move).
    #[test]
    fn an_ahtb_thunderbolt_lands_the_zero_damage_stun() {
        let layer = layer_for_tests();
        let units = sample_world(layer, "h013", true);
        let unit_types = layer.unit_types();
        let max_level = BTreeMap::new();
        let mut rng = || 0.5;
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let mut ex = Exec { prog: &layer.prog };
        let handles = SpellLayer::present(&mut vm, &units);
        let stage = Value::Handle(handles[&body_key(Body::Stage)].handle().expect("stage handle"));
        let player = vm.player(0);
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
        let dummy = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e01J")), Value::Real(-100.0), Value::Real(0.0), Value::Real(0.0)])
            .expect("the carrier is placed");
        match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from("thunderbolt")), stage.clone()]) {
            Ok(Value::Bool(true)) => {}
            other => panic!("thunderbolt: {other:?}"),
        }
        let stun = host
            .effects
            .iter()
            .find_map(|e| match e {
                Effect::Buff { target: Body::Stage, id: 0, buff, .. } => Some(*buff),
                _ => None,
            })
            .expect("the stage is stunned");
        assert_eq!(stun.kind, BuffKind::Stun);
        assert!((stun.until - stun.from - 2.0).abs() < 1e-4, "{stun:?}");
        // A point order for a unit-target cast is rejected, not refused.
        let point = Value::Handle(vm.alloc(HandleObj::Location(0.0, 0.0)));
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssuePointOrder", &[dummy.clone(), Value::Str(Arc::from("thunderbolt")), point]).expect("point order"),
            Value::Bool(false)
        );
        // Under the checkpoint-34 caps the order is the checkpoint-32 refusal.
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP34);
        match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy, Value::Str(Arc::from("thunderbolt")), stage]) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
            other => panic!("thunderbolt under the checkpoint-34 caps: {other:?}"),
        }
    }

    /// The unpack directory the map's own object files are read from (`war3map.w3a`/`w3t`), the same
    /// upward walk `crate::objects`' tests do.
    fn unpack_dir() -> Option<std::path::PathBuf> {
        let mut starts: Vec<std::path::PathBuf> = Vec::new();
        starts.push(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
        if let Ok(cwd) = std::env::current_dir() {
            starts.push(cwd);
        }
        for start in starts {
            let mut here = start;
            loop {
                let candidate = here.join("waves/ordr-2331-rules/unpack");
                if candidate.join("war3map.w3u").is_file() {
                    return Some(candidate);
                }
                if !here.pop() {
                    break;
                }
            }
        }
        None
    }
}
