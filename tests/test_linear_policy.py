"""Linear/softmax policy: observation features only, fail-closed legal softmax, honest REINFORCE."""
import math
import random
import tempfile
import unittest
from pathlib import Path


class LinearPolicyTests(unittest.TestCase):
    def test_module_imports(self):
        from ordr.linear_policy import LinearSoftmaxPolicy
        self.assertTrue(hasattr(LinearSoftmaxPolicy, 'act'))

    def test_features_are_observation_and_action_only(self):
        from ordr.linear_policy import LinearSoftmaxPolicy
        schema = LinearSoftmaxPolicy.feature_schema()
        joined = ' '.join(schema).lower()
        for banned in ('dps', 'plan_target', 'prospective', 'hindsight', 'rng_state', 'future'):
            self.assertNotIn(banned, joined)
        self.assertTrue(any(name.startswith('state:') for name in schema))
        self.assertTrue(any(name.startswith('action:') for name in schema))
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        obs = env.reset(1000, control_mode='policy')
        policy = LinearSoftmaxPolicy()
        vector = policy.feature_vector(obs, 'advance')
        self.assertEqual(len(vector), len(schema))
        self.assertTrue(all(math.isfinite(x) for x in vector))

    def test_softmax_excludes_illegal_and_unknown_recipe(self):
        from ordr.linear_policy import LinearSoftmaxPolicy, policy_legal_actions
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        obs = env.reset(1000, control_mode='policy')
        self.assertEqual(obs['mask']['buy_supply'], 'unavailable')
        policy = LinearSoftmaxPolicy()
        rng = random.Random(0)
        seen = set()
        for _ in range(40):
            action, _logp, info = policy.act(obs, rng)
            seen.add(action)
            self.assertNotEqual(action, 'buy_supply')
            self.assertNotIn('fuse:NOTARECIPE', info['legal'])
            self.assertIn(action, info['legal'])
            self.assertAlmostEqual(sum(info['probs']), 1.0, places=6)
            self.assertTrue(all(p > 0 for p in info['probs']))
        legal = policy_legal_actions(obs)
        self.assertNotIn('buy_supply', legal)
        self.assertNotIn('gamble', legal)
        self.assertTrue(seen <= set(legal))

    def test_save_load_replays_actions_deterministically(self):
        from ordr.linear_policy import LinearSoftmaxPolicy
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        obs = env.reset(1000, control_mode='policy')
        policy = LinearSoftmaxPolicy()
        first = [policy.act(obs, random.Random(123))[0] for _ in range(8)]
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'weights.json'
            policy.save(path)
            loaded = LinearSoftmaxPolicy.load(path)
        replay = [loaded.act(obs, random.Random(123))[0] for _ in range(8)]
        self.assertEqual(first, replay)

    def test_mixed_returns_change_finite_weights(self):
        from ordr.linear_policy import LinearSoftmaxPolicy
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        obs = env.reset(1000, control_mode='policy')
        policy = LinearSoftmaxPolicy()
        win_steps = [policy.act(obs, random.Random(1))[2] for _ in range(4)]
        loss_steps = [policy.act(obs, random.Random(2))[2] for _ in range(4)]
        before = list(policy.weights)
        report = policy.update([
            {'steps': win_steps, 'reward': 1, 'truncated': False, 'win': True, 'lost': False},
            {'steps': loss_steps, 'reward': -1, 'truncated': False, 'win': False, 'lost': True},
        ], lr=0.2)
        self.assertTrue(report['applied'])
        self.assertFalse(report['no_return_variation'])
        self.assertGreater(report['param_delta_l2'], 0.0)
        self.assertTrue(report['all_finite'])
        self.assertTrue(all(math.isfinite(x) for x in policy.weights))
        self.assertNotEqual(before, list(policy.weights))

    def test_identical_returns_do_not_claim_learning(self):
        from ordr.linear_policy import LinearSoftmaxPolicy
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        obs = env.reset(1000, control_mode='policy')
        policy = LinearSoftmaxPolicy()
        steps_a = [policy.act(obs, random.Random(3))[2] for _ in range(3)]
        steps_b = [policy.act(obs, random.Random(4))[2] for _ in range(3)]
        before = list(policy.weights)
        report = policy.update([
            {'steps': steps_a, 'reward': -1, 'truncated': False, 'win': False, 'lost': True},
            {'steps': steps_b, 'reward': -1, 'truncated': False, 'win': False, 'lost': True},
        ], lr=0.2)
        self.assertTrue(report['no_return_variation'])
        self.assertFalse(report['applied'])
        self.assertEqual(report['param_delta_l2'], 0.0)
        self.assertEqual(before, list(policy.weights))

    def test_truncation_is_excluded_and_not_a_victory(self):
        from ordr.linear_policy import LinearSoftmaxPolicy
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        obs = env.reset(1000, control_mode='policy')
        policy = LinearSoftmaxPolicy()
        trunc_steps = [policy.act(obs, random.Random(5))[2] for _ in range(3)]
        loss_a = [policy.act(obs, random.Random(6))[2] for _ in range(3)]
        loss_b = [policy.act(obs, random.Random(7))[2] for _ in range(3)]
        report = policy.update([
            {'steps': trunc_steps, 'reward': 0, 'truncated': True, 'win': False, 'lost': False},
            {'steps': loss_a, 'reward': -1, 'truncated': False, 'win': False, 'lost': True},
            {'steps': loss_b, 'reward': -1, 'truncated': False, 'win': False, 'lost': True},
        ], lr=0.2)
        self.assertEqual(report['n_truncated_excluded'], 1)
        self.assertEqual(report['n_used'], 2)
        self.assertTrue(report['no_return_variation'])
        self.assertFalse(report['applied'])
        self.assertFalse(any(ep.get('win') for ep in [
            {'steps': trunc_steps, 'reward': 0, 'truncated': True, 'win': False, 'lost': False},
        ]))


class LearnSmokeWiringTests(unittest.TestCase):
    def test_rollout_truncation_budget_is_not_a_loss_or_win(self):
        from ordr.learn_smoke import rollout
        from ordr.linear_policy import LinearSoftmaxPolicy
        rec = rollout(LinearSoftmaxPolicy(), seed=1000, policy_rng=random.Random(7), max_steps=3)
        self.assertTrue(rec['truncated'])
        self.assertFalse(rec['win'])
        self.assertFalse(rec['lost'])
        self.assertEqual(rec['reward'], 0)
        self.assertLessEqual(rec['n_steps'], 3)
        self.assertEqual(rec['control_mode'], 'policy')

    def test_summarize_accepts_heuristic_none_steps(self):
        from ordr.learn_smoke import summarize_rollouts
        summary = summarize_rollouts([
            {'win': False, 'lost': True, 'truncated': False, 'reward': -1, 'rounds': 30, 'n_steps': None, 'valid_action_rate': None},
            {'win': False, 'lost': True, 'truncated': False, 'reward': -1, 'rounds': 40, 'n_steps': None, 'valid_action_rate': None},
        ], 'legacy_heuristic')
        self.assertEqual(summary['losses'], 2)
        self.assertEqual(summary['mean_rounds'], 35)
        self.assertIsNone(summary['mean_steps'])
        self.assertIsNone(summary['valid_action_rate'])
