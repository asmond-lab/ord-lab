"""Invariants for complete-replay train-candidate datasets."""
import unittest
from ordr.replay_dataset import check_invariants


def _record(**changes):
    base = {
        'label': 'LastReplay',
        'sha256': '3846eee526d16a3930b3d103dc86ea1914d01e6dd07009f308d67f6e4533103f',
        'split_unit': 'complete_replay',
        'header_replay_length_ms': 2230050,
        'parsed_clock_ms': 2230050,
        'clock_discrepancy_ms': 0,
        'confidence_counts': {'confident': 1, 'uncertain': 0},
        'actions': [{
            'target_is_unit_position': False,
            'selected_handle_kind': 'network_tag',
            'selected_handles': [[1, 2]],
            'uncertain': False,
            'eligibility': {'story_entry': 'UNKNOWN', 'story_return': 'UNKNOWN'},
        }],
    }
    base.update(changes)
    return base


class ReplayDatasetInvariantTests(unittest.TestCase):
    def test_accepts_unknown_eligibility_and_network_tags(self):
        result = check_invariants(_record())
        self.assertTrue(result['ok'], result['errors'])
        self.assertEqual(result['confident'], 1)
        self.assertEqual(result['uncertain'], 0)

    def test_rejects_fabricated_ct_or_numeric_gold(self):
        record = _record()
        record['actions'][0]['ct'] = 0
        record['actions'][0]['gold'] = 100
        result = check_invariants(record)
        self.assertFalse(result['ok'])
        self.assertTrue(any('fabricated_ct' in error or 'fabricated_gold' in error for error in result['errors']))

    def test_rejects_treating_command_target_as_unit_position(self):
        record = _record()
        record['actions'][0]['target_is_unit_position'] = True
        result = check_invariants(record)
        self.assertFalse(result['ok'])
        self.assertIn('row_0_target_treated_as_position', result['errors'])
