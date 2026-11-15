"""Per-unit identity and ability-level state, and the trait-use actions (trait:<spell>@<uid>).

Identity (episode-scoped): make_attacker builds units with uid 0. EpisodeEnv assigns ids from its own counter
(assign_ids) in army order before every observe/mask/step, so the same seed + same action trace gives the same
ids, two envs never share a counter, and deepcopy branches carry their own counter. uid 0 is never a target.
A removed unit (fusion, sale, reset) loses its object and its state; fused/created units are new objects with
new ids, so ability state never moves to another unit type.

Trait use (map-verified, all three): FOOD_USED<4 -> stop; else IncUnitAbilityLevel on GetTriggerUnit() for the
listed abilities, remove the cast ability, FOOD_USED-4. Base level 1 only from w3u `uabi`.

Combat EFFECT is a separate question (TRAIT_EFFECT):
  A0RN/h05C: script-verified proc chance scaling only (xQo, war3map-recovered.j:76918:
             `Mto(1,1000)<=75+25*(GetUnitAbilityLevel(A0NR)-1)`): 7.5% -> 10%. A0NS level 2 adds an hft(450)
             group effect in mQo (:60718) that is NOT modelled.
  A0SF/h04A: unverified. XHt (:32906) runs nF=yHt (lvl2) instead of CF=KHt (lvl1). KHt: aVo 1.85M+3%maxHP,
             scale 1.5; yHt: aVo 2.22M+3.5%maxHP, scale 0.75 (+ hft(625) callbacks). The tooltip table's
             1.85M->2.22M with scale 1 disagrees with the script, so the default track applies no change.
  A12I/H0B4: unverified. mno (:61136) switches DN=Mno->wN=Tno (10%) and yN=Zno->bN=uno (life counter >=40,
             deterministic every 40 attacks) with LoadReal multipliers not traced. Default track: no change.
Default (trait_effect_track='verified') exposes only traits whose effect is at least partly script-verified
and applies only that verified part. 'tooltip-experimental' uses trait_skills.trait_procs(2) (unverified).
"""
from __future__ import annotations

import dataclasses
import re

SUPPORTED_TRAITS = {
    'A0RN': ('h05C', ('A0NS', 'A0NR'), 'A0NR'),  # HFo, war3map-recovered.j:14447
    'A0SF': ('h04A', ('A0SD',), 'A0SD'),          # PHt, war3map-recovered.j:24061
    'A12I': ('H0B4', ('A10E', 'A10F'), 'A10E'),   # kno, war3map-recovered.j:57159
}
TRAIT_EFFECT = {
    'A0RN': {'status': 'partial_script_verified', 'chance_per_mille': (75, 25),
             'cite': 'xQo war3map-recovered.j:76918 if QQo<=75+25*(GetUnitAbilityLevel(BFo,$41304e52)-1)',
             'unmodelled': ['A0NS lvl2 hft(450) group effect (mQo :60718)',
                            'base proc model radius 850 vs script UnitDamagePointLoc 650; IHo 850000*(1..1.5) missing (rank-independent)']},
    'A0SF': {'status': 'unverified', 'cite': 'XHt :32906 -> KHt :18125 (lvl1) / yHt :78012 (lvl2)'},
    'A12I': {'status': 'unverified', 'cite': 'mno :61136 -> Mno/Tno (10%), Zno/uno (life>=40)'},
}
TRAIT_EFFECT_TRACKS = ('verified', 'tooltip-experimental')
TRAIT_COST_POINTS = 4
PROVENANCE = {
    'identity': 'episode-scoped uid assigned by EpisodeEnv in army order; not a WC3 handle id',
    'state_change': 'map-verified (points check, IncUnitAbilityLevel on trigger unit, remove cast ability, -4)',
    'effect': {k: v['status'] for k, v in TRAIT_EFFECT.items()},
    'cast_timing': 'instant on step (cast time/mana/cooldown not modelled; experimental)',
}

_P2 = None


def _rank2():
    global _P2
    if _P2 is None:
        from ordr.trait_skills import trait_procs
        _P2 = trait_procs(2)
    return _P2


def assign_ids(army, next_id: int) -> int:
    """Give every uid-0 unit the next episode id (army order). Rejects shared objects / duplicate ids."""
    seen = set()
    for a in army:
        if a.uid:
            if a.uid in seen:
                raise RuntimeError(f'duplicate unit id {a.uid} in army (same object twice or copied unit)')
            seen.add(a.uid)
    for a in army:
        if not a.uid:
            a.uid = next_id
            next_id += 1
    return next_id


def spells_for_track(track: str):
    if track not in TRAIT_EFFECT_TRACKS:
        raise ValueError(f'unknown trait effect track {track!r}')
    if track == 'tooltip-experimental':
        return tuple(SUPPORTED_TRAITS)
    return tuple(s for s in SUPPORTED_TRAITS if TRAIT_EFFECT[s]['status'] != 'unverified')


def _spell_of(raw):
    return next((s for s, v in SUPPORTED_TRAITS.items() if v[0] == raw), None)


def ability_level(attacker, ability) -> int:
    return (attacker.ability_levels or {}).get(ability, 1)


def attacker_skill(attacker, skills_table, track='verified'):
    """Proc for this attacker: the type-level skill unless its own ability state changes it (track-dependent)."""
    if not attacker.ability_levels:
        return skills_table.get(attacker.raw)
    spell = _spell_of(attacker.raw)
    if spell is None:
        return skills_table.get(attacker.raw)
    lv = ability_level(attacker, SUPPORTED_TRAITS[spell][2])
    if lv < 2:
        return skills_table.get(attacker.raw)
    if track == 'tooltip-experimental':
        return _rank2().get(attacker.raw)
    eff = TRAIT_EFFECT[spell]
    base = skills_table.get(attacker.raw)
    if eff['status'] == 'unverified' or base is None:
        return base
    a, b = eff['chance_per_mille']
    return dataclasses.replace(base, chance=(a + b * (lv - 1)) / 1000.0)


def can_use(attacker, spell, points, track='verified') -> bool:
    spec = SUPPORTED_TRAITS.get(spell)
    return bool(spec and spell in spells_for_track(track) and attacker.uid > 0 and attacker.raw == spec[0]
                and points >= TRAIT_COST_POINTS and spell not in (attacker.removed or ()))


def apply_trait(attacker, spell) -> None:
    caster, incs, _proc = SUPPORTED_TRAITS[spell]
    assert attacker.raw == caster
    lv = dict(attacker.ability_levels or {})
    for a in incs:
        lv[a] = lv.get(a, 1) + 1
    attacker.ability_levels = lv
    attacker.removed = frozenset(set(attacker.removed or ()) | {spell})


def handler_ok(text: str, spell: str, start_line: int) -> bool:
    """The handler body raises abilities on the trigger unit only, removes the cast ability, and spends 4."""
    lines = text.split('\n')[start_line - 1:]
    end = next(i for i, l in enumerate(lines) if l.startswith('endfunction'))
    body = '\n'.join(lines[:end])
    if 'CreateUnit' in body or 'RemoveUnit(' in body:
        return False
    trig = set(re.findall(r'(?:local unit |set )(\w+)=GetTriggerUnit\(\)', body))
    incs = re.findall(r'IncUnitAbilityLevel\((\w+(?:\(\))?),\$([0-9a-f]{8})\)', body)
    ok_target = all(t in trig or t == 'GetTriggerUnit()' for t, _ in incs)
    raw_hex = spell.encode('latin1').hex()
    removes = 'UnitRemoveAbility(' in body and (f'${raw_hex})' in body or 'GetSpellAbilityId())' in body)
    got = tuple(bytes.fromhex(h).decode('latin1') for _, h in incs)
    return ok_target and removes and 'RESOURCE_FOOD_USED)-4' in body and set(got) == set(SUPPORTED_TRAITS[spell][1])


def unsupported_reasons(rows, text):
    """Specific reason per map trait-use row that is not in SUPPORTED_TRAITS (fail closed)."""
    from ordr.skills import skills
    from ordr.trait_skills import TRAIT_SKILLS, RANK2_UNRESOLVED, trait_procs
    p1, p2 = trait_procs(1), trait_procs(2)
    out = {}
    for r in rows:
        s = r['spell']
        if s in SUPPORTED_TRAITS:
            continue
        lines = text.split('\n')[r['handler_line'] - 1:]
        body = '\n'.join(lines[:next(i for i, l in enumerate(lines) if l.startswith('endfunction'))])
        reasons = []
        if 'CreateUnit' in body or 'RemoveUnit(' in body:
            reasons.append('replaces_unit')
        if not r['inc_abilities']:
            reasons.append('adds_ability_without_level_model' if r['add_abilities'] else 'no_ability_change_parsed')
        for c in r['casters']:
            if not any((c, a) in TRAIT_SKILLS for a in r['inc_abilities']):
                reasons.append(f'{c}:no_rank_model')
            elif c not in p1:
                reasons.append(f'{c}:no_proc_in_model')
            elif skills().get(c) != p1.get(c):
                reasons.append(f'{c}:extract_proc_overrides_trait_proc')
            elif any((c, a) in RANK2_UNRESOLVED for a in r['inc_abilities']):
                reasons.append(f'{c}:rank2_unresolved')
            elif p1.get(c) == p2.get(c):
                reasons.append(f'{c}:rank2_proc_identical_in_model')
            else:
                reasons.append(f'{c}:proc_ability_not_verified')
        out[s] = sorted(set(reasons)) or ['unclassified']
    return out


def has_ability(attacker, ability) -> bool:
    """Observable ability presence (Step 19): removed overlay wins (no static resurrection), then script-granted
    overlay (UnitAddAbility), then static w3u uabi baseline. A stored level 0 counts as absent (MODEL: the source only
    tests GetUnitAbilityLevel(...)>0). Presence only - effects are modelled separately."""
    if ability in (attacker.removed or ()):
        return False
    if (attacker.ability_levels or {}).get(ability, None) == 0:
        return False
    if ability in (attacker.abilities or ()):
        return True
    from ordr.episode import _fields
    return ability in str(_fields().get(attacker.raw, {}).get('uabi', '')).split(',')
