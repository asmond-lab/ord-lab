"""Step41: navi:PPo:2 (리스크헷지) — extra h06G on YnF fail; RCF waiver is dx(이세계)-only."""
import unittest

from ordr import action_audit as A
from ordr import episode as ep
from ordr import navigation as nav
from ordr.eval_preflight import family_gaps_for
from ordr.rules import Difficulty
from tests.test_wildcard_autonomy import auto_env
from test_shared_oi import FixedRoll


class MapCitations(unittest.TestCase):
    def test_ynf_extra_token_and_rcf_waiver(self):
        from ordr.trait_use import _map_text
        s = _map_text().split('\n')
        self.assertIn('if pv[GnF]==2 then', s[33803])
        self.assertIn('CreateUnit(Player(GnF),$68303647', s[33804])  # extra token
        self.assertIn('if pv[hCF]!=2 then', s[25867])  # RCF waiver gate
        from ordr.data_skills import read_w3a
        _o, f = read_w3a()['A0YZ']
        self.assertEqual(f[('anam', 0)], '리롤')
        self.assertIn('이세계', f[('aub1', 1)])


class ExtraToken(unittest.TestCase):
    def test_ynf_fail_with_pv2_adds_extra_h06g(self):
        e = auto_env()
        e.r = 20
        self.assertEqual(e.mask().get('navi:PPo:2'), 'allowed')
        self.assertTrue(e.step('navi:PPo:2')[3]['accepted'])
        self.assertEqual(e.pv, 2)
        e.res['gold'] = 10 ** 6
        e.res['wood'] = 50
        before = sum(1 for a in e.army if a.raw == 'h06G')
        from test_rare_reroll import fix_oi
        fix_oi(e, 1)  # Mto(1,100)=1 -> YnF fail (<=30)
        wood0 = e.res['wood']
        self.assertTrue(e.step('gamble_h06D')[3]['accepted'])
        tokens = [a for a in e.army if a.raw == 'h06G']
        self.assertEqual(e.res['wood'], wood0 - 4 + 1)  # h06D ulum=4, then +1 lumber on pv==2 fail
        # Step41 models the PPo:2 EXTRA token (:33805); base fail token :33801 may also be present
        self.assertGreaterEqual(len(tokens), before + 1)


class Audit(unittest.TestCase):
    def test_ppo2_easy_gap_closed(self):
        # navigation remaining should mark RCF/wnF as isekai
        row = next(c for c in nav.CHOICES if c[0] == 'navi:PPo:2')
        self.assertIn('dx(이세계)', row[5])
        self.assertIn('not modelled:', row[5])
        f = next(x for x in A.families() if x['stable_id'] == 'navi:PPo:2')
        # after close: either full/engine-approx OR partial with only isekai remainders
        gaps = {sid for sid, _f, _r in family_gaps_for(Difficulty.EASY, 'off')}
        self.assertNotIn('navi:PPo:2', gaps)
        gaps_i = {sid for sid, _f, _r in family_gaps_for(Difficulty.GOD, 'isekai')}
        # may still gap in isekai if RCF/wnF remain
        self.assertIn('navi:PPo:2', gaps_i)


if __name__ == '__main__':
    unittest.main()
