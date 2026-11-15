"""The cap check fires on the map's 0.5s grid, all round long - not once per round.

This file used to assert the opposite ("the cap check fires exactly once per round", "the check is a
single sample"). That reading came from U0o, the round-start one-shot:

    :29347  function U0o takes nothing returns nothing
    :29348      call n0o()
    :29349      call DisableTrigger(Rk)

but it only describes the separate Rk timer, which nQ -> s0o re-arms at the end of spawning (:69246
`call EnableTrigger(Rk)`), and it is not where n0o usually runs. n0o is the condition of trigger WQ
(:84039 `call TriggerAddCondition(WQ,Condition(jH))`, :79521 `set jH=function n0o`), and WQ is evaluated
at the end of every spawn tick: :58329 `call TriggerEvaluate(WQ)` in l0o and :52306 in g0o, on the 0.5s
spawn timer (:28079 `call TimerStart(Kk,.5,true,SH)`). There is no DisableTrigger(WQ) anywhere, and n0o
itself has no per-round guard, so each evaluation while `iv[v0o]>=Xp` (:29300) spends a `wp` credit
(:29318) and loses at zero (:29319-:29322). An over-cap line burns 20 credits in 10 seconds.

tests/test_unit_cap_frequency_source.py holds the full citation set; this file keeps the wiring checks.
"""
from __future__ import annotations

import unittest


class CapCheckWiring(unittest.TestCase):
    def test_the_map_disables_only_the_secondary_timer_at_round_start(self):
        from ordr.rules import RK_ONCE
        self.assertIn('call n0o()', RK_ONCE.snippet)
        self.assertIn('DisableTrigger(Rk)', RK_ONCE.snippet)

    def test_the_secondary_timer_is_re_enabled_after_spawning(self):
        from ordr.rules import S0O_BODY
        self.assertIn('EnableTrigger(Rk)', S0O_BODY.snippet)

    def test_it_ticks_every_half_second(self):
        from ordr.rules import OVERFLOW_TIMER
        self.assertIn('TriggerRegisterTimerEvent(Rk,.5,true)', OVERFLOW_TIMER.snippet)

    def test_the_cap_check_is_wq_not_only_rk(self):
        from ordr.rules import OVERFLOW_ROUND_START, OVERFLOW_SPAWN_TICK, OVERFLOW_WQ_CONDITION
        self.assertIn('Condition(jH)', OVERFLOW_WQ_CONDITION.snippet)
        self.assertIn('TriggerEvaluate(WQ)', OVERFLOW_SPAWN_TICK.snippet)
        self.assertIn('TriggerEvaluate(bk)', OVERFLOW_ROUND_START.snippet)

    def test_the_check_body_holds_the_cap_comparison(self):
        from ordr.objects import UNPACK
        text = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertIn('if iv[v0o]>=Xp then', text)
        self.assertIn('call TriggerEvaluate(WQ)', text)
        self.assertIn('TriggerAddCondition(WQ,Condition(jH))', text)
        self.assertNotIn('DisableTrigger(WQ)', text)


class SimulatorMatchesTheCadence(unittest.TestCase):
    def test_the_spawn_clock_is_half_a_second(self):
        from ordr.episode import SPAWN_TICK
        self.assertEqual(SPAWN_TICK, 0.5)

    def test_the_cap_is_re_evaluated_every_half_second_of_round_time(self):
        import inspect

        from ordr import episode
        source = inspect.getsource(episode.RoundCombat)
        self.assertIn('self.cap_t = 0.0', source)
        self.assertIn('if t + 1e-9 >= self.cap_t:', source)
        self.assertIn('self.cap_t += SPAWN_TICK', source)

    def test_a_long_overrun_burns_the_whole_budget(self):
        from ordr.fidelity import FidelityConfig
        from ordr.env import EpisodeEnv
        from ordr.rules import Difficulty, unit_count_limit
        env = EpisodeEnv()
        env.reset(1000, Difficulty.NORMAL, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        env.line.extend([[1e12, 0.0, 0.0, 0.0, None]] * (unit_count_limit(Difficulty.NORMAL, env.r) + 5))
        before = env.deaths
        steps = 0
        while not env.terminated and steps < 500:
            env.step('advance')
            steps += 1
            if env.deaths != before:
                break
        self.assertLess(env.deaths, before)


if __name__ == '__main__':
    unittest.main()
