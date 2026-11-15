from __future__ import annotations

import math

from ordr.rules import CitedRule

SPAWN_RECT = CitedRule(
    "set Dc=Rect(-5024.,5600.,-4896.,5664.)",
    "Player 0 line units spawn in rect Dc.",
)
NEXT_WAYPOINT = CitedRule(
    "GetRectCenterX(lc)",
    "Entering Dc orders the unit to the center of rect lc.",
)
COMBAT_RECT = CitedRule(
    "set gh=Rect(-4832.,3168.,-4704.,3296.)",
    "Player 0 bought units are placed at the center of rect gh.",
)
TOWER_RECT = CitedRule(
    "set ic=Rect(-5888.,5664.,-5632.,5920.)",
    "Player 0 starting tower is created at the minimum corner of rect ic.",
)

ORC_FILTER = CitedRule(
    "return GetUnitRace(GetTriggerUnit())==RACE_ORC",
    "The spawn-rect enter trigger only orders orc units.",
)
LEAVE_SPAWN = CitedRule(
    "set pAt=function LGt",
    "The enter-Dc action is LGt, which orders a move to lc.",
)
MOVE_ORDER = CitedRule(
    'call IssuePointOrder(GetTriggerUnit(),"move",cGt,PGt)',
    "Entering a loop rect orders the unit to the next rect centre (LGt :19085-:19089; "
    "33 IssuePointOrder move sites map-wide).",
)
PATHING_OFF = CitedRule(
    "call SetUnitPathing(w0o,false)",
    "Early wave units (rounds 1-50) are spawned with pathing disabled (:58317), so wpm walkability "
    "does not apply to them; late waves g0o :52265 do not disable pathing.",
)

SPAWN_CENTER = (-4960.0, 5632.0)
WAYPOINT_LC = (-4992.0, 3456.0)
COMBAT_CENTER = (-4768.0, 3232.0)
TOWER_POSITION = (-5888.0, 5664.0)


def distance(a: tuple[float, float], b: tuple[float, float]) -> float:
    return math.hypot(a[0] - b[0], a[1] - b[1])


def in_range(origin: tuple[float, float], target: tuple[float, float], attack_range: float) -> bool:
    return distance(origin, target) <= attack_range


def travel_seconds(start: tuple[float, float], end: tuple[float, float], movespeed: int) -> float:
    if movespeed <= 0:
        raise ValueError("movespeed must be > 0")
    return distance(start, end) / movespeed
