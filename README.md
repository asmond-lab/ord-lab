<p align="center">
  <img src="assets/banner.png" width="100%" alt="ORD LAB — 원피스랜덤디펜스 R 2.331 시뮬레이터">
</p>

<h1 align="center">
  <img src="assets/logo.png" width="88" alt=""><br>
  ORD LAB
</h1>

<p align="center">
  <b>원피스랜덤디펜스 R 2.331</b>의 맵 원문을 그대로 옮긴 <b>순수 Rust 시뮬레이터</b>이자,<br>
  그 위에서 정책을 학습·평가·검증하는 실험실입니다.<br>
  <sub>A pure-Rust simulator for <b>One Piece Random Defense R 2.331</b>, and a learning lab built on top of it.</sub>
</p>

<p align="center">
  <img alt="Rust 1.93.1" src="https://img.shields.io/badge/rust-1.93.1-dea584?logo=rust&logoColor=white">
  <img alt="100% Rust" src="https://img.shields.io/badge/stack-100%25%20Rust-2ea44f">
  <img alt="Map ORDR 2.331" src="https://img.shields.io/badge/map-ORDR%202.331-6f42c1">
  <img alt="License" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue">
</p>

<p align="center">
  <a href="docs/ci/README.md">CI · 러너</a> ·
  <a href="RULE_AUDIT.md">규칙 감사</a> ·
  <a href="FIDELITY_STATUS.md">정합성 현황</a> ·
  <a href="INVALID-EVIDENCE.md">기각된 근거</a> ·
  <a href="rust/notes">설계 노트</a>
</p>

---

## 이게 뭔가요? · What this is

워크래프트 III 커스텀 맵 《원피스랜덤디펜스 R 2.331[R]》(ORDR)에서 추출한 JASS 원문
(`waves/ordr-2331-rules/unpack/war3map-recovered.j`, 3.1 MB)을 사양서로 삼아, 맵의 규칙과 엔진
동작을 **한 줄도 추측하지 않고** 그대로 옮긴 동기(synchronous) 시뮬레이터입니다. 라운드 진행,
경제, 조합, 상점, 웨이브, 전투, 스펠 레이어까지 모든 규칙이 맵 원문의 줄 번호를 인용하며,
`or-ordr-core`가 그 인용을 스스로 다시 대조합니다.

그 위의 `or-ordr-learn`은 시뮬레이터 내부를 들여다보지 않고 관측 → 합법 행동 → 결과(승/패)만
받는 학습기입니다. 보상 셰이핑도, 휴리스틱도, 관측 누출도 없습니다. Easy에서 Nightmare까지
6단계 커리큘럼을 통과해야 다음 난이도로 올라가고, 승급은 홀드아웃 시드의 실제 클리어율로만
판정합니다.

> ORD LAB is a synchronous simulator that reimplements the map's rules from its own JASS source,
> with every rule carrying a line citation into the recovered script. On top of it sits a learner
> that sees only observations, legal actions and the win/loss result: no reward shaping, no
> heuristics, no observation leakage, and a six-stage curriculum from Easy to Nightmare gated on
> holdout clear rate.

---

## 주요 특징 · Highlights

| | |
|---|---|
| **100% Pure Rust**<br>순수 Rust 스택 | 시뮬레이터·학습기·CLI·리플레이 분석기·CI까지 전부 Rust입니다. 초기 포팅에 쓰인 Python 오라클은 저장소에서 제거되었고, 남은 것은 그때 동결된 JSON 고정물(`rust/oracle/*.json`)뿐입니다. `or-ordr-core`와 `or-ordr-learn`은 `#![forbid(unsafe_code)]`입니다. |
| **Map-Cited Rules**<br>원문 인용 규칙 | 규칙마다 `war3map-recovered.j:LINE`, 엔진 동작마다 `docs/engine-external-evidence.md`의 인용을 답니다. `or-ordr-cli audit`이 인용문을 원문과 다시 대조하고, 한 줄이라도 어긋나면 non-zero로 종료합니다. |
| **Replay + RL Pipeline**<br>리플레이·RL 파이프라인 | `replay-probe`가 실제 악몽 클리어 리플레이(`replays/`)의 주문 로그를 집계하고, `or-ordr-learn::replay_prior`가 그 빈도를 정책의 편향으로 옮깁니다. 학습 자체는 고정 폭 특징 스키마 위에서 CEM(기본) 또는 REINFORCE로 돌고, 보상은 오직 승/패입니다. |
| **Self-Hosted CI**<br>셀프호스팅 CI | `docs/ci/`의 순수 Rust 워크플로를 Windows PC의 self-hosted runner에 연결하면, `cargo test --workspace`와 학습 실행을 그 PC에서 돌리고 체크포인트·로그를 아티팩트로 회수합니다. |

---

## 저장소 구조 · Layout

```
rust/
├── crates/or-ordr-core/   시뮬레이터 — JASS 정수·RNG 의미론, 맵 규칙, 인용, 환경
├── crates/or-ordr-learn/  학습기 — 선형 소프트맥스 정책, CEM·REINFORCE, 6단계 커리큘럼
├── crates/or-ordr-cli/    CLI — audit, train, eval, episode, play, status, diff …
├── crates/replay-probe/   .w3g 리플레이 주문 집계기 (w3grs)
├── oracle/                동결된 golden fixture (JSON) — 정합성 기준
└── notes/                 설계·정합성 노트 (FOUNDATION, SPELL_LAYER, 범위 갭)

waves/ordr-2331-rules/     맵 원문 추출물(unpack/)과 규칙 노트
replays/                   클리어 리플레이 표본
docs/ci/                   CI 워크플로와 self-hosted runner 안내
```

| 크레이트 | 역할 |
|---|---|
| `or-ordr-core` | 맵 로더(w3u·w3a·wts·w3e…), JASS VM, 공유 OI 스트림, 라운드·경제·조합·상점·스펠 규칙, 인용 감사 |
| `or-ordr-learn` | 관측 인코더, 합법 행동 카탈로그, 선형 소프트맥스 정책, CEM, REINFORCE, 커리큘럼·평가 계약 |
| `or-ordr-cli` | 위 둘을 묶는 실행 진입점. `train`·`eval`·`audit`·`play` 등 |
| `replay-probe` | 리플레이 주문 빈도 집계 — 전략이 아니라 측정 도구 |

---

## 시작하기 · Quick start

Rust 1.93.1 이상이 필요합니다(`rust/rust-toolchain.toml`에 고정).

```sh
cd rust

# 빌드 · 전체 테스트 (계약·커리큘럼 게이트·인용 검사·스펠 핀 포함)
cargo build --workspace
cargo test --workspace

# 맵 원문 인용 재검증
cargo run -p or-ordr-cli -- audit

# 학습 (CEM이 기본: 0 정책에서도 배울 수 있는 알고리즘)
cargo run --release -p or-ordr-cli -- train \
  --difficulty easy --algorithm cem --episodes 20 --generations 30 \
  --out train-easy.json

# 평가 — 모델 선택 밴드(4000..4019)에서 argmax 행동으로 측정
cargo run --release -p or-ordr-cli -- eval \
  --difficulty easy --policy train-easy.json --seed-start 4000 --selection argmax \
  --out eval-easy.jsonl

# 사람이 직접 플레이하며 정책과 같은 관측을 본다
cargo run --release -p or-ordr-cli -- play
```

`--algorithm reinforce`도 있지만, 0에서 시작하는 REINFORCE는 Easy 전패로 그래디언트가 0이 되므로
기본값은 `cem`입니다. 시드는 계약으로 나뉩니다: 학습 `2000..2999`, 모델 선택 `4000..4019`,
최종 홀드아웃 `3000..3019`(승급 판정 때 한 번만). `0..300`, `500..700`, `10000..10300`은 오염된
구간이라 거부됩니다. 자세한 플래그는 `cargo run -p or-ordr-cli -- train --help`를 보세요.

---

## CI · Self-hosted runner

워크플로는 `.github/workflows/`가 아니라 **`docs/ci/`** 에 있습니다. GitHub App 토큰에
`workflows` 권한이 없어 워크플로 파일을 직접 커밋할 수 없기 때문입니다. 두 가지가 있습니다.

| 파일 | 실행 위치 | 하는 일 |
|---|---|---|
| `docs/ci/github-actions-ci.yml` | GitHub 호스팅 `ubuntu-latest` | `cargo test --workspace --locked --no-fail-fast` |
| `docs/ci/github-actions-train.yml` | 직접 등록한 **Windows self-hosted runner** | 테스트 후 `train`을 `workflow_dispatch` 입력값으로 실행하고 체크포인트·로그를 아티팩트로 업로드 |

설치·등록 방법(PowerShell 명령 포함)은 **[`docs/ci/README.md`](docs/ci/README.md)** 에 그대로
따라 할 수 있게 정리되어 있습니다.

---

## 문서 · Documentation

- [`docs/ci/README.md`](docs/ci/README.md) — CI 워크플로와 self-hosted runner 설치·등록
- [`RULE_AUDIT.md`](RULE_AUDIT.md) — 규칙 감사 결과
- [`FIDELITY_STATUS.md`](FIDELITY_STATUS.md) — 맵 대비 정합성 현황(모듈별)
- [`INVALID-EVIDENCE.md`](INVALID-EVIDENCE.md) — 근거가 부족해 **기각한** 주장 목록
- [`rust/notes/`](rust/notes) — FOUNDATION·SPELL_LAYER·범위 갭 노트
- [`waves/ordr-2331-rules/`](waves/ordr-2331-rules) — 맵 추출물과 규칙 노트(경제·난이도·유닛·오브젝트)

---

<p align="center">
  <sub>Code: MIT OR Apache-2.0 (see <code>rust/Cargo.toml</code>) · Map content belongs to its authors.</sub>
</p>
