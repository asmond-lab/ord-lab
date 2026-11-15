"""Legal-action masks derived only from existing episode fields."""
import unittest


class ActionInterfaceTests(unittest.TestCase):
    def test_portals_unknown_when_positions_or_ct_absent(self):
        from ordr.action_interface import legal_action_mask
        mask = legal_action_mask(story_track='off', has_lane_targets=True)
        self.assertEqual(mask['portal_story_entry'], 'UNKNOWN')
        self.assertEqual(mask['portal_story_return'], 'UNKNOWN')
        self.assertEqual(mask['story_attack'], 'forbidden')
        self.assertEqual(mask['attack_in_range_lane'], 'allowed')

    def test_optimistic_story_does_not_claim_attack_on_arrival(self):
        from ordr.action_interface import legal_action_mask
        mask = legal_action_mask(story_track='optimistic-zero-travel', has_lane_targets=False)
        self.assertEqual(mask['story_attack'], 'UNKNOWN')
        self.assertEqual(mask['attack_in_range_lane'], 'unavailable')
        self.assertEqual(mask['portal_story_entry'], 'UNKNOWN')
