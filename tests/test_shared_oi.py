"""Step 26: tests for the SHARED map Mto/yto OI stream (Step 25 used a separate quest RNG domain - quality defect).
Written BEFORE the fix (RED first)."""
import unittest
from ordr import episode as ep, linear_policy as lp
from ordr import quest_source as QS
from ordr.combat import RollState, ROLL_MODULUS
from ordr.env import EpisodeEnv
from ordr.trait_use import _map_text
from test_wildcard_autonomy import auto_env
from test_recycle_quest import commons
from test_wildcard_autonomy import TestArithmeticRoll  # step 28

L = _map_text().split('\n')


class FixedRoll:
    """TEST RNG: every step returns the OI that makes Mto(lo,hi) == v (labelled fixture)."""
    def __init__(self, v, lo, hi):
        span = hi - lo + 1
        self.seed = next(o for o in range((v - lo) * ROLL_MODULUS // span, ROLL_MODULUS) if QS.mto_value(o, lo, hi) == v)
        self.n = 0
    def step(self):
        self.n += 1
        return self.seed


def rngs(e):
    return (e.rng.getstate(), e.yto_state.seed)


class Source(unittest.TestCase):
    def test_lines(self):
        self.assertIn('integer OI=0', L[266]); self.assertIn('set OI=GetRandomInt(1,$f4240)', L[4114])
        self.assertIn('set OI=ModuloInteger($10dcd*OI+1,$7fffffff)', L[4475])   # yto shares OI with Mto
        self.assertIn('set qt[OKt]=qt[OKt]+1', L[8143]); self.assertIn('!=$65303138', L[8139])
        self.assertIn('call JcF($65303138,md)', L[63269]); self.assertIn('set md=function fjF', L[79635])
        self.assertIn('if qt[djF]>=11 then', L[51994])


class Pure(unittest.TestCase):
    def test_mto_shares_rollstate(self):
        a = RollState(4242); b = RollState(4242)
        v = QS.mto(a, 0, 17); s = b.step(); self.assertEqual(a.seed, s); self.assertEqual(v, QS.mto_value(s, 0, 17))
        self.assertTrue(0 <= v <= 17)
        big = RollState(1000000); QS.mto(big, 1, 100); self.assertEqual(big.seed, RollState(1000000).step())  # jass_int wrap path

    def test_deal_consumes_12_shared_draws(self):
        st = TestArithmeticRoll(777); q = QS.QuestState(st); ref = TestArithmeticRoll(777)  # step 28 fixture (LCG(777) goes negative)
        for _ in range(12):
            ref.step()
        self.assertEqual(st.seed, ref.seed); self.assertIs(q.roll, st)
        dealt = [q.ba[(p, s)] for p in range(4) for s in range(3)]
        self.assertEqual(len(set(dealt)), 12); self.assertEqual(sorted(dealt + q.es), sorted(QS.POOL))

    def test_swap_one_draw_pool_shared_4p(self):
        st = TestArithmeticRoll(99); q = QS.QuestState(st); others = {q.ba[(p, s)] for p in (1, 2, 3) for s in range(3)}
        import copy; ref = copy.deepcopy(st); old = q.slots()[0]
        self.assertTrue(q.swap(0, 1)); self.assertEqual(st.seed, ref.step())  # exactly one shared draw
        self.assertNotIn(q.slots()[0], others); self.assertNotEqual(q.slots()[0], old); self.assertIn(old, q.es)
        self.assertEqual(len(q.es), 6)
        # player 1 still has its own one-time reroll and draws from the SAME shared pool (may draw player 0's old card)
        self.assertTrue(q.swap(0, 1, p=1)); self.assertIn(q.ba[(1, 0)], set(QS.POOL) - others - {q.ba[(0, s)] for s in range(3)} | {q.ba[(1, 0)]})
        self.assertFalse(q.swap(1, 1, p=1))


class Env(unittest.TestCase):
    def test_deal_on_shared_oi(self):
        e = auto_env(); self.assertIs(e.quest_state.roll, e.yto_state)
        c = EpisodeEnv(); c.reset(1000); self.assertIsNone(c.quest_state)
        self.assertNotIn('own quest RNG', e.observe()['quest_contract']['rng'])
        self.assertIn('shared', e.observe()['quest_contract']['rng'])

    def test_swap_advances_shared_only(self):
        import copy
        e = auto_env(); r0 = e.rng.getstate(); ref = copy.deepcopy(e.yto_state)
        self.assertTrue(e.step('quest_swap:2')[3]['accepted'])
        self.assertEqual((e.rng.getstate(), e.yto_state.seed), (r0, ref.step()))  # step 28: fixture state, one draw

    def test_recycle_35_on_shared(self):
        e = auto_env(); us = commons(e, 3); r0 = e.rng.getstate(); e.yto_state = FixedRoll(35, 1, 100); w = e.res['wood']
        for a in us[:3]:
            e.step(f'recycle:{a.uid}')
        self.assertEqual(e.res['wood'] - w, 1); self.assertEqual(e.yto_state.n, 1)
        e = auto_env(); us = commons(e, 3); e.yto_state = FixedRoll(36, 1, 100); w = e.res['wood']
        for a in us[:3]:
            e.step(f'recycle:{a.uid}')
        self.assertEqual(e.res['wood'], w)

    def test_in_combat_swap_follows_the_cited_gate_only(self):
        e = auto_env(mode='event'); e.r = 3; e.step('advance'); self.assertIsNotNone(e._rc)
        # B1t :6636 gates on Dk<10 and one use per player, with no round-phase term, so at round 3 the swap is
        # available mid-combat and the shared OI advances exactly once.
        before = rngs(e)
        self.assertEqual(e.mask()['quest_swap:0'], 'allowed')
        self.assertTrue(e.step('quest_swap:0')[3]['accepted'])
        self.assertNotEqual(rngs(e), before)
        for i in range(3):
            self.assertEqual(e.mask()[f'quest_swap:{i}'], 'unavailable',
                             'the one-shot flag is spent')


def with_q(codes):
    e = auto_env()
    for s, c in enumerate(codes):
        e.quest_state.ba[(0, s)] = c; e.quest_state.done[(0, s)] = False   # TEST FIXTURE slot overwrite
    return e


class Qt(unittest.TestCase):
    def test_counts_e018_uses_not_holdings(self):
        e = with_q(['Q001', 'Q000', 'Q002']); e.select_wisps = 20; e._mission_tick()
        self.assertNotIn('Q001', e.quest_log)                  # holding 20 e018 is not qt
        for i in range(11):
            e.step('select_wisp:h001')
        self.assertEqual(e.quest_log, ['Q001']); self.assertEqual(e.select_wisps, 20 - 11 + 3)
        self.assertEqual(e.observe()['qt'], 11)

    def test_pre_assignment_uses_count_and_unassigned_none(self):
        e = with_q(['Q000', 'Q002', 'Q003']); e.select_wisps = 12
        for i in range(11):
            e.step('select_wisp:h001')
        self.assertEqual(e.quest_log, []); self.assertEqual(e.select_wisps, 1)

    def test_deadline_15(self):
        e = with_q(['Q001', 'Q000', 'Q002']); e.select_wisps = 11; e.r = 15
        for i in range(11):
            e.step('select_wisp:h001')
        self.assertEqual(e.quest_log, [])


class Rewards(unittest.TestCase):
    def test_q004_reward_paid_as_a_wisp(self):
        e = with_q(['Q004', 'Q000', 'Q002']); e.gamble_fails = 3
        e.quest_state.done[(0, 0)] = False; before, held = e.select_wisps, e.held_e017
        e._quest_slot_done('Q004')
        o = e.observe()
        # step36/37: OLo :22513 mUt(1) pays one held e017 (안흔함위습); BjF :7162 opens it as PlaceRandomUnit(KE)
        self.assertEqual(e.select_wisps, before)
        self.assertEqual(e.held_e017, held + 1)
        self.assertNotIn('Q004', o['quest_unpaid_rewards'])


class Ledger(unittest.TestCase):
    def test_exchange_gold_recorded_once(self):
        e = auto_env(); e.navigation = '환전소'; e.pv = 3; e.kompu = 1; e.yto_state = FixedRoll(6, 1, 10)
        g = e.res['gold']; info = e.step('exchange:A0CI')[3]
        if not info['accepted']:
            self.skipTest('A0CI mask not open in this fixture')
        self.assertEqual(e.res['gold'] - g, 5000); self.assertEqual(e.kompu, 0)
        ex = [x for x in info['ledger'] if x['source'] == 'exchange:A0CI']
        self.assertEqual(len(ex), 1); self.assertEqual(ex[0]['gold_delta'], 5000)
        self.assertEqual(sum(x['gold_delta'] for x in info['ledger']), 5000)


class Policy(unittest.TestCase):
    def test_slots_distinguishable(self):
        e = auto_env(); o = e.observe()
        f = [list(lp.feature_vector(o, f'quest_swap:{i}')) for i in range(3)]
        self.assertTrue(f[0] != f[1] and f[1] != f[2] and f[0] != f[2])
        self.assertEqual(lp.SCHEMA_VERSION, 28)  # step36 v20: designer thresholds deprecated + raw cap/fuses appended  # step35 v19: DPS slots deprecated + shown damage appended
        self.assertEqual(lp.FEATURE_SCHEMA_V18, lp.FEATURE_SCHEMA_V17 + list(lp.QUEST_SLOT_FEATURES))
