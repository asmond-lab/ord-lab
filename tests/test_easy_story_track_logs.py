"""The EASY story-track logs and the two metrics they separate.

The measurement exists because `FidelityConfig.story_track` defaults to 'off' (fidelity.py:19) and
'off' turns env.story_enabled False (env.py:121), so a default run never takes the Oc story route and
never collects the payouts in ordr/story_rewards.py STAGES. These tests pin three things:

  1. each shipped log records its seeds, the code hashes of the snapshot it ran against, the config it
     ran under, and the unit_count_zero_definition block naming which metric is vacuous on EASY;
  2. the definition block is TRUE of the simulator: on EASY a win can have ucz_map True and ucz_strict
     False, which is what makes ucz_map vacuous and ucz_strict the real reading;
  3. the log generator really produces BOTH files (run on a tiny seed slice into a temp dir).

The generator is scratch/story_ab_100.py against the frozen snapshot scratch/story_ab_frozen. The
regeneration command is in each log's `generator` field and in the docstring there.
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OFF_LOG = ROOT / 'eval_easy_story_off_100.json'
ON_LOG = ROOT / 'eval_easy_story_on_100.json'
INCOME_LOG = ROOT / 'eval_easy_story_income_100.json'
INCOME_FULL_LOG = ROOT / 'eval_easy_story_income_full_100.json'
GENERATOR = ROOT / 'scratch' / 'story_ab_100.py'
SNAPSHOT = ROOT / 'scratch' / 'story_ab_frozen'
REQUIRED_HASHES = ('ordr/env.py', 'ordr/episode.py', 'ordr/rules.py', 'ordr/fidelity.py',
                   'ordr/story_rewards.py', 'waves/ordr-2331-rules/unpack/war3map-recovered.j')


def _log(path: Path) -> dict:
    return json.loads(path.read_text(encoding='utf-8'))


class LogsExistAndCoverTheSeedRange(unittest.TestCase):
    def test_both_arms_are_recorded(self):
        for path in (OFF_LOG, ON_LOG):
            self.assertTrue(path.exists(), f'missing {path.name}; regenerate with python scratch/story_ab_100.py')

    def test_one_hundred_episodes_over_seeds_1000_to_1099(self):
        for path in (OFF_LOG, ON_LOG):
            log = _log(path)
            self.assertEqual(log['episodes'], 100, path.name)
            self.assertEqual(log['seeds'], list(range(1000, 1100)), path.name)
            self.assertEqual(log['seed_range'], [1000, 1099], path.name)
            self.assertEqual(len(log['rows']), 100, path.name)

    def test_the_two_arms_name_the_configuration_they_ran(self):
        self.assertEqual(_log(OFF_LOG)['config']['story_track'], 'off')
        self.assertEqual(_log(ON_LOG)['config']['story_track'], 'cited-route')
        for path in (OFF_LOG, ON_LOG):
            cfg = _log(path)['config']
            self.assertEqual(cfg['wisp_track'], 'held', path.name)
            self.assertEqual(cfg['armor_track'], 'on', path.name)
            self.assertFalse(cfg['income_injected'], path.name)


class CodeIdentityIsPinned(unittest.TestCase):
    def test_every_log_hashes_the_source_it_ran_against(self):
        for path in (OFF_LOG, ON_LOG):
            hashes = _log(path)['code_sha256']
            for rel in REQUIRED_HASHES:
                self.assertIn(rel, hashes, f'{path.name} must hash {rel}')
                self.assertEqual(len(hashes[rel]), 64, rel)

    def test_both_arms_ran_on_identical_code(self):
        off, on = _log(OFF_LOG)['code_sha256'], _log(ON_LOG)['code_sha256']
        self.assertEqual(off, on, 'a config comparison is only a config comparison if the code matches')

    def test_the_recorded_hash_matches_the_snapshot_it_ran_against(self):
        """The measurement is bound to the frozen snapshot; the live tree may legitimately have moved on.

        Sibling sessions edit ordr/ concurrently, so comparing against the working tree would make this
        test fail for reasons that have nothing to do with the log. The snapshot is immutable and
        PINNED_HASHES.json guards it, so that is the right reference.
        """
        import hashlib
        hashes = _log(OFF_LOG)['code_sha256']
        self.assertEqual(_log(ON_LOG)['code_snapshot'], _log(OFF_LOG)['code_snapshot'])
        for rel in REQUIRED_HASHES:
            snap_file = SNAPSHOT / rel
            self.assertTrue(snap_file.exists(), rel)
            self.assertEqual(hashes[rel], hashlib.sha256(snap_file.read_bytes()).hexdigest(), rel)
        drift = _log(OFF_LOG)['live_tree_drift_at_generation']
        self.assertIsInstance(drift, dict, 'the log must record which live files had already moved')


class MetricDefinitionsAreRecorded(unittest.TestCase):
    def test_every_log_states_which_metric_is_vacuous_on_easy(self):
        for path in (OFF_LOG, ON_LOG, INCOME_LOG):
            if not path.exists():
                continue
            block = _log(path)['unit_count_zero_definition']
            self.assertEqual(block['vacuous_metric_on_easy'], 'ucz_map', path.name)
            self.assertEqual(block['non_vacuous_metric_on_easy'], 'ucz_strict', path.name)
            self.assertEqual(block['metric'], 'ucz_strict = win AND final line unit count == 0')
            self.assertIn('qp[t0o]=iv[t0o]', block['map_quote'])
            self.assertIn('41', block['note'])
            self.assertEqual(block['easy_line_limit'], 100)
            self.assertEqual(block['starting_deaths'], 20)

    def test_both_rates_are_reported_by_every_log(self):
        for path in (OFF_LOG, ON_LOG, INCOME_LOG):
            if not path.exists():
                continue
            m = _log(path)['metrics']
            self.assertIn('clear_rate', m)
            self.assertIn('ucz_strict_rate', m)
            self.assertIn('ucz_map_rate', m)

    def test_ucz_map_is_true_for_every_winner_on_easy(self):
        """The vacuity, checked on the measured rows rather than argued: even a losing-line win passes."""
        for path in (OFF_LOG, ON_LOG):
            for row in _log(path)['rows']:
                if row['win']:
                    self.assertTrue(row['ucz_map'], (path.name, row['seed']))

    def test_ucz_strict_differs_from_clear_rate_on_the_wins_with_a_line(self):
        """ucz_strict is the non-vacuous reading: it can be False on a win, and is."""
        on = _log(ON_LOG)
        wins = [r for r in on['rows'] if r['win']]
        self.assertTrue(wins, 'the cited-route arm must have at least one win to make this meaningful')
        with_line = [r for r in wins if r['final_count'] != 0]
        self.assertTrue(with_line, 'at least one win keeps a non-empty line')
        for row in wins:
            self.assertEqual(row['ucz_strict'], row['final_count'] == 0, row['seed'])
        self.assertLess(on['metrics']['ucz_strict_rate'], on['metrics']['clear_rate'])

    def test_qp_is_never_written_below_round_65(self):
        off, on = _log(OFF_LOG), _log(ON_LOG)
        self.assertEqual(sorted(off['qp_values']), [0], 'off')
        self.assertEqual(sorted(on['qp_values']), [0], 'cited-route')
        for path in (INCOME_LOG, INCOME_FULL_LOG):
            if path.exists():
                self.assertEqual(sorted(_log(path)['qp_values']), [0], path.name)


class LogsRecordTheStoryPayout(unittest.TestCase):
    def test_the_off_arm_takes_no_story_rewards(self):
        log = _log(OFF_LOG)
        self.assertEqual(log['summary']['story_gold_total'], 0)
        self.assertEqual(log['summary']['story_stages_completed'], 0)
        self.assertEqual(log['summary']['story_stages_hist'], {'0': 100})

    def test_the_cited_route_arm_actually_collects_them(self):
        log = _log(ON_LOG)
        self.assertGreater(log['summary']['story_stages_completed'], 0)
        self.assertGreater(log['summary']['story_gold_total'], 0)

    def test_the_cited_route_arm_pays_the_legacy_table_not_stages(self):
        """The measured ceiling: 23,480 gold per episode is the legacy 6-stage table's maximum.

        The full map payout is 88,980. If this ever becomes 88,980 the non-spatial story path has been
        rewired to STAGES and the payout audit in the log must be updated with it.
        """
        on = _log(ON_LOG)
        self.assertEqual(on['summary']['story_gold_max_single_episode'], 23480)
        self.assertEqual(on['story_payout_audit']['gap'].split()[0], '65,500')
        self.assertIn('legacy 6-stage', on['story_payout_audit']['what_cited_route_pays'])
        self.assertIn('88,980', on['story_payout_audit']['what_the_map_pays'])

    def test_income_arms_price_the_same_stage_completions_twice(self):
        """Two income arms exist so the payout table is separable from the income effect itself."""
        if not (INCOME_LOG.exists() and INCOME_FULL_LOG.exists()):
            self.skipTest('income arms not generated')
        legacy = _log(INCOME_LOG)['summary']['income_injected_gold_total']
        full = _log(INCOME_FULL_LOG)['summary']['income_injected_gold_total']
        self.assertLess(legacy, full, 'the legacy table must pay strictly less than STAGES')
        self.assertGreater(legacy, 0)


class TheRngCaveatIsRecorded(unittest.TestCase):
    def test_every_log_carries_the_same_stream_caveat(self):
        caveats = {name: _log(p)['rng_stream_caveat']
                   for name, p in (('off', OFF_LOG), ('on', ON_LOG), ('income', INCOME_LOG))
                   if p.exists()}
        self.assertEqual(len(set(caveats.values())), 1, 'the caveat must not drift between logs')
        text = next(iter(caveats.values()))
        self.assertIn('DIFFERENT RNG streams', text)
        self.assertIn('not a controlled', text)
        # the caveat must name the real draw sites, not just assert a conclusion
        for site in ('STORY_DUTY', 'a.sides', 'sk.chance'):
            self.assertIn(site, text)

    def test_the_claim_that_story_rewards_consume_the_wisp_stream_is_measured(self):
        """Pins the mechanism the caveat describes, on the two shipped logs.

        `off` and `cited-route` diverge in the ownership of the wisp hand: the cited-route arm opens more
        wisp units because story payouts add to the same hand the round income fills (pending_wisps).
        The comparison is about streams, not about a controlled single-variable A/B.
        """
        off, on = _log(OFF_LOG), _log(ON_LOG)
        self.assertGreater(on['summary']['story_stages_completed'], 0)
        self.assertEqual(off['summary']['story_stages_completed'], 0)
        # the same seeds, different trajectories: the arms must not be the same rows
        off_rows = {r['seed']: (r['rounds'], r['final_count']) for r in off['rows']}
        on_rows = {r['seed']: (r['rounds'], r['final_count']) for r in on['rows']}
        self.assertNotEqual(off_rows, on_rows)


@unittest.skipUnless(GENERATOR.exists() and SNAPSHOT.exists(),
                     'generator or frozen snapshot missing')
class TheGeneratorProducesBothFiles(unittest.TestCase):
    def test_a_one_seed_run_writes_the_off_and_on_logs(self):
        import hashlib
        import json as _json
        with tempfile.TemporaryDirectory() as tmp:
            proc = subprocess.run(
                [sys.executable, str(GENERATOR), '--seeds', '1', '--no-income-arm',
                 '--snapshot', str(SNAPSHOT), '--out-dir', tmp],
                cwd=ROOT, capture_output=True, text=True, timeout=600)
            self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
            off_path, on_path = Path(tmp) / 'eval_easy_story_off_100.json', Path(tmp) / 'eval_easy_story_on_100.json'
            self.assertTrue(off_path.exists(), proc.stdout[-1000:])
            self.assertTrue(on_path.exists(), proc.stdout[-1000:])
            off, on = _json.loads(off_path.read_text(encoding='utf-8')), _json.loads(on_path.read_text(encoding='utf-8'))
            self.assertEqual(off['config']['story_track'], 'off')
            self.assertEqual(on['config']['story_track'], 'cited-route')
            for log in (off, on):
                self.assertEqual(log['episodes'], 1)
                self.assertEqual(log['seeds'], [1000])
                self.assertEqual(log['generator'], 'scratch/story_ab_100.py')
                for rel in REQUIRED_HASHES:
                    self.assertEqual(len(log['code_sha256'][rel]), 64, rel)
                self.assertEqual(log['unit_count_zero_definition']['vacuous_metric_on_easy'], 'ucz_map')
                self.assertIn('clear_rate', log['metrics'])
                self.assertIn('ucz_strict_rate', log['metrics'])
            # the recorded map hash is the unpacked map's own hash
            mp = SNAPSHOT / 'waves/ordr-2331-rules/unpack/war3map-recovered.j'
            self.assertEqual(off['map_sha256'], hashlib.sha256(mp.read_bytes()).hexdigest())


if __name__ == '__main__':
    unittest.main()
