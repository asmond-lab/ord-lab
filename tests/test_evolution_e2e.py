"""End-to-end open-evolution chain through the normal RoundCombat line-death path.

ddt :49370 is a Player(6) unit-death condition (:85458) and derives Vdt=A9A1 level-1 (:49372). Every line unit is
stamped with A9A1 lane+1 (:8592, :36720, :58298). The single-player env models lane 0, so tag level 1 counts and a
tag level 2 row must not. At 140 the 0.02 s timer starts (:49385-:49403) and :35827 creates the hQ body type after
100 ticks = 2.0 s.

The env/episode hooks this test exercises are staged in scratch/step43/E/patch.md (shared files owned by other lanes).
Until lane I applies them the test is skipped; once applied it runs for real.
"""
from __future__ import annotations

import unittest

from ordr import episode as ep
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty

_HOOKED = hasattr(EpisodeEnv, 'evolution_kill') and 'a9a1' in getattr(ep.LineRow, '__slots__', ())


@unittest.skipUnless(_HOOKED, 'open_evolution env/episode hooks are staged in scratch/step43/E/patch.md')
class KillChain(unittest.TestCase):
    def _env(self):
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'),
                  control_mode='policy', profile='autonomous', step_mode='event')
        env.step('open_evolution')
        return env

    def test_140_line_deaths_activate_and_grant_the_body_after_the_fade(self):
        env = self._env()
        body = env.evolution_body
        self.assertIsNotNone(body)
        self.assertTrue(env._evolution_opened)
        # 140 lane-0 rows + one row tagged lane 1: the latter must be ignored by the A9A1 gate.
        # Position 2176 is the nearest point of the lane loop to the station (pos_at(2176) ~ 0.2 away).
        env.line[:] = [ep.LineRow([1, 0, 0, 2176.0, None], 1, 1) for _ in range(140)]
        env.line.append(ep.LineRow([1, 0, 0, 2176.0, None], 1, 2))
        for _ in range(140):
            a = ep.make_attacker('h05C')   # a real map unit; used only as a damage carrier
            a.dmg = 10 ** 9
            a.cd = 0.001
            env.army.append(a)
        n0 = len(env.army)
        env.step('advance')                # event mode: kills the rows, then _combat_step advances 5 s
        self.assertEqual(env.evolution_exp, 140)
        self.assertTrue(env.evolution_active)
        self.assertEqual(len(env.army), n0 + 1)          # the hQ body unit
        self.assertTrue(any(a.raw == body for a in env.army))
        self.assertIsNone(env.evolution_body)
    def test_tagged_other_lane_does_not_pay(self):
        env = self._env()
        rc = ep.RoundCombat(env)
        rc.spawns = []  # one tick only: no wave rows can add their own deaths
        rc.line[:] = [ep.LineRow([1, 0, 0, 2176.0, None], 1, 1) for _ in range(10)]
        rc.line.append(ep.LineRow([1, 0, 0, 2176.0, None], 1, 2))  # lane 1 tag
        for _ in range(11):
            a = ep.make_attacker('h05C')
            a.dmg = 10 ** 9
            a.cd = 0.001
            env.army.append(a)
        rc.advance_to(0.1)   # tick 0 only: all 11 rows die in the normal death block
        self.assertEqual(env.evolution_exp, 10)   # the lane-1 row is gated out
        self.assertFalse(env.evolution_active)


if __name__ == '__main__':
    unittest.main()
