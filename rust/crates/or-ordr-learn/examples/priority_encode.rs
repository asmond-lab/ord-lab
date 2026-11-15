//! Scratch measurement: can `wisp_probe`'s priority order be expressed as `-rank` on identity slots,
//! and does that encoded policy clear the map under [`or_ordr_learn::cem::argmax_episode`]?
//!
//! The question this answers: `wisp_probe` wins by taking a fixed priority order, and a priority
//! order *looks* expressible as a linear weight vector. If that encoding wins, then a winning `w`
//! provably exists inside the class CEM samples from, so the 0-in-50,000 needle is a statement
//! about search only. If it does not win, the linear argmax class is strictly weaker than a
//! per-token priority list, which is a stronger finding.
//!
//! Three things are measured, in order:
//!
//! 1. **Harness equivalence.** The probe's own token-choice loop is replayed here under the same
//!    config, so a difference in the encoded run cannot be blamed on a different environment.
//! 2. **Encodability.** For every token ever offered as legal, is there a feature slot that is
//!    `1.0` for that token and `0.0` for every other token? A token without one cannot carry an
//!    individual weight, and that failure is reported per token, never silently rounded away.
//! 3. **Clear rate.** The encoded weights are scored with `argmax_episode` on 2004..2014.
//!
//! Run: `cargo run --release -p or-ordr-learn --example priority_encode`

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

fn main() {
    // --- 1. Harness equivalence: replay the probe's own order on the requested band -------------
    let mut universe: BTreeSet<String> = BTreeSet::new();
    let mut observations: Vec<Observation> = Vec::new();
    let mut probe_clears = 0u32;
    println!("probe order (the reference):");
    for seed in SEEDS {
        let (won, round, stalled, tokens, obs) = play_probe_order(seed);
        if won {
            probe_clears += 1;
        }
        println!(
            "  seed {seed}: won={won} round={round} stalled={stalled} tokens={}",
            tokens.len()
        );
        universe.extend(tokens);
        for observation in obs {
            if observations.len() < 24 {
                observations.push(observation);
            }
        }
    }
    println!(
        "probe-order clears = {probe_clears}/10, distinct legal tokens = {}",
        universe.len()
    );

    // Equivalence gate on the probe's OWN band. `wisp_probe::SEEDS` is 2000..2010 and it reports
    // 10/10 there; if this replay does not reproduce that, the harness differs and no encoded
    // number from it means anything. Reported before anything else is concluded.
    let mut own_band = 0u32;
    for seed in 2000..2010u64 {
        let (won, _, _, _, _) = play_probe_order(seed);
        if won {
            own_band += 1;
        }
    }
    println!(
        "EQUIVALENCE: replay of the probe order on its own band 2000..2010 = {own_band}/10 \
         (wisp_probe reports 10/10)"
    );
    if own_band != 10 {
        println!("  harness DIFFERS from wisp_probe - encoded numbers below are not interpretable");
    }
    println!();

    // The band CEM actually scores on. A policy that wins 10/10 at 2000..2010 and 0/20 here is a
    // generalisation failure, not a search failure, and the two need different fixes.
    let mut cem_band = 0u32;
    for seed in 2400..2420u64 {
        let (won, _, _, _, _) = play_probe_order(seed);
        if won {
            cem_band += 1;
        }
    }
    println!("CEM BAND: same probe order on 2400..2420 = {cem_band}/20 (the band CEM scores on)");
    println!();

    // --- 2. Encodability: does each token own a slot that is 1.0 for it alone? ------------------
    let tokens: Vec<String> = universe.iter().cloned().collect();
    let rows: Vec<Vec<Vec<f64>>> = tokens
        .iter()
        .map(|token| {
            observations
                .iter()
                .map(|observation| feature_vector_str(observation, token).to_vec())
                .collect()
        })
        .collect();

    // The criterion is "can this slot carry this token's RANK", not "is this slot unique to this
    // token". Two tokens may share a slot as long as they share a rank - which is exactly what the
    // probe does with `fuse:*`: it takes the first legal fuse, so all fuses are one rank. Requiring
    // a globally unique slot (this file's first attempt) therefore marked 78 fuses unencodable and
    // left them at weight 0.0, which outranks every negative rank and replaced the probe's order
    // with "prefer every unranked action". That was a bug in the measurement, not a finding.
    let mut identity: BTreeMap<String, usize> = BTreeMap::new();
    let mut unencodable: Vec<String> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let rank = rank_of(token, true);
        let mut found = None;
        'slot: for slot in 0..FEATURE_WIDTH {
            for row in &rows[index] {
                if row[slot] != 1.0 {
                    continue 'slot;
                }
            }
            for (other, other_rows) in rows.iter().enumerate() {
                if other == index || rank_of(&tokens[other], true) == rank {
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
        "encodable tokens = {}/{}, without a unique 1.0 slot = {}",
        identity.len(),
        tokens.len(),
        unencodable.len()
    );
    if !unencodable.is_empty() {
        let mut by_prefix: BTreeMap<String, usize> = BTreeMap::new();
        for token in &unencodable {
            let prefix = token.split(':').next().unwrap_or(token).to_owned();
            *by_prefix.entry(prefix).or_insert(0) += 1;
        }
        println!("  unencodable by prefix: {by_prefix:?}");
        let sample: Vec<&String> = unencodable.iter().take(12).collect();
        println!("  e.g. {sample:?}");
    }

    // --- 3. Clear rate of the encoded policy ---------------------------------------------------
    // Sign convention matters. `weight = -rank` is the obvious encoding and it is wrong here: an
    // unencodable token keeps weight 0.0, which is GREATER than every negative ranked weight, so
    // the encoded policy promotes all 49 unranked tokens above the entire priority list. The first
    // run did exactly that and reported the probe's own order as 0/10 when the order clears 10/10.
    // `weight = CEILING - rank` instead puts unranked tokens below the lowest-ranked token, matching
    // the probe: it reaches an unlisted token only via its final `actions.first()` fallback, and
    // `advance` is unconditionally legal (`env.rs:2214`), so that fallback never fires.
    const CEILING: f64 = 100.0;
    let promoted: usize = tokens.len() - identity.len();
    println!(
        "\nunencodable tokens = {promoted}/{} (left at weight 0.0, below `advance`, so never \
         preferred over a ranked token)",
        tokens.len()
    );
    for (label, with_sub_order) in [
        ("probe-exact (sub-order kept)", true),
        ("family-flat", false),
    ] {
        let mut weights = vec![0.0; FEATURE_WIDTH];
        for (token, slot) in &identity {
            weights[*slot] = CEILING - rank_of(token, with_sub_order);
        }
        if std::env::var("TRACE").is_ok() {
            trace_episode(2004, &weights, label);
        }
        let mut clears = 0u32;
        let mut rounds: Vec<u32> = Vec::new();
        let mut stalls = 0u32;
        for seed in SEEDS {
            let (won, round, stalled) = play_argmax(seed, &weights);
            if won {
                clears += 1;
            }
            if stalled {
                stalls += 1;
            }
            rounds.push(round);
        }
        println!("\n{label}: clears = {clears}/10, stalled = {stalls}/10, end rounds = {rounds:?}");

        // Persist the winning vector so the CLI can evaluate it end to end. Without this the 10/10
        // above is only reproducible inside this example, and the CLI's 0/100 cannot be attributed
        // to search rather than to the simulator or the policy loader.
        if label == "probe-exact (sub-order kept)" {
            let path = std::env::var("OUT").unwrap_or_else(|_| "notes/ck_probe_encoded.json".to_owned());
            let json = format!(
                "{{\"algorithm\":\"probe-encoded\",\"generations\":0,\"best_score\":{},\"weights\":{}}}",
                clears as f64,
                serde_json::to_string(&weights).expect("weights serialize")
            );
            std::fs::write(&path, json).expect("write encoded weights");
            println!("  wrote {path}");
        }
    }
}
