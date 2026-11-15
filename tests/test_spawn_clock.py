"""The cap check is evaluated on the map's 0.5s grid; `check_t` no longer exists as a cap gate.

The spawn clock is cited from war3map-recovered.j:
    :28071  call TimerStart(Kk,.5,true,SH)      -> one spawn every 0.5s
    :28078  set Tk=35                           -> Tk is the number of spawns left in the round
    :58279  if Tk==0 then
    :58280      call PauseTimer(Kk)
    :58281      set lk=lk-1
    :58282      call TriggerEvaluate(nQ)        -> nQ -> s0o re-arms the cap timer Rk

`SPAWN_TICK = 0.5` and `Tk`-shaped spawn counting match this exactly. `CHECK_DELAY = 0.5` does not: the
source ends spawning immediately, so it stays recorded as model slack for the measured combat window
(tests/test_damage_efficiency.py, tests/test_normal_late_wall.py) and no longer gates the cap check -
the cap now runs every 0.5s all round (tests/test_unit_cap_frequency_source.py).
"""
from __future__ import annotations

import unittest


def _script():
    from ordr.objects import UNPACK
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')


class SpawnClockIsCited(unittest.TestCase):
    def test_tick_matches_the_timer_start(self):
        from ordr.episode import SPAWN_TICK
        self.assertEqual(SPAWN_TICK, 0.5)
        self.assertIn('call TimerStart(Kk,.5,true,SH)', _script())

    def test_tk_is_the_spawn_budget(self):
        self.assertIn('set Tk=35', _script())

    def test_the_cap_check_runs_when_spawning_ends(self):
        text = _script()
        self.assertIn('if Tk==0 then', text)
        self.assertIn('call TriggerEvaluate(nQ)', text)

    def test_check_t_is_a_round_scoped_sample_time(self):
        """check_t still exists, but only to sample max_count - it no longer gates the cap check."""
        from ordr.episode import CHECK_DELAY, SPAWN_TICK
        self.assertEqual(CHECK_DELAY, 0.5)
        self.assertEqual(SPAWN_TICK * 3 + CHECK_DELAY, 2.0)
        import inspect

        from ordr import episode
        tick = inspect.getsource(episode.RoundCombat._tick)
        self.assertLess(tick.index('if not self.checked and t >= self.check_t:'),
                        tick.index('self.deaths -= 1'))
        self.assertIn('if t + 1e-9 >= self.cap_t:', tick)


class CheckDelayIsSlackNotSource(unittest.TestCase):
    def test_the_script_has_no_post_spawn_delay(self):
        text = _script()
        self.assertNotIn('set lk=lk-1\ncall TimerStart', text)

    def test_the_slack_is_documented_as_such(self):
        import inspect

        from ordr import episode
        source = inspect.getsource(episode)
        idx = source.find('CHECK_DELAY = ')
        window = source[idx:idx + 400]
        self.assertIn('model slack', window)


if __name__ == '__main__':
    unittest.main()
