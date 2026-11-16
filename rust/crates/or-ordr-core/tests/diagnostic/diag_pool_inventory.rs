//! Every `UnitPoolAddUnitType` pool in the recovered script, read through `MapData::pool`,
//! with the `PlaceRandomUnit` site that consumes it. This is the inventory the acquisition
//! work needs: which pools the simulator can already read, and which give a recipe material.

use or_ordr_core::episode::MapData;
use std::collections::BTreeSet;
use std::path::Path;

const POOLS: [&str; 14] = [
    "DQ", "nU", "kU", "EU", "CU", "SU", "UU", "JU", "hQ", "cW", "oS", "KE", "HE", "VE",
];

/// The four `A12C` unit materials (`:49177-:49193`).
const A12C_MATERIALS: [&str; 4] = ["h06W", "h0AH", "h030", "h06G"];

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_pool_inventory() {
    let unpack = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    );
    let map = MapData::load(Path::new(unpack)).expect("unpack");

    let mut carrying: BTreeSet<&str> = BTreeSet::new();
    println!("pool  size  materials carried");
    for name in POOLS {
        let members = map.pool(name);
        let carried: Vec<&str> = A12C_MATERIALS
            .iter()
            .copied()
            .filter(|material| members.iter().any(|m| m == material))
            .collect();
        for material in &carried {
            carrying.insert(material);
        }
        println!("{name:<5} {:>4}  {carried:?}", members.len());
    }

    println!("\nmaterials reachable through a pool: {carrying:?}");
    let missing: Vec<&str> = A12C_MATERIALS
        .iter()
        .copied()
        .filter(|m| !carrying.contains(m))
        .collect();
    println!("materials with no pool: {missing:?}");

    for material in A12C_MATERIALS {
        let pools: Vec<&str> = POOLS
            .iter()
            .copied()
            .filter(|name| map.pool(name).iter().any(|m| m == material))
            .collect();
        println!("{material}: pools={pools:?}");
    }
}
