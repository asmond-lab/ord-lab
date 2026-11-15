"""Trait-point upgrades decoded from the 2.331 map.

Each entry is (unit, ability, levels, numeric changes between rank 1 and rank 2). The numbers come from the
w3a tooltips (aub1 level 1 vs level 2) reached through the 특성포인트 handlers that call IncUnitAbilityLevel.
Rank-1 to rank-2 text is the map's own strengthening statement; entries with no numeric change are skills whose
ranks differ only in unstated values and stay unresolved."""

from __future__ import annotations

TRAIT_UPGRADES = (
    ('h0CJ', 'A1BH', 2, ()),
    ('h08O', 'A174', 2, ()),
    ('h084', 'A0UA', 2, ()),
    ('h07I', 'A0RM', 2, (('6.25', '8'), ('20', '100'))),
    ('h07I', 'A0RO', 2, (('1.25', '1.5'), ('415', '475'))),
    ('h05E', 'A19Q', 2, ()),
    ('h05C', 'A0NR', 2, (('35', '40'), ('7.5', '10'), ('437', '4374'))),
    ('h05C', 'A0NS', 2, ()),
    ('h059', 'A0HT', 2, ()),
    ('h057', 'A0L9', 2, (('3', '4'),)),
    ('h057', 'A0LE', 10, ()),
    ('h057', 'A0LC', 2, ()),
    ('h04Q', 'A0RX', 2, ()),
    ('h04Q', 'A0RY', 2, (('70', '40'),)),
    ('h04Q', 'A0RZ', 2, ()),
    ('h04G', 'A0QS', 2, (('0.7', '0.9'), ('940', '99'))),
    ('h04F', 'A0IH', 2, ()),
    ('h04F', 'A0IN', 2, (('25', '50'), ('70', '180'))),
    ('h04F', 'A0IP', 2, ()),
    ('h04E', 'A0LZ', 2, ()),
    ('h04D', 'A0KF', 2, (('475', '500'), ('9100', '9125'), ('20', '25'))),
    ('h04C', 'A0SN', 2, (('650', '0.65'), ('15', '650'), ('5', '15'), ('600', '5'), ('5', '1200'), ('2.5', '12'))),
    ('h04A', 'A0SD', 2, ()),
    ('H0CO', 'A1CV', 2, ()),
    ('H0BX', 'A0V8', 2, ()),
    ('H0B4', 'A10F', 2, (('500', '650'), ('9444', '9200'))),
    ('H0B4', 'A10E', 2, (('350', '450'), ('930', '960'))),
    ('H0B2', 'A0X4', 2, ()),
    ('H09H', 'A04S', 2, (('20', '22.5'),)),
    ('H09H', 'A04U', 2, (('5', '5.5'),)),
    ('H09H', 'A04T', 2, (('15', '16'),)),
    ('H097', 'A0ZG', 2, ()),
    ('H097', 'A0FR', 2, (('70', '80'),)),
    ('H096', 'A0IZ', 2, (('3', '2'),)),
    ('H096', 'A0KD', 2, ()),
    ('H095', 'A0HG', 2, ()),
    ('H090', 'A0HS', 2, (('17.5', '22.5'),)),
    ('H090', 'A0D0', 2, ()),
    ('H08V', 'A0I4', 2, (('400', '300'), ('943', '940'), ('1', '4374'), ('1.5', '940'))),
    ('H05N', 'A0JG', 2, ()),
    ('H05N', 'A0C8', 2, (('935', '9'), ('2500', '40'), ('600', '3500'))),
)


def by_unit(unit: str) -> list[tuple]:
    return [row for row in TRAIT_UPGRADES if row[0] == unit]


# ---------------------------------------------------------------------------------------------------------------------
# Step43 lane E: every 특성포인트 handler, not only the three with a decoded proc.
#
# The map has 60 `Kdt(12,$spell,handler)` trait-use rows (trait_use.load_map_rows). Every one of them shares the same
# deterministic body: FOOD_USED<4 -> stop; otherwise IncUnitAbilityLevel on GetTriggerUnit() for the listed abilities,
# UnitAddAbility for the listed additions, UnitRemoveAbility(GetTriggerAbilityId()) and FOOD_USED-4. There is no RNG
# in a trait-use handler. TRAIT_HANDLERS pins the state transition per row to the handler's own line; the combat
# effect of the granted ability stays with the ability/proc model (trait_skills.TRAIT_SKILLS), not with this action.
# ---------------------------------------------------------------------------------------------------------------------

TRAIT_COST_POINTS = 4


def _handlers():
    """{spell: row} from the map itself (trait_use reads Kdt(12) + FOOD_USED-4 bodies)."""
    from ordr import trait_use

    out = {}
    for r in trait_use.load_map_rows():
        out[r['spell']] = {
            'spell': r['spell'],
            'handler': r['handler'],
            'handler_line': r['handler_line'],
            'casters': frozenset(r['casters']),
            'inc': tuple(r['inc_abilities']),
            'add': tuple(r['add_abilities']),
            'set': tuple((a, int(v)) for a, v in r['set_abilities']),
            'disables': tuple(r['disables']),
            'creates': tuple(r['creates']),
            'replaces_unit': bool(r['replaces_unit']),
            'trigger_executes': tuple(r['trigger_executes']),
            'removes_cast': bool(r['removes_cast_ability']),
            'citations': tuple(r['citations']),
        }
    return out


_HANDLERS = None


def handlers() -> dict:
    global _HANDLERS
    if _HANDLERS is None:
        _HANDLERS = _handlers()
    return _HANDLERS


def handler(spell: str):
    return handlers().get(spell)


def spells() -> tuple:
    return tuple(sorted(handlers()))


def can_use(attacker, spell: str, points: int) -> bool:
    """Map gate only: the caster carries the spell and FOOD_USED >= 4 (djo :30411)."""
    h = handler(spell)
    return bool(h and attacker.uid > 0 and attacker.raw in h['casters'] and points >= TRAIT_COST_POINTS
                and spell not in (attacker.removed or ()))


def apply_use(attacker, spell: str) -> dict:
    """Exact handler body: Inc/Set/Add on the caster, remove or disable the cast, spend 4.

    Rows that recreate the unit (`RemoveUnit`+`CreateUnit`, cSo/hbt) or create a unit (EZt/iTo) return the plan's
    `replaces_unit`/`creates` fields for the caller; the attacker object itself keeps its ability state here.
    """
    h = handler(spell)
    if h is None:
        raise KeyError(f'not a map trait-use spell: {spell}')
    if attacker.raw not in h['casters']:
        raise ValueError(f'{attacker.raw} does not carry trait spell {spell}')
    lv = dict(attacker.ability_levels or {})
    for a in h['inc']:
        lv[a] = lv.get(a, 1) + 1
    for a, v in h['set']:
        lv[a] = v
    if lv:
        attacker.ability_levels = lv
    if h['add']:
        attacker.abilities = frozenset(set(attacker.abilities or ()) | set(h['add']))
    if h['removes_cast'] or spell in h['disables']:
        attacker.removed = frozenset(set(attacker.removed or ()) | {spell})
    return {'spell': spell, 'handler': h['handler'], 'handler_line': h['handler_line'],
            'inc': h['inc'], 'add': h['add'], 'set': h['set'], 'disables': h['disables'],
            'creates': h['creates'], 'replaces_unit': h['replaces_unit'],
            'trigger_executes': h['trigger_executes'], 'cost_points': TRAIT_COST_POINTS}


def effect_status(spell: str) -> str:
    """'rank_model' when trait_skills decodes the granted ability, else 'state_only' (ability grant only)."""
    from ordr.trait_skills import TRAIT_SKILLS

    h = handler(spell)
    if h is None:
        return 'unknown'
    return 'rank_model' if any((c, a) in TRAIT_SKILLS for c in h['casters'] for a in h['inc'] + h['add']) else 'state_only'
