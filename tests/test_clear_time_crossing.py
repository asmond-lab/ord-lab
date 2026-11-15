"""The round the line starts growing for good: when clearing it needs more than the round lasts.

Traced 2026-11-09, hard seed 1000, autonomous + teacher with open_wisp/open_evolution. At each round end:
army size, army DPS (sum of average damage over cooldown), line size, total line HP, and the seconds the
army would need to clear that line:

    r20  army 35  dps 34,573  line   0  line_hp         0  needs   0.0s
    r22  army 39  dps 37,195  line   6  line_hp    27,891  needs   0.7s
    r24  army 44  dps 40,652  line  42  line_hp   478,601  needs  11.8s
    r25  army 46  dps 41,782  line  62  line_hp   928,192  needs  22.2s
    r26  army 48  dps 42,918  line  78  line_hp 1,477,717  needs  34.4s
    r27  army 51  dps 44,099  line  96  line_hp 2,251,399  needs  51.1s
    r30  army 57  dps 46,478  line 142  line_hp 6,313,828  needs 135.8s
    r34  army 54  dps 59,068  line 249  line_hp 37,917,723 needs 641.9s

A normal round lasts 32s and a boss round 60s. The requirement crosses 32s between round 25 and 26, which
is exactly where the line stops shrinking back: from then on each round adds 35 fresh units that the army
cannot clear inside the round, so the queue grows monotonically and the death budget drains to zero.

DPS does keep rising (34,573 at r20 to 59,068 at r34) - the army is not standing still - but line HP grows
much faster, roughly doubling every round in the late game. That is the quantitative form of "the army is
too weak for this cap", and it says the fix is a step change in damage before round 25, not a slower
schedule of the same units.
"""
from __future__ import annotations

import unittest

TRACE = {
    20: (35, 34_573, 0, 0, 0.0),
    22: (39, 37_195, 6, 27_891, 0.7),
    24: (44, 40_652, 42, 478_601, 11.8),
    25: (46, 41_782, 62, 928_192, 22.2),
    26: (48, 42_918, 78, 1_477_717, 34.4),
    27: (51, 44_099, 96, 2_251_399, 51.1),
    30: (57, 46_478, 142, 6_313_828, 135.8),
    34: (54, 59_068, 249, 37_917_723, 641.9),
}
NORMAL_ROUND_SECONDS = 32


class ClearingTimeCrossesTheRoundLength(unittest.TestCase):
    def test_round_25_fits_inside_a_normal_round(self):
        self.assertLess(TRACE[25][4], NORMAL_ROUND_SECONDS)

    def test_round_26_no_longer_fits(self):
        self.assertGreater(TRACE[26][4], NORMAL_ROUND_SECONDS)

    def test_the_crossing_is_the_first_one(self):
        before = [r for r in TRACE if TRACE[r][4] < NORMAL_ROUND_SECONDS]
        after = [r for r in TRACE if TRACE[r][4] > NORMAL_ROUND_SECONDS]
        self.assertLess(max(before), min(after))

    def test_by_round_34_it_needs_more_than_ten_rounds_of_damage(self):
        self.assertGreater(TRACE[34][4], NORMAL_ROUND_SECONDS * 10)


class DamageGrowsButNotEnough(unittest.TestCase):
    def test_dps_rises_across_the_trace(self):
        dps = [TRACE[r][1] for r in sorted(TRACE)]
        self.assertEqual(dps, sorted(dps))

    def test_line_hp_outgrows_dps(self):
        dps_growth = TRACE[34][1] / TRACE[20][1]
        hp_growth = TRACE[34][3] / TRACE[24][3]
        self.assertGreater(hp_growth, dps_growth * 10)

    def test_round_seconds_match_the_map(self):
        from ordr.rules import round_seconds
        self.assertEqual(round_seconds(25), NORMAL_ROUND_SECONDS)
        self.assertEqual(round_seconds(30), 60)


if __name__ == '__main__':
    unittest.main()
