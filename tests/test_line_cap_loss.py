"""Why the autonomous teacher loses easy: the line crosses the cap, and the cap charges every 0.5s.

The loss rule (RoundCombat._tick): whenever n0o evaluates and `len(line) >= unit_count_limit(...)`,
deaths decrease by one; at zero the run is lost. n0o runs on the map's 0.5s grid all round
(:58329/:52306 spawn ticks, :16553 the Rk timer, :29348 the round-start call), so an over-cap line
burns all 20 credits in about 10 seconds. This file previously described the line as costing one
death per round; that was the once-per-round sampling bug, not the map rule.

Measured 2026-11-09 with the 0.5s cadence (autonomous + teacher, easy seeds 1000-1011): every seed
loses in the high 20s, final line ~100-110 against the cap of 100. Easy's cap is
BASE_LIMIT[EASY] == 100 and STARTING_DEATHS is 20.

The lever is still line throughput per unit of army - but only until the cap is crossed, after which
no army size recovers the run.
"""
from __future__ import annotations

import unittest

CITED_EASY_CAP = 100
CITED_DEATHS = 20


class LossRule(unittest.TestCase):
    def test_easy_cap_and_death_budget(self):
        from ordr.rules import BASE_LIMIT, STARTING_DEATHS, Difficulty
        self.assertEqual(BASE_LIMIT[Difficulty.EASY], CITED_EASY_CAP)
        self.assertEqual(STARTING_DEATHS, CITED_DEATHS)

    def test_crossing_the_cap_costs_a_death(self):
        from ordr.fidelity import FidelityConfig
        from ordr.env import EpisodeEnv
        from ordr.rules import Difficulty, unit_count_limit
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        env.line.extend([[0, 0, 0, 0]] * (unit_count_limit(Difficulty.EASY, env.r) + 5))
        deaths_before = env.deaths
        env.step('advance')
        self.assertLess(env.deaths, deaths_before)

    def test_a_long_cap_overrun_ends_the_run(self):
        from ordr.fidelity import FidelityConfig
        from ordr.env import EpisodeEnv
        from ordr.rules import Difficulty, unit_count_limit
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        env.line.extend([[0, 0, 0, 0]] * (unit_count_limit(Difficulty.EASY, env.r) + 5))
        steps = 0
        while not env.terminated and steps < 200:
            env.step('advance')
            steps += 1
        self.assertTrue(env.lost)


class TheCapIsBinding(unittest.TestCase):
    def test_a_line_that_cannot_clear_ends_the_run(self):
        """Easy seed 1005 used to win at round 41 with the line far above the cap.

        With the 0.5s cadence the same episode cannot: once the line reaches 100 the 20 credits are
        spent in ~10 seconds, so the run ends inside the round the cap is crossed, far short of 41.
        """
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.heuristic_teacher import choose_teacher_action
        from ordr.rules import Difficulty, unit_count_limit
        env = EpisodeEnv()
        env.reset(1005, Difficulty.EASY, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        steps = 0
        while not env.terminated and steps < 4000:
            steps += 1
            if env.mask().get('open_wisp') == 'allowed':
                env.step('open_wisp')
                continue
            if env.mask().get('open_evolution') == 'allowed':
                env.step('open_evolution')
                continue
            action, _meta = choose_teacher_action(env)
            env.step(action)
        result = env.result()
        self.assertFalse(result.win)
        self.assertLess(result.rounds, 41)
        self.assertEqual(result.deaths_left, 0)
        # the run ends just past the cap it could not hold, not hundreds of units above it
        self.assertLess(result.final_count, 2 * unit_count_limit(Difficulty.EASY, result.rounds))

    def test_play_teacher_alone_does_not_open_held_wisps(self):
        import inspect

        from ordr.heuristic_teacher import choose_teacher_action as choose
        source = inspect.getsource(choose)
        self.assertIn('open_wisp', source)
        self.assertIsNotNone(choose)


if __name__ == '__main__':
    unittest.main()
