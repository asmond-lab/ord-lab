"""Minimal triggered attack-skill engine (sim v4).

Source: tLt evaluates LoadTriggerHandle(b,0,GetUnitTypeId(GetAttacker())) on each attack; OcF registers one
handler per unit type. Per-unit numbers come from ordr.skills_extract (call-graph walk of recovered.j).
Model (A16): one proc per attack with the handler's first Mto(1,100|1000) chance; damage = max literal damage
reached (aVo uses mean of yto(lo,hi)); AoE radius = max radius found (<=2000), else single target.
Armor applies to a proc only when the map passes DAMAGE_TYPE_NORMAL/ENHANCED to the native, because the map's
damage helpers forward the caller's damagetype unchanged and WC3 reduces only physical damage by armor:
aVo war3map-recovered.j:4479-4483 (`call UnitDamageTarget(eVo,TVo,lVo,true,false,wVo,DVo,...)`),
IHo :5325-5329 (`call UnitDamagePointLoc(VVo,HVo,BVo,dVo,QHo,oHo,FHo)`). The map itself relies on the engine
doing this: :18251-18252, :35392-35393 and :71771-71772 fire one NORMAL and one UNIVERSAL copy of the same
amount, and :15957 recovers pre-armor damage by dividing GetEventDamage() through xTo (:15916-15939).
`armor_track` is kept only as a compatibility escape hatch: 'legacy-all-procs' reproduces the pre-fix model
that armor-scaled every proc, and 'optimistic-e9' keeps the historical candidate-tag bypass.
"""
from __future__ import annotations

from dataclasses import dataclass

from ordr.skills_extract import extract

# DAMAGE_TYPE_* values the engine reduces by armor. WC3 applies the armor factor to physical damage only;
# every other damage type bypasses it (the map pairs NORMAL/UNIVERSAL copies of one hit at :18251-18252).
ARMOR_REDUCED_TYPES = ('DAMAGE_TYPE_NORMAL', 'DAMAGE_TYPE_ENHANCED')


@dataclass(frozen=True)
class ProcSkill:
    unit: str
    chance: float
    damage: float
    radius: float
    spell: bool = False  # historical E9 bypass-candidate tag; NOT the mitigation switch (use damage_type)
    secondary: float = 0.0  # AoE action damage applied to every unit in radius
    lo: float = 1.0
    hi: float = 1.0
    flat: float = 0.0  # unscaled AoE component added to every unit in radius (xQo UnitDamagePointLoc 250000)
    roll_once: bool = False  # one yto roll per proc shared by all targets (IHo computes QHo once)
    damage_type: str | None = None  # literal DAMAGE_TYPE_* the map passes for the primary hit; None = undecoded
    secondary_type: str | None = None  # same, for the AoE action damage


_S = None

# Script-read procs that replace the tooltip fallback (trait_procs(1)).
# h05C xQo (war3map-recovered.j:76893, OcF :82316): rank1 chance Mto(1,1000)<=75 (:76918), at the TARGET location
# UnitDamagePointLoc r650 250000 NORMAL/UNIVERSAL (:76934) + IHo r650 850000*yto(1,1.5) CHAOS/NORMAL (:76935, :5325).
# The primary damage is the 850000*yto(1,1.5) IHo hit, whose damagetype argument is DAMAGE_TYPE_NORMAL (:76935),
# so it IS armor-reduced; damage_type records that literal rather than the old `spell` guess.
# Unmodelled: draw-1 Wx gate (:76914), mana+1 / 175 -> xx (:76904), B04I -> Nx, dreadlordinferno + e04F/e04G/e04P
# dummies, draw-4 bloodlust (:76939); the flat 250000 NORMAL/UNIVERSAL point hit has a target filter
# (allies/invulnerable) that is not verified; h09U also registers xQo (:82317) but is not modelled here.
SCRIPT_PROCS = {'h05C': ProcSkill('h05C', 0.075, 850000.0, 650.0, True, 0.0, 1.0, 1.5, 250000.0, True, 'DAMAGE_TYPE_NORMAL')}


def skills() -> dict:
    global _S
    if _S is None:
        _S = {}
        for unit, lst in extract().items():
            for s in lst:
                # Fail-closed: only allowlisted supported handlers (never invent chance=1).
                if getattr(s, "supported", False) and s.damage and 0 < s.chance <= 1:
                    rad = max([r for r in s.radius if r and r <= 2000], default=0.0)
                    pool = getattr(s, 'primary', None) or s.damage
                    i = max(range(len(s.damage)), key=s.damage.__getitem__)
                    primary = max(pool) if pool else s.damage[i]
                    sec = max(s.secondary) if getattr(s, 'secondary', None) else 0.0
                    lo = s.lo[i] if getattr(s, 'lo', None) and i < len(s.lo) else 1.0
                    hi = s.hi[i] if getattr(s, 'hi', None) and i < len(s.hi) else 1.0
                    dtype = s.damage_type[i] if getattr(s, 'damage_type', None) and i < len(s.damage_type) else None
                    sec_type = (s.secondary_type[s.secondary.index(sec)]
                                if sec and getattr(s, 'secondary_type', None) and len(s.secondary_type) == len(s.secondary)
                                else None)
                    _S[unit] = ProcSkill(unit, s.chance, primary, rad, bool(s.spell[i]) if i < len(s.spell) else False, sec,
                                         float(lo), float(hi), 0.0, False, dtype, sec_type)
        from ordr.trait_skills import trait_procs
        for unit, proc in trait_procs(1).items():
            _S.setdefault(unit, proc)
        _S.update(SCRIPT_PROCS)
    return _S


def expected_proc_dps(unit: str, cd: float, targets_aoe: float = 3.0) -> float:
    s = skills().get(unit)
    if not s:
        return 0.0
    mean = (s.lo + s.hi) / 2.0
    return s.chance * (s.damage * mean + s.flat) * (targets_aoe if s.radius else 1.0) / max(cd, 0.01)


def armor_reduces(damage_type: str | None) -> bool:
    """True only for the physical damage types WC3 scales by armor (see :18251-18252, :35392-35393).

    A type the extractor did not decode (None) is treated as armor-reduced - the fail-closed direction,
    since that under-rates the army - and remains visible as the undecoded remainder.
    """
    return damage_type is None or damage_type in ARMOR_REDUCED_TYPES


def proc_amount(amount: float, spell: bool, armor: float, config, damage_type: str | None = None) -> float:
    from ordr.episode import armor_mult  # runtime import avoids module initialization cycle
    if getattr(config, 'armor_track', 'on') == 'legacy-all-procs':
        return amount * armor_mult(armor)  # pre-fix model, kept only to reproduce archived numbers
    bypass = config.armor_track == 'optimistic-e9' and spell
    if bypass:
        return amount
    # Faithful path (default): the map forwards its own DAMAGE_TYPE_* to the native (aVo :4479-4483,
    # IHo :5325-5329) and WC3 applies armor to physical damage only.
    return amount * (armor_mult(armor) if armor_reduces(damage_type) else 1.0)

def proc_area_damage(skill, armors, config, state=None):
    """roll_once skills: one factor per proc (IHo :5326 yto once), amount = damage*factor + flat for every unit."""
    if state is None:
        factor = (skill.lo + skill.hi) / 2.0
    else:
        from ordr.combat import rolled_factor
        factor = rolled_factor(skill.lo, skill.hi, state)
    return [proc_amount(skill.damage * factor + skill.flat, skill.spell, arm, config, skill.damage_type) for arm in armors]


def proc_combat_damage(skill: ProcSkill, armor: float, config, state=None) -> float:
    if state is None:
        factor = (skill.lo + skill.hi) / 2.0
    else:
        from ordr.combat import rolled_factor
        factor = rolled_factor(skill.lo, skill.hi, state)
    return proc_amount(skill.damage * factor, skill.spell, armor, config, skill.damage_type)


def proc_type_census() -> dict:
    """How the modelled procs split by the map's literal damage type (undecoded = armour-scaled remainder)."""
    out = {'universal': 0, 'normal': 0, 'undecoded': 0}
    for skill in skills().values():
        if armor_reduces(skill.damage_type):
            out['undecoded' if skill.damage_type is None else 'normal'] += 1
        else:
            out['universal'] += 1
    return out
