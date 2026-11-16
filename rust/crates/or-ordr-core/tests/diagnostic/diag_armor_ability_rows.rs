//! What the aura armour-reduction abilities actually carry in `war3map.w3a`.
//!
//! `UTo` (`:85032`) registers the strength per school, and `FJ`/`xJF` (`:4660-:4662`) only display
//! it on the leaderboard. The in-game effect must therefore live in the ability object rows, so this
//! prints the armour-reduction fields of the strongest auras to establish which field the simulator
//! has to read.
use or_ordr_core::objects::parse_w3a;

fn unpack_path() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    )
    .to_owned()
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_armor_ability_rows() {
    let path = format!("{}/war3map.w3a", unpack_path());
    let bytes = std::fs::read(&path).expect("w3a");
    let table = parse_w3a(&bytes).expect("parse");
    let probes = ["A0JP", "A0CF", "A10I", "A0WN", "A0QJ", "A0NR", "A0TF", "A074"];
    for raw in probes {
        let Some(entry) = table.entries.iter().find(|e| e.new_id == raw) else {
            println!("{raw}: absent from w3a");
            continue;
        };
        println!("=== {raw} orig={} modified={} ===", entry.original, entry.modified);
        for (k, v) in entry.fields.iter() {
            println!("  {k} = {v:?}");
        }
    }
}