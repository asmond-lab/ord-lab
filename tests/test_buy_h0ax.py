"""h062 sells h0AX (물품 지원): cited from w3u + recovered.j OCF handler (Kdt(13,$68304158,Wxt), Wxt=OCF)."""
import unittest

from ordr import episode as ep
from ordr import shop_h062 as sh
from ordr.env import EpisodeEnv

TO = ['h00M', 'h00A', 'h00O', 'h00C', 'h00D', 'h00I', 'h00N', 'h00E', 'h00G', 'h00J', 'h00K', 'h00L', 'h00F']


class FixedRng:
    def __init__(self, values):
        self.values = list(values)
        self.calls = []

    def randint(self, a, b):
        v = self.values.pop(0)
        self.calls.append((a, b))
        assert a <= v <= b
        return v


class BuyH0AX(unittest.TestCase):
    def setUp(self):
        self.env = EpisodeEnv()
        self.env.reset(1000)

    def test_constants_match_map(self):
        self.assertEqual((sh.H0AX_COST, sh.H0AX_STOCK_MAX, sh.H0AX_RESTOCK_S), (100, 2, 3600))
        self.assertEqual(sh.TO_UNITS, TO)
        for rule in sh.CITATIONS:
            self.assertTrue(rule.verify(), rule.snippet)
        u = sh.h0ax_fields()
        self.assertEqual((u['ugol'], u['usma'], u['usrg']), (100, 2, 3600))
        self.assertIn('h0AX', sh.h062_sells())

    def test_mask_conditions(self):
        self.env.res['gold'] = 99
        self.assertEqual(self.env.mask()['buy_h0ax'], 'unavailable')
        self.env.res['gold'] = 100
        self.assertEqual(self.env.mask()['buy_h0ax'], 'allowed')
        self.env.graduated = True
        self.assertEqual(self.env.mask()['buy_h0ax'], 'unavailable')
        self.env.graduated = False
        self.env.h0ax_stock = 0
        self.assertEqual(self.env.mask()['buy_h0ax'], 'unavailable')

    def _buy(self, rolls):
        self.env.res['gold'] = 1000
        n0, s0 = len(self.env.army), self.env.h0ax_stock
        self.env.rng = FixedRng(rolls)
        out = self.env.step('buy_h0ax')
        self.assertTrue(out[3]['accepted'])
        self.assertEqual(self.env.res['gold'], 1000 - 100 + 30)
        self.assertEqual(self.env.h0ax_stock, s0 - 1)
        self.assertEqual(len(self.env.army), n0 + 1)
        self.assertEqual(self.env.rng.values, [])
        return self.env.army[-1].raw, self.env.rng.calls, out[3]['ledger']

    def test_ship_branch(self):
        raw, calls, ledger = self._buy([10])
        self.assertEqual(raw, ep.SHIP)
        self.assertEqual(calls, [(1, 1000)])
        self.assertEqual([(e['gold_delta'], e['wood_delta']) for e in ledger if e['source'] == 'buy_h0ax'], [(-70, 0)])

    def test_uv_branch(self):
        raw, calls, _ = self._buy([11, 50, 3])
        self.assertEqual(raw, ep.UV[2])
        self.assertEqual(calls, [(1, 1000), (1, 100), (1, 9)])

    def test_to_branch(self):
        raw, calls, _ = self._buy([11, 51, 12])
        self.assertEqual(raw, TO[12])
        self.assertEqual(calls, [(1, 1000), (1, 100), (0, 12)])

    def test_invalid_is_atomic(self):
        self.env.res['gold'] = 50
        snap = (dict(self.env.res), [a.raw for a in self.env.army], self.env.h0ax_stock, self.env.rng.getstate(), self.env.r)
        out = self.env.step('buy_h0ax')
        self.assertFalse(out[3]['accepted'])
        self.assertEqual(out[3]['ledger'], [])
        self.assertEqual((dict(self.env.res), [a.raw for a in self.env.army], self.env.h0ax_stock, self.env.rng.getstate(), self.env.r), snap)

    def test_stock_exhausts_without_restock_inside_episode(self):
        self.env.res['gold'] = 10000
        self.env.step('buy_h0ax'); self.env.step('buy_h0ax')
        self.assertEqual(self.env.mask()['buy_h0ax'], 'unavailable')
        self.env.step('advance')
        self.assertEqual(self.env.h0ax_stock, 0)

    def test_provenance_lists_unknowns(self):
        p = self.env.observe() if False else sh.provenance()
        self.assertIn('initial_stock', p['assumptions'])
        self.assertIn('unit_ability_A0TJ_A07Y_effect', p['unmodeled'])


if __name__ == '__main__':
    unittest.main()
