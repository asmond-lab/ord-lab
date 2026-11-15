"""Audit: re-read every simulator citation and binary number from the unpack.

The w3u/w3q readers below are deliberately re-implemented so an ordr.objects parser
bug cannot confirm itself.
"""
from __future__ import annotations

import importlib
import json
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
UNPACK = ROOT / "waves" / "ordr-2331-rules" / "unpack"
SCRIPT = UNPACK / "war3map-recovered.j"
sys.path.insert(0, str(ROOT))

MODULES = (
    "rules", "episode", "objects", "economy", "combat", "lane", "portals",
    "upgrades", "skills", "skills_extract", "fidelity", "match",
)


def _cstr(buf: bytes, pos: int) -> tuple[str, int]:
    end = buf.find(b"\x00", pos)
    if end < 0:
        raise ValueError("unterminated string")
    return buf[pos:end].decode("latin-1"), end + 1


def parse_object_table(path: Path, level_field: bool = False) -> dict[str, dict[object, object]]:
    data = path.read_bytes()
    pos = 4
    out: dict[str, dict[object, object]] = {}
    for _ in range(2):
        count = struct.unpack_from("<I", data, pos)[0]
        pos += 4
        for _ in range(count):
            base = data[pos:pos + 4].decode("latin-1")
            new = data[pos + 4:pos + 8].decode("latin-1")
            pos += 8
            mods = struct.unpack_from("<I", data, pos)[0]
            pos += 4
            fields = out.setdefault(new or base, {})
            for _ in range(mods):
                mid = data[pos:pos + 4].decode("latin-1")
                typ = struct.unpack_from("<I", data, pos + 4)[0]
                pos += 8
                key: object = mid
                if level_field:
                    key = (mid, struct.unpack_from("<i", data, pos)[0])
                    pos += 8
                if typ == 0:
                    value: object = struct.unpack_from("<i", data, pos)[0]
                    pos += 4
                elif typ in (1, 2):
                    value = struct.unpack_from("<f", data, pos)[0]
                    pos += 4
                else:
                    value, pos = _cstr(data, pos)
                pos += 4
                fields[key] = value
    return out


def collect_citations() -> list[tuple[str, str, str]]:
    found: list[tuple[str, str, str]] = []

    def walk(name: str, value: object, depth: int) -> None:
        if depth > 2:
            return
        if type(value).__name__ == "CitedRule" and hasattr(value, "snippet"):
            found.append((name, str(getattr(value, "snippet")), str(getattr(value, "note", ""))))
            return
        if isinstance(value, (list, tuple)):
            for i, item in enumerate(value):
                walk(f"{name}[{i}]", item, depth + 1)
        elif isinstance(value, dict):
            for key, item in value.items():
                walk(f"{name}[{key!r}]", item, depth + 1)

    for mod_name in MODULES:
        module = importlib.import_module(f"ordr.{mod_name}")
        for attr, value in vars(module).items():
            if attr.startswith("__"):
                continue
            walk(f"ordr.{mod_name}.{attr}", value, 0)
    return found


def verify_snippets() -> tuple[list[dict], list[dict]]:
    text = SCRIPT.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()
    ok: list[dict] = []
    bad: list[dict] = []
    seen: set[str] = set()
    for name, snippet, note in collect_citations():
        if snippet in seen:
            continue
        seen.add(snippet)
        line_no = next((i for i, line in enumerate(lines, 1) if snippet in line), None)
        if line_no is None:
            first = snippet.splitlines()[0]
            line_no = next((i for i, line in enumerate(lines, 1) if first and first in line), None)
        if snippet in text:
            ok.append({"rule": name, "line": line_no, "occurrences": text.count(snippet), "snippet": snippet[:120]})
        else:
            bad.append({"rule": name, "snippet": snippet[:200], "note": note[:160]})
    return ok, bad


def verify_round_table(w3u: dict[str, dict[object, object]]) -> tuple[list[dict], list[dict]]:
    import re

    from ordr.episode import round_units
    from ordr.objects import jass_rawcode, load_round_unit_hp, read_boss_unit_ids, read_round_unit_ids
    from ordr.rules import Difficulty, spawns_per_player

    text = SCRIPT.read_text(encoding="utf-8", errors="replace")
    round_literals = {int(n): code for n, code in re.findall(r"set mv\[(\d+)\]=\$([0-9a-fA-F]{8})", text)}
    boss_literals = {int(n): code for n, code in re.findall(r"set hp\[(\d+)\]=\$([0-9a-fA-F]{8})", text)}
    ids = read_round_unit_ids(SCRIPT.read_bytes())
    bosses = read_boss_unit_ids(SCRIPT.read_bytes())
    ok: list[dict] = []
    bad: list[dict] = []
    for round_no in sorted(set(ids) | set(bosses)):
        is_boss_round = round_no % 10 == 0 and round_no <= 50
        post_50_boss = round_no > 50 and round_no % 5 == 0
        # For pre-50 `%10` rounds the boss replaces the wave, so the single spawn is the boss. For
        # post-50 boss rounds the wave and the boss are SEPARATE creations (hp[Dk] :52238 and
        # mv[Dk] :52265/:52277), and load_round_unit_hp reports the boss, so compare against it.
        expected_main = bosses[round_no] if (is_boss_round or post_50_boss) else ids[round_no]
        literal = boss_literals.get(round_no) if (is_boss_round or post_50_boss) else round_literals.get(round_no)
        expected_literal = jass_rawcode(int(literal, 16)) if literal else None
        # g0o creates the post-50 boss from hp[Dk] (:52238) and the wave from mv[Dk] (:52265/:52277)
        # as separate creations, so rounds 55/60/65 are 35 normal units PLUS one boss - not a boss
        # in place of the wave (which is what the pre-50 `%10` rounds do).
        expected_count = (1 if is_boss_round else 35) + (1 if round_no > 50 and round_no % 5 == 0 else 0)
        sim_raw, sim_hp = load_round_unit_hp(round_no)
        sim_units = round_units(round_no, Difficulty.EASY)
        raw_hp = w3u.get(expected_main, {}).get("uhpm")
        entry = {
            "round": round_no,
            "literal_id": expected_literal,
            "expected_id": expected_main,
            "sim_id": sim_raw,
            "expected_count": expected_count,
            "rules_count": spawns_per_player(round_no),
            "sim_count": len(sim_units),
            "unpack_hp": raw_hp,
            "sim_hp": sim_hp,
        }
        good = (
            expected_literal == expected_main
            and sim_raw == expected_main
            and expected_count == spawns_per_player(round_no) == len(sim_units)
            and _as_float(raw_hp) == _as_float(sim_hp)
        )
        (ok if good else bad).append(entry)
    return ok, bad


def _as_float(value: object) -> float:
    return float(str(value))


def _iut_callers(text: str) -> set[str]:
    import re
    out: set[str] = set()
    for m in re.finditer(r"call IUt\(", text):
        fn = text.rfind("function ", 0, m.start())
        out.add(text[fn + 9:text.find(" takes", fn)])
    return out


def verify_literals() -> tuple[list[dict], list[dict]]:
    text = SCRIPT.read_text(encoding="utf-8", errors="replace")
    checks = [
        ("easy round timer 32", "set Gv=32" in text),
        ("boss timer 60", "TimerStart(Mk,60.,false,vH)" in text),
        ("late boss timer uses kH", "TimerStart(Mk,Gv,false,kH)" in text),
        ("unit limit easy 100", "set Xp=$64" in text),
        ("unit limit hard 80", "set Xp=80" in text),
        ("unit limit hell 70", "set Xp=70" in text),
        ("unit limit god 55", "set Xp=55" in text),
        ("unit limit nightmare 50", "set Xp=50" in text),
        ("spawn tick 0.5s", "TimerStart(Kk,.5,true,SH)" in text),
        ("overflow check 0.5s", "TriggerRegisterTimerEvent(Rk,.5,true)" in text),
        ("death init", "set wp[v0o]=wp[v0o]-1" in text),
        ("ticket grants only in the 8 achievement handlers", _iut_callers(text) == {"I4F", "C5o", "gtQ", "Z4F", "W2F", "EoQ", "fwt", "r8F"}),
        ("quest Q017 ability A909", "GetUnitAbilityLevel(FirstOfGroup(vI),$41393039)>0" in text),
        ("quest Q001 ability A907", "GetUnitAbilityLevel(FirstOfGroup(vI),$41393037)>0" in text),
        ("quest Q003 type h067", "GetUnitTypeId(FirstOfGroup(vI))==$68303637" in text),
        ("quest three slots", bool(__import__("re").search(r"dA\[\w+\*3\+", text))),
        ("heritage casino locks h06B", "SetPlayerTechMaxAllowed(Player(hPo),$68303642,0)" in text),
        ("heritage exchange locks h06D", "SetPlayerTechMaxAllowed(Player(hPo),$68303644,0)" in text),
        ("heritage has three branches", text.count("set pv[hPo]=") == 3),
        ("hidden creep1 handler", "1단계 크립" in text),
        ("hidden creep2 handler", "2단계 크립" in text),
        ("hidden creep3 handler", "3단계 크립" in text),
        ("hidden seaking mission", "JcF($6f30324e,FB)" in text),
        ("mission bell", "미션 :: 황금 종을 울려라" in text),
        ("mission door", "미션 :: 정의의 문 파괴" in text),
        ("mission souls", "미션 :: 영혼 해방" in text),
        ("mission demolition", "미션 :: 신속한 철거" in text),
        ("mission destroy king", "미션 :: 파괴왕" in text),
        ("search unlock research R009", "SetPlayerTechResearched(Player(hgt),$52303039,1)" in text),
        ("search find coin flip", "set FjF=Mto(1,2)" in text),
        ("search common wisp grant", "call XEt(Player(fOF),QjF)" in text),
        ("search skill cast", "call bqt(pQF,vQF,2000.,$12c,false)" in text),
        ("search ability A05D registered", "call Kdt(12,$41303544,Sxt)" in text),
        ("mission fast unique", "미션 :: 패스트유니크" in text),
        ("fast unique gate", "GetUnitAbilityLevel(FirstOfGroup(vI),$41304239)>0 and Dk<8" in text),
        ("fast unique reward", "call XEt(Player(kqt),1)" in text),
        ("search count flag ES", "set ES[aNo]=true" in text),
        ("nami unit h02P", "GetUnitTypeId(lNo)==$68303250" in text),
        ("trait ability A0RM levels up", "$4130524d" in text and "IncUnitAbilityLevel(" in text),
        ("mission admiral", "미션 :: 해군대장 저지" in text),
        ("quest today-only", "qt[djF]>=11" in text and "오늘만산다" in text),
        ("gamble fail counter", "set LE[DnF]=LE[DnF]+1" in text),
        ("gamble fail quest", "'도박실패(하급)' 완료" in text),
        ("high gamble failure", "고급유닛 도박" in text and "UE[GnF]" in text),
        ("easy end at ffo==40", "elseif ffo==40 then" in text),
        ("story6 item roll 5%", "if Mto(1,$64)<=5 then" in text),
        ("story6 item grant AI00", "myo(Player(n9Q),$41493030)" in text),
        ("AI00 maps to A0KM", "Lvo==$41493030 then" in text and "call UnitAddAbility(y[mvo],$41304b4d)" in text),
    ]
    ok = [{"check": n} for n, passed in checks if passed]
    bad = [{"check": n} for n, passed in checks if not passed]
    return ok, bad


def verify_binary() -> tuple[list[dict], list[dict]]:
    w3u = parse_object_table(UNPACK / "war3map.w3u")
    w3q = parse_object_table(UNPACK / "war3map.w3q", level_field=True)
    w3a = parse_object_table(UNPACK / "war3map.w3a", level_field=True)
    w3b = parse_object_table(UNPACK / "war3map.w3b")
    checks: list[tuple[str, object, object]] = []

    def field(table: dict[str, dict[object, object]], raw: str, key: object):
        return table.get(raw, {}).get(key)

    checks.append(("o00I uhpm", field(w3u, "o00I", "uhpm"), 135))
    checks.append(("o01V uhpm", field(w3u, "o01V", "uhpm"), 14500))
    checks.append(("h003 ua1b", field(w3u, "h003", "ua1b"), 28))
    checks.append(("h003 ua1r", field(w3u, "h003", "ua1r"), 420))
    checks.append(("h00U ua1b", field(w3u, "h00U", "ua1b"), 86))
    checks.append(("h00U ua1r", field(w3u, "h00U", "ua1r"), 615))
    for raw in ("H0C4", "H05M"):
        checks.append((f"{raw} ua1b", field(w3u, raw, "ua1b"), 42525))
        checks.append((f"{raw} ua1r", field(w3u, raw, "ua1r"), 625))
    checks.append(("h06B ugol", field(w3u, "h06B", "ugol"), 200))
    checks.append(("h06B ulum", field(w3u, "h06B", "ulum"), 1))
    checks.append(("h06F ugol", field(w3u, "h06F", "ugol"), 10))
    checks.append(("h0AX ugol", field(w3u, "h0AX", "ugol"), 100))
    checks.append(("H0AZ ugol", field(w3u, "H0AZ", "ugol"), 500))
    checks.append(("o01Y present", "o01Y" in w3u, True))
    checks.append(("R00O in w3q", "R00O" in w3q, True))
    checks.append(("R00B in w3q", "R00B" in w3q, True))
    checks.append(("A0KM Oae2 attack speed", round(_as_float(field(w3a, "A0KM", ("Oae2", 1))), 3), 0.1))
    checks.append(("o02N uhpm", field(w3u, "o02N", "uhpm"), 36000000))
    checks.append(("o02N udef", field(w3u, "o02N", "udef"), 141))
    checks.append(("o02N umvs", field(w3u, "o02N", "umvs"), 0))
    checks.append(("n00E uhpm", field(w3u, "n00E", "uhpm"), 360000))
    checks.append(("n00E udef", field(w3u, "n00E", "udef"), 27))
    checks.append(("n00F uhpm", field(w3u, "n00F", "uhpm"), 1000000))
    checks.append(("n00F udef", field(w3u, "n00F", "udef"), 125))
    checks.append(("n00G uhpm", field(w3u, "n00G", "uhpm"), 1200000))
    checks.append(("n00G udef", field(w3u, "n00G", "udef"), 150))
    checks.append(("n002 uhpm", field(w3u, "n002", "uhpm"), 255150))
    checks.append(("n002 udef", field(w3u, "n002", "udef"), 29))
    checks.append(("n00C uhpm", field(w3u, "n00C", "uhpm"), 140000000))
    checks.append(("n00C udef", field(w3u, "n00C", "udef"), 210))
    checks.append(("o02Q uhpm", field(w3u, "o02Q", "uhpm"), 33700000))
    checks.append(("o02Q udef", field(w3u, "o02Q", "udef"), 140))
    checks.append(("A05D acdn L1", field(w3a, "A05D", ("acdn", 1)), 100.0))
    checks.append(("A05D acdn L2", field(w3a, "A05D", ("acdn", 2)), 80.0))
    checks.append(("B005 bhps", field(w3b, "B005", "bhps"), 6500000.0))
    checks.append(("B004 bhps", field(w3b, "B004", "bhps"), 300000000.0))
    checks.append(("B008 bhps", field(w3b, "B008", "bhps"), 10000.0))

    ok: list[dict] = []
    bad: list[dict] = []
    for name, got, want in checks:
        entry = {"check": name, "got": got, "want": want}
        (ok if got == want else bad).append(entry)

    from ordr.objects import load_round_unit_hp, load_unit_attack, load_unit_range, load_unit_cost
    cross: list[tuple[str, object, object]] = [
        ("ordr round1 hp", load_round_unit_hp(1)[1], field(w3u, "o00I", "uhpm")),
        ("ordr h003 attack", load_unit_attack("h003")[0], field(w3u, "h003", "ua1b")),
        ("ordr h003 range", load_unit_range("h003"), field(w3u, "h003", "ua1r")),
        ("ordr h06B cost", load_unit_cost("h06B"), (field(w3u, "h06B", "ugol"), field(w3u, "h06B", "ulum"))),
    ]
    for name, sim, raw in cross:
        entry = {"check": name, "sim": sim, "unpack": raw}
        (ok if sim == raw else bad).append(entry)
    return ok, bad


def main() -> int:
    ok_snips, bad_snips = verify_snippets()
    ok_bins, bad_bins = verify_binary()
    w3u_table = parse_object_table(UNPACK / "war3map.w3u")
    ok_rounds, bad_rounds = verify_round_table(w3u_table)
    ok_lits, bad_lits = verify_literals()
    ambiguous = sorted(
        ({"rule": item["rule"], "occurrences": item["occurrences"], "snippet": item["snippet"]}
         for item in ok_snips if item.get("occurrences", 1) > 1),
        key=lambda x: -x["occurrences"],
    )
    report = {
        "script_lines": len(SCRIPT.read_text(encoding="utf-8", errors="replace").splitlines()),
        "cited_snippets_checked": len(ok_snips) + len(bad_snips),
        "cited_snippets_ok": len(ok_snips),
        "cited_snippets_missing": bad_snips,
        "ambiguous_snippets": ambiguous[:40],
        "ambiguous_snippet_count": len(ambiguous),
        "literal_checks_ok": len(ok_lits),
        "literal_checks_failed": bad_lits,
        "round_table_ok": len(ok_rounds),
        "round_table_failed": bad_rounds,
        "binary_checks_ok": len(ok_bins),
        "binary_checks_failed": bad_bins,
    }
    out = ROOT / "scratch" / "rule_audit.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(report, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"cited snippets: {len(ok_snips)} ok, {len(bad_snips)} missing")
    for item in bad_snips:
        print("  MISSING", item["rule"], "|", item["snippet"][:100])
    print(f"ambiguous snippets (found more than once): {len(ambiguous)}")
    for item in ambiguous[:10]:
        print("  AMBIGUOUS", item["rule"], "x", item["occurrences"])
    print(f"literal checks: {len(ok_lits)} ok, {len(bad_lits)} failed")
    for item in bad_lits:
        print("  LITERAL MISSING", item["check"])
    print(f"round table: {len(ok_rounds)} ok, {len(bad_rounds)} failed")
    for item in bad_rounds[:10]:
        print("  ROUND MISMATCH", item)
    print(f"binary checks: {len(ok_bins)} ok, {len(bad_bins)} failed")
    for item in bad_bins:
        print("  MISMATCH", item)
    print("report written:", out.relative_to(ROOT))
    return 0 if not bad_snips and not bad_bins and not bad_lits and not bad_rounds else 1


if __name__ == "__main__":
    raise SystemExit(main())
