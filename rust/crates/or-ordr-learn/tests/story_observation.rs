//! The observation's two story scalars at the edge of the table.
//!
//! `Observation::story_stage` is the map's `rv` counter (`env.py:1108` `k = int(live.story_k)`, the
//! field the linear learner normalises by 14), while `story_hp_frac` is the live body's HP over
//! *its own* bar (`env.py:1120`). Those two numbers part company at the last stage: `rv` counts
//! spawns and completions, so it is one ahead of the live stage index and reaches `STAGES.len()`
//! (14) when the story is cleared and no body stands. Reading the denominator off `rv` therefore
//! measured the next stage's bar mid-story and indexed past the table once the story was won - the
//! panic `a_story_clear_observes_without_indexing_past_the_table` pins.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::Sim;

fn story_env(difficulty: Difficulty) -> EpisodeEnv {
    EpisodeEnv::new(EpisodeConfig {
        difficulty,
        seed: 2000,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        // The observation this file measures is the story bar, which the 이세계 toggle does not
        // change; the toggle itself is not on the map's start picker below 신 (`audit::ISEKAI_FROM`),
        // so an easy story run is a mode-off run.
        mode: "off".to_owned(),
        ..EpisodeConfig::default()
    })
}

/// The cleared story: `Z7F` plus thirteen spawn increments leave `rv` at 14, `story_stage` at 14
/// (no body) and the last body's HP at 0. `observe()` must answer, not panic.
#[test]
fn a_story_clear_observes_without_indexing_past_the_table() {
    let mut env = story_env(Difficulty::Easy);
    assert!(env.state.story_enabled(), "the track has to be on for this edge");
    env.state.story_rv = 14;
    env.state.story_stage = 14;
    env.state.story_hp = 0.0;

    let observation = Sim::observe(&mut env);

    assert_eq!(observation.story_stage, 14.0, "the counter the policy sees");
    assert_eq!(observation.story_hp_frac, 0.0, "no body, no bar");
    assert_eq!(env.state.story_stats(14), (0.0, 0.0), "the table is total");
}

/// Mid-story the fraction is the live stage's bar, not the next one's: stage 3's body at a quarter
/// of stage 3's max life reads 0.25 whatever stage 4's bar is.
#[test]
fn the_fraction_divides_by_the_live_stages_own_max_life() {
    let mut env = story_env(Difficulty::Easy);
    let live = 3;
    let max_hp = env.state.story_stats(live).0;
    assert!(max_hp > 0.0, "stage {live} has a bar");
    assert!(
        max_hp != env.state.story_stats(live + 1).0,
        "stage {} and stage {} must differ, or this test cannot tell them apart",
        live,
        live + 1
    );
    env.state.story_stage = live as i64;
    env.state.story_rv = live as i64 + 1;
    env.state.story_hp = max_hp * 0.25;

    let observation = Sim::observe(&mut env);

    assert_eq!(observation.story_stage, (live + 1) as f64);
    assert!(
        (observation.story_hp_frac - 0.25).abs() < 1e-12,
        "the fraction is over the live stage's bar: {}",
        observation.story_hp_frac
    );
}

/// The story track off is the golden path: both story scalars are the `(0, 0.0)` default even with
/// a stale body left in the state.
#[test]
fn the_off_track_reports_no_story() {
    let mut env = EpisodeEnv::new(EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 2000,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "off".to_owned(),
        mode: "off".to_owned(),
        ..EpisodeConfig::default()
    });
    env.state.story_rv = 14;
    env.state.story_stage = 14;
    env.state.story_hp = 123.0;

    let observation = Sim::observe(&mut env);

    assert_eq!(observation.story_hp_frac, 0.0);
}
