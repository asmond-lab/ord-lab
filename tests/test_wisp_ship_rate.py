"""Why the wisp-open special branch is 0.24%, and what it used to look like.

Zyt :34976 starts with `if Mto(1,$2710)<=24 then ... $68303630 (h060 ship)`. Mto is

    R2I(I2R(OI)/I2R($7fffffff)*(ZeroBasedRange+1)) + min

with R2I truncating, and the LCG step is `set OI=ModuloInteger($10dcd*OI+1,$7fffffff)` (:4117).

ModuloInteger is the ENGINE function, and the canonical blizzard.j body is

    local integer modulus = dividend - (dividend / divisor) * divisor
    if (modulus < 0) then
        set modulus = modulus + divisor
    endif
    return modulus

JASS integer division truncates toward zero, so a negative dividend first yields a remainder in
(-divisor..0) and that final `+ divisor` shifts it into [0, divisor). With the map's positive divisor
$7fffffff the remainder is ALWAYS non-negative, so Mto(1,10000) is always in [1,10000] and the special
branch fires on exactly the 0.24% band.

An earlier revision of this file argued the opposite - that about 43% of steps leave OI negative, that
`int(negative/2^31 * 10000) + 1` is therefore negative, that every negative satisfies `<= 24`, and that
the resulting ~48-51% ship rate was "source behaviour". That was the simulator's own defect:
`combat.modulo_integer` divided with FLOAT (`int(value / modulus)`), which returns a negative dividend
unchanged whenever |value| < modulus. The map never did that.

Measured after the fix: 2000 `_wisp_pick()` draws on seed 1 gave h060 once (0.05%). The map's LCG does
NOT sample [0, 2^31-1) uniformly - the int32 wrap of `$10dcd*OI+1` collapses every seed onto one cycle
of 37722 states (see tests/test_modulo_integer_jass.py), and that cycle holds 81 band draws = 0.2147%.
So a very long run converges to 0.2147%, not 0.2400%; the difference is the map's own RNG orbit, not
the modulo and not the comparison. On a uniform OI the comparison measures 0.240%.
"""
from __future__ import annotations

import unittest

CITED_M = 0x7FFFFFFF
CITED_A = 0x10DCD
# The value the old float-defect body returned for the 3rd step from seed 1. It is NOT an OI the map can
# produce; it is kept only to pin what the shipped defect did and to prove the fix removes it.
DEFECT_VALUE = -1017563188


def _i32(v):
    v &= 0xFFFFFFFF
    return v - 0x100000000 if v >= 0x80000000 else v


def _engine_mod(v, m):
    """blizzard.j ModuloInteger: truncate toward zero, then shift a negative remainder up."""
    q = abs(v) // m
    if v < 0:
        q = -q
    r = v - m * q
    return r + m if r < 0 else r


def _mto(oi, lo, hi):
    span = abs(hi - lo) + 1
    return int(oi / CITED_M * span) + lo


class ModuloIntegerIsTheEngineFunction(unittest.TestCase):
    def test_a_negative_dividend_is_shifted_into_range(self):
        v = _i32(CITED_A * 475628535 + 1)
        self.assertLess(v, 0)
        self.assertGreaterEqual(_engine_mod(v, CITED_M), 0)
        self.assertEqual(_engine_mod(v, CITED_M), 1129920459)

    def test_no_step_of_the_map_lcg_is_negative(self):
        from ordr.combat import RollState

        state = RollState(1)
        for _ in range(50000):
            self.assertGreaterEqual(state.step(), 0)


class TheSpecialBranchIsExactlyTheTwentyFourBand(unittest.TestCase):
    def test_a_negative_oi_is_no_longer_reachable(self):
        from ordr.combat import RollState

        state = RollState(1)
        state.step()
        state.step()
        self.assertEqual(state.step(), 1129920459)

    def test_the_band_edge_is_24_in_10000(self):
        limit = 24 * CITED_M // 10000
        self.assertEqual(_mto(limit, 1, 10000), 24)
        self.assertEqual(_mto(limit + 1, 1, 10000), 25)

    def test_stratified_uniform_oi_hits_at_0_24_percent(self):
        draws = 100000
        hits = sum(1 for k in range(draws) if _mto(k * CITED_M // draws, 1, 10000) <= 24)
        self.assertAlmostEqual(hits / draws, 0.0024, delta=0.0002)


class TheSimulatorStillPassesInjectedRollsThrough(unittest.TestCase):
    """Contract only: a test fixture may hand `wisp_pick_mto` any raw integer, including one the map
    cannot produce. The branch must then behave as the cited expression says, not clamp it."""

    def test_an_injected_negative_roll_satisfies_the_ship_guard(self):
        from ordr import episode as ep

        class Fixed:
            def step(self):
                return DEFECT_VALUE

        self.assertEqual(ep.wisp_pick_mto(Fixed(), {}, [0], special=ep.SHIP), ep.SHIP)

    def test_a_high_oi_stays_in_the_pool(self):
        from ordr import episode as ep

        class Fixed:
            def step(self):
                return CITED_M - 1

        self.assertIn(ep.wisp_pick_mto(Fixed(), {}, [0], special=ep.SHIP), ep.PO)

    def test_the_clamp_is_gone_so_the_injected_value_is_not_folded_to_lo(self):
        import inspect

        from ordr import episode
        source = inspect.getsource(episode.wisp_pick_mto)
        self.assertNotIn('return v if lo <= v <= hi else lo', source)


if __name__ == '__main__':
    unittest.main()
