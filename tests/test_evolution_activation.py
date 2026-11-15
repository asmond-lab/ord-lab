"""Evolution wisp activation, cited from war3map-recovered.j.

ddt :49372  local integer Vdt=GetUnitAbilityLevel(GetTriggerUnit(),$41393031)
            if Vdt==0 then return endif            // only tagged units gain exp
            set Vdt=Vdt-1
            if UQ[Vdt]==null or CQ[Vdt] then return endif
49384       set JQ[Vdt]=JQ[Vdt]+1
49385       if JQ[Vdt]==$8c then                    // $8c = 140
                set CQ[Vdt]=true                    // activated
                ... TimerStart(Jg[Bdt], .02, true, Mb)
            else SetTextTagText(EQ[Vdt], JQ+" / 140")

adt :35816  the timer body runs ig from 0 to $64 (=100) recolouring the unit, then at 100
            CreateUnit(Player(wdt), GetUnitTypeId(UQ[wdt]), ...) and prints
            "진화체 경험치 획득 완료! 유닛이 활성화됩니다."

So activation is not cosmetic: the pale/inactive unit already exists and counts in the army, and at
140 experience it is replaced by a real unit of the same type. The experience source is a line-mob
kill while holding the A9A1 tag.
"""
from __future__ import annotations

import unittest

CITED_EXP_TARGET = 140      # $8c
CITED_FADE_STEPS = 100      # $64
CITED_TAG_ABILITY = 0x41393031  # 'A9A1'


class EvolutionActivation(unittest.TestCase):
    def _env(self, seed=1000):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(seed, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
                  profile='autonomous')
        env.step('open_evolution')
        return env

    def test_targets_match_the_cited_constants(self):
        from ordr import episode as ep
        self.assertEqual(ep.EVOLUTION_EXP_TARGET, CITED_EXP_TARGET)
        self.assertEqual(ep.EVOLUTION_TAG_ABILITY, CITED_TAG_ABILITY)

    def test_opened_evolution_unit_starts_inactive(self):
        env = self._env()
        self.assertEqual(env.evolution_exp, 0)
        self.assertFalse(env.evolution_active)

    def test_experience_below_the_target_does_not_activate(self):
        env = self._env()
        for _ in range(CITED_EXP_TARGET - 1):
            env.gain_evolution_exp()
        self.assertEqual(env.evolution_exp, CITED_EXP_TARGET - 1)
        self.assertFalse(env.evolution_active)

    def test_reaching_the_target_activates_once(self):
        env = self._env()
        for _ in range(CITED_EXP_TARGET):
            env.gain_evolution_exp()
        self.assertTrue(env.evolution_active)
        self.assertEqual(env.evolution_exp, CITED_EXP_TARGET)

    def test_activation_is_idempotent_and_capped(self):
        env = self._env()
        for _ in range(CITED_EXP_TARGET + 30):
            env.gain_evolution_exp()
        self.assertTrue(env.evolution_active)
        self.assertEqual(env.evolution_exp, CITED_EXP_TARGET)

    def test_no_experience_without_an_open_evolution_wisp(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
                  profile='autonomous')
        for _ in range(CITED_EXP_TARGET):
            env.gain_evolution_exp()
        self.assertEqual(env.evolution_exp, 0)
        self.assertFalse(env.evolution_active)

    def test_activation_adds_the_body_unit_after_two_seconds(self):
        env = self._env()
        n = len(env.army)
        for _ in range(CITED_EXP_TARGET):
            env.gain_evolution_exp()
        self.assertEqual(len(env.army), n)
        env.evolution_activate_at = env.game_now()
        env._evolution_tick()
        self.assertEqual(len(env.army), n + 1)

    def test_default_profile_reports_no_evolution_counter(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        self.assertEqual((env.evolution_exp, env.evolution_active), (0, False))


if __name__ == '__main__':
    unittest.main()
