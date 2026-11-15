"""Story portal residuals traced to their map lines: fusion output position, A904/A04Q, hidden creep2 reward.

v6t :72540-:72555 (the spell-effect body KNo :18304-:18313 creates into):
    72541  if IsUnitType(GetSpellAbilityUnit(),UNIT_TYPE_UNDEAD) then
    72542  if GetUnitAbilityLevel(GetSpellAbilityUnit(),$4130544a)>0 then   // A0TJ warehouse
    72543-72544  W6t/A6t = GetRectCenterX/Y(Oj[player])
    72546  else W6t/A6t = GetUnitX/Y(GetSpellAbilityUnit())
    72555  set WI=W6t / AI=A6t
Case C (undead without A0TJ) and case D (living) share :72546; there is no other position branch.

A904's w3a record stores only `Idef` level 1 = 0 over base AId1 (DefenseBonus +1); the map value 0 is therefore +0
armor. A04Q's w3a record stores Def1/Def2/Def5/Def7/Def8 over base Aegr; the field semantics are engine metadata and
are not asserted (kept as an explicit residual).
"""
from __future__ import annotations

import unittest

from ordr import portals as P
from ordr.data_skills import read_w3a
from ordr.objects import UNPACK


def _script():
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')


class FusionOutputPosition(unittest.TestCase):
    def test_undead_with_a0tj_uses_the_player_rect_center(self):
        r = P.fusion_output_position(0, (1.0, 2.0), is_undead=True, has_A0TJ=True, oj_center=(-100.0, 200.0))
        self.assertTrue(r['known'])
        self.assertEqual(r['xy'], (-100.0, 200.0))
        self.assertIn(':72542', r['source'])

    def test_undead_without_a0tj_uses_the_caster_position(self):
        r = P.fusion_output_position(0, (1.0, 2.0), is_undead=True, has_A0TJ=False, oj_center=(-100.0, 200.0))
        self.assertEqual(r['xy'], (1.0, 2.0))
        self.assertIn(':72546', r['source'])

    def test_living_caster_uses_the_caster_position(self):
        r = P.fusion_output_position(0, (3.0, 4.0), is_undead=False, has_A0TJ=False, oj_center=(-100.0, 200.0))
        self.assertEqual(r['xy'], (3.0, 4.0))

    def test_unknown_caster_is_reported_not_guessed(self):
        r = P.fusion_output_position(0, None, is_undead=False, has_A0TJ=False, oj_center=(-100.0, 200.0))
        self.assertFalse(r['known'])
        self.assertIsNone(r['xy'])

    def test_cited_branches(self):
        L = _script().split('\n')
        self.assertIn('if IsUnitType(GetSpellAbilityUnit(),UNIT_TYPE_UNDEAD) then', L[72541 - 1])
        self.assertIn('if GetUnitAbilityLevel(GetSpellAbilityUnit(),$4130544a)>0 then', L[72542 - 1])
        self.assertIn('set W6t=GetUnitX(GetSpellAbilityUnit())', L[72546 - 1])
        self.assertIn('set A6t=GetUnitY(GetSpellAbilityUnit())', L[72547 - 1])


class StoryUnitAbilities(unittest.TestCase):
    def test_a904_is_the_zero_armor_marker(self):
        base, fields = read_w3a()['A904']
        self.assertEqual(base, 'AId1')
        self.assertEqual(fields[('Idef', 1)], 0)
        eff = P.story_unit_ability_effect('A904')
        self.assertEqual(eff['fields']['Idef'], {1: 0})
        self.assertIn('base', eff)

    def test_a04q_values_are_recorded_and_not_interpreted(self):
        base, fields = read_w3a()['A04Q']
        self.assertEqual(base, 'Aegr')
        self.assertEqual(fields[('alev', 0)], 41)
        self.assertEqual(fields[('Def1', 1)], 1.0)
        self.assertEqual(fields[('Def2', 1)], 0.0)
        self.assertAlmostEqual(fields[('Def5', 1)], 0.75, 6)
        eff = P.story_unit_ability_effect('A04Q')
        self.assertEqual(eff['levels'], 41)
        self.assertIn('not asserted', eff['effect'])

    def test_set_unit_ability_level_to_rv_is_cited(self):
        text = _script()
        self.assertIn('call SetUnitAbilityLevel(x1F,$41303451,Rv)', text)


class HiddenCreep2Reward(unittest.TestCase):
    def test_roll_one_grants_h060_and_two_wood(self):
        self.assertEqual(P.creep2_reward(1), {'unit': 'h060', 'wood': 2, 'next_stage_raw': 'n00G'})
        self.assertEqual(P.creep2_reward(2), {'unit': None, 'wood': 7, 'next_stage_raw': 'n00G'})

    def test_cited_lines(self):
        L = _script().split('\n')
        self.assertIn('if Mto(1,2)==1 then', L[10065 - 1])
        self.assertIn('set bj_lastCreatedUnit=CreateUnit(Player(ODt),$68303630,kDt,nDt,bj_UNIT_FACING)',
                      L[10066 - 1])
        self.assertIn('PLAYER_STATE_RESOURCE_LUMBER)+2)', L[10068 - 1])
        self.assertIn('PLAYER_STATE_RESOURCE_LUMBER)+7)', L[10071 - 1])
        self.assertIn('set SDt=CreateUnit(Player(5),$6e303047,kDt,nDt,bj_UNIT_FACING)', L[10076 - 1])


if __name__ == '__main__':
    unittest.main()
