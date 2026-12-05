<p align="center">
  <img src="assets/banner.png" width="100%" alt="ORD LAB — 원피스랜덤디펜스 R 2.331 순수 Rust 시뮬레이터 및 강화학습 엔진">
</p>

<h1 align="center">
  <img src="assets/logo.png" width="88" alt="ORD LAB 로고"><br>
  ORD LAB
</h1>

<p align="center">
  <b>원피스랜덤디펜스 R 2.331(ORDR)을 위한 100% 순수 Rust 결정론적 시뮬레이터 및 신경망 강화학습 엔진</b><br>
  <sub><a href="https://randypick.com"><b>랜디픽(RandyPick)</b></a> AI 전략 코치의 시뮬레이션 및 정책 학습 연구 기반</sub>
</p>

<p align="center">
  <a href="README.md">English</a> | <strong>한국어</strong>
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
  <a href="https://randypick.com">랜디픽 웹</a> ·
  <a href="RULE_AUDIT.md">규칙 감사</a> ·
  <a href="FIDELITY_STATUS.md">정합성 현황</a> ·
  <a href="INVALID-EVIDENCE.md">기각된 근거</a> ·
  <a href="docs/ci/README.md">CI · 러너</a> ·
  <a href="rust/notes">설계 노트</a>
</p>

---

## 소개

**ORD LAB**은 워크래프트 III 커스텀 맵 《원피스랜덤디펜스 R 2.331[R]》(ORDR)에서 복원한 JASS 원문(`waves/ordr-2331-rules/unpack/war3map-recovered.j`, 3.1 MB)과 문서화된 워크래프트 III 엔진 동작 근거(`docs/engine-external-evidence.md`)를 바탕으로 구축한 **순수 Rust 동기 시뮬레이터이자 강화학습 실험실**입니다.

라운드 시계, 경제, 조합, 상점, 퀘스트, 스토리 보스, 전투, 공격 시 발동 스펠 등 모든 게임 규칙에 맵 원문 줄 번호 인용(`war3map-recovered.j:LINE`)을 부여하며, `or-ordr-core`가 동결된 골든 픽스처, 시나리오 테스트, 272개 내장 JASS VM 스펠 핸들러 핀을 기준으로 정합성을 감사합니다. 그 위에서 GPU 가속 신경망 정책/가치 강화학습 파이프라인(`or-ordr-mlp`, Burn + WGPU)이 숨겨진 내부 정보 누출 없이 **쉬움(Easy)**부터 **악몽(이세계, Nightmare Isekai)**까지 6단계 커리큘럼을 학습합니다.

---

## 주요 특징

| 항목 | 설명 |
|---|---|
| **100% 순수 안전 Rust 스택** | 시뮬레이터, 관측 인코더, 선형/BC 학습기, Burn/WGPU GPU 신경망 학습기, `.w3g` 리플레이 분석기, CLI까지 전부 Rust(`rustc 1.93.1`)로 구현되어 있습니다. `or-ordr-core`, `or-ordr-learn`, `or-ordr-mlp`는 모두 `#![forbid(unsafe_code)]`를 강제합니다. |
| **원문 인용 결정론적 시뮬레이터** | **272개** 내장 JASS VM 공격 스펠 핸들러 핀과 **65개** 감사 액션 패밀리(`Off` 및 `Isekai` 모드)를 갖추고 있으며, 동결된 골든 에피소드/액션 픽스처(`rust/oracle/*.json`), 인용 감사, 시나리오 테스트로 검증합니다. |
| **엄격한 시드 분리 및 평가 계약** | 홀드아웃 오염을 코드 수준에서 차단합니다. 학습 `2000..2599`, 확인 `2600..2799`, 체크 `2800..2999`, 모델 선택 `4000..4019`, 최종 홀드아웃 `3000..3019`(또는 100시드 `3000..3099`)로 구간을 분리하며, 짝지은 맥니마 검정(`compare-evals`)과 가치 예측 진단(`value-probe`)을 제공합니다. |
| **Burn/WGPU PPO + GRPO + SIL + Replay-DAgger** | `replay-probe`가 악몽(이세계) 클리어 `.w3g` 리플레이 15개에서 명령·조합·특성·스킬·이동 타임라인을 추출합니다. `or-ordr-mlp`는 `main` 기준 **1,142차원 v8**(`SCHEMA_VERSION = 30`) Policy/Value MLP(`1142 -> 512(LN) -> 256(LN) -> 1`)를 CPU 병렬 롤아웃 + GPU 업데이트, GAE(`λ=0.95`), Self-Imitation Learning(SIL), 선택적 GRPO(`--grpo-group`), Soft-Label Replay-DAgger로 학습합니다. |

---

## 아키텍처 및 저장소 구조

```text
rust/
├── crates/or-ordr-core/   ORDR 2.331 결정론적 시뮬레이터, 맵 로더(w3u/w3a/wts/w3e/wpm),
│                          내장 JASS VM(272 스펠 핸들러), 65개 액션 패밀리 인용 감사
├── crates/or-ordr-learn/  관측/행동 스키마(main 기준 1,142차원 v8, 접두사 업그레이더 포함),
│                          합법 행동 마스크, LoopWatch 가드, 선형 CEM/REINFORCE, 리플레이 BC, 커리큘럼 계약
├── crates/or-ordr-mlp/    Burn/WGPU Policy & Value MLP (1142 -> 512(LN) -> 256(LN) -> 1),
│                          CPU 롤아웃 중첩 + GPU PPO/GRPO, GAE, SIL 엘리트 버퍼, Replay-DAgger
├── crates/or-ordr-cli/    통합 CLI: audit, golden-*, play, train, eval, train-bc, train-mlp,
│                          eval-mlp, value-probe, compare-evals, replay-timeline, status
├── crates/replay-probe/   워크래프트 III .w3g 리플레이 선택·주문·커맨드카드 타임라인 추출기
├── oracle/                동결된 골든 에피소드 및 액션 픽스처(JSON)
└── notes/                 아키텍처·스펠 레이어·관측 피처·강화학습 설계 노트

checkpoints/               재현 가능한 연속 학습용 기준 MLP 체크포인트 (easy-off, normal-off)
waves/ordr-2331-rules/     복원된 맵 데이터(unpack/) 및 규칙 노트
replays/                   악몽(이세계) 클리어 .w3g 리플레이 코퍼스 15개
docs/                      엔진 외부 근거, 정직한 평가 설계, CI 러너 안내
.github/workflows/         GitHub Actions CI(ubuntu-latest) 및 수동 실행 학습 워크플로
```

| 크레이트 | 역할 |
|---|---|
| `or-ordr-core` | 맵 로더(`w3u`/`w3a`/`wts`/`w3e`/`wpm`), 내장 JASS VM, 공유 난수 스트림, 경제·조합·상점·퀘스트·스토리·전투·스펠 규칙, 인용 감사 |
| `or-ordr-learn` | 1,142차원 v8 관측 인코더(`SCHEMA_VERSION = 30`), 합법 행동 카탈로그, `LoopWatch` 가드, 선형 CEM/REINFORCE, 리플레이 BC, 시드·커리큘럼 계약 |
| `or-ordr-mlp` | Burn/WGPU Policy/Value MLP(`1142 -> 512(LN) -> 256(LN) -> 1`), 병렬 CPU 롤아웃 + GPU PPO/GRPO, GAE, SIL 엘리트 버퍼, Soft-Label Replay-DAgger |
| `or-ordr-cli` | 감사, 골든 검증, 직접 플레이, 학습, 평가, 통계 비교를 묶는 실행 진입점 |
| `replay-probe` | `.w3g` 리플레이 선택 스트림, 주문, 커맨드카드 입력 타임라인 파서 |

---

## 6단계 커리큘럼 및 연구 현황

정책은 미관측 홀드아웃 시드(`3000..3099`)의 유닛카운트 0(무누수) 클리어율 기준을 통과해야만 다음 단계로 순서대로 승급합니다.

```text
쉬움(off) -> 보통(off) -> 어려움(off) -> 지옥(isekai) -> 신(isekai) -> 악몽(isekai)
  90% 이상     90% 이상      90% 이상       90% 이상        90% 이상       99% 이상
```

- **현재 `main` 브랜치**: v8(1,142차원) 시뮬레이터 전체, 65개 감사 액션 패밀리, 272개 JASS VM 스펠 핸들러, 학습·확인·체크·홀드아웃 분리 평가 파이프라인(`compare-evals`, `value-probe`), GPU PPO/GRPO/SIL/Replay-DAgger 학습기, 기준 체크포인트(`checkpoints/easy-off-v6.json`, `checkpoints/normal-off-v6.json`).
- **진행 중인 차세대 연구 트랙(병합 예정)**: v12(1,248차원) 관측 스키마, Dr. GRPO + 커스텀 WGPU 컴퓨트 커널, 무손실 10.6배 전투 롤아웃 가속, 워크래프트 III 실시간 연동 및 [랜디픽(RandyPick)](https://randypick.com) 다중 난이도 신경망 코치 내보내기, 100시드 홀드아웃(`3000..3099`, `argmax`, 스펠 오류 0건) 전 6단계 커리큘럼 통과(`쉬움 100%`, `보통 98%`, `어려움 100%`, `지옥 이세계 99%`, `신 이세계 99%`, `악몽 이세계 99%`).

---

## 시작하기

**Rust 1.93.1**이 필요합니다(`rust/rust-toolchain.toml`에 고정).

```sh
cd rust

# 1. 워크스페이스 전체 빌드 및 테스트 실행
cargo build --workspace
cargo test --workspace

# 2. 맵 원문 인용 및 골든 에피소드·액션 정합성 재검증
cargo run --release -p or-ordr-cli -- audit
cargo run --release -p or-ordr-cli -- golden-episodes
cargo run --release -p or-ordr-cli -- golden-actions

# 3. GPU MLP 연속 학습 (PPO + GAE + SIL + 확인/체크 시드 구간)
cargo run --release -p or-ordr-cli -- train-mlp \
  --difficulty easy --mode off \
  --init ../checkpoints/easy-off-v6.json \
  --seed-start 2000 --episodes 64 --episodes-per-update 16 --updates 20 \
  --max-steps 6000 --lr 0.00003 --gae-lambda 0.95 --sil-top-k 16 --sil-steps 4 \
  --device auto --confirm-seed-start 2600 --confirm-seeds 200 \
  --out train-mlp-easy.json

# 4. MLP 체크포인트 평가 — 모델 선택 구간(4000..) 또는 홀드아웃 구간(3000..)
cargo run --release -p or-ordr-cli -- eval-mlp \
  --difficulty easy --mode off --policy ../checkpoints/easy-off-v6.json \
  --seed-start 4000 --episodes 20 --max-steps 6000 --selection argmax --device auto \
  --out eval-mlp-easy.jsonl

# 5. 두 평가 로그의 통계적 비교 (짝지은 맥니마 검정 + 95% 신뢰구간)
cargo run --release -p or-ordr-cli -- compare-evals \
  --a eval-a.jsonl --b eval-b.jsonl

# 6. 정책과 동일한 관측 공간에서 사람이 직접 플레이
cargo run --release -p or-ordr-cli -- play
```

전체 옵션과 세부 플래그는 `cargo run -p or-ordr-cli -- --help` 및 `cargo run -p or-ordr-cli -- train-mlp --help`에서 확인할 수 있습니다.

### 시드 분리 계약

| 구간 | 시드 범위 | 용도 |
|---|---|---|
| 학습(Train) | `2000..2599` | 롤아웃 수집 및 그래디언트 업데이트 |
| 확인(Confirm) | `2600..2799` | 학습 종료 후 편향 없는 확인 평가 |
| 체크(Check) | `2800..2999` | 학습 중 최고 체크포인트 선별 |
| 모델 선택(Selection) | `4000..4019` | 실행 간 모델 비교·선정 |
| 최종 홀드아웃(Holdout) | `3000..3019` / `3000..3099` | 최종 커리큘럼 승급 판정 (20시드 / 100시드) |

과거 오염 구간(`0..300`, `500..700`, `10000..10300`)은 계약 검증 단계에서 자동 거부됩니다.

---

## CI 및 워크플로

| 워크플로 | 트리거 | 러너 | 역할 |
|---|---|---|---|
| [`.github/workflows/ci.yml`](.github/workflows/ci.yml) | `push`, `pull_request` | `ubuntu-latest` | `cargo test --workspace --locked --no-fail-fast` 실행 |
| [`.github/workflows/fast-test.yml`](.github/workflows/fast-test.yml) | `workflow_dispatch` | Self-hosted Windows | 지정 크레이트 증분 테스트 실행 |
| [`.github/workflows/train.yml`](.github/workflows/train.yml) | `workflow_dispatch` | Self-hosted Windows (GPU) | `train`, `train-bc`, `train-mlp`, `train-bc-then-mlp` 실행 및 체크포인트·로그 회수 |

Self-hosted 러너 설치 및 등록 방법은 [`docs/ci/README.md`](docs/ci/README.md)에 정리되어 있습니다.

---

## 문서

- [`RULE_AUDIT.md`](RULE_AUDIT.md) — 맵 규칙 인용 감사 결과
- [`FIDELITY_STATUS.md`](FIDELITY_STATUS.md) — 모듈별 맵 정합성 현황
- [`INVALID-EVIDENCE.md`](INVALID-EVIDENCE.md) — 근거 부족으로 기각된 주장 목록
- [`docs/engine-external-evidence.md`](docs/engine-external-evidence.md) — 워크래프트 III 엔진 동작 외부 근거 모음
- [`docs/design/2026-11-23-honest-eval-pipeline.md`](docs/design/2026-11-23-honest-eval-pipeline.md) — 정직한 평가 및 통계 비교 파이프라인 설계
- [`docs/ci/README.md`](docs/ci/README.md) — CI 워크플로 및 Windows self-hosted 러너 가이드
- [`rust/notes/`](rust/notes) — 심층 설계 노트 (FOUNDATION, SPELL_LAYER, OBSERVATION_FEATURES, PPO_SIGNAL)

---

<p align="center">
  <sub>제작: <a href="https://randypick.com">랜디픽 스튜디오(RandyPick Studio)</a> · 코드 라이선스: MIT OR Apache-2.0 (<code>rust/Cargo.toml</code> 참고) · 맵 원작 콘텐츠의 권리는 원저작자에게 있습니다.</sub>
</p>
