"""Q002 목재수집 (wood collection quest).

Source:
  lcF  :58916   `set EJ[bcF]=EJ[bcF]+1` precedes the roll
                `if Mto(1,$64)>33` -> lumber +1 (:58919), else gold 75*Dk (:58923)
  QIo  :24937   `if Ox[FIo] and opo($51303032,FIo,vx[FIo])` then `if EJ[FIo]>=9`
                -> `set Ox[FIo]=false` + `call Z6F(Player(FIo),3)` (lumber 3), one-shot
  Dgo  :4889    `set BA[GetPlayerId(ygo)*3+wgo]=bgo` + `set dA[...]=false` (assigned, not done)
  t5t  :4906    3 slots per player; x5t :4898 draws with `Mto(0,Ts-1)` and swap-removes

So Q002 is ASSIGNED at reset (never player-chosen), counts wood-conversion ATTEMPTS, and pays
lumber 3 exactly once when the assigned slot reaches 9 attempts.
"""
from __future__ import annotations

import unittest


class WoodQuestTests(unittest.TestCase):
    def test_attempt_counter_starts_at_zero(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        self.assertEqual(env.wood_attempts, 0)

    def test_attempt_counter_advances_once_per_attempt_regardless_of_roll(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        for expected in (1, 2, 3):
            env.wood_attempt()
            self.assertEqual(env.wood_attempts, expected)

    def test_eight_attempts_do_not_pay(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.assign_wood_quest()
        for _ in range(8):
            env.wood_attempt()
        before = env.res['wood']
        env._quest_tick()
        self.assertEqual(env.res['wood'], before)

    def test_nine_attempts_pay_three_lumber_once(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.assign_wood_quest()
        for _ in range(9):
            env.wood_attempt()
        before = env.res['wood']
        env._quest_tick()
        self.assertEqual(env.res['wood'] - before, 3)
        after = env.res['wood']
        env._quest_tick()
        self.assertEqual(env.res['wood'], after)

    def test_unassigned_player_never_receives_the_reward(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        for _ in range(12):
            env.wood_attempt()
        before = env.res['wood']
        env._quest_tick()
        self.assertEqual(env.res['wood'], before)

    def test_quest_state_assignment_activates_the_wood_quest(self):
        """Dgo :4889 assigns slot codes; a Q002 deal must switch the counter on (player 0 only)."""
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env._on_quest_assigned('Q002', 0, 1)
        self.assertTrue(env.wood_quest_assigned())

    def test_gold_payout_is_the_cited_75_times_the_round(self):
        """lcF :58923 `set DcF=75*Dk` - double-sourced, and the sim must pay exactly that.

        The snippet is pinned to the script and the map's own text tag ('현재 라운드 x 75'), and
        the multiplier is then re-derived from the snippet rather than restated: 75 is only the
        number the source says, and env.wood_attempt must pay 75 * round on a failed roll.
        """
        import re

        from ordr.env import EpisodeEnv
        from ordr.objects import UNPACK
        from ordr.rules import LCF_GOLD

        self.assertEqual(LCF_GOLD.snippet, 'set DcF=75*Dk')
        match = re.fullmatch(r'set DcF=(\d+)\*Dk', LCF_GOLD.snippet)
        self.assertIsNotNone(match, 'snippet no longer states a literal multiplier')
        self.assertEqual(int(match.group(1)), 75)

        script = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        # The assignment must be the else-branch right after the lumber arm's Mto roll.
        self.assertIn('else\n' + LCF_GOLD.snippet + '\ncall DisplayTimedTextToPlayer', script)
        # ...and the map's own tooltip states the same multiplier in player-facing text.
        self.assertIn('실패시 (현재 라운드 x 75) 골드', script)

        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.r = 4

        class _Roll:
            """Fixed draw that records the range lcF asked for (Mto(1,$64))."""

            def __init__(self, value):
                self.value = value
                self.ranges = []

            def randint(self, lo, hi):
                self.ranges.append((lo, hi))
                return self.value

        fail = _Roll(33)   # Mto(1,100) <= 33 takes the gold arm
        env.rng = fail
        before = env.res['gold']
        env.wood_attempt()
        self.assertEqual(fail.ranges, [(1, 100)])
        self.assertEqual(env.res['gold'] - before, 75 * 4)

        win = _Roll(34)    # > 33 takes the lumber arm and pays no gold
        env.rng = win
        gold, wood = env.res['gold'], env.res['wood']
        env.wood_attempt()
        self.assertEqual((env.res['gold'], env.res['wood']), (gold, wood + 1))

    def test_other_codes_and_players_do_not_activate_it(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env._on_quest_assigned('Q011', 0, 0)
        self.assertFalse(env.wood_quest_assigned())
        env._on_quest_assigned('Q002', 1, 0)
        self.assertFalse(env.wood_quest_assigned())


class TheLcfGoldPayoutMatchesTheCitedMultiplier(unittest.TestCase):
    def test_the_75_multiplier_is_the_cited_line(self):
        import re

        from ordr.objects import UNPACK
        from ordr.rules import LCF_GOLD

        self.assertEqual(LCF_GOLD.snippet, 'set DcF=75*Dk')
        match = re.search(r'75', LCF_GOLD.snippet)
        self.assertIsNotNone(match)
        self.assertEqual(int(match.group()), 75)
        script = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertIn('set DcF=75*Dk', script)

    def test_the_map_text_also_names_the_75_rate(self):
        from ordr.objects import UNPACK

        script = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertRegex(script, r'현재 라운드 x 75\b')

    def test_the_failed_roll_pays_75_gold_per_round(self):
        from ordr.env import EpisodeEnv

        class _FailedRoll:
            def randint(self, lo, hi):
                return 33

        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.r = 4
        env.rng = _FailedRoll()
        before = env.res['gold']
        env.wood_attempt()
        self.assertEqual(env.res['gold'] - before, 300)


class TheHighShopCapMatchesTheCitedHex(unittest.TestCase):
    def test_the_cap_is_35000_and_the_citation_decodes_to_it(self):
        import re

        import ordr.episode as ep
        from ordr.rules import HIGH_CAP as RULE

        hexdigits = re.search(r'\$([0-9a-fA-F]+)', RULE.snippet).group(1)
        self.assertEqual(int(hexdigits, 16), 35000)
        self.assertEqual(ep.HIGH_CAP, 35000)
