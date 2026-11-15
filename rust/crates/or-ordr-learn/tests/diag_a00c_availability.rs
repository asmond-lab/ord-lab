//! Is `fuse:A00C` reachable at all, and do the three materials ever co-exist?
//!
//! The h0CK chain needs `h00R` + `h019` + `h00S` (plus 5000 gold) for `A00C` -> `h023`.
//! A seed whose army never holds all three cannot fuse it no matter what the policy prefers,
//! which makes this a composition measurement rather than a policy preference.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy, Observation};
use or_ordr_learn::reinforce::rollout_argmax;
use or_ordr_learn::sim::{Sim, StepResult};
use std::cell::RefCell;
use std::rc::Rc;

const MATERIALS: [&str; 3] = ["h00R", "h019", "h00S"];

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
    a00c_legal_steps: u32,
    all_three_ever: bool,
    max_held: usize,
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
        let legal = Sim::legal_actions(&mut self.inner);
        if legal.iter().any(|a| a.as_str() == "fuse:A00C") {
            self.marks.borrow_mut().a00c_legal_steps += 1;
        }
        let held = MATERIALS
            .iter()
            .filter(|m| self.inner.state.army.units.iter().any(|u| u.raw == **m))
            .count();
        {
            let mut m = self.marks.borrow_mut();
            if held > m.max_held {
                m.max_held = held;
            }
            if held == MATERIALS.len() {
                m.all_three_ever = true;
            }
        }
        legal
    }
    fn step(&mut self, action: ActionId) -> StepResult {
        Sim::step(&mut self.inner, action)
    }
    fn reset(&mut self, seed: u64) {
        Sim::reset(&mut self.inner, seed);
    }
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn measure_material_availability_for_a00c() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm13.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    let mut legal_ever = 0usize;
    let mut all_three = 0usize;
    let mut wins = 0usize;
    for seed in 600u64..=699 {
        let marks = Rc::new(RefCell::new(Marks::default()));
        let inner = EpisodeEnv::new(normal_config(seed));
        let mut tap = Tap {
            inner,
            marks: Rc::clone(&marks),
        };
        let rollout = rollout_argmax(&mut tap, &policy, 12_000).expect("rollout");
        let m = marks.borrow();
        if m.a00c_legal_steps > 0 {
            legal_ever += 1;
        }
        if m.all_three_ever {
            all_three += 1;
        }
        if rollout.won {
            wins += 1;
        }
        println!(
            "seed {seed} won={} a00c_legal_steps={} all_three={} max_held={}",
            rollout.won, m.a00c_legal_steps, m.all_three_ever, m.max_held
        );
    }
    println!(
        "SUMMARY wins={wins}/100 a00c_legal_ever={legal_ever}/100 all_three_ever={all_three}/100"
    );
}
