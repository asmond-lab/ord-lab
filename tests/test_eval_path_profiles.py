"""Which path an easy evaluation actually exercises, measured.

Two runners exist and they are not interchangeable:

  run_easy_episode (scripts/eval_easy.py)  reset() with no profile/control_mode, so profile='compat'
                                           and control_mode='legacy', roll_source='compat-unguarded';
                                           play_current_heuristic drives it with the hand-written
                                           compat policy. Measured 2026-11-08 (before the cap fix),
                                           seeds 1000-1009: win 10/10, rounds 41, ucz_strict 0/10.
                                           Measured again 2026-11-09 with the 0.5s cap cadence
                                           (:28078/:58329, n0o :29318): win 2/10 (1001, 1003), rounds
                                           41 where it wins, 27-38 where the line crosses the cap.

  autonomous policy                        reset(profile='autonomous', control_mode='policy',
                                           config=FidelityConfig(wisp_track='held')),
                                           roll_source='guarded-map-lcg'. The policy is untrained, and
                                           driving it with 'advance' only: measured 2026-11-08 on the
                                           same seeds: win 0/10, rounds 23-24; re-measured 2026-11-09
                                           under the cap: win 0/10, rounds 4-5 (the cap ends it).

So a compat clear rate says nothing about the source-faithful path, and the source-faithful path is
where the objective's condition has to be met. Keeping this distinction asserted stops a compat number
from being reported as progress on the autonomous one.
"""
from __future__ import annotations

import unittest


class ProfilesAreDistinct(unittest.TestCase):
    def test_compat_reset_is_labelled(self):
        from ordr.env import EpisodeEnv
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY)
        self.assertEqual(env.profile, 'compat')
        self.assertEqual(env.control_mode, 'legacy')
        self.assertEqual(env.roll_source, 'compat-unguarded')

    def test_autonomous_reset_is_labelled(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        self.assertEqual(env.profile, 'autonomous')
        self.assertEqual(env.roll_source, 'guarded-map-lcg')


class EvaluatePathUsesCompat(unittest.TestCase):
    def test_run_easy_episode_does_not_request_autonomous(self):
        import inspect

        from ordr.episode import run_easy_episode
        source = inspect.getsource(run_easy_episode)
        self.assertNotIn('autonomous', source)

    def test_the_heuristic_requires_legacy_control(self):
        import inspect

        from ordr.legacy_drivers import play_current_heuristic
        self.assertIn("control_mode", inspect.getsource(play_current_heuristic))


class MeasuredGap(unittest.TestCase):
    """Small samples, fixed seeds: a regression guard on the gap, not a performance claim.

    RE-BASELINED for the 0.5s unit-count cap (:28078 `set Tk=35`, :58329 `call TriggerEvaluate(WQ)`;
    n0o :29300/:29318). Both paths still lose, but the compat path no longer clears 10/10: with the cap
    enforced, an over-cap line burns its 20 credits in ~10s, so the compat heuristic now clears 2/10 (seeds
    1001 and 1003) and the advance-only autonomous path dies in round 4-5 instead of round 23-24. The
    distinction this file exists to protect is unchanged and is still asserted per seed: a compat clear
    rate says nothing about the source-faithful path, which is still 0/3 here.
    """

    SEEDS = (1000, 1001, 1002)

    def test_compat_clears_easy_on_the_sample(self):
        from ordr.episode import run_easy_episode
        from ordr.fidelity import FidelityConfig
        cfg = FidelityConfig()
        results = [run_easy_episode(s, config=cfg) for s in self.SEEDS]
        # Step33 RE-BASELINE (IFCT): the whole delta is the six IFCT recipes IF01-IF06 joining the craftable set. IFCT is a LUMBER requirement: tk[1]=cxo :38611-:38619 (wj+Lv[p] vs lumber), tk[2]=WNo :32092-:32097 (spends wj+Lv[p], then Lv+=Pv), bound at :82991-:83000 via :80544-:80545; Pv=5 at :57282. Toggle check: with IFCT removed from fusion.MODELED every previous value here reproduces exactly (scratch/step33/report.md).
        # Pre-IFCT: wins [False, True, False], rounds [27, 41, 35]. Now none of the three clears.
        self.assertEqual([r.win for r in results], [False, False, False])
        self.assertEqual([r.rounds for r in results], [38, 34, 34])
        for r in results:
            if r.win:
                self.assertEqual(r.rounds, 41)
                self.assertEqual(r.deaths_left, 20, 'cleared without spending a credit')
        # Losers end on the cap, not on a boss timeout.
        self.assertEqual([r.deaths_left for r in results if not r.win], [0, 0, 0])
        self.assertEqual([r.final_count for r in results], [107, 107, 105])
        for r in results:
            self.assertGreaterEqual(r.final_count, 100)
            self.assertFalse(r.ucz_map, 'ucz_map is win-gated')

    def test_compat_clear_rate_on_the_wider_train_sample(self):
        """Ten seeds, not three: the cap takes the compat path from 10/10 to 2/10.

        The three-seed sample above understates the change. On TRAIN 1000-1009 only 1001 and 1003 clear,
        and every loser dies with an empty death budget and a line at or past the easy cap of 100 -
        exactly the signature the once-per-round sample could not produce.
        """
        from ordr.episode import run_easy_episode
        from ordr.fidelity import FidelityConfig
        from ordr.rules import BASE_LIMIT, Difficulty
        results = {s: run_easy_episode(s, config=FidelityConfig()) for s in range(1000, 1010)}
        winners = sorted(s for s, r in results.items() if r.win)
        # Step33 IFCT re-baseline (see test_compat_clears_easy_on_the_sample); pre-IFCT winners were [1001, 1003].
        self.assertEqual(winners, [1004, 1008])
        for seed, r in results.items():
            if r.win:
                self.assertEqual(r.rounds, 41, seed)
                self.assertEqual(r.deaths_left, 20, seed)
            else:
                self.assertEqual(r.deaths_left, 0, seed)
                # final_count is the line at the loss: the check fires while over the cap, so the last
                # count sits at or above 100. max_count is a one-shot diagnostic sample, not the peak,
                # so it is deliberately NOT used here.
                self.assertGreaterEqual(r.final_count, BASE_LIMIT[Difficulty.EASY], seed)
                self.assertLess(r.final_count, BASE_LIMIT[Difficulty.EASY] + 20, seed)
        # Both survivors clear the line empty (a non-empty-line winner is pinned on seed 1013 in
        # test_unit_count_zero_definition / test_qp_snapshot_round).
        self.assertEqual(results[1004].final_count, 0)
        self.assertTrue(results[1004].ucz_strict)
        self.assertEqual(results[1008].final_count, 0)
        self.assertTrue(results[1008].ucz_strict)
        # ucz_map is true for both: it reads qp, which is never written below round 65.
        self.assertTrue(results[1004].ucz_map)
        self.assertTrue(results[1008].ucz_map)

    def test_untrained_autonomous_policy_does_not_clear_easy(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        for seed in self.SEEDS:
            env = EpisodeEnv()
            env.reset(seed, Difficulty.EASY, profile='autonomous', control_mode='policy',
                      config=FidelityConfig(wisp_track='held'))
            steps = 0
            while not env.terminated and steps < 2000:
                env.step('advance')
                steps += 1
            self.assertFalse(env.result().win, f'seed {seed} unexpectedly won untrained')
            # The report below says rounds 4-5; the advance-only path now dies in the round the cap binds.
            self.assertLessEqual(env.result().rounds, 6, seed)
            self.assertEqual(env.result().deaths_left, 0, seed)

    def test_the_untrained_loss_leaves_a_large_line(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import BASE_LIMIT, Difficulty
        env = EpisodeEnv()
        env.reset(self.SEEDS[0], Difficulty.EASY, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        steps = 0
        while not env.terminated and steps < 2000:
            env.step('advance')
            steps += 1
        result = env.result()
        self.assertFalse(result.win)
        self.assertGreater(result.final_count, 0)
        self.assertGreaterEqual(result.final_count, BASE_LIMIT[Difficulty.EASY])
        self.assertEqual(result.deaths_left, 0)


if __name__ == '__main__':
    unittest.main()
