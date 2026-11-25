//! The army body's own engine kit that is neither an on-attack proc nor a cast the map's script
//! issues: the **order-only actives** a player can press, the **phoenix-fire volley**, the **orb of
//! fire** and the **tornado's damage pulse** (checkpoint 57).
//!
//! `docs/GATES_AUDIT_20261118.md` §2.1 named one item as the only thing keeping `story_portal` off
//! `EngineApprox`: "the army's own unissued casts at the stage - nine actives need an order the
//! episode never issues and three more need a geometry or a per-body tick the episode does not hold
//! for an army body". This module is the half of that item the port owns, and the audit's §2.2
//! records what each of the twelve bases turned out to be on the map's own rows.
//!
//! # What the map's rows actually carry (measured, `tests/diagnostic/diag_army_active_carriers.rs`)
//!
//! Twenty-four army-shaped `w3u` rows (`uabi` on a type whose parent chain reaches `hrif`) name one
//! of the twelve bases. Only **six** of them carry a number that lands:
//!
//! | row | base | number | how it fires |
//! |---|---|---|---|
//! | `h01G` `A0EQ` | `AHtb` | `Htb1` 10,000 | an order (`acdn` 25, `amcs` 0, `aran` 750) |
//! | `h017` `A0EA` | `Apxf` | `pxf1` 150 | by itself every `acdn` 0.2 in the base's `Area1` 600 |
//! | `h043` `A0GZ`/`A0H0` | `Apxf` | `pxf1` 132,500 | by itself every `acdn` 2.13 in `aare` 755 |
//! | `h02D` `A03T` | `AIfb` | `Idam` 2,500 | rides the carrier's swing, splash in `aare` 225 |
//! | `h03P` `A0BQ` | `Atdg` | `Tdg1` 20,000 | a 1 s pulse, building-only, in `aare` 900 |
//! | `h04J` `A0WJ` | `Atdg` | `Tdg1` 100,000 | the same, in `aare` 750 |
//!
//! The other eighteen rows write **0** in their own damage field - `AEfk` `Efk1` 0 on four rows,
//! `AHtc` `Htc1` 0 on four, `AOws` `Wrs1` 0 on three, `ACfb` `Htb1` 0 on four, `Afod` `Nfd1` 0 on
//! one - so a cast of one of them answers true and changes no number (the reading
//! `CastKind::Blizzard` already takes for its zero-damage rows). Four of those carriers
//! (`h0CN`, `h0A8`, `h0BR`, `h06G`) sit on no pool and no recipe result and are named by no script
//! site, so no modelled action can own them either
//! (`episode::tests::the_army_active_rows_and_their_carriers_are_the_ones_the_map_defines`).
//!
//! # The sources
//!
//! * **order-only actives**: the engine runs an ability from an order
//!   (`engine-external:order-only-ability`), so the port gives the army an explicit per-unit cast
//!   order (`cast:<uid>`) instead of inventing an auto-cast cadence. Damage and type are
//!   `engine-external:ability-damage-type` (`ATTACK_TYPE_NORMAL` with the base's own damage type),
//!   and `AHtb`'s type is `Sonic` (the same entry, and `engine-external:thunderbolt-rows`).
//! * **`Apxf`**: `engine-external:phoenix-fire` - "no order is involved; the carrier fires once per
//!   `acdn` at **every** body inside `aare` that its `atar` allows, for `pxf1`", priced as the
//!   carrier's own attack. The map's `A0EA` leaves `aare` alone, so the base row's `Area1` 600 and
//!   `Cool1` 0.5 are read base-then-row (`engine-external:ability-data-rows`, the reading `Aliq`'s
//!   `Dur1` already takes).
//! * **`AIfb`**: `engine-external:orb-of-fire` - the orb's `DataA` is a flat attack bonus (pickup
//!   applies it to `temporaryDamageBonus`) and it "uses its authored `Area` radius to splash
//!   [its own] damage to nearby enemies", excluding allies and units out of radius, on the normal
//!   attack-damage path; Hive 316271's row "Orb of Fire (splash only)" types the splash
//!   `Universal` (`DAMAGE_TYPE_UNIVERSAL`, armour-bypassing).
//! * **`Atdg`**: `engine-external:tornado-damage` - "1-second building-only damage pulses. The
//!   `Area` outer radius uses DataA DPS". `Tdg1` is `DataA` (`AbilityMetaData` `data` 1), so the
//!   pulse is `Tdg1` a second inside `aare` on a body the row's `atar` allows **that is a structure**.
//!   The episode holds no structure body: the live stage is `nfgo`, whose `utar` is not
//!   `structure` (`episode::tests::an_army_ability_lands_only_where_its_targets_allowed_says`), and
//!   no round unit is one
//!   (`episode::tests::the_tornado_pulse_lands_on_a_building_and_the_episode_holds_none`). The
//!   number is therefore priced and lands nowhere - the shape `CastKind::Stampede` records for its
//!   zero-damage lizards.

use super::*;

/// One order-only base an army body's `uabi` list can carry, with the numbers a
/// `war3map.w3a` row that leaves a field alone inherits from the base row.
///
/// Every number in this table is read from the same CASC `AbilityData.slk` mirror the repository
/// already cites (`engine-external:ability-data-rows`, commit `d1d0ba87`), and every damage field
/// name is `AbilityMetaData.slk`'s `data` index 1 (`DataA1`), which is the field the map writes as
/// `<code>1` (`Htb1`, `Efk1`, `Htc1`, `Wrs1`, `Nfd1`).
pub struct ArmyActiveRow {
    /// `war3map.w3a` base rawcode.
    pub base: &'static str,
    /// The level-1 field carrying the payload.
    pub damage_field: &'static str,
    /// The engine's damage type for that payload, or `None` when no registered source states one.
    /// A row of an untyped base is admitted only while its own number is **0** - nothing lands, so
    /// nothing needs a type (the rule this table's doc comment and `ArmyActive::admitted` carry).
    pub damage: Option<i32>,
    /// The order string the engine runs the base from (`engine-external:order-only-ability`).
    pub order: &'static str,
    /// The base row's `Area1` (`-` reads 0).
    pub base_area: f64,
    /// The base row's `Cool1`.
    pub base_cooldown: f64,
    /// The base row's `Rng1` (a unit-target cast's `aran` when the row leaves it alone).
    pub base_range: f64,
    /// The base row's `Dur1`/`HeroDur1`: the stun a bolt lands on a non-hero/hero body.
    pub base_duration: f64,
    pub base_hero_duration: f64,
    /// The base row's own `targs1`, the target list a row that writes no `atar` inherits (a
    /// `war3map.w3a` entry stores only its modifications). `_` reads as the empty list, which
    /// [`crate::spell::targets_allow_parts`] reads as the default categories - the cp55 reading of a
    /// Blizzard row's `_`.
    pub base_targets: &'static str,
}

/// The six order-only bases an army body on this map carries, plus the three the census found on
/// script dummies only (`ACbz`, `AOeq`, `ANcs` - zero army carriers), so a row of any of the nine
/// is priced the day a carrier appears.
///
/// `ACfb`'s `code` is `ANfb` ("Fire Bolt (creep)") in the same mirror, and
/// `engine-external:ability-damage-type` puts `Firebolt` under **Fire** - that is why the creep row
/// takes `DAMAGE_TYPE_FIRE` and not the hero `Awfb`'s.
pub const ARMY_ACTIVE_ROWS: &[ArmyActiveRow] = &[
    ArmyActiveRow {
        base: "AHtb",
        damage_field: "Htb1",
        damage: Some(crate::spell::DAMAGE_TYPE_SONIC),
        order: "thunderbolt",
        base_area: 0.0,
        base_cooldown: 9.0,
        base_range: 600.0,
        base_duration: 5.0,
        base_hero_duration: 3.0,
        base_targets: "air,ground,debris,enemy,neutral,organic",
    },
    ArmyActiveRow {
        base: "ACfb",
        damage_field: "Htb1",
        damage: Some(crate::spell::DAMAGE_TYPE_FIRE),
        order: "firebolt",
        base_area: 0.0,
        base_cooldown: 8.0,
        base_range: 800.0,
        base_duration: 2.0,
        base_hero_duration: 2.0,
        base_targets: "air,ground,organic,enemy,neutral",
    },
    ArmyActiveRow {
        base: "AEfk",
        damage_field: "Efk1",
        damage: Some(crate::spell::DAMAGE_TYPE_ENHANCED),
        order: "fanofknives",
        base_area: 400.0,
        base_cooldown: 9.0,
        base_range: 0.0,
        base_duration: 0.0,
        base_hero_duration: 0.0,
        base_targets: "air,ground,enemy,organic",
    },
    ArmyActiveRow {
        base: "AHtc",
        damage_field: "Htc1",
        damage: Some(crate::spell::DAMAGE_TYPE_SONIC),
        order: "thunderclap",
        base_area: 250.0,
        base_cooldown: 6.0,
        base_range: 0.0,
        base_duration: 5.0,
        base_hero_duration: 3.0,
        base_targets: "ground,neutral,organic",
    },
    ArmyActiveRow {
        base: "AOws",
        damage_field: "Wrs1",
        damage: Some(crate::spell::DAMAGE_TYPE_SONIC),
        order: "stomp",
        base_area: 250.0,
        base_cooldown: 6.0,
        base_range: 0.0,
        base_duration: 3.0,
        base_hero_duration: 2.0,
        base_targets: "ground,organic",
    },
    ArmyActiveRow {
        base: "Afod",
        damage_field: "Nfd1",
        damage: None,
        order: "fingerofdeath",
        base_area: 0.0,
        base_cooldown: 15.0,
        base_range: 800.0,
        base_duration: 0.0,
        base_hero_duration: 0.0,
        base_targets: "air,ground,nonhero,structure,ancient,nonancient",
    },
    ArmyActiveRow {
        base: "ACbz",
        damage_field: "Hbz2",
        damage: Some(crate::spell::DAMAGE_TYPE_COLD),
        order: "blizzard",
        base_area: 200.0,
        base_cooldown: 12.0,
        base_range: 800.0,
        base_duration: 0.0,
        base_hero_duration: 0.0,
        base_targets: "_",
    },
    ArmyActiveRow {
        base: "AOeq",
        damage_field: "Oeq1",
        damage: Some(crate::spell::DAMAGE_TYPE_UNIVERSAL),
        order: "earthquake",
        base_area: 250.0,
        base_cooldown: 90.0,
        base_range: 1000.0,
        base_duration: 25.0,
        base_hero_duration: 20.0,
        base_targets: "ground,structure,debris,tree",
    },
    ArmyActiveRow {
        base: "ANcs",
        damage_field: "Ncs1",
        damage: None,
        order: "clusterrockets",
        base_area: 200.0,
        base_cooldown: 6.0,
        base_range: 800.0,
        base_duration: 1.01,
        base_hero_duration: 1.01,
        base_targets: "ground,enemy,neutral,structure",
    },
];

/// One active an army body may be ordered to cast: the row's own numbers, resolved base-then-row.
#[derive(Debug, Clone, PartialEq)]
pub struct ArmyActive {
    pub ability: String,
    pub base: &'static str,
    /// The engine order the cast is (`IsImmediateOrder`/`IsTargetOrder` names it).
    pub order: &'static str,
    /// `Htb1`/`Efk1`/`Htc1`/`Wrs1`/`Nfd1`/`Hbz2`/`Oeq1`/`Ncs1` at level 1.
    pub damage: f64,
    /// The base's damage type, `None` while `damage` is 0 (nothing to type).
    pub damage_type: Option<i32>,
    /// `acdn` (else the base's `Cool1`).
    pub cooldown: f64,
    /// `aran` (else the base's `Rng1`).
    pub range: f64,
    /// `aare` (else the base's `Area1`).
    pub area: f64,
    /// `adur` (else the base's `Dur1`): the stun a bolt lands on a non-hero body.
    pub stun: f64,
    /// `amcs` at level 1. The army holds no mana pool, so a row that costs any mana is refused.
    pub cost: f64,
    /// `atar` at level 1.
    pub targets: Vec<String>,
}

impl ArmyActive {
    /// Whether the row can be carried at all.
    ///
    /// Three conditions, each one fail-closed: the army holds no mana pool, so a row that **costs**
    /// any mana is refused; a row that carries a **number** must have a base the registered
    /// damage-type table types; and a row that carries a number **and** an area is refused because
    /// the port prices no radial cast from an army body (the enumeration of bodies inside `aare` is
    /// not a shape any army-carried row on this map has - every damaging row writes `aare` 0).
    pub fn admitted(&self) -> bool {
        self.cost <= 0.0
            && (self.damage <= 0.0 || (self.damage_type.is_some() && self.area <= 0.0))
    }

    /// Whether a cast of this row lands anything.
    pub fn lands(&self) -> bool {
        self.damage > 0.0 && self.damage_type.is_some()
    }
}

/// One `Apxf` row an army body carries and fires by itself (`engine-external:phoenix-fire`).
#[derive(Debug, Clone, PartialEq)]
pub struct ArmyPhoenix {
    pub ability: String,
    /// `pxf1`.
    pub damage: f64,
    /// `aare`, else the base's `Area1` 600.
    pub radius: f64,
    /// `acdn`, else the base's `Cool1` 0.5.
    pub cooldown: f64,
    /// `atar`.
    pub targets: Vec<String>,
}

/// One `AIfb` (Orb of Fire) row an army body carries (`engine-external:orb-of-fire`).
#[derive(Debug, Clone, PartialEq)]
pub struct ArmyOrbFire {
    pub ability: String,
    /// `Idam`: the flat bonus the orb adds to the carrier's attack.
    pub bonus: f64,
    /// `aare`, else the base's `Area1` 140.
    pub radius: f64,
    /// `atar`.
    pub targets: Vec<String>,
}

/// One `Atdg` (Tornado Damage) row an army body carries (`engine-external:tornado-damage`).
#[derive(Debug, Clone, PartialEq)]
pub struct ArmyTornado {
    pub ability: String,
    /// `Tdg1`: `DataA`, the DPS of the outer band.
    pub dps: f64,
    /// `aare`, else the base's `Area1` 650.
    pub radius: f64,
    /// `atar`.
    pub targets: Vec<String>,
}

/// The `Apxf` base row's own `Area1` (`Cool1` 0.5), the numbers a row that leaves `aare`/`acdn`
/// alone inherits. Read from the same `AbilityData.slk` mirror as [`ARMY_ACTIVE_ROWS`].
pub const PHOENIX_FIRE_BASE_AREA: f64 = 600.0;
pub const PHOENIX_FIRE_BASE_COOLDOWN: f64 = 0.5;
/// The `Apxf` base row's own `targs1` (`ground,air,enemy`), which `h017`'s `A0EA` inherits - that
/// row writes no `atar`.
pub const PHOENIX_FIRE_BASE_TARGETS: &str = "ground,air,enemy";
/// The `AIfb` base row's own `targs1` (`ground,air,ward`).
pub const ORB_OF_FIRE_BASE_TARGETS: &str = "ground,air,ward";
/// The `Atdg` base row's own `targs1` (`structure,enemy`) - the stock building-only list beside the
/// pulse rule `engine-external:tornado-damage` states.
pub const TORNADO_BASE_TARGETS: &str = "structure,enemy";
/// The `AIfb` base row's own `Area1` 140 (a row that leaves `aare` alone inherits it).
pub const ORB_OF_FIRE_BASE_AREA: f64 = 140.0;
/// The `Atdg` base row's own `Area1` 650.
pub const TORNADO_BASE_AREA: f64 = 650.0;
/// The tornado's pulse interval: "1-second building-only damage pulses".
pub const TORNADO_PULSE_SECONDS: f64 = 1.0;

/// The `uabi` rows of every unit row, split into the four self-firing/castable kits this module
/// models. One walk, so the four tables cannot disagree about which row a type carries.
///
/// Fail-closed in the same way [`build_army_abilities`] is: a base this module does not price is
/// dropped, and a row whose number the table cannot type is dropped rather than guessed (only a
/// **zero** number is admitted untyped, because nothing lands).
pub(crate) struct ArmyKits {
    pub actives: BTreeMap<String, Vec<ArmyActive>>,
    pub phoenix: BTreeMap<String, Vec<ArmyPhoenix>>,
    pub orbs: BTreeMap<String, Vec<ArmyOrbFire>>,
    pub tornadoes: BTreeMap<String, Vec<ArmyTornado>>,
}

impl ArmyKits {
    pub(crate) fn build(units: &UnitFields, abilities: &AbilTable) -> Self {
        let mut actives: BTreeMap<String, Vec<ArmyActive>> = BTreeMap::new();
        let mut phoenix: BTreeMap<String, Vec<ArmyPhoenix>> = BTreeMap::new();
        let mut orbs: BTreeMap<String, Vec<ArmyOrbFire>> = BTreeMap::new();
        let mut tornadoes: BTreeMap<String, Vec<ArmyTornado>> = BTreeMap::new();
        for (raw, fields) in units {
            let abis = match fields.get("uabi") {
                Some(FieldValue::Str(text)) => text.clone(),
                _ => continue,
            };
            for ability in abis.split(',').filter(|entry| !entry.is_empty()) {
                let Some((original, _)) = abilities.get(ability) else {
                    continue;
                };
                let base = original.as_str();
                if let Some(active) = army_active(abilities, ability, base) {
                    actives.entry(raw.clone()).or_default().push(active);
                    continue;
                }
                if let Some(fire) = army_phoenix(abilities, ability, base) {
                    phoenix.entry(raw.clone()).or_default().push(fire);
                    continue;
                }
                if let Some(orb) = army_orb_fire(abilities, ability, base) {
                    orbs.entry(raw.clone()).or_default().push(orb);
                    continue;
                }
                if let Some(pulse) = army_tornado(abilities, ability, base) {
                    tornadoes.entry(raw.clone()).or_default().push(pulse);
                }
            }
        }
        Self {
            actives,
            phoenix,
            orbs,
            tornadoes,
        }
    }
}

/// The row's own `atar` words, split and trimmed, `_` dropped - the shape
/// [`ArmyAbilityHit::targets`] already carries. A row that writes no `atar` inherits the base
/// row's `targs1`, the same base-then-row rule the numbers take.
fn army_targets(abilities: &AbilTable, ability: &str, base_targets: &str) -> Vec<String> {
    let words = abil_value(abilities, ability, "atar", 1)
        .map(AbilValue::as_str)
        .unwrap_or_else(|| base_targets.to_owned());
    words
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty() && *word != "_")
        .map(str::to_owned)
        .collect()
}

fn army_number(abilities: &AbilTable, ability: &str, field: &str) -> Option<f64> {
    abil_value(abilities, ability, field, 1).and_then(AbilValue::as_f64)
}

/// One order-only active row, base-then-row like [`spell_bashes`]: a `war3map.w3a` entry stores
/// only its own modifications, so a row that leaves `adur`/`aran`/`aare`/`acdn` alone inherits the
/// base row's `Dur1`/`Rng1`/`Area1`/`Cool1`.
fn army_active(abilities: &AbilTable, ability: &str, base: &str) -> Option<ArmyActive> {
    let row = ARMY_ACTIVE_ROWS.iter().find(|row| row.base == base)?;
    let damage = army_number(abilities, ability, row.damage_field).unwrap_or(0.0);
    let active = ArmyActive {
        ability: ability.to_owned(),
        base: row.base,
        order: row.order,
        damage,
        damage_type: row.damage,
        cooldown: army_number(abilities, ability, "acdn").unwrap_or(row.base_cooldown),
        range: army_number(abilities, ability, "aran").unwrap_or(row.base_range),
        area: army_number(abilities, ability, "aare").unwrap_or(row.base_area),
        stun: army_number(abilities, ability, "adur").unwrap_or(row.base_duration),
        cost: army_number(abilities, ability, "amcs").unwrap_or(0.0),
        targets: army_targets(abilities, ability, row.base_targets),
    };
    active.admitted().then_some(active)
}

fn army_phoenix(abilities: &AbilTable, ability: &str, base: &str) -> Option<ArmyPhoenix> {
    if base != crate::spell::PHOENIX_FIRE_BASE {
        return None;
    }
    // `pxf2` (damage per second) is a field the engine's own tick never reads and the map leaves 0;
    // a row that carries it is refused rather than half-priced (`engine-external:phoenix-fire`).
    if army_number(abilities, ability, "pxf2").unwrap_or(0.0) != 0.0 {
        return None;
    }
    let damage = army_number(abilities, ability, "pxf1").unwrap_or(0.0);
    if damage <= 0.0 {
        return None;
    }
    Some(ArmyPhoenix {
        ability: ability.to_owned(),
        damage,
        radius: army_number(abilities, ability, "aare").unwrap_or(PHOENIX_FIRE_BASE_AREA),
        cooldown: army_number(abilities, ability, "acdn").unwrap_or(PHOENIX_FIRE_BASE_COOLDOWN),
        targets: army_targets(abilities, ability, PHOENIX_FIRE_BASE_TARGETS),
    })
}

/// `AIfb`'s own base rawcode. `spell::ORB_BASE` is `AIcb` (the corruption orb the spell layer
/// prices); the fire orb is a sibling on the same `AIDB` parent.
pub const ORB_OF_FIRE_BASE: &str = "AIfb";
pub const TORNADO_BASE: &str = "Atdg";

fn army_orb_fire(abilities: &AbilTable, ability: &str, base: &str) -> Option<ArmyOrbFire> {
    if base != ORB_OF_FIRE_BASE {
        return None;
    }
    let bonus = army_number(abilities, ability, "Idam").unwrap_or(0.0);
    if bonus <= 0.0 {
        return None;
    }
    Some(ArmyOrbFire {
        ability: ability.to_owned(),
        bonus,
        radius: army_number(abilities, ability, "aare").unwrap_or(ORB_OF_FIRE_BASE_AREA),
        targets: army_targets(abilities, ability, ORB_OF_FIRE_BASE_TARGETS),
    })
}

fn army_tornado(abilities: &AbilTable, ability: &str, base: &str) -> Option<ArmyTornado> {
    if base != TORNADO_BASE {
        return None;
    }
    let dps = army_number(abilities, ability, "Tdg1").unwrap_or(0.0);
    if dps <= 0.0 {
        return None;
    }
    Some(ArmyTornado {
        ability: ability.to_owned(),
        dps,
        radius: army_number(abilities, ability, "aare").unwrap_or(TORNADO_BASE_AREA),
        targets: army_targets(abilities, ability, TORNADO_BASE_TARGETS),
    })
}

/// The `atar` check an army body's own ability hit takes, with the words named directly.
///
/// The body of [`army_ability_allows`], split out so the cast/volley/pulse tables (which carry a
/// `Vec<String>` rather than an [`ArmyAbilityHit`]) ask the same question.
pub(crate) fn army_targets_allow(map: &MapData, targets: &[String], target_raw: &str) -> bool {
    let classes = map.spell_classes(target_raw);
    let targ: BTreeSet<&str> = classes
        .iter()
        .filter_map(|class| class.strip_prefix("targ:"))
        .collect();
    crate::spell::targets_allow_parts(targets, &targ, &classes, "enemy", true).unwrap_or(false)
}

/// Whether a body is a **building** in the port's own classification (`utar`/base `targType`).
///
/// `Atdg`'s pulses are building-only (`engine-external:tornado-damage`), so this is the class the
/// pulse asks about before it asks the row's `atar`.
pub(crate) fn body_is_structure(map: &MapData, raw: &str) -> bool {
    map.spell_classes(raw).contains("targ:structure")
}

// ---------------------------------------------------------------------------------------------
// The runtime half: the order the player issues, and the tick that serves it.
// ---------------------------------------------------------------------------------------------

/// The flat bonus every swing of `raw` carries from an `AIfb` row it holds (`Idam`).
///
/// An orb effect is engine-side and has no order of its own: "pickup applies `DataA` to
/// `temporaryDamageBonus`" (`engine-external:orb-of-fire`), so the bonus rides the attack the body
/// already makes, and the swing's own pricing (attack type, `A11S`, the row's armour) is what it
/// takes. `0.0` for every body without one, which is every body but `h02D`.
pub(crate) fn army_orb_bonus(map: &MapData, raw: &str) -> f64 {
    map.army_orb_fires
        .get(raw)
        .map(|rows| rows.iter().map(|row| row.bonus).sum())
        .unwrap_or(0.0)
}

/// The `AIfb` splash an orb's swing leaves on the other enemies inside `aare` of the struck body.
///
/// Hive 316271's row "Orb of Fire (splash only) ... Universal" types it
/// `DAMAGE_TYPE_UNIVERSAL` - the family that bypasses armour, so the attack x defence row applies
/// and no armour multiplies it (`episode::spell_damage`'s rule). The amount is the orb's own
/// `Idam`: two retail readings put the splash on the orb's own damage and not the hero's
/// ("it merely does a paltry 5 damage", "the splash damage is attached to the Fire Orb's own attack
/// power"), while OpenWarcraft3's "splash the primary attack's damage" says otherwise; the port
/// carries the orb's own number and records the third reading instead of averaging them
/// (`docs/engine-external-evidence.md` `engine-external:orb-of-fire`).
pub(crate) fn army_orb_splash(
    map: &MapData,
    state: &EpisodeState,
    attacker_raw: &str,
    target: usize,
    now: f64,
    round: u32,
) -> Vec<(usize, f64)> {
    let rows = match map.army_orb_fires.get(attacker_raw) {
        Some(rows) => rows,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    let point = pos_at(state.line[target].position);
    for row in rows {
        for (index, lane_row) in state.line.iter().enumerate() {
            if index == target {
                continue;
            }
            let neighbour_raw = lane_row
                .boss_raw
                .as_deref()
                .unwrap_or_else(|| map.round_unit(round).unwrap_or_default());
            if dist(pos_at(lane_row.position), point) > row.radius {
                continue;
            }
            if !army_targets_allow(map, &row.targets, neighbour_raw) {
                continue;
            }
            let armor = state.lane_armor(map, index, now);
            let amount = spell_damage(
                map,
                row.bonus as f32,
                crate::spell::ATTACK_TYPE_SPELLS,
                crate::spell::DAMAGE_TYPE_UNIVERSAL,
                neighbour_raw,
                armor,
            );
            out.push((index, amount));
        }
    }
    out
}

impl EpisodeState {
    /// Record the player's `cast:<uid>` order for the turn the environment is about to advance.
    ///
    /// The engine runs an order-only ability **from an order**
    /// (`engine-external:order-only-ability`), and the map's own script issues its casts to
    /// script-created helpers, never to a player's body - which is exactly the gap this closes:
    /// the player (the agent) is the one who presses the button, so the port keeps the order and
    /// [`RoundCombat::run_army_kit`] serves it on the engine's own terms.
    ///
    /// `ability` names the row to cast; `None` picks the body's first row that lands a number, else
    /// its first row at all (a cast that lands nothing is still a cast - the reading
    /// `CastKind::Blizzard`'s zero-damage rows take). Returns `false` when the body is not in the
    /// army, holds no priced active, or the run is the `compat` profile.
    pub fn order_army_cast(&mut self, uid: UnitId, ability: Option<&str>) -> bool {
        if self.config.profile != "autonomous" {
            return false;
        }
        let Some(unit) = self.army.get(uid) else {
            return false;
        };
        if unit.has_ability("A0TJ") {
            return false;
        }
        let raw = unit.raw.clone();
        let Some(rows) = self.map.army_actives.get(&raw) else {
            return false;
        };
        let chosen = match ability {
            Some(name) => rows.iter().find(|row| row.ability == name),
            None => rows
                .iter()
                .find(|row| row.lands())
                .or_else(|| rows.first()),
        };
        let Some(chosen) = chosen else {
            return false;
        };
        self.army_cast_orders.insert(uid, chosen.ability.clone());
        true
    }

    /// The game time `uid` may cast `ability` again (`acdn`), or `None` while it never has.
    pub fn army_kit_ready_at(&self, uid: UnitId, ability: &str) -> Option<f64> {
        self.army_kit_next
            .get(&(uid, ability.to_owned()))
            .copied()
    }
}

impl RoundCombat {
    /// Serve the army's own kit for one tick: the standing `cast:<uid>` orders, the phoenix-fire
    /// volleys and the tornado's pulse (checkpoint 57).
    ///
    /// Every row here is `autonomous` only, so the compat golden replay is untouched, and none of
    /// the clocks is serialised.
    ///
    /// * an **order-only active** is served at the first tick where the body is alive, not stunned,
    ///   the row's `acdn` is up and a legal target exists - the live stage while `story_gate` holds
    ///   (the same contact the swing arm uses: the story model holds no per-body distance, so a body
    ///   that may strike the stage may aim a cast at it), else the nearest lane row inside `aran`
    ///   (or inside `aare` for the self-centred bases, whose `Rng1` is `-`);
    /// * a **phoenix volley** fires every `acdn` at every body inside `aare` its `atar` allows,
    ///   from the carrier's own point, priced as the carrier's own attack
    ///   (`engine-external:phoenix-fire`);
    /// * the **tornado** pulses `Tdg1` a second inside `aare`, building-only
    ///   (`engine-external:tornado-damage`), so it lands only on a body `body_is_structure` admits.
    pub(crate) fn run_army_kit(&mut self, state: &mut EpisodeState, t: f64, story_gate: bool) {
        if state.config.profile != "autonomous" {
            return;
        }
        let map = self.map;
        let now = self.round_game_t0 + t;
        let lane_raw = self.lane_raw;
        let stage = if (0..14).contains(&state.story_stage) && state.story_pending < 0 {
            let index = state.story_stage as usize;
            Some((index, STAGES[index].unit))
        } else {
            None
        };
        let mut hits: BTreeMap<usize, f64> = BTreeMap::new();
        let mut stage_hits: f64 = 0.0;
        let mut stage_incoming = IncomingAttack::Other;
        let count = state.army.units.len();
        self.lane_armors_valid = false;
        for index in 0..count {
            let uid = state.army.units[index].uid;
            if state.army.units[index].has_ability("A0TJ")
                || state.hidden_air_raid.contains(&uid)
                || self.unit_hidden_return.get(index).copied().unwrap_or(0.0) > 1e-9
                || self.unit_story_return.get(index).copied().unwrap_or(0.0) > 1e-9
            {
                continue;
            }
            let caster_at_oc = self.unit_at_oc.get(index).copied().unwrap_or(false);
            let position = state.army.units[index].position;
            let spell_stunned = !state.spell_buffs.is_empty() && {
                let key = crate::spell::body_key(crate::spell::Body::Army(uid));
                state.spell_stunned(key, now) || state.spell_ethereal(key, now).is_some()
            };
            let stunned = state.army.units[index].stun.is_stunned(t) || spell_stunned;
            let has_cast_order = !stunned && state.army_cast_orders.contains_key(&uid);
            let has_phx = map.army_phoenix.contains_key(&state.army.units[index].raw);
            let has_tor = map.army_tornadoes.contains_key(&state.army.units[index].raw);
            if !has_cast_order && !has_phx && !has_tor {
                continue;
            }
            let raw = state.army.units[index].raw.clone();

            // (1) The order-only actives: the standing order the player issued.
            if has_cast_order {
                if let Some(ability) = state.army_cast_orders.get(&uid).cloned() {
                    if let Some(row) = map
                        .army_actives
                        .get(&raw)
                        .and_then(|rows| rows.iter().find(|row| row.ability == ability))
                    {
                        let ready = state
                            .army_kit_ready_at(uid, &ability)
                            .is_none_or(|next| next <= now + 1e-9);
                        if ready {
                            if let Some(target) = army_cast_target(
                                map,
                                state,
                                index,
                                row,
                                &stage,
                                story_gate && caster_at_oc,
                                caster_at_oc,
                            ) {
                                let landed = self.army_cast(state, index, row, &target, &mut hits, now);
                                if landed {
                                    self.lane_armors_valid = false;
                                    state
                                        .army_kit_next
                                        .insert((uid, ability.clone()), now + row.cooldown);
                                    state.army_cast_orders.remove(&uid);
                                }
                            }
                        }
                    } else {
                        // The body no longer carries the row it was ordered to cast (a fusion, a
                        // removal): the order is dropped rather than held forever.
                        state.army_cast_orders.remove(&uid);
                    }
                }
            }

            // (2) The phoenix volleys: no order, one per `acdn`, single nearest valid body inside `aare`, Spell/Fire.
            if let Some(rows) = map.army_phoenix.get(&raw) {
                for row in rows {
                    let ready = state
                        .army_kit_ready_at(uid, &row.ability)
                        .is_none_or(|next| next <= now + 1e-9);
                    if !ready {
                        continue;
                    }
                    state
                        .army_kit_next
                        .insert((uid, row.ability.clone()), now + row.cooldown.max(0.0));
                    self.ensure_lane_armors(state, now);
                    let mut best_dist = f64::INFINITY;
                    let mut best_lane: Option<(usize, &str)> = None;
                    if !caster_at_oc {
                        for (row_index, lane_row) in state.line.iter().enumerate() {
                            let d = dist(position, pos_at(lane_row.position));
                            if d > row.radius {
                                continue;
                            }
                            let target_raw = lane_row.boss_raw.as_deref().unwrap_or(lane_raw);
                            if !army_targets_allow(map, &row.targets, target_raw) {
                                continue;
                            }
                            if d < best_dist {
                                best_dist = d;
                                best_lane = Some((row_index, target_raw));
                            }
                        }
                    }
                    let mut hit_stage: Option<(usize, &str)> = None;
                    if let (Some((stage_index, stage_unit)), true) = (stage, story_gate && caster_at_oc) {
                        if let Some(layer_point) = map
                            .spell_layer()
                            .ok()
                            .map(|layer| (f64::from(layer.stage_xy.0), f64::from(layer.stage_xy.1)))
                        {
                            let d = dist(position, layer_point);
                            if d <= row.radius
                                && d < best_dist
                                && army_targets_allow(map, &row.targets, stage_unit)
                            {
                                best_lane = None;
                                hit_stage = Some((stage_index, stage_unit));
                            }
                        }
                    }
                    if let Some((row_index, target_raw)) = best_lane {
                        let armor = self.lane_armors_cache[row_index];
                        let key = crate::spell::lane_key(row_index, state.line[row_index].sid);
                        let base = spell_damage(
                            map,
                            row.damage as f32,
                            crate::spell::ATTACK_TYPE_SPELLS,
                            crate::spell::DAMAGE_TYPE_FIRE,
                            target_raw,
                            armor,
                        );
                        let eth = state.spell_ethereal_taken(
                            map,
                            key,
                            now,
                            Some(crate::misc::AttackKind::Spells),
                            crate::spell::DAMAGE_TYPE_FIRE,
                        );
                        let tk = state.lane_taken_scale(map, row_index, IncomingAttack::Magic);
                        let inc = 1.0 + state.spell_damage_increase(key, now);
                        *hits.entry(row_index).or_insert(0.0) += base * eth * tk * inc;
                    } else if let Some((stage_index, stage_unit)) = hit_stage {
                        let key = crate::spell::stage_body_key(stage_index);
                        let base = spell_damage(
                            map,
                            row.damage as f32,
                            crate::spell::ATTACK_TYPE_SPELLS,
                            crate::spell::DAMAGE_TYPE_FIRE,
                            stage_unit,
                            state.stage_armor(map, now),
                        );
                        let eth = state.spell_ethereal_taken(
                            map,
                            key,
                            now,
                            Some(crate::misc::AttackKind::Spells),
                            crate::spell::DAMAGE_TYPE_FIRE,
                        );
                        let tk = state.stage_a04r_scale(map, IncomingAttack::Magic);
                        let inc = 1.0 + state.spell_damage_increase(key, now);
                        stage_hits += base * eth * tk * inc;
                        stage_incoming = IncomingAttack::Magic;
                    }
                }
            }

            // (3) The tornado: a 1 s pulse, building-only.
            if let Some(rows) = map.army_tornadoes.get(&raw) {
                for row in rows {
                    let ready = state
                        .army_kit_ready_at(uid, &row.ability)
                        .is_none_or(|next| next <= now + 1e-9);
                    if !ready {
                        continue;
                    }
                    state.army_kit_next.insert(
                        (uid, row.ability.clone()),
                        now + TORNADO_PULSE_SECONDS,
                    );
                    self.ensure_lane_armors(state, now);
                    if !caster_at_oc {
                        for (row_index, lane_row) in state.line.iter().enumerate() {
                            let target_raw = lane_row.boss_raw.as_deref().unwrap_or(lane_raw);
                            if !body_is_structure(map, target_raw) {
                                continue;
                            }
                            if dist(position, pos_at(lane_row.position)) > row.radius {
                                continue;
                            }
                            if !army_targets_allow(map, &row.targets, target_raw) {
                                continue;
                            }
                            let armor = self.lane_armors_cache[row_index];
                            let key = crate::spell::lane_key(row_index, lane_row.sid);
                            let amount = spell_damage(
                                map,
                                row.dps as f32,
                                crate::spell::ATTACK_TYPE_SPELLS,
                                crate::spell::DAMAGE_TYPE_FORCE,
                                target_raw,
                                armor,
                            ) * (1.0 + state.spell_damage_increase(key, now));
                            *hits.entry(row_index).or_insert(0.0) += amount;
                        }
                    }
                    if let (Some((stage_index, stage_unit)), true) = (stage, story_gate && caster_at_oc) {
                        if body_is_structure(map, stage_unit)
                            && army_targets_allow(map, &row.targets, stage_unit)
                        {
                            let key = crate::spell::stage_body_key(stage_index);
                            stage_hits += spell_damage(
                                map,
                                row.dps as f32,
                                crate::spell::ATTACK_TYPE_SPELLS,
                                crate::spell::DAMAGE_TYPE_FORCE,
                                stage_unit,
                                state.stage_armor(map, now),
                            ) * (1.0 + state.spell_damage_increase(key, now));
                            stage_incoming = IncomingAttack::Magic;
                        }
                    }
                }
            }
        }

        // The lane hits land in descending row order, the way every other site applies a batch.
        let mut indices: Vec<usize> = hits.keys().copied().collect();
        indices.sort_unstable_by(|a, b| b.cmp(a));
        let mut dead: Vec<usize> = Vec::new();
        for index in indices {
            if index >= state.line.len() {
                continue;
            }
            let amount = hits[&index] * state.line[index].a11y.damage_taken(now);
            state.line[index].hp -= amount;
            if state.line[index].hp <= 0.0 {
                dead.push(index);
            }
        }
        for index in dead {
            let row = state.line.remove(index);
            self.lane_row_died(state, &row, t);
        }
        if stage_hits > 0.0 {
            state.damage_story_at(stage_hits, stage_incoming, now);
        }
    }

    /// Land one `cast:<uid>` order's payload on the target [`army_cast_target`] chose.
    ///
    /// Only the shapes the map's own army rows have are priced: a **single-target** row
    /// (`aare` 0, so `A0EQ`) lands its `Htb1` on the body it was aimed at, and a row that carries
    /// **no** number answers true and lands nothing. A row that carries a number **and** an area
    /// (`AEfk`'s `Efk1` with a radius, if a later map row wrote one) is refused rather than
    /// half-priced: the port prices no radial cast from an army body, and the fail-closed answer is
    /// the one `spell_order_only_kits` already takes. The bolt's `adur` stun is carried in the row
    /// and lands nowhere: a lane row deals no damage in this model and the stage body cannot attack
    /// (`uaen` 0), so a stun has no term to remove.
    fn army_cast(
        &mut self,
        state: &mut EpisodeState,
        caster: usize,
        row: &ArmyActive,
        target: &ArmyCastTarget,
        hits: &mut BTreeMap<usize, f64>,
        now: f64,
    ) -> bool {
        if !row.lands() {
            return true;
        }
        let Some(damage_type) = row.damage_type else {
            return true;
        };
        let body = match target {
            ArmyCastTarget::Stage => crate::spell::Body::Stage,
            ArmyCastTarget::Lane(index) => crate::spell::Body::Lane(*index),
        };
        let effect = crate::spell::Effect::Damage {
            target: body,
            amount: row.damage as f32,
            attack: crate::spell::ATTACK_TYPE_SPELLS,
            damage: damage_type,
        };
        // `spell_apply` is the one function every ability hit takes, so `A04Q`/`A04R`, the berserk
        // mark and the ethereal table are the ones this hit gets.
        self.spell_apply(state, vec![effect], hits, now, "army cast", Some(caster));
        true
    }
}

/// What an `cast:<uid>` order is aimed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArmyCastTarget {
    /// The live story body. The story model holds no per-body distance, so a body that may strike
    /// the stage may aim a cast at it - the same contact the swing arm takes.
    Stage,
    /// A lane row, chosen by the nearest-first rule inside `aran` (or inside `aare` for the
    /// self-centred bases).
    Lane(usize),
}

/// Choose the target of one cast, or `None` while nothing legal is in reach.
fn army_cast_target(
    map: &MapData,
    state: &EpisodeState,
    caster: usize,
    row: &ArmyActive,
    stage: &Option<(usize, &'static str)>,
    story_gate: bool,
    caster_at_oc: bool,
) -> Option<ArmyCastTarget> {
    if caster_at_oc {
        if let (Some((_, stage_unit)), true) = (stage, story_gate) {
            if army_targets_allow(map, &row.targets, stage_unit) {
                return Some(ArmyCastTarget::Stage);
            }
        }
        return None;
    }
    let lane_raw = map.round_unit(state.round).unwrap_or_default();
    let position = state.army.units[caster].position;
    let radius = if row.range > 0.0 { row.range } else { row.area };
    if radius <= 0.0 {
        return None;
    }
    let mut best: Option<(f64, usize)> = None;
    for (index, lane_row) in state.line.iter().enumerate() {
        let target_raw = lane_row.boss_raw.as_deref().unwrap_or(lane_raw);
        if !army_targets_allow(map, &row.targets, target_raw) {
            continue;
        }
        let distance = dist(position, pos_at(lane_row.position));
        if distance > radius {
            continue;
        }
        if best.is_none_or(|(best_distance, _)| distance < best_distance) {
            best = Some((distance, index));
        }
    }
    best.map(|(_, index)| ArmyCastTarget::Lane(index))
}
