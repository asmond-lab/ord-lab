//! Which unit rows carry a row of the twelve bases the `story_portal` residual names, whether the
//! row is army-shaped (its `w3u` parent chain reaches `hrif`), and what each such row writes at
//! level 1. This is the measurement behind the batch that closes (or refuses to close) the army's
//! unissued-cast item.

use or_ordr_core::episode::MapData;
use or_ordr_core::objects::{parse_w3a, ObjectValue};
use std::collections::BTreeMap;
use std::path::PathBuf;

const BASES: [&str; 12] = [
    "ACfb", "AEfk", "AHtc", "AHtb", "AOws", "Afod", "ACbz", "AOeq", "ANcs", "Apxf", "AIfb", "Atdg",
];

fn unpack() -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../waves/ordr-2331-rules/unpack"
    ))
}

fn parent_chain(map: &MapData, raw: &str) -> Vec<String> {
    let mut chain = vec![raw.to_owned()];
    let mut current = raw.to_owned();
    for _ in 0..8 {
        match map.parent(&current) {
            Some(parent) if parent != current && !parent.is_empty() => {
                chain.push(parent.to_owned());
                current = parent.to_owned();
            }
            _ => break,
        }
    }
    chain
}

#[ignore = "manual diagnostic; run with --ignored --nocapture"]
#[test]
fn diag_army_actives() {
    let dir = unpack();
    let map = MapData::load(&dir).expect("unpack");
    let w3a = std::fs::read(dir.join("war3map.w3a")).expect("w3a");
    let abils = parse_w3a(&w3a).expect("abilities");

    // base -> [carriers, army carriers, army rows]
    let mut totals: BTreeMap<&'static str, [usize; 3]> = BTreeMap::new();
    for base in BASES {
        totals.insert(base, [0, 0, 0]);
    }
    let mut lines: Vec<String> = Vec::new();
    for (raw, fields) in &map.units {
        let abi = match fields.get("uabi") {
            Some(or_ordr_core::objects::FieldValue::Str(text)) => text.clone(),
            _ => continue,
        };
        let chain = parent_chain(&map, raw);
        let army = chain.iter().any(|link| link == "hrif");
        for ability in abi.split(',').filter(|entry| !entry.is_empty()) {
            let Some(entry) = abils.get(ability) else {
                continue;
            };
            if !BASES.iter().any(|base| *base == entry.original) {
                continue;
            }
            let base = BASES
                .iter()
                .copied()
                .find(|base| *base == entry.original)
                .expect("base");
            let slot = totals.get_mut(base).expect("slot");
            slot[0] += 1;
            if army {
                slot[1] += 1;
                slot[2] += 1;
            }
            let mut parts: Vec<String> = Vec::new();
            for (field, value) in &entry.fields {
                if let Some((name, level)) = field.rsplit_once('@') {
                    if level != "1" {
                        continue;
                    }
                    let _ = name;
                }
                let text = match value {
                    ObjectValue::Int(value) => format!("{value}"),
                    ObjectValue::Real(value) | ObjectValue::Unreal(value) => format!("{value}"),
                    ObjectValue::String(value) => format!("{value:?}"),
                    ObjectValue::Bool(value) => format!("{value}"),
                    ObjectValue::Char(value) => format!("{value:?}"),
                    ObjectValue::Unresolved { code, .. } => format!("<{code:#x}>"),
                };
                parts.push(format!("{field}={text}"));
            }
            lines.push(format!(
                "{} raw={raw} army={army} row={ability} base={base} [{}]",
                if army { "ARMY" } else { "other" },
                parts.join(" ")
            ));
        }
    }
    for (base, [carriers, army, _]) in &totals {
        println!("{base}: carriers={carriers} army_carriers={army}");
    }
    lines.sort();
    for line in &lines {
        println!("{line}");
    }
    assert!(!lines.is_empty());
}
