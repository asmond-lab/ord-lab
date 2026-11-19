//! Host-side batching, softmax and sampling.
//!
//! A decision has a variable number of legal actions, so a batch of decisions is packed into one
//! padded `[batch, actions, W]` tensor with a `pad` mask. Padding never reaches the softmax: the
//! masked slots are filled with `-1e9` before `log_softmax`, so the padded rows carry probability
//! `~0` and contribute `~0` to the entropy sum.
//!
//! Padding is therefore free of *meaning* but not of *cost*: the payload is
//! `batch × max(actions) × 1,043` floats, and a batch whose decisions have very different legal-set
//! sizes carries rows nothing reads. [`minibatch_chunks`] is what keeps that number near the rows the
//! batch actually uses.

use std::ops::Range;

use or_ordr_learn::{
    feature_vector_with_state, ActionId, Lcg, Observation, StateFeatures, FEATURE_WIDTH,
};

use crate::MlpError;

/// One decision's legal rows, compressed.
///
/// Every action's row is the state pass plus that action's own slots: `linear.rs` `fill` is called
/// twice per decision, once with `ACTION_PASS = false` (the template) and once per action with
/// `ACTION_PASS = true`, and the two passes write *disjoint* slot sets, so `row = template + the
/// action's non-zero slots` exactly.
///
/// So a decision keeps `FEATURE_WIDTH` floats once plus each action's handful of overrides, instead
/// of `actions × FEATURE_WIDTH` floats as a `Vec<Vec<f32>>`. On the shape that hurt — a 6,000-step
/// episode whose late rounds offer ~60 actions of ~40 non-zero slots each — one decision used to hold
/// ~250 KB of heap in 60+ separate blocks; it now holds ~5 KB in one template and one slot list. The
/// `폭 32` abort on the after-fix eval was that heap, not the map.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FeatureRows {
    /// The state pass every row starts from, `FEATURE_WIDTH` wide.
    state: Vec<f32>,
    /// Per action: `(start, len)` into `slots`.
    spans: Vec<(u32, u32)>,
    /// `(slot, value)` overrides: the slots this action's row does not share with the template.
    slots: Vec<(u16, f32)>,
}

impl FeatureRows {
    /// A decision whose rows all start from `template` (the state pass).
    pub fn from_template(template: Vec<f32>) -> Result<Self, MlpError> {
        if template.len() != FEATURE_WIDTH {
            return Err(MlpError::FeatureWidth {
                found: template.len(),
                expected: FEATURE_WIDTH,
            });
        }
        Ok(Self {
            state: template,
            spans: Vec::new(),
            slots: Vec::new(),
        })
    }

    /// Keep one more action's row: only the slots it sets beyond the template are stored.
    ///
    /// A row that changes a slot the template already fills is refused: the compressed form holds
    /// one state pass and the action slots that override it, and the two passes are disjoint by
    /// construction. Silently accepting it would score a different vector than the one measured.
    pub fn push_row(&mut self, row: &[f32]) -> Result<(), MlpError> {
        if row.len() != FEATURE_WIDTH {
            return Err(MlpError::FeatureWidth {
                found: row.len(),
                expected: FEATURE_WIDTH,
            });
        }
        let start = self.slots.len() as u32;
        for (slot, value) in row.iter().enumerate() {
            let template = self.state[slot];
            if *value == template {
                continue;
            }
            if template != 0.0 {
                return Err(MlpError::Config(format!(
                    "an action row overwrites shared state slot {slot} ({template} -> {value}): a \
                     decision keeps one state pass and only the action slots it overrides"
                )));
            }
            self.slots.push((slot as u16, *value));
        }
        self.spans.push((start, self.slots.len() as u32 - start));
        Ok(())
    }

    /// Rows that share nothing (tests, diagnostics, hand-built fixtures): every non-zero slot of
    /// every row is stored against a zero template.
    pub fn from_rows(rows: &[Vec<f32>]) -> Result<Self, MlpError> {
        let mut features = Self::from_template(vec![0.0; FEATURE_WIDTH])?;
        for row in rows {
            features.push_row(row)?;
        }
        Ok(features)
    }

    pub fn len(&self) -> usize {
        self.spans.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// The shared width (`FEATURE_WIDTH`).
    pub fn width(&self) -> usize {
        self.state.len()
    }

    /// The state pass every row starts from.
    pub fn template(&self) -> &[f32] {
        &self.state
    }

    /// One action's `(slot, value)` overrides.
    pub fn overrides(&self, index: usize) -> &[(u16, f32)] {
        let (start, len) = self.spans[index];
        &self.slots[start as usize..(start + len) as usize]
    }

    /// One action's full row, written into `out` (`FEATURE_WIDTH` wide).
    pub fn row_into(&self, index: usize, out: &mut [f32]) {
        out.copy_from_slice(&self.state);
        for (slot, value) in self.overrides(index) {
            out[*slot as usize] = *value;
        }
    }

    /// The value head's state input: the mean of the rows (`net::state_summary`), from the template
    /// and the overrides rather than from `actions × FEATURE_WIDTH` floats.
    ///
    /// `mean_a (template + override_a) = template + mean_a override_a`, so only the overrides are
    /// summed. A decision with no actions yields the template itself.
    pub fn mean_into(&self, out: &mut [f32]) {
        if self.spans.is_empty() {
            out.copy_from_slice(&self.state);
            return;
        }
        out.fill(0.0);
        for (slot, value) in &self.slots {
            out[*slot as usize] += *value;
        }
        let actions = self.spans.len() as f32;
        for (slot, template) in out.iter_mut().zip(&self.state) {
            *slot = template + *slot / actions;
        }
    }

    /// Heap bytes this decision holds: the number the compression is measured in.
    pub fn heap_bytes(&self) -> usize {
        self.state.len() * std::mem::size_of::<f32>()
            + self.spans.len() * std::mem::size_of::<(u32, u32)>()
            + self.slots.len() * std::mem::size_of::<(u16, f32)>()
    }
}

/// The compressed rows of one decision: the state pass once, then one row per legal action.
pub fn decision_features(
    state: &StateFeatures,
    observation: &Observation,
    legal: &[ActionId],
) -> Result<FeatureRows, MlpError> {
    let template: Vec<f32> = state
        .template()
        .iter()
        .map(|value| *value as f32)
        .collect();
    let mut features = FeatureRows::from_template(template)?;
    // The same buffer for every action: `StateFeatures::vector` returns its row on the stack, so no
    // action costs a heap block.
    let mut row = [0.0f32; FEATURE_WIDTH];
    for action in legal {
        let values = feature_vector_with_state(state, observation, action);
        for (slot, value) in row.iter_mut().zip(values.iter()) {
            *slot = *value as f32;
        }
        features.push_row(&row)?;
    }
    Ok(features)
}

/// One decision kept for an update: the legal rows, the action that was taken, and what the
/// behaviour policy said about it.
#[derive(Debug, Clone, PartialEq)]
pub struct StepSample {
    /// The decision's legal rows, compressed ([`FeatureRows`]): the state pass once and each
    /// action's overrides. This is what an update re-scores under the new weights.
    pub features: FeatureRows,
    /// Index into `features` of the action the behaviour policy took.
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
        .map(|sample| sample.features.len())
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
    // One buffer for every sample's state summary: the mean is written here and copied out.
    let mut mean = vec![0.0f32; FEATURE_WIDTH];

    for (index, sample) in samples.iter().enumerate() {
        let legal = sample.features.len();
        if legal == 0 {
            return Err(MlpError::EmptyActions);
        }
        if sample.chosen >= legal {
            return Err(MlpError::Config(format!(
                "sample {index} chose action {} of {} legal actions",
                sample.chosen, legal
            )));
        }
        // The compressed decision is expanded here, once per update: the template is one memcpy per
        // action and the overrides are a handful of writes, so the padding rows stay the only
        // zero-filled work this function does.
        for action in 0..legal {
            let base = (index * actions + action) * FEATURE_WIDTH;
            let block = &mut rows[base..base + FEATURE_WIDTH];
            block.copy_from_slice(sample.features.template());
            for (slot, value) in sample.features.overrides(action) {
                block[*slot as usize] = *value;
            }
            pad[index * actions + action] = false;
        }
        sample.features.mean_into(&mut mean);
        state.extend_from_slice(&mean);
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

/// Cut a sample order into minibatches of decisions with similar legal-set sizes, and return their
/// ranges over `order` in a shuffled sequence.
///
/// [`build_payload`] pads every decision in its batch to the widest legal set in that batch, so a
/// minibatch built from a random subset pays `max(actions) / mean(actions)` rows for its work. On the
/// ORDR map that spread is wide — the shop phase, a big army's move list and a quiet round do not
/// offer the same number of legal actions — and nothing reads the difference: the padding is masked
/// out of the softmax, so it changes what an update *costs*, not what it optimises.
///
/// The order the caller shuffles is kept *inside* each bucket (the sort is stable), and the chunk
/// sequence is shuffled as well, so (a) two epochs over one batch do not see the same minibatches,
/// and (b) an update does not always start with the shortest legal sets. The only imprecision left is
/// one chunk boundary per bucket, where two neighbouring sizes meet.
///
/// `action_count(index)` is the legal-set size of the sample at `index`; the caller owns the samples
/// and so is the one that can answer it.
pub fn minibatch_chunks(
    order: &mut [usize],
    minibatch: usize,
    action_count: impl Fn(usize) -> usize,
    rng: &mut Lcg,
) -> Vec<Range<usize>> {
    if order.is_empty() || minibatch == 0 {
        return Vec::new();
    }
    order.sort_by_key(|index| action_count(*index));
    let mut chunks: Vec<Range<usize>> = (0..order.len())
        .step_by(minibatch)
        .map(|start| start..(start + minibatch).min(order.len()))
        .collect();
    for index in (1..chunks.len()).rev() {
        let pick = (rng.next_u64() % (index as u64 + 1)) as usize;
        chunks.swap(index, pick);
    }
    chunks
}

/// Softmax with the linear lane's uniform fallback: a non-finite or zero total yields the uniform
/// distribution instead of `NaN`.
pub fn softmax(logits: &[f32]) -> Vec<f32> {
    let mut probabilities = Vec::new();
    softmax_into(logits, &mut probabilities);
    probabilities
}

/// [`softmax`] into a caller's buffer, so a rollout does not allocate one `Vec` per decision.
pub fn softmax_into(logits: &[f32], out: &mut Vec<f32>) {
    out.clear();
    if logits.is_empty() {
        return;
    }
    let maximum = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut total = 0.0f32;
    out.reserve(logits.len());
    for logit in logits {
        let weight = (logit - maximum).exp();
        total += weight;
        out.push(weight);
    }
    if !total.is_finite() || total <= 0.0 {
        out.clear();
        out.resize(logits.len(), 1.0 / logits.len() as f32);
        return;
    }
    for value in out.iter_mut() {
        *value /= total;
    }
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

    fn sample(rows: &[Vec<f32>], chosen: usize, episode_return: f64) -> StepSample {
        StepSample {
            features: FeatureRows::from_rows(rows).expect("features"),
            chosen,
            chosen_token: "advance".to_owned(),
            log_prob: -0.7,
            value: 0.25,
            episode_return,
            round: 3,
            usable: true,
            forced: false,
        }
    }

    #[test]
    fn softmax_is_a_distribution_and_handles_a_degenerate_total() {
        let probabilities = softmax(&[1.0, 2.0, 3.0]);
        assert!((probabilities.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert!(probabilities[2] > probabilities[1] && probabilities[1] > probabilities[0]);
        let uniform = softmax(&[f32::NAN, f32::NAN]);
        assert_eq!(uniform, vec![0.5, 0.5]);
    }

    /// The compressed form has to rebuild the exact rows it was given: an update re-scores them, so
    /// a slot that came back one bit different would be a different decision.
    #[test]
    fn the_compressed_rows_rebuild_every_row_exactly() {
        let mut template = vec![0.0f32; FEATURE_WIDTH];
        template[0] = 0.5;
        template[7] = -2.25;
        let mut first = template.clone();
        first[1016] = 3.0;
        let mut second = template.clone();
        second[1016] = 3.0;
        second[1020] = 1.0;
        let mut third = template.clone();
        third[9] = 0.125;
        let mut features = FeatureRows::from_template(template.clone()).expect("template");
        for row in [&first, &second, &third] {
            features.push_row(row).expect("row");
        }
        assert_eq!(features.len(), 3);
        let mut rebuilt = vec![0.0f32; FEATURE_WIDTH];
        for (index, expected) in [first, second, third].iter().enumerate() {
            features.row_into(index, &mut rebuilt);
            assert_eq!(&rebuilt, expected, "row {index} must rebuild bit for bit");
        }
        // The shared state pass is stored once, so a decision is a few KB and not `actions × W`.
        let flat = 3 * FEATURE_WIDTH * std::mem::size_of::<f32>();
        assert!(
            features.heap_bytes() < flat / 2,
            "{} bytes against {} uncompressed",
            features.heap_bytes(),
            flat
        );
    }

    /// The mean over the rows is the value head's state input; it has to survive the compression.
    #[test]
    fn the_mean_of_the_compressed_rows_matches_the_row_mean() {
        let mut template = vec![0.0f32; FEATURE_WIDTH];
        template[1] = 2.0;
        template[2] = 4.0;
        let mut a = template.clone();
        a[1016] = 2.0;
        let mut b = template.clone();
        b[1016] = 6.0;
        b[1020] = -1.0;
        let rows = vec![a, b];
        let features = FeatureRows::from_rows(&rows).expect("features");
        let mut mean = vec![0.0f32; FEATURE_WIDTH];
        features.mean_into(&mut mean);
        let expected = crate::net::state_summary(&rows);
        for (slot, (found, wanted)) in mean.iter().zip(expected.iter()).enumerate() {
            assert!(
                (found - wanted).abs() < 1e-6,
                "slot {slot}: {found} vs {wanted}"
            );
        }
    }

    /// A row that rewrites a slot the state pass owns is refused rather than scored as something
    /// else: the compressed form cannot represent it.
    #[test]
    fn a_row_that_overwrites_the_shared_state_pass_is_refused() {
        let mut template = vec![0.0f32; FEATURE_WIDTH];
        template[3] = 1.0;
        let mut features = FeatureRows::from_template(template).expect("template");
        let mut row = vec![0.0f32; FEATURE_WIDTH];
        row[3] = 2.0;
        assert!(matches!(features.push_row(&row), Err(MlpError::Config(_))));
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
        let two = sample(&vec![vec![1.0f32; FEATURE_WIDTH]; 2], 1, 1.0);
        let mut four = sample(&vec![vec![2.0f32; FEATURE_WIDTH]; 4], 0, -1.0);
        four.value = -0.25;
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
        // The state summary of a decision of constant rows is that constant row.
        assert!((payload.state[0] - 1.0).abs() < 1e-6);
        assert!((payload.state[FEATURE_WIDTH] - 2.0).abs() < 1e-6);
    }

    #[test]
    fn an_empty_batch_is_refused() {
        assert!(matches!(build_payload(&[]), Err(MlpError::NoSamples(_))));
    }

    /// What the padding costs a batch, in rows: `batch × max(actions)` against the rows that are
    /// real. This is the number [`minibatch_chunks`] exists to bring down, and the split it returns
    /// has to remain a partition (every sample exactly once).
    fn padded_rows(counts: &[usize], batches: &[std::ops::Range<usize>], order: &[usize]) -> usize {
        batches
            .iter()
            .map(|range| {
                let widest = order[range.clone()]
                    .iter()
                    .map(|index| counts[*index])
                    .max()
                    .unwrap_or(0);
                range.len() * widest
            })
            .sum()
    }

    #[test]
    fn bucket_chunks_are_a_partition_that_pads_less_than_a_random_split() {
        // Three populations an order of magnitude apart, interleaved: exactly the shape a random
        // minibatch pays for, and four samples of each so a bucket fills whole minibatches.
        let counts: Vec<usize> = vec![6, 60, 300, 6, 60, 300, 6, 60, 300, 6, 60, 300];
        let mut order: Vec<usize> = (0..counts.len()).collect();
        let mut rng = Lcg::new(11);
        let chunks = minibatch_chunks(&mut order, 4, |index| counts[index], &mut rng);

        let mut seen = vec![0usize; counts.len()];
        for range in &chunks {
            for index in &order[range.clone()] {
                seen[*index] += 1;
            }
        }
        assert!(
            seen.iter().all(|count| *count == 1),
            "every sample lands in exactly one minibatch: {seen:?}"
        );
        assert_eq!(chunks.len(), 3, "twelve decisions in minibatches of four");

        let bucketed = padded_rows(&counts, &chunks, &order);
        let real: usize = counts.iter().sum();
        let random: Vec<std::ops::Range<usize>> = (0..counts.len())
            .step_by(4)
            .map(|start| start..(start + 4).min(counts.len()))
            .collect();
        let interleaved: Vec<usize> = (0..counts.len()).collect();
        let random_rows = padded_rows(&counts, &random, &interleaved);
        assert_eq!(
            bucketed, real,
            "each minibatch holds one size, so it pads nothing at all"
        );
        assert_eq!(random_rows, 3_600, "every interleaved batch pads to 300 rows");
        assert!(
            bucketed * 3 < random_rows * 2,
            "bucketing has to beat the interleaved split by more than a third: {bucketed} vs {random_rows}"
        );
    }

    #[test]
    fn a_minibatch_larger_than_the_batch_is_one_chunk() {
        let mut order: Vec<usize> = (0..3).collect();
        let mut rng = Lcg::new(7);
        let chunks = minibatch_chunks(&mut order, 64, |index| index, &mut rng);
        assert_eq!(chunks, vec![0..3]);
        assert!(minibatch_chunks(&mut order, 0, |index| index, &mut rng).is_empty());
        assert!(minibatch_chunks(&mut [], 4, |index| index, &mut rng).is_empty());
    }
}
