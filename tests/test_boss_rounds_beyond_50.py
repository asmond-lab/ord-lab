"""Post-50 boss rounds spawn like the map, and pre-50 rounds are untouched.

`round_units` had two independent defects that together made round 60 the weakest round in a
nightmare run instead of one of the strongest:

  A. `if r % 10 == 0: raws = [boss]` replaced the whole wave with one boss, so any multiple of ten
     spawned a single unit. The map does not replace: `g0o` creates the boss from `hp[Dk]`
     (:52238) and the normal wave from `mv[Dk]` (:52265 / :52277) as separate creations, so a boss
     round is ~35 normal units PLUS the boss.
  B. `boss_raw` was only set for `r <= 50 and r % 10 == 0`, so rounds 55/60/65 - which `:18896`
     marks as boss rounds (`if ModuloInteger(Dk,5)==0 and Dk>50 then set Zk=1`) - carried no boss
     at all and `_combat_ct` could never count one.

Measured before the fix, NIGHTMARE: round 59 = 35 units / 4,048,387,000 HP, round 60 = 2 units /
242,250,000 HP, round 61 = 35 units / 4,744,232,770 HP. After: round 60 = 36 units / 4,469,910,000,
which sits between its neighbours where a boss round belongs.

Rounds at or below 50 must stay exactly as they were: the map's pre-50 boss rounds (`uk=35` at
:18899) are the pre-50 spawner's business and are not modelled as wave-plus-boss here, so changing
them would be a different fidelity decision.
"""
from __future__ import annotations

import unittest

from ordr.objects import UNPACK


class Round60IsNoLongerTheWeakestRound(unittest.TestCase):
    def test_round_60_matches_its_neighbours_in_unit_count(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty

        counts = {r: len(round_units(r, Difficulty.NIGHTMARE)) for r in (59, 60, 61)}
        self.assertGreaterEqual(counts[60], counts[59] - 1, counts)
        self.assertLessEqual(counts[60], counts[61] + 1, counts)

    def test_round_60_hp_is_within_its_neighbours_range(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty

        hp = {r: sum(u[0] for u in round_units(r, Difficulty.NIGHTMARE)) for r in (59, 60, 61)}
        low, high = min(hp[59], hp[61]), max(hp[59], hp[61])
        self.assertGreater(hp[60], low * 0.7, hp)
        self.assertLess(hp[60], high * 1.3, hp)


class EveryBossRoundCarriesItsBoss(unittest.TestCase):
    def test_post_50_boss_rounds_have_one_extra_unit(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty

        for boss_round in (55, 60, 65):
            self.assertEqual(len(round_units(boss_round, Difficulty.NIGHTMARE)), 36, boss_round)
            self.assertEqual(len(round_units(boss_round - 1, Difficulty.NIGHTMARE)), 35, boss_round - 1)

    def test_boss_raw_is_set_above_round_50(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        import ordr.episode as ep

        env = EpisodeEnv()
        env.reset(1000, Difficulty.NIGHTMARE, config=FidelityConfig(wisp_track='held'), control_mode='policy')
        for boss_round in (55, 60, 65):
            env.r = boss_round
            self.assertIsNotNone(ep.RoundCombat(env).boss_raw, boss_round)


class PreFiftyBossRoundsAreUnchanged(unittest.TestCase):
    def test_multiples_of_ten_below_fifty_still_spawn_one_boss(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty

        for r in (10, 20, 30, 40, 50):
            self.assertEqual(len(round_units(r, Difficulty.NIGHTMARE)), 1, r)

    def test_non_boss_rounds_below_fifty_still_spawn_the_wave(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty

        for r in (46, 47, 48, 49):
            self.assertEqual(len(round_units(r, Difficulty.NIGHTMARE)), 35, r)


class TheMapSaysSoToo(unittest.TestCase):
    def test_the_boss_round_rule_and_both_spawn_paths_exist(self):
        script = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertIn('if ModuloInteger(Dk,5)==0 and Dk>50 then', script)
        self.assertIn('CreateUnitAtLoc(Player(6),hp[Dk]', script)
        self.assertIn('CreateUnitAtLoc(Player(6),mv[Dk]', script)

    def test_round_60_rawcodes_decode_as_expected(self):
        self.assertEqual(bytes.fromhex('6f303247').decode('latin-1'), 'o02G')
        self.assertEqual(bytes.fromhex('6f303243').decode('latin-1'), 'o02C')
        script = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertIn('set mv[60]=$6f303247', script)
        self.assertIn('set hp[60]=$6f303243', script)


if __name__ == '__main__':
    unittest.main()
