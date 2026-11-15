"""Step36 (B): linear_policy v20 carries no designer-tuned thresholds; raw observed quantities only."""
import json
import tempfile
import unittest
from pathlib import Path

from ordr import linear_policy as lp
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty, STARTING_DEATHS, unit_count_limit


def obs_at(**kw):
    env = EpisodeEnv()
    env.reset(2000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy', profile='autonomous')
    o = env.observe()
    o.update(kw)
    return o


class V20(unittest.TestCase):
    def test_schema_append_only(self):
        self.assertEqual(lp.SCHEMA_VERSION, 28)
        self.assertEqual(lp.FEATURE_SCHEMA_V20, lp.FEATURE_SCHEMA_V19 + list(lp.RAW_V20_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V20)], lp.FEATURE_SCHEMA_V20)
        for name in lp.DEPRECATED_V20_SLOTS:
            self.assertIn(name, lp.FEATURE_SCHEMA_V19)

    def test_deprecated_slots_are_zero_everywhere(self):
        for kw in ({}, {'round': 45, 'line_count': 95, 'army_size': 1}, {'round': 60, 'fuses_this_round': 9}):
            o = obs_at(**kw)
            for a in lp.policy_legal_actions(o):
                v = lp.feature_vector(o, a)
                self.assertEqual(len(v), len(lp.FEATURE_SCHEMA))
                for name in lp.DEPRECATED_V20_SLOTS + lp.DEPRECATED_V19_SLOTS:
                    self.assertEqual(v[lp.FEATURE_SCHEMA.index(name)], 0.0, (name, kw, a))

    def test_raw_values(self):
        o = obs_at(round=12, fuses_this_round=3)
        v = lp.feature_vector(o, 'advance')
        self.assertAlmostEqual(v[lp.FEATURE_SCHEMA.index('state:unit_cap')], unit_count_limit(Difficulty.EASY, 12) / 200.0)
        self.assertAlmostEqual(v[lp.FEATURE_SCHEMA.index('state:fuses_this_round')], 0.3)
        self.assertEqual(STARTING_DEATHS, 20)  # the deaths_ratio divisor is the map's lives (:57267), not a tuned value

    def test_no_threshold_literals_left(self):
        src = (Path(lp.__file__)).read_text(encoding='utf-8')
        body = src[src.index('def feature_vector'):src.index('def _trait_features')]
        for bad in ('20.0 + 2.0 * rnd', '10.0 + 1.5 * rnd', 'cap - 10', '41 <= rnd', 'rnd > 50', 'FUSE_QUOTA'):
            self.assertNotIn(bad, body)

    def test_v19_migration(self):
        w = [float(i) for i in range(len(lp.FEATURE_SCHEMA_V19))]
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / 'w.json'
            path.write_text(json.dumps({'weights': w, 'feature_schema': lp.FEATURE_SCHEMA_V19}), encoding='utf8')
            with self.assertRaises(ValueError):
                lp.LinearSoftmaxPolicy.load(path)
            pol = lp.LinearSoftmaxPolicy.load(path, migrate=True)
        self.assertEqual(list(pol.weights[:len(w)]), w)
        self.assertEqual(list(pol.weights[len(w):]), [0.0] * (len(lp.FEATURE_SCHEMA) - len(w)))


if __name__ == '__main__':
    unittest.main()
