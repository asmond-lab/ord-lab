//! Hidden-mission air-raid geometry: the straight-line distance the `cited-air` raid travels.
//!
//! WC3 air movement ignores the walk-ok grid, so a hidden target's travel time is the same kind of
//! geometry the story route uses: straight-line distance between cited points divided by the
//! slowest attacking unit's `umvs` ([`crate::story::story_engage_seconds`]). This module supplies
//! each hidden target's spawn point and the walk from the player-0 start rect.
//!
//! # Origin
//!
//! Player 0's start rect is `Sc`, centre `(-3232, 4992)`, which is also the story entry point
//! [`crate::story::STORY_ENTRY_P0`]. The map drops the player-0 start pylon on the same spot.
//!
//! :81290 `set Sc=Rect(-3392.,4864.,-3072.,5120.)`
//! :81357 `call CreateUnit(FRF,$6e30304b,-3200.,4992.,270.000)`
//!
//! # Spawn points
//!
//! Each entry below is the rect centre or literal creation point the map uses. The creep rects
//! are `YW[0..3]`; hidden stages 1-3 spawn in the first three, so `creep1`=`bh`, `creep2`=`yh`
//! and `creep3`=`wh`.
//!
//! * `creep1` `n00E` at `YW[0]`=`bh`, centre `(-8448, -7552)`:
//!   :19046 `set PDt=CreateUnit(Player(5),$6e303045,iDt,cDt,bj_UNIT_FACING)`
//!   :85935 `set YW[0]=bh`
//!   :81201 `set bh=Rect(-8704.,-7808.,-8192.,-7296.)`
//! * `creep2` `n00F` at `YW[1]`=`yh`, centre `(-7296, -7552)`:
//!   :73613 `set pDt=CreateUnit(Player(5),$6e303046,WDt,ADt,bj_UNIT_FACING)`
//!   :85936 `set YW[1]=yh`
//!   :81202 `set yh=Rect(-7552.,-7808.,-7040.,-7296.)`
//! * `creep3` `n00G` at `YW[2]`=`wh`, centre `(-6144, -7552)`:
//!   :10076 `set SDt=CreateUnit(Player(5),$6e303047,kDt,nDt,bj_UNIT_FACING)`
//!   :85937 `set YW[2]=wh`
//!   :81203 `set wh=Rect(-6400.,-7808.,-5888.,-7296.)`
//! * `seaking` `o02N` at rect `tc`, centre `(-8752, 2016)`:
//!   :36495 `set tC=CreateUnit(Player(5),$6f30324e,GetRectCenterX(tc),GetRectCenterY(tc),315.)`
//!   :81320 `set tc=Rect(-8864.,1888.,-8640.,2144.)`
//! * `bell` `B005` at literal `(-9152, -10432)`:
//!   :81354 `set rh=CreateDestructable($42303035,-9152.,-10432.,60.000,1.000,0)`
//! * `door` `B004` at literal `(9536, -704)`:
//!   :81353 `set Gh=CreateDestructable($42303034,9536.,-704.,180.000,1.300,0)`
//! * `ghosts` `B008` at literal `(9280, 6528)` (the height layer is irrelevant to a 2-D walk):
//!   :81355 `set Rh=CreateDestructableZ($42303038,9280.,6528.,172.8,60.000,1.000,0)`
//! * `alabasta` `n002` and `dressrosa` `n00C` at `Oc`, centre `(-6768, -5072)`:
//!   :4167 `local unit x1F=CreateUnit(Player(5),$6e303032,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)`
//!   :31796 `local unit s4F=CreateUnit(Player(5),$6e303043,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)`
//!   :81295 `set Oc=Rect(-6880.,-5184.,-6656.,-4960.)`
//! * `admiral` `o02Q` at rect `oc`, centre `(6704, -768)`:
//!   :8473 `set bj_lastCreatedUnit=CreateUnit(Player(5),$6f303251,GetRectCenterX(oc),GetRectCenterY(oc),bj_UNIT_FACING)`
//!   :81319 `set oc=Rect(6624.,-928.,6784.,-608.)`
//!
//! The result is cited straight-line geometry, not pathfinding: no walk-ok grid, height layer or
//! collision radius is consulted, exactly like the story route.
//!
//! # Lives
//!
//! Eight of the ten lives are `war3map.w3u` `uhpm` rows at the unit rawcodes. The three
//! destructable targets are `war3map.w3b` `bhps` rows at their rawcodes: `B004` 300000000
//! (:81353), `B005` 6500000 (:81354) and `B008` 10000 (:81355). This module parses the w3b
//! container itself ([`w3b_life`]) so the lives are checked against the object data rather than
//! copied by hand.
//!
//! # Shared-mission counter
//!
//! Seven of the ten targets are the kill conditions of the shared-mission achievement bodies that
//! read and increment `UO` (`HIDDEN_UO_MISSIONS`): killing one runs its body once. The unlock
//! itself is a separate gate: `UO` starts at 0 and every body tests `if UO>=7 then` before
//! incrementing, so `iEt` (`set jj=true`, :7695) runs on the eighth completion, not the seventh
//! (see [`crate::berry::shared_mission_complete`]).
//!
//! # Buried treasures and `Jp`
//!
//! The eighth body is the treasure hunter `lOF` (:58663), gated on `if Jp<2*SS+6 then` (:58667)
//! with `SS` = 4 (:934): fourteen finds, and `Jp` starts at 0 (`integer Jp=0`, :581). `Jp` is
//! charged by `xjF` (`set Jp=Jp+1`, :22707), and `xjF` has one caller: the buried-treasure walk in
//! `bqt` (:22775-:22783). That walk tests `OjF` (:22680-:22682, a rect/distance comparison) against
//! the live `AE`/`pE` entries and zeroes the slot on a hit (:22778-:22782).
//!
//! `o9F` appends `q5o=3` entries per treasure map (:62577), each a `yto` draw inside the map-wide
//! rect `Xc` (:81304, draw at :62582-:62583). The search body `jyo` (:56151) is a DIFFERENT
//! handler and never touches `Jp`, so this module owns the list and the find test, and the episode
//! layer only charges `EpisodeState::treasure_searches` when [`treasure_found`] reports a hit.

use std::collections::BTreeMap;

use crate::cite::Cite;
use crate::rng::{SharedOi, ROLL_MODULUS};
use crate::story::{straight_distance, STORY_ENTRY_P0};
use crate::unpack::SCRIPT_FILE;

/// The destructable object-data member file inside the unpacked map.
pub const W3B_FILE: &str = "war3map.w3b";

/// The three hidden targets the map creates as destructables, their rawcodes and `bhps` values.
pub const HIDDEN_DESTRUCTABLE_LIVES: [(&str, &str, f64); 3] = [
    ("bell", "B005", 6_500_000.0),
    ("door", "B004", 300_000_000.0),
    ("ghosts", "B008", 10_000.0),
];

/// The seven hidden targets whose death runs a shared-mission achievement body that increments
/// `UO`: target, rawcode, handler function, handler line. Each death event is registered once, at
/// the line cited by [`cites`].
pub const HIDDEN_UO_MISSIONS: [(&str, &str, &str, u32); 7] = [
    ("seaking", "o02N", "C5o", 7697),
    ("bell", "B005", "rmt", 68744),
    ("door", "B004", "CVt", 8462),
    ("ghosts", "B008", "yxF", 78686),
    ("alabasta", "n002", "pqt", 64871),
    ("dressrosa", "n00C", "ilt", 55296),
    ("admiral", "o02R", "HUt", 14616),
];

/// A malformed `war3map.w3b` file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum W3bError {
    #[error("war3map.w3b truncated at byte {offset}: need {needed} more bytes")]
    Truncated { offset: usize, needed: usize },
    #[error("war3map.w3b has unsupported version {version}")]
    UnsupportedVersion { version: u32 },
    #[error("war3map.w3b parse stopped at byte {pos}, file is {len} bytes")]
    TrailingBytes { pos: usize, len: usize },
}

fn take<'a>(bytes: &'a [u8], pos: &mut usize, need: usize) -> Result<&'a [u8], W3bError> {
    let end = pos
        .checked_add(need)
        .filter(|&end| end <= bytes.len())
        .ok_or(W3bError::Truncated {
            offset: *pos,
            needed: need.saturating_sub(bytes.len().saturating_sub(*pos)),
        })?;
    let slice = &bytes[*pos..end];
    *pos = end;
    Ok(slice)
}

fn u32_at(bytes: &[u8], pos: &mut usize) -> Result<u32, W3bError> {
    Ok(u32::from_le_bytes(
        take(bytes, pos, 4)?.try_into().expect("four bytes"),
    ))
}

fn rawcode_at(bytes: &[u8], pos: &mut usize) -> Result<String, W3bError> {
    Ok(take(bytes, pos, 4)?
        .iter()
        .map(|&byte| char::from(byte))
        .collect())
}

/// Read `war3map.w3b` and return rawcode -> `bhps` life. The container is the same version word,
/// original table and custom table as the other object files, but destructables carry no level
/// word. Both tables are keyed like [`crate::objects::ObjectTable::get`]: a custom entry by its new
/// id, an in-place entry by its original rawcode.
pub fn w3b_life(bytes: &[u8]) -> Result<BTreeMap<String, f64>, W3bError> {
    let mut pos = 0usize;
    let version = u32_at(bytes, &mut pos)?;
    if version != 1 && version != 2 {
        return Err(W3bError::UnsupportedVersion { version });
    }
    let mut lives = BTreeMap::new();
    for table in 0..2 {
        let count = u32_at(bytes, &mut pos)? as usize;
        for _ in 0..count {
            let original = rawcode_at(bytes, &mut pos)?;
            let new_id = rawcode_at(bytes, &mut pos)?;
            let mods = u32_at(bytes, &mut pos)? as usize;
            let mut life = None;
            for _ in 0..mods {
                let field = rawcode_at(bytes, &mut pos)?;
                let field_type = u32_at(bytes, &mut pos)?;
                let value = match field_type {
                    0 => f64::from(u32_at(bytes, &mut pos)? as i32),
                    1 | 2 => f64::from(f32::from_le_bytes(
                        take(bytes, &mut pos, 4)?.try_into().expect("four bytes"),
                    )),
                    3 => {
                        let rest = &bytes[pos..];
                        let len =
                            rest.iter()
                                .position(|&byte| byte == 0)
                                .ok_or(W3bError::Truncated {
                                    offset: pos,
                                    needed: 1,
                                })?;
                        pos += len + 1;
                        f64::NAN
                    }
                    _ => f64::NAN,
                };
                take(bytes, &mut pos, 4)?; // trailing int32 "end"
                if field == "bhps" {
                    life = Some(value);
                }
            }
            let key = if table == 1 && !new_id.trim_matches('\0').is_empty() {
                new_id
            } else {
                original
            };
            if let Some(life) = life {
                lives.insert(key, life);
            }
        }
    }
    if pos != bytes.len() {
        return Err(W3bError::TrailingBytes {
            pos,
            len: bytes.len(),
        });
    }
    Ok(lives)
}

/// The point a hidden raid launches from: player 0's start rect centre (`Sc`, `:81290`).
pub const HIDDEN_RAID_ORIGIN: (f64, f64) = STORY_ENTRY_P0;

/// The object-data rawcode of each hidden target: the body the raid's damage actually lands on.
///
/// A unit target is the rawcode its `CreateUnit` names (the ten spawn lines cited at the top of
/// this module); the three destructables are `war3map.w3b` rows at the rawcodes their
/// `CreateDestructable` lines name. The raidee's own `udty`/parent row ([`crate::episode::MapData::defense_kind`])
/// and the raider's `ua1t` ([`crate::episode::MapData::attack_kind`]) are what the
/// attack-type x defence-type table needs, so the port needs the rawcode and not just the name.
///
/// * `creep1` `n00E` :19046, `creep2` `n00F` :73613, `creep3` `n00G` :10076 (the three `YW` rects).
/// * `seaking` `o02N` :36495, `alabasta` `n002` :4167, `dressrosa` `n00C` :31796.
/// * `admiral` `o02Q` :8473 - the rawcode that line creates in rect `oc`; the death events at
///   :6948-:6950 register the whole `o02Q`/`o02M`/`o02R` family, and the spawned body is `o02Q`.
/// * `bell` `B005` :81354, `door` `B004` :81353, `ghosts` `B008` :81355.
pub const HIDDEN_RAWS: [(&str, &str); 10] = [
    ("creep1", "n00E"),
    ("creep2", "n00F"),
    ("creep3", "n00G"),
    ("seaking", "o02N"),
    ("bell", "B005"),
    ("door", "B004"),
    ("ghosts", "B008"),
    ("alabasta", "n002"),
    ("dressrosa", "n00C"),
    ("admiral", "o02Q"),
];

/// The object-data rawcode behind one hidden target's name.
pub fn target_raw(name: &str) -> Option<&'static str> {
    HIDDEN_RAWS
        .iter()
        .find(|(target, _)| *target == name)
        .map(|(_, raw)| *raw)
}

/// One hidden target's spawn point.
pub struct HiddenSpawn {
    /// `episode::HIDDEN_TARGETS` name.
    pub name: &'static str,
    /// Spawn rect centre (or literal destructable position) from the cited map line.
    pub point: (f64, f64),
}

/// The ten hidden targets and where the map spawns each one.
pub const HIDDEN_SPAWNS: &[HiddenSpawn] = &[
    HiddenSpawn {
        name: "creep1",
        point: (-8448.0, -7552.0),
    },
    HiddenSpawn {
        name: "creep2",
        point: (-7296.0, -7552.0),
    },
    HiddenSpawn {
        name: "creep3",
        point: (-6144.0, -7552.0),
    },
    HiddenSpawn {
        name: "seaking",
        point: (-8752.0, 2016.0),
    },
    HiddenSpawn {
        name: "bell",
        point: (-9152.0, -10432.0),
    },
    HiddenSpawn {
        name: "door",
        point: (9536.0, -704.0),
    },
    HiddenSpawn {
        name: "ghosts",
        point: (9280.0, 6528.0),
    },
    HiddenSpawn {
        name: "alabasta",
        point: (-6768.0, -5072.0),
    },
    HiddenSpawn {
        name: "dressrosa",
        point: (-6768.0, -5072.0),
    },
    HiddenSpawn {
        name: "admiral",
        point: (6704.0, -768.0),
    },
];

/// The cited spawn point for one hidden target.
pub fn spawn_point(name: &str) -> Option<(f64, f64)> {
    HIDDEN_SPAWNS
        .iter()
        .find(|row| row.name == name)
        .map(|row| row.point)
}

/// Straight-line walk from the player-0 start rect to a hidden target's spawn point.
pub fn hidden_route_walk(name: &str) -> Option<f64> {
    spawn_point(name).map(|point| straight_distance(HIDDEN_RAID_ORIGIN, point))
}

/// Travel time to a hidden target at `min_movespeed`, mirroring
/// [`crate::story::story_engage_seconds`]: `None` when every raider is immobile (`umvs <= 0`).
pub fn hidden_raid_seconds(name: &str, min_movespeed: f64) -> Option<f64> {
    if min_movespeed <= 0.0 {
        return None;
    }
    hidden_route_walk(name).map(|walk| walk / min_movespeed)
}

/// The buried-treasure rect `Xc` (`:81304` `set Xc=Rect(-6016.,-2336.,3744.,6080.)`). Every
/// treasure-map entry is a `yto` draw inside this one map-wide rect.
pub const TREASURE_RECT: ((f64, f64), (f64, f64)) = ((-6016.0, -2336.0), (3744.0, 6080.0));

/// The find radius the two start-location `bqt` callers pass (`:22812` and `:27155`, both 2000).
/// The treasure ability's own call passes `JS[p]` instead (`:50993`), which starts at 850
/// (`:57271`), so the radius is a parameter of [`treasure_found`] rather than baked into the
/// predicate.
pub const TREASURE_FIND_RADIUS: f64 = 2000.0;

/// `JS[p]` for player 0: the radius the treasure-hunt ability passes to `bqt` (`:50993`, third
/// argument), written at `:57271` `set JS[Aoo]=850.`. `Mqo` in that call is the timer duration, not
/// the radius.
pub const TREASURE_ABILITY_RADIUS: f64 = 850.0;

/// The append count `o9F` uses per treasure map: `q5o=3` (`:62577`, local at :62551). Each entry is
/// one point inside [`TREASURE_RECT`].
pub const TREASURE_MAP_ENTRIES: usize = 3;

/// `SS` (`:934` `integer SS=4`), the multiplier in the treasure-hunter gate. The port models the
/// single-player value; the player-count setup branch raises it with `set SS=SS+M9o` (:36570,
/// :36582), so the gate below is a function of `SS` rather than a hard-coded 14.
pub const TREASURE_HUNTER_SS: i64 = 4;

/// `lOF`'s gate for a given `SS`: `:58667` `if Jp<2*SS+6 then` returns. With `SS` = 4
/// ([`TREASURE_HUNTER_SS`]) that is 14.
pub const fn treasure_hunter_threshold(ss: i64) -> i64 {
    2 * ss + 6
}

/// The `lOF` gate at the single-player `SS` value: 14 finds.
pub const TREASURE_HUNTER_SEARCHES: i64 = treasure_hunter_threshold(TREASURE_HUNTER_SS);

/// Solo 1-player `SS` after `b9o` `:36570` (`set SS = SS + M9o` with `M9o = 1`): `SS = 5`.
pub const TREASURE_HUNTER_SOLO_SS: i64 = 5;

/// `lOF` (`:58667` `if Jp < 2*SS + 6`) threshold in 1-player solo: `2*5 + 6 = 16`.
pub const TREASURE_HUNTER_SOLO_SEARCHES: i64 = treasure_hunter_threshold(TREASURE_HUNTER_SOLO_SS);

/// `lOF` (:58663) admits the `UO` body once `Jp` has reached [`TREASURE_HUNTER_SEARCHES`].
pub fn treasure_hunter_ready(searches: i64) -> bool {
    searches >= TREASURE_HUNTER_SEARCHES
}

/// `lOF`'s payout: two lumber to every connected player.
///
/// :58679 `set DOF=0`
/// :58680 `loop`
/// :58681 `exitwhen DOF>=4`
/// :58682 `if CO[DOF]then`
/// :58683 `call SetPlayerState(Player(DOF),PLAYER_STATE_RESOURCE_LUMBER,GetPlayerState(Player(DOF),PLAYER_STATE_RESOURCE_LUMBER)+2)`
/// :58684 `endif`
///
/// `CO[p]` (:679 `boolean array CO`) is the connected-player flag, which the port models as the
/// single player 0, so one player receives the payout once. The sibling loop at :58687-:58696 bumps
/// `AA` and its only body runs when `AA<0` (:58691); `AA[Aoo]` is reset to 0 at :57283 and every
/// other write is `+1` (:7725, :8499, :8781, :14656), so the hero-XP branch cannot fire from this
/// path. The lumber is the whole observable effect.
pub const TREASURE_HUNTER_LUMBER: i32 = 2;

/// The buried-treasure slot list `AE`/`pE` (`:977-:979`, `vE` is the append cursor) and the `xjF`
/// walk that consumes it.
///
/// `o9F` appends `q5o=3` entries per treasure map (:62577), then the `AE`/`pE` walk tests each live
/// entry and zeroes the slot on a hit before running `xjF`.
///
/// :62582 `set AE[vE]=yto(GetRectMinX(Xc),GetRectMaxX(Xc))`
/// :62583 `set pE[vE]=yto(GetRectMinY(Xc),GetRectMaxY(Xc))`
/// :62584 `set vE=vE+1`
///
/// `:22778` `if (not(Zqt==0.))or(not(uqt==0.)) then` is the walk's liveness guard: a slot whose
/// two coordinates are both exactly zero is skipped, and the map zeroes both on a hit rather than
/// shrinking the array. This type models that as `None`, so `len()` keeps reporting the slot count
/// and a spent slot is never re-found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TreasureList {
    slots: Vec<Option<(f64, f64)>>,
}

impl TreasureList {
    /// An empty list, matching `vE=0` before `o9F` runs (:979).
    pub fn new() -> Self {
        Self::default()
    }

    /// Append the centre of one rect and return its index. This is the deterministic stand-in for
    /// the `:62582-:62583` append; the map itself draws a uniform point inside the rect with
    /// `yto`, which [`TreasureList::push_rect`] reproduces.
    pub fn push_rect_centre(&mut self, min: (f64, f64), max: (f64, f64)) -> usize {
        let index = self.slots.len();
        self.slots
            .push(Some(((min.0 + max.0) * 0.5, (min.1 + max.1) * 0.5)));
        index
    }

    /// Append one `yto` point inside the rect: the map's actual `:62582-:62583` append, one stream
    /// step per coordinate, in that order.
    pub fn push_rect(&mut self, min: (f64, f64), max: (f64, f64), rng: &mut SharedOi) -> usize {
        let index = self.slots.len();
        let x = yto(rng, min.0, max.0);
        let y = yto(rng, min.1, max.1);
        self.slots.push(Some((x, y)));
        index
    }

    /// Number of slots, live or spent: `q5o=3` appends make this 3 (:62577).
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether `o9F` has appended nothing yet.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// The live point at `index`, or `None` when the slot was taken or is out of range.
    pub fn get(&self, index: usize) -> Option<(f64, f64)> {
        self.slots.get(index).copied().flatten()
    }

    /// Zero one slot and return its point. `:22781` `set AE[Kqt]=0.` and `:22782`
    /// `set pE[Kqt]=0.` run immediately before `:22783` `call xjF(Lqt,Zqt,uqt)`.
    pub fn take(&mut self, index: usize) -> Option<(f64, f64)> {
        self.slots.get_mut(index).and_then(Option::take)
    }
}

/// `:22778` `if (not(Zqt==0.))or(not(uqt==0.)) then`, the walk's liveness guard: an entry whose two
/// coordinates are both exactly zero is skipped. The map zeroes the slot on a hit rather than
/// shrinking `vE` (:22781-:22784), and a `yto` draw that lands exactly on the origin is skipped the
/// same way, so both cases read as "not live" to the search.
fn live(point: (f64, f64)) -> bool {
    point.0 != 0.0 || point.1 != 0.0
}

/// `:22681` `return NjF>=AjF-vjF and NjF<=AjF+vjF and WjF>=pjF-vjF and WjF<=pjF+vjF`, with
/// `point` = the list entry `(NjF,WjF)`, `at` = the search location `(AjF,pjF)` and `radius` =
/// `vjF` = `Gqt`. Both comparisons are inclusive, so a point exactly `radius` away is a find.
fn ojf(point: (f64, f64), at: (f64, f64), radius: f64) -> bool {
    point.0 >= at.0 - radius
        && point.0 <= at.0 + radius
        && point.1 >= at.1 - radius
        && point.1 <= at.1 + radius
}

/// One step of `bqt`'s walk (:22775-:22800): find the first live entry `OjF` accepts, zero it
/// (:22781-:22782) and return its slot index and point. The map's loop does not break on a hit, so a
/// caller that wants the whole walk uses [`treasure_walk`]; each call charges one `Jp` (:22707) and
/// runs one `xjF` (:22783).
///
/// `radius` is `bqt`'s `Gqt`: 2000 from both start-location callers (:22812, :27155) and the
/// per-player `JS[p]` from the ability caller (:50993, [`TREASURE_ABILITY_RADIUS`]). `at` is the
/// search location. The loop itself draws nothing: the only random draws on a find are `xjF`'s,
/// which run after the slot is zeroed.
pub fn treasure_found(
    list: &mut TreasureList,
    at: (f64, f64),
    radius: f64,
) -> Option<(usize, (f64, f64))> {
    let index = (0..list.len()).find(|&index| {
        list.get(index)
            .is_some_and(|point| live(point) && ojf(point, at, radius))
    })?;
    list.take(index).map(|point| (index, point))
}

/// The whole `:22775-:22800` walk: every live entry `OjF` accepts, zeroed in index order. The map's
/// loop has no `exitwhen` on a hit, so one search can consume several entries and charge `Jp` once
/// per entry (:22707), running `xjF` for each (:22783).
pub fn treasure_walk(
    list: &mut TreasureList,
    at: (f64, f64),
    radius: f64,
) -> Vec<(usize, (f64, f64))> {
    let mut hits = Vec::new();
    while let Some(hit) = treasure_found(list, at, radius) {
        hits.push(hit);
    }
    hits
}

/// `yto` (:4470-:4478), the real-valued sibling of `Mto`: step the shared `OI` stream once, then
/// map it into `[lo, hi]`.
///
/// :4476 `set OI=ModuloInteger($10dcd*OI+1,$7fffffff)`
/// :4477 `return Kto+bto*(I2R(OI)/I2R($7fffffff))`
fn yto(rng: &mut SharedOi, lo: f64, hi: f64) -> f64 {
    let oi = rng.step();
    let low = lo.min(hi);
    let span = (hi - lo).abs();
    low + span * (f64::from(oi) / f64::from(ROLL_MODULUS))
}

/// The citations this module's geometry, lives and shared-mission mapping carry.
pub fn cites() -> Vec<Cite> {
    vec![
        Cite::new(SCRIPT_FILE, 581, "integer Jp=0"),
        Cite::new(SCRIPT_FILE, 934, "integer SS=4"),
        Cite::new(SCRIPT_FILE, 977, "real array AE"),
        Cite::new(SCRIPT_FILE, 979, "integer vE=0"),
        Cite::new(
            SCRIPT_FILE,
            22681,
            "return NjF>=AjF-vjF and NjF<=AjF+vjF and WjF>=pjF-vjF and WjF<=pjF+vjF",
        ),
        Cite::new(SCRIPT_FILE, 22707, "set Jp=Jp+1"),
        Cite::new(SCRIPT_FILE, 22778, "if (not(Zqt==0.))or(not(uqt==0.)) then"),
        Cite::new(SCRIPT_FILE, 22781, "set AE[Kqt]=0."),
        Cite::new(SCRIPT_FILE, 22782, "set pE[Kqt]=0."),
        Cite::new(SCRIPT_FILE, 22783, "call xjF(Lqt,Zqt,uqt)"),
        Cite::new(
            SCRIPT_FILE,
            4476,
            "set OI=ModuloInteger($10dcd*OI+1,$7fffffff)",
        ),
        Cite::new(SCRIPT_FILE, 4477, "return Kto+bto*(I2R(OI)/I2R($7fffffff))"),
        Cite::new(SCRIPT_FILE, 58667, "if Jp<2*SS+6 then"),
        Cite::new(SCRIPT_FILE, 57271, "set JS[Aoo]=850."),
        Cite::new(
            SCRIPT_FILE,
            50993,
            "call bqt(Yqo,GetSpellTargetLoc(),JS[Yqo],Mqo,true)",
        ),
        Cite::new(SCRIPT_FILE, 62577, "set q5o=3"),
        Cite::new(
            SCRIPT_FILE,
            62582,
            "set AE[vE]=yto(GetRectMinX(Xc),GetRectMaxX(Xc))",
        ),
        Cite::new(
            SCRIPT_FILE,
            62583,
            "set pE[vE]=yto(GetRectMinY(Xc),GetRectMaxY(Xc))",
        ),
        Cite::new(SCRIPT_FILE, 81304, "set Xc=Rect(-6016.,-2336.,3744.,6080.)"),
        Cite::new(
            SCRIPT_FILE,
            81353,
            "set Gh=CreateDestructable($42303034,9536.,-704.,180.000,1.300,0)",
        ),
        Cite::new(
            SCRIPT_FILE,
            81354,
            "set rh=CreateDestructable($42303035,-9152.,-10432.,60.000,1.000,0)",
        ),
        Cite::new(
            SCRIPT_FILE,
            81355,
            "set Rh=CreateDestructableZ($42303038,9280.,6528.,172.8,60.000,1.000,0)",
        ),
        Cite::new(SCRIPT_FILE, 30104, "call TriggerRegisterDeathEvent(SVt,Gh)"),
        Cite::new(SCRIPT_FILE, 33322, "call TriggerRegisterDeathEvent(Rmt,rh)"),
        Cite::new(SCRIPT_FILE, 9973, "call TriggerRegisterDeathEvent(wxF,Rh)"),
        Cite::new(SCRIPT_FILE, 55643, "call JcF($6f30324e,FB)"),
        Cite::new(SCRIPT_FILE, 74282, "call JcF($6e303032,eb)"),
        Cite::new(SCRIPT_FILE, 38227, "call JcF($6e303043,aK)"),
        Cite::new(SCRIPT_FILE, 6948, "call JcF($6f303251,tT)"),
        Cite::new(SCRIPT_FILE, 6949, "call JcF($6f30324d,tT)"),
        Cite::new(SCRIPT_FILE, 6950, "call JcF($6f303252,tT)"),
        Cite::new(
            SCRIPT_FILE,
            7697,
            "function C5o takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            8462,
            "function CVt takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            14616,
            "function HUt takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            55296,
            "function ilt takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            64871,
            "function pqt takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            68744,
            "function rmt takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            78686,
            "function yxF takes nothing returns nothing",
        ),
    ]
}
