"""Step36 (A): 'engine-approx' is a separate, evidence-gated status - never a silent 'full'."""
import unittest

from ordr import action_audit as A
from ordr.eval_preflight import engine_approx_evidenced, family_gaps_for
from ordr.rules import Difficulty

GOOD = {'url': 'https://example.invalid/doc', 'quote': 'verbatim text', 'residual': 'target acquisition order'}


def fam(**kw):
    base = {'stable_id': 'x', 'fidelity': 'engine-approx', 'remaining_unmodelled': ['target acquisition order']}
    base.update(kw)
    return base


class EngineApprox(unittest.TestCase):
    def test_status_exists_and_is_distinct_from_full(self):
        self.assertIn('engine-approx', A.FIDELITY)
        self.assertNotEqual('engine-approx', 'full')

    def test_gate_refuses_engine_approx_without_evidence(self):
        for bad in ({}, {'engine_external': []}, {'engine_external': [{'url': 'x', 'quote': 'q', 'residual': 'r'}]},
                    {'engine_external': [{'url': 'https://a', 'quote': '', 'residual': 'r'}]},
                    {'engine_external': [{'url': 'https://a', 'quote': 'q'}]}):
            with self.subTest(bad=bad):
                g = family_gaps_for(Difficulty.EASY, 'off', families=[fam(**bad)])
                self.assertEqual(len(g), 1)
                self.assertEqual(g[0][1], 'engine-approx')

    def test_gate_accepts_engine_approx_with_evidence(self):
        self.assertTrue(engine_approx_evidenced(fam(engine_external=[GOOD])))
        self.assertEqual(family_gaps_for(Difficulty.EASY, 'off', families=[fam(engine_external=[GOOD])]), [])

    def test_real_audit_engine_approx_families_all_carry_evidence(self):
        for f in A.families():
            if f['fidelity'] == 'engine-approx':
                self.assertTrue(engine_approx_evidenced(f), f['stable_id'])
                self.assertIsNone(f.get('full_evidence'))

    def test_partial_and_unsupported_still_gap(self):
        g = family_gaps_for(Difficulty.EASY, 'off', families=[fam(fidelity='partial', remaining_unmodelled=['x']),
                                                              fam(fidelity='unsupported', remaining_unmodelled=[])])
        self.assertEqual(len(g), 2)


if __name__ == '__main__':
    unittest.main()
