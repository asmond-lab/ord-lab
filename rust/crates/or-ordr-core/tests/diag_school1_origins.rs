//! Which of the 72 school-1 abilities are `AHad` rows, and what armour/radius each level
//! carries. `data_aura` only accepts `original == "AHad"`, so this separates "registered as an
//! armour-reduction slot" from "actually a `AHad` aura the simulator can apply".

use or_ordr_core::episode::MapData;
use std::path::Path;

const SCHOOL1: [&str; 12] = [
    "A0QJ", "A0JP", "A0CF", "A10I", "A0WN", "A0OI", "A0SB", "A0BS", "A0KU", "A0O0", "A0AP",
    "A09J",
];

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_school1_origins() {
    let unpack = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    );
    let map = MapData::load(Path::new(unpack)).expect("unpack");

    println!("units carrying an AHad aura row: {}", map.auras.len());
    for ability in SCHOOL1 {
        let carriers: Vec<&String> = map
            .auras
            .iter()
            .filter(|(_, rows)| rows.iter().any(|aura| aura.ability == ability))
            .map(|(unit, _)| unit)
            .collect();
        match carriers.is_empty() {
            true => println!("{ability}: carried by no unit"),
            false => println!("{ability}: carried by {carriers:?}"),
        }
    }

    let mut with_armor = 0usize;
    let mut max_magnitude: f64 = 0.0;
    let mut strongest = String::new();
    for (unit, rows) in &map.auras {
        for aura in rows {
            let magnitude = aura
                .armor_levels
                .iter()
                .copied()
                .fold(aura.armor.abs(), |acc, value| acc.max(value.abs()));
            if magnitude > 0.0 {
                with_armor += 1;
            }
            if magnitude > max_magnitude {
                max_magnitude = magnitude;
                strongest = format!("{} on {unit}", aura.ability);
            }
        }
    }
    println!("\nAHad rows with a nonzero armour delta: {with_armor}");
    println!("strongest reduction: {strongest} at {max_magnitude}");
}
