"""The hard break is line HP accumulating faster than army damage can remove it.

Traced 2026-11-09, hard seed 1000, autonomous + teacher with open_wisp/open_evolution. Per-round line
size, boss count and total line HP:

    r23  line  20  bosses 0   line_hp     160,756
    r24  line  42  bosses 0   line_hp     478,601
    r25  line  62  bosses 0   line_hp     928,192
    r26  line  78  bosses 0   line_hp   1,477,717
    r27  line  96  bosses 0   line_hp   2,251,399
    r28  line 118  bosses 0   line_hp   3,147,871
    r29  line 141  bosses 0   line_hp   4,435,586
    r30  line 142  bosses 1   line_hp   6,313,828
    r34  line 249  bosses 1   line_hp  37,917,723

The line starts accumulating at round 23, seven rounds before the first surviving boss appears, so bosses
are not the trigger - they only add on top. Line HP grows about 1.5x per round while army damage stays at
27,180 per second (36 x h060 at 510 plus the rest), which needs roughly 1,400 seconds to clear the final
line against a 32-second round. So the wave is never cleared and every round adds another 35 units.

That is the whole hard/nightmare story: not damage per unit (the ships are the strongest attackers in the
pool), but too few of the strongest units too late, so the line outruns the army from round 23 onward.
"""
from __future__ import annotations

import unittest

TRACE = {
    23: (20, 0, 160_756),
    24: (42, 0, 478_601),
    25: (62, 0, 928_192),
    26: (78, 0, 1_477_717),
    27: (96, 0, 2_251_399),
    28: (118, 0, 3_147_871),
    29: (141, 0, 4_435_586),
    30: (142, 1, 6_313_828),
    34: (249, 1, 37_917_723),
}
CITED_ARMY_DPS = 27_180
CITED_ROUND_SECONDS = 32


class LineGrowsBeforeBosses(unittest.TestCase):
    def test_no_boss_is_present_while_the_line_already_grows(self):
        growing = [r for r, (ln, bosses, _hp) in TRACE.items() if ln > 30]
        no_boss = [r for r in growing if TRACE[r][1] == 0]
        self.assertTrue(no_boss)
        self.assertLess(min(no_boss), min(r for r in TRACE if TRACE[r][1] > 0))

    def test_line_hp_grows_monotonically(self):
        hps = [TRACE[r][2] for r in sorted(TRACE)]
        self.assertEqual(hps, sorted(hps))

    def test_the_growth_is_superlinear(self):
        self.assertGreater(TRACE[34][2] / TRACE[23][2], 100)


class DamageCannotKeepUp(unittest.TestCase):
    def test_clearing_the_final_line_takes_far_longer_than_a_round(self):
        seconds_needed = TRACE[34][2] / CITED_ARMY_DPS
        self.assertGreater(seconds_needed, CITED_ROUND_SECONDS * 10)

    def test_the_army_dps_reference(self):
        self.assertGreater(CITED_ARMY_DPS, 20_000)

    def test_a_single_ship_carries_more_damage_than_a_common_unit(self):
        from ordr import episode as ep
        self.assertGreater(ep.make_attacker('h060').dmg, 10 * ep.make_attacker('h007').dmg)


if __name__ == '__main__':
    unittest.main()
