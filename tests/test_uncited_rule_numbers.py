"""Rule numbers that ship without an inline citation, and what the map says about each.

The reverse of `test_all_citations_resolve`: not "does every CitedRule exist" but "which rule numbers
exist without a CitedRule". Most module constants are learning hyperparameters (episodes, learning
rate, seeds) or reward shaping, which the map cannot cite. The ones below are game-rule numbers, so
each is either tied to a line here or recorded as not coming from the map.

Findings:
  SPAWN_TICK 0.5          call TimerStart(Kk,.5,true,SH)                    source
  STARTING_A11S_LEVEL 21  set lp[Aoo]=21                                    source
  UCZ_SNAPSHOT_DK 65      if ffo==65 then                                   source
  FAST_UNIQUE_DEADLINE 8  Dk<8 branch in the Cqt handler                     source
  STARTING_DEATHS 20      no line initialises a death counter; the script's own loss state
                          is `lk` (integer lk=0, `if lk>0`), which counts pending spawn ticks,
                          not deaths. `deaths` is never decremented in the env either, so it is a
                          reported snapshot and does not decide the run - `result()` computes
                          `win = (not lost) and r >= end_round`.

Easy's own text confirms there is no boss-loss defeat on that difficulty:
  "보스를 죽이지 못해도 패배하지 않으며 스토리의 체력이 20% 감소 합니다."  (:5004)
"""
from __future__ import annotations

import unittest

from ordr.objects import UNPACK


def _script():
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')


class SourceBackedNumbers(unittest.TestCase):
    def test_spawn_tick_is_cited(self):
        from ordr.episode import SPAWN_TICK
        self.assertEqual(SPAWN_TICK, 0.5)
        self.assertIn('call TimerStart(Kk,.5,true,SH)', _script())

    def test_starting_damage_level_is_cited(self):
        from ordr.combat import STARTING_A11S_LEVEL
        self.assertEqual(STARTING_A11S_LEVEL, 21)
        self.assertIn('set lp[Aoo]=21', _script())

    def test_snapshot_round_is_cited(self):
        from ordr.env import UCZ_SNAPSHOT_DK
        self.assertEqual(UCZ_SNAPSHOT_DK, 65)
        self.assertIn('if ffo==65 then', _script())

    def test_fast_unique_deadline_is_cited(self):
        from ordr.episode import FAST_UNIQUE_DEADLINE
        self.assertEqual(FAST_UNIQUE_DEADLINE, 8)
        self.assertIn('Dk<8', _script().replace(' ', ''))


class StartingDeathsIsAMapRule(unittest.TestCase):
    """Corrected 2026-11-09: an earlier revision of this module claimed STARTING_DEATHS was not a map
    rule because the script's `lk` looked like the loss state. `lk` is a spawn-tick counter; the death
    budget is `wp`, initialised to 20 at :57267 and decremented at :29318. See
    test_death_budget_rule.py for the full citation chain.
    """

    def test_the_death_budget_is_initialised_in_the_script(self):
        self.assertIn('set wp[Aoo]=20', _script())

    def test_the_loss_rule_decrements_it(self):
        self.assertIn('set wp[v0o]=wp[v0o]-1', _script())

    def test_lk_is_still_a_spawn_tick_counter(self):
        text = _script()
        self.assertIn('integer lk=0', text)
        self.assertIn('if lk>0 then', text)

    def test_the_env_never_decrements_deaths(self):
        import inspect

        from ordr import env as env_module
        source = inspect.getsource(env_module)
        self.assertNotIn('self.deaths -=', source)
        self.assertNotIn('self.deaths =', source.replace('self.deaths = STARTING_DEATHS', ''))

    def test_the_run_result_does_not_depend_on_deaths(self):
        import inspect

        from ordr.env import EpisodeEnv
        body = inspect.getsource(EpisodeEnv.result)
        self.assertIn('win = (not self.lost) and self.r >= self.end_round', body)
        self.assertNotIn('deaths', body.split('EpisodeResult')[0])


class EasyHasNoBossLossDefeat(unittest.TestCase):
    def test_the_easy_text_says_a_missed_boss_does_not_defeat(self):
        self.assertIn('보스를 죽이지 못해도 패배하지 않으며', _script())


if __name__ == '__main__':
    unittest.main()
