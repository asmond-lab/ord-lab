"""Step 22: 최고의도움 CPo(1..3) (:5508-:5572) via ILo (:15968: Dk<20 reject, DW once). KC[p] = h08A helper created
at game start (b9o :36423, non-combat, Avul). Written BEFORE implementation (RED first)."""
import json, os, random, tempfile, unittest
from ordr import episode as ep, navigation as nav, linear_policy as lp
from ordr.trait_use import _map_text
from test_wildcard_autonomy import auto_env

L = _map_text().split('\n')
KC_BASE = ('A07W', 'A07T', 'A07X', 'A0BZ', 'A082', 'A07Z', 'A07U', 'A07V', 'A0BY', 'A081')


def snap(e):
    return (e.rng.getstate(), dict(e.res), len(e.army), e.navigation, json.dumps(e.observe()['kc'], sort_keys=True),
            sorted(e.techs), e.unique_dig_stack, e.dig_stack)


class Citations(unittest.TestCase):
    def test_lines(self):
        self.assertIn('if Dk<20 then', L[15970]); self.assertIn('set DW[QLo]=true', L[15977]); self.assertIn('call CPo(FLo,QLo)', L[15978])
        self.assertIn('$52303337,1', L[5515]); self.assertIn('$4130425a,2', L[5518]); self.assertIn('UnitRemoveAbility(KC[OPo],$41303754)', L[5522])
        self.assertIn('$41304a32', L[5537]); self.assertIn('$68303558', L[5558]); self.assertIn('DAo(Player(OPo),1,1)', L[5560])
        self.assertIn('set KC[r9o]=CreateUnit(Player(r9o),$68303841', L[36422])
        self.assertEqual([i for i, l in enumerate(L) if '52303337' in l], [5515, 5535])   # R037: no script reader


class Pure(unittest.TestCase):
    def test_kc_state_pure(self):
        from ordr import helper_kc as KC
        s = KC.initial()
        self.assertEqual(KC.abilities(s), frozenset(KC_BASE)); self.assertEqual(KC.level(s, 'A07W'), 1)
        s2 = KC.apply_cpo(s, 1)
        self.assertEqual(s, KC.initial())                       # pure: input unchanged
        self.assertEqual([KC.level(s2, a) for a in ('A0BZ', 'A0BY', 'A07X', 'A07W')], [2, 2, 2, 2])
        self.assertNotIn('A07T', KC.abilities(s2)); self.assertTrue({'A095', 'A0UY'} <= KC.abilities(s2))
        s3 = KC.apply_cpo(s, 3)
        self.assertEqual(KC.abilities(s3), frozenset({'A07W', 'A082', 'A07Z', 'A07V', 'A081'}))
        self.assertEqual(KC.level(s3, 'A0BZ'), 0)               # removed -> no static fallback
        self.assertTrue(all(KC.mana_cost(a, KC.level(s3, a)) <= 150 for a in KC.abilities(s3)))   # :5549 message vs w3a amcs
        self.assertEqual(KC.abilities(KC.apply_cpo(s, 2)), frozenset(KC_BASE) | {'A0J2'})

    def test_unique_dig(self):
        from ordr import helper_kc as KC
        self.assertEqual(KC.dao_unique(0, 1), 1); self.assertEqual(KC.dao_unique(10, 1), 10)   # DAo :5462 overflow no-op


class Choose(unittest.TestCase):
    def test_gate_fail_no_change(self):
        e = auto_env(); e.r = 19; s = snap(e)
        for i in (1, 2, 3):
            self.assertEqual(e.mask()[f'navi:CPo:{i}'], 'unavailable'); self.assertFalse(e.step(f'navi:CPo:{i}')[3]['accepted'])
        self.assertEqual(snap(e), s)

    def test_cpo1(self):
        e = auto_env(); e.r = 20; st = e.rng.getstate(); n = len(e.army); res = dict(e.res)
        self.assertTrue(e.step('navi:CPo:1')[3]['accepted'])
        k = e.observe()['kc']
        self.assertEqual((e.navigation, e.rng.getstate(), len(e.army), dict(e.res)), ('최대출력', st, n, res))
        self.assertIn('R037', e.techs); self.assertEqual(k['levels']['A0BZ'], 2); self.assertNotIn('A07T', k['abilities'])
        self.assertIn('not modelled', e.observe()['helper_contract']['casts'])

    def test_cpo2(self):
        e = auto_env(); e.r = 20; e.step('navi:CPo:2')
        self.assertIn('A0J2', e.observe()['kc']['abilities']); self.assertIn('R037', e.techs); self.assertEqual(e.navigation, '연금술')

    def test_cpo3_unit_and_dig(self):
        e = auto_env(); e.r = 20; st = e.rng.getstate(); ids = {a.uid for a in e.army}; d = e.dig_stack
        self.assertTrue(e.step('navi:CPo:3')[3]['accepted'])
        new = [a for a in e.army if a.uid not in ids]
        self.assertEqual([a.raw for a in new], ['h05X']); self.assertEqual(new[0].abilities, frozenset())
        p = e.world.position(new[0].uid); self.assertEqual((p['state'], p['order']), ('known_created', 'none'))
        self.assertEqual((e.unique_dig_stack, e.dig_stack, e.rng.getstate()), (1, d, st)); self.assertNotIn('R037', e.techs)
        self.assertEqual(e.observe()['unique_dig_stack'], 1)

    def test_once_shared_dw(self):
        e = auto_env(); e.r = 20; e.step('navi:CPo:3'); s = snap(e)
        for a in ('navi:CPo:1', 'navi:CPo:3', 'navi:UPo:1', 'navi:gPo:1', 'navi:PPo:3'):
            self.assertFalse(e.step(a)[3]['accepted'])
        self.assertEqual(snap(e), s)

    def test_navigation_applies_mid_round(self):
        e = auto_env(mode='event'); e.r = 20; e.step('advance'); self.assertIsNotNone(e._rc)
        # CPo is a menu callback with no round test in the source, so it applies whenever the mask allows it.
        self.assertEqual(e.mask()['navi:CPo:3'], 'allowed')
        self.assertTrue(e.step('navi:CPo:3')[3]['accepted'])

    def test_other_units_untouched(self):
        e = auto_env(); e.army.append(ep.make_attacker('h05X')); e._ensure_ids(); old = e.army[-1]; e.r = 20
        e.step('navi:CPo:3'); self.assertEqual((old.abilities, old.ability_levels, old.removed), (frozenset(), None, None))


class Policy(unittest.TestCase):
    def test_supported_schema(self):
        for i in (1, 2, 3):
            self.assertTrue(lp.action_supported(f'navi:CPo:{i}'))
        self.assertEqual(lp.SCHEMA_VERSION, 28)  # step36 v20: designer thresholds deprecated + raw cap/fuses appended  # step35 v19: DPS slots deprecated + shown damage appended  # step 26 QUEST_SLOT_FEATURES (v18)  # step 25 QUEST_SWAP_FEATURES (v17)  # step 24 RECYCLE_FEATURES appended (v16)
        self.assertEqual(lp.FEATURE_SCHEMA_V14, lp.FEATURE_SCHEMA_V13 + list(lp.GPO_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V15, lp.FEATURE_SCHEMA_V14 + list(lp.CPO_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V16, lp.FEATURE_SCHEMA_V15 + list(lp.RECYCLE_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V17, lp.FEATURE_SCHEMA_V16 + list(lp.QUEST_SWAP_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V18, lp.FEATURE_SCHEMA_V17 + list(lp.QUEST_SLOT_FEATURES))

    def test_legal_and_argmax_each(self):
        for i in (1, 2, 3):
            e = auto_env(); e.r = 20; o = e.observe(); self.assertIn(f'navi:CPo:{i}', lp.policy_legal_actions(o))
            w = [0.0] * len(lp.FEATURE_SCHEMA); w[lp.FEATURE_SCHEMA.index(f'action:kind:navi:CPo:{i}')] = 5.0
            a = lp.LinearSoftmaxPolicy(weights=w).act_argmax(o)[0]; self.assertEqual(a, f'navi:CPo:{i}')
            self.assertTrue(e.step(a)[3]['accepted'])

    def test_v14_migrate_exact(self):
        rng = random.Random(3); w14 = [rng.uniform(-1, 1) for _ in lp.FEATURE_SCHEMA_V14]
        p = os.path.join(tempfile.mkdtemp(), 'w.json'); 
        with open(p, 'w') as fh:
            json.dump({'feature_schema': lp.FEATURE_SCHEMA_V14, 'weights': w14}, fh)
        with self.assertRaises(ValueError):
            lp.LinearSoftmaxPolicy.load(p)
        pol = lp.LinearSoftmaxPolicy.load(p, migrate=True); e = auto_env(); e.r = 20; o = e.observe()
        for a in lp.policy_legal_actions(o):
            v = lp.feature_vector(o, a)
            self.assertAlmostEqual(sum(x * y for x, y in zip(pol.weights, v)), sum(x * y for x, y in zip(w14, v[:len(w14)])), 12)

    def test_label(self):
        c = nav.coverage()
        for i in (1, 2, 3):
            self.assertIn(f'navi:CPo:{i}', c['partial'])
        self.assertIn('navi:random', c.get('full', []) or [r[0] for r in nav.CHOICES if r[4] == 'full'])


if __name__ == '__main__':
    unittest.main()
