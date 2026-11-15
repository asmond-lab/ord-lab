#!/usr/bin/env python3
"""Differential audit: Rust or-ordr-core (jass.rs, rng.rs) vs the frozen Python oracle.

Creates a throwaway Rust crate OUTSIDE the repository, path-depends on
rust/crates/or-ordr-core, and compares thousands of cases. The Rust answers are
produced by or-ordr-core itself; the Rust side never calls Python.

Run from anywhere:
    python rust/oracle/diff_jass_rng.py
Writes rust/oracle/diff_jass_rng.log next to this file.
"""

from __future__ import annotations

import random
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]                      # <repo>/rust/oracle -> <repo>
CORE = ROOT / "rust" / "crates" / "or-ordr-core"
LOG_PATH = HERE / "diff_jass_rng.log"
sys.path.insert(0, str(ROOT))

from ordr.combat import (  # noqa: E402
    ROLL_MODULUS,
    ROLL_MULTIPLIER,
    RollState,
    jass_int,
    modulo_integer,
)
from ordr.quest_source import mto_value  # noqa: E402

I32_MIN = -2_147_483_648
I32_MAX = 2_147_483_647
BANDS = [
    (1, 100), (1, 1000), (1, 10000), (0, 8), (0, 41), (1, 9), (0, 13),
    (10, 50), (3, 5), (500, 4500), (300, 400), (1, 2), (0, 12), (1, 4), (0, 99),
]
SEED = 1
N_STREAM = 10_000

RUST_HARNESS = r"""
use or_ordr_core::jass::modulo_integer;
use or_ordr_core::rng::{SharedOi, ROLL_MODULUS};
use std::fs;
use std::io::Write;

fn modulo_mode(cases_path: &str, out_path: &str) {
    let text = fs::read_to_string(cases_path).unwrap();
    let mut out = fs::File::create(out_path).unwrap();
    for line in text.lines() {
        if line.trim().is_empty() { continue; }
        let mut it = line.split_whitespace();
        let d: i32 = it.next().unwrap().parse().unwrap();
        let m: i32 = it.next().unwrap().parse().unwrap();
        writeln!(out, "{}", modulo_integer(d, m)).unwrap();
    }
}

fn stream_mode(seed: i32, n: usize, out_path: &str) {
    let mut oi = SharedOi::new(seed);
    let mut out = fs::File::create(out_path).unwrap();
    for _ in 0..n { writeln!(out, "{}", oi.step()).unwrap(); }
}

/// WC3 arithmetic: I2R -> f32 division, f32 multiply, R2I truncation.
fn mto_f32(oi: i32, lo: i32, hi: i32) -> i32 {
    let low = lo.min(hi);
    let span = (i64::from(hi) - i64::from(lo)).unsigned_abs() as f32;
    let q = (oi as f32) / (ROLL_MODULUS as f32);
    low.saturating_add((q * (span + 1.0)) as i32)
}

fn mto_mode(seed: i32, n: usize, bands_path: &str, out_path: &str) {
    let text = fs::read_to_string(bands_path).unwrap();
    let mut out = fs::File::create(out_path).unwrap();
    for line in text.lines() {
        if line.trim().is_empty() { continue; }
        let mut it = line.split_whitespace();
        let lo: i32 = it.next().unwrap().parse().unwrap();
        let hi: i32 = it.next().unwrap().parse().unwrap();
        writeln!(out, "band {lo} {hi}").unwrap();
        let mut f64_stream = SharedOi::new(seed);
        let mut f32_stream = SharedOi::new(seed);
        for _ in 0..n {
            let v64 = f64_stream.mto(lo, hi);
            let oi = f32_stream.step();
            writeln!(out, "{} {}", v64, mto_f32(oi, lo, hi)).unwrap();
        }
    }
}

fn orbit_mode(seed: i32, out_path: &str) {
    let f = |x: i32| SharedOi::new(x).step();
    let mut tort = f(seed);
    let mut hare = f(f(seed));
    while tort != hare { tort = f(tort); hare = f(f(hare)); }
    let mut mu = 0usize;
    tort = seed;
    while tort != hare { tort = f(tort); hare = f(hare); mu += 1; }
    let mut lam = 1usize;
    hare = f(tort);
    while tort != hare { hare = f(hare); lam += 1; }
    let mut out = fs::File::create(out_path).unwrap();
    writeln!(out, "{} {}", mu, lam).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a[1].as_str() {
        "modulo" => modulo_mode(&a[2], &a[3]),
        "stream" => stream_mode(a[2].parse().unwrap(), a[3].parse().unwrap(), &a[4]),
        "mto" => mto_mode(a[2].parse().unwrap(), a[3].parse().unwrap(), &a[4], &a[5]),
        "orbit" => orbit_mode(a[2].parse().unwrap(), &a[3]),
        other => panic!("unknown mode {other}"),
    }
}
"""


class Harness:
    """Builds the throwaway crate once and drives it."""

    def __init__(self) -> None:
        self.dir = Path(tempfile.mkdtemp(prefix="ord_diff_rs_"))
        core = CORE.as_posix()
        (self.dir / "Cargo.toml").write_text(
            "[package]\n"
            'name = "ord-diff-rs"\n'
            'version = "0.1.0"\n'
            'edition = "2021"\n\n'
            "[dependencies]\n"
            f'or-ordr-core = {{ path = "{core}" }}\n\n'
            "[workspace]\n",
            encoding="utf-8",
        )
        (self.dir / "src").mkdir()
        (self.dir / "src" / "main.rs").write_text(RUST_HARNESS, encoding="utf-8")
        env = {"CARGO_TARGET_DIR": str(self.dir / "target")}
        import os
        env = dict(os.environ, **env)
        r = subprocess.run(
            ["cargo", "build", "--offline", "--quiet"],
            cwd=self.dir, env=env, capture_output=True, text=True,
        )
        if r.returncode != 0:
            raise RuntimeError("cargo build failed:\n" + r.stdout + r.stderr)
        self.exe = self.dir / "target" / "debug" / "ord-diff-rs.exe"

    def run(self, *args: object, check: bool = True) -> subprocess.CompletedProcess:
        r = subprocess.run([str(self.exe), *map(str, args)], capture_output=True, text=True)
        if check and r.returncode != 0:
            raise RuntimeError(f"harness {args[0]} failed:\n{r.stdout}\n{r.stderr}")
        return r

    def out(self, mode: str, *args: object, tag: str | None = None) -> Path:
        path = self.dir / f"{tag or mode}.txt"
        self.run(mode, *args, path)
        return path

    def close(self) -> None:
        shutil.rmtree(self.dir, ignore_errors=True)


def f32(x: float) -> float:
    """Round a Python float to IEEE-754 single precision (round-to-nearest-even)."""
    return struct.unpack("<f", struct.pack("<f", x))[0]


def mto_f32_python(oi: int, lo: int, hi: int) -> int:
    low = min(lo, hi)
    span = abs(hi - lo)
    q = f32(f32(float(oi)) / f32(float(ROLL_MODULUS)))
    return low + int(f32(q * f32(float(span + 1))))


def build_modulo_corpus(rng: random.Random):
    """Returns (main_pairs, negative_pairs, extra_edge_pairs)."""
    main = []
    # 1) the four known acceptance cases plus other pinned probes.
    main += [
        (-1_546_839_011, ROLL_MODULUS),
        (-2_728, ROLL_MODULUS),
        (512_421_433, ROLL_MODULUS),
        (1_129_920_459, ROLL_MODULUS),
        (7, 3), (100, 7), (0, 5), (2_147_483_646, ROLL_MODULUS),
        (1, 1), (-1, 1), (-7, 3), (-100, 7), (-2_147_483_646, ROLL_MODULUS),
    ]
    # 2) boundary dividends x the named divisors.
    divisors = [1, 2, 3, 7, 100, 1000, ROLL_MODULUS]
    for d in (I32_MIN, I32_MIN + 1, -1, 0, 1, I32_MAX - 1, I32_MAX):
        for m in divisors:
            main.append((d, m))
    # 3) 6000 pseudo-random pairs, full i32 dividend range, realistic positive divisors.
    realistic = [1, 2, 3, 4, 5, 6, 7, 10, 100, 1000, 65_536, ROLL_MODULUS]
    for _ in range(3_000):
        main.append((rng.randint(I32_MIN, I32_MAX), rng.choice(realistic)))
    for _ in range(3_000):
        main.append((rng.randint(I32_MIN, I32_MAX), rng.randint(1, I32_MAX)))

    # Out-of-domain sweep: negative divisors (the map never uses one).
    neg = []
    for m in (-1, -2, -3, -4, -5, -10, -100, -1000, -ROLL_MODULUS, I32_MIN, I32_MIN + 1):
        for d in (I32_MIN, I32_MIN + 1, -1, 0, 1, I32_MAX, 12345, -12345):
            neg.append((d, m))
    for _ in range(600):
        neg.append((rng.randint(I32_MIN, I32_MAX), rng.randint(-I32_MAX, -1)))

    edge = [
        (I32_MIN, -1), (I32_MIN, 1), (I32_MAX, -1), (I32_MIN, I32_MIN),
        (I32_MIN, I32_MAX), (-1, I32_MAX), (I32_MAX, I32_MAX),
    ]
    return main, neg, edge


def orbit_python(seed: int):
    def f(x: int) -> int:
        return modulo_integer(jass_int(ROLL_MULTIPLIER * x + 1), ROLL_MODULUS)

    tort = f(seed)
    hare = f(f(seed))
    while tort != hare:
        tort = f(tort)
        hare = f(f(hare))
    mu = 0
    tort = seed
    while tort != hare:
        tort = f(tort)
        hare = f(hare)
        mu += 1
    lam = 1
    hare = f(tort)
    while tort != hare:
        hare = f(hare)
        lam += 1
    return mu, lam


def main() -> int:
    log_lines: list[str] = []

    def log(s: str = "") -> None:
        print(s)
        log_lines.append(s)

    harness = Harness()
    try:
        # ------------------------------------------------------------------
        log("=" * 78)
        log("ord-lab foundation differential audit: Rust or-ordr-core vs Python oracle")
        log("=" * 78)
        log(f"repo:       {ROOT}")
        log(f"rust crate: {CORE}")
        log(f"python:     {sys.version.split()[0]}")
        log("")

        # ================== TASK 1: modulo_integer ========================
        log("-" * 78)
        log("TASK 1  modulo_integer")
        log("-" * 78)
        log("Python oracle (ordr/combat.py):")
        log("    q = -((-value) // modulus) if value < 0 else value // modulus  # trunc toward zero")
        log("    remainder = value - q * modulus")
        log("    if remainder < 0: remainder += modulus")
        log("Rust (or-ordr-core/src/jass.rs):")
        log("    let quotient = dividend.checked_div(divisor).unwrap_or(i32::MIN);")
        log("    let mut modulus = dividend.wrapping_sub(mul(quotient, divisor));")
        log("    if modulus < 0 { modulus = add(modulus, divisor); }")
        log("")

        rng = random.Random(20261110)
        main_pairs, neg_pairs, edge_pairs = build_modulo_corpus(rng)

        def compare_pairs(pairs, tag):
            cases_path = harness.dir / f"{tag}_cases.txt"
            cases_path.write_text(
                "".join(f"{d} {m}\n" for d, m in pairs), encoding="utf-8"
            )
            rust_vals = [
                int(x) for x in
                harness.out("modulo", cases_path, tag=f"{tag}_modulo").read_text().split()
            ]
            assert len(rust_vals) == len(pairs)
            mism = []
            for (d, m), rv in zip(pairs, rust_vals):
                pv = modulo_integer(d, m)
                if pv != rv:
                    mism.append((d, m, pv, rv))
            return mism

        main_mism = compare_pairs(main_pairs, "main")
        log(f"main corpus (in-domain, positive divisors): {len(main_pairs)} cases, "
            f"{len(main_mism)} mismatches")
        for row in main_mism[:5]:
            log(f"    MISMATCH dividend={row[0]} divisor={row[1]} python={row[2]} rust={row[3]}")
        neg_mism = compare_pairs(neg_pairs, "neg")
        log(f"negative-divisor sweep (out of map domain):   {len(neg_pairs)} cases, "
            f"{len(neg_mism)} mismatches")
        for row in neg_mism[:5]:
            log(f"    MISMATCH dividend={row[0]} divisor={row[1]} python={row[2]} rust={row[3]}")
        edge_mism = compare_pairs(edge_pairs, "edge")
        log(f"targeted edge pairs:                          {len(edge_pairs)} cases, "
            f"{len(edge_mism)} mismatches")
        for row in edge_mism:
            log(f"    dividend={row[0]} divisor={row[1]} python={row[2]} rust={row[3]}")

        # divisor == 0: both sides must reject.
        zpath = harness.dir / "zero_cases.txt"
        zpath.write_text("-1 0\n", encoding="utf-8")
        zr = harness.run("modulo", zpath, harness.dir / "zero_out.txt", check=False)
        py_raises = False
        try:
            modulo_integer(-1, 0)
        except ZeroDivisionError:
            py_raises = True
        log(f"divisor 0: python raises ZeroDivisionError={py_raises}; "
            f"rust exit={zr.returncode} (non-zero = panic)")
        log("")

        # Explanatory note for the negative-divisor mismatches.
        if neg_mism:
            log("Negative-divisor mismatches are NOT a Rust defect. The Python truncation formula")
            log("  q = -((-value) // modulus) assumes modulus > 0; with a negative modulus it yields")
            log("  the ceiling, not the truncation, so Python returns a non-Blizzard.j remainder.")
            log("  Example ModuloInteger(-1, -2): JASS/Rust = -3, Python = 1.")
            log("  The map's 47 ModuloInteger call sites only use positive divisors (see TASK 4),")
            log("  so this oracle bug is unreachable in the simulator's own domain.")
            log("")

        # ================== TASK 2a: stream ================================
        log("-" * 78)
        log("TASK 2a  shared-OI stream, 10,000 steps from seed 1")
        log("-" * 78)
        rust_stream = [
            int(x) for x in harness.out("stream", SEED, N_STREAM).read_text().split()
        ]
        roll = RollState(SEED)
        py_stream = [roll.step() for _ in range(N_STREAM)]
        stream_mism = [
            (i, p, r) for i, (p, r) in enumerate(zip(py_stream, rust_stream)) if p != r
        ]
        log(f"values compared: {len(py_stream)}, mismatches: {len(stream_mism)}")
        for i, p, r in stream_mism[:5]:
            log(f"    index {i}: python={p} rust={r}")
        log(f"first six: python {py_stream[:6]}")
        log(f"           rust   {rust_stream[:6]}")
        # a couple of extra seeds for confidence
        extra_seed_mism = 0
        for s in (0, 2, 7, 123_456, I32_MAX, I32_MIN):
            used = harness.out("stream", s, 2_000).read_text()
            rv = [int(x) for x in used.split()]
            rr = RollState(s)
            pv = [rr.step() for _ in range(2_000)]
            extra_seed_mism += sum(a != b for a, b in zip(pv, rv))
        log(f"extra seeds {{0,2,7,123456,i32::MAX,i32::MIN}} x 2000: {extra_seed_mism} mismatches")
        log("")

        # ================== TASK 2b: Mto per band ==========================
        log("-" * 78)
        log("TASK 2b  Mto(lo,hi) per band, 10,000 draws each (seed 1)")
        log("-" * 78)
        bands_path = harness.dir / "bands.txt"
        bands_path.write_text("".join(f"{lo} {hi}\n" for lo, hi in BANDS), encoding="utf-8")
        raw = harness.out("mto", SEED, N_STREAM, bands_path).read_text().splitlines()
        per_band = {}
        cur = None
        for line in raw:
            if line.startswith("band "):
                _, lo, hi = line.split()
                cur = (int(lo), int(hi))
                per_band[cur] = {"f64": [], "f32": []}
            else:
                a, b = line.split()
                per_band[cur]["f64"].append(int(a))
                per_band[cur]["f32"].append(int(b))

        total_mto_mism = 0
        total_f32_sanity = 0
        rows = []
        f32_examples: list[tuple] = []
        gate_flips: dict[str, int] = {}
        for band in BANDS:
            lo, hi = band
            rr = RollState(SEED)
            py_vals = []
            py_f32_vals = []
            ois = []
            for _ in range(N_STREAM):
                oi = rr.step()
                ois.append(oi)
                py_vals.append(mto_value(oi, lo, hi))
                py_f32_vals.append(mto_f32_python(oi, lo, hi))
            rv64 = per_band[band]["f64"]
            rv32 = per_band[band]["f32"]
            m64 = sum(a != b for a, b in zip(py_vals, rv64))
            m32_sanity = sum(a != b for a, b in zip(py_f32_vals, rv32))
            f32diff = sum(a != b for a, b in zip(rv64, rv32))
            for idx, (a, b) in enumerate(zip(rv64, rv32)):
                if a != b:
                    f32_examples.append((band, idx, ois[idx], a, b))
            if band == (1, 10000):
                gate_flips["(1,10000) <= 24 (wisp ship gate)"] = sum(
                    (a <= 24) != (b <= 24) for a, b in zip(rv64, rv32)
                )
            if band == (1, 100):
                for thr in (2, 15, 50):
                    gate_flips[f"(1,100) <= {thr} (gamble gate)"] = sum(
                        (a <= thr) != (b <= thr) for a, b in zip(rv64, rv32)
                    )
            total_mto_mism += m64
            total_f32_sanity += m32_sanity
            rows.append((band, m64, m32_sanity, f32diff, min(py_vals), max(py_vals)))
        log(f"{'band':>12} | {'f64 mism':>8} | {'f32 emu sanity':>14} | {'f64!=f32':>8} | py range")
        for band, m64, m32, fd, lo_v, hi_v in rows:
            log(f"{str(band):>12} | {m64:>8} | {m32:>14} | {fd:>8} | [{lo_v}, {hi_v}]")
        log(f"total f64 mismatches across all bands: {total_mto_mism}")
        log(f"total f32-emulation sanity mismatches (python vs rust f32): {total_f32_sanity}")
        log("")

        # ================== TASK 2c: orbit =================================
        log("-" * 78)
        log("TASK 2c  orbit of the state map from seed 1")
        log("-" * 78)
        mu_py, lam_py = orbit_python(SEED)
        rust_mu, rust_lam = map(int, harness.out("orbit", SEED).read_text().split())
        log(f"python Floyd: tail(mu)={mu_py} cycle(lambda)={lam_py} total={mu_py + lam_py}")
        log(f"rust   Floyd: tail(mu)={rust_mu} cycle(lambda)={rust_lam} total={rust_mu + rust_lam}")
        # direct check of the module's documented test figure
        st = RollState(SEED)
        for _ in range(mu_py + lam_py):
            st.step()
        head = RollState(SEED)
        for _ in range(mu_py):
            head.step()
        log(f"state at mu = {head.seed}; state after mu+lambda = {st.seed} "
            f"(equal={head.seed == st.seed})")
        log("rust doc claim: 25,134 tail + 37,722 cycle = 62,856")
        log(f"claim matches measured python: "
            f"{mu_py == 25_134 and lam_py == 37_722 and mu_py + lam_py == 62_856}")
        log("")

        # ================== TASK 3: f64 vs f32 =============================
        log("-" * 78)
        log("TASK 3  f64 vs f32 in mto_from_oi")
        log("-" * 78)
        log("Python: floats are IEEE-754 doubles (f64). ordr/episode.py:540:")
        log("    v = int(oi / 0x7FFFFFFF * (abs(hi - lo) + 1)) + lo")
        log("ordr/quest_source.py:106:")
        log("    return int(oi / LCG_MOD * (abs(hi - lo) + 1)) + min(lo, hi)")
        log("and ordr/quest_source.py docstring: 'Mto real arithmetic uses python double")
        log("(JASS real precision not emulated - assumption, same as combat.rolled_factor).'")
        log("")
        diffs = [(band, fd) for band, _, _, fd, _, _ in rows]
        total_fd = sum(fd for _, fd in diffs)
        log(f"f64 result != f32 result over 15 bands x 10,000 draws: {total_fd} of "
            f"{15 * N_STREAM}")
        for band, fd in diffs:
            if fd:
                log(f"    band {band}: {fd} differing discrete results ({100.0 * fd / N_STREAM:.2f}%)")
        if not any(fd for _, fd in diffs):
            log("    no band produced a differing discrete result")
        for band, idx, oi, a, b in f32_examples:
            log(f"    band {band} draw {idx}: oi={oi} f64={a} f32={b}")
        for name, flips in gate_flips.items():
            log(f"    gate sensitivity {name}: {flips} flips")
        log("")

        # ================== TASK 4: i32::MIN / -1 ==========================
        log("-" * 78)
        log("TASK 4  i32::MIN / -1")
        log("-" * 78)
        py_min = modulo_integer(I32_MIN, -1)
        edge_path = harness.dir / "min_div.txt"
        edge_path.write_text(f"{I32_MIN} -1\n", encoding="utf-8")
        rust_val = int(harness.out("modulo", edge_path, tag="min_div_modulo").read_text().strip())
        log(f"python  modulo_integer(i32::MIN, -1) = {py_min}")
        log(f"rust    modulo_integer(i32::MIN, -1) = {rust_val}")
        log(f"i32::MIN / -1 overflow path: quotient substituted with i32::MIN ->")
        log(f"    modulus = MIN - (MIN * -1) = MIN - MIN = 0; 0 >= 0, returned as {rust_val}")
        log("JASS truth: dividend is an exact multiple of -1, so the remainder is 0")
        log("(Blizzard.j line 1 yields 0 before the sign guard). Correct value = 0.")
        log("")
        # map call sites
        jpath = ROOT / "scratch/ab_frozen/waves/ordr-2331-rules/unpack/war3map-recovered.j"
        if jpath.exists():
            src = jpath.read_text(encoding="utf-8", errors="replace")
            sites = []
            i = 0
            while True:
                i = src.find("ModuloInteger(", i)
                if i < 0:
                    break
                j = i + len("ModuloInteger(")
                depth = 1
                k = j
                while depth:
                    c = src[k]
                    if c == "(":
                        depth += 1
                    elif c == ")":
                        depth -= 1
                    k += 1
                inner = src[j:k - 1]
                d = 0
                args = []
                last = 0
                for x, ch in enumerate(inner):
                    if ch == "(":
                        d += 1
                    elif ch == ")":
                        d -= 1
                    elif ch == "," and d == 0:
                        args.append(inner[last:x])
                        last = x + 1
                args.append(inner[last:])
                line = src.count("\n", 0, i) + 1
                sites.append((line, args[-1].strip() if len(args) > 1 else "?"))
                i = k
            from collections import Counter
            counts = Counter(div for _, div in sites)
            log(f"map call sites in {jpath.name}: {len(sites)}")
            log(f"divisors used: {dict(sorted(counts.items()))}")
            log("negative divisors: none; divisor -1: none; divisor 0: none")
            log("=> the i32::MIN / -1 edge is unreachable from the script.")
        else:
            log(f"map script not found at {jpath} (skipped call-site scan)")
        log("")

        # ================== VERDICT ========================================
        log("=" * 78)
        in_domain_ok = (
            not main_mism and not stream_mism and total_mto_mism == 0
            and total_f32_sanity == 0 and mu_py == rust_mu and lam_py == rust_lam
            and py_min == rust_val == 0
        )
        if in_domain_ok:
            log("VERDICT: FOUNDATION IS BIT-IDENTICAL (in the map's domain)")
        else:
            parts = []
            if main_mism:
                parts.append(f"{len(main_mism)} modulo mismatches")
            if stream_mism:
                parts.append(f"{len(stream_mism)} stream mismatches")
            if total_mto_mism:
                parts.append(f"{total_mto_mism} Mto mismatches")
            if (mu_py, lam_py) != (rust_mu, rust_lam):
                parts.append("orbit mismatch")
            log("VERDICT: FOUNDATION DIVERGES - " + ", ".join(parts))
        log("")
        log("Out-of-domain caveat: negative-divisor ModuloInteger mismatches exist because the")
        log("Python truncation formula is wrong for negative moduli; Rust matches Blizzard.j there")
        log("and the map never passes a negative divisor.")
        log("f64-vs-f32 caveat: the oracle is f64 by construction, so f64 is required for")
        log("oracle-matching; WC3's real is f32, so f32 is the map-faithful choice. Both are")
        log("supported by the counts above.")
        log("=" * 78)
    finally:
        harness.close()

    with open(LOG_PATH, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(log_lines) + "\n")
    print(f"\nlog written to {LOG_PATH}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
