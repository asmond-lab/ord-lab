"""The high-gamble payout ranges, cited from war3map-recovered.j.

Loo / H0AZ pays from two Mto ranges:
    HIGH_WIN   if Mto(1,$64)>30 then
                   set Joo=Mto($1f4,$1194)      -> 500..4500   ($1f4=500, $1194=4500)
    HIGH_FAIL  set Joo=Mto($12c,$190)           -> 300..400    ($12c=300, $190=400)

The hex is the map's own notation; these tests pin the decimal equivalents so a wrong decode shows up
as a range assertion rather than as a plausible-looking number in a docstring.
"""
from __future__ import annotations

import unittest

CITED_WIN_LO, CITED_WIN_HI = 0x1F4, 0x1194   # 500, 4500
CITED_FAIL_LO, CITED_FAIL_HI = 0x12C, 0x190  # 300, 400
CITED_SUCCESS_ROLL = 30                      # Mto(1,100)>30


class RangesDecodeFromTheHex(unittest.TestCase):
    def test_win_range_matches_the_cited_hex(self):
        from ordr.rules import HIGH_WIN
        self.assertIn('Mto($1f4,$1194)', HIGH_WIN.snippet)
        self.assertEqual((CITED_WIN_LO, CITED_WIN_HI), (500, 4500))

    def test_fail_range_matches_the_cited_hex(self):
        from ordr.rules import HIGH_FAIL
        self.assertIn('Mto($12c,$190)', HIGH_FAIL.snippet)
        self.assertEqual((CITED_FAIL_LO, CITED_FAIL_HI), (300, 400))

    def test_success_threshold_is_thirty(self):
        from ordr.rules import HIGH_WIN
        self.assertIn('Mto(1,$64)>30', HIGH_WIN.snippet)
        self.assertEqual(CITED_SUCCESS_ROLL, 30)


class TheFunctionStaysInsideTheRanges(unittest.TestCase):
    def test_every_payout_falls_in_one_of_the_two_ranges(self):
        import random

        from ordr import episode as ep
        rng = random.Random(1234)
        wins = fails = 0
        for _ in range(4000):
            v = ep.high_gamble(rng)
            if CITED_WIN_LO <= v <= CITED_WIN_HI:
                wins += 1
            elif CITED_FAIL_LO <= v <= CITED_FAIL_HI:
                fails += 1
            else:
                self.fail(f'payout {v} outside both cited ranges')
        self.assertGreater(wins, 0)
        self.assertGreater(fails, 0)

    def test_the_ranges_do_not_overlap(self):
        self.assertLess(CITED_FAIL_HI, CITED_WIN_LO)


if __name__ == '__main__':
    unittest.main()
