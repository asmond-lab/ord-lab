"""ModuloInteger must be the ENGINE's function, cited from war3map-recovered.j :4111-4119.

    :4111  function Mto takes integer gto,integer Zto returns integer
    :4112  local integer uto=ERo(gto,Zto)
    :4113  local integer Yto=jRo(Zto-gto)
    :4114  if OI==0 then
    :4115  set OI=GetRandomInt(1,$f4240)
    :4116  endif
    :4117  set OI=ModuloInteger($10dcd*OI+1,$7fffffff)
    :4118  return R2I(I2R(OI)/I2R($7fffffff)*(Yto+1))+uto
    :4119  endfunction

The engine function (blizzard.j, not in the map) is:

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

THE GUARD THE SIMULATOR WAS OMITTING: `if (modulus < 0) then set modulus = modulus + divisor`.
JASS integer division truncates toward zero, so a negative dividend first yields a remainder in
(-divisor..0); that final `+ divisor` is what moves it into [0, divisor). With the map's POSITIVE
divisor $7fffffff the result is therefore always in [0, 2147483646], so :4117 can never leave OI
negative and :4118 can never return a value below its requested range.

The defect this file pins: the old body was `value - modulus * int(value / modulus)`, which divides
in FLOAT. For a negative value with |value| < modulus the float quotient truncates to 0 and the
negative dividend came back UNCHANGED - not a remainder at all, and far outside [0, modulus).
`Mto(1,10000)` then returned a negative number, every `<= 24` comparison fired, and the wisp open
produced the ship on ~51% of draws instead of 0.24%.
"""
from __future__ import annotations

import collections
import random
import unittest

from ordr import quest_source as QS
from ordr.combat import ROLL_MODULUS, RollState, jass_int, modulo_integer

A = 0x10DCD


class TheThreeCasesFromTheDefectReport(unittest.TestCase):
    def test_negative_dividends_inside_the_modulus_are_shifted_up(self):
        # Both of these used to be returned unchanged (|value| < modulus -> float quotient 0).
        self.assertEqual(modulo_integer(-1546839011, ROLL_MODULUS), 600644636)
        self.assertEqual(modulo_integer(-2728, ROLL_MODULUS), 2147480919)

    def test_a_non_negative_dividend_is_already_a_remainder(self):
        self.assertEqual(modulo_integer(512421433, ROLL_MODULUS), 512421433)

    def test_zero_modulus_raises(self):
        with self.assertRaises(ZeroDivisionError):
            modulo_integer(-1, 0)


class ResultIsAlwaysInRange(unittest.TestCase):
    def test_random_and_negative_dividends_stay_inside_the_positive_modulus(self):
        rng = random.Random(0x7FFFFFFF)
        probes = [0, 1, 2, -1, -2, ROLL_MODULUS - 1, ROLL_MODULUS, -ROLL_MODULUS, -ROLL_MODULUS - 1]
        probes += [rng.randint(-2 ** 31, 2 ** 31 - 1) for _ in range(20000)]
        probes += [rng.randint(-2 ** 62, 2 ** 62) for _ in range(2000)]
        for value in probes:
            got = modulo_integer(value, ROLL_MODULUS)
            self.assertTrue(0 <= got < ROLL_MODULUS, (value, got))

    def test_every_positive_modulus_gives_a_non_negative_remainder(self):
        rng = random.Random(4111)
        for modulus in (2, 3, 5, 7, 100, 10000, 0x7FFFFFFF):
            for _ in range(2000):
                value = rng.randint(-2 ** 31, 2 ** 31 - 1)
                got = modulo_integer(value, modulus)
                self.assertTrue(0 <= got < modulus, (value, modulus, got))

    def test_remainder_is_congruent_to_the_dividend(self):
        rng = random.Random(4113)
        for _ in range(5000):
            value = rng.randint(-2 ** 31, 2 ** 31 - 1)
            modulus = rng.choice((3, 7, 100, 10000, ROLL_MODULUS))
            self.assertEqual((modulo_integer(value, modulus) - value) % modulus, 0)

    def test_full_map_lcg_run_never_leaves_the_range(self):
        state = RollState(1)
        for _ in range(200000):
            self.assertTrue(0 <= state.step() < ROLL_MODULUS)


class TheSpecialBranchHasTheMapsProbability(unittest.TestCase):
    """`if Mto(1,$2710)<=24 then` is 24/10000 = 0.24% (:34976), not 51%."""

    def test_the_comparison_is_exactly_a_0_24_percent_band(self):
        # Mto(1,10000) <= 24  <=>  R2I(oi/M*10000)+1 <= 24  <=>  oi < 24*M/10000
        limit = 24 * ROLL_MODULUS // 10000
        rng = random.Random(27010)
        for _ in range(20000):
            oi = rng.randrange(ROLL_MODULUS)
            self.assertEqual(QS.mto_value(oi, 1, 10000) <= 24, oi <= limit)

    def test_a_uniform_oi_hits_at_about_0_24_percent(self):
        # Control for the modulo itself: the OI is uniform, so the only thing under test is mto_value.
        rng = random.Random(4111)
        draws = 200000
        hits = sum(1 for _ in range(draws) if QS.mto_value(rng.randrange(ROLL_MODULUS), 1, 10000) <= 24)
        self.assertAlmostEqual(hits / draws, 0.0024, delta=0.0004)

    def test_a_stratified_sweep_hits_at_about_0_24_percent(self):
        draws = 100000
        hits = sum(1 for k in range(draws) if QS.mto_value(k * ROLL_MODULUS // draws, 1, 10000) <= 24)
        self.assertAlmostEqual(hits / draws, 0.0024, delta=0.0002)

    def test_no_draw_is_ever_below_the_band(self):
        # The old defect made Mto(1,N) negative and every `<= 24` fired.
        state = RollState(1)
        values = [QS.mto_value(state.step(), 1, 10000) for _ in range(50000)]
        self.assertGreaterEqual(min(values), 1)
        self.assertLessEqual(max(values), 10000)

    def test_map_brief_example_is_gone(self):
        # The brief's recorded "-1017563188 -> Mto(1,100) = -46" was the float defect, not the engine.
        state = RollState(1)
        state.step()
        state.step()
        oi = state.step()
        self.assertEqual(oi, 1129920459)
        self.assertEqual(QS.mto_value(oi, 1, 100), 53)


class WispOpenShareIsNoLongerTheShipFlood(unittest.TestCase):
    """End-to-end: the reported 51% h060 share over 2000 draws on EpisodeEnv._wisp_pick()."""

    def test_h060_share_over_2000_draws_is_near_the_maps_rate(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty

        env = EpisodeEnv()
        env.reset(1, Difficulty.NORMAL, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        counts = collections.Counter(env._wisp_pick() for _ in range(2000))
        ship = counts.get('h060', 0)
        self.assertGreaterEqual(ship, 0)
        self.assertLessEqual(ship, 8, counts)            # expected ~4.8 on a uniform OI; 1024 before the fix
        self.assertLess(ship / 2000, 0.01, counts)       # was 0.512
        self.assertEqual(sum(counts.values()), 2000)
        self.assertGreaterEqual(len(counts), 9)          # the 9 PO commons still carry the mass


class MapLcgOrbitIsShortAndPeriodic(unittest.TestCase):
    """Not a target - a finding. The map's LCG step wraps its product to int32 BEFORE the remainder
    (:4117 evaluates `$10dcd*OI+1` as a 32-bit integer), and the resulting state map is far from a
    permutation of [0, 2^31-1): every seed joins one cycle of only 37722 states. That cycle contains
    81 draws below the 0.24% band, i.e. 0.2147% - which is why a long run converges to ~0.215% rather
    than exactly 0.24%, and why a 2000-draw sample cannot be expected to show exactly 0.24%.
    """

    TAIL_FROM_SEED_ONE = 25134
    CYCLE = 37722

    def test_seed_one_returns_to_itself_after_the_tail_and_one_cycle(self):
        state = RollState(1)
        for _ in range(self.TAIL_FROM_SEED_ONE + self.CYCLE):
            state.step()
        self.assertEqual(state.seed, 1785253840)
        state.step()
        probe = RollState(1)
        for _ in range(self.TAIL_FROM_SEED_ONE + 1):
            probe.step()
        self.assertEqual(state.seed, probe.seed)

    def test_the_cycle_holds_81_band_draws(self):
        state = RollState(1)
        for _ in range(self.TAIL_FROM_SEED_ONE):
            state.step()
        hits = sum(1 for _ in range(self.CYCLE) if state.step() < 24 * ROLL_MODULUS // 10000)
        self.assertEqual(hits, 81)


if __name__ == '__main__':
    unittest.main()
