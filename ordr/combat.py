from __future__ import annotations

from dataclasses import dataclass

from ordr.rules import CitedRule

DAMAGE_SCALE = CitedRule(
    ".79+.01*I2R(GetUnitAbilityLevel(",
    "Scripted hits multiply by 0.79 plus 0.01 times the line unit A11S level.",
)
A11S_INIT = CitedRule(
    "set lp[Aoo]=21",
    "Line-unit A11S level starts at 21, so the damage scale starts at 1.",
)
DAMAGE_APPLY = CitedRule(
    "set lVo=lVo*KVo",
    "aVo deals the rolled factor times the passed amount.",
)
A11S_GROWTH_IM04 = CitedRule(
    "set lp[DVt]=lp[DVt]+20",
    "HVt :14691: the IM04 chat fusion ('dragon im', l0t() accepts the IM04 recipe) pays its owner +20.",
)
A11S_GROWTH_TR05 = CitedRule(
    "set lp[Qmo]=lp[Qmo]+10",
    "Nmo :22012: the TR05 chat fusion ('lucci tr') pays its owner +10.",
)
A11S_GROWTH_ITEM = CitedRule(
    "set lp[mvo]=lp[mvo]+5",
    "Gvo :15221, the AI20 branch: every item grant path pays +5.",
)
A11S_GROWTH_UNIT = CitedRule(
    "set lp[aNo]=lp[aNo]+10",
    "fNo :51648/:51659: the world enter-region condition pays the owner +10 for a created h048 or h041.",
)
A11S_SHRINK_TR29 = CitedRule(
    "set lp[jUo]=lp[jUo]-10",
    "SUo :27577: the TR29 chat fusion ('koby') pays its owner -10, the one reachable decrease.",
)
ROLL_STEP = CitedRule(
    "set OI=ModuloInteger($10dcd*OI+1,$7fffffff)",
    "Damage rolls step a linear congruential generator.",
)

STARTING_A11S_LEVEL = 21
# w3a A11S `alev` is 46. The script's `lp` is an uncapped integer; it only becomes an ability level when
# a line unit is stamped with it, and SetUnitAbilityLevel clamps to the ability's 46 levels, so the value
# the damage formula reads back never exceeds A11S_MAX_LEVEL.
A11S_MAX_LEVEL = 46
ROLL_MULTIPLIER = 0x10DCD
ROLL_MODULUS = 0x7FFFFFFF
ROLL_SEED_MAX = 0xF4240


def damage_scale(a11s_level: int) -> float:
    return 0.79 + 0.01 * a11s_level


# lp writers the simulator can evaluate in full. Reachability is a separate question: both fusions are in
# the cited recipe table, so `fuse` and `fuse:<id>` can apply them in an ordinary episode.
#
# Deliberately absent:
#   ET02 :28808/:28810  +7 only when uQ==2 and +3 more only on Lp==6; the simulator models neither the
#                       saint story pick (uQ) nor an Lp==6 tier, so it cannot place these writes.
#   :12522/:12538       the Saturn outcome subtracts 7 (3 more on Lp==6) under the same uQ==2 gate.
#   h075 :62573         o9F (A0KQ) pays +10 for the one-piece chest, but that chest only exists after a
#                       vv==2 line kill rolls Mto(1,$2710)<=1, and no chest subsystem is modelled.
A11S_RECIPE_GROWTH = {'IM04': 20, 'TR05': 10, 'TR29': -10}
A11S_UNIT_GROWTH = {'h041': 10, 'h048': 10}
A11S_ITEM_GROWTH = {'AI20': 5}


def effective_a11s_level(lp: int) -> int:
    """`lp` is an uncapped integer; a stamped line unit reads it back clamped to A11S's 46 levels."""
    return max(0, min(A11S_MAX_LEVEL, lp))


def a11s_after(lp: int, delta: int) -> int:
    """Apply one cited lp write. The script never clamps lp itself; see effective_a11s_level()."""
    return lp + delta


def a11s_recipe_delta(ability: str, outputs=()) -> int:
    """lp change from applying one cited recipe: its own site plus any grown unit it creates (fNo)."""
    delta = A11S_RECIPE_GROWTH.get(ability, 0)
    for raw, count in outputs:
        delta += A11S_UNIT_GROWTH.get(raw, 0) * int(count)
    return delta


def jass_int(value: int) -> int:
    value &= 0xFFFFFFFF
    if value >= 0x80000000:
        value -= 0x100000000
    return value


def modulo_integer(value: int, modulus: int) -> int:
    """ModuloInteger from Blizzard.j, reproduced exactly.

    Canonical engine source:
        local integer modulus = dividend - (dividend / divisor) * divisor
        if (modulus < 0) then
            set modulus = modulus + divisor
        endif
        return modulus

    JASS integer division truncates toward zero, so `value - trunc(value/modulus)*modulus` lands in
    (-modulus..0) for a negative value; the guard shifts that into [0, modulus) for a positive divisor.
    The previous body used FLOAT division (`int(value / modulus)`): when |value| < modulus the float
    quotient truncates to 0 and the negative value was returned unchanged - not a remainder at all.
    With the map's positive divisor $7fffffff the result is always in [0, $7fffffff), so :4117 can
    never leave OI negative and :4111 Mto can never fall below its requested range.
    """
    if modulus == 0:
        raise ZeroDivisionError("modulus")
    q = -((-value) // modulus) if value < 0 else value // modulus  # truncation toward zero
    remainder = value - q * modulus
    if remainder < 0:  # Blizzard.j: if (modulus < 0) then set modulus = modulus + divisor
        remainder += modulus
    return remainder


@dataclass
class RollState:
    seed: int

    def step(self) -> int:
        self.seed = modulo_integer(jass_int(ROLL_MULTIPLIER * self.seed + 1), ROLL_MODULUS)
        return self.seed


def rolled_factor(low: float, high: float, state: RollState) -> float:
    start = low if low < high else high
    span = high - low
    if span < 0:
        span = -span
    return start + span * (state.step() / ROLL_MODULUS)


def applied_damage(amount: float, low: float, high: float, state: RollState, a11s_level: int) -> float:
    return rolled_factor(low, high, state) * amount * damage_scale(a11s_level)
