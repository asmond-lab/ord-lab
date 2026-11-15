"""Step42: Dgo TriggerExecute assign bodies for every SOURCE quest + first-time listener attach."""
import unittest

from ordr import action_audit as A
from ordr import quest_source as QS
from ordr.eval_preflight import family_gaps_for
from ordr.rules import Difficulty
from ordr.trait_use import _map_text
from tests.test_wildcard_autonomy import auto_env


L = _map_text().split('\n')


class AssignTable(unittest.TestCase):
    def test_all_18_source_quests_have_assign_bodies(self):
        self.assertEqual(sorted(QS.ASSIGN_BODIES), sorted(QS.POOL))
        for code in QS.POOL:
            row = QS.ASSIGN_BODIES[code]
            self.assertIn('fn', row)
            self.assertIn('line', row)
            self.assertIn('once_flag', row)
            self.assertIn('listener', row)
            self.assertIn(f"function {row['fn']} takes nothing returns nothing", L[row['line']])
            # first-time gate pattern (or JcF for Q001)
            body = '\n'.join(L[row['line']:row['line'] + 15])
            if row['listener'][0] == 'JcF':
                self.assertIn('call JcF(', body)
            else:
                self.assertIn('TriggerAddCondition', body)
                self.assertIn(f"if not {row['once_flag']} then", body)


class DgoAssignEffects(unittest.TestCase):
    def test_deal_sets_open_slot_and_listener_for_every_dealt_code(self):
        e = auto_env()
        qs = e.quest_state
        self.assertIsNotNone(qs)
        dealt = [qs.ba[(0, s)] for s in range(3)]
        for code in dealt:
            self.assertTrue(e.quest_dgo_open.get((code, 0)), code)
            self.assertEqual(e.quest_dgo_slot[(code, 0)], qs.slot_of(code))
            self.assertIn(code, e.quest_dgo_listener)

    def test_swap_runs_new_assign_body_and_listener_once(self):
        e = auto_env()
        before = set(e.quest_dgo_listener)
        old = e.quest_state.ba[(0, 0)]
        self.assertTrue(e.step('quest_swap:0')[3]['accepted'])
        new = e.quest_state.ba[(0, 0)]
        self.assertNotEqual(old, new)
        self.assertTrue(e.quest_dgo_open.get((new, 0)))
        self.assertEqual(e.quest_dgo_slot[(new, 0)], 0)
        self.assertIn(new, e.quest_dgo_listener)
        # re-assigning same code later must not duplicate listener set membership semantics
        # (set already contains it); force assign callback again via internal _dgo
        e.quest_state._dgo(new, 0, 1)
        self.assertEqual(len([c for c in e.quest_dgo_listener if c == new]), 1)
        self.assertEqual(e.quest_dgo_slot[(new, 0)], 1)

    def test_legacy_q000_q002_q003_flags_still_set(self):
        e = auto_env()
        # force each via _dgo
        for code, attr in (('Q000', 'quest_arch_open'), ('Q002', 'quest_wood_open'), ('Q003', 'quest_gamble_open')):
            e.quest_state._dgo(code, 0, 2)
            self.assertTrue(getattr(e, attr), code)
            self.assertTrue(e.quest_dgo_open[(code, 0)])


class Audit(unittest.TestCase):
    def test_dgo_residual_closed(self):
        f = next(x for x in A.families() if x['stable_id'] == 'quest_reroll_slot')
        rem = list(f['remaining_unmodelled'] or [])
        self.assertFalse(any('Dgo' in r or 'TriggerExecute' in r or 'TriggerAddCondition' in r for r in rem), rem)
        # either full (OI peer-parity) or remaining is only shared OI
        if f['fidelity'] == 'full':
            self.assertTrue(f.get('full_evidence'))
            gaps = {sid for sid, _, _ in family_gaps_for(Difficulty.EASY, 'off')}
            self.assertNotIn('quest_reroll_slot', gaps)
        else:
            self.assertTrue(rem)
            self.assertTrue(all('OI' in r or 'interleav' in r for r in rem), rem)


if __name__ == '__main__':
    unittest.main()
