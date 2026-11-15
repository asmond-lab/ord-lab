//! Measure how long the army actually spends firing at the round-50 boss.
//!
//! The measured boss residue is a hard ceiling: three policies with armies of 30.6, 31.1 and 33.3
//! units all removed 17.4-18.0M of the 20.8M bar (3.2% spread) while the army grew 8.8%. A wall
//! that flat cannot come from unit choice or army size, so the question is how much of the 60 s
//! round is spent in range. `RoundCombat` only fires when `d <= unit.rng`; everything before that is
//! walking. This probe counts the firing ticks and the damage each one carries.
use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeState, MapData, RoundCombat};
use std::path::Path;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_boss_uptime() {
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

    // Play the recorded army of the best measured seed so the firing budget matches a real run.
    let army = "h014 h00Q h00Q h02D h0C8 h02J h00Y h011 h01R h00R h01Z h00S h00V h00S h01A h0CK h028 h00F h00Z h00D h00R h01N h00F h00J h00F h04H h005 h00D h009 h014";
    for raw in army.split_whitespace() {
        let unit = state.make_unit(raw);
        state.army.add(unit).expect("army slot");
    }
    state.round = 50;

    let mut opening = RoundCombat::new(&mut state);
    opening.advance_to(&mut state, f64::MAX);
    opening.finish(&mut state);
    let bar_before = state.boss_max_hp;
    println!("boss bar = {bar_before:.0}");
    println!("army = {} units", state.army.units.len());

    // Second pass: same state, but watch the bar after each simulated second by re-running the
    // round with a growing deadline. `advance_to` is monotone in `t`, so the bar at deadline `d` is
    // the bar after `d` seconds of combat.
    for seconds in [5.0, 10.0, 15.0, 20.0, 30.0, 40.0, 50.0, 60.0] {
        let mut probe = EpisodeState::new(EpisodeConfig::golden(600));
        probe.config.difficulty = Difficulty::Normal;
        probe.reset(600);
        for raw in army.split_whitespace() {
            let unit = probe.make_unit(raw);
            probe.army.add(unit).expect("army slot");
        }
        probe.round = 50;
        let mut combat = RoundCombat::new(&mut probe);
        combat.advance_to(&mut probe, seconds);
        let left = probe
            .line
            .iter()
            .find(|row| row.boss_raw.is_some())
            .map(|row| row.hp)
            .unwrap_or(0.0);
        println!(
            "  t={seconds:>5.1}s  left={left:>12.0}  removed={:>12.0} ({:>5.1}%)",
            bar_before - left,
            (bar_before - left) / bar_before * 100.0
        );
    }
}
