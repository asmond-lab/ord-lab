"""Step42: advance/move_stop engine-external order evidence. Step43 relabels advance engine-approx."""
import unittest
from pathlib import Path

from ordr import action_audit as A
from ordr import orders as ORD
from ordr.eval_preflight import ENGINE_EXTERNAL_EVIDENCE, engine_approx_evidenced, family_gaps_for
from ordr.rules import Difficulty
from ordr.world import motion_fields


class OrderCitations(unittest.TestCase):
    def test_order_ids_match_jassdoc(self):
        self.assertEqual(ORD.ORDER_IDS['stop'], 851972)
        self.assertEqual(ORD.ORDER_IDS['move'], 851986)
        self.assertEqual(ORD.ORDER_IDS['attack'], 851983)
        self.assertEqual(ORD.ORDER_IDS['smart'], 851971)
        self.assertEqual(ORD.ORDER_IDS['patrol'], 851990)
        self.assertEqual(ORD.ORDER_IDS['holdposition'], 851993)
        self.assertTrue(ORD.ORDER_EVIDENCE['url'].startswith('http'))

    def test_docs_and_preflight_entry(self):
        docs = Path('docs/engine-external-evidence.md').read_text(encoding='utf-8')
        self.assertIn('## Step42: unit orders / movement', docs)
        self.assertIn('851972', docs)
        self.assertIn('engine-external:jassdoc-order-ids', ENGINE_EXTERNAL_EVIDENCE)
        self.assertTrue(ENGINE_EXTERNAL_EVIDENCE['engine-external:jassdoc-order-ids']['url'].startswith('http'))

    def test_umvs_from_map_w3u(self):
        # any known unit with motion fields
        from ordr.episode import UV
        raw = next(iter(UV))
        f = motion_fields(raw)
        self.assertIn('umvs', f)
        self.assertIn('war3map.w3u', f['source'])


class FamilyStatus(unittest.TestCase):
    def test_advance_is_engine_approx_and_move_stop_stays_partial(self):
        fams = {x['stable_id']: x for x in A.families()}
        gaps = {sid: rem for sid, fid, rem in family_gaps_for(Difficulty.EASY, 'off')}
        self.assertEqual(fams['advance']['fidelity'], 'engine-approx')  # step43: acquisition is the only residual
        self.assertTrue(engine_approx_evidenced(fams['advance']))
        self.assertNotIn('advance', gaps)
        self.assertEqual(fams['move_stop']['fidelity'], 'partial')
        self.assertIn('move_stop', gaps)
        rem = ' '.join(gaps['move_stop'])
        self.assertIn('pathing', rem)
        self.assertIn('attack/patrol/smart', rem)


if __name__ == '__main__':
    unittest.main()
