"""KC[p] 도움소 helper (h08A, b9o :36423: created at game start per player, Avul, no attack -> NOT an army unit).
Pure state: static w3u uabi baseline + overlay (levels/added/removed). Removed abilities never fall back to static.
Only CPo (:5508-:5572) writes KC abilities in the script. KC casts / mana (:22165, :25510) are NOT modelled."""
from __future__ import annotations

import struct

from ordr.objects import UNPACK

RAW = 'h08A'
SOURCE = 'b9o :36423 CreateUnit(Player(p),h08A, wW x, wW y-1200)'


def _base():
    from ordr.episode import _fields
    return tuple(a for a in str(_fields()[RAW].get('uabi', '')).split(',') if a and a != 'Avul')


def initial():
    return {'levels': {}, 'added': (), 'removed': ()}


def abilities(s):
    return frozenset((set(_base()) | set(s['added'])) - set(s['removed']))


def level(s, ab):
    if ab not in abilities(s):
        return 0
    return s['levels'].get(ab, 1)


def _with(s, levels=None, add=(), remove=()):
    lv = dict(s['levels']); lv.update(levels or {})
    added = tuple(sorted((set(s['added']) | set(add)) - set(remove)))
    removed = tuple(sorted((set(s['removed']) | set(remove)) - set(add)))
    for a in remove:
        lv.pop(a, None)
    return {'levels': lv, 'added': added, 'removed': removed}


def apply_cpo(s, i):
    """Pure CPo effect on KC (returns a new state)."""
    if i == 1:  # :5519-:5525
        s = _with(s, levels={'A0BZ': 2, 'A0BY': 2, 'A07X': 2, 'A07W': 2})
        return _with(s, add=('A095', 'A0UY'), remove=('A07T',))
    if i == 2:  # :5538
        return _with(s, add=('A0J2',))
    if i == 3:  # :5550-:5554
        return _with(s, remove=('A0BZ', 'A0BY', 'A07X', 'A07T', 'A07U'))
    raise ValueError(i)


def dao_unique(jv, n):
    """DAo(p,n,1) :5461-:5475: Jv+n unless it would exceed 10 (error text, no change)."""
    return jv if jv + n > 10 else jv + n


_AMCS = None


def mana_cost(ab, lv):
    """w3a 'amcs' (custom table) at level lv; 0 if not set."""
    global _AMCS
    if _AMCS is None:
        b = (UNPACK / 'war3map.w3a').read_bytes(); p = 0; out = {}
        def i32():
            nonlocal p
            v = struct.unpack_from('<i', b, p)[0]; p += 4; return v
        ver = i32()
        for _t in range(2):
            for _ in range(i32()):
                o = b[p:p + 4].decode('latin1'); nw = b[p + 4:p + 8].decode('latin1'); p += 8
                sets = i32() if ver >= 3 else 1
                for _s in range(sets):
                    if ver >= 3:
                        i32()
                    for _m in range(i32()):
                        mid = b[p:p + 4].decode('latin1'); p += 4; t = i32(); lvl = i32(); i32()
                        if t == 0:
                            v = i32()
                        elif t in (1, 2):
                            v = struct.unpack_from('<f', b, p)[0]; p += 4
                        else:
                            e = b.index(b'\0', p); v = b[p:e]; p = e + 1
                        p += 4
                        if mid == 'amcs':
                            out[(nw.strip('\0') or o, lvl)] = v
        _AMCS = out
    return int(_AMCS.get((ab, lv), 0))
