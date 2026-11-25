//! The static rule tables parsed out of `war3map.w3a`: ability values, the damage rows,
//! auras, and the proc table.

use super::*;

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
    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(value) => Some(f64::from(*value)),
            Self::Real(value) => Some(f64::from(*value)),
            Self::Str(value) => value.parse::<f64>().ok(),
        }
    }

    pub(crate) fn as_str(&self) -> String {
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
    /// WC3 `abuf` buff rawcode id (default `BHad` when omitted).
    #[serde(skip, default)]
    pub buff: i32,
    /// Per-level aura radius with WC3 `AHad` base default `900.0` when `aare` is omitted.
    #[serde(skip, default)]
    pub effective_radius_levels: Vec<f64>,
    /// `atar` contains `sapper` (targets enraged/sapper units only).
    #[serde(skip, default)]
    pub requires_sapper: bool,
    /// `atar` contains `nonsapper`.
    #[serde(skip, default)]
    pub excludes_sapper: bool,
    /// `atar` contains `nonancient`.
    #[serde(skip, default)]
    pub excludes_ancient: bool,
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
    /// `Cac1` when `Ear4 == 0`: percentage attack-damage delta (A0KR is +0.3).
    pub damage_taken: f64,
    /// `Cac1` when `Ear4 != 0`: flat attack-damage bonus added to `base` before multipliers
    /// (e.g., `A0AY` +20,000, `A0NL` +10,000..+15,000, `A0O6` +5,000).
    #[serde(default)]
    pub flat_damage: f64,
    /// `atar` contains `enemies`: never enters friendly attack-speed / damage sums.
    #[serde(default)]
    pub targets_enemies: bool,
    /// `atar` contains `self` without `friend`/`player`/`allies`/`enemies`: applies only to carrier.
    #[serde(default)]
    pub self_only: bool,
    /// `atar` contains `notself`: applies to allies other than the carrier.
    #[serde(default)]
    pub not_self: bool,
    /// WC3 `abuf` buff rawcode id (`BOae` for `AOae`, `BCac` for `ACac` by default).
    #[serde(skip, default)]
    pub buff: i32,
    /// `atar` contains `sapper`.
    #[serde(skip, default)]
    pub requires_sapper: bool,
    /// `atar` contains `nonsapper`.
    #[serde(skip, default)]
    pub excludes_sapper: bool,
    /// `atar` contains `nonancient`.
    #[serde(skip, default)]
    pub excludes_ancient: bool,
}

/// Friendly `AHab` (Brilliance Aura, mana/s) or `AUau` (Unholy Aura, flat HP/s when `Uau3 == 0`)
/// regeneration aura carried by an army unit or player item.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct DataRegenAura {
    /// `Hab1`: flat mana per second (`AHab`).
    pub mana_regen: f64,
    /// `Uau2` (with `Uau3 == 0`): flat HP per second (`AUau`).
    pub life_regen: f64,
    /// `aare`: aura radius (defaults to WC3 base 900.0 when omitted).
    pub radius: f64,
    /// `atar` names `self` only (without `friend`/`player`/`allies`).
    pub self_only: bool,
    /// `atar` names `notself` (e.g., `A0E3`).
    pub not_self: bool,
}

/// One **engine damage ability** an army body carries in its own `w3u` `uabi` list: the row, the
/// number the engine itself deals each second, and the damage type the engine gives it (FOUNDATION
/// checkpoint 51).
///
/// These are the abilities no handler owns - the engine fires them off the carrier's own swing - so
/// the spell layer never sees them and the episode has to price them, the way it already prices
/// `ua1t`/`DATA_SKILLS`. The three questions per base are the three every ability damage site answers:
///
/// * **what fires it** - no order: each base below has `Cast1` 0, `Cool1` 0 and `Cost1` 0 in the
///   `AbilityData.slk` row (`engine-external:ability-data-rows`), the shape of an on-attack passive,
///   and the map's own tooltips read "기본 공격시" / "공격시";
/// * **which field is the number, and over what clock** - Blizzard's `common.j` `ABILITY_RLF_*` names
///   (`ABILITY_RLF_DAMAGE_PER_SECOND_SPO1` :8661 spells `Spo1` out; `liq1` is the liquid fire's
///   number, `liq2`/`liq3` its two slows, `ABILITY_RLF_MOVEMENT_SPEED_REDUCTION_LIQ2` :9211) - and
///   both bases are **per-second** channels: the map's `A0EG` tooltip says "공격시 매초마다 150
///   마법데미지, 지속시간 3초" for `liq1` 150, and its `A0FF` tooltip "4초간 초당 2500 마법데미지"
///   for `Spo1` 2,500 with `adur` 4;
/// * **what damage type it carries** - Hive thread 316271's tested per-base table
///   (`engine-external:ability-damage-type`): `Liquid Fire` is *Fire*, `Slow Poison` its own
///   *Slow Poison* row, both "bypasses Armor". So the port lands them as ability damage: the attack
///   type `ATTACK_TYPE_NORMAL` ([`crate::spell::ATTACK_TYPE_SPELLS`], "Spell-damage is
///   `ATTACK_TYPE_NORMAL`", common.j :27294) with the base's own damage type, which
///   [`crate::episode::spell_damage`] prices with the attack-vs-defence table and no armour, and
///   which [`crate::episode::spell_incoming`] reads as the magic/spells column - `Def5` at the stage.
///
/// What is deliberately **not** in this table: every base whose damage needs an order the episode
/// never issues (`AEfk`, `AHtb`, `AHtc`, `AOws`, `AOeq`, `ANcs`, `Afod`, `ACbz`, `ACfb`), the bases
/// whose payload the port already charges on the swing (`AHbh`'s bash, `Aroc`'s multi-target), and the
/// ones whose damage needs a geometry or a channel the episode does not hold (`Apxf`'s volley from
/// the carrier's own point, `Atdg`'s periodic area, `AIfb`'s splash).
/// `rust/notes/GATE_RESEARCH_20261117.md` §15 carries that census row by row.
#[derive(Debug, Clone, PartialEq)]
pub struct ArmyAbilityHit {
    /// The `war3map.w3a` row the body's `uabi` names, e.g. `A0EG`.
    pub ability: String,
    /// The base the row sits on (`war3map.w3a` original rawcode), e.g. `Aliq`.
    pub base: &'static str,
    /// One tick's damage: the row's own number at level 1.
    pub amount: f64,
    /// `DAMAGE_TYPE_*` the engine gives this base ([`crate::spell::DAMAGE_TYPE_FIRE`],
    /// [`crate::spell::DAMAGE_TYPE_SLOW_POISON`]).
    pub damage: i32,
    /// Seconds between ticks (both bases are 1 s channels).
    pub interval: f64,
    /// How long the channel runs: the row's `adur@1`, else the base row's `Dur1` (Aliq 3, Aspo 5).
    pub duration: f64,
    /// The row's `atar@1` words: what the engine lets the hit land on.
    pub targets: Vec<String>,
}

impl ArmyAbilityHit {
    /// `true` when the port can price this shape: a positive number, an armour-bypassing damage type,
    /// and a positive interval and duration. A row that fails this is not carried at all
    /// ([`crate::episode::build_army_abilities`] drops it), so nothing here guesses.
    pub fn is_priced(&self) -> bool {
        self.amount > 0.0
            && self.damage != crate::episode::SPELL_DAMAGE_TYPE_NORMAL
            && self.interval > 0.0
            && self.duration > 0.0
    }
}

/// One base the episode prices on an army body's own ability list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmyAbilityRow {
    /// `war3map.w3a` base rawcode.
    pub base: &'static str,
    /// The field carrying the per-second damage at level 1.
    pub amount_field: &'static str,
    /// `DAMAGE_TYPE_*` the engine gives the base (Hive 316271).
    pub damage: i32,
    /// Seconds between ticks.
    pub interval: f64,
    /// The base row's own `Dur1`, for a map row that leaves `adur` to its base: CASC 3.0.1.24371
    /// `Units/AbilityData.slk` (the registered mirror `engine-external:ability-data-rows`) `Aliq`
    /// `Dur1` 3 and `Aspo` `Dur1` 5. The map's rows that write no `adur` agree with those numbers:
    /// `A0EG`'s tooltip reads "지속시간 3초" for its `liq1` 150, and `A15I`'s reads "5초 동안" for
    /// its `Spo1` 850,000. A `war3map.w3a` entry stores only its modifications, so a row that leaves
    /// the duration alone inherits the base's - the same base-then-row reading [`crate::episode::spell_bashes`]
    /// and [`crate::episode::spell_orbs`] already take.
    pub base_duration: f64,
}

/// The two bases the army's own `uabi` list carries that fire **without an order** and whose damage is
/// a number the map writes.
///
/// * `Aliq` (Liquid Fire): `liq1` a second for `adur`/the base's 3 s. Hive 316271's row "Liquid Fire
///   ... Fire ... Same as Magic" fixes the damage type.
/// * `Aspo` (Slow Poison): `Spo1` a second for `adur`/the base's 5 s, `Spo2`/`Spo3` its two slows
///   (`ABILITY_RLF_MOVEMENT_SPEED_FACTOR_SPO2` :8666, `..._ATTACK_SPEED_FACTOR_SPO3` :8671). Hive
///   316271 has a `Slow Poison` damage-type row of its own, "Same as Enhanced" - armour-bypassing,
///   which is `DAMAGE_TYPE_SLOW_POISON` ([`crate::spell::DAMAGE_TYPE_SLOW_POISON`], common.j :2353).
///
/// Both land on the body the carrier struck, so neither needs a distance the lane or story model does
/// not hold.
pub const ARMY_ABILITY_ROWS: &[ArmyAbilityRow] = &[
    ArmyAbilityRow { base: "Aliq", amount_field: "liq1", damage: crate::spell::DAMAGE_TYPE_FIRE, interval: 1.0, base_duration: 3.0 },
    ArmyAbilityRow { base: "Aspo", amount_field: "Spo1", damage: crate::spell::DAMAGE_TYPE_SLOW_POISON, interval: 1.0, base_duration: 5.0 },
];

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
    /// `ATTACK_TYPE_*` the row's own call site pays the primary hit with, as the constant its
    /// script line names ([`SKILL_ATTACK_CITES`]). `None` is the pre-checkpoint-59 reading (no
    /// attack-type factor). The constant is a *JASS* attack type, so `ATTACK_TYPE_NORMAL` is the
    /// object editor's `spells` column (`ATTACK_TYPE_MELEE` is the object editor's `normal`) -
    /// `AttackKind::from_jass` and the `engine-external:ability-damage-type` entry.
    pub attack: Option<&'static str>,
    /// Same, for the AoE action damage [`Self::secondary`] pays (`hft`'s callback).
    pub secondary_attack: Option<&'static str>,
    /// Same, for the unscaled point hit [`Self::flat`] adds (`h05C`'s 250,000) and for `h0CK`'s
    /// `Vqt` boss extra, which is priced through [`Self::boss_pct`].
    pub flat_attack: Option<&'static str>,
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
pub(crate) const SKILL_ROWS: &[(&str, ProcRow)] = &[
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_CHAOS"),
            secondary_attack: Some("ATTACK_TYPE_CHAOS"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_CHAOS"),
            secondary_attack: Some("ATTACK_TYPE_CHAOS"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_CHAOS"),
            secondary_attack: Some("ATTACK_TYPE_CHAOS"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_SIEGE"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_CHAOS"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_SIEGE"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_CHAOS"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_CHAOS"),
            secondary_attack: Some("ATTACK_TYPE_CHAOS"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_CHAOS"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_CHAOS"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: Some("ATTACK_TYPE_NORMAL"),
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_CHAOS"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_CHAOS"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: None,
            flat_attack: None,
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
            attack: Some("ATTACK_TYPE_NORMAL"),
            secondary_attack: Some("ATTACK_TYPE_NORMAL"),
            flat_attack: Some("ATTACK_TYPE_CHAOS"),
        },
    ),
];

/// The script line that pays each [`SKILL_ROWS`] row's number, and the `ATTACK_TYPE_*` it pays it
/// with.
///
/// Checkpoint 59 read every one of the 72 rows' own call sites out of `war3map-recovered.j` rather
/// than carrying the "no `ATTACK_TYPE_*`" sentence forward. The extractor that built the table
/// recorded the damage argument but never the attack-type argument, so the two were never read
/// together: a row whose amount is an *expression* (`175000.+GetUnitState(...)*(.01*.4)`) still
/// names its attack type as a literal beside it, and where several sites pay the same amount they
/// agree on the type. The four rows whose number is the map author's tooltip rather than a script
/// literal (`H090`, `H096`, `H09H`, `H0B4`) and the four that are (or sit beside) the trait table's
/// tooltip rows (`h04A`, `h04G`, `h04Q`, `h0CJ`) are cited at the site that pays the same effect -
/// the row's own amount, radius and chance are what tie them. `h01Y`'s primary is the stored roll
/// `I2R(LoadInteger(RR,0,as*$1f4+2))` at `qZo` :66042, which is why no literal of its amount
/// exists anywhere in the file.
///
/// `kind` is `primary` for the row's own hit, `secondary` for the AoE action damage the `hft`
/// callback pays, `flat` for `h05C`'s unscaled 250,000 point hit and `boss` for `h0CK`'s
/// `Vqt` boss extra. The pin is `episode::tests::the_skill_rows_attack_types_are_their_call_sites`:
/// it reads the file and asserts that every cited line carries the constant the row records.
#[cfg(test)]
pub(crate) const SKILL_ATTACK_CITES: &[(&str, u32, &str, &str)] = &[
    ("H090", 62068, "ATTACK_TYPE_NORMAL", "primary"),
    ("H096", 38903, "ATTACK_TYPE_NORMAL", "primary"),
    ("H097", 13847, "ATTACK_TYPE_NORMAL", "primary"),
    ("H09D", 37142, "ATTACK_TYPE_CHAOS", "primary"),
    ("H09H", 74459, "ATTACK_TYPE_NORMAL", "primary"),
    ("H0B1", 13847, "ATTACK_TYPE_NORMAL", "primary"),
    ("H0B4", 20855, "ATTACK_TYPE_NORMAL", "primary"),
    ("H0BL", 51435, "ATTACK_TYPE_CHAOS", "primary"),
    ("H0BO", 51435, "ATTACK_TYPE_CHAOS", "primary"),
    ("h00P", 22952, "ATTACK_TYPE_NORMAL", "primary"),
    ("h00W", 13807, "ATTACK_TYPE_NORMAL", "primary"),
    ("h012", 25018, "ATTACK_TYPE_NORMAL", "primary"),
    ("h013", 27164, "ATTACK_TYPE_NORMAL", "primary"),
    ("h01L", 12223, "ATTACK_TYPE_NORMAL", "primary"),
    ("h01M", 58570, "ATTACK_TYPE_NORMAL", "primary"),
    ("h01P", 72139, "ATTACK_TYPE_NORMAL", "primary"),
    ("h01Q", 24840, "ATTACK_TYPE_NORMAL", "primary"),
    ("h01S", 50902, "ATTACK_TYPE_NORMAL", "primary"),
    ("h01T", 6377, "ATTACK_TYPE_NORMAL", "primary"),
    ("h01V", 37902, "ATTACK_TYPE_NORMAL", "primary"),
    ("h01W", 6879, "ATTACK_TYPE_NORMAL", "primary"),
    ("h01Y", 66042, "ATTACK_TYPE_NORMAL", "primary"),
    ("h021", 33920, "ATTACK_TYPE_NORMAL", "primary"),
    ("h026", 32958, "ATTACK_TYPE_NORMAL", "primary"),
    ("h028", 58464, "ATTACK_TYPE_CHAOS", "primary"),
    ("h02A", 32108, "ATTACK_TYPE_NORMAL", "primary"),
    ("h02B", 18336, "ATTACK_TYPE_NORMAL", "primary"),
    ("h02C", 12131, "ATTACK_TYPE_NORMAL", "primary"),
    ("h02E", 50885, "ATTACK_TYPE_NORMAL", "primary"),
    ("h02H", 25902, "ATTACK_TYPE_NORMAL", "primary"),
    ("h02I", 24899, "ATTACK_TYPE_NORMAL", "primary"),
    ("h02J", 68429, "ATTACK_TYPE_NORMAL", "primary"),
    ("h02K", 78408, "ATTACK_TYPE_SIEGE", "primary"),
    ("h02L", 64591, "ATTACK_TYPE_NORMAL", "primary"),
    ("h02M", 21409, "ATTACK_TYPE_NORMAL", "primary"),
    ("h02R", 24153, "ATTACK_TYPE_NORMAL", "primary"),
    ("h02W", 70651, "ATTACK_TYPE_NORMAL", "primary"),
    ("h02Z", 58654, "ATTACK_TYPE_NORMAL", "primary"),
    ("h030", 26464, "ATTACK_TYPE_NORMAL", "primary"),
    ("h031", 56733, "ATTACK_TYPE_CHAOS", "primary"),
    ("h035", 64995, "ATTACK_TYPE_NORMAL", "primary"),
    ("h03I", 38241, "ATTACK_TYPE_NORMAL", "primary"),
    ("h03K", 23295, "ATTACK_TYPE_NORMAL", "primary"),
    ("h03M", 16661, "ATTACK_TYPE_CHAOS", "primary"),
    ("h03O", 75111, "ATTACK_TYPE_NORMAL", "primary"),
    ("h03R", 22490, "ATTACK_TYPE_NORMAL", "primary"),
    ("h03U", 61056, "ATTACK_TYPE_NORMAL", "primary"),
    ("h03Y", 52177, "ATTACK_TYPE_NORMAL", "primary"),
    ("h041", 35807, "ATTACK_TYPE_NORMAL", "primary"),
    ("h04A", 18173, "ATTACK_TYPE_CHAOS", "primary"),
    ("h04D", 78278, "ATTACK_TYPE_NORMAL", "primary"),
    ("h04G", 52033, "ATTACK_TYPE_NORMAL", "primary"),
    ("h04H", 77347, "ATTACK_TYPE_NORMAL", "primary"),
    ("h04Q", 56604, "ATTACK_TYPE_NORMAL", "primary"),
    ("h055", 28537, "ATTACK_TYPE_NORMAL", "primary"),
    ("h05C", 76936, "ATTACK_TYPE_CHAOS", "primary"),
    ("h05V", 8259, "ATTACK_TYPE_NORMAL", "primary"),
    ("h05W", 18612, "ATTACK_TYPE_CHAOS", "primary"),
    ("h06T", 27732, "ATTACK_TYPE_NORMAL", "primary"),
    ("h06X", 55425, "ATTACK_TYPE_CHAOS", "primary"),
    ("h072", 20729, "ATTACK_TYPE_NORMAL", "primary"),
    ("h076", 52177, "ATTACK_TYPE_NORMAL", "primary"),
    ("h087", 10256, "ATTACK_TYPE_NORMAL", "primary"),
    ("h09K", 71844, "ATTACK_TYPE_NORMAL", "primary"),
    ("h09L", 37272, "ATTACK_TYPE_NORMAL", "primary"),
    ("h0A6", 32370, "ATTACK_TYPE_NORMAL", "primary"),
    ("h0A7", 28537, "ATTACK_TYPE_NORMAL", "primary"),
    ("h0B7", 10256, "ATTACK_TYPE_NORMAL", "primary"),
    ("h0BF", 27879, "ATTACK_TYPE_NORMAL", "primary"),
    ("h0BJ", 31926, "ATTACK_TYPE_NORMAL", "primary"),
    ("h0CJ", 77855, "ATTACK_TYPE_NORMAL", "primary"),
    ("h0CK", 31648, "ATTACK_TYPE_NORMAL", "primary"),
    ("H09D", 37142, "ATTACK_TYPE_CHAOS", "secondary"),
    ("H0BL", 51435, "ATTACK_TYPE_CHAOS", "secondary"),
    ("H0BO", 51435, "ATTACK_TYPE_CHAOS", "secondary"),
    ("h00W", 13807, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h012", 25018, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h01L", 12223, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h01Q", 61235, "ATTACK_TYPE_SIEGE", "secondary"),
    ("h01Y", 63454, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h02L", 64591, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h02M", 64226, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h02R", 24154, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h02Z", 58654, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h031", 8520, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h03M", 16654, "ATTACK_TYPE_CHAOS", "secondary"),
    ("h03R", 61679, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h03U", 61056, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h055", 28531, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h05C", 76935, "ATTACK_TYPE_NORMAL", "flat"),
    ("h05V", 8259, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h072", 20729, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h087", 10248, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h09L", 37271, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h0A7", 28531, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h0B7", 10248, "ATTACK_TYPE_NORMAL", "secondary"),
    ("h0CK", 31656, "ATTACK_TYPE_CHAOS", "boss"),
];

