"""AUDIT (evidence unresolved, not a bug verdict): story units also listed as hidden targets.

n002 (recovered.j 4167, A1F) and n00C (31796, W4F) are story-chain spawns at Oc. HIDDEN_TARGETS
also lists them with extra rewards (alabasta: +1 select wisp, dressrosa: +2 wood) that have NO
reward citation yet. Their damage handlers (C1F / n4F) and timers (a7F / V8F) were traced; the
kill/reward/deadline callchain was not located. Whether the map pays a separate timed bonus is
unverified. This test only pins the overlap so any change is noticed; it asserts no verdict.
With the default hidden_track='off' these extra rewards are unreachable.
"""
import unittest
from ordr import episode as ep
from ordr.env import EpisodeEnv


class HiddenStoryOverlapAudit(unittest.TestCase):
    def test_overlap_is_pinned(self):
        story_raws = {row[0] for row in ep.STORY}
        overlap = sorted(spec[0] for spec in ep.HIDDEN_TARGETS.values() if spec[0] in story_raws)
        self.assertEqual(overlap, ['n002', 'n00C'])

    def test_overlap_rewards_unreachable_by_default(self):
        env = EpisodeEnv(); env.reset(1000)
        m = env.mask()
        self.assertEqual(m['hidden:alabasta'], 'unavailable')
        self.assertEqual(m['hidden:dressrosa'], 'unavailable')


if __name__ == "__main__":
    unittest.main()
