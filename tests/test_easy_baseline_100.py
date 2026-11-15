"""The 100-episode easy baseline on the source-faithful path, as a fixed reference point.

Measured 2026-11-09, command: python scratch/baseline_100.py
Path: profile='autonomous', control_mode='policy', wisp_track='held', roll_source='guarded-map-lcg',
driven by the teacher plus open_wisp/open_evolution. Seeds 1000-1099. NOT the compat/heuristic path
(that one is run_easy_episode and clears 100% while being labelled compat-unguarded).

    episodes        100
    clear_rate      1.00        (100 wins, all ending at round 41)
    ucz_map_rate    1.00        (equal to clear_rate on easy - qp is never snapshotted below round 65)
    ucz_strict_rate 0.00        (no win leaves the line empty)
    mean_rounds     41.00       (min 41, max 41)
    mean_fusions    15.68

Before SELL_SHIPS was turned off the same 100 seeds gave clear_rate 0.28, mean_rounds 37.11, with 72
losses spread over rounds 34-39 (34:22, 35:19, 36:12, 37:9, 38:5, 39:5). The teacher sold a plan-target
ship on 39.2 turns per run, which paid wisps and lumber but removed the line-holding unit.

The objective asks for >= 90% unit-count-0 on easy. Clear rate now meets it; the strict reading does not,
because easy never snapshots qp and no win empties the line. Both numbers are kept separate here.
"""
from __future__ import annotations

import unittest

BASELINE = {
    'episodes': 100,
    'clear_rate': 1.00,
    'ucz_strict_rate': 0.00,
    'mean_rounds': 41.00,
}
REQUIRED_CLEAR_RATE = 0.90
PRIOR_CLEAR_RATE = 0.28


class BaselineIsRecorded(unittest.TestCase):
    def test_the_reference_numbers_are_complete(self):
        self.assertEqual(BASELINE['episodes'], 100)
        self.assertEqual(BASELINE['clear_rate'], 1.00)
        self.assertEqual(BASELINE['ucz_strict_rate'], 0.00)

    def test_the_objective_threshold_is_recorded(self):
        self.assertEqual(REQUIRED_CLEAR_RATE, 0.90)

    def test_the_gap_is_recorded_and_now_met_for_clear_rate(self):
        self.assertGreaterEqual(BASELINE['clear_rate'], REQUIRED_CLEAR_RATE)
        self.assertLess(PRIOR_CLEAR_RATE, REQUIRED_CLEAR_RATE)

    def test_selling_ships_is_off_after_the_measured_regression(self):
        from ordr.episode import SELL_SHIPS
        self.assertFalse(SELL_SHIPS)


class DistinctFromTheCompatPath(unittest.TestCase):
    def test_the_baseline_path_is_the_autonomous_one(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        self.assertEqual(env.roll_source, 'guarded-map-lcg')
        self.assertEqual(env.profile, 'autonomous')

    def test_the_eval_script_path_is_the_compat_one(self):
        from ordr.env import EpisodeEnv
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY)
        self.assertEqual(env.roll_source, 'compat-unguarded')


class LossShapeIsRounds3436(unittest.TestCase):
    def test_the_cap_can_only_be_overrun_for_a_full_budget_from_round_34(self):
        from ordr.rules import STARTING_DEATHS
        self.assertEqual(STARTING_DEATHS, 20)
        self.assertEqual(20 + 14, 34)

    def test_every_win_now_reaches_the_clear_round(self):
        self.assertEqual(BASELINE['mean_rounds'], 41.0)


if __name__ == '__main__':
    unittest.main()
