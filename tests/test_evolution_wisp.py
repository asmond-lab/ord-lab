"""Evolution wisp (e0HP), cited from war3map-recovered.j.

b9o :36427  DUt(Player(r9o), $65304850, 1, Kc center, facing)   -> one e0HP at reset

Rqt :22059 handles the open:
    if GetUnitTypeId(GetTriggerUnit())!=$65304850 then ... return    // only e0HP opens
    call KillUnit(Qqt)
    call CreateUnit(Player(qdt), tO[Mto(0,12)], rect center, facing) // :22067 one of 13 тО units
    set JQ[qdt]=0
    set EQ[qdt]=CreateTextTag()  ... "0 / 140"                       // :22074 experience counter
    DisplayTimedTextToPlayer(... "[진화체] ... 획득했습니다.")
    DisplayTimedTextToPlayer(... "라인몹을 처치하고 경험치를 획득하면 유닛이 활성화됩니다!")

tO[0..12] = $6830304d 41 4f 43 44 49 4e 45 47 4a 4b 4c 46 -> h00M..h00F.
So the evolution wisp is a single unit from a 13-entry table, drawn with Mto(0,12) on the shared OI,
and it starts inactive until 140 experience is collected.
"""
from __future__ import annotations

import unittest

CITED_EVOLUTION_RAW = 'e0HP'
CITED_TABLE_COMMENT = 'h00M h00A h00O h00C h00D h00I h00N h00E h00G h00J h00K h00L h00F'.split()
CITED_EXP_TARGET = 140


class EvolutionWispTable(unittest.TestCase):
    def test_table_has_thirteen_entries_matching_the_cited_rawcodes(self):
        from ordr import episode as ep
        self.assertEqual(len(ep.EVOLUTION_TABLE), 13)
        self.assertEqual(ep.EVOLUTION_TABLE, CITED_TABLE_COMMENT)

    def test_table_head_and_tail_match_their_cited_indices(self):
        from ordr import episode as ep
        self.assertEqual(ep.EVOLUTION_TABLE[0], 'h00M')   # tO[0]=$6830304d
        self.assertEqual(ep.EVOLUTION_TABLE[12], 'h00F')  # tO[12]=$68303046


class EvolutionWispDraw(unittest.TestCase):
    def _roll(self, oi):
        return type('O', (), {'seed': oi, 'step': lambda self: oi})()

    def test_draw_uses_mto_on_the_shared_oi(self):
        from ordr import episode as ep
        from ordr.combat import ROLL_MODULUS
        low = ep.evolution_pick_mto(self._roll(0))
        high = ep.evolution_pick_mto(self._roll(ROLL_MODULUS - 1))
        self.assertEqual((low, high), ('h00M', 'h00F'))

    def test_every_draw_lands_inside_the_table(self):
        from ordr import episode as ep
        from ordr.combat import ROLL_MODULUS
        for oi in range(0, ROLL_MODULUS, ROLL_MODULUS // 37):
            self.assertIn(ep.evolution_pick_mto(self._roll(oi)), ep.EVOLUTION_TABLE)


class EvolutionWispEnv(unittest.TestCase):
    def _held(self, seed=1000):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(seed, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
                  profile='autonomous')
        return env

    def test_reset_grants_exactly_one_evolution_wisp(self):
        env = self._held()
        self.assertEqual(env.evolution_wisps, 1)

    def test_opening_it_adds_a_table_unit_with_a_zero_of_140_counter(self):
        env = self._held()
        n = len(env.army)
        self.assertEqual(env.mask()['open_evolution'], 'allowed')
        self.assertTrue(env.step('open_evolution')[3]['accepted'])
        self.assertEqual(env.evolution_wisps, 0)
        self.assertEqual(len(env.army), n + 1)
        self.assertIn(env.army[-1].raw, __import__('ordr.episode', fromlist=['x']).EVOLUTION_TABLE)
        self.assertEqual((env.evolution_exp, CITED_EXP_TARGET), (0, 140))

    def test_second_open_is_unavailable(self):
        env = self._held()
        env.step('open_evolution')
        self.assertEqual(env.mask()['open_evolution'], 'unavailable')

    def test_opening_advances_the_shared_oi(self):
        env = self._held()
        env.evolution_wisps = 1
        oi = env.yto_state.seed
        env.step('open_evolution')
        self.assertNotEqual(env.yto_state.seed, oi)

    def test_default_profile_has_no_evolution_wisp(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        self.assertEqual(env.evolution_wisps, 0)
        self.assertEqual(env.mask().get('open_evolution'), 'unavailable')


if __name__ == '__main__':
    unittest.main()
