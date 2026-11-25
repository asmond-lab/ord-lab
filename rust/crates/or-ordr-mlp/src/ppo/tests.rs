use super::*;
use or_ordr_learn::ActionId;

/// A two-action bandit: `advance` pays `+1`, `hold` pays `-1`. Not a model of ORDR; the smallest
/// environment on which a broken PPO wiring is visible.
pub(super) struct ToggleSim {
    pub(super) decided: bool,
}

impl Sim for ToggleSim {
    fn observe(&mut self) -> or_ordr_learn::Observation {
        or_ordr_learn::Observation::default()
    }
    fn legal_actions(&mut self) -> Vec<ActionId> {
        vec![ActionId::from("advance"), ActionId::from("hold")]
    }
    fn step(&mut self, action: ActionId) -> or_ordr_learn::StepResult {
        self.decided = true;
        let won = action.as_str() == "advance";
        or_ordr_learn::StepResult {
            reward: if won { 1.0 } else { -1.0 },
            done: true,
            info: or_ordr_learn::StepInfo {
                accepted: true,
                won,
                lost: !won,
            },
        }
    }
    fn reset(&mut self, _seed: u64) {
        self.decided = false;
    }
}

pub(super) fn run(spec: &MlpTrainSpec, config: &PpoConfig) -> TrainOutcome {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("pool");
    train_ppo(
        spec,
        config,
        &pool,
        &ResolvedDevice::Cpu,
        None,
        &mut TrainHooks::default(),
        |_seed| ToggleSim { decided: false },
    )
    .expect("train")
}

#[test]
fn ppo_updates_and_records_a_finite_loss() {
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001, 2002, 2003],
        episodes_per_update: 2,
        updates: 3,
        max_steps: 4,
        diagnostic_only: false,
        selection: None,
    };
    let config = PpoConfig {
        minibatch: 2,
        epochs: 2,
        ..PpoConfig::default()
    };
    let outcome = run(&spec, &config);
    let (checkpoint, report) = (&outcome.final_checkpoint, &outcome.report);
    assert_eq!(report.updates.len(), 3);
    for update in &report.updates {
        assert_eq!(update.episodes, 2);
        assert_eq!(update.usable_decisions, 2);
        assert!(update.policy_loss.is_finite(), "{update:?}");
        assert!(update.value_loss.is_finite(), "{update:?}");
        assert!(update.params_l2 > 0.0);
    }
    // The bandit is deterministic, so every episode returns exactly +1 or -1 and the mean over
    // the update is bounded by 1.
    for update in &report.updates {
        assert!(update.mean_return.abs() <= 1.0, "{update:?}");
        assert_eq!(update.wins + update.losses, update.episodes, "{update:?}");
    }
    let reloaded = Checkpoint::from_json(&checkpoint.to_json().expect("json")).expect("reload");
    assert_eq!(reloaded.params, checkpoint.params);
}

/// The checkpoint has to say which game it learned and what taught it before the reward did:
/// run #44262291808's `train-mlp-easy.json` recorded `bc_episodes: 0`, `bc_epochs: 0` and no
/// mode at all, so a reader of the file could not tell a warm-started `isekai` run from a bare
/// `off` one.
#[test]
fn the_checkpoint_records_its_mode_and_its_clone() {
    let mut clone = Checkpoint::new(
        CpuPolicy::fresh().expect("policy").params(),
        TrainProvenance::now("train-mlp --bc"),
    );
    clone.provenance.bc_episodes = 20;
    clone.provenance.bc_epochs = 4;
    clone.provenance.bc_dataset = Some("train-bc-easy-dataset.jsonl".to_owned());
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "isekai".to_owned(),
        seeds: vec![2000],
        episodes_per_update: 1,
        updates: 1,
        max_steps: 4,
        diagnostic_only: false,
        selection: None,
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("pool");
    let outcome = train_ppo(
        &spec,
        &PpoConfig::default(),
        &pool,
        &ResolvedDevice::Cpu,
        Some(&clone),
        &mut TrainHooks::default(),
        |_seed| ToggleSim { decided: false },
    )
    .expect("train");
    let checkpoint = &outcome.final_checkpoint;
    assert_eq!(checkpoint.provenance.command, "train-mlp");
    assert_eq!(checkpoint.provenance.mode, "isekai");
    assert_eq!(checkpoint.provenance.bc_episodes, 20);
    assert_eq!(checkpoint.provenance.bc_epochs, 4);
    assert_eq!(
        checkpoint.provenance.bc_dataset.as_deref(),
        Some("train-bc-easy-dataset.jsonl")
    );
    // And it survives the file, which is the only way a later stage or an eval reads it.
    let reloaded = Checkpoint::from_json(&checkpoint.to_json().expect("json")).expect("reload");
    assert_eq!(reloaded.provenance.mode, "isekai");
    assert_eq!(reloaded.provenance.bc_episodes, 20);
    assert_eq!(reloaded.provenance.bc_epochs, 4);
}

/// A run with no clone says so with zeros rather than leaving the reader to guess, and a
/// checkpoint written before the fields existed still loads.
#[test]
fn a_bare_run_records_no_clone_and_an_old_file_still_loads() {
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000],
        episodes_per_update: 1,
        updates: 1,
        max_steps: 4,
        diagnostic_only: false,
        selection: None,
    };
    let outcome = run(&spec, &PpoConfig::default());
    let checkpoint = &outcome.final_checkpoint;
    assert_eq!(checkpoint.provenance.mode, "off");
    assert_eq!(checkpoint.provenance.bc_episodes, 0);
    assert_eq!(checkpoint.provenance.bc_epochs, 0);
    assert!(checkpoint.provenance.bc_dataset.is_none());
    let mut value: serde_json::Value =
        serde_json::from_str(&checkpoint.to_json().expect("json")).expect("json");
    let provenance = value["provenance"].as_object_mut().expect("provenance");
    provenance.remove("mode");
    provenance.remove("bc_episodes");
    provenance.remove("bc_epochs");
    let old = Checkpoint::from_json(&value.to_string()).expect("an older file loads");
    assert_eq!(old.provenance.mode, "");
    assert_eq!(old.provenance.bc_episodes, 0);
}

#[test]
fn an_all_zero_reward_bandit_still_produces_a_value_target() {
    // Both actions lose, so every advantage is `-1 - V` and the value head still has signal.
    struct Loser;
    impl Sim for Loser {
        fn observe(&mut self) -> or_ordr_learn::Observation {
            or_ordr_learn::Observation::default()
        }
        fn legal_actions(&mut self) -> Vec<ActionId> {
            vec![ActionId::from("a"), ActionId::from("b")]
        }
        fn step(&mut self, _action: ActionId) -> or_ordr_learn::StepResult {
            or_ordr_learn::StepResult {
                reward: -1.0,
                done: true,
                info: or_ordr_learn::StepInfo {
                    accepted: true,
                    won: false,
                    lost: true,
                },
            }
        }
        fn reset(&mut self, _seed: u64) {}
    }
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000],
        episodes_per_update: 1,
        updates: 2,
        max_steps: 4,
        diagnostic_only: false,
        selection: None,
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("pool");
    let outcome = train_ppo(
        &spec,
        &PpoConfig::default(),
        &pool,
        &ResolvedDevice::Cpu,
        None,
        &mut TrainHooks::default(),
        |_seed| Loser,
    )
    .expect("train");
    let report = &outcome.report;
    assert_eq!(report.final_win_rate(), 0.0);
    assert!(report.updates.iter().all(|update| update.losses == 1));
}

#[test]
fn the_cpu_backend_is_what_the_tests_run_on() {
    let policy = CpuPolicy::fresh().expect("policy");
    let rows = vec![vec![0.25f32; or_ordr_learn::FEATURE_WIDTH]; 3];
    let params: Vec<ParamRow> = policy.params();
    assert_eq!(params.len(), 20);
    assert_eq!(policy.logits_of_rows(&rows).expect("logits").len(), 3);
}

/// A round clock only `advance` can move: `noop` is legal, is accepted, and changes nothing.
/// This is the shape `#44072617381` measured — 1200 decisions at round 1, never a round played.
pub(super) struct ClockSim {
    pub(super) round: u32,
    /// Whether a `noop` moves the gold counter. `false` gives a state that stands still (the
    /// free-action guard can see the loop); `true` gives one that moves on every decision, so
    /// no token ever repeats at a key and only the round's own budget can play the round.
    pub(super) drift: bool,
    pub(super) moves: i64,
}

impl Sim for ClockSim {
    fn observe(&mut self) -> or_ordr_learn::Observation {
        or_ordr_learn::Observation {
            round: f64::from(self.round),
            gold: if self.drift { self.moves as f64 } else { 0.0 },
            ..or_ordr_learn::Observation::default()
        }
    }
    fn legal_actions(&mut self) -> Vec<ActionId> {
        // `prioritize` puts `noop` first and `advance` second, exactly as the map's mask does.
        // When `drift` is true, offer a state-moving action (`buy_supply`) instead of `noop`,
        // because `noop` is capped per round independent of `DecisionKey`.
        let non_advance = if self.drift { "buy_supply" } else { "noop" };
        vec![ActionId::from(non_advance), ActionId::from("advance")]
    }
    fn step(&mut self, action: ActionId) -> or_ordr_learn::StepResult {
        if action.as_str() == "advance" {
            self.round += 1;
        } else if self.drift {
            self.moves += 1;
        }
        or_ordr_learn::StepResult {
            reward: 0.0,
            done: false,
            info: or_ordr_learn::StepInfo {
                accepted: true,
                won: false,
                lost: false,
            },
        }
    }
    fn reset(&mut self, _seed: u64) {
        self.round = 1;
        self.moves = 0;
    }
}

/// The KL valve is the second half of the step-size bound: an update that has already moved the
/// policy past `1.5 × target_kl` does not go on spending epochs on the same batch.
#[test]
fn the_kl_valve_stops_an_update_after_the_minibatch_that_passed_it() {
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001, 2002, 2003],
        episodes_per_update: 4,
        updates: 1,
        max_steps: 4,
        diagnostic_only: false,
        selection: None,
    };
    let config = PpoConfig {
        learning_rate: 0.5,
        clip: 0.2,
        epochs: 4,
        minibatch: 1,
        value_coef: 0.5,
        entropy_coef: 0.0,
        seed: 7,
        target_kl: Some(1.0e-6),
        ..PpoConfig::default()
    };
    let outcome = run(&spec, &config);
    let update = &outcome.report.updates[0];
    assert!(
        update.early_stop,
        "a valve this small has to trip: {update:?}"
    );
    assert!(
        (1..=4).contains(&update.optimizer_steps),
        "it stops inside the first epoch's four minibatches: {update:?}"
    );
    assert_eq!(update.epochs_run, 1);
    assert!(update.mean_kl > 1.5e-6, "{update:?}");
    assert!(update.params_l2.is_finite());

    // Without the valve the same batch spends every epoch it was given.
    let unvalved = PpoConfig {
        target_kl: None,
        ..config
    };
    let outcome = run(&spec, &unvalved);
    let update = &outcome.report.updates[0];
    assert!(!update.early_stop);
    assert_eq!(update.epochs_run, 4);
    assert_eq!(update.optimizer_steps, 16, "4 usable decisions x 4 epochs");
}

/// One decision's sample, built by hand: `legal` actions whose rows differ only in their own
/// slot, and an advantage of `episode_return - value`. Shared with the unit tests beside the code
/// they test (`report.rs`).
pub(super) fn fixture(
    legal: usize,
    chosen: usize,
    episode_return: f64,
    value: f32,
    decisions: u32,
) -> StepSample {
    let rows: Vec<Vec<f32>> = (0..legal)
        .map(|action| {
            let mut row = vec![0.0f32; or_ordr_learn::FEATURE_WIDTH];
            row[1016 + action] = 1.0;
            row
        })
        .collect();
    StepSample {
        features: FeatureRows::from_rows(&rows).expect("features"),
        chosen,
        chosen_token: "advance".to_owned(),
        log_prob: -0.7,
        value,
        episode_return,
        episode_decisions: decisions,
        round: 1,
        usable: true,
        forced: false,
        gae_advantage: None,
    }
}

/// A map that pays only a defeat, at the same round (twelve) in every episode however it is
/// played: the one-outcome batch this lane kept training on when its wins ran out. Its state is
/// not constant — `reset` writes the seed into the observation — so the value head has something
/// to differ about, which is exactly the case a spread-only rule normalises into a direction.
/// The round is held constant because a defeat now pays by its depth
/// ([`defeat_reward`]): episodes that died at different rounds are no longer one outcome.
struct NeverWins {
    mark: f64,
}

/// Where every [`NeverWins`] episode dies: a real easy-lane defeat, deep enough that `-1` and
/// `defeat_reward(12)` are clearly different numbers.
const NEVER_WINS_ROUND: f64 = 12.0;

impl Sim for NeverWins {
    fn observe(&mut self) -> Observation {
        Observation {
            round: NEVER_WINS_ROUND,
            gold: self.mark * 2.0,
            ..Observation::default()
        }
    }
    fn legal_actions(&mut self) -> Vec<ActionId> {
        vec![ActionId::from("advance"), ActionId::from("hold")]
    }
    fn step(&mut self, _action: ActionId) -> or_ordr_learn::StepResult {
        or_ordr_learn::StepResult {
            reward: -1.0,
            done: true,
            info: or_ordr_learn::StepInfo {
                accepted: true,
                won: false,
                lost: true,
            },
        }
    }
    fn reset(&mut self, seed: u64) {
        self.mark = seed as f64;
    }
}

/// A batch whose episodes all ended the same way carries no comparison in it, so it must not move
/// the policy at all. Run #44482450381 kept training through batches of eight losses and no win,
/// and every one of them lowered every action the policy had taken.
#[test]
fn a_batch_with_one_outcome_in_it_leaves_the_policy_where_it_is() {
    let one_outcome = [
        fixture(2, 0, -1.0, 0.0, 900),
        fixture(2, 1, -1.0, 0.0, 12),
        fixture(2, 0, -1.0, 0.0, 3_000),
    ];
    let normalisation = AdvantageNormalisation::of(&one_outcome);
    assert!(!normalisation.has_contrast(), "{normalisation:?}");
    assert_eq!(normalisation.apply(-1.0), 0.0, "no comparison, no update");
    // A spread alone is not a signal: give the same losses different values and the deviation is
    // positive, which is what a value head always does, and the outcome gate is what still holds
    // the advantage at zero.
    let varied = [
        fixture(2, 0, -1.0, 0.0, 900),
        fixture(2, 1, -1.0, 1.8, 12),
        fixture(2, 0, -1.0, -1.4, 3_000),
    ];
    let varied = AdvantageNormalisation::of(&varied);
    assert!(varied.deviation > 0.1, "{varied:?}");
    assert!(!varied.has_contrast());
    assert_eq!(varied.apply(1.0), 0.0, "one outcome is still no comparison");

    let mut init_params = CpuPolicy::fresh().expect("policy").params();
    // Start V(s) at 0.0 so update 1's raw advantage equals the negative terminal return
    // deterministically regardless of random LayerNorm head initialisation.
    for row in &mut init_params {
        if row.name == "v_out.weight" || row.name == "v_out.bias" {
            row.values.fill(0.0);
        }
    }
    let mut initial = Checkpoint::new(init_params, TrainProvenance::now("init"));
    initial.provenance.mode = "off".to_owned();
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001],
        episodes_per_update: 2,
        updates: 2,
        max_steps: 4,
        diagnostic_only: false,
        selection: None,
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("pool");
    let outcome = train_ppo(
        &spec,
        &PpoConfig::default(),
        &pool,
        &ResolvedDevice::Cpu,
        Some(&initial),
        &mut TrainHooks::default(),
        |seed| NeverWins { mark: seed as f64 },
    )
    .expect("train");
    assert!(
        outcome.report.updates[0].mean_advantage < -0.5,
        "first update starts with a strongly negative raw advantage: {:?}",
        outcome.report.updates[0]
    );
    for update in &outcome.report.updates {
        assert_eq!(update.wins, 0);
        assert!(update.one_outcome, "{update:?}");
        assert_eq!(update.policy_loss, 0.0, "{update:?}");
        assert!(update.mean_return < -0.5, "{update:?}");
    }
    // The policy head is untouched, weight for weight; the value head still learns that this map
    // pays -1 (a separate head, a separate sum).
    let mut value_moved = false;
    for (before, after) in initial.params.iter().zip(&outcome.final_checkpoint.params) {
        assert_eq!(before.shape, after.shape, "{}", before.name);
        if before.name.starts_with('q') || before.name.starts_with("ln_q") {
            assert_eq!(
                before.values, after.values,
                "{} must not move on a batch with no outcome in it",
                before.name
            );
        } else if before.values != after.values {
            value_moved = true;
        }
    }
    assert!(
        value_moved,
        "the value head still trains on a one-outcome batch"
    );
}

/// A map that dies at the depth its seed names: an even seed survives to round 55, an odd one dies
/// at round 8. That is the shape of a real easy-lane batch with no win in it, which is the batch
/// the lane has to be able to learn from.
struct DiesAt {
    target: u32,
    round: u32,
}

impl DiesAt {
    fn target_of(seed: u64) -> u32 {
        if seed.is_multiple_of(2) {
            55
        } else {
            8
        }
    }
}

impl Sim for DiesAt {
    fn observe(&mut self) -> Observation {
        Observation {
            round: f64::from(self.round),
            gold: f64::from(self.round) * 7.0,
            ..Observation::default()
        }
    }
    fn legal_actions(&mut self) -> Vec<ActionId> {
        vec![ActionId::from("advance"), ActionId::from("hold")]
    }
    fn step(&mut self, _action: ActionId) -> or_ordr_learn::StepResult {
        self.round += 1;
        let done = self.round >= self.target;
        or_ordr_learn::StepResult {
            reward: -1.0,
            done,
            info: or_ordr_learn::StepInfo {
                accepted: true,
                won: false,
                lost: done,
            },
        }
    }
    fn reset(&mut self, seed: u64) {
        self.target = Self::target_of(seed);
        self.round = 1;
    }
}

/// Train one update of two episodes on [`DiesAt`].
fn train_two_deaths(seeds: [u64; 2]) -> (Checkpoint, TrainOutcome) {
    let mut initial = Checkpoint::new(
        CpuPolicy::fresh().expect("policy").params(),
        TrainProvenance::now("init"),
    );
    initial.provenance.mode = "off".to_owned();
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: seeds.to_vec(),
        episodes_per_update: 2,
        updates: 1,
        max_steps: 120,
        diagnostic_only: false,
        selection: None,
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("pool");
    let outcome = train_ppo(
        &spec,
        &PpoConfig::default(),
        &pool,
        &ResolvedDevice::Cpu,
        Some(&initial),
        &mut TrainHooks::default(),
        |seed| DiesAt {
            target: DiesAt::target_of(seed),
            round: 1,
        },
    )
    .expect("train");
    (initial, outcome)
}

/// The interaction with the one-outcome gate (PR #92): a batch of two defeats - round 55 and
/// round 8 - is not "one outcome" any more, and the update moves the policy toward the run that
/// lasted.
#[test]
fn a_batch_of_defeats_at_different_depths_moves_the_policy() {
    let (initial, outcome) = train_two_deaths([2000, 2001]);
    let update = outcome
        .report
        .updates
        .first()
        .expect("one update was asked for");
    assert_eq!(update.wins, 0);
    assert_eq!(update.losses, 2);
    assert!(!update.one_outcome, "{update:?}");
    assert!((update.mean_rounds - 31.5).abs() < 0.01, "{update:?}");
    let expected = (defeat_reward(55) + defeat_reward(8)) / 2.0;
    assert!(
        (update.mean_return - expected).abs() < 1e-9,
        "{update:?} vs {expected}"
    );
    let policy_moved = initial
        .params
        .iter()
        .zip(&outcome.final_checkpoint.params)
        .any(|(before, after)| {
            (before.name.starts_with('q') || before.name.starts_with("ln_q"))
                && before.values != after.values
        });
    assert!(
        policy_moved,
        "two defeats 47 rounds apart are a comparison; the policy head must move"
    );
}

/// The same two episodes at the same depth stay exactly what PR #92 made them: one outcome, no
/// comparison, and a policy head that does not move a single weight.
#[test]
fn defeats_at_the_same_depth_are_still_one_outcome() {
    // `2000` and `2002` both survive to round 55; the state still differs by seed.
    let (initial, outcome) = train_two_deaths([2000, 2002]);
    let update = outcome
        .report
        .updates
        .first()
        .expect("one update was asked for");
    assert_eq!(update.losses, 2);
    assert!(update.one_outcome, "{update:?}");
    for (before, after) in initial.params.iter().zip(&outcome.final_checkpoint.params) {
        assert_eq!(before.shape, after.shape, "{}", before.name);
        if before.name.starts_with('q') || before.name.starts_with("ln_q") {
            assert_eq!(
                before.values, after.values,
                "{} must not move without a depth difference",
                before.name
            );
        }
    }
}

/// Truncated episodes are graded with `defeat_reward(run.rounds)` when `grade_truncated` is
/// enabled, and dropped when disabled.
#[test]
fn grade_truncated_grades_capped_episodes_at_defeat_reward() {
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001],
        episodes_per_update: 2,
        updates: 1,
        max_steps: 10,
        diagnostic_only: false,
        selection: None,
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("pool");
    let graded_cfg = PpoConfig {
        grade_truncated: true,
        sil_top_k: 0,
        epochs: 1,
        minibatch: 4,
        ..PpoConfig::default()
    };
    let graded = train_ppo(
        &spec,
        &graded_cfg,
        &pool,
        &ResolvedDevice::Cpu,
        None,
        &mut TrainHooks::default(),
        |_seed| ClockSim {
            round: 1,
            drift: false,
            moves: 0,
        },
    )
    .expect("graded train");
    let u = &graded.report.updates[0];
    assert_eq!(u.truncated, 2);
    assert_eq!(u.usable_decisions, u.decisions);
    assert!(u.usable_decisions > 0);
    // Graded truncated episodes carry `defeat_reward(rounds)` (< 0), not 0.0.
    assert!(
        u.mean_return < -0.5 && u.mean_return >= DEFEAT_REWARD,
        "expected defeat_reward(rounds), got {}",
        u.mean_return
    );

    let dropped_cfg = PpoConfig {
        grade_truncated: false,
        ..graded_cfg
    };
    let dropped = train_ppo(
        &spec,
        &dropped_cfg,
        &pool,
        &ResolvedDevice::Cpu,
        None,
        &mut TrainHooks::default(),
        |_seed| ClockSim {
            round: 1,
            drift: false,
            moves: 0,
        },
    )
    .expect("dropped train");
    let u_drop = &dropped.report.updates[0];
    assert_eq!(u_drop.truncated, 2);
    assert_eq!(u_drop.usable_decisions, 0);
    assert_eq!(u_drop.mean_return, 0.0);
}

/// `EliteBuffer` deduplicates by seed, keeps the best clears/rounds, rejects weak or truncated
/// runs, and SIL executes cleanly inside `train_ppo`.
#[test]
fn elite_buffer_deduplicates_ranks_and_drives_sil_in_train_ppo() {
    let make_run = |won: bool, truncated: bool, rounds: u32, line_count: f64| -> EpisodeRun {
        let terminal_reward = if truncated {
            0.0
        } else {
            terminal_reward_of(won, !won, rounds, line_count)
        };
        EpisodeRun {
            samples: vec![fixture(2, 0, terminal_reward, 0.0, 1)],
            won,
            lost: !won && !truncated,
            truncated,
            rounds,
            steps: 1,
            line_count,
            terminal_reward,
            forced_advances: 0,
            guard_steps: 0,
            reversal_blocks: 0,
        }
    };

    let mut buf = EliteBuffer::new(2);
    // Truncated and weak defeats (<= -0.5) are rejected.
    assert!(!buf.consider(2000, &make_run(false, true, 60, 0.0)));
    assert!(!buf.consider(2000, &make_run(false, false, 20, 0.0)));
    assert_eq!(buf.len(), 0);

    // Deep defeat (> -0.5, e.g. round 50) is admitted.
    assert!(buf.consider(2000, &make_run(false, false, 50, 5.0)));
    assert_eq!(buf.len(), 1);
    // Better run on the SAME seed replaces it (deduplication by seed).
    assert!(buf.consider(2000, &make_run(true, false, 66, 2.0)));
    assert_eq!(buf.len(), 1);
    assert!(buf.episodes()[0].won);
    // Worse run on the same seed is ignored.
    assert!(!buf.consider(2000, &make_run(false, false, 55, 0.0)));
    assert!(buf.episodes()[0].won);

    // Unit-0 clear outranks a win with line_count > 0.
    assert!(buf.consider(2001, &make_run(true, false, 66, 0.0)));
    assert_eq!(buf.len(), 2);
    assert_eq!(buf.episodes()[0].seed, 2001);
    assert!(buf.episodes()[0].clears_unit_zero);

    // Capacity = 2 evicts the lowest-ranked seed when a better third seed arrives.
    assert!(buf.consider(2002, &make_run(true, false, 66, 0.0)));
    assert_eq!(buf.len(), 2);
    assert!(buf.episodes().iter().all(|ep| ep.clears_unit_zero));
    assert_eq!(buf.better_than(0.0).len(), 2);
    assert_eq!(buf.better_than(1.0).len(), 0);

    // End-to-end SIL inside `train_ppo` on `DiesAt` (seed 2000 survives to 55, 2001 dies at 8).
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001],
        episodes_per_update: 2,
        updates: 1,
        max_steps: 120,
        diagnostic_only: false,
        selection: None,
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("pool");
    let cfg = PpoConfig {
        sil_top_k: 4,
        sil_steps: 2,
        sil_lr_scale: 0.5,
        minibatch: 16,
        epochs: 1,
        ..PpoConfig::default()
    };
    let outcome = train_ppo(
        &spec,
        &cfg,
        &pool,
        &ResolvedDevice::Cpu,
        None,
        &mut TrainHooks::default(),
        |seed| DiesAt {
            target: DiesAt::target_of(seed),
            round: 1,
        },
    )
    .expect("train with SIL");
    let u = &outcome.report.updates[0];
    assert_eq!(u.sil_episodes, 1, "seed 2000 (round 55) beats batch mean");
    assert!(u.sil_loss.is_finite() && u.sil_loss > 0.0, "{u:?}");
}

#[test]
fn grpo_same_seed_group_relative_solves_bandit() {
    use or_ordr_learn::BanditSim;
    use rayon::ThreadPoolBuilder;
    let pool = ThreadPoolBuilder::new().num_threads(2).build().unwrap();
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: (2000..2008).collect(),
        episodes_per_update: 16,
        updates: 10,
        max_steps: 4,
        diagnostic_only: false,
        selection: Some(SelectionSpec {
            seed_start: 4000,
            episodes: 4,
            every: 5,
        }),
    };
    let cfg = PpoConfig {
        learning_rate: 1e-2,
        epochs: 2,
        minibatch: 8,
        sil_top_k: 0,
        grpo_group: 4,
        ..PpoConfig::default()
    };
    let outcome = train_ppo(
        &spec,
        &cfg,
        &pool,
        &ResolvedDevice::Cpu,
        None,
        &mut TrainHooks::default(),
        |_| BanditSim::new(),
    )
    .expect("grpo train");
    assert_eq!(
        outcome.best.expect("best").score.clears,
        4,
        "GRPO must solve BanditSim to 4/4 clears"
    );
}

#[test]
fn logit_rescaling_and_qout_norm_projection_preserve_argmax_and_advantage_sil_skips_saturated_value(
) {
    use or_ordr_learn::BanditSim;

    let policy0 = CpuPolicy::fresh().expect("fresh");
    let params0 = policy0.params();
    let mut host = HostTrainer::from_params(&params0).expect("host");
    host.scale_policy_logits(4.0);
    let inflated_params = host.params();
    let inflated_policy = CpuPolicy::from_params(&inflated_params).expect("inflated");

    host.scale_policy_logits(0.20);
    host.clamp_qout_norm(0.35);
    let cooled_params = host.params();
    let qout_w = cooled_params
        .iter()
        .find(|r| r.name == "q_out.weight")
        .expect("q_out.weight");
    let norm = qout_w.values.iter().map(|&v| v * v).sum::<f32>().sqrt();
    assert!(norm <= 0.35 + 1e-5, "q_out norm {norm} exceeded cap");

    let cooled_policy = CpuPolicy::from_params(&cooled_params).expect("cooled");
    for seed in 2000..2010 {
        let mut sim_a = BanditSim::new();
        let mut sim_b = BanditSim::new();
        let run_a = run_episode(
            &mut sim_a,
            &inflated_policy,
            seed,
            4,
            Selection::Argmax,
            false,
        )
        .expect("a");
        let run_b = run_episode(
            &mut sim_b,
            &cooled_policy,
            seed,
            4,
            Selection::Argmax,
            false,
        )
        .expect("b");
        assert_eq!(
            run_a
                .samples
                .iter()
                .map(|s| &s.chosen_token)
                .collect::<Vec<_>>(),
            run_b
                .samples
                .iter()
                .map(|s| &s.chosen_token)
                .collect::<Vec<_>>(),
            "positive q_out scaling/projection must preserve exact argmax on seed {seed}"
        );
    }

    // Advantage-gated SIL: when R <= V(s) and min_adv == 0.0, loss and parameter move are 0.
    let mut low_sample = fixture(3, 1, -2.0, -0.5, 1);
    low_sample.episode_return = -2.0;
    low_sample.usable = true;
    let before = host.params();
    let sil_zero = host
        .step_sil(&[&low_sample], 1e-3, 1.0, 0.25, 0.0, 0.35)
        .expect("sil zero");
    assert_eq!(sil_zero, 0.0);
    assert_eq!(host.params(), before, "R <= V(s) must not inflate logits");

    let mut high_sample = fixture(3, 1, 1.0, -0.5, 1);
    high_sample.episode_return = 2.0;
    high_sample.usable = true;
    let v_before: Vec<ParamRow> = host.params().into_iter().skip(10).collect();
    let sil_pos = host
        .step_sil(&[&high_sample], 1e-3, 0.85, 0.25, 0.0, 0.35)
        .expect("sil pos");
    assert!(sil_pos > 0.0 && sil_pos.is_finite());
    let v_after: Vec<ParamRow> = host.params().into_iter().skip(10).collect();
    assert_eq!(
        v_before, v_after,
        "step_sil must never mutate on-policy value-head parameters"
    );

    // Overlapped rollouts (update n+1 played while update n trains) run cleanly end to end.
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001, 2002, 2003],
        episodes_per_update: 4,
        updates: 4,
        max_steps: 4,
        diagnostic_only: false,
        selection: Some(SelectionSpec {
            seed_start: 4000,
            episodes: 4,
            every: 2,
        }),
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .expect("pool");
    let cfg = PpoConfig {
        learning_rate: 3e-3,
        overlap_rollouts: true,
        sample_temp: 1.0,
        minibatch: 4,
        epochs: 2,
        sil_top_k: 4,
        sil_steps: 1,
        ..PpoConfig::default()
    };
    let outcome = train_ppo(
        &spec,
        &cfg,
        &pool,
        &ResolvedDevice::Cpu,
        None,
        &mut TrainHooks::default(),
        |_seed| BanditSim::new(),
    )
    .expect("overlapped ppo");
    assert_eq!(outcome.report.updates.len(), 4);
    for u in &outcome.report.updates {
        assert!(u.policy_loss.is_finite() && u.value_loss.is_finite());
    }
}

#[test]
fn train_ppo_value_warmup_freezes_policy_while_updating_value_head() {
    let initial_policy = CpuPolicy::fresh().expect("fresh");
    let initial = Checkpoint::new(initial_policy.params(), TrainProvenance::now("test"));
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: (2000..2008).collect(),
        episodes_per_update: 8,
        updates: 2,
        max_steps: 4,
        diagnostic_only: false,
        selection: Some(SelectionSpec {
            seed_start: 4000,
            episodes: 4,
            every: 1,
        }),
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .expect("pool");
    let cfg = PpoConfig {
        learning_rate: 1e-4,
        value_lr: Some(3e-3),
        value_warmup_updates: 2,
        minibatch: 4,
        epochs: 2,
        sil_top_k: 4,
        sil_steps: 2,
        ..PpoConfig::default()
    };
    let outcome = train_ppo(
        &spec,
        &cfg,
        &pool,
        &ResolvedDevice::Cpu,
        Some(&initial),
        &mut TrainHooks::default(),
        |_seed| ToggleSim { decided: false },
    )
    .expect("warmup train");
    assert_eq!(outcome.report.updates.len(), 2);
    for u in &outcome.report.updates {
        assert_eq!(u.sil_episodes, 0, "SIL must stay frozen during value warmup");
        assert_eq!(u.policy_loss, 0.0);
        assert_eq!(u.mean_kl, 0.0);
        assert!((u.mean_ratio - 1.0).abs() < 1e-6);
    }
    assert_eq!(
        &outcome.final_checkpoint.params[..10],
        &initial.params[..10],
        "policy slabs must remain bit-identical during value warmup"
    );
    assert_ne!(
        &outcome.final_checkpoint.params[10..],
        &initial.params[10..],
        "value slabs must move during value warmup"
    );
}

#[test]
fn apply_leaky_win_reward_updates_only_leaky_wins_and_non_forced_samples() {
    let mut forced_sample = fixture(2, 0, LEAKY_WIN_REWARD, 0.0, 2);
    forced_sample.forced = true;
    forced_sample.episode_return = 0.0;
    let non_forced_leaky = fixture(2, 1, LEAKY_WIN_REWARD, 0.0, 2);

    let defeat_ret = defeat_reward(55);
    let mut runs = vec![
        EpisodeRun {
            samples: vec![fixture(2, 0, CLEAR_REWARD, 0.0, 1)],
            won: true,
            lost: false,
            truncated: false,
            rounds: 66,
            steps: 1,
            line_count: 0.0,
            terminal_reward: CLEAR_REWARD,
            forced_advances: 0,
            guard_steps: 0,
            reversal_blocks: 0,
        },
        EpisodeRun {
            samples: vec![forced_sample, non_forced_leaky],
            won: true,
            lost: false,
            truncated: false,
            rounds: 66,
            steps: 2,
            line_count: 12.0,
            terminal_reward: LEAKY_WIN_REWARD,
            forced_advances: 0,
            guard_steps: 1,
            reversal_blocks: 0,
        },
        EpisodeRun {
            samples: vec![fixture(2, 0, defeat_ret, 0.0, 1)],
            won: false,
            lost: true,
            truncated: false,
            rounds: 55,
            steps: 1,
            line_count: 35.0,
            terminal_reward: defeat_ret,
            forced_advances: 0,
            guard_steps: 0,
            reversal_blocks: 0,
        },
        EpisodeRun {
            samples: vec![fixture(2, 0, 0.0, 0.0, 1)],
            won: true,
            lost: false,
            truncated: true,
            rounds: 40,
            steps: 1,
            line_count: 5.0,
            terminal_reward: 0.0,
            forced_advances: 0,
            guard_steps: 0,
            reversal_blocks: 0,
        },
    ];

    apply_leaky_win_reward(&mut runs, 0.0);

    assert_eq!(runs[0].terminal_reward, CLEAR_REWARD);
    assert_eq!(runs[0].samples[0].episode_return, CLEAR_REWARD);

    assert_eq!(runs[1].terminal_reward, 0.0);
    assert_eq!(runs[1].samples[0].episode_return, 0.0);
    assert_eq!(runs[1].samples[1].episode_return, 0.0);

    assert_eq!(runs[2].terminal_reward, defeat_ret);
    assert_eq!(runs[2].samples[0].episode_return, defeat_ret);

    assert_eq!(runs[3].terminal_reward, 0.0);
    assert_eq!(runs[3].samples[0].episode_return, 0.0);
}

#[test]
fn train_ppo_with_sample_temp_end_and_overlap_runs_cleanly_on_policy() {
    use or_ordr_learn::BanditSim;
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001, 2002, 2003],
        episodes_per_update: 4,
        updates: 4,
        max_steps: 4,
        diagnostic_only: false,
        selection: Some(SelectionSpec {
            seed_start: 4000,
            episodes: 4,
            every: 2,
        }),
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .expect("pool");
    let cfg = PpoConfig {
        learning_rate: 3e-3,
        overlap_rollouts: true,
        sample_temp: 0.8,
        sample_temp_end: Some(0.3),
        minibatch: 4,
        epochs: 2,
        sil_top_k: 4,
        sil_steps: 1,
        ..PpoConfig::default()
    };
    let outcome = train_ppo(
        &spec,
        &cfg,
        &pool,
        &ResolvedDevice::Cpu,
        None,
        &mut TrainHooks::default(),
        |_seed| BanditSim::new(),
    )
    .expect("annealed overlapped ppo");
    assert_eq!(outcome.report.updates.len(), 4);
    for u in &outcome.report.updates {
        assert!(u.policy_loss.is_finite() && u.value_loss.is_finite());
        assert!(u.mean_kl.is_finite());
    }
}
