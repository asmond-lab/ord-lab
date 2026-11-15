"""Step 24: 흔함 판매 recycle:<uid> (A09G caster, Kdt(12,A09G) :83543 -> G5o :13251) and quest fail-closed in autonomous
(quests are assigned randomly by t5t :4906 / x5t :4898 at start; the player can only reroll one slot once before r10,
B1t :6636 - an env 'quest:<code>' accept-any choice is not a map action). Written BEFORE implementation (RED first)."""
import json, os, random, tempfile, unittest
from ordr import episode as ep, linear_policy as lp, unit_state as US
from ordr.env import EpisodeEnv
from ordr.trait_use import _map_text
from test_wildcard_autonomy import auto_env


def _fixed_roll(v):
    from test_shared_oi import FixedRoll
    return FixedRoll(v, 1, 100)  # step 26: autonomous recycle 35% draws the shared map OI (yto_state)

L = _map_text().split('\n')


class FixedRng(random.Random):
    """Labelled TEST RNG."""
    def __init__(self, v):
        super().__init__(0); self.v = v
    def randint(self, a, b):
        return self.v


def commons(e, n, raw='h001'):
    for _ in range(n):
        e.army.append(ep.make_attacker(raw))   # TEST FIXTURE units
    e._ensure_ids()
    return [a for a in e.army if a.raw == raw]


def snap(e):
    return (e.rng.getstate(), dict(e.res), [a.uid for a in e.army], e.recycled, e.held_wisps, e.pending_wisps, e.select_wisps)


class Citations(unittest.TestCase):
    def test_lines(self):
        self.assertIn('Kdt(12,$41303947,cWt)', L[83542]); self.assertIn('set cWt=function G5o', L[80700])
        self.assertIn('local unit L5o=GetTriggerUnit()', L[13252]); self.assertIn('set Wo[c5o]=Wo[c5o]+1', L[13257])
        self.assertIn('if Mto(1,$64)<=35 then', L[13262]); self.assertIn('if Wo[ndo]>=9 then', L[8656])
        self.assertIn('if Dk>=10', L[6644]); self.assertIn('call x5t(d1t,f1t)', L[4910])


class Recycle(unittest.TestCase):
    def test_mask_per_unit_and_plain_closed(self):
        e = auto_env(); us = commons(e, 2); m = e.mask()
        self.assertEqual(m['recycle'], 'unavailable'); self.assertEqual(m['fuse'], 'unavailable')
        for a in us:
            self.assertEqual(m[f'recycle:{a.uid}'], 'allowed')
        us[0].removed = frozenset({'A09G'}); self.assertNotEqual(e.mask().get(f'recycle:{us[0].uid}'), 'allowed')
        e2 = EpisodeEnv(); e2.reset(1000); commons(e2, 1); self.assertEqual(e2.mask()['recycle'], 'allowed')   # compat unchanged

    def test_exact_target_and_rng(self):
        e = auto_env(); us = commons(e, 3); st = e.rng.getstate(); h = e.held_wisps
        self.assertTrue(e.step(f'recycle:{us[1].uid}')[3]['accepted'])
        self.assertNotIn(us[1], e.army); self.assertIn(us[0], e.army); self.assertIn(us[2], e.army)
        self.assertEqual((e.recycled, e.rng.getstate()), (1, st))           # points 1,2: no Mto
        e.step(f'recycle:{us[0].uid}'); self.assertEqual(e.rng.getstate(), st)
        e.yto_state = _fixed_roll(35); w = e.res['wood']; e.step(f'recycle:{us[2].uid}')
        self.assertEqual((e.recycled, e.res['wood'] - w, e.held_wisps - h), (3, 1, 1))

    def test_36_no_wood(self):
        e = auto_env(); us = commons(e, 3); e.recycled = 2; e.yto_state = _fixed_roll(36); w = e.res['wood']
        e.step(f'recycle:{us[0].uid}'); self.assertEqual(e.res['wood'], w)

    def test_nine_no_unassigned_quest_reward(self):
        e = auto_env(); us = commons(e, 1); e.recycled = 8; e.yto_state = _fixed_roll(99); sw = e.select_wisps
        e.step(f'recycle:{us[0].uid}'); self.assertEqual(e.select_wisps, sw)   # 리사이클 is a quest (:8657), not assigned here
        self.assertIn('quest', e.observe()['recycle_contract']['nine_sales'])

    def test_invalid_no_state(self):
        e = auto_env(); us = commons(e, 1); other = ep.make_attacker('h03T'); e.army.append(other); e._ensure_ids(); s = snap(e)
        for a in (f'recycle:{other.uid}', 'recycle:99999', 'recycle:x', 'recycle'):
            self.assertFalse(e.step(a)[3]['accepted'], a)
        self.assertEqual(snap(e), s)

    def test_recycle_is_allowed_mid_round(self):
        e = auto_env(mode='event'); us = commons(e, 1); e.step('advance'); self.assertIsNotNone(e._rc)
        before = len(e.army)
        _o, _r, _d, info = e.step(f'recycle:{us[0].uid}')
        self.assertTrue(info['accepted'], 'G5o :13251 has no round or combat guard')
        from test_wildcard_autonomy import land_casts
        land_casts(e)  # step38: lands at SPELL_EFFECT
        self.assertEqual(len(e.army), before - 1)


class Quest(unittest.TestCase):
    def test_autonomous_closed_compat_open(self):
        e = auto_env(); s = snap(e)
        for q in ep.QUEST_SPECS:
            self.assertEqual(e.mask()[f'quest:{q}'], 'unavailable'); self.assertFalse(e.step(f'quest:{q}')[3]['accepted'])
        self.assertEqual(snap(e), s); self.assertIn('t5t', e.observe()['quest_contract']['assignment'])
        e2 = EpisodeEnv(); e2.reset(1000); self.assertEqual(e2.mask()['quest:Q001'], 'allowed')


class Policy(unittest.TestCase):
    def test_supported_legal_argmax(self):
        e = auto_env(); us = commons(e, 2); o = e.observe()
        self.assertTrue(lp.action_supported(f'recycle:{us[0].uid}')); self.assertFalse(lp.action_supported('recycle:x'))
        legal = lp.policy_legal_actions(o)
        for a in us:
            self.assertIn(f'recycle:{a.uid}', legal)
        self.assertNotIn('recycle', legal)
        w = [0.0] * len(lp.FEATURE_SCHEMA); w[lp.FEATURE_SCHEMA.index('action:kind:recycle')] = 5.0
        a = lp.LinearSoftmaxPolicy(weights=w).act_argmax(o)[0]; self.assertTrue(a.startswith('recycle:'))
        self.assertTrue(e.step(a)[3]['accepted'])

    def test_schema_v16(self):
        self.assertEqual(lp.SCHEMA_VERSION, 28)  # step36 v20: designer thresholds deprecated + raw cap/fuses appended  # step35 v19: DPS slots deprecated + shown damage appended  # step 26 QUEST_SLOT_FEATURES (v18)  # step 25 QUEST_SWAP_FEATURES (v17)
        self.assertEqual(lp.FEATURE_SCHEMA_V15, lp.FEATURE_SCHEMA_V14 + list(lp.CPO_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V16, lp.FEATURE_SCHEMA_V15 + list(lp.RECYCLE_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V17, lp.FEATURE_SCHEMA_V16 + list(lp.QUEST_SWAP_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V18, lp.FEATURE_SCHEMA_V17 + list(lp.QUEST_SLOT_FEATURES))

    def test_v15_migrate_exact(self):
        rng = random.Random(5); w15 = [rng.uniform(-1, 1) for _ in lp.FEATURE_SCHEMA_V15]
        p = os.path.join(tempfile.mkdtemp(), 'w.json')
        with open(p, 'w') as fh:
            json.dump({'feature_schema': lp.FEATURE_SCHEMA_V15, 'weights': w15}, fh)
        pol = lp.LinearSoftmaxPolicy.load(p, migrate=True); e = auto_env(); commons(e, 2); o = e.observe()
        for a in lp.policy_legal_actions(o):
            if a.startswith('recycle:'):
                continue
            v = lp.feature_vector(o, a)
            self.assertAlmostEqual(sum(x * y for x, y in zip(pol.weights, v)), sum(x * y for x, y in zip(w15, v[:len(w15)])), 12)


if __name__ == '__main__':
    unittest.main()
