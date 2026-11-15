"""The Q005 wildcard, cited from war3map-recovered.j and the ability/string data.

sXo :69784 grants it:  FXo :69773 raises ability $41303943 ('A09C') on wW[p] by one level.
war3map.wts 7116/7118 name it "와일드카드-특별함" with "선택한 '특별' 유닛을 복제" and "남은횟수 : 1회",
so each ability level is one duplication charge.

The consume path :26728-:26760 is explicit:
    set GcF=GetUnitAbilityLevel(hcF,$41303943)
    if GetOwningPlayer(icF)!=Player(7) and GetOwningPlayer(icF)!=ccF then ... return   // own/allied only
    if GetUnitAbilityLevel(icF,$41304241)<=0 and GetUnitTypeId(icF)!=$68303143
       and GetUnitTypeId(icF)!=$68303135 then ... return                             // 'special' units only
    call CreateUnit(Player(PcF), GetUnitTypeId(icF), startX, startY, facing)          // the duplicate
    if GcF>1 then SetUnitAbilityLevel(...,GcF-1) else UnitRemoveAbility(...)          // spend one charge

So the reward is a charge counter, and spending it duplicates one eligible unit at the start
location. The simulator already carries the charge in `wildcard_level`; this module pins the
consume rule so the counter is not just a number.
"""
from __future__ import annotations

import unittest

CITED_ABILITY = 0x41303943        # 'A09C' 와일드카드-특별함
CITED_SPECIAL_TAG = 0x41304241    # 'A0BA' marker on a special unit
CITED_SPECIAL_UNITS = ('h01C', 'h015')
CITED_CHARGES_PER_LEVEL = 1


class WildcardInSource(unittest.TestCase):
    def test_ability_code_matches_the_cited_hex(self):
        self.assertEqual(CITED_ABILITY.to_bytes(4, 'big').decode('latin1'), 'A09C')

    def test_special_tag_and_units_come_from_the_guard(self):
        self.assertEqual(CITED_SPECIAL_TAG.to_bytes(4, 'big').decode('latin1'), 'A0BA')
        self.assertEqual([c.to_bytes(4, 'big').decode('latin1') for c in (0x68303143, 0x68303135)],
                         list(CITED_SPECIAL_UNITS))

    def test_every_level_is_one_charge(self):
        from ordr import episode as ep
        self.assertEqual(ep.WILDCARD_CHARGES_PER_LEVEL, CITED_CHARGES_PER_LEVEL)

    def test_special_units_exist_in_the_unit_table(self):
        from ordr.objects import UNPACK, read_unit_fields
        units = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())
        for rc in CITED_SPECIAL_UNITS:
            self.assertIn(rc, units)


class WildcardCharges(unittest.TestCase):
    def _env(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
                  profile='autonomous')
        return env

    def test_spending_one_charge_decrements_the_level(self):
        env = self._env()
        env.wildcard_level = 2
        self.assertTrue(env.spend_wildcard())
        self.assertEqual(env.wildcard_level, 1)

    def test_last_charge_clears_the_ability(self):
        env = self._env()
        env.wildcard_level = 1
        self.assertTrue(env.spend_wildcard())
        self.assertEqual(env.wildcard_level, 0)

    def test_no_charge_cannot_be_spent(self):
        env = self._env()
        self.assertEqual(env.wildcard_level, 0)
        self.assertFalse(env.spend_wildcard())
        self.assertEqual(env.wildcard_level, 0)

    def test_duplicating_an_ineligible_unit_is_refused(self):
        env = self._env()
        env.wildcard_level = 1
        self.assertFalse(env.spend_wildcard(target_raw='h000'))
        self.assertEqual(env.wildcard_level, 1)

    def test_duplicating_a_special_unit_adds_one_unit(self):
        env = self._env()
        env.wildcard_level = 1
        n = len(env.army)
        self.assertTrue(env.spend_wildcard(target_raw=CITED_SPECIAL_UNITS[0]))
        self.assertEqual(len(env.army), n + 1)
        self.assertEqual(env.army[-1].raw, CITED_SPECIAL_UNITS[0])
        self.assertEqual(env.wildcard_level, 0)

    def test_the_clone_is_placed_at_the_player_start_location(self):
        env = self._env()
        env.wildcard_level = 1
        self.assertTrue(env.spend_wildcard(target_raw=CITED_SPECIAL_UNITS[0]))
        spawn = getattr(env.army[-1], '_spawn', None)
        self.assertIsNotNone(spawn)
        self.assertEqual(spawn[0], env._start_xy())
        self.assertIn('RcF', spawn[1])


if __name__ == '__main__':
    unittest.main()
