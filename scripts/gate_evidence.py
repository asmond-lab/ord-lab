"""Read-only gate evidence: citations, tests, and eval logs in one artifact."""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

MAP_PATH = Path(r"C:/Users/123/Documents/Warcraft III/Maps/Download/ORDR_S2_2.331[R].w3x")
MAP_BYTES = 114_758_913


def map_identity() -> dict:
    return {"path": str(MAP_PATH), "exists": MAP_PATH.exists(),
            "size": MAP_PATH.stat().st_size if MAP_PATH.exists() else None,
            "expected_size": MAP_BYTES,
            "size_matches": MAP_PATH.exists() and MAP_PATH.stat().st_size == MAP_BYTES}


def audit_evidence() -> dict:
    report = ROOT / "scratch" / "rule_audit.json"
    if not report.exists():
        return {"present": False}
    j = json.loads(report.read_text(encoding="utf8"))
    return {
        "present": True,
        "script_lines": j.get("script_lines"),
        "cited_snippets_checked": j.get("cited_snippets_checked"),
        "cited_snippets_ok": j.get("cited_snippets_ok"),
        "cited_snippets_missing": len(j.get("cited_snippets_missing") or []),
        "literal_checks_ok": j.get("literal_checks_ok"),
        "literal_checks_failed": len(j.get("literal_checks_failed") or []),
        "round_table_ok": j.get("round_table_ok"),
        "round_table_failed": len(j.get("round_table_failed") or []),
        "note": "produced by scripts/audit_rules.py, which re-reads the unpack for every citation",
    }


def test_evidence() -> dict:
    proc = subprocess.run([sys.executable, "-m", "unittest", "discover", "-s", "tests", "-p", "test_*.py"],
                          cwd=str(ROOT), capture_output=True, text=True)
    tail = (proc.stderr or proc.stdout).strip().splitlines()[-1:]
    return {"returncode": proc.returncode, "ok": proc.returncode == 0, "summary": tail[0] if tail else ""}


def eval_evidence() -> dict:
    logs = sorted((ROOT / "logs").glob("eval_*.jsonl"))
    rows = []
    for path in logs:
        episodes = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
        episodes = [e for e in episodes if "seed" in e]
        if not episodes:
            continue
        n = len(episodes)
        rows.append({
            "log": path.name,
            "difficulty": (episodes[0].get("difficulty") or path.stem.split("_")[1]).upper(),
            "episodes": n,
            "clear_rate": round(sum(1 for e in episodes if e.get("win")) / n, 4),
            "ucz_map_rate": round(sum(1 for e in episodes if e.get("ucz_map")) / n, 4),
            "ucz_strict_rate": round(sum(1 for e in episodes if e.get("ucz_strict")) / n, 4),
            "meets_100_episode_floor": n >= 100,
        })
    rows.sort(key=lambda r: r["log"])
    latest = {}
    for row in rows:
        if row["meets_100_episode_floor"]:
            latest[row["difficulty"].upper()] = row
    return {"logs": rows, "latest_per_difficulty": latest}


def main() -> int:
    payload = {
        "map": map_identity(),
        "requirement_1_citations": audit_evidence(),
        "requirement_2_tests": test_evidence(),
        "requirement_3_eval_logs": eval_evidence(),
    }
    out = ROOT / "scratch" / "gate_evidence.json"
    out.write_text(json.dumps(payload, indent=1, ensure_ascii=False), encoding="utf-8")
    print(json.dumps({k: (v if k == "map" else "see scratch/gate_evidence.json") for k, v in payload.items()}))
    print("wrote", out)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
