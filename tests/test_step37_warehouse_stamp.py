"""Step37 item 2: A0TJ/A07Y warehouse abilities are stamped on commons exactly as the map's creation sites do."""
import unittest
from pathlib import Path

from ordr import action_audit as A
from ordr import episode as ep
from ordr import unit_state as US
from tests.test_wildcard_autonomy import auto_env

ROOT = Path(__file__).resolve().parents[1]
J = (ROOT / 'waves/ordr-2331-rules/unpack/war3map-recovered.j').read_text(encoding='utf-8', errors='replace').split('\n')


class Stamp(unittest.TestCase):
    def test_cited_creation_sites_add_by_ao(self):
        for ln in (8153, 22453, 35014, 49550, 33256, 36080, 50265, 52829, 53609, 60560, 69827, 70900, 74740, 14485):
            with self.subTest(ln=ln):
                self.assertTrue(J[ln - 1].strip().startswith('if Ao['), ln)
                self.assertIn('$4130544a', J[ln])      # A0TJ when Ao
                self.assertIn('$41303759', J[ln + 2])  # else A07Y
        self.assertIn('set Ao[Uho]=not Ao[Uho]', J[24516 - 1])

    def test_every_common_carries_a07y_after_reset_and_steps(self):
        env = auto_env(1000)
        env.army.append(ep.make_attacker('h003'))
        env.step('noop')
        commons = [a for a in env.army if a.raw in ep.UV]
        self.assertTrue(commons)
        for a in commons:
            self.assertTrue(US.has_ability(a, 'A07Y'))
            self.assertFalse(US.has_ability(a, 'A0TJ'))
        for a in env.army:
            if a.raw not in ep.UV:
                self.assertNotIn('A07Y', a.abilities or ())

    def test_ao_true_stamps_a0tj(self):
        env = auto_env(1000); env.ao = True
        env.army.append(ep.make_attacker('h004')); env.step('noop')
        self.assertTrue(US.has_ability(env.army[-1], 'A0TJ'))

    def test_warehouse_family_is_listed_full(self):
        # Step43 lane D: the Pho MW gate (:24511) is enforced by env._warehouse, and the non-undead A07Y->eW
        # branch (:32084-:32086) is modelled but unreachable (the env only stores/takes ep.UV, all undead).
        f = {x['stable_id']: x for x in A.families()}
        self.assertEqual(f['warehouse']['fidelity'], 'full')
        self.assertEqual(f['warehouse']['remaining_unmodelled'], [])
        self.assertIn(':24511', f['warehouse']['fidelity_reason'])
        self.assertIn('A07Y', f['open_wisp']['fidelity_reason'])
        self.assertEqual(f['open_wisp']['fidelity'], 'full')
        self.assertEqual(f['buy_supply']['fidelity'], 'full')


if __name__ == '__main__':
    unittest.main()
