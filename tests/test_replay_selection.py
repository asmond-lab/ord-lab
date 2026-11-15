"""Selection and control-group reconstruction from W3G action records."""
import unittest
from ordr.replay_selection import PlayerSelectionState, apply_action, snapshot_for_order

class ReplaySelectionTests(unittest.TestCase):
    def test_select_mode_one_adds_without_dropping_prior_units(self):
        state = PlayerSelectionState()
        state = apply_action(state, {'id': 0x16, 'selectMode': 1, 'units': [(1, 10), (2, 20)]})
        state = apply_action(state, {'id': 0x16, 'selectMode': 1, 'units': [(3, 30)]})
        self.assertEqual(state.selection, frozenset([(1, 10), (2, 20), (3, 30)]))
        self.assertFalse(state.uncertain)

    def test_select_mode_two_removes_only_listed_handles(self):
        state = apply_action(PlayerSelectionState(), {'id': 0x16, 'selectMode': 1, 'units': [(1, 10), (2, 20), (3, 30)]})
        state = apply_action(state, {'id': 0x16, 'selectMode': 2, 'units': [(2, 20)]})
        self.assertEqual(state.selection, frozenset([(1, 10), (3, 30)]))

    def test_unknown_select_mode_marks_uncertain_and_does_not_invent_membership(self):
        state = apply_action(PlayerSelectionState(), {'id': 0x16, 'selectMode': 1, 'units': [(1, 10)]})
        state = apply_action(state, {'id': 0x16, 'selectMode': 99, 'units': [(9, 9)]})
        self.assertEqual(state.selection, frozenset([(1, 10)]))
        self.assertTrue(state.uncertain)
        self.assertIn('unknown_select_mode', state.uncertainty_reasons)

    def test_deselect_of_handle_not_in_selection_marks_uncertain(self):
        state = apply_action(PlayerSelectionState(), {'id': 0x16, 'selectMode': 1, 'units': [(1, 10)]})
        state = apply_action(state, {'id': 0x16, 'selectMode': 2, 'units': [(8, 8)]})
        self.assertEqual(state.selection, frozenset([(1, 10)]))
        self.assertTrue(state.uncertain)
        self.assertIn('deselect_missing_handle', state.uncertainty_reasons)

    def test_assign_group_does_not_change_selection_and_recall_restores_assigned_set(self):
        state = apply_action(PlayerSelectionState(), {'id': 0x16, 'selectMode': 1, 'units': [(1, 10), (2, 20)]})
        state = apply_action(state, {'id': 0x17, 'groupNumber': 1, 'units': [(1, 10), (2, 20)]})
        state = apply_action(state, {'id': 0x16, 'selectMode': 1, 'units': [(3, 30)]})
        self.assertEqual(state.selection, frozenset([(1, 10), (2, 20), (3, 30)]))
        state = apply_action(state, {'id': 0x18, 'groupNumber': 1})
        self.assertEqual(state.selection, frozenset([(1, 10), (2, 20)]))
        self.assertIsNone(state.subgroup_handle)

    def test_recall_of_never_assigned_group_is_empty_and_uncertain(self):
        state = apply_action(PlayerSelectionState(), {'id': 0x18, 'groupNumber': 4})
        self.assertEqual(state.selection, frozenset())
        self.assertTrue(state.uncertain)
        self.assertIn('unassigned_group_recall', state.uncertainty_reasons)

    def test_subgroup_records_network_handle_and_type_bytes_not_a_raw_unit_id(self):
        state = apply_action(PlayerSelectionState(), {
            'id': 0x19,
            'itemId': [104, 48, 49, 50],
            'object': [11, 22],
        })
        self.assertEqual(state.subgroup_handle, (11, 22))
        self.assertEqual(state.subgroup_type_bytes, (104, 48, 49, 50))
        self.assertEqual(state.selection, frozenset())

    def test_order_snapshot_uses_selection_at_command_time(self):
        state = apply_action(PlayerSelectionState(), {'id': 0x16, 'selectMode': 1, 'units': [(5, 6)]})
        snap = snapshot_for_order(state, {'id': 0x12, 'target': [-3200.0, 4992.0], 'orderId': [3, 0, 13, 0]})
        self.assertEqual(snap['selected_handles'], [(5, 6)])
        self.assertEqual(snap['order_hex'], '0xd0003')
        self.assertIs(snap['target_is_unit_position'], False)
        self.assertEqual(snap['selected_handle_kind'], 'network_tag')

    def test_presubselection_and_0x1b_do_not_mutate_or_taint_membership(self):
        # w3gjs@4.4.0 ActionParser.js case 0x1b: skip(1)+readNetTag
        # http://w3g.deepnode.de/files/w3g_actions.txt 0x1B Unknown [10 bytes] [APM-]
        # version_raw 10200 / build 7003 fixtures: flag is 1 or 2, often followed by 0x16/0x18
        state = apply_action(PlayerSelectionState(), {'id': 0x16, 'selectMode': 1, 'units': [(1, 10)]})
        state = apply_action(state, {'id': 0x1a})
        state = apply_action(state, {'id': 0x1b, 'object': [99, 99], 'flag': 1})
        self.assertEqual(state.selection, frozenset([(1, 10)]))
        self.assertFalse(state.uncertain)
        self.assertNotIn('unmodeled_select_unit_0x1b', state.uncertainty_reasons)

    def test_0x1c_0x1d_0x1e_do_not_mutate_unit_selection(self):
        state = apply_action(PlayerSelectionState(), {'id': 0x16, 'selectMode': 1, 'units': [(1, 10)]})
        for action in (
            {'id': 0x1c, 'item': [4, 5], 'flag': 4},
            {'id': 0x1d, 'hero': [7, 8]},
            {'id': 0x1e, 'slotNumber': 0, 'itemId': [1, 2, 3, 4]},
        ):
            state = apply_action(state, action)
            self.assertEqual(state.selection, frozenset([(1, 10)]))
            self.assertFalse(state.uncertain)

    def test_assigned_recall_recovers_membership_after_unknown_mode(self):
        state = apply_action(PlayerSelectionState(), {'id': 0x16, 'selectMode': 1, 'units': [(1, 10), (2, 20)]})
        state = apply_action(state, {'id': 0x17, 'groupNumber': 0, 'units': [(1, 10), (2, 20)]})
        state = apply_action(state, {'id': 0x16, 'selectMode': 99, 'units': [(9, 9)]})
        self.assertTrue(state.uncertain)
        state = apply_action(state, {'id': 0x1b, 'object': [3, 3], 'flag': 2})
        self.assertTrue(state.uncertain)
        self.assertEqual(state.selection, frozenset([(1, 10), (2, 20)]))
        state = apply_action(state, {'id': 0x18, 'groupNumber': 0})
        self.assertEqual(state.selection, frozenset([(1, 10), (2, 20)]))
        self.assertFalse(state.uncertain)
        self.assertEqual(state.uncertainty_reasons, ())

    def test_add_to_empty_selection_recovers_after_unassigned_recall(self):
        state = apply_action(PlayerSelectionState(), {'id': 0x18, 'groupNumber': 3})
        self.assertTrue(state.uncertain)
        state = apply_action(state, {'id': 0x16, 'selectMode': 1, 'units': [(4, 40)]})
        self.assertEqual(state.selection, frozenset([(4, 40)]))
        self.assertFalse(state.uncertain)
        self.assertEqual(state.uncertainty_reasons, ())

if __name__ == '__main__':
    unittest.main()
