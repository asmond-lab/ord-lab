use std::collections::BTreeMap;
use std::env;

use w3grs::action::Action;

fn fourcc_label(fourcc: &[u8; 4]) -> String {
    fourcc.iter().rev().map(|b| *b as char).collect()
}

fn main() {
    let paths: Vec<String> = env::args().skip(1).collect();
    if paths.is_empty() {
        eprintln!("usage: replay-probe <replay.w3g> [more.w3g ...]");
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
        for timed in output.iter_timed_actions() {
            total_actions += 1;
            let label = match timed.action {
                Action::UnitBuildingAbilityNoParams { order_id, .. } => fourcc_label(order_id),
                Action::UnitBuildingAbilityTargetPosition { order_id, .. } => {
                    fourcc_label(order_id)
                }
                Action::UnitBuildingAbilityTargetPositionObject { order_id, .. } => {
                    fourcc_label(order_id)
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
                        if *normalized_opcode == 122 {
                            let mut best: Option<String> = None;
                            for window in payload.windows(4) {
                                if window.iter().all(|b| b.is_ascii_alphanumeric()) {
                                    let raw =
                                        fourcc_label(&[window[0], window[1], window[2], window[3]]);
                                    let plausible = (raw.starts_with('h') || raw.starts_with('H'))
                                        && raw[1..].chars().all(|ch| ch.is_ascii_alphanumeric())
                                        || (raw.starts_with('R')
                                            && raw[1..].chars().all(|ch| ch.is_ascii_digit()));
                                    if plausible {
                                        *raw_totals.entry(raw.clone()).or_insert(0usize) += 1;
                                        best = Some(raw);
                                    }
                                }
                            }
                            if let Some(order) = best {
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
}
