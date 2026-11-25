//! Story-track pins: the 14 stage bodies, `rv`, A04Q damage, and the Egghead timers.
//!
//! Ported from the map lines (not from the Python model):
//! * stage spawn `IcF(k,spawn_fn)` / death `JcF(unit,kill_fn)`: `:83504-:83531`;
//! * the fourteen `set rv=rv+1` writes: `:34059`, `:4178`, `:28094`, `:61322`, `:51212`,
//!   `:33487`, `:74390`, `:31776`, `:55377`, `:34075`, `:31807`, `:49825`, `:7518`, `:29454`;
//! * the round-35 deadline: `:62255/:62267/:62279/:62291`;
//! * Egghead: `d2F` `:38659`, the 240 s timer `:38671-:38676`, the kill pause `a2F` `:65134`,
//!   and the timeout elimination `x7F` `:76598-:76609`.

use std::path::PathBuf;
use std::sync::OnceLock;

use or_ordr_core::episode::{advance_end, story_deadline, Difficulty, EpisodeConfig, EpisodeState};
use or_ordr_core::story::{a04q_magic_taken, IncomingAttack, STAGES};
use or_ordr_core::unpack::{load_script, SCRIPT_FILE};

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

fn skip(test: &str) {
    eprintln!("SKIP {test}: map unpack not found (waves/ is local); set ORDR_UNPACK to run it");
}

fn line(map: &Fixture, number: u32) -> &str {
    map.lines[number as usize - 1].trim()
}

fn story_state(difficulty: Difficulty) -> EpisodeState {
    let config = EpisodeConfig {
        difficulty,
        story_track: "cited-route".to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(500);
    state
}

fn kill_stage(state: &mut EpisodeState) {
    assert!(
        state.damage_story_at(1.0e15, IncomingAttack::Other, state.game_time),
        "stage {} must die",
        state.story_stage
    );
}

#[test]
fn a_round_advances_the_story_stage_through_the_normal_tick() {
    // A unit with range 0 cannot hit the lane, so the story phase (which runs after the lane loop)
    // is the only consumer of its cooldown. One huge hit per tick kills the live stage; hard has
    // no Egghead, so the chain ends at stage 14 after n00B (:29454).
    //
    // The grid walk (`story::story_route_walk_on`, 5.5984 s at `umvs` 522) is charged
    // per stage and reset on each completion, so the chain needs more than one 35 s round. Rounds
    // are advanced until the chain ends; the loop is bounded so a regression fails loudly.
    let mut state = story_state(Difficulty::Hard);
    let mut unit = state.make_unit("h05C");
    unit.dmg = 1_000_000_000_000;
    unit.cd = 0.001;
    unit.rng = 0.0;
    state.army.add(unit).expect("story attacker");
    assert_eq!(state.story_rv, 1);
    let mut rounds = 0;
    while state.story_stage < 14 && rounds < 10 {
        rounds += 1;
        let mut combat = or_ordr_core::episode::RoundCombat::new(&mut state);
        combat.advance_to(&mut state, f64::INFINITY);
        combat.finish(&mut state);
    }
    assert!(rounds > 1, "the per-stage walk must be charged");
    assert_eq!(
        state.story_rv, 14,
        "hard: every stage through n00B pays its rv"
    );
    assert_eq!(state.story_stage, 14);
}

#[test]
fn every_stage_spawn_and_kill_is_cited() {
    let Some(map) = map() else {
        return skip("every_stage_spawn_and_kill_is_cited");
    };
    assert_eq!(STAGES.len(), 14);
    for stage in &STAGES {
        assert!(
            line(map, stage.spawn_line).contains("CreateUnit(Player(5)"),
            "{} spawn line {}",
            stage.unit,
            stage.spawn_line
        );
        assert!(
            line(map, stage.spawn_register_line).contains("IcF("),
            "{} register line {}",
            stage.unit,
            stage.spawn_register_line
        );
        assert!(
            line(map, stage.kill_line).starts_with(&format!("function {} takes", stage.kill_fn)),
            "{} kill line {}",
            stage.unit,
            stage.kill_line
        );
        assert!(
            line(map, stage.kill_register_line).contains("JcF("),
            "{} kill register line {}",
            stage.unit,
            stage.kill_register_line
        );
        if let Some(rv_line) = stage.rv_line {
            assert_eq!(line(map, rv_line), "set rv=rv+1", "{} rv line", stage.unit);
        }
    }
    // The Egghead is the only stage with no rv write.
    assert_eq!(STAGES[13].unit, "n009");
    assert!(STAGES[13].rv_line.is_none());
}

#[test]
fn story_starts_at_stage_zero_with_rv_one() {
    let state = story_state(Difficulty::Hard);
    assert!(state.story_enabled());
    assert_eq!(state.story_stage, 0);
    assert_eq!(state.story_rv, 1, "Z7F pays :34059 at game start");
    assert!(state.story_hp > 0.0, "n000 uhpm");
    assert_eq!(state.story_armor, 9.0, "n000 udef=10 + R02Y udup=-1");
    // Exact stats: n000 uhpm=70,200 with solo techs (-0.40) + Player(5) difficulty & b9o techs
    // (`:5008-5141`, `:36558-36569`): Easy R00Y (-0.15 => 0.45x = 31,590), Hard R010+R01H
    // (+0.15+0.03 => 0.78x = 54,756), Hell R011+R01I (+0.48+0.08 => 1.16x = 81,432),
    // God R012+R01F (+0.58+0.14 => 1.32x = 92,664), Nightmare R012+R02N (+0.58+0.15 => 1.33x = 93,366).
    let easy = story_state(Difficulty::Easy);
    assert!((easy.story_hp - 31_590.0).abs() < 1e-6, "easy n000 HP");
    assert_eq!(easy.story_armor, 9.0);
    let hard = story_state(Difficulty::Hard);
    assert!((hard.story_hp - 54_756.0).abs() < 1e-6, "hard n000 HP");
    let hell = story_state(Difficulty::Hell);
    assert!((hell.story_hp - 81_432.0).abs() < 1e-6, "hell n000 HP");
    let god = story_state(Difficulty::God);
    assert!((god.story_hp - 92_664.0).abs() < 1e-6, "god n000 HP");
    let nightmare = story_state(Difficulty::Nightmare);
    assert!((nightmare.story_hp - 93_366.0).abs() < 1e-6, "nightmare n000 HP");
}

#[test]
fn every_kill_pays_one_rv_and_spawns_the_next_stage() {
    let mut state = story_state(Difficulty::Hard);
    for expected in 1..=14 {
        assert_eq!(state.story_rv, expected);
        if expected == 14 {
            break;
        }
        kill_stage(&mut state);
    }
    // Stages 0..=11 each spawn the next; stage 12 (n00B) pays U2F :29454 and, on hard, has no
    // Egghead (Lp>=5 only), so the chain ends at stage 14.
    assert_eq!(state.story_rv, 14);
    assert_eq!(state.story_stage, 14);
}

#[test]
fn round_35_deadline_uses_the_story_rv() {
    for (difficulty, threshold) in [
        (Difficulty::Hard, 9),
        (Difficulty::Hell, 11),
        (Difficulty::God, 12),
        (Difficulty::Nightmare, 13),
    ] {
        // rv == threshold: rv<=threshold loses.
        let mut losing = story_state(difficulty);
        for _ in 0..(threshold - 1) {
            kill_stage(&mut losing);
        }
        assert_eq!(losing.story_rv, threshold);
        losing.round = 35;
        advance_end(&mut losing);
        assert!(
            losing.lost,
            "{difficulty:?}: rv={threshold} must lose at round 35"
        );

        // rv == threshold+1: survives.
        let mut winning = story_state(difficulty);
        for _ in 0..threshold {
            kill_stage(&mut winning);
        }
        assert_eq!(winning.story_rv, threshold + 1);
        winning.round = 35;
        advance_end(&mut winning);
        assert!(
            !winning.lost,
            "{difficulty:?}: rv={} must survive",
            threshold + 1
        );
    }
    // Easy and normal have no branch at all: even rv=1 survives round 35.
    for difficulty in [Difficulty::Easy, Difficulty::Normal] {
        assert_eq!(story_deadline(difficulty), None);
        let mut state = story_state(difficulty);
        state.round = 35;
        advance_end(&mut state);
        assert!(!state.lost, "{difficulty:?}: no round-35 deadline");
    }
}

#[test]
fn the_stage_body_applies_a04q_def1_and_def5() {
    let mut state = story_state(Difficulty::Easy);
    let start = state.story_hp;
    // Rv=21 on easy (not nightmare): Def5 = 0.949999988079071.
    state.damage_story_at(1000.0, IncomingAttack::Magic, 0.0);
    assert!((start - state.story_hp - 1000.0 * a04q_magic_taken(21)).abs() < 1e-9);
    let after_magic = state.story_hp;
    state.damage_story_at(1000.0, IncomingAttack::Piercing, 0.0);
    assert!(
        (after_magic - state.story_hp - 1000.0).abs() < 1e-6,
        "Def1=1.0"
    );

    let mut nightmare = story_state(Difficulty::Nightmare);
    let start = nightmare.story_hp;
    nightmare.damage_story_at(1000.0, IncomingAttack::Magic, 0.0);
    // Rv=16: Def5 = 0.8999999761581421.
    assert!((start - nightmare.story_hp - 1000.0 * a04q_magic_taken(16)).abs() < 1e-9);
}

#[test]
fn egghead_only_exists_on_god_and_nightmare() {
    // God: n00B (stage 12) completion starts the 120 s appearance timer (:29469-:29474).
    let mut god = story_state(Difficulty::God);
    for _ in 0..13 {
        kill_stage(&mut god);
    }
    assert_eq!(god.story_rv, 14);
    assert_eq!(god.story_pending, 13);
    assert_eq!(god.story_stage, 13);
    let at = god.story_egghead_at.expect("120 s Egghead timer");
    god.story_tick(at - 1.0);
    assert_eq!(god.story_pending, 13, "not yet spawned");
    god.story_tick(at);
    assert_eq!(god.story_pending, -1);
    assert_eq!(god.story_stage, 13);
    let deadline = god.story_egghead_deadline.expect("240 s kill deadline");
    assert!((deadline - (at + 240.0)).abs() < 1e-9);
    god.story_tick(deadline - 1.0);
    assert!(!god.lost);
    god.story_tick(deadline);
    assert!(god.lost, "x7F :76598 eliminates after 240 s");

    // Killing n009 before the deadline clears it (a2F :65134 pauses/destroys the timer).
    let mut killed = story_state(Difficulty::Nightmare);
    for _ in 0..13 {
        kill_stage(&mut killed);
    }
    let at = killed.story_egghead_at.expect("timer");
    killed.story_tick(at);
    kill_stage(&mut killed);
    assert_eq!(killed.story_stage, 14);
    assert!(killed.story_egghead_deadline.is_none());
    assert!(!killed.lost);

    // Hard Lp=3 never starts the Egghead timer (only Lp>=5 at :38671).
    let mut hard = story_state(Difficulty::Hard);
    for _ in 0..13 {
        kill_stage(&mut hard);
    }
    assert_eq!(hard.story_pending, -1);
    assert!(hard.story_egghead_at.is_none());
    assert_eq!(hard.story_stage, 14);
}
