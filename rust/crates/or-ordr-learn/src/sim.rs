//! The simulator interface the learner consumes.
//!
//! The learner is deliberately independent of the episode/environment internals: it sees only what
//! `observe()` exposes, the legal action list, and the reward/done returned by `step()`.
//!
//! # Why `observe()` is not 1,016 wide
//!
//! The 1,016-wide vector is **action-conditioned**: it contains `action:kind:*` one-hots, fuse
//! requirement slots, target unit state and so on. It cannot be read off an action-independent
//! observation. `observe()` therefore returns the typed [`Observation`] (contract section D), and
//! [`crate::linear::feature_vector`] turns `(observation, action)` into the 1,016 values with the
//! width pinned by test. The other three methods are exactly the agreed shape.
//!
//! [`BanditSim`] is the deterministic three-action simulator used to prove the learner's mechanics:
//! `advance` pays +1 and the other two actions pay 0. It is not a model of ORDR; it is the
//! smallest environment on which a wrong REINFORCE wiring is visible.

use serde::{Deserialize, Serialize};

use crate::linear::{ActionId, Observation};

/// Outcome of one simulator step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepResult {
    /// The environment's own reward. 0 until a terminal map outcome; no shaping term exists.
    pub reward: f64,
    pub done: bool,
    pub info: StepInfo,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepInfo {
    /// False when the environment refused the action; the learner records it and never replaces it.
    pub accepted: bool,
    /// Valid once `done`: the map clear.
    pub won: bool,
    /// Valid once `done`: the map defeat.
    pub lost: bool,
}

/// The simulator the learner drives. Implemented by the real environment lane and by the test mock.
///
/// `observe` and `legal_actions` take `&mut self` because the oracle assigns unit ids lazily at
/// `mask()` time (`env._ensure_ids`); the environment therefore needs interior state during a read.
pub trait Sim {
    /// Current observation (contract section D).
    fn observe(&mut self) -> Observation;
    /// Legal actions for the current observation, in the environment's own order.
    fn legal_actions(&mut self) -> Vec<ActionId>;
    /// Apply one action.
    fn step(&mut self, action: ActionId) -> StepResult;
    /// Restart on a seed.
    fn reset(&mut self, seed: u64);
}

/// Deterministic 64-bit xorshift, so a seeded learner replays identically on every platform.
#[derive(Debug, Clone)]
pub struct Lcg(u64);

impl Lcg {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniform in `[0, 1)`.
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Three-armed bandit: `advance` pays +1, `noop` and `buy_supply` pay 0. One decision per episode.
#[derive(Debug, Clone)]
pub struct BanditSim {
    observation: Observation,
    legal: Vec<ActionId>,
    optimal: usize,
}

impl Default for BanditSim {
    fn default() -> Self {
        Self::new()
    }
}

impl BanditSim {
    pub fn new() -> Self {
        Self {
            observation: Observation::default(),
            legal: vec![
                ActionId::from("noop"),
                ActionId::from("advance"),
                ActionId::from("buy_supply"),
            ],
            optimal: 1,
        }
    }

    /// Index of the reward-paying action in `legal_actions()`.
    pub fn optimal(&self) -> usize {
        self.optimal
    }

    pub fn action_name(&self, index: usize) -> &str {
        self.legal[index].as_str()
    }
}

impl Sim for BanditSim {
    fn observe(&mut self) -> Observation {
        self.observation.clone()
    }

    fn legal_actions(&mut self) -> Vec<ActionId> {
        self.legal.clone()
    }

    fn step(&mut self, action: ActionId) -> StepResult {
        let won = action == self.legal[self.optimal];
        StepResult {
            reward: if won { 1.0 } else { 0.0 },
            done: true,
            info: StepInfo {
                accepted: true,
                won,
                lost: false,
            },
        }
    }

    fn reset(&mut self, _seed: u64) {
        // The observation never changes: one decision per episode.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linear::{feature_vector, LinearSoftmaxPolicy};
    use crate::reinforce::{reinforce_batch, rollout, ReinforceConfig};

    #[test]
    fn the_bandit_learner_converges_to_the_right_action() {
        let mut policy = LinearSoftmaxPolicy::new();
        let mut sim = BanditSim::new();
        let mut rng = Lcg::new(0x9e37_79b9_7f4a_7c15);
        let config = ReinforceConfig::default();
        let mut converged_at = None;

        for pass in 1..=600 {
            let mut batch = Vec::with_capacity(3);
            for _ in 0..3 {
                sim.reset(0);
                let mut uniform = || rng.next_f64();
                let episode = rollout(&mut sim, &policy, &mut uniform, 8).expect("rollout");
                assert_eq!(episode.steps, 1, "the bandit is a one-step episode");
                batch.push(episode.trace);
            }
            reinforce_batch(&mut policy, &batch, &config).expect("update");

            let phis: Vec<Vec<f64>> = sim
                .legal_actions()
                .iter()
                .map(|action| feature_vector(&sim.observe(), action).to_vec())
                .collect();
            let (_, probabilities) = policy.probabilities(&phis).expect("softmax");
            let best = policy.act_argmax(&phis).expect("argmax");
            if best == sim.optimal() && probabilities[sim.optimal()] > 0.9 {
                converged_at = Some(pass);
                break;
            }
        }

        let pass = converged_at.expect("REINFORCE must solve a 3-armed bandit");
        println!("bandit converged after {pass} passes (3 episodes each)");
        assert!(pass <= 600, "converged after {pass} passes");
        // Pin the observed count so a scaling regression that slows learning fails loudly.
        assert!(pass < 100, "converged after {pass} passes");
    }

    #[test]
    fn a_learner_that_cannot_sample_legal_actions_is_refused() {
        struct EmptySim;

        impl Sim for EmptySim {
            fn observe(&mut self) -> Observation {
                Observation::default()
            }

            fn legal_actions(&mut self) -> Vec<ActionId> {
                Vec::new()
            }

            fn step(&mut self, _action: ActionId) -> StepResult {
                unreachable!("no legal action exists")
            }

            fn reset(&mut self, _seed: u64) {}
        }

        let mut sim = EmptySim;
        let policy = LinearSoftmaxPolicy::new();
        let mut uniform = || 0.5;
        assert_eq!(
            rollout(&mut sim, &policy, &mut uniform, 4).unwrap_err(),
            crate::LearnError::EmptyActions
        );
    }

    #[test]
    fn the_rng_is_deterministic_and_in_range() {
        let mut first = Lcg::new(42);
        let mut second = Lcg::new(42);
        for _ in 0..100 {
            let value = first.next_f64();
            assert_eq!(value, second.next_f64());
            assert!((0.0..1.0).contains(&value));
        }
    }
}
