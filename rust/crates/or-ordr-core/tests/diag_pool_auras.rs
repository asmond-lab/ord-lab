//! Which player-reachable spawn pools contain a unit carrying an `AHad` aura, by pool.
use or_ordr_core::episode::MapData;
use std::path::Path;

fn unpack_path() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    )
    .to_owned()
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_pool_auras() {
    let map = MapData::load(Path::new(&unpack_path())).expect("unpack");
    let pools = [
        "cW", "nU", "HE", "CU", "oS", "hQ", "JU", "EU", "SU", "UU", "KE", "VE", "DQ", "kU",
    ];
    for pool in pools {
        let members = map.pool(pool);
        if members.is_empty() {
            continue;
        }
        let mut rows = Vec::new();
        for raw in &members {
            let Some(auras) = map.auras.get(raw) else { continue };
            for aura in auras {
                rows.push((raw.clone(), aura.ability.clone(), aura.armor, aura.radius));
            }
        }
        println!(
            "pool {pool}: {} units, {} carry an AHad aura",
            members.len(),
            rows.len()
        );
        for (raw, ability, armor, radius) in rows.iter().take(12) {
            println!("    {raw:<6} {ability} armor={armor} radius={radius}");
        }
    }
}