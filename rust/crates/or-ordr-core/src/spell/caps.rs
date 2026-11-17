//! The capability envelope: what each checkpoint (`CP22`-`CP40`) added, and the [`Caps`]
//! struct that answers `supports`.

use super::*;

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
    /// FOUNDATION checkpoint 38: `UnitCountBuffsEx` (common.j :18888), the count of the buffs a unit
    /// carries. common.j's own note (:18873-:18882) is the mental model of the answer: a filter over
    /// the unit's buffs on polarity, magic/physical class, timed life, aura and dispelability, with
    /// no removal (`@bug` :18884 records that its criteria work differently from
    /// `UnitRemoveBuffsEx`'s). The port holds exactly the buffs a dispatch landed on each body
    /// ([`crate::spell::Buff`], stored per world key and presented to the next dispatch), so the
    /// count is a number it owns - see the arm for which criteria it can evaluate and which the
    /// map's own arguments never narrow.
    pub buff_count: bool,
    /// FOUNDATION checkpoint 38: the floating-text family (`CreateTextTag` common.j :15110 and its
    /// setters, :15124-:15224, plus `DestroyTextTag` :15237). A text tag is client presentation the
    /// engine draws over the world: the script writes its text, position, colour, velocity and
    /// lifespan and the game shows it, and common.j declares **no** reader of any of those values
    /// (there is no `GetTextTag*` native at all), so the port answers the creation with a handle and
    /// accepts every write without storing it - the shape checkpoint 23's camera-noise and
    /// `QueueUnitAnimation` answers took.
    pub text_tag: bool,
    /// FOUNDATION checkpoint 38: an `AHad` (CASC `AbilityData.slk` comment "Paladin - Devotion
    /// Aura") row a **script dummy** carries - the armour aura the map's effect carriers stand in a
    /// lane with. It is the third kind of dummy aura: checkpoint 31 admitted the `AOae` movement
    /// slow and this batch admits the `Had1` armour delta, both read by the lane walk as the enemy
    /// debuff field the carrier's own timed life bounds. A row whose `atar` does not name enemies,
    /// or whose `Had1` is 0, stays unmodelled ([`crate::episode::MapData::spell_dummy_auras`]).
    pub armor_aura: bool,
    /// FOUNDATION checkpoint 39: `IssuePointOrderByIdLoc` (common.j :19093) - the by-id point order
    /// whose point arrives as a **location handle** rather than two reals. Checkpoint 25's decoder
    /// covered the three by-id forms that existed in the census then (`IssueTargetOrderById`,
    /// `IssuePointOrderById`, `IssueImmediateOrderById`) and the `Loc` form fell through to the
    /// bare-native refusal, so three handlers stopped at it (`h00R` :26269, `h029` :55348 and
    /// `h04B` :11827) for a gap of the port's, not a refusal the map earned. The answer decodes the
    /// id exactly as the other three do and then routes to `IssuePointOrderLoc`, whose point arm
    /// [`WorldHost::carrion_wave`] already reads a handle from - so this field adds no new native to
    /// the world set and no new cast model: it is a widening of the decoder, the shape checkpoints
    /// 26, 27, 31 and 36 used.
    pub point_order_loc: bool,
    /// FOUNDATION checkpoint 39: an [`AURA_BASE`]/[`ARMOR_AURA_BASE`] row on a script dummy with
    /// **no** timed life. Checkpoints 31 and 38 refused that carrier as "an unbounded area ...
    /// invented"; the engine's bound is the carrier's own life, and a dummy the port created and
    /// never expires lives for the episode's whole horizon - so the aura's `until` is
    /// `f64::INFINITY`, which is the engine's answer stated exactly rather than a duration guessed.
    /// See [`WorldHost::collect_auras`].
    pub lasting_aura: bool,
    /// FOUNDATION checkpoint 40: a `firebolt`/`thunderbolt` row that **carries** damage (`Htb1`
    /// non-zero) lands it on the target, with the attack and damage types
    /// `engine-external:ability-damage-type` registers - `ATTACK_TYPE_NORMAL` ("Spells",
    /// common.j :27294) and the base's own damage type (`Awfb` fire, `AHtb` sonic; Hive 316271),
    /// none of which armour reduces. Checkpoint 35 admitted only the zero-damage stun because a
    /// damage number with no typing is a dropped term; the typing is now a registered source, so
    /// the number lands instead of the cast refusing. Under the checkpoint-39 configuration the
    /// same rows keep the checkpoint-35 refusal (the same string, so a measurement's census key
    /// does not move).
    pub bolt_damage: bool,
    /// FOUNDATION checkpoint 40: an `AUcs` row that **carries** damage (`Ucs1` non-zero) sweeps its
    /// channel - the segment from the caster toward the ordered point, `Ucs3` long, with the radius
    /// growing from `aare` to `Ucs4` - and lands `Ucs1` on every body it covers, once each, bounded
    /// by `Ucs2`. Checkpoint 35 admitted only the zero-damage shape. See
    /// `docs/engine-external-evidence.md` `engine-external:carrion-wave` for the geometry and what
    /// the port still does not claim.
    pub wave_damage: bool,
    /// FOUNDATION checkpoint 44: the player's **hero group** as a world snapshot - `cO[gv[0]]`,
    /// the group `xWo` (`:77014-:77026`) fills with every unit that carries `A07O` **and** is a
    /// hero of `Player(0)`, and the four re-create `GroupAddUnit`s (`:13153`, `:37955`, `:53973`,
    /// `:76880`) add to.
    ///
    /// The port models that rule for the *number* it pays (`EpisodeState::hero_xp_group`), but the
    /// script's own group was never presented into the VM, so every `ForGroup(cO[gv[p]], body)` the
    /// map runs walked an empty group: `C5o`/`HUt` (:7717, :14635), `Mgo`'s `ForGroup(cO,dl)`
    /// (:20712) and the four re-create copies. This field presents the membership the `xWo` rule
    /// gives, at the moment a dispatch starts ([`crate::spell::SpellLayer::seed_hero_group`]):
    ///
    /// * the slot is the script's own - `gv[0]` when `xWo` already allocated one, else the next
    ///   free group index from the map's own pool allocator `K6F` (:5781-:5799), which is the call
    ///   `xWo` itself makes (`if gv[tWo]==0 then set gv[tWo]=K6F()`);
    /// * the members are the presented bodies whose owner is the army's player, whose class set
    ///   carries `hero` (the CASC-verified `upro` proxy the `navi:gPo:1` entry records) and which
    ///   carry `A07O` at level 1 or more - `xWo`'s own two tests, in its own order.
    ///
    /// The group is a *view*: it is cleared and refilled at every dispatch from the bodies the
    /// episode presents, so a unit that leaves the army leaves the group with it (the engine's
    /// `GroupRemoveUnit` sites are the four re-create copies' partners), and a membership the port
    /// cannot present (a unit the episode does not simulate) is simply absent rather than guessed.
    /// No native name is added: the seed is a world snapshot like the order and tech stores above,
    /// not a call.
    pub hero_group: bool,
    /// FOUNDATION checkpoint 45: the six order payloads a script dummy's kit can cast - the
    /// `AEfk` `fanofknives`, `AOcl` `chainlightning`, `ANab` `acidbomb`, `Afae` `faeriefire`, `Acht`
    /// `howlofterror` and `Aroa` `roar` rows of `war3map.w3a`, each priced from the row's own fields
    /// and the engine semantics registered in `docs/engine-external-evidence.md`
    /// (`engine-external:fan-of-knives`, `:chain-lightning`, `:acid-bomb`, `:faerie-fire`,
    /// `:roar-family`).
    ///
    /// The payloads are:
    ///
    /// * `fanofknives` - an immediate radial hit of `Efk1` on at most `Efk3` bodies inside `aare`,
    ///   the whole cast bounded by `Efk2` (a cast that would exceed the bound rolls back), typed
    ///   `Enhanced` (armour-bypassing);
    /// * `chainlightning` - `Ocl1` on the ordered body, then up to `Ocl2 - 1` jumps inside `aare`
    ///   of the last one, each scaled by `1 - Ocl3`, typed `Lightning`;
    /// * `acidbomb` - `Nab4` at the cast, an armour penalty of `Nab3` for `adur`/`ahdu`, and `Nab5`
    ///   every `Nab6` seconds for the same duration (the tick count `R2I(adur / Nab6)` the trait
    ///   layer's `A0s7Dot` already takes), typed `Shadow Strike`;
    /// * `faeriefire` - `Fae1` armour removed for `adur`/`ahdu`, no damage;
    /// * `howlofterror`/`roar` - `Roa1` as a damage-dealt fraction on every body `atar` allows
    ///   inside `aare` for `adur`/`ahdu`.
    ///
    /// Two new [`crate::spell::BuffKind`] variants carry the numbers (`Armor`, `Damage`), and the
    /// acid cast's ticks are a channel on the episode's combat clock ([`crate::spell::Effect::Dot`]).
    pub order_payloads: bool,
    /// FOUNDATION checkpoint 44: a script dummy type whose payload is its **own auto-attack**
    /// ([`ArmedDummy`]) - the `hrif` children `uaen` leaves armed, which checkpoints 32-43 refused
    /// as `dummy <type> carries abilities`. Admitting one is only half the model: the swing has to
    /// land, so the `attack` order a handler gives such a dummy becomes [`Effect::ScriptAttack`]
    /// (the weapon row, the target body and the timed life), the episode keeps it as a
    /// [`crate::episode::ScriptAttacker`] and charges one swing per interval on the combat clock -
    /// the loop the lane already runs for an army body, with the same damage pipeline
    /// (`ua1b` + dice, armour at the map's `DefenseArmor`, the attack-type x defence-type table and
    /// the row's `A11S` scale).
    ///
    /// Fail-closed on the one case the port cannot state: an armed dummy the script never orders.
    /// The engine's acquisition would pick a target by its own runtime rules, and the port has no
    /// registered source for that choice, so a dispatch that leaves one such dummy standing is
    /// rolled back ([`WorldHost::check_armed`]) rather than armed with a target it invented.
    pub dummy_attack: bool,
    /// FOUNDATION checkpoint 46: a [`COMMAND_AURA_BASE`](crate::spell::COMMAND_AURA_BASE) (`ACac`)
    /// row on a script dummy - the `h0F5` carrier `gJo` (:52700-:52712) builds at the attacker's own
    /// point, gives `UnitAddAbility(A0QD)` and a 5 s timed life, and then orders its hero to
    /// `battleroar`. `Cac1` 0.2 at `aare` 825 on `friend`+`self` is the carrier's own side's
    /// damage-dealt fraction, which is the channel [`BuffKind::Damage`] already carries (checkpoint
    /// 45), so an admitted row becomes an [`Effect::Aura`] with [`AuraSource::damage`] and the
    /// episode reads it where it prices an attack on that side (an army body's own attack and a
    /// script dummy's swing).
    ///
    /// Fail-closed: the enemy-side `ACac` shape (`Cac1` negative on `atar` `enemies`) is not admitted,
    /// because the number it would move is a lane row's own attack damage, which the port computes
    /// nowhere (the residual checkpoint 45 recorded for a `Damage` buff on a lane row).
    pub dummy_command_aura: bool,
    /// FOUNDATION checkpoint 46: `IssueImmediateOrder(dummy,"holdposition")` - the order `fPt`
    /// (:5222-:5235) gives the `h0F5` dummy `XVt` (:33104-:33146) creates, the same body rule
    /// checkpoint 26 took for an army body: a held unit stands and still attacks what is in range,
    /// and the port models no chase to cancel. What differs is only where the order is kept - a
    /// dummy's is the VM's own field (`VmUnit::order`), so `GetUnitCurrentOrder` answers it and no
    /// [`Effect`] is emitted (the episode holds no dummy).
    pub dummy_order_hold: bool,
    /// FOUNDATION checkpoint 46: `KillUnit` of a **lane row** (common.j :16810, "Kills the unit").
    /// The engine sets the unit's life to 0 and the death is the unit's own, with no killer and no
    /// bounty; the port's lane death route is exactly `Effect::Life` 0 ([`crate::spell::Effect::Life`]
    /// on a `Body::Lane`, which the caller's death handling picks up), so the model adds no number of
    /// its own. An army body and the stage keep refusing: neither has a death route in the port
    /// (an army body's life is a presented number, and killing the stage is the story's own path).
    pub body_kill: bool,
    /// FOUNDATION checkpoint 47: an `AUsl` row a script dummy carries and the `sleep` order it
    /// answers ([`CastKind::Sleep`]). The payload is a stun of `Usl1` seconds that **ends the
    /// moment the body takes damage** - Warsmash `CUnitDefaultSleepListener` removes every
    /// `SLEEPING` state-mod buff on any damage, and `CAbilitySleep` takes the duration from
    /// `getAbilityDuration` (`adur`/`ahdu`); the map's two rows write `Usl1` and `adur`/`ahdu` to the
    /// same number. The port lands it as [`BuffKind::Sleep`], read by everything [`BuffKind::Stun`]
    /// is read by, and wakes it where it lands damage on the body
    /// (`EpisodeState::note_hit`). The two sites are `A6F` :5299 (`h05B`) and `n7o` :61384
    /// (`h083`), and both order it at the **attacker** - the army body the on-attack event presents,
    /// which is the body the map's own boss mechanic puts to sleep and then rewrites to 150 life.
    /// Sources: `docs/engine-external-evidence.md` `engine-external:sleep`.
    pub sleep: bool,
    /// FOUNDATION checkpoint 47: the `AHbh` row a script dummy carries and the proc it rolls on its
    /// own swings ([`BashSpec`]). Only a **pure stun** row is admitted as a write (no `Hbh2`
    /// multiplier, no `Hbh3` bonus, a positive `Hbh1` chance and a positive `adur`), which is the
    /// map's `A0CX`; a swing rolls `Hbh1`% and lands a [`BuffKind::Stun`] for `adur`/`ahdu` on the
    /// row it hit. Sources: `engine-external:bash`.
    pub bash: bool,
    /// FOUNDATION checkpoint 47: an `AHbn` row a script dummy carries and the `banish` order it
    /// answers ([`CastKind::Banish`]). The payload is the engine's **ethereal** state for
    /// `adur`/`ahdu`: movement at `1 - Hbn1`, no attack, and the `EtherealDamageBonus` table's
    /// multiplier on spells and magic (1.66 on the stock table the map's `war3mapMisc.txt` does not
    /// override) with normal-damage-type physical hits dealing nothing (Warsmash
    /// `CUnitDefaultEtherealDamageModListener`). Sources: `engine-external:banish`.
    pub banish: bool,
    /// NOTE: FOUNDATION checkpoint 47: an `Apxf` row a script dummy carries - the self-fired volley
    /// [`WorldHost::collect_phoenix_fires`] keeps on the episode's clock. Warsmash's
    /// `CAbilityPhoenixFire.onTick` fires once per `acdn` at **every** body inside `aare` its `atar`
    /// allows, for `pxf1`; a row that carries `pxf2`, or a carrier with no timed life, is refused.
    /// Sources: `engine-external:phoenix-fire`.
    pub phoenix_fire: bool,
    /// FOUNDATION checkpoint 48: `BlzGetUnitArmor` (common.j :27000) - "Returns TOTAL amount of
    /// armor a unit has, including bonus (green) armor from auras, buffs, agility and items". The
    /// answer is the number the port's own armour reduction reads, not a second copy of it: a lane
    /// row's total is [`EpisodeState::lane_armor`] (the row's own `udef` number, its
    /// `A04M`/`A04N`/`A04O`/`A04P` ladders, an armour-cut buff and any dummy's `AHad` aura covering
    /// it), and the stage body's is `story_armor` (its `udef` plus its techs). The presentation
    /// carries it per body ([`WorldUnit::armor`]), so the read needs no state of its own.
    ///
    /// Fail-closed: an **army body**'s defence is a number the port prices nowhere (the model's lane
    /// bodies take every hit and deal none, so nothing reads it), and a read of one refuses rather
    /// than answering a value with no site behind it.
    pub unit_armor: bool,
    /// FOUNDATION checkpoint 48: an `Asds` row a script dummy carries and the `selfdestruct` order
    /// it answers ([`CastKind::SelfDestruct`]). The payload is the blast around the **caster** - `Dda2`
    /// inside `Dda1`, `Dda4` outside it (times `Sds1` on a building) - typed
    /// `CAttackType.SPELLS`/`CDamageType.DEMOLITION` (Warsmash `CAbilityKaboom`). Sources:
    /// `docs/engine-external-evidence.md` `engine-external:self-destruct`.
    pub self_destruct: bool,
    /// FOUNDATION checkpoint 49: `SetUnitAbilityLevel` of a row the body **does not carry**. The
    /// engine's level natives cannot add an ability - common.j :17788 ("cannot be used to add/learn
    /// or remove/unlearn") - so a write to a row the unit does not have changes nothing and answers
    /// 0, which is exactly what `GetUnitAbilityLevel` already answers for the same row. The map's
    /// one site is `SetUnitAbilityLevelSwapped($41497372 = AIsr, u, level+3)` (:33913): `AIsr`
    /// (CASC `AbilityData.slk` `levels` 1, "Runed Bracers") is overridden by no `war3map.w3a` row
    /// (the map's single `AIsr` entry is the base of its copy `A04R`, `alev` 26) and no
    /// `war3map.w3u` row's `uabi` lists it, so no body of this map carries it and the write is the
    /// no-op. Sources: `engine-external:ability-level-natives`.
    pub level_noop: bool,
    /// FOUNDATION checkpoint 49: an `AUin` (`dreadlordinferno`) point cast whose point lies outside
    /// the row's `aran`. The engine does not refuse such an order: a unit ordered to a point beyond
    /// its ability's cast range walks toward the point and casts when it is inside range (Warsmash
    /// `CAbstractRangedBehavior`/`CBehaviorMoveIntoRangeFor`: `isWithinRange` compares
    /// `unit.canReach(target, ability.getCastRange())` and the behavior moves the caster until it
    /// is). The port charges the walk as a straight line at the caster's own `umvs` and lands the
    /// cast's payload at the arrival time; the pathing residual is the engine's own search.
    /// Sources: `engine-external:cast-into-range`.
    pub inferno_approach: bool,
    /// FOUNDATION checkpoint 49: `KillUnit` of an **army body**. common.j :16810 kills the unit - its
    /// life becomes 0 - and the engine has no exception for a unit the port presents as an army
    /// body: the map's own `rTt` (:68517) and `nUF` (:61738) kill the attacker that fired them, a
    /// player unit's own death mechanic. The port's army has no life of its own (a lane body's death
    /// is `Effect::Life` 0 on its row), so the kill is the unit leaving the army: the body's
    /// presented life becomes 0 and the episode drops it, the shape
    /// [`Caps::body_kill`] gave a lane row.
    pub army_kill: bool,
    /// FOUNDATION checkpoint 49: an armed script dummy the handler never orders. Checkpoint 44
    /// rolled such a dispatch back because the engine's target choice was stated by no registered
    /// source; Warsmash's `CUnit.autoAcquireAttackTargets` and its `AutoAttackTargetFinderEnum` are
    /// that source: a unit with no order acquires the **first** candidate the world's own unit
    /// enumeration hands it that is not allied, not dead, not invulnerable, not sleeping and inside
    /// its `uacq`, and attacks it. The port takes the same first-in-presentation-order candidate and
    /// charges the swings on the channel checkpoint 44 built. Sources:
    /// `engine-external:auto-acquire`.
    pub dummy_acquire: bool,
    /// FOUNDATION checkpoint 50: the two **visibility** bases a script dummy's kit carries - `Agho`
    /// ("Ghost") and `Apiv` ("Permanent Invisibility") - and the one field of them the port acts on,
    /// `Gho1` `ABILITY_BLF_AUTO_ACQUIRE_ATTACK_TARGETS` (vendor/common.j :10340;
    /// `AbilityMetaData.slk` `data` 1, `type` bool, `useSpecific` exactly `Agho,Apiv`). A body whose
    /// row writes `Gho1` 0 is not given a target by the engine's own acquisition, so an armed dummy
    /// that carries one stands and fights only when ordered - the map's `h04O` (`A0DA`, `Apiv`,
    /// `Gho1` 0, which is also why its 38,000-damage weapon deals nothing on its own). The two
    /// booleans `Gho2`/`Gho3` (`Agho` only) and the row's duration are visibility presentation the
    /// port models nowhere and no body of this map reads.
    /// Sources: `docs/engine-external-evidence.md` `engine-external:ghost-rows`.
    pub ghost_rows: bool,
    /// FOUNDATION checkpoint 50: an `AHbh` bash row whose proc **carries damage** - `Hbh2` the swing
    /// multiplier and `Hbh3` the flat bonus, both already priced by
    /// `EpisodeState::run_script_attackers` - as a write and as a kit row. Checkpoints 47-49
    /// admitted only the pure-stun shape (`A0CX`), which left every armed `hrif` child carrying one
    /// of the map's 18 damage-carrying bash rows (`A0J4`, `A07E`, `A0NM`, `A13R`, `A13P`, ...) out of
    /// the armed table. The four numbers are resolved base-then-row
    /// (`crate::episode::spell_bashes`), the same shape checkpoint 47's `bsk*` reading takes.
    /// Sources: `engine-external:bash`.
    pub bash_damage: bool,
    /// FOUNDATION checkpoint 50: an `Apxf` carrier the script gives **no timed life**. Checkpoint 47
    /// refused it ("a carrier with no timed life is refused"); the reading checkpoint 44's
    /// `dummy_attack` and checkpoint 39's aura carrier already take for the same shape is that it
    /// runs to the episode's horizon, and the engine does keep such a body alive until something
    /// kills or removes it. The map's `e01C` is the shape: `RGo` :25932 creates it, plays its death
    /// animation and never walks, kills or expires it, so its volley (`aare` 1,000, `acdn` 0.09,
    /// `pxf1` 1,250) fires for the rest of the game. Sources: `engine-external:phoenix-fire`.
    pub phoenix_no_life: bool,
    /// FOUNDATION checkpoint 50: an `AIcb` ("Orb of Corruption") row a script dummy carries and the
    /// proc its **ordered** swings land: `Idic` ("damage", an int) added to the swing and `Iarp`
    /// (`ABILITY_ILF_ARMOR_PENALTY_IARP` in wc3-ts-declarations, "Armor" in Tasyen's field test, an
    /// int whose `useSpecific` is exactly `AIcb`) as a `-Iarp` armour delta for `adur`/`ahdu`. The
    /// effect does not stack and it lands only on a swing the unit was ordered to make, not on one
    /// its own acquisition picked (Hive 340840). Sources:
    /// `docs/engine-external-evidence.md` `engine-external:orb-corruption`.
    pub orb_corruption: bool,
    /// FOUNDATION checkpoint 52: `CreateUnit(p,0,x,y,f)` - a creation whose **unit type** is the
    /// empty rawcode. The engine creates nothing and answers a null unit: an id no `war3map.w3u`
    /// row, no custom object and no stock row names is not a unit type, and `CreateUnit` returns
    /// null for one (Hive 236196, Spartipilo: "'du00' isn't any valid object, so it returns null";
    /// the Troll-Brain `IsUnitTypeId` library in `worldedit.free.fr` thread 76329 detects a valid
    /// rawcode exactly by `CreateUnit(...) != null`, and calls `RemoveUnit` only when it is not
    /// null). The map's one shape is `iJt` (:36708): `CreateUnit(Player(6),mv[SJt],...)` where the
    /// index is `R2I(GetUnitDefaultAcquireRange(u))-2` (:36775) - a **negative** index for a body
    /// whose `uacq` is 0-2, and a JASS array index below 0 reads the array's element 0, which
    /// `G9o` (:13363) leaves unset. Every statement after the call is a no-op on the null unit, and
    /// `iJt` returns early for `CJt>=4`, so nothing else reads it. Sources:
    /// `engine-external:undefined-create`.
    pub undefined_create: bool,
    /// FOUNDATION checkpoint 52: `SetUnitX`/`SetUnitY` of a **lane row**. Checkpoints 37-50 refused
    /// the write because a row's position is one number on the lane track
    /// (`LaneRow::position` -> `pos_at`) and an arbitrary `(x, y)` cannot be projected onto it. The
    /// map's writes are not projections: `WMF` (:32054-:32057) steps a body it holds by a per-tick
    /// delta (`SetUnitX(u,GetUnitX(u)+Hm[i])`, `SetUnitY(u,GetUnitY(u)+Bm[i])`) for `lm[i]` ticks -
    /// a knockback/slide, deliberately **off** the track. The port carries the row's track number and
    /// an across-track offset (`EpisodeState::spell_offsets`) and answers every position read - the
    /// presentation, an area cast's distance, an aura's coverage, the swing's range - from the pair,
    /// so the script's own arithmetic (`GetUnitX(u)` after its write) stays exact. The walk itself
    /// stays the lane model's: the row keeps advancing along the track with the offset it was given,
    /// and the engine's own re-pathing from an off-track point is the batch's named residual.
    pub lane_position: bool,
    /// FOUNDATION checkpoint 52: an `AOae` row whose only payload is an **attack-speed** gain on the
    /// carrier itself - `Oae1` 0, a positive `Oae2`, and an `atar` that names `self` with no
    /// `friend`/`player`/`allied`. The map's `A1CU` (`h0CP`'s row: `Oae2` 0.07 per level over 6
    /// levels, `aare` 1, `atar` "air,invulnerable,self,ground") is that shape: an Endurance-Aura
    /// carrier whose radius reaches nothing but itself. The port prices it where the only body it can
    /// cover is priced - the carrier's own swing interval
    /// ([`crate::spell::Effect::ScriptAttack`]'s `interval / (1 + Oae2)`). Sources:
    /// `engine-external:endurance-aura-self`.
    pub self_attack_aura: bool,
    /// FOUNDATION checkpoint 52: an armed dummy that carries **more than one** `AHbh` bash row
    /// (`h0BH`'s `A13R` + `A13P`, `h0BI`'s `A13Q` + `A13O`, `h07I`'s `A0RM` + `A0RQ`). Checkpoint 50
    /// refused them ("two bash rows on one body would need two independent rolls per swing"). The
    /// engine gives each ability its own pre-damage listener, so a swing rolls **each** row's
    /// `Hbh1` independently and every row that procs adds its own `Hbh3`/multiplier and its own stun
    /// (Warsmash `generalPassives.json` registers one listener per passive ability instance; Hive
    /// 350361's bash table lists the rows as separate abilities). The port carries
    /// `Effect::ScriptAttack`'s `bashes` as the list and rolls them in the row order it presents.
    pub multi_bash: bool,
    /// FOUNDATION checkpoint 52: `IssuePointOrder*("move",point)` to a **script dummy** - the flying
    /// wave bodies the map builds (`:7957` `IssuePointOrderByIdLoc(...,OrderId("move"),...)` on an
    /// `e0J8` with a 1 s timed life and a 522 speed). The engine's move order walks the unit to the
    /// point at its own speed, and the port charges that walk as a straight line at the dummy's
    /// `umvs` (or the `SetUnitMoveSpeed` the handler wrote), tick by tick on the dispatch's own
    /// clock, so a later `GetUnitX`/`GetUnitY`/`IsUnitInRangeLoc` reads the marching position. A
    /// dummy whose speed is 0 stands where it was (the engine's own "cannot arrive"). The pathing
    /// residual is the engine's search, the same one `Caps::inferno_approach` already records.
    pub dummy_march: bool,
    /// FOUNDATION checkpoint 52: an `Aprg` row a script dummy carries and the `purge` order it
    /// answers ([`CastKind::Purge`]). The payload is the engine's dispel loop plus the row's own
    /// slow: every timed status the target carries goes, a hostile target's movement is held to the
    /// row's `Prg1` factor for `adur`/`ahdu` (a full stop for `Prg4` seconds first), and `Prg3` is
    /// damage to a **summoned** body - which the port classifies nowhere, so a row that writes it
    /// keeps refusing. Sources: `docs/engine-external-evidence.md` `engine-external:purge`.
    pub purge: bool,
    /// FOUNDATION checkpoint 52: a **unit-target** cast issued past the row's `aran` to a caster
    /// that cannot move. Checkpoint 49 priced the same shape for a point cast
    /// ([`Caps::inferno_approach`]): the engine does not refuse an out-of-range order, it walks the
    /// caster into range and casts there (Warsmash `CBehaviorMoveIntoRangeFor`), and a caster whose
    /// speed is 0 never arrives, so the order stands and the cast never happens. The map's purge
    /// sites are that shape: `h04V` (a `hhou` child, no `umvs`, so the base building's 0) is ordered
    /// at a body 10.6 units past the row's 9,999 `aran` (:52781). A **moving** caster still refuses
    /// a unit-target order out of range: the port prices no walk-then-cast for a unit target beyond
    /// the point one checkpoint 49 already charges.
    pub cast_range_stand: bool,
    /// FOUNDATION checkpoint 52: an `AHbz` (`blizzard`) point cast whose rows deal **nothing** -
    /// `Hbz2` (wave damage) 0, `Hbz5` (DoT) 0 and `Hbz6` (max wave damage) 0. The field set is
    /// Tasyen's 1.31.1 field test (`engine-external:blizzard`), and the map's two cast rows (`A097`,
    /// `A0I9` - two waves apiece) are exactly that shape, so the cast answers true and lands
    /// nothing. A row with any damage keeps refusing: neither the inter-wave interval nor the
    /// bodies a base `targs1` of `_` allows is stated by a registered source.
    pub blizzard: bool,
    /// FOUNDATION checkpoint 53: a **script dummy's own swing** fires the map's on-attack handler
    /// for its type, the way an army body's swing does.
    ///
    /// The engine raises `EVENT_UNIT_ATTACKED` on every attack a unit lands, whoever owns the unit;
    /// the map registers its on-attack triggers per unit (`tLt` :70779 through `ILt`
    /// :85273-:85278), so a body the script created and ordered to attack (`Effect::ScriptAttack`,
    /// FOUNDATION checkpoint 44) runs its type's own body exactly as an army attacker does. What kept
    /// it out was the episode's own presentation, which had no unit to hand a handler as
    /// `GetAttacker()`. [`crate::episode::RoundCombat`] now presents the swinging dummy as a body of
    /// its own type at its own point (`RoundCombat::spell_script_world`), so the handler's writes - the
    /// `A04M` stacks of `LEt` :5994-:5999 and `I3o` :15484-:15489, the `A04R` stacks of `oUt`
    /// :8096-:8101, and every damage its `aVo` sites deal - reach the lane rows the blast walks.
    ///
    /// A dispatch that stops on an unmodelled native still rolls back as a whole
    /// (`spell_rollbacks`), and the swing then lands as the plain weapon hit it was before this
    /// checkpoint - a handler's payload is never half-applied.
    pub dummy_on_attack: bool,
    /// FOUNDATION checkpoint 54: a **friendly** `AOae` attack-speed aura on a script dummy - `Oae1`
    /// 0, a positive `Oae2`, and an `atar` that names `friend` and/or `self`. Checkpoint 52's
    /// [`Caps::self_attack_aura`] priced only the radius-1 self shape; the map's three armed carriers
    /// write the wide one: `A0J8` (`h049`: `Oae2` 0.45 inside `aare` 825), `A10J` (`h08M`: 0.3 inside
    /// 800) and `A0D1` (`h067`/`h0AF`: 0.15 inside 1,250), each with `atar`
    /// "air,invulnerable,self,ground,vulnerable,friend".
    ///
    /// The engine applies an aura to every body its `atar` allows, and the port prices the two kinds
    /// of body that carry a number on the carrier's side: the carrier's own swing interval
    /// (`interval / (1 + Σ Oae2)`, the same division [`Caps::self_attack_aura`] does for a self-only
    /// row) and an **army body's** own attack cadence where the aura covers it
    /// (`EpisodeState::spell_aura_attack_speed`), and checkpoint 58 adds the body the two left out: a
    /// script dummy's swing step is divided by every friendly `AOae` area covering it
    /// ([`crate::episode::EpisodeState::spell_aura_attack_speed_but`], its own aura excepted because
    /// the carrier term above already counts it). A lane row is not a body these rows name - every
    /// admitted friendly row's `atar` is `friend`/`self` and a row is an enemy of every carrier
    /// (`episode::tests::the_admitted_aura_rows_name_only_the_bodies_the_port_prices`), so an enemy
    /// shape stays out, exactly as [`Caps::dummy_command_aura`] records.
    /// Sources: `docs/engine-external-evidence.md` `engine-external:friendly-attack-aura`.
    pub friendly_attack_aura: bool,
    /// FOUNDATION checkpoint 54: the two **regeneration** auras a script dummy carries - `AUau`
    /// (`Uau1`/`Uau2`, "Death Knight - Unholy Aura") and `AHab` (`Hab1`, "Arch Mage - Brilliance
    /// Aura") on `atar` `friend,self` - priced on the bodies the port keeps pools for.
    ///
    /// The values are the field names' own reading: `Hab1` is
    /// `ABILITY_RLF_MANA_REGENERATION_INCREASE` (a flat mana per second) and `Uau2` is
    /// `ABILITY_RLF_LIFE_REGENERATION_INCREASE_PERCENT` (a **fraction** of the body's own
    /// regeneration rate), the two names the vendored 1.31 JASS hints carry. The map's `A10K`
    /// (`h08M`) writes `Uau1` 0 / `Uau2` 2.0 and `A10M` (`h08M`) `Hab1` 1.75; the carrier's own
    /// tooltip (`war3map.wts` TRIGSTR_3600) states the same three numbers the row carries
    /// ("체력재생 +2 / 마나재생 +1.75 / 공격속도 +30%").
    ///
    /// Read where the port keeps a pool: the carrier's own life/mana counter (the store
    /// `episode::tests::a_script_dummies_own_mana_is_the_counter_its_handler_advances` pins) and an
    /// army body's ([`EpisodeState::spell_life_now`]/[`EpisodeState::spell_mana_now`], the hero half
    /// added at checkpoint 58). A lane row is not a body either row names (`atar` `friend`/`self`
    /// against a `Player(6)` enemy), and the lane model charges a row no regeneration of its own -
    /// the four boss rows that carry one are `advance`'s item. An enemy-side shape of either row is
    /// not admitted.
    /// Sources: `docs/engine-external-evidence.md` `engine-external:regen-auras`.
    pub dummy_regen_aura: bool,
    /// FOUNDATION checkpoint 55: a `stampede` **point** cast ([`CastKind::Stampede`]) - `ANst`,
    /// whose four map rows all write `Nst3` (damage per beast) 0, so the cast spawns presentation
    /// beasts and changes no number. Sources: `docs/engine-external-evidence.md`
    /// `engine-external:stampede`.
    pub stampede: bool,
    /// FOUNDATION checkpoint 55: a `clusterrockets` **point** cast ([`CastKind::ClusterRockets`]) -
    /// the per-interval damage budget (`Ncs1`/`Ncs2`/`Ncs4`), the rocket count as presentation
    /// (`Ncs3`), the sequence window (`Ncs6`) and the first-wave stun (`BNcs`, the row's `adur`).
    /// Sources: `engine-external:cluster-rockets`.
    pub cluster_rockets: bool,
    /// FOUNDATION checkpoint 55: a `silence` **point** cast ([`CastKind::Silence`]) whose row blocks
    /// no channel (`Nsi1` 0) and whose payload is the signed speed fraction `Nsi3`/`Nsi4`.
    /// Sources: `engine-external:silence-flags`.
    pub silence: bool,
    /// FOUNDATION checkpoint 55: a `battleroar` **immediate** cast ([`CastKind::BattleRoar`]) -
    /// `ANbr`'s `Nbr1` as a **flat** attack-damage increase. Sources:
    /// `engine-external:battle-roar`.
    pub battle_roar: bool,
    /// FOUNDATION checkpoint 55: a `forkedlightning` cast ([`CastKind::ForkedLightning`]) - the
    /// travelling corridor `AUcs` already models with a **target count** (`Ocl2`) instead of a
    /// damage cap. Sources: `engine-external:forked-lightning`.
    pub forked_lightning: bool,
    /// FOUNDATION checkpoint 55: a `blizzard` whose waves **carry damage** (`Hbz2`) - the interval
    /// being the ability's own cast time (`acas`), the per-wave cap `Hbz6` and the building
    /// multiplier `Hbz4`. Under an earlier configuration a damaging row keeps the checkpoint-52
    /// refusal (the zero-damage rows stay admitted by [`Caps::blizzard`]). Sources:
    /// `engine-external:blizzard-waves`.
    pub blizzard_damage: bool,
    /// FOUNDATION checkpoint 55: `MultiboardGetItem`/`MultiboardReleaseItem`/`MultiboardSetItemValue`
    /// and `MultiboardSetItemIcon` - the cell **view** handle the doc comment describes (a new
    /// handle per call, no cell data on it). Sources: `engine-external:multiboard-item`.
    pub multiboard_item: bool,
    /// FOUNDATION checkpoint 55: `IssueTargetOrder(body,"attack",target)` on a **world body** - the
    /// explicit `goalentity` the engine keeps as the attack's target while it is legal. Sources:
    /// `engine-external:attack-order`.
    pub body_attack_order: bool,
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
        buff_count: false,
        text_tag: false,
        armor_aura: false,
        point_order_loc: false,
        lasting_aura: false,
        bolt_damage: false,
        wave_damage: false,
        hero_group: false,
        dummy_attack: false,
        order_payloads: false,
        dummy_command_aura: false,
        dummy_order_hold: false,
        body_kill: false,
        sleep: false,
        bash: false,
        banish: false,
        phoenix_fire: false,
        unit_armor: false,
        self_destruct: false,
        level_noop: false,
        inferno_approach: false,
        army_kill: false,
        dummy_acquire: false,
        ghost_rows: false,
        bash_damage: false,
        phoenix_no_life: false,
        orb_corruption: false,
        undefined_create: false,
        lane_position: false,
        self_attack_aura: false,
        multi_bash: false,
        dummy_march: false,
        purge: false,
        cast_range_stand: false,
        blizzard: false,
        dummy_on_attack: false,
        friendly_attack_aura: false,
        dummy_regen_aura: false,
        stampede: false,
        cluster_rockets: false,
        silence: false,
        battle_roar: false,
        forked_lightning: false,
        blizzard_damage: false,
        multiboard_item: false,
        body_attack_order: false,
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
        buff_count: false,
        text_tag: false,
        armor_aura: false,
        point_order_loc: false,
        lasting_aura: false,
        bolt_damage: false,
        wave_damage: false,
        hero_group: false,
        dummy_attack: false,
        order_payloads: false,
        dummy_command_aura: false,
        dummy_order_hold: false,
        body_kill: false,
        sleep: false,
        bash: false,
        banish: false,
        phoenix_fire: false,
        unit_armor: false,
        self_destruct: false,
        level_noop: false,
        inferno_approach: false,
        army_kill: false,
        dummy_acquire: false,
        ghost_rows: false,
        bash_damage: false,
        phoenix_no_life: false,
        orb_corruption: false,
        undefined_create: false,
        lane_position: false,
        self_attack_aura: false,
        multi_bash: false,
        dummy_march: false,
        purge: false,
        cast_range_stand: false,
        blizzard: false,
        dummy_on_attack: false,
        friendly_attack_aura: false,
        dummy_regen_aura: false,
        stampede: false,
        cluster_rockets: false,
        silence: false,
        battle_roar: false,
        forked_lightning: false,
        blizzard_damage: false,
        multiboard_item: false,
        body_attack_order: false,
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
        buff_count: false,
        text_tag: false,
        armor_aura: false,
        point_order_loc: false,
        lasting_aura: false,
        bolt_damage: false,
        wave_damage: false,
        hero_group: false,
        dummy_attack: false,
        order_payloads: false,
        dummy_command_aura: false,
        dummy_order_hold: false,
        body_kill: false,
        sleep: false,
        bash: false,
        banish: false,
        phoenix_fire: false,
        unit_armor: false,
        self_destruct: false,
        level_noop: false,
        inferno_approach: false,
        army_kill: false,
        dummy_acquire: false,
        ghost_rows: false,
        bash_damage: false,
        phoenix_no_life: false,
        orb_corruption: false,
        undefined_create: false,
        lane_position: false,
        self_attack_aura: false,
        multi_bash: false,
        dummy_march: false,
        purge: false,
        cast_range_stand: false,
        blizzard: false,
        dummy_on_attack: false,
        friendly_attack_aura: false,
        dummy_regen_aura: false,
        stampede: false,
        cluster_rockets: false,
        silence: false,
        battle_roar: false,
        forked_lightning: false,
        blizzard_damage: false,
        multiboard_item: false,
        body_attack_order: false,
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
        buff_count: false,
        text_tag: false,
        armor_aura: false,
        point_order_loc: false,
        lasting_aura: false,
        bolt_damage: false,
        wave_damage: false,
        hero_group: false,
        dummy_attack: false,
        order_payloads: false,
        dummy_command_aura: false,
        dummy_order_hold: false,
        body_kill: false,
        sleep: false,
        bash: false,
        banish: false,
        phoenix_fire: false,
        unit_armor: false,
        self_destruct: false,
        level_noop: false,
        inferno_approach: false,
        army_kill: false,
        dummy_acquire: false,
        ghost_rows: false,
        bash_damage: false,
        phoenix_no_life: false,
        orb_corruption: false,
        undefined_create: false,
        lane_position: false,
        self_attack_aura: false,
        multi_bash: false,
        dummy_march: false,
        purge: false,
        cast_range_stand: false,
        blizzard: false,
        dummy_on_attack: false,
        friendly_attack_aura: false,
        dummy_regen_aura: false,
        stampede: false,
        cluster_rockets: false,
        silence: false,
        battle_roar: false,
        forked_lightning: false,
        blizzard_damage: false,
        multiboard_item: false,
        body_attack_order: false,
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
    /// FOUNDATION checkpoint 38: the checkpoint-37 answers, plus the buff count (`Caps::buff_count`),
    /// the floating-text family (`Caps::text_tag`) and an `AHad` armour aura on a script dummy
    /// (`Caps::armor_aura`). The batch's last answer - `UNIT_TYPE_SAPPER` in the `IsUnitType` table -
    /// adds no [`Caps`] field: that table is a read of the map's own `utyp` words, not a native, the
    /// shape checkpoint 30 recorded for the ability tables in [`SAMPLED_CLEAN`]'s note.
    pub const CP38: Caps = Caps {
        buff_count: true,
        text_tag: true,
        armor_aura: true,
        ..Caps::CP37
    };
    /// FOUNDATION checkpoint 39: the checkpoint-38 answers, plus the `IssuePointOrderByIdLoc`
    /// decode ([`Caps::point_order_loc`]).
    pub const CP39: Caps = Caps {
        point_order_loc: true,
        lasting_aura: true,
        ..Caps::CP38
    };
    /// FOUNDATION checkpoint 40: the checkpoint-39 answers, plus an ability's own damage - the `Awfb`
    /// and `AHtb` bolts that carry it (`bolt_damage`) and the `AUcs` wave (`wave_damage`), both on the
    /// attack/damage typing `engine-external:ability-damage-type` registers.
    pub const CP40: Caps = Caps {
        bolt_damage: true,
        wave_damage: true,
        ..Caps::CP39
    };
    /// FOUNDATION checkpoint 44: the checkpoint-40 answers, plus the player's hero group as a world
    /// snapshot ([`Caps::hero_group`]).
    pub const CP44: Caps = Caps {
        hero_group: true,
        dummy_attack: true,
        ..Caps::CP40
    };
    /// FOUNDATION checkpoint 45: the checkpoint-44 answers, plus the six order payloads
    /// ([`Caps::order_payloads`]): `fanofknives`, `chainlightning`, `acidbomb` and `faeriefire` from
    /// their `war3map.w3a` rows, and the `howlofterror`/`roar` damage fraction, with the armour-cut
    /// and damage-fraction buffs and the acid cast's tick channel on the episode's clock.
    pub const CP45: Caps = Caps {
        order_payloads: true,
        ..Caps::CP44
    };
    /// FOUNDATION checkpoint 46: the checkpoint-45 answers, plus the three script-unit answers the
    /// census's remaining walls name - an `ACac` command aura on a dummy
    /// ([`Caps::dummy_command_aura`]), `holdposition` on a dummy ([`Caps::dummy_order_hold`]) and
    /// `KillUnit` of a lane row ([`Caps::body_kill`]). No native name is added: all three widen
    /// natives [`WORLD_NATIVES`] already lists (`UnitAddAbility`, `IssueImmediateOrder`, `KillUnit`),
    /// the shape checkpoints 26, 27 and 31 used.
    pub const CP46: Caps = Caps {
        dummy_command_aura: true,
        dummy_order_hold: true,
        body_kill: true,
        ..Caps::CP45
    };
    /// FOUNDATION checkpoint 47: the checkpoint-46 answers, plus the four ability shapes the
    /// census's remaining walls name - `sleep` (`AUsl`), `bash` (`AHbh`), `banish` (`AHbn`) and
    /// `phoenix fire` (`Apxf`). None of the four adds a native name: each one is a row a script
    /// dummy carries or an order it is given, so the set is the one checkpoints 26, 27, 31 and 45
    /// already cover.
    pub const CP47: Caps = Caps {
        sleep: true,
        bash: true,
        banish: true,
        phoenix_fire: true,
        ..Caps::CP46
    };
    /// FOUNDATION checkpoint 48: the checkpoint-47 answers, plus `BlzGetUnitArmor`
    /// ([`Caps::unit_armor`]), answered from the one armour sum every damage site already reads
    /// ([`EpisodeState::lane_armor`]), and the `Asds` self-destruct ([`Caps::self_destruct`]).
    pub const CP48: Caps = Caps {
        unit_armor: true,
        self_destruct: true,
        ..Caps::CP47
    };
    /// FOUNDATION checkpoint 49: the checkpoint-48 answers, plus the four script-unit walls this
    /// batch prices - a `SetUnitAbilityLevel` of a row the body does not carry
    /// ([`Caps::level_noop`]), a `dreadlordinferno` point cast outside `aran`
    /// ([`Caps::inferno_approach`]), `KillUnit` of an army body ([`Caps::army_kill`]) and an armed
    /// dummy's own acquisition ([`Caps::dummy_acquire`]). No native name is added: all four widen
    /// natives [`WORLD_NATIVES`] already lists (`SetUnitAbilityLevel`, `IssuePointOrder`,
    /// `KillUnit`, `IssueTargetOrder`), the shape checkpoints 26, 27 and 31 used.
    pub const CP49: Caps = Caps {
        level_noop: true,
        inferno_approach: true,
        army_kill: true,
        dummy_acquire: true,
        ..Caps::CP48
    };
    /// FOUNDATION checkpoint 50: the checkpoint-49 answers, plus the three dummy-kit settlements that
    /// keep the `trait` family's four `A04M` writers refusing - the two visibility bases
    /// ([`Caps::ghost_rows`]), a damage-carrying bash row ([`Caps::bash_damage`]) and the *order-only*
    /// `AHpx` row. The first two are [`Caps`] fields because each answers a field the port now reads;
    /// `AHpx` adds no field: it is a table entry in [`ORDER_ONLY_BASES`], the shape checkpoint 39's
    /// four actives took. The `Apxf` row a kit carries is admitted as a kit entry in
    /// `MapData::spell_dummy_kits` off [`Caps::phoenix_fire`]'s own priced channel, and needs no field
    /// either.
    pub const CP50: Caps = Caps {
        ghost_rows: true,
        bash_damage: true,
        phoenix_no_life: true,
        orb_corruption: true,
        ..Caps::CP49
    };
    /// FOUNDATION checkpoint 52: the checkpoint-50 answers, plus the five walls this batch prices -
    /// an undefined rawcode's creation ([`Caps::undefined_create`]), a lane row's position write
    /// ([`Caps::lane_position`]), a self-only attack-speed aura on an armed dummy
    /// ([`Caps::self_attack_aura`]), two bash rows on one carrier ([`Caps::multi_bash`]) and a
    /// script dummy's move order ([`Caps::dummy_march`]). No native name is added: all five widen
    /// natives [`WORLD_NATIVES`] already lists (`CreateUnit`, `SetUnitX`/`SetUnitY`,
    /// `UnitAddAbility`, `IssueTargetOrder`, `IssuePointOrder*`), the shape checkpoints 26, 27, 31,
    /// 37 and 44 used.
    pub const CP52: Caps = Caps {
        undefined_create: true,
        lane_position: true,
        self_attack_aura: true,
        multi_bash: true,
        dummy_march: true,
        purge: true,
        cast_range_stand: true,
        blizzard: true,
        ..Caps::CP50
    };
    /// FOUNDATION checkpoint 53: the checkpoint-52 answers, plus the one the `trait` family's
    /// remaining `A04M` writers need - a script dummy's own swing fires its type's on-attack handler
    /// ([`Caps::dummy_on_attack`]). No native name is added: the dispatch answers the same natives
    /// the army attacker's does, and the presentation is the episode's (`spell_world` has always
    /// handed a handler the bodies it can write to).
    pub const CP53: Caps = Caps { dummy_on_attack: true, ..Caps::CP52 };
    /// FOUNDATION checkpoint 54: the checkpoint-53 answers, plus the two map-data shapes the three
    /// armed types the `trait` family's remaining `A04M` writers create carry - a **friendly**
    /// attack-speed aura ([`Caps::friendly_attack_aura`]) and the two **regeneration** auras
    /// ([`Caps::dummy_regen_aura`]). Three more rows of those kits need no field: a trait button
    /// (`Arsg`, the order-only table), the engine's own Channel (`ANcl`, no payload), a
    /// metamorphosis pair row (`AEme`, a cast the port already models and refuses on a non-hero
    /// body) and the stock Inventory marker (`AInv`, no per-level data).
    pub const CP54: Caps = Caps {
        friendly_attack_aura: true,
        dummy_regen_aura: true,
        ..Caps::CP53
    };
    /// FOUNDATION checkpoint 55: the last thirteen walls of the 272-handler table, each behind its
    /// own field so an earlier configuration answers exactly where it answered before. The payloads
    /// are `docs/engine-external-evidence.md`'s `engine-external:stampede`, `:cluster-rockets`,
    /// `:silence-flags`, `:blizzard-waves`, `:battle-roar`, `:forked-lightning`, `:multiboard-item`
    /// and `:attack-order`.
    pub const CP55: Caps = Caps {
        stampede: true,
        cluster_rockets: true,
        silence: true,
        battle_roar: true,
        forked_lightning: true,
        blizzard_damage: true,
        multiboard_item: true,
        body_attack_order: true,
        ..Caps::CP54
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

/// FOUNDATION checkpoint 38: the native names this checkpoint adds.
///
/// * `UnitCountBuffsEx` (common.j :18888) - the count of a unit's buffs under the criteria its own
///   note (:18873-:18882) spells out, with no removal.
/// * The floating-text family - `CreateTextTag` (:15110), `SetTextTagText` (:15124),
///   `SetTextTagPos` (:15124 area), `SetTextTagPosUnit`, `SetTextTagColor`,
///   `SetTextTagVelocity`, `SetTextTagVisibility`, `SetTextTagSuspended`, `SetTextTagPermanent`,
///   `SetTextTagAge`, `SetTextTagLifespan`, `SetTextTagFadepoint` and `DestroyTextTag` (:15237).
///   Nothing in common.j reads any of it back.
///
/// The checkpoint's other two answers add no name: an `AHad` row on a dummy is a widening of the
/// `UnitAddAbility`/`CreateUnit` answers checkpoint 31 already lists, and `UNIT_TYPE_SAPPER` is an
/// entry in the `IsUnitType` table, not a native.
pub const CP38_NATIVES: &[&str] = &[
    "UnitCountBuffsEx",
    "CreateTextTag",
    "SetTextTagText",
    "SetTextTagPos",
    "SetTextTagPosUnit",
    "SetTextTagColor",
    "SetTextTagVelocity",
    "SetTextTagVisibility",
    "SetTextTagSuspended",
    "SetTextTagPermanent",
    "SetTextTagAge",
    "SetTextTagLifespan",
    "SetTextTagFadepoint",
    "DestroyTextTag",
];

/// [`world_natives_cp35`] with the checkpoint-38 natives added (reporting only; see
/// [`CP38_NATIVES`]). Checkpoints 36 and 37 added no native name, so there is no `cp36`/`cp37` link
/// and this one follows the checkpoint-35 list directly (the reason checkpoint 27's link exists).
pub fn world_natives_cp38() -> Vec<&'static str> {
    let mut out = world_natives_cp35();
    for name in CP38_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

/// FOUNDATION checkpoint 39: the one native name this checkpoint adds, `IssuePointOrderByIdLoc`
/// (common.j :19093). Checkpoint 25's decoder covered the by-id forms that existed in the census
/// then; the `Loc` form fell through to the bare-name refusal and three handlers stopped at it. The
/// checkpoint's other two answers add no name: `last_aura`-shaped structures (a lasting aura) and
/// the order-only bases are table entries, not natives ([`ORDER_ONLY_BASES`]).
pub const CP39_NATIVES: &[&str] = &["IssuePointOrderByIdLoc"];

// FOUNDATION checkpoint 40: the ability-damage typing, the two casts that carry damage, and the
// wave's channel. No native name is added (`CP40_NATIVES` is empty): `IssueTargetOrder`,
// `IssuePointOrder`, `IssuePointOrderLoc` and the by-id forms are all already listed, and the
// checkpoint widens what a cast *lands*, the shape checkpoints 26, 27, 31, 34 and 39 used.
/// [`world_natives_cp39`] with the checkpoint-40 natives added (reporting only). Empty, by design.
pub fn world_natives_cp40() -> Vec<&'static str> {
    world_natives_cp39()
}

/// [`world_natives_cp38`] with the checkpoint-39 natives added (reporting only; see
/// [`CP39_NATIVES`]).
pub fn world_natives_cp39() -> Vec<&'static str> {
    let mut out = world_natives_cp38();
    for name in CP39_NATIVES {
        if !out.contains(name) {
            out.push(name);
        }
    }
    out
}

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
///
/// FOUNDATION checkpoint 45 prices six of these bases as real payloads ([`CastKind::FanOfKnives`],
/// [`CastKind::ChainLightning`], [`CastKind::AcidBomb`], [`CastKind::FaerieFire`],
/// [`CastKind::HowlOfTerror`], [`CastKind::Roar`]), so a row on one of them is a *cast* the port
/// answers rather than an order it refuses: the type carrying such a row moves from
/// `MapData::spell_order_only_kits` to `spell_dummy_kits`, and the entries below stay only as the
/// table's own record of the base's order string (nothing reads them for those six any more). What
/// still refuses an order are the bases below the six: `Aprg`, `ANst`, `AHbz`, `Asds`, `Aimp`,
/// `ANsi`, `Ainf`, `Arej`, `ACpa` and the rest, each with its reason in
/// `docs/engine-external-evidence.md`'s checkpoint-45 section.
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
    // FOUNDATION checkpoint 39: four more actives the map's dummy kits carry and no handler ever
    // casts. Checkpoint 32's rule is what admits them - "a unit carrying an active does nothing
    // until it is ordered", and every order for one of these rows is refused in `order` rather than
    // answered `false` - so the creation of such a dummy changes no number the port holds, and the
    // census entries the five checkpoints since 32 recorded as `dummy <type> carries abilities` for
    // these kits are a gap of the port's rather than a refusal the map earned:
    //
    // * `ANst` ("Stampede"): `Nst1`-`Nst5` the channel's own numbers, order `stampede`
    //   (`:65608` `IssuePointOrderById(d,OrderId("stampede"),x,y)`, `:10278`
    //   `IssuePointOrderLoc(v,"stampede",jOo)`). The `e0FY` kit is this row alone (`:53028` creates
    //   it and never orders it).
    // * `ACpa` ("Parasite"): a unit-target active whose payload is the `ipmu` unit it spawns; the
    //   `e03T` kit carries it beside two castable rows (`:56128` creates it and deals its damage
    //   with `UnitDamagePointLoc`, never ordering it).
    // * `AOcl` ("Chain Lightning"): `Ocl1` damage over `Ocl2` jumps, order `chainlightning`
    //   (`:15876`); the `e023` kit is this row alone.
    // * `AEfk` ("Fan of Knives"): `Efk1` damage in `aare` to `Efk3` targets, order `fanofknives`
    //   (`:76969`); the `e00U` kit is this row alone.
    //
    // A row that is **passive on the carrier** stays out: `Apxf` (Phoenix Fire) fires by itself, so
    // admitting a kit that carries it would drop its damage - `e01C` keeps refusing, and so do the
    // armed `hrif` children whose payload is their own auto-attack (`h077`, `h078`, `h079`, ...).
    ("ANst", "stampede"),
    ("ACpa", "parasite"),
    ("AOcl", "chainlightning"),
    ("AEfk", "fanofknives"),
    // FOUNDATION checkpoint 39: and the rest of the actives the map's **dummy kits** carry, each
    // one with the script's own order site as the evidence for its name:
    //
    // * `AHbz`, order `blizzard` (`:72136` `IssuePointOrderLoc(d,"blizzard",Xht)`, and
    //   `:20671`/`:20677` by id) - the `e099` kit is this row plus a stat-free `AId1`.
    // * `Aprg`, order `purge` (`:78603` `IssueTargetOrder(KsF,"purge",YsF)`) - the `e051`, `e05S`
    //   and `e05T` kits.
    // * `Acht`, order `howlofterror` (`:32857` `IssueImmediateOrderById(c,OrderId("howlofterror"))`)
    //   - the `e05N` kit.
    // * `ANab`, order `acidbomb` (`:9067` `IssueTargetOrder(HN[KCo],"acidbomb",uCo)`) - the `e05P`
    //   and `e05Q` kits.
    // * `Afae`, order `faeriefire` (`:55423` `IssueTargetOrderById(Epo,OrderId("faeriefire"),Spo)`)
    //   - the `e0LE` kit.
    // * `Aroa`, order `roar` (`:36369` `IssueImmediateOrder(e9F,"roar")`) - the `e050` kit.
    // * `ANcs`, order `clusterrockets` (`:57070` `IssuePointOrderById(d,OrderId("clusterrockets"),..)`)
    //   - the `A000`/`A0TZ` rows a machine writes onto a dummy at runtime.
    // * `Asds`, order `selfdestruct` (`:5982` `IssueTargetOrderById(xWF,OrderId("selfdestruct"),sWF)`)
    //   - the `h06O` kit.
    // * `Aimp`, order `impale` (the stock Crypt Lord active; the map's `A065` row is an `Aimp` row
    //   and `:65036` places the `h05D` kit that carries it) - the `h05D` kit.
    // * `ANsi`, order `silence` (`:35582` `IssuePointOrderByIdLoc(..,OrderId("silence"),..)`) - the
    //   `e0MC` kit.
    //
    // What stays out, and why: a row that acts **without an order** is not an order-only active -
    // `Apxf` (Phoenix Fire) fires by itself, `AIsx`/`AIcb`/`AId1` write a stat on creation, and the
    // armed `hrif` children (`h077`, `h078`, `h079`, `h0A9`, ...) fight with their own auto-attack.
    // A row whose base the map's `war3map.w3a` does not define (`Agho`, `Aimp` on a type that only
    // names it, `A090`'s `Aimp`) cannot be classified at all and keeps refusing.
    ("AHbz", "blizzard"),
    ("Aprg", "purge"),
    ("Acht", "howlofterror"),
    ("ANab", "acidbomb"),
    ("Afae", "faeriefire"),
    ("Aroa", "roar"),
    ("ANcs", "clusterrockets"),
    ("Asds", "selfdestruct"),
    ("Aimp", "impale"),
    ("ANsi", "silence"),
    // FOUNDATION checkpoint 50: `AHpx` ("Blood Mage - Phoenix") - the last order-only base the
    // remaining dummy kits carry. It is an **instant, no-target hero active** whose whole payload is
    // its cast (CASC `AbilityData.slk`: `targs1` `_`, `Cast1` 0, `Cool1` 180, `Cost1` 175, `DataA1` 1,
    // `UnitID1` `hphx`, comment "Blood Mage - Phoenix"), so a unit carrying one does nothing until it
    // is ordered. The order is `summonphoenix` (852489): the Hive order-id table (thread 350361)
    // lists `0xD0209 | 852489 | summonphoenix | AHpx | summonphoenix`, and the map's own
    // `Issue*Order` inventory holds 35 order names over 571 sites, of which **none** is
    // `summonphoenix` - so no site can cast it and the row changes no number here.
    //
    // The two types the census names for it are `h056` (`Avul` + `A080`) and `h0CG` (`A10P` +
    // `Avul`), both `uaen` 0 `hrif` children: `cHo` :37775/:37804 creates the first as a decoy and
    // never orders it, and `sct` :69863's machine the second.
    ("AHpx", "summonphoenix"),
    // FOUNDATION checkpoint 54: `Arsg` - "Summon Misha", Rexxar's campaign summon, whose base
    // ability class is `AOsf` ("Feral Spirit"). The map uses the row as its **trait button**
    // (`war3map.wts` TRIGSTR_3467: `A11O` is "T특성강화", its tip "특성강화 :: 피안화" and its extended
    // tip a skill grant costing 특성포인트 4; `A14M` is the same row for "나는야 최강"), and every one
    // of the map's 71 `Arsg` rows is that shape: `BTNStatUp.blp` art, `aare` 0, `aare`/`amcs` 0,
    // `acdn` 5, one level, and an `Osf1` set to the empty rawcode.
    //
    // It is an **active** summon: nothing happens until it is ordered, and the map never orders it -
    // `grep -c spiritwolf war3map-recovered.j` is 0, and the whole payload of a trait is the map's
    // own `Kdt(12,...)` handler (`A11O` -> `Xtt` at `:82462`, `A14M` -> `d9t` at `:82398`, `A10O` ->
    // `ZIt` at `:82849`), which the port runs through its trait book rather than as a cast. The
    // order string is the one the campaign ability-function row carries
    // (`[Arsg] Order=spiritwolf`, the stock-data mirror `warpack-stock-data`'s
    // `campaignabilityfunc.txt`, and Hive's Rexxar key listing "[arsg] Summon Misha").
    //
    // So checkpoint 32's rule admits it unchanged: a unit carrying an active does nothing until
    // ordered, and an order naming one is refused. `docs/engine-external-evidence.md`
    // `engine-external:trait-button-row`.
    ("Arsg", "spiritwolf"),
    // FOUNDATION checkpoint 54: `ANcl` - "Illidan - Channel", the engine's own do-nothing active. Its
    // per-level data is `DataF1` `channel` and the `Ncl*` UI/option fields only (`Ncl2`
    // `ABILITY_ILF_TARGET_TYPE`, `Ncl3` `ABILITY_ILF_OPTIONS` in the vendored JASS hints), so no cast
    // of it deals damage, applies a buff or moves a number; what a cast does do is hold the caster
    // for its follow-through, which the port prices nowhere - so an order naming it is refused
    // exactly as the checkpoint-32 rule refuses every other row here. The order string is the stock
    // ability-function row's (`[ANcl] Order=channel`, the `warpack-stock-data` mirror of
    // `campaignabilityfunc.txt`); the map never issues it (`grep -c 'Issue.*"channel"'` is 0) and
    // its one armed carrier is `h08M`'s `A10O`, whose payload comes from the map's own
    // `Kdt(12,...)` trigger at `:82849`. Sources: `engine-external:channel-row`.
    ("ANcl", "channel"),
];

/// The configuration the layer dispatches with. It is [`Caps::CP55`] as of checkpoint 55, because
/// `SAMPLED_CLEAN` was measured under it (see the checkpoint-55 note in
/// `rust/notes/GATE_RESEARCH_20261117.md`), and the episode's dispatch must be the one the pin
/// describes. Reverting to [`Caps::CP54`], [`Caps::CP53`], [`Caps::CP52`], [`Caps::CP50`], [`Caps::CP49`], [`Caps::CP48`], [`Caps::CP47`], [`Caps::CP46`], [`Caps::CP45`], [`Caps::CP44`], [`Caps::CP37`], [`Caps::CP36`], [`Caps::CP35`], [`Caps::CP34`], [`Caps::CP31`],
/// [`Caps::CP30`], [`Caps::CP29`], [`Caps::CP28`], [`Caps::CP27`], [`Caps::CP26`], [`Caps::CP25`],
/// [`Caps::CP24`], [`Caps::CP23`], [`Caps::CP22`] or [`Caps::PINNED`] restores the earlier
/// behaviour; the sample must be re-measured whenever this changes.
pub const LAYER_CAPS: Caps = Caps::CP55;
