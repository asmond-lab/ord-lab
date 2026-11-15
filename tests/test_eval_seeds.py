"""Eval seed protocol: splits, ranges, CLI provenance — no episode execution."""
from __future__ import annotations

import argparse
import io
import json
import sys
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]


class SeedSplitRanges(unittest.TestCase):
    def test_declared_ranges_disjoint_and_unique(self):
        from ordr import eval_seeds as es

        train = es.seeds_for("train")
        val = es.seeds_for("validation")
        final = es.seeds_for("final")
        legacy = es.seeds_for("legacy")

        self.assertEqual(train, list(range(1000, 10000)))
        self.assertEqual(val, list(range(500, 1000)))
        self.assertEqual(final, list(range(10000, 10300)))
        self.assertEqual(legacy, list(range(0, 300)))

        sets = {
            "train": set(train),
            "validation": set(val),
            "final": set(final),
            "legacy": set(legacy),
        }
        names = list(sets)
        for i, a in enumerate(names):
            for b in names[i + 1 :]:
                inter = sets[a] & sets[b]
                self.assertFalse(inter, f"{a} overlaps {b}: {sorted(inter)[:5]}")

        for name, s in sets.items():
            self.assertEqual(len(s), len(list(s)), f"{name} not unique")

        meta = es.SPLIT_META
        self.assertEqual(meta["legacy"]["status"], "contaminated")
        self.assertFalse(meta["legacy"]["allowed_as_final"])
        self.assertEqual(meta["train"]["role"], "developmental")
        self.assertEqual(meta["validation"]["role"], "developmental")
        self.assertEqual(meta["final"]["role"], "final_test")
        # Protocol alone does not prevent leakage — must be stated.
        self.assertIn("leakage", es.PROTOCOL_CAVEAT.lower())

    def test_select_seeds_limit_and_reject_unknown_split(self):
        from ordr import eval_seeds as es

        self.assertEqual(es.select_seeds("validation", n=3), [500, 501, 502])
        self.assertEqual(es.select_seeds("train", n=2), [1000, 1001])
        with self.assertRaises(ValueError):
            es.select_seeds("nope", n=1)
        with self.assertRaises(ValueError):
            es.select_seeds("validation", n=0)


class FinalOptIn(unittest.TestCase):
    def test_final_requires_explicit_opt_in(self):
        from ordr import eval_seeds as es

        with self.assertRaises(es.FinalSeedOptInError) as ctx:
            es.resolve_run(split="final", n=5, final_opt_in=False)
        self.assertIn("opt", str(ctx.exception).lower())

        # Legacy must never resolve as final certificate
        with self.assertRaises((es.FinalSeedOptInError, ValueError)):
            es.resolve_run(split="legacy", n=5, final_opt_in=True)

    def test_final_with_opt_in_uses_final_range_not_range_n(self):
        from ordr import eval_seeds as es

        run = es.resolve_run(split="final", n=3, final_opt_in=True)
        self.assertEqual(run["seeds"], [10000, 10001, 10002])
        self.assertEqual(run["split"], "final")
        self.assertNotEqual(run["seeds"], list(range(3)))  # never silent range(n)

    def test_developmental_default_is_validation_or_train_not_legacy_final(self):
        from ordr import eval_seeds as es

        run = es.resolve_run(split="validation", n=4, final_opt_in=False)
        self.assertEqual(run["label"], "developmental")
        self.assertNotEqual(run["label"], "final_gate_certificate")
        self.assertEqual(run["seeds"], [500, 501, 502, 503])


class Provenance(unittest.TestCase):
    def test_provenance_includes_split_seeds_assumptions_identity(self):
        from ordr import eval_seeds as es
        from ordr import episode as ep

        run = es.resolve_run(split="validation", n=2, final_opt_in=False)
        prov = es.build_provenance(
            run,
            difficulty="easy",
            sim_identity=getattr(ep, "SIM_IDENTITY", None) or "episode",
            assumptions=ep.ASSUMPTIONS,
            engine_defaults=ep.ENGINE_DEFAULTS,
            policy=ep.POLICY,
            extra_config={"DATA_SKILLS": getattr(ep, "DATA_SKILLS", None)},
        )
        self.assertEqual(prov["split"], "validation")
        self.assertEqual(prov["seed_range"], [500, 999])
        self.assertEqual(prov["seeds"], [500, 501])
        self.assertEqual(prov["eval_label"], "developmental")
        self.assertIn("assumptions", prov)
        self.assertIn("engine_defaults", prov)
        self.assertIn("policy", prov)
        self.assertIn("sim_identity", prov)
        self.assertIn("config", prov)
        self.assertIn("leakage", prov["protocol_caveat"].lower())
        self.assertFalse(prov.get("final_gate_certificate", True))


class CLIBehavior(unittest.TestCase):
    """CLI parsing / dry resolution only — never call run_easy_episode."""

    def _load_parser(self, script_name: str):
        from ordr import eval_seeds as es

        return es.build_eval_argparser(script_name)

    def test_cli_validation_flags(self):
        from ordr import eval_seeds as es

        p = es.build_eval_argparser("eval_easy")
        ns = p.parse_args(["--split", "validation", "-n", "10"])
        run = es.resolve_run_from_args(ns)
        self.assertEqual(run["split"], "validation")
        self.assertEqual(len(run["seeds"]), 10)
        self.assertEqual(run["seeds"][0], 500)
        self.assertEqual(run["label"], "developmental")

    def test_cli_final_without_opt_in_rejected(self):
        from ordr import eval_seeds as es

        p = es.build_eval_argparser("eval_easy")
        ns = p.parse_args(["--split", "final", "-n", "5"])
        with self.assertRaises(es.FinalSeedOptInError):
            es.resolve_run_from_args(ns)

    def test_cli_final_with_deliberate_opt_in(self):
        from ordr import eval_seeds as es

        p = es.build_eval_argparser("eval_easy")
        ns = p.parse_args([
            "--split", "final",
            "-n", "5",
            "--i-understand-final-seeds-are-held-out",
        ])
        run = es.resolve_run_from_args(ns)
        self.assertEqual(run["seeds"], list(range(10000, 10005)))
        self.assertEqual(run["label"], "final_test")
        # Still not a silent certificate claim baked as True without provenance honesty
        self.assertNotEqual(run["label"], "final_gate_certificate")

    def test_cli_rejects_bare_count_as_range_n_fallback(self):
        """Historical `python eval_easy.py 300` used range(300); must not silently continue."""
        from ordr import eval_seeds as es

        p = es.build_eval_argparser("eval_easy")
        # positional n alone without --split must error (no silent range(n))
        with self.assertRaises(SystemExit):
            p.parse_args(["300"])

    def test_eval_scripts_import_seed_protocol_not_range_n(self):
        """Static guard: scripts must not contain bare range(n) seed loop."""
        for name in ("eval_easy.py", "eval_normal.py"):
            text = (ROOT / "scripts" / name).read_text(encoding="utf-8")
            # Dangerous historical pattern: seeds = range(n) / for s in range(n)
            self.assertNotIn("for s in range(n)", text, name)
            self.assertNotIn("range(n)]", text, name)
            self.assertIn("eval_seeds", text, name)
            self.assertIn("developmental", text.lower(), name)
            self.assertIn("final_gate_certificate", text, name)


if __name__ == "__main__":
    unittest.main()
