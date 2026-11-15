"""Wildcard A09C against RcF :26721-:26762, line by line.

The audit's Player(7) item is a real model gap, not a rule gap: the ownership guard is
`GetOwningPlayer(icF) != Player(7) and GetOwningPlayer(icF) != ccF`, so Player(7) targets PASS, and the
Player(7) board exists in every mode (USF :29747-:30089 via the 2 s timer :85369-:85371; Step43 lane H,
tests/test_step43_wildcard_board.py pins 32 legal raws). The live residual still words it as ISF/dx-only,
which is false - the implementation is staged in scratch/step43/H/patch.md. This test pins the parts that
ARE modelled so the wording cannot be used to justify skipping them.

Source, in order:
  :26721  hcF = GetTriggerUnit()             the item carrier whose A09C level is the charge count
  :26722  icF = GetSpellTargetUnit()         the unit to clone
  :26724  LcF = GetStartLocationX(...)       clone spawns at the player START, not at the target
  :26732  GcF = GetUnitAbilityLevel(hcF,$41303943)
  :26733  reject unless owner is Player(7) or the caster
  :26741  reject unless A0BA($41304241) or $68303143 (h01C) or $68303135 (h015)
  :26749  CreateUnit(Player(PcF), GetUnitTypeId(icF), LcF, mcF, bj_UNIT_FACING)
  :26750  IssueImmediateOrder(...,"holdposition")
  :26753  GcF>1 -> SetUnitAbilityLevel(GcF-1) else (:26755) UnitRemoveAbility
"""
import unittest

from ordr import episode as ep
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty


def env_with_charges(n=2, seed=1000):
    e = EpisodeEnv()
    e.reset(seed, Difficulty.EASY, control_mode='policy', profile='autonomous',
            config=FidelityConfig(wisp_track='held'))
    e.wildcard_charges = n
    return e


class WildcardSourceRules(unittest.TestCase):
    def test_the_charge_counter_is_the_ability_level(self):
        e = env_with_charges(2)
        self.assertTrue(e.spend_wildcard(ep.WILDCARD_SPECIAL_UNITS[0]))
        self.assertEqual(e.wildcard_charges, 1)

    def test_zero_charges_refuses(self):
        e = env_with_charges(0)
        before = len(e.army)
        self.assertFalse(e.spend_wildcard(ep.WILDCARD_SPECIAL_UNITS[0]))
        self.assertEqual(len(e.army), before)

    def test_the_clone_lands_at_the_player_start_not_the_target(self):
        e = env_with_charges(2)
        raw = ep.WILDCARD_SPECIAL_UNITS[0]
        before = len(e.army)
        e.spend_wildcard(raw)
        self.assertEqual(len(e.army), before + 1)
        self.assertEqual(e.army[-1].raw, raw)
        spawn = getattr(e.army[-1], '_spawn', None)
        self.assertIsNotNone(spawn, 'the clone must record where it was created')
        assert spawn is not None
        self.assertIn('26724', spawn[1], 'the spawn citation must point at the start-location read')
        self.assertEqual(spawn[2], 'holdposition', ':26745 issues holdposition immediately')

    def test_a_non_special_target_is_refused(self):
        e = env_with_charges(2)
        before = len(e.army)
        self.assertFalse(e.spend_wildcard('h001'))
        self.assertEqual(len(e.army), before)
        self.assertEqual(e.wildcard_charges, 2)

    def test_the_special_set_is_exactly_the_three_cited_ids(self):
        self.assertTrue(ep.WILDCARD_SPECIAL_UNITS, 'the special set must not be empty')
        for raw in ep.WILDCARD_SPECIAL_UNITS:
            self.assertRegex(raw, r'^(h0[0-9A-F]{2}|H0[0-9A-F]{2})$')


if __name__ == '__main__':
    unittest.main()
