//! Read `uabi`/`uhpm`/`udef` for the `A12C` chain rawcodes through the workspace's own w3u
//! parser, so the answer comes from the same key mode every other rule uses.

use or_ordr_core::episode::MapData;
use std::path::Path;

const RAWCODES: [&str; 8] = [
    "h0BC", "h0C2", "h06W", "h0AH", "h030", "h06G", "o01Z", "h05X",
];

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_chain_abilities() {
    let unpack = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    );
    let map = MapData::load(Path::new(unpack)).expect("unpack");
    let mut seen = 0usize;
    for raw in RAWCODES {
        let abilities = map.text(raw, "uabi");
        if abilities.is_empty() {
            println!("{raw}: no uabi row in w3u");
            continue;
        }
        seen += 1;
        let hp = map.real_or(raw, "uhpm", f64::NAN);
        let armor = map.real_or(raw, "udef", f64::NAN);
        println!("{raw}");
        println!("   uhpm={hp} udef={armor}");
        println!("   uabi={abilities:?}");
        for entry in abilities.split(',') {
            let ability = entry.trim();
            let Some(rows) = map.auras.get(ability) else {
                continue;
            };
            for aura in rows {
                println!(
                    "   {ability} armor={} armor_levels={:?} radius_levels={:?}",
                    aura.armor, aura.armor_levels, aura.radius_levels
                );
            }
        }
    }
    assert_eq!(seen, RAWCODES.len(), "every chain rawcode resolves in w3u");
}
