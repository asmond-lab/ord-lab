"""w3a-native combat skills (no trigger): Bash (AHbh), Critical Strike (AOcr), enemy armor auras (AHad, negative Had1)."""
from __future__ import annotations
import struct
from dataclasses import dataclass
from functools import lru_cache
from ordr.objects import UNPACK, read_unit_fields
from ordr.upgrades import _s

@lru_cache(None)
def read_w3a() -> dict:
    d = (UNPACK / "war3map.w3a").read_bytes(); p = 4; out = {}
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
                p += 4; f[(fid, lvl)] = _s(v)
            out[c or o] = (o, f)
    return out

@dataclass(frozen=True)
class Hit:
    ability: str
    chance: float   # 0..1
    mult: float     # total-damage multiplier when it procs (E6); 1.0 if field 0/absent
    bonus: float    # flat bonus damage

@dataclass(frozen=True)
class Aura:
    ability: str
    armor: float    # negative = enemy armor reduction
    radius: float


@dataclass(frozen=True)
class MultiHit:
    ability: str
    targets: int    # extra units hit per attack (map text: Efk3)
    radius: float

def _hit(aid):
    o, f = read_w3a().get(aid, (None, {}))
    if o == "AHbh":
        ch, m, b = f.get(("Hbh1", 1)), f.get(("Hbh2", 1)), f.get(("Hbh3", 1))
    elif o == "AOcr":
        ch, m, b = f.get(("Ocr1", 1)), f.get(("Ocr2", 1)), f.get(("Ocr3", 1))
    else:
        return None
    if ch is None or (not m and not b):
        return None  # base-default fields not in map bytes -> not modeled
    return Hit(aid, float(ch) / 100.0, float(m) if m and float(m) > 1 else 1.0, float(b or 0))

def _aura(aid):
    o, f = read_w3a().get(aid, (None, {}))
    if o != "AHad":
        return None
    a = f.get(("Had1", 1)); tgt = str(f.get(("atar", 1), ""))
    if a is None or float(a) >= 0 or "enemies" not in tgt:
        return None
    return Aura(aid, float(a), float(f.get(("aare", 1)) or 0))


def _multi(aid):
    """Aroc (flail/꽃꽃): every attack also hits Efk3 additional targets in aare radius."""
    o, f = read_w3a().get(aid, (None, {}))
    if o != "Aroc":
        return None
    n = f.get(("Efk3", 1)); rad = f.get(("aare", 1))
    try:
        n = int(float(n)); rad = float(rad)
    except (TypeError, ValueError):
        return None
    if n <= 0 or rad <= 0:
        return None
    return MultiHit(aid, n, rad)

@lru_cache(None)
def unit_data_skills() -> dict:
    """unit raw -> (tuple[Hit], tuple[Aura], tuple[MultiHit]) from uabi."""
    w = read_unit_fields((UNPACK / "war3map.w3u").read_bytes()); out = {}
    for u, f in w.items():
        abis = [a for a in str(f.get("uabi", "")).split(",") if a]
        hs = tuple(h for h in map(_hit, abis) if h); au = tuple(x for x in map(_aura, abis) if x)
        mu = tuple(x for x in map(_multi, abis) if x)
        if hs or au or mu:
            out[u] = (hs, au, mu)
    return out


def multi_targets(unit: str) -> tuple[int, float]:
    """(extra targets per attack, radius) from Aroc, 0 when absent."""
    mu = unit_data_skills().get(unit, ((), (), ()))[2]
    if not mu:
        return 0, 0.0
    best = max(mu, key=lambda m: m.targets)
    return best.targets, best.radius

def expected_mult(unit: str) -> tuple[float, float]:
    """(expected damage multiplier, expected flat bonus) per attack, procs rolled independently."""
    m, b = 1.0, 0.0
    for h in unit_data_skills().get(unit, ((), ()))[0]:
        m += h.chance * (h.mult - 1.0); b += h.chance * h.bonus
    return m, b
