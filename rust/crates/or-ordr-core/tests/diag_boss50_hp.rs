use or_ordr_core::episode::{Difficulty, MapData};
use std::path::Path;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_boss50_hp() {
    let unpack = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    );
    let map = MapData::load(Path::new(unpack)).expect("unpack");
    let boss = map.boss_ids.get(&50).cloned().expect("round 50 boss");
    println!("round 50 boss rawcode: {boss}");
    println!("  uhpm = {}", map.real_or(&boss, "uhpm", 0.0));
    println!("  udef = {}", map.real_or(&boss, "udef", 0.0));
    println!("  upgr = {:?}", map.text(&boss, "upgr"));
    for difficulty in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
        let spawns = map.round_spawn_units(50, difficulty).expect("spawns");
        println!("{difficulty:?}: {:?}", spawns);
    }
    println!("o01Z uhpm = {}", map.real_or("o01Z", "uhpm", 0.0));
    println!("o01Z upgr = {:?}", map.text("o01Z", "upgr"));
}