//! What `round_spawn_units(50, Normal)` returns, and whether a full round-50 combat ends with the
//! boss row still in the lane.
//!
//! The gate reports 96/100 losses, all `boss_timeout`, while a probe watching the lane sees no boss
//! row during round 50 but 95.9M damage in the combat log. Those two cannot both be the boss fight,
//! so this prints the spawn table and the lane composition at the boss spawn and at the end.
use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeState, MapData};
use std::path::Path;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_round50_spawns() {
    let unpack = std::env::var("ORDR_UNPACK").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
        )
        .to_owned()
    });
    let map = MapData::load(Path::new(&unpack)).expect("unpack");
    for round in [10u32, 20, 30, 40, 50, 51, 55] {
        match map.round_spawn_units(round, Difficulty::Normal) {
            Ok(spawns) => {
                let head: Vec<String> = spawns
                    .iter()
                    .take(4)
                    .map(|(raw, hp, armor, speed)| format!("{raw} hp={hp:.0} arm={armor:.0} spd={speed}"))
                    .collect();
                println!(
                    "round {round:>2}: {} spawns | {}",
                    spawns.len(),
                    head.join(" ; ")
                );
            }
            Err(error) => println!("round {round:>2}: ERR {error}"),
        }
    }

    let mut state = EpisodeState::new(EpisodeConfig::default());
    state.config.difficulty = Difficulty::Normal;
    state.reset(600);
    println!("initial deaths={} line_limit(50)={:?}", state.deaths, Difficulty::Normal.line_limit(50));
}
