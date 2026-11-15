"""Step 9B: A0YE 희귀 리롤 (lCF :58516) as a player action reroll:<uid>."""
import random, unittest
from ordr import episode as ep, linear_policy as lp
from ordr.trait_use import _map_text
from test_wildcard_autonomy import auto_env

L = None
def src():
    global L
    if L is None:
        L = _map_text().split('\n')
    return L


class FixedRng(random.Random):
    def __init__(self, seq):
        super().__init__(0); self.seq = list(seq)
    def randint(self, a, b):
        return self.seq.pop(0)
    def choice(self, xs):
        return xs[0]


def _oi41(e, *idxs):
    """Script the shared OI so consecutive Mto(0,41) calls yield the requested oO indices."""
    seq = [int((i + 0.5) / 42 * 0x7FFFFFFF) for i in idxs]
    e.yto_state = type('O', (), {'seed': 0, 'step': lambda self: seq.pop(0) if seq else 0})()
    return e


def fix_oi(e, *targets):
    """Script the shared OI so consecutive Mto calls yield the requested roll values."""
    spans = [100 if t <= 100 else 1000 for t in targets]
    seq = [int((t - 0.5) / s * 0x7FFFFFFF) for t, s in zip(targets, spans)]
    e.yto_state = type('O', (), {'seed': 0, 'step': lambda self: seq.pop(0) if seq else 0})()
    return e


class Chain(unittest.TestCase):
    def test_registration_and_body(self):
        s = src()
        self.assertIn('call TriggerRegisterAnyUnitEventBJ(mdt,EVENT_PLAYER_UNIT_SPELL_EFFECT)', s[85465])
        self.assertIn('call TriggerAddCondition(mdt,Condition(Yb))', s[85466])
        self.assertIn('LoadTriggerHandle(RF,12,GetSpellAbilityId())', s[53120])
        self.assertIn('call Kdt(12,$41305945,eWt)', s[83555]); self.assertIn('set eWt=function lCF', s[80713])
        self.assertIn('if Cv[eCF]<=0 then', s[58528]); self.assertIn('set wCF=Mto(0,41)', s[58546])
        self.assertIn('exitwhen oO[wCF]!=bCF', s[58547]); self.assertIn('call UnitAddAbility(bj_lastCreatedUnit,$41305945)', s[58550])
        self.assertIn('call UnitAddAbility(bj_lastCreatedUnit,$41305945)', s[33839])  # YnF CU branch grant
        self.assertIn('call UnitAddAbility(bj_lastCreatedUnit,$41305945)', s[17599])  # JnF nU branch grant (not h05X)

    def test_oo_pool(self):
        self.assertEqual(len(ep.OO), 42); self.assertEqual(ep.OO[0], 'h09X'); self.assertEqual(ep.OO[41], 'h05K')
        self.assertNotIn('h05X', ep.OO)
        self.assertEqual(ep._fields().get('h05X') is not None, True)

    def test_no_object_default(self):
        self.assertEqual([r for r, v in ep._fields().items() if 'A0YE' in str(v.get('uabi', ''))], [])


class Grants(unittest.TestCase):
    def test_branches_rng_identical(self):
        for seed in range(30):
            a, b = random.Random(seed), random.Random(seed)
            self.assertEqual(ep.highunit_gamble(a), ep.highunit_gamble_branch(b)[0]); self.assertEqual(a.getstate(), b.getstate())
            a, b = random.Random(seed), random.Random(seed)
            self.assertEqual(ep.rare_pick(a), ep.rare_pick_branch(b)[0]); self.assertEqual(a.getstate(), b.getstate())

    def test_h06d_cu_grants_a0ye_eu_not(self):
        e = auto_env(); e.res['gold'] = 10 ** 6; e.res['wood'] = 50
        fix_oi(e, 50, 50, 99); e.step('gamble_h06D')   # >30, >4, >50 -> CU
        self.assertIn('A0YE', e.army[-1].abilities)
        fix_oi(e, 50, 50, 1); e.step('gamble_h06D')    # EU
        self.assertNotIn('A0YE', e.army[-1].abilities)


class Reroll(unittest.TestCase):
    def setUp(self):
        self.e = auto_env(); self.e.res['wood'] = 10
        u = ep.make_attacker(ep.OO[0]); u.abilities = frozenset({'A0YE'}); self.e.army.append(u); self.e.observe()
        self.u = u

    def test_mask_and_effect(self):
        a = f'reroll:{self.u.uid}'
        self.assertEqual(self.e.mask()[a], 'allowed')
        plain = ep.make_attacker(ep.OO[1]); self.e.army.append(plain); self.e.observe()
        self.assertNotIn(f'reroll:{plain.uid}', self.e.mask())  # no A0YE -> no entry
        _oi41(self.e, 0, 5)  # Mto(0,41): oO[0] is the caster type -> re-draw (exitwhen oO!=bCF)
        old_ids = {x.uid for x in self.e.army}
        self.assertTrue(self.e.step(a)[3]['accepted'])
        self.assertNotIn(self.u, self.e.army)
        new = self.e.army[-1]
        self.assertEqual(new.raw, ep.OO[5]); self.assertIn('A0YE', new.abilities); self.assertFalse(new.ability_levels)
        self.e.observe(); self.assertNotIn(new.uid, old_ids)
        self.assertEqual((self.e.rare_reroll_charges, self.e.res['wood']), (1, 8))

    def test_exhaust_and_wood(self):
        e = self.e
        e.rare_reroll_charges = 0
        st = e.rng.getstate(); self.assertFalse(e.step(f'reroll:{self.u.uid}')[3]['accepted'])
        self.assertEqual((st, e.res['wood']), (e.rng.getstate(), 10))
        e.rare_reroll_charges = 2; e.res['wood'] = 1
        self.assertNotEqual(e.mask().get(f'reroll:{self.u.uid}'), 'allowed')
        e.pv = 2  # 리스크헷지: wCF=0, lumber check skipped
        self.assertEqual(e.mask()[f'reroll:{self.u.uid}'], 'allowed')
        e.step(f'reroll:{self.u.uid}'); self.assertEqual((e.res['wood'], e.rare_reroll_charges), (1, 1))

    def test_navi_charges_become_usable(self):
        for navi, n in (('navi:PPo:1', 3), ('navi:PPo:2', 4)):
            e = auto_env(); e.r = 20; e.res['wood'] = 100; e.step(navi)
            u = ep.make_attacker(ep.OO[3]); u.abilities = frozenset({'A0YE'}); e.army.append(u)
            used = 0
            while True:
                e.observe(); ids = [k for k, v in e.mask().items() if k.startswith('reroll:') and v == 'allowed']
                if not ids:
                    break
                e.step(ids[0]); used += 1
            self.assertEqual((used, e.rare_reroll_charges), (n, 0))

    def test_event_mode_combat_allowed(self):
        # Step40: lCF has no phase gate; mask-allowed:* runs mid-round (same as sell_*)
        e = auto_env(mode='event'); e.res['wood'] = 10
        u = ep.make_attacker(ep.OO[0]); u.abilities = frozenset({'A0YE'}); e.army.append(u); e._ensure_ids()
        e.step('advance')
        self.assertEqual(e.observe()['phase'], 'combat')
        self.assertEqual(e.mask().get(f'reroll:{u.uid}'), 'allowed')
        self.assertTrue(e.step(f'reroll:{u.uid}')[3]['accepted'])

    def test_policy_v10(self):
        self.assertGreaterEqual(lp.SCHEMA_VERSION, 10)  # v11 appends SPATIAL_FEATURES (test_spatial_move)
        self.assertEqual(lp.FEATURE_SCHEMA_V9, lp.FEATURE_SCHEMA_V8 + list(lp.GAMBLER_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V10, lp.FEATURE_SCHEMA_V9 + list(lp.REROLL_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V10)], lp.FEATURE_SCHEMA_V10)
        o = self.e.observe(); a = f'reroll:{self.u.uid}'
        self.assertIn(a, lp.policy_legal_actions(o))
        v = dict(zip(lp.FEATURE_SCHEMA, lp.LinearSoftmaxPolicy().feature_vector(o, a)))
        self.assertEqual(v['action:kind:reroll'], 1.0); self.assertEqual(v['reroll:caster_in_oO'], 1.0)
        self.assertGreater(v['reroll:charges'], 0.0)
        self.assertEqual(lp.LinearSoftmaxPolicy().feature_vector(o, 'noop')[len(lp.FEATURE_SCHEMA_V9):len(lp.FEATURE_SCHEMA_V10)], [0.0] * len(lp.REROLL_FEATURES))


if __name__ == '__main__':
    unittest.main()
