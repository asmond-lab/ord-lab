"""Step38 item 1: game clock (w3a acas + caster w3u ucpt -> SPELL_EFFECT; acdn from the effect; move cancels; 'wait')."""
import unittest

from ordr import autonomous_rl as ARL
from ordr import game_clock as GC
from ordr.env import EpisodeEnv


def combat_env(seed=1):
    env = ARL.make_env(seed, 'EASY')
    env.step('advance')
    assert env._rc is not None
    return env


def recyclable(env):
    m = env.mask()
    return [k for k, v in m.items() if v == 'allowed' and isinstance(k, str) and k.startswith('recycle:')]


class MapData(unittest.TestCase):
    def test_w3a_times(self):
        self.assertAlmostEqual(GC.ability_times('A09G')[0], 0.1, places=5)
        self.assertEqual(GC.ability_times('A0B9')[:2], (1.0, 0.0))
        self.assertEqual(GC.ability_times('A0RN')[:2], (2.0, 5.0))
        self.assertEqual(GC.ability_times('A05D', 1)[1], 100.0)
        self.assertEqual(GC.ability_times('A05D', 2)[1], 80.0)
        self.assertAlmostEqual(GC.ability_times('A0CI')[1], 0.2, places=5)

    def test_missing_override_uses_base_slk_and_says_so(self):
        acas, _acdn, src = GC.ability_times('A080')
        self.assertEqual(acas, 0.0)
        self.assertIn('base AHpx Cast1 (engine-external SLK)', src[0])

    def test_cast_point_w3u_then_base(self):
        self.assertAlmostEqual(GC.cast_point('h060')[0], 0.225, places=5)
        self.assertIn('war3map.w3u', GC.cast_point('h060')[1])
        self.assertEqual(GC.cast_point('H0C4')[0], 0.0)
        self.assertEqual(GC.NAMED_CASTER_RAW, {'wW': 'H0C4', 'exchange': 'h0BU', 'sell_ship': 'h060'})

    def test_engine_external_is_cited(self):
        for e in GC.ENGINE_EXTERNAL:
            self.assertTrue(e['url'].startswith('http'))
            self.assertTrue(e['quote'] and e['residual'] and e['version'])

    def test_cast_spec(self):
        self.assertEqual(GC.cast_spec('sell:rare:7'), ('A0B9', 7, 7, 1))
        self.assertEqual(GC.cast_spec('recycle:3'), ('A09G', 3, 3, 1))
        self.assertEqual(GC.cast_spec('exchange:A0CI'), ('A0CI', 'exchange', None, 1))
        self.assertEqual(GC.cast_spec('search')[0], 'A05D')
        self.assertIsNone(GC.cast_spec('advance'))


class Clock(unittest.TestCase):
    def test_production_uses_event_mode(self):
        self.assertEqual(ARL.AUTONOMOUS_STEP_MODE, 'event')
        env = ARL.make_env(1, 'EASY')
        self.assertTrue(env.cast_clock)
        self.assertIn('game_time', env.observe())

    def test_recycle_lands_after_delay_not_at_order(self):
        env = combat_env()
        act = recyclable(env)[0]
        uid = int(act.split(':')[1])
        delay = GC.cast_delay(GC.cast_spec(act, env), env)[0]
        self.assertGreater(delay, 0.0)
        now = env.game_now()
        out = env.step(act)
        self.assertTrue(out[3]['casting'])
        self.assertAlmostEqual(out[3]['lands_at'], now + delay, places=6)
        self.assertIn(uid, [a.uid for a in env.army])  # not yet sold
        while env.pending_casts and env.mask().get('wait') == 'allowed':
            env.step('wait')
        self.assertEqual(env.pending_casts, [])
        self.assertNotIn(uid, [a.uid for a in env.army])
        self.assertGreaterEqual(env.game_now(), now + delay)
        self.assertEqual([e[0] for e in env.cast_log][-2:], ['ordered', 'effect'])

    def test_cooldown_masks_cast(self):
        env = combat_env()
        act = recyclable(env)[0]
        uid = int(act.split(':')[1])
        env.cooldowns[(uid, 'A09G')] = env.game_now() + 2.0
        self.assertEqual(env.mask()[act], 'cooldown')
        self.assertEqual(env.mask().get('wait'), 'allowed')

    def test_move_cancels_pending_cast(self):
        # fixture: initial wisps have no traced position yet (Step38 item 2), so the unit is given a known_fixture
        # position at the start location (-3776,4480) :84095; the move key is then in the env's own mask.
        env = combat_env()
        act = recyclable(env)[0]
        uid = int(act.split(':')[1])
        env.world.set_known(uid, (-3776.0, 4480.0), 'fixture')
        mv = f'move:{uid}:entry'
        self.assertEqual(env.mask().get(mv), 'allowed')
        env.step(act)
        self.assertEqual(len(env.pending_casts), 1)
        env.step(mv)
        self.assertEqual(env.pending_casts, [])
        self.assertIn('cancelled', [e[0] for e in env.cast_log])
        self.assertIn(uid, [a.uid for a in env.army])

    def test_wait_needs_a_clock_event(self):
        env = combat_env()
        self.assertEqual(env.mask().get('wait'), 'unavailable')
        self.assertFalse(env.step('wait')[3].get('accepted'))


class Casting(unittest.TestCase):
    def test_identical_pending_cast_is_masked_casting(self):
        env = combat_env()
        act = recyclable(env)[0]
        env.step(act)
        self.assertEqual(env.mask()[act], 'casting')
        self.assertEqual(len(env.pending_casts), 1)

    def test_round_mode_autonomous_has_no_clock(self):
        from test_wildcard_autonomy import auto_env
        self.assertFalse(auto_env().cast_clock)
        self.assertTrue(auto_env(mode='event').cast_clock)


class Compat(unittest.TestCase):
    def test_compat_has_no_clock(self):
        env = EpisodeEnv()
        env.reset(1000)
        self.assertFalse(env.cast_clock)
        self.assertNotIn('wait', env.mask())
        self.assertIsNone(getattr(env, 'cast_tick', None))


class Audit(unittest.TestCase):
    def test_clock_families_engine_approx_with_evidence(self):
        from ordr import action_audit as A
        from ordr.eval_preflight import engine_approx_evidenced
        fams = {f['stable_id']: f for f in A.families()}
        for sid in A.STEP38_CLOCK_FAMILIES:
            self.assertEqual(fams[sid]['fidelity'], 'engine-approx', sid)
            self.assertTrue(engine_approx_evidenced(fams[sid]), sid)
            for r in fams[sid]['remaining_unmodelled']:
                self.assertTrue(r.startswith('engine runtime only'), (sid, r))
        self.assertIn('wait', fams['advance']['env_actions'])
        self.assertEqual(fams['trait']['fidelity'], 'partial')
        self.assertEqual(fams['wildcard']['fidelity'], 'engine-approx')  # step43: the Hv board is modelled; clock only


if __name__ == '__main__':
    unittest.main()
