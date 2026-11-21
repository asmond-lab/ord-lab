//! `replay-timeline`, `train-bc`, `train-bc-ft`: behaviour cloning from the replay corpus, and the
//! BC -> REINFORCE fine-tune half of the pipeline.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;

use or_ordr_core::env::{EpisodeEnv, IMPLEMENTED_PROFILE};
use or_ordr_learn::{
    AdvantageScale, BanditSim, Baseline, DifficultyLabel, LinearSoftmaxPolicy, ReinforceConfig,
    TrainSpec,
};
use or_ordr_learn::eval::{memory_plan, run_training_capped};

use crate::common::{
    order_config_with_mode, parse_difficulty, read_prior_log, require_backend, require_family_gaps,
    require_mode, resolve_memory_plan, resolve_threads, training_pool,
};

/// One replay corpus as the learner consumes it: extracted timelines plus the files that failed.
pub(crate) struct ReplayCorpus {
    timelines: Vec<or_ordr_learn::bc::ReplayTimeline>,
    failures: Vec<(String, String)>,
    /// Numeric (unit/ability) orders per label, counted on every run: the distribution the
    /// `unit_orders=...` summary line prints whether or not the buckets were fed them.
    unit_orders: BTreeMap<String, usize>,
    /// Numeric orders with a target point, with how many fall within `REGION_TOLERANCE` of each of
    /// the simulator's four army order points (`or-ordr-core::env::action::ARMY_ORDER_POINTS`).
    target_regions: BTreeMap<String, usize>,
    /// Numeric order records that carry a target point at all.
    target_bearing: usize,
    unit_order_total: usize,
    /// `0x7B` command-card presses, and the ability each one pressed: the map's ability surface,
    /// which has no order event of its own (`RawTimeline::presses`).
    presses: usize,
    ability_counts: BTreeMap<String, usize>,
    /// Presses fed into the bucket timeline as their own orders (`--ability-orders`), and presses
    /// held back because their click is already in `events` as a rawcode order.
    ability_orders_fed: usize,
    ability_presses_with_rawcode_order: usize,
    /// The unit-order channel (`--army-orders`): the numeric records seen, the ones
    /// [`or_ordr_learn::bc::army_order_label`] could label at all, the ones whose label the table
    /// names (fed), and the ones a label was built for but no row covers. The three together account
    /// for every numeric record in the corpus, which is the point of reporting them (§14).
    army_records: usize,
    army_labelled: usize,
    army_orders_fed: usize,
    army_unmapped: usize,
    /// The fed unit orders per label (`holdposition`, `smart:entry`), most issued first when printed.
    army_order_counts: BTreeMap<String, usize>,
    /// What the selection stream did across the corpus (`replay_probe::selection`), and how much of
    /// the order log it attributes to a unit. §12 of `rust/notes/REPLAY_BC_20261115.md`.
    selection: replay_probe::selection::SelectionSummary,
    /// Order records on the three action arms, and the ones stamped with a non-empty selection.
    order_records: usize,
    order_attributed: usize,
    /// The same two over the numeric (unit/ability) records only.
    numeric_order_records: usize,
    numeric_order_attributed: usize,
    /// Presses with an ability id, those with a selection, and those whose own `source_unit_tag` is
    /// inside the tracked selection — the ground truth for the tracker.
    press_attributed: usize,
    press_source_inside: usize,
    /// `0x78` `Action::BlzSync` totals, prefix counts, and decoded gameplay sync counts.
    blz_sync_total: usize,
    blz_sync_prefixes: BTreeMap<String, usize>,
    blz_sync_gameplay: BTreeMap<String, usize>,
    /// `0x60` `MapTriggerChatCommand` + `0x20` `PlayerChatMessage` counts and decoded `ocF`
    /// top-tier/legend/limited combination counts (`YY..`, `IF..`, `TR..`, `IM..`, `ET..`).
    trigger_chat_total: usize,
    player_chat_total: usize,
    chat_fusions: BTreeMap<String, usize>,
}

/// How close a decoded target point has to be to an army order point to count as aimed at it.
/// 100 map units is the tolerance `rust/notes/REPLAY_BC_20261115.md` §11 reports against: the four
/// points are ~100-unit rect centres, so anything wider would start merging them.
pub(crate) const REGION_TOLERANCE: f64 = 100.0;

/// The four army order points `move:<uid>:<target>` names, in `MOVE_TARGETS` order, read from the
/// simulator's own table so the two cannot drift.
fn army_order_points() -> [(&'static str, f64, f64); 4] {
    let targets = or_ordr_core::env::MOVE_TARGETS;
    let points = or_ordr_core::env::ARMY_ORDER_POINTS;
    [
        (targets[0], points[0].0, points[0].1),
        (targets[1], points[1].0, points[1].1),
        (targets[2], points[2].0, points[2].1),
        (targets[3], points[3].0, points[3].1),
    ]
}

/// The three order channels `load_replay_corpus` can be asked to fill.
///
/// `unit_orders` is the measurement switch (`--unit-orders`): it feeds the decoded numeric records
/// as they are, which is how the distribution is reported. `ability` and `army` are the label
/// channels: each carries a table, and a record is fed only when that table names its label, so an
/// unmapped record can never enter a bucket (the rule §13.3 set for the presses).
pub(crate) struct CorpusChannels<'a> {
    pub(crate) unit_orders: bool,
    pub(crate) ability: Option<&'a or_ordr_learn::bc::OrderMap>,
    pub(crate) army: Option<&'a or_ordr_learn::bc::OrderMap>,
}

pub(crate) fn load_replay_corpus(
    path: &Path,
    channels: CorpusChannels<'_>,
) -> Result<ReplayCorpus, Box<dyn Error>> {
    let CorpusChannels {
        unit_orders,
        ability: ability_map,
        army: army_map,
    } = channels;
    let files = replay_probe::timeline::replay_files(path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if files.is_empty() {
        return Err(format!("no .w3g replay under {}", path.display()).into());
    }
    let mut timelines = Vec::with_capacity(files.len());
    let mut failures = Vec::new();
    let mut aggregate: BTreeMap<String, usize> = BTreeMap::new();
    let mut regions: BTreeMap<String, usize> = BTreeMap::new();
    let mut unit_order_total = 0usize;
    let mut target_bearing = 0usize;
    let mut presses = 0usize;
    let mut ability_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut selection = replay_probe::selection::SelectionSummary::default();
    let mut order_records = 0usize;
    let mut order_attributed = 0usize;
    let mut numeric_order_records = 0usize;
    let mut numeric_order_attributed = 0usize;
    let mut press_attributed = 0usize;
    let mut press_source_inside = 0usize;
    let mut ability_orders_fed = 0usize;
    let mut ability_presses_with_rawcode_order = 0usize;
    let mut army_records = 0usize;
    let mut army_labelled = 0usize;
    let mut army_orders_fed = 0usize;
    let mut army_unmapped = 0usize;
    let mut army_order_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut blz_sync_total = 0usize;
    let mut blz_sync_prefixes: BTreeMap<String, usize> = BTreeMap::new();
    let mut blz_sync_gameplay: BTreeMap<String, usize> = BTreeMap::new();
    let mut trigger_chat_total = 0usize;
    let mut player_chat_total = 0usize;
    let mut chat_fusions: BTreeMap<String, usize> = BTreeMap::new();
    let points = army_order_points();
    for file in files {
        match replay_probe::timeline::parse_file(&file) {
            Ok(raw) => {
                blz_sync_total += raw.syncs.len();
                for sync in &raw.syncs {
                    *blz_sync_prefixes.entry(sync.prefix.clone()).or_insert(0) += 1;
                }
                for (_, _, sync_key) in raw.sync_orders() {
                    *blz_sync_gameplay.entry(sync_key).or_insert(0) += 1;
                }
                trigger_chat_total += raw.trigger_chats.len();
                player_chat_total += raw.chat_messages.len();
                for (_, _, recipe) in raw.chat_fusion_orders() {
                    *chat_fusions.entry(recipe).or_insert(0) += 1;
                }
                // Numeric orders are unit and ability orders (`smart`, `attack`, `stop`, ...). They
                // are decoded and counted here, but the bucket timeline takes the rawcode orders
                // unless the run asks for them, because no action in `OrderMap` names one: adding
                // them by default would change every existing BC number without labelling anything
                // new (`rust/notes/REPLAY_BC_20261115.md` §11).
                for event in raw.numeric_orders() {
                    *aggregate.entry(event.order.clone()).or_insert(0) += 1;
                    unit_order_total += 1;
                    if let Some(target) = event.target {
                        target_bearing += 1;
                        for (name, x, y) in points {
                            let distance = ((f64::from(target[0]) - x).powi(2)
                                + (f64::from(target[1]) - y).powi(2))
                            .sqrt();
                            if distance <= REGION_TOLERANCE {
                                *regions.entry(name.to_owned()).or_insert(0) += 1;
                            }
                        }
                    }
                }
                for press in &raw.presses {
                    presses += 1;
                    if let Some(ability) = &press.ability_id {
                        *ability_counts.entry(ability.clone()).or_insert(0) += 1;
                        if press.order.is_some() {
                            ability_presses_with_rawcode_order += 1;
                        }
                    }
                }
                // The selection stream: what it did, and what it attributes. Reported on every run
                // for the same reason the unit-order totals are — the numbers are the point (§12).
                selection.merge(&raw.selection);
                let (records, attributed, _) = raw.order_attribution();
                order_records += records;
                order_attributed += attributed;
                let (numeric, numeric_attributed, _) = raw.numeric_order_attribution();
                numeric_order_records += numeric;
                numeric_order_attributed += numeric_attributed;
                let (_, presses_with_selection, source_inside) = raw.press_attribution();
                press_attributed += presses_with_selection;
                press_source_inside += source_inside;
                let orders: Vec<or_ordr_learn::bc::ReplayOrder> = raw
                    .events
                    .iter()
                    .filter(|event| unit_orders || event.is_rawcode())
                    .map(|event| or_ordr_learn::bc::ReplayOrder {
                        time_ms: event.time_ms,
                        player_id: event.player_id,
                        order: event.order.clone(),
                    })
                    .collect();
                // The command-card presses, as their own channel: only the ones an `OrderMap` row
                // names, and only the ones whose click is not already an order record (§12.4). A
                // press the table cannot name could only add an `unmapped_orders` row, so it stays
                // out of the buckets and in the reported press counts above.
                let abilities: Vec<or_ordr_learn::bc::ReplayOrder> = match ability_map {
                    None => Vec::new(),
                    Some(map) => raw
                        .ability_orders()
                        .into_iter()
                        .filter(|(_, _, ability)| map.lookup(ability).is_some())
                        .map(|(time_ms, player_id, ability)| or_ordr_learn::bc::ReplayOrder {
                            time_ms,
                            player_id,
                            order: ability,
                        })
                        .collect(),
                };
                ability_orders_fed += abilities.len();
                // The player's own unit orders, as the labels `army_order_label` derives: a stop by
                // its name, a ground move by its region. Only the ones a table row names are fed,
                // like the press channel — an unmapped label could only add an `unmapped_orders`
                // row — and every numeric record is counted into one of the three buckets so the
                // report can say what the channel left behind.
                let mut army: Vec<or_ordr_learn::bc::ReplayOrder> = Vec::new();
                if army_map.is_some() {
                    for event in raw.numeric_orders() {
                        army_records += 1;
                        let Some(label) = or_ordr_learn::bc::army_order_label(
                            &event.order,
                            event.target,
                            event.object,
                        ) else {
                            continue;
                        };
                        army_labelled += 1;
                        if !army_map.is_some_and(|map| map.lookup(&label).is_some()) {
                            army_unmapped += 1;
                            continue;
                        }
                        *army_order_counts.entry(label.clone()).or_insert(0) += 1;
                        army.push(or_ordr_learn::bc::ReplayOrder {
                            time_ms: event.time_ms,
                            player_id: event.player_id,
                            order: label,
                        });
                    }
                }
                army_orders_fed += army.len();
                timelines.push(
                    or_ordr_learn::bc::ReplayTimeline::from_orders(
                        file.display().to_string(),
                        orders,
                    )
                    .with_abilities(abilities)
                    .with_army_orders(army),
                );
            }
            Err(error) => failures.push((file.display().to_string(), error)),
        }
    }
    Ok(ReplayCorpus {
        timelines,
        failures,
        unit_orders: aggregate,
        target_regions: regions,
        target_bearing,
        unit_order_total,
        presses,
        ability_counts,
        ability_orders_fed,
        ability_presses_with_rawcode_order,
        army_records,
        army_labelled,
        army_orders_fed,
        army_unmapped,
        army_order_counts,
        selection,
        order_records,
        order_attributed,
        numeric_order_records,
        numeric_order_attributed,
        press_attributed,
        press_source_inside,
        blz_sync_total,
        blz_sync_prefixes,
        blz_sync_gameplay,
        trigger_chat_total,
        player_chat_total,
        chat_fusions,
    })
}

/// The built-in order -> action table plus an optional JSON extension.
///
/// `with_abilities` starts from [`or_ordr_learn::bc::OrderMap::simulator_with_abilities`] instead of
/// the plain table: the seven command-card abilities whose cast the simulator already implements
/// (`or_ordr_learn::bc::ABILITY_ORDERS`). `with_army` adds the unit-order rows
/// (`or_ordr_learn::bc::UNIT_ORDERS`), which are [`or_ordr_learn::bc::OrderTier::Movement`] and are
/// therefore read only where no purchase is legal. The default table is untouched by either, so a run
/// without the flags reads exactly the table it read before.
fn apply_order_map_overlay(
    map: &mut or_ordr_learn::bc::OrderMap,
    path: &Path,
) -> Result<(), Box<dyn Error>> {
    let text = std::fs::read_to_string(path)?;
    let extra: BTreeMap<String, String> = serde_json::from_str(&text).map_err(|error| {
        format!(
            "{}: {error} (expected an object of order -> action)",
            path.display()
        )
    })?;
    for (order, action) in extra {
        // A value that ends with `:` names a family (`recycle:`, `sell:special:`) and one with a `*`
        // segment names a token whose argument a replay cannot supply (`move:*:entry`): both are how
        // a per-unit action is spelled (`or_ordr_learn::bc::token_matches`). The check is that the
        // spelling names a real token once the part no replay can supply is filled in.
        let probe = if action.ends_with(':') {
            format!("{action}1")
        } else {
            action.replacen('*', "1", 1)
        };
        if !or_ordr_learn::action_supported(&probe) {
            return Err(format!(
                "{}: {order} -> {action} is not an action token the simulator knows",
                path.display()
            )
            .into());
        }
        map.insert(order, action);
    }
    Ok(())
}

pub(crate) fn load_order_map(
    path: Option<&Path>,
    with_abilities: bool,
    with_army: bool,
) -> Result<or_ordr_learn::bc::OrderMap, Box<dyn Error>> {
    let mut map = match (with_abilities, with_army) {
        (true, true) => or_ordr_learn::bc::OrderMap::simulator_with_all_orders(),
        (true, false) => or_ordr_learn::bc::OrderMap::simulator_with_abilities(),
        (false, true) => or_ordr_learn::bc::OrderMap::simulator_with_unit_orders(),
        (false, false) => or_ordr_learn::bc::OrderMap::simulator(),
    };
    if let Some(path) = path {
        apply_order_map_overlay(&mut map, path)?;
    }
    Ok(map)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_replay_timeline(
    replays: &Path,
    player: Option<u8>,
    bucket_window: u32,
    unit_orders: bool,
    ability_orders: bool,
    army_orders: bool,
    full_orders: bool,
    order_map: Option<&Path>,
    out: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    let map = if full_orders {
        let mut full = crate::mlp_cmd::build_full_order_map()?;
        if let Some(extra_path) = order_map {
            apply_order_map_overlay(&mut full, extra_path)?;
        }
        full
    } else {
        load_order_map(order_map, ability_orders, army_orders)?
    };
    let corpus = load_replay_corpus(
        replays,
        CorpusChannels {
            unit_orders,
            ability: (ability_orders || full_orders).then_some(&map),
            army: (army_orders || full_orders).then_some(&map),
        },
    )?;
    for (file, error) in &corpus.failures {
        eprintln!("skip {file}: {error}");
    }
    if corpus.timelines.is_empty() {
        return Err("no replay could be parsed".into());
    }
    let full_timelines = if full_orders {
        Some(crate::mlp_cmd::load_replay_timelines(replays, &map)?)
    } else {
        None
    };
    let active_timelines = full_timelines.as_deref().unwrap_or(&corpus.timelines);
    let buckets = or_ordr_learn::bc::TimelineBuckets::from_timelines(active_timelines, player);
    let stats = buckets.matched_order_stats(&map);
    let mapped = buckets.mapped_orders(&map);
    let unmapped = buckets.unmapped_orders(&map);
    println!(
        "replays={} orders={} rounds={} mapped_orders={} unmapped_orders={} window={bucket_window}",
        buckets.replays,
        buckets.orders,
        buckets.buckets.len(),
        mapped.len(),
        unmapped.len()
    );
    if full_orders {
        println!(
            "full_orders_stats: mapped={} ({} ev) fusions={} ({} ev: ET={}/{} IM={}/{} TR={}/{} IF={}/{} YY={}/{}) \
             traits={} ({} ev) navi={} ({} ev) unmapped={} ({} ev)",
            stats.mapped_distinct,
            stats.mapped_events,
            stats.fusion_distinct,
            stats.fusion_events,
            stats.et_distinct,
            stats.et_events,
            stats.im_distinct,
            stats.im_events,
            stats.tr_distinct,
            stats.tr_events,
            stats.if_distinct,
            stats.if_events,
            stats.yy_distinct,
            stats.yy_events,
            stats.trait_distinct,
            stats.trait_events,
            stats.navi_distinct,
            stats.navi_events,
            stats.unmapped_distinct,
            stats.unmapped_events,
        );
    }
    let mut players: Vec<(&u8, &usize)> = buckets.players.iter().collect();
    players.sort_by(|a, b| b.1.cmp(a.1));
    let slots: Vec<String> = players
        .iter()
        .map(|(slot, count)| format!("{slot}:{count}"))
        .collect();
    println!("players(order counts): {}", slots.join(" "));
    // What the fourcc filter drops: the unit and ability orders the replays also carry. Reported
    // whether or not they were fed to the buckets, because the number itself is the point (§11).
    println!(
        "unit_orders={} distinct={} fed_to_buckets={unit_orders}",
        corpus.unit_order_total,
        corpus.unit_orders.len()
    );
    // The ability channel (`--ability-orders`): the presses that became orders of their own, and the
    // ones left alone because their click is already a rawcode order in `events` (§12.4).
    println!(
        "ability_orders={} fed_to_buckets={ability_orders} in_buckets={} presses_with_a_rawcode_order={}",
        corpus.ability_orders_fed,
        buckets.ability_orders,
        corpus.ability_presses_with_rawcode_order
    );
    // The unit-order channel (`--army-orders`): every numeric record into one of the four buckets,
    // so the numbers and the fed count add up to the 40,019 §11 decoded.
    println!(
        "army_orders={} fed_to_buckets={army_orders} in_buckets={} labelled={} unmapped={} records={}",
        corpus.army_orders_fed,
        buckets.army_orders,
        corpus.army_labelled,
        corpus.army_unmapped,
        corpus.army_records
    );
    if army_orders {
        let mut ranked: Vec<(&String, &usize)> = corpus.army_order_counts.iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let rows: Vec<String> = ranked
            .iter()
            .map(|(label, count)| format!("{label}:{count}"))
            .collect();
        println!("army orders by label: {}", rows.join(" "));
    }
    let mut unit_ranked: Vec<(&String, &usize)> = corpus.unit_orders.iter().collect();
    unit_ranked.sort_by(|a, b| b.1.cmp(a.1));
    for (order, count) in unit_ranked.iter().take(20) {
        let share = **count as f64 / corpus.unit_order_total.max(1) as f64;
        println!("  {count:>7}  {share:.4}  {order:<16} -");
    }
    let targeted: usize = corpus.target_regions.values().sum();
    let mut regions: Vec<(&String, &usize)> = corpus.target_regions.iter().collect();
    regions.sort_by(|a, b| b.1.cmp(a.1));
    println!(
        "unit_order_targets_within_{:.0}mu={:?}",
        REGION_TOLERANCE,
        regions
            .iter()
            .map(|(name, count)| format!("{name}:{count}"))
            .collect::<Vec<_>>()
    );
    println!(
        "unit_order_targets_at_an_army_point={targeted} of {target_bearing} target-bearing records",
        target_bearing = corpus.target_bearing
    );
    let mut abilities: Vec<(&String, &usize)> = corpus.ability_counts.iter().collect();
    abilities.sort_by(|a, b| b.1.cmp(a.1));
    println!(
        "command_card_presses={} abilities={} top={:?}",
        corpus.presses,
        corpus.ability_counts.len(),
        abilities
            .iter()
            .take(6)
            .map(|(ability, count)| format!("{ability}:{count}"))
            .collect::<Vec<_>>()
    );
    // The selection stream (§12): the units behind each order record, and the press ground truth.
    let selection_report = replay_probe::selection::AttributionReport {
        records: corpus.order_records,
        attributed: corpus.order_attributed,
        numeric_records: corpus.numeric_order_records,
        numeric_attributed: corpus.numeric_order_attributed,
        presses: corpus.ability_counts.values().sum(),
        press_with_selection: corpus.press_attributed,
        press_source_inside: corpus.press_source_inside,
    };
    for line in replay_probe::selection::report_lines(&corpus.selection, &selection_report) {
        println!("{line}");
    }
    let sync_gameplay_total: usize = corpus.blz_sync_gameplay.values().sum();
    let chat_fusion_total: usize = corpus.chat_fusions.values().sum();
    let chat_tiers: Vec<String> = ["ET", "IM", "TR", "IF", "YY"]
        .into_iter()
        .map(|tier| {
            let ids = corpus
                .chat_fusions
                .keys()
                .filter(|id| id.starts_with(tier))
                .count();
            let ev: usize = corpus
                .chat_fusions
                .iter()
                .filter(|(id, _)| id.starts_with(tier))
                .map(|(_, c)| *c)
                .sum();
            format!("{tier}:{ids}ids/{ev}ev")
        })
        .collect();
    println!(
        "blz_sync: total={} distinct_prefixes={} gameplay_decoded={} (distinct={})",
        corpus.blz_sync_total,
        corpus.blz_sync_prefixes.len(),
        sync_gameplay_total,
        corpus.blz_sync_gameplay.len()
    );
    println!(
        "chat_fusions: total={chat_fusion_total} distinct={} map_trigger_chat_0x60={} player_chat_0x20={} ({})",
        corpus.chat_fusions.len(),
        corpus.trigger_chat_total,
        corpus.player_chat_total,
        chat_tiers.join(" ")
    );
    println!("top orders:");
    for (order, count) in buckets.global.ranked.iter().take(20) {
        let share = *count as f64 / buckets.orders.max(1) as f64;
        let action = map.lookup(order).unwrap_or_else(|| "-".to_owned());
        println!("  {count:>7}  {share:.4}  {order:<6} {action}");
    }
    println!("rounds:");
    for (round, bucket) in &buckets.buckets {
        let top: Vec<String> = bucket
            .ranked
            .iter()
            .take(4)
            .map(|(order, count)| format!("{order}x{count}"))
            .collect();
        println!("  r{round:<3} orders={:<6} {}", bucket.total, top.join(" "));
    }
    if let Some(path) = out {
        let payload = serde_json::json!({
            "command": "replay-timeline",
            "replays": buckets.replays,
            "orders": buckets.orders,
            "player": player,
            "bucket_window": bucket_window,
            "mapped_orders": mapped,
            "unmapped_orders": unmapped,
            "unit_orders": corpus.unit_orders,
            "unit_orders_fed_to_buckets": unit_orders,
            "ability_orders": {
                "fed_to_buckets": ability_orders,
                "in_buckets": buckets.ability_orders,
                "presses_with_a_rawcode_order": corpus.ability_presses_with_rawcode_order,
            },
            "army_orders": {
                "fed_to_buckets": army_orders,
                "in_buckets": buckets.army_orders,
                "records": corpus.army_records,
                "labelled": corpus.army_labelled,
                "unmapped": corpus.army_unmapped,
                "by_label": corpus.army_order_counts,
            },
            "unit_order_targets_at_an_army_point": corpus.target_regions,
            "unit_order_target_bearing_records": corpus.target_bearing,
            "selection_stream": {
                "changes": corpus.selection.changes(),
                "mode_add": corpus.selection.mode_add,
                "mode_deselect": corpus.selection.mode_deselect,
                "mode_unknown": corpus.selection.mode_unknown,
                "subgroup_switches": corpus.selection.subgroup_switches,
                "single_selects": corpus.selection.single_selects,
                "distinct_units": corpus.selection.units_seen,
                "max_selection": corpus.selection.max_selection,
                "groups": corpus
                    .selection
                    .group_usage()
                    .into_iter()
                    .map(|(group, assigned, recalled)| serde_json::json!({
                        "group": group,
                        "assigned": assigned,
                        "recalled": recalled,
                    }))
                    .collect::<Vec<_>>(),
            },
            "order_attribution": {
                "records": corpus.order_records,
                "attributed": corpus.order_attributed,
                "numeric_records": corpus.numeric_order_records,
                "numeric_attributed": corpus.numeric_order_attributed,
            },
            "press_attribution": {
                "with_selection": corpus.press_attributed,
                "source_in_selection": corpus.press_source_inside,
            },
            "blz_sync": {
                "total": corpus.blz_sync_total,
                "prefixes": corpus.blz_sync_prefixes,
                "gameplay": corpus.blz_sync_gameplay,
            },
            "chat_fusions": {
                "map_trigger_chat_0x60": corpus.trigger_chat_total,
                "player_chat_0x20": corpus.player_chat_total,
                "by_recipe": corpus.chat_fusions,
            },
            "matched_order_stats": stats,
            "rounds": buckets
                .buckets
                .iter()
                .map(|(round, bucket)| serde_json::json!({
                    "round": round,
                    "orders": bucket.total,
                    "ranked": bucket.ranked,
                    "breadth": bucket.breadth,
                    "sequence": bucket.sequence,
                }))
                .collect::<Vec<_>>(),
        });
        std::fs::write(path, serde_json::to_vec_pretty(&payload)?)?;
        println!("wrote the timeline profile to {}", path.display());
    }
    Ok(())
}

pub(crate) struct BcRequest<'a> {
    pub(crate) replays: &'a Path,
    pub(crate) player: Option<u8>,
    pub(crate) order_map: Option<&'a Path>,
    /// Feed the command-card presses into the buckets and the ability rows into the table.
    pub(crate) ability_orders: bool,
    /// Feed the player's own unit orders (stop, and a ground move onto one of the four army points)
    /// into the buckets, and the movement rows into the table.
    pub(crate) army_orders: bool,
    pub(crate) difficulty: &'a str,
    pub(crate) mode: &'a str,
    pub(crate) seed_start: u64,
    pub(crate) episodes: usize,
    pub(crate) epochs: usize,
    pub(crate) lr: f64,
    pub(crate) max_steps: usize,
    pub(crate) max_decisions: usize,
    pub(crate) bucket_window: u32,
    pub(crate) weight_decay: f64,
    /// `count`, `replay` or `sequence`: what ranks a round's orders into the label preference.
    pub(crate) bucket_ranking: &'a str,
    pub(crate) backend: &'a str,
    pub(crate) allow_open_gates: bool,
    pub(crate) out: &'a Path,
    pub(crate) report: Option<&'a Path>,
    /// Export the clone's play-through as a `train-mlp --bc-dataset` file.
    pub(crate) dump_mlp_dataset: Option<&'a Path>,
}

pub(crate) fn run_train_bc(request: BcRequest<'_>) -> Result<(), Box<dyn Error>> {
    let BcRequest {
        replays,
        player,
        order_map,
        ability_orders,
        army_orders,
        difficulty,
        mode,
        seed_start,
        episodes,
        epochs,
        lr,
        max_steps,
        max_decisions,
        bucket_window,
        weight_decay,
        bucket_ranking,
        backend,
        allow_open_gates,
        out,
        report,
        dump_mlp_dataset,
    } = request;
    require_backend(backend)?;
    let difficulty = parse_difficulty(difficulty)?;
    require_mode(mode, difficulty)?;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    if epochs == 0 {
        return Err("--epochs must be greater than zero".into());
    }
    if max_decisions == 0 {
        return Err("--max-decisions must be greater than zero".into());
    }
    if !(lr.is_finite() && lr > 0.0) {
        return Err("--lr must be a positive finite number".into());
    }
    if !(0.0..1.0).contains(&weight_decay) {
        return Err("--weight-decay must be in [0, 1)".into());
    }
    let Some(bucket_ranking) = or_ordr_learn::bc::BucketRanking::parse(bucket_ranking) else {
        return Err(format!(
            "--bucket-ranking {bucket_ranking:?} is not one of count, replay, sequence"
        )
        .into());
    };
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    // The same seed rule `train` carries: a BC rollout drives the simulator, so it may only touch
    // the train split and never a contaminated range.
    or_ordr_learn::curriculum::validate_seeds(
        &seeds,
        Some(&or_ordr_learn::curriculum::TRAIN_SPLIT),
    )
    .map_err(|error| format!("BC seeds rejected: {error}"))?;
    // The fidelity gate is unconditional for training and promotion. `train-bc` may also run as a
    // labelled diagnostic with `--allow-open-gates`: the supervision is then the replay orders read
    // through an incomplete simulator, so the numbers describe the pipeline and not the map, and
    // every artefact of the run says so. Without the flag a family gap stays a hard refusal.
    let open_gaps: Vec<&'static str> = if allow_open_gates {
        let gaps =
            or_ordr_core::audit::family_gaps_for(difficulty, or_ordr_core::audit::Mode::Off);
        if !gaps.is_empty() {
            eprintln!(
                "warning: DIAGNOSTIC ONLY -- running with {} open fidelity family(ies) ({}): the \
                 replay orders are supervised against an incomplete simulator, so every number \
                 below describes the pipeline and not the map, and the checkpoint is not \
                 promotion evidence",
                gaps.len(),
                gaps.join(", ")
            );
        }
        gaps
    } else {
        require_family_gaps(difficulty)?;
        Vec::new()
    };
    // The table first: each flag decides both sides of its opt-in — which records become orders and
    // which action each one names — so they always move together.
    let order_map_value = load_order_map(order_map, ability_orders, army_orders)?;
    let corpus = load_replay_corpus(
        replays,
        CorpusChannels {
            unit_orders: false,
            ability: ability_orders.then_some(&order_map_value),
            army: army_orders.then_some(&order_map_value),
        },
    )?;
    for (file, error) in &corpus.failures {
        eprintln!("skip {file}: {error}");
    }
    if corpus.timelines.is_empty() {
        return Err("no replay could be parsed: nothing to clone".into());
    }
    let profile_requested = order_config_with_mode(difficulty, seed_start, mode).profile;
    let profile_ran = if backend == "ordr" {
        IMPLEMENTED_PROFILE.to_owned()
    } else {
        "bandit".to_owned()
    };
    if profile_requested != profile_ran {
        eprintln!(
            "warning: requested profile {profile_requested:?} but core implements {profile_ran:?}; \
             story, quests, held items and the event clock are not simulated"
        );
    }
    let config = or_ordr_learn::bc::BcConfig {
        epochs,
        learning_rate: lr,
        seeds: seeds.clone(),
        max_steps,
        max_decisions,
        bucket_window,
        weight_decay,
        player,
        bucket_ranking,
        order_map: order_map_value,
    };
    // Zero start: every weight is learned from the replay orders, so no hand-written, encoded or
    // designer-chosen starting point enters the pipeline.
    let mut policy = LinearSoftmaxPolicy::new();
    let bc_report = match backend {
        "bandit" => {
            or_ordr_learn::bc::train_bc(&mut policy, &corpus.timelines, &config, |_seed| {
                BanditSim::new()
            })?
        }
        "ordr" => or_ordr_learn::bc::train_bc(&mut policy, &corpus.timelines, &config, |seed| {
            EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode))
        })?,
        _ => unreachable!("require_backend validated the backend"),
    };
    for epoch in &bc_report.epochs {
        println!(
            "epoch {}: decisions={} labelled={} unlabelled={} mean_nll={:.6} p_target={:.4} \
             accuracy={:.4} clears={} |w|={:.4}",
            epoch.epoch,
            epoch.decisions,
            epoch.labelled,
            epoch.unlabelled,
            epoch.mean_nll,
            epoch.mean_target_probability,
            epoch.accuracy,
            epoch.clears,
            epoch.param_l2
        );
        // Which corpus row named each label: a widened table has to be judged on this, not on the
        // count alone — a movement label and a purchase cost the same decision.
        if !epoch.label_orders.is_empty() {
            let mut rows: Vec<(&String, &usize)> = epoch.label_orders.iter().collect();
            rows.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
            let listed: Vec<String> = rows
                .iter()
                .map(|(order, count)| format!("{order}x{count}"))
                .collect();
            println!("  labels by order: {}", listed.join(" "));
        }
        // Why the unlabelled decisions were unlabelled: without this a 1.4% label rate cannot be
        // attributed to the corpus, the round buckets, or the state the simulator offered.
        let drops = &epoch.label_drops;
        if drops.dropped() > 0 {
            println!(
                "  label drops: no_bucket={} bucket_without_mapped_order={} mapped_but_illegal_now={} \
                 (other_mapped_legal={} none_mapped_legal={}) buckets(round/neighbour/corpus)={}/{}/{} \
                 corpus_bucket_would_have_labelled={}",
                drops.no_bucket,
                drops.bucket_without_mapped_order,
                drops.mapped_but_illegal_now,
                drops.mapped_but_illegal_now_with_other_mapped_legal,
                drops.mapped_but_illegal_now_without_any_mapped_legal,
                drops.bucket_round,
                drops.bucket_neighbour,
                drops.bucket_corpus,
                drops.corpus_bucket_would_have_labelled
            );
            // Where in the map the drops sit, against how many decisions that round took: a round
            // that lost every decision and one that lost a tenth of them read the same in the row
            // above. The rawcode row then names what the round asked for and the state refused, so
            // the next run does not need a rebuilt harness to say which shop row was the wall.
            println!("  drops by round: {}", drops.round_summary());
        }
    }
    std::fs::write(out, policy.to_json()?)?;
    println!(
        "bc cloned {} replays / {} orders ({} rounds) on {} {} seeds for {} epochs -> {}",
        bc_report.replays,
        bc_report.orders,
        bc_report.rounds,
        difficulty.stage_label(),
        seeds.len(),
        epochs,
        out.display()
    );
    println!(
        "ability orders: {} fed={ability_orders} presses_with_a_rawcode_order={}",
        bc_report.ability_orders, corpus.ability_presses_with_rawcode_order
    );
    println!(
        "army orders: {} fed={army_orders} of {} numeric record(s) ({} labelled, {} unmapped)",
        bc_report.army_orders,
        corpus.army_records,
        corpus.army_labelled,
        corpus.army_unmapped
    );
    if army_orders && !corpus.army_order_counts.is_empty() {
        let mut rows: Vec<(&String, &usize)> = corpus.army_order_counts.iter().collect();
        rows.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let listed: Vec<String> = rows
            .iter()
            .map(|(label, count)| format!("{label}x{count}"))
            .collect();
        println!("army orders by label: {}", listed.join(" "));
    }
    println!("label ranking: {}", bucket_ranking.as_str());
    println!("mapped orders: {:?}", bc_report.mapped_orders);
    if !bc_report.unmapped_orders.is_empty() {
        let mut unmapped: Vec<(&String, &usize)> = bc_report.unmapped_orders.iter().collect();
        unmapped.sort_by(|a, b| b.1.cmp(a.1));
        let rows: Vec<String> = unmapped
            .iter()
            .take(12)
            .map(|(order, count)| format!("{order}x{count}"))
            .collect();
        println!(
            "unmapped orders (cover them with --order-map): {}",
            rows.join(" ")
        );
    }
    if let Some(path) = report {
        std::fs::write(path, serde_json::to_vec_pretty(&bc_report)?)?;
        println!("wrote the BC report to {}", path.display());
    }
    // The bridge to the neural lane: play the finished clone out on the same seeds and export the
    // sequence it drove in `train-mlp --bc-dataset` shape. Nothing is retrained here -- the tokens
    // are what the clone does, and the `labels` mask keeps the decisions the corpus did not label
    // (the filler that had to play a round) out of the neural lane's objective.
    let mut dataset_export: Option<(usize, usize, usize)> = None;
    if let Some(path) = dump_mlp_dataset {
        let rollouts = match backend {
            "bandit" => or_ordr_learn::bc::collect_rollouts(
                &policy,
                &corpus.timelines,
                &config,
                |_seed| BanditSim::new(),
            )?,
            "ordr" => or_ordr_learn::bc::collect_rollouts(
                &policy,
                &corpus.timelines,
                &config,
                |seed| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode)),
            )?,
            _ => unreachable!("require_backend validated the backend"),
        };
        let logs: Vec<or_ordr_mlp::ActionLog> = rollouts
            .iter()
            .map(|roll| or_ordr_mlp::ActionLog {
                difficulty: difficulty.stage_label().to_owned(),
                mode: mode.to_owned(),
                seed: roll.seed,
                actions: roll.actions.clone(),
                labels: Some(roll.labelled.clone()),
            })
            .collect();
        or_ordr_mlp::write_action_log(path, &logs)?;
        let decisions: usize = rollouts.iter().map(|roll| roll.actions.len()).sum();
        let labels: usize = rollouts.iter().map(|roll| roll.label_count()).sum();
        let clears: usize = rollouts.iter().map(|roll| roll.clears).sum();
        println!(
            "mlp dataset: {} episode(s), {} decision(s), {} replay label(s) ({:.1}%), mode {mode} \
             -> {}",
            rollouts.len(),
            decisions,
            labels,
            if decisions == 0 {
                0.0
            } else {
                labels as f64 / decisions as f64 * 100.0
            },
            path.display()
        );
        if rollouts.len() < seeds.len() {
            println!(
                "mlp dataset: {} of {} seed(s) produced no decision and were left out",
                seeds.len() - rollouts.len(),
                seeds.len()
            );
        }
        println!(
            "mlp dataset: {} clear(s) in the exported play-through; warm-start with `train-mlp \
             --bc-dataset {} --mode {mode}`",
            clears,
            path.display()
        );
        dataset_export = Some((rollouts.len(), decisions, labels));
    }
    let mut summary = serde_json::json!({
        "command": "train-bc",
        "difficulty_id": difficulty as u8,
        "epochs": epochs,
        "seeds": seeds.len(),
        "labelled": bc_report.labelled(),
        "ability_orders": bc_report.ability_orders,
        "army_orders": bc_report.army_orders,
        "diagnostic_only": !open_gaps.is_empty(),
        "open_gates": open_gaps,
        "note": "behaviour cloning is not promotion evidence: score the checkpoint on the holdout",
    });
    if let Some((exported, decisions, labels)) = dataset_export {
        summary["mlp_dataset"] = serde_json::json!({
            "episodes": exported,
            "decisions": decisions,
            "labels": labels,
        });
    }
    println!("summary {summary}");
    Ok(())
}

pub(crate) struct BcFtRequest<'a> {
    pub(crate) checkpoint: &'a Path,
    pub(crate) difficulty: &'a str,
    pub(crate) mode: &'a str,
    pub(crate) seed_start: u64,
    pub(crate) episodes: usize,
    pub(crate) passes: usize,
    pub(crate) lr: f64,
    pub(crate) discount: f64,
    pub(crate) baseline: &'a str,
    pub(crate) advantage_scale: &'a str,
    pub(crate) max_steps: usize,
    pub(crate) threads: usize,
    pub(crate) memory_budget_gb: u64,
    pub(crate) backend: &'a str,
    pub(crate) prior_log: Option<&'a Path>,
    pub(crate) out: &'a Path,
}

pub(crate) fn run_train_bc_ft(request: BcFtRequest<'_>) -> Result<(), Box<dyn Error>> {
    let BcFtRequest {
        checkpoint,
        difficulty,
        mode,
        seed_start,
        episodes,
        passes,
        lr,
        discount,
        baseline,
        advantage_scale,
        max_steps,
        threads,
        memory_budget_gb,
        backend,
        prior_log,
        out,
    } = request;
    require_backend(backend)?;
    let difficulty = parse_difficulty(difficulty)?;
    require_mode(mode, difficulty)?;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    if passes == 0 {
        return Err("--passes must be greater than zero".into());
    }
    resolve_memory_plan(
        episodes,
        memory_budget_gb,
        &format!(
            "each pass applies {} update(s) instead of 1 (chunked update cadence)",
            memory_plan(episodes, memory_budget_gb).chunk_count()
        ),
    )?;
    if !(lr.is_finite() && lr > 0.0) {
        return Err("--lr must be a positive finite number".into());
    }
    if !(discount > 0.0 && discount <= 1.0) {
        return Err("--discount must be in (0, 1]".into());
    }
    let baseline = match baseline {
        "mean" => Baseline::Mean,
        "loo" => Baseline::Loo,
        "round" => Baseline::Round,
        other => {
            return Err(format!("unknown --baseline {other:?}; expected mean, loo or round").into())
        }
    };
    let advantage_scale = match advantage_scale {
        "raw" => AdvantageScale::Raw,
        "unit" => AdvantageScale::Unit,
        other => {
            return Err(format!("unknown --advantage-scale {other:?}; expected raw or unit").into())
        }
    };
    let prior_lines = read_prior_log(prior_log)?;
    let decision = or_ordr_learn::require_ordered_start(difficulty, prior_lines.as_deref(), false)?;
    if decision.unordered {
        eprintln!("{}", or_ordr_learn::UNORDERED_WARNING);
    }
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    or_ordr_learn::curriculum::validate_seeds(
        &seeds,
        Some(&or_ordr_learn::curriculum::TRAIN_SPLIT),
    )
    .map_err(|error| format!("train seeds rejected: {error}"))?;
    require_family_gaps(difficulty)?;
    // The fine-tune continues from the clone. `TrainSpec::initial_mean` stays `None`: it is the CEM
    // search's starting mean, and REINFORCE does not read it. The reward contract is unchanged, so
    // `run_training_capped` still refuses anything but the map's win/loss.
    let mut policy = LinearSoftmaxPolicy::from_json(&std::fs::read_to_string(checkpoint)?)?;
    let started_l2 = policy
        .weights
        .iter()
        .map(|weight| weight * weight)
        .sum::<f64>()
        .sqrt();
    println!(
        "bc fine-tune start: |w|={started_l2:.4} from {}",
        checkpoint.display()
    );
    let spec = TrainSpec {
        difficulty,
        seeds,
        passes,
        max_steps,
        initial_mean: None,
        config: ReinforceConfig {
            learning_rate: lr,
            discount,
            baseline,
            advantage_scale,
            ..ReinforceConfig::default()
        },
    };
    let (threads, available) = resolve_threads(threads)?;
    let pool = training_pool(threads)?;
    eprintln!("threads: {threads} of {available}");
    let reports = pool.install(|| match backend {
        "bandit" => {
            let make = |_seed: u64| BanditSim::new();
            run_training_capped(&mut policy, &spec, memory_budget_gb, make)
        }
        "ordr" => {
            let make = |seed: u64| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode));
            run_training_capped(&mut policy, &spec, memory_budget_gb, make)
        }
        _ => unreachable!("require_backend validated the backend"),
    })?;
    for report in &reports {
        println!(
            "pass {}: chunks={} used={} truncated={} grad_l2={:.6} |w|={:.4} delta_l2={:.6} \
             baseline={:?} scale={:?} mean_rounds={:.2} clears={}",
            report.pass,
            report.chunks,
            report.update.n_used,
            report.update.n_truncated_excluded,
            report.update.grad_l2,
            report.update.param_l2,
            report.update.param_delta_l2,
            report.update.baseline,
            report.update.advantage_scale,
            report.mean_rounds,
            report.clears
        );
    }
    std::fs::write(out, policy.to_json()?)?;
    let final_l2 = policy
        .weights
        .iter()
        .map(|weight| weight * weight)
        .sum::<f64>()
        .sqrt();
    println!(
        "bc fine-tuned {} on {} seeds ({} passes) -> {}",
        difficulty.stage_label(),
        spec.seeds.len(),
        passes,
        out.display()
    );
    println!(
        "summary {}",
        serde_json::json!({
            "command": "train-bc-ft",
            "difficulty_id": difficulty as u8,
            "unordered": decision.unordered,
            "started_l2": started_l2,
            "final_l2": final_l2,
        })
    );
    Ok(())
}
