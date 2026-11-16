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

/// Map difficulty, in ladder order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum Difficulty {
    #[default]
    Easy = 1,
    Normal = 2,
    Hard = 3,
    Hell = 4,
    God = 5,
    Nightmare = 6,
}

impl Difficulty {
    pub const ALL: [Difficulty; 6] = [
        Difficulty::Easy,
        Difficulty::Normal,
        Difficulty::Hard,
        Difficulty::Hell,
        Difficulty::God,
        Difficulty::Nightmare,
    ];

    pub const fn korean_name(self) -> &'static str {
        match self {
            Self::Easy => "쉬움",
            Self::Normal => "보통",
            Self::Hard => "어려움",
            Self::Hell => "지옥",
            Self::God => "신",
            Self::Nightmare => "악몽",
        }
    }

    /// `rules.unit_count_limit`: EASY/NORMAL 100, HARD 80, HELL/GOD/NIGHTMARE 70; GOD/NIGHTMARE
    /// drop to 55/50 once round 41 is reached.
    pub fn line_limit(self, round: u32) -> u32 {
        match self {
            Self::Easy | Self::Normal => 100,
            Self::Hard => 80,
            Self::Hell => 70,
            Self::God => {
                if round >= 41 {
                    55
                } else {
                    70
                }
            }
            Self::Nightmare => {
                if round >= 41 {
                    50
                } else {
                    70
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("unknown difficulty {0:?}; expected easy, normal, hard, hell, god or nightmare")]
pub struct DifficultyError(pub String);

impl FromStr for Difficulty {
    type Err = DifficultyError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "easy" => Ok(Self::Easy),
            "normal" => Ok(Self::Normal),
            "hard" => Ok(Self::Hard),
            "hell" => Ok(Self::Hell),
            "god" => Ok(Self::God),
            "nightmare" => Ok(Self::Nightmare),
            _ => Err(DifficultyError(value.to_owned())),
        }
    }
}

/// `rules.round_seconds`: 60 s on boss rounds (1..=50 divisible by 10); otherwise 35 s for rounds
/// 1-49 and 32 s for rounds 51+ (round 50 is itself a boss round).
///
/// Map evidence: `integer Gv=35` (:639) is the non-boss round timer `I0o` uses
/// (`TimerStart(Mk,Gv,false,vH)`, :15423); `M0o` lowers it once, at the round-50 transition, and
/// only on Lp>=3 (`set Gv=32`, :19881, gated on `gp` :19851). Easy and normal never play a round
/// past 50 (they clear on entering 41/51), so the 32 s branch is reached only by hard and up.
/// Round 50 itself is a boss round and keeps the 60 s timer (:15418).
///
/// DELIBERATE DIVERGENCE from the Python oracle: `ordr/rules.py:round_seconds` returns 32 s for
/// every non-boss round, so the oracle under-counts rounds 1-49 by 3 s each. Rust follows the map.
/// Layer-3 parity moves as a result (recorded in `rust/notes/defeat_conditions.md`); the golden
/// fixture deliberately keeps the oracle's values.
pub fn round_seconds(round: u32) -> u32 {
    if round > 0 && round <= 50 && round.is_multiple_of(10) {
        60
    } else if round > 0 && round < 50 {
        35
    } else {
        32
    }
}

/// The Python oracle's round clock: 60 s on boss rounds, 32 s otherwise (`ordr/rules.py`). Kept for
/// `EpisodeConfig::oracle_compat` only; the map rule is [`round_seconds`].
pub fn oracle_round_seconds(round: u32) -> u32 {
    if round > 0 && round <= 50 && round.is_multiple_of(10) {
        60
    } else {
        32
    }
}

/// The round-35 story deadline thresholds (`o0o` `ffo==35`: :62255 `rv<=9`, :62267 `rv<=11`,
/// :62279 `rv<=12`, :62291 `rv<=13`). Easy and normal have no branch (`None`).
pub fn story_deadline(difficulty: Difficulty) -> Option<i64> {
    match difficulty {
        Difficulty::Easy | Difficulty::Normal => None,
        Difficulty::Hard => Some(9),
        Difficulty::Hell => Some(11),
        Difficulty::God => Some(12),
        Difficulty::Nightmare => Some(13),
    }
}

// ---------------------------------------------------------------------------
// CPython random.Random
// ---------------------------------------------------------------------------

const MT_N: usize = 624;
const MT_M: usize = 397;
const MATRIX_A: u32 = 0x9908_b0df;
const UPPER_MASK: u32 = 0x8000_0000;
const LOWER_MASK: u32 = 0x7fff_ffff;

/// CPython's `random.Random` (MT19937, int seeding, `getrandbits`-based `randint`).
///
/// This is not the map's RNG; it is the oracle's Python stream, and every compat action draw
/// (`wisp_pick`, `gamble_pick`, `supply_pick`, `roll_h0ax`, high/cheap shops, kill gold, dice)
/// consumes it in the same order as `ordr/env.py` + `ordr/episode.py`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PyRandom {
    mt: Vec<u32>,
    mti: usize,
}

impl PyRandom {
    /// `random.Random(seed)` for a non-negative integer seed (`random_seed` -> `init_by_array`).
    pub fn new(seed: u64) -> Self {
        let mut key = Vec::new();
        let mut n = seed;
        while n != 0 {
            key.push((n & 0xffff_ffff) as u32);
            n >>= 32;
        }
        if key.is_empty() {
            key.push(0);
        }
        let mut rng = Self {
            mt: vec![0; MT_N],
            mti: MT_N,
        };
        rng.init_genrand(19_650_218);
        rng.init_by_array(&key);
        rng
    }

    fn init_genrand(&mut self, seed: u32) {
        self.mt[0] = seed;
        for index in 1..MT_N {
            let prev = self.mt[index - 1];
            self.mt[index] = 1_812_433_253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(index as u32);
        }
        self.mti = MT_N;
    }

    fn init_by_array(&mut self, key: &[u32]) {
        let mut i = 1usize;
        let mut j = 0usize;
        let mut k = MT_N.max(key.len());
        while k > 0 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_664_525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= MT_N {
                self.mt[0] = self.mt[MT_N - 1];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
            k -= 1;
        }
        let mut k = MT_N - 1;
        while k > 0 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_566_083_941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= MT_N {
                self.mt[0] = self.mt[MT_N - 1];
                i = 1;
            }
            k -= 1;
        }
        self.mt[0] = 0x8000_0000;
        self.mti = MT_N;
    }

    /// One tempered MT19937 output word.
    pub fn genrand_uint32(&mut self) -> u32 {
        if self.mti >= MT_N {
            for kk in 0..(MT_N - MT_M) {
                let y = (self.mt[kk] & UPPER_MASK) | (self.mt[kk + 1] & LOWER_MASK);
                self.mt[kk] = self.mt[kk + MT_M] ^ (y >> 1) ^ if y & 1 != 0 { MATRIX_A } else { 0 };
            }
            for kk in (MT_N - MT_M)..(MT_N - 1) {
                let y = (self.mt[kk] & UPPER_MASK) | (self.mt[kk + 1] & LOWER_MASK);
                self.mt[kk] =
                    self.mt[kk + MT_M - MT_N] ^ (y >> 1) ^ if y & 1 != 0 { MATRIX_A } else { 0 };
            }
            let y = (self.mt[MT_N - 1] & UPPER_MASK) | (self.mt[0] & LOWER_MASK);
            self.mt[MT_N - 1] =
                self.mt[MT_M - 1] ^ (y >> 1) ^ if y & 1 != 0 { MATRIX_A } else { 0 };
            self.mti = 0;
        }
        let mut y = self.mt[self.mti];
        self.mti += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    /// `getrandbits(k)` for `k <= 32` (the only width `randrange`/`choice` need here).
    pub fn getrandbits(&mut self, k: u32) -> u64 {
        debug_assert!(k <= 32);
        u64::from(self.genrand_uint32() >> (32 - k))
    }

    /// `_randbelow(n)`: rejection sampling on `getrandbits(n.bit_length())`.
    pub fn randbelow(&mut self, n: u64) -> u64 {
        debug_assert!(n > 0);
        let k = 64 - n.leading_zeros();
        loop {
            let r = self.getrandbits(k);
            if r < n {
                return r;
            }
        }
    }

    /// `randint(a, b)` = `a + _randbelow(b - a + 1)` (inclusive).
    pub fn randint(&mut self, low: i64, high: i64) -> i64 {
        let width = (high - low + 1) as u64;
        low + self.randbelow(width) as i64
    }

    /// `random()`: `(a*2^26 + b) / 2^53`.
    pub fn random(&mut self) -> f64 {
        let a = u64::from(self.genrand_uint32() >> 5);
        let b = u64::from(self.genrand_uint32() >> 6);
        (a as f64 * 67_108_864.0 + b as f64) / 9_007_199_254_740_992.0
    }

    /// `random.choice(seq)`.
    pub fn choice<T: Clone>(&mut self, items: &[T]) -> T {
        items[self.randbelow(items.len() as u64) as usize].clone()
    }
}

// ---------------------------------------------------------------------------
// Map data
// ---------------------------------------------------------------------------

/// One `w3a` value: the extractor only needs ints/reals and the `atar` string.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AbilValue {
    Int(i32),
    Real(f32),
    Str(String),
}

impl AbilValue {
    fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(value) => Some(f64::from(*value)),
            Self::Real(value) => Some(f64::from(*value)),
            Self::Str(value) => value.parse::<f64>().ok(),
        }
    }

    fn as_str(&self) -> String {
        match self {
            Self::Int(value) => value.to_string(),
            Self::Real(value) => format!("{}", f64::from(*value)),
            Self::Str(value) => value.clone(),
        }
    }
}

/// `data_skills.Hit`: one w3a Bash/Crit roll on every attack.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DataHit {
    pub chance: f64,
    pub mult: f64,
    pub bonus: f64,
}

/// `data_skills.Aura`: a negative-armor enemy aura. The ability id is the oracle's dict key
/// (`self.auras[au.ability]`), so it must travel with the row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataAura {
    pub ability: String,
    pub armor: f64,
    pub radius: f64,
    /// `Had1` per ability level, index 0 = level 1. `A0QJ` stacks 0/-5/.../-50 over eleven levels
    /// (`:85020`, `:53652` `IncUnitAbilityLevel`), so the level-1 value alone would read `0.0`.
    #[serde(default)]
    pub armor_levels: Vec<f64>,
    #[serde(default)]
    pub radius_levels: Vec<f64>,
}

/// The non-armour deltas an `AOae` / `ACac` aura row carries.
///
/// The map has two aura families beside `AHad`:
///
/// * `AOae` (Endurance Aura). `Oae2` is the attack-speed bonus and `Oae1` the movement-speed
///   bonus; public field metadata names them (`setAttackSpeedIncrease` for `Oae2`,
///   `setMovementSpeedIncrease` for `Oae1`):
///   <https://wurstlang.org/stdlib/ref/objediting/AbilityObjEditing/AbilityDefinitionCairneEnduranceAura.html>
///   Every single-field `AOae` row in `war3map.w3a` agrees: the `Oae1` rows are negative and their
///   `aub1` tooltips say 이동속도 감소, the `Oae2` rows are positive and their tooltips say 공격속도
///   증가. A0KS is therefore an enemy movement slow (`Oae1` -0.3 at 1850), not an attack-speed row;
///   A0KT is the attack-speed buff (`Oae2` +0.3 at 99999).
/// * `ACac` (Command Aura). `Cac1` is the attack-damage bonus the aura's allies receive; the A0KR
///   tooltip (아군의 공격력이 30% 증가) and the rest of the `ACac` family both read that way. The
///   lane unit is what those allies attack, so the port consumes the bonus as a damage-taken
///   multiplier on the target, the same number on the HP bar.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct DataAuraExtent {
    /// `Oae1`: movement-speed delta (A0KS is -0.3, an enemy slow).
    pub movement_speed: f64,
    /// `Oae2`: attack-speed delta (A0KT is +0.3).
    pub attack_speed: f64,
    /// `Cac1`: damage delta (A0KR is +0.3).
    pub damage_taken: f64,
}

/// The composed `ordr.skills.skills()` table entry.
///
/// The table is map data extracted by the oracle's call-graph walker. It is embedded rather than
/// re-implemented because the extractor is a regex walk whose value is the pinned numbers, not a
/// runtime algorithm; a test compares every row against the golden-adjacent fixture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProcRow {
    pub chance: f64,
    pub damage: f64,
    pub radius: f64,
    pub spell: bool,
    pub secondary: f64,
    pub lo: f64,
    pub hi: f64,
    pub flat: f64,
    pub roll_once: bool,
    pub damage_type: Option<&'static str>,
    pub secondary_type: Option<&'static str>,
    /// Fraction of the target's CURRENT health paid as extra UNIVERSAL damage when the target is a
    /// boss-tier unit. `h0CK`'s `Vqt` `:31653` does exactly this (`GetUnitState(wqt,UNIT_STATE_LIFE)
    /// *.01*2.5`), and the wiki entry (unit-151) spells it out as `보스, 광폭화 유닛에게는 현재체력
    /// 2.5% 추가 고정 데미지`. Zero everywhere else.
    pub boss_pct: f64,
}

// w3a-prose A0D0 aub1@1 contains "10%"
// w3a-prose A0D0 aub1@1 contains "650"
// w3a-prose A0D0 aub1@1 contains "40만"
// `H090`'s 0.10 / 650 / 400000 are the tooltip's `10%`, `650`, `40만` in w3a `A0D0 aub1@1`;
// those numbers are prose, not object fields. The other five rows need their own tooltip lines.
const SKILL_ROWS: &[(&str, ProcRow)] = &[
    (
        "H090",
        ProcRow {
            chance: 0.1,
            damage: 400000.0,
            radius: 650.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: None,
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "H096",
        ProcRow {
            chance: 0.125,
            damage: 175000.0,
            radius: 485.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: None,
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "H097",
        ProcRow {
            chance: 0.07,
            damage: 2250000.0,
            radius: 700.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "H09D",
        ProcRow {
            chance: 0.15,
            damage: 400000.0,
            radius: 525.0,
            spell: false,
            secondary: 500000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_NORMAL"),
            secondary_type: Some("DAMAGE_TYPE_NORMAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "H09H",
        ProcRow {
            chance: 0.15,
            damage: 550000.0,
            radius: 475.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: None,
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "H0B1",
        ProcRow {
            chance: 0.07,
            damage: 2250000.0,
            radius: 700.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "H0B4",
        ProcRow {
            chance: 0.1,
            damage: 300000.0,
            radius: 350.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: None,
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "H0BL",
        ProcRow {
            chance: 0.05,
            damage: 550000.0,
            radius: 600.0,
            spell: false,
            secondary: 687500.0,
            lo: 1.0,
            hi: 1.5,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_NORMAL"),
            secondary_type: Some("DAMAGE_TYPE_NORMAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "H0BO",
        ProcRow {
            chance: 0.1,
            damage: 550000.0,
            radius: 500.0,
            spell: false,
            secondary: 687500.0,
            lo: 1.0,
            hi: 1.5,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_NORMAL"),
            secondary_type: Some("DAMAGE_TYPE_NORMAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h00P",
        ProcRow {
            chance: 0.1,
            damage: 800.0,
            radius: 400.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h00W",
        ProcRow {
            chance: 0.15,
            damage: 1000.0,
            radius: 450.0,
            spell: true,
            secondary: 1000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h012",
        ProcRow {
            chance: 0.16,
            damage: 3000.0,
            radius: 450.0,
            spell: true,
            secondary: 3000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h013",
        ProcRow {
            chance: 0.2,
            damage: 500.0,
            radius: 0.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h01L",
        ProcRow {
            chance: 0.1,
            damage: 6000.0,
            radius: 350.0,
            spell: true,
            secondary: 6000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h01M",
        ProcRow {
            chance: 0.1,
            damage: 6000.0,
            radius: 350.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h01P",
        ProcRow {
            chance: 0.12,
            damage: 10000.0,
            radius: 0.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h01Q",
        ProcRow {
            chance: 0.125,
            damage: 40000.0,
            radius: 500.0,
            spell: false,
            secondary: 52500.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_NORMAL"),
            secondary_type: Some("DAMAGE_TYPE_NORMAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h01S",
        ProcRow {
            chance: 0.125,
            damage: 10000.0,
            radius: 0.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h01T",
        ProcRow {
            chance: 1.0,
            damage: 1500.0,
            radius: 400.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h01V",
        ProcRow {
            chance: 0.1,
            damage: 12000.0,
            radius: 425.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h01W",
        ProcRow {
            chance: 0.1,
            damage: 6000.0,
            radius: 375.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h01Y",
        ProcRow {
            chance: 0.15,
            damage: 52500.0,
            radius: 375.0,
            spell: false,
            secondary: 7000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h021",
        ProcRow {
            chance: 0.12,
            damage: 15000.0,
            radius: 0.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h026",
        ProcRow {
            chance: 0.1,
            damage: 12500.0,
            radius: 0.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h028",
        ProcRow {
            chance: 0.3,
            damage: 5000.0,
            radius: 260.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_NORMAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h02A",
        ProcRow {
            chance: 0.07,
            damage: 13000.0,
            radius: 500.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h02B",
        ProcRow {
            chance: 0.1,
            damage: 9000.0,
            radius: 405.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h02C",
        ProcRow {
            chance: 0.1,
            damage: 7500.0,
            radius: 485.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h02E",
        ProcRow {
            chance: 0.11,
            damage: 35000.0,
            radius: 600.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h02H",
        ProcRow {
            chance: 0.075,
            damage: 17500.0,
            radius: 0.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.5,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h02I",
        ProcRow {
            chance: 0.2,
            damage: 5000.0,
            radius: 0.0,
            spell: true,
            secondary: 0.0,
            lo: 0.8,
            hi: 1.5,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h02J",
        ProcRow {
            chance: 0.1,
            damage: 7500.0,
            radius: 400.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h02K",
        ProcRow {
            chance: 0.12,
            damage: 35000.0,
            radius: 375.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_NORMAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h02L",
        ProcRow {
            chance: 0.07,
            damage: 10000.0,
            radius: 400.0,
            spell: true,
            secondary: 12500.0,
            lo: 0.5,
            hi: 2.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h02M",
        ProcRow {
            chance: 0.15,
            damage: 10000.0,
            radius: 450.0,
            spell: true,
            secondary: 9000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h02R",
        ProcRow {
            chance: 0.12,
            damage: 345000.0,
            radius: 315.0,
            spell: true,
            secondary: 100000.0,
            lo: 1.0,
            hi: 2.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h02W",
        ProcRow {
            chance: 0.11,
            damage: 180000.0,
            radius: 500.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h02Z",
        ProcRow {
            chance: 0.03,
            damage: 400000.0,
            radius: 550.0,
            spell: true,
            secondary: 400000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h030",
        ProcRow {
            chance: 0.1,
            damage: 200000.0,
            radius: 600.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h031",
        ProcRow {
            chance: 0.14,
            damage: 481250.0,
            radius: 450.0,
            spell: false,
            secondary: 192500.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_NORMAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h035",
        ProcRow {
            chance: 0.11,
            damage: 125000.0,
            radius: 600.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h03I",
        ProcRow {
            chance: 0.25,
            damage: 200000.0,
            radius: 650.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h03K",
        ProcRow {
            chance: 0.15,
            damage: 150000.0,
            radius: 0.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 3.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h03M",
        ProcRow {
            chance: 0.14,
            damage: 5000000.0,
            radius: 500.0,
            spell: true,
            secondary: 625000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_NORMAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h03O",
        ProcRow {
            chance: 0.12,
            damage: 85000.0,
            radius: 500.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h03R",
        ProcRow {
            chance: 1.0,
            damage: 8500.0,
            radius: 800.0,
            spell: true,
            secondary: 180000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h03U",
        ProcRow {
            chance: 0.15,
            damage: 275000.0,
            radius: 500.0,
            spell: true,
            secondary: 275000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h03Y",
        ProcRow {
            chance: 0.11,
            damage: 100000.0,
            radius: 500.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h041",
        ProcRow {
            chance: 0.1,
            damage: 330000.0,
            radius: 415.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h04A",
        ProcRow {
            chance: 0.05,
            damage: 1850000.0,
            radius: 625.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: None,
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h04D",
        ProcRow {
            chance: 0.1,
            damage: 1250000.0,
            radius: 525.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h04G",
        ProcRow {
            chance: 0.1,
            damage: 400000.0,
            radius: 500.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: None,
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h04H",
        ProcRow {
            chance: 0.1,
            damage: 12500.0,
            radius: 0.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 2.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h04Q",
        ProcRow {
            chance: 0.125,
            damage: 1750000.0,
            radius: 900.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: None,
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h055",
        ProcRow {
            chance: 0.14,
            damage: 200000.0,
            radius: 315.0,
            spell: true,
            secondary: 100000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h05C",
        ProcRow {
            chance: 0.075,
            damage: 850000.0,
            radius: 650.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.5,
            flat: 250000.0,
            roll_once: true,
            damage_type: Some("DAMAGE_TYPE_NORMAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h05V",
        ProcRow {
            chance: 0.1,
            damage: 350000.0,
            radius: 320.0,
            spell: true,
            secondary: 350000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h05W",
        ProcRow {
            chance: 0.1,
            damage: 275000.0,
            radius: 450.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_NORMAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h06T",
        ProcRow {
            chance: 0.15,
            damage: 300000.0,
            radius: 600.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h06X",
        ProcRow {
            chance: 0.17,
            damage: 1500000.0,
            radius: 375.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_NORMAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h072",
        ProcRow {
            chance: 0.04,
            damage: 150000.0,
            radius: 500.0,
            spell: true,
            secondary: 150000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h076",
        ProcRow {
            chance: 0.11,
            damage: 100000.0,
            radius: 500.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h087",
        ProcRow {
            chance: 0.1,
            damage: 250000.0,
            radius: 415.0,
            spell: true,
            secondary: 125000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h09K",
        ProcRow {
            chance: 0.25,
            damage: 400000.0,
            radius: 500.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h09L",
        ProcRow {
            chance: 0.15,
            damage: 250000.0,
            radius: 500.0,
            spell: true,
            secondary: 375000.0,
            lo: 1.0,
            hi: 2.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h0A6",
        ProcRow {
            chance: 0.15,
            damage: 3000000.0,
            radius: 800.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h0A7",
        ProcRow {
            chance: 0.14,
            damage: 200000.0,
            radius: 315.0,
            spell: true,
            secondary: 100000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h0B7",
        ProcRow {
            chance: 0.1,
            damage: 250000.0,
            radius: 415.0,
            spell: true,
            secondary: 125000.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            boss_pct: 0.0,
        },
    ),
    (
        "h0BF",
        ProcRow {
            chance: 0.08,
            damage: 900000.0,
            radius: 750.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h0BJ",
        ProcRow {
            chance: 1.0,
            damage: 52500.0,
            radius: 400.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    (
        "h0CJ",
        ProcRow {
            chance: 0.12,
            damage: 250000.0,
            radius: 400.0,
            spell: true,
            secondary: 0.0,
            lo: 1.0,
            hi: 1.0,
            flat: 0.0,
            roll_once: false,
            damage_type: None,
            secondary_type: None,
            boss_pct: 0.0,
        },
    ),
    // `Vqt` `:31644-31668` is `h0CK`'s attack handler (피셔 타이거 - 히든조합, wiki `unit-151`):
    //   `if Mto(1,$64)<=17` -> `aVo(yqt,wqt,177777.,1.,4.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)`
    //     and when the target carries `$41393032`/`$41393131`/`$41393033` (the boss tier)
    //     `aVo(...,GetUnitState(wqt,UNIT_STATE_LIFE)*.01*2.5,1.,1.,CHAOS,UNIVERSAL)`.
    //   `if Mto(1,$64)<=10` -> `UnitDamagePointLoc(yqt,0.,515.,Dqt,215000.,NORMAL,UNIVERSAL)`.
    // The 10% roll is independent of the 17% one, so it is not `secondary` (which rides the same
    // roll). The wiki states the same split: 17% `17만 7777(x1~4)`, 10% `21만 5000` at range 515.
    (
        "h0CK",
        ProcRow {
            chance: 0.17,
            damage: 177777.0,
            radius: 0.0,
            spell: false,
            secondary: 0.0,
            lo: 1.0,
            hi: 4.0,
            flat: 0.0,
            roll_once: false,
            damage_type: Some("DAMAGE_TYPE_UNIVERSAL"),
            secondary_type: None,
            boss_pct: 0.025,
        },
    ),
];

/// All data the simulator reads from one unpack directory.
#[derive(Debug)]
pub struct MapData {
    pub script: String,
    pub entries: Vec<UnitEntry>,
    entry_index: BTreeMap<String, usize>,
    pub units: UnitFields,
    pub base: BaseUnits,
    missing: Mutex<MissingWeaponFields>,
    pub upgrades: UpgradeTable,
    pub hits: BTreeMap<String, Vec<DataHit>>,
    pub auras: BTreeMap<String, Vec<DataAura>>,
    pub multis: BTreeMap<String, (i64, f64)>,
    /// `AOae` / `ACac` rows an army unit carries (`units[raw].uabi`), with the ability id and its
    /// radius. The autonomous combat model reads these; the compat armour sum never does.
    pub aura_extents: BTreeMap<String, Vec<(String, DataAuraExtent, f64)>>,
    /// Every `AOae` / `ACac` ability row of `war3map.w3a`, so the One Piece grants are read from the
    /// table instead of restating magnitudes in code.
    pub aura_ext_rows: BTreeMap<String, (DataAuraExtent, f64)>,
    pub skills: BTreeMap<String, ProcSkill>,
    /// `traits.handlers()`: the map's 60 `Kdt(12)` trait-use rows (`traits.py` TRAIT_HANDLERS).
    pub traits: TraitBook,
    /// `episode.recipes()`, in the map's script order (not rawcode order).
    pub recipes: Vec<(String, Recipe)>,
    /// `episode.gated_recipes()`: the `SKPT`/`RMAX`/`ITEM` recipes that can actually craft. Kept out
    /// of [`Self::recipes`] so the compat recipe list is untouched; offered only under
    /// `control_mode == "policy"`.
    pub gated_recipes: Vec<(String, Recipe)>,
    pub recipe_charges: BTreeMap<String, i64>,
    pub recipe_ifct: BTreeMap<String, i64>,
    /// `acas@1` cast time per recipe ability (`fusion::recipe_cast_times`). Read-only surface: the
    /// episode has no cast-time budget, so nothing charges it.
    pub recipe_cast_times: BTreeMap<String, f64>,
    pub round_ids: BTreeMap<u32, String>,
    pub boss_ids: BTreeMap<u32, String>,
    pub researchable: Vec<String>,
    /// `oO[0..42]` (lCF reroll result table, :13486-:13527).
    pub oo: Vec<String>,
    /// `wv[0..13]` in index order (isekai units, :13678-:13691).
    pub h0aw_pool: Vec<String>,
    pools: Mutex<BTreeMap<String, Vec<String>>>,
    /// `war3mapMisc.txt` gameplay constants over the engine defaults (FOUNDATION checkpoint 11,
    /// `crate::misc`). Read by the autonomous profile only; compat keeps the oracle's stock constants.
    pub misc: crate::misc::GameplayConstants,
    /// FOUNDATION checkpoint 37: the `Idef` ladder of every `AId1` armour row a lane row can carry,
    /// by rawcode - `A04M` (0, -1, ... -75 over 76 levels), `A04N` (0, -3, ... -30 over 11),
    /// `A04O` (0, -70, ... -115 over 11) and `A04P` (0, -1, ... -40 over 41). Each row's level is the
    /// number of stacks a script helper has put on the body, and its armour at that level is
    /// `Idef@level`; [`Self::ladder_armor`] is the one reader.
    pub armor_ladders: BTreeMap<i32, Vec<f64>>,
    /// FOUNDATION checkpoint 37: `A04R`'s `isr2` ladder (0, -0.01, ... -0.25 over 26 levels) - the
    /// `AIsr` ``Runed Bracers'' row `oUt` (`:8094`) stacks, a **magic** damage-taken multiplier.
    pub a04r_isr2: Vec<f64>,
    /// FOUNDATION checkpoint 29: the ability rows a dispatch may level on a world body, with the
    /// `alev` each one declares in `war3map.w3a` - `A04M` 76, `A04N` 11, `A04O` 11, `A04P` 41,
    /// `A04Q` 41, `A04R` 26, `A11S` 46. It is the clamp `SetUnitAbilityLevel` applies, so every host
    /// builds its `max_level` from it ([`Self::body_ability_levels`]).
    body_ability_levels: BTreeMap<i32, i32>,
    /// FOUNDATION checkpoint 32: dummy types a handler may place even though their kit carries an
    /// **order-only** active the port does not model (`crate::spell::ORDER_ONLY_BASES`): type -> the
    /// rows, at level 1 ([`spell_order_only_kits`]).
    pub order_only_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 32: the order string of each [`crate::spell::ORDER_ONLY_BASES`] row the
    /// map defines, by ability id ([`spell_order_only_rows`]).
    pub order_only_rows: BTreeMap<i32, String>,
    /// FOUNDATION checkpoint 34: dummy types whose kit carries only stat-free `AId1` rows
    /// ([`spell_noop_kits`]): type -> the rows, at level 1.
    pub noop_kits: BTreeMap<i32, Vec<i32>>,

    /// `war3map.w3a` `A11Z` `adur@1` (300): the `B07S` berserk duration. FOUNDATION checkpoint 14-D.
    pub a11z_duration: f64,
    /// `war3map.w3a` `A0VF` `adur@1` (500): the `firebolt` stun on a non-hero body.
    pub a0vf_stun: f64,
    /// FOUNDATION checkpoint 17: every `war3map.w3a` ability on a castable base
    /// (`crate::spell::CastKind`), by id, for the spell layer's dummy casts.
    pub casts: BTreeMap<i32, crate::spell::CastSpec>,
    /// FOUNDATION checkpoint 27: every `war3map.w3a` `AEme` row by id (`spell_morphs`): the two
    /// units a `metamorphosis` cast swaps between and its duration/cost.
    pub morphs: BTreeMap<i32, crate::spell::MorphSpec>,
    /// FOUNDATION checkpoint 27: the own `uabi` of each morph form type, at level 1
    /// (`spell_morph_forms`).
    pub forms: BTreeMap<i32, BTreeMap<i32, i32>>,
    /// FOUNDATION checkpoint 31: every `war3map.w3a` `Absk` row by id (`spell_berserks`): the
    /// fields a body's `berserk` cast needs.
    pub berserks: BTreeMap<i32, crate::spell::BerserkSpec>,
    /// FOUNDATION checkpoint 31: the `AOae` rows that may sit on a script dummy as an aura
    /// (`spell_dummy_auras`): an enemy movement slow, by id.
    pub dummy_auras: BTreeMap<i32, crate::spell::AuraSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EpisodeError {
    #[error("map data is unavailable: {0}")]
    MapUnavailable(String),
    #[error("io error: {0}")]
    Io(String),
    #[error("unknown unit rawcode {0:?}")]
    UnknownUnit(String),
    #[error("w3u parse failed: {0}")]
    Units(String),
    #[error("upgrade table failed: {0}")]
    Upgrades(String),
    #[error("fusion table failed: {0}")]
    Fusion(String),
    #[error("malformed map script: {0}")]
    Script(String),
    #[error("unit construction failed: {0}")]
    Unit(String),
}

impl MapData {
    /// Load every table from one unpack directory.
    pub fn load(unpack: &Path) -> Result<Self, EpisodeError> {
        let script = crate::unpack::load_script(unpack)
            .map_err(|error| EpisodeError::Io(error.to_string()))?;
        let wts =
            crate::unpack::load_wts(unpack).map_err(|error| EpisodeError::Io(error.to_string()))?;
        let w3u = std::fs::read(unpack.join("war3map.w3u"))
            .map_err(|error| EpisodeError::Io(error.to_string()))?;
        let w3q = std::fs::read(unpack.join("war3map.w3q"))
            .map_err(|error| EpisodeError::Io(error.to_string()))?;
        let w3a = std::fs::read(unpack.join("war3map.w3a"))
            .map_err(|error| EpisodeError::Io(error.to_string()))?;
        let entries = read_unit_entries(&w3u).map_err(|e| EpisodeError::Units(e.to_string()))?;
        let units =
            read_unit_fields_python_compat(&w3u).map_err(|e| EpisodeError::Units(e.to_string()))?;
        let upgrades = UpgradeTable::load(&w3q, &units, &script, &wts)
            .map_err(|e| EpisodeError::Upgrades(e.to_string()))?;

        let mut entry_index = BTreeMap::new();
        for (index, entry) in entries.iter().enumerate() {
            entry_index.insert(entry.new_id.clone(), index);
        }

        let abilities = parse_w3a(&w3a).map_err(|e| EpisodeError::Units(e.to_string()))?;
        let (hits, auras, extents, multis) = build_data_skills(&units, &abilities);
        let mut aura_ext_rows = BTreeMap::new();
        for (ability, (original, _)) in &abilities {
            if original != "AOae" && original != "ACac" {
                continue;
            }
            if let Some(row) = data_aura_ext(&abilities, ability) {
                aura_ext_rows.insert(ability.clone(), row);
            }
        }
        let traits = TraitBook::from_entries(&script, &entries);
        // FOUNDATION checkpoint 37: every `AId1` armour ladder a lane row can carry, plus `A04R`'s
        // `isr2` magic-taken ladder. Same shape as the `A04M` table checkpoint 12 built, one reader
        // ([`Self::ladder_armor`]).
        let ladder = |ability: &str, field: &str| -> Vec<f64> {
            abilities
                .get(ability)
                .map(|(_, fields)| {
                    (1..)
                        .map_while(|level| fields.get(&(field.to_owned(), level)).and_then(AbilValue::as_f64))
                        .collect()
                })
                .unwrap_or_default()
        };
        let armor_ladders: BTreeMap<i32, Vec<f64>> = [
            crate::spell::A04M,
            crate::spell::A04N,
            crate::spell::A04O,
            crate::spell::A04P,
        ]
        .into_iter()
        .map(|id| (id, ladder(&crate::spell::rawcode(id), "Idef")))
        .collect();
        let a04r_isr2 = ladder("A04R", "isr2");
        let level_one = |ability: &str, field: &str| {
            abilities
                .get(ability)
                .and_then(|(_, fields)| fields.get(&(field.to_owned(), 1)))
                .and_then(AbilValue::as_f64)
                .unwrap_or(0.0)
        };
        let a11z_duration = level_one("A11Z", "adur");
        let a0vf_stun = level_one("A0VF", "adur");
        // FOUNDATION checkpoint 29: the `alev` of each row a handler may level on a world body.
        // FOUNDATION checkpoint 30 adds the four rows the hero handlers write (`A0V2`, `A0V3`,
        // `A0V9`, `A0A1`) and `A0V8`, the row `IncUnitAbilityLevel` raises and both handlers read.
        // A row whose `war3map.w3a` row leaves `alev` alone carries its base's level count; every
        // one of the five bases is single-level (`Abrf`/`Aimp` excepted: `A0V8` is `Aimp` `alev` 2)
        // but the row's own `alev` is what the map ships, so 1 is only the fallback.
        let mut body_ability_levels = BTreeMap::new();
        for (raw, id) in [
            ("A04M", crate::spell::A04M),
            ("A04N", crate::spell::A04N),
            ("A04O", crate::spell::A04O),
            ("A04P", crate::spell::A04P),
            ("A04R", crate::spell::A04R),
            ("A11S", crate::spell::A11S),
            ("A04Q", crate::spell::A04Q),
            ("A0V2", crate::spell::A0V2),
            ("A0V3", crate::spell::A0V3),
            ("A0V8", crate::spell::A0V8),
            ("A0V9", crate::spell::A0V9),
            ("A0A1", crate::spell::A0A1),
        ] {
            let levels = abilities.get(raw).and_then(|(_, fields)| fields.get(&("alev".to_owned(), 0))).and_then(AbilValue::as_f64);
            if let Some(levels) = levels {
                body_ability_levels.insert(id, levels.max(1.0) as i32);
            }
        }
        let casts = spell_casts(&abilities);
        let morphs = spell_morphs(&abilities);
        let forms = spell_morph_forms(&units, &morphs);
        let berserks = spell_berserks(&abilities);
        let dummy_auras = spell_dummy_auras(&abilities);
        // FOUNDATION checkpoint 32: the order-only kit table needs the parent of each type, which
        // is the w3u entry's original rawcode (the same lookup `MapData::parent` does).
        let parent_of = |raw: &str| entry_index.get(raw).and_then(|index| entries.get(*index)).map(|entry| entry.original.clone());
        let order_only_kits = spell_order_only_kits(&units, &abilities, &casts, &dummy_auras, &parent_of);
        let order_only_rows = spell_order_only_rows(&abilities);
        let noop_kits = spell_noop_kits(&units, &abilities, &parent_of);

        let mut skills = BTreeMap::new();
        for (unit, row) in SKILL_ROWS {
            skills.insert(
                (*unit).to_owned(),
                ProcSkill {
                    unit: (*unit).to_owned(),
                    chance: row.chance,
                    damage: row.damage,
                    radius: row.radius,
                    spell: row.spell,
                    secondary: row.secondary,
                    lo: row.lo,
                    hi: row.hi,
                    flat: row.flat,
                    roll_once: row.roll_once,
                    damage_type: row.damage_type.map(str::to_owned),
                    secondary_type: row.secondary_type.map(str::to_owned),
                    boss_pct: row.boss_pct,
                },
            );
        }

        let parsed = parse_recipes(&script).map_err(|e| EpisodeError::Fusion(e.to_string()))?;
        let order = recipe_script_order(&script)?;
        let mut recipes = Vec::new();
        let mut gated_recipes = Vec::new();
        for ability in order {
            let Some(recipe) = parsed.get(&ability) else {
                continue;
            };
            if usable(recipe) {
                let (units_needed, _gold, _wood) = needs(recipe, 0);
                if units_needed.is_empty()
                    || !recipe
                        .results
                        .iter()
                        .all(|(raw, _)| units.contains_key(raw.as_str()))
                {
                    continue;
                }
                recipes.push((ability, recipe.clone()));
            } else if is_gated_recipe(recipe, |raw| units.contains_key(raw)) {
                gated_recipes.push((ability, recipe.clone()));
            }
        }
        // Exposed only: no episode clock charges this (see the field's comment). The episode's local
        // `parse_w3a` is the `AbilTable` shape `build_data_skills` needs, so read the shared
        // `ObjectTable` here through the fusion helper.
        let cast_times = crate::fusion::parse_recipe_cast_times(&w3a, &parsed)
            .map_err(|e| EpisodeError::Units(e.to_string()))?;
        let recipe_charges = recipes
            .iter()
            .map(|(ability, recipe)| (ability.clone(), charge_need(recipe)))
            .collect();
        let recipe_ifct = recipes
            .iter()
            .map(|(ability, recipe)| (ability.clone(), ifct_rows(recipe)))
            .collect();

        let round_ids = read_id_map(&script, "set mv[")?;
        let boss_ids = read_id_map(&script, "set hp[")?;

        let oo = read_indexed_rawcodes(&script, "set oO[")?;
        let h0aw_pool = read_indexed_rawcodes(&script, "set wv[")?;

        let mut researchable: Vec<String> = upgrades
            .researchers
            .iter()
            .filter(|(unit, sources)| {
                (sources.iter().any(|s| s == "h06Q" || s == "h06R"))
                    && upgrades.ratx.contains_key(unit.as_str())
            })
            .map(|(unit, _)| unit.clone())
            .collect();
        researchable.sort();

        Ok(Self {
            script,
            entries,
            entry_index,
            units,
            base: BaseUnits::builtin(),
            missing: Mutex::new(MissingWeaponFields::default()),
            upgrades,
            hits,
            auras,
            aura_extents: extents,
            aura_ext_rows,
            multis,
            skills,
            traits,
            recipes,
            gated_recipes,
            recipe_charges,
            recipe_ifct,
            recipe_cast_times: cast_times,
            round_ids,
            boss_ids,
            researchable,
            oo,
            h0aw_pool,
            pools: Mutex::new(BTreeMap::new()),
            misc: crate::misc::GameplayConstants::load(unpack),
            armor_ladders,
            a04r_isr2,
            body_ability_levels,
            a11z_duration,
            a0vf_stun,
            casts,
            morphs,
            forms,
            berserks,
            dummy_auras,
            order_only_kits,
            noop_kits,
            order_only_rows,
        })
    }

    fn from_disk() -> Result<Self, EpisodeError> {
        let unpack = find_unpack_dir().ok_or_else(|| {
            EpisodeError::MapUnavailable("waves/ordr-2331-rules/unpack".to_owned())
        })?;
        Self::load(&unpack)
    }

    /// Process-wide map tables, loaded once.
    pub fn global() -> Result<&'static MapData, EpisodeError> {
        static DATA: OnceLock<Result<MapData, EpisodeError>> = OnceLock::new();
        match DATA.get_or_init(Self::from_disk) {
            Ok(data) => Ok(data),
            Err(error) => Err(error.clone()),
        }
    }

    /// `episode.make_attacker(raw)` under the frozen oracle's weapon policy.
    pub fn make_attacker(&self, raw: &str) -> Result<Attacker, EpisodeError> {
        let index = *self
            .entry_index
            .get(raw)
            .ok_or_else(|| EpisodeError::UnknownUnit(raw.to_owned()))?;
        let entry = &self.entries[index];
        let mut missing = self.missing.lock().expect("missing registry");
        let mut attacker = Attacker::from_entry(
            raw,
            entry,
            &self.base,
            WeaponPolicy::PythonCompat,
            &mut missing,
        )
        .map_err(|e| EpisodeError::Unit(e.to_string()))?;
        attacker.hero = self.hero_stats(raw);
        Ok(attacker)
    }

    /// Level-1 hero state for `raw` (FOUNDATION checkpoint 11): `None` unless the rawcode is a
    /// hero id. Attributes come from the map's `ustr`/`uagi`/`uint`, `ustp`/`uagp`/`uinp`, `upra`,
    /// else the parent's `UnitBalance.slk` row ([`crate::unit::BASE_HERO_ROWS`]), else 0.
    pub fn hero_stats(&self, raw: &str) -> Option<crate::hero::HeroStats> {
        if !crate::hero::is_hero_id(raw) {
            return None;
        }
        let parent = self.parent(raw).and_then(|parent| {
            crate::unit::BASE_HERO_ROWS
                .iter()
                .find(|(base, _, _, _)| *base == parent)
        });
        let pick = |field: &str, index: usize, gain: bool| -> f64 {
            if self.field(raw, field).is_some() {
                return self.real_or(raw, field, 0.0);
            }
            parent.map_or(0.0, |(_, start, plus, _)| {
                if gain {
                    plus[index]
                } else {
                    start[index]
                }
            })
        };
        let start = [pick("ustr", 0, false), pick("uagi", 1, false), pick("uint", 2, false)];
        let gain = [pick("ustp", 0, true), pick("uagp", 1, true), pick("uinp", 2, true)];
        let own = self.text(raw, "upra");
        let primary = if own.is_empty() {
            parent.and_then(|(_, _, _, primary)| crate::hero::Primary::from_upra(primary))
        } else {
            crate::hero::Primary::from_upra(&own)
        };
        Some(crate::hero::HeroStats::new(start, gain, primary))
    }

    /// Weapon faults recorded while building attackers.
    pub fn missing_weapon_fields(&self) -> MissingWeaponFields {
        self.missing.lock().expect("missing registry").clone()
    }

    /// One raw field from the compat w3u table.
    pub fn field<'a>(&'a self, raw: &str, field: &str) -> Option<&'a FieldValue> {
        self.units.get(raw)?.get(field)
    }

    /// `float(f.get(field) or default)`.
    pub fn real_or(&self, raw: &str, field: &str, default: f64) -> f64 {
        match self.field(raw, field) {
            Some(FieldValue::Int(value)) if *value != 0 => f64::from(*value),
            Some(FieldValue::Float(value)) if *value != 0.0 => f64::from(*value),
            _ => default,
        }
    }

    /// `int(f.get(field) or default)`.
    pub fn int_or(&self, raw: &str, field: &str, default: i64) -> i64 {
        match self.field(raw, field) {
            Some(FieldValue::Int(value)) if *value != 0 => i64::from(*value),
            Some(FieldValue::Float(value)) if *value != 0.0 => *value as i64,
            _ => default,
        }
    }

    /// The engine attack type of `raw`'s first weapon: the map's own `ua1t` override, else the
    /// `w3u` parent's base `atkType1` ([`crate::unit::BASE_ATTACK_TYPE_ROWS`]). FOUNDATION
    /// 2026-11-15: the story hit read `ua1t` alone, so the 91 `hrif` children without an override
    /// were classed as "other" instead of "pierce".
    pub fn attack_type(&self, raw: &str) -> String {
        let own = self.text(raw, "ua1t");
        if !own.is_empty() {
            return own;
        }
        self.entry_index
            .get(raw)
            .and_then(|index| self.entries.get(*index))
            .and_then(|entry| crate::unit::base_attack_type(&entry.original))
            .map(str::to_owned)
            .unwrap_or_default()
    }

    /// The `w3u` parent (`original`) of `raw`.
    pub fn parent(&self, raw: &str) -> Option<&str> {
        self.entry_index
            .get(raw)
            .and_then(|index| self.entries.get(*index))
            .map(|entry| entry.original.as_str())
    }

    /// Whether `raw` is classified `mechanical` (`war3map.w3u` `utyp`). The map's lane parents
    /// (`ushd` "undead", `ogru`/`otbk`/`nfgo`/`hrif`/`hfoo` "_") carry no `mechanical` in CASC
    /// 3.0.1.24371 `Units/UnitBalance.slk` `type` (all three layers), so only the map's own `utyp`
    /// can set it. FOUNDATION checkpoint 14-D (`Awfb` targets `organic`).
    pub fn is_mechanical(&self, raw: &str) -> bool {
        self.text(raw, "utyp")
            .split(',')
            .any(|flag| flag.trim() == "mechanical")
    }

    /// The engine defence type of `raw`: the map's own `udty`, else the parent's base `defType`
    /// ([`crate::unit::BASE_DEFENSE_ROWS`]). FOUNDATION checkpoint 11.
    pub fn defense_kind(&self, raw: &str) -> Option<crate::misc::DefenseKind> {
        let own = self.text(raw, "udty");
        if !own.is_empty() {
            return crate::misc::DefenseKind::from_udty(&own);
        }
        let parent = self.parent(raw)?;
        crate::misc::DefenseKind::from_udty(crate::unit::base_defense(parent)?.0)
    }

    /// [`Self::attack_type`] as a [`crate::misc::AttackKind`].
    pub fn attack_kind(&self, raw: &str) -> Option<crate::misc::AttackKind> {
        crate::misc::AttackKind::from_ua1t(&self.attack_type(raw))
    }

    /// `DamageBonus<attack of attacker>[defence of target]` from the gameplay constants; 1.0 when
    /// either side is unresolved (a unit the map does not define).
    pub fn type_multiplier(&self, attacker: &str, target: &str) -> f64 {
        match (self.attack_kind(attacker), self.defense_kind(target)) {
            (Some(attack), Some(defense)) => self.misc.damage_bonus(attack, defense),
            _ => 1.0,
        }
    }

    /// FOUNDATION checkpoint 15: the map spell layer (`crate::spell`), built once per process.
    /// A dummy type is inert when its own `uabi` lists nothing but `Aloc`; a type that leaves
    /// `uabi` to its parent is not inert (its base abilities are not modelled).
    pub fn spell_layer(&self) -> Result<&'static crate::spell::SpellLayer, String> {
        crate::spell::layer(
            &self.script,
            &|raw: &str| self.spell_inert(raw),
            &|| crate::spell::LayerTables {
                casts: self.casts.clone(),
                dummy_kits: self.spell_dummy_kits(),
                morphs: self.morphs.clone(),
                forms: self.forms.clone(),
                body_ability_levels: self.body_ability_levels.clone(),
                berserks: self.berserks.clone(),
                auras: self.dummy_auras.clone(),
                collisions: self.spell_collisions(),
                speeds: self.spell_speeds(),
                order_only_kits: self.spell_order_only_kits(),
                noop_kits: self.spell_noop_kits(),
                order_only_rows: self.spell_order_only_rows(),
                upgrades: self.spell_upgrades(),
            },
        )
    }

    /// FOUNDATION checkpoint 17: dummy types that keep attacks off as [`Self::spell_inert`] does
    /// and whose own `uabi` is castable abilities (`crate::spell::CastKind`, e.g. `e03V` with
    /// `A0AR` `Awfb`) plus only `Aloc`/`Avul`/`Amrf`: type -> the castable abilities. FOUNDATION
    /// checkpoint 31: an admitted dummy aura row ([`Self::spell_dummy_auras`]) is a third kind of
    /// kit entry - `e03Y` (`A045`), `e00K` (`A089`) and `e03U` (`A0J0`) are units that carry nothing
    /// but an enemy movement slow, so a `CreateUnit` of one is a placed aura and nothing else.
    pub fn spell_dummy_kits(&self) -> BTreeMap<i32, Vec<i32>> {
        use crate::spell::type_id;
        let mut out = BTreeMap::new();
        for raw in self.units.keys() {
            if self.field(raw, "uabi").is_none() {
                continue;
            }
            let attacks_off = match self.parent(raw) {
                Some(p) if UNARMED_PARENTS.contains(&p) => matches!(self.field(raw, "uaen"), None | Some(FieldValue::Int(0))),
                Some(_) => matches!(self.field(raw, "uaen"), Some(FieldValue::Int(0))),
                None => false,
            };
            if !attacks_off {
                continue;
            }
            let mut kit = Vec::new();
            let mut ok = true;
            for ability in self.text(raw, "uabi").split(',').map(str::trim) {
                match ability {
                    "" | "Aloc" | "Avul" | "Amrf" => {}
                    a if self.casts.contains_key(&type_id(a)) => kit.push(type_id(a)),
                    a if self.dummy_auras.contains_key(&type_id(a)) => kit.push(type_id(a)),
                    _ => ok = false,
                }
            }
            if ok && !kit.is_empty() {
                out.insert(type_id(raw), kit);
            }
        }
        out
    }

    /// Whether a script-created dummy can neither act nor be acted on: a `w3u` child of `ewsp`
    /// (base `weapsOn` 0, [`crate::unit::BASE_ATTACK_TYPE_ROWS`]) that keeps attacks off (no own
    /// `uaen`, or 0) and whose own `uabi` is only `Aloc` (Locust: untargetable) and `Avul`
    /// (Invulnerable). Anything else (an own ability such as `A089`, a weapon, another parent) is
    /// unmodelled and keeps the handler unported.
    /// FOUNDATION checkpoint 17: a child of another parent is inert too when its own `uaen` is 0
    /// (attacks off whatever the parent's weapon) — `h0F5`/`h0C5` (`hfoo`, `uaen` 0) — and
    /// `Amrf` (Crow Form, koKR `NeutralAbilityStrings.txt` `[Amrf]` :1472) may sit in `uabi`: it
    /// only acts when ordered (`ravenform`), and an order the port does not model rolls back.
    /// The castable abilities a handler then gives such a dummy are `crate::spell::CastKind`.
    fn spell_inert(&self, raw: &str) -> bool {
        if self.field(raw, "uabi").is_none() {
            return false;
        }
        let attacks_off = match self.parent(raw) {
            Some(p) if UNARMED_PARENTS.contains(&p) => matches!(self.field(raw, "uaen"), None | Some(FieldValue::Int(0))),
            Some(_) => matches!(self.field(raw, "uaen"), Some(FieldValue::Int(0))),
            None => false,
        };
        attacks_off
            && self
                .text(raw, "uabi")
                .split(',')
                .map(str::trim)
                .all(|ability| matches!(ability, "" | "Aloc" | "Avul" | "Amrf"))
    }

    /// FOUNDATION checkpoint 32: every unit type's collision size, in game units - the radius
    /// `IsUnitInRangeLoc` adds to its distance test.
    ///
    /// It is the type's own `war3map.w3u` `ucol` ("Collision Size") when the row writes one, else
    /// its parent's `UnitBalance.slk` `collision` ([`crate::unit::BASE_COLLISION_ROWS`]); `None` for
    /// a type the map does not define and whose parent is not one of the 16 bases, so a read of
    /// such a unit rolls back instead of guessing a radius.
    ///
    /// The map writes `ucol` on 1,386 of its 1,408 types, 1,015 of those 0 (every script dummy),
    /// 15 on its lane and army bodies, 12 on `h026`/`h03J`/`h07M`/`h081`/`h0BW` and 31 on
    /// `h09S`/`e0K0`. Zero is what makes the two `IsUnitInRangeLoc(u,loc,60.)` sites (`Fht` :12746,
    /// `Interp` :54049) a pure distance test: the flying dummy they test is `e032`, a `ewsp` child
    /// whose own `ucol` is 0.
    pub fn spell_collision(&self, raw: &str) -> Option<f32> {
        if let Some(value) = self.field(raw, "ucol") {
            return match value {
                FieldValue::Int(v) => Some(*v as f32),
                FieldValue::Float(v) => Some(*v),
                _ => None,
            };
        }
        self.parent(raw).and_then(crate::unit::base_collision)
    }

    /// [`Self::order_only_kits`] as the layer's table (`crate::spell::LayerTables`).
    pub fn spell_order_only_kits(&self) -> BTreeMap<i32, Vec<i32>> {
        self.order_only_kits.clone()
    }

    /// [`Self::noop_kits`] as the layer's table (`crate::spell::LayerTables`).
    pub fn spell_noop_kits(&self) -> BTreeMap<i32, Vec<i32>> {
        self.noop_kits.clone()
    }

    /// FOUNDATION checkpoint 35: every rawcode the map's `war3map.w3q` defines as an upgrade - the
    /// ids a `GetPlayerTechCount`/`GetPlayerTechResearched` read may answer for. The 110 rows are the
    /// map's whole upgrade table (`UpgradeTable::w3q.entries`), and the script's tech reads name 24
    /// of them (`:10866`, `:52940`, `:65335`, `:73769`, the `MSF` cascade `:20438-:20465` and
    /// `S8o`'s two conditions `:27201`/`:27326`).
    pub fn spell_upgrades(&self) -> BTreeSet<i32> {
        use crate::spell::type_id;
        self.upgrades.w3q.entries.keys().map(|id| type_id(id)).collect()
    }

    /// [`Self::order_only_rows`] as the layer's table.
    pub fn spell_order_only_rows(&self) -> BTreeMap<i32, String> {
        self.order_only_rows.clone()
    }

    /// [`Self::spell_collision`] over every type the map defines, by id: the table the spell layer's
    /// `IsUnitInRangeLoc` reads (a script dummy's type is whatever `CreateUnit*` was given).
    pub fn spell_collisions(&self) -> BTreeMap<i32, f32> {
        self.units
            .keys()
            .filter_map(|raw| self.spell_collision(raw).map(|radius| (crate::spell::type_id(raw), radius)))
            .collect()
    }

    /// [`Self::spell_move_speed_resolved`] over every type the map defines, by id: the table the
    /// spell layer's `GetUnitMoveSpeed` reads (FOUNDATION checkpoint 34).
    pub fn spell_speeds(&self) -> BTreeMap<i32, f32> {
        self.units
            .keys()
            .filter_map(|raw| self.spell_move_speed_resolved(raw).map(|speed| (crate::spell::type_id(raw), speed)))
            .collect()
    }

    /// Mana pool of a non-hero unit type: (initial, maximum, regeneration per second) from its own
    /// `umpi`/`umpm`/`umpr`, else the `w3u` parent's base value (CASC 3.0.1.24371
    /// `Units/UnitBalance.slk` `mana0`/`manaN`/`regenMana`, `scratch/step43/wc3data/base/base_units.json`:
    /// every parent below is 0/0/0 except `nfgo` 1000/1000/5.0 and `Hvwd` 200/0/0.01). `None` for
    /// unknown parents. FOUNDATION checkpoint 16.
    ///
    /// FOUNDATION checkpoint 18: heroes (an upper-case rawcode) too. The engine adds
    /// `IntManaBonus * INT` to the maximum (Warsmash `CAbilityHero.recalculateAllStats`); this map
    /// sets `IntManaBonus=0` (`war3mapMisc.txt`), so the maximum is the type's own. A map with a
    /// nonzero bonus gets `None` (attribute-dependent maximum, unmodelled). The hero's
    /// `INT * IntRegenBonus` regeneration term is added per unit by
    /// [`EpisodeState::spell_mana_now`].
    pub fn spell_mana(&self, raw: &str) -> Option<(f64, f64, f64)> {
        // The engine treats an upper-case rawcode as a hero whatever its `w3u` parent.
        if raw.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && self.misc.int_mana_bonus() != 0.0 {
            return None;
        }
        const BASE_MANA: &[(&str, f64, f64, f64)] = &[
            ("ewsp", 0.0, 0.0, 0.0),
            ("hbla", 0.0, 0.0, 0.0),
            ("hfoo", 0.0, 0.0, 0.0),
            ("hhou", 0.0, 0.0, 0.0),
            ("hpea", 0.0, 0.0, 0.0),
            ("hrif", 0.0, 0.0, 0.0),
            ("hvlt", 0.0, 0.0, 0.0),
            ("ncp2", 0.0, 0.0, 0.0),
            ("ndog", 0.0, 0.0, 0.0),
            ("nfgo", 1000.0, 1000.0, 5.0),
            ("Hvwd", 200.0, 0.0, 0.01),
            ("nfro", 0.0, 0.0, 0.0),
            ("nrac", 0.0, 0.0, 0.0),
            ("ogru", 0.0, 0.0, 0.0),
            ("otbk", 0.0, 0.0, 0.0),
            ("ushd", 0.0, 0.0, 0.0),
        ];
        let parent = self.parent(raw)?;
        let base = BASE_MANA.iter().find(|row| row.0 == parent)?;
        let own = |field: &str, base: f64| match self.field(raw, field) {
            Some(FieldValue::Int(v)) => f64::from(*v),
            Some(FieldValue::Float(v)) => f64::from(*v),
            _ => base,
        };
        let max = own("umpm", base.2);
        Some((own("umpi", base.1).min(max), max, own("umpr", base.3)))
    }

    /// Life pool of a non-hero unit type: (maximum = initial, regeneration per second) from its own
    /// `uhpm`/`uhpr`/`uhrt`, else the parent's base value (CASC 3.0.1.24371
    /// `Units/UnitBalance.slk` `HP`/`regenHP`/`regenType`, `scratch/step43/wc3data/base/base_units.json`).
    /// Regeneration counts only for `regenType` `always` (0 for `none`); `night`/`blight` depend on
    /// the day cycle and creep, unmodelled, so those are `None`, as are heroes (an upper-case
    /// rawcode: life depends on Strength) and unknown parents. FOUNDATION checkpoint 16.
    pub fn spell_life(&self, raw: &str) -> Option<(f64, f64)> {
        const BASE_LIFE: &[(&str, f64, f64, &str)] = &[
            ("ewsp", 120.0, 0.5, "night"),
            ("hbla", 1200.0, 0.0, "none"),
            ("hfoo", 420.0, 0.25, "always"),
            ("hhou", 500.0, 0.0, "none"),
            ("hpea", 220.0, 0.25, "always"),
            ("hrif", 520.0, 0.25, "always"),
            ("hvlt", 485.0, 0.0, "none"),
            ("ncp2", 150000.0, 0.0, "none"),
            ("ndog", 15.0, 0.5, "always"),
            ("nfgo", 4000.0, 10.0, "always"),
            ("Hvwd", 100.0, 0.25, "always"),
            ("nfro", 15.0, 0.5, "always"),
            ("nrac", 15.0, 0.5, "always"),
            ("ogru", 700.0, 0.25, "always"),
            ("otbk", 450.0, 0.25, "always"),
            ("ushd", 125.0, 2.0, "blight"),
        ];
        // FOUNDATION checkpoint 18: a hero's maximum life and regeneration add
        // `StrHitPointBonus * STR` and `StrRegenBonus * STR` (Warsmash
        // `CAbilityHero.recalculateAllStats`); this map sets both to 0 (`war3mapMisc.txt`), so a
        // hero's pool is the type's own. With a nonzero bonus it stays unmodelled.
        if raw.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && (self.misc.str_hit_point_bonus() != 0.0 || self.misc.str_regen_bonus() != 0.0)
        {
            return None;
        }
        let parent = self.parent(raw)?;
        let base = BASE_LIFE.iter().find(|row| row.0 == parent)?;
        let own = |field: &str, base: f64| match self.field(raw, field) {
            Some(FieldValue::Int(v)) => f64::from(*v),
            Some(FieldValue::Float(v)) => f64::from(*v),
            _ => base,
        };
        let kind = match self.text(raw, "uhrt") {
            t if t.is_empty() => base.3.to_string(),
            t => t,
        };
        let regen = match kind.as_str() {
            "always" => own("uhpr", base.2),
            "none" => 0.0,
            _ => return None,
        };
        Some((own("uhpm", base.1), regen))
    }

    /// FOUNDATION checkpoint 30: the own `uabi` of `raw` at level 1 - the abilities a unit of that
    /// type starts with. The engine gives a unit its type's abilities at level 1 (the rule
    /// checkpoint 27 reads for a morph form's `uabi`); a row that leaves `uabi` to its parent is not
    /// resolved here, so such a body starts with none, which is the pre-checkpoint-30 answer.
    pub fn spell_uabi(&self, raw: &str) -> BTreeMap<i32, i32> {
        crate::spell::uabi_levels(&self.text(raw, "uabi"))
    }

    /// `utyp` classification words of `raw` (own field, as [`Self::is_mechanical`] reads it).
    ///
    /// FOUNDATION checkpoint 17 adds what targets allowed reads: `targ:<word>` for each `utar`
    /// (Combat - Targeted As) word, own field else the parent's `UnitData.slk` `targType`
    /// ([`crate::unit::BASE_TARGETED_AS_ROWS`], all 16 parents; checkpoint 30 completed the list,
    /// which had left out `Hvwd`, the hero base, so no hero body could answer a targ word), and
    /// `invulnerable` when the own `uabi` holds `Avul` (Hive thread 370653: "Invulnerable is set
    /// via Invulnerability (Neutral Passive) ability").
    pub fn spell_classes(&self, raw: &str) -> BTreeSet<String> {
        let mut out: BTreeSet<String> = self
            .text(raw, "utyp")
            .split(',')
            .map(|flag| flag.trim().to_owned())
            .filter(|flag| !flag.is_empty() && flag != "_")
            .collect();
        let own = self.text(raw, "utar");
        let targ = if own.trim().is_empty() || own.trim() == "_" {
            self.parent(raw)
                .and_then(crate::unit::base_targeted_as)
                .unwrap_or("")
                .to_owned()
        } else {
            own
        };
        out.extend(targ.split(',').map(str::trim).filter(|w| !w.is_empty() && *w != "_").map(|w| format!("targ:{w}")));
        if self.text(raw, "uabi").split(',').any(|a| a.trim() == "Avul") {
            out.insert("invulnerable".to_owned());
        }
        out
    }

    /// `A04M` (`AId1`) armour at `level`: `Idef@level` from `war3map.w3a`, 0 when absent.
    pub fn a04m_armor(&self, level: u32) -> f64 {
        self.ladder_armor(crate::spell::A04M, level)
    }

    /// FOUNDATION checkpoint 37: the armour an `AId1` ladder row (`A04M`/`A04N`/`A04O`/`A04P`) adds
    /// at `level`, 0 when the row does not carry it or the level is 0. `Idef` is written at every
    /// level of all four rows, so a missing level is a row the map does not define.
    pub fn ladder_armor(&self, ability: i32, level: u32) -> f64 {
        if level == 0 {
            return 0.0;
        }
        let Some(values) = self.armor_ladders.get(&ability) else { return 0.0 };
        let index = (level as usize - 1).min(values.len().saturating_sub(1));
        values.get(index).copied().unwrap_or(0.0)
    }

    /// FOUNDATION checkpoint 37: `A04R`'s `isr2` at `level` - the magic damage-taken delta `oUt`
    /// (`:8094`) stacks, 0 when the row does not carry it. The engine adds it to the 1.0 a magic hit
    /// already takes (a negative number is a reduction).
    pub fn a04r_taken(&self, level: u32) -> f64 {
        if level == 0 {
            return 0.0;
        }
        let index = (level as usize - 1).min(self.a04r_isr2.len().saturating_sub(1));
        self.a04r_isr2.get(index).copied().unwrap_or(0.0)
    }

    /// `LEt(unit, 1)` (`:5994-:5999`) on a unit at `A04M` level `level`: an absent ability is added
    /// (level 1) and then raised by one, so the first stack lands at level 2; the level stops at
    /// the row's `alev` (the length of `Idef`).
    pub fn a04m_after_stack(&self, level: u32) -> u32 {
        let next = level.max(1) + 1;
        let levels = self.armor_ladders.get(&crate::spell::A04M).map_or(0, Vec::len);
        next.min(levels.max(1) as u32)
    }

    /// `str(f.get(field, ""))` for the string fields the simulator reads.
    pub fn text(&self, raw: &str, field: &str) -> String {
        match self.field(raw, field) {
            Some(FieldValue::Str(text)) => text.clone(),
            Some(FieldValue::Int(value)) => value.to_string(),
            Some(FieldValue::Float(value)) => format!("{}", f64::from(*value)),
            None => String::new(),
        }
    }

    /// FOUNDATION checkpoint 22: the type's own `umvs` movement speed (`war3map.w3u`
    /// `Movement - Speed Base`). A type that does not override it inherits a base SLK row the .w3x
    /// does not carry - the same gap `docs/engine-external-evidence.md` Step43 records for the wave
    /// units' attack range - so the answer is `None` (unmodelled) rather than a guess.
    pub fn spell_move_speed(&self, raw: &str) -> Option<f32> {
        match self.field(raw, "umvs") {
            Some(FieldValue::Int(value)) => Some(*value as f32),
            Some(FieldValue::Float(value)) => Some(*value as f32),
            _ => None,
        }
    }

    /// FOUNDATION checkpoint 34: the type's movement speed **with the base SLK row filled in** - the
    /// type's own `umvs`, else its parent's `UnitBalance.slk` `spd` ([`crate::unit::BASE_SPEED_ROWS`]),
    /// the row the object editor calls "Movement - Speed Base" and Hive thread 256128 names the
    /// engine's base. `None` for a type the map does not define and whose parent is not one of the
    /// 16 bases, so a read of such a unit still rolls back instead of guessing.
    pub fn spell_move_speed_resolved(&self, raw: &str) -> Option<f32> {
        self.spell_move_speed(raw)
            .or_else(|| self.parent(raw).and_then(crate::unit::base_speed))
    }

    /// FOUNDATION checkpoint 26: the unit's acquisition range `uacq` (`GetUnitAcquireRange`,
    /// common.j :17065) - "The range at which a unit/building/hero will automatically look for
    /// targets, and move or attack the target as necessary"
    /// (`docs/engine-external-evidence.md` Step43's World Editor entry).
    ///
    /// The type's own `war3map.w3u` `uacq` if it overrides it, else the base row of its `w3u`
    /// parent ([`crate::unit::BASE_WEAPON_ROWS`], the installed Warcraft III 3.0.1.24371
    /// `UnitWeapons.slk`, the same table Step43 quotes `hrif` acquire 600 from). Unlike `umvs`,
    /// the base row *is* in the port here, so a type that overrides nothing still resolves. A
    /// parent whose row carries no `acquire` (a weaponless base such as `ewsp`) stays unmodelled.
    pub fn spell_acquire_range(&self, raw: &str) -> Option<f32> {
        match self.field(raw, "uacq") {
            Some(FieldValue::Int(value)) => return Some(*value as f32),
            Some(FieldValue::Float(value)) => return Some(*value as f32),
            _ => {}
        }
        let parent = self.parent(raw)?;
        crate::unit::BASE_WEAPON_ROWS.iter().find(|(base, _)| *base == parent).and_then(|(_, weapon)| weapon.acquire).map(|value| value as f32)
    }

    /// FOUNDATION checkpoint 28: the unit's propulsion window in **radians**, the unit of
    /// `GetUnitPropWindow` (common.j :17077: "Returns a unit's propulsion window angle in radians"),
    /// from the type's own `war3map.w3u` `uprw` ("Movement - Prop Window", degrees) or, when the row
    /// leaves it alone, the base `propWin` of its `w3u` parent ([`crate::unit::BASE_PROP_WINDOW_ROWS`],
    /// public mirror `theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/UnitData.slk`).
    ///
    /// Both sources are degrees, which is the unit `Blizzard.j` `SetUnitPropWindowBJ` (:8380-:8390)
    /// converts from and `GetUnitDefaultPropWindow` (:17098-:17105) is documented in; the native pair
    /// itself speaks radians. The map's own `uprw` overrides are 65° (89 types), 180° (3) and 1° (1),
    /// and every one of the 16 parents carries 60° except `ushd` at 61°.
    ///
    /// This corrects the premise of checkpoints 22 and 23, which read the field `ucpt` as the prop
    /// window: `ucpt` is the unit's **cast point** (the values in this map - 0.0, 0.1, 0.125, 0.2,
    /// 0.225 s - are animation timings, and `h013` carries `ucpt` 0.225 beside `ucbs` 0.2, the cast
    /// backswing), while the prop window is `uprw`, which the object editor writes in degrees.
    pub fn spell_prop_window(&self, raw: &str) -> Option<f32> {
        Some(self.spell_prop_window_degrees(raw)?.to_radians())
    }

    /// FOUNDATION checkpoint 29: the same row in its own unit - **degrees** - which is what
    /// `GetUnitDefaultPropWindow` (common.j :17098-:17108) answers and what `SetUnitPropWindowBJ`
    /// takes. Split out so the native pair (radians) and the default read (degrees) resolve one
    /// row instead of converting back and forth.
    pub fn spell_prop_window_degrees(&self, raw: &str) -> Option<f32> {
        match self.field(raw, "uprw") {
            Some(FieldValue::Int(value)) => Some(*value as f32),
            Some(FieldValue::Float(value)) => Some(*value as f32),
            _ => {
                let parent = self.parent(raw)?;
                crate::unit::base_prop_window(&parent)
            }
        }
    }

    /// `episode.unit_abilities(raw)`.
    pub fn unit_abilities(&self, raw: &str) -> Vec<String> {
        self.text(raw, "uabi")
            .split(',')
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// `read_pool(name)`: `UnitPoolAddUnitType(name, $raw, 1.)` rows in script order.
    pub fn pool(&self, name: &str) -> Vec<String> {
        if let Some(cached) = self.pools.lock().expect("pools").get(name) {
            return cached.clone();
        }
        let needle = format!("call UnitPoolAddUnitType({name},$");
        let mut out = Vec::new();
        let mut index = 0;
        while let Some(at) = self.script[index..].find(&needle) {
            let start = index + at + needle.len();
            let rest = &self.script[start..];
            let hex: String = rest
                .chars()
                .take_while(|c| c.is_ascii_hexdigit())
                .take(8)
                .collect();
            if hex.len() == 8 && rest[hex.len()..].starts_with(",1.)") {
                out.push(latin1_rawcode(&hex));
            }
            index = start;
        }
        self.pools
            .lock()
            .expect("pools")
            .insert(name.to_owned(), out.clone());
        out
    }

/// The extra 광폭화 body the map adds on the 15th wave of every round.
///
/// `g0o` is the 0.5 s lane timer (`:18894-:18900`) and `Xk` counts its firings (`:52257`); at
/// `Xk==15` and while `gk<=4` (`:52274`) the map creates a SECOND unit of the round's own type
/// (`mv[Dk]`, the same raw `:52277` uses) at the alternate rect `q[m0o]`, announces "광폭화
/// 몬스터가 소환되었습니다" (`:52280`), and tags it: `A903`/`A902` (both base `AId1` with `Idef@1=0`,
/// so zero magnitude), `UNIT_TYPE_SAPPER`, `A08R` (base `Absk`, `bsk1=0`/`bsk2=0`, i.e. no damage
/// or speed change), `A08Q` (base `ACrk`, the creep-level row), `A08S`/`A12E` (base `ACnr`, exactly
/// 1,000,000 / 500,000 point damage in 900 radius at the `Lp` levels), and fly height 10 with scale
/// 2.82. `gk` caps it at 5 per round and `uk=35` (`:18899`) resets both counters each round, so the
/// extra body is the round's own unit with the same `uhpm`; nothing it carries changes a modelled
/// number on Easy/Normal, which take neither the `Lp==5` nor the `Lp==6` arm.
///
/// Because the raw is unchanged, the caller appends the same raw and the existing `uhpm`/`udef`/
/// `umvs` reads in [`MapData::round_spawn_units`] price it identically to the other 35 bodies.
    /// `episode.round_spawns(r, difficulty)`: `(raw, hp, armor, speed)` in the map's order.
    ///
    /// NOT YET MODELLED: the 광폭화 body. `g0o` (`:18894-:18900`) counts `Xk` (`:52257`) on the
    /// 0.5 s lane timer and at `Xk==15`, while `gk<=4` (`:52274`), creates a SECOND unit of the
    /// round's own raw (`mv[Dk]`, `:52277`) at the alternate rect `q[m0o]` and announces "광폭화
    /// 몬스터가 소환되었습니다" (`:52280`). `uk=35` (`:18899`) resets `Xk`/`gk` every round, so it
    /// is one extra body per round, five at most. Its tags (`A903`/`A902` base `AId1` with
    /// `Idef@1=0`, `UNIT_TYPE_SAPPER`, `A08R` base `Absk` with `bsk1=0`/`bsk2=0`, `A08Q` base
    /// `ACrk`, `A08S`/`A12E` base `ACnr` at 1,000,000/500,000 point damage in 900 radius on the
    /// `Lp` 5/6 arms only, fly height 10, scale 2.82) move no Easy/Normal number, so the body costs
    /// one extra `uhpm` on those rungs. It is absent from the Python oracle, so adding it here would
    /// break `golden-episodes` and every `env::tests` snapshot against `rust/oracle/golden.json`;
    /// the rule has to land in the oracle first, in the same change.
    pub fn round_spawn_units(
        &self,
        round: u32,
        difficulty: Difficulty,
    ) -> Result<Vec<(String, f64, f64, i64)>, EpisodeError> {
        let mut raws: Vec<String> = if round <= 50 && round.is_multiple_of(10) {
            vec![self.boss_id(round)?]
        } else {
            let unit = self.round_unit(round)?;
            let mut wave = vec![unit; 35];
            if round > 50 && round.is_multiple_of(5) {
                wave.insert(0, self.boss_id(round)?);
            }
            wave
        };
        let mut out = Vec::new();
        for raw in raws.drain(..) {
            out.push(self.spawn_row(&raw, difficulty)?);
        }
        Ok(out)
    }

    /// One Player(6) body's spawn numbers: `(raw, hp, armor, speed)` with the difficulty's line
    /// upgrades applied. `round_spawn_units` uses it for the wave and `episode::buy_mission` for a
    /// 미션 boss, because the map creates both with `CreateUnit(Player(6),...)` and every unit in
    /// that player's `upgr` list (`o00J` and `o02D`..`o02S` carry `R00O,R01E,R01D,R01C,R01B,R01A`)
    /// takes the researched line upgrades on creation.
    pub fn spawn_row(
        &self,
        raw: &str,
        difficulty: Difficulty,
    ) -> Result<(String, f64, f64, i64), EpisodeError> {
        let techs = line_techs(difficulty);
        let hp = self.real_or(raw, "uhpm", 0.0);
        if !self
            .units
            .get(raw)
            .is_some_and(|fields| fields.contains_key("uhpm"))
        {
            return Err(EpisodeError::UnknownUnit(raw.to_owned()));
        }
        let (hp_mult, armor_add) = self.tech_mods(raw, techs);
        let armor = self.real_or(raw, "udef", 0.0) + armor_add;
        let speed = self.real_or(raw, "umvs", 300.0) + self.tech_speed(raw, techs);
        Ok((raw.to_owned(), hp * hp_mult, armor, speed as i64))
    }

    /// `episode.round_spawns` as [`LaneSpawn`] values.
    pub fn round_spawns(
        &self,
        round: u32,
        difficulty: Difficulty,
    ) -> Result<Vec<LaneSpawn>, EpisodeError> {
        Ok(self
            .round_spawn_units(round, difficulty)?
            .into_iter()
            .map(|(raw, hp, armor, speed)| LaneSpawn {
                raw,
                hp,
                armor,
                speed,
                side: LaneSide::Enemy,
            })
            .collect())
    }

    pub(crate) fn round_unit(&self, round: u32) -> Result<String, EpisodeError> {
        self.round_ids
            .get(&round)
            .cloned()
            .ok_or_else(|| EpisodeError::Script(format!("no mv[{round}] row")))
    }

    fn boss_id(&self, round: u32) -> Result<String, EpisodeError> {
        self.boss_ids
            .get(&round)
            .cloned()
            .ok_or_else(|| EpisodeError::Script(format!("no hp[{round}] row")))
    }

    fn w3q_field(&self, id: &str, field: &str) -> Option<&W3qValue> {
        self.upgrades
            .w3q
            .entries
            .get(id)?
            .fields
            .get(&(field.to_owned(), 0))
    }

    fn w3q_str(&self, id: &str, field: &str) -> String {
        match self.w3q_field(id, field) {
            Some(W3qValue::Str(value)) => {
                if let Some(rest) = value.strip_prefix("TRIGSTR_") {
                    rest.parse::<u32>()
                        .ok()
                        .and_then(|index| self.upgrades.strings.get(&index).cloned())
                        .unwrap_or_else(|| value.clone())
                } else {
                    value.clone()
                }
            }
            Some(value) => value.to_py_str(),
            None => String::new(),
        }
    }

    /// `_tech_mods`: `(hp multiplier, armor add)` from the difficulty's `rhpo`/`rarm` techs.
    fn tech_mods(&self, raw: &str, techs: &[(&str, f64)]) -> (f64, f64) {
        let upgrades = self.text(raw, "upgr");
        let ups: Vec<&str> = upgrades.split(',').collect();
        let (mut hp, mut armor) = (1.0f64, 0.0f64);
        for (id, level) in techs {
            if !ups.contains(id) {
                continue;
            }
            for index in 1..=4 {
                let effect = self.w3q_str(id, &format!("gef{index}"));
                if effect != "rhpo" && effect != "rarm" {
                    continue;
                }
                let base = self.w3q_num(id, &format!("gba{index}"));
                let growth = self.w3q_num(id, &format!("gmo{index}"));
                // Python: round(...) then round(...), both at 6 decimals.
                let value = round_ties_even(base, 6) + round_ties_even(growth, 6) * (level - 1.0);
                if effect == "rhpo" {
                    hp += value;
                } else {
                    armor += value;
                }
            }
        }
        (hp, armor)
    }

    /// `_tech_speed`: `rmvx` rows, no rounding.
    fn tech_speed(&self, raw: &str, techs: &[(&str, f64)]) -> f64 {
        let upgrades = self.text(raw, "upgr");
        let ups: Vec<&str> = upgrades.split(',').collect();
        let mut speed = 0.0f64;
        for (id, level) in techs {
            if !ups.contains(id) || !self.upgrades.w3q.entries.contains_key(*id) {
                continue;
            }
            for index in 1..=4 {
                if self.w3q_str(id, &format!("gef{index}")) != "rmvx" {
                    continue;
                }
                speed += self.w3q_num(id, &format!("gba{index}"))
                    + self.w3q_num(id, &format!("gmo{index}")) * (level - 1.0);
            }
        }
        speed
    }

    fn w3q_num(&self, id: &str, field: &str) -> f64 {
        match self.w3q_field(id, field) {
            Some(W3qValue::Int(value)) => f64::from(*value),
            Some(W3qValue::Real(value)) => f64::from(*value),
            Some(W3qValue::Str(value)) => value.parse::<f64>().unwrap_or(0.0),
            None => 0.0,
        }
    }
}

fn round_ties_even(value: f64, digits: i32) -> f64 {
    let factor = 10f64.powi(digits);
    (value * factor).round_ties_even() / factor
}

fn latin1_rawcode(hex: &str) -> String {
    let mut out = String::new();
    let bytes = hex.as_bytes();
    let mut index = 0;
    while index + 1 < bytes.len() {
        let text = std::str::from_utf8(&bytes[index..index + 2]).unwrap_or("00");
        let value = u8::from_str_radix(text, 16).unwrap_or(0);
        out.push(char::from(value));
        index += 2;
    }
    out
}

/// The per-difficulty line techs (`episode.LINE_TECHS`), values rounded by the caller.
pub fn line_techs(difficulty: Difficulty) -> &'static [(&'static str, f64)] {
    match difficulty {
        Difficulty::Easy => &[("R01D", 1.0), ("R00Y", 1.0), ("R00O", 3.0), ("R00B", 1.0)],
        Difficulty::Normal => &[
            ("R01E", 1.0),
            ("R00Z", 1.0),
            ("R00O", 3.0),
            ("R00N", 1.0),
            ("R00A", 1.0),
        ],
        Difficulty::Hard => &[
            ("R024", 1.0),
            ("R00O", 2.0),
            ("R00K", 1.0),
            ("R00T", 1.0),
            ("R00V", 2.0),
            ("R00U", 2.0),
            ("R00W", 2.0),
            ("R00A", 5.0),
        ],
        Difficulty::Hell => &[
            ("R024", 2.0),
            ("R00O", 1.0),
            ("R00J", 7.0),
            ("R00L", 1.0),
            ("R00A", 10.0),
            ("R00T", 2.0),
            ("R00V", 5.0),
            ("R00U", 5.0),
            ("R00W", 7.0),
        ],
        Difficulty::God => &[
            ("R01R", 1.0),
            ("R024", 3.0),
            ("R00O", 1.0),
            ("R00J", 10.0),
            ("R00M", 1.0),
            ("R00A", 14.0),
            ("R00T", 3.0),
            ("R00V", 6.0),
            ("R00U", 7.0),
            ("R00W", 8.0),
        ],
        Difficulty::Nightmare => &[
            ("R01R", 1.0),
            ("R024", 3.0),
            ("R00J", 11.0),
            ("R02M", 1.0),
            ("R00A", 15.0),
            ("R00T", 4.0),
            ("R00V", 6.0),
            ("R00U", 8.0),
            ("R00W", 9.0),
        ],
    }
}

// ---------------------------------------------------------------------------
// map parsing helpers
// ---------------------------------------------------------------------------

fn find_unpack_dir() -> Option<PathBuf> {
    let mut starts: Vec<PathBuf> = Vec::new();
    starts.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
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

fn read_id_map(script: &str, prefix: &str) -> Result<BTreeMap<u32, String>, EpisodeError> {
    let mut out = BTreeMap::new();
    let mut index = 0;
    while let Some(at) = script[index..].find(prefix) {
        let start = index + at;
        let end = script[start..]
            .find('\n')
            .map(|offset| start + offset)
            .unwrap_or(script.len());
        let line = &script[start..end];
        index = start + prefix.len();
        let Some((left, right)) = line.split_once('=') else {
            continue;
        };
        if !right.contains('$') {
            continue;
        }
        let round: u32 = left
            .split_once('[')
            .and_then(|(_, rest)| rest.split_once(']'))
            .and_then(|(value, _)| value.trim().parse().ok())
            .ok_or_else(|| EpisodeError::Script(format!("bad id line {line:?}")))?;
        let hex = right.trim().trim_start_matches('$');
        let value = u32::from_str_radix(hex, 16)
            .map_err(|_| EpisodeError::Script(format!("bad rawcode {right:?}")))?;
        out.insert(round, crate::unpack::jass_rawcode(value));
    }
    Ok(out)
}

/// Read a map array written as set name[i]=$HEX, in index order.
fn read_indexed_rawcodes(script: &str, prefix: &str) -> Result<Vec<String>, EpisodeError> {
    let mut found: BTreeMap<usize, String> = BTreeMap::new();
    let mut index = 0;
    while let Some(at) = script[index..].find(prefix) {
        let start = index + at;
        let end = script[start..]
            .find('\n')
            .map(|offset| start + offset)
            .unwrap_or(script.len());
        let line = &script[start..end];
        index = start + prefix.len();
        let Some((left, right)) = line.split_once('=') else {
            continue;
        };
        let Some(position) = left
            .split_once('[')
            .and_then(|(_, rest)| rest.split_once(']'))
            .and_then(|(value, _)| value.trim().parse::<usize>().ok())
        else {
            continue;
        };
        let hex = right.trim().trim_start_matches('$');
        let Ok(value) = u32::from_str_radix(hex, 16) else {
            continue;
        };
        found.insert(position, crate::unpack::jass_rawcode(value));
    }
    Ok(found.into_values().collect())
}

fn recipe_script_order(script: &str) -> Result<Vec<String>, EpisodeError> {
    let needle = "call SaveBoolean(ok,$";
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut index = 0;
    while let Some(at) = script[index..].find(needle) {
        let start = index + at + needle.len();
        let rest = &script[start..];
        let hex: String = rest
            .chars()
            .take_while(|c| c.is_ascii_hexdigit())
            .take(8)
            .collect();
        index = start;
        if hex.len() != 8 {
            continue;
        }
        let ability = latin1_rawcode(&hex);
        if seen.insert(ability.clone()) {
            out.push(ability);
        }
    }
    if out.is_empty() {
        return Err(EpisodeError::Script("no recipe markers".to_owned()));
    }
    Ok(out)
}

type AbilTable = BTreeMap<String, (String, BTreeMap<(String, i32), AbilValue>)>;

/// Highest ability level any `AHad` row in this map uses. `A0QJ` registers eleven `Had1` rows
/// (`:85020` scales `-5 * (level - 1)` up to level 11, `:53643` caps it at 11).
const MAX_ABILITY_LEVEL: i32 = 16;

/// `data_skills.read_w3a`: same container as w3u plus the level word.
fn parse_w3a(data: &[u8]) -> Result<AbilTable, String> {
    let mut pos = 4usize;
    let mut out = AbilTable::new();
    let read_i32 = |pos: &mut usize| -> Result<i32, String> {
        if *pos + 4 > data.len() {
            return Err("w3a truncated".to_owned());
        }
        let value = i32::from_le_bytes(data[*pos..*pos + 4].try_into().unwrap());
        *pos += 4;
        Ok(value)
    };
    for _ in 0..2 {
        let count = read_i32(&mut pos)?;
        for _ in 0..count {
            if pos + 8 > data.len() {
                return Err("w3a truncated".to_owned());
            }
            let original = String::from_utf8_lossy(&data[pos..pos + 4]).into_owned();
            let custom = String::from_utf8_lossy(&data[pos + 4..pos + 8])
                .trim_end_matches('\0')
                .to_owned();
            pos += 8;
            let mods = read_i32(&mut pos)?;
            let mut fields = BTreeMap::new();
            for _ in 0..mods {
                if pos + 4 > data.len() {
                    return Err("w3a truncated".to_owned());
                }
                let field_id = String::from_utf8_lossy(&data[pos..pos + 4]).into_owned();
                pos += 4;
                let kind = read_i32(&mut pos)?;
                let level = read_i32(&mut pos)?;
                let _unused = read_i32(&mut pos)?;
                let value = match kind {
                    0 => AbilValue::Int(read_i32(&mut pos)?),
                    1 | 2 => {
                        if pos + 4 > data.len() {
                            return Err("w3a truncated".to_owned());
                        }
                        let value = f32::from_le_bytes(data[pos..pos + 4].try_into().unwrap());
                        pos += 4;
                        AbilValue::Real(value)
                    }
                    _ => {
                        let end = data[pos..]
                            .iter()
                            .position(|&byte| byte == 0)
                            .map(|offset| pos + offset)
                            .ok_or_else(|| "w3a unterminated string".to_owned())?;
                        let value = String::from_utf8_lossy(&data[pos..end]).into_owned();
                        pos = end + 1;
                        AbilValue::Str(value)
                    }
                };
                pos += 4;
                fields.insert((field_id, level), value);
            }
            let key = if custom.is_empty() {
                original.clone()
            } else {
                custom
            };
            out.insert(key, (original, fields));
        }
    }
    Ok(out)
}

fn abil_value<'a>(
    table: &'a AbilTable,
    ability: &str,
    field: &str,
    level: i32,
) -> Option<&'a AbilValue> {
    table.get(ability)?.1.get(&(field.to_owned(), level))
}

/// FOUNDATION checkpoint 17: the castable dummy abilities (`crate::spell::CastKind`) of
/// `war3map.w3a`. Field ids per CASC `AbilityMetaData.slk`: `Htb1` = `Awfb` `DataA`, `Ufa1`/`Ufa2`
/// = `AUfa` `DataA`/`DataB`, `Blo1`/`Blo2` = `Ablo` `DataA`/`DataB`, `adur` `Dur`, `ahdu`
/// `HeroDur`, `amcs` `Cost`, `aran` `Rng`, `atar` `targs`, `abuf` `BuffID`, `alev` `levels`,
/// `aord` the order string, `amsp` the missile speed. A field the map leaves alone takes the CASC
/// 3.0.1.24371 `AbilityData.slk` base value (`scratch/step43/wc3data/base/base_abilities.json`).
/// FOUNDATION checkpoint 18: dummy parents whose base unit has its attacks off (CASC 3.0.1.24371
/// `Units/UnitWeapons.slk` `weapsOn` 0, `scratch/step43/wc3data/base/base_units.json` `uaen` 0):
/// `ewsp` (already used since checkpoint 15), `hhou`, `hbla`, `hvlt`, `ncp2`. A child with no own
/// `uaen` keeps them off, e.g. the A11Y phase-2 dummy `h04V` (`hhou`, `uabi` `Avul,Aloc`).
const UNARMED_PARENTS: [&str; 5] = ["ewsp", "hhou", "hbla", "hvlt", "ncp2"];
fn spell_casts(abilities: &AbilTable) -> BTreeMap<i32, crate::spell::CastSpec> {
    use crate::spell::{type_id, CastKind, CastLevel, CastSpec};
    // (levels, DataA by level, DataB by level, Dur, HeroDur, Cost, Rng, targs, BuffID, Area)
    type Base = (i32, &'static [f32], &'static [f32], f32, f32, f32, f32, &'static str, &'static str, f32);
    const AWFB: Base = (1, &[100.0], &[0.0], 2.0, 2.0, 75.0, 800.0, "air,ground,organic,enemy,neutral", "", 0.0);
    const AUFA: Base = (3, &[45.0], &[3.0, 5.0, 7.0, 7.0], 5.0, 5.0, 40.0, 800.0, "air,ground,friend,self,neutral", "BUfa", 0.0);
    const ABLO: Base = (1, &[0.4], &[0.25], 60.0, 60.0, 40.0, 600.0, "air,ground,friend,organic,self,neutral", "Bblo", 0.0);
    const ASLO: Base = (1, &[0.6], &[0.25], 60.0, 10.0, 50.0, 700.0, "air,ground,enemy", "Bslo", 0.0);
    // FOUNDATION checkpoint 30: `AUin` (the TFT Dreadlord's Inferno) from the CASC 3.0.1.24371
    // `AbilityData.slk` row (column set `targs`, `Cost`, `Rng`, `Area`, `Dur`/`HeroDur`, `DataA`/
    // `DataB`/`DataC`/`UnitID`, `BuffID`), read through `docs/engine-external-evidence.md`
    // `engine-external:inferno`: stock `ANin`/`AUin` L1 is damage 50, summon life 180, impact delay
    // 1, stun 4 (hero 2), area 250, range 900, cost 175. The buff column is the infernal's
    // presentation buff (`BNin`), not the stun, so the port does not read it as a buff id at all.
    const AUIN: Base = (1, &[50.0], &[180.0], 4.0, 2.0, 175.0, 900.0, "ground,structure,debris,enemy,neutral", "", 250.0);
    // FOUNDATION checkpoint 35: `AHtb` ("Mountain King - Thunder Bolt") from the same sheet: stock L1
    // is damage 100, stun 5 (hero 3), cost 75, range 600, targets "air,ground,debris,enemy,neutral,
    // organic", area `-` (0). The buff column is `BPSE`, a stock buff this map never defines and the
    // script never names, so - like `AUin`'s `abuf` - it is not read as a buff id: the cast lands the
    // unnamed stun (id 0) that `Awfb` lands.
    const AHTB: Base = (3, &[100.0], &[0.0], 5.0, 3.0, 75.0, 600.0, "air,ground,debris,enemy,neutral,organic", "", 0.0);
    // FOUNDATION checkpoint 35: `AUcs` ("Dreadlord - Carrion Swarm") from the same sheet: stock L1 is
    // `DataA1` 75 damage, `DataB1` 300 (the maximum total), `aare` 100 widening to 300 over 800,
    // cost 110, range 700, targets "ground,air,organic", buff `BUcs` (again a stock buff the map does
    // not define, and no map row writes an `abuf`). Only the rows whose `Ucs1` is 0 are admitted by
    // the host (they land nothing); the rest refuse on their damage.
    const AUCS: Base = (1, &[75.0], &[0.0], 0.0, 0.0, 110.0, 700.0, "ground,air,organic", "", 100.0);
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        let Some(kind) = CastKind::from_base(original) else { continue };
        let (base, fa, fb) = match kind {
            CastKind::Firebolt => (AWFB, "Htb1", ""),
            CastKind::FrostArmor => (AUFA, "Ufa1", "Ufa2"),
            CastKind::Bloodlust => (ABLO, "Blo1", "Blo2"),
            CastKind::Slow => (ASLO, "Slo1", "Slo2"),
            CastKind::Inferno => (AUIN, "Uin1", "Uin2"),
            CastKind::Thunderbolt => (AHTB, "Htb1", ""),
            CastKind::CarrionSwarm => (AUCS, "Ucs1", ""),
        };
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32, d: f32| get(f, l).and_then(AbilValue::as_f64).map_or(d, |v| v as f32);
        let pick = |v: &[f32], l: i32| v[((l - 1).max(0) as usize).min(v.len() - 1)];
        let levels = get("alev", 0).and_then(AbilValue::as_f64).map_or(base.0, |v| v as i32).max(1);
        let order = get("aord", 0).map(AbilValue::as_str).filter(|s| !s.is_empty()).unwrap_or_else(|| kind.order().to_owned());
        let missile_speed = get("amsp", 0).and_then(AbilValue::as_f64).map(|v| v as f32);
        let levels = (1..=levels)
            .map(|l| {
                let targets = get("atar", l).map(AbilValue::as_str).unwrap_or_else(|| base.7.to_owned());
                let buff = get("abuf", l).map(AbilValue::as_str).unwrap_or_else(|| base.8.to_owned());
                let buff = buff.split(',').next().unwrap_or("").trim().to_owned();
                let summon = get("Uin4", l)
                    .map(AbilValue::as_str)
                    .map(|text| text.trim().to_owned())
                    .filter(|text| text.len() == 4)
                    .map(|text| type_id(&text))
                    .unwrap_or(0);
                CastLevel {
                    data_a: num(fa, l, pick(base.1, l)),
                    data_b: if fb.is_empty() { 0.0 } else { num(fb, l, pick(base.2, l)) },
                    dur: num("adur", l, base.3),
                    hero_dur: num("ahdu", l, base.4),
                    cost: num("amcs", l, base.5),
                    range: num("aran", l, base.6),
                    targets: targets.split(',').map(|w| w.trim().to_owned()).filter(|w| !w.is_empty()).collect(),
                    buff: if buff.len() == 4 { type_id(&buff) } else { 0 },
                    area: num("aare", l, base.9),
                    impact_delay: num("Uin3", l, 0.0),
                    summon,
                }
            })
            .collect();
        out.insert(type_id(id), CastSpec { kind, order, missile_speed, levels });
    }
    out
}

/// FOUNDATION checkpoint 27: every `war3map.w3a` row on the `AEme` base (`crate::spell::MORPH_BASE`),
/// by ability id, as the layer's [`crate::spell::MorphSpec`].
///
/// The two forms are `Eme1@level`/`Emeu@level` (the object editor's "Data - Alternate Form Unit"/"Data
/// - Normal Form Unit" pair), the duration is `ahdu@level` ("Duration - Hero", 0 = until re-used),
/// the take-off hold is `adur@level` ("Duration - Normal": how long the unit stands before the swap,
/// not how long the morph lasts) and the cost is `amcs@level`. See the checkpoint-27 block in
/// `docs/engine-external-evidence.md`.
fn spell_morphs(abilities: &AbilTable) -> BTreeMap<i32, crate::spell::MorphSpec> {
    use crate::spell::{type_id, MorphLevel, MorphSpec, MORPH_BASE, MORPH_ORDER};
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        if original != MORPH_BASE {
            continue;
        }
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32, d: f32| get(f, l).and_then(AbilValue::as_f64).map_or(d, |v| v as f32);
        let level_count = get("alev", 0).and_then(AbilValue::as_f64).map_or(1, |v| v as i32).max(1);
        let order = get("aord", 0).map(AbilValue::as_str).filter(|s| !s.is_empty()).unwrap_or_else(|| MORPH_ORDER.to_owned());
        let levels = (1..=level_count)
            .map(|l| {
                // A form field is a four-character unit rawcode; anything else is 0 (no form) and the
                // layer refuses the cast rather than guessing a type.
                let form = |f: &str| {
                    get(f, l)
                        .map(AbilValue::as_str)
                        .map(|text| text.trim().to_owned())
                        .filter(|text| text.len() == 4)
                        .map(|text| type_id(&text))
                        .unwrap_or(0)
                };
                MorphLevel {
                    normal: form("Eme1"),
                    alternate: form("Emeu"),
                    duration: num("ahdu", l, 0.0),
                    take_off: num("adur", l, 0.0),
                    cost: num("amcs", l, 0.0),
                }
            })
            .collect();
        out.insert(type_id(id), MorphSpec { order, levels });
    }
    out
}

/// FOUNDATION checkpoint 27: the own `uabi` of every unit type an `AEme` row names, at level 1 -
/// what a unit of that type starts with (`spell::tests::sample_world` reads a type the same way).
/// A type the map's `war3map.w3u` does not define is left out, so a morph to it is unmodelled.
fn spell_morph_forms(units: &UnitFields, morphs: &BTreeMap<i32, crate::spell::MorphSpec>) -> BTreeMap<i32, BTreeMap<i32, i32>> {
    use crate::spell::{rawcode, type_id};
    let mut out: BTreeMap<i32, BTreeMap<i32, i32>> = BTreeMap::new();
    for spec in morphs.values() {
        for level in &spec.levels {
            for form in [level.normal, level.alternate] {
                if form == 0 || out.contains_key(&form) {
                    continue;
                }
                let Some(fields) = units.get(&rawcode(form)) else { continue };
                let Some(FieldValue::Str(text)) = fields.get("uabi") else { continue };
                let abilities = text
                    .split(',')
                    .map(str::trim)
                    .filter(|entry| !entry.is_empty())
                    .map(|entry| (type_id(entry), 1))
                    .collect();
                out.insert(form, abilities);
            }
        }
    }
    out
}

type DataSkillTables = (
    BTreeMap<String, Vec<DataHit>>,
    BTreeMap<String, Vec<DataAura>>,
    BTreeMap<String, Vec<(String, DataAuraExtent, f64)>>,
    BTreeMap<String, (i64, f64)>,
);

/// FOUNDATION checkpoint 31: every `war3map.w3a` `Absk` row (the engine's Berserk), by id.
///
/// Field ids are `bsk1` (movement speed), `bsk2` (attack speed) and `bsk3` (damage taken); the
/// vendored 1.31 JASS hints name all three (`ABILITY_RLF_MOVEMENT_SPEED_INCREASE_BSK1`,
/// `..._ATTACK_SPEED_INCREASE_BSK2`, `..._DAMAGE_TAKEN_INCREASE`), and the base row's numbers are
/// `AbilityData.slk` `Absk` `DataA1` 0.2, `DataB1` 0.5, `DataC1` 0.5 with `Dur1`/`HeroDur1` 12 and
/// `BuffID1` `Bbsk` (the public mirror `theQuazz/wc3-devkit@d1d0ba87` this repository already cites,
/// fetched 2026-11-16). A map row that leaves a field alone takes the base value; every map row
/// that can be cast here writes `bsk1` and `bsk2` itself, so the base pair is a fallback rather than
/// a live path.
fn spell_berserks(abilities: &AbilTable) -> BTreeMap<i32, crate::spell::BerserkSpec> {
    use crate::spell::{type_id, BerserkLevel, BerserkSpec, BERSERK_BASE, BERSERK_ORDER};
    // (levels, Dur, HeroDur, bsk1, bsk2, bsk3, BuffID)
    const BASE: (i32, f32, f32, f32, f32, f32, &str) = (1, 12.0, 12.0, 0.2, 0.5, 0.5, "Bbsk");
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        if original != BERSERK_BASE {
            continue;
        }
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32, d: f32| get(f, l).and_then(AbilValue::as_f64).map_or(d, |v| v as f32);
        let levels = get("alev", 0).and_then(AbilValue::as_f64).map_or(BASE.0, |v| v as i32).max(1);
        let order = get("aord", 0).map(AbilValue::as_str).filter(|s| !s.is_empty()).unwrap_or_else(|| BERSERK_ORDER.to_owned());
        let buff = get("abuf", 1)
            .map(AbilValue::as_str)
            .map(|text| text.split(',').next().unwrap_or("").trim().to_owned())
            .map(|text| if text.len() == 4 { type_id(&text) } else { 0 })
            .unwrap_or_else(|| type_id(BASE.6));
        let rows = (1..=levels)
            .map(|l| BerserkLevel {
                move_speed: num("bsk1", l, BASE.3),
                attack_speed: num("bsk2", l, BASE.4),
                damage_taken: num("bsk3", l, BASE.5),
                dur: num("adur", l, BASE.1),
                hero_dur: num("ahdu", l, BASE.2),
            })
            .collect();
        out.insert(type_id(id), BerserkSpec { order, buff, levels: rows });
    }
    out
}

/// FOUNDATION checkpoint 31: the `AOae` rows a script dummy may carry as an aura, by id.
///
/// The map builds its aura carriers out of `AOae` rows: a `h0F5` dummy at a point, an `AOae` row
/// written onto it, then a `UnitApplyTimedLife` (`:23556-:23558` `A0SK`, `:25216-:25218` `A0CH`,
/// `:20659-:20661` `A0IA`, `:35187-:35189` `A14Z`, `:12759-:12762` `A0GF`, `:55213-:55215` `A0BN`,
/// `:7766-:7768` `A06N`, `:64055-:64058` and `:64069-:64072` `A0GL`, `:23485-:23487` `A141`). What
/// such a row is, is `AOae` (Endurance Aura): `Oae1` movement speed, `Oae2` attack speed (the
/// wurstlang object-editing ref this repository already cites for the pair) and `aare` its area.
/// The map's carriers are all `Oae1`-negative rows targeting enemies (`atar` `air,enemies,ground`),
/// i.e. an area movement slow.
///
/// Admission is therefore narrow, and what it refuses stays refused rather than approximated:
///
/// * the base must be `AOae` - `AHad` (armour) and `ACac` (command) auras on a dummy stay
///   unmodelled, because the port has no per-dummy armour/damage area term;
/// * `Oae1` must be negative: a *buff* aura (`Oae2` positive, friends) would need the attack-speed
///   term the lane model does not carry;
/// * `Oae2` must be 0 (every admitted row writes it): its value is an attack-speed delta the port
///   cannot apply;
/// * `atar` must name `enemies` - a friendly aura is not this model.
///
/// The radius is `aare` at level 1, else the base row's `Area1` 900 (four of the map's carrier rows
/// leave `aare` alone). The buff id is `abuf`, else the base `BOae`.
fn spell_dummy_auras(abilities: &AbilTable) -> BTreeMap<i32, crate::spell::AuraSpec> {
    use crate::spell::{type_id, AuraSpec, AURA_BASE};
    const BASE_AREA: f32 = 900.0;
    const BASE_MOVE: f32 = 0.1;
    const BASE_BUFF: &str = "BOae";
    let mut out = BTreeMap::new();
    for (id, (original, fields)) in abilities {
        if original != AURA_BASE {
            continue;
        }
        let get = |f: &str, l: i32| fields.get(&(f.to_owned(), l));
        let num = |f: &str, l: i32, d: f32| get(f, l).and_then(AbilValue::as_f64).map_or(d, |v| v as f32);
        let move_speed = num("Oae1", 1, BASE_MOVE);
        let attack_speed = num("Oae2", 1, 0.0);
        if move_speed >= 0.0 || attack_speed != 0.0 {
            continue;
        }
        let targets = get("atar", 1).map(AbilValue::as_str).unwrap_or_default();
        if !targets.contains("enemies") {
            continue;
        }
        let buff = get("abuf", 1)
            .map(AbilValue::as_str)
            .map(|text| text.split(',').next().unwrap_or("").trim().to_owned())
            .map(|text| if text.len() == 4 { type_id(&text) } else { type_id(BASE_BUFF) })
            .unwrap_or_else(|| type_id(BASE_BUFF));
        out.insert(
            type_id(id),
            AuraSpec { radius: num("aare", 1, BASE_AREA), move_speed, attack_speed, buff },
        );
    }
    out
}

/// FOUNDATION checkpoint 34: dummy types whose kit carries only **stat-free** rows - type -> the
/// rows, at level 1.
///
/// The map's visual-effect dummies carry an `AId1` row (the stock "Item Defense Bonus" item skill,
/// CASC 3.0.1.24371 `AbilityData.slk` Y617: one level, `DataA1` the defense bonus) whose every
/// level's `Idef` is **0** and whose remaining fields are attachment art (`atat` the model path,
/// `ata0`/`ata1` the attachment points, `atac` the count). A row with no number in it does not
/// change the unit: its only effect field is the defense bonus, and that is the stock value. The
/// row exists to hang the art on the dummy, which is why the dummies carry it (`e0N6`'s `A106`
/// names `AZ-Ice-Zhendi3.mdx`, `e0EB`'s `A0X5` `YellowBolt.mdx`). A type whose kit is otherwise the
/// trivial pair (`Aloc`/`Avul`/`Amrf`) may be created with the rows recorded and read by nothing -
/// the same no-op reading the port's inert dummies get, with the art the port does not draw.
fn spell_noop_kits(
    units: &UnitFields,
    abilities: &AbilTable,
    parent_of: &dyn Fn(&str) -> Option<String>,
) -> BTreeMap<i32, Vec<i32>> {
    use crate::spell::type_id;
    let mut out = BTreeMap::new();
    for (raw, fields) in units {
        let Some(FieldValue::Str(uabi)) = fields.get("uabi") else { continue };
        let parent = parent_of(raw);
        let attacks_off = parent.as_deref().is_some_and(|p| match fields.get("uaen") {
            Some(FieldValue::Int(0)) => true,
            None => UNARMED_PARENTS.contains(&p),
            _ => false,
        });
        if !attacks_off {
            continue;
        }
        let mut kit = Vec::new();
        let mut rows = 0;
        let mut ok = true;
        for ability in uabi.split(',').map(str::trim) {
            match ability {
                "" | "Aloc" | "Avul" | "Amrf" => {}
                a => match abilities.get(a) {
                    Some((base, levels)) if base == "AId1" && levels.iter().all(|((field, _), value)| field != "Idef" || matches!(value, AbilValue::Int(0) | AbilValue::Real(0.0))) => {
                        kit.push(type_id(a));
                        rows += 1;
                    }
                    _ => ok = false,
                },
            }
        }
        if ok && rows > 0 {
            out.insert(type_id(raw), kit);
        }
    }
    out
}

/// FOUNDATION checkpoint 32: dummy types a handler may place even though their kit carries an
/// **order-only** active the port does not model (`crate::spell::ORDER_ONLY_BASES`): type -> the
/// rows, at level 1.
///
/// The map's `e01J` is the shape: `war3map.w3u` `uabi` `A0MN,A0TP,Aloc,Avul`, i.e. `A0MN` (an `AHtb`
/// storm bolt: `Htb1` 0 damage, `adur` 2.0/`ahdu` 1.0 stun) and `A0TP` (an `AUcs` carrion swarm:
/// `Ucs1` 6000 in `aare` 250, 1,050 long). Eight of the ten on-attack handlers that create it only
/// put it on the screen (`SetUnitScale`, `SetUnitFlyHeight`, `UnitApplyTimedLife`); `ioF` :55337 is
/// the one of them that orders it (`carrionswarm`, :55348).
///
/// A unit carrying an active does nothing until it is ordered - the shape checkpoint 31's `Amrf`
/// note already relies on - so the creation of one changes no number, and the *order* is what the
/// port must answer: every order for one of these rows is refused at the order arm instead of being
/// answered `false` (a cast the script would then believe had happened). Passive rows, and every
/// base outside [`crate::spell::ORDER_ONLY_BASES`], stay out of this table: an `AId1` armour bonus,
/// an `AIsx` attack-speed item or an `AHad` aura changes a number on creation.
fn spell_order_only_kits(
    units: &UnitFields,
    abilities: &AbilTable,
    casts: &BTreeMap<i32, crate::spell::CastSpec>,
    auras: &BTreeMap<i32, crate::spell::AuraSpec>,
    parent_of: &dyn Fn(&str) -> Option<String>,
) -> BTreeMap<i32, Vec<i32>> {
    use crate::spell::{type_id, ORDER_ONLY_BASES};
    let mut out = BTreeMap::new();
    for (raw, fields) in units {
        let Some(FieldValue::Str(uabi)) = fields.get("uabi") else { continue };
        let parent = parent_of(raw);
        let attacks_off = parent.as_deref().is_some_and(|p| match fields.get("uaen") {
            Some(FieldValue::Int(0)) => true,
            None => UNARMED_PARENTS.contains(&p),
            _ => false,
        });
        if !attacks_off {
            continue;
        }
        let mut kit = Vec::new();
        let mut ok = true;
        let mut order_only = false;
        for ability in uabi.split(',').map(str::trim) {
            match ability {
                "" | "Aloc" | "Avul" | "Amrf" => {}
                a if casts.contains_key(&type_id(a)) || auras.contains_key(&type_id(a)) => kit.push(type_id(a)),
                a if abilities.get(a).is_some_and(|(base, _)| ORDER_ONLY_BASES.iter().any(|pair| pair.0 == base.as_str())) => {
                    kit.push(type_id(a));
                    order_only = true;
                }
                _ => ok = false,
            }
        }
        if ok && order_only {
            out.insert(type_id(raw), kit);
        }
    }
    out
}

/// FOUNDATION checkpoint 32: the order string of every [`crate::spell::ORDER_ONLY_BASES`] row the
/// map defines, by ability id.
///
/// The row's own `aord` when it writes one, else the base's order (`thunderbolt` for `AHtb`,
/// `carrionswarm` for `AUcs`, both [`crate::spell::ORDER_ONLY_BASES`]'s second element). Only the
/// order name is taken: what the cast would do is exactly what the port refuses to model, so a name
/// this map cannot produce by either route stays out and the order keeps the ordinary `false`.
fn spell_order_only_rows(abilities: &AbilTable) -> BTreeMap<i32, String> {
    use crate::spell::{type_id, ORDER_ONLY_BASES};
    let mut out = BTreeMap::new();
    for (id, (base, rows)) in abilities {
        let Some((_, order)) = ORDER_ONLY_BASES.iter().find(|pair| pair.0 == base.as_str()) else { continue };
        let name = rows
            .get(&("aord".to_owned(), 0))
            .map(AbilValue::as_str)
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| (*order).to_owned());
        out.insert(type_id(id), name);
    }
    out
}

fn build_data_skills(units: &UnitFields, abilities: &AbilTable) -> DataSkillTables {
    let mut hits = BTreeMap::new();
    let mut auras = BTreeMap::new();
    let mut extents = BTreeMap::new();
    let mut multis: BTreeMap<String, (i64, f64)> = BTreeMap::new();
    for (raw, fields) in units {
        let abis = match fields.get("uabi") {
            Some(FieldValue::Str(text)) => text.clone(),
            Some(FieldValue::Int(value)) => value.to_string(),
            Some(FieldValue::Float(value)) => format!("{}", f64::from(*value)),
            None => String::new(),
        };
        let mut unit_hits = Vec::new();
        let mut unit_auras = Vec::new();
        let mut unit_extents = Vec::new();
        let mut unit_multis = Vec::new();
        for ability in abis.split(',').filter(|entry| !entry.is_empty()) {
            if let Some(hit) = data_hit(abilities, ability) {
                unit_hits.push(hit);
            }
            if let Some(aura) = data_aura(abilities, ability) {
                unit_auras.push(aura);
            }
            if let Some(extent) = data_aura_ext(abilities, ability) {
                unit_extents.push((ability.to_owned(), extent.0, extent.1));
            }
            if let Some(multi) = data_multi(abilities, ability) {
                unit_multis.push(multi);
            }
        }
        if !unit_hits.is_empty() {
            hits.insert(raw.clone(), unit_hits);
        }
        if !unit_auras.is_empty() {
            auras.insert(raw.clone(), unit_auras);
        }
        if !unit_extents.is_empty() {
            extents.insert(raw.clone(), unit_extents);
        }
        // Python's `max(mu, key=...)` returns the FIRST maximal row.
        let mut best: Option<(i64, f64)> = None;
        for candidate in unit_multis {
            if best.is_none_or(|current| candidate.0 > current.0) {
                best = Some(candidate);
            }
        }
        if let Some(best) = best {
            multis.insert(raw.clone(), best);
        }
    }
    (hits, auras, extents, multis)
}

fn data_hit(abilities: &AbilTable, ability: &str) -> Option<DataHit> {
    let (original, _) = abilities.get(ability)?;
    let (chance_field, mult_field, bonus_field) = match original.as_str() {
        "AHbh" => ("Hbh1", "Hbh2", "Hbh3"),
        "AOcr" => ("Ocr1", "Ocr2", "Ocr3"),
        _ => return None,
    };
    let chance = abil_value(abilities, ability, chance_field, 1)?.as_f64()?;
    let mult = abil_value(abilities, ability, mult_field, 1).and_then(AbilValue::as_f64);
    let bonus = abil_value(abilities, ability, bonus_field, 1).and_then(AbilValue::as_f64);
    if chance.is_nan() || (mult.unwrap_or(0.0) == 0.0 && bonus.unwrap_or(0.0) == 0.0) {
        return None;
    }
    Some(DataHit {
        chance: chance / 100.0,
        mult: if mult.is_some_and(|value| value > 1.0) {
            mult.unwrap()
        } else {
            1.0
        },
        bonus: bonus.unwrap_or(0.0),
    })
}

/// The armour delta an `AHad` aura applies at the carrier's current ability level.
fn aura_level_value(aura: &DataAura, level: u32) -> f64 {
    if aura.armor_levels.is_empty() {
        return aura.armor;
    }
    let index = (level as usize).saturating_sub(1).min(aura.armor_levels.len() - 1);
    aura.armor_levels[index]
}

fn data_aura(abilities: &AbilTable, ability: &str) -> Option<DataAura> {
    let (original, rows) = abilities.get(ability)?;
    if original != "AHad" {
        return None;
    }
    let mut armor_levels: Vec<f64> = Vec::new();
    let mut radius_levels: Vec<f64> = Vec::new();
    for level in 1..=MAX_ABILITY_LEVEL {
        let Some(value) = rows.get(&("Had1".to_owned(), level)) else {
            continue;
        };
        let Some(armor) = value.as_f64() else { continue };
        armor_levels.push(armor);
        radius_levels.push(
            rows.get(&("aare".to_owned(), level))
                .and_then(AbilValue::as_f64)
                .unwrap_or(0.0),
        );
    }
    let armor = *armor_levels.first()?;
    if armor >= 0.0 || !data_aura_targets_enemies(abilities, ability) {
        return None;
    }
    let radius = *radius_levels.first().unwrap_or(&0.0);
    Some(DataAura {
        ability: ability.to_owned(),
        armor,
        radius,
        armor_levels,
        radius_levels,
    })
}

fn data_aura_targets_enemies(abilities: &AbilTable, ability: &str) -> bool {
    let Some((_, rows)) = abilities.get(ability) else {
        return false;
    };
    (1..=MAX_ABILITY_LEVEL).any(|level| {
        rows.get(&("atar".to_owned(), level))
            .map(AbilValue::as_str)
            .is_some_and(|target| target.contains("enemies"))
    })
}

/// `AOae` / `ACac` rows: the deltas [`DataAura`] has no field for. `AHad` rows stay in
/// [`data_aura`], which keeps the armour-only table the compat armour sum reads byte-identical.
fn data_aura_ext(abilities: &AbilTable, ability: &str) -> Option<(DataAuraExtent, f64)> {
    let (original, _) = abilities.get(ability)?;
    if original != "AOae" && original != "ACac" {
        return None;
    }
    let attack_speed = abil_value(abilities, ability, "Oae2", 1)
        .and_then(AbilValue::as_f64)
        .unwrap_or(0.0);
    let movement_speed = abil_value(abilities, ability, "Oae1", 1)
        .and_then(AbilValue::as_f64)
        .unwrap_or(0.0);
    let damage_taken = abil_value(abilities, ability, "Cac1", 1)
        .and_then(AbilValue::as_f64)
        .unwrap_or(0.0);
    if attack_speed == 0.0 && movement_speed == 0.0 && damage_taken == 0.0 {
        return None;
    }
    // A negative delta is a debuff, so the row must target enemies. The buffs target allies
    // (`player` / `friend` in `atar`), which is why A0KT and A0KR carry no `enemies`.
    let debuff = attack_speed < 0.0 || movement_speed < 0.0 || damage_taken < 0.0;
    let target = abil_value(abilities, ability, "atar", 1)
        .map(AbilValue::as_str)
        .unwrap_or_default();
    if debuff && !target.contains("enemies") {
        return None;
    }
    let radius = abil_value(abilities, ability, "aare", 1)
        .and_then(AbilValue::as_f64)
        .unwrap_or(0.0);
    Some((
        DataAuraExtent {
            movement_speed,
            attack_speed,
            damage_taken,
        },
        radius,
    ))
}

fn data_multi(abilities: &AbilTable, ability: &str) -> Option<(i64, f64)> {
    let (original, _) = abilities.get(ability)?;
    if original != "Aroc" {
        return None;
    }
    let targets = abil_value(abilities, ability, "Efk3", 1)?.as_f64()? as i64;
    let radius = abil_value(abilities, ability, "aare", 1)?.as_f64()?;
    if targets <= 0 || radius <= 0.0 {
        return None;
    }
    Some((targets, radius))
}

// ---------------------------------------------------------------------------
// Episode types
// ---------------------------------------------------------------------------

/// Fixed inputs for one episode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpisodeConfig {
    pub difficulty: Difficulty,
    /// Seed handed to the Python RNG and the shared-OI derivation.
    pub seed: u64,
    pub max_rounds: u32,
    /// Fidelity profile name: `compat` (golden) or `autonomous`.
    pub profile: String,
    /// Control mode name: `legacy` (auto research/shop) or `policy`.
    pub control_mode: String,
    /// Internal tick seconds (0.1 in the golden).
    pub dt: f64,
    /// `round` or `event`.
    pub step_mode: String,
    /// `off` or `isekai`.
    pub mode: String,
    pub auto_research: bool,
    pub auto_shop: bool,
    pub story_track: String,
    /// `off` or `cited-air`: the only hidden track is the cited air raid (`env::hidden`).
    pub hidden_track: String,
    pub armor_track: String,
    pub trait_effect_track: String,
    pub wisp_track: String,
    /// Offer the map's per-unit A0BB sale (`recycle:<uid>`) in the autonomous mask.
    ///
    /// `ordr/episode.py:604-608` keeps the mechanic modelled but does not sell: on easy seeds
    /// 1000-1011 selling measured 5/12 wins at mean 37.92 rounds against 12/12 at mean 41.0
    /// with selling off, because the sold ship is often part of the plan target. The flag
    /// defaults to false and mirrors `SELL_SHIPS = False`; turning it on reproduces the oracle's
    /// measured regression. The compat profile is unaffected (its bare `recycle` row is pinned
    /// by the goldens).
    #[serde(default)]
    pub sell_units: bool,
    /// Offer the movement-only `attack`/`patrol`/`smart` order tokens in the autonomous mask.
    ///
    /// The map issues only `attack` (`:22145`) and `stop` (`:5204`) itself, and the oracle catalog
    /// records `attack/patrol/smart` as not exposed as actions (`ordr/action_audit.py:224`). Twelve
    /// armed slots dilute `advance` - the single action that advances a round - so they are
    /// withheld by default the way `sell_units` mirrors the oracle `SELL_SHIPS = False`. The IDs
    /// and `episode::issue_army_order` stay modelled and reachable when this is set.
    #[serde(default)]
    pub order_actions: bool,
    /// Replay the Python oracle's known deviations instead of the map: the 32 s non-boss round
    /// clock (`ordr/rules.py`; the map's `Gv` is 35 s until round 50, :639/:19881) and the boss
    /// timeout staying a report flag rather than a loss (`BOSS_TIMEOUT_DEFEAT = False` in the
    /// oracle; the map eliminates at :31503-:31515). Only `EpisodeConfig::golden` sets this.
    ///
    /// Deliberately **not serialised**: no persisted config, snapshot or checkpoint can carry the
    /// compat switch into a training or eval run. Deserialising any state yields the map rules.
    #[serde(skip)]
    pub oracle_compat: bool,
    /// Add potential-based shaping to the step reward, leaving the map's win/loss judgement untouched.
    ///
    /// The map's own reward is terminal-only: `env.rs:3430-3438` returns +/-1 on the transition and
    /// `0.0` on every other step. With no non-terminal signal every episode in a batch that contains
    /// no win has all-equal returns, so `reinforce.rs:328-336` returns before touching a weight
    /// (`no_return_variation = true`). Shaping supplies the missing gradient without inventing a
    /// strategy: the potential is derived from map data only (see `shape_potential`), and with a
    /// discount of 1 the telescoping sum leaves the return of any episode exactly equal to its
    /// terminal reward plus `phi(s_0) - phi(s_T)`, so the optimal policy is unchanged
    /// (Ng, Harada & Russell 1999, potential-based shaping).
    ///
    /// Off by default: every golden, eval and checkpoint that predates it keeps byte-identical
    /// rewards.
    #[serde(default)]
    pub shaping: bool,
}

impl Default for EpisodeConfig {
    fn default() -> Self {
        Self {
            difficulty: Difficulty::Easy,
            seed: 1,
            max_rounds: 50,
            profile: "autonomous".to_owned(),
            control_mode: "policy".to_owned(),
            dt: 0.1,
            step_mode: "round".to_owned(),
            mode: "off".to_owned(),
            auto_research: false,
            auto_shop: false,
            story_track: "off".to_owned(),
            hidden_track: "off".to_owned(),
            armor_track: "on".to_owned(),
            trait_effect_track: "verified".to_owned(),
            wisp_track: "held".to_owned(),
            sell_units: false,
            order_actions: false,
            oracle_compat: false,
            shaping: false,
        }
    }
}

impl EpisodeConfig {
    /// `ordr/env.py:94-103`: the autonomous profile's contract is enforced, not assumed.
    ///
    /// The oracle raises on each of these; a config that violates the contract would silently run
    /// map-side automation the policy is supposed to perform itself.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.profile != "compat" && self.profile != "autonomous" {
            return Err(ConfigError::UnknownProfile(self.profile.clone()));
        }
        if self.profile == "autonomous" {
            if self.control_mode != "policy" || self.auto_research || self.auto_shop {
                return Err(ConfigError::AutonomousNeedsPolicy);
            }
            if self.wisp_track != "held" {
                return Err(ConfigError::AutonomousNeedsHeldWisps(
                    self.wisp_track.clone(),
                ));
            }
        }
        Ok(())
    }

    /// The golden layer3 configuration: EASY, compat, legacy, round, mode off, dt 0.1.
    pub fn golden(seed: u64) -> Self {
        Self {
            difficulty: Difficulty::Easy,
            seed,
            max_rounds: 41,
            profile: "compat".to_owned(),
            control_mode: "legacy".to_owned(),
            dt: 0.1,
            step_mode: "round".to_owned(),
            mode: "off".to_owned(),
            auto_research: true,
            auto_shop: true,
            story_track: "off".to_owned(),
            hidden_track: "off".to_owned(),
            armor_track: "on".to_owned(),
            trait_effect_track: "verified".to_owned(),
            wisp_track: "auto-open".to_owned(),
            // The oracle does not sell (`ordr/episode.py:604-608` `SELL_SHIPS = False`); the
            // compat profile never emits per-uid recycle rows anyway.
            sell_units: false,
            order_actions: false,
            // Layer 3 was generated by the Python oracle, whose clock and boss handling carry the
            // two known deviations above. The replay stays byte-exact only under those rules.
            oracle_compat: true,
            // Goldens pin the map's terminal-only reward; shaping would change every recorded
            // reward and break the byte-exact replay.
            shaping: false,
        }
    }

    /// The round length in seconds for this configuration: the map rule (§[`round_seconds`]) by
    /// default, the oracle's 32 s clock under `oracle_compat`.
    pub fn round_seconds(&self, round: u32) -> u32 {
        if self.oracle_compat {
            oracle_round_seconds(round)
        } else {
            round_seconds(round)
        }
    }
}

/// A config the oracle would refuse at `env.reset` time (`ordr/env.py:94-103`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("profile must be one of {{compat, autonomous}}, got {0:?}")]
    UnknownProfile(String),
    #[error(
        "profile='autonomous' requires control_mode='policy' with auto_research/auto_shop off"
    )]
    AutonomousNeedsPolicy,
    #[error("profile='autonomous' requires wisp_track='held' (no env wisp opening), got {0:?}")]
    AutonomousNeedsHeldWisps(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EpisodeStatus {
    Running,
    Cleared,
    Lost,
}

/// One live `o3o` (`:62346-:62399`) instance: the `A11Y` caster, its phase machine and the game
/// time of its next timer expiry. `U6o` sets `Hk` to the caster (:29503) and runs `o3o` at once
/// (:29504); phase 0 arms the first expiry `.03` later (`NdF(as,.03)` :62354).
#[derive(Debug, Clone, PartialEq)]
pub struct A11yCaster {
    pub uid: UnitId,
    pub pulse: crate::traits::A11yPulse,
    pub due: f64,
}

/// `NdF(as,.03)` :62354.
pub const A11Y_FIRST_DELAY: f64 = 0.03;
/// `tdF(as,.05,2)` :62387: phase 1 re-arms phase 2.
pub const A11Y_AFTER_PHASE_ONE: f64 = 0.05;
/// `tdF(as,.15,1)` :62396: phase 2 re-arms phase 1.
pub const A11Y_AFTER_PHASE_TWO: f64 = 0.15;

/// `Absk` base `DataC1` (damage taken increase): CASC 3.0.1.24371 `Units/AbilityData.slk`, 0.5 in
/// `_Balance/Custom_V0` and `_Balance/Custom_V1` (the base `War3.w3mod` layer has 0.4; the later
/// layer wins, as for [`crate::unit::BASE_WEAPON_ROWS`]). `war3map.w3a` `A11Z` (`Absk`) writes
/// `bsk1`/`bsk2` = 0 but no `bsk3`, so the base value stands. FOUNDATION checkpoint 14-D.
pub const A11Z_DAMAGE_TAKEN: f64 = 0.5;

/// FOUNDATION checkpoint 14-D: the `o3o` phase effects on one lane body (`F3o` :11173 admits a body
/// with `A04M` level 41+ whose turn speed is not `.49`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct A11yMarks {
    /// `B07S` expiry on the game clock: `N3o` (:20994-:21014) adds `A11Z` and orders `berserk`
    /// (`A11Z` `adur` 300, buff `B07S`); while it lasts the body takes `1 + A11Z_DAMAGE_TAKEN`.
    pub berserk_until: f64,
    /// Stun expiry: `A3o` (:4629-:4639) has `D6o`'s `h04V` cast `firebolt` (`A0VF`, `Awfb`,
    /// `Htb1` 0 damage, `adur` 500, `aran`/`amsp` 99999) on a `B07S` body; a stunned body
    /// does not walk.
    pub stunned_until: f64,
    /// `SetUnitTurnSpeed(W3o,.49)` (:4636), which `F3o` then excludes.
    pub turn_locked: bool,
}

impl A11yMarks {
    /// The `B07S` damage-taken factor at game time `now`.
    pub fn damage_taken(&self, now: f64) -> f64 {
        if self.berserk_until > now {
            1.0 + A11Z_DAMAGE_TAKEN
        } else {
            1.0
        }
    }

    pub fn stunned(&self, now: f64) -> bool {
        self.stunned_until > now
    }
}

/// One line unit: `[hp, armor, speed, position, boss_raw]` plus the stamped A11S/A9A1 levels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaneRow {
    pub hp: f64,
    pub armor: f64,
    pub speed: i64,
    pub position: f64,
    pub boss_raw: Option<String>,
    pub a11s: i64,
    pub a9a1: u8,
    /// `A04M` level (`AId1`, `Idef@L` = -(L-1), `war3map.w3a`): the armour-break stack `LEt`
    /// (`:5994-:5999`) writes. FOUNDATION checkpoint 12: the `A11Y` blast (`I3o` `:15486`) is the
    /// port's only writer. Runtime-only, so the serialised fingerprint does not move.
    #[serde(skip, default)]
    pub a04m: u32,
    /// FOUNDATION checkpoint 14-D: `B07S`, the `firebolt` stun and the `.49` turn lock.
    #[serde(skip, default)]
    pub a11y: A11yMarks,
    /// FOUNDATION checkpoint 15: the spawn `hp`, read by the spell layer as
    /// `UNIT_STATE_MAX_LIFE`. 0 on rows built outside the spawn path (tests), which then read
    /// their current `hp`.
    #[serde(skip, default)]
    pub max_hp: f64,
    /// Stable spawn id (1-based; 0 = a hand-built row): the spell layer keys a lane body's VM
    /// handle by it, so a timer started on one row never lands on a row that shifted into its index.
    #[serde(skip, default)]
    pub sid: u64,
}

/// One live 미션 purchase: the two map timers `YZo` arms (`:8611-:8612`) and the row they watch.
///
/// `sid` is the [`LaneRow::sid`] of the boss `YZo` creates, so the row can be found after the combat
/// loop has shifted the line (a dead boss is simply absent). `deadline` is `YZo`'s one-shot `Gg`
/// timer and `next_tick` the next due 0.5 s `mg` callback; both are absolute game times.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MissionRun {
    pub ticket: String,
    pub boss: String,
    pub sid: u64,
    pub deadline: f64,
    pub next_tick: f64,
}

/// Combat counters `finish()` writes back into the environment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombatOutcome {
    pub deaths: i64,
    pub lost: bool,
    pub boss_timeout: bool,
    pub max_count: i64,
    pub high: i64,
    pub high_t: f64,
    pub high_won: i64,
    pub cheap: i64,
    pub cheap_t: f64,
    pub graduated: bool,
    pub have_r00h: bool,
    pub researched: i64,
}

/// `helper_kc.KC[p]`: the h08A helper's overlay state (never an army unit).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KcState {
    pub levels: BTreeMap<String, u32>,
    pub added: BTreeSet<String>,
    pub removed: BTreeSet<String>,
    /// `GetUnitState(KC[p], UNIT_STATE_MANA)` (`:22164`): a live real on the map's helper unit, so a
    /// cast must spend it. `amcs` is engine-side, so the spend is modelled here.
    pub mana: f64,
}

/// `war3map.w3u` h08A `umpm=10000`: the 도움소's mana pool. `:22164` adds `sro` to the live value and
/// only clamps the grant (`:22162` `if sro>$64 then`), so the pool is the engine's.
pub const H08A_MANA_POOL: f64 = 10_000.0;

impl Default for KcState {
    /// `war3map.w3u` h08A `uabi=A07W,A07T,A07X,A0BZ,A082,A07Z,A07U,A07V,A0BY,A081,Avul` at level 1:
    /// the 도움소 starts holding every ability, so `levels` is populated rather than empty. Without
    /// this the CPo branches would write to keys nothing ever read.
    fn default() -> Self {
        Self {
            levels: H08A_ABILITIES
                .iter()
                .map(|raw| ((*raw).to_owned(), 1u32))
                .collect(),
            added: BTreeSet::new(),
            removed: BTreeSet::new(),
            mana: 0.0,
        }
    }
}

/// `war3map.w3u` h08A `uabi=A07W,A07T,A07X,A0BZ,A082,A07Z,A07U,A07V,A0BY,A081,Avul` at level 1:
/// the 도움소 starts holding these. `A095` and `A0UY` are NOT here: the CPo:1 branch grants them
/// (`:5524` `UnitAddAbility(KC[OPo],$41303935)` and `:5525` `$41305559`), and CPo:3 removes
/// `A0BZ`/`A0BY`/`A07X`/`A07T`/`A07U` (`:5550-:5554`).
pub const H08A_ABILITIES: &[&str] = &[
    "A07W", "A07T", "A07X", "A0BZ", "A082", "A07Z", "A07U", "A07V", "A0BY", "A081", "Avul",
];

/// `:5519-:5525`: the CPo:1 (최대출력) branch, decoded from the rawcodes. `:5519` raises `$4130425a`
/// (`A0BZ`), `:5520` `$41304259` (`A0BY`), `:5521` `$41303758` (`A07X`), `:5522` `$41303757` (`A07W`)
/// to level 2; `:5523` removes `$41303754` (`A07T`); `:5524` adds `$41303935` (`A095`); `:5525` adds
/// `$41305559` (`A0UY`).
pub const CPO1_LEVEL_TWO: &[&str] = &["A0BZ", "A0BY", "A07X", "A07W"];
/// `:5523` `UnitRemoveAbility(KC[OPo],$41303754)` = `A07T`.
pub const CPO1_REMOVES: &[&str] = &["A07T"];
/// `:5524-:5525`: `$41303935`=`A095` and `$41305559`=`A0UY` are added by this branch only.
pub const CPO1_ADDS: &[&str] = &["A095", "A0UY"];
/// `:5550-:5554`: the CPo:3 (역발상) branch removes the CPo:1 nuke set, keeping the cheap casts.
pub const CPO3_REMOVES: &[&str] = &["A0BZ", "A0BY", "A07X", "A07T", "A07U"];

/// `episode.HIDDEN_TARGETS`: (name, hp, armor, reward, deadline).
///
/// Every `hp` below is verified against the map's own `war3map.w3u` `uhpm` field at the cited rawcode:
/// `n00E` 360000, `n00F` 1000000, `n00G` 1200000, `o02N` 36000000, `o01N` 6500000, `o02R`/`o02Q`/`o02M`
/// 33700000, `n00C` 140000000, `n002` 255150. `door` 300000000, `bell` 6500000 and `ghosts` 10000
/// are destructables instead, verified against `war3map.w3b` `bhps` (`B004` 300000000, `B005`
/// 6500000, `B008` 10000) by `hidden::the_destructable_lives_match_w3b_bhps`.
pub const HIDDEN_TARGETS: &[(&str, f64, f64, &str, Option<u32>)] = &[
    ("creep1", 360000.0, 27.0, "creep1", None),
    ("creep2", 1000000.0, 125.0, "creep2", None),
    ("creep3", 1200000.0, 150.0, "creep3", None),
    ("seaking", 36000000.0, 141.0, "seaking", None),
    ("bell", 6500000.0, 0.0, "bell", None),
    ("door", 300000000.0, 0.0, "door", None),
    ("ghosts", 10000.0, 0.0, "ghosts", None),
    ("alabasta", 255150.0, 29.0, "alabasta", Some(9)),
    ("dressrosa", 140000000.0, 210.0, "dressrosa", Some(30)),
    ("admiral", 33700000.0, 140.0, "admiral", None),
];

/// `episode.ITEM_POOL_NORMAL` / `ITEM_POOL_UNIQUE` (myo pools).
pub const ITEM_POOL_NORMAL: [&str; 12] = [
    "AI04", "AI05", "AI06", "AI07", "AI08", "AI09", "AI10", "AI11", "AI12", "AI13", "AI14", "AI15",
];
pub const ITEM_POOL_UNIQUE: [&str; 10] = [
    "AI00", "AI01", "AI02", "AI03", "AI16", "AI17", "AI18", "AI19", "AI20", "AI21",
];

/// One player-issued order family the autonomous profile exposes. The engine IDs live in
/// `ordr/orders.py` (jassdoc `common.j`): `attack` 851983 is a target order, `patrol` 851990 and
/// `smart` 851971 are point/target orders. The map itself issues attack (`:22145`) and stop
/// (`:5204`) but has no patrol or smart issue site, so this is a player-order surface only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderKind {
    Attack,
    Patrol,
    Smart,
}

/// One army-wide move order. Only the movement component is modelled: a straight polyline from
/// the army station to the requested world point, walked at the slowest mobile unit's `umvs`.
/// Combat/acquisition, the patrol return leg and smart's contextual target are not modelled.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArmyOrder {
    pub kind: OrderKind,
    pub destination: (f64, f64),
    /// Current position first, then the remaining waypoints (`ordr/world.py::advance_along`).
    pub points: Vec<(f64, f64)>,
}

/// Result of [`advance_along`]: the new position, the remaining polyline (current position first)
/// and the points reached.
pub type AdvanceTrace = ((f64, f64), Vec<(f64, f64)>, Vec<(f64, f64)>);

/// `ordr/world.py::advance_along`: walk `dist` along `points` (whose first element is the current
/// position) and return the new position, the remaining polyline and the points reached.
pub fn advance_along(xy: (f64, f64), points: &[(f64, f64)], mut dist_left: f64) -> AdvanceTrace {
    let mut cur = xy;
    let mut rest: Vec<(f64, f64)> = points.iter().copied().skip(1).collect();
    let mut visited = Vec::new();
    while !rest.is_empty() && dist_left > 0.0 {
        let next = rest[0];
        let d = dist(cur, next);
        if d <= dist_left {
            dist_left -= d;
            cur = next;
            rest.remove(0);
            visited.push(cur);
        } else {
            let t = dist_left / d;
            cur = (cur.0 + (next.0 - cur.0) * t, cur.1 + (next.1 - cur.1) * t);
            dist_left = 0.0;
            visited.push(cur);
        }
    }
    let rest: Vec<(f64, f64)> = std::iter::once(cur).chain(rest).collect();
    (cur, rest, visited)
}

/// Mutable episode state. `map` is process-wide, immutable data and is not serialised.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpisodeState {
    pub config: EpisodeConfig,
    pub round: u32,
    pub gold: i32,
    pub lumber: i32,
    pub chct: i64,
    pub population: u32,
    pub status: EpisodeStatus,
    /// Raw shared-OI state, mirroring the LCG inside `shared`.
    pub oi: i32,
    pub army: Army,
    /// Army station for the player-issued order tokens. The port has no per-unit traced creation
    /// coordinate, so `attack`/`patrol`/`smart` move this one anchor: it starts at `Dc`'s centre
    /// (`:81241` `set Dc=Rect(-5024.,5600.,-4896.,5664.)`, the player-0 line spawn) and walks
    /// straight lines at the slowest mobile `umvs`. Not serialised: no golden snapshot carries it.
    #[serde(skip)]
    pub army_xy: (f64, f64),
    /// Live army-wide order, or `None` while the army holds station.
    #[serde(skip)]
    pub army_order: Option<ArmyOrder>,
    /// `phi(s)` of the state as the previous step left it, for potential-based shaping.
    ///
    /// `None` means "no previous potential", which is the reset state and the state carried by any
    /// deserialised snapshot; the first shaped step then reports the full `phi(s) - phi(s_0)` change
    /// rather than losing it. Not serialised: shaping is a training signal, never part of the map
    /// state, and a golden snapshot must not depend on whether shaping was on.
    #[serde(skip)]
    pub shape_previous: Option<f32>,
    #[serde(skip, default = "default_map")]
    pub map: &'static MapData,
    pub rng: PyRandom,
    #[serde(skip, default = "default_shared")]
    pub shared: SharedOi,
    pub line: Vec<LaneRow>,
    /// `qp[p]`: the end-of-round-65 snapshot of the line count (`set qp[t0o]=iv[t0o]`, :62332),
    /// written only when the round becomes 66. Below that it keeps the reset default 0, which is
    /// also the value the oracle reads on Easy/Normal (`env.py` `self.qp`), so both agree.
    #[serde(default)]
    pub qp: i64,
    /// Remaining death credits - NOT deaths suffered. Initialised to 20 (`set wp[Aoo]=20`, :57267);
    /// `n0o` spends one credit per over-cap 0.5 s evaluation (:29318) and loses at zero
    /// (:29319-:29322). The Python observation key is also named `deaths` while carrying this
    /// remaining count (`env.py:500`), and `golden.json` snapshots it, so the value must stay.
    pub deaths: i64,
    /// Credits actually spent, independent of [`EpisodeState::deaths`]. One increment per over-cap
    /// evaluation that spends a credit (`:29318`); the round-50 `set wp[u0o]=0` reset (:19859)
    /// rewinds `deaths` but never this counter, so `deaths_suffered()` stays correct.
    #[serde(default)]
    pub deaths_lost: i64,
    /// Story-destruction counter `rv` (`integer rv=0`, :640), compared at the round-35 deadline
    /// (:62255/:62267/:62279/:62291). Incremented by the stage-spawn bodies (:34059, :4178,
    /// :28094, :61322, :51212, :33487, :74390, :31776, :55377, :34075, :31807, :49825, :7518)
    /// and by the n00B completion `U2F` (:29454).
    #[serde(default)]
    pub story_rv: i64,
    /// Live stage index 0..=13; 14 means no story body. Stage 13 is the Egghead (`n009`), which
    /// only exists on God/Nightmare after the 120 s `O2F` timer (`:22351-:22359`).
    #[serde(default = "story_done")]
    pub story_stage: i64,
    #[serde(default)]
    pub story_hp: f64,
    /// Damage credited to the live body this stage, before `A04Q`: the map's per-player
    /// `wY`/`LM`/`te` accumulation and `b7F` clamp. The completion payout uses it for the
    /// contribution threshold (`story.rs::threshold_sm`, `v5F` :7612-:7617). It resets on every
    /// spawn; overkill is clamped in [`crate::story`] just like `story_stage_dmg0`.
    #[serde(default)]
    pub story_credit: f64,
    #[serde(default)]
    pub story_armor: f64,
    /// `13` while waiting for the Egghead spawn (`O2F`), `-1` otherwise.
    #[serde(default = "story_pending_none")]
    pub story_pending: i64,
    /// Game time of the 120 s Egghead appearance (`:29474` `TimerStart(ug[E2F],120.,false,rCt)`).
    #[serde(default)]
    pub story_egghead_at: Option<f64>,
    /// Game time of the 240 s Egghead kill deadline (`:38676` `TimerStart(uY,240.,false,uCt)`).
    #[serde(default)]
    pub story_egghead_deadline: Option<f64>,
    /// Seconds the army has spent walking to the stage (`ctx.story_travel`,
    /// `ordr/episode.py:2186`). Charged while a body is alive and the track is `cited-route`; reset
    /// to `0.0` on every completion (`ordr/episode.py:2362`, `:2449`). The own-tick accumulator is
    /// the oracle's single context-wide float, so it survives the round boundary.
    #[serde(default)]
    pub story_travel: f64,
    pub lost: bool,
    pub boss_timeout: bool,
    /// Boss HP left standing when a boss round ended in a timeout, `None` otherwise. Diagnostics
    /// only: it separates "the army never reached the boss" (residue is the full bar) from "the army
    /// shorted the kill by a little" (residue is small), which the `boss_timeout` flag alone cannot.
    pub boss_hp_left: Option<f64>,
    /// The boss's full health bar for the round that timed out; `0.0` when no boss stood.
    pub boss_max_hp: f64,
    pub max_count: i64,
    pub procs: i64,
    pub researched: i64,
    pub fusions: i64,
    pub fuses_this_round: i64,
    pub high: i64,
    pub high_t: f64,
    pub high_won: i64,
    pub cheap: i64,
    pub cheap_t: f64,
    pub graduated: bool,
    pub have_r00h: bool,
    #[serde(skip)]
    pub levels: LevelState,
    pub a11s_level: i64,
    pub counts: BTreeMap<String, i64>,
    pub picks: i64,
    pub pending_wisps: i64,
    pub stock_supply: i64,
    pub h0ax_stock: i64,
    pub h0al_stock: i64,
    pub wood_stock: i32,
    pub select_wisps: i32,
    pub held_wisps: i64,
    pub evolution_wisps: i64,
    /// `JQ[Vdt]` / `UQ[Vdt]` / `CQ[Vdt]` and the 0.02 s timer slot, one entry per `Vdt` (`ddt`
    /// `:49370-:49407`). `Vdt = A9A1 level - 1` (`:49371`, `:49377`); the tag is stamped at creation.
    pub evolution: [EvolutionLane; EVOLUTION_LANES],
    pub game_time: f64,
    pub gamble_fails: i64,
    pub gamble_fail_done: bool,
    pub high_gamble_fails: i64,
    pub high_fail_done: bool,
    pub mid_gamble_fails: i64,
    pub mid_fail_done: bool,
    pub missions_done: i64,
    pub today_only_done: bool,
    pub fast_unique_done: bool,
    pub rare_reroll_charges: i64,
    pub wildcard_charges: i64,
    pub dig_stack: i64,
    pub search_unlocked: bool,
    pub search_ready_round: u32,
    pub search_bonus: i64,
    pub item_dmg: f64,
    pub item_as: f64,
    /// Item-granted auras (dig AI03); inserted before army auras like Python.
    pub item_auras: Vec<DataAura>,
    /// `AOae` / `ACac` grants ([`DataAuraExtent`]) with their ability id and radius, from the One
    /// Piece box. Kept apart from `item_auras` so [`DataAura`] stays the 3-field literal `env.rs`
    /// builds; the autonomous combat model reads it, nothing in the compat path does.
    #[serde(skip)]
    pub item_aura_extents: Vec<(String, DataAuraExtent, f64)>,
    /// Units currently detached into a hidden mission (skip lane attacks).
    pub hidden_air_raid: BTreeSet<UnitId>,
    /// Live combat engine in event step mode.
    #[serde(skip)]
    pub rc: Option<Box<RoundCombat>>,
    pub line_gold_mult: f64,
    /// `res['ifct_lv']`: only recipes with an IFCT row advance it.
    pub ifct_lv: i64,
    pub navigation: Option<String>,
    pub pv: i64,
    pub vv: i64,
    pub top_tier: i64,
    pub top_tier_ability_level: i64,
    pub ww_ability_levels: BTreeMap<String, i64>,
    /// `Yp[p]` I009 charges; `None` means PPo:3 has not been chosen.
    pub kompu: Option<i64>,
    pub exchange_used: BTreeSet<String>,
    pub locked_shops: BTreeSet<String>,
    pub h0aw_tickets: i64,
    pub isekai_bx: i64,
    pub isekai_rolls: i64,
    pub isekai_successes: i64,
    pub unique_dig_stack: i64,
    /// Unique-pool item acquisitions for the Q000 고고학자 quest, per player. The map's
    /// `integer array hv` (`:633`) is written only on a unique-pool grant (`:15254`, `:23239`,
    /// `:30921`, `:56185`); the normal-pool branch writes the separate array `jv` (`:56176`).
    #[serde(skip)]
    pub hv: [u32; 4],
    /// The Q000 quest is open for this player (`:64634` tests the quest flag).
    #[serde(skip)]
    pub archaeologist_assigned: [bool; 4],
    /// The Q000 payout already ran (`:64639` sets the done flag so `:64637` pays once).
    #[serde(skip)]
    pub archaeologist_done: [bool; 4],
    /// `up[p]` treasure maps left, initialised to 5 (`:57281` `set up[Aoo]=5`); `o9F` is its only
    /// writer (`:62563`).
    #[serde(skip)]
    pub treasure_maps: [i64; 4],
    /// `Iv[p]` line-zone magic-resistance points (`set Iv[Aoo]=26` `:57268`, `o9F` adds 10 at the
    /// One Piece branch `:62574`). Tracked but unobserved: the port has no magic-resistance
    /// input, so nothing reads it. Skipped from the serialised fingerprint.
    #[serde(skip)]
    pub iv: [i64; 4],
    /// `pN[player]` / `AN[player*500+i]` (`:72413`, `Vvo :15160-15176`): the unique item pool, one
    /// entry consumed by every `unique_dig` use. Empty means the cast pays nothing (`:30911`).
    pub unique_pool: Vec<String>,
    /// FOOD_USED / 특성포인트.
    pub traits: i64,
    /// `Nv[p]` (`WxF` :32674 / `nmo` :62058 write 1; `Teo` :28787 writes 2). Only the Nv-gated
    /// ET02 recipe reads it, and only the Nv traits write it.
    #[serde(default)]
    pub nv: i64,
    /// `SetPlayerAbilityAvailable(p,ability,false)` writes (`WxF` :32677 disables `A186` for the
    /// whole player, unlike the per-unit `removed` list).
    #[serde(default)]
    pub player_disabled_abilities: BTreeSet<String>,
    pub wildcards: i64,
    pub fusion_counters: BTreeMap<String, i64>,
    pub kc: KcState,
    pub techs: BTreeSet<String>,
    pub held_e017: i64,
    pub held_e019: i64,
    pub held_e016: i64,
    pub held_e015: i64,
    pub held_e01a: i64,
    pub quests: BTreeMap<String, String>,
    pub quests_done: i64,
    pub quest_log: Vec<String>,
    pub hidden_hp: BTreeMap<String, f64>,
    pub hidden_done: BTreeSet<String>,
    /// `UO` (`:682`): the shared-mission counter the eight achievement bodies increment. Each
    /// body is `if UO>=7 then UO+=1; call iEt() else UO+=1 endif`, so the ritual fires on the
    /// EIGHTH completion and the counter keeps rising past seven. Skipped from the serialised
    /// fingerprint so the `compat` golden replay keeps its exact bytes.
    #[serde(skip, default)]
    pub shared_missions: u32,
    /// `AA[p]` (init 0 `:57283`): the hero-XP mission counter. Every `UO` body and `fwt`
    /// add one and pay `AddHeroXP(PC[p],270)` while it is negative; `CQF` (`:8212`) sets it
    /// to -11. FOUNDATION checkpoint 11; skipped from the fingerprint like `shared_missions`.
    #[serde(skip, default)]
    pub hero_aa: i64,
    /// `PC[p]` (`CQF` `:8207`): the hero that used `A0RS`; `XC`/`AIF` is registered on it.
    #[serde(skip, default)]
    pub pc_hero: Option<u32>,
    /// Uids the trait re-create bodies put into `cO[gv[p]]` directly (`:13153`, `:37955`,
    /// `:53973`, `:76880`), on top of the `xWo` `A07O` hero rule.
    #[serde(skip, default)]
    pub hero_group: BTreeSet<u32>,
    /// Live `o3o` instances started by the `A11Y` trait (`U6o` :29503-:29504), FOUNDATION
    /// checkpoint 12. Runtime-only like the hero state.
    #[serde(skip, default)]
    pub a11y_casters: Vec<A11yCaster>,
    /// FOUNDATION checkpoint 15: the map's interpreter state (`crate::spell`), cloned from the
    /// post-`main` snapshot on the first on-attack dispatch. Autonomous only, runtime-only.
    #[serde(skip, default)]
    pub spell_vm: Option<std::sync::Arc<crate::jass_vm::VmState>>,
    /// On-attack handlers the spell layer ran, and the ones that stopped on an unmodelled path.
    #[serde(skip, default)]
    pub spell_dispatches: u64,
    #[serde(skip, default)]
    pub spell_errors: Vec<String>,
    /// FOUNDATION checkpoint 16: dispatches rolled back because the executed path reached an
    /// unmodelled native, keyed by that native (the fixed proc row ran instead).
    #[serde(skip, default)]
    pub spell_rollbacks: BTreeMap<String, u64>,
    /// Timer and delayed-damage callbacks the spell layer ran on the game clock.
    #[serde(skip, default)]
    pub spell_timer_fires: u64,
    /// Lane spawn counter for [`LaneRow::sid`].
    #[serde(skip, default)]
    pub lane_sid: u64,
    /// The 미션 shop's live purchases (`crate::mission`): one row per ticket bought and not yet
    /// resolved. Runtime-only, like every other body the port spawns: the golden round snapshots
    /// are scalars and must not gain a key (`the_spawn_model_is_invisible_to_the_serialised_state`).
    #[serde(skip, default)]
    pub missions: Vec<MissionRun>,
    /// `war3map.w3u` `usrg=3600` on a ticket: the game time it returns to stock after a purchase.
    /// `usma=1` is the one-shot the tip calls "이 미션은 한번만 수행할 수 있습니다", and 3,600 s of
    /// game time is past the end of every run.
    #[serde(skip, default)]
    pub mission_restock_at: BTreeMap<String, f64>,
    /// The researches the mission gates read that no existing field records: `R00G` (round start
    /// 15, `:66170`), `R00I` (round end 30, `:62247`), `R018` (round end 40, `:62313`) and `R01S`
    /// (the `n00D` story completion, `:28325`). `R00H` is [`EpisodeState::have_r00h`], the field the
    /// round-20 boss already writes. `EpisodeState::techs` is serialised, so these live here.
    #[serde(skip, default)]
    pub mission_techs: BTreeSet<String>,
    /// `SetPlayerUnitAvailableBJ(ticket,false,Player(p))` (`:62248` retires `H0AQ`, `:62314` retires
    /// `H0AO`): the shop stops offering the ticket for the rest of the game.
    #[serde(skip, default)]
    pub mission_retired: BTreeSet<String>,
    /// Army mana the spell layer tracks: uid -> (mana, game time it was exact). Regeneration
    /// accrues from that time at the type's `umpr`, capped at `umpm`.
    #[serde(skip, default)]
    pub spell_mana: BTreeMap<u32, (f64, f64)>,
    /// FOUNDATION checkpoint 16: army unit life (value, game time) for life-as-counter handlers.
    #[serde(skip, default)]
    pub spell_life: BTreeMap<u32, (f64, f64)>,
    /// FOUNDATION checkpoint 22: the `SetUnitUserData` slot of each world body, by world key
    /// (`crate::spell::body_key` / `lane_key`). The slot changes no unit number (common.j :19417);
    /// the map uses it as an array index (the 13 damage meters of checkpoint 20), so it is kept
    /// per body exactly as read and written.
    #[serde(skip, default)]
    pub spell_user_data: BTreeMap<u64, i32>,
    /// FOUNDATION checkpoint 26: the order the map's own script has written to each world body, by
    /// world key (`crate::spell::body_key` / `lane_key`). The map's only such write is `fPt`'s
    /// `IssueImmediateOrder(attacker,"holdposition")` (`:5224`) at the end of the metamorphosis
    /// handlers; the engine keeps it as the unit's current order, so it is stored per body and
    /// answered by `GetUnitCurrentOrder`. A player order clears it ([`EpisodeState::issue_army_order`]).
    #[serde(skip, default)]
    pub spell_body_orders: BTreeMap<u64, i32>,
    /// FOUNDATION checkpoint 28: each world body's `SetUnitPropWindow` value, in radians, by world
    /// key. The map writes 64° through `SetUnitPropWindowBJ` while a scripted animation runs and
    /// tests `GetUnitPropWindow*RADTODEG != 64.` before starting one, so the value has to survive
    /// between attacks; a body the script never wrote keeps its type's own window.
    #[serde(skip, default)]
    pub spell_prop_windows: BTreeMap<u64, f32>,
    /// FOUNDATION checkpoint 36: each world body's `SetUnitFacing`/`SetUnitFacingTimed` value, in
    /// degrees, by world key. The map turns a body toward a spell's own direction while that spell's
    /// animation runs, so the value has to survive between dispatches; `spell_world` presents it and
    /// a body the script never wrote keeps the facing the episode's geometry gives it.
    #[serde(skip, default)]
    pub spell_facings: BTreeMap<u64, f32>,
    /// FOUNDATION checkpoint 29: the ability levels a dispatch wrote on a world body, by world key
    /// and ability (`UnitAddAbility`/`SetUnitAbilityLevel` of [`crate::spell::A04P`],
    /// [`crate::spell::A04R`] and [`crate::spell::A11S`]). Each of those rows exists in the script
    /// only as a level it reads back, so the level has to survive between attacks; `spell_world`
    /// merges it into the body's abilities. A lane row's `A04M` and `A11S` writes also land on the
    /// row itself (`LaneRow::a04m`, `LaneRow::a11s`), which is where the port's lane damage model
    /// reads them.
    #[serde(skip, default)]
    pub spell_ability_levels: BTreeMap<u64, BTreeMap<i32, i32>>,
    /// FOUNDATION checkpoint 27: the live `metamorphosis` form of each world body, by world key
    /// (`crate::spell::body_key`). A body whose form has expired is presented as its own type again
    /// (`MorphForm::active`), so nothing has to clear the entry.
    #[serde(skip, default)]
    pub spell_morphs: BTreeMap<u64, crate::spell::MorphForm>,
    /// FOUNDATION checkpoint 17: dummy-cast buffs by world key (`crate::spell::body_key` /
    /// `lane_key`) and buff id; expired entries are ignored on read.
    #[serde(skip, default)]
    pub spell_buffs: BTreeMap<u64, BTreeMap<i32, crate::spell::Buff>>,
    /// FOUNDATION checkpoint 31: the areas a script dummy's `AOae` row holds, by the dummy's VM
    /// identity (`crate::spell::AuraSource`). An aura is re-applied by the engine to whatever is
    /// inside its `aare` while the carrier lives, so the port keeps the area rather than a buff on
    /// the units that were inside it when the cast happened; expired entries are ignored on read.
    #[serde(skip, default)]
    pub spell_auras: BTreeMap<u64, crate::spell::AuraSource>,
    /// FOUNDATION checkpoint 24: the stage body whose script spawn function (`STAGES[k].spawn_fn`,
    /// `Z7F` :34047) has not run yet. `story_spawn` sets it; the next combat tick spends it, because
    /// a reset has neither a game clock nor a VM.
    #[serde(skip, default)]
    pub spell_stage_script: Option<usize>,
    /// FOUNDATION checkpoint 24: `EVENT_UNIT_DAMAGED` dispatches the stage body's own script
    /// subscription ran (the registration is the spawn function's, `:34055`).
    #[serde(skip, default)]
    pub spell_stage_events: u64,
    /// FOUNDATION checkpoint 24: the live stage body carries a script-registered
    /// `EVENT_UNIT_DAMAGED` trigger, so a hit has something to fire. A body whose spawn function
    /// rolled back has none, and the port then fires nothing rather than inventing a subscription;
    /// the flag keeps a hit from building the world when there is nothing to run.
    #[serde(skip, default)]
    pub spell_stage_subscribed: bool,
    /// FOUNDATION checkpoint 24: a stage damage event is being applied, so a damage effect it
    /// produces must not open another one.
    #[serde(skip, default)]
    pub spell_stage_event_open: bool,
    /// `Jp` (`:581`): chests searched, the counter `lOF` (`:58663`) gates on
    /// `if Jp<2*SS+6 then return` (`:58667`). `SS` is 4 (`:934`), so the eighth increment site
    /// needs 14 searches. Skipped from the serialised fingerprint for the same reason.
    #[serde(skip, default)]
    pub treasure_searches: i64,
    /// `AE`/`pE` with `vE` as the append cursor (`:977-:979`): buried treasure points. Appended
    /// three at a time by the treasure-map branch (`:62582-:62584`) and consumed by the `xjF`
    /// walk (`:22775-:22783`); `Jp` is charged once per consumed entry (`:22707`).
    #[serde(skip, default)]
    pub treasures: crate::hidden::TreasureList,
    /// `jj` (`:7695` inside `iEt`): true once the eighth shared mission completes, which is the
    /// only way the 포네그리프 ritual `xao` (`:80658`) stops returning early (`:77111`).
    #[serde(skip, default)]
    pub ponegryph_unlocked: bool,
    /// `nj` (`:77112`): a decode channel is running, and the map refuses a second one.
    #[serde(skip, default)]
    pub ponegryph_in_progress: bool,
    /// `Cj` (`:77141`): the unit paused for the channel.
    #[serde(skip, default)]
    pub ponegryph_decoder: Option<String>,
    /// `Sj`'s remaining seconds: 50 when a 해석자 is present (`JO`, `:77152`), else 150 (`:77155`).
    #[serde(skip, default)]
    pub ponegryph_seconds_left: f64,
    /// `JO` (`:77151`): a 해석자 unit is on the field, which halves the channel.
    #[serde(skip, default)]
    pub ponegryph_decoder_present: bool,
    /// Seconds of cited air travel still owed per hidden target, charged only under the
    /// `autonomous` profile (`env::hidden`). Skipped from the serialised fingerprint so the
    /// `compat` golden replay keeps its exact bytes.
    #[serde(skip, default)]
    pub hidden_travel: BTreeMap<String, f64>,
    /// `Zp[N0o]` (`:63858-:63863`): the p0o bounty pity counter, keyed by ability level - 1.
    /// It grows by `BOUNTY_PITY_STEP` on a failed roll and resets on a success.
    #[serde(default)]
    pub bounty_pity: BTreeMap<u32, i32>,
    /// Successful p0o bounty rolls. Each one creates the `h075` unit (`:63860`), which is the only
    /// carrier of `A0KQ` and therefore the only way a simulated treasure box can be opened.
    #[serde(default)]
    pub bounties: i64,
    /// Live spawned bodies: the h0F5 summon `RNF` creates and the h075 chest a bounty success
    /// creates. Not serialised, so the golden round snapshot's shape cannot move.
    #[serde(skip, default)]
    pub spawns: crate::entity::Spawns,
    /// `dwt` `:49752-:49765`: one FOOD_USED (a trait point) buys one 선택위습 `XEt` (`:49764`). One trait point
    /// (FOOD_USED, `:49760-:49762`) buys one.
    #[serde(default)]
    pub wisp_grants: i64,
    pub berries: i64,
    pub berry_unlocks: BTreeSet<(String, i64)>,
    pub berry_titles: BTreeSet<i64>,
    pub item_pool_normal: Vec<String>,
    pub item_pool_unique: Vec<String>,
    pub item_flags: BTreeSet<String>,
    pub search_cooldown: Option<f64>,
    pub recycled: i64,
    pub recycle_done: bool,
    pub sold: BTreeMap<String, i64>,
    pub sold_lumber: BTreeMap<String, i64>,
    /// `EJ[p]` from `QIo` :24937: lumber the player has picked up, which `Q002` (`목재수집`) counts.
    pub lumber_gathered: i64,
    pub ships_sold: i64,
    pub selects_used: i64,
    pub qt: i64,
    pub ao: bool,
    /// Torrent-style world position bookkeeping is not modelled; the move family stays refused.
    /// Every hit the last [`run_round`] applied, for `lane::resolve_round`.
    #[serde(skip)]
    pub combat_log: Vec<crate::lane::CombatHit>,
    /// Boss damage split for the round-50 diagnosis: `(auto-attack damage, proc damage)` dealt to
    /// any line row carrying a `boss_raw` stamp. Cleared at the start of every round and copied to
    /// the episode result at `finish()`, so a log row shows where the last boss round's damage came
    /// from. Diagnostic only: nothing reads it back into the simulation.
    pub boss_damage_split: (f64, f64),
    pub history: Vec<String>,
}

fn default_map() -> &'static MapData {
    match MapData::global() {
        Ok(data) => data,
        Err(error) => panic!("map data unavailable while deserialising: {error}"),
    }
}

fn story_done() -> i64 {
    14
}

fn story_pending_none() -> i64 {
    -1
}

fn default_shared() -> SharedOi {
    SharedOi::new(1)
}

/// Terminal summary of one episode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpisodeResult {
    pub seed: u64,
    pub difficulty: Difficulty,
    pub rounds_cleared: u32,
    pub status: EpisodeStatus,
    pub reward: f32,
    pub win: bool,
    pub final_count: i64,
    pub deaths_left: i64,
    pub ucz_map: bool,
    pub ucz_strict: bool,
    pub max_count: i64,
    pub gold: i64,
    pub wood: i64,
    pub fusions: i64,
    pub procs: i64,
    pub researched: i64,
    pub high_made: i64,
    pub boss_timeout: bool,
    /// `(auto-attack, proc)` damage the army dealt to a boss row during the episode, accumulated
    /// in `run_round`. Diagnostic only: it never feeds back into the simulation.
    pub boss_damage_split: (f64, f64),
    pub units: Vec<String>,
}

/// One transition's outcome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepOutcome {
    pub reward: f32,
    pub done: bool,
    pub info: String,
    pub accepted: bool,
}

/// Starting gold granted by the launch handler `b9o` (:36379-:36595), which runs for every active
/// player as the game starts. `b9o` adds 50 gold at the difficulty confirmation:
/// `:36405 call SetPlayerState(g9o,Z9o,GetPlayerState(g9o,Z9o)+50)` with
/// `:36397 set Z9o=PLAYER_STATE_RESOURCE_GOLD`, and the companion
/// `:36400 call SetPlayerState(g9o,Y9o,GetPlayerState(g9o,Y9o)+50)` only raises the
/// `PLAYER_STATE_GOLD_GATHERED` statistic. The solo branch adds 10 more:
/// `:36577 call SetPlayerState(g9o,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(g9o,PLAYER_STATE_RESOURCE_GOLD)+10)`,
/// announced at :36575 `추가로 |cffffd70010 골드|r를 획득합니다!`. Total 50 + 10 = 60, which is the
/// oracle's `START_GOLD` (`ordr/episode.py:49`, solo player).
///
/// No line of `b9o` grants lumber. The lumber arm at
/// `:36401 elseif Z9o==PLAYER_STATE_RESOURCE_LUMBER then` is dead because :36397 fixes `Z9o` to
/// gold, and the only lumber statement in the handler adds to the gathered statistic.
pub const START_GOLD: i32 = 60;

/// Starting lumber: see [`START_GOLD`] - the launch handler grants none.
pub const START_LUMBER: i32 = 0;

impl EpisodeState {
    pub fn new(config: EpisodeConfig) -> Self {
        let map = default_map();
        let mut state = Self {
            unique_pool: crate::nav::UNIQUE_ITEM_POOL
                .iter()
                .map(|item| (*item).to_owned())
                .collect(),
            config: config.clone(),
            round: 1,
            gold: START_GOLD,
            lumber: START_LUMBER,
            chct: 0,
            population: 0,
            status: EpisodeStatus::Running,
            oi: 0,
            army: Army::new(),
            army_xy: DC,
            army_order: None,
            shape_previous: None,
            map,
            rng: PyRandom::new(0),
            shared: SharedOi::new(1),
            line: Vec::new(),
            qp: 0,
            deaths: 0,
            deaths_lost: 0,
            story_rv: 0,
            story_stage: 14,
            story_hp: 0.0,
            story_credit: 0.0,
            story_armor: 0.0,
            story_pending: -1,
            story_egghead_at: None,
            story_egghead_deadline: None,
            story_travel: 0.0,
            lost: false,
            boss_timeout: false,
            boss_hp_left: None,
            boss_max_hp: 0.0,
            max_count: 0,
            procs: 0,
            researched: 0,
            fusions: 0,
            fuses_this_round: 0,
            high: 0,
            high_t: 0.0,
            high_won: 0,
            cheap: 0,
            cheap_t: 0.0,
            graduated: false,
            have_r00h: false,
            levels: LevelState::default(),
            a11s_level: 21,
            counts: BTreeMap::new(),
            picks: 0,
            pending_wisps: 0,
            stock_supply: 0,
            h0ax_stock: 0,
            h0al_stock: 0,
            wood_stock: 0,
            select_wisps: 0,
            held_wisps: 0,
            evolution_wisps: 0,
            evolution: Default::default(),
            game_time: 0.0,
            gamble_fails: 0,
            gamble_fail_done: false,
            high_gamble_fails: 0,
            high_fail_done: false,
            mid_gamble_fails: 0,
            mid_fail_done: false,
            missions_done: 0,
            today_only_done: false,
            fast_unique_done: false,
            rare_reroll_charges: 2,
            wildcard_charges: 0,
            dig_stack: 0,
            search_unlocked: false,
            search_ready_round: 0,
            search_bonus: 0,
            item_dmg: 0.0,
            item_as: 0.0,
            item_auras: Vec::new(),
            item_aura_extents: Vec::new(),
            hidden_air_raid: BTreeSet::new(),
            rc: None,
            line_gold_mult: 0.0,
            ifct_lv: 0,
            navigation: None,
            pv: 0,
            vv: 0,
            top_tier: 0,
            top_tier_ability_level: 0,
            ww_ability_levels: BTreeMap::new(),
            kompu: None,
            exchange_used: BTreeSet::new(),
            locked_shops: BTreeSet::new(),
            h0aw_tickets: 0,
            isekai_bx: 0,
            isekai_rolls: 0,
            isekai_successes: 0,
            unique_dig_stack: 0,
            hv: [0; 4],
            archaeologist_assigned: [false; 4],
            archaeologist_done: [false; 4],
            treasure_maps: [5; 4],
            iv: [26; 4],
            traits: 0,
            nv: 0,
            player_disabled_abilities: BTreeSet::new(),
            wildcards: 0,
            fusion_counters: BTreeMap::new(),
            kc: KcState::default(),
            techs: BTreeSet::new(),
            held_e017: 0,
            held_e019: 0,
            held_e016: 0,
            held_e015: 0,
            held_e01a: 0,
            quests: BTreeMap::new(),
            quests_done: 0,
            quest_log: Vec::new(),
            hidden_hp: HIDDEN_TARGETS
                .iter()
                .map(|(name, hp, _, _, _)| ((*name).to_owned(), *hp))
                .collect(),
            hidden_done: BTreeSet::new(),
            shared_missions: 0,
            hero_aa: 0,
            pc_hero: None,
            hero_group: BTreeSet::new(),
            a11y_casters: Vec::new(),
            spell_vm: None,
            spell_dispatches: 0,
            spell_errors: Vec::new(),
            spell_rollbacks: BTreeMap::new(),
            spell_timer_fires: 0,
            lane_sid: 0,
            missions: Vec::new(),
            mission_restock_at: BTreeMap::new(),
            mission_techs: BTreeSet::new(),
            mission_retired: BTreeSet::new(),
            spell_mana: BTreeMap::new(),
            spell_life: BTreeMap::new(),
            spell_user_data: BTreeMap::new(),
            spell_body_orders: BTreeMap::new(),
            spell_prop_windows: BTreeMap::new(),
            spell_facings: BTreeMap::new(),
            spell_ability_levels: BTreeMap::new(),
            spell_morphs: BTreeMap::new(),
            spell_buffs: BTreeMap::new(),
            spell_auras: BTreeMap::new(),
            spell_stage_script: None,
            spell_stage_events: 0,
            spell_stage_subscribed: false,
            spell_stage_event_open: false,
            treasure_searches: 0,
            treasures: crate::hidden::TreasureList::new(),
            ponegryph_unlocked: false,
            ponegryph_in_progress: false,
            ponegryph_decoder: None,
            ponegryph_seconds_left: 0.0,
            ponegryph_decoder_present: false,
            hidden_travel: BTreeMap::new(),
            bounty_pity: BTreeMap::new(),
            bounties: 0,
            spawns: crate::entity::Spawns::default(),
            wisp_grants: 0,
            berries: 0,
            berry_unlocks: BTreeSet::new(),
            berry_titles: BTreeSet::new(),
            item_pool_normal: ITEM_POOL_NORMAL.iter().map(|s| (*s).to_owned()).collect(),
            item_pool_unique: ITEM_POOL_UNIQUE.iter().map(|s| (*s).to_owned()).collect(),
            item_flags: BTreeSet::new(),
            search_cooldown: None,
            recycled: 0,
            recycle_done: false,
            sold: BTreeMap::new(),
            sold_lumber: BTreeMap::new(),
            lumber_gathered: 0,
            ships_sold: 0,
            selects_used: 0,
            qt: 0,
            ao: false,
            combat_log: Vec::new(),
            boss_damage_split: (0.0, 0.0),
            history: Vec::new(),
        };
        state.reset(config.seed);
        state
    }

    /// `EpisodeEnv._reset_impl` for the compat profile: RNGs, five initial wisps, resources.
    pub fn reset(&mut self, seed: u64) {
        let config = self.config.clone();
        let _map = self.map;
        self.config.seed = seed;
        self.rng = PyRandom::new(seed);
        let oi_seed =
            PyRandom::new((seed.wrapping_mul(2_654_435_761)) & 0xffff_ffff).randint(1, 1_000_000);
        self.shared = SharedOi::new(oi_seed as i32);
        self.oi = self.shared.state();
        self.round = 1;
        // `:36405` (+50, every active player) and `:36577` (+10, solo branch) in `b9o`.
        self.gold = START_GOLD;
        self.lumber = START_LUMBER;
        self.chct = 2;
        self.status = EpisodeStatus::Running;
        self.army = Army::new();
        self.army_xy = DC;
        self.shape_previous = None;
        self.army_order = None;
        self.line.clear();
        self.qp = 0;
        self.deaths = 20;
        self.deaths_lost = 0;
        self.story_rv = 0;
        self.story_stage = 14;
        self.story_hp = 0.0;
        self.story_credit = 0.0;
        self.story_armor = 0.0;
        self.story_pending = -1;
        self.story_egghead_at = None;
        self.story_egghead_deadline = None;
        self.story_travel = 0.0;
        // FOUNDATION checkpoint 24: the stage script state follows the story track's own reset;
        // `story_start` re-marks stage 0 with its spawn after this.
        self.spell_stage_script = None;
        self.spell_stage_subscribed = false;
        self.spell_stage_event_open = false;
        self.lost = false;
        self.boss_timeout = false;
        self.max_count = 0;
        self.procs = 0;
        self.researched = 0;
        self.fusions = 0;
        self.fuses_this_round = 0;
        self.high = 7;
        self.high_t = 0.0;
        self.high_won = 0;
        self.cheap = 1;
        self.cheap_t = 0.0;
        self.graduated = false;
        self.have_r00h = false;
        self.levels = LevelState(self.map.upgrades.start_levels.clone());
        self.a11s_level = 21;
        self.counts.clear();
        self.picks = 0;
        self.pending_wisps = 0;
        self.stock_supply = 2;
        self.h0ax_stock = 2;
        self.h0al_stock = 1;
        self.wood_stock = 5;
        self.select_wisps = 0;
        self.held_wisps = 0;
        // `b9o` :36427 `call DUt(Player(r9o),$65304850,1,GetRectCenterX(Kc),GetRectCenterY(Kc),bj_UNIT_FACING)`: every player starts with one
        // e0HP 진화체위습, and this is the script's only grant site.  Only the `held` wisp track keeps it:
        // the auto-open track (`compat`) hands e0IX out immediately and has no held e0HP (`env.py` reset).
        self.evolution_wisps = if self.config.wisp_track == "held" {
            1
        } else {
            0
        };
        self.evolution = Default::default();
        self.game_time = 0.0;
        self.gamble_fails = 0;
        self.gamble_fail_done = false;
        self.high_gamble_fails = 0;
        self.high_fail_done = false;
        self.mid_gamble_fails = 0;
        self.mid_fail_done = false;
        self.missions_done = 0;
        self.today_only_done = false;
        self.fast_unique_done = false;
        self.rare_reroll_charges = 2;
        self.wildcard_charges = 0;
        self.dig_stack = 0;
        self.search_unlocked = false;
        self.search_ready_round = 0;
        self.search_bonus = 0;
        self.item_dmg = 0.0;
        self.item_as = 0.0;
        self.item_auras.clear();
        self.item_aura_extents.clear();
        self.hidden_air_raid.clear();
        self.rc = None;
        self.line_gold_mult = 0.0;
        self.ifct_lv = 0;
        self.navigation = None;
        self.pv = 0;
        self.vv = 0;
        self.top_tier = 0;
        self.top_tier_ability_level = 0;
        self.ww_ability_levels.clear();
        self.kompu = None;
        self.exchange_used.clear();
        self.locked_shops.clear();
        self.h0aw_tickets = 0;
        self.isekai_bx = 0;
        self.isekai_rolls = 0;
        self.isekai_successes = 0;
        self.unique_dig_stack = 0;
        self.hv = [0; 4];
        self.archaeologist_assigned = [false; 4];
        self.archaeologist_done = [false; 4];
        self.treasure_maps = [5; 4];
        self.iv = [26; 4];
        self.unique_pool = crate::nav::UNIQUE_ITEM_POOL
            .iter()
            .map(|item| (*item).to_owned())
            .collect();
        self.traits = 0;
        self.nv = 0;
        self.player_disabled_abilities.clear();
        self.wildcards = 0;
        self.fusion_counters.clear();
        self.kc = KcState::default();
        self.techs.clear();
        // The 미션 shop's runtime state: a fresh episode owns no ticket, no live boss and none of
        // the researches the shop gates on.
        self.missions.clear();
        self.mission_restock_at.clear();
        self.mission_techs.clear();
        self.mission_retired.clear();
        self.held_e017 = 0;
        self.held_e019 = 0;
        self.held_e016 = 0;
        self.held_e015 = 0;
        self.held_e01a = 0;
        self.quests.clear();
        self.quests_done = 0;
        self.quest_log.clear();
        self.hidden_hp = HIDDEN_TARGETS
            .iter()
            .map(|(name, hp, _, _, _)| ((*name).to_owned(), *hp))
            .collect();
        self.hidden_done.clear();
        self.shared_missions = 0;
        self.hero_aa = 0;
        self.pc_hero = None;
        self.hero_group.clear();
        self.a11y_casters.clear();
        self.treasure_searches = 0;
        self.treasures = crate::hidden::TreasureList::new();
        self.ponegryph_unlocked = false;
        self.ponegryph_in_progress = false;
        self.ponegryph_decoder = None;
        self.ponegryph_seconds_left = 0.0;
        self.ponegryph_decoder_present = false;
        self.hidden_travel.clear();
        self.berries = 0;
        self.berry_unlocks.clear();
        self.berry_titles.clear();
        self.item_pool_normal = ITEM_POOL_NORMAL.iter().map(|s| (*s).to_owned()).collect();
        self.item_pool_unique = ITEM_POOL_UNIQUE.iter().map(|s| (*s).to_owned()).collect();
        self.item_flags.clear();
        self.search_cooldown = None;
        self.recycled = 0;
        self.recycle_done = false;
        self.sold.clear();
        self.sold_lumber.clear();
        self.ships_sold = 0;
        self.selects_used = 0;
        self.qt = 0;
        self.ao = false;
        self.combat_log.clear();
        self.history.clear();
        self.config = config;
        // Five starting `e0IX` (랜덤위습, wts STRING 848) via `DUt` (`:4734-:4744`) at `:36426`
        // inside `b9o` (`:36379`); each is replaced immediately by `Zyt` (`:34969-:35011`).
        // `env.py:159` is the oracle's mirror of the same grant.
        for _ in 0..5 {
            let raw = self.wisp_pick();
            let unit = self.make_unit(&raw);
            self.army.add(unit).expect("fresh army");
        }
        self.income();
        self.story_start();
    }

    /// `AddHeroXP(unit,amount,true)` on army unit `uid` (FOUNDATION checkpoint 11). Every level
    /// crossed fires `EVENT_UNIT_HERO_LEVEL`; the map's only listener is `XC` (`AIF`
    /// `:5394-:5411`, action `:82011-:82012`), registered on the `PC` hero alone by `CQF`
    /// (`:8209`). A non-hero or a missing uid takes nothing.
    pub fn hero_add_xp(&mut self, uid: u32, amount: f64) {
        if let Some(index) = self.army.units.iter().position(|unit| unit.uid == uid) {
            self.hero_add_xp_at(index, amount);
        }
    }

    /// [`Self::hero_add_xp`] by army index: units created during a round still carry uid 0
    /// until the next `assign_ids`, so group loops address units by position.
    fn hero_add_xp_at(&mut self, index: usize, amount: f64) {
        let map = self.map;
        let Some(unit) = self.army.units.get_mut(index) else {
            return;
        };
        let is_pc = unit.uid != 0 && self.pc_hero == Some(unit.uid);
        let Some(hero) = unit.hero.as_mut() else {
            return;
        };
        let levels = hero.add_xp(amount, &map.misc);
        if is_pc {
            for level in levels {
                hero_level_aif(unit, level);
            }
        }
    }

    /// `ForGroup(cO[gv[p]], ...AddHeroXP...)`: every army hero in the player's hero group. The
    /// group is filled by `xWo` (`:77021-:77025`: `A07O` and `UNIT_TYPE_HERO`) and by the
    /// re-create copies (`:13153`, `:37955`, `:53973`, `:76880`), so membership here is "a hero
    /// carrying `A07O`".
    pub fn hero_xp_group(&mut self, amount: f64) {
        let members: Vec<usize> = self
            .army
            .units
            .iter()
            .enumerate()
            .filter(|(_, unit)| {
                unit.hero.is_some()
                    && (unit.has_ability("A07O")
                        || (unit.uid != 0 && self.hero_group.contains(&unit.uid)))
            })
            .map(|(index, _)| index)
            .collect();
        for index in members {
            self.hero_add_xp_at(index, amount);
        }
    }

    /// The shared tail of the `UO` bodies and `fwt` (e.g. `:52192-:52195`):
    /// `set AA=AA+1` then `if AA<0 then call AddHeroXP(PC,$10e,true)`.
    pub fn hero_aa_step(&mut self) {
        self.hero_aa += 1;
        if self.hero_aa < 0 {
            if let Some(pc) = self.pc_hero {
                self.hero_add_xp(pc, 270.0);
            }
        }
    }

    /// `CQF` `:8192-:8218` (the `A0RS` trait body) before its ability writes: `PC=unit` (`:8207`),
    /// `XC` registered (`:8209`), `SetHeroXP(unit, GetHeroXP + 270*AA)` (`:8210-:8211`), `AA=-11`
    /// (`:8212`). The `UnitAddAbility(A0RU)` / `UnitRemoveAbility(A0RS)` / FOOD writes that follow
    /// are the generic trait plan's.
    pub fn hero_cqf(&mut self, uid: u32) {
        if self.army.get(uid).and_then(|unit| unit.hero.as_ref()).is_none() {
            return;
        }
        self.pc_hero = Some(uid);
        let xp = self
            .army
            .get(uid)
            .and_then(|unit| unit.hero.as_ref())
            .map_or(0.0, |hero| hero.xp);
        let target = xp + 270.0 * self.hero_aa as f64;
        if target > xp {
            self.hero_add_xp(uid, target - xp);
        }
        self.hero_aa = -11;
    }

    /// `episode.make_attacker` against the loaded map.
    pub fn make_unit(&self, raw: &str) -> Attacker {
        self.map
            .make_attacker(raw)
            .unwrap_or_else(|error| panic!("make_attacker({raw}): {error}"))
            .with_position(self.army_xy)
    }

    // -----------------------------------------------------------------------
    // 미션 shop `h07A` (`crate::mission`)
    // -----------------------------------------------------------------------

    /// True when the player owns `tech`: `R00H` is [`Self::have_r00h`] (the round-20 boss `o01W`'s
    /// `rgt` :68643-:68662), the other four mission researches are [`Self::mission_techs`].
    pub fn mission_tech(&self, tech: &str) -> bool {
        match tech {
            "R00H" => self.have_r00h,
            other => self.mission_techs.contains(other),
        }
    }

    /// Whether the shop offers `ticket` right now: `SetPlayerUnitAvailableBJ` has not retired it
    /// (`:62248`, `:62314`), the ticket's `ureq` research is owned, and the `usma=1` stock has been
    /// replenished (`usrg=3600`, so one purchase per run).
    pub fn mission_available(&self, ticket: &str) -> bool {
        let Some(mission) = crate::mission::mission_for(ticket) else {
            return false;
        };
        if self.mission_retired.contains(ticket) {
            return false;
        }
        if !self.mission_tech(mission.activation_tech) {
            return false;
        }
        let restock = self
            .mission_restock_at
            .get(ticket)
            .copied()
            .unwrap_or(f64::NEG_INFINITY);
        self.game_time + 1e-9 >= restock
    }

    /// `YZo` :8561-:8614: create the ticket's boss for `Player(6)` at the centre of the buyer's line
    /// rect (`:8581` `CreateUnit(Player(6),GZo,RZo,XZo,270.)`, the rect being `cJ[0]=Dc`,
    /// `:58161`/`:81241`), stamp it `A901` at level 1 (`:8592-:8593`, the tag every Player(6) lane
    /// body carries) and arm both timers (`:8611-:8612`).
    ///
    /// Returns false when the shop would not sell the ticket, which is the same condition the mask
    /// reads. The reward is not paid here: `cZo` pays it 0-0.5 s after the boss dies.
    pub fn buy_mission(&mut self, ticket: &str) -> bool {
        if !self.mission_available(ticket) {
            return false;
        }
        let Some(mission) = crate::mission::mission_for(ticket) else {
            return false;
        };
        let Ok((_, hp, armor, speed)) = self.map.spawn_row(mission.boss, self.config.difficulty)
        else {
            return false;
        };
        self.lane_sid += 1;
        let sid = self.lane_sid;
        self.line.push(LaneRow {
            hp,
            armor,
            speed,
            // `GetRectCenterX/Y(cJ[mZo])` is `Dc`'s centre for player 0, which is the loop's
            // distance 0 (`episode::pos_at(0.0)`), the point the wave spawns at.
            position: 0.0,
            boss_raw: None,
            a11s: self.a11s_level,
            a9a1: LANE_ZERO_TAG,
            a04m: 0,
            a11y: Default::default(),
            max_hp: hp,
            sid,
        });
        self.mission_restock_at
            .insert(ticket.to_owned(), self.game_time + crate::mission::RESTOCK_SECONDS);
        self.missions.push(MissionRun {
            ticket: ticket.to_owned(),
            boss: mission.boss.to_owned(),
            sid,
            deadline: self.game_time + crate::mission::DEADLINE_SECONDS,
            next_tick: self.game_time + crate::mission::TICKER_SECONDS,
        });
        true
    }

    /// The reward condition's pays (`crate::mission::cites`): `CuF` gold, `Z6F` lumber,
    /// `XEt`/`yEt`/`mUt`/`hUt` wisps through [`Self::pay_reward_grant`], `YbF` trait points and
    /// `DAo(Player,1,0)` one 아이템 발굴 stack.
    pub fn pay_mission_reward(&mut self, ticket: &str) -> bool {
        let Some(mission) = crate::mission::mission_for(ticket) else {
            return false;
        };
        self.pay_reward_grant(mission.grant);
        self.traits += i64::from(mission.trait_points);
        if mission.dig > 0 {
            self.dig_stack = (self.dig_stack + i64::from(mission.dig)).min(10);
        }
        true
    }

    /// One step of every live mission's two map timers, at game time `now`.
    ///
    /// `Gg` (60 s, one-shot) is `LZo` (`:19406-:19417`): if the boss still lives (`Npo`, `:19408`)
    /// it is removed and `cg` is set (`:19414`), which stops the ticker from paying. `mg` (0.5 s,
    /// repeating) is `cZo` (`:37987-:38020`): it returns while the boss lives (`:37991`) and pays the
    /// reward condition once (`:38011`). Both timers are due at t = 60.0; the expiry was registered
    /// first (`:8611` before `:8612`), so a boss that died at or before 60 s pays and one that is
    /// still alive fails.
    ///
    /// Returns the rows the deadline killed, so the caller can run the death handlers a `KillUnit`
    /// would (`lane_row_died`: the kill-gold roll and `p0o`).
    pub fn mission_tick(&mut self, now: f64) -> Vec<LaneRow> {
        let mut killed = Vec::new();
        if self.missions.is_empty() {
            return killed;
        }
        let mut index = 0;
        while index < self.missions.len() {
            let (sid, mut deadline, mut next_tick) = {
                let mission = &self.missions[index];
                (mission.sid, mission.deadline, mission.next_tick)
            };
            let mut resolved = false;
            loop {
                let expiry_due = now + 1e-9 >= deadline;
                let tick_due = now + 1e-9 >= next_tick;
                if !expiry_due && !tick_due {
                    break;
                }
                let alive = self.line.iter().any(|row| row.sid == sid);
                if expiry_due && (!tick_due || deadline <= next_tick) {
                    // `LZo` is one-shot: it fires at the deadline and never again.
                    if alive {
                        if let Some(position) = self.line.iter().position(|row| row.sid == sid) {
                            killed.push(self.line.remove(position));
                        }
                        resolved = true;
                        break;
                    }
                    deadline = f64::INFINITY;
                } else {
                    next_tick += crate::mission::TICKER_SECONDS;
                    if !alive {
                        let ticket = self.missions[index].ticket.clone();
                        self.pay_mission_reward(&ticket);
                        resolved = true;
                        break;
                    }
                }
            }
            if resolved {
                self.missions.remove(index);
            } else {
                let mission = &mut self.missions[index];
                mission.deadline = deadline;
                mission.next_tick = next_tick;
                index += 1;
            }
        }
        killed
    }

    /// `env._wisp_pick`: one `Zyt` open. `Zyt` `:34977-:35006` draws the global `Mto`, which is the
    /// shared `OI` LCG (`:4111-:4119`, no player parameter), so `autonomous` steps `self.shared`.
    /// `compat` keeps the frozen-golden `PyRandom` stream.
    pub fn wisp_pick(&mut self) -> String {
        // Zyt (:34977-:34978): the 1-in-10000 `e0IX` special is `$68303630` = `h060` (선박, wts STRING
        // 15411). `compat` keeps `h06C` because the frozen golden fixtures were recorded against
        // `ordr/episode.py:542-543`'s documented known-wrong decode; `autonomous` uses the map's ship.
        let special = if self.config.profile == "compat" {
            "h06C"
        } else {
            "h060"
        };
        if self.config.profile == "autonomous" {
            let pick =
                wisp_pick_shared(&mut self.shared, &mut self.counts, &mut self.picks, special);
            self.oi = self.shared.state();
            pick
        } else {
            wisp_pick(&mut self.rng, &mut self.counts, &mut self.picks, special)
        }
    }

    /// `env._apply_income` for the auto-open wisp track (WISPS_TO_LUMBER = 0).
    pub fn income(&mut self) {
        if self.round > 1 {
            // `T0o` (`:28052-:28062`, `Dk` 1..50 only) and `L0o` (`:18879-:18889`, `Dk` > 50 only)
            // are disjoint and both pay `yEt(Player,2)`; `yEt` (`:4755-:4758`) is
            // `DUt(eEt,$65304958,TEt,...)`, i.e. two more `e0IX` wisps per round.
            self.pending_wisps += 2;
        }
        if self.config.wisp_track == "held" {
            self.held_wisps += self.pending_wisps;
            self.pending_wisps = 0;
        }
        while self.pending_wisps > 0 {
            self.pending_wisps -= 1;
            // WISPS_TO_LUMBER = 0: every round wisp becomes a unit.
            let raw = self.wisp_pick();
            let unit = self.make_unit(&raw);
            self.army.add(unit).expect("fresh army");
        }
    }

    /// `o9F` `:62569-:62572`: the One Piece box grants the player A0KT, A0KU, A0KS and A0KR.
    ///
    /// A0KU is the `AHad` armour row `env` already pushes into [`Self::item_auras`]. The other three
    /// are `AOae` / `ACac` rows: A0KT is the `Oae2` +0.3 attack-speed buff at `aare` 99999, A0KS the
    /// `Oae1` -0.3 enemy movement slow at 1850, and A0KR the `Cac1` +0.3 damage buff at 99999.
    /// Magnitudes and radii are read from [`MapData::aura_ext_rows`] (`war3map.w3a`), never restated
    /// here, and the grants go into [`Self::item_aura_extents`], which only the autonomous combat
    /// model reads.
    pub fn apply_one_piece_auras(&mut self) {
        for ability in ["A0KT", "A0KS", "A0KR"] {
            let Some((extent, radius)) = self.map.aura_ext_rows.get(ability).copied() else {
                continue;
            };
            // Same replace rule the round applies: one row per ability id, first position kept.
            if let Some(slot) = self
                .item_aura_extents
                .iter_mut()
                .find(|(name, _, _)| name == ability)
            {
                slot.1 = extent;
                slot.2 = radius;
            } else {
                self.item_aura_extents
                    .push((ability.to_owned(), extent, radius));
            }
        }
    }

    /// `ddt` `:49370-:49407`: one A9A1-tagged Player(6) line death pays one exp to its own lane.
    ///
    /// The gate order is the script's: tag 0 returns (`:49374-:49376`); a lane whose `UQ[Vdt]` is
    /// null returns (`:49378-:49380`); an activated lane returns (`:49381-:49383`); then `JQ[Vdt]+1`
    /// (`:49384`). Activation is `if JQ[Vdt]==$8c` (`:49385`) - equality, and the `CQ` guard stops
    /// any later gain, so 140 is also the cap.
    pub fn evolution_kill(&mut self, tag_level: u8) {
        let now = self.game_time;
        self.evolution_kill_at(tag_level, now);
    }

    /// [`Self::evolution_kill`] with the game time at the death, so a timer started mid-round keeps
    /// its real 2.02 s offset instead of the round-start clock.
    pub fn evolution_kill_at(&mut self, tag_level: u8, now: f64) {
        let Some(index) = evolution_lane(tag_level) else {
            return;
        };
        let lane = &mut self.evolution[index];
        if lane.body.is_none() || lane.activated {
            return;
        }
        lane.exp += 1;
        if lane.exp == EVOLUTION_EXP_TARGET {
            lane.activated = true;
            // `TimerStart(Jg[Bdt],.02,true,Mb)` (`:49403`): the replacement is the 101st callback.
            lane.timer = Some(EvolutionTimer::start(now));
        }
    }

    /// Run every due evolution timer callback at `now`; the 101st replaces the paused body.
    pub fn advance_evolution_to(&mut self, now: f64) {
        for index in 0..EVOLUTION_LANES {
            let Some(mut timer) = self.evolution[index].timer else {
                continue;
            };
            timer.advance_to(now);
            if !timer.replacement_due() {
                self.evolution[index].timer = Some(timer);
                continue;
            }
            // `adt` `:35822-:35830`: hide/kill `UQ[Vdt]`, then
            // `:35827 set bj_lastCreatedUnit=CreateUnit(Player(wdt),GetUnitTypeId(UQ[wdt]),Ddt,ldt,bj_UNIT_FACING)`.
            if let Some(raw) = self.evolution[index].body.take() {
                let unit = self.make_unit(&raw);
                self.army.add(unit).expect("evolution body replacement");
            }
            self.evolution[index].timer = None;
        }
    }

    /// Advance the lanes to the model's game clock (used at the round-end increment).
    pub fn advance_evolution(&mut self) {
        let now = self.game_time;
        self.advance_evolution_to(now);
    }

    /// `RNF` `:26299-:26309`: create the `$68304635` (h0F5) body at the spell target.
    ///
    /// `CreateUnit(go,$68304635,mNF,GNF,bj_UNIT_FACING)` (`:26302`) uses `go` = Player(4)
    /// (`:78810`); `UnitAddAbility(rNF,$41304a57)` (`:26303`) adds A0JW; the row's w3u `uabi`
    /// already carries Aloc, so the `UnitApplyTimedLife(rNF,$42487765,1.)` guard at `:26305` is
    /// always true and the body lives exactly 1 second. The stomp order (`:26304`) is applied by
    /// the caller at cast time, so no order state is kept on the body.
    ///
    /// Returns the body index, or `None` off the autonomous profile.
    pub fn spawn_h0f5(&mut self, point: (f64, f64)) -> Option<usize> {
        if self.config.profile != "autonomous" {
            return None;
        }
        let mut abilities = self.map.unit_abilities(crate::entity::H0F5_RAW);
        abilities.push(crate::entity::A0JW.to_owned());
        let hp = self.map.real_or(crate::entity::H0F5_RAW, "uhpm", 0.0);
        Some(self.spawns.create(crate::entity::Spawned {
            rawcode: crate::entity::H0F5_RAW.to_owned(),
            owner: crate::entity::RNF_OWNER,
            position: point,
            remaining_life: Some(crate::entity::H0F5_TIMED_LIFE),
            abilities,
            hp,
            amov_stripped: None,
        }))
    }

    /// `p0o` `:63860`: create the `$68303735` (h075) chest for the map's `N0o` player index.
    ///
    /// `CreateUnit(Player(N0o),$68303735,GetRectCenterX(vj[N0o]),GetRectCenterY(vj[N0o]),270.)`
    /// at `:63860`, then `UnitRemoveAbility(bj_lastCreatedUnit,$416d6f76)` at `:63861`. Nothing in
    /// `p0o` gives the chest a timed life, so `remaining_life` is `None`; the open handler's own
    /// `ShowUnit`/`KillUnit` (`:62554-:62555`) is the only removal.
    ///
    /// Returns the body index, or `None` off the autonomous profile or for a player index the
    /// `vj` table does not have.
    pub fn spawn_bounty_chest(&mut self, player: u32) -> Option<usize> {
        if self.config.profile != "autonomous" {
            return None;
        }
        let position = *crate::entity::VJ_CENTRES.get(player as usize)?;
        let abilities = self.map.unit_abilities(crate::entity::H075_RAW);
        let hp = self.map.real_or(crate::entity::H075_RAW, "uhpm", 0.0);
        Some(self.spawns.create(crate::entity::Spawned {
            rawcode: crate::entity::H075_RAW.to_owned(),
            owner: player,
            position,
            remaining_life: None,
            abilities,
            hp,
            amov_stripped: Some(true),
        }))
    }

    /// Whether a live `$68303735` (h075) body exists for the `A0KQ` chest interaction `o9F`
    /// (`:62547-:62566`). The berry layer opens the box by reading [`EpisodeState::chest_target`]
    /// and then removing it from [`EpisodeState::spawns`].
    pub fn chest_target_available(&self) -> bool {
        self.spawns.find(crate::entity::H075_RAW).is_some()
    }

    /// The live h075 body behind [`EpisodeState::chest_target_available`].
    pub fn chest_target(&self) -> Option<&crate::entity::Spawned> {
        self.spawns.find(crate::entity::H075_RAW)
    }

    /// FOUNDATION checkpoint 16: start tracking the mana of army units the spell layer has not
    /// seen yet, at their type's initial mana (`umpi`) at game time `now`.
    pub fn spell_mana_init(&mut self, map: &MapData, now: f64) {
        for unit in &self.army.units {
            if !self.spell_mana.contains_key(&unit.uid) {
                if let Some((init, _, _)) = map.spell_mana(&unit.raw) {
                    self.spell_mana.insert(unit.uid, (init, now));
                }
            }
        }
    }

    /// FOUNDATION checkpoint 16: start tracking army unit life (spawned at full life) for the
    /// spell layer's `GetUnitState`/`SetUnitState` counters.
    pub fn spell_life_init(&mut self, map: &MapData, now: f64) {
        for unit in &self.army.units {
            if !self.spell_life.contains_key(&unit.uid) {
                if let Some((max, _)) = map.spell_life(&unit.raw) {
                    self.spell_life.insert(unit.uid, (max, now));
                }
            }
        }
    }

    /// Current (life, max life) of army unit `uid` at game time `now`.
    pub fn spell_life_now(&self, map: &MapData, uid: u32, raw: &str, now: f64) -> Option<(f32, f32)> {
        let (max, regen) = map.spell_life(raw)?;
        let (life, at) = *self.spell_life.get(&uid)?;
        Some(((life + regen * (now - at).max(0.0)).min(max) as f32, max as f32))
    }

    /// FOUNDATION checkpoint 27: the unit type world key `key` currently *is* - its own type, or
    /// the other form of an `AEme` row while a `metamorphosis` cast of its is live. `0` when the
    /// body has no type the episode knows (nothing to present).
    pub fn spell_morph_now(&self, key: u64, now: f64) -> Option<i32> {
        self.spell_morphs.get(&key).filter(|morph| morph.active(now)).map(|morph| morph.type_id)
    }

    /// FOUNDATION checkpoint 28: world body `key`'s propulsion window in radians - the value the
    /// script last wrote with `SetUnitPropWindow`, else its type's own (`MapData::spell_prop_window`,
    /// the `uprw` of `raw` or its parent's `propWin`). `raw` is the body's presented type, so a live
    /// morph reads its form's window ([`Self::spell_morph_raw`]).
    pub fn spell_prop_now(&self, map: &MapData, key: u64, raw: &str) -> Option<f32> {
        self.spell_prop_windows.get(&key).copied().or_else(|| map.spell_prop_window(raw))
    }

    /// FOUNDATION checkpoint 27: the rawcode key `key` is presented as at `now` - the morph's form
    /// while it is live, else `raw` (the body's own type). Every script-visible read of the body's
    /// type, abilities, classes, pools, speed, acquisition range and on-attack handler goes through
    /// this, so a morph is one answer in one place.
    pub fn spell_morph_raw(&self, key: u64, raw: &str, now: f64) -> String {
        match self.spell_morph_now(key, now) {
            Some(form) => crate::spell::rawcode(form),
            None => raw.to_owned(),
        }
    }

    /// FOUNDATION checkpoint 17: the dummy-cast buffs on world key `key` still active at `now`.
    pub fn spell_buffs_now(&self, key: u64, now: f64) -> BTreeMap<i32, crate::spell::Buff> {
        self.spell_buffs.get(&key).map(|m| m.iter().filter(|(_, b)| b.active(now)).map(|(id, b)| (*id, *b)).collect()).unwrap_or_default()
    }

    /// Whether world key `key` carries an active dummy-cast stun at `now`.
    pub fn spell_stunned(&self, key: u64, now: f64) -> bool {
        !self.spell_buffs.is_empty() && self.spell_buffs_now(key, now).values().any(|b| b.kind == crate::spell::BuffKind::Stun)
    }

    /// The movement-speed reduction of the active `Aslo` buffs on world key `key` at `now`
    /// (distinct buff ids add; one id holds one cast).
    pub fn spell_move_slow(&self, key: u64, now: f64) -> f64 {
        if self.spell_buffs.is_empty() {
            return 0.0;
        }
        self.spell_buffs_now(key, now)
            .values()
            .map(|b| match b.kind {
                crate::spell::BuffKind::Slow { move_speed, .. } => f64::from(move_speed),
                _ => 0.0,
            })
            .sum()
    }

    /// The damage-taken increase of the `Absk` buffs active on world key `key` at `now`: what a
    /// body's `berserk` cast adds to every hit it takes (FOUNDATION checkpoint 31). Distinct buff
    /// ids add, like the slow reader above.
    pub fn spell_damage_increase(&self, key: u64, now: f64) -> f64 {
        if self.spell_buffs.is_empty() {
            return 0.0;
        }
        self.spell_buffs_now(key, now)
            .values()
            .map(|b| match b.kind {
                crate::spell::BuffKind::Berserk { damage_taken } => f64::from(damage_taken),
                _ => 0.0,
            })
            .sum()
    }

    /// The movement-speed delta of every script dummy's aura covering `(x, y)` at `now`
    /// (FOUNDATION checkpoint 31). Auras add, the same way the item aura extents do.
    pub fn spell_aura_move(&self, x: f64, y: f64, now: f64) -> f64 {
        if self.spell_auras.is_empty() {
            return 0.0;
        }
        self.spell_auras
            .values()
            .filter(|a| a.covers(x, y, now))
            .map(|a| a.move_speed)
            .sum()
    }

    /// The attack speed bonus of army unit `uid`'s active `Ablo` buffs at `now` (distinct buff
    /// ids add; one id holds one cast).
    pub fn spell_attack_speed(&self, uid: u32, now: f64) -> f64 {
        self.spell_buffs_now(crate::spell::body_key(crate::spell::Body::Army(uid)), now)
            .values()
            .map(|b| match b.kind {
                crate::spell::BuffKind::Bloodlust { attack_speed } => f64::from(attack_speed),
                _ => 0.0,
            })
            .sum()
    }

    /// Current (mana, max mana) of army unit `uid` at game time `now`. `int` is a hero's current
    /// INT: the engine regenerates `umpr + INT * IntRegenBonus` per second (Warsmash `CUnit`
    /// :1063, `CAbilityHero` :406; FOUNDATION checkpoint 18). Engine-approx residual: an INT change
    /// since the pool's last write is applied to the whole interval.
    pub fn spell_mana_now(&self, map: &MapData, uid: u32, raw: &str, now: f64, int: Option<i64>) -> Option<(f32, f32)> {
        let (_, max, regen) = map.spell_mana(raw)?;
        let regen = regen + int.map_or(0.0, |int| int as f64 * map.misc.int_regen_bonus());
        let (mana, at) = *self.spell_mana.get(&uid)?;
        Some(((mana + regen * (now - at).max(0.0)).min(max) as f32, max as f32))
    }

    /// Story track enabled by the fidelity config (`off` is the oracle/golden path).
    pub fn story_enabled(&self) -> bool {
        self.config.story_track != "off"
    }

    /// `story_stats`: `n*` HP/armor from w3u plus the Player(5) techs `r7F` researches. The solo
    /// techs are `STORY_SOLO_TECHS = {R02K, R02R, R021}` and easy/normal add `R014/R00Y` or
    /// `R01E/R00Z` (`ordr/episode.py:871-872`, :929-934); `r7F` runs the three solo techs at
    /// `:68388-:68410`.
    pub fn story_stats(&self, index: usize) -> (f64, f64) {
        let raw = STAGES[index].unit;
        let mut techs: Vec<(&str, f64)> = vec![("R02K", 1.0), ("R02R", 1.0), ("R021", 1.0)];
        match self.config.difficulty {
            Difficulty::Easy => techs.extend([("R014", 1.0), ("R00Y", 1.0)]),
            Difficulty::Normal => techs.extend([("R01E", 1.0), ("R00Z", 1.0)]),
            _ => {}
        }
        let (hp_mult, armor_add) = self.map.tech_mods(raw, &techs);
        (
            self.map.real_or(raw, "uhpm", 0.0) * hp_mult,
            self.map.real_or(raw, "udef", 0.0) + armor_add,
        )
    }

    /// Spawn stage `index` at `Oc`: the body exists from this moment (`:34048` and the other
    /// `CreateUnit(Player(5),$6e30...,GetRectCenter(Oc),...)` lines).
    ///
    /// FOUNDATION checkpoint 24: the body's own creator is the map's spawn function
    /// (`STAGES[index].spawn_fn`), which cannot run here - a reset has no game clock and no VM. So the
    /// marker is left and the next combat tick runs the script ([`RoundCombat::spell_stage_spawn`]).
    fn story_spawn(&mut self, index: usize) {
        let (hp, armor) = self.story_stats(index);
        self.story_stage = index as i64;
        self.story_hp = hp;
        self.story_credit = 0.0;
        self.story_armor = armor;
        self.story_pending = -1;
        self.spell_stage_script = Some(index);
        self.spell_stage_subscribed = false;
    }

    /// Slowest positive `umvs` in the army (`env._speed` per unit): the order walk moves the army
    /// at the pace of its slowest mobile unit, the same rule [`EpisodeState::story_walk_seconds`]
    /// uses. `None` when the army is empty or every unit is immobile.
    pub fn army_speed(&self) -> Option<f64> {
        self.army
            .units
            .iter()
            .map(|unit| self.map.real_or(&unit.raw, "umvs", 0.0))
            .filter(|speed| *speed > 0.0)
            .reduce(f64::min)
    }

    /// Issue an army-wide `attack`/`patrol`/`smart` order. Only the movement component is
    /// modelled: from the current station on a straight line to the requested point. No combat,
    /// no patrol return leg and no smart contextual resolution is claimed.
    ///
    /// The per-unit `move:<uid>`/`stop:<uid>` tokens are oracle-only and stay refused here. The
    /// map has no player army-order record to transcribe: its only order-id reads are
    /// `:6050` `if GetIssuedOrderId()==OrderId("stop") then` and `:6053
    /// if GetIssuedOrderId()==OrderId("smart") then` inside the cast-effect body `AZt` (`:6036`),
    /// plus three order captures (`:10812` `set yR[SqF]=GetIssuedOrderId()`, `:23586`
    /// `set yR[vqF]=GetIssuedOrderId()`, `:58247` `set yR[jqF]=GetIssuedOrderId()`) that feed the
    /// cast clock. The one order-driven re-target helper, `fPt` (`:5224`), compares
    /// its `BPt` argument with `OrderId("attack")`/`OrderId("smart")` (`:5233`) and is called only
    /// from cast handlers with a stored cast slot, never from lane combat. The map also issues
    /// `patrol` nowhere. One station anchor therefore cannot express a per-unit order: the port
    /// keeps no per-unit traced position, and inventing one stationary point per unit would not be
    /// a map rule either.
    pub fn issue_army_order(&mut self, kind: OrderKind, destination: (f64, f64)) {
        if self.army_speed().is_none() {
            return;
        }
        // FOUNDATION checkpoint 26: a new order replaces whatever the script last wrote to a body
        // (`fPt`'s `holdposition`), the way the engine replaces a unit's current order.
        let keys: Vec<u64> = self.army.units.iter().map(|u| crate::spell::body_key(crate::spell::Body::Army(u.uid))).collect();
        for key in keys {
            self.spell_body_orders.remove(&key);
        }
        self.army_order = Some(ArmyOrder {
            kind,
            destination,
            points: vec![self.army_xy, destination],
        });
    }

    /// Advance the live order by one combat tick at the slowest mobile `umvs`. On arrival the
    /// order ends and the army holds the destination as its new station (the engine's own
    /// behaviour on order completion is not cited, so no `stop` order is claimed).
    pub fn advance_army_order(&mut self, dt: f64) {
        let Some(order) = self.army_order.clone() else {
            return;
        };
        let Some(speed) = self.army_speed() else {
            self.army_order = None;
            return;
        };
        let (_xy, _rest, _visited) = advance_along(self.army_xy, &order.points, speed * dt);
        self.army_xy = _xy;
        // Each unit walks the same polyline from its OWN position (`unit::advance_positions`), so
        // the anchor above and the per-unit stations advance on one rule and cannot drift.
        let rest = crate::unit::advance_positions(&mut self.army.units, &order.points, speed, dt);
        if rest.len() <= 1 {
            self.army_xy = order.destination;
            self.army_order = None;
        } else {
            self.army_order = Some(ArmyOrder {
                points: rest,
                ..order
            });
        }
    }

    /// `story_walk_seconds(army)` (`ordr/episode.py:1954-1960`): the slowest positive `umvs` in the
    /// army decides the walk, and an army with no mobile unit never engages (`None`).
    ///
    /// Read fresh each round, like `self.story_need` (`ordr/episode.py:2095`), so a slow unit bought
    /// after the round starts is not retro-charged.
    pub fn story_walk_seconds(&self) -> Option<f64> {
        let min_speed = self
            .army
            .units
            .iter()
            .map(|unit| self.map.real_or(&unit.raw, "umvs", 0.0))
            .filter(|speed| *speed > 0.0)
            .reduce(f64::min)?;
        crate::story::story_engage_seconds(min_speed)
    }

    /// `r7F` at game start (`:5197`, handler `Z7F` :34047-:34062): spawn `n000` and pay the first
    /// `set rv=rv+1` (`:34059`). Only runs when the story track is enabled.
    pub fn story_start(&mut self) {
        if !self.story_enabled() {
            return;
        }
        self.story_rv = 1;
        self.story_spawn(0);
    }

    /// Apply one hit to the live story body. The body receives `A04Q`'s damage-taken multiplier at
    /// the live `Rv` (`SetUnitAbilityLevel(x,$41303451,Rv)` at every spawn); `rv_level` is 21 on
    /// Lp 1-5 (`:5001`, `:5061`, `:5094`) and 16 on nightmare (`:5129`).
    pub fn damage_story_at(&mut self, amount: f64, attack: IncomingAttack, now: f64) -> bool {
        if !self.story_enabled() || self.lost || self.story_stage >= 14 || self.story_pending >= 0 {
            return false;
        }
        let rv = crate::story::rv_level(self.config.difficulty);
        // The map credits the raw `GetEventDamage` (`b7F` :36286-36301); overkill is clamped at
        // payout, so the running total is kept uncapped here like `episode.story_damage`.
        self.story_credit += amount;
        self.story_hp -= crate::story::stage_damage(amount, rv, attack);
        if self.story_hp > 0.0 {
            return false;
        }
        self.story_hp = 0.0;
        let killed = self.story_stage;
        // The stage body's death handler pays its full reward (`story_rewards.STAGES[k]`; e.g.
        // `L7F` :71398-71409 for n000). `pay_story_reward`
        // gates on `pays_stage_table`, so an off/legacy track pays nothing.
        self.pay_story_reward(killed as usize);
        // The `n00D` completion handler `Z4F` (`:28249`) also grants `R01S`
        // (`:28325 call SetPlayerTechResearched(Player(L4F),$52303153,1)`), and `H0AS` (모리아) is the
        // ticket whose `ureq` is `R01S`. Stages are killed in order, so this fires once.
        if killed == 11 {
            self.mission_techs.insert("R01S".to_owned());
        }
        // `ctx.story_travel = 0.0` at every completion (`ordr/episode.py:2362`, `:2449`): the next
        // stage body is a fresh walk from the lane waypoint.
        self.story_travel = 0.0;
        match killed {
            0..=11 => {
                // The next spawn body pays its own `set rv=rv+1` (STAGES[k+1].rv_line).
                self.story_rv += 1;
                self.story_spawn(killed as usize + 1);
            }
            12 => {
                // `U2F` calls `W2F` (:29452), whose `ForGroup(cO[gv[F2F]],LCt)` (:29420, `LCt` =
                // `m2F` :59124) gives every group hero 300 XP (FOUNDATION checkpoint 11).
                if self.config.profile == "autonomous" {
                    self.hero_xp_group(300.0);
                }
                // `U2F` :29447-:29476: n00B completion pays `rv+1` (:29454); Lp>=5 then starts the
                // 120 s Egghead appearance timer (:29469-:29474); Lp 3/4 have no Egghead.
                self.story_rv += 1;
                if matches!(
                    self.config.difficulty,
                    Difficulty::God | Difficulty::Nightmare
                ) {
                    self.story_stage = 13;
                    self.story_pending = 13;
                    self.story_egghead_at = Some(now + 120.0);
                } else {
                    self.story_stage = 14;
                }
            }
            13 => {
                // `a2F`'s `ForGroup(cO[gv[K2F]],XCt)` (:65197, `XCt` = `N7F` :21016): 300 XP to
                // every group hero (FOUNDATION checkpoint 11).
                if self.config.profile == "autonomous" {
                    self.hero_xp_group(300.0);
                }
                // `q2F` :65214-:65220 -> `a2F` :65124-:65136 pauses/destroys the 240 s timer.
                self.story_stage = 14;
                self.story_egghead_at = None;
                self.story_egghead_deadline = None;
            }
            _ => unreachable!("story_stage checked above"),
        }
        true
    }

    /// Egghead timers: `O2F` spawns `n009` after 120 s (`:22351-:22359`) and starts the 240 s
    /// kill deadline (`:38671-:38676`); `x7F` (:76598-:76609) eliminates all players on timeout.
    pub fn story_tick(&mut self, now: f64) {
        if !self.story_enabled() || self.lost {
            return;
        }
        if self.story_pending == 13 {
            if let Some(at) = self.story_egghead_at {
                if now + 1e-9 >= at {
                    self.story_spawn(13);
                    self.story_egghead_at = None;
                    self.story_egghead_deadline = Some(now + 240.0);
                }
            }
        }
        if let Some(deadline) = self.story_egghead_deadline {
            if now + 1e-9 >= deadline {
                self.lost = true;
                self.status = EpisodeStatus::Lost;
            }
        }
    }

    /// `Rqt` `:22047-:22094`: consumes one e0HP, creates `tO[Mto(0,12)]` and draws the `hQ` body.
    ///
    /// `qdt` is the ability holder's player id (`:22048
    /// local integer qdt=GetPlayerId(GetOwningPlayer(GetTriggerUnit()))`); the env models one
    /// player, so this opens lane 0.
    pub fn open_evolution(&mut self) {
        if self.evolution_wisps <= 0 {
            return;
        }
        self.evolution_wisps -= 1;
        // `:22069 call CreateUnit(Player(qdt),tO[Mto(0,12)],GetRectCenterX(Oj[qdt]),GetRectCenterY(Oj[qdt]),bj_UNIT_FACING)`: the
        // shared map OI, not the engine RNG.
        let index = if self.config.profile == "autonomous" {
            self.shared.mto(0, 12)
        } else {
            self.rng.randint(0, 12) as i32
        };
        let raw = EVOLUTION_TABLE[index as usize];
        let unit = self.make_unit(raw);
        self.army.add(unit).expect("evolution unit");
        // `:22070 set UQ[qdt]=PlaceRandomUnit(hQ,Player(PLAYER_NEUTRAL_PASSIVE),tqt,oqt,bj_UNIT_FACING)`:
        // one engine draw over the 32-member pool in add order (`:83572-:83603`, every weight 1.).
        let body = self.rng.choice(&self.map.pool("hQ"));
        // `:22077 set JQ[qdt]=0` only: the open body never writes `CQ`, and the script's only two
        // `CQ` writes (`:30470`, `:49386`) both set it true, so a re-opened lane stays blocked.
        let activated = self.evolution[0].activated;
        self.evolution[0] = EvolutionLane {
            exp: 0,
            body: Some(body),
            activated,
            timer: None,
        };
    }

    /// `Ult` `:30458-:30492`, the player-elimination teardown: kill `UQ`, set `CQ`, reset `JQ`.
    ///
    /// The map destroys no pending timer here, so `timer` is left untouched (contract section 6).
    pub fn evolution_eliminate(&mut self, lane: usize) {
        let Some(state) = self.evolution.get_mut(lane) else {
            return;
        };
        state.body = None;
        state.activated = true;
        state.exp = 0;
    }

    /// `UPo` SPo==1 (`:5688-:5693`) and `mco` (`:62207-:62222`): `Av=1` then the `pPo` retro grant
    /// (`:5679-:5685`), one e0IX per counted 조합 in the nine `xWo` counters. The round-end `o0o`
    /// hook calls this for a player who never picked a 항법 (`:62234-:62242`).
    pub fn mco_default(&mut self) {
        self.navigation = Some("일석이조".to_owned());
        let retro: i64 = self.fusion_counters.values().sum();
        if retro <= 0 {
            return;
        }
        if self.config.wisp_track == "held" {
            self.held_wisps += retro;
        } else {
            self.pending_wisps += retro;
        }
    }

    /// Remaining death credits (`wp[p]`). Named for the map's counter, not for deaths suffered.
    pub fn deaths_remaining(&self) -> i64 {
        self.deaths
    }

    /// Deaths actually suffered this episode: credits spent, not credits remaining.
    pub fn deaths_suffered(&self) -> i64 {
        self.deaths_lost
    }

    /// `env._ensure_ids`: assign ids to every uid-0 unit in army order.
    ///
    /// Python defers this to `mask()` / `observe()` / `_fuse_recipe`; [`Army::add`] is a plain
    /// append so a unit created and removed between two masks never consumes an id.
    pub fn ensure_ids(&mut self) {
        self.army.assign_ids().expect("unit ids");
    }

    /// `env.terminated`.
    pub fn terminated(&self) -> bool {
        self.lost || self.round >= self.end_round()
    }

    /// `episode.END_ROUND[difficulty]`.
    pub fn end_round(&self) -> u32 {
        match self.config.difficulty {
            Difficulty::Easy => 41,
            Difficulty::Normal => 51,
            _ => 66,
        }
    }

    pub fn step(&mut self, action: &Action) -> StepOutcome {
        crate::env::apply_action(self, action)
    }

    pub fn round_spawns(&self) -> Vec<LaneSpawn> {
        self.map
            .round_spawns(self.round, self.config.difficulty)
            .unwrap_or_default()
    }

    pub fn result(&self) -> EpisodeResult {
        let win = !self.lost && self.round >= self.end_round();
        let status = if self.lost {
            EpisodeStatus::Lost
        } else if win {
            EpisodeStatus::Cleared
        } else {
            EpisodeStatus::Running
        };
        EpisodeResult {
            seed: self.config.seed,
            difficulty: self.config.difficulty,
            rounds_cleared: self.round,
            status,
            reward: if self.lost {
                -1.0
            } else if win {
                1.0
            } else {
                0.0
            },
            win,
            final_count: self.line.len() as i64,
            deaths_left: self.deaths,
            ucz_map: win && self.qp == 0,
            ucz_strict: win && self.line.is_empty(),
            max_count: self.max_count,
            gold: i64::from(self.gold),
            wood: i64::from(self.lumber),
            fusions: self.fusions,
            procs: self.procs,
            researched: self.researched,
            high_made: 0,
            boss_timeout: self.boss_timeout,
            boss_damage_split: self.boss_damage_split,
            units: self
                .army
                .units
                .iter()
                .map(|unit| unit.raw.clone())
                .collect(),
        }
    }
}

// ---------------------------------------------------------------------------
// draw helpers shared with env
// ---------------------------------------------------------------------------

/// `episode.wisp_pick(rng, counts, picks)` — the compat path, `PyRandom`-backed.
pub fn wisp_pick(
    rng: &mut PyRandom,
    counts: &mut BTreeMap<String, i64>,
    picks: &mut i64,
    special: &str,
) -> String {
    const PO: [&str; 9] = [
        "h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006",
    ];
    if rng.randint(1, 10_000) <= 24 {
        return special.to_owned();
    }
    let pick = if (*picks + 1) % 2 == 0 {
        let first = rng.randint(0, 8) as usize;
        let mut second = rng.randint(0, 8) as usize;
        while second == first {
            second = rng.randint(0, 8) as usize;
        }
        let a = PO[first];
        let b = PO[second];
        if counts.get(a).copied().unwrap_or(0) <= counts.get(b).copied().unwrap_or(0) {
            a
        } else {
            b
        }
    } else {
        PO[rng.randint(0, 8) as usize]
    };
    *counts.entry(pick.to_owned()).or_insert(0) += 1;
    *picks += 1;
    pick.to_owned()
}

/// `Zyt` `:34977-:35006` on the shared `OI`: `episode.wisp_pick_mto`.
///
/// `Mto` (`:4111-:4119`) takes two bounds and no player argument, so every call steps the single
/// global `OI` stream. The draw sequence is drawn in exact map order: the `Mto(1,$2710)` special gate
/// first (always one draw, `:34977`), then the parity branch — odd `Oo+1` takes one `Mto(0,8)`
/// (`:35002`), even takes two (`:34981-:34982`) plus one per `Gyt==ryt` retry (`:34985`).
pub fn wisp_pick_shared(
    shared: &mut SharedOi,
    counts: &mut BTreeMap<String, i64>,
    picks: &mut i64,
    special: &str,
) -> String {
    const PO: [&str; 9] = [
        "h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006",
    ];
    if shared.mto(1, 10_000) <= 24 {
        return special.to_owned();
    }
    let pick = if (*picks + 1) % 2 == 0 {
        let first = shared.mto(0, 8) as usize;
        let mut second = shared.mto(0, 8) as usize;
        while second == first {
            second = shared.mto(0, 8) as usize;
        }
        let a = PO[first];
        let b = PO[second];
        if counts.get(a).copied().unwrap_or(0) <= counts.get(b).copied().unwrap_or(0) {
            a
        } else {
            b
        }
    } else {
        PO[shared.mto(0, 8) as usize]
    };
    *counts.entry(pick.to_owned()).or_insert(0) += 1;
    *picks += 1;
    pick.to_owned()
}

const EVOLUTION_TABLE: [&str; 13] = [
    "h00M", "h00A", "h00O", "h00C", "h00D", "h00I", "h00N", "h00E", "h00G", "h00J", "h00K", "h00L",
    "h00F",
];
/// `episode.UV`: the nine commons (also `episode.PO`).
pub const UV_RAWS: [&str; 9] = [
    "h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006",
];
const UV: [&str; 9] = [
    "h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006",
];
const TO: [&str; 13] = [
    "h00M", "h00A", "h00O", "h00C", "h00D", "h00I", "h00N", "h00E", "h00G", "h00J", "h00K", "h00L",
    "h00F",
];

/// `episode.supply_pick`.
pub fn supply_pick(rng: &mut PyRandom) -> String {
    if rng.randint(1, 1000) <= 10 {
        return "h060".to_owned();
    }
    if rng.randint(1, 100) <= 50 {
        return UV[(rng.randint(1, 9) - 1) as usize].to_owned();
    }
    TO[rng.randint(0, 12) as usize].to_owned()
}

/// `shop_h062.roll_h0ax`.
pub fn roll_h0ax(rng: &mut PyRandom) -> String {
    if rng.randint(1, 1000) <= 10 {
        return "h060".to_owned();
    }
    if rng.randint(1, 100) <= 50 {
        return UV[(rng.randint(1, 9) - 1) as usize].to_owned();
    }
    TO[rng.randint(0, 12) as usize].to_owned()
}

/// `episode.gamble_pick` (dnF / h06B).
pub fn gamble_pick(rng: &mut PyRandom, pools: &MapData) -> Option<String> {
    if rng.randint(1, 100) <= 15 {
        return None;
    }
    if rng.randint(1, 100) <= 2 {
        return Some("h060".to_owned());
    }
    if rng.randint(1, 100) <= 50 {
        return Some(UV[(rng.randint(1, 9) - 1) as usize].to_owned());
    }
    Some(rng.choice(&pools.pool("UU")))
}

/// `episode.high_gamble` (Loo / H0AZ).
pub fn high_gamble(rng: &mut PyRandom) -> i64 {
    if rng.randint(1, 100) > 30 {
        rng.randint(500, 4500)
    } else {
        rng.randint(300, 400)
    }
}

/// `episode.cheap_gamble` (Eoo / h06F).
pub fn cheap_gamble(rng: &mut PyRandom) -> i64 {
    if rng.randint(1, 100) > 25 {
        rng.randint(10, 50)
    } else {
        rng.randint(3, 5)
    }
}

/// `episode.armor_mult`.
pub fn armor_multiplier(armor: f64) -> f64 {
    if armor >= 0.0 {
        1.0 - (0.06 * armor) / (1.0 + 0.06 * armor)
    } else {
        2.0 - 0.94_f64.powf(-armor)
    }
}

/// `combat.damage_scale`.
pub fn damage_scale(a11s_level: i64) -> f64 {
    0.79 + 0.01 * a11s_level as f64
}

/// `FidelityConfig.trait_effect_track`: the two tracks the oracle accepts (`None` is a refusal).
pub fn parse_trait_track(name: &str) -> Option<TraitTrack> {
    match name {
        "verified" => Some(TraitTrack::Verified),
        "tooltip-experimental" => Some(TraitTrack::TooltipExperimental),
        _ => None,
    }
}

/// `combat.effective_a11s_level`.
pub fn effective_a11s_level(level: i64) -> i64 {
    level.clamp(0, 46)
}

/// `combat.rolled_factor`: one shared-OI step, `start + span * (oi / 0x7FFFFFFF)`.
pub fn rolled_factor(low: f64, high: f64, oi: &mut SharedOi) -> f64 {
    let start = if low < high { low } else { high };
    let mut span = high - low;
    if span < 0.0 {
        span = -span;
    }
    let step = oi.step();
    start + span * (f64::from(step) / f64::from(crate::rng::ROLL_MODULUS))
}

// ---------------------------------------------------------------------------
// damage / dps
// ---------------------------------------------------------------------------

pub fn expected_mult(map: &MapData, raw: &str) -> (f64, f64) {
    let mut mult = 1.0f64;
    let mut bonus = 0.0f64;
    if let Some(hits) = map.hits.get(raw) {
        for hit in hits {
            mult += hit.chance * (hit.mult - 1.0);
            bonus += hit.chance * hit.bonus;
        }
    }
    (mult, bonus)
}

/// The interval between two attacks by one attacker.
///
/// `war3map.w3a` A0IW and A0VI are both AIsx item attack-speed rows; their `Isx1@1` values are
/// 0.25 and 5.0, i.e. +25% and +500% attacks per second, so the interval divides by
/// `1 + item_as + Isx1`. `war3map.wts` STRING 11001 (A0QF's ubertip) states the unit's attack
/// speed is fixed at one per second and ignores every attack-speed increase or decrease, so a
/// carrier whose `uabi` names A0QF takes a flat 1.0 s instead. Both rules are engine data with no
/// script site and are gated to the autonomous profile, which keeps the compat golden replay
/// bit-identical.
/// `GetUnitAbilityLevel`: 0 when the unit lacks the ability.
fn script_ability_level(unit: &Attacker, ability: &str) -> u32 {
    if unit.has_ability(ability) {
        unit.ability_level(ability)
    } else {
        0
    }
}

/// `AIF` `:5394-:5411` for one `EVENT_UNIT_HERO_LEVEL` at `level`. `SetUnitAbilityLevel` on an
/// ability the unit lacks changes nothing, while the `ModifyHeroStat` adds still run.
fn hero_level_aif(unit: &mut Attacker, level: u32) {
    if level >= 16 && script_ability_level(unit, "A0L1") < 2 && unit.has_ability("A0L1") {
        unit.ability_levels.insert("A0L1".to_owned(), 2);
    }
    if level >= 20 && script_ability_level(unit, "A0RU") < 2 {
        if unit.has_ability("A0RU") {
            unit.ability_levels.insert("A0RU".to_owned(), 2);
        }
        if let Some(hero) = unit.hero.as_mut() {
            for index in 0..3 {
                hero.add_attribute(index, 10);
            }
        }
    }
    if level >= 24 && script_ability_level(unit, "A0KZ") < 2 && unit.has_ability("A0KZ") {
        unit.ability_levels.insert("A0KZ".to_owned(), 2);
    }
}

/// FOUNDATION checkpoint 11: the hero's primary-attribute attack bonus (autonomous only).
pub(crate) fn hero_damage(unit: &Attacker, map: &MapData, autonomous: bool) -> f64 {
    match (&unit.hero, autonomous) {
        (Some(hero), true) => hero.primary_damage(&map.misc),
        _ => 0.0,
    }
}

/// FOUNDATION checkpoint 11: the hero's AGI attack-speed fraction (autonomous only).
pub(crate) fn hero_attack_speed(unit: &Attacker, map: &MapData, autonomous: bool) -> f64 {
    match (&unit.hero, autonomous) {
        (Some(hero), true) => hero.attack_speed_bonus(&map.misc),
        _ => 0.0,
    }
}

/// `spell_as` is the unit's dummy-cast `Ablo` bonus (FOUNDATION checkpoint 17). While one is active
/// the summed bonus is held to the engine's [-0.9, 4] (Warsmash `CUnitAttack.java:186`); the clamp
/// is not applied to the other terms alone, so the autonomous profile's pre-checkpoint intervals
/// are unchanged (a recorded residual: `A0VI`'s +5 alone exceeds the engine cap).
fn attack_interval(unit: &Attacker, cd: f64, item_as: f64, aura_as: f64, spell_as: f64, autonomous: bool) -> f64 {
    if !autonomous {
        return cd / (1.0 + item_as);
    }
    if unit.has_ability("A0QF") {
        return 1.0;
    }
    let mut ability_as = 0.0;
    if unit.has_ability("A0IW") {
        ability_as += 0.25;
    }
    if unit.has_ability("A0VI") {
        ability_as += 5.0;
    }
    let mut bonus = item_as + ability_as + aura_as;
    if spell_as != 0.0 {
        bonus = (bonus + spell_as).clamp(-0.9, 4.0);
    }
    cd / (1.0 + bonus)
}

pub fn expected_proc_dps(map: &MapData, raw: &str, cd: f64) -> f64 {
    let Some(skill) = map.skills.get(raw) else {
        return 0.0;
    };
    let mean = (skill.lo + skill.hi) / 2.0;
    let targets = if skill.radius != 0.0 { 3.0 } else { 1.0 };
    skill.chance * (skill.damage * mean + skill.flat) * targets / cd.max(0.01)
}

/// `episode.unit_dps`.
pub fn unit_dps(map: &MapData, raw: &str, levels: &LevelState) -> f64 {
    let attacker = map
        .make_attacker(raw)
        .unwrap_or_else(|error| panic!("unit_dps({raw}): {error}"));
    let (mult, bonus) = expected_mult(map, raw);
    let average_dice = attacker.dice as f64 * (attacker.sides + 1) as f64 / 2.0;
    let base = attacker.dmg as f64 + map.upgrades.bonus(raw, levels) + average_dice;
    (base * mult + bonus) / attacker.cd.max(0.01) + expected_proc_dps(map, raw, attacker.cd)
}

/// `episode.prospective_levels`: every researchable upgrade raised to its reachable cap.
pub fn prospective_levels(map: &MapData, levels: &LevelState, have_r00h: bool) -> LevelState {
    let mut out = levels.clone();
    for id in &map.researchable {
        let Some(upgrade) = map.upgrades.ratx.get(id) else {
            continue;
        };
        let cap = if have_r00h || upgrade.req13.is_none() {
            upgrade.max
        } else {
            12
        };
        while out.get(id) < cap {
            map.upgrades.research(id, &mut out).ok();
        }
    }
    out
}

/// `episode.research_gain`.
pub fn research_gain(map: &MapData, army: &Army, id: &str, levels: &LevelState) -> f64 {
    let mut after = levels.clone();
    map.upgrades.research(id, &mut after).ok();
    let mut total = 0.0f64;
    for attacker in &army.units {
        total += (map.upgrades.bonus(&attacker.raw, &after)
            - map.upgrades.bonus(&attacker.raw, levels))
            / attacker.cd.max(0.01);
    }
    total
}

/// `episode.choose_next_upgrade` + `buy_upgrades` at a round start.
pub fn buy_upgrades(state: &mut EpisodeState) -> i64 {
    let map = state.map;
    let mut count = 0;
    loop {
        let mut best: Option<(f64, String, i64, i64)> = None;
        for id in &map.researchable {
            let level = state.levels.get(id);
            if !map
                .upgrades
                .can_research(id, level, state.have_r00h)
                .unwrap_or(false)
            {
                continue;
            }
            let Ok((gold, wood)) = map.upgrades.next_cost(id, level) else {
                continue;
            };
            if i64::from(state.gold) < gold || i64::from(state.lumber) < wood {
                continue;
            }
            let gain = research_gain(map, &state.army, id, &state.levels);
            if gain <= 0.0 {
                continue;
            }
            let score = gain / gold.max(1) as f64;
            if best
                .as_ref()
                .is_none_or(|(best_score, ..)| score > *best_score)
            {
                best = Some((score, id.clone(), gold, wood));
            }
        }
        let Some((_, id, gold, wood)) = best else {
            return count;
        };
        state.gold -= gold as i32;
        state.lumber -= wood as i32;
        map.upgrades.research(&id, &mut state.levels).ok();
        count += 1;
    }
}

// ---------------------------------------------------------------------------
// the round simulator
// ---------------------------------------------------------------------------

/// The map's `.5` second clocks, none of which is a cast clock.
///
/// * `Tk` is the spawn countdown: `:28078` `set Tk=35` (or `1` on a boss round), consumed by
///   `l0o` at `:58286` `set Tk=Tk-1` and stopped at `:58279` `if Tk==0 then`.
/// * `Rk` is the round clock: `:16553` `call TriggerRegisterTimerEvent(Rk,.5,true)` runs
///   `jH`, bound at `:79521` `set jH=function n0o`; `n0o` (`:29287`) evaluates the line limit and
///   spends a death credit at `:29318` `set wp[v0o]=wp[v0o]-1`. It never fires a spell event.
/// * the evolution fade is the unrelated `.02` timer (`:49403`).
///
/// Casts are not timer-driven at all. The script registers one SPELL_EFFECT handler
/// (`:85466` `call TriggerRegisterAnyUnitEventBJ(mdt,EVENT_PLAYER_UNIT_SPELL_EFFECT)`, condition
/// `Yb`, bound at `:79185` `set Yb=function gdt`) and `gdt` (`:53120`) dispatches by ability id at
/// :53121 `call TriggerEvaluate(LoadTriggerHandle(RF,12,GetSpellAbilityId()))`. The landing time
/// (`acas` + `ucpt`) and the cooldown (`acdn`) come from `war3map.w3a`/`war3map.w3u` plus the
/// engine's own cast timeline, so no map timer can advance a pending cast. That engine timeline is
/// why `env::apply_action_with` refuses `wait`.
const SPAWN_TICK: f64 = 0.5;
const CHECK_DELAY: f64 = 0.5;
// w3u H0AZ usma=7
const HIGH_STOCK: i64 = 7;
// w3u H0AZ usrg=9
const HIGH_RESTOCK: f64 = 9.0;
// w3u H0AZ ugol=500
const HIGH_COST: i64 = 500;
const HIGH_CAP: i64 = 35_000;
// w3u h06F usrg=11
const CHEAP_RESTOCK: f64 = 11.0;
// w3u h06F ugol=10
const CHEAP_COST: i64 = 10;

const DC: (f64, f64) = (-4960.0, 5632.0);
const LC: (f64, f64) = (-4992.0, 3456.0);
const AC: (f64, f64) = (-2560.0, 3456.0);
const VC: (f64, f64) = (-2560.0, 5632.0);

fn loop_segments() -> [((f64, f64), (f64, f64)); 4] {
    [(DC, LC), (LC, AC), (AC, VC), (VC, DC)]
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The `ATTACK_TYPE_*` constant a handler passed (`ConvertAttackType(n)`, common.j order).
fn spell_attack_kind(attack: i32) -> Option<crate::misc::AttackKind> {
    use crate::misc::AttackKind;
    Some(match attack {
        0 => AttackKind::Spells,
        1 => AttackKind::Normal,
        2 => AttackKind::Pierce,
        3 => AttackKind::Siege,
        4 => AttackKind::Magic,
        5 => AttackKind::Chaos,
        6 => AttackKind::Hero,
        _ => return None,
    })
}

/// `DAMAGE_TYPE_NORMAL` (`ConvertDamageType(4)`): the one damage type armour reduces. Hive "WC3's
/// Damage System": "Normal Physical ... takes Defense Value into account"; enhanced, universal
/// and magical damage types ignore it (Liquipedia "Damage Calculation" agrees for universal and
/// magic). FOUNDATION checkpoint 15.
const SPELL_DAMAGE_TYPE_NORMAL: i32 = 4;

/// FOUNDATION checkpoint 37: the `Aegr` row a JASS attack type takes - the same mapping the stage
/// body uses (`spell_damage`'s stage branch), so a lane row carrying `A04Q` is scaled by the same
/// `Def1`/`Def5` columns (base ability text: "damage taken from Piercing attacks ... and spells and
/// Magic attacks").
fn spell_incoming(attack: i32) -> crate::story::IncomingAttack {
    match spell_attack_kind(attack) {
        Some(crate::misc::AttackKind::Spells | crate::misc::AttackKind::Magic) => crate::story::IncomingAttack::Magic,
        Some(crate::misc::AttackKind::Pierce) => crate::story::IncomingAttack::Piercing,
        _ => crate::story::IncomingAttack::Other,
    }
}

/// Triggered damage before the target's own damage-taken modifiers: the attack type against the
/// defence type (`DamageBonus*`), then armour when the damage type is `DAMAGE_TYPE_NORMAL`.
fn spell_damage(map: &MapData, amount: f32, attack: i32, damage: i32, target_raw: &str, armor: f64) -> f64 {
    let bonus = match (spell_attack_kind(attack), map.defense_kind(target_raw)) {
        (Some(kind), Some(defense)) => map.misc.damage_bonus(kind, defense),
        _ => 1.0,
    };
    let reduce = if damage == SPELL_DAMAGE_TYPE_NORMAL {
        crate::misc::armor_multiplier_with(armor, map.misc.defense_armor())
    } else {
        1.0
    };
    f64::from(amount) * bonus * reduce
}

impl RoundCombat {
    /// FOUNDATION checkpoints 15-16: the bodies the spell layer sees. With an attacker, `units[0]`
    /// is that unit (standing at the stage on the story path, facing its target); then the rest of
    /// the army (`Player(0)`), every lane row (`Player(6)`) and the stage body (`Player(5)`)
    /// while it stands. Without one (timer callbacks) every army unit stands at its position.
    fn spell_world(
        &self,
        state: &EpisodeState,
        attack: Option<(usize, crate::spell::Body)>,
        layer: &crate::spell::SpellLayer,
        now: f64,
    ) -> Vec<crate::spell::WorldUnit> {
        use crate::spell::{body_key, lane_key, type_id, Body, WorldUnit};
        let map = self.map;
        let stage_xy = (f64::from(layer.stage_xy.0), f64::from(layer.stage_xy.1));
        let stage_up = state.story_enabled() && (0..14).contains(&state.story_stage) && state.story_pending < 0;
        let army_unit = |index: usize, at: (f64, f64), facing: f64| {
            let unit = &state.army.units[index];
            // FOUNDATION checkpoint 27: a live `metamorphosis` form replaces the body's own type for
            // every script-visible read - the type id, its abilities and classes, its pools, speed
            // and acquisition range (and the on-attack handler the caller looks up).
            let key = body_key(Body::Army(unit.uid));
            let form = state.spell_morph_now(key, now);
            let raw = state.spell_morph_raw(key, &unit.raw, now);
            let mut classes = map.spell_classes(&raw);
            if unit.hero.is_some() {
                classes.insert("hero".to_owned());
            }
            let life = state.spell_life_now(map, unit.uid, &raw, now);
            let buffs = state.spell_buffs_now(key, now);
            let mut abilities: BTreeMap<i32, i32> = match form.and_then(|form| map.forms.get(&form)) {
                // A form's own `uabi` at level 1: what a unit of that type starts with.
                Some(form_abilities) => form_abilities.clone(),
                // FOUNDATION checkpoint 30: a body of its own type starts with its type's own `uabi`
                // at level 1, the same rule. Checkpoint 30 needs it because `H0BX`/`H0BY`'s handlers
                // read `GetUnitAbilityLevel(u,$41305638)==2` and `IncUnitAbilityLevel` the row: with
                // the type's list presented, the level starts at the engine's 1 and the increment
                // makes it 2. The sample harness has always presented the attacker's `uabi` this way
                // (`spell::tests::sample_world`), so this makes the episode match its own pin.
                None => map.spell_uabi(&raw),
            };
            abilities.extend(unit.ability_levels.iter().map(|(id, level)| (type_id(id), *level as i32)));
            abilities.extend(buffs.iter().filter(|(id, _)| **id != 0).map(|(id, b)| (*id, b.level)));
            // FOUNDATION checkpoint 29: the levels a dispatch wrote to this body (`A04P`, `A04R`,
            // `A11S`) win over what the type starts with, exactly as the engine keeps them on the
            // unit; the VM handle of the attacking dispatch already saw the write in its own unit.
            if let Some(levels) = state.spell_ability_levels.get(&key) {
                abilities.extend(levels.iter().map(|(id, level)| (*id, *level)));
            }
            WorldUnit {
                body: Body::Army(unit.uid),
                key,
                type_id: type_id(&raw),
                owner: 0,
                x: at.0 as f32,
                y: at.1 as f32,
                facing: facing as f32,
                life: life.map_or(1.0, |l| l.0),
                max_life: life.map_or(1.0, |l| l.1),
                life_known: life.is_some(),
                abilities,
                classes,
                mana: state.spell_mana_now(map, unit.uid, &raw, now, unit.hero.as_ref().map(|h| h.attribute(2))),
                buffs,
                hero: unit.hero.as_ref().map(|h| (h.level as i32, [h.attribute(0), h.attribute(1), h.attribute(2)])),
                user_data: state.spell_user_data.get(&key).copied().unwrap_or(0),
                // FOUNDATION checkpoint 26: the body's current order. The port issues no order to
                // its army - a lane attack is the engine's auto-acquired attack, which answers 0 -
                // so the only order it can report is the one the script wrote (`fPt`'s
                // `holdposition`). While the episode walks the army under the player's own order
                // that order's id would be the answer, which the port does not hold (`None`).
                order: if state.army_order.is_none() {
                    Some(state.spell_body_orders.get(&key).copied().unwrap_or(0))
                } else {
                    None
                },
                move_speed: map.spell_move_speed(&raw),
                acquire_range: map.spell_acquire_range(&raw),
                prop_window: state.spell_prop_now(map, key, &raw),
                // FOUNDATION checkpoint 29: the default window is the row's own value, with no
                // script write applied (`GetUnitDefaultPropWindow`).
                prop_window_default: map.spell_prop_window_degrees(&raw),
            }
        };
        let mut units = Vec::new();
        if let Some((army_index, target)) = attack {
            let attacker = &state.army.units[army_index];
            let at = match target {
                Body::Stage => stage_xy,
                _ => attacker.position,
            };
            let aim = match target {
                Body::Lane(i) => state.line.get(i).map(|row| pos_at(row.position)).unwrap_or(at),
                _ => stage_xy,
            };
            let facing = (aim.1 - at.1).atan2(aim.0 - at.0).to_degrees();
            units.push(army_unit(army_index, at, facing));
        }
        for index in 0..state.army.units.len() {
            if attack.map(|(a, _)| a) == Some(index) {
                continue;
            }
            units.push(army_unit(index, state.army.units[index].position, 0.0));
        }
        let lane_raw = map.round_unit(self.r).unwrap_or_default();
        for (index, row) in state.line.iter().enumerate() {
            let raw = row.boss_raw.clone().unwrap_or_else(|| lane_raw.clone());
            let (x, y) = pos_at(row.position);
            let mut abilities = BTreeMap::new();
            // `:8592-:8593` A901 = lane tag, `:57269`-stamped A11S, `:52245-:52247` A902 on the
            // boss, and the `LEt` stack.
            abilities.insert(type_id("A901"), i32::from(row.a9a1));
            if row.a11s > 0 {
                abilities.insert(type_id("A11S"), effective_a11s_level(row.a11s) as i32);
            }
            if row.boss_raw.is_some() {
                abilities.insert(type_id("A902"), i32::from(row.a9a1));
            }
            if row.a04m > 0 {
                abilities.insert(crate::spell::A04M, row.a04m as i32);
            }
            let buffs = state.spell_buffs_now(lane_key(index, row.sid), now);
            abilities.extend(buffs.iter().filter(|(id, _)| **id != 0).map(|(id, b)| (*id, b.level)));
            // FOUNDATION checkpoint 29: a level the script wrote to this row (`A04P`, `A04R`,
            // `A11S`) is part of the row's abilities from then on.
            if let Some(levels) = state.spell_ability_levels.get(&lane_key(index, row.sid)) {
                abilities.extend(levels.iter().map(|(id, level)| (*id, *level)));
            }
            units.push(WorldUnit {
                body: Body::Lane(index),
                key: lane_key(index, row.sid),
                type_id: type_id(&raw),
                owner: 6,
                x: x as f32,
                y: y as f32,
                facing: 0.0,
                life: row.hp as f32,
                life_known: true,
                max_life: if row.max_hp > 0.0 { row.max_hp } else { row.hp } as f32,
                abilities,
                classes: map.spell_classes(&raw),
                mana: None,
                buffs,
                hero: None,
                user_data: state.spell_user_data.get(&lane_key(index, row.sid)).copied().unwrap_or(0),
                // A lane row walks under the lane model, not under an order: no claim.
                order: None,
                move_speed: map.spell_move_speed(&raw),
                acquire_range: map.spell_acquire_range(&raw),
                prop_window: state.spell_prop_now(map, lane_key(index, row.sid), &raw),
                prop_window_default: map.spell_prop_window_degrees(&raw),
            });
        }
        if stage_up {
            let index = state.story_stage as usize;
            let raw = crate::story::STAGES[index].unit;
            let mut abilities = BTreeMap::new();
            // `Z7F` `:34050-:34051`: A904, then A04Q at `Rv`.
            abilities.insert(type_id("A904"), 1);
            abilities.insert(type_id("A04Q"), crate::story::rv_level(state.config.difficulty) as i32);
            let buffs = state.spell_buffs_now(crate::spell::stage_body_key(index), now);
            abilities.extend(buffs.iter().filter(|(id, _)| **id != 0).map(|(id, b)| (*id, b.level)));
            if let Some(levels) = state.spell_ability_levels.get(&crate::spell::stage_body_key(index)) {
                abilities.extend(levels.iter().map(|(id, level)| (*id, *level)));
            }
            units.push(WorldUnit {
                body: Body::Stage,
                // One key per stage body: a later stage is a new unit (`Z7F` creates each).
                key: crate::spell::stage_body_key(index),
                type_id: type_id(raw),
                owner: 5,
                x: stage_xy.0 as f32,
                y: stage_xy.1 as f32,
                facing: 0.0,
                life: state.story_hp as f32,
                life_known: true,
                max_life: state.story_stats(index).0 as f32,
                abilities,
                classes: map.spell_classes(raw),
                mana: None,
                buffs,
                hero: None,
                user_data: state.spell_user_data.get(&crate::spell::stage_body_key(index)).copied().unwrap_or(0),
                // The stage body never moves, so "no order" is the whole claim.
                order: Some(state.spell_body_orders.get(&crate::spell::stage_body_key(index)).copied().unwrap_or(0)),
                move_speed: map.spell_move_speed(raw),
                acquire_range: map.spell_acquire_range(raw),
                prop_window: state.spell_prop_now(map, crate::spell::stage_body_key(index), raw),
                prop_window_default: map.spell_prop_window_degrees(raw),
            });
        }
        // FOUNDATION checkpoint 36: a facing the script wrote to a body wins over the geometry the
        // lists above give it (`SetUnitFacing`/`SetUnitFacingTimed`, `Effect::Facing`).
        for unit in units.iter_mut() {
            if let Some(facing) = state.spell_facings.get(&unit.key) {
                unit.facing = *facing;
            }
        }
        units
    }

    /// Apply a dispatch's effects: lane damage joins `lane` (the caller lands it), stage damage
    /// goes through `damage_story_at` (Def5 for spells/magic, Def1 for pierce), `A04M` writes land
    /// on the row.
    fn spell_apply(&self, state: &mut EpisodeState, effects: Vec<crate::spell::Effect>, lane: &mut BTreeMap<usize, f64>, now: f64, label: &str, source: Option<usize>) {
        use crate::spell::{Body, Effect};
        let map = self.map;
        let lane_raw = map.round_unit(self.r).unwrap_or_default();
        for effect in effects {
            match effect {
                Effect::Damage { target: Body::Lane(index), amount, attack, damage } => {
                    if let Some(row) = state.line.get(index) {
                        let raw = row.boss_raw.clone().unwrap_or_else(|| lane_raw.clone());
                        let key = crate::spell::lane_key(index, row.sid);
                        // FOUNDATION checkpoint 37: the two ladders `lEt` (`:9947`) and `OUt`
                        // (`:8512`) stack on this row when a dispatch writes them. `A04N` is a
                        // second armour ladder (0, -3, ... -30), so it joins the `A04M` term the
                        // row already carries; `A04Q` is the `Aegr` damage-taken row the stage
                        // carries (`story::a04q_damage_scale`), and a row that does not carry it
                        // (level 0) takes the hit unscaled. `Def1` is 1.0 at every level, so the
                        // piercing multiplier it names is a no-op and only `Def5` moves a number.
                        let level_of = |id: i32| {
                            state.spell_ability_levels.get(&key).and_then(|m| m.get(&id)).copied().unwrap_or(0).max(0) as u32
                        };
                        let armor = row.armor
                            + map.ladder_armor(crate::spell::A04M, row.a04m)
                            + map.ladder_armor(crate::spell::A04N, level_of(crate::spell::A04N))
                            + map.ladder_armor(crate::spell::A04O, level_of(crate::spell::A04O))
                            + map.ladder_armor(crate::spell::A04P, level_of(crate::spell::A04P));
                        // FOUNDATION checkpoint 37: the two damage-taken rows. `A04Q` is the `Aegr`
                        // row the stage carries (`Def1` for a piercing hit, `Def5` for a spells/magic
                        // one), `A04R` the `isr2` magic reduction `oUt` stacks; a row that carries
                        // neither (level 0 on both) takes the hit unscaled.
                        let a04q = level_of(crate::spell::A04Q);
                        let incoming = spell_incoming(attack);
                        let mut taken = if a04q == 0 { 1.0 } else { crate::story::a04q_damage_scale(a04q, incoming) };
                        if incoming == crate::story::IncomingAttack::Magic {
                            taken *= 1.0 + map.a04r_taken(level_of(crate::spell::A04R));
                        }
                        // FOUNDATION checkpoint 31: a body's own `berserk` buff raises what it
                        // takes, the way the A11Y machine's `A11Z` mark does for the same base.
                        let scale = 1.0 + state.spell_damage_increase(key, now);
                        *lane.entry(index).or_insert(0.0) += spell_damage(map, amount, attack, damage, &raw, armor) * scale * taken;
                    }
                }
                Effect::Damage { target: Body::Stage, amount, attack, damage } => {
                    if (0..14).contains(&state.story_stage) {
                        let raw = crate::story::STAGES[state.story_stage as usize].unit;
                        let key = crate::spell::stage_body_key(state.story_stage as usize);
                        let scale = 1.0 + state.spell_damage_increase(key, now);
                        let dealt = spell_damage(map, amount, attack, damage, raw, state.story_armor) * scale;
                        // `ATTACK_TYPE_NORMAL` is the spell type and `ATTACK_TYPE_MAGIC` magic:
                        // both take `Def5`; `ATTACK_TYPE_PIERCE` takes `Def1`.
                        let incoming = match spell_attack_kind(attack) {
                            Some(crate::misc::AttackKind::Spells | crate::misc::AttackKind::Magic) => crate::story::IncomingAttack::Magic,
                            Some(crate::misc::AttackKind::Pierce) => crate::story::IncomingAttack::Piercing,
                            _ => crate::story::IncomingAttack::Other,
                        };
                        // FOUNDATION checkpoint 24: the damage event comes first (the body's own
                        // script subscription), with the raw dispatched amount.
                        self.spell_stage_damaged(state, source, f64::from(amount), now);
                        state.damage_story_at(dealt, incoming, now);
                    }
                }
                Effect::Life { target: Body::Lane(index), value } => {
                    if let Some(row) = state.line.get_mut(index) {
                        row.hp = f64::from(value);
                        // A zero entry routes the row through the caller's death handling.
                        lane.entry(index).or_insert(0.0);
                    }
                }
                Effect::Life { target: Body::Army(uid), value } => {
                    state.spell_life.insert(uid, (f64::from(value), now));
                }
                Effect::Mana { target: Body::Army(uid), value } => {
                    state.spell_mana.insert(uid, (f64::from(value), now));
                }
                // FOUNDATION checkpoint 17: a dummy cast's buff, active from its landing time. A
                // stun or slow on a lane row is read by the walk (`spell_stunned`/`spell_move_slow`).
                Effect::Buff { key, id, buff, .. } => {
                    state.spell_buffs.entry(key).or_default().insert(id, buff);
                }
                // FOUNDATION checkpoint 31: a script dummy's aura. The dummy is not a body, so what
                // the episode keeps is the area (`spell_auras`, keyed by the dummy's identity) and
                // the lane walk reads it for whatever is inside it while it lasts.
                Effect::Aura { unit, source } => {
                    state.spell_auras.insert(unit, source);
                }
                // FOUNDATION checkpoint 33: a `SetPlayerState` write to a money counter. The purse
                // the episode owns is `Player(0)`'s ([`Body::Army`]'s owner), which is what
                // [`Self::spell_on_attack`] presents into the VM before the dispatch; a write to any
                // other player is the map's own computer player's purse and no episode number reads
                // it. Gold is the episode's `gold`; lumber its `lumber`.
                Effect::PlayerState { player: 0, state: slot, value } => match slot {
                    crate::spell::PLAYER_STATE_RESOURCE_GOLD => state.gold = value,
                    crate::spell::PLAYER_STATE_RESOURCE_LUMBER => state.lumber = value,
                    _ => {}
                },
                // Every other player's purse is the map's own.
                Effect::PlayerState { .. } => {}
                // FOUNDATION checkpoint 35: `SetPlayerTechResearched` on `Player(0)` - the episode's
                // own upgrade levels, the table its attack-damage bonus reads
                // (`map.upgrades.bonus(raw, levels)`). A write to any other player's table is the
                // map's own (the stage's and the lane's starting techs).
                Effect::Tech { player: 0, upgrade, level } => {
                    state.levels.0.insert(crate::spell::rawcode(upgrade), i64::from(level));
                }
                Effect::Tech { .. } => {}
                // FOUNDATION checkpoint 22: `SetUnitUserData` on a world body. The slot changes no
                // unit number (common.j :19417); the map keeps per-player tallies in `oM[...]`
                // indexed by it (the 13 damage meters of checkpoint 20).
                Effect::UserData { key, value, .. } => {
                    state.spell_user_data.insert(key, value);
                }
                // FOUNDATION checkpoint 26: `IssueImmediateOrder(body,"holdposition")` from `fPt`
                // (`:5224`). The engine keeps it as the body's current order; the port records it
                // per body so a later `GetUnitCurrentOrder` answers it (`spell_body_orders`).
                Effect::Order { key, id, .. } => {
                    state.spell_body_orders.insert(key, id);
                }
                // FOUNDATION checkpoint 28: `SetUnitPropWindow(u, radians)` on a world body. The
                // map's only write is 64° (`SetUnitPropWindowBJ(u,64.)`, `:7755` and 7 more) as its
                // own busy flag; the episode keeps the value so the next attack's guard reads it.
                Effect::PropWindow { key, value, .. } => {
                    state.spell_prop_windows.insert(key, value);
                }
                // FOUNDATION checkpoint 36: `SetUnitFacing`/`SetUnitFacingTimed` on a world body. The
                // map turns a body toward a spell's own direction while the animation runs, so the
                // value is kept per body and `spell_world` presents it to the next dispatch.
                Effect::Facing { key, value, .. } => {
                    state.spell_facings.insert(key, value);
                }
                // FOUNDATION checkpoint 37: `SetUnitX`/`SetUnitY` on an army body. The engine moves
                // the unit (`common.j` :16905: "This is a low level call and ignores all pathing"),
                // so the episode moves the unit's own station - the coordinate `spell_world` presents
                // and the point its walk continues from - instead of keeping a presentation value
                // beside it. The write is refused for a lane row and the stage ([`Caps::body_motion`]),
                // whose positions are the lane track and the stage point.
                Effect::Position { target: Body::Army(uid), x, y, .. } => {
                    if let Some(unit) = state.army.get_mut(uid) {
                        unit.position = (f64::from(x), f64::from(y));
                    }
                }
                // FOUNDATION checkpoint 24: the stage body's two ability writes are its own spawn
                // function's (`Z7F` `:34051-:34052`), and the body is already presented with them
                // (`spell_world`: `A904` 1, `A04Q` `story::rv_level`), so the write is answered and
                // changes nothing: the map's `Rv` (the `A04Q` level, 21 or 16 on nightmare) is the
                // level the body already carries. FOUNDATION checkpoint 25 checked the premise: the
                // map's `rv` (:640) is the spawn counter and a *different* global, so `set
                // rv=rv+1` at the end of each spawn function does not move `Rv`. See
                // `engine-external:jass-case-sensitive`.
                Effect::Level { target: Body::Stage, ability, .. } if ability == crate::spell::A904 || ability == crate::spell::A04Q => {}
                // FOUNDATION checkpoint 29: an ability level written on a world body. The level is
                // kept per body key so a later `GetUnitAbilityLevel` answers it, and the two rows the
                // lane model reads land on their row field as well: `A04M`'s armour ladder (`LEt`,
                // checkpoint 12) and `A11S`, the row's damage-taken ability (`damage_scale`). `A04P`
                // and `A04R` keep only the level: their own engine effects (a second armour ladder,
                // the `isr2` magic-damage ladder) are residuals of this checkpoint, recorded in the
                // notes, not terms of the lane model.
                Effect::Level { target, key, ability, level } => {
                    state.spell_ability_levels.entry(key).or_default().insert(ability, level);
                    if let Body::Lane(index) = target {
                        if let Some(row) = state.line.get_mut(index) {
                            if ability == crate::spell::A04M {
                                row.a04m = level.max(0) as u32;
                            } else if ability == crate::spell::A11S {
                                row.a11s = i64::from(level).max(0);
                            }
                        }
                    }
                }
                // FOUNDATION checkpoint 27: a `metamorphosis` cast swapped the body's type. The
                // episode keeps the form and presents it until it expires (or for good, when the
                // row's `ahdu` is 0 - `MorphForm::until` is then `None`).
                Effect::Morph { key, from, to, until, .. } => {
                    state.spell_morphs.insert(key, crate::spell::MorphForm { type_id: to, back_to: from, until });
                }
                // `UnitRemoveBuffs(u, false, true)`: the landed negative buffs go, a lane row's
                // `A0VF` stun with them; a bolt still in flight lands afterwards.
                Effect::Unbuff { target, key, negative: true, .. } => {
                    if let Some(m) = state.spell_buffs.get_mut(&key) {
                        m.retain(|_, b| !(b.kind.negative() && b.from <= now));
                    }
                    if let Body::Lane(index) = target {
                        if let Some(row) = state.line.get_mut(index) {
                            row.a11y.stunned_until = row.a11y.stunned_until.min(now);
                        }
                    }
                }
                other => state.spell_errors.push(format!("{label}: unapplied {other:?}")),
            }
        }
    }

    /// FOUNDATION checkpoints 15-16: run the attacker type's own on-attack handler (`tLt`
    /// `:70779` via `ILt` `:85273-:85278`) in the map interpreter. Returns true when the handler
    /// ran to completion on modelled natives, so the caller skips the fixed `SKILL_ROWS` proc; a
    /// path that reaches an unmodelled native is rolled back (counted in `spell_rollbacks`) and
    /// the fixed proc runs as before.
    fn spell_on_attack(
        &mut self,
        state: &mut EpisodeState,
        army_index: usize,
        target: crate::spell::Body,
        hits: &mut BTreeMap<usize, f64>,
        now: f64,
    ) -> bool {
        use crate::spell::Effect;
        if state.config.profile != "autonomous" {
            return false;
        }
        let map = self.map;
        let Ok(layer) = map.spell_layer() else {
            return false;
        };
        let raw = state.army.units[army_index].raw.clone();
        // FOUNDATION checkpoint 27: an attacker in a live `metamorphosis` form is that form's type,
        // so the map's own `tLt` lookup (`:70779`, by the attacker's type id) answers the form's
        // handler.
        let key = crate::spell::body_key(crate::spell::Body::Army(state.army.units[army_index].uid));
        let raw = state.spell_morph_raw(key, &raw, now);
        let Some(handler) = layer.handlers.get(&raw) else {
            return false;
        };
        if !layer.enabled(&raw) {
            return false;
        }
        // `Mto` (`:4114`) would draw the engine's `GetRandomInt` on OI == 0; not modelled.
        if state.shared.state() == 0 {
            return false;
        }
        state.spell_mana_init(map, now);
        state.spell_life_init(map, now);
        let units = self.spell_world(state, Some((army_index, target)), layer, now);
        let max_level = layer.body_ability_levels.clone();
        let mut oi = state.shared.state();
        let vm = std::sync::Arc::make_mut(state.spell_vm.get_or_insert_with(|| layer.init.clone()));
        // FOUNDATION checkpoint 33: the purse a dispatch reads is the episode's own. The map's player
        // 0 is the army's owner (`spell_world` presents it that way), so `GetPlayerState(Player(0),…)`
        // must answer the episode's gold and lumber, and `SetPlayerState`'s write lands back on them
        // through [`Effect::PlayerState`] in `spell_apply`.
        vm.player_states.insert((0, crate::spell::PLAYER_STATE_RESOURCE_GOLD), state.gold);
        vm.player_states.insert((0, crate::spell::PLAYER_STATE_RESOURCE_LUMBER), state.lumber);
        // FOUNDATION checkpoint 35: the same presentation for the tech table. The levels the episode
        // owns (`LevelState`: the map's own start-level function's grants plus every research the
        // episode ran) are what `GetPlayerTechCount(Player(0), id, flag)` must answer, and a write
        // comes back through [`Effect::Tech`].
        for (id, level) in &state.levels.0 {
            vm.player_techs.insert((0, crate::spell::type_id(id)), *level as i32);
        }
        let rng = &mut state.rng;
        let mut draw = || rng.random();
        let dispatch = layer.on_attack(vm, &units, target, &max_level, &mut oi, now, &mut draw);
        state.spell_dispatches += 1;
        if let Some(native) = dispatch.unsupported {
            *state.spell_rollbacks.entry(native).or_insert(0) += 1;
            return false;
        }
        state.shared = SharedOi::new(oi);
        if let Some(error) = dispatch.error {
            state.spell_errors.push(format!("{raw} {} :{}: {error}", handler.name, handler.line));
            return false;
        }
        if dispatch.effects.iter().any(|e| matches!(e, Effect::Damage { .. })) {
            state.procs += 1;
        }
        let label = format!("{raw} {}", handler.name);
        self.spell_apply(state, dispatch.effects, hits, now, &label, Some(army_index));
        true
    }

    /// FOUNDATION checkpoint 16: fire the spell layer's timers and delayed point damage due by
    /// game time `self.round_game_t0 + t`, then land their lane damage (row deaths handled as in
    /// the attack loop). Runs before the lane attacks of the tick.
    fn spell_timers(&mut self, state: &mut EpisodeState, t: f64) {
        if state.config.profile != "autonomous" {
            return;
        }
        match state.spell_vm.as_deref() {
            Some(vm) if crate::spell::SpellLayer::pending(vm) => {}
            _ => return,
        }
        let map = self.map;
        let Ok(layer) = map.spell_layer() else {
            return;
        };
        let now = self.round_game_t0 + t;
        state.spell_mana_init(map, now);
        state.spell_life_init(map, now);
        let units = self.spell_world(state, None, layer, now);
        let max_level = layer.body_ability_levels.clone();
        let mut oi = state.shared.state();
        let Some(arc) = state.spell_vm.as_mut() else { return };
        let vm = std::sync::Arc::make_mut(arc);
        // FOUNDATION checkpoint 33: the same presentation a dispatch gets (see `spell_on_attack`).
        vm.player_states.insert((0, crate::spell::PLAYER_STATE_RESOURCE_GOLD), state.gold);
        vm.player_states.insert((0, crate::spell::PLAYER_STATE_RESOURCE_LUMBER), state.lumber);
        // FOUNDATION checkpoint 35: and the same tech presentation.
        for (id, level) in &state.levels.0 {
            vm.player_techs.insert((0, crate::spell::type_id(id)), *level as i32);
        }
        let rng = &mut state.rng;
        let mut draw = || rng.random();
        let dispatch = layer.run_timers(vm, &units, now, &max_level, &mut oi, &mut draw);
        state.shared = SharedOi::new(oi);
        state.spell_timer_fires += u64::from(dispatch.fired);
        for native in dispatch.rolled_back {
            *state.spell_rollbacks.entry(format!("timer:{native}")).or_insert(0) += 1;
        }
        if let Some(error) = dispatch.error {
            state.spell_errors.push(format!("timer: {error}"));
        }
        let mut lane = BTreeMap::new();
        self.spell_apply(state, dispatch.effects, &mut lane, now, "timer", None);
        let mut indices: Vec<usize> = lane.keys().copied().collect();
        indices.sort_unstable_by(|a, b| b.cmp(a));
        for index in indices {
            let amount = lane[&index] * state.line[index].a11y.damage_taken(now);
            state.combat_log.push(crate::lane::CombatHit { attacker: 0, target: index as u32, damage: amount as f32 });
            state.line[index].hp -= amount;
            if state.line[index].hp <= 0.0 {
                let dead = state.line.remove(index);
                self.lane_row_died(state, &dead, t);
            }
        }
    }

    /// FOUNDATION checkpoint 24: run the map's own stage-spawn function for the body the episode
    /// just brought up (`STAGES[index].spawn_fn`, `Z7F` :34047 for `n000`). `story_spawn` cannot do
    /// it (no game clock, no VM at reset), so it leaves `spell_stage_script` and the first combat
    /// tick spends it here - before that tick's lane attacks, so the body's script-created
    /// `EVENT_UNIT_DAMAGED` subscription exists before any hit can land on it.
    fn spell_stage_spawn(&self, state: &mut EpisodeState, t: f64) {
        if state.config.profile != "autonomous" {
            return;
        }
        let Some(index) = state.spell_stage_script else {
            return;
        };
        if !(0..14).contains(&state.story_stage) || state.story_stage as usize != index || state.story_pending >= 0 {
            return;
        }
        let map = self.map;
        let Ok(layer) = map.spell_layer() else {
            return;
        };
        state.spell_stage_script = None;
        let now = self.round_game_t0 + t;
        state.spell_mana_init(map, now);
        state.spell_life_init(map, now);
        let units = self.spell_world(state, None, layer, now);
        let max_level = {
            let mut m = layer.body_ability_levels.clone();
            m.insert(crate::spell::A04Q, crate::story::A04Q_LEVELS as i32);
            m
        };
        let mut oi = state.shared.state();
        let Some(arc) = state.spell_vm.as_mut() else {
            return;
        };
        let vm = std::sync::Arc::make_mut(arc);
        let rng = &mut state.rng;
        let mut draw = || rng.random();
        let dispatch = layer.run_stage_spawn(layer.caps, vm, &units, &max_level, index, &mut oi, now, &mut draw);
        state.shared = SharedOi::new(oi);
        if let Some(native) = dispatch.unsupported {
            *state.spell_rollbacks.entry(format!("stage-spawn:{native}")).or_insert(0) += 1;
            return;
        }
        if let Some(error) = dispatch.error {
            state.spell_errors.push(format!("stage {index} spawn: {error}"));
            return;
        }
        let mut lane = BTreeMap::new();
        self.spell_apply(state, dispatch.effects, &mut lane, now, "stage spawn", None);
        if !lane.is_empty() {
            state.spell_errors.push(format!("stage {index} spawn: damage to the lane"));
        }
        // Did the script actually register a damage subscription on the body it created?
        let key = crate::spell::stage_body_key(index);
        let mut subscribed = false;
        if let Some(vm) = state.spell_vm.as_deref() {
            if let Some(&handle) = vm.host_units.get(&key) {
                subscribed = !crate::jass_vm::Exec::unit_triggers(vm, handle, layer.damaged).is_empty();
            }
        }
        state.spell_stage_subscribed = subscribed;
    }

    /// FOUNDATION checkpoint 24: fire the live stage body's `EVENT_UNIT_DAMAGED` subscription - the
    /// one its own spawn function registered on that exact handle (`Z7F` :34055,
    /// `TriggerRegisterUnitEvent` :4166-) - with the hit's amount and the attacking army unit as the
    /// damage source. It runs before the hit is applied, the way the engine's damage event does.
    ///
    /// A dispatch that reaches an unmodelled native is rolled back as always and counted under
    /// `stage:<native>`; its effects are applied through `spell_apply`, and a damage they deal to the
    /// stage does not open a second event (`spell_stage_event_open`).
    fn spell_stage_damaged(&self, state: &mut EpisodeState, source: Option<usize>, amount: f64, now: f64) {
        if state.config.profile != "autonomous" || state.spell_stage_event_open || !state.spell_stage_subscribed {
            return;
        }
        if !(0..14).contains(&state.story_stage) || state.story_pending >= 0 {
            return;
        }
        let map = self.map;
        let Ok(layer) = map.spell_layer() else {
            return;
        };
        let index = state.story_stage as usize;
        let attacker = source.and_then(|i| state.army.units.get(i).map(|u| u.uid));
        state.spell_mana_init(map, now);
        state.spell_life_init(map, now);
        let units = self.spell_world(state, None, layer, now);
        let max_level = {
            let mut m = layer.body_ability_levels.clone();
            m.insert(crate::spell::A04Q, crate::story::A04Q_LEVELS as i32);
            m
        };
        let mut oi = state.shared.state();
        let Some(arc) = state.spell_vm.as_mut() else {
            return;
        };
        let vm = std::sync::Arc::make_mut(arc);
        let rng = &mut state.rng;
        let mut draw = || rng.random();
        let Some(stage) = crate::spell::SpellLayer::body_handle(vm, &units, crate::spell::stage_body_key(index)) else {
            return;
        };
        let mut attacker_handle = None;
        if let Some(uid) = attacker {
            attacker_handle = crate::spell::SpellLayer::body_handle(vm, &units, crate::spell::body_key(crate::spell::Body::Army(uid)));
        }
        let ctx = crate::jass_vm::EventCtx {
            trigger_unit: Some(stage),
            damage: amount as f32,
            damage_source: attacker_handle,
            ..Default::default()
        };
        let dispatch = layer.on_unit_event(layer.caps, vm, &units, &max_level, stage, layer.damaged, ctx, &mut oi, now, &mut draw);
        state.shared = SharedOi::new(oi);
        state.spell_stage_events += 1;
        if let Some(native) = dispatch.unsupported {
            *state.spell_rollbacks.entry(format!("stage:{native}")).or_insert(0) += 1;
            return;
        }
        if let Some(error) = dispatch.error {
            state.spell_errors.push(format!("stage damage event: {error}"));
            return;
        }
        state.spell_stage_event_open = true;
        let mut lane = BTreeMap::new();
        self.spell_apply(state, dispatch.effects, &mut lane, now, "stage event", source);
        state.spell_stage_event_open = false;
        if !lane.is_empty() {
            state.spell_errors.push("stage damage event: damage to the lane".to_owned());
        }
    }
}
/// `episode.pos_at`.
pub fn pos_at(distance: f64) -> (f64, f64) {
    let segments = loop_segments();
    let perimeter: f64 = segments.iter().map(|(a, b)| dist(*a, *b)).sum();
    let mut s = distance % perimeter;
    for (a, b) in segments {
        let length = dist(a, b);
        if s <= length {
            let t = s / length;
            return (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        }
        s -= length;
    }
    DC
}

/// `EpisodeEnv._advance`: one whole round, then the round-end bookkeeping.
pub fn advance(state: &mut EpisodeState) {
    run_round(state);
    advance_end(state);
}

/// `RoundCombat` constructor + `advance_to(inf)` + `finish()` (round step mode).
pub fn run_round(state: &mut EpisodeState) {
    state.combat_log.clear();
    state.boss_damage_split = (0.0, 0.0);
    // `qfo` (`:66157`, round-start handler): `elseif Hfo==15 then` grants `R00G` to every player and
    // announces "깅 제압 미션 활성화" (`:66166-:66171`). `Dk` is the round about to be played, so the
    // 깅 ticket `H0AU` (w3u `ureq=R00G`) becomes purchasable from round 15 on.
    if state.round == 15 {
        state.mission_techs.insert("R00G".to_owned());
    }
    // `Sj`'s timer (`:77155`/`:77152`) runs on the map clock, so a round either finishes the
    // 포네그리프 channel or charges it. `Aao` (`:6060-:6078`) is the completion body.
    if state.ponegryph_in_progress {
        let round_seconds = f64::from(state.config.round_seconds(state.round));
        state.ponegryph_seconds_left -= round_seconds;
        if state.ponegryph_seconds_left <= 0.0 {
            crate::env::finish_glyph_channel(state);
        }
    }
    let mut combat = RoundCombat::new(state);
    combat.advance_to(state, f64::INFINITY);
    combat.finish(state);
}

/// One resumable combat round: `episode.RoundCombat`.
///
/// The constructor binds the army, resources and line by reference (Python shares those
/// containers live); every scalar the oracle only writes back in `finish()` is kept here until
/// then, so an event-mode observation between decisions sees exactly the oracle's values.
#[derive(Debug, Clone)]
pub struct RoundCombat {
    map: &'static MapData,
    pub r: u32,
    difficulty: Difficulty,
    dt: f64,
    length: f64,
    /// Next tick time (the tick grid is t = 0, dt, 2dt, ...).
    pub t: f64,
    /// Latest advance_to target; targets may not go backwards.
    pub requested: f64,
    pub loop_done: bool,
    finished: bool,
    spawns: Vec<(String, f64, f64, i64)>,
    next_spawn: f64,
    spawn_i: usize,
    boss_raw: Option<String>,
    /// The boss's full health for this round, kept so `finish()` can report the remaining fraction
    /// instead of a raw HP number the learner has no table for.
    boss_max_hp: f64,
    check_t: f64,
    checked: bool,
    cap_t: f64,
    auto_shop: bool,
    multi_cache: BTreeMap<String, (i64, f64)>,
    auras: Vec<(String, DataAura)>,
    aura_extents: Vec<(String, DataAuraExtent, f64)>,
    aura_dirty: bool,
    ub: BTreeMap<String, f64>,
    bpos: BTreeMap<UnitId, (f64, f64)>,
    max_count: i64,
    deaths: i64,
    deaths_lost: i64,
    lost: bool,
    high: i64,
    high_t: f64,
    high_won: i64,
    cheap: i64,
    cheap_t: f64,
    graduated: bool,
    have_r00h: bool,
    pub researched: i64,
    boss_timeout: bool,
    /// Game time at the round start, for the evolution timer's decision-point advances.
    pub round_game_t0: f64,
    /// `self.story_need` (`ordr/episode.py:2095`): the cited walk to the stage, snapshotted at round
    /// start from the slowest positive `umvs`. `None` when the track is not `cited-route` or no unit
    /// is mobile; the story phase then never engages.
    story_need: Option<f64>,
}

impl RoundCombat {
    /// `episode.RoundCombat.__init__` for the subset the compat profile reaches.
    pub fn new(state: &mut EpisodeState) -> Self {
        let map = state.map;
        let r = state.round;
        let difficulty = state.config.difficulty;
        let dt = state.config.dt;
        let length = f64::from(state.config.round_seconds(r));
        let spawns = match map.round_spawn_units(r, difficulty) {
            Ok(spawns) => spawns,
            Err(error) => panic!("round {r} spawns: {error}"),
        };
        let n_spawn = spawns.len();
        let boss_raw = if (r <= 50 && r.is_multiple_of(10)) || (r > 50 && r.is_multiple_of(5)) {
            map.boss_ids.get(&r).cloned()
        } else {
            None
        };
        let check_t = SPAWN_TICK * (n_spawn as f64 + 1.0) + CHECK_DELAY;
        let auto_research = state.config.auto_research;
        let auto_shop = state.config.auto_shop;
        let mut researched = state.researched;
        if auto_research {
            researched += buy_upgrades(state);
        }
        // `self.story_need = story_walk_seconds(army) if story_track == 'cited-route' else None`
        // (`ordr/episode.py:2095`). The walk is measured at round start against the army that exists
        // then, exactly like the oracle (units bought mid-round are not retro-charged).
        let story_need = if state.config.story_track == "cited-route" {
            state.story_walk_seconds()
        } else {
            None
        };
        for attacker in &mut state.army.units {
            attacker.ready = 0.0;
            // The round clock `t` restarts at zero, so rebase an outstanding stun onto it rather than
            // dropping it: `remaining` is the duration the buff still owes, and a cast made between
            // rounds has to hold into this one. `ready` is reset, because it is the round's own
            // cooldown grid; a stun is a duration the map applied and is not.
            let remaining = attacker.stun.remaining(attacker.stun.now());
            attacker.stun = crate::lane::Stun::at(0.0);
            attacker.stun.apply(remaining);
        }
        let multi_cache: BTreeMap<String, (i64, f64)> = state
            .army
            .units
            .iter()
            .map(|unit| {
                (
                    unit.raw.clone(),
                    map.multis.get(&unit.raw).copied().unwrap_or((0, 0.0)),
                )
            })
            .collect();
        let mut combat = Self {
            map,
            r,
            difficulty,
            dt,
            length,
            t: 0.0,
            requested: 0.0,
            loop_done: false,
            finished: false,
            spawns,
            next_spawn: SPAWN_TICK,
            spawn_i: 0,
            boss_raw,
            check_t,
            checked: false,
            cap_t: 0.0,
            auto_shop,
            multi_cache,
            auras: Vec::new(),
            aura_extents: Vec::new(),
            aura_dirty: true,
            ub: BTreeMap::new(),
            bpos: BTreeMap::new(),
            max_count: state.max_count,
            deaths: state.deaths,
            deaths_lost: state.deaths_lost,
            lost: state.lost,
            high: state.high,
            high_t: state.high_t,
            high_won: state.high_won,
            cheap: state.cheap,
            cheap_t: state.cheap_t,
            graduated: state.graduated,
            have_r00h: state.have_r00h,
            researched,
            boss_timeout: state.boss_timeout,
            boss_max_hp: 0.0,
            round_game_t0: state.game_time,
            story_need,
        };
        // Python is `if not (self.t < self.length)`. The NaN guard keeps that exact
        // three-valued behaviour while making the comparison explicit.
        if combat.t.is_nan() || combat.t >= combat.length {
            combat.loop_done = true;
        }
        combat
    }

    /// `advance_to`: run every remaining tick whose tick time is below min(t_stop, length).
    pub fn advance_to(&mut self, state: &mut EpisodeState, t_stop: f64) {
        if self.finished {
            panic!("round already finished");
        }
        if t_stop < self.requested {
            panic!("cannot advance backwards: {t_stop} < {}", self.requested);
        }
        self.requested = t_stop;
        while !self.loop_done && self.t < t_stop {
            if self.tick(state) {
                self.loop_done = true;
                break;
            }
            // Python: `if not (self.t < self.length)`. NaN counts as reached, like Python.
            if self.t.is_nan() || self.t >= self.length {
                self.loop_done = true;
            }
        }
    }

    /// Everything a lane body's death runs once it has left `state.line` (FOUNDATION checkpoint 12
    /// moved this out of the attack loop unchanged so the `A11Y` blast shares it): the evolution
    /// clock, the boss payout, the kill-gold roll and `p0o`.
    fn lane_row_died(&mut self, state: &mut EpisodeState, dead: &LaneRow, t: f64) {
        let r = self.r;
        let owner_rank = dead.a9a1;
        state.evolution_kill_at(dead.a9a1, self.round_game_t0 + t);
        if let Some(boss) = &dead.boss_raw {
            if let Some((gold, wood, tech)) = boss_reward(boss) {
                state.gold += gold as i32;
                state.lumber += wood as i32;
                state.lumber_gathered += wood;
                self.have_r00h |= tech == Some("R00H");
                if boss == "o01V" {
                    state.search_unlocked = true;
                    state.dig_stack = (state.dig_stack + 1).min(10);
                }
            }
        }
        if state.rng.randint(1, 4) == 3 {
            let r_f = r as f64;
            let kill = (1.0 + 2.0 * (r_f / 5.0) + 3.0 * (r_f / 6.0) - r_f / 10.0) as i64;
            let kill = (kill as f64 * 2.0 * (1.0 + state.line_gold_mult)) as i64;
            state.gold += kill as i32;
        }
        // `p0o` `:63841-:63863` is a Player(6) unit-death event (`rF` registration
        // `:85458`), so `GetTriggerUnit()` (`:63842`) is the DYING LANE UNIT, not the
        // attacker. `:8592-8593` stamps every spawned body with `A901` at level
        // `mZo+1`, so `N0o = GetUnitAbilityLevel(x0o,$41393031)` (`:63843`) minus one
        // (`:63851`) is the OWNING PLAYER index, and `vv[N0o]==2` (`:63857`) is the
        // per-player gate. `Mto(1,$2710)<=1+Zp[N0o]` (`:63858`) resets the pity and
        // creates `$68303735`=`h075`; otherwise the counter grows by
        // `BOUNTY_PITY_STEP` (`:63863`).
        if state.config.profile == "autonomous" {
            let owner_rank = u32::from(owner_rank);
            let pity = state.bounty_pity.get(&owner_rank).copied().unwrap_or(0);
            let roll = state.shared.mto(1, crate::nav::BOUNTY_DENOMINATOR);
            let result = crate::nav::bounty_roll(roll, pity);
            state.bounty_pity.insert(owner_rank, result.next_pity);
            if result.success {
                state.bounties += 1;
                // `:63851` `set N0o=N0o-1`: `a9a1` is the A901 level, so the
                // body's player index is the tag minus one and `vj[N0o]`
                // (`:63860`) indexes the four start rects from 0.
                let _ = state.spawn_bounty_chest(owner_rank.saturating_sub(1));
            }
            // `:63866` `ForGroup(cO[gv[N0o]],OH)`, `OH` = `h0o` (`:53501`):
            // `AddHeroXP(hero, 1+WJ[p])` on every hero of the player's group. `WJ`
            // only grows in `QhF` (`:25281-:25336`), which the port does not run,
            // so it stays 0 here (FOUNDATION checkpoint 11).
            state.hero_xp_group(1.0);
        }
    }

    /// FOUNDATION checkpoint 12: run every `o3o` timer expiry due by this tick's game time.
    ///
    /// Each expiry is one [`crate::traits::apply_a11y_entry`] call (`GX[as]` dispatch :62349,
    /// :62355, :62389) followed by the next timer (`.05` after phase 1 :62387, `.15` after phase 2
    /// :62396), so one cycle is .20 s and every tenth phase-1 entry blasts (:62361). The 875 radius
    /// (:62359, :62380, :62391) is measured from `LC`, the station the lane attacks measure from in
    /// this port. A blast runs `I3o` (:15484-:15489) on every enemy in range, in line order: one
    /// `A04M` stack (`LEt` :15486) and then `aVo(caster,target,350000.,1.,1.50,CHAOS,NORMAL)`
    /// (:15487), whose `yto` roll the entry already drew; `DAMAGE_TYPE_NORMAL` is reduced by armour
    /// (the row's armour plus its `A04M` `Idef`) at the map's `DefenseArmor`, and the chaos row of
    /// the map's damage table applies. A caster that left the army fails `Npo` (:62384, :62393) and
    /// its instance ends (`KaF`). Entries due between combat ticks run at the next tick.
    fn run_a11y(&mut self, state: &mut EpisodeState, t: f64) {
        let map = self.map;
        let now = self.round_game_t0 + t;
        let mut casters = std::mem::take(&mut state.a11y_casters);
        casters.retain(|caster| state.army.get(caster.uid).is_some());
        for caster in &mut casters {
            while caster.due <= now + 1e-9 {
                // The expiry's own game time: marks and durations start there, not at the tick.
                let at = caster.due;
                let in_range: Vec<usize> = (0..state.line.len())
                    .filter(|&index| {
                        dist(pos_at(state.line[index].position), LC) <= crate::traits::A11Y_RADIUS
                    })
                    .collect();
                // Every lane body is an enemy of the caster's owner (`IsUnitEnemy` :11173, :77830).
                // FOUNDATION checkpoint 14-D: `B07S`, `A11Z` and the `.49` turn lock are the row's
                // `A11yMarks` (`A11Z` is added only together with the first `berserk`, :20998).
                let mut enemies: Vec<crate::traits::A11yTarget> = in_range
                    .iter()
                    .map(|&index| {
                        let marks = state.line[index].a11y;
                        crate::traits::A11yTarget {
                            is_enemy: true,
                            armor_break_level: state.line[index].a04m,
                            turn_speed_milli: if marks.turn_locked { 490 } else { 0 },
                            has_mark_buff: marks.berserk_until > at,
                            has_marker: marks.berserk_until > 0.0,
                        }
                    })
                    .collect();
                let phase_one = caster.pulse.phase == crate::traits::A11yPhase::One;
                // The `Condition(PH)` group runs before the blast (:62359 before :62361), on the
                // flags read above. Phase 1 `N3o` (:20994-:21014): a body without `B07S` gets `A11Z`,
                // loses its negative buffs (its stun: `A0VF` or a dummy `firebolt`) and casts `berserk`
                // (`A11Z` cost 0, cooldown 0) for `adur` seconds. Phase 2 `A3o` (:4629-:4639): a
                // `B07S` body is the `firebolt` target of `D6o`'s `h04V` (`A0VF` 0 damage, `adur`
                // stun, range and missile speed 99999, so it lands at once; base `Awfb` targets
                // need `organic`, which excludes `mechanical` bodies) and its turn speed is locked.
                for (slot, &index) in in_range.iter().enumerate() {
                    let target = enemies[slot];
                    if !target.admitted() {
                        continue;
                    }
                    let mechanical = map.is_mechanical(&match &state.line[index].boss_raw {
                        Some(boss) => boss.clone(),
                        None => map.round_unit(self.r).unwrap_or_default(),
                    });
                    let row_key = crate::spell::lane_key(index, state.line[index].sid);
                    if phase_one && !target.has_mark_buff {
                        // `UnitRemoveBuffs(s3o,false,true)` (:21005): the row's negative buffs
                        // go before `berserk` lands — the dummy-cast stuns (FOUNDATION checkpoint
                        // 17) and an `A0VF` stun that outlived its `B07S` (`adur` 500 > 300).
                        if let Some(m) = state.spell_buffs.get_mut(&row_key) {
                            m.retain(|_, b| !(b.kind.negative() && b.from <= at));
                        }
                    }
                    let marks = &mut state.line[index].a11y;
                    if phase_one {
                        if !target.has_mark_buff {
                            marks.stunned_until = marks.stunned_until.min(at);
                            marks.berserk_until = at + map.a11z_duration;
                        }
                    } else if target.has_mark_buff {
                        if !mechanical {
                            marks.stunned_until = at + map.a0vf_stun;
                        }
                        marks.turn_locked = true;
                    }
                }
                let entry = crate::traits::apply_a11y_entry(
                    &mut caster.pulse,
                    &mut state.shared,
                    &mut enemies,
                );
                state.oi = state.shared.state();
                if entry.blast {
                    let mut dead: Vec<usize> = Vec::new();
                    for (&index, blast) in in_range.iter().zip(&entry.blasts) {
                        let target_raw = match &state.line[index].boss_raw {
                            Some(boss) => boss.clone(),
                            None => map.round_unit(self.r).unwrap_or_default(),
                        };
                        let row = &mut state.line[index];
                        row.a04m = map.a04m_after_stack(row.a04m);
                        let armor = row.armor + map.a04m_armor(row.a04m);
                        let chaos = map.defense_kind(&target_raw).map_or(1.0, |defense| {
                            map.misc
                                .damage_bonus(crate::misc::AttackKind::Chaos, defense)
                        });
                        let amount = blast.damage
                            * crate::misc::armor_multiplier_with(armor, map.misc.defense_armor())
                            * chaos
                            * row.a11y.damage_taken(at);
                        row.hp -= amount;
                        state.combat_log.push(crate::lane::CombatHit {
                            attacker: 0,
                            target: index as u32,
                            damage: amount as f32,
                        });
                        if state.line[index].hp <= 0.0 {
                            dead.push(index);
                        }
                    }
                    dead.sort_unstable_by(|a, b| b.cmp(a));
                    for index in dead {
                        let row = state.line.remove(index);
                        self.lane_row_died(state, &row, t);
                    }
                }
                caster.due += if phase_one {
                    A11Y_AFTER_PHASE_ONE
                } else {
                    A11Y_AFTER_PHASE_TWO
                };
            }
        }
        // `use_trait` runs between rounds, so nothing joined the list while it was taken.
        casters.append(&mut state.a11y_casters);
        state.a11y_casters = casters;
    }

    /// One former loop iteration. Returns true on the in-loop loss break.
    fn tick(&mut self, state: &mut EpisodeState) -> bool {
        let map = self.map;
        let r = self.r;
        let difficulty = self.difficulty;
        let dt = self.dt;
        let t = self.t;
        // `UnitApplyTimedLife` runs on the game clock; the round tick is the clock the episode
        // charges bodies on (`entity::Spawns::tick`). Bodies created in this tick are charged
        // from the next one.
        state.spawns.tick(dt);
        let trait_track =
            parse_trait_track(&state.config.trait_effect_track).unwrap_or(TraitTrack::Verified);
        while !self.spawns.is_empty() && self.next_spawn <= t {
            let (_raw, hp, armor, speed) = self.spawns.remove(0);
            let boss = if self.spawn_i == 0 {
                self.boss_raw.clone()
            } else {
                None
            };
            // The first spawn of a boss round is the boss itself, so its `hp` is the full bar the
            // `boss_progress` score term measures the residue against.
            if boss.is_some() {
                self.boss_max_hp = hp;
            }
            state.line.push(LaneRow {
                hp,
                armor,
                speed,
                position: 0.0,
                boss_raw: boss,
                a11s: state.a11s_level,
                // The env spawns only Player(6)'s lane 0, so the stamp is `mZo+1` with `mZo=0`
                // (`:8592-:8593`; the other stamp sites are `:36720-:36721`, `:52241-:52242`,
                // `:58298-:58299`).
                a9a1: LANE_ZERO_TAG,
                a04m: 0,
                a11y: Default::default(),
                max_hp: hp,
                sid: {
                    state.lane_sid += 1;
                    state.lane_sid
                },
            });
            self.spawn_i += 1;
            self.next_spawn += SPAWN_TICK;
        }

        if !self.checked && t >= self.check_t {
            self.checked = true;
            self.max_count = self.max_count.max(state.line.len() as i64);
        }

        if t + 1e-9 >= self.cap_t {
            self.cap_t += SPAWN_TICK;
            if state.line.len() as u32 >= difficulty.line_limit(r) {
                self.deaths -= 1;
                self.deaths_lost += 1;
                if self.deaths <= 0 {
                    self.lost = true;
                    return true;
                }
            }
        }

        if state.config.profile == "autonomous" && (!state.item_aura_extents.is_empty() || !state.spell_auras.is_empty()) {
            // `A0KS` (`AOae` `Oae1` -0.3 at `aare` 1850) is an enemy MOVEMENT slow: a body inside
            // the radius advances `speed * (1 + delta) * dt`. The radius test is the attack-speed
            // sum's (`dist(pos_at(position), LC) <= radius`), measured before the step moves the
            // row, so the distance is computed in an immutable pass first.
            //
            // Only `item_aura_extents` is summed. `self.aura_extents` is the flattened attack-time
            // table and also carries unit-carried `AOae` rows (h0C8's `A0II` is `Oae1` -0.1 at
            // 850); those are keyed by ability id with no carrier position, so charging them to a
            // lane body near `LC` would be a different aura than the map runs.
            let scales: Vec<(f64, bool)> = state
                .line
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let p = pos_at(row.position);
                    let d = dist(p, LC);
                    let mut delta = 0.0;
                    for (_, extent, radius) in &state.item_aura_extents {
                        if d <= *radius {
                            delta += extent.movement_speed;
                        }
                    }
                    // FOUNDATION checkpoint 31: a script dummy's `AOae` aura, at the dummy's own
                    // point rather than at `LC` - the carrier the map places is what the engine
                    // measures from.
                    delta += state.spell_aura_move(p.0, p.1, self.round_game_t0 + t);
                    // Safety floor, not a map constant: the engine clamps a unit's movespeed at a
                    // positive minimum, and nothing else advances `row.position`, so a zero-speed
                    // body would deadlock the line. A stacked slow therefore bottoms out at 10% of
                    // base instead of stopping or reversing the body.
                    let key = crate::spell::lane_key(index, row.sid);
                    let now = self.round_game_t0 + t;
                    ((1.0 + delta - state.spell_move_slow(key, now)).max(0.1), state.spell_stunned(key, now))
                })
                .collect();
            let now = self.round_game_t0 + t;
            for (row, (scale, spell_stun)) in state.line.iter_mut().zip(scales) {
                // FOUNDATION checkpoint 14-D: a `firebolt`-stunned body does not walk (the A11Y
                // `A0VF` stun, or a dummy cast's since checkpoint 17).
                if row.a11y.stunned(now) || spell_stun {
                    continue;
                }
                row.position += row.speed as f64 * scale * dt;
            }
        } else {
            let now = self.round_game_t0 + t;
            // FOUNDATION checkpoint 17: a dummy `slow` (autonomous only; the buffs exist only
            // there) scales the walk under the same floor as the aura branch.
            let scales: Vec<(f64, bool)> = (0..state.line.len())
                .map(|i| match state.spell_buffs.is_empty() {
                    true => (1.0, false),
                    false => {
                        let key = crate::spell::lane_key(i, state.line[i].sid);
                        ((1.0 - state.spell_move_slow(key, now)).max(0.1), state.spell_stunned(key, now))
                    }
                })
                .collect();
            for (row, (scale, spell_stun)) in state.line.iter_mut().zip(scales) {
                if row.a11y.stunned(now) || spell_stun {
                    continue;
                }
                row.position += row.speed as f64 * scale * dt;
            }
        }
        state.advance_army_order(dt);
        if state.config.profile == "autonomous" && !state.a11y_casters.is_empty() {
            self.run_a11y(state, t);
        }

        // FOUNDATION checkpoint 16: spell-layer timers and delayed point damage due by now.
        // FOUNDATION checkpoint 24: a stage body the episode spawned runs the map's own spawn
        // function first, so its script subscription exists before this tick's attacks.
        self.spell_stage_spawn(state, t);
        self.spell_timers(state, t);
        if !state.line.is_empty() {
            let ds_common: Vec<f64> = state
                .line
                .iter()
                .map(|row| dist(pos_at(row.position), LC))
                .collect();
            if self.aura_dirty {
                self.auras.clear();
                self.aura_extents.clear();
                // Item auras (dig / story grants) precede the army auras in Python.
                for aura in &state.item_auras {
                    if let Some(slot) = self
                        .auras
                        .iter_mut()
                        .find(|(name, _)| name == &aura.ability)
                    {
                        slot.1 = aura.clone();
                    } else {
                        self.auras.push((aura.ability.clone(), aura.clone()));
                    }
                }
                for (ability, extent, radius) in &state.item_aura_extents {
                    if let Some(slot) = self
                        .aura_extents
                        .iter_mut()
                        .find(|(name, _, _)| name == ability)
                    {
                        slot.1 = *extent;
                        slot.2 = *radius;
                    } else {
                        self.aura_extents.push((ability.clone(), *extent, *radius));
                    }
                }
                for attacker in &state.army.units {
                    if let Some(rows) = map.auras.get(&attacker.raw) {
                        for aura in rows {
                            // Python: self.auras[au.ability] = au - a repeated id overwrites
                            // the value and keeps the first insertion position.
                            if let Some(slot) = self
                                .auras
                                .iter_mut()
                                .find(|(name, _)| name == &aura.ability)
                            {
                                slot.1 = aura.clone();
                            } else {
                                self.auras.push((aura.ability.clone(), aura.clone()));
                            }
                        }
                    }
                    if let Some(rows) = map.aura_extents.get(&attacker.raw) {
                        for (ability, extent, radius) in rows {
                            // Same overwrite rule as the armour table: one row per ability id.
                            if let Some(slot) = self
                                .aura_extents
                                .iter_mut()
                                .find(|(name, _, _)| name == ability)
                            {
                                slot.1 = *extent;
                                slot.2 = *radius;
                            } else {
                                self.aura_extents.push((ability.clone(), *extent, *radius));
                            }
                        }
                    }
                }
                self.aura_dirty = false;
            }
            let chase = self.boss_raw.is_some();
            let mut chase_positions: Vec<(f64, f64)> = if chase {
                state.line.iter().map(|row| pos_at(row.position)).collect()
            } else {
                Vec::new()
            };
            let mut boss_index: Option<usize> = if chase {
                state
                    .line
                    .iter()
                    .position(|row| row.boss_raw == self.boss_raw)
            } else {
                None
            };
            let mut ds = ds_common;
            let army_len = state.army.units.len();
            for army_index in 0..army_len {
                if state.line.is_empty() {
                    break;
                }
                let raw = state.army.units[army_index].raw.clone();
                let uid = state.army.units[army_index].uid;
                if state.army.units[army_index].has_ability("A0TJ") {
                    continue;
                }
                if state.hidden_air_raid.contains(&uid) {
                    continue;
                }
                // A stun's only observable effect in this port: the unit does not act this tick.
                // The map's War Stomp (`A0JW`, base `AOws`) suspends the target's actions for the
                // stun duration; nothing else about the unit changes here.
                if state.army.units[army_index].stun.is_stunned(t) {
                    continue;
                }
                let target = if chase {
                    let me = self.bpos.get(&uid).copied().unwrap_or(LC);
                    let index = boss_index.unwrap_or_else(|| {
                        (0..state.line.len())
                            .min_by(|&a, &b| {
                                dist(chase_positions[a], me)
                                    .partial_cmp(&dist(chase_positions[b], me))
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            })
                            .unwrap_or(0)
                    });
                    let d = dist(me, chase_positions[index]);
                    if d > state.army.units[army_index].rng {
                        let speed = map.real_or(&raw, "umvs", 0.0);
                        let step = (speed * dt).min(d - state.army.units[army_index].rng);
                        let target_xy = chase_positions[index];
                        self.bpos.insert(
                            uid,
                            (
                                me.0 + (target_xy.0 - me.0) * step / d,
                                me.1 + (target_xy.1 - me.1) * step / d,
                            ),
                        );
                        if d - step > state.army.units[army_index].rng + 1e-6 {
                            continue;
                        }
                    }
                    if state.army.units[army_index].ready > t {
                        continue;
                    }
                    index
                } else {
                    if state.army.units[army_index].ready > t {
                        continue;
                    }
                    let index = (0..ds.len())
                        .min_by(|&a, &b| {
                            ds[a]
                                .partial_cmp(&ds[b])
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .unwrap_or(0);
                    if ds[index] > state.army.units[army_index].rng {
                        continue;
                    }
                    index
                };

                let bonus = *self
                    .ub
                    .entry(raw.clone())
                    .or_insert_with(|| map.upgrades.bonus(&raw, &state.levels));
                let dice = state.army.units[army_index].dice;
                let sides = state.army.units[army_index].sides;
                let mut base = state.army.units[army_index].dmg as f64 + bonus;
                // `war3map.w3a` A0VQ `Iatt@1 = 25000`: the royal bonus attack the ability carries. The
                // combat model reads `unit.dmg` (the w3u `ua1b`), so the bonus has to be added here.
                if state.config.profile == "autonomous"
                    && state.army.units[army_index].has_ability("A0VQ")
                {
                    base += 25_000.0;
                }
                // FOUNDATION checkpoint 11: a hero's primary attribute times `StrAttackBonus` (800).
                base += hero_damage(
                    &state.army.units[army_index],
                    map,
                    state.config.profile == "autonomous",
                );
                for _ in 0..dice {
                    base += state.rng.randint(1, sides) as f64;
                }
                if let Some(hits) = map.hits.get(&raw) {
                    for hit in hits {
                        if state.rng.random() < hit.chance {
                            base = base * hit.mult + hit.bonus;
                        }
                    }
                }
                let mut armor = state.line[target].armor;
                for (aura_id, aura) in &self.auras {
                    if ds[target] > aura.radius {
                        continue;
                    }
                    let level = state.army.units[army_index]
                        .ability_levels
                        .get(aura_id)
                        .copied()
                        .unwrap_or(1);
                    armor += aura_level_value(aura, level);
                }
                // `ACac` `Cac1` (A0KR +0.3): the aura's allies hit harder, so the lane body in range
                // takes that much more. Only the autonomous profile ever fills `aura_extents`, and
                // the term is additive on an already-empty sum in compat, so the goldens are
                // bit-identical.
                let mut damage_taken = 0.0;
                let armed = state.config.profile == "autonomous";
                if armed {
                    for (_, extent, radius) in &self.aura_extents {
                        if ds[target] <= *radius {
                            damage_taken += extent.damage_taken;
                        }
                    }
                }
                // FOUNDATION checkpoint 11: the map's gameplay constants (`war3mapMisc.txt`) set
                // `DefenseArmor=0.02` and all seven `DamageBonus*` rows, so the autonomous profile
                // reduces by the map's armour constant and multiplies by the attack-type x
                // defence-type table. Checkpoint 12 adds the row's `A04M` `Idef` to the armour.
                // Compat keeps the oracle's stock 0.06, no table and no `A04M`.
                let (armor_factor, type_factor) = if armed {
                    let target_raw = match &state.line[target].boss_raw {
                        Some(boss) => boss.clone(),
                        None => map.round_unit(r).unwrap_or_default(),
                    };
                    let armor = armor + map.a04m_armor(state.line[target].a04m);
                    (
                        crate::misc::armor_multiplier_with(armor, map.misc.defense_armor()),
                        map.type_multiplier(&raw, &target_raw),
                    )
                } else {
                    (armor_multiplier(armor), 1.0)
                };
                let hit = base
                    * armor_factor
                    * type_factor
                    * (1.0 + state.item_dmg)
                    * (1.0 + damage_taken)
                    * damage_scale(effective_a11s_level(state.line[target].a11s));
                let cd = state.army.units[army_index].cd;
                // FOUNDATION checkpoint 11: AGI times `AgiAttackSpeedBonus` (0.01) joins the sum.
                let mut aura_as = hero_attack_speed(&state.army.units[army_index], map, armed);
                if armed {
                    for (_, extent, radius) in &self.aura_extents {
                        if ds[target] <= *radius {
                            aura_as += extent.attack_speed;
                        }
                    }
                }
                let spell_as = state.spell_attack_speed(state.army.units[army_index].uid, self.round_game_t0 + t);
                let ready = attack_interval(
                    &state.army.units[army_index],
                    cd,
                    state.item_as,
                    aura_as,
                    spell_as,
                    state.config.profile == "autonomous",
                );
                state.army.units[army_index].ready = t + ready;

                let mut hits: BTreeMap<usize, f64> = BTreeMap::new();
                hits.insert(target, hit);
                // The auto-attack share per target, kept apart from `hits` so the boss-damage split
                // below can tell a carried hit from a proc on the same row. Diagnostic only.
                let mut auto_hits: BTreeMap<usize, f64> = BTreeMap::new();
                auto_hits.insert(target, hit);
                let (multi_targets, multi_radius) =
                    self.multi_cache.get(&raw).copied().unwrap_or((0, 0.0));
                if multi_targets > 0 && multi_radius > 0.0 {
                    let source = pos_at(state.line[target].position);
                    let mut extra = 0i64;
                    for (index, row) in state.line.iter().enumerate() {
                        if extra >= multi_targets {
                            break;
                        }
                        if index == target {
                            continue;
                        }
                        if dist(pos_at(row.position), source) <= multi_radius {
                            *hits.entry(index).or_insert(0.0) += hit;
                            *auto_hits.entry(index).or_insert(0.0) += hit;
                            extra += 1;
                        }
                    }
                }

                // FOUNDATION checkpoint 15: a ported map handler replaces the fixed proc row.
                let spelled = self.spell_on_attack(
                    state,
                    army_index,
                    crate::spell::Body::Lane(target),
                    &mut hits,
                    self.round_game_t0 + t,
                );
                let skill = if spelled {
                    None
                } else {
                    attacker_skill(&state.army.units[army_index], &map.skills, trait_track)
                };
                // `NPo GX==2` `:21444-:21467`: a `h0C8` carrier lands the A0II rider on every attack.
                // The counter lives in `SetUnitUserData` on the attacker, so it advances per hit.
                // `ability_level` reads a missing entry back as 1, so presence is checked first.
                // Gated to the autonomous profile: the Python oracle has no rider, so offering it
                // under `compat` would break the golden replay this port is pinned to.
                let carrier = &state.army.units[army_index];
                let rider_level =
                    if state.config.profile == "autonomous" && carrier.has_ability("A0II") {
                        carrier.ability_level("A0II")
                    } else {
                        0
                    };
                if rider_level > 0 {
                    let hits_so_far = state.army.units[army_index].a0ii_hits;
                    if let Some((radius, damage, next)) =
                        crate::nav::a0ii_rider(rider_level, hits_so_far)
                    {
                        state.army.units[army_index].a0ii_hits = next;
                        let point = pos_at(state.line[target].position);
                        for (index, row) in state.line.iter().enumerate() {
                            if dist(pos_at(row.position), point) > radius {
                                continue;
                            }
                            *hits.entry(index).or_insert(0.0) +=
                                proc_amount(damage, row.armor, Some("DAMAGE_TYPE_UNIVERSAL"));
                        }
                    }
                }
                // `sPo` `:69668-:69690` via the royal attack: an `A0IW` carrier rolls `Mto(1,100)<=8`
                // (`:69683`) and pays 255000 flat or the cooldown slope, capped by `acd*255000/.38`
                // (`:69679-:69681`), as CHAOS/UNIVERSAL over 400 radius (`:69689`).
                let royal = &state.army.units[army_index];
                if state.config.profile == "autonomous" && royal.has_ability("A0IW") {
                    let roll = state.shared.mto(1, 100);
                    if roll <= crate::nav::ROYAL_PROC_PCT {
                        if let Some(damage) = crate::nav::royal_proc_damage(Some(royal.cd)) {
                            let point = pos_at(state.line[target].position);
                            for (index, row) in state.line.iter().enumerate() {
                                if dist(pos_at(row.position), point) > crate::nav::ROYAL_PROC_RADIUS
                                {
                                    continue;
                                }
                                *hits.entry(index).or_insert(0.0) +=
                                    proc_amount(damage, row.armor, Some("DAMAGE_TYPE_UNIVERSAL"));
                            }
                        }
                    }
                }
                if let Some(skill) = skill {
                    if state.rng.random() < skill.chance {
                        state.procs += 1;
                        let count = state.line.len();
                        if skill.radius != 0.0 && skill.roll_once {
                            let point = pos_at(state.line[target].position);
                            let inside: Vec<usize> = (0..count)
                                .filter(|&index| {
                                    dist(pos_at(state.line[index].position), point) <= skill.radius
                                })
                                .collect();
                            let armors: Vec<f64> = inside
                                .iter()
                                .map(|&index| state.line[index].armor)
                                .collect();
                            let factor = rolled_factor(skill.lo, skill.hi, &mut state.shared);
                            for (index, armor) in inside.iter().zip(armors) {
                                *hits.entry(*index).or_insert(0.0) += proc_amount(
                                    skill.damage * factor + skill.flat,
                                    armor,
                                    skill.damage_type.as_deref(),
                                );
                            }
                        } else if skill.radius != 0.0 {
                            let point = pos_at(state.line[target].position);
                            for (index, row) in state.line.iter().enumerate() {
                                if dist(pos_at(row.position), point) > skill.radius {
                                    continue;
                                }
                                if skill.secondary == 0.0 {
                                    *hits.entry(index).or_insert(0.0) +=
                                        proc_combat_damage(&skill, row.armor, &mut state.shared);
                                } else if index == target {
                                    *hits.entry(index).or_insert(0.0) +=
                                        proc_combat_damage(&skill, row.armor, &mut state.shared)
                                            + proc_amount(
                                                skill.secondary,
                                                row.armor,
                                                skill.secondary_type.as_deref(),
                                            );
                                } else {
                                    *hits.entry(index).or_insert(0.0) += proc_amount(
                                        skill.secondary,
                                        row.armor,
                                        skill.secondary_type.as_deref(),
                                    );
                                }
                            }
                        } else {
                            *hits.entry(target).or_insert(0.0) += proc_combat_damage(
                                &skill,
                                state.line[target].armor,
                                &mut state.shared,
                            );
                        }
                        // `Vqt` `:31653` pays `UNIT_STATE_LIFE * .01 * 2.5` when the target carries one
                        // of the boss-tier abilities. Read the boss row's current health here, before
                        // this round's damage lands, and add the fraction as UNIVERSAL damage.
                        if skill.boss_pct > 0.0 {
                            if let Some(boss) = boss_index {
                                let current = state.line[boss].hp;
                                if current > 0.0 {
                                    *hits.entry(boss).or_insert(0.0) +=
                                        current * skill.boss_pct;
                                }
                            }
                        }
                    }
                }

                let mut indices: Vec<usize> = hits.keys().copied().collect();
                indices.sort_unstable_by(|a, b| b.cmp(a));
                for index in indices {
                    // FOUNDATION checkpoint 14-D: `B07S` (berserk) raises every damage taken.
                    let amount = hits[&index]
                        * state.line[index].a11y.damage_taken(self.round_game_t0 + t);
                    state.combat_log.push(crate::lane::CombatHit {
                        attacker: 0,
                        target: index as u32,
                        damage: amount as f32,
                    });
                    state.line[index].hp -= amount;
                    if state.line[index].boss_raw.is_some() {
                        let auto = auto_hits.get(&index).copied().unwrap_or(0.0);
                        let applied = amount.min(state.line[index].hp + amount);
                        let auto_share = if amount > 0.0 {
                            applied * (auto / amount).min(1.0)
                        } else {
                            0.0
                        };
                        state.boss_damage_split.0 += auto_share;
                        state.boss_damage_split.1 += applied - auto_share;
                    }
                    if state.line[index].hp <= 0.0 {
                        let dead = state.line.remove(index);
                        ds.remove(index);
                        if chase {
                            chase_positions.remove(index);
                            boss_index = state
                                .line
                                .iter()
                                .position(|row| row.boss_raw == self.boss_raw);
                        }
                        self.lane_row_died(state, &dead, t);
                    }
                }
            }
        }

        // Story track: timers run on game time, then the units whose cooldown is still idle after
        // the lane phase hit the stage body. Python's story loop runs after the lane loop, skips
        // `a.ready > t` (`ordr/episode.py:2330`) and shares the one `ready` clock with the lane, so
        // a unit that attacked the lane this tick cannot also attack the stage.
        if state.story_enabled() {
            let now = self.round_game_t0 + t;
            state.story_tick(now);
            if state.lost {
                return true;
            }
            // `ordr/episode.py:2181-2189`: the gate is computed once per tick, before the attack
            // loops. `cited-route` charges `dt` of the cited walk (`story_need`, snapshotted at
            // round start like `ordr/episode.py:2095`) while a stage remains; an army with no
            // mobile unit never engages (`need is None`), and every completion resets the walk.
            let story_gate = if state.story_stage < 14 || state.story_pending >= 0 {
                match self.story_need {
                    Some(need) => {
                        state.story_travel += dt;
                        state.story_travel + 1e-9 >= need
                    }
                    None => false,
                }
            } else {
                false
            };
            if story_gate && state.story_stage < 14 && state.story_pending < 0 {
                let army_len = state.army.units.len();
                for army_index in 0..army_len {
                    let uid = state.army.units[army_index].uid;
                    if state.army.units[army_index].ready > t {
                        continue;
                    }
                    if state.army.units[army_index].stun.is_stunned(t) {
                        continue;
                    }
                    if state.hidden_air_raid.contains(&uid) {
                        continue;
                    }
                    let raw = state.army.units[army_index].raw.clone();
                    let bonus = *self
                        .ub
                        .entry(raw.clone())
                        .or_insert_with(|| map.upgrades.bonus(&raw, &state.levels));
                    let dice = state.army.units[army_index].dice;
                    let sides = state.army.units[army_index].sides;
                    let mut base = state.army.units[army_index].dmg as f64 + bonus;
                    base += hero_damage(
                        &state.army.units[army_index],
                        map,
                        state.config.profile == "autonomous",
                    );
                    for _ in 0..dice {
                        base += state.rng.randint(1, sides) as f64;
                    }
                    // `ordr/episode.py:2338-2341`: the same w3a Bash/Crit rolls the lane path uses
                    // (`DATA_SKILLS`), one engine draw per row in table order.
                    if let Some(hits) = map.hits.get(&raw) {
                        for hit in hits {
                            if state.rng.random() < hit.chance {
                                base = base * hit.mult + hit.bonus;
                            }
                        }
                    }
                    // `ordr/episode.py:2342`: the map's story stage takes armour-mitigated damage
                    // only. `A11S` (lane line units) and `item_dmg` are not applied to the stage.
                    // FOUNDATION checkpoint 11: autonomous uses the map's `DefenseArmor` and the
                    // `DamageBonus*` table against the stage body's own defence type.
                    let hit = if state.config.profile == "autonomous" && state.story_stage >= 0 {
                        let stage_raw = STAGES[state.story_stage as usize].unit;
                        base * crate::misc::armor_multiplier_with(
                            state.story_armor,
                            map.misc.defense_armor(),
                        ) * map.type_multiplier(&raw, stage_raw)
                    } else {
                        base * armor_multiplier(state.story_armor)
                    };
                    // `ua1t` override, else the parent's base `atkType1` (FOUNDATION 2026-11-15).
                    // FOUNDATION checkpoint 13: `Aegr`'s `Def5` is the Magic/spell multiplier (base
                    // ability text: "spells and Magic attacks"), so a `magic`/`spells` attack type
                    // takes it generically; no current row resolves to either
                    // (story_combat::no_unit_attacks_the_stage_with_a_magic_attack_type).
                    let attack = crate::story::incoming_for_attack_type(&map.attack_type(&raw));
                    // FOUNDATION checkpoint 24: the stage body's own damage event first (registered
                    // by its spawn function), then the hit. `base` is the attack's damage before
                    // this port's armour and type multipliers.
                    self.spell_stage_damaged(state, Some(army_index), base, now);
                    let killed = state.damage_story_at(hit, attack, now);
                    // `ordr/episode.py:2343`: the cooldown is spent before the proc roll, and it is
                    // the same `a.ready` the lane loop charged.
                    // The aura deltas are radius-scoped against the lane body's distance
                    // (`ds[target]`, the armour sum's own measure). A stage body has no distance in
                    // this port, so no radius can be evaluated here and no aura term is applied.
                    let cd = state.army.units[army_index].cd;
                    let ready = attack_interval(
                        &state.army.units[army_index],
                        cd,
                        state.item_as,
                        hero_attack_speed(
                            &state.army.units[army_index],
                            map,
                            state.config.profile == "autonomous",
                        ),
                        state.spell_attack_speed(state.army.units[army_index].uid, now),
                        state.config.profile == "autonomous",
                    );
                    state.army.units[army_index].ready = t + ready;
                    // `attacker_skill(a, skills(), config.trait_effect_track)`: the trait track is
                    // the same one the lane path resolves, not the raw type-level proc.
                    // FOUNDATION checkpoint 15: a ported map handler fires on the stage too
                    // (`ILt` registers `Player(5)`, `:85273`), replacing the fixed proc row.
                    let mut lane_side = BTreeMap::new();
                    let spelled = self.spell_on_attack(
                        state,
                        army_index,
                        crate::spell::Body::Stage,
                        &mut lane_side,
                        now,
                    );
                    if !lane_side.is_empty() {
                        state
                            .spell_errors
                            .push(format!("{raw}: stage-side handler reached the lane"));
                    }
                    let skill = if spelled {
                        None
                    } else {
                        attacker_skill(&state.army.units[army_index], &map.skills, trait_track)
                    };
                    if let Some(skill) = skill {
                        if state.rng.random() < skill.chance {
                            let proc =
                                proc_combat_damage(&skill, state.story_armor, &mut state.shared);
                            self.spell_stage_damaged(state, Some(army_index), proc, now);
                            state.damage_story_at(proc, IncomingAttack::Magic, now);
                        }
                    }
                    // `ordr/episode.py:2348-2352`, `:2374`: a completion ends the tick's story
                    // phase, so at most one stage falls per tick even with many idle attackers.
                    if killed {
                        break;
                    }
                }
            }
        }

        // In-combat shops.
        if !self.graduated {
            if self.high < HIGH_STOCK && t - self.high_t >= HIGH_RESTOCK {
                self.high += 1;
                self.high_t = t;
            }
            if self.auto_shop && self.high > 0 && i64::from(state.gold) >= HIGH_COST {
                if self.high == HIGH_STOCK {
                    self.high_t = t;
                }
                self.high -= 1;
                state.gold -= HIGH_COST as i32;
                let won = high_gamble(&mut state.rng);
                state.gold += won as i32;
                self.high_won += won;
                if self.high_won >= HIGH_CAP {
                    self.graduated = true;
                }
            }
        }
        if !self.graduated && self.cheap < 1 && t - self.cheap_t >= CHEAP_RESTOCK {
            self.cheap = 1;
        }
        if self.auto_shop
            && !self.graduated
            && self.cheap > 0
            && i64::from(state.gold) >= CHEAP_COST
        {
            self.cheap = 0;
            self.cheap_t = t;
            state.gold += (cheap_gamble(&mut state.rng) - CHEAP_COST) as i32;
        }

        // The 미션 shop's two timers run on game time and poll the boss row, so they advance at
        // every tick like the map's `Gg`/`mg` timers. A row the 60 s deadline kills runs the same
        // death handlers a `KillUnit` would (`tso` `:19411` is `ShowUnit`+`KillUnit`).
        let now = self.round_game_t0 + t;
        for dead in state.mission_tick(now) {
            self.lane_row_died(state, &dead, t);
        }

        self.t = t + dt;
        // The stun shares the round clock: `is_stunned(t)` is read against the tick time, so every
        // army stun advances one `dt` per tick exactly like `ready`.
        for attacker in &mut state.army.units {
            attacker.stun.tick(dt);
        }
        // The map's 0.02 s activation timer runs on game time, so it is advanced at every simulated
        // tick (not only at the round boundary); the replacement joins the army at the next tick.
        state.advance_evolution_to(self.round_game_t0 + self.t);
        false
    }

    /// `finish()`: write the round scalars back exactly once.
    pub fn finish(&mut self, state: &mut EpisodeState) {
        if self.finished {
            panic!("round already finished");
        }
        if !self.loop_done {
            panic!("finish() before the round loop completed");
        }
        self.finished = true;
        let length = self.length;
        if let Some(boss) = &self.boss_raw {
            let row = state
                .line
                .iter()
                .find(|row| row.boss_raw.as_deref() == Some(boss.as_str()));
            state.boss_hp_left = row.map(|row| row.hp);
            state.boss_max_hp = self.boss_max_hp;
            if state.boss_hp_left.is_some() {
                self.boss_timeout = true;
                // `Vfo` (:31503-:31515), a condition of the round-end trigger `yk` (:84031): on a
                // boss round every player whose `Ct` counter is still non-zero is eliminated
                // ("보스를 시간내에 잡지 못해 패배"). `Ct` is +1 at the boss spawn (:52235 /
                // :58292) and -1 only in the boss death handler (:74252, trigger `rF` :84032 /
                // :85458), so a boss row still in the line at round end is exactly `Ct != 0`.
                if !self.lost && !state.config.oracle_compat {
                    self.lost = true;
                }
            }
        }
        self.high_t -= length;
        self.cheap_t -= length;
        state.deaths = self.deaths;
        state.deaths_lost = self.deaths_lost;
        state.lost = self.lost;
        if self.lost {
            // `Ult` `:30458-:30492` runs for the eliminated player; player 0 is lane 0.
            state.evolution_eliminate(0);
        }
        state.boss_timeout = self.boss_timeout;
        state.max_count = self.max_count;
        state.high = self.high;
        state.high_t = self.high_t;
        state.high_won = self.high_won;
        state.cheap = self.cheap;
        state.cheap_t = self.cheap_t;
        state.graduated = self.graduated;
        state.have_r00h = self.have_r00h;
        state.researched = self.researched;
    }

    /// The values the mask needs while a round is live (`available_research` reads them).
    pub fn have_r00h(&self) -> bool {
        self.have_r00h
    }
}

fn boss_reward(boss: &str) -> Option<(i64, i64, Option<&'static str>)> {
    match boss {
        "o01V" => Some((600, 2, None)),
        "o01W" => Some((1500, 2, Some("R00H"))),
        "o01X" => Some((2500, 3, None)),
        "o01Y" => Some((4000, 4, None)),
        "o01Z" => Some((4500, 4, None)),
        _ => None,
    }
}

fn proc_amount(amount: f64, armor: f64, damage_type: Option<&str>) -> f64 {
    let reduces = damage_type.is_none()
        || damage_type == Some("DAMAGE_TYPE_NORMAL")
        || damage_type == Some("DAMAGE_TYPE_ENHANCED");
    amount
        * if reduces {
            armor_multiplier(armor)
        } else {
            1.0
        }
}

fn proc_combat_damage(skill: &ProcSkill, armor: f64, shared: &mut SharedOi) -> f64 {
    let factor = rolled_factor(skill.lo, skill.hi, shared);
    proc_amount(skill.damage * factor, armor, skill.damage_type.as_deref())
}

/// `env._advance_end`: round increment then income for the next round.
pub fn advance_end(state: &mut EpisodeState) {
    if state.lost {
        return;
    }
    let played = state.round;
    // Round-35 story deadline (`o0o` `ffo==35`, `ffo=Dk` :62224; :62253-:62302). Easy and normal
    // have no branch; hard/hell/god/nightmare are eliminated at the END of round 35 unless `rv` has
    // passed 9/11/12/13. Only meaningful with the story simulated -- with the story off no stage is
    // ever cleared, so the check would be an unconditional round-35 loss (the oracle gates it the
    // same way, `ordr/episode.py:2035-2036`).
    if state.config.story_track != "off" && played == 35 {
        if let Some(threshold) = story_deadline(state.config.difficulty) {
            if state.story_rv <= threshold {
                state.lost = true;
                return;
            }
        }
    }
    state.round += 1;
    // The round-end handler's `ffo==30` and `ffo==40` branches (`o0o`, `:62245-:62250` and
    // `:62311-:62316`), keyed on the round just played: round 30 grants `R00I` (the 바제스 ticket
    // `H0AO`'s `ureq`) and retires `H0AQ` (`SetPlayerUnitAvailableBJ($48304151,false,...)`), round 40
    // grants `R018` (피카 `H0AR`'s) and retires `H0AO`. That is the tips' 와포루 `21 ~ 30 라운드` and
    // 바제스 `31 ~ 40 라운드`.
    match played {
        30 => {
            state.mission_techs.insert("R00I".to_owned());
            state.mission_retired.insert("H0AQ".to_owned());
        }
        40 => {
            state.mission_techs.insert("R018".to_owned());
            state.mission_retired.insert("H0AO".to_owned());
        }
        _ => {}
    }
    // `o0o` :62327 `if ffo==65 then` / :62332 `set qp[t0o]=iv[t0o]`: the line count is copied
    // into `qp` once, when the round just played was 65 and the next round is 66. The oracle
    // snapshots at the same point (`env.py` `self.r == UCZ_SNAPSHOT_DK + 1`), so the value both
    // sides read at the clear transition is identical.
    if state.round == 66 {
        state.qp = state.line.len() as i64;
    }
    state.fuses_this_round = 0;
    // The round's whole length has now elapsed on the game clock (evolution contract section 2).
    state.game_time += f64::from(state.config.round_seconds(played));
    state.advance_evolution();
    state.story_tick(state.game_time);
    // `M0o` (:19844-:19859) runs on the round-start trigger `bk` at `Dk==50`, and only when `gp`
    // (Lp>=3: :5033/:5059/:5092/:5127): `set wp[u0o]=0` zeroes the death credits, so the next
    // over-cap evaluation eliminates (:29318-:29322). Nothing restores them afterwards.
    if state.round == 50
        && matches!(
            state.config.difficulty,
            Difficulty::Hard | Difficulty::Hell | Difficulty::God | Difficulty::Nightmare
        )
    {
        state.deaths = 0;
    }
    // `o0o` `:62234-:62242`: `elseif ffo==24 then` with `if (not Wv[t0o])and CO[t0o]then call mco(t0o)`.
    // `mco` `:62207-:62222` sets Av=1 and pays the `pPo` retro grant `:5679-:5685`; a chosen 항법
    // (`navigation` Some) is `Wv` true, so it is skipped. It runs before the income pass, as in the
    // oracle's `_advance_end` (mco at `env.py:2418`, income after it).
    if played == crate::nav::TIMEOUT_ROUND && state.navigation.is_none() {
        state.mco_default();
    }
    if state.round < state.end_round() {
        state.income();
    }
    // `T0o`/`L0o` pay the 도움소's per-round mana (`:22162-:22164`); `kc_mana_gain` owns the formula.
    // `:22164` adds `sro` to the live value; only the per-grant `sro` is clamped, and the `if sro>$64
    // then set sro=$64` guard sits at `:22162`. The pool bound is the engine's `umpm`, which
    // `war3map.w3u` gives h08A as 10000.
    if let Some(gain) = crate::nav::kc_mana_gain("e0ix", Some(state.round)) {
        state.kc.mana = (state.kc.mana + gain).min(crate::episode::H08A_MANA_POOL);
    }
}

// ---------------------------------------------------------------------------
// evolution lanes (contract §1-§2, §4)
// ---------------------------------------------------------------------------

/// The four evolution lanes. `Vdt = A9A1 level - 1` (`ddt` `:49377`) and every stamp site writes
/// `lane+1` for a lane in `0..=3` (`:8593` `SetUnitAbilityLevel(gZo,$41393031,mZo+1)`,
/// `:36721` with the `if CJt>=4 then return` guard at `:36712`, `:52242`, `:58299`), so a tag of
/// 5 or more cannot be produced by the map.
pub const EVOLUTION_LANES: usize = 4;
/// `$8c`: the activation threshold (`ddt` `:49385 if JQ[Vdt]==$8c then`).
pub const EVOLUTION_EXP_TARGET: i64 = 140;
/// The A9A1 tag the model stamps on every Player(6) line row: the single modelled lane 0.
pub const LANE_ZERO_TAG: u8 = 1;

/// `Vdt = GetUnitAbilityLevel(unit,A9A1) - 1` (`ddt` `:49371-:49377`), or `None` when the tag is 0
/// (untagged, `:49374`) or outside the four-array range.
pub fn evolution_lane(tag_level: u8) -> Option<usize> {
    match tag_level {
        1..=4 => Some(usize::from(tag_level) - 1),
        _ => None,
    }
}

/// One lane's evolution state: `JQ[Vdt]`, `UQ[Vdt]`, `CQ[Vdt]` and the timer slot.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EvolutionLane {
    /// `JQ[Vdt]`: exp, displayed as `"N / 140"` (`:22077`, `:49384`, `:49405`).
    pub exp: i64,
    /// `UQ[Vdt]`: the paused `hQ` body unit type (`:22070`, nulled at `:35830`).
    pub body: Option<String>,
    /// `CQ[Vdt]`: activated / no more exp (`:49386`, also `:30470`).
    pub activated: bool,
    /// `Jg/ig/hg[Bdt]`: this lane's 0.02 s activation timer (`:49400-:49403`).
    pub timer: Option<EvolutionTimer>,
}

// ---------------------------------------------------------------------------
// evolution timer (contract §2: the replacement is the 101st 0.02 s callback)
// ---------------------------------------------------------------------------

/// Seconds from the 140th exp to the replacement unit: 100 fade callbacks plus the 101st.
pub const EVOLUTION_ACTIVATION_SECONDS: f64 = 2.02;
/// Timer period (`TimerStart(..., .02, true, Mb)`).
pub const EVOLUTION_TIMER_STEP: f64 = 0.02;

/// Bit-exact model of the map's 0.02 s repeating activation timer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EvolutionTimer {
    pub started_at: f64,
    pub callbacks: u32,
}

impl EvolutionTimer {
    pub fn start(now: f64) -> Self {
        Self {
            started_at: now,
            callbacks: 0,
        }
    }

    /// Fire every callback whose due time is `<= now`; returns the number fired this call.
    pub fn advance_to(&mut self, now: f64) -> u32 {
        let mut fired = 0;
        while self.callbacks < 101 {
            let due = self.started_at + f64::from(self.callbacks + 1) * EVOLUTION_TIMER_STEP;
            if due > now + 1e-9 {
                break;
            }
            self.callbacks += 1;
            fired += 1;
        }
        fired
    }

    /// The 101st callback has run: hide/kill the body and create the real unit.
    pub fn replacement_due(&self) -> bool {
        self.callbacks >= 101
    }

    /// Python's `game_now() >= activate_at` with `activate_at = now + 2.0`, kept for comparison.
    pub fn python_shortcut_due(&self, now: f64) -> bool {
        now + 1e-9 >= self.started_at + 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> &'static MapData {
        MapData::global().expect("map unpack present")
    }

    #[test]
    fn py_random_matches_cpython_312() {
        let mut rng = PyRandom::new(500);
        let rints: Vec<i64> = (0..10).map(|_| rng.randint(1, 100)).collect();
        assert_eq!(rints, vec![60, 68, 75, 60, 33, 82, 97, 90, 49, 28]);

        let mut rng = PyRandom::new(500);
        let small: Vec<i64> = (0..10).map(|_| rng.randint(0, 8)).collect();
        assert_eq!(small, vec![7, 8, 7, 4, 6, 3, 1, 5, 1, 0]);

        let mut rng = PyRandom::new(500);
        let big: Vec<i64> = (0..5).map(|_| rng.randint(1, 10_000)).collect();
        assert_eq!(big, vec![7563, 8630, 9475, 7677, 4189]);

        let mut rng = PyRandom::new(500);
        let floats: Vec<f64> = (0..4).map(|_| rng.random()).collect();
        assert_eq!(
            floats,
            vec![
                0.7973375876367403,
                0.9494675437116505,
                0.5782985647658192,
                0.25563752379639615
            ]
        );

        let mut rng = PyRandom::new(500);
        let choices: Vec<i64> = (0..5)
            .map(|_| rng.choice(&(0..13).collect::<Vec<i64>>()))
            .collect();
        assert_eq!(choices, vec![12, 7, 8, 9, 7]);

        let mut rng = PyRandom::new((500u64.wrapping_mul(2_654_435_761)) & 0xffff_ffff);
        assert_eq!(rng.randint(1, 1_000_000), 698_911);
        let mut rng = PyRandom::new((501u64.wrapping_mul(2_654_435_761)) & 0xffff_ffff);
        assert_eq!(rng.randint(1, 1_000_000), 938_146);
    }

    #[test]
    fn initial_wisps_match_the_golden_army() {
        let config = EpisodeConfig::golden(500);
        let state = EpisodeState::new(config);
        let mut raws: Vec<String> = state
            .army
            .units
            .iter()
            .map(|unit| unit.raw.clone())
            .collect();
        raws.sort();
        assert_eq!(raws, vec!["h006", "h007", "h007", "h008", "h009"]);
        assert_eq!(state.gold, 60);
        assert_eq!(state.deaths, 20);
    }

    /// `Zyt` (:34977-:34978) makes the 1-in-10000 special `$68303630` = `h060`, never `h06C`.
    /// Seed 906's first `randint(1, 10000)` is inside the `<= 24` band, so the first draw takes the
    /// special branch without any timing or randomness in the assertion.
    #[test]
    fn wisp_pick_honours_the_special_argument() {
        let mut rng = PyRandom::new(906);
        let mut counts = BTreeMap::new();
        let mut picks = 0;
        assert_eq!(wisp_pick(&mut rng, &mut counts, &mut picks, "h060"), "h060");
        // The special branch returns before the parity counter moves (:34977-:35001).
        assert_eq!(picks, 0);
        assert!(counts.is_empty());

        let mut rng = PyRandom::new(906);
        let mut counts = BTreeMap::new();
        let mut picks = 0;
        assert_eq!(wisp_pick(&mut rng, &mut counts, &mut picks, "h06C"), "h06C");
    }

    /// `EpisodeState::wisp_pick` picks the special from the profile: `compat` keeps the oracle's
    /// documented known-wrong `h06C` decode (`ordr/episode.py:542-543`) so the goldens stay pinned;
    /// `autonomous` uses the map's `h060` ship. The draw source is profile-dependent too: `compat`
    /// draws `PyRandom`, `autonomous` draws the shared `OI` (`:4111-:4119`).
    #[test]
    fn wisp_pick_special_follows_the_profile() {
        let mut autonomous = EpisodeState::new(EpisodeConfig {
            seed: 906,
            ..EpisodeConfig::default()
        });
        // Shared OI seed 1 takes the special branch on its first step (`mto(1, 10000)` = 1).
        autonomous.shared = SharedOi::new(1);
        autonomous.counts.clear();
        autonomous.picks = 0;
        assert_eq!(autonomous.config.profile, "autonomous");
        assert_eq!(autonomous.wisp_pick(), "h060");

        let mut compat = EpisodeState::new(EpisodeConfig::golden(906));
        compat.rng = PyRandom::new(906);
        compat.counts.clear();
        compat.picks = 0;
        assert_eq!(compat.config.profile, "compat");
        assert_eq!(compat.wisp_pick(), "h06C");
    }

    /// `wisp_pick_shared` mirrors `Zyt` `:34977-:35006` draw for draw on the shared `OI`.
    #[test]
    fn wisp_pick_shared_follows_zyt_draw_order() {
        const PO: [&str; 9] = [
            "h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006",
        ];
        // Special gate: exactly one draw, and neither counter moves (:34977-:34978).
        let mut shared = SharedOi::new(1);
        let after_first = {
            let mut probe = SharedOi::new(1);
            probe.step();
            probe.state()
        };
        let mut counts = BTreeMap::new();
        let mut picks = 0;
        assert_eq!(
            wisp_pick_shared(&mut shared, &mut counts, &mut picks, "h060"),
            "h060"
        );
        assert_eq!(shared.state(), after_first);
        assert_eq!(picks, 0);
        assert!(counts.is_empty());

        // Shared OI 1022923 clears the special gate (its first `mto(1, 10000)` is 9001); the odd
        // branch then costs exactly one `mto(0, 8)` and moves the parity counter (:35002-:35006).
        let mut shared = SharedOi::new(1_022_923);
        let mut counts = BTreeMap::new();
        let mut picks = 0;
        let pick = wisp_pick_shared(&mut shared, &mut counts, &mut picks, "h060");
        assert!(PO.contains(&pick.as_str()));
        assert_eq!(picks, 1);
        assert_eq!(counts.get(&pick).copied(), Some(1));
        let mut probe = SharedOi::new(1_022_923);
        probe.step();
        probe.step();
        assert_eq!(shared.state(), probe.state());
    }

    #[test]
    fn a_fresh_easy_reset_grants_the_maps_starting_gold() {
        let config = EpisodeConfig {
            difficulty: Difficulty::Easy,
            ..EpisodeConfig::default()
        };
        let state = EpisodeState::new(config);
        assert_eq!(START_GOLD, 50 + 10);
        assert_eq!(state.gold, START_GOLD);
        assert_eq!(state.lumber, START_LUMBER);
    }

    #[test]
    fn spawn_tables_match_the_oracle() {
        let map = map();
        let first = map.round_spawn_units(1, Difficulty::Easy).expect("r1");
        assert_eq!(first.len(), 35);
        assert_eq!(first[0], ("o00I".to_owned(), 135.0, 0.0, 300));
        let boss = map.round_spawn_units(10, Difficulty::Easy).expect("r10");
        assert_eq!(boss.len(), 1);
        assert_eq!(boss[0], ("o01V".to_owned(), 12325.0, 13.1, 275));
    }

    #[test]
    fn data_skills_match_the_oracle_counts() {
        let map = map();
        assert_eq!(map.hits.len(), 0.max(map.hits.len()));
        // The oracle has 143 unit rows carrying at least one data skill.
        let units: BTreeSet<&str> = map
            .hits
            .keys()
            .chain(map.auras.keys())
            .chain(map.multis.keys())
            .map(String::as_str)
            .collect();
        assert_eq!(units.len(), 143);
        assert_eq!(map.skills.len(), 72);
        assert_eq!(map.recipes.len(), 232);
        assert_eq!(map.recipes[0].0, "A00D");
    }

    #[test]
    fn evolution_timer_fires_on_the_101st_callback() {
        let mut timer = EvolutionTimer::start(0.0);
        timer.advance_to(1.98);
        assert!(!timer.replacement_due(), "not at 1.98 s");
        timer.advance_to(1.99);
        assert!(!timer.replacement_due(), "not at 1.99 s");
        assert!(
            timer.python_shortcut_due(2.0),
            "Python's 2.0 s is one tick early"
        );
        timer.advance_to(2.0);
        assert!(!timer.replacement_due(), "2.00 s is still 100 callbacks");
        timer.advance_to(2.019);
        assert!(!timer.replacement_due());
        timer.advance_to(2.02);
        assert!(timer.replacement_due(), "the 101st callback is 2.02 s");
        assert_eq!(timer.callbacks, 101);
    }

    /// `ddt` `:49371-:49377`: `Vdt = A9A1 level - 1`; 0 is untagged and the four array slots are all
    /// a stamp site can reach (`:36712` guards `CJt>=4`).
    #[test]
    fn evolution_lane_is_the_tag_minus_one() {
        assert_eq!(evolution_lane(0), None);
        for level in 1..=4u8 {
            assert_eq!(evolution_lane(level), Some(usize::from(level) - 1));
        }
        assert_eq!(evolution_lane(5), None);
        assert_eq!(evolution_lane(255), None);
        assert_eq!(EVOLUTION_LANES, 4);
        assert_eq!(EVOLUTION_EXP_TARGET, 140);
        assert_eq!(LANE_ZERO_TAG, 1);
    }

    fn evolution_state() -> EpisodeState {
        // The e0HP is a `held`-track unit; the golden auto-open track consumes e0IX immediately.
        let mut config = EpisodeConfig::golden(500);
        config.wisp_track = "held".to_owned();
        let mut state = EpisodeState::new(config);
        state.open_evolution();
        // Lanes 1-3 are the other CO players' opens (`:22048` qdt); this model has one player, so
        // the test seeds their bodies directly.
        for lane in 1..EVOLUTION_LANES {
            state.evolution[lane].body = Some("h00M".to_owned());
        }
        state
    }

    /// The four `JQ/UQ/CQ` arrays are independent: a level-2 death pays lane 1 only.
    #[test]
    fn each_a9a1_tag_pays_its_own_lane() {
        let mut state = evolution_state();
        for level in 1..=4u8 {
            state.evolution_kill(level);
            state.evolution_kill(level);
        }
        let exp: Vec<i64> = (0..EVOLUTION_LANES)
            .map(|lane| state.evolution[lane].exp)
            .collect();
        assert_eq!(exp, vec![2, 2, 2, 2]);

        // An untagged death and a tag no stamp site can write pay nothing and disturb no lane.
        state.evolution_kill(0);
        state.evolution_kill(5);
        let exp_after: Vec<i64> = (0..EVOLUTION_LANES)
            .map(|lane| state.evolution[lane].exp)
            .collect();
        assert_eq!(exp_after, exp);
    }

    /// `:49378-:49383`: no body or an activated lane pays nothing; `:49385` is equality, so 140 is
    /// also the cap.
    #[test]
    fn activation_is_at_exactly_140_and_then_stops() {
        let mut state = evolution_state();
        for _ in 0..139 {
            state.evolution_kill(3); // lane 2
        }
        assert_eq!(state.evolution[2].exp, 139);
        assert!(!state.evolution[2].activated);
        assert!(state.evolution[2].timer.is_none());
        assert_eq!(state.evolution[1].exp, 0);

        state.evolution_kill(3);
        assert_eq!(state.evolution[2].exp, 140);
        assert!(state.evolution[2].activated);
        assert!(state.evolution[2].timer.is_some());

        // A 141st tagged death is refused by the `CQ` guard (`:49381`).
        state.evolution_kill(3);
        assert_eq!(state.evolution[2].exp, 140);

        // Lane 0 has no body after the open drew one? It does: the open sets it. A death still pays.
        state.evolution_kill(1);
        assert_eq!(state.evolution[0].exp, 1);
    }

    /// `adt` `:35816-35842`: each lane's 0.02 s timer replaces only its own paused body, and the
    /// replacement is the 101st callback - 2.02 s after the 140th death.
    #[test]
    fn each_lane_replaces_its_own_body_at_2_02_seconds() {
        let mut state = evolution_state();
        let lane0_body = state.evolution[0].body.clone().expect("open drew a body");
        for _ in 0..140 {
            state.evolution_kill(1); // lane 0
            state.evolution_kill(3); // lane 2
        }
        let army_before = state.army.len();
        state.game_time = 2.0;
        state.advance_evolution();
        assert_eq!(state.army.len(), army_before, "2.00 s is one tick early");
        assert!(state.evolution[0].body.is_some());

        state.game_time += 0.02;
        state.advance_evolution();
        assert_eq!(state.army.len(), army_before + 2, "both active lanes");
        assert!(state.evolution[0].body.is_none());
        assert!(state.evolution[2].body.is_none());
        assert!(state.evolution[0].timer.is_none());
        assert!(state.evolution[2].timer.is_none());
        // Lane 1 never activated, so its body is untouched.
        assert!(state.evolution[1].body.is_some());
        // The replacement unit is the body's type (`:35827` GetUnitTypeId(UQ[wdt])).
        let added: Vec<&str> = state.army.units[army_before..]
            .iter()
            .map(|unit| unit.raw.as_str())
            .collect();
        assert_eq!(added, vec![lane0_body.as_str(), "h00M"]);
    }

    /// `Rqt` `:22067-:22072`: one e0HP is consumed, one `tO[Mto(0,12)]` unit is created and the body
    /// is one of the 32 `hQ` pool members.
    #[test]
    fn open_draws_the_body_from_the_hq_pool() {
        let map = map();
        let pool = map.pool("hQ");
        assert_eq!(pool.len(), 32, ":83572-:83603 add exactly 32 types");
        let golden = EpisodeState::new(EpisodeConfig::golden(500));
        assert_eq!(
            golden.evolution_wisps, 0,
            "auto-open compat has no held e0HP (env.py reset: only wisp_track='held' grants it)"
        );
        let mut held = EpisodeConfig::golden(500);
        held.wisp_track = "held".to_owned();
        let mut state = EpisodeState::new(held);
        assert_eq!(
            state.evolution_wisps, 1,
            "b9o :36427 grants one e0HP on the held track"
        );
        let army = state.army.len();
        state.open_evolution();
        assert_eq!(state.evolution_wisps, 0);
        assert_eq!(state.army.len(), army + 1, "one tO unit :22069");
        let body = state.evolution[0].body.clone().expect("body :22070");
        assert!(pool.contains(&body), "{body} is not in the hQ pool");
        assert_eq!(state.evolution[0].exp, 0, ":22077 JQ[qdt]=0");
        assert!(!state.evolution[0].activated);
        // No second e0HP exists (the script's only grant is :36427).
        let army = state.army.len();
        state.open_evolution();
        assert_eq!(state.army.len(), army);
    }

    /// `Ult` `:30465-:30477`: elimination kills the body, sets `CQ` and resets `JQ`.
    #[test]
    fn elimination_tears_the_lane_down() {
        let mut state = evolution_state();
        state.evolution_kill(1);
        state.evolution_eliminate(0);
        assert!(state.evolution[0].body.is_none());
        assert!(state.evolution[0].activated);
        assert_eq!(state.evolution[0].exp, 0);
        state.evolution_kill(1);
        assert_eq!(state.evolution[0].exp, 0, "CQ blocks any later gain");
        // Out-of-range lane is a no-op, not a panic.
        state.evolution_eliminate(9);
    }

    /// `ddt` `:49385-:49403` + `adt` `:35822`: a timer started mid-round keeps its real 2.02 s
    /// offset on the game clock instead of being measured from the round boundary.
    #[test]
    fn a_mid_round_timer_keeps_its_real_offset() {
        let mut state = evolution_state(); // opens lane 0
        let army_before = state.army.len();
        for _ in 0..140 {
            state.evolution_kill_at(1, 12.5);
        }
        assert!(state.evolution[0].activated);
        state.advance_evolution_to(14.51);
        assert_eq!(state.army.len(), army_before, "2.01 s is 100 callbacks");
        state.advance_evolution_to(14.52);
        assert_eq!(state.army.len(), army_before + 1, "the 101st callback");
        assert!(state.evolution[0].body.is_none());
    }

    /// Contract UNKNOWN 2: the script never sets `CQ` false (`:30470` and `:49386` are the only
    /// writes and both set it true) and the open body only writes `JQ` (`:22077`), so a re-opened
    /// lane stays blocked. The map has no second e0HP grant site (`:36427` is the only one), so the
    /// state is unreachable; this pins the rule, not a reachable path.
    #[test]
    fn reopening_does_not_clear_the_activation_flag() {
        let mut state = evolution_state();
        state.evolution_eliminate(0);
        state.evolution_wisps = 1;
        state.open_evolution();
        assert!(state.evolution[0].body.is_some(), "a second body exists");
        assert!(state.evolution[0].activated, "CQ is never set false");
        state.evolution_kill(1);
        assert_eq!(state.evolution[0].exp, 0, "the stale CQ blocks exp");
    }

    /// `acas@1` is exposed on the map data but charged by nothing (no cast-time budget).
    #[test]
    fn recipe_cast_times_match_the_measured_acas_distribution() {
        let map = map();
        for ability in ["A00D", "A005", "A037", "A011"] {
            let cast = map
                .recipe_cast_times
                .get(ability)
                .copied()
                .unwrap_or_else(|| panic!("{ability} must be a recipe ability"));
            assert!(
                (cast - 0.06).abs() < 1e-6,
                "{ability} declares acas@1 0.06, got {cast}"
            );
        }
        assert_eq!(
            map.recipe_cast_times.len(),
            267,
            "every parsed recipe ability"
        );
        let fast = map
            .recipe_cast_times
            .values()
            .filter(|cast| (**cast - 0.06).abs() < 1e-6)
            .count();
        let slow = map
            .recipe_cast_times
            .values()
            .filter(|cast| (**cast - 10.0).abs() < 1e-3)
            .count();
        assert_eq!(fast, 146, "146 abilities declare the 0.06 s cast");
        assert_eq!(slow, 4, "4 abilities declare the 10.0 s cast");
        assert_eq!(fast + slow, 150, "150 abilities declare any cast time");
    }

    /// The map's War Stomp stun: a stunned unit skips its attack for the stun duration and attacks
    /// again once it expires.
    #[test]
    fn a_stunned_unit_skips_its_attack_until_the_stun_expires() {
        let mut state = map_rule_state(Difficulty::Easy);
        state.army.units.clear();
        let mut unit = state.make_unit("h003");
        unit.ready = 0.0;
        state.army.add(unit).expect("army unit");
        // `pos_at(2176.0)` is `LC` (`DC.y - LC.y`), the waypoint the lane walks to.
        state.line.push(LaneRow {
            hp: 1.0e12,
            armor: 0.0,
            speed: 0,
            position: 2176.0,
            boss_raw: None,
            a11s: 21,
            a9a1: 1,
            a04m: 0,
            a11y: Default::default(),
            max_hp: 0.0,
            sid: 0,
        });
        let mut combat = RoundCombat::new(&mut state);
        let hp_before = state.line[0].hp;
        state.army.units[0].stun.apply(3.0);
        while combat.t < 3.0 - 1e-9 {
            combat.tick(&mut state);
        }
        assert_eq!(
            state.line[0].hp, hp_before,
            "a stunned unit does not attack"
        );
        assert_eq!(
            state.army.units[0].ready, 0.0,
            "a skipped unit spends no cooldown"
        );
        // `is_stunned` is strict: t == until is already free.
        combat.tick(&mut state);
        assert!(
            state.line[0].hp < hp_before,
            "the unit attacks once the stun expires"
        );
        assert!(
            state.army.units[0].ready > 0.0,
            "the attack spent the cooldown"
        );
    }

    #[test]
    fn a_non_stunned_unit_is_unaffected() {
        let mut state = map_rule_state(Difficulty::Easy);
        state.army.units.clear();
        let mut unit = state.make_unit("h003");
        unit.ready = 0.0;
        state.army.add(unit).expect("army unit");
        state.line.push(LaneRow {
            hp: 1.0e12,
            armor: 0.0,
            speed: 0,
            position: 2176.0,
            boss_raw: None,
            a11s: 21,
            a9a1: 1,
            a04m: 0,
            a11y: Default::default(),
            max_hp: 0.0,
            sid: 0,
        });
        let mut combat = RoundCombat::new(&mut state);
        let hp_before = state.line[0].hp;
        assert!(!state.army.units[0].stun.is_stunned(combat.t));
        combat.tick(&mut state);
        assert!(
            state.line[0].hp < hp_before,
            "an unstunned unit attacks on the first tick"
        );
    }

    fn map_rule_state(difficulty: Difficulty) -> EpisodeState {
        let mut config = EpisodeConfig::golden(500);
        // `golden()` replays the oracle's known deviations; these tests pin the map rule.
        config.oracle_compat = false;
        config.difficulty = difficulty;
        let mut state = EpisodeState::new(config);
        state.reset(500);
        state
    }

    #[test]
    fn oracle_compat_keeps_the_oracles_32_second_clock() {
        let golden = EpisodeConfig::golden(500);
        assert!(golden.oracle_compat);
        assert_eq!(golden.round_seconds(1), 32, "ordr/rules.py:round_seconds");
        let map_config = EpisodeConfig::default();
        assert!(!map_config.oracle_compat);
        assert_eq!(map_config.round_seconds(1), 35, "integer Gv=35 :639");
        assert_eq!(map_config.round_seconds(49), 35);
        assert_eq!(map_config.round_seconds(50), 60, "boss round :15418");
        assert_eq!(map_config.round_seconds(51), 32, "set Gv=32 :19881");
    }

    #[test]
    fn boss_surviving_its_round_ends_the_run() {
        // `Vfo` :31503-:31515: a boss round that ends with `Ct != 0` eliminates the player.
        let mut state = map_rule_state(Difficulty::Easy);
        state.round = 10;
        let mut combat = RoundCombat::new(&mut state);
        let boss = combat.boss_raw.clone().expect("round 10 is a boss round");
        state.line.push(LaneRow {
            hp: 1.0,
            armor: 0.0,
            speed: 1,
            position: 0.0,
            boss_raw: Some(boss),
            a11s: 21,
            a9a1: 1,
            a04m: 0,
            a11y: Default::default(),
            max_hp: 0.0,
            sid: 0,
        });
        combat.loop_done = true;
        combat.finish(&mut state);
        assert!(combat.boss_timeout);
        assert!(state.lost, "a live boss at round end is a defeat");

        // Killing it (`Ct` back to 0, :74252) leaves the run alive.
        let mut state = map_rule_state(Difficulty::Easy);
        state.round = 10;
        let mut combat = RoundCombat::new(&mut state);
        assert!(combat.boss_raw.is_some());
        combat.loop_done = true;
        combat.finish(&mut state);
        assert!(!combat.boss_timeout);
        assert!(!state.lost);
    }

    #[test]
    fn round_35_deadline_eliminates_hard_and_up_only() {
        // `o0o` `ffo==35` (:62253-:62302), thresholds :62255/:62267/:62279/:62291.
        for (difficulty, threshold) in [
            (Difficulty::Hard, 9),
            (Difficulty::Hell, 11),
            (Difficulty::God, 12),
            (Difficulty::Nightmare, 13),
        ] {
            let mut state = map_rule_state(difficulty);
            state.config.story_track = "cited-route".to_owned();
            state.round = 35;
            state.story_rv = threshold;
            advance_end(&mut state);
            assert!(state.lost, "{difficulty:?}: rv<= {threshold} at round 35");

            let mut state = map_rule_state(difficulty);
            state.config.story_track = "cited-route".to_owned();
            state.round = 35;
            state.story_rv = threshold + 1;
            advance_end(&mut state);
            assert!(
                !state.lost,
                "{difficulty:?}: rv above the threshold survives"
            );
        }
        // Easy and normal have no branch at all.
        for difficulty in [Difficulty::Easy, Difficulty::Normal] {
            let mut state = map_rule_state(difficulty);
            state.config.story_track = "cited-route".to_owned();
            state.round = 35;
            advance_end(&mut state);
            assert!(!state.lost, "{difficulty:?} has no round-35 branch");
        }
        // With the story off the deadline is inert (no stage can ever be cleared).
        let mut state = map_rule_state(Difficulty::Nightmare);
        state.round = 35;
        advance_end(&mut state);
        assert!(!state.lost, "story off: the deadline cannot fire");
    }

    #[test]
    fn round_50_zeroes_the_credits_on_hard_and_up() {
        // `M0o` :19844-:19859: at Dk==50 and `gp` (Lp>=3) `set wp[u0o]=0`.
        for difficulty in [
            Difficulty::Hard,
            Difficulty::Hell,
            Difficulty::God,
            Difficulty::Nightmare,
        ] {
            let mut state = map_rule_state(difficulty);
            state.round = 49;
            state.deaths = 20;
            advance_end(&mut state);
            assert_eq!(state.round, 50);
            assert_eq!(state.deaths, 0, "{difficulty:?}: 신세계 zeroes the credits");
        }
        for difficulty in [Difficulty::Easy, Difficulty::Normal] {
            let mut state = map_rule_state(difficulty);
            state.round = 49;
            state.deaths = 20;
            advance_end(&mut state);
            assert_eq!(state.deaths, 20, "{difficulty:?}: `gp` is false");
        }
    }

    #[test]
    fn deaths_suffered_counts_spent_credits_across_the_reset() {
        let mut state = map_rule_state(Difficulty::Hard);
        state.deaths_lost = 0;
        state.round = 49;
        state.deaths = 20;
        advance_end(&mut state);
        assert_eq!(state.deaths, 0);
        assert_eq!(state.deaths_suffered(), 0, "a reset is not a death");
        state.deaths_lost = 4;
        assert_eq!(state.deaths_suffered(), 4);
        assert_eq!(state.deaths_remaining(), 0);
    }

    /// One lane body at `position`, one army unit, autonomous profile: the shape every aura test
    /// below needs. `item_as` is zero so the only attack-speed term is the aura sum.
    fn aura_state(unit_raw: &str) -> EpisodeState {
        let mut state = map_rule_state(Difficulty::Easy);
        // `map_rule_state` keeps Golden's `compat` profile; the aura consumers are autonomous-only.
        state.config.profile = "autonomous".to_owned();
        state.army.units.clear();
        let mut unit = state.make_unit(unit_raw);
        unit.ready = 0.0;
        state.army.add(unit).expect("army unit");
        state
    }

    fn lane_at(state: &mut EpisodeState, position: f64) {
        state.line.push(LaneRow {
            hp: 1.0e12,
            armor: 0.0,
            speed: 0,
            position,
            boss_raw: None,
            a11s: 21,
            a9a1: 1,
            a04m: 0,
            a11y: Default::default(),
            max_hp: 0.0,
            sid: 0,
        });
    }

    /// FOUNDATION checkpoint 15: `h013`'s map handler `S2o` (:27158-:27170) runs through the
    /// interpreted script on every lane attack: `Mto(1,100)<=20` on the shared `OI` stream, then
    /// `aVo(...,500.,...,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)`. Spells against the lane
    /// defence, armour ignored (universal), and no fixed `SKILL_ROWS` proc on top.
    #[test]
    fn a_ported_map_handler_damages_the_lane_through_the_interpreted_script() {
        use crate::misc::AttackKind;
        use crate::spell::Body;
        let map = MapData::global().expect("map");
        let mut state = aura_state("h013");
        lane_at(&mut state, 2176.0);
        state.line[0].armor = 40.0;
        state.shared = SharedOi::new(12_345);
        let mut replay = SharedOi::new(12_345);
        let mut combat = RoundCombat::new(&mut state);
        let lane_raw = map.round_unit(combat.r).expect("round unit");
        let bonus = map.misc.damage_bonus(AttackKind::Spells, map.defense_kind(&lane_raw).expect("defence"));
        let mut fired = 0;
        for _ in 0..200 {
            let mut hits = BTreeMap::new();
            assert!(combat.spell_on_attack(&mut state, 0, Body::Lane(0), &mut hits, 0.0));
            let expect = replay.mto(1, 100) <= 20;
            if expect {
                // `aVo` (:4479) draws once more: `yto(1.,1.)` (:4470) steps `OI` for its factor.
                replay.step();
            }
            match hits.get(&0) {
                Some(amount) => {
                    assert!(expect, "a hit without the map's roll");
                    assert!((amount - 500.0 * bonus).abs() < 1e-6, "{amount} vs 500 x {bonus}");
                    fired += 1;
                }
                None => assert!(!expect, "the map's roll fired but no hit landed"),
            }
        }
        assert_eq!(state.shared, replay, "the handler draws exactly once per attack");
        assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
        assert_eq!(state.spell_dispatches, 200);
        assert_eq!(state.procs, fired);
        assert!(fired > 20 && fired < 70, "{fired}");
    }

    /// FOUNDATION checkpoint 16: every dispatched handler runs from `RoundCombat::tick` on a lane
    /// for 60 s of game time without a runtime fault, and the handlers that start timers or
    /// delay their damage have them fire on the game clock inside the tick.
    #[test]
    fn dispatched_handlers_run_their_timers_through_the_lane_tick() {
        let mut with_timers = Vec::new();
        let mut with_buffs: Vec<(&str, String)> = Vec::new();
        let mut residual: std::collections::BTreeMap<(String, String), u64> = std::collections::BTreeMap::new();
        for unit in crate::spell::SAMPLED_CLEAN {
            let mut state = aura_state(unit);
            lane_at(&mut state, 2176.0);
            state.shared = SharedOi::new(4_321);
            let mut combat = RoundCombat::new(&mut state);
            for _ in 0..600 {
                if state.line.is_empty() {
                    lane_at(&mut state, 2176.0);
                }
                combat.tick(&mut state);
            }
            for (native, count) in &state.spell_rollbacks {
                *residual.entry((unit.to_owned(), native.clone())).or_insert(0) += count;
            }
            assert!(state.spell_errors.is_empty(), "{unit}: {:?}", state.spell_errors);
            // `h07G` never attacks a row at this distance, so it never dispatches here.
            assert_eq!(state.spell_dispatches == 0, unit == "h07G", "{unit}");
            if state.spell_timer_fires > 0 {
                with_timers.push(unit);
            }
            if !state.spell_buffs.is_empty() {
                let kinds: BTreeSet<String> = state.spell_buffs.values().flat_map(|m| m.iter().map(|(id, b)| format!("{}:{:?}", crate::spell::rawcode(*id), b.kind))).collect();
                with_buffs.push((unit, kinds.into_iter().collect::<Vec<_>>().join(",")));
            }
        }
        // FOUNDATION checkpoint 30: the dispatched set is a 400-dispatch *sample* (two targets, four
        // mana configurations, 30 s of timers each); the 600-tick run here reaches deeper into one
        // machine than the sample does. Every rollback is recorded
        // (`EpisodeState::spell_rollbacks`), never silently dropped, and which ones remain is pinned
        // exactly - so a new one cannot appear unnoticed. `h0A1` (`Wmt` :32380) is the one: it writes
        // `A04Q` on a body that is not the stage (the row is the stage's damage-taken ability: on
        // another body it is only a marker level, and the port refuses it there) and gives a dummy an
        // `A141` base the port does not model.
        // FOUNDATION checkpoint 31: `A141` is an `AOae` row, so a dummy may now carry it and
        // `h0A1`'s timer no longer rolls back there; the write it still cannot make is `A04Q` on a
        // body that is not the stage (a row whose `Def5` this batch did not take up), 44 of the
        // 600 ticks instead of 56.
        // FOUNDATION checkpoint 37: `h0A1`'s 44 `A04Q` rollbacks are gone - the row is admitted on a
        // world body now and its `Def5` is a term of the lane's damage. The 600-tick run reaches two
        // different ones instead: `h0AD` (`pko` :64648), whose machine gets through its `A04O` write
        // to `IssueTargetOrder(Mo,"innerfire",u)` (`:12079`) on an `Ainf` row the port refuses at the
        // order, and `h0CB` (`vFo` :73681), whose dash machine ends by killing the body it moved
        // (`KillUnit` of a world unit) - a death the port has no army path for.
        let expected: std::collections::BTreeMap<(String, String), u64> = [
            (("h0AD".to_owned(), "IssueTargetOrder innerfire on an ability the port does not model".to_owned()), 45),
            (("h0CB".to_owned(), "KillUnit of a world unit".to_owned()), 290),
        ]
        .into_iter()
        .collect();
        assert_eq!(residual, expected, "every dispatched handler's remaining rollbacks, pinned");
        // `h01T`/`h033`/`h071`/`h09K`/`h09L` start timers or delay point damage; checkpoint 17
        // adds `h0CF`; checkpoint 18 (hero pools, sound presentation, `GetLocalPlayer`, start
        // locations) adds `H08W`, `h03J`, `h05S`, `h05V`; checkpoint 22 (unit events, body state,
        // `umvs`) dispatches 19 more handlers and the ones that run a timer on this lane are
        // `h01Y`, `h02Q`, `h02T`, `h02X`, `h02Y`, `h03S`, `h043`, `h04U`, `h077`, `h07I`, `h07R`,
        // `h08I`, `h0BI`, `h0BQ`, `h0C8`, `h0CP`; checkpoint 23 (the trigger object, ownership) adds
        // `H0BV`, `h09Q` and `h0CM`. Checkpoint 28 adds the two handlers the `MathRound` tie
        // finishes - `H05N` and `H0A5`, one `lWF` :58764 body - which dispatch on this lane and
        // start their own timers. Checkpoint 29 adds `h012`, `h058`, `h07Z` (their only stop was a
        // body's `BlzPauseUnitEx`, now accepted), `h07J` (an `A11S` level write) and `h0BF`.
        // 78 of the 148 dispatch and start a timer on this lane (FOUNDATION checkpoint 30: the
        // inferno and level-row handlers are most of the 41 new ones); checkpoint 31 adds the five
        // it finishes - `h02E` (the `stop` order), `h03B` and `h09M`/`h0CE` (an `AOae` aura row) and
        // `h03Z` - of which four start a timer here, for 82 of the 153. Checkpoint 32 adds the five
        // of its thirteen that reach a timer on this lane - `H095` (`Eht` :10670, the flying dummy's
        // 60-unit test) and the hero-bonus readers `H09A`/`H0AY`, `H09D`, `H09E` and `H0AE`, plus
        // `h05I`/`h0A6`/`h0BC` from the `e01J` creation - for 91 of the 166. Checkpoint 33 adds
        // `h0AC` (its `SetPlayerState` reward runs on a timer), for 92 of the 168. Checkpoint 34
        // adds the nine it finishes - `H08J`/`H0B5` (the stat-free `e0EB` kit), `H0B2`/`H0B3` (the
        // parent `spd` row behind `GetUnitMoveSpeed`), `H0B4` (the stat-free `e0N6`/`e0N0` kits),
        // `H0BL`/`H0BO` (the null charge of the `on` counter), `h04F` (the stat-free `e0HQ` kit)
        // and `h04Q` (the null charge of the `st` counter) - and every one of the nine starts a
        // timer on this lane, for 101 of the 177. Checkpoint 35 adds the two the `AHtb`
        // `thunderbolt` cast finishes - `h01X` and `h02F`, each ordering an `e01J`/`e01T` dummy's
        // bolt at the row - and both start a timer, for 103 of the 179. Checkpoint 36 adds the three
        // of its four that start a timer here - `H08X` (a body's `SetUnitFacingTimed`), `h09R` and
        // `h0CJ` (the null-location creation; `H09C`, the same native's other site, runs no timer on
        // this lane) - for 106 of the 183. Checkpoint 37 adds nine: `h057` (the bone-look pair),
        // `h05E`/`h07M`/`h0AD`/`h0BW` (the `A04Q`/`A04O` writes), `h09N`/`h09W`/`h0A2` (a body's
        // move) and `h0CB` (the move and then the immediate turn), for 115 of the 194; `h031` and
        // `h03X`, the other two the `A04Q` write finishes, run no timer on this lane.
        assert_eq!(
            with_timers,
            [
                "H05N", "H08E", "H08J", "H08W", "H08X", "H08Y", "H095", "H097", "H098", "H09A", "H09B", "H09D", "H09E", "H09G", "H09H", "H09I", "H0A5", "H0AE",
                "H0AY", "H0B1", "H0B2", "H0B3", "H0B4", "H0B5", "H0BD", "H0BE", "H0BK", "H0BL", "H0BO", "H0BV", "H0BX", "H0BY", "H0BZ", "H0C0", "h012", "h01Q",
                "h01T", "h01X", "h01Y", "h02E", "h02F", "h02Q", "h02S", "h02T", "h02X", "h02Y", "h02Z", "h032", "h033", "h03B", "h03J", "h03S", "h03V", "h043",
                "h046", "h048", "h04E", "h04F", "h04G", "h04Q", "h04U", "h057", "h058", "h059", "h05C", "h05E", "h05F", "h05I", "h05S", "h05V", "h06V", "h071",
                "h077", "h07I", "h07J", "h07M", "h07R", "h07Z", "h081", "h087", "h08F", "h08I", "h08Q", "h09K", "h09L", "h09M", "h09N", "h09Q", "h09R", "h09U",
                "h09W", "h09Y", "h0A0", "h0A1", "h0A2", "h0A3", "h0A6", "h0AC", "h0AD", "h0B7", "h0BC", "h0BF", "h0BI", "h0BM", "h0BQ", "h0BW", "h0C8", "h0CB",
                "h0CD", "h0CE", "h0CF", "h0CJ", "h0CK", "h0CM", "h0CP",
            ]
        );
        // Dummy casts on this lane: `h02G` (`nmF` :62035) `A0F1` bloodlust on the attacker;
        // `h02O` (`kEt` :56457) and `h02S` have an `e03V`-style kit dummy bolt the row (`Awfb`,
        // no `abuf`: an unnamed stun).
        let stun = "\0\0\0\0:Stun".to_owned();
        // Checkpoint 18: `h05G` and `h072` reach their `h04V` (`hhou`, attacks off) dummies: an
        // unnamed `Awfb` stun and an `Aslo` slow. Checkpoint 22 adds `h07I` (`B05S` bloodlust) and
        // `h08I` (`B06O` frost armor, `Ufa2` 0 armour - the map's row carries no armour term).
        // Checkpoint 25 adds `H0CL` (`wLo` :74791) and `h00U` (`vmo` :74266): both cast bloodlust by
        // id (`IssueTargetOrderById(dummy,OrderId("bloodlust"),target)`), which the order-id arms
        // only decode once the script's own literals are in the table. `H0CL`'s row carries
        // `Blo1` 0 (a bloodlust whose only content is the buff) and `h00U`'s 3.6. Checkpoint 28 adds
        // `H05N`/`H0A5` (`lWF` :58764), the two the `MathRound` tie finishes: they reach an `Awfb`
        // row with no `abuf`, i.e. the unnamed stun the port already models. Checkpoint 31 adds the
        // five it finishes: `h02E` (`Mjo` :20743) reaches an unnamed stun, `h03Z` (`tht` :70912) the
        // same, `h03B` (`CBt` :7739) a `Bslo` slow beside its `A06N` aura, and `h09M` (`t1o`
        // :70129) / `h0CE` (`F1o` :11114) a `B07E` frost armour beside `A109`, for 60 of the 153.
        // Checkpoint 32 adds nine: `H09A`/`H0AY`/`H09D`/`H09E` reach a `Bslo` slow (the two `XOo`
        // bodies 0.5, `vat`/`Qat` 2.5), `H095` an unnamed stun, `h03Y`/`h076` an unnamed stun,
        // `h05I` a `Bslo` slow and `h0BC` an unnamed stun, for 69 of the 166. Checkpoint 33 adds
        // `H08Z`, whose dummy's `A0UE` `AHtb` row is ordered at a body for an unnamed stun, for 70
        // of the 168; `h0AC`'s own reward is beside it, a `B02X` bloodlust. Checkpoint 34 adds
        // nine: `H08J`/`H0B3`/`H0B4`/`H0B5` reach an unnamed stun, `H0B2` the same beside a `B08I`
        // frost armour, `H0BL`/`H0BO` a `Bslo` slow (0.25), `h04F` the unnamed stun beside a `B08G`
        // frost armour, and `h04Q` a `B05Y` bloodlust (1.75) - for 80 of the 177. Checkpoint 35 adds
        // `h01X` and `h02F`: each reaches the unnamed stun its `AHtb` bolt lands on the row, for 82
        // of the 179. Checkpoint 36 adds `h0CJ`, whose `S8o` body - once the null-location creation
        // stops rolling it back - casts its `B09B` frost armour on the row, for 83 of the 183.
        // Checkpoint 37 adds eight: `h031`/`h07M`/`h09W`/`h0A2`/`h0AD`/`h0BW` reach an unnamed stun,
        // `h03X` a `Bslo` slow (0.3) and `h057` an unnamed stun beside a `B03P` frost armour, for 91
        // of the 194 (`h09N`, `h05E` and `h0CB` land no buff on this lane).
        assert_eq!(
            with_buffs,
            [
                ("H05N", stun.clone()),
                ("H08E", stun.clone()),
                ("H08J", stun.clone()),
                ("H08Z", stun.clone()),
                ("H095", stun.clone()),
                ("H097", stun.clone()),
                ("H098", stun.clone()),
                ("H09A", "Bslo:Slow { move_speed: 0.5, attack_speed: 0.0 }".to_owned()),
                ("H09D", "Bslo:Slow { move_speed: 2.5, attack_speed: 0.0 }".to_owned()),
                ("H09E", "Bslo:Slow { move_speed: 2.5, attack_speed: 0.0 }".to_owned()),
                ("H09G", "Bslo:Slow { move_speed: 0.5, attack_speed: 0.0 }".to_owned()),
                ("H09H", "Bslo:Slow { move_speed: 0.5, attack_speed: 0.0 }".to_owned()),
                ("H09I", "B03W:Bloodlust { attack_speed: 1.0 }".to_owned()),
                ("H0A5", stun.clone()),
                ("H0AY", "Bslo:Slow { move_speed: 0.5, attack_speed: 0.0 }".to_owned()),
                ("H0B1", stun.clone()),
                ("H0B2", "\0\0\0\0:Stun,B08I:FrostArmor { armor: 0.0 }".to_owned()),
                ("H0B3", stun.clone()),
                ("H0B4", stun.clone()),
                ("H0B5", stun.clone()),
                ("H0BD", "\0\0\0\0:Stun,B06N:Bloodlust { attack_speed: 5.0 }".to_owned()),
                ("H0BE", "\0\0\0\0:Stun,B06N:Bloodlust { attack_speed: 5.0 }".to_owned()),
                ("H0BK", "\0\0\0\0:Stun,B06C:Bloodlust { attack_speed: -2.25 }".to_owned()),
                ("H0BL", "Bslo:Slow { move_speed: 0.25, attack_speed: 0.0 }".to_owned()),
                ("H0BO", "Bslo:Slow { move_speed: 0.25, attack_speed: 0.0 }".to_owned()),
                ("H0BX", "\0\0\0\0:Stun,B06G:FrostArmor { armor: 0.0 }".to_owned()),
                ("H0BY", "\0\0\0\0:Stun,B06G:FrostArmor { armor: 0.0 }".to_owned()),
                ("H0BZ", "\0\0\0\0:Stun,B06N:Bloodlust { attack_speed: 5.0 }".to_owned()),
                ("H0C0", "\0\0\0\0:Stun,B06N:Bloodlust { attack_speed: 5.0 }".to_owned()),
                ("H0CL", "B09H:Bloodlust { attack_speed: 0.0 }".to_owned()),
                ("h00U", "B00F:Bloodlust { attack_speed: 3.6 }".to_owned()),
                ("h01Q", stun.clone()),
                ("h01V", stun.clone()),
                ("h01X", stun.clone()),
                ("h02A", stun.clone()),
                ("h02B", stun.clone()),
                ("h02C", stun.clone()),
                ("h02E", stun.clone()),
                ("h02F", stun.clone()),
                ("h02G", "B02H:Bloodlust { attack_speed: 4.0 }".to_owned()),
                ("h02O", stun.clone()),
                ("h02S", stun.clone()),
                ("h02W", stun.clone()),
                ("h02Z", stun.clone()),
                ("h030", stun.clone()),
                ("h031", stun.clone()),
                ("h032", "B01A:Bloodlust { attack_speed: 0.45 }".to_owned()),
                ("h035", stun.clone()),
                ("h03B", "\0\0\0\0:Stun,Bslo:Slow { move_speed: 0.25, attack_speed: 0.0 }".to_owned()),
                ("h03L", stun.clone()),
                ("h03O", stun.clone()),
                ("h03V", stun.clone()),
                ("h03X", "Bslo:Slow { move_speed: 0.3, attack_speed: 0.0 }".to_owned()),
                ("h03Y", stun.clone()),
                ("h03Z", stun.clone()),
                ("h041", stun.clone()),
                ("h047", stun.clone()),
                ("h048", "B01S:FrostArmor { armor: 0.0 }".to_owned()),
                ("h04F", "\0\0\0\0:Stun,B08G:FrostArmor { armor: 0.0 }".to_owned()),
                ("h04G", "B05O:Bloodlust { attack_speed: 0.0 }".to_owned()),
                ("h04Q", "B05Y:Bloodlust { attack_speed: 1.75 }".to_owned()),
                ("h057", "\0\0\0\0:Stun,B03P:FrostArmor { armor: 0.0 }".to_owned()),
                ("h059", "\0\0\0\0:Stun,B02Z:FrostArmor { armor: 0.0 }".to_owned()),
                ("h05C", "\0\0\0\0:Stun,B04I:Bloodlust { attack_speed: -0.15 },Bslo:Slow { move_speed: 0.6, attack_speed: 0.0 }".to_owned()),
                ("h05F", stun.clone()),
                ("h05G", stun.clone()),
                ("h05I", "Bslo:Slow { move_speed: 0.6, attack_speed: 0.0 }".to_owned()),
                ("h06U", "\0\0\0\0:Stun,B077:Bloodlust { attack_speed: 4.0 }".to_owned()),
                ("h06V", stun.clone()),
                ("h072", "Bslo:Slow { move_speed: 0.7, attack_speed: 0.0 }".to_owned()),
                ("h076", stun.clone()),
                ("h07I", "B05S:Bloodlust { attack_speed: 4.0 }".to_owned()),
                ("h07M", stun.clone()),
                ("h08F", "B01S:FrostArmor { armor: 0.0 }".to_owned()),
                ("h08I", "B06O:FrostArmor { armor: 0.0 }".to_owned()),
                ("h09M", "\0\0\0\0:Stun,B07E:FrostArmor { armor: 0.0 }".to_owned()),
                ("h09U", "\0\0\0\0:Stun,B04I:Bloodlust { attack_speed: -0.15 },Bslo:Slow { move_speed: 0.6, attack_speed: 0.0 }".to_owned()),
                ("h09W", stun.clone()),
                ("h09Y", "B01A:Bloodlust { attack_speed: 0.45 }".to_owned()),
                ("h0A1", "\0\0\0\0:Stun,B081:FrostArmor { armor: 0.0 },B08E:Bloodlust { attack_speed: 0.0 }".to_owned()),
                ("h0A2", stun.clone()),
                ("h0A3", "B07Z:FrostArmor { armor: 0.0 }".to_owned()),
                ("h0AC", "B02X:Bloodlust { attack_speed: 5.0 }".to_owned()),
                ("h0AD", stun.clone()),
                ("h0BB", stun.clone()),
                ("h0BC", stun.clone()),
                ("h0BM", stun.clone()),
                ("h0BW", stun.clone()),
                ("h0CD", "Bslo:Slow { move_speed: 0.5, attack_speed: 0.0 }".to_owned()),
                ("h0CE", "\0\0\0\0:Stun,B07E:FrostArmor { armor: 0.0 }".to_owned()),
                ("h0CJ", "B09B:FrostArmor { armor: 0.0 }".to_owned()),
            ]
        );
    }

    /// FOUNDATION checkpoint 27: a live `metamorphosis` form is what the layer sees of the body -
    /// the form's own type id and its own `uabi` - for as long as the row's `ahdu` says. `A0ON`
    /// swaps `H091` and `H0B6`, both of which carry the row itself.
    #[test]
    fn a_morph_presents_its_form_to_the_spell_layer() {
        use crate::spell::{body_key, type_id, Body, MorphForm};
        let mut state = aura_state("H091");
        lane_at(&mut state, 2176.0);
        let key = body_key(Body::Army(state.army.units[0].uid));
        state.spell_morphs.insert(key, MorphForm { type_id: type_id("H0B6"), back_to: type_id("H091"), until: Some(100.0) });
        let combat = RoundCombat::new(&mut state);
        let layer = state.map.spell_layer().expect("layer");
        let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 10.0);
        assert_eq!(units[0].type_id, type_id("H0B6"), "the form is the body's type");
        assert_eq!(units[0].abilities.get(&type_id("A0ON")), Some(&1), "the form's own uabi");
        assert_eq!(state.spell_morph_raw(key, "H091", 10.0), "H0B6");
        // Past the row's `ahdu` the body is its own type again, and the presentation follows.
        assert_eq!(state.spell_morph_raw(key, "H091", 100.0), "H091");
        let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 100.0);
        assert_eq!(units[0].type_id, type_id("H091"));
    }

    /// FOUNDATION checkpoint 37: the two episode-side numbers this checkpoint adds. An army body's
    /// `SetUnitX`/`SetUnitY` moves its own station, so the next dispatch presents (and reads) it
    /// where the script put it; a lane row's `A04N`/`A04O` ladder joins its armour and its `A04Q`
    /// level scales a spells/magic hit by the same `Def5` column the stage body uses.
    #[test]
    fn a_moved_body_and_a_lane_rows_ladders_reach_the_episode() {
        use crate::spell::{body_key, lane_key, Effect, Body, A04N, A04O};
        let mut state = aura_state("h013");
        lane_at(&mut state, 2176.0);
        let combat = RoundCombat::new(&mut state);
        let layer = state.map.spell_layer().expect("layer");
        let uid = state.army.units[0].uid;
        let key = body_key(Body::Army(uid));
        // A move lands on the unit's own station, which is what `spell_world` presents.
        combat.spell_apply(
            &mut state,
            vec![Effect::Position { target: Body::Army(uid), key, x: -3100.0, y: 77.0 }],
            &mut BTreeMap::new(),
            10.0,
            "test",
            None,
        );
        assert_eq!(state.army.units[0].position, (-3100.0, 77.0));
        let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 10.0);
        assert_eq!((units[0].x, units[0].y), (-3100.0, 77.0), "the presentation follows the station");
        // A lane row's armour ladders: `A04N` -3 a level, `A04O` -70 at level 2.
        let lane = lane_key(0, state.line[0].sid);
        // `DAMAGE_TYPE_NORMAL` (4) is the one type armour reduces.
        let hit = || vec![Effect::Damage { target: Body::Lane(0), amount: 100000.0, attack: 0, damage: 4 }];
        let mut plain = BTreeMap::new();
        combat.spell_apply(&mut state, hit(), &mut plain, 10.0, "test", None);
        for (ability, level) in [(A04N, 2), (A04O, 2)] {
            combat.spell_apply(
                &mut state,
                vec![Effect::Level { target: Body::Lane(0), key: lane, ability, level }],
                &mut BTreeMap::new(),
                10.0,
                "test",
                None,
            );
        }
        let mut stacked = BTreeMap::new();
        combat.spell_apply(&mut state, hit(), &mut stacked, 10.0, "test", None);
        assert!(stacked[&0] > plain[&0], "-73 armour takes more: {:?} vs {:?}", plain, stacked);
        // `A04Q` at level 1 is `Def5` 0.75 for a spells hit (attack type 0) and `Def1` 1.0 for a
        // piercing one (attack type 2).
        let mut spell = BTreeMap::new();
        combat.spell_apply(&mut state, vec![Effect::Damage { target: Body::Lane(0), amount: 100000.0, attack: 0, damage: 0 }], &mut spell, 10.0, "test", None);
        let mut pierce = BTreeMap::new();
        combat.spell_apply(&mut state, vec![Effect::Damage { target: Body::Lane(0), amount: 100000.0, attack: 2, damage: 0 }], &mut pierce, 10.0, "test", None);
        combat.spell_apply(
            &mut state,
            vec![Effect::Level { target: Body::Lane(0), key: lane, ability: crate::spell::A04Q, level: 1 }],
            &mut BTreeMap::new(),
            10.0,
            "test",
            None,
        );
        let mut spell_q = BTreeMap::new();
        combat.spell_apply(&mut state, vec![Effect::Damage { target: Body::Lane(0), amount: 100000.0, attack: 0, damage: 0 }], &mut spell_q, 10.0, "test", None);
        let mut pierce_q = BTreeMap::new();
        combat.spell_apply(&mut state, vec![Effect::Damage { target: Body::Lane(0), amount: 100000.0, attack: 2, damage: 0 }], &mut pierce_q, 10.0, "test", None);
        assert!((spell_q[&0] - spell[&0] * 0.75).abs() < 1e-3, "Def5 0.75 at level 1: {:?} vs {:?}", spell, spell_q);
        assert_eq!(pierce_q[&0], pierce[&0], "Def1 is 1.0 at every level");
    }

    /// FOUNDATION checkpoint 31: the two numbers this checkpoint adds reach the episode. A body's
    /// `berserk` buff raises the spell damage it takes (the `bsk3` term), and a script dummy's
    /// `AOae` row is an area the lane walk reads at the dummy's own point for its timed life.
    #[test]
    fn a_berserk_buff_and_a_dummy_aura_are_read_by_the_episode() {
        use crate::spell::{lane_key, type_id, AuraSource, Body, Buff, BuffKind, Effect};
        let mut state = aura_state("h013");
        lane_at(&mut state, 2176.0);
        let combat = RoundCombat::new(&mut state);
        let key = lane_key(0, state.line[0].sid);
        let hit = || vec![Effect::Damage { target: Body::Lane(0), amount: 1000.0, attack: 0, damage: 0 }];
        let mut plain = BTreeMap::new();
        combat.spell_apply(&mut state, hit(), &mut plain, 10.0, "test", None);
        assert!(plain[&0] > 0.0, "a plain hit lands something to compare with");
        combat.spell_apply(
            &mut state,
            vec![Effect::Buff {
                target: Body::Lane(0),
                key,
                id: type_id("B06J"),
                buff: Buff { kind: BuffKind::Berserk { damage_taken: 0.1 }, level: 1, from: 10.0, until: 310.0 },
            }],
            &mut BTreeMap::new(),
            10.0,
            "test",
            None,
        );
        let mut berserked = BTreeMap::new();
        combat.spell_apply(&mut state, hit(), &mut berserked, 10.0, "test", None);
        // `damage_taken` is an f32, so the factor is 0.1 as the engine would hold it; compare
        // against the same f32 value rather than a decimal literal.
        assert!((berserked[&0] - plain[&0] * (1.0 + f64::from(0.1f32))).abs() < 1e-6, "{:?} vs {:?}", plain, berserked);
        assert!((state.spell_damage_increase(key, 10.0) - f64::from(0.1f32)).abs() < 1e-9);
        // Past the buff's expiry the hit is the plain one again.
        let mut expired = BTreeMap::new();
        combat.spell_apply(&mut state, hit(), &mut expired, 400.0, "test", None);
        assert!((expired[&0] - plain[&0]).abs() < 1e-6);
        // The aura: a dummy's area around (1500, 3000) with an 800 radius, alive for 2 s.
        combat.spell_apply(
            &mut state,
            vec![Effect::Aura {
                unit: 7,
                source: AuraSource { x: 1500.0, y: 3000.0, radius: 800.0, move_speed: -0.1, attack_speed: 0.0, until: 12.0 },
            }],
            &mut BTreeMap::new(),
            10.0,
            "test",
            None,
        );
        assert!((state.spell_aura_move(1500.0, 3500.0, 10.0) + 0.1).abs() < 1e-9, "inside the radius");
        assert_eq!(state.spell_aura_move(3000.0, 3500.0, 10.0), 0.0, "outside it");
        assert_eq!(state.spell_aura_move(1500.0, 3500.0, 12.5), 0.0, "past the dummy's timed life");
        assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
    }

    /// FOUNDATION checkpoint 28: `SetUnitPropWindow` is a body's own state, so the write has to
    /// outlive the dispatch that made it. The map's eight write sites are its busy flag
    /// (`SetUnitPropWindowBJ(u,64.)` beside `GetUnitPropWindow(u)*bj_RADTODEG != 64.`), and the guard
    /// that matters is the *next* attack's, i.e. a later dispatch over a freshly built world.
    #[test]
    fn a_prop_window_write_survives_into_the_next_attack() {
        use crate::spell::{lane_key, Body, Effect};
        let mut state = aura_state("h013");
        lane_at(&mut state, 2176.0);
        let combat = RoundCombat::new(&mut state);
        let layer = state.map.spell_layer().expect("layer");
        let key = lane_key(0, state.line[0].sid);
        let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 10.0);
        let row = units.iter().find(|u| u.body == Body::Lane(0)).expect("lane row");
        assert_eq!(row.prop_window, Some(65.0f32.to_radians()), "a fresh row stands in its own `uprw`");
        let mut lane = BTreeMap::new();
        let busy = 64f32.to_radians();
        combat.spell_apply(&mut state, vec![Effect::PropWindow { target: Body::Lane(0), key, value: busy }], &mut lane, 10.0, "test", None);
        let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 40.0);
        let row = units.iter().find(|u| u.body == Body::Lane(0)).expect("lane row");
        assert_eq!(row.prop_window, Some(busy), "the next attack's guard reads the write");
        let army = units.iter().find(|u| matches!(u.body, Body::Army(_))).expect("army body");
        assert_eq!(army.prop_window, Some(60.0f32.to_radians()), "and no other body follows it");
        assert_eq!(state.spell_prop_windows.len(), 1);
    }

    /// FOUNDATION checkpoint 29: an ability level a dispatch writes on a world body belongs to the
    /// body, so the *next* attack's world has to present it. `A11S` is the case that matters: the
    /// row is stamped with it at round start (`:57269`) and `damage_scale` = `0.79+0.01*level` is
    /// the damage the row takes, so `qEt`'s stack (`:13056`) is a modelled engine effect, not just a
    /// counter; `A04P` is a counter the script reads back (`GetUnitAbilityLevel(HXt,$41303450)-1==40`
    /// in `Fgt` `:12605`) and whose own armour ladder this checkpoint does not apply (a residual).
    #[test]
    fn an_ability_level_write_survives_into_the_next_attack() {
        use crate::spell::{lane_key, type_id, Body, Effect};
        let mut state = aura_state("h013");
        lane_at(&mut state, 2176.0);
        let combat = RoundCombat::new(&mut state);
        let layer = state.map.spell_layer().expect("layer");
        let key = lane_key(0, state.line[0].sid);
        let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 10.0);
        let row = units.iter().find(|u| u.body == Body::Lane(0)).expect("lane row");
        assert_eq!(row.abilities.get(&type_id("A11S")), Some(&21), "the round's own stamp");
        assert!(!row.abilities.contains_key(&type_id("A04P")));
        let mut lane = BTreeMap::new();
        combat.spell_apply(
            &mut state,
            vec![
                Effect::Level { target: Body::Lane(0), key, ability: crate::spell::A11S, level: 31 },
                Effect::Level { target: Body::Lane(0), key, ability: crate::spell::A04P, level: 41 },
            ],
            &mut lane,
            10.0,
            "test",
            None,
        );
        assert!(lane.is_empty() && state.spell_errors.is_empty());
        assert_eq!(state.line[0].a11s, 31, "the stack lands on the row the lane model reads");
        let units = combat.spell_world(&state, Some((0, Body::Lane(0))), layer, 40.0);
        let row = units.iter().find(|u| u.body == Body::Lane(0)).expect("lane row");
        assert_eq!(row.abilities.get(&type_id("A11S")), Some(&31), "the next attack reads the new level");
        assert_eq!(row.abilities.get(&type_id("A04P")), Some(&41));
        // The body the write did not name keeps its own level.
        let other = units.iter().find(|u| u.body == Body::Lane(1));
        if let Some(other) = other {
            assert_eq!(other.abilities.get(&type_id("A11S")), Some(&21));
        }
    }

    /// FOUNDATION checkpoint 17: a dummy `firebolt` stun on a lane row stops its walk until it
    /// expires, and `UnitRemoveBuffs(u, false, true)` (the A11Y `N3o` strip, `:21005`) lifts it.
    #[test]
    fn a_negative_buff_strip_lifts_a_lane_stun() {
        use crate::spell::{lane_key, Body, Buff, BuffKind, Effect};
        let mut state = aura_state("h013");
        lane_at(&mut state, 2176.0);
        let combat = RoundCombat::new(&mut state);
        let key = lane_key(0, state.line[0].sid);
        // A bolt that left at 10 s and lands at 10.5 s.
        let stun = Buff { kind: BuffKind::Stun, level: 1, from: 10.5, until: 50.0 };
        let mut lane = BTreeMap::new();
        combat.spell_apply(&mut state, vec![Effect::Buff { target: Body::Lane(0), key, id: 0, buff: stun }], &mut lane, 10.0, "test", None);
        assert!(!state.spell_stunned(key, 10.2), "still in flight");
        assert!(state.spell_stunned(key, 20.0) && !state.spell_stunned(key, 50.0));
        state.line[0].a11y.stunned_until = 500.0;
        combat.spell_apply(&mut state, vec![Effect::Unbuff { target: Body::Lane(0), key, positive: false, negative: true }], &mut lane, 20.0, "test", None);
        assert!(!state.spell_stunned(key, 20.0) && !state.line[0].a11y.stunned(20.0));
        assert!(state.spell_buffs_now(key, 20.0).is_empty());
        assert!(lane.is_empty() && state.spell_errors.is_empty());
    }

    /// FOUNDATION checkpoint 17: `nmF` (`:62035-:62045`, `h02G`) creates an `h0F5` at the attacker,
    /// adds `A0F1` (`Ablo`, `Blo1` 4, `Blo2` 0, `adur` 3, `aran` 9999, `amcs` 0, buff `B02H`) and
    /// orders `bloodlust` on the attacker on `Mto(1,100) <= 10`. The dummy's owner `go` =
    /// `Player(4)` is allied to the user after `koo`, so the `friend` target passes; the buff lands
    /// for 3 s and its +400% holds the summed bonus to the engine's cap of +4 (x5 attack rate).
    #[test]
    fn a_dummy_bloodlust_lands_on_the_attacker_and_speeds_its_attacks() {
        use crate::spell::{body_key, rawcode, Body, BuffKind};
        let mut state = aura_state("h02G");
        lane_at(&mut state, 2176.0);
        state.shared = SharedOi::new(4_321);
        let mut combat = RoundCombat::new(&mut state);
        for _ in 0..600 {
            if state.line.is_empty() {
                lane_at(&mut state, 2176.0);
            }
            combat.tick(&mut state);
            if !state.spell_buffs.is_empty() {
                break;
            }
        }
        let uid = state.army.units[0].uid;
        let (id, buff) = state.spell_buffs[&body_key(Body::Army(uid))].iter().next().map(|(i, b)| (*i, *b)).expect("a buff");
        assert_eq!(rawcode(id), "B02H");
        assert_eq!(buff.kind, BuffKind::Bloodlust { attack_speed: 4.0 });
        let landed = buff.until - 3.0;
        assert_eq!(state.spell_attack_speed(uid, landed), 4.0);
        assert_eq!(state.spell_attack_speed(uid, buff.until), 0.0);
        let unit = &state.army.units[0];
        assert!(!unit.has_ability("A0IW") && !unit.has_ability("A0VI") && !unit.has_ability("A0QF"));
        assert!((attack_interval(unit, 1.0, 0.0, 0.0, 4.0, true) - 0.2).abs() < 1e-12);
        assert!((attack_interval(unit, 1.0, 0.5, 0.0, 4.0, true) - 0.2).abs() < 1e-12, "capped at +4");
        assert!((attack_interval(unit, 1.0, 0.5, 0.0, 0.0, true) - 1.0 / 1.5).abs() < 1e-12);
    }

    /// The same handler runs from `RoundCombat::tick` in the autonomous profile, and never in
    /// `compat` (Golden fixtures keep the fixed proc rows).
    #[test]
    fn the_lane_tick_dispatches_the_handler_only_in_the_autonomous_profile() {
        let mut state = aura_state("h013");
        lane_at(&mut state, 2176.0);
        state.shared = SharedOi::new(99);
        let mut combat = RoundCombat::new(&mut state);
        combat.tick(&mut state);
        assert!(state.army.units[0].ready > 0.0, "the unit attacked");
        assert_eq!(state.spell_dispatches, 1);
        assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);

        let mut compat = aura_state("h013");
        compat.config.profile = "compat".to_owned();
        lane_at(&mut compat, 2176.0);
        compat.shared = SharedOi::new(99);
        let mut combat = RoundCombat::new(&mut compat);
        combat.tick(&mut compat);
        assert_eq!(compat.spell_dispatches, 0);
    }

    /// `ILt` (:85270-:85282) registers the attack event for `Player(5)` too, and `Z7F` (:34048)
    /// creates the stage as `Player(5)`: attacking the stage runs the same handler, and its
    /// spells-type damage arrives as magic, so `A04Q`'s `Def5` scales it (`damage_story_at`).
    #[test]
    fn a_ported_map_handler_hits_the_player_five_stage_through_def5() {
        use crate::misc::AttackKind;
        use crate::spell::Body;
        let map = MapData::global().expect("map");
        let config = EpisodeConfig {
            difficulty: Difficulty::Easy,
            story_track: "cited-route".to_owned(),
            ..EpisodeConfig::default()
        };
        let mut state = EpisodeState::new(config);
        state.reset(500);
        state.config.profile = "autonomous".to_owned();
        state.army.units.clear();
        let unit = state.make_unit("h013");
        state.army.add(unit).expect("army unit");
        assert!(state.story_enabled() && state.story_pending < 0, "stage {} pending {}", state.story_stage, state.story_pending);
        let stage = state.story_stage as usize;
        state.story_hp = 1.0e12;
        state.shared = SharedOi::new(777);
        let mut replay = SharedOi::new(777);
        let raw = crate::story::STAGES[stage].unit;
        let bonus = map.misc.damage_bonus(AttackKind::Spells, map.defense_kind(raw).expect("defence"));
        let mut combat = RoundCombat::new(&mut state);
        let mut fired = 0;
        for _ in 0..100 {
            let before = state.story_hp;
            let mut magic = state.clone();
            magic.damage_story_at(500.0 * bonus, IncomingAttack::Magic, 0.0);
            let mut other = state.clone();
            other.damage_story_at(500.0 * bonus, IncomingAttack::Other, 0.0);
            assert!((magic.story_hp - other.story_hp).abs() > 1e-6, "Def5 must matter here");
            let mut lane = BTreeMap::new();
            assert!(combat.spell_on_attack(&mut state, 0, Body::Stage, &mut lane, 0.0));
            assert!(lane.is_empty());
            if replay.mto(1, 100) <= 20 {
                replay.step();
                assert!((state.story_hp - magic.story_hp).abs() < 1e-3, "{} vs {} (other {})", state.story_hp, magic.story_hp, other.story_hp);
                fired += 1;
            } else {
                assert_eq!(state.story_hp, before);
            }
        }
        assert_eq!(state.shared, replay);
        assert!(state.spell_errors.is_empty(), "{:?}", state.spell_errors);
        assert!(fired > 5, "{fired}");
    }

    /// A0IW (`AIsx`, `Isx1@1` 0.25) is an attack-speed item row: a carrier spends `cd / 1.25`.
    /// FOUNDATION checkpoint 30 moved this claim here from
    /// `scenarios::a0ii::a0vq_adds_its_25000_attack_and_a0iw_adds_25_percent_attack_speed`, whose
    /// whole-round hit count stopped isolating the attack clock once the map's own on-attack handler
    /// for `h05C` runs (`xQo` :76893: `UnitDamagePointLoc` 250000 in 650, plus the delayed `IHo`) and
    /// its damage lands in the same `combat_log`.
    #[test]
    fn an_a0iw_carrier_spends_a_quarter_shorter_cooldown() {
        let mut plain = aura_state("h003");
        lane_at(&mut plain, 2176.0);
        let mut plain_combat = RoundCombat::new(&mut plain);
        plain_combat.tick(&mut plain);
        let base_ready = plain.army.units[0].ready;

        let mut hasted = aura_state("h003");
        hasted.army.units[0].abilities.insert("A0IW".to_owned());
        lane_at(&mut hasted, 2176.0);
        let mut hasted_combat = RoundCombat::new(&mut hasted);
        hasted_combat.tick(&mut hasted);
        let hasted_ready = hasted.army.units[0].ready;

        let cd = hasted.army.units[0].cd;
        assert!(base_ready > 0.0 && hasted_ready > 0.0, "both must attack");
        assert!((base_ready - cd).abs() < 1e-9, "no A0IW: {base_ready} == cd {cd}");
        assert!((hasted_ready - cd / 1.25).abs() < 1e-6, "A0IW: {hasted_ready} == cd/1.25 {}", cd / 1.25);
    }

    /// `AOae` `Oae2` +0.3 (A0KT): a faster attacker spends a smaller cooldown.
    #[test]
    fn one_piece_attack_speed_aura_shortens_the_attack_interval() {
        let mut plain = aura_state("h003");
        lane_at(&mut plain, 2176.0);
        let mut plain_combat = RoundCombat::new(&mut plain);
        plain_combat.tick(&mut plain);
        let base_ready = plain.army.units[0].ready;

        let mut hasted = aura_state("h003");
        lane_at(&mut hasted, 2176.0);
        hasted.apply_one_piece_auras();
        let mut hasted_combat = RoundCombat::new(&mut hasted);
        hasted_combat.tick(&mut hasted);
        let hasted_ready = hasted.army.units[0].ready;

        let cd = hasted.army.units[0].cd;
        assert!(base_ready > 0.0, "the unit attacked and spent its cooldown");
        assert!(
            hasted_ready < base_ready,
            "A0KT +0.3 attacks per second must shrink the cooldown: {hasted_ready} < {base_ready}"
        );
        // h003 carries no A0IW/A0VI/A0QF, so the autonomous interval is `cd / 1.3` with A0KT and
        // `cd / 1.0` without it; both A0KR and A0KS contribute no attack-speed term.
        assert!(
            (base_ready - cd).abs() < 1e-9,
            "no aura: {base_ready} == cd {cd}"
        );
        assert!(
            (hasted_ready - cd / 1.3).abs() < 1e-7,
            "+0.3: {hasted_ready} == cd/1.3"
        );
    }

    /// A0KS (`AOae`, `Oae1` -0.3) is an enemy MOVEMENT slow, not an attack-speed row: the port has
    /// no enemy attack clock, so it must leave the attacker's interval alone. Its consumer is the
    /// lane body's step (`a0ks_slows_lane_bodies_inside_its_radius` below).
    #[test]
    fn one_piece_enemy_slow_aura_does_not_touch_the_attack_interval() {
        let map = map();
        let (extent, radius) = map
            .aura_ext_rows
            .get("A0KS")
            .copied()
            .expect("A0KS is an AOae row in war3map.w3a");
        assert!(
            (extent.movement_speed + 0.3).abs() < 1e-7,
            "Oae1@1 is -0.3 (f32 in w3a): {}",
            extent.movement_speed
        );
        assert_eq!(extent.attack_speed, 0.0, "A0KS Oae2@1 is zero");
        assert_eq!(extent.damage_taken, 0.0, "A0KS is not an ACac row");
        assert_eq!(radius, 1850.0, "aare@1");

        let mut state = aura_state("h003");
        lane_at(&mut state, 2176.0);
        state.apply_one_piece_auras();
        let mut combat = RoundCombat::new(&mut state);
        let cd = state.army.units[0].cd;
        combat.tick(&mut state);
        // A0KT's +0.3 is the only attack-speed term in the One Piece set.
        assert!(
            (state.army.units[0].ready - cd / 1.3).abs() < 1e-7,
            "A0KS must not add an attack-speed term: {}",
            state.army.units[0].ready
        );
    }

    /// One lane body with a live speed, for the `A0KS` movement-slow tests. `lane_at` above pins
    /// speed 0 because the aura tests only need a stationary target.
    fn moving_lane_at(state: &mut EpisodeState, position: f64, speed: i64) {
        state.line.push(LaneRow {
            hp: 1.0e12,
            armor: 0.0,
            speed,
            position,
            boss_raw: None,
            a11s: 21,
            a9a1: 1,
            a04m: 0,
            a11y: Default::default(),
            max_hp: 0.0,
            sid: 0,
        });
    }

    /// `A0KS` (`AOae` `Oae1` -0.3, `aare` 1850): a lane body inside the radius advances at 70% of
    /// its base speed. The probe sits at `pos_at(2176)`, ~0.2 from `LC`, and the radius test is the
    /// attack-speed sum's `dist(pos_at(position), LC) <= radius`.
    #[test]
    fn a0ks_slows_lane_bodies_inside_its_radius() {
        let mut state = aura_state("h003");
        moving_lane_at(&mut state, 2176.0, 100);
        state.apply_one_piece_auras();
        let probe = dist(pos_at(2176.0), LC);
        assert!(probe <= 1850.0, "the probe is inside the radius: {probe}");

        let start = state.line[0].position;
        let dt = state.config.dt;
        let mut combat = RoundCombat::new(&mut state);
        combat.tick(&mut state);
        let moved = state.line[0].position - start;
        let base = 100.0 * dt;
        // `Oae1` is an f32 in `war3map.w3a`, so -0.3 is -0.30000001192092896: the expected step is
        // 70% of base to within that representation, not to within an f64 1e-9.
        assert!(
            (moved - base * 0.7).abs() < 1e-6,
            "A0KS -0.3 moves at 70%: {moved} == {base} * 0.7"
        );
    }

    /// The same body outside the 1850 radius advances at its full base speed.
    #[test]
    fn a0ks_leaves_lane_bodies_outside_its_radius_alone() {
        let mut state = aura_state("h003");
        moving_lane_at(&mut state, 0.0, 100);
        state.apply_one_piece_auras();
        // `pos_at(0)` is DC, 2176.235 from LC: outside the 1850 radius.
        let probe = dist(pos_at(0.0), LC);
        assert!(probe > 1850.0, "the probe is outside the radius: {probe}");

        let start = state.line[0].position;
        let dt = state.config.dt;
        let mut combat = RoundCombat::new(&mut state);
        combat.tick(&mut state);
        let moved = state.line[0].position - start;
        assert!(
            (moved - 100.0 * dt).abs() < 1e-12,
            "outside 1850 nothing applies: {moved} == {} * {dt}",
            100
        );
    }

    /// The multiplier bottoms out at the 10% safety floor, so a stacked slow can never stop or
    /// reverse a body (the map clamps movement speed engine-side; this is not that constant).
    #[test]
    fn the_a0ks_multiplier_cannot_stop_a_lane_body() {
        let mut state = aura_state("h003");
        moving_lane_at(&mut state, 2176.0, 100);
        state.apply_one_piece_auras();
        // Far past -1.0: the real table is single-field -0.3, so this only exercises the floor.
        state.item_aura_extents.push((
            "STACK".to_owned(),
            DataAuraExtent {
                movement_speed: -5.0,
                ..DataAuraExtent::default()
            },
            1850.0,
        ));

        let start = state.line[0].position;
        let dt = state.config.dt;
        let mut combat = RoundCombat::new(&mut state);
        combat.tick(&mut state);
        let moved = state.line[0].position - start;
        let base = 100.0 * dt;
        assert!(moved > 0.0, "a slowed body still advances: {moved}");
        assert!(
            (moved - base * 0.1).abs() < 1e-9,
            "the floor is 10% of base: {moved} == {base} * 0.1"
        );
    }

    /// `h0C8` carries its own `A0II` extent row (`Oae1` -0.1 at 850). It is a unit-carried aura,
    /// keyed by ability id with no carrier position, so it must never slow a lane body: only the
    /// One Piece item grants (`item_aura_extents`) are charged to the line.
    #[test]
    fn a_unit_carried_extent_never_slows_the_lane() {
        let map = map();
        let h0c8 = map
            .aura_extents
            .get("h0C8")
            .and_then(|rows| rows.first())
            .cloned()
            .expect("h0C8 carries an A0II extent row");
        assert_eq!(h0c8.0, "A0II");
        assert!((h0c8.1.movement_speed + 0.1).abs() < 1e-7, "Oae1@1 is -0.1");
        assert_eq!(h0c8.2, 850.0, "aare@1");

        // The row exists in the attack-side table once an h0C8 carrier joins the army, and the
        // lane body sits inside its radius, yet the body still advances at full speed.
        let mut state = aura_state("h0C8");
        moving_lane_at(&mut state, 2176.0, 100);
        assert!(dist(pos_at(2176.0), LC) <= h0c8.2, "probe inside 850");

        let start = state.line[0].position;
        let dt = state.config.dt;
        let mut combat = RoundCombat::new(&mut state);
        combat.tick(&mut state);
        // The tick may consume the body or advance it; if it survived, the step is full speed.
        if let Some(step) = state.line.first().map(|row| row.position - start) {
            assert!(
                (step - 100.0 * dt).abs() < 1e-12,
                "a unit-carried A0II must not slow the lane: {step} == {} * {dt}",
                100
            );
        }
    }

    /// Compat keeps `row.position += row.speed as f64 * dt` exactly, so the goldens stay identical
    /// even with the One Piece grants present.
    #[test]
    fn compat_advances_lane_bodies_unslowed_under_a0ks() {
        let mut state = map_rule_state(Difficulty::Easy);
        assert_eq!(state.config.profile, "compat");
        state.army.units.clear();
        state.apply_one_piece_auras();
        assert_eq!(state.item_aura_extents.len(), 3, "the grants are present");
        moving_lane_at(&mut state, 2176.0, 100);

        let start = state.line[0].position;
        let dt = state.config.dt;
        let mut combat = RoundCombat::new(&mut state);
        combat.tick(&mut state);
        let moved = state.line[0].position - start;
        assert!(
            (moved - 100.0 * dt).abs() < 1e-12,
            "compat is speed * dt: {moved} == {} * {dt}",
            100
        );
    }

    /// `ACac` `Cac1` +0.3 (A0KR): the same attacker, same unit, same tick deals 30% more to a lane
    /// body inside the radius.
    #[test]
    fn one_piece_damage_aura_raises_the_damage_taken() {
        let mut plain = aura_state("h003");
        lane_at(&mut plain, 2176.0);
        let hp_plain = plain.line[0].hp;
        let mut plain_combat = RoundCombat::new(&mut plain);
        plain_combat.tick(&mut plain);
        let plain_damage = hp_plain - plain.line[0].hp;

        let mut buffed = aura_state("h003");
        lane_at(&mut buffed, 2176.0);
        buffed.apply_one_piece_auras();
        let hp_buffed = buffed.line[0].hp;
        let mut buffed_combat = RoundCombat::new(&mut buffed);
        buffed_combat.tick(&mut buffed);
        let buffed_damage = hp_buffed - buffed.line[0].hp;

        assert!(plain_damage > 0.0, "the unit hit the lane body");
        assert!(
            buffed_damage > plain_damage,
            "A0KR +0.3 must raise damage: {buffed_damage} > {plain_damage}"
        );
        assert!(
            (buffed_damage - plain_damage * 1.3).abs() < 1e-3,
            "the bonus is exactly Cac1: {buffed_damage} == {plain_damage} * 1.3"
        );
    }

    /// The radius gate is inclusive, measured exactly as the oracle measures it (`ds[i] <=
    /// au.radius`, the target's distance from the LC waypoint). All four One Piece radii
    /// (1850/1850/99999/99999) cover the attacker's whole 420 range, so no One Piece row can be
    /// out of range; the gate is proved with a real sub-range row from the same table instead,
    /// `A0WQ` (`ACac`, `Cac1@1` = 0.05, `aare@1` = 50).
    #[test]
    fn auras_outside_their_radius_leave_the_target_untouched() {
        let map = map();
        let (a0wq, a0wq_radius) = map.aura_ext_rows.get("A0WQ").copied().expect("A0WQ row");
        assert!((a0wq.damage_taken - 0.05).abs() < 1e-7, "Cac1@1");
        assert_eq!(a0wq_radius, 50.0, "aare@1");
        // `pos_at` walks DC->LC first: DC is 2176.235 from LC, so position 2176 is ~0.2 away and
        // 2076 is ~100.2 away, still inside the 420 attack range but outside 50.
        let probe = dist(pos_at(2076.0), LC);
        assert!(
            (100.0..420.0).contains(&probe),
            "the probe is in range but past radius 50: {probe}"
        );

        let mut inside = aura_state("h003");
        lane_at(&mut inside, 2176.0);
        inside
            .item_aura_extents
            .push(("A0WQ".to_owned(), a0wq, a0wq_radius));
        let hp_inside = inside.line[0].hp;
        let mut inside_combat = RoundCombat::new(&mut inside);
        inside_combat.tick(&mut inside);
        let inside_damage = hp_inside - inside.line[0].hp;

        let mut outside = aura_state("h003");
        lane_at(&mut outside, 2076.0);
        outside
            .item_aura_extents
            .push(("A0WQ".to_owned(), a0wq, a0wq_radius));
        let hp_outside = outside.line[0].hp;
        let mut outside_combat = RoundCombat::new(&mut outside);
        outside_combat.tick(&mut outside);
        let outside_damage = hp_outside - outside.line[0].hp;

        let mut plain = aura_state("h003");
        lane_at(&mut plain, 2076.0);
        let hp_plain = plain.line[0].hp;
        let mut plain_combat = RoundCombat::new(&mut plain);
        plain_combat.tick(&mut plain);
        let plain_damage = hp_plain - plain.line[0].hp;

        assert!(plain_damage > 0.0, "the unit reaches a body 100 away");
        assert!(
            (inside_damage - plain_damage * 1.05).abs() < 1e-3,
            "inside radius 50 the 5% applies: {inside_damage} == {plain_damage} * 1.05"
        );
        assert!(
            (outside_damage - plain_damage).abs() < 1e-9,
            "outside radius 50 nothing applies: {outside_damage} == {plain_damage}"
        );
    }

    /// The compat profile never fills either aura list and `attack_interval` short-circuits before
    /// the autonomous terms, so a compat round must produce the exact pre-change cooldown.
    #[test]
    fn compat_round_ignores_the_one_piece_auras() {
        let mut state = EpisodeState::new(EpisodeConfig::golden(500));
        assert_eq!(state.config.profile, "compat");
        state.army.units.clear();
        let mut unit = state.make_unit("h003");
        unit.ready = 0.0;
        state.army.add(unit).expect("army unit");
        lane_at(&mut state, 2176.0);
        // Grant the auras anyway: the compat path must not read them.
        state.apply_one_piece_auras();
        assert_eq!(state.item_aura_extents.len(), 3, "the grants are present");
        let cd = state.army.units[0].cd;
        let hp_before = state.line[0].hp;
        let mut combat = RoundCombat::new(&mut state);
        combat.tick(&mut state);
        assert!(
            (state.army.units[0].ready - cd).abs() < 1e-9,
            "compat is cd/(1+0)"
        );
        assert!(state.line[0].hp < hp_before, "compat still attacks");
    }
}
