"""Shared-OI behaviour under the engine arithmetic, corrected to the canonical Blizzard.j ModuloInteger.

An earlier revision of this file pinned a hypothesis that is now refuted: it read
`set OI=ModuloInteger($10dcd*OI+1,$7fffffff)` (:4117) as able to leave OI negative, so that
the 3rd step from seed 1 was -1017563188 and Mto(1,100) was -46. The engine's own ModuloInteger is

    local integer modulus = dividend - (dividend / divisor) * divisor
    if (modulus < 0) then
        set modulus = modulus + divisor
    endif

with JASS integer division truncating toward zero. For the map's positive divisor the guard makes
the remainder non-negative, so OI is always in [0, 2^31-1) and :4111 always returns inside its
requested band. The negative values came from combat.modulo_integer dividing with FLOAT (`int(value /
modulus)`), which for |value| < modulus returned the negative dividend unchanged.

These tests now pin the faithful behaviour: the guard accepts every OI the map can produce, Mto stays
inside its band, and a deliberately out-of-range injected roll is still a contract failure. The
guarded state keeps its range check - it is now a check on the arithmetic, not a rule about the map.
"""
import random
import unittest

from ordr import quest_source as QS
from ordr.combat import ROLL_MODULUS, RollState, rolled_factor
from ordr.env import EpisodeEnv
from ordr.rules import Difficulty
from test_wildcard_autonomy import HELD


class ValidFixtureRoll:
    """Test arithmetic fixture: OI uniformly in [1, MOD-1] from python Random(seed), not the map LCG."""

    def __init__(self, seed):
        self.r = random.Random(seed)
        self.seed = 1

    def step(self):
        self.seed = self.r.randint(1, ROLL_MODULUS - 1)
        return self.seed


def neg_state():
    """The pre-fix third step from seed 1 - kept only as the float-division falsehood this file refutes."""
    r = RollState(1)
    r.step()
    r.step()
    return r


class Pure(unittest.TestCase):
    def test_no_map_lcg_step_is_ever_negative(self):
        # 3rd step from seed 1 used to be -1017563188 under the float-division defect; the engine
        # remainder is 69069*475628535+1 - 152807*$7fffffff = 1129920459.
        st = RollState(1)
        st.step(); st.step()
        self.assertEqual(st.step(), 1129920459)

    def test_guarded_valid_passes(self):
        g = QS.GuardedRollState(1)
        self.assertEqual(g.step(), 69070)

    def test_mto_stays_inside_the_band_for_a_uniform_oi(self):
        for oi in (0, 1, ROLL_MODULUS // 3, ROLL_MODULUS - 1):
            self.assertTrue(1 <= QS.mto_value(oi, 1, 100) <= 100, oi)

    def test_yto_stays_inside_the_band(self):
        g = QS.GuardedRollState(1)
        for _ in range(20):
            self.assertTrue(0.9 <= rolled_factor(0.9, 1.1, g) <= 1.1)

    def test_guarded_refuses_an_impossible_negative_oi(self):
        # contract check, not map behaviour: the map's ModuloInteger cannot produce it
        class Bad:
            def step(self):
                return -5
        g = QS.GuardedRollState(1)
        g.seed = 1
        original = QS.RollState.step
        QS.RollState.step = lambda self: -5
        try:
            with self.assertRaises(QS.InvalidSimulation):
                g.step()
        finally:
            QS.RollState.step = original

    def test_deal_assigns_a_quest_to_every_slot(self):
        q = QS.QuestState(QS.GuardedRollState(1))
        self.assertEqual(len(q.es), len(QS.POOL) - 12)
        for s in range(3):
            self.assertIn(q.ba[(0, s)], QS.POOL)

    def test_draw_index_guard(self):
        q = QS.QuestState(ValidFixtureRoll(1))

        class Big:
            def step(self):
                return ROLL_MODULUS - 1

        q.roll = Big()
        n = len(q.es)
        self.assertTrue(0 <= QS.mto_value(ROLL_MODULUS - 1, 0, n - 1) < n)
        self.assertIsNotNone(q._draw())


def fixture_env(seed=1000, mode='round'):
    e = EpisodeEnv()
    e.reset(seed, Difficulty.EASY, config=HELD, control_mode='policy', profile='autonomous', step_mode=mode,
            roll_state=ValidFixtureRoll(seed))
    return e


class EnvContract(unittest.TestCase):
    def test_production_train_resets_run_on_the_map_lcg(self):
        for seed in range(1000, 1005):
            e = EpisodeEnv()
            e.reset(seed, Difficulty.EASY, config=HELD, control_mode='policy', profile='autonomous')
            self.assertEqual(e.observe()['rng_contract']['roll_source'], 'guarded-map-lcg')
            self.assertIsNone(e.invalid)

    def test_fixture_labelled(self):
        e = fixture_env()
        self.assertEqual(e.observe()['rng_contract']['roll_source'], 'test-fixture')
        self.assertIsNone(e.invalid)

    def test_fixture_env_runs_a_recycle_without_an_invalid_mark(self):
        e = fixture_env()
        from test_recycle_quest import commons
        us = commons(e, 3)[:3]
        e.recycled = 2
        e.step(f'recycle:{us[0].uid}')
        self.assertIsNone(e.invalid)

    def test_game_reject_is_not_invalid(self):
        e = fixture_env()
        s = e.yto_state.seed
        self.assertFalse(e.step('quest_swap:7')[3]['accepted'])
        self.assertIsNone(e.invalid)
        self.assertEqual(e.yto_state.seed, s)

    def test_compat_unguarded_labelled(self):
        c = EpisodeEnv()
        c.reset(1000)
        self.assertIn('not source-verified', c.observe()['rng_contract']['compat'])
        self.assertNotIsInstance(c.yto_state, QS.GuardedRollState)
