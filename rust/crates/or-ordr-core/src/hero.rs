//! Hero attributes and experience (FOUNDATION checkpoint 11).
//!
//! Engine rules, each from a registered engine-external source (`docs/engine-external-evidence.md`,
//! FOUNDATION checkpoint 11 block):
//!
//! * A unit type is a hero exactly when its rawcode starts with an upper-case letter (Hive Workshop:
//!   "WC3 uses the First letter to determine hero or non hero."). The map's 58 `H0xx` rows with
//!   `upro` are heroes even when their `w3u` parent is the non-hero `hrif`.
//! * Starting attributes / per-level gains / primary attribute come from `war3map.w3u`
//!   (`ustr`/`uagi`/`uint`, `ustp`/`uagp`/`uinp`, `upra`), else the parent's `UnitBalance.slk` row
//!   ([`crate::unit::BASE_HERO_ROWS`]; non-hero parents carry `-` = 0 and no primary).
//! * Attribute at level `L` = start + trunc((L-1) * gain) + permanent script changes.
//! * Attack damage gains `trunc(primary * StrAttackBonus)`; attack speed gains `AGI *
//!   AgiAttackSpeedBonus` (both `war3mapMisc.txt`: 800 and 0.01 on this map).
//! * XP thresholds are cumulative ([`crate::misc::GameplayConstants::need_hero_xp`]); the level is
//!   capped at `MaxHeroLevel` (24 on this map).
//! * `AddHeroXP` adds the given amount ("Adds the input value of experience to the hero unit
//!   specified." - jassdoc). The XP handicap scales kill XP only (World Editor action "Make Player
//!   Heroes gain X% experience from future kills"); the map sets it to 0 (`:57216`) and also sets
//!   `HeroExpRange=0`, so engine kill XP is zero and every XP point comes from script calls.

use crate::misc::GameplayConstants;

/// `upra`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primary {
    Str,
    Agi,
    Int,
}

impl Primary {
    pub fn from_upra(text: &str) -> Option<Self> {
        match text {
            "STR" => Some(Self::Str),
            "AGI" => Some(Self::Agi),
            "INT" => Some(Self::Int),
            _ => None,
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Str => 0,
            Self::Agi => 1,
            Self::Int => 2,
        }
    }
}

/// `IsHeroUnitId`: upper-case first character.
pub fn is_hero_id(raw: &str) -> bool {
    raw.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}

/// One hero's attribute and experience state.
#[derive(Debug, Clone, PartialEq)]
pub struct HeroStats {
    pub level: u32,
    pub xp: f64,
    /// Starting STR/AGI/INT.
    pub start: [f64; 3],
    /// Per-level STR/AGI/INT gains.
    pub gain: [f64; 3],
    pub primary: Option<Primary>,
    /// Permanent script changes (`ModifyHeroStat` ADD/SET land here).
    pub permanent: [i64; 3],
}

impl HeroStats {
    /// A level-1 hero with the given starting attributes.
    pub fn new(start: [f64; 3], gain: [f64; 3], primary: Option<Primary>) -> Self {
        Self {
            level: 1,
            xp: 0.0,
            start,
            gain,
            primary,
            permanent: [0; 3],
        }
    }

    /// Attribute value before permanent script changes.
    fn natural(&self, index: usize) -> i64 {
        (self.start[index] as i64) + ((f64::from(self.level - 1) * self.gain[index]) as i64)
    }

    /// Current STR (0), AGI (1) or INT (2).
    pub fn attribute(&self, index: usize) -> i64 {
        self.natural(index) + self.permanent[index]
    }

    /// `ModifyHeroStat(..., bj_MODIFYMETHOD_ADD, value)` on attribute `index`.
    pub fn add_attribute(&mut self, index: usize, value: i64) {
        self.permanent[index] += value;
    }

    /// `ModifyHeroStat(..., bj_MODIFYMETHOD_SET, value)` on attribute `index`.
    pub fn set_attribute(&mut self, index: usize, value: i64) {
        self.permanent[index] = value - self.natural(index);
    }

    /// Bonus attack damage from the primary attribute.
    pub fn primary_damage(&self, misc: &GameplayConstants) -> f64 {
        match self.primary {
            Some(primary) => {
                ((self.attribute(primary.index()) as f64) * misc.primary_attack_bonus()).trunc()
            }
            None => 0.0,
        }
    }

    /// Attack-speed fraction from AGI.
    pub fn attack_speed_bonus(&self, misc: &GameplayConstants) -> f64 {
        (self.attribute(1) as f64) * misc.agi_attack_speed_bonus()
    }

    /// FOUNDATION checkpoint 58: the hero model's maximum life for a type whose own pool is
    /// `type_life` - `Math.round(oldMaximumLife + StrHitPointBonus * currentStrength)`
    /// (Warsmash `CAbilityHero.recalculateAllStats`, registered as
    /// `engine-external:warsmash-hero-attributes`). This map sets `StrHitPointBonus=0`
    /// (`war3mapMisc.txt`), so a hero's pool is the type's own; the term is applied rather than
    /// assumed away, so a map that sets the constant is priced instead of refused.
    pub fn max_life(&self, type_life: f64, misc: &GameplayConstants) -> f64 {
        let bonus = misc.str_hit_point_bonus();
        if bonus == 0.0 {
            return type_life;
        }
        (type_life + bonus * self.attribute(0) as f64).round()
    }

    /// The hero model's life regeneration per second for a type whose own rate is `type_regen` -
    /// `StrRegenBonus * currentStrength` added to it (the same `recalculateAllStats` row; the map
    /// sets `StrRegenBonus=0`).
    pub fn life_regen(&self, type_regen: f64, misc: &GameplayConstants) -> f64 {
        type_regen + misc.str_regen_bonus() * self.attribute(0) as f64
    }

    /// `AddHeroXP`: returns every level crossed, in order.
    pub fn add_xp(&mut self, amount: f64, misc: &GameplayConstants) -> Vec<u32> {
        self.xp += amount;
        let mut gained = Vec::new();
        let cap = misc.max_hero_level().max(1);
        while self.level < cap && self.xp >= misc.need_hero_xp(self.level + 1) {
            self.level += 1;
            gained.push(self.level);
        }
        gained
    }

    /// `SetHeroXP`: the engine only raises XP (Warsmash `CAbilityHero.setXp`: "setXp cannot be used
    /// to decrease the hero's xp or level", registered in `docs/engine-external-evidence.md`,
    /// Foundation checkpoint 14-C), so a lower value is a no-op here too.
    pub fn raise_xp(&mut self, value: f64, misc: &GameplayConstants) -> Vec<u32> {
        if value > self.xp {
            self.add_xp(value - self.xp, misc)
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map_misc() -> GameplayConstants {
        GameplayConstants::parse(
            "[Misc]\nStrAttackBonus=800\nAgiAttackSpeedBonus=0.01\nStrHitPointBonus=0\nStrRegenBonus=0\nMaxHeroLevel=24\nNeedHeroXP=33,75,116,152\nNeedHeroXPFormulaA=1.03\nNeedHeroXPFormulaB=15\n",
        )
    }

    #[test]
    fn the_rawcode_case_decides_hero() {
        assert!(is_hero_id("H0CO"));
        assert!(!is_hero_id("h0CO"));
        assert!(!is_hero_id(""));
    }

    #[test]
    fn attributes_grow_by_truncated_gain() {
        let mut hero = HeroStats::new([0.0, 0.0, 0.0], [0.21, 0.85, 0.21], Some(Primary::Agi));
        let misc = map_misc();
        assert_eq!(hero.primary_damage(&misc), 0.0);
        hero.add_xp(1.0e9, &misc);
        assert_eq!(hero.level, 24);
        assert_eq!(hero.attribute(1), (23.0f64 * 0.85) as i64);
        assert_eq!(hero.primary_damage(&misc), 19.0 * 800.0);
        assert!((hero.attack_speed_bonus(&misc) - 0.19).abs() < 1e-12);
        hero.add_attribute(1, 10);
        assert_eq!(hero.attribute(1), 29);
        hero.set_attribute(0, 7);
        assert_eq!(hero.attribute(0), 7);
    }

    #[test]
    fn the_pool_adds_the_str_terms_and_this_map_keeps_the_type_row() {
        // The map's own constants: both STR terms are 0, so a hero's pool and rate are the type's.
        let map = map_misc();
        assert_eq!(map.str_hit_point_bonus(), 0.0);
        assert_eq!(map.str_regen_bonus(), 0.0);
        let hero = HeroStats::new([10.0, 20.0, 30.0], [0.0; 3], Some(Primary::Str));
        assert_eq!(hero.max_life(150.0, &map), 150.0);
        assert_eq!(hero.life_regen(0.25, &map), 0.25);
        // The stock engine constants (25 life a STR, 0.05 regen a STR), which a map that leaves
        // the keys alone gets.
        let stock = GameplayConstants::engine_defaults();
        assert_eq!(hero.max_life(150.0, &stock), 400.0);
        assert!((hero.life_regen(0.25, &stock) - 0.75).abs() < 1e-12);
        // `recalculateAllStats` rounds the maximum: 150.5 + 25 * 10 = 400.5 -> 401.
        assert_eq!(hero.max_life(150.5, &stock), 401.0);
    }

    #[test]
    fn levels_follow_the_map_thresholds() {
        let misc = map_misc();
        let mut hero = HeroStats::new([1.0; 3], [0.0; 3], None);
        assert_eq!(hero.add_xp(32.0, &misc), Vec::<u32>::new());
        assert_eq!(hero.add_xp(1.0, &misc), vec![2]);
        assert_eq!(hero.add_xp(152.0 - 33.0, &misc), vec![3, 4, 5]);
        let need6 = 1.03 * 152.0 + 15.0 * 6.0;
        assert!((misc.need_hero_xp(6) - need6).abs() < 1e-9);
        assert!(hero.raise_xp(10.0, &misc).is_empty(), "raise-only");
    }
}