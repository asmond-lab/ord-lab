"""Step 18: UPo:1 honest partial label + policy v12 (append-only) so a learned weight can choose navi:UPo:1.
Written BEFORE the implementation (RED first)."""
import json, os, tempfile, unittest
from ordr import navigation as nav, linear_policy as lp, fusion_counters as FC
from test_wildcard_autonomy import auto_env


class Label(unittest.TestCase):
    def test_upo1_partial_not_implemented(self):
        self.assertNotIn('navi:UPo:1', nav.implemented()); self.assertIn('navi:UPo:1', nav.partial())
        note = next(c for c in nav.CHOICES if c[0] == 'navi:UPo:1')[5]
        for k in ('xnF/pnF', 'hero', 'compat', 'mco'):
            self.assertIn(k, note)

    def test_counter_contract_metadata(self):
        c = auto_env().observe()['fusion_counter_contract']
        self.assertEqual(c['counted_paths'], ['policy fuse:<ability> (env._fuse_recipe)'])
        self.assertIn('not counted', c['compat_auto_fuse'])
        self.assertIn('source-traced', c['dynamic_abilities'])  # step 19: xnF/pnF traced (no ability writes)
        self.assertIn('IsUnitType', c['hero_test'])   # source-backed since the uppercase shortcut was refuted

    def test_fc_unknown_paths_listed(self):
        self.assertIn('no ability change', FC.QI_SOURCE['xnF_pnF'])  # step 19: resolved from source
        self.assertTrue(any('engine-synchronous' in u for u in FC.UNSUPPORTED))


class Policy(unittest.TestCase):
    def obs20(self):
        e = auto_env(); e.r = 20; return e, e.observe()

    def test_schema_append_only(self):
        self.assertEqual(lp.SCHEMA_VERSION, 28)  # step36 v20: designer thresholds deprecated + raw cap/fuses appended  # step35 v19: DPS slots deprecated + shown damage appended  # step 26 QUEST_SLOT_FEATURES (v18)  # step 25 QUEST_SWAP_FEATURES (v17)  # step 24 RECYCLE_FEATURES appended (v16)  # step 20 PPO3 (v13), 21 GPO (v14), 22 CPO (v15) appended after v12
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V11)], lp.FEATURE_SCHEMA_V11)
        self.assertEqual(lp.FEATURE_SCHEMA_V12[len(lp.FEATURE_SCHEMA_V11):], list(lp.UPO1_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V12)], lp.FEATURE_SCHEMA_V12)
        self.assertEqual(lp.UPO1_FEATURES, ('action:kind:navi:UPo:1', 'obs:fusion_counter_total', 'obs:navi_iseogi'))

    def test_supported_and_distinct(self):
        e, o = self.obs20()
        self.assertTrue(lp.action_supported('navi:UPo:1')); self.assertIn('navi:UPo:1', lp.policy_legal_actions(o))
        v1, v2, v3 = (lp.feature_vector(o, a) for a in ('navi:UPo:1', 'navi:UPo:2', 'navi:UPo:3'))
        self.assertNotEqual(v1, v2); self.assertNotEqual(v1, v3)
        self.assertEqual(v1[lp.FEATURE_SCHEMA.index('action:kind:navi:UPo:1')], 1.0)
        self.assertEqual(v3[lp.FEATURE_SCHEMA.index('action:kind:navi:UPo:1')], 0.0)

    def test_observed_counter_and_flag(self):
        e, o = self.obs20(); e.fusion_counters['fp'] = 4; e.navigation = '일석이조'   # TEST FIXTURE state
        o = e.observe(); v = lp.feature_vector(o, 'noop')
        self.assertAlmostEqual(v[lp.FEATURE_SCHEMA.index('obs:fusion_counter_total')], 0.4)
        self.assertEqual(v[lp.FEATURE_SCHEMA.index('obs:navi_iseogi')], 1.0)

    def test_weight_argmax_picks_upo1(self):
        e, o = self.obs20(); w = [0.0] * len(lp.FEATURE_SCHEMA); w[lp.FEATURE_SCHEMA.index('action:kind:navi:UPo:1')] = 5.0
        pol = lp.LinearSoftmaxPolicy(weights=w); a = pol.act_argmax(o)[0]   # act_argmax returns (action, info)
        self.assertEqual(a, 'navi:UPo:1')
        st = e.rng.getstate(); info = e.step(a)[3]
        self.assertTrue(info['accepted']); self.assertEqual(info['selected'] if 'selected' in info else a, a)

    def test_v11_migrate_exact_scores(self):
        import random
        rng = random.Random(7); w11 = [rng.uniform(-1, 1) for _ in lp.FEATURE_SCHEMA_V11]
        p = os.path.join(tempfile.mkdtemp(), 'w.json')
        with open(p, 'w') as fh:
            json.dump({'feature_schema': lp.FEATURE_SCHEMA_V11, 'weights': w11}, fh)
        with self.assertRaises(ValueError):
            lp.LinearSoftmaxPolicy.load(p)
        pol = lp.LinearSoftmaxPolicy.load(p, migrate=True)
        e, o = self.obs20()
        for a in lp.policy_legal_actions(o):
            if a == 'navi:UPo:1':
                continue
            v = lp.feature_vector(o, a)
            old = sum(x * y for x, y in zip(w11, v[:len(w11)]))
            self.assertAlmostEqual(sum(x * y for x, y in zip(pol.weights, v)), old, 12)


if __name__ == '__main__':
    unittest.main()
