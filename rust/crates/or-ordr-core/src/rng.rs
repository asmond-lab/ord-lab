//! The map's shared-OI linear congruential stream (`war3map-recovered.j` :4111-:4119).
//!
//! The map never seeds the engine. `Mto` only calls `GetRandomInt(1, $f4240)` when `OI == 0`, and
//! every draw steps the same global `OI`:
//!
//! ```text
//! :4111 function Mto takes integer gto,integer Zto returns integer
//! :4112 local integer uto=ERo(gto,Zto)
//! :4113 local integer Yto=jRo(Zto-gto)
//! :4114 if OI==0 then
//! :4115 set OI=GetRandomInt(1,$f4240)
//! :4116 endif
//! :4117 set OI=ModuloInteger($10dcd*OI+1,$7fffffff)
//! :4118 return R2I(I2R(OI)/I2R($7fffffff)*(Yto+1))+uto
//! :4119 endfunction
//! ```
//!
//! This model starts from a caller-chosen seed (episode seeds) instead of calling
//! `GetRandomInt`, so a run is reproducible. The `$10dcd*OI+1` product is evaluated with 32-bit
//! wrapping arithmetic before the remainder, exactly as the engine does.
//!
//! Orbit shape: from seed 1 the state map reaches a 37,722-state cycle after a 25,134-step tail -
//! 62,856 distinct states in all. That short orbit is a property of the map's constants, not a
//! bug: the wrapped product makes the state map far from a permutation. Long runs converge on the
//! cycle's distribution instead of exactly `1 / (hi - lo + 1)`.

use crate::jass::{add, modulo_integer, mul};

/// `$10dcd`, the map's LCG multiplier.
pub const ROLL_MULTIPLIER: i32 = 0x10dcd;

/// `$7fffffff`, the map's LCG modulus.
pub const ROLL_MODULUS: i32 = 0x7fff_ffff;

/// `$f4240`, the upper bound of the engine's `GetRandomInt` seed fallback.
pub const ENGINE_SEED_MAX: i32 = 0xf4240;

/// The map's shared `OI` integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedOi {
    state: i32,
}

impl SharedOi {
    pub const fn new(state: i32) -> Self {
        Self { state }
    }

    /// Current raw `OI` value.
    pub const fn state(self) -> i32 {
        self.state
    }

    /// Advance the stream once and return the new `OI` (`:4117`).
    pub fn step(&mut self) -> i32 {
        self.state = modulo_integer(add(mul(ROLL_MULTIPLIER, self.state), 1), ROLL_MODULUS);
        self.state
    }

    /// `Mto(lo, hi)` (`:4111-:4119`): step the stream, then map the new `OI` into `[lo, hi]`.
    pub fn mto(&mut self, lo: i32, hi: i32) -> i32 {
        let oi = self.step();
        mto_from_oi(oi, lo, hi)
    }
}

/// `:4118 R2I(I2R(OI)/I2R($7fffffff)*(Yto+1))+uto` for an already-stepped `OI`.
///
/// `uto` is `ERo(gto, Zto)` (the smaller bound) and `Yto` is `jRo(Zto-gto)` (the absolute span), so
/// the bounds may be passed in either order.
///
/// Warcraft III reals are single precision. This port evaluates the quotient in `f64` to match the
/// Python oracle on the golden fixtures; mixing the two widths can move a draw by one exactly on a
/// rounding boundary. That width question is tracked as a fidelity item, not silently settled here.
pub fn mto_from_oi(oi: i32, lo: i32, hi: i32) -> i32 {
    let low = lo.min(hi);
    let span = (i64::from(hi) - i64::from(lo)).unsigned_abs() as f64;
    let offset = (f64::from(oi) / f64::from(ROLL_MODULUS)) * (span + 1.0);
    // `R2I` truncates toward zero; `as` does the same and saturates instead of wrapping.
    low.saturating_add(offset as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first states from seed 1. The third value is the one the Python probe records
    /// (`tests/test_modulo_integer_jass.py`), and `Mto(1, 100)` on it must be 53 - not the -46 the
    /// float-division defect produced.
    #[test]
    fn first_steps_are_stable() {
        let mut oi = SharedOi::new(1);
        assert_eq!(oi.step(), 69_070);
        assert_eq!(oi.step(), 475_628_535);
        assert_eq!(oi.step(), 1_129_920_459);
        assert_eq!(oi.step(), 772_930_703);
        assert_eq!(oi.step(), 1_254_719_875);
        assert_eq!(oi.step(), 544_431_335);
    }

    #[test]
    fn mto_consumes_one_step_and_stays_in_band() {
        let mut oi = SharedOi::new(1);
        assert_eq!(oi.mto(1, 100), 1);
        assert_eq!(oi.mto(1, 100), 23);
        assert_eq!(oi.mto(1, 100), 53);

        let mut wide = SharedOi::new(1);
        assert_eq!(wide.mto(1, 10_000), 1);
        assert_eq!(wide.mto(1, 10_000), 2_215);
        assert_eq!(wide.mto(1, 10_000), 5_262);
    }

    #[test]
    fn mto_never_leaves_the_requested_band() {
        let mut oi = SharedOi::new(7);
        for _ in 0..10_000 {
            let value = oi.mto(3, 9);
            assert!((3..=9).contains(&value), "{value}");
        }
    }

    #[test]
    fn reversed_bounds_are_normalised() {
        let mut forward = SharedOi::new(1);
        let mut reversed = SharedOi::new(1);
        assert_eq!(forward.mto(5, 1), reversed.mto(1, 5));
    }

    #[test]
    fn state_stays_inside_the_modulus() {
        let mut oi = SharedOi::new(1);
        for _ in 0..200_000 {
            let state = oi.step();
            assert!((0..ROLL_MODULUS).contains(&state), "{state}");
        }
    }

    #[test]
    fn seed_one_reaches_the_documented_cycle() {
        // 25,134 steps of tail, then 37,722 steps return to the cycle head.
        let mut oi = SharedOi::new(1);
        for _ in 0..(25_134 + 37_722) {
            oi.step();
        }
        assert_eq!(oi.state(), 1_785_253_840);
    }
}
