//! Hidden-mission raid geometry: every target has a cited spawn point, and travel time scales
//! with the cited straight-line distance from the player-0 start rect (`Sc`, :81290).
//!
//! The points themselves are cited in `hidden.rs` (rect assignments and literal
//! `CreateDestructable` positions). These tests pin the geometry contract the `autonomous` profile
//! charges; `compat` charges none, which the env unit test covers.

use or_ordr_core::episode::HIDDEN_TARGETS;
use or_ordr_core::hidden::{
    hidden_raid_seconds, hidden_route_walk, treasure_found, treasure_hunter_ready, treasure_walk,
    w3b_life, TreasureList, HIDDEN_DESTRUCTABLE_LIVES, HIDDEN_SPAWNS, HIDDEN_UO_MISSIONS,
    TREASURE_ABILITY_RADIUS, TREASURE_FIND_RADIUS, TREASURE_HUNTER_SEARCHES, TREASURE_MAP_ENTRIES,
    TREASURE_RECT, W3B_FILE,
};
use std::path::PathBuf;

fn unpack() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../waves/ordr-2331-rules/unpack")
}

#[test]
fn every_hidden_target_has_a_cited_spawn_point() {
    let mut have: Vec<&str> = HIDDEN_SPAWNS.iter().map(|row| row.name).collect();
    have.sort_unstable();
    let mut want: Vec<&str> = HIDDEN_TARGETS.iter().map(|row| row.0).collect();
    want.sort_unstable();
    assert_eq!(
        have, want,
        "HIDDEN_SPAWNS must cover HIDDEN_TARGETS exactly"
    );
}

#[test]
fn a_farther_target_takes_strictly_longer_at_the_same_speed() {
    let near = hidden_raid_seconds("seaking", 522.0).expect("seaking has a spawn point");
    let far = hidden_raid_seconds("bell", 522.0).expect("bell has a spawn point");
    assert!(
        far > near,
        "bell {far} s must take longer than seaking {near} s at umvs 522"
    );
    assert!(
        (near - hidden_route_walk("seaking").unwrap() / 522.0).abs() < 1e-12,
        "travel is distance / movespeed, like story_engage_seconds"
    );
    assert!(
        hidden_raid_seconds("bell", 300.0).unwrap() > far,
        "a slower raider takes longer for the same target"
    );
    assert_eq!(
        hidden_raid_seconds("bell", 0.0),
        None,
        "an immobile raid never engages, mirroring story_walk_seconds"
    );
}

#[test]
fn the_nearest_and_farthest_targets_are_the_measured_rects() {
    // Origin is the player-0 start rect `Sc` centre (-3232, 4992) (:81290): seaking sits at the
    // `tc` rect centre (-8752, 2016) (:81320), bell at the literal B005 point (-9152, -10432)
    // (:81354). Straight-line distances in map units.
    let seaking = hidden_route_walk("seaking").unwrap();
    let bell = hidden_route_walk("bell").unwrap();
    let want_seaking = (5520.0f64.powi(2) + 2976.0f64.powi(2)).sqrt();
    let want_bell = (5920.0f64.powi(2) + 15424.0f64.powi(2)).sqrt();
    assert!((seaking - want_seaking).abs() < 1e-9);
    assert!((bell - want_bell).abs() < 1e-9);
    let nearest = HIDDEN_SPAWNS
        .iter()
        .map(|row| (row.name, hidden_route_walk(row.name).unwrap()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    let farthest = HIDDEN_SPAWNS
        .iter()
        .map(|row| (row.name, hidden_route_walk(row.name).unwrap()))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    assert_eq!(nearest.0, "seaking");
    assert_eq!(farthest.0, "bell");
}

/// `war3map.w3b` `bhps` at the destructables the map creates at :81353-:81355: B004 300000000,
/// B005 6500000, B008 10000. `HIDDEN_TARGETS` must carry those exact lives.
#[test]
fn the_destructable_lives_match_w3b_bhps() {
    let bytes = std::fs::read(unpack().join(W3B_FILE)).expect("war3map.w3b is in the unpack");
    let lives = w3b_life(&bytes).expect("w3b parses");
    assert_eq!(
        HIDDEN_DESTRUCTABLE_LIVES,
        [
            ("bell", "B005", 6_500_000.0),
            ("door", "B004", 300_000_000.0),
            ("ghosts", "B008", 10_000.0),
        ]
    );
    for (name, raw, want) in HIDDEN_DESTRUCTABLE_LIVES {
        assert_eq!(lives.get(raw), Some(&want), "{raw}.bhps");
        let hp = HIDDEN_TARGETS
            .iter()
            .find(|(target, _, _, _, _)| *target == name)
            .map(|(_, hp, _, _, _)| *hp)
            .expect("target is in the table");
        assert_eq!(
            hp, want,
            "{name} life must equal {raw}.bhps from war3map.w3b"
        );
    }
}

/// Seven hidden-target deaths run a shared-mission achievement body that reads and increments
/// `UO`: seaking o02N (:55643), bell B005 (:33322), door B004 (:30104), ghosts B008 (:9973),
/// alabasta n002 (:74282), dressrosa n00C (:38227), admiral o02Q/o02M/o02R (:6948-:6950).
#[test]
fn the_seven_hidden_deaths_are_shared_mission_handlers() {
    assert_eq!(HIDDEN_UO_MISSIONS.len(), 7);
    for (name, _, handler, line) in HIDDEN_UO_MISSIONS {
        assert!(
            HIDDEN_TARGETS.iter().any(|row| row.0 == name),
            "{name} must be a HIDDEN_TARGETS row"
        );
        assert!(
            !handler.is_empty() && line > 0,
            "{name} needs its handler line"
        );
    }
    let admiral_rawcodes: Vec<&str> = HIDDEN_UO_MISSIONS
        .iter()
        .filter(|row| row.0 == "admiral")
        .map(|row| row.1)
        .collect();
    assert_eq!(admiral_rawcodes, ["o02R"]);
}

/// `o9F`'s treasure-map branch appends `q5o=3` entries (:62577), each one a `yto` draw inside the
/// single map-wide rect `Xc` (:81304 `set Xc=Rect(-6016.,-2336.,3744.,6080.)`). `q5o` is a local
/// (`local integer q5o`, :62551), so the count is 3 per map, not a global that accumulates.
#[test]
fn the_treasure_map_append_makes_three_entries_at_the_rect_centre() {
    let (min, max) = TREASURE_RECT;
    assert_eq!((min, max), ((-6016.0, -2336.0), (3744.0, 6080.0)));
    let centre = ((min.0 + max.0) * 0.5, (min.1 + max.1) * 0.5);
    assert_eq!(centre, (-1136.0, 1872.0), "Xc centre");

    let mut list = TreasureList::new();
    assert!(list.is_empty(), "vE=0 before o9F :979");
    for expect in 0..TREASURE_MAP_ENTRIES {
        assert_eq!(list.push_rect_centre(min, max), expect);
    }
    assert_eq!(list.len(), TREASURE_MAP_ENTRIES, "q5o=3 appends :62577");
    for index in 0..TREASURE_MAP_ENTRIES {
        assert_eq!(list.get(index), Some(centre), "slot {index} is Xc's centre");
    }
}

/// The append the map actually performs is `yto(GetRectMinX(Xc),GetRectMaxX(Xc))` (:62582) then
/// `yto(GetRectMinY(Xc),GetRectMaxY(Xc))` (:62583): two `OI` steps per entry, x first, and the
/// point lands inside `Xc`.
#[test]
fn the_treasure_map_append_draws_inside_the_rect_off_the_shared_stream() {
    let (min, max) = TREASURE_RECT;
    let mut probe = or_ordr_core::rng::SharedOi::new(7);
    let mut expected = or_ordr_core::rng::SharedOi::new(7);
    let mut list = TreasureList::new();
    let index = list.push_rect(min, max, &mut probe);
    assert_eq!(index, 0);
    assert_eq!(list.len(), 1);
    let point = list.get(0).expect("the new slot is live");
    assert!(
        point.0 >= min.0 && point.0 <= max.0,
        "x {point:?} inside Xc"
    );
    assert!(
        point.1 >= min.1 && point.1 <= max.1,
        "y {point:?} inside Xc"
    );

    // Reproduce the two steps by hand: the port's pull must be exactly x then y, one step each.
    let step = |oi: &mut or_ordr_core::rng::SharedOi, lo: f64, hi: f64| {
        let raw = oi.step();
        lo + (hi - lo).abs() * (f64::from(raw) / f64::from(or_ordr_core::rng::ROLL_MODULUS))
    };
    let x = step(&mut expected, min.0, max.0);
    let y = step(&mut expected, min.1, max.1);
    assert_eq!((x, y), point);
    assert_eq!(probe.state(), expected.state(), "exactly two draws");
}

/// `:22781` `set AE[Kqt]=0.` / `:22782` `set pE[Kqt]=0.` zero the taken slot; `:22778`
/// `if (not(Zqt==0.))or(not(uqt==0.)) then` is what keeps the spent slot out of later walks. The
/// array itself never shrinks, so `len()` stays at the appended count.
#[test]
fn take_zeroes_one_slot_and_leaves_the_rest() {
    let (min, max) = TREASURE_RECT;
    let mut list = TreasureList::new();
    for _ in 0..TREASURE_MAP_ENTRIES {
        list.push_rect_centre(min, max);
    }
    assert_eq!(list.take(1), Some((-1136.0, 1872.0)));
    assert_eq!(
        list.len(),
        TREASURE_MAP_ENTRIES,
        "zeroing a slot does not shrink the list"
    );
    assert_eq!(list.get(1), None, "the spent slot reads as zeroed");
    assert_eq!(list.get(0), Some((-1136.0, 1872.0)));
    assert_eq!(list.get(2), Some((-1136.0, 1872.0)));
    assert_eq!(list.take(1), None, "a spent slot cannot be taken twice");
    assert_eq!(list.take(9), None, "out-of-range take is a miss");
}

/// `OjF` (:22680-:22682) is
/// `NjF>=AjF-vjF and NjF<=AjF+vjF and WjF>=pjF-vjF and WjF<=pjF+vjF`, with the list point as
/// `(NjF,WjF)`, the search location as `(AjF,pjF)` and `Gqt` as the radius. Both comparisons are
/// inclusive, and the test is a box, not a distance, so a diagonal corner still counts.
#[test]
fn a_find_outside_the_predicate_returns_none() {
    let (min, max) = TREASURE_RECT;
    let centre = ((min.0 + max.0) * 0.5, (min.1 + max.1) * 0.5);
    let mut list = TreasureList::new();
    list.push_rect_centre(min, max);

    // 2000 in x beyond the box: the search location's `AjF+vjF` is 3364, the point is 6136.
    let far = (centre.0 + TREASURE_FIND_RADIUS + 200.0, centre.1);
    assert_eq!(treasure_found(&mut list, far, TREASURE_FIND_RADIUS), None);
    assert_eq!(list.get(0), Some(centre), "a miss leaves the slot live");

    // 1 unit past the +x edge and 1 unit past the -y edge, both misses.
    assert_eq!(
        treasure_found(
            &mut list,
            (centre.0 + TREASURE_FIND_RADIUS + 1.0, centre.1),
            TREASURE_FIND_RADIUS
        ),
        None
    );
    assert_eq!(
        treasure_found(
            &mut list,
            (centre.0, centre.1 - TREASURE_FIND_RADIUS - 1.0),
            TREASURE_FIND_RADIUS
        ),
        None
    );

    // Exactly on the edge is a hit: `>=` / `<=`, not `>` / `<`.
    assert_eq!(
        treasure_found(
            &mut list,
            (centre.0 + TREASURE_FIND_RADIUS, centre.1),
            TREASURE_FIND_RADIUS
        ),
        Some((0, centre))
    );
    assert_eq!(list.get(0), None, "a hit zeroes the slot (:22781-:22782)");

    // The ability path passes `JS[p]` in map units (:50993, :57271): a 900-unit gap is a miss there
    // even though the 2000-radius start-location call finds it.
    let mut list = TreasureList::new();
    list.push_rect_centre(min, max);
    let gap = (centre.0 + 900.0, centre.1);
    assert_eq!(
        treasure_found(&mut list, gap, TREASURE_ABILITY_RADIUS),
        None,
        "850 does not reach a point 900 away"
    );
    assert_eq!(
        treasure_found(&mut list, gap, TREASURE_FIND_RADIUS),
        Some((0, centre)),
        "2000 does"
    );
}

/// `lOF` (:58663) returns while `Jp<2*SS+6` (:58667) and `SS` is 4 (:934), so the body opens on the
/// fourteenth find. `Jp` starts at 0 (`integer Jp=0`, :581) and is charged once per find by
/// `xjF` (`set Jp=Jp+1`, :22707).
#[test]
fn fourteen_finds_is_the_lof_transition() {
    assert_eq!(TREASURE_HUNTER_SEARCHES, 14, "2*4+6");
    assert!(!treasure_hunter_ready(0));
    assert!(!treasure_hunter_ready(13), "thirteen finds still returns");
    assert!(
        treasure_hunter_ready(14),
        "Jp reaches 14 on the fourteenth find"
    );

    // Fourteen rects spaced 4000 apart in x, so at most one lies inside a radius-2000 box. The y
    // offset keeps every point off the `:22778` both-zero guard (a centre at x = 0 would be skipped).
    let mut list = TreasureList::new();
    for step in 0..14 {
        let x = -20_000.0 + step as f64 * 4000.0;
        list.push_rect_centre((x, 1000.0), (x, 1000.0));
    }
    assert_eq!(list.len(), 14);

    let mut finds = 0i64;
    for step in 0..14 {
        let at = (-20_000.0 + step as f64 * 4000.0, 1000.0);
        let hit = treasure_found(&mut list, at, TREASURE_FIND_RADIUS);
        assert_eq!(hit.map(|(index, _)| index), Some(step), "one slot per find");
        finds += 1;
        assert_eq!(treasure_hunter_ready(finds), finds >= 14);
    }
    assert_eq!(finds, TREASURE_HUNTER_SEARCHES);
    assert!(treasure_hunter_ready(finds));
    assert_eq!(list.len(), 14, "every slot spent, none removed");
    assert!((0..14).all(|index| list.get(index).is_none()));
}

/// `SS` is not a constant on the map: the player-count setup branch adds to it (`set SS=SS+M9o`,
/// :36570 and :36582), so the gate is `2*SS+6` (:58667) for whatever `SS` the game ended up with.
#[test]
fn the_lof_gate_moves_with_ss() {
    assert_eq!(or_ordr_core::hidden::treasure_hunter_threshold(4), 14);
    assert_eq!(or_ordr_core::hidden::treasure_hunter_threshold(5), 16);
    assert_eq!(or_ordr_core::hidden::treasure_hunter_threshold(1), 8);
}

/// The walk does not break on a hit (:22779-:22800), so one search can consume several entries and
/// `xjF` charges `Jp` once per consumed entry.
#[test]
fn one_walk_charges_every_entry_inside_the_box() {
    let mut list = TreasureList::new();
    list.push_rect_centre((100.0, 100.0), (100.0, 100.0));
    list.push_rect_centre((5000.0, 5000.0), (5000.0, 5000.0));
    list.push_rect_centre((200.0, 200.0), (200.0, 200.0));
    let hits = treasure_walk(&mut list, (100.0, 100.0), TREASURE_FIND_RADIUS);
    assert_eq!(hits.len(), 2, "slots 0 and 2, not the far slot 1");
    assert_eq!(
        hits.iter().map(|(index, _)| *index).collect::<Vec<_>>(),
        [0, 2]
    );
    assert_eq!(list.get(0), None);
    assert_eq!(list.get(1), Some((5000.0, 5000.0)));
    assert_eq!(list.get(2), None);

    // A single step stops at the first hit and leaves the later ones live.
    let mut list = TreasureList::new();
    list.push_rect_centre((100.0, 100.0), (100.0, 100.0));
    list.push_rect_centre((200.0, 200.0), (200.0, 200.0));
    let first = treasure_found(&mut list, (100.0, 100.0), TREASURE_FIND_RADIUS);
    assert_eq!(first.map(|(index, _)| index), Some(0));
    assert_eq!(
        list.get(1),
        Some((200.0, 200.0)),
        "one call consumes one entry"
    );
}

/// `:22778` `if (not(Zqt==0.))or(not(uqt==0.)) then` skips an entry whose two coordinates are both
/// exactly zero, even though `OjF` alone would accept the origin for a search sitting on it.
#[test]
fn a_zeroed_entry_is_skipped_by_the_liveness_guard() {
    assert_eq!(
        treasure_found(&mut TreasureList::new(), (0.0, 0.0), 0.0),
        None
    );
    let mut list = TreasureList::new();
    list.push_rect_centre((0.0, 0.0), (0.0, 0.0));
    assert_eq!(
        treasure_found(&mut list, (0.0, 0.0), TREASURE_FIND_RADIUS),
        None,
        "the origin entry is skipped, not found"
    );
    // The y-coordinate alone is enough to be live; only both-zero is skipped.
    let mut list = TreasureList::new();
    list.push_rect_centre((0.0, 50.0), (0.0, 50.0));
    assert_eq!(
        treasure_found(&mut list, (0.0, 50.0), TREASURE_FIND_RADIUS),
        Some((0, (0.0, 50.0)))
    );
}

/// Every citation this module carries resolves on the line it names. The same check the other
/// families run, so a drifted line fails here instead of in review.
#[test]
fn every_hidden_cite_lands_on_its_line() {
    let script = std::fs::read_to_string(unpack().join(or_ordr_core::unpack::SCRIPT_FILE))
        .expect("war3map-recovered.j is in the unpack");
    let cites = or_ordr_core::hidden::cites();
    assert!(cites.len() >= 30, "the module's cite set is present");
    for cite in cites {
        cite.verify_source(or_ordr_core::unpack::SCRIPT_FILE, &script)
            .unwrap_or_else(|err| {
                panic!(
                    "{}:{} {:?} does not verify: {err}",
                    cite.source, cite.line, cite.snippet
                )
            });
    }
}
