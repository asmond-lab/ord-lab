from __future__ import annotations

from dataclasses import dataclass, field

from ordr.combat import STARTING_A11S_LEVEL, RollState, applied_damage, rolled_factor
from ordr.lane import COMBAT_CENTER, SPAWN_CENTER, WAYPOINT_LC, in_range, travel_seconds
from ordr.economy import (
    CHEAP_GAMBLE_COST,
    STARTING_GOLD,
    STARTING_TOWERS,
    SUPPLY_BONUS,
    SUPPLY_COST,
    cheap_gold_payout,
    pay_kill_gold,
)
from ordr.objects import UNPACK, load_round_unit_hp, load_unit_cost, spawn_hit_points
from ordr.rules import (
    PLAYERS,
    STARTING_DEATHS,
    Difficulty,
    spawns_per_player,
    unit_count_limit,
    warning_margin,
)


@dataclass
class PlayerLine:
    line_count: int = 0
    deaths_left: int = STARTING_DEATHS
    lost: bool = False
    line_hp: list[float] = field(default_factory=list)
    a11s_level: int = STARTING_A11S_LEVEL


@dataclass
class Match:
    difficulty: Difficulty
    round_number: int = 1
    gold: list[int] = field(default_factory=lambda: [STARTING_GOLD for _ in range(PLAYERS)])
    towers: tuple[str, ...] = STARTING_TOWERS
    lane_point: tuple[float, float] = SPAWN_CENTER
    lane_ordered: bool = False
    lane_moved: float = 0.0
    lumber: list[int] = field(default_factory=lambda: [0 for _ in range(PLAYERS)])
    players: list[PlayerLine] = field(default_factory=lambda: [PlayerLine() for _ in range(PLAYERS)])

    def limit(self) -> int:
        return unit_count_limit(self.difficulty, self.round_number)

    def enter_round(self, round_number: int) -> None:
        if round_number < 1:
            raise ValueError("round_number must be >= 1")
        self.round_number = round_number

    def round_unit(self) -> tuple[str, int]:
        return load_round_unit_hp(self.round_number)

    def spawn_round(self) -> int:
        hit_points = spawn_hit_points(
            self.round_number,
            (UNPACK / "war3map-recovered.j").read_bytes(),
            (UNPACK / "war3map.w3u").read_bytes(),
        )
        if len(hit_points) != spawns_per_player(self.round_number):
            raise ValueError("spawn hit points do not match the cited spawn count")
        for line in self.players:
            line.line_count += len(hit_points)
            line.line_hp.extend(float(hp) for hp in hit_points)
        return len(hit_points)

    def add_line_units(self, player: int, count: int) -> None:
        if count < 0:
            raise ValueError("count must be >= 0")
        line = self._player(player)
        line.line_count += count
        line.line_hp.extend([float(self.round_unit()[1])] * count)

    def clear_line(self, player: int, count: int) -> None:
        if count < 0:
            raise ValueError("count must be >= 0")
        line = self._player(player)
        removed = min(count, line.line_count)
        line.line_count -= removed
        del line.line_hp[:removed]

    def apply_hit(
        self,
        player: int,
        amount: float,
        low: float = 1.0,
        high: float = 1.0,
        state: RollState | None = None,
        scaled: bool = False,
        kill_roll: int | None = None,
    ) -> float:
        if amount < 0 or low < 0 or high < 0:
            raise ValueError("damage must be >= 0")
        line = self._player(player)
        if not line.line_hp:
            return 0.0
        roll = state if state is not None else RollState(1)
        if scaled:
            dealt = applied_damage(amount, low, high, roll, line.a11s_level)
        else:
            dealt = rolled_factor(low, high, roll) * amount
        if dealt >= line.line_hp[0]:
            del line.line_hp[0]
            line.line_count -= 1
            if kill_roll is not None:
                self.pay_kill_proc(player, kill_roll)
        else:
            line.line_hp[0] -= dealt
        return dealt

    def pay_kill_proc(self, player: int, roll: int, bonus: float = 0.0) -> int:
        paid = pay_kill_gold(roll, self.round_number, bonus)
        self.gold[player] += paid
        return paid

    def order_off_spawn(self) -> None:
        self.lane_ordered = True

    def advance_lane(self, seconds: float, movespeed: int = 300) -> None:
        if seconds < 0:
            raise ValueError("seconds must be >= 0")
        if not self.lane_ordered:
            return
        self.lane_moved += seconds
        total = travel_seconds(SPAWN_CENTER, WAYPOINT_LC, movespeed)
        t = min(1.0, self.lane_moved / total)
        self.lane_point = (
            SPAWN_CENTER[0] + (WAYPOINT_LC[0] - SPAWN_CENTER[0]) * t,
            SPAWN_CENTER[1] + (WAYPOINT_LC[1] - SPAWN_CENTER[1]) * t,
        )

    def strike_lane(self, player: int, damage: float, attack_range: float) -> float:
        if not in_range(COMBAT_CENTER, self.lane_point, attack_range):
            return 0.0
        return self.apply_hit(player, damage)

    def buy_cheap_gamble(self, player: int, roll: int, payout: int) -> int:
        if self.gold[player] < CHEAP_GAMBLE_COST:
            raise ValueError("not enough gold")
        self.gold[player] -= CHEAP_GAMBLE_COST
        gained = cheap_gold_payout(roll, payout)
        self.gold[player] += gained
        return gained

    def buy_supply(self, player: int) -> None:
        if self.gold[player] < SUPPLY_COST:
            raise ValueError("not enough gold")
        self.gold[player] -= SUPPLY_COST
        self.gold[player] += SUPPLY_BONUS

    def train(self, player: int, rawcode: str) -> tuple[int, int]:
        gold, lumber = load_unit_cost(rawcode)
        if self.gold[player] < gold or self.lumber[player] < lumber:
            raise ValueError(f"not enough resources for {rawcode}")
        self.gold[player] -= gold
        self.lumber[player] -= lumber
        return gold, lumber

    def warning(self, player: int) -> bool:
        line = self._player(player)
        if line.lost:
            return False
        margin = warning_margin(self.round_number)
        return line.line_count >= self.limit() - margin

    def resolve_overflow(self) -> None:
        limit = self.limit()
        for line in self.players:
            if line.lost:
                continue
            if line.line_count >= limit:
                line.deaths_left -= 1
                if line.deaths_left <= 0:
                    line.lost = True

    def defeated(self) -> bool:
        return any(line.lost for line in self.players)

    def unit_count_zero(self) -> bool:
        return all(line.line_count == 0 for line in self.players)

    def _player(self, player: int) -> PlayerLine:
        if player < 0 or player >= PLAYERS:
            raise ValueError(f"player must be 0..{PLAYERS - 1}")
        return self.players[player]
