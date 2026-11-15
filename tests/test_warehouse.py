"""warehouse: Pho MW gate (:24505-:24527) and A07Y/A0TJ branches (:32072-:32091, :55750-:55767)."""
import sys
import unittest

sys.path.insert(0, '.')

from ordr import warehouse as W
from ordr import episode as ep
from ordr.objects import UNPACK
from ordr.world import rects

SCRIPT = (UNPACK / 'war3map-recovered.j').read_bytes()


class WarehouseCitations(unittest.TestCase):
    def test_every_citation_resolves(self):
        for key, snippet in W.CITATIONS.items():
            with self.subTest(citation=key):
                self.assertIn(snippet.encode('utf8'), SCRIPT, key)

    def test_rect_tables_match_the_jass_rects(self):
        r = rects()
        for pid, name in enumerate(('Ri', 'Xi', 'gi', 'Zi')):
            self.assertEqual(r[name]['rect'], W.MW_SWITCH[pid], name)
        for pid, name in enumerate(('gh', 'Zh', 'uh', 'Yh')):
            self.assertEqual(r[name]['rect'], W.WH_PEN[pid], name)
        for pid, name in enumerate(('Wc', 'Ac', 'pc', 'vc')):
            self.assertEqual(r[name]['rect'], W.EW_EXTERIOR[pid], name)


class PhoGate(unittest.TestCase):
    def test_selected_unit_must_be_inside_the_players_mw_rect(self):
        inside = W.rect_center(W.MW_SWITCH[0])
        self.assertTrue(W.pho_gate(0, inside)['allowed'])
        self.assertFalse(W.pho_gate(0, (0.0, 0.0))['allowed'])
        self.assertEqual(W.pho_gate(0, (0.0, 0.0))['reason'], 'outside_mw_rect')

    def test_other_player_rect_does_not_admit(self):
        inside_p1 = W.rect_center(W.MW_SWITCH[1])
        self.assertFalse(W.pho_gate(0, inside_p1)['allowed'])
        self.assertTrue(W.pho_gate(1, inside_p1)['allowed'])

    def test_only_the_h06j_switch_unit_may_toggle(self):
        inside = W.rect_center(W.MW_SWITCH[0])
        self.assertFalse(W.pho_gate(0, inside, selected_raw='h003')['allowed'])
        self.assertEqual(W.pho_gate(0, inside, selected_raw='h003')['reason'], 'not_switch_unit')

    def test_toggle_flips_ao_and_names_the_effect(self):
        inside = W.rect_center(W.MW_SWITCH[2])
        off = W.pho_toggle(False, 2, inside)
        self.assertTrue(off['allowed'])
        self.assertTrue(off['ao_after'])
        self.assertIn('OFF', off['message'])
        self.assertEqual(off['animation'], 'death')
        on = W.pho_toggle(True, 2, inside)
        self.assertFalse(on['ao_after'])
        self.assertIn('ON', on['message'])

    def test_blocked_gate_never_flips(self):
        out = W.pho_toggle(False, 0, (0.0, 0.0))
        self.assertFalse(out['allowed'])
        self.assertFalse(out['ao_after'])


class AbilityBranches(unittest.TestCase):
    def test_undead_a07y_goes_to_the_pen_and_swaps_to_a0tj(self):
        out = W.wnf_branch(0, undead=True)
        cx, cy = W.rect_center(W.WH_PEN[0])
        self.assertEqual(out['destination'], (cx, cy - 225.0))
        self.assertEqual(out['destination'], (-4768.0, 3007.0))
        self.assertEqual(out['add_ability'], 'A0TJ')
        self.assertTrue(out['remove_cast_ability'])
        self.assertEqual(out['order'], 'holdposition')

    def test_non_undead_a07y_goes_to_the_ew_exterior_without_swapping(self):
        out = W.wnf_branch(0, undead=False)
        self.assertEqual(out['branch'], 'non_undead_exterior')
        self.assertEqual(out['destination'], (6144.0, 3712.0))
        self.assertIsNone(out['add_ability'])
        self.assertFalse(out['remove_cast_ability'])
        self.assertEqual(W.wnf_branch(1, False)['destination'], (7424.0, 3712.0))
        self.assertEqual(W.wnf_branch(2, False)['destination'], (6144.0, 2432.0))
        self.assertEqual(W.wnf_branch(3, False)['destination'], (7424.0, 2432.0))

    def test_a0tj_does_nothing_to_non_undead_and_restores_a07y_for_undead(self):
        self.assertEqual(W.jnf_branch(0, undead=False)['branch'], 'no_effect')
        out = W.jnf_branch(0, undead=True)
        self.assertEqual(out['destination'], (-4768.0, 3232.0))
        self.assertEqual(out['add_ability'], 'A07Y')

    def test_undead_classification_comes_from_w3u_utyp(self):
        self.assertTrue(W.is_undead_raw('h003'))
        self.assertFalse(W.is_undead_raw('h060'))
        self.assertFalse(W.is_undead_raw('h06J'))
        for raw in ep.UV:
            self.assertTrue(W.is_undead_raw(raw), raw)


if __name__ == '__main__':
    unittest.main()
