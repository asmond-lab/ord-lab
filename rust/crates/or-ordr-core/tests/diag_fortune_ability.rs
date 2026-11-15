//! Which units carry the fortune ability `A0P5` (`Vso` `:31721`, registered `Kdt(12,$41305045,u1)`
//! `:82163`) and the replacement `A0P51` (`:29057`). A0P5's payout branch `:31727` is the only
//! `e015` source a solo player can reach, so this establishes whether the fortune action exists at
//! game start.

use or_ordr_core::episode::MapData;
use std::path::Path;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_fortune_ability() {
    let unpack = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    );
    let map = MapData::load(Path::new(unpack)).expect("unpack");

    for ability in ["A0P5", "A0P51", "A0P4", "A0P3", "A0P6", "A0P7"] {
        let carriers: Vec<&String> = map
            .units
            .keys()
            .filter(|raw| {
                map.unit_abilities(raw)
                    .iter()
                    .any(|held| held == ability)
            })
            .collect();
        println!("{ability}: {} carriers {carriers:?}", carriers.len());
    }
}