"""Step 30 (test-first): every training/evaluation entry is refused by eval_preflight.require_eval_ready BEFORE any
output dir, env creation/reset, episode, model fit or weights write. Never runs real training or evaluation."""
import importlib, inspect, unittest
from pathlib import Path
from unittest.mock import patch
from ordr import eval_preflight as EP

ENTRIES = [('ordr.aux_train', 'run_aux_experiment', ('scratch/step30/never',), ['evaluate_with_aux']),
           ('ordr.learn_smoke', 'run_learn_smoke', ('scratch/step30/never',), ['evaluate_policy']),
           ('ordr.policy_driver', 'train_policy', (), [])]


class Gate(unittest.TestCase):
    def test_gate_refuses_today_with_all_reasons(self):
        with self.assertRaises(EP.PreflightRefused) as cm:
            EP.require_eval_ready('unit', purpose='train')
        msg = str(cm.exception)
        self.assertIn('fidelity blockers', msg)                          # arithmetic pinned; content gaps remain
        self.assertTrue(EP.FIDELITY_BLOCKERS)
        self.assertNotIn('production autonomous reset blocked', msg)       # seeds 1000-1004 reset on guarded-map-lcg now

    def test_no_bool_switch(self):
        src = inspect.getsource(EP)
        for bad in ('ALLOW', 'BYPASS', 'environ', 'force', 'skip_preflight'):
            self.assertNotIn(bad, src)
        # Step34: difficulty/mode scope the blockers; both default to the strict reading (undeclared = all blockers).
        params = inspect.signature(EP.require_eval_ready).parameters
        self.assertEqual(list(params), ['entry', 'purpose', 'difficulty', 'mode'])
        self.assertIsNone(params['difficulty'].default)
        self.assertEqual(params['mode'].default, 'off')

    def test_env_check_rejects_fixture_compat_invalid_unknown(self):
        from test_wildcard_autonomy import auto_env
        from ordr.env import EpisodeEnv
        c = EpisodeEnv(); c.reset(1000)
        class Unknown: profile = 'autonomous'; invalid = None
        class Dead: profile = 'autonomous'; invalid = 'reset failed'; roll_source = 'guarded-map-lcg'
        for env in (auto_env(), c, Unknown(), Dead()):
            with self.assertRaises(EP.PreflightRefused):
                EP.require_source_verified(env)


class Entries(unittest.TestCase):
    def test_each_entry_refused_before_side_effects(self):
        for modname, fn, args, internals in ENTRIES:
            mod = importlib.import_module(modname)
            with self.subTest(entry=modname + '.' + fn):
                ps = [patch.object(mod, n, side_effect=AssertionError('must not run ' + n)) for n in internals]
                ps += [patch('ordr.env.EpisodeEnv.reset', side_effect=AssertionError('entry reset env before gate')),
                       patch('ordr.linear_policy.LinearSoftmaxPolicy.save', side_effect=AssertionError('weights write')),
                       patch.object(Path, 'mkdir', side_effect=AssertionError('output dir before gate'))]
                calls = []
                real = EP.require_eval_ready
                def spy(entry, purpose, **kw):
                    calls.append((entry, purpose, kw)); return real(entry, purpose, **kw)
                ms = [p.start() for p in ps]
                try:
                    with patch.object(EP, 'require_eval_ready', side_effect=spy), \
                         patch.object(EP, '_probe_production_reset', return_value=['1000: probe']):
                        with self.assertRaises(EP.PreflightRefused):
                            getattr(mod, fn)(*args)
                finally:
                    for p in ps: p.stop()
                self.assertEqual(len(calls), 1)
                for m in ms: m.assert_not_called()

    def test_eval_scripts_refused_before_episode(self):
        for name in ('eval_easy', 'eval_normal'):
            mod = importlib.import_module('scripts.' + name)
            # Narrow the write guard to the log path: preflight legitimately reads source files for hashing, so
            # mocking Path.open globally fails the refusal check for the wrong reason.
            # step35: the scripts declare their difficulty, so on EASY/NORMAL only a failing production probe refuses.
            with patch.object(mod, 'run_policy_episode', side_effect=AssertionError('must not execute')) as run, \
                 patch.object(EP, '_probe_production_reset', return_value=['1000: probe']), \
                 patch.object(Path, 'write_text', side_effect=AssertionError('no log write')) as op:
                rc = mod.main(['--split', 'validation', '-n', '1', '--story-track', 'off', '--armor-track', 'on',
                               '--weights', 'never.json'])
            self.assertEqual(rc, 3)
            run.assert_not_called(); op.assert_not_called()


if __name__ == '__main__':
    unittest.main()
