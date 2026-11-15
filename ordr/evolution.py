"""Open-evolution (진화체, e0HP) body, experience and activation — cited from ORDR 2.331.

Open body (`Nqt`, reached by the e0HP death/use trigger `Kdt(12,$65304850,...)`):
    22062  ShowUnit(Qqt,false); KillUnit(Qqt)
    22067  CreateUnit(Player(qdt), tO[Mto(0,12)], GetRectCenter(Oj[qdt]))
    22070  UQ[qdt]=PlaceRandomUnit(hQ, Player(PLAYER_NEUTRAL_PASSIVE), startX, startY, bj_UNIT_FACING)
    22071  BlzPauseUnitEx(UQ[qdt],true)
    22072  UnitAddAbility(UQ[qdt],$416e6532)  'Ane2'
The hQ pool is filled by the 32 `UnitPoolAddUnitType(hQ,$...,1.)` calls at :83572-:83603 (uniform weights).

Experience (`ddt` :49370-:49405), registered on Player(6) unit death at :85458:
    49372  Vdt=GetUnitAbilityLevel(GetTriggerUnit(),$41393031)  'A9A1' -> lane index+1 (stamped at :8592, :36720,
            :52241, :58298)
    49384  JQ[Vdt]=JQ[Vdt]+1
    49385  if JQ[Vdt]==$8c (140) -> CQ=true, TimerStart(...,.02,true,Mb)
Activation (`adt` = Mb :35816-:35842): ig runs 0..$64 (100) recolouring, then
    35827  CreateUnit(Player(wdt), GetUnitTypeId(UQ[wdt]), Ddt, ldt, bj_UNIT_FACING)
i.e. 100 * 0.02 s = 2.0 s after the 140th death the paused body is replaced by a real unit of the same type.
"""
from __future__ import annotations

BODY_POOL = 'hQ'
BODY_POOL_ADD_LINES = (83572, 83603)      # first/last UnitPoolAddUnitType(hQ,...) in the map
EXP_TARGET = 140                          # $8c, ddt :49385
TAG_ABILITY = 'A9A1'                      # ddt :49372, level = lane index + 1
BODY_ABILITY = 'Ane2'                     # :22072, UnitAddAbility on the paused body
FADE_INTERVAL = 0.02                      # TimerStart(...,.02,true,Mb) :49403
FADE_TICKS = 100                          # ig reaches $64 at adt :35822
ACTIVATION_SECONDS = FADE_INTERVAL * FADE_TICKS   # 2.0 s


def body_pool() -> list:
    """The hQ pool in add order (32 entries, every weight 1.)."""
    from ordr import episode as ep

    return ep.pool(BODY_POOL)


def draw_body(rng) -> str:
    """PlaceRandomUnit(hQ,...) as the engine evidence models it: uniform over the full add-order pool."""
    return rng.choice(body_pool())


def gain_exp(current: int, target: int = EXP_TARGET) -> tuple[int, bool]:
    """ddt :49384-:49385: +1 per qualifying death, activation exactly at the target, no further gain."""
    if current >= target:
        return target, True
    current += 1
    return current, current == target


def activation_ticks() -> int:
    return FADE_TICKS


def fade_alpha(tick: int) -> int:
    """`SetUnitVertexColor(...,PercentTo255(ig))` at adt :35830 with ig in 0..99 (PercentTo255 = ig*255/100)."""
    if not 0 <= tick < FADE_TICKS:
        raise ValueError(f'fade tick out of range: {tick}')
    return int(255 * tick / 100)


def activation_due(tick: int) -> bool:
    """The replacement happens when ig==$64, i.e. after 100 elapsed 0.02 s ticks."""
    return tick >= FADE_TICKS


def lane_index(tag_level: int):
    """ddt :49372-:49375: A9A1 level 1..4 maps to lane index 0..3; level 0 means untagged."""
    return tag_level - 1 if tag_level >= 1 else None


def counts_for_exp(tag_level: int, lane: int = 0) -> bool:
    """ddt :49370-:49375 gate: only a unit tagged for `lane` pays that lane's counter."""
    return lane_index(tag_level) == lane
