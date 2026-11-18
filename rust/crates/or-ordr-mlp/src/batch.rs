//! Host-side batching, softmax and sampling.
//!
//! A decision has a variable number of legal actions, so a batch of decisions is packed into one
//! padded `[batch, actions, W]` tensor with a `pad` mask. Padding never reaches the softmax: the
//! masked slots are filled with `-1e9` before `log_softmax`, so the padded rows carry probability
//! `~0` and contribute `~0` to the entropy sum.

use or_ordr_learn::{ActionId, FEATURE_WIDTH};

use crate::{net::state_summary, MlpError};

/// One decision kept for an update: the legal rows, the action that was taken, and what the
/// behaviour policy said about it.
#[derive(Debug, Clone, PartialEq)]
pub struct StepSample {
    /// One feature row per legal action, in the simulator's order.
    pub rows: Vec<Vec<f32>>,
    /// Index into `rows` of the action the behaviour policy took.
    pub chosen: usize,
    /// The token of that action (`"advance"`, `"fuse:A00D"`, ...), kept so an eval log or an
    /// action dump can print the run instead of only its indices.
    pub chosen_token: String,
    /// `log p(a|s)` under the behaviour policy at collection time.
    pub log_prob: f32,
    /// `V(s)` under the behaviour policy at collection time.
    pub value: f32,
    /// The episode's terminal map reward (`+1` clear, `-1` defeat), seen from this step. `γ = 1`, so
    /// every step of an episode carries the same terminal reward. No shaping term exists.
    pub episode_return: f64,
    /// Map round at this decision (`observation.round`), for the run log.
    pub round: u32,
    /// False when the episode was truncated by the step cap: a truncated episode has no map
    /// outcome, so it must not train (the linear lane excludes it for the same reason).
    pub usable: bool,
    /// True when the round clock, not the policy, played this step (the argmax stall guard in
    /// [`crate::ppo`]). Its token is a real step of the run, so an action log keeps it — but it is
    /// not a policy choice, so an action log marks it as filler exactly as the linear lane's BC
    /// labels do (`bc.rs` `labelled`). Always false in a sampled rollout: a forced step there would
    /// be a step the behaviour policy did not take, and PPO would be training on a lie.
    pub forced: bool,
}

impl StepSample {
    /// `A_t = R - V(s_t)`: PPO's advantage with a terminal-only reward and a learned baseline.
    pub fn advantage(&self) -> f32 {
        (self.episode_return as f32) - self.value
    }
}

/// The padded tensors an update consumes, in host `f32`.
#[derive(Debug, Clone, PartialEq)]
pub struct Payload {
    /// `[batch, actions, W]`, padded with zeros.
    pub rows: Vec<f32>,
    /// `[batch, actions]`, true where the slot is padding.
    pub pad: Vec<bool>,
    /// `[batch, W]` state summaries.
    pub state: Vec<f32>,
    /// `[batch]` index of the taken action.
    pub chosen: Vec<usize>,
    /// `[batch]` one-hot of `chosen`, `[batch, actions]` flattened — the gather substitute, so no
    /// integer tensor is needed on either backend.
    pub chosen_one_hot: Vec<f32>,
    /// `[batch]` behaviour log-probability.
    pub old_log_prob: Vec<f32>,
    /// `[batch]` advantage.
    pub advantage: Vec<f32>,
    /// `[batch]` value target (the terminal reward).
    pub returns: Vec<f32>,
    pub batch: usize,
    pub actions: usize,
    pub width: usize,
}

impl Payload {
    pub fn shape(&self) -> [usize; 3] {
        [self.batch, self.actions, self.width]
    }

    pub fn mean_advantage(&self) -> f64 {
        if self.advantage.is_empty() {
            return 0.0;
        }
        self.advantage
            .iter()
            .map(|value| f64::from(*value))
            .sum::<f64>()
            / self.advantage.len() as f64
    }
}

/// Pack the given samples into padded tensors.
pub fn build_payload(samples: &[&StepSample]) -> Result<Payload, MlpError> {
    if samples.is_empty() {
        return Err(MlpError::NoSamples(
            "the update batch holds no usable decision".to_owned(),
        ));
    }
    let batch = samples.len();
    let actions = samples
        .iter()
        .map(|sample| sample.rows.len())
        .max()
        .unwrap_or(0);
    if actions == 0 {
        return Err(MlpError::EmptyActions);
    }
    let mut rows = vec![0.0f32; batch * actions * FEATURE_WIDTH];
    let mut pad = vec![true; batch * actions];
    let mut state = Vec::with_capacity(batch * FEATURE_WIDTH);
    let mut chosen = Vec::with_capacity(batch);
    let mut one_hot = vec![0.0f32; batch * actions];
    let mut old_log_prob = Vec::with_capacity(batch);
    let mut advantage = Vec::with_capacity(batch);
    let mut returns = Vec::with_capacity(batch);

    for (index, sample) in samples.iter().enumerate() {
        if sample.rows.is_empty() {
            return Err(MlpError::EmptyActions);
        }
        if sample.chosen >= sample.rows.len() {
            return Err(MlpError::Config(format!(
                "sample {index} chose action {} of {} legal actions",
                sample.chosen,
                sample.rows.len()
            )));
        }
        for (offset, row) in sample.rows.iter().enumerate() {
            if row.len() != FEATURE_WIDTH {
                return Err(MlpError::FeatureWidth {
                    found: row.len(),
                    expected: FEATURE_WIDTH,
                });
            }
            let base = (index * actions + offset) * FEATURE_WIDTH;
            rows[base..base + FEATURE_WIDTH].copy_from_slice(row);
            pad[index * actions + offset] = false;
        }
        state.extend_from_slice(&state_summary(&sample.rows));
        chosen.push(sample.chosen);
        one_hot[index * actions + sample.chosen] = 1.0;
        old_log_prob.push(sample.log_prob);
        advantage.push(sample.advantage());
        returns.push(sample.episode_return as f32);
    }

    Ok(Payload {
        rows,
        pad,
        state,
        chosen,
        chosen_one_hot: one_hot,
        old_log_prob,
        advantage,
        returns,
        batch,
        actions,
        width: FEATURE_WIDTH,
    })
}

/// Softmax with the linear lane's uniform fallback: a non-finite or zero total yields the uniform
/// distribution instead of `NaN`.
pub fn softmax(logits: &[f32]) -> Vec<f32> {
    if logits.is_empty() {
        return Vec::new();
    }
    let maximum = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let exps: Vec<f32> = logits.iter().map(|logit| (logit - maximum).exp()).collect();
    let total: f32 = exps.iter().sum();
    if !total.is_finite() || total <= 0.0 {
        return vec![1.0 / logits.len() as f32; logits.len()];
    }
    exps.iter().map(|value| value / total).collect()
}

/// Cumulative-weight bisect on one uniform draw in `[0, 1)`, the same mapping `LinearSoftmaxPolicy`
/// uses, so a seeded stream replays identically here.
pub fn sample_index(probabilities: &[f32], uniform: f64) -> usize {
    if probabilities.is_empty() {
        return 0;
    }
    let total: f32 = probabilities.iter().sum();
    let target = (uniform.clamp(0.0, 1.0) as f32) * total;
    let mut cumulative = 0.0f32;
    for (index, probability) in probabilities.iter().enumerate() {
        cumulative += probability;
        if cumulative > target {
            return index;
        }
    }
    probabilities.len() - 1
}

/// Deterministic argmax; ties resolve to the first row, matching the linear lane's rule.
pub fn argmax(logits: &[f32]) -> usize {
    let mut best = 0;
    for (index, logit) in logits.iter().enumerate() {
        if *logit > logits[best] {
            best = index;
        }
    }
    best
}

/// The argmax over `logits` with an exact tie broken toward the action that plays a round.
///
/// `advance` is the map's round clock in action form (`or-ordr-core/src/env/mask.rs:23` keeps it
/// legal until the episode ends), and the legal list is priority-ordered with `noop` first
/// (`or-ordr-learn/src/linear.rs:1152` `prioritize`). A strict-greater scan therefore parks an
/// all-tied policy on `noop` forever: measured on the linear lane, that ended every episode at
/// `steps: 0`. The linear lane declares the same tie order (`reinforce.rs` `tie_rank`: `advance`,
/// then `fuse`, then the token's own name), so an untrained or exactly-tied policy still plays its
/// round instead of freezing at round 1.
///
/// Only the ordering of *tied* candidates changes: a strictly higher logit always wins, so this
/// cannot override a trained preference.
pub fn argmax_with_priority(logits: &[f32], legal: &[ActionId]) -> usize {
    argmax_with_priority_allowed(logits, legal, |_| true).unwrap_or(0)
}

/// [`argmax_with_priority`] over the legal actions `allowed` still permits.
///
/// `None` when `allowed` refuses every legal action. The argmax lane uses it for the free-action
/// guard (`or-ordr-learn/src/stall.rs`): once a token has been taken twice from the same state key
/// in one round, the policy's own next choice is replaced by its best remaining one, and a step the
/// guard took is marked `forced` by the caller because no log-probability measured it.
pub fn argmax_with_priority_allowed(
    logits: &[f32],
    legal: &[ActionId],
    allowed: impl Fn(&str) -> bool,
) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (index, logit) in logits.iter().enumerate() {
        if index >= legal.len() {
            break;
        }
        if !allowed(legal[index].as_str()) {
            continue;
        }
        let better = match best {
            None => true,
            Some(current) => {
                *logit > logits[current]
                    || (*logit == logits[current]
                        && tie_rank(&legal[index]) < tie_rank(&legal[current]))
            }
        };
        if better {
            best = Some(index);
        }
    }
    best
}

/// Tie order for equal logits, the linear lane's `tie_rank` (`or-ordr-learn/src/reinforce.rs`).
fn tie_rank(action: &ActionId) -> (u8, &str) {
    match action.as_str() {
        "advance" => (0, "advance"),
        "fuse" => (1, "fuse"),
        other => (2, other),
    }
}

/// `log p(a|s)`, floored so a zero-probability action cannot produce `-inf`.
pub fn log_prob_of(probabilities: &[f32], index: usize) -> f32 {
    probabilities
        .get(index)
        .copied()
        .unwrap_or(0.0)
        .max(1e-12)
        .ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn softmax_is_a_distribution_and_handles_a_degenerate_total() {
        let probabilities = softmax(&[1.0, 2.0, 3.0]);
        assert!((probabilities.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert!(probabilities[2] > probabilities[1] && probabilities[1] > probabilities[0]);
        let uniform = softmax(&[f32::NAN, f32::NAN]);
        assert_eq!(uniform, vec![0.5, 0.5]);
    }

    #[test]
    fn sampling_follows_the_uniform_draw() {
        let probabilities = [0.1f32, 0.2, 0.7];
        assert_eq!(sample_index(&probabilities, 0.0), 0);
        assert_eq!(sample_index(&probabilities, 0.15), 1);
        assert_eq!(sample_index(&probabilities, 0.99), 2);
        assert_eq!(sample_index(&probabilities, 1.0), 2);
    }

    #[test]
    fn the_payload_pads_a_ragged_batch_and_carries_the_advantage() {
        let two = StepSample {
            rows: vec![vec![1.0f32; FEATURE_WIDTH]; 2],
            chosen: 1,
            chosen_token: "hold".to_owned(),
            log_prob: -0.7,
            value: 0.25,
            episode_return: 1.0,
            round: 3,
            usable: true,
            forced: false,
        };
        let four = StepSample {
            rows: vec![vec![2.0f32; FEATURE_WIDTH]; 4],
            chosen: 0,
            chosen_token: "advance".to_owned(),
            log_prob: -1.4,
            value: -0.25,
            episode_return: -1.0,
            round: 9,
            usable: true,
            forced: false,
        };
        let payload = build_payload(&[&two, &four]).expect("payload");
        assert_eq!(payload.shape(), [2, 4, FEATURE_WIDTH]);
        assert_eq!(
            payload.pad.iter().filter(|padded| **padded).count(),
            2,
            "the two-action decision contributes two padding slots"
        );
        assert_eq!(
            payload.chosen_one_hot.iter().filter(|v| **v == 1.0).count(),
            2
        );
        assert!((payload.advantage[0] - 0.75).abs() < 1e-6);
        assert!((payload.advantage[1] + 0.75).abs() < 1e-6);
    }

    #[test]
    fn an_empty_batch_is_refused() {
        assert!(matches!(build_payload(&[]), Err(MlpError::NoSamples(_))));
    }
}
