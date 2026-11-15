"""Shared LCG arithmetic, cited from war3map-recovered.j :4111 and the engine's ModuloInteger.

:4111  function Mto(gto, Zto):
           if OI==0 then set OI=GetRandomInt(1,$f4240)
           set OI=ModuloInteger($10dcd*OI+1,$7fffffff)
           return R2I(I2R(OI)/I2R($7fffffff)*(ZeroBasedRange+1)) + min

ModuloInteger is an ENGINE function (blizzard.j), not in the map script, and its canonical source is:

    function ModuloInteger takes integer dividend, integer divisor returns integer
        local integer modulus = dividend - (dividend / divisor) * divisor
        // If the dividend was negative, the above modulus calculation will
        // be negative, but within (-divisor..0).  We can add (divisor) to
        // shift this result into the desired range of (0..divisor).
        if (modulus < 0) then
            set modulus = modulus + divisor
        endif
        return modulus
    endfunction

JASS integer division truncates toward zero, and that `if (modulus < 0)` guard shifts a negative
remainder into [0, divisor). With the map's positive divisor $7fffffff the result is therefore ALWAYS
non-negative, so :4117 can never leave OI negative and :4111 Mto always returns inside its band.

An earlier revision of this file asserted the opposite - that ModuloInteger truncates without the
guard, so OI could be negative and Mto(1,100) could be -46. That was a simulator defect in
combat.modulo_integer (it divided with `int(value / modulus)`, i.e. FLOAT division, which returns the
negative dividend unchanged whenever |value| < modulus), not engine behaviour. The old third step from
seed 1, -1017563188, is the wrapped product 69069*475628535+1 reduced by the guard: 1129920459.

R2I(OI/$7fffffff) is genuine real division and stays float; only the integer remainder must be integer.
"""
from __future__ import annotations

import random
import unittest

from ordr.combat import ROLL_MODULUS, RollState, modulo_integer, jass_int


class ModuloIntegerSemantics(unittest.TestCase):
    def test_negative_dividend_is_shifted_into_range_by_the_guard(self):
        # JASS: -5 - trunc(-5/3)*3 = -5 - (-1*3) = -2, then the guard adds 3 -> 1.
        self.assertEqual(modulo_integer(-5, 3), 1)
        self.assertEqual(modulo_integer(-6, 3), 0)
        self.assertEqual(modulo_integer(-1, 7), 6)
        self.assertEqual(modulo_integer(0, 7), 0)

    def test_the_briefs_three_cases(self):
        # |value| < modulus used to return the negative dividend UNCHANGED (float truncation to 0).
        self.assertEqual(modulo_integer(-1546839011, ROLL_MODULUS), 600644636)
        self.assertEqual(modulo_integer(-2728, ROLL_MODULUS), 2147480919)
        self.assertEqual(modulo_integer(512421433, ROLL_MODULUS), 512421433)

    def test_result_is_always_in_range_for_a_positive_modulus(self):
        rng = random.Random(0x4117)
        probes = [0, 1, -1, ROLL_MODULUS - 1, ROLL_MODULUS, -ROLL_MODULUS]
        probes += [rng.randint(-2 ** 31, 2 ** 31 - 1) for _ in range(20000)]
        probes += [rng.randint(-10 ** 18, 10 ** 18) for _ in range(2000)]
        for v in probes:
            q = modulo_integer(v, ROLL_MODULUS)
            self.assertTrue(0 <= q < ROLL_MODULUS, (v, q))
        for m in (2, 3, 7, 100, 10000, ROLL_MODULUS):
            for v in probes[:5000]:
                q = modulo_integer(v, m)
                self.assertTrue(0 <= q < m, (v, m, q))

    def test_zero_modulus_still_raises(self):
        with self.assertRaises(ZeroDivisionError):
            modulo_integer(5, 0)

    def test_multiplier_and_modulus_match_the_map(self):
        self.assertEqual((0x10DCD, 0x7FFFFFFF), (69069, ROLL_MODULUS))


class SharedLcgMatchesTheMap(unittest.TestCase):
    def test_first_three_steps_from_seed_one(self):
        st = RollState(1)
        self.assertEqual([st.step(), st.step(), st.step()], [69070, 475628535, 1129920459])

    def test_the_old_negative_third_step_was_the_float_defect(self):
        # 69069*475628535+1 wraps to a negative int32; the engine remainder of that value is positive.
        product = 0x10DCD * 475628535 + 1
        self.assertLess(jass_int(product), 0)
        self.assertEqual(modulo_integer(jass_int(product), ROLL_MODULUS), 1129920459)

    def test_int32_wrap_is_applied_before_the_modulo(self):
        self.assertTrue(jass_int(0x10DCD * 475628535 + 1) < 0)

    def test_never_negative_over_a_long_run(self):
        st = RollState(1)
        self.assertTrue(all(0 <= st.step() < ROLL_MODULUS for _ in range(200000)))


class MtoStaysInsideItsBand(unittest.TestCase):
    def test_map_lcg_draws_never_leave_the_band(self):
        from ordr.quest_source import mto

        st = RollState(1)
        for _ in range(20000):
            self.assertTrue(1 <= mto(st, 1, 100) <= 100)
            self.assertTrue(0 <= mto(st, 0, 8) <= 8)
            self.assertTrue(10 <= mto(st, 50, 10) <= 50)

    def test_guarded_state_runs_on_the_map_lcg_without_refusing(self):
        from ordr.quest_source import GuardedRollState

        st = GuardedRollState(1)
        self.assertEqual([st.step(), st.step(), st.step()], [69070, 475628535, 1129920459])
        self.assertTrue(all(0 <= st.step() < ROLL_MODULUS for _ in range(50000)))


if __name__ == '__main__':
    unittest.main()
