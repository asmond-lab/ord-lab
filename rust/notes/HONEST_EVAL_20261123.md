# HONEST_EVAL_20261123 — 설계 문서 2026-11-23-honest-eval-pipeline.md 실행 기록

작업 브랜치: `feat/honest-eval-pipeline` (base: `origin/main`)

## 진행 상황 (완료 및 검증 내역)
- [x] **1. 정직한 측정**: `check` 기본값 `2800/200/5`, 학습 시드에서 `check`/`confirm` 구간 자동 제외 및 로그 출력, `confirm` `2600/200` `score_argmax_band` 재측정, Wilson 95% 신뢰구간, 3-SE 2비율 붕괴 검정
- [x] **2. 탐색 왜곡 제거**: `prefix-fork` / `greedy-contrast` / `RFT` / `hard_rescues` / GRPO 첫 슬롯 고정 제거 (`SIL`, `GRPO`, `flat_defeat_on_win` 유지)
- [x] **3. 가치 설명력 측정 및 개선**:
  - `value_explained` (`#[serde(default)]`, 에피소드 길이 가중 `1 / T_episode` 기반 `explained_variance`) 및 `value_ev=` 출력
  - `--value-lr` 및 `--value-warmup-updates` 신설 (정책/가치 망 무공유 구조를 활용해 `EngineUniforms`/WGSL/`gpu_train`/`fast_train`/`ppo`에서 정책 `lr`과 가치 `val_lr`, `adam_t_pol`/`adam_t_val` 분리)
- [x] **4. `--overlap-rollouts` 단일 풀 GPU 상주 파이프라인**:
  - `ArenaCaps::max_samples`를 `131_072` -> `262_144`로 확장하여 192판 업데이트(~131k 결정)도 VRAM 상주 경로(`run_ppo_resident_epoch`)에 유지
  - `runs` 집계 및 `elite_buffer.consider`를 `prepare_ppo_update` 직전에 마치고 `drop(runs)` 실행, `gpu_resident`일 때 `usable.clear()`/`shrink_to_fit()` 선해제 후 단일 `pool`로만 다음 업데이트 프리패치 실행 (보조 `prefetch_pool` 제거)
  - 선택 평가(`score_argmax_band`) 직전 진행 중인 프리패치 `join()` 완료 보장, 치명적 롤백(3-SE 붕괴) 시 프리패치 폐기
- [x] **5. 평가 비교 도구**: `compare-evals` (정확 McNemar + 짝지은 차이 95% 신뢰구간)
- [x] **9. 관측 감사**: `value-probe` 및 `scripts/value_probe_analysis.py` 분석 완료, 신규 피처 채택 0건 (`FEATURE_WIDTH=1114`, `PINNED_FEATURE_FINGERPRINT`, `OBSERVATION_FEATURES` 불변)
- [x] **10. 코드 모듈화 및 품질 정리**:
  - `ppo.rs` 분할 완료 (`ppo/{mod,config,report,rollout,selection,sil,update,advantage,tests}.rs`)
  - `ppo/tests.rs` 내 모듈별 단위 테스트를 `rollout.rs`, `advantage.rs`, `sil.rs`, `update.rs`, `selection.rs`, `report.rs`로 이관 (`ppo/tests.rs`는 통합 테스트 중심으로 축소; `ppo/*.rs` 전 파일 `<= 1,045`줄)
  - `or-ordr-mlp` 및 `or-ordr-cli` 전 타깃 `clippy` 경고 0건 정리, 미사용 `TrainerEngine::step_sil` 제거
  - `docs/design/value_probe_analysis.py` -> `scripts/value_probe_analysis.py` 이동

## 설계 대비 조정 사항
- 치명적 붕괴 테스트(`a_catastrophic_drop_takes_three_pooled_standard_errors`)는 기존 테스트명을 유지하고 설계 문서 수치로 검증하도록 갱신
- 롤백 시 이전(붕괴) 가중치로 프리패치된 롤아웃은 폐기하고 복원된 가중치로 다음 업데이트를 새로 수집
- `--overlap-rollouts`는 초기 보조 스레드 풀(`prefetch_pool`) 구현에서 힙/스레드 경합 및 131k 표본 상한 초과로 인한 CPU fallback 병목이 확인되어, `ArenaCaps::max_samples = 262_144` 확장 + `runs`/`usable` 선해제 + `gpu_resident` 시 단일 `pool` 오버랩으로 정리
- 신규 모듈/명령: `or-ordr-mlp/src/stats.rs` (Wilson/3-SE/McNemar), `or-ordr-mlp/src/probe.rs` (`value-probe`), `or-ordr-cli` `value-probe` 하위 명령, `scripts/value_probe_analysis.py`

## 9 관측 감사 (학습 없음: 결정적 플레이 + 별도 회귀 점검)
- `value-probe` (`scratch/p34/c01.json`, `hard`, `2600..2799`, argmax): 200판, clears `72/200` (`36.0%`, 95% `29.7-42.9%`), 비강제 결정 `102,488`개, `47.6s`
- `scripts/value_probe_analysis.py`: 원시 value EV가 낮고(`R01~R19` 구간 과대 추정 편향), 44개 상태 스칼라 + `V` 선형 보정 시 held-out 예측 설명력이 개선됨 → 별도 신규 피처 추가 없이 `--value-lr` + `--value-warmup-updates` 분리가 핵심 병목 해법임을 확인
- 후보별 중반 EV 증가(시드 2분할 held-out, 부트스트랩 95%): 유의하게 양수인 신규 후보 없음 (`ao`는 이미 인덱스 `1012`에 포함)
- 결론: 피처 스키마 채택 0건 (`FEATURE_WIDTH`/`PINNED_FEATURE_FINGERPRINT` 유지)

## 11 지표 기준선 (`c01`, 확인 구간 `2600..2799`, argmax, 비강제 결정 기준)
- 완전 클리어 `72/200` (`36.0%`, 95% `29.7-42.9%`), 생존(`won`) `108/200` (`54.0%`, `47.1-60.8%`), 평균 라운드 `61.05` (95% `60.21-61.88`)
- 진 판 92개: `ao_toggle` 평균 `0.77` (`-0.47~2.01`, 최대 `58`), 연구 평균 `37.3` (`35.1-39.5`)
- 생존·미클리어 36개: `ao` `0.06`, 연구 `38.3` / 클리어 72개: `ao` `0.07`, 연구 `38.0`
- 상위 조합 비중 대리값: 마지막 관측 `high_made` 합 `51` / `fusions_total` 합 `30,705` (`0.17%`); `open_e01A` 토큰 `199`회

## 최종 로컬 검증 (`RUSTFLAGS="-C target-cpu=native"`, `OR_ORDR_MAP_UNPACK=D:\ord-lab\waves\ordr-2331-rules\unpack`)
- `cargo clippy --no-deps -p or-ordr-mlp -p or-ordr-cli --all-targets -- -D warnings`: 에러 0 / 경고 0
- `cargo test --release --workspace`: **1,225 passed, 0 failed, 39 ignored**
  - `or-ordr-cli`: `15/0/0`
  - `or-ordr-core`: lib `476/0/37`, `berserk_spawn_pins` `4/0/0`, `citation_parity` `4/0/0`, `scenarios` `319/0/0`
  - `or-ordr-learn`: lib `210/0/0`, `bc_ability_corpus` `1/0/0`, `bc_contract` `11/0/0`, `bc_unit_orders_corpus` `1/0/0`, `eval_contract` `28/0/0`, `learning_contract` `14/0/1`, `story_observation` `3/0/0`
  - `or-ordr-mlp`: lib `106/0/1` (`gate1_stress_10_updates_450_actions_zero_oom_flat_vram` ignored), `bridge` `2/0/0`
  - `replay-probe`: lib `25/0/0`, `selection_corpus` `6/0/0`
- `cargo build --release -p or-ordr-cli` 후 골든 검증:
  - `golden-episodes`: 5/5 (`seed 500..504`) 일치
  - `golden-actions`: 13 에피소드 `1,091/1,091` 스텝 일치

## 유휴 GPU 진단 벤치마크 (`NVIDIA GeForce RTX 3080 Ti [Vulkan]`, 시작 전 GPU 사용률 3%, `seed-bands 2000..2500`, `init scratch/p34/c01.json`)
- **벤치마크 A (`3`업데이트 × `192`판, `--lr 1e-5`, `--epochs 2`, `--minibatch 256`, `--threads 32`)**:
  - `overlap OFF` (`bench_overlap_off.json`): 총 `189.97s` (업데이트별 `rollout_s`: `43.19 / 31.90 / 36.22`, `train_s`: `24.61 / 24.94 / 27.72`, `elapsed_s`: `67.80 / 56.84 / 63.94`)
  - `overlap ON` (`bench_overlap_on.json`, 수정 전 `476.66s` -> 수정 후): 총 **`154.93s`** (업데이트별 `rollout_s`: `48.61 / 15.11 / 13.38`, `train_s`: `25.45 / 26.04 / 25.50`, `elapsed_s`: `74.05 / 41.16 / 38.87`)
  - 3업데이트 전체 `-18.4%`, 정상 겹침 구간(업데이트 2~3) `rollout_s` `31.9~36.2s` -> `13.4~15.1s`로 단축되며 `train_s` 지연 없음
- **벤치마크 B (`--value-lr 0.0003 --value-warmup-updates 2 --overlap-rollouts`, `3`업데이트 × `128`판, `bench_val_warmup.json`)**:
  - 총 `90.08s`; 업데이트 1~2(가치 워밍업)에서 `policy_loss=0.0000`, `kl=0.0000`, `clipped=0.000`, `value_loss=0.0921/0.0930`, `value_ev=0.184/0.180`
  - 업데이트 3(정책 재개 + 가치 분리 학습)에서 `policy_loss=0.0004`, `kl=0.0003`, `value_loss=0.0809`, `value_ev=0.272`

## 본 학습 유보 항목 (소유자 승인 후 진행)
- `--value-lr` + `--value-warmup-updates` + `--overlap-rollouts` 조합의 본격 장기 `train-mlp` 실행 및 `2600..2799` / `3000..3019` 정식 평가는 소유자 승인 전까지 실행하지 않음
