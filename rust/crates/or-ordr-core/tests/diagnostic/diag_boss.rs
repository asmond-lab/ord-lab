use or_ordr_core::episode::{
    armor_multiplier, prospective_levels, unit_dps, Difficulty, EpisodeConfig, EpisodeState, MapData,
};
use std::collections::BTreeMap;
use std::path::Path;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_max_army_dps() {
    let unpack = std::env::var("ORDR_UNPACK").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
        )
        .to_owned()
    });
    let map = MapData::load(Path::new(&unpack)).expect("unpack");
    let mut state = EpisodeState::new(EpisodeConfig::golden(500));
    state.config.difficulty = Difficulty::Normal;
    state.reset(500);
    let full = prospective_levels(&map, &state.levels, true);

    let mut best: Vec<(f64, String)> = Vec::new();
    for raw in map.units.keys() {
        if !raw.starts_with('h') {
            continue;
        }
        let dps = unit_dps(&map, raw, &full);
        best.push((dps, raw.clone()));
    }
    best.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    println!("top unit dps at full research:");
    for (dps, raw) in best.iter().take(8) {
        println!("  {raw} dps={dps:.0}");
    }
    // The two armies that bracketed the measured residue: `s5` reached 2.1% with `h00Fx3` and a
    // broad 23-raw spread, while `s0` left 12.1% with `h014x3 h011x2` duplicates. Compare the raws
    // the winning army carried against the losing one at the *current* research level, not the
    // hypothetical full one, because the policy never researches everything.
    println!("named raws at current research:");
    for raw in [
        "h00F", "h014", "h00Q", "h00R", "h00S", "h00D", "h011", "h01K", "h01G", "h00Y",
        "h01F", "h00T", "h00H", "h010", "h069", "h060",
    ] {
        println!(
            "  {raw} current={:.0} full={:.0}",
            unit_dps(&map, raw, &state.levels),
            unit_dps(&map, raw, &full)
        );
    }

    state.round = 50;
    let mut combat = or_ordr_core::episode::RoundCombat::new(&mut state);
    combat.advance_to(&mut state, f64::MAX);
    combat.finish(&mut state);
    let bar = state.boss_max_hp;
    let mult = armor_multiplier(350.1);
    let need = bar / mult;
    let top = best.first().map(|(d, _)| *d).unwrap_or(0.0);
    println!("boss bar={bar:.0} mult={mult:.4} need_raw_damage={need:.0}");
    println!(
        "one top unit needs {:.1} units to kill in 60s",
        need / (top * 60.0).max(1.0)
    );
    println!(
        "40 top units deal {:.0} in 60s ({:.1}% of need)",
        top * 40.0 * 60.0,
        top * 40.0 * 60.0 / need * 100.0
    );
    let _: BTreeMap<String, i64> = BTreeMap::new();
}
