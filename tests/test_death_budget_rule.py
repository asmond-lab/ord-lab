"""The death-budget loss rule, cited from war3map-recovered.j.

x0o :29300  if iv[v0o]>=Xp then            // line count reached the cap
   :29318      set wp[v0o]=wp[v0o]-1        // spend one death credit
   :29319      if wp[v0o]<=0 then           // out of credits
   :29321          "[패배] 자신의 라인 유닛이 ..."
   :29322          call Xlo(v0o)

Initialisers (game start block at :57263):
   :57267  set wp[Aoo]=20                   // 20 death credits
   :57268  set Iv[Aoo]=26
   :57269  set lp[Aoo]=21                   // A11S damage level (cited by combat.A11S_INIT)

Caps (set Xp): $64=100 for easy/normal, 80 hard, 70 hell/god/nightmare, and LATE_LIMIT lowers them
from round 41.

An earlier note in this repository claimed STARTING_DEATHS was not a map rule because the script's
`lk` counter looked like the loss state. That was wrong: `lk` counts pending spawn ticks
(`integer lk=0`, `if lk>0`), while `wp` is the death budget and is initialised to 20 verbatim. The
simulator's value was already correct; only the provenance note was missing.
"""
from __future__ import annotations

import unittest

CITED_DEATHS = 20
CITED_CAPS = {'easy': 100, 'normal': 100, 'hard': 80, 'hell': 70, 'god': 70, 'nightmare': 70}


class DeathBudgetIsCited(unittest.TestCase):
    def test_the_initialiser_exists_verbatim(self):
        from ordr.objects import UNPACK
        text = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertIn('set wp[Aoo]=20', text)

    def test_the_constant_matches_the_cited_value(self):
        from ordr.rules import STARTING_DEATHS
        self.assertEqual(STARTING_DEATHS, CITED_DEATHS)

    def test_the_rule_is_a_cited_rule(self):
        from ordr.rules import STARTING_DEATHS_RULE
        self.assertEqual(STARTING_DEATHS_RULE.snippet, 'set wp[Aoo]=20')


class CapsAreCited(unittest.TestCase):
    def test_base_limits_match_the_set_xp_values(self):
        from ordr.rules import BASE_LIMIT, Difficulty
        actual = {
            'easy': BASE_LIMIT[Difficulty.EASY],
            'normal': BASE_LIMIT[Difficulty.NORMAL],
            'hard': BASE_LIMIT[Difficulty.HARD],
            'hell': BASE_LIMIT[Difficulty.HELL],
            'god': BASE_LIMIT[Difficulty.GOD],
            'nightmare': BASE_LIMIT[Difficulty.NIGHTMARE],
        }
        self.assertEqual(actual, CITED_CAPS)

    def test_the_cap_values_exist_in_the_script(self):
        from ordr.objects import UNPACK
        text = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        for token in ('set Xp=$64', 'set Xp=80', 'set Xp=70'):
            self.assertIn(token, text)

    def test_the_loss_check_exists_verbatim(self):
        from ordr.objects import UNPACK
        text = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertIn('if iv[v0o]>=Xp then', text)
        self.assertIn('set wp[v0o]=wp[v0o]-1', text)


class LkIsNotTheDeathCounter(unittest.TestCase):
    def test_lk_counts_spawn_ticks_not_deaths(self):
        from ordr.objects import UNPACK
        text = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertIn('integer lk=0', text)
        self.assertIn('if lk>0 then', text)
        self.assertNotIn('set lk=lk-1\nset wp', text)


if __name__ == '__main__':
    unittest.main()
