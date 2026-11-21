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

use or_ordr_learn::{ActionId, Lcg, Observation, StateFeatures, FEATURE_WIDTH};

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

    /// Keep one action's row from an `f64` action-pass buffer whose state-pass slots are zero:
    /// every `act!(...)` slot is overwritten on each `StateFeatures::fill_action` call while every
    /// `state!(...)` slot stays at `0.0`, so only non-zero action overrides need to be recorded.
    fn push_action_pass(&mut self, action_buf: &[f64; FEATURE_WIDTH]) -> Result<(), MlpError> {
        let start = self.slots.len() as u32;
        for (slot, &val_f64) in action_buf.iter().enumerate() {
            let value = val_f64 as f32;
            if value == 0.0 {
                continue;
            }
            let template = self.state[slot];
            if template != 0.0 {
                return Err(MlpError::Config(format!(
                    "an action row overwrites shared state slot {slot} ({template} -> {value}): a \
                     decision keeps one state pass and only the action slots it overrides"
                )));
            }
            self.slots.push((slot as u16, value));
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

    /// All `(slot, value)` overrides across every legal action in this decision.
    pub fn all_overrides(&self) -> &[(u16, f32)] {
        &self.slots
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

    /// Return a new [`FeatureRows`] containing only the action rows at `indices`, in order.
    ///
    /// Preserves the shared state template and each selected action's exact override slots.
    pub fn select_rows(&self, indices: &[usize]) -> Self {
        let mut spans = Vec::with_capacity(indices.len());
        let total_overrides: usize = indices.iter().map(|&idx| self.overrides(idx).len()).sum();
        let mut slots = Vec::with_capacity(total_overrides);
        for &idx in indices {
            let overrides = self.overrides(idx);
            let start = slots.len() as u32;
            slots.extend_from_slice(overrides);
            spans.push((start, overrides.len() as u32));
        }
        Self {
            state: self.state.clone(),
            spans,
            slots,
        }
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
    features.spans.reserve(legal.len());
    // `StateFeatures::fill_action` overwrites every `act!(...)` slot and leaves every `state!(...)`
    // slot untouched, so a single zero-initialised buffer serves every legal action with zero
    // per-action template copies.
    let mut action_buf = [0.0f64; FEATURE_WIDTH];
    for action in legal {
        state.fill_action(observation, action.as_str(), &mut action_buf);
        features.push_action_pass(&action_buf)?;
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
    /// The episode's terminal map reward (`+1` clear, and a defeat paid by its depth: `-1` at
    /// round 0 rising to `-0.2` at round 66 — `or_ordr_mlp::ppo::defeat_reward`), seen from this
    /// step. `γ = 1`, so every step of an episode carries the same terminal return. It is still one
    /// scalar per episode and no step is paid anything: there is no shaping term.
    pub episode_return: f64,
    /// How many decisions the whole episode took, which is the weight this decision carries in an
    /// update ([`Payload::weights`]): one episode is one observation of the map's win/loss, however
    /// many decisions it spent getting there. `0` on a sample that was never part of a rolled-out
    /// episode (a hand-built fixture) and on a forced step.
    pub episode_decisions: u32,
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
    /// Optional GAE advantage computed over the episode (`crate::ppo::compute_gae`). When `None`,
    /// [`StepSample::advantage`] falls back to Monte Carlo `episode_return - value`.
    pub gae_advantage: Option<f32>,
}

impl StepSample {
    /// Advantage for PPO: the GAE advantage when populated, otherwise Monte Carlo `R - V(s_t)`.
    pub fn advantage(&self) -> f32 {
        self.gae_advantage
            .unwrap_or_else(|| (self.episode_return as f32) - self.value)
    }
}

/// One soft-labelled decision for Replay-DAgger behaviour cloning.
///
/// `targets` holds `(action_index, probability)` pairs indexing into `features`.
#[derive(Debug, Clone, PartialEq)]
pub struct SoftBcSample {
    pub features: FeatureRows,
    pub targets: Vec<(usize, f32)>,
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
    /// `[batch]` how much each decision counts in the policy loss: `1 / episode_decisions`, scaled so
    /// the batch's mean weight is exactly `1.0`.
    ///
    /// The loss averages over decisions, and a decision's advantage is its *episode's* terminal
    /// outcome, so without this an episode would be weighted by its length: measured on the easy/off
    /// lane, one update held episodes of 749 and 6,000 decisions, and the long ones are the losses.
    /// The linear lane normalises the same way for the same reason (`reinforce.rs`'s per-episode
    /// `1 / steps_i`, "keeps a 200-step episode from producing a gradient ~200x larger than a
    /// one-step one"). Scaling the batch to mean `1.0` keeps the surrogate on the scale of the plain
    /// mean, so `lr`, `target_kl` and the reported losses mean what they meant before.
    pub weights: Vec<f32>,
    pub batch: usize,
    pub actions: usize,
    pub width: usize,
    /// True when populated by [`build_factored_payload_into`] or [`build_factored_soft_payload_into`].
    pub is_factored: bool,
    /// `[batch, W]` state templates (`template_b`) when `is_factored` is true.
    pub templates: Vec<f32>,
    /// Sorted distinct override column indices `0..W` active in this minibatch (`K = len()`).
    pub active_cols: Vec<i32>,
    /// `[batch * actions, K]` compact action overrides when `is_factored` is true.
    pub overrides: Vec<f32>,
    col_remap: Vec<u16>,
}

impl Payload {
    /// A payload with no buffers.
    ///
    /// The host-side tensors are the largest thing an update allocates, and an update builds one
    /// payload per minibatch (per epoch): on a 64-decision minibatch of ~40 legal actions that is
    /// `64 × 40 × 1,043 × 4 B ≈ 10.7 MB` of fresh heap, twice per optimizer step once the boolean
    /// mask and the one-hot are counted. Keeping one `Payload` for the whole update and giving it
    /// each minibatch's shape ([`Payload::prepare`], [`build_payload_into`]) allocates that block once
    /// instead of `epochs × minibatches` times.
    pub fn empty() -> Self {
        Self {
            rows: Vec::new(),
            pad: Vec::new(),
            state: Vec::new(),
            chosen: Vec::new(),
            chosen_one_hot: Vec::new(),
            old_log_prob: Vec::new(),
            advantage: Vec::new(),
            returns: Vec::new(),
            weights: Vec::new(),
            batch: 0,
            actions: 0,
            width: FEATURE_WIDTH,
            is_factored: false,
            templates: Vec::new(),
            active_cols: Vec::new(),
            overrides: Vec::new(),
            col_remap: Vec::new(),
        }
    }

    /// Give this payload the `[batch, actions, W]` shape it needs, keeping the heap it already owns.
    ///
    /// The lengths are cut or extended to what the shape calls for and the capacity stays, so a
    /// minibatch whose shape fits the capacity never reaches the allocator. A growing length writes
    /// zeroes into the new tail; a shrinking one writes nothing.
    ///
    /// `rows` and `state` are **not** zeroed as a whole, because the only writer of them
    /// ([`build_payload_into`]) writes every slot it shapes: each decision's legal rows in full, its
    /// padding rows with an explicit zero, and its state summary with a full overwrite. A caller that
    /// shapes a payload by hand has to do the same — the guarantee [`build_payload`] gives is that
    /// every field equals a fresh allocation, and it holds because of the fill, not because of a
    /// memset here. `pad` and `chosen_one_hot` *are* cleared, since their stale entries are exactly
    /// the ones the fill relies on being reset.
    pub fn prepare(&mut self, batch: usize, actions: usize) -> Result<(), MlpError> {
        let slots = batch.checked_mul(actions).ok_or_else(|| {
            MlpError::Config(format!("a {batch}×{actions} payload overflows usize"))
        })?;
        let values = slots.checked_mul(FEATURE_WIDTH).ok_or_else(|| {
            MlpError::Config(format!(
                "a {batch}×{actions} payload of width {FEATURE_WIDTH} overflows usize"
            ))
        })?;
        let states = batch.checked_mul(FEATURE_WIDTH).ok_or_else(|| {
            MlpError::Config(format!(
                "a {batch}-decision payload of width {FEATURE_WIDTH} overflows usize"
            ))
        })?;
        // `truncate`/`resize` and not `clear` + `resize`: the latter writes the whole buffer back to
        // zero every minibatch, which is the cost this type exists to avoid.
        fit(&mut self.rows, values, 0.0);
        fit(&mut self.state, states, 0.0);
        self.pad.clear();
        self.pad.resize(slots, true);
        self.chosen.clear();
        self.chosen_one_hot.clear();
        self.chosen_one_hot.resize(slots, 0.0);
        self.old_log_prob.clear();
        self.advantage.clear();
        self.returns.clear();
        self.weights.clear();
        self.batch = batch;
        self.actions = actions;
        self.width = FEATURE_WIDTH;
        self.is_factored = false;
        self.templates.clear();
        self.active_cols.clear();
        self.overrides.clear();
        self.col_remap.clear();
        Ok(())
    }

    pub fn prepare_factored(
        &mut self,
        batch: usize,
        actions: usize,
        active_k: usize,
    ) -> Result<(), MlpError> {
        let slots = batch.checked_mul(actions).ok_or_else(|| {
            MlpError::Config(format!("a {batch}×{actions} payload overflows usize"))
        })?;
        let states = batch.checked_mul(FEATURE_WIDTH).ok_or_else(|| {
            MlpError::Config(format!(
                "a {batch}-decision payload of width {FEATURE_WIDTH} overflows usize"
            ))
        })?;
        let ov_len = slots.checked_mul(active_k).ok_or_else(|| {
            MlpError::Config(format!(
                "a {batch}×{actions}×{active_k} factored payload overflows usize"
            ))
        })?;
        self.rows.clear();
        fit(&mut self.templates, states, 0.0);
        fit(&mut self.state, states, 0.0);
        self.overrides.clear();
        self.overrides.resize(ov_len, 0.0);
        self.pad.clear();
        self.pad.resize(slots, true);
        self.chosen.clear();
        self.chosen_one_hot.clear();
        self.chosen_one_hot.resize(slots, 0.0);
        self.old_log_prob.clear();
        self.advantage.clear();
        self.returns.clear();
        self.weights.clear();
        self.batch = batch;
        self.actions = actions;
        self.width = FEATURE_WIDTH;
        self.is_factored = true;
        Ok(())
    }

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
///
/// The allocating form of [`build_payload_into`], kept as the simple one-shot API for tests,
/// fixtures and a caller that holds a single batch. An update loop wants the reusable form.
pub fn build_payload(samples: &[&StepSample]) -> Result<Payload, MlpError> {
    let mut payload = Payload::empty();
    build_payload_into(samples, &mut payload)?;
    Ok(payload)
}

/// Pack the given samples into `payload`, reusing the buffers it already owns.
///
/// The output is bit-for-bit what [`build_payload`] returns — every slot is either written or
/// explicitly zeroed below — so a caller can swap one for the other without moving a number. What
/// changes is where the tensors live: an update loop keeps one `Payload` across its minibatches and
/// epochs, and the heap blocks above are allocated once per run instead of once per optimizer step.
///
/// A batch that is refused (empty, no legal actions, a `chosen` index past the legal set) returns
/// before a slot is written, so the caller's payload still holds its previous batch.
pub fn build_payload_into(samples: &[&StepSample], payload: &mut Payload) -> Result<(), MlpError> {
    let (batch, actions) = payload_shape(samples)?;
    // Every sample is checked before the payload is touched: the buffer is the caller's and a
    // half-written batch would be read by the next minibatch.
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
    }
    payload.prepare(batch, actions)?;

    for (index, sample) in samples.iter().enumerate() {
        let legal = sample.features.len();
        // The rows this decision does not own are padding: the softmax masks them out before it is
        // taken, so no value here is ever read — but the reused buffer has to look like the
        // zero-filled fresh one, so those rows are written here. This is the only zeroing a
        // minibatch does, and on a bucketed batch (`minibatch_chunks`) there is almost none of it:
        // the minibatch's decisions all offer the same legal-set size.
        let padded_from = (index * actions + legal) * FEATURE_WIDTH;
        let padded_to = (index + 1) * actions * FEATURE_WIDTH;
        payload.rows[padded_from..padded_to].fill(0.0);
        // The compressed decision is expanded here, once per update: the template is one memcpy per
        // action and the overrides are a handful of writes. Every one of these rows is written in
        // full, which is why the rows before `legal` need no zeroing above.
        for action in 0..legal {
            let base = (index * actions + action) * FEATURE_WIDTH;
            let block = &mut payload.rows[base..base + FEATURE_WIDTH];
            block.copy_from_slice(sample.features.template());
            for (slot, value) in sample.features.overrides(action) {
                block[*slot as usize] = *value;
            }
            payload.pad[index * actions + action] = false;
        }
        // The mean lands directly in the payload's state row: no per-sample scratch buffer.
        let state_base = index * FEATURE_WIDTH;
        sample
            .features
            .mean_into(&mut payload.state[state_base..state_base + FEATURE_WIDTH]);
        payload.chosen.push(sample.chosen);
        payload.chosen_one_hot[index * actions + sample.chosen] = 1.0;
        payload.old_log_prob.push(sample.log_prob);
        payload.advantage.push(sample.advantage());
        payload.returns.push(sample.episode_return as f32);
        payload.weights.push(episode_weight(sample));
    }
    // The decisions of one episode each carry `1 / T_episode`, so a batch drawn from one episode sums
    // to exactly one episode's worth whatever the minibatch's shape is. Rescaling the batch to a mean
    // weight of `1.0` keeps the surrogate on the scale of the plain mean it replaces, which is what
    // lets `lr` and `target_kl` stay the numbers they were measured as.
    let total: f32 = payload.weights.iter().sum();
    if total > 0.0 {
        let scale = payload.weights.len() as f32 / total;
        for weight in &mut payload.weights {
            *weight *= scale;
        }
    }
    Ok(())
}

/// Factored counterpart to [`build_payload_into`]: packs `[batch, FEATURE_WIDTH]` `templates` once
/// per decision and `[batch * actions, K]` `overrides` over only the `K` feature columns where an
/// action override is non-zero in this minibatch, avoiding `batch × actions × FEATURE_WIDTH` dense
/// expansion and PCIe transfer.
pub fn build_factored_payload_into(
    samples: &[&StepSample],
    payload: &mut Payload,
) -> Result<(), MlpError> {
    let (batch, actions) = payload_shape(samples)?;
    let mut col_used = [false; FEATURE_WIDTH];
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
        for &(slot, value) in sample.features.all_overrides() {
            if value != 0.0 {
                col_used[slot as usize] = true;
            }
        }
    }
    payload.active_cols.clear();
    if payload.col_remap.len() < FEATURE_WIDTH {
        payload.col_remap.resize(FEATURE_WIDTH, 0);
    }
    for (col, &used) in col_used.iter().enumerate() {
        if used {
            payload.col_remap[col] = payload.active_cols.len() as u16;
            payload.active_cols.push(col as i32);
        }
    }
    let raw_k = payload.active_cols.len();
    let active_k = if raw_k == 0 { 0 } else { (raw_k + 31) & !31 };
    payload.active_cols.resize(active_k, 0);
    let actions = (actions + 31) & !31;
    payload.prepare_factored(batch, actions, active_k)?;

    for (index, sample) in samples.iter().enumerate() {
        let legal = sample.features.len();
        let tmpl_base = index * FEATURE_WIDTH;
        payload.templates[tmpl_base..tmpl_base + FEATURE_WIDTH]
            .copy_from_slice(sample.features.template());
        for action in 0..legal {
            payload.pad[index * actions + action] = false;
            if active_k > 0 {
                let ov_base = (index * actions + action) * active_k;
                let ov_row = &mut payload.overrides[ov_base..ov_base + active_k];
                for &(slot, value) in sample.features.overrides(action) {
                    if value != 0.0 {
                        ov_row[payload.col_remap[slot as usize] as usize] = value;
                    }
                }
            }
        }
        sample
            .features
            .mean_into(&mut payload.state[tmpl_base..tmpl_base + FEATURE_WIDTH]);
        payload.chosen.push(sample.chosen);
        payload.chosen_one_hot[index * actions + sample.chosen] = 1.0;
        payload.old_log_prob.push(sample.log_prob);
        payload.advantage.push(sample.advantage());
        payload.returns.push(sample.episode_return as f32);
        payload.weights.push(episode_weight(sample));
    }
    let total: f32 = payload.weights.iter().sum();
    if total > 0.0 {
        let scale = payload.weights.len() as f32 / total;
        for weight in &mut payload.weights {
            *weight *= scale;
        }
    }
    Ok(())
}

/// Pack soft-labelled BC samples into `payload`, reusing the buffers it already owns.
///
/// Populates `rows`, `pad`, and `state` identically to [`build_payload_into`], and writes the
/// normalised target distribution into `payload.chosen_one_hot` so `bc_loss_once` optimises exact
/// soft cross-entropy `H(q, π)`.
///
/// A refused batch returns before mutating `payload`.
pub fn build_soft_payload_into(
    batch: &[&SoftBcSample],
    payload: &mut Payload,
) -> Result<(), MlpError> {
    if batch.is_empty() {
        return Err(MlpError::NoSamples(
            "the soft-BC batch holds no decision".to_owned(),
        ));
    }
    let mut actions = 0usize;
    let mut sums = Vec::with_capacity(batch.len());
    for (index, sample) in batch.iter().enumerate() {
        let legal = sample.features.len();
        if legal == 0 {
            return Err(MlpError::EmptyActions);
        }
        actions = actions.max(legal);
        if sample.targets.is_empty() {
            return Err(MlpError::Config(format!(
                "soft-BC sample {index} has an empty target distribution"
            )));
        }
        let mut total = 0.0f32;
        for &(action_idx, prob) in &sample.targets {
            if action_idx >= legal {
                return Err(MlpError::Config(format!(
                    "soft-BC sample {index} targets action {action_idx} of {legal} legal actions"
                )));
            }
            if !prob.is_finite() || prob < 0.0 {
                return Err(MlpError::Config(format!(
                    "soft-BC sample {index} has invalid target probability {prob}"
                )));
            }
            total += prob;
        }
        if !total.is_finite() || total <= 0.0 {
            return Err(MlpError::Config(format!(
                "soft-BC sample {index} target probabilities sum to {total}"
            )));
        }
        sums.push(total);
    }
    payload.prepare(batch.len(), actions)?;

    for (index, sample) in batch.iter().enumerate() {
        let legal = sample.features.len();
        let padded_from = (index * actions + legal) * FEATURE_WIDTH;
        let padded_to = (index + 1) * actions * FEATURE_WIDTH;
        payload.rows[padded_from..padded_to].fill(0.0);
        for action in 0..legal {
            let base = (index * actions + action) * FEATURE_WIDTH;
            let block = &mut payload.rows[base..base + FEATURE_WIDTH];
            block.copy_from_slice(sample.features.template());
            for (slot, value) in sample.features.overrides(action) {
                block[*slot as usize] = *value;
            }
            payload.pad[index * actions + action] = false;
        }
        let state_base = index * FEATURE_WIDTH;
        sample
            .features
            .mean_into(&mut payload.state[state_base..state_base + FEATURE_WIDTH]);
        let total = sums[index];
        let mut best_action = sample.targets[0].0;
        let mut best_prob = -1.0f32;
        for &(action_idx, prob) in &sample.targets {
            let norm = prob / total;
            let slot = index * actions + action_idx;
            payload.chosen_one_hot[slot] += norm;
            if payload.chosen_one_hot[slot] > best_prob {
                best_prob = payload.chosen_one_hot[slot];
                best_action = action_idx;
            }
        }
        payload.chosen.push(best_action);
        payload.old_log_prob.push(0.0);
        payload.advantage.push(0.0);
        payload.returns.push(0.0);
        payload.weights.push(1.0);
    }
    Ok(())
}

/// Factored counterpart to [`build_soft_payload_into`] for Replay-DAgger soft cross-entropy updates.
pub fn build_factored_soft_payload_into(
    batch: &[&SoftBcSample],
    payload: &mut Payload,
) -> Result<(), MlpError> {
    if batch.is_empty() {
        return Err(MlpError::NoSamples(
            "the soft-BC batch holds no decision".to_owned(),
        ));
    }
    let mut actions = 0usize;
    let mut sums = Vec::with_capacity(batch.len());
    let mut col_used = [false; FEATURE_WIDTH];
    for (index, sample) in batch.iter().enumerate() {
        let legal = sample.features.len();
        if legal == 0 {
            return Err(MlpError::EmptyActions);
        }
        actions = actions.max(legal);
        if sample.targets.is_empty() {
            return Err(MlpError::Config(format!(
                "soft-BC sample {index} has an empty target distribution"
            )));
        }
        let mut total = 0.0f32;
        for &(action_idx, prob) in &sample.targets {
            if action_idx >= legal {
                return Err(MlpError::Config(format!(
                    "soft-BC sample {index} targets action {action_idx} of {legal} legal actions"
                )));
            }
            if !prob.is_finite() || prob < 0.0 {
                return Err(MlpError::Config(format!(
                    "soft-BC sample {index} has invalid target probability {prob}"
                )));
            }
            total += prob;
        }
        if !total.is_finite() || total <= 0.0 {
            return Err(MlpError::Config(format!(
                "soft-BC sample {index} target probabilities sum to {total}"
            )));
        }
        sums.push(total);
        for &(slot, value) in sample.features.all_overrides() {
            if value != 0.0 {
                col_used[slot as usize] = true;
            }
        }
    }
    payload.active_cols.clear();
    if payload.col_remap.len() < FEATURE_WIDTH {
        payload.col_remap.resize(FEATURE_WIDTH, 0);
    }
    for (col, &used) in col_used.iter().enumerate() {
        if used {
            payload.col_remap[col] = payload.active_cols.len() as u16;
            payload.active_cols.push(col as i32);
        }
    }
    let raw_k = payload.active_cols.len();
    let active_k = if raw_k == 0 { 0 } else { (raw_k + 31) & !31 };
    payload.active_cols.resize(active_k, 0);
    let actions = (actions + 31) & !31;
    payload.prepare_factored(batch.len(), actions, active_k)?;

    for (index, sample) in batch.iter().enumerate() {
        let legal = sample.features.len();
        let tmpl_base = index * FEATURE_WIDTH;
        payload.templates[tmpl_base..tmpl_base + FEATURE_WIDTH]
            .copy_from_slice(sample.features.template());
        for action in 0..legal {
            payload.pad[index * actions + action] = false;
            if active_k > 0 {
                let ov_base = (index * actions + action) * active_k;
                let ov_row = &mut payload.overrides[ov_base..ov_base + active_k];
                for &(slot, value) in sample.features.overrides(action) {
                    if value != 0.0 {
                        ov_row[payload.col_remap[slot as usize] as usize] = value;
                    }
                }
            }
        }
        sample
            .features
            .mean_into(&mut payload.state[tmpl_base..tmpl_base + FEATURE_WIDTH]);
        let total = sums[index];
        let mut best_action = sample.targets[0].0;
        let mut best_prob = -1.0f32;
        for &(action_idx, prob) in &sample.targets {
            let norm = prob / total;
            let slot = index * actions + action_idx;
            payload.chosen_one_hot[slot] += norm;
            if payload.chosen_one_hot[slot] > best_prob {
                best_prob = payload.chosen_one_hot[slot];
                best_action = action_idx;
            }
        }
        payload.chosen.push(best_action);
        payload.old_log_prob.push(0.0);
        payload.advantage.push(0.0);
        payload.returns.push(0.0);
        payload.weights.push(1.0);
    }
    Ok(())
}

/// Cut `vec` to `len`, or grow it to `len` with `fill` — without rewriting the elements that stay.
///
/// `clear` followed by `resize` writes the whole buffer back to `fill`; on a 10 MB tensor that is
/// the memset an update would pay per minibatch for nothing.
fn fit<T: Clone>(vec: &mut Vec<T>, len: usize, fill: T) {
    if vec.len() < len {
        vec.resize(len, fill);
    } else {
        vec.truncate(len);
    }
}

/// One decision's weight in the policy loss: `1 / T_episode` (see [`StepSample::episode_decisions`]).
///
/// A sample that names no episode (a hand-built fixture) counts once, which is what the `max(1)` is
/// for: the weight is never infinite and never zero.
pub fn episode_weight(sample: &StepSample) -> f32 {
    1.0 / sample.episode_decisions.max(1) as f32
}

/// The `[batch, actions]` shape a sample batch needs, or why it has none.
fn payload_shape(samples: &[&StepSample]) -> Result<(usize, usize), MlpError> {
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
    Ok((batch, actions))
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
            episode_decisions: 1,
            round: 3,
            usable: true,
            forced: false,
            gae_advantage: None,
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

    /// A batch with ragged legal sets and per-decision values that all differ, so a slot that came
    /// from the wrong decision (or from the previous batch) is visible in a comparison.
    fn ragged_samples(counts: &[usize]) -> Vec<StepSample> {
        let mut samples = Vec::new();
        for (index, actions) in counts.iter().copied().enumerate() {
            let mut rows = Vec::new();
            for action in 0..actions {
                let mut row = vec![0.0f32; FEATURE_WIDTH];
                row[0] = index as f32 + 0.25;
                row[9] = action as f32 * 0.5 - 1.0;
                row[1016 + (action % 16)] = (index as f32 + 1.0) * (action as f32 + 1.0);
                rows.push(row);
            }
            let mut decision = sample(&rows, (index + 1) % actions, 1.0);
            decision.chosen_token = format!("step:{index}");
            decision.log_prob = -0.1 - index as f32 * 0.25;
            decision.value = 0.5 - index as f32 * 0.125;
            decision.episode_return = if index % 2 == 0 { 1.0 } else { -1.0 };
            // Ragged episode lengths as well as ragged legal sets: a weight that came from the wrong
            // sample is visible in the comparison exactly like the other per-decision fields.
            decision.episode_decisions = counts.iter().sum::<usize>() as u32 + index as u32;
            decision.round = index as u32 + 2;
            samples.push(decision);
        }
        samples
    }

    /// The reusable payload has to be indistinguishable from the allocating one: an update reads
    /// these tensors and nothing else, so one slot of residue would be a different decision.
    #[test]
    fn a_reused_payload_matches_a_fresh_one_bit_for_bit() {
        let samples = ragged_samples(&[3, 7, 2, 5, 4]);
        let refs: Vec<&StepSample> = samples.iter().collect();
        let fresh = build_payload(&refs).expect("fresh payload");

        // Prime the reusable payload with a batch that is both taller and wider than the one under
        // test, so a buffer that kept its previous contents cannot come back clean by accident.
        let priming = ragged_samples(&[12; 12]);
        let priming_refs: Vec<&StepSample> = priming.iter().collect();
        let mut reused = Payload::empty();
        build_payload_into(&priming_refs, &mut reused).expect("priming payload");
        build_payload_into(&refs, &mut reused).expect("reused payload");

        assert_eq!(
            fresh, reused,
            "every field of a reused payload must equal the fresh build"
        );
        assert_eq!(reused.shape(), [5, 7, FEATURE_WIDTH]);
    }

    /// The pre-reuse implementation, kept verbatim as the reference: every buffer a fresh `vec!`,
    /// every slot zero-filled by the allocation itself. The reusable path is checked against this,
    /// so "the same numbers" means the numbers an update produced before the buffer was shared —
    /// not merely two calls of the new code agreeing with each other.
    fn legacy_build_payload(samples: &[&StepSample]) -> Result<Payload, MlpError> {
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
        let mut weights = Vec::with_capacity(batch);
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
            weights.push(episode_weight(sample));
        }
        let total: f32 = weights.iter().sum();
        if total > 0.0 {
            let scale = weights.len() as f32 / total;
            for weight in &mut weights {
                *weight *= scale;
            }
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
            weights,
            batch,
            actions,
            width: FEATURE_WIDTH,
            is_factored: false,
            templates: Vec::new(),
            active_cols: Vec::new(),
            overrides: Vec::new(),
            col_remap: Vec::new(),
        })
    }

    /// The reusable path has to reproduce the pre-reuse function bit for bit, on every field.
    #[test]
    fn the_reusable_payload_is_the_one_the_pre_reuse_code_built() {
        for counts in [
            vec![3, 7, 2, 5, 4],
            vec![1],
            vec![12, 12, 12],
            vec![2, 40, 5, 40, 1],
        ] {
            let samples = ragged_samples(&counts);
            let refs: Vec<&StepSample> = samples.iter().collect();
            let legacy = legacy_build_payload(&refs).expect("legacy payload");
            let fresh = build_payload(&refs).expect("fresh payload");
            assert_eq!(fresh, legacy, "counts {counts:?}: the allocating form");

            let mut reused = Payload::empty();
            let priming = ragged_samples(&vec![counts.iter().copied().max().unwrap_or(1); 9]);
            let priming_refs: Vec<&StepSample> = priming.iter().collect();
            build_payload_into(&priming_refs, &mut reused).expect("priming payload");
            build_payload_into(&refs, &mut reused).expect("reused payload");
            assert_eq!(reused, legacy, "counts {counts:?}: the shared buffer");
        }
    }

    /// What an update actually does: one payload, minibatch after minibatch, shrinking and growing.
    #[test]
    fn a_payload_reused_across_minibatches_carries_no_residue() {
        let samples = ragged_samples(&[6, 2, 9, 3, 5]);
        let splits = [0..5usize, 0..1, 2..5, 1..3, 3..5, 0..4];
        let mut reused = Payload::empty();
        for range in splits {
            let refs: Vec<&StepSample> = samples[range.clone()].iter().collect();
            let fresh = build_payload(&refs).expect("fresh payload");
            build_payload_into(&refs, &mut reused).expect("reused payload");
            assert_eq!(fresh, reused, "minibatch {range:?} of the reuse sequence");
        }
    }

    /// The reuse has to be real: the same allocation, not a fresh one that happens to reuse a
    /// freeing slot. Same-shape minibatches must not reach the allocator at all.
    #[test]
    fn a_reused_payload_keeps_its_buffers() {
        let samples = ragged_samples(&[4, 6, 3]);
        let refs: Vec<&StepSample> = samples.iter().collect();
        let mut payload = Payload::empty();
        build_payload_into(&refs, &mut payload).expect("first");
        let rows = (payload.rows.as_ptr(), payload.rows.capacity());
        let pad = payload.pad.as_ptr();
        let state = payload.state.as_ptr();
        let one_hot = payload.chosen_one_hot.as_ptr();
        let vectors = (
            payload.chosen.capacity(),
            payload.old_log_prob.capacity(),
            payload.advantage.capacity(),
            payload.returns.capacity(),
        );
        build_payload_into(&refs, &mut payload).expect("second");
        assert_eq!(
            rows,
            (payload.rows.as_ptr(), payload.rows.capacity()),
            "the rows buffer is the allocation the previous minibatch used"
        );
        assert_eq!(pad, payload.pad.as_ptr(), "pad buffer");
        assert_eq!(state, payload.state.as_ptr(), "state buffer");
        assert_eq!(one_hot, payload.chosen_one_hot.as_ptr(), "one-hot buffer");
        assert_eq!(
            vectors,
            (
                payload.chosen.capacity(),
                payload.old_log_prob.capacity(),
                payload.advantage.capacity(),
                payload.returns.capacity(),
            ),
            "the per-decision vectors keep their capacity"
        );
    }

    /// A refused batch must not leave the caller's reusable payload half-written: the next minibatch
    /// would read it.
    #[test]
    fn a_refused_batch_leaves_the_reusable_payload_as_it_was() {
        let samples = ragged_samples(&[4, 6, 3]);
        let refs: Vec<&StepSample> = samples.iter().collect();
        let mut payload = Payload::empty();
        build_payload_into(&refs, &mut payload).expect("first");
        let before = payload.clone();

        let mut bad = samples.clone();
        bad[1].chosen = 99;
        let bad_refs: Vec<&StepSample> = bad.iter().collect();
        assert!(matches!(
            build_payload_into(&bad_refs, &mut payload),
            Err(MlpError::Config(_))
        ));
        assert_eq!(
            payload, before,
            "a refused batch leaves the buffer untouched"
        );

        assert!(matches!(
            build_payload_into(&[], &mut payload),
            Err(MlpError::NoSamples(_))
        ));
        assert_eq!(
            payload, before,
            "an empty batch leaves the buffer untouched"
        );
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

    #[test]
    fn soft_payload_packs_soft_targets_and_refuses_invalid_batches() {
        let s1 = SoftBcSample {
            features: FeatureRows::from_rows(&vec![vec![1.0f32; FEATURE_WIDTH]; 2])
                .expect("features"),
            targets: vec![(0, 0.25), (1, 0.75)],
        };
        let s2 = SoftBcSample {
            features: FeatureRows::from_rows(&vec![vec![2.0f32; FEATURE_WIDTH]; 4])
                .expect("features"),
            // Unnormalised weights: should normalise to [0.0, 0.2, 0.0, 0.8].
            targets: vec![(1, 2.0), (3, 8.0)],
        };
        let mut payload = Payload::empty();
        build_soft_payload_into(&[&s1, &s2], &mut payload).expect("soft payload");
        assert_eq!(payload.shape(), [2, 4, FEATURE_WIDTH]);
        assert_eq!(payload.pad, vec![false, false, true, true, false, false, false, false]);
        assert!((payload.chosen_one_hot[0] - 0.25).abs() < 1e-6);
        assert!((payload.chosen_one_hot[1] - 0.75).abs() < 1e-6);
        assert_eq!(payload.chosen_one_hot[2], 0.0);
        assert_eq!(payload.chosen_one_hot[3], 0.0);
        assert_eq!(payload.chosen_one_hot[4], 0.0);
        assert!((payload.chosen_one_hot[5] - 0.2).abs() < 1e-6);
        assert_eq!(payload.chosen_one_hot[6], 0.0);
        assert!((payload.chosen_one_hot[7] - 0.8).abs() < 1e-6);
        assert_eq!(payload.chosen, vec![1, 3]);

        // A refused batch leaves `payload` untouched.
        let before = payload.clone();
        let bad = SoftBcSample {
            features: s1.features.clone(),
            targets: vec![(2, 1.0)],
        };
        assert!(matches!(
            build_soft_payload_into(&[&bad], &mut payload),
            Err(MlpError::Config(_))
        ));
        assert_eq!(payload, before);
    }

    #[test]
    fn step_sample_advantage_uses_gae_when_present_and_mc_otherwise() {
        let mut s = sample(&vec![vec![1.0f32; FEATURE_WIDTH]; 2], 0, 1.0);
        assert!((s.advantage() - 0.75).abs() < 1e-6);
        s.gae_advantage = Some(-0.42);
        assert!((s.advantage() + 0.42).abs() < 1e-6);
    }
}
