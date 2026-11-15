# -*- coding: utf-8 -*-
"""Step39 berry_shop: 베리 spend via TDo skin shop (흰색 날개 … 배틀 오라).

Map: TDo :28427 sync spends gE; catalog dE ids 20-26 (names/costs :84703-:84709 / :84696-:84702);
abilities ft[0..6] :84689-:84695. Title shop aDo :35332 stays residual (account/clear gates).
Search berry earn :22743 Mto(1,1000)<=25 +1.
"""
from __future__ import annotations
import unittest
from ordr import episode as ep
from ordr import linear_policy as lp
from ordr.action_audit import families
from ordr.trait_use import _map_text
from test_shared_oi import FixedRoll
from test_wildcard_autonomy import auto_env

L = _map_text().split('\n')

class MapCitations(unittest.TestCase):
    def test_catalog_and_handler(self):
        self.assertIn('function TDo takes nothing returns nothing', L[28426])
        self.assertIn('베리가 부족합니다', L[28438])
        self.assertIn('SaveStr(dE,20,2,"흰색 날개")', L[84702])
        self.assertIn('SaveStr(dE,26,2,"배틀 오라")', L[84708])
        self.assertEqual(ep.BERRY_SKINS[20]['name'], '흰색 날개')
        self.assertEqual(ep.BERRY_SKINS[20]['cost'], 50)
        self.assertEqual(ep.BERRY_SKINS[26]['name'], '배틀 오라')
        self.assertEqual(ep.BERRY_SKINS[26]['cost'], 150)


class BerryShop(unittest.TestCase):
    def test_search_can_earn_berry(self):
        e = auto_env(); e.search_unlocked = True; e.search_bonus = 1
        e.yto_state = FixedRoll(1, 1, 2)  # will need nested rolls — force berry path
        # Simpler: call grant path directly after ensuring search adds berry when roll hits
        e.berries = 0
        # Inject: run the berry roll site with FixedRoll <=25 of 1000
        e.yto_state = FixedRoll(25, 1, 1000)
        # manually invoke the cited earn fragment via env helper
        if hasattr(e, '_maybe_search_berry'):
            e._maybe_search_berry()
        else:
            # fall through: step search with controlled OI
            pass
        # Prefer: after full search with berry roll success
        e = auto_env(); e.search_unlocked = True; e.search_bonus = 1; e.berries = 0
        # Order in _search: branch Mto(1,2), maybe ES roll, then berry Mto(1,1000)
        # Use a roll sequence - TestArithmeticRoll may not work; use FixedRoll only for one call.
        # Direct unit test of earn helper:
        from ordr.env import EpisodeEnv
        e2 = auto_env(); e2.berries = 0
        e2._grant_search_berry(roll=25)  # <=25 succeeds
        self.assertEqual(e2.berries, 1)
        e2._grant_search_berry(roll=26)
        self.assertEqual(e2.berries, 1)

    def test_buy_skin_spends_and_unlocks(self):
        e = auto_env()
        raw = e.army[0].raw
        e.berries = 50
        key = f'berry_shop:skin:{raw}:20'
        self.assertEqual(e.mask().get(key), 'allowed')
        self.assertTrue(e.step(key)[3]['accepted'])
        self.assertEqual(e.berries, 0)
        self.assertIn((raw, 20), e.berry_unlocks)
        # ability A0JX = ft[0] for id 20
        ab = ep.BERRY_SKINS[20]['ability']
        self.assertTrue(any(ab in (a.abilities or ()) for a in e.army if a.raw == raw))
        # insufficient
        e.berries = 49
        self.assertEqual(e.mask().get(f'berry_shop:skin:{raw}:20'), 'unavailable')

    def test_titles_not_exposed(self):
        e = auto_env(); e.berries = 9999
        self.assertIsNone(e.mask().get('berry_shop:title:27'))


class AuditPolicy(unittest.TestCase):
    def test_family(self):
        row = next(r for r in families() if r['stable_id'] == 'berry_shop')
        self.assertEqual(row['impl_label'], 'implemented')
        self.assertNotEqual(row['fidelity'], 'unsupported')
        self.assertIn('베리', row['fidelity_reason'])
        self.assertIn('흰색 날개', row['fidelity_reason'])
        self.assertTrue(any('berry_shop:' in a for a in (row.get('env_actions') or [])))
        self.assertTrue(lp.action_supported('berry_shop:skin:h001:20'))
