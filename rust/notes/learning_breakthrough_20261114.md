# 학습 돌파 기록 — easy 100/100 (2026-11-13/14)

측정값만 적는다. 재현 명령과 출력은 그대로 붙인다.

## easy 판정: 요건(3) 첫 단계 통과

```
or-ordr-cli.exe eval --difficulty easy --episodes 100 --policy notes/ck_easy_v4.json \
  --selection argmax --max-steps 12000 --threads 20 --out notes/ev_easy_v4.json
```
```
wrote 101 records to notes/ev_easy_v4.json
쉬움: clear rate 100/100 = 1.0000 (threshold 0.90, backend ordr, profile requested autonomous / ran autonomous)
```
로그 재집계 (kind=episode):
```
n=100 win=100 ucz=100 rate=1.0000
line max=0 maxR=41 army=28.9 steps=355.5
```
`unit_count_zero` = `win && line_count == 0` (맵 `:56387`/`:62332`, `qp[O9o]==0` 게이트).

## 돌파를 만든 변경 3건

1. `headroom = (1.0 - over).clamp(0.0,1.0)` — 기존 `(2.0 - over)`는 `over<=1`에서 항상 1.0으로 포화되어
   빈 라인과 포화 라인을 동일 채점했다. easy는 전 판 `line=0`이라 회귀 없음.
2. `shaped_mean.min(1.0)` — 실측 크기 ~125가 `round_frac`(최대 10)을 압도해 라인 정리 대신 군단 성장을
   최적화하고 있었다. 상한을 걸어 선언된 가중치 순서를 복원.
3. `zero` 항 추가: `zero/count*10_000 + wins/count*1000 + round_frac*10 + shaped`.
   `over==0.0` ⇔ `line_count==0`. 클리어만으로는 후보 간 차이가 없어서 필요한 항.

## from-zero CEM은 원리적으로 정보가 0

- `--cem-sigma 3.0 --cem-population 24 --generations 40`: 40세대 전부 `best=0.0000`, sigma 상한 8.0까지 폭발.
- `ck_easy_v3.json` = 131 비영 가중치 전부 ~0.095 (순수 잡음).
- 그 정책 20판: 매 판 `rounds_reached=1, deaths=20, army_size=3, line_count=0, stalled=0/20`.
  반복 감지가 아니라 **1라운드 사망 한도 도달**이며, 모든 후보가 동일 종료 상태로 수렴 → 정렬 신호 없음.
  sigma 확대는 원리적으로 무효.

## 출발점을 주면 즉시 학습한다

```
train --difficulty easy --algorithm cem --shaping --episodes 15 --generations 20 --threads 20 \
  --cem-sigma 0.5 --cem-population 16 --init-policy notes/ck_probe_encoded.json --out notes/ck_easy_v4.json
```
```
generation 0:  best=11011.0000 mean=8258.8537 elite=11011.0000 sigma=0.5000
generation 10: best=11011.0000 mean=11011.0000 elite=11011.0000 sigma=0.3086
generation 19: best=11011.0000 mean=11011.0000 elite=11011.0000 sigma=0.4101
```
`best=11011` = `zero`(10000) + `wins`(1000) + 나머지 11. gen10·gen19에서 **mean까지 해에 도달** = 수렴.
sigma 0.5→0.31~0.41로 안정. 즉 반복 감지·1라운드 사망을 피하는 행동 순서가 있는 벡터에서 시작하면
CEM이 즉시 경사를 얻는다. 문제는 탐색이 아니라 **출발점**이었다.

## 커리큘럼 사다리: 구현됨, 배선 안 됨 (D62)

- `curriculum.rs`: 6단계 `Stage::LADDER` (Easy→Normal→Hard→Hell→God→Nightmare), `THRESHOLD = 0.90`,
  `unit_count_zero_map(qp)`, `require_stage_ready`, `run_curriculum`, gap 게이트 전부 존재.
- `grep -rn "run_curriculum|require_stage_ready" --include=*.rs crates/ | grep -v test` →
  비테스트 호출처가 **`curriculum.rs` 자기 자신뿐**. CLI `train`은 이 게이트를 부르지 않는다.
- `train`은 `--prior-log` + `--allow-unordered`로 순서를 *수동* 제출하는 방식만 제공.
  easy 통과 로그를 `--prior-log`로 제출해 normal을 시작하는 것이 현재 가능한 최선.

## normal의 벽 (규명됨, 미해결)

- `ck_probe_encoded`(easy 100/100)를 normal에 그대로: `0/100`, `wins=5`, `line=34.8`.
- `ck_norm3`: `win=0 ucz=0 maxR=50 line mean=35.5 (min 32, max 37) army=31.7 openedW=108.7`.
  **line이 32~37에 고정** = 정확히 한 웨이브(35마리)가 이월.
- easy vs normal: 융합 64 vs 77.8, 군단 29.8 vs 31.7, 위습 88.3 vs 108.7 — normal이 **더 많이** 한다.
  그런데 골드 5,344 vs **744**. 둘 다 `high_made=0`.
- 인과 사슬: 라운드는 시간 종료(`length = round_seconds(r)`, 일반 35초/보스 60초, `advance_to`가 `t >= length`)
  → 35초 내 처치 실패 → 적 이월 → **골드는 처치에서만** 25%(`episode.rs:5113` `randint(1,4)==3`)
  → 화력 투자 불가 → 다음 라운드도 실패. easy는 맵 원문의 -15% HP로 이 고리를 끊는다.

## 요건(1)(2) 검증 상태 — 통과

- `audit-rust-cites`: `failures: none` / `OK: 2368 citation(s) verified in 8 ms`.
  (초기 `failed 4` → `eval.rs`의 `:1953760`은 문자 오프셋을 줄 번호로 착각한 것, 맵은 86,736줄.
  실제 `:56387`, `:62332`. `env.rs` `"hv+1"`→`set hv[Ryo]=hv[Ryo]+1`, `"-1"`→`if not gyo then`,
  `audit.rs` `"ft[]"`→`set ft[0]=$41304a58`.)
- `cargo test --release -p or-ordr-core`: `284 passed; 0 failed; 0 ignored`.

## 맵 대조 (audit-map 서브에이전트, 전부 MATCH)

| 항목 | 맵 | 시뮬레이터 |
|---|---|---|
| 초기 군단 | `:36426` count 5 (`DUt` 루프 `:4734-4744`), `:36427` count 1 | `episode.rs:3494 for _ in 0..5`, `:3392` |
| 데스 크레딧 | `:57267 set wp[Aoo]=20` | `episode.rs:3353 = 20` |
| 라인 한도 | `:5007`/`:5019` `$64`=100, `:5034` 80, `:5060` 70, `:66194` 55, `:66197` 50 | `episode.rs:83-99` |
| 라운드1 스폰 | `:28078 Tk=35` × `:58316` 1/lane/tick | `episode.rs:1897 vec![wave; 35]` |

### 미구현 발견 (nightmare 이전 필수)

라운드 50 초과에서 맵은 `Xk==15 and gk<=4`일 때 라인당 최대 5기 광폭화 유닛을 추가 스폰한다
(`:52274-:52300`). 시뮬레이터의 `spawn_i` 루프(`episode.rs:4658-4676`)는 `spawns`만 순회하므로 이 경로가 없다.
라운드1·easy·normal에는 영향 없음. nightmare(66라운드)에는 영향.

## 함정

- `--init-policy`는 `run_cem`에서 스코프 밖 슬롯을 0.0으로 강제한다. 손 벡터 47개 중 31개가 스코프 밖이었으나
  `action:kind` 68개는 `structural`로 포함되어 행동 정체성은 보존된다.
- 실행 중 exe가 잠겨 `cargo build`가 `os error 5`로 실패한다. 인용 감사는 소스를 직접 읽어 빌드 없이 반영된다.
- `train`에는 `--sigma`가 없다. `--cem-sigma`다.
- js eval 커널은 직렬 큐다. `new Promise(setTimeout)`은 detach되어 뒤 셀을 막는다. `tool.monitor`로 기다려라.
