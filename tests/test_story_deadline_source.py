"""Round-35 story deadline: map source, threshold table, and the story-off guard.

The deadline is real in the map (o0o `elseif ffo==35 then`, :62253) but it is a STORY-progress gate. A run
with the story system switched off never advances story_k, so enforcing it there would lose every hard+
episode at round 35 regardless of play. The behavioural tests below build one RoundCombat at r=35 in both
configurations; with the guard removed the story-off case sets ctx.lost=True, so neither test can pass
vacuously.
"""
from __future__ import annotations

import unittest

from ordr.objects import UNPACK


def _script() -> str:
    """The unpacked map script, decoded with 'replace' the way the rest of the package reads it."""
    return (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")


class Thresholds(unittest.TestCase):
    def test_table_is_exactly_the_four_upper_difficulties(self):
        from ordr.episode import STORY_DEADLINE
        from ordr.rules import Difficulty
        self.assertEqual(STORY_DEADLINE, {Difficulty.HARD: 9, Difficulty.HELL: 11,
                                          Difficulty.GOD: 12, Difficulty.NIGHTMARE: 13})
        self.assertNotIn(Difficulty.EASY, STORY_DEADLINE)
        self.assertNotIn(Difficulty.NORMAL, STORY_DEADLINE)


class MapSource(unittest.TestCase):
    def test_ffo_35_branch_carries_the_four_thresholds_and_defeat_texts(self):
        window = _script()[_script().index("elseif ffo==35 then"):][:3000]
        for difficulty, threshold in ((3, 9), (4, 11), (5, 12), (6, 13)):
            self.assertIn(f"if Lp=={difficulty} then", window)
            self.assertIn(f"if rv<={threshold} then", window)
        self.assertIn("35라운드", window)
        for island in ("어인섬", "드레스로자", "홀케이크섬", "와노쿠니"):
            self.assertIn(island, window)
        self.assertEqual(window.count("[패배]"), 4)

    def test_thresholds_are_ordered_by_difficulty(self):
        from ordr.episode import STORY_DEADLINE
        from ordr.rules import Difficulty
        values = [STORY_DEADLINE[d] for d in (Difficulty.HARD, Difficulty.HELL,
                                             Difficulty.GOD, Difficulty.NIGHTMARE)]
        self.assertEqual(values, sorted(values))


class StoryOffDoesNotEnforceTheDeadline(unittest.TestCase):
    def setUp(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        self.env = EpisodeEnv()
        # story_track defaults to 'off': the story is not simulated at all, so story_k can never move.
        self.env.reset(1000, Difficulty.HARD, config=FidelityConfig(wisp_track='held'), control_mode='policy')
        self.FidelityConfig = FidelityConfig
        self.Difficulty = Difficulty

    def test_story_off_means_no_deadline_loss(self):
        import ordr.episode as ep
        self.assertFalse(self.env.story_enabled)
        self.assertEqual(self.env.story_k, 0)
        self.env.r = 35
        rc = ep.RoundCombat(self.env)
        self.assertFalse(self.env.lost)
        self.assertFalse(rc.loop_done)
        self.assertFalse(rc.aborted)

    def test_story_on_still_loses_at_round_35_with_no_clears(self):
        import ordr.episode as ep
        self.env.reset(1000, self.Difficulty.HARD,
                       config=self.FidelityConfig(story_track='cited-route', wisp_track='held'),
                       control_mode='policy')
        self.assertTrue(self.env.story_enabled)
        self.env.r = 35
        self.env.story_k = 0
        rc = ep.RoundCombat(self.env)
        rc.advance_to(float('inf'))
        rc.finish()
        self.assertTrue(self.env.lost)
        self.assertTrue(rc.loop_done)
        self.assertTrue(rc.aborted)

    def test_story_on_survives_the_deadline_with_enough_clears(self):
        import ordr.episode as ep
        self.env.reset(1000, self.Difficulty.HARD,
                       config=self.FidelityConfig(story_track='cited-route', wisp_track='held'),
                       control_mode='policy')
        self.env.r = 35
        self.env.story_k = ep.STORY_DEADLINE[self.Difficulty.HARD]
        rc = ep.RoundCombat(self.env)
        self.assertFalse(self.env.lost)
        self.assertFalse(rc.loop_done)


if __name__ == '__main__':
    unittest.main()
