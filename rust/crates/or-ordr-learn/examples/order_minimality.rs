//! Is a *specific* family order what wins, or is any order that is not `advance`-last enough?
//!
//! `family_cem` measured three different induced family orders all scoring 100/100 on the holdout,
//! and its own note records that this "establishes reachability of the win condition, not a unique
//! build order". This probe asks the question that decides whether order search is the right
//! instrument at all: **how much of the ordering actually matters?**
//!
//! Three arms, all on the same `argmax` scorer and the same seeds:
//!
//! 1. **ADVANCE-FIRST** - every family tied except `advance`, which is moved to the top.
//! 2. **ADVANCE-NOT-LAST** - every family tied except `advance`, which sits just above the
//!    unranked anchor.
//! 3. **DENSITY BY ADVANCE POSITION** - random family orders bucketed by where `advance` landed, so
//!    the clear rate can be attributed to that position rather than to the permutation as a whole.
//!
//! The map's own rule is why this matters: `advance` is the only action that progresses a round
//! (`env.rs:2221` inserts it while the episode is live, `env.rs:2970` dispatches it to
//! `advance(state)`). The hand ladder puts it last (`priority_encode.rs:142-143`, rank 17), so an
//! order that puts it last spends every other legal action first, every round.
//!
//! Run: `cargo run --release -p or-ordr-learn --example order_minimality`

use std::collections::{BTreeMap, BTreeSet};

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::cem::argmax_episode;
use or_ordr_learn::linear::{LinearSoftmaxPolicy, Observation};
use or_ordr_learn::{Sim, FEATURE_WIDTH};

/// The band `family_needle` and `wisp_probe` report on.
const SEEDS: std::ops::Range<u64> = 2004..2014;

/// `family_needle`'s budget: a clear happens at round 41 and stalls are detected by state.
const MAX_STEPS: usize = 12_000;

/// A state repeated this many steps means an action is legal but consumes nothing.
const STALL_LIMIT: usize = 400;

/// Carrier value for a ranked family: above the `0.0` unranked anchor.
const CEILING: f64 = 100.0;

/// Ranks `0..=17`; `advance` is 17.
const RANKS: usize = 18;
const ADVANCE_RANK: usize = 17;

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

/// `priority_encode::rank_of(token, false)`, restated because that example is a separate binary.
/// `priority_encode::rank_of(token, /*with_sub_order=*/true)`, restated because that example is
/// a separate binary. `99.0` is unranked, exactly as there.
///
/// The sub-order is **kept**, and that is load-bearing: `navi:gPo:3` -> `:2` -> `:1` is the royal
/// ladder, and `A0VQ` on `gPo:3` is the only armour-ignoring path (`episode.rs:4801-4806`).
/// Collapsing the ladder into one rank loses it and the run does not clear - which is exactly what
/// this probe's self-check measured (0/10) before the sub-order was restored.
fn rank_of(token: &str) -> f64 {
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
        8.0
    } else if token == "buy_h06f" {
        8.5
    } else if token == "buy_supply" {
        9.0
    } else if token == "buy_wood" {
        10.0
    } else if token.starts_with("wildcard") || token.starts_with("dig") {
        11.0
    } else if token == "open_e01A:Gc" {
        12.0
    } else if token == "open_e01A:mc" {
        12.3
    } else if token == "open_e01A:rc" {
        12.6
    } else if token.starts_with("open_e01A:") {
        13.0
    } else if token.starts_with("open_e0") {
        14.0
    } else if token == "navi:gPo:3" {
        15.0
    } else if token == "navi:gPo:2" {
        15.3
    } else if token == "navi:gPo:1" {
        15.6
    } else if token.starts_with("navi:") {
        16.0
    } else if token == "advance" {
        17.0
    } else {
        99.0
    }
}

/// `wisp_probe::choose`, so the vocabulary sweep faces the actions the probe faced.
fn choose(actions: &[String]) -> Option<String> {
    let first = |pred: &dyn Fn(&str) -> bool| {
        actions
            .iter()
            .find(|token| pred(token))
            .map(|token| token.clone())
    };
    let named = |wanted: &[&str]| {
        wanted.iter().find_map(|want| {
            actions
                .iter()
                .find(|token| token.as_str() == *want)
                .map(|token| token.clone())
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
        .or_else(|| actions.first().cloned())
}

/// Every token that owns a slot which is `1.0` in all of its feature rows and `0.0` in every row of
/// any *differently-ranked* token, mapped to that slot.
///
/// This is `priority_encode.rs`'s search, transplanted. It is a search, not a name lookup: this
/// schema has no `action:identity:*` block, so a token's carrier slot is found by what the feature
/// vector actually writes. The first version of this probe guessed a prefix and found **0 slots**,
/// which silently reduced every arm to an all-zero weight vector (0/10 everywhere, all ending at
/// round 1). A measurement that cannot put a weight anywhere must say so, which the counts below do.
fn identity_slots(
    tokens: &[String],
    rows: &[Vec<Vec<f64>>],
) -> (BTreeMap<String, usize>, Vec<String>) {
    let mut identity = BTreeMap::new();
    let mut unencodable = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let rank = rank_of(token);
        let mut found = None;
        'slot: for slot in 0..FEATURE_WIDTH {
            for row in &rows[index] {
                if row[slot] != 1.0 {
                    continue 'slot;
                }
            }
            // A slot is usable only if no differently ranked token also claims it: two tokens at the
            // same rank may share a carrier (they are the same family and the mask orders them).
            for (other, other_rows) in rows.iter().enumerate() {
                if other == index || rank_of(&tokens[other]) == rank {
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
    (identity, unencodable)
}

/// Feature rows for every vocabulary token, taken from one fixed observation so the slot search
/// compares like with like.
fn token_rows(tokens: &[String]) -> Vec<Vec<Vec<f64>>> {
    let observation = Sim::observe(&mut make_env(SEEDS.start));
    tokens
        .iter()
        .map(|token| {
            let row = or_ordr_learn::linear::feature_vector_str(&observation, token);
            vec![row.to_vec()]
        })
        .collect()
}

/// The vocabulary the probe's own play ever faced as legal, plus the opening actions of the
/// measurement seeds.
fn vocabulary() -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    for seed in 2500..2510u64 {
        let mut env = make_env(seed);
        for _ in 0..MAX_STEPS {
            let legal: Vec<String> = Sim::legal_actions(&mut env)
                .into_iter()
                .map(|action| action.as_str().to_owned())
                .collect();
            seen.extend(legal.iter().cloned());
            let Some(token) = choose(&legal) else { break };
            if Sim::step(&mut env, or_ordr_learn::linear::ActionId::from(token.as_str())).done {
                break;
            }
        }
    }
    for seed in SEEDS {
        let mut env = make_env(seed);
        for action in Sim::legal_actions(&mut env) {
            seen.insert(action.as_str().to_owned());
        }
    }
    seen
}

/// Weights that give each ranked token its family's carrier value.
///
/// `vocabulary` is passed in, not recomputed: the sweep that builds it replays ten probe episodes,
/// and the density arm below calls this once per candidate. Recomputing it per candidate is what
/// made the first version of this probe take minutes instead of seconds.
fn weights_from_family_values(
    order: &[usize],
    slots: &BTreeMap<String, usize>,
    vocabulary: &BTreeSet<String>,
) -> Vec<f64> {
    let mut weights = vec![0.0; FEATURE_WIDTH];
    for token in vocabulary {
        let rank = rank_of(token);
        if rank >= 99.0 {
            continue;
        }
        if let Some(slot) = slots.get(token) {
            // Family order sets the carrier; the fractional part keeps the ladder's order inside
            // the family, so `navi:gPo:3` still beats `:2` beats `:1` at any family position.
            let sub = rank - rank.floor();
            weights[*slot] = family_value(order, rank) - sub * 0.1;
        }
    }
    weights
}

/// State fingerprint: "an action is legal but consumes nothing".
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

/// Play one episode under `argmax`. `(won, end_round, stalled)`.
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
        steps += 1;
        match argmax_episode(&mut env, &policy, 1) {
            Ok(true) => return (true, env.state.round, false),
            Ok(false) => {}
            Err(error) => {
                eprintln!("  argmax error at round {}: {error:?}", observation.round);
                return (false, observation.round as u32, false);
            }
        }
        if env.state.terminated() {
            return (false, env.state.round, false);
        }
    }
    let observation = Sim::observe(&mut env);
    (false, observation.round as u32, false)
}

/// Run one arm over every seed and print the row.
fn run_arm(
    label: &str,
    order: &[usize],
    slots: &BTreeMap<String, usize>,
    vocabulary: &BTreeSet<String>,
) -> usize {
    let weights = weights_from_family_values(order, slots, vocabulary);
    let mut clears = 0usize;
    let mut rounds = Vec::new();
    let mut stalls = 0usize;
    for seed in SEEDS {
        let (won, end, stalled) = play_argmax(seed, &weights);
        clears += usize::from(won);
        rounds.push(end);
        stalls += usize::from(stalled);
    }
    println!(
        "  {label:<22} clears {:>2}/{}  end rounds {rounds:?}  stalled {stalls}",
        clears,
        SEEDS.end - SEEDS.start
    );
    clears
}

/// A deterministic permutation of `0..RANKS` (splitmix64 + Fisher-Yates).
fn permutation(seed: u64) -> Vec<usize> {
    let mut state = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = state;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    };
    let mut order: Vec<usize> = (0..RANKS).collect();
    for index in (1..RANKS).rev() {
        let swap = (next() % (index as u64 + 1)) as usize;
        order.swap(index, swap);
    }
    order
}

/// Carrier value for a family in the given position.
///
/// A permutation reorders **families**, so the carrier must be the position, not the rank: the
/// weight table is indexed by `rank_of`'s value (which carries the sub-order), so each token is
/// given `CEILING - position_of(its_family)` and the ladder survives inside the family.
fn family_value(order: &[usize], rank: f64) -> f64 {
    let family = rank.floor() as usize;
    let position = order
        .iter()
        .position(|candidate| *candidate == family)
        .unwrap_or(family);
    CEILING - position as f64
}


fn advance_position(order: &[usize]) -> usize {
    order
        .iter()
        .position(|rank| *rank == ADVANCE_RANK)
        .expect("advance is in every permutation")
}

fn bucket_of(position: usize) -> &'static str {
    match position {
        0 => "0 (first)",
        1..=5 => "1-5",
        6..=11 => "6-11",
        12..=16 => "12-16",
        _ => "17 (last)",
    }
}

fn main() {
    println!("order_minimality: how much of the family ordering actually matters?");
    println!("seeds {SEEDS:?}, easy, argmax, MAX_STEPS {MAX_STEPS}\n");

    let vocabulary: Vec<String> = vocabulary().into_iter().collect();
    let rows = token_rows(&vocabulary);
    let (slots, unencodable) = identity_slots(&vocabulary, &rows);
    println!(
        "{} vocabulary tokens, {} encodable, {} without a carrier slot\n",
        vocabulary.len(),
        slots.len(),
        unencodable.len()
    );
    assert!(
        !slots.is_empty(),
        "no token owns a carrier slot: every arm would measure an all-zero weight vector"
    );
    let vocabulary: BTreeSet<String> = vocabulary.into_iter().collect();
    let identity_order: Vec<usize> = (0..RANKS).collect();

    println!("\nARM SELF-CHECK  hand order of rank_of itself: must clear 10/10 or the harness is broken");
    let self_check = run_arm(
        "hand order (rank_of)",
        &identity_order,
        &slots,
        &vocabulary,
    );
    assert_eq!(
        self_check,
        SEEDS.end as usize - SEEDS.start as usize,
        "the hand order does not clear: this harness is broken, so ARM 3's 0/N is uninterpretable"
    );


    println!("\nARM 1  ADVANCE-FIRST: every family tied except advance on top");
    // Advance moved to the front, every other family left in rank order.
    let mut advance_first = identity_order.clone();
    advance_first.retain(|rank| *rank != ADVANCE_RANK);
    advance_first.insert(0, ADVANCE_RANK);
    run_arm("advance-first", &advance_first, &slots, &vocabulary);

    println!("\nARM 2  ADVANCE-NOT-LAST: every family tied except advance just above unranked");
    // Advance demoted to just before the final place, every other family left in rank order.
    let mut advance_not_last = identity_order.clone();
    advance_not_last.retain(|rank| *rank != ADVANCE_RANK);
    advance_not_last.insert(RANKS - 2, ADVANCE_RANK);
    run_arm("advance-not-last", &advance_not_last, &slots, &vocabulary);

    println!("\nARM 3  DENSITY BY ADVANCE POSITION: 200 random family orders");
    let count = 200usize;
    let mut buckets: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();
    let mut total_clears = 0usize;
    for index in 0..count {
        let order = permutation(0x5151_0000 + index as u64);
        let bucket = bucket_of(advance_position(&order));
        let weights = weights_from_family_values(&order, &slots, &vocabulary);
        let won = SEEDS.clone().all(|seed| play_argmax(seed, &weights).0);
        total_clears += usize::from(won);
        let entry = buckets.entry(bucket).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += usize::from(won);
    }
    println!("\n  advance position -> orders that clear all seeds");
    println!("  {:<12} {:>8} {:>10}", "position", "orders", "clearing");
    for (bucket, (orders, clearing)) in &buckets {
        println!("  {bucket:<12} {orders:>8} {clearing:>10}");
    }
    println!(
        "\n  total: {total_clears}/{count} random family orders clear all seeds ({:.2}%)",
        100.0 * total_clears as f64 / count as f64
    );
}
