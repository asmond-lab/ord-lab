"""IFCT (증가형 목재) requirement: lumber only, with a per-player inflation counter (Step33).

Source (war3map-recovered.j):
  :82991-:82995  tk[1] IFCT = Ust, :80544 `set Ust=function cxo`
  :82996-:83000  tk[2] IFCT = Jst, :80545 `set Jst=function WNo`
  :38611-:38619  cxo: hxo = wj + Lv[p] - LUMBER; if hxo>0 then "목재 부족!", yj=1   (check, no gold)
  :32092-:32097  WNo: LUMBER -= (wj + Lv[p]); Lv[p] = Lv[p] + Pv[p]                (spend + inflate)
  :57282         set Pv[Aoo]=5
  Lv is written nowhere else, so it starts at the integer-array default 0.
"""
import unittest
from pathlib import Path

J = Path(__file__).resolve().parents[1] / 'waves/ordr-2331-rules/unpack/war3map-recovered.j'


class IfctSourceText(unittest.TestCase):
    def setUp(self):
        self.lines = J.read_text(encoding='utf-8', errors='replace').split('\n')

    def test_cited_lines(self):
        L = self.lines
        self.assertEqual(L[38611 - 1].strip(), 'function cxo takes nothing returns nothing')
        self.assertIn('set hxo=hxo+Lv[ixo]-GetPlayerState(Jxo,PLAYER_STATE_RESOURCE_LUMBER)', L[38615 - 1])
        self.assertEqual(L[32092 - 1].strip(), 'function WNo takes nothing returns nothing')
        self.assertIn('PLAYER_STATE_RESOURCE_LUMBER)-(xNo+Lv[NNo])', L[32096 - 1])
        self.assertEqual(L[32097 - 1].strip(), 'set Lv[NNo]=Lv[NNo]+Pv[NNo]')
        self.assertEqual(L[57282 - 1].strip(), 'set Pv[Aoo]=5')
        self.assertEqual(L[80544 - 1].strip(), 'set Ust=function cxo')
        self.assertEqual(L[80545 - 1].strip(), 'set Jst=function WNo')
        self.assertEqual(L[82991 - 1].strip(), 'set sRF=Ust')
        self.assertIn('LoadTriggerHandle(tk,1,$49464354)', L[82995 - 1])
        self.assertEqual(L[82996 - 1].strip(), 'set sRF=Jst')
        self.assertIn('LoadTriggerHandle(tk,2,$49464354)', L[83000 - 1])
        self.assertFalse(any('GOLD' in L[i] for i in range(38611 - 1, 38621)), 'cxo never reads gold')

    def test_lv_written_only_by_wno(self):
        import re
        writes = [i + 1 for i, l in enumerate(self.lines) if re.search(r'\bset Lv\[', l)]
        self.assertEqual(writes, [32097])


class IfctModel(unittest.TestCase):
    def test_needs_has_no_gold_and_inflates_lumber(self):
        from ordr.fusion import IFCT_LV_STEP, needs, parse_recipes
        rc = parse_recipes()['IF01']
        self.assertEqual(IFCT_LV_STEP, 5)
        _u, g, w = needs(rc)
        self.assertEqual((g, w), (0, 3))
        self.assertEqual(needs(rc, lumber_inflation=10)[1:], (0, 13))

    def test_apply_steps_spends_and_advances_lv(self):
        from ordr import episode as ep
        step = next(s for s in ep.recipes() if s[0] == 'IF01')
        self.assertEqual((step[2], step[3]), (0, 3))
        res = {'gold': 0, 'wood': 100, 'chct': 2}
        army = [ep.make_attacker(k) for k, n in step[1].items() for _ in range(n)] * 3
        self.assertTrue(ep.can_pay(res, [step, step]))
        self.assertEqual(ep.apply_steps(army, res, [step]), 1)
        self.assertEqual((res['wood'], res['ifct_lv']), (97, 5))
        self.assertEqual(ep.wood_cost('IF01', step[3], res), 8)
        self.assertEqual(ep.apply_steps(army, res, [step]), 1)
        self.assertEqual((res['wood'], res['ifct_lv']), (89, 10))
        res['wood'] = 12  # 3 + 10 = 13 needed now (cxo :38615)
        self.assertFalse(ep.can_pay(res, [step]))
        self.assertEqual(ep.apply_steps(army, res, [step]), 0)
        self.assertEqual(ep.fuse_one(army, res, 'IF01'), 0)
        res['wood'] = 13
        self.assertEqual(ep.fuse_one(army, res, 'IF01'), 1)
        self.assertEqual((res['wood'], res['ifct_lv']), (0, 15))

    def test_non_ifct_recipe_unaffected(self):
        from ordr import episode as ep
        other = next(s for s in ep.recipes() if s[0] not in ep.recipe_ifct_rows())
        self.assertEqual(ep.wood_cost(other[0], other[3], {'ifct_lv': 50}), other[3])


if __name__ == '__main__':
    unittest.main()
