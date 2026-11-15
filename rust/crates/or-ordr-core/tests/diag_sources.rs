//! Compare the round-50 boss damage from a bare `reset()` army against the same army carrying the
//! research, item and trait state a real 50-round run accumulates.
//!
//! A bare army of 35 units removed only 4.58M of the 20.8M bar in 60 s, while the best measured
//! policy run removed 20.36M with 30 units. A 4.4x gap from *fewer* units means the damage is
//! carried by run-long accumulation, not by army composition, so this probe isolates each term.
use or_ordr_core::episode::{
    prospective_levels, Difficulty, EpisodeConfig, EpisodeState, MapData, RoundCombat,
};
use std::path::Path;

fn army() -> Vec<&'static str> {
    "h00F h00F h00F h014 h014 h00Q h00Q h00R h00R h00S h00S h00D h00D h02D h0C8 h02J h00Y h011 h01R h01Z h00V h01A h0CK h028 h00Z h01N h00J h04H h005 h009"
        .split_whitespace()
        .collect()
}

fn removed(map: &MapData, levels: bool, items: bool) -> f64 {
    let mut state = EpisodeState::new(EpisodeConfig::golden(600));
    state.config.difficulty = Difficulty::Normal;
    state.reset(600);
    if levels {
        state.levels = prospective_levels(map, &state.levels, true);
    }
    if items {
        state.item_dmg = 1.0;
        state.item_as = 1.0;
    }
    for raw in army() {
        let unit = state.make_unit(raw);
        state.army.add(unit).expect("army slot");
    }
    state.round = 50;
    let mut combat = RoundCombat::new(&mut state);
    combat.advance_to(&mut state, 60.0);
    let (left, boss_rows) = state.line.iter().fold((0.0, 0), |(hp, n), row| {
        if row.boss_raw.is_some() {
            (hp + row.hp, n + 1)
        } else {
            (hp, n)
        }
    });
    println!(
        "    [debug] max={:.0} left={:.0} boss_rows={boss_rows} line={}",
        state.boss_max_hp,
        left,
        state.line.len()
    );
    state.boss_max_hp - left
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_boss_damage_sources() {
    let unpack = std::env::var("ORDR_UNPACK").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
        )
        .to_owned()
    });
    let map = MapData::load(Path::new(&unpack)).expect("unpack");
    for (label, levels, items) in [
        ("bare", false, false),
        ("research only", true, false),
        ("items only", false, true),
        ("research + items", true, true),
    ] {
        let d = removed(&map, levels, items);
        println!(
            "  {label:<16} removed={d:>12.0} ({:>5.1}%)",
            d / 20_800_000.0 * 100.0
        );
    }
}
