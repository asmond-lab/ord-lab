//! Family-granularity needle measurement.
//!
//! `cem_bootstrap --needle 400` measures random *token*-level priority vectors and finds 0/400.
//! But `priority_encode`'s `family-flat` arm shows the winning order lives at *family*
//! granularity: 17 ranks, with every token of a clause sharing one rank. This example asks the
//! only question that follows: if the needle is drawn at family granularity instead of token
//! granularity, does the clear rate move?
//!
//! A random family order = a random permutation of the 17 clause ranks, encoded as
//! `weights[slot] = CEILING - rank` on each token's identity slot - the same encoding
//! `priority_encode` uses for `family-flat`, with the ranks shuffled instead of taken from the
//! probe's list. Unranked tokens stay at 0.0, i.e. below every ranked token, exactly as there.
//!
//! Run: `cargo run --release -p or-ordr-learn --example family_needle -- --count 400`

use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

use or_ordr_core::env::{Action, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::cem::argmax_episode;
use or_ordr_learn::linear::{feature_vector_str, LinearSoftmaxPolicy, Observation};
use or_ordr_learn::{Sim, FEATURE_WIDTH};

/// The band the parent asked about.
const SEEDS: std::ops::Range<u64> = 2004..2014;

/// Generous cap: a clear happens at round 41, and a stall is detected by round, not by budget.
const MAX_STEPS: usize = 12_000;

/// `wisp_probe::probe_config`, verbatim including `wisp_track = "held"`. The held-wisp track is the
/// whole point of that probe, so any config that omits it is measuring a different map.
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

/// Whether the probe's list ranks this token, and at what priority (lower runs first).
///
/// `with_sub_order` distinguishes the two encodings this file compares:
/// - `true`  : the probe's own within-clause order is preserved by distinct sub-ranks, i.e. the
///   `named(&[...])` lists and the royal ladder keep their sequence.
/// - `false` : every member of a clause shares one rank, which is all a per-family `-rank` gives.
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
        // Not in the probe's list: the probe would only reach it via the final `actions.first()`.
        99.0
    }
}

/// `wisp_probe::STALL_LIMIT`: consecutive equal keys that mean an action consumes nothing.
///
/// This must be *consecutive* repeats, never "this state was seen before". The environment is
/// stochastic - `EpisodeState.rng` is a `PyRandom` (`episode.rs:2818`) and `advance` rolls dice -
/// so a revisited state can diverge afterwards. Aborting on any revisit (which this file did in its
/// first revision) killed healthy runs at round 11 and reported 0/10 for an order that clears.
const STALL_LIMIT: usize = 400;

/// Play one episode by taking the probe's first-legal token. Returns `(won, end_round, stalled)`
/// plus every legal token seen, so the token universe comes from real play rather than a guess.
fn play_probe_order(seed: u64) -> (bool, u32, bool, BTreeSet<String>, Vec<Observation>) {
    let mut env = make_env(seed);
    let mut seen_tokens: BTreeSet<String> = BTreeSet::new();
    let mut observations: Vec<Observation> = Vec::new();
    let mut steps = 0usize;
    // `wisp_probe` reads `env.mask().actions` directly; `Sim::legal_actions` runs `prioritize`,
    // which drops unsupported tokens and re-sorts. The probe's `choose` depends on raw mask order,
    // so using the learner's filtered list would replay a different policy.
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
                return (
                    false,
                    observation.round as u32,
                    true,
                    seen_tokens,
                    observations,
                );
            }
        } else {
            quiet = 0;
            last_key = Some(key);
        }
        let Some(token) = choose(&legal).map(str::to_owned) else {
            return (
                false,
                observation.round as u32,
                false,
                seen_tokens,
                observations,
            );
        };
        let action = Action::from_token(&token).expect("mask tokens parse");
        let outcome = env.step(&action);
        steps += 1;
        if env.state.terminated() {
            let won = env.state.result().win;
            let round = env.state.round;
            return (won, round, false, seen_tokens, observations);
        }
        if !outcome.accepted {
            // `wisp_probe` counts these; a rejected token here would mean the harness diverged.
            return (
                false,
                observation.round as u32,
                false,
                seen_tokens,
                observations,
            );
        }
    }
    let observation = Sim::observe(&mut env);
    (
        false,
        observation.round as u32,
        false,
        seen_tokens,
        observations,
    )
}

/// Every observable resource, so a repeated fingerprint really proves a cycle.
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

/// Play one episode with a fixed weight vector under `argmax`. `(won, end_round, stalled)`.
fn play_argmax(seed: u64, weights: &[f64]) -> (bool, u32, bool) {
    let policy = LinearSoftmaxPolicy::with_weights(weights.to_vec()).expect("width");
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
                return (false, observation.round as u32, true);
            }
        } else {
            quiet = 0;
            last_key = Some(key);
        }
        // `argmax_episode` is the scorer under test; drive it one step at a time so the end round
        // is observable. Ties resolve to the first legal action, matching `act_argmax`.
        let won = match argmax_episode(&mut env, &policy, 1) {
            Ok(won) => won,
            Err(error) => {
                eprintln!(
                    "argmax_episode error at round {}: {error:?}",
                    observation.round
                );
                return (false, observation.round as u32, false);
            }
        };
        steps += 1;
        if won {
            return (true, env.state.round, false);
        }
        if env.state.terminated() {
            return (false, env.state.round, false);
        }
    }
    let observation = Sim::observe(&mut env);
    (false, observation.round as u32, false)
}

/// Print the first steps of one episode: the legal count, the chosen token, and its logit gap.
/// A round-1 termination under weights that should reproduce a 10/10 order has to be explained by
/// what the scorer actually chose, not by inspecting the weights.
#[allow(dead_code)] // kept from priority_encode: useful when a needle run needs a trace
fn trace_episode(seed: u64, weights: &[f64], label: &str) {
    let policy = LinearSoftmaxPolicy::with_weights(weights.to_vec()).expect("width");
    let mut env = make_env(seed);
    println!("\nTRACE {label} seed {seed}");
    for step in 0..14 {
        let observation = Sim::observe(&mut env);
        let legal = Sim::legal_actions(&mut env);
        let mask_len = env.mask().actions.len();
        let rows: Vec<Vec<f64>> = legal
            .iter()
            .map(|action| feature_vector_str(&observation, action.as_str()).to_vec())
            .collect();
        let index = policy.act_argmax(&rows).expect("argmax");
        let mut scored: Vec<(f64, String)> = legal
            .iter()
            .enumerate()
            .map(|(i, action)| {
                (
                    policy.score(&rows[i]).unwrap_or(f64::NEG_INFINITY),
                    action.as_str().to_owned(),
                )
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!(
            "  step {step} round {:.0} legal={} mask={} pick={} top3={:?}",
            observation.round,
            legal.len(),
            mask_len,
            legal[index].as_str(),
            &scored[..3.min(scored.len())]
        );
        let outcome = Sim::step(&mut env, legal[index].clone());
        if env.state.terminated() {
            println!(
                "  TERMINATED round={} won={} lost={} accepted={}",
                env.state.round,
                env.state.result().win,
                env.state.lost,
                outcome.info.accepted
            );
            return;
        }
    }
}

/// The clause rank `rank_of(token, false)` assigns, i.e. the family rank with no sub-order.
///
/// This MUST be derived from `rank_of(_, false)` itself rather than re-typed, so the family
/// granularity measured here is exactly the granularity `priority_encode`'s `family-flat` arm
/// scores at 10/10. An earlier revision hand-typed a 17-bucket map that merged `open_e01A:Gc`
/// with the other `open_e01A` tokens and every `navi:*` together; the reference arm then
/// scored 0/10 and the whole comparison was void.
fn family_of(token: &str) -> usize {
    rank_of(token, false) as usize
}

/// `rank_of` returns 99 for a token its list does not mention. Those stay at weight 0.0 in the
/// reference arm (below every ranked token), so the permutation never assigns them a rank either.
const UNRANKED: usize = 99;

fn is_ranked(token: &str) -> bool {
    family_of(token) != UNRANKED
}

/// `rank_of` returns 0..=17 plus 99 for unranked, so 18 ranked buckets.
const FAMILIES: usize = 18; // ranks 0..=17 (`advance` is 17); 99 = unranked

/// A deterministic permutation of `0..FAMILIES` from a counter (splitmix64 + Fisher-Yates).
fn permutation(seed: u64) -> Vec<usize> {
    let mut state = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let mut order: Vec<usize> = (0..FAMILIES).collect();
    for index in (1..FAMILIES).rev() {
        let swap = (next() % (index as u64 + 1)) as usize;
        order.swap(index, swap);
    }
    order
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str, default: usize| -> usize {
        args.iter()
            .position(|value| value == name)
            .and_then(|index| args.get(index + 1))
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    };
    let count = arg("--count", 400);

    // --- Token universe, taken from real play (same source as priority_encode) ----------------
    let mut universe: BTreeSet<String> = BTreeSet::new();
    let mut observations: Vec<Observation> = Vec::new();
    let mut probe_clears = 0u32;
    for seed in SEEDS {
        let (won, _, _, tokens, obs) = play_probe_order(seed);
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
    println!("probe-order clears on {SEEDS:?} = {probe_clears}/10 (reference arm)");
    let tokens: Vec<String> = universe.iter().cloned().collect();
    println!("distinct legal tokens = {}", tokens.len());

    // --- Identity slot per token, at FAMILY granularity --------------------------------------
    // Two tokens may share a slot when they share a family, because a family order gives them the
    // same weight. That is the whole difference from the token-level needle.
    let rows: Vec<Vec<Vec<f64>>> = tokens
        .iter()
        .map(|token| {
            observations
                .iter()
                .map(|observation| feature_vector_str(observation, token).to_vec())
                .collect()
        })
        .collect();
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
    let mut family_hist: BTreeMap<usize, usize> = BTreeMap::new();
    for token in identity.keys() {
        *family_hist.entry(family_of(token)).or_insert(0) += 1;
    }
    println!("  families present over encodable tokens: {family_hist:?}");
    println!(
        "encodable tokens at family granularity = {}/{}, unencodable = {}",
        identity.len(),
        tokens.len(),
        unencodable.len()
    );
    let mut by_prefix: BTreeMap<String, usize> = BTreeMap::new();
    for token in &unencodable {
        let prefix = token.split(':').next().unwrap_or(token).to_owned();
        *by_prefix.entry(prefix).or_insert(0) += 1;
    }
    println!("  unencodable by prefix: {by_prefix:?}");

    // --- Sanity: the probe's own family order must clear, or the encoding is wrong ------------
    const CEILING: f64 = 100.0;
    let mut probe_weights = vec![0.0; FEATURE_WIDTH];
    for (token, slot) in &identity {
        probe_weights[*slot] = CEILING - family_of(token) as f64;
    }
    let mut probe_arm = 0u32;
    for seed in SEEDS {
        let (won, _, _) = play_argmax(seed, &probe_weights);
        if won {
            probe_arm += 1;
        }
    }
    println!("family-flat reference order on {SEEDS:?} = {probe_arm}/10");

    // --- The needle: random FAMILY orders ----------------------------------------------------
    let candidates: Vec<Vec<f64>> = (0..count)
        .map(|candidate| {
            let order = permutation(0xf00d_0000 + candidate as u64);
            let mut rank_of_family = vec![0usize; FAMILIES];
            for (position, &family) in order.iter().enumerate() {
                rank_of_family[family] = position;
            }
            let mut weights = vec![0.0; FEATURE_WIDTH];
            for (token, slot) in &identity {
                if !is_ranked(token) {
                    continue;
                }
                weights[*slot] = CEILING - rank_of_family[family_of(token)] as f64;
            }
            weights
        })
        .collect();

    // Score on the two needle seeds cem_bootstrap used, so the numbers are directly comparable.
    let needle_seeds: Vec<u64> = vec![2100, 2101];
    let per_candidate: Vec<usize> = candidates
        .par_iter()
        .map(|weights| {
            needle_seeds
                .iter()
                .filter(|&&seed| play_argmax(seed, weights).0)
                .count()
        })
        .collect();
    let both = per_candidate.iter().filter(|&&w| w == needle_seeds.len()).count();
    let any = per_candidate.iter().filter(|&&w| w > 0).count();
    // The funnel, exactly as `cem_bootstrap::random_needle` reports it, so the two can be read
    // side by side: a policy that never leaves round 1 cannot clear whatever else it does.
    let rounds: Vec<u32> = candidates
        .par_iter()
        .map(|weights| play_argmax(needle_seeds[0], weights).1)
        .collect();
    let mut round_hist = [0usize; 5];
    for round in &rounds {
        round_hist[match round {
            0..=2 => 0,
            3..=9 => 1,
            10..=19 => 2,
            20..=40 => 3,
            _ => 4,
        }] += 1;
    }
    println!(
        "  max round reached: <=2: {}, 3-9: {}, 10-19: {}, 20-40: {}, 41+: {}",
        round_hist[0], round_hist[1], round_hist[2], round_hist[3], round_hist[4]
    );
    let mut histogram = vec![0usize; needle_seeds.len() + 1];
    for wins in &per_candidate {
        histogram[*wins] += 1;
    }
    println!(
        "random FAMILY orders: {both}/{count} clear both seeds, {any}/{count} clear at least one \
         ({:.2}%)",
        100.0 * both as f64 / count as f64
    );
    println!("  wins histogram (wins: candidates): {histogram:?}");

    if std::env::var("SKIP_BAND").is_ok() {
        return;
    }
    // Same measurement on the band the encoded arms were scored on, for like-for-like.
    let mut band_clears = 0usize;
    let mut band_hits = 0usize;
    for weights in &candidates {
        let mut wins = 0usize;
        for seed in SEEDS {
            if play_argmax(seed, weights).0 {
                wins += 1;
            }
        }
        band_clears += usize::from(wins == 10);
        band_hits += usize::from(wins > 0);
    }
    println!(
        "random FAMILY orders on {SEEDS:?}: {band_clears}/{count} clear all 10, {band_hits}/{count} \
         clear at least one"
    );
}
