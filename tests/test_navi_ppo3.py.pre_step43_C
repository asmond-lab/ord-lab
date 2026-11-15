"""Step 20: navi:PPo:3 환전소 (PPo JPo==3 :5615-:5645), 콤푸 = charges of item I009 (Yp) carried by h0BU (Mp).
Earn: ICF :15613 (h06C trained, pv==3) +1 before the fail roll. Spend: Kdt(12,<abil>) :83323-:83329 on h0BU.
Written BEFORE implementation (RED first)."""
import random, unittest
from ordr import episode as ep, navigation as nav, linear_policy as lp
from ordr.trait_use import _map_text
from test_wildcard_autonomy import auto_env

L = _map_text().split('\n')


from test_shared_oi import FixedRoll  # step 26


class FixedRng(random.Random):
    """Labelled TEST RNG: randint always returns v (not a real roll)."""
    def __init__(self, v):
        super().__init__(0); self.v = v
    def randint(self, a, b):
        return self.v


def ex_env(kompu=0):
    e = auto_env(); e.r = 20
    assert e.step('navi:PPo:3')[3]['accepted']
    e.kompu = kompu   # TEST FIXTURE charge count (natural earn tested separately)
    return e


def snap(e):
    return (e.rng.getstate(), dict(e.res), e.kompu, e.select_wisps, e.held_wisps, e.pending_wisps, len(e.army), e.dig_stack)


class Citations(unittest.TestCase):
    def test_lines(self):
        self.assertIn('set pv[hPo]=3', L[5618]); self.assertIn('$68303644,0', L[5619])
        self.assertIn('$68304255', L[5623]); self.assertIn('$41304d41,false', L[5624])
        self.assertIn('SetItemCharges(Yp[hPo],0)', L[5631])
        self.assertIn('if pv[qnF]==3 then', L[15612]); self.assertIn('+1)', L[15613])
        for ln, ab in ((83322, '$41304349'), (83323, '$4130455a'), (83324, '$41304442'), (83325, '$41304959'),
                       (83326, '$41304a52'), (83327, '$41304256'), (83328, '$41304d41')):
            self.assertIn('Kdt(12,' + ab, L[ln])


class Navi(unittest.TestCase):
    def test_label_partial(self):
        row = next(r for r in nav.CHOICES if r[0] == 'navi:PPo:3')
        self.assertEqual(row[4], 'partial')
        modelled, _, residual = row[5].partition('not modelled:')
        self.assertIn('A0BV', modelled); self.assertIn('A0MA', modelled)
        self.assertNotIn('A0BV', residual); self.assertNotIn('A0MA', residual)
        self.assertIn('dx', residual)


    def test_wrong_round_rejected_no_state(self):
        e = auto_env(); e.r = 19; s = snap(e)
        self.assertEqual(e.mask()['navi:PPo:3'], 'unavailable')
        self.assertFalse(e.step('navi:PPo:3')[3]['accepted']); self.assertEqual((snap(e), e.navigation, e.pv), (s, None, 0))

    def test_choose(self):
        e = auto_env(); e.r = 20; st = e.rng.getstate(); cv = e.rare_reroll_charges
        self.assertEqual(e.mask()['navi:PPo:3'], 'allowed')
        self.assertTrue(e.step('navi:PPo:3')[3]['accepted'])
        self.assertEqual((e.navigation, e.pv, e.kompu, e.rare_reroll_charges), ('환전소', 3, 0, cv))   # no Cv change
        self.assertIn('h06D', e.locked_shops); self.assertNotIn('h06C', e.locked_shops)
        self.assertEqual(e.rng.getstate(), st)
        self.assertEqual(e.mask()['gamble_h06D'], 'unavailable')
        o = e.observe(); self.assertEqual(o['kompu'], 0); self.assertIn('dx', o['exchange_contract']['mode'])

    def test_duplicate_navi(self):
        e = ex_env(); s = snap(e)
        for a in ('navi:PPo:3', 'navi:PPo:1', 'navi:UPo:1'):
            self.assertFalse(e.step(a)[3]['accepted'])
        self.assertEqual(snap(e), s)


class Earn(unittest.TestCase):
    def test_mid_gamble_earns_even_on_fail(self):
        e = ex_env(); e.res['gold'] += 10 ** 6; e.res['wood'] += 50; e.rng = FixedRng(1)   # <=30 -> ICF fail branch
        self.assertTrue(e.step('gamble_h06C')[3]['accepted']); self.assertEqual(e.kompu, 1)

    def test_no_earn_without_pv3(self):
        e = auto_env(); e.res['gold'] += 10 ** 6; e.res['wood'] += 50; e.rng = FixedRng(1)
        e.step('gamble_h06C'); self.assertIsNone(e.kompu)


class Spend(unittest.TestCase):
    def test_insufficient_rejected_no_state(self):
        for ab, cost in (('A0CI', 1), ('A0EZ', 3), ('A0DB', 3), ('A0IY', 5), ('A0JR', 2), ('A0BV', 6)):
            e = ex_env(cost - 1); s = snap(e)
            self.assertEqual(e.mask()[f'exchange:{ab}'], 'unavailable', ab)
            self.assertFalse(e.step(f'exchange:{ab}')[3]['accepted']); self.assertEqual(snap(e), s)
            e.kompu = cost; self.assertEqual(e.mask()[f'exchange:{ab}'], 'allowed', ab)

    def test_not_before_choice_and_unknown_alias(self):
        e = auto_env(); self.assertNotIn('exchange:A0CI', {k for k, v in e.mask().items() if v == 'allowed'})
        e = ex_env(99); s = snap(e)
        # A0MA unavailable without 이세계; unknown aliases stay rejected. A0BV covered in test_step38_exchange_a0bv_a0ma.
        self.assertNotEqual(e.mask().get('exchange:A0MA'), 'allowed')
        self.assertFalse(e.step('exchange:A0MA')[3]['accepted'])
        for a in ('exchange:A0XX', 'exchange:I009'):
            self.assertNotEqual(e.mask().get(a), 'allowed', a); self.assertFalse(e.step(a)[3]['accepted'])
        self.assertEqual(snap(e), s)

    def test_A0CI_branches(self):
        for v, key in ((6, 'gold'), (2, 'yEt'), (1, 'e018')):
            e = ex_env(1); e.yto_state = FixedRoll(v, 1, 10);  # step 26: Mto on shared OI
            g, h, p, sw = e.res['gold'], e.held_wisps, e.pending_wisps, e.select_wisps
            self.assertTrue(e.step('exchange:A0CI')[3]['accepted']); self.assertEqual(e.kompu, 0)
            self.assertEqual(e.res['gold'] - g, 5000 if key == 'gold' else 0)
            self.assertEqual((e.held_wisps - h) + (e.pending_wisps - p), 1 if key == 'yEt' else 0)
            self.assertEqual(e.select_wisps - sw, 1 if key == 'e018' else 0)

    def test_A0EZ_wood(self):
        e = ex_env(3); e.yto_state = FixedRoll(2, 1, 2); w = e.res['wood']
        e.step('exchange:A0EZ'); self.assertEqual((e.kompu, e.res['wood'] - w), (0, 2))

    def test_A0DB_select(self):
        for v, n in ((35, 2), (36, 1)):
            e = ex_env(3); e.yto_state = FixedRoll(v, 1, 100); sw = e.select_wisps
            e.step('exchange:A0DB'); self.assertEqual((e.kompu, e.select_wisps - sw), (0, n))

    def test_A0IY_ship_new_identity_no_rng(self):
        e = ex_env(5); st = e.rng.getstate(); oi = e.yto_state.seed; ids = {a.uid for a in e.army}
        e.step('exchange:A0IY'); new = [a for a in e.army if a.uid not in ids]
        self.assertEqual([a.raw for a in new], ['h060']); self.assertEqual(e.rng.getstate(), st); self.assertEqual(e.yto_state.seed, oi); self.assertEqual(e.kompu, 0)
        self.assertEqual(new[0].abilities, frozenset())

    def test_A0JR_dig_one_time_and_overflow(self):
        e = ex_env(4); d = e.dig_stack
        e.step('exchange:A0JR'); self.assertEqual((e.kompu, e.dig_stack), (2, d + 1))
        self.assertEqual(e.mask()['exchange:A0JR'], 'unavailable'); self.assertFalse(e.step('exchange:A0JR')[3]['accepted'])
        e = ex_env(2); e.dig_stack = ep.DIG_STACK_MAX
        self.assertTrue(e.step('exchange:A0JR')[3]['accepted'])   # DAo :5447 overflow: no stack, charges already spent
        self.assertEqual((e.kompu, e.dig_stack), (0, ep.DIG_STACK_MAX))


class Policy(unittest.TestCase):
    def test_supported_and_schema(self):
        for a in ('navi:PPo:3', 'exchange:A0CI', 'exchange:A0EZ', 'exchange:A0DB', 'exchange:A0IY', 'exchange:A0JR', 'exchange:A0BV', 'exchange:A0MA'):
            self.assertTrue(lp.action_supported(a), a)
        self.assertFalse(lp.action_supported('exchange:A0XX'))
        self.assertEqual(lp.SCHEMA_VERSION, 28)  # step38 item5 A0BV/A0MA  # step38 item4 v24  # step36 v20 ...
        self.assertEqual(lp.FEATURE_SCHEMA_V13, lp.FEATURE_SCHEMA_V12 + list(lp.PPO3_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V13)], lp.FEATURE_SCHEMA_V13)
        self.assertEqual(lp.FEATURE_SCHEMA_V12, lp.FEATURE_SCHEMA_V11 + list(lp.UPO1_FEATURES))

    def test_policy_can_select_each(self):
        e = ex_env(10); legal = lp.policy_legal_actions(e.observe())
        for a in ('exchange:A0CI', 'exchange:A0EZ', 'exchange:A0DB', 'exchange:A0IY', 'exchange:A0JR'):
            self.assertIn(a, legal)
        e = auto_env(); e.r = 20; self.assertIn('navi:PPo:3', lp.policy_legal_actions(e.observe()))


if __name__ == '__main__':
    unittest.main()
