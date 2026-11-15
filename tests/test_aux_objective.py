"""Auxiliary boss-HP trainer objective, separate from env clear/defeat."""
import math
import random
import unittest


class BossHpDiagnosticsTests(unittest.TestCase):
    def test_heuristic_terminal_hp_matches_spawn_and_combat(self):
        """Boss-HP bookkeeping for every boss the run actually reaches.

        RE-BASELINED for the 0.5s unit-count cap (:28078 `set Tk=35`, :58329 `call TriggerEvaluate(WQ)`;
        n0o :29300/:29318): the legacy heuristic on easy seed 1000 now loses in round 27 with the line at
        100 (the easy cap) and all 20 credits spent, so bosses 30 and 40 are never spawned. The old
        expectation (`assertIn(40, env.boss_left)`) encoded the era when the once-per-round sample let the
        line run past the cap and the run reached round 40. The per-boss invariants are unchanged and are
        still asserted for every boss that IS recorded; the run-length claim is now asserted explicitly
        rather than left implicit in which rounds happen to appear.
        """
        from ordr.env import EpisodeEnv
        from ordr.legacy_drivers import play_current_heuristic
        from ordr.fidelity import FidelityConfig
        from ordr import episode as ep
        from ordr.aux_objective import remaining_ratio
        from ordr.rules import Difficulty, unit_count_limit

        env = EpisodeEnv()
        obs = env.reset(1000, control_mode='legacy', config=FidelityConfig())
        self.assertEqual(obs['armor_track'], 'on')
        self.assertNotIn('boss_left', obs)
        self.assertNotIn('boss_hp_initial', obs)
        result = play_current_heuristic(env)
        self.assertEqual(result.win, result.rounds >= env.end_round)
        # Step33 RE-BASELINE (IFCT): the whole delta is the six IFCT recipes IF01-IF06 joining the craftable set. IFCT is a LUMBER requirement: tk[1]=cxo :38611-:38619 (wj+Lv[p] vs lumber), tk[2]=WNo :32092-:32097 (spends wj+Lv[p], then Lv+=Pv), bound at :82991-:83000 via :80544-:80545; Pv=5 at :57282. Toggle check: with IFCT removed from fusion.MODELED every previous value here reproduces exactly (scratch/step33/report.md).
        # The cap binds before the fourth boss: the run dies in round 38 with an empty budget (line 107).
        self.assertFalse(result.win)
        self.assertEqual(result.deaths_left, 0)
        self.assertEqual(result.rounds, 38)
        self.assertEqual(result.final_count, 107)
        self.assertEqual(unit_count_limit(Difficulty.EASY, result.rounds), 100)
        # Bosses 10, 20 and 30 are reached and killed; 40 is never reached at all.
        self.assertEqual(sorted(env.boss_left), [10, 20, 30])
        self.assertIn(10, env.boss_hp_initial)
        self.assertIn(20, env.boss_hp_initial)
        self.assertIn(30, env.boss_hp_initial)
        for round_id, remaining in env.boss_left.items():
            initial = env.boss_hp_initial[round_id]
            spawned = ep.round_units(round_id, env.difficulty)[0][0]
            self.assertEqual(initial, spawned)
            self.assertGreater(initial, 0)
            ratio = remaining_ratio(remaining, initial)
            self.assertGreaterEqual(ratio, 0.0)
            self.assertLessEqual(ratio, 1.0)
            self.assertEqual(ratio, min(1.0, max(0.0, remaining / initial)))
        # Both reached bosses were cleared, so every remaining value is 0 and no boss timed out.
        for round_id in (10, 20, 30):
            self.assertGreaterEqual(env.boss_left[round_id], 0)
            self.assertLessEqual(env.boss_left[round_id], env.boss_hp_initial[round_id])
        self.assertEqual(env.boss_left, {10: 0, 20: 0, 30: 0})
        self.assertFalse(env.boss_timeout, 'no surviving boss was carried into a round end')
        self.assertEqual(env.boss_hp_initial, {10: 12325.0, 20: 72250.0, 30: 637500.0})

    def test_remaining_ratio_is_clamped(self):
        from ordr.aux_objective import remaining_ratio
        self.assertEqual(remaining_ratio(0, 1000), 0.0)
        self.assertEqual(remaining_ratio(1000, 1000), 1.0)
        self.assertEqual(remaining_ratio(250, 1000), 0.25)
        self.assertEqual(remaining_ratio(-50, 1000), 0.0)
        self.assertEqual(remaining_ratio(5000, 1000), 1.0)
        self.assertEqual(remaining_ratio(10, 0), 0.0)


class AuxiliaryObjectiveTests(unittest.TestCase):
    def test_declared_ranking_later_round_beats_earlier_partial(self):
        from ordr.aux_objective import CLEAR_BONUS, auxiliary_score

        win = auxiliary_score({
            'win': True, 'truncated': False, 'death_round': 41,
            'bosses': {10: {'initial': 100, 'remaining': 0}, 20: {'initial': 100, 'remaining': 0},
                       30: {'initial': 100, 'remaining': 0}, 40: {'initial': 100, 'remaining': 0}},
        })
        fail40 = auxiliary_score({
            'win': False, 'truncated': False, 'death_round': 40,
            'bosses': {10: {'initial': 100, 'remaining': 0}, 20: {'initial': 100, 'remaining': 0},
                       30: {'initial': 100, 'remaining': 0}, 40: {'initial': 100, 'remaining': 40}},
        })
        fail30_almost = auxiliary_score({
            'win': False, 'truncated': False, 'death_round': 30,
            'bosses': {10: {'initial': 100, 'remaining': 0}, 20: {'initial': 100, 'remaining': 0},
                       30: {'initial': 100, 'remaining': 1}},
        })
        fail20 = auxiliary_score({
            'win': False, 'truncated': False, 'death_round': 20,
            'bosses': {10: {'initial': 100, 'remaining': 0}, 20: {'initial': 100, 'remaining': 1}},
        })
        self.assertEqual(CLEAR_BONUS, 10.0)
        self.assertEqual(win, 10.0 + 4.0)
        self.assertAlmostEqual(fail40, 3.0 + 0.60)
        self.assertAlmostEqual(fail30_almost, 2.0 + 0.99)
        self.assertGreater(fail40, fail30_almost)
        self.assertGreater(fail30_almost, fail20)
        self.assertGreater(win, fail40)
        self.assertIsNone(auxiliary_score({
            'win': False, 'truncated': True, 'death_round': 1,
            'bosses': {},
        }))

    def test_env_terminal_reward_unchanged_on_loss(self):
        from ordr.env import REWARD_CLEAR, REWARD_DEFEAT, EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.end_round = 2
        _obs, reward, done, info = env.step('advance')
        self.assertTrue(info['accepted'])
        self.assertTrue(done)
        self.assertIn(reward, (REWARD_CLEAR, REWARD_DEFEAT))
        self.assertEqual(REWARD_CLEAR, 1)
        self.assertEqual(REWARD_DEFEAT, -1)


class LeaveOneOutUpdateTests(unittest.TestCase):
    def test_loo_nonzero_update_and_constant_skipped(self):
        from ordr.linear_policy import LinearSoftmaxPolicy
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        obs = env.reset(1000, control_mode='policy')
        policy = LinearSoftmaxPolicy()
        high = [policy.act(obs, random.Random(1))[2] for _ in range(3)]
        low = [policy.act(obs, random.Random(2))[2] for _ in range(3)]
        report = policy.update([
            {'steps': high, 'reward': 3.6, 'truncated': False},
            {'steps': low, 'reward': 2.1, 'truncated': False},
        ], lr=0.2, baseline='loo')
        self.assertFalse(report['no_return_variation'])
        self.assertTrue(report['applied'])
        self.assertGreater(report['param_delta_l2'], 0.0)
        self.assertTrue(report['all_finite'])
        expected_first = 3.6 - 2.1
        expected_second = 2.1 - 3.6
        self.assertAlmostEqual(report['advantages'][0], expected_first)
        self.assertAlmostEqual(report['advantages'][1], expected_second)

        before = list(policy.weights)
        constant = policy.update([
            {'steps': high, 'reward': 2.5, 'truncated': False},
            {'steps': low, 'reward': 2.5, 'truncated': False},
        ], lr=0.2, baseline='loo')
        self.assertTrue(constant['no_return_variation'])
        self.assertFalse(constant['applied'])
        self.assertEqual(list(policy.weights), before)

    def test_truncated_excluded_from_loo_gradient(self):
        from ordr.linear_policy import LinearSoftmaxPolicy
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        obs = env.reset(1000, control_mode='policy')
        policy = LinearSoftmaxPolicy()
        trunc = [policy.act(obs, random.Random(3))[2] for _ in range(3)]
        a = [policy.act(obs, random.Random(4))[2] for _ in range(3)]
        b = [policy.act(obs, random.Random(5))[2] for _ in range(3)]
        report = policy.update([
            {'steps': trunc, 'reward': 0.0, 'truncated': True},
            {'steps': a, 'reward': 2.0, 'truncated': False},
            {'steps': b, 'reward': 2.0, 'truncated': False},
        ], lr=0.2, baseline='loo')
        self.assertEqual(report['n_truncated_excluded'], 1)
        self.assertEqual(report['n_used'], 2)
        self.assertTrue(report['no_return_variation'])
        self.assertFalse(report['applied'])
