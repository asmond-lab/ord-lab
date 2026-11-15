"""Frozen-oracle fixture generator for the AUTONOMOUS profile of ordr.

The Python implementation is the ORACLE: the Rust port must reproduce these
bytes exactly. `golden.json` pins the compat profile (control_mode='legacy',
step_mode='round', wisp_track='auto-open', no spatial track). This file pins the
production autonomous profile built by `ordr.autonomous_rl.make_env`:
control_mode='policy', step_mode='event', wisp_track='held',
spatial=GROUND_GRID_MODE, story_track='cited-route', hidden_track='cited-air'.

It writes `autonomous_golden.json` next to this script. Nothing is hand-rolled:
the env is `ordr.autonomous_rl.make_env(seed, Difficulty.EASY)`, and the action
sequence is a hard-coded literal cycle (no policy, no teacher, no training).

Usage (from the repo root):

    python rust/oracle/autonomous_golden.py            # rewrite autonomous_golden.json
    python rust/oracle/autonomous_golden.py --check    # regenerate and compare to disk

Do not modify anything under ordr/ from here, and never edit golden.json,
freeze.json, snapshot.json or verify.py from this script.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from ordr import world as WORLD
from ordr.autonomous_rl import make_env
from ordr.rules import Difficulty

SCHEMA = "ordr-oracle/autonomous/1"
OUT = HERE / "autonomous_golden.json"
GOLDEN = HERE / "golden.json"

# ---- pins ----------------------------------------------------------------
EPISODE_SEEDS = (500, 501, 502, 503, 504)
EPISODE_DIFFICULTY = "EASY"
MAX_STEPS = 60  # hard cap on executed env.step calls per episode; termination ends earlier

# The proposed cycle from the mission brief. Each token's presence in
# env.mask() at reset is verified before use; a token that is genuinely absent
# is dropped (never replaced) and recorded in meta.dropped_tokens.
PROPOSED_CYCLE = (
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
PROPOSED_ACTIONS = list(PROPOSED_CYCLE) * EPISODE_REPEATS

# Modules whose behaviour this fixture pins. Hashes are read live at generation
# time; a moved tree changes meta.source_sha256 and invalidates the fixture,
# which is the intended provenance signal.
SOURCE_FILES = (
    "ordr/autonomous_rl.py",
    "ordr/env.py",
    "ordr/episode.py",
    "ordr/rules.py",
    "ordr/fidelity.py",
    "ordr/combat.py",
    "ordr/quest_source.py",
    "ordr/world.py",
    "ordr/portals.py",
    "ordr/game_clock.py",
    "ordr/action_interface.py",
    "ordr/unit_state.py",
    "ordr/shop_h062.py",
    "ordr/navigation.py",
    "ordr/fusion_counters.py",
    "ordr/fusion_quest.py",
    "ordr/helper_kc.py",
    "ordr/wildcard_board.py",
    "rust/oracle/autonomous_golden.py",
)


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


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
# public-state snapshot
# ---------------------------------------------------------------------------
def snapshot(env) -> dict:
    """The eight fields of the fixture schema, read from public env state only."""
    return {
        "round": int(env.r),
        "gold": int(env.res["gold"]),
        "wood": int(env.res["wood"]),
        "deaths": int(env.deaths),
        "line_count": len(env.line),
        "army": multiset(a.raw for a in env.army),
        # Zyt pick counters (they steer the balance rule of the next pick) plus
        # the wisp-currency counters; the army-side wisp split is under `army`.
        "wisps": {
            "counts": {raw: int(n) for raw, n in env.counts.items()},
            "picks": int(env.picks[0]),
            "select_wisps": int(env.select_wisps),
            "evolution_wisps": int(env.evolution_wisps),
        },
        # held-track pools (wisp_track='held'): every grant stays here until the
        # policy opens it, so the Rust port must track all five.
        "held": {
            "e0IX": int(env.held_wisps),
            "e016": int(env.held_e016),
            "e017": int(env.held_e017),
            "e019": int(env.held_e019),
            "e01A": int(env.held_e01A),
        },
    }


# ---------------------------------------------------------------------------
# episodes
# ---------------------------------------------------------------------------
def run_episode(seed: int) -> tuple[dict, dict]:
    env = make_env(seed, Difficulty.EASY)
    if env.profile != "autonomous":
        raise SystemExit(f"seed {seed}: env.profile is {env.profile!r}, expected 'autonomous'")
    if env.control_mode != "policy" or env.auto_research or env.auto_shop:
        raise SystemExit(f"seed {seed}: control/auto flags are not the autonomous contract")
    if env.config.wisp_track != "held":
        raise SystemExit(f"seed {seed}: wisp_track is {env.config.wisp_track!r}, expected 'held'")
    if env.spatial != WORLD.GROUND_GRID_MODE:
        raise SystemExit(f"seed {seed}: spatial is {env.spatial!r}, expected {WORLD.GROUND_GRID_MODE!r}")
    if env.step_mode != "event":
        raise SystemExit(f"seed {seed}: step_mode is {env.step_mode!r}, expected 'event'")

    print(
        "seed %d profile assertion OK: env.profile=%r control_mode=%r wisp_track=%r spatial=%r step_mode=%r"
        % (seed, env.profile, env.control_mode, env.config.wisp_track, env.spatial, env.step_mode)
    )

    mask_at_reset = env.mask()
    present = {token: token in mask_at_reset for token in PROPOSED_CYCLE}
    dropped = [
        {"token": token, "reason": "absent from env.mask() at reset (autonomous profile)"}
        for token, ok in present.items()
        if not ok
    ]
    cycle = [token for token in PROPOSED_CYCLE if present[token]]
    if not cycle:
        raise SystemExit(f"seed {seed}: every proposed token was absent from the autonomous mask")
    if "advance" not in cycle:
        raise SystemExit(f"seed {seed}: advance is absent from the autonomous mask; the cycle cannot drive a round")
    actions = cycle * EPISODE_REPEATS

    initial = snapshot(env)
    steps: list[dict] = []
    rounds: list[dict] = []
    executed = 0
    for token in actions:
        if env.terminated or executed >= MAX_STEPS:
            break
        before = env.r
        _obs, _reward, _terminated, info = env.step(token)
        executed += 1
        steps.append(
            {
                "token": token,
                "accepted": bool(info.get("accepted")),
                "snapshot": snapshot(env),
            }
        )
        if env.r != before:
            rounds.append(snapshot(env))

    res = env.result()
    episode = {
        "seed": seed,
        "difficulty": EPISODE_DIFFICULTY,
        "actions_executed": executed,
        "initial": initial,
        "steps": steps,
        "rounds": rounds,
        "result": {
            "win": bool(res.win),
            "lost": bool(env.lost),
            "rounds": int(res.rounds),
            "final_units": [str(raw) for raw in res.units],
            "final_count": int(res.final_count),
            "gold": int(res.gold),
            "wood": int(res.wood),
            "deaths_left": int(res.deaths_left),
            "fusions": int(res.fusions),
            "procs": int(res.procs),
            "researched": int(res.researched),
            "high_made": int(res.high_made),
            "max_count": int(res.max_count),
            "ucz_map": bool(res.ucz_map),
            "ucz_strict": bool(res.ucz_strict),
            "difficulty": res.difficulty,
            "boss_timeout": bool(res.boss_timeout),
        },
    }
    probe = {
        "seed": seed,
        "profile": env.profile,
        "spatial": env.spatial,
        "step_mode": env.step_mode,
        "roll_source": env.roll_source,
        "mask_at_reset": {token: mask_at_reset.get(token) for token in PROPOSED_CYCLE},
        "present": present,
        "dropped": dropped,
        "cycle": cycle,
        "actions": actions,
    }
    return episode, probe


def build_document() -> tuple[dict, list[dict]]:
    golden_meta = json.loads(GOLDEN.read_text(encoding="utf-8"))["meta"]
    episodes, probes = [], []
    for seed in EPISODE_SEEDS:
        episode, probe = run_episode(seed)
        episodes.append(episode)
        probes.append(probe)

    first = probes[0]
    dropped = first["dropped"]
    for probe in probes[1:]:
        if probe["dropped"] != dropped or probe["cycle"] != first["cycle"]:
            raise SystemExit(
                "the mask differs between seeds: %r vs %r" % (dropped, probe["dropped"])
            )

    actions = first["actions"]
    document = {
        "schema": SCHEMA,
        "meta": {
            "generated_by": "rust/oracle/autonomous_golden.py",
            "map_sha256": golden_meta["map_sha256"],
            "script_sha256": golden_meta["script_sha256"],
            "source_sha256": {rel: sha256_file(ROOT / rel) for rel in SOURCE_FILES},
            "config": {
                "profile": "autonomous",
                "control_mode": "policy",
                "auto_research": False,
                "auto_shop": False,
                "wisp_track": "held",
                "spatial": "GROUND_GRID_MODE",
                "step_mode": "event",
            },
            "env_observed": {
                "profile": first["profile"],
                "spatial": first["spatial"],
                "ground_grid_mode": WORLD.GROUND_GRID_MODE,
                "step_mode": first["step_mode"],
                "roll_source": first["roll_source"],
                "story_track": "cited-route",
                "hidden_track": "cited-air",
            },
            "seeds": list(EPISODE_SEEDS),
            "difficulty": EPISODE_DIFFICULTY,
            "action_cycle": first["cycle"],
            "action_cycle_proposed": list(PROPOSED_CYCLE),
            "action_cycle_repeats": EPISODE_REPEATS,
            "actions": actions,
            "actions_sha256": hashlib.sha256(",".join(actions).encode()).hexdigest(),
            "max_steps": MAX_STEPS,
            "mask_at_reset": first["mask_at_reset"],
            "dropped_tokens": dropped,
            "stop_rule": "stop before an action once env.terminated (lost or round >= end_round) "
                         "or once %d steps have executed; no training, no policy" % MAX_STEPS,
            "note": "Python is the frozen oracle for the autonomous profile. The env is built by "
                    "ordr.autonomous_rl.make_env(seed, Difficulty.EASY); the action sequence is a "
                    "hard-coded literal cycle. Field names: army = full raw multiset, "
                    "wisps = Zyt pick counters + wisp-currency counters, held = held-track pools.",
        },
        "episodes": episodes,
    }
    return document, probes


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", type=Path, default=OUT, help="output path (default: next to this script)")
    ap.add_argument("--check", action="store_true", help="regenerate and compare against the file on disk")
    args = ap.parse_args(argv)

    document, probes = build_document()
    text = dump(document)
    out = args.out
    if args.check:
        if not out.exists():
            print(f"MISSING {out}", file=sys.stderr)
            return 1
        if out.read_text(encoding="utf-8") != text:
            print(f"AUTONOMOUS GOLDEN DRIFT {out}", file=sys.stderr)
            return 1
        print(f"autonomous golden is reproducible: {out}")
        return 0

    tmp = out.with_name(out.name + ".tmp")
    tmp.write_text(text, encoding="utf-8", newline="\n")
    os.replace(tmp, out)  # atomic publish: the final path only ever holds a complete document

    for episode in document["episodes"]:
        rejected = [s["token"] for s in episode["steps"] if not s["accepted"]]
        print(
            "seed %d: profile=%s steps=%d (accepted=%d rejected=%d %s) rounds=%d win=%s lost=%s"
            % (
                episode["seed"],
                "autonomous",
                episode["actions_executed"],
                episode["actions_executed"] - len(rejected),
                len(rejected),
                {"advance": rejected.count("advance"), "fuse": rejected.count("fuse"),
                 "buy_supply": rejected.count("buy_supply"), "buy_h0ax": rejected.count("buy_h0ax"),
                 "gamble": rejected.count("gamble")},
                len(episode["rounds"]),
                episode["result"]["win"],
                episode["result"]["lost"],
            )
        )
    print(f"wrote {out} ({len(text)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
