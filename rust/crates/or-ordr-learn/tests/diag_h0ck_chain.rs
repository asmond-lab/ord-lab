//! Which seeds reach `h0CK`, and what blocks the rest.
//!
//! Uses the real `rollout_argmax` (tie-break toward `advance`, repeat watch) so the numbers match
//! the CLI eval instead of a hand-rolled argmax that never breaks ties.
//!
//! `h0CK` needs a three-link chain: `A00C` (h00R + h019 + h00S + 5 upgrader units) -> `h023`,
//! then `A0K6` (h023 + 10 wood + CHCT) -> `h0CK`. A seed that never makes `h023` cannot clear.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy, Observation};
use or_ordr_learn::reinforce::rollout_argmax;
use or_ordr_learn::sim::{Sim, StepResult};
use std::cell::RefCell;
use std::rc::Rc;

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

#[derive(Default)]
struct Marks {
    h023_round: Option<u32>,
    h0ck_round: Option<u32>,
    a00c_tries: u32,
    a0k6_tries: u32,
    min_wood_before_a0k6: i32,
    has_chct: bool,
}

struct Tap {
    inner: EpisodeEnv,
    marks: Rc<RefCell<Marks>>,
}

impl Sim for Tap {
    fn observe(&mut self) -> Observation {
        Sim::observe(&mut self.inner)
    }
    fn legal_actions(&mut self) -> Vec<ActionId> {
        Sim::legal_actions(&mut self.inner)
    }
    fn step(&mut self, action: ActionId) -> StepResult {
        let token = action.as_str().to_owned();
        let round_before = self.inner.state.round;
        let wood_before = self.inner.state.lumber;
        let before_h023 = self.inner.state.army.units.iter().any(|u| u.raw == "h023");
        let before_h0ck = self.inner.state.army.units.iter().any(|u| u.raw == "h0CK");
        let result = Sim::step(&mut self.inner, action);
        let after_h023 = self.inner.state.army.units.iter().any(|u| u.raw == "h023");
        let after_h0ck = self.inner.state.army.units.iter().any(|u| u.raw == "h0CK");
        if token.contains("A00C") {
            self.marks.borrow_mut().a00c_tries += 1;
        }
        if token.contains("A0K6") {
            let mut m = self.marks.borrow_mut();
            m.a0k6_tries += 1;
            if m.min_wood_before_a0k6 == 0 || wood_before < m.min_wood_before_a0k6 {
                m.min_wood_before_a0k6 = wood_before;
            }
        }
        if !before_h023 && after_h023 {
            self.marks.borrow_mut().h023_round = Some(round_before);
        }
        if !before_h0ck && after_h0ck {
            self.marks.borrow_mut().h0ck_round = Some(round_before);
        }
        self.marks.borrow_mut().has_chct = self.inner.state.army.units.iter().any(|u| u.raw == "h0CT");
        result
    }
    fn reset(&mut self, seed: u64) {
        Sim::reset(&mut self.inner, seed);
    }
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn report_the_h0ck_chain_per_seed() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm13.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    let mut reached = 0usize;
    let mut reached_wins = 0usize;
    let mut h023_only = 0usize;
    for seed in 600u64..=699 {
        let marks = Rc::new(RefCell::new(Marks::default()));
        let inner = EpisodeEnv::new(normal_config(seed));
        let mut tap = Tap {
            inner,
            marks: Rc::clone(&marks),
        };
        let rollout = rollout_argmax(&mut tap, &policy, 12_000).expect("rollout");
        let m = marks.borrow();
        if m.h0ck_round.is_some() {
            reached += 1;
            if rollout.won {
                reached_wins += 1;
            }
        } else if m.h023_round.is_some() {
            h023_only += 1;
        }
        println!(
            "seed {seed} won={} round={} h023={:?} h0ck={:?} a00c_tries={} a0k6_tries={} min_wood_at_a0k6={} chct={} gold={} wood={}",
            rollout.won,
            tap.inner.state.round,
            m.h023_round,
            m.h0ck_round,
            m.a00c_tries,
            m.a0k6_tries,
            m.min_wood_before_a0k6,
            m.has_chct,
            tap.inner.state.gold,
            tap.inner.state.lumber
        );
    }
    println!("SUMMARY h0ck_reached={reached}/100 h0ck_wins={reached_wins} h023_only={h023_only}");
}
