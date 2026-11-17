//! The selection stream, read off the committed corpus.
//!
//! The unit tests in `src/selection.rs` pin the record layout against byte fixtures and the
//! tracker's rules against hand-built actions. This one is the end-to-end check: it parses the 15
//! replays in `replays/nightmare_isekai_clears/` through [`replay_probe::timeline::parse_file`] and
//! asserts the invariants the notes' §12 measurements rest on. It is skipped, not failed, when the
//! corpus is not checked out (a shallow or partial checkout of this repository).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use replay_probe::selection::SelectionMode;
use replay_probe::timeline::{self, RawTimeline};

fn corpus() -> Option<Vec<PathBuf>> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../replays/nightmare_isekai_clears");
    let files = timeline::replay_files(&root).ok()?;
    (!files.is_empty()).then_some(files)
}

/// The corpus, parsed once for however many tests run in this binary: 15 files and ~21 MB of
/// replay is 10 s of debug parsing, and every test here reads the same timelines.
fn timelines() -> Option<&'static [RawTimeline]> {
    static PARSED: OnceLock<Option<Vec<RawTimeline>>> = OnceLock::new();
    PARSED
        .get_or_init(|| {
            let files = corpus()?;
            let mut parsed = Vec::with_capacity(files.len());
            for file in files {
                parsed.push(timeline::parse_file(&file).expect("a committed replay parses"));
            }
            Some(parsed)
        })
        .as_deref()
}

#[test]
fn every_order_carries_the_units_that_issued_it() {
    let Some(timelines) = timelines() else {
        eprintln!("skipped: the replay corpus is not checked out");
        return;
    };
    let mut orders = 0;
    let mut attributed = 0;
    let mut sole_unit = 0;
    let mut every_event = 0;
    for raw in timelines {
        let (file_orders, file_attributed, file_sole_unit) = raw.numeric_order_attribution();
        orders += file_orders;
        attributed += file_attributed;
        sole_unit += file_sole_unit;
        every_event += raw.order_attribution().0;
    }
    // §12: the three action arms carry 44,379 order records, of which 40,019 are numeric (the
    // other 4,360 are shop/research fourccs). Every one of them is attributed to the units that
    // issued it, and 25,763 of the numeric ones had a single unit under command.
    assert_eq!(orders, 40_019);
    assert_eq!(
        attributed, orders,
        "an order with no unit under command cannot happen here"
    );
    assert_eq!(sole_unit, 25_763);
    // `events` holds every order event: the 40,019 numeric records, the 4,360 rawcode orders the
    // three arms carry, and the 8,964 rawcode shop/research orders a `0x7B` press repeats.
    assert_eq!(every_event, 53_343);
    assert!(
        sole_unit * 2 > orders,
        "most numeric orders are single-unit"
    );
}

#[test]
fn a_press_source_unit_is_always_inside_the_tracked_selection() {
    let Some(timelines) = timelines() else {
        eprintln!("skipped: the replay corpus is not checked out");
        return;
    };
    let mut presses = 0;
    let mut with_selection = 0;
    let mut source_inside = 0;
    for raw in timelines {
        let (file_presses, file_with_selection, file_inside) = raw.press_attribution();
        presses += file_presses;
        with_selection += file_with_selection;
        source_inside += file_inside;
    }
    // §12: 18,763 presses with a non-zero ability id. `source_unit_tag` is the game's own field, so
    // this is the tracker's ground truth: a miss here is a reconstruction error, not a wording
    // choice. The additive reading of `0x16` mode 1 is what makes it exact (a replace reading
    // misses 174 of them).
    assert_eq!(presses, 18_763);
    assert_eq!(with_selection, presses);
    assert_eq!(
        source_inside, presses,
        "the pressed unit is always one of the selected units"
    );
}

#[test]
fn the_selection_stream_is_what_the_corpus_recorded() {
    let Some(timelines) = timelines() else {
        eprintln!("skipped: the replay corpus is not checked out");
        return;
    };
    let mut summary = replay_probe::selection::SelectionSummary::default();
    for raw in timelines {
        summary.merge(&raw.selection);
    }
    assert_eq!(summary.mode_add, 16_546);
    assert_eq!(summary.mode_deselect, 20_032);
    assert_eq!(summary.mode_unknown, 0, "every corpus mode byte is 1 or 2");
    assert_eq!(summary.subgroup_switches, 30_767);
    assert_eq!(summary.single_selects, 125_879);
    // Six group numbers, and 0 is the one a player actually uses.
    let usage = summary.group_usage();
    assert_eq!(
        usage
            .iter()
            .map(|(group, _, _)| *group)
            .collect::<Vec<u8>>(),
        vec![0, 1, 2, 3, 4, 5]
    );
    assert_eq!(usage[0], (0, 488, 8_304));
    assert!(summary.max_selection >= 12 && summary.max_selection <= 64);
}

#[test]
fn every_replay_records_a_selection() {
    let Some(timelines) = timelines() else {
        eprintln!("skipped: the replay corpus is not checked out");
        return;
    };
    assert_eq!(timelines.len(), 15);
    for raw in timelines {
        assert_eq!(raw.selection.mode_unknown, 0, "{}", raw.source);
        assert!(raw.selection.mode_add > 0, "{}", raw.source);
        assert!(raw.selection.mode_deselect > 0, "{}", raw.source);
        // A file's order log is attributed from its first record on: no player orders before the
        // selection he is ordering from exists.
        let (numeric, numeric_attributed, _) = raw.numeric_order_attribution();
        assert!(numeric > 0, "{}", raw.source);
        assert_eq!(numeric, numeric_attributed, "{}", raw.source);
        let (orders, attributed, _) = raw.order_attribution();
        assert_eq!(orders, attributed, "{}", raw.source);
        // The mode byte the tracker kept matches the byte the record carried.
        assert_eq!(SelectionMode::Add.as_byte(), 0x01);
        assert_eq!(SelectionMode::Deselect.as_byte(), 0x02);
    }
}

#[test]
fn a_shipped_reports_the_same_shape_at_every_quantity() {
    // A cheap guard on the histogram helper: the buckets have to add up to the event count.
    let Some(timelines) = timelines() else {
        eprintln!("skipped: the replay corpus is not checked out");
        return;
    };
    let raw = timelines.last().expect("15 files");
    let histogram: usize = raw
        .selection_size_histogram()
        .iter()
        .map(|(_, count)| count)
        .sum();
    assert_eq!(histogram, raw.events.len());
    // The single-unit bucket is the largest, which is what makes a per-unit action token plausible.
    let largest = raw
        .selection_size_histogram()
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .expect("a histogram");
    assert_eq!(largest.0, 1, "{}", raw.source);
}
