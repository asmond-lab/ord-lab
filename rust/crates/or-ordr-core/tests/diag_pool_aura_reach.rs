//! For each of the 14 pools `MapData::pool` reads, which members carry an `AHad` armour-reduction
//! aura and how strong it is. `episode.rs:4826` already applies `map.auras` for every army unit, so
//! any member listed here reduces lane armour the moment the simulator adds it to the army.

use or_ordr_core::episode::MapData;
use std::path::Path;

const POOLS: [&str; 14] = [
    "DQ", "nU", "kU", "EU", "CU", "SU", "UU", "JU", "hQ", "cW", "oS", "KE", "HE", "VE",
];

fn reduction(map: &MapData, raw: &str) -> f64 {
    map.auras
        .get(raw)
        .into_iter()
        .flatten()
        .fold(0.0f64, |acc, aura| {
            let magnitude = aura
                .armor_levels
                .iter()
                .copied()
                .fold(aura.armor.abs(), |inner, value| inner.max(value.abs()));
            acc.max(magnitude)
        })
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_pool_aura_reach() {
    let unpack = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    );
    let map = MapData::load(Path::new(unpack)).expect("unpack");

    for name in POOLS {
        let members = map.pool(name);
        let mut ranked: Vec<(f64, String)> = members
            .iter()
            .map(|raw| (reduction(&map, raw), raw.clone()))
            .filter(|(magnitude, _)| *magnitude >= 10.0)
            .collect();
        ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        println!("pool {name} ({} members):", members.len());
        match ranked.is_empty() {
            true => println!("   no armour-reduction carrier"),
            false => {
                for (magnitude, raw) in ranked.iter().take(4) {
                    println!("   -{magnitude} on {raw}");
                }
            }
        }
    }

    let all: Vec<(f64, String)> = POOLS
        .iter()
        .flat_map(|name| map.pool(name))
        .map(|raw| (reduction(&map, &raw), raw))
        .filter(|(magnitude, _)| *magnitude >= 10.0)
        .collect();
    let best = all
        .iter()
        .map(|(magnitude, _)| *magnitude)
        .fold(0.0f64, f64::max);
    println!("\nbest reduction reachable through any of the 14 pools: -{best}");

    let mut carried: Vec<(String, String, f64)> = Vec::new();
    for raw in ["h02W", "h03B", "h02O", "h038", "h070", "h05Q"] {
        for aura in map.auras.get(raw).into_iter().flatten() {
            let magnitude = aura
                .armor_levels
                .iter()
                .copied()
                .fold(aura.armor.abs(), |acc, value| acc.max(value.abs()));
            if magnitude > 0.0 {
                carried.push((raw.to_owned(), aura.ability.clone(), magnitude));
            }
        }
    }
    println!("\ndistinct carrier -> ability pairs:");
    for (raw, ability, magnitude) in &carried {
        println!("   {raw} carries {ability} at -{magnitude}");
    }
    let distinct: std::collections::BTreeSet<&str> =
        carried.iter().map(|(_, ability, _)| ability.as_str()).collect();
    println!("distinct ability ids: {distinct:?}");
    println!("stacking pairs available: {}", distinct.len());
}
