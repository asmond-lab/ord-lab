"""The 6-stage curriculum driver: ladder order, promotion boundary, gap refusals.

These tests use synthetic family metadata and a stub episode runner. They never run a real
episode, so they produce no win-rate numbers; the real gate (eval_preflight) is exercised for
its refusal shape, not for its probe cost.
"""
from __future__ import annotations

import ast
import unittest
from pathlib import Path
from unittest import mock

from ordr import curriculum
from ordr.episode import EpisodeResult
from ordr.rules import Difficulty

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / 'ordr' / 'curriculum.py'


def full(sid):
    return {'stable_id': sid, 'fidelity': 'full', 'remaining_unmodelled': []}


FULL_FAMILIES = [full('advance'), full('fuse_recipe')]
OPEN_FAMILIES = FULL_FAMILIES + [{'stable_id': 'story_portal', 'fidelity': 'partial',
                                  'remaining_unmodelled': ('unmodelled story payout',)}]


def _result(seed, *, win=True, ucz=True, rounds=40):
    return EpisodeResult(seed=seed, win=win, rounds=rounds, final_count=0 if ucz else 3,
                         deaths_left=4, ucz_map=False, ucz_strict=win and ucz, max_count=9)


def _runner(calls, *, cell):
    def run(seed, *, difficulty, policy, rng, **kwargs):
        calls.append((int(difficulty), seed))
        return _result(seed, win=True, ucz=seed in cell)
    return run


class LadderOrder(unittest.TestCase):
    def test_stages_are_the_map_picker_order(self):
        self.assertEqual(curriculum.STAGES, (Difficulty.EASY, Difficulty.NORMAL, Difficulty.HARD,
                                             Difficulty.HELL, Difficulty.GOD, Difficulty.NIGHTMARE))

    def test_stages_are_contiguous_difficulty_values(self):
        self.assertEqual([int(d) for d in curriculum.STAGES], [1, 2, 3, 4, 5, 6])
        self.assertEqual(len(set(curriculum.STAGES)), len(curriculum.STAGES))

    def test_holdout_range_is_the_validation_split(self):
        self.assertEqual(curriculum.HOLDOUT_SEEDS[0], 500)
        self.assertTrue(all(500 <= s < 1000 for s in curriculum.HOLDOUT_SEEDS))
        self.assertNotIn(0, curriculum.HOLDOUT_SEEDS)
        self.assertNotIn(10000, curriculum.HOLDOUT_SEEDS)


class ThresholdBoundary(unittest.TestCase):
    def test_below_threshold_fails(self):
        self.assertFalse(curriculum.can_promote(Difficulty.EASY, 0.8999, gaps=[]))

    def test_exactly_at_threshold_passes(self):
        self.assertTrue(curriculum.can_promote(Difficulty.EASY, 0.90, gaps=[]))

    def test_above_threshold_passes(self):
        self.assertTrue(curriculum.can_promote(Difficulty.EASY, 0.934, gaps=[]))

    def test_nine_of_ten_passes_and_899_of_1000_fails(self):
        self.assertTrue(curriculum.can_promote(Difficulty.EASY, 9 / 10, gaps=[]))
        self.assertFalse(curriculum.can_promote(Difficulty.EASY, 899 / 1000, gaps=[]))

    def test_last_stage_never_promotes(self):
        self.assertFalse(curriculum.can_promote(Difficulty.NIGHTMARE, 1.0, gaps=[]))


class GapRefusal(unittest.TestCase):
    def test_open_gaps_block_promotion_even_at_a_perfect_rate(self):
        self.assertFalse(curriculum.can_promote(Difficulty.EASY, 1.0, gaps=[('story_portal', 'partial', ('x',))]))

    def test_default_gaps_come_from_stage_gaps(self):
        with mock.patch('ordr.action_audit.families', return_value=OPEN_FAMILIES):
            self.assertFalse(curriculum.can_promote(Difficulty.EASY, 1.0))

    def test_stage_gaps_is_empty_when_every_family_is_full(self):
        with mock.patch('ordr.action_audit.families', return_value=FULL_FAMILIES):
            self.assertEqual(curriculum.stage_gaps(Difficulty.EASY), [])
            self.assertEqual(curriculum.stage_gaps(Difficulty.NIGHTMARE), [])

    def test_stage_gaps_names_the_open_family(self):
        with mock.patch('ordr.action_audit.families', return_value=OPEN_FAMILIES):
            gaps = curriculum.stage_gaps(Difficulty.HARD)
            self.assertEqual([g[0] for g in gaps], ['story_portal'])

    def test_require_stage_ready_raises_on_open_gaps(self):
        with mock.patch('ordr.action_audit.families', return_value=OPEN_FAMILIES), \
                mock.patch('ordr.eval_preflight.require_eval_ready'):
            with self.assertRaises(curriculum.CurriculumRefused) as ctx:
                curriculum.require_stage_ready(Difficulty.EASY)
            self.assertIn('story_portal', str(ctx.exception))

    def test_require_stage_ready_returns_none_when_full(self):
        with mock.patch('ordr.action_audit.families', return_value=FULL_FAMILIES), \
                mock.patch('ordr.eval_preflight.require_eval_ready'):
            self.assertIsNone(curriculum.require_stage_ready(Difficulty.EASY))


class PreflightIsFirst(unittest.TestCase):
    def test_require_stage_ready_calls_preflight_with_train_purpose_first(self):
        order = []

        def preflight(*args, **kwargs):
            order.append(('preflight', args, kwargs))

        def gaps(difficulty):
            order.append(('gaps', difficulty, {}))
            return []

        with mock.patch('ordr.eval_preflight.require_eval_ready', side_effect=preflight), \
                mock.patch('ordr.curriculum.stage_gaps', side_effect=gaps):
            curriculum.require_stage_ready(Difficulty.EASY)

        self.assertEqual(order[0][0], 'preflight', 'preflight must be the first call')
        self.assertEqual(order[0][1], ('curriculum.require_stage_ready', 'train'))
        self.assertEqual(order[0][2].get('difficulty'), Difficulty.EASY)
        self.assertTrue(all(step == 'gaps' for step, _a, _k in order[1:]))

    def test_require_stage_ready_propagates_the_preflight_refusal_unchanged(self):
        from ordr.eval_preflight import PreflightRefused
        with mock.patch('ordr.eval_preflight.require_eval_ready',
                        side_effect=PreflightRefused('production reset blocked: 1000')):
            with self.assertRaises(PreflightRefused) as ctx:
                curriculum.require_stage_ready(Difficulty.EASY)
        self.assertIn('production reset blocked: 1000', str(ctx.exception))

    def test_evaluate_stage_refuses_through_the_same_gate(self):
        with mock.patch('ordr.action_audit.families', return_value=OPEN_FAMILIES), \
                mock.patch('ordr.eval_preflight.require_eval_ready'), \
                mock.patch('ordr.curriculum._run', side_effect=AssertionError('must not run episodes')):
            with self.assertRaises(curriculum.CurriculumRefused):
                curriculum.evaluate_stage(Difficulty.EASY, [500], policy=object())


class Frontier(unittest.TestCase):
    def test_stages_are_only_reachable_through_the_prefix(self):
        gaps = {Difficulty.EASY: [], Difficulty.NORMAL: [('x', 'partial', ())], Difficulty.HARD: []}
        self.assertEqual(curriculum.frontier(gaps_for=lambda d: gaps.get(d, [])), Difficulty.EASY)

    def test_no_covered_stage_means_no_frontier(self):
        self.assertIsNone(curriculum.frontier(gaps_for=lambda d: [('x', 'partial', ())]))

    def test_all_covered_means_the_last_stage(self):
        self.assertEqual(curriculum.frontier(gaps_for=lambda d: []), Difficulty.NIGHTMARE)

    def test_evaluate_above_the_frontier_is_refused_even_with_no_own_gaps(self):
        gaps = {Difficulty.EASY: [], Difficulty.NORMAL: [('x', 'partial', ())], Difficulty.HARD: []}
        with mock.patch('ordr.eval_preflight.require_eval_ready'), \
                mock.patch('ordr.curriculum.stage_gaps', side_effect=lambda d: gaps.get(d, [])), \
                mock.patch('ordr.curriculum._run', side_effect=AssertionError('must not run episodes')):
            with self.assertRaises(curriculum.CurriculumRefused) as ctx:
                curriculum.evaluate_stage(Difficulty.HARD, [500], policy=object())
        self.assertIn('frontier', str(ctx.exception))


class EvaluateStageArithmetic(unittest.TestCase):
    def _evaluate(self, seeds, cell):
        calls = []
        with mock.patch('ordr.action_audit.families', return_value=FULL_FAMILIES), \
                mock.patch('ordr.eval_preflight.require_eval_ready'):
            rep = curriculum.evaluate_stage(Difficulty.EASY, seeds, policy=object(),
                                            runner=_runner(calls, cell=cell))
        return rep, calls

    def test_counts_and_rate(self):
        rep, calls = self._evaluate(list(range(500, 510)), set(range(500, 510)))
        self.assertEqual(rep['n'], 10)
        self.assertEqual(rep['clears'], 10)
        self.assertEqual(rep['ucz_rate'], 1.0)
        self.assertEqual([c[1] for c in calls], list(range(500, 510)))
        self.assertEqual({c[0] for c in calls}, {int(Difficulty.EASY)})

    def test_nine_of_ten_is_exactly_the_threshold(self):
        rep, _ = self._evaluate(list(range(500, 510)), set(range(500, 509)))
        self.assertEqual(rep['clears'], 9)
        self.assertEqual(rep['ucz_rate'], 0.9)
        self.assertTrue(curriculum.can_promote(Difficulty.EASY, rep['ucz_rate'], gaps=[]))

    def test_mean_rounds_and_per_seed(self):
        rep, _ = self._evaluate([500, 501], {500})
        self.assertEqual(len(rep['per_seed']), 2)
        self.assertEqual(rep['mean_rounds'], 40.0)
        self.assertEqual([r['seed'] for r in rep['per_seed']], [500, 501])
        self.assertEqual([r['unit_count_zero'] for r in rep['per_seed']], [True, False])
        self.assertAlmostEqual(rep['ucz_rate'], 0.5)

    def test_episodes_caps_the_seed_list(self):
        rep, calls = self._evaluate(list(range(500, 510)), set(range(500, 510)))
        calls.clear()
        with mock.patch('ordr.action_audit.families', return_value=FULL_FAMILIES), \
                mock.patch('ordr.eval_preflight.require_eval_ready'):
            rep = curriculum.evaluate_stage(Difficulty.EASY, list(range(500, 510)), policy=object(),
                                            episodes=3, runner=_runner(calls, cell=set(range(500, 510))))
        self.assertEqual(rep['n'], 3)
        self.assertEqual([c[1] for c in calls], [500, 501, 502])

    def test_empty_seed_list_is_refused(self):
        with self.assertRaises(ValueError):
            curriculum.evaluate_stage(Difficulty.EASY, [], policy=object())

    def test_contaminated_seeds_are_refused(self):
        with self.assertRaises(ValueError):
            curriculum.evaluate_stage(Difficulty.EASY, [0], policy=object())
        with self.assertRaises(ValueError):
            curriculum.evaluate_stage(Difficulty.EASY, [10000], policy=object())

    def test_report_carries_no_reward_or_bonus_terms(self):
        rep, _ = self._evaluate([500], {500})
        self.assertFalse({'reward', 'bonus', 'shaping', 'return'} & set(rep))
        for row in rep['per_seed']:
            self.assertFalse({'reward', 'bonus'} & set(row))


class UnitCountZero(unittest.TestCase):
    def test_win_with_zero_line_units(self):
        self.assertTrue(curriculum.unit_count_zero(_result(500, win=True, ucz=True)))

    def test_win_with_a_line_unit_left_is_not_unit_count_zero(self):
        self.assertFalse(curriculum.unit_count_zero(_result(500, win=True, ucz=False)))

    def test_loss_never_counts(self):
        self.assertFalse(curriculum.unit_count_zero(_result(500, win=False, ucz=True)))

    def test_env_shape_uses_the_live_line(self):
        class Env:
            lost = False
            r = 41
            end_round = 41
            line = []

        self.assertTrue(curriculum.unit_count_zero(Env()))
        Env.line = [object()]
        self.assertFalse(curriculum.unit_count_zero(Env()))
        Env.line = []
        Env.r = 40
        self.assertFalse(curriculum.unit_count_zero(Env()), 'reaching the end round is part of the win')

    def test_unknown_object_is_a_type_error(self):
        with self.assertRaises(TypeError):
            curriculum.unit_count_zero(object())


class RunCurriculum(unittest.TestCase):
    def test_refuses_to_train_a_stage_with_open_gaps(self):
        calls = []
        with mock.patch('ordr.action_audit.families', return_value=OPEN_FAMILIES), \
                mock.patch('ordr.eval_preflight.require_eval_ready'):
            rep = curriculum.run_curriculum(object(), holdout_seeds=[500, 501],
                                            runner=_runner(calls, cell={500, 501}))
        self.assertEqual(calls, [], 'no episode may run on an ungated stage')
        self.assertEqual(len(rep['stages']), 1)
        self.assertEqual(rep['promoted'], [])
        self.assertIn('story_portal', rep['stages'][0]['refusal'])
        self.assertFalse(rep['stages'][0]['promoted'])

    def test_refusal_reason_from_preflight_is_surfaced(self):
        from ordr.eval_preflight import PreflightRefused
        with mock.patch('ordr.action_audit.families', return_value=FULL_FAMILIES), \
                mock.patch('ordr.eval_preflight.require_eval_ready',
                           side_effect=PreflightRefused('fidelity blockers: quest: ...')):
            rep = curriculum.run_curriculum(object(), holdout_seeds=[500])
        self.assertEqual(rep['promoted'], [])
        self.assertIn('fidelity blockers', rep['stages'][0]['refusal'])

    def test_walks_the_ladder_when_every_stage_is_ready_and_clears(self):
        calls = []
        with mock.patch('ordr.action_audit.families', return_value=FULL_FAMILIES), \
                mock.patch('ordr.eval_preflight.require_eval_ready'):
            rep = curriculum.run_curriculum(object(), holdout_seeds=list(range(500, 510)),
                                            runner=_runner(calls, cell=set(range(500, 510))))
        self.assertEqual([r['difficulty'] for r in rep['stages']],
                         ['EASY', 'NORMAL', 'HARD', 'HELL', 'GOD', 'NIGHTMARE'])
        self.assertEqual(rep['promoted'], ['EASY', 'NORMAL', 'HARD', 'HELL', 'GOD'])
        self.assertEqual(rep['stopped_at'], 'NIGHTMARE')
        self.assertEqual(len(calls), 60)

    def test_max_stages_limits_the_walk(self):
        calls = []
        with mock.patch('ordr.action_audit.families', return_value=FULL_FAMILIES), \
                mock.patch('ordr.eval_preflight.require_eval_ready'):
            rep = curriculum.run_curriculum(object(), holdout_seeds=[500], max_stages=2,
                                            runner=_runner(calls, cell={500}))
        self.assertEqual([r['difficulty'] for r in rep['stages']], ['EASY', 'NORMAL'])
        self.assertEqual(rep['promoted'], ['EASY'])

    def test_stops_when_the_rate_is_below_the_threshold(self):
        calls = []
        with mock.patch('ordr.action_audit.families', return_value=FULL_FAMILIES), \
                mock.patch('ordr.eval_preflight.require_eval_ready'):
            rep = curriculum.run_curriculum(object(), holdout_seeds=list(range(500, 510)),
                                            runner=_runner(calls, cell=set(range(502, 510))))
        self.assertEqual([r['difficulty'] for r in rep['stages']], ['EASY'])
        self.assertEqual(rep['promoted'], [])
        self.assertEqual(rep['stages'][0]['evaluation']['clears'], 8)
        self.assertEqual(len(calls), 10, 'a stopped stage is not re-run on the next one')

    def test_holdout_seeds_outside_the_validation_split_are_refused(self):
        with mock.patch('ordr.action_audit.families', return_value=FULL_FAMILIES), \
                mock.patch('ordr.eval_preflight.require_eval_ready'):
            with self.assertRaises(ValueError):
                curriculum.run_curriculum(object(), holdout_seeds=[1000])


class NoShapingNoTeacher(unittest.TestCase):
    def test_module_imports_nothing_from_the_frozen_teacher(self):
        tree = ast.parse(SOURCE.read_text(encoding='utf-8'))
        for node in ast.walk(tree):
            if isinstance(node, (ast.Import, ast.ImportFrom)):
                names = [a.name for a in node.names] + [getattr(node, 'module', '') or '']
                for name in names:
                    self.assertNotIn('heuristic_teacher', name)

    def test_module_mentions_no_teacher_symbol_at_all(self):
        self.assertNotIn('heuristic_teacher', SOURCE.read_text(encoding='utf-8'))

    def test_module_never_imports_a_reward_constant(self):
        tree = ast.parse(SOURCE.read_text(encoding='utf-8'))
        for node in ast.walk(tree):
            if isinstance(node, ast.ImportFrom):
                for alias in node.names:
                    self.assertFalse(alias.name.startswith('REWARD'))

    def test_no_bonus_or_shaping_literal_in_the_runner(self):
        source = SOURCE.read_text(encoding='utf-8')
        for needle in ('REWARD_CLEAR', 'REWARD_DEFEAT', 'env.step('):
            self.assertNotIn(needle, source)


if __name__ == '__main__':
    unittest.main()
