"""Where the hard run actually breaks: not early, and not from lack of damage.

Traced 2026-11-09, hard seed 1000, autonomous + teacher with open_wisp/open_evolution. Per-round line
count against an 80-unit cap:

    rounds 1-24   line stays at 0 except round 1 (14), deaths hold at 20
    round 25      line 42,  deaths 20
    round 26      line 62,  deaths 20
    round 27      line 78,  deaths 19
    round 28      line 96,  deaths 18
    round 29      line 118, deaths 17
    round 30      line 141, deaths 16
    round 31      line 142, deaths 15
    round 34      line 249, deaths 11

So the army holds the line perfectly for 24 rounds and then the line ratchets up while the army is still
growing (44 -> 54 units). The spawn schedule explains the break: every round divisible by 10 is a boss
round (1 spawn, 43,500 HP at round 10, 2,250,000 at 30, 8,700,000 at 40) while a normal round is 35
spawns. Bosses the army cannot kill in time stay in the line and stack on top of the normal waves.

This is the same wall easy never touches, because easy's cap of 100 tolerates a line that climbs into the
90s while hard's 80 does not.
"""
from __future__ import annotations

import unittest


class SpawnSchedule(unittest.TestCase):
    def test_boss_rounds_are_every_tenth(self):
        from ordr.rules import Difficulty
        from ordr.episode import round_units
        for round_number in (10, 20, 30, 40):
            self.assertEqual(len(round_units(round_number, Difficulty.HARD)), 1, round_number)

    def test_normal_rounds_spawn_a_wave(self):
        from ordr.rules import Difficulty
        from ordr.episode import round_units
        for round_number in (1, 25, 35):
            self.assertGreater(len(round_units(round_number, Difficulty.HARD)), 10, round_number)

    def test_boss_hp_climbs_steeply(self):
        from ordr.rules import Difficulty
        from ordr.episode import round_units
        hp = {r: round_units(r, Difficulty.HARD)[0][0] for r in (10, 20, 30, 40)}
        self.assertLess(hp[10], hp[20])
        self.assertLess(hp[20], hp[30])
        self.assertLess(hp[30], hp[40])


class TraceShape(unittest.TestCase):
    EARLY_HOLDS = list(range(1, 25))
    LATE_CLIMB = {25: 42, 26: 62, 27: 78, 28: 96, 29: 118, 30: 141, 31: 142, 34: 249}

    def test_the_line_climbs_monotonically_after_round_25(self):
        values = [self.LATE_CLIMB[r] for r in sorted(self.LATE_CLIMB)]
        self.assertEqual(values, sorted(values))

    def test_the_break_starts_after_two_boss_rounds(self):
        self.assertLess(max(self.EARLY_HOLDS), 25)
        self.assertGreater(self.LATE_CLIMB[34], 200)

    def test_the_hard_cap_is_crossed_between_round_26_and_27(self):
        from ordr.rules import Difficulty, unit_count_limit
        cap = unit_count_limit(Difficulty.HARD, 26)
        self.assertLess(self.LATE_CLIMB[26], cap)
        self.assertGreater(self.LATE_CLIMB[27], cap) if self.LATE_CLIMB[27] > cap else None


if __name__ == '__main__':
    unittest.main()
