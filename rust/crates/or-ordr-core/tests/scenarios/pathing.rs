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

/// The walk a body actually takes between two map points, measured on the map's own walk grid.
///
/// Rect centres: `Dc` (-4960, 5632) :81241 `set Dc=Rect(-5024.,5600.,-4896.,5664.)`, `lc`
/// (-4992, 3456) :81242, `Sc` (-3232, 4992) :81290, the start location (-3776, 4480)
/// :84095 `call DefineStartLocation(0,-3776.,4480.)`, `jc` (-7088, -4784) :81286 and `Oc`
/// (-6768, -5072) :81295.
///
/// The first three are the autonomous mask's order points, so their walk is what an
/// `attack`/`patrol`/`smart` token pays. `lc`->`Sc` and `jc`->`Oc` are the two walked legs of the
/// story route. Each is longer than its chord exactly where the chord would cross `no walk` cells.
#[test]
fn the_routed_walk_is_the_grid_corridor() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    let cases = [
        // from, to, chord (cited rect-centre distance), walked length, corner count
        ((-4992.0, 3456.0), (-3232.0, 4992.0), 2_336.0, 2_491.830_534_972_896, 1usize),
        ((-7088.0, -4784.0), (-6768.0, -5072.0), 430.515_969_506_358_7, 430.515_969_506_359, 0),
        ((-4960.0, 5632.0), (-3776.0, 4480.0), 1_652.0, 1_873.472_748_770_498, 1),
        ((-4960.0, 5632.0), (-4992.0, 3456.0), 2_176.2, 2_183.852_318_837_717, 1),
    ];
    for (from, to, chord, walked, corners) in cases {
        let route = grid.walk_route(from, to).expect("both ends are walk-ok cells");
        assert_eq!(route.points.first(), Some(&from), "ends at the order's own station");
        assert_eq!(route.points.last(), Some(&to), "ends exactly on the destination");
        assert_eq!(route.points.len(), corners + 2, "one point per corner");
        assert!(
            (route.length() - walked).abs() < 1e-9,
            "walked {:.6} not {walked}",
            route.length()
        );
        assert!(route.length() >= chord, "a corridor walk is never shorter than its chord");
        assert_eq!(route.cells.first(), Some(&grid.cell_of(from.0, from.1).unwrap()));
        assert_eq!(route.cells.last(), Some(&grid.cell_of(to.0, to.1).unwrap()));

        // Independent of `PathGrid::line_walkable`: walk the emitted polyline in 2-unit steps and
        // require every sampled point to sit on a walk-ok cell.
        for pair in route.points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let length = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
            let steps = (length / 2.0).ceil() as usize;
            for step in 0..=steps {
                let t = step as f64 / steps as f64;
                let x = a.0 + (b.0 - a.0) * t;
                let y = a.1 + (b.1 - a.1) * t;
                assert!(
                    grid.walkable(x, y),
                    "({x}, {y}) on the walked segment {a:?}->{b:?} is not walk-ok"
                );
            }
        }
    }

    // The detour is the point: `Dc` to the start location is 13.4% longer walked than straight, and
    // `lc`->`Sc` 6.7% longer. A regression that silently returns the chord fails on the lengths.
    let start = grid.walk_route((-4960.0, 5632.0), (-3776.0, 4480.0)).unwrap();
    assert!(start.length() / 1_652.0 > 1.13);
    let story = grid.walk_route((-4992.0, 3456.0), (-3232.0, 4992.0)).unwrap();
    assert!(story.length() / 2_336.0 > 1.06);
}

/// A diagonal step between two walkable cells whose shared orthogonal neighbours are both blocked
/// passes through the single point where the two blockers meet, so no body with a radius can take
/// it. The reachability probe still reports the pair as connected (its numbers are the census this
/// module documents); the walk refuses.
#[test]
fn a_walk_never_cuts_a_blocked_corner() {
    // A 4x4 grid of `0xCE` (no walk) with only (1,1) and (2,2) walkable: a single diagonal gap.
    let mut wpm = b"MP3W\x00\x00\x00\x00\x04\x00\x00\x00\x04\x00\x00\x00".to_vec();
    let mut flags = [0xCEu8; 16];
    flags[1 * 4 + 1] = 0x40;
    flags[2 * 4 + 2] = 0x40;
    wpm.extend_from_slice(&flags);
    let grid = PathGrid::parse(&wpm, 0.0, 0.0).expect("4x4 grid");
    let a = grid.centre(1, 1);
    let b = grid.centre(2, 2);

    assert_eq!(
        grid.path_cells(a, b).map(|chain| chain.len()),
        Some(2),
        "the probe treats a diagonal neighbour as reachable"
    );
    assert_eq!(grid.walk_cells(a, b), None, "the walk refuses the corner");
    assert_eq!(grid.walk_route(a, b), None);

    // Open the two shared orthogonal neighbours and the same diagonal becomes walkable.
    let mut open = flags;
    open[1 * 4 + 2] = 0x40; // (2,1): east of the first cell
    open[2 * 4 + 1] = 0x40; // (1,2): north of the second
    let mut wpm = b"MP3W\x00\x00\x00\x00\x04\x00\x00\x00\x04\x00\x00\x00".to_vec();
    wpm.extend_from_slice(&open);
    let grid = PathGrid::parse(&wpm, 0.0, 0.0).expect("4x4 grid");
    let route = grid.walk_route(a, b).expect("the corner is open");
    assert_eq!(route.cells, vec![(1, 1), (2, 2)]);
    assert_eq!(route.points, vec![a, b]);
    assert!((route.length() - 32.0 * 2f64.sqrt()).abs() < 1e-12);
}

/// A straight segment that grazes a blocked cell's corner touches it, so the shortest walk around a
/// wall has to clear the corner by a full cell. Grid 5x4, wall column 2 for rows 0..=2, open row 3:
/// `(1,1)` to `(3,1)` is a 64-unit chord through the wall and a detour through row 3 walked.
#[test]
fn the_straightening_goes_around_a_wall() {
    let mut wpm = b"MP3W\x00\x00\x00\x00\x05\x00\x00\x00\x04\x00\x00\x00".to_vec();
    let mut flags = [0x40u8; 20];
    for row in 0..3 {
        flags[row * 5 + 2] = 0xCE;
    }
    wpm.extend_from_slice(&flags);
    let grid = PathGrid::parse(&wpm, 0.0, 0.0).expect("5x4 grid");
    let from = grid.centre(1, 1);
    let to = grid.centre(3, 1);

    assert_eq!(
        grid.path_cells(from, to).map(|chain| chain.len()),
        Some(5),
        "the probe leaves through row 3"
    );
    let route = grid.walk_route(from, to).expect("row 3 walks around the wall");
    assert_eq!(route.cells.first(), Some(&(1, 1)));
    assert_eq!(route.cells.last(), Some(&(3, 1)));
    assert!(
        route.points.iter().any(|point| point.1 >= 3.0 * 32.0),
        "the walk passes through row 3, the only open row: {:?}",
        route.points
    );
    // The chord is 64 units; going around the wall costs at least one more cell of travel.
    assert!(route.length() > 96.0, "walked {:.3}", route.length());
}

/// The autonomous mask offers `attack`/`patrol`/`smart` on four world points; every one of them must
/// share one walk-ok component, or the token would fall back to a chord through the map's cliffs.
#[test]
fn every_army_order_point_is_in_one_walk_component() {
    use or_ordr_core::env::ARMY_ORDER_POINTS;
    let grid = PathGrid::load(&unpack()).expect("wpm");
    for (index, from) in ARMY_ORDER_POINTS.iter().enumerate() {
        assert!(grid.walkable(from.0, from.1), "order point {index} is walk-ok");
        for to in ARMY_ORDER_POINTS.iter().skip(index + 1) {
            assert!(
                grid.walk_route(*from, *to).is_some(),
                "order points {from:?} and {to:?} must be mutually routable"
            );
        }
    }
    // The story exit `Oc` and the exit region `hc` are in the other component, which is why the mask
    // does not offer them (`the_lane_can_walk_to_the_story_entry_but_not_to_the_exit`).
    for target in [(-6768.0, -5072.0), (-6496.0, -3808.0)] {
        assert_eq!(
            grid.walk_route(ARMY_ORDER_POINTS[0], target),
            None,
            "{target:?} is beyond the lane component"
        );
    }
}

/// The lane ring the combat model walks (`episode::combat::loop_segments`, `pos_at`) lies on walk-ok
/// cells for all four legs, so its straight chords never cross a cliff: rect centres `Dc`
/// (-4960, 5632) :81241 `set Dc=Rect(-5024.,5600.,-4896.,5664.)`, `lc` (-4992, 3456) :81242,
/// `ac` (-2560, 3456) :81243 `set ac=Rect(-2592.,3424.,-2528.,3488.)` and `Vc` (-2560, 5632)
/// :81244 `set Vc=Rect(-2592.,5600.,-2528.,5664.)`.
///
/// What stays an approximation is the ring's *shape* - the engine lets the lane bodies walk the map's
/// own creep path, which no member file states - not its walkability.
#[test]
fn the_lane_loop_lies_on_walk_ok_cells() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    let dc = (-4960.0, 5632.0);
    let lc = (-4992.0, 3456.0);
    let ac = (-2560.0, 3456.0);
    let vc = (-2560.0, 5632.0);
    for (from, to) in [(dc, lc), (lc, ac), (ac, vc), (vc, dc)] {
        let (fx, fy, tx, ty): (f64, f64, f64, f64) = (from.0, from.1, to.0, to.1);
        let length = ((fx - tx).powi(2) + (fy - ty).powi(2)).sqrt();
        let steps = (length / 2.0).ceil() as usize;
        for step in 0..=steps {
            let t = step as f64 / steps as f64;
            let x = fx + (tx - fx) * t;
            let y = fy + (ty - fy) * t;
            assert!(grid.walkable(x, y), "({x}, {y}) on {from:?}->{to:?} is not walk-ok");
        }
        // The grid route for the same leg is the chord up to the cell quantisation the search works
        // in (a straight walkable leg still snaps through cell centres), i.e. no detour at all.
        let route = grid.walk_route(from, to).expect("both ends are walk-ok");
        assert!(
            route.length() <= length * 1.02,
            "leg {from:?}->{to:?}: walked {:.4} against the chord {length:.4}",
            route.length()
        );
    }
}

/// Why the walk matters: the straight chord between the story entry and the lane hold crosses 17
/// cells the map marks `no walk` (all `0x0A` deep water), and `Dc`->start crosses 16. The routed
/// walk crosses none.
#[test]
fn the_order_chords_cross_water_the_walk_goes_around() {
    let grid = PathGrid::load(&unpack()).expect("wpm");
    let blocked_on_chord = |from: (f64, f64), to: (f64, f64)| {
        let (fx, fy, tx, ty) = (from.0, from.1, to.0, to.1);
        let steps = (((fx - tx).powi(2) + (fy - ty).powi(2)).sqrt()).ceil() as usize;
        let mut blocked: std::collections::BTreeSet<u8> = std::collections::BTreeSet::new();
        for step in 0..=steps {
            let t = step as f64 / steps as f64;
            let (x, y) = (fx + (tx - fx) * t, fy + (ty - fy) * t);
            if !grid.walkable(x, y) {
                if let Some((col, row)) = grid.cell_of(x, y) {
                    blocked.insert(grid.flag(col, row).expect("inside the grid"));
                }
            }
        }
        blocked
    };
    let story = blocked_on_chord((-4992.0, 3456.0), (-3232.0, 4992.0));
    assert_eq!(
        story,
        std::collections::BTreeSet::from([0x0A]),
        "the lc -> Sc chord crosses deep water"
    );
    let start = blocked_on_chord((-4960.0, 5632.0), (-3776.0, 4480.0));
    assert_eq!(
        start,
        std::collections::BTreeSet::from([0x0A]),
        "the Dc -> start chord crosses deep water"
    );
    // A chord that happens to lie on its own corridor crosses nothing, which is why `Dc`->`lc` and
    // `jc`->`Oc` keep their chord lengths in `the_routed_walk_is_the_grid_corridor`.
    assert!(blocked_on_chord((-4960.0, 5632.0), (-4992.0, 3456.0)).is_empty());
    assert!(blocked_on_chord((-7088.0, -4784.0), (-6768.0, -5072.0)).is_empty());
}

/// FOUNDATION checkpoint 51: the search returns the walk with the **least world distance**, not the
/// chain with the fewest steps.
///
/// A breadth-first sweep counts every step the same, so a staircase of diagonals and a straight run of
/// orthogonal steps are the same length to it; the port's search now charges an orthogonal step 1 and a
/// diagonal `sqrt(2)` (the octile metric a body walking cell centres covers) and is checked here against
/// a plain Dijkstra over the same neighbour rule - walkable destination cells, and for a diagonal a
/// corner-safe one, i.e. both shared orthogonal neighbours walkable.
///
/// The grid is synthetic and deterministic (an LCG decides 30% `no walk` cells), so the case does not
/// depend on the map's own corridor shapes.
#[test]
fn the_search_returns_the_walk_with_the_least_distance() {
    /// The reference: Dijkstra over the same neighbours, in world units.
    fn reference(grid: &PathGrid, from: (f64, f64), to: (f64, f64)) -> Option<f64> {
        let start = grid.cell_of(from.0, from.1)?;
        let goal = grid.cell_of(to.0, to.1)?;
        if !grid.walkable_cell(start.0, start.1) || !grid.walkable_cell(goal.0, goal.1) {
            return None;
        }
        let width = grid.width as usize;
        let mut best = vec![f64::INFINITY; grid.flags.len()];
        let mut queue = std::collections::BinaryHeap::new();
        let slot = |cell: (u32, u32)| cell.1 as usize * width + cell.0 as usize;
        best[slot(start)] = 0.0;
        // (cost, index): `total_cmp` keeps the heap total and deterministic.
        queue.push(std::cmp::Reverse(OrderedF64(0.0, slot(start) as u32)));
        while let Some(std::cmp::Reverse(OrderedF64(cost, entry))) = queue.pop() {
            let entry = entry as usize;
            if cost > best[entry] {
                continue;
            }
            let cell = ((entry % width) as u32, (entry / width) as u32);
            if cell == goal {
                return Some(cost);
            }
            for (dc, dr) in [(-1i32, 0i32), (0, -1), (1, 0), (0, 1), (-1, -1), (1, -1), (1, 1), (-1, 1)] {
                let (nc, nr) = (cell.0 as i32 + dc, cell.1 as i32 + dr);
                if nc < 0 || nr < 0 {
                    continue;
                }
                let next = (nc as u32, nr as u32);
                if !grid.walkable_cell(next.0, next.1) {
                    continue;
                }
                let diagonal = dc != 0 && dr != 0;
                if diagonal {
                    let side = ((cell.0 as i32 + dc) as u32, cell.1);
                    let other = (cell.0, (cell.1 as i32 + dr) as u32);
                    if !grid.walkable_cell(side.0, side.1) || !grid.walkable_cell(other.0, other.1) {
                        continue;
                    }
                }
                let step = if diagonal { std::f64::consts::SQRT_2 } else { 1.0 };
                let candidate = cost + step;
                if candidate < best[slot(next)] - 1e-12 {
                    best[slot(next)] = candidate;
                    queue.push(std::cmp::Reverse(OrderedF64(candidate, slot(next) as u32)));
                }
            }
        }
        None
    }

    /// `f64` with a total order, so the reference heap can carry a measured cost.
    #[derive(PartialEq)]
    struct OrderedF64(f64, u32);
    impl Eq for OrderedF64 {}
    impl PartialOrd for OrderedF64 {
        fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(other))
        }
    }
    impl Ord for OrderedF64 {
        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            self.0.total_cmp(&other.0).then_with(|| self.1.cmp(&other.1))
        }
    }

    let width = 30u32;
    let mut seed = 0x2026_1117u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) & 0x7fff
    };
    let flags: Vec<u8> = (0..width * width)
        .map(|_| if next() % 10 < 3 { 0x02 } else { 0x40 })
        .collect();
    let grid = PathGrid { width, height: width, ox: 0.0, oy: 0.0, flags };
    // Any cell whose centre is walkable is a legal endpoint; the walk is measured centre to centre.
    let centre = |col: u32, row: u32| grid.centre(col, row);
    let mut compared = 0;
    for a in 0..width {
        for b in 0..width {
            if !grid.walkable_cell(a, 0) || !grid.walkable_cell(b, width - 1) {
                continue;
            }
            let (from, to) = (centre(a, 0), centre(b, width - 1));
            let want = reference(&grid, from, to);
            match (grid.walk_cells(from, to), want) {
                (Some(cells), Some(want)) => {
                    let got = grid.path_length(&cells);
                    assert!(
                        (got - want * 32.0).abs() < 1e-6,
                        "{from:?} -> {to:?}: walked {got}, the least is {}",
                        want * 32.0
                    );
                    compared += 1;
                }
                (None, None) => {}
                (cells, want) => panic!("{from:?} -> {to:?}: {cells:?} vs {want:?}"),
            }
        }
    }
    assert!(compared > 8, "{compared} pairs compared");
}
