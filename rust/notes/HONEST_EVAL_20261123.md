# HONEST_EVAL_20261123 — 설계 문서 2026-11-23-honest-eval-pipeline.md 실행 기록

작업 브랜치: feat/honest-eval-pipeline. 빌드 디렉터리: D:\ord-lab\rust\target-dev (target\release 미사용).
백업/MANIFEST: D:\ord-lab\scratch\backup_honest_eval_20261123\ (MANIFEST.tsv, state.json, git_status_start.txt)

## 진행 상황 (중단 대비, 수시 갱신)
- [x] 1 정직한 측정: check 2800/200/5 기본값, 학습 시드에서 자동 제외+출력, confirm 2600/200 재측정(score_argmax_band), Wilson 95%, 3-SE 2비율 붕괴 검정(문서 값으로 테스트)
- [x] 2 prefix-fork/greedy-contrast/RFT/hard_rescues/GRPO 첫 슬롯 고정 제거 (SIL, GRPO, flat_defeat_on_win 유지)
- [x] 3 value_explained (#[serde(default)]), value_ev= 출력
- [x] 4 --overlap-rollouts (std::thread::scope, 설계대로 공유 rayon 풀; 21:30 전용 풀 시도 후 원복 — 원인이 GPU 경합이었음)
- [x] 5 compare-evals (정확 McNemar + 짝지은 차이 95% 구간)
- [x] 6 검증: mlp lib 102/0/1, workspace 전부 통과(아래), golden-episodes 5/5, golden-actions 13/13; 실측은 아래(스모크 + 지시 전 full-size off 1회)
- [x] 9 관측 감사: 증거 수집·분석 완료, 채택 0건(아래)
- [x] 10 분할: ed0b579 순수 이동, c88546a 정리
- [ ] 커밋/푸시/PR
  - C0 0e5b1d2 기존 WIP 스냅숏(편집 전 내용, 설계 문서 포함, data/ 제외)
  - C1 72c4a45 설계 1~5 + 9 도구(probe.rs, value-probe, value_probe_analysis.py), .gitignore(/rust/target-dev/, /data/)
  - 10 순수 이동: ppo.rs → ppo/{mod,config,report,rollout,selection,sil,update,advantage,tests}.rs (원본은 scratch\archive_honest_eval_split\ppo.rs)
    줄 다중집합 비교: 원본에만 있는 줄 = `mod tests {`, `}` 각 1개; 새 파일에만 있는 줄 = 모듈 선언/재내보내기/`use super::*` 머리말뿐 (pub(super) 가시성 추가 제외)
    rustfmt 적용, mlp lib 101/0/1
    동등성: 이전 exe = scratch\honest_eval_checks\cli_c1.exe (C1, --target x86_64-pc-windows-msvc 빌드; target-dev\release exe는 PID 41556이 잠금)
    before1/before2: eval jsonl 동일(02F71F85…), train json은 created_unix_s 외 동일 → 결정적

## 실측 (seed 2000..2500 학습, init scratch\p34\c01.json, GPU, 192판/업데이트, 5업데이트)
overlap OFF: 업데이트당 rollout 36.2~42.6s, train 31.0~34.1s, elapsed 69.4~75.2s, 총 wall 885.7s
  KL 0.0004~0.0005, 학습 승률 101,90,99,92,89 /192, value_ev 0.147,0.115,0.128,0.121,0.157
  selection 0: 80/200 (40.0%, 95% 33.5-46.9%); selection 5: 76/200 (38.0%, 31.6-44.9%) → 붕괴 아님, 개선 아님 → update 0 방출
  confirm(2600..2799): 72/200 (36.0%, 95% 29.7-42.9%) wins 108 mean_rounds 61.0  (p34 eval-mlp 72/200과 일치)
overlap ON (공유 풀, 수정 전, PID 41556): update1 rollout 39.2 train 63.8; update2 train 551.2s (rollout 0.00)
  → 교착 아님. 21:35 확인: GPU 사용률 100%, 그중 3D 엔진 75%를 RustClient.exe(PID 38112, 20:20 시작, 사용자 게임)가 사용 → GPU 학습 단계가 게임과 경합해 느려짐. 코드 수정은 원복(설계대로 공유 풀).
  소규모 재현(32판×3업데이트, hard, --overlap-rollouts): CPU/GPU 모두 정상 종료.

## 편차(설계와 다른 점)와 이유
- 붕괴 테스트 이름은 유지, 내용만 문서 값으로 교체.
- 롤백 시 프리패치된 롤아웃은 버림(붕괴 가중치로 둔 판이므로).
- 프리패치는 공유 풀이 아닌 전용 풀(3/4 스레드) 사용 — 위 측정 근거.
- 새 모듈: or-ordr-mlp/src/stats.rs (Wilson/3SE/McNemar), probe.rs (value-probe), CLI value-probe 하위 명령, docs/design/value_probe_analysis.py
- scratch\run_p34_honest.ps1 은 --contrast-attempts 를 쓰므로 새 빌드에서는 깨짐(target\release 쓰는 동안은 무관).


## 21:49 사용자 지시: 학습 금지 → 21:49 추가: 아주 가벼운 스모크만 허용(합계 15~20분 이내)
- 지시 이전(21:41~21:47)에 이미 돌린 소규모 학습: 동등성 확인용 CPU train-mlp 3업데이트×16판 3회(before1/before2/after1, 각 약 36s), 21:21~21:25 overlap 재현 32판×3업데이트 CPU/GPU 2회. 모두 스모크 규모.
- PID 41556(내 realcheck의 overlap_on, 192판×5업데이트)은 21:09 시작 → 자연 종료를 기다림(종료시키지 않음).

## 9 관측 감사 (학습 없음: 결정적 플레이 + 작은 별도 예측기)
- value-probe c01.json, hard, 2600..2799 argmax: 200판, clears 72/200 (36.0%, 95% 29.7-42.9%), 비강제 결정 102,488개, 47.6s
- value_probe_analysis.py: 원시 value EV 전체 -0.028, 중반(R20~50) 0.050; 보정 후 전체 0.080, 중반 0.154
- |R-V| 상위/하위 5분위(각 9,227행) 표준화 평균차 상위: army_depth_max -0.21, ifct_lv -0.21, wood_stock -0.17, wood +0.15, army_distinct -0.15, ao -0.14, berries +0.14 (모두 |SMD|<0.25: 작음)
- 후보별 중반 EV 증가(시드 2분할 held-out, 부트스트랩 95%): 가장 큰 것 wood_stock +0.010 [-0.0004, 0.029], army_depth_max +0.003 [-0.004, 0.012], ao +0.0007 [-0.0007, 0.0024], rounds_to_next_boss +0.0007 [-0.0008, 0.0023], log_power_x_boss_soon -0.004 [-0.022, 0.015]; 유의하게 양수인 후보 없음 (gold/high_stock/upgrades_sum은 유의하게 음수)
- 결론: 채택 0건. FEATURE_WIDTH/PINNED_FEATURE_FINGERPRINT/OBSERVATION_FEATURES 변경 없음. ao는 이미 피처(인덱스 1012).
- 9-5의 A/B(5번 compare-evals로 확인하는 학습 비교)는 학습이 필요하므로 미실행.

## 11 지표 (c01, 확인 구간 2600..2799, argmax, 비강제 결정 기준)
- 완전 클리어 72/200 (36.0%, 95% 29.7-42.9%), 생존(won) 108/200 (54.0%, 47.1-60.8%), 평균 라운드 61.05 (95% 60.21-61.88)
- 진 판 92개: ao_toggle 평균 0.77 (95% -0.47~2.01, 최대 58 — 한 판에 몰림), 연구 평균 37.3 (35.1-39.5)
- 생존·미클리어 36개: ao 0.06, 연구 38.3 / 클리어 72개: ao 0.07, 연구 38.0
- 상위 조합 비중 대리값: 마지막 관측 high_made 합 51 / fusions_total 합 30,705 = 0.17%; open_e01A(초월 위습) 토큰 199회
- 주의: 강제 결정(guard)은 probe에서 빠지므로 문서의 70~90회/120~130회와 직접 비교 불가

## 6 검증 결과 (21:58, --target x86_64-pc-windows-msvc 로 target-dev 아래 빌드; target-dev\release exe는 PID 41556이 잠금)
cargo test --release --workspace: cli 15/0/0, core lib 476/0/37, berserk 4, citation 4, scenarios 319, learn 210, bc_ability 1, bc_contract 11, bc_unit_orders 1, eval_contract 28, learning_contract 14/0/1, story_observation 3, mlp lib 102/0/1, bridge 2, replay_probe 25, selection_corpus 6; 경고 0
golden-episodes: 5/5 일치, golden-actions: 13 에피소드 1091/1091 일치

## 스모크 (성능 근거 아님) 22:00경, GPU(게임과 경합), 2업데이트×16판, check 2800..2819 / confirm 2600..2619 (각 20판)
off: wall 65.9s, update rollout_s 6.99/6.38, train_s 11.30/10.12, kl 0.0001/0.0001, 학습 승률 10/16, 10/16, value_ev 0.164/-0.022, confirm 6/20 (30.0%, 95% 14.5-51.9%)
on : wall 59.8s, update rollout_s 6.99/0.00(프리패치), train_s 10.03/10.78, kl 0.0001/0.0002, 학습 승률 10/16, 3/16, value_ev 0.164/0.098, confirm 8/20 (40.0%, 95% 21.9-61.3%)
→ 체크 구간 제외 출력, Wilson 구간, value_ev, confirm 줄 모두 출력, 충돌 없음. 20판 수치는 판단 근거 아님(설계 5).

## 학습이 필요해서 건너뛴 설계 단계 (사용자 지시 21:49 이후)
- 6-3 overlap 켬/끔 각 5업데이트 full-size 비교: off는 지시 전에 완료(위), on(PID 41556)은 지시 전 시작분이 자연 종료 중 — 게임(GPU 75~90%)과 경합해 속도 비교 무효. 깨끗한 GPU에서 재측정 필요.
- 9-3/9-5: 후보 피처를 넣은 정책 학습, compare-evals A/B(200판 확인 구간) — 채택 후보가 없어 대상도 없음.
- 11: 학습으로 지표가 줄어드는지/늘어나는지 추적 — 기준값만 측정(위 11 지표).
