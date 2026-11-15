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

struct Tap {
    inner: EpisodeEnv,
    last_wood: i32,
    last_round: u32,
    events: Rc<RefCell<Vec<String>>>,
    ever_h0ck: Rc<RefCell<bool>>,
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
        let wood_before = self.last_wood;
        let round_before = self.last_round;
        let result = Sim::step(&mut self.inner, action);
        self.last_wood = self.inner.state.lumber;
        self.last_round = self.inner.state.round;
        if self.inner.state.army.units.iter().any(|u| u.raw == "h0CK") {
            *self.ever_h0ck.borrow_mut() = true;
        }
        if token.contains("A0K6") || token.contains("A00C") {
            self.events.borrow_mut().push(format!(
                "round {round_before} wood_before={wood_before} token={token} accepted={} wood_after={}",
                result.info.accepted, self.last_wood
            ));
        }
        result
    }
    fn reset(&mut self, seed: u64) {
        Sim::reset(&mut self.inner, seed);
        self.last_wood = self.inner.state.lumber;
        self.last_round = self.inner.state.round;
    }
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn repeat_the_cli_measurement_and_capture_the_h0ck_route() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm13.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    let mut wins = 0usize;
    let mut with_h0ck = 0usize;
    let mut h0ck_wins = 0usize;
    for seed in 600u64..=699 {
        let events = Rc::new(RefCell::new(Vec::new()));
        let ever_h0ck = Rc::new(RefCell::new(false));
        let inner = EpisodeEnv::new(cli_config(seed));
        let mut tap = Tap {
            inner,
            last_wood: 0,
            last_round: 0,
            events: Rc::clone(&events),
            ever_h0ck: Rc::clone(&ever_h0ck),
        };
        let rollout = rollout_argmax(&mut tap, &policy, 12_000).expect("rollout");
        let got = *ever_h0ck.borrow();
        if rollout.won {
            wins += 1;
        }
        if got {
            with_h0ck += 1;
        }
        if got && rollout.won {
            h0ck_wins += 1;
        }
        println!(
            "seed {seed} won={} lost={} steps={} rounds={} h0ck={} events={:?}",
            rollout.won,
            rollout.lost,
            rollout.steps,
            tap.inner.state.round,
            got,
            *events.borrow()
        );
    }
    println!("SUMMARY wins={wins}/100 with_h0ck={with_h0ck} h0ck_wins={h0ck_wins}");
}
