//! Gameplay constants: the map's `war3mapMisc.txt` layered over the engine defaults.
//!
//! FOUNDATION 2026-11-15 (checkpoint 11). The unpack the port was built from never contained
//! `war3mapMisc.txt` (the scan in `waves/ordr-2331-rules/scan_text.py` enumerated `FileNNNNNNNN.xxx`
//! slots only), so every engine constant was taken from the stock tables (`ordr/episode.py:179`
//! "no war3mapMisc located in unpack"). The file IS in the truth-source archive
//! `ORDR_S2_2.331[R].w3x` (1,183 bytes, hash-table block 7). It was extracted read-only by name with
//! the same StormLib build that produced the unpack; the extractor's fidelity is pinned by
//! `war3map.w3i`, which it re-extracted byte-identical to the unpack copy (SHA256 EFB80440…D2ED).
//! The copy lives at `waves/ordr-2331-rules/unpack/war3mapMisc.txt`.
//!
//! Keys the map omits fall back to the engine defaults below, transcribed from CASC 3.0.1.24371
//! `War3.w3mod/Units/MiscGame.txt` (`_Balance_Custom_V1.w3mod` carries the same values for every
//! key read here). Both layers are engine-external evidence registered in
//! `docs/engine-external-evidence.md` (FOUNDATION checkpoint 11 block).

use std::collections::BTreeMap;
use std::path::Path;

/// File name inside the unpack directory.
pub const MISC_FILE: &str = "war3mapMisc.txt";

/// Where the constants came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiscSource {
    /// `war3mapMisc.txt` was read from the unpack.
    Map,
    /// The unpack has no `war3mapMisc.txt`; every value is the engine default.
    EngineDefaultsOnly,
}

/// Object-editor attack types (`ua1t`) plus the trigger-only spell type.
///
/// JASS numbering (common.j): `ATTACK_TYPE_NORMAL` 0 is the *spell* type, `ATTACK_TYPE_MELEE` 1 is
/// the object editor's "normal", then PIERCE 2, SIEGE 3, MAGIC 4, CHAOS 5, HERO 6. jassdoc common.j:
/// "Spell-damage is `ATTACK_TYPE_NORMAL`."
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackKind {
    Normal,
    Pierce,
    Siege,
    Magic,
    Chaos,
    Spells,
    Hero,
}

impl AttackKind {
    /// `ua1t` text as stored in `war3map.w3u` / `UnitWeapons.slk` `atkType1`.
    pub fn from_ua1t(text: &str) -> Option<Self> {
        Some(match text {
            "normal" => Self::Normal,
            "pierce" => Self::Pierce,
            "siege" => Self::Siege,
            "magic" => Self::Magic,
            "chaos" => Self::Chaos,
            "spells" => Self::Spells,
            "hero" => Self::Hero,
            _ => return None,
        })
    }

    /// Trigger attack type constant name (`ATTACK_TYPE_*`).
    pub fn from_jass(name: &str) -> Option<Self> {
        Some(match name {
            "ATTACK_TYPE_NORMAL" => Self::Spells,
            "ATTACK_TYPE_MELEE" => Self::Normal,
            "ATTACK_TYPE_PIERCE" => Self::Pierce,
            "ATTACK_TYPE_SIEGE" => Self::Siege,
            "ATTACK_TYPE_MAGIC" => Self::Magic,
            "ATTACK_TYPE_CHAOS" => Self::Chaos,
            "ATTACK_TYPE_HERO" => Self::Hero,
            _ => return None,
        })
    }

    fn key(self) -> &'static str {
        match self {
            Self::Normal => "DamageBonusNormal",
            Self::Pierce => "DamageBonusPierce",
            Self::Siege => "DamageBonusSiege",
            Self::Magic => "DamageBonusMagic",
            Self::Chaos => "DamageBonusChaos",
            Self::Spells => "DamageBonusSpells",
            Self::Hero => "DamageBonusHero",
        }
    }

    fn default_row(self) -> [f64; 8] {
        // CASC 3.0.1.24371 War3.w3mod/Units/MiscGame.txt.
        match self {
            Self::Normal => [1.00, 1.50, 1.00, 0.70, 1.00, 1.00, 0.05, 1.00],
            Self::Pierce => [2.00, 0.75, 0.9, 0.35, 1.00, 0.50, 0.05, 1.50],
            Self::Siege => [1.00, 0.50, 1.00, 1.50, 1.00, 0.50, 0.05, 1.50],
            Self::Magic => [1.25, 0.75, 2.00, 0.35, 1.00, 0.50, 0.05, 1.00],
            Self::Chaos => [1.00; 8],
            Self::Spells => [1.00, 1.00, 1.00, 1.00, 1.00, 0.70, 0.05, 1.00],
            Self::Hero => [1.00, 1.00, 1.00, 0.50, 1.00, 1.00, 0.05, 1.00],
        }
    }
}

/// Defence types (`udty`), in the column order of every `DamageBonus*` row. common.j:
/// `DEFENSE_TYPE_LIGHT` 0, MEDIUM 1, LARGE 2, FORTIFIED 3, NORMAL 4, HERO 5, DIVINE 6, NONE 7; the
/// object editor spells LIGHT as `small` and FORTIFIED as `fort`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefenseKind {
    Small,
    Medium,
    Large,
    Fort,
    Normal,
    Hero,
    Divine,
    None,
}

impl DefenseKind {
    pub fn from_udty(text: &str) -> Option<Self> {
        Some(match text {
            "small" => Self::Small,
            "medium" => Self::Medium,
            "large" => Self::Large,
            "fort" => Self::Fort,
            "normal" => Self::Normal,
            "hero" => Self::Hero,
            "divine" => Self::Divine,
            "none" => Self::None,
            _ => return None,
        })
    }

    fn column(self) -> usize {
        self as usize
    }
}

/// Parsed `[Misc]` key/value pairs plus their provenance.
#[derive(Debug, Clone)]
pub struct GameplayConstants {
    pub source: MiscSource,
    values: BTreeMap<String, String>,
}

impl GameplayConstants {
    /// Engine defaults only (no map file).
    pub fn engine_defaults() -> Self {
        Self {
            source: MiscSource::EngineDefaultsOnly,
            values: BTreeMap::new(),
        }
    }

    /// Parse a `war3mapMisc.txt` body. Only the `[Misc]` section carries gameplay constants.
    pub fn parse(text: &str) -> Self {
        let mut values = BTreeMap::new();
        let mut in_misc = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_misc = line.eq_ignore_ascii_case("[Misc]");
                continue;
            }
            if !in_misc {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                values.insert(key.trim().to_owned(), value.trim().to_owned());
            }
        }
        Self {
            source: MiscSource::Map,
            values,
        }
    }

    /// Read `war3mapMisc.txt` from an unpack directory, or fall back to engine defaults.
    pub fn load(unpack: &Path) -> Self {
        match std::fs::read(unpack.join(MISC_FILE)) {
            Ok(bytes) => Self::parse(&String::from_utf8_lossy(&bytes)),
            Err(_) => Self::engine_defaults(),
        }
    }

    /// The raw map value for `key`, when the map sets it.
    pub fn map_value(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    fn real(&self, key: &str, default: f64) -> f64 {
        self.map_value(key)
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(default)
    }

    fn list(&self, key: &str) -> Option<Vec<f64>> {
        let value = self.map_value(key)?;
        value
            .split(',')
            .map(|part| part.trim().parse::<f64>().ok())
            .collect()
    }

    /// `DefenseArmor`: the armour damage-reduction multiplier (engine default 0.06).
    pub fn defense_armor(&self) -> f64 {
        self.real("DefenseArmor", 0.06)
    }

    /// `StrAttackBonus`: attack damage per point of the hero's PRIMARY attribute (default 1.0).
    pub fn primary_attack_bonus(&self) -> f64 {
        self.real("StrAttackBonus", 1.0)
    }

    /// `AgiAttackSpeedBonus`: attack-speed fraction per point of AGI (default 0.02).
    pub fn agi_attack_speed_bonus(&self) -> f64 {
        self.real("AgiAttackSpeedBonus", 0.02)
    }

    /// `StrHitPointBonus`: maximum life per point of STR (FOUNDATION checkpoint 18; engine default
    /// 25 - this map sets 0). Warsmash `CAbilityHero.recalculateAllStats`:
    /// `newMaximumLife = Math.round(oldMaximumLife + StrHitPointBonus * currentStrength)`.
    pub fn str_hit_point_bonus(&self) -> f64 {
        self.real("StrHitPointBonus", 25.0)
    }

    /// `StrRegenBonus`: life regeneration per second per point of STR (engine default 0.05; this
    /// map sets 0). Warsmash: `setLifeRegenStrengthBonus(currentStrength * StrRegenBonus)`.
    pub fn str_regen_bonus(&self) -> f64 {
        self.real("StrRegenBonus", 0.05)
    }

    /// `IntManaBonus`: maximum mana per point of INT (engine default 15; this map sets 0).
    pub fn int_mana_bonus(&self) -> f64 {
        self.real("IntManaBonus", 15.0)
    }

    /// `IntRegenBonus`: mana regeneration per second per point of INT (engine default 0.05; this
    /// map sets 0.08). Warsmash: `setManaRegenIntelligenceBonus(currentIntelligence *
    /// IntRegenBonus)`, added to the type's `umpr` in `CUnit` (:1063/:1086).
    pub fn int_regen_bonus(&self) -> f64 {
        self.real("IntRegenBonus", 0.05)
    }

    /// `MaxHeroLevel` (default 10).
    pub fn max_hero_level(&self) -> u32 {
        self.real("MaxHeroLevel", 10.0) as u32
    }

    /// `HeroExpRange` (default 1200): kill XP reaches heroes within this range only.
    pub fn hero_exp_range(&self) -> f64 {
        self.real("HeroExpRange", 1200.0)
    }

    /// `MinUnitSpeed` (engine default 150.0; this map sets 89.0).
    pub fn min_unit_speed(&self) -> f64 {
        self.real("MinUnitSpeed", 150.0)
    }

    /// `MaxUnitSpeed` (engine default 400.0; this map sets 490.0).
    pub fn max_unit_speed(&self) -> f64 {
        self.real("MaxUnitSpeed", 400.0)
    }

    /// Cumulative XP needed to REACH `level` (level 1 is 0). The table entries are the thresholds
    /// for levels 2, 3, ...; past the table the engine extends with
    /// `need(L) = A * need(L-1) + B * L + C` (Liquipedia Experience: "(Previous level's xp needed) +
    /// (100*Level)" for the defaults A=1, B=100, C=0, table [200]).
    pub fn need_hero_xp(&self, level: u32) -> f64 {
        if level <= 1 {
            return 0.0;
        }
        let table = self.list("NeedHeroXP").unwrap_or_else(|| vec![200.0]);
        let a = self.real("NeedHeroXPFormulaA", 1.0);
        let b = self.real("NeedHeroXPFormulaB", 100.0);
        let c = self.real("NeedHeroXPFormulaC", 0.0);
        let mut need = 0.0;
        for target in 2..=level {
            let index = (target - 2) as usize;
            need = match table.get(index) {
                Some(value) => *value,
                None => a * need + b * f64::from(target) + c,
            };
        }
        need
    }

    /// `DamageBonus<attack>[defence]`.
    pub fn damage_bonus(&self, attack: AttackKind, defense: DefenseKind) -> f64 {
        let row = self
            .list(attack.key())
            .filter(|row| row.len() == 8)
            .map(|row| [row[0], row[1], row[2], row[3], row[4], row[5], row[6], row[7]])
            .unwrap_or_else(|| attack.default_row());
        row[defense.column()]
    }

    /// FOUNDATION checkpoint 47: `EtherealDamageBonus` - the table an **ethereal** body's incoming
    /// damage is scaled by, as `(magic, spells)`.
    ///
    /// The row is the one Warsmash's `CGameplayConstants` reads: a comma list whose index 3 is the
    /// MAGIC entry and index 5 the SPELLS entry (the `MiscGame.txt` comment spells the columns out
    /// as `NORMAL, PIERCE, SIEGE, MAGIC, CHAOS, SPELLS, HERO`; Hive thread 149065 quotes the TFT
    /// file with the same note). The map's own `war3mapMisc.txt` writes the seven `DamageBonus*`
    /// rows but **not** this one, so the engine's stock row applies:
    /// `0.00,0.00,0.00,1.66,0.00,1.66,0.00` - 1.66 for magic and for spells, which is the "+66%"
    /// Banish's tooltip states (Hive 149065 and 186583 both quote the stock line). A map that does
    /// write the key is read verbatim, and a row too short to name both columns falls back to the
    /// stock number rather than guessing.
    pub fn ethereal_bonus(&self) -> (f64, f64) {
        const STOCK: (f64, f64) = (1.66, 1.66);
        let Some(row) = self.list("EtherealDamageBonus") else { return STOCK };
        (
            row.get(3).copied().unwrap_or(STOCK.0),
            row.get(5).copied().unwrap_or(STOCK.1),
        )
    }

    /// `EtherealDamageBonusAlly`: whether the table's bonus also applies to an **allied** body's
    /// damage (stock 0 = no). Warsmash `CUnitDefaultEtherealDamageModListener` reads it that way
    /// (`!allied || (allied && isEtherealDamageBonusAlly())`).
    pub fn ethereal_bonus_ally(&self) -> bool {
        self.real("EtherealDamageBonusAlly", 0.0) != 0.0
    }
}

/// The engine's stock `DefenseArmor` constant (0.06), the value a `war3mapMisc.txt` that leaves
/// the key alone gets ([`GameplayConstants::engine_defaults`]).
///
/// The map sets 0.02, so a policy run must reduce with the map's number
/// ([`GameplayConstants::defense_armor`]); `compat` keeps this one because the frozen golden was
/// recorded with it (FOUNDATION 2026-11-17: the direct lane hit already used the map's constant,
/// the proc/riders and the hidden raid did not).
pub const STOCK_DEFENSE_ARMOR: f64 = 0.06;

/// Armour multiplier with the gameplay constant `k` (`DefenseArmor`).
///
/// Positive armour: `1 - (armor*k)/(1+armor*k)`; negative armour: `2 - (1-k)^(-armor)`. With the
/// stock `k = 0.06` this is exactly [`crate::episode::armor_multiplier`] (Liquipedia Armor:
/// "Reduction = armor * 0.06 / (1 + 0.06 * armor)", "Amplification = 2 - 0.94^armor").
pub fn armor_multiplier_with(armor: f64, k: f64) -> f64 {
    if armor >= 0.0 {
        1.0 - (k * armor) / (1.0 + k * armor)
    } else {
        // WC3 caps negative armor amplification at -20 (2 - (1-k)^20 = 1.3324 at k = 0.02).
        2.0 - (1.0 - k).powf((-armor).min(20.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_constants_reproduce_the_legacy_armour_curve() {
        for armor in [-20.0, -6.0, -1.0, 0.0, 1.0, 5.0, 30.0] {
            let legacy = crate::episode::armor_multiplier(armor);
            assert!((armor_multiplier_with(armor, 0.06) - legacy).abs() < 1e-12);
        }
    }

    #[test]
    fn stock_xp_thresholds_match_the_documented_progression() {
        let stock = GameplayConstants::engine_defaults();
        let expected = [0.0, 200.0, 500.0, 900.0, 1400.0, 2000.0, 2700.0, 3500.0, 4400.0, 5400.0];
        for (index, want) in expected.iter().enumerate() {
            assert_eq!(stock.need_hero_xp(index as u32 + 1), *want);
        }
    }

    #[test]
    fn the_misc_section_alone_is_read() {
        let parsed = GameplayConstants::parse("[Other]\nDefenseArmor=9\n[Misc]\nDefenseArmor=0.02\n");
        assert_eq!(parsed.defense_armor(), 0.02);
        assert_eq!(parsed.source, MiscSource::Map);
        assert_eq!(GameplayConstants::engine_defaults().defense_armor(), 0.06);
    }
}