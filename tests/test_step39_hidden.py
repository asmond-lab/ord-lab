# -*- coding: utf-8 -*-
"""Step39 hidden family: 히든미션 — cited-air track (air units raid remote targets).

Map labels: 히든미션; creep1=1단계 크립 듀공 (n00E); creep2=2단계 크립 파파구; creep3=3단계 크립 슈슈.
Reachable only by air / terrain-ignoring movement (episode.HIDDEN_TARGETS). Whole-army absence is NOT cited;
cited-air keeps ground units on the lane while air DPS the hidden target.
"""
from __future__ import annotations
import unittest
from ordr import episode as ep
from ordr import linear_policy as lp
from ordr.action_audit import families
from ordr.env import EpisodeEnv
from ordr.episode import Difficulty
from ordr.fidelity import FidelityConfig
from ordr.trait_use import _map_text
from test_shared_oi import TestArithmeticRoll
from test_wildcard_autonomy import HELD, auto_env

L = _map_text().split('\n')

def hidden_env(seed=1000):
    e = EpisodeEnv()
    cfg = FidelityConfig(wisp_track='held', hidden_track='cited-air')
    e.reset(seed, Difficulty.EASY, config=cfg, control_mode='policy', profile='autonomous',
            step_mode='round', roll_state=TestArithmeticRoll(seed))
    return e


class MapCitations(unittest.TestCase):
    def test_hidden_mission_label_and_creeps(self):
        self.assertTrue(any('히든미션' in l for l in L))
        self.assertIn('creep1', ep.HIDDEN_TARGETS)
        self.assertEqual(ep.HIDDEN_TARGETS['creep1'][0], 'n00E')


class CitedAir(unittest.TestCase):
    def test_mask_requires_air_and_track(self):
        e = auto_env()  # HELD default hidden_track off
        self.assertFalse(any(v == 'allowed' for k, v in e.mask().items() if k.startswith('hidden:')))

        e2 = hidden_env()
        air = next(raw for raw, f in ep._fields().items() if str(f.get('umvt', '')).strip() == 'fly')
        e2.army.append(ep.make_attacker(air))
        e2._ensure_ids()
        self.assertTrue(ep.has_air_unit(e2.army))
        self.assertEqual(e2.mask().get('hidden:creep1'), 'allowed')

    def test_raid_damages_without_clearing_army(self):
        e = hidden_env()
        air = next(raw for raw,f in ep._fields().items() if str(f.get('umvt','')).strip()=='fly')
        e.army[:] = [ep.make_attacker(air), ep.make_attacker(list(ep.UV)[0])]
        e._stamp_commons(); e._ensure_ids()
        n = len(e.army)
        hp0 = e.hidden_hp['creep1']
        self.assertTrue(e.step('hidden:creep1')[3]['accepted'])
        self.assertEqual(len(e.army), n)  # army not wiped (unlike legacy absence)
        self.assertLess(e.hidden_hp['creep1'], hp0)


class AuditPolicy(unittest.TestCase):
    def test_family(self):
        row = next(r for r in families() if r['stable_id']=='hidden')
        self.assertEqual(row['impl_label'], 'implemented')
        self.assertNotEqual(row['fidelity'], 'unsupported')
        self.assertIn('히든미션', row['fidelity_reason'])
        self.assertIn('cited-air', row['fidelity_reason'])
        self.assertTrue(lp.action_supported('hidden:creep1'))
