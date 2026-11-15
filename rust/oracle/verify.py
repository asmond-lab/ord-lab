"""Verify the frozen oracle manifest.

Policy (owner decision, 2026-11-10): the oracle is frozen ONCE. ``ordr/`` is an
archive plus a one-time verification baseline; the Rust port alone continues after
this point. Therefore this script checks a fixed snapshot, never a moving tree:

* ``snapshot.json`` (default when present) -- the final archive snapshot. Drift in a
  module the golden actually executes (``role: oracle-consumed``) is fatal; drift in
  a reference-only module (training, eval, policies, ...) is reported as a note and
  ignored, because such work can never change a fixture. ``--strict`` makes every
  drift fatal.
* ``freeze.json`` (legacy / ``--freeze``) -- the provenance manifest of
  ``golden.json``. It stays immutable; ``snapshot.json`` pins its hash.

Both modes check the mandated map/script anchors, the parsed map-data inputs, the
file/LOC totals, and that ``golden.json``'s meta still names the sources pinned in
``freeze.json`` (a golden generated under a different manifest is reported).

Usage:
    python rust/oracle/verify.py [--freeze PATH] [--strict]
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]

MAP_SHA256 = "d79290d342f941b486052762f32180fdca17c9e38562e51767859f0301581976"
SCRIPT_SHA256 = "e0f193b1924d0f53e33bb4d2c1f64e76d1bb47fe23cd723d0eea7bb44a0cbbcb"

SNAPSHOT_SCHEMA = "ordr-oracle-snapshot/1"
FREEZE_SCHEMA = "ordr-oracle-freeze/1"


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def loc(path: Path) -> int:
    return len(path.read_bytes().decode("utf-8", errors="replace").splitlines())


def _check_anchor(errors: list[str], kind: str, entry: dict, mandated: str) -> None:
    if entry.get("sha256") != mandated:
        errors.append(f"manifest {kind} hash is not the mandated anchor: {entry.get('sha256')!r}")
    rel = entry.get("path")
    if not rel:
        errors.append(f"manifest is missing a {kind} path")
        return
    p = ROOT / rel
    if not p.exists():
        errors.append(f"missing anchor file: {rel}")
        return
    actual = sha256_file(p)
    if actual != mandated:
        errors.append(f"ANCHOR DRIFT {rel}: sha256 {actual} != {mandated}")


def _golden_meta_errors(errors: list[str], freeze: dict) -> None:
    """golden.json must still name the sources pinned in the provenance manifest."""
    golden = HERE / "golden.json"
    if not golden.exists():
        return
    try:
        meta = json.loads(golden.read_text(encoding="utf-8")).get("meta", {})
    except json.JSONDecodeError as exc:
        errors.append(f"cannot read golden.json meta: {exc}")
        return
    if not meta:
        return
    if meta.get("map_sha256") != MAP_SHA256:
        errors.append("golden.json was generated against a different map hash")
    if meta.get("script_sha256") != SCRIPT_SHA256:
        errors.append("golden.json was generated against a different script hash")
    recorded = meta.get("source_sha256") or {}
    for entry in freeze.get("files") or []:
        rel = entry.get("path")
        if entry.get("exists") and recorded.get(rel) != entry.get("sha256"):
            errors.append(f"golden.json source hash disagrees with freeze for {rel}")


def check(manifest_path: Path | None = None, strict: bool = False) -> tuple[list[str], list[str]]:
    errors: list[str] = []
    notes: list[str] = []

    if manifest_path is None:
        manifest_path = HERE / "snapshot.json"
        if not manifest_path.exists():
            manifest_path = HERE / "freeze.json"
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return [f"cannot read manifest {manifest_path}: {exc}"], notes

    schema = manifest.get("schema")
    if schema not in (SNAPSHOT_SCHEMA, FREEZE_SCHEMA):
        errors.append(f"unexpected manifest schema: {schema!r}")
    is_snapshot = schema == SNAPSHOT_SCHEMA

    _check_anchor(errors, "map", manifest.get("map", {}), MAP_SHA256)
    _check_anchor(errors, "script", manifest.get("script", {}), SCRIPT_SHA256)

    files = manifest.get("files")
    if not isinstance(files, list) or not files:
        errors.append("manifest has no files list")
        files = []

    present = 0
    total_loc = 0
    narrow_present = 0
    narrow_loc = 0
    narrow_set = set((manifest.get("narrow") or {}).get("files") or [])
    for entry in files:
        rel = entry.get("path")
        if not rel:
            errors.append(f"manifest entry without path: {entry!r}")
            continue
        p = ROOT / rel
        narrowing = is_snapshot and bool(narrow_set) and rel in narrow_set
        exists = bool(entry.get("exists"))
        if exists:
            if not p.exists():
                errors.append(f"MISSING {rel} (present at snapshot time)")
                continue
            present += 1
            actual_sha = sha256_file(p)
            actual_loc = loc(p)
            total_loc += actual_loc
            if narrowing:
                narrow_present += 1
                narrow_loc += actual_loc
            if actual_sha != entry.get("sha256") or actual_loc != entry.get("loc"):
                what = []
                if actual_sha != entry.get("sha256"):
                    what.append(f"sha256 {actual_sha[:16]} != {str(entry.get('sha256'))[:16]}")
                if actual_loc != entry.get("loc"):
                    what.append(f"loc {actual_loc} != {entry.get('loc')}")
                msg = f"DRIFT {rel}: " + ", ".join(what)
                if narrowing or strict or not is_snapshot:
                    errors.append(msg)
                else:
                    notes.append(f"reference drift ignored (not consumed by golden): {rel}")
        else:
            if p.exists():
                msg = f"APPEARED {rel}: absent at snapshot time, present now"
                if strict or not is_snapshot:
                    errors.append(msg)
                else:
                    notes.append(msg)

    totals = manifest.get("totals", {})
    if totals.get("files") != present:
        errors.append(f"TOTAL DRIFT files: manifest says {totals.get('files')}, found {present}")
    if totals.get("loc") != total_loc:
        errors.append(f"TOTAL DRIFT loc: manifest says {totals.get('loc')}, found {total_loc}")
    if is_snapshot:
        if totals.get("narrow_files") != narrow_present:
            errors.append(f"TOTAL DRIFT narrow_files: manifest says {totals.get('narrow_files')}, found {narrow_present}")
        if totals.get("narrow_loc") != narrow_loc:
            errors.append(f"TOTAL DRIFT narrow_loc: manifest says {totals.get('narrow_loc')}, found {narrow_loc}")

    for name, entry in (manifest.get("data") or {}).items():
        rel = entry.get("path")
        p = ROOT / rel if rel else None
        if p is None or not p.exists():
            errors.append(f"MISSING map data {name}: {rel}")
            continue
        actual = sha256_file(p)
        if entry.get("sha256") != actual:
            errors.append(f"HASH DRIFT {name}: {actual} != {entry.get('sha256')}")
        if "size" in entry and entry["size"] != p.stat().st_size:
            errors.append(f"SIZE DRIFT {name}: {p.stat().st_size} != {entry['size']}")

    provenance = manifest.get("provenance") or {}
    if is_snapshot:
        for key in ("freeze_json", "golden_json"):
            entry = provenance.get(key) or {}
            rel = entry.get("path")
            p = ROOT / rel if rel else None
            if p is None or not p.exists():
                errors.append(f"missing provenance file {key}: {rel}")
                continue
            actual = sha256_file(p)
            if entry.get("sha256") != actual:
                errors.append(f"PROVENANCE DRIFT {rel}: {actual} != {entry.get('sha256')}")

    # The golden's meta is checked against freeze.json (its provenance), not against
    # the snapshot: the snapshot is allowed to differ from the golden's sources.
    freeze_path = HERE / "freeze.json"
    if freeze_path.exists():
        try:
            freeze = json.loads(freeze_path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as exc:
            errors.append(f"cannot read freeze.json: {exc}")
            freeze = {}
        if freeze:
            _golden_meta_errors(errors, freeze)
    elif not is_snapshot:
        errors.append("missing freeze.json (provenance manifest of golden.json)")

    label = "snapshot" if is_snapshot else "freeze"
    if not errors:
        extra = f", narrow {narrow_present} files / {narrow_loc} LOC" if is_snapshot else ""
        print(f"OK ({label}): {present} files, {total_loc} LOC{extra}, map+script anchors match, golden provenance intact")
        for note in notes:
            print(f"  note: {note}")
    return errors, notes


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Verify the frozen oracle manifest (freeze-once).")
    ap.add_argument("--freeze", type=Path, default=None, help="manifest path (default: snapshot.json, else freeze.json)")
    ap.add_argument("--strict", action="store_true", help="treat drift in reference-only files as failure too")
    args = ap.parse_args(argv)
    errors, notes = check(args.freeze, strict=args.strict)
    if errors:
        print(f"FREEZE VERIFY FAILED: {len(errors)} problem(s)", file=sys.stderr)
        for err in errors:
            print(f"  {err}", file=sys.stderr)
        for note in notes:
            print(f"  note: {note}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
