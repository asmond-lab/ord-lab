"""h08C sells h0AL (특성포인트): w3u ugol 15000 usma 1 usrg 3600; Kdt(13,$6830414c,fst), fst=VMt: FOOD_USED+1.
h08C replaces h062 at graduation (Loo: tso(hoo); Vs[Uoo]=CreateUnit(...,$68303843,...))."""
import unittest

import numpy as np

import ordr.linear_policy as lp
from ordr import shop_h062 as sh
from ordr.env import EpisodeEnv


class BuyH0AL(unittest.TestCase):
    def setUp(self):
        self.env = EpisodeEnv(); self.env.reset(1000, control_mode='policy')

    def test_constants_and_citations(self):
        self.assertEqual((sh.H0AL_COST, sh.H0AL_STOCK_MAX), (15000, 1))
        u = sh._units()['h0AL']['fields']
        self.assertEqual((u['ugol'], u['usma'], u['usrg']), (15000, 1, 3600))
        self.assertIn('h0AL', [x.strip() for x in sh._units()['h08C']['fields']['useu'].split(',')])
        for c in sh.CITATIONS_H0AL + sh.CITATIONS_GRADUATION:
            self.assertTrue(c.verify(), c.snippet)

    def test_mask_requires_graduation_stock_gold(self):
        self.env.res['gold'] = 20000
        self.assertEqual(self.env.mask()['buy_h0al'], 'unavailable')
        self.env.graduated = True
        self.assertEqual(self.env.mask()['buy_h0al'], 'allowed')
        self.env.res['gold'] = 14999
        self.assertEqual(self.env.mask()['buy_h0al'], 'unavailable')

    def test_effect_trait_point_only(self):
        self.env.graduated = True; self.env.res['gold'] = 20000
        t0, n0, w0 = self.env.traits, len(self.env.army), self.env.select_wisps
        rng0 = self.env.rng.getstate()
        _o, _r, _t, info = self.env.step('buy_h0al')
        self.assertTrue(info['accepted'])
        self.assertEqual(self.env.res['gold'], 5000)
        self.assertEqual(self.env.traits, t0 + 1)
        self.assertEqual((len(self.env.army), self.env.select_wisps), (n0, w0))
        self.assertEqual(self.env.rng.getstate(), rng0)
        self.assertEqual(self.env.mask()['buy_h0al'], 'unavailable')  # usma 1, no restock in episode
        self.assertEqual([(e['gold_delta'], e['wood_delta']) for e in info['ledger'] if e['source'] == 'buy_h0al'], [(-15000, 0)])

    def test_invalid_atomic(self):
        snap = (dict(self.env.res), self.env.traits, self.env.h0al_stock, self.env.rng.getstate())
        _o, _r, _t, info = self.env.step('buy_h0al')
        self.assertFalse(info['accepted'])
        self.assertEqual((dict(self.env.res), self.env.traits, self.env.h0al_stock, self.env.rng.getstate()), snap)

    def test_policy_can_select(self):
        self.env.graduated = True; self.env.res['gold'] = 20000
        obs = self.env.observe()
        self.assertIn('buy_h0al', lp.policy_legal_actions(obs))
        w = np.zeros(len(lp.FEATURE_SCHEMA)); w[lp.FEATURE_SCHEMA.index('action:kind:buy_h0al')] = 10.0
        a, _ = lp.LinearSoftmaxPolicy(weights=w).act_argmax(obs)
        self.assertEqual(a, 'buy_h0al')


if __name__ == '__main__':
    unittest.main()
