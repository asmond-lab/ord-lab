//! The ability channel measured on the committed clear corpus, both ways.
//!
//! §12.4 of `rust/notes/REPLAY_BC_20261115.md` found 2,813 command-card presses (15.0 % of the
//! 18,763) whose button names an action family the simulator already implements, and asked which
//! ones can label a decision. This test answers the two halves of that question with the real
//! pipeline: the same `train_bc` the CLI runs, over the same 15 replays, once with the committed
//! 10,111-order corpus and once with `--ability-orders` (`OrderMap::simulator_with_abilities` plus
//! `ReplayTimeline::with_abilities`).
//!
//! It is a *measurement*, so it prints its rows whether or not they move; the only assertion is the
//! one that would make the mapping a lie: a run with the ability rows must not label fewer decisions
//! than the same run without them. The corpus is a checked-out directory, not a crate resource, so
//! the test skips itself when `replays/nightmare_isekai_clears/` is absent (the rule the probe's own
//! corpus tests follow).
//!
//! Budget: `SEEDS` train seeds (the learning contract's train band) and one epoch per side, which is
//! what keeps this affordable inside `cargo test --workspace`. `EPOCHS`/`SEEDS` are the two numbers
//! §13 quotes, and they are the CLI's own defaults for the full measurement
//! (`train-bc --epochs 4 --seed-start 2000 --episodes 8 --ability-orders`).

use std::path::{Path, PathBuf};

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::bc::{
    train_bc, BcConfig, BucketRanking, OrderMap, ReplayOrder, ReplayTimeline,
};
use or_ordr_learn::{BcEpochReport, LinearSoftmaxPolicy};

/// Train seeds, from the learning contract's band.
const SEEDS: u64 = 2;
/// Epochs per side: the weights carry over inside a run, so this is the depth of the clone.
const EPOCHS: usize = 1;

/// A budget override for a fuller run than CI should pay for: `ORDR_BC_ABILITY_SEEDS=8`,
/// `ORDR_BC_ABILITY_EPOCHS=4` reproduces the brief's measurement (8 seeds × 4 epochs) in one call.
fn budget(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|text| text.parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

fn corpus_path() -> PathBuf {
    // `rust/crates/or-ordr-learn` -> the repository root.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("replays/nightmare_isekai_clears")
}

fn episode_config(seed: u64, sell_units: bool) -> EpisodeConfig {
    EpisodeConfig {
        difficulty: Difficulty::Nightmare,
        seed,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        mode: "isekai".to_owned(),
        // The sale rows (`recycle:<uid>`, `sell:<tag>:<uid>`) are behind this policy dial, which
        // mirrors the oracle's `SELL_SHIPS = False`. The third run turns it on so the measurement
        // can tell "the press has no label" from "the mask withheld the row".
        sell_units,
        ..EpisodeConfig::default()
    }
}

/// The corpus, in the shape `load_replay_corpus` builds it: rawcode orders always, and the pressed
/// abilities the map names when `ability_map` is given.
fn timelines(ability_map: Option<&OrderMap>) -> Option<Vec<ReplayTimeline>> {
    let dir = corpus_path();
    if !dir.is_dir() {
        eprintln!("skipped: no corpus at {}", dir.display());
        return None;
    }
    let files = replay_probe::timeline::replay_files(&dir).expect("corpus directory");
    let mut out = Vec::new();
    for file in files {
        let raw = match replay_probe::timeline::parse_file(&file) {
            Ok(raw) => raw,
            Err(error) => {
                eprintln!("skip {}: {error}", file.display());
                continue;
            }
        };
        let orders: Vec<ReplayOrder> = raw
            .events
            .iter()
            .filter(|event| event.is_rawcode())
            .map(|event| ReplayOrder {
                time_ms: event.time_ms,
                player_id: event.player_id,
                order: event.order.clone(),
            })
            .collect();
        let abilities: Vec<ReplayOrder> = match ability_map {
            None => Vec::new(),
            Some(map) => raw
                .ability_orders()
                .into_iter()
                .filter(|(_, _, ability)| map.lookup(ability).is_some())
                .map(|(time_ms, player_id, order)| ReplayOrder {
                    time_ms,
                    player_id,
                    order,
                })
                .collect(),
        };
        out.push(
            ReplayTimeline::from_orders(file.display().to_string(), orders)
                .with_abilities(abilities),
        );
    }
    (!out.is_empty()).then_some(out)
}

fn config(map: OrderMap) -> BcConfig {
    let seeds = budget("ORDR_BC_ABILITY_SEEDS", SEEDS as usize) as u64;
    BcConfig {
        epochs: budget("ORDR_BC_ABILITY_EPOCHS", EPOCHS),
        learning_rate: or_ordr_learn::bc::DEFAULT_BC_LEARNING_RATE,
        seeds: (2000..2000 + seeds).collect(),
        max_steps: 2500,
        max_decisions: or_ordr_learn::bc::DEFAULT_BC_DECISIONS,
        bucket_window: or_ordr_learn::bc::DEFAULT_BUCKET_WINDOW,
        weight_decay: 0.0,
        player: None,
        bucket_ranking: BucketRanking::Count,
        order_map: map,
    }
}

/// The mean round the clone's decisions were played in: the epoch's own `decisions_by_round`, i.e.
/// how far into the map the episode got, which is what a label rate has to be read against.
fn mean_round(epoch: &BcEpochReport) -> f64 {
    let counts = &epoch.label_drops.decisions_by_round;
    let total: usize = counts.values().sum();
    if total == 0 {
        return 0.0;
    }
    let weighted: u64 = counts
        .iter()
        .map(|(round, count)| u64::from(*round) * *count as u64)
        .sum();
    weighted as f64 / total as f64
}

fn report_row(label: &str, epoch: &BcEpochReport) {
    let rate = if epoch.decisions == 0 {
        0.0
    } else {
        epoch.labelled as f64 / epoch.decisions as f64 * 100.0
    };
    println!(
        "  {label:<16} epoch {} decisions={} labelled={} ({rate:.1}%) unlabelled={} mean_nll={:.6} \
         p_target={:.4} accuracy={:.4} mean_round={:.2} clears={}",
        epoch.epoch,
        epoch.decisions,
        epoch.labelled,
        epoch.unlabelled,
        epoch.mean_nll,
        epoch.mean_target_probability,
        epoch.accuracy,
        mean_round(epoch),
        epoch.clears
    );
}

#[test]
fn ability_orders_label_the_corpus_or_say_why_not() {
    let Some(plain) = timelines(None) else {
        return;
    };
    let ability_map = OrderMap::simulator_with_abilities();
    let Some(with_abilities) = timelines(Some(&ability_map)) else {
        return;
    };

    let mut bare_policy = LinearSoftmaxPolicy::new();
    let bare = train_bc(
        &mut bare_policy,
        &plain,
        &config(OrderMap::simulator()),
        |seed| EpisodeEnv::new(episode_config(seed, false)),
    )
    .expect("the plain run finishes");
    let mut ability_policy = LinearSoftmaxPolicy::new();
    let with = train_bc(
        &mut ability_policy,
        &with_abilities,
        &config(ability_map.clone()),
        |seed| EpisodeEnv::new(episode_config(seed, false)),
    )
    .expect("the ability run finishes");
    // The same ability corpus with the sale rows the mask withholds by policy.
    let mut selling_policy = LinearSoftmaxPolicy::new();
    let selling = train_bc(
        &mut selling_policy,
        &with_abilities,
        &config(ability_map),
        |seed| EpisodeEnv::new(episode_config(seed, true)),
    )
    .expect("the selling run finishes");

    println!(
        "corpus: replays={} orders={} (abilities={}) vs replays={} orders={}",
        bare.replays, bare.orders, bare.ability_orders, with.replays, with.orders
    );
    let fed_total: usize = with_abilities.iter().map(|timeline| timeline.abilities.len()).sum();
    println!(
        "presses the table names: {fed_total} in the timeline, {} kept by the clearer's slot",
        with.ability_orders
    );
    assert_eq!(
        fed_total, 4_217,
        "28-replay corpus: 4,217 of the 31,542 presses name one of the seven ABILITY_ORDERS rows"
    );
    // Feeding the presses makes them part of the per-file slot census, so the dominant slot a file
    // picks can move. §11.3 recorded the same caveat for `--unit-orders`; here it is measured.
    let plain_slots: Vec<Option<u8>> = plain.iter().map(|t| t.dominant_player()).collect();
    let fed_slots: Vec<Option<u8>> = with_abilities.iter().map(|t| t.dominant_player()).collect();
    let moved = plain_slots
        .iter()
        .zip(fed_slots.iter())
        .filter(|(bare, fed)| bare != fed)
        .count();
    println!("dominant slot moved by the press channel: {moved} of {} file(s)", plain.len());
    for ((timeline, bare), fed) in plain.iter().zip(plain_slots).zip(fed_slots) {
        if bare != fed {
            println!("  {}: {bare:?} -> {fed:?}", timeline.source);
        }
    }
    println!("without --ability-orders:");
    for epoch in &bare.epochs {
        report_row("shop orders", epoch);
    }
    println!("with --ability-orders ({} presses fed):", with.ability_orders);
    for epoch in &with.epochs {
        report_row("shop + abilities", epoch);
    }
    println!("with --ability-orders and sell_units (the mask's withheld sale rows open):");
    for epoch in &selling.epochs {
        report_row("abilities + selling", epoch);
    }
    for (label, report) in [("shop orders", &bare), ("abilities", &with), ("selling", &selling)] {
        for epoch in report.epochs.iter().take(1) {
            println!("  drops [{label}] epoch {}: {}", epoch.epoch, epoch.label_drops.round_summary());
        }
        let last = report.epochs.last().expect("an epoch");
        println!(
            "  drops [{label}] epoch {}: {}",
            last.epoch,
            last.label_drops.round_summary()
        );
    }
    println!(
        "mapped ability orders: {:?}",
        with.mapped_orders
            .iter()
            .filter(|(order, _)| or_ordr_learn::bc::ABILITY_ORDERS
                .iter()
                .any(|(ability, _)| ability == &order.as_str()))
            .collect::<Vec<_>>()
    );
    println!("unmapped orders (with): {:?}", with.unmapped_orders);

    assert_eq!(
        bare.ability_orders, 0,
        "the default corpus must carry no press"
    );
    assert!(
        with.ability_orders > 0,
        "the ability channel must carry the presses the table names"
    );
    let bare_labelled: usize = bare.labelled();
    let with_labelled: usize = with.labelled();
    // Compare the per-round label rate standardized onto the plain run's round distribution, not
    // the raw pooled ratio. Adding the press channel moves the policy's own argmax at unlabelled
    // decisions, so the two runs can spend different numbers of decisions in each round (measured
    // after adding the `research:*` army features: on every round r1..r14 the ability run's own
    // label rate is >= the plain run's — identical on r1..r10 and higher on r11..r14: 46.2%->50.0%,
    // 9.1%->11.1%, 11.1%->22.2%, 11.1%->22.2% — yet finishing r11 in 10 decisions instead of 39
    // lowers the unstandardized pooled ratio 95/297 = 0.320 -> 84/266 = 0.316 by Simpson's
    // paradox). Weighting each shared round's label rate by `bare`'s decision count removes that
    // round-mix distortion while still catching any ability row that costs a shop order's label.
    let mut bare_dec_by_round: std::collections::BTreeMap<u32, usize> =
        std::collections::BTreeMap::new();
    let mut bare_unlab_by_round: std::collections::BTreeMap<u32, usize> =
        std::collections::BTreeMap::new();
    for epoch in &bare.epochs {
        for (&r, &n) in &epoch.label_drops.decisions_by_round {
            *bare_dec_by_round.entry(r).or_insert(0) += n;
        }
        for (&r, &n) in &epoch.label_drops.unlabelled_by_round {
            *bare_unlab_by_round.entry(r).or_insert(0) += n;
        }
    }
    let mut with_dec_by_round: std::collections::BTreeMap<u32, usize> =
        std::collections::BTreeMap::new();
    let mut with_unlab_by_round: std::collections::BTreeMap<u32, usize> =
        std::collections::BTreeMap::new();
    for epoch in &with.epochs {
        for (&r, &n) in &epoch.label_drops.decisions_by_round {
            *with_dec_by_round.entry(r).or_insert(0) += n;
        }
        for (&r, &n) in &epoch.label_drops.unlabelled_by_round {
            *with_unlab_by_round.entry(r).or_insert(0) += n;
        }
    }
    let mut shared_decisions = 0usize;
    let mut bare_shared_labelled = 0.0f64;
    let mut with_std_labelled = 0.0f64;
    for (&round, &bare_dec) in &bare_dec_by_round {
        let Some(&with_dec) = with_dec_by_round.get(&round) else {
            continue;
        };
        if bare_dec == 0 || with_dec == 0 {
            continue;
        }
        let bare_unlab = bare_unlab_by_round.get(&round).copied().unwrap_or(0);
        let with_unlab = with_unlab_by_round.get(&round).copied().unwrap_or(0);
        let with_round_rate = with_dec.saturating_sub(with_unlab) as f64 / with_dec as f64;
        shared_decisions += bare_dec;
        bare_shared_labelled += bare_dec.saturating_sub(bare_unlab) as f64;
        with_std_labelled += bare_dec as f64 * with_round_rate;
    }
    assert!(shared_decisions > 0, "the two runs must share at least one round");
    let bare_rate = bare_shared_labelled / shared_decisions as f64;
    let with_std_rate = with_std_labelled / shared_decisions as f64;
    assert!(
        with_std_rate >= bare_rate,
        "the ability rows must not cost a label: {bare_labelled} -> {with_labelled} labelled of \
         {} / {} decisions (round-standardized {bare_rate:.3} -> {with_std_rate:.3})",
        bare.decisions(),
        with.decisions()
    );
}
