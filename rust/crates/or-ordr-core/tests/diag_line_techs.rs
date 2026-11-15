use or_ordr_core::episode::{Difficulty, MapData, line_techs};
use or_ordr_core::upgrades::W3qValue;
use std::path::Path;

fn field_str(map: &MapData, id: &str, field: &str) -> String {
    let Some(entry) = map.upgrades.get(id) else {
        return String::new();
    };
    match entry.fields.get(&(field.to_owned(), 1)) {
        Some(W3qValue::Str(value)) => {
            if let Some(rest) = value.strip_prefix("TRIGSTR_") {
                rest.parse::<u32>()
                    .ok()
                    .and_then(|index| map.upgrades.strings.get(&index).cloned())
                    .unwrap_or_else(|| value.clone())
            } else {
                value.clone()
            }
        }
        Some(other) => other.to_py_str(),
        None => String::new(),
    }
}

fn field_num(map: &MapData, id: &str, field: &str) -> f64 {
    let Some(entry) = map.upgrades.get(id) else {
        return 0.0;
    };
    match entry.fields.get(&(field.to_owned(), 1)) {
        Some(W3qValue::Int(value)) => f64::from(*value),
        Some(W3qValue::Real(value)) => f64::from(*value),
        Some(W3qValue::Str(value)) => value.parse::<f64>().unwrap_or(0.0),
        None => 0.0,
    }
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_line_techs() {
    let unpack = std::env::var("ORDR_UNPACK").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
        )
        .to_owned()
    });
    let map = MapData::load(Path::new(&unpack)).expect("unpack");
    for difficulty in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
        let mut total = 1.0f64;
        println!("--- {difficulty:?} ---");
        for (id, level) in line_techs(difficulty) {
            for index in 1..=4 {
                let effect = field_str(&map, id, &format!("gef{index}"));
                if effect != "rhpo" && effect != "rarm" {
                    continue;
                }
                let base = field_num(&map, id, &format!("gba{index}"));
                let growth = field_num(&map, id, &format!("gmo{index}"));
                let value = base + growth * (level - 1.0);
                if effect == "rhpo" {
                    total += value;
                }
                println!("  {id} lvl {level} gef{index}={effect} gba={base} gmo={growth} -> {value}");
            }
        }
        println!("  hp multiplier for a 1.0 base = {total}");
        println!("  o01Z 81250 * {total} = {}", 81_250.0 * total);
    }
}