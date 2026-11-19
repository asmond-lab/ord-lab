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

use burn::module::AutodiffModule;
use burn::optim::AdamConfig;
use burn::prelude::*;
use burn::tensor::backend::AutodiffBackend;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use or_ordr_learn::{compute_state_features, Lcg, Sim};

use crate::batch::{build_payload_into, decision_features, StepSample};
use crate::net::{Checkpoint, CpuAutodiff, GpuAutodiff, ParamRow, PolicyValueNet, TrainProvenance};
use crate::ppo::bc_loss_once;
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
    let device = Device::<B>::default();
    let mut model: PolicyValueNet<B> = match init {
        Some(checkpoint) => PolicyValueNet::from_params(&checkpoint.params, &device)?,
        None => PolicyValueNet::new(&device),
    };
    let mut optimizer = AdamConfig::new().init::<B, PolicyValueNet<B>>();
    let mut rng = Lcg::new(config.seed);
    let mut loss_by_epoch = Vec::with_capacity(config.epochs);
    let mut accuracy_by_epoch = Vec::with_capacity(config.epochs);
    // One payload for every minibatch of every epoch: the host tensors are allocated once
    // (`batch::build_payload_into`).
    let mut payload = crate::Payload::empty();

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
            build_payload_into(&batch, &mut payload)?;
            // The value head is not trained by BC: there is no reward in an action log, and a
            // fabricated one would be exactly the designer signal the learning contract forbids.
            let (next_model, loss) = bc_loss_once(
                model,
                &mut optimizer,
                &payload,
                config.learning_rate,
                &device,
            )?;
            model = next_model;
            losses.push(loss);
            if let Some(accuracy) = batch_accuracy(&model.clone().valid(), &payload) {
                correct += (accuracy * payload.batch as f64).round() as usize;
                counted += payload.batch;
            }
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

    let params: Vec<ParamRow> = model.clone().valid().params();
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

/// How often the argmax of the current policy matches the recorded action.
fn batch_accuracy<B: Backend>(model: &PolicyValueNet<B>, payload: &crate::Payload) -> Option<f64> {
    let device = Device::<B>::default();
    let [batch, actions, width] = payload.shape();
    let rows: Tensor<B, 3> = Tensor::from_data(
        TensorData::new(payload.rows.clone(), [batch, actions, width]),
        &device,
    );
    let logits = model.logits(rows).reshape([batch, actions]);
    let pad: Tensor<B, 2, Bool> = Tensor::from_bool(
        TensorData::new(payload.pad.clone(), [batch, actions]),
        &device,
    );
    let logits = logits.mask_fill(pad, -1.0e9f32);
    let values = logits.into_data().convert::<f32>().to_vec::<f32>().ok()?;
    if values.len() != batch * actions {
        return None;
    }
    let mut correct = 0usize;
    for row in 0..batch {
        let base = row * actions;
        let mut best = 0usize;
        for column in 0..actions {
            if values[base + column] > values[base + best] {
                best = column;
            }
        }
        if best == payload.chosen[row] {
            correct += 1;
        }
    }
    Some(correct as f64 / batch as f64)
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
}
