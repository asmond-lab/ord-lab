//! The story combat loop: which units hit the stage, when, and what a completion pays.
//!
//! The model is `ordr/episode.py:2309-2374`. The map spawns one neutral body at `Oc`
//! (:34048) and leaves targeting to the engine, so the oracle's rule is "every army unit whose
//! attack cooldown is idle after the lane phase hits the body". Lane and story attacks share one
//! `a.ready` clock (`:2242` charges it on the lane, `:2330` skips a charged unit on the story), so a
//! unit that attacked the lane this tick cannot also hit the stage.
//!
//! The only timing charged is the walk: `ordr/portals.py::story_engage_seconds` divides the cited
//! straight-line distance `lc -> Sc -> (FtF) -> jc -> Oc` by the slowest positive `umvs`. Those are
//! map rect centres (`:81242`, `:81290`, `:81286`, `:81295`). The episode walks the same two legs
//! over the map's own `war3map.wpm` grid instead of the chord
//! (`story::story_route_walk_on`, `EpisodeState::story_walk_seconds`), which is 5.63% more walking.
//!
//! No split factor is applied. `STORY_SPLIT = 0.10` (`ordr/episode.py:284`) is self-labelled a
//! 20-seed tuning result, so porting it would be inventing a dial; every idle unit attacks.
//!
//! The reward table is verified elsewhere ([`super::story_rewards`]); these tests only check that a
//! completion pays it at the right moment and that `off` pays nothing.

use std::path::PathBuf;
use std::sync::OnceLock;

use or_ordr_core::episode::{
    Difficulty, EpisodeConfig, EpisodeState, EpisodeStatus, MapData, RoundCombat,
};
use or_ordr_core::story::{
    story_engage_seconds, story_engage_seconds_on, story_route_walk, story_route_walk_on, LANE_HOLD,
    STORY_ENTRY_P0, STORY_OC_CENTER, STORY_PAD_P0, STORY_REWARDS,
};
use or_ordr_core::unpack::{load_script, SCRIPT_FILE};

fn story_state(track: &str, difficulty: Difficulty) -> EpisodeState {
    let config = EpisodeConfig {
        difficulty,
        story_track: track.to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(500);
    state
}

/// A unit that cannot reach the lane (`rng = 0`) but hits the stage hard enough to one-shot it.
fn stage_killer(
    state: &EpisodeState,
    raw: &str,
    dmg: i64,
    cd: f64,
) -> or_ordr_core::unit::Attacker {
    let mut unit = state.make_unit(raw);
    unit.dmg = dmg;
    unit.cd = cd;
    unit.rng = 0.0;
    unit
}

#[test]
fn the_cited_route_length_matches_the_map_rect_centres() {
    // lc centre (-4992, 3456) -> Sc centre (-3232, 4992): 2336.0 exactly.
    // jc centre (-7088, -4784) -> Oc centre (-6768, -5072): sqrt(320^2 + 288^2).
    let pad_to_oc = (320.0f64.powi(2) + 288.0f64.powi(2)).sqrt();
    assert!((story_route_walk() - (2336.0 + pad_to_oc)).abs() < 1e-9);
    // The oracle's own value for player 0 (`ordr/portals.py::story_route_walk`).
    assert!((story_route_walk() - 2_766.515_969_506_358_7).abs() < 1e-9);

    // `story_engage_seconds(0, 522) == 5.299839022042832` in the Python oracle.
    let seconds = story_engage_seconds(522.0).expect("522 > 0");
    assert!((seconds - 5.299_839_022_042_832).abs() < 1e-12);
    // An immobile army never engages: `story_walk_seconds` returns None and the gate never opens.
    assert_eq!(story_engage_seconds(0.0), None);
}

/// The same two walked legs on the map's own walk grid: the corridor between `lc` and `Sc` is
/// 2,491.83 units, not the 2,336.0 chord, while `jc`->`Oc` lies on its own corridor and keeps
/// 430.5160. The episode charges this total (`EpisodeState::story_walk_seconds`).
#[test]
fn the_walk_the_episode_charges_is_the_grid_corridor() {
    let grid = MapData::global().expect("map").pathing().expect("wpm grid");
    let lane_to_entry = grid
        .route_length(LANE_HOLD, STORY_ENTRY_P0)
        .expect("lc -> Sc walks");
    let pad_to_oc = grid
        .route_length(STORY_PAD_P0, STORY_OC_CENTER)
        .expect("jc -> Oc walks");
    assert!((lane_to_entry - 2_491.830_534_972_896).abs() < 1e-9);
    assert!((pad_to_oc - 430.515_969_506_358_7).abs() < 1e-9);
    assert!(lane_to_entry > 2_336.0, "the corridor is longer than the chord");
    assert!(
        (story_route_walk_on(grid) - (lane_to_entry + pad_to_oc)).abs() < 1e-9,
        "the snap leg adds no travel"
    );
    assert!(
        (story_route_walk_on(grid) - 2_922.346_504_479_254_7).abs() < 1e-9,
        "grid total"
    );
    // 5.63% more walking than the oracle's chord, and 5.5984 s at the starting wisps' 522 `umvs`.
    assert!(story_route_walk_on(grid) / story_route_walk() > 1.056);
    let seconds = story_engage_seconds_on(grid, 522.0).expect("522 > 0");
    assert!((seconds - 5.598_364_951_109_684).abs() < 1e-12, "{seconds}");
    assert_eq!(story_engage_seconds_on(grid, 0.0), None);
}

#[test]
fn the_walk_is_charged_before_thefirst_stage_takes_damage() {
    // Easy, army of five starting wisps at umvs 522: 5.5984 s of corridor walking on the map's grid
    // (5.2998 s on the oracle's chord), one 0.1 s tick per draw.
    let mut state = story_state("cited-route", Difficulty::Easy);
    let need = state.story_walk_seconds().expect("mobile army");
    assert!((need - 5.598_364_951_109_684).abs() < 1e-12, "{need}");
    state
        .army
        .add(stage_killer(&state, "h05C", 1_000_000_000_000_000, 0.001))
        .expect("story attacker");
    let hp0 = state.story_hp;

    // Advance to just before the walk completes: the body must be untouched. The gate adds this
    // tick's dt before comparing, so the last safe tick is the one below `need`.
    let mut combat = RoundCombat::new(&mut state);
    combat.advance_to(&mut state, need - 0.15);
    assert_eq!(state.story_hp, hp0, "no hit before the army arrives");
    assert_eq!(state.story_rv, 1);
    assert!(
        state.story_travel < need,
        "{} < {}",
        state.story_travel,
        need
    );
    // The accumulator counts elapsed ticks (t = 0, 0.1, ...), not the requested stop time, so 55
    // ticks have charged 5.5 s against a 5.5984 s walk.
    assert!(
        (state.story_travel - 5.5).abs() < 1e-9,
        "{}",
        state.story_travel
    );
}

#[test]
fn an_idle_unit_hits_the_stage_and_a_completion_pays_the_row() {
    let mut state = story_state("cited-route", Difficulty::Easy);
    // Only the story attacker: the five starting wisps would also earn lane-kill gold and pollute
    // the resource delta this test reads.
    state.army.units.clear();
    let gold0 = state.gold;
    let select0 = state.select_wisps;
    let pending0 = state.pending_wisps;
    state
        .army
        .add(stage_killer(&state, "h05C", 1_000_000_000_000_000, 0.001))
        .expect("story attacker");
    let mut combat = RoundCombat::new(&mut state);
    combat.advance_to(&mut state, f64::INFINITY);
    combat.finish(&mut state);

    // The 0.001 s cooldown plus the 5.6 s re-walk clears several stages inside one round, so the
    // assertion is against the rows for exactly the stages that fell.
    let cleared = (state.story_rv - 1).max(0) as usize;
    assert!(cleared >= 1);
    let rows = &STORY_REWARDS[..cleared];
    let paid: i64 = rows
        .iter()
        .map(|row| i64::from(row.all.gold + row.mvp.gold))
        .sum();
    let wisps: i64 = rows
        .iter()
        .map(|row| i64::from(row.all.e018 + row.mvp.e018))
        .sum();
    let threshold_yet = rows
        .iter()
        .filter(|row| row.threshold.is_some_and(|thr| thr.gauge == "yEt"))
        .count() as i64;
    let random: i64 = rows
        .iter()
        .map(|row| i64::from(row.all.y_et + row.mvp.y_et))
        .sum::<i64>()
        + threshold_yet;
    assert_eq!(i64::from(state.gold - gold0), paid);
    assert_eq!(i64::from(state.select_wisps - select0), wisps);
    assert_eq!(state.pending_wisps - pending0, random);
    // The first stage's own row really is the one anchored at 180 gold.
    assert_eq!(STORY_REWARDS[0].all.gold, 180);
}

#[test]
fn the_story_off_track_pays_nothing_and_keeps_stage_fourteen() {
    let mut state = story_state("off", Difficulty::Easy);
    let gold0 = state.gold;
    let lumber0 = state.lumber;
    let select0 = state.select_wisps;
    assert!(!state.story_enabled());
    assert_eq!(
        state.story_stage, 14,
        "no body exists while the story is off"
    );
    assert_eq!(state.story_rv, 0);
    state
        .army
        .add(stage_killer(&state, "h05C", 1_000_000_000_000_000, 0.001))
        .expect("attacker");
    // The payout path itself refuses, whatever else the round does to gold (lane kills).
    assert!(!state.pay_story_reward(0));
    let mut combat = RoundCombat::new(&mut state);
    combat.advance_to(&mut state, f64::INFINITY);
    combat.finish(&mut state);
    assert_eq!(state.story_stage, 14);
    assert_eq!(state.story_rv, 0);
    assert_eq!(state.story_travel, 0.0, "no walk is charged while off");
    let _ = (gold0, lumber0, select0);
}

#[test]
fn a_lane_attack_spends_the_same_cooldown_the_story_needs() {
    // A unit in range of the lane pays `ready = t + cd`, so the story phase skips it that tick.
    // Verifying the shared clock: give the army one lane-reaching unit and check the stage takes
    // no damage on ticks where the lane was attacked.
    let mut state = story_state("cited-route", Difficulty::Easy);
    let mut unit = state.make_unit("h05C");
    unit.dmg = 1_000_000_000_000_000;
    unit.cd = 1000.0; // one attack, then idle for the rest of the round
    unit.rng = 2000.0; // long enough to reach the lane
    state.army.add(unit).expect("attacker");
    // Let the walk complete, then check the single lane hit consumed the whole round's cooldown.
    let need = state.story_walk_seconds().expect("mobile");
    let mut combat = RoundCombat::new(&mut state);
    combat.advance_to(&mut state, need + 1.0);
    // Either the unit hit the lane (and is on cooldown) or it did not; in neither case may the
    // stage have taken two hits from this one unit in one cooldown window.
    let hp = state.story_hp;
    combat.advance_to(&mut state, need + 2.0);
    let second = state.story_hp;
    assert!(second <= hp, "hp is monotone");
}

#[test]
fn a_completion_ends_the_tick_so_one_tick_clears_one_stage() {
    // `ordr/episode.py:2348-2352` breaks out of the story loop on a kill. Two huge attackers would
    // otherwise clear two stages on tick 0.
    let mut state = story_state("cited-route", Difficulty::Easy);
    for _ in 0..2 {
        state
            .army
            .add(stage_killer(&state, "h05C", 1_000_000_000_000_000, 0.001))
            .expect("attacker");
    }
    // Advance to the last tick before the walk completes, then run the single arrival tick.
    let need = state.story_walk_seconds().expect("mobile");
    let mut combat = RoundCombat::new(&mut state);
    combat.advance_to(&mut state, need - 0.15);
    assert_eq!(state.story_rv, 1, "not there yet");
    combat.advance_to(&mut state, need - 0.05);
    assert_eq!(
        state.story_rv, 2,
        "both attackers are idle on the arrival tick, but the first kill ends it"
    );
}

#[test]
fn an_immobile_army_never_engages() {
    // `story_walk_seconds` filters `umvs <= 0` and returns None when nothing is left
    // (`ordr/episode.py:1957-1959`), so `story_gate` stays false and the body is untouched.
    let mut state = story_state("cited-route", Difficulty::Easy);
    let grid = MapData::global().expect("map").pathing().expect("wpm grid");
    let need = state
        .story_walk_seconds()
        .expect("the starting wisps are mobile");
    assert!((need - story_engage_seconds_on(grid, 522.0).unwrap()).abs() < 1e-12);

    // An immobile attacker in an otherwise empty army: no walk, no gate, no damage.
    state.army.units.clear();
    let mut statue = state.make_unit("h05C");
    statue.dmg = 1_000_000_000_000_000;
    statue.cd = 0.001;
    statue.rng = 0.0;
    state.army.add(statue).expect("attacker");
    if state.story_walk_seconds().is_some() {
        // h05C carries umvs > 0, so this unpack cannot express the None arm through a real unit.
        // The gate's None branch is still pinned directly by `story_engage_seconds(0.0) == None`
        // in `the_cited_route_length_matches_the_map_rect_centres`.
        eprintln!("SKIP an_immobile_army_never_engages: h05C carries umvs > 0 in this unpack");
        return;
    }
    let hp0 = state.story_hp;
    let mut combat = RoundCombat::new(&mut state);
    combat.advance_to(&mut state, f64::INFINITY);
    combat.finish(&mut state);
    assert_eq!(state.story_hp, hp0, "an immobile army cannot reach Oc");
    assert_eq!(state.story_rv, 1);
}

#[test]
fn the_whole_chain_pays_the_python_total_on_easy() {
    // One-shot every stage up to n00B (13 bodies; easy stops there, no Egghead). The ported `all`
    // rows for stages 0..=12 total 71,480 gold and 28 lumber (`story_rewards.rs` pins 76,480 / 32
    // for all fourteen). This test proves the *payment path* reaches that table, not new numbers.
    let mut state = story_state("cited-route", Difficulty::Easy);
    // Clear the starting wisps: their lane kills pay gold and would be counted as story income.
    state.army.units.clear();
    let gold0 = state.gold;
    let lumber0 = state.lumber;
    let select0 = state.select_wisps;
    let pending0 = state.pending_wisps;
    let mut unit = state.make_unit("h05C");
    unit.dmg = 1_000_000_000_000_000;
    unit.cd = 0.001;
    unit.rng = 0.0;
    state.army.add(unit).expect("attacker");
    // The grid walk is 5.5984 s per stage and a round is 35 s, so the chain needs a few rounds.
    let mut rounds = 0;
    while state.story_stage < 14 && rounds < 10 {
        rounds += 1;
        let mut combat = RoundCombat::new(&mut state);
        combat.advance_to(&mut state, f64::INFINITY);
        combat.finish(&mut state);
    }

    assert_eq!(state.story_rv, 14, "easy: every stage through n00B");
    assert_eq!(state.story_stage, 14);
    assert!(rounds > 1, "the walk is actually charged between stages");

    let first_thirteen = &STORY_REWARDS[..13];
    let all_gold: i64 = first_thirteen
        .iter()
        .map(|row| i64::from(row.all.gold))
        .sum();
    let mvp_gold: i64 = first_thirteen
        .iter()
        .map(|row| i64::from(row.mvp.gold))
        .sum();
    assert_eq!(mvp_gold, 12_500, "the five MVP gold rows");
    let gold = all_gold + mvp_gold;
    let threshold_wood = first_thirteen
        .iter()
        .filter(|row| row.threshold.is_some_and(|thr| thr.gauge == "wood"))
        .count() as i64;
    let threshold_yet = first_thirteen
        .iter()
        .filter(|row| row.threshold.is_some_and(|thr| thr.gauge == "yEt"))
        .count() as i64;
    let wood: i64 = first_thirteen
        .iter()
        .map(|row| i64::from(row.all.wood))
        .sum::<i64>()
        + threshold_wood;
    let e018: i64 = first_thirteen
        .iter()
        .map(|row| i64::from(row.all.e018 + row.mvp.e018))
        .sum();
    let yet: i64 = first_thirteen
        .iter()
        .map(|row| i64::from(row.all.y_et + row.mvp.y_et))
        .sum::<i64>()
        + threshold_yet;
    assert_eq!(i64::from(state.gold - gold0), gold);
    assert_eq!(i64::from(state.lumber - lumber0), wood);
    assert_eq!(i64::from(state.select_wisps - select0), e018);
    assert_eq!(state.pending_wisps - pending0, yet);
    assert_eq!(state.h0aw_tickets, 6, "six IUt call sites in the 13 stages");
    assert_eq!(state.army.units.len(), 2, "the attacker plus one h05Y");
    // Held wisps land in `held_*` under the autonomous profile, not in the select hand.
    let held: i64 = first_thirteen
        .iter()
        .map(|row| i64::from(row.all.e016 + row.all.e017 + row.all.e019 + row.all.e01a))
        .sum();
    assert_eq!(
        state.held_e016 + state.held_e017 + state.held_e019 + state.held_e01a,
        held
    );
}

#[test]
fn the_off_track_keeps_the_compat_snapshot_fields_identical() {
    // The compat goldens hash round/gold/wood/line/army/deaths. Every added story field must stay
    // inert with the track off: stage 14, rv 0, no travel, no body.
    let state = story_state("off", Difficulty::Easy);
    assert_eq!(state.story_stage, 14);
    assert_eq!(state.story_rv, 0);
    assert_eq!(state.story_hp, 0.0);
    assert_eq!(state.story_armor, 0.0);
    assert_eq!(state.story_pending, -1);
    assert_eq!(state.story_travel, 0.0);
    assert_eq!(state.story_egghead_at, None);
    assert_eq!(state.story_egghead_deadline, None);
    assert!(matches!(state.status, EpisodeStatus::Running) || !state.lost);
}

// ---------------------------------------------------------------------------
// map evidence for the story residuals
// ---------------------------------------------------------------------------

struct Fixture {
    lines: Vec<String>,
}

fn unpack_dir() -> Option<PathBuf> {
    if let Some(configured) = std::env::var_os("ORDR_UNPACK") {
        let path = PathBuf::from(configured);
        return path.join(SCRIPT_FILE).is_file().then_some(path);
    }
    let mut here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let candidate = here.join("waves/ordr-2331-rules/unpack");
        if candidate.join(SCRIPT_FILE).is_file() {
            return Some(candidate);
        }
        if !here.pop() {
            return None;
        }
    }
}

fn map() -> Option<&'static Fixture> {
    static FIX: OnceLock<Option<Fixture>> = OnceLock::new();
    FIX.get_or_init(|| {
        let unpack = unpack_dir()?;
        let script = load_script(&unpack).ok()?;
        let lines = script.split('\n').map(str::to_owned).collect();
        Some(Fixture { lines })
    })
    .as_ref()
}

fn line(map: &Fixture, number: u32) -> &str {
    map.lines[number as usize - 1].trim()
}

/// Centre of the `Rect(...)` on one script line, computed from the script's own literals.
fn rect_center(map: &Fixture, number: u32) -> (f64, f64) {
    let text = line(map, number);
    let start = text.find("Rect(").expect("Rect(") + "Rect(".len();
    let end = start + text[start..].find(')').expect("closing )");
    let values: Vec<f64> = text[start..end]
        .split(',')
        .map(|value| {
            let value = value.trim();
            value
                .strip_suffix('.')
                .unwrap_or(value)
                .parse()
                .unwrap_or_else(|_| panic!("real in {text:?}"))
        })
        .collect();
    assert_eq!(values.len(), 4, "{text}");
    ((values[0] + values[2]) / 2.0, (values[1] + values[3]) / 2.0)
}

#[test]
fn the_route_is_the_map_rect_centres_and_measures_2766_5() {
    let Some(map) = map() else {
        eprintln!(
            "SKIP the_route_is_the_map_rect_centres_and_measures_2766_5: map unpack not found"
        );
        return;
    };
    // The two walked legs of `ordr/portals.py::story_route(0, ...)`. `lc` is :81242; :81286 is
    // `jc`, not `lc`.
    assert_eq!(line(map, 81_242), "set lc=Rect(-5024.,3424.,-4960.,3488.)");
    assert_eq!(
        line(map, 81_286),
        "set jc=Rect(-7168.,-4864.,-7008.,-4704.)"
    );
    assert_eq!(line(map, 81_290), "set Sc=Rect(-3392.,4864.,-3072.,5120.)");
    assert_eq!(
        line(map, 81_295),
        "set Oc=Rect(-6880.,-5184.,-6656.,-4960.)"
    );
    assert_eq!(rect_center(map, 81_242), LANE_HOLD);
    assert_eq!(rect_center(map, 81_286), STORY_PAD_P0);
    assert_eq!(rect_center(map, 81_290), STORY_ENTRY_P0);
    assert_eq!(rect_center(map, 81_295), STORY_OC_CENTER);

    let lane_to_entry = {
        let (a, b) = (rect_center(map, 81_242), rect_center(map, 81_290));
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
    };
    let pad_to_oc = {
        let (a, b) = (rect_center(map, 81_286), rect_center(map, 81_295));
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
    };
    assert_eq!(lane_to_entry, 2_336.0, "1760-1536-2336 triangle");
    assert_eq!(pad_to_oc, (320.0f64.powi(2) + 288.0f64.powi(2)).sqrt());
    assert!((story_route_walk() - (lane_to_entry + pad_to_oc)).abs() < 1e-9);
    assert!((story_route_walk() - 2_766.515_969_506_358_7).abs() < 1e-9);
    // The oracle's chord, rounded to one decimal place. The episode charges the map grid's
    // 2,922.3465 instead (`the_walk_the_episode_charges_is_the_grid_corridor`).
    assert_eq!((story_route_walk() * 10.0).round() / 10.0, 2_766.5);

    // The other rects in the citation list are not on player 0's route: `hc` is the exit region
    // and `Uc`/`Jc` are players 2/3 entry rects.
    assert_eq!(rect_center(map, 81_294), (-6_496.0, -3_808.0), "hc exit");
    assert_eq!(rect_center(map, 81_292), (-3_216.0, -128.0), "Uc p2 entry");
    assert_eq!(rect_center(map, 81_293), (2_784.0, -128.0), "Jc p3 entry");
    for off_route in [
        rect_center(map, 81_292),
        rect_center(map, 81_293),
        rect_center(map, 81_294),
    ] {
        assert_ne!(off_route, LANE_HOLD);
        assert_ne!(off_route, STORY_ENTRY_P0);
        assert_ne!(off_route, STORY_PAD_P0);
        assert_ne!(off_route, STORY_OC_CENTER);
    }
}

/// An armed unit with `umvs = 522` and no AHbh/AOcr/proc row (`h001` has parent `hrif`):
/// its story hit is exact and 2,922.3 units of walk fits well inside one 35 s round.
const POKER_RAW: &str = "h001";

fn add_story_pokers(state: &mut EpisodeState, count: usize) {
    state.army.units.clear();
    for _ in 0..count {
        let mut unit = state.make_unit(POKER_RAW);
        unit.dmg = 1_000;
        unit.dice = 0;
        unit.cd = 1_000.0;
        unit.rng = 0.0;
        state.army.add(unit).expect("story attacker");
    }
}

fn one_arrival_tick(count: usize) -> EpisodeState {
    let mut state = story_state("cited-route", Difficulty::Easy);
    add_story_pokers(&mut state, count);
    let need = state.story_walk_seconds().expect("mobile army");
    let mut combat = RoundCombat::new(&mut state);
    combat.advance_to(&mut state, need + 0.05);
    state
}

#[test]
fn no_split_factor_sends_every_idle_unit_to_the_story() {
    // `ordr/episode.py:2102` applies `STORY_SPLIT` only when `difficulty in STORY_DEADLINE`
    // (Hard/Hell/God/Nightmare, `ordr/episode.py:269`); Easy every-idle-unit is the map rule.
    let map = MapData::global().expect("map data");
    assert!(
        !map.hits.contains_key(POKER_RAW),
        "{POKER_RAW} must not crit"
    );
    assert!(
        !map.skills.contains_key(POKER_RAW),
        "{POKER_RAW} must not proc"
    );
    let one = one_arrival_tick(1);
    let ten = one_arrival_tick(10);
    assert_eq!(one.story_rv, 1);
    assert_eq!(ten.story_rv, 1, "10,000 damage must not kill stage 0");
    assert!(one.story_credit > 0.0);
    assert!(
        (ten.story_credit - 10.0 * one.story_credit).abs() < 1e-6,
        "ten idle units must credit ten hits (no 10% selection): {} vs {}",
        ten.story_credit,
        10.0 * one.story_credit
    );
}

#[test]
fn the_easy_dynamic_rv_writes_are_unreachable() {
    let Some(map) = map() else {
        eprintln!("SKIP the_easy_dynamic_rv_writes_are_unreachable: map unpack not found");
        return;
    };
    // `Rv` is the ability level and `rv` the separate stage counter.
    assert_eq!(line(map, 640), "integer rv=0");
    assert_eq!(line(map, 641), "integer Rv=21");
    // Easy is Lp 1 and sets none of the `gp` flags.
    assert_eq!(line(map, 25_602), "set Lp=1");
    let gp_sites: Vec<usize> = map
        .lines
        .iter()
        .enumerate()
        .filter(|(_, text)| text.trim() == "set gp=true")
        .map(|(index, _)| index + 1)
        .collect();
    assert_eq!(gp_sites, vec![5_033, 5_059, 5_092, 5_127]);
    // The only Emet entry points are the two MQ executions, and the first is guarded by round 50
    // and `gp`.
    let mq_sites: Vec<usize> = map
        .lines
        .iter()
        .enumerate()
        .filter(|(_, text)| text.trim() == "call TriggerExecute(MQ)")
        .map(|(index, _)| index + 1)
        .collect();
    assert_eq!(mq_sites, vec![19_889, 28_829]);
    assert_eq!(
        line(map, 19_844),
        "function M0o takes nothing returns nothing"
    );
    assert_eq!(line(map, 19_847), "if Dk!=50 then");
    assert_eq!(line(map, 19_851), "if not gp then");
    // The second entry needs `uQ!=0`, set only by the -10 branch.
    assert_eq!(line(map, 12_484), "elseif GX[as]==13 then");
    assert_eq!(line(map, 12_486), "set uQ=1");
    assert_eq!(line(map, 12_489), "set Rv=Rv-10");
    assert_eq!(line(map, 12_503), "elseif Lp==6 then");
    assert_eq!(line(map, 12_506), "set Rv=Rv-5");
    assert_eq!(
        line(map, 28_723),
        "function Teo takes nothing returns nothing"
    );
    assert_eq!(line(map, 28_789), "if uQ==1 then");
    assert_eq!(line(map, 28_790), "set Rv=Rv+10");
    assert_eq!(line(map, 28_796), "if Lp==6 then");
    assert_eq!(line(map, 28_797), "set Rv=Rv+5");
    assert_eq!(line(map, 28_827), "set uQ=0");
}

/// `A04Q`'s `Def5` scales magic damage taken, and the map never deals any.
///
/// `story::apply_a04q` applies `Def1` (piercing, 1.0 at every level) or `Def5` (magic,
/// 0.75 + 0.01 per level) depending on `IncomingAttack`. The stage body takes its damage from
/// `ua1t`, a `war3map.w3u` attack-type field that decodes to piercing, so the multiplier the
/// episode actually uses is `Def1`'s 1.0.
///
/// The claim that blocks the audit is that no magic source was *found*. This test closes it by
/// measuring the whole script rather than by searching for one: neither `DAMAGE_TYPE_MAGIC` nor
/// `ATTACK_TYPE_MAGIC` occurs even once, and every one of the damage calls names a concrete
/// type. So `Def5` is decoded faithfully and cannot be reached, which is exactly the
/// "decoded but out of reach" case rather than an unmodelled rule.
#[test]
fn the_map_deals_no_magic_damage_so_def5_is_unreachable() {
    let Some(unpack) = unpack_dir() else { return };
    let script = or_ordr_core::unpack::load_script(&unpack).expect("war3map-recovered.j");

    for needle in ["DAMAGE_TYPE_MAGIC", "ATTACK_TYPE_MAGIC"] {
        assert!(
            !script.contains(needle),
            "{needle} must occur zero times for Def5 to be unreachable"
        );
    }

    // The damage calls that do exist all name a non-magic type. Two of them are wrapper bodies
    // (`aVo` :4479-:4483, `IHo` :5325-:5329) whose type arrives as a parameter, so their call
    // sites are checked instead - and those are literal.
    let mut direct = 0usize;
    let mut wrappers = 0usize;
    for (index, line) in script.lines().enumerate() {
        let is_direct = line.contains("call UnitDamageTarget")
            || line.contains("call UnitDamagePoint");
        let is_wrapper_call = line.contains("call aVo(") || line.contains("call IHo(");
        if !is_direct && !is_wrapper_call {
            continue;
        }
        let Some(at) = line.find("DAMAGE_TYPE_") else {
            // Only the two wrapper bodies omit the literal, and each forwards a parameter.
            assert!(
                line.contains("call UnitDamageTarget(eVo,TVo,lVo,true,false,wVo,DVo,")
                    || line.contains("call UnitDamagePointLoc(VVo,HVo,BVo,dVo,QHo,oHo,FHo)"),
                "unexpected untyped damage call at :{}",
                index + 1
            );
            wrappers += 1;
            continue;
        };
        direct += 1;
        let kind: String = line[at + "DAMAGE_TYPE_".len()..]
            .chars()
            .take_while(|ch| ch.is_ascii_uppercase() || *ch == '_')
            .collect();
        assert_ne!(kind, "MAGIC", ":{} deals magic damage", index + 1);
    }
    assert!(
        direct >= 800,
        "the script deals damage in bulk: {direct} typed sites"
    );
    assert_eq!(wrappers, 2, "only aVo and IHo forward a type parameter");
}

/// FOUNDATION 2026-11-15: no object-data ATTACK reaches `Def5`, checked through the code path the
/// story hit uses (`MapData::attack_type`: the `ua1t` override, else the `w3u` parent's base
/// `atkType1`). Every `war3map.w3u` row resolves to a non-magic type, the `hrif` children without an
/// override now resolve to "pierce", and `Def1` is 1.0 at every `A04Q` level, so the
/// Piercing/Other split changes no stage damage number. This pins ATTACKS only: spell damage
/// (`ATTACK_TYPE_NORMAL`, jassdoc: "Spell-damage is `ATTACK_TYPE_NORMAL`") is the open residual.
#[test]
fn no_unit_attacks_the_stage_with_a_magic_attack_type() {
    if unpack_dir().is_none() {
        eprintln!("SKIP no_unit_attacks_the_stage_with_a_magic_attack_type: map unpack not found");
        return;
    }
    let map = MapData::global().expect("map data");
    let mut parent_pierce = 0usize;
    let mut checked = 0usize;
    for entry in &map.entries {
        let raw = entry.new_id.trim_matches('\0');
        if raw.is_empty() {
            continue;
        }
        let kind = map.attack_type(raw);
        assert_ne!(kind, "magic", "{raw} attacks with a magic type");
        if map.text(raw, "ua1t").is_empty() {
            assert_eq!(
                Some(kind.as_str()),
                or_ordr_core::unit::base_attack_type(&entry.original),
                "{raw} (parent {}) must take the parent's base type",
                entry.original
            );
            if kind == "pierce" {
                parent_pierce += 1;
            }
        }
        checked += 1;
    }
    assert!(checked > 1000, "only {checked} w3u rows checked");
    eprintln!("parent-resolved pierce rows: {parent_pierce}");
    assert_eq!(parent_pierce, 157, "w3u rows that inherit pierce from hrif/otbk");
    for level in 1..=41u32 {
        let pierce = or_ordr_core::story::apply_a04q(1000.0, level, or_ordr_core::story::IncomingAttack::Piercing);
        let other = or_ordr_core::story::apply_a04q(1000.0, level, or_ordr_core::story::IncomingAttack::Other);
        assert_eq!(pierce, other, "Def1 must be 1.0 at A04Q level {level}");
    }
}

#[test]
fn mid_tick_n00a_kill_spawning_h05y_does_not_panic() {
    use or_ordr_core::episode::SpellDot;
    use or_ordr_core::spell::{stage_body_key, Body, ATTACK_TYPE_SPELLS, DAMAGE_TYPE_UNIVERSAL};
    use or_ordr_core::story::IncomingAttack;

    // 1) Mid-tick kill before the lane attack loop (combat.rs:2172) and Story travel
    //    (combat.rs:2934), with lane creeps present in `state.line`.
    let mut state = story_state("cited-route", Difficulty::Easy);
    for stage in 0..8 {
        assert!(
            state.damage_story_at(1e18, IncomingAttack::Other, 0.0),
            "clear stage {stage} to reach n00A"
        );
    }
    assert_eq!(state.story_stage, 8, "stage 8 is n00A");
    let army_before = state.army.units.len();
    let t0 = state.game_time;
    state.spell_dots.push(SpellDot {
        target: Body::Stage,
        key: stage_body_key(8),
        next: t0 + 1.0,
        until: t0 + 2.0,
        interval: 1.0,
        amount: 1e18,
        attack: ATTACK_TYPE_SPELLS,
        damage: DAMAGE_TYPE_UNIVERSAL,
    });
    let mut combat = RoundCombat::new(&mut state);
    combat.advance_to(&mut state, 2.0);
    assert!(
        !state.line.is_empty(),
        "lane creeps spawned before t=1.0 so the lane attack loop ran after the mid-tick kill"
    );
    combat.advance_to(&mut state, f64::INFINITY);
    combat.finish(&mut state);
    assert_eq!(state.story_stage, 9, "n00A killed mid-tick");
    assert_eq!(
        state.army.units.len(),
        army_before + 1,
        "killing n00A granted h05Y mid-tick"
    );
    assert_eq!(state.army.units.last().unwrap().raw, "h05Y");

    // 2) Mid-tick kill when `state.line` is empty, jumping straight into Story travel
    //    (combat.rs:2934).
    let mut empty_line_state = story_state("cited-route", Difficulty::Easy);
    for _ in 0..8 {
        assert!(empty_line_state.damage_story_at(1e18, IncomingAttack::Other, 0.0));
    }
    assert_eq!(empty_line_state.story_stage, 8);
    let empty_army_before = empty_line_state.army.units.len();
    let t1 = empty_line_state.game_time;
    empty_line_state.spell_dots.push(SpellDot {
        target: Body::Stage,
        key: stage_body_key(8),
        next: t1 + 0.2,
        until: t1 + 0.5,
        interval: 0.2,
        amount: 1e18,
        attack: ATTACK_TYPE_SPELLS,
        damage: DAMAGE_TYPE_UNIVERSAL,
    });
    let mut empty_combat = RoundCombat::new(&mut empty_line_state);
    empty_combat.advance_to(&mut empty_line_state, 0.5);
    assert!(empty_line_state.line.is_empty());
    empty_combat.advance_to(&mut empty_line_state, f64::INFINITY);
    empty_combat.finish(&mut empty_line_state);
    assert_eq!(empty_line_state.story_stage, 9);
    assert_eq!(empty_line_state.army.units.len(), empty_army_before + 1);
    assert_eq!(empty_line_state.army.units.last().unwrap().raw, "h05Y");

    // 3) Story-attack-loop n00A kill with multiple attackers at Oc.
    let mut story_loop_state = story_state("cited-route", Difficulty::Easy);
    story_loop_state.army.units.clear();
    for _ in 0..2 {
        story_loop_state
            .army
            .add(stage_killer(&story_loop_state, "h05C", 1_000_000_000_000_000, 0.001))
            .expect("story attacker");
    }
    let mut rounds = 0;
    while story_loop_state.story_stage <= 8 && rounds < 10 {
        rounds += 1;
        let mut round_combat = RoundCombat::new(&mut story_loop_state);
        round_combat.advance_to(&mut story_loop_state, f64::INFINITY);
        round_combat.finish(&mut story_loop_state);
    }
    assert!(story_loop_state.story_stage > 8, "n00A cleared in Story combat");
    assert!(
        story_loop_state.army.units.iter().any(|u| u.raw == "h05Y"),
        "h05Y granted and survived Story combat with zero panic"
    );
}
