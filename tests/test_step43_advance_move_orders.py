"""Step43: map-issued order inventory, the map's round clock, and umvs/ua1r provenance.

Every assertion here is a citation check against war3map-recovered.j or war3map.w3u;
none of it changes the env's action surface.
"""
import unittest
from pathlib import Path

from ordr import action_audit as A
from ordr import lane as LANE
from ordr import orders as ORD
from ordr.eval_preflight import engine_approx_evidenced, family_gaps_for
from ordr.rules import Difficulty
from ordr.objects import read_boss_unit_ids, read_round_unit_ids, read_unit_fields

UNPACK = Path(__file__).resolve().parents[1] / 'waves' / 'ordr-2331-rules' / 'unpack'
NEW_ENV = ('l0o', 'g0o', 'T0o', 'L0o', 'H0o', 'n0o')


class Inventory(unittest.TestCase):
    def test_counts_are_pinned(self):
        s = ORD.summary()
        self.assertEqual(s['total'], 571)
        self.assertEqual(s['distinct'], 35)
        self.assertEqual(s['control'], {'move': 33, 'stop': 105, 'attack': 21, 'attackonce': 1,
                                        'patrol': 0, 'smart': 0, 'holdposition': 51})
        self.assertEqual(tuple(s['never_issued_by_map']), ('patrol', 'smart'))

    def test_native_function_counts(self):
        self.assertEqual(ORD.summary()['by_native'], {
            'IssueImmediateOrder': 163, 'IssueTargetOrder': 145, 'IssuePointOrderById': 130,
            'IssueTargetOrderById': 55, 'IssuePointOrder': 29, 'IssueImmediateOrderById': 16,
            'IssueTargetOrderBJ': 10, 'IssuePointOrderByIdLoc': 9, 'IssuePointOrderLoc': 9,
            'IssueImmediateOrderBJ': 5,
        })

    def test_every_row_resolves_to_its_cited_line(self):
        lines = ORD.script_lines()
        for row in ORD.inventory():
            text = lines[row['line'] - 1]
            self.assertIn(row['native'] + '(', text, row)
            self.assertIn(row['order'], text, row)
            self.assertTrue(row['function'], row)  # a top-level function encloses every call

    def test_parser_ignores_the_issued_order_id_getter(self):
        # IssuedOrderId is a getter used by the round loop, not an Issue*Order call.
        self.assertEqual(sum(1 for row in ORD.inventory() if row['native'] == 'IssuedOrderId'), 0)
        self.assertGreater(len(ORD.script_lines()), 80000)

    def test_attack_orders_are_never_issued_by_the_round_loop(self):
        expected = [5234, 7313, 11883, 11894, 11899, 11903, 22145, 25137, 32595, 37787,
                    38859, 49942, 54317, 54864, 65062, 65080, 65410, 68540, 68945, 77607, 77634]
        self.assertEqual(ORD.call_lines('attack'), expected)
        self.assertEqual(ORD.call_lines('attackonce'), [17690])
        for row in ORD.inventory():
            if row['order'] in ('attack', 'attackonce'):
                self.assertNotIn(row['function'], NEW_ENV, row)

    def test_move_orders_are_the_rect_entry_triggers(self):
        lines = set(ORD.call_lines('move'))
        self.assertEqual(len(lines), 33)
        self.assertIn(19088, lines)  # LGt: Dc -> lc
        self.assertIn(9942, lines)   # Drt: -> Dc
        by_trigger = [row for row in ORD.inventory()
                      if row['order'] == 'move' and 'GetTriggerUnit()' in row['text']]
        self.assertEqual(len(by_trigger), 28)
        # the other five are ability-handler moves on a loaded unit (CFF :7957-:7993)
        self.assertEqual(sorted(row['line'] for row in ORD.inventory()
                                if row['order'] == 'move' and 'GetTriggerUnit()' not in row['text']),
                         [7957, 7966, 7975, 7984, 7993])


class RoundClock(unittest.TestCase):
    def test_every_clock_citation_resolves(self):
        self.assertEqual(ORD.clock_citation_failures(), [])

    def test_tick_budgets_and_seconds(self):
        self.assertEqual(ORD.round_ticks(1), 35)
        self.assertEqual(ORD.round_ticks(9), 35)
        self.assertEqual(ORD.round_ticks(10), 1)   # boss rounds spawn one boss (:28070)
        self.assertEqual(ORD.round_ticks(50), 1)
        self.assertEqual(ORD.round_ticks(51), 35)  # late system uk=35 (:18899)
        self.assertEqual(ORD.round_ticks(55), 35)
        self.assertEqual(ORD.round_ticks(65), 35)
        self.assertEqual(ORD.round_ticks(66), 35)  # budget unchanged; mv[66] has no w3u entry
        self.assertAlmostEqual(ORD.round_spawn_seconds(1), 17.5)
        self.assertAlmostEqual(ORD.round_spawn_seconds(10), 0.5)
        with self.assertRaises(ValueError):
            ORD.round_ticks(0)

    def test_known_step40_citations_are_still_the_map_text(self):
        lines = ORD.script_lines()
        self.assertEqual(lines[28078 - 1].strip(), 'set Tk=35')
        self.assertEqual(lines[58286 - 1].strip(), 'set Tk=Tk-1')
        self.assertEqual(lines[58329 - 1].strip(), 'call TriggerEvaluate(WQ)')
        self.assertEqual(lines[16553 - 1].strip(), 'call TriggerRegisterTimerEvent(Rk,.5,true)')
        self.assertEqual(lines[29348 - 1].strip(), 'call n0o()')

    def test_the_map_reads_player_stop_and_smart_orders(self):
        # one ability handler reacts to the player's issued order id.
        lines = ORD.script_lines()
        self.assertIn('GetIssuedOrderId()==OrderId("stop")', lines[6050 - 1])
        self.assertIn('GetIssuedOrderId()==OrderId("smart")', lines[6053 - 1])
        # ... and issued-order listeners are registered for the ability-unit trigger.
        self.assertIn('EVENT_UNIT_ISSUED_ORDER', lines[7869 - 1])


class MapDataProvenance(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.units = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())
        script = (UNPACK / 'war3map-recovered.j').read_bytes()
        cls.waves = read_round_unit_ids(script)
        cls.bosses = read_boss_unit_ids(script)

    def test_env_attack_range_comes_from_ua1r(self):
        from ordr.episode import make_attacker
        self.assertEqual(self.units['h003']['ua1r'], 420)
        self.assertEqual(make_attacker('h003').rng, 420.0)
        self.assertEqual(make_attacker('h007').rng, 420.0)

    def test_env_move_speed_comes_from_umvs(self):
        from ordr import episode
        from ordr.world import motion_fields
        self.assertEqual(self.units['h003']['umvs'], 522)
        self.assertEqual(motion_fields('h003')['umvs'], '522')
        self.assertEqual(episode._speed('h003'), 522.0)
        for raw in self.waves.values():
            self.assertEqual(self.units[raw]['umvs'], 300)

    def test_wave_units_have_no_attack_range_override(self):
        # Base SLK is not in the .w3x, so the wave's native attack range is NOT map data.
        for raw in list(self.waves.values()) + list(self.bosses.values()):
            self.assertNotIn('ua1r', self.units[raw], raw)
        self.assertEqual(self.units[self.waves[1]]['uacq'], 1.0)
        self.assertEqual(self.units[self.waves[5]]['uacq'], 5.0)

    def test_pathing_disabled_only_for_early_waves(self):
        lines = ORD.script_lines()
        self.assertEqual(LANE.PATHING_OFF.snippet, 'call SetUnitPathing(w0o,false)')
        self.assertIn(LANE.PATHING_OFF.snippet, lines[58317 - 1])
        self.assertEqual(LANE.MOVE_ORDER.snippet,
                         'call IssuePointOrder(GetTriggerUnit(),"move",cGt,PGt)')
        self.assertIn(LANE.MOVE_ORDER.snippet, lines[19088 - 1])
        # g0o (late waves) creates units at :52265 / :52277 and never disables pathing
        late = '\n'.join(lines[52212 - 1:52309])
        self.assertNotIn('SetUnitPathing', late)


class Documentation(unittest.TestCase):
    def test_docs_register_step43_engine_quotes(self):
        docs = Path('docs/engine-external-evidence.md').read_text(encoding='utf-8-sig')
        self.assertIn('## Step43: order inventory, round clock, acquisition semantics', docs)
        self.assertIn('engine-external:jassdoc-acquire-range', docs)
        self.assertIn('engine-external:jassdoc-prop-window', docs)
        self.assertIn(ORD.ACQUIRE_RANGE_EVIDENCE['quote'].split('.')[0], docs)

    def test_inventory_csv_artifact(self):
        csv_path = Path('scratch/step43/B/order_inventory.csv')
        self.assertTrue(csv_path.exists())
        self.assertEqual(len(csv_path.read_text(encoding='utf-8').splitlines()) - 1, 571)


class FamilyStatus(unittest.TestCase):
    def test_advance_is_engine_approx_and_move_stop_stays_partial(self):
        gaps = {sid: rem for sid, fid, rem in family_gaps_for(Difficulty.EASY, 'off')}
        fams = {x['stable_id']: x for x in A.families()}
        # step43: the map issues no lane attack orders, so the only residual is engine acquisition.
        self.assertEqual(fams['advance']['fidelity'], 'engine-approx')
        self.assertTrue(engine_approx_evidenced(fams['advance']))
        self.assertNotIn('advance', gaps)
        self.assertEqual(fams['move_stop']['fidelity'], 'partial')
        self.assertIn('move_stop', gaps)
        rem = ' '.join(gaps['move_stop'])
        self.assertIn('pathing', rem)
        self.assertIn('attack/patrol/smart', rem)


if __name__ == '__main__':
    unittest.main()
