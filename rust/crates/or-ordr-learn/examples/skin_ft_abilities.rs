//! What the seven `MkF` skin stamps (`ft[]`, `:84689-:84695`) actually are in `war3map.w3a`.
//!
//! `MkF` (`:25438-:25454`) grants `ft[ukF]` to every unit of the buyer's player whenever
//! `arF(gkF, Myt(ZkF), oo[ukF])` is 2, and `Dlo` (`:28392-:28396`) is the only writer of that 2.
//! The `oo[]` ladder is 20..26 (`:84682-:84688`), so buying skin 25 is what makes `ft[5]` land.
//!
//! `ft[5] = $4158595a` = `AXYZ` is the one raw with no row in any object file, which is why
//! `audit.rs` refuses to call the skin effect harmless. This example prints, for every `ft[]`
//! raw, whether `war3map.w3a` defines it and which of its fields carry data. It is a measurement,
//! not a decision: it exists so the audit claim can be re-checked against the map bytes.
//!
//! Run: `cargo run --release --example skin_ft_abilities`

use std::path::PathBuf;

use or_ordr_core::objects::{parse_w3a, ObjectTable};

/// `ft[0..7]` from `:84689-:84695`, decoded from the map's `$` hex literals.
const FT_RAW: [(&str, &str); 7] = [
    ("ft[0]", "A0JX"),
    ("ft[1]", "A0JY"),
    ("ft[2]", "A0JZ"),
    ("ft[3]", "A0U3"),
    ("ft[4]", "A0U5"),
    ("ft[5]", "AXYZ"),
    ("ft[6]", "A0UZ"),
];

fn unpack_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../waves/ordr-2331-rules/unpack")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let unpack = unpack_dir();
    let w3a = unpack.join("war3map.w3a");
    let table: ObjectTable = parse_w3a(&std::fs::read(&w3a)?)?;

    println!("war3map.w3a: {} entries from {}", table.entries.len(), w3a.display());
    println!();
    println!("{:<6} {:<6} {:<9} {:<34} {}", "slot", "raw", "in w3a", "base", "data fields");

    let mut missing = Vec::new();
    for (slot, raw) in FT_RAW {
        match table.get(raw) {
            None => {
                missing.push(raw);
                println!("{slot:<6} {raw:<6} {:<9} {:<34} -", "ABSENT", "-");
            }
            Some(entry) => {
                // A data field is the only thing that can change a combat number; the rest are
                // name/icon/tooltip. Printing them apart is the point of this probe.
                let data: Vec<String> = entry
                    .fields
                    .iter()
                    .map(|(field, value)| format!("{field}={value:?}"))
                    .collect();
                println!(
                    "{slot:<6} {raw:<6} {:<9} {:<34} {}",
                    "present",
                    entry.original,
                    if data.is_empty() {
                        "(none)".to_owned()
                    } else {
                        data.join(" ")
                    }
                );
            }
        }
    }

    println!();
    if missing.is_empty() {
        println!("every ft[] raw has a w3a row");
    } else {
        println!(
            "{} of 7 ft[] raws have NO w3a row: {}",
            missing.len(),
            missing.join(", ")
        );
    }
    Ok(())
}
