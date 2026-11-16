//! Cross-entropy method: evolve the policy's weights against the map's own win/loss outcome.
//!
//! REINFORCE cannot start here. An all-zero policy loses every Easy episode, so every return is
//! exactly -1, the advantage is 0 and the gradient is identically 0. Shaping the reward with
//! survival was rejected: the contract is "reward is win/loss only".
//!
//! CEM needs no reward. It scores a candidate weight vector by how often it actually clears the
//! map, keeps the best `elite_frac`, and redraws from their mean and sigma. The map, the reward and
//! the observation are untouched: a candidate that never wins simply scores 0.
//!
//! Every Gaussian draw is addressed by `(seed, generation, candidate, index)`, so a run reproduces
//! exactly regardless of thread count.
//!
//! # Two reasons a naive search finds nothing
//!
//! *Dimensionality.* Only some feature slots can change one action's logit relative to another.
//! The first 1,016 oracle slots put every observation scalar into every action's vector, so those
//! cancel in softmax and are inert; a Gaussian draw on an inert slot is pure noise that dilutes the
//! search. Sampling `FEATURE_WIDTH` slots when only ~100 can matter is a hopeless search space.
//! [`action_discriminative_slots`] measures the useful set from the feature vectors themselves - a
//! slot is discriminative iff two legal actions disagree on it - and
//! `CemConfig::search_slots` confines the draw to that set. The measurement is about the math, not
//! about the schema's names: the oracle name list is documented as misaligned with the value
//! layout (`linear::` module docs), so a name-derived mask would sample the wrong slots.
//!
//! *Ties.* A clear-rate score is discrete. When every candidate in a generation scores the same
//! value (the usual all-zero case) the ranking carries no information: the "elite" set is an
//! arbitrary subset of random vectors, averaging it pulls the mean nowhere, and the variance of
//! independent draws shrinks sigma by roughly `1/sqrt(population)`. Left alone the search freezes
//! at `sigma_floor` and never moves again. `run_cem` therefore refits only on a generation whose
//! scores are not all tied; a tied generation keeps the mean and flares sigma instead. With a
//! clear-rate score "not all tied" means "at least one candidate scored above zero", so the
//! invariant is: sigma only shrinks on a generation where some candidate actually cleared.

use crate::linear::{compute_state_features, LinearSoftmaxPolicy};
use crate::sim::{Lcg, Sim};

#[derive(Debug, Clone, PartialEq)]
pub struct GenerationReport {
    pub generation: usize,
    pub best_score: f64,
    pub mean_score: f64,
    pub elite_score: f64,
    pub sigma: f64,
    /// Slots this generation's candidates could move (0 when every slot was in scope and the
    /// width was not supplied).
    pub sampled_dims: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CemConfig {
    pub population: usize,
    pub elite_frac: f64,
    pub sigma: f64,
    /// Floor on sigma, so the search cannot collapse to a point and stop exploring.
    pub sigma_floor: f64,
    pub episodes_per_candidate: usize,
    /// Feature slots the search may move; `None` samples every slot.
    ///
    /// A slot that holds the same value for every legal action cancels in softmax, so a draw on it
    /// cannot change the policy's choice: it only adds noise. Restricting the draw to the slots
    /// that *can* separate two legal actions turns a `FEATURE_WIDTH` search into a search over the
    /// action-identity and state-x-action slots. [`discriminative_slots`] derives that set from the
    /// feature vectors; every slot outside it stays exactly `0.0` in every sample.
    pub search_slots: Option<Vec<usize>>,
    /// Multiplier applied to sigma on a generation with no ranking signal (every candidate tied).
    pub sigma_flare: f64,
    /// Upper bound on a flared sigma, so a hopeless search cannot diverge without limit.
    pub sigma_ceiling: f64,
}

impl Default for CemConfig {
    fn default() -> Self {
        Self {
            population: 8,
            elite_frac: 0.25,
            sigma: 1.0,
            sigma_floor: 0.02,
            episodes_per_candidate: 8,
            search_slots: None,
            sigma_flare: 1.5,
            sigma_ceiling: 8.0,
        }
    }
}

impl CemConfig {
    /// Confine the Gaussian draw to [`crate::linear::action_dependent_slots`].
    ///
    /// The scope is derived from the feature map alone (no episode, no walk, no policy), so this is
    /// the same search over the same policy class with the inert half of the vector frozen at
    /// `0.0`: a slot every legal action shares cancels in softmax, and a draw on it only dilutes
    /// the draw that does matter.
    ///
    /// # Why it is not the default
    ///
    /// The project contract pins the training path to `search_slots = None` (full width) and
    /// forbids fixing the range from a walk or a known policy; `tests/learning_contract.rs` pins the
    /// CLI line that does it. Turning this on is therefore a contract decision, not a code change,
    /// and it arrives as an explicit constructor so that a run which uses it says so.
    pub fn action_scoped(mut self) -> Self {
        self.search_slots = Some(crate::linear::action_dependent_slots().to_vec());
        self
    }
}

fn unit_normal(seed: u64, generation: usize, candidate: usize, index: usize) -> f64 {
    let mixed = seed
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add((generation as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9))
        .wrapping_add((candidate as u64).wrapping_mul(0x94d0_49bb_1331_11eb))
        .wrapping_add(index as u64);
    let mut rng = Lcg::new(mixed);
    let u1 = rng.next_f64().max(1e-12);
    let u2 = rng.next_f64();
    (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
}

/// Expand `search_slots` into a per-slot mask of length `width`.
///
/// Out-of-range indices are ignored rather than trusted: a stale selection list must not panic a
/// long search. `None` yields no mask, meaning "every slot is in scope".
fn mask_for(width: usize, search_slots: Option<&[usize]>) -> Option<Vec<bool>> {
    search_slots.map(|slots| {
        let mut mask = vec![false; width];
        for &slot in slots {
            if let Some(entry) = mask.get_mut(slot) {
                *entry = true;
            }
        }
        mask
    })
}

pub fn sample_candidate(
    mean: &[f64],
    sigma: f64,
    seed: u64,
    generation: usize,
    candidate: usize,
) -> Vec<f64> {
    sample_candidate_masked(mean, sigma, seed, generation, candidate, None)
}

/// [`sample_candidate`] restricted to `mask` (a `true` entry means "samplable").
///
/// The draw for slot `index` is still addressed by the global `index`, not by its position among
/// the sampled slots, so a masked sample is byte-identical to the unmasked one on every slot the
/// mask keeps: turning the mask on cannot change an in-scope draw, only freeze the rest. Slots
/// outside the mask are set to exactly `0.0`, never to a small perturbation.
pub fn sample_candidate_masked(
    mean: &[f64],
    sigma: f64,
    seed: u64,
    generation: usize,
    candidate: usize,
    mask: Option<&[bool]>,
) -> Vec<f64> {
    mean.iter()
        .enumerate()
        .map(|(index, centre)| {
            let in_scope = mask.is_none_or(|mask| mask.get(index).copied().unwrap_or(false));
            if in_scope {
                centre + sigma * unit_normal(seed, generation, candidate, index)
            } else {
                0.0
            }
        })
        .collect()
}

/// Slots on which at least two of the given action rows disagree.
///
/// `rows` are the feature vectors of the legal actions for one observation (or a union of such
/// sets, taken slot by slot). A slot equal across all of them cannot change one action's logit
/// relative to another, so it is inert in softmax and is not worth sampling. The result is sorted
/// and de-duplicated, and is derived only from the values, so it cannot drift from the layout the
/// way the schema's action names already have.
pub fn action_discriminative_slots(rows: &[Vec<f64>]) -> Vec<usize> {
    let Some(first) = rows.first() else {
        return Vec::new();
    };
    (0..first.len())
        .filter(|&slot| rows.iter().skip(1).any(|row| row[slot] != first[slot]))
        .collect()
}

/// Union of [`action_discriminative_slots`] over several observations.
///
/// The identity one-hots are discriminative in every state; a state-x-action row becomes
/// discriminative once its resource is nonzero, which is why the union is taken over several
/// observations spanning the rounds a policy actually sees.
pub fn discriminative_slots<'a, I>(groups: I) -> Vec<usize>
where
    I: IntoIterator<Item = &'a [Vec<f64>]>,
{
    let mut union: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
    for rows in groups {
        union.extend(action_discriminative_slots(rows));
    }
    union.into_iter().collect()
}

/// Play one episode choosing the highest-scoring legal action at every step.
///
/// [`crate::reinforce::rollout`] *samples* from the softmax, which is what a policy-gradient
/// update needs because it differentiates the log-probability. CEM does not: its candidates are
/// scored as finished policies, and a policy's behaviour is its argmax. The two objectives differ,
/// and the difference is not cosmetic - a candidate whose weights are all tiny draws has logits
/// within a few percent of uniform, so whatever it *samples* is close to a random action at every
/// step while its argmax is a definite priority order. Scoring the sampled behaviour therefore
/// measures a near-random policy and reports every candidate as a loss, even when the candidate's
/// argmax order would have cleared the map.
///
/// Ties keep the first legal action, matching [`LinearSoftmaxPolicy::act_argmax`].
pub fn argmax_episode(
    sim: &mut dyn Sim,
    policy: &LinearSoftmaxPolicy,
    max_steps: usize,
) -> Result<bool, crate::LearnError> {
    let mut steps = 0usize;
    while steps < max_steps {
        let observation = sim.observe();
        let legal = sim.legal_actions();
        if legal.is_empty() {
            return Err(crate::LearnError::EmptyActions);
        }
        // One state block per step, then one stack row per legal action: this used to rebuild the
        // observation-only slots (army counts, upgrade sweep, damage sums) once per action.
        let state = compute_state_features(&observation);
        let phis = state.vectors(&observation, legal.iter());
        let index = policy.act_argmax(&phis)?;
        let result = sim.step(legal[index].clone());
        steps += 1;
        if result.done {
            return Ok(result.info.won);
        }
    }
    Ok(false)
}

pub fn refit(elite: &[Vec<f64>], width: usize, sigma_floor: f64) -> (Vec<f64>, f64) {
    refit_masked(elite, width, sigma_floor, None)
}

/// [`refit`] with the sigma normalised over the sampled slots only.
///
/// Dividing the variance by every slot in `width` while only a fraction of them were sampled
/// divides sigma by roughly `sqrt(sampled/width)`, which silently shrinks the step the search can
/// take. With `mask = None` the arithmetic is identical to the unmasked `refit` it replaces.
pub fn refit_masked(
    elite: &[Vec<f64>],
    width: usize,
    sigma_floor: f64,
    mask: Option<&[bool]>,
) -> (Vec<f64>, f64) {
    let count = elite.len() as f64;
    let mut mean = vec![0.0; width];
    for candidate in elite {
        for (slot, value) in mean.iter_mut().zip(candidate.iter()) {
            *slot += value;
        }
    }
    for slot in mean.iter_mut() {
        *slot /= count;
    }
    let in_scope = |index: usize| mask.is_none_or(|mask| mask.get(index).copied().unwrap_or(false));
    // Slots the draw could move. The variance is a per-sampled-slot quantity, so dividing it by
    // every slot in `width` would shrink sigma by sqrt(sampled/width) for no reason. `None` keeps
    // the whole width, which reproduces the unmasked arithmetic exactly.
    let sampled = (0..width).filter(|&index| in_scope(index)).count().max(1);
    let mut variance = 0.0;
    for candidate in elite {
        for (index, value) in candidate.iter().enumerate() {
            if !in_scope(index) {
                continue;
            }
            let delta = value - mean[index];
            variance += delta * delta;
        }
    }
    let divisor = count * sampled as f64;
    let sigma = (variance / divisor).sqrt().max(sigma_floor);
    (mean, sigma)
}

/// `score` returns a candidate's clear rate in `[0, 1]`; it is the only signal used.
pub fn run_cem<F>(
    width: usize,
    config: &CemConfig,
    seed: u64,
    generations: usize,
    initial_mean: &[f64],
    mut score: F,
) -> Result<(LinearSoftmaxPolicy, Vec<GenerationReport>), crate::LearnError>
where
    F: FnMut(&[f64]) -> Result<f64, crate::LearnError>,
{
    if config.population == 0 || config.episodes_per_candidate == 0 {
        return Err(crate::LearnError::BadEpisodeCount(0));
    }
    let elite_count = ((config.population as f64 * config.elite_frac).round() as usize).max(1);
    let mask = mask_for(width, config.search_slots.as_deref());
    // The refit mean is the search state, not the answer: a single candidate can clear the map and be
    // averaged away by the next generation. Keep the best vector seen so the returned policy is the
    // one that scored highest, which is what the report's `best_score` already claims.
    let mut best_seen: Option<(f64, Vec<f64>)> = None;
    let mut mean = if initial_mean.len() == width {
        initial_mean.to_vec()
    } else {
        vec![0.0; width]
    };
    if let Some(mask) = &mask {
        // An initial mean must respect the scope, otherwise a caller-supplied seed hands the policy
        // weights on inert slots that no sample could ever change.
        for (slot, keep) in mean.iter_mut().zip(mask.iter()) {
            if !keep {
                *slot = 0.0;
            }
        }
    }
    let mut sigma = config.sigma;
    let mut reports = Vec::with_capacity(generations);
    let sampled_dims = mask.as_ref().map_or(width, |mask| {
        mask.iter().filter(|in_scope| **in_scope).count()
    });

    for generation in 0..generations {
        let mut scored: Vec<(f64, Vec<f64>)> = Vec::with_capacity(config.population);
        for candidate in 0..config.population {
            let weights =
                sample_candidate_masked(&mean, sigma, seed, generation, candidate, mask.as_deref());
            let value = score(&weights)?;
            scored.push((value, weights));
        }
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        let best = scored[0].0;
        // "Tied" is the whole population sharing one score: the sort order then conveys nothing.
        // With a clear-rate score that is every all-zero generation, and refitting on an arbitrary
        // elite set is exactly what collapses sigma to the floor.
        let tied = scored.iter().all(|(value, _)| *value == best);
        // Keep the best candidate even on a tie: all candidates scored `best`, so returning any of
        // them still matches the reported `best_score`, and returning the drawn vector beats
        // returning a mean that a tied generation never moved off zero.
        if best_seen.as_ref().is_none_or(|(seen, _)| best > *seen) {
            best_seen = Some((best, scored[0].1.clone()));
        }
        let sum: f64 = scored.iter().map(|(value, _)| *value).sum();
        let elite_score = scored
            .iter()
            .take(elite_count)
            .map(|(value, _)| *value)
            .sum::<f64>()
            / elite_count as f64;
        reports.push(GenerationReport {
            generation,
            best_score: best,
            mean_score: sum / config.population as f64,
            elite_score,
            sigma,
            sampled_dims,
        });
        if tied {
            // No ranking signal: keep the mean, widen the search. Sigma must not obey the elite
            // variance here, because that variance is just the spread of unrelated random draws.
            sigma = (sigma * config.sigma_flare).min(config.sigma_ceiling);
        } else {
            let (next_mean, next_sigma) = refit_masked(
                &elite_weights(&scored, elite_count),
                width,
                config.sigma_floor,
                mask.as_deref(),
            );
            mean = next_mean;
            sigma = next_sigma;
        }
    }

    let weights = best_seen.map(|(_, weights)| weights).unwrap_or(mean);
    Ok((LinearSoftmaxPolicy::with_weights(weights)?, reports))
}

fn elite_weights(scored: &[(f64, Vec<f64>)], elite_count: usize) -> Vec<Vec<f64>> {
    scored
        .iter()
        .take(elite_count)
        .map(|(_, weights)| weights.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_are_reproducible_from_their_address() {
        let mean = vec![0.0; 8];
        let a = sample_candidate(&mean, 1.0, 7, 3, 2);
        let b = sample_candidate(&mean, 1.0, 7, 3, 2);
        assert_eq!(a, b);
        let c = sample_candidate(&mean, 1.0, 7, 3, 3);
        assert_ne!(a, c);
    }

    #[test]
    fn a_gaussian_sample_stays_near_its_mean() {
        let mean = vec![5.0; 64];
        let mut total = 0.0;
        let mut count = 0.0;
        for candidate in 0..40 {
            for value in sample_candidate(&mean, 1.0, 11, 0, candidate) {
                total += value;
                count += 1.0;
            }
        }
        let average = total / count;
        assert!((average - 5.0).abs() < 0.4, "average was {average}");
    }

    #[test]
    fn the_returned_policy_is_the_best_candidate_not_the_elite_mean() {
        // The saved vector has to score exactly what the report's `best_score` claims. A policy built
        // from the refit mean does not: the mean of an elite set is not the elite's best member.
        let width = crate::linear::FEATURE_WIDTH;
        let config = CemConfig {
            population: 8,
            elite_frac: 0.5,
            sigma: 2.0,
            sigma_floor: 0.02,
            episodes_per_candidate: 1,
            ..CemConfig::default()
        };
        let perfect = vec![1.0; width];
        let score = |weights: &[f64]| -> Result<f64, crate::LearnError> {
            let distance: f64 = weights
                .iter()
                .zip(perfect.iter())
                .map(|(a, b)| (a - b).abs())
                .sum();
            Ok(-distance)
        };
        let (policy, reports) = run_cem(width, &config, 3, 1, &[], score).expect("cem");

        assert_eq!(policy.weights.len(), width);
        let saved = score(&policy.weights).expect("score");
        assert_eq!(
            saved, reports[0].best_score,
            "the saved policy must score exactly the reported best"
        );
    }

    #[test]
    fn refit_tracks_the_elite_mean_and_floors_sigma() {
        let elite = vec![vec![1.0, 2.0], vec![3.0, 4.0]];
        let (mean, sigma) = refit(&elite, 2, 0.05);
        assert_eq!(mean, vec![2.0, 3.0]);
        assert!(sigma >= 0.05);
        let identical = vec![vec![2.0, 3.0], vec![2.0, 3.0]];
        let (_, floored) = refit(&identical, 2, 0.05);
        assert_eq!(floored, 0.05, "a collapsed elite must floor, not zero");
    }

    #[test]
    fn cem_walks_toward_the_scoring_direction() {
        let width = crate::linear::FEATURE_WIDTH;
        let config = CemConfig {
            population: 12,
            elite_frac: 0.25,
            sigma: 1.0,
            sigma_floor: 0.02,
            episodes_per_candidate: 1,
            ..CemConfig::default()
        };
        let target: Vec<f64> = (0..width)
            .map(|index| ((index % 5) as f64 - 2.0) * 0.5)
            .collect();
        let (policy, reports) = run_cem(width, &config, 5, 12, &[], |weights| {
            let distance: f64 = weights
                .iter()
                .zip(target.iter())
                .map(|(a, b)| (a - b).powi(2))
                .sum();
            Ok(-distance)
        })
        .expect("cem");
        assert_eq!(reports.len(), 12);
        let first = reports.first().expect("first").best_score;
        let last = reports.last().expect("last").best_score;
        assert!(last > first, "best score must improve: {first} -> {last}");
        let error: f64 = policy
            .weights
            .iter()
            .zip(target.iter())
            .map(|(a, b)| (a - b).abs())
            .sum::<f64>()
            / width as f64;
        assert!(error < 1.0, "per-weight error should shrink, got {error}");
    }

    #[test]
    fn a_masked_sample_keeps_out_of_scope_slots_exactly_zero() {
        // The mask is what makes the search tractable: an inert slot must never receive noise,
        // because noise on a slot that cancels in softmax cannot help and only dilutes the draw.
        let width = 16;
        let mean = vec![0.3; width];
        let mask: Vec<bool> = (0..width).map(|slot| slot % 4 == 1).collect();
        for candidate in 0..8 {
            let sample = sample_candidate_masked(&mean, 3.0, 21, 2, candidate, Some(&mask));
            assert_eq!(sample.len(), width);
            for (slot, value) in sample.iter().enumerate() {
                if mask[slot] {
                    assert!(value.is_finite(), "slot {slot} must be a finite draw");
                } else {
                    assert_eq!(
                        *value, 0.0,
                        "slot {slot} is inert and must stay exactly zero"
                    );
                }
            }
        }
    }

    #[test]
    fn a_masked_sample_is_byte_identical_to_the_unmasked_one_on_its_slots() {
        // Address reproducibility must survive masking: slot `index` is drawn from `index`, never
        // from its position among the sampled slots, so enabling the mask cannot renumber a draw.
        let mean = vec![0.5; 32];
        let mask: Vec<bool> = (0..32).map(|slot| slot % 3 != 0).collect();
        let unmasked = sample_candidate(&mean, 1.7, 9, 4, 3);
        let masked = sample_candidate_masked(&mean, 1.7, 9, 4, 3, Some(&mask));
        for slot in 0..32 {
            if mask[slot] {
                assert_eq!(
                    masked[slot], unmasked[slot],
                    "slot {slot} renumbered its draw"
                );
            } else {
                assert_eq!(masked[slot], 0.0, "slot {slot} must be frozen at zero");
            }
        }
    }

    #[test]
    fn an_all_tied_generation_does_not_shrink_sigma() {
        // Every candidate scores 0: the ranking is meaningless, so refitting on the "elite" set
        // would average unrelated random vectors and divide sigma by sqrt(population). The search
        // must keep its mean and flare instead, or it freezes at the floor and never moves again.
        // The returned policy is validated against `FEATURE_WIDTH`, so the search width is the
        // real schema width even when nothing is scored.
        let width = crate::linear::FEATURE_WIDTH;
        let config = CemConfig {
            population: 8,
            elite_frac: 0.25,
            sigma: 0.5,
            sigma_floor: 0.02,
            episodes_per_candidate: 1,
            search_slots: None,
            sigma_flare: 1.5,
            sigma_ceiling: 4.0,
        };
        let (_, reports) = run_cem(width, &config, 13, 5, &[], |_| Ok(0.0)).expect("cem");
        let sigmas: Vec<f64> = reports.iter().map(|report| report.sigma).collect();
        for pair in sigmas.windows(2) {
            assert!(
                pair[1] >= pair[0],
                "sigma must not shrink on a tied generation: {:?}",
                sigmas
            );
        }
        assert!(
            sigmas.last().copied().unwrap_or(0.0) > 0.5,
            "a hopeless search must keep widening, got {:?}",
            sigmas
        );
        assert_eq!(reports[0].sampled_dims, width);
    }

    #[test]
    fn a_generation_with_a_clearing_candidate_still_refits_and_shrinks() {
        // The tie guard must not block normal learning: once one candidate scores above zero the
        // generation carries signal and sigma follows the elite spread again.
        let width = crate::linear::FEATURE_WIDTH;
        let config = CemConfig {
            population: 8,
            elite_frac: 0.25,
            sigma: 2.0,
            sigma_floor: 0.02,
            episodes_per_candidate: 1,
            search_slots: Some(vec![1]),
            sigma_flare: 1.5,
            sigma_ceiling: 8.0,
        };
        let mut call = 0usize;
        let (policy, reports) = run_cem(width, &config, 3, 3, &[], |weights| {
            call += 1;
            // First generation: all zero (tied). Afterwards: reward the candidate whose slot 1 is
            // largest, which is a real ranking signal.
            if call <= config.population {
                return Ok(0.0);
            }
            Ok(if weights[1] > 0.0 { 1.0 } else { 0.0 })
        })
        .expect("cem");
        assert_eq!(policy.weights.len(), width);
        // Generation 0 is tied, so it flared 2.0 -> 3.0; generation 1 carries a ranking, so the
        // refit takes over and sigma follows the elite spread instead of widening again.
        let sigmas: Vec<f64> = reports.iter().map(|report| report.sigma).collect();
        assert!(
            sigmas[1] > sigmas[0],
            "a tied first generation must flare, got {sigmas:?}"
        );
        assert!(
            sigmas[2] < sigmas[1],
            "a scoring generation must refit, not flare: {sigmas:?}"
        );
        assert_eq!(reports[0].sampled_dims, 1);
        for slot in [0usize, 2, 3] {
            assert_eq!(policy.weights[slot], 0.0, "slot {slot} is out of scope");
        }
    }

    #[test]
    fn argmax_scoring_follows_a_single_action_weight_every_time() {
        // The one-hot for `advance` is value slot 50 (`crate::linear` writes the 18 action kinds
        // there). A policy carrying nothing but that weight must pick `advance` at every step, so
        // it wins the bandit deterministically.
        let mut weights = vec![0.0; crate::linear::FEATURE_WIDTH];
        weights[50] = 1.0;
        let policy = LinearSoftmaxPolicy::with_weights(weights).expect("width");
        for _ in 0..8 {
            let mut sim = crate::sim::BanditSim::new();
            sim.reset(1);
            assert!(
                argmax_episode(&mut sim, &policy, 8).expect("episode"),
                "argmax must take the weighted action"
            );
        }
    }

    #[test]
    fn sampled_and_argmax_scoring_are_allowed_to_differ() {
        // This is the defect the argmax path exists for: a policy whose weights are tiny draws has
        // near-uniform logits, so its sampled behaviour is close to random while its argmax is a
        // definite choice. Scoring the sample reports a loss for a policy whose argmax wins.
        let mut weights = vec![0.0; crate::linear::FEATURE_WIDTH];
        weights[50] = 1.0; // `advance`
        let policy = LinearSoftmaxPolicy::with_weights(weights).expect("width");
        let mut sampled_wins = 0usize;
        for seed in 0..64u64 {
            let mut sim = crate::sim::BanditSim::new();
            sim.reset(seed);
            let mut uniform = crate::reinforce::seed_stream(seed);
            let episode =
                crate::reinforce::rollout(&mut sim, &policy, &mut uniform, 8).expect("rollout");
            if episode.won {
                sampled_wins += 1;
            }
        }
        assert!(
            sampled_wins < 64,
            "a uniform sample over three actions must sometimes miss the weighted one; \
             got {sampled_wins}/64"
        );
        let mut sim = crate::sim::BanditSim::new();
        sim.reset(0);
        assert!(
            argmax_episode(&mut sim, &policy, 8).expect("episode"),
            "the argmax of the same policy always wins"
        );
    }

    #[test]
    fn the_scoped_config_confines_the_draw_to_the_action_slots() {
        // The default stays full-width: the contract pins `search_slots = None`.
        assert!(CemConfig::default().search_slots.is_none());
        let scoped = CemConfig::default().action_scoped();
        let slots = scoped.search_slots.expect("a scoped config names its slots");
        assert_eq!(slots, crate::linear::action_dependent_slots().to_vec());
        assert!(slots.iter().all(|slot| *slot < crate::linear::FEATURE_WIDTH));
        assert!(
            slots.len() < crate::linear::FEATURE_WIDTH,
            "the scope must be a real reduction, not the whole width"
        );
        // A masked draw keeps the out-of-scope slots at exactly zero, which is what makes the
        // reduction free: nothing the scope drops can change a relative logit.
        let mean = vec![0.0; crate::linear::FEATURE_WIDTH];
        let mask = mask_for(crate::linear::FEATURE_WIDTH, Some(slots.as_slice())).expect("mask");
        let sample = sample_candidate_masked(
            &mean,
            1.0,
            7,
            0,
            0,
            Some(mask.as_slice()),
        );
        for (slot, value) in sample.iter().enumerate() {
            if slots.contains(&slot) {
                assert!(value.is_finite(), "slot {slot}");
            } else {
                assert_eq!(*value, 0.0, "slot {slot} is out of scope");
            }
        }
    }

    #[test]
    fn discriminative_slots_ignore_a_slot_that_is_equal_for_every_action() {
        // The property the mask relies on, pinned as a property rather than a count: a slot all
        // legal actions agree on cannot change a relative logit, so it must never be sampled.
        // Slot 1 carries the same value in every row, so no weight on it can reorder the rows.
        let rows = vec![
            vec![0.2, 0.5, 1.0, 0.0],
            vec![0.9, 0.5, 0.0, 1.0],
            vec![0.4, 0.5, 1.0, 0.0],
        ];
        let slots = action_discriminative_slots(&rows);
        assert_eq!(slots, vec![0, 2, 3], "slot 1 is shared and must be inert");
        for slot in &slots {
            let first = rows[0][*slot];
            assert!(
                rows.iter().any(|row| row[*slot] != first),
                "slot {slot} was reported discriminative but every row agrees"
            );
        }
    }

    #[test]
    fn the_union_of_discriminative_slots_covers_every_observation() {
        let first = vec![vec![1.0, 0.0, 0.0], vec![0.0, 0.0, 0.0]];
        let second = vec![vec![0.0, 1.0, 0.0], vec![0.0, 0.0, 0.0]];
        let union = discriminative_slots([first.as_slice(), second.as_slice()]);
        assert_eq!(
            union,
            vec![0, 1],
            "each observation contributes its own slot"
        );
    }
}
