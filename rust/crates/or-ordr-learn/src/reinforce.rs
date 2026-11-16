//! REINFORCE over the linear softmax policy, ported from `LinearSoftmaxPolicy.update` and
//! `autonomous_rl.train_passes`.
//!
//! The update is the oracle's, including its scaling, verbatim:
//!
//! ```text
//! used   = episodes where not truncated
//! R_i    = terminal reward of episode i (the map's +1/-1)
//! T_i    = decisions in episode i
//! r_i    = γ^rounds_i · R_i            (γ = 1 gives the oracle's r_i = R_i exactly)
//! b      = mean(r)                     (baseline = 'loo' replaces it with the leave-one-out mean)
//! A_i    = r_i - b
//! grad   = (1 / |used|) * sum_i (1 / steps_i) * sum_t A_i * (phi[a_t] - sum_k p_k phi_k)
//! w      = w + learning_rate * grad
//! ```
//!
//! Two scalings are load-bearing and must not be "improved". The per-episode `1 / steps_i` keeps a
//! 200-step episode from producing a gradient ~200x larger than a one-step one (the oracle's own
//! comment at `linear_policy.py:753`); the per-batch `1 / |used|` keeps the step independent of the
//! batch size. `tests::the_effective_step_is_pinned` pins `learning_rate * |grad|` so a future
//! rescale is caught.
//!
//! There is no entropy bonus and no reward shaping: `r` is the map's terminal ±1 only. This port
//! keeps the oracle's `discount` parameter (γ) for the pinned arithmetic, but the production default
//! is γ = 1: the return of the first decision is then exactly `R`, so a losing episode returns -1
//! no matter how long it survived. That is deliberate. At γ < 1 a longer episode at the same
//! defeat returns `γ^T · R`, which is strictly less negative, so the learner would be paid for
//! lasting longer. That is a survival signal, not the map's win/loss, and it is not allowed to be
//! the default or promotion evidence.
//!
//! # Why the default is not a discount below 1
//!
//! `tests::the_default_discount_has_no_survival_signal` pins the rule. The γ < 1 experiments stay
//! in this module as explicit, non-default configurations because they document the trap. With a
//! terminal-only reward the per-step advantage under `Baseline::Mean` is
//! `γ^{rounds−round_t+1}·R − mean(γ^rounds·R)`. At γ=0.99 the within-episode spread (≈0.03 between
//! round 1 and the last round) is ~40x the between-episode spread that carries the survival signal
//! (one extra round is `γ^k·0.01`). The gradient is then dominated by "actions taken later are
//! worse"; since `advance` is the only action that increments the round, the update teaches the
//! policy to stop advancing. Measured on Easy (20 seeds, 40 passes) at γ=0.99: `|w|` grows
//! 0.0024 → 0.0337 while `mean_rounds` stays flat at 3.85 ± 0.3 and the gradient magnitude is
//! ~6e-4, i.e. two orders of magnitude below what `lr = 4` needs to move a 1,016-slot vector. The
//! run was learning to survive, not to win.
//!
//! `Baseline::Round` and `AdvantageScale::Unit` remain available with no reward term:
//! `V(round_t)` removes the round offset (a state-only baseline), and dividing the pass by the
//! advantage's standard deviation is a scalar rescale of the same gradient direction.
//! `Baseline::Mean` + `AdvantageScale::Raw` is the oracle's arithmetic.

use serde::{Deserialize, Serialize};

use crate::linear::{
    compute_state_features, feature_vector_with_state, ActionId, LinearSoftmaxPolicy, Observation,
};
use crate::sim::{Lcg, Sim, StepResult};
use crate::LearnError;

/// Production learning rate: `autonomous_rl.LEARNING_RATE`.
///
/// The oracle has two numbers and they are easy to confuse: `LinearSoftmaxPolicy.update` defaults
/// its `lr` argument to `0.05`, but every production entry (`learn_smoke`, `autonomous_rl.train`)
/// passes `autonomous_rl.LEARNING_RATE = 4.0`. The port keeps the production value as the default.
pub const LEARNING_RATE: f64 = 4.0;
/// The `lr` default of `LinearSoftmaxPolicy.update` in the oracle (not used by production).
pub const UPDATE_DEFAULT_LEARNING_RATE: f64 = 0.05;
/// Default return discount γ: `1.0`.
///
/// The map pays only a terminal ±1 and the reward principle is win/loss only. At γ=1 every losing
/// episode returns exactly -1.0 however long it lasted, so the only signal is win vs loss.
/// `tests::the_default_discount_has_no_survival_signal` pins this and fails if this constant is
/// reverted to 0.99.
pub const DEFAULT_DISCOUNT: f64 = 1.0;

/// How the batch baseline is computed (`update(baseline='mean' | 'loo')`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Baseline {
    #[default]
    Mean,
    /// `A_i = r_i - mean_{j != i} r_j = r_i - (sum(r) - r_i) / (n - 1)`.
    Loo,
    /// State-value baseline: `A_{i,t} = γ^{rounds_i - round_t + 1}·R_i − V(round_t)`, where
    /// `V(round)` is the batch mean per-step return at that round. `round` is an observed field
    /// (`observation.round`), never hidden map state, so this is variance reduction, not shaping.
    /// It removes the part of the advantage that only says "this step is later in the episode",
    /// which otherwise dominates the gradient and is perfectly correlated with `advance` (the only
    /// action that increments the round).
    Round,
}

/// How the per-step advantage is scaled before it multiplies the score function.
///
/// This is a single scalar per pass and it never enters the reward: at γ < 1 the advantage of one
/// extra survived round is `γ^{rounds}·(1 − γ)` ≈ 0.01, so the unscaled gradient is ~40x too small
/// for `lr = 4` to move a 1,016-slot weight vector inside 40 passes. At the production γ=1 there is
/// no survival term at all; the rescale then applies to whatever signal a win/loss batch carries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdvantageScale {
    /// The oracle's scale, `A_t` as computed.
    #[default]
    Raw,
    /// `A_t / std(A)` over the pass's transitions: same gradient direction, unit scale.
    Unit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReinforceConfig {
    pub learning_rate: f64,
    pub baseline: Baseline,
    /// Truncated episodes have no map outcome and are excluded from the gradient (`reward` is 0).
    pub exclude_truncated: bool,
    /// γ, the return discount. The promotion default is `1.0`: a losing episode returns exactly the
    /// map's -1 regardless of length, so the only signal is win vs loss. Values below 1 make
    /// survival itself the signal and are for diagnosis only, never promotion evidence.
    pub discount: f64,
    /// Per-step advantage scale; [`AdvantageScale::Raw`] is the oracle's arithmetic.
    #[serde(default)]
    pub advantage_scale: AdvantageScale,
}

impl Default for ReinforceConfig {
    fn default() -> Self {
        Self {
            learning_rate: LEARNING_RATE,
            baseline: Baseline::Mean,
            exclude_truncated: true,
            discount: DEFAULT_DISCOUNT,
            advantage_scale: AdvantageScale::Raw,
        }
    }
}

/// One decision in an episode: every legal action's feature row, the sampled index, and the
/// softmax probabilities that were used (stored, exactly like `store_phis=True` in the oracle).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub phis: Vec<Vec<f64>>,
    pub action_index: usize,
    pub probs: Vec<f64>,
    /// The map round at this decision (`observation.round` before the step). The per-step advantage
    /// discounts by the rounds still to come, `γ^{rounds_total - round}`; `#[serde(default)]` keeps
    /// old traces loadable (round 0).
    #[serde(default)]
    pub round: u32,
}

/// One completed episode: its transitions and its terminal map reward.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpisodeTrace {
    pub transitions: Vec<Transition>,
    /// The environment's terminal reward (+1 clear, -1 defeat, 0 truncation). The simulator must
    /// return 0 before termination; this is not a shaped sum.
    pub reward: f64,
    pub truncated: bool,
    /// Rounds survived (`observation.round` when the episode ended). This is the discount horizon:
    /// the map's notion of survival is rounds, not decisions, and a stalling policy can lengthen an
    /// episode without surviving another round. `#[serde(default)]` keeps old traces loadable (they
    /// discount as round 0, i.e. undiscounted at any γ).
    #[serde(default)]
    pub rounds: u32,
}

/// The oracle's `update` report, field for field.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReinforceUpdate {
    pub applied: bool,
    pub n_used: usize,
    pub n_truncated_excluded: usize,
    pub no_return_variation: bool,
    pub baseline: Option<f64>,
    pub baseline_mode: Baseline,
    #[serde(default)]
    pub advantage_scale: AdvantageScale,
    pub advantages: Vec<f64>,
    pub param_delta_l2: f64,
    /// `|grad|` before the learning-rate scaling.
    pub grad_l2: f64,
    /// `|w|` after the update: the step-size diagnostic (`|w|` growing >10x across passes means the
    /// step is too large for this gradient magnitude).
    pub param_l2: f64,
    pub all_finite: bool,
}

/// Per-step advantages for the episodes the update keeps.
///
/// The oracle applies one advantage per episode to every step; that credits the episode's
/// *average* action, which in the real env teaches a policy to pad episodes with economy actions
/// instead of advancing. At γ=1 every exponent is 1, so the value is exactly `R_i - b` for every
/// step and the oracle's pinned update is unchanged.
///
/// `Baseline::Round` replaces the single scalar `b` with the batch's mean per-step return at each
/// observed round (`V(round_t)`), and `AdvantageScale::Unit` divides the whole pass by the
/// advantage's standard deviation. Neither touches `reward`: the map still pays one terminal ±1
/// and nothing else. The round baseline is a function of `observation.round` only.
fn per_step_advantages(
    used: &[(usize, &EpisodeTrace)],
    reported_baseline: f64,
    config: &ReinforceConfig,
) -> Vec<Vec<f64>> {
    let mut per_step: Vec<Vec<f64>> = Vec::with_capacity(used.len());
    match config.baseline {
        Baseline::Mean | Baseline::Loo => {
            for (_, episode) in used {
                per_step.push(
                    episode
                        .transitions
                        .iter()
                        .map(|step| {
                            step_advantage(episode, step, reported_baseline, config.discount)
                        })
                        .collect(),
                );
            }
        }
        Baseline::Round => {
            let mut sums: std::collections::BTreeMap<u32, (f64, usize)> =
                std::collections::BTreeMap::new();
            for (_, episode) in used {
                for step in &episode.transitions {
                    let value = step_return(episode, step, config.discount);
                    let entry = sums.entry(step.round).or_insert((0.0, 0));
                    entry.0 += value;
                    entry.1 += 1;
                }
            }
            for (_, episode) in used {
                per_step.push(
                    episode
                        .transitions
                        .iter()
                        .map(|step| {
                            let (sum, count) = sums[&step.round];
                            step_return(episode, step, config.discount) - sum / count as f64
                        })
                        .collect(),
                );
            }
        }
    }
    if config.advantage_scale == AdvantageScale::Unit {
        let count = per_step.iter().map(Vec::len).sum::<usize>();
        if count > 0 {
            let mean = per_step.iter().flat_map(|step| step.iter()).sum::<f64>() / count as f64;
            let variance = per_step
                .iter()
                .flat_map(|step| step.iter())
                .map(|value| (value - mean) * (value - mean))
                .sum::<f64>()
                / count as f64;
            let deviation = variance.sqrt();
            if deviation > 1e-12 {
                for value in per_step.iter_mut().flatten() {
                    *value /= deviation;
                }
            } else {
                for value in per_step.iter_mut().flatten() {
                    *value = 0.0;
                }
            }
        }
    }
    per_step
}

/// The exact policy-gradient update of `ordr/linear_policy.py:update`.
pub fn reinforce_batch(
    policy: &mut LinearSoftmaxPolicy,
    batch: &[EpisodeTrace],
    config: &ReinforceConfig,
) -> Result<ReinforceUpdate, LearnError> {
    let mut report = ReinforceUpdate {
        baseline_mode: config.baseline,
        advantage_scale: config.advantage_scale,
        all_finite: policy.weights.iter().all(|weight| weight.is_finite()),
        ..ReinforceUpdate::default()
    };
    if !(config.discount > 0.0 && config.discount <= 1.0) {
        return Err(LearnError::BadDiscount(config.discount.to_string()));
    }

    let used: Vec<(usize, &EpisodeTrace)> = batch
        .iter()
        .enumerate()
        .filter(|(_, episode)| !(config.exclude_truncated && episode.truncated))
        .collect();
    report.n_truncated_excluded = batch.len() - used.len();
    report.n_used = used.len();
    if used.is_empty() {
        report.no_return_variation = true;
        return Ok(report);
    }

    let returns: Vec<f64> = used
        .iter()
        .map(|(_, episode)| discounted_return(episode, config.discount))
        .collect();
    let mean_return = returns.iter().sum::<f64>() / returns.len() as f64;
    let (advantages, reported_baseline) = match config.baseline {
        // `Round`'s per-step baseline is `V(round)`; the episode-level summary reported here is
        // still the per-pass mean return, which is what the log's `baseline=` field means.
        Baseline::Mean | Baseline::Round => (
            returns.iter().map(|value| value - mean_return).collect(),
            mean_return,
        ),
        Baseline::Loo => {
            if returns.len() < 2 {
                (vec![0.0], mean_return)
            } else {
                let total: f64 = returns.iter().sum();
                (
                    returns
                        .iter()
                        .map(|value| value - (total - value) / (returns.len() - 1) as f64)
                        .collect(),
                    mean_return,
                )
            }
        }
    };
    // Per-step advantages. The oracle applies one advantage per episode to every step; that
    // credits the episode's *average* action, which in the real env teaches a policy to pad
    // episodes with economy actions instead of advancing. At γ=1 every exponent is 1, so the value
    // is exactly `R_i - b` for every step and the oracle's pinned update is unchanged.
    //
    // `Baseline::Round` replaces the single scalar `b` with the batch's mean per-step return at
    // each observed round (`V(round_t)`), and `AdvantageScale::Unit` divides the whole pass by the
    // advantage's standard deviation. Neither touches `reward`: the map still pays one terminal ±1
    // and nothing else.
    let per_step = per_step_advantages(&used, reported_baseline, config);

    let any_step_signal = per_step
        .iter()
        .any(|step| step.iter().any(|value| value.abs() >= 1e-15));
    report.baseline = Some(reported_baseline);
    report.advantages = advantages.clone();
    report.no_return_variation = !any_step_signal;
    if !any_step_signal {
        return Ok(report);
    }

    let mut gradient = vec![0.0; policy.weights.len()];
    for ((_, episode), advantages) in used.iter().zip(&per_step) {
        let mut episode_gradient = vec![0.0; policy.weights.len()];
        for (step, advantage) in episode.transitions.iter().zip(advantages) {
            let advantage = *advantage;

            let row = step
                .phis
                .get(step.action_index)
                .ok_or(LearnError::ActionIndex {
                    index: step.action_index,
                    actions: step.phis.len(),
                })?;
            if row.len() != policy.weights.len() {
                return Err(LearnError::FeatureMismatch {
                    features: row.len(),
                    schema: policy.weights.len(),
                });
            }
            let probabilities = if step.probs.len() == step.phis.len() {
                step.probs.clone()
            } else {
                let (_, probabilities) = policy.probabilities(&step.phis)?;
                probabilities
            };
            let mut expected = vec![0.0; policy.weights.len()];
            for (probability, features) in probabilities.iter().zip(step.phis.iter()) {
                if features.len() != policy.weights.len() {
                    return Err(LearnError::FeatureMismatch {
                        features: features.len(),
                        schema: policy.weights.len(),
                    });
                }
                for (slot, value) in expected.iter_mut().zip(features) {
                    *slot += probability * value;
                }
            }
            for (slot, (chosen, expected)) in row.iter().zip(expected.iter()).enumerate() {
                episode_gradient[slot] += advantage * (chosen - expected);
            }
        }
        let scale = 1.0 / episode.transitions.len().max(1) as f64;
        for (slot, value) in gradient.iter_mut().zip(episode_gradient) {
            *slot += value * scale;
        }
    }
    let scale = 1.0 / used.len().max(1) as f64;
    for value in &mut gradient {
        *value *= scale;
    }

    let delta = policy.apply_gradient(&gradient, config.learning_rate)?;
    report.grad_l2 = gradient
        .iter()
        .map(|value| value * value)
        .sum::<f64>()
        .sqrt();
    report.param_l2 = policy
        .weights
        .iter()
        .map(|value| value * value)
        .sum::<f64>()
        .sqrt();
    report.applied = true;
    report.param_delta_l2 = delta;
    report.all_finite = policy.weights.iter().all(|weight| weight.is_finite());
    Ok(report)
}

/// The discounted return at the episode's first decision: `γ^rounds · R`, where `rounds` is the
/// number of map rounds survived and `R` the terminal map reward. With a terminal-only reward the
/// whole sum is the last term, `sum_round γ^round r_round = γ^rounds R`. At `γ = 1` this is exactly
/// `R`, so the oracle's update is reproduced unchanged. Discounting by rounds (not decisions) is
/// what makes "dies at round 20" strictly better than "dies at round 6" at the same reward.
pub fn discounted_return(episode: &EpisodeTrace, discount: f64) -> f64 {
    if discount == 1.0 {
        return episode.reward;
    }
    episode.reward * discount.powi(episode.rounds as i32)
}

/// `A_{i,t} = γ^{rounds_i - round_t} · R_i - b`: the per-step advantage.
///
/// The terminal reward is still the map's ±1; this only decides **which step** receives it. At γ=1
/// every exponent is `1`, so the value is exactly `R_i - b` for every step — the oracle's value — and
/// the pinned update is untouched. At γ<1 a step taken in round `r_t` carries the terminal reward
/// discounted over the rounds still to come, so a step from a run that survived longer has a
/// strictly better (less negative) advantage at the same round.
pub fn step_advantage(
    episode: &EpisodeTrace,
    step: &Transition,
    baseline: f64,
    discount: f64,
) -> f64 {
    step_return(episode, step, discount) - baseline
}

/// The discounted terminal reward as seen from one decision: `γ^{rounds − round_t + 1} · R`.
///
/// The terminal reward lands at the end of the run's last round, so a decision taken in round
/// `r` is `rounds - r + 1` rounds away; the first decision therefore carries exactly the episode
/// return `γ^rounds · R`, which keeps the baseline and the per-step values on one scale.
pub fn step_return(episode: &EpisodeTrace, step: &Transition, discount: f64) -> f64 {
    let remaining = (episode.rounds as i32 - step.round as i32 + 1).max(0);
    episode.reward * discount.powi(remaining)
}

/// One independent uniform stream per episode seed.
///
/// The training loop used to thread a single `FnMut` through every episode in order, which pins the
/// draws to the scheduling order: whatever order episodes ran in, they consumed the same stream, so
/// a parallel fan-out would hand episode 7's uniforms to episode 3 and change the trained weights.
/// `seed_stream(seed)` instead seeds the crate's own [`Lcg`] from the episode seed, so episode N
/// draws the same numbers no matter which thread runs it, how many threads exist, or in what order
/// the pool joins. That is what makes `PassReport`s identical at `--threads 1` and
/// `--threads 8`.
pub fn seed_stream(seed: u64) -> impl FnMut() -> f64 {
    // Mix the seed before handing it to the crate's xorshift. `Lcg` shifts its state left by 13
    // bits on the first draw, so for a small seed (the 2000.. batch the CLI trains on) every early
    // `next_f64` is ~1e-13 and a whole first pass samples the same first action. The mix is the
    // splitmix64 finalizer, which is a fixed bijection of the seed: same seed in, same stream out,
    // adjacent seeds in, independent streams out. No dependency, no platform dependence.
    let mut mixed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^= mixed >> 31;
    let mut rng = Lcg::new(mixed);
    move || rng.next_f64()
}

/// One episode driven by the policy: sample only over the simulator's legal actions.
///
/// The policy gets exactly what `observe()` exposes plus the action identity, nothing else.
pub fn rollout(
    sim: &mut dyn Sim,
    policy: &LinearSoftmaxPolicy,
    uniform: &mut dyn FnMut() -> f64,
    max_steps: usize,
) -> Result<EpisodeRollout, LearnError> {
    let mut transitions = Vec::new();
    let mut reward = 0.0;
    let mut accepted = 0usize;
    let mut won = false;
    let mut lost = false;
    let mut done = false;
    let mut action_counts: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();

    while !done && transitions.len() < max_steps {
        let observation = sim.observe();
        let legal = sim.legal_actions();
        if legal.is_empty() {
            return Err(LearnError::EmptyActions);
        }
        // The state block is the same for every legal action, so it is measured once: this row set
        // is stored in the trace, which needs a `Vec` per action, but the sweep behind it does not
        // have to run per action.
        let state = compute_state_features(&observation);
        let phis: Vec<Vec<f64>> = legal
            .iter()
            .map(|action| feature_vector_with_state(&state, &observation, action).to_vec())
            .collect();
        let (index, _log_prob, probs) = policy.sample(&phis, uniform())?;
        let action: ActionId = legal[index].clone();
        let action_token = action.as_str().to_owned();
        let step: StepResult = sim.step(action);
        if step.info.accepted {
            accepted += 1;
            *action_counts.entry(action_token).or_insert(0) += 1;
        }
        reward += step.reward;
        done = step.done;
        won = step.info.won;
        lost = step.info.lost;
        transitions.push(Transition {
            phis,
            action_index: index,
            probs,
            round: observation.round.max(0.0) as u32,
        });
    }

    let steps = transitions.len();
    let observation = sim.observe();
    Ok(EpisodeRollout {
        trace: EpisodeTrace {
            transitions,
            reward: if done { reward } else { 0.0 },
            truncated: !done,
            rounds: observation.round.max(0.0) as u32,
        },
        steps,
        accepted,
        won,
        lost,
        stalled: false,
        observation,
        action_counts,
    })
}

/// Proves a non-advancing loop without assuming the whole state is comparable.
///
/// The state vector is not a safe cycle key: consecutive `advance` calls legitimately differ in
/// bookkeeping the policy never chose, and a key that includes such fields misses real loops, while
/// a key that omits them reports false ones -- measured: a full-vector key stalled every candidate in
/// a 30-generation run and sigma flared to its ceiling.
///
/// What actually identifies the measured failure is repetition that does not move the round: a
/// policy alternating `warehouse:ao_toggle` flips one bit forever at a fixed round. So the watch
/// counts consecutive rounds-without-progress instead, and only while the same round persists.
#[derive(Default)]
struct RepeatWatch {
    round: u32,
    same_round: usize,
}

impl RepeatWatch {
    /// How many decisions may pass inside one round before the episode is called a loop. A round's
    /// combat plus its shop phase fits well inside this, and the measured loop sat at round 2 for
    /// 12000 steps.
    const MAX_SAME_ROUND: usize = 400;

    fn observe(&mut self, observation: &Observation) -> bool {
        let round = observation.round as u32;
        if round != self.round {
            self.round = round;
            self.same_round = 0;
        }
        self.same_round += 1;
        self.same_round > Self::MAX_SAME_ROUND
    }
}

/// [`rollout`] with the policy's deterministic argmax instead of a softmax draw.
///
/// CEM scores a candidate by its argmax behaviour ([`crate::cem::argmax_episode`]), so an
/// evaluation that *samples* is measuring a different policy. The distinction is not cosmetic: a
/// candidate whose logits sit within a few percent of uniform samples close to a random action at
/// every step, while the same weights' argmax is a definite priority order. A log meant to certify
/// a searched policy must therefore be produced through this function and must say so - see
/// [`crate::eval::SummaryRecord::selection`].
/// Tie-break order for equal logits, applied before the environment's own order so a fully tied
/// (zero) policy still progresses a round instead of parking on `noop`.
///
/// Only the *ordering of tied candidates* is affected: a candidate with a strictly higher score
/// always wins, so this cannot override a trained preference. `advance` leads because it is the one
/// action that plays a round (`episode.rs:4445`); every other token falls back to its own name,
/// which keeps the choice deterministic and independent of the mask's iteration order.
fn tie_rank(token: &str) -> (u8, &str) {
    match token {
        "advance" => (0, token),
        "fuse" => (1, token),
        _ => (2, token),
    }
}

pub fn rollout_argmax(
    sim: &mut dyn Sim,
    policy: &LinearSoftmaxPolicy,
    max_steps: usize,
) -> Result<EpisodeRollout, LearnError> {
    let mut transitions = Vec::new();
    let mut reward = 0.0;
    let mut accepted = 0usize;
    let mut won = false;
    let mut lost = false;
    let mut done = false;
    let mut action_counts: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    // A deterministic policy on a deterministic map that revisits a state can never leave it, so the
    // loop is proved at the second visit rather than bounded at `max_steps`. The fingerprint covers
    // every resource a legal action can move, taken from the observation itself so it cannot drift
    // from what the policy actually sees.
    let mut repeats = RepeatWatch::default();

    while !done && transitions.len() < max_steps {
        let observation = sim.observe();
        // The map's round clock is a periodic timer, not a player action: `:28071` and `:28079`
        // both `call TimerStart(Kk,.5,true,SH)`, and `l0o` decrements `Tk` once per tick
        // (`:58286 set Tk=Tk-1`) until `Tk==0` (`:58279`) pauses it and evaluates the round trigger
        // (`:58282 call TriggerEvaluate(nQ)`). A player who buys nothing still sees the round end.
        // So exhausting a round's decision budget must *play the round*, not end the episode: the
        // previous behaviour returned `truncated: true, steps: 0` and threw away the round the
        // policy had already reached, which is why 97 of 100 easy episodes scored nothing. Here the
        // timer fires instead -- one forced `advance` (`episode.rs:4445`) and a fresh budget -- so a
        // policy that idles still progresses exactly as the map's clock does.
        if repeats.observe(&observation) {
            let forced = ActionId::from("advance");
            let step: StepResult = sim.step(forced);
            if step.info.accepted {
                accepted += 1;
                *action_counts.entry("advance".to_owned()).or_insert(0) += 1;
            }
            reward += step.reward;
            done = step.done;
            won = step.info.won;
            lost = step.info.lost;
            repeats = RepeatWatch::default();
            continue;
        }
        let legal = sim.legal_actions();
        if legal.is_empty() {
            return Err(LearnError::EmptyActions);
        }
        // An argmax rollout discards `phis` (see the `Transition` below), so the rows stay stack
        // arrays: one state block per step, one allocation for the whole row set.
        let state = compute_state_features(&observation);
        let phis = state.vectors(&observation, legal.iter());
        let (scores, probs) = policy.probabilities(&phis)?;
        // A tie must not park the episode: the map's wave timer runs on its own clock (`:28079`
        // `TimerStart(Kk,.5,true,SH)`), so doing nothing is not a neutral choice -- it freezes the
        // round, and only `advance` (`episode.rs:4445`) plays one. `legal` is ordered `noop` first
        // (`linear.rs:905-913`), so a strict-greater scan on an all-tied zero policy picks `noop`
        // forever and the repeat watch ends every episode at `steps: 0`. Breaking ties toward
        // `advance` keeps the argmax a well-defined function of the weights while making the
        // zero/untrained policy actually progress, which is what gives CEM a round to rank on.
        let mut index = usize::MAX;
        for (candidate, score) in scores.iter().enumerate() {
            let better = match index {
                usize::MAX => true,
                current => {
                    score > &scores[current]
                        || (score == &scores[current]
                            && tie_rank(legal[candidate].as_str()) < tie_rank(legal[current].as_str()))
                }
            };
            if better {
                index = candidate;
            }
        }
        let index = if index == usize::MAX { 0 } else { index };
        let action: ActionId = legal[index].clone();
        let action_token = action.as_str().to_owned();
        let step: StepResult = sim.step(action);
        if step.info.accepted {
            accepted += 1;
            *action_counts.entry(action_token).or_insert(0) += 1;
        }
        reward += step.reward;
        done = step.done;
        won = step.info.won;
        lost = step.info.lost;
        transitions.push(Transition {
            // An argmax rollout never forms a gradient: CEM scores a candidate by its argmax
            // behaviour and reads only `action_index`/`round`, while REINFORCE needs the per-action
            // feature block. Storing it cost `FEATURE_WIDTH * legal * 8` bytes per decision (~283 KB
            // at 1,041 features and 34 legal actions), invisible until the round clock advanced: at
            // 3,243 decisions that is ~918 MB per episode and a 16-episode eval peaked at 13.8 GB
            // RSS. Dropping it leaves the trace shape identical and keeps the eval in budget.
            phis: Vec::new(),
            action_index: index,
            probs,
            round: observation.round.max(0.0) as u32,
        });
    }

    let steps = transitions.len();
    let observation = sim.observe();
    Ok(EpisodeRollout {
        trace: EpisodeTrace {
            transitions,
            reward: if done { reward } else { 0.0 },
            truncated: !done,
            rounds: observation.round.max(0.0) as u32,
        },
        steps,
        accepted,
        won,
        lost,
        stalled: false,
        observation,
        action_counts,
    })
}

/// A rollout plus the structural facts the eval log records.
#[derive(Debug, Clone)]
pub struct EpisodeRollout {
    pub trace: EpisodeTrace,
    pub steps: usize,
    pub accepted: usize,
    pub won: bool,
    pub lost: bool,
    /// The argmax policy revisited a state it had already visited, so no further decision can
    /// change the outcome: the episode is in a cycle and cannot reach the last round.
    ///
    /// Without this an episode that only toggles a state back and forth runs to `max_steps` and is
    /// scored as if it had "survived" that long, which is the opposite of what it did. Measured
    /// shape: a CEM candidate that learned `warehouse:ao_toggle` spends 12000 steps at round 2 while
    /// the state flips between the same two values.
    pub stalled: bool,
    pub observation: Observation,
    pub action_counts: std::collections::BTreeMap<String, usize>,
}

impl EpisodeRollout {
    pub fn truncated(&self) -> bool {
        self.trace.truncated
    }

    pub fn valid_action_rate(&self) -> f64 {
        if self.steps == 0 {
            1.0
        } else {
            self.accepted as f64 / self.steps as f64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linear::{feature_vector, FEATURE_WIDTH};

    fn one_hot(index: usize) -> Vec<f64> {
        let mut row = vec![0.0; FEATURE_WIDTH];
        row[index] = 1.0;
        row
    }

    fn uniform() -> Vec<f64> {
        vec![1.0 / 3.0; 3]
    }

    fn episode(index: usize, advantage_sign: f64) -> EpisodeTrace {
        EpisodeTrace {
            transitions: vec![Transition {
                phis: vec![one_hot(0), one_hot(1), one_hot(2)],
                action_index: index,
                probs: uniform(),
                round: 1,
            }],
            reward: if advantage_sign > 0.0 { 1.0 } else { -1.0 },
            truncated: false,
            rounds: 1,
        }
    }

    /// The oracle's undiscounted update. Every pinned arithmetic assertion in this module is stated
    /// at γ=1; the discount is exercised separately below at explicit γ < 1 configurations
    /// (`discounted_return` and the synthetic survival environment), never through the default.
    fn oracle_config() -> ReinforceConfig {
        ReinforceConfig {
            discount: 1.0,
            ..ReinforceConfig::default()
        }
    }

    /// `rounds` decisions that all choose action 0 against a uniform policy, one terminal reward.
    fn trace_of(rounds: usize, reward: f64) -> EpisodeTrace {
        EpisodeTrace {
            transitions: (0..rounds)
                .map(|step| Transition {
                    phis: vec![one_hot(0), one_hot(1), one_hot(2)],
                    action_index: 0,
                    probs: uniform(),
                    round: step as u32 + 1,
                })
                .collect(),
            reward,
            truncated: false,
            rounds: rounds as u32,
        }
    }

    #[test]
    fn the_effective_step_is_pinned() {
        // Two one-step episodes with returns +1 and -1: mean baseline 0, advantages +1 and -1.
        // grad = ((e0 - p) - (e1 - p)) / 2 = ((2/3,-1/3,-1/3) - (-1/3,2/3,-1/3)) / 2
        //      = (0.5, -0.5, 0), |grad| = sqrt(0.5).
        let mut policy = LinearSoftmaxPolicy::new();
        let batch = vec![episode(0, 1.0), episode(1, -1.0)];
        let config = oracle_config();
        let report = reinforce_batch(&mut policy, &batch, &config).expect("update");
        assert!(report.applied);
        assert!((report.param_delta_l2 - 0.5f64.sqrt() * config.learning_rate).abs() < 1e-9);
        // learning_rate * |grad| is the step magnitude the learner actually takes.
        let step = config.learning_rate * 0.5f64.sqrt();
        assert!((report.param_delta_l2 - step).abs() < 1e-9);
        assert!(step > 2.0 && step < 3.5, "pinned effective step {step}");
        assert!((policy.weights[0] - 0.5 * config.learning_rate).abs() < 1e-12);
        assert!((policy.weights[1] + 0.5 * config.learning_rate).abs() < 1e-12);
        assert!((policy.weights[2]).abs() < 1e-12);
    }

    #[test]
    fn the_per_episode_length_division_is_kept() {
        // A four-step +1 episode next to a one-step -1 episode, mean baseline:
        //   grad = 1/2 * [ (1/4)(e0 - p) - (e1 - p) ] = (1/4, -3/8, 1/8)
        // With the same episodes but the +1 episode only one step long:
        //   grad = 1/2 * [ (e0 - p) - (e1 - p) ] = (1/2, -1/2, 0)
        // The 1/len factor is the oracle's, and removing it changes the step by 4x here.
        // The first step has the uniform policy; the other three are deterministic (probs 1,0,0)
        // on the chosen action, so they contribute exactly zero and only the 1/len factor moves.
        let mut long_transitions = vec![Transition {
            phis: vec![one_hot(0), one_hot(1), one_hot(2)],
            action_index: 0,
            probs: uniform(),
            round: 1,
        }];
        long_transitions.extend((0..3).map(|step| Transition {
            phis: vec![one_hot(0), one_hot(1), one_hot(2)],
            action_index: 0,
            probs: vec![1.0, 0.0, 0.0],
            round: step as u32 + 2,
        }));
        let long = EpisodeTrace {
            transitions: long_transitions,
            reward: 1.0,
            truncated: false,
            rounds: 4,
        };
        let short = EpisodeTrace {
            transitions: long.transitions[..1].to_vec(),
            reward: 1.0,
            truncated: false,
            rounds: 1,
        };
        let negative = episode(1, -1.0);
        let config = oracle_config();
        let mut long_policy = LinearSoftmaxPolicy::new();
        let mut short_policy = LinearSoftmaxPolicy::new();
        reinforce_batch(&mut long_policy, &[long, negative.clone()], &config).expect("long");
        reinforce_batch(&mut short_policy, &[short, negative], &config).expect("short");
        let lr = config.learning_rate;
        let expected_long = [0.25 * lr, -0.375 * lr, 0.125 * lr];
        let expected_short = [0.5 * lr, -0.5 * lr, 0.0];
        for (slot, expected) in expected_long.iter().enumerate() {
            assert!((long_policy.weights[slot] - expected).abs() < 1e-12);
        }
        for (slot, expected) in expected_short.iter().enumerate() {
            assert!((short_policy.weights[slot] - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn identical_returns_do_not_claim_learning() {
        let mut policy = LinearSoftmaxPolicy::new();
        let batch = vec![episode(0, -1.0), episode(1, -1.0)];
        let report =
            reinforce_batch(&mut policy, &batch, &ReinforceConfig::default()).expect("noop");
        assert!(report.no_return_variation);
        assert!(!report.applied);
        assert_eq!(report.param_delta_l2, 0.0);
        assert!(policy.weights.iter().all(|weight| *weight == 0.0));
    }

    #[test]
    fn truncation_is_excluded() {
        let mut policy = LinearSoftmaxPolicy::new();
        let mut truncated = episode(0, 1.0);
        truncated.truncated = true;
        truncated.reward = 0.0;
        let batch = vec![truncated, episode(0, -1.0), episode(1, -1.0)];
        let report =
            reinforce_batch(&mut policy, &batch, &ReinforceConfig::default()).expect("update");
        assert_eq!(report.n_truncated_excluded, 1);
        assert_eq!(report.n_used, 2);
        assert!(report.no_return_variation);
        assert!(!report.applied);
    }

    #[test]
    fn mixed_returns_change_finite_weights() {
        let mut policy = LinearSoftmaxPolicy::new();
        let report = reinforce_batch(
            &mut policy,
            &[episode(0, 1.0), episode(1, -1.0)],
            &ReinforceConfig {
                learning_rate: 0.2,
                ..ReinforceConfig::default()
            },
        )
        .expect("update");
        assert!(report.applied);
        assert!(!report.no_return_variation);
        assert!(report.param_delta_l2 > 0.0);
        assert!(report.all_finite);
        assert!(policy.weights.iter().all(|weight| weight.is_finite()));
    }

    #[test]
    fn leave_one_out_baseline_excludes_the_episode_itself() {
        let mut policy = LinearSoftmaxPolicy::new();
        let batch = vec![episode(0, 1.0), episode(1, -1.0), episode(2, -1.0)];
        let report = reinforce_batch(
            &mut policy,
            &batch,
            &ReinforceConfig {
                baseline: Baseline::Loo,
                ..oracle_config()
            },
        )
        .expect("update");
        // returns 1,-1,-1: baseline for the +1 episode is (-1-1)/2 = -1, advantage 2.
        assert_eq!(report.advantages, vec![2.0, -1.0, -1.0]);
        assert!(report.applied);
    }

    #[derive(Default)]
    struct RecordingSim {
        steps: usize,
        seen: Vec<String>,
    }

    impl Sim for RecordingSim {
        fn observe(&mut self) -> Observation {
            let step = self.steps as f64;
            Observation {
                round: step,
                gold: step * 137.0,
                wood: step * 7.0,
                line_count: (step * 3.0) % 11.0,
                army: vec!["h001".to_owned(), "h002".to_owned(), "h002".to_owned()],
                ..Observation::default()
            }
        }

        fn legal_actions(&mut self) -> Vec<ActionId> {
            [
                "noop",
                "advance",
                "buy_supply",
                "fuse:A005",
                "research:R000",
                "move:7:entry",
            ]
            .iter()
            .map(|name| ActionId::from(*name))
            .collect()
        }

        fn step(&mut self, action: ActionId) -> StepResult {
            self.seen.push(action.as_str().to_owned());
            self.steps += 1;
            let done = self.steps >= 6;
            StepResult {
                reward: 0.0,
                done,
                info: crate::sim::StepInfo {
                    accepted: true,
                    won: done,
                    lost: false,
                },
            }
        }

        fn reset(&mut self, _seed: u64) {
            self.steps = 0;
            self.seen.clear();
        }
    }

    fn patterned_policy() -> LinearSoftmaxPolicy {
        LinearSoftmaxPolicy::with_weights(
            (0..FEATURE_WIDTH)
                .map(|slot| ((slot % 13) as f64 - 6.0) / 50.0)
                .collect(),
        )
        .expect("weights")
    }

    #[test]
    fn capture_pre_edit_sampling() {
        let policy = patterned_policy();
        let mut sim = RecordingSim::default();
        let mut uniform = seed_stream(20_261_111);
        let episode = rollout(&mut sim, &policy, &mut uniform, 6).expect("rollout");
        eprintln!("SEEN={:?}", sim.seen);
        let indices: Vec<usize> = episode
            .trace
            .transitions
            .iter()
            .map(|step| step.action_index)
            .collect();
        eprintln!("INDICES={indices:?}");
        eprintln!("STEPS={} WON={}", episode.steps, episode.won);
        for step in &episode.trace.transitions {
            eprintln!("ROUND={} PROBS={:?}", step.round, step.probs);
        }
    }

    #[test]
    fn the_default_rate_is_the_production_rate() {
        assert_eq!(ReinforceConfig::default().learning_rate, LEARNING_RATE);
        assert_eq!(LEARNING_RATE, 4.0);
        assert_eq!(UPDATE_DEFAULT_LEARNING_RATE, 0.05);
        assert_eq!(ReinforceConfig::default().discount, DEFAULT_DISCOUNT);
        assert_eq!(DEFAULT_DISCOUNT, 1.0);
    }

    /// The library default stays the oracle's arithmetic; the CLI opts into the production
    /// estimator explicitly, so every pinned oracle assertion above keeps its meaning.
    #[test]
    fn the_oracle_arithmetic_is_the_library_default() {
        let config = ReinforceConfig::default();
        assert_eq!(config.baseline, Baseline::Mean);
        assert_eq!(config.advantage_scale, AdvantageScale::Raw);
    }

    fn round_config(scale: AdvantageScale) -> ReinforceConfig {
        // The round-baseline and unit-scale arithmetic below is a γ < 1 demonstration: at γ=1 an
        // all-loss batch carries no signal at all. These are explicit diagnostic configs, not the
        // production default.
        ReinforceConfig {
            baseline: Baseline::Round,
            advantage_scale: scale,
            discount: 0.99,
            ..ReinforceConfig::default()
        }
    }

    fn used_of(batch: &[EpisodeTrace]) -> Vec<(usize, &EpisodeTrace)> {
        batch
            .iter()
            .enumerate()
            .filter(|(_, episode)| !episode.truncated)
            .collect()
    }

    fn flat(advantages: &[Vec<f64>]) -> Vec<f64> {
        advantages.iter().flatten().copied().collect()
    }

    /// `V(round)` is the batch mean at that round, so every round's mean advantage is zero: the
    /// estimate no longer says "this step is later, therefore worse". The survival signal survives:
    /// at a shared round the longer episode is above the mean and the shorter one below it.
    #[test]
    fn the_round_baseline_removes_the_round_offset() {
        let batch = all_loss_batch();
        let used = used_of(&batch);
        let advantages = per_step_advantages(&used, -0.9, &round_config(AdvantageScale::Raw));
        let mut sums: std::collections::BTreeMap<u32, (f64, usize)> =
            std::collections::BTreeMap::new();
        for ((_, episode), values) in used.iter().zip(&advantages) {
            for (step, value) in episode.transitions.iter().zip(values) {
                let entry = sums.entry(step.round).or_insert((0.0, 0));
                entry.0 += value;
                entry.1 += 1;
            }
        }
        assert!(!sums.is_empty());
        for (round, (sum, count)) in &sums {
            assert!(
                (sum / *count as f64).abs() < 1e-12,
                "round {round} mean advantage {} is not zero",
                sum / *count as f64
            );
        }
        // At round 3, the 6-step run is 3 rounds from its defeat at 6, and the 3-step run ends on
        // its last round: the longer run must get the better (less negative -> positive) credit.
        let at = |length: usize| {
            let index = used
                .iter()
                .position(|(_, episode)| episode.rounds as usize == length)
                .expect("episode of that length");
            advantages[index][2]
        };
        assert!(at(6) > 0.0, "6-round run at its last step: {}", at(6));
        assert!(at(3) < 0.0, "3-round run at its last step: {}", at(3));
        assert!(at(6) > at(3));
    }

    /// Unit scaling is a scalar rescale: `A_unit = A_raw / std(A_raw)`, so the direction and every
    /// sign are preserved and the pass's standard deviation becomes 1.
    #[test]
    fn unit_advantage_scale_preserves_direction() {
        let batch = all_loss_batch();
        let used = used_of(&batch);
        let raw = flat(&per_step_advantages(
            &used,
            -0.9,
            &round_config(AdvantageScale::Raw),
        ));
        let unit = flat(&per_step_advantages(
            &used,
            -0.9,
            &round_config(AdvantageScale::Unit),
        ));
        let mean = raw.iter().sum::<f64>() / raw.len() as f64;
        let deviation = (raw
            .iter()
            .map(|value| (value - mean) * (value - mean))
            .sum::<f64>()
            / raw.len() as f64)
            .sqrt();
        assert!(deviation > 0.0);
        for (raw, unit) in raw.iter().zip(&unit) {
            assert!((unit - raw / deviation).abs() < 1e-12, "{raw} -> {unit}");
            assert_eq!(raw.is_sign_negative(), unit.is_sign_negative());
        }
        let unit_mean = unit.iter().sum::<f64>() / unit.len() as f64;
        let unit_deviation = (unit
            .iter()
            .map(|value| (value - unit_mean) * (value - unit_mean))
            .sum::<f64>()
            / unit.len() as f64)
            .sqrt();
        assert!((unit_deviation - 1.0).abs() < 1e-9, "{unit_deviation}");
    }

    /// The reason for the new defaults, as arithmetic: on the same all-loss batch the oracle's raw
    /// step is ~40x smaller than the unit-scaled step, which is the gap between `|w|` ~0.03 after 40
    /// passes and a weight vector large enough to change the softmax.
    #[test]
    fn unit_scaling_is_the_step_size_the_raw_scale_cannot_reach() {
        let batch = all_loss_batch();
        let mut raw_policy = LinearSoftmaxPolicy::new();
        let mut unit_policy = LinearSoftmaxPolicy::new();
        let raw = reinforce_batch(&mut raw_policy, &batch, &round_config(AdvantageScale::Raw))
            .expect("raw update");
        let unit = reinforce_batch(
            &mut unit_policy,
            &batch,
            &round_config(AdvantageScale::Unit),
        )
        .expect("unit update");
        assert!(raw.applied && unit.applied);
        assert!(
            unit.param_delta_l2 > 10.0 * raw.param_delta_l2,
            "raw {} vs unit {}",
            raw.param_delta_l2,
            unit.param_delta_l2
        );
    }

    /// A batch of all-loss episodes with varied lengths and actions, as a real easy run looks.
    fn all_loss_batch() -> Vec<EpisodeTrace> {
        (1..=6usize)
            .map(|length| EpisodeTrace {
                transitions: (0..length)
                    .map(|step| Transition {
                        phis: vec![one_hot(0), one_hot(1), one_hot(2)],
                        action_index: step % 3,
                        probs: uniform(),
                        round: step as u32 + 1,
                    })
                    .collect(),
                reward: -1.0,
                truncated: false,
                rounds: length as u32,
            })
            .collect()
    }

    /// The lead's rule as an assertion: at the default discount the return of every losing episode
    /// is exactly the map's -1 whatever its length, so a policy cannot be paid for lasting longer.
    /// This fails if `DEFAULT_DISCOUNT` is reverted to 0.99.
    #[test]
    fn the_default_discount_has_no_survival_signal() {
        let short = trace_of(6, -1.0);
        let long = trace_of(20, -1.0);
        assert_eq!(discounted_return(&short, DEFAULT_DISCOUNT), -1.0);
        assert_eq!(discounted_return(&long, DEFAULT_DISCOUNT), -1.0);
        // A win is +1 and a defeat is -1; nothing in between depends on duration.
        assert_eq!(discounted_return(&trace_of(3, 1.0), DEFAULT_DISCOUNT), 1.0);
        // The default discount is the oracle's undiscounted value.
        assert_eq!(discounted_return(&long, 1.0), -1.0);
    }

    /// A below-1 discount is exactly what makes a longer defeat better. It is kept as an explicit,
    /// non-default configuration so the rejected mechanism stays inspectable.
    #[test]
    fn a_below_one_discount_makes_a_longer_episode_strictly_better() {
        let short = trace_of(6, -1.0);
        let long = trace_of(20, -1.0);
        assert!(discounted_return(&long, 0.99) > discounted_return(&short, 0.99));
        assert!(discounted_return(&long, 0.99) < 0.0, "still a defeat");
        assert_eq!(discounted_return(&short, 0.99), -0.99f64.powi(6));
    }

    #[test]
    fn an_all_loss_batch_has_no_signal_at_the_default_discount() {
        let mut policy = LinearSoftmaxPolicy::new();
        let report = reinforce_batch(&mut policy, &all_loss_batch(), &ReinforceConfig::default())
            .expect("noop");
        assert!(report.no_return_variation, "every return is -1");
        assert!(!report.applied);
        assert_eq!(report.param_delta_l2, 0.0);
        assert!(policy.weights.iter().all(|weight| *weight == 0.0));
    }

    /// The rejected mechanism, kept explicit: at γ=0.99 an all-loss batch does produce a gradient
    /// that ranks longer episodes above shorter ones. That is precisely the survival signal the
    /// production default forbids.
    #[test]
    fn a_below_one_discount_would_give_the_all_loss_batch_a_signal() {
        let mut policy = LinearSoftmaxPolicy::new();
        let config = ReinforceConfig {
            discount: 0.99,
            ..ReinforceConfig::default()
        };
        let report = reinforce_batch(&mut policy, &all_loss_batch(), &config).expect("update");
        assert!(!report.no_return_variation);
        assert!(report.applied);
        assert!(report.param_delta_l2 > 0.0, "non-zero gradient at γ=0.99");
        assert!(policy.weights.iter().any(|weight| *weight != 0.0));
        // The advantage is monotone in survival: the longest episode is above the baseline and the
        // shortest below it, with the same -1 terminal reward.
        let advantages = &report.advantages;
        assert!(advantages[5] > 0.0, "6-step advantage {advantages:?}");
        assert!(advantages[0] < 0.0, "1-step advantage {advantages:?}");
        assert!(advantages[5] > advantages[4] && advantages[4] > advantages[3]);
    }

    #[test]
    fn a_discount_outside_the_unit_interval_is_refused() {
        let mut policy = LinearSoftmaxPolicy::new();
        for bad in [0.0, -0.5, 1.5, f64::NAN] {
            let config = ReinforceConfig {
                discount: bad,
                ..ReinforceConfig::default()
            };
            assert!(
                reinforce_batch(&mut policy, &all_loss_batch(), &config).is_err(),
                "discount {bad} must be refused"
            );
        }
    }

    /// A two-outcome environment whose only difference is survival length: `advance` continues (up
    /// to four steps), every other action ends the episode immediately, and every termination pays
    /// exactly -1. Nothing but the discount can distinguish the outcomes.
    struct SurvivalSim {
        steps: usize,
    }

    impl Sim for SurvivalSim {
        fn observe(&mut self) -> Observation {
            // Rounds advance with steps so that the discount horizon moves, exactly as the map's
            // round counter does.
            Observation {
                round: self.steps as f64,
                ..Observation::default()
            }
        }

        fn legal_actions(&mut self) -> Vec<ActionId> {
            vec![
                ActionId::from("noop"),
                ActionId::from("advance"),
                ActionId::from("buy_supply"),
            ]
        }

        fn step(&mut self, action: ActionId) -> StepResult {
            self.steps += 1;
            let continues = action.as_str() == "advance" && self.steps < 4;
            StepResult {
                reward: if continues { 0.0 } else { -1.0 },
                done: !continues,
                info: crate::sim::StepInfo {
                    accepted: true,
                    won: false,
                    lost: !continues,
                },
            }
        }

        fn reset(&mut self, _seed: u64) {
            self.steps = 0;
        }
    }

    fn train_survival(policy: &mut LinearSoftmaxPolicy, passes: usize, config: &ReinforceConfig) {
        let mut rng = crate::sim::Lcg::new(7);
        let mut uniform = move || rng.next_f64();
        for _ in 0..passes {
            let mut batch = Vec::with_capacity(32);
            for seed in 0..32u64 {
                let mut sim = SurvivalSim { steps: 0 };
                sim.reset(seed);
                batch.push(
                    rollout(&mut sim, policy, &mut uniform, 8)
                        .expect("rollout")
                        .trace,
                );
            }
            reinforce_batch(policy, &batch, config).expect("update");
        }
    }

    fn advance_probability(policy: &LinearSoftmaxPolicy) -> f64 {
        let legal = ["noop", "advance", "buy_supply"]
            .iter()
            .map(|name| feature_vector(&Observation::default(), &ActionId::from(*name)).to_vec())
            .collect::<Vec<_>>();
        let (_, probabilities) = policy.probabilities(&legal).expect("probabilities");
        probabilities[1]
    }

    /// The rejected mechanism, kept explicit: only an artificially low γ makes the learner prefer
    /// the longer-surviving action. This is why the default is 1.0.
    #[test]
    fn a_below_one_discount_converges_to_the_longer_survival() {
        let mut policy = LinearSoftmaxPolicy::new();
        assert!((advance_probability(&policy) - 1.0 / 3.0).abs() < 1e-12);
        let config = ReinforceConfig {
            discount: 0.99,
            ..ReinforceConfig::default()
        };
        train_survival(&mut policy, 400, &config);
        let probability = advance_probability(&policy);
        assert!(
            probability > 0.9,
            "a below-one discount learns to survive longer, got {probability}"
        );
    }

    #[test]
    fn without_discounting_the_same_environment_cannot_be_learned() {
        // Every episode pays the same -1, so every advantage is zero and the policy never moves.
        let mut policy = LinearSoftmaxPolicy::new();
        train_survival(&mut policy, 400, &oracle_config());
        let probability = advance_probability(&policy);
        assert!(
            (probability - 1.0 / 3.0).abs() < 1e-12,
            "γ=1 must leave the policy at the uniform prior, got {probability}"
        );
        assert!(policy.weights.iter().all(|weight| *weight == 0.0));
    }

    /// A round costs `BUYS_PER_ROUND` buys and then one `advance`; advancing early (or idling) ends
    /// the episode. Surviving longer therefore costs **more** decisions per round, the opposite of
    /// the step-count incentive. This is the real environment's shape: spending gold on army is what
    /// extends survival.
    struct BuyThenAdvanceSim {
        round: u32,
        buys: u32,
    }

    const BUYS_PER_ROUND: u32 = 2;
    const ADVANCES_TO_END: u32 = 3;

    impl Sim for BuyThenAdvanceSim {
        fn observe(&mut self) -> Observation {
            Observation {
                round: f64::from(self.round),
                army_size: f64::from(self.buys) * 25.0,
                gold: 1000.0 - f64::from(self.buys) * 100.0,
                ..Observation::default()
            }
        }

        fn legal_actions(&mut self) -> Vec<ActionId> {
            vec![
                ActionId::from("advance"),
                ActionId::from("buy_supply"),
                ActionId::from("noop"),
            ]
        }

        fn step(&mut self, action: ActionId) -> StepResult {
            let end = |reward: f64| StepResult {
                reward,
                done: true,
                info: crate::sim::StepInfo {
                    accepted: true,
                    won: false,
                    lost: true,
                },
            };
            let go_on = StepResult {
                reward: 0.0,
                done: false,
                info: crate::sim::StepInfo {
                    accepted: true,
                    won: false,
                    lost: false,
                },
            };
            match action.as_str() {
                "buy_supply" => {
                    self.buys += 1;
                    go_on
                }
                "advance" if self.buys >= BUYS_PER_ROUND => {
                    self.round += 1;
                    self.buys = 0;
                    if self.round > ADVANCES_TO_END {
                        end(-1.0)
                    } else {
                        go_on
                    }
                }
                // Advancing before the round's buys, or idling, ends the run early.
                _ => end(-1.0),
            }
        }

        fn reset(&mut self, _seed: u64) {
            self.round = 1;
            self.buys = 0;
        }
    }

    fn train_buy_advance(
        policy: &mut LinearSoftmaxPolicy,
        config: &ReinforceConfig,
        passes: usize,
    ) {
        let mut rng = crate::sim::Lcg::new(11);
        let mut uniform = move || rng.next_f64();
        for _ in 0..passes {
            let mut batch = Vec::with_capacity(32);
            for seed in 0..32u64 {
                let mut sim = BuyThenAdvanceSim { round: 1, buys: 0 };
                sim.reset(seed);
                batch.push(
                    rollout(&mut sim, policy, &mut uniform, 32)
                        .expect("rollout")
                        .trace,
                );
            }
            reinforce_batch(policy, &batch, config).expect("update");
        }
    }

    fn mean_rounds(policy: &LinearSoftmaxPolicy) -> f64 {
        let mut rng = crate::sim::Lcg::new(11);
        let mut uniform = move || rng.next_f64();
        let mut total = 0.0;
        for seed in 0..32u64 {
            let mut sim = BuyThenAdvanceSim { round: 1, buys: 0 };
            sim.reset(seed);
            total += f64::from(
                rollout(&mut sim, policy, &mut uniform, 32)
                    .expect("rollout")
                    .trace
                    .rounds,
            );
        }
        total / 32.0
    }

    /// KNOWN LIMIT, pinned at the diagnostic γ=0.99: even with per-step advantages, 600 passes move
    /// this environment only a little (1.125 -> ~1.4 rounds). Reaching a long run needs a
    /// three-action sequence repeated, and success is rare enough that the sampled advantages stay
    /// dominated by noise. The credit change is necessary and not sufficient; this test exists so a
    /// future fix is visible as a change here. At the production γ=1 the batch has no signal at all.
    #[test]
    fn the_sparse_action_cost_route_is_not_learned_yet() {
        let mut policy = LinearSoftmaxPolicy::new();
        let before = mean_rounds(&policy);
        assert!(before < 1.6, "the uniform policy advances early: {before}");
        let config = ReinforceConfig {
            discount: 0.99,
            ..ReinforceConfig::default()
        };
        train_buy_advance(&mut policy, &config, 600);
        let after = mean_rounds(&policy);
        eprintln!("buy-advance route: before {before}, after {after}");
        assert!(
            after > before,
            "the discount still moves the policy: {before} -> {after}"
        );
        assert!(
            after < 2.0,
            "per-step credit alone does not solve the sparse buy-buy-advance route: {after}"
        );
    }

    #[test]
    fn without_discounting_the_action_cost_environment_cannot_be_learned() {
        let mut policy = LinearSoftmaxPolicy::new();
        let before = mean_rounds(&policy);
        train_buy_advance(&mut policy, &oracle_config(), 600);
        let after = mean_rounds(&policy);
        assert!(
            (after - before).abs() < 1e-9,
            "γ=1 leaves the policy untouched: before {before}, after {after}"
        );
        assert!(policy.weights.iter().all(|weight| *weight == 0.0));
    }

    fn round_step(round: u32, action: usize) -> Transition {
        Transition {
            phis: vec![one_hot(0), one_hot(1), one_hot(2)],
            action_index: action,
            probs: uniform(),
            round,
        }
    }

    /// The step-level survival signal, at the diagnostic γ=0.99: the same action, taken in the same
    /// round, is worth more in a run that survived one more round. `A(long) - A(short) =
    /// γ^k·R − γ^{k+1}·R` with `R = -1`, i.e. `γ^k (1 - γ) > 0`. At the default γ=1 both collapse to
    /// exactly `R - b`, as the second half asserts.
    #[test]
    fn at_a_below_one_discount_an_extra_round_makes_the_same_step_strictly_better() {
        let step = round_step(3, 1); // "advance"
        let trace = |rounds: u32| EpisodeTrace {
            transitions: vec![step.clone()],
            reward: -1.0,
            truncated: false,
            rounds,
        };
        let baseline = -0.95;
        let short = step_advantage(&trace(6), &step, baseline, 0.99);
        let long = step_advantage(&trace(7), &step, baseline, 0.99);
        assert!(
            long > short,
            "the advance that reaches a longer run must be better: {short} vs {long}"
        );
        let gain = long - short;
        let expected = 0.99f64.powi(4) * (1.0 - 0.99);
        assert!((gain - expected).abs() < 1e-12, "gain {gain} vs {expected}");
        // γ=1 (the default): both collapse to exactly `R - b`, the oracle's value.
        assert_eq!(
            step_advantage(&trace(6), &step, baseline, DEFAULT_DISCOUNT),
            -1.0 - baseline
        );
        assert_eq!(
            step_advantage(&trace(7), &step, baseline, DEFAULT_DISCOUNT),
            -1.0 - baseline
        );
    }

    /// The buy-then-advance shape at the diagnostic γ=0.99: steps of the same run no longer share
    /// one advantage. The advance that opens round 2 carries a different credit from the buys of
    /// round 1 (and from the round-2 buys), because credit is a function of the round. Within one
    /// round the credit is necessarily equal — a round-level discount cannot distinguish two actions
    /// taken at the same round.
    #[test]
    fn buys_and_advances_are_credited_by_round() {
        let discount = 0.99;
        let episode = EpisodeTrace {
            transitions: vec![
                round_step(1, 2), // buy
                round_step(1, 2), // buy
                round_step(1, 1), // advance (still chosen in round 1)
                round_step(2, 2), // buy in round 2
                round_step(2, 1), // advance
            ],
            reward: -1.0,
            truncated: false,
            rounds: 3,
        };
        let baseline = -0.95;
        let a = |index: usize| {
            step_advantage(&episode, &episode.transitions[index], baseline, discount)
        };
        // A terminal defeat is a cost in the future, so an earlier round discounts it more: the
        // round-1 steps carry a better (less negative) advantage than the round-2 steps.
        assert!(
            a(0) > a(3),
            "round-1 steps are better credited than round-2 steps"
        );
        assert!(a(2) > a(4), "the later advance is closer to the defeat");
        assert_eq!(a(0), a(1), "same round, same credit");
        assert_eq!(
            a(0),
            a(2),
            "buy and advance in one round share the round's credit"
        );
    }
}
