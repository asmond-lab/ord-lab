from __future__ import annotations

import struct
import unittest
from pathlib import Path

from ordr.lane import (
    COMBAT_CENTER,
    COMBAT_RECT,
    NEXT_WAYPOINT,
    SPAWN_CENTER,
    SPAWN_RECT,
    TOWER_POSITION,
    TOWER_RECT,
    WAYPOINT_LC,
    in_range,
    travel_seconds,
)
from ordr.economy import (
    CHEAP_GOLD_FAIL,
    CHEAP_GOLD_GAMBLE,
    CHEAP_GOLD_WIN,
    COMMON_GAMBLE,
    GAMBLE_FAIL,
    KILL_GOLD_PAY,
    KILL_GOLD_PROC,
    STARTING_GOLD,
    STARTING_GOLD_GRANT,
    STARTING_TOWER,
    STARTING_TOWER_B,
    STARTING_TOWERS,
    SUPPLY_GOLD,
    SUPPLY_SELL,
    common_gamble,
    kill_gold,
    pay_kill_gold,
)
from ordr.combat import (
    A11S_INIT,
    DAMAGE_APPLY,
    DAMAGE_SCALE,
    ROLL_STEP,
    STARTING_A11S_LEVEL,
    RollState,
    damage_scale,
)
from ordr.match import Match
from ordr.objects import (
    jass_rawcode,
    load_round_unit_hp,
    load_gold_cost,
    load_unit_attack,
    load_unit_movespeed,
    load_unit_cost,
    load_unit_range,
    read_boss_unit_ids,
    read_round_unit_ids,
)
from ordr.rules import (
    BASE_LIMIT,
    BOSS_TIMER,
    DEATH_INIT,
    EASY_CLEAR,
    GOD_LATE,
    HARD_COUNT,
    HELL_COUNT,
    LATE_LIMIT,
    LINE_DEATH,
    LOSS_MESSAGE,
    NIGHTMARE_LATE,
    SPAWN_EARLY_BOSS,
    SPAWN_LATE,
    SPAWN_NORMAL,
    NORMAL_CLEAR,
    LATE_ROUND_START,
    ROUND_START,
    ROUND_TIMER,
    STARTING_DEATHS,
    WARNING_MARGIN,
    Difficulty,
    round_seconds,
    spawns_per_player,
    unit_count_limit,
    warning_margin,
)

SCRIPT = Path(__file__).resolve().parents[1] / "waves" / "ordr-2331-rules" / "unpack" / "war3map-recovered.j"


class CitationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.script = SCRIPT.read_bytes()

    def test_required_snippets_are_in_the_script(self) -> None:
        required = [
            EASY_CLEAR.snippet,
            NORMAL_CLEAR.snippet,
            HARD_COUNT.snippet,
            HELL_COUNT.snippet,
            GOD_LATE.snippet,
            NIGHTMARE_LATE.snippet,
            LOSS_MESSAGE.snippet,
            DEATH_INIT.snippet,
            ROUND_TIMER.snippet,
            BOSS_TIMER.snippet,
            WARNING_MARGIN.snippet,
            "set Xp=$64",
            "set Xp=80",
            "set Xp=70",
            "set Xp=55",
            "set Xp=50",
            "elseif Hfo==41 then",
            "if iv[v0o]>=Xp then",
            "set wp[v0o]=wp[v0o]-1",
            SPAWN_NORMAL.snippet,
            SPAWN_LATE.snippet,
            SPAWN_EARLY_BOSS.snippet,
            LINE_DEATH.snippet,
            "if Dk<=0 or Dk>50 then",
            DAMAGE_SCALE.snippet,
            A11S_INIT.snippet,
            DAMAGE_APPLY.snippet,
            ROLL_STEP.snippet,
            "set hp[10]=$6f303156",
            ROUND_START.snippet,
            LATE_ROUND_START.snippet,
            COMMON_GAMBLE.snippet,
            "set xxt=function dnF",
            KILL_GOLD_PROC.snippet,
            KILL_GOLD_PAY.snippet,
            GAMBLE_FAIL.snippet,
            STARTING_GOLD_GRANT.snippet,
            "set Z9o=PLAYER_STATE_RESOURCE_GOLD",
            STARTING_TOWER.snippet,
            STARTING_TOWER_B.snippet,
            SPAWN_RECT.snippet,
            NEXT_WAYPOINT.snippet,
            COMBAT_RECT.snippet,
            TOWER_RECT.snippet,
            "call TriggerAddAction(QRF,pAt)",
            "set pAt=function LGt",
            "return GetUnitRace(GetTriggerUnit())==RACE_ORC",
            CHEAP_GOLD_GAMBLE.snippet,
            CHEAP_GOLD_WIN.snippet,
            CHEAP_GOLD_FAIL.snippet,
            SUPPLY_SELL.snippet,
            SUPPLY_GOLD.snippet,
        ]
        missing = [snippet for snippet in required if snippet.encode("utf-8") not in self.script]
        self.assertEqual(missing, [])

    def test_limits_match_cited_assignments(self) -> None:
        self.assertEqual(BASE_LIMIT[Difficulty.EASY], 0x64)
        self.assertEqual(unit_count_limit(Difficulty.EASY, 40), 100)
        self.assertEqual(unit_count_limit(Difficulty.HARD, 1), 80)
        self.assertEqual(unit_count_limit(Difficulty.HELL, 41), 70)
        self.assertEqual(unit_count_limit(Difficulty.GOD, 40), 70)
        self.assertEqual(unit_count_limit(Difficulty.GOD, 41), 55)
        self.assertEqual(unit_count_limit(Difficulty.NIGHTMARE, 40), 70)
        self.assertEqual(unit_count_limit(Difficulty.NIGHTMARE, 41), 50)
        self.assertEqual(LATE_LIMIT[Difficulty.GOD], 55)
        self.assertEqual(LATE_LIMIT[Difficulty.NIGHTMARE], 50)

    def test_overflow_spends_one_death_and_then_loses(self) -> None:
        match = Match(Difficulty.HARD)
        self.assertEqual(match.players[0].deaths_left, STARTING_DEATHS)
        match.add_line_units(0, 80)
        match.resolve_overflow()
        self.assertEqual(match.players[0].deaths_left, 19)
        self.assertFalse(match.players[0].lost)
        match.players[0].deaths_left = 1
        match.resolve_overflow()
        self.assertTrue(match.players[0].lost)
        self.assertTrue(match.defeated())

    def test_round_41_lowers_only_god_and_nightmare(self) -> None:
        nightmare = Match(Difficulty.NIGHTMARE)
        nightmare.enter_round(41)
        nightmare.add_line_units(1, 50)
        nightmare.resolve_overflow()
        self.assertEqual(nightmare.players[1].deaths_left, 19)
        easy = Match(Difficulty.EASY)
        easy.enter_round(41)
        easy.add_line_units(0, 50)
        easy.resolve_overflow()
        self.assertEqual(easy.players[0].deaths_left, STARTING_DEATHS)

    def test_spawn_counts_follow_the_script(self) -> None:
        self.assertEqual(spawns_per_player(1), 35)
        self.assertEqual(spawns_per_player(10), 1)
        self.assertEqual(spawns_per_player(50), 1)
        self.assertEqual(spawns_per_player(51), 35)
        self.assertEqual(spawns_per_player(55), 36)
        match = Match(Difficulty.EASY)
        self.assertEqual(match.spawn_round(), 35)
        self.assertEqual(match.players[0].line_count, 35)
        for player in range(4):
            match.clear_line(player, 35)
        self.assertTrue(match.unit_count_zero())

    def test_round_one_unit_id_and_hp_come_from_the_map(self) -> None:
        self.assertEqual(jass_rawcode(0x6F303049), "o00I")
        ids = read_round_unit_ids(self.script)
        self.assertEqual(ids[1], "o00I")
        rawcode, hit_points = load_round_unit_hp(1)
        self.assertEqual(rawcode, "o00I")
        self.assertEqual(hit_points, 135)
        self.assertEqual(Match(Difficulty.EASY).round_unit(), ("o00I", 135))
        w3u = (SCRIPT.parent / "war3map.w3u").read_bytes()
        self.assertIn(b"o00I", w3u)

    def test_starting_scale_is_one_and_a_full_hit_kills_one_unit(self) -> None:
        self.assertEqual(STARTING_A11S_LEVEL, 21)
        self.assertEqual(damage_scale(21), 1.0)
        state = RollState(21)
        first = state.step()
        self.assertEqual(first, (0x10DCD * 21 + 1) % 0x7FFFFFFF)
        bosses = read_boss_unit_ids(self.script)
        self.assertEqual(bosses[10], "o01V")
        match = Match(Difficulty.EASY)
        match.enter_round(10)
        self.assertEqual(match.spawn_round(), 1)
        self.assertEqual(match.players[0].line_hp, [14500.0])
        match.apply_hit(0, 14499)
        self.assertEqual(match.players[0].line_count, 1)
        match.apply_hit(0, 1)
        self.assertEqual(match.players[0].line_count, 0)
        easy = Match(Difficulty.EASY)
        easy.spawn_round()
        easy.apply_hit(0, 135)
        self.assertEqual(easy.players[0].line_count, 34)
        self.assertEqual(easy.players[0].line_hp[0], 135.0)

    def test_round_clock_and_luffy_attack_come_from_the_map(self) -> None:
        self.assertEqual(round_seconds(1), 32)
        self.assertEqual(round_seconds(10), 60)
        self.assertEqual(round_seconds(55), 32)
        damage, cooldown = load_unit_attack("h003")
        self.assertEqual(damage, 28)
        self.assertEqual(cooldown, struct.unpack("<f", bytes.fromhex("5c8f823f"))[0])

    def test_gamble_cost_and_kill_gold_follow_the_map(self) -> None:
        self.assertEqual(STARTING_GOLD, 50)
        self.assertEqual(STARTING_TOWERS, ("H0C4", "H05M"))
        self.assertEqual(load_unit_attack("H0C4"), (42525, struct.unpack("<f", bytes.fromhex("cdcc4c3f"))[0]))
        self.assertEqual(load_unit_attack("H05M")[0], 42525)
        started = Match(Difficulty.EASY)
        self.assertEqual(started.gold[0], 50)
        self.assertLess(started.gold[0], load_unit_cost("h06B")[0])
        self.assertEqual(load_gold_cost("h06F"), 10)
        self.assertEqual(load_gold_cost("h0AX"), 100)
        started.buy_cheap_gamble(0, 100, 50)
        self.assertEqual(started.gold[0], 90)
        started.buy_cheap_gamble(0, 1, 3)
        self.assertEqual(started.gold[0], 83)
        started.gold[0] = 100
        started.buy_supply(0)
        self.assertEqual(started.gold[0], 30)
        self.assertEqual(load_unit_cost("h06B"), (200, 1))
        self.assertEqual(load_unit_cost("h069"), (500, 1))
        self.assertEqual(load_unit_cost("h06C"), (1000, 2))
        self.assertEqual(load_unit_cost("h06D"), (2000, 4))
        self.assertEqual(kill_gold(1), 2)
        self.assertEqual(kill_gold(5), 10)
        self.assertEqual(kill_gold(10), 18)
        match = Match(Difficulty.EASY)
        match.gold[0] = 200
        match.lumber[0] = 1
        self.assertEqual(match.train(0, "h06B"), (200, 1))
        self.assertEqual(match.gold[0], 0)
        self.assertEqual(pay_kill_gold(1, 1), 0)
        self.assertEqual(pay_kill_gold(3, 1), 2)
        self.assertEqual(common_gamble(15, 50, 50), "fail")
        self.assertEqual(common_gamble(16, 2, 50), "ship")
        self.assertEqual(common_gamble(16, 3, 50), "common")
        self.assertEqual(common_gamble(16, 3, 51), "pool")
        easy = Match(Difficulty.EASY)
        easy.enter_round(10)
        easy.spawn_round()
        easy.apply_hit(0, 14500, kill_roll=3)
        self.assertEqual(easy.players[0].line_count, 0)
        self.assertEqual(easy.gold[0], STARTING_GOLD + kill_gold(10))

    def test_bought_unit_reaches_the_lane_and_the_starting_tower_does_not(self) -> None:
        luffy_range = load_unit_range("h003")
        self.assertEqual(luffy_range, 420)
        self.assertTrue(in_range(COMBAT_CENTER, WAYPOINT_LC, luffy_range))
        tower_range = load_unit_range("H0C4")
        self.assertEqual(tower_range, 625)
        self.assertFalse(in_range(TOWER_POSITION, SPAWN_CENTER, tower_range))
        self.assertFalse(in_range(TOWER_POSITION, WAYPOINT_LC, tower_range))
        match = Match(Difficulty.EASY)
        match.spawn_round()
        self.assertEqual(match.strike_lane(0, 28, luffy_range), 0.0)
        self.assertEqual(match.players[0].line_count, 35)
        match.order_off_spawn()
        self.assertEqual(match.strike_lane(0, 28, luffy_range), 0.0)
        match.advance_lane(8)
        dealt = match.strike_lane(0, 28, luffy_range)
        self.assertEqual(dealt, 28.0)
        self.assertEqual(match.players[0].line_hp[0], 107.0)
        stalled = Match(Difficulty.EASY)
        stalled.spawn_round()
        stalled.advance_lane(8)
        self.assertEqual(stalled.strike_lane(0, 28, luffy_range), 0.0)
        self.assertEqual(load_unit_movespeed("o00I"), 300)
        self.assertAlmostEqual(travel_seconds(SPAWN_CENTER, WAYPOINT_LC, 300), 7.254, places=2)
        self.assertEqual(SPAWN_CENTER, (-4960.0, 5632.0))
        self.assertEqual(WAYPOINT_LC, (-4992.0, 3456.0))
        self.assertEqual(COMBAT_CENTER, (-4768.0, 3232.0))
        self.assertEqual(TOWER_POSITION, (-5888.0, 5664.0))

    def test_warning_margin_follows_round_40(self) -> None:
        self.assertEqual(warning_margin(40), 15)
        self.assertEqual(warning_margin(41), 10)
        match = Match(Difficulty.HELL)
        match.add_line_units(2, 55)
        self.assertTrue(match.warning(2))
        match.enter_round(41)
        self.assertFalse(match.warning(2))

    def test_late_round_spawn_composition_matches_the_map(self) -> None:
        from ordr.episode import round_units

        self.assertEqual(spawns_per_player(10), 1)
        self.assertEqual(spawns_per_player(55), 36)
        self.assertEqual(spawns_per_player(60), 36)
        self.assertEqual(spawns_per_player(65), 36)
        for snippet in (
            "if ModuloInteger(Dk,10)==0 and Dk>0 then",
            "if ModuloInteger(Dk,5)==0 and Dk>50 and Zk>0 then",
            "if ModuloInteger(Dk,5)==0 and Dk>50 then",
            "set Zk=1",
            "set Zk=Zk-1",
        ):
            self.assertIn(snippet.encode("utf-8"), self.script)
        self.assertEqual(read_boss_unit_ids(self.script)[60], "o02C")
        self.assertEqual(read_round_unit_ids(self.script)[60], "o02G")
        self.assertEqual(load_round_unit_hp(60)[0], "o02C")
        self.assertEqual(len(round_units(60, Difficulty.EASY)), 36)
        self.assertEqual(len(round_units(55, Difficulty.EASY)), 36)
        self.assertEqual(len(round_units(65, Difficulty.EASY)), 36)


if __name__ == "__main__":
    unittest.main()
