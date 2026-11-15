"""berry_shop: 베리 earn/spend, title shop aDo and skin shop TDo, all cited to war3map-recovered.j."""
import sys
import unittest

sys.path.insert(0, '.')

from ordr import berry as B
from ordr.objects import UNPACK

SCRIPT = (UNPACK / 'war3map-recovered.j').read_bytes()


class BerryCatalog(unittest.TestCase):
    def test_skin_costs_are_the_dE_rows(self):
        c = B.catalog()
        self.assertEqual([c[i]['cost'] for i in B.SKIN_IDS], [50, 50, 50, 100, 100, 100, 150])
        self.assertIn(b'call SaveInteger(dE,20,1,50)', SCRIPT)
        self.assertIn(b'call SaveInteger(dE,26,1,$96)', SCRIPT)

    def test_clear_titles_are_free_and_gated_by_clear_count(self):
        c = B.catalog()
        self.assertEqual([c[i]['cost'] for i in B.CLEAR_TITLE_IDS],
                         [5, 15, 25, 35, 70, 100, 150, 200, 250, 300, 350, 400])
        self.assertTrue(all(c[i]['kind'] == 0 for i in B.CLEAR_TITLE_IDS))
        self.assertIn(b'call SaveInteger(dE,38,1,$190)', SCRIPT)

    def test_berry_titles_are_kind_1_and_event_titles_kind_2(self):
        c = B.catalog()
        self.assertEqual({i: c[i]['cost'] for i in B.BERRY_TITLE_IDS}, {39: 30, 40: 100, 42: 500})
        self.assertTrue(all(c[i]['kind'] == 1 for i in B.BERRY_TITLE_IDS))
        self.assertTrue(all(c[i]['kind'] == 2 for i in B.NOT_PURCHASABLE))

    def test_save_code_restores_slot_four(self):
        self.assertIn(b'set gE[w5t]=S2I(V1o(w5t,4))', SCRIPT)
        self.assertEqual(B.save_code_berries(37), 37)


class TitleShop(unittest.TestCase):
    def test_clear_title_needs_the_clear_count_and_costs_no_berries(self):
        self.assertFalse(B.claim_title(27, clears=4, berries=999)['allowed'])
        out = B.claim_title(27, clears=5, berries=999)
        self.assertTrue(out['allowed'])
        self.assertEqual(out['cost'], 0)
        self.assertEqual(out['berries_after'], 999)

    def test_berry_title_spends_exactly_the_dE_cost(self):
        self.assertFalse(B.claim_title(42, berries=499)['allowed'])
        out = B.claim_title(42, berries=500)
        self.assertTrue(out['allowed'])
        self.assertEqual(out['cost'], 500)
        self.assertEqual(out['berries_after'], 0)

    def test_event_titles_are_never_purchasable(self):
        for tid in B.NOT_PURCHASABLE:
            with self.subTest(tid=tid):
                self.assertFalse(B.claim_title(tid, clears=10_000, berries=10_000)['allowed'])

    def test_account_gate_only_applies_to_the_five_event_titles(self):
        self.assertFalse(B.registered_ok(47, 0))
        self.assertTrue(B.registered_ok(47, 1))
        self.assertFalse(B.registered_ok(48, 4))
        self.assertTrue(B.registered_ok(48, 5))
        self.assertTrue(B.registered_ok(20, 0))
        self.assertIn(b'if iet==47 then', SCRIPT)
        self.assertIn(b'if IE[qQo]==dQo and fQo==tIo then', SCRIPT)


class SkinShop(unittest.TestCase):
    def test_skin_buy_spends_and_refuses_when_short(self):
        self.assertFalse(B.buy_skin(26, berries=149)['allowed'])
        out = B.buy_skin(26, berries=150)
        self.assertTrue(out['allowed'])
        self.assertEqual(out['berries_after'], 0)

    def test_owned_or_unknown_skin_is_refused(self):
        self.assertFalse(B.buy_skin(26, berries=999, owned=True)['allowed'])
        self.assertFalse(B.buy_skin(27, berries=999)['allowed'])

    def test_shop_is_a_player_choice(self):
        self.assertTrue(B.POLICY_ONLY)
        self.assertIn(b'local string ZDo=BlzGetTriggerSyncData()', SCRIPT)
        self.assertIn(b'local integer bDo=S2I(BlzGetTriggerSyncData())', SCRIPT)


class BerryEarns(unittest.TestCase):
    def test_ponegryph_pays_one_per_connected_player_unless_defeated(self):
        self.assertEqual(B.ponegryph_gain(True, False), 1)
        self.assertEqual(B.ponegryph_gain(True, True), 0)
        self.assertEqual(B.ponegryph_gain(False, False), 0)
        self.assertIn(b'if not Pp then', SCRIPT)

    def test_one_piece_pays_ten_only_on_the_last_map(self):
        self.assertEqual(B.one_piece_gain(0), 10)
        self.assertEqual(B.one_piece_gain(1), 0)
        self.assertIn(b'set gE[H5o]=gE[H5o]+10', SCRIPT)

    def test_clear_pays_cv_plus_bonuses(self):
        normal = B.clear_gain(3)
        self.assertEqual(normal['total'], 1)
        night = B.clear_gain(6)
        self.assertEqual(night['total'], 2)
        full = B.clear_gain(6, unit_count_zero=True, all_personal_missions=True)
        self.assertEqual(full['total'], 4)
        self.assertIn(b'set gE[O9o]=gE[O9o]+cv[O9o]', SCRIPT)
        self.assertIn(b'if Lp==6 and qp[O9o]==0 then', SCRIPT)
        self.assertIn(b'if dA[O9o*3] and dA[O9o*3+1] and dA[O9o*3+2]then', SCRIPT)

    def test_point_boxes_add_berries(self):
        self.assertEqual(B.point_box_berries(12), 12)
        self.assertIn(b'set gE[n5t]=gE[n5t]+S2I(vS[1])', SCRIPT)
        self.assertIn(b'set gE[p5t]=gE[p5t]+S2I(vS[1])', SCRIPT)


if __name__ == '__main__':
    unittest.main()
