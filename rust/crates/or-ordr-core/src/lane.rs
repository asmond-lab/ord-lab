//! Lane geometry and round combat.
//!
//! Positions come straight from the map's rects: player 0 line units spawn at `Dc`'s centre, walk
//! toward `lc`'s centre, and bought units land at `gh`'s centre. The map's combat arithmetic is
//! `f64` (Python), so [`armor_mult`] and the damage helpers here are `f64`; the `f32` values in
//! this module are the map's real geometry only.
//!
//! [`resolve_round`] is a thin wrapper over the full parity simulator in [`crate::episode`]: it
//! runs one `episode::RoundCombat` on the supplied army and returns the applied hits. The
//! environment uses `episode::advance` directly; this entry point exists for callers that only
//! have a [`RoundState`].

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::episode::{self, EpisodeConfig, EpisodeState};
use crate::rng::SharedOi;
use crate::unit::Army;

/// Centre of the player-0 spawn rect `Dc`.
pub const SPAWN_CENTER: (f32, f32) = (-4960.0, 5632.0);
/// Centre of the next waypoint rect `lc`.
pub const WAYPOINT_LC: (f32, f32) = (-4992.0, 3456.0);
/// Centre of the bought-unit rect `gh`.
pub const COMBAT_CENTER: (f32, f32) = (-4768.0, 3232.0);
/// Minimum corner of the starting-tower rect `ic`.
pub const TOWER_POSITION: (f32, f32) = (-5888.0, 5664.0);

/// Starting A11S line-unit level (`set lp[Aoo]=21`).
pub const A11S_START_LEVEL: u32 = 21;
/// `w3a` A11S has 46 levels, so a stamped level reads back clamped here.
pub const A11S_MAX_LEVEL: u32 = 46;

/// Which side of the lane an entry belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaneSide {
    Player,
    Enemy,
}

/// One unit scheduled to spawn in a round, in the map's creation order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaneSpawn {
    pub raw: String,
    pub hp: f64,
    pub armor: f64,
    pub speed: i64,
    pub side: LaneSide,
}

/// Per-round clock, spawn list and combat log.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RoundState {
    pub round: u32,
    pub spawned: Vec<LaneSpawn>,
    pub clock: f32,
}

/// One resolved hit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombatHit {
    pub attacker: u32,
    pub target: u32,
    pub damage: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CombatLog {
    pub hits: Vec<CombatHit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LaneError {
    #[error("movespeed must be positive, got {0}")]
    NonPositiveMovespeed(i32),
}

pub fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

pub fn in_range(origin: (f32, f32), target: (f32, f32), attack_range: f32) -> bool {
    distance(origin, target) <= attack_range
}

/// Real time to walk from `start` to `end` at `movespeed` units per second.
pub fn travel_seconds(
    start: (f32, f32),
    end: (f32, f32),
    movespeed: i32,
) -> Result<f32, LaneError> {
    if movespeed <= 0 {
        return Err(LaneError::NonPositiveMovespeed(movespeed));
    }
    Ok(distance(start, end) / movespeed as f32)
}

/// Spawn list for `round` at `difficulty`, straight from the map tables.
pub fn round_spawns(round: u32, difficulty: episode::Difficulty) -> Vec<LaneSpawn> {
    match episode::MapData::global() {
        Ok(map) => map.round_spawns(round, difficulty).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

/// `episode.armor_mult` in `f64`: `1 - 0.06a/(1+0.06a)` for `a >= 0`, `2 - 0.94^-a` below.
pub fn armor_mult(armor: f64) -> f64 {
    episode::armor_multiplier(armor)
}

/// Non-hero War Stomp stun length in seconds: the base `AOws` `Dur1` is 3.
pub const STUN_NON_HERO_SECONDS: f64 = 3.0;

/// Hero War Stomp stun length in seconds: `A0JW` keeps `ahdu@1` = 1.5.
pub const STUN_HERO_SECONDS: f64 = 1.5;

/// The stun one War Stomp applies to a target of the given class.
///
/// The verified decode of `A0JW` (base `AOws`) is a zero-damage 600-radius stomp whose only
/// overridden data field is the damage `Wrs1@1` = 0.0; `ahdu@1` stays 1.5 and the base non-hero
/// `Dur1` stays 3, so a non-hero is stunned for 3 s and a hero for 1.5 s.
///
/// The port's hero predicate is the `war3map.w3u` `upro` field: a non-empty value means hero.
/// `uher` does not exist in this map, `utyp` carries no hero bit and `uhab`/`AInv` miss campaign
/// heroes, so `upro` is what `env::is_hero_unit` and the oracle's `episode.is_hero_unit` read.
/// Every rawcode the lane spawns - all 60 `mv[]` rows and all 8 `hp[]` boss rows - has no `upro`
/// (61 w3u rows do), so a lane row is a non-hero and always takes [`STUN_NON_HERO_SECONDS`].
pub fn stun_seconds(is_hero: bool) -> f64 {
    if is_hero {
        STUN_HERO_SECONDS
    } else {
        STUN_NON_HERO_SECONDS
    }
}

/// One actor's stun: the clock it is read against and the instant it ends.
///
/// The state is deliberately outside the serialized model (the golden snapshot shape must not
/// move), so a caller either attaches it as a `#[serde(skip)]` field or reads it from
/// [`LaneStuns`]. Nothing here damages, slows or stops a unit: a caller asks
/// [`Stun::is_stunned`] and skips that unit's action for the tick.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stun {
    clock: f64,
    until: Option<f64>,
}

impl Stun {
    /// An unstunned actor whose clock reads `0.0`.
    pub const fn new() -> Self {
        Self {
            clock: 0.0,
            until: None,
        }
    }

    /// An unstunned actor whose clock reads `now` (the round's game time).
    pub const fn at(now: f64) -> Self {
        Self {
            clock: now,
            until: None,
        }
    }

    /// The state's clock in game seconds.
    pub const fn now(&self) -> f64 {
        self.clock
    }

    /// Advance the clock by `dt`; the end instant never moves.
    pub fn tick(&mut self, dt: f64) {
        self.clock += dt;
    }

    /// Apply a stun of `seconds` from the current clock and return the end instant.
    ///
    /// A later application only ever extends: the end becomes the larger of the outstanding end
    /// and `now + seconds`. WC3 refreshes a stun buff instead of stacking it, and this map's War
    /// Stomp carries one fixed duration per target class, so summing the durations would be an
    /// invented rule; `max` is the refresh semantics that a re-cast can actually distinguish.
    /// A non-positive or NaN duration is a no-op.
    pub fn apply(&mut self, seconds: f64) -> Option<f64> {
        if seconds.is_nan() || seconds <= 0.0 {
            return self.until;
        }
        let end = self.clock + seconds;
        self.until = Some(self.until.map_or(end, |until| until.max(end)));
        self.until
    }

    /// Apply the map's War Stomp duration for the target class; see [`stun_seconds`].
    pub fn apply_for(&mut self, is_hero: bool) -> Option<f64> {
        self.apply(stun_seconds(is_hero))
    }

    /// Is the actor stunned at `now`? Pure: it reads the clock argument, never the state's own.
    pub fn is_stunned(&self, now: f64) -> bool {
        self.until.is_some_and(|until| now < until)
    }

    /// The instant the stun ends, or `None` if no stun was ever applied. The value stays readable
    /// after it has passed, so a caller can tell "expired at 3.0" from "never stunned".
    pub fn expires_at(&self) -> Option<f64> {
        self.until
    }

    /// Seconds left at `now`, clamped to zero. Pure.
    pub fn remaining(&self, now: f64) -> f64 {
        self.until.map_or(0.0, |until| (until - now).max(0.0))
    }

    /// Drop the stun and every trace of its end instant.
    pub fn clear(&mut self) {
        self.until = None;
    }
}

/// Stun state for `EpisodeState::line`, indexed in parallel with it.
///
/// `LaneRow` is defined in `episode`, so a stun cannot be a field there from this module; this
/// store is the lane-side representation until that field lands (add `#[serde(skip)] pub stun:
/// Stun,` to `LaneRow` and this type can go away). Every `line` push and `remove(index)` must be
/// mirrored with [`LaneStuns::push`] and [`LaneStuns::remove`]: the simulator pushes a row at
/// spawn and removes a dead row by index, and an unmirrored removal would shift every later stun
/// onto the wrong row.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LaneStuns {
    clock: f64,
    rows: Vec<Stun>,
}

impl LaneStuns {
    /// No rows and a clock of `0.0`.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many lane rows this store tracks.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// True when no lane row is tracked.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The shared clock in game seconds.
    pub fn now(&self) -> f64 {
        self.clock
    }

    /// Mirror one `state.line` push.
    pub fn push(&mut self) {
        self.rows.push(Stun::at(self.clock));
    }

    /// Mirror `state.line.remove(index)`; later rows shift down with it.
    pub fn remove(&mut self, index: usize) -> Option<Stun> {
        if index < self.rows.len() {
            Some(self.rows.remove(index))
        } else {
            None
        }
    }

    /// Grow to `rows` entries, never shrink: indices already in use stay aligned.
    pub fn sync(&mut self, rows: usize) {
        while self.rows.len() < rows {
            self.push();
        }
    }

    /// Advance the shared clock and every row's clock by `dt`.
    pub fn tick(&mut self, dt: f64) {
        self.clock += dt;
        for row in &mut self.rows {
            row.tick(dt);
        }
    }

    /// Apply the map's War Stomp stun to one row, or `None` when the index is out of range.
    pub fn apply(&mut self, row: usize, is_hero: bool) -> Option<f64> {
        self.rows.get_mut(row)?.apply_for(is_hero)
    }

    /// Apply an explicit duration to one row, or `None` when the index is out of range.
    pub fn apply_seconds(&mut self, row: usize, seconds: f64) -> Option<f64> {
        self.rows.get_mut(row)?.apply(seconds)
    }

    /// Is row `row` stunned at `now`? Out of range is never stunned. Pure.
    pub fn is_stunned(&self, row: usize, now: f64) -> bool {
        self.rows.get(row).is_some_and(|stun| stun.is_stunned(now))
    }

    /// The end instant of row `row`'s stun, or `None` when it has none. Pure.
    pub fn expires_at(&self, row: usize) -> Option<f64> {
        self.rows.get(row).and_then(|stun| stun.expires_at())
    }

    /// Seconds left on row `row` at `now`; zero for a missing row. Pure.
    pub fn remaining(&self, row: usize, now: f64) -> f64 {
        self.rows.get(row).map_or(0.0, |stun| stun.remaining(now))
    }

    /// Read one row's stun state.
    pub fn row(&self, row: usize) -> Option<&Stun> {
        self.rows.get(row)
    }

    /// Clear one row's stun; a missing index is ignored.
    pub fn clear(&mut self, row: usize) {
        if let Some(stun) = self.rows.get_mut(row) {
            stun.clear();
        }
    }
}

/// Run one round's combat to completion and return every applied hit.
pub fn resolve_round(
    state: &mut RoundState,
    army: &mut Army,
    oi: &mut SharedOi,
    difficulty: episode::Difficulty,
) -> CombatLog {
    let mut config = EpisodeConfig::golden(0);
    // Borrow `golden()` only for its other settings (compat profile, auto shop/research). This helper
    // models the map, not the oracle replay, so it must not inherit the compat clock or boss rule.
    config.oracle_compat = false;
    config.difficulty = difficulty;
    let mut episode = EpisodeState::new(config);
    episode.round = state.round.max(1);
    episode.army = std::mem::take(army);
    episode.shared = *oi;
    episode.oi = oi.state();
    episode::run_round(&mut episode);
    *oi = episode.shared;
    *army = std::mem::take(&mut episode.army);
    state.clock = episode.config.round_seconds(state.round) as f32;
    state.spawned = round_spawns(state.round, difficulty);
    CombatLog {
        hits: std::mem::take(&mut episode.combat_log),
    }
}
