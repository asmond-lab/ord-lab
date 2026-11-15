"""Step40: promote quest_reroll_slot (B1t / 퀘스트 변경) to full — B1t body complete; OI residual was over-scoped."""
import unittest

from ordr import action_audit as A
from ordr.eval_preflight import family_gaps_for
from ordr.rules import Difficulty
from tests.test_wildcard_autonomy import auto_env


class MapCitations(unittest.TestCase):
    def test_b1t_gates_and_mto(self):
        from ordr.trait_use import _map_text
        s = _map_text().split('\n')
        self.assertIn('function B1t takes nothing returns nothing', s[6635])
        self.assertIn('if Dk>=10 or y1t<0 or y1t>=4 or w1t<0 or w1t>=3 or qA[y1t] or dA[l1t] or BA[l1t]==0 then', s[6644])
        self.assertIn('set V1t=Mto(0,a1t)', s[6651])
        self.assertIn('set qA[y1t]=true', s[6657])
        self.assertIn('call Dgo(H1t,b1t,w1t)', s[6658])


class ScrutinyDemotion(unittest.TestCase):
    def test_quest_reroll_slot_earned_full_after_step42_dgo(self):
        f = next(x for x in A.families() if x['stable_id'] == 'quest_reroll_slot')
        self.assertEqual(f['fidelity'], 'full')
        self.assertEqual(list(f['remaining_unmodelled'] or []), [])
        self.assertTrue(f.get('full_evidence'))
        gaps = {sid for sid, _fid, _r in family_gaps_for(Difficulty.EASY, 'off')}
        self.assertNotIn('quest_reroll_slot', gaps)

    def test_swap_still_works_on_shared_oi(self):
        e = auto_env()
        self.assertEqual(e.mask().get('quest_swap:0'), 'allowed')
        seed0 = e.yto_state.seed
        self.assertTrue(e.step('quest_swap:0')[3]['accepted'])
        self.assertNotEqual(e.yto_state.seed, seed0)
        self.assertTrue(e.observe()['quest_swap_used'])


if __name__ == '__main__':
    unittest.main()
