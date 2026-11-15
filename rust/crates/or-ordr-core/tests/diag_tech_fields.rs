use or_ordr_core::episode::MapData;
use or_ordr_core::upgrades::W3qValue;
use std::path::Path;

fn resolve(map: &MapData, value: &W3qValue) -> String {
    match value {
        W3qValue::Str(text) => match text.strip_prefix("TRIGSTR_") {
            Some(rest) => rest
                .parse::<u32>()
                .ok()
                .and_then(|index| map.upgrades.strings.get(&index).cloned())
                .unwrap_or_else(|| text.clone()),
            None => text.clone(),
        },
        other => other.to_py_str(),
    }
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_tech_fields() {
    let unpack = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    );
    let map = MapData::load(Path::new(unpack)).expect("unpack");
    for id in ["R00N", "R00A", "R01E", "R00Z", "R00O", "R00B", "R00Y"] {
        let Some(entry) = map.upgrades.get(id) else {
            println!("{id}: MISSING");
            continue;
        };
        println!("{id}: original={}", entry.original);
        let mut rows: Vec<String> = entry
            .fields
            .iter()
            .map(|((field, level), value)| format!("{field}@{level}={}", resolve(&map, value)))
            .collect();
        rows.sort();
        for row in rows {
            println!("   {row}");
        }
    }
}