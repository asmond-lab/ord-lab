use or_ordr_core::pathing::{load_w3e, PathGrid};
use or_ordr_core::unit::{advance_positions, Attacker};
use std::path::PathBuf;

fn unpack() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../waves/ordr-2331-rules/unpack")
}

/// A minimal attacker; only `position` matters to [`advance_positions`].
fn unit_at(x: f64, y: f64) -> Attacker {
    Attacker::new("h001", 1, 1, 1, 1.0, 1.0).with_position((x, y))
}

/// Both units walk the **same** waypoint list from **their own** station: after a bent polyline
/// they sit at different points, each one exactly `speed * dt` of travel further along it.
#[test]
fn two_units_at_different_positions_walk_the_same_polyline() {
    let points = [(0.0, 0.0), (0.0, 10.0), (30.0, 10.0)];
    let mut units = [unit_at(0.0, 0.0), unit_at(0.0, 5.0)];

    let rest = advance_positions(&mut units, &points, 25.0, 1.0);

    // The first unit spends 10 on the first leg and 15 of the 30-unit second leg.
    assert_eq!(units[0].position, (15.0, 10.0));
    // The second already stands 5 up the first leg, so it spends only 5 there and 20 on the
    // second leg. Same path, different station, different arrival point.
    assert_eq!(units[1].position, (20.0, 10.0));
    assert_ne!(units[0].position, units[1].position);

    // Both stay on the polyline itself (x = 0 then y = 10), never off it.
    for unit in &units {
        assert!(unit.position == (unit.position.0, 10.0) || unit.position.0 == 0.0);
    }

    // The army-wide polyline is still measured from the order's own anchor (`points[0]`), so the
    // caller's order bookkeeping does not depend on which unit is ahead.
    assert_eq!(rest, vec![(15.0, 10.0), (30.0, 10.0)]);
}

/// `speed == 0.0` (a unit that cannot move, the `umvs = 0` case) never changes a station, and a
/// zero-length tick cannot either.
#[test]
fn a_zero_speed_unit_does_not_move() {
    let points = [(0.0, 0.0), (100.0, 0.0)];
    let before = [unit_at(0.0, 0.0), unit_at(40.0, 0.0)];
    let mut units = before.clone();

    let rest = advance_positions(&mut units, &points, 0.0, 5.0);
    assert_eq!(units[0].position, before[0].position);
    assert_eq!(units[1].position, before[1].position);
    assert_eq!(rest, points.to_vec(), "no travel means no shrunk polyline");

    let mut units = before.clone();
    let rest = advance_positions(&mut units, &points, 320.0, 0.0);
    assert_eq!(units[0].position, before[0].position);
    assert_eq!(units[1].position, before[1].position);
    assert_eq!(rest, points.to_vec());

    // An order with no polyline cannot move anything either (and must not panic on `points[0]`).
    let mut units = before.clone();
    assert!(advance_positions(&mut units, &[], 320.0, 1.0).is_empty());
    assert_eq!(units[0].position, before[0].position);
    assert_eq!(units[1].position, before[1].position);
}

/// The returned remaining polyline shrinks monotonically and ends as the single destination point,
/// at which time every unit that had a finite walk stands there too.
#[test]
fn the_remaining_polyline_shrinks_until_the_order_completes() {
    let points = [(0.0, 0.0), (0.0, 100.0), (100.0, 100.0)];
    let mut units = [unit_at(0.0, 0.0), unit_at(0.0, 60.0)];

    let mut rest = advance_positions(&mut units, &points, 30.0, 1.0);
    assert_eq!(rest.len(), 3, "10% into the first leg: nothing reached yet");
    let mut shrinks = 0usize;
    let mut ticks = 1usize;
    while rest.len() > 1 {
        let previous = rest.len();
        rest = advance_positions(&mut units, &rest, 30.0, 1.0);
        assert!(
            rest.len() <= previous,
            "the polyline must never grow: {previous} -> {}",
            rest.len()
        );
        shrinks += usize::from(rest.len() < previous);
        ticks += 1;
        assert!(ticks < 1_000, "a 200-unit walk must finish, rest={rest:?}");
    }
    assert_eq!(rest, vec![(100.0, 100.0)]);
    assert_eq!(
        shrinks, 2,
        "one shrink per waypoint reached (two waypoints)"
    );
    assert_eq!(units[0].position, (100.0, 100.0));
    assert_eq!(units[1].position, (100.0, 100.0));
}

#[test]
fn the_grid_matches_the_measured_census() {
    let grid = PathGrid::load(&unpack()).expect("wpm and w3e must parse");
    assert_eq!(grid.width, 768);
    assert_eq!(grid.height, 768);
    assert_eq!(grid.cells(), 589_824);
    assert_eq!(grid.walkable_count(), 114_332);
    assert_eq!(grid.ox, -12_800.0);
    assert_eq!(grid.oy, -13_312.0);
}

#[test]
fn the_six_observed_flag_values_are_the_documented_ones() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    let mut counts = std::collections::BTreeMap::new();
    for flags in &grid.flags {
        *counts.entry(*flags).or_insert(0usize) += 1;
    }
    let observed: Vec<(u8, usize)> = counts.into_iter().collect();
    assert_eq!(
        observed,
        vec![
            (0x08, 52_416),
            (0x0A, 205_396),
            (0x40, 28_992),
            (0x48, 32_924),
            (0xCA, 13_120),
            (0xCE, 256_976),
        ]
    );
}

#[test]
fn only_the_no_walk_bit_decides_walkability() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    for (col, row) in [(0u32, 0u32), (400, 416), (100, 100), (700, 700)] {
        let flags = grid.flag(col, row).expect("inside the grid");
        assert_eq!(
            grid.walkable_cell(col, row),
            flags & 0x02 == 0,
            "cell ({col},{row}) flag {flags:#04x}"
        );
    }
    let build_only = |flags: u8| flags & 0x08 != 0 && flags & 0x02 == 0;
    assert!(grid.flags.iter().any(|flags| build_only(*flags)));
}

#[test]
fn cell_zero_maps_to_the_map_origin_and_centre_returns_the_middle() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    assert_eq!(grid.cell_of(-12_800.0, -13_312.0), Some((0, 0)));
    assert_eq!(grid.cell_of(0.0, 0.0), Some((400, 416)));
    let (cx, cy) = grid.centre(0, 0);
    assert_eq!(cx, -12_800.0 + 16.0);
    assert_eq!(cy, -13_312.0 + 16.0);
    assert_eq!(grid.cell_of(cx, cy), Some((0, 0)));
}

#[test]
fn a_point_outside_the_extent_is_rejected() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    assert_eq!(grid.cell_of(-99_999.0, 0.0), None);
    assert_eq!(grid.cell_of(0.0, 99_999.0), None);
    assert_eq!(grid.cell_of(f64::NAN, 0.0), None);
    assert!(!grid.walkable(-99_999.0, 0.0));
}

#[test]
fn a_path_between_two_walkable_points_is_connected_and_ordered() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    let mut found = None;
    for row in (100..700).step_by(37) {
        for col in (100..700).step_by(37) {
            if !grid.walkable_cell(col, row) {
                continue;
            }
            for (dcol, drow) in [(40u32, 40u32), (90, 20), (20, 90)] {
                let (tc, tr) = (col + dcol, row + drow);
                if tc >= grid.width || tr >= grid.height || !grid.walkable_cell(tc, tr) {
                    continue;
                }
                let a = grid.centre(col, row);
                let b = grid.centre(tc, tr);
                if let Some(chain) = grid.path_cells(a, b) {
                    assert_eq!(chain.first(), Some(&(col, row)));
                    assert_eq!(chain.last(), Some(&(tc, tr)));
                    for pair in chain.windows(2) {
                        let (c0, r0) = pair[0];
                        let (c1, r1) = pair[1];
                        assert!(c0.abs_diff(c1) <= 1 && r0.abs_diff(r1) <= 1);
                        assert!(grid.walkable_cell(c1, r1));
                    }
                    let length = grid.path_length(&chain);
                    assert!(length > 0.0);
                    found = Some(chain.len());
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        if found.is_some() {
            break;
        }
    }
    assert!(found.is_some(), "no connected pair found in the sample");
}

#[test]
fn an_unwalkable_destination_has_no_path() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    let mut blocked = None;
    for row in (0..768).step_by(3) {
        for col in (0..768).step_by(3) {
            if !grid.walkable_cell(col, row) {
                blocked = Some((col, row));
                break;
            }
        }
        if blocked.is_some() {
            break;
        }
    }
    let (col, row) = blocked.expect("the map has unwalkable cells");
    let start = grid.centre(400, 416);
    if grid.walkable_cell(400, 416) {
        assert_eq!(grid.path_cells(start, grid.centre(col, row)), None);
    }
}

#[test]
fn a_rejected_wpm_never_looks_like_a_grid() {
    let bad_magic = b"NOPE\x00\x00\x00\x00\x01\x00\x00\x00\x01\x00\x00\x00".to_vec();
    assert!(PathGrid::parse(&bad_magic, 0.0, 0.0).is_err());
    let short = b"MP3W\x00\x00\x00\x00\x02\x00\x00\x00\x02\x00\x00\x00\x00".to_vec();
    assert!(PathGrid::parse(&short, 0.0, 0.0).is_err());
    let mut good = b"MP3W\x00\x00\x00\x00\x02\x00\x00\x00\x02\x00\x00\x00".to_vec();
    good.extend_from_slice(&[0x40, 0x02, 0x02, 0x40]);
    let grid = PathGrid::parse(&good, 0.0, 0.0).expect("two-by-two grid");
    assert_eq!(grid.cells(), 4);
    assert_eq!(grid.walkable_count(), 2);
}

#[test]
fn the_lane_can_walk_to_the_story_entry_but_not_to_the_exit() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    let lane = (-4992.0, 3456.0);
    let entry = (-3232.0, 4992.0);
    let exit = (-6768.0, -5072.0);

    let chain = grid
        .path_cells(lane, entry)
        .expect("Sc :81290 is walkable-reachable from the lane rect lc :81286");
    assert_eq!(chain.len(), 69);
    assert!((grid.path_length(&chain) - 2_639.9).abs() < 1.0);

    assert_eq!(
        grid.path_cells(lane, exit),
        None,
        "Oc :81295 sits in another walk-ok component, so the return leg needs terrain traversal"
    );
}

/// The four legs quoted by the `move_stop` and `story_portal` residuals, measured independently on
/// the map's own walk-ok grid. Rect centres: `lc` (-4992, 3456) :81242, `Sc` (-3232, 4992) :81290,
/// `hc` (-6496, -3808) :81294, `Oc` (-6768, -5072) :81295.
#[test]
fn the_four_measured_legs_are_the_grid_numbers() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    let lc = (-4992.0, 3456.0);
    let sc = (-3232.0, 4992.0);
    let hc = (-6496.0, -3808.0);
    let oc = (-6768.0, -5072.0);

    let forward = grid.path_cells(lc, sc).expect("lc -> Sc walks");
    assert_eq!(forward.len(), 69, "lc -> Sc cell chain");
    assert!(
        (grid.path_length(&forward) - 2_639.9).abs() < 0.1,
        "lc -> Sc length {}",
        grid.path_length(&forward)
    );

    let story = grid.path_cells(hc, oc).expect("hc -> Oc walks");
    assert_eq!(story.len(), 41, "hc -> Oc cell chain");
    assert!(
        (grid.path_length(&story) - 1_399.3).abs() < 0.1,
        "hc -> Oc length {}",
        grid.path_length(&story)
    );

    assert_eq!(
        grid.path_cells(sc, hc),
        None,
        "Sc :81290 and hc :81294 are in different walk-ok components"
    );
    assert_eq!(
        grid.path_cells(oc, lc),
        None,
        "Oc :81295 and the lane rect lc :81242 are in different walk-ok components"
    );
}

/// 4-connected labelling of the walk-ok cells, done here so it is independent of the search
/// under test.
fn components(grid: &PathGrid) -> (Vec<usize>, Vec<i32>) {
    let (width, height) = (grid.width as i32, grid.height as i32);
    let mut labels = vec![-1i32; grid.cells()];
    let mut sizes = Vec::new();
    for start in 0..grid.cells() {
        let (col, row) = (start as u32 % grid.width, start as u32 / grid.width);
        if labels[start] >= 0 || !grid.walkable_cell(col, row) {
            continue;
        }
        let id = sizes.len() as i32;
        labels[start] = id;
        let mut stack = vec![(col as i32, row as i32)];
        let mut size = 0usize;
        while let Some((col, row)) = stack.pop() {
            size += 1;
            for (dc, dr) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let (nc, nr) = (col + dc, row + dr);
                if nc < 0 || nr < 0 || nc >= width || nr >= height {
                    continue;
                }
                let index = (nr * width + nc) as usize;
                if labels[index] >= 0 || !grid.walkable_cell(nc as u32, nr as u32) {
                    continue;
                }
                labels[index] = id;
                stack.push((nc, nr));
            }
        }
        sizes.push(size);
    }
    (sizes, labels)
}

/// The walk-ok census behind the `move_stop` and `story_portal` residuals: 98 4-connected
/// components, four of them exactly 7,948 cells (the four lanes), and the two legs that break sit
/// in different components.
#[test]
fn the_walk_ok_cells_form_98_components_and_four_lanes_of_7948() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    let (sizes, labels) = components(&grid);
    assert_eq!(sizes.len(), 98, "4-connected walk-ok components");
    assert_eq!(sizes.iter().sum::<usize>(), 114_332);
    let mut ranked = sizes.clone();
    ranked.sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(
        ranked[..4],
        [7_948; 4],
        "the four lanes are four equal components"
    );
    let component = |x: f64, y: f64| {
        let (col, row) = grid.cell_of(x, y).expect("inside the grid");
        labels[row as usize * grid.width as usize + col as usize]
    };
    let lc = component(-4992.0, 3456.0);
    let sc = component(-3232.0, 4992.0);
    let hc = component(-6496.0, -3808.0);
    let oc = component(-6768.0, -5072.0);
    assert!(lc >= 0 && hc >= 0, "both legs start on walk-ok cells");
    assert_eq!(lc, sc, "lc :81242 and Sc :81290 share a lane component");
    assert_eq!(hc, oc, "hc :81294 and Oc :81295 share a component");
    assert_ne!(
        lc, hc,
        "the two story legs sit in different walk-ok components"
    );
    assert_eq!(sizes[lc as usize], 7_948);
    assert_eq!(sizes[hc as usize], 5_744);
}

/// Every field the map's `war3map.w3e` actually carries, counted over all 37,249 tilepoints. The
/// ramp count is the whole answer to the broken legs: the map has no ramp tilepoint, so no terrain
/// rule can join the components that the walk-ok grid separates.
#[test]
fn the_w3e_tilepoints_carry_heights_layers_and_no_ramp() {
    let terrain = load_w3e(&unpack()).expect("w3e");
    assert_eq!((terrain.width, terrain.height), (193, 193));
    assert_eq!(terrain.points.len(), 37_249);
    let mut flags = std::collections::BTreeMap::new();
    let mut layers = std::collections::BTreeMap::new();
    let mut ramps = 0usize;
    let mut boundary_one = 0usize;
    let (mut lowest, mut highest) = (f64::INFINITY, f64::NEG_INFINITY);
    for point in &terrain.points {
        *flags.entry(point.flags_and_ground >> 4).or_insert(0usize) += 1;
        *layers.entry(point.layer()).or_insert(0usize) += 1;
        ramps += usize::from(point.ramp());
        boundary_one += usize::from(point.water_level_raw & 0x4000 != 0);
        lowest = lowest.min(point.height());
        highest = highest.max(point.height());
    }
    assert_eq!(
        flags.into_iter().collect::<Vec<_>>(),
        vec![(0, 2_687), (4, 30_331), (12, 4_231)]
    );
    assert_eq!(
        layers.into_iter().collect::<Vec<_>>(),
        vec![(0, 32_013), (1, 3_680), (2, 1_556)]
    );
    assert_eq!(ramps, 0, "the map has no ramp tilepoint at all");
    assert_eq!(boundary_one, 16_030, "0x4000 edge flag in the water level");
    assert_eq!(
        (lowest, highest),
        (-256.0, 9.5),
        "terrain height range in world units"
    );
}

/// The decoded tilepoint under each measured leg endpoint. These pin the real file values, not a
/// remembered layout: changing the tile decode silently fails here.
#[test]
fn the_leg_endpoints_sit_on_the_measured_tilepoints() {
    let terrain = load_w3e(&unpack()).expect("w3e");
    // world point, tilepoint (col, row), ground height, layer, ground texture, height
    let cases = [
        (
            (-4992.0, 3456.0),
            (61u32, 131u32),
            8_192i16,
            1u8,
            5u8,
            -128.0,
        ),
        ((-3232.0, 4992.0), (74, 143), 8_261, 1, 7, -110.75),
        ((-6496.0, -3808.0), (49, 74), 8_928, 0, 4, -72.0),
        ((-6768.0, -5072.0), (47, 64), 9_114, 0, 4, -25.5),
    ];
    for ((x, y), (col, row), ground, layer, texture, height) in cases {
        let point = terrain.point_of(x, y).expect("inside the terrain");
        assert_eq!(
            terrain.point(col, row),
            Some(point),
            "tilepoint lookup of ({x}, {y})"
        );
        assert_eq!(point.ground_height, ground, "({col},{row}) ground height");
        assert_eq!(point.water_level(), 8_192, "({col},{row}) water level");
        assert_eq!(point.layer(), layer, "({col},{row}) layer");
        assert_eq!(point.ground_texture(), texture, "({col},{row}) texture");
        assert_eq!(point.height(), height, "({col},{row}) height");
        assert!(!point.ramp(), "({col},{row}) is not a ramp");
    }
}

/// The separator between the disconnected legs is a two-layer cliff, and neither side is a ramp:
/// the pathing map marks it `0xCA` and the terrain file steps 256 world units across it.
#[test]
fn the_components_are_separated_by_ramp_free_two_layer_cliffs() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    let terrain = load_w3e(&unpack()).expect("w3e");
    // Cell column 213 crosses both cliff faces above the lane component (rows 504..603).
    for row in [342u32, 502] {
        assert_eq!(
            grid.flag(213, row),
            Some(0xCA),
            "wpm cliff edge at row {row}"
        );
        assert!(!grid.walkable_cell(213, row));
        assert!(grid.walkable_cell(213, row + 2), "terrace above row {row}");
        let low = terrain.cell_point(213, row).expect("tilepoint");
        let high = terrain.cell_point(213, row + 2).expect("tilepoint");
        assert_eq!((low.layer(), low.height()), (0, -256.0));
        assert_eq!((high.layer(), high.height()), (2, 0.0));
        assert!(!low.ramp() && !high.ramp());
        assert_eq!(high.height() - low.height(), 2.0 * 128.0);
    }
}

#[test]
fn hidden_target_life_matches_the_map_object_data() {
    use or_ordr_core::episode::HIDDEN_TARGETS;
    let unpack = unpack();
    let table =
        or_ordr_core::objects::parse_w3u(&std::fs::read(unpack.join("war3map.w3u")).expect("w3u"))
            .expect("w3u parses");

    let cited = [
        ("creep1", "n00E"),
        ("creep2", "n00F"),
        ("creep3", "n00G"),
        ("seaking", "o02N"),
        ("bell", "o01N"),
        ("alabasta", "n002"),
        ("dressrosa", "n00C"),
        ("admiral", "o02R"),
    ];
    for (name, raw) in cited {
        let want = HIDDEN_TARGETS
            .iter()
            .find(|(target, _, _, _, _)| *target == name)
            .map(|(_, hp, _, _, _)| *hp)
            .expect("target is in the table");
        let actual = table
            .int_field(raw, "uhpm")
            .unwrap_or_else(|| panic!("{raw} must carry uhpm"));
        assert_eq!(
            actual as f64, want,
            "{name} life must equal {raw}.uhpm from war3map.w3u"
        );
    }
}
