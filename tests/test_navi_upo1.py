"""Step 17: navi:UPo:1 일석이조 - xWo fusion counters (:77014), pPo retro grant (:5679), Pco follow-up (:24486).
Written BEFORE any implementation, including the pure classifier (RED first)."""
import unittest
from ordr import episode as ep, navigation as nav
from test_wildcard_autonomy import auto_env

F = ep._fields()


def recipe_where(pred):
    for ab, un, g, w, out in ep.recipes():
        if pred(out[0][0]):
            return ab, un, g, w, out
    return None


def give(e, rc):
    ab, un, g, w, out = rc
    e.res['gold'] = max(e.res['gold'], g) + 10 ** 6; e.res['wood'] = max(e.res['wood'], w) + 50
    for k, n in un.items():                          # TEST FIXTURE ingredients
        for _ in range(n):
            e.army.append(ep.make_attacker(k))
    return ab


class Pure(unittest.TestCase):
    def test_classify_source_order(self):
        from ordr import fusion_counters as FC
        self.assertEqual(FC.COUNTERS, ('Uv', 'dp', 'Dp', 'tv', 'sv', 'Bp', 'fp', 'Hp', 'bp'))
        self.assertEqual(FC.ZV, ('h05S', 'h07N', 'h05W', 'h0CK'))   # :13592-13595
        self.assertEqual(FC.classify('h05S', ''), 'bp')
        self.assertEqual(FC.classify('H0CO', 'A07O'), 'Uv'); self.assertIsNone(FC.classify('H0B0', 'A07O'))  # real hero vs uppercase non-hero
        self.assertEqual(FC.classify('h0XX', 'A07O,A905'), 'dp')
        self.assertEqual(FC.classify('h0XX', 'A912,A07N'), 'fp')       # elseif order: A912 before A07N
        self.assertIsNone(FC.classify('h0XX', 'A11S'))

    def test_pco_rule(self):
        from ordr import fusion_counters as FC
        self.assertEqual(FC.pco_grant(1, 101), 2); self.assertEqual(FC.pco_grant(3, 101), 1)
        self.assertEqual(FC.pco_grant(2, 500), 0); self.assertEqual(FC.pco_grant(None, 500), 0); self.assertEqual(FC.pco_grant(1, 100), 0)


class Env(unittest.TestCase):
    def setUp(self):
        from ordr import fusion_counters as FC
        self.FC = FC
        self.rc = recipe_where(lambda r: FC.classify(r, str(F.get(r, {}).get('uabi', ''))) is not None and int(F[r].get('upoi') or 0) > 100)
        self.assertIsNotNone(self.rc)

    def fuse(self, e):
        ab = give(e, self.rc); return e.step(f'fuse:{ab}')[3]['accepted']

    def test_initial_zero_observed(self):
        o = auto_env().observe()
        self.assertEqual(o['fusion_counters'], {k: 0 for k in self.FC.COUNTERS})

    def test_count_before_choice_then_retro(self):
        e = auto_env(); e.r = 20; held0 = e.held_wisps
        self.assertTrue(self.fuse(e)); self.assertTrue(self.fuse(e))
        self.assertEqual(sum(e.observe()['fusion_counters'].values()), 2)
        self.assertEqual(e.held_wisps, held0)                         # no Av yet: Pco returns
        st = e.rng.getstate()
        self.assertTrue(e.step('navi:UPo:1')[3]['accepted'])
        self.assertEqual(e.held_wisps, held0 + 2); self.assertEqual(e.rng.getstate(), st)   # pPo: no RNG
        self.assertEqual(e.navigation, '일석이조')

    def test_after_choice_follow_up_and_counter_keeps_growing(self):
        e = auto_env(); e.r = 20; e.step('navi:UPo:1'); h = e.held_wisps
        self.assertTrue(self.fuse(e))
        self.assertEqual(e.held_wisps, h + 2)                         # Pco: yEt 1 + 일석이조 yEt 1
        self.assertEqual(sum(e.observe()['fusion_counters'].values()), 1)
        e.step('advance'); self.assertEqual(e.held_wisps >= h + 2, True)   # no re-application of pPo

    def test_upo3_gets_pco_base_only(self):
        e = auto_env(); e.r = 20; e.step('navi:UPo:3'); h = e.held_wisps
        self.assertTrue(self.fuse(e)); self.assertEqual(e.held_wisps, h + 1)

    def test_r19_rejected_no_state(self):
        e = auto_env(); e.r = 19; st = e.rng.getstate()
        self.assertFalse(e.step('navi:UPo:1')[3]['accepted'])
        self.assertEqual((e.rng.getstate(), e.navigation), (st, None))

    def test_one_time(self):
        e = auto_env(); e.r = 20; e.step('navi:UPo:1'); h = e.held_wisps
        self.assertFalse(e.step('navi:UPo:1')[3]['accepted']); self.assertFalse(e.step('navi:UPo:2')[3]['accepted'])
        self.assertEqual(e.held_wisps, h)

    def test_catalog_and_mask(self):
        self.assertIn('navi:UPo:1', nav.partial())  # step 18: honest partial label
        e = auto_env(); e.r = 20; self.assertEqual(e.mask()['navi:UPo:1'], 'allowed')

    def test_story_provenance_labels(self):
        o = auto_env().observe()['story_reward_contract']
        self.assertEqual(o['legacy'], 'legacy-compat-not-source-verified')
        self.assertIn('modelled', o['spatial_exclusive'])


if __name__ == '__main__':
    unittest.main()
