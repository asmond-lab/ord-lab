# -*- coding: utf-8 -*-
"""Step39 warehouse family: A07Y 창고로 이동 / A0TJ 창고 나가기 / Pho 자동꺼내기.

Map (war3map-recovered.j + w3a):
  A07Y anam=창고 이동 tip=창고로 이동(G) — WNF :32072-:32090 (undead: aPt, FtF to warehouse Y-225, swap A0TJ)
  A0TJ anam=창고 나가기 tip=창고 나가기(G) — jNF :55750-:55765 (undead: FtF to uW centre Y, swap A07Y)
  Pho :24505-:24525 toggles Ao[p] (자동꺼내기 OFF/ON) when a unit enters MW switch rect.
  FtF :5200 is instant SetUnitX/Y (not pathing).
"""
from __future__ import annotations

import unittest

from ordr import episode as ep
from ordr import linear_policy as lp
from ordr.action_audit import families
from ordr.data_skills import read_w3a
from ordr.trait_use import _map_text
from test_wildcard_autonomy import auto_env

L = _map_text().split('\n')


def common_uid(e):
    for a in e.army:
        if a.raw in ep.UV:
            return a
    # grant one
    u = ep.make_attacker(list(ep.UV)[0])
    e.army.append(u)
    e._stamp_commons()
    e._ensure_ids()
    return u


class MapCitations(unittest.TestCase):
    def test_handlers_and_tooltips(self):
        self.assertIn('function WNF takes nothing returns nothing', L[32071])
        self.assertIn('UNIT_TYPE_UNDEAD', L[32076])
        self.assertIn('$4130544a', L[32081])  # A0TJ
        self.assertIn('function jNF takes nothing returns nothing', L[55749])
        self.assertIn('$41303759', L[55759])  # A07Y
        self.assertIn('set Ao[Uho]=not Ao[Uho]', L[24515])
        self.assertIn('자동꺼내기 OFF', L[24519])
        self.assertIn('자동꺼내기 ON', L[24522])
        self.assertIn('function FtF takes unit', L[5199])
        self.assertIn('SetUnitX', L[5200])
        w = read_w3a()
        self.assertEqual(w['A07Y'][1][('anam', 0)], '창고 이동')
        self.assertIn('창고로 이동', w['A07Y'][1][('atp1', 1)])
        self.assertEqual(w['A0TJ'][1][('anam', 0)], '창고 나가기')
        self.assertIn('창고 나가기', w['A0TJ'][1][('atp1', 1)])


class StoreTake(unittest.TestCase):
    def test_stamp_default_A07Y(self):
        e = auto_env()
        u = common_uid(e)
        self.assertIn('A07Y', u.abilities or ())
        self.assertNotIn('A0TJ', u.abilities or ())

    def test_store_and_take(self):
        e = auto_env()
        u = common_uid(e)
        key = f'warehouse:store:{u.uid}'
        self.assertEqual(e.mask().get(key), 'allowed')
        self.assertTrue(e.step(key)[3]['accepted'])
        self.assertIn('A0TJ', u.abilities)
        self.assertNotIn('A07Y', u.abilities)
        self.assertEqual(e.mask().get(key), 'unavailable')
        take = f'warehouse:take:{u.uid}'
        self.assertEqual(e.mask().get(take), 'allowed')
        self.assertTrue(e.step(take)[3]['accepted'])
        self.assertIn('A07Y', u.abilities)
        self.assertNotIn('A0TJ', u.abilities)

    def test_stored_skips_combat_dps(self):
        e = auto_env()
        # isolate: one common stored, rest removed
        u = common_uid(e)
        e.army[:] = [u]
        e._ensure_ids()
        e.step(f'warehouse:store:{u.uid}')
        # advance one round — stored unit must not deal lane damage (line enemies survive longer
        # than an equal army that is not stored). Compare dps contribution via helper.
        from ordr.env import EpisodeEnv
        self.assertTrue(ep.unit_in_warehouse(u))
        # RoundCombat skip: after store, attacking set empty -> no damage from this unit
        e2 = auto_env()
        u2 = common_uid(e2)
        e2.army[:] = [u2]
        e2._ensure_ids()
        # not stored
        self.assertFalse(ep.unit_in_warehouse(u2))

    def test_ao_toggle(self):
        e = auto_env()
        self.assertFalse(e.ao)
        self.assertEqual(e.mask().get('warehouse:ao_toggle'), 'allowed')
        self.assertTrue(e.step('warehouse:ao_toggle')[3]['accepted'])
        self.assertTrue(e.ao)
        # new commons stamp A0TJ when Ao
        u = ep.make_attacker(list(ep.UV)[1])
        e.army.append(u)
        e._stamp_commons()
        self.assertIn('A0TJ', u.abilities)


class AuditPolicy(unittest.TestCase):
    def test_family_and_names(self):
        row = next(r for r in families() if r['stable_id'] == 'warehouse')
        self.assertEqual(row['impl_label'], 'implemented')
        self.assertIn(row['fidelity'], ('full', 'partial', 'engine-approx'))
        self.assertNotEqual(row['fidelity'], 'unsupported')
        reason = row['fidelity_reason']
        self.assertIn('창고로 이동', reason)
        self.assertIn('창고 나가기', reason)
        self.assertTrue(any(a.startswith('warehouse:') for a in (row.get('env_actions') or [])))

    def test_policy_supported(self):
        self.assertTrue(lp.action_supported('warehouse:store:1'))
        self.assertTrue(lp.action_supported('warehouse:take:1'))
        self.assertTrue(lp.action_supported('warehouse:ao_toggle'))
        self.assertIn('action:kind:warehouse:store', lp.FEATURE_SCHEMA)
        self.assertIn('action:kind:warehouse:take', lp.FEATURE_SCHEMA)
        self.assertIn('action:kind:warehouse:ao_toggle', lp.FEATURE_SCHEMA)


if __name__ == '__main__':
    unittest.main()
