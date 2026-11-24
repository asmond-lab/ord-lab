//! Small, dependency-free statistics for reading a band of episodes honestly
//! (`docs/design/2026-11-23-honest-eval-pipeline.md`, sections 1-3 and 1-4 and 5).
//!
//! One game of this map is close to a lottery: the map's RNG stream follows the order of the
//! player's actions, so one flipped choice reshuffles every later draw. A clear count is therefore
//! a binomial draw, and a number without its interval invites choosing luck. Everything here is a
//! measurement aid; none of it enters a loss, a reward or a choice between actions.

/// The normal quantile for a two-sided 95% interval.
pub const Z95: f64 = 1.959_963_984_540_054;

/// 95% Wilson score interval for `successes` out of `trials`, as fractions in `[0, 1]`.
/// `(0.0, 1.0)` when there are no trials: nothing was measured, so nothing is excluded.
pub fn wilson_interval(successes: usize, trials: usize) -> (f64, f64) {
    if trials == 0 {
        return (0.0, 1.0);
    }
    let n = trials as f64;
    let p = successes.min(trials) as f64 / n;
    let z2 = Z95 * Z95;
    let denom = 1.0 + z2 / n;
    let centre = (p + z2 / (2.0 * n)) / denom;
    let half = Z95 * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / denom;
    ((centre - half).max(0.0), (centre + half).min(1.0))
}

/// Two-proportion test of a drop: true when `incumbent` (`c1/n1`) is at least three pooled
/// standard errors above `candidate` (`c2/n2`). Section 1-4 of the design doc, verbatim.
pub fn drop_exceeds_three_se(c1: usize, n1: usize, c2: usize, n2: usize) -> bool {
    if n1 == 0 || n2 == 0 {
        return false;
    }
    let p1 = c1 as f64 / n1 as f64;
    let p2 = c2 as f64 / n2 as f64;
    let pooled = (c1 + c2) as f64 / (n1 + n2) as f64;
    let se = (pooled * (1.0 - pooled) * (1.0 / n1 as f64 + 1.0 / n2 as f64)).sqrt();
    se > 0.0 && (p1 - p2) >= 3.0 * se
}

/// A paired comparison of two evaluations of the same seeds (section 5).
#[derive(Debug, Clone, PartialEq)]
pub struct PairedComparison {
    /// Seeds present in both evaluations.
    pub pairs: usize,
    pub a_successes: usize,
    pub b_successes: usize,
    /// Seeds only `a` succeeded on.
    pub only_a: usize,
    /// Seeds only `b` succeeded on.
    pub only_b: usize,
    /// `(b - a)` success rate over the paired seeds.
    pub diff: f64,
    /// 95% interval of `diff` (paired Wald interval).
    pub diff_ci: (f64, f64),
    /// Exact two-sided McNemar p-value (binomial on the discordant pairs).
    pub mcnemar_p: f64,
}

/// Compare paired outcomes `(a_success, b_success)`, one per seed both evaluations played.
pub fn paired_comparison(pairs: &[(bool, bool)]) -> PairedComparison {
    let n = pairs.len();
    let a_successes = pairs.iter().filter(|(a, _)| *a).count();
    let b_successes = pairs.iter().filter(|(_, b)| *b).count();
    let only_a = pairs.iter().filter(|(a, b)| *a && !*b).count();
    let only_b = pairs.iter().filter(|(a, b)| !*a && *b).count();
    let (diff, diff_ci) = if n == 0 {
        (0.0, (0.0, 0.0))
    } else {
        let nf = n as f64;
        let d = (only_b as f64 - only_a as f64) / nf;
        let var = (((only_a + only_b) as f64 / nf) - d * d).max(0.0) / nf;
        let half = Z95 * var.sqrt();
        (d, (d - half, d + half))
    };
    PairedComparison {
        pairs: n,
        a_successes,
        b_successes,
        only_a,
        only_b,
        diff,
        diff_ci,
        mcnemar_p: mcnemar_exact_p(only_a, only_b),
    }
}

/// Exact two-sided McNemar p-value: `min(1, 2·P(X <= min(b, c)))` with `X ~ Binomial(b + c, 1/2)`.
pub fn mcnemar_exact_p(b: usize, c: usize) -> f64 {
    let n = b + c;
    if n == 0 {
        return 1.0;
    }
    let k_max = b.min(c);
    let ln_half_n = n as f64 * 0.5f64.ln();
    let mut ln_choose = 0.0f64; // ln C(n, 0)
    let mut tail = 0.0f64;
    for k in 0..=k_max {
        if k > 0 {
            ln_choose += ((n - k + 1) as f64).ln() - (k as f64).ln();
        }
        tail += (ln_choose + ln_half_n).exp();
    }
    (2.0 * tail).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wilson_matches_the_design_doc_example() {
        let (lo, hi) = wilson_interval(72, 200);
        assert!((lo - 0.2967).abs() < 1e-3, "{lo}");
        assert!((hi - 0.4286).abs() < 1e-3, "{hi}");
        assert_eq!(wilson_interval(0, 0), (0.0, 1.0));
        let (lo, hi) = wilson_interval(0, 20);
        assert_eq!(lo, 0.0);
        assert!(hi > 0.15 && hi < 0.18, "{hi}");
    }

    #[test]
    fn mcnemar_and_paired_interval_are_sane() {
        assert_eq!(mcnemar_exact_p(0, 0), 1.0);
        // 0 vs 6 discordant: 2 / 64.
        assert!((mcnemar_exact_p(0, 6) - 2.0 / 64.0).abs() < 1e-12);
        assert!((mcnemar_exact_p(5, 5) - 1.0).abs() < 1e-12);
        let mut pairs = vec![(true, true); 50];
        pairs.extend(vec![(false, true); 30]);
        pairs.extend(vec![(true, false); 10]);
        pairs.extend(vec![(false, false); 110]);
        let cmp = paired_comparison(&pairs);
        assert_eq!(cmp.pairs, 200);
        assert_eq!((cmp.only_a, cmp.only_b), (10, 30));
        assert!((cmp.diff - 0.1).abs() < 1e-12);
        assert!(cmp.diff_ci.0 > 0.0 && cmp.diff_ci.1 < 0.2);
        assert!(cmp.mcnemar_p < 0.01);
    }
}