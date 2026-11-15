# -*- coding: utf-8 -*-
"""Step38 item 5: exchange A0BV (유니크 아이템 발굴) / A0MA (랜덤유닛) from map source.

A0BV kco :56989-:57006 — cost 6 콤푸, DAo(p,1,1) Jv unique dig stack, one-time SetPlayerAbilityAvailable false.
A0MA sco :69835-:69862 — cost 20 콤푸, wv[Mto(0,13)] + A0YZ + holdposition, plus h06G 행운의 토큰;
  only available when dx (이세계): PPo :5625 disables A0MA, :5635-:5637 enables if dx.

In-game names (war3map.w3a):
  A0BV anam=환전소_유니크아이템발굴 tip=유니크 아이템 발굴
  A0MA anam=환전소_랜덤유닛 tip=랜덤유닛
"""
from __future__ import annotations

import unittest

from ordr import episode as ep
from ordr import helper_kc as KCH
from ordr import linear_policy as lp
from ordr import navigation as nav
from ordr.action_audit import families
from ordr.env import EpisodeEnv
from ordr.episode import Difficulty
from ordr.trait_use import _map_text
from test_shared_oi import FixedRoll, TestArithmeticRoll
from test_wildcard_autonomy import HELD, auto_env

L = _map_text().split('\n')


def ex_env(kompu=0, isekai=False):
    if not isekai:
        e = auto_env()
        e.r = 20
        assert e.step('navi:PPo:3')[3]['accepted']
        e.kompu = kompu
        return e
    e = EpisodeEnv()
    e.reset(1000, Difficulty.HELL, mode='isekai', config=HELD, control_mode='policy',
            profile='autonomous', step_mode='round', roll_state=TestArithmeticRoll(1000))
    e.r = 20
    assert e.step('navi:PPo:3')[3]['accepted']
    e.kompu = kompu
    return e


def snap(e):
    return (e.rng.getstate(), dict(e.res), e.kompu, e.select_wisps, len(e.army),
            e.dig_stack, e.unique_dig_stack, frozenset(e.exchange_used))


class MapCitations(unittest.TestCase):
    def test_handlers_and_names(self):
        self.assertIn('function kco takes nothing returns nothing', L[56988])
        self.assertIn('GetItemCharges(Yp[jco])<6', L[56992])
        self.assertIn('DAo(Oco,1,1)', L[57000])
        self.assertIn('$41304256,false', L[57001])
        self.assertIn('유니크 아이템 발굴 1 스택', L[57002])
        self.assertIn('function sco takes nothing returns nothing', L[69834])
        self.assertIn('GetItemCharges(Yp[oco])<20', L[69841])
        self.assertIn('wv[Mto(0,13)]', L[69850])
        self.assertIn('$4130595a', L[69853])  # A0YZ
        self.assertIn('$68303647', L[69856])  # h06G
        self.assertIn('Kdt(12,$41304256,Kxt)', L[83327])
        self.assertIn('Kdt(12,$41304d41,bxt)', L[83328])
        self.assertIn('$41304d41,false', L[5624])
        self.assertIn('if dx then', L[5634])
        self.assertIn('$41304d41,true', L[5636])

    def test_w3a_tooltips(self):
        from ordr.data_skills import read_w3a
        w = read_w3a()
        bv, ma = w['A0BV'][1], w['A0MA'][1]
        self.assertEqual(bv[('anam', 0)], '환전소_유니크아이템발굴')
        self.assertIn('유니크 아이템 발굴', bv[('atp1', 1)])
        self.assertIn('6 콤푸', bv[('aub1', 1)])
        self.assertIn('한번만 구매', bv[('aub1', 1)])
        self.assertEqual(ma[('anam', 0)], '환전소_랜덤유닛')
        self.assertIn('랜덤유닛', ma[('atp1', 1)])
        self.assertIn('20 콤푸', ma[('aub1', 1)])
        self.assertIn('행운의 토큰', ma[('aub1', 1)])


class A0BV(unittest.TestCase):
    def test_insufficient_and_mask(self):
        e = ex_env(5); s = snap(e)
        self.assertEqual(e.mask()['exchange:A0BV'], 'unavailable')
        self.assertFalse(e.step('exchange:A0BV')[3]['accepted'])
        self.assertEqual(snap(e), s)
        e.kompu = 6
        self.assertEqual(e.mask()['exchange:A0BV'], 'allowed')

    def test_spend_stack_one_time_overflow(self):
        e = ex_env(12); u0 = e.unique_dig_stack
        self.assertTrue(e.step('exchange:A0BV')[3]['accepted'])
        self.assertEqual((e.kompu, e.unique_dig_stack), (6, u0 + 1))
        self.assertIn('A0BV', e.exchange_used)
        self.assertEqual(e.mask()['exchange:A0BV'], 'unavailable')
        self.assertFalse(e.step('exchange:A0BV')[3]['accepted'])
        # overflow: DAo :5463 Jv+n>10 -> no stack change, charges already spent (like A0JR)
        e = ex_env(6); e.unique_dig_stack = 10
        self.assertTrue(e.step('exchange:A0BV')[3]['accepted'])
        self.assertEqual((e.kompu, e.unique_dig_stack), (0, 10))

    def test_dao_unique_helper(self):
        self.assertEqual(KCH.dao_unique(9, 1), 10)
        self.assertEqual(KCH.dao_unique(10, 1), 10)


class A0MA(unittest.TestCase):
    def test_disabled_without_isekai(self):
        e = ex_env(99, isekai=False); s = snap(e)
        self.assertNotEqual(e.mask().get('exchange:A0MA'), 'allowed')
        self.assertFalse(e.step('exchange:A0MA')[3]['accepted'])
        self.assertEqual(snap(e), s)

    def test_insufficient_on_isekai(self):
        e = ex_env(19, isekai=True); s = snap(e)
        self.assertEqual(e.mask()['exchange:A0MA'], 'unavailable')
        self.assertFalse(e.step('exchange:A0MA')[3]['accepted'])
        self.assertEqual(snap(e), s)
        e.kompu = 20
        self.assertEqual(e.mask()['exchange:A0MA'], 'allowed')

    def test_grants_wv_with_A0YZ_and_h06G(self):
        pool = ep.h0aw_pool()
        self.assertEqual(len(pool), 14)
        e = ex_env(20, isekai=True)
        e.yto_state = FixedRoll(3, 0, 13)  # Mto(0,13) -> index 3
        ids = {a.uid for a in e.army}
        self.assertTrue(e.step('exchange:A0MA')[3]['accepted'])
        self.assertEqual(e.kompu, 0)
        new = [a for a in e.army if a.uid not in ids]
        self.assertEqual(len(new), 2)
        raws = sorted(a.raw for a in new)
        self.assertIn('h06G', raws)
        wv = [a for a in new if a.raw != 'h06G'][0]
        self.assertEqual(wv.raw, pool[3])
        self.assertIn('A0YZ', wv.abilities)
        # not one-time
        e.kompu = 20
        self.assertEqual(e.mask()['exchange:A0MA'], 'allowed')


class AuditPolicy(unittest.TestCase):
    def test_families_engine_approx_like_siblings(self):
        fs = {r['stable_id']: r for r in families()}
        for ab in ('A0BV', 'A0MA'):
            row = fs[f'exchange:{ab}']
            self.assertEqual(row['impl_label'], 'implemented', ab)
            self.assertEqual(row['fidelity'], 'engine-approx', ab)
            self.assertIn(f'exchange:{ab}', row['env_actions'])
            tip = '유니크 아이템 발굴' if ab == 'A0BV' else '랜덤유닛'
            self.assertIn(tip, row['fidelity_reason'], ab)

    def test_policy_supported_and_schema(self):
        self.assertTrue(lp.action_supported('exchange:A0BV'))
        self.assertTrue(lp.action_supported('exchange:A0MA'))
        self.assertEqual(lp.SCHEMA_VERSION, 28)
        schema = list(lp.FEATURE_SCHEMA)
        self.assertIn('action:kind:exchange:A0BV', schema)
        self.assertIn('action:kind:exchange:A0MA', schema)
        # append-only: prior exchange kinds still present
        for a in ('A0CI', 'A0EZ', 'A0DB', 'A0IY', 'A0JR'):
            self.assertIn(f'action:kind:exchange:{a}', schema)

    def test_navi_ppo3_residual_cleared(self):
        row = next(r for r in nav.CHOICES if r[0] == 'navi:PPo:3')
        self.assertEqual(row[4], 'partial')
        modelled, _, residual = row[5].partition('not modelled:')
        self.assertIn('유니크 아이템 발굴', modelled)
        self.assertIn('랜덤유닛', modelled)
        self.assertNotIn('A0BV', residual)
        self.assertNotIn('A0MA', residual)
        self.assertIn('dx', residual)  # isekai stock branch / I009 still residual


if __name__ == '__main__':
    unittest.main()
