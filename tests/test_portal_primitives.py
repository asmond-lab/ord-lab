"""Map-cited portal eligibility and destination primitives; no invented travel."""
import unittest
from ordr import portals

class PortalPrimitiveTests(unittest.TestCase):
    def test_story_entry_destination_is_player_pad_center(self):
        result = portals.evaluate_story_entry(player_id=0, has_locust=False, owner_slot=0, ct=0, la=0)
        self.assertTrue(result['allowed'])
        self.assertEqual(result['destination'], portals.rect_center(portals.STORY_PADS[0]))
        self.assertEqual(result['primitive'], 'FtF')
        self.assertEqual(result['order_after'], 'stop')

    def test_nonzero_ct_or_la_rejects_entry_without_destination(self):
        blocked = portals.evaluate_story_entry(player_id=1, has_locust=False, owner_slot=1, ct=1, la=0)
        self.assertFalse(blocked['allowed'])
        self.assertIsNone(blocked['destination'])
        self.assertEqual(blocked['reason'], 'boss_or_mission_unit_alive')
        also = portals.evaluate_story_entry(player_id=1, has_locust=False, owner_slot=1, ct=0, la=2)
        self.assertFalse(also['allowed'])
        self.assertIsNone(also['destination'])

    def test_locust_or_computer_owner_slots_are_rejected(self):
        locust = portals.evaluate_story_entry(player_id=0, has_locust=True, owner_slot=0, ct=0, la=0)
        p5 = portals.evaluate_story_entry(player_id=0, has_locust=False, owner_slot=5, ct=0, la=0)
        p6 = portals.evaluate_story_entry(player_id=0, has_locust=False, owner_slot=6, ct=0, la=0)
        go = portals.evaluate_story_entry(player_id=0, has_locust=False, owner_slot=0, owner_is_go=True, ct=0, la=0)
        for result in (locust, p5, p6, go):
            self.assertFalse(result['allowed'])
            self.assertIsNone(result['destination'])

    def test_return_portal_uses_start_location_and_stop(self):
        result = portals.evaluate_story_return(has_locust=False, owner_slot=2, start_xy=(100.0, -200.0))
        self.assertTrue(result['allowed'])
        self.assertEqual(result['destination'], (100.0, -200.0))
        self.assertEqual(result['primitive'], 'FtF')
        self.assertEqual(result['order_after'], 'stop')

    def test_ftf_final_position_is_destination_not_travel_time(self):
        snap = portals.ftf_snap(10.0, 20.0)
        self.assertEqual(snap['intermediate_x'], -10400.0)
        self.assertEqual(snap['final'], (10.0, 20.0))
        self.assertEqual(snap['order'], 'stop')
        self.assertIs(snap['models_travel_time'], False)
        self.assertIs(snap['issues_attack'], False)

    def test_command_target_classification_does_not_claim_unit_position(self):
        self.assertEqual(portals.classify_command_target(-3200.0, 4992.0), 'entry_p0')
        self.assertEqual(portals.classify_command_target(-6668.0, -3557.0), 'exit')
        self.assertEqual(portals.classify_command_target(-6768.0, -5072.0), 'oc')
        info = portals.classify_command_target_info(-3200.0, 4992.0)
        self.assertIs(info['is_unit_position'], False)
        self.assertEqual(info['region'], 'entry_p0')

    def test_entry_pad_and_oc_coords_match_recovered_rects(self):
        self.assertEqual(portals.ENTRY_REGIONS[0], (-3392.0, 4864.0, -3072.0, 5120.0))
        self.assertEqual(portals.STORY_PADS[0], (-7168.0, -4864.0, -7008.0, -4704.0))
        self.assertEqual(portals.EXIT_REGION, (-7072.0, -4064.0, -5920.0, -3552.0))
        self.assertEqual(portals.OC_RECT, (-6880.0, -5184.0, -6656.0, -4960.0))

    def test_story_route_walks_cited_rect_centers_only(self):
        route = portals.story_route(0, 300)
        legs = {leg['leg']: leg for leg in route['legs']}
        self.assertAlmostEqual(legs['lane_to_entry_region']['distance'], 2336.0, places=2)
        self.assertAlmostEqual(legs['story_pad_to_oc']['distance'], 430.52, places=2)
        self.assertAlmostEqual(legs['oc_to_exit_region']['distance'], 1292.93, places=2)
        self.assertTrue(legs['entry_region_to_story_pad']['teleport'])
        self.assertTrue(legs['exit_region_to_start_location']['teleport'])
        self.assertEqual(legs['entry_region_to_story_pad']['distance'], 0.0)
        self.assertAlmostEqual(route['walk_distance'], 4059.45, places=1)
        self.assertAlmostEqual(route['walk_seconds'], route['walk_distance'] / 300, places=6)
        self.assertIs(route['straight_line_not_pathing'], True)
        self.assertIs(route['models_attack'], False)
        self.assertEqual(route['unknown_legs'], ['start_location_to_lane'])

    def test_story_engage_seconds_charges_walk_before_story_damage(self):
        seconds = portals.story_engage_seconds(0, 300)
        self.assertAlmostEqual(seconds, (2336.0 + 430.52) / 300, places=3)
        self.assertAlmostEqual(seconds, 9.2217, places=3)

    def test_cited_route_story_track_is_explicit(self):
        from ordr.fidelity import FidelityConfig
        config = FidelityConfig('cited-route', 'on')
        provenance = config.provenance()
        self.assertEqual(provenance['story_track'], 'cited-route')
        self.assertIn('straight-line walk', provenance['story_status'])
        with self.assertRaises(ValueError):
            FidelityConfig('unknown-track', 'on')

    def test_story_route_pad_geometry_differs_per_player(self):
        near = portals.story_route(0, 300)
        far = portals.story_route(1, 300)
        pad0 = [leg for leg in near['legs'] if leg['leg'] == 'story_pad_to_oc'][0]['distance']
        pad1 = [leg for leg in far['legs'] if leg['leg'] == 'story_pad_to_oc'][0]['distance']
        self.assertAlmostEqual(pad0, 430.52, places=2)
        self.assertAlmostEqual(pad1, 407.29, places=2)

if __name__ == '__main__':
    unittest.main()
