"""The map holds ONE wildcard charge pool; the simulator must too.

war3map-recovered.j, ability $41303943 ('A09C', 와일드카드-특별함, one level = one duplication):

    :5704  if GetUnitAbilityLevel(wW[EPo],$41303943)>0 then
    :5705    call SetUnitAbilityLevel(wW[EPo],$41303943,GetUnitAbilityLevel(wW[EPo],$41303943)+3)
    :5707    call mkF(wW[EPo],$41303943,true)          // else: add at 3
    :69773 function FXo takes integer oXo returns nothing
    :69775   call SetUnitAbilityLevel(wW[oXo],$41303943,GetUnitAbilityLevel(wW[oXo],$41303943)+1)
    :69777   call mkF(wW[oXo],$41303943,true)          // else: add at 1
    :26732 set GcF=GetUnitAbilityLevel(hcF,$41303943)
    :26753 call SetUnitAbilityLevel(hcF,$41303943,GcF-1)   // or :26755 UnitRemoveAbility at 1

sXo :69787-:69795 (Q005 도박실패(중급)) calls FXo, so the Q005 reward raises the SAME level that
navi:UPo:2 (:5704) raises and that RcF (:26732) reads and spends. A grant that lands in a counter the
mask never reads cannot change an episode, which is the defect these tests pin:

  - test_q005_reward_feeds_the_counter_the_mask_reads: the reward must show up in env.mask() as
    wildcard:<uid>. On the old wiring (grant -> wildcard_level, mask -> wildcard_charges) it cannot.
  - test_stepping_the_offered_action_appends_a_clone_and_spends: the offered action clones the unit
    and returns the one pool to 0.
  - test_map_cites_one_pool: the three source regions above really say one ability level.
  - test_exactly_one_storage_cell_backs_the_pool: no second instance attribute can drift.
"""
from __future__ import annotations

import re
import unittest
from pathlib import Path

from ordr import episode as ep
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.objects import UNPACK
from ordr.rules import Difficulty

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace').splitlines()
ENV_SRC = (ROOT / 'ordr' / 'env.py').read_text(encoding='utf-8-sig')
SPECIAL = ep.WILDCARD_SPECIAL_UNITS[0]   # h01C, one of the two rawcodes RcF accepts (:26741)


class FailRoll:
    """Test-only shared-OI fixture: OI=0 -> Mto(1,100)=1, inside the cited fail branch of ICF (:15625)."""

    def __init__(self):
        self.seed = 1

    def step(self):
        return 0


def _env():
    env = EpisodeEnv()
    env.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
              profile='autonomous', roll_state=FailRoll())  # test fixture, labelled roll_source='test-fixture'
    for slot in range(3):                      # Dgo :4889 writes BA[p*3+slot]/dA; pin Q005 in every slot
        env.quest_state.ba[(0, slot)] = 'Q005'
        env.quest_state.done[(0, slot)] = False
    env.army.append(ep.make_attacker(SPECIAL))  # an owned 'special' unit for RcF to duplicate
    env.res['gold'] = 10000                    # STATE SETUP: four h06C trains cost 4x1000 gold, 4x2 lumber
    env.res['wood'] = 20
    env.observe()
    return env


def _offered(env):
    return {k: v for k, v in env.mask().items() if k.startswith('wildcard:') and v == 'allowed'}


class SinglePool(unittest.TestCase):
    def test_q005_reward_feeds_the_counter_the_mask_reads(self):
        env = _env()
        self.assertEqual(env.wildcard_charges, 0)
        self.assertEqual(_offered(env), {})            # nothing to spend yet
        for i in range(4):                             # sXo :69787 rE-RE>=4 -> FXo :69795
            _obs, _reward, _term, info = env.step('gamble_h06C')
            self.assertTrue(info['accepted'], i)
            self.assertEqual(env.wildcard_charges, 1 if i == 3 else 0, f'grant fired at step {i}')
        self.assertTrue(env.quest_state.done[(0, env.quest_state.slot_of('Q005'))])  # dA[slot]=true
        self.assertEqual(env.observe()['wildcard_charges'], 1)   # the counter the observation exposes
        special = next(a for a in env.army if a.raw == SPECIAL)
        self.assertEqual(_offered(env), {f'wildcard:{special.uid}': 'allowed'})  # the same counter gates the mask

    def test_stepping_the_offered_action_appends_a_clone_and_spends(self):
        env = _env()
        for _ in range(4):
            env.step('gamble_h06C')
        action = next(iter(_offered(env)))
        special = next(a for a in env.army if a.raw == SPECIAL)
        self.assertEqual(action, f'wildcard:{special.uid}')
        before = len(env.army)
        _obs, _reward, _term, info = env.step(action)
        self.assertTrue(info['accepted'])
        self.assertEqual(len(env.army), before + 1)              # RcF :26749 CreateUnit(same type)
        self.assertEqual(env.army[-1].raw, SPECIAL)
        self.assertEqual(env.wildcard_charges, 0)                # :26755 UnitRemoveAbility at the last level
        self.assertEqual(_offered(env), {})                      # mask follows the spent pool

    def test_map_cites_one_pool(self):
        cite = lambda n: SCRIPT[n - 1]
        # navi:UPo:2 (SPo==2): raise the A09C level by 3, or add it at 3
        self.assertEqual(cite(5704), 'if GetUnitAbilityLevel(wW[EPo],$41303943)>0 then')
        self.assertEqual(cite(5705),
                         'call SetUnitAbilityLevel(wW[EPo],$41303943,GetUnitAbilityLevel(wW[EPo],$41303943)+3)')
        self.assertEqual(cite(5707), 'call mkF(wW[EPo],$41303943,true)')
        self.assertEqual(cite(5708), 'call SetUnitAbilityLevel(wW[EPo],$41303943,3)')
        # FXo: the Q005 reward raises the same ability by 1, or adds it at 1
        self.assertEqual(cite(69773), 'function FXo takes integer oXo returns nothing')
        self.assertEqual(cite(69775),
                         'call SetUnitAbilityLevel(wW[oXo],$41303943,GetUnitAbilityLevel(wW[oXo],$41303943)+1)')
        self.assertEqual(cite(69778), 'call SetUnitAbilityLevel(wW[oXo],$41303943,1)')
        self.assertIn('call FXo(QXo)', SCRIPT[69795 - 1])        # sXo :69795 is the Q005 payoff
        # RcF reads and spends that same level
        self.assertEqual(cite(26732), 'set GcF=GetUnitAbilityLevel(hcF,$41303943)')
        self.assertEqual(cite(26753), 'call SetUnitAbilityLevel(hcF,$41303943,GcF-1)')
        self.assertEqual(cite(26755), 'call UnitRemoveAbility(hcF,$41303943)')
        # one rawcode, no second charge variable: every grant/read/spend names $41303943
        self.assertEqual(ep.Q005_ABILITY.to_bytes(4, 'big').decode('latin1'), 'A09C')
        grants = [i + 1 for i, line in enumerate(SCRIPT)
                  if re.search(r'\$41303943\)>0 then$', line)]     # the two guarded grant sites
        self.assertEqual(grants, [5704, 69774])

    def test_exactly_one_storage_cell_backs_the_pool(self):
        env = _env()
        self.assertNotIn('wildcard_level', vars(env))        # no second counter in the instance dict
        self.assertIn('wildcard_charges', vars(env))
        for _ in range(4):
            env.step('gamble_h06C')
        self.assertEqual((env.wildcard_charges, env.wildcard_level), (1, 1))   # alias == the one store
        action = next(iter(_offered(env)))
        env.step(action)
        self.assertEqual((env.wildcard_charges, env.wildcard_level), (0, 0))
        self.assertNotIn('wildcard_level', vars(env))        # still one store after a spend
        env.wildcard_level = 2                               # legacy seeding path writes the same cell
        self.assertEqual(env.wildcard_charges, 2)
        self.assertNotIn('wildcard_level', vars(env))
        # source: the name is a property over wildcard_charges, never an assigned instance attribute
        self.assertRegex(ENV_SRC, r'def wildcard_level\(self\):\n\s+"""Alias for the single A09C')
        self.assertIn('return self.wildcard_charges', ENV_SRC)
        self.assertEqual(re.findall(r'self\.wildcard_level\s*[-+*/]{0,1}=', ENV_SRC), [])


if __name__ == '__main__':
    unittest.main()
