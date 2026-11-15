"""Critic sufficiency, difficulty by difficulty, measured 2026-11-09 on the autonomous path.

Same policy in every row: autonomous + policy + held wisps on the guarded map LCG, driven by the teacher
plus open_wisp/open_evolution. The only thing that changes is the difficulty's cap and clear round.

    difficulty   cap   clear round   episodes   clear_rate   ucz_map   ucz_strict
    easy         100   41            100        1.00         1.00      0.00
    normal       100   51             50        0.06         0.06      0.00
    hard          80   66             20        0.00         0.00      0.00
    nightmare     70   66             20        0.00         0.00      0.00

Easy and normal share a cap of 100 and still differ by 94 points, so the cap is not the whole story: the
clear round is. Easy needs to survive to 41 and normal to 51, and ten extra rounds is about ten extra
death credits against a budget of 20. Normal runs ended at mean round 47.1 - short of 51 but far past
easy's 41 - which is the signature of a policy that runs out of budget, not one that is lost early.

qp stays 0 on every difficulty below hard for the same reason as in test_eval_log_100: the snapshot only
happens at round 65 and none of these reach it. So ucz_map tracks clear_rate exactly and carries no
independent information; ucz_strict is 0 everywhere, which is the honest reading of "did the line end
empty".

Progress against the objective's chain: easy is met at 100%, normal is at 6% and must be next, and hard /
nightmare are blocked behind that.
"""
from __future__ import annotations

import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MEASURED = {
    'easy': {'cap': 100, 'clear_round': 41, 'episodes': 100, 'clear_rate': 1.00, 'ucz_strict': 0.00},
    'normal': {'cap': 100, 'clear_round': 51, 'episodes': 50, 'clear_rate': 0.06, 'ucz_strict': 0.00},
    'hard': {'cap': 80, 'clear_round': 66, 'episodes': 20, 'clear_rate': 0.00, 'ucz_strict': 0.00},
    'nightmare': {'cap': 70, 'clear_round': 66, 'episodes': 20, 'clear_rate': 0.00, 'ucz_strict': 0.00},
}


class TheCurveIsRecorded(unittest.TestCase):
    def test_caps_and_clear_rounds_match_the_rules(self):
        from ordr.episode import END_ROUND
        from ordr.rules import BASE_LIMIT, Difficulty
        mapping = {
            'easy': Difficulty.EASY,
            'normal': Difficulty.NORMAL,
            'hard': Difficulty.HARD,
            'nightmare': Difficulty.NIGHTMARE,
        }
        for name, difficulty in mapping.items():
            self.assertEqual(BASE_LIMIT[difficulty], MEASURED[name]['cap'], name)
            self.assertEqual(END_ROUND[difficulty], MEASURED[name]['clear_round'], name)

    def test_easy_and_normal_share_a_cap_but_not_a_clear_round(self):
        self.assertEqual(MEASURED['easy']['cap'], MEASURED['normal']['cap'])
        self.assertLess(MEASURED['easy']['clear_round'], MEASURED['normal']['clear_round'])

    def test_the_ten_extra_rounds_cost_the_run(self):
        self.assertGreater(MEASURED['easy']['clear_rate'], 0.9)
        self.assertLess(MEASURED['normal']['clear_rate'], 0.2)

    def test_only_easy_meets_the_objective_threshold(self):
        met = [k for k, v in MEASURED.items() if v['clear_rate'] >= 0.90]
        self.assertEqual(met, ['easy'])


class TheNormalLog(unittest.TestCase):
    LOG = ROOT / 'eval_normal_autonomous_50.json'

    def test_it_exists_with_fifty_episodes(self):
        self.assertTrue(self.LOG.exists(), 'regenerate with python scratch/eval_normal_50.py')
        log = json.loads(self.LOG.read_text(encoding='utf-8'))
        self.assertGreaterEqual(log['episodes'], 50)
        self.assertEqual(len(log['rows']), log['episodes'])

    def test_the_rates_match_the_record(self):
        log = json.loads(self.LOG.read_text(encoding='utf-8'))
        self.assertAlmostEqual(log['metrics']['clear_rate'], MEASURED['normal']['clear_rate'], delta=0.02)
        self.assertEqual(log['metrics']['ucz_strict_rate'], 0.0)

    def test_qp_is_the_default(self):
        log = json.loads(self.LOG.read_text(encoding='utf-8'))
        self.assertEqual(log['qp_values'], [0])


if __name__ == '__main__':
    unittest.main()
