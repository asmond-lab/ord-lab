
use super::*;
use or_ordr_learn::ActionId;

/// A two-action bandit: `advance` pays `+1`, `hold` pays `-1`. Not a model of ORDR; the smallest
/// environment on which a broken PPO wiring is visible.
struct ToggleSim {
    decided: bool,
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

fn run(spec: &MlpTrainSpec, config: &PpoConfig) -> TrainOutcome {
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
fn one_rollout_keeps_the_terminal_reward_and_drops_a_truncated_episode() {
    let policy = CpuPolicy::fresh().expect("policy");
    let mut sim = ToggleSim { decided: false };
    let run = run_episode(&mut sim, &policy, 2000, 4, Selection::Sample, true).expect("episode");
    assert_eq!(run.steps, 1);
    assert!(run.won || run.lost);
    assert!(!run.truncated);
    assert!(run.samples[0].usable);
    assert_eq!(run.samples[0].episode_return, run.terminal_reward);
    assert_eq!(run.samples[0].features.len(), 2);

    let truncated = run_episode(&mut sim, &policy, 2001, 0, Selection::Sample, true)
        .expect("an empty cap is not an error");
    assert_eq!(truncated.steps, 0);
    assert!(truncated.truncated);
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
fn a_clip_outside_the_open_unit_interval_is_refused() {
    for clip in [0.0, 1.0, -0.2, f64::NAN] {
        let config = PpoConfig {
            clip,
            ..PpoConfig::default()
        };
        assert!(config.validate().is_err(), "clip {clip} must be refused");
    }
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
struct ClockSim {
    round: u32,
    /// Whether a `noop` moves the gold counter. `false` gives a state that stands still (the
    /// free-action guard can see the loop); `true` gives one that moves on every decision, so
    /// no token ever repeats at a key and only the round's own budget can play the round.
    drift: bool,
    moves: i64,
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

/// A policy hard-wired to prefer `noop`, so a round can only move if the clock plays it.
///
/// The network is `relu`-based, so a hand-built weight vector with one live path is enough:
/// `q1` reads the one feature slot that only the `advance` row sets, and `q_out` negates it.
/// Every other weight is zero, so `advance`'s logit is `-1` and `noop`'s is `0` in every state.
/// This is the fixture the measured stall needs — a policy that cannot leave round 1 — and it is
/// not a trained prior: it exists only inside this test.
fn a_policy_that_never_advances() -> CpuPolicy {
    let observation = Observation::default();
    let state = compute_state_features(&observation);
    let noop =
        or_ordr_learn::feature_vector_with_state(&state, &observation, &ActionId::from("noop"));
    let advance =
        or_ordr_learn::feature_vector_with_state(&state, &observation, &ActionId::from("advance"));
    let slot = (0..or_ordr_learn::FEATURE_WIDTH)
        .find(|slot| advance[*slot] != 0.0 && noop[*slot] == 0.0)
        .expect("a feature slot only the advance row sets");
    let mut rows = CpuPolicy::fresh().expect("policy").params();
    for row in &mut rows {
        let fill = if row.name.ends_with(".gamma") {
            1.0
        } else {
            0.0
        };
        for value in &mut row.values {
            *value = fill;
        }
    }
    // `q1.weight` is `[FEATURE_WIDTH, 512]`: row-major, input-major.
    let q1 = rows
        .iter_mut()
        .find(|row| row.name == "q1.weight")
        .expect("q1.weight");
    let hidden = q1.shape[1];
    q1.values[slot * hidden] = 1.0;
    // `q2.weight` is `[512, 256]`: unit 0 of the first layer reaches unit 0 of the second.
    rows.iter_mut()
        .find(|row| row.name == "q2.weight")
        .expect("q2.weight")
        .values[0] = 1.0;
    // `q_out.weight` is `[256, 1]`: the negated read is the logit.
    rows.iter_mut()
        .find(|row| row.name == "q_out.weight")
        .expect("q_out.weight")
        .values[0] = -1.0;
    CpuPolicy::from_params(&rows).expect("policy")
}

#[test]
fn the_watch_fires_only_after_a_full_round_budget() {
    let at = |round: u32| Observation {
        round: f64::from(round),
        ..Observation::default()
    };
    let mut watch = RepeatWatch::default();
    for _ in 0..RepeatWatch::MAX_SAME_ROUND {
        assert!(!watch.observe(&at(1)), "a round's budget is not spent yet");
    }
    assert!(
        watch.observe(&at(1)),
        "the decision after the budget plays the round"
    );
    watch.rearm();
    assert!(
        !watch.observe(&at(2)),
        "the played round starts a fresh budget"
    );
    for _ in 1..RepeatWatch::MAX_SAME_ROUND {
        assert!(!watch.observe(&at(2)));
    }
    assert!(watch.observe(&at(2)));
    assert!(
        !watch.observe(&at(3)),
        "a round that moved counts from zero"
    );
}

/// A greedy policy that never chooses `advance` still plays its rounds, because the free-action
/// guard takes the round's clock when the policy's own choice has answered twice at one state.
#[test]
fn the_free_action_guard_plays_the_round_a_greedy_policy_cannot() {
    let policy = a_policy_that_never_advances();
    let mut sim = ClockSim {
        round: 1,
        drift: false,
        moves: 0,
    };
    let run = run_episode(&mut sim, &policy, 4000, 12, Selection::Argmax, false).expect("episode");
    assert!(run.rounds > 1, "the guard must leave round 1: {run:?}");
    assert_eq!(run.forced_advances, 0, "the round's budget was never spent");
    assert!(run.guard_steps > 0, "the guard is what took the round here");
    assert!(
        run.samples
            .iter()
            .all(|sample| sample.chosen_token == "noop" || sample.forced),
        "the policy's own choice is `noop` every time"
    );
    let forced: Vec<_> = run.samples.iter().filter(|sample| sample.forced).collect();
    assert_eq!(forced.len(), run.guard_steps);
    for sample in forced {
        assert_eq!(sample.chosen_token, "advance");
        assert!(!sample.usable);
        assert_eq!(sample.episode_return, 0.0);
    }
}

/// The round's own decision budget, with the guard unable to help: a state that moves on every
/// decision never repeats a `(key, token)` pair, so only the clock can end the round.
#[test]
fn the_round_clock_plays_the_round_even_when_every_token_is_fresh() {
    let policy = a_policy_that_never_advances();
    let mut sim = ClockSim {
        round: 1,
        drift: true,
        moves: 0,
    };
    let steps = RepeatWatch::MAX_SAME_ROUND + 3;
    let run =
        run_episode(&mut sim, &policy, 4000, steps, Selection::Argmax, false).expect("episode");
    assert_eq!(
        run.forced_advances, 1,
        "the spent budget plays exactly one round"
    );
    assert_eq!(run.guard_steps, 0, "nothing repeated, so nothing to guard");
    assert_eq!(run.rounds, 2);
    for sample in run.samples.iter().filter(|sample| sample.forced) {
        assert_eq!(sample.chosen_token, "advance");
        assert!(!sample.usable);
        assert_eq!(sample.episode_return, 0.0);
    }
}

#[test]
fn a_sampled_rollout_never_takes_a_clock_step() {
    let policy = a_policy_that_never_advances();
    let mut sim = ClockSim {
        round: 1,
        drift: false,
        moves: 0,
    };
    let run = run_episode(
        &mut sim,
        &policy,
        2000,
        2 * RepeatWatch::MAX_SAME_ROUND + 5,
        Selection::Sample,
        true,
    )
    .expect("episode");
    // A forced step in a training rollout would be a step the behaviour policy never took, so a
    // stalling sampled episode is left alone and discarded as truncated instead.
    assert_eq!(run.forced_advances, 0);
    assert!(run.samples.iter().all(|sample| !sample.forced));
    assert!(run.truncated);
}

#[test]
fn an_exactly_tied_policy_advances_instead_of_parking_on_noop() {
    let mut rows = CpuPolicy::fresh().expect("policy").params();
    for row in &mut rows {
        for value in &mut row.values {
            *value = 0.0;
        }
    }
    let policy = CpuPolicy::from_params(&rows).expect("policy");
    let mut sim = ClockSim {
        round: 1,
        drift: false,
        moves: 0,
    };
    let run = run_episode(&mut sim, &policy, 4000, 1, Selection::Argmax, false).expect("episode");
    assert_eq!(run.samples[0].chosen_token, "advance");
    assert!(
        !run.samples[0].forced,
        "a tie is a policy choice, not the clock's"
    );
    assert_eq!(run.rounds, 2);
}

#[test]
fn every_update_reports_its_own_seconds() {
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001],
        episodes_per_update: 1,
        updates: 2,
        max_steps: 4,
        diagnostic_only: false,
        selection: None,
    };
    let report = run(&spec, &PpoConfig::default()).report;
    for update in &report.updates {
        assert!(
            update.elapsed_s.is_finite() && update.elapsed_s >= 0.0,
            "{update:?}"
        );
        assert!(update.rollout_s >= 0.0, "{update:?}");
        assert!(update.train_s >= 0.0, "{update:?}");
        assert!(
            update.rollout_s + update.train_s <= update.elapsed_s + 1e-6,
            "the two halves are measured inside the update: {update:?}"
        );
        assert_eq!(
            update.forced_advances, 0,
            "a training rollout samples, so the clock never plays for it"
        );
    }
}

/// The step size is a measurement, not a taste: run #44296388841 moved `|θ|` by 13% in 20 updates
/// at `3e-4` and took the greedy read from 6/20 clears to 1/20, so the lane's default is a
/// decade below it and the KL valve is on. A future change to either has to say so here.
#[test]
fn the_default_step_is_the_one_the_measured_run_asked_for() {
    let config = PpoConfig::default();
    assert_eq!(config.learning_rate, 1.0e-4);
    assert_eq!(config.target_kl, Some(DEFAULT_TARGET_KL));
    assert_eq!(config.clip, 0.2, "PPO's clip range is unchanged");
}

/// Clears first, then wins, then rounds — and a tie is not an improvement, which is what makes
/// the starting point win every tie.
#[test]
fn a_selection_score_orders_by_clears_then_wins_then_rounds() {
    let score = |clears, wins, mean_rounds| SelectionScore {
        episodes: 20,
        clears,
        wins,
        mean_rounds,
    };
    assert!(score(6, 8, 20.0).better_than(&score(5, 19, 60.0)));
    assert!(score(6, 9, 20.0).better_than(&score(6, 8, 60.0)));
    assert!(score(6, 8, 30.0).better_than(&score(6, 8, 29.9)));
    assert!(
        !score(6, 8, 30.0).better_than(&score(6, 8, 30.0)),
        "a tie is not an improvement"
    );
    assert!(!score(6, 8, 30.0).better_than(&score(6, 9, 10.0)));
}

/// The starting point is scored before the first update, every `every`-th update after it, and
/// always the last one: a run has to score the weights it would emit.
///
/// Which of those updates wins is deliberately *not* asserted here. The network this test trains
/// is randomly initialised, and on a bandit this small (`max_steps` 4, two selection seeds) a
/// fresh init sometimes reads a later update as better than the start, so `Some(0)` was a coin
/// flip that failed on the Windows runner (#44331516763). The tie rule that keeps the start is
/// covered deterministically by `a_run_that_never_improves_keeps_its_starting_weights_as_the_best`;
/// what belongs to this test is the schedule and the reporting that follows from it.
#[test]
fn the_selection_band_is_scored_at_the_start_and_on_the_updates_it_is_due() {
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001],
        episodes_per_update: 1,
        updates: 3,
        max_steps: 4,
        diagnostic_only: false,
        selection: Some(SelectionSpec {
            seed_start: 4000,
            episodes: 2,
            every: 2,
        }),
    };
    let outcome = run(&spec, &PpoConfig::default());
    let scored: Vec<usize> = outcome
        .report
        .selections
        .iter()
        .map(|score| score.update)
        .collect();
    assert_eq!(
        scored,
        vec![0, 2, 3],
        "start, every 2nd, and the last update"
    );
    assert!(
        outcome.report.selections[0].best,
        "the start is a candidate"
    );
    assert_eq!(
        outcome.report.selections[0].score.episodes, 2,
        "two selection seeds, not the train seeds"
    );
    // The run reports the update that scored best, that update is one it actually scored, and
    // nothing it scored beats it — the ordering the checkpoint is chosen by.
    let best_update = outcome
        .report
        .best_update
        .expect("a scored run reports its best update");
    assert!(
        scored.contains(&best_update),
        "the best is one of the scored updates: {best_update} not in {scored:?}"
    );
    let best_score = &outcome
        .report
        .selections
        .iter()
        .find(|score| score.update == best_update)
        .expect("the best update was scored")
        .score;
    for selection in &outcome.report.selections {
        assert!(
            !selection.score.better_than(best_score),
            "nothing the run scored beats the best it reports: {selection:?}"
        );
    }
    let best = outcome.best.expect("a scored run reports its best");
    assert_eq!(
        best.update, best_update,
        "the emitted weights are the best score's"
    );
    assert_eq!(best.checkpoint.provenance.best_update, Some(best_update));
    let record = best
        .checkpoint
        .provenance
        .best_selection
        .expect("the best file names the band it was measured on");
    assert_eq!(record.seed_start, 4000);
    assert_eq!(record.episodes, 2);
}

/// Run #44296388841 lost a policy that cleared 6/20 by overwriting it with a worse last update.
/// A run that improves nothing must therefore emit exactly the weights it was handed, and the
/// file has to say which update that is.
#[test]
fn a_run_that_never_improves_keeps_its_starting_weights_as_the_best() {
    let mut initial = Checkpoint::new(
        CpuPolicy::fresh().expect("policy").params(),
        TrainProvenance::now("init"),
    );
    initial.provenance.mode = "off".to_owned();
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000],
        episodes_per_update: 1,
        updates: 2,
        max_steps: 4,
        diagnostic_only: false,
        selection: Some(SelectionSpec {
            seed_start: 4000,
            episodes: 2,
            every: 1,
        }),
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("pool");
    // Every episode loses on this bandit, so every score ties at 0 clears and 0 wins. A loss is
    // not a map outcome a policy can be selected on, which is exactly the tie this test needs.
    struct AlwaysLoses;
    impl Sim for AlwaysLoses {
        fn observe(&mut self) -> Observation {
            Observation::default()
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
    let outcome = train_ppo(
        &spec,
        &PpoConfig::default(),
        &pool,
        &ResolvedDevice::Cpu,
        Some(&initial),
        &mut TrainHooks::default(),
        |_seed| AlwaysLoses,
    )
    .expect("train");
    let best = outcome.best.expect("a scored run reports its best");
    assert_eq!(best.update, 0, "a tie keeps the earlier checkpoint");
    assert_eq!(best.score.clears, 0);
    assert_eq!(
        best.checkpoint.params, initial.params,
        "the start, weight for weight"
    );
    assert_ne!(
        outcome.final_checkpoint.params, initial.params,
        "the last update did move; it simply scored no better"
    );
    assert_eq!(outcome.report.best_update, Some(0));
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

/// A new best has to reach the caller *when it happens*, not when the run ends: a 240-minute cap
/// kills the process, and a file written after the last update is a file that never exists.
///
/// The bandit's score is a coin flip, so which updates improve is not asserted here — what is
/// asserted is the contract: every score the run marked `best` is handed over, in order, and the
/// first one is the run's starting point at the weights it was handed.
#[test]
fn a_new_best_is_handed_over_as_it_arrives() {
    let initial = Checkpoint::new(
        CpuPolicy::fresh().expect("policy").params(),
        TrainProvenance::now("init"),
    );
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001],
        episodes_per_update: 1,
        updates: 3,
        max_steps: 4,
        diagnostic_only: false,
        selection: Some(SelectionSpec {
            seed_start: 4000,
            episodes: 2,
            every: 1,
        }),
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("pool");
    let mut handed: Vec<(usize, usize, Vec<ParamRow>)> = Vec::new();
    let mut record = |best: &BestSelection| {
        handed.push((
            best.update,
            best.score.clears,
            best.checkpoint.params.clone(),
        ));
    };
    let mut hooks = TrainHooks {
        on_update: None,
        on_selection: None,
        on_best: Some(&mut record),
    };
    let outcome = train_ppo(
        &spec,
        &PpoConfig::default(),
        &pool,
        &ResolvedDevice::Cpu,
        Some(&initial),
        &mut hooks,
        |_seed| ToggleSim { decided: false },
    )
    .expect("train");
    drop(hooks);

    let marked: Vec<usize> = outcome
        .report
        .selections
        .iter()
        .filter(|score| score.best)
        .map(|score| score.update)
        .collect();
    let seen: Vec<usize> = handed.iter().map(|(update, _, _)| *update).collect();
    assert_eq!(
        seen, marked,
        "every score marked best is handed over, in the order it was scored"
    );
    assert_eq!(
        seen.first().copied(),
        Some(0),
        "the starting point comes first"
    );
    assert_eq!(
        handed[0].2, initial.params,
        "and it is the weights the run was handed, weight for weight"
    );
    assert_eq!(
        handed.last().map(|(update, _, _)| *update),
        outcome.report.best_update,
        "the last thing handed over is the best the run reports"
    );
    // The file the caller writes carries the same answer as the file the run returns, which is
    // what makes an interrupted run's best readable: same update, same score, same band.
    let best = outcome.best.expect("a scored run reports its best");
    let record = best
        .checkpoint
        .provenance
        .best_selection
        .expect("the best file names its band");
    assert_eq!(best.checkpoint.provenance.best_update, Some(best.update));
    assert_eq!(record.seed_start, 4000);
    assert_eq!(record.episodes, 2);
}

/// The run's progress is reported update by update, in the order the run makes it, so a tee'd
/// log holds the history of a job that never reaches its last update.
#[test]
fn every_update_and_score_is_reported_once_in_order() {
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001],
        episodes_per_update: 1,
        updates: 3,
        max_steps: 4,
        diagnostic_only: false,
        selection: Some(SelectionSpec {
            seed_start: 4000,
            episodes: 1,
            every: 2,
        }),
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("pool");
    let mut reported_updates: Vec<usize> = Vec::new();
    let mut reported_scores: Vec<usize> = Vec::new();
    let mut on_update = |report: &PpoUpdateReport| reported_updates.push(report.update);
    let mut on_selection = |report: &PpoSelectionReport| reported_scores.push(report.update);
    let mut hooks = TrainHooks {
        on_update: Some(&mut on_update),
        on_selection: Some(&mut on_selection),
        on_best: None,
    };
    let outcome = train_ppo(
        &spec,
        &PpoConfig::default(),
        &pool,
        &ResolvedDevice::Cpu,
        None,
        &mut hooks,
        |_seed| ToggleSim { decided: false },
    )
    .expect("train");
    drop(hooks);
    assert_eq!(
        reported_updates,
        vec![1, 2, 3],
        "one line per update, in order"
    );
    assert_eq!(
        reported_scores,
        outcome
            .report
            .selections
            .iter()
            .map(|score| score.update)
            .collect::<Vec<_>>(),
        "every score, including the starting point, as it is measured"
    );
}

/// The padding a minibatch carries is reported, because it is the only place the bucketing shows:
/// the padded rows are masked out of the loss, so the work they cost is invisible in every other
/// number. One decision per batch pads nothing by construction, which pins the metric.
#[test]
fn the_update_reports_the_padding_its_minibatches_carried() {
    /// Legal sets of 2, 22, 42, 62 and 82 actions, a twelve-step episode: the spread a random
    /// minibatch would pad every decision to.
    struct VariedSim {
        step: usize,
    }
    impl Sim for VariedSim {
        fn observe(&mut self) -> Observation {
            let mut observation = Observation::default();
            observation.round = self.step as f64;
            observation
        }
        fn legal_actions(&mut self) -> Vec<ActionId> {
            let count = 2 + (self.step % 5) * 20;
            (0..count)
                .map(|index| ActionId::new(format!("a{index:03}")))
                .collect()
        }
        fn step(&mut self, _action: ActionId) -> or_ordr_learn::StepResult {
            self.step += 1;
            let done = self.step >= 12;
            or_ordr_learn::StepResult {
                reward: if done { 1.0 } else { 0.0 },
                done,
                info: or_ordr_learn::StepInfo {
                    accepted: true,
                    won: done,
                    lost: false,
                },
            }
        }
        fn reset(&mut self, _seed: u64) {
            self.step = 0;
        }
    }
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: vec![2000, 2001],
        episodes_per_update: 2,
        updates: 1,
        max_steps: 12,
        diagnostic_only: false,
        selection: None,
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("pool");
    let train = |minibatch: usize| {
        let config = PpoConfig {
            minibatch,
            epochs: 1,
            ..PpoConfig::default()
        };
        train_ppo(
            &spec,
            &config,
            &pool,
            &ResolvedDevice::Cpu,
            None,
            &mut TrainHooks::default(),
            |_seed| VariedSim { step: 0 },
        )
        .expect("train")
        .report
        .updates[0]
            .clone()
    };
    // Each group of twelve decisions shares one legal-set size and a minibatch of two never
    // straddles two groups, so the bucketed split pads nothing at all.
    let bucketed = train(2);
    assert_eq!(bucketed.usable_decisions, 24);
    assert_eq!(
        bucketed.padding_ratio, 0.0,
        "sorted by size, every batch is one size: {bucketed:?}"
    );
    let single = train(1);
    assert_eq!(
        single.padding_ratio, 0.0,
        "one decision per batch pads nothing"
    );
    // The update trains either way: the padding is a cost, never a term.
    assert!(bucketed.policy_loss.is_finite());
    assert!(single.policy_loss.is_finite());
}

/// One decision's sample, built by hand: `legal` actions whose rows differ only in their own
/// slot, and an advantage of `episode_return - value`.
fn fixture(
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

/// The advantage an update acts on is a comparison between its actions, not the batch's own
/// average: mean and spread are taken over the *episodes*, with `1 / T_episode` as the weight, so
/// ten decisions of one episode count once and two decisions of another count once as well.
#[test]
fn the_advantage_is_centred_on_the_episodes_not_on_the_decisions() {
    let mut samples = Vec::new();
    for (returned, decisions) in [(1.0, 10u32), (-1.0, 2u32)] {
        for step in 0..decisions {
            samples.push(fixture(2, step as usize % 2, returned, 0.0, decisions));
        }
    }
    let normalisation = AdvantageNormalisation::of(&samples);
    assert!(normalisation.has_contrast());
    // Ten decisions of a win and two of a loss: a decision-weighted mean would be
    // (10·1 + 2·-1)/12 = 0.667, the episode-weighted one is exactly zero.
    assert!(normalisation.mean.abs() < 1e-6, "{normalisation:?}");
    assert!(
        (normalisation.deviation - 1.0).abs() < 1e-5,
        "{normalisation:?}"
    );
    // A win is +1σ from the mean and a loss -1σ, whoever was longer.
    assert!((normalisation.apply(1.0) - 1.0).abs() < 1e-5);
    assert!((normalisation.apply(-1.0) + 1.0).abs() < 1e-5);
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

/// One episode is one observation of the map's win/loss, so its decisions weigh `1 / T`, rescaled
/// so the minibatch's mean weight is `1.0`.
#[test]
fn a_long_episode_does_not_outvote_a_short_one_in_the_payload() {
    let long = fixture(2, 0, -1.0, 0.0, 1_000);
    let short = fixture(2, 1, 1.0, 0.0, 2);
    let payload = crate::batch::build_payload(&[&long, &short]).expect("payload");
    // 1/1,000 against 1/2, rescaled to a mean of 1.0: the short episode weighs 500x the long one,
    // which is the ratio of their lengths.
    assert!(
        payload.weights[1] > 400.0 * payload.weights[0],
        "{:?}",
        payload.weights
    );
    let mean = (payload.weights[0] + payload.weights[1]) / 2.0;
    assert!((mean - 1.0).abs() < 1e-6, "the scale is the plain mean's");
    // And the weighted surrogate of a short win against a long loss is *positive*: the update
    // learns from the win instead of unlearning a thousand losing decisions.
    let weighted = (payload.weights[0] * payload.advantage[0]
        + payload.weights[1] * payload.advantage[1])
        / 2.0;
    assert!(weighted > 0.0, "weighted advantage {weighted}");
}

/// 지우 님, 2026-11-19: *"졌어도 길게 갔으면 잘한 거다"*. A defeat pays by how far it got, and no
/// defeat - however deep - ever pays as much as a clear.
#[test]
fn a_defeat_pays_by_how_long_it_survived() {
    assert_eq!(
        defeat_reward(0),
        DEFEAT_REWARD,
        "round zero is the unshaped defeat"
    );
    assert!(
        (defeat_reward(1) + 0.99).abs() < 0.005,
        "{}",
        defeat_reward(1)
    );
    assert!(
        (defeat_reward(33) + 0.60).abs() < 0.005,
        "{}",
        defeat_reward(33)
    );
    assert!(
        (defeat_reward(60) + 0.27).abs() < 0.005,
        "{}",
        defeat_reward(60)
    );
    assert!(
        (defeat_reward(66) + 0.2).abs() < 1e-12,
        "{}",
        defeat_reward(66)
    );
    assert_eq!(
        defeat_reward(200),
        defeat_reward(66),
        "deeper than the clock clamps"
    );
    let mut previous = f64::NEG_INFINITY;
    for rounds in 0..=80 {
        let reward = defeat_reward(rounds);
        assert!(reward >= previous, "round {rounds}: {reward} < {previous}");
        assert!(
            reward < CLEAR_REWARD,
            "round {rounds}: a defeat outpaid a clear"
        );
        previous = reward;
    }
    assert_eq!(terminal_reward_of(true, false, 65, 0.0), CLEAR_REWARD);
    assert_eq!(terminal_reward_of(true, false, 66, 35.0), LEAKY_WIN_REWARD);
    assert_eq!(terminal_reward_of(false, true, 65, 45.0), defeat_reward(65));
    assert_eq!(
        terminal_reward_of(false, false, 65, 10.0),
        0.0,
        "a truncated episode is not a defeat and never trains"
    );
}

/// One episode's samples: `decisions` of them, all carrying the same terminal return. An update
/// weighs each by `1 / T`, so an episode counts once however long it was - a fixture of one
/// sample from a 40-decision episode would weigh 1/40 of one.
fn episode_samples(legal: usize, returned: f64, decisions: u32) -> Vec<StepSample> {
    (0..decisions)
        .map(|step| fixture(legal, step as usize % legal, returned, 0.0, decisions))
        .collect()
}

/// The point of the depth term: with no win in the batch, two defeats 40 rounds apart are a
/// comparison the update can act on - the long one becomes a positive advantage and the short one
/// a negative one, exactly as a win against a loss would.
#[test]
fn defeats_at_different_depths_are_a_comparison() {
    let deep = defeat_reward(55);
    let shallow = defeat_reward(15);
    let mut samples = episode_samples(2, deep, 40);
    samples.extend(episode_samples(2, deep, 30));
    samples.extend(episode_samples(2, shallow, 9));
    samples.extend(episode_samples(2, shallow, 11));
    let normalisation = AdvantageNormalisation::of(&samples);
    assert!(normalisation.has_contrast(), "{normalisation:?}");
    assert!(
        normalisation.apply(deep as f32) > 0.9,
        "the round-55 defeat must be the batch's positive sample: {normalisation:?}"
    );
    assert!(
        normalisation.apply(shallow as f32) < -0.9,
        "the round-15 defeat must be the batch's negative sample: {normalisation:?}"
    );
    // And the win/loss ordering still dominates: a clear in the same batch is further above the
    // mean than the deepest defeat is.
    let mut mixed = episode_samples(2, CLEAR_REWARD, 900);
    mixed.extend(episode_samples(2, deep, 600));
    let mixed = AdvantageNormalisation::of(&mixed);
    assert!(
        mixed.apply(CLEAR_REWARD as f32) > mixed.apply(deep as f32),
        "{mixed:?}"
    );
}

/// The other side of the same gate: defeats that are the same run to within the map's own noise
/// must not become a direction. 35, 38 and 41 rounds are one distribution, not a comparison.
#[test]
fn defeats_within_noise_of_each_other_are_not_a_comparison() {
    let mut samples = episode_samples(2, defeat_reward(38), 40);
    samples.extend(episode_samples(2, defeat_reward(35), 30));
    samples.extend(episode_samples(2, defeat_reward(41), 44));
    let normalisation = AdvantageNormalisation::of(&samples);
    assert!(!normalisation.has_contrast(), "{normalisation:?}");
    assert_eq!(
        normalisation.apply(defeat_reward(41) as f32),
        0.0,
        "a six-round spread is noise, not a comparison"
    );
    // Past the floor it counts: eleven rounds is more than `MIN_CONTRAST_ROUNDS`.
    let mut wide = episode_samples(2, defeat_reward(15), 9);
    wide.extend(episode_samples(2, defeat_reward(26), 30));
    assert!(
        AdvantageNormalisation::of(&wide).has_contrast(),
        "eleven rounds apart is a comparison"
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
        if seed % 2 == 0 {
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

/// A simulator that offers a 창고 store/take round-trip alongside `advance` until round 5.
struct WarehouseLoopSim {
    round: u32,
    stored: bool,
}

impl Sim for WarehouseLoopSim {
    fn observe(&mut self) -> Observation {
        Observation {
            round: f64::from(self.round),
            army_size: 4.0,
            ..Observation::default()
        }
    }
    fn legal_actions(&mut self) -> Vec<ActionId> {
        let toggle = if self.stored {
            "warehouse:take:1"
        } else {
            "warehouse:store:1"
        };
        vec![
            ActionId::from(toggle),
            ActionId::from("noop"),
            ActionId::from("advance"),
        ]
    }
    fn step(&mut self, action: ActionId) -> or_ordr_learn::StepResult {
        match action.as_str() {
            "warehouse:store:1" => self.stored = true,
            "warehouse:take:1" => self.stored = false,
            "advance" => self.round += 1,
            _ => {}
        }
        let done = self.round >= 5;
        or_ordr_learn::StepResult {
            reward: if done { 1.0 } else { 0.0 },
            done,
            info: or_ordr_learn::StepInfo {
                accepted: true,
                won: done,
                lost: false,
            },
        }
    }
    fn reset(&mut self, _seed: u64) {
        self.round = 1;
        self.stored = false;
    }
}

/// On-policy `LoopWatch` masking prevents sampled rollouts from stalling in warehouse/free-action
/// loops while keeping `forced = false`, `forced_advances = 0`, and exact on-policy `log_prob`.
#[test]
fn sampled_rollout_masks_loops_on_policy_without_forced_clock_steps() {
    let policy = a_policy_that_never_advances();
    let mut sim = WarehouseLoopSim {
        round: 1,
        stored: false,
    };
    let run = run_episode(&mut sim, &policy, 2000, 64, Selection::Sample, true).expect("episode");
    assert!(
        run.won && !run.truncated,
        "must finish instead of stalling: {run:?}"
    );
    assert_eq!(run.forced_advances, 0);
    assert!(run.samples.iter().all(|sample| !sample.forced));
    assert!(
        run.steps < 40,
        "loop masking must keep round decisions bounded, took {} steps",
        run.steps
    );
    // Every recorded `log_prob` must match re-scoring `sample.features` under the same policy:
    // that is the exact on-policy PPO guarantee.
    let mut scratch = PolicyScratch::new();
    for (step, sample) in run.samples.iter().enumerate() {
        policy
            .logits_into(&sample.features, &mut scratch)
            .expect("logits");
        softmax_into(&scratch.logits, &mut scratch.probabilities);
        let recomputed = log_prob_of(&scratch.probabilities, sample.chosen);
        assert!(
            (recomputed - sample.log_prob).abs() < 1e-6,
            "step {step}: stored {} vs recomputed {}",
            sample.log_prob,
            recomputed
        );
    }
    // Verify the warehouse reversal rule actually fired: no round can store body 1 and then
    // take body 1 back out in the same round.
    let mut round_stored = std::collections::BTreeSet::new();
    for sample in &run.samples {
        if sample.chosen_token == "warehouse:store:1" {
            round_stored.insert(sample.round);
        } else if sample.chosen_token == "warehouse:take:1" {
            assert!(
                !round_stored.contains(&sample.round),
                "warehouse round-trip in round {} should have been masked",
                sample.round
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

/// GAE with `λ = 1.0` telescopes identically to Monte Carlo `R - V(s_t)`, while `λ = 0.95`
/// blends TD residuals `V(s_{t+1}) - V(s_t)`.
#[test]
fn compute_gae_telescopes_to_monte_carlo_at_lambda_one_and_uses_next_value_at_095() {
    let values = [0.1f32, -0.35, 0.6, 0.25];
    let ret = 1.0f64;
    let mut mc_samples: Vec<StepSample> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| fixture(2, i % 2, ret, v, values.len() as u32))
        .collect();
    compute_gae(&mut mc_samples, 1.0);
    for (i, sample) in mc_samples.iter().enumerate() {
        let expected = (ret as f32) - values[i];
        let actual = sample.advantage();
        assert!(
            (actual - expected).abs() < 1e-5,
            "step {i}: lambda=1.0 GAE {actual} must equal MC {expected}"
        );
    }

    // Now verify λ = 0.95 against hand-computed backward recursion.
    let mut gae_samples: Vec<StepSample> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| fixture(2, i % 2, ret, v, values.len() as u32))
        .collect();
    let lambda = 0.95f64;
    compute_gae(&mut gae_samples, lambda);
    let d3 = ret - f64::from(values[3]);
    let d2 = f64::from(values[3]) - f64::from(values[2]);
    let d1 = f64::from(values[2]) - f64::from(values[1]);
    let d0 = f64::from(values[1]) - f64::from(values[0]);
    let a3 = d3;
    let a2 = d2 + lambda * a3;
    let a1 = d1 + lambda * a2;
    let a0 = d0 + lambda * a1;
    for (i, expected) in [a0, a1, a2, a3].iter().enumerate() {
        let actual = f64::from(gae_samples[i].advantage());
        assert!(
            (actual - expected).abs() < 1e-5,
            "step {i}: lambda=0.95 GAE {actual} vs expected {expected}"
        );
    }
    // Forced samples are skipped and do not break the chain between usable steps.
    let mut with_forced = vec![
        fixture(2, 0, ret, 0.1, 3),
        {
            let mut f = fixture(2, 0, 0.0, 99.0, 3);
            f.forced = true;
            f.usable = false;
            f
        },
        fixture(2, 1, ret, 0.4, 3),
    ];
    compute_gae(&mut with_forced, 1.0);
    assert!(with_forced[1].gae_advantage.is_none());
    assert!((with_forced[0].advantage() - (ret as f32 - 0.1)).abs() < 1e-5);
    assert!((with_forced[2].advantage() - (ret as f32 - 0.4)).abs() < 1e-5);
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
fn elite_buffer_purges_and_rejects_defeats_once_a_win_exists_even_below_capacity() {
    let make_run = |won: bool, rounds: u32, line_count: f64| -> EpisodeRun {
        let terminal_reward = terminal_reward_of(won, !won, rounds, line_count);
        EpisodeRun {
            samples: vec![fixture(2, 0, terminal_reward, 0.0, 1)],
            won,
            lost: !won,
            truncated: false,
            rounds,
            steps: 1,
            line_count,
            terminal_reward,
            forced_advances: 0,
            guard_steps: 0,
            reversal_blocks: 0,
        }
    };

    // Large buffer (capacity 64): before any win arrives, deep survivals (> -0.5) fill slots.
    let mut buf = EliteBuffer::new(64);
    assert!(buf.consider(2000, &make_run(false, 50, 45.0)));
    assert!(buf.consider(2001, &make_run(false, 55, 45.0)));
    assert!(buf.consider(2002, &make_run(false, 60, 45.0)));
    assert_eq!(buf.len(), 3);
    assert!(!buf.has_win());
    assert_eq!(buf.better_than(-0.8).len(), 3);

    // First win (even a leaky +0.5 survival) purges all fallback defeats immediately.
    let leaky_win = make_run(true, 66, 35.0);
    assert_eq!(leaky_win.terminal_reward, LEAKY_WIN_REWARD);
    assert!(buf.consider(2010, &leaky_win));
    assert!(buf.has_win());
    assert_eq!(buf.len(), 1);
    assert_eq!(buf.episodes()[0].seed, 2010);

    // Subsequent deep defeats on new seeds are rejected even though len (1) << capacity (64).
    assert!(!buf.consider(2003, &make_run(false, 65, 45.0)));
    assert_eq!(buf.len(), 1);
    assert_eq!(buf.better_than(-0.8).len(), 1);

    // A true unit-count-0 clear (+1.0) outranks the leaky win (+0.5), and `better_than(0.5)`
    // selects only the true clear!
    let true_clear = make_run(true, 66, 0.0);
    assert_eq!(true_clear.terminal_reward, CLEAR_REWARD);
    assert!(buf.consider(2011, &true_clear));
    assert_eq!(buf.len(), 2);
    assert_eq!(buf.episodes()[0].seed, 2011);
    assert_eq!(buf.better_than(0.5).len(), 1);
    assert_eq!(buf.better_than(0.5)[0].seed, 2011);
}

#[test]
fn invalid_gae_lambda_and_sample_temp_are_refused() {
    for bad_lambda in [0.0, -0.1, 1.01, f64::NAN] {
        let cfg = PpoConfig {
            gae_lambda: bad_lambda,
            ..PpoConfig::default()
        };
        assert!(cfg.validate().is_err(), "lambda {bad_lambda} must fail");
    }
    for bad_temp in [0.0f32, -1.0, f32::NAN, f32::INFINITY] {
        let cfg = PpoConfig {
            sample_temp: bad_temp,
            ..PpoConfig::default()
        };
        assert!(cfg.validate().is_err(), "temp {bad_temp} must fail");
    }
    let ok = PpoConfig {
        gae_lambda: 1.0,
        sample_temp: 1.25,
        ..PpoConfig::default()
    };
    assert!(ok.validate().is_ok());
}

#[test]
fn best_ratchet_and_update_varied_sampling_seed_run_cleanly() {
    use or_ordr_learn::BanditSim;
    use rayon::ThreadPoolBuilder;
    let pool = ThreadPoolBuilder::new().num_threads(2).build().unwrap();
    // Start from a trained BanditSim checkpoint that already clears 100% of selection seeds.
    let init_spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: (2000..2004).collect(),
        episodes_per_update: 4,
        updates: 12,
        max_steps: 4,
        diagnostic_only: false,
        selection: None,
    };
    let init_cfg = PpoConfig {
        learning_rate: 1e-2,
        epochs: 2,
        minibatch: 4,
        sil_top_k: 0,
        ..PpoConfig::default()
    };
    let init_out = train_ppo(
        &init_spec,
        &init_cfg,
        &pool,
        &ResolvedDevice::Cpu,
        None,
        &mut TrainHooks::default(),
        |_| BanditSim::new(),
    )
    .expect("initial bandit train");

    // Now run with SIL pre-seeding + Best-Ratchet selection enabled.
    let spec = MlpTrainSpec {
        difficulty: Difficulty::Easy,
        mode: "off".to_owned(),
        seeds: (2000..2004).collect(),
        episodes_per_update: 4,
        updates: 3,
        max_steps: 4,
        diagnostic_only: false,
        selection: Some(SelectionSpec {
            seed_start: 4000,
            episodes: 2,
            every: 1,
        }),
    };
    let cfg = PpoConfig {
        learning_rate: 1e-3,
        epochs: 2,
        minibatch: 4,
        sil_top_k: 4,
        sil_steps: 2,
        sample_temp: 0.7,
        ..PpoConfig::default()
    };
    let outcome = train_ppo(
        &spec,
        &cfg,
        &pool,
        &ResolvedDevice::Cpu,
        Some(&init_out.final_checkpoint),
        &mut TrainHooks::default(),
        |_| BanditSim::new(),
    )
    .expect("ratchet train");
    assert!(outcome.best.is_some());
    assert_eq!(outcome.report.updates.len(), 3);
}

#[test]
fn explained_variance_reads_perfect_mean_and_worse_forecasts() {
    let make = |pairs: &[(f64, f32)]| -> Vec<StepSample> {
        pairs
            .iter()
            .map(|(ret, value)| fixture(2, 0, *ret, *value, 1))
            .collect()
    };
    let perfect = make(&[(1.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (-0.5, -0.5)]);
    assert!((explained_variance(&perfect) - 1.0).abs() < 1e-6);
    // Predicting the batch mean everywhere explains nothing.
    let mean = make(&[(1.0, 0.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 0.0)]);
    assert!(explained_variance(&mean).abs() < 1e-6);
    // Predicting the opposite outcome is worse than the mean.
    let wrong = make(&[(1.0, -1.0), (-1.0, 1.0)]);
    assert!(explained_variance(&wrong) < 0.0);
    // No spread to forecast, or too few decisions: undefined.
    assert!(explained_variance(&make(&[(1.0, 0.3), (1.0, 0.9)])).is_nan());
    assert!(explained_variance(&make(&[(1.0, 0.3)])).is_nan());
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
fn sample_temp_keeps_rollout_and_forward_batch_strictly_on_policy() {
    use or_ordr_learn::BanditSim;
    let device = Device::<CpuAutodiff>::default();
    let net: PolicyValueNet<CpuAutodiff> = PolicyValueNet::new(&device);
    let params: Vec<ParamRow> = net.clone().valid().params();
    let policy = CpuPolicy::from_params(&params).expect("cpu policy");
    let temp = 0.45f32;
    let mut sim = BanditSim::new();
    let run = run_episode_with_temp(&mut sim, &policy, 2000, 4, Selection::Sample, true, temp)
        .expect("rollout");
    assert!(!run.samples.is_empty());
    let refs: Vec<&StepSample> = run.samples.iter().collect();
    let mut payload = Payload::empty();
    build_payload_into(&refs, &mut payload).expect("payload");
    let tensors = forward_batch_with_temp(&net, &payload, temp, &device);
    let new_lp = host_values(chosen_log_prob(&tensors.log_probs, &payload, &device));
    for (idx, (&old_lp, &nlp)) in payload.old_log_prob.iter().zip(&new_lp).enumerate() {
        assert!(
            (old_lp - nlp).abs() < 1e-4,
            "step {idx}: temperature-scaled rollout log_prob ({old_lp}) must match \
                 forward_batch_with_temp ({nlp}) for strictly on-policy PPO/GRPO"
        );
    }
}

#[test]
fn factored_update_matches_dense_update_and_gradients() {
    use burn::optim::AdamConfig;
    use or_ordr_learn::BanditSim;
    let device = Device::<CpuAutodiff>::default();
    let net_dense: PolicyValueNet<CpuAutodiff> = PolicyValueNet::new(&device);
    let params0: Vec<ParamRow> = net_dense.clone().valid().params();
    let net_factored: PolicyValueNet<CpuAutodiff> =
        PolicyValueNet::from_params(&params0, &device).expect("clone net");
    let policy = CpuPolicy::from_params(&params0).expect("cpu policy");

    let mut samples: Vec<StepSample> = Vec::new();
    for seed in 2000..2004 {
        let mut sim = BanditSim::new();
        let mut run =
            run_episode_with_temp(&mut sim, &policy, seed, 4, Selection::Sample, true, 0.7)
                .expect("rollout");
        samples.append(&mut run.samples);
    }
    // Make the batch ragged by trimming one sample's action list to 1 legal action.
    samples[0].features = samples[0].features.select_rows(&[samples[0].chosen]);
    samples[0].chosen = 0;

    let refs: Vec<&StepSample> = samples.iter().collect();
    let mut dense_payload = Payload::empty();
    let mut factored_payload = Payload::empty();
    build_payload_into(&refs, &mut dense_payload).expect("dense");
    build_factored_payload_into(&refs, &mut factored_payload).expect("factored");

    let config = PpoConfig::default();
    let mut opt_dense = AdamConfig::new().init();
    let mut opt_factored = AdamConfig::new().init();
    let (out_dense, m_dense) =
        update_once(net_dense, &mut opt_dense, &dense_payload, &config, &device)
            .expect("dense step");
    let (out_factored, m_factored) = update_once(
        net_factored,
        &mut opt_factored,
        &factored_payload,
        &config,
        &device,
    )
    .expect("factored step");

    assert!((m_dense.policy_loss - m_factored.policy_loss).abs() < 1e-5);
    assert!((m_dense.value_loss - m_factored.value_loss).abs() < 1e-5);
    assert!((m_dense.entropy - m_factored.entropy).abs() < 1e-5);
    assert!((m_dense.kl - m_factored.kl).abs() < 1e-5);

    let p_dense = out_dense.valid().params();
    let p_factored = out_factored.valid().params();
    for (a, b) in p_dense.iter().zip(&p_factored) {
        assert_eq!(a.name, b.name);
        for (va, vb) in a.values.iter().zip(&b.values) {
            assert!(
                (va - vb).abs() < 1e-5,
                "param {} diverged: {} vs {}",
                a.name,
                va,
                vb
            );
        }
    }
}

#[test]
fn host_trainer_matches_burn_autodiff_ppo_sil_and_soft_bc() {
    use crate::batch::{build_soft_payload_into, SoftBcSample};
    use burn::optim::AdamConfig;
    use or_ordr_learn::BanditSim;

    let device = Device::<CpuAutodiff>::default();
    let mut net: PolicyValueNet<CpuAutodiff> = PolicyValueNet::new(&device);
    let params0: Vec<ParamRow> = net.clone().valid().params();
    let mut host = HostTrainer::from_params(&params0).expect("host trainer");
    let mut opt = AdamConfig::new().init::<CpuAutodiff, PolicyValueNet<CpuAutodiff>>();
    let policy = CpuPolicy::from_params(&params0).expect("cpu policy");

    let mut samples: Vec<StepSample> = Vec::new();
    for seed in 2000..2006 {
        let mut sim = BanditSim::new();
        let mut run =
            run_episode_with_temp(&mut sim, &policy, seed, 4, Selection::Sample, true, 0.35)
                .expect("rollout");
        samples.append(&mut run.samples);
    }
    // Make legal-set sizes ragged and episode weights heterogeneous.
    samples[0].features = samples[0].features.select_rows(&[samples[0].chosen]);
    samples[0].chosen = 0;
    samples[1].episode_decisions = 17;
    samples[2].episode_decisions = 5;

    let refs: Vec<&StepSample> = samples.iter().collect();
    let mut config = PpoConfig::default();
    config.sample_temp = 0.35;
    config.entropy_coef = 0.01;
    config.learning_rate = 3e-4;

    let mut payload = Payload::empty();
    // Step 1 & Step 2: two PPO steps (second exercises clipped ratios + Adam momentum t=2).
    for step in 0..2 {
        build_payload_into(&refs, &mut payload).expect("dense payload");
        let advs = payload.advantage.clone();
        let (next_net, m_burn) =
            update_once(net, &mut opt, &payload, &config, &device).expect("burn ppo");
        net = next_net;
        let m_host = host.step_ppo(&refs, &advs, &config).expect("host ppo");

        assert!(
            (m_burn.policy_loss - m_host.policy_loss).abs() < 1e-5,
            "step {step} policy_loss: {} vs {}",
            m_burn.policy_loss,
            m_host.policy_loss
        );
        assert!(
            (m_burn.value_loss - m_host.value_loss).abs() < 1e-5,
            "step {step} value_loss: {} vs {}",
            m_burn.value_loss,
            m_host.value_loss
        );
        assert!(
            (m_burn.entropy - m_host.entropy).abs() < 1e-5,
            "step {step} entropy: {} vs {}",
            m_burn.entropy,
            m_host.entropy
        );
        assert!(
            (m_burn.kl - m_host.kl).abs() < 1e-5,
            "step {step} kl: {} vs {}",
            m_burn.kl,
            m_host.kl
        );
    }

    // Step 3: hard-label SIL step (touches policy slabs 0..10 only, leaves value slabs 10..20 at t=2).
    build_payload_into(&refs, &mut payload).expect("sil payload");
    let (next_net, sil_burn) =
        bc_loss_once(net, &mut opt, &payload, 1.5e-4, &device).expect("burn sil");
    net = next_net;
    let sil_host = host.step_bc_hard(&refs, 1.5e-4).expect("host sil");
    assert!(
        (sil_burn - sil_host).abs() < 1e-5,
        "sil loss: {sil_burn} vs {sil_host}"
    );

    // Step 4: soft-label Replay-DAgger step followed by one more PPO step (proves value-head Adam t stayed synchronised!).
    let soft_samples: Vec<SoftBcSample> = samples
        .iter()
        .filter(|s| s.features.len() >= 2)
        .map(|s| SoftBcSample {
            features: s.features.clone(),
            targets: vec![(0, 0.7), (1, 0.3)],
        })
        .collect();
    let soft_refs: Vec<&SoftBcSample> = soft_samples.iter().collect();
    build_soft_payload_into(&soft_refs, &mut payload).expect("soft payload");
    let (next_net, soft_burn) =
        bc_loss_once(net, &mut opt, &payload, 2.0e-4, &device).expect("burn soft");
    net = next_net;
    let soft_host = host.step_bc_soft(&soft_refs, 2.0e-4).expect("host soft");
    assert!(
        (soft_burn - soft_host).abs() < 1e-5,
        "soft bc loss: {soft_burn} vs {soft_host}"
    );

    // Step 5: final PPO step after SIL + soft-BC to verify value-head Adam t=3 matches Burn!
    build_payload_into(&refs, &mut payload).expect("final ppo payload");
    let advs = payload.advantage.clone();
    let (next_net, _) =
        update_once(net, &mut opt, &payload, &config, &device).expect("burn final ppo");
    net = next_net;
    host.step_ppo(&refs, &advs, &config)
        .expect("host final ppo");

    let p_burn = net.valid().params();
    let p_host = host.params();
    for (a, b) in p_burn.iter().zip(&p_host) {
        assert_eq!(a.name, b.name);
        // `q_out.bias` shifts all action logits equally, so its analytical softmax gradient is
        // identically zero; `f32` cancellation residue (~1e-7) normalized by `ADAM_EPS = 1e-5`
        // across 5 steps can differ by ~1-2e-5 while all 1,406,465 active weights stay < 1e-5.
        let tol = if a.name == "q_out.bias" { 5e-5 } else { 1e-5 };
        for (idx, (va, vb)) in a.values.iter().zip(&b.values).enumerate() {
            assert!(
                (va - vb).abs() < tol,
                "param {}[{idx}] diverged after 5 mixed PPO/SIL/SoftBC steps: {} vs {}",
                a.name,
                va,
                vb
            );
        }
    }
}

#[test]
fn catastrophic_selection_drop_requires_at_least_six_incumbent_clears() {
    // The name is kept so the design doc (1-4) can point at it; the rule is now the
    // two-proportion 3-SE test and these are exactly the doc's values.
    let score = |episodes: usize, clears: usize| SelectionScore {
        episodes,
        clears,
        wins: clears,
        mean_rounds: 50.0,
    };
    // 20 seeds: 10 -> 1 is a collapse, 10 -> 3 and 6 -> 2 are not.
    assert!(score(20, 10).is_catastrophic_drop_to(&score(20, 1)));
    assert!(!score(20, 10).is_catastrophic_drop_to(&score(20, 3)));
    assert!(!score(20, 6).is_catastrophic_drop_to(&score(20, 2)));
    // 200 seeds: 80 -> 50 is a collapse, 80 -> 55 is not.
    assert!(score(200, 80).is_catastrophic_drop_to(&score(200, 50)));
    assert!(!score(200, 80).is_catastrophic_drop_to(&score(200, 55)));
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
