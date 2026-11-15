//! Does potential-based shaping actually change the learner's gradient?
//!
//! `notes/redesign_20261113.md` D2: the map pays a terminal +/-1 only
//! (`env.rs:3430-3438`), so a batch with no win gives every episode the same return and
//! `reinforce.rs:328-336` returns before touching a weight (`no_return_variation = true`).
//! `EpisodeConfig::shaping` adds `phi(s') - phi(s)` with a discount of 1, which telescopes and
//! leaves the map's win predicate untouched.
//!
//! This example measures the one thing that matters for the learner: whether a batch of losing
//! episodes stops being a flat return. It runs the same seeds and the same policy twice, once with
//! `shaping: false` and once with `shaping: true`, and reports:
//!
//! * `distinct returns` - how many different `EpisodeTrace.reward` values the batch produced. With
//!   a terminal-only reward every loss is exactly -1, so this is 1; with shaping it must exceed 1.
//! * `no_return_variation` - the flag `reinforce.rs` sets when it skips the update.
//! * reward-range breadth - how differently the batch's episodes are scored.
//!
//! Run: `cargo run --release -p or-ordr-learn --example shaping_signal`

use std::collections::BTreeSet;

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::LinearSoftmaxPolicy;
use or_ordr_learn::reinforce::{rollout, EpisodeRollout};
use or_ordr_learn::Sim;

const SEEDS: std::ops::Range<u64> = 2000..2010;

fn config(seed: u64, shaping: bool) -> EpisodeConfig {
    EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed,
        max_rounds: 50,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        shaping,
        ..EpisodeConfig::default()
    }
}

/// Roll out one batch and report the return distribution.
fn measure(shaping: bool) -> (BTreeSet<i64>, Vec<f64>, usize, usize) {
    let policy = LinearSoftmaxPolicy::new();
    let mut returns = BTreeSet::new();
    let mut values = Vec::new();
    let mut wins = 0usize;
    let mut accepted_total = 0usize;
    for seed in SEEDS {
        let mut env = EpisodeEnv::new(config(seed, shaping));
        let _ = Sim::reset(&mut env, seed);
        // A fixed uniform stream keeps the two arms comparable: same policy, same draw order.
        let mut counter = 0u64;
        let mut uniform = move || {
            counter = counter.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            ((counter >> 11) as f64) / ((1u64 << 53) as f64)
        };
        let roll: EpisodeRollout = rollout(&mut env, &policy, &mut uniform, 4_000)
            .expect("rollout over the autonomous profile");
        // Quantise to milli-units: the arms must not differ by floating point noise alone.
        returns.insert((roll.trace.reward * 1000.0).round() as i64);
        values.push(roll.trace.reward);
        wins += usize::from(roll.won);
        accepted_total += roll.accepted;
    }
    (returns, values, wins, accepted_total)
}

fn main() {
    println!("shaping_signal: same policy, same seeds, shaping off vs on");
    println!("seeds {SEEDS:?}, easy, terminal-only map reward\n");

    let (off_set, off_vals, off_wins, off_acc) = measure(false);
    let (on_set, on_vals, on_wins, on_acc) = measure(true);

    println!("  shaping OFF");
    println!("    distinct returns   {}", off_set.len());
    println!("    wins               {off_wins}/{}", SEEDS.end - SEEDS.start);
    println!("    accepted steps     {off_acc}");
    println!("    returns            {off_vals:?}");

    println!("\n  shaping ON");
    println!("    distinct returns   {}", on_set.len());
    println!("    wins               {on_wins}/{}", SEEDS.end - SEEDS.start);
    println!("    accepted steps     {on_acc}");
    println!("    returns            {on_vals:?}");

    let width = |v: &[f64]| {
        let hi = v.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let lo = v.iter().cloned().fold(f64::INFINITY, f64::min);
        hi - lo
    };
    println!("\n  return spread      OFF {:.6}   ON {:.6}", width(&off_vals), width(&on_vals));
    println!(
        "  no_return_variation OFF {}   ON {}",
        off_set.len() <= 1,
        on_set.len() <= 1
    );

    // The arms must agree on every episode outcome: shaping may change the gradient, never the map.
    assert_eq!(
        off_wins, on_wins,
        "shaping changed a win: it must never touch the map's outcome"
    );
    println!("\n  outcome parity     wins agree ({on_wins}), so shaping did not touch the map");

    if on_set.len() > off_set.len() {
        println!("  VERDICT            shaping separates episodes the map scores identically");
    } else {
        println!("  VERDICT            shaping did NOT separate the batch; D2 is not solved");
    }
}
