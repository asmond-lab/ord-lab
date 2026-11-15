//! Cross-entropy search at FAMILY granularity: does CEM find a winning family order?
//!
//! `family_needle` established the shape of this needle. At token granularity a random priority
//! vector clears 0/400; every encoded winner sits in a *family* order (one rank per clause of
//! `rank_of(_, false)`), and a random family order clears at ~14%. This example asks the search
//! question that follows: can CEM, scoring finished policies on the map's own win/loss, climb from
//! an order-free start into that 14% set?
//!
//! # Search space, and why it is decoded
//!
//! [`or_ordr_learn::cem::run_cem`] samples `mean + sigma*N(0,1)` per slot and refits on the elite.
//! Sampling the 1,147 token identity slots would not respect the family constraint (two tokens of
//! one clause could receive different weights), so the draw is confined to one **carrier slot per
//! populated family** and the candidate is decoded by copying the carrier value onto every token
//! identity slot that `rank_of(token, false)` maps to that family. Unranked tokens (rank 99) keep
//! weight `0.0`, i.e. below every ranked family, exactly as `priority_encode`'s `family-flat` arm.
//!
//! The carrier value is `CEILING + draw`, with the initial mean at `CEILING`. That offset keeps
//! every ranked family above the `0.0` unranked anchor: a negative family weight would fall
//! *below* the 975 unranked tokens and describe a different policy space (one that prefers an
//! unranked action to a ranked clause), not a family order. What the search varies, then, is the
//! per-family weight - dominated by but not identical to the induced family order, because the
//! gap to the unranked `0.0` anchor also moves with the draw. The reference arm
//! (`CEILING - rank_of(_, false)`) is inside the space, and the initial mean is the constant
//! `CEILING` on every carrier, i.e. an all-tied order.
//!
//! # Self-check
//!
//! `self_check` fails loudly if the decode drifts from `rank_of`: it compares `decode` output to
//! `CEILING - rank_of(token, false)` token by token and replays the reference order on
//! `CHECK_SEEDS`, where `family_needle`'s `family-flat` arm reports 10/10.
//!
//! # Seeds
//!
//! * vocabulary: `2500..2510` (probe play only, never scored)
//! * selection: `3000..=3003`
//! * training report: `3000..=3019`
//! * holdout: `5000..=5099` (never used to select)
//!
//! `600..=619` is *not* used: `notes/cem_train_lane.md` records that it was the candidate panel at
//! one point, so `cem_bootstrap`'s "holdout" comment for it is contested in this tree.
//!
//! Run: `cargo run --release -p or-ordr-learn --example family_cem -- --population 24 \
//!       --generations 24`

use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::time::Instant;

use or_ordr_core::env::{Action, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::cem::{argmax_episode, sample_candidate_masked, CemConfig};
use or_ordr_learn::linear::{feature_vector_str, LinearSoftmaxPolicy, Observation};
use or_ordr_learn::{Sim, FEATURE_WIDTH};

/// Probe-play band used only to enumerate the token vocabulary.
const VOCAB_SEEDS: Range<u64> = 2500..2510;
/// The band `family_needle`'s `family-flat` reference arm scores 10/10 on. Instrument check only.
const CHECK_SEEDS: Range<u64> = 2004..2014;
/// CEM selection band. Two seeds, matching the two-seed needle `family_needle` measured (56/400
/// orders clear both).
const SELECT_SEEDS: [u64; 2] = [3000, 3001];
/// Reported training rate of the final policy (superset of `SELECT_SEEDS`).
const TRAIN_SEEDS: Range<u64> = 3000..3020;
/// Held out: never scored by the search, only at the end.
const HOLDOUT_SEEDS: Range<u64> = 5000..5100;

/// `cem_bootstrap`/`priority_encode` budget: a clear lands at round 41 and needs > 2,500 steps.
const MAX_STEPS: usize = 12_000;
/// `wisp_probe::STALL_LIMIT`: consecutive equal observations that mean nothing is moving.
const STALL_LIMIT: usize = 400;
/// `priority_encode`'s offset: puts unranked tokens (weight 0.0) below every ranked token.
const CEILING: f64 = 100.0;
/// `rank_of`'s "not in the probe's list" bucket.
const UNRANKED: usize = 99;

/// `wisp_probe::probe_config`, verbatim including `wisp_track = "held"` (the map the reference
/// numbers were measured on).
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

/// `wisp_probe::choose`: the first legal token in the probe's fixed priority order.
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

/// Whether the probe's list ranks this token, and at what priority (lower runs first).
///
/// `with_sub_order = false` collapses each clause to one rank, which is the family granularity.
fn rank_of(token: &str, with_sub_order: bool) -> f64 {
    let sub = |index: f64| if with_sub_order { index } else { 0.0 };
    if token == "open_evolution" {
        0.0
    } else if token.starts_with("fuse:") {
        1.0
    } else if token == "open_wisp" {
        2.0
    } else if token.starts_with("select_wisp:") {
        3.0
    } else if token.starts_with("trait:") {
        4.0
    } else if token.starts_with("research:") {
        5.0
    } else if token == "buy_h0ax" {
        6.0
    } else if token == "buy_h0aw" {
        7.0
    } else if token == "buy_h0az" {
        8.0 + sub(0.0)
    } else if token == "buy_h06f" {
        8.0 + sub(0.5)
    } else if token == "buy_supply" {
        9.0
    } else if token == "buy_wood" {
        10.0
    } else if token.starts_with("wildcard") || token.starts_with("dig") {
        11.0
    } else if token == "open_e01A:Gc" {
        12.0 + sub(0.0)
    } else if token == "open_e01A:mc" {
        12.0 + sub(0.3)
    } else if token == "open_e01A:rc" {
        12.0 + sub(0.6)
    } else if token.starts_with("open_e01A:") {
        13.0
    } else if token.starts_with("open_e0") {
        14.0
    } else if token == "navi:gPo:3" {
        15.0 + sub(0.0)
    } else if token == "navi:gPo:2" {
        15.0 + sub(0.3)
    } else if token == "navi:gPo:1" {
        15.0 + sub(0.6)
    } else if token.starts_with("navi:") {
        16.0
    } else if token == "advance" {
        17.0
    } else {
        99.0
    }
}

fn family_of(token: &str) -> usize {
    rank_of(token, false) as usize
}

/// Every observable resource, so a repeated fingerprint really proves nothing moves.
fn fingerprint_of(observation: &Observation) -> Vec<i64> {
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

/// Play one episode with the probe's fixed order, returning `(won, tokens, observations)`.
fn play_probe_order(seed: u64) -> (bool, BTreeSet<String>, Vec<Observation>) {
    let mut env = make_env(seed);
    let mut seen_tokens: BTreeSet<String> = BTreeSet::new();
    let mut observations: Vec<Observation> = Vec::new();
    let mut steps = 0usize;
    let mut last_key: Option<Vec<i64>> = None;
    let mut quiet = 0usize;
    while steps < MAX_STEPS {
        let observation = Sim::observe(&mut env);
        let legal: Vec<String> = env.mask().actions;
        seen_tokens.extend(legal.iter().cloned());
        if steps.is_multiple_of(40) && observations.len() < 24 {
            observations.push(observation.clone());
        }
        let key = fingerprint_of(&observation);
        if Some(&key) == last_key.as_ref() {
            quiet += 1;
            if quiet >= STALL_LIMIT {
                return (false, seen_tokens, observations);
            }
        } else {
            quiet = 0;
            last_key = Some(key);
        }
        let Some(token) = choose(&legal).map(str::to_owned) else {
            return (false, seen_tokens, observations);
        };
        let action = Action::from_token(&token).expect("mask tokens parse");
        env.step(&action);
        steps += 1;
        if env.state.terminated() {
            return (env.state.result().win, seen_tokens, observations);
        }
    }
    (false, seen_tokens, observations)
}

#[derive(Clone, Copy, Debug)]
struct Outcome {
    won: bool,
    round: u32,
    stalled: bool,
    /// `win && line.len() == 0` at termination, i.e. `EpisodeResult::ucz_strict`.
    unit_count_zero: bool,
}

/// One episode under the policy's argmax. Uses [`argmax_episode`] one step at a time (the same
/// scorer `cem` uses) so the terminal line count and end round stay observable.
fn play(policy: &LinearSoftmaxPolicy, seed: u64) -> Outcome {
    let mut env = make_env(seed);
    let mut last_key: Option<Vec<i64>> = None;
    let mut quiet = 0usize;
    let mut steps = 0usize;
    while steps < MAX_STEPS {
        let observation = Sim::observe(&mut env);
        let key = fingerprint_of(&observation);
        if Some(&key) == last_key.as_ref() {
            quiet += 1;
            if quiet >= STALL_LIMIT {
                return Outcome {
                    won: false,
                    round: observation.round as u32,
                    stalled: true,
                    unit_count_zero: false,
                };
            }
        } else {
            quiet = 0;
            last_key = Some(key);
        }
        let won = match argmax_episode(&mut env, policy, 1) {
            Ok(won) => won,
            Err(error) => {
                eprintln!("argmax_episode error at round {}: {error:?}", observation.round);
                return Outcome {
                    won: false,
                    round: observation.round as u32,
                    stalled: false,
                    unit_count_zero: false,
                };
            }
        };
        steps += 1;
        if env.state.terminated() {
            let result = env.state.result();
            return Outcome {
                won,
                round: env.state.round,
                stalled: false,
                unit_count_zero: result.ucz_strict,
            };
        }
    }
    Outcome {
        won: false,
        round: Sim::observe(&mut env).round as u32,
        stalled: false,
        unit_count_zero: false,
    }
}

fn outcomes(weights: &[f64], seeds: &[u64]) -> Vec<Outcome> {
    let policy = LinearSoftmaxPolicy::with_weights(weights.to_vec()).expect("width");
    seeds.par_iter().map(|&seed| play(&policy, seed)).collect()
}

fn clear_count(weights: &[f64], seeds: &[u64]) -> usize {
    outcomes(weights, seeds)
        .iter()
        .filter(|outcome| outcome.won)
        .count()
}

/// The decoded family space: one carrier slot per populated family.
struct FamilySpace {
    /// Populated family ranks, ascending; `families[pos]` is the rank of candidate value `pos`.
    families: Vec<usize>,
    /// Token identity slots `(slot, family position)` at family granularity.
    slots: Vec<(usize, usize)>,
    /// Carrier slot per family position (the slot the draw lives in).
    carriers: Vec<usize>,
    /// Token -> identity slot, kept so the self-check can compare token by token.
    identity: BTreeMap<String, usize>,
}

impl FamilySpace {
    /// Spread the carrier values over every token identity slot. Unranked tokens stay `0.0`.
    fn decode(&self, raw: &[f64]) -> Vec<f64> {
        let mut weights = vec![0.0; FEATURE_WIDTH];
        for &(slot, position) in &self.slots {
            weights[slot] = raw[self.carriers[position]];
        }
        weights
    }

    fn family_order(&self, raw: &[f64]) -> Vec<(usize, f64)> {
        let mut order: Vec<(usize, f64)> = self
            .families
            .iter()
            .enumerate()
            .map(|(position, &rank)| (rank, raw[self.carriers[position]]))
            .collect();
        order.sort_by(|a, b| b.1.total_cmp(&a.1));
        order
    }
}

/// Derive the identity slots at family granularity, by calling `rank_of` (never a typed table).
fn build_space(tokens: &[String], rows: &[Vec<Vec<f64>>]) -> (FamilySpace, Vec<String>) {
    let mut identity: BTreeMap<String, usize> = BTreeMap::new();
    let mut unencodable: Vec<String> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let family = family_of(token);
        let mut found = None;
        'slot: for slot in 0..FEATURE_WIDTH {
            for row in &rows[index] {
                if row[slot] != 1.0 {
                    continue 'slot;
                }
            }
            for (other, other_rows) in rows.iter().enumerate() {
                if other == index || family_of(&tokens[other]) == family {
                    continue;
                }
                for row in other_rows {
                    if row[slot] == 1.0 {
                        continue 'slot;
                    }
                }
            }
            found = Some(slot);
            break;
        }
        match found {
            Some(slot) => {
                identity.insert(token.clone(), slot);
            }
            None => unencodable.push(token.clone()),
        }
    }

    let mut families: Vec<usize> = identity
        .keys()
        .map(|token| family_of(token))
        .filter(|&family| family != UNRANKED)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    families.sort_unstable();
    let position: BTreeMap<usize, usize> = families
        .iter()
        .enumerate()
        .map(|(position, &rank)| (rank, position))
        .collect();
    let mut slots: Vec<(usize, usize)> = Vec::new();
    let mut carriers: Vec<usize> = vec![usize::MAX; families.len()];
    let mut examples: BTreeMap<usize, String> = BTreeMap::new();
    for token in identity.keys() {
        let family = family_of(token);
        if family == UNRANKED {
            continue;
        }
        let slot = identity[token];
        slots.push((slot, position[&family]));
        let carrier = &mut carriers[position[&family]];
        if *carrier == usize::MAX || slot < *carrier {
            *carrier = slot;
        }
        examples.entry(family).or_insert_with(|| token.clone());
    }
    for (&family, example) in &examples {
        println!(
            "  family {:>2}: tokens={:>3} carrier_slot={:>4} example={example}",
            family,
            slots.iter().filter(|&&(_, pos)| families[pos] == family).count(),
            carriers[position[&family]],
        );
    }
    let mut unique = carriers.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(
        unique.len(),
        carriers.len(),
        "two families share a carrier slot: the decode would collapse them"
    );

    // A token with no slot of its own still owns a feature vector. If that vector is `1.0` on a
    // carrier, the token inherits that family's weight from the decode without being assigned one -
    // a leak the reference encoding shares, so it is reported rather than forbidden.
    let carrier_set: BTreeSet<usize> = carriers.iter().copied().collect();
    let mut leaks = 0usize;
    for token in &unencodable {
        let index = tokens.iter().position(|candidate| candidate == token).expect("known");
        if rows[index]
            .iter()
            .any(|row| row.iter().enumerate().any(|(slot, value)| *value == 1.0 && carrier_set.contains(&slot)))
        {
            leaks += 1;
        }
    }
    println!(
        "unencodable tokens that still read a carrier slot (inherit a family weight): {leaks}/{}",
        unencodable.len()
    );
    (
        FamilySpace {
            families,
            slots,
            carriers,
            identity,
        },
        unencodable,
    )
}

/// Fail loudly if the decode drifts from `rank_of`, then replay the reference order.
fn self_check(space: &FamilySpace) {
    // Structural: decode(CEILING - rank) must equal `CEILING - rank_of(token, false)` on every
    // token identity slot, i.e. the decoder's family lookup must agree with `rank_of` exactly.
    let mut reference = vec![0.0; FEATURE_WIDTH];
    for (position, &rank) in space.families.iter().enumerate() {
        reference[space.carriers[position]] = CEILING - rank as f64;
    }
    let decoded = space.decode(&reference);
    let mut drift = 0usize;
    // Only encodable tokens own an identity slot; the rest never receive a weight at all and are
    // reported separately by `build_space`.
    for (token, slot) in &space.identity {
        let expected = match family_of(token) {
            UNRANKED => 0.0,
            rank => CEILING - rank as f64,
        };
        if decoded[*slot] != expected {
            drift += 1;
        }
    }
    if drift > 0 {
        panic!(
            "SELF-CHECK FAILED: decode drifted from rank_of on {drift}/{} ranked tokens",
            space.slots.len()
        );
    }
    println!("SELF-CHECK: decode drift vs rank_of(_, false) = {drift} tokens");

    // Behavioural: the reference family order must clear CHECK_SEEDS, or the instrument is broken.
    let clears = clear_count(&decoded, &CHECK_SEEDS.collect::<Vec<_>>());
    println!("family-flat reference order on {CHECK_SEEDS:?} = {clears}/10");
    if clears != 10 {
        panic!(
            "SELF-CHECK FAILED: the family-flat reference order clears {clears}/10 on \
             {CHECK_SEEDS:?}, but family_needle reports 10/10 - the decode or harness differs"
        );
    }
}

fn arg(name: &str, default: usize) -> usize {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|value| value == name)
        .and_then(|index| args.get(index + 1))
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn arg_f64(name: &str, default: f64) -> f64 {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|value| value == name)
        .and_then(|index| args.get(index + 1))
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn main() {
    let started = Instant::now();
    let population = arg("--population", 24);
    let generations = arg("--generations", 24);
    let sigma = arg_f64("--sigma", 1.5);
    let budget = arg("--budget", population * generations);
    let density = arg("--density", 400);
    let correlate = arg("--correlate", 120);
    let cem_seed = arg("--cem-seed", 0x0FA1_0001) as u64;

    // --- Vocabulary: every token the probe ever sees as legal, from real play -----------------
    let mut universe: BTreeSet<String> = BTreeSet::new();
    let mut observations: Vec<Observation> = Vec::new();
    let mut probe_clears = 0u32;
    for seed in VOCAB_SEEDS {
        let (won, tokens, obs) = play_probe_order(seed);
        if won {
            probe_clears += 1;
        }
        universe.extend(tokens);
        for observation in obs {
            if observations.len() < 24 {
                observations.push(observation);
            }
        }
    }
    let tokens: Vec<String> = universe.iter().cloned().collect();
    println!(
        "vocabulary: probe clears on {VOCAB_SEEDS:?} = {probe_clears}/10, distinct legal tokens = {}",
        tokens.len()
    );

    let rows: Vec<Vec<Vec<f64>>> = tokens
        .par_iter()
        .map(|token| {
            observations
                .iter()
                .map(|observation| feature_vector_str(observation, token).to_vec())
                .collect()
        })
        .collect();

    let (space, unencodable) = build_space(&tokens, &rows);
    let history: BTreeMap<usize, usize> = tokens
        .iter()
        .fold(BTreeMap::new(), |mut history, token| {
            *history.entry(family_of(token)).or_insert(0) += 1;
            history
        });
    println!(
        "tokens per family rank (over the whole vocabulary): {history:?}"
    );
    println!(
        "families populated = {:?}, encodable ranked tokens = {}, unencodable = {}",
        space.families,
        space.slots.len(),
        unencodable.len()
    );

    self_check(&space);

    // --- CEM over the family carriers --------------------------------------------------------
    // `run_cem` samples in weight space, so the one-slot-per-family mask IS the family
    // constraint: no two tokens of a family can receive different draws.
    let mask: Vec<bool> = {
        let mut mask = vec![false; FEATURE_WIDTH];
        for &slot in &space.carriers {
            mask[slot] = true;
        }
        mask
    };
    let initial: Vec<f64> = {
        let mut mean = vec![0.0; FEATURE_WIDTH];
        for &slot in &space.carriers {
            mean[slot] = CEILING;
        }
        mean
    };
    let config = CemConfig {
        population,
        elite_frac: 0.25,
        sigma,
        sigma_floor: 0.02,
        episodes_per_candidate: SELECT_SEEDS.len(),
        search_slots: Some(space.carriers.clone()),
        sigma_flare: 1.5,
        sigma_ceiling: 8.0,
    };
    let mut evaluated = 0usize;
    let mut first_clear: Option<usize> = None;
    let mut first_full: Option<usize> = None;
    let selection: Vec<u64> = SELECT_SEEDS.to_vec();
    let (raw_policy, reports) = or_ordr_learn::cem::run_cem(
        FEATURE_WIDTH,
        &config,
        cem_seed,
        generations,
        &initial,
        |raw| {
            let weights = space.decode(raw);
            let wins = clear_count(&weights, &selection);
            evaluated += 1;
            if wins > 0 && first_clear.is_none() {
                first_clear = Some(evaluated);
            }
            if wins == selection.len() && first_full.is_none() {
                first_full = Some(evaluated);
            }
            Ok(wins as f64 / selection.len() as f64)
        },
    )
    .expect("cem");

    println!(
        "\nCEM: population={population} generations={generations} sigma={sigma} \
         selection={SELECT_SEEDS:?} sampled_dims={}",
        reports.first().map_or(0, |report| report.sampled_dims)
    );
    println!("gen | best | mean | elite | sigma");
    for report in &reports {
        println!(
            "{:>3} | {:.4} | {:.4} | {:.4} | {:.4}",
            report.generation, report.best_score, report.mean_score, report.elite_score, report.sigma
        );
    }
    println!(
        "CEM scored {evaluated} candidates ({} episodes); first clear at candidate {:?}, \
         first 2/2 at candidate {:?}",
        evaluated * selection.len(),
        first_clear,
        first_full
    );

    // --- Plain random shooting at the same budget -------------------------------------------
    let random_raw: Vec<Vec<f64>> = (0..budget)
        .map(|candidate| {
            sample_candidate_masked(&initial, sigma, 0xFA11_0BEE, 0, candidate, Some(&mask))
        })
        .collect();
    let random_scores: Vec<usize> = random_raw
        .par_iter()
        .map(|raw| clear_count(&space.decode(raw), &selection))
        .collect();
    let random_first_clear = random_scores.iter().position(|&wins| wins > 0);
    let random_first_full = random_scores
        .iter()
        .position(|&wins| wins == selection.len());
    let mut histogram = vec![0usize; selection.len() + 1];
    for wins in &random_scores {
        histogram[*wins] += 1;
    }
    let best_random = random_scores
        .iter()
        .enumerate()
        .max_by_key(|(_, wins)| **wins)
        .map(|(index, _)| index)
        .expect("budget > 0");
    println!(
        "\nrandom shooting: {budget} candidates, wins histogram (wins: candidates) = {histogram:?}"
    );
    println!(
        "first clear at candidate {:?}, first 2/2 at candidate {:?}, best wins = {}",
        random_first_clear.map(|index| index + 1),
        random_first_full.map(|index| index + 1),
        random_scores[best_random]
    );

    // --- How dense is the family-order set at this band? A uniform random family order is what
    // `initial_mean + sigma*N(0,1)` produces on the carriers, so this is the same draw CEM's first
    // generation uses - at a larger budget, to estimate the density rather than to search.
    if density > 0 {
        let order_scores: Vec<usize> = (0..density)
            .into_par_iter()
            .map(|candidate| {
                let raw = sample_candidate_masked(
                    &initial,
                    sigma,
                    0xFA11_DE05,
                    0,
                    candidate,
                    Some(&mask),
                );
                clear_count(&space.decode(&raw), &selection)
            })
            .collect();
        let mut density_hist = vec![0usize; selection.len() + 1];
        for wins in &order_scores {
            density_hist[*wins] += 1;
        }
        let both = density_hist[selection.len()];
        let any = order_scores.iter().filter(|&&wins| wins > 0).count();
        println!(
            "family-order density on {SELECT_SEEDS:?}: {both}/{density} clear both ({:.2}%), \
             {any}/{density} clear at least one; histogram = {density_hist:?}",
            100.0 * both as f64 / density as f64
        );
    }

    // --- Final evaluation: training report band and the untouched holdout --------------------
    let train: Vec<u64> = TRAIN_SEEDS.collect();
    let holdout: Vec<u64> = HOLDOUT_SEEDS.collect();
    let cem_weights = space.decode(&raw_policy.weights);
    let random_weights = space.decode(&random_raw[best_random]);

    for (label, weights, raw) in [
        ("CEM best", &cem_weights, &raw_policy.weights),
        ("random best", &random_weights, &random_raw[best_random]),
    ] {
        let train_outcomes = outcomes(weights, &train);
        let hold_outcomes = outcomes(weights, &holdout);
        let train_wins = train_outcomes.iter().filter(|o| o.won).count();
        let hold_wins = hold_outcomes.iter().filter(|o| o.won).count();
        let hold_ucz = hold_outcomes.iter().filter(|o| o.unit_count_zero).count();
        let hold_stalled = hold_outcomes.iter().filter(|o| o.stalled).count();
        let train_ucz = train_outcomes.iter().filter(|o| o.unit_count_zero).count();
        println!(
            "\n{label}: train {TRAIN_SEEDS:?} = {train_wins}/{} clears, {train_ucz} ucz",
            train.len()
        );
        println!(
            "{label}: holdout {HOLDOUT_SEEDS:?} = {hold_wins}/{} clears ({:.4}), {hold_ucz} ucz \
             ({:.4}), {hold_stalled} stalled in a state cycle",
            holdout.len(),
            hold_wins as f64 / holdout.len() as f64,
            hold_ucz as f64 / holdout.len() as f64
        );
        let mut rounds: Vec<u32> = hold_outcomes
            .iter()
            .filter(|outcome| outcome.won)
            .map(|outcome| outcome.round)
            .collect();
        rounds.sort_unstable();
        println!(
            "{label}: end round on holdout clears min/median/max = {:?}/{:?}/{:?}",
            rounds.first(),
            rounds.get(rounds.len() / 2),
            rounds.last()
        );
        let order = space.family_order(raw);
        let order_text: Vec<String> = order
            .iter()
            .map(|(rank, value)| format!("{rank}({value:.2})"))
            .collect();
        println!("{label}: induced family order = {}", order_text.join(" > "));
    }

    // --- Does the selection band predict the holdout? ----------------------------------------
    // The search only ever sees `SELECT_SEEDS`, and the final number comes from a disjoint band. If
    // clearing the selection pair said nothing about the holdout, the final 100/100 could be a
    // property of a lucky draw rather than of the order found. Sample `correlate` random family
    // orders (drawn, never selected - the holdout stays clean) and cross-tabulate clearing the
    // selection pair against clearing the first holdout pair.
    if correlate > 0 {
        let hold_pair: [u64; 2] = [HOLDOUT_SEEDS.start, HOLDOUT_SEEDS.start + 1];
        let rows: Vec<(usize, usize, Vec<f64>)> = (0..correlate)
            .into_par_iter()
            .map(|candidate| {
                let raw = sample_candidate_masked(
                    &initial,
                    sigma,
                    0xFA11_C0DE,
                    0,
                    candidate,
                    Some(&mask),
                );
                let weights = space.decode(&raw);
                (clear_count(&weights, &selection), clear_count(&weights, &hold_pair), weights)
            })
            .collect();
        let mut both = 0usize;
        let mut selection_only = 0usize;
        let mut holdout_only = 0usize;
        let mut neither = 0usize;
        for (selection_wins, hold_wins, _) in &rows {
            match (*selection_wins > 0, *hold_wins > 0) {
                (true, true) => both += 1,
                (true, false) => selection_only += 1,
                (false, true) => holdout_only += 1,
                (false, false) => neither += 1,
            }
        }
        println!(
            "\nselection-vs-holdout on {correlate} random family orders \
             (selection {SELECT_SEEDS:?}, holdout pair {hold_pair:?}):"
        );
        println!(
            "  both: {both}, selection only: {selection_only}, holdout only: {holdout_only}, \
             neither: {neither}"
        );
        // Full-band rate for every drawn order that cleared the selection pair: this is the
        // generalisation the search actually relies on, measured on orders it did not pick.
        let clearing: Vec<&Vec<f64>> = rows
            .iter()
            .filter(|(selection_wins, _, _)| *selection_wins > 0)
            .map(|(_, _, weights)| weights)
            .collect();
        let full: Vec<usize> = clearing
            .par_iter()
            .map(|weights| clear_count(weights, &holdout))
            .collect();
        let mean = full.iter().sum::<usize>() as f64 / full.len().max(1) as f64;
        println!(
            "  of the {} drawn orders that cleared selection: mean holdout clears = {mean:.2}/{}, \
             all-clear: {}",
            full.len(),
            holdout.len(),
            full.iter().filter(|wins| **wins == holdout.len()).count()
        );
    }

    println!("\nelapsed {:?}", started.elapsed());
}
