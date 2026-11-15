"""The story reward's five write-only side effects, cited from war3map-recovered.j.

The stage bodies add effects that the simulator previously dropped on the floor:
  R01N :70465 (n005), R01O :15286 (n008), R01P :38337 (n00A), R01Q :71500 (n001), R01S :28325 (n00D)
      call SetPlayerTechResearched(Player(p),$52...,1)  - a story-progress marker; nothing in the script reads it.
  n00B :29420 / n009 :65197
      call ForGroup(cO[gv[p]],LCt/XCt); LCt=function m2F :81111, XCt=function N7F :81116
      m2F :59124 / N7F :21016  call AddHeroXP(GetEnumUnit(),$12c,true)   ($12c = 300)
  n009 :65198
      call mkF(wW[p],$41313341,true)  -> A13A added permanently to the palace hero.
`stage_side_effects` records exactly those writes per stage; the values are not turned into extra combat strength.
"""
from __future__ import annotations

import re
import unittest

from ordr import story_rewards as SR
from ordr.objects import UNPACK


def _script():
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')


def _line(n):
    return _script().split('\n')[n - 1]


class TechMarkers(unittest.TestCase):
    def test_each_marker_is_written_once_at_its_stage_line(self):
        hexes = {'R01N': 0x5230314e, 'R01O': 0x5230314f, 'R01P': 0x52303150,
                 'R01Q': 0x52303151, 'R01S': 0x52303153}
        for tech, line in SR.STORY_TECH_LINES.items():
            with self.subTest(tech=tech):
                self.assertIn(f'SetPlayerTechResearched(Player(', _line(line))
                self.assertIn(f'${hexes[tech]:08x},1)', _line(line))
                self.assertEqual(_script().count(f'${hexes[tech]:08x}'), 1)

    def test_marker_stage_indices_match_the_table(self):
        self.assertEqual(SR.STORY_TECH_MARKERS, {4: 'R01N', 7: 'R01O', 8: 'R01P', 9: 'R01Q', 11: 'R01S'})
        for index, tech in SR.STORY_TECH_MARKERS.items():
            self.assertEqual(SR.stage_side_effects(index)['techs'], [tech])

    def test_no_other_stage_writes_a_marker(self):
        for i in range(len(SR.STAGES)):
            if i not in SR.STORY_TECH_MARKERS:
                self.assertEqual(SR.stage_side_effects(i)['techs'], [], i)


class HeroXpAndAbility(unittest.TestCase):
    def test_callback_bodies_are_add_hero_xp_300(self):
        self.assertIn('function m2F takes nothing returns nothing', _line(59123))
        self.assertIn('call AddHeroXP(GetEnumUnit(),$12c,true)', _line(59124))
        self.assertIn('function N7F takes nothing returns nothing', _line(21015))
        self.assertIn('call AddHeroXP(GetEnumUnit(),$12c,true)', _line(21016))
        self.assertEqual(SR.HERO_XP_PER_UNIT, 0x12c)
        self.assertEqual(SR.HERO_XP_PER_UNIT, 300)

    def test_for_group_call_sites_use_those_callbacks(self):
        self.assertIn('call ForGroup(cO[gv[F2F]],LCt)', _line(29420))
        self.assertIn('call ForGroup(cO[gv[K2F]],XCt)', _line(65197))
        self.assertIn('set LCt=function m2F', _line(81111))
        self.assertIn('set XCt=function N7F', _line(81116))
        self.assertEqual(SR.HERO_XP_CALLBACKS['LCt'], (29420, 'm2F', 59123))
        self.assertEqual(SR.HERO_XP_CALLBACKS['XCt'], (65197, 'N7F', 21015))

    def test_hero_xp_is_paid_by_the_last_two_stages_only(self):
        for i in (12, 13):
            self.assertEqual(SR.stage_side_effects(i)['hero_xp_per_story_group_unit'], 300)
        for i in (0, 4, 7, 8, 9, 11):
            self.assertEqual(SR.stage_side_effects(i)['hero_xp_per_story_group_unit'], 0)

    def test_a13a_is_added_permanently_to_the_hero(self):
        self.assertIn('call mkF(wW[K2F],$41313341,true)', _line(65198))
        self.assertEqual(SR.STORY_REWARD_ABILITY, 'A13A')
        self.assertEqual(SR.stage_side_effects(13)['permanent_ability'], 'A13A')
        for i in range(13):
            self.assertIsNone(SR.stage_side_effects(i)['permanent_ability'])

    def test_mkf_is_the_cited_add_ability_wrapper(self):
        self.assertIn('function mkF takes unit ckF,integer PkF,boolean LkF returns nothing', _line(5675))
        self.assertIn('call UnitAddAbility(ckF,PkF)', _line(5676))
        self.assertIn('call UnitMakeAbilityPermanent(ckF,LkF,PkF)', _line(5677))


class ResidualsWereRemoved(unittest.TestCase):
    def test_stages_no_longer_list_these_effects_as_unmodelled(self):
        text = ' '.join(str(s.get('unmodelled', ())) for s in SR.STAGES)
        for needle in ('R01N', 'R01O', 'R01P', 'R01Q', 'R01S', 'ForGroup', 'mkF'):
            self.assertNotIn(needle, text)


if __name__ == '__main__':
    unittest.main()
