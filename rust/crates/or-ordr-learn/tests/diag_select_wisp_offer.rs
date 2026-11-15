//! Which `select_wisp:*` tokens does the env actually offer, and do any name an A00C material?
//!
//! `linear.rs` gives each `select_wisp:<raw>` action one indicator feature per entry of
//! `tables.select_raws` (observed: h001..h009). An action outside that table still has its bare
//! `pick.is_some()` feature, but every raw indicator stays 0, so a policy cannot tell two such
//! choices apart. This measures whether the offered tokens ever name h00R/h019/h00S.

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy, Observation};
use or_ordr_learn::reinforce::rollout_argmax;
use or_ordr_learn::sim::{Sim, StepResult};
use std::cell::RefCell;
use std::collections::BTreeSet;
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

struct Tap {
    inner: EpisodeEnv,
    offered: Rc<RefCell<BTreeSet<String>>>,
    material_offered: Rc<RefCell<BTreeSet<String>>>,
}

impl Sim for Tap {
    fn observe(&mut self) -> Observation {
        Sim::observe(&mut self.inner)
    }
    fn legal_actions(&mut self) -> Vec<ActionId> {
        let legal = Sim::legal_actions(&mut self.inner);
        for action in &legal {
            let token = action.as_str();
            if let Some(raw) = token.strip_prefix("select_wisp:") {
                self.offered.borrow_mut().insert(raw.to_owned());
                if MATERIALS.contains(&raw) {
                    self.material_offered.borrow_mut().insert(raw.to_owned());
                }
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
fn report_offered_select_wisp_tokens() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm13.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    let all = Rc::new(RefCell::new(BTreeSet::new()));
    let mats = Rc::new(RefCell::new(BTreeSet::new()));
    for seed in 600u64..=619 {
        let inner = EpisodeEnv::new(normal_config(seed));
        let mut tap = Tap {
            inner,
            offered: Rc::clone(&all),
            material_offered: Rc::clone(&mats),
        };
        rollout_argmax(&mut tap, &policy, 12_000).expect("rollout");
    }
    println!("offered select_wisp raws: {:?}", all.borrow().iter().collect::<Vec<_>>());
    println!(
        "A00C materials among offered: {:?}",
        mats.borrow().iter().collect::<Vec<_>>()
    );
}
