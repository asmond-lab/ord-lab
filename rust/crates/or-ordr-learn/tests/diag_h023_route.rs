use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy, Observation};
use or_ordr_learn::reinforce::rollout_argmax;
use or_ordr_learn::sim::{Sim, StepResult};
use std::cell::RefCell;
use std::rc::Rc;

fn cli_config(seed: u64) -> EpisodeConfig {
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
struct Probe {
    saw_a00c: bool,
    saw_a0k6: bool,
    held_all_three: bool,
    best_all3: Option<String>,
    got_h023: bool,
    got_h0ck: bool,
    max_wood: i32,
}

struct Tap {
    inner: EpisodeEnv,
    probe: Rc<RefCell<Probe>>,
}

const MATERIALS: [&str; 3] = ["h00R", "h019", "h00S"];

impl Tap {
    fn sample(&self) {
        let mut probe = self.probe.borrow_mut();
        let army = &self.inner.state.army.units;
        probe.max_wood = probe.max_wood.max(self.inner.state.lumber);
        if army.iter().any(|u| u.raw == "h023") {
            probe.got_h023 = true;
        }
        if army.iter().any(|u| u.raw == "h0CK") {
            probe.got_h0ck = true;
        }
        if MATERIALS.iter().all(|raw| army.iter().any(|u| u.raw == *raw)) {
            probe.held_all_three = true;
            probe.best_all3 = Some(format!(
                "round={} gold={} wood={} chct={} h023={}",
                self.inner.state.round,
                self.inner.state.gold,
                self.inner.state.lumber,
                self.inner.state.chct,
                army.iter().any(|u| u.raw == "h023")
            ));
        }
    }
}

impl Sim for Tap {
    fn observe(&mut self) -> Observation {
        Sim::observe(&mut self.inner)
    }
    fn legal_actions(&mut self) -> Vec<ActionId> {
        let actions = Sim::legal_actions(&mut self.inner);
        let mut probe = self.probe.borrow_mut();
        for action in &actions {
            match action.as_str() {
                "fuse:A00C" => probe.saw_a00c = true,
                "fuse:A0K6" => probe.saw_a0k6 = true,
                _ => {}
            }
        }
        actions
    }
    fn step(&mut self, action: ActionId) -> StepResult {
        let result = Sim::step(&mut self.inner, action);
        self.sample();
        result
    }
    fn reset(&mut self, seed: u64) {
        Sim::reset(&mut self.inner, seed);
        self.sample();
    }
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn measure_each_constraint_on_the_h023_route() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm13.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    let (mut wins, mut a00c, mut a0k6, mut all3, mut h023, mut h0ck) = (0, 0, 0, 0, 0, 0);
    let mut poor_all3 = 0usize;
    for seed in 600u64..=699 {
        let probe = Rc::new(RefCell::new(Probe::default()));
        let mut tap = Tap {
            inner: EpisodeEnv::new(cli_config(seed)),
            probe: Rc::clone(&probe),
        };
        let rollout = rollout_argmax(&mut tap, &policy, 12_000).expect("rollout");
        let p = probe.borrow();
        if rollout.won {
            wins += 1;
        }
        if p.saw_a00c {
            a00c += 1;
        }
        if p.saw_a0k6 {
            a0k6 += 1;
        }
        if p.held_all_three {
            all3 += 1;
            if !p.saw_a00c {
                poor_all3 += 1;
            }
        }
        if p.got_h023 {
            h023 += 1;
        }
        if p.got_h0ck {
            h0ck += 1;
        }
        println!(
            "seed {seed} won={} a00c_offered={} a0k6_offered={} all3_held={} h023={} h0ck={} maxwood={} gold={} wood={} all3_at=[{}]",
            rollout.won,
            p.saw_a00c,
            p.saw_a0k6,
            p.held_all_three,
            p.got_h023,
            p.got_h0ck,
            p.max_wood,
            tap.inner.state.gold,
            tap.inner.state.lumber,
            p.best_all3.clone().unwrap_or_default()
        );
    }
    println!(
        "SUMMARY wins={wins}/100 a00c_offered={a00c} a0k6_offered={a0k6} all3_held={all3} all3_without_a00c_offer={poor_all3} h023={h023} h0ck={h0ck}"
    );
}
