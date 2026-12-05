<p align="center">
  <img src="assets/banner.png" width="100%" alt="ORD LAB — Pure-Rust ORDR 2.331 Simulator and RL Engine">
</p>

<h1 align="center">
  <img src="assets/logo.png" width="88" alt="ORD LAB logo"><br>
  ORD LAB
</h1>

<p align="center">
  <b>A 100% pure-Rust deterministic simulator and neural RL engine for One Piece Random Defense R 2.331 (ORDR)</b><br>
  <sub>Powering the AI strategy research behind <a href="https://randypick.com"><b>RandyPick</b></a> · 원피스랜덤디펜스 R 2.331 순수 Rust 시뮬레이터 &amp; 강화학습 엔진</sub>
</p>

<p align="center">
  <img alt="Rust 1.93.1" src="https://img.shields.io/badge/rust-1.93.1-dea584?logo=rust&logoColor=white">
  <img alt="100% Rust" src="https://img.shields.io/badge/stack-100%25%20Rust-2ea44f">
  <img alt="Safe Rust" src="https://img.shields.io/badge/unsafe-forbidden-0969da">
  <img alt="Map ORDR 2.331" src="https://img.shields.io/badge/map-ORDR%202.331-6f42c1">
  <img alt="License MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue">
  <a href="https://randypick.com"><img alt="RandyPick" src="https://img.shields.io/badge/product-randypick.com-111827"></a>
</p>

<p align="center">
  <a href="https://randypick.com">RandyPick Web</a> ·
  <a href="RULE_AUDIT.md">Rule Audit</a> ·
  <a href="FIDELITY_STATUS.md">Fidelity Status</a> ·
  <a href="INVALID-EVIDENCE.md">Invalid Evidence</a> ·
  <a href="docs/ci/README.md">CI &amp; Runner</a> ·
  <a href="rust/notes">Design Notes</a>
</p>

---

## Overview · 소개

**ORD LAB** is a synchronous, pure-Rust simulator and reinforcement learning laboratory for the Warcraft III custom map *One Piece Random Defense R 2.331[R]* (ORDR), built directly from the map's recovered JASS source (`waves/ordr-2331-rules/unpack/war3map-recovered.j`, 3.1 MB) alongside documented Warcraft III engine semantics (`docs/engine-external-evidence.md`).

Every gameplay subsystem — round clocks, economy, recipes, shops, quests, story bosses, combat, and on-attack spells — carries source-line citations (`war3map-recovered.j:LINE`) and is audited by `or-ordr-core` against golden fixtures, scenario tests, and 272 pinned embedded JASS VM spell handlers. On top of the simulator sits a GPU-accelerated neural policy/value RL pipeline (`or-ordr-mlp`, Burn + WGPU) designed to train agents across the six-stage curriculum from **Easy** to **Nightmare (Isekai)** without leaking hidden game state.

워크래프트 III 커스텀 맵 《원피스랜덤디펜스 R 2.331[R]》(ORDR)의 복원된 JASS 원문과 문서화된 엔진 근거를 바탕으로 구축한 **순수 Rust 동기 시뮬레이터 및 신경망 강화학습 실험실**입니다. [RandyPick](https://randypick.com) AI 전략 코치의 시뮬레이션·정책 학습 기반 연구 저장소이며, 라운드·경제·조합·상점·스토리·전투·스펠 레이어 전체에 맵 원문 줄 번호 인용과 정합성 감사 게이트를 적용합니다.

---

## Key Highlights · 주요 특징

| Pillar | Details |
|---|---|
| **100% Pure Safe Rust**<br>순수 Rust 스택 | Simulator, feature encoder, linear/BC learner, Burn/WGPU GPU neural trainer, `.w3g` replay parser, and CLI are all Rust (`rustc 1.93.1`). `or-ordr-core`, `or-ordr-learn`, and `or-ordr-mlp` enforce `#![forbid(unsafe_code)]`. |
| **Map-Cited Deterministic Core**<br>원문 인용 시뮬레이터 | Built-in JASS VM with **272** pinned on-attack spell handlers and **65** audited action families (`Off` and `Isekai` modes). Verified by frozen golden episode/action fixtures (`rust/oracle/*.json`), citation audits, and scenario tests. |
| **Honest Evaluation & Seed Contract**<br>엄격한 시드 분리·평가 계약 | Hard-coded seed isolation prevents holdout leakage: training `2000..2599`, confirm `2600..2799`, check `2800..2999`, model selection `4000..4019`, and final holdout `3000..3019` (or 100-seed `3000..3099`). Includes paired McNemar evaluation (`compare-evals`) and value calibration diagnostics (`value-probe`). |
| **Burn/WGPU PPO + GRPO + SIL + Replay-DAgger**<br>GPU 강화학습·리플레이 파이프라인 | `replay-probe` extracts orders, fusions, traits, abilities, and movement from 15 Nightmare (Isekai) clear `.w3g` replays. `or-ordr-mlp` trains a Policy/Value MLP (`1142 -> 512(LN) -> 256(LN) -> 1` on `main`, `SCHEMA_VERSION = 30`) with CPU parallel rollouts, GPU updates, GAE (`λ=0.95`), Self-Imitation Learning (SIL), optional GRPO (`--grpo-group`), and soft-label Replay-DAgger. |

---

## Architecture & Workspace Layout · 저장소 구조

```text
rust/
├── crates/or-ordr-core/   Deterministic ORDR 2.331 simulator, map loaders (w3u/w3a/wts/w3e/wpm),
│                          embedded JASS VM (272 spell handlers), 65-family citation audit
├── crates/or-ordr-learn/  Observation/action schema (1,142-dim v8 on main, strict-prefix upgrader),
│                          legal action mask, LoopWatch guard, linear CEM/REINFORCE, replay BC, curriculum contract
├── crates/or-ordr-mlp/    Burn/WGPU Policy & Value MLP (1142 -> 512(LN) -> 256(LN) -> 1),
│                          CPU rollout overlap + GPU PPO/GRPO, GAE, SIL elite buffer, Replay-DAgger
├── crates/or-ordr-cli/    Unified CLI: audit, golden-*, play, train, eval, train-bc, train-mlp,
│                          eval-mlp, value-probe, compare-evals, replay-timeline, status
├── crates/replay-probe/   Warcraft III .w3g replay action, selection, and command-card timeline extractor
├── oracle/                Frozen golden episode and action fixtures (JSON)
└── notes/                 Architecture, spell-layer, observation, and RL design notes

checkpoints/               Starting MLP checkpoints for reproducible continuation (easy-off, normal-off)
waves/ordr-2331-rules/     Recovered map data (unpack/) and rule notes
replays/                   15 Nightmare (Isekai) clear .w3g replay corpus
docs/                      Engine evidence, honest evaluation design, and CI runner setup
.github/workflows/         GitHub Actions CI (ubuntu-latest) and manual dispatch training workflows
```

| Crate | Role |
|---|---|
| `or-ordr-core` | Map loader (`w3u`/`w3a`/`wts`/`w3e`/`wpm`), embedded JASS VM, shared RNG stream, economy/recipe/shop/quest/story/combat/spell rules, citation audit |
| `or-ordr-learn` | 1,142-dim v8 feature encoder (`SCHEMA_VERSION = 30`), legal action catalog, `LoopWatch` guard, linear CEM/REINFORCE, replay BC, seed & curriculum contracts |
| `or-ordr-mlp` | Burn/WGPU Policy/Value MLP (`1142 -> 512(LN) -> 256(LN) -> 1`), parallel CPU rollouts + GPU PPO/GRPO, GAE, SIL elite buffer, soft-label Replay-DAgger |
| `or-ordr-cli` | CLI entrypoint for auditing, golden verification, interactive play, training, evaluation, and statistical comparison |
| `replay-probe` | `.w3g` replay parser for unit selection streams, orders, and command-card presses |

---

## Six-Stage Curriculum & Active R&D · 커리큘럼 및 연구 현황

Policies advance strictly in order across six difficulty stages, gated on unit-count-0 (zero-leak) clear rate over unseen holdout seeds (`3000..3099`):

```text
Easy (off) -> Normal (off) -> Hard (off) -> Hell (isekai) -> God (isekai) -> Nightmare (isekai)
  >= 90%         >= 90%         >= 90%         >= 90%           >= 90%            >= 99%
```

- **On `main`**: Full v8 (1,142-dim) simulator, 65 audited action families, 272 JASS VM spell handlers, honest train/confirm/check/holdout evaluation pipeline (`compare-evals`, `value-probe`), GPU PPO/GRPO/SIL/Replay-DAgger trainer, and baseline checkpoints (`checkpoints/easy-off-v6.json`, `checkpoints/normal-off-v6.json`).
- **Active R&D (upcoming merge)**: v12 (1,248-dim) observation schema, Dr. GRPO + custom WGPU compute kernels, lossless 10.6x combat rollout optimization, live Warcraft III / RandyPick multi-difficulty neural coach export, and 100-seed holdout (`3000..3099`, `argmax`, 0 spell errors) curriculum promotion passes across all six stages (`Easy 100%`, `Normal 98%`, `Hard 100%`, `Hell Isekai 99%`, `God Isekai 99%`, `Nightmare Isekai 99%`).

---

## Quick Start · 시작하기

Requires **Rust 1.93.1** (pinned in `rust/rust-toolchain.toml`).

```sh
cd rust

# 1. Build and run the full workspace test suite
cargo build --workspace
cargo test --workspace

# 2. Re-verify map rule citations and golden episode/action fixtures
cargo run --release -p or-ordr-cli -- audit
cargo run --release -p or-ordr-cli -- golden-episodes
cargo run --release -p or-ordr-cli -- golden-actions

# 3. Continue GPU MLP training (PPO + GAE + SIL + confirm/check bands)
cargo run --release -p or-ordr-cli -- train-mlp \
  --difficulty easy --mode off \
  --init ../checkpoints/easy-off-v6.json \
  --seed-start 2000 --episodes 64 --episodes-per-update 16 --updates 20 \
  --max-steps 6000 --lr 0.00003 --gae-lambda 0.95 --sil-top-k 16 --sil-steps 4 \
  --device auto --confirm-seed-start 2600 --confirm-seeds 200 \
  --out train-mlp-easy.json

# 4. Evaluate an MLP checkpoint on the model-selection (4000..) or holdout (3000..) band
cargo run --release -p or-ordr-cli -- eval-mlp \
  --difficulty easy --mode off --policy ../checkpoints/easy-off-v6.json \
  --seed-start 4000 --episodes 20 --max-steps 6000 --selection argmax --device auto \
  --out eval-mlp-easy.jsonl

# 5. Compare two evaluation logs statistically (paired McNemar + 95% CI)
cargo run --release -p or-ordr-cli -- compare-evals \
  --a eval-a.jsonl --b eval-b.jsonl

# 6. Play interactively with the exact observation space the policy sees
cargo run --release -p or-ordr-cli -- play
```

See `cargo run -p or-ordr-cli -- --help` and `cargo run -p or-ordr-cli -- train-mlp --help` for full CLI documentation.

### Seed Split Contract · 시드 분리 계약

| Split | Seed Range | Purpose |
|---|---|---|
| Train | `2000..2599` | Rollout & gradient updates |
| Confirm | `2600..2799` | Post-run unbiased confirmation |
| Check | `2800..2999` | Mid-training best-checkpoint ratchet |
| Model Selection | `4000..4019` | Cross-run model selection |
| Final Holdout | `3000..3019` / `3000..3099` | Final curriculum promotion gate (20-seed / 100-seed) |

Contaminated historical seed ranges (`0..300`, `500..700`, `10000..10300`) are rejected automatically.

---

## CI & Workflows · CI 및 워크플로

| Workflow | Trigger | Runner | Purpose |
|---|---|---|---|
| [`.github/workflows/ci.yml`](.github/workflows/ci.yml) | `push`, `pull_request` | `ubuntu-latest` | Runs `cargo test --workspace --locked --no-fail-fast` |
| [`.github/workflows/fast-test.yml`](.github/workflows/fast-test.yml) | `workflow_dispatch` | Self-hosted Windows | Targeted crate incremental tests |
| [`.github/workflows/train.yml`](.github/workflows/train.yml) | `workflow_dispatch` | Self-hosted Windows (GPU) | Dispatches `train`, `train-bc`, `train-mlp`, or `train-bc-then-mlp` and uploads checkpoints/logs |

Self-hosted runner setup instructions are documented in [`docs/ci/README.md`](docs/ci/README.md).

---

## Documentation · 문서

- [`RULE_AUDIT.md`](RULE_AUDIT.md) — Map-rule citation audit summary
- [`FIDELITY_STATUS.md`](FIDELITY_STATUS.md) — Module-by-module fidelity parity ledger
- [`INVALID-EVIDENCE.md`](INVALID-EVIDENCE.md) — Rejected claims and non-authoritative evidence log
- [`docs/engine-external-evidence.md`](docs/engine-external-evidence.md) — Documented Warcraft III engine behavior references
- [`docs/design/2026-11-23-honest-eval-pipeline.md`](docs/design/2026-11-23-honest-eval-pipeline.md) — Honest evaluation & statistical comparison design
- [`docs/ci/README.md`](docs/ci/README.md) — CI workflows and Windows self-hosted runner guide
- [`rust/notes/`](rust/notes) — Deep-dive notes (FOUNDATION, SPELL_LAYER, OBSERVATION_FEATURES, PPO_SIGNAL)

---

<p align="center">
  <sub>Built by <a href="https://randypick.com">RandyPick Studio</a> · Code licensed under MIT OR Apache-2.0 (see <code>rust/Cargo.toml</code>) · Map content belongs to its authors.</sub>
</p>
