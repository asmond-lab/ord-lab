"""Step35 / user decision 2026-11-10 04:41 KST: train/eval entries refuse unless every action family that can arise
at the declared difficulty/mode is 'full' in ordr.action_audit.families()."""
import unittest
from unittest.mock import patch

from ordr import action_audit as AA
from ordr import eval_preflight as EP
from ordr.rules import Difficulty


def fam(sid, fid, remaining=()):
    return {'stable_id': sid, 'fidelity': fid, 'remaining_unmodelled': list(remaining)}


class FamilyGate(unittest.TestCase):
    def test_today_easy_is_refused_for_non_full_families(self):
        gaps = EP.family_gaps_for(Difficulty.EASY)
        self.assertTrue(gaps)
        with patch.object(EP, '_probe_production_reset', return_value=[]):
            for d in (Difficulty.EASY, Difficulty.NORMAL, Difficulty.NIGHTMARE):
                with self.subTest(d=d), self.assertRaises(EP.PreflightRefused) as cm:
                    EP.require_eval_ready('unit', 'train', difficulty=d)
                self.assertIn('action families not full', str(cm.exception))

    def test_count_matches_the_audit(self):
        fams = AA.families()
        nonfull = [f['stable_id'] for f in fams if f['fidelity'] in ('partial', 'unsupported', 'unknown')]
        self.assertEqual([g[0] for g in EP.family_gaps_for(None)], nonfull)
        self.assertLessEqual(len(EP.family_gaps_for(Difficulty.EASY)), len(nonfull))

    def test_all_full_passes_and_one_gap_refuses(self):
        full = [fam('a', 'full'), fam('b', 'alias'), fam('c', 'passive')]
        self.assertEqual(EP.family_gaps_for(Difficulty.EASY, families=full), [])
        for bad in (fam('d', 'partial', ['x']), fam('e', 'unsupported'), fam('f', 'unknown'), fam('g', 'partial')):
            with self.subTest(bad=bad['stable_id']):
                self.assertEqual(len(EP.family_gaps_for(Difficulty.EASY, families=full + [bad])), 1)
        with patch.object(EP, '_probe_production_reset', return_value=[]), \
             patch.object(AA, 'families', return_value=full):
            self.assertIsNone(EP.require_eval_ready('unit', 'train', difficulty=Difficulty.EASY))
        with patch.object(EP, '_probe_production_reset', return_value=[]), \
             patch.object(AA, 'families', return_value=full + [fam('d', 'partial', ['x'])]):
            with self.assertRaises(EP.PreflightRefused):
                EP.require_eval_ready('unit', 'train', difficulty=Difficulty.EASY)

    def test_isekai_only_remainder_is_out_of_scope_only_without_isekai(self):
        only_dx = [fam('p', 'partial', ['dx(이세계) Hx/IUt/wnF branches', 'RDUN x14 (isekai-only)'])]
        mixed = [fam('q', 'partial', ['dx(이세계) stock branch', 'I009 item drop/trade'])]
        self.assertEqual(EP.family_gaps_for(Difficulty.EASY, 'off', families=only_dx), [])
        self.assertEqual(len(EP.family_gaps_for(Difficulty.NIGHTMARE, 'isekai', families=only_dx)), 1)
        self.assertEqual(len(EP.family_gaps_for(None, families=only_dx)), 1)          # undeclared = strict
        self.assertEqual(EP.family_gaps_for(Difficulty.EASY, families=mixed)[0][2], ('I009 item drop/trade',))
        # a packed entry keeps its non-isekai parts (parenthesised commas do not split)
        packed = [fam('r', 'partial', ['A0BV (unique dig stack Jv), A0MA (sco, disabled unless dx), dx(이세계) stock branch, I009 item drop/trade'])]
        self.assertEqual(EP.family_gaps_for(Difficulty.EASY, families=packed)[0][2], ('A0BV (unique dig stack Jv)', 'I009 item drop/trade'))
        ids = [g[0] for g in EP.family_gaps_for(Difficulty.EASY)]
        self.assertNotIn('navi:PPo:1', ids)                      # only dx(이세계) branches remain there
        self.assertNotIn('navi:PPo:2', ids)                      # step41: EASY gap closed; isekai RCF/wnF remain
        self.assertIn('navi:PPo:3', ids)
        ids_isekai = [g[0] for g in EP.family_gaps_for(Difficulty.NIGHTMARE, 'isekai')]
        self.assertIn('navi:PPo:2', ids_isekai)                  # isekai remainder still gaps under isekai
        # unsupported is never scoped away, even with an isekai-only note
        self.assertEqual(len(EP.family_gaps_for(Difficulty.EASY, families=[fam('u', 'unsupported', ['dx only'])])), 1)


if __name__ == '__main__':
    unittest.main()
