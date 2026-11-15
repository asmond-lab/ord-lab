//! Compare the gold-efficiency of every route that turns gold into army damage.
//!
//! The normal gate loses 96 of 100 runs to `boss_timeout`, and the residue histogram piles 83 runs
//! into a 12-18% band regardless of army size (43-unit armies also leave 17%), so the shortfall is
//! not army size. What a run can still buy is fixed: `buy_supply` is stock 2, `buy_h0ax` stock 2,
//! `open_evolution` 1. This probe prices the remaining repeatable routes so the next change targets
//! the one with real gold-per-damage rather than the one with the largest weight.
use or_ordr_core::episode::{unit_dps, Difficulty, EpisodeConfig, EpisodeState, MapData};
use std::path::Path;

fn dps_of(state: &EpisodeState, map: &MapData, raw: &str) -> f64 {
    unit_dps(map, raw, &state.levels)
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_gold_efficiency() {
    let unpack = std::env::var("ORDR_UNPACK").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
        )
        .to_owned()
    });
    let map = MapData::load(Path::new(&unpack)).expect("unpack");
    let mut state = EpisodeState::new(EpisodeConfig::golden(600));
    state.config.difficulty = Difficulty::Normal;
    state.reset(600);

    let mut report = |label: &str, cost: f64, raws: &[String]| {
        if raws.is_empty() {
            println!("  {label:<22} pool EMPTY");
            return;
        }
        let total: f64 = raws.iter().map(|r| dps_of(&state, &map, r)).sum();
        let mean = total / raws.len() as f64;
        let best = raws
            .iter()
            .map(|r| (dps_of(&state, &map, r), r.as_str()))
            .fold((0.0, ""), |a, b| if b.0 > a.0 { b } else { a });
        println!(
            "  {label:<22} cost={cost:>6.0} n={:<3} meanDPS={mean:>6.1} perGold={:>6.3} best={} ({:.0})",
            raws.len(),
            mean / cost,
            best.1,
            best.0
        );
    };

    let n_u = map.pool("nU");
    let k_u = map.pool("kU");
    report("buy_rare nU (99%)", 5000.0, &n_u);
    report("buy_rare kU (1%)", 5000.0, &k_u);

    let h0ax: Vec<String> = (0..40).map(|_| "h00H".to_owned()).collect();
    let _ = h0ax;
    let supply_pool = map.pool("nU");
    report("buy_supply pool", 70.0, &supply_pool);

    for raw in ["h00H", "h010"] {
        let d = dps_of(&state, &map, raw);
        println!(
            "  gamble_h069 {}: dps={:.0} expected_per_500={:.1} ({:.3}/gold)",
            raw,
            d,
            d,
            d / 500.0
        );
    }
}
