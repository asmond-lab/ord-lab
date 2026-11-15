"""fuse_recipe residuals: QI quest grants, mco timeout, UBAN 변질모드.

Every expectation is pinned to `war3map-recovered.j` lines named in `ordr.fusion_quest`.
"""
import sys
import unittest

sys.path.insert(0, '.')

from ordr import fusion_quest as FQ
from ordr.fusion import ifct_rows, needs, parse_recipes, usable
from ordr.objects import UNPACK

SCRIPT = (UNPACK / 'war3map-recovered.j').read_bytes()


class FusionQuestCitations(unittest.TestCase):
    def test_every_citation_resolves_in_the_map_script(self):
        for key, value in FQ.CITATIONS.items():
            for snippet in ((value,) if isinstance(value, str) else value):
                with self.subTest(citation=key):
                    self.assertIn(snippet.encode('utf8'), SCRIPT, key)

    def test_qi_has_exactly_the_two_conditions_xwo_and_pco(self):
        self.assertIn(b'call TriggerAddCondition(QI,Condition(Lst))', SCRIPT)
        self.assertIn(b'call TriggerAddCondition(QI,Condition(Zxt))', SCRIPT)
        self.assertIn(b'set Lst=function xWo', SCRIPT)
        self.assertIn(b'set Zxt=function Pco', SCRIPT)


class IfctIsLumberOnly(unittest.TestCase):
    """Step43 correction (lane C): IFCT tk[1] is cxo (lumber), NOT Uxo (gold)."""

    def test_gold_binds_uxo_and_ifct_binds_cxo(self):
        # GOLD: `set sRF=sst` then `LoadTriggerHandle(tk,1,$474f4c44)` (:82921-:82925)
        self.assertIn(b'set sst=function Uxo', SCRIPT)
        self.assertIn(b'set sRF=sst', SCRIPT)
        # IFCT: `set sRF=Ust` then `LoadTriggerHandle(tk,1,$49464354)` (:82991-:82995)
        self.assertIn(b'set Ust=function cxo', SCRIPT)
        self.assertIn(b'set sRF=Ust', SCRIPT)
        self.assertIn(b'set Jst=function WNo', SCRIPT)
        self.assertIn(b'\nset sRF=Ust\nif not HaveSavedHandle(tk,1,$49464354) then', SCRIPT)

    def test_cxo_reads_lumber_and_uxo_reads_gold(self):
        cxo = SCRIPT[SCRIPT.index(b'function cxo takes nothing returns nothing'):]
        cxo = cxo[:cxo.index(b'endfunction')]
        self.assertIn(b'PLAYER_STATE_RESOURCE_LUMBER', cxo)
        self.assertNotIn(b'PLAYER_STATE_RESOURCE_GOLD', cxo)
        uxo = SCRIPT[SCRIPT.index(b'function Uxo takes nothing returns nothing'):]
        uxo = uxo[:uxo.index(b'endfunction')]
        self.assertIn(b'PLAYER_STATE_RESOURCE_GOLD', uxo)
        self.assertNotIn(b'PLAYER_STATE_RESOURCE_LUMBER', uxo)

    def test_ifct_contributes_no_gold_and_n_plus_lv_wood(self):
        rows = 0
        for ab, rc in parse_recipes().items():
            if not ifct_rows(rc):
                continue
            rows += 1
            gold_rows = sum(n for t, _v, n in rc['req'] if t == 'GOLD')
            _un, gold, wood = needs(rc)
            self.assertEqual(gold, gold_rows, ab)
            self.assertEqual(gold, 0, ab)
            self.assertEqual(wood, sum(n for t, _v, n in rc['req'] if t == 'WOOD') + sum(n for t, _v, n in rc['req'] if t == 'IFCT'), ab)
            self.assertEqual(needs(rc, lumber_inflation=5)[1], 0, ab)
            self.assertEqual(needs(rc, lumber_inflation=5)[2], wood + 5, ab)
        self.assertEqual(rows, 6, 'all six IF01-IF06 carry exactly one IFCT row')


class QiGrants(unittest.TestCase):
    def test_pco_pays_one_unit_only_above_point_value_100(self):
        # Pco :24491 `if GetUnitPointValue(FirstOfGroup(vI))<=$64 then return`
        self.assertEqual(FQ.pco_units(1, 100), 0)
        self.assertEqual(FQ.pco_units(1, 101), 2)
        self.assertEqual(FQ.pco_units(3, 101), 1)
        self.assertEqual(FQ.pco_units(2, 500), 0)
        self.assertEqual(FQ.pco_units(None, 500), 0)

    def test_qi_grant_uses_the_navigation_av(self):
        self.assertEqual(FQ.qi_grant('일석이조', 250)['units'], 2)
        self.assertEqual(FQ.qi_grant('특성공학', 250)['units'], 1)
        self.assertEqual(FQ.qi_grant('긴급소집', 250)['units'], 0)
        self.assertEqual(FQ.qi_grant(None, 250)['units'], 0)

    def test_ppo_retro_grant_sums_the_nine_counters(self):
        counters = {'Uv': 2, 'dp': 1, 'Dp': 1, 'tv': 0, 'sv': 3, 'Bp': 0, 'fp': 0, 'Hp': 1, 'bp': 2}
        self.assertEqual(FQ.counter_total(counters), 10)
        self.assertEqual(FQ.counter_total(4), 4)


class McoTimeout(unittest.TestCase):
    def test_no_default_before_round_24_or_when_a_navigation_exists(self):
        self.assertIsNone(FQ.mco_timeout(None, 23, True, {'Uv': 5}))
        self.assertIsNone(FQ.mco_timeout('특성공학', 24, True, {'Uv': 5}))
        self.assertIsNone(FQ.mco_timeout(None, 24, False, {'Uv': 5}))

    def test_round_24_defaults_to_ilseokije_and_pays_the_retro_counters(self):
        out = FQ.mco_timeout(None, 24, True, {'Uv': 2, 'dp': 1})
        self.assertEqual(out['navigation'], '일석이조')
        self.assertEqual(out['av'], 1)
        self.assertEqual(out['retro_units'], 3)
        self.assertTrue(out['chosen'])

    def test_after_the_default_pco_uses_av_1(self):
        out = FQ.mco_timeout(None, 24, True, {})
        self.assertEqual(FQ.qi_grant(out['navigation'], 250)['units'], 2)


class UbanBanMode(unittest.TestCase):
    def test_ban_mode_is_never_active_below_lp_4(self):
        # :5161-:5165 `if Lp<4 then set rp[N5t]=false` for all four slots
        self.assertFalse(FQ.ban_mode_active(3, True))
        self.assertTrue(FQ.ban_mode_active(4, True))
        self.assertFalse(FQ.ban_mode_active(4, False))

    def test_cit_draws_fourteen_global_bans(self):
        self.assertEqual(FQ.BAN_UNIT_TYPES, 14)
        self.assertEqual(sum(n for _pool, n in FQ.BAN_DRAW), 14)
        self.assertIn(b'call SaveBoolean(l,-1,GetUnitTypeId(GetEnumUnit()),true)', SCRIPT)

    def _uban_recipe(self):
        for ab, rc in parse_recipes().items():
            if FQ.ban_rows(rc) and usable(rc) and rc['results']:
                return ab, rc
        self.fail('no usable UBAN recipe in the map')

    def test_uban_blocks_only_the_named_unit_type(self):
        ab, rc = self._uban_recipe()
        raw, _n = FQ.ban_rows(rc)[0]
        self.assertTrue(FQ.uban_blocked(rc, {raw}))
        self.assertTrue(FQ.uban_blocked(rc, {raw, 'ZZZZ'}))
        self.assertFalse(FQ.uban_blocked(rc, {'ZZZZ'}))
        self.assertFalse(FQ.uban_blocked(rc, set()))
        self.assertFalse(FQ.recipe_available(rc, {raw}))
        self.assertTrue(FQ.recipe_available(rc, {'ZZZZ'}))

    def test_empty_ban_table_keeps_every_usable_recipe_available(self):
        for ab, rc in parse_recipes().items():
            if usable(rc):
                self.assertTrue(FQ.recipe_available(rc, set()), ab)


if __name__ == '__main__':
    unittest.main()
