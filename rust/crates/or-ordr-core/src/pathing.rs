//! Walkability from the map's own pathing grid, and deterministic shortest paths over it.
//!
//! # What is map data and what is a simulator choice
//!
//! `war3map.wpm` is a file inside the map, so the grid itself is map evidence:
//!
//! ```text
//! magic     MP3W
//! version   0
//! width     768
//! height    768
//! cells     589,824        (16-byte header + 589,824 flag bytes = 589,840 = the file's size)
//! ```
//!
//! Each byte is one pathing cell, `32` world units across (`128`-unit tile divided into four
//! subdivisions each way). The flag bit meanings are NOT in the map, so they come from a public
//! format specification:
//!
//! <https://867380699.github.io/blog/2019/05/09/W3X_Files_Format>, section `war3map.wpm`:
//!
//! ```text
//! 0x01: 0 (unused)
//! 0x02: 1=no walk, 0=walk ok
//! 0x04: 1=no fly,   0=fly ok
//! 0x08: 1=no build, 0=build ok
//! 0x10: 0 (unused)
//! 0x20: 1=blight,   0=normal
//! 0x40: 1=no water, 0=water
//! 0x80: 1=unknown,  0=normal
//! ```
//!
//! That page lists worked values (`00` bridge, `08` shallow water, `0A` deep water, `40` normal
//! ground, `48` water ramp, `CA` cliff edges, `CE` map boundary). This map's grid contains exactly
//! six values and each one lands on that list, so the bit meanings are cross-checked against the
//! data rather than assumed: 0x08 52,416 / 0x0A 205,396 / 0x40 28,992 / 0x48 32,924 / 0xCA 13,120 /
//! 0xCE 256,976, leaving 114,332 walkable cells of 589,824 (19.38%).
//!
//! The cell↔world mapping uses the map's own `war3map.w3e` header, not the textbook formula. That
//! header parses to `Mx = 193`, `My = 193`, `ox = -12800.0`, `oy = -13312.0`; `Mx`-1 tiles at 128
//! units each is 192*4 = 768 cells, matching the wpm exactly. The specification notes that the
//! centre offsets are *usually* `-(Mx-1)*128/2`, which would be `-12288` here — 512 units (16
//! cells) away from the file's real value, so the header must be read.
//!
//! # The terrain file: what it carries, and why it cannot join the broken legs
//!
//! `war3map.w3e` is a member file too, so its per-tilepoint data is map evidence. The layout is
//! public (<https://867380699.github.io/blog/2019/05/09/W3X_Files_Format>, section `war3map.w3e`):
//! after the header each of the `Mx*My` tilepoints is seven bytes,
//!
//! ```text
//! short ground height        0x2000 = ground level 0, 0x0200 per layer
//! short water level          the top bits are boundary flags
//! 4bit flags, 4bit ground    0x10 ramp, 0x20 blight, 0x40 water, 0x80 boundary
//! byte  texture detail
//! 4bit cliff, 4bit layer     final height = (ground - 0x2000 + (layer - 2) * 0x0200) / 4
//! ```
//!
//! This map's file decodes to 193x193 = 37,249 tilepoints and the fields are not flat: height spans
//! -256.0..9.5 world units, layer 0 holds 32,013 points, layer 1 3,680 and layer 2 1,556, and the
//! flag nibble only ever takes 0 (2,687 points), 4 = water (30,331) and 12 = water + boundary
//! (4,231). The ramp flag `0x10` is set on **none** of the 37,249 tilepoints, so this map contains
//! no ramp tilepoint at all.
//!
//! That settles the two broken legs. The separators between walk-ok components here are 256-unit
//! terrain cliffs, which is two layers: at cell column 213 the `wpm` byte `0xCA` (cliff edge) sits
//! at rows 342 and 502, and the `w3e` tilepoints on the two sides of each are layer 0 at -256.0 and
//! layer 2 at 0.0. The specification documents the `0x10` flag as "used to set a ramp between two
//! layers", and the file sets it nowhere, so nothing read out of this file can turn either `None`
//! leg into a walk. The other input to real traversability - unit collision radius and the engine's
//! own pathfinding mesh - is not encoded in any member file either. Both legs therefore stay
//! `None`, and the measured walk-ok answer stands.
//!
//! # What this module deliberately does not claim
//!
//! The *path search* below is this simulator's deterministic choice over map walkability (breadth
//! first over walkable cells, ties broken by scan order). Warcraft III's own repath, collision and
//! unit-crowding behaviour is not modelled and no claim is made about it: no public source describes
//! those algorithms completely. Terrain height, layer and ramp traversal are not modelled either,
//! and the file above says why: the map has no ramp tilepoint to traverse.
//!
//! # Two searches, and why they differ
//!
//! [`PathGrid::path_cells`] is the *reachability probe*: 8-connected, diagonal steps allowed even
//! when both shared orthogonal neighbours are blocked. Its numbers are the census this module's
//! documentation quotes (69 cells `lc`->`Sc`, 41 `hc`->`Oc`) and the component test labels
//! components 4-connected independently, so the probe stays exactly as measured.
//!
//! [`PathGrid::walk_route`] is the *walk a unit takes*, and it refuses that diagonal: a diagonal
//! step between two walkable cells whose shared orthogonal neighbours are both blocked passes
//! through the one point where the two blockers meet, which no body with a radius can occupy. The
//! chain is then straightened into world waypoints (each straight piece is re-checked against the
//! grid, corner cells included), because a unit walks corners, not a staircase of cell centres.
//! Both rules are this simulator's choice; only the walk-ok flags they read are map data.
//!
//! [`Cite`]: crate::cite::Cite
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::path::Path;

use crate::cite::Cite;

/// The pathing grid member file inside the unpacked map.
pub const WPM_FILE: &str = "war3map.wpm";
/// The environment member file whose header carries the map origin.
pub const W3E_FILE: &str = "war3map.w3e";
/// Bytes per pathing cell: `MP3W` magic, three `int`s.
pub const WPM_HEADER_BYTES: usize = 16;
/// One pathing cell covers `128 / 4` world units.
pub const CELL_UNITS: f64 = 32.0;
/// How many cells ahead of a corner the straightener looks for a longer straight walk.
pub const STRAIGHTEN_LOOKAHEAD: usize = 64;
/// The search's cost of one orthogonal step, in millionths of a cell. Integer costs keep the
/// shortest-walk search exactly deterministic (no float rounding can reorder two candidates).
pub const STEP_COST: u64 = 1_000_000;
/// The search's cost of one diagonal step: `sqrt(2)` cells, rounded to the same millionths.
pub const DIAGONAL_COST: u64 = 1_414_214;
/// `0x02` set means the cell cannot be walked.
pub const NO_WALK: u8 = 0x02;
/// Bytes per `war3map.w3e` tilepoint: two `short`s, three `byte`s.
pub const W3E_TILEPOINT_BYTES: usize = 7;
/// One `war3map.w3e` tile covers `128` world units.
pub const TILE_UNITS: f64 = 128.0;
/// A pathing cell is a quarter of a tile edge, so four cells share one tilepoint.
pub const CELLS_PER_TILE: u32 = 4;

/// `war3map.w3e` flag bit: this tilepoint is a ramp between two terrain layers.
pub const W3E_RAMP: u8 = 0x10;
/// `war3map.w3e` ground level: `0x2000` is height zero.
pub const W3E_GROUND_LEVEL: f64 = 8192.0;
/// Raw height of one terrain layer (`0x0200`, before the file's `/4`).
pub const W3E_LAYER_STEP: f64 = 512.0;
/// The layer that the height formula treats as zero.
pub const W3E_LAYER_ZERO: f64 = 2.0;
/// The divisor between a tilepoint's raw height and the World Editor's height.
pub const W3E_HEIGHT_DIVISOR: f64 = 4.0;

/// A parsed `war3map.wpm` grid plus the map origin from `war3map.w3e`.
#[derive(Debug, Clone, PartialEq)]
pub struct PathGrid {
    pub width: u32,
    pub height: u32,
    pub ox: f64,
    pub oy: f64,
    pub flags: Vec<u8>,
}

/// Why a grid could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    #[error("cannot read {path}: {detail}")]
    Io { path: String, detail: String },
    #[error("{path} is not a Warcraft pathing map: magic {magic:?}")]
    BadMagic { path: String, magic: String },
    #[error("{wpm} declares {declared} cells but carries {actual}")]
    Truncated {
        wpm: String,
        declared: usize,
        actual: usize,
    },
    #[error("{file}: {detail}")]
    BadHeader { file: String, detail: String },
}

fn read(path: &Path) -> Result<Vec<u8>, PathError> {
    std::fs::read(path).map_err(|error| PathError::Io {
        path: path.display().to_string(),
        detail: error.to_string(),
    })
}

fn i32_at(bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn f32_at(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

/// The `war3map.w3e` header: tilepoint extent, world origin, and where the tilepoints start.
struct W3eHeader {
    mx: u32,
    my: u32,
    ox: f64,
    oy: f64,
    data: usize,
}

/// Parse the `war3map.w3e` header.
///
/// Layout: `char[4] "W3E!"`, `int version`, `char tileset`, `int custom`, `int a` + `a*4` ground
/// tile ids, `int b` + `b*4` cliff tile ids, `int Mx`, `int My`, `float ox`, `float oy`, then
/// `Mx*My` seven-byte tilepoints.
fn parse_w3e_header(bytes: &[u8]) -> Result<W3eHeader, PathError> {
    let file = W3E_FILE.to_owned();
    if bytes.len() < 13 || &bytes[0..4] != b"W3E!" {
        return Err(PathError::BadHeader {
            file,
            detail: "missing the W3E! magic".to_owned(),
        });
    }
    let mut offset = 9;
    offset += 4;
    for _ in 0..2 {
        if bytes.len() < offset + 4 {
            return Err(PathError::BadHeader {
                file,
                detail: "tile-set table runs past the header".to_owned(),
            });
        }
        let count = i32_at(bytes, offset);
        if !(0..=16).contains(&count) {
            return Err(PathError::BadHeader {
                file,
                detail: format!("tile-set count {count} outside 0..=16"),
            });
        }
        offset += 4 + 4 * count as usize;
    }
    if bytes.len() < offset + 16 {
        return Err(PathError::BadHeader {
            file,
            detail: "header ends before Mx/My/ox/oy".to_owned(),
        });
    }
    let mx = i32_at(bytes, offset);
    let my = i32_at(bytes, offset + 4);
    let ox = f64::from(f32_at(bytes, offset + 8));
    let oy = f64::from(f32_at(bytes, offset + 12));
    if mx <= 0 || my <= 0 {
        return Err(PathError::BadHeader {
            file,
            detail: format!("degenerate extent {mx}x{my}"),
        });
    }
    Ok(W3eHeader {
        mx: mx as u32,
        my: my as u32,
        ox,
        oy,
        data: offset + 16,
    })
}

/// The map origin and tile extent from the `war3map.w3e` header.
pub fn read_w3e_origin(bytes: &[u8]) -> Result<(u32, u32, f64, f64), PathError> {
    let header = parse_w3e_header(bytes)?;
    Ok((header.mx, header.my, header.ox, header.oy))
}

/// One seven-byte `war3map.w3e` tilepoint.
///
/// Field layout from the public specification
/// (<https://867380699.github.io/blog/2019/05/09/W3X_Files_Format>, section `war3map.w3e`): a
/// `short` ground height, a `short` water level whose top bits are boundary flags, one byte holding
/// a four-bit flag nibble above a four-bit ground-texture index, one detail byte, and one byte
/// holding a four-bit cliff-texture index above a four-bit layer height. The raw fields are kept
/// as they sit in the file; the accessors name the parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TilePoint {
    /// Ground height raw short; `0x2000` is ground level 0.
    pub ground_height: i16,
    /// Water level raw short; the low 14 bits are the level, the top bits boundary flags.
    pub water_level_raw: u16,
    /// `0x10` ramp, `0x20` blight, `0x40` water, `0x80` boundary, low nibble ground texture.
    pub flags_and_ground: u8,
    /// Texture detail byte: the variation of the ground texture.
    pub detail: u8,
    /// High nibble cliff texture index, low nibble layer height.
    pub cliff_and_layer: u8,
}

impl TilePoint {
    /// The specification's ramp flag, documented as a ramp between two terrain layers.
    pub fn ramp(&self) -> bool {
        self.flags_and_ground & W3E_RAMP != 0
    }

    /// The specification's blight flag.
    pub fn blight(&self) -> bool {
        self.flags_and_ground & 0x20 != 0
    }

    /// The specification's water flag: a visual water surface, not a walkability bit.
    pub fn water(&self) -> bool {
        self.flags_and_ground & 0x40 != 0
    }

    /// The specification's second boundary flag.
    pub fn boundary(&self) -> bool {
        self.flags_and_ground & 0x80 != 0
    }

    /// Ground texture index into the file's ground tileset table.
    pub fn ground_texture(&self) -> u8 {
        self.flags_and_ground & 0x0F
    }

    /// Terrain layer height, the term that separates cliff terraces.
    pub fn layer(&self) -> u8 {
        self.cliff_and_layer & 0x0F
    }

    /// Cliff texture index into the file's cliff tileset table.
    pub fn cliff_texture(&self) -> u8 {
        self.cliff_and_layer >> 4
    }

    /// Water level with the boundary bits removed.
    pub fn water_level(&self) -> i16 {
        (self.water_level_raw & 0x3FFF) as i16
    }

    /// The height the World Editor shows, in world units:
    /// `(ground - 0x2000 + (layer - 2) * 0x0200) / 4`.
    pub fn height(&self) -> f64 {
        (f64::from(self.ground_height) - W3E_GROUND_LEVEL
            + (f64::from(self.layer()) - W3E_LAYER_ZERO) * W3E_LAYER_STEP)
            / W3E_HEIGHT_DIVISOR
    }
}

/// A parsed `war3map.w3e` tilepoint grid.
///
/// This is the terrain the map ships, read on demand. Nothing in [`PathGrid`] consults it: the
/// walk-ok grid is the pathing map, and the terrain fields carry no walkability the pathing map
/// lacks.
#[derive(Debug, Clone, PartialEq)]
pub struct W3eTerrain {
    /// Tilepoints per row (`Mx`).
    pub width: u32,
    /// Tilepoint rows (`My`).
    pub height: u32,
    pub ox: f64,
    pub oy: f64,
    pub points: Vec<TilePoint>,
}

impl W3eTerrain {
    /// One tilepoint by tile column and row, or `None` outside the grid.
    pub fn point(&self, col: u32, row: u32) -> Option<TilePoint> {
        if col >= self.width || row >= self.height {
            return None;
        }
        self.points
            .get(row as usize * self.width as usize + col as usize)
            .copied()
    }

    /// The tilepoint holding a world point, or `None` outside the map extent.
    pub fn point_of(&self, x: f64, y: f64) -> Option<TilePoint> {
        if !(x.is_finite() && y.is_finite()) {
            return None;
        }
        let col = (x - self.ox) / TILE_UNITS;
        let row = (y - self.oy) / TILE_UNITS;
        if col < 0.0 || row < 0.0 {
            return None;
        }
        self.point(col.floor() as u32, row.floor() as u32)
    }

    /// The tilepoint a pathing cell belongs to (four cells per tile edge).
    pub fn cell_point(&self, col: u32, row: u32) -> Option<TilePoint> {
        self.point(col / CELLS_PER_TILE, row / CELLS_PER_TILE)
    }
}

/// Parse `war3map.w3e` bytes into tilepoints, header included.
pub fn read_w3e(bytes: &[u8]) -> Result<W3eTerrain, PathError> {
    let header = parse_w3e_header(bytes)?;
    let count = header.mx as usize * header.my as usize;
    let needed = count * W3E_TILEPOINT_BYTES;
    let actual = bytes.len().saturating_sub(header.data);
    if actual < needed {
        return Err(PathError::BadHeader {
            file: W3E_FILE.to_owned(),
            detail: format!("carries {actual} of {needed} tilepoint bytes"),
        });
    }
    let mut points = Vec::with_capacity(count);
    for index in 0..count {
        let offset = header.data + index * W3E_TILEPOINT_BYTES;
        points.push(TilePoint {
            ground_height: i16::from_le_bytes([bytes[offset], bytes[offset + 1]]),
            water_level_raw: u16::from_le_bytes([bytes[offset + 2], bytes[offset + 3]]),
            flags_and_ground: bytes[offset + 4],
            detail: bytes[offset + 5],
            cliff_and_layer: bytes[offset + 6],
        });
    }
    Ok(W3eTerrain {
        width: header.mx,
        height: header.my,
        ox: header.ox,
        oy: header.oy,
        points,
    })
}

/// Read `war3map.w3e` from an unpacked map directory.
pub fn load_w3e(unpack: &Path) -> Result<W3eTerrain, PathError> {
    read_w3e(&read(&unpack.join(W3E_FILE))?)
}

impl PathGrid {
    /// Parse `war3map.wpm` bytes with an explicit origin.
    pub fn parse(wpm: &[u8], ox: f64, oy: f64) -> Result<Self, PathError> {
        let wpm_name = WPM_FILE.to_owned();
        if wpm.len() < WPM_HEADER_BYTES {
            return Err(PathError::Truncated {
                wpm: wpm_name,
                declared: WPM_HEADER_BYTES,
                actual: wpm.len(),
            });
        }
        if &wpm[0..4] != b"MP3W" {
            return Err(PathError::BadMagic {
                path: wpm_name,
                magic: String::from_utf8_lossy(&wpm[0..4]).into_owned(),
            });
        }
        let width = i32_at(wpm, 8);
        let height = i32_at(wpm, 12);
        if width <= 0 || height <= 0 {
            return Err(PathError::BadHeader {
                file: wpm_name,
                detail: format!("degenerate extent {width}x{height}"),
            });
        }
        let declared = width as usize * height as usize;
        let actual = wpm.len() - WPM_HEADER_BYTES;
        if actual < declared {
            return Err(PathError::Truncated {
                wpm: wpm_name,
                declared,
                actual,
            });
        }
        Ok(Self {
            width: width as u32,
            height: height as u32,
            ox,
            oy,
            flags: wpm[WPM_HEADER_BYTES..WPM_HEADER_BYTES + declared].to_vec(),
        })
    }

    /// Read both member files from an unpacked map directory.
    pub fn load(unpack: &Path) -> Result<Self, PathError> {
        let wpm = read(&unpack.join(WPM_FILE))?;
        let w3e = read(&unpack.join(W3E_FILE))?;
        let (_, _, ox, oy) = read_w3e_origin(&w3e)?;
        Self::parse(&wpm, ox, oy)
    }

    /// Cells in the grid.
    pub fn cells(&self) -> usize {
        self.flags.len()
    }

    /// The raw flag byte of one cell, or `None` when the index is outside the grid.
    pub fn flag(&self, col: u32, row: u32) -> Option<u8> {
        if col >= self.width || row >= self.height {
            return None;
        }
        self.flags
            .get(row as usize * self.width as usize + col as usize)
            .copied()
    }

    /// `wpm` bit `0x02` clear (`1=no walk`), so a walkable cell has that bit unset.
    pub fn walkable_cell(&self, col: u32, row: u32) -> bool {
        self.flag(col, row)
            .is_some_and(|flags| flags & NO_WALK == 0)
    }

    /// Cell column and row holding a world point. `None` outside the map extent.
    pub fn cell_of(&self, x: f64, y: f64) -> Option<(u32, u32)> {
        if !(x.is_finite() && y.is_finite()) {
            return None;
        }
        let col = (x - self.ox) / CELL_UNITS;
        let row = (y - self.oy) / CELL_UNITS;
        if col < 0.0 || row < 0.0 {
            return None;
        }
        let col = col.floor() as u32;
        let row = row.floor() as u32;
        if col >= self.width || row >= self.height {
            return None;
        }
        Some((col, row))
    }

    pub fn centre(&self, col: u32, row: u32) -> (f64, f64) {
        (
            self.ox + (f64::from(col) + 0.5) * CELL_UNITS,
            self.oy + (f64::from(row) + 0.5) * CELL_UNITS,
        )
    }

    pub fn walkable(&self, x: f64, y: f64) -> bool {
        match self.cell_of(x, y) {
            Some((col, row)) => self.walkable_cell(col, row),
            None => false,
        }
    }

    pub fn walkable_count(&self) -> usize {
        self.flags
            .iter()
            .filter(|flags| **flags & NO_WALK == 0)
            .count()
    }

    fn neighbours_with(&self, col: u32, row: u32, corner_safe: bool) -> Vec<(u32, u32)> {
        let mut out = Vec::with_capacity(8);
        for (dc, dr) in [
            (-1i32, 0i32),
            (0, -1),
            (1, 0),
            (0, 1),
            (-1, -1),
            (1, -1),
            (1, 1),
            (-1, 1),
        ] {
            let nc = col as i32 + dc;
            let nr = row as i32 + dr;
            if nc < 0 || nr < 0 {
                continue;
            }
            let (nc, nr) = (nc as u32, nr as u32);
            if !self.walkable_cell(nc, nr) {
                continue;
            }
            if corner_safe && dc != 0 && dr != 0 {
                // Both shared orthogonal neighbours must be walkable: otherwise the diagonal
                // squeezes through the single point where two blocked cells meet.
                let side_col = (col as i32 + dc) as u32;
                let side_row = (row as i32 + dr) as u32;
                if !self.walkable_cell(side_col, row) || !self.walkable_cell(col, side_row) {
                    continue;
                }
            }
            out.push((nc, nr));
        }
        out
    }

    /// The **shortest** cell chain between two cells, by world distance, in the neighbour order above.
    ///
    /// `corner_safe` is the only difference between the reachability probe and the walk: with it
    /// set, a diagonal step needs both shared orthogonal neighbours walkable.
    ///
    /// FOUNDATION checkpoint 51: this is an A* search over the grid's own metric - an orthogonal
    /// step costs [`STEP_COST`] and a diagonal one [`DIAGONAL_COST`], the octile distance a body
    /// walking cell centres actually covers - instead of the unweighted breadth-first sweep it was
    /// through checkpoint 50. The sweep found the chain with the fewest *steps*, which is not the
    /// shortest *walk*: a staircase of orthogonal steps and a diagonal shortcut count the same to
    /// it. The heuristic is the octile distance to the goal, so it never overestimates and the
    /// search still returns an optimal chain; integer costs keep the result exactly deterministic,
    /// and ties break on the cell index, i.e. scan order, as before.
    ///
    /// No claim is made about the engine's own search (`rust/notes/GATE_RESEARCH_20261117.md` §16):
    /// what this closes is the port's own measurement of "the shortest walk on `war3map.wpm`".
    fn search_cells(
        &self,
        start: (u32, u32),
        goal: (u32, u32),
        corner_safe: bool,
    ) -> Option<Vec<(u32, u32)>> {
        if start == goal {
            return Some(vec![start]);
        }
        let width = self.width as usize;
        let index = |cell: (u32, u32)| cell.1 as usize * width + cell.0 as usize;
        let heuristic = |cell: (u32, u32)| -> u64 {
            let dx = u64::from(cell.0.abs_diff(goal.0));
            let dy = u64::from(cell.1.abs_diff(goal.1));
            let (long, short) = if dx > dy { (dx, dy) } else { (dy, dx) };
            long * STEP_COST + short * (DIAGONAL_COST - STEP_COST)
        };
        let mut best: Vec<u64> = vec![u64::MAX; self.flags.len()];
        let mut previous: Vec<Option<u32>> = vec![None; self.flags.len()];
        let mut queue: BinaryHeap<Reverse<(u64, u64, u32)>> = BinaryHeap::new();
        best[index(start)] = 0;
        queue.push(Reverse((heuristic(start), 0, index(start) as u32)));
        while let Some(Reverse((_, cost, slot))) = queue.pop() {
            let slot = slot as usize;
            if cost > best[slot] {
                continue;
            }
            let cell = ((slot % width) as u32, (slot / width) as u32);
            if cell == goal {
                let mut chain = vec![cell];
                let mut cursor = cell;
                while let Some(prior) = previous[index(cursor)] {
                    let prior_cell = (prior % width as u32, prior / width as u32);
                    chain.push(prior_cell);
                    cursor = prior_cell;
                }
                chain.reverse();
                return Some(chain);
            }
            for next in self.neighbours_with(cell.0, cell.1, corner_safe) {
                let diagonal = next.0 != cell.0 && next.1 != cell.1;
                let candidate = cost + if diagonal { DIAGONAL_COST } else { STEP_COST };
                let slot_next = index(next);
                if candidate >= best[slot_next] {
                    continue;
                }
                best[slot_next] = candidate;
                previous[slot_next] = Some(slot as u32);
                queue.push(Reverse((candidate + heuristic(next), candidate, slot_next as u32)));
            }
        }
        None
    }

    /// Breadth-first shortest path in cells between two world points.
    ///
    /// Returns the cell chain inclusive of both ends, or `None` when either endpoint is off the
    /// grid or unwalkable, or when the destination is not connected to the source.
    pub fn path_cells(&self, from: (f64, f64), to: (f64, f64)) -> Option<Vec<(u32, u32)>> {
        let start = self.cell_of(from.0, from.1)?;
        let goal = self.cell_of(to.0, to.1)?;
        if !self.walkable_cell(start.0, start.1) || !self.walkable_cell(goal.0, goal.1) {
            return None;
        }
        self.search_cells(start, goal, false)
    }

    /// The corner-safe cell chain a body walks between two world points.
    ///
    /// Same contract as [`PathGrid::path_cells`] (inclusive ends, `None` off the grid, on an
    /// unwalkable cell or in another walk-ok component), but a diagonal step needs both shared
    /// orthogonal neighbours walkable, so the chain never slips through a blocked corner.
    pub fn walk_cells(&self, from: (f64, f64), to: (f64, f64)) -> Option<Vec<(u32, u32)>> {
        let start = self.cell_of(from.0, from.1)?;
        let goal = self.cell_of(to.0, to.1)?;
        if !self.walkable_cell(start.0, start.1) || !self.walkable_cell(goal.0, goal.1) {
            return None;
        }
        self.search_cells(start, goal, true)
    }

    /// The walk a body takes between two world points: its cell chain and the straightened polyline.
    ///
    /// `None` under the same conditions as [`PathGrid::walk_cells`]. The polyline starts at `from`
    /// and ends at `to` exactly, so a caller can hand it straight to `advance_along`, whose first
    /// point is the walker's current position.
    pub fn walk_route(&self, from: (f64, f64), to: (f64, f64)) -> Option<WalkRoute> {
        let cells = self.walk_cells(from, to)?;
        let points = self.straighten(from, to, &cells);
        Some(WalkRoute { cells, points })
    }

    /// World length of the walk between two points, or `None` when there is no walk.
    pub fn route_length(&self, from: (f64, f64), to: (f64, f64)) -> Option<f64> {
        self.walk_route(from, to).map(|route| route.length())
    }

    /// Collapse a cell chain into the corners a body actually turns at.
    ///
    /// From each anchor, the farthest cell within [`STRAIGHTEN_LOOKAHEAD`] whose centre is reachable
    /// by one straight walk becomes the next waypoint. Every emitted segment is therefore checked
    /// against the grid ([`PathGrid::line_walkable`]); the last waypoint is `to` itself.
    fn straighten(&self, from: (f64, f64), to: (f64, f64), cells: &[(u32, u32)]) -> Vec<(f64, f64)> {
        let mut points = vec![from];
        let mut at = 0usize;
        while at + 1 < cells.len() {
            let limit = (at + STRAIGHTEN_LOOKAHEAD).min(cells.len() - 1);
            let mut reach = at + 1;
            for next in (at + 1..=limit).rev() {
                if self.line_walkable(cells[at], cells[next]) {
                    reach = next;
                    break;
                }
            }
            let point = if reach + 1 == cells.len() {
                to
            } else {
                self.centre(cells[reach].0, cells[reach].1)
            };
            if points.last() != Some(&point) {
                points.push(point);
            }
            at = reach;
        }
        if points.last() != Some(&to) {
            points.push(to);
        }
        points
    }

    /// `true` when a straight world segment from cell `a`'s centre to cell `b`'s centre crosses only
    /// walkable cells.
    ///
    /// The crossed cells are the exact supercover of the segment: every cell it enters, and - where
    /// it passes exactly through a shared corner - the two side cells that meet there.
    pub fn line_walkable(&self, a: (u32, u32), b: (u32, u32)) -> bool {
        supercover_cells(a, b).into_iter().all(|(col, row)| {
            col >= 0
                && row >= 0
                && self.walkable_cell(col as u32, row as u32)
        })
    }

    /// Total world distance along a cell chain, counting each step's real cell-centre separation.
    pub fn path_length(&self, chain: &[(u32, u32)]) -> f64 {
        chain
            .windows(2)
            .map(|pair| {
                let (a, b) = (
                    self.centre(pair[0].0, pair[0].1),
                    self.centre(pair[1].0, pair[1].1),
                );
                ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
            })
            .sum()
    }
}

/// The walk a routed order takes over the map's walk grid.
///
/// The chain is the search's answer; the polyline is that chain with every straight-visible
/// shortcut taken. Both are this simulator's deterministic choice over the map's walk-ok flags.
#[derive(Debug, Clone, PartialEq)]
pub struct WalkRoute {
    /// Cells the walk passes through, `from`'s cell first and `to`'s cell last.
    pub cells: Vec<(u32, u32)>,
    /// World waypoints: `from` first, then the corners the walk turns at, then `to`.
    pub points: Vec<(f64, f64)>,
}

impl WalkRoute {
    /// Total world length of the straightened walk.
    pub fn length(&self) -> f64 {
        self.points
            .windows(2)
            .map(|pair| {
                ((pair[0].0 - pair[1].0).powi(2) + (pair[0].1 - pair[1].1).powi(2)).sqrt()
            })
            .sum()
    }
}

/// Every grid cell a straight segment between two cell centres touches, corners included.
///
/// Walked cell by cell: each step advances the column, the row, or both, and a step that advances
/// both means the segment passed exactly through the corner shared by four cells, so the two side
/// cells are touched as well. Returned as `i64` because the side cells can fall one outside the
/// grid at its edge, and the caller rejects those.
fn supercover_cells(a: (u32, u32), b: (u32, u32)) -> Vec<(i64, i64)> {
    let (x0, y0) = (i64::from(a.0), i64::from(a.1));
    let (x1, y1) = (i64::from(b.0), i64::from(b.1));
    let (dx, dy) = (x1 - x0, y1 - y0);
    let (nx, ny) = (dx.abs(), dy.abs());
    let (sx, sy) = (dx.signum(), dy.signum());
    let mut out = Vec::with_capacity((nx + ny) as usize + 1);
    let (mut x, mut y) = (x0, y0);
    out.push((x, y));
    let (mut ix, mut iy) = (0i64, 0i64);
    while ix < nx || iy < ny {
        let decision = (1 + 2 * ix) * ny - (1 + 2 * iy) * nx;
        if decision == 0 {
            x += sx;
            y += sy;
            out.push((x, y));
            out.push((x - sx, y));
            out.push((x, y - sy));
            ix += 1;
            iy += 1;
        } else if decision < 0 {
            x += sx;
            out.push((x, y));
            ix += 1;
        } else {
            y += sy;
            out.push((x, y));
            iy += 1;
        }
    }
    out
}

/// The citations this module's rules carry.
pub fn cites() -> Vec<Cite> {
    vec![
        Cite::new(
            W3E_FILE,
            0,
            "W3E! then tileset tables then Mx, My, float ox, float oy",
        ),
        Cite::new(
            W3E_FILE,
            0,
            "then Mx*My tilepoints of 7 bytes: short ground, short water, 4bit flags + 4bit ground, detail, 4bit cliff + 4bit layer",
        ),
        Cite::new(
            WPM_FILE,
            0,
            "MP3W then int version, int width, int height, width*height flag bytes",
        ),
    ]
}
