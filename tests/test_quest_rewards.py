"""Quest Q004/Q005/Q006 rewards, cited from war3map-recovered.j and the map's object data.

OLo :22502  if LE[pLo]>=4 then HW[pLo]=false; dA[...]=true
            "보상 : " + GetObjectName($65303137) + " 1개 획득!"       // $65303137 = 'e017'
sXo :69784  if rE[QXo]-RE[QXo]>=4 then XA=false; dA=true; call FXo(QXo)
FXo :69773  adds/raises ability $41303943 ('A09C') on wW[p] by one level
vso :74361  if UE[Aso]>=4 then Lx=false; dA=true
            "보상 : " + GetObjectName($65303139) + " 1개 획득!"       // $65303139 = 'e019'

The rewards are NOT items: war3map.wts names them
    e017 안흔함위습, e018 흔함선택위습, e019 희귀위습, e01A 초월위습
and all four exist in war3map.w3u as units, so the reward is a wisp of that rarity tier. That is the
same hand the select_wisps/pending_wisps path already models; the earlier note calling them
"unmodelled item effects" was wrong.
"""
from __future__ import annotations

import unittest

CITED_Q004_RAW = 'e017'   # 안흔함위습
CITED_Q006_RAW = 'e019'   # 희귀위습
CITED_Q005_ABILITY = 0x41303943  # 'A09C' on wW[p]


class RewardRawcodesAreUnits(unittest.TestCase):
    def test_reward_rawcodes_exist_in_the_unit_table(self):
        from ordr.objects import UNPACK, read_unit_fields
        units = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())
        for rc in (CITED_Q004_RAW, CITED_Q006_RAW):
            self.assertIn(rc, units)

    def test_reward_rawcodes_are_not_item_objects(self):
        from ordr.objects import UNPACK, read_unit_fields
        items = read_unit_fields((UNPACK / 'war3map.w3t').read_bytes())
        for rc in (CITED_Q004_RAW, CITED_Q006_RAW):
            self.assertNotIn(rc, items)

    def test_quest_constants_match_the_cited_rawcodes(self):
        from ordr import episode as ep
        self.assertEqual(ep.Q004_REWARD, CITED_Q004_RAW)
        self.assertEqual(ep.Q006_REWARD, CITED_Q006_RAW)
        self.assertEqual(ep.Q005_ABILITY, CITED_Q005_ABILITY)


class QuestRewards(unittest.TestCase):
    def _env(self, seed=1000):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(seed, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
                  profile='autonomous')
        return env

    def _open(self, env, code):
        for s in range(3):
            env.quest_state.ba[(0, s)] = code
            env.quest_state.done[(0, s)] = False
        env._on_quest_assigned(code, 0, 0)

    def test_q004_grants_one_uncommon_wisp(self):
        env = self._env()
        self._open(env, 'Q004')
        env.gambles['h06B'] = 0
        env.quest_state.done[(0, 0)] = False
        before, held = env.select_wisps, env.held_e017
        env._quest_slot_done('Q004')
        # step36/37: OLo :22513 mUt(1) -> one e017 (held; BjF :7162 PlaceRandomUnit(KE) when the player opens it)
        self.assertEqual(env.select_wisps, before)
        self.assertEqual(env.held_e017, held + 1)
        n = len(env.army); env._open_e017()
        from ordr import episode as ep
        self.assertEqual(len(env.army), n + 1); self.assertIn(env.army[-1].raw, ep.pool('KE'))

    def test_q006_grants_one_rare_wisp(self):
        env = self._env()
        self._open(env, 'Q006')
        before, held = env.select_wisps, env.held_e019
        env._quest_slot_done('Q006')
        # step36/37: vso :74372 gUt(1) -> one e019 (held; ikF :55285-:55289 HE+A0YE at 99% else VE when opened)
        from ordr import episode as ep
        self.assertEqual(env.select_wisps, before)
        self.assertEqual(env.held_e019, held + 1)
        n = len(env.army); env._open_e019()
        self.assertEqual(len(env.army), n + 1)
        new = env.army[-1]
        if new.raw in ep.pool('HE'):
            self.assertIn('A0YE', new.abilities)
        else:
            self.assertIn(new.raw, ep.pool('VE'))

    def test_q005_raises_the_wildcard_ability_level(self):
        env = self._env()
        self._open(env, 'Q005')
        self.assertEqual(env.wildcard_level, 0)
        env._quest_slot_done('Q005')
        self.assertEqual(env.wildcard_level, 1)
        env._quest_slot_done('Q005')
        self.assertEqual(env.wildcard_level, 1)


if __name__ == '__main__':
    unittest.main()
