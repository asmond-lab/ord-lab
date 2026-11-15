"""Step 19: ability presence (static w3u + script overlay) for fusion classification; QI order source facts.
Written BEFORE the implementation, pure functions included (RED first)."""
import copy, unittest
from ordr import episode as ep, unit_state as US, fusion_counters as FC, navigation as nav
from test_wildcard_autonomy import auto_env


def unit(raw):
    a = ep.make_attacker(raw); return a


class Presence(unittest.TestCase):
    def test_static_baseline(self):
        a = unit('h03K')                                      # w3u uabi carries A912
        self.assertTrue(US.has_ability(a, 'A912')); self.assertFalse(US.has_ability(a, 'A905'))

    def test_overlay_add_remove_level0(self):
        a = unit('h03K')
        a.abilities = frozenset({'A905'}); self.assertTrue(US.has_ability(a, 'A905'))
        a.removed = frozenset({'A912'}); self.assertFalse(US.has_ability(a, 'A912'))   # no static resurrection
        b = unit('h03K'); b.ability_levels = {'A912': 0}; self.assertFalse(US.has_ability(b, 'A912'))  # level 0 = absent (model)

    def test_copy_and_other_uid_isolated(self):
        a = unit('h03K'); b = unit('h03K'); a.removed = frozenset({'A912'})
        c = copy.deepcopy(a)
        self.assertFalse(US.has_ability(c, 'A912')); self.assertTrue(US.has_ability(b, 'A912'))

    def test_classify_unit_uses_presence_and_order(self):
        a = unit('h03K')
        self.assertEqual(FC.classify_unit(a), 'fp')
        a.abilities = frozenset({'A905'}); self.assertEqual(FC.classify_unit(a), 'dp')       # A905 precedes A912
        a.removed = frozenset({'A912', 'A905'}); a.abilities = frozenset(); self.assertIsNone(FC.classify_unit(a))


class SourceFacts(unittest.TestCase):
    def test_qi_order_and_writers(self):
        q = FC.QI_SOURCE
        self.assertEqual(q['before_xWo'], ('yUo', 'FAo', 'ppo', 'GWF', 'vAo', 'Cqt', 'WHt', 'Kpo'))
        self.assertIn('read-only', q['before_xWo_effect'])
        self.assertEqual(q['after_Pco'], 'dco :49315 (adds A0IW/A0VQ for 로얄로더, after classification)')
        self.assertIn('pnF', q['xnF_pnF']); self.assertIn('no ability', q['xnF_pnF'])
        self.assertIn('Player(7)', q['A910'])
        self.assertIn('no Remove', q['counted_id_writes'])

    def test_upo1_still_partial(self):
        self.assertIn('navi:UPo:1', nav.partial())
        note = next(c for c in nav.CHOICES if c[0] == 'navi:UPo:1')[5]
        self.assertIn('mco', note); self.assertIn('compat', note); self.assertNotIn('xnF/pnF (:18315-18317) before classification', note)


class EnvWiring(unittest.TestCase):
    def test_fusion_classifies_actual_new_unit(self):
        e = auto_env(); e.r = 20; e.res['gold'] = 10 ** 6; e.res['wood'] = 50
        for k in ('h02K', 'h01T', 'h01V'):
            e.army.append(ep.make_attacker(k))                 # TEST FIXTURE ingredients (A037 -> h03K)
        e.army[-1].abilities = frozenset({'A905'})              # ingredient overlay must not be inherited
        e.step('navi:UPo:1'); h = e.held_wisps; st = e.rng.getstate()
        self.assertTrue(e.step('fuse:A037')[3]['accepted'])
        self.assertEqual(e.fusion_counters['fp'], 1); self.assertEqual(e.fusion_counters['dp'], 0)
        self.assertEqual(e.held_wisps, h + 2); self.assertEqual(e.rng.getstate(), st)
        new = [a for a in e.army if a.raw == 'h03K'][-1]
        self.assertEqual(new.abilities, frozenset())


if __name__ == '__main__':
    unittest.main()
