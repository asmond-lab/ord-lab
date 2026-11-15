"""Evaluation seed splits and provenance (developmental vs held-out final).

This module alone does NOT prevent train/eval leakage — callers must still avoid
tuning on final seeds and must not treat ordinary runs as a final gate certificate.
Legacy seeds 0–299 are contaminated by prior unrestricted tuning/evals.
"""
from __future__ import annotations

import argparse
from typing import Any

PROTOCOL_CAVEAT = (
    "Seed splits and opt-in checks reduce accidental use of held-out seeds but do not "
    "by themselves prevent leakage (e.g. human peeking, log reuse, or tuning on final). "
    "Ordinary evals are developmental, not a final gate certificate."
)

SPLIT_META: dict[str, dict[str, Any]] = {
    "train": {
        "lo": 1000,
        "hi_exclusive": 10000,
        "role": "developmental",
        "status": "clean_for_tuning",
        "allowed_as_final": False,
    },
    "validation": {
        "lo": 500,
        "hi_exclusive": 1000,
        "role": "developmental",
        "status": "clean_for_selection",
        "allowed_as_final": False,
    },
    "final": {
        "lo": 10000,
        "hi_exclusive": 10300,
        "role": "final_test",
        "status": "held_out",
        "allowed_as_final": True,
    },
    "legacy": {
        "lo": 0,
        "hi_exclusive": 300,
        "role": "contaminated",
        "status": "contaminated",
        "allowed_as_final": False,
    },
}


class FinalSeedOptInError(ValueError):
    """Raised when final (or forbidden) split is requested without deliberate opt-in."""


def seeds_for(split: str) -> list[int]:
    if split not in SPLIT_META:
        raise ValueError(f"unknown split {split!r}; expected one of {sorted(SPLIT_META)}")
    m = SPLIT_META[split]
    return list(range(m["lo"], m["hi_exclusive"]))


def select_seeds(split: str, n: int) -> list[int]:
    if n <= 0:
        raise ValueError(f"n must be positive, got {n}")
    all_seeds = seeds_for(split)
    if n > len(all_seeds):
        raise ValueError(f"n={n} exceeds {split} size {len(all_seeds)}")
    return all_seeds[:n]


def resolve_run(*, split: str, n: int, final_opt_in: bool = False) -> dict[str, Any]:
    if split not in SPLIT_META:
        raise ValueError(f"unknown split {split!r}")
    meta = SPLIT_META[split]
    if split == "final" and not final_opt_in:
        raise FinalSeedOptInError(
            "final split requires explicit deliberate opt-in "
            "(--i-understand-final-seeds-are-held-out); refusing missing opt-in"
        )
    if split == "legacy" and final_opt_in:
        raise FinalSeedOptInError(
            "legacy seeds 0-299 are contaminated and must not be used as final"
        )

    seeds = select_seeds(split, n)
    label = "final_test" if split == "final" else (
        "contaminated_legacy" if split == "legacy" else "developmental"
    )
    return {
        "split": split,
        "seeds": seeds,
        "seed_range": [meta["lo"], meta["hi_exclusive"] - 1],
        "n": n,
        "label": label,
        "meta": dict(meta),
        "protocol_caveat": PROTOCOL_CAVEAT,
        "final_opt_in": bool(final_opt_in),
    }


def build_provenance(
    run: dict[str, Any],
    *,
    difficulty: str,
    sim_identity: str,
    assumptions: Any,
    engine_defaults: Any,
    policy: Any,
    extra_config: dict[str, Any] | None = None,
) -> dict[str, Any]:
    return {
        "split": run["split"],
        "seeds": list(run["seeds"]),
        "seed_range": list(run["seed_range"]),
        "episodes": run["n"],
        "eval_label": run["label"],
        "final_gate_certificate": False,  # protocol never self-certifies a gate
        "difficulty": difficulty,
        "sim_identity": sim_identity,
        "assumptions": assumptions,
        "engine_defaults": engine_defaults,
        "policy": policy,
        "config": dict(extra_config or {}),
        "protocol_caveat": run.get("protocol_caveat", PROTOCOL_CAVEAT),
        "split_meta": run.get("meta"),
    }


def build_eval_argparser(prog: str) -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        prog=prog,
        description=(
            "Developmental eval by default. Final seeds require deliberate opt-in. "
            "Never silently falls back to seeds 0..n-1. " + PROTOCOL_CAVEAT
        ),
    )
    p.add_argument(
        "--split",
        required=True,
        choices=sorted(SPLIT_META),
        help="train|validation|final|legacy (legacy=contaminated 0–299, not final)",
    )
    p.add_argument(
        "-n",
        "--episodes",
        type=int,
        required=True,
        dest="n",
        help="number of seeds from the start of the split range (not range(n) from 0)",
    )
    p.add_argument(
        "--i-understand-final-seeds-are-held-out",
        action="store_true",
        dest="final_opt_in",
        help="required deliberate opt-in to run --split final (held-out; do not tune on these)",
    )
    return p


def resolve_run_from_args(ns: argparse.Namespace) -> dict[str, Any]:
    return resolve_run(split=ns.split, n=ns.n, final_opt_in=bool(getattr(ns, "final_opt_in", False)))
