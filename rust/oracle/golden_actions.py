"""Frozen-oracle action-coverage fixture (``golden_actions.json``, layer4).

``golden.json``'s layer3 replays one 96-action cycle and therefore only ever
touches five action forms (``advance``, ``fuse``, ``buy_supply``, ``buy_h0ax``,
``gamble``).  This script builds a second, independent fixture that reaches the
other action families the Python env dispatches.

It is built exactly like ``golden.py``: against the frozen oracle tree, i.e. the
live ``ordr/`` package with the six modules in ``rust/oracle/frozen_sources/``
copied over it.  ``golden.json``, ``freeze.json``, ``snapshot.json`` and
``frozen_sources/`` are never touched.

Usage (from the repo root)::

    python rust/oracle/golden_actions.py            # write golden_actions.json
    python rust/oracle/golden_actions.py --check    # regenerate and compare

The action lists are produced by an adaptive, deterministic script: at every
decision it reads ``env.mask()`` and picks the first wanted family that is
currently ``allowed``.  The resolved token list is written into the fixture, so
replay never needs the mask logic.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
FROZEN = HERE / "frozen_sources" / "ordr"
MANIFEST = HERE / "frozen_sources" / "manifest.json"

MAP_PATH = "waves/ordr-2331-rules/map.w3x"
SCRIPT_PATH = "waves/ordr-2331-rules/unpack/war3map-recovered.j"
MAP_SHA256 = "d79290d342f941b486052762f32180fdca17c9e38562e51767859f0301581976"
SCRIPT_SHA256 = "e0f193b1924d0f53e33bb4d2c1f64e76d1bb47fe23cd723d0eea7bb44a0cbbcb"

SCHEMA = "ordr-oracle/1"
GENERATION_COMMAND = "python rust/oracle/golden_actions.py"
SOURCE_SCHEMA = "ordr-oracle-actions/1"

PROFILE = "compat"
CONTROL_MODE = "legacy"
STEP_MODE = "round"
MODE = "off"
DT = 0.1

# Round at which the 항법 (navigation) choice becomes selectable (ep.HANGBEOP_ROUND).
NAVI_ROUND = 20

# The seeds are outside the contaminated ranges (0..299, 10000..10299) and
# outside layer3's 500..504.
EPISODE_SEEDS = tuple(range(520, 533))

# One episode per navigation sub-choice, so the single per-episode `navigation`
# slot still covers every navi:* form the frozen env dispatches.
NAVIGATION = {
    520: "navi:PPo:1",
    521: "navi:PPo:2",
    522: "navi:PPo:3",
    523: "navi:UPo:1",
    524: "navi:UPo:2",
    525: "navi:UPo:3",
    526: "navi:CPo:1",
    527: "navi:CPo:2",
    528: "navi:CPo:3",
    529: "navi:gPo:1",
    530: "navi:gPo:2",
    531: "navi:gPo:3",
    532: "navi:random",
}

DIFFICULTY = {seed: "NORMAL" if seed == 532 else "EASY" for seed in EPISODE_SEEDS}

# Per-episode tail wishes, tried twice, in order.  ``family:*`` means "the first
# currently allowed token with that prefix"; ``research:*`` / ``fuse:*`` read the
# mask's ``available_research`` / ``available_fuses`` lists.
TAILS = {
    520: ["buy_rare", "reroll:*", "reroll:*", "sell:rare:*", "gamble_h06B", "gamble_h06D"],
    521: ["buy_rare", "reroll:*", "reroll:*", "sell:rare:*", "buy_wood", "sell:special:*",
          "gamble_h06B"],
    522: ["buy_wood", "buy_wood", "buy_wood", "buy_wood", "buy_wood", "buy_rare",
          "gamble_h06C"],
    523: ["fuse:*", "fuse:*", "select_wisp", "sell:special:*", "search", "dig", "quest:*", "quest:*"],
    524: ["wildcard:*", "wildcard:*", "wildcard:*", "sell:special:*", "sell:uncommon:*",
          "recycle", "buy_rare", "sell:rare:*", "buy_wood", "buy_wood", "gamble_h06D",
          "gamble_h069", "warehouse:ao_toggle", "dig", "search"],
    525: ["buy_h0al", "trait:*", "trait:*", "sell:uncommon:*", "recycle", "buy_rare", "reroll:*"],
    526: ["research:*", "research:*", "quest:*", "quest:*", "quest:*", "search", "dig",
          "select_wisp", "sell:special:*", "recycle"],
    527: ["research:*", "buy_rare", "reroll:*", "sell:rare:*", "sell:special:*", "recycle"],
    528: ["dig", "exchange:A0IY", "sell:special:*", "recycle", "buy_rare", "reroll:*", "fuse:*"],
    529: ["sell:special:*", "sell:uncommon:*", "fuse:*", "research:*", "quest:*", "dig", "search",
          "recycle"],
    530: ["sell:special:*", "sell:uncommon:*", "fuse:*", "search", "dig", "quest:*", "buy_rare"],
    531: ["sell:special:*", "sell:uncommon:*", "fuse:*", "research:*", "dig", "search", "quest:*",
          "buy_rare", "reroll:*"],
    532: ["sell:special:*", "sell:uncommon:*", "recycle", "fuse:*", "research:*", "search", "dig",
          "quest:*", "quest:*", "buy_rare", "reroll:*", "sell:rare:*", "wildcard:*",
          "warehouse:ao_toggle"],
}


# Actions the frozen compat env rejects (wrong profile/phase/state).  They are appended
# after the real tail so the fixture also pins accept/reject parity, not only effects.
PROBES = [
    "wildcard_board:h010",
    "open_wisp",
    "open_evolution",
    "open_e017",
    "open_e019",
    "open_e016",
    "open_e01A:mc",
    "move:1:entry",
    "stop:1",
    "berry_shop:title:39",
    "exchange:A0MA",
    "buy_h0aw",
    "isekai_gamble",
    "quest_swap:0",
    "trait:A0RN@1",
    "wait",
]


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def dump(payload) -> str:
    return json.dumps(payload, sort_keys=True, indent=2, ensure_ascii=False, allow_nan=False) + "\n"


def build_frozen_tree() -> Path:
    """Copy ``ordr/`` and overlay the six frozen modules; link ``waves`` into the copy."""
    tmp = Path(tempfile.mkdtemp(prefix="ordr_frozen_", dir=ROOT))
    shutil.copytree(
        ROOT / "ordr",
        tmp / "ordr",
        ignore=shutil.ignore_patterns("__pycache__", "*.pyc", "*.pre_step43_*"),
    )
    for src in sorted(FROZEN.glob("*.py")):
        shutil.copyfile(src, tmp / "ordr" / src.name)
    waves = tmp / "waves"
    try:
        os.symlink(ROOT / "waves", waves, target_is_directory=True)
    except OSError:
        result = subprocess.run(
            ["cmd", "/c", "mklink", "/J", str(waves), str(ROOT / "waves")],
            capture_output=True,
        )
        if result.returncode != 0:
            raise RuntimeError("cannot link waves into the frozen tree")
    sys.path.insert(0, str(tmp))
    return tmp


def allowed_set(env) -> set[str]:
    return {key for key, value in env.mask().items() if value == "allowed"}


def resolve(env, pattern: str) -> str | None:
    mask = env.mask()
    if pattern == "research:*":
        ids = mask.get("available_research") or []
        return f"research:{ids[0]}" if ids else None
    if pattern == "fuse:*":
        ids = mask.get("available_fuses") or []
        return f"fuse:{ids[0]}" if ids else None
    allowed = {key for key, value in mask.items() if value == "allowed"}
    if pattern.endswith(":*"):
        prefix = pattern[:-1]
        return next((key for key in allowed if key.startswith(prefix)), None)
    return pattern if pattern in allowed else None


def prologue(env, act, until: int = NAVI_ROUND) -> None:
    """Deterministic economy farm: reach the navigation round with gold and an army."""
    for _ in range(400):
        if env.terminated or env.r >= until:
            return
        allowed = allowed_set(env)
        if (
            env.r < 10
            and len(env.army) >= 10
            and env.res["gold"] < 500
            and "buy_h0az" not in allowed
        ):
            act("advance")
            continue
        pick = None
        for candidate in ("buy_h0az", "buy_supply", "buy_h06f", "buy_h0ax", "fuse"):
            if candidate in allowed:
                pick = candidate
                break
        act(pick or "advance")


def run_wishes(env, act, wishes) -> None:
    for _ in range(2):
        for pattern in wishes:
            if env.terminated:
                return
            token = resolve(env, pattern)
            if token is not None:
                act(token)


def exchange_loop(env, act, max_rounds: int = 10, max_exchanges: int = 5) -> None:
    """PPo:3 sets kompu=0; every h06C gamble pays +1.  Spend it on the exchange casts."""
    exchanges = ("exchange:A0DB", "exchange:A0EZ", "exchange:A0JR", "exchange:A0CI")
    done = 0
    for _ in range(max_rounds * 6):
        if env.terminated or done >= max_exchanges:
            return
        if env.kompu >= 3:
            token = next((tok for tok in exchanges if resolve(env, tok) is not None), None)
            if token is not None:
                act(token)
                done += 1
                if token == "exchange:A0DB":
                    # A0DB pays 1-2 select wisps; take the e018 choice while it is legal.
                    choice = resolve(env, "select_wisp")
                    if choice is not None:
                        act(choice)
                continue
        allowed = allowed_set(env)
        if "gamble_h06C" in allowed:
            act("gamble_h06C")
        elif "buy_wood" in allowed:
            act("buy_wood")
        else:
            act("advance")


def filler(env, act, rounds: int = 3) -> None:
    """A few trailing rounds that keep taking any cheap allowed family, then advance."""
    for _ in range(rounds):
        if env.terminated:
            return
        for pattern in ("sell:special:*", "sell:uncommon:*", "sell:loot:*", "sell:rare:*",
                        "recycle", "select_wisp", "sell_ship", "fuse:*", "quest:*",
                        "research:*"):
            token = resolve(env, pattern)
            if token is not None:
                act(token)
        if not env.terminated:
            act("advance")


def army_counts(env) -> dict:
    counts: dict[str, int] = {}
    for unit in env.army:
        counts[unit.raw] = counts.get(unit.raw, 0) + 1
    return counts


def snapshot(env) -> dict:
    return {
        "round": int(env.r),
        "line_count": len(env.line),
        "gold": int(env.res["gold"]),
        "wood": int(env.res["wood"]),
        "army": army_counts(env),
        "deaths": int(env.deaths),
    }


def build_episode(env_cls, difficulty_enum, seed: int) -> dict:
    difficulty = DIFFICULTY[seed]
    env = env_cls()
    env.reset(seed, difficulty_enum[difficulty], dt=DT, control_mode=CONTROL_MODE,
              step_mode=STEP_MODE, profile=PROFILE, mode=MODE)
    initial = snapshot(env)
    actions: list[str] = []
    steps: list[dict] = []
    rounds: list[dict] = []

    def act(token: str) -> bool:
        if env.terminated:
            return False
        index = len(actions)
        before = env.r
        _obs, _reward, _terminated, info = env.step(token)
        actions.append(token)
        steps.append({
            "i": index,
            "action": token,
            "accepted": bool(info.get("accepted")),
            "round": int(env.r),
            "line_count": len(env.line),
            "gold": int(env.res["gold"]),
            "wood": int(env.res["wood"]),
            "army_size": len(env.army),
            "army": army_counts(env),
            "deaths": int(env.deaths),
        })
        if env.r != before:
            rounds.append(snapshot(env))
        return bool(info.get("accepted"))

    prologue(env, act)
    navi = NAVIGATION[seed]
    if env.r >= NAVI_ROUND and not env.terminated:
        token = resolve(env, navi)
        if token is not None:
            act(token)
    if seed == 522:
        run_wishes(env, act, TAILS[seed])
        exchange_loop(env, act)
    else:
        run_wishes(env, act, TAILS[seed])
    filler(env, act)
    if not env.terminated:
        act("noop")
    for probe in PROBES:
        if env.terminated:
            break
        act(probe)

    res = env.result()
    return {
        "seed": seed,
        "difficulty": difficulty,
        "config": {
            "profile": PROFILE,
            "control_mode": CONTROL_MODE,
            "step_mode": STEP_MODE,
            "mode": MODE,
            "dt": DT,
            "auto_research": True,
            "auto_shop": True,
            "navigation_action": navi,
            "actions": actions,
            "actions_sha256": hashlib.sha256(",".join(actions).encode()).hexdigest(),
        },
        "initial": initial,
        "steps": steps,
        "rounds": rounds,
        "actions_executed": len(actions),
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


def build_layer4(env_cls, difficulty_enum) -> dict:
    episodes = []
    for seed in EPISODE_SEEDS:
        episode = build_episode(env_cls, difficulty_enum, seed)
        print(
            f"seed {seed} ({DIFFICULTY[seed]}): {episode['actions_executed']} actions, "
            f"{len(episode['rounds'])} round snapshots",
            file=sys.stderr,
            flush=True,
        )
        episodes.append(episode)
    families: dict[str, int] = {}
    for episode in episodes:
        for step in episode["steps"]:
            if not step["accepted"]:
                continue
            family = step["action"].split(":", 1)[0]
            families[family] = families.get(family, 0) + 1
    return {
        "config": {
            "seeds": list(EPISODE_SEEDS),
            "difficulty": {str(seed): DIFFICULTY[seed] for seed in EPISODE_SEEDS},
            "profile": PROFILE,
            "control_mode": CONTROL_MODE,
            "step_mode": STEP_MODE,
            "mode": MODE,
            "dt": DT,
            "auto_research": True,
            "auto_shop": True,
            "navigation_round": NAVI_ROUND,
            "navigation_actions": {str(seed): NAVIGATION[seed] for seed in EPISODE_SEEDS},
            "stop_rule": "stop before an action once env.terminated; no training, no policy",
        },
        "accepted_families": dict(sorted(families.items())),
        "episodes": episodes,
    }


def source_hashes(tmp: Path) -> dict[str, str]:
    hashes = {}
    for path in sorted((tmp / "ordr").glob("*.py")):
        hashes["ordr/" + path.name] = sha256_file(path)
    return hashes


def build_fixture() -> dict:
    if sha256_file(ROOT / MAP_PATH) != MAP_SHA256:
        raise SystemExit(f"map hash is not the mandated anchor: {MAP_PATH}")
    if sha256_file(ROOT / SCRIPT_PATH) != SCRIPT_SHA256:
        raise SystemExit(f"script hash is not the mandated anchor: {SCRIPT_PATH}")
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))

    tmp = build_frozen_tree()
    hashes = source_hashes(tmp)
    try:
        from ordr.env import EpisodeEnv
        from ordr.rules import Difficulty

        layer4 = build_layer4(EpisodeEnv, Difficulty)
    finally:
        sys.path.pop(0)
        shutil.rmtree(tmp, ignore_errors=True)

    return {
        "meta": {
            "schema": SCHEMA,
            "layer": "layer4",
            "generated_by": "rust/oracle/golden_actions.py",
            "generation_command": GENERATION_COMMAND,
            "note": "New action-coverage fixture generated from the frozen oracle tree; golden.json is untouched.",
            "map_sha256": MAP_SHA256,
            "script_sha256": SCRIPT_SHA256,
            "frozen_sources_note": "The six modules below were copied over the live ordr/ tree before import.",
            "frozen_sources": {entry["path"]: entry["sha256"] for entry in manifest["files"]},
            "source_sha256": hashes,
        },
        "layer4": layer4,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=HERE / "golden_actions.json")
    parser.add_argument("--check", action="store_true", help="compare against the file on disk")
    args = parser.parse_args(argv)

    text = dump(build_fixture())
    if args.check:
        if not args.out.exists():
            print(f"MISSING {args.out}", file=sys.stderr)
            return 1
        if args.out.read_text(encoding="utf-8") != text:
            print(f"GOLDEN ACTIONS DRIFT {args.out}", file=sys.stderr)
            return 1
        print(f"golden actions is reproducible: {args.out}")
        return 0
    args.out.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.out} ({len(text)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
