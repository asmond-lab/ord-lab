//! Self-imitation: the elite episode buffer the SIL steps replay.
//!
//! Part of [`super`] (docs/design/2026-11-23-honest-eval-pipeline.md 10).

use super::*;

/// One completed, non-truncated high-return episode retained for Self-Imitation Learning (SIL).
#[derive(Debug, Clone)]
pub(crate) struct EliteEpisode {
    pub seed: u64,
    pub clears_unit_zero: bool,
    pub won: bool,
    pub rounds: u32,
    pub terminal_reward: f64,
    pub insertion_seq: u64,
    pub samples: Vec<StepSample>,
}

impl EliteEpisode {
    pub(super) fn cmp_quality(&self, other: &Self) -> std::cmp::Ordering {
        (self.clears_unit_zero, self.won, self.rounds)
            .cmp(&(other.clears_unit_zero, other.won, other.rounds))
            .then_with(|| self.terminal_reward.total_cmp(&other.terminal_reward))
    }
}

/// Bounded elite replay buffer for Self-Imitation Learning (SIL).
///
/// Keeps up to `capacity` best completed non-truncated episodes seen so far, deduplicated by
/// `seed` (retaining the highest-ranked run per seed) and ranked by
/// `(clears_unit_zero, won, rounds, terminal_reward)` with recency tie-breaking so newly solved
/// seeds rotate into the buffer rather than locking on the lowest seed numbers.
#[derive(Debug, Clone)]
pub(crate) struct EliteBuffer {
    pub(super) capacity: usize,
    pub(super) next_seq: u64,
    pub(super) episodes: Vec<EliteEpisode>,
}

impl EliteBuffer {
    /// Minimum terminal return required for a non-winning episode to qualify (~round 41+ survival).
    pub(crate) const MIN_ELITE_RETURN: f64 = -0.5;

    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity,
            next_seq: 0,
            episodes: Vec::new(),
        }
    }

    pub(crate) fn has_win(&self) -> bool {
        self.episodes.iter().any(|ep| ep.won)
    }

    pub(crate) fn has_clear_zero(&self) -> bool {
        self.episodes.iter().any(|ep| ep.clears_unit_zero)
    }

    /// Consider admitting a completed non-truncated episode.
    ///
    /// Before the first winning trajectory (`!has_win()`), deep survivals with
    /// `terminal_reward > MIN_ELITE_RETURN` (~round 41+) are admitted as bootstrap SIL targets.
    /// As soon as at least one winning trajectory (`won == true`) enters the buffer, non-winning
    /// defeats are purged and rejected so SIL never dilutes true wins with Round-50 losses.
    pub(crate) fn consider(&mut self, seed: u64, run: &EpisodeRun) -> bool {
        if self.capacity == 0 || run.truncated {
            return false;
        }
        if !run.won && (self.has_win() || run.terminal_reward <= Self::MIN_ELITE_RETURN) {
            return false;
        }
        let samples: Vec<StepSample> = run
            .samples
            .iter()
            .filter(|sample| !sample.forced && sample.usable)
            .cloned()
            .collect();
        if samples.is_empty() {
            return false;
        }
        if run.won {
            self.episodes.retain(|ep| ep.won || ep.seed == seed);
        }
        self.next_seq += 1;
        let candidate = EliteEpisode {
            seed,
            clears_unit_zero: run.won && run.line_count == 0.0,
            won: run.won,
            rounds: run.rounds,
            terminal_reward: run.terminal_reward,
            insertion_seq: self.next_seq,
            samples,
        };
        if let Some(existing) = self.episodes.iter_mut().find(|ep| ep.seed == seed) {
            if !candidate.cmp_quality(existing).is_lt() {
                *existing = candidate;
                self.sort_and_truncate();
                return true;
            }
            return false;
        }
        self.episodes.push(candidate);
        self.sort_and_truncate();
        self.episodes.iter().any(|ep| ep.seed == seed)
    }

    pub(super) fn sort_and_truncate(&mut self) {
        self.episodes.sort_by(|a, b| {
            b.cmp_quality(a)
                .then_with(|| b.insertion_seq.cmp(&a.insertion_seq))
        });
        if self.episodes.len() > self.capacity {
            self.episodes.truncate(self.capacity);
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.episodes.len()
    }

    #[cfg(test)]
    pub(crate) fn episodes(&self) -> &[EliteEpisode] {
        &self.episodes
    }

    /// Elite episodes whose return is strictly better than `batch_mean_return` (restricted to
    /// winning trajectories once at least one win is present in the buffer).
    pub(crate) fn better_than(&self, batch_mean_return: f64) -> Vec<&EliteEpisode> {
        let only_wins = self.has_win();
        self.episodes
            .iter()
            .filter(|ep| (!only_wins || ep.won) && ep.terminal_reward > batch_mean_return + 1e-9)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ppo::advantage::{CLEAR_REWARD, LEAKY_WIN_REWARD, terminal_reward_of};
    use crate::ppo::rollout::EpisodeRun;
    use crate::ppo::tests::fixture;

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
}
