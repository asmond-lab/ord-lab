"""Field-by-field diff of a Rust-port candidate JSON against the golden oracle.

The candidate must be a JSON document with the same shape as rust/oracle/golden.json
(keys: meta, layer1, layer2, layer3). Every leaf is compared; type changes count
as mismatches (a Rust f64 must stay a JSON float even when its value is integral).

Output: exact path, expected vs actual for the first --max-report mismatches, a
total count, and a per-layer breakdown. Exit code is 1 on any mismatch.

Usage:
    python rust/oracle/diff.py candidate.json
    python rust/oracle/diff.py candidate.json --golden rust/oracle/golden.json
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
PRIMITIVES = (bool, int, float, str, type(None))


def child_path(path: str, key: str) -> str:
    if key and all(c.isalnum() or c in "_@," for c in key):
        return f"{path}.{key}"
    return f"{path}[{key!r}]"


def short(value, limit: int = 180) -> str:
    try:
        text = json.dumps(value, ensure_ascii=False, allow_nan=False)
    except (TypeError, ValueError):
        text = repr(value)
    if len(text) > limit:
        text = text[:limit] + f"... ({len(text)} chars)"
    return text


def kind_name(value) -> str:
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "bool"
    if isinstance(value, int):
        return "int"
    if isinstance(value, float):
        return "float"
    if isinstance(value, str):
        return "str"
    if isinstance(value, list):
        return "list"
    if isinstance(value, dict):
        return "dict"
    return type(value).__name__


class Diff:
    def __init__(self, max_report: int) -> None:
        self.max_report = max_report
        self.total = 0
        self.shown = 0
        self.by_section: dict[str, int] = {}

    def record(self, section: str, path: str, expected, actual, note: str = "") -> None:
        self.total += 1
        self.by_section[section] = self.by_section.get(section, 0) + 1
        if self.shown < self.max_report:
            self.shown += 1
            suffix = f"  ({note})" if note else ""
            print(f"MISMATCH {self.total}: {path}{suffix}")
            print(f"  expected: {kind_name(expected)} {short(expected)}")
            print(f"  actual:   {kind_name(actual)} {short(actual)}")

    def walk(self, expected, actual, path: str, section: str) -> None:
        if isinstance(expected, dict) and isinstance(actual, dict):
            for key in sorted(set(expected) | set(actual), key=str):
                sub = child_path(path, str(key))
                if key not in actual:
                    self.record(section, sub, expected[key], "<missing>", "missing in candidate")
                elif key not in expected:
                    self.record(section, sub, "<missing>", actual[key], "extra in candidate")
                else:
                    self.walk(expected[key], actual[key], sub, section)
            return
        if isinstance(expected, list) and isinstance(actual, list):
            if len(expected) != len(actual):
                self.record(section, path, f"list[{len(expected)}]", f"list[{len(actual)}]", "length")
            for i in range(min(len(expected), len(actual))):
                self.walk(expected[i], actual[i], f"{path}[{i}]", section)
            return
        if type(expected) is not type(actual):
            self.record(section, path, expected, actual, f"type {kind_name(expected)} -> {kind_name(actual)}")
            return
        if isinstance(expected, PRIMITIVES):
            if expected != actual:
                self.record(section, path, expected, actual)
            return
        self.record(section, path, expected, actual, "uncomparable value")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Diff a Rust-port candidate JSON against the golden oracle.")
    ap.add_argument("candidate", type=Path)
    ap.add_argument("--golden", type=Path, default=HERE / "golden.json")
    ap.add_argument("--max-report", type=int, default=50)
    args = ap.parse_args(argv)

    try:
        golden = json.loads(args.golden.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        print(f"cannot read golden {args.golden}: {exc}", file=sys.stderr)
        return 2
    try:
        candidate = json.loads(args.candidate.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        print(f"cannot read candidate {args.candidate}: {exc}", file=sys.stderr)
        return 2

    diff = Diff(args.max_report)
    if not isinstance(candidate, dict):
        diff.record("$", "$", "dict", candidate, "candidate root is not an object")
    else:
        for key in sorted(set(golden) | set(candidate), key=str):
            section = str(key)
            if key not in candidate:
                diff.record(section, f"$.{section}", golden[key], "<missing>", "section missing in candidate")
            elif key not in golden:
                diff.record(section, f"$.{section}", "<missing>", candidate[key], "extra section in candidate")
            else:
                diff.walk(golden[key], candidate[key], f"$.{section}", section)

    if diff.total == 0:
        print(f"MATCH: {args.candidate} reproduces {args.golden.name} field-for-field")
        return 0

    print()
    print(f"MISMATCHES: {diff.total} (showing {diff.shown})")
    for section, count in sorted(diff.by_section.items()):
        print(f"  {section}: {count}")
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
