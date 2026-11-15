"""The h05Y story placement, cited from war3map-recovered.j.

38330  call SetPlayerState(CoQ, PLAYER_STATE_RESOURCE_LUMBER, ...+5)
38331  call XEt(Player(voQ),1)
38332  set SoQ=Player(voQ)
38333  set poQ=GetStartLocationX(GetPlayerStartLocation(SoQ))
38335  call CreateUnit(CoQ,$68303559,poQ,GetStartLocationY(...),bj_UNIT_FACING)
38337  call SetPlayerTechResearched(Player(voQ),$52303150,1)     R01P story marker
38338  call IUt(voQ,1)

$68303559 is 'h05Y', named "고대의 배 - 희귀" in war3map.wts. It is created once per player at that
player's start location, inside the stage n00A reward block, so it is a one-unit placement rather
than a pool draw or a hand wisp.
"""
from __future__ import annotations

import unittest

CITED_RAW = 'h05Y'
CITED_CODE = 0x68303559


class H05yInSource(unittest.TestCase):
    def test_rawcode_matches_the_cited_hex(self):
        self.assertEqual(CITED_CODE.to_bytes(4, 'big').decode('latin1'), CITED_RAW)

    def test_unit_exists_in_the_unit_table(self):
        from ordr.objects import UNPACK, read_unit_fields
        self.assertIn(CITED_RAW, read_unit_fields((UNPACK / 'war3map.w3u').read_bytes()))

    def test_stage_n00A_declares_the_placement(self):
        from ordr.story_rewards import STAGES
        st = next(s for s in STAGES if s['raw'] == 'n00A')
        self.assertIn(CITED_RAW, st['all'])
        self.assertEqual(st['all'][CITED_RAW], 1)


class H05yPayout(unittest.TestCase):
    def test_placement_is_reported_as_a_unit_not_a_wisp(self):
        from ordr.story_rewards import payout_units
        self.assertEqual(payout_units('n00A'), [CITED_RAW])

    def test_stages_without_placements_report_none(self):
        from ordr.story_rewards import payout_units
        self.assertEqual(payout_units('n000'), [])


if __name__ == '__main__':
    unittest.main()
