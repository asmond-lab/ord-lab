//! Attacker identity, ability state and weapon-field resolution.
//!
//! Ported from `ordr/unit_state.py` (identity half) and `ordr/episode.py::make_attacker`.
//! The trait-use half of `unit_state` lives in [`crate::traits`].
//!
//! Unit ids are episode-scoped: [`Army::assign_ids`] stamps ids in army order, so the same seed and
//! action trace produce the same ids, and two environments never share a counter. Id `0` is never
//! a valid target.
//!
//! # Iteration contract
//!
//! An army is a `Vec`, never a map: combat walks it in army order, appends to it during a round,
//! and applies accumulated hits in **descending line index order**. Nothing in this module sorts
//! [`Army::units`] or exposes it as an unordered container.
//!
//! # Weapon fields (`ua1b` damage, `ua1r` range) and the missing-field defect
//!
//! `war3map.w3u` is a *modification* table, so an absent `ua1b`/`ua1r` means "not overridden",
//! never "zero". The oracle used `or 0` until the post-freeze `UA1R_MISSING`/`UA1B_MISSING`
//! sentinels made the absence visible ([`crate::unit::UA1R_MISSING`],
//! [`crate::unit::UA1B_MISSING`]); the numbers did not move.
//!
//! The live tree's A25 assumption says the base SLK was unavailable, which is wrong for the
//! installed game: the CASC base rows exist and the engine resolves an absent field through the
//! unit's `w3u` parent (`old`). [`WeaponPolicy::ParentChain`] models that. The three raws the
//! engine-approx audit named:
//!
//! * `h011` (parent `hrif`): no map `ua1r`; `Units/UnitWeapons.slk` row `hrif` has `rangeN1=400`,
//!   identical in the base, `Custom_V0` and `Custom_V1` layers. Its map `ua1b=400` is **damage**,
//!   not range (`UnitMetaData`: `ua1r`=range, `ua1b`=damage plus).
//! * `h05P` (parent `hrif`): neither field in the map; both resolve to `hrif` (damage 16, range
//!   400).
//! * `h08A` (parent `hbla`): `hbla` has `rangeN1 = "-"`, so it has no weapon at all. That is not a
//!   lost field: [`WeaponKind::None`] says so, and the registry reports
//!   [`WeaponDefectKind::NoWeaponByParent`].
//!
//! The map's own `w3u` is authoritative wherever it carries the field; the base row only fills
//! gaps. [`WeaponPolicy::PythonCompat`] reproduces the frozen oracle instead (sentinels, no parent
//! lookup) so the golden diff can still be produced.
//!
//! Every weapon field resolves through the parent under [`WeaponPolicy::ParentChain`]: `ua1b`,
//! `ua1r`, `ua1d`, `ua1s` and `ua1c` (FOUNDATION 2026-11-17 added the last three; 173 map rows
//! omit `ua1c` while their parent is an armed base). The compat policy keeps the oracle's `or`
//! defaults (`1`, `1.0`) for the fields the map leaves out, so the golden replay does not move.
//! `episode::EpisodeState::make_unit` takes the parent chain for a policy run and the compat
//! reading for `compat`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::episode::advance_along;
use crate::lane::Stun;
use crate::objects::{FieldValue, UnitEntry};

/// Episode-scoped unit identifier.
pub type UnitId = u32;

/// Sentinel for a `ua1r` the map does not override and no parent row resolves.
///
/// The unit can only strike a target standing exactly on its station, so it effectively never
/// fires. This is the oracle's documented `UA1R_MISSING`; it is a defect marker, never data.
pub const UA1R_MISSING: f64 = 0.0;

/// Sentinel for a `ua1b` that is absent from the map and unresolved by the parent chain.
pub const UA1B_MISSING: i64 = 0;

/// One weapon field the missing-field registry can record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeaponField {
    /// `ua1b`, base damage.
    Ua1b,
    /// `ua1r`, attack range.
    Ua1r,
}

impl WeaponField {
    /// The map field id, as it appears in `war3map.w3u`.
    pub const fn field_id(self) -> &'static str {
        match self {
            Self::Ua1b => "ua1b",
            Self::Ua1r => "ua1r",
        }
    }
}

/// Why a weapon field needed a fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeaponDefectKind {
    /// The map has no field and the parent chain did not resolve it either.
    FieldAbsent,
    /// The map has no field and the `w3u` parent is a base row with no weapon (`rangeN1 = "-"`).
    NoWeaponByParent,
}

/// One absent weapon field, recorded so the fallback cannot stay silent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponDefect {
    pub field: WeaponField,
    pub kind: WeaponDefectKind,
}

/// `raw -> weapon fields built with a fallback`, mirroring `episode.missing_weapon_fields()`.
///
/// Python's registry is a module global; this port makes it an explicit owning value so two
/// episodes cannot share (or leak) each other's defects. Entries are in rawcode order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingWeaponFields {
    entries: BTreeMap<String, Vec<WeaponDefect>>,
}

impl MissingWeaponFields {
    pub fn get(&self, raw: &str) -> Option<&[WeaponDefect]> {
        self.entries.get(raw).map(Vec::as_slice)
    }

    pub fn contains(&self, raw: &str) -> bool {
        self.entries.contains_key(raw)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Rawcodes that hit a fallback, in sorted order.
    pub fn rawcodes(&self) -> impl Iterator<Item = &str> + '_ {
        self.entries.keys().map(String::as_str)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &[WeaponDefect])> + '_ {
        self.entries
            .iter()
            .map(|(raw, defects)| (raw.as_str(), defects.as_slice()))
    }

    fn record(&mut self, raw: &str, defects: Vec<WeaponDefect>) {
        if !defects.is_empty() {
            // Python's `MISSING_WEAPON_FIELDS[raw] = missing`: the later construction wins.
            self.entries.insert(raw.to_owned(), defects);
        }
    }

    pub fn merge(&mut self, other: MissingWeaponFields) {
        for (raw, defects) in other.entries {
            self.entries.insert(raw, defects);
        }
    }
}

/// The base-SLK weapon block of one `w3u` parent row.
///
/// `None` for a field means the base row does not carry it; `range = None` means the row is a
/// weaponless unit (`rangeN1 = "-"`), not that the value was lost.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BaseWeapon {
    /// `ua1b`.
    pub damage: Option<i64>,
    /// `ua1c`.
    pub cooldown: Option<f64>,
    /// `ua1d`.
    pub dice: Option<i64>,
    /// `ua1s`.
    pub sides: Option<i64>,
    /// `ua1r`.
    pub range: Option<f64>,
    /// `uacq`.
    pub acquire: Option<f64>,
}

impl BaseWeapon {
    /// `true` when the base row is a weaponless unit (`rangeN1 = "-"`), e.g. `hbla`.
    pub const fn is_weaponless(&self) -> bool {
        self.range.is_none()
    }
}

/// Base weapon rows for every `w3u` parent this map references (16 distinct `old` values).
///
/// Extracted from the installed Warcraft III 3.0.1.24371 CASC
/// (`Units/UnitWeapons.slk`, merged base -> `_Balance/Custom_V0` -> `_Balance/Custom_V1`, later
/// layer wins) with `scratch/step43/wc3data`; the layer order is the only thing that decides which
/// value a custom map loads. These are **engine base rows**, keyed by the base unit rawcode - not
/// per-map unit constants, so any map unit whose `w3u` parent is one of them resolves the same way.
///
/// `hrif`: damage 16, cooldown 1.5 (`cool1`), dice 2, sides 4, range 400, acquire 600.
/// `hbla`: no weapon (`rangeN1 = "-"`, cooldown 0).
pub const BASE_WEAPON_ROWS: &[(&str, BaseWeapon)] = &[
    (
        "Hvwd",
        BaseWeapon {
            damage: Some(0),
            cooldown: Some(2.46),
            dice: Some(2),
            sides: Some(6),
            range: Some(600.0),
            acquire: Some(650.0),
        },
    ),
    (
        "ewsp",
        BaseWeapon {
            damage: None,
            cooldown: Some(0.0),
            dice: None,
            sides: None,
            range: None,
            acquire: None,
        },
    ),
    (
        "hbla",
        BaseWeapon {
            damage: None,
            cooldown: Some(0.0),
            dice: None,
            sides: None,
            range: None,
            acquire: None,
        },
    ),
    (
        "hfoo",
        BaseWeapon {
            damage: Some(11),
            cooldown: Some(1.35),
            dice: Some(1),
            sides: Some(2),
            range: Some(90.0),
            acquire: Some(500.0),
        },
    ),
    (
        "hhou",
        BaseWeapon {
            damage: None,
            cooldown: Some(0.0),
            dice: None,
            sides: None,
            range: None,
            acquire: None,
        },
    ),
    (
        "hpea",
        BaseWeapon {
            damage: Some(4),
            cooldown: Some(2.0),
            dice: Some(1),
            sides: Some(2),
            range: Some(90.0),
            acquire: Some(500.0),
        },
    ),
    (
        "hrif",
        BaseWeapon {
            damage: Some(16),
            cooldown: Some(1.5),
            dice: Some(2),
            sides: Some(4),
            range: Some(400.0),
            acquire: Some(600.0),
        },
    ),
    (
        "hvlt",
        BaseWeapon {
            damage: None,
            cooldown: Some(0.0),
            dice: None,
            sides: None,
            range: None,
            acquire: Some(500.0),
        },
    ),
    (
        "ncp2",
        BaseWeapon {
            damage: None,
            cooldown: Some(0.0),
            dice: None,
            sides: None,
            range: None,
            acquire: Some(500.0),
        },
    ),
    (
        "ndog",
        BaseWeapon {
            damage: None,
            cooldown: Some(0.0),
            dice: None,
            sides: None,
            range: None,
            acquire: Some(500.0),
        },
    ),
    (
        "nfgo",
        BaseWeapon {
            damage: Some(40),
            cooldown: Some(2.0),
            dice: Some(2),
            sides: Some(15),
            range: Some(600.0),
            acquire: Some(650.0),
        },
    ),
    (
        "nfro",
        BaseWeapon {
            damage: None,
            cooldown: Some(0.0),
            dice: None,
            sides: None,
            range: None,
            acquire: Some(500.0),
        },
    ),
    (
        "nrac",
        BaseWeapon {
            damage: None,
            cooldown: Some(0.0),
            dice: None,
            sides: None,
            range: None,
            acquire: Some(500.0),
        },
    ),
    (
        "ogru",
        BaseWeapon {
            damage: Some(17),
            cooldown: Some(1.6),
            dice: Some(1),
            sides: Some(4),
            range: Some(100.0),
            acquire: Some(500.0),
        },
    ),
    (
        "otbk",
        BaseWeapon {
            damage: Some(22),
            cooldown: Some(2.31),
            dice: Some(1),
            sides: Some(5),
            range: Some(450.0),
            acquire: Some(500.0),
        },
    ),
    (
        "ushd",
        BaseWeapon {
            damage: None,
            cooldown: Some(0.0),
            dice: None,
            sides: None,
            range: None,
            acquire: Some(500.0),
        },
    ),
];

/// Base `atkType1` (`ua1t`) for every `w3u` parent in [`BASE_WEAPON_ROWS`] (FOUNDATION 2026-11-15).
///
/// Same source and layer order as [`BASE_WEAPON_ROWS`]: the installed Warcraft III 3.0.1.24371
/// CASC `Units/UnitWeapons.slk`, merged base -> `_Balance/Custom_V0` -> `_Balance/Custom_V1`
/// (`scratch/step43/wc3data/base/base_units.json`). Cross-checked row by row against the public
/// mirror `theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/UnitWeapons.slk` (column
/// `atkType1`): `hrif` "pierce", `hfoo` "normal", `Hvwd` "hero", `hbla`/`hhou`/`hvlt`/`ewsp`
/// "normal" with `weapsOn` 0. A unit whose `war3map.w3u` row has no `ua1t` override attacks with its
/// parent's type; none of the 16 parents is "magic".
pub const BASE_ATTACK_TYPE_ROWS: &[(&str, &str)] = &[
    ("Hvwd", "hero"),
    ("ewsp", "normal"),
    ("hbla", "normal"),
    ("hfoo", "normal"),
    ("hhou", "normal"),
    ("hpea", "normal"),
    ("hrif", "pierce"),
    ("hvlt", "normal"),
    ("ncp2", "normal"),
    ("ndog", "normal"),
    ("nfgo", "chaos"),
    ("nfro", "normal"),
    ("nrac", "normal"),
    ("ogru", "normal"),
    ("otbk", "pierce"),
    ("ushd", "normal"),
];

/// Base attack 1 **targets allowed** (`targs1`) for every `w3u` parent (checkpoint 56).
///
/// `targs1` is a `UnitWeapons.slk` column only: the object editor's unit fields carry no
/// targets-allowed override, so a `war3map.w3u` row cannot state it and the engine reads the base
/// row of the unit's parent. Read from the public mirror
/// `theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/UnitWeapons.slk` (column `targs1`), the
/// same mirror [`BASE_ATTACK_TYPE_ROWS`] was cross-checked against: `hrif`/`nfgo`/`otbk`
/// "ground,structure,debris,air,item,ward", `Hvwd` the same plus "wall",
/// `hfoo`/`hpea`/`ogru` "ground,structure,debris,item,ward" (no air), and the nine weaponless
/// parents (`weapsOn` 0: `ewsp`, `hbla`, `hhou`, `hvlt`, `ncp2`, `ndog`, `nfro`, `nrac`, `ushd`) `_`.
///
/// `_` is the engine's "no restriction", which is what [`crate::spell::targets_allow`] reads from an
/// empty flag list. A weaponless row has no attack to filter, so its `_` is inert.
///
/// Limitation, recorded rather than hidden: the mirror is the stock SLK, while
/// [`BASE_WEAPON_ROWS`]'s numbers were read from CASC 3.0.1.24371 with the
/// `_Balance/Custom_V0` -> `_Balance/Custom_V1` layers merged over the base. Those layers are not
/// in the mirror, so a layer override of `targs1` would not be seen here; the six armed parents'
/// values match the unlayered rows, and no registered source states a layer that moves them.
pub const BASE_WEAPON_TARGETS: &[(&str, &[&str])] = &[
    ("Hvwd", &["ground", "structure", "debris", "air", "item", "ward", "wall"]),
    ("ewsp", &[]),
    ("hbla", &[]),
    ("hfoo", &["ground", "structure", "debris", "item", "ward"]),
    ("hhou", &[]),
    ("hpea", &["ground", "structure", "debris", "item", "ward"]),
    ("hrif", &["ground", "structure", "debris", "air", "item", "ward"]),
    ("hvlt", &[]),
    ("ncp2", &[]),
    ("ndog", &[]),
    ("nfgo", &["ground", "structure", "debris", "air", "item", "ward"]),
    ("nfro", &[]),
    ("nrac", &[]),
    ("ogru", &["ground", "structure", "debris", "item", "ward"]),
    ("otbk", &["ground", "structure", "debris", "air", "item", "ward"]),
    ("ushd", &[]),
];

/// The `targs1` words of a parent row, or `None` when the parent is not one of the sixteen.
pub fn base_weapon_targets(parent: &str) -> Option<Vec<String>> {
    BASE_WEAPON_TARGETS
        .iter()
        .find(|(base, _)| *base == parent)
        .map(|(_, words)| words.iter().map(|word| (*word).to_owned()).collect())
}

/// Base `propWin` for every `w3u` parent, in **degrees** (FOUNDATION checkpoint 28).
///
/// `propWin` is the column `UnitData.slk` keeps the propulsion window in; the object editor's
/// `war3map.w3u` override is `uprw` ("Movement - Prop Window"), and a unit whose row leaves it alone
/// stands in its parent's value. Read from the public mirror
/// `theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/UnitData.slk` (column `propWin`), the same
/// repository [`BASE_WEAPON_ROWS`] cross-checks `UnitWeapons.slk` against. Over all 836 rows of that
/// table the value is 60 for 731, 61 for 76 (the `u`-prefixed undead units, `ushd` among them), 15
/// for 15, 30 for 13 and 170 once; every one of this map's 16 parents is 60 except `ushd` at 61.
///
/// The unit is degrees: `common.j` :17098-:17105 says `GetUnitDefaultPropWindow` returns the default
/// **in degrees** and calls that "the odd case in the asymmetric prop window API", while
/// `GetUnitPropWindow` :17073 and `SetUnitPropWindow` :17033 are in radians, and Blizzard.j's
/// `SetUnitPropWindowBJ` :8380 multiplies its degrees argument by `bj_DEGTORAD` before the call.
pub const BASE_PROP_WINDOW_ROWS: &[(&str, f32)] = &[
    ("Hvwd", 60.0),
    ("ewsp", 60.0),
    ("hbla", 60.0),
    ("hfoo", 60.0),
    ("hhou", 60.0),
    ("hpea", 60.0),
    ("hrif", 60.0),
    ("hvlt", 60.0),
    ("ncp2", 60.0),
    ("ndog", 60.0),
    ("nfgo", 60.0),
    ("nfro", 60.0),
    ("nrac", 60.0),
    ("ogru", 60.0),
    ("otbk", 60.0),
    ("ushd", 61.0),
];

/// The parent's base `propWin` in degrees from [`BASE_PROP_WINDOW_ROWS`], or `None` for an unknown
/// parent.
pub fn base_prop_window(parent: &str) -> Option<f32> {
    BASE_PROP_WINDOW_ROWS
        .iter()
        .find(|(raw, _)| *raw == parent)
        .map(|(_, degrees)| *degrees)
}

/// Base collision size (`UnitBalance.slk` `collision`) for every `w3u` parent, in game units
/// (FOUNDATION checkpoint 32).
///
/// The object editor's "Collision Size" is the `war3map.w3u` override `ucol`; a unit whose row
/// leaves it alone stands in its parent's `collision` column. `ucol` is that field and nothing else:
/// the wurst object-editing reference this repository already cites for the ability rows spells it
/// out verbatim - `function setCollisionSize(real data)  def.setUnreal("ucol", data)`
/// (wurstscript `WurstStdlib2` `wurst/objediting/UnitObjEditing.wurst`), and the OpenWarcraft3 data
/// model names the row `UNIT_COLLISION` `ucol` - "collision radius for unit-vs-unit separation
/// (e.g. Peasant=16)", which is this table's `hpea` value.
///
/// Same source and layer order as [`BASE_DEFENSE_ROWS`]: CASC 3.0.1.24371
/// `Units/UnitBalance.slk` (local extraction `scratch/UnitBalance.slk`, column `collision`, 836
/// rows), which was checked at authoring against the committed `defType`/`def`, `HP`/`regenHP`/
/// `regenType` and hero `STR`/`AGI`/`INT` tables and agrees with all of them row for row. The 16
/// parents: `hbla` 144, `hhou` 72, `hvlt` 50, `nfgo` 50, `Hvwd`/`hrif`/`ogru`/`otbk` 32, `hfoo` 31,
/// and `ewsp`/`hpea`/`ncp2`/`ndog`/`nfro`/`nrac`/`ushd` 16.
pub const BASE_COLLISION_ROWS: &[(&str, f32)] = &[
    ("Hvwd", 32.0),
    ("ewsp", 16.0),
    ("hbla", 144.0),
    ("hfoo", 31.0),
    ("hhou", 72.0),
    ("hpea", 16.0),
    ("hrif", 32.0),
    ("hvlt", 50.0),
    ("ncp2", 16.0),
    ("ndog", 16.0),
    ("nfgo", 50.0),
    ("nfro", 16.0),
    ("nrac", 16.0),
    ("ogru", 32.0),
    ("otbk", 32.0),
    ("ushd", 16.0),
];

/// The parent's base collision size from [`BASE_COLLISION_ROWS`], or `None` for an unknown parent.
pub fn base_collision(parent: &str) -> Option<f32> {
    BASE_COLLISION_ROWS
        .iter()
        .find(|(raw, _)| *raw == parent)
        .map(|(_, radius)| *radius)
}

/// Base movement speed (`UnitBalance.slk` `spd`) for every `w3u` parent, in game units per second
/// (FOUNDATION checkpoint 34).
///
/// The object editor's "Movement - Speed Base" is the `war3map.w3u` override `umvs`; a unit whose
/// row leaves it alone stands in its parent's `spd` column. Same source and layer order as
/// [`BASE_COLLISION_ROWS`]: CASC 3.0.1.24371 `Units/UnitBalance.slk` (local extraction
/// `scratch/UnitBalance.slk`, column `spd`, 836 rows), the table the committed `defType`/`def`,
/// `HP`/`regenHP`/`regenType`, hero `STR`/`AGI`/`INT`, `propWin` and `collision` tables were checked
/// against at authoring and agreed with row for row. Hive "Movement Speed Issues" (thread 256128,
/// Ezekiel12) names the column the engine's base: "base: spd value in the object editor", with
/// "`GetUnitDefaultMoveSpeed` returns base / `GetUnitMoveSpeed` returns ms" over it.
///
/// Five of the sixteen parents - the four buildings (`hbla`, `hhou`, `hvlt`, `ncp2`) and `nfgo` -
/// store **no number**: their `spd` cell is the table's empty marker `"-"`, and each of those rows
/// carries `isbldg 1` (a building cannot move; Hive 256128 again: "Exceptions are units with base
/// 0", and Hive "Forbidding movement to a unit" (thread 160119), Berb: "A unit will only be allowed
/// to move if its movement speed is above 0"). The port answers those rows `0.0` - the same reading
/// as every other empty object-data cell, and the speed a zero-base unit's `GetUnitMoveSpeed`
/// reports. The other eleven: `Hvwd`/`ushd` 350, `ewsp`/`hfoo`/`hrif`/`ogru`/`otbk` 270, `hpea`/
/// `ndog` 190, `nfro`/`nrac` 100.
pub const BASE_SPEED_ROWS: &[(&str, f32)] = &[
    ("Hvwd", 350.0),
    ("ewsp", 270.0),
    ("hbla", 0.0),
    ("hfoo", 270.0),
    ("hhou", 0.0),
    ("hpea", 190.0),
    ("hrif", 270.0),
    ("hvlt", 0.0),
    ("ncp2", 0.0),
    ("ndog", 190.0),
    ("nfgo", 0.0),
    ("nfro", 100.0),
    ("nrac", 100.0),
    ("ogru", 270.0),
    ("otbk", 270.0),
    ("ushd", 350.0),
];

/// The parent's base movement speed from [`BASE_SPEED_ROWS`], or `None` for an unknown parent.
pub fn base_speed(parent: &str) -> Option<f32> {
    BASE_SPEED_ROWS
        .iter()
        .find(|(raw, _)| *raw == parent)
        .map(|(_, speed)| *speed)
}

/// Base `targType` ("Combat - Targeted As") for every `w3u` parent, in words (FOUNDATION
/// checkpoint 30).
///
/// `targType` is the `UnitData.slk` column the object editor's `war3map.w3u` override `utar`
/// ("Combat - Targeted As") writes back as a comma-separated word list; a row that leaves it alone
/// stands in its parent's single word. Read from the same two sources [`BASE_PROP_WINDOW_ROWS`]
/// cross-checks: the installed Warcraft III 3.0.1.24371 CASC `Units/UnitData.slk`
/// (`scratch/unitdata.slk`, column `targType`) and the public mirror
/// `theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/UnitData.slk` (same column). Over that
/// table's 836 rows the column holds eight words (`ground` 543, `structure` 149, `air` 79, ...),
/// and this map's 16 parents split into `ground` for the twelve ground bodies and `structure` for
/// the four buildings - `hbla`, `hhou`, `hvlt`, `ncp2`.
///
/// Why it is load-bearing: `UnitAddAbility`'s categorised targets-allowed check
/// ([`crate::spell::targets_allow`], Hive thread 370653) reads the target's targ words, so a body
/// whose type has no targ word cannot be the target of a cast at all. Checkpoints 17-29 read the
/// parent word from an inline list that named eleven `ground` parents and left `Hvwd` - this map's
/// **hero** base, the parent of every `H###` body - out, which is why `H0BX`'s and `H0BY`'s
/// `IssueTargetOrder(t,"frostarmor",<attacker>)` stopped on `target's targeted-as is unknown`.
pub const BASE_TARGETED_AS_ROWS: &[(&str, &str)] = &[
    ("Hvwd", "ground"),
    ("ewsp", "ground"),
    ("hbla", "structure"),
    ("hfoo", "ground"),
    ("hhou", "structure"),
    ("hpea", "ground"),
    ("hrif", "ground"),
    ("hvlt", "structure"),
    ("ncp2", "structure"),
    ("ndog", "ground"),
    ("nfgo", "ground"),
    ("nfro", "ground"),
    ("nrac", "ground"),
    ("ogru", "ground"),
    ("otbk", "ground"),
    ("ushd", "ground"),
];

/// The parent's base `targType` from [`BASE_TARGETED_AS_ROWS`], or `None` for an unknown parent.
pub fn base_targeted_as(parent: &str) -> Option<&'static str> {
    BASE_TARGETED_AS_ROWS
        .iter()
        .find(|(raw, _)| *raw == parent)
        .map(|(_, word)| *word)
}

/// The parent's base `atkType1` from [`BASE_ATTACK_TYPE_ROWS`], or `None` for an unknown parent.
pub fn base_attack_type(parent: &str) -> Option<&'static str> {
    BASE_ATTACK_TYPE_ROWS
        .iter()
        .find(|(raw, _)| *raw == parent)
        .map(|(_, kind)| *kind)
}

/// Base `defType` (`udty`) and base armour `def` (`udef`) for every `w3u` parent (FOUNDATION
/// checkpoint 11). Source: CASC 3.0.1.24371 `War3.w3mod/Units/UnitBalance.slk` (SHA256
/// 8746680C…9D17, local extraction `scratch/step43/wc3data/base/raw`), columns `defType` / `def`.
/// A `war3map.w3u` row without its own `udty`/`udef` inherits these.
pub const BASE_DEFENSE_ROWS: &[(&str, &str, f64)] = &[
    ("Hvwd", "hero", 0.0),
    ("ewsp", "medium", 0.0),
    ("hbla", "fort", 5.0),
    ("hfoo", "large", 2.0),
    ("hhou", "fort", 5.0),
    ("hpea", "medium", 0.0),
    ("hrif", "medium", 0.0),
    ("hvlt", "fort", 5.0),
    ("ncp2", "fort", 0.0),
    ("ndog", "medium", 0.0),
    ("nfgo", "large", 4.0),
    ("nfro", "medium", 0.0),
    ("nrac", "medium", 0.0),
    ("ogru", "large", 1.0),
    ("otbk", "medium", 0.0),
    ("ushd", "medium", 0.0),
];

/// Base hero attributes (`STR`/`AGI`/`INT`, `STRplus`/`AGIplus`/`INTplus`, `Primary`) from the same
/// `UnitBalance.slk`.
///
/// Only `Hvwd` is a hero base among the 16 parents; the other 15 carry `-` in all six attribute
/// columns (no attribute, read as 0) and `Primary` `_` (none). Every row is written here rather than
/// left to the absent-row fallback so that "this parent states no start attribute" is the SLK's
/// own answer instead of the port's silence: a custom `H`-row whose `w3u` parent is `hrif` or
/// `hfoo` therefore starts 0/0/0 with no primary, which is what the map's 48 hrif rows that write
/// only `ustp`/`uagp`/`uinp` and its 12 rows that write nothing inherit (FOUNDATION checkpoint 50;
/// `episode::tests::the_hero_rows_split_into_the_attr_carrying_and_the_parent_zeros`).
pub const BASE_HERO_ROWS: &[(&str, [f64; 3], [f64; 3], &str)] = &[
    ("Hvwd", [18.0, 19.0, 15.0], [1.9, 1.5, 2.6], "AGI"),
    // `-`, `-`, `-` / `-`, `-`, `-` / `_` for each of the fifteen non-hero parents this map's `w3u`
    // rows use (CASC 3.0.1.24371 `Units/UnitBalance.slk`, base -> `_Balance/Custom_V0` ->
    // `_Balance/Custom_V1`, later layer wins).
    ("ewsp", [0.0; 3], [0.0; 3], "_"),
    ("hbla", [0.0; 3], [0.0; 3], "_"),
    ("hfoo", [0.0; 3], [0.0; 3], "_"),
    ("hhou", [0.0; 3], [0.0; 3], "_"),
    ("hpea", [0.0; 3], [0.0; 3], "_"),
    ("hrif", [0.0; 3], [0.0; 3], "_"),
    ("hvlt", [0.0; 3], [0.0; 3], "_"),
    ("ncp2", [0.0; 3], [0.0; 3], "_"),
    ("ndog", [0.0; 3], [0.0; 3], "_"),
    ("nfgo", [0.0; 3], [0.0; 3], "_"),
    ("nfro", [0.0; 3], [0.0; 3], "_"),
    ("nrac", [0.0; 3], [0.0; 3], "_"),
    ("ogru", [0.0; 3], [0.0; 3], "_"),
    ("otbk", [0.0; 3], [0.0; 3], "_"),
    ("ushd", [0.0; 3], [0.0; 3], "_"),
];

/// [`BASE_DEFENSE_ROWS`] lookup: `(defType, def)`.
pub fn base_defense(parent: &str) -> Option<(&'static str, f64)> {
    BASE_DEFENSE_ROWS
        .iter()
        .find(|(raw, _, _)| *raw == parent)
        .map(|(_, kind, def)| (*kind, *def))
}

/// Lookup table for [`WeaponPolicy::ParentChain`], keyed by base rawcode.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BaseUnits {
    rows: BTreeMap<String, BaseWeapon>,
}

impl BaseUnits {
    /// The 16 base rows this map's `w3u` parents reference ([`BASE_WEAPON_ROWS`]).
    pub fn builtin() -> Self {
        Self {
            rows: BASE_WEAPON_ROWS
                .iter()
                .map(|(raw, weapon)| ((*raw).to_owned(), *weapon))
                .collect(),
        }
    }

    /// An empty table: every absent weapon field then falls back to its sentinel and the registry.
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, raw: impl Into<String>, weapon: BaseWeapon) {
        self.rows.insert(raw.into(), weapon);
    }

    pub fn get(&self, base_raw: &str) -> Option<&BaseWeapon> {
        self.rows.get(base_raw)
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// Whether an absent weapon field is resolved through the `w3u` parent chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeaponPolicy {
    /// The frozen oracle's behaviour: absent means the documented sentinel. Use this for the
    /// golden diff.
    PythonCompat,
    /// The engine's behaviour: absent means "look at the parent's base row". Use this for the
    /// live simulator.
    ParentChain,
}

/// Whether the unit has a weapon at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeaponKind {
    /// The map or the parent chain supplied a weapon block.
    Armed,
    /// The `w3u` parent is a weaponless base row (`rangeN1 = "-"`), so the unit has no attack.
    None,
}

/// Where the weapon block came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeaponSource {
    /// Both `ua1b` and `ua1r` come from the map.
    Map,
    /// At least one field was resolved from this base row.
    Parent(String),
    /// The parent base row has no weapon.
    NoWeaponParent(String),
    /// Neither the map nor the parent chain resolved; the sentinel is in force.
    Sentinel,
}

/// Provenance of one attacker's weapon block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Weapon {
    pub kind: WeaponKind,
    pub source: WeaponSource,
}

impl Weapon {
    fn map() -> Self {
        Self {
            kind: WeaponKind::Armed,
            source: WeaponSource::Map,
        }
    }
}

/// One unit's identity, combat stats, ability levels and weapon provenance.
///
/// The numeric fields mirror the oracle's `Attacker` (`raw, dmg, dice, sides, cd, rng`), widened to
/// `f64`/`i64` because Python's `int` is unbounded and `int(f.get("ua1b"))` of an unsigned w3u
/// field can exceed `i32`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attacker {
    /// Unit rawcode, e.g. `h05C`.
    pub raw: String,
    /// `ua1b`: base attack damage.
    pub dmg: i64,
    /// `ua1d`, defaulted to `1` exactly like `int(f.get("ua1d") or 1)` under the compat policy
    /// and resolved through the parent row under the parent-chain policy.
    pub dice: i64,
    /// `ua1s`, defaulted to `1` (compat) or the parent row's `sides`.
    pub sides: i64,
    /// `ua1c`, defaulted to `1.0` (compat) or the parent row's `cool1`.
    pub cd: f64,
    /// `ua1r`: attack range, or [`UA1R_MISSING`].
    pub rng: f64,
    /// Attack cooldown clock, owned by the round.
    pub ready: f64,
    /// Episode-scoped id, assigned by [`Army::assign_ids`].
    pub uid: UnitId,
    /// Ability levels written by trait use and fusions. Absent means level `1`.
    pub ability_levels: BTreeMap<String, u32>,
    /// Abilities removed from this unit. A removal always wins.
    pub removed: BTreeSet<String>,
    /// Script-granted abilities (`UnitAddAbility` overlays).
    pub abilities: BTreeSet<String>,
    /// The weapon's origin, so a sentinel or a parent lookup is never invisible.
    pub weapon: Weapon,
    /// The static `w3u` `uabi` list, split on `,` with no trimming.
    ///
    /// The oracle re-reads `episode._fields()[raw]["uabi"]` inside `has_ability`; the table is
    /// immutable for the whole run, so caching the split here is behaviourally identical and
    /// removes the global read.
    pub static_abilities: Vec<String>,
    /// `SetUnitUserData(LoadUnitHandle(KR,0,as*$1f4),n)` `:21455`: the A0II rider's hit counter.
    /// Three normal hits precede the level-2 finisher (`:21444-:21467`).
    pub a0ii_hits: u32,
    /// War Stomp stun (`A0JW`, base `AOws`): zero damage, 600 radius, 3 s on a non-hero and 1.5 s
    /// on a hero. Runtime-only, so it is skipped in serialization and the golden snapshot shape
    /// does not move; a caller skips this unit's action while [`Stun::is_stunned`] holds.
    #[serde(skip)]
    pub stun: Stun,
    /// This unit's own map position in world units, `(x, y)`.
    ///
    /// The port's first cut kept a single army anchor
    /// ([`crate::episode::EpisodeState::army_xy`]) and let every unit share it, which is why
    /// `move:<uid>`/`stop:<uid>` had nowhere to land: an order addressed to one unit would have
    /// moved the whole army. This field is the per-unit station that makes those actions
    /// expressible. It is explicit (never read from `EpisodeState` here): the caller passes the
    /// spawn anchor into [`Attacker::new_at`] / [`Attacker::with_position`].
    ///
    /// Runtime-only, exactly like [`Attacker::stun`]: skipped in serialization so the golden
    /// snapshot shape does not move. `UnitObs.position` reports it (observation-only).
    #[serde(skip)]
    pub position: (f64, f64),
    /// Hero attributes and XP (FOUNDATION checkpoint 11, [`crate::hero`]); `None` for a non-hero.
    /// Runtime-only like [`Attacker::stun`], so the golden snapshot shape does not move.
    #[serde(skip)]
    pub hero: Option<crate::hero::HeroStats>,
}

impl Attacker {
    /// Build a unit with the oracle's defaults for the state fields.
    pub fn new(raw: impl Into<String>, dmg: i64, dice: i64, sides: i64, cd: f64, rng: f64) -> Self {
        Self {
            raw: raw.into(),
            dmg,
            dice,
            sides,
            cd,
            rng,
            ready: 0.0,
            uid: 0,
            ability_levels: BTreeMap::new(),
            removed: BTreeSet::new(),
            abilities: BTreeSet::new(),
            weapon: Weapon::map(),
            static_abilities: Vec::new(),
            a0ii_hits: 0,
            stun: Stun::new(),
            position: (0.0, 0.0),
            hero: None,
        }
    }

    /// Build a unit already standing at `position` (the army anchor at spawn time).
    ///
    /// `unit.rs` cannot read [`crate::episode::EpisodeState::army_xy`], so the spawn site passes
    /// the anchor in; a unit that never receives one stays at the origin.
    pub fn new_at(
        raw: impl Into<String>,
        dmg: i64,
        dice: i64,
        sides: i64,
        cd: f64,
        rng: f64,
        position: (f64, f64),
    ) -> Self {
        Self {
            position,
            ..Self::new(raw, dmg, dice, sides, cd, rng)
        }
    }

    /// Builder form of the spawn anchor: `make(...).with_position(army_xy)`.
    pub fn with_position(mut self, position: (f64, f64)) -> Self {
        self.position = position;
        self
    }

    /// `unit_state.ability_level`: a missing entry reads back as level **1**, not 0.
    pub fn ability_level(&self, ability: &str) -> u32 {
        self.ability_levels.get(ability).copied().unwrap_or(1)
    }

    /// `unit_state.has_ability`: removed overlay wins, a stored level 0 counts as absent, then the
    /// script-granted overlay, then the static `w3u` `uabi` baseline.
    pub fn has_ability(&self, ability: &str) -> bool {
        if self.removed.contains(ability) {
            return false;
        }
        if self.ability_levels.get(ability).copied() == Some(0) {
            return false;
        }
        if self.abilities.contains(ability) {
            return true;
        }
        self.static_abilities.iter().any(|entry| entry == ability)
    }

    /// `true` when either weapon field ended at a sentinel.
    pub fn has_sentinel_weapon(&self) -> bool {
        self.weapon.source == WeaponSource::Sentinel
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum UnitError {
    #[error("unit rawcode {0:?} is absent from the w3u table")]
    UnknownUnit(String),
    #[error("unit {raw:?} field {field:?} holds a string, which int()/float() reject")]
    NonNumericField { raw: String, field: String },
}

/// Walk every unit `speed * dt` along an army-wide polyline, in place.
///
/// `points` is the same polyline [`crate::episode::EpisodeState::army_order`] carries: the first
/// element is the army station that issued the order, the rest are the waypoints, exactly the
/// [`crate::episode::advance_along`] contract. Each unit is walked from **its own** `position`
/// with that same waypoint list and the same `speed * dt` budget, so two units at different
/// stations end up at different points on the same path. `speed == 0.0` / `dt == 0.0` leaves every
/// station untouched, and an empty polyline returns an empty one without touching a station.
///
/// The returned `Vec` is the army-wide remaining polyline (current station first), which is what
/// the caller stores back into `ArmyOrder::points`; it is computed from `points[0]` exactly like
/// [`crate::episode::advance_along`] computes it for the anchor, so the army's own progress and
/// its order bookkeeping are unchanged by this function. It deliberately does not pick one unit's
/// progress as the army's: the anchor stays the order's clock.
///
/// `speed` is one shared value because that is what the order carries today
/// ([`crate::episode::EpisodeState::advance_army_order`] walks at the slowest mobile `umvs`);
/// per-unit `umvs` is the mask's business, not this pure walk's.
pub fn advance_positions(
    units: &mut [Attacker],
    points: &[(f64, f64)],
    speed: f64,
    dt: f64,
) -> Vec<(f64, f64)> {
    let Some(&anchor) = points.first() else {
        return Vec::new();
    };
    let dist = speed * dt;
    for unit in units.iter_mut() {
        let (xy, _rest, _visited) = advance_along(unit.position, points, dist);
        unit.position = xy;
    }
    advance_along(anchor, points, dist).1
}

/// The player's units, in army order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Army {
    /// Army order is load-bearing: combat iterates it and appends during a round.
    pub units: Vec<Attacker>,
    next_uid: UnitId,
}

impl Default for Army {
    fn default() -> Self {
        Self {
            units: Vec::new(),
            next_uid: 1,
        }
    }
}

impl Army {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, uid: UnitId) -> Option<&Attacker> {
        self.units.iter().find(|unit| unit.uid == uid)
    }

    pub fn get_mut(&mut self, uid: UnitId) -> Option<&mut Attacker> {
        self.units.iter_mut().find(|unit| unit.uid == uid)
    }

    pub fn len(&self) -> usize {
        self.units.len()
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    pub fn push(&mut self, unit: Attacker) {
        self.units.push(unit);
    }

    /// Next id [`Army::assign_ids`] will hand out.
    pub fn next_uid(&self) -> UnitId {
        self.next_uid
    }

    /// `unit_state.assign_ids`: every uid-0 unit gets the next id in army order; a duplicate
    /// pre-assigned id is an error. Returns the next free id.
    pub fn assign_ids(&mut self) -> Result<UnitId, ArmyError> {
        let mut seen = BTreeSet::new();
        for unit in &self.units {
            if unit.uid != 0 && !seen.insert(unit.uid) {
                return Err(ArmyError::DuplicateId(unit.uid));
            }
        }
        for unit in &mut self.units {
            if unit.uid == 0 {
                unit.uid = self.next_uid;
                self.next_uid = self.next_uid.checked_add(1).ok_or(ArmyError::Exhausted)?;
            }
        }
        Ok(self.next_uid)
    }

    /// Append a unit **without** assigning an id.
    ///
    /// Python assigns ids lazily in `EpisodeEnv._ensure_ids()` (called from `mask()` / `observe()`
    /// and from `_fuse_recipe`), so a unit created and consumed between two masks never consumes
    /// an id.  Assigning here would inflate the counter for fusion intermediates and make every
    /// uid-addressed action refer to a different unit.
    pub fn add(&mut self, unit: Attacker) -> Result<UnitId, ArmyError> {
        let uid = unit.uid;
        self.units.push(unit);
        Ok(uid)
    }

    /// Remove a unit, returning it when present.
    pub fn remove(&mut self, uid: UnitId) -> Option<Attacker> {
        let index = self.units.iter().position(|unit| unit.uid == uid)?;
        Some(self.units.remove(index))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ArmyError {
    #[error("duplicate unit id {0} in army (same object twice or copied unit)")]
    DuplicateId(UnitId),
    #[error("unit id counter exhausted")]
    Exhausted,
}

impl Attacker {
    /// `episode.make_attacker` under `policy`, recording every fallback in `missing`.
    ///
    /// `raw` is the table key the unit was looked up by (Python's `Attacker.raw` is that key, which
    /// is why the compat table's in-place entry really does carry the NUL rawcode).
    pub fn from_entry(
        raw: &str,
        entry: &UnitEntry,
        base: &BaseUnits,
        policy: WeaponPolicy,
        missing: &mut MissingWeaponFields,
    ) -> Result<Self, UnitError> {
        let fields = &entry.fields;

        let map_damage = int_field(raw, fields, "ua1b")?;
        let map_range = real_field(raw, fields, "ua1r")?;
        let map_dice = int_field(raw, fields, "ua1d")?;
        let map_sides = int_field(raw, fields, "ua1s")?;

        let (dmg, rng, dice, sides, cd, weapon) = match policy {
            WeaponPolicy::PythonCompat => {
                let mut defects = Vec::new();
                if map_damage.is_none() {
                    defects.push(WeaponDefect {
                        field: WeaponField::Ua1b,
                        kind: WeaponDefectKind::FieldAbsent,
                    });
                }
                if map_range.is_none() {
                    defects.push(WeaponDefect {
                        field: WeaponField::Ua1r,
                        kind: WeaponDefectKind::FieldAbsent,
                    });
                }
                let source = if defects.is_empty() {
                    WeaponSource::Map
                } else {
                    WeaponSource::Sentinel
                };
                missing.record(raw, defects);
                let dmg = map_damage.unwrap_or(UA1B_MISSING);
                let rng = map_range.unwrap_or(UA1R_MISSING);
                (
                    dmg,
                    rng,
                    python_or_int(raw, fields, "ua1d", 1)?,
                    python_or_int(raw, fields, "ua1s", 1)?,
                    python_or_real(raw, fields, "ua1c", 1.0)?,
                    Weapon {
                        kind: WeaponKind::Armed,
                        source,
                    },
                )
            }
            WeaponPolicy::ParentChain => {
                let parent_raw = entry.original.as_str();
                let row = base.get(parent_raw);
                let mut defects = Vec::new();
                let mut from_parent = false;
                let mut unresolved = false;

                let dmg = match map_damage {
                    Some(value) => value,
                    None => match row.and_then(|base| base.damage) {
                        Some(value) => {
                            from_parent = true;
                            value
                        }
                        None => {
                            unresolved |= row.is_none();
                            defects.push(WeaponDefect {
                                field: WeaponField::Ua1b,
                                kind: if row.is_some_and(BaseWeapon::is_weaponless) {
                                    WeaponDefectKind::NoWeaponByParent
                                } else {
                                    WeaponDefectKind::FieldAbsent
                                },
                            });
                            UA1B_MISSING
                        }
                    },
                };
                let rng = match map_range {
                    Some(value) => value,
                    None => match row.and_then(|base| base.range) {
                        Some(value) => {
                            from_parent = true;
                            value
                        }
                        None => {
                            unresolved |= row.is_none();
                            defects.push(WeaponDefect {
                                field: WeaponField::Ua1r,
                                kind: if row.is_some_and(BaseWeapon::is_weaponless) {
                                    WeaponDefectKind::NoWeaponByParent
                                } else {
                                    WeaponDefectKind::FieldAbsent
                                },
                            });
                            UA1R_MISSING
                        }
                    },
                };

                missing.record(raw, defects);
                let kind = if map_range.is_none() && row.is_some_and(BaseWeapon::is_weaponless) {
                    WeaponKind::None
                } else {
                    WeaponKind::Armed
                };
                let source = match kind {
                    WeaponKind::None => WeaponSource::NoWeaponParent(parent_raw.to_owned()),
                    WeaponKind::Armed if unresolved => WeaponSource::Sentinel,
                    WeaponKind::Armed if from_parent => WeaponSource::Parent(parent_raw.to_owned()),
                    WeaponKind::Armed => WeaponSource::Map,
                };
                let dice = match map_dice {
                    Some(value) if value != 0 => value,
                    None => row.and_then(|base| base.dice).unwrap_or(1),
                    Some(_) => 1,
                };
                let sides = match map_sides {
                    Some(value) if value != 0 => value,
                    None => row.and_then(|base| base.sides).unwrap_or(1),
                    Some(_) => 1,
                };
                // FOUNDATION 2026-11-17: `ua1c` resolves through the parent row too, the way
                // `ua1d`/`ua1s` above do. 173 map rows omit it while their `w3u` parent is an
                // armed base (`o02J`-`o02S` and their kind read `otbk`'s `cool1` 2.31, the
                // `hpea`-parented row 2.0, ...); reading them as the A9 default 1.0 made those
                // bodies attack at the wrong cadence. The map's own value wins wherever the row
                // carries one (a `0` is Python-false and falls through, like `or`).
                let cd = match real_field(raw, fields, "ua1c")? {
                    Some(value) if value != 0.0 => value,
                    _ => row.and_then(|base| base.cooldown).unwrap_or(1.0),
                };
                (dmg, rng, dice, sides, cd, Weapon { kind, source })
            }
        };

        Ok(Self {
            raw: raw.to_owned(),
            dmg,
            dice,
            sides,
            cd,
            rng,
            ready: 0.0,
            uid: 0,
            ability_levels: BTreeMap::new(),
            removed: BTreeSet::new(),
            abilities: BTreeSet::new(),
            weapon,
            static_abilities: static_abilities(fields),
            a0ii_hits: 0,
            stun: Stun::new(),
            position: (0.0, 0.0),
            hero: None,
        })
    }
}

/// Builds attackers from one parsed `w3u` table, carrying the fallback registry.
///
/// The table is keyed exactly like `objects::read_unit_fields_python_compat`: by `new_id` only, so
/// the map's in-place `hpea` entry lands under the NUL key and is invisible - matching the golden.
/// (The engine-correct keying is one call away; see [`UnitBuilder::new_correct_keying`].)
pub struct UnitBuilder<'a> {
    entries: BTreeMap<&'a str, &'a UnitEntry>,
    base: &'a BaseUnits,
    policy: WeaponPolicy,
    missing: MissingWeaponFields,
}

impl<'a> UnitBuilder<'a> {
    /// Compat keying (golden parity) with parent-chain weapon resolution.
    pub fn new(entries: &'a [UnitEntry], base: &'a BaseUnits) -> Self {
        Self::with(entries, base, WeaponPolicy::ParentChain, false)
    }

    /// Compat keying with the frozen oracle's sentinel-only weapon fields.
    pub fn python_compat(entries: &'a [UnitEntry], base: &'a BaseUnits) -> Self {
        Self::with(entries, base, WeaponPolicy::PythonCompat, false)
    }

    /// Engine-correct keying (a NUL `new_id` falls back to the original rawcode).
    pub fn new_correct_keying(entries: &'a [UnitEntry], base: &'a BaseUnits) -> Self {
        Self::with(entries, base, WeaponPolicy::ParentChain, true)
    }

    fn with(
        entries: &'a [UnitEntry],
        base: &'a BaseUnits,
        policy: WeaponPolicy,
        correct_keying: bool,
    ) -> Self {
        const IN_PLACE: &str = "\0\0\0\0";
        let mut table: BTreeMap<&'a str, &'a UnitEntry> = BTreeMap::new();
        for entry in entries {
            let key = if correct_keying && entry.new_id == IN_PLACE {
                entry.original.as_str()
            } else {
                entry.new_id.as_str()
            };
            // Python's `units[key] = fields`: a later entry replaces the earlier one outright.
            table.insert(key, entry);
        }
        Self {
            entries: table,
            base,
            policy,
            missing: MissingWeaponFields::default(),
        }
    }

    pub fn policy(&self) -> WeaponPolicy {
        self.policy
    }

    /// Fallbacks recorded so far.
    pub fn missing(&self) -> &MissingWeaponFields {
        &self.missing
    }

    pub fn take_missing(self) -> MissingWeaponFields {
        self.missing
    }

    pub fn contains(&self, raw: &str) -> bool {
        self.entries.contains_key(raw)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `episode.make_attacker(raw)`: a missing rawcode is a hard error, never a default unit.
    pub fn make(&mut self, raw: &str) -> Result<Attacker, UnitError> {
        let entry = self
            .entries
            .get(raw)
            .copied()
            .ok_or_else(|| UnitError::UnknownUnit(raw.to_owned()))?;
        Attacker::from_entry(raw, entry, self.base, self.policy, &mut self.missing)
    }
}

/// The `uabi` baseline a unit carries, split exactly like `str(uabi).split(",")`.
fn static_abilities(fields: &BTreeMap<String, FieldValue>) -> Vec<String> {
    match fields.get("uabi") {
        Some(FieldValue::Str(text)) => text.split(',').map(str::to_owned).collect(),
        Some(FieldValue::Int(value)) => value.to_string().split(',').map(str::to_owned).collect(),
        Some(FieldValue::Float(value)) => value.to_string().split(',').map(str::to_owned).collect(),
        None => Vec::new(),
    }
}

/// Python truthiness for the three w3u value shapes (`0`, `0.0`, `""` are falsy).
fn truthy(value: &FieldValue) -> bool {
    match value {
        FieldValue::Int(value) => *value != 0,
        FieldValue::Float(value) => *value != 0.0,
        FieldValue::Str(value) => !value.is_empty(),
    }
}

/// Python's `int(value)` for one field value.
fn to_int(raw: &str, field: &str, value: &FieldValue) -> Result<i64, UnitError> {
    match value {
        FieldValue::Int(value) => Ok(i64::from(*value)),
        FieldValue::Float(value) => Ok(*value as i64),
        FieldValue::Str(_) => Err(UnitError::NonNumericField {
            raw: raw.to_owned(),
            field: field.to_owned(),
        }),
    }
}

/// Python's `float(value)` for one field value.
fn to_real(raw: &str, field: &str, value: &FieldValue) -> Result<f64, UnitError> {
    match value {
        FieldValue::Int(value) => Ok(f64::from(*value)),
        FieldValue::Float(value) => Ok(f64::from(*value)),
        FieldValue::Str(_) => Err(UnitError::NonNumericField {
            raw: raw.to_owned(),
            field: field.to_owned(),
        }),
    }
}

fn int_field(
    raw: &str,
    fields: &BTreeMap<String, FieldValue>,
    field: &str,
) -> Result<Option<i64>, UnitError> {
    fields
        .get(field)
        .map(|value| to_int(raw, field, value))
        .transpose()
}

fn real_field(
    raw: &str,
    fields: &BTreeMap<String, FieldValue>,
    field: &str,
) -> Result<Option<f64>, UnitError> {
    fields
        .get(field)
        .map(|value| to_real(raw, field, value))
        .transpose()
}

/// `int(f.get(field) or default)`.
fn python_or_int(
    raw: &str,
    fields: &BTreeMap<String, FieldValue>,
    field: &str,
    default: i64,
) -> Result<i64, UnitError> {
    match fields.get(field) {
        Some(value) if truthy(value) => to_int(raw, field, value),
        _ => Ok(default),
    }
}

/// `float(f.get(field) or default)`.
fn python_or_real(
    raw: &str,
    fields: &BTreeMap<String, FieldValue>,
    field: &str,
    default: f64,
) -> Result<f64, UnitError> {
    match fields.get(field) {
        Some(value) if truthy(value) => to_real(raw, field, value),
        _ => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(original: &str, new_id: &str, fields: &[(&str, FieldValue)]) -> UnitEntry {
        UnitEntry {
            original: original.to_owned(),
            new_id: new_id.to_owned(),
            fields: fields
                .iter()
                .map(|(id, value)| ((*id).to_owned(), value.clone()))
                .collect(),
        }
    }

    fn h011() -> UnitEntry {
        entry(
            "hrif",
            "h011",
            &[
                ("ua1b", FieldValue::Int(400)),
                ("ua1c", FieldValue::Float(0.55)),
            ],
        )
    }

    fn h05p() -> UnitEntry {
        entry(
            "hrif",
            "h05P",
            &[
                ("ua1d", FieldValue::Int(1)),
                ("uabi", FieldValue::Str("A801,A0OV,A0LQ,Avul".to_owned())),
            ],
        )
    }

    fn h08a() -> UnitEntry {
        entry("hbla", "h08A", &[])
    }

    fn builder<'a>(entries: &'a [UnitEntry], base: &'a BaseUnits) -> UnitBuilder<'a> {
        UnitBuilder::new(entries, base)
    }

    #[test]
    fn weapon_fields_resolve_through_the_w3u_parent() {
        let base = BaseUnits::builtin();
        let entries = [h011(), h05p(), h08a()];
        let mut units = builder(&entries, &base);

        let h011 = units.make("h011").expect("h011");
        assert_eq!(h011.dmg, 400, "ua1b is the map's own damage");
        assert_eq!(h011.rng, 400.0, "ua1r resolves from the hrif base row");
        assert_eq!(
            h011.weapon,
            Weapon {
                kind: WeaponKind::Armed,
                source: WeaponSource::Parent("hrif".to_owned())
            }
        );

        let h05p = units.make("h05P").expect("h05P");
        assert_eq!(h05p.dmg, 16, "hrif damage");
        assert_eq!(h05p.rng, 400.0, "hrif range");
        assert_eq!(
            h05p.weapon,
            Weapon {
                kind: WeaponKind::Armed,
                source: WeaponSource::Parent("hrif".to_owned())
            }
        );

        let h08a = units.make("h08A").expect("h08A");
        assert_eq!(h08a.weapon.kind, WeaponKind::None, "hbla has rangeN1 = -");
        assert_eq!(
            h08a.weapon.source,
            WeaponSource::NoWeaponParent("hbla".to_owned())
        );
        assert_eq!(h08a.dmg, UA1B_MISSING);
        assert_eq!(h08a.rng, UA1R_MISSING);

        let registry = units.missing();
        assert!(
            !registry.contains("h011"),
            "a resolved range is not a defect"
        );
        assert!(!registry.contains("h05P"));
        let defects = registry.get("h08A").expect("h08A is reported");
        assert_eq!(defects.len(), 2);
        assert!(defects
            .iter()
            .all(|defect| defect.kind == WeaponDefectKind::NoWeaponByParent));
    }

    #[test]
    fn an_unresolved_parent_lands_in_the_registry_against_the_sentinel() {
        let base = BaseUnits::empty();
        let entries = [entry("zzzz", "hZZZ", &[])];
        let mut units = builder(&entries, &base);
        let unit = units.make("hZZZ").expect("hZZZ");
        assert_eq!(unit.rng, UA1R_MISSING);
        assert_eq!(unit.dmg, UA1B_MISSING);
        assert_eq!(unit.weapon.source, WeaponSource::Sentinel);
        let defects = units.missing().get("hZZZ").expect("reported");
        assert_eq!(defects.len(), 2);
        assert!(defects
            .iter()
            .all(|defect| defect.kind == WeaponDefectKind::FieldAbsent));
    }

    #[test]
    fn python_compat_reproduces_the_oracle_sentinels() {
        let base = BaseUnits::builtin();
        let entries = [h011(), h05p(), h08a()];
        let mut units = UnitBuilder::python_compat(&entries, &base);
        assert_eq!(units.make("h011").expect("h011").rng, UA1R_MISSING);
        let h05p = units.make("h05P").expect("h05P");
        assert_eq!(h05p.dmg, UA1B_MISSING);
        assert_eq!(h05p.rng, UA1R_MISSING);
        let h08a = units.make("h08A").expect("h08A");
        assert_eq!(h08a.weapon.source, WeaponSource::Sentinel);
        assert_eq!(units.missing().get("h05P").expect("reported").len(), 2);
        assert_eq!(units.missing().get("h08A").expect("reported").len(), 2);
    }

    #[test]
    fn defaults_follow_python_truthiness() {
        let base = BaseUnits::builtin();
        let entries = [entry(
            "hfoo",
            "hQQQ",
            &[
                ("ua1b", FieldValue::Int(0)),
                ("ua1d", FieldValue::Int(0)),
                ("ua1s", FieldValue::Float(0.0)),
                ("ua1c", FieldValue::Float(0.0)),
            ],
        )];
        // FOUNDATION 2026-11-17: the compat policy keeps the oracle's `or` defaults, so a zero
        // `ua1c` is the A9 default 1.0; the parent-chain policy resolves it through the parent
        // row like every other weapon field (`hfoo`'s `cool1` is 1.35).
        let mut compat = UnitBuilder::python_compat(&entries, &base);
        let unit = compat.make("hQQQ").expect("hQQQ");
        assert_eq!(unit.dmg, 0, "ua1b is not `or`-defaulted");
        assert_eq!((unit.dice, unit.sides), (1, 1), "0 -> 1");
        assert_eq!(unit.cd, 1.0, "0.0 -> 1.0 under the compat policy");

        let mut units = builder(&entries, &base);
        let unit = units.make("hQQQ").expect("hQQQ");
        assert_eq!(unit.dmg, 0, "the map's own ua1b survives a zero");
        assert_eq!((unit.dice, unit.sides), (1, 1), "0 -> 1 (the row is not a parent value)");
        assert_eq!(unit.cd, 1.35, "hfoo's cool1` resolves through the parent");
    }

    #[test]
    fn static_uabi_is_the_has_ability_baseline() {
        let base = BaseUnits::builtin();
        let entries = [entry(
            "hrif",
            "hABC",
            &[("uabi", FieldValue::Str("A0RN,A0NS".to_owned()))],
        )];
        let mut units = builder(&entries, &base);
        let unit = units.make("hABC").expect("hABC");
        assert!(unit.has_ability("A0RN"));
        assert!(!unit.has_ability("A0ZZ"));

        let mut unit = unit;
        assert_eq!(unit.ability_level("A0NS"), 1, "missing level reads 1");
        unit.ability_levels.insert("A0NS".to_owned(), 0);
        assert!(!unit.has_ability("A0NS"), "a stored level 0 is absent");
        unit.ability_levels.insert("A0NS".to_owned(), 2);
        unit.removed.insert("A0NS".to_owned());
        assert!(!unit.has_ability("A0NS"), "removal wins over the level");
        unit.abilities.insert("A0ZZ".to_owned());
        assert!(unit.has_ability("A0ZZ"), "script grants are visible");
    }

    #[test]
    fn assign_ids_stamps_in_army_order_and_rejects_duplicates() {
        let mut army = Army::new();
        army.push(Attacker::new("h001", 1, 1, 1, 1.0, 1.0));
        army.push(Attacker::new("h001", 1, 1, 1, 1.0, 1.0));
        assert_eq!(army.assign_ids().expect("fresh ids"), 3);
        assert_eq!(army.units[0].uid, 1);
        assert_eq!(army.units[1].uid, 2);

        let mut duplicate = Army::new();
        let mut first = Attacker::new("h001", 1, 1, 1, 1.0, 1.0);
        first.uid = 7;
        let mut second = Attacker::new("h001", 1, 1, 1, 1.0, 1.0);
        second.uid = 7;
        duplicate.push(first);
        duplicate.push(second);
        assert_eq!(
            duplicate.assign_ids(),
            Err(ArmyError::DuplicateId(7)),
            "the same id twice is the shared-object defect"
        );
    }

    #[test]
    fn unknown_rawcodes_are_errors() {
        let base = BaseUnits::builtin();
        let entries = [h011()];
        let mut units = builder(&entries, &base);
        assert_eq!(
            units.make("nope"),
            Err(UnitError::UnknownUnit("nope".to_owned()))
        );
    }

    #[test]
    fn the_builtin_table_covers_every_parent_the_map_uses() {
        // The 16 rows are the distinct `old` raws of the map's w3u table; see the module docs.
        assert_eq!(BASE_WEAPON_ROWS.len(), 16);
        let base = BaseUnits::builtin();
        assert_eq!(base.len(), 16);
        assert!(base.get("hrif").is_some_and(|row| row.range == Some(400.0)));
        assert!(base.get("hbla").is_some_and(BaseWeapon::is_weaponless));
    }

    fn unpack_dir() -> Option<std::path::PathBuf> {
        let mut here = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        loop {
            let candidate = here.join("waves/ordr-2331-rules/unpack");
            if candidate.join("war3map.w3u").is_file() {
                return Some(candidate);
            }
            if !here.pop() {
                return None;
            }
        }
    }

    #[test]
    fn the_real_table_resolves_every_weapon_field_through_its_parent() {
        // Counts measured by applying the same rule to the oracle's `parse_objects` view of this
        // map: 358 units carry both fields, 197 resolve from an armed parent, 853 have a weaponless
        // parent, 0 stay unresolved. The map is local (waves/ is not committed), so skip when it is
        // absent, like the citation fixture.
        let Some(unpack) = unpack_dir() else {
            eprintln!(
                "SKIP the_real_table_resolves_every_weapon_field_through_its_parent: \
                 map unpack not found"
            );
            return;
        };
        let bytes = std::fs::read(unpack.join("war3map.w3u")).expect("w3u");
        let entries = crate::objects::read_unit_entries(&bytes).expect("w3u parses");
        let base = BaseUnits::builtin();
        let mut units = UnitBuilder::new(&entries, &base);
        let (mut map, mut parent, mut none, mut sentinel) = (0, 0, 0, 0);
        for entry in &entries {
            let unit = units.make(&entry.new_id).expect("every entry builds");
            match unit.weapon.source {
                WeaponSource::Map => map += 1,
                WeaponSource::Parent(_) => parent += 1,
                WeaponSource::NoWeaponParent(_) => none += 1,
                WeaponSource::Sentinel => sentinel += 1,
            }
        }
        assert_eq!((map, parent, none, sentinel), (358, 197, 853, 0));
        assert_eq!(units.missing().len(), 853);
        assert!(units
            .missing()
            .iter()
            .flat_map(|(_, defects)| defects)
            .all(|defect| defect.kind == WeaponDefectKind::NoWeaponByParent));

        assert_eq!(units.make("h011").expect("h011").rng, 400.0);
        let h05p = units.make("h05P").expect("h05P");
        assert_eq!((h05p.dmg, h05p.rng), (16, 400.0));
        assert_eq!(
            units.make("h08A").expect("h08A").weapon.kind,
            WeaponKind::None
        );
    }

    /// Checkpoint 56: the `targs1` column, row by row, against the mirror's own text.
    ///
    /// The six armed parents carry a list and the nine weaponless ones the `_` "no restriction"
    /// row (an empty list here); the three differ from each other exactly as the mirror's cells do -
    /// `Hvwd` adds `wall`, the `hrif`/`nfgo`/`otbk` family can hit `air`, and `hfoo`/`hpea`/`ogru`
    /// cannot. A parent outside the sixteen has no stated list.
    #[test]
    fn the_base_weapon_targets_are_the_mirrors_targs1_cells() {
        let words = |parent: &str| base_weapon_targets(parent).unwrap_or_else(|| panic!("{parent}"));
        assert_eq!(words("Hvwd"), ["ground", "structure", "debris", "air", "item", "ward", "wall"]);
        for parent in ["hrif", "nfgo", "otbk"] {
            assert_eq!(words(parent), ["ground", "structure", "debris", "air", "item", "ward"], "{parent}");
        }
        for parent in ["hfoo", "hpea", "ogru"] {
            assert_eq!(words(parent), ["ground", "structure", "debris", "item", "ward"], "{parent}");
        }
        assert!(!words("hfoo").iter().any(|word| word == "air"), "the melee base does not hit air");
        for parent in ["ewsp", "hbla", "hhou", "hvlt", "ncp2", "ndog", "nfro", "nrac", "ushd"] {
            assert!(words(parent).is_empty(), "{parent} is weaponless: `_` is no restriction");
        }
        assert_eq!(base_weapon_targets("h001"), None, "a type is not a base row");
        // The table is keyed by the same sixteen parents [`BASE_WEAPON_ROWS`] carries.
        assert_eq!(BASE_WEAPON_TARGETS.len(), BASE_WEAPON_ROWS.len());
        for (parent, _) in BASE_WEAPON_ROWS {
            assert!(base_weapon_targets(parent).is_some(), "{parent} has no row");
        }
    }
}
