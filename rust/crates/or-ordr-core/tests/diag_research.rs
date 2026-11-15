//! Report which units receive the one upgrade the policy actually levelled, and how much attack
//! damage that grants.
//!
//! Every measured normal run ends with `lumber = 0` and a levelled `R00F`, so `R00F` is the only
//! attack research the policy completes. Whether it can close the 16% boss-hp shortfall depends on
//! how many army units list it in `upgr` and what `ratx` pays per level.
use or_ordr_core::episode::MapData;
use std::path::Path;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_research_reach() {
    let unpack = std::env::var("ORDR_UNPACK").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
        )
        .to_owned()
    });
    let map = MapData::load(Path::new(&unpack)).expect("unpack");

    let army = "h00F h00F h00F h014 h014 h00Q h00Q h00R h00R h00S h00S h00D h00D h02D h0C8 h02J h00Y h011 h01R h01Z h00V h01A h0CK h028 h00Z h01N h00J h04H h005 h009 h00A h00P h015 h017 h01D h018 h00L h00W h019 h01H h00T h01F h01G h01K h01I h01Y h012 h013 h00B";

    for upgrade in ["R00F", "R000", "R00B", "R001", "R002"] {
        let receivers: Vec<&str> = army
            .split_whitespace()
            .filter(|raw| {
                map.upgrades
                    .applies
                    .get(*raw)
                    .is_some_and(|list| list.iter().any(|u| u == upgrade))
            })
            .collect();
        let ratx = map.upgrades.ratx.get(upgrade);
        println!(
            "{upgrade}: receivers={}/{} ratx={:?}",
            receivers.len(),
            army.split_whitespace().count(),
            ratx
        );
        if !receivers.is_empty() {
            println!("    {}", receivers.join(" "));
        }
    }
}
