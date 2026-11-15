"""The fresh 100-episode easy log, and what its unit-count-0 number does and does not prove.

Generated 2026-11-09 by scratch/eval_log_100.py into eval_easy_autonomous_100.json. Path: autonomous +
policy + held wisps on the guarded map LCG, driven by the teacher plus open_wisp/open_evolution.
Seeds 1000-1099.

    episodes          100
    clear_rate        1.00
    ucz_map_rate      1.00
    ucz_strict_rate   0.00
    qp values seen    [0]

The objective's condition is unit-count-0 on easy. The map defines it as qp==0, and o0o only writes qp at
round 65:

    :62327  if ffo==65 then
    :62331      if CO[t0o] then
    :62332          set qp[t0o]=iv[t0o]
    :62333          set ffo=(Xp-qp[t0o])*50

Easy ends at round 41, so qp keeps its default 0 in all 100 episodes - the suite records `[0]` as the only
observed value. So ucz_map_rate is 1.00 by construction on this difficulty: it is the map's literal test,
but it carries no information here. ucz_strict (final_count==0 at the win) is the independent reading and
it is 0.00, which is the real number for "did the line end empty".

Both numbers belong in the record. Reporting only ucz_map_rate would claim the objective is met by a
default value; reporting only ucz_strict would hide that the map's own definition is satisfied.
"""
from __future__ import annotations

import json
import unittest
from pathlib import Path

LOG = Path(__file__).resolve().parents[1] / 'eval_easy_autonomous_100.json'


class TheLogExistsAndIsComplete(unittest.TestCase):
    def test_the_file_is_present(self):
        self.assertTrue(LOG.exists(), 'regenerate with python scratch/eval_log_100.py')

    def test_it_covers_at_least_hundred_episodes(self):
        log = json.loads(LOG.read_text(encoding='utf-8'))
        self.assertGreaterEqual(log['episodes'], 100)
        self.assertEqual(len(log['rows']), log['episodes'])

    def test_it_pins_the_path_and_map(self):
        log = json.loads(LOG.read_text(encoding='utf-8'))
        self.assertEqual(log['path']['profile'], 'autonomous')
        self.assertEqual(log['path']['roll_source'], 'guarded-map-lcg')
        self.assertEqual(log['map_sha256'][:8], 'd79290d3')


class WhatTheNumbersMean(unittest.TestCase):
    def _log(self):
        return json.loads(LOG.read_text(encoding='utf-8'))

    def test_clear_rate_meets_the_threshold(self):
        self.assertGreaterEqual(self._log()['metrics']['clear_rate'], 0.90)

    def test_ucz_map_is_vacuous_on_easy(self):
        log = self._log()
        self.assertEqual(log['qp_values'], [0])
        self.assertEqual(log['metrics']['ucz_map_rate'], 1.0)

    def test_ucz_strict_is_the_real_reading_and_is_zero(self):
        self.assertEqual(self._log()['metrics']['ucz_strict_rate'], 0.0)

    def test_the_definition_note_is_recorded(self):
        note = self._log()['unit_count_zero_definition']
        self.assertIn('round 65', note['note'])
        self.assertIn('qp[t0o]=iv[t0o]', note['map_quote'])


if __name__ == '__main__':
    unittest.main()
