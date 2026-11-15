"""The autonomous path needs the policy to open held wisps; nothing else does it for it.

`profile='autonomous'` refuses any config other than `wisp_track='held'`:

    ValueError: profile='autonomous' requires FidelityConfig(wisp_track='held') (no env wisp opening)

That is deliberate - the source lets the player choose when to open a wisp, so the env must not open
them - but it means an agent that never issues `open_wisp` accumulates held wisps and fields almost no
army. Measured 2026-11-08, seed 1000, easy:

    teacher actions only, held track      lost round 27, final_count 563, army 8,  held_wisps 54
    same teacher + open_wisp first        round 34,        final_count 421, army 29
    seeds 1000-1001 with open_wisp        one loss (r34), one win (r41, ucz_strict False)
    seeds 1000-1019 with open_wisp        wins 4/20 (20%), ucz_strict 0/20, mean rounds 36.15
                                           (rounds 34-41; the four wins all end at 41)
    + open_evolution in the teacher     wins 8/20 (40%), ucz_strict 0/20, mean rounds 37.80

Per-action probe (seeds 1000-1005, open_wisp baseline 2/6 wins, mean 36.3): open_evolution 3/6 and
mean 38.3; quest, recycle, dig and buy_h0az unchanged; search and buy_h0ax one win worse. So only
open_evolution is adopted, and the remaining actions are measured as not helping rather than assumed.

So the gap this exposes is a policy gap, not a rules gap: the rules already cap held wisps correctly,
and the teacher simply has no open_wisp rule. These tests pin both halves - the config guard, and the
fact that opening wisps moves the army size - so a future policy that ignores open_wisp fails loudly.
"""
from __future__ import annotations

import unittest


class AutonomousForbidsEnvWispOpening(unittest.TestCase):
    def test_auto_open_config_is_refused(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        with self.assertRaises(ValueError):
            env.reset(1000, Difficulty.EASY, profile='autonomous', control_mode='policy',
                      config=FidelityConfig(wisp_track='auto-open'))

    def test_held_config_is_accepted(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        self.assertEqual(env.held_wisps, 0)
        self.assertEqual(env.evolution_wisps, 1)


class HeldWispsNeedAnOpenAction(unittest.TestCase):
    def _env(self, seed=1000):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(seed, Difficulty.EASY, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        return env

    def test_held_wisps_accumulate_without_opening(self):
        env = self._env()
        for _ in range(4):
            env.step('advance')
        self.assertGreater(env.held_wisps, 0)
        army_before = len(env.army)
        for _ in range(3):
            env.step('advance')
        self.assertGreater(env.held_wisps, 0)
        self.assertEqual(len(env.army), army_before)

    def test_opening_converts_a_held_wisp_into_army(self):
        # RE-BASELINED for the 0.5s unit-count cap (:28078 `set Tk=35`, :58329 `call TriggerEvaluate(WQ)`;
        # n0o :29300/:29318). Four advances used to be a safe preamble; now the round-4 wave takes the line
        # past easy's cap of 100, the 20 credits drain in ~10s and the episode is lost - open_wisp is then
        # masked, so the step is rejected. Two advances reach the same 'held wisps exist' precondition with
        # the death budget provably intact, and the conversion itself is unchanged (1 wisp -> 1 army unit).
        env = self._env()
        for _ in range(2):
            env.step('advance')
        self.assertEqual((env.r, env.deaths, env.lost), (3, 20, False))
        self.assertGreater(env.held_wisps, 0)
        held = env.held_wisps
        army = len(env.army)
        self.assertTrue(env.step('open_wisp')[3]['accepted'])
        self.assertEqual(env.held_wisps, held - 1)
        self.assertEqual(len(env.army), army + 1)

    def test_the_advance_only_line_is_what_crosses_the_cap(self):
        """Why the preamble had to shrink: same driver, four advances, and the cap ends the run.

        Nothing opens a wisp, so the army never grows and rounds 1-3's spawned line is never cleared.
        Round 4's wave puts the line over easy's cap of 100 and the map charges a credit every 0.5s
        (:29318), so the episode is lost inside round 4 with the budget at zero.
        """
        from ordr.rules import BASE_LIMIT, Difficulty, unit_count_limit
        env = self._env()
        for _ in range(4):
            env.step('advance')
        self.assertTrue(env.terminated)
        self.assertTrue(env.lost)
        self.assertEqual(env.deaths, 0)
        self.assertEqual(env.r, 4)
        self.assertEqual(unit_count_limit(Difficulty.EASY, env.r), BASE_LIMIT[Difficulty.EASY])
        self.assertGreaterEqual(len(env.line), BASE_LIMIT[Difficulty.EASY])

    def test_the_teacher_grows_army_once_opening_is_included(self):
        from ordr.heuristic_teacher import choose_teacher_action
        env = self._env()
        steps = 0
        while not env.terminated and steps < 1500:
            steps += 1
            if env.mask().get('open_wisp') == 'allowed':
                env.step('open_wisp')
                continue
            action, _meta = choose_teacher_action(env)
            env.step(action)
        self.assertGreater(len(env.army), 10, 'opening held wisps should field a real army')


if __name__ == '__main__':
    unittest.main()
