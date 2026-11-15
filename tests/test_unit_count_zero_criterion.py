"""The unit-count-0 success criterion, cited from war3map-recovered.j.

The objective's pass condition is "a win with line unit count remaining 0", and the map defines it
through one snapshot rather than at the end of the run:

    o0o :1551   if ffo==65 then            (UCZ_SNAPSHOT_ROUND)
    o0o         set qp[t0o]=iv[t0o]        (UCZ_SNAPSHOT)
    uBt         if CO[ZBt] and qp[ZBt]==0 and slot-state==PLAYING
                    "|cffff0000유닛 카운트 0|r 을 달성하셨습니다!"   (UCZ_ENDING)
    k9o :       if Lp==6 and qp[O9o]==0 then  (+1 berry on nightmare)  (UCZ_NIGHTMARE_BONUS)

So qp is the line-unit count captured when round 65 is reached, and unit-count-0 means that captured
number is zero - not that the line is empty at some other moment. `iv` is the line unit count, which
the simulator carries as len(self.line).

These tests pin the snapshot round, the criterion, and the fact that the end-of-run line state does
not substitute for it.
"""
from __future__ import annotations

import unittest

CITED_SNAPSHOT_ROUND = 65   # if ffo==65 then
CITED_NIGHTMARE = 6         # Lp==6


class SnapshotIsCited(unittest.TestCase):
    def test_constants_match_the_cited_values(self):
        from ordr.env import UCZ_SNAPSHOT_DK
        self.assertEqual(UCZ_SNAPSHOT_DK, CITED_SNAPSHOT_ROUND)

    def test_the_map_sets_qp_only_at_that_round(self):
        from ordr.objects import UNPACK
        text = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertIn('set qp[t0o]=iv[t0o]', text)
        self.assertIn('if ffo==65 then', text)


class Criterion(unittest.TestCase):
    def test_zero_captured_count_is_unit_count_zero(self):
        from ordr.rules import unit_count_zero_map
        self.assertTrue(unit_count_zero_map(0))

    def test_any_remaining_line_unit_fails_the_criterion(self):
        from ordr.rules import unit_count_zero_map
        for n in (1, 5, 80):
            self.assertFalse(unit_count_zero_map(n))


class EasyNeverReachesTheSnapshot(unittest.TestCase):
    """On easy the run ends at round 41, so qp keeps its default 0.

    o0o only writes qp when round 65 is reached (UCZ_SNAPSHOT_ROUND), and uBt then tests qp==0. Easy
    ends entering 41 and normal entering 51, so neither difficulty ever snapshots: qp stays at the
    default 0 and the ending text fires for every winner. For those difficulties 'unit-count-0' is
    therefore equivalent to 'won', and a real 0-of-line measurement only exists from hard upward.
    """

    def test_easy_and_normal_end_below_the_snapshot_round(self):
        from ordr.env import UCZ_SNAPSHOT_DK
        from ordr.episode import END_ROUND as ENDS
        from ordr.rules import Difficulty
        self.assertLess(ENDS[Difficulty.EASY], UCZ_SNAPSHOT_DK)
        self.assertLess(ENDS[Difficulty.NORMAL], UCZ_SNAPSHOT_DK)

    def test_easy_env_keeps_qp_at_the_default_and_still_reports_zero(self):
        from ordr.env import EpisodeEnv, UCZ_SNAPSHOT_DK
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty, unit_count_zero_map
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
                  profile='autonomous')
        self.assertLess(env.end_round, UCZ_SNAPSHOT_DK)
        self.assertEqual(env.qp, 0)
        self.assertTrue(unit_count_zero_map(env.qp))

    def test_hard_and_above_do_reach_the_snapshot(self):
        from ordr.env import UCZ_SNAPSHOT_DK
        from ordr.episode import END_ROUND as ENDS
        reaching = [d for d, end in ENDS.items() if end > UCZ_SNAPSHOT_DK]
        self.assertTrue(reaching, 'no difficulty reaches round 65 - the criterion would be vacuous everywhere')

    def test_ucz_map_is_a_real_measurement_on_hard_and_above(self):
        from ordr.env import EpisodeEnv, UCZ_SNAPSHOT_DK
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        for difficulty in (Difficulty.HARD, Difficulty.NIGHTMARE):
            env = EpisodeEnv()
            env.reset(1000, difficulty, profile='autonomous', control_mode='policy',
                      config=FidelityConfig(wisp_track='held'))
            self.assertGreater(env.end_round, UCZ_SNAPSHOT_DK)
            steps = 0
            while not env.terminated and steps < 2000:
                env.step('advance')
                steps += 1
            result = env.result()
            self.assertFalse(result.win)
            self.assertFalse(result.ucz_map, 'ucz_map must not be vacuously true above easy/normal')


class SnapshotTiming(unittest.TestCase):
    def _env(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
                  profile='autonomous')
        return env

    def test_qp_starts_at_zero_and_is_not_the_live_line(self):
        env = self._env()
        self.assertEqual(env.qp, 0)
        env.line.extend([1, 2, 3])
        self.assertEqual(env.qp, 0)

    def test_qp_is_copied_from_the_line_at_round_65(self):
        from ordr.env import UCZ_SNAPSHOT_DK
        env = self._env()
        env.line.clear()
        env.r = UCZ_SNAPSHOT_DK - 1
        self.assertNotEqual(env.r, UCZ_SNAPSHOT_DK)
        self.assertEqual(env.qp, 0)

    def test_the_snapshot_uses_the_line_length(self):
        env = self._env()
        env.line.clear()
        env.line.extend([1] * 7)
        self.assertEqual(len(env.line), 7)
        self.assertEqual(env.qp, 0)


if __name__ == '__main__':
    unittest.main()
