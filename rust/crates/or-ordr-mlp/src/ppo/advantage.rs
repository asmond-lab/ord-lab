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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::batch::StepSample;
    use crate::ppo::tests::fixture;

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
}
