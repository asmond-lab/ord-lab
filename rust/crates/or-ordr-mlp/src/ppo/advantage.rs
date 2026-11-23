//! Terminal rewards, GAE and advantage normalisation.
//!
//! Part of [`super`] (docs/design/2026-11-23-honest-eval-pipeline.md 10).

use super::*;

/// The round the map's own clock stops at (`max_rounds: 66` in every training env): `o0o` ends the
/// game at the end of round 65, so a defeat can never be deeper than this.
pub(crate) const FINAL_ROUND: f64 = 66.0;

/// What a clear pays.
pub(crate) const CLEAR_REWARD: f64 = 1.0;

/// What a defeat pays before the round term: the map's own `-1`.
pub(crate) const DEFEAT_REWARD: f64 = -1.0;

/// How much of a defeat's `-1` a defeat at [`FINAL_ROUND`] gives back (`-1.0` -> `-0.2`).
///
/// 지우 님, 2026-11-19: *"졌어도 길게 갔으면 잘한 거다"*. The map pays one outcome at the end, so a
/// defeat at round 59 and a defeat at round 7 used to be the same sample: a batch with no win in it
/// taught the policy nothing about which of the two runs was worth repeating, and once the wins run
/// out ([`AdvantageNormalisation`]) a lane that cannot tell them apart has no signal left. The
/// defeats' depth is the only information the map gives about a run that did not clear, so a defeat
/// is paid by how far it got.
///
/// This is still a *terminal* term, not shaping: it is one scalar per episode, written into the
/// episode's return exactly where the `-1` was, and no step of the episode is paid anything. `0.8`
/// keeps every defeat strictly below every clear (`-0.2 < 1.0`), so the win/loss order is untouched
/// and a policy that trades a clear for a long defeat is still moving the wrong way.
pub(crate) const DEFEAT_ROUND_BONUS: f64 = 0.8;

/// What a defeat pays at a given depth: `-1.0` at round 0 rising to `-0.2` at [`FINAL_ROUND`].
///
/// `-0.99` at round 1, `-0.60` at round 33, `-0.27` at round 60, `-0.20` at round 66 and deeper.
pub(crate) fn defeat_reward(rounds: u32) -> f64 {
    let progress = (f64::from(rounds) / FINAL_ROUND).clamp(0.0, 1.0);
    DEFEAT_REWARD + DEFEAT_ROUND_BONUS * progress
}

/// Terminal return for surviving the final round with leaked lane creeps (`line_count > 0.0`).
///
/// Pure terminal outcome at episode end (zero step-by-step shaping): a true `line_count == 0.0`
/// clear earns [`CLEAR_REWARD`] (`+1.0`), while a leaky survival earns `+0.5` — matching GRPO's
/// outcome contrast (`use_grpo`) across both `grpo_group == 0` (Batch-Wide GAE PPO) and GRPO.
pub(crate) const LEAKY_WIN_REWARD: f64 = 0.5 * CLEAR_REWARD;

/// One episode's terminal return: `+1.0` for a `line_count == 0` clear, `+0.5` for a leaky win
/// (`won && line_count > 0`), [`defeat_reward`] for a defeat, `0.0` for a truncated episode
/// (which never trains).
pub(crate) fn terminal_reward_of(won: bool, lost: bool, rounds: u32, line_count: f64) -> f64 {
    if won {
        if line_count == 0.0 {
            CLEAR_REWARD
        } else {
            LEAKY_WIN_REWARD
        }
    } else if lost {
        defeat_reward(rounds)
    } else {
        0.0
    }
}

/// Compute Generalized Advantage Estimation (GAE) with `γ = 1.0` and pure terminal return `R`
/// (zero per-step reward shaping) over an episode's chronological non-forced usable samples.
///
/// For non-forced usable indices `idx[0..n]`:
/// - `t = n - 1`: `delta_t = R - V(s_t)`
/// - `t < n - 1`: `delta_t = V(s_{t+1}) - V(s_t)`
/// - backward recursion: `gae = delta_t + gae_lambda * gae`
///
/// When `gae_lambda == 1.0`, the telescoping sum equals Monte Carlo `R - V(s_t)` exactly.
pub fn compute_gae(samples: &mut [StepSample], gae_lambda: f64) {
    let indices: Vec<usize> = samples
        .iter()
        .enumerate()
        .filter(|(_, sample)| !sample.forced && sample.usable)
        .map(|(index, _)| index)
        .collect();
    if indices.is_empty() {
        return;
    }
    let mut gae = 0.0f64;
    let last = indices.len() - 1;
    for pos in (0..=last).rev() {
        let idx = indices[pos];
        let v_t = f64::from(samples[idx].value);
        let delta = if pos == last {
            samples[idx].episode_return - v_t
        } else {
            let next_idx = indices[pos + 1];
            f64::from(samples[next_idx].value) - v_t
        };
        gae = delta + gae_lambda * gae;
        samples[idx].gae_advantage = Some(gae as f32);
    }
}

/// How far apart two defeats must be before the batch may compare them, in rounds.
///
/// [`DEFEAT_ROUND_BONUS`] pays a defeat by its depth, so two defeats of different depth now carry
/// different returns and a batch of nothing but defeats can hold a comparison. What it must not hold
/// is a comparison between two runs that are the same run to within the map's own noise: a 40-round
/// defeat and a 42-round defeat are two draws from one distribution, and `(A - mean) / deviation`
/// would turn that two-round difference into a full-scale advantage - the same failure the
/// two-outcome gate fixed, one level down. Ten rounds is a tenth of the map's 66 and six or seven
/// minutes of play on the easy lane (rounds run 35-40 s), so the gate lets through "survived to
/// round 55" against "died at round 15" and refuses "38 against 35".
pub(crate) const MIN_CONTRAST_ROUNDS: f64 = 10.0;

/// [`MIN_CONTRAST_ROUNDS`] in the units the returns are in.
pub(crate) const MIN_CONTRAST_SPREAD: f64 = DEFEAT_ROUND_BONUS * MIN_CONTRAST_ROUNDS / FINAL_ROUND;

/// How one update turns its batch's `A = R - V` into a comparison between its actions.
///
/// The update acts on `(A - mean) / deviation` rather than on `A`, so what reaches the policy is which
/// of its actions did better than the others in this batch and not how the batch as a whole did. The
/// mean and the deviation are taken over the update's *episodes*; a batch whose episodes all ended
/// the same way is refused outright ([`Self::has_contrast`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AdvantageNormalisation {
    pub(super) mean: f32,
    pub(super) deviation: f32,
    /// False when the update's episodes hold no outcome difference worth comparing: every episode
    /// ended the same way, or the defeats it holds are all within [`MIN_CONTRAST_ROUNDS`] of each
    /// other. The batch then holds one bit of information repeated, and there is no comparison
    /// between its actions to learn from.
    pub(super) contrast: bool,
}

/// Below this the batch's advantages have no spread at all, so the scaling above is undefined.
///
/// The one-outcome case is decided by the outcomes themselves, not by this: a value head that varies
/// by state gives an all-loss batch a spread too.
pub(crate) const MIN_ADVANTAGE_DEVIATION: f32 = 1.0e-6;

impl AdvantageNormalisation {
    /// Measure one update's advantages. Mean and deviation are taken over the update's *episodes*,
    /// not over its decisions: at `γ = 1` every decision of an episode carries that episode's
    /// outcome, so a decision-weighted moment would count a 6,000-decision loss eight times a
    /// 749-decision win — the same length bias [`crate::batch::Payload::weights`] removes from the
    /// loss itself. `1 / T_episode` is exactly the weight that makes each episode count once.
    pub(super) fn of(samples: &[StepSample]) -> Self {
        let mut weight_total = 0.0f64;
        let mut weighted = 0.0f64;
        for sample in samples {
            let weight = f64::from(episode_weight(sample));
            weight_total += weight;
            weighted += weight * f64::from(sample.advantage());
        }
        if weight_total <= 0.0 {
            return Self {
                mean: 0.0,
                deviation: 0.0,
                contrast: false,
            };
        }
        // One outcome in the batch is one bit repeated: `R - mean(R)` is exactly zero for every
        // episode, whatever the value head says about their states. The spread below would still be
        // positive — a value head that varies by state always gives it one — and normalising by it
        // would turn the head's own noise into a direction to move the policy.
        //
        // Two defeats now differ by their depth (`defeat_reward`), so a batch of losses can carry a
        // comparison the batch of `-1`s never could. It counts only once the depth difference is
        // worth learning from (`MIN_CONTRAST_ROUNDS`): a spread of one or two rounds is the map's own
        // variance and normalising it would be the same noise, at full scale.
        let (low, high) =
            samples
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), sample| {
                    (
                        low.min(sample.episode_return),
                        high.max(sample.episode_return),
                    )
                });
        let mean = weighted / weight_total;
        let mut variance = 0.0f64;
        for sample in samples {
            let weight = f64::from(episode_weight(sample));
            let delta = f64::from(sample.advantage()) - mean;
            variance += weight * delta * delta;
        }
        Self {
            mean: mean as f32,
            deviation: (variance / weight_total).sqrt() as f32,
            contrast: high - low >= MIN_CONTRAST_SPREAD,
        }
    }

    /// True when the update's episodes hold a comparison worth acting on: two different map
    /// outcomes, or two defeats at least [`MIN_CONTRAST_ROUNDS`] apart.
    pub(super) fn has_contrast(&self) -> bool {
        self.contrast
    }

    /// `(A - mean) / deviation`: the same advantage, as a comparison between the batch's actions.
    ///
    /// A batch whose episodes all ended the same way normalises to `0.0` — no comparison, no
    /// update — which is the honest answer: `A = R - mean(R)` is exactly zero for every episode when
    /// every `R` is equal, and `or-ordr-learn`'s mean baseline is the same statement. Measured on the
    /// easy/off lane, that is the difference between an update that moved 57,287 of 283,906 weights on
    /// a batch of five defeats and no win, and one that moved none of the policy's 141,953. Defeats
    /// pay by depth ([`defeat_reward`]), so a batch of five defeats *does* compare its episodes now -
    /// but only when they are at least [`MIN_CONTRAST_ROUNDS`] apart.
    pub(super) fn apply(&self, advantage: f32) -> f32 {
        if !self.contrast || self.deviation <= MIN_ADVANTAGE_DEVIATION {
            return 0.0;
        }
        (advantage - self.mean) / self.deviation
    }
}
