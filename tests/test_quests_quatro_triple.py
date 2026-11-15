"""Quests Q014 콰트로 and Q015 트리플, cited from war3map-recovered.j.

Both read the same counter Ev, which dco :49310-:49320 increments once per counted fusion
(the tracer's `top_tier`):

    dco :49314  if hero-or-tagged(Bco) and GetUnitTypeId(Bco)!=$4830424b and ...!=$68303537:
    dco :49320      set Ev[Hco]=Ev[Hco]+1

    IVo :16045  Q014 콰트로:  if Ev[FVo]>=4 then ... "보상 : [로얄로더] 2개 획득!"; call oVo(FVo)
    oVo :16038      mkF(wW[p],$41305830,true); SetUnitAbilityLevel(wW[p],$41305830,2)
    UjF :30403  Q015 트리플:  if Ev[SjF]>=3 then ... "보상 : 특성포인트 1개 획득!"; call CjF(SjF)

So 콰트로 pays two 로얄로더 plus ability A0C0 at level 2 once Ev reaches 4, and 트리플 pays one
trait point once Ev reaches 3. They are one-shot like the other quests (the gate flag is cleared).
"""
from __future__ import annotations

import unittest

CITED_Q014_TIER = 4
CITED_Q015_TIER = 3
CITED_Q014_ROYAL_LOADERS = 2
CITED_Q014_ABILITY = 0x41305830  # 'A0C0' !0422_해적선_모비딕호 (배라지)
CITED_Q014_ABILITY_LEVEL = 2
CITED_Q015_TRAITS = 1


class QuestsAreModelled(unittest.TestCase):
    def test_both_are_marked_modelled(self):
        from ordr import quest_source as QS
        for code in ('Q014', 'Q015'):
            self.assertEqual(QS.SOURCE_QUESTS[code][2], 'modelled', code)

    def test_constants_match_the_cited_numbers(self):
        from ordr import episode as ep
        self.assertEqual(ep.Q014_TIER, CITED_Q014_TIER)
        self.assertEqual(ep.Q015_TIER, CITED_Q015_TIER)
        self.assertEqual(ep.Q014_ROYAL_LOADERS, CITED_Q014_ROYAL_LOADERS)
        self.assertEqual(ep.Q014_ABILITY, CITED_Q014_ABILITY)
        self.assertEqual(ep.Q014_ABILITY_LEVEL, CITED_Q014_ABILITY_LEVEL)
        self.assertEqual(ep.Q015_TRAITS, CITED_Q015_TRAITS)


class QuestPayouts(unittest.TestCase):
    def _env(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
                  profile='autonomous')
        return env

    def _open(self, env, code):
        for s in range(3):
            env.quest_state.ba[(0, s)] = code
            env.quest_state.done[(0, s)] = False
        env._on_quest_assigned(code, 0, 0)

    def test_quatro_needs_four_fusions(self):
        env = self._env()
        self._open(env, 'Q014')
        env.top_tier = 3
        self.assertFalse(env._quest_tick() or 'Q014' in env.quest_log)

    def test_quatro_pays_two_royal_loaders_at_four(self):
        env = self._env()
        self._open(env, 'Q014')
        env.top_tier = 4
        before = env.select_wisps
        env._quest_tick()
        self.assertIn('Q014', env.quest_log)
        self.assertEqual(env.select_wisps, before + CITED_Q014_ROYAL_LOADERS)
        self.assertEqual(env.top_tier_ability_level, CITED_Q014_ABILITY_LEVEL)

    def test_triple_needs_three_fusions(self):
        env = self._env()
        self._open(env, 'Q015')
        env.top_tier = 2
        env._quest_tick()
        self.assertNotIn('Q015', env.quest_log)

    def test_triple_pays_one_trait_point_at_three(self):
        env = self._env()
        self._open(env, 'Q015')
        env.top_tier = 3
        before = env.traits
        env._quest_tick()
        self.assertIn('Q015', env.quest_log)
        self.assertEqual(env.traits, before + CITED_Q015_TRAITS)

    def test_quests_are_one_shot(self):
        env = self._env()
        self._open(env, 'Q015')
        env.top_tier = 5
        env._quest_tick()
        n = env.traits
        env._quest_tick()
        self.assertEqual(env.traits, n)

    def test_mvp_needs_four_story_clears(self):
        env = self._env()
        self._open(env, 'Q007')
        env.story_done = [(0, 1, 0.0)] * 3
        env._quest_tick()
        self.assertNotIn('Q007', env.quest_log)

    def test_mvp_pays_one_common_wisp_at_four(self):
        env = self._env()
        self._open(env, 'Q007')
        env.story_done = [(0, 1, 0.0)] * 4
        before = env.select_wisps
        env._quest_tick()
        self.assertIn('Q007', env.quest_log)
        self.assertEqual(env.select_wisps, before + 1)


if __name__ == '__main__':
    unittest.main()
