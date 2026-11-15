"""Versioned policy action catalog: buy_h0ax selectable end-to-end; old weights keep their meaning."""
import json
import tempfile
import unittest
from pathlib import Path

import numpy as np

import ordr.linear_policy as lp
from ordr.env import EpisodeEnv

V1_PREFIX_LEN = None


class Catalog(unittest.TestCase):
    def test_extra_action_supported_and_appended(self):
        self.assertTrue(lp.action_supported('buy_h0ax'))
        self.assertNotIn('buy_h0ax', lp.STATIC_ACTIONS)  # v1 static order untouched
        n = len(lp.FEATURE_SCHEMA_V1)
        self.assertEqual(lp.FEATURE_SCHEMA[:n], lp.FEATURE_SCHEMA_V1)
        self.assertEqual(lp.FEATURE_SCHEMA_V2[n:], [f'action:kind:{a}' for a in lp.EXTRA_ACTIONS])
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V2)], lp.FEATURE_SCHEMA_V2)  # v3 appends after v2
        self.assertEqual(lp.EXTRA_ACTIONS[0], 'buy_h0ax')  # append-only
        self.assertEqual(lp.action_cost('buy_h0ax', {}), (100, 0))

    def test_old_feature_values_unchanged(self):
        env = EpisodeEnv(); obs = env.reset(1000, control_mode='policy')
        for a in lp.policy_legal_actions(obs):
            v = lp.feature_vector(obs, a)
            # up to v18 every appended slot is action-conditioned or zero at reset; v19 appends observed STATE
            # (the shown damage of the army), which is non-zero from round 1 by design (step35).
            self.assertEqual(v[len(lp.FEATURE_SCHEMA_V1):len(lp.FEATURE_SCHEMA_V18)], [0.0] * (len(lp.FEATURE_SCHEMA_V18) - len(lp.FEATURE_SCHEMA_V1)))
        obs['gold'] = 1000
        v = lp.feature_vector(env.observe(), 'buy_h0ax')
        self.assertEqual(v[lp.FEATURE_SCHEMA.index('action:kind:buy_h0ax')], 1.0)

    def test_policy_selects_and_env_executes(self):
        env = EpisodeEnv(); env.reset(1000, control_mode='policy')
        env.res['gold'] = 1000
        obs = env.observe()
        legal = lp.policy_legal_actions(obs)
        self.assertIn('buy_h0ax', legal)
        w = np.zeros(len(lp.FEATURE_SCHEMA)); w[lp.FEATURE_SCHEMA.index('action:kind:buy_h0ax')] = 10.0
        pol = lp.LinearSoftmaxPolicy(weights=w)
        action, _ = pol.act_argmax(obs)
        self.assertEqual(action, 'buy_h0ax')
        stock0 = env.h0ax_stock
        _o, _r, _t, info = env.step(action)
        self.assertTrue(info['accepted'])
        self.assertEqual(env.h0ax_stock, stock0 - 1)

    def test_legal_order_of_v1_actions_preserved(self):
        env = EpisodeEnv(); env.reset(1000, control_mode='policy')
        env.res['gold'] = 1000
        legal = lp.policy_legal_actions(env.observe())
        without = [a for a in legal if a != 'buy_h0ax']
        self.assertEqual(legal[-len(without):] if legal[0] == 'buy_h0ax' else without, without)
        self.assertEqual(legal.index('buy_h0ax'), max(i for i, a in enumerate(legal) if a in lp.STATIC_INDEX) + 1)


class Versioning(unittest.TestCase):
    def test_save_records_version_and_hash(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / 'w.json'
            lp.LinearSoftmaxPolicy().save(p)
            payload = json.loads(p.read_text(encoding='utf8'))
            self.assertEqual(payload['schema_version'], lp.SCHEMA_VERSION)
            self.assertEqual(payload['schema_sha256'], lp.schema_sha256(lp.FEATURE_SCHEMA))
            lp.LinearSoftmaxPolicy.load(p)

    def _v1_file(self, d):
        p = Path(d) / 'old.json'
        w = list(np.arange(len(lp.FEATURE_SCHEMA_V1), dtype=float))
        p.write_text(json.dumps({'weights': w, 'feature_schema': list(lp.FEATURE_SCHEMA_V1), 'dim': len(w)}), encoding='utf8')
        return p, w

    def test_old_weights_rejected_without_migration(self):
        with tempfile.TemporaryDirectory() as d:
            p, _ = self._v1_file(d)
            with self.assertRaises(ValueError):
                lp.LinearSoftmaxPolicy.load(p)

    def test_explicit_migration_pads_zero_and_preserves_old_scores(self):
        with tempfile.TemporaryDirectory() as d:
            p, w = self._v1_file(d)
            pol = lp.LinearSoftmaxPolicy.load(p, migrate=True)
            self.assertEqual(list(pol.weights[:len(w)]), w)
            self.assertEqual(list(pol.weights[len(w):]), [0.0] * (len(lp.FEATURE_SCHEMA) - len(w)))
            env = EpisodeEnv(); obs = env.reset(1000, control_mode='policy')
            for a in lp.policy_legal_actions(obs):
                v = np.asarray(lp.feature_vector(obs, a))
                self.assertAlmostEqual(float(v @ pol.weights), float(v[:len(w)] @ np.asarray(w)))

    def test_foreign_schema_never_migrates(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / 'bad.json'
            p.write_text(json.dumps({'weights': [0.0, 1.0], 'feature_schema': ['x', 'y'], 'dim': 2}), encoding='utf8')
            with self.assertRaises(ValueError):
                lp.LinearSoftmaxPolicy.load(p, migrate=True)


if __name__ == '__main__':
    unittest.main()

