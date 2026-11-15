"""Step38: game clock for map ability cast times (w3a acas), caster cast points (w3u ucpt) and cooldowns (w3a acdn).

Map half (war3map.w3a / war3map.w3u / script): every handler below is a Kdt(12, ability, ...) registration, and Kdt(12)
handlers are dispatched by gdt :53120-:53122 from a trigger on EVENT_PLAYER_UNIT_SPELL_EFFECT (:85466-:85467,
Yb=gdt :79185). So the script effect runs at the engine's SPELL_EFFECT moment, not at the moment the order is given.
Casters: the unit itself for sell/recycle/trait/reroll (its w3u ucpt); wW[p]=CreateUnit(..,'H0C4',..) :36411 for search
(A05D in H0C4 uabi), wildcard A09C (FXo :69773-:69780) and trait_engineering A0VD (UnitAddAbility(wW,A0VD) :5722);
the exchange shop h0BU (uabi holds A0CI/A0DB/A0EZ/A0IY/A0JR/A0BV/A0MA); sell_ship h060 (uabi A0BB).

Engine half (engine-external, labelled; see ENGINE_EXTERNAL and docs/engine-external-evidence.md):
  * CHANNEL fires before the ability's Casting Time (acas); 'begins casting' after it; the caster then plays its
    Cast Point (ucpt) and SPELL_EFFECT fires: effect time = order + acas + ucpt.
  * the cooldown starts at SPELL_EFFECT.
  * a stop/move order before SPELL_EFFECT cancels the cast (no effect, no cooldown).
  * a field the map does not override takes the base game-data value (BASE_SLK, from a public game-data mirror).
Model residuals (engine runtime only, stated):
  * the base-data mirror is not Reforged-labelled (values checked: every cast-relevant base value used is listed).
  * backswing (castbsw) after the effect is not modelled (it does not move the effect or the cooldown).
  * a new cast by the same caster replaces its pending cast (order replacement); queued (shift) orders are not modelled.
  * walking into cast range (exchange aran 700) is not modelled: the shop casts in place.
"""
from __future__ import annotations

from functools import lru_cache

BASE_SLK_URL = ('https://raw.githubusercontent.com/theQuazz/wc3-devkit/d1d0ba87bab4d41829198f1e3bd0488c272e8c54/'
                'tools/widgetizer/Input/')
# Base values for every field the map leaves un-overridden on a modelled caster/ability. '-' cells read as 0.
BASE_SLK = {
    'ability_cast1': {'AHpx': 0.0, 'ANcl': 0.0, 'AHta': 0.0, 'Arsg': 0.0, 'ANsg': 0.0, 'AHtc': 0.0, 'AAns': 0.0},
    'unit_castpt': {'Hvwd': 0.3, 'ewsp': 0.0, 'hbla': 0.0, 'hfoo': 0.3, 'hhou': 0.0, 'hpea': 0.3, 'hrif': 0.3,
                    'hvlt': 0.0, 'ncp2': 0.0, 'ndog': 0.0, 'nfgo': 0.5, 'nfro': 0.0, 'nrac': 0.0, 'ogru': 0.3,
                    'otbk': 0.0, 'ushd': 0.5},
}

ENGINE_EXTERNAL = (
    {'url': 'https://www.hiveworkshop.com/threads/casting-events-guide.228472/ (Casting Events Guide, Starquizer, 2013; comment Map Designer 2019-05-12)',
     'quote': 'I learned from this tutorial that (Begins Channeling an ability) takes effect before cast time, while (begins '
              'casting an ability) only takes effect after cast time has already finished.',
     'residual': 'Casting Time (acas) precedes the spell-effect event',
     'version': 'not stated by the source (community test map; behaviour reported unchanged through Reforged)'},
    {'url': 'https://www.hiveworkshop.com/threads/casting-events-guide.228472/',
     'quote': '2) Stop Order: This immediately stops/cancels the spell casting and can be issued at any time after "Begins '
              'Channeling" and before "Finishes Casting"',
     'residual': 'a stop/move order on the caster cancels a pending cast',
     'version': 'not stated by the source'},
    {'url': 'https://www.hiveworkshop.com/threads/unit-immobilized-after-using-custom-ability.353857/ (post by Uncle, 2024-05-15)',
     'quote': 'Stage 1: A unit Begins casting an ability. The unit has begun playing it\'s cast animation, mana cost hasn\'t '
              'been spent yet, cooldown hasn\'t started yet, and none of the effects of the ability have actually executed. '
              'The time spent doing this is tied directly to a unit\'s Art - Animation - Cast Point field.',
     'residual': 'the caster Cast Point (ucpt) elapses between begins-casting and the spell effect',
     'version': 'Reforged-era thread (2024); patch not stated'},
    {'url': 'https://www.hiveworkshop.com/threads/unit-immobilized-after-using-custom-ability.353857/ (post by Uncle, 2024-05-15)',
     'quote': 'Stage 2: A unit Starts the effect of an ability. The unit has finished it\'s cast animation, the mana cost has '
              'been spent, the cooldown has started, and the effects of the ability SHOULD take place.',
     'residual': 'the cooldown (acdn) starts at the spell-effect event',
     'version': 'Reforged-era thread (2024); patch not stated'},
    {'url': BASE_SLK_URL + 'AbilityData.slk (column Cast1) and UnitWeapons.slk (column castpt)',
     'quote': 'AbilityData.slk Cast1: AHpx 0, ANcl 0, AHta 0; UnitWeapons.slk castpt: Hvwd 0.3, hfoo 0.3, hpea 0.3, '
              'hrif 0.3, ogru 0.3, nfgo 0.5, ushd 0.5, ewsp 0',
     'residual': 'base values for fields the map does not override',
     'version': 'game-data mirror, patch not labelled (not verified against Reforged CASC data)'},
)

SELL_ABILITY = {'common': 'A09G', 'uncommon': 'A0B8', 'special': 'A0BA', 'rare': 'A0B9', 'loot': 'A080'}
# named casters -> map unit raw id (see module docstring for the map lines)
NAMED_CASTER_RAW = {'wW': 'H0C4', 'exchange': 'h0BU', 'sell_ship': 'h060'}


@lru_cache(None)
def _w3a():
    from ordr.data_skills import read_w3a
    return read_w3a()


@lru_cache(None)
def ability_times(ability: str, level: int = 1) -> tuple:
    """(acas, acdn, sources): w3a override, else the base ability's BASE_SLK value."""
    rec = _w3a().get(ability)
    base = rec[0] if rec else None
    fields = rec[1] if rec else {}
    out, src = [], []
    for fid in ('acas', 'acdn'):
        v = fields.get((fid, level), fields.get((fid, 1)))
        if v is not None:
            out.append(float(v)); src.append(f'{ability} {fid}={float(v):g} (war3map.w3a)')
        elif fid == 'acas' and base in BASE_SLK['ability_cast1']:
            out.append(BASE_SLK['ability_cast1'][base]); src.append(f'{ability} acas: base {base} Cast1 (engine-external SLK)')
        else:
            out.append(0.0); src.append(f'{ability} {fid}: not overridden, base {base} not tabled -> 0')
    return out[0], out[1], tuple(src)


@lru_cache(None)
def _w3u_base():
    """new raw -> original (base) raw, from war3map.w3u custom table headers."""
    import struct
    from ordr.objects import UNPACK, _read_string
    d = (UNPACK / 'war3map.w3u').read_bytes()
    pos, out = 4, {}
    for _ in range(2):
        n = struct.unpack_from('<I', d, pos)[0]; pos += 4
        for _ in range(n):
            orig = d[pos:pos + 4].decode('latin1'); new = d[pos + 4:pos + 8].decode('latin1'); pos += 8
            m = struct.unpack_from('<I', d, pos)[0]; pos += 4
            for _ in range(m):
                t = struct.unpack_from('<I', d, pos + 4)[0]; pos += 8
                if t == 3:
                    _, pos = _read_string(d, pos)
                else:
                    pos += 4
                pos += 4
            out[new.strip('\x00') or orig] = orig
    return out


@lru_cache(None)
def cast_point(raw: str | None) -> tuple:
    """(seconds, source) for a caster unit raw id: w3u ucpt override, else the base unit's BASE_SLK castpt."""
    if raw is None:
        return 0.0, 'caster unknown -> 0'
    from ordr.episode import _fields
    f = _fields().get(raw, {})
    if 'ucpt' in f:
        return float(f['ucpt']), f'{raw} ucpt={float(f["ucpt"]):g} (war3map.w3u)'
    base = _w3u_base().get(raw, raw)
    if base in BASE_SLK['unit_castpt']:
        return BASE_SLK['unit_castpt'][base], f'{raw} castpt: base {base} (engine-external SLK)'
    return 0.0, f'{raw} castpt: base {base} not tabled -> 0'


def caster_raw(spec, env=None):
    _ability, key, uid, _lvl = spec
    if uid is not None and env is not None:
        for pool in ('army', 'bench', 'held'):
            for a in getattr(env, pool, None) or ():
                if getattr(a, 'uid', None) == uid and hasattr(a, 'raw'):
                    return a.raw
        return None
    return NAMED_CASTER_RAW.get(key)


def cast_delay(spec, env=None) -> tuple:
    """(order->SPELL_EFFECT seconds, acdn, sources) = acas + caster cast point."""
    acas, acdn, src = ability_times(spec[0], spec[3])
    cpt, csrc = cast_point(caster_raw(spec, env))
    return acas + cpt, acdn, src + (csrc,)


def cast_spec(action: str, env=None):
    """(ability, caster_key, caster_uid or None, level) for an action that is a spell cast, else None."""
    if action.startswith('sell:'):
        _, tag, uid = action.split(':', 2)
        return (SELL_ABILITY[tag], int(uid), int(uid), 1) if tag in SELL_ABILITY else None
    if action.startswith('recycle:'):
        uid = int(action.split(':', 1)[1]); return ('A09G', uid, uid, 1)
    if action == 'sell_ship':
        return ('A0BB', 'sell_ship', None, 1)
    if action.startswith('trait:') and '@' in action:
        spell, uid = action.split(':', 1)[1].split('@', 1)
        return (spell, int(uid), int(uid), 1)
    if action.startswith('reroll:'):
        uid = int(action.split(':', 1)[1]); return ('A0YE', uid, uid, 1)
    if action.startswith('wildcard:'):
        return ('A09C', 'wW', None, 1)
    if action.startswith('wildcard_board:'):
        return ('A09C', 'wW', None, 1)   # same ability/caster key, so the 5.0 s acdn is shared
    if action.startswith('exchange:'):
        return (action.split(':', 1)[1], 'exchange', None, 1)
    if action == 'search':
        lvl = 2 if env is not None and getattr(env, 'search_cooldown', None) == 80.0 else 1
        return ('A05D', 'wW', None, lvl)
    if action == 'trait_engineering':
        return ('A0VD', 'wW', None, 1)
    return None
