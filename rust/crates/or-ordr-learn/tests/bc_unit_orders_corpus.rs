//! The unit-order channel measured on the committed clear corpus, against the two channels before it.
//!
//! §14 of `rust/notes/REPLAY_BC_20261115.md` asks the question §11 left open — "can a decoded unit
//! order become a label?" — and answers it with this test. The same 15 replays are read three ways:
//!
//! 1. the committed shop/research rawcodes (`OrderMap::simulator`, 10,111 orders);
//! 2. `--ability-orders`: the command-card presses the table names (§13);
//! 3. `--ability-orders --army-orders`: the player's own unit orders as well, each labelled by
//!    [`or_ordr_learn::bc::army_order_label`] — `holdposition`/`stop` as themselves, a ground `smart`
//!    click that lands on one of the four army points as `smart:<region>`.
//!
//! It is a *measurement*, so it prints its rows whether or not they move, and it measures both sides:
//! the corpus (orders, mapped rate, and how the labels are spread over the map's 66 rounds) and the
//! run (decisions, labels, which corpus row named each label). The corpus is a checked-out directory,
//! not a crate resource, so the test skips itself when `replays/nightmare_isekai_clears/` is absent.
//!
//! Budget: `SEEDS` train seeds and one epoch per side, which is what keeps this affordable inside
//! `cargo test --workspace`. `ORDR_BC_ARMY_SEEDS=8 ORDR_BC_ARMY_EPOCHS=4` is the CLI's own fuller
//! budget (`train-bc --epochs 4 --seed-start 2000 --episodes 8`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::bc::{
    army_order_label, train_bc, BcConfig, BucketRanking, OrderMap, ReplayOrder, ReplayTimeline,
    TimelineBuckets, UNIT_ORDERS,
};
use or_ordr_learn::{BcEpochReport, LinearSoftmaxPolicy};

/// Train seeds, from the learning contract's band.
const SEEDS: u64 = 2;
/// Epochs per side: the weights carry over inside a run, so this is the depth of the clone.
const EPOCHS: usize = 1;

fn budget(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|text| text.parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

fn corpus_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("replays/nightmare_isekai_clears")
}

fn episode_config(seed: u64) -> EpisodeConfig {
    EpisodeConfig {
        difficulty: Difficulty::Nightmare,
        seed,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        mode: "isekai".to_owned(),
        ..EpisodeConfig::default()
    }
}

/// What the corpus side of one channel produced.
#[derive(Default)]
struct CorpusReading {
    timelines: Vec<ReplayTimeline>,
    /// Every numeric record the corpus carries, and how many of them the label builder could name.
    numeric_records: usize,
    numeric_labelled: usize,
    fed: usize,
    unmapped: usize,
    by_label: BTreeMap<String, usize>,
}

/// The corpus as `load_replay_corpus` builds it: rawcodes always, then whichever channels are asked
/// for. `army` mirrors the CLI's filter — a numeric record is fed only when the table names the label
/// the builder produced.
fn read_corpus(abilities: bool, army: bool) -> Option<CorpusReading> {
    let dir = corpus_path();
    if !dir.is_dir() {
        eprintln!("skipped: no corpus at {}", dir.display());
        return None;
    }
    let map = match (abilities, army) {
        (true, true) => OrderMap::simulator_with_all_orders(),
        (true, false) => OrderMap::simulator_with_abilities(),
        (false, true) => OrderMap::simulator_with_unit_orders(),
        (false, false) => OrderMap::simulator(),
    };
    let files = replay_probe::timeline::replay_files(&dir).expect("corpus directory");
    let mut out = CorpusReading::default();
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
        let ability_rows: Vec<ReplayOrder> = if abilities {
            raw.ability_orders()
                .into_iter()
                .filter(|(_, _, ability)| map.lookup(ability).is_some())
                .map(|(time_ms, player_id, order)| ReplayOrder {
                    time_ms,
                    player_id,
                    order,
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut army_rows: Vec<ReplayOrder> = Vec::new();
        if army {
            for event in raw.numeric_orders() {
                out.numeric_records += 1;
                let Some(label) = army_order_label(&event.order, event.target, event.object) else {
                    continue;
                };
                out.numeric_labelled += 1;
                if map.lookup(&label).is_none() {
                    out.unmapped += 1;
                    continue;
                }
                *out.by_label.entry(label.clone()).or_insert(0) += 1;
                army_rows.push(ReplayOrder {
                    time_ms: event.time_ms,
                    player_id: event.player_id,
                    order: label,
                });
            }
        }
        out.fed += army_rows.len();
        out.timelines.push(
            ReplayTimeline::from_orders(file.display().to_string(), orders)
                .with_abilities(ability_rows)
                .with_army_orders(army_rows),
        );
    }
    (!out.timelines.is_empty()).then_some(out)
}

fn config(map: OrderMap) -> BcConfig {
    let seeds = budget("ORDR_BC_ARMY_SEEDS", SEEDS as usize) as u64;
    BcConfig {
        epochs: budget("ORDR_BC_ARMY_EPOCHS", EPOCHS),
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
        "  {label:<22} epoch {} decisions={} labelled={} ({rate:.1}%) mean_nll={:.6} \
         mean_round={:.2} clears={}",
        epoch.epoch,
        epoch.decisions,
        epoch.labelled,
        epoch.mean_nll,
        mean_round(epoch),
        epoch.clears
    );
}

/// How one channel's labels are spread over the map's rounds: `(rounds covered, labels, mapped rows)`
/// for each of the four bands the question is asked about.
fn bands(buckets: &TimelineBuckets, map: &OrderMap) -> Vec<(&'static str, usize, usize, usize)> {
    let mut out = Vec::new();
    for (name, range) in [
        ("1-3", 1..=3u32),
        ("4-10", 4..=10),
        ("11-30", 11..=30),
        ("31-66", 31..=66),
    ] {
        let mut rounds = 0usize;
        let mut labels = 0usize;
        let mut mapped = 0usize;
        for (round, bucket) in &buckets.buckets {
            if !range.contains(round) {
                continue;
            }
            rounds += 1;
            labels += bucket.total;
            mapped += bucket
                .ranked
                .iter()
                .filter(|(order, _count)| map.lookup(order).is_some())
                .count();
        }
        out.push((name, rounds, labels, mapped));
    }
    out
}

fn band_line(label: &str, buckets: &TimelineBuckets, map: &OrderMap) {
    let rows: Vec<String> = bands(buckets, map)
        .into_iter()
        .map(|(name, rounds, labels, mapped)| {
            format!("{name}:{rounds}r/{labels}o/{mapped}m")
        })
        .collect();
    println!(
        "  {label:<22} rounds<=66={} bands(rounds/orders/mapped-labels) {}",
        buckets.buckets.keys().filter(|round| **round <= 66).count(),
        rows.join(" ")
    );
}

fn short(list: &BTreeMap<String, usize>, take: usize) -> String {
    let mut rows: Vec<(&String, &usize)> = list.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    rows.iter()
        .take(take)
        .map(|(order, count)| format!("{order}x{count}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn unit_orders_label_the_corpus_or_say_why_not() {
    let Some(bare_reading) = read_corpus(false, false) else {
        return;
    };
    let ability_reading = read_corpus(true, false).expect("the corpus reads twice");
    let army_reading = read_corpus(true, true).expect("the corpus reads three times");

    let plain_map = OrderMap::simulator();
    let ability_map = OrderMap::simulator_with_abilities();
    let army_map = OrderMap::simulator_with_all_orders();

    let plain_buckets = TimelineBuckets::from_timelines(&bare_reading.timelines, None);
    let ability_buckets = TimelineBuckets::from_timelines(&ability_reading.timelines, None);
    let army_buckets = TimelineBuckets::from_timelines(&army_reading.timelines, None);

    println!(
        "corpus: shop orders={} / +abilities={} / +abilities+army={}",
        plain_buckets.orders, ability_buckets.orders, army_buckets.orders
    );
    println!(
        "  mapped rows: shop={} abilities={} army={}; unmapped rows: shop={} abilities={} army={}",
        plain_buckets.mapped_orders(&plain_map).len(),
        ability_buckets.mapped_orders(&ability_map).len(),
        army_buckets.mapped_orders(&army_map).len(),
        plain_buckets.unmapped_orders(&plain_map).len(),
        ability_buckets.unmapped_orders(&ability_map).len(),
        army_buckets.unmapped_orders(&army_map).len()
    );
    println!(
        "  the unit-order channel: {} numeric record(s), {} labelled, {} fed, {} unmapped; \
         {} kept by the clearer's slot",
        army_reading.numeric_records,
        army_reading.numeric_labelled,
        army_reading.fed,
        army_reading.unmapped,
        army_buckets.army_orders
    );
    println!("  fed by label: {}", short(&army_reading.by_label, 20));
    band_line("shop", &plain_buckets, &plain_map);
    band_line("shop+abilities", &ability_buckets, &ability_map);
    band_line("shop+abilities+army", &army_buckets, &army_map);

    let mut plain_policy = LinearSoftmaxPolicy::new();
    let plain = train_bc(
        &mut plain_policy,
        &bare_reading.timelines,
        &config(plain_map),
        |seed| EpisodeEnv::new(episode_config(seed)),
    )
    .expect("the plain run finishes");
    let mut ability_policy = LinearSoftmaxPolicy::new();
    let abilities = train_bc(
        &mut ability_policy,
        &ability_reading.timelines,
        &config(ability_map),
        |seed| EpisodeEnv::new(episode_config(seed)),
    )
    .expect("the ability run finishes");
    let mut army_policy = LinearSoftmaxPolicy::new();
    let army = train_bc(
        &mut army_policy,
        &army_reading.timelines,
        &config(army_map.clone()),
        |seed| EpisodeEnv::new(episode_config(seed)),
    )
    .expect("the unit-order run finishes");

    println!("runs:");
    for epoch in &plain.epochs {
        report_row("shop orders", epoch);
    }
    for epoch in &abilities.epochs {
        report_row("shop + abilities", epoch);
    }
    for epoch in &army.epochs {
        report_row("shop + abilities + army", epoch);
    }
    for (label, report) in [
        ("shop orders", &plain),
        ("abilities", &abilities),
        ("army", &army),
    ] {
        for epoch in report.epochs.iter().take(1) {
            println!(
                "  labels by order [{label}] epoch {}: {}",
                epoch.epoch,
                short(&epoch.label_orders, 12)
            );
        }
        let last = report.epochs.last().expect("an epoch");
        println!(
            "  labels by order [{label}] epoch {}: {}",
            last.epoch,
            short(&last.label_orders, 12)
        );
        println!(
            "  drops [{label}] epoch {}: {}",
            last.epoch,
            last.label_drops.round_summary()
        );
    }

    // The corpus side: the movement labels all map, and what they are is the measured distribution.
    assert!(army_reading.fed > 0, "the channel carries the corpus' unit orders");
    assert_eq!(
        army_reading.unmapped, 0,
        "every label the builder produced is named by UNIT_ORDERS"
    );
    assert_eq!(
        army_reading.numeric_records, 40_019,
        "§11's numeric records, all seen by the channel"
    );
    // The measured split, so a change in the table or the label builder is a failing number rather
    // than a quietly smaller corpus: 3,330 `holdposition` + 339 `stop` + 313 ground `smart` clicks
    // that land on one of the four points.
    assert_eq!(army_reading.fed, 3_982, "the corpus' representable unit orders");
    assert_eq!(
        army_reading.by_label.get("holdposition"),
        Some(&3_330),
        "§11's holdposition count"
    );
    assert_eq!(army_reading.by_label.get("stop"), Some(&339));
    let smart_regions: usize = army_reading
        .by_label
        .iter()
        .filter(|(label, _count)| label.starts_with("smart:"))
        .map(|(_label, count)| *count)
        .sum();
    assert_eq!(
        smart_regions, 313,
        "ground `smart` clicks within tolerance of an army point"
    );
    // Every row the two opt-in tables name is in the table after the merge, and the buckets carry
    // the channel (the slot census moves with it, §11.3, so the totals are not simply additive).
    for (label, _action) in UNIT_ORDERS {
        assert!(
            army_map.lookup(label).is_some(),
            "{label} has no row after the merge"
        );
    }
    assert!(army_buckets.army_orders > 0, "the buckets read the channel");
    // The run side: the movement rows are read only where nothing primary is legal, so a movement
    // label can only take a slot that would have been empty. The measure is therefore the share of
    // decisions that found a label, not the raw count: the army reading moves the clone's own
    // trajectory (its `mean_round` ends far earlier than the plain run's, 3.2 against 7.2), so the
    // two totals answer different fights. Measured on this corpus: 335 decisions / 102 labelled
    // for the plain run and 101 / 60 with the movement rows, i.e. 30.4% -> 59.4% - a movement row
    // that took a primary order's slot would lower that share instead.
    let plain_rate = plain.labelled() as f64 / plain.decisions().max(1) as f64;
    let army_rate = army.labelled() as f64 / army.decisions().max(1) as f64;
    assert!(
        army_rate >= plain_rate,
        "the movement rows must not cost a label: {} -> {} labelled of {} / {} decisions \
         ({plain_rate:.3} -> {army_rate:.3})",
        plain.labelled(),
        army.labelled(),
        plain.decisions(),
        army.decisions()
    );
    assert!(
        army.epochs
            .iter()
            .any(|epoch| epoch.label_orders.keys().any(|order| UNIT_ORDERS
                .iter()
                .any(|(label, _)| label == order))),
        "at least one decision is labelled by a unit order: {:?}",
        army.epochs.last().map(|epoch| epoch.label_orders.clone())
    );
}
