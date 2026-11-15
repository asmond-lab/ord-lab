"""hidden: cited 포네그리프 unlock gate, exact destructable HP from war3map.w3b, uncited legacy track."""
import sys
import unittest

sys.path.insert(0, '.')

from ordr import hidden as H
from ordr import episode as ep
from ordr.objects import UNPACK

SCRIPT = (UNPACK / 'war3map-recovered.j').read_bytes()


class HiddenCitations(unittest.TestCase):
    def test_every_citation_resolves(self):
        for key, snippet in H.CITATIONS.items():
            with self.subTest(citation=key):
                self.assertIn(snippet.encode('utf8'), SCRIPT, key)

    def test_unlock_is_the_shared_mission_counter_not_army_absence(self):
        self.assertEqual(H.SHARED_MISSIONS_REQUIRED, 7)
        self.assertTrue(H.hidden_unlocked(7))
        self.assertFalse(H.hidden_unlocked(6))
        self.assertEqual(H.LEGACY_ARMY_ABSENCE, 'uncited')
        from ordr.fidelity import FidelityConfig
        self.assertEqual(FidelityConfig().hidden_track, 'off')


class GlyphGate(unittest.TestCase):
    def test_needs_all_shared_missions_and_no_running_ritual(self):
        self.assertFalse(H.glyph_gate(unlocked=False, in_progress=False)['allowed'])
        self.assertFalse(H.glyph_gate(unlocked=True, in_progress=True)['allowed'])
        self.assertTrue(H.glyph_gate(unlocked=True, in_progress=False)['allowed'])

    def test_units_with_a_decode_ability_are_refused(self):
        for ab in H.GLYPH_ABILITIES:
            with self.subTest(ability=ab):
                out = H.glyph_gate(unlocked=True, in_progress=False, abilities={ab})
                self.assertFalse(out['allowed'])
                self.assertEqual(out['reason'], 'unit_has_decode_ability')

    def test_locust_units_are_refused(self):
        self.assertFalse(H.glyph_gate(unlocked=True, in_progress=False, locust=True)['allowed'])
        self.assertEqual(H.glyph_gate(unlocked=True, in_progress=False, locust=True)['reason'], 'locust')

    def test_duration_is_50_with_the_decoder_upgrade_else_150(self):
        self.assertEqual(H.glyph_duration(True), 50.0)
        self.assertEqual(H.glyph_duration(False), 150.0)
        self.assertEqual(H.glyph_gate(unlocked=True, in_progress=False)['duration'], 150.0)

    def test_success_pays_one_berry_per_connected_player(self):
        self.assertEqual(H.glyph_success(True)['berries_per_connected'], 1)
        self.assertEqual(H.glyph_success(False)['berries_per_connected'], 0)


class DestructableHp(unittest.TestCase):
    def test_w3b_hp_rows_are_the_hidden_target_constants(self):
        self.assertEqual(H.destructable_hp('B004'), 300000000.0)
        self.assertEqual(H.destructable_hp('B005'), 6500000.0)
        self.assertEqual(H.destructable_hp('B008'), 10000.0)
        self.assertEqual(H.destructable_hp('B009'), 1000000000.0)

    def test_hidden_targets_match_w3b(self):
        hp = H.hidden_destructable_hp()
        for name, raw in (('bell', 'B005'), ('door', 'B004'), ('ghosts', 'B008')):
            self.assertEqual(ep.HIDDEN_TARGETS[name][0], raw)
            self.assertEqual(ep.HIDDEN_TARGETS[name][1], hp[raw], name)

    def test_parser_reports_a_truncated_file(self):
        with self.assertRaises(ValueError):
            H.read_object_fields(b'\x02\x00\x00\x00')


if __name__ == '__main__':
    unittest.main()
