"""Wisp open draw, cited from Zyt :34970 in war3map-recovered.j.

    if GetUnitTypeId(GetTriggerUnit())!=$65304958 then ... return      // only e0IX opens
    if Mto(1,$2710)<=24 then              set gyt=$68303630            // 0.24% special
    elseif ModuloInteger(Oo[hyt]+1,2)==0 then                         // every OTHER open
        set Gyt=Mto(0,8) ; set ryt=Mto(0,8)
        loop exitwhen Gyt!=ryt ; set ryt=Mto(0,8) endloop             // redraw while equal
        ... lower count wins ...
    else
        set Gyt=Mto(0,8)                                              // single draw
    endif

Every branch is Mto on the SHARED OI, so no branch may consume the python Random. The parity test
is 1-based (Oo+1), so the first open takes the single-draw branch and the second takes the
pair-compare branch.

Draw order matters: the 24/10000 special check runs before the parity branch, and the pair branch
draws Gyt then ryt then the redraw loop, all from the same stream.
"""
from __future__ import annotations

import random
import unittest

from ordr import episode as ep
from ordr import quest_source as QS
from ordr.combat import ROLL_MODULUS, RollState

CITED_SPECIAL_DRAW = 0
CITED_ABOVE_SPECIAL = 2147483646


class ScriptedRoll:
    def __init__(self, values):
        self.values = list(values)
        self.i = 0

    def step(self):
        v = self.values[self.i]
        self.i += 1
        return v


def draws_for(values):
    """Run the source branch on a scripted OI stream and report how many draws it used."""
    roll = ScriptedRoll(values)
    before = list(roll.values)
    ep.wisp_pick_mto(roll, {}, [0], special=ep.SHIP)
    return roll.i, before


class WispPickUsesTheSharedOi(unittest.TestCase):
    def test_special_branch_costs_one_draw(self):
        used, _ = draws_for([CITED_SPECIAL_DRAW, CITED_ABOVE_SPECIAL])
        self.assertEqual(used, 1)

    def test_first_open_takes_the_single_draw_branch(self):
        roll = ScriptedRoll([CITED_SPECIAL_DRAW + 100000] * 6)
        ep.wisp_pick_mto(roll, {}, [0], special=ep.SHIP)
        self.assertEqual(roll.i, 1)

    def test_second_open_compares_two_draws(self):
        roll = ScriptedRoll([CITED_SPECIAL_DRAW + 100000] * 6)
        ep.wisp_pick_mto(roll, {}, [0], special=ep.SHIP)
        n = roll.i
        ep.wisp_pick_mto(roll, {}, [0], special=ep.SHIP)
        self.assertEqual(roll.i, n + 1)

    def test_pair_branch_redraws_while_equal(self):
        roll = ScriptedRoll([1500000000, 100000000, 200000000, 300000000, 400000000, 500000000])
        picks = [1]
        ep.wisp_pick_mto(roll, {}, picks, special=ep.GAMBLE_ITEM)
        self.assertGreaterEqual(roll.i, 3)
        self.assertEqual(picks[0], 2)

    def test_pick_comes_from_the_po_table(self):
        roll = ScriptedRoll([CITED_ABOVE_SPECIAL, ROLL_MODULUS // 2])
        code = ep.wisp_pick_mto(roll, {}, [0], special=ep.SHIP)
        self.assertIn(code, ep.PO)

    def test_special_returns_the_ship_rawcode(self):
        roll = ScriptedRoll([CITED_SPECIAL_DRAW])
        self.assertEqual(ep.wisp_pick_mto(roll, {}, [0], special=ep.SHIP), ep.SHIP)

    def test_parity_counter_advances_only_on_a_real_pick(self):
        picks = [0]
        ep.wisp_pick_mto(ScriptedRoll([CITED_SPECIAL_DRAW]), {}, picks, special=ep.SHIP)
        self.assertEqual(picks[0], 0)
        ep.wisp_pick_mto(ScriptedRoll([CITED_ABOVE_SPECIAL, ROLL_MODULUS // 2]), {}, picks, special=ep.SHIP)
        self.assertEqual(picks[0], 1)


class AutonomousEnvUsesTheSharedOi(unittest.TestCase):
    def test_open_wisp_consumes_the_shared_oi_not_python_random(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty

        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
                  profile='autonomous')
        env.held_wisps = 3
        py_state = env.rng.getstate()
        oi = env.yto_state.seed
        env.step('open_wisp')
        self.assertNotEqual(env.yto_state.seed, oi)
        self.assertEqual(env.rng.getstate(), py_state)

    def test_compat_profile_still_uses_python_random(self):
        from ordr.env import EpisodeEnv

        env = EpisodeEnv()
        env.reset(1000)
        py_state = env.rng.getstate()
        env._wisp_pick()
        self.assertNotEqual(env.rng.getstate(), py_state)


if __name__ == '__main__':
    unittest.main()
