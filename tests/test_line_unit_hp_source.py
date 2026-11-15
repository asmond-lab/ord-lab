"""The 2.07M per-unit HP at round 46 is the unit's own w3u value, not an inflated multiplier.

war3map.w3u for the round-46 line unit o01H: uhpm = 1,880,000.
war3map.wts 10131/10132/10133 name the upgrades that touch it:
    R00O 익스1 = rarm   (보스 방어력 증가)   - armour, not HP
    R00N 익스1 = rhpo                       - the HP one
LINE_TECHS[NORMAL] = {R00O:3, R00N:1, R00A:1}, and _tech_mods applies only entries whose gef is rhpo,
so the HP multiplier at round 46 works out to 1.1:

    1,880,000 x 1.1 = 2,068,000  == the value round_units(46) reports

So the late-game wall is genuine: the map ships units with ~1.9M base HP by round 46 and 35 of them per
round. The earlier doubt ("2M HP must be a bug") was wrong - it is the unit's data.

That also fixes the scale of the problem: the required DPS (72.38M / 18.5s = 3.91M) is not a modelling
error to be corrected away but the actual bar the army has to clear.
"""
from __future__ import annotations

import unittest

CITED_BASE_HP = 1_880_000
CITED_MULT = 1.1
CITED_ROUND_46_HP = 2_068_000
CITED_ROUND_46_TOTAL = 72_380_000


class TheUnitHPIsSourceData(unittest.TestCase):
    def test_base_hp_comes_from_the_unit_table(self):
        from ordr.objects import UNPACK, read_round_unit_ids, read_unit_fields
        script = (UNPACK / 'war3map-recovered.j').read_bytes()
        units = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())
        raw = read_round_unit_ids(script)[46]
        self.assertEqual(units[raw].get('uhpm'), CITED_BASE_HP)

    def test_the_hp_multiplier_is_only_ten_percent(self):
        from ordr.episode import LINE_TECHS, _tech_mods
        from ordr.objects import UNPACK, read_round_unit_ids
        from ordr.rules import Difficulty
        script = (UNPACK / 'war3map-recovered.j').read_bytes()
        raw = read_round_unit_ids(script)[46]
        hm, _arm = _tech_mods(raw, LINE_TECHS[Difficulty.NORMAL])
        self.assertAlmostEqual(hm, CITED_MULT, delta=0.01)

    def test_the_round_value_matches_base_times_multiplier(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty
        per_unit = round_units(46, Difficulty.NORMAL)[0][0]
        self.assertEqual(round(per_unit), CITED_ROUND_46_HP)
        self.assertEqual(round(sum(u[0] for u in round_units(46, Difficulty.NORMAL))), CITED_ROUND_46_TOTAL)


class TheUpgradeEffectsAreWhatTheStringsSay(unittest.TestCase):
    def test_r00o_is_armour_and_r00n_is_hp(self):
        from ordr.objects import UNPACK
        text = (UNPACK / 'war3map.wts').read_bytes().decode('utf-8', 'replace')
        self.assertIn('업그레이드: R00O', text)
        self.assertIn('rarm', text)
        self.assertIn('업그레이드: R00N', text)
        self.assertIn('rhpo', text)


if __name__ == '__main__':
    unittest.main()
