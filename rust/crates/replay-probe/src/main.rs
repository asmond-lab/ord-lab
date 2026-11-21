use std::collections::BTreeMap;
use std::env;
use std::path::PathBuf;

use replay_probe::selection::{
    report_lines, AttributionReport, SelectionSummary, SelectionTracker,
};
use replay_probe::timeline::{
    decode_blz_sync, decode_chat_fusion, fourcc_label, numeric_order_id, numeric_order_label,
    order_from_payload,
};
use w3grs::action::Action;
use w3grs::game_data::GameDataBlock;

fn main() {
    let arguments: Vec<String> = env::args().skip(1).collect();
    if arguments.is_empty() {
        eprintln!("usage: replay-probe <replay.w3g|dir> [more...]");
        std::process::exit(2);
    }
    // A directory argument is expanded to its `.w3g` files, so a corpus can be tallied in one run
    // (`replays/nightmare_isekai_clears`).
    let mut paths: Vec<String> = Vec::new();
    for argument in &arguments {
        let candidate = PathBuf::from(argument);
        if candidate.is_dir() {
            match replay_probe::timeline::replay_files(&candidate) {
                Ok(files) if files.is_empty() => {
                    eprintln!("skip {argument}: no .w3g file");
                }
                Ok(files) => paths.extend(files.iter().map(|file| file.display().to_string())),
                Err(error) => eprintln!("skip {argument}: {error}"),
            }
            continue;
        }
        paths.push(argument.clone());
    }
    if paths.is_empty() {
        eprintln!("no replay to probe");
        std::process::exit(2);
    }

    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    let mut grand_total = 0usize;
    let mut parsed = 0usize;
    let mut total_actions = 0usize;
    let mut shape: BTreeMap<String, usize> = BTreeMap::new();
    let mut opcodes: BTreeMap<u8, usize> = BTreeMap::new();
    let mut raw_totals: BTreeMap<String, usize> = BTreeMap::new();
    let mut samples: Vec<String> = Vec::new();
    let mut timeline: Vec<(u32, String)> = Vec::new();
    // `0x10`/`0x11`/`0x12` order-id slots that hold a numeric order id rather than a fourcc: the
    // unit and ability orders the timeline used to drop. Counted here without a filter, so the
    // tally shows every id the corpus carries.
    let mut numeric_totals: BTreeMap<String, usize> = BTreeMap::new();
    let mut numeric_by_opcode: BTreeMap<u8, usize> = BTreeMap::new();
    let mut ability_totals: BTreeMap<String, usize> = BTreeMap::new();
    let mut zero_ability_presses = 0usize;
    // The selection stream: what it did, and how much of the order log it attributes.
    let mut selection = SelectionSummary::default();
    let mut order_records = 0usize;
    let mut order_attributed = 0usize;
    let mut order_sole_unit = 0usize;
    let mut order_selection_sizes: BTreeMap<usize, usize> = BTreeMap::new();
    let mut numeric_records = 0usize;
    let mut numeric_attributed = 0usize;
    let mut numeric_sole_unit = 0usize;
    let mut press_with_selection = 0usize;
    let mut press_source_inside = 0usize;
    let mut blz_sync_total = 0usize;
    let mut blz_sync_prefixes: BTreeMap<String, usize> = BTreeMap::new();
    let mut blz_sync_decoded: BTreeMap<String, usize> = BTreeMap::new();
    let mut trigger_chat_total = 0usize;
    let mut player_chat_total = 0usize;
    let mut chat_fusion_totals: BTreeMap<String, usize> = BTreeMap::new();

    for path in &paths {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("skip {path}: {error}");
                continue;
            }
        };
        let parser = w3grs::ReplayParser::new();
        let output = match parser.parse(&bytes) {
            Ok(output) => output,
            Err(error) => {
                eprintln!("skip {path}: {error:?}");
                continue;
            }
        };
        parsed += 1;
        for block in &output.game_data_blocks {
            if let GameDataBlock::PlayerChatMessage(_) = block {
                player_chat_total += 1;
            }
        }
        let mut tracker = SelectionTracker::new();
        for timed in output.iter_timed_actions() {
            total_actions += 1;
            // The selection is applied in command order, before the record that follows it in the
            // same block is attributed: that is the order a player produced (`selection` module).
            tracker.apply(timed.player_id, timed.action);
            let selected = tracker.selection(timed.player_id);
            match timed.action {
                Action::BlzSync { identifier, value } => {
                    blz_sync_total += 1;
                    *blz_sync_prefixes.entry(identifier.clone()).or_insert(0) += 1;
                    if let Some(key) = decode_blz_sync(identifier, value) {
                        *blz_sync_decoded.entry(key).or_insert(0) += 1;
                    }
                }
                Action::MapTriggerChatCommand { command, .. } => {
                    trigger_chat_total += 1;
                    if let Some(recipe) = decode_chat_fusion(command) {
                        *chat_fusion_totals.entry(recipe.to_owned()).or_insert(0) += 1;
                    }
                }
                _ => {}
            }
            // A command-card press carries both the button it pressed and an order id. The button is
            // tallied here so the map's ability surface is visible; the press' own order id is not
            // added to the named-order tally, because 13,552 of the corpus' 26,176 presses repeat an
            // `0x10`/`0x11`/`0x12` record at the same timestamp and slot (notes §11).
            if let Action::CommandCardSource {
                ability_id,
                source_unit_tag,
                ..
            } = timed.action
            {
                if *ability_id == [0u8; 4] {
                    zero_ability_presses += 1;
                } else {
                    *ability_totals
                        .entry(fourcc_label(ability_id))
                        .or_insert(0usize) += 1;
                    if !selected.is_empty() {
                        press_with_selection += 1;
                    }
                    if selected.contains(source_unit_tag) {
                        press_source_inside += 1;
                    }
                }
            }
            let label = match timed.action {
                Action::UnitBuildingAbilityNoParams { order_id, .. } => {
                    tally_order_selection(
                        selected,
                        order_id,
                        &mut order_records,
                        &mut order_attributed,
                        &mut order_sole_unit,
                        &mut order_selection_sizes,
                        &mut numeric_records,
                        &mut numeric_attributed,
                        &mut numeric_sole_unit,
                    );
                    numeric_slot_tally(0x10, order_id, &mut numeric_totals, &mut numeric_by_opcode)
                }
                Action::UnitBuildingAbilityTargetPosition { order_id, .. } => {
                    tally_order_selection(
                        selected,
                        order_id,
                        &mut order_records,
                        &mut order_attributed,
                        &mut order_sole_unit,
                        &mut order_selection_sizes,
                        &mut numeric_records,
                        &mut numeric_attributed,
                        &mut numeric_sole_unit,
                    );
                    numeric_slot_tally(0x11, order_id, &mut numeric_totals, &mut numeric_by_opcode)
                }
                Action::UnitBuildingAbilityTargetPositionObject { order_id, .. } => {
                    tally_order_selection(
                        selected,
                        order_id,
                        &mut order_records,
                        &mut order_attributed,
                        &mut order_sole_unit,
                        &mut order_selection_sizes,
                        &mut numeric_records,
                        &mut numeric_attributed,
                        &mut numeric_sole_unit,
                    );
                    numeric_slot_tally(0x12, order_id, &mut numeric_totals, &mut numeric_by_opcode)
                }
                // A cleared run is driven mostly by plain unit orders, which the ability arms do not
                // cover. Count every action kind so the prior is not silently empty.
                other => {
                    let tag = format!("{other:?}");
                    let head = tag.split([' ', '{']).next().unwrap_or("?").to_owned();
                    *shape.entry(head).or_insert(0usize) += 1;
                    if let Action::OpaqueDroppedAction {
                        normalized_opcode,
                        payload,
                        ..
                    } = &other
                    {
                        *opcodes.entry(*normalized_opcode).or_insert(0usize) += 1;
                        if samples.len() < 6 {
                            samples.push(
                                payload
                                    .iter()
                                    .take(16)
                                    .map(|b| format!("{b:02x}"))
                                    .collect::<Vec<_>>()
                                    .join(" "),
                            );
                        }
                        // Opcode 122 (0x7A, the right-click/order card) packs `u32 x, u32 y` and then
                        // the order id as ASCII fourcc bytes in reverse order, so `41 46 36 30` is
                        // `06FA` of `h06FA`. Scan for that fourcc instead of reading a fixed offset:
                        // the coordinate block is always before it and its width varies by target.
                        if *normalized_opcode == replay_probe::timeline::ORDER_OPCODE {
                            if let Some(order) = order_from_payload(payload) {
                                *raw_totals.entry(order.clone()).or_insert(0usize) += 1;
                                timeline.push((timed.time_ms, order));
                            }
                        }
                    }
                    continue;
                }
            };
            if label.chars().any(|ch| !ch.is_ascii_graphic()) {
                continue;
            }
            grand_total += 1;
            *totals.entry(label).or_insert(0) += 1;
        }
        selection.merge(&tracker.summary());
    }

    let mut ranked: Vec<(String, usize)> = totals.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    println!("total_actions={total_actions}");
    let mut shapes: Vec<(String, usize)> = shape.into_iter().collect();
    shapes.sort_by(|a, b| b.1.cmp(&a.1));
    for (name, count) in shapes.iter().take(8) {
        println!("  {count:>6}  {name}");
    }
    let mut codes: Vec<(u8, usize)> = opcodes.into_iter().collect();
    codes.sort_by(|a, b| b.1.cmp(&a.1));
    println!("dropped opcodes: {codes:?}");
    let mut raws: Vec<(String, usize)> = raw_totals.into_iter().collect();
    raws.sort_by(|a, b| b.1.cmp(&a.1));
    let raw_total: usize = raws.iter().map(|(_, count)| *count).sum();
    println!("dropped_opcode_orders={raw_total} distinct={}", raws.len());
    for (id, count) in raws.iter().take(40) {
        let share = if raw_total == 0 {
            0.0
        } else {
            *count as f64 / raw_total as f64
        };
        println!("  {count:>7}  {share:.4}  {id}");
    }
    timeline.sort_by_key(|(time, _)| *time);
    println!("timeline_orders={}", timeline.len());
    let step = (timeline.len() / 12).max(1);
    for (index, (time, order)) in timeline.iter().enumerate().step_by(step).take(12) {
        println!("  t={:>6}ms  #{:<4} {order}", time, index);
    }
    // Early game (first ten minutes) vs late: the human opens with a single cheap gamble and
    // then piles gambles in once gold has banked, so one blended share list teaches the policy to
    // gamble unconditionally, which broke the lane every time it was tried.
    let split_ms = 600_000u32;
    let early: Vec<&(u32, String)> = timeline
        .iter()
        .filter(|(t, _): &&(u32, String)| *t < split_ms)
        .collect();
    let late: Vec<&(u32, String)> = timeline
        .iter()
        .filter(|(t, _): &&(u32, String)| *t >= split_ms)
        .collect();
    for (label, window) in [("early", early), ("late", late)] {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut total = 0usize;
        for (_, order) in window {
            *counts.entry(order.clone()).or_insert(0usize) += 1;
            total += 1;
        }
        let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1));
        println!("{label}_orders={total}");
        for (id, count) in ranked.iter().take(6) {
            let share = if total == 0 {
                0.0
            } else {
                *count as f64 / total as f64
            };
            println!("  {count:>5}  {share:.4}  {id}");
        }
    }
    println!(
        "replays_parsed={parsed} named_orders={grand_total} distinct={}",
        ranked.len()
    );
    for (id, count) in &ranked {
        let share = *count as f64 / grand_total.max(1) as f64;
        println!("  {count:6}  {share:.4}  {id}");
    }

    // The numeric order ids the fourcc filter above drops. The timeline keeps them
    // (`RawTimeline::numeric_orders`); this is the same set, tallied by label.
    let numeric_total: usize = numeric_totals.values().sum();
    println!(
        "numeric_orders={numeric_total} distinct={}",
        numeric_totals.len()
    );
    println!("numeric_orders_by_opcode: {numeric_by_opcode:?}");
    let mut numeric_ranked: Vec<(String, usize)> = numeric_totals.into_iter().collect();
    numeric_ranked.sort_by(|a, b| b.1.cmp(&a.1));
    for (label, count) in &numeric_ranked {
        let share = *count as f64 / numeric_total.max(1) as f64;
        println!("  {count:7}  {share:.4}  {label}");
    }

    let ability_total: usize = ability_totals.values().sum();
    println!(
        "command_card_presses: abilities={ability_total} distinct={} zero_ability_id={zero_ability_presses}",
        ability_totals.len()
    );
    let mut abilities: Vec<(String, usize)> = ability_totals.into_iter().collect();
    abilities.sort_by(|a, b| b.1.cmp(&a.1));
    for (ability, count) in abilities.iter().take(40) {
        let share = *count as f64 / ability_total.max(1) as f64;
        println!("  {count:7}  {share:.4}  {ability}");
    }

    // The selection stream and what it attributes (`selection` module, notes §12).
    let report = AttributionReport {
        records: order_records,
        attributed: order_attributed,
        numeric_records,
        numeric_attributed,
        presses: ability_total,
        press_with_selection,
        press_source_inside,
    };
    for line in report_lines(&selection, &report) {
        println!("{line}");
    }
    let sizes: Vec<String> = order_selection_sizes
        .iter()
        .map(|(size, count)| format!("{size}:{count}"))
        .collect();
    println!("order_selection_sizes: {}", sizes.join(" "));
    let _ = (order_sole_unit, numeric_sole_unit);

    let sync_gameplay_total: usize = blz_sync_decoded.values().sum();
    let mut sync_prefixes: Vec<(String, usize)> = blz_sync_prefixes.into_iter().collect();
    sync_prefixes.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    println!(
        "blz_sync: total={blz_sync_total} distinct_prefixes={} gameplay_decoded={sync_gameplay_total} (distinct={})",
        sync_prefixes.len(),
        blz_sync_decoded.len()
    );
    for (prefix, count) in &sync_prefixes {
        println!("  {count:7}  {prefix}");
    }
    if !blz_sync_decoded.is_empty() {
        let mut sync_keys: Vec<(String, usize)> = blz_sync_decoded.into_iter().collect();
        sync_keys.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let rows: Vec<String> = sync_keys
            .iter()
            .map(|(key, count)| format!("{key}:{count}"))
            .collect();
        println!("blz_sync_gameplay: {}", rows.join(" "));
    }

    let chat_fusion_events: usize = chat_fusion_totals.values().sum();
    let tier_summary: Vec<String> = ["ET", "IM", "TR", "IF", "YY"]
        .into_iter()
        .map(|tier| {
            let distinct = chat_fusion_totals
                .keys()
                .filter(|id| id.starts_with(tier))
                .count();
            let events: usize = chat_fusion_totals
                .iter()
                .filter(|(id, _)| id.starts_with(tier))
                .map(|(_, count)| *count)
                .sum();
            format!("{tier}:{distinct}ids/{events}ev")
        })
        .collect();
    println!(
        "chat_triggers: map_trigger_chat_0x60={trigger_chat_total} player_chat_0x20={player_chat_total} \
         ocf_fusions={chat_fusion_events} distinct={} ({})",
        chat_fusion_totals.len(),
        tier_summary.join(" ")
    );
    let mut chat_ranked: Vec<(String, usize)> = chat_fusion_totals.into_iter().collect();
    chat_ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (recipe, count) in &chat_ranked {
        println!("  {count:7}  {recipe}");
    }
}

/// Count one order record against the selection the issuing player held, into the three-arm totals
/// and, when the slot is a numeric id, into the numeric-only ones. Returns whether it was numeric.
#[allow(clippy::too_many_arguments)]
fn tally_order_selection(
    selected: &[[u32; 2]],
    order_id: &[u8; 4],
    records: &mut usize,
    attributed: &mut usize,
    sole_unit: &mut usize,
    sizes: &mut BTreeMap<usize, usize>,
    numeric_records: &mut usize,
    numeric_attributed: &mut usize,
    numeric_sole_unit: &mut usize,
) -> bool {
    let numeric = numeric_order_id(order_id).is_some();
    *records += 1;
    if numeric {
        *numeric_records += 1;
    }
    if selected.is_empty() {
        return numeric;
    }
    *attributed += 1;
    if selected.len() == 1 {
        *sole_unit += 1;
    }
    *sizes.entry(selected.len()).or_insert(0) += 1;
    if numeric {
        *numeric_attributed += 1;
        if selected.len() == 1 {
            *numeric_sole_unit += 1;
        }
    }
    numeric
}

/// A fourcc-printed order id, kept only when it is a rawcode; a numeric slot is tallied as its
/// label instead. `0x7B` is included because a press can carry an order id of either kind.
fn numeric_slot_tally(
    opcode: u8,
    order_id: &[u8; 4],
    numeric: &mut BTreeMap<String, usize>,
    by_opcode: &mut BTreeMap<u8, usize>,
) -> String {
    if let Some(id) = numeric_order_id(order_id) {
        *numeric.entry(numeric_order_label(id)).or_insert(0usize) += 1;
        *by_opcode.entry(opcode).or_insert(0usize) += 1;
    }
    fourcc_label(order_id)
}
