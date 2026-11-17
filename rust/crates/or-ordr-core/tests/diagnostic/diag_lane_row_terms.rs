//! What a lane row's own numbers are, against the three aura shapes a script dummy carries:
//! `AOae`'s attack-speed `Oae2`, `AUau`'s life-regeneration `Uau2` (a fraction of the body's own
//! rate) and `AHab`'s flat `Hab1` mana.
//!
//! Printed so the `trait` residual "a lane row's own attack cadence and pool are numbers this port
//! does not keep" can be read as a measurement rather than a claim:
//!
//! * the row's own life-regeneration rate for every raw the env spawns (65 rounds x 6 difficulties),
//!   since a fractional aura on a zero rate is zero;
//! * whether a row's own swing can damage anything - every player-side pool member's `Avul` tag;
//! * whether the row presents a mana pool at all.

use or_ordr_core::episode::{Difficulty, MapData};
use std::collections::BTreeSet;
use std::path::PathBuf;

const POOLS: [&str; 14] = [
    "DQ", "nU", "kU", "EU", "CU", "SU", "UU", "JU", "hQ", "cW", "oS", "KE", "HE", "VE",
];

fn unpack() -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../waves/ordr-2331-rules/unpack"
    ))
}

fn abilities(map: &MapData, raw: &str) -> Vec<String> {
    map.text(raw, "uabi")
        .split(',')
        .map(|raw| raw.trim().to_owned())
        .filter(|raw| !raw.is_empty() && raw != "_")
        .collect()
}

#[ignore = "manual diagnostic; run with --ignored --nocapture"]
#[test]
fn diag_lane_row_terms() {
    let map = MapData::load(&unpack()).expect("unpack");
    let mut rows: BTreeSet<String> = BTreeSet::new();
    for round in 1..=65u32 {
        for difficulty in Difficulty::ALL {
            for (raw, _, _, _) in map.round_spawn_units(round, difficulty).unwrap_or_default() {
                rows.insert(raw);
            }
        }
    }
    println!("distinct raws the env spawns on the lane: {}", rows.len());
    let mut nonzero = 0;
    for raw in &rows {
        let life = map.spell_life(raw);
        let regen = life.map(|(_, regen)| regen).unwrap_or(f64::NAN);
        if !(regen == 0.0) {
            nonzero += 1;
            println!("  {raw}: life={life:?} <- NONZERO regen");
        }
        let mana = map.spell_mana(raw);
        if mana.map(|(_, max, _)| max != 0.0).unwrap_or(false) {
            println!("  {raw}: mana={mana:?}");
        }
    }
    println!("lane rows with a nonzero own regeneration rate: {nonzero}");

    let mut pool_members: BTreeSet<String> = BTreeSet::new();
    for name in POOLS {
        pool_members.extend(map.pool(name));
    }
    let invulnerable = pool_members
        .iter()
        .filter(|raw| abilities(&map, raw).iter().any(|a| a == "Avul"))
        .count();
    println!(
        "player-side pool members: {} (distinct), carrying Avul: {invulnerable}",
        pool_members.len()
    );
    let mut not_ten = 0;
    for raw in &pool_members {
        let hp = map.real_or(raw, "uhpm", f64::NAN);
        if hp != 10.0 {
            not_ten += 1;
            if not_ten <= 10 {
                println!("  {raw}: uhpm={hp} (not 10)");
            }
        }
    }
    println!("pool members whose own uhpm is not 10: {not_ten} of {}", pool_members.len());
    for raw in ["h0J8", "h08M", "h067", "h0AF"] {
        println!("carrier {raw}: uabi={:?} uhpm={}", abilities(&map, raw), map.real_or(raw, "uhpm", f64::NAN));
    }
}
