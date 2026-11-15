"""Upgrades (w3q) + trigger cascades (MSF) + start levels, all read from map bytes."""
from __future__ import annotations
import re, struct
from functools import lru_cache
from ordr.objects import UNPACK, read_unit_fields

def _raw(h: str) -> str:
    return bytes.fromhex(h).decode()

@lru_cache(None)
def read_w3q() -> dict:
    d = (UNPACK / "war3map.w3q").read_bytes(); p = 4; out = {}
    def rd(fmt):
        nonlocal p; v = struct.unpack_from(fmt, d, p)[0]; p += struct.calcsize(fmt); return v
    for _ in range(2):
        for _ in range(rd("<i")):
            o = d[p:p + 4].decode(); c = d[p + 4:p + 8].rstrip(b"\0").decode(); p += 8; f = {}
            for _ in range(rd("<i")):
                fid = d[p:p + 4].decode(); p += 4; t = rd("<i"); lvl = rd("<i"); rd("<i")
                if t == 0: v = rd("<i")
                elif t in (1, 2): v = rd("<f")
                else:
                    e = d.index(b"\0", p); v = d[p:e].decode("utf8", "replace"); p = e + 1
                p += 4; f[(fid, lvl)] = v
            out[c or o] = (o, f)
    return out

@lru_cache(None)
def wts() -> dict:
    t = (UNPACK / "war3map.wts").read_bytes().decode("utf8", "replace")
    return {int(m.group(1)): m.group(2) for m in re.finditer(r"STRING (\d+)\r?\n(?://[^\n]*\n)?\{\r?\n(.*?)\r?\n\}", t, re.S)}

def _s(v):
    return wts().get(int(v[8:]), v) if isinstance(v, str) and v.startswith("TRIGSTR_") else v

def name(uid: str) -> str:
    return _s(read_w3q()[uid][1].get(("gnam", 1), ""))

@lru_cache(None)
def upgrades() -> dict:
    """uid -> dict(base, mod, max, gold, gold_inc, wood, req13) for ratx (attack damage) upgrades."""
    out = {}
    for uid, (o, f) in read_w3q().items():
        g = lambda k, dflt=0: _s(f.get((k, 0), dflt))
        eff = [i for i in (1, 2, 3, 4) if g(f"gef{i}", "") == "ratx"]
        if not eff: continue
        i = eff[0]
        out[uid] = dict(base=float(g(f"gba{i}")), mod=float(g(f"gmo{i}")), max=int(g("glvl", 1)),
                        gold=int(g("gglb")), gold_inc=int(g("gglm")), wood=int(g("glmb")), time=int(g("gtib", 0)),
                        req13=_s(f.get(("greq", 13))) or None)
    return out

@lru_cache(None)
def applies() -> dict:
    w = read_unit_fields((UNPACK / "war3map.w3u").read_bytes()); out = {}
    for u, f in w.items():
        for x in str(f.get("upgr", "")).split(","):
            if x: out.setdefault(u, []).append(x)
    return out

@lru_cache(None)
def researchers() -> dict:
    w = read_unit_fields((UNPACK / "war3map.w3u").read_bytes()); out = {}
    for u, f in w.items():
        for x in str(f.get("ures", "")).split(","):
            if x: out.setdefault(x, []).append(u)
    return out

def _script() -> str:
    return (UNPACK / "war3map-recovered.j").read_bytes().decode("utf8", "replace")

@lru_cache(None)
def cascades() -> dict:
    """MSF: on research finish of X, each listed child gets +1 level."""
    t = _script(); s = t.index("function MSF takes"); body = t[s:t.index("endfunction", s)]
    out = {}
    for m in re.finditer(r"if GetResearched\(\)==\$(\w{8}) then\n((?:call SetPlayerTechResearched.*\n)+)", body):
        out[_raw(m.group(1))] = [_raw(h) for h in re.findall(r"SetPlayerTechResearched\(ZSF,\$(\w{8})", m.group(2))]
    return out

@lru_cache(None)
def start_levels() -> dict:
    t = _script(); i = t.index("set TC[r9o]=CreateUnit(Player(r9o),$68303651"); e = t.index("endfunction", i)
    return {_raw(h): 1 for h in re.findall(r"SetPlayerTechResearched\(g9o,\$(\w{8}),1\)", t[i:e])}

def next_cost(uid: str, lv: int) -> tuple[int, int]:
    u = upgrades()[uid]; return u["gold"] + u["gold_inc"] * lv, u["wood"]

def bonus(unit: str, levels: dict) -> float:
    tot = 0.0; ups = upgrades()
    for x in applies().get(unit, ()):
        L = levels.get(x, 0)
        if L > 0 and x in ups:
            tot += ups[x]["base"] + ups[x]["mod"] * (L - 1)
    return tot

def can_research(uid: str, lv: int, have_r00h: bool) -> bool:
    u = upgrades()[uid]
    if lv >= u["max"]: return False
    if lv + 1 >= 13 and u["req13"] and not have_r00h: return False
    return True

def research(uid: str, levels: dict) -> None:
    levels[uid] = levels.get(uid, 0) + 1
    for c in cascades().get(uid, ()):
        levels[c] = levels.get(c, 0) + 1
