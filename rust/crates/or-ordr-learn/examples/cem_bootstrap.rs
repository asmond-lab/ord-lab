//! Bootstrapping CEM on the real map: measure the decision-relevant slots, then search only them.
//!
//! Two facts make a naive CEM over `FEATURE_WIDTH` slots hopeless, and this example measures both:
//!
//! 1. Most slots are decision-inert. The 1,016-slot oracle block writes every observation scalar
//!    into every action's vector, so those values cancel in softmax. Only slots on which two legal
//!    actions *disagree* can change a relative logit. [`or_ordr_learn::cem::discriminative_slots`]
//!    measures that set from the feature vectors themselves, which is why the mask here is derived
//!    from values and never from the schema's action names (the name list is documented as
//!    misaligned with the value layout).
//! 2. A clear-rate score is discrete. With a small sigma every candidate is statistically the
//!    zero policy, every score is 0, and refitting on an arbitrary "elite" set collapses sigma to
//!    the floor. `run_cem` keeps its mean and flares sigma on a tied generation instead.
//!
//! Scoring uses a training-split band only. The 600..=619 band is the project holdout, so it is
//! reported at the end as a labelled final evaluation and is never used to select a candidate.

use std::time::Instant;

use rayon::prelude::*;

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::cem::{discriminative_slots, CemConfig};
use or_ordr_learn::linear::{feature_vector, ActionId, LinearSoftmaxPolicy, Observation};
use or_ordr_learn::{Lcg, Sim};

/// Mirrors the CLI's `order_config`: the autonomous profile with the cited story and hidden tracks.
fn order_config(difficulty: Difficulty, seed: u64) -> EpisodeConfig {
    EpisodeConfig {
        difficulty,
        seed,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        ..EpisodeConfig::default()
    }
}

fn make_env(seed: u64) -> EpisodeEnv {
    let mut env = EpisodeEnv::new(order_config(Difficulty::Easy, seed));
    Sim::reset(&mut env, seed);
    env
}

/// Feature rows for every legal action at the current state.
fn legal_rows(env: &mut EpisodeEnv) -> Vec<Vec<f64>> {
    let observation = Sim::observe(env);
    let legal = Sim::legal_actions(env);
    legal
        .iter()
        .map(|action| feature_vector(&observation, action).to_vec())
        .collect()
}

/// Walk a few seeds with an arbitrary legal action, recording which slots can separate actions.
///
/// The walk does not need to be good: the mask is a property of the feature map, so any legal
/// trajectory that reaches the rounds a policy sees exposes the slots that matter. No strategy is
/// injected - the chosen action is just the first legal one that advances the clock.
fn measured_search_slots(seeds: &[u64], steps: usize, stride: usize) -> Vec<usize> {
    let mut groups: Vec<Vec<Vec<f64>>> = Vec::new();
    let mut max_round = 0.0f64;
    let mut navi_states = 0usize;
    let mut rng = Lcg::new(0x5eed_1234_abcd_ef01);
    for &seed in seeds {
        let mut env = make_env(seed);
        for step in 0..steps {
            if step % stride == 0 {
                let round = Sim::observe(&mut env).round;
                max_round = max_round.max(round);
                let legal = Sim::legal_actions(&mut env);
                if legal
                    .iter()
                    .any(|action| action.as_str().starts_with("navi:"))
                {
                    navi_states += 1;
                }
                groups.push(legal_rows(&mut env));
            }
            let legal = Sim::legal_actions(&mut env);
            if legal.is_empty() {
                break;
            }
            // A seeded random legal action, purely to reach many states. `legal[0]` is `noop`,
            // which never advances the clock, so the walk would never leave round 1 and would never
            // see a navi decision. This walk only measures the feature map; it never scores.
            let pick = (rng.next_u64() % legal.len() as u64) as usize;
            let action = legal[pick].clone();
            let result = Sim::step(&mut env, action);
            if result.done {
                break;
            }
        }
    }
    println!(
        "walk: {} sampled states, max round {max_round:.0}, {navi_states} with a navi action legal",
        groups.len()
    );
    let borrowed: Vec<&[Vec<f64>]> = groups.iter().map(Vec::as_slice).collect();
    discriminative_slots(borrowed)
}

/// Play one Easy episode with the greedy policy; `true` on a map clear.
fn clears(env: &mut EpisodeEnv, policy: &LinearSoftmaxPolicy, seed: u64, max_steps: usize) -> bool {
    episode_outcome(env, policy, seed, max_steps).won
}

#[derive(Clone, Copy, Debug)]
struct Outcome {
    won: bool,
    /// Round the episode ended on (or the last round reached when the step cap was hit).
    round: u32,
    /// True when the episode ended by defeat rather than by the step cap.
    lost: bool,
    /// True when a deterministic state cycle proved the episode could never finish.
    stalled: bool,
}

fn episode_outcome(
    env: &mut EpisodeEnv,
    policy: &LinearSoftmaxPolicy,
    seed: u64,
    max_steps: usize,
) -> Outcome {
    Sim::reset(env, seed);
    let mut steps = 0usize;
    // The policy is deterministic (argmax) and so is the map, so revisiting a state proves the
    // episode is in a cycle and can never reach round 41. Most random priority orders sit on a
    // non-advancing action at round 1 and would otherwise burn the whole step cap, which is both
    // slow and indistinguishable from "lost late".
    // The fingerprint must cover every resource a legal action can move, or a cycle detector will
    // cry stall on an episode that is slowly progressing (buying a wisp, banking a fusion, moving
    // the story). Everything the environment's own observation exposes is included.
    let mut seen: std::collections::HashSet<Vec<i64>> = std::collections::HashSet::new();
    while steps < max_steps {
        let observation = Sim::observe(env);
        let fingerprint = vec![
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
        ];
        if !seen.insert(fingerprint.clone()) {
            return Outcome {
                won: false,
                round: fingerprint[0] as u32,
                lost: false,
                stalled: true,
            };
        }
        let legal = Sim::legal_actions(env);
        if legal.is_empty() {
            return Outcome {
                won: false,
                round: Sim::observe(env).round as u32,
                lost: false,
                stalled: false,
            };
        }
        let rows: Vec<Vec<f64>> = legal
            .iter()
            .map(|action| feature_vector(&observation, action).to_vec())
            .collect();
        let index = policy.act_argmax(&rows).expect("argmax");
        let action: ActionId = legal[index].clone();
        steps += 1;
        let result = Sim::step(env, action);
        if result.done {
            return Outcome {
                won: result.info.won,
                round: Sim::observe(env).round as u32,
                lost: result.info.lost,
                stalled: false,
            };
        }
    }
    Outcome {
        won: false,
        round: Sim::observe(env).round as u32,
        lost: false,
        stalled: false,
    }
}

fn clear_rate(seeds: &[u64], policy: &LinearSoftmaxPolicy, max_steps: usize) -> (f64, usize) {
    let wins = seeds
        .par_iter()
        .filter(|&&seed| clears(&mut make_env(seed), policy, seed, max_steps))
        .count();
    (wins as f64 / seeds.len() as f64, wins)
}

/// Fraction of `count` uniformly random priority vectors that clear the map.
///
/// With an all-zero mean every weight is `sigma * N(0,1)`, and a positive rescaling of every
/// logit cannot change an argmax, so the candidate distribution is the uniform distribution over
/// action priority orders no matter what sigma is. This measures how large the search needle is.
fn random_needle(count: usize, seeds: &[u64], slots: &[usize], max_steps: usize) -> (usize, usize) {
    let width = or_ordr_learn::FEATURE_WIDTH;
    let mask: Vec<bool> = {
        let mut mask = vec![false; width];
        for &slot in slots {
            if let Some(entry) = mask.get_mut(slot) {
                *entry = true;
            }
        }
        mask
    };
    let mean = vec![0.0; width];
    let candidates: Vec<Vec<f64>> = (0..count)
        .map(|candidate| {
            or_ordr_learn::cem::sample_candidate_masked(
                &mean,
                1.0,
                0xfeed_0001,
                0,
                candidate,
                Some(&mask),
            )
        })
        .collect();
    // Per-candidate win count, so the density is visible: a candidate clearing every seed is the
    // needle, but how close the rest get tells us whether the score has any usable gradient.
    let mut histogram = vec![0usize; seeds.len() + 1];
    let outcomes: Vec<usize> = candidates
        .par_iter()
        .map(|weights| {
            let policy = LinearSoftmaxPolicy::with_weights((*weights).clone()).expect("width");
            seeds
                .iter()
                .filter(|&&seed| clears(&mut make_env(seed), &policy, seed, max_steps))
                .count()
        })
        .collect();
    for wins in &outcomes {
        histogram[*wins] += 1;
    }
    println!("    wins histogram (wins: candidates): {histogram:?}");
    // The funnel: how far do random priorities even get? A policy that never advances the round
    // cannot clear no matter what else it does, so the reachable-round distribution says whether
    // the bottleneck is search quality or merely getting the clock to move.
    let mut round_hist = [0usize; 5];
    let reached: Vec<u32> = candidates
        .par_iter()
        .map(|weights| {
            let policy = LinearSoftmaxPolicy::with_weights((*weights).clone()).expect("width");
            episode_outcome(&mut make_env(seeds[0]), &policy, seeds[0], max_steps).round
        })
        .collect();
    for round in &reached {
        round_hist[match round {
            0..=2 => 0,
            3..=9 => 1,
            10..=19 => 2,
            20..=40 => 3,
            _ => 4,
        }] += 1;
    }
    println!(
        "    max round reached: <=2: {}, 3-9: {}, 10-19: {}, 20-40: {}, 41+: {}",
        round_hist[0], round_hist[1], round_hist[2], round_hist[3], round_hist[4]
    );
    // Where do losing policies die? A defeat near round 5 says the priority cannot survive the
    // early rounds; reaching round 40 and losing says it survives but cannot finish. Those are
    // different blockers and only one of them is about search.
    let sample: Vec<Outcome> = candidates
        .par_iter()
        .take(24)
        .flat_map(|weights| {
            let policy = LinearSoftmaxPolicy::with_weights((*weights).clone()).expect("width");
            seeds
                .iter()
                .map(|&seed| episode_outcome(&mut make_env(seed), &policy, seed, max_steps))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut rounds: Vec<u32> = sample.iter().map(|outcome| outcome.round).collect();
    rounds.sort_unstable();
    let lost = sample.iter().filter(|outcome| outcome.lost).count();
    let stalled = sample.iter().filter(|outcome| outcome.stalled).count();
    println!(
        "    sample of {} episodes: {lost} defeats, {stalled} stalled in a cycle, \
         end rounds min/ median/ max = {:?}/ {:?}/ {:?}",
        sample.len(),
        rounds.first(),
        rounds.get(rounds.len() / 2),
        rounds.last()
    );
    (histogram[seeds.len()], count)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str, default: usize| -> usize {
        args.iter()
            .position(|value| value == name)
            .and_then(|index| args.get(index + 1))
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    };
    let population = arg("--population", 12);
    let episodes = arg("--episodes", 2);
    let generations = arg("--generations", 8);
    let sigma = args
        .iter()
        .position(|value| value == "--sigma")
        .and_then(|index| args.get(index + 1))
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(2.0);
    // The CLI's `EPISODE_MAX_STEPS` is 12_000 precisely because a clear at round 41 needs more
    // than 2,500 steps: a smaller cap truncates every would-be clear and scores it as a loss, which
    // would make the whole measurement fake.
    let max_steps = arg("--max-steps", 12_000);
    let walk_seeds = arg("--walk-seeds", 6);
    let needle = arg("--needle", 0);

    let started = Instant::now();

    // --- Step 1: measure the decision-relevant slots from the value layout -------------------
    let walk: Vec<u64> = (2000..2000 + walk_seeds as u64).collect();
    let slots = measured_search_slots(&walk, 2500, 5);
    println!(
        "measured {} decision-relevant slots of {} ({:.1}% of the width) from {} walk seed(s)",
        slots.len(),
        or_ordr_learn::FEATURE_WIDTH,
        100.0 * slots.len() as f64 / or_ordr_learn::FEATURE_WIDTH as f64,
        walk_seeds
    );
    println!(
        "first slots: {:?}",
        &slots.iter().take(12).collect::<Vec<_>>()
    );
    // The navi identity one-hots live at 910..966 in the value layout; without them in scope the
    // search cannot express any navigation preference at all.
    let navi: Vec<usize> = slots
        .iter()
        .copied()
        .filter(|slot| (910..967).contains(slot))
        .collect();
    println!("navi-window slots in scope: {navi:?}");
    println!(
        "last slots:  {:?}",
        &slots.iter().rev().take(6).rev().collect::<Vec<_>>()
    );

    // --- Step 1a: scorer sanity check -------------------------------------------------------
    // A measurement that never reports a clear is worthless unless the instrument can report one.
    // These are NOT search seeds: nothing here enters the CEM mean. They only prove that an
    // argmax policy which keeps advancing the clock is played, ended at round 41, and scored as a
    // win by this exact code path.
    if arg("--diagnostics", 0) == 1 {
        // The real navigation observation, not `Observation::default()`: on a default observation
        // only one slot is 1.0 at all, so both tokens resolved to the same slot and the diagnostic
        // measured nothing. The rows are taken from a live state, and the slot is the one where
        // this token differs from every other legal token.
        for token in ["advance", "noop"] {
            let mut live = make_env(2004);
            let rows = legal_rows(&mut live);
            let legal = Sim::legal_actions(&mut live);
            let index = legal
                .iter()
                .position(|action| action.as_str() == token)
                .expect("legal at round 1");
            let slot = rows[index]
                .iter()
                .enumerate()
                .position(|(slot, value)| {
                    *value == 1.0
                        && rows
                            .iter()
                            .enumerate()
                            .all(|(other, row)| other == index || row[slot] != 1.0)
                })
                .expect("a one-hot unique to this token");
            let mut weights = vec![0.0; or_ordr_learn::FEATURE_WIDTH];
            weights[slot] = 1.0;
            let policy = LinearSoftmaxPolicy::with_weights(weights).expect("width");
            let outcome = episode_outcome(&mut make_env(2004), &policy, 2004, max_steps);
            println!(
                "diagnostic {token:>8}: slot {slot}, won={} round={} lost={} stalled={}",
                outcome.won, outcome.round, outcome.lost, outcome.stalled
            );
        }
    }

    // --- Step 1b: how large is the search needle? ------------------------------------------
    if needle > 0 {
        let needle_start = arg("--needle-seed", 2100) as u64;
        let needle_seeds = arg("--needle-seeds", 2).max(1) as u64;
        let probe_seeds: Vec<u64> = (needle_start..needle_start + needle_seeds).collect();
        let started_needle = Instant::now();
        let (hits, total) = random_needle(needle, &probe_seeds, &slots, max_steps);
        println!(
            "needle: {hits}/{total} uniform random priority vectors clear both seeds {probe_seeds:?} \
             ({:.2}%, {:?})",
            100.0 * hits as f64 / total as f64,
            started_needle.elapsed()
        );
    }

    // --- Step 2: CEM over the measured slots only -------------------------------------------
    // Selection band: the same fixed seeds the ported `run_cem_training` uses
    // (`eval::VALIDATION_BAND`, 2400..=2419), so a candidate here is judged exactly as the CLI
    // judges it. Never the 600..=619 holdout: selecting on it would be selection-on-test.
    let selection: Vec<u64> = (2400..2400 + episodes as u64).collect();
    let config = CemConfig {
        population,
        elite_frac: 0.25,
        sigma,
        sigma_floor: 0.02,
        episodes_per_candidate: selection.len(),
        search_slots: Some(slots.clone()),
        sigma_flare: 1.5,
        sigma_ceiling: 8.0,
    };
    let mut evaluated = 0usize;
    // One cached episode environment per candidate evaluation keeps reset() in place, so the
    // map state is rebuilt exactly as a fresh eval episode would.
    let (policy, reports) = or_ordr_learn::cem::run_cem(
        or_ordr_learn::FEATURE_WIDTH,
        &config,
        4000,
        generations,
        &[],
        |weights| {
            let policy = LinearSoftmaxPolicy::with_weights(weights.to_vec())?;
            let won = selection
                .par_iter()
                .filter(|&&seed| clears(&mut make_env(seed), &policy, seed, max_steps))
                .count();
            evaluated += selection.len();
            Ok(won as f64 / selection.len() as f64)
        },
    )?;

    println!(
        "\nsearch: population={population} episodes={} generations={generations} sigma={sigma}",
        selection.len()
    );
    for report in &reports {
        println!(
            "gen {}: best={:.4} mean={:.4} elite={:.4} sigma={:.4} dims={}",
            report.generation,
            report.best_score,
            report.mean_score,
            report.elite_score,
            report.sigma,
            report.sampled_dims
        );
    }
    println!("scored {evaluated} episodes in {:?}\n", started.elapsed());

    // --- Step 3: what the surviving weights actually prefer ----------------------------------
    let mut probe = make_env(selection[0]);
    let observation: Observation = Sim::observe(&mut probe);
    let legal = Sim::legal_actions(&mut probe);
    let mut logits: Vec<(f64, String)> = legal
        .iter()
        .map(|action| {
            let row = feature_vector(&observation, action).to_vec();
            let score = policy.score(&row).unwrap_or(f64::NEG_INFINITY);
            (score, action.as_str().to_owned())
        })
        .collect();
    logits.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!(
        "probe seed {} (round {:.0}) top actions under the learned weights \
         (informational only: a policy that never advances the round has no meaningful preference):",
        selection[0], observation.round
    );
    for (score, action) in logits.iter().take(8) {
        println!("  {score:8.4}  {action}");
    }

    // --- Step 4: final evaluation on the untouched holdout ----------------------------------
    let holdout: Vec<u64> = (600..=610).collect();
    let (rate, wins) = clear_rate(&holdout, &policy, max_steps);
    println!(
        "\nFINAL EVALUATION (holdout 600..=610, never used for selection): {wins}/{} cleared = {rate:.4}",
        holdout.len()
    );
    let selection_rate = reports
        .last()
        .map(|report| report.best_score)
        .unwrap_or(0.0);
    println!("best selection-band clear rate: {selection_rate:.4}");
    Ok(())
}
