from __future__ import annotations

from ordr.rules import CitedRule

STARTING_GOLD_GRANT = CitedRule(
    "call SetPlayerState(g9o,Z9o,GetPlayerState(g9o,Z9o)+50)",
    "Confirming difficulty adds 50 gold after Z9o is set to gold.",
)
STARTING_TOWER = CitedRule(
    "CreateUnit(Player(r9o),$48304334",
    "Confirming difficulty creates starting unit H0C4.",
)
STARTING_TOWER_B = CitedRule(
    "CreateUnit(Player(r9o),$4830354d",
    "Confirming difficulty also creates starting unit H05M.",
)
CHEAP_GOLD_GAMBLE = CitedRule(
    "Kdt(13,$68303646,txt)",
    "Selling h06F runs the cheap gold gamble.",
)
CHEAP_GOLD_WIN = CitedRule(
    "set Coo=Mto(10,50)",
    "A roll above 25 pays 10 to 50 gold.",
)
CHEAP_GOLD_FAIL = CitedRule(
    "set Coo=Mto(3,5)",
    "A roll of 25 or less refunds 3 to 5 gold.",
)
SUPPLY_SELL = CitedRule(
    "Kdt(13,$68304158,Wxt)",
    "Selling h0AX runs the supply reward.",
)
SUPPLY_GOLD = CitedRule(
    "PLAYER_STATE_RESOURCE_GOLD)+30)",
    "The supply reward adds 30 gold.",
)
COMMON_GAMBLE = CitedRule(
    "Kdt(14,$68303642,xxt)",
    "Training h06B is the common unit gamble.",
)
GAMBLE_FAIL = CitedRule(
    "|cffFF0000실패!",
    "The common gamble fails on a roll of 15 or less out of 100.",
)
KILL_GOLD_PROC = CitedRule(
    "if Mto(1,4)==3 then",
    "A line-unit death grants gold when the four-sided roll is 3.",
)
KILL_GOLD_PAY = CitedRule(
    "call CuF(Player(N0o),W0o)",
    "The proc pays the computed gold amount.",
)


STARTING_GOLD = 50
STARTING_TOWERS = ("H0C4", "H05M")


CHEAP_GAMBLE_COST = 10
SUPPLY_COST = 100
SUPPLY_BONUS = 30


def cheap_gold_payout(roll: int, payout: int) -> int:
    if roll < 1 or roll > 100:
        raise ValueError("roll must be 1..100")
    if roll > 25:
        if payout < 10 or payout > 50:
            raise ValueError("win payout must be 10..50")
        return payout
    if payout < 3 or payout > 5:
        raise ValueError("fail refund must be 3..5")
    return payout


def kill_gold(round_number: int, bonus: float = 0.0) -> int:
    rolled = int(1 + 2 * (round_number / 5) + 3 * (round_number / 6) - (round_number / 10))
    return int(rolled * 2 * (1 + bonus))


def pay_kill_gold(roll: int, round_number: int, bonus: float = 0.0) -> int:
    if roll != 3:
        return 0
    return kill_gold(round_number, bonus)


def common_gamble(first: int, second: int, third: int) -> str:
    if first <= 15:
        return "fail"
    if second <= 2:
        return "ship"
    if third <= 50:
        return "common"
    return "pool"
