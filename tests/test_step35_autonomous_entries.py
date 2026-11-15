"""Step35 guard: every training / evaluation entry runs the autonomous learner contract.

Checked for learn_smoke.run_learn_smoke, policy_driver.train_policy, scripts/eval_easy.main, scripts/eval_normal.main
(and the shared ordr.autonomous_rl): profile='autonomous'; actions only from the learned policy's sample over the
env legal-action mask; difficulty declared to require_eval_ready as the first gate; reward = env terminal map
outcome only; train/eval seeds disjoint and outside 0-299 / 10000-10299; no legacy driver / teacher import.
No training is run and no score is read: the only episodes here are 1-episode dry runs with a random-init policy.
"""
import ast
import importlib
import random
import unittest
from pathlib import Path
from unittest import mock

from ordr import autonomous_rl as ARL
from ordr import eval_preflight as EP
from ordr.rules import Difficulty

ROOT = Path(__file__).resolve().parent.parent
ENTRY_FILES = ('ordr/learn_smoke.py', 'ordr/policy_driver.py', 'ordr/autonomous_rl.py', 'scripts/eval_easy.py',
               'scripts/eval_normal.py')
BANNED = ('legacy_drivers', 'play_current_heuristic', 'run_easy_episode', 'heuristic_teacher', 'aux_objective',
          'auxiliary_score', 'LEFTOVER_PENALTY', 'ROUND_PROGRESS_BONUS', 'pick_target', 'choose_next_fuse')


class _Stop(Exception):
    pass


class StaticContract(unittest.TestCase):
    def test_no_strategy_teacher_or_shaping_reference(self):
        for rel in ENTRY_FILES:
            tree = ast.parse((ROOT / rel).read_text(encoding='utf-8-sig'))
            names = set()
            for node in ast.walk(tree):
                if isinstance(node, (ast.Import, ast.ImportFrom)):
                    names.update(a.name for a in node.names)
                    if getattr(node, 'module', None):
                        names.add(node.module)
                elif isinstance(node, ast.Name):
                    names.add(node.id)
                elif isinstance(node, ast.Attribute):
                    names.add(node.attr)
            with self.subTest(rel=rel):
                self.assertEqual([b for b in BANNED if any(b in n for n in names)], [])

    def test_gate_is_first_and_declares_difficulty(self):
        targets = {'ordr/learn_smoke.py': 'run_learn_smoke', 'ordr/policy_driver.py': 'train_policy',
                   'scripts/eval_easy.py': 'main', 'scripts/eval_normal.py': 'main'}
        for rel, fn in targets.items():
            tree = ast.parse((ROOT / rel).read_text(encoding='utf-8-sig'))
            func = next(n for n in ast.walk(tree) if isinstance(n, ast.FunctionDef) and n.name == fn)
            calls = [n for n in ast.walk(func) if isinstance(n, ast.Call) and getattr(n.func, 'attr', '') == 'require_eval_ready']
            with self.subTest(rel=rel):
                self.assertEqual(len(calls), 1)
                self.assertIn('difficulty', [k.arg for k in calls[0].keywords])
        # the env/episode work in the library functions happens only after their own gate call
        for fn in (ARL.train, ARL.evaluate, ARL.dry_run):
            src = ast.parse(ARL.inspect_source(fn) if hasattr(ARL, 'inspect_source') else __import__('inspect').getsource(fn))
            body = [s for s in src.body[0].body if not (isinstance(s, ast.Expr) and isinstance(getattr(s, 'value', None), ast.Constant))]
            first_non_import = next(s for s in body if not isinstance(s, (ast.Import, ast.ImportFrom)))
            self.assertIn('require_eval_ready', ast.unparse(first_non_import))


class Seeds(unittest.TestCase):
    def test_defaults_disjoint_and_clean(self):
        tr, ev = ARL.validate_seeds(ARL.TRAIN_SEEDS, ARL.EVAL_SEEDS)
        self.assertFalse(set(tr) & set(ev))
        for s in tr + ev:
            self.assertFalse(0 <= s < 300 or 10000 <= s < 10300)

    def test_rejections(self):
        for train, ev in (((5,), ()), ((), (10050,)), ((2000,), (2000,)), ((), (2000,)), ((600,), ()), ((10100,), ())):
            with self.subTest(train=train, ev=ev), self.assertRaises(ValueError):
                ARL.validate_seeds(train, ev)

    def test_difficulty_must_be_declared(self):
        with self.assertRaises(ValueError):
            ARL.as_difficulty(None)


class RuntimeContract(unittest.TestCase):
    def test_rollout_autonomous_policy_only_terminal_reward(self):
        from ordr.env import EpisodeEnv
        from ordr.linear_policy import LinearSoftmaxPolicy, policy_legal_actions
        resets, acts = [], []
        real_reset, real_act = EpisodeEnv.reset, LinearSoftmaxPolicy.act

        def spy_reset(self, *a, **k):
            resets.append(k)
            return real_reset(self, *a, **k)

        def spy_act(self, obs, rng):
            action, lp, info = real_act(self, obs, rng)
            acts.append((action, action in policy_legal_actions(obs)))
            return action, lp, info
        with mock.patch.object(EpisodeEnv, 'reset', spy_reset), mock.patch.object(LinearSoftmaxPolicy, 'act', spy_act):
            rec = ARL.rollout(LinearSoftmaxPolicy(), ARL.TRAIN_SEEDS[0], Difficulty.EASY, random.Random(1), store_phis=False)
        self.assertEqual(resets[0]['profile'], 'autonomous')
        self.assertEqual(resets[0]['control_mode'], 'policy')
        self.assertEqual(rec['roll_source'], 'guarded-map-lcg')
        self.assertEqual(len(acts), rec['n_steps'])
        self.assertTrue(all(ok for _a, ok in acts))
        self.assertEqual([s['action'] for s in rec['steps']], [a for a, _ in acts])
        self.assertIn(rec['reward'], (0, 1, -1))
        if rec['terminated']:
            self.assertEqual(rec['reward'], -1 if rec['lost'] else 1)

    def test_truncation_is_zero(self):
        from ordr.linear_policy import LinearSoftmaxPolicy
        rec = ARL.rollout(LinearSoftmaxPolicy(), ARL.TRAIN_SEEDS[0], Difficulty.EASY, random.Random(1), max_steps=2)
        self.assertTrue(rec['truncated'])
        self.assertEqual(rec['reward'], 0)


class PreflightAndDryRun(unittest.TestCase):
    # Since the 04:41 KST decision the real gate also refuses while any action family is not full, which is the case
    # today (see test_step35_family_gate). These plumbing tests isolate that one condition with a test seam so the
    # rest of the gate (real production probe + fidelity blockers) is still exercised for EASY.
    def setUp(self):
        self._fam = mock.patch.object(EP, 'family_gaps_for', return_value=[])
        self._fam.start()

    def tearDown(self):
        self._fam.stop()

    def test_entries_pass_preflight_for_easy(self):
        # Gate runs for real (production probe); the next statement is stubbed to stop, so nothing trains.
        from ordr import learn_smoke, policy_driver
        with mock.patch.object(ARL, 'validate_seeds', side_effect=_Stop):
            for fn, args in ((learn_smoke.run_learn_smoke, ('scratch/step35/never',)), (policy_driver.train_policy, ())):
                with self.subTest(fn=fn.__name__), self.assertRaises(_Stop):
                    fn(*args, difficulty=Difficulty.EASY) if fn is learn_smoke.run_learn_smoke else fn(Difficulty.EASY)
        self.assertFalse((ROOT / 'scratch/step35/never').exists())

    def test_entries_refused_for_nightmare_before_side_effects(self):
        # step37: the Q005/Player(7) blocker is keyed to isekai mode, so an isekai-off NIGHTMARE entry is refused by the
        # REAL action-family gate (not full today) - the class stub is lifted for this test so the refusal is genuine.
        from ordr import learn_smoke, policy_driver
        self._fam.stop()
        try:
            self.assertTrue(EP.family_gaps_for(Difficulty.NIGHTMARE, 'off'))
            with mock.patch.object(ARL, 'validate_seeds', side_effect=AssertionError('ran past the gate')):
                with self.assertRaises(EP.PreflightRefused):
                    learn_smoke.run_learn_smoke('scratch/step35/never', difficulty=Difficulty.NIGHTMARE)
                with self.assertRaises(EP.PreflightRefused):
                    policy_driver.train_policy(Difficulty.NIGHTMARE)
                with self.assertRaises(EP.PreflightRefused):
                    ARL.dry_run(Difficulty.NIGHTMARE)
        finally:
            self._fam.start()  # tearDown stops it again; no patch outlives the test

    def test_one_episode_dry_runs_complete(self):
        out = ARL.dry_run(Difficulty.EASY)
        self.assertTrue(out['ran'])
        self.assertEqual(out['profile'], 'autonomous')
        self.assertNotIn('reward', out)
        for name in ('eval_easy', 'eval_normal'):
            mod = importlib.import_module('scripts.' + name)
            with self.subTest(script=name), mock.patch('sys.stdout'):
                rc = mod.main(['--split', 'validation', '-n', '1', '--story-track', 'off', '--armor-track', 'on', '--dry-run'])
            self.assertEqual(rc, 0)

    def test_eval_scripts_need_learned_weights_and_validation_split(self):
        mod = importlib.import_module('scripts.eval_easy')
        with mock.patch.object(mod, 'run_policy_episode', side_effect=AssertionError('no episode')), mock.patch('sys.stderr'):
            self.assertEqual(mod.main(['--split', 'validation', '-n', '1', '--story-track', 'off', '--armor-track', 'on']), 4)
            for split in ('train', 'legacy'):
                self.assertEqual(mod.main(['--split', split, '-n', '1', '--story-track', 'off', '--armor-track', 'on']), 2)
            self.assertEqual(mod.main(['--split', 'final', '-n', '1', '--story-track', 'off', '--armor-track', 'on',
                                       '--i-understand-final-seeds-are-held-out']), 2)


if __name__ == '__main__':
    unittest.main()
