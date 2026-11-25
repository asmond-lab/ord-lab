//! Trait use (`trait:<spell>@<uid>`), from `ordr/traits.py`, `ordr/trait_use.py`,
//! `ordr/trait_skills.py` and the trait half of `ordr/unit_state.py`.
//!
//! Two layers live here, and they are different mechanisms in the map:
//!
//! 1. **The simulator's trait model** ([`spells_for_track`], [`can_use`], [`apply_trait`],
//!    [`attacker_skill`]) is the `unit_state.SUPPORTED_TRAITS` subset: three spells whose handler
//!    bodies were read by hand. A use costs [`TRAIT_COST_POINTS`], raises the listed abilities by
//!    one, and removes the cast ability from that unit for good. The combat effect of the granted
//!    ability is a separate question ([`EffectStatus`]): only `A0RN` scales a verified proc chance,
//!    so the default `verified` track exposes only it.
//! 2. **The map's own handler table** ([`TraitBook`]) is extracted from the script's
//!    `Kdt(12,$spell,var)` registrations and the bodies that spend `FOOD_USED` by four
//!    ([`TraitHandlerRow`]). `traits.py` exposes it as `handlers()`; the oracle's env never calls
//!    it, so the compat profile keeps only layer 1's three spells and the autonomous profile runs
//!    the full table (see `env::use_trait`).
//!
//! # RNG
//!
//! [`A11yPulse::tick`] is the module's only draw site, and it mirrors `o3o` :62346-:62399 exactly:
//! one `yto` for the blast yaw (`hBF(as,0,yto(-25.,25.))` :62362) and one `yto` per target for
//! the blast damage (`aVo(...,350000.,1.,1.50,...)` :15487, whose `aVo` :4480 calls `yto`). The
//! two run in that order only when `RR` reaches 10, so a caller steps the shared stream with
//! [`crate::rng::SharedOi`] through [`A11yPulse::tick`] instead of calling `rolled_factor` itself.
//! Nothing else here draws: the trait handlers contain no `Mto` call, and [`attacker_skill`] only
//! replaces a chance with a table value.
//!
//! # Iteration order
//!
//! [`TRAIT_SPECS`] is the literal order of `trait_skills.TRAIT_SKILLS`; [`trait_procs`] assigns
//! per unit with last-writer-wins, exactly like Python's `out[unit] = ...`. The result is returned
//! as a `BTreeMap` because no consumer iterates it (`skills()` only calls `setdefault` per unit and
//! `unit_state` only calls `.get(raw)`), so sorted order cannot leak into a number. Every place the
//! oracle sorts (`spells()`, casters, rows by spell) sorts here too.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cite::Cite;
use crate::episode::rolled_factor;
use crate::objects::{read_unit_entries, FieldValue, UnitEntry, UnitFieldsError};
use crate::rng::SharedOi;
use crate::unit::Attacker;
use crate::unpack::h;

/// Point cost of one trait use (`TRAIT_COST_POINTS = 4`, `:62062`).
pub const TRAIT_COST_POINTS: u32 = 4;

/// Which set of traits the simulator exposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TraitTrack {
    /// `verified`: only traits whose effect is at least partly script-verified.
    #[serde(rename = "verified")]
    Verified,
    /// `tooltip-experimental`: also exposes the tooltip-only rows and uses rank-2 procs.
    #[serde(rename = "tooltip-experimental")]
    TooltipExperimental,
}

impl TraitTrack {
    pub const ALL: [TraitTrack; 2] = [Self::Verified, Self::TooltipExperimental];

    /// The config string the oracle stores (`config.trait_effect_track`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::TooltipExperimental => "tooltip-experimental",
        }
    }
}

impl fmt::Display for TraitTrack {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for TraitTrack {
    type Err = TraitError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "verified" => Ok(Self::Verified),
            "tooltip-experimental" => Ok(Self::TooltipExperimental),
            other => Err(TraitError::UnknownTrack(other.to_owned())),
        }
    }
}

// ---------------------------------------------------------------------------
// `unit_state.SUPPORTED_TRAITS` / `TRAIT_EFFECT`
// ---------------------------------------------------------------------------

/// One trait whose cast body the oracle models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedTrait {
    /// Cast ability.
    pub spell: &'static str,
    /// Unit that carries it.
    pub caster: &'static str,
    /// Abilities the handler raises by one (`IncUnitAbilityLevel`).
    pub increments: &'static [&'static str],
    /// Ability whose level gates the effect.
    pub proc_ability: &'static str,
}

/// The three hand-read traits, in `SUPPORTED_TRAITS` insertion order.
pub const SUPPORTED_TRAITS: &[SupportedTrait] = &[
    SupportedTrait {
        spell: "A0RN", // HFo, :14447
        caster: "h05C",
        increments: &["A0NS", "A0NR"],
        proc_ability: "A0NR",
    },
    SupportedTrait {
        spell: "A0SF", // PHt, :24061
        caster: "h04A",
        increments: &["A0SD"],
        proc_ability: "A0SD",
    },
    SupportedTrait {
        spell: "A12I", // kno, :57159
        caster: "H0B4",
        increments: &["A10E", "A10F"],
        proc_ability: "A10E",
    },
];

/// How much of a trait's combat effect the oracle models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectStatus {
    /// Part of the effect is script-verified and the verified part is applied.
    PartialScriptVerified,
    /// The script disagrees with the tooltip, so the default track applies no change.
    Unverified,
}

/// `TRAIT_EFFECT` for one spell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraitEffect {
    pub spell: &'static str,
    pub status: EffectStatus,
    /// `(base, per level)`, in per-mille.
    pub chance_per_mille: Option<(u32, u32)>,
}

/// `unit_state.TRAIT_EFFECT`.
pub const TRAIT_EFFECTS: &[TraitEffect] = &[
    TraitEffect {
        spell: "A0RN",
        status: EffectStatus::PartialScriptVerified,
        // xQo :76918 `if QQo<=75+25*(GetUnitAbilityLevel(BFo,$41304e52)-1) then`:
        // `QQo` is the `Mto(1,1000)` draw and `$41304e52` is the `A0NR` rawcode.
        chance_per_mille: Some((75, 25)),
    },
    TraitEffect {
        spell: "A0SF",
        status: EffectStatus::Unverified,
        chance_per_mille: None,
    },
    TraitEffect {
        spell: "A12I",
        status: EffectStatus::Unverified,
        chance_per_mille: None,
    },
];

fn supported(spell: &str) -> Option<&'static SupportedTrait> {
    SUPPORTED_TRAITS.iter().find(|entry| entry.spell == spell)
}

fn supported_for_raw(raw: &str) -> Option<&'static SupportedTrait> {
    SUPPORTED_TRAITS.iter().find(|entry| entry.caster == raw)
}

fn effect(spell: &str) -> Option<&'static TraitEffect> {
    TRAIT_EFFECTS.iter().find(|entry| entry.spell == spell)
}

/// `unit_state.spells_for_track`: every supported spell the track exposes, in table order.
pub fn spells_for_track(track: TraitTrack) -> Vec<&'static str> {
    SUPPORTED_TRAITS
        .iter()
        .filter(|entry| {
            track == TraitTrack::TooltipExperimental
                || effect(entry.spell)
                    .is_some_and(|effect| effect.status != EffectStatus::Unverified)
        })
        .map(|entry| entry.spell)
        .collect()
}

/// `unit_state.can_use`: the map gate only (caster, a real uid, four points, not already cast).
pub fn can_use(attacker: &Attacker, spell: &str, points: u32, track: TraitTrack) -> bool {
    let Some(spec) = supported(spell) else {
        return false;
    };
    spells_for_track(track).contains(&spell)
        && attacker.uid > 0
        && attacker.raw == spec.caster
        && points >= TRAIT_COST_POINTS
        && !attacker.removed.contains(spell)
}

/// `unit_state.apply_trait`: raise every listed ability by one and remove the cast ability.
pub fn apply_trait(attacker: &mut Attacker, spell: &str) -> Result<(), TraitError> {
    let spec = supported(spell).ok_or_else(|| TraitError::UnknownSpell(spell.to_owned()))?;
    if attacker.raw != spec.caster {
        return Err(TraitError::WrongCaster {
            unit: attacker.raw.clone(),
            spell: spell.to_owned(),
        });
    }
    for ability in spec.increments {
        let level = attacker
            .ability_levels
            .entry((*ability).to_owned())
            .or_insert(1);
        *level += 1;
    }
    attacker.removed.insert(spell.to_owned());
    Ok(())
}

/// `unit_state.attacker_skill`: the proc for this attacker under its own ability state.
///
/// A fresh unit (`ability_levels` empty) or a raw that is not a trait carrier keeps the type-level
/// proc. At the gating ability's level 2+, the `verified` track replaces the chance with
/// `(base + per_level * (level - 1)) / 1000`; the `tooltip-experimental` track switches to the
/// rank-2 table. Unverified traits never change the proc on the default track.
pub fn attacker_skill(
    attacker: &Attacker,
    skills_table: &BTreeMap<String, ProcSkill>,
    track: TraitTrack,
) -> Option<ProcSkill> {
    let base = || skills_table.get(&attacker.raw).cloned();
    if attacker.ability_levels.is_empty() {
        return base();
    }
    let Some(spec) = supported_for_raw(&attacker.raw) else {
        return base();
    };
    let level = attacker.ability_level(spec.proc_ability);
    if level < 2 {
        return base();
    }
    if track == TraitTrack::TooltipExperimental {
        return rank2_procs().get(&attacker.raw).cloned();
    }
    let effect = effect(spec.spell).expect("every supported spell carries an effect row");
    let proc = base()?;
    if effect.status == EffectStatus::Unverified {
        return Some(proc);
    }
    let (per_level_base, per_level_step) = effect
        .chance_per_mille
        .expect("a verified effect carries its chance table");
    let chance =
        (f64::from(per_level_base) + f64::from(per_level_step) * f64::from(level - 1)) / 1000.0;
    Some(proc.with_chance(chance))
}

// ---------------------------------------------------------------------------
// `skills.ProcSkill` and `trait_skills.trait_procs`
// ---------------------------------------------------------------------------

/// The oracle's frozen `ProcSkill` (`ordr/skills.py`).
///
/// `trait_skills.trait_procs` sets only `unit`, `chance`, `damage`, `radius` and `spell = true`; the
/// remaining fields keep the dataclass defaults and exist so the eventual `skills.rs` port can reuse
/// this type without moving numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcSkill {
    pub unit: String,
    pub chance: f64,
    pub damage: f64,
    pub radius: f64,
    /// Historical E9 bypass-candidate tag, not the mitigation switch.
    pub spell: bool,
    /// AoE action damage applied to every unit in radius.
    pub secondary: f64,
    pub lo: f64,
    pub hi: f64,
    /// Unscaled AoE component added to every unit in radius.
    pub flat: f64,
    /// One roll per proc shared by all targets.
    pub roll_once: bool,
    /// Literal `DAMAGE_TYPE_*` for the primary hit; `None` is undecoded.
    pub damage_type: Option<String>,
    /// Same, for the AoE action damage.
    pub secondary_type: Option<String>,
    /// Literal `ATTACK_TYPE_*` the row's own call site pays the primary hit with; `None` keeps the
    /// pre-checkpoint-59 reading (no attack-type factor). A JASS attack type, so
    /// `ATTACK_TYPE_NORMAL` is the object editor's `spells` column
    /// ([`crate::misc::AttackKind::from_jass`]).
    #[serde(default)]
    pub attack: Option<String>,
    /// Same, for the AoE action damage.
    #[serde(default)]
    pub secondary_attack: Option<String>,
    /// Same, for the unscaled point hit `flat` adds and for the `boss_pct` extra.
    #[serde(default)]
    pub flat_attack: Option<String>,
    /// Fraction of the target's current health added as boss-only bonus damage (`h0CK` `Vqt`
    /// `:31653`). Field default keeps every trait proc at zero.
    #[serde(default)]
    pub boss_pct: f64,
}

impl ProcSkill {
    /// A trait proc: defaults for every field except the four the table supplies.
    pub fn new(unit: impl Into<String>, chance: f64, damage: f64, radius: f64) -> Self {
        Self {
            unit: unit.into(),
            chance,
            damage,
            radius,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: None,
            secondary_type: None,
            attack: None,
            secondary_attack: None,
            flat_attack: None,
            boss_pct: 0.0,
        }
    }

    /// `dataclasses.replace(proc, chance = ...)`.
    pub fn with_chance(mut self, chance: f64) -> Self {
        self.chance = chance;
        self
    }
}

/// One value `trait_skills._at` may return for a read key.
#[derive(Debug, Clone, Copy)]
enum TraitValue {
    /// A number used at every rank.
    Scalar(f64),
    /// Rank-keyed numbers; a missing rank falls back to rank 1.
    Ranks(&'static [(u32, f64)]),
    /// `{"flat", "scale"}`: `_at` returns `value.get(1)`, i.e. nothing, so it never reaches `_mean`.
    /// The payload is kept so the table stays the map's data; `#[allow(dead_code)]` records that
    /// the oracle can never read it either.
    #[allow(dead_code)]
    Flat { flat: f64, scale: (f64, f64) },
    /// `{"flat": {rank: n}, "scale"}`: same `_at` miss as [`TraitValue::Flat`].
    #[allow(dead_code)]
    RankedFlat {
        flat: &'static [(u32, f64)],
        scale: (f64, f64),
    },
    /// `{1: {"flat", "scale"}}`: `_at` returns the inner dict, the one shape `_mean` flattens.
    Mean { flat: f64, scale: (f64, f64) },
}

/// What `_at` produced: a number, or the flat/scale dict `_mean` knows how to average.
#[derive(Debug, Clone, Copy)]
enum AtValue {
    Number(f64),
    Mean { flat: f64, scale: (f64, f64) },
}

/// One `TRAIT_SKILLS` entry with the values `ordr/trait_skills.py` decodes.
///
/// [`trait_procs`] reads only the chance, damage, radius and `hits` keys. Every other decoded key
/// (crit, stun seconds, regeneration, clone and aura numbers) is kept so the row states the map's
/// data, and none of them can reach a proc. Nested Python dicts are flattened into separate keys
/// (`armor_pen_normal` / `armor_pen_boss`, `mana_drain_imsa_cheheom` / `mana_drain_oil_shock`);
/// `A0LZ`'s `scope` is the string 맵 전체 (whole map), which has no numeric [`TraitValue`].
#[derive(Debug, Clone, Copy)]
struct TraitSpec {
    unit: &'static str,
    ability: &'static str,
    values: &'static [(&'static str, TraitValue)],
}

const CHANCE_KEYS: &[&str] = &[
    "chance",
    "stun_chance",
    "petrify_chance",
    "flame_chance",
    "hydra_chance",
    "quake_chance",
];

const DAMAGE_KEYS: &[&str] = &[
    "damage",
    "magic_damage",
    "physical_damage",
    "hit_damage",
    "quake_damage",
    "line_damage",
    "blast_damage",
    "per_hit_fixed_per_level",
    "separate",
];

const RADIUS_KEYS: &[&str] = &[
    "radius",
    "quake_radius",
    "strong_radius",
    "base_radius",
    "line_radius",
    "magic_radius",
    "slow_radius",
    "aura_radius",
    "petrify_radius",
    "flame_radius",
];

/// `TRAIT_SKILLS`, in literal order.
///
/// The seven tooltip-only rows (`h07I`/`A0RM`, `h04F`/`A0IN`, `h057`/`A0LE`, `H0BX`/`A0V8`,
/// `h08O`/`A174`, `h084`/`A0UA`, `h04E`/`A0LZ`) were hand-decoded from the ability tooltips by
/// `ordr/trait_skills.py`. None of those rawcodes occurs in `war3map-recovered.j` (they exist only
/// in `war3map.w3a` / `war3map.wts`), so those rows carry no script line citation.
#[rustfmt::skip]
const TRAIT_SPECS: &[TraitSpec] = &[
    TraitSpec { unit: "h07I", ability: "A0RO", values: &[("radius", TraitValue::Ranks(&[(1, 415.0), (2, 475.0)]))] },
    TraitSpec { unit: "h07I", ability: "A0RM", values: &[("crit", TraitValue::Ranks(&[(1, 6.25), (2, 8.0)])), ("stun_seconds", TraitValue::Scalar(0.1)), ("pagi_chance", TraitValue::Ranks(&[(1, 0.2), (2, 1.0)])), ("pagi_radius", TraitValue::Scalar(850.0))] },
    TraitSpec { unit: "h04F", ability: "A0IN", values: &[("self_damage_pct", TraitValue::Ranks(&[(1, 0.25), (2, 0.5)])), ("armor_pen_normal", TraitValue::Scalar(60.0)), ("armor_pen_boss", TraitValue::Ranks(&[(1, 70.0), (2, 180.0)]))] },
    TraitSpec { unit: "H097", ability: "A0FR", values: &[("slow_radius", TraitValue::Scalar(800.0))] },
    TraitSpec { unit: "H09H", ability: "A04S", values: &[("stun_chance", TraitValue::Ranks(&[(1, 0.2), (2, 0.225)]))] },
    TraitSpec { unit: "h057", ability: "A0LE", values: &[("crit_chance", TraitValue::Scalar(0.1)), ("crit_mult", TraitValue::Scalar(5.0)), ("levels", TraitValue::Scalar(10.0)), ("skill_flat_pct_per_level", TraitValue::Scalar(0.015)), ("volley_pct_per_level", TraitValue::Scalar(0.005))] },
    TraitSpec { unit: "h05C", ability: "A0NR", values: &[("petrify_chance", TraitValue::Ranks(&[(1, 0.075), (2, 0.1)])), ("magic_damage", TraitValue::Scalar(250000.0)), ("physical_damage", TraitValue::Flat { flat: 850000.0, scale: (1.0, 1.5) }), ("aura_radius", TraitValue::Scalar(850.0)), ("petrify_radius", TraitValue::Scalar(650.0))] },
    TraitSpec { unit: "H090", ability: "A0HS", values: &[("chance", TraitValue::Ranks(&[(1, 0.175), (2, 0.225)])), ("magic_damage", TraitValue::Scalar(2000000.0))] },
    TraitSpec { unit: "h04D", ability: "A0KF", values: &[("damage", TraitValue::Ranks(&[(1, 1000000.0), (2, 1250000.0)])), ("radius", TraitValue::Ranks(&[(1, 475.0), (2, 500.0)]))] },
    TraitSpec { unit: "H0B4", ability: "A10E", values: &[("chance", TraitValue::Scalar(0.1)), ("line_damage", TraitValue::Ranks(&[(1, 300000.0), (2, 600000.0)])), ("blast_damage", TraitValue::Ranks(&[(1, 300000.0), (2, 450000.0)])), ("line_radius", TraitValue::Ranks(&[(1, 350.0), (2, 450.0)]))] },
    TraitSpec { unit: "h04Q", ability: "A0RY", values: &[("slow_radius", TraitValue::Scalar(888.0))] },
    TraitSpec { unit: "h04G", ability: "A0QS", values: &[("chance", TraitValue::Scalar(0.1)), ("magic_damage", TraitValue::Ranks(&[(1, 400000.0), (2, 90000.0)])), ("radius", TraitValue::Scalar(500.0))] },
    TraitSpec { unit: "H05N", ability: "A0C8", values: &[("chance", TraitValue::Scalar(0.17)), ("radius", TraitValue::Scalar(450.0)), ("hits", TraitValue::Ranks(&[(1, 1.0), (2, 2.0)]))] },
    TraitSpec { unit: "H08V", ability: "A0I4", values: &[("chance", TraitValue::Scalar(0.1)), ("magic_damage", TraitValue::RankedFlat { flat: &[(1, 430000.0), (2, 400000.0)], scale: (1.0, 1.5) }), ("radius", TraitValue::Ranks(&[(1, 400.0), (2, 300.0)]))] },
    TraitSpec { unit: "h04C", ability: "A0SN", values: &[("physical_damage", TraitValue::Ranks(&[(1, 6000000.0), (2, 12000000.0)])), ("radius", TraitValue::Scalar(650.0))] },
    TraitSpec { unit: "H096", ability: "A0IZ", values: &[("radius", TraitValue::Scalar(825.0))] },
    TraitSpec { unit: "H09H", ability: "A04U", values: &[("chance", TraitValue::Ranks(&[(1, 0.05), (2, 0.055)])), ("magic_damage", TraitValue::Scalar(800000.0)), ("radius", TraitValue::Scalar(500.0))] },
    TraitSpec { unit: "h04A", ability: "A0SD", values: &[("chance", TraitValue::Scalar(0.05)), ("physical_damage", TraitValue::Ranks(&[(1, 1850000.0), (2, 2220000.0)])), ("radius", TraitValue::Scalar(625.0))] },
    TraitSpec { unit: "H09H", ability: "A04T", values: &[("chance", TraitValue::Ranks(&[(1, 0.15), (2, 0.16)])), ("magic_damage", TraitValue::Scalar(550000.0)), ("radius", TraitValue::Scalar(475.0))] },
    TraitSpec { unit: "h057", ability: "A0L9", values: &[("per_hit_fixed_per_level", TraitValue::Scalar(100000.0)), ("hits", TraitValue::Ranks(&[(1, 3.0), (2, 4.0)]))] },
    TraitSpec { unit: "H0BX", ability: "A0V8", values: &[("nami_punch_radius", TraitValue::Scalar(600.0)), ("nami_punch_damage", TraitValue::Scalar(3000000.0)), ("stack40_bonus_pct", TraitValue::Scalar(2.0)), ("mana_drain_imsa_cheheom", TraitValue::Ranks(&[(1, 4.0), (2, 6.0)])), ("mana_drain_oil_shock", TraitValue::Ranks(&[(1, 2.0), (2, 3.0)]))] },
    TraitSpec { unit: "h059", ability: "A0HT", values: &[("slow_radius", TraitValue::Scalar(900.0))] },
    TraitSpec { unit: "h05C", ability: "A0NS", values: &[("chance", TraitValue::Scalar(0.075)), ("line_radius", TraitValue::Ranks(&[(2, 450.0)]))] },
    TraitSpec { unit: "h08O", ability: "A174", values: &[("hp_regen_per_second", TraitValue::Scalar(3.0)), ("regen_every_seconds", TraitValue::Ranks(&[(2, 20.0)])), ("regen_amount", TraitValue::Ranks(&[(2, 60.0)])), ("regen_targets", TraitValue::Ranks(&[(2, 2.0)])), ("regen_radius", TraitValue::Ranks(&[(2, 450.0)]))] },
    TraitSpec { unit: "h0CJ", ability: "A1BH", values: &[("chance", TraitValue::Scalar(0.12)), ("magic_damage", TraitValue::Scalar(250000.0)), ("radius", TraitValue::Scalar(400.0))] },
    TraitSpec { unit: "h05E", ability: "A19Q", values: &[("base_radius", TraitValue::Scalar(600.0))] },
    TraitSpec { unit: "H090", ability: "A0D0", values: &[("quake_chance", TraitValue::Scalar(0.1)), ("quake_damage", TraitValue::Scalar(400000.0)), ("quake_radius", TraitValue::Scalar(650.0)), ("strong_radius", TraitValue::Scalar(700.0))] },
    TraitSpec { unit: "H095", ability: "A0HG", values: &[("magic_damage", TraitValue::Scalar(999999.0)), ("radius", TraitValue::Scalar(465.0))] },
    TraitSpec { unit: "h057", ability: "A0LC", values: &[("chance", TraitValue::Scalar(0.1)), ("magic_damage", TraitValue::Flat { flat: 350000.0, scale: (1.0, 2.0) }), ("radius", TraitValue::Scalar(450.0))] },
    TraitSpec { unit: "h084", ability: "A0UA", values: &[("clone_chance", TraitValue::Scalar(0.09)), ("clone_radius", TraitValue::Scalar(300.0)), ("clone_damage", TraitValue::Scalar(50000.0)), ("clone_stun", TraitValue::Scalar(2.5)), ("shadow_scale", TraitValue::Scalar(0.5)), ("multi_clone_chance", TraitValue::Ranks(&[(2, 0.05)])), ("multi_clone_damage", TraitValue::Ranks(&[(2, 70000.0)]))] },
    TraitSpec { unit: "H0B4", ability: "A10F", values: &[("magic_damage", TraitValue::Ranks(&[(1, 4440000.0), (2, 2000000.0)])), ("radius", TraitValue::Ranks(&[(1, 500.0), (2, 650.0)])), ("hits", TraitValue::Ranks(&[(1, 1.0), (2, 3.0)]))] },
    TraitSpec { unit: "h04F", ability: "A0IP", values: &[("physical_damage", TraitValue::Mean { flat: 8750000.0, scale: (1.0, 1.5) })] },
    TraitSpec { unit: "H05N", ability: "A0JG", values: &[("hit_damage", TraitValue::Scalar(360000.0)), ("radius", TraitValue::Scalar(800.0)), ("hits", TraitValue::Ranks(&[(1, 14.0), (2, 16.0)]))] },
    TraitSpec { unit: "H096", ability: "A0KD", values: &[("chance", TraitValue::Scalar(0.125)), ("magic_damage", TraitValue::Scalar(175000.0)), ("radius", TraitValue::Scalar(485.0))] },
    TraitSpec { unit: "h04E", ability: "A0LZ", values: &[("ally_damage_pct", TraitValue::Scalar(0.11))] },
    TraitSpec { unit: "h04Q", ability: "A0RX", values: &[("flame_chance", TraitValue::Scalar(0.18)), ("flame_radius", TraitValue::Scalar(600.0))] },
    TraitSpec { unit: "h04Q", ability: "A0RZ", values: &[("chance", TraitValue::Scalar(0.125)), ("magic_damage", TraitValue::Scalar(1750000.0)), ("radius", TraitValue::Scalar(900.0))] },
    TraitSpec { unit: "H0B2", ability: "A0X4", values: &[("hydra_chance", TraitValue::Ranks(&[(2, 0.08)])), ("radius", TraitValue::Scalar(525.0))] },
    TraitSpec { unit: "H097", ability: "A0ZG", values: &[("chance", TraitValue::Scalar(0.125)), ("magic_damage", TraitValue::Scalar(2250000.0)), ("radius", TraitValue::Scalar(700.0))] },
    TraitSpec { unit: "H0CO", ability: "A1CV", values: &[("magic_damage", TraitValue::Scalar(3550000.0)), ("radius", TraitValue::Scalar(700.0))] },
];

/// Rank-2 entries whose second rank cannot be expressed as one proc (`RANK2_UNRESOLVED`).
const RANK2_UNRESOLVED: &[(&str, &str)] = &[("h04G", "A0QS")];

/// Rank-2 entries that restate rank 1 (`RANK2_IDENTICAL`); carried for provenance only, because
/// the table already repeats the numbers.
pub const RANK2_IDENTICAL: &[(&str, &str)] = &[("H096", "A0KD")];

fn spec_value(spec: &TraitSpec, key: &str) -> Option<&'static TraitValue> {
    spec.values
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| value)
}

/// `trait_skills._at(value, rank)`.
fn at(value: &TraitValue, rank: u32) -> Option<AtValue> {
    match *value {
        TraitValue::Scalar(number) => Some(AtValue::Number(number)),
        TraitValue::Ranks(ranks) => ranks
            .iter()
            .find(|(key, _)| *key == rank)
            .or_else(|| ranks.iter().find(|(key, _)| *key == 1))
            .map(|(_, number)| AtValue::Number(*number)),
        // `_at` reads `value.get(rank)` then `value.get(1)`; neither key exists in these dicts.
        TraitValue::Flat { .. } | TraitValue::RankedFlat { .. } => None,
        // `_at` returns the inner dict at either rank; only `_mean` consumes it.
        TraitValue::Mean { flat, scale } => Some(AtValue::Mean { flat, scale }),
    }
}

fn number_at(value: &TraitValue, rank: u32) -> Option<f64> {
    match at(value, rank) {
        Some(AtValue::Number(number)) => Some(number),
        // The oracle's chance/radius loops would call `float()` on the dict and raise; no entry in
        // the table puts a flat/scale dict under a chance or radius key.
        Some(AtValue::Mean { .. }) | None => None,
    }
}

/// `trait_skills._mean`.
fn mean(value: AtValue) -> f64 {
    match value {
        AtValue::Number(number) => number,
        AtValue::Mean { flat, scale } => flat * (scale.0 + scale.1) / 2.0,
    }
}

fn effective_rank(unit: &str, ability: &str, rank: u32) -> u32 {
    if rank > 1
        && RANK2_UNRESOLVED
            .iter()
            .any(|(u, a)| *u == unit && *a == ability)
    {
        1
    } else {
        rank
    }
}

/// `trait_skills.trait_procs`: rank-1 or rank-2 procs, one per unit, last writer wins.
pub fn trait_procs(rank: u32) -> BTreeMap<String, ProcSkill> {
    let mut out = BTreeMap::new();
    for spec in TRAIT_SPECS {
        let rank_eff = effective_rank(spec.unit, spec.ability, rank);
        let Some(mut chance) = CHANCE_KEYS
            .iter()
            .find_map(|key| spec_value(spec, key).and_then(|value| number_at(value, rank_eff)))
        else {
            continue;
        };
        if chance > 1.0 {
            chance /= 100.0;
        }
        if !(0.0 < chance && chance <= 1.0) {
            continue;
        }
        let damage = DAMAGE_KEYS
            .iter()
            .filter_map(|key| spec_value(spec, key).and_then(|value| at(value, rank_eff)))
            .map(mean)
            .find(|damage| *damage != 0.0);
        let Some(mut damage) = damage else {
            continue;
        };
        let radius = RADIUS_KEYS
            .iter()
            .find_map(|key| spec_value(spec, key).and_then(|value| number_at(value, rank_eff)))
            .filter(|radius| *radius != 0.0)
            .unwrap_or(0.0);
        if let Some(hits) = spec_value(spec, "hits").and_then(|value| number_at(value, rank_eff)) {
            if hits != 0.0 {
                damage *= hits;
            }
        }
        out.insert(
            spec.unit.to_owned(),
            ProcSkill::new(spec.unit, chance, damage, radius),
        );
    }
    out
}

/// The rank-2 table, computed once (`unit_state._rank2`).
fn rank2_procs() -> &'static BTreeMap<String, ProcSkill> {
    static RANK2: OnceLock<BTreeMap<String, ProcSkill>> = OnceLock::new();
    RANK2.get_or_init(|| trait_procs(2))
}

// ---------------------------------------------------------------------------
// `trait_use.py`: the map's Kdt(12) handler table
// ---------------------------------------------------------------------------

/// `trait_use.DISPATCH`.
pub const DISPATCH: &str = "call TriggerEvaluate(LoadTriggerHandle(RF,12,GetSpellAbilityId()))";
/// `trait_use.SOLD_DISPATCH`.
pub const SOLD_DISPATCH: &str =
    "call TriggerEvaluate(LoadTriggerHandle(RF,13,GetUnitTypeId(GetSoldUnit())))";

/// Exactly what `trait_use.extract` records for one row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitHandlerRow {
    pub spell: String,
    pub handler: String,
    /// 1-based line of the `function` header.
    pub handler_line: u32,
    /// `Some(4)` or `None` where Python writes the string `'unknown'`.
    pub cost_points: Option<u32>,
    pub requires_points_check: bool,
    pub inc_abilities: Vec<String>,
    pub add_abilities: Vec<String>,
    pub set_abilities: Vec<(String, u32)>,
    pub disables: Vec<String>,
    pub creates: Vec<String>,
    pub replaces_unit: bool,
    pub trigger_executes: Vec<String>,
    pub removes_cast_ability: bool,
    /// Casters that carry the spell in their `w3u` `uabi`, sorted.
    pub casters: Vec<String>,
    pub combat_effect_status: String,
    pub citations: Vec<Cite>,
}

/// One function body as `trait_use._funcs` records it.
struct FunctionBody {
    start: u32,
    lines: Vec<(u32, String)>,
}

fn is_word_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn take_word(text: &str, start: usize) -> Option<(usize, &str)> {
    let mut end = text.len();
    for (offset, character) in text[start..].char_indices() {
        if !is_word_char(character) {
            end = start + offset;
            break;
        }
    }
    (end > start).then_some((end, &text[start..end]))
}

/// `re.match(r'function (\w+) takes', line)`.
fn function_header(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("function ")?;
    let index = rest.find(" takes")?;
    let name = &rest[..index];
    (!name.is_empty() && name.chars().all(is_word_char)).then_some(name)
}

/// `str.splitlines()` for the recovered script.
///
/// The script is LF-only and ends with one `\n`: it contains none of `\r`, `\v`, `\f`,
/// `\x1c..\x1e`, `\x85`, `U+2028` or `U+2029` (measured: all zero, 86,735 LF, 86,735
/// `splitlines()`), so dropping the trailing empty field of `split('\n')` is exact.
fn lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        out.pop();
    }
    out
}

/// `trait_use._funcs`: every `function X takes` header and every line attributed to it.
///
/// The oracle does not stop at `endfunction`, so top-level lines after a body belong to it; the
/// `joined` text used for the cost/flag tests therefore contains them too.
fn functions(text: &str) -> BTreeMap<String, FunctionBody> {
    let mut out: BTreeMap<String, FunctionBody> = BTreeMap::new();
    let mut current: Option<String> = None;
    for (index, line) in lines(text).into_iter().enumerate() {
        let number = index as u32 + 1;
        if let Some(name) = function_header(line) {
            current = Some(name.to_owned());
            out.insert(
                name.to_owned(),
                FunctionBody {
                    start: number,
                    lines: Vec::new(),
                },
            );
        } else if let Some(name) = &current {
            if let Some(body) = out.get_mut(name) {
                body.lines.push((number, line.to_owned()));
            }
        }
    }
    out
}

fn spenders(functions: &BTreeMap<String, FunctionBody>) -> BTreeSet<String> {
    functions
        .iter()
        .filter(|(_, body)| {
            body.lines
                .iter()
                .any(|(_, line)| line.contains("RESOURCE_FOOD_USED)-4"))
        })
        .map(|(name, _)| name.clone())
        .collect()
}

/// every `set <var>=function <name>` binding, first binding of a var wins.
fn function_bindings(text: &str) -> BTreeMap<String, String> {
    const NEEDLE: &str = "set ";
    let mut out = BTreeMap::new();
    let mut pos = 0;
    while let Some(relative) = text[pos..].find(NEEDLE) {
        let at = pos + relative + NEEDLE.len();
        if let Some((after_var, var)) = take_word(text, at) {
            if let Some(rest) = text[after_var..].strip_prefix("=function ") {
                let name_at = after_var + "=function ".len();
                if let Some((end, name)) = take_word(rest, 0) {
                    // `var.setdefault(var_name, fn)`: the first binding wins.
                    out.entry(var.to_owned()).or_insert_with(|| name.to_owned());
                    pos = name_at + end;
                    continue;
                }
            }
        }
        pos = pos + relative + 1;
    }
    out
}

/// `re.search(r'call Kdt\(' + str(table) + r',\$([0-9a-fA-F]{8}),(\w+)\)', line)` for table 12.
fn kdt_registration(line: &str) -> Option<(String, String)> {
    const NEEDLE: &str = "call Kdt(12,$";
    let mut pos = 0;
    while let Some(relative) = line[pos..].find(NEEDLE) {
        let at = pos + relative + NEEDLE.len();
        if let Some(hex) = line.get(at..at + 8) {
            if hex.chars().all(|character| character.is_ascii_hexdigit()) {
                if let Some(rest) = line[at + 8..].strip_prefix(',') {
                    if let Some(end) = rest.find(|character: char| !is_word_char(character)) {
                        if end > 0 && rest[end..].starts_with(')') {
                            return Some((hex.to_owned(), rest[..end].to_owned()));
                        }
                    }
                }
            }
        }
        pos = pos + relative + 1;
    }
    None
}

/// `trait_use._registrations(text, 12)`: handler function -> registrations, in script order.
fn registrations(text: &str) -> BTreeMap<String, Vec<(String, u32, String)>> {
    let bindings = function_bindings(text);
    let mut out: BTreeMap<String, Vec<(String, u32, String)>> = BTreeMap::new();
    for (index, line) in lines(text).into_iter().enumerate() {
        let Some((hex, var)) = kdt_registration(line) else {
            continue;
        };
        let Some(function) = bindings.get(&var) else {
            continue;
        };
        let Ok(raw) = h(&hex) else {
            continue;
        };
        out.entry(function.clone()).or_default().push((
            raw,
            index as u32 + 1,
            line.trim().to_owned(),
        ));
    }
    out
}

/// Find every `<prefix><[^,]+>,$<8 hex>` and return the hex plus the offset just past it.
fn scan_hex_arguments(text: &str, prefix: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(relative) = text[pos..].find(prefix) {
        let start = pos + relative + prefix.len();
        if let Some(comma) = text[start..].find(',') {
            if comma > 0 {
                let after = start + comma + 1;
                if let Some(hex) = text.get(after + 1..after + 9) {
                    if text[after..].starts_with('$')
                        && hex.chars().all(|character| character.is_ascii_hexdigit())
                    {
                        let end = after + 9;
                        out.push((hex.to_owned(), end));
                        pos = end;
                        continue;
                    }
                }
            }
        }
        pos = pos + relative + 1;
    }
    out
}

fn hex_ability_calls(text: &str, prefix: &str) -> Vec<String> {
    scan_hex_arguments(text, prefix)
        .into_iter()
        .filter(|(_, end)| text[*end..].starts_with(')'))
        .map(|(hex, _)| hex)
        .collect()
}

fn set_ability_calls(text: &str) -> Vec<(String, u32)> {
    scan_hex_arguments(text, "SetUnitAbilityLevel(")
        .into_iter()
        .filter_map(|(hex, end)| {
            let rest = text[end..].strip_prefix(',')?;
            let digits: String = rest
                .chars()
                .take_while(|character| character.is_ascii_digit())
                .collect();
            (!digits.is_empty() && rest[digits.len()..].starts_with(')'))
                .then(|| digits.parse().ok().map(|level| (hex, level)))
                .flatten()
        })
        .collect()
}

fn disabled_abilities_for(text: &str, spell: &str) -> Vec<String> {
    let mut out = decode_all(disabled_abilities(text));
    let mut spell_vars: BTreeSet<String> = BTreeSet::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(at) = trimmed.find("=GetSpellAbilityId()") {
            if let Some(name) = trimmed[..at].trim().strip_prefix("set ") {
                spell_vars.insert(name.trim().to_owned());
            }
        }
    }
    let self_disabled = call_arguments(text, "SetPlayerAbilityAvailable")
        .into_iter()
        .any(|args| {
            args.len() == 3
                && args[2].trim() == "false"
                && (args[1].trim() == "GetSpellAbilityId()" || spell_vars.contains(args[1].trim()))
        });
    if self_disabled && !out.iter().any(|entry| entry == spell) {
        out.push(spell.to_owned());
    }
    out
}

fn disabled_abilities(text: &str) -> Vec<String> {
    scan_hex_arguments(text, "SetPlayerAbilityAvailable(")
        .into_iter()
        .filter(|(_, end)| text[*end..].starts_with(",false)"))
        .map(|(hex, _)| hex)
        .collect()
}

/// `CreateUnit(?:AtLoc)?\([^,]+,\$([0-9a-fA-F]{8})` - one pass, so the two prefixes keep their
/// textual order.
fn created_units(text: &str) -> Vec<String> {
    const NEEDLE: &str = "CreateUnit";
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(relative) = text[pos..].find(NEEDLE) {
        let after = pos + relative + NEEDLE.len();
        let prefix_len = if text[after..].starts_with("AtLoc(") {
            "AtLoc(".len()
        } else if text[after..].starts_with('(') {
            1
        } else {
            pos = pos + relative + 1;
            continue;
        };
        let start = after + prefix_len;
        let matched = text[start..]
            .find(',')
            .filter(|comma| *comma > 0)
            .and_then(|comma| {
                let at = start + comma + 1;
                let hex = text.get(at + 1..at + 9)?;
                (text[at..].starts_with('$')
                    && hex.chars().all(|character| character.is_ascii_hexdigit()))
                .then(|| (hex.to_owned(), at + 9))
            });
        if let Some((hex, end)) = matched {
            out.push(hex);
            pos = end;
        } else {
            pos = pos + relative + 1;
        }
    }
    out
}

fn trigger_executes(text: &str) -> Vec<String> {
    const NEEDLE: &str = "TriggerExecute(";
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(relative) = text[pos..].find(NEEDLE) {
        let start = pos + relative + NEEDLE.len();
        if let Some((end, name)) = take_word(text, start) {
            if text[end..].starts_with(')') {
                out.push(name.to_owned());
                pos = end + 1;
                continue;
            }
        }
        pos = pos + relative + 1;
    }
    out
}

fn decode_all(hexes: Vec<String>) -> Vec<String> {
    hexes.into_iter().filter_map(|hex| h(&hex).ok()).collect()
}

/// `trait_use.extract`: one row per `(spender function, registered spell)`, sorted by spell.
///
/// `casters` maps `uabi` ability -> carrier rawcodes; each row's list is sorted, like
/// `sorted((casters_by_ability or {}).get(spell, []))`.
pub fn extract_rows(
    text: &str,
    source: &str,
    casters: &BTreeMap<String, Vec<String>>,
) -> Vec<TraitHandlerRow> {
    let funcs = functions(text);
    let regs = registrations(text);
    let spenders = spenders(&funcs);
    let mut rows = Vec::new();
    for function in spenders {
        let Some(registered) = regs.get(&function) else {
            continue;
        };
        let body = &funcs[&function];
        for (spell, registration_line, registration_snippet) in registered {
            let mut citations = vec![Cite::new(
                source,
                *registration_line,
                registration_snippet.clone(),
            )];
            for (line, text) in &body.lines {
                if text.contains("RESOURCE_FOOD_USED)-4") || text.contains("RESOURCE_FOOD_USED)<4")
                {
                    citations.push(Cite::new(source, *line, text.trim()));
                }
            }
            let joined = body
                .lines
                .iter()
                .map(|(_, line)| line.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let mut spell_casters = casters.get(spell).cloned().unwrap_or_default();
            spell_casters.sort();
            rows.push(TraitHandlerRow {
                spell: spell.clone(),
                handler: function.clone(),
                handler_line: body.start,
                cost_points: joined
                    .contains("RESOURCE_FOOD_USED)-4")
                    .then_some(TRAIT_COST_POINTS),
                requires_points_check: joined.contains("RESOURCE_FOOD_USED)<4"),
                inc_abilities: decode_all(hex_ability_calls(&joined, "IncUnitAbilityLevel(")),
                add_abilities: decode_all(hex_ability_calls(&joined, "UnitAddAbility(")),
                set_abilities: set_ability_calls(&joined)
                    .into_iter()
                    .filter_map(|(hex, level)| h(&hex).ok().map(|raw| (raw, level)))
                    .collect(),
                disables: disabled_abilities_for(&joined, spell),
                creates: decode_all(created_units(&joined)),
                replaces_unit: joined.contains("RemoveUnit("),
                trigger_executes: trigger_executes(&joined),
                removes_cast_ability: joined
                    .contains("UnitRemoveAbility(GetTriggerUnit(),GetSpellAbilityId())"),
                casters: spell_casters,
                combat_effect_status: "unsupported_per_attacker_ability_state".to_owned(),
                citations,
            });
        }
    }
    rows.sort_by(|left, right| left.spell.cmp(&right.spell));
    rows
}

/// Build the `uabi` caster index from a `war3map.w3u` table.
///
/// Keyed like `parse_objects` (`new_id` when non-null, else `original`), which is what
/// `shop_h062._units()` supplies to `trait_use._casters`. Abilities are trimmed, and an empty entry
/// after the split is dropped.
pub fn casters_from_w3u(bytes: &[u8]) -> Result<BTreeMap<String, Vec<String>>, TraitError> {
    Ok(casters_from_entries(&read_unit_entries(bytes)?))
}

/// [`casters_from_w3u`] over an already-parsed `w3u` table.
///
/// `MapData::load` parses the same table anyway, so the simulator never reads `war3map.w3u` twice.
pub fn casters_from_entries(entries: &[UnitEntry]) -> BTreeMap<String, Vec<String>> {
    const IN_PLACE: &str = "\0\0\0\0";
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for entry in entries {
        let key = if entry.new_id == IN_PLACE {
            entry.original.as_str()
        } else {
            entry.new_id.as_str()
        };
        let Some(FieldValue::Str(uabi)) = entry.fields.get("uabi") else {
            continue;
        };
        for ability in uabi.split(',') {
            let ability = ability.trim();
            if !ability.is_empty() {
                out.entry(ability.to_owned())
                    .or_default()
                    .push(key.to_owned());
            }
        }
    }
    out
}

/// `traits.handlers()`: the map's trait-use rows, keyed by spell.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitBook {
    pub handlers: BTreeMap<String, TraitHandler>,
}

/// One `traits._handlers()` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitHandler {
    pub spell: String,
    pub handler: String,
    pub handler_line: u32,
    pub casters: BTreeSet<String>,
    pub inc: Vec<String>,
    pub add: Vec<String>,
    pub set: Vec<(String, u32)>,
    pub disables: Vec<String>,
    pub creates: Vec<String>,
    pub replaces_unit: bool,
    pub trigger_executes: Vec<String>,
    pub removes_cast: bool,
    pub citations: Vec<Cite>,
}

/// Result of one accepted trait use (`traits.apply_use`'s plan dict).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitUse {
    pub spell: String,
    pub handler: String,
    pub handler_line: u32,
    pub inc: Vec<String>,
    pub add: Vec<String>,
    pub set: Vec<(String, u32)>,
    pub disables: Vec<String>,
    pub creates: Vec<String>,
    pub replaces_unit: bool,
    pub trigger_executes: Vec<String>,
    /// Always [`TRAIT_COST_POINTS`]; the caller spends it.
    pub cost_points: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TraitError {
    #[error("unknown trait spell {0:?}")]
    UnknownSpell(String),
    #[error("unknown trait effect track {0:?}")]
    UnknownTrack(String),
    #[error("unit {unit:?} does not carry trait spell {spell:?}")]
    WrongCaster { unit: String, spell: String },
    #[error("cannot read war3map.w3u: {0}")]
    W3u(#[from] UnitFieldsError),
}

impl TraitBook {
    /// `trait_use.load_map_rows()` + `traits._handlers()`.
    pub fn load(script: &str, w3u: &[u8]) -> Result<Self, TraitError> {
        let casters = casters_from_w3u(w3u)?;
        Ok(Self::from_rows(&extract_rows(
            script,
            "war3map-recovered.j",
            &casters,
        )))
    }

    /// The same table from the entries `MapData::load` already parsed.
    pub fn from_entries(script: &str, entries: &[UnitEntry]) -> Self {
        Self::from_rows(&extract_rows(
            script,
            "war3map-recovered.j",
            &casters_from_entries(entries),
        ))
    }

    /// Build from already-extracted rows; a repeated spell keeps the later row, like the oracle's
    /// dict assignment.
    pub fn from_rows(rows: &[TraitHandlerRow]) -> Self {
        let mut handlers = BTreeMap::new();
        for row in rows {
            handlers.insert(
                row.spell.clone(),
                TraitHandler {
                    spell: row.spell.clone(),
                    handler: row.handler.clone(),
                    handler_line: row.handler_line,
                    casters: row.casters.iter().cloned().collect(),
                    inc: row.inc_abilities.clone(),
                    add: row.add_abilities.clone(),
                    set: row.set_abilities.clone(),
                    disables: row.disables.clone(),
                    creates: row.creates.clone(),
                    replaces_unit: row.replaces_unit,
                    trigger_executes: row.trigger_executes.clone(),
                    removes_cast: row.removes_cast_ability,
                    citations: row.citations.clone(),
                },
            );
        }
        Self { handlers }
    }

    pub fn handler(&self, spell: &str) -> Option<&TraitHandler> {
        self.handlers.get(spell)
    }

    pub fn len(&self) -> usize {
        self.handlers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }

    /// Sorted spell list (`traits.spells()`).
    pub fn spells(&self) -> impl Iterator<Item = &str> + '_ {
        self.handlers.keys().map(String::as_str)
    }

    /// `traits.can_use`: the map gate only (carrier, a real uid, four points, not removed).
    pub fn can_use(&self, attacker: &Attacker, spell: &str, points: u32) -> bool {
        let Some(handler) = self.handlers.get(spell) else {
            return false;
        };
        attacker.uid > 0
            && handler.casters.contains(&attacker.raw)
            && points >= TRAIT_COST_POINTS
            && !attacker.removed.contains(spell)
    }

    /// `traits.apply_use`: exact handler body on this attacker; the caller spends the points.
    pub fn apply_use(&self, attacker: &mut Attacker, spell: &str) -> Result<TraitUse, TraitError> {
        let Some(handler) = self.handlers.get(spell) else {
            return Err(TraitError::UnknownSpell(spell.to_owned()));
        };
        if !handler.casters.contains(&attacker.raw) {
            return Err(TraitError::WrongCaster {
                unit: attacker.raw.clone(),
                spell: spell.to_owned(),
            });
        }
        let plan = TraitUse {
            spell: spell.to_owned(),
            handler: handler.handler.clone(),
            handler_line: handler.handler_line,
            inc: handler.inc.clone(),
            add: handler.add.clone(),
            set: handler.set.clone(),
            disables: handler.disables.clone(),
            creates: handler.creates.clone(),
            replaces_unit: handler.replaces_unit,
            trigger_executes: handler.trigger_executes.clone(),
            cost_points: TRAIT_COST_POINTS,
        };
        write_use(attacker, &plan, handler.removes_cast);
        Ok(plan)
    }

    /// `traits.effect_status`: `rank_model` when a granted ability has a decoded rank model.
    pub fn effect_status(&self, spell: &str) -> &'static str {
        let Some(handler) = self.handlers.get(spell) else {
            return "unknown";
        };
        let modelled = handler.casters.iter().any(|caster| {
            handler
                .inc
                .iter()
                .chain(handler.add.iter())
                .any(|ability| is_rank_modelled(caster, ability))
        });
        if modelled {
            "rank_model"
        } else {
            "state_only"
        }
    }
}

fn is_rank_modelled(unit: &str, ability: &str) -> bool {
    TRAIT_SPECS
        .iter()
        .any(|spec| spec.unit == unit && spec.ability == ability)
}

/// Write a [`TraitUse`]'s ability state onto a unit.
///
/// This is the body part of `traits.apply_use` plus the re-application a body needs after it
/// re-creates its own unit (`cSo` :37952-:37962 creates `H08J` and only then writes `A0MD`;
/// `xPt` :76877-:76886 creates `H0B1` and only then raises its two abilities).
pub fn write_use(attacker: &mut Attacker, plan: &TraitUse, removes_cast: bool) {
    for ability in &plan.inc {
        let level = attacker.ability_levels.entry(ability.clone()).or_insert(1);
        *level += 1;
    }
    for (ability, level) in &plan.set {
        attacker.ability_levels.insert(ability.clone(), *level);
    }
    if !plan.add.is_empty() {
        attacker.abilities.extend(plan.add.iter().cloned());
    }
    if removes_cast || plan.disables.iter().any(|entry| entry == &plan.spell) {
        attacker.removed.insert(plan.spell.clone());
    }
}

/// Side effects the handler body performs beyond the ability table.
///
/// `trait_use.extract` reads the removal only from the literal
/// `UnitRemoveAbility(GetTriggerUnit(),GetSpellAbilityId())` spelling, so rows that remove the
/// cast through a local alias or the spell's own rawcode read `removes_cast=false` even though the
/// map removes it (e.g. `HFo` :14459 `UnitRemoveAbility(aFo,$4130524e)`, `Aio` :6352
/// `UnitRemoveAbility(Nio,GetSpellAbilityId())`). [`handler_lifecycle`] reads the body itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HandlerLifecycle {
    /// The body removes the cast ability from the trigger unit, or disables it for the player.
    pub removes_cast: bool,
    /// The body kills the trigger unit (`j9F` :55668-:55669).
    pub kills_caster: bool,
    /// The body writes `Nv[player]=1` (`nmo` :62058), the ET02 gate.
    pub writes_nv: bool,
}

/// Read the body's own cast-removal and caster-kill forms.
///
/// `handler_line` is the 1-based `function` header. Every form the map uses is covered:
///
/// * `UnitRemoveAbility(<trigger>,GetSpellAbilityId())` / a variable holding it (`kmo` :62060-:62061)
///   / the spell's own rawcode (`:14459`);
/// * `SetPlayerAbilityAvailable(<player>,<spell>,false)` for the literal or `GetSpellAbilityId()`
///   (`:32677`, `Ero` :10833);
/// * `KillUnit(<trigger>)` (`:55669`);
/// * `set Nv[<player>]=1` (`nmo` :62058).
pub fn handler_lifecycle(script: &str, handler_line: u32, spell: &str) -> HandlerLifecycle {
    let mut aliases: BTreeSet<String> = BTreeSet::new();
    let mut spell_vars: BTreeSet<String> = BTreeSet::new();
    let mut body = String::new();
    for line in lines(script)
        .into_iter()
        .skip(handler_line.saturating_sub(1) as usize)
    {
        if line.starts_with("endfunction") {
            break;
        }
        body.push_str(line);
        body.push('\n');
        if let Some(at) = line.find("=GetTriggerUnit()") {
            if let Some(name) = line[..at].split_whitespace().last() {
                aliases.insert(name.to_owned());
            }
        }
        if let Some(at) = line.find("=GetSpellAbilityId()") {
            if let Some(name) = line[..at].trim().strip_prefix("set ") {
                spell_vars.insert(name.trim().to_owned());
            }
        }
    }

    let hex = spell
        .bytes()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let literal = format!("${hex}");
    let trigger = |argument: &str| argument == "GetTriggerUnit()" || aliases.contains(argument);
    let cast = |argument: &str| {
        argument == "GetSpellAbilityId()" || argument == literal || spell_vars.contains(argument)
    };

    let mut lifecycle = HandlerLifecycle::default();
    for arguments in call_arguments(&body, "UnitRemoveAbility") {
        if arguments.len() == 2 && trigger(arguments[0].trim()) && cast(arguments[1].trim()) {
            lifecycle.removes_cast = true;
        }
    }
    for arguments in call_arguments(&body, "SetPlayerAbilityAvailable") {
        if arguments.len() == 3 && arguments[2].trim() == "false" && cast(arguments[1].trim()) {
            lifecycle.removes_cast = true;
        }
    }
    for arguments in call_arguments(&body, "KillUnit") {
        if arguments.len() == 1 && trigger(arguments[0].trim()) {
            lifecycle.kills_caster = true;
        }
    }
    lifecycle.writes_nv = body.contains("set Nv[");
    lifecycle
}

/// Top-level comma split of every `name(...)` call's arguments.
fn call_arguments<'a>(text: &'a str, name: &str) -> Vec<Vec<&'a str>> {
    let needle = format!("{name}(");
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(relative) = text[pos..].find(&needle) {
        let start = pos + relative + needle.len();
        let Some(end) = matching_paren(text, start) else {
            break;
        };
        out.push(split_arguments(&text[start..end]));
        pos = end + 1;
    }
    out
}

/// Index of the `)` that closes the `(` immediately before `start`.
fn matching_paren(text: &str, start: usize) -> Option<usize> {
    let mut depth = 1i32;
    for (offset, character) in text[start..].char_indices() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(start + offset);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_arguments(arguments: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut begin = 0usize;
    for (offset, character) in arguments.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&arguments[begin..offset]);
                begin = offset + 1;
            }
            _ => {}
        }
    }
    if !arguments.is_empty() {
        out.push(&arguments[begin..]);
    }
    out
}

/// `Aio` :6339-:6356 tail `call hio(Nio)` :6351.
///
/// `hio` :6324-:6338 returns while `GetUnitAbilityLevel(Jio,$41305246)>=2` (`A0RF`, :6325); at
/// `$41305441` (`A0TA`) level >= 20 (`:6328`) it writes `A0RF` to 2 and returns (`:6329`). `Aio`
/// writes `A0TA` to 20 before the call (`:6349`), so the `Mto(1,$64)<=2` branch at :6333 cannot be
/// reached from this handler: no draw is consumed and the only reachable write is `A0RF` -> 2.
/// Returns whether the level was raised.
pub fn a0te_hio(attacker: &mut Attacker) -> bool {
    if attacker.ability_level("A0RF") >= 2 {
        return false;
    }
    if attacker.ability_level("A0TA") < 20 {
        // Unreachable from `Aio`; the map's `Mto(1,100)<=2` roll would live here.
        return false;
    }
    attacker.ability_levels.insert("A0RF".to_owned(), 2);
    true
}

// ---------------------------------------------------------------------------
// `traits.TRAIT_UPGRADES`
// ---------------------------------------------------------------------------

/// One row of the tooltip-decoded rank 1 -> rank 2 table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraitUpgrade {
    pub unit: &'static str,
    pub ability: &'static str,
    pub levels: u32,
    /// `(rank-1 text, rank-2 text)` exactly as the tooltip states them.
    pub changes: &'static [(&'static str, &'static str)],
}

/// `traits.TRAIT_UPGRADES`, in table order.
pub const TRAIT_UPGRADES: &[TraitUpgrade] = &[
    TraitUpgrade {
        unit: "h0CJ",
        ability: "A1BH",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h08O",
        ability: "A174",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h084",
        ability: "A0UA",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h07I",
        ability: "A0RM",
        levels: 2,
        changes: &[("6.25", "8"), ("20", "100")],
    },
    TraitUpgrade {
        unit: "h07I",
        ability: "A0RO",
        levels: 2,
        changes: &[("1.25", "1.5"), ("415", "475")],
    },
    TraitUpgrade {
        unit: "h05E",
        ability: "A19Q",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h05C",
        ability: "A0NR",
        levels: 2,
        changes: &[("35", "40"), ("7.5", "10"), ("437", "4374")],
    },
    TraitUpgrade {
        unit: "h05C",
        ability: "A0NS",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h059",
        ability: "A0HT",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h057",
        ability: "A0L9",
        levels: 2,
        changes: &[("3", "4")],
    },
    TraitUpgrade {
        unit: "h057",
        ability: "A0LE",
        levels: 10,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h057",
        ability: "A0LC",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h04Q",
        ability: "A0RX",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h04Q",
        ability: "A0RY",
        levels: 2,
        changes: &[("70", "40")],
    },
    TraitUpgrade {
        unit: "h04Q",
        ability: "A0RZ",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h04G",
        ability: "A0QS",
        levels: 2,
        changes: &[("0.7", "0.9"), ("940", "99")],
    },
    TraitUpgrade {
        unit: "h04F",
        ability: "A0IH",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h04F",
        ability: "A0IN",
        levels: 2,
        changes: &[("25", "50"), ("70", "180")],
    },
    TraitUpgrade {
        unit: "h04F",
        ability: "A0IP",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h04E",
        ability: "A0LZ",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "h04D",
        ability: "A0KF",
        levels: 2,
        changes: &[("475", "500"), ("9100", "9125"), ("20", "25")],
    },
    TraitUpgrade {
        unit: "h04C",
        ability: "A0SN",
        levels: 2,
        changes: &[
            ("650", "0.65"),
            ("15", "650"),
            ("5", "15"),
            ("600", "5"),
            ("5", "1200"),
            ("2.5", "12"),
        ],
    },
    TraitUpgrade {
        unit: "h04A",
        ability: "A0SD",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "H0CO",
        ability: "A1CV",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "H0BX",
        ability: "A0V8",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "H0B4",
        ability: "A10F",
        levels: 2,
        changes: &[("500", "650"), ("9444", "9200")],
    },
    TraitUpgrade {
        unit: "H0B4",
        ability: "A10E",
        levels: 2,
        changes: &[("350", "450"), ("930", "960")],
    },
    TraitUpgrade {
        unit: "H0B2",
        ability: "A0X4",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "H09H",
        ability: "A04S",
        levels: 2,
        changes: &[("20", "22.5")],
    },
    TraitUpgrade {
        unit: "H09H",
        ability: "A04U",
        levels: 2,
        changes: &[("5", "5.5")],
    },
    TraitUpgrade {
        unit: "H09H",
        ability: "A04T",
        levels: 2,
        changes: &[("15", "16")],
    },
    TraitUpgrade {
        unit: "H097",
        ability: "A0ZG",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "H097",
        ability: "A0FR",
        levels: 2,
        changes: &[("70", "80")],
    },
    TraitUpgrade {
        unit: "H096",
        ability: "A0IZ",
        levels: 2,
        changes: &[("3", "2")],
    },
    TraitUpgrade {
        unit: "H096",
        ability: "A0KD",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "H095",
        ability: "A0HG",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "H090",
        ability: "A0HS",
        levels: 2,
        changes: &[("17.5", "22.5")],
    },
    TraitUpgrade {
        unit: "H090",
        ability: "A0D0",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "H08V",
        ability: "A0I4",
        levels: 2,
        changes: &[
            ("400", "300"),
            ("943", "940"),
            ("1", "4374"),
            ("1.5", "940"),
        ],
    },
    TraitUpgrade {
        unit: "H05N",
        ability: "A0JG",
        levels: 2,
        changes: &[],
    },
    TraitUpgrade {
        unit: "H05N",
        ability: "A0C8",
        levels: 2,
        changes: &[("935", "9"), ("2500", "40"), ("600", "3500")],
    },
];

/// `traits.by_unit`: every row for one carrier, in table order.
pub fn by_unit(unit: &str) -> Vec<&'static TraitUpgrade> {
    TRAIT_UPGRADES
        .iter()
        .filter(|row| row.unit == unit)
        .collect::<Vec<_>>()
}

// ---------------------------------------------------------------------------
// `A11Y`'s body: the shared cast-phase machine `o3o`
// ---------------------------------------------------------------------------
//
// `A11Y` is `Kdt(12,$41313159,J5)` :82245 with `J5=U6o` :80190. `U6o` :29489-:29512 is the trait
// body: it applies `A15J`=2 (:29505), disables `A11Y` for the player (:29506), spends the four
// points (:29507) - and *before* those writes it runs `call TriggerExecute(tn)` (:29504), where
// `set tn=CreateTrigger()` :82242 / `call TriggerAddAction(tn,U5)` :82244 and `set U5=function o3o`
// :80189. So the trait's combat effect is the trigger body `o3o` :62346-:62399, not the row.
//
// `o3o` is a phase machine over `GX[as]`, re-armed through the shared timer helpers:
//
// * phase 0 (:62349-:62354) stores the caster and the owner, then `NdF(as,.03)`;
// * phase 1 (:62355-:62388) increments `RR` (:62357) and enumerates 875 around the caster with
//   `F3o` :11172-:11174 / `N3o` :20994-:21014; on `RR==10` it rolls `yto(-25.,25.)`, spawns the
//   `e039`/`e0AQ` debris (:62367, :62376) and enumerates 875 with `y6o` :77829-:77831 / `I3o`
//   :15484-:15489, then resets `RR` (:62382) and re-arms `tdF(as,.05,2)` (:62387);
// * phase 2 (:62389-:62398) enumerates 875 with the same enemy filter and `A3o` :4629-:4639, then
//   re-arms `tdF(as,.15,1)` (:62396).
//
// The two re-arms are engine timer waits: `.05` s and `.15` s are engine scheduling, not map
// arithmetic, so they are registered as engine-external in `notes/trait.md` and the per-tick
// writes below are the map rules.

/// Radius of both phase enumerations (`call hft(t3o,875.,` :62359, :62380, :62391).
pub const A11Y_RADIUS: f64 = 875.0;
/// `aVo(caster,target,350000.,...)` :15487.
pub const A11Y_BLAST_DAMAGE: f64 = 350_000.0;
/// The blast's `yto(1.,1.50)` factor: `aVo`'s `bVo`/`yVo` arguments at :15487.
pub const A11Y_BLAST_ROLL: (f64, f64) = (1.0, 1.5);
/// `if LoadInteger(RR,0,as*$1f4)==10 then` :62361: one blast every ten phase-1 entries.
pub const A11Y_BLAST_EVERY: u32 = 10;
/// `GetUnitAbilityLevel(GetFilterUnit(),$4130344d)-1>=40` :11173: `A04M` level 41 and up.
pub const A11Y_ARMOR_BREAK_GATE: u32 = 41;
/// `GetUnitTurnSpeed(GetFilterUnit())!=.49` :11173 and `SetUnitTurnSpeed(W3o,.49)` :4636.
///
/// The map compares a real for exact equality against the literal `.49`. The port carries turn
/// speed in thousandths - the same integer the ability data draws from - so the comparison is an
/// exact integer one rather than a float `!=` that a representation could flip.
pub const A11Y_LOCKED_TURN_SPEED_MILLI: u32 = 490;
/// `$4131315a`, the marker both callbacks add (`UnitAddAbility(...,$4131315a)` :20999, :4633).
pub const A11Y_MARKER: &str = "A11Z";
/// `$42303753`, the buff `A3o` gates on (`GetUnitAbilityLevel(W3o,$42303753)>0` :4631).
pub const A11Y_MARK_BUFF: &str = "B07S";
/// `call IssueImmediateOrder(s3o,"berserk")` :21011.
pub const A11Y_BERSERK_ORDER: &str = "berserk";
/// The caster's paper doll `D6o` creates: `CreateUnit(Player(w6o),$68303456,...)` :4623.
pub const A11Y_BOLT_DUMMY: &str = "h056";
/// `call IssueTargetOrder(D6o(...),"firebolt",W3o)` :4635.
pub const A11Y_BOLT_ORDER: &str = "firebolt";
/// The blast's six `e039` dummies plus one `e0AQ` (:62367, :62376); purely cosmetic.
pub const A11Y_DEBRIS: [(&str, u32); 2] = [("e039", 6), ("e0AQ", 1)];
/// `call SetUnitAbilityLevel(n6o,$4131354a,2)` :29505.
pub const A11Y_LEVEL_SPELL: &str = "A15J";
pub const A11Y_LEVEL: u32 = 2;

/// The two phases `GX[as]` alternates through (`elseif GX[as]==1 then` :62355, `==2` :62389).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A11yPhase {
    /// Phase 1: increment `RR`, write the phase-1 effects, maybe blast.
    One,
    /// Phase 2: mark the targets that carry `B07S` and lock their turn speed.
    Two,
}

impl A11yPhase {
    /// `GX[as]`'s value (`1` at :62355, `2` at :62389).
    pub const fn code(self) -> u32 {
        match self {
            Self::One => 1,
            Self::Two => 2,
        }
    }
}

/// One write a phase performs on one enumerated unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A11yWrite {
    /// `if GetUnitAbilityLevel(s3o,$4131315a)==0 then UnitAddAbility(s3o,$4131315a)` :20998-:20999.
    AddMarker,
    /// `call UnitRemoveBuffs(s3o,false,true)` :21005 - the `bj_REMOVEBUFFS_NEGATIVE` arm.
    RemoveNegativeBuffs,
    /// `call IssueImmediateOrder(s3o,"berserk")` :21011.
    Berserk,
    /// `call IssueTargetOrder(D6o(...),"firebolt",W3o)` :4635.
    Firebolt,
    /// `call SetUnitTurnSpeed(W3o,.49)` :4636.
    LockTurnSpeed,
    /// `call LEt(Q3o,1)` :15486: one `A04M` stack.
    ArmorBreak,
}

/// `F3o` :11172-:11174, the filter both effect phases enumerate with.
///
/// ```text
/// :11173 return IsUnitEnemy(GetFilterUnit(),GetOwningPlayer(LoadUnitHandle(KR,0,as*$1f4))) and GetUnitAbilityLevel(GetFilterUnit(),$4130344d)-1>=40 and GetUnitTurnSpeed(GetFilterUnit())!=.49
/// ```
///
/// Both phase enumerations pass `Condition(PH)` (`PH=function F3o` :79532): :62359 for `LH` and
/// :62391 for `GH`. The blast group is the exception - it uses `Condition(iH)` (`iH=function y6o`
/// :79530), i.e. every enemy in range. `turn_speed_milli` is the turn speed in thousandths.
pub fn a11y_admits(is_enemy: bool, armor_break_level: u32, turn_speed_milli: u32) -> bool {
    is_enemy
        && armor_break_level >= A11Y_ARMOR_BREAK_GATE
        && turn_speed_milli != A11Y_LOCKED_TURN_SPEED_MILLI
}

/// `y6o` :77829-:77831, the blast group's filter: every enemy of the caster's owner, with no
/// `A04M` or turn-speed gate.
pub fn a11y_blast_admits(is_enemy: bool) -> bool {
    is_enemy
}

/// `N3o` :20994-:21014, phase 1's per-unit callback, in body order.
///
/// The negative-buff arm is the one the map's `bj_REMOVEBUFFS_NEGATIVE` constant selects
/// (`:21004-:21005`); the other three arms cannot run because `x3o` is that constant (`:21001`).
pub fn a11y_phase_one_writes(has_mark_buff: bool, has_marker: bool) -> Vec<A11yWrite> {
    let mut out = Vec::new();
    if has_mark_buff {
        return out;
    }
    if !has_marker {
        out.push(A11yWrite::AddMarker);
    }
    out.push(A11yWrite::RemoveNegativeBuffs);
    out.push(A11yWrite::Berserk);
    out
}

/// `A3o` :4629-:4639, phase 2's per-unit callback, in body order.
///
/// `A3o` only acts on a unit that carries `B07S` (:4631); the marker write is shared with phase 1.
pub fn a11y_phase_two_writes(has_mark_buff: bool, has_marker: bool) -> Vec<A11yWrite> {
    let mut out = Vec::new();
    if !has_mark_buff {
        return out;
    }
    if !has_marker {
        out.push(A11yWrite::AddMarker);
    }
    out.push(A11yWrite::Firebolt);
    out.push(A11yWrite::LockTurnSpeed);
    out
}

/// One phase-1 entry's counter and blast flag (`:62357`, `:62361`, `:62382`).
///
/// `RR` is incremented first, the blast runs when the new value is exactly 10, and the reset to 0
/// happens only inside that branch.
pub fn a11y_tick(counter: u32) -> (u32, bool) {
    let next = counter + 1;
    if next == A11Y_BLAST_EVERY {
        (0, true)
    } else {
        (next, false)
    }
}

/// `I3o` :15484-:15489's damage: `aVo(caster,target,350000.,1.,1.50,CHAOS,NORMAL)`.
///
/// `aVo` :4479-:4483 multiplies the base by `yto(bVo,yVo)`, so a caller passes the shared-OI roll.
pub fn a11y_blast_damage(roll: f64) -> f64 {
    A11Y_BLAST_DAMAGE * roll
}

/// One phase-1 entry as `o3o` :62346-:62399 runs it.
#[derive(Debug, Clone, PartialEq)]
pub struct A11yEntry {
    /// `RR` after the increment, or the reset `0` on a blast entry (`:62357`, `:62382`).
    pub counter: u32,
    /// `if LoadInteger(RR,0,as*$1f4)==10 then` :62361.
    pub blast: bool,
    /// `call hBF(as,0,yto(-25.,25.))` :62362: the debris yaw. Only a blast entry draws it.
    pub yaw: Option<f64>,
    /// One `aVo(...,350000.,1.,1.50,...)` roll per enumerated enemy (:15487). Only a blast entry
    /// draws these, and it draws one per target in enumeration order.
    pub blasts: Vec<A11yBlast>,
}

/// `I3o` :15484-:15489, one blast group member.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct A11yBlast {
    /// `aVo(caster,target,350000.,1.,1.50,CHAOS,NORMAL)` :15487, after `aVo`'s `yto(1.,1.50)`.
    pub damage: f64,
    /// `call LEt(Q3o,1)` :15486: one `A04M` stack, written before the damage.
    pub armor_break: u32,
}

/// `I3o`'s two writes for one target, in body order.
pub fn a11y_blast_target(damage_roll: f64) -> A11yBlast {
    A11yBlast {
        damage: a11y_blast_damage(damage_roll),
        armor_break: 1,
    }
}

/// `RR` (`as*$1f4`) and the alternation of `o3o`'s two effect phases.
///
/// `GX[as]` advances through the timer helpers themselves: phase 1 ends with `call tdF(as,.05,2)`
/// (:62387) and phase 2 with `call tdF(as,.15,1)` (:62396), and both re-enter through `ojt`, which
/// is what makes the phases alternate in that order. FOUNDATION 2026-11-15 correction: the `.03`,
/// `.05` s and `.15` s timeouts are map literals (not engine scheduling, contrary to the old
/// `notes/trait.md` claim), and this type does not charge them: FOUNDATION checkpoint 12 charges them
/// in `episode::RoundCombat::run_a11y` (`A11Y_AFTER_PHASE_ONE` / `A11Y_AFTER_PHASE_TWO`). The counter (entry *n* blasts when `n % 10 == 0` and resets) and the
/// per-unit writes are the map rules modelled here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A11yPulse {
    /// `RR` at `as*$1f4`: the number of phase-1 entries since the last blast (`:62357`, :62382).
    pub counter: u32,
    /// `GX[as]`: which effect phase the next entry runs.
    pub phase: A11yPhase,
}

impl Default for A11yPulse {
    fn default() -> Self {
        // `NdF(as,.03)` :62354 re-enters with `GX[as]+1` (:4454), so the first effect body is
        // phase 1 even though `o3o` watched phase 0 first.
        Self {
            counter: 0,
            phase: A11yPhase::One,
        }
    }
}

impl A11yPulse {
    /// Run one phase-1 entry (`:62355-:62388`) and advance to phase 2.
    ///
    /// The caller enumerates 875 around the caster with [`a11y_admits`] for the phase-1 writes
    /// (`Condition(PH)`/`LH` :62359). `blast_targets` is a **separate** count: the blast group is
    /// `Condition(iH)`/`I3o` :62380, i.e. every enemy in 875 regardless of `A04M` or turn speed.
    /// On a blast entry `I3o` :15484-:15489 runs once per target, each with its own `aVo` roll.
    pub fn phase_one_entry(&mut self, oi: &mut SharedOi, blast_targets: usize) -> A11yEntry {
        debug_assert_eq!(self.phase, A11yPhase::One);
        let (counter, blast) = a11y_tick(self.counter);
        self.counter = counter;
        self.phase = A11yPhase::Two; // `call tdF(as,.05,2)` :62387
        if !blast {
            return A11yEntry {
                counter,
                blast,
                yaw: None,
                blasts: Vec::new(),
            };
        }
        // `call hBF(as,0,yto(-25.,25.))` :62362 draws before the group is enumerated (:62380).
        let yaw = rolled_factor(-25.0, 25.0, oi);
        let blasts = (0..blast_targets)
            .map(|_| {
                let roll = rolled_factor(A11Y_BLAST_ROLL.0, A11Y_BLAST_ROLL.1, oi);
                a11y_blast_target(roll)
            })
            .collect();
        A11yEntry {
            counter,
            blast,
            yaw: Some(yaw),
            blasts,
        }
    }

    /// Phase 2's per-unit writes (`A3o` :4629-:4639, enumerated under `Condition(PH)` :62391) and
    /// the advance back to phase 1.
    ///
    /// `units` is `(has_mark_buff, has_marker)` for every unit `a11y_admits` accepts, and the
    /// result keeps the input order so the caller can apply it positionally.
    pub fn phase_two_entry(&mut self, units: &[(bool, bool)]) -> Vec<Vec<A11yWrite>> {
        debug_assert_eq!(self.phase, A11yPhase::Two);
        self.phase = A11yPhase::One; // `call tdF(as,.15,1)` :62396
        units
            .iter()
            .map(|(buff, marker)| a11y_phase_two_writes(*buff, *marker))
            .collect()
    }
}

/// One unit in `o3o`'s 875 radius, with every flag its callbacks read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A11yTarget {
    /// `IsUnitEnemy(...)` under the caster's owner, the first term of both filters (:11173, :77830).
    pub is_enemy: bool,
    /// `GetUnitAbilityLevel(unit,$4130344d)`: the `A04M` armour-break level, 0 when absent.
    pub armor_break_level: u32,
    /// `GetUnitTurnSpeed(unit)`, in thousandths (`490` is the map's `.49`).
    pub turn_speed_milli: u32,
    /// `GetUnitAbilityLevel(unit,$42303753)>0`: the `B07S` buff phase 1 skips and phase 2 needs.
    pub has_mark_buff: bool,
    /// Whether the unit already carries the `A11Z` marker (`:20998`, :4632).
    pub has_marker: bool,
}

impl A11yTarget {
    /// Whether `F3o` :11173 admits this unit: an enemy with `A04M` level 41+ whose turn speed is
    /// not already locked.
    pub fn admitted(&self) -> bool {
        a11y_admits(self.is_enemy, self.armor_break_level, self.turn_speed_milli)
    }

    /// Whether `y6o` :77830 admits this unit as a blast target: every enemy, no other gate.
    pub fn blast_target(&self) -> bool {
        a11y_blast_admits(self.is_enemy)
    }
}

/// One whole engine entry over the caster's 875 radius, ready for `env::use_trait`.
///
/// This is the one symbol an episode loop needs: it dispatches on [`A11yPulse::phase`] exactly as
/// `o3o` dispatches on `GX[as]` (:62349, :62355, :62389), so one call is one engine tick. Phase 1
/// applies `N3o`'s writes to every unit `F3o` admits (setting `has_marker` where the map adds it)
/// and blasts on the tenth entry; phase 2 applies `A3o`'s writes to every unit `F3o` admits.
///
/// `enemies` is the caller's enumeration of the radius: `episode::RoundCombat::run_a11y` passes the
/// lane bodies within 875 of `LC` (FOUNDATION checkpoint 12); an empty slice is a pure counter
/// step (plus the blast entry's `yto` draw). Keeping the shared-OI borrow here is what lets `env` call one function
/// instead of holding `state.shared` across an army borrow.
///
/// The returned entry is the phase-1 record; on a phase-2 entry it carries `blast == false` and no
/// draws, because `A3o` rolls nothing.
pub fn apply_a11y_entry(
    pulse: &mut A11yPulse,
    shared: &mut SharedOi,
    enemies: &mut [A11yTarget],
) -> A11yEntry {
    if pulse.phase == A11yPhase::Two {
        let admitted: Vec<usize> = enemies
            .iter()
            .enumerate()
            .filter(|(_, target)| target.admitted())
            .map(|(index, _)| index)
            .collect();
        let units: Vec<(bool, bool)> = admitted
            .iter()
            .map(|index| (enemies[*index].has_mark_buff, enemies[*index].has_marker))
            .collect();
        for (writes, index) in pulse.phase_two_entry(&units).into_iter().zip(admitted) {
            if writes.contains(&A11yWrite::AddMarker) {
                enemies[index].has_marker = true;
            }
        }
        return A11yEntry {
            counter: pulse.counter,
            blast: false,
            yaw: None,
            blasts: Vec::new(),
        };
    }
    for target in enemies.iter_mut() {
        if !target.admitted() {
            continue;
        }
        for write in a11y_phase_one_writes(target.has_mark_buff, target.has_marker) {
            if write == A11yWrite::AddMarker {
                target.has_marker = true;
            }
        }
    }
    let blast_targets = enemies
        .iter()
        .filter(|target| target.blast_target())
        .count();
    pulse.phase_one_entry(shared, blast_targets)
}

// ---------------------------------------------------------------------------
// `aCo`: the `A0SA` trait body's grants
// ---------------------------------------------------------------------------

/// `aCo` :35311-:35328's grant plan, field by field.
///
/// ```text
/// :35318 call UnitRemoveAbility(GetTriggerUnit(),$41305333)
/// :35319 set dN[lCo]=true
/// :35321 call UnitRemoveAbility(BN[lCo],$41303558)
/// :35322 call UnitAddAbility(BN[lCo],$41305337)
/// :35324 call UnitAddAbility(GetTriggerUnit(),$41305338)
/// :35325 call AddUnitAnimationProperties(GetTriggerUnit(),"alternate",true)
/// :35326 call UnitRemoveAbility(GetTriggerUnit(),GetSpellAbilityId())
/// ```
///
/// `BN[player]` is the per-player paper doll `D6o` creates (`CreateUnit(Player(w6o),$68303456,...)`
/// :4623), so `A0S7` lands on the doll while `A0S8` lands on the caster. The doll is the unit that
/// casts `acidbomb` (`IssueTargetOrder(BN[oSo],"acidbomb",HCo)` :64301), which is why the DoT is
/// the doll's `ANab` data rather than the caster's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcoGrants {
    /// Removed from the caster before anything else: `A0S3` (:35318).
    pub caster_removes: &'static [&'static str],
    /// `set dN[lCo]=true` (:35319), read by the `h0AI` body at :64295/:64332/:64354.
    pub sets_apo_flag: bool,
    /// Removed from the paper doll (`A05X`, :35321).
    pub doll_removes: &'static [&'static str],
    /// Added to the paper doll (`A0S7`, :35322).
    pub doll_adds: &'static [&'static str],
    /// Added to the caster (`A0S8`, :35324).
    pub caster_adds: &'static [&'static str],
    /// `AddUnitAnimationProperties(...,"alternate",true)` (:35325).
    pub animation: &'static str,
    /// The body ends by removing its own cast ability (:35326).
    pub removes_cast: bool,
}

/// `aCo`'s grants, in body order.
pub fn aco_grants() -> AcoGrants {
    AcoGrants {
        caster_removes: &["A0S3"],
        sets_apo_flag: true,
        doll_removes: &["A05X"],
        doll_adds: &["A0S7"],
        caster_adds: &["A0S8"],
        animation: "alternate",
        removes_cast: true,
    }
}

// ---------------------------------------------------------------------------
// `A0S8`'s rider and `A0S7`'s damage over time
// ---------------------------------------------------------------------------

/// `SYF` :27633-:27635's radius: the `450.` the group is enumerated with at :64305.
pub const A0S8_RIDER_RADIUS: f64 = 450.0;
/// `$30d40` in `aVo(GetAttacker(),GetEnumUnit(),$30d40+...` :27634.
pub const A0S8_RIDER_BASE: f64 = 200_000.0;
/// `$2710` in `(GetUnitAbilityLevel(GetEnumUnit(),$4130344d)-1)*$2710` :27634.
pub const A0S8_RIDER_PER_LEVEL: f64 = 10_000.0;

/// `SYF`'s per-target damage: `200000 + (A04M level - 1) * 10000` (:27634).
///
/// `GetUnitAbilityLevel` returns 0 for an absent ability and JASS integers are signed, so the map
/// really can produce `200000 - 10000`; this keeps that arithmetic signed rather than clamping.
pub fn a0s8_rider(armor_break_level: u32) -> f64 {
    A0S8_RIDER_BASE + (i64::from(armor_break_level) - 1) as f64 * A0S8_RIDER_PER_LEVEL
}

/// `A0S7`'s `ANab` data, as `war3map.w3a` carries it (overrides only; `A0S7` base `ANab`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct A0s7Dot {
    /// `Nab4@1`: the impact damage.
    pub impact: f64,
    /// `Nab5@1`: the damage of each `Nab6` tick.
    pub tick: f64,
    /// `Nab6@1`: the tick interval in seconds.
    pub interval: f64,
    /// `adur@1`: the total duration.
    pub duration: f64,
    /// `Nab3@1`: the armour cut.
    pub armor_cut: u32,
    /// `aare@1`: the effect radius.
    pub radius: f64,
}

/// `A0S7`'s DoT, decoded from its `war3map.w3a` row.
///
/// The tick handler is the engine's `ANab` (Acid Bomb) ability, not a script function: the only
/// script references to `$41305337` are the two `UnitAddAbility` writes in the `h0AI` body
/// (:64296, :64333) and the `UTo` modifier registration (:85058), and the ability is fired by the
/// paper doll's `IssueTargetOrder(BN[oSo],"acidbomb",HCo)` (:64301, :64338). Every number the
/// handler uses is the ability data below, so the rule is map data applied by the engine.
pub fn a0s7_dot() -> A0s7Dot {
    A0s7Dot {
        impact: 80_000.0,              // Nab4@1
        tick: 80_000.0,                // Nab5@1
        interval: f64::from(0.27_f32), // Nab6@1, a single-precision real
        duration: f64::from(2.7_f32),  // adur@1, a single-precision real
        armor_cut: 25,                 // Nab3@1
        radius: 450.0,                 // aare@1
    }
}

impl A0s7Dot {
    /// `R2I(adur / Nab6)`: how many damage ticks the engine lands. `2.7 / 0.27` in single
    /// precision is 9.9999996, so the count is the rounded ratio.
    pub fn tick_count(self) -> u32 {
        if self.interval <= 0.0 {
            return 0;
        }
        (self.duration / self.interval).round().max(0.0) as u32
    }

    /// The whole DoT's damage: one impact plus every tick.
    pub fn total(self) -> f64 {
        self.impact + self.tick * f64::from(self.tick_count())
    }
}

/// `A0PQ`'s `AOae` row: `Oae2@1`=0.07 attack speed (`Oae1@1`=0) at `aare@1`=800.
///
/// The trait body that grants it is `Tso` :29042-:29062 (`call UnitAddAbility(GetTriggerUnit(),`
/// `$41305051)` :29057), and it also summons an `h08L` (`CreateUnitAtLoc` :29058).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NativeAuraGrant {
    pub ability: &'static str,
    /// `Oae2@1`: the attack-speed delta.
    pub attack_speed: f64,
    /// `Oae1@1`: the movement-speed delta.
    pub move_speed: f64,
    /// `aare@1`.
    pub radius: f64,
}

/// `A0PQ`'s aura row.
///
/// `Oae2@1` is stored as a single-precision real (0.07_f32) and widened here, the same way the
/// `A0S7` interval is; the widening is what `war3map.w3a` holds, not a re-derivation.
pub fn a0pq_aura() -> NativeAuraGrant {
    NativeAuraGrant {
        ability: "A0PQ",
        attack_speed: f64::from(0.07_f32),
        move_speed: 0.0,
        radius: 800.0,
    }
}

// ---------------------------------------------------------------------------
// `A0D6`'s pulse (`uXo` / `yXo`, run by trigger `MA`)
// ---------------------------------------------------------------------------

/// `uXo` :71986 enumerates `750.` around the caster.
pub const A0D6_RADIUS: f64 = 750.0;
/// `GetUnitState(YXo,KXo)*.1` :78330: ten percent of the target's maximum life.
pub const A0D6_MAX_LIFE_PCT: f64 = 0.1;

/// `yXo` :78302-:78336's per-target damage, `:78330`:
///
/// ```text
/// :78330 call aVo(bXo,YXo,GetUnitState(YXo,KXo)*.1*(.79+.01*I2R(GetUnitAbilityLevel(YXo,$41313153))),1.,1.,ATTACK_TYPE_PIERCE,DAMAGE_TYPE_UNIVERSAL)
/// ```
///
/// The scale is the same `0.79 + 0.01 * level` the story's `A04Q` row uses, so this reads
/// [`crate::episode::damage_scale`] rather than restating it. `GetUnitAbilityLevel` is 0 when the
/// target does not carry `A11S`, which the map leaves at 0.79.
pub fn a0d6_pulse_damage(max_life: f64, a11s_level: u32) -> f64 {
    max_life * A0D6_MAX_LIFE_PCT * crate::episode::damage_scale(i64::from(a11s_level))
}

/// `yXo`'s own entry counter `RR` caps at `6` (`if LoadInteger(RR,0,as*$1f4)<6 and Qpo(YXo) then`
/// :78309), so one pulse run hits each target at most six times.
pub const A0D6_MAX_ENTRIES: u32 = 6;

// ---------------------------------------------------------------------------
// The 24 grants, settled
// ---------------------------------------------------------------------------

/// How one granted ability's effect is settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantClass {
    /// (a) A map rule, implemented in this module and pinned by a test.
    MapRule,
    /// (b) The effect is the engine's: an ability-data tick, a morph, a hero-attribute write or a
    /// timer cadence. The map supplies the numbers; no body of the trait performs it.
    Engine,
    /// (c) No trait-side effect: a marker another body reads, a cosmetic, a zero data field, or a
    /// recast that only runs another body.
    CosmeticOrUnitRule,
}

impl GrantClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MapRule => "a",
            Self::Engine => "b",
            Self::CosmeticOrUnitRule => "c",
        }
    }
}

/// One of the 24 abilities the 34 `state_only` trait rows grant, with the line that settles it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrantVerdict {
    pub ability: &'static str,
    /// The `war3map.w3a` base the row overrides.
    pub base: &'static str,
    pub class: GrantClass,
    /// 1-based line of the decisive script statement.
    pub line: u32,
    /// Bytes that must occur on that line, so the citation is checked, not asserted.
    pub snippet: &'static str,
    /// One sentence stating what that line settles.
    pub note: &'static str,
}

/// The 24 grants, in rawcode order, each settled as (a)/(b)/(c).
///
/// The set is exactly the one `state_only_rows_grant_abilities_that_trait_specs_does_not_decode`
/// measures on the real map; this table adds the verdict. Every `snippet` is checked against
/// `line` on the recovered script by `grant_verdicts_cite_lines_that_say_what_they_claim`.
pub const GRANT_VERDICTS: &[GrantVerdict] = &[
    GrantVerdict {
        ability: "A03L",
        base: "Aimp",
        class: GrantClass::CosmeticOrUnitRule,
        line: 37_301,
        snippet: "GetUnitAbilityLevel(gho,$4130334c)==1",
        note: "`bho` :37276, the carrier's own attack handler, reads the ability as a life-refill marker; `Aimp` carries no field and no trait body acts on it.",
    },
    GrantVerdict {
        ability: "A0B6",
        base: "ANcl",
        class: GrantClass::CosmeticOrUnitRule,
        line: 37_449,
        snippet: "call UnitAddAbility(Tqo,$41304236)",
        note: "the A0B6 body only adds the button; `Wfo` :32238 gates the cast trigger `Jk` on the spell id, so the summon is the player's cast, not a trait effect.",
    },
    GrantVerdict {
        ability: "A0D6",
        base: "Aimp",
        class: GrantClass::MapRule,
        line: 78_330,
        snippet: "GetUnitState(YXo,KXo)*.1*(.79+.01*I2R(GetUnitAbilityLevel(YXo,$41313153)))",
        note: "`MA`'s action `uXo`/`yXo` pulses 10% of the target's maximum life in 750, decoded by `a0d6_pulse_damage`; the pulse cadence is the engine timer.",
    },
    GrantVerdict {
        ability: "A0M6",
        base: "Aimp",
        class: GrantClass::CosmeticOrUnitRule,
        line: 33_424,
        snippet: "if GetUnitAbilityLevel(G4o,$41304d36)==1 then",
        note: "`Y4o` :33365, the carrier's own attack handler, reads the ability as a life-refill marker.",
    },
    GrantVerdict {
        ability: "A0OG",
        base: "AEme",
        class: GrantClass::Engine,
        line: 49_426,
        snippet: "call UnitMakeAbilityPermanent(Hjo,true,$41304f47)",
        note: "`AEme` with `Emeu@1`=h0BW: the body only adds the morph ability permanently; the transform is the engine's.",
    },
    GrantVerdict {
        ability: "A0PQ",
        base: "AOae",
        class: GrantClass::MapRule,
        line: 29_057,
        snippet: "call UnitAddAbility(GetTriggerUnit(),$41305051)",
        note: "`AOae` row: `Oae2@1`=0.07 attack speed at `aare@1`=800, decoded by `a0pq_aura`.",
    },
    GrantVerdict {
        ability: "A0RU",
        base: "Aimp",
        class: GrantClass::Engine,
        line: 5_402,
        snippet: "call ModifyHeroStat(bj_HEROSTAT_STR,NIF,bj_MODIFYMETHOD_ADD,10)",
        note: "`AIF` raises the ability to 2 at hero level 20 and writes +10 STR/AGI/INT; FOUNDATION checkpoint 11 runs it on the `PC` hero (`Attacker::hero`, `EpisodeState::hero_add_xp`).",
    },
    GrantVerdict {
        ability: "A0S7",
        base: "ANab",
        class: GrantClass::MapRule,
        line: 64_301,
        snippet: "call IssueTargetOrder(BN[oSo],\"acidbomb\",HCo)",
        note: "the paper doll casts `acidbomb`; the DoT is the `ANab` data (`Nab4`/`Nab5`=80000, `Nab6`=0.27, `Nab3`=25, `aare`=450, `adur`=2.7), decoded by `a0s7_dot`.",
    },
    GrantVerdict {
        ability: "A0S8",
        base: "Aliq",
        class: GrantClass::MapRule,
        line: 27_634,
        snippet: "$30d40+(GetUnitAbilityLevel(GetEnumUnit(),$4130344d)-1)*$2710",
        note: "`SYF`'s rider `$30d40+(A04M level-1)*$2710` per target in 450, decoded by `a0s8_rider`.",
    },
    GrantVerdict {
        ability: "A0T4",
        base: "Aimp",
        class: GrantClass::CosmeticOrUnitRule,
        line: 11_841,
        snippet: "if GetUnitAbilityLevel(woF,$41305434)==4 then",
        note: "`FFF` :11827, the carrier's own attack handler, reads the level as a stack counter for its summon rolls.",
    },
    GrantVerdict {
        ability: "A0YS",
        base: "Afod",
        class: GrantClass::CosmeticOrUnitRule,
        line: 55_703,
        snippet: "call UnitRemoveAbility(GetTriggerUnit(),$41305953)",
        note: "the marker is removed when `A0T4` reaches level 4; it gates the other ability and has no effect of its own.",
    },
    GrantVerdict {
        ability: "A11H",
        base: "Awfb",
        class: GrantClass::CosmeticOrUnitRule,
        line: 29_008,
        snippet: "call UnitAddAbility(MpF,$41313148)",
        note: "`TpF` :28998 only adds the button; the cast machine `rut` :68888 is the player's cast, not the trait body.",
    },
    GrantVerdict {
        ability: "A11N",
        base: "Aimp",
        class: GrantClass::CosmeticOrUnitRule,
        line: 20_198,
        snippet: "if GetUnitAbilityLevel(LoadUnitHandle(KR,0,as*$1f4),$4131314e)>0 then",
        note: "`MHo`'s last phase increments `SetUnitUserData` when the ability is present; a counter, not damage.",
    },
    GrantVerdict {
        ability: "A11T",
        base: "Aimp",
        class: GrantClass::CosmeticOrUnitRule,
        line: 33_054,
        snippet: "if GetUnitAbilityLevel(POo,$41313154)>0 then",
        note: "`XOo` :33047, the carrier's own attack handler, gates a frost-armor branch on the ability.",
    },
    GrantVerdict {
        ability: "A123",
        base: "Aimp",
        class: GrantClass::CosmeticOrUnitRule,
        line: 8_402,
        snippet: "if GetUnitAbilityLevel(NTt,$41313233)>0 then",
        note: "`CTt` :8386, the carrier's own attack handler, gates a frost-armor branch on the ability.",
    },
    GrantVerdict {
        ability: "A12L",
        base: "Aspb",
        class: GrantClass::CosmeticOrUnitRule,
        line: 62_695,
        snippet: "call UnitAddAbility(qSF,$4131324c)",
        note: "`Aspb` with `spb1@1`=A12N,A12O,A12R,A12Q: a spell book, i.e. four buttons and no shared effect.",
    },
    GrantVerdict {
        ability: "A131",
        base: "ACsi",
        class: GrantClass::CosmeticOrUnitRule,
        line: 70_767,
        snippet: "call UnitAddAbility(qUt,$41313331)",
        note: "`tJt` :70757 only swaps `A130` for the button and `adur@1`=0, so there is no duration to model either.",
    },
    GrantVerdict {
        ability: "A188",
        base: "AEme",
        class: GrantClass::Engine,
        line: 9_605,
        snippet: "call UnitMakeAbilityPermanent(GetTriggerUnit(),true,$41313838)",
        note: "`AEme` with `Emeu@1`=H0BV: the body only adds the morph ability permanently; the transform is the engine's.",
    },
    GrantVerdict {
        ability: "A1AW",
        base: "Aimp",
        class: GrantClass::CosmeticOrUnitRule,
        line: 14_838,
        snippet: "if GetUnitAbilityLevel(Zdo,$41314157)==1 then",
        note: "`Hdo` :14823, the carrier's own attack handler, reads the ability for its life-refill branch.",
    },
    GrantVerdict {
        ability: "A1CE",
        base: "AEme",
        class: GrantClass::Engine,
        line: 52_847,
        snippet: "call UnitMakeAbilityPermanent(GetTriggerUnit(),true,$41314345)",
        note: "`AEme` with `Emeu@1`=H0CL: the body only adds the morph ability permanently; the transform is the engine's.",
    },
    GrantVerdict {
        ability: "A201",
        base: "AHtb",
        class: GrantClass::CosmeticOrUnitRule,
        line: 19_784,
        snippet: "call UnitAddAbility(GetTriggerUnit(),$41323031)",
        note: "`AHtb` with `Htb1@1`=0: zero damage, and the cast is a player action no trait body performs.",
    },
    GrantVerdict {
        ability: "A202",
        base: "AHtb",
        class: GrantClass::CosmeticOrUnitRule,
        line: 54_006,
        snippet: "call UnitAddAbility(Ufo,$41323032)",
        note: "`AHtb` with `Htb1@1`=0: zero damage, and the cast is a player action no trait body performs.",
    },
    GrantVerdict {
        ability: "A207",
        base: "Aspb",
        class: GrantClass::CosmeticOrUnitRule,
        line: 7_394,
        snippet: "call UnitAddAbility(Vut,$41323037)",
        note: "`Aspb` with `spb1@1`=A204,A205,A206: a spell book, i.e. three buttons and no shared effect.",
    },
    GrantVerdict {
        ability: "A0BS",
        base: "AHtb",
        class: GrantClass::CosmeticOrUnitRule,
        line: 25_522,
        snippet: "call UnitAddAbility(GetTriggerUnit(),$41304253)",
        note: "`AHtb` with `Htb1@1`=0: zero damage, and no body reads the granted ability.",
    },
];

/// [`GRANT_VERDICTS`] for one ability.
pub fn grant_verdict(ability: &str) -> Option<&'static GrantVerdict> {
    GRANT_VERDICTS.iter().find(|row| row.ability == ability)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attacker(raw: &str) -> Attacker {
        Attacker::new(raw, 1, 1, 1, 1.0, 1.0)
    }

    fn skill_table() -> BTreeMap<String, ProcSkill> {
        let mut table = BTreeMap::new();
        table.insert(
            "h05C".to_owned(),
            ProcSkill::new("h05C", 0.075, 850000.0, 650.0),
        );
        table.insert(
            "h04A".to_owned(),
            ProcSkill::new("h04A", 0.05, 1_850_000.0, 625.0),
        );
        table
    }

    fn triples(procs: &BTreeMap<String, ProcSkill>) -> BTreeMap<String, (f64, f64, f64)> {
        procs
            .iter()
            .map(|(unit, proc)| (unit.clone(), (proc.chance, proc.damage, proc.radius)))
            .collect()
    }

    /// Measured on the frozen oracle: `trait_skills.trait_procs(1)`.
    const RANK1: &[(&str, f64, f64, f64)] = &[
        ("H090", 0.1, 400000.0, 650.0),
        ("H096", 0.125, 175000.0, 485.0),
        ("H097", 0.125, 2250000.0, 700.0),
        ("H09H", 0.15, 550000.0, 475.0),
        ("H0B4", 0.1, 300000.0, 350.0),
        ("h04A", 0.05, 1850000.0, 625.0),
        ("h04G", 0.1, 400000.0, 500.0),
        ("h04Q", 0.125, 1750000.0, 900.0),
        ("h05C", 0.075, 250000.0, 850.0),
        ("h0CJ", 0.12, 250000.0, 400.0),
    ];

    /// Measured on the frozen oracle: `trait_skills.trait_procs(2)`.
    const RANK2: &[(&str, f64, f64, f64)] = &[
        ("H090", 0.1, 400000.0, 650.0),
        ("H096", 0.125, 175000.0, 485.0),
        ("H097", 0.125, 2250000.0, 700.0),
        ("H09H", 0.16, 550000.0, 475.0),
        ("H0B4", 0.1, 600000.0, 450.0),
        ("h04A", 0.05, 2220000.0, 625.0),
        ("h04G", 0.1, 400000.0, 500.0),
        ("h04Q", 0.125, 1750000.0, 900.0),
        ("h05C", 0.1, 250000.0, 850.0),
        ("h0CJ", 0.12, 250000.0, 400.0),
    ];

    fn expected(rows: &[(&str, f64, f64, f64)]) -> BTreeMap<String, (f64, f64, f64)> {
        rows.iter()
            .map(|(unit, chance, damage, radius)| ((*unit).to_owned(), (*chance, *damage, *radius)))
            .collect()
    }

    #[test]
    fn trait_procs_match_the_oracle_at_both_ranks() {
        assert_eq!(triples(&trait_procs(1)), expected(RANK1));
        assert_eq!(triples(&trait_procs(2)), expected(RANK2));
        assert_eq!(TRAIT_SPECS.len(), 40, "TRAIT_SKILLS has 40 entries");
    }

    /// The seven rows `trait_skills.py` decodes only from the ability tooltips. None of their
    /// rawcodes occurs in the recovered script, so the numbers come from the oracle table
    /// (`ordr/trait_skills.py`) and not from a script line.
    #[test]
    fn tooltip_only_rows_carry_their_decoded_numbers() {
        let spec = |unit: &str, ability: &str| {
            TRAIT_SPECS
                .iter()
                .find(|spec| spec.unit == unit && spec.ability == ability)
                .unwrap_or_else(|| panic!("{unit}/{ability} missing"))
        };
        let number = |unit: &str, ability: &str, key: &str, rank: u32| {
            spec(unit, ability)
                .values
                .iter()
                .find(|(name, _)| *name == key)
                .and_then(|(_, value)| number_at(value, rank))
        };

        // A0RM: crit multiplier 6.25 -> 8.0, 0.1s stun, 20% -> 100% pagi in an 850 radius.
        assert_eq!(number("h07I", "A0RM", "crit", 1), Some(6.25));
        assert_eq!(number("h07I", "A0RM", "crit", 2), Some(8.0));
        assert_eq!(number("h07I", "A0RM", "stun_seconds", 1), Some(0.1));
        assert_eq!(number("h07I", "A0RM", "pagi_chance", 2), Some(1.0));
        assert_eq!(number("h07I", "A0RM", "pagi_radius", 2), Some(850.0));
        // A0IN: 25% -> 50% self damage; 60 normal armor pen, 70 -> 180 against bosses.
        assert_eq!(number("h04F", "A0IN", "self_damage_pct", 2), Some(0.5));
        assert_eq!(number("h04F", "A0IN", "armor_pen_normal", 1), Some(60.0));
        assert_eq!(number("h04F", "A0IN", "armor_pen_boss", 2), Some(180.0));
        // A0LE: 10% crit at 5x over 10 levels, 1.5% skill and 0.5% volley per level.
        assert_eq!(number("h057", "A0LE", "crit_chance", 1), Some(0.1));
        assert_eq!(number("h057", "A0LE", "crit_mult", 1), Some(5.0));
        assert_eq!(number("h057", "A0LE", "levels", 1), Some(10.0));
        assert_eq!(
            number("h057", "A0LE", "skill_flat_pct_per_level", 1),
            Some(0.015)
        );
        assert_eq!(
            number("h057", "A0LE", "volley_pct_per_level", 1),
            Some(0.005)
        );
        // A0V8: 600 radius nami punch at 3,000,000, 2x at 40 stacks, mana drain 4 -> 6 / 2 -> 3.
        assert_eq!(number("H0BX", "A0V8", "nami_punch_radius", 1), Some(600.0));
        assert_eq!(
            number("H0BX", "A0V8", "nami_punch_damage", 1),
            Some(3000000.0)
        );
        assert_eq!(number("H0BX", "A0V8", "stack40_bonus_pct", 1), Some(2.0));
        assert_eq!(
            number("H0BX", "A0V8", "mana_drain_imsa_cheheom", 2),
            Some(6.0)
        );
        assert_eq!(number("H0BX", "A0V8", "mana_drain_oil_shock", 1), Some(2.0));
        // A174: 3 hp/s, and the rank-2-only 60 hp to 2 targets every 20s in a 450 radius.
        assert_eq!(number("h08O", "A174", "hp_regen_per_second", 1), Some(3.0));
        assert_eq!(
            number("h08O", "A174", "regen_every_seconds", 1),
            None,
            "rank 1 has no regeneration tick"
        );
        assert_eq!(number("h08O", "A174", "regen_every_seconds", 2), Some(20.0));
        assert_eq!(number("h08O", "A174", "regen_amount", 2), Some(60.0));
        assert_eq!(number("h08O", "A174", "regen_targets", 2), Some(2.0));
        assert_eq!(number("h08O", "A174", "regen_radius", 2), Some(450.0));
        // A0UA: 9% clone in 300 radius, 50,000 damage, 2.5s stun, half shadow scale.
        assert_eq!(number("h084", "A0UA", "clone_chance", 1), Some(0.09));
        assert_eq!(number("h084", "A0UA", "clone_radius", 1), Some(300.0));
        assert_eq!(number("h084", "A0UA", "clone_damage", 1), Some(50000.0));
        assert_eq!(number("h084", "A0UA", "clone_stun", 1), Some(2.5));
        assert_eq!(number("h084", "A0UA", "shadow_scale", 1), Some(0.5));
        assert_eq!(number("h084", "A0UA", "multi_clone_chance", 2), Some(0.05));
        assert_eq!(
            number("h084", "A0UA", "multi_clone_damage", 2),
            Some(70000.0)
        );
        // A0LZ: 11% ally damage over the whole map.
        assert_eq!(number("h04E", "A0LZ", "ally_damage_pct", 1), Some(0.11));

        // These seven were the last empty rows.
        let empty = TRAIT_SPECS
            .iter()
            .filter(|spec| spec.values.is_empty())
            .map(|spec| (spec.unit, spec.ability))
            .collect::<Vec<_>>();
        assert!(empty.is_empty(), "still empty: {empty:?}");

        // None of the seven feeds `trait_procs`: no row carries a chance/damage pair, so filling
        // them cannot add a proc for their carrier.
        let rank1 = trait_procs(1);
        let rank2 = trait_procs(2);
        for unit in ["h07I", "h04F", "h057", "H0BX", "h08O", "h084", "h04E"] {
            assert!(!rank1.contains_key(unit), "{unit} gained a rank-1 proc");
            assert!(!rank2.contains_key(unit), "{unit} gained a rank-2 proc");
        }
    }

    #[test]
    fn rank_two_unresolved_falls_back_to_rank_one() {
        // h04G/A0QS is forced to rank 1, which is why its rank-2 numbers equal rank 1's.
        assert_eq!(trait_procs(2)["h04G"].chance, trait_procs(1)["h04G"].chance);
        assert_eq!(trait_procs(2)["h04G"].damage, trait_procs(1)["h04G"].damage);
        assert_eq!(RANK2_IDENTICAL.len(), 1);
    }

    #[test]
    fn the_verified_track_exposes_only_a0rn() {
        assert_eq!(spells_for_track(TraitTrack::Verified), vec!["A0RN"]);
        assert_eq!(
            spells_for_track(TraitTrack::TooltipExperimental),
            vec!["A0RN", "A0SF", "A12I"]
        );
        assert_eq!(TraitTrack::from_str("verified"), Ok(TraitTrack::Verified));
        assert_eq!(
            TraitTrack::from_str("tooltip-experimental"),
            Ok(TraitTrack::TooltipExperimental)
        );
        assert!(TraitTrack::from_str("nope").is_err());
    }

    fn at(raw: &str) -> Attacker {
        let mut unit = attacker(raw);
        unit.uid = 1;
        unit
    }

    #[test]
    fn can_use_matches_the_map_gate() {
        let mut carrier = attacker("h05C");
        carrier.uid = 1;
        assert!(can_use(&carrier, "A0RN", 4, TraitTrack::Verified));
        assert!(!can_use(&carrier, "A0RN", 3, TraitTrack::Verified));

        let unslotted = attacker("h05C");
        assert!(
            !can_use(&unslotted, "A0RN", 4, TraitTrack::Verified),
            "uid 0"
        );
        assert!(
            !can_use(&attacker("h04A"), "A0RN", 4, TraitTrack::Verified),
            "wrong caster"
        );
        assert!(
            !can_use(&carrier, "A0SF", 4, TraitTrack::Verified),
            "unverified"
        );
        assert!(
            can_use(&at("h04A"), "A0SF", 4, TraitTrack::TooltipExperimental),
            "the tooltip track exposes it for its own caster"
        );
        assert!(
            !can_use(&carrier, "A999", 9, TraitTrack::Verified),
            "unknown"
        );
    }

    #[test]
    fn apply_trait_raises_the_listed_abilities_and_removes_the_cast() {
        let mut unit = attacker("h05C");
        unit.uid = 1;
        unit.ability_levels.insert("A0NR".to_owned(), 1);
        apply_trait(&mut unit, "A0RN").expect("valid cast");
        assert_eq!(unit.ability_levels["A0NR"], 2);
        assert_eq!(unit.ability_levels["A0NS"], 2, "absent reads 1, then +1");
        assert!(unit.removed.contains("A0RN"));
        // The map body itself does not guard a second cast; the mask does.
        apply_trait(&mut unit, "A0RN").expect("the body repeats");
        assert_eq!(unit.ability_levels["A0NR"], 3);
        assert_eq!(
            apply_trait(&mut attacker("h04A"), "A0RN"),
            Err(TraitError::WrongCaster {
                unit: "h04A".to_owned(),
                spell: "A0RN".to_owned()
            })
        );
        assert_eq!(
            apply_trait(&mut unit, "A999"),
            Err(TraitError::UnknownSpell("A999".to_owned()))
        );
    }

    #[test]
    fn attacker_skill_matches_the_oracle_cases() {
        let table = skill_table();
        let fresh = |raw: &str| attacker(raw);
        let with = |raw: &str, levels: &[(&str, u32)]| {
            let mut unit = attacker(raw);
            for (ability, level) in levels {
                unit.ability_levels.insert((*ability).to_owned(), *level);
            }
            unit
        };
        let chance = |raw: &str, levels: &[(&str, u32)], track| {
            attacker_skill(&with(raw, levels), &table, track).map(|proc| proc.chance)
        };

        assert_eq!(
            attacker_skill(&fresh("h05C"), &table, TraitTrack::Verified)
                .unwrap()
                .chance,
            0.075
        );
        assert_eq!(
            chance("h05C", &[("A0NR", 1)], TraitTrack::Verified),
            Some(0.075)
        );
        assert_eq!(
            chance("h05C", &[("A0NR", 2)], TraitTrack::Verified),
            Some(0.1)
        );
        assert_eq!(
            chance("h05C", &[("A0NR", 3)], TraitTrack::Verified),
            Some(0.125)
        );
        // Tooltip track takes the rank-2 table row instead.
        let rank2 = attacker_skill(
            &with("h05C", &[("A0NR", 2)]),
            &table,
            TraitTrack::TooltipExperimental,
        )
        .expect("rank2 proc");
        assert_eq!(
            (rank2.chance, rank2.damage, rank2.radius),
            (0.1, 250000.0, 850.0)
        );
        // Unverified trait: the base proc is unchanged even at level 2.
        assert_eq!(
            chance("h04A", &[("A0SD", 2)], TraitTrack::Verified),
            Some(0.05)
        );
        let tooltip = attacker_skill(
            &with("h04A", &[("A0SD", 2)]),
            &table,
            TraitTrack::TooltipExperimental,
        )
        .expect("rank2 proc");
        assert_eq!(tooltip.damage, 2_220_000.0);
        // A non-trait raw keeps its table proc (and `None` when the table has none).
        assert!(attacker_skill(&attacker("h05P"), &table, TraitTrack::Verified).is_none());
    }

    #[test]
    fn trait_use_extraction_reads_the_handler_body() {
        let text = "\
globals
    integer tv
endglobals
function Register takes nothing returns nothing
    set tv=function Handler
    call Kdt(12,$41303445,tv)
endfunction
function Handler takes nothing returns nothing
    if GetPlayerState(GetOwningPlayer(GetTriggerUnit()),PLAYER_STATE_RESOURCE_FOOD_USED)<4 then
        return
    endif
    call IncUnitAbilityLevel(GetTriggerUnit(),$41303442)
    call IncUnitAbilityLevel(u,$41303444)
    call SetUnitAbilityLevel(GetTriggerUnit(),$41303442,2)
    call UnitAddAbility(GetTriggerUnit(),$41303441)
    call SetPlayerAbilityAvailable(GetOwningPlayer(GetTriggerUnit()),$41303445,false)
    call TriggerExecute(After)
    call UnitRemoveAbility(GetTriggerUnit(),GetSpellAbilityId())
    call SetPlayerStateBJ(GetOwningPlayer(GetTriggerUnit()),PLAYER_STATE_RESOURCE_FOOD_USED,GetPlayerState(GetOwningPlayer(GetTriggerUnit()),PLAYER_STATE_RESOURCE_FOOD_USED)-4)
endfunction
";
        let mut casters = BTreeMap::new();
        casters.insert(
            "A04E".to_owned(),
            vec!["H099".to_owned(), "H0C9".to_owned()],
        );
        let rows = extract_rows(text, "war3map-recovered.j", &casters);
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.spell, "A04E");
        assert_eq!(row.handler, "Handler");
        assert_eq!(row.handler_line, 8);
        assert_eq!(row.cost_points, Some(4));
        assert!(row.requires_points_check);
        assert_eq!(row.inc_abilities, vec!["A04B", "A04D"]);
        assert_eq!(row.set_abilities, vec![("A04B".to_owned(), 2)]);
        assert_eq!(row.add_abilities, vec!["A04A"]);
        assert_eq!(row.disables, vec!["A04E"]);
        assert_eq!(row.creates, Vec::<String>::new());
        assert!(!row.replaces_unit);
        assert!(row.removes_cast_ability);
        assert_eq!(row.trigger_executes, vec!["After"]);
        assert_eq!(row.casters, vec!["H099", "H0C9"]);
        assert_eq!(
            row.combat_effect_status,
            "unsupported_per_attacker_ability_state"
        );
        assert_eq!(
            row.citations.len(),
            3,
            "registration + the two FOOD_USED lines"
        );
    }

    #[test]
    fn lines_after_endfunction_still_belong_to_the_body() {
        // A quirk the oracle keeps: `_funcs` only stops at the next `function` header.
        let text = "function Handler takes nothing returns nothing\nendfunction\ncall UnitAddAbility(u,$41303441)\n";
        let funcs = functions(text);
        assert_eq!(funcs["Handler"].lines.len(), 2);
        assert_eq!(
            hex_ability_calls(
                &funcs["Handler"]
                    .lines
                    .iter()
                    .map(|(_, line)| line.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
                "UnitAddAbility("
            ),
            vec!["41303441"]
        );
    }

    #[test]
    fn a_trailing_newline_does_not_add_a_line() {
        assert_eq!(lines("a\nb\n"), vec!["a", "b"]);
        assert_eq!(lines("a\nb"), vec!["a", "b"]);
        assert_eq!(lines("a\n\n"), vec!["a", ""]);
        assert!(lines("").is_empty());
    }

    #[test]
    fn bindings_are_first_wins_and_registrations_keep_script_order() {
        let bindings =
            function_bindings("set a=function One\nset a=function Two\nset b=function Three\n");
        assert_eq!(bindings["a"], "One");
        assert_eq!(bindings["b"], "Three");
        assert_eq!(
            kdt_registration("    call Kdt(12,$41303445,tv)"),
            Some(("41303445".to_owned(), "tv".to_owned()))
        );
        assert_eq!(kdt_registration("call Kdt(13,$41303445,tv)"), None);
        assert_eq!(kdt_registration("call Kdt(12,$4130344,tv)"), None);
    }

    #[test]
    fn trait_book_applies_the_exact_handler_body() {
        let mut book = TraitBook::default();
        book.handlers.insert(
            "A0RN".to_owned(),
            TraitHandler {
                spell: "A0RN".to_owned(),
                handler: "HFo".to_owned(),
                handler_line: 1,
                casters: ["h05C".to_owned()].into_iter().collect(),
                inc: vec!["A0NS".to_owned(), "A0NR".to_owned()],
                add: vec!["A0NN".to_owned()],
                set: vec![("A0NS".to_owned(), 3)],
                disables: Vec::new(),
                creates: Vec::new(),
                replaces_unit: false,
                trigger_executes: Vec::new(),
                removes_cast: true,
                citations: Vec::new(),
            },
        );
        let mut unit = attacker("h05C");
        unit.uid = 1;
        assert!(book.can_use(&unit, "A0RN", 4));
        let plan = book.apply_use(&mut unit, "A0RN").expect("valid");
        assert_eq!(plan.cost_points, 4);
        assert_eq!(unit.ability_levels["A0NR"], 2);
        assert_eq!(unit.ability_levels["A0NS"], 3, "set wins over inc");
        assert!(unit.abilities.contains("A0NN"));
        assert!(unit.removed.contains("A0RN"));
        assert!(!book.can_use(&unit, "A0RN", 4), "removed cast is spent");
        assert!(matches!(
            book.apply_use(&mut attacker("h04A"), "A0RN"),
            Err(TraitError::WrongCaster { .. })
        ));
        assert_eq!(book.effect_status("A0RN"), "rank_model");
        assert_eq!(book.effect_status("A0ZZ"), "unknown");
    }

    #[test]
    fn the_upgrade_table_is_the_oracle_table() {
        assert_eq!(TRAIT_UPGRADES.len(), 41);
        let rows = by_unit("h05C");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].ability, "A0NS");
        assert_eq!(
            by_unit("h057")
                .iter()
                .map(|row| row.levels)
                .collect::<Vec<_>>(),
            vec![2, 10, 2]
        );
    }

    fn unpack_dir() -> Option<std::path::PathBuf> {
        let mut here = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        loop {
            let candidate = here.join("waves/ordr-2331-rules/unpack");
            if candidate.join("war3map-recovered.j").is_file() {
                return Some(candidate);
            }
            if !here.pop() {
                return None;
            }
        }
    }

    #[test]
    fn a0te_tail_writes_a0rf_only_after_level_twenty() {
        // `Aio` :6349 writes A0TA to 20, then `hio` :6328-:6329 writes A0RF to 2.
        let mut unit = attacker("h05I");
        unit.ability_levels.insert("A0TA".to_owned(), 20);
        unit.ability_levels.insert("A0TC".to_owned(), 20);
        assert!(a0te_hio(&mut unit));
        assert_eq!(unit.ability_level("A0RF"), 2);
        assert!(!a0te_hio(&mut unit), "A0RF is already 2 (:6325)");

        // Below level 20 the map's only branch is the Mto(1,100)<=2 roll (:6333), which `Aio`
        // cannot reach because :6349 writes the level first. The port consumes no draw.
        let mut early = attacker("h05I");
        early.ability_levels.insert("A0TA".to_owned(), 19);
        assert!(!a0te_hio(&mut early));
        assert_eq!(early.ability_level("A0RF"), 1, "absent stays absent");
    }

    /// The 34 `state_only` rows, as `TraitBook::effect_status` classifies them on the real map.
    ///
    /// Pins the census the `trait` family's residual describes: 34 rows, 12 of which grant no
    /// ability at all (`inc` and `add` both empty) and 22 of which add 24 distinct abilities (two
    /// rows add two each: `A0SA` -> `A0S7`+`A0S8`, `A0T3` -> `A0T4`+`A0YS`). None of the 24 is a
    /// `TRAIT_SPECS` row, so no granted ability has a decoded rank model to attach. The oracle's
    /// tooltip table is `TRAIT_SPECS` plus `A0IH` (present only in `TRAIT_UPGRADES`), so absence
    /// here is absence there too.
    #[test]
    fn state_only_rows_grant_abilities_that_trait_specs_does_not_decode() {
        let Some(unpack) = unpack_dir() else {
            eprintln!(
                "SKIP state_only_rows_grant_abilities_that_trait_specs_does_not_decode: map unpack not found"
            );
            return;
        };
        let script = crate::unpack::load_script(&unpack).expect("script");
        let w3u = std::fs::read(unpack.join("war3map.w3u")).expect("w3u");
        let book = TraitBook::load(&script, &w3u).expect("book");

        let mut state_only: Vec<(&str, &TraitHandler)> = book
            .handlers
            .iter()
            .filter(|(spell, _)| book.effect_status(spell) == "state_only")
            .map(|(spell, handler)| (spell.as_str(), handler))
            .collect();
        state_only.sort_by_key(|(spell, _)| *spell);

        let spells: Vec<&str> = state_only.iter().map(|(spell, _)| *spell).collect();
        assert_eq!(
            spells,
            [
                "A04E", "A04L", "A0AF", "A0AZ", "A0BT", "A0CK", "A0DX", "A0MI", "A0OO", "A0OT",
                "A0P0", "A0PF", "A0Q8", "A0RS", "A0S2", "A0SA", "A0T3", "A0TE", "A0VO", "A11E",
                "A11G", "A11O", "A11Q", "A11X", "A11Y", "A126", "A129", "A12D", "A12Z", "A130",
                "A14M", "A19C", "A1AV", "A203",
            ],
            "the 34 state_only rows"
        );

        let no_grant: Vec<&str> = state_only
            .iter()
            .filter(|(_, handler)| handler.inc.is_empty() && handler.add.is_empty())
            .map(|(spell, _)| *spell)
            .collect();
        assert_eq!(
            no_grant,
            [
                "A04E", "A0CK", "A0DX", "A0OO", "A0Q8", "A0TE", "A0VO", "A11X", "A11Y", "A12Z",
                "A14M", "A19C",
            ],
            "12 rows only set abilities or summon/re-create"
        );

        let mut grants: BTreeSet<&str> = BTreeSet::new();
        for (_, handler) in &state_only {
            grants.extend(handler.inc.iter().map(String::as_str));
            grants.extend(handler.add.iter().map(String::as_str));
        }
        assert_eq!(
            grants,
            BTreeSet::from([
                "A03L", "A0B6", "A0BS", "A0D6", "A0M6", "A0OG", "A0PQ", "A0RU", "A0S7", "A0S8",
                "A0T4", "A0YS", "A11H", "A11N", "A11T", "A123", "A12L", "A131", "A188", "A1AW",
                "A1CE", "A201", "A202", "A207",
            ]),
            "24 granted abilities"
        );
        for ability in &grants {
            assert!(
                !TRAIT_SPECS.iter().any(|spec| spec.ability == *ability),
                "{ability} has a TRAIT_SPECS row, so its row would not be state_only"
            );
        }

        // The rows that do grant something are 34 - 12 = 22; two of them grant two abilities.
        assert_eq!(
            state_only
                .iter()
                .filter(|(_, handler)| !handler.inc.is_empty() || !handler.add.is_empty())
                .count(),
            22
        );
    }

    /// `A11Y` is `Kdt(12,$41313159,J5)` :82245 with `J5=U6o` :80190. `U6o` :29489-:29508 applies
    /// the trait's own writes (`A15J` -> 2 :29505, `A11Y` disabled for the player :29506) and then
    /// runs the shared trigger: `call TriggerExecute(tn)` :29504. `tn`'s action is `o3o`
    /// (`set U5=function o3o` :80189, `set tn=CreateTrigger()` :82242), whose body :62346-:62399 is
    /// a cast-engine phase machine driven by `GX[as]` (0/1/2 at :62349, :62355, :62389), the timer
    /// helpers `NdF`/`tdF`/`KaF`, and `hft` group callbacks (`PH`/`LH` :62359, `iH`/`mH` :62377,
    /// `PH`/`GH` :62391). This test pins the wiring; the effect itself is the trigger, not the
    /// trait row, so there is nothing in the trait table to attach it to.
    #[test]
    fn a11y_effect_body_is_the_shared_cast_engine_trigger() {
        let Some(unpack) = unpack_dir() else {
            eprintln!(
                "SKIP a11y_effect_body_is_the_shared_cast_engine_trigger: map unpack not found"
            );
            return;
        };
        let script = crate::unpack::load_script(&unpack).expect("script");
        for line in [
            "call Kdt(12,$41313159,J5)",
            "set J5=function U6o",
            "set U5=function o3o",
            "set tn=CreateTrigger()",
            "call TriggerExecute(tn)",
            "call SetUnitAbilityLevel(n6o,$4131354a,2)",
            "call SetPlayerAbilityAvailable(C6o,$41313159,false)",
        ] {
            assert!(script.contains(line), "script contains {line}");
        }

        let funcs = functions(&script);
        let body = |name: &str| {
            funcs[name]
                .lines
                .iter()
                .map(|(_, line)| line.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let u6o = body("U6o");
        assert!(u6o.contains("call TriggerExecute(tn)"));
        assert_eq!(funcs["U6o"].start, 29_489, "U6o header line");

        let o3o = body("o3o");
        assert_eq!(funcs["o3o"].start, 62_346, "o3o header line");
        for branch in [
            "if GX[as]==0 then",
            "elseif GX[as]==1 then",
            "elseif GX[as]==2 then",
        ] {
            assert!(o3o.contains(branch), "o3o branches on {branch}");
        }
        // The phase loop's only damage and stun: `mH` = I3o :15484-:15489 and `GH` = A3o
        // :4629-:4638, reached through the `hft` group callbacks.
        assert!(o3o.contains("call hft(t3o,875.,"));
        assert!(o3o.contains("Condition(PH)"));
        assert!(script.contains("aVo(LoadUnitHandle(KR,0,as*$1f4),Q3o,350000."));
        assert!(
            script.contains("IssueTargetOrder(D6o(LoadInteger(RR,0,as*$1f4+8)),\"firebolt\",W3o)")
        );
        assert!(script.contains("SetUnitTurnSpeed(W3o,.49)"));
    }

    #[test]
    fn handler_lifecycle_reads_the_alias_literal_and_kill_forms() {
        // `HFo` :14459 removes the cast through a local alias and its literal rawcode.
        let literal = "function H takes nothing returns nothing\n\
                        local unit u=GetTriggerUnit()\n\
                        call UnitRemoveAbility(u,$4130524e)\n\
                        endfunction\n";
        let life = handler_lifecycle(literal, 1, "A0RN");
        assert!(life.removes_cast);
        assert!(!life.kills_caster);

        // `nmo` :62060-:62061 stores GetSpellAbilityId() in an integer first.
        let variable = "function H takes nothing returns nothing\n\
                        local unit u=GetTriggerUnit()\n\
                        local integer k\n\
                        set k=GetSpellAbilityId()\n\
                        call UnitRemoveAbility(u,k)\n\
                        endfunction\n";
        assert!(handler_lifecycle(variable, 1, "A04E").removes_cast);

        // `WxF` :32677 disables the cast for the player, with the literal rawcode.
        let disable = "function H takes nothing returns nothing\n\
                       call SetPlayerAbilityAvailable(GetOwningPlayer(GetTriggerUnit()),$41313836,false)\n\
                       endfunction\n";
        assert!(handler_lifecycle(disable, 1, "A186").removes_cast);

        // `j9F` :55668-:55669 hides and kills the trigger unit.
        let kill = "function H takes nothing returns nothing\n\
                    local unit u=GetTriggerUnit()\n\
                    call KillUnit(u)\n\
                    endfunction\n";
        assert!(handler_lifecycle(kill, 1, "A0WS").kills_caster);

        // A removal aimed at another unit is not the cast removal.
        let other = "function H takes nothing returns nothing\n\
                     local unit u=GetTriggerUnit()\n\
                     call UnitRemoveAbility(v,$4130524e)\n\
                     endfunction\n";
        assert!(!handler_lifecycle(other, 1, "A0RN").removes_cast);
    }

    #[test]
    fn the_real_script_yields_the_sixty_map_handlers() {
        // `traits.handlers()` measured 60 rows on the frozen oracle. The map is local (waves/ is not
        // committed), so this assertion is skipped when it is absent, like the citation fixture.
        let Some(unpack) = unpack_dir() else {
            eprintln!("SKIP the_real_script_yields_the_sixty_map_handlers: map unpack not found");
            return;
        };
        let script = crate::unpack::load_script(&unpack).expect("script");
        let w3u = std::fs::read(unpack.join("war3map.w3u")).expect("w3u");
        let entries = read_unit_entries(&w3u).expect("w3u entries");
        let book = TraitBook::load(&script, &w3u).expect("handler table");
        assert_eq!(book.len(), 60);
        assert_eq!(
            book,
            TraitBook::from_entries(&script, &entries),
            "same rows"
        );
        assert_eq!(book.spells().next(), Some("A04E"));
        assert_eq!(book.effect_status("A04E"), "state_only");
        assert_eq!(book.effect_status("A0RN"), "rank_model");
        assert_eq!(book.effect_status("A0SF"), "rank_model");
        // The handlers that grant the seven tooltip-decoded abilities: the row exists in
        // `TRAIT_SPECS`, which is all `is_rank_modelled` asks, so each reads `rank_model`.
        for spell in ["A1AQ", "A0IR", "A12M", "A0VH", "A1B0", "A0ZE", "A0WS"] {
            assert_eq!(book.effect_status(spell), "rank_model", "{spell}");
        }
        let row = book.handler("A04E").expect("A04E");
        assert_eq!(row.handler, "nmo");
        assert_eq!(row.handler_line, 62047);
        assert_eq!(row.set, vec![("A04B".to_owned(), 2)]);
        assert_eq!(row.citations[0].line, 81906);
        // The body forms the extraction's literal regex misses, read from the script itself.
        let life = |spell: &str, line: u32| handler_lifecycle(&script, line, spell);
        assert!(life("A0RN", 14447).removes_cast, "HFo :14459");
        assert!(life("A04E", 62047).removes_cast, "nmo :62060-:62061");
        assert!(life("A11Y", 29489).removes_cast, "U6o :29506");
        assert!(life("A0WS", 55649).kills_caster, "j9F :55669");
        assert!(life("A04E", 62047).writes_nv, "nmo :62058");
        assert!(!life("A0TE", 6339).kills_caster);
    }
}
