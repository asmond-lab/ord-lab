//! UCZ-PROBE: under the winning fixed priority policy, what is `line.len()` at the terminal step?
//!
//! `wisp_probe` answers "does a winning board exist" and reports `won=true` for all of seeds
//! 2000..2009, but it never records the lane count at the win. Requirement (3) is a *unit-count-0*
//! clear (`win && line.len() == 0`, `notes/unit_count_zero.md` section 5), which is strictly stronger
//! than the win, so the missing number decides whether the achievement is reachable at all.
//!
//! This example is a measurement, not a strategy: it reuses `wisp_probe`'s config and its exact
//! priority order (`choose`, `probe_config`) and only adds observation. Nothing about the policy is
//! tuned to reduce the lane count.
//!
//! Run: `cargo run --release -p or-ordr-learn --example ucz_probe`

use std::collections::BTreeMap;

use or_ordr_core::env::{Action, EpisodeEnv, Mask};
use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeState};

/// Same ten seeds as `wisp_probe` (2000..2010), so the win tally is directly comparable.
/// `argv[1]`/`argv[2]` override the range (`ucz_probe 3000 3200`) for a wider sweep; the default
/// is the `wisp_probe` population.
const SEEDS: std::ops::Range<u64> = 2000..2010;

/// Same budget as `wisp_probe`.
const MAX_STEPS: usize = 2_500;

/// Same stall guard as `wisp_probe`.
const STALL_LIMIT: usize = 400;

/// Byte-for-byte the `wisp_probe` config.
fn probe_config(seed: u64) -> EpisodeConfig {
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

/// `wisp_probe::choose`, verbatim: the first legal token in the fixed priority order.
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

/// One volley from the whole army at one target's armour, and the round clock's worth of swings.
/// Same arithmetic as `wisp_probe::{volley, est_round_damage}` so the two probes agree.
fn army_round_damage(state: &EpisodeState, armor: f64, round: u32) -> f64 {
    let seconds = f64::from(state.config.round_seconds(round));
    let scale = or_ordr_core::episode::armor_multiplier(armor);
    state
        .army
        .units
        .iter()
        .map(|unit| {
            let mean_dice = unit.dice as f64 * (unit.sides + 1) as f64 / 2.0;
            let hit = (unit.dmg as f64 + mean_dice) * scale;
            let swings = if unit.cd > 0.0 {
                (seconds / unit.cd).floor() + 1.0
            } else {
                1.0
            };
            hit * swings
        })
        .sum()
}

/// `raw x count`, descending count then raw.
fn composition(state: &EpisodeState) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for unit in &state.army.units {
        *counts.entry(unit.raw.as_str()).or_insert(0) += 1;
    }
    let mut rows: Vec<(&str, usize)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    rows.iter()
        .map(|(raw, count)| format!("{raw}x{count}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// One surviving lane row, as the terminal state holds it.
fn row_dump(row: &or_ordr_core::episode::LaneRow) -> String {
    format!(
        "hp={:.0} armor={:.2} speed={} pos={:.0} boss={}",
        row.hp,
        row.armor,
        row.speed,
        row.position,
        row.boss_raw.as_deref().unwrap_or("-"),
    )
}

struct SeedRun {
    seed: u64,
    steps: usize,
    stalled: bool,
    /// `(round just played, line.len(), army.len(), gold)` after that round resolved, in play order.
    round_line: Vec<(u32, usize, usize, i32)>,
    /// Per played round: spawn count, spawn HP total, and the army's single-target round damage
    /// against the first spawn's armour, all measured on the army that entered the round.
    round_capacity: Vec<(u32, usize, f64, f64)>,
    /// `(round just played, navi taken so far, A0IW carriers, A0VQ carriers, hero count)`.
    round_royal: Vec<(u32, Option<String>, usize, usize, usize)>,
}

/// Where in the run the lane went and stayed empty.
fn line_summary(round_line: &[(u32, usize, usize, i32)]) -> (Option<u32>, Option<u32>, usize) {
    // The first round after which the lane stays empty for every remaining round, and the last
    // round that still had a live lane unit.
    let mut first_empty_run: Option<u32> = None;
    for (index, &(round, line, _, _)) in round_line.iter().enumerate() {
        if line == 0 && round_line[index..].iter().all(|&(_, later, _, _)| later == 0) {
            first_empty_run = Some(round);
            break;
        }
    }
    let last_nonzero = round_line
        .iter()
        .filter(|&&(_, line, _, _)| line > 0)
        .map(|&(round, _, _, _)| round)
        .next_back();
    let nonzero_rounds = round_line.iter().filter(|&&(_, line, _, _)| line > 0).count();
    (first_empty_run, last_nonzero, nonzero_rounds)
}

fn run_seed(seed: u64) -> (SeedRun, EpisodeEnv) {
    let mut env = EpisodeEnv::new(probe_config(seed));
    env.reset(seed, Difficulty::Easy);
    let mut round_line: Vec<(u32, usize, usize, i32)> = Vec::new();
    let mut round_capacity: Vec<(u32, usize, f64, f64)> = Vec::new();
    let mut round_royal: Vec<(u32, Option<String>, usize, usize, usize)> = Vec::new();
    let mut navi_chosen: Option<String> = None;
    let mut steps = 0usize;
    let mut stalled = false;
    let mut last_key = (0u32, 0i32, 0i64, 0i64, 0usize, 0usize);
    let mut quiet = 0usize;

    while steps < MAX_STEPS && !env.state.terminated() {
        let mask: Mask = env.mask();
        let Some(token) = choose(&mask.actions).map(str::to_owned) else {
            break;
        };
        let action = Action::from_token(&token).expect("mask tokens parse");
        let played = env.state.round;
        // Measure the round's demand and the army's capacity on the army that entered it.
        let capacity = {
            let state = &env.state;
            let spawns = state
                .map
                .round_spawns(played, state.config.difficulty)
                .unwrap_or_default();
            let armor = spawns.first().map_or(0.0, |spawn| spawn.armor);
            (
                spawns.len(),
                spawns.iter().map(|spawn| spawn.hp).sum::<f64>(),
                army_round_damage(state, armor, played),
            )
        };
        env.step(&action);
        steps += 1;
        if token == "advance" {
            round_capacity.push((played, capacity.0, capacity.1, capacity.2));
            // `advance` resolves one whole round; `round` is incremented afterwards.
            round_line.push((
                played,
                env.state.line.len(),
                env.state.army.len(),
                env.state.gold,
            ));
            round_royal.push((
                played,
                navi_chosen.clone(),
                env.state
                    .army
                    .units
                    .iter()
                    .filter(|unit| unit.has_ability("A0IW"))
                    .count(),
                env.state
                    .army
                    .units
                    .iter()
                    .filter(|unit| unit.has_ability("A0VQ"))
                    .count(),
                env.state.army.units.len(),
            ));
        } else if token.starts_with("navi:") && navi_chosen.is_none() {
            navi_chosen = Some(token.clone());
        }
        let key = (
            env.state.round,
            env.state.gold,
            env.state.held_wisps,
            env.state.top_tier,
            env.state.army.len(),
            env.state.line.len(),
        );
        if key == last_key {
            quiet += 1;
            if quiet >= STALL_LIMIT {
                stalled = true;
                break;
            }
        } else {
            quiet = 0;
            last_key = key;
        }
    }

    (
        SeedRun {
            seed,
            steps,
            stalled,
            round_line,
            round_capacity,
            round_royal,
        },
        env,
    )
}

fn main() {
    let mut clears = 0u32;
    let mut ucz_strict = 0u32;
    let mut total = 0u32;
    let mut history: Vec<String> = Vec::new();
    let args: Vec<String> = std::env::args().collect();
    let seeds: std::ops::Range<u64> = match (args.get(1), args.get(2)) {
        (Some(lo), Some(hi)) => lo.parse().expect("seed lo")..hi.parse().expect("seed hi"),
        _ => SEEDS,
    };

    for seed in seeds {
        let (run, env) = run_seed(seed);
        let state = &env.state;
        let result = state.result();
        if result.win {
            clears += 1;
        }
        let line_at_win = state.line.len();
        if result.win && line_at_win == 0 {
            ucz_strict += 1;
        }
        total += 1;

        let max_round_line = run
            .round_line
            .iter()
            .copied()
            .max_by_key(|&(_, line, _, _)| line)
            .unwrap_or((0, 0, 0, 0));
        let last_round = run.round_line.last().copied().unwrap_or((0, 0, 0, 0));

        println!(
            "seed={} rounds={} won={} lost={} line_count_at_win={} ucz_strict={} army={} \
             gold={} story_stage={} held_wisps={} top_tier={} deaths={}",
            run.seed,
            state.round,
            result.win,
            state.lost,
            line_at_win,
            result.ucz_strict,
            state.army.len(),
            state.gold,
            state.story_stage,
            state.held_wisps,
            state.top_tier,
            state.deaths,
        );
        let (first_empty_run, last_nonzero, nonzero_rounds) = line_summary(&run.round_line);
        println!(
            "  line_history seed={} last_round={} last_round_line={} max_line={} max_at_round={} \
             max_count={} first_empty_run={} last_nonzero_round={} nonzero_rounds={} \
             rounds_played={} steps={} stalled={}",
            run.seed,
            last_round.0,
            last_round.1,
            max_round_line.1,
            max_round_line.0,
            state.max_count,
            first_empty_run.map_or("none".to_owned(), |round| round.to_string()),
            last_nonzero.map_or("none".to_owned(), |round| round.to_string()),
            nonzero_rounds,
            run.round_line.len(),
            run.steps,
            run.stalled,
        );
        // Per-round history: only rounds that carry a non-zero lane are interesting, but print the
        // tail so a winning run's last few rounds are visible without a wall of zeroes.
        let tail: Vec<String> = run
            .round_line
            .iter()
            .rev()
            .take(6)
            .rev()
            .map(|(round, line, army, gold)| {
                format!("r{round}:line={line},army={army},gold={gold}")
            })
            .collect();
        println!("  line_tail seed={} [{}]", run.seed, tail.join(","));
        // Every round that still had a live lane unit, so "when did the lane empty" is readable
        // without printing 40 zeroes.
        let nonzero: Vec<String> = run
            .round_line
            .iter()
            .filter(|&&(_, line, _, _)| line > 0)
            .map(|(round, line, army, gold)| {
                format!("r{round}:line={line},army={army},gold={gold}")
            })
            .collect();
        println!(
            "  line_nonzero seed={} [{}]",
            run.seed,
            if nonzero.is_empty() {
                "none".to_owned()
            } else {
                nonzero.join(",")
            }
        );
        // For every round that kept a live lane unit, the round's spawn demand against the army's
        // single-target capacity entering it. `spawn_hp / round_dmg > 1` means the army could not
        // have cleared that round even with every swing on one target.
        let capacity_rows: Vec<String> = run
            .round_capacity
            .iter()
            .zip(run.round_line.iter())
            .filter(|(_, &(_, line, _, _))| line > 0)
            .map(|(&(round, count, hp, dmg), &(_, line, _, _))| {
                format!(
                    "r{round}:line={line},spawns={count},spawn_hp={hp:.0},round_dmg={dmg:.0},\
                     ratio={:.2}",
                    hp / dmg.max(1.0)
                )
            })
            .collect();
        println!(
            "  capacity seed={} [{}]",
            run.seed,
            if capacity_rows.is_empty() {
                "none".to_owned()
            } else {
                capacity_rows.join(",")
            }
        );
        println!("  army seed={} [{}]", run.seed, composition(state));
        // When the royal line landed and how many units carry it, so a lane that empties exactly
        // as the army converts is attributable rather than guessed.
        let royal_rows: Vec<String> = run
            .round_royal
            .iter()
            .filter(|&&(round, _, a0iw, a0vq, _)| {
                a0iw > 0 || a0vq > 0 || round <= 2 || round.is_multiple_of(10)
            })
            .map(|(round, navi, a0iw, a0vq, army)| {
                format!(
                    "r{round}:navi={},a0iw={a0iw},a0vq={a0vq},army={army}",
                    navi.as_deref().unwrap_or("none")
                )
            })
            .collect();
        println!(
            "  royal_timeline seed={} [{}]",
            run.seed,
            royal_rows.join(",")
        );
        for (index, row) in state.line.iter().enumerate() {
            println!("  line seed={} row={} {}", run.seed, index, row_dump(row));
        }
        // The final round's spawn schedule, so a surviving row can be matched against it.
        let played = last_round.0;
        if played > 0 {
            let spawns = state
                .map
                .round_spawns(played, state.config.difficulty)
                .unwrap_or_default();
            let mut by_raw: BTreeMap<&str, usize> = BTreeMap::new();
            for spawn in &spawns {
                *by_raw.entry(spawn.raw.as_str()).or_insert(0) += 1;
            }
            println!(
                "  final_spawns seed={} played_round={} clock={}s count={} hp_total={:.0} \
                 raws=[{}] max_count_sample={}",
                run.seed,
                played,
                state.config.round_seconds(played),
                spawns.len(),
                spawns.iter().map(|spawn| spawn.hp).sum::<f64>(),
                by_raw
                    .into_iter()
                    .map(|(raw, count)| format!("{raw}x{count}"))
                    .collect::<Vec<_>>()
                    .join(","),
                state.max_count,
            );
        }
        history.push(format!(
            "  seed={} uc={} line={} army={} gold={} story={}",
            run.seed, result.ucz_strict, line_at_win, state.army.len(), state.gold, state.story_stage
        ));
    }

    for row in &history {
        println!("{row}");
    }
    println!("royal-first clears={clears}/{total}");
    println!("unit_count_zero={ucz_strict}/{total}");
}
