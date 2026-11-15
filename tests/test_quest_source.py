"""Step 25: source quest assignment (t5t/x5t/B1t) + quest_swap:<slot> + assigned-only completion. RED first."""
import unittest
from ordr import episode as ep, linear_policy as lp
from ordr import quest_source as QS
from ordr.env import EpisodeEnv
from ordr.combat import RollState
from ordr.trait_use import _map_text
from test_wildcard_autonomy import auto_env, TestArithmeticRoll  # step 28: RollState(n) deals hit negative OI (fail-closed)
from test_recycle_quest import commons, snap

L = _map_text().split('\n')


class Citations(unittest.TestCase):
    def test_lines(self):
        self.assertIn('local integer I5t=Mto(0,Q5t)', L[4899]); self.assertIn('set es[I5t]=es[Q5t]', L[4901])
        self.assertIn('exitwhen f1t>=q1t', L[4909]); self.assertIn('call t5t(Player(N5t))', L[5192])
        self.assertIn('qA[y1t] or dA[l1t] or BA[l1t]==0', L[6644]); self.assertIn('set qA[y1t]=true', L[6657])
        self.assertIn('set OI=ModuloInteger($10dcd*OI+1,$7fffffff)', L[4116]); self.assertIn('set Wo[Aoo]=0', L[57283])
        self.assertIn('call AcF("QUST_INDX",Ppt)', L[83981]); self.assertIn("'리사이클' 완료", L[8660])
        self.assertIn('opo($51303031,djF,yE[djF])', L[51988]); self.assertIn("'오늘만산다' 완료", L[51998])
        self.assertIn('opo($51303132', L[11740]); self.assertIn("'유닛조합(왜곡)'", '\n'.join(L[11740:11760]))


class Pure(unittest.TestCase):
    def test_pool_and_deal_no_dup(self):
        self.assertEqual(QS.POOL, tuple('Q%03d' % i for i in range(18)))
        q = QS.QuestState(TestArithmeticRoll(12345)); dealt = [q.ba[(p, s)] for p in range(4) for s in range(3)]
        self.assertEqual(len(set(dealt)), 12); self.assertEqual(sorted(dealt + q.es), sorted(QS.POOL))
        self.assertEqual(QS.QuestState(TestArithmeticRoll(12345)).ba, q.ba)                       # same OI -> same deal
        self.assertNotEqual(QS.QuestState(TestArithmeticRoll(54321)).ba, q.ba)

    def test_mto_lcg(self):
        r = RollState(1); self.assertEqual(QS.mto(r, 0, 17), int(69070 / 0x7fffffff * 18)); self.assertEqual(r.seed, 69070)  # step 26: shared RollState

    def test_swap_rules(self):
        q = QS.QuestState(TestArithmeticRoll(777)); old = q.slots()[1]; nslot = len(q.es)
        self.assertFalse(q.swap(3, 1)); self.assertFalse(q.swap(-1, 1)); self.assertFalse(q.swap(1, 10))
        self.assertEqual(q.slots()[1], old)
        self.assertTrue(q.swap(1, 9)); self.assertNotEqual(q.slots()[1], old); self.assertIn(old, q.es)
        self.assertEqual(len(q.es), nslot); self.assertFalse(q.swap(0, 2))  # one use per player total
        q2 = QS.QuestState(TestArithmeticRoll(777)); q2.complete(q2.slots()[2]); self.assertFalse(q2.swap(2, 1)); self.assertTrue(q2.swap(0, 1))

    def test_complete_once_assigned_only(self):
        q = QS.QuestState(TestArithmeticRoll(5)); c = q.slots()[0]; un = q.es[0]
        self.assertTrue(q.complete(c)); self.assertFalse(q.complete(c)); self.assertFalse(q.complete(un))

    def test_table_names(self):
        self.assertEqual(set(QS.SOURCE_QUESTS), set(QS.POOL))
        self.assertEqual(QS.SOURCE_QUESTS['Q016'][0], '리사이클'); self.assertEqual(QS.SOURCE_QUESTS['Q011'][0], '유닛조합(제한)')
        self.assertEqual(QS.COMBO_LEGACY_KEY['Q011'], 'Q001')   # legacy env key known-wrong label


def env_with(codes, seed=1000):
    """TEST FIXTURE: overwrite player-0 slots after the source deal (labelled fixture, not a production path)."""
    e = auto_env()
    for s, c in enumerate(codes):
        e.quest_state.ba[(0, s)] = c; e.quest_state.done[(0, s)] = False
    return e


class Env(unittest.TestCase):
    def test_assigned_at_reset_observed(self):
        e = auto_env(); o = e.observe()
        self.assertEqual(len(o['quest_slots']), 3); self.assertEqual(o['quest_swap_used'], False)
        self.assertTrue(all(s['code'] in QS.POOL and s['done'] is False for s in o['quest_slots']))
        self.assertIn('not a whole-engine call-order', o['quest_contract']['rng'])  # step 26 shared OI
        e2 = auto_env(); self.assertEqual(e2.observe()['quest_slots'], o['quest_slots'])   # repeat reset identical
        c = EpisodeEnv(); c.reset(1000); self.assertIsNone(getattr(c, 'quest_state', None))  # compat untouched

    def test_swap_action_and_rng_domain(self):
        e = auto_env(); st = e.rng.getstate(); old = e.observe()['quest_slots'][0]['code']
        for s in range(3):
            self.assertEqual(e.mask()[f'quest_swap:{s}'], 'allowed')
        self.assertNotIn('quest_swap:3', e.mask())
        self.assertTrue(e.step('quest_swap:0')[3]['accepted']); self.assertEqual(e.rng.getstate(), st)
        self.assertNotEqual(e.observe()['quest_slots'][0]['code'], old); self.assertTrue(e.observe()['quest_swap_used'])
        s0 = snap(e); qs = dict(e.quest_state.ba)
        for a in ('quest_swap:1', 'quest_swap:3', 'quest_swap:x'):
            self.assertFalse(e.step(a)[3]['accepted'])
        self.assertEqual((snap(e), e.quest_state.ba), (s0, qs))

    def test_late_and_done_rejected(self):
        e = auto_env(); e.r = 10; s0 = snap(e); qs = dict(e.quest_state.ba)
        self.assertEqual(e.mask()['quest_swap:0'], 'unavailable'); self.assertFalse(e.step('quest_swap:0')[3]['accepted'])
        self.assertEqual((snap(e), e.quest_state.ba), (s0, qs))
        e = auto_env(); e.quest_state.done[(0, 1)] = True
        self.assertEqual(e.mask()['quest_swap:1'], 'unavailable'); self.assertEqual(e.mask()['quest_swap:0'], 'allowed')

    def test_legacy_accept_any_still_closed(self):
        e = auto_env()
        for q in ep.QUEST_SPECS:
            self.assertEqual(e.mask()[f'quest:{q}'], 'unavailable')

    def test_recycle_quest_assigned_round_end_once(self):
        e = env_with(['Q016', 'Q000', 'Q002']); us = commons(e, 9)[:9]; sw = e.select_wisps
        for a in us:
            e.step(f'recycle:{a.uid}')
        self.assertEqual(e.select_wisps, sw)                    # Cdo checks at round end, not on sale
        e._quest_round_end(); self.assertEqual(e.select_wisps, sw + 2); self.assertTrue(e.observe()['quest_slots'][0]['done'])
        e._quest_round_end(); self.assertEqual(e.select_wisps, sw + 2)   # once
        self.assertEqual(e.recycled, 9)                           # base 3-sale e0IX/wood path unchanged & separate

    def test_recycle_unassigned_no_bonus(self):
        e = env_with(['Q000', 'Q002', 'Q003']); us = commons(e, 9)[:9]; sw = e.select_wisps
        for a in us:
            e.step(f'recycle:{a.uid}')
        e._quest_round_end(); self.assertEqual(e.select_wisps, sw)

    def test_swapped_out_cannot_complete(self):
        e = env_with(['Q016', 'Q000', 'Q002']); e.recycled = 9
        self.assertTrue(e.step('quest_swap:0')[3]['accepted'])
        self.assertIsNone(e.quest_state.slot_of('Q016'))          # drawn before push-back: cannot redraw Q016
        e._quest_round_end(); self.assertNotIn('Q016', e.quest_log)

    def test_combo_quest_source_key(self):
        raw = next(r for r in sorted(ep._fields()) if 'A909' in ep.unit_abilities(r))
        e = env_with(['Q017', 'Q000', 'Q002']); e.army.append(ep.make_attacker(raw)); w = e.res['wood']
        e._quest_tick(); self.assertEqual(e.res['wood'], w + 5); self.assertEqual(e.quest_log, ['Q017'])
        e._quest_tick(); self.assertEqual(e.res['wood'], w + 5)
        e = env_with(['Q000', 'Q002', 'Q003']); e.army.append(ep.make_attacker(raw)); w = e.res['wood']
        e._quest_tick(); self.assertEqual(e.res['wood'], w)       # unassigned -> no reward
    def test_today_only_gated(self):
        # step 26: Q001 counts e018 USES (qt), not holdings
        e = env_with(['Q000', 'Q002', 'Q003']); e.select_wisps = 11; e._mission_tick(); self.assertEqual(e.select_wisps, 11)
        e = env_with(['Q001', 'Q002', 'Q003']); e.select_wisps = 11; e._mission_tick(); self.assertEqual(e.select_wisps, 11)
        for _ in range(11):
            e.step('select_wisp:h001')
        self.assertEqual(e.select_wisps, 3)

    def test_unmodelled_marked(self):
        o = env_with(['Q000', 'Q014', 'Q005']).observe()
        self.assertEqual([s['model'] for s in o['quest_slots']], ['modelled', 'modelled', 'modelled'])

    def test_every_source_quest_is_now_modelled(self):
        from ordr import quest_source as QS
        left = [k for k, v in QS.SOURCE_QUESTS.items() if v[2] != 'modelled']
        self.assertEqual(left, [])

    def test_combat_fail_closed_documented(self):
        self.assertIn('combat', auto_env().observe()['quest_contract']['in_combat'])


class Policy(unittest.TestCase):
    def test_supported_schema(self):
        for s in range(3):
            self.assertTrue(lp.action_supported(f'quest_swap:{s}'))
        self.assertFalse(lp.action_supported('quest_swap:3')); self.assertEqual(lp.SCHEMA_VERSION, 28)  # step36 v20: designer thresholds deprecated + raw cap/fuses appended  # step35 v19: DPS slots deprecated + shown damage appended  # step 26 QUEST_SLOT_FEATURES (v18)
        self.assertEqual(lp.FEATURE_SCHEMA_V17, lp.FEATURE_SCHEMA_V16 + list(lp.QUEST_SWAP_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V18, lp.FEATURE_SCHEMA_V17 + list(lp.QUEST_SLOT_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V16, lp.FEATURE_SCHEMA_V15 + list(lp.RECYCLE_FEATURES))

    def test_legal_and_argmax(self):
        e = auto_env(); o = e.observe(); legal = lp.policy_legal_actions(o)
        for s in range(3):
            self.assertIn(f'quest_swap:{s}', legal)
        w = [0.0] * len(lp.FEATURE_SCHEMA); w[lp.FEATURE_SCHEMA.index('action:kind:quest_swap')] = 5.0
        a = lp.LinearSoftmaxPolicy(weights=w).act_argmax(o)[0]; self.assertTrue(a.startswith('quest_swap:'))
        self.assertTrue(e.step(a)[3]['accepted'])
        o2 = e.observe(); self.assertFalse(any(x.startswith('quest_swap:') for x in lp.policy_legal_actions(o2)))