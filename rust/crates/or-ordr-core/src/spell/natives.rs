//! The world natives the layer models, the player-state indices, and the ability rows
//! (`A04M`'s damage model and its siblings).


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
    // FOUNDATION checkpoint 48: the engine's own armour getter, answered from the number the port's
    // armour reduction already reads (`EpisodeState::lane_armor`), so a script formula and a port hit
    // share it. See `Caps::unit_armor` for the two reads that still refuse.
    "BlzGetUnitArmor",
    // FOUNDATION checkpoint 55: the multiboard cell **view**. `MultiboardGetItem` returns a new
    // handle per call over a cell that lives on the board (common.j :23455's doc comment), and
    // `MultiboardReleaseItem`/`MultiboardSetItemValue`/`MultiboardSetItemIcon` write that view - a
    // presentation object, not a body or a number (`engine-external:multiboard-item`).
    "MultiboardGetItem",
    "MultiboardReleaseItem",
    "MultiboardSetItemValue",
    "MultiboardSetItemIcon",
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

/// `A11P` (`0x41313150`), `AId1` `alev=2`: level 1 `Idef=0`, raised to level 2 (`Idef=-25`) by
/// `JOo :17039` / `ojo :63250` once `A04M` reaches level >= 11 (`>= 10` stacks).
pub const A11P: i32 = 0x4131_3150;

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

/// FOUNDATION checkpoint 44: `A07O` `0x4130374f`, the marker `xWo` (`:77018`
/// `GetUnitAbilityLevel(oWo,$4130374f)>0`) tests beside `IsUnitType(oWo,UNIT_TYPE_HERO)` before it
/// puts a unit into the player's hero group `cO[gv[p]]`. The map gives the row to the bodies that
/// belong to that group: the army's own `H`-rows name it in their `uabi`
/// (`AInv,Avul,A07O,A0V8,...`, `spell::tests::the_layer_dispatches_under_the_caps_the_sample_uses`
/// reads the same list), and so does the script dummy `h04O` - which is why the seed tests the
/// ability rather than the rawcode.
pub const A07O: i32 = 0x4130_374f;
