//! Behaviour cloning: cross-entropy on a recorded action log.
//!
//! The dataset is a JSON-lines file of *episodes*, one per line:
//!
//! ```json
//! {"difficulty":"easy","seed":2000,"actions":["advance","buy_supply","advance"]}
//! ```
//!
//! The actions are replayed through the same seeded simulator the trainer uses, which reconstructs
//! the exact legal set and feature rows each decision had, so the dataset only has to carry the
//! action tokens — not 1,043 floats per decision. A token that is not legal at its step ends that
//! episode and is counted as skipped: the file may come from a different build, and silently
//! shifting the remaining targets by one decision would teach the wrong action.
//!
//! # Two optional fields, and why they exist
//!
//! * `mode` — the episode mode (`off`, `isekai`) the actions were recorded in. The replay drives
//!   this lane's own simulator, so a sequence recorded with `isekai_gamble` open contains decisions
//!   (`gamble_*`) an `off` simulator never offers; the CLI refuses that mismatch instead of skipping
//!   every episode. Empty means the writer did not record one (the older `--dump-actions` format).
//! * `labels` — one boolean per action, `true` where the action is the recorded target and `false`
//!   where it only kept the episode moving. A replay-derived sequence is teacher-forced: where the
//!   corpus had no legal label, some action still had to play the round, and that filler is not a
//!   demonstration of anything. Masked-out decisions move the simulator but do not train.
//!
//! ```json
//! {"difficulty":"\uc545\ubabd(\uc774\uc138\uacc4)","mode":"isekai","seed":2000,"actions":["advance","buy_h06f"],"labels":[false,true]}
//! ```
//!
//! BC is **opt-in warm start**. It is not the promotion path and it is not a designer prior unless a
//! caller runs it: `train-mlp` runs PPO alone when no dataset is given.

use std::path::Path;

#[cfg(test)]
use burn::module::AutodiffModule;
use burn::prelude::*;
use burn::tensor::backend::AutodiffBackend;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use or_ordr_learn::{
    compute_state_features, ActionId, DecisionKey, Lcg, LoopWatch, Observation, Sim,
};

use crate::batch::{
    decision_features, minibatch_chunks, sample_index, softmax_into, FeatureRows, SoftBcSample,
    StepSample,
};
use crate::fast_train::HostTrainer;
use crate::net::{
    Checkpoint, CpuAutodiff, CpuPolicy, GpuAutodiff, ParamRow, PolicyScratch, PolicyValueNet,
    TrainProvenance,
};
use crate::ppo::{filter_allowed_actions, RepeatWatch};
use crate::{MlpError, ResolvedDevice};

/// One recorded episode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionLog {
    #[serde(default)]
    pub difficulty: String,
    /// The episode mode the actions were recorded in (`off`, `isekai`); empty when unrecorded.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mode: String,
    pub seed: u64,
    pub actions: Vec<String>,
    /// `true` where `actions[i]` is the recorded target, `false` where it only kept the episode
    /// moving. Absent means every action is a target (the older `--dump-actions` format).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<bool>>,
}

impl ActionLog {
    /// A log whose every action is a target: the shape `--dump-actions` has always written.
    pub fn new(difficulty: impl Into<String>, seed: u64, actions: Vec<String>) -> Self {
        Self {
            difficulty: difficulty.into(),
            mode: String::new(),
            seed,
            actions,
            labels: None,
        }
    }

    /// The number of decisions this log asks the policy to imitate.
    pub fn target_count(&self) -> usize {
        match &self.labels {
            Some(labels) => labels.iter().filter(|label| **label).count(),
            None => self.actions.len(),
        }
    }
}

/// Write action logs as the JSON-lines file [`load_action_log`] reads.
///
/// One authoritative writer for the format, so the bridge that exports replay-derived sequences and
/// the `--dump-actions` path that exports a policy's own play-through cannot drift apart.
pub fn write_action_log(path: &Path, logs: &[ActionLog]) -> Result<(), MlpError> {
    let mut text = String::new();
    for log in logs {
        if log.actions.is_empty() {
            continue;
        }
        text.push_str(&serde_json::to_string(log)?);
        text.push('\n');
    }
    std::fs::write(path, text)?;
    Ok(())
}

/// Load a JSON-lines action log; blank lines are skipped, a malformed line is refused with its
/// number so the file can be fixed.
pub fn load_action_log(path: &Path) -> Result<Vec<ActionLog>, MlpError> {
    let text = std::fs::read_to_string(path)?;
    let mut logs = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let log: ActionLog = serde_json::from_str(line).map_err(|error| {
            MlpError::Config(format!(
                "{}:{} is not an action-log line ({error})",
                path.display(),
                number + 1
            ))
        })?;
        // A mask that is not the length of the action list would silently shift every target after
        // the missing entry, so it is refused by line number instead.
        if let Some(labels) = &log.labels {
            if labels.len() != log.actions.len() {
                return Err(MlpError::Config(format!(
                    "{}:{} has {} action(s) but {} label(s); a label mask must be one per action",
                    path.display(),
                    number + 1,
                    log.actions.len(),
                    labels.len()
                )));
            }
        }
        logs.push(log);
    }
    if logs.is_empty() {
        return Err(MlpError::NoSamples(format!(
            "{} holds no episodes",
            path.display()
        )));
    }
    Ok(logs)
}

/// Behaviour-cloning hyper-parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct BcConfig {
    pub learning_rate: f64,
    pub epochs: usize,
    pub minibatch: usize,
    pub seed: u64,
}

impl Default for BcConfig {
    fn default() -> Self {
        Self {
            learning_rate: 1.0e-3,
            epochs: 3,
            minibatch: 64,
            seed: 0x0b_c0_11_ec_7e,
        }
    }
}

impl BcConfig {
    pub fn validate(&self) -> Result<(), MlpError> {
        if !(self.learning_rate.is_finite() && self.learning_rate > 0.0) {
            return Err(MlpError::Config(
                "--bc-lr must be a positive finite number".to_owned(),
            ));
        }
        if self.epochs == 0 {
            return Err(MlpError::Config("--bc-epochs must be >= 1".to_owned()));
        }
        if self.minibatch == 0 {
            return Err(MlpError::Config("--bc-batch must be >= 1".to_owned()));
        }
        Ok(())
    }
}

/// What a BC pass measured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BcReport {
    pub device: String,
    pub episodes: usize,
    pub skipped_episodes: usize,
    /// Decisions the policy was trained on: the recorded targets.
    pub samples: usize,
    /// Decisions replayed only to move the simulator (`labels: false`), which never train.
    pub filler: usize,
    /// Every decision replayed, targets and filler together.
    pub decisions: usize,
    pub epochs: usize,
    /// Cross-entropy per epoch, in order: the number that must fall.
    pub loss_by_epoch: Vec<f64>,
    /// Target-action accuracy per epoch, measured on the same data it trained on (a fitting check,
    /// not a generalisation claim).
    pub accuracy_by_epoch: Vec<f64>,
}

impl BcReport {
    pub fn first_loss(&self) -> f64 {
        self.loss_by_epoch.first().copied().unwrap_or(f64::NAN)
    }

    pub fn last_loss(&self) -> f64 {
        self.loss_by_epoch.last().copied().unwrap_or(f64::NAN)
    }
}

/// Replay one log into decisions.
///
/// Returns `None` when a token is not legal at its step: a partial replay would label the following
/// decisions with the previous state's actions.
fn replay<S: Sim>(sim: &mut S, log: &ActionLog) -> Result<(Vec<StepSample>, bool), MlpError> {
    sim.reset(log.seed);
    let mut samples = Vec::with_capacity(log.actions.len());
    for (step, token) in log.actions.iter().enumerate() {
        let observation = sim.observe();
        let legal = sim.legal_actions();
        let Some(index) = legal.iter().position(|action| action.as_str() == token) else {
            return Ok((Vec::new(), true));
        };
        let state = compute_state_features(&observation);
        let features = decision_features(&state, &observation, &legal)?;
        samples.push(StepSample {
            features,
            chosen: index,
            chosen_token: token.clone(),
            // BC does not use the behaviour policy's numbers: the target is the recorded action.
            log_prob: 0.0,
            value: 0.0,
            episode_return: 0.0,
            // A clone weights nothing by episode length: its loss is a cross-entropy over targets,
            // not an advantage, so every labelled decision is one target.
            episode_decisions: 0,
            round: observation.round.max(0.0) as u32,
            // `labels: false` marks a decision that only kept the episode moving. It is replayed
            // (the simulator has to get to the next state) but it is not a target.
            usable: log
                .labels
                .as_ref()
                .map(|labels| labels[step])
                .unwrap_or(true),
            // A replay carries no clock play: every token in the log is a step the simulator took.
            forced: false,
            gae_advantage: None,
        });
        let outcome = sim.step(legal[index].clone());
        if outcome.done {
            break;
        }
    }
    Ok((samples, false))
}

/// Train the policy head by cross-entropy on recorded actions.
pub fn train_bc<S, F>(
    logs: &[ActionLog],
    config: &BcConfig,
    device: &ResolvedDevice,
    init: Option<&Checkpoint>,
    make: F,
) -> Result<(Checkpoint, BcReport), MlpError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    config.validate()?;
    let collected: Vec<(Vec<StepSample>, bool)> = logs
        .par_iter()
        .map(|log| {
            let mut sim = make(log.seed);
            replay(&mut sim, log)
        })
        .collect::<Result<Vec<_>, MlpError>>()?;
    let mut samples: Vec<StepSample> = Vec::new();
    let mut skipped_episodes = 0usize;
    let mut decisions = 0usize;
    for (mut episode, skipped) in collected {
        if skipped {
            skipped_episodes += 1;
            continue;
        }
        decisions += episode.len();
        samples.append(&mut episode);
    }
    if samples.is_empty() {
        return Err(MlpError::NoSamples(
            "every recorded episode was refused: no action in the log is legal on this build"
                .to_owned(),
        ));
    }
    // A masked decision moves the simulator but does not train: a replay-derived sequence is
    // teacher-forced, so the rounds where the corpus had no legal label still had to be played by
    // *some* action, and imitating that filler would teach the policy nothing about the map.
    samples.retain(|sample| sample.usable);
    let filler = decisions - samples.len();
    if samples.is_empty() {
        return Err(MlpError::NoSamples(format!(
            "{decisions} decision(s) replayed but every one of them is masked out of training \
             (`labels: false`): the log carries no target"
        )));
    }
    match device {
        ResolvedDevice::Cpu => train_bc_with::<CpuAutodiff>(
            &samples,
            logs.len(),
            skipped_episodes,
            filler,
            decisions,
            config,
            "cpu (ndarray)",
            init,
        ),
        ResolvedDevice::Gpu { adapter } => train_bc_with::<GpuAutodiff>(
            &samples,
            logs.len(),
            skipped_episodes,
            filler,
            decisions,
            config,
            &format!("gpu (wgpu): {adapter}"),
            init,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn train_bc_with<B: AutodiffBackend>(
    samples: &[StepSample],
    episodes: usize,
    skipped_episodes: usize,
    filler: usize,
    decisions: usize,
    config: &BcConfig,
    device_label: &str,
    init: Option<&Checkpoint>,
) -> Result<(Checkpoint, BcReport), MlpError> {
    let mut trainer = match init {
        Some(checkpoint) => HostTrainer::from_params(&checkpoint.params)?,
        None => {
            let device = Device::<B>::default();
            let init_params = PolicyValueNet::<B>::new(&device).params();
            HostTrainer::from_params(&init_params)?
        }
    };
    let mut rng = Lcg::new(config.seed);
    let mut loss_by_epoch = Vec::with_capacity(config.epochs);
    let mut accuracy_by_epoch = Vec::with_capacity(config.epochs);

    for _epoch in 0..config.epochs {
        let mut order: Vec<usize> = (0..samples.len()).collect();
        for index in (1..order.len()).rev() {
            let pick = (rng.next_u64() % (index as u64 + 1)) as usize;
            order.swap(index, pick);
        }
        let mut losses = Vec::new();
        let mut correct = 0usize;
        let mut counted = 0usize;
        for chunk in order.chunks(config.minibatch) {
            let batch: Vec<&StepSample> = chunk.iter().map(|index| &samples[*index]).collect();
            // The value head is not trained by BC: there is no reward in an action log, and a
            // fabricated one would be exactly the designer signal the learning contract forbids.
            let loss = trainer.step_bc_hard(&batch, config.learning_rate)?;
            losses.push(loss);
            correct += trainer.count_greedy_correct(&batch);
            counted += batch.len();
        }
        loss_by_epoch.push(if losses.is_empty() {
            f64::NAN
        } else {
            losses.iter().sum::<f64>() / losses.len() as f64
        });
        accuracy_by_epoch.push(if counted == 0 {
            f64::NAN
        } else {
            correct as f64 / counted as f64
        });
    }

    let params: Vec<ParamRow> = trainer.params();
    let mut provenance = TrainProvenance::now("train-mlp --bc");
    provenance.episodes = episodes;
    provenance.bc_episodes = episodes;
    provenance.bc_epochs = config.epochs;
    provenance.device = device_label.to_owned();
    let checkpoint = Checkpoint::new(params, provenance);
    Ok((
        checkpoint,
        BcReport {
            device: device_label.to_owned(),
            episodes,
            skipped_episodes,
            samples: samples.len(),
            filler,
            decisions,
            epochs: config.epochs,
            loss_by_epoch,
            accuracy_by_epoch,
        },
    ))
}

/// Default maximum fraction of an episode's Replay-DAgger samples that may be pure
/// `advance = 1.0` targets. Keeps end-of-round `advance` signals from overwhelming primary
/// economy/fusion gradients in cross-entropy updates.
pub const DEFAULT_MAX_PURE_ADVANCE_FRAC: f64 = 0.15;

/// Hyper-parameters for direct MLP soft-label Replay-DAgger behaviour cloning.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplayDaggerConfig {
    pub epochs: usize,
    pub minibatch: usize,
    pub learning_rate: f64,
    pub max_steps: usize,
    /// Probability of sampling from the teacher's soft target distribution at epoch 0; decays
    /// linearly as `teacher_force_prob * (1.0 - epoch / epochs)` so later epochs roll out mostly
    /// under the student MLP.
    pub teacher_force_prob: f64,
    /// Maximum fraction of an episode's collected samples allowed to be pure `advance = 1.0`.
    pub max_pure_advance_frac: f64,
    pub seed: u64,
}

impl Default for ReplayDaggerConfig {
    fn default() -> Self {
        Self {
            epochs: 4,
            minibatch: 128,
            learning_rate: 1.0e-3,
            max_steps: 6_000,
            teacher_force_prob: 0.5,
            max_pure_advance_frac: DEFAULT_MAX_PURE_ADVANCE_FRAC,
            seed: 0x0da6_6e20_5eed,
        }
    }
}

impl ReplayDaggerConfig {
    pub fn validate(&self) -> Result<(), MlpError> {
        if self.epochs == 0 {
            return Err(MlpError::Config(
                "replay-dagger epochs must be >= 1".to_owned(),
            ));
        }
        if self.minibatch == 0 {
            return Err(MlpError::Config(
                "replay-dagger minibatch must be >= 1".to_owned(),
            ));
        }
        if !(self.learning_rate.is_finite() && self.learning_rate > 0.0) {
            return Err(MlpError::Config(
                "replay-dagger learning_rate must be a positive finite number".to_owned(),
            ));
        }
        if self.max_steps == 0 {
            return Err(MlpError::Config(
                "replay-dagger max_steps must be >= 1".to_owned(),
            ));
        }
        if !(self.teacher_force_prob.is_finite()
            && (0.0..=1.0).contains(&self.teacher_force_prob))
        {
            return Err(MlpError::Config(
                "replay-dagger teacher_force_prob must be in [0, 1]".to_owned(),
            ));
        }
        if !(self.max_pure_advance_frac.is_finite()
            && (0.0..=1.0).contains(&self.max_pure_advance_frac))
        {
            return Err(MlpError::Config(
                "replay-dagger max_pure_advance_frac must be in [0, 1]".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Metrics measured during one Replay-DAgger epoch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayDaggerEpoch {
    pub epoch: usize,
    pub decisions: usize,
    pub labelled: usize,
    pub mean_rounds: f64,
    pub wins: usize,
    pub clears0: usize,
    pub mean_loss: f64,
}

/// Summary of a Replay-DAgger training run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayDaggerReport {
    pub device: String,
    pub epochs: Vec<ReplayDaggerEpoch>,
    /// 1-based post-update epoch index whose weights were selected and returned.
    #[serde(default)]
    pub best_epoch: usize,
    /// Mean rounds reached by the final post-update weights under pure-student evaluation.
    #[serde(default)]
    pub final_mean_rounds: f64,
    /// Wins reached by the final post-update weights under pure-student evaluation.
    #[serde(default)]
    pub final_wins: usize,
    /// Zero-leak clears reached by the final post-update weights under pure-student evaluation.
    #[serde(default)]
    pub final_clears0: usize,
}

impl ReplayDaggerReport {
    pub fn first_loss(&self) -> f64 {
        self.epochs
            .first()
            .map(|epoch| epoch.mean_loss)
            .unwrap_or(f64::NAN)
    }

    pub fn last_loss(&self) -> f64 {
        self.epochs
            .last()
            .map(|epoch| epoch.mean_loss)
            .unwrap_or(f64::NAN)
    }
}

struct DaggerEpisode {
    samples: Vec<SoftBcSample>,
    decisions: usize,
    rounds: u32,
    won: bool,
    clears0: bool,
}

fn normalise_targets(raw: Vec<(usize, f32)>, legal_len: usize) -> Option<Vec<(usize, f32)>> {
    let mut kept: Vec<(usize, f32)> = raw
        .into_iter()
        .filter(|&(idx, prob)| idx < legal_len && prob.is_finite() && prob > 0.0)
        .collect();
    let total: f32 = kept.iter().map(|(_, prob)| *prob).sum();
    if !total.is_finite() || total <= 0.0 {
        return None;
    }
    for (_, prob) in &mut kept {
        *prob /= total;
    }
    Some(kept)
}

fn is_pure_advance(targets: &[(usize, f32)], allowed: &[ActionId]) -> bool {
    targets.len() == 1
        && allowed
            .get(targets[0].0)
            .is_some_and(|action| action.as_str() == "advance")
}

fn is_primary_action(token: &str) -> bool {
    !matches!(
        token,
        "advance" | "noop" | "story_attack" | "warehouse:ao_toggle"
    ) && !token.starts_with("stop:")
        && !token.starts_with("move:")
        && !token.starts_with("attack:")
        && !token.starts_with("patrol:")
        && !token.starts_with("smart:")
        && !token.starts_with("warehouse:store:")
        && !token.starts_with("warehouse:take:")
        && !token.starts_with("alchemy:")
}

/// Actions that WC3 `.w3g` rawcode order logs cannot observe (e.g. moving a wisp onto a selection
/// circle or `e01A` rect, choosing a navigation branch, or flying air units into a hidden boss
/// region instead of casting a rawcode spell). Masking these out of `SoftBcSample` whenever they
/// carry zero target probability prevents Replay-DAgger soft cross-entropy from suppressing their
/// logits deeply negative.
pub(crate) fn is_unobserved_replay_action(token: &str) -> bool {
    token.starts_with("select_wisp:")
        || token.starts_with("open_e01A:")
        || token.starts_with("navi:")
        || token.starts_with("hidden:")
        || matches!(
            token,
            "open_evolution"
                | "open_e015"
                | "open_e016"
                | "open_e017"
                | "open_e019"
                | "open_e01A"
        )
}

fn is_endgame_gated_fuse(token: &str) -> bool {
    token.strip_prefix("fuse:").is_some_and(|recipe| {
        recipe.starts_with("ET")
            || recipe.starts_with("IM")
            || recipe.starts_with("TR")
            || recipe.starts_with("IF")
    })
}

fn is_unattested_gated_fuse(token: &str) -> bool {
    is_endgame_gated_fuse(token)
        || token
            .strip_prefix("fuse:")
            .is_some_and(|recipe| recipe.starts_with("YY"))
}

/// Filter unobserved replay actions (those with zero target mass) out of a labelled `SoftBcSample`,
/// slicing `features` to the kept action rows and remapping `target_dist` indices.
///
/// When at least one `navi:*` branch carries positive target mass (a Round-20 navigation step),
/// all `navi:*` rows are retained so cross-entropy explicitly ranks corpus-attested paths ahead of
/// zero-mass paths (`navi:gPo:1` `무왕`, or `navi:PPo:1` `카지노` in `mode == "off"`). Conversely,
/// gated top-tier recipes (`ET`/`IM`/`TR`/`IF`/`YY`) with zero target mass on a step are omitted
/// so recipes absent from a finite replay sample never receive negative gradient on shared
/// top-tier features.
///
/// Returns `None` if fewer than 2 rows remain (a 1-action softmax has identically zero gradient).
fn filter_soft_bc_sample(
    features: FeatureRows,
    allowed: &[ActionId],
    target_dist: Vec<(usize, f32)>,
) -> Option<SoftBcSample> {
    let n = allowed.len().min(features.len());
    let mut has_target_mass = vec![false; n];
    let mut any_navi_targeted = false;
    let mut any_select_wisp_targeted = false;
    let mut any_e01a_targeted = false;
    let mut any_trait_targeted = false;
    for &(idx, prob) in &target_dist {
        if idx < n && prob.is_finite() && prob > 0.0 {
            has_target_mass[idx] = true;
            let tok = allowed[idx].as_str();
            if tok.starts_with("navi:") {
                any_navi_targeted = true;
            } else if tok.starts_with("select_wisp:") {
                any_select_wisp_targeted = true;
            } else if tok.starts_with("open_e01A:") {
                any_e01a_targeted = true;
            } else if tok.starts_with("trait:") {
                any_trait_targeted = true;
            }
        }
    }
    let mut keep_indices = Vec::with_capacity(n);
    let mut old_to_new = vec![None; n];
    for (old_idx, action) in allowed.iter().take(n).enumerate() {
        let tok = action.as_str();
        let keep = if has_target_mass[old_idx] {
            true
        } else if (any_navi_targeted && tok.starts_with("navi:"))
            || (any_select_wisp_targeted && tok.starts_with("select_wisp:"))
            || (any_e01a_targeted && tok.starts_with("open_e01A:"))
            || (any_trait_targeted && tok.starts_with("trait:"))
        {
            true
        } else {
            !is_unobserved_replay_action(tok)
                && !is_unattested_gated_fuse(tok)
                && !tok.starts_with("trait:")
        };
        if keep {
            old_to_new[old_idx] = Some(keep_indices.len());
            keep_indices.push(old_idx);
        }
    }
    if keep_indices.len() < 2 {
        return None;
    }
    if keep_indices.len() == features.len() && n == features.len() {
        return Some(SoftBcSample {
            features,
            targets: target_dist,
        });
    }
    let filtered_features = features.select_rows(&keep_indices);
    let remapped_targets: Vec<(usize, f32)> = target_dist
        .into_iter()
        .filter_map(|(old_idx, prob)| {
            if prob.is_finite() && prob > 0.0 {
                old_to_new
                    .get(old_idx)
                    .copied()
                    .flatten()
                    .map(|new_idx| (new_idx, prob))
            } else {
                None
            }
        })
        .collect();
    if remapped_targets.is_empty() {
        return None;
    }
    Some(SoftBcSample {
        features: filtered_features,
        targets: remapped_targets,
    })
}

fn sample_target(targets: &[(usize, f32)], allowed: &[ActionId], uniform: f64) -> usize {
    let mut advance_prob = 0.0f32;
    let mut primary_total = 0.0f32;
    for &(idx, prob) in targets {
        if allowed
            .get(idx)
            .is_some_and(|action| action.as_str() == "advance")
        {
            advance_prob += prob;
        } else {
            primary_total += prob;
        }
    }
    // Only strip `"advance"` when it holds the small smoothing reserve (`<= 0.05`); when empirical
    // breadth assigns genuine corpus majority/plurality mass to `"advance"` (e.g. conserving lumber
    // instead of spam-clicking `gamble_h06B`), sample from the full calibrated distribution.
    if primary_total > 0.0 && advance_prob <= 0.05 {
        let threshold = (uniform.clamp(0.0, 1.0) as f32) * primary_total;
        let mut cumulative = 0.0f32;
        let mut last_primary = targets[0].0;
        for &(action_idx, prob) in targets {
            if allowed
                .get(action_idx)
                .is_some_and(|action| action.as_str() == "advance")
            {
                continue;
            }
            last_primary = action_idx;
            cumulative += prob;
            if cumulative > threshold {
                return action_idx;
            }
        }
        return last_primary;
    }
    let total: f32 = targets.iter().map(|(_, prob)| *prob).sum();
    let threshold = (uniform.clamp(0.0, 1.0) as f32) * total;
    let mut cumulative = 0.0f32;
    for &(action_idx, prob) in targets {
        cumulative += prob;
        if cumulative > threshold {
            return action_idx;
        }
    }
    targets.last().map(|&(idx, _)| idx).unwrap_or(0)
}

fn rollout_dagger_episode<S, L>(
    sim: &mut S,
    policy: &CpuPolicy,
    seed: u64,
    epoch: usize,
    config: &ReplayDaggerConfig,
    effective_teacher_prob: f64,
    labeler: &L,
) -> Result<DaggerEpisode, MlpError>
where
    S: Sim,
    L: Fn(&Observation, &[ActionId]) -> Option<Vec<(usize, f32)>>,
{
    sim.reset(seed);
    let stream_seed = config
        .seed
        .wrapping_add(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15))
        ^ ((epoch as u64 + 1).wrapping_mul(0xbf58_476d_1ce4_e5b9));
    let mut rng = Lcg::new(stream_seed);
    let mut scratch = PolicyScratch::new();
    let mut watch = RepeatWatch::default();
    let mut loops: LoopWatch<DecisionKey> = LoopWatch::default();
    let mut primary_samples: Vec<SoftBcSample> = Vec::new();
    let mut advance_samples: Vec<SoftBcSample> = Vec::new();
    let mut decisions = 0usize;
    let mut done = false;
    let mut won = false;
    let mut current_round = u32::MAX;
    let mut round_primary_taken = 0usize;
    let mut round_advance_labelled = false;
    let mut round_open_labelled = false;

    while !done && decisions < config.max_steps {
        let observation = sim.observe();
        let legal = sim.legal_actions();
        if legal.is_empty() {
            return Err(MlpError::EmptyActions);
        }
        let round = observation.round.max(0.0) as u32;
        if round != current_round {
            current_round = round;
            round_primary_taken = 0;
            round_advance_labelled = false;
            round_open_labelled = false;
        }
        let key = DecisionKey::of(&observation);
        loops.begin(round);
        // Round clock prevents a student policy from parking inside one round while rolling out.
        if watch.observe(&observation) {
            if let Some(index) = legal.iter().position(|action| action.as_str() == "advance") {
                loops.record(&key, "advance");
                let step = sim.step(legal[index].clone());
                done = step.done;
                won = step.info.won;
                decisions += 1;
                watch.rearm();
                continue;
            }
        }
        // On-policy LoopWatch masking keeps rollouts out of warehouse/free-action loops.
        let allowed = filter_allowed_actions(&legal, &loops, &key);
        let state = compute_state_features(&observation);
        let features = decision_features(&state, &observation, &allowed)?;
        let targets = labeler(&observation, &allowed)
            .and_then(|raw| normalise_targets(raw, allowed.len()));
        let pure_advance = targets
            .as_ref()
            .is_some_and(|dist| is_pure_advance(dist, &allowed));
        let any_primary_legal = allowed
            .iter()
            .any(|action| is_primary_action(action.as_str()));
        let can_force_advance = round_primary_taken > 0 || !any_primary_legal;
        let chosen = if let Some(ref target_dist) = targets {
            if pure_advance {
                if can_force_advance && effective_teacher_prob > 0.0 {
                    target_dist[0].0
                } else {
                    policy.logits_into(&features, &mut scratch)?;
                    softmax_into(&scratch.logits, &mut scratch.probabilities);
                    sample_index(&scratch.probabilities, rng.next_f64())
                }
            } else if effective_teacher_prob > 0.0 && rng.next_f64() < effective_teacher_prob {
                sample_target(target_dist, &allowed, rng.next_f64())
            } else {
                policy.logits_into(&features, &mut scratch)?;
                softmax_into(&scratch.logits, &mut scratch.probabilities);
                sample_index(&scratch.probabilities, rng.next_f64())
            }
        } else {
            policy.logits_into(&features, &mut scratch)?;
            softmax_into(&scratch.logits, &mut scratch.probabilities);
            sample_index(&scratch.probabilities, rng.next_f64())
        };
        if let Some(target_dist) = targets {
            // Keep all primary-matched samples, cap pure-"advance" samples to at most 1 per round,
            // and enforce `config.max_pure_advance_frac` across the episode below. Unobserved
            // replay actions (`select_wisp:*`, `open_evolution`, `open_e015..e01A`, `navi:*`,
            // `hidden:*`) with 0 target mass are filtered out so cross-entropy never drives their
            // logits negative.
            if !pure_advance {
                let pure_open_wisp = target_dist.len() == 1
                    && allowed
                        .get(target_dist[0].0)
                        .is_some_and(|a| a.as_str() == "open_wisp");
                let is_rare_pivot = target_dist.iter().any(|&(idx, prob)| {
                    prob > 0.0
                        && allowed.get(idx).is_some_and(|a| {
                            let tok = a.as_str();
                            tok.starts_with("navi:")
                                || tok.starts_with("trait:")
                                || tok.starts_with("open_e01A:")
                                || is_endgame_gated_fuse(tok)
                        })
                });
                if !pure_open_wisp || !round_open_labelled {
                    if let Some(sample) = filter_soft_bc_sample(features, &allowed, target_dist) {
                        if pure_open_wisp {
                            round_open_labelled = true;
                        }
                        if is_rare_pivot {
                            for _ in 0..15 {
                                primary_samples.push(sample.clone());
                            }
                        }
                        primary_samples.push(sample);
                    }
                }
            } else if !round_advance_labelled {
                if let Some(sample) = filter_soft_bc_sample(features, &allowed, target_dist) {
                    round_advance_labelled = true;
                    advance_samples.push(sample);
                }
            }
        }
        let chosen_token = allowed[chosen].as_str();
        if is_primary_action(chosen_token) {
            round_primary_taken += 1;
        }
        loops.record(&key, chosen_token);
        let step = sim.step(allowed[chosen].clone());
        done = step.done;
        won = step.info.won;
        decisions += 1;
    }

    let max_pure_advance = if primary_samples.is_empty() {
        // Keep at most 1 pure-advance sample when an episode has zero primary targets so single-
        // round fixtures stay well-defined without letting 60-round pure-advance rollouts flood
        // the cross-entropy gradient.
        usize::from(!advance_samples.is_empty() && config.max_pure_advance_frac > 0.0)
    } else if config.max_pure_advance_frac <= 0.0 {
        0
    } else if config.max_pure_advance_frac >= 1.0 {
        advance_samples.len()
    } else {
        let ratio = config.max_pure_advance_frac / (1.0 - config.max_pure_advance_frac);
        ((primary_samples.len() as f64) * ratio).floor() as usize
    };
    if advance_samples.len() > max_pure_advance {
        for index in (1..advance_samples.len()).rev() {
            let pick = (rng.next_u64() % (index as u64 + 1)) as usize;
            advance_samples.swap(index, pick);
        }
        advance_samples.truncate(max_pure_advance);
    }
    primary_samples.append(&mut advance_samples);

    let final_obs = sim.observe();
    let rounds = final_obs.round.max(0.0) as u32;
    let clears0 = won && final_obs.line_count == 0.0;
    Ok(DaggerEpisode {
        samples: primary_samples,
        decisions,
        rounds,
        won,
        clears0,
    })
}

/// Train the MLP directly on soft target distributions collected along student/teacher-mixed
/// rollouts (Replay-DAgger).
///
/// In each epoch:
/// 1. Roll out the current MLP in parallel across `seeds` on `pool` with on-policy `LoopWatch`
///    masking and the `RepeatWatch` round clock.
/// 2. Query `labeler(&observation, &allowed_legal)` for a soft distribution over `allowed_legal`.
/// 3. Mix teacher forcing (`teacher_force_prob * (1 - epoch / epochs)`) with student sampling.
/// 4. Minimise exact soft cross-entropy `H(q, π)` via [`build_soft_payload_into`] + `bc_loss_once`.
pub fn train_replay_dagger<S, F, L>(
    seeds: &[u64],
    config: &ReplayDaggerConfig,
    pool: &rayon::ThreadPool,
    device: &ResolvedDevice,
    init: Option<&Checkpoint>,
    make: F,
    labeler: L,
) -> Result<(Checkpoint, ReplayDaggerReport), MlpError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
    L: Fn(&Observation, &[ActionId]) -> Option<Vec<(usize, f32)>> + Sync,
{
    config.validate()?;
    if seeds.is_empty() {
        return Err(MlpError::Config(
            "replay-dagger seed list is empty".to_owned(),
        ));
    }
    match device {
        ResolvedDevice::Cpu => train_replay_dagger_with::<CpuAutodiff, S, F, L>(
            seeds,
            config,
            pool,
            "cpu (ndarray)",
            init,
            make,
            labeler,
        ),
        ResolvedDevice::Gpu { adapter } => train_replay_dagger_with::<GpuAutodiff, S, F, L>(
            seeds,
            config,
            pool,
            &format!("gpu (wgpu): {adapter}"),
            init,
            make,
            labeler,
        ),
    }
}

type DaggerRank = (usize, usize, u64);

fn dagger_rank(clears0: usize, wins: usize, mean_rounds: f64) -> DaggerRank {
    let mean_rounds_x100 = if mean_rounds.is_finite() && mean_rounds > 0.0 {
        (mean_rounds * 100.0).round() as u64
    } else {
        0
    };
    (clears0, wins, mean_rounds_x100)
}

fn train_replay_dagger_with<B, S, F, L>(
    seeds: &[u64],
    config: &ReplayDaggerConfig,
    pool: &rayon::ThreadPool,
    device_label: &str,
    init: Option<&Checkpoint>,
    make: F,
    labeler: L,
) -> Result<(Checkpoint, ReplayDaggerReport), MlpError>
where
    B: AutodiffBackend,
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
    L: Fn(&Observation, &[ActionId]) -> Option<Vec<(usize, f32)>> + Sync,
{
    let mut trainer = match init {
        Some(checkpoint) => HostTrainer::from_params(&checkpoint.params)?,
        None => {
            let device = Device::<B>::default();
            let init_params = PolicyValueNet::<B>::new(&device).params();
            HostTrainer::from_params(&init_params)?
        }
    };
    let mut shuffle = Lcg::new(config.seed);
    let mut epoch_reports = Vec::with_capacity(config.epochs);
    let mut total_labelled = 0usize;
    let mut best_candidate: Option<(DaggerRank, usize, Vec<ParamRow>)> = None;

    for epoch in 0..config.epochs {
        // `prev_params` are the weights from the end of epoch `epoch - 1` (for `epoch > 0`), so
        // this epoch's rollout metrics directly measure `prev_params`.
        let prev_params: Vec<ParamRow> = trainer.params();
        let policy = CpuPolicy::from_params(&prev_params)?;
        let effective_teacher_prob =
            config.teacher_force_prob * (1.0 - epoch as f64 / config.epochs as f64);
        let episodes: Vec<DaggerEpisode> = pool.install(|| {
            seeds
                .par_iter()
                .map(|seed| {
                    let mut sim = make(*seed);
                    rollout_dagger_episode(
                        &mut sim,
                        &policy,
                        *seed,
                        epoch,
                        config,
                        effective_teacher_prob,
                        &labeler,
                    )
                })
                .collect::<Result<Vec<_>, MlpError>>()
        })?;

        let mut decisions = 0usize;
        let mut wins = 0usize;
        let mut clears0 = 0usize;
        let mut rounds_sum = 0.0f64;
        let mut samples: Vec<SoftBcSample> = Vec::new();
        for mut ep in episodes {
            decisions += ep.decisions;
            rounds_sum += f64::from(ep.rounds);
            if ep.won {
                wins += 1;
            }
            if ep.clears0 {
                clears0 += 1;
            }
            samples.append(&mut ep.samples);
        }
        let labelled = samples.len();
        total_labelled += labelled;
        let mean_rounds = rounds_sum / seeds.len() as f64;

        if epoch > 0 {
            let rank = dagger_rank(clears0, wins, mean_rounds);
            if best_candidate
                .as_ref()
                .is_none_or(|(best_rank, _, _)| rank >= *best_rank)
            {
                best_candidate = Some((rank, epoch, prev_params));
            }
        }

        let mut loss_sum = 0.0f64;
        let mut loss_steps = 0usize;
        if !samples.is_empty() {
            let mut order: Vec<usize> = (0..samples.len()).collect();
            for index in (1..order.len()).rev() {
                let pick = (shuffle.next_u64() % (index as u64 + 1)) as usize;
                order.swap(index, pick);
            }
            let chunks = minibatch_chunks(
                &mut order,
                config.minibatch,
                |index| samples[index].features.len(),
                &mut shuffle,
            );
            for range in chunks {
                let batch: Vec<&SoftBcSample> = order[range]
                    .iter()
                    .map(|index| &samples[*index])
                    .collect();
                let loss = pool.install(|| trainer.step_bc_soft(&batch, config.learning_rate))?;
                loss_sum += loss;
                loss_steps += 1;
            }
        }
        let mean_loss = if loss_steps == 0 {
            f64::NAN
        } else {
            loss_sum / loss_steps as f64
        };
        epoch_reports.push(ReplayDaggerEpoch {
            epoch: epoch + 1,
            decisions,
            labelled,
            mean_rounds,
            wins,
            clears0,
            mean_loss,
        });
    }

    if total_labelled == 0 {
        return Err(MlpError::NoSamples(
            "replay DAgger collected no labelled decision across all epochs".to_owned(),
        ));
    }

    // Evaluate the final post-update weights on `seeds` (pure student, `teacher_force_prob = 0.0`)
    // so `train_replay_dagger_with` always returns the highest-scoring `(clears0, wins,
    // mean_rounds_x100)` post-update epoch rather than a collapsed final epoch.
    let final_params: Vec<ParamRow> = trainer.params();
    let final_policy = CpuPolicy::from_params(&final_params)?;
    let final_episodes: Vec<DaggerEpisode> = pool.install(|| {
        seeds
            .par_iter()
            .map(|seed| {
                let mut sim = make(*seed);
                rollout_dagger_episode(
                    &mut sim,
                    &final_policy,
                    *seed,
                    config.epochs,
                    config,
                    0.0,
                    &|_obs, _legal| None,
                )
            })
            .collect::<Result<Vec<_>, MlpError>>()
    })?;
    let mut final_wins = 0usize;
    let mut final_clears0 = 0usize;
    let mut final_rounds_sum = 0.0f64;
    for ep in &final_episodes {
        final_rounds_sum += f64::from(ep.rounds);
        if ep.won {
            final_wins += 1;
        }
        if ep.clears0 {
            final_clears0 += 1;
        }
    }
    let final_mean_rounds = final_rounds_sum / seeds.len() as f64;
    let final_rank = dagger_rank(final_clears0, final_wins, final_mean_rounds);

    let (chosen_params, best_epoch) = match best_candidate {
        Some((best_rank, epoch_idx, params)) if best_rank > final_rank => (params, epoch_idx),
        _ => (final_params, config.epochs),
    };

    let mut provenance = TrainProvenance::now("train-mlp --replay-dagger");
    provenance.episodes = seeds.len();
    provenance.bc_episodes = seeds.len();
    provenance.bc_epochs = config.epochs;
    provenance.learning_rate = Some(config.learning_rate);
    provenance.device = device_label.to_owned();
    let checkpoint = Checkpoint::new(chosen_params, provenance);
    Ok((
        checkpoint,
        ReplayDaggerReport {
            device: device_label.to_owned(),
            epochs: epoch_reports,
            best_epoch,
            final_mean_rounds,
            final_wins,
            final_clears0,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use or_ordr_learn::{ActionId, Observation, Sim, StepInfo, StepResult};

    /// Two real action tokens, always one decision: the log tells the policy which one to prefer.
    ///
    /// The tokens are real ones (`advance`, `buy_supply`) because `feature_vector` marks the action
    /// kind with a one-hot: two made-up tokens would produce two identical all-zero rows, every
    /// logit would stay equal, and the cross-entropy would sit at `ln 2` no matter what the weights
    /// did. That is a property of the feature map, not of the learner, and the test has to respect it.
    struct TwoWay;
    impl Sim for TwoWay {
        fn observe(&mut self) -> Observation {
            Observation {
                gold: 250.0,
                wood: 4.0,
                round: 3.0,
                ..Observation::default()
            }
        }
        fn legal_actions(&mut self) -> Vec<ActionId> {
            vec![ActionId::from("advance"), ActionId::from("buy_supply")]
        }
        fn step(&mut self, _action: ActionId) -> StepResult {
            StepResult {
                reward: 0.0,
                done: true,
                info: StepInfo {
                    accepted: true,
                    won: false,
                    lost: false,
                },
            }
        }
        fn reset(&mut self, _seed: u64) {}
    }

    fn logs(count: usize) -> Vec<ActionLog> {
        (0..count)
            .map(|index| {
                ActionLog::new(
                    "easy",
                    2000 + index as u64,
                    vec!["buy_supply".to_owned()],
                )
            })
            .collect()
    }

    #[test]
    fn cross_entropy_falls_and_the_accuracy_rises_on_a_fixed_target() {
        let config = BcConfig {
            epochs: 8,
            minibatch: 8,
            learning_rate: 1.0e-2,
            ..BcConfig::default()
        };
        let (_checkpoint, report) =
            train_bc(&logs(16), &config, &ResolvedDevice::Cpu, None, |_seed| {
                TwoWay
            })
            .expect("bc");
        assert_eq!(report.samples, 16);
        assert_eq!(report.skipped_episodes, 0);
        assert!(
            report.last_loss() < report.first_loss(),
            "loss must fall: {:?}",
            report.loss_by_epoch
        );
        assert!(
            report.accuracy_by_epoch.last().copied().unwrap_or(0.0) >= 0.9,
            "accuracy {:?}",
            report.accuracy_by_epoch
        );
    }

    #[test]
    fn an_illegal_token_skips_its_episode_instead_of_shifting_the_labels() {
        let mut bad = logs(4);
        bad[1].actions = vec!["not_an_action".to_owned()];
        let config = BcConfig {
            epochs: 1,
            ..BcConfig::default()
        };
        let (_checkpoint, report) =
            train_bc(&bad, &config, &ResolvedDevice::Cpu, None, |_seed| TwoWay).expect("bc");
        assert_eq!(report.skipped_episodes, 1);
        assert_eq!(report.samples, 3);
    }

    #[test]
    fn an_empty_log_file_is_refused() {
        let logs: Vec<ActionLog> = Vec::new();
        let config = BcConfig {
            epochs: 1,
            ..BcConfig::default()
        };
        let error =
            train_bc(&logs, &config, &ResolvedDevice::Cpu, None, |_seed| TwoWay).unwrap_err();
        assert!(matches!(error, MlpError::NoSamples(_)));
    }

    /// Two decisions per episode: the state moves between them, so a two-token log replays in full.
    ///
    /// Both tokens are real action kinds, for the reason `TwoWay` documents.
    struct TwoStep {
        steps: usize,
    }

    impl Sim for TwoStep {
        fn observe(&mut self) -> Observation {
            Observation {
                gold: 250.0 - self.steps as f64,
                wood: 4.0,
                round: 3.0,
                ..Observation::default()
            }
        }
        fn legal_actions(&mut self) -> Vec<ActionId> {
            vec![ActionId::from("advance"), ActionId::from("buy_supply")]
        }
        fn step(&mut self, _action: ActionId) -> StepResult {
            self.steps += 1;
            StepResult {
                reward: 0.0,
                done: self.steps >= 2,
                info: StepInfo {
                    accepted: true,
                    won: false,
                    lost: false,
                },
            }
        }
        fn reset(&mut self, _seed: u64) {
            self.steps = 0;
        }
    }

    /// A temp path that is unique per test, so parallel tests cannot read each other's file.
    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("ordr-mlp-bc-{}-{name}.jsonl", std::process::id()))
    }

    #[test]
    fn a_label_mask_moves_the_filler_but_does_not_train_on_it() {
        let mut dataset = logs(2);
        for log in dataset.iter_mut() {
            log.actions = vec!["advance".to_owned(), "buy_supply".to_owned()];
            // The `advance` only plays the round; the recorded target is `buy_supply`.
            log.labels = Some(vec![false, true]);
        }
        let config = BcConfig {
            epochs: 4,
            minibatch: 2,
            learning_rate: 1.0e-2,
            ..BcConfig::default()
        };
        let (_checkpoint, report) = train_bc(
            &dataset,
            &config,
            &ResolvedDevice::Cpu,
            None,
            |_seed| TwoStep { steps: 0 },
        )
        .expect("bc");
        assert_eq!(report.decisions, 4, "both actions were replayed");
        assert_eq!(report.filler, 2, "one masked decision per episode");
        assert_eq!(report.samples, 2, "only the targets train");
        assert!(
            report.last_loss() <= report.first_loss(),
            "loss: {:?}",
            report.loss_by_epoch
        );
    }

    #[test]
    fn a_dataset_whose_every_decision_is_masked_has_no_target() {
        let mut dataset = logs(2);
        for log in dataset.iter_mut() {
            log.actions = vec!["advance".to_owned(), "buy_supply".to_owned()];
            log.labels = Some(vec![false, false]);
        }
        let config = BcConfig {
            epochs: 1,
            ..BcConfig::default()
        };
        let error = train_bc(
            &dataset,
            &config,
            &ResolvedDevice::Cpu,
            None,
            |_seed| TwoStep { steps: 0 },
        )
        .unwrap_err();
        match error {
            MlpError::NoSamples(message) => {
                assert!(message.contains("masked out"), "{message}");
            }
            other => panic!("expected NoSamples, got {other:?}"),
        }
    }

    #[test]
    fn a_written_dataset_reads_back_with_its_mask_and_mode() {
        let path = temp_path("round-trip");
        let logs = vec![
            ActionLog {
                difficulty: "악몽(이세계)".to_owned(),
                mode: "isekai".to_owned(),
                seed: 2000,
                actions: vec!["advance".to_owned(), "buy_supply".to_owned()],
                labels: Some(vec![false, true]),
            },
            ActionLog::new("easy", 2001, vec!["advance".to_owned()]),
        ];
        write_action_log(&path, &logs).expect("write");
        let loaded = load_action_log(&path).expect("read");
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded, logs);
        assert_eq!(loaded[0].target_count(), 1);
        assert_eq!(loaded[0].mode, "isekai");
        // An unmasked log keeps every action as a target, as `--dump-actions` writes it.
        assert_eq!(loaded[1].target_count(), 1);
        assert!(loaded[1].labels.is_none());
    }

    #[test]
    fn a_mask_of_the_wrong_length_is_refused_by_line() {
        let path = temp_path("bad-mask");
        std::fs::write(
            &path,
            "{\"seed\":2000,\"actions\":[\"advance\",\"buy_supply\"],\"labels\":[true]}\n",
        )
        .expect("write");
        let error = load_action_log(&path).unwrap_err();
        let _ = std::fs::remove_file(&path);
        match error {
            MlpError::Config(message) => {
                assert!(message.contains("label mask"), "{message}");
            }
            other => panic!("expected Config, got {other:?}"),
        }
    }

    #[test]
    fn replay_dagger_reduces_soft_cross_entropy_loss_on_fixture_sim() {
        /// A three-round sim with two real action kinds (`advance` and `buy_supply`) so the
        /// feature rows are distinct and soft cross-entropy can genuinely decrease.
        struct DaggerFixture {
            round: u32,
            gold: f64,
            steps: usize,
        }

        impl Sim for DaggerFixture {
            fn observe(&mut self) -> Observation {
                Observation {
                    gold: self.gold,
                    wood: 4.0,
                    round: f64::from(self.round),
                    ..Observation::default()
                }
            }
            fn legal_actions(&mut self) -> Vec<ActionId> {
                vec![ActionId::from("advance"), ActionId::from("buy_supply")]
            }
            fn step(&mut self, action: ActionId) -> StepResult {
                self.steps += 1;
                if action.as_str() == "advance" {
                    self.round += 1;
                } else {
                    // Spending gold moves `DecisionKey`, so `buy_supply` stays productive and is
                    // not masked as a free-action loop.
                    self.gold = (self.gold - 10.0).max(0.0);
                }
                let done = self.round >= 4 || self.steps >= 6;
                StepResult {
                    reward: if done { 1.0 } else { 0.0 },
                    done,
                    info: StepInfo {
                        accepted: true,
                        won: self.round >= 4,
                        lost: done && self.round < 4,
                    },
                }
            }
            fn reset(&mut self, _seed: u64) {
                self.round = 1;
                self.gold = 250.0;
                self.steps = 0;
            }
        }

        let seeds: Vec<u64> = (2000..2012).collect();
        let config = ReplayDaggerConfig {
            epochs: 6,
            minibatch: 8,
            learning_rate: 1.0e-2,
            max_steps: 16,
            teacher_force_prob: 0.5,
            seed: 42,
            ..ReplayDaggerConfig::default()
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .expect("pool");
        let (checkpoint, report) = train_replay_dagger(
            &seeds,
            &config,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            |_seed| DaggerFixture {
                round: 1,
                gold: 250.0,
                steps: 0,
            },
            |_obs, legal| {
                // Soft target: 0.85 on `buy_supply`, 0.15 on `advance` when both are legal.
                let mut dist = Vec::new();
                for (idx, action) in legal.iter().enumerate() {
                    if action.as_str() == "buy_supply" {
                        dist.push((idx, 0.85));
                    } else if action.as_str() == "advance" {
                        dist.push((idx, 0.15));
                    }
                }
                if dist.is_empty() { None } else { Some(dist) }
            },
        )
        .expect("replay dagger");

        assert_eq!(report.epochs.len(), 6);
        assert!(
            report.epochs.iter().all(|ep| ep.labelled > 0 && ep.decisions >= ep.labelled),
            "{:?}",
            report.epochs
        );
        assert!(
            report.last_loss() < report.first_loss(),
            "soft cross-entropy must fall: {:?}",
            report.epochs
        );
        // The soft target's own entropy H([0.85, 0.15]) ≈ 0.4227 is the theoretical floor;
        // cross-entropy must approach it closely without going negative.
        assert!(report.last_loss() > 0.40 && report.last_loss() < 0.60, "{:?}", report.epochs);
        assert_eq!(checkpoint.provenance.bc_episodes, seeds.len());
        assert_eq!(checkpoint.provenance.bc_epochs, config.epochs);
    }

    #[test]
    fn replay_dagger_refuses_empty_seeds_or_unlabelled_runs() {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let cfg = ReplayDaggerConfig {
            epochs: 1,
            max_steps: 4,
            ..ReplayDaggerConfig::default()
        };
        assert!(matches!(
            train_replay_dagger(
                &[],
                &cfg,
                &pool,
                &ResolvedDevice::Cpu,
                None,
                |_seed| TwoWay,
                |_obs, _legal| Some(vec![(0, 1.0)]),
            ),
            Err(MlpError::Config(_))
        ));
        assert!(matches!(
            train_replay_dagger(
                &[2000],
                &cfg,
                &pool,
                &ResolvedDevice::Cpu,
                None,
                |_seed| TwoWay,
                |_obs, _legal| None,
            ),
            Err(MlpError::NoSamples(_))
        ));
    }

    #[test]
    fn replay_dagger_advances_cleanly_when_primary_exhausted_and_caps_pure_advance_samples() {
        use or_ordr_learn::bc::{OrderMap, ReplayOrder, ReplayTimeline, TimelineBuckets};

        /// A simulator where each round starts with 100 gold (`buy_h06f` costs 100 gold) and
        /// always offers 20 `stop:<uid>` positioning actions plus `advance` and `noop`.
        struct SpendThenAdvanceSim {
            round: u32,
            gold: f64,
            steps: usize,
        }

        impl Sim for SpendThenAdvanceSim {
            fn observe(&mut self) -> Observation {
                Observation {
                    round: f64::from(self.round),
                    gold: self.gold,
                    army_size: 20.0,
                    ..Observation::default()
                }
            }
            fn legal_actions(&mut self) -> Vec<ActionId> {
                let mut actions = vec![ActionId::from("noop"), ActionId::from("advance")];
                if self.gold >= 100.0 {
                    actions.push(ActionId::from("buy_h06f"));
                }
                for uid in 1..=20 {
                    actions.push(ActionId::new(format!("stop:{uid}")));
                }
                actions
            }
            fn step(&mut self, action: ActionId) -> StepResult {
                self.steps += 1;
                if action.as_str() == "buy_h06f" {
                    self.gold = (self.gold - 100.0).max(0.0);
                } else if action.as_str() == "advance" {
                    self.round += 1;
                    self.gold = 100.0;
                }
                let done = self.round >= 5 || self.steps >= 32;
                StepResult {
                    reward: if self.round >= 5 { 1.0 } else { 0.0 },
                    done,
                    info: StepInfo {
                        accepted: true,
                        won: self.round >= 5,
                        lost: done && self.round < 5,
                    },
                }
            }
            fn reset(&mut self, _seed: u64) {
                self.round = 1;
                self.gold = 100.0;
                self.steps = 0;
            }
        }

        let timelines = vec![ReplayTimeline::from_orders(
            "fixture",
            vec![ReplayOrder {
                time_ms: 500,
                player_id: 0,
                order: "h06F".to_owned(),
            }],
        )
        .with_army_orders(
            (0..50)
                .map(|i| ReplayOrder {
                    time_ms: 1_000 + i * 50,
                    player_id: 0,
                    order: "holdposition".to_owned(),
                })
                .collect(),
        )];
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let map = OrderMap::simulator_with_all_orders();
        let seeds: Vec<u64> = (2000..2004).collect();
        let config = ReplayDaggerConfig {
            epochs: 4,
            minibatch: 4,
            learning_rate: 1.0e-2,
            max_steps: 32,
            teacher_force_prob: 0.5,
            seed: 99,
            ..ReplayDaggerConfig::default()
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .expect("pool");
        let (_checkpoint, report) = train_replay_dagger(
            &seeds,
            &config,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            |_seed| SpendThenAdvanceSim {
                round: 1,
                gold: 100.0,
                steps: 0,
            },
            |obs, legal| {
                let round = obs.round.max(0.0) as u32;
                buckets.soft_primary_or_advance(
                    round,
                    &map,
                    legal,
                    3,
                    0.5,
                    or_ordr_learn::bc::DEFAULT_ADVANCE_RESERVE,
                )
            },
        )
        .expect("replay dagger with soft_primary_or_advance");

        // Every epoch must reach round 5 across all 4 seeds without collapsing into `stop:*` loops!
        for ep in &report.epochs {
            assert!(
                ep.mean_rounds >= 4.5,
                "mean_rounds must stay high instead of collapsing into stop:*: {ep:?}"
            );
            assert_eq!(ep.wins, seeds.len(), "all episodes must reach round 5: {ep:?}");
        }
        assert!(
            report.last_loss() < report.first_loss(),
            "soft cross-entropy must fall: {:?}",
            report.epochs
        );

        // Now verify the per-round pure-"advance" cap when multiple pure-"advance" decisions occur
        // in the same round (e.g. `round_primary_taken == 0` while an unmapped primary action and
        // `noop` are legal).
        struct MultiStepAdvanceSim {
            steps_in_round: usize,
            round: u32,
        }
        impl Sim for MultiStepAdvanceSim {
            fn observe(&mut self) -> Observation {
                Observation {
                    round: f64::from(self.round),
                    gold: 0.0,
                    ..Observation::default()
                }
            }
            fn legal_actions(&mut self) -> Vec<ActionId> {
                // `select_wisp:h06A` keeps `any_primary_legal == true` while `round_primary_taken == 0`.
                vec![
                    ActionId::from("noop"),
                    ActionId::from("select_wisp:h06A"),
                    ActionId::from("advance"),
                ]
            }
            fn step(&mut self, _action: ActionId) -> StepResult {
                self.steps_in_round += 1;
                let done = self.steps_in_round >= 4;
                StepResult {
                    reward: 0.0,
                    done,
                    info: StepInfo {
                        accepted: true,
                        won: false,
                        lost: done,
                    },
                }
            }
            fn reset(&mut self, _seed: u64) {
                self.steps_in_round = 0;
                self.round = 1;
            }
        }

        let single_cfg = ReplayDaggerConfig {
            epochs: 1,
            minibatch: 2,
            learning_rate: 1.0e-3,
            max_steps: 8,
            teacher_force_prob: 1.0,
            seed: 7,
            ..ReplayDaggerConfig::default()
        };
        let (_ckpt, cap_report) = train_replay_dagger(
            &[2000],
            &single_cfg,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            |_seed| MultiStepAdvanceSim {
                steps_in_round: 0,
                round: 1,
            },
            |_obs, legal| {
                let adv_idx = legal.iter().position(|a| a.as_str() == "advance")?;
                Some(vec![(adv_idx, 1.0)])
            },
        )
        .expect("pure advance cap");
        assert_eq!(cap_report.epochs[0].decisions, 4);
        assert_eq!(
            cap_report.epochs[0].labelled, 1,
            "pure advance samples must be capped at 1 per round per episode"
        );
    }

    #[test]
    fn replay_dagger_keeps_best_epoch_weights_when_later_epoch_collapses() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        /// 1-decision sim where `buy_supply` clears (`won=true, line_count=0, round=10`) and
        /// `advance` loses immediately (`won=false, round=1`).
        struct WinOnBuySim {
            round: u32,
        }
        impl Sim for WinOnBuySim {
            fn observe(&mut self) -> Observation {
                Observation {
                    gold: 250.0,
                    wood: 4.0,
                    round: f64::from(self.round),
                    line_count: 0.0,
                    ..Observation::default()
                }
            }
            fn legal_actions(&mut self) -> Vec<ActionId> {
                vec![ActionId::from("advance"), ActionId::from("buy_supply")]
            }
            fn step(&mut self, action: ActionId) -> StepResult {
                let won = action.as_str() == "buy_supply";
                if won {
                    self.round = 10;
                }
                StepResult {
                    reward: if won { 1.0 } else { -1.0 },
                    done: true,
                    info: StepInfo {
                        accepted: true,
                        won,
                        lost: !won,
                    },
                }
            }
            fn reset(&mut self, _seed: u64) {
                self.round = 1;
            }
        }

        let seeds: Vec<u64> = (2000..2016).collect();
        let config = ReplayDaggerConfig {
            epochs: 4,
            minibatch: 4,
            learning_rate: 5.0e-2,
            max_steps: 4,
            teacher_force_prob: 0.0,
            max_pure_advance_frac: 1.0,
            seed: 123,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("pool");
        let calls = AtomicUsize::new(0);
        let (checkpoint, report) = train_replay_dagger(
            &seeds,
            &config,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            |_seed| WinOnBuySim { round: 1 },
            |_obs, legal| {
                // Epoch 0 (first 16 calls): teach `buy_supply` (winning action).
                // Epochs 1..3 (calls >= 16): poison with `advance` so the final epoch collapses.
                let n = calls.fetch_add(1, Ordering::Relaxed);
                let target_tok = if n < 16 { "buy_supply" } else { "advance" };
                let idx = legal.iter().position(|a| a.as_str() == target_tok)?;
                Some(vec![(idx, 1.0)])
            },
        )
        .expect("replay dagger best epoch");

        // Epoch 2's rollout measured post-epoch-1 weights (trained on `buy_supply`) and cleared
        // all/nearly all seeds, whereas the final epoch collapsed under poisoned `advance` labels.
        assert!(
            report.epochs[1].clears0 > report.final_clears0,
            "final epoch must have collapsed compared to post-epoch-1: {report:?}"
        );
        assert_eq!(
            report.best_epoch, 1,
            "best-epoch selector must keep post-epoch-1 instead of collapsed final epoch: {report:?}"
        );

        // Verify the returned checkpoint actually prefers `buy_supply` over `advance`.
        let policy = CpuPolicy::from_params(&checkpoint.params).expect("cpu policy");
        let mut sim = WinOnBuySim { round: 1 };
        let obs = sim.observe();
        let legal = sim.legal_actions();
        let state = compute_state_features(&obs);
        let features = decision_features(&state, &obs, &legal).expect("features");
        let mut scratch = PolicyScratch::new();
        policy
            .logits_into(&features, &mut scratch)
            .expect("logits");
        assert!(
            scratch.logits[1] > scratch.logits[0],
            "returned checkpoint must prefer buy_supply over advance: logits={:?}",
            scratch.logits
        );
    }

    #[test]
    fn replay_dagger_caps_pure_advance_fraction_and_never_overlabels_advance_with_open_wisp_or_fuse()
    {
        use or_ordr_learn::bc::{
            OrderMap, ReplayOrder, ReplayTimeline, TimelineBuckets, DEFAULT_ADVANCE_RESERVE,
        };

        /// 20-round sim where each round has 1 primary buy (`buy_h06f`) followed by `advance`.
        struct TwentyRoundSim {
            round: u32,
            gold: f64,
        }
        impl Sim for TwentyRoundSim {
            fn observe(&mut self) -> Observation {
                Observation {
                    round: f64::from(self.round),
                    gold: self.gold,
                    ..Observation::default()
                }
            }
            fn legal_actions(&mut self) -> Vec<ActionId> {
                let mut actions = vec![ActionId::from("advance")];
                if self.gold >= 100.0 {
                    actions.push(ActionId::from("buy_h06f"));
                }
                actions
            }
            fn step(&mut self, action: ActionId) -> StepResult {
                if action.as_str() == "buy_h06f" {
                    self.gold = 0.0;
                } else if action.as_str() == "advance" {
                    self.round += 1;
                    self.gold = 100.0;
                }
                let done = self.round > 20;
                StepResult {
                    reward: if done { 1.0 } else { 0.0 },
                    done,
                    info: StepInfo {
                        accepted: true,
                        won: done,
                        lost: false,
                    },
                }
            }
            fn reset(&mut self, _seed: u64) {
                self.round = 1;
                self.gold = 100.0;
            }
        }

        let timelines = vec![ReplayTimeline::from_orders(
            "fixture",
            vec![ReplayOrder {
                time_ms: 500,
                player_id: 0,
                order: "h06F".to_owned(),
            }],
        )];
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let map = OrderMap::simulator_with_all_orders();
        let config = ReplayDaggerConfig {
            epochs: 1,
            minibatch: 8,
            learning_rate: 1.0e-3,
            max_steps: 100,
            teacher_force_prob: 1.0,
            max_pure_advance_frac: DEFAULT_MAX_PURE_ADVANCE_FRAC,
            seed: 55,
        };
        let device = Device::<CpuAutodiff>::default();
        let model: PolicyValueNet<CpuAutodiff> = PolicyValueNet::new(&device);
        let params = model.valid().params();
        let policy = CpuPolicy::from_params(&params).expect("policy");
        let mut sim = TwentyRoundSim {
            round: 1,
            gold: 100.0,
        };
        let ep = rollout_dagger_episode(&mut sim, &policy, 2000, 0, &config, 1.0, &|obs, legal| {
            buckets.soft_primary_or_advance_obs(
                obs,
                &map,
                legal,
                3,
                1.0,
                DEFAULT_ADVANCE_RESERVE,
            )
        })
        .expect("rollout");

        // 20 primary buy samples + at most floor(20 * 0.15 / 0.85) = 3 pure-advance samples.
        let pure_adv = ep
            .samples
            .iter()
            .filter(|s| s.targets.len() == 1 && s.features.len() == 1)
            .count();
        assert_eq!(ep.samples.len() - pure_adv, 20, "all 20 primary samples kept");
        assert!(
            pure_adv <= 3,
            "pure advance samples must be capped to <= 3 (got {pure_adv} of {})",
            ep.samples.len()
        );
        assert!(
            (pure_adv as f64) / (ep.samples.len() as f64) <= DEFAULT_MAX_PURE_ADVANCE_FRAC + 1e-9,
            "pure advance fraction must stay <= 0.15: {pure_adv}/{}",
            ep.samples.len()
        );

        // Now verify `open_wisp` and `fuse:*` prevent `advance` from EVER being labelled when the
        // replay bucket has no matching orders for them.
        struct WispAndFuseSim {
            step_idx: usize,
        }
        impl Sim for WispAndFuseSim {
            fn observe(&mut self) -> Observation {
                Observation {
                    round: 1.0,
                    held_wisps: if self.step_idx == 0 { 1.0 } else { 0.0 },
                    gold: 100.0 - (self.step_idx as f64) * 10.0,
                    ..Observation::default()
                }
            }
            fn legal_actions(&mut self) -> Vec<ActionId> {
                match self.step_idx {
                    0 => vec![ActionId::from("advance"), ActionId::from("open_wisp")],
                    _ => vec![ActionId::from("advance"), ActionId::from("fuse:A005")],
                }
            }
            fn step(&mut self, _action: ActionId) -> StepResult {
                self.step_idx += 1;
                StepResult {
                    reward: 0.0,
                    done: self.step_idx >= 3,
                    info: StepInfo {
                        accepted: true,
                        won: false,
                        lost: self.step_idx >= 3,
                    },
                }
            }
            fn reset(&mut self, _seed: u64) {
                self.step_idx = 0;
            }
        }

        let mut wf_sim = WispAndFuseSim { step_idx: 0 };
        let wf_ep =
            rollout_dagger_episode(&mut wf_sim, &policy, 2001, 0, &config, 1.0, &|obs, legal| {
                buckets.soft_primary_or_advance_obs(
                    obs,
                    &map,
                    legal,
                    3,
                    1.0,
                    DEFAULT_ADVANCE_RESERVE,
                )
            })
            .expect("wisp and fuse rollout");
        // Step 0 (`open_wisp`) is labelled directly as index 1 (`open_wisp`); steps 1-2
        // (`fuse:A005`) are unlabelled (`None`), so ZERO samples ever label index 0 (`advance`).
        assert_eq!(wf_ep.samples.len(), 1, "only open_wisp step is labelled");
        assert_eq!(
            wf_ep.samples[0].targets,
            vec![(1, 1.0f32)],
            "must label open_wisp (idx 1), never advance (idx 0)"
        );
    }

    #[test]
    fn unobserved_replay_action_filter_remaps_features_preserves_targeted_and_drops_singletons() {
        // 1. Predicate checks: unobserved actions vs observable actions, and warehouse/alchemy
        // exclusion from `is_primary_action`.
        for tok in [
            "select_wisp:h001",
            "select_wisp:h06A",
            "open_evolution",
            "open_e015",
            "open_e016",
            "open_e017",
            "open_e019",
            "open_e01A",
            "open_e01A:mc",
            "open_e01A:Gc",
            "open_e01A:rc",
            "navi:UPo:1",
            "navi:gPo:2",
            "navi:random",
            "hidden:door",
            "hidden:seaking",
            "hidden:admiral",
        ] {
            assert!(
                is_unobserved_replay_action(tok),
                "{tok} must be classified as unobserved"
            );
        }
        for tok in [
            "advance",
            "noop",
            "open_wisp",
            "open_chest",
            "buy_h06f",
            "fuse:A005",
            "gamble_h06B",
            "ascend",
            "fortune",
            "alchemy:7",
        ] {
            assert!(
                !is_unobserved_replay_action(tok),
                "{tok} must NOT be classified as unobserved"
            );
        }
        for tok in [
            "warehouse:store:1",
            "warehouse:take:2",
            "warehouse:ao_toggle",
            "alchemy:7",
            "alchemy:12",
            "advance",
            "noop",
            "stop:1",
            "move:1:entry",
        ] {
            assert!(
                !is_primary_action(tok),
                "{tok} must NOT count as a primary action"
            );
        }
        for tok in ["buy_h06f", "fuse:A005", "gamble_h06B", "open_wisp"] {
            assert!(is_primary_action(tok), "{tok} must count as a primary action");
        }

        let obs = Observation {
            round: 2.0,
            gold: 200.0,
            wood: 3.0,
            held_wisps: 1.0,
            ..Observation::default()
        };
        let state = compute_state_features(&obs);

        // 2. Drops zero-mass unobserved actions (`select_wisp:*`, `open_evolution`,
        // `open_e015..e01A`, `navi:*`, `hidden:*`) and remaps both `FeatureRows` and
        // `target_dist` indices accurately.
        let allowed = vec![
            ActionId::from("advance"),
            ActionId::from("select_wisp:h001"),
            ActionId::from("open_evolution"),
            ActionId::from("buy_h06f"),
            ActionId::from("open_e015"),
            ActionId::from("open_e016"),
            ActionId::from("open_e017"),
            ActionId::from("open_e019"),
            ActionId::from("open_e01A:mc"),
            ActionId::from("navi:UPo:1"),
            ActionId::from("hidden:seaking"),
            ActionId::from("buy_supply"),
        ];
        let full_features = decision_features(&state, &obs, &allowed).expect("full features");
        let sample = filter_soft_bc_sample(
            full_features,
            &allowed,
            vec![(0, 0.01), (3, 0.79), (11, 0.20)],
        )
        .expect("filtered sample");
        let expected_kept = vec![
            ActionId::from("advance"),
            ActionId::from("buy_h06f"),
            ActionId::from("buy_supply"),
        ];
        let expected_features =
            decision_features(&state, &obs, &expected_kept).expect("expected features");
        assert_eq!(sample.features, expected_features);
        assert_eq!(sample.targets, vec![(0, 0.01), (1, 0.79), (2, 0.20)]);

        // 3. Preserves an unobserved action if it carries positive target mass.
        let full_features_2 = decision_features(&state, &obs, &allowed).expect("full features 2");
        let preserved = filter_soft_bc_sample(
            full_features_2,
            &allowed,
            vec![(1, 0.60), (3, 0.40)],
        )
        .expect("sample with targeted select_wisp");
        let expected_kept_2 = vec![
            ActionId::from("advance"),
            ActionId::from("select_wisp:h001"),
            ActionId::from("buy_h06f"),
            ActionId::from("buy_supply"),
        ];
        let expected_features_2 =
            decision_features(&state, &obs, &expected_kept_2).expect("expected features 2");
        assert_eq!(preserved.features, expected_features_2);
        assert_eq!(preserved.targets, vec![(1, 0.60), (2, 0.40)]);

        // 4. Drops degenerate `< 2`-row samples (e.g. only 1 observable action remains after
        // stripping unobserved actions).
        let singleton_allowed = vec![
            ActionId::from("advance"),
            ActionId::from("select_wisp:h001"),
            ActionId::from("open_evolution"),
        ];
        let singleton_features =
            decision_features(&state, &obs, &singleton_allowed).expect("singleton features");
        assert!(
            filter_soft_bc_sample(singleton_features, &singleton_allowed, vec![(0, 1.0)]).is_none(),
            "must skip sample when fewer than 2 rows remain after unobserved filtering"
        );
    }

    #[test]
    fn replay_dagger_masks_unobserved_select_wisp_without_suppressing_its_logit() {
        /// Multi-step sim that optionally exposes `select_wisp:h001` alongside `advance` and
        /// `buy_supply`.
        struct WispMaskSim {
            include_select_wisp: bool,
            gold: f64,
            steps: usize,
        }

        impl Sim for WispMaskSim {
            fn observe(&mut self) -> Observation {
                Observation {
                    round: 2.0,
                    gold: self.gold,
                    wood: 4.0,
                    held_wisps: if self.include_select_wisp { 1.0 } else { 0.0 },
                    ..Observation::default()
                }
            }
            fn legal_actions(&mut self) -> Vec<ActionId> {
                let mut actions = vec![ActionId::from("advance"), ActionId::from("buy_supply")];
                if self.include_select_wisp {
                    actions.push(ActionId::from("select_wisp:h001"));
                }
                actions
            }
            fn step(&mut self, action: ActionId) -> StepResult {
                self.steps += 1;
                if action.as_str() == "buy_supply" {
                    self.gold = (self.gold - 10.0).max(0.0);
                }
                let done = self.steps >= 3;
                StepResult {
                    reward: if done { 1.0 } else { 0.0 },
                    done,
                    info: StepInfo {
                        accepted: true,
                        won: done,
                        lost: false,
                    },
                }
            }
            fn reset(&mut self, _seed: u64) {
                self.gold = 250.0;
                self.steps = 0;
            }
        }

        let device = Device::<CpuAutodiff>::default();
        let init_model: PolicyValueNet<CpuAutodiff> = PolicyValueNet::new(&device);
        let init_ckpt = Checkpoint::new(init_model.valid().params(), TrainProvenance::now("test"));
        let seeds: Vec<u64> = (2000..2024).collect();
        let config = ReplayDaggerConfig {
            epochs: 1,
            minibatch: 4,
            learning_rate: 2.0e-2,
            max_steps: 8,
            teacher_force_prob: 1.0,
            max_pure_advance_frac: 1.0,
            seed: 777,
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .expect("pool");
        let labeler = |_obs: &Observation, legal: &[ActionId]| -> Option<Vec<(usize, f32)>> {
            let adv = legal.iter().position(|a| a.as_str() == "advance")?;
            let buy = legal.iter().position(|a| a.as_str() == "buy_supply")?;
            Some(vec![(adv, 0.01), (buy, 0.99)])
        };

        // First confirm directly that `rollout_dagger_episode` strips `select_wisp:h001` from
        // every collected `SoftBcSample`.
        let init_policy = CpuPolicy::from_params(&init_ckpt.params).expect("init policy");
        let mut probe_sim = WispMaskSim {
            include_select_wisp: true,
            gold: 250.0,
            steps: 0,
        };
        let ep = rollout_dagger_episode(&mut probe_sim, &init_policy, 2000, 0, &config, 1.0, &labeler)
            .expect("probe rollout");
        assert_eq!(ep.samples.len(), 3);
        assert!(
            ep.samples.iter().all(|s| s.features.len() == 2),
            "every SoftBcSample must exclude unobserved select_wisp:h001"
        );

        // Now run `train_replay_dagger` on two sims that differ ONLY by whether `select_wisp:h001`
        // is legal (with identical observation template by matching held_wisps=1.0 in both).
        struct SameObsWispSim {
            include_select_wisp: bool,
            gold: f64,
            steps: usize,
        }
        impl Sim for SameObsWispSim {
            fn observe(&mut self) -> Observation {
                Observation {
                    round: 2.0,
                    gold: self.gold,
                    wood: 4.0,
                    held_wisps: 1.0,
                    ..Observation::default()
                }
            }
            fn legal_actions(&mut self) -> Vec<ActionId> {
                let mut actions = vec![ActionId::from("advance"), ActionId::from("buy_supply")];
                if self.include_select_wisp {
                    actions.push(ActionId::from("select_wisp:h001"));
                }
                actions
            }
            fn step(&mut self, action: ActionId) -> StepResult {
                self.steps += 1;
                if action.as_str() == "buy_supply" {
                    self.gold = (self.gold - 10.0).max(0.0);
                }
                let done = self.steps >= 3;
                StepResult {
                    reward: if done { 1.0 } else { 0.0 },
                    done,
                    info: StepInfo {
                        accepted: true,
                        won: done,
                        lost: false,
                    },
                }
            }
            fn reset(&mut self, _seed: u64) {
                self.gold = 250.0;
                self.steps = 0;
            }
        }

        let (ckpt_without, _) = train_replay_dagger(
            &seeds,
            &config,
            &pool,
            &ResolvedDevice::Cpu,
            Some(&init_ckpt),
            |_seed| SameObsWispSim {
                include_select_wisp: false,
                gold: 250.0,
                steps: 0,
            },
            labeler,
        )
        .expect("train without select_wisp");

        let (ckpt_with, _) = train_replay_dagger(
            &seeds,
            &config,
            &pool,
            &ResolvedDevice::Cpu,
            Some(&init_ckpt),
            |_seed| SameObsWispSim {
                include_select_wisp: true,
                gold: 250.0,
                steps: 0,
            },
            labeler,
        )
        .expect("train with select_wisp");

        // Evaluate both trained policies on `[advance, buy_supply, select_wisp:h001]`.
        let eval_obs = Observation {
            round: 2.0,
            gold: 250.0,
            wood: 4.0,
            held_wisps: 1.0,
            ..Observation::default()
        };
        let eval_legal = vec![
            ActionId::from("advance"),
            ActionId::from("buy_supply"),
            ActionId::from("select_wisp:h001"),
        ];
        let eval_state = compute_state_features(&eval_obs);
        let eval_features =
            decision_features(&eval_state, &eval_obs, &eval_legal).expect("eval features");

        let mut scratch_without = PolicyScratch::new();
        CpuPolicy::from_params(&ckpt_without.params)
            .expect("policy without")
            .logits_into(&eval_features, &mut scratch_without)
            .expect("logits without");
        let mut scratch_with = PolicyScratch::new();
        CpuPolicy::from_params(&ckpt_with.params)
            .expect("policy with")
            .logits_into(&eval_features, &mut scratch_with)
            .expect("logits with");

        // Training must genuinely learn `buy_supply > advance`, AND the presence of unlabelled
        // `select_wisp:h001` must produce zero cross-entropy suppression on `select_wisp:h001`.
        assert!(
            scratch_with.logits[1] > scratch_with.logits[0] + 1.0,
            "policy must learn buy_supply >> advance: {:?}",
            scratch_with.logits
        );
        assert!(
            (scratch_with.logits[2] - scratch_without.logits[2]).abs() < 1e-5,
            "select_wisp:h001 must receive zero cross-entropy penalty: with={:?} vs without={:?}",
            scratch_with.logits,
            scratch_without.logits
        );
    }
}
