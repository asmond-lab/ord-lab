"""Normal evaluation of a LEARNED policy on the autonomous env (step35 rebuild).

Developmental only: seeds come from the validation split (500-999), which is disjoint from the training seeds
(train split, ordr.autonomous_rl.TRAIN_SEEDS) and outside the contaminated 0-299 and held-out 10000-10299 ranges;
--split train/final/legacy are refused (rc 2). Not a final gate certificate (final_gate_certificate=False).
Actions come ONLY from the learned LinearSoftmaxPolicy loaded from --weights, sampled over the env legal-action mask
(profile='autonomous'); there is no hand-written runner, legacy driver or teacher. The preflight gate is called with
difficulty=NORMAL before any episode or write (rc 3 on refusal). --dry-run runs exactly one episode with a
random-init (all-zero weight) policy to check plumbing and prints only structural facts, no score, no log.
"""
from __future__ import annotations

import json
import random
import sys
import time
from pathlib import Path
from uuid import uuid4

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from ordr import autonomous_rl as ARL
from ordr import eval_seeds as es
from ordr.autonomous_rl import run_policy_episode
from ordr.episode import ASSUMPTIONS, DATA_SKILLS, ENGINE_DEFAULTS, PENDING_FIDELITY
from ordr.fidelity import add_fidelity_arguments, config_from_args, source_identity
from ordr.linear_policy import SCHEMA_VERSION, LinearSoftmaxPolicy
from ordr.rules import Difficulty

DIFFICULTY = Difficulty.NORMAL
SIM_IDENTITY = "episode fidelity-tracks v1, autonomous profile (source hashes in provenance)"
MAP_SHA256 = "d79290d342f941b486052762f32180fdca17c9e38562e51767859f0301581976"


def main(argv: list[str] | None = None) -> int:
    parser = es.build_eval_argparser("eval_normal")
    add_fidelity_arguments(parser)
    parser.add_argument("--weights", help="learned LinearSoftmaxPolicy weights (json from LinearSoftmaxPolicy.save)")
    parser.add_argument("--dry-run", action="store_true", dest="dry_run",
                        help="one episode with a random-init policy; plumbing check only, no score, no log")
    ns = parser.parse_args(argv)
    config = config_from_args(ns)
    try:
        run = es.resolve_run_from_args(ns)
    except es.FinalSeedOptInError as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    if run["split"] != "validation":
        print("error: evaluation uses the validation split only (train seeds are for learning; 0-299 and "
              "10000-10299 are contaminated/held out)", file=sys.stderr)
        return 2

    from ordr import eval_preflight as _EP
    try:  # first gate: before any episode or log write
        _EP.require_eval_ready("scripts.eval_normal", "eval", difficulty=DIFFICULTY)
    except _EP.PreflightRefused as e:
        print(f"refused: {e}", file=sys.stderr)
        return 3
    _, seeds = ARL.validate_seeds(ARL.TRAIN_SEEDS, run["seeds"])
    rng = random.Random(ARL.EVAL_POLICY_SEED)
    if ns.dry_run:
        if len(seeds) != 1:
            print("error: --dry-run runs exactly one episode (-n 1)", file=sys.stderr)
            return 2
        res = run_policy_episode(seeds[0], difficulty=DIFFICULTY, policy=LinearSoftmaxPolicy(), rng=rng, config=config)
        print(json.dumps({"dry_run": True, "ran": True, "difficulty": DIFFICULTY.name, "seed": seeds[0],
                          "truncated": bool(getattr(res, "truncated", False))}))
        return 0
    if not ns.weights:
        print("error: --weights is required: evaluation runs a learned policy only", file=sys.stderr)
        return 4
    policy = LinearSoftmaxPolicy.load(ns.weights)
    res = [run_policy_episode(s, difficulty=DIFFICULTY, policy=policy, rng=rng, config=config) for s in seeds]
    n = len(seeds)
    policy_meta = {"kind": "LinearSoftmaxPolicy", "weights": str(ns.weights), "schema_version": SCHEMA_VERSION,
                   "sampling": "softmax over policy_legal_actions(obs) (env legal-action mask)",
                   "eval_policy_seed": ARL.EVAL_POLICY_SEED, "profile": "autonomous", "reward": "env terminal only"}
    provenance = es.build_provenance(
        run,
        difficulty="normal",
        sim_identity=SIM_IDENTITY,
        assumptions=ASSUMPTIONS,
        engine_defaults=ENGINE_DEFAULTS,
        policy=policy_meta,
        extra_config={
            "DATA_SKILLS": DATA_SKILLS,
            "fidelity": config.provenance(),
            "source_sha256": source_identity(),
            "pending_fidelity": list(PENDING_FIDELITY),
            "map_sha256": MAP_SHA256,
            "train_seeds_excluded": list(ARL.TRAIN_SEEDS),
        },
    )
    summary = {
        "map_sha256": MAP_SHA256,
        "difficulty": "normal",
        "episodes": n,
        "policy": policy_meta,
        "engine_defaults": ENGINE_DEFAULTS,
        "sim": SIM_IDENTITY,
        "sim_identity": SIM_IDENTITY,
        "clear_rate": sum(r.win for r in res) / n,
        "ucz_map_rate": sum(r.ucz_map for r in res) / n,
        "ucz_strict_rate": sum(r.ucz_strict for r in res) / n,
        "unit_count_zero_rate": sum(r.ucz_strict for r in res) / n,
        "unit_count_zero_definition": "win with line unit count 0 at the win (strict); the map qp==0 check runs only at Dk==65 and is reported separately as ucz_map_rate",
        "assumptions": ASSUMPTIONS,
        "time": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "eval_label": run["label"],
        "final_gate_certificate": False,
        "split": run["split"],
        "seed_range": run["seed_range"],
        "seeds": seeds,
        "provenance": provenance,
        "fidelity": config.provenance(),
        "protocol_caveat": es.PROTOCOL_CAVEAT,
    }
    out = (
        Path(__file__).resolve().parents[1]
        / "logs"
        / f"eval_normal_{time.strftime('%Y%m%d_%H%M%S')}_{config.story_track}_{config.armor_track}_{uuid4().hex[:12]}.jsonl"
    )
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("x", encoding="utf-8") as f:
        for r in res:
            f.write(json.dumps(r.__dict__, ensure_ascii=False, default=str) + "\n")
        f.write(json.dumps({"summary": summary}, ensure_ascii=False, default=str) + "\n")
    print(json.dumps(summary, ensure_ascii=False, indent=1, default=str))
    print(out)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
