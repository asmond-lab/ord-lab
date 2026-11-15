"""Trait-point use entry points (특성포인트 = PLAYER_STATE_RESOURCE_FOOD_USED), extracted from the 2.331 map.

Map facts: spell-effect dispatch `TriggerEvaluate(LoadTriggerHandle(RF,12,GetSpellAbilityId()))`; handlers are
registered with `Kdt(12,$spell,var)` + `set var=function F`. A trait-use handler checks FOOD_USED<4 (stop + error),
then raises/adds abilities on the casting unit, removes the cast ability (one-time per unit) and subtracts 4.
Combat effect: the current simulator computes damage per unit TYPE (unit_dps(raw), trait_procs(rank=1)), with no
per-attacker ability levels, so these effects are NOT executable yet -> combat_effect_status unsupported.
"""
from __future__ import annotations

import re
from functools import lru_cache

from ordr.objects import UNPACK

DISPATCH = 'call TriggerEvaluate(LoadTriggerHandle(RF,12,GetSpellAbilityId()))'
SOLD_DISPATCH = 'call TriggerEvaluate(LoadTriggerHandle(RF,13,GetUnitTypeId(GetSoldUnit())))'
H07A_UNITS = ('H0AO', 'H0AP', 'H0AQ', 'H0AR', 'H0AS', 'H0AT', 'H0AU')


def _rc(h):
    return bytes.fromhex(h).decode('latin1')


def _funcs(text):
    funcs, cur = {}, None
    for i, ln in enumerate(text.splitlines(), 1):
        m = re.match(r'function (\w+) takes', ln)
        if m:
            cur = m.group(1); funcs[cur] = {'start': i, 'lines': []}
        elif cur:
            funcs[cur]['lines'].append((i, ln))
    return funcs


def _spenders(funcs):
    return {f: d for f, d in funcs.items() if any('RESOURCE_FOOD_USED)-4' in l for _, l in d['lines'])}


def _registrations(text, table):
    var = {}
    for m in re.finditer(r'set (\w+)=function (\w+)', text):
        var.setdefault(m.group(1), m.group(2))
    regs = {}
    for i, ln in enumerate(text.splitlines(), 1):
        m = re.search(r'call Kdt\(' + str(table) + r',\$([0-9a-fA-F]{8}),(\w+)\)', ln)
        if m and m.group(2) in var:
            regs.setdefault(var[m.group(2)], []).append((_rc(m.group(1)), i, ln.strip()))
    return regs


def extract(text, source, casters_by_ability=None):
    funcs = _funcs(text)
    regs = _registrations(text, 12)
    rows = []
    for f, d in sorted(_spenders(funcs).items()):
        for spell, rline, rsnip in regs.get(f, []):
            body = d['lines']
            cites = [{'source': source, 'line': rline, 'snippet': rsnip}]
            for i, l in body:
                if 'RESOURCE_FOOD_USED)-4' in l or 'RESOURCE_FOOD_USED)<4' in l:
                    cites.append({'source': source, 'line': i, 'snippet': l.strip()})
            joined = '\n'.join(l for _, l in body)
            rows.append({
                'spell': spell, 'handler': f, 'handler_line': d['start'],
                'cost_points': 4 if 'RESOURCE_FOOD_USED)-4' in joined else 'unknown',
                'requires_points_check': 'RESOURCE_FOOD_USED)<4' in joined,
                'inc_abilities': [_rc(x) for x in re.findall(r'IncUnitAbilityLevel\([^,]+,\$([0-9a-fA-F]{8})\)', joined)],
                'add_abilities': [_rc(x) for x in re.findall(r'UnitAddAbility\([^,]+,\$([0-9a-fA-F]{8})\)', joined)],
                'set_abilities': [(_rc(a), int(l)) for a, l in
                                  re.findall(r'SetUnitAbilityLevel\([^,]+,\$([0-9a-fA-F]{8}),(\d+)\)', joined)],
                'disables': [_rc(x) for x in
                             re.findall(r'SetPlayerAbilityAvailable\([^,]+,\$([0-9a-fA-F]{8}),false\)', joined)],
                'creates': [_rc(x) for x in re.findall(r'CreateUnit(?:AtLoc)?\([^,]+,\$([0-9a-fA-F]{8})', joined)],
                'replaces_unit': 'RemoveUnit(' in joined,
                'trigger_executes': re.findall(r'TriggerExecute\((\w+)\)', joined),
                'removes_cast_ability': 'UnitRemoveAbility(GetTriggerUnit(),GetSpellAbilityId())' in joined,
                'casters': sorted((casters_by_ability or {}).get(spell, [])),
                'combat_effect_status': 'unsupported_per_attacker_ability_state',
                'citations': cites,
            })
    rows.sort(key=lambda r: r['spell'])
    return rows


def unregistered(text):
    funcs = _funcs(text)
    regs = _registrations(text, 12)
    return sorted(f for f in _spenders(funcs) if f not in regs)


@lru_cache(maxsize=1)
def _map_text():
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf8', errors='replace')


def _casters():
    from ordr.shop_h062 import _units
    out = {}
    for uid, o in _units().items():
        for a in str(o['fields'].get('uabi', '')).split(','):
            if a.strip():
                out.setdefault(a.strip(), []).append(uid)
    return out


def load_map_rows():
    return extract(_map_text(), 'war3map-recovered.j', _casters())


def dispatch_cited():
    t = _map_text()
    return DISPATCH in t and SOLD_DISPATCH in t


def classify_h07a():
    """h07A sells H0AO..H0AU; each sold callback calls YZo(player, boss raw, label) -> boss challenge summon."""
    t = _map_text()
    var = {m.group(1): m.group(2) for m in re.finditer(r'set (\w+)=function (\w+)', t)}
    funcs = _funcs(t)
    out = {}
    for raw in H07A_UNITS:
        m = re.search(r'call Kdt\(13,\$' + raw.encode('latin1').hex() + r',(\w+)\)', t)
        fn = var.get(m.group(1)) if m else None
        body = '\n'.join(l for _, l in funcs.get(fn, {'lines': []})['lines'])
        y = re.search(r'call YZo\(\w+,\$([0-9a-fA-F]{8}),"([^"]*)"\)', body)
        out[raw] = {'handler': fn, 'boss': _rc(y.group(1)) if y else 'unknown',
                    'label': y.group(2) if y else 'unknown',
                    'system': 'boss_challenge_summon' if y else 'unknown',
                    'gated_by': 'SetPlayerTechMaxAllowed(...,0) per player in timer-start branch (19861-19873)'}
    return out
