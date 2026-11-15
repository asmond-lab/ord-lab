"""Step 29 (RED first): audit provenance truthfulness (test-fixture roll source propagated, production blocked record)
and an evaluation/training preflight that refuses non-source-verified envs. Does NOT run training or evaluation."""
import json, pathlib, unittest
from ordr import action_audit as AA


class AuditProvenance(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.a = AA.build()

    def test_autonomous_probes_labelled_fixture(self):
        rows = self.a['probe_actions']
        auto = [r for r in rows if not r['probe'].startswith('compat')]
        self.assertTrue(auto)
        for r in auto:
            self.assertTrue(r['probe_kind'].startswith('fixture:test-arithmetic-roll'), r['probe_kind'])
            self.assertEqual(r['roll_source'], 'test-fixture')
        for r in rows:
            if r['probe'].startswith('compat'):
                self.assertEqual(r['roll_source'], 'compat-unguarded')
        self.assertFalse(any(r['probe_kind'] == 'natural' and not r['probe'].startswith('compat') for r in rows))

    def test_production_blocked_record(self):
        pi = self.a['production_integration']
        self.assertEqual(sorted(pi), [str(s) for s in range(1000, 1005)])
        self.assertTrue(all(v.startswith('ok: guarded-map-lcg') for v in pi.values()), pi)
        self.assertIn('unconverted draw sites', self.a['summary']['fixture_conditional'])

    def test_counts_conditional_and_no_completion_rate(self):
        s = self.a['summary']
        for k in ('policy_gaps', 'probe_rows', 'coverage'):
            self.assertIn(k, s['fixture_conditional'])
        self.assertEqual(s['rng_fidelity'], 'open-but-gated'); self.assertNotIn('completion_rate', json.dumps(s))
        for prof, c in self.a['coverage_by_profile'].items():
            self.assertNotIn('%', json.dumps(c).replace('no completion percentage', ''))

    def test_version_bumped(self):
        self.assertIn('step 29', self.a['provenance']['generator_version'])


class Preflight(unittest.TestCase):
    def test_rejects_fixture_compat_invalid(self):
        from ordr.eval_preflight import require_source_verified, PreflightRefused
        from test_wildcard_autonomy import auto_env
        from ordr.env import EpisodeEnv
        with self.assertRaises(PreflightRefused):
            require_source_verified(auto_env())                       # test-fixture
        c = EpisodeEnv(); c.reset(1000)
        with self.assertRaises(PreflightRefused):
            require_source_verified(c)                                # compat-unguarded, not source-verified
        class Dead: roll_source = 'guarded-map-lcg'; invalid = 'reset failed: x'; profile = 'autonomous'
        with self.assertRaises(PreflightRefused):
            require_source_verified(Dead())
        class Ok: roll_source = 'guarded-map-lcg'; invalid = None; profile = 'autonomous'
        self.assertIsNone(require_source_verified(Ok()))             # stub only: no real env reaches this today

    def test_rollout_trace_carries_roll_source(self):
        from ordr.policy_driver import play_autonomous
        from ordr.linear_policy import LinearSoftmaxPolicy
        from test_wildcard_autonomy import auto_env
        t = play_autonomous(auto_env(), LinearSoftmaxPolicy(), max_steps=2)
        self.assertEqual(t['roll_source'], 'test-fixture'); self.assertFalse(t['source_verified'])


class Isolation(unittest.TestCase):
    def test_fixture_only_under_tests(self):
        root = pathlib.Path(__file__).resolve().parents[1]
        hits = [p for p in (root / 'ordr').glob('*.py') if 'TestArithmeticRoll' in p.read_text(encoding='utf-8')]
        self.assertEqual(hits, [])
        users = [p.name for p in (root / 'ordr').glob('*.py') if 'test_wildcard_autonomy' in p.read_text(encoding='utf-8')]
        self.assertEqual(users, ['action_audit.py'])   # audit only; its rows are labelled test-fixture
