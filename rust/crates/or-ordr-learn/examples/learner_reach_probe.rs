//! LEARNER-REACH: does `wisp_probe`'s winning priority order still win when it can only choose
//! from the action list the learner actually sees?
//!
//! `wisp_probe` reads `env.mask().actions` - the raw mask. The learner never does: `Sim::legal_actions`
//! runs `prioritize`, which drops every token `action_supported` does not know (`linear.rs:798`).
//! That filter has no branch for `kc_cast:*` or `alchemy:*`, while `env.rs` emits and decodes both.
//! This probe replays the exact same order against the filtered list and reports the clear rate.
//!
//! Protocol per step: `Sim::observe` for the fingerprint, `env.mask().actions` for the raw list,
//! `Sim::legal_actions` for the learner list (both before stepping), then `Sim::step`.
//!
//! Run: `cargo run --release -p or-ordr-learn --example learner_reach_probe`

use std::collections::{BTreeMap, BTreeSet};

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, Observation};
use or_ordr_learn::Sim;

/// The band `wisp_probe` reports 10/10 on.
const SEEDS: std::ops::Range<u64> = 2000..2010;

/// Matches `priority_encode`: a stall is proved by a repeated fingerprint, not by budget.
const MAX_STEPS: usize = 12_000;

/// `priority_encode::STALL_LIMIT`: consecutive equal fingerprints that mean nothing is consumed.
const STALL_LIMIT: usize = 400;

/// `wisp_probe::probe_config`, verbatim.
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

fn make_env(seed: u64) -> EpisodeEnv {
    let mut env = EpisodeEnv::new(probe_config(seed));
    Sim::reset(&mut env, seed);
    env
}

/// `wisp_probe::choose`, verbatim: the first legal token in the probe's fixed priority order.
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

/// Every observable resource, so a repeated fingerprint really proves a cycle.
fn fingerprint(observation: &Observation) -> Vec<i64> {
    vec![
        i64::from(observation.round as u32),
        observation.gold as i64,
        observation.wood as i64,
        observation.army_size as i64,
        observation.line_count as i64,
        observation.deaths as i64,
        observation.select_wisps as i64,
        observation.held_wisps as i64,
        observation.stock_supply as i64,
        observation.wood_stock as i64,
        observation.fusions_total as i64,
        observation.high_won as i64,
        observation.high_stock as i64,
        observation.trait_points as i64,
        observation.story_stage as i64,
        (observation.story_hp_frac * 1000.0) as i64,
        observation.fuses_this_round as i64,
        observation.fusion_counters_total as i64,
        observation.unique_dig_stack as i64,
        observation.berries as i64,
    ]
}

fn prefix(token: &str) -> &str {
    token.split(':').next().unwrap_or(token)
}

struct SeedRun {
    seed: u64,
    won: bool,
    round: u32,
    stalled: bool,
    steps: usize,
    tokens_seen: usize,
    /// Raw-mask tokens `prioritize` removed, summed over every sampled state of this seed.
    dropped: BTreeMap<String, usize>,
    /// Distinct dropped tokens, so the per-prefix counts have a denominator.
    dropped_distinct: BTreeSet<String>,
    dropped_states: usize,
    /// The state the run stopped at (stall or terminal), raw mask and both choices.
    stop_round: u32,
    stop_raw: Vec<String>,
    stop_legal_len: usize,
    stop_raw_choice: Option<String>,
    stop_legal_choice: Option<String>,
    stop_reason: &'static str,
    /// Steps where the raw-mask order and the filtered order picked a different token.
    pick_divergences: usize,
    /// The first such divergence: `(round, raw_pick, legal_pick)`.
    first_divergence: Option<(u32, String, String)>,
}

fn run_seed(seed: u64) -> SeedRun {
    let mut env = make_env(seed);
    let mut steps = 0usize;
    let mut stalled = false;
    let mut seen_tokens: BTreeSet<String> = BTreeSet::new();
    let mut dropped: BTreeMap<String, usize> = BTreeMap::new();
    let mut dropped_distinct: BTreeSet<String> = BTreeSet::new();
    let mut dropped_states = 0usize;
    let mut last_key: Option<Vec<i64>> = None;
    let mut quiet = 0usize;
    let mut stop_round = 0u32;
    let mut stop_raw: Vec<String> = Vec::new();
    let mut stop_legal_len = 0usize;
    let mut stop_raw_choice: Option<String> = None;
    let mut stop_legal_choice: Option<String> = None;
    let mut stop_reason = "budget";
    let mut pick_divergences = 0usize;
    let mut first_divergence: Option<(u32, String, String)> = None;

    while steps < MAX_STEPS {
        let observation = Sim::observe(&mut env);
        let key = fingerprint(&observation);
        if Some(&key) == last_key.as_ref() {
            quiet += 1;
            if quiet >= STALL_LIMIT {
                stalled = true;
                break;
            }
        } else {
            quiet = 0;
            last_key = Some(key);
        }

        // Both lists at the same state, neither mutating progress: raw mask first, then the
        // learner's filtered+sorted list, exactly as `priority_encode` warns to do.
        let raw: Vec<String> = env.mask().actions;
        let legal: Vec<ActionId> = Sim::legal_actions(&mut env);
        let legal_strs: Vec<String> = legal.iter().map(|action| action.as_str().to_owned()).collect();

        // Drop accounting: raw minus legal, by prefix.
        let legal_set: BTreeSet<&str> = legal_strs.iter().map(String::as_str).collect();
        dropped_states += 1;
        for token in &raw {
            if !legal_set.contains(token.as_str()) {
                *dropped.entry(prefix(token).to_owned()).or_insert(0) += 1;
                dropped_distinct.insert(token.clone());
            }
        }

        seen_tokens.extend(legal_strs.iter().cloned());

        stop_round = observation.round as u32;
        stop_raw = raw.clone();
        stop_legal_len = legal_strs.len();
        stop_raw_choice = choose(&raw).map(str::to_owned);
        let Some(token) = choose(&legal_strs).map(str::to_owned) else {
            stop_reason = "empty-legal";
            break;
        };
        stop_legal_choice = Some(token.clone());

        if let (Some(raw_pick), legal_pick) = (&stop_raw_choice, &token) {
            if raw_pick != legal_pick {
                pick_divergences += 1;
                if first_divergence.is_none() {
                    first_divergence = Some((stop_round, raw_pick.clone(), legal_pick.clone()));
                }
            }
        }

        let result = Sim::step(&mut env, ActionId::new(&token));
        steps += 1;
        if result.done {
            stop_reason = if result.info.won {
                "won"
            } else if result.info.lost {
                "lost"
            } else {
                "done"
            };
            break;
        }
        if !result.info.accepted {
            stop_reason = "rejected";
            break;
        }
    }

    let state = &env.state;
    SeedRun {
        seed,
        won: state.result().win,
        round: state.round,
        stalled,
        steps,
        tokens_seen: seen_tokens.len(),
        dropped,
        dropped_distinct,
        dropped_states,
        stop_round,
        stop_raw,
        stop_legal_len,
        stop_raw_choice,
        stop_legal_choice,
        stop_reason,
        pick_divergences,
        first_divergence,
    }
}

fn main() {
    let mut clears = 0u32;
    let mut runs: Vec<SeedRun> = Vec::new();

    for seed in SEEDS {
        let run = run_seed(seed);
        if run.won {
            clears += 1;
        }
        println!(
            "seed={} won={} round={} stalled={} steps={} tokens_seen={} \
             pick_divergences={} first_divergence={}",
            run.seed,
            run.won,
            run.round,
            run.stalled,
            run.steps,
            run.tokens_seen,
            run.pick_divergences,
            run.first_divergence.as_ref().map_or("none".to_owned(), |(round, raw, legal)| {
                format!("r{round} raw={raw} legal={legal}")
            }),
        );
        runs.push(run);
    }

    let total = runs.len();
    println!();

    // Whole-band drop accounting.
    let mut dropped: BTreeMap<String, usize> = BTreeMap::new();
    let mut distinct: BTreeSet<String> = BTreeSet::new();
    let mut states = 0usize;
    for run in &runs {
        for (name, count) in &run.dropped {
            *dropped.entry(name.clone()).or_insert(0) += count;
        }
        distinct.extend(run.dropped_distinct.iter().cloned());
        states += run.dropped_states;
    }
    let dropped_total: usize = dropped.values().sum();
    println!();
    println!(
        "dropped_by_prioritize={dropped_total} over {states} states, distinct_tokens={}",
        distinct.len()
    );
    for (name, count) in &dropped {
        println!("  dropped prefix={name} occurrences={count}");
    }
    let mut distinct_by_prefix: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for token in &distinct {
        distinct_by_prefix
            .entry(prefix(token))
            .or_default()
            .push(token.as_str());
    }
    for (name, tokens) in &distinct_by_prefix {
        let detail = if *name == "kc_cast" {
            // 8 aim points x 4 abilities: report the abilities and aim count, not 32 tokens.
            let mut abilities: BTreeSet<&str> = BTreeSet::new();
            let mut aims: BTreeSet<&str> = BTreeSet::new();
            for token in tokens {
                let parts: Vec<&str> = token.split(':').collect();
                if parts.len() == 4 {
                    abilities.insert(parts[1]);
                    aims.insert(&token[token.len() - parts[3].len()..]);
                }
            }
            format!(
                "abilities=[{}] aims=8 tokens={}",
                abilities.iter().cloned().collect::<Vec<_>>().join(","),
                tokens.len()
            )
        } else {
            tokens.join(",")
        };
        println!("  distinct prefix={name} count={} {detail}", tokens.len());
    }

    // The per-seed stop state: what the raw-mask order would have taken where the learner stopped.
    for run in &runs {
        let mut special: BTreeMap<&str, usize> = BTreeMap::new();
        for token in &run.stop_raw {
            if token.starts_with("kc_cast:") || token.starts_with("alchemy:") {
                *special.entry(prefix(token)).or_insert(0) += 1;
            }
        }
        let special = special
            .iter()
            .map(|(name, count)| format!("{name}x{count}"))
            .collect::<Vec<_>>()
            .join(",");
        println!(
            "stop seed={} reason={} round={} raw_len={} legal_len={} raw_choice={} legal_choice={} \
             raw_special={}",
            run.seed,
            run.stop_reason,
            run.stop_round,
            run.stop_raw.len(),
            run.stop_legal_len,
            run.stop_raw_choice.as_deref().unwrap_or("none"),
            run.stop_legal_choice.as_deref().unwrap_or("none"),
            if special.is_empty() { "none".to_owned() } else { special },
        );
        if let Some(token) = &run.stop_raw_choice {
            let marker = if token.starts_with("kc_cast:") || token.starts_with("alchemy:") {
                "LOAD-BEARING-CANDIDATE"
            } else {
                "supported"
            };
            println!(
                "  stop-raw-token seed={} token={} class={marker} pick_divergences={} \
                 first_divergence={}",
                run.seed,
                token,
                run.pick_divergences,
                run.first_divergence.as_ref().map_or("none".to_owned(), |(
                    round,
                    raw,
                    legal,
                )| format!("r{round} raw={raw} legal={legal}")),
            );
        }
    }

    println!();
    println!("learner-reachable clears={clears}/{total}");
}