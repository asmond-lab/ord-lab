//! The shop's purchaseable set (`Cao` `:9478-:9513`, 15 rawcodes) cross-referenced with the
//! `AHad` armour-reduction rows each of those units carries. `Qj[]` shows many more units than
//! `Cao` prices, and `HQo` `:9518` gates the rest behind a hardcoded player-name hash, so `Cao`
//! is the only set a real player can buy.

use or_ordr_core::episode::MapData;
use std::path::Path;

const CAO: [&str; 16] = [
    "h048", "h042", "h02T", "h087", "h055", "h05C", "h058", "H098", "H08V", "H05N", "H09A",
    "H096", "H099", "H0BD", "H08U", "h04A",
];

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_cao_auras() {
    let unpack = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    );
    let map = MapData::load(Path::new(unpack)).expect("unpack");

    println!("purchaseable units ({} in Cao):", CAO.len());
    for raw in CAO {
        let abilities = map.unit_abilities(raw);
        let mut rows = Vec::new();
        for aura in map.auras.get(raw).into_iter().flatten() {
            let magnitude = aura
                .armor_levels
                .iter()
                .copied()
                .fold(aura.armor.abs(), |acc, value| acc.max(value.abs()));
            if magnitude > 0.0 {
                rows.push(format!("{} -{magnitude}", aura.ability));
            }
        }
        println!("  {raw}: auras={rows:?} uabi={abilities:?}");
    }
}