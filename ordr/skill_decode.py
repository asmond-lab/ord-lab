"""Structural decoder for OcF attack-skill handlers (diagnostic only; not wired into combat).

The skills_extract allowlist accepts only a handler whose first executable line is a sole
`Mto(1,$X)<=Y` gate and reports everything else unsupported. This module attributes literal damage to
its enclosing static gate so the structure of a rejected handler can be inspected. It must NOT feed the
combat model: rejected handlers delegate through trigger state machines (`GX[as]` stages, spawned dummy
units), so summing their literals overstates a single attack and a per-unit manual reading is required.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field

from ordr import skills_extract as se

_IF = re.compile(r"^if (.+?) then$", re.I)
_ELSEIF = re.compile(r"^elseif (.+?) then$", re.I)
_MTO = re.compile(r"^Mto\(\$?(\w+),\s*\$?(\w+)\)\s*<=\s*(\d+)$", re.I)
_TRIGGER_ACTION = re.compile(r"TriggerAddAction\(([A-Za-z0-9_]+),\s*([A-Za-z0-9_]+)\)")
_TRIGGER_EXEC = re.compile(r"TriggerExecute\(([A-Za-z0-9_]+)\)")
_ACTIONS: dict[str, list[str]] | None = None


def _actions() -> dict[str, list[str]]:
    global _ACTIONS
    if _ACTIONS is None:
        cvars = se.codevars()
        out: dict[str, list[str]] = {}
        for var, fn in _TRIGGER_ACTION.findall(se.text()):
            out.setdefault(var, []).append(cvars.get(fn, fn))
        _ACTIONS = out
    return _ACTIONS


@dataclass
class Proc:
    chance: float
    damage: float
    cond: str
    source: str


@dataclass
class Decoded:
    handler: str
    procs: list[Proc] = field(default_factory=list)
    unconditional: list[float] = field(default_factory=list)
    unresolved: list[str] = field(default_factory=list)


def _body_lines(name: str) -> list[str] | None:
    fn = se.functions().get(name)
    if not fn:
        return None
    body = fn[1]
    lines = body.splitlines()
    out = []
    for line in lines[1:]:
        s = line.strip()
        if s.startswith("endfunction"):
            break
        out.append(s)
    return out


def _split(lines: list[str]) -> tuple[list[str], list[tuple[str | None, list[str]]]]:
    outside: list[str] = []
    blocks: list[tuple[str | None, list[str]]] = []
    i = 0
    n = len(lines)
    while i < n:
        m = _IF.match(lines[i])
        if not m:
            outside.append(lines[i])
            i += 1
            continue
        cur_cond: str | None = m.group(1)
        cur_body: list[str] = []
        depth = 1
        i += 1
        while i < n:
            s = lines[i]
            if _IF.match(s):
                depth += 1
                cur_body.append(s)
            elif s == "endif":
                depth -= 1
                if depth == 0:
                    break
                cur_body.append(s)
            elif depth == 1 and (mm := _ELSEIF.match(s)):
                blocks.append((cur_cond, cur_body))
                cur_cond, cur_body = mm.group(1), []
            elif depth == 1 and s == "else":
                blocks.append((cur_cond, cur_body))
                cur_cond, cur_body = None, []
            else:
                cur_body.append(s)
            i += 1
        blocks.append((cur_cond, cur_body))
        i += 1
    return outside, blocks


def _static_chance(cond: str) -> float | None:
    m = _MTO.match(cond.strip())
    if not m:
        return None
    lo, hi, y = int(m.group(1), 16), int(m.group(2), 16), int(m.group(3))
    if hi < lo:
        return None
    chance = y / float(hi - lo + 1)
    if not 0.0 < chance <= 1.0:
        return None
    return chance


def _damage_in(text: str, depth: int = 0) -> list[float]:
    out: list[float] = []
    for a in se.calls(text, "UnitDamageTarget"):
        v = se._num(a[2]) if len(a) > 2 else None
        if v and v >= 50:
            out.append(float(v))
    for a in se.calls(text, "UnitDamagePointLoc"):
        v = se._num(a[4]) if len(a) > 4 else None
        if v and v >= 50:
            out.append(float(v))
    for a in se.calls(text, "aVo"):
        v = se._num(a[2]) if len(a) > 4 else None
        if v and v >= 50:
            lo = se._num(a[3]) if len(a) > 4 else None
            hi = se._num(a[4]) if len(a) > 4 else None
            out.append(float(v) if lo is None or hi is None else float(v) * (float(lo) + float(hi)) / 200.0)
    if depth < 3:
        for var in _TRIGGER_EXEC.findall(text):
            for fn in _actions().get(var, ()):
                inner = _body_lines(fn)
                if not inner:
                    continue
                outside, blocks = _split(inner)
                out.extend(_damage_in("\n".join(outside), depth + 1))
                for cond, body in blocks:
                    if (cond is None or _static_chance(cond) is None) and not _IF.search("\n".join(body)):
                        out.extend(_damage_in("\n".join(body), depth + 1))
    return out


def decode(name: str) -> Decoded | None:
    lines = _body_lines(name)
    if lines is None:
        return None
    dec = Decoded(handler=name)
    outside, blocks = _split(lines)
    dec.unconditional.extend(_damage_in("\n".join(outside)))
    for cond, then_lines in blocks:
        if cond is None:
            continue
        branch = "\n".join(then_lines)
        if _IF.search(branch) or _ELSEIF.search(branch):
            dec.unresolved.append(f"nested gate inside: {cond}")
            continue
        chance = _static_chance(cond)
        dmg = _damage_in(branch)
        if chance is not None:
            for d in dmg:
                dec.procs.append(Proc(chance, d, cond, name))
            if not dmg:
                dec.unresolved.append(f"gate {cond} has no literal damage")
        elif dmg or re.search(r"TriggerExecute|Mto\(", branch, re.I):
            dec.unresolved.append(f"non-static condition: {cond}")
    return dec
