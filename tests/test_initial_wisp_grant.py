"""Initial wisp grant, cited from war3map-recovered.j.

b9o :36405  SetPlayerState(g9o, GOLD, +50)                       -> gold 50
b9o :36426  DUt(Player(r9o), $65304958, 5, Kc centre, facing)    -> e0IX 랜덤위습 x5
b9o :36427  DUt(Player(r9o), $65304850, 1, Kc centre, facing)    -> e0HP 진화체위습 x1

The map creates six wisp units and the opening roll happens when a wisp is used from the
Zyt region, so the held-wisp profile must defer that roll instead of rolling at reset.
"""
from __future__ import annotations

import unittest


class InitialWispGrantTests(unittest.TestCase):
    def test_gold_matches_the_cited_50_plus_solo_10(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        self.assertEqual(env.res['gold'], 60)

    def test_default_profile_opens_five_units_and_holds_none(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        self.assertEqual(len(env.army), 5)
        self.assertEqual(env.held_wisps, 0)
