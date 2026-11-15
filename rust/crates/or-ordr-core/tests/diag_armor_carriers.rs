//! Which w3u units in the 2.331 map carry one of the 72 aura armour-reduction abilities, and what
//! the player can purchase.
//!
//! The map registers those abilities through `UTo` (`:85032` onward, school 1 = aura armour
//! reduction, school 4 = proc). The simulator has no armour-reduction code, so this lists the
//! carriers that exist in this map's own object data - the tmo.gg build helper is a different map
//! version (its rawcodes 300h/H40h are absent from this w3u), so it can only confirm the mechanic.
use or_ordr_core::episode::MapData;
use std::path::Path;

const AURA_ARMOR_REDUCE: &[(&str, f64)] = &[
    ("A0JP", -60.0), ("A0CF", -60.0), ("A10I", -50.0), ("A0WN", -50.0), ("A0OI", -50.0),
    ("A0SB", -45.0), ("A0B0", -45.0), ("A09P", -45.0), ("A0W2", -44.0), ("A0QE", -42.0),
    ("A14K", -40.0), ("A0NR", -40.0), ("A034", -40.0), ("A0TF", -38.0), ("A15G", -35.0),
    ("A13U", -35.0), ("A112", -35.0), ("A0UL", -35.0), ("A0TN", -35.0), ("A0M4", -35.0),
    ("A0AP", -33.0), ("A0VR", -30.0), ("A0NJ", -30.0), ("A0KU", -30.0), ("A08U", -30.0),
    ("A06E", -27.0), ("A12A", -25.0), ("A11A", -25.0), ("A0XD", -25.0), ("A0S7", -25.0),
    ("A0PK", -25.0), ("A0MZ", -25.0), ("A0LM", -25.0), ("A0GW", -25.0), ("A0GJ", -25.0),
    ("A08W", -25.0), ("A07X", -25.0), ("A031", -25.0), ("A0OR", -22.0), ("A0HK", -22.0),
    ("A146", -20.0), ("A0X8", -20.0), ("A0J7", -20.0), ("A0H9", -20.0), ("A0DN", -20.0),
    ("A0BE", -20.0), ("A06Q", -20.0), ("A060", -20.0), ("A05X", -20.0), ("A0GU", -18.0),
    ("A0G4", -18.0), ("A0CU", -18.0), ("A10Y", -15.0), ("A0YX", -15.0), ("A0T9", -15.0),
    ("A0SZ", -15.0), ("A0GN", -15.0), ("A06I", -15.0), ("A0H5", -12.0), ("A09H", -12.0),
    ("A0R8", -11.0), ("A0DF", -11.0), ("A0FW", -10.0), ("A0FM", -10.0), ("A09K", -10.0),
    ("A0PM", -7.0), ("A0O0", -6.0), ("A132", -5.0), ("A0BS", -5.0), ("A0O7", -3.0),
    ("A0EO", -3.0), ("A08N", -3.0),
];

fn unpack_path() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    )
    .to_owned()
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_armor_carriers() {
    let map = MapData::load(Path::new(&unpack_path())).expect("unpack");
    let strength = |id: &str| {
        AURA_ARMOR_REDUCE
            .iter()
            .find(|(a, _)| *a == id)
            .map(|(_, v)| *v)
            .unwrap_or(0.0)
    };

    let mut carriers: Vec<(String, f64, String)> = Vec::new();
    let mut scanned = 0usize;
    for (raw, _) in map.units.iter() {
        scanned += 1;
        let abilities = map.unit_abilities(raw);
        let hits: Vec<&String> = abilities
            .iter()
            .filter(|a| AURA_ARMOR_REDUCE.iter().any(|(w, _)| w == a))
            .collect();
        if hits.is_empty() {
            continue;
        }
        let best = hits
            .iter()
            .map(|a| strength(a))
            .fold(0.0f64, |acc, v| if v < acc { v } else { acc });
        let name = map.text(raw, "unam");
        carriers.push((
            raw.clone(),
            best,
            format!("{name} hp={} gold={}", map.real_or(raw, "uhpm", 0.0), map.real_or(raw, "ugol", 0.0)),
        ));
    }

    carriers.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    println!("scanned {scanned} w3u units; {} carry an aura armour-reduction ability", carriers.len());
    for (raw, best, extra) in carriers.iter().take(45) {
        println!("  {raw:<6} {best:>6.0}  {extra}");
    }

    for pool in ["nU", "kU", "fU", "eU", "hU", "gU"] {
        let members = map.pool(pool);
        let hits: Vec<&String> = members
            .iter()
            .filter(|raw| carriers.iter().any(|(c, _, _)| c == *raw))
            .collect();
        println!("pool {pool}: {} units, {} carry armour reduction {:?}", members.len(), hits.len(), hits);
    }
}