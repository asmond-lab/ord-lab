"""The unit-count cap is evaluated every 0.5s, not once per round, and the simulator must match.

Call chain, read from war3map-recovered.j:

    :29287  function n0o takes nothing returns nothing        -> the cap check body
    :29300      if iv[v0o]>=Xp then                            -> one death credit per evaluation
    :29318          set wp[v0o]=wp[v0o]-1
    :29319          if wp[v0o]<=0 then ... call Xlo(v0o)        -> defeat at zero
    :79521  set jH=function n0o
    :84039  call TriggerAddCondition(WQ,Condition(jH))         -> WQ runs n0o
    :58329  call TriggerEvaluate(WQ)                           -> end of EVERY l0o spawn tick (pre-50)
    :52306  call TriggerEvaluate(WQ)                           -> end of EVERY g0o spawn tick (post-50)
    :28079  call TimerStart(Kk,.5,true,SH)                     -> those ticks are 0.5s apart
    :16551  call TriggerAddAction(Rk,jH)                       -> a second 0.5s path
    :16553  call TriggerRegisterTimerEvent(Rk,.5,true)
    :69246  call EnableTrigger(Rk)                             -> re-armed by nQ -> s0o each round
    :14331  call TriggerEvaluate(bk)                           -> round start
    :84036  call TriggerAddCondition(bk,Condition(Fvt))         -> bk carries Fvt
    :29347  function U0o ... call n0o() / call DisableTrigger(Rk)  -> that round-start check

n0o has no per-round guard and no cooldown of its own: every evaluation while
`iv[v0o]>=Xp` spends a credit, so an over-cap line is charged once per 0.5s and 20 credits
are gone in 10 seconds. The simulator used to sample the condition once per round (and before
the wave had grown), which let a NORMAL round finish at 326-487 line units against a cap of
100. The first version of tests/test_cap_check_timing.py asserted that one-shot behaviour as
if it were the map rule; it is pinned here instead.
"""
from __future__ import annotations

import inspect
import unittest

from ordr.objects import UNPACK

CAP_CITATIONS = (
    ':29287', ':29300', ':29318', ':29319', ':79521', ':84039',
    ':58329', ':52306', ':28079', ':16551', ':16553', ':69246', ':14331', ':84036', ':29348',
)


def _script() -> str:
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')


def _line(script: str, number: int) -> str:
    return script.split('\n')[number - 1]


class TheMapEvaluatesTheCapEveryHalfSecond(unittest.TestCase):
    def test_cited_lines_say_what_the_test_claims(self):
        script = _script()
        self.assertEqual(_line(script, 29287), 'function n0o takes nothing returns nothing')
        self.assertEqual(_line(script, 29300), 'if iv[v0o]>=Xp then')
        self.assertEqual(_line(script, 29318), 'set wp[v0o]=wp[v0o]-1')
        self.assertEqual(_line(script, 79521), 'set jH=function n0o')
        self.assertEqual(_line(script, 84039), 'call TriggerAddCondition(WQ,Condition(jH))')
        self.assertEqual(_line(script, 58329), 'call TriggerEvaluate(WQ)')
        self.assertEqual(_line(script, 52306), 'call TriggerEvaluate(WQ)')
        self.assertEqual(_line(script, 28079), 'call TimerStart(Kk,.5,true,SH)')
        self.assertEqual(_line(script, 16551), 'call TriggerAddAction(Rk,jH)')
        self.assertEqual(_line(script, 16553), 'call TriggerRegisterTimerEvent(Rk,.5,true)')
        self.assertEqual(_line(script, 69246), 'call EnableTrigger(Rk)')
        self.assertEqual(_line(script, 14331), 'call TriggerEvaluate(bk)')
        self.assertEqual(_line(script, 84036), 'call TriggerAddCondition(bk,Condition(Fvt))')
        self.assertEqual(_line(script, 29348), 'call n0o()')

    def test_the_check_body_has_no_per_round_guard(self):
        # n0o loops over the four players and has no flag that would make it one-shot.
        body = _script().split('\n')[29286:29346]
        text = '\n'.join(body)
        self.assertIn('if CO[v0o] and(not Pp) then', text)
        self.assertNotIn('wp[v0o]>=0 then', text)

    def test_the_trigger_is_never_disabled_from_the_spawn_tick_path(self):
        script = _script()
        self.assertNotIn('DisableTrigger(WQ)', script)

    def test_every_citation_number_exists_in_the_file(self):
        lines = _script().split('\n')
        for cite in CAP_CITATIONS:
            self.assertLess(int(cite[1:]), len(lines) + 1, cite)


class TheSimulatorMatchesThatCadence(unittest.TestCase):
    def test_the_cap_is_evaluated_on_the_half_second_grid(self):
        import ordr.episode as ep
        source = inspect.getsource(ep.RoundCombat._tick)
        self.assertIn('if t + 1e-9 >= self.cap_t:', source)
        self.assertIn('self.cap_t += SPAWN_TICK', source)
        self.assertIn('self.cap_t = 0.0', inspect.getsource(ep.RoundCombat.__init__))

    def test_the_old_single_sample_per_round_path_is_gone(self):
        import ordr.episode as ep
        tick = inspect.getsource(ep.RoundCombat._tick)
        # the one-shot gate must not be where the credit is spent any more
        gate_start = tick.index('if not self.checked and t >= self.check_t:')
        spent = tick.index('self.deaths -= 1')
        self.assertGreater(spent, tick.index('if t + 1e-9 >= self.cap_t:'))
        self.assertLess(gate_start, spent)
        # the old one-shot form decremented inside the `checked` block; it must no longer
        self.assertNotIn('self.checked = True; self.max_count = max(self.max_count, len(line))\n            if len(line) >=', tick)

    def test_deaths_drain_once_per_half_second_while_over_the_cap(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty, unit_count_limit
        import ordr.episode as ep

        env = EpisodeEnv()
        env.reset(1000, Difficulty.NORMAL, config=FidelityConfig())
        cap = unit_count_limit(Difficulty.NORMAL, env.r)
        # The line already sits at the cap at round start and nothing in it can die.
        env.line.extend([[1e12, 0.0, 0.0, 0.0, None]] * cap)
        env.deaths = 20
        rc = ep.RoundCombat(env)
        times, prev, t = [], env.deaths, 0.0
        while not rc.loop_done and t < 12.0:
            t += 0.1
            rc.advance_to(t)
            if rc.deaths != prev:
                times.append(round(t, 6))
                prev = rc.deaths
        rc.finish()

        self.assertTrue(rc.lost)
        self.assertEqual(rc.deaths, 0)
        self.assertGreaterEqual(len(times), 19)  # 20 credits, one per 0.5s
        self.assertLessEqual(times[-1], 10.5)  # 20 x 0.5s from round start
        gaps = [b - a for a, b in zip(times, times[1:])]
        for gap in gaps:
            self.assertAlmostEqual(gap, 0.5, delta=0.15)

    def test_a_normal_episode_no_longer_wins_above_the_cap(self):
        from ordr.episode import run_easy_episode
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty, unit_count_limit
        result = run_easy_episode(1000, Difficulty.NORMAL, config=FidelityConfig())
        self.assertFalse(result.win)
        self.assertLess(result.rounds, 51)
        self.assertEqual(result.deaths_left, 0)
        # The losing evaluation fires while over the cap, so the last count is a little above it,
        # not the 326-487 the once-per-round sample allowed.
        self.assertLess(result.final_count, 200)


if __name__ == '__main__':
    unittest.main()
