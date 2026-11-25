//! Configuration and the plain types the round reports with: [`EpisodeConfig`], the status,
//! the a11y caster and marks, lane and mission rows, the KC state, the hidden targets, the
//! item pools, and the army order.

use super::*;

/// FOUNDATION checkpoint 53: the identity a **script dummy** is presented as when its own swing
/// dispatches the map's on-attack handler for its type.
///
/// The VM's script units are an append-only list, so a unit's index is a stable identity for as long
/// as the interpreter holds it; the high bit keeps the id out of the range the episode's own army
/// uids live in (`Attacker::uid` starts at 1 and grows with the army). Nothing else is derived from
/// the number: it is a store key (`spell_mana`, `spell_life`, `spell_ability_levels` through
/// [`crate::spell::body_key`]) and no army body of the episode can answer to it.
pub fn script_body(unit: u64) -> u32 {
    0xC000_0000 | (unit as u32 & 0x3FFF_FFFF)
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
    /// Cumulative clear count `eE[0]` (`war3map-recovered.j:66088-66190`, `:20355`, `:58623`,
    /// `:74777`), feeding `qfo`'s Round-10 (`r5t`) and Round-31 (`u5t`) clear-milestone grants as
    /// well as Lucci TR (`H08W`/`H0CL`) `CP.0` (`A0R4`) scaling and clear-count titles. Defaults
    /// to `0` so goldens, scenarios, and Easy/Normal checkpoints remain bit-for-bit unchanged.
    #[serde(default)]
    pub clear_count: i64,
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
            clear_count: 0,
        }
    }
}

impl EpisodeConfig {
    /// `ordr/env.py:94-103`: the autonomous profile's contract is enforced, not assumed.
    ///
    /// The oracle raises on each of these; a config that violates the contract would silently run
    /// map-side automation the policy is supposed to perform itself.
    ///
    /// The `mode` word is a map rule too. It names the start-of-game mode toggle the map offers
    /// ([`crate::audit::Mode`]), and the 이세계 toggle is not on the picker below 지옥 (HELL)
    /// (`audit::ISEKAI_FROM`, `:17827-:17830`, `:25764-:25782`): `easy`/`normal`/`hard` with
    /// `mode = "isekai"` is a game the map cannot start, so it is refused here rather than
    /// simulated.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.profile != "compat" && self.profile != "autonomous" {
            return Err(ConfigError::UnknownProfile(self.profile.clone()));
        }
        let mode = crate::audit::Mode::from_token(&self.mode)
            .ok_or_else(|| ConfigError::UnknownMode(self.mode.clone()))?;
        mode.require_selectable(self.difficulty)
            .map_err(|_| ConfigError::ModeNotSelectable {
                difficulty: self.difficulty,
                mode: self.mode.clone(),
                lowest: crate::audit::ISEKAI_FROM,
            })?;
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
            clear_count: 0,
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
    #[error("mode must be one of {{off, isekai}}, got {0:?}")]
    UnknownMode(String),
    #[error(
        "mode={mode:?} is not selectable at {difficulty:?}: the map opens the 이세계 toggle only \
         from {lowest:?}"
    )]
    ModeNotSelectable {
        difficulty: Difficulty,
        mode: String,
        lowest: Difficulty,
    },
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

/// FOUNDATION checkpoint 44: one live attack channel of a script dummy - an armed body the map
/// created, ordered to attack a world body, with the weapon row it swings
/// ([`crate::spell::Effect::ScriptAttack`]).
///
/// The channel is the engine's attack loop for a unit the script owns: the first swing is charged at
/// `next`, one every `interval` after that, and the channel ends when the dummy's timed life runs
/// out (`until`) or its target is gone. The target is kept by the lane row's spawn id (`sid`, the
/// key the episode already uses to address a row across deaths) or by the stage body's own kind, so
/// a row that dies and shifts the vector cannot be hit by a channel aimed at another.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptAttacker {
    /// The dummy's VM identity (its index in the interpreter's unit list), for the record.
    pub unit: u64,
    /// The dummy's type: the attack type (`ua1t` through the `w3u` parent) is resolved from it at
    /// every swing, the way a lane body's attack resolves its own.
    pub type_id: i32,
    /// Where the dummy stands. It does not move (the port has no walk for a script body), so the
    /// swing's range test is measured from here.
    pub x: f64,
    pub y: f64,
    /// The body it was ordered to attack.
    pub target: crate::spell::Body,
    /// The target lane row's spawn id, when the target is a lane row.
    pub target_sid: u64,
    /// Game time of the next swing.
    pub next: f64,
    /// Game time the dummy's timed life runs out.
    pub until: f64,
    /// The weapon's own interval (`ua1c`). The step between swings is this divided by
    /// `1 + self_attack_speed + the friendly attack-speed auras covering the dummy` at every re-arm
    /// (FOUNDATION checkpoint 58).
    pub interval: f64,
    /// The attack-speed fraction the dummy's own rows give its swing.
    pub self_attack_speed: f64,
    /// `ua1r`: a swing only lands while the target is this close to the dummy.
    pub range: f64,
    /// One swing before the dice: `ua1b`, `ua1d`, `ua1s`.
    pub dmg: i64,
    pub dice: i64,
    pub sides: i64,
    /// FOUNDATION checkpoint 47: the `AHbh` rows the dummy carries. Every swing rolls each of them
    /// (`Hbh1` percent) and a proc adds `Hbh3` bonus damage, scales the swing by `1 + Hbh2` and
    /// lands a `BuffKind::Stun` for `adur`/`ahdu` on the row it hit (`engine-external:bash`).
    /// FOUNDATION checkpoint 52: one entry per row the carrier holds ([`Caps::multi_bash`]).
    pub bashes: Vec<crate::spell::BashSpec>,
    /// FOUNDATION checkpoint 50: the `AIcb` orb row the carrier holds, if any - its bonus damage and
    /// the armour penalty a swing leaves on the row it hits (`engine-external:orb-corruption`).
    pub orb: Option<crate::spell::OrbSpec>,
    /// FOUNDATION checkpoint 50: whether the channel came from an order the script gave rather than
    /// from the engine's own acquisition. An orb effect lands only on an ordered swing (Hive 340840).
    pub ordered: bool,
}

/// FOUNDATION checkpoint 47: one live **self-fired volley** of an `Apxf` row a script dummy
/// carries ([`crate::spell::Effect::PhoenixFire`]).
///
/// The engine's ability needs no order: every `acdn` it fires at every body inside `aare` that its
/// `atar` allows (Warsmash `CAbilityPhoenixFire.onTick`). The port keeps the carrier's point, the
/// cadence and the timed life that bounds it, and lands one hit per volley on each body of the
/// episode's world inside the radius.
#[derive(Debug, Clone, PartialEq)]
pub struct PhoenixFire {
    /// The carrier's VM identity (for the record; nothing reads it back).
    pub unit: u64,
    /// The carrier's type: each hit takes its own attack type through the `w3u` parent chain.
    pub type_id: i32,
    pub x: f64,
    pub y: f64,
    /// `aare`.
    pub radius: f64,
    /// Game time of the next volley (the write's time plus one `acdn`).
    pub next: f64,
    /// Game time the carrier's timed life ends.
    pub until: f64,
    /// `acdn`.
    pub interval: f64,
    /// `pxf1`.
    pub amount: f32,
}

/// FOUNDATION checkpoint 45: one live **damage-over-time** channel of an ability cast - `ANab`'s
/// `Nab5` landed every `Nab6` seconds on the body the acid cast was aimed at
/// ([`crate::spell::Effect::Dot`]).
///
/// The engine's own DoT is a per-unit effect (not a script timer): the ability applies one hit per
/// interval while its duration holds. The port keeps the channel on the combat clock
/// ([`crate::episode::RoundCombat::run_spell_dots`]), addressed by the body's world key so a lane
/// row that dies and shifts the vector cannot receive another row's ticks.
#[derive(Debug, Clone, PartialEq)]
pub struct SpellDot {
    /// The body it was aimed at (`Body::Lane(i)`, `Body::Stage`, `Body::Army(u)`).
    pub target: crate::spell::Body,
    /// The body's world key ([`crate::spell::body_key`] / [`crate::spell::lane_key`]).
    pub key: u64,
    /// Game time of the next tick.
    pub next: f64,
    /// Game time the last tick may land (the cast's `adur`/`ahdu`).
    pub until: f64,
    /// Seconds between ticks (`Nab6`).
    pub interval: f64,
    /// `Nab5`, one tick's damage.
    pub amount: f32,
    /// `ATTACK_TYPE_*` / `DAMAGE_TYPE_*` of the cast that started it.
    pub attack: i32,
    pub damage: i32,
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
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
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
    /// FOUNDATION checkpoint 59: the row's **own** life-regeneration rate per second, the type's
    /// `uhpr` through `MapData::spell_life` (only an `always` `uhrt` charges; `night`/`blight` are
    /// unmodelled and read 0). Four of the 68 raws the lane spawns carry a nonzero rate
    /// (`tests/diagnostic/diag_lane_row_terms.rs`): `o001` (round 55) 50,000/s, `o02C` (round 60)
    /// 50,000/s and `o02B` (round 65) 50,000/s are boss-round bodies (`hp[55]`/`hp[60]`/`hp[65]`
    /// :13428-:13430), and `o026` is round 61's wave body (`mv[61]` :13418) at 45,000/s - the round
    /// spawns 35 of them. Charged on the round tick in the `autonomous`
    /// profile only; hand-built rows and every `compat` row keep 0.
    #[serde(skip, default)]
    pub regen: f64,
    /// Stable spawn id (1-based; 0 = a hand-built row): the spell layer keys a lane body's VM
    /// handle by it, so a timer started on one row never lands on a row that shifted into its index.
    #[serde(skip, default)]
    pub sid: u64,
    /// `true` on 미션 bosses spawned by `YZo` (`buy_mission`): stamped with `A911` (`#미션유닛`)
    /// rather than round-boss `A902` (`:8598-:8599`).
    #[serde(skip, default)]
    pub is_mission: bool,
    /// `true` on `Xk==15` 광폭화 enraged creeps (`g0o` `:52274-:52301`): stamped with `A903`,
    /// `UNIT_TYPE_SAPPER`, `A08R`, and God (`A08T`/`A08S`) / Nightmare (`A0RT`/`A128`) auras.
    #[serde(skip, default)]
    pub is_enraged: bool,
    /// `A04Q` level stamped via `H9F(u, Iv[0])` at spawn (`26` Easy..Hard, `21` Hell/God, `16`
    /// Nightmare, modified by `AI19`/Brook/One Piece/Warcury). `0` on hand-built / `compat` rows.
    #[serde(skip, default)]
    pub a04q: i64,
    /// `true` on R55/R60/R65 bosses (`g0o` `:52248-:52249`): carries `A0RR` (+10 armor aura, 900)
    /// and `A12E` (+500,000 HP/s regen aura, 900).
    #[serde(skip, default)]
    pub has_boss_auras: bool,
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
    /// Per-ability next-ready `game_time` from `war3map.w3a` `acdn`. Runtime-only so compat
    /// serialised state stays unchanged.
    #[serde(skip, default)]
    pub cooldowns: BTreeMap<String, f64>,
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
            cooldowns: BTreeMap::new(),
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

/// One army-wide move order. Only the movement component is modelled: the polyline the map's walk
/// grid gives from the army station to the requested world point
/// ([`crate::pathing::PathGrid::walk_route`], or one straight leg where the grid has no route),
/// walked at the slowest mobile unit's `umvs`. Combat/acquisition, the patrol return leg and smart's
/// contextual target are not modelled.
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
