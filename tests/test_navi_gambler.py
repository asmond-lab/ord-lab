"""Step 8: 도박광 PPo:1/PPo:2 (Cv/pv), sync UI semantics, autonomous runner budget contract, policy v9."""
import random, re, unittest
from unittest import mock
from ordr import episode as ep, navigation as nav, action_inventory as ai, linear_policy as lp, policy_driver as pd
from ordr.trait_use import _map_text
from test_wildcard_autonomy import auto_env

SRC = None
def src():
    global SRC
    if SRC is None:
        SRC = _map_text().split('\n')
    return SRC



def _oi(e, *targets):
    """Script the shared OI so consecutive Mto(1,100) calls yield the requested roll values."""
    seq = [int((t - 0.5) / 100 * 0x7FFFFFFF) for t in targets]
    e.yto_state = type('O', (), {'seed': 0, 'step': lambda self: seq.pop(0) if seq else 0})()
    return e

class FixedRng(random.Random):
    """Labelled test RNG: randint always returns a fixed value (not a learned/real roll)."""
    def __init__(self, v):
        super().__init__(0); self.v = v
    def randint(self, a, b):
        return self.v


class Citations(unittest.TestCase):
    def test_ppo_lines(self):
        L = src()
        self.assertIn('set pv[hPo]=1', L[5579]); self.assertIn('set Cv[hPo]=Cv[hPo]+1', L[5582])
        self.assertIn('$68303642,0', L[5580]); self.assertIn('$68303643,0', L[5581])
        self.assertIn('set Cv[hPo]=Cv[hPo]+2', L[5603])
        self.assertIn('set Cv[Aoo]=2', L[57271])  # Cv initial per player
        self.assertIn('if pv[GnF]==2 then', L[33803]); self.assertIn('PLAYER_STATE_RESOURCE_LUMBER)+1', L[33805])
        self.assertIn('if pv[eCF]!=2 and GetPlayerState', L[58534])  # lCF reroll lumber waiver (reroll action itself not modelled)


class Gambler(unittest.TestCase):
    def setUp(self):
        self.e = auto_env(); self.e.r = 20; self.e.res['gold'] = 10 ** 6; self.e.res['wood'] = 50

    def test_initial_counter_observed(self):
        o = auto_env().observe()
        self.assertEqual(o['rare_reroll_charges'], 2); self.assertEqual(o['pv'], 0)

    def test_casino(self):
        m = self.e.mask()
        for a in ('navi:PPo:1', 'navi:PPo:2'):
            self.assertEqual(m[a], 'allowed')
        self.assertTrue(self.e.step('navi:PPo:1')[3]['accepted'])
        o, m = self.e.observe(), self.e.mask()
        self.assertEqual((o['pv'], o['rare_reroll_charges'], o['navigation']), (1, 3, '카지노'))
        for a in ('gamble', 'gamble_h06B', 'gamble_h06C'):  # synonym entrypoints share the lock
            self.assertEqual(m[a], 'unavailable', a)
        self.assertEqual(m['gamble_h06D'], 'allowed')
        for a in ('navi:PPo:1', 'navi:PPo:2', 'navi:UPo:2', 'navi:UPo:3'):
            self.assertEqual(m[a], 'unavailable')
            st = self.e.rng.getstate(); self.assertFalse(self.e.step(a)[3]['accepted']); self.assertEqual(st, self.e.rng.getstate())
        self.assertEqual(self.e.observe()['rare_reroll_charges'], 3)

    def test_casino_h06d_distribution_pv_passed(self):
        self.e.step('navi:PPo:1')
        with mock.patch.object(ep, 'highunit_gamble_branch_mto', wraps=ep.highunit_gamble_branch_mto) as h:
            self.e.step('gamble_h06D')
        self.assertEqual(h.call_args.kwargs.get('pv'), 1)
        self.assertIsNone(ep.highunit_gamble(FixedRng(1), 1))      # 30% fail branch unchanged
        self.assertNotEqual(ep.highunit_gamble(FixedRng(31), 1), 'h05X')  # pv==1 skips the 4% h05X roll

    def test_risk_hedge_fail_lumber(self):
        self.e.step('navi:PPo:2')
        self.assertEqual((self.e.observe()['pv'], self.e.observe()['rare_reroll_charges']), (2, 4))
        _oi(self.e, 1); w0, n0 = self.e.res['wood'], len(self.e.army)
        self.e.step('gamble_h06D')
        self.assertEqual(self.e.res['wood'] - w0, -ep.HIGHU_WOOD + 1)  # YnF fail + pv==2: +1 lumber
        self.assertEqual(len(self.e.army), n0 + 1)  # step41: extra h06G token unit (:33805); no combat DPS

    def test_no_bonus_without_pv2(self):
        self.e.rng = FixedRng(1); w0 = self.e.res['wood']; self.e.step('gamble_h06D')
        self.assertEqual(self.e.res['wood'] - w0, -ep.HIGHU_WOOD)

    def test_round_gate_and_legacy_block(self):
        e = auto_env(); e.r = 19
        st = e.rng.getstate(); self.assertFalse(e.step('navi:PPo:2')[3]['accepted'])
        self.assertEqual((e.rng.getstate(), e.observe()['rare_reroll_charges'], e.observe()['pv']), (st, 2, 0))
        self.e.wildcards = 3
        self.assertEqual(self.e.mask()['navi:PPo:1'], 'unavailable')

    def test_navigation_stays_available_mid_round(self):
        e = auto_env(mode='event'); e.r = 20; e.res['gold'] = 10 ** 6
        e.step('advance')
        if e._rc is not None:
            # No source handler gates a navigation pick on the round phase, so the mask keeps reporting it.
            self.assertEqual(e.mask().get('navi:PPo:1'), 'allowed')
            self.assertTrue(e.step('navi:PPo:1')[3]['accepted'])

    def test_catalog(self):
        c = nav.coverage()
        self.assertEqual(c['implemented'], ['navi:UPo:2', 'navi:UPo:3', 'navi:random'])
        self.assertEqual(c['partial'], ['navi:UPo:1', 'navi:gPo:1', 'navi:gPo:2', 'navi:gPo:3', 'navi:PPo:1', 'navi:PPo:2', 'navi:PPo:3', 'navi:CPo:1', 'navi:CPo:2', 'navi:CPo:3'])  # gPo partial (step 21), CPo partial (step 22)  # UPo:1 partial (step 18), PPo:3 partial (step 20)
        for a in c['partial']:
            self.assertIn('not modelled', c['partial_missing'][a])


class SyncSemantics(unittest.TestCase):
    def test_every_entry_classified_with_evidence(self):
        reg = ai.sync_registry(_map_text())
        self.assertEqual(len(reg), 29)
        L = src()
        for x in reg:
            self.assertIn(x['category'], ai.SYNC_CATEGORIES)
            self.assertFalse(x['effect_verified'])
            if x['function']:
                self.assertTrue(L[x['function_line'] - 1].startswith(f"function {x['function']} takes"), x)
        cnt = {}
        for x in reg:
            cnt[x['category']] = cnt.get(x['category'], 0) + 1
        self.assertEqual(cnt, {'game_choice_navigation': 5, 'game_choice': 1, 'item_purchase': 2, 'settings': 4, 'pure_ui': 4, 'unknown': 13})

    def test_param_specs(self):
        by = {x['prefix']: x for x in ai.sync_registry(_map_text())}
        self.assertIn('S2I', by['QUST_INDX']['param'])
        self.assertIn('0..2', by['QUST_INDX']['param'])
        self.assertIn('Hbt', by['UIPD_CBCL']['param'])


class RunnerBudget(unittest.TestCase):
    class Seq:
        """Fixed test action sequence (label: scripted, not learned)."""
        def __init__(self, seq):
            self.seq = list(seq)
        def act_argmax(self, obs):
            return (self.seq.pop(0) if self.seq else 'noop'), 0

    def test_truncation_is_not_loss_and_time_contract(self):
        t = pd.play_autonomous(auto_env(1000), policy=self.Seq(['advance', 'advance']), max_steps=5)
        self.assertTrue(t['truncated']); self.assertEqual(t['truncation_reason'], 'max_steps')
        self.assertFalse(t['terminated']); self.assertIsNone(t['outcome'])
        self.assertEqual(t['round_end'] - t['round_start'], 2)  # only advance moves physics time
        self.assertEqual(t['advances'], 2)
        self.assertEqual(sum(s['reward'] for s in t['steps'][2:]), 0)  # no idle penalty injected


class PolicyV9(unittest.TestCase):
    def test_schema_and_migration(self):
        self.assertGreaterEqual(lp.SCHEMA_VERSION, 9)  # v10 appends REROLL_FEATURES (test_rare_reroll)
        self.assertEqual(lp.FEATURE_SCHEMA_V8, lp.FEATURE_SCHEMA_V7 + list(lp.WILDCARD_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V9, lp.FEATURE_SCHEMA_V8 + list(lp.GAMBLER_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V9)], lp.FEATURE_SCHEMA_V9)
        for a in ('navi:PPo:1', 'navi:PPo:2'):
            self.assertTrue(lp.action_supported(a))
        import json, os, tempfile
        o = auto_env().observe()
        w8 = [((i * 7) % 5 - 2) / 10 for i in range(len(lp.FEATURE_SCHEMA_V8))]
        p = os.path.join(tempfile.mkdtemp(), 'v8.json')
        json.dump({'feature_schema': lp.FEATURE_SCHEMA_V8, 'weights': w8}, open(p, 'w'))
        with self.assertRaises(ValueError):
            lp.LinearSoftmaxPolicy.load(p)
        m = lp.LinearSoftmaxPolicy.load(p, migrate=True)
        for a in ('noop', 'advance'):
            v = m.feature_vector(o, a)
            self.assertAlmostEqual(sum(x * y for x, y in zip(w8, v[:len(w8)])), sum(x * y for x, y in zip(m.weights, v)))
        bad = [n for n in lp.GAMBLER_FEATURES if re.search('gain|dps|plan|rng|uid', n, re.I)]
        self.assertEqual(bad, [])


if __name__ == '__main__':
    unittest.main()
