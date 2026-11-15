//! Diagnostic: what is on the lane at the instant a difficulty's final round is entered?
//!
//! The measured question: every normal win in `logs/norm_n16_100.jsonl` carries `line_count`
//! 28..36 while every easy win at `end_round` 41 carries `line_count` 0. Both difficulties end by
//! `terminated()` reading `round >= end_round()`, so the difference has to come from WHEN the round
//! counter is compared against the end and whether the next round's spawns land before the episode
//! stops. This test prints the lane length on both sides of the transition for the round that
//! actually ends each difficulty, so the numbers in a win log can be attributed to a rule rather
//! than to the policy leaving bodies behind.

use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeState, MapData};
use std::path::Path;

fn unpack_dir() -> String {
    std::env::var("ORDR_UNPACK").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
        )
        .to_owned()
    })
}

#[test]
#[ignore = "manual diagnostic; run with --ignored"]
fn diag_end_round_lane() {
    let map = MapData::load(Path::new(&unpack_dir())).expect("unpack");
    for difficulty in [Difficulty::Easy, Difficulty::Normal] {
        let end = {
            let mut state = EpisodeState::new(EpisodeConfig::default());
            state.config.difficulty = difficulty;
            state.reset(600);
            state.end_round()
        };
        println!("\n=== {difficulty:?} end_round={end} ===");
        for round in [end - 1, end, end + 1] {
            let spawns = map.round_spawn_units(round, difficulty).unwrap_or_default();
            let total_hp: f64 = spawns.iter().map(|(_, hp, _, _)| *hp).sum();
            println!(
                "  round {round:>2}: {} spawn unit(s), total hp {total_hp:.0}",
                spawns.len()
            );
        }
    }
}
