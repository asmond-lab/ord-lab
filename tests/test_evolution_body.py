"""Open evolution (진화체) body/experience/activation, cited from war3map-recovered.j.

Four map facts are pinned here:
  * hQ is a 32-member unit pool, every `UnitPoolAddUnitType(hQ,$...,1.)` at :83572-:83603 (all weight 1.).
  * opening draws `UQ[p]=PlaceRandomUnit(hQ,Player(PLAYER_NEUTRAL_PASSIVE),...)` (:22070), pauses it and adds Ane2
    (:22071-:22072); the tO[..] unit from :22067 is the separate line unit.
  * ddt adds one experience per Player(6) death of a unit whose A9A1 level is p+1 (:49372-:49384) and at $8c=140
    starts `.02` periodic `Mb` (:49385-:49403).
  * adt recolours the body for ig=0..$64 and then replaces it with a unit of the same type (:35822-:35827); 100 ticks
    at 0.02 s is 2.0 s.
"""
from __future__ import annotations

import re
import unittest

from ordr import evolution as EV
from ordr import episode as ep
from ordr.objects import UNPACK


def _script():
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')


class BodyPoolIsSourceData(unittest.TestCase):
    def test_hq_has_thirty_two_uniform_members_in_add_order(self):
        text = _script()
        rows = re.findall(r'UnitPoolAddUnitType\(hQ,\$(\w{8}),1\.\)', text)
        self.assertEqual(len(rows), 32)
        self.assertEqual(EV.BODY_POOL_ADD_LINES, (83572, 83603))
        from ordr.objects import jass_rawcode
        self.assertEqual(EV.body_pool(), [jass_rawcode(int(h, 16)) for h in rows])
        self.assertEqual(EV.body_pool(), ep.pool('hQ'))

    def test_draw_is_place_random_unit_over_the_whole_pool(self):
        class R:
            def __init__(self):
                self.seen = None

            def choice(self, seq):
                self.seen = list(seq)
                return seq[7]

        r = R()
        self.assertEqual(EV.draw_body(r), EV.body_pool()[7])
        self.assertEqual(r.seen, EV.body_pool())


class ExperienceAndFadeAreTheCitedConstants(unittest.TestCase):
    def test_exp_target_and_tag(self):
        self.assertEqual(EV.EXP_TARGET, 0x8c)
        self.assertEqual(EV.EXP_TARGET, 140)
        self.assertEqual(EV.TAG_ABILITY, 'A9A1')
        self.assertEqual(EV.BODY_ABILITY, 'Ane2')

    def test_experience_caps_at_activation(self):
        self.assertEqual(EV.gain_exp(138), (139, False))
        self.assertEqual(EV.gain_exp(139), (140, True))
        self.assertEqual(EV.gain_exp(140), (140, True))   # ddt returns early once CQ is true

    def test_fade_is_one_hundred_ticks_of_0_02_seconds(self):
        self.assertEqual(EV.FADE_TICKS, 0x64)
        self.assertEqual(EV.FADE_INTERVAL, 0.02)
        self.assertAlmostEqual(EV.ACTIVATION_SECONDS, 2.0)
        self.assertEqual([EV.fade_alpha(t) for t in (0, 1, 50, 99)], [0, 2, 127, 252])
        with self.assertRaises(ValueError):
            EV.fade_alpha(100)

    def test_activation_happens_on_the_100th_tick(self):
        self.assertFalse(EV.activation_due(99))
        self.assertTrue(EV.activation_due(100))

    def test_lane_index_is_the_tag_level_minus_one(self):
        self.assertIsNone(EV.lane_index(0))
        self.assertEqual([EV.lane_index(x) for x in (1, 2, 3, 4)], [0, 1, 2, 3])

    def test_tag_gate_selects_the_lane(self):
        # ddt :49372 derives Vdt=level-1; only the matching lane's counter is incremented.
        self.assertTrue(EV.counts_for_exp(1, lane=0))
        self.assertFalse(EV.counts_for_exp(2, lane=0))
        self.assertFalse(EV.counts_for_exp(0, lane=0))
        self.assertTrue(EV.counts_for_exp(2, lane=1))
        self.assertFalse(EV.counts_for_exp(5, lane=0))  # untagged beyond the map's four lanes


class CitationLines(unittest.TestCase):
    def test_body_and_activation_lines_say_what_the_model_claims(self):
        L = _script().split('\n')
        self.assertIn('set UQ[qdt]=PlaceRandomUnit(hQ,Player(PLAYER_NEUTRAL_PASSIVE),tqt,oqt,bj_UNIT_FACING)',
                      L[22070 - 1])
        self.assertIn('call BlzPauseUnitEx(UQ[qdt],true)', L[22071 - 1])
        self.assertIn('call UnitAddAbility(UQ[qdt],$416e6532)', L[22072 - 1])
        self.assertIn('if JQ[Vdt]==$8c then', L[49385 - 1])
        self.assertIn('call TimerStart(Jg[Bdt],.02,true,Mb)', L[49403 - 1])
        self.assertIn('if ig[ydt]==$64 then', L[35822 - 1])
        self.assertIn('set bj_lastCreatedUnit=CreateUnit(Player(wdt),GetUnitTypeId(UQ[wdt]),Ddt,ldt,bj_UNIT_FACING)',
                      L[35827 - 1])

    def test_every_line_unit_is_tagged_with_the_lane_index(self):
        # ddt's `Vdt=GetUnitAbilityLevel(...,A9A1)-1` only means a lane index because every Player(6) line unit is
        # stamped with A9A1 level lane+1 when created (:8592, :36720, :58298 and the wave bodies).
        text = _script()
        self.assertIn('call UnitAddAbility(gZo,$41393031)', text)
        self.assertIn('call SetUnitAbilityLevel(gZo,$41393031,mZo+1)', text)
        self.assertIn('call UnitAddAbility(w0o,$41393031)', text)
        self.assertIn('call SetUnitAbilityLevel(w0o,$41393031,K0o+1)', text)


if __name__ == '__main__':
    unittest.main()
