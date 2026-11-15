"""Map geometry provenance and per-unit position state (step 10, foundation only).

Inputs actually present in waves/ordr-2331-rules/unpack (see input_manifest): war3map.w3e, war3map.wpm, war3map.w3i,
war3map.doo, war3map-recovered.j. There is NO war3map.w3r and NO war3mapUnits.doo: rects come from the JASS
`set X=Rect(...)` lines and start locations from DefineStartLocation. wpm is parsed (header + cell count) but no
pathfinding is implemented. Positions are only 'known' where a traced CreateUnit coordinate exists; anything else
(including the env's lane-station combat assumption) is 'unknown', and unknown positions refuse spatial actions.
"""
from __future__ import annotations

import hashlib
import pathlib
import functools
import re
import struct

from ordr import portals as P

UNPACK = pathlib.Path(__file__).resolve().parent.parent / 'waves' / 'ordr-2331-rules' / 'unpack'
CHECK_FILES = ('war3map.w3e', 'war3map.wpm', 'war3map.w3i', 'war3map.doo', 'war3map.mmp', 'war3map.shd',
               'war3map-recovered.j', 'war3map.w3r', 'war3mapUnits.doo')


class MapFormatError(ValueError):
    pass


def read_unpack(name):
    return (UNPACK / name).read_bytes()


def input_manifest():
    out = {}
    for f in CHECK_FILES:
        p = UNPACK / f
        if p.exists():
            b = p.read_bytes()
            out[f] = {'exists': True, 'size': len(b), 'sha256': hashlib.sha256(b).hexdigest()}
        else:
            out[f] = {'exists': False}
    return out


def _need(b, n, what):
    if len(b) < n:
        raise MapFormatError(f'truncated {what}: need {n} bytes, have {len(b)}')


def parse_wpm(b):
    """MP3W: int version, int width, int height, width*height flag bytes (one per 32x32 pathing cell)."""
    _need(b, 16, 'wpm header')
    if b[:4] != b'MP3W':
        raise MapFormatError('wpm magic')
    ver, w, h = struct.unpack_from('<iii', b, 4)
    if not (0 < w <= 4096 and 0 < h <= 4096):
        raise MapFormatError(f'wpm size out of range {w}x{h}')
    _need(b, 16 + w * h, 'wpm cells')
    return {'version': ver, 'width': w, 'height': h, 'cells': w * h, 'truncated': False, 'cell_size': 32,
            'trailing_bytes': len(b) - 16 - w * h, 'pathfinding_supported': False}


def parse_w3e_header(b):
    """W3E!: int version, char tileset, int custom, int a + a*4 ids, int b + b*4 ids, int Mx, int My, float ox, float oy."""
    _need(b, 13, 'w3e header')
    if b[:4] != b'W3E!':
        raise MapFormatError('w3e magic')
    ver = struct.unpack_from('<i', b, 4)[0]
    tileset = chr(b[8]); off = 9
    _need(b, off + 8, 'w3e header')
    custom, na = struct.unpack_from('<ii', b, off); off += 8
    if not 0 <= na <= 64:
        raise MapFormatError(f'w3e ground tileset count {na}')
    _need(b, off + 4 * na + 4, 'w3e tilesets'); ground = [b[off + 4 * i: off + 4 * i + 4].decode('latin1') for i in range(na)]; off += 4 * na
    nb = struct.unpack_from('<i', b, off)[0]; off += 4
    if not 0 <= nb <= 64:
        raise MapFormatError(f'w3e cliff tileset count {nb}')
    _need(b, off + 4 * nb + 16, 'w3e size'); off += 4 * nb
    mx, my = struct.unpack_from('<ii', b, off); ox, oy = struct.unpack_from('<ff', b, off + 8)
    if not (1 < mx <= 1025 and 1 < my <= 1025):
        raise MapFormatError(f'w3e size {mx}x{my}')
    return {'version': ver, 'tileset': tileset, 'custom_tilesets': custom, 'ground': ground, 'width': mx, 'height': my,
            'origin': (ox, oy), 'extent': (ox, oy, ox + 128.0 * (mx - 1), oy + 128.0 * (my - 1)),
            'axes': 'x east, y north; world = offset + 128*corner_index'}


def _jass_lines():
    return (UNPACK / 'war3map-recovered.j').read_text(encoding='utf8').split('\n')


_RECT = re.compile(r'set (\w+)=Rect\((-?[\d.]+),(-?[\d.]+),(-?[\d.]+),(-?[\d.]+)\)')
_START = re.compile(r'call DefineStartLocation\((\d+),(-?[\d.]+),(-?[\d.]+)\)')


def rects():
    return {k: dict(v) for k, v in _rects_cached().items()}  # step38: parsed once (static map text); fresh dicts per call


@functools.lru_cache(maxsize=1)
def _rects_cached():
    out = {}
    for i, l in enumerate(_jass_lines(), 1):
        m = _RECT.search(l)
        if m:
            out.setdefault(m.group(1), {'rect': tuple(float(m.group(k)) for k in range(2, 6)), 'line': i})
    return out


def start_locations():
    return {k: dict(v) for k, v in _start_locations_cached().items()}  # step38: parsed once (static map text)


@functools.lru_cache(maxsize=1)
def _start_locations_cached():
    out = {}
    for i, l in enumerate(_jass_lines(), 1):
        m = _START.search(l)
        if m:
            out[int(m.group(1))] = {'xy': (float(m.group(2)), float(m.group(3))), 'line': i}
    return out


def motion_fields(raw):
    from ordr.episode import _fields
    f = _fields().get(raw) or {}
    out = {k: (str(f[k]) if f.get(k) not in (None, '') else None) for k in ('umvs', 'umvt', 'umvr', 'ucol')}
    out['source'] = 'war3map.w3u modified fields only (no base SLK inheritance)'
    return out


START_SOURCE = 'CreateUnit at GetStartLocationX/Y(Player) DefineStartLocation(0,-3776.,4480.) :84095'


class World:
    """uid -> position record. state 'known_created' (traced CreateUnit coordinate), 'known_transition'
    (applied a cited FtF snap), 'known_fixture' (test only) or 'unknown'."""

    def __init__(self):
        self._pos = {}

    def set_known(self, uid, xy, source, state='known_fixture', order=None, in_story=False, path=None):
        self._pos[uid] = {'state': state, 'xy': (float(xy[0]), float(xy[1])), 'source': source, 'order': order,
                          'zone': P.classify_command_target(*xy), 'in_story': bool(in_story), 'path': list(path) if path else None}

    def set_unknown(self, uid, source):
        self._pos[uid] = {'state': 'unknown', 'xy': None, 'source': source, 'order': None, 'zone': None, 'in_story': False, 'path': None}

    def position(self, uid):
        return dict(self._pos.get(uid) or {'state': 'unknown', 'xy': None, 'source': 'untracked', 'order': None, 'zone': None, 'in_story': False, 'path': None})

    def has(self, uid):
        return uid in self._pos

    def invalidate_all(self, source):
        for uid in list(self._pos):
            self.set_unknown(uid, source)

    def drop_missing(self, uids):
        for uid in [u for u in self._pos if u not in uids]:
            del self._pos[uid]

    def snapshot(self):
        return {k: dict(v) for k, v in sorted(self._pos.items())}


def _known(p):
    return p['state'] != 'unknown' and p['xy'] is not None


def portal_enter(world, uid, *, player_id, ct, la, has_locust=False, owner_slot=None):
    """RiF (recovered.j:26933-26945) for ONE unit: it must be inside its player's entry rect; Ct/lA must be known 0.
    Applies FtF (:5200-5205): SetUnitX/Y to the IS pad center then 'stop'. Other units are untouched."""
    if not world.has(uid):
        return {'accepted': False, 'reason': 'no_such_unit'}
    p = world.position(uid)
    if not _known(p):
        return {'accepted': False, 'reason': 'position_unknown'}
    if ct is None or la is None:
        return {'accepted': False, 'reason': 'ct_la_unknown'}
    if not P.rect_contains(P.ENTRY_REGIONS[int(player_id)], *p['xy']):
        return {'accepted': False, 'reason': 'not_in_entry_rect'}
    ev = P.evaluate_story_entry(player_id, has_locust, player_id if owner_slot is None else owner_slot, ct=ct, la=la)
    if not ev['allowed']:
        return {'accepted': False, 'reason': ev['reason']}
    world.set_known(uid, ev['destination'], 'FtF snap via RiF :26933 (from ' + p['source'] + ')', state='known_transition', order='stop', in_story=True)
    # FtF issues 'stop' only; whether units then auto-acquire story targets (user observation t4u) is engine behaviour
    # that is not modelled here, so attack is neither granted nor permanently blocked.
    return {'accepted': True, 'reason': ev['reason'], 'destination': ev['destination'], 'order_after': 'stop',
            'attack_blocked_permanently': False, 'models_travel_time': False}


def portal_return(world, uid, *, player_id, has_locust=False, owner_slot=None):
    """HiF (:14958-14971) for ONE unit inside the exit rect hc -> its start location, then 'stop'."""
    if not world.has(uid):
        return {'accepted': False, 'reason': 'no_such_unit'}
    p = world.position(uid)
    if not _known(p):
        return {'accepted': False, 'reason': 'position_unknown'}
    if not P.rect_contains(P.EXIT_REGION, *p['xy']):
        return {'accepted': False, 'reason': 'not_in_exit_rect'}
    start = start_locations()[int(player_id)]['xy']
    ev = P.evaluate_story_return(has_locust, player_id if owner_slot is None else owner_slot, start)
    if not ev['allowed']:
        return {'accepted': False, 'reason': ev['reason']}
    world.set_known(uid, ev['destination'], 'FtF snap via HiF :14958', state='known_transition', order='stop')
    return {'accepted': True, 'reason': ev['reason'], 'destination': ev['destination'], 'order_after': 'stop'}


# --- step 11: ground-grid-experimental movement (opt-in; NOT verified WC3 pathfinding) -------------------------
# Format assumptions (engine file-format knowledge, not map rules): wpm byte bit 0x02 = not walkable; cell (col,row)
# covers x in [ox+32*col, ox+32*(col+1)), row 0 at the SOUTH edge (y = oy). Evidence for the row order: with it, cited
# walk locations (start :84095, Sc, lc, IS pads, Oc, hc) are all walkable; the north-origin reading makes the pads
# unwalkable. Ignored (labelled): unit footprint/collision (point unit), dynamic unit blocking, doodads/destructibles
# (war3map.doo not parsed), turn rate, acceleration, WC3 path smoothing. 4-connected BFS -> no diagonal corner cut.
GROUND_GRID_MODE = 'ground-grid-experimental'
# RiF blocked branch (:26940): TimerStart(KMo(miF),0.,false,tq), tq=KiF (:79661) -> message + Uqo recycle (:18616-:18619).
# No retry: a blocked unit must leave and re-enter the rect (new enter-region event) to be teleported.
RIF_BLOCKED = {'timer': 'KMo pooled one-shot 0.0s', 'callback': 'KiF: message + Uqo recycle', 'retry': False, 'reentry_required': True, 'rng': False}
BOSS_CHASE_CONTRACT = {'known': 'no automatic chase; attack only from the known position when in range',
                       'unknown': 'legacy A21 abstract chase from the lane anchor (policy assumption, not a map position)',
                       'moving_or_story': 'no lane/boss attack'}
NOWALK = 0x02


class Grid:
    def __init__(self):
        h = parse_w3e_header(read_unpack('war3map.w3e'))
        self.ox, self.oy = h['origin']
        p = parse_wpm(read_unpack('war3map.wpm'))
        self.w, self.h = p['width'], p['height']
        self.cells = read_unpack('war3map.wpm')[16:16 + self.w * self.h]

    def cell_of(self, x, y):
        import math
        if not (isinstance(x, (int, float)) and isinstance(y, (int, float)) and math.isfinite(x) and math.isfinite(y)):
            return None
        c, r = int((x - self.ox) // 32), int((y - self.oy) // 32)
        if 0 <= c < self.w and 0 <= r < self.h:
            return (c, r)
        return None

    def walkable(self, cell):
        c, r = cell
        return not (self.cells[r * self.w + c] & NOWALK)

    def center(self, cell):
        return (self.ox + 32 * cell[0] + 16.0, self.oy + 32 * cell[1] + 16.0)

    def path(self, a, b, limit=200000):
        """Deterministic 4-connected BFS over walkable cells (neighbour order E,N,W,S). Returns cells or None."""
        from collections import deque
        ca, cb = self.cell_of(*a), self.cell_of(*b)
        if ca is None or cb is None or not self.walkable(ca) or not self.walkable(cb):
            return None
        prev = {ca: None}; q = deque([ca])
        while q:
            cur = q.popleft()
            if cur == cb:
                break
            if len(prev) > limit:
                return None
            for dc, dr in ((1, 0), (0, 1), (-1, 0), (0, -1)):
                n = (cur[0] + dc, cur[1] + dr)
                if 0 <= n[0] < self.w and 0 <= n[1] < self.h and n not in prev and self.walkable(n):
                    prev[n] = cur; q.append(n)
        if cb not in prev:
            return None
        out = [cb]
        while prev[out[-1]] is not None:
            out.append(prev[out[-1]])
        return out[::-1]


_GRID = None


def grid():
    global _GRID
    if _GRID is None:
        _GRID = Grid()
    return _GRID


def waypoints(a, b):
    # step38: memoised (the grid is static map data, so the BFS path for an (a, b) pair never changes); the mask asks for
    # every known unit x every move target on every call. A fresh list is returned so callers may keep/mutate it.
    pts = _waypoints_cached((float(a[0]), float(a[1])), (float(b[0]), float(b[1])))
    return None if pts is None else list(pts)


@functools.lru_cache(maxsize=1 << 16)
def _waypoints_cached(a, b):
    cells = grid().path(a, b)
    if cells is None:
        return None
    return tuple([a] + [grid().center(c) for c in cells[1:-1]] + [b])


def segment_rect_entry(a, b, rect):
    """First point of segment a->b inside rect (Liang-Barsky), or None. Geometry only, not collision."""
    x0, y0 = a; dx, dy = b[0] - a[0], b[1] - a[1]
    lo, hi = 0.0, 1.0
    for p, q in ((-dx, x0 - rect[0]), (dx, rect[2] - x0), (-dy, y0 - rect[1]), (dy, rect[3] - y0)):
        if p == 0:
            if q < 0:
                return None
        else:
            t = q / p
            if p < 0:
                lo = max(lo, t)
            else:
                hi = min(hi, t)
    if lo > hi:
        return None
    return (x0 + dx * lo, y0 + dy * lo)


def advance_along(xy, pts, dist):
    """Move dist along polyline pts (pts[0] == current). Returns (new_xy, remaining_pts, trace of visited points)."""
    import math
    cur = xy; rest = list(pts[1:]); visited = []
    while rest and dist > 0:
        nx = rest[0]; d = math.dist(cur, nx)
        if d <= dist:
            dist -= d; cur = nx; rest.pop(0); visited.append(cur)
        else:
            t = dist / d; cur = (cur[0] + (nx[0] - cur[0]) * t, cur[1] + (nx[1] - cur[1]) * t); dist = 0; visited.append(cur)
    return cur, [cur] + rest, visited


# Step 14: Oc story chain, traced in war3map-recovered.j (ORDR_S2_2.331[R]).
STORY_SOURCE = {
    'spawn': {'line': 34048, 'fn': 'Z7F (IcF(0,aNt) :83504, evaluated by r7F :68391)', 'owner': 'Player(5)',
              'xy': (-6768.0, -5072.0), 'note': 'every stage CreateUnit at GetRectCenter(Oc) (e.g. A1F n002 :4167); one entity, all pads share it'},
    'damage_trigger': {'line': 34055, 'fn': 'b7F :36268 (MVP damage share wY per player; leaderboard l7F :58383)'},
    'timer': {'line': 34058, 'fn': 'eCt=j7F :55646 aY+1 every 1 s map time -> clear score only (MEt), not modelled'},
    'death': {'line': 34570, 'fn': 'Zdt -> TriggerEvaluate(RF,9,unit type) -> JcF(n000,VNt=u7F) :83505'},
    'reward': {'lines': (71349, 71431), 'fn': 'u7F -> L7F: all CO players +180 gold, XEt 3; n7F yEt 1 each; MVP CuF 500 + yEt 1'},
    'next_stage': {'line': 71425, 'fn': 'TriggerEvaluate(RF,11,1) -> A1F spawns n002 at Oc immediately'},
    'respawn_same_stage': 'none in source (next stage only)',
    'abilities_A904_A04Q': 'A904 added and A04Q set to level Rv at spawn: effects unknown/unmodelled (no armor/HP change claimed)',
    'range_model': 'center distance <= attacker range; collision/acquire range unverified (MODEL)',
    'stochastic_order': 'spatial story hits draw rng in army order after the lane loop; differs from legacy hidden gate only in spatial mode',
}


# Step 15: story reward chain (single-player env: only CO[0] assumed active).
STORY_REWARD_SOURCE = {
    'stage1': 'L7F :71349-71414: CO players +180 gold (:71399), XEt(p,3) -> DUt e018 x3 at Ti (:4745); n7F (:71407) yEt 1 each CO; '
              'MVP CuF 500 (:7567) + yEt 1 (e0IX at Kc :4755); Xv[TY]+1 MVP count and MEt clear score unmodelled',
    'all_player_yEt_stages': {0: 71407, 1: 63957, 2: 17800},
    'mvp': 'MY=0 init (:1817); MY<=wY[p] (:71386) -> with only P0 active TY=P0 even at 0 contribution; multi-player MVP unmodelled',
    'mapping': 'gold -> res gold; e018 -> select_wisps; e0IX -> pending_wisps/held_wisps; legacy rows lack n7F yEt (corrected only in spatial exclusive mode)',
}

# Step 15: story enemy object data. w3u stores only modifications over a base unit; base SLK is NOT in the map.
STORY_ENEMY_DATA = {
    'n000': {'base': 'nfgo', 'overrides': 'uhpm 70200, udef 10, udty fort, uabi, ucol 30, ...'},
    'n002': {'base': 'nfgo', 'overrides': 'uhpm 255150, udef 29, ...'},
    'n00C': {'base': 'nfgo'},
    'attack_and_move': 'unknown: inherited from base nfgo whose SLK is not in the map; no counter-damage/immobility claimed',
    'A04Q': {'base': 'Aegr', 'Def5': {1: 0.75, 41: 1.15}, 'Def1': 1.0, 'levels': 41,
             'effect': 'unknown: field semantics come from engine metadata not in the map; set to level Rv at spawn (:34052)'},
    'A904': {'base': 'AId1', 'Idef_l1': 0, 'effect': 'unknown (base engine metadata not in map)'},
    'Rv_init': (21, 641),
    'Rv_setters': (5001, 5061, 5094, 5129, 12489, 12506, 28790, 28797),
    'hp_armor_contract': 'story HP/armor from w3u+techs is not ground truth while A04Q/A904 effects are unknown',
}
