"""Frozen-oracle fixture generator for the Rust port of ordr.

The Python implementation is the ORACLE: the Rust port must reproduce these
bytes exactly. This script produces

  * ``freeze.json``  -- sha256 + LOC for every ported source file, plus the map,
    the recovered script and the parsed map-data inputs. ``verify.py`` re-reads
    it and fails loudly on drift.
  * ``golden.json``  -- deterministic fixtures in three layers:
      layer1  map parsers (no RNG)
      layer2  the shared map-OI LCG stream (RNG arithmetic)
      layer3  scripted episodes on pinned seeds (RNG + full simulator state)

Everything that could vary is pinned: seeds, the derived OI seed, the action
sequence (a hard-coded literal list, not a policy), and JSON key ordering. No
wall clock, no timestamps, no trained model, no teacher.

Usage (from the repo root):

    python rust/oracle/golden.py --freeze   # rewrite freeze.json
    python rust/oracle/golden.py            # rewrite golden.json
    python rust/oracle/golden.py --check    # regenerate and compare to disk

Do not modify anything under ordr/ from here.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import random
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from ordr import action_audit, action_inventory, data_skills, fusion, hidden, objects, upgrades, wildcard_board
from ordr.combat import ROLL_MODULUS, RollState
from ordr.env import EpisodeEnv
from ordr.quest_source import mto_value
from ordr.rules import Difficulty

UNPACK = ROOT / "waves" / "ordr-2331-rules" / "unpack"
MAP_PATH = "waves/ordr-2331-rules/map.w3x"
SCRIPT_PATH = "waves/ordr-2331-rules/unpack/war3map-recovered.j"

# Mandated anchors (given by the owner; verify.py hard-codes the same values).
MAP_SHA256 = "d79290d342f941b486052762f32180fdca17c9e38562e51767859f0301581976"
SCRIPT_SHA256 = "e0f193b1924d0f53e33bb4d2c1f64e76d1bb47fe23cd723d0eea7bb44a0cbbcb"

SCHEMA = "ordr-oracle/1"
FREEZE_SCHEMA = "ordr-oracle-freeze/1"

# The port surface, in the order the owner listed it. Two names do not exist in
# the tree at freeze time; they are recorded as absent so their later arrival is
# reported as drift rather than silently ignored.
PORTED_FILES = (
    "ordr/objects.py",
    "ordr/action_inventory.py",
    "ordr/fusion.py",
    "ordr/fusion_counters.py",
    "ordr/fusion_quest.py",
    "ordr/upgrades.py",
    "ordr/traits.py",
    "ordr/trait_use.py",
    "ordr/trait_skills.py",
    "ordr/navigation.py",
    "ordr/portals.py",
    "ordr/story_rewards.py",
    "ordr/quest_source.py",
    "ordr/world.py",
    "ordr/lane.py",
    "ordr/combat.py",
    "ordr/episode.py",
    "ordr/env.py",
    "ordr/linear_policy.py",
    "ordr/curriculum.py",
    "ordr/game_clock.py",
    "ordr/evolution.py",
    "ordr/wildcard_board.py",
    "ordr/data_skills.py",
    "ordr/skills.py",
    "ordr/skill_decode.py",
    "ordr/unit_state.py",
    "ordr/rule_check.py",
)

# Modules the oracle actually executes but the port list above does not name
# (action_audit is the family table; the rest are runtime imports of env/episode).
ORACLE_DEPENDENCY_FILES = (
    "ordr/action_audit.py",
    "ordr/action_interface.py",
    "ordr/berry.py",
    "ordr/fidelity.py",
    "ordr/helper_kc.py",
    "ordr/hidden.py",
    "ordr/rules.py",
    "ordr/shop_h062.py",
    "ordr/skills_extract.py",
)

DATA_FILES = (
    "war3map.w3u",
    "war3map.w3a",
    "war3map.w3t",
    "war3map.w3q",
    "war3map.w3b",
    "war3map.w3d",
    "war3map.wts",
)

# ---- layer 2 pins ---------------------------------------------------------
OI_SEED = 500
OI_STREAM_LEN = 10_000
OI_PAIRS = ((0, 8), (0, 13), (0, 41), (1, 2), (1, 3), (1, 4), (1, 9), (1, 100))

# ---- layer 3 pins ---------------------------------------------------------
EPISODE_SEEDS = (500, 501, 502, 503, 504)
EPISODE_DIFFICULTY = "EASY"
# A hard-coded literal cycle (no policy, no teacher). Repeated verbatim; the
# resolved list is written into the fixture so the Rust side replays exactly it.
EPISODE_CYCLE = (
    "advance",
    "fuse",
    "advance",
    "buy_supply",
    "advance",
    "buy_h0ax",
    "advance",
    "gamble",
)
EPISODE_REPEATS = 12
EPISODE_ACTIONS = list(EPISODE_CYCLE) * EPISODE_REPEATS


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def loc(path: Path) -> int:
    return len(path.read_bytes().decode("utf-8", errors="replace").splitlines())


def jass_key(key) -> str:
    """Map the parsers' (field_id, level) tuple keys to stable JSON strings."""
    if isinstance(key, tuple):
        return "%s@%s" % (key[0], key[1])
    return str(key)


def field_map(fields: dict) -> dict:
    return {jass_key(k): v for k, v in fields.items()}


def multiset(values) -> dict:
    out: dict[str, int] = {}
    for value in values:
        out[value] = out.get(value, 0) + 1
    return out


def json_safe(value, path="$") -> None:
    """Fail if the payload cannot round-trip through strict JSON unchanged."""
    if isinstance(value, float):
        if not math.isfinite(value):
            raise ValueError(f"non-finite float at {path}: {value!r}")
    elif isinstance(value, dict):
        for k, v in value.items():
            if not isinstance(k, str):
                raise TypeError(f"non-string JSON key at {path}: {k!r}")
            json_safe(v, f"{path}.{k}")
    elif isinstance(value, (list, tuple)):
        for i, v in enumerate(value):
            json_safe(v, f"{path}[{i}]")


def dump(payload) -> str:
    json_safe(payload)
    return json.dumps(payload, sort_keys=True, indent=2, ensure_ascii=False, allow_nan=False) + "\n"


# ---------------------------------------------------------------------------
# freeze manifest
# ---------------------------------------------------------------------------
def build_freeze() -> dict:
    if sha256_file(ROOT / MAP_PATH) != MAP_SHA256:
        raise SystemExit(f"map hash is not the mandated anchor: {MAP_PATH}")
    if sha256_file(ROOT / SCRIPT_PATH) != SCRIPT_SHA256:
        raise SystemExit(f"script hash is not the mandated anchor: {SCRIPT_PATH}")

    entries = []
    for rel in PORTED_FILES + ORACLE_DEPENDENCY_FILES:
        p = ROOT / rel
        if p.exists():
            entries.append({"path": rel, "exists": True, "sha256": sha256_file(p), "loc": loc(p)})
        else:
            entries.append({"path": rel, "exists": False, "sha256": None, "loc": 0})

    data = {}
    for name in DATA_FILES:
        p = UNPACK / name
        if p.exists():
            data[name] = {"path": f"waves/ordr-2331-rules/unpack/{name}", "sha256": sha256_file(p), "size": p.stat().st_size}
        else:
            data[name] = {"path": f"waves/ordr-2331-rules/unpack/{name}", "exists": False}

    present = [e for e in entries if e["exists"]]
    return {
        "schema": FREEZE_SCHEMA,
        "generated_by": "rust/oracle/golden.py --freeze",
        "note": "Python is the frozen oracle. Any drift here invalidates golden.json; regenerate only with an owner decision.",
        "map": {"path": MAP_PATH, "sha256": MAP_SHA256, "size": (ROOT / MAP_PATH).stat().st_size},
        "script": {"path": SCRIPT_PATH, "sha256": SCRIPT_SHA256, "size": (ROOT / SCRIPT_PATH).stat().st_size},
        "data": data,
        "files": entries,
        "totals": {
            "files": len(present),
            "missing": len(entries) - len(present),
            "loc": sum(e["loc"] for e in present),
        },
    }


# ---------------------------------------------------------------------------
# layer 1: parsers
# ---------------------------------------------------------------------------
def build_layer1() -> dict:
    w3u = objects.read_unit_fields((UNPACK / "war3map.w3u").read_bytes())
    w3a = data_skills.read_w3a()
    w3q = upgrades.read_w3q()
    w3t = action_inventory.parse_objects((UNPACK / "war3map.w3t").read_bytes(), False)
    w3b = hidden.destructables()
    w3d = action_inventory.parse_objects((UNPACK / "war3map.w3d").read_bytes(), True)
    recipes = fusion.parse_recipes()

    abilities = {aid: {"base": base, "fields": field_map(fields)} for aid, (base, fields) in w3a.items()}
    upgrades_w3q = {uid: {"base": base, "fields": field_map(fields)} for uid, (base, fields) in w3q.items()}
    items = {iid: {"base": o["base"], "custom": bool(o["custom"]), "fields": o["fields"]} for iid, o in w3t.items()}
    destruct_w3d = {rid: {"base": o["base"], "custom": bool(o["custom"]), "fields": o["fields"]} for rid, o in w3d.items()}

    recipe_rows = {}
    hex_fj_gold_rows = 0
    for key, rec in recipes.items():
        recipe_rows[key] = {
            "results": [[raw, int(count)] for raw, count in rec["results"]],
            "req": [[kind, value, int(count)] for kind, value, count in rec["req"]],
        }
        for kind, _value, count in rec["req"]:
            # The 25 hex-`fj` GOLD rows are the regression the frozen parser pins:
            # 5,000 / 10,000 / 30,000 are $1388 / $2710 / $7530 written in hex.
            if kind == "GOLD" and count in (5000, 10000, 30000):
                hex_fj_gold_rows += 1

    families = sorted(
        (
            {
                "stable_id": fam["stable_id"],
                "fidelity": fam["fidelity"],
                "remaining_unmodelled": list(fam["remaining_unmodelled"]),
            }
            for fam in action_audit.families()
        ),
        key=lambda entry: entry["stable_id"],
    )

    return {
        "counts": {
            "units": len(w3u),
            "abilities": len(w3a),
            "items": len(w3t),
            "upgrades_w3q": len(w3q),
            "destructables_w3b": len(w3b),
            "destructables_w3d": len(w3d),
            "fusion_recipes": len(recipes),
            "hex_fj_gold_rows": hex_fj_gold_rows,
            "action_families": len(families),
            "wildcard_board_targets": len(wildcard_board.BOARD),
        },
        "units": w3u,
        "abilities": abilities,
        "items": items,
        "upgrades_w3q": upgrades_w3q,
        "destructables_w3b": w3b,
        "destructables_w3d": destruct_w3d,
        "fusion_recipes": recipe_rows,
        "upgrades_derived": {
            "ratx": upgrades.upgrades(),
            "applies": upgrades.applies(),
            "researchers": upgrades.researchers(),
            "cascades": upgrades.cascades(),
            "start_levels": upgrades.start_levels(),
        },
        "action_families": families,
        "wildcard_board": {
            "order": [str(raw) for raw in wildcard_board.BOARD],
            "index": {str(raw): int(i) for raw, i in wildcard_board.BOARD_INDEX.items()},
        },
    }


# ---------------------------------------------------------------------------
# layer 2: shared-OI stream
# ---------------------------------------------------------------------------
def build_layer2() -> dict:
    # Exactly the env's compat derivation (env.py: `_oi0 = random.Random((seed * 2654435761) & 0xFFFFFFFF).randint(1, 1000000)`).
    initial_oi = random.Random((OI_SEED * 2654435761) & 0xFFFFFFFF).randint(1, 1000000)
    roll = RollState(initial_oi)
    stream = [roll.step() for _ in range(OI_STREAM_LEN)]
    mto = {"%d,%d" % pair: [mto_value(oi, pair[0], pair[1]) for oi in stream] for pair in OI_PAIRS}
    return {
        "seed": OI_SEED,
        "initial_oi": initial_oi,
        "derivation": "random.Random((seed * 2654435761) & 0xFFFFFFFF).randint(1, 1000000)",
        "step_rule": "OI = ModuloInteger(69069 * OI + 1, 0x7FFFFFFF)  [combat.RollState / :4117]",
        "modulus": ROLL_MODULUS,
        "stream_length": OI_STREAM_LEN,
        "stream_sha256": hashlib.sha256(",".join(map(str, stream)).encode()).hexdigest(),
        "stream": stream,
        "mto_rule": "mto_value(oi, lo, hi) = int(oi / 0x7FFFFFFF * (abs(hi - lo) + 1)) + min(lo, hi)  [quest_source.mto_value / :4111]",
        "mto_pairs": [list(pair) for pair in OI_PAIRS],
        "mto": mto,
    }


# ---------------------------------------------------------------------------
# layer 3: scripted episodes
# ---------------------------------------------------------------------------
def snapshot(env: EpisodeEnv) -> dict:
    return {
        "round": int(env.r),
        "line_count": len(env.line),
        "gold": int(env.res["gold"]),
        "wood": int(env.res["wood"]),
        "army": multiset(a.raw for a in env.army),
        "deaths": int(env.deaths),
    }


def run_episode(seed: int) -> dict:
    env = EpisodeEnv()
    env.reset(
        seed,
        Difficulty[EPISODE_DIFFICULTY],
        dt=0.1,
        control_mode="legacy",
        step_mode="round",
        profile="compat",
        mode="off",
    )
    initial = snapshot(env)
    rounds = []
    steps = []
    executed = 0
    for i, action in enumerate(EPISODE_ACTIONS):
        if env.terminated:
            break
        before = env.r
        _obs, _reward, _terminated, info = env.step(action)
        executed += 1
        steps.append(
            {
                "i": i,
                "action": action,
                "accepted": bool(info.get("accepted")),
                "round": int(env.r),
                "line_count": len(env.line),
                "gold": int(env.res["gold"]),
                "wood": int(env.res["wood"]),
                "army_size": len(env.army),
                "deaths": int(env.deaths),
            }
        )
        if env.r != before:
            rounds.append(snapshot(env))
    res = env.result()
    return {
        "seed": seed,
        "initial": initial,
        "rounds": rounds,
        "steps": steps,
        "actions_executed": executed,
        "result": {
            "win": bool(res.win),
            "rounds": int(res.rounds),
            "final_count": int(res.final_count),
            "deaths_left": int(res.deaths_left),
            "ucz_map": bool(res.ucz_map),
            "ucz_strict": bool(res.ucz_strict),
            "max_count": int(res.max_count),
            "gold": int(res.gold),
            "wood": int(res.wood),
            "fusions": int(res.fusions),
            "procs": int(res.procs),
            "researched": int(res.researched),
            "high_made": int(res.high_made),
            "boss_timeout": bool(res.boss_timeout),
            "difficulty": res.difficulty,
            "final_units": [str(raw) for raw in res.units],
        },
    }


def build_layer3() -> dict:
    episodes = [run_episode(seed) for seed in EPISODE_SEEDS]
    return {
        "config": {
            "seeds": list(EPISODE_SEEDS),
            "difficulty": EPISODE_DIFFICULTY,
            "profile": "compat",
            "control_mode": "legacy",
            "step_mode": "round",
            "mode": "off",
            "dt": 0.1,
            "auto_research": True,
            "auto_shop": True,
            "action_cycle": list(EPISODE_CYCLE),
            "action_cycle_repeats": EPISODE_REPEATS,
            "actions": list(EPISODE_ACTIONS),
            "actions_sha256": hashlib.sha256(",".join(EPISODE_ACTIONS).encode()).hexdigest(),
            "stop_rule": "stop before an action once env.terminated (lost or round >= end_round); no training, no policy",
        },
        "episodes": episodes,
    }


def build_golden(freeze: dict) -> dict:
    layer1 = build_layer1()
    layer2 = build_layer2()
    layer3 = build_layer3()
    return {
        "meta": {
            "schema": SCHEMA,
            "generated_by": "rust/oracle/golden.py",
            "map_sha256": MAP_SHA256,
            "script_sha256": SCRIPT_SHA256,
            "source_sha256": {entry["path"]: entry["sha256"] for entry in freeze["files"]},
            "counts": layer1["counts"],
        },
        "layer1": layer1,
        "layer2": layer2,
        "layer3": layer3,
    }


def layer_differences(old, new, path: str) -> list[str]:
    """Recursively list the JSON paths where the rebuilt layer differs from disk."""
    if type(old) is not type(new):
        return [f"{path}: type {type(old).__name__} -> {type(new).__name__}"]
    if isinstance(old, dict):
        out: list[str] = []
        for key in sorted(set(old) | set(new)):
            if key not in old:
                out.append(f"{path}.{key}: added")
            elif key not in new:
                out.append(f"{path}.{key}: removed")
            else:
                out.extend(layer_differences(old[key], new[key], f"{path}.{key}"))
        return out
    if isinstance(old, list):
        out = []
        if len(old) != len(new):
            out.append(f"{path}: length {len(old)} -> {len(new)}")
        for i, (a, b) in enumerate(zip(old, new)):
            out.extend(layer_differences(a, b, f"{path}[{i}]"))
        return out
    if old != new:
        return [f"{path}: {old!r} -> {new!r}"]
    return []


def check_layers(out: Path) -> int:
    """Rebuild the three fixture layers and compare them to golden.json.

    Unlike ``--check``, this ignores ``meta.source_sha256``: after the freeze-once
    policy the tree is allowed to move, and the question is only whether the
    fixtures themselves still reproduce. ``meta`` is provenance checked by
    verify.py against freeze.json.
    """
    if not out.exists():
        print(f"MISSING {out}", file=sys.stderr)
        return 1
    disk = json.loads(out.read_text(encoding="utf-8"))
    rebuilt = {"layer1": build_layer1(), "layer2": build_layer2(), "layer3": build_layer3()}
    problems: list[str] = []
    for name in ("layer1", "layer2", "layer3"):
        diffs = layer_differences(disk.get(name), rebuilt[name], name)
        print(f"{name}: {'OK' if not diffs else 'DRIFT'} ({len(diffs)} difference(s))")
        problems.extend(diffs)
    if problems:
        for line in problems[:200]:
            print(f"  {line}", file=sys.stderr)
        print(f"GOLDEN LAYER DRIFT {out}: {len(problems)} difference(s)", file=sys.stderr)
        return 1
    print(f"golden layers reproduce: {out}")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--freeze", action="store_true", help="write freeze.json instead of golden.json")
    ap.add_argument("--out", type=Path, default=None, help="output path (default: next to this script)")
    ap.add_argument("--check", action="store_true", help="regenerate and compare against the file on disk")
    ap.add_argument("--check-layers", action="store_true", help="rebuild layer1/2/3 and compare them only (ignores meta)")
    args = ap.parse_args(argv)

    if args.check_layers:
        return check_layers(args.out or HERE / "golden.json")

    if args.freeze:
        out = args.out or HERE / "freeze.json"
        text = dump(build_freeze())
        out.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {out}")
        return 0

    out = args.out or HERE / "golden.json"
    freeze = build_freeze()
    text = dump(build_golden(freeze))
    if args.check:
        if not out.exists():
            print(f"MISSING {out}", file=sys.stderr)
            return 1
        if out.read_text(encoding="utf-8") != text:
            print(f"GOLDEN DRIFT {out}", file=sys.stderr)
            return 1
        print(f"golden is reproducible: {out}")
        return 0
    out.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {out} ({len(text)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
