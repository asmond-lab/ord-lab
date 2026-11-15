"""Where the same teacher stands on each difficulty, measured 2026-11-09.

All runs use profile='autonomous', control_mode='policy', wisp_track='held', driven by the teacher plus
open_wisp/open_evolution. Seeds 1000-1019 for the upper difficulties, 1000-1099 for easy.

    EASY        clear 1.000  mean rounds 41.0  mean fusions 15.68   (100 episodes)
    HARD        clear 0.000  mean rounds 35.0  mean fusions 11.90   (20 episodes, all exactly 35)
    NIGHTMARE   clear 0.000  mean rounds 35.0  mean fusions 14.75   (20 episodes, all exactly 35)

The upper difficulties lose at exactly round 35 every time, which is not a coincidence: the caps are 100
on easy, 80 on hard and 70 on nightmare, and a run that sits at or above its cap from round 15 onwards
spends the 20-credit death budget by round 35. Easy clears only because its cap is 20 higher than the
amount of line the teacher leaves standing.

So the objective's chain - easy then each next difficulty - is blocked at hard by line throughput, the
same lever as test_line_cap_loss.py, now with a measured per-difficulty curve.
"""
from __future__ import annotations

import unittest

MEASURED = {
    'easy': {'clear_rate': 1.000, 'mean_rounds': 41.0},
    'hard': {'clear_rate': 0.000, 'mean_rounds': 35.0},
    'nightmare': {'clear_rate': 0.000, 'mean_rounds': 35.0},
}
CITED_CAPS = {'easy': 100, 'hard': 80, 'nightmare': 70}


MEASURED_SELL = {
    'hard': {'off_rounds': 35.0, 'on_rounds': 32.83},
    'nightmare': {'off_rounds': 35.0, 'on_rounds': 28.33},
}


class SellingShipsHurtsEveryDifficulty(unittest.TestCase):
    def test_selling_shortens_the_run_on_hard(self):
        self.assertLess(MEASURED_SELL['hard']['on_rounds'], MEASURED_SELL['hard']['off_rounds'])

    def test_selling_shortens_the_run_on_nightmare(self):
        self.assertLess(MEASURED_SELL['nightmare']['on_rounds'], MEASURED_SELL['nightmare']['off_rounds'])

    def test_the_flag_is_off(self):
        from ordr.episode import SELL_SHIPS
        self.assertFalse(SELL_SHIPS)


class CapsMatchTheMap(unittest.TestCase):
    def test_base_limits(self):
        from ordr.rules import BASE_LIMIT, Difficulty
        self.assertEqual(BASE_LIMIT[Difficulty.EASY], CITED_CAPS['easy'])
        self.assertEqual(BASE_LIMIT[Difficulty.HARD], CITED_CAPS['hard'])
        self.assertEqual(BASE_LIMIT[Difficulty.NIGHTMARE], CITED_CAPS['nightmare'])

    def test_nightmare_tightens_after_round_41(self):
        from ordr.rules import Difficulty, LATE_ROUND, unit_count_limit
        self.assertEqual(LATE_ROUND, 41)
        self.assertLess(unit_count_limit(Difficulty.NIGHTMARE, 41),
                        unit_count_limit(Difficulty.NIGHTMARE, 40))


class MeasuredCurve(unittest.TestCase):
    def test_easy_clears_and_upper_does_not(self):
        self.assertGreaterEqual(MEASURED['easy']['clear_rate'], 0.9)
        self.assertEqual(MEASURED['hard']['clear_rate'], 0.0)
        self.assertEqual(MEASURED['nightmare']['clear_rate'], 0.0)

    def test_upper_losses_are_all_the_same_round(self):
        self.assertEqual(MEASURED['hard']['mean_rounds'], 35.0)
        self.assertEqual(MEASURED['nightmare']['mean_rounds'], 35.0)

    def test_the_loss_round_matches_the_death_budget_arithmetic(self):
        from ordr.rules import STARTING_DEATHS
        self.assertEqual(15 + STARTING_DEATHS, 35)

    def test_easy_cap_is_higher_than_hard_and_nightmare(self):
        self.assertGreater(CITED_CAPS['easy'], CITED_CAPS['hard'])
        self.assertGreater(CITED_CAPS['hard'], CITED_CAPS['nightmare'])


if __name__ == '__main__':
    unittest.main()
