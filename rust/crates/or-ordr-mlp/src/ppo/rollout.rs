//! Playing episodes: `run_episode*`, the repeat watch and loop filter, each update's seeds and the rollout collection (overlapped with the previous update when `overlap_rollouts` is on).
//!
//! Part of [`super`] (docs/design/2026-11-23-honest-eval-pipeline.md 10).

use super::*;

/// One episode's rollouts and its map outcome.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EpisodeRun {
    pub samples: Vec<StepSample>,
    pub won: bool,
    pub lost: bool,
    pub truncated: bool,
    pub rounds: u32,
    pub steps: usize,
    pub line_count: f64,
    pub terminal_reward: f64,
    /// How many of `steps` were the round clock playing the round (the argmax stall guard).
    pub forced_advances: usize,
    /// How many of `steps` the free-action guard took instead of the policy: the greedy choice was
    /// the third take of one token at one state key in a round (see [`LoopWatch`]).
    pub guard_steps: usize,
    /// How many of `guard_steps` removed a 창고 round trip (`store:N` then `take:N` inside one round,
    /// or a second `Ao` flip from one key).
    pub reversal_blocks: usize,
}

/// The per-round decision budget behind the argmax stall guard.
///
/// The map's round clock is a periodic timer, not a player action: `:28071` and `:28079` both
/// `call TimerStart(Kk,.5,true,SH)`, and `l0o` decrements `Tk` once per tick (`:58286 set
/// Tk=Tk-1`) until `Tk==0` (`:58279`) pauses it and evaluates the round trigger (`:58282 call
/// TriggerEvaluate(nQ)`). A player who buys nothing still sees the round end. Only `advance`
/// (`episode.rs:4445`) plays a round, so a deterministic policy that keeps choosing a
/// non-advancing action parks the episode: measured on `#44072617381`, all 20 `eval-mlp` argmax
/// episodes sat at `rounds: 1, steps: 1200` while the same checkpoint's sampled rollouts played to
/// round 19-25 in about 60 decisions a round. The linear lane proved the same failure and fixes it
/// the same way (`or-ordr-learn/src/reinforce.rs` `RepeatWatch`, `MAX_SAME_ROUND = 400`: a round's
/// combat plus its shop phase fits well inside this), so the guard is mirrored here rather than
/// invented: exhausting the round's decision budget plays the round with the timer's own action.
///
/// The watch counts decisions *within one round*, not repeated states. A full state key is not a
/// safe cycle detector (consecutive `advance`s differ in bookkeeping the policy never chose, and
/// the linear lane measured keys that missed real loops and keys that reported false ones), while
/// "the round did not move" is exactly what a non-advancing loop looks like.
#[derive(Debug, Default)]
pub(crate) struct RepeatWatch {
    pub(super) round: u32,
    pub(super) same_round: usize,
}

impl RepeatWatch {
    /// The linear lane's budget (`reinforce.rs` `RepeatWatch::MAX_SAME_ROUND`).
    pub(crate) const MAX_SAME_ROUND: usize = 400;

    /// True once this round has spent its decision budget: the caller must play the round.
    pub(crate) fn observe(&mut self, observation: &Observation) -> bool {
        let round = observation.round.max(0.0) as u32;
        if round != self.round {
            self.round = round;
            self.same_round = 0;
        }
        self.same_round += 1;
        self.same_round > Self::MAX_SAME_ROUND
    }

    /// Rearm after the clock played the round, so the next round gets its own budget.
    pub(crate) fn rearm(&mut self) {
        *self = Self::default();
    }
}

/// Filter out loop-blocked actions before scoring during sampled / DAgger rollouts.
///
/// Never removes `"advance"`, and falls back to the full `legal` slice if filtering would leave
/// zero actions. Because the filtered list is what the policy scores and stores in
/// [`StepSample::features`], PPO's `new_log_prob`, `ratio`, and `kl` stay exact on-policy.
pub(crate) fn filter_allowed_actions<'a>(
    legal: &'a [ActionId],
    loops: &LoopWatch<DecisionKey>,
    key: &DecisionKey,
) -> Cow<'a, [ActionId]> {
    let any_blocked = legal
        .iter()
        .any(|action| action.as_str() != "advance" && loops.blocked(key, action.as_str()));
    if !any_blocked {
        return Cow::Borrowed(legal);
    }
    let filtered: Vec<ActionId> = legal
        .iter()
        .filter(|action| action.as_str() == "advance" || !loops.blocked(key, action.as_str()))
        .cloned()
        .collect();
    if filtered.is_empty() {
        Cow::Borrowed(legal)
    } else {
        Cow::Owned(filtered)
    }
}

/// Drive one episode with the CPU copy of the policy.
///
/// Sampling is the policy's own softmax over the legal actions only, with the uniform draw coming
/// from [`seed_stream`] — the same per-seed stream the linear lane uses, so a seed's action sequence
/// does not depend on the order episodes ran in.
///
/// # The round clock under `argmax`
///
/// A deterministic policy has no way out of a non-advancing loop: the same state yields the same
/// action, and only `advance` plays a round. So the eval of an argmax policy carries the linear
/// lane's stall guard ([`RepeatWatch`]): when a round has spent its decision budget, the map's own
/// timer plays it with a forced `advance`, and the step is recorded with [`StepSample::forced`] so
/// no reader can mistake it for a policy choice.
///
/// A sampled rollout gets no guard. Its exploration is what leaves a round, and a forced step inside
/// a training episode would be a step the behaviour policy did not take: PPO would be regressing on
/// an action the log-probability was never measured for. A sampled episode that does stall stays
/// truncated, and a truncated episode never trains.
///
/// # The free-action guard under `argmax`
///
/// The round clock alone is too coarse for what run #44219973651 measured: 15 of 20 `eval-mlp`
/// episodes burned all 6,000 steps at round 15, because the policy spent each round's 400-decision
/// budget on one non-advancing token (79.7% of the whole action dump) and the clock was the only
/// thing that ever played a round. So an argmax decision is also checked against
/// [`LoopWatch`](or_ordr_learn::LoopWatch): a token this state key has already answered with twice
/// is not chosen a third time, and the replacement is the policy's own best remaining action. A
/// step the guard takes is recorded with [`StepSample::forced`] as well, for the same reason the
/// clock's step is - no log-probability measured it, so it can never be cloned or trained on.
pub(crate) fn run_episode<S: Sim>(
    sim: &mut S,
    policy: &CpuPolicy,
    seed: u64,
    max_steps: usize,
    selection: Selection,
    // Keep every step's per-action feature rows. Training needs them (the PPO update re-scores
    // `rows` under the new weights); an evaluation does not, and a 6,000-step episode with a large
    // legal set kept them for the whole run - measured as an out-of-memory abort on the after-fix
    // eval, where an episode now reaches round 35+ with a big army. `false` keeps the simulation
    // identical and only drops the retained copies.
    collect_rows: bool,
) -> Result<EpisodeRun, MlpError> {
    run_episode_with_temp(sim, policy, seed, max_steps, selection, collect_rows, 1.0)
}

/// Drive one episode with the CPU copy of the policy and an explicit sampling temperature.
///
/// Under `Selection::Sample`, [`LoopWatch`] filters out blocked free-action/창고 loops BEFORE
/// scoring (never removing `"advance"`), and `StepSample::features` stores that exact filtered
/// `allowed` action set, keeping PPO's `new_log_prob`, `ratio`, and `kl` exact on-policy with
/// `forced = false` and `forced_advances = 0`. When `sample_temp != 1.0`, sampling draws from
/// `softmax(logits / sample_temp)` and `log_prob` is computed from that exact temperature-scaled
/// distribution, matching `forward_batch_with_temp(..., config.sample_temp)` inside `update_once`
/// so PPO/GRPO stays strictly on-policy (`ratio = 1.0`, `kl = 0.0` before the first step) at any
/// temperature.
pub(crate) fn run_episode_with_temp<S: Sim>(
    sim: &mut S,
    policy: &CpuPolicy,
    seed: u64,
    max_steps: usize,
    selection: Selection,
    collect_rows: bool,
    sample_temp: f32,
) -> Result<EpisodeRun, MlpError> {
    run_episode_with_rng_seed(
        sim,
        policy,
        seed,
        seed,
        max_steps,
        selection,
        collect_rows,
        sample_temp,
    )
}

/// [`run_episode_with_temp`] with an explicit sampling RNG seed (`sample_seed`), decoupled from
/// the environment's episode seed (`seed`) so revisiting a train seed in a later PPO update (or
/// after a Best-Ratchet Rollback) explores a fresh stochastic trajectory rather than repeating
/// identical draws.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_episode_with_rng_seed<S: Sim>(
    sim: &mut S,
    policy: &CpuPolicy,
    seed: u64,
    sample_seed: u64,
    max_steps: usize,
    selection: Selection,
    collect_rows: bool,
    sample_temp: f32,
) -> Result<EpisodeRun, MlpError> {
    sim.reset(seed);
    let mut draw = seed_stream(sample_seed);
    let mut samples: Vec<StepSample> = Vec::new();
    // One set of forward buffers for the whole episode: scoring a decision refills them instead of
    // building a Burn tensor (and a `Vec` per legal action) for every step.
    let mut scratch = PolicyScratch::new();
    let mut scaled_logits: Vec<f32> = Vec::new();
    let mut sample_probs: Vec<f32> = Vec::new();
    let mut done = false;
    let mut won = false;
    let mut lost = false;
    let guarded = matches!(selection, Selection::Argmax);
    let use_temp =
        matches!(selection, Selection::Sample) && (sample_temp - 1.0).abs() > f32::EPSILON;
    let mut watch = RepeatWatch::default();
    let mut forced_advances = 0usize;
    let mut loops: LoopWatch<DecisionKey> = LoopWatch::default();
    let mut guard_steps = 0usize;
    // How many of `guard_steps` removed a 창고 round trip rather than a repeated token, so a report
    // can say which rule the run needed (`or-ordr-learn/src/stall.rs`).
    let mut reversal_blocks = 0usize;

    while !done && samples.len() < max_steps {
        let observation = sim.observe();
        let legal = sim.legal_actions();
        let round = observation.round.max(0.0) as u32;
        let key = DecisionKey::of(&observation);
        loops.begin(round);
        if legal.is_empty() {
            return Err(MlpError::EmptyActions);
        }
        // The round clock, not a decision: see the doc comment above and [`RepeatWatch`]. `advance`
        // is legal whenever the episode is running (`env/mask.rs:23`), so the fallthrough only
        // happens on a build that hides it, and then the policy's own choice stands.
        if guarded && watch.observe(&observation) {
            if let Some(index) = legal.iter().position(|action| action.as_str() == "advance") {
                let state = compute_state_features(&observation);
                let features = decision_features(&state, &observation, &legal)?;
                let token = legal[index].as_str().to_owned();
                loops.record(&key, &token);
                let step = sim.step(legal[index].clone());
                done = step.done;
                won = step.info.won;
                lost = step.info.lost;
                samples.push(StepSample {
                    features: if collect_rows {
                        features
                    } else {
                        FeatureRows::default()
                    },
                    chosen: index,
                    chosen_token: token,
                    // Nothing measured this decision under the policy: the clock took it.
                    log_prob: 0.0,
                    value: 0.0,
                    episode_return: 0.0,
                    episode_decisions: 0,
                    round,
                    usable: false,
                    forced: true,
                    gae_advantage: None,
                });
                forced_advances += 1;
                watch.rearm();
                continue;
            }
        }
        // Under `Selection::Sample`, mask loop-blocked actions BEFORE feature extraction/scoring so
        // `StepSample::features` holds the exact allowed action set PPO re-scores.
        let allowed: Cow<'_, [ActionId]> = if matches!(selection, Selection::Sample) {
            filter_allowed_actions(&legal, &loops, &key)
        } else {
            Cow::Borrowed(&legal)
        };
        // The observation-only block is the same in every action's row, so it is measured once per
        // decision and each action keeps only the slots it overrides (`FeatureRows`).
        let state = compute_state_features(&observation);
        let features = decision_features(&state, &observation, &allowed)?;
        policy.logits_into(&features, &mut scratch)?;
        softmax_into(&scratch.logits, &mut scratch.probabilities);
        let logits = &scratch.logits;
        let probabilities = &scratch.probabilities;
        let mut index = match selection {
            // A tie goes to the action that plays a round: `noop` is first in the legal order, so a
            // strict scan would keep an all-tied policy at round 1 (the linear lane's `tie_rank`).
            Selection::Argmax => argmax_with_priority(logits, &allowed),
            Selection::Sample => {
                if use_temp {
                    let inv_temp = 1.0 / sample_temp;
                    scaled_logits.clear();
                    scaled_logits.extend(logits.iter().map(|&logit| logit * inv_temp));
                    softmax_into(&scaled_logits, &mut sample_probs);
                    sample_index(&sample_probs, draw())
                } else {
                    sample_index(probabilities, draw())
                }
            }
        };
        // The free-action guard (argmax only). `blocked` is asked of the policy's own choice only,
        // and the replacement is the best-scoring action the round has not already answered with
        // twice (or undone a 창고 move with), so the guard never invents a preference - it removes
        // a loop. A step it takes is marked `forced`, exactly like the clock's, because no
        // log-probability measured it.
        let mut guided = false;
        if guarded {
            let verdict = loops.verdict(&key, allowed[index].as_str());
            if !verdict.is_open() {
                if let Some(alternative) = argmax_with_priority_allowed(logits, &allowed, |token| {
                    !loops.blocked(&key, token)
                }) {
                    index = alternative;
                    guided = true;
                    guard_steps += 1;
                    if verdict == Verdict::Reversal {
                        reversal_blocks += 1;
                    }
                }
            }
        }
        let log_prob = if use_temp {
            log_prob_of(&sample_probs, index)
        } else {
            log_prob_of(probabilities, index)
        };
        let value = policy.value(&features, &mut scratch)?;
        let token = allowed[index].as_str().to_owned();
        loops.record(&key, &token);
        let step = sim.step(allowed[index].clone());
        done = step.done;
        won = step.info.won;
        lost = step.info.lost;
        samples.push(StepSample {
            features: if collect_rows {
                features
            } else {
                FeatureRows::default()
            },
            chosen: index,
            chosen_token: token,
            log_prob,
            value,
            // Filled in once the episode has an outcome; a truncated episode keeps `0.0` and is
            // marked unusable below (unless `train_with` grades it via `grade_truncated`).
            episode_return: 0.0,
            // The episode's length is not known until it ends; the fill below writes it, and an
            // update weights every decision of the episode by `1 / T_episode`.
            episode_decisions: 0,
            round,
            usable: false,
            forced: guided,
            gae_advantage: None,
        });
    }

    let observation = sim.observe();
    let rounds = observation.round.max(0.0) as u32;
    let terminal_reward = terminal_reward_of(won, lost, rounds, observation.line_count);
    // A truncated episode has no map outcome, so no step of it may train.
    let usable = done && (won || lost);
    let decisions = samples.len() as u32;
    for sample in &mut samples {
        // A forced step is the clock's, not the policy's: it carries no return and can never train,
        // even in an episode that ended.
        sample.episode_return = if sample.forced { 0.0 } else { terminal_reward };
        sample.usable = usable && !sample.forced;
        // One episode is one observation of the map's win/loss, however many decisions it took:
        // `1 / T` is the weight an update gives each of them (`batch::Payload::weights`).
        sample.episode_decisions = decisions;
    }
    Ok(EpisodeRun {
        steps: samples.len(),
        samples,
        won,
        lost,
        truncated: !done,
        rounds,
        line_count: observation.line_count,
        terminal_reward,
        forced_advances,
        guard_steps,
        reversal_blocks,
    })
}

/// The seeds update `update` plays: the train band in order, wrapping, or for a GRPO run
/// `episodes_per_update / grpo_group` seeds each repeated `grpo_group` times.
pub(super) fn update_seeds(spec: &MlpTrainSpec, config: &PpoConfig, update: usize) -> Vec<u64> {
    if config.grpo_group >= 2 {
        let group = config.grpo_group;
        let num_seeds = (spec.episodes_per_update / group).max(1);
        let mut expanded = Vec::with_capacity(num_seeds * group);
        for offset in 0..num_seeds {
            let seed = spec.seeds[(update * num_seeds + offset) % spec.seeds.len()];
            for _ in 0..group {
                expanded.push(seed);
            }
        }
        expanded
    } else {
        (0..spec.episodes_per_update)
            .map(|offset| {
                spec.seeds[(update * spec.episodes_per_update + offset) % spec.seeds.len()]
            })
            .collect()
    }
}

/// One update's on-policy rollouts at `sample_temp`, one per entry of `seeds`, each with its own
/// sampling stream so the repeated seeds of a GRPO group play different games.
///
/// Every episode is the policy's own sampled play. The per-seed best-of-N searches that used to
/// live beside this (`contrast_attempts`, `rft_attempts`, and the GRPO group's pinned deterministic
/// first slot) were removed on 2026-11-23 (`docs/design/2026-11-23-honest-eval-pipeline.md` 2): one
/// game of this map is close to a lottery (the map's RNG stream follows the order of the player's
/// actions, so one flipped choice reshuffles every later draw), and re-rolling a seed eight times
/// until it clears finds a lucky stream rather than a better decision. The 93.8% in-training clear
/// rate of the fork search matched `1 - (1 - 0.34)^8`, and the checkpoints it produced cleared
/// 21-36% when re-measured on 100 train-band seeds.
pub(super) fn collect_rollouts<S, F>(
    spec: &MlpTrainSpec,
    config: &PpoConfig,
    update: usize,
    seeds: &[u64],
    policy: &CpuPolicy,
    pool: &rayon::ThreadPool,
    make: &F,
) -> Result<Vec<EpisodeRun>, MlpError>
where
    S: Sim + Send,
    F: Fn(u64) -> S + Sync,
{
    pool.install(|| {
        seeds
            .par_iter()
            .enumerate()
            .map(|(slot, seed)| {
                let mut sim = make(*seed);
                let sample_seed = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)
                    ^ ((update as u64)
                        .wrapping_add(1)
                        .wrapping_mul(0xbf58_476d_1ce4_e5b9))
                    ^ ((slot as u64).wrapping_mul(0x94d0_49bb_1331_11eb));
                run_episode_with_rng_seed(
                    &mut sim,
                    policy,
                    *seed,
                    sample_seed,
                    spec.max_steps,
                    Selection::Sample,
                    true,
                    config.sample_temp,
                )
            })
            .collect::<Result<Vec<_>, MlpError>>()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::batch::{log_prob_of, softmax_into};
    use crate::net::{CpuPolicy, PolicyScratch};
    use crate::ppo::tests::{ClockSim, ToggleSim};
    use or_ordr_learn::{ActionId, Observation, Sim, compute_state_features};

    #[test]
    fn one_rollout_keeps_the_terminal_reward_and_drops_a_truncated_episode() {
        let policy = CpuPolicy::fresh().expect("policy");
        let mut sim = ToggleSim { decided: false };
        let run =
            run_episode(&mut sim, &policy, 2000, 4, Selection::Sample, true).expect("episode");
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
        let noop = or_ordr_learn::feature_vector_with_state(
            &state,
            &observation,
            &ActionId::from("noop"),
        );
        let advance = or_ordr_learn::feature_vector_with_state(
            &state,
            &observation,
            &ActionId::from("advance"),
        );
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
        let run =
            run_episode(&mut sim, &policy, 4000, 12, Selection::Argmax, false).expect("episode");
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
        let run =
            run_episode(&mut sim, &policy, 4000, 1, Selection::Argmax, false).expect("episode");
        assert_eq!(run.samples[0].chosen_token, "advance");
        assert!(
            !run.samples[0].forced,
            "a tie is a policy choice, not the clock's"
        );
        assert_eq!(run.rounds, 2);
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
        let run =
            run_episode(&mut sim, &policy, 2000, 64, Selection::Sample, true).expect("episode");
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
}
