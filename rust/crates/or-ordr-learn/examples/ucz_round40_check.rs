//! Deterministic structural checks behind `ucz_probe`'s `unit_count_zero=N/N`.
//!
//! Three claims, each with an assertion that can fail:
//!
//! 1. On Easy the FINAL round (40) spawns exactly one line unit - the boss - and a boss still in
//!    the line when that round ends is a *loss* (`boss_timeout`), not a win. So a win cannot carry
//!    "the last round's spawns that were never killed"; a nonzero `line.len()` at a win can only
//!    come from a unit that survived an EARLIER round and then also survived round 40.
//! 2. The lane is NOT reset at a round boundary, so such a leftover is carried into the final round.
//! 3. Consequently `win && line.len() > 0` is representable on Easy: take the probe's own winning
//!    run, inject one unkillable leftover just before the final `advance`, and the episode still
//!    reports `win == true` with `line.len() == 1`. This is what keeps the strict metric from being
//!    vacuously true on Easy - the probe's 0 is a measured 0, not a forced 0.
//!
//! Run: `cargo run --release -p or-ordr-learn --example ucz_round40_check`

use or_ordr_core::env::{Action, EpisodeEnv, Mask};
use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeState, EpisodeStatus, LaneRow};

fn easy_config(seed: u64) -> EpisodeConfig {
    EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        wisp_track: "held".to_owned(),
        ..EpisodeConfig::default()
    }
}

/// `wisp_probe::choose`: the same fixed priority order the 10/10 clears came from.
fn choose(actions: &[String]) -> Option<&str> {
    let first =
        |pred: &dyn Fn(&str) -> bool| actions.iter().find(|token| pred(token)).map(String::as_str);
    let named = |wanted: &[&str]| {
        wanted.iter().find_map(|want| {
            actions
                .iter()
                .find(|token| token.as_str() == *want)
                .map(String::as_str)
        })
    };
    first(&|token| token == "open_evolution")
        .or_else(|| first(&|token| token.starts_with("fuse:")))
        .or_else(|| first(&|token| token == "open_wisp"))
        .or_else(|| first(&|token| token.starts_with("select_wisp:")))
        .or_else(|| first(&|token| token.starts_with("trait:")))
        .or_else(|| first(&|token| token.starts_with("research:")))
        .or_else(|| first(&|token| token == "buy_h0ax"))
        .or_else(|| first(&|token| token == "buy_h0aw"))
        .or_else(|| named(&["buy_h0az", "buy_h06f"]))
        .or_else(|| first(&|token| token == "buy_supply"))
        .or_else(|| first(&|token| token == "buy_wood"))
        .or_else(|| first(&|token| token.starts_with("wildcard") || token.starts_with("dig")))
        .or_else(|| named(&["open_e01A:Gc", "open_e01A:mc", "open_e01A:rc"]))
        .or_else(|| first(&|token| token.starts_with("open_e01A:")))
        .or_else(|| first(&|token| token.starts_with("open_e0")))
        .or_else(|| named(&["navi:gPo:3", "navi:gPo:2", "navi:gPo:1"]))
        .or_else(|| first(&|token| token.starts_with("navi:")))
        .or_else(|| first(&|token| token == "advance"))
        .or_else(|| actions.first().map(String::as_str))
}

/// A lane row that no Easy army can kill inside one 60 s round. It exists only to make "a leftover
/// survives the final round" observable; it is not a map unit.
fn unkillable_leftover(state: &EpisodeState) -> LaneRow {
    LaneRow {
        hp: 1.0e12,
        armor: 0.0,
        speed: 0,
        position: 0.0,
        boss_raw: None,
        a11s: state.a11s_level,
        a9a1: 1,
        a04m: 0,
        a11y: Default::default(),
        max_hp: 0.0,
        sid: 0,
        ..Default::default()
    }
}

fn main() {
    let mut failures = 0u32;

    // --- Claim 1: round 40 is a single-spawn boss round, and an unkilled boss is a loss. -------
    let mut env = EpisodeEnv::new(easy_config(2000));
    env.reset(2000, Difficulty::Easy);
    let spawns = env
        .state
        .map
        .round_spawns(40, Difficulty::Easy)
        .expect("round 40 spawns");
    println!(
        "round40 spawns={} raws=[{}] hp_total={:.0}",
        spawns.len(),
        spawns
            .iter()
            .map(|spawn| spawn.raw.as_str())
            .collect::<Vec<_>>()
            .join(","),
        spawns.iter().map(|spawn| spawn.hp).sum::<f64>(),
    );
    if spawns.len() != 1 {
        println!("FAIL round 40 must spawn exactly one unit, got {}", spawns.len());
        failures += 1;
    }

    let mut env = EpisodeEnv::new(easy_config(2000));
    env.reset(2000, Difficulty::Easy);
    env.state.round = 40;
    env.state.army.units.clear();
    let outcome = env.step(&Action::from_token("advance").expect("advance token"));
    println!(
        "empty-army round40: status={:?} lost={} boss_timeout={} line={} accepted={}",
        env.state.status, env.state.lost, env.state.boss_timeout, env.state.line.len(),
        outcome.accepted,
    );
    if !(env.state.lost && env.state.boss_timeout && env.state.line.len() == 1) {
        println!(
            "FAIL expected a boss_timeout loss with the boss still in the lane, got lost={} \
             boss_timeout={} line={}",
            env.state.lost,
            env.state.boss_timeout,
            env.state.line.len()
        );
        failures += 1;
    }
    if env.state.status == EpisodeStatus::Cleared {
        println!("FAIL an unkilled final boss must never clear the game");
        failures += 1;
    }
    println!("OK   claim 1: round 40 has one spawn; leaving it alive is a loss with line=1");

    // --- Claim 2: the lane persists across a round boundary. ------------------------------------
    let mut env = EpisodeEnv::new(easy_config(2000));
    env.reset(2000, Difficulty::Easy);
    env.state.round = 39;
    env.state.army.units.clear();
    env.state.line.push(unkillable_leftover(&env.state));
    // Round 39 is a normal round with no boss, so this advance cannot trigger a boss_timeout.
    let _ = env.step(&Action::from_token("advance").expect("advance token"));
    println!(
        "boundary r39->r40: round={} line={} lost={}",
        env.state.round,
        env.state.line.len(),
        env.state.lost,
    );
    if env.state.round != 40 || env.state.line.is_empty() || env.state.lost {
        println!(
            "FAIL the lane must persist across a round boundary; round={} line={} lost={}",
            env.state.round,
            env.state.line.len(),
            env.state.lost
        );
        failures += 1;
    } else {
        println!(
            "OK   claim 2: the lane persists across the boundary (line={})",
            env.state.line.len()
        );
    }

    // --- Claim 3: `win && line > 0` is reachable, so the strict metric is not vacuous. ----------
    let mut env = EpisodeEnv::new(easy_config(2000));
    env.reset(2000, Difficulty::Easy);
    let mut steps = 0usize;
    let mut injected = false;
    while steps < 2_500 && !env.state.terminated() {
        let mask: Mask = env.mask();
        let Some(token) = choose(&mask.actions).map(str::to_owned) else {
            break;
        };
        // Inject one unkillable leftover on the step that opens the final round, i.e. the last
        // `advance` of a winning run. The run is otherwise exactly the probe's.
        if token == "advance" && env.state.round == 40 && !injected {
            env.state.line.push(unkillable_leftover(&env.state));
            injected = true;
        }
        let action = Action::from_token(&token).expect("mask tokens parse");
        env.step(&action);
        steps += 1;
    }
    let result = env.state.result();
    println!(
        "injected-final-round: won={} lost={} boss_timeout={} round={} line={} army={} \
         injected={}",
        result.win,
        env.state.lost,
        env.state.boss_timeout,
        env.state.round,
        env.state.line.len(),
        env.state.army.len(),
        injected,
    );
    if !injected {
        println!("FAIL the policy never reached the final round, so claim 3 could not be tested");
        failures += 1;
    } else if result.win && env.state.line.len() == 1 {
        println!(
            "OK   claim 3: win=true with line=1 is representable, so `unit_count_zero` is a real \
             (non-vacuous) predicate on Easy"
        );
    } else {
        println!(
            "FAIL expected won=true with line=1, got won={} line={}",
            result.win,
            env.state.line.len()
        );
        failures += 1;
    }

    println!("failures={failures}");
    if failures > 0 {
        std::process::exit(1);
    }
}