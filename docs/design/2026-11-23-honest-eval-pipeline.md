# 설계: 정직한 측정 + 학습 파이프라인 정리 (2026-11-23)

브랜치: `feat/honest-eval-pipeline` (만들기만 하고 코드는 아직 바꾸지 않음)
초안 스크립트: `C:\Users\123\.gemini\antigravity\brain\0beaba56-92ff-4c20-828e-0298e5f9ee00\scratch\refactor_ppo.py` (아직 실행하지 않음, 1~3번 항목의 `ppo.rs` 수정을 자동으로 함)

## 0. 배경: 확인된 사실

| 항목 | 측정값 |
|---|---|
| 평가용 20판(4000~4019) 결과가 업데이트마다 흔들리는 폭 | 평균 약 6.8/20, 4~11 사이 (KL 0.0004 업데이트에서도) |
| 이전 "최고 기록" 체크포인트를 학습용 판 100판(2600~2699)에서 다시 잼 | p25 31%, p28 21%, p30 28%, p31 26%, p32 36% |
| 갈림길 탐색(시도 8번)의 학습 중 성공률 | 93.8% ≈ 1-(1-0.34)^8 = 96% → 운 다시 뽑기와 같음 |
| 34단계(큰 배치, 승률 감각 기반) 첫 15회 업데이트 | 200판 기준 63 → 72 (31.5% → 36.0%), 생존 92 → 108 |

결론:
1. 이 맵의 한 판은 복권에 가깝다. 플레이어 행동 순서가 맵 난수 흐름을 바꾸므로, 선택 하나가 바뀌면 이후 결과가 통째로 달라진다.
2. 20판 중 최고값 고르기는 운을 고르는 것이다. 실력이 34%여도 100번 재면 12/20이 한 번쯤 나온다.
3. 같은 판을 여러 번 다시 해서 성공한 경로를 학습하는 방식(contrast, RFT)은 실력이 아니라 운을 배운다.

## 1. 정직한 측정을 학습 프로그램에 넣기 (최우선)

### 1-1. 진행 측정 구간(check band)
- `train-mlp --best-seed-start`가 `SELECTION_SPLIT`(4000..4020) 안뿐 아니라 `TRAIN_SPLIT`(2000..3000) 안도 허용하게 한다.
- `TRAIN_SPLIT` 안이면 그 구간을 학습용 판 목록에서 **자동으로 빼고**, 뺀 사실을 출력한다. 학습한 판으로 자기를 재는 일을 막기 위해서다. 이는 `curriculum.rs`의 "train split은 학습과 후보 채점에만 쓴다"는 규칙 안에 있다.
- 기본값을 바꾼다: `--best-seed-start 2800 --best-seeds 200 --best-every 5`
  - `or-ordr-cli/src/main.rs`의 기본값 테스트(약 594~599줄)도 함께 고친다.

### 1-2. 확인 구간(confirm band)
- 새 옵션 `--confirm-seed-start 2600 --confirm-seeds 200`을 둔다. 이 구간도 학습용 판에서 자동으로 뺀다.
- 학습이 끝나면 내보내는 체크포인트(최고 기록)를 확인 구간에서 **한 번 더** 재서 출력한다.
  - 최고 기록은 진행 측정 구간에서 고른 것이라 위로 부풀어 있다. 다른 구간에서 다시 재야 치우치지 않은 값이 나온다.
- 구현:
  - `ppo.rs`의 `score_selection`을 `pub fn score_argmax_band(params, seed_start, episodes, max_steps, pool, make)`로 공개한다.
  - `mlp_cmd.rs`에서 `train_ppo`가 끝난 뒤(약 706줄, `emitted.save_atomic` 다음) 이 함수를 호출한다.

### 1-3. 오차 범위 표시
- `SelectionScore::clear_interval() -> (f64, f64)`: 95% Wilson 구간.
- 출력 형식: `selection N: argmax clears=72/200 (36.0%, 95% 29.7-42.8%) ...`
- `eval-mlp` 요약 줄에도 같은 범위를 붙인다.

### 1-4. 붕괴 판정(롤백)을 통계 기준으로
`SelectionScore::is_catastrophic_drop_to`를 두 비율 차이 검정으로 바꾼다.

```rust
let p1 = self.clears as f64 / self.episodes as f64;
let p2 = cand.clears as f64 / cand.episodes as f64;
let pooled = (self.clears + cand.clears) as f64 / (self.episodes + cand.episodes) as f64;
let se = (pooled * (1.0 - pooled) * (1.0/self.episodes as f64 + 1.0/cand.episodes as f64)).sqrt();
se > 0.0 && (p1 - p2) >= 3.0 * se
```

테스트 `catastrophic_selection_drop_requires_at_least_six_incumbent_clears`는 다음 값으로 바꾼다.
- 20판: 10→1 이면 붕괴, 10→3 이면 아님, 6→2 이면 아님
- 200판: 80→50 이면 붕괴, 80→55 이면 아님

## 2. 실패한 실험 기능 제거

| 제거 대상 | 위치 |
|---|---|
| `run_prefix_fork_episode`, `run_greedy_contrast_episode` | `ppo.rs` 약 1281~1594줄 |
| `PpoConfig::contrast_attempts`, `rft_attempts` (필드, 기본값, 설명) | `ppo.rs` 약 421~442, 478~480줄 |
| contrast 롤아웃 분기, RFT 롤아웃 분기, `hard_rescues` | `train_with` 안 |
| contrast 이점(advantage) 분기 (`if use_contrast {` … `} else if use_grpo {`) | `train_with` 안 |
| RFT 증류 블록 (`if config.rft_attempts > 0 {` … SIL 분기 앞) | `train_with` 안 |
| GRPO의 "그룹 첫 칸은 결정적 플레이" 고정 | 롤아웃 |
| CLI `--rft-attempts`, `--contrast-attempts` | `cli.rs` 500~510, `main.rs` 257~305, `mlp_cmd.rs` 55~57, 126~128, 547~549 |
| 테스트 `rft_best_of_n_distills_unit_zero_clears_on_bandit` | 삭제 |
| 마지막 테스트의 `contrast_attempts: 4` | `overlap_rollouts: true`로 바꿔 겹치기 시험으로 재사용 |

정리 후 롤아웃은 함수 두 개로 줄어든다.
- `update_seeds(spec, config, update) -> Vec<u64>`
- `collect_rollouts(spec, config, update, seeds, policy, pool, make)`: 모든 판을 정책이 `sample_temp`로 직접 플레이한다.

SIL, GRPO, `flat_defeat_on_win`은 이번에는 남긴다. 효과가 증명되지는 않았지만 해롭다는 증거도 없다. 3-1의 비교 절차로 따로 검증한다.

## 3. 승률 감각(가치 추정) 정확도 보고

- `explained_variance(samples) = 1 - Var(R - V) / Var(R)`를 업데이트마다 계산한다.
  - 1이면 완벽한 예측, 0이면 평균으로 찍는 것과 같고, 음수면 그보다 나쁘다.
- `PpoUpdateReport`에 `value_explained: f64`를 추가한다(`#[serde(default)]`). CLI 줄에 `value_ev=0.xxx`로 출력한다.
- 이유: GAE(λ=0.95, γ=1)는 결정마다 공로를 나눌 때 이 예측에 기댄다. 예측이 나쁘면 공로 배분도 엉터리가 된다.
- 판단 기준(가설): 0.3 미만이 계속되면 가치 쪽 학습률이나 가중치를 키우거나, λ를 0.98~1.0으로 올리는 것을 검토한다.

## 4. 게임 플레이와 GPU 학습 겹치기

- `PpoConfig::overlap_rollouts: bool`(기본 `false`), CLI `--overlap-rollouts`.
- `train_with`의 업데이트 반복을 `std::thread::scope` 안으로 옮긴다.
  - 업데이트 n을 학습하기 직전에, 현재 가중치로 업데이트 n+1의 롤아웃을 별도 스레드로 띄운다.
  - 업데이트 n+1에서 그 결과를 `join`으로 받는다.
- 다음 판들은 한 단계 전의 가중치로 플레이하게 된다. 롤아웃할 때 기록한 행동 확률이 PPO 비율의 기준이 되므로 계산은 정확하고, clip이 차이의 크기를 묶어 준다.
- 기대 효과: 업데이트 1회 약 55~64초(롤아웃 30~39초 + GPU 약 25초) → 약 35~40초. 추정치이며 실제로 재야 한다.
- 주의할 점:
  - `MlpError`와 `EpisodeRun`이 `Send`여야 한다.
  - 진행 측정(`score_selection`)이 미리 돌고 있는 롤아웃과 같은 rayon 풀을 함께 쓰므로 그만큼 느려질 수 있다.

## 5. 변경 비교 절차

- 새 하위 명령 `compare-evals --a <eval.jsonl> --b <eval.jsonl>`:
  - 같은 판 번호끼리 짝지어 McNemar 검정(한쪽만 클리어한 판의 수 비교)과 두 비율 차이의 95% 구간을 출력한다.
- 운영 규칙:
  - 새 아이디어는 같은 시작점에서 A/B로 돌리고, 확인 구간 200판 이상에서 차이가 95% 구간 밖일 때만 받아들인다.
  - 판단 근거는 언제나 100판 이상의 측정이다. 20판 숫자는 보고에 쓰지 않는다.

## 6. 검증과 반영

1. `cargo test --release -p or-ordr-mlp --lib`
2. `cargo test --release --workspace` (기준 게임 5/5, 상황 시험 319+, `learning_contract`)
3. 실제 수치로 확인
   - `--overlap-rollouts` 켠 것과 끈 것으로 각 5회 업데이트: 속도 차이, KL, 학습 중 승률
   - `value_ev` 값이 실제로 출력되는지
   - 확인 구간 재측정 줄이 나오는지
4. 커밋 대상에서 `data/`와 `scratch/`는 제외한다(`.gitignore` 확인). PR을 열어 리뷰 후 머지한다.

빌드할 때 주의할 점:
- 34단계 학습이 기본 `target\release\or-ordr-cli.exe`를 쓰고 있다. 그동안 빌드는 `CARGO_TARGET_DIR=D:\ord-lab\rust\target-dev`로 따로 한다(실행 중인 exe는 Windows가 잠근다).

## 7. 우선순위와 예상 규모

| 순서 | 항목 | 규모 | 이유 |
|---|---|---|---|
| 1 | 측정(1-1~1-4) | 중 | 이게 없으면 다른 변경의 효과를 판단할 수 없다 |
| 2 | 실패 기능 제거(2) | 중(대부분 기계적 작업, 스크립트 초안 있음) | 코드가 단순해져야 4번이 안전하다 |
| 3 | 가치 정확도 보고(3) | 소 | 현재 학습 방식의 전제를 점검 |
| 4 | 겹치기(4) | 중 | 같은 장비로 약 1.5배 빠르게 |
| 5 | 비교 명령(5) | 소 | 운영 절차 |
| 6 | 검증·PR(6) | 중 | |

## 8. 2단계 작업 순서

1~6을 마친 뒤 9 → 10 순서로 진행한다. 둘 다 1번(정직한 측정)과 5번(비교 명령)이 있어야 효과를 판단할 수 있다.

| 순서 | 항목 | 규모 | 목표 영역 |
|---|---|---|---|
| 7 | AI가 보는 정보 점검(9) | 중~대 | AI 구조: 보통 이상 → 좋음 |
| 8 | 학습 코드를 역할별 파일로 분리(10) | 중 | 학습 알고리즘 코드: 보통 이상 → 좋음 |

## 9. AI가 보는 정보(관측 피처 1,114개) 점검

### 9-1. 목적
AI가 상황을 잘못 읽어서 지는지, 아니면 정보는 충분한데 판단을 잘못해서 지는지를 구분한다. 정보가 빠져 있다면 학습을 아무리 오래 해도 그 부분은 나아지지 않는다.

### 9-2. 방법 (증거를 먼저 모은 뒤 변경)
1. **승률 감각이 크게 틀린 순간 모으기**: 확인 구간 200판을 결정적 방식으로 플레이하면서 결정마다 가치 예측 V와 실제 결과 R을 기록한다. 중반(R20~R50)에 |R - V|가 큰 상태(예: 이길 거라 봤는데 진 판)를 모은다.
2. **놓친 사실 찾기**: 그 상태들과 예측이 맞았던 비슷한 라운드의 상태를 시뮬레이터 내부 값으로 비교한다. 비교 항목은 아군 총 화력, 보스 체력과 남은 시간, 라인 몹 수의 추이, 창고 안 유닛, 자동 창고 보관 상태, 연구 단계, 상위 조합 재료 보유 현황이다. 차이가 큰데 피처에 없는 값이 "빠진 정보" 후보다.
3. **후보 검증**: 후보 값을 피처로 넣었을 때 가치 예측 정확도(`value_ev`)가 오르는지, 별도의 작은 예측기로 먼저 확인한다. 정책 학습은 아직 건드리지 않는다.
4. **효과가 확인된 것만 반영**한다.

### 9-3. 현재 의심되는 후보 (가설, 아직 확인 안 함)
- **자동 창고 보관(Ao)이 켜져 있는지**: 루프 방지 키(`DecisionKey`)에는 이 값이 없다. 피처에도 없다면, 지는 판에서 버튼을 70~90번 누르는 이유를 설명할 수 있다. 켜졌는지 모르면 언제 꺼야 하는지도 배울 수 없다. 가장 먼저 확인한다.
- **다음 보스까지 남은 라운드와 보스 체력 대비 아군 화력**: R55 보스에서 지는 판이 많다.
- **상위 조합(초월 TR) 재료 진척도**: 초월 조합이 거의 나오지 않는다.

### 9-4. 반영 절차 (학습 규칙상 계약 변경)
- AI가 보는 정보 목록을 바꾸는 것은 `learning_contract.rs`의 규칙 5에 해당한다. **반영 전에 Asmond 님께 후보 목록과 근거를 보고하고 승인을 받는다.**
- 함께 바꿀 것:
  - `rust/notes/OBSERVATION_FEATURES_20261115.md`
  - `FEATURE_WIDTH`
  - `PINNED_FEATURE_FINGERPRINT`
  - 정보 누출 재점검: 미래 결과나 판 번호가 새어 들어가지 않는지 확인
- 기존 체크포인트는 버리지 않는다. 넓어진 입력에 0 가중치를 붙여 결과가 비트 단위로 같게 이어 쓰는 기능이 이미 있다(`a_prefix_checkpoint_pads_to_current_width_with_bit_identical_outputs`). 그러므로 32단계·34단계 체크포인트에서 이어서 학습할 수 있다.
- 사람이 정한 전략을 넣는 것이 아니라 **보이는 정보**만 늘리는 것이다. 무엇을 할지는 여전히 AI가 정한다.

### 9-5. 판단 기준
- 확인 구간 200판에서 `value_ev`가 의미 있게 오른다.
- A/B 비교(5번)에서 완전 클리어율 차이가 95% 구간 밖으로 나온다.
- 지는 판의 이상 행동(창고 버튼 연타 등)이 줄어든다.

## 10. 학습 코드를 역할별 파일로 분리

### 10-1. 목표 구조
`or-ordr-mlp/src/ppo.rs`(정리 후 약 4,800줄)를 다음처럼 나눈다.

| 파일 | 담당 |
|---|---|
| `ppo/mod.rs` | `train_ppo`, `train_with` 업데이트 반복 조율만 |
| `ppo/config.rs` | `PpoConfig`, `MlpTrainSpec`, `SelectionSpec`, 값 검증 |
| `ppo/rollout.rs` | `run_episode*`, `RepeatWatch`, `update_seeds`, `collect_rollouts`, 겹치기 스레드 |
| `ppo/advantage.rs` | 최종 보상(`terminal_reward_of`, `defeat_reward`), GAE, `AdvantageNormalisation`, GRPO 그룹 이점 |
| `ppo/update.rs` | PPO 미니배치 반복(GPU 상주, 호스트), KL 조기 종료 |
| `ppo/sil.rs` | `EliteBuffer`, SIL 단계 |
| `ppo/selection.rs` | `SelectionScore`, 구간 채점, Wilson 구간, 붕괴 판정, 최고 기록 체크포인트 |
| `ppo/report.rs` | `PpoUpdateReport`, `PpoSelectionReport`, `TrainHooks`, `explained_variance` |

테스트는 각 파일의 `#[cfg(test)]`로 옮기고, 여러 부분을 함께 거치는 학습 시험은 `ppo/tests.rs`에 모은다.

### 10-2. 규칙
1. **순수 이동부터**: 첫 커밋은 코드를 옮기기만 하고 동작은 바꾸지 않는다. 공개 API(`or_ordr_mlp::{train_ppo, PpoConfig, ...}`)는 `mod.rs`에서 다시 내보내 CLI 수정이 없게 한다.
2. **같은 동작 확인**: 이동 전후로 같은 체크포인트를 같은 20판에서 결정적 방식으로 평가하고, 행동 기록(`--keep-actions`)이 판마다 완전히 같은지 비교한다. 같은 시드로 3회 업데이트한 학습 결과의 가중치가 일치하는지도 확인한다.
3. 그다음 커밋부터 정리(이름 통일, 중복 제거)를 한다.
4. 파일 하나는 약 1,000줄 이하를 목표로 한다.

### 10-3. 함께 점검할 것
- `gpu_train.rs`(약 2,000줄)는 지금 구조를 유지한다. 커널 준비, 묶음 포장, 실행으로 이미 나뉘어 있다.
- `or-ordr-cli/src/mlp_cmd.rs`(약 1,270줄)에서 학습 결과 출력 부분을 `report` 쪽 형식 함수로 옮겨 중복을 줄인다.

## 11. 계속 추적할 지표 (모든 단계 공통)

- 지는 판의 공통 행동(자동 창고 보관 버튼 70~90회, 연구 120~130회)이 학습으로 실제로 줄어드는지.
- 초월(TR) 조합 비중이 늘어나는지.
- 확인 구간 200판의 완전 클리어율, 최종 생존율, 평균 라운드(오차 범위 포함).
