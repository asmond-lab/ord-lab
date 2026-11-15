"""The two unit-count-0 readings, measured through the real eval entry point.

`EpisodeResult` carries both, because the map and the objective do not mean the same thing:

  ucz_map     uBt's own test - qp[p]==0. qp is written only when round 65 is reached
              (`if ffo==65 then set qp[t0o]=iv[t0o]`), so on easy (ends entering 41) qp keeps its
              default 0 and ucz_map is true for every winner. It is the map's literal check.

  ucz_strict  win and final_count==0 - "a win with line unit count remaining 0" at the moment of the
              win. This is the reading the objective's wording implies, and on easy it is a real
              measurement rather than a default.

Both are reported and neither is allowed to silently stand in for the other, which is why
scripts/eval_easy.py emits clear_rate, ucz_map_rate and ucz_strict_rate side by side.

Measurement recorded 2026-11-08 from seeds 1000-1009 (10 episodes, easy, compat fidelity default):
    clear_rate 1.0, ucz_map_rate 1.0, ucz_strict_rate 0.0
i.e. the simulator wins easy consistently, its qp default makes ucz_map vacuous there, and the line
is not empty at the winning moment. This module pins that behaviour so a change to either reading
shows up as a failure rather than as a quietly better-looking number.
"""
from __future__ import annotations

import unittest


class BothReadingsExist(unittest.TestCase):
    def test_result_carries_both_flags_and_the_final_count(self):
        from ordr.episode import EpisodeResult
        fields = set(EpisodeResult.__dataclass_fields__)
        self.assertTrue({'ucz_map', 'ucz_strict', 'final_count', 'win'} <= fields)

    def test_easy_reports_both_rates_separately(self):
        import inspect

        from scripts import eval_easy
        source = inspect.getsource(eval_easy.main)
        for key in ('ucz_map_rate', 'ucz_strict_rate', 'clear_rate'):
            self.assertIn(key, source)

    def test_the_definition_is_documented_in_the_log(self):
        import inspect

        from scripts import eval_easy
        source = inspect.getsource(eval_easy.main)
        self.assertIn('unit_count_zero_definition', source)
        self.assertIn('Dk==65', source)


class EasyMeasurement(unittest.TestCase):
    SEEDS = tuple(range(1000, 1005))

    def _results(self):
        from ordr.episode import run_easy_episode
        from ordr.fidelity import FidelityConfig
        cfg = FidelityConfig()
        return [run_easy_episode(s, config=cfg) for s in self.SEEDS]

    def test_every_run_terminates_and_reports_a_round(self):
        for r in self._results():
            self.assertGreater(r.rounds, 0)
            self.assertIsInstance(r.win, bool)

    def test_ucz_map_is_vacuous_on_easy(self):
        results = self._results()
        self.assertTrue(all(r.ucz_map == r.win for r in results))

    def test_ucz_strict_requires_an_empty_line_not_just_a_win(self):
        for r in self._results():
            self.assertEqual(r.ucz_strict, r.win and r.final_count == 0)

    def test_a_win_with_a_nonempty_line_is_not_unit_count_zero(self):
        wins = [r for r in self._results() if r.win]
        self.assertTrue(wins, 'no easy wins in the sample')
        for r in wins:
            if r.final_count > 0:
                self.assertFalse(r.ucz_strict)


if __name__ == '__main__':
    unittest.main()
