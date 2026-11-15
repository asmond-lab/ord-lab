//! Dump the round-50 opening state of a real 50-round run so the boss damage terms can be compared
//! against a synthetic army.
//!
//! A synthetic 30-unit army carrying full research and item multipliers removed 30.1% of the bar,
//! while the best measured policy run removed 97.9% with a 30-unit army. The gap must come from
//! state a long run accumulates, and the only way to name it is to read that state instead of
//! guessing at which multiplier is missing.
use or_ordr_core::env::{Action, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig, MapData};
use std::path::Path;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_state_at_round_50() {
    let unpack = std::env::var("ORDR_UNPACK").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
        )
        .to_owned()
    });
    let map = MapData::load(Path::new(&unpack)).expect("unpack");

    let mut env = EpisodeEnv::new(EpisodeConfig::golden(605));
    env.reset(605, Difficulty::Normal);

    let mut steps = 0usize;
    while env.state.round < 50 && steps < 200_000 {
        let Ok(action) = Action::from_token("advance") else {
            break;
        };
        env.step(&action);
        steps += 1;
    }

    println!("steps={steps} round={}", env.state.round);
    println!("army = {} units", env.state.army.units.len());
    println!("item_dmg = {:.4}", env.state.item_dmg);
    println!("item_as  = {:.4}", env.state.item_as);
    println!("gold = {} lumber = {}", env.state.gold, env.state.lumber);
    let levels: Vec<String> = env
        .state
        .levels
        .0
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    println!("levels ({}): {}", levels.len(), levels.join(" "));
    let mut raws: Vec<&str> = env.state.army.units.iter().map(|u| u.raw.as_str()).collect();
    raws.sort_unstable();
    println!("army raws: {}", raws.join(" "));
    let abilities: usize = env
        .state
        .army
        .units
        .iter()
        .map(|u| u.abilities.len())
        .sum();
    println!("total unit abilities = {abilities}");
}
