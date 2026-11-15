"""Normal's late-game requirement is orders of magnitude above what the army can supply.

Measured 2026-11-09, normal seed 1000, autonomous + teacher. Round-end state from r38:

    r38  deaths  9  line 341  army 63  dps  63,424  fusions 19  research 36
    r41  deaths  6  line 377  army 70  dps  67,003  fusions 19  research 36
    r43  deaths  4  line 411  army 63  dps  77,088  fusions 27  research 36
    r46  deaths  1  line 494  army 69  dps  81,516  fusions 27  research 36
    result: lost at round 47 with 0 deaths left

Spawn HP and the DPS needed to clear it inside the 18-second window:

    r44  28,875,000 hp   1,604,167 dps needed
    r45  36,575,000 hp   2,031,944
    r46  72,380,000 hp   4,021,111
    r47  87,972,500 hp   4,887,361

The army reaches 81,516 dps by r46 - about 2% of the 4,021,111 required. Damage does keep climbing
(63,424 -> 81,516 over nine rounds, helped by fusions jumping 19 -> 27 at r43), but the spawn HP curve
climbs far faster: 28.9M -> 88.0M over four rounds.

So normal is not a small gap that one more fusion would close. Late rounds spawn tens of millions of HP
against an army producing tens of thousands of damage per second. Whatever clears those rounds has to be a
different order of magnitude, not a marginally better version of this policy.
"""
from __future__ import annotations

import unittest

TRACE = {
    38: (9, 341, 63, 63_424, 19, 36),
    41: (6, 377, 70, 67_003, 19, 36),
    43: (4, 411, 63, 77_088, 27, 36),
    46: (1, 494, 69, 81_516, 27, 36),
}
SPAWN = {44: 28_875_000, 45: 36_575_000, 46: 72_380_000, 47: 87_972_500}
WINDOW_SECONDS = 18.5


class TheLateWall(unittest.TestCase):
    def test_spawn_hp_grows_fast(self):
        values = [SPAWN[r] for r in sorted(SPAWN)]
        self.assertEqual(values, sorted(values))
        self.assertGreater(SPAWN[47] / SPAWN[44], 3)

    def test_army_dps_is_orders_below_the_requirement(self):
        required = SPAWN[46] / WINDOW_SECONDS
        self.assertGreater(required / 81_516, 40)

    def test_dps_does_climb_but_not_enough(self):
        dps = [TRACE[r][3] for r in sorted(TRACE)]
        self.assertEqual(dps, sorted(dps))
        self.assertLess(TRACE[46][3], SPAWN[46] / WINDOW_SECONDS / 10)

    def test_deaths_drain_to_zero_exactly_at_the_loss(self):
        deaths = [TRACE[r][0] for r in sorted(TRACE)]
        self.assertEqual(deaths, sorted(deaths, reverse=True))
        self.assertEqual(deaths[-1], 1)


class TheLateSpawnsAreCited(unittest.TestCase):
    def test_round_units_match_the_recorded_hp(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty
        for r, expected in SPAWN.items():
            self.assertEqual(round(sum(u[0] for u in round_units(r, Difficulty.NORMAL))), expected, r)

    def test_the_window_is_the_same_as_elsewhere(self):
        from ordr.episode import CHECK_DELAY, SPAWN_TICK
        self.assertEqual(SPAWN_TICK * 36 + CHECK_DELAY, WINDOW_SECONDS)


if __name__ == '__main__':
    unittest.main()
