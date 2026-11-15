//! Requirement (2), clock half: the round timer, the difficulty caps, and the evolution timer.
//!
//! Ported from:
//!
//! * `tests/test_cited_rules.py::test_limits_match_cited_assignments` - the per-difficulty line
//!   limits and the round-41 change (`elseif Hfo==41 then`, `set Xp=$64|80|70|55|50`).
//! * `tests/test_cited_rules.py::test_round_clock_and_luffy_attack...` and
//!   `tests/test_clear_time_crossing.py` - `round_seconds`: 60 s on rounds 1..=50 divisible by 10;
//!   otherwise **35 s for rounds 1-49** (`integer Gv=35` :639) and 32 s from round 50
//!   (`set Gv=32` :19881). The 35 s half is a deliberate map-fidelity divergence from
//!   `ordr/rules.py::round_seconds`, which returns 32 for every non-boss round.
//! * `tests/test_spawn_clock.py` - `SPAWN_TICK = 0.5`, `set Tk=35`, `if Tk==0`, `l0o`'s
//!   `set Tk=Tk-1`, the round-start `.5` timer, and `SPAWN_TICK*3 + CHECK_DELAY == 2.0`.
//! * `tests/test_cited_rules.py::test_spawn_counts_follow_the_script` and
//!   `test_late_round_spawn_composition_matches_the_map` - 35 / 1 / 35+1 spawns and the
//!   `Dk>50` modulo-5 branches.
//! * `tests/test_evolution_activation.py` + `tests/test_evolution_body.py` - 140 exp (`$8c`), the
//!   `.02` timer, 100 fade ticks, the 101st callback, and the 32-member `hQ` body pool.
//!
//! The Rust spawn planner (`EpisodeState::round_spawns`) needs `episode::MapData`, whose loader
//! still hits `objects::ObjectTable::parse`'s `todo!()`; the spawn-count test therefore pins the
//! map's own budgets and branch conditions, not a planner call. Every line number below is a real
//! `war3map-recovered.j` line.

use std::path::PathBuf;
use std::sync::OnceLock;

use or_ordr_core::episode::{
    round_seconds, Difficulty, EvolutionTimer, EVOLUTION_ACTIVATION_SECONDS, EVOLUTION_TIMER_STEP,
};
use or_ordr_core::jass_int;
use or_ordr_core::unpack::{h, load_script, SCRIPT_FILE};

struct Fixture {
    script: String,
    lines: Vec<String>,
}

fn unpack_dir() -> Option<PathBuf> {
    if let Some(configured) = std::env::var_os("ORDR_UNPACK") {
        let path = PathBuf::from(configured);
        return path.join(SCRIPT_FILE).is_file().then_some(path);
    }
    let mut here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let candidate = here.join("waves").join("ordr-2331-rules").join("unpack");
        if candidate.join(SCRIPT_FILE).is_file() {
            return Some(candidate);
        }
        if !here.pop() {
            return None;
        }
    }
}

fn load() -> Option<Fixture> {
    let unpack = unpack_dir()?;
    let script = load_script(&unpack).ok()?;
    let lines = script.split('\n').map(str::to_owned).collect();
    Some(Fixture { script, lines })
}

fn map() -> Option<&'static Fixture> {
    static FIX: OnceLock<Option<Fixture>> = OnceLock::new();
    FIX.get_or_init(load).as_ref()
}

fn skip(test: &str) {
    eprintln!("SKIP {test}: map unpack not found (waves/ is local); set ORDR_UNPACK to run it");
}

/// 1-based script line, trimmed of the leading indentation the map does not use.
fn line(map: &Fixture, number: usize) -> &str {
    map.lines[number - 1].trim()
}

#[test]
fn round_seconds_follow_the_map_timer_not_the_oracle() {
    // `integer Gv=35` (:639) is the non-boss round timer `I0o` uses (:15423); `M0o` lowers it to
    // 32 once, at the round-50 transition (`set Gv=32`, :19881). Boss rounds keep 60 s (:15418).
    // DELIBERATE DIVERGENCE: `ordr/rules.py:round_seconds` returns 32 for every non-boss round,
    // which runs rounds 1-49 three seconds short (see `rust/notes/defeat_conditions.md`).
    assert_eq!(round_seconds(1), 35);
    assert_eq!(round_seconds(10), 60, "boss round (:15418)");
    assert_eq!(round_seconds(30), 60, "test_clear_time_crossing.py");
    assert_eq!(round_seconds(49), 35, "`Gv` is still 35 until round 50");
    assert_eq!(
        round_seconds(50),
        60,
        "round 50 is itself a boss round (:15418)"
    );
    assert_eq!(round_seconds(51), 32, "`set Gv=32` :19881");
    assert_eq!(round_seconds(55), 32);
    assert_eq!(round_seconds(60), 32, "60 s only applies up to round 50");
    assert_eq!(round_seconds(65), 32);
    assert_eq!(round_seconds(0), 32, "pre-game: `I0o` returns for `Dk<=0`");
}

#[test]
fn the_round_timer_citations_are_in_the_script() {
    let Some(map) = map() else {
        return skip("the_round_timer_citations_are_in_the_script");
    };
    for snippet in ["integer Gv=35", "set Gv=32", "TimerStart(Mk,Gv,false,vH)"] {
        assert!(map.script.contains(snippet), "script contains {snippet}");
    }
}

#[test]
fn line_limits_are_the_cited_assignments() {
    // `set Xp=$64` (:50), then the `elseif Hfo==41 then` override for GOD/NIGHTMARE.
    let cases = [
        (Difficulty::Easy, 1, 100),
        (Difficulty::Easy, 40, 100),
        (Difficulty::Easy, 41, 100),
        (Difficulty::Normal, 41, 100),
        (Difficulty::Hard, 1, 80),
        (Difficulty::Hard, 41, 80),
        (Difficulty::Hell, 40, 70),
        (Difficulty::Hell, 41, 70),
        (Difficulty::God, 40, 70),
        (Difficulty::God, 41, 55),
        (Difficulty::Nightmare, 40, 70),
        (Difficulty::Nightmare, 41, 50),
    ];
    for (difficulty, round, limit) in cases {
        assert_eq!(
            difficulty.line_limit(round),
            limit,
            "{difficulty:?} at round {round}"
        );
    }
}

#[test]
fn the_line_limit_citations_are_in_the_script() {
    let Some(map) = map() else {
        return skip("the_line_limit_citations_are_in_the_script");
    };
    // The five literal caps and the round-41 branch from test_cited_rules.py.
    for snippet in [
        "set Xp=$64",
        "set Xp=80",
        "set Xp=70",
        "set Xp=55",
        "set Xp=50",
        "elseif Hfo==41 then",
    ] {
        assert!(map.script.contains(snippet), "script contains {snippet}");
    }
    assert_eq!(jass_int("$64").expect("hex"), 100, "$64 = 100");
}

#[test]
fn the_spawn_tick_and_budget_are_the_cited_lines() {
    let Some(map) = map() else {
        return skip("the_spawn_tick_and_budget_are_the_cited_lines");
    };
    // tests/test_spawn_clock.py, with the exact line numbers.
    assert_eq!(
        line(map, 28_052),
        "function T0o takes nothing returns nothing"
    );
    assert_eq!(line(map, 28_071), "call TimerStart(Kk,.5,true,SH)");
    assert_eq!(line(map, 28_078), "set Tk=35");
    assert_eq!(line(map, 58_279), "if Tk==0 then");
    assert_eq!(line(map, 58_280), "call PauseTimer(Kk)");
    assert_eq!(line(map, 58_281), "set lk=lk-1");
    assert_eq!(line(map, 58_282), "call TriggerEvaluate(nQ)");
    assert_eq!(line(map, 58_286), "set Tk=Tk-1");
    assert_eq!(line(map, 58_329), "call TriggerEvaluate(WQ)");
    assert_eq!(
        line(map, 16_553),
        "call TriggerRegisterTimerEvent(Rk,.5,true)",
        "the round clock is also a .5 s repeating timer"
    );
    // The 0.5 s grid is the only spawn cadence: no `set lk=lk-1` followed by a fresh TimerStart.
    assert!(!map.script.contains("set lk=lk-1\ncall TimerStart"));
}

#[test]
fn the_spawn_budget_is_35_early_boss_1_and_late_35_plus_one() {
    let Some(map) = map() else {
        return skip("the_spawn_budget_is_35_early_boss_1_and_late_35_plus_one");
    };
    // Rounds 1-50 (not %10): Tk=35. Early boss rounds (%10 and <=50): Tk=1.
    assert!(map.lines.iter().any(|text| text.trim() == "set Tk=35"));
    assert!(map.lines.iter().any(|text| text.trim() == "set Tk=1"));
    // Rounds after 50: `set uk=35`, and the boss is a separate extra unit on %5 rounds.
    assert!(map.lines.iter().any(|text| text.trim() == "set uk=35"));
    for snippet in [
        "if ModuloInteger(Dk,10)==0 and Dk>0 then",
        "if ModuloInteger(Dk,5)==0 and Dk>50 and Zk>0 then",
        "if ModuloInteger(Dk,5)==0 and Dk>50 then",
        "set Zk=1",
        "set Zk=Zk-1",
    ] {
        assert!(map.script.contains(snippet), "script contains {snippet}");
    }
    // Map arithmetic, from the cited constants: 35 spawns on the .5 s grid is 17.5 s, and the one
    // late boss makes 36 (18.0 s) - both inside the shortest 32 s round.
    let spawn_tick = 0.5;
    assert_eq!(35.0 * spawn_tick, 17.5);
    assert_eq!(36.0 * spawn_tick, 18.0);
    assert!(36.0 * spawn_tick < f64::from(round_seconds(55)));
    // The old diagnostic window is exactly 2.0 s: three spawn ticks plus the 0.5 s sample delay.
    let check_delay = 0.5;
    assert_eq!(spawn_tick * 3.0 + check_delay, 2.0);
}

#[test]
fn the_evolution_timer_replaces_on_the_101st_callback() {
    // contract §2: 100 fade ticks at .02 s is 2.0 s, but the replacement is created by the 101st.
    assert_eq!(EVOLUTION_TIMER_STEP, 0.02);
    assert_eq!(EVOLUTION_ACTIVATION_SECONDS, 2.02);
    let mut timer = EvolutionTimer::start(0.0);
    assert_eq!(timer.advance_to(1.98), 99, "the 99th callback has run");
    assert!(!timer.replacement_due());
    assert_eq!(timer.advance_to(2.0), 1, "the 100th callback at 2.00 s");
    assert!(
        !timer.replacement_due(),
        "2.00 s is not the replacement: Python's 2.0 shortcut is the bug this pins"
    );
    assert!(
        timer.python_shortcut_due(2.0),
        "the old shortcut would have fired"
    );
    assert_eq!(timer.advance_to(2.02), 1, "the 101st callback at 2.02 s");
    assert!(timer.replacement_due());
    assert_eq!(timer.callbacks, 101);
    assert_eq!(timer.advance_to(10.0), 0, "the timer never runs past 101");
}

#[test]
fn the_evolution_citations_are_the_cited_lines() {
    let Some(map) = map() else {
        return skip("the_evolution_citations_are_the_cited_lines");
    };
    // ddt :49370-:49405, adt :35816-:35842.
    assert_eq!(line(map, 49_385), "if JQ[Vdt]==$8c then");
    assert_eq!(line(map, 49_403), "call TimerStart(Jg[Bdt],.02,true,Mb)");
    assert_eq!(line(map, 35_822), "if ig[ydt]==$64 then");
    assert_eq!(
        line(map, 35_827),
        "set bj_lastCreatedUnit=CreateUnit(Player(wdt),GetUnitTypeId(UQ[wdt]),Ddt,ldt,bj_UNIT_FACING)"
    );
    assert_eq!(jass_int("$8c").expect("hex"), 140, "the activation target");
    assert_eq!(jass_int("$64").expect("hex"), 100, "the fade ticks");
}

#[test]
fn the_body_pool_has_thirty_two_uniform_members() {
    let Some(map) = map() else {
        return skip("the_body_pool_has_thirty_two_uniform_members");
    };
    // `UnitPoolAddUnitType(hQ,$...,1.)` at :83572-:83603, every weight 1.
    let mut members = Vec::new();
    for (index, text) in map.lines.iter().enumerate() {
        if let Some(rest) = text.trim().strip_prefix("call UnitPoolAddUnitType(hQ,$") {
            let Some(rest) = rest.strip_suffix(",1.)") else {
                panic!("line {} is not weight 1.: {text}", index + 1);
            };
            assert_eq!(rest.len(), 8, "line {} rawcode", index + 1);
            members.push(h(rest).expect("pool rawcode hex"));
        }
    }
    assert_eq!(members.len(), 32, "the hQ pool has 32 members");
    let distinct: std::collections::BTreeSet<&String> = members.iter().collect();
    assert_eq!(distinct.len(), 32, "every member is distinct");
    assert_eq!(members.first().map(String::as_str), Some("h01K"));
    assert_eq!(members.last().map(String::as_str), Some("h01I"));
    // The first and last add calls are the cited ones.
    assert!(
        line(map, 83_572).starts_with("call UnitPoolAddUnitType(hQ,$6830314b,1.)"),
        ":83572 h01K"
    );
    assert!(
        line(map, 83_603).starts_with("call UnitPoolAddUnitType(hQ,$68303149,1.)"),
        ":83603 h01I"
    );
    // Opening the evolution draws from that pool (not the line unit): :22070.
    assert!(line(map, 22_070).contains("PlaceRandomUnit(hQ,Player(PLAYER_NEUTRAL_PASSIVE)"));
}

#[test]
fn the_map_timers_are_spawn_and_line_clocks_not_a_cast_clock() {
    let Some(map) = map() else {
        return skip("the_map_timers_are_spawn_and_line_clocks_not_a_cast_clock");
    };
    // `Tk` is the spawn countdown, consumed by `l0o`.
    assert_eq!(line(map, 28_078), "set Tk=35");
    assert_eq!(line(map, 58_279), "if Tk==0 then");
    assert_eq!(line(map, 58_286), "set Tk=Tk-1");
    assert_eq!(line(map, 58_329), "call TriggerEvaluate(WQ)");
    // `Rk` runs `jH` = `n0o`, the line-limit / death-credit evaluator, not a cast.
    assert_eq!(
        line(map, 16_553),
        "call TriggerRegisterTimerEvent(Rk,.5,true)"
    );
    assert_eq!(line(map, 79_521), "set jH=function n0o");
    assert_eq!(
        line(map, 29_287),
        "function n0o takes nothing returns nothing"
    );
    assert_eq!(line(map, 29_318), "set wp[v0o]=wp[v0o]-1");
    // Casts are an engine event: one SPELL_EFFECT trigger dispatches by ability id.
    assert_eq!(
        line(map, 85_466),
        "call TriggerRegisterAnyUnitEventBJ(mdt,EVENT_PLAYER_UNIT_SPELL_EFFECT)"
    );
    assert_eq!(line(map, 79_185), "set Yb=function gdt");
    assert_eq!(
        line(map, 53_120),
        "function gdt takes nothing returns boolean"
    );
    assert_eq!(
        line(map, 53_121),
        "call TriggerEvaluate(LoadTriggerHandle(RF,12,GetSpellAbilityId()))"
    );
    // The cast timing fields are object data, never script state or script timers.
    for field in ["acas", "acdn", "ucpt"] {
        assert!(
            !map.script.contains(field),
            "{field} belongs to w3a/w3u, not the recovered script"
        );
    }
}

#[test]
fn lane_combat_has_no_order_id_consumer_and_the_map_never_patrols() {
    let Some(map) = map() else {
        return skip("lane_combat_has_no_order_id_consumer_and_the_map_never_patrols");
    };
    // `ordr/orders.py` lists patrol 851990, but the script never issues it.
    assert!(
        !map.script.contains("patrol"),
        "the map issues no patrol order"
    );
    let order_reads: Vec<usize> = map
        .lines
        .iter()
        .enumerate()
        .filter(|(_, text)| text.contains("GetIssuedOrderId"))
        .map(|(index, _)| index + 1)
        .collect();
    assert_eq!(order_reads, vec![6_050, 6_053, 10_812, 23_586, 58_247]);
    // The two branches live in the cast-effect body `AZt` and only set fly height / user data.
    assert_eq!(
        line(map, 6_046),
        "function AZt takes nothing returns nothing"
    );
    assert_eq!(line(map, 6_048), "if GX[as]==0 then");
    assert_eq!(
        line(map, 6_050),
        "if GetIssuedOrderId()==OrderId(\"stop\") then"
    );
    assert_eq!(
        line(map, 6_053),
        "if GetIssuedOrderId()==OrderId(\"smart\") then"
    );
    // The other three only capture the id for the cast clock.
    assert_eq!(line(map, 10_812), "set yR[SqF]=GetIssuedOrderId()");
    assert_eq!(line(map, 23_586), "set yR[vqF]=GetIssuedOrderId()");
    assert_eq!(line(map, 58_247), "set yR[jqF]=GetIssuedOrderId()");
    // `fPt` is the only order-driven re-target helper, and its id is a call argument.
    assert_eq!(
        line(map, 5_224),
        "function fPt takes unit VPt,unit HPt,integer BPt returns nothing"
    );
    assert_eq!(
        line(map, 5_233),
        "if (not IsUnitType(HPt,UNIT_TYPE_DEAD))and GetWidgetLife(HPt)>.405 and BPt==OrderId(\"attack\") or(BPt==OrderId(\"smart\") and IsUnitEnemy(HPt,GetOwningPlayer(VPt))) then"
    );
    // The map's own `stop`/`attack` issues are the FtF teleport snap and cast handlers.
    assert_eq!(line(map, 5_204), "call IssueImmediateOrder(f9F,\"stop\")");
    assert_eq!(
        line(map, 5_234),
        "call IssueTargetOrder(VPt,\"attack\",HPt)"
    );
    assert_eq!(
        line(map, 22_145),
        "call IssueTargetOrderById(LoadUnitHandle(KR,0,as*$1f4+10),OrderId(\"attack\"),LoadUnitHandle(KR,0,as*$1f4+1))"
    );
}
