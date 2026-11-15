//! Family-granularity needle using an **induced** grouping, not the hand-written one.
//!
//! `family_needle` measures how searchable the family space is, but it derives its families from
//! `rank_of(token, false)` - a hand-transcription of `wisp_probe::choose`'s priority list. That
//! answers "if you already know the right grouping, can you find the order?" It does not answer the
//! question a learner actually faces, because a learner does not have that grouping.
//!
//! This example asks the honest version: **group tokens by their action prefix** - everything
//! before the first `:` in the token string - and search random permutations of THOSE groups. The
//! vocabulary comes from real play; the grouping comes from the action encoding, which the
//! environment exposes and the learner can read. No hand-written priority list is consulted.
//!
//! Run: `cargo run --release -p or-ordr-learn --example induced_family_needle -- --count 400`

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;

use or_ordr_core::env::{Action, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::cem::argmax_episode;
use or_ordr_learn::linear::{feature_vector_str, LinearSoftmaxPolicy, Observation};
use or_ordr_learn::{Sim, FEATURE_WIDTH};

/// The band `family_needle` uses, so the two densities are directly comparable.
const SEEDS: std::ops::Range<u64> = 2004..2014;
const SEED_COUNT: u32 = 10;
const MAX_STEPS: usize = 12_000;
const STALL_LIMIT: usize = 400;

/// `rank_of` returns 99 for a token its list does not mention (the reference's `UNRANKED`).
const UNRANKED: usize = 99;

/// `wisp_probe::probe_config`, verbatim: `wisp_track = "held"` is what makes this the same game
/// the feasibility numbers were measured on.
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

/// The induced family of a token: everything before the first `:`.
///
/// `fuse:h0az+h06f` -> `fuse`, `trait:3` -> `trait`, `navi:gPo:2` -> `navi`, `advance` -> `advance`.
/// This is a property of the action encoding, so it needs no priority knowledge.
/// How many colon-separated segments define an induced family, set once from `--segments`.
static SEGMENTS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

fn segments() -> usize {
    *SEGMENTS.get().unwrap_or(&1)
}

fn induced_family(token: &str) -> &str {
    induced_family_segments(token, segments())
}

/// Induced family using the first `segments` colon-separated parts.
///
/// `segments = 1` groups every `navi:*` token together; `segments = 2` keeps `navi:gPo:2`
/// distinct from a generic `navi:...` token. The two settings differ in exactly the merges that
/// decide whether an induced grouping can express the hand-written plan at all.
fn induced_family_segments(token: &str, segments: usize) -> &str {
    if segments <= 1 {
        return token.split(':').next().unwrap_or(token);
    }
    let mut end: Option<usize> = None;
    let mut seen = 0usize;
    for (index, byte) in token.bytes().enumerate() {
        if byte == b':' {
            seen += 1;
            if seen == segments {
                end = Some(index);
                break;
            }
        }
    }
    match end {
        Some(index) => &token[..index],
        None => token,
    }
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
        let won = match argmax_episode(&mut env, &policy, 1) {
            Ok(won) => won,
            Err(error) => {
                eprintln!("argmax_episode error at round {}: {error:?}", observation.round);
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
fn collect_vocabulary() -> (BTreeSet<String>, Vec<Observation>) {
    let mut universe: BTreeSet<String> = BTreeSet::new();
    let mut observations: Vec<Observation> = Vec::new();
    for seed in SEEDS {
        let (_, _, _, tokens, obs) = play_probe_order(seed);
        universe.extend(tokens);
        for observation in obs {
            if observations.len() < 24 {
                observations.push(observation);
            }
        }
    }
    (universe, observations)
}

/// Deterministic permutation of `0..n` (splitmix64 + Fisher-Yates).
fn permutation(seed: u64, n: usize) -> Vec<usize> {
    let mut state = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let mut order: Vec<usize> = (0..n).collect();
    for index in (1..n).rev() {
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
    let segment_count = arg("--segments", 1);
    let _ = SEGMENTS.set(segment_count);
    println!("induced family granularity: first {segment_count} colon segment(s)");

    // --- 1. Vocabulary and induced families, both from the environment ------------------------
    let (universe, observations) = collect_vocabulary();
    let tokens: Vec<String> = universe.iter().cloned().collect();
    let mut families: Vec<String> = tokens
        .iter()
        .map(|token| induced_family(token).to_owned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    families.sort();
    println!(
        "induced grouping: {} distinct legal tokens -> {} prefix families",
        tokens.len(),
        families.len()
    );
    println!("  observation samples = {}", observations.len());
    let mut size_hist: BTreeMap<usize, usize> = BTreeMap::new();
    for family in &families {
        let size = tokens
            .iter()
            .filter(|token| induced_family(token) == family.as_str())
            .count();
        *size_hist.entry(size).or_insert(0) += 1;
    }
    println!("  family-size histogram (tokens per family -> how many families): {size_hist:?}");
    println!("  families: {families:?}");

    // --- 2. Identity slot per token ----------------------------------------------------------

    let rows: Vec<Vec<Vec<f64>>> = tokens
        .iter()
        .map(|token| {
            observations
                .iter()
                .map(|observation| feature_vector_str(observation, token).to_vec())
                .collect()
        })
        .collect();
    // Slot derivation identical to `family_needle`: a token's slot is the feature position that is
    // 1.0 for it and for no token of a DIFFERENT hand family. It must be the ACTUAL one-hot
    // position, because weights are applied to the real feature vector - an earlier revision used
    // a cluster ordinal instead, so the family weights landed on unrelated features.
    let mut identity: BTreeMap<String, usize> = BTreeMap::new();
    let mut unencodable: Vec<String> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let hand_family = rank_of(token, false) as usize;
        let mut found = None;
        'slot: for slot in 0..FEATURE_WIDTH {
            for row in &rows[index] {
                if row[slot] != 1.0 {
                    continue 'slot;
                }
            }
            for (other, other_rows) in rows.iter().enumerate() {
                if other == index || (rank_of(&tokens[other], false) as usize) == hand_family {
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
    println!(
        "  encodable tokens = {}/{}, unencodable = {}",
        identity.len(),
        tokens.len(),
        unencodable.len()
    );
    // --- 3. Self-check: the encoding must be able to express a win ---------------------------
    // An alphabetical order proving nothing is the point: alphabetical is arbitrary, so demanding
    // it clear was an error in the first revision of this file. The valid existence proof is the
    // KNOWN-GOOD order expressed at induced-family granularity: order each family by the best
    // (lowest) rank any of its tokens has in `rank_of(token, false)`, i.e. the hand-written
    // order from `wisp_probe::choose`. If THAT clears, the encoding can express the win and the
    // density below measures search difficulty rather than harness breakage. The hand order is
    // used here only to validate the harness; the search in step 4 never consults it.
    const CEILING: f64 = 100.0;
    let mut family_best_rank: BTreeMap<String, usize> = BTreeMap::new();
    for (token, _) in &identity {
        let family = induced_family(token).to_owned();
        let rank = rank_of(token, false) as usize;
        family_best_rank
            .entry(family)
            .and_modify(|best| *best = (*best).min(rank))
            .or_insert(rank);
    }
    // Mirror the reference weighting exactly: a family whose every token the hand order leaves
    // unranked stays at weight 0.0 (below every ranked family), instead of competing at the bottom
    // of the permutation. Without this the two arms differ in weighting as well as grouping, and a
    // 0/10 result could not be attributed to the grouping.
    // Weight = CEILING - hand_rank, EXACTLY like the reference's `family-flat` arm, so ties are
    // preserved and the mask's own order breaks them. An earlier revision re-ranked the families
    // densely by sort position, which forced `navi:gPo:1` to outrank `navi:gPo:3`; that inverted
    // the plan, scored 0/10 at every granularity, and looked like a grouping result when it was a
    // construction error.
    let mut probe_weights = vec![0.0; FEATURE_WIDTH];
    let ranked_families: Vec<String> = family_best_rank
        .iter()
        .filter(|(_, rank)| **rank != UNRANKED)
        .map(|(family, _)| family.clone())
        .collect();
    for (token, slot) in &identity {
        if let Some(hand_rank) = family_best_rank.get(induced_family(token)) {
            if *hand_rank != UNRANKED {
                probe_weights[*slot] = CEILING - *hand_rank as f64;
            }
        }
    }
    println!(
        "  induced families that the hand order ranks = {}, unranked = {}",
        ranked_families.len(),
        family_best_rank.len() - ranked_families.len()
    );
    let mut probe_clears = 0u32;
    for seed in SEEDS {
        let (won, _, _) = play_argmax(seed, &probe_weights);
        if won {
            probe_clears += 1;
        }
    }
    println!(
        "SELF-CHECK: hand-written order at induced-family granularity on {SEEDS:?} = \
         {probe_clears}/10"
    );
    // Diagnostic arm: the SAME hand order, but at TOKEN granularity (sub-order preserved). If this
    // clears and the family arm does not, the loss is caused by collapsing sub-order, not by a
    // broken harness. If it also fails, the harness is broken and nothing below is measurable.
    let mut token_weights = vec![0.0; FEATURE_WIDTH];
    for (token, slot) in &identity {
        token_weights[*slot] = CEILING - rank_of(token, true);
    }
    let mut token_clears = 0u32;
    for seed in SEEDS {
        let (won, _, _) = play_argmax(seed, &token_weights);
        if won {
            token_clears += 1;
        }
    }
    println!("DIAGNOSTIC: hand order at TOKEN granularity on {SEEDS:?} = {token_clears}/10");
    let mut replica_weights = vec![0.0; FEATURE_WIDTH];
    for (token, slot) in &identity {
        replica_weights[*slot] = CEILING - rank_of(token, false);
    }
    let mut replica_clears = 0u32;
    for seed in SEEDS {
        let (won, _, _) = play_argmax(seed, &replica_weights);
        if won {
            replica_clears += 1;
        }
    }
    println!("REPLICA of family_needle family-flat arm: {replica_clears}/10");
    let mut top: Vec<(f64, String)> = Vec::new();
    for (token, slot) in &identity {
        top.push((probe_weights[*slot], token.clone()));
    }
    top.sort_by(|a, b| b.0.total_cmp(&a.0));
    top.dedup_by(|a, b| a.0 == b.0);
    println!("  family-arm top weights (family arm order): {:?}", &top[..6.min(top.len())]);
    if probe_clears == 0 {
        eprintln!(
            "SELF-CHECK FAILED: not even the known-good order expressed over these families can \
             clear, so the encoding is wrong and the needle below measures nothing."
        );
        std::process::exit(1);
    }

    // --- 4. The needle: random INDUCED-family orders -----------------------------------------
    let family_count = families.len();
    let candidates: Vec<Vec<f64>> = (0..count)
        .map(|candidate| {
            let order = permutation(0x1d0c_ed00 + candidate as u64, family_count);
            let mut rank_of_family: Vec<usize> = vec![0; family_count];
            for (position, &family) in order.iter().enumerate() {
                rank_of_family[family] = position;
            }
            let mut weights = vec![0.0; FEATURE_WIDTH];
            for (token, slot) in &identity {
                let family = induced_family(token);
                let index = families
                    .iter()
                    .position(|name| name == family)
                    .expect("family present");
                weights[*slot] = CEILING - rank_of_family[index] as f64;
            }
            weights
        })
        .collect();

    let scores: Vec<(u32, u32)> = candidates
        .par_iter()
        .map(|weights| {
            let mut clears = 0u32;
            let mut max_round = 0u32;
            for seed in SEEDS {
                let (won, round, _) = play_argmax(seed, weights);
                if won {
                    clears += 1;
                }
                max_round = max_round.max(round);
            }
            (clears, max_round)
        })
        .collect();

    let both = scores.iter().filter(|(clears, _)| *clears == SEED_COUNT).count();
    let any = scores.iter().filter(|(clears, _)| *clears > 0).count();
    let mut round_hist: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, max_round) in &scores {
        let bucket = match max_round {
            0..=2 => "<=2",
            3..=9 => "3-9",
            10..=19 => "10-19",
            20..=40 => "20-40",
            _ => "41+",
        };
        *round_hist.entry(bucket).or_insert(0) += 1;
    }
    println!(
        "\nrandom INDUCED-family orders ({family_count} families): {both}/{count} clear all \
         {} seeds, {any}/{count} clear at least one",
        SEED_COUNT
    );
    println!(
        "  density = {:.2}%",
        100.0 * both as f64 / count as f64
    );
    println!("  max round reached histogram: {round_hist:?}");
}
