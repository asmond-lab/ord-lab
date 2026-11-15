"""Story rewards that were recorded as unmodelled, now pinned to their cited lines.

story_rewards.py listed these three as unmodelled with exact lines; the map confirms all three are
DUt/CreateUnit grants of existing war3map.w3u units:

:23817  call DUt(stQ,$65303139,2,...)          -> e019 희귀위습 x2   (stage n007)
:71499  call DUt(Player(h8F),$65303141,1,...)  -> e01A 초월위습 x1   (stage n001)
:38336  call CreateUnit(CoQ,$68303559,...)     -> h05Y x1 at the start location (stage n00A)

All three rawcodes exist in war3map.w3u. e019/e01A are the same wisp tiers as the quest rewards
(e017 안흔함 / e018 흔함선택 / e019 희귀 / e01A 초월), so their payout belongs on the same hand that
already carries select_wisps/pending_wisps; h05Y is an ordinary unit placed on the ground.
"""
from __future__ import annotations

import unittest

CITED_RAWCODES = {'e019': 2, 'e01A': 1, 'h05Y': 1}


class CitedRawcodesAreUnits(unittest.TestCase):
    def test_all_three_exist_in_the_unit_table(self):
        from ordr.objects import UNPACK, read_unit_fields
        units = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())
        for rc in CITED_RAWCODES:
            self.assertIn(rc, units)


class StoryUnmodelledListIsAccurate(unittest.TestCase):
    def _stage(self, raw):
        from ordr.story_rewards import STAGES
        return next(s for s in STAGES if s['raw'] == raw)

    def test_n007_pays_the_e019_pair(self):
        self.assertEqual(self._stage('n007')['all']['e019'], 2)

    def test_n001_pays_the_e01A_single(self):
        self.assertEqual(self._stage('n001')['all']['e01A'], 1)

    def test_n00A_now_pays_the_h05Y_placement(self):
        self.assertEqual(self._stage('n00A')['all'].get('h05Y'), 1)
        self.assertNotIn('h05Y at start loc :38336', self._stage('n00A')['unmodelled'])


class RewardPayout(unittest.TestCase):
    def test_e019_pair_raises_the_rare_wisp_hand(self):
        from ordr.story_rewards import payout_wisps
        self.assertEqual(payout_wisps('e019', 2), {'select_wisps': 2})

    def test_e01A_single_raises_the_transcend_hand(self):
        from ordr.story_rewards import payout_wisps
        self.assertEqual(payout_wisps('e01A', 1), {'select_wisps': 1})

    def test_h05Y_is_not_a_wisp(self):
        from ordr.story_rewards import payout_wisps
        self.assertIsNone(payout_wisps('h05Y', 1))

    def test_unknown_rawcode_is_not_silently_paid(self):
        from ordr.story_rewards import payout_wisps
        self.assertIsNone(payout_wisps('zzzz', 1))


if __name__ == '__main__':
    unittest.main()
