//! WISP-PROBE: does a fixed "spend every wisp as soon as it is legal" policy reach a win on Easy?
//!
//! Feasibility diagnostic only. It is NOT a learning run and NOT a strategy proposal: it answers
//! one question - does a winning board exist at all under an immediate-spend policy?
//!
//! It drives the real [`EpisodeEnv`] under the autonomous profile with `wisp_track = "held"` and,
//! at every step, takes the first legal action in a fixed priority order:
//!
//! 1. `open_evolution`
//! 2. any `fuse:<ability>`
//! 3. `open_wisp`
//! 4. any `select_wisp:<raw>`
//! 5. any `trait:<spell>@<uid>`
//! 6. any `research:<id>`
//! 7. `buy_h0ax`
//! 8. `buy_h0aw`
//! 9. `buy_h0az` / `buy_h06f`
//! 10. `buy_supply`
//! 11. `buy_wood`
//! 12. any `wildcard` / `dig*`
//! 13. `open_e01A:Gc` / `open_e01A:mc` / `open_e01A:rc`, then any `open_e0*`
//! 14. the royal ladder `navi:gPo:3` -> `:2` -> `:1`, then any other `navi:*`
//! 15. `advance`, only when nothing else is legal
//!
//! Fusion sits at the top because the base wisp bodies (`h001..h009`, ~26 damage) cannot break a
//! boss's armour-scaled HP pool, so a run only wins if it converts them into recipe outputs.
//!
//! GOLD-FIRST: the earlier revision put `advance` ahead of every gold sink, and `advance` is always
//! legal, so the run left 7,292-14,240 gold unspent at death and never touched `buy_h0ax`,
//! `buy_h0aw`, `research`, `trait`, `wildcard` or `dig`. The order below consumes every legal
//! non-`advance` option first; `advance` is now reachable only when nothing else is offered.
//!
//! ROYAL-FIRST: the mask inserts `navi:*` in family order, so the first legal navi was
//! `navi:UPo:1` (일석이조) and the royal line was never reached. `navi:gPo:3` (로얄로더) stamps
//! `A0IW` + `A0VQ` on every top-tier army unit (`env.rs:1705-1720`); `A0VQ` adds a flat 25,000 to
//! every attack (`episode.rs:4801-4806`) and `A0IW` rolls an 8% 255,000 CHAOS proc over a 400
//! radius (`episode.rs:4910-4929`), the only armour-ignoring path in the model.
//!
//! Run: `cargo run --release -p or-ordr-learn --example wisp_probe`

use std::collections::BTreeMap;

use or_ordr_core::env::{Action, EpisodeEnv, Mask};
use or_ordr_core::episode::{armor_multiplier, Difficulty, EpisodeConfig, EpisodeState};
use or_ordr_core::objects::FieldValue;
use or_ordr_core::unit::Attacker;

/// Seeds 2000..2010 (ten), centred on the established baseline seed 2000.
const SEEDS: std::ops::Range<u64> = 2000..2010;

/// Hard action budget. Easy terminates at round 41 and a round needs only a handful of non-advance
/// actions, so 2500 is roughly 60x the budget a winning run consumes.
const MAX_STEPS: usize = 2_500;

/// A state repeated this many steps means an action is legal but consumes nothing; break rather
/// than burn the whole budget on a loop. Reported explicitly, never silently.
const STALL_LIMIT: usize = 400;

/// `order_config` (`or-ordr-cli/src/main.rs:2200`) for Easy, plus the held-wisp track this probe
/// exists to spend. `max_rounds` mirrors the CLI's `MAX_MAP_ROUNDS` (66).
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

/// The first legal token in the probe's fixed priority order (fusion first, `advance` last).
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
        // ROYAL-FIRST: `navi:*` used to fall to mask insertion order, so `UPo:1` won and the
        // royal line was never reached. `gPo:3` (로얄로더) is the only armour-ignoring path
        // (`env.rs:1705-1720`), so the ladder goes before any other navi.
        .or_else(|| named(&["navi:gPo:3", "navi:gPo:2", "navi:gPo:1"]))
        .or_else(|| first(&|token| token.starts_with("navi:")))
        .or_else(|| first(&|token| token == "advance"))
        .or_else(|| actions.first().map(String::as_str))
}

/// The action family a token belongs to, for the "what did the fixed policy actually do" histogram.
fn family(token: &str) -> &str {
    token.split(':').next().unwrap_or(token)
}

/// `env.rs:1362` `is_hero_unit`: `upro` present and non-empty / non-zero.
fn hero_raw(state: &EpisodeState, raw: &str) -> bool {
    match state.map.field(raw, "upro") {
        Some(FieldValue::Str(text)) => !text.is_empty(),
        Some(FieldValue::Int(value)) => *value != 0,
        Some(FieldValue::Float(value)) => *value != 0.0,
        None => false,
    }
}

/// `env.rs:1742` `top_tier_abilities`, restated because it is private to the core:
/// `(has A07O && is_hero_unit) || has any of A905/A906/A907/A909`.
fn top_tier_abilities(state: &EpisodeState, unit: &Attacker) -> bool {
    let hero = unit.has_ability("A07O") && hero_raw(state, &unit.raw);
    hero || ["A905", "A906", "A907", "A909"]
        .iter()
        .any(|ability| unit.has_ability(ability))
}

/// Which clause of `top_tier_abilities` the unit satisfies or misses, for the round-25 and death
/// army dumps. Printed so a zero `top_tier` can be attributed to a predicate, not guessed.
fn top_tier_why(state: &EpisodeState, unit: &Attacker) -> String {
    let upro = match state.map.field(&unit.raw, "upro") {
        Some(FieldValue::Str(text)) => format!("str{text:?}"),
        Some(FieldValue::Int(value)) => format!("int{value}"),
        Some(FieldValue::Float(value)) => format!("float{value}"),
        None => "absent".to_owned(),
    };
    let hero = unit.has_ability("A07O") && hero_raw(state, &unit.raw);
    let tiers: Vec<&str> = ["A905", "A906", "A907", "A909"]
        .iter()
        .copied()
        .filter(|ability| unit.has_ability(ability))
        .collect();
    format!(
        "A07O={} upro={upro} hero_clause={hero} tier_clause=[{}]",
        unit.has_ability("A07O"),
        tiers.join(","),
    )
}

/// The whole army by distinct raw, each row carrying its `top_tier_abilities` verdict.
fn top_tier_board(state: &EpisodeState) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for unit in &state.army.units {
        *counts.entry(unit.raw.as_str()).or_insert(0) += 1;
    }
    let mut rows: Vec<(&str, usize)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    rows.iter()
        .map(|(raw, count)| {
            let unit = state.make_unit(raw);
            let qualifies = top_tier_abilities(state, &unit);
            format!(
                "{raw}x{count}:tt={qualifies}[{}]",
                top_tier_why(state, &unit)
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// One boss body as the probe saw it. `full_hp` is the max seen; the row is sampled on the step
/// that opens the round, so it captures the spawn value before that round's damage lands.
#[derive(Debug, Default)]
struct BossTrace {
    full_hp: f64,
    last_hp: f64,
    armor: f64,
    first_round: u32,
    last_round: u32,
    killed: bool,
}

fn sample_bosses(state: &EpisodeState, traces: &mut BTreeMap<String, BossTrace>) {
    // `advance` resolves a whole round of combat in one step, so the first sample of a boss round
    // already carries that round's damage. The authoritative spawn HP is the map's own row.
    let spawns = state
        .map
        .round_spawns(state.round, state.config.difficulty)
        .unwrap_or_default();
    let mut present: Vec<String> = Vec::new();
    for row in &state.line {
        let Some(raw) = &row.boss_raw else {
            continue;
        };
        present.push(raw.clone());
        let spawn_hp = spawns
            .iter()
            .find(|spawn| spawn.raw == *raw)
            .map_or(row.hp, |spawn| spawn.hp);
        let entry = traces.entry(raw.clone()).or_insert_with(|| BossTrace {
            full_hp: spawn_hp,
            first_round: state.round,
            last_round: state.round,
            ..BossTrace::default()
        });
        entry.full_hp = entry.full_hp.max(spawn_hp);
        entry.last_hp = row.hp;
        entry.armor = row.armor;
        entry.last_round = state.round;
    }
    for (raw, entry) in traces.iter_mut() {
        if !present.iter().any(|seen| seen == raw) {
            entry.killed = true;
        }
    }
}

/// One boss round as the probe entered it: the numbers before `advance` resolved the round, and
/// whether the boss row survived it.
#[derive(Debug)]
struct BossWindow {
    round: u32,
    raw: String,
    spawn_hp: f64,
    armor: f64,
    army: usize,
    volley: f64,
    round_dmg: f64,
    /// Boss HP on the step after `advance` resolved the window; `0.0` when the row is gone.
    hp_after: f64,
    alive_after: bool,
}

/// Mean damage of one swing from one unit: `ua1b + mean(dice on sides)`, cut by armour.
fn unit_hit(unit: &or_ordr_core::unit::Attacker, scale: f64) -> f64 {
    let mean_dice = unit.dice as f64 * (unit.sides + 1) as f64 / 2.0;
    (unit.dmg as f64 + mean_dice) * scale
}

/// One volley from the whole army at one target's armour.
fn volley(state: &EpisodeState, armor: f64) -> f64 {
    let scale = armor_multiplier(armor);
    state
        .army
        .units
        .iter()
        .map(|unit| unit_hit(unit, scale))
        .sum()
}

/// Damage over one full round clock if every unit swings at every cooldown.
fn est_round_damage(state: &EpisodeState, armor: f64, round: u32) -> f64 {
    let seconds = state.config.round_seconds(round) as f64;
    let scale = armor_multiplier(armor);
    state
        .army
        .units
        .iter()
        .map(|unit| {
            let swings = if unit.cd > 0.0 {
                (seconds / unit.cd).floor() + 1.0
            } else {
                1.0
            };
            unit_hit(unit, scale) * swings
        })
        .sum()
}

/// `raw x count` in descending count order.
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

struct SeedRun {
    seed: u64,
    steps: usize,
    stalled: bool,
    failed_actions: usize,
    loss_round: Option<u32>,
    loss_deaths: i64,
    loss_line: usize,
    loss_boss: Option<String>,
    loss_boss_hp: f64,
    loss_boss_full: f64,
    loss_spawn_count: usize,
    loss_spawn_hp: f64,
    loss_spawn_armor: f64,
    loss_spawn_raws: String,
    families: BTreeMap<String, usize>,
    /// Distinct `fuse:<ability>` tokens ever offered as legal during the run.
    fuse_legal: std::collections::BTreeSet<String>,
    /// `fuse:<ability>` tokens actually stepped, with counts.
    fuse_taken: BTreeMap<String, usize>,
    windows: Vec<BossWindow>,
    bosses: BTreeMap<String, BossTrace>,
    /// The first `navi:*` token the policy stepped, i.e. which navigation this run took.
    navi_chosen: Option<String>,
    /// `A0IW` / `A0VQ` ever seen on any army unit, sampled after every step.
    a0iw_seen: bool,
    a0vq_seen: bool,
    /// Round-25 army dump with the `top_tier_abilities` verdict per raw.
    board25: Option<String>,
    /// Death (or terminal) army dump, same format.
    board_final: String,
}

fn run_seed(seed: u64) -> (SeedRun, EpisodeEnv) {
    let mut env = EpisodeEnv::new(probe_config(seed));
    env.reset(seed, Difficulty::Easy);

    let mut bosses: BTreeMap<String, BossTrace> = BTreeMap::new();
    let mut families: BTreeMap<String, usize> = BTreeMap::new();
    let mut fuse_legal: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut fuse_taken: BTreeMap<String, usize> = BTreeMap::new();
    let mut windows: Vec<BossWindow> = Vec::new();
    let mut navi_chosen: Option<String> = None;
    let mut a0iw_seen = false;
    let mut a0vq_seen = false;
    let mut board25: Option<String> = None;
    let mut steps = 0usize;
    let mut stalled = false;
    let mut failed_actions = 0usize;
    let mut last_key = (0u32, 0i32, 0i64, 0i64, 0usize, 0usize);
    let mut quiet = 0usize;

    while steps < MAX_STEPS && !env.state.terminated() {
        let mask: Mask = env.mask();
        for token in &mask.actions {
            if let Some(ability) = token.strip_prefix("fuse:") {
                fuse_legal.insert(ability.to_owned());
            }
        }
        let Some(token) = choose(&mask.actions).map(str::to_owned) else {
            break;
        };
        let action = Action::from_token(&token).expect("mask tokens parse");
        // `advance` plays one whole round inside a single step and the boss spawns inside that
        // loop, so the boss is never in `state.line` before the step. Capture the army's numbers
        // pre-step and the spawn row from the map, then test the line afterwards for survival.
        let pending_window =
            if token == "advance" && env.state.round.is_multiple_of(10) && env.state.round >= 10 {
                let state = &env.state;
                state
                    .map
                    .round_spawns(state.round, state.config.difficulty)
                    .unwrap_or_default()
                    .into_iter()
                    .find(|spawn| spawn.raw.starts_with("o01"))
                    .map(|spawn| BossWindow {
                        round: state.round,
                        raw: spawn.raw.clone(),
                        spawn_hp: spawn.hp,
                        armor: spawn.armor,
                        army: state.army.len(),
                        volley: volley(state, spawn.armor),
                        round_dmg: est_round_damage(state, spawn.armor, state.round),
                        hp_after: 0.0,
                        alive_after: true,
                    })
            } else {
                None
            };
        let outcome = env.step(&action);
        if token.starts_with("navi:") && navi_chosen.is_none() {
            navi_chosen = Some(token.clone());
        }
        *families.entry(family(&token).to_owned()).or_insert(0) += 1;
        if let Some(ability) = token.strip_prefix("fuse:") {
            *fuse_taken.entry(ability.to_owned()).or_insert(0) += 1;
        }
        if !outcome.accepted {
            failed_actions += 1;
        }
        steps += 1;
        if let Some(mut window) = pending_window {
            let state = &env.state;
            window.hp_after = state
                .line
                .iter()
                .find(|row| row.boss_raw.as_deref() == Some(window.raw.as_str()))
                .map_or(0.0, |row| row.hp);
            window.alive_after = state
                .line
                .iter()
                .any(|row| row.boss_raw.as_deref() == Some(window.raw.as_str()));
            windows.push(window);
        }
        sample_bosses(&env.state, &mut bosses);
        a0iw_seen |= env
            .state
            .army
            .units
            .iter()
            .any(|unit| unit.has_ability("A0IW"));
        a0vq_seen |= env
            .state
            .army
            .units
            .iter()
            .any(|unit| unit.has_ability("A0VQ"));
        if board25.is_none() && env.state.round >= 25 {
            board25 = Some(format!(
                "r={} top_tier={} gold={} army=[{}] tt=[{}]",
                env.state.round,
                env.state.top_tier,
                env.state.gold,
                composition(&env.state),
                top_tier_board(&env.state),
            ));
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

    // The loss moment: `terminated()` is `lost || round >= end_round`, so a lost run stopped on
    // the step that set `lost`. Capture the state that caused it.
    let mut loss_round = None;
    let mut loss_deaths = 0;
    let mut loss_line = 0;
    let mut loss_boss = None;
    let mut loss_boss_hp = 0.0;
    let mut loss_boss_full = 0.0;
    let mut loss_spawn_count = 0;
    let mut loss_spawn_hp = 0.0;
    let mut loss_spawn_armor = 0.0;
    let mut loss_spawn_raws = String::new();

    if env.state.lost {
        let state = &env.state;
        loss_round = Some(state.round);
        loss_deaths = state.deaths;
        loss_line = state.line.len();
        if let Some(row) = state.line.iter().find(|row| row.boss_raw.is_some()) {
            loss_boss = row.boss_raw.clone();
            loss_boss_hp = row.hp;
            loss_boss_full = bosses
                .get(row.boss_raw.as_deref().unwrap_or_default())
                .map_or(0.0, |trace| trace.full_hp);
        }
        let spawns = state
            .map
            .round_spawns(state.round, state.config.difficulty)
            .unwrap_or_default();
        loss_spawn_count = spawns.len();
        loss_spawn_hp = spawns.iter().map(|spawn| spawn.hp).sum();
        loss_spawn_armor = spawns.first().map_or(0.0, |spawn| spawn.armor);
        let mut by_raw: BTreeMap<&str, usize> = BTreeMap::new();
        for spawn in &spawns {
            *by_raw.entry(spawn.raw.as_str()).or_insert(0) += 1;
        }
        loss_spawn_raws = by_raw
            .into_iter()
            .map(|(raw, count)| format!("{raw}x{count}"))
            .collect::<Vec<_>>()
            .join(",");
    }

    (
        SeedRun {
            seed,
            steps,
            stalled,
            failed_actions,
            loss_round,
            loss_deaths,
            loss_line,
            loss_boss,
            loss_boss_hp,
            loss_boss_full,
            loss_spawn_count,
            loss_spawn_hp,
            loss_spawn_armor,
            loss_spawn_raws,
            families,
            fuse_legal,
            fuse_taken,
            windows,
            bosses,
            navi_chosen,
            a0iw_seen,
            a0vq_seen,
            board25,
            board_final: format!(
                "r={} top_tier={} gold={} army=[{}] tt=[{}]",
                env.state.round,
                env.state.top_tier,
                env.state.gold,
                composition(&env.state),
                top_tier_board(&env.state),
            ),
        },
        env,
    )
}

fn main() {
    let mut clears = 0u32;
    let mut total = 0u32;
    let mut trace_lines: Vec<String> = Vec::new();

    for seed in SEEDS {
        let (run, env) = run_seed(seed);
        let state = &env.state;
        let result = state.result();
        if result.win {
            clears += 1;
        }
        total += 1;

        // `high_made` has no core accessor: `EpisodeResult::high_made` is hardcoded to 0
        // (`episode.rs:3996`) and the learner maps its own `high_made` from `top_tier`
        // (`backend.rs:152`). Printed NA rather than guessed; `top_tier` is the real counter.
        println!(
            "seed={} rounds={} won={} lost={} boss_timeout={} army={} story={} high_made=NA \
             gold={} held_wisps={} top_tier={}",
            run.seed,
            state.round,
            result.win,
            state.lost,
            state.boss_timeout,
            state.army.len(),
            state.story_stage,
            state.gold,
            state.held_wisps,
            state.top_tier,
        );
        let acted = run
            .families
            .iter()
            .map(|(family, count)| format!("{family}x{count}"))
            .collect::<Vec<_>>()
            .join(",");
        let fuse_legal = run.fuse_legal.iter().cloned().collect::<Vec<_>>().join(",");
        let fuse_taken = run
            .fuse_taken
            .iter()
            .map(|(ability, count)| format!("{ability}x{count}"))
            .collect::<Vec<_>>()
            .join(",");
        let spent = {
            let rows: Vec<String> = run
                .families
                .iter()
                .filter(|(name, _)| {
                    let name: &str = name.as_str();
                    name.starts_with("buy_") || matches!(name, "research" | "trait" | "navi")
                })
                .map(|(name, count)| format!("{name}x{count}"))
                .collect();
            if rows.is_empty() {
                "none".to_owned()
            } else {
                rows.join(",")
            }
        };
        println!("  gold-first seed={} spent=[{spent}]", run.seed);
        println!(
            "  steps seed={} steps={} stalled={} rejected={} budget_hit={} actions=[{}] army=[{}]",
            run.seed,
            run.steps,
            run.stalled,
            run.failed_actions,
            run.steps >= MAX_STEPS && !state.terminated(),
            acted,
            composition(state),
        );
        println!(
            "  fuse seed={} legal_distinct={} chct={} legal=[{}] taken=[{}]",
            run.seed,
            run.fuse_legal.len(),
            state.chct,
            if fuse_legal.is_empty() {
                "none".to_owned()
            } else {
                fuse_legal
            },
            if fuse_taken.is_empty() {
                "none".to_owned()
            } else {
                fuse_taken
            },
        );
        if let Some(round) = run.loss_round {
            let per_round = est_round_damage(state, run.loss_spawn_armor, round);
            println!(
                "  loss seed={} round={} deaths={} line={} boss={} boss_hp_left={:.0}/{} \
                 spawn_units={} spawns=[{}] spawn_hp_total={:.0} \
                 army_single_target_round_dmg={:.0} dmg_shortfall={:.0} overflow={}",
                run.seed,
                round,
                run.loss_deaths,
                run.loss_line,
                run.loss_boss.as_deref().unwrap_or("none"),
                run.loss_boss_hp,
                if run.loss_boss_full > 0.0 {
                    format!("{:.0}", run.loss_boss_full)
                } else {
                    "none".to_owned()
                },
                run.loss_spawn_count,
                run.loss_spawn_raws,
                run.loss_spawn_hp,
                per_round,
                (run.loss_spawn_hp - per_round).max(0.0),
                run.loss_line >= 100,
            );
        }
        let royal_carriers = state
            .army
            .units
            .iter()
            .filter(|unit| unit.has_ability("A0IW"))
            .count();
        let qualifying = state
            .army
            .units
            .iter()
            .filter(|unit| top_tier_abilities(state, unit))
            .count();
        // `episode.rs:4910-4929` rolls the royal proc without touching `state.procs` (that counter
        // belongs to the skill branch at `episode.rs:4932`), so the count is not observable.
        println!(
            "  royal seed={} navi={} vv={} a0iw_seen={} a0vq_seen={} a0iw_carriers={} \
             qualifying_units={} royal_procs=NA(core_uncounted)",
            run.seed,
            run.navi_chosen.as_deref().unwrap_or("none"),
            state.vv,
            run.a0iw_seen,
            run.a0vq_seen,
            royal_carriers,
            qualifying,
        );
        println!(
            "  board seed={} round25 {}",
            run.seed,
            run.board25
                .as_deref()
                .unwrap_or("r=none top_tier=0 army=[never reached round 25] tt=[]"),
        );
        println!("  board seed={} death {}", run.seed, run.board_final);
        if let Some(window) = run.windows.iter().find(|window| window.round == 30) {
            println!(
                "  boss30 seed={} raw={} spawn_hp={:.0} armor={:.2} hp_left={:.0} killed={} \
                 army={} volley={:.0} round_dmg={:.0}",
                run.seed,
                window.raw,
                window.spawn_hp,
                window.armor,
                window.hp_after,
                !window.alive_after,
                window.army,
                window.volley,
                window.round_dmg,
            );
        } else {
            println!("  boss30 seed={} raw=none hp_left=NA", run.seed);
        }
        for window in &run.windows {
            trace_lines.push(format!(
                "  window seed={} round={} raw={} spawn_hp={:.0} armor={:.2} army={} \
                 volley={:.0} round_dmg={:.0} dmg_ratio={:.3} killed={}",
                run.seed,
                window.round,
                window.raw,
                window.spawn_hp,
                window.armor,
                window.army,
                window.volley,
                window.round_dmg,
                window.round_dmg / window.spawn_hp.max(1.0),
                !window.alive_after,
            ));
        }
        for (raw, boss) in &run.bosses {
            trace_lines.push(format!(
                "  boss seed={} raw={} round={}..{} armor={:.2} hp_spawn={:.0} hp_left={:.0} \
                 killed={} volley_at_armor={:.0} round_dmg_at_armor={:.0} rounds_fought={}",
                run.seed,
                raw,
                boss.first_round,
                boss.last_round,
                boss.armor,
                boss.full_hp,
                boss.last_hp,
                boss.killed,
                volley(state, boss.armor),
                est_round_damage(state, boss.armor, boss.last_round),
                boss.last_round.saturating_sub(boss.first_round) + 1,
            ));
        }
    }

    for line in &trace_lines {
        println!("{line}");
    }
    println!("royal-first clears={clears}/{total}");
}
