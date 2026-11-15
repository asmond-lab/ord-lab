"""Q000 고고학자 (archaeologist): cited behaviour from war3map-recovered.j.

pkF :64631  if (not aE[p]) or (not opo($51303030, p, slot)): return
            if hv[p] >= 2:
                aE[p] = false                 (:64638 one-shot)
                dA[p*3+slot] = true           (:64639 done)
                NkF(p)                        (:64644)
NkF :64627  XEt(Player,2)  -> e018 x2
            yEt(Player,1)  -> e015 wisp x1

hv is the per-player UNIQUE-item acquisition count, incremented at
  :15254  A0BV dig   - Vvo pool swap-remove succeeded
  :23239  꾸러미상자 :: 아이템 used
  :30921  unique item granted
  :56185  발굴 (dig) success path
so the quest needs two unique items, not two attempts.
"""
from __future__ import annotations

import unittest


class ArchaeologistQuestTests(unittest.TestCase):
    def test_unique_counter_starts_at_zero(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        self.assertEqual(env.unique_items, 0)

    def test_one_unique_does_not_complete(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.assign_archaeologist_quest()
        env.grant_unique_for_test()
        wisps = env.select_wisps
        env._quest_tick()
        self.assertEqual(env.select_wisps, wisps)
        self.assertTrue(env.archaeologist_assigned())

    def test_two_uniques_pay_e018_and_one_wisp_once(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.assign_archaeologist_quest()
        env.grant_unique_for_test()
        env.grant_unique_for_test()
        wisps = env.select_wisps
        env._quest_tick()
        self.assertEqual(env.select_wisps, wisps + 1)
        self.assertFalse(env.archaeologist_assigned())
        after = env.select_wisps
        env._quest_tick()
        self.assertEqual(env.select_wisps, after)

    def test_unassigned_player_never_completes(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        for _ in range(3):
            env.grant_unique_for_test()
        wisps = env.select_wisps
        env._quest_tick()
        self.assertEqual(env.select_wisps, wisps)
