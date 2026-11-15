//! Which units carry the strongest `AHad` armour-reduction auras, and whether any of those units
//! live in a pool the acquisition paths can actually reach. This is the join the `-60` lever needs:
//! `A0JP`/`A0CF` are leaderboard slots, not auras, so the aura has to come from a carrier unit.

use or_ordr_core::episode::MapData;
use std::collections::BTreeMap;
use std::path::Path;

const POOLS: [&str; 14] = [
    "DQ", "nU", "kU", "EU", "CU", "SU", "UU", "JU", "hQ", "cW", "oS", "KE", "HE", "VE",
];

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_aura_carrier_pools() {
    let unpack = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    );
    let map = MapData::load(Path::new(unpack)).expect("unpack");

    let mut pool_of: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for name in POOLS {
        for member in map.pool(name) {
            pool_of.entry(member).or_default().push(name);
        }
    }

    let mut carriers: Vec<(f64, String, String, Vec<&str>)> = Vec::new();
    let auras: Vec<(String, f64)> = map
        .auras
        .iter()
        .map(|(ability, rows)| {
            let magnitude = rows.iter().fold(0.0f64, |acc, aura| {
                acc.max(
                    aura.armor_levels
                        .iter()
                        .copied()
                        .fold(aura.armor.abs(), |inner, value| inner.max(value.abs())),
                )
            });
            (ability.clone(), magnitude)
        })
        .filter(|(_, magnitude)| *magnitude >= 40.0)
        .collect();

    let all_units: Vec<String> = map.units.keys().cloned().collect();
    println!("unit entries in w3u: {}", all_units.len());
    for (ability, magnitude) in &auras {
        for unit in &all_units {
            if map.unit_abilities(unit).iter().any(|held| held == ability) {
                let pools = pool_of.get(unit).cloned().unwrap_or_default();
                carriers.push((*magnitude, ability.clone(), unit.clone(), pools));
            }
        }
    }
    carriers.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    println!("units carrying an AHad aura of magnitude >= 40:");
    for (magnitude, ability, unit, pools) in &carriers {
        println!("  -{magnitude:<4} {ability} on {unit} pools={pools:?}");
    }
    println!("\ntotal carriers listed: {}", carriers.len());
    let reachable: Vec<_> = carriers.iter().filter(|c| !c.3.is_empty()).collect();
    println!("carriers reachable through a pool: {}", reachable.len());
    for (magnitude, ability, unit, pools) in reachable {
        println!("  -{magnitude:<4} {ability} on {unit} pools={pools:?}");
    }
}
