# ord-lab Rust workspace

Synchronous simulator and learner for the ord-lab map, in pure Rust. The workspace is the whole
implementation: the map's rules, the JASS semantics they run on, the learner, and the CLI. The
frozen JSON fixtures under `oracle/` are the parity authority for the map rounds they recorded.

## Build and check

Run from `rust/`:

```sh
cargo build --workspace
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo fmt --all -- --check
```

The toolchain is pinned by `rust-toolchain.toml` (1.93.1, MSVC target). `Cargo.lock` is committed;
every dependency is pinned with an exact `=` version in the workspace manifest.

## Audit

Every rule the port encodes carries a citation into the recovered map script:

```sh
cargo run -p or-ordr-cli -- audit
cargo run -p or-ordr-cli -- audit --script ../waves/ordr-2331-rules/unpack/war3map-recovered.j
cargo run -p or-ordr-cli -- audit --rules my-rules.json
```

The default script path is relative to `rust/`. `--rules` takes a JSON array of
`{"text": "...", "cites": [{"source": "...", "line": 4117, "snippet": "..."}]}`. The command
exits non-zero if any cited line no longer contains its snippet.

## Golden fixtures

`oracle/golden.json` and `oracle/golden_actions.json` are the frozen record of the original oracle's
behaviour, and they are replayed by the Rust simulator on every test run:

```sh
cargo run -p or-ordr-cli -- golden-episodes        # five layer3 episodes, every round snapshot
cargo run -p or-ordr-cli -- golden-actions         # layer4 action-coverage episodes
cargo run -p or-ordr-cli -- diff --expected a.json --actual b.json
cargo run -p or-ordr-cli -- golden --seed 1 --out golden-1.json
```

`golden-episodes` and `golden-actions` compare against the frozen files and fail on any divergence.
`golden` emits a new fixture in the same shape for one seed; its `meta.source_sha256` block names the
old Python oracle's port surface and records `null` for each of them, because those sources are no
longer in the repository.

## Layout

```
crates/or-ordr-core/   simulator: JASS semantics, shared-OI stream, citations, map rules, env
crates/or-ordr-learn/  linear softmax policy, CEM, REINFORCE, six-stage curriculum
crates/or-ordr-cli/    audit, golden, diff, episode, train, eval, play, status
crates/replay-probe/   .w3g replay order tallies (w3grs)
oracle/                frozen golden fixtures (JSON) and their provenance notes
notes/                 FOUNDATION, spell-layer, and scope-gap notes
```

Nothing outside `rust/` is written by this workspace; `waves/` and `replays/` are read-only inputs.

## Dependency policy

No async runtime, no `rand`, no `ndarray`. The RNG is the map's own LCG, hand-written, because a
differently-seeded stream anywhere breaks parity with the frozen fixtures. Allowed crates are
`serde` + `serde_json`, `clap`, and `thiserror`, pinned exactly.

## Fidelity notes

- `jass.rs` reproduces Blizzard.j's `ModuloInteger`, including the negative-remainder guard.
- `rng.rs` reproduces `Mto(lo,hi)` and notes the map's short orbit (62,856 states from seed 1:
  25,134-step tail, 37,722-state cycle).
- `rng::mto_from_oi` evaluates the quotient in `f64` to match the frozen `oracle/golden.json`
  values. The engine itself uses single-precision reals; the width question is a tracked fidelity
  item, not settled here.
