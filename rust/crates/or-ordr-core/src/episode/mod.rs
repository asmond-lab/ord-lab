//! The episode state machine: difficulty, map data, the round simulator, and the outcome.
//!
//! This module owns the parity path. `rust/oracle/golden.json` layer3 is the authority: seeds
//! 500-504 on EASY, `compat` profile, `legacy` control, `round` step mode, `mode='off'`.
//!
//! Two RNGs are load-bearing and they are different objects:
//!
//! * [`PyRandom`] reproduces CPython's `random.Random(seed)` (MT19937, `getrandbits`-based
//!   `randint`, two-word `random()`), because every compat draw goes through it;
//! * [`SharedOi`] is the map's shared `OI` LCG (`war3map-recovered.j` :4117), consumed by
//!   `rolled_factor` inside proc damage.
//!
//! Draw order is part of the protocol. The combat loop below follows `episode.RoundCombat._tick`
//! line by line: spawn pop, tick hooks, the `max_count` sample, the 0.5 s cap cadence, line
//! advance, story gate (off here), aura rebuild, per-army attacks (dice -> data-skill rolls ->
//! skill proc -> area/secondary -> hits applied in descending line order -> boss reward -> death
//! gold), story (off), in-combat shops, `t += dt`.
//!
//! Weapon fields use [`crate::unit::WeaponPolicy::PythonCompat`]: the frozen golden was produced
//! by the oracle's `or 0` fallback, so `h011`/`h05P` must keep their sentinel range here. The
//! engine's parent-chain resolution is a documented post-parity switch.
//!
//! # Layout
//!
//! One file per rule family. The split is mechanical: every line of the old single file
//! lives in exactly one part, and this facade re-exports each part so every
//! `crate::episode::X` path a caller already used still resolves.
//!
//! * [`difficulty`] - The difficulty ladder and the clocks that follow from it (`round_seconds`,
//!   the oracle's own round length, and the story deadline).
//! * [`py_random`] - CPython's `random.Random(seed)` - MT19937 with `getrandbits`-based `randint`
//!   and the two-word `random()` - because every compat draw goes through it.
//! * [`data`] - The static rule tables parsed out of `war3map.w3a`: ability values, the damage
//!   rows, auras, and the proc table.
//! * [`map_data`] - [`MapData`]: the parsed map the episode runs on, its accessors, and the errors
//!   a bad unpack raises.
//! * [`parse`] - Reading the unpack: the id maps, the indexed rawcodes, the recipe order, the w3a
//!   parser, and the spell-spec builders that turn the ability table into `crate::spell` specs.
//! * [`config`] - Configuration and the plain types the round reports with: [`EpisodeConfig`], the
//!   status, the a11y caster and marks, lane and mission rows, the KC state, the hidden targets,
//!   the item pools, and the army order.
//! * [`state`] - [`EpisodeState`]: every counter the round mutates, its defaults, and the accessors
//!   and helpers the rest of the module calls.
//! * [`draw`] - The draw helpers the environment shares: wisp picks, the supply and gamble tables,
//!   the armour and damage multipliers, and the shared `OI` roll.
//! * [`damage`] - Damage and DPS arithmetic: expected multipliers, attack intervals, unit and proc
//!   DPS, and the research gain a purchase would buy.
//! * [`combat`] - The round simulator: the tick's constants, `advance`/`run_round`,
//!   [`RoundCombat`]'s tick, the a11y phase machine, the boss reward, and proc damage.
//! * [`spell_bridge`] - The spell layer's whole integration with the round: the world snapshot,
//!   effect application, on-attack dispatch, the layer timers, and the stage hooks.
//! * [`lanes`] - The evolution lanes and the timer contract (`EVOLUTION_ACTIVATION_SECONDS`, the
//!   0.02 s step, and the 101st callback).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::env::Action;
use crate::fusion::{
    charge_need, ifct_rows, is_gated_recipe, needs, parse_recipes, usable, Recipe,
};
use crate::lane::{LaneSide, LaneSpawn};
use crate::objects::{
    read_unit_entries, read_unit_fields_python_compat, FieldValue, UnitEntry, UnitFields,
};
use crate::rng::SharedOi;
use crate::story::{IncomingAttack, STAGES};
use crate::traits::{attacker_skill, ProcSkill, TraitBook, TraitTrack};
use crate::unit::{Army, Attacker, BaseUnits, MissingWeaponFields, UnitId, WeaponPolicy};
use crate::upgrades::{LevelState, UpgradeTable, W3qValue};

mod difficulty;
mod py_random;
mod data;
mod map_data;
mod parse;
mod config;
mod state;
mod draw;
mod damage;
mod combat;
mod spell_bridge;
mod lanes;
mod army_kit;

#[cfg(test)]
mod tests;

// The public surface of the old single module, unchanged: a part's `pub` item is reachable
// at this path exactly as before.
pub use difficulty::*;
pub use py_random::*;
pub use data::*;
pub use map_data::*;
pub(crate) use parse::*;
pub use config::*;
pub use state::*;
pub use draw::*;
pub use damage::*;
pub use combat::*;
pub use lanes::*;
pub use army_kit::*;
