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
//!
//! # Layout
//!
//! One file per rule family. The split is mechanical: every line of the old single file
//! lives in exactly one part, and this facade re-exports each part so every
//! `crate::spell::X` path a caller already used still resolves.
//!
//! * [`natives`] - The world natives the layer models, the player-state indices, and the ability
//!   rows (`A04M`'s damage model and its siblings).
//! * [`caps`] - The capability envelope: what each checkpoint (`CP22`-`CP37`) added, and the
//!   [`Caps`] struct that answers `supports`.
//! * [`spec`] - The types a cast, morph, berserk, aura, buff, or on-attack handler is described by,
//!   and the [`SpellLayer`] that holds them.
//! * [`ids`] - Rawcode, type-id, and order-id conversion, including the engine order ids the map's
//!   `String2OrderIdBJ` path needs.
//! * [`init`] - Running the map's `main` once: the initialisation host, the interpreter snapshot
//!   cached in `LAYER`, and the literal-envelope walk that decides reachability.
//! * [`world`] - The world view a handler sees: [`Body`], [`WorldUnit`], [`Effect`], the
//!   [`WorldHost`] struct, and the body/lane keys effects address units by.
//! * [`host`] - The two faces of [`WorldHost`]: the inherent helpers, and the native
//!   implementations every handler body reaches.
//! * [`dispatch`] - Dispatch: the registered on-attack triggers, and the `Dispatch` surface the
//!   episode calls.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};
use crate::jass_vm::{is_core_native, EventCtx, Exec, Expr, FnId, HandleObj, Host, Program, Stmt, Value, VmError, VmState, VmUnit};

mod natives;
mod caps;
mod spec;
mod ids;
mod init;
mod world;
mod host;
mod dispatch;

#[cfg(test)]
mod tests;

// The public surface of the old single module, unchanged: a part's `pub` item is reachable
// at this path exactly as before.
pub use natives::*;
pub use caps::*;
pub use spec::*;
pub use ids::*;
pub use init::*;
pub use world::*;
pub use dispatch::*;

/// `common.j` and `Blizzard.j` from jassdoc commit 97aa8c57c2d519eeda6cb09e34a599f76d34bcdd
/// (registered in `docs/engine-external-evidence.md`, FOUNDATION checkpoint 15).
pub const COMMON_J: &str = include_str!("../../vendor/common.j");
pub const BLIZZARD_J: &str = include_str!("../../vendor/Blizzard.j");

/// FOUNDATION checkpoint 40: `ATTACK_TYPE_NORMAL` (common.j :2227), the attack type the engine
/// gives **spell** damage - "Spell-damage is `ATTACK_TYPE_NORMAL`" (:27294). The port's
/// [`crate::episode::spell_damage`] maps it to `AttackKind::Spells`, so it takes the per-defence-
/// type multiplier and, with a damage type outside `DAMAGE_TYPE_NORMAL`, no armour.
pub const ATTACK_TYPE_SPELLS: i32 = 0;

/// FOUNDATION checkpoint 40: `DAMAGE_TYPE_FIRE` (common.j :2278) - the damage type the engine's
/// `Awfb` Firebolt fires (Hive 316271's per-base table, row "Fire").
pub const DAMAGE_TYPE_FIRE: i32 = 8;

/// FOUNDATION checkpoint 55: `DAMAGE_TYPE_COLD` (common.j :2283, `ConvertDamageType(9)`) - the
/// damage type Hive 316271's per-base table gives `Blizzard` ("Cold"). It is in the
/// armour-bypassing family ("Same as Magic"), so [`crate::episode::spell_damage`] applies the
/// defence-type multiplier and no armour.
pub const DAMAGE_TYPE_COLD: i32 = 9;

/// FOUNDATION checkpoint 55: `DAMAGE_TYPE_FORCE` (common.j :2323, `ConvertDamageType(17)`) - the
/// damage type Hive 316271's table gives `Cluster Rockets` and `Impale` ("Force"), also in the
/// armour-bypassing family. Warsmash's `CAbilityClusterRockets` passes `CDamageType.FIRE` instead;
/// the retail table is the engine's own statement and is the one the port carries (the difference
/// moves no number here, because the port asks only "is it `DAMAGE_TYPE_NORMAL`").
pub const DAMAGE_TYPE_FORCE: i32 = 17;

/// FOUNDATION checkpoint 40: `DAMAGE_TYPE_SONIC` (common.j :2313) - the damage type the engine's
/// `AHtb` Thunder Bolt and `AUcs` Carrion Swarm fire (Hive 316271's per-base table, row "Sonic").
pub const DAMAGE_TYPE_SONIC: i32 = 15;

/// FOUNDATION checkpoint 45: `DAMAGE_TYPE_ENHANCED` (common.j :2273, `ConvertDamageType(5)`) - the
/// damage type the engine's `AEfk` Fan of Knives fires (Hive 316271's row "Enhanced: Cleaving
/// Attack ..., Fan of Knives, Bladestorm, Burning Oil - Same as Normal, but bypasses Armor").
pub const DAMAGE_TYPE_ENHANCED: i32 = 5;

/// FOUNDATION checkpoint 45: `DAMAGE_TYPE_LIGHTNING` (common.j :2288, `ConvertDamageType(10)`) - the
/// damage type the engine's `AOcl` Chain Lightning fires (Hive 316271's row "Lightning: Chain
/// Lightning, ... - Same as Magic", i.e. armour-bypassing).
pub const DAMAGE_TYPE_LIGHTNING: i32 = 10;

/// FOUNDATION checkpoint 45: `DAMAGE_TYPE_SHADOW_STRIKE` (common.j :2364, `ConvertDamageType(25)`,
/// patch 1.17a) - the damage type the engine's `ANab` Acid Bomb fires (Hive 316271's row "Shadow
/// Strike: Shadow Strike, Acid Bomb - Same as Magic").
pub const DAMAGE_TYPE_SHADOW_STRIKE: i32 = 25;

/// FOUNDATION checkpoint 48: `DAMAGE_TYPE_DEMOLITION` (common.j :2348, `ConvertDamageType(22)`) -
/// the damage type Warsmash's `CAbilityKaboom` (the `Asds` self-destruct) fires, together with
/// `CAttackType.SPELLS` ([`ATTACK_TYPE_SPELLS`]). Outside `DAMAGE_TYPE_NORMAL`, so the port's
/// [`crate::episode::spell_damage`] applies the defence-type multiplier and no armour - the same
/// column every ability-damage base lands in. Sources: `engine-external:self-destruct`.
pub const DAMAGE_TYPE_DEMOLITION: i32 = 22;

/// FOUNDATION checkpoint 57: `DAMAGE_TYPE_UNIVERSAL` (common.j, `ConvertDamageType(26)`, quoted in
/// `docs/engine-external-evidence.md` §Foundation checkpoint 15) - the type Hive 316271's per-base
/// table gives an Orb of Fire's **splash** ("Orb of Fire (splash only) ... Universal"). Outside
/// `DAMAGE_TYPE_NORMAL`, so [`crate::episode::spell_damage`] applies the defence-type multiplier and
/// no armour.
pub const DAMAGE_TYPE_UNIVERSAL: i32 = 26;

/// FOUNDATION checkpoint 51: `DAMAGE_TYPE_SLOW_POISON` (common.j :2353, `ConvertDamageType(23)`) -
/// the damage type the engine's `Aspo` Slow Poison DoT carries. Hive 316271's per-base table puts
/// `Slow Poison` in its own row, "Same as Enhanced": it bypasses armour like NORMAL otherwise does
/// (`engine-external:ability-damage-type`). Outside `DAMAGE_TYPE_NORMAL`, so
/// [`crate::episode::spell_damage`] applies the defence-type multiplier and no armour, and
/// [`crate::episode::spell_incoming`] reads it as the magic/spells column (`Def5` at the stage).
pub const DAMAGE_TYPE_SLOW_POISON: i32 = 23;

