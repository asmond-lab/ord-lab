//! Reachability of every army-shaped unit row that carries one of the twelve bases the
//! `story_portal` residual names: which pools hold it, which recipe produces it, and whether the
//! script names its rawcode at all. An ability on a body no modelled action can own is inert in
//! this episode the same way an RDUN recipe is inert, and the audit says so instead of guessing.

use or_ordr_core::episode::MapData;
use or_ordr_core::objects::{parse_w3a, FieldValue, ObjectValue};
use std::collections::BTreeSet;
use std::path::PathBuf;

const BASES: [&str; 12] = [
    "ACfb", "AEfk", "AHtc", "AHtb", "AOws", "Afod", "ACbz", "AOeq", "ANcs", "Apxf", "AIfb", "Atdg",
];

/// Every pool name the map's script feeds (`UnitPoolAddUnitType(<name>,...)`).
const POOLS: [&str; 20] = [
    "DQ", "nU", "kU", "EU", "CU", "SU", "UU", "JU", "hQ", "cW", "oS", "KE", "HE", "VE", "tO", "uv",
    "nU", "oO", "wv", "AE",
];

fn unpack() -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../waves/ordr-2331-rules/unpack"
    ))
}

fn rawcode_hex(raw: &str) -> String {
    format!("${:08x}", {
        let bytes = raw.as_bytes();
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    })
}

#[ignore = "manual diagnostic; run with --ignored --nocapture"]
#[test]
fn diag_army_active_carriers() {
    let dir = unpack();
    let map = MapData::load(&dir).expect("unpack");
    let w3a = std::fs::read(dir.join("war3map.w3a")).expect("w3a");
    let abils = parse_w3a(&w3a).expect("abilities");

    let mut carriers: BTreeSet<String> = BTreeSet::new();
    for (raw, fields) in &map.units {
        let abi = match fields.get("uabi") {
            Some(FieldValue::Str(text)) => text.clone(),
            _ => continue,
        };
        let mut chain = vec![raw.clone()];
        let mut current = raw.clone();
        for _ in 0..8 {
            match map.parent(&current) {
                Some(parent) if parent != current => {
                    chain.push(parent.to_owned());
                    current = parent.to_owned();
                }
                _ => break,
            }
        }
        if !chain.iter().any(|link| link == "hrif") {
            continue;
        }
        for ability in abi.split(',').filter(|entry| !entry.is_empty()) {
            let Some(entry) = abils.get(ability) else {
                continue;
            };
            if BASES.iter().any(|base| *base == entry.original) {
                let amount = entry
                    .fields
                    .iter()
                    .find(|(field, _)| {
                        let name = field.split('@').next().unwrap_or(field);
                        matches!(
                            name,
                            "Htb1" | "Efk1" | "Htc1" | "Wrs1" | "Nfd1" | "Hbz2" | "Oeq1" | "Ncs1"
                                | "pxf1" | "Idam" | "Tdg1"
                        )
                    })
                    .map(|(field, value)| match value {
                        ObjectValue::Int(v) => format!("{field}={v}"),
                        ObjectValue::Real(v) | ObjectValue::Unreal(v) => format!("{field}={v}"),
                        _ => format!("{field}=?"),
                    })
                    .unwrap_or_else(|| "no-damage-field".to_owned());
                carriers.insert(format!("{raw}|{ability}|{}|{amount}", entry.original));
            }
        }
    }

    let mut recipe_units: BTreeSet<String> = BTreeSet::new();
    for (_, recipe) in &map.recipes {
        for (result, _) in &recipe.results {
            recipe_units.insert(result.clone());
        }
    }
    for (_, recipe) in &map.gated_recipes {
        for (result, _) in &recipe.results {
            recipe_units.insert(result.clone());
        }
    }
    let mut pool_of: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for pool in POOLS {
        for member in map.pool(pool) {
            pool_of.entry(member).or_default().push(pool.to_owned());
        }
    }

    for entry in &carriers {
        let mut parts = entry.split('|');
        let raw = parts.next().expect("raw");
        let ability = parts.next().expect("ability");
        let base = parts.next().expect("base");
        let amount = parts.next().expect("amount");
        let hex = rawcode_hex(raw);
        let pools = pool_of.get(raw).cloned().unwrap_or_default();
        let named = map.script.contains(&hex);
        println!(
            "{raw:5} {ability} {base:5} {amount:14} pools={:<20} recipe={:5} script_names_raw={named}",
            if pools.is_empty() {
                "-".to_owned()
            } else {
                pools.join(",")
            },
            recipe_units.contains(raw),
        );
    }
}
