//! Does `select_wisp:<raw>` ever enter `legal_actions`, and does the policy ever take it?
//!
//! The previous probe only recorded which raw tokens the env *offered*. It did not record whether
//! the pending-select counter (`select_wisps`) was ever nonzero, so "offered" and "legalsable"
//! cannot be told apart from it. This probe samples the counter at every decision step and the
//! first token the policy actually takes.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy, Observation};
use or_ordr_learn::reinforce::rollout_argmax;
use or_ordr_learn::sim::{Sim, StepResult};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

struct Tap {
    inner: EpisodeEnv,
    max_pending: f64,
    steps_with_pending: u32,
    taken: BTreeMap<String, u32>,
}

impl Sim for Tap {
    fn observe(&mut self) -> Observation {
        Sim::observe(&mut self.inner)
    }
    fn legal_actions(&mut self) -> Vec<ActionId> {
        let legal = Sim::legal_actions(&mut self.inner);
        let pending = Sim::observe(&mut self.inner).select_wisps;
        if pending > self.max_pending {
            self.max_pending = pending;
        }
        if pending > 0.0 {
            self.steps_with_pending += 1;
        }
        legal
    }
    fn step(&mut self, action: ActionId) -> StepResult {
        let token = action.as_str().to_owned();
        if token.starts_with("select_wisp") {
            *self.taken.entry(token).or_insert(0) += 1;
        }
        Sim::step(&mut self.inner, action)
    }
    fn reset(&mut self, seed: u64) {
        Sim::reset(&mut self.inner, seed);
    }
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn report_pending_selects_and_taken_tokens() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm15.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    let mut max_pending_overall = 0.0f64;
    let mut seeds_with_pending = 0;
    let mut all_taken: BTreeMap<String, u32> = BTreeMap::new();
    let mut seed_report = Vec::new();
    for seed in 600u64..=619 {
        let mut tap = Tap {
            inner: EpisodeEnv::new(normal_config(seed)),
            max_pending: 0.0,
            steps_with_pending: 0,
            taken: BTreeMap::new(),
        };
        rollout_argmax(&mut tap, &policy, 12_000).expect("rollout");
        if tap.max_pending > 0.0 {
            seeds_with_pending += 1;
        }
        if tap.max_pending > max_pending_overall {
            max_pending_overall = tap.max_pending;
        }
        for (token, count) in &tap.taken {
            *all_taken.entry(token.clone()).or_insert(0) += count;
        }
        seed_report.push((seed, tap.max_pending, tap.steps_with_pending));
    }
    println!("SUMMARY seeds_with_pending={seeds_with_pending}/20 max_pending={max_pending_overall}");
    println!("per-seed (seed, max_pending, steps_with_pending): {seed_report:?}");
    println!("taken select_wisp tokens: {all_taken:?}");
}

fn normal_config(seed: u64) -> EpisodeConfig {
    EpisodeConfig {
        difficulty: Difficulty::Normal,
        seed,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        ..EpisodeConfig::default()
    }
}
