"""히든미션 unlock rule and exact destructable HP (war3map.w3b), cited from war3map-recovered.j.

The map's own hidden gate -- the one the missions are actually behind -- is the 포네그리프 해독
("decipher the poneglyph") ritual, not army absence:

  - `iEt` (:7686-:7696) is called when the shared-mission counter `UO` reaches 7 (`if UO>=7 then ... call iEt()`,
    :7732-:7734).  It prints "모든 공유 미션을 클리어하셨습니다." then "|cffF15F5F[히든미션]|r '포네그리프 해독'이
    해금되었습니다." and sets `jj=true`.  `jj` is false at start (:727 declares it; it is cleared again on a failed
    decode :6109) and is written nowhere else.
  - `xao` (:77108-:77160) is the glyph-region enter handler: `if nj or(not jj) then return` (:77111) -- so the
    ritual needs all shared missions cleared and no ritual already running.  It then rejects a unit that still
    carries any of eight "decode" abilities (:77118: A080, A0B9, A0BB, A0BA, A09G, A17T, A0B8, A800) and rejects
    a locust (`Aloc`) unit (:77124).  On acceptance the unit is paused (:77140) and a one-shot timer runs 50 s
    with the 해석자 upgrade (`JO`, :77149-:77152) or 150 s without it (:77153-:77155).
  - success/failure is decided when the timer fires: `Aao` (:6060-:6093) prints 성공 and pays 1 berry to every
    connected player when `not Pp` (:6069-:6078); the else branch (:6110-:6129) prints 실패/중단.

The historical env track `legacy-full-army-absence` (FidelityConfig.hidden_track) is NOT this rule and has no
citation in the map: whole-army-absence-for-one-round appears in no handler.  It stays explicitly uncited
(ordr.fidelity says so too); `hidden.py` does not use it.

Destructable HP: war3map.w3b carries the map's destructable overrides.  The three hidden destructables are
created by CreateDestructable in the script (`B005` bell :? , `B004` door, `B008` ghost ship) and their
`bhps` rows in w3b are 6500000 / 300000000 / 10000, i.e. exactly the HIDDEN_TARGETS constants.  `w3b` is
read here rather than trusted from episode.py.

Pathing to the remote hidden rects remains engine-external (no citable Reforged navmesh/collision semantics;
docs/engine-external-evidence.md Step42 records the same for move_stop), so that residual stays partial.
"""
from __future__ import annotations

import struct

from ordr.objects import UNPACK

GLYPH_ABILITIES = ('A080', 'A0B9', 'A0BB', 'A0BA', 'A09G', 'A17T', 'A0B8', 'A800')  # xao :77118
GLYPH_LOCUST = 'Aloc'        # xao :77124 ($416c6f63)
GLYPH_DURATION = 150.0       # :77155 장기 해독
GLYPH_DURATION_FAST = 50.0   # :77152 '포네그리프 해석자' upgrade
SHARED_MISSIONS_REQUIRED = 7  # :7732 `if UO>=7 then call iEt()`
LEGACY_ARMY_ABSENCE = 'uncited'  # no handler; see module docstring and ordr.fidelity
PATHING_EVIDENCE = 'engine-external: docs/engine-external-evidence.md Step42 (navmesh/collision uncited)'

CITATIONS = {
    'unlock': 'call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,10.,"|cffF15F5F[히든미션]|r \'포네그리프 해독\'이 해금되었습니다.")',
    'unlock_flag': 'set jj=true',
    'shared_count': 'if UO>=7 then',
    'gate': 'if nj or(not jj) then',
    'ability_reject': 'call DisplayTimedTextToPlayer(sao,0.,0.,5.,"|cffF15F5F[시스템]|r 이 유닛은 포네그리프를 해독할 능력이 부족합니다.")',
    'locust_reject': 'elseif GetUnitAbilityLevel(Iao,$416c6f63)>0 then',
    'duration_fast': 'call TimerStart(Sj,50.,false,rV)',
    'duration_slow': 'call TimerStart(Sj,150.,false,rV)',
    'success_berry': 'set gE[Nao]=gE[Nao]+1',
}


def hidden_unlocked(shared_missions_cleared: int) -> bool:
    """jj is set once the 7 shared missions are cleared (:7732-:7735)."""
    return int(shared_missions_cleared) >= SHARED_MISSIONS_REQUIRED


def glyph_duration(has_decoder_upgrade: bool) -> float:
    """50 s with '포네그리프 해석자', otherwise 150 s (:77149-:77155)."""
    return GLYPH_DURATION_FAST if has_decoder_upgrade else GLYPH_DURATION


def glyph_gate(*, unlocked: bool, in_progress: bool, abilities=(), locust: bool = False) -> dict:
    """xao :77108-:77160 admission decision.  Returns {'allowed', 'reason', 'duration'}."""
    if not unlocked:
        return {'allowed': False, 'reason': 'shared_missions_not_cleared', 'duration': None}
    if in_progress:
        return {'allowed': False, 'reason': 'glyph_in_progress', 'duration': None}
    ab = set(abilities or ())
    if ab & set(GLYPH_ABILITIES):
        return {'allowed': False, 'reason': 'unit_has_decode_ability', 'duration': None}
    if locust or GLYPH_LOCUST in ab:
        return {'allowed': False, 'reason': 'locust', 'duration': None}
    return {'allowed': True, 'reason': 'decode_started', 'duration': GLYPH_DURATION}


def glyph_success(unit_alive: bool) -> dict:
    """Aao :6063 `if Cj!=null and Npo(Cj) then` success branch, else :6110 failure."""
    return {'success': bool(unit_alive),
            'berries_per_connected': 1 if unit_alive else 0,
            'line': 'Aao :6060-:6078'}


# --- war3map.w3b: destructable object overrides -------------------------------------------------------------
def _read_string(data: bytes, pos: int):
    end = data.find(b'\x00', pos)
    if end < 0:
        raise ValueError('unterminated w3b string')
    return data[pos:end].decode('latin1'), end + 1


def read_object_fields(data: bytes) -> dict:
    """w3b (and the same layout as w3d): version, two tables; entry = oldid,newid,modcount,mods.

    Mod = id(4) + type(int) + value(4) + end(4); type 0=int, 1/2=float, 3=string (:same as w3u).
    """
    if len(data) < 8:
        raise ValueError('truncated w3b')
    _ver = struct.unpack_from('<i', data, 0)[0]
    pos = 4
    out: dict[str, dict] = {}
    for _table in range(2):
        count = struct.unpack_from('<I', data, pos)[0]
        pos += 4
        for _ in range(count):
            _old = data[pos:pos + 4].decode('latin1')
            new = data[pos + 4:pos + 8].decode('latin1')
            pos += 8
            mods = struct.unpack_from('<I', data, pos)[0]
            pos += 4
            fields: dict = {}
            for _mod in range(mods):
                fid = data[pos:pos + 4].decode('latin1')
                ftype = struct.unpack_from('<I', data, pos + 4)[0]
                pos += 8
                if ftype == 0:
                    value = struct.unpack_from('<I', data, pos)[0]
                    pos += 4
                elif ftype in (1, 2):
                    value = struct.unpack_from('<f', data, pos)[0]
                    pos += 4
                elif ftype == 3:
                    value, pos = _read_string(data, pos)
                else:
                    raise ValueError(f'unknown w3b field type {ftype} for {fid}')
                pos += 4
                fields[fid] = value
            out[new] = fields
    if pos != len(data):
        raise ValueError(f'w3b parse stopped at {pos}, file is {len(data)}')
    return out


def destructables(data: bytes | None = None) -> dict:
    if data is None:
        data = (UNPACK / 'war3map.w3b').read_bytes()
    return read_object_fields(data)


def destructable_hp(raw: str, data: bytes | None = None) -> float:
    """`bhps` override; the map stores it as type-2 real (B004/B005/B008/B009 are all overridden)."""
    rows = destructables(data)
    if raw not in rows or 'bhps' not in rows[raw]:
        raise KeyError(f'{raw} has no bhps row in war3map.w3b')
    return float(rows[raw]['bhps'])


def hidden_destructable_hp() -> dict:
    """The hidden destructable targets with their w3b HP (script creation ids from episode.HIDDEN_UNITS)."""
    return {raw: destructable_hp(raw) for raw in ('B004', 'B005', 'B008')}
