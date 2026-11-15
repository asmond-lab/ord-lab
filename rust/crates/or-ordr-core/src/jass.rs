//! JASS integer semantics.
//!
//! JASS integers are 32-bit signed two's-complement values and arithmetic wraps. This module
//! centralises those semantics so the port cannot accidentally inherit Rust's overflow panics or
//! Rust's `%` (which keeps the dividend's sign).
//!
//! The defect this module exists for: the Python simulator once used float division inside
//! `ModuloInteger`, so a negative dividend with `|dividend| < divisor` came back unchanged. That
//! made `Mto(1, 10000)` return a negative number and turned the map's 0.24% wisp-ship band into a
//! roughly 51% branch. See [`crate::rng`] for the stream that consumes this function.

/// JASS integer multiply, wrapping at 32 bits.
pub fn mul(a: i32, b: i32) -> i32 {
    a.wrapping_mul(b)
}

/// JASS integer add, wrapping at 32 bits.
pub fn add(a: i32, b: i32) -> i32 {
    a.wrapping_add(b)
}

/// JASS `ModuloInteger(dividend, divisor)`.
///
/// Blizzard.j is:
///
/// ```text
/// local integer modulus = dividend - (dividend / divisor) * divisor
/// if (modulus < 0) then
///     set modulus = modulus + divisor
/// endif
/// return modulus
/// ```
///
/// JASS `/` truncates toward zero, so for a negative dividend the first line yields a value in
/// `(-divisor..0)`; the guard shifts it into `[0, divisor)` for a positive divisor. Rust's `%`
/// already performs the truncating remainder but keeps the dividend's sign, so the body is written
/// out explicitly with wrapping arithmetic.
///
/// # Panics
///
/// Panics when `divisor == 0`; JASS has no defined result for that either.
pub fn modulo_integer(dividend: i32, divisor: i32) -> i32 {
    assert!(divisor != 0, "ModuloInteger: divisor must not be zero");
    // `i32::MIN / -1` overflows. The wrapped engine quotient is `i32::MIN`, and checked_div maps
    // exactly that case to `None`.
    let quotient = dividend.checked_div(divisor).unwrap_or(i32::MIN);
    let mut modulus = dividend.wrapping_sub(mul(quotient, divisor));
    if modulus < 0 {
        modulus = add(modulus, divisor);
    }
    modulus
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP_DIVISOR: i32 = 0x7fff_ffff;

    /// The measured case from the Python defect report: a real map LCG state is negative, and the
    /// old float-division body returned it unchanged.
    #[test]
    fn measured_negative_dividend_is_shifted_into_range() {
        assert_eq!(modulo_integer(-1_546_839_011, MAP_DIVISOR), 600_644_636);
    }

    /// Same shape, smallest negative dividend.
    #[test]
    fn small_negative_dividend_is_shifted_into_range() {
        assert_eq!(modulo_integer(-2_728, MAP_DIVISOR), 2_147_480_919);
    }

    /// A value already inside the modulus is its own remainder.
    #[test]
    fn non_negative_dividend_passes_through() {
        assert_eq!(modulo_integer(512_421_433, MAP_DIVISOR), 512_421_433);
    }

    /// Positive operands behave exactly like Rust's `%`.
    #[test]
    fn positive_operands_behave_like_remainder() {
        for (dividend, divisor) in [(7, 3), (100, 7), (0, 5), (2_147_483_646, 2_147_483_647)] {
            assert_eq!(modulo_integer(dividend, divisor), dividend % divisor);
        }
    }

    #[test]
    fn result_is_always_non_negative_for_positive_divisor() {
        let probes = [i32::MIN, i32::MIN + 1, -2_147_483_646, -1, 0, 1, i32::MAX];
        for probe in probes {
            let got = modulo_integer(probe, MAP_DIVISOR);
            assert!((0..MAP_DIVISOR).contains(&got), "{probe} -> {got}");
        }
    }

    #[test]
    #[should_panic(expected = "divisor must not be zero")]
    fn zero_divisor_panics() {
        let _ = modulo_integer(-1, 0);
    }

    #[test]
    fn wrapped_arithmetic_matches_jass() {
        assert_eq!(add(i32::MAX, 1), i32::MIN);
        assert_eq!(mul(0x10dcd, i32::MAX), 0x10dcdi32.wrapping_mul(i32::MAX));
    }
}
