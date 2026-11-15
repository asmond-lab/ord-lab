"""Write ``snapshot.json``: the final Python archive snapshot (freeze-once).

Owner decision (2026-11-10): once the Rust port is complete, Rust alone is used and
Python is retired. ``ordr/`` is an archive plus a one-time verification baseline.
So the oracle is frozen ONCE and never re-frozen. This script records that single
snapshot: every ported file with sha256 + LOC, the mandated map/script anchors, the
parsed map-data inputs, the narrow set the Rust port actually consumes, and the
hashes of the immutable provenance files (``freeze.json``, ``golden.json``).

``freeze.json`` is NOT touched: it is the provenance of ``golden.json`` (the sources
that generated the fixtures), and it must stay immutable. ``snapshot.json`` records
the state of the repository at the moment the archive was declared final.

Usage (from the repo root):

    python rust/oracle/snapshot.py           # rewrite snapshot.json
    python rust/oracle/snapshot.py --check   # compare disk to snapshot.json
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]

sys.path.insert(0, str(HERE))
import golden  # noqa: E402  (PORTED_FILES / ORACLE_DEPENDENCY_FILES / anchors)

SCHEMA = "ordr-oracle-snapshot/1"
CREATED = "2026-11-10"
DELTA_DOC = "rust/oracle/POST_SNAPSHOT_DELTA.md"

# Modules the golden actually executes (the import closure of `golden.py`'s three
# layer builders, measured on 2026-11-10). Everything else under ordr/ - training,
# eval, policies, curriculum, evolution, story wiring - is NOT consumed by the
# oracle, so its drift must never invalidate the freeze.
NARROW_FILES = (
    "ordr/__init__.py",
    "ordr/action_audit.py",
    "ordr/action_interface.py",
    "ordr/action_inventory.py",
    "ordr/berry.py",
    "ordr/combat.py",
    "ordr/data_skills.py",
    "ordr/env.py",
    "ordr/episode.py",
    "ordr/fidelity.py",
    "ordr/fusion.py",
    "ordr/fusion_counters.py",
    "ordr/fusion_quest.py",
    "ordr/game_clock.py",
    "ordr/helper_kc.py",
    "ordr/hidden.py",
    "ordr/navigation.py",
    "ordr/objects.py",
    "ordr/portals.py",
    "ordr/quest_source.py",
    "ordr/rules.py",
    "ordr/shop_h062.py",
    "ordr/skills.py",
    "ordr/skills_extract.py",
    "ordr/trait_skills.py",
    "ordr/trait_use.py",
    "ordr/unit_state.py",
    "ordr/upgrades.py",
    "ordr/wildcard_board.py",
    "ordr/world.py",
)


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def loc(path: Path) -> int:
    return len(path.read_bytes().decode("utf-8", errors="replace").splitlines())


def build() -> dict:
    if sha256_file(ROOT / golden.MAP_PATH) != golden.MAP_SHA256:
        raise SystemExit(f"map hash is not the mandated anchor: {golden.MAP_PATH}")
    if sha256_file(ROOT / golden.SCRIPT_PATH) != golden.SCRIPT_SHA256:
        raise SystemExit(f"script hash is not the mandated anchor: {golden.SCRIPT_PATH}")

    narrow = set(NARROW_FILES)
    entries = []
    for rel in golden.PORTED_FILES + golden.ORACLE_DEPENDENCY_FILES + ("ordr/__init__.py",):
        p = ROOT / rel
        if p.exists():
            entries.append(
                {
                    "path": rel,
                    "exists": True,
                    "sha256": sha256_file(p),
                    "loc": loc(p),
                    "role": "oracle-consumed" if rel in narrow else "reference",
                }
            )
        else:
            entries.append({"path": rel, "exists": False, "sha256": None, "loc": 0, "role": "absent"})

    present = [e for e in entries if e["exists"]]
    narrow_present = [e for e in present if e["path"] in narrow]

    data = {}
    for name in golden.DATA_FILES:
        p = golden.UNPACK / name
        rel = f"waves/ordr-2331-rules/unpack/{name}"
        if p.exists():
            data[name] = {"path": rel, "sha256": sha256_file(p), "size": p.stat().st_size}
        else:
            data[name] = {"path": rel, "exists": False}

    freeze_path = HERE / "freeze.json"
    golden_path = HERE / "golden.json"
    return {
        "schema": SCHEMA,
        "policy": {
            "freeze_once": True,
            "created": CREATED,
            "authority": "golden.json",
            "rule": (
                "This snapshot is final. Never re-freeze it and never regenerate golden.json from a "
                "moving tree. Post-snapshot edits to ordr/ are recorded as deltas and implemented in "
                "Rust; they are not folded back into the oracle."
            ),
        },
        "python_status": (
            "archive: `ordr/` is retained as a reference implementation and as the one-time source of "
            "golden.json. It is not updated to match later lane work, and it is not used by the Rust port."
        ),
        "map": {"path": golden.MAP_PATH, "sha256": golden.MAP_SHA256, "size": (ROOT / golden.MAP_PATH).stat().st_size},
        "script": {
            "path": golden.SCRIPT_PATH,
            "sha256": golden.SCRIPT_SHA256,
            "size": (ROOT / golden.SCRIPT_PATH).stat().st_size,
        },
        "data": data,
        "files": entries,
        "totals": {
            "files": len(present),
            "missing": len(entries) - len(present),
            "loc": sum(e["loc"] for e in present),
            "narrow_files": len(narrow_present),
            "narrow_loc": sum(e["loc"] for e in narrow_present),
        },
        "narrow": {
            "basis": (
                "import closure of golden.py's build_layer1/2/3, measured 2026-11-10: only these modules "
                "can change a golden fixture, so only these are drift-checked by verify.py"
            ),
            "files": sorted(narrow),
        },
        "provenance": {
            "freeze_json": {"path": "rust/oracle/freeze.json", "sha256": sha256_file(freeze_path), "immutable": True},
            "golden_json": {"path": "rust/oracle/golden.json", "sha256": sha256_file(golden_path), "immutable": True},
            "note": (
                "golden.json was generated from the sources pinned in freeze.json (2026-11-10 10:37), NOT "
                "from this snapshot. frozen_sources/manifest.json keeps the byte-exact drifted modules."
            ),
        },
        "post_snapshot_delta": DELTA_DOC,
    }


def dump(payload: dict) -> str:
    return json.dumps(payload, sort_keys=True, indent=2, ensure_ascii=False, allow_nan=False) + "\n"


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Write or check the final Python archive snapshot.")
    ap.add_argument("--out", type=Path, default=HERE / "snapshot.json")
    ap.add_argument("--check", action="store_true", help="compare snapshot.json to the tree instead of writing")
    args = ap.parse_args(argv)

    text = dump(build())
    if args.check:
        if not args.out.exists():
            print(f"MISSING {args.out}", file=sys.stderr)
            return 1
        if args.out.read_text(encoding="utf-8") != text:
            print(f"SNAPSHOT DRIFT {args.out}", file=sys.stderr)
            return 1
        print(f"snapshot is unchanged: {args.out}")
        return 0
    args.out.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.out} ({len(text)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
