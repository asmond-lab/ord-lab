"""Step40: wildcard cast-range residual closed — war3map.w3a A09C aran=99999 (not base ANcl Rng1 500)."""
import unittest

from ordr import action_audit as A
from ordr.data_skills import read_w3a
from ordr.eval_preflight import family_gaps_for
from ordr.rules import Difficulty
from tests.test_wildcard_autonomy import auto_env
from ordr import episode as ep


class MapAran(unittest.TestCase):
    def test_a09c_aran_is_99999_not_base_500(self):
        o, f = read_w3a()['A09C']
        self.assertEqual(o, 'ANcl')
        self.assertEqual(f[('aran', 1)], 99999.0)
        self.assertEqual(f[('Ncl2', 1)], 1)  # unit-target
        self.assertEqual(f[('anam', 0)], '와일드카드-특별함')


class Audit(unittest.TestCase):
    def test_range_residual_gone_board_is_modelled(self):
        # Step43 lane H: the Player(7) Hv board is a live target set (32 legal raws, every mode), so the former
        # isekai-only residual is gone; the cast timing is engine-external, so the family is engine-approx with
        # only that clock residual.
        fam = next(x for x in A.families() if x['stable_id'] == 'wildcard')
        self.assertEqual(fam['fidelity'], 'engine-approx')
        rem = list(fam['remaining_unmodelled'])
        self.assertEqual(len(rem), 1)
        self.assertTrue(rem[0].startswith('engine runtime only'), rem)
        self.assertNotIn('500', rem[0])
        self.assertIn('99999', fam['fidelity_reason'])
        self.assertIn('USF :29747', fam['fidelity_reason'])
        # no difficulty/mode sees a wildcard gap any more
        for d, mode in ((Difficulty.EASY, 'off'), (Difficulty.HELL, 'off'), (Difficulty.GOD, 'isekai')):
            gaps = {sid for sid, _f, _r in family_gaps_for(d, mode)}
            self.assertNotIn('wildcard', gaps, (d.name, mode))

    def test_clone_still_works(self):
        e = auto_env(); e.wildcard_charges = 1
        raw = next(r for r in ep._fields() if ep.is_special(r))
        u = ep.make_attacker(raw); e.army.append(u); e._ensure_ids(); e.observe()
        key = f'wildcard:{u.uid}'
        self.assertEqual(e.mask().get(key), 'allowed')
        n = len(e.army)
        self.assertTrue(e.step(key)[3]['accepted'])
        self.assertEqual(len(e.army), n + 1)
        self.assertEqual(e.wildcard_charges, 0)


if __name__ == '__main__':
    unittest.main()
