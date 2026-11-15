"""Q003 도박중독 (gambling addiction): cited behaviour from war3map-recovered.j.

pro :64960  if (not nA[p]) or (not opo($51303033, p, slot)): return
            if PE[p] >= 4 and rE[p] >= 4 and EE[p] >= 4:
                nA[p] = false                 (:64966 one-shot)
                dA[p*3+slot] = true           (:64967 done)
                XEt(Player(p), 2)             (:64972) -> e018 x2

The three counters are TRAIN-attempt counts, incremented before each roll:
  PE :49516  dnF  하급유닛 도박  (gamble_h06B)
  rE :15612  ICF  중급유닛 도박  (gamble_h06C)
  EE :33798  GnF  고급유닛 도박  (gamble_h06D)
so the quest needs 4 attempts at EACH tier, not 4 failures and not 12 of any one.
"""
from __future__ import annotations

import unittest


class GamblingAddictionQuestTests(unittest.TestCase):
    def test_requires_all_three_tiers(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.assign_gambling_quest()
        env.gambles['h06B'] = 4
        env.gambles['h06C'] = 4
        before = env.pending_wisps
        env._quest_tick()
        self.assertEqual(env.pending_wisps, before)
        self.assertTrue(env.gambling_assigned())

    def test_four_of_each_tier_pays_two_e018_once(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.assign_gambling_quest()
        env.gambles['h06B'] = 4
        env.gambles['h06C'] = 4
        env.gambles['h06D'] = 4
        before = env.pending_wisps
        env._quest_tick()
        self.assertEqual(env.pending_wisps, before + 2)
        self.assertFalse(env.gambling_assigned())
        after = env.pending_wisps
        env._quest_tick()
        self.assertEqual(env.pending_wisps, after)

    def test_failures_alone_do_not_complete_it(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.assign_gambling_quest()
        env.high_gamble_fails = 9
        env.mid_gamble_fails = 9
        before = env.pending_wisps
        env._quest_tick()
        self.assertEqual(env.pending_wisps, before)
        self.assertTrue(env.gambling_assigned())

    def test_unassigned_player_never_completes(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.gambles['h06B'] = 9
        env.gambles['h06C'] = 9
        env.gambles['h06D'] = 9
        before = env.pending_wisps
        env._quest_tick()
        self.assertEqual(env.pending_wisps, before)
