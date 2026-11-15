"""Triggered attack-skill extractor (OcF per-unit-type attack handlers -> chance, damage, radius).

Fail-closed support: classify_handler(_body) allowlists only sole leading Mto(1,$64|$3e8)<=N with no
mana-equality gate (incl. UNIT_STATE_MANA aliases). Missing/complex chance is unsupported (chance 0,
never guessed 1.0). skills() consumers must require Skill.supported; scores are partial/lower-bound.

Walks the call graph from each OcF handler (function refs, code vars, TriggerExecute/Evaluate targets,
ForGroup/hft callbacks) and collects literal damage calls. All numbers come from war3map-recovered.j.
"""
from __future__ import annotations

import re
from dataclasses import dataclass, field

from ordr.objects import UNPACK

_TEXT = None


def text() -> str:
    global _TEXT
    if _TEXT is None:
        _TEXT = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
    return _TEXT


_FUN = None


def functions() -> dict:
    global _FUN
    if _FUN is None:
        t = text(); _FUN = {}
        for m in re.finditer(r"^function (\w+) takes", t, re.M):
            e = t.find("\nendfunction", m.start())
            _FUN[m.group(1)] = (m.start(), t[m.start():e])
    return _FUN


_CODEVAR = None


def codevars() -> dict:
    global _CODEVAR
    if _CODEVAR is None:
        _CODEVAR = dict(re.findall(r"set (\w+)=function (\w+)", text()))
    return _CODEVAR


_TRIG = None


def trigger_fns() -> dict:
    global _TRIG
    if _TRIG is None:
        _TRIG = {}
        for t, f in re.findall(r"call TriggerAdd(?:Action|Condition)\((\w+),(?:Condition\(|Filter\()?(\w+)", text()):
            _TRIG.setdefault(t, []).append(codevars().get(f, f))
    return _TRIG


def _num(s: str):
    s = s.strip()
    try:
        return int(s[1:], 16) if s.startswith("$") else float(s)
    except ValueError:
        return None


STORY_GUARD = "$41393034)>0 then"  # A904: story unit marker (A1F adds A904 to the story unit)


def calls(body: str, name: str, skip_story: bool = True) -> list:
    """Return arg lists (balanced-paren split) of every call to name in body; calls guarded by the
    story-unit check (previous line tests A904) are dropped when skip_story."""
    out = []; i = 0
    while True:
        i = body.find(name + "(", i)
        if i < 0:
            return out
        if i > 0 and (body[i - 1].isalnum() or body[i - 1] == "_"):
            i += 1; continue
        j = i + len(name) + 1; depth = 1; cur = ""; args = []
        while j < len(body) and depth:
            ch = body[j]
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
                if depth == 0:
                    break
            if ch == "," and depth == 1:
                args.append(cur); cur = ""
            else:
                cur += ch
            j += 1
        args.append(cur)
        prev = body[body.rfind("\n", 0, body.rfind("\n", 0, i)) + 1:i]
        if not (skip_story and STORY_GUARD in prev):
            out.append(args)
        i = j


DMG_TARGET = re.compile(r"(?:UnitDamageTarget|aVo)\(([^,]+),([^,]+),([^,]+),")
DMG_POINT = re.compile(r"UnitDamagePoint(?:Loc)?\(([^,]+),([^,]+),([^,]+),(.+?),ATTACK_TYPE")
RADIUS = re.compile(r"(?:hft\(\w+,|GroupEnumUnitsInRange\(\w+,[^,]+,[^,]+,|GroupEnumUnitsInRangeOfLoc\(\w+,[^,]+,)([\d.$a-f]+),")
CHANCE = re.compile(r"Mto\(1,\$(64|3e8)\)<=(\$?\w+)")
DUMMY = re.compile(r"UnitAddAbility\((\w+),\$(41\w{6})\)")


@dataclass
class Skill:
    unit: str
    handler: str
    chance: float = 0.0            # only meaningful when supported; never default to 1.0 as "unknown"
    damage: list = field(default_factory=list)  # literal amounts
    radius: list = field(default_factory=list)
    dummy_abilities: list = field(default_factory=list)
    reach: list = field(default_factory=list)
    spell: list = field(default_factory=list)  # parallel to damage: historical E9 bypass-candidate flag (legacy tag, not mitigation semantics)
    damage_type: list = field(default_factory=list)  # parallel to damage: literal DAMAGE_TYPE_* argument, None when the call site is not literal
    secondary: list = field(default_factory=list)  # AoE action damage (hft action function), separate from the primary hit
    secondary_type: list = field(default_factory=list)  # parallel to secondary: literal DAMAGE_TYPE_* argument
    primary: list = field(default_factory=list)  # damage literals in the function that calls hft
    primary_type: list = field(default_factory=list)  # parallel to primary: literal DAMAGE_TYPE_* argument
    lo: list = field(default_factory=list)
    hi: list = field(default_factory=list)
    supported: bool = False
    reason: str = "unclassified"


@dataclass(frozen=True)
class SupportInfo:
    supported: bool
    chance: float = 0.0
    reason: str = ""


_MANA_EQ = re.compile(
    r"GetUnitState\([^)]*UNIT_STATE_MANA[^)]*\)\s*==\s*[\d.]+",
    re.I,
)
_UNITSTATE_ALIAS = re.compile(
    r"(?:local\s+unitstate\s+|set\s+)(\w+)\s*=\s*UNIT_STATE_MANA",
    re.I,
)


def _has_mana_equality_gate(body: str) -> bool:
    """Detect GetUnitState(...)==N against UNIT_STATE_MANA, incl. local aliases (fHo: dHo).

    Note: JASS often nests GetAttacker() inside GetUnitState(...), so [^)]* patterns are unsafe.
    """
    aliases = set(_UNITSTATE_ALIAS.findall(body))
    for line in body.splitlines():
        if "GetUnitState" not in line or "==" not in line:
            continue
        if not re.search(r"==\s*[\d.]+", line):
            continue
        if "UNIT_STATE_MANA" in line:
            return True
        if aliases and re.search(r"GetUnitState\s*\(", line):
            for a in aliases:
                if re.search(rf"\b{re.escape(a)}\b", line):
                    return True
    # also accept direct whole-body pattern when no nesting
    if _MANA_EQ.search(body):
        return True
    return False


def classify_handler_body(body: str, name: str = "") -> SupportInfo:
    """Narrow allowlist: sole leading Mto(1,$64|$3e8)<=N; no mana-equality gate.
    Mixed Mto+mana or no-Mto => unsupported (unknown chance, never fabricated as 1.0).
    """
    if _has_mana_equality_gate(body):
        mana = _mana_unconditional_damage(body)
        if mana is not None:
            return mana
        has_mto = bool(CHANCE.search(body))
        return SupportInfo(
            False,
            0.0,
            "unmodeled mana gate"
            + (" (also has Mto; not accepted merely for Mto)" if has_mto else f" in {name or 'handler'}"),
        )
    matches = list(CHANCE.finditer(body))
    if not matches:
        always = _ungated_damage(body)
        if always is not None:
            return always
        return SupportInfo(False, 0.0, f"no Mto chance gate in {name or 'handler'} (unknown; not default 1.0)")
    if len(matches) != 1:
        dmg = _sole_damage_gate(body, matches)
        if dmg is not None:
            return dmg
        return SupportInfo(False, 0.0, f"multiple Mto chance gates in {name or 'handler'} (ambiguous)")
    for line in body.splitlines():
        s = line.strip()
        if not s or s.startswith("function ") or s.startswith("local ") or s.startswith("endfunction"):
            continue
        m = re.match(r"if\s+Mto\(1,\$(64|3e8)\)<=(\$?\w+)\s+then\s*$", s)
        if not m:
            return SupportInfo(False, 0.0, f"first executable line is not sole Mto-if ({name or 'handler'})")
        denom = 100 if m.group(1) == "64" else 1000
        ch = (_num(m.group(2)) or 0) / denom
        if not (0 < ch <= 1):
            return SupportInfo(False, 0.0, f"Mto chance out of range in {name or 'handler'}")
        return SupportInfo(True, ch, f"allowlist: sole leading Mto(1,${m.group(1)})<={m.group(2)}")
    return SupportInfo(False, 0.0, f"empty handler body {name}")

_IF_LINE = re.compile(r"^[ \t]*if\b.*\bthen[ \t]*$", re.M)


def _ungated_damage(body: str) -> SupportInfo | None:
    """A handler with no random gate and damage outside every `if` block fires on every attack.
    Accept only that: at least one damage call, none of them inside any `if` block. Anything
    conditional (or delegating to TriggerExecute reachable code) stays unmodelled.
    """
    calls = _damage_calls(body)
    if not calls:
        return None
    spans = []
    for m in _IF_LINE.finditer(body):
        depth = 0
        for mm in re.finditer(r"\b(if|endif)\b", body[m.end():]):
            if mm.group(1) == "if":
                depth += 1
            elif depth == 0:
                spans.append((m.start(), m.end() + mm.start()))
                break
            else:
                depth -= 1
        else:
            spans.append((m.start(), len(body)))
    if any(a <= c.start() <= b for c in calls for a, b in spans):
        return None
    return SupportInfo(True, 1.0, "no random gate and damage outside every if block (always fires)")


def _mana_gate_lines(body: str) -> list[int]:
    """Char offsets of `if ... GetUnitState(...MANA)==N ... then` lines, alias-aware.

    Mirrors _has_mana_equality_gate: GetAttacker() nests parens, so no single-regex match.
    """
    aliases = set(_UNITSTATE_ALIAS.findall(body))
    gates = []
    pos = 0
    for line in body.splitlines(keepends=True):
        s = line.strip()
        ok = s.startswith("if ") and "GetUnitState" in line and re.search(r"==\s*[\d.]+", line)
        if ok and "then" in line:
            if "UNIT_STATE_MANA" in line:
                gates.append(pos)
            elif aliases:
                for a in aliases:
                    if re.search(rf"\b{re.escape(a)}\b", line):
                        gates.append(pos)
                        break
        pos += len(line)
    return gates


def _mana_block_spans(body: str) -> list[tuple[int, int]]:
    spans = []
    for start in _mana_gate_lines(body):
        # start scanning after the gate's own `then`, so its `if` is not counted again
        then_at = body.find("then", start)
        depth = 0
        for mm in re.finditer(r"\b(if|endif)\b", body[then_at + 4:]):
            if mm.group(1) == "if":
                depth += 1
            elif depth == 0:
                spans.append((start, then_at + 4 + mm.start()))
                break
            else:
                depth -= 1
        else:
            spans.append((start, len(body)))
    return spans


def _mana_unconditional_damage(body: str) -> SupportInfo | None:
    """A mana-charge gate (`if GetUnitState(u,MANA)==N`) usually wraps an *extra* effect, while the
    attack's own damage is dealt unconditionally after it. Accept only that shape: at least one damage
    call in the handler body, every one of them outside every mana block. Damage that only exists
    inside the block, or that comes from a reached function/summon, stays unmodelled (fail-closed).

    The damage that survives is still gated by whatever Mto roll guards it (Sbo: `if Mto(1,$64)<=15`
    around a 300000 hit), so that gate's probability is what applies - never 1.0.
    """
    calls = _damage_calls(body)
    if not calls:
        return None
    spans = _mana_block_spans(body)
    for c in calls:
        if any(a <= c.start() <= b for a, b in spans):
            return None
    chances = [
        (_num(m.group(2)) or 0) / (100 if m.group(1) == "64" else 1000)
        for m in re.finditer(r"Mto\(1,\$(64|3e8)\)<=\s*(\$?\w+)", body)
    ]
    chances = [c for c in chances if 0 < c <= 1]
    if len(chances) == 1:
        return SupportInfo(True, chances[0], f"mana gate wraps an extra effect; damage gated by Mto chance {chances[0]:.3g}")
    if len(chances) > 1:
        return SupportInfo(False, 0.0, "mana block plus several Mto gates (ambiguous chance)")
    if not chances:
        return SupportInfo(True, 1.0, "mana gate wraps an extra effect; no Mto roll, damage is unconditional")
    return None


def _sole_damage_gate(body: str, matches: list) -> SupportInfo | None:
    """Several independent Mto gates may share one handler (e.g. uht: 10% summon, 12% nuke).
    Accept only when every gate guards a distinct effect and exactly one of them calls the map's
    damage helper aVo, so that gate's chance applies to modelled damage and the rest stay unmodelled.
    """
    calls = _damage_calls(body)
    if len(calls) != 1:
        return None  # several damage rolls: one gate's chance cannot price them all
    dmg_gates = []
    for m in matches:
        tail = body[m.end():]
        end = tail.find("\nendif")
        if end < 0:
            continue
        block = tail[:end]
        if _damage_calls(block):
            dmg_gates.append(m)
    if len(dmg_gates) != 1:
        return None
    if not (dmg_gates[0].start() <= calls[0].start() and calls[0].start() <= body.find("\nendif", dmg_gates[0].end())):
        return None
    m = dmg_gates[0]
    denom = 100 if m.group(1) == "64" else 1000
    raw = _num(m.group(2))
    ch = float(raw) / denom if raw is not None else 0.0
    if not (0 < ch <= 1):
        return None
    return SupportInfo(True, ch, f"multi-gate: sole damage gate Mto(1,${m.group(1)})<={m.group(2)}")


def classify_handler(name: str) -> SupportInfo:
    if name not in functions():
        return SupportInfo(False, 0.0, f"unknown function {name}")
    return classify_handler_body(functions()[name][1], name=name)


def unsupported_count() -> int:
    """OcF units whose primary handler is not on the supported allowlist."""
    n = 0
    for unit, lst in extract().items():
        for sk in lst:
            if not sk.supported:
                n += 1
                break
    return n


SPELL_ATTACK = {"ATTACK_TYPE_NORMAL", "ATTACK_TYPE_CHAOS"}  # historical E9 candidate set, not a verified engine pipeline
PHYSICAL_DAMAGE = {"DAMAGE_TYPE_NORMAL", "DAMAGE_TYPE_ENHANCED"}
NATIVE_DAMAGE_CALL = re.compile(r"\b(?:aVo|UnitDamageTarget|UnitDamagePoint|UnitDamagePointLoc)\(")
_CALL_NAME = re.compile(r"\b(\w+)\(")

_WRAPPER_CACHE: dict[str, bool] = {}


def _deals_damage(name: str, depth: int = 0) -> bool:
    """True when the map's own body for `name` reaches a native damage call (through wrappers too)."""
    if name in _WRAPPER_CACHE:
        return _WRAPPER_CACHE[name]
    entry = functions().get(name)
    if not entry or depth > 3:
        return False
    body = entry[1]
    if NATIVE_DAMAGE_CALL.search(body):
        _WRAPPER_CACHE[name] = True
        return True
    for inner in set(_CALL_NAME.findall(body)):
        if inner != name and inner in functions() and _deals_damage(inner, depth + 1):
            _WRAPPER_CACHE[name] = True
            return True
    _WRAPPER_CACHE[name] = False
    return False


def _damage_calls(body: str) -> list[re.Match]:
    found = list(NATIVE_DAMAGE_CALL.finditer(body))
    for m in _CALL_NAME.finditer(body):
        name = m.group(1)
        if name in ("aVo", "UnitDamageTarget", "UnitDamagePoint", "UnitDamagePointLoc"):
            continue
        if functions().get(name) and _deals_damage(name):
            found.append(m)
    return sorted(found, key=lambda m: m.start())


DAMAGE_HELPER = NATIVE_DAMAGE_CALL


def damage_type_arg(args: list, index: int):
    """The literal DAMAGE_TYPE_* argument at `index`, else None.

    aVo/UnitDamageTarget/UnitDamagePointLoc forward the caller's damagetype straight to the native
    (war3map-recovered.j:4479-4483, :5325-5329), so this argument IS the mitigation switch. A
    non-literal argument is recorded as None (undecoded) and never guessed.
    """
    if len(args) <= index:
        return None
    value = args[index].strip()
    return value if value.startswith("DAMAGE_TYPE_") else None


def is_spell(atype: str, dtype: str) -> bool:
    """Historical E9 bypass candidate heuristic ONLY (unverified); not generic spell/UNIVERSAL semantics."""
    return atype.strip() in SPELL_ATTACK and dtype.strip() not in PHYSICAL_DAMAGE


def _walk(fn: str, seen: set, depth: int = 0):
    if fn in seen or depth > 4 or fn not in functions():
        return
    seen.add(fn)
    body = functions()[fn][1]
    nxt = set(re.findall(r"function (\w+)", body[10:]))
    for v in re.findall(r"[,(](\w+)\)", body):
        if v in codevars():
            nxt.add(codevars()[v])
    for t in re.findall(r"Trigger(?:Execute|Evaluate)\((\w+)\)", body):
        nxt.update(trigger_fns().get(t, []))
    for n in nxt:
        _walk(n, seen, depth + 1)


def extract() -> dict:
    out = {}
    for code, var in re.findall(r"call OcF\(\$(\w{8}),(\w+)\)", text()):
        unit = bytes.fromhex(code).decode("latin1")
        fn = codevars().get(var, var)
        if fn not in functions():
            continue
        sk = Skill(unit, fn)
        hb = functions()[fn][1]
        info = classify_handler_body(hb, name=fn)
        sk.supported = info.supported
        sk.reason = info.reason
        sk.chance = info.chance if info.supported else 0.0
        mana_extra = info.supported and "mana gate" in info.reason
        seen: set = set(); _walk(fn, seen); sk.reach = sorted(seen)
        for f in sk.reach:
            b = functions()[f][1]
            _store = re.search(r"dHF\(as,2,Mto\(\$(\w+),\$(\w+)\)\)", b)
            if _store and "I2R(LoadInteger(RR,0,as*$1f4+2))" in b:
                sk.damage.append((int(_store.group(1), 16) + int(_store.group(2), 16)) / 2.0)
                # The stored roll is dealt by a later aVo in the same body, e.g. qZo's stored amount at
                # "aVo(...,I2R(LoadInteger(RR,0,as*$1f4+2)),1.,1.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)".
                _st = next((a for a in calls(b, "aVo") if len(a) > 6 and "as*$1f4+2" in a[2]), None)
                sk.damage_type.append(damage_type_arg(_st, 6) if _st else None)
            for a in calls(b, "UnitDamageTarget"):
                v = _num(a[2]) if len(a) > 2 else None
                if v and v >= 50 and not mana_extra:
                    sk.damage.append(v); sk.spell.append(len(a) > 6 and is_spell(a[5], a[6]))
                    sk.damage_type.append(damage_type_arg(a, 6))
            for a in calls(b, "aVo"):  # aVo: amount * yto(lo,hi) (uniform lo..hi)
                v = _num(a[2]) if len(a) > 4 else None
                lo, hi = (_num(a[3]), _num(a[4])) if len(a) > 4 else (None, None)
                if v and v >= 50 and not mana_extra:
                    sk.damage.append(v); sk.lo.append(lo if lo is not None else 1.0); sk.hi.append(hi if hi is not None else 1.0)
                    sk.spell.append(len(a) > 6 and is_spell(a[5], a[6]))
                    sk.damage_type.append(damage_type_arg(a, 6))
            _own, _own_type = [], []
            for a in calls(b, "aVo"):
                v = _num(a[2]) if len(a) > 4 else None
                if not (v and v >= 50):
                    continue
                lo, hi = (_num(a[3]), _num(a[4]))
                _own.append(v * ((lo + hi) / 2 if lo is not None and hi is not None else 1.0))
                _own_type.append(damage_type_arg(a, 6))
            for a in calls(b, "IHo"):  # IHo(VVo,HVo,BVo,dVo,qVo,fVo,tHo,attacktype,damagetype) :5325
                amt = _num(a[4]) if len(a) > 6 else None
                lo, hi = (_num(a[5]), _num(a[6])) if len(a) > 6 else (None, None)
                if amt and amt >= 50:
                    val = amt * ((lo + hi) / 2 if lo is not None and hi is not None else 1.0)
                    dtype = damage_type_arg(a, 8)
                    if _own:
                        sk.secondary.append(val); sk.secondary_type.append(dtype)
                    else:
                        sk.damage.append(val); sk.damage_type.append(dtype)
                    if _num(a[2]):
                        sk.radius.append(_num(a[2]))
            if any(True for _ in calls(b, "hft")) and not mana_extra:
                sk.primary += _own
                sk.primary_type += _own_type
            for nm in ("UnitDamagePointLoc", "UnitDamagePoint"):
                for a in calls(b, nm):
                    amt = _num(a[4] if nm.endswith("Loc") else a[5]) if len(a) > 5 else None
                    if amt and amt >= 50:
                        k = 5 if nm.endswith("Loc") else 6
                        sk.damage.append(amt); sk.radius.append(_num(a[2])); sk.spell.append(len(a) > k + 1 and is_spell(a[k], a[k + 1]))
                        sk.damage_type.append(damage_type_arg(a, k + 1))
            for a in calls(b, "hft"):
                if _num(a[1]): sk.radius.append(_num(a[1]))
                if len(a) > 4:
                    act = codevars().get(a[4].strip(), a[4].strip())
                    if act in functions():
                        for aa in calls(functions()[act][1], "aVo"):
                            v = _num(aa[2]) if len(aa) > 4 else None
                            if v and v >= 50 and not mana_extra:
                                lo, hi = (_num(aa[3]), _num(aa[4])) if len(aa) > 4 else (None, None)
                                sk.secondary.append(v * ((lo + hi) / 2 if lo is not None and hi is not None else 1.0))
                                sk.secondary_type.append(damage_type_arg(aa, 6))
            for a in calls(b, "GroupEnumUnitsInRangeOfLoc"):
                if _num(a[2]): sk.radius.append(_num(a[2]))
            for a in calls(b, "GroupEnumUnitsInRange"):
                if len(a) > 3 and _num(a[3]): sk.radius.append(_num(a[3]))
            sk.dummy_abilities += [bytes.fromhex(x).decode("latin1") for _, x in DUMMY.findall(b)]
        out.setdefault(unit, []).append(sk)
    return out
