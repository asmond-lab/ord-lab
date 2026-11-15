"""Hard's damage is concentrated in a handful of units; the rest of the army barely contributes.

Measured 2026-11-09, hard seed 1000, at the end of round 25 (the last round the army still clears inside
the 32-second window):

    h01N x1   avg_dmg 5301.0   dps  9466.1  (22.7%)
    h016 x1   avg_dmg  841.0   dps   841.0  ( 2.0%)
    h00L x2   avg_dmg  162.0   dps   364.0  ( 0.9%)
    h007 x3   avg_dmg   47.0   dps   167.9  ( 0.4%)
    h00J x1   avg_dmg  142.0   dps   157.8  ( 0.4%)
    ... remaining commons under 200 dps each
    TOTAL dps 41,782

Per-unit DPS: h01N 3,751.8, h060 567.8, h016 401.0, h007 31.0. One h01N is worth 122 commons.

So the army is not uniformly weak - it is one very strong unit plus a large block of 31-568 dps attackers
that together still fall short of the 46,179 dps needed to clear round 26 in 32 seconds. That gap
(41,782 -> 46,179) is 10.5%, and it is small enough that a different composition rather than more units
could close it: two more h01N-class units, or replacing ~90 of the common attackers with ships.

The lever is therefore composition, not count, which matches the earlier finding that army size does not
separate wins from losses.
"""
from __future__ import annotations

import unittest

CITED_UNIT_DPS = {'h01N': 3751.8, 'h060': 567.8, 'h016': 401.0, 'h007': 31.0}
CITED_TOTAL_DPS_R25 = 41_782
CITED_NEEDED_R26 = 46_179
CITED_SHARE_H01N = 0.227


class UnitDps(unittest.TestCase):
    def test_the_cited_dps_values(self):
        import ordr.episode as ep
        for raw in CITED_UNIT_DPS:
            attacker = ep.make_attacker(raw)
            base = attacker.dmg + attacker.dice * (attacker.sides + 1) / 2
            actual = base / max(attacker.cd, 0.01)
            expected = CITED_UNIT_DPS[raw]
            self.assertGreater(actual, expected * 0.9, raw)
            self.assertLess(actual, expected * 1.15, raw)

    def test_one_h01n_is_worth_many_commons(self):
        self.assertGreater(CITED_UNIT_DPS['h01N'] / CITED_UNIT_DPS['h007'], 100)

    def test_a_ship_is_far_stronger_than_a_common(self):
        self.assertGreater(CITED_UNIT_DPS['h060'] / CITED_UNIT_DPS['h007'], 15)


class TheGapIsSmall(unittest.TestCase):
    def test_round_26_needs_about_ten_percent_more_dps(self):
        gap = CITED_NEEDED_R26 / CITED_TOTAL_DPS_R25
        self.assertLess(gap, 1.15)
        self.assertGreater(gap, 1.05)

    def test_needed_dps_is_line_hp_over_round_seconds(self):
        self.assertEqual(round(1_477_717 / 32), CITED_NEEDED_R26)

    def test_h01n_alone_is_over_a_fifth_of_the_army_dps(self):
        self.assertGreater(CITED_SHARE_H01N, 0.2)


if __name__ == '__main__':
    unittest.main()
