"""Round 60 spawned 2 units where its neighbours spawned 35, and every post-50 boss round
was invisible to the boss bookkeeping. Both came from the same misreading of the map.

Map, lines from waves/ordr-2331-rules/unpack/war3map-recovered.j:

    :13416  set mv[59]=$6f303231      o021  round 59 wave unit
    :13417  set mv[60]=$6f303247      o02G  round 60 wave unit
    :13429  set hp[60]=$6f303243      o02C  round 60 boss unit
    :18896  if ModuloInteger(Dk,5)==0 and Dk>50 then set Zk=1
    :52230  if ModuloInteger(Dk,5)==0 and Dk>50 and Zk>0 then
    :52238  set r0o=CreateUnitAtLoc(Player(6),hp[Dk],G0o,bj_UNIT_FACING)
    :52255  set Zk=Zk-1
    :52259..:52265   (outside the if) CreateUnitAtLoc(Player(6),mv[Dk],...)
    :31505  if (ModuloInteger(Dk,10)==0 and Dk>0)or(ModuloInteger(Dk,5)==0 and Dk>50) then
    :31509  if Ct[afo]!=0 then

So a round above 50 divisible by 5 creates the boss from hp[Dk] AND still runs the wave loop that
creates 35 units from mv[Dk]: 36 units, boss created first. `round_units` treated any multiple of
ten as "boss instead of wave" (so round 60 became 1 unit before the fix, 2 with the late boss
appended) and `RoundCombat.boss_raw` only existed for `r <= 50 and r % 10 == 0`, so rounds 55/60/65
never had a boss row at all and `_combat_ct` returned a hard `None` for them.

Measured NIGHTMARE before/after:

    59  35 units  4,048,387,000
    60   2 units    242,250,000  ->  36 units  4,469,910,000
    61  35 units  4,744,232,770

Pre-50 rounds must not move: 10/20/30/40/50 are the pre-50 spawner's single-boss rounds (`set
Tk=1` at :28070, the wave loop at :58309 never runs there), and those keep spawning 1 unit.
"""
from __future__ import annotations

import unittest


class Round60Composition(unittest.TestCase):
    def test_unit_count_matches_its_neighbours(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty

        counts = {r: len(round_units(r, Difficulty.NIGHTMARE)) for r in (59, 60, 61)}
        self.assertGreaterEqual(counts[60], counts[59] - 1, counts)  # was 2 against 35
        self.assertLessEqual(counts[60], counts[61] + 1, counts)
        self.assertGreater(counts[60], 2, counts)  # the regression this file exists for

    def test_hp_sum_is_in_line_with_its_neighbours(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty

        hp = {r: sum(u[0] for u in round_units(r, Difficulty.NIGHTMARE)) for r in (59, 60, 61)}
        low, high = min(hp[59], hp[61]), max(hp[59], hp[61])
        self.assertGreater(hp[60], low * 0.7, hp)  # was 242,250,000 against ~4.0e9: 16x under
        self.assertLess(hp[60], high * 1.3, hp)


class MapTableLines(unittest.TestCase):
    def test_the_round_59_and_60_table_lines_exist_and_decode(self):
        from ordr.objects import UNPACK, jass_rawcode, read_boss_unit_ids, read_round_unit_ids

        text = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        for line in ('set mv[59]=$6f303231', 'set mv[60]=$6f303247', 'set hp[60]=$6f303243'):
            self.assertIn(line, text)
        self.assertEqual(jass_rawcode(0x6f303231), 'o021')
        self.assertEqual(jass_rawcode(0x6f303247), 'o02G')
        self.assertEqual(jass_rawcode(0x6f303243), 'o02C')
        script = (UNPACK / 'war3map-recovered.j').read_bytes()
        self.assertEqual(read_round_unit_ids(script)[59], 'o021')
        self.assertEqual(read_round_unit_ids(script)[60], 'o02G')
        self.assertEqual(read_boss_unit_ids(script)[60], 'o02C')

    def test_the_boss_is_the_boss_unit_and_not_the_wave_unit(self):
        from ordr.episode import round_spawns
        from ordr.objects import UNPACK, read_unit_fields, spawn_hit_points, read_boss_unit_ids
        from ordr.rules import Difficulty

        rows = round_spawns(60, Difficulty.EASY)
        self.assertEqual(rows[0][3], 'o02C')  # hp[60], created first at :52238
        self.assertEqual({raw for _hp, _a, _s, raw in rows[1:]}, {'o02G'})  # mv[60], :52265
        self.assertEqual(len(rows), 36)
        # spawn_hit_points is the other map-table reader: boss first, then the wave (:106). It reports raw
        # uhpm, while round_spawns applies the difficulty's rhpo tech mods, so compare rawcodes and field hp.
        script = (UNPACK / 'war3map-recovered.j').read_bytes()
        w3u = (UNPACK / 'war3map.w3u').read_bytes()
        hp_rows = spawn_hit_points(60, script, w3u)
        self.assertEqual(len(hp_rows), len(rows))
        self.assertEqual(hp_rows[0], read_unit_fields(w3u)['o02C']['uhpm'])
        self.assertEqual(hp_rows[1], read_unit_fields(w3u)['o02G']['uhpm'])
        self.assertEqual(read_boss_unit_ids(script)[60], 'o02C')


class BossRounds(unittest.TestCase):
    def test_each_post_50_boss_round_carries_one_more_unit(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty

        for boss_round, neighbour in ((55, 54), (60, 59), (65, 64)):
            boss = len(round_units(boss_round, Difficulty.NIGHTMARE))
            plain = len(round_units(neighbour, Difficulty.NIGHTMARE))
            self.assertEqual(boss, plain + 1, (boss_round, neighbour, boss, plain))
            self.assertEqual(boss, 36, boss_round)

    def test_post_50_boss_rounds_have_a_boss_unit(self):
        from ordr import episode as ep
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty

        env = EpisodeEnv()
        env.reset(1000, Difficulty.HARD, config=FidelityConfig())
        for boss_round in (55, 60, 65):
            env.r = boss_round
            self.assertIsNotNone(ep.RoundCombat(env).boss_raw, boss_round)  # defect B

    def test_only_the_boss_row_is_tagged(self):
        from ordr import episode as ep
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty

        env = EpisodeEnv()
        env.reset(1000, Difficulty.HARD, config=FidelityConfig())
        env.r = 60
        rc = ep.RoundCombat(env)
        rc.advance_to(ep.SPAWN_TICK * (len(rc.spawns) + 1))
        tagged = [u for u in rc.line if len(u) > 4 and u[4]]
        self.assertEqual(len(tagged), 1, len(tagged))  # not 36
        self.assertEqual(tagged[0][4], 'o02C')
        self.assertEqual(len(rc.line), 36)

    def test_boss_initial_hp_is_the_boss_not_the_wave(self):
        from ordr import episode as ep
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty

        env = EpisodeEnv()
        env.reset(1000, Difficulty.HARD, config=FidelityConfig())
        env.r = 60
        rc = ep.RoundCombat(env)
        boss_hp = rc.spawns[0][0]
        wave_hp = sum(s[0] for s in rc.spawns[1:])
        self.assertEqual(env.boss_hp_initial[60], boss_hp)
        self.assertNotAlmostEqual(env.boss_hp_initial[60], boss_hp + wave_hp)

    def test_ct_counts_one_boss_mid_round_for_every_boss_round(self):
        from ordr import episode as ep
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty

        for boss_round in (10, 55, 60, 65):
            env = EpisodeEnv()
            env.reset(1000, Difficulty.HARD, config=FidelityConfig())
            env.r = boss_round
            env.army.clear()  # nothing dies, so Ct stays at its spawn value
            rc = ep.RoundCombat(env)
            env._rc = rc
            rc.advance_to(1.0)
            self.assertEqual(env.ct_state(), 1, boss_round)  # was None above round 50
            rc.advance_to(float('inf'))
            rc.finish()

    def test_non_boss_rounds_still_report_ct_zero(self):
        from ordr import episode as ep
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty

        env = EpisodeEnv()
        env.reset(1000, Difficulty.HARD, config=FidelityConfig())
        env.r = 59
        env.army.clear()
        rc = ep.RoundCombat(env)
        env._rc = rc
        rc.advance_to(1.0)
        self.assertIsNone(rc.boss_raw)
        self.assertEqual(env.ct_state(), 0)
        rc.advance_to(float('inf'))
        rc.finish()


class PreFiftyIsUnchanged(unittest.TestCase):
    def test_multiples_of_ten_up_to_fifty_stay_single_boss_rounds(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty

        for r in (10, 20, 30, 40, 50):
            self.assertEqual(len(round_units(r, Difficulty.NIGHTMARE)), 1, r)

    def test_ordinary_rounds_stay_full_waves(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty

        for r in (9, 11, 51, 54, 58, 59, 61, 64):
            self.assertEqual(len(round_units(r, Difficulty.NIGHTMARE)), 35, r)


if __name__ == '__main__':
    unittest.main()
