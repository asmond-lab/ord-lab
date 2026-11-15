"""The post-50 round-start wisp grant (`L0o`), which the income model used to omit.

The map hands out the round-start 2 e0IX wisps from TWO different trigger conditions on the same
round-start trigger `bk` (`:84044` `set Avt=function L0o`, `:84046` `set vvt=function T0o`):

    T0o :28052-28081   `if Dk<=0 or Dk>50 then return`  -> `if Dk>1 then ... yEt(Player(e0o),2)`
    L0o :18879-18901   `if Dk<=50 then return`          -> `if Dk>1 then ... yEt(Player(P0o),2)`  (grant at :18889)

Both return for the other's range, so exactly one pays per round and rounds 2..66 are covered. Only
HARD and above reach round 51+ (END_ROUND is easy 41, normal 51, hard/hell/god/nightmare 66), and the
env pays the NEXT round's income when a round ends, so the last paying round is end_round-1:
easy 40, normal 50, hard/hell/god/nightmare 65.

The bug this file pins: `_apply_income` implemented only `1 < r <= 50` with a comment claiming L0o was
handled. The catch was that a single widened branch double-counts at the boundary (it paid 4 wisps
when round 50 ended), because the map's two functions are disjoint rather than nested.
"""
from __future__ import annotations

import unittest

from ordr.objects import UNPACK

SCRIPT = UNPACK / 'war3map-recovered.j'
GRANT_LINE = 18889  # 1-based line of `call yEt(Player(P0o),2)` inside L0o


def _script_text() -> str:
    return SCRIPT.read_bytes().decode('utf-8', 'replace')


class TheMapHasTwoDisjointWispGrants(unittest.TestCase):
    def test_l0o_body_and_grant_line(self):
        lines = _script_text().splitlines()
        self.assertEqual(lines[GRANT_LINE - 1].strip(), 'call yEt(Player(P0o),2)')
        self.assertEqual(lines[18878].strip(), 'function L0o takes nothing returns nothing')  # :18879
        self.assertIn('if Dk<=50 then', '\n'.join(lines[18878:18884]))
        self.assertIn('return', '\n'.join(lines[18878:18884]))

    def test_t0o_stops_where_l0o_starts(self):
        text = _script_text()
        self.assertIn('if Dk<=0 or Dk>50 then', text)   # T0o :28054
        self.assertIn('if Dk<=50 then', text)           # L0o :18881
        self.assertIn('set Avt=function L0o', text)     # :80840 / condition :84044
        self.assertIn('set vvt=function T0o', text)     # :80842 / condition :84046

    def test_the_simulator_cites_both_rules(self):
        from ordr.rules import ROUND_WISPS, ROUND_WISPS_POST_50
        text = _script_text()
        self.assertIn(ROUND_WISPS.snippet, text)
        self.assertIn(ROUND_WISPS_POST_50.snippet, text)
        self.assertIn('call yEt(Player(P0o),2)', ROUND_WISPS_POST_50.snippet)


class PostFiftyRoundsEachAddTwoWisps(unittest.TestCase):
    """Rounds 51..65 are the ones a HARD run actually plays after the boundary."""

    def _env(self, difficulty, wisp_track='auto-open'):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        env = EpisodeEnv()
        env.reset(1, difficulty, config=FidelityConfig(wisp_track=wisp_track))
        env.army.clear()
        env.line.clear()
        env.held_wisps = 0
        env.pending_wisps = 0
        return env

    def test_every_round_51_to_65_pays_two(self):
        from ordr.rules import Difficulty
        for r in range(51, 66):
            env = self._env(Difficulty.HARD)
            env.r = r
            before = len(env.army)
            env._apply_income()
            self.assertEqual(len(env.army) - before, 2, f'round {r}')

    def test_held_track_keeps_the_post_fifty_wisps_in_hand(self):
        from ordr.rules import Difficulty
        for r in range(51, 66):
            env = self._env(Difficulty.HARD, wisp_track='held')
            env.r = r
            env._apply_income()
            self.assertEqual(env.held_wisps, 2, f'round {r}')
            self.assertEqual(env.pending_wisps, 0, f'round {r}')

    def test_round_66_is_past_hard_and_pays_nothing(self):
        """Hard ends on entering 66, so no income is ever applied at 66; the map's L0o has no upper bound
        of its own, but nothing downstream calls _apply_income there (env._advance_end: r < end_round)."""
        from ordr.env import EpisodeEnv
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1, Difficulty.HARD)
        self.assertEqual(env.end_round, 66)
        env.r = 65
        env.army.clear()
        env.line.clear()
        env.lost = False
        env._advance_end()
        self.assertEqual(env.r, 66)
        self.assertEqual(len(env.army), 0, 'round 66 must not receive income')


class TheRoundFiftyBoundaryDoesNotDoubleCount(unittest.TestCase):
    def test_round_50_pays_two_not_four(self):
        from ordr.env import EpisodeEnv
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1, Difficulty.HARD)
        env.r = 50
        env.army.clear()
        env.pending_wisps = 0
        env._apply_income()
        self.assertEqual(len(env.army), 2)

    def test_round_50_advance_total_is_legendary_plus_one_round_payment(self):
        """M0o's 2 legendary wisps at round 50 plus L0o's 2 for round 51 - never two round payments."""
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1, Difficulty.HARD)
        env.r = 50
        env.army.clear()
        env.line.clear()
        env.step('advance')
        legend = set(ep.legend_pool())
        self.assertEqual(len([a for a in env.army if a.raw in legend]), ep.WISP_GRANT[Difficulty.HARD])
        self.assertEqual(len(env.army), ep.WISP_GRANT[Difficulty.HARD] + ep.ROUND_WISPS)


class EasyAndNormalAreUnaffected(unittest.TestCase):
    """Income is paid for the NEXT round when one ends, so easy's last payment is r=40 and normal's r=50."""

    def test_easy_and_normal_never_reach_the_post_fifty_branch(self):
        from ordr.env import EpisodeEnv
        from ordr.rules import Difficulty
        for difficulty, last_paid in ((Difficulty.EASY, 40), (Difficulty.NORMAL, 50)):
            env = EpisodeEnv()
            env.reset(1, difficulty)
            self.assertEqual(env.end_round - 1, last_paid, difficulty)
            env.r = env.end_round - 1
            env.army.clear()
            env._apply_income()
            self.assertEqual(len(env.army), 2, difficulty)
            env.r = 51
            env.army.clear()
            env._apply_income()  # unreachable through _advance_end on these difficulties; branch is still correct
            self.assertEqual(len(env.army), 2, difficulty)

    def test_a_real_normal_run_never_pays_past_round_50(self):
        from ordr.env import EpisodeEnv
        from ordr.legacy_drivers import play_current_heuristic
        from ordr.rules import Difficulty
        paid = []

        class Spy(EpisodeEnv):
            def _apply_income(self):
                paid.append(self.r)
                return super()._apply_income()

        env = Spy()
        env.reset(1000, Difficulty.NORMAL)
        play_current_heuristic(env)
        self.assertLessEqual(max(paid), 50, paid)
        self.assertNotIn(51, paid)


if __name__ == '__main__':
    unittest.main()
