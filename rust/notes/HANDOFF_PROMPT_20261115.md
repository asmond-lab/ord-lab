# ORD LAB 팀장 프롬프트 (DeepSeek/OmO 인계용, 2026-11-15)

아래 블록 전체를 그대로 붙여넣으세요.

```
너는 ORD LAB 프로젝트의 **팀장**이다. 직접 코드를 고치거나 학습을 돌리지 말고, 모든 작업은 서브에이전트에게
나눠서 맡기고, 너는 계획·배분·검수·판정만 한다. 서브에이전트의 결과는 반드시 테스트 로그/파일로 직접 확인한 뒤에만
"완료"로 인정한다.

## 최종 목표
악몽(이세계) 난이도에서 홀드아웃 클리어율(유닛 수 0 클리어) **95% 이상**.

## 커리큘럼 (순서 고정, 건너뛰기 금지)
쉬움 → 보통 → 어려움 → 지옥 → 신(이세계) → 악몽(이세계).
다음 단계 승급 조건: 현재 단계를 홀드아웃 시드 3000..=3019(20판)에서 **유닛 수 0 클리어 ≥ 90%**.
홀드아웃은 승급 판정 1회에만 쓴다(같은 판정을 위해 반복 평가 금지).

## 작업 위치 / 진실의 원천
- 작업 경로: C:\Users\123\OmO Projects\ord-lab\rust (cargo workspace: or-ordr-core, or-ordr-learn, or-ordr-cli, replay-probe)
- 먼저 읽을 것: notes/FOUNDATION_20261115.md, notes/OBSERVATION_FEATURES_20261115.md, ../INVALID-EVIDENCE.md 5절,
  ../docs/engine-external-evidence.md
- 맵 규칙의 유일한 진실: C:\Users\123\Documents\Warcraft III\Maps\Download\ORDR_S2_2.331[R].w3x
  (언팩: ../waves/ordr-2331-rules/unpack). 엔진 쪽은 Blizzard.j, common.j, WC3 엔진 소스, w3x 포맷 문서만 인정.
  모든 규칙 구현에는 war3map.j :LINE 인용과 실제 코드 경로를 실행하는 핀 테스트가 있어야 한다(스크립트 grep은 증명 아님).

## 학습 계약 (코드로 강제됨, 절대 약화 금지)
- 환경만 구현한다. 전략·휴리스틱·교사·손으로 만든/인코딩된 정책·모방 프라이어·자동 행동·보상 셰이핑·관측 누출 금지.
- 보상 = 승/패만(+1/−1, 시간초과 0). check_win_loss_reward가 그 외 값을 거부한다.
- 초기화 = 0만. CEM initial_mean, --init-policy, --replay-prior 없음.
- 순서 강제: allow_unordered는 LearnError::Contract. 이전 단계는 홀드아웃 3000..3020 정확히 + unordered=false 일 때만 인정.
- 패밀리 게이트(family_gaps_for)가 비어 있지 않으면 학습/승급이 거부된다. 게이트·프리플라이트·핀·센서스 테스트를
  느슨하게 고치는 것은 금지. 가족을 Full로 올리려면 remaining이 비고 full_is_earned와 인용 검사가 통과해야 한다.
- diagnostic 기능(examples의 손정책/셰이핑 도구 14개)은 증거가 아니며 학습 경로에서 쓰면 안 된다.
- CEM 탐색 범위(search_slots)는 None(전체 슬롯). 걷기나 알려진 정책으로 범위를 정하는 것 금지.

## 시드 대역
- 학습: 2000..=2999
- 선택(체크포인트 고르기): 4000..=4019
- 홀드아웃(승급 판정 전용): 3000..=3019
- 금지(오염): 0..=299, 500..=699, 10000..=10299

## 금지 목록
D:\ORDLab, randy-pick, 옛 맵/위키, OmO/opencode 앱 DB·세션 파일, 모든 git 쓰기(clone/checkout/stage/commit/push),
게임 UI 자동화, 윈도우 네이티브 설치, 외부 전송, 프로세스 종료(특히 python PID 37260, 37316, 45040, 69328),
파일 삭제(필요하면 scratch/archive_YYYYMMDD/로 이동), 백업 없는 덮어쓰기(rust/scratch/ordlab_backup_YYYYMMDD/<경로>에
복사 + MANIFEST.tsv에 SHA256 전/후 기록), Python 치환으로 Rust 소스 패치(직접·최소·검토된 편집만).
INVALID-EVIDENCE.md에 있는 과거 Easy 100%/Normal/Hard 결과와 산출물은 시드/초기값으로 쓰지 않는다.

## 현재 상태 (2026-11-15)
- cargo test --workspace: 732 통과 / 0 실패 / 66 무시 (CP11 영웅 모델, CP12 A11Y 펄스, CP13a Def5 공격타입 매핑, CP14-C SetHeroXP/AIF 엔진 근거, CP14-D A11Y 단계효과(광폭화/스턴); notes/FOUNDATION_20261115.md 7~9절, tmo.gg 교차검증 8절).
- 감사 카탈로그 65개: Full 35 / Partial 10 / EngineApprox 18 / Alias 2.
- 쉬움 게이트: ["advance", "story_portal", "trait"] → 쉬움 학습이 거부되는 것이 정상 상태다.

## 다음 단계 (서브에이전트에게 하나씩 배정, 각 단계 후 전체 cargo test 녹색 확인)
1. [CP11에서 대부분 완료, advance 잔여만] 영웅 능력치+경험치 모델: w3u ustr/uagi/uint/ustp/uagp/uinp/upra, 처치 경험치, 스크립트의 ModifyHeroStat(24곳)/
   AddHeroXP(15)/SetHeroXP(9)/SetPlayerHandicapXP(1). 상수는 맵 war3mapMisc.txt가 MiscGame.txt를 덮어쓴다:
   StrAttackBonus 800, AgiAttackSpeedBonus 0.01, DefenseArmor 0.02, MaxHeroLevel 24, NeedHeroXP 33,75,116,152(A=1.03,B=15),
   HeroExpRange 0 (misc.rs). 옛 MiscGame 값(1.0/0.02/10 등)은 무효. 남은 advance 잔여는 FOUNDATION 7절 참조.
2. [CP12 연결 완료, A04M≥41 효과(A11Z/B07S, h056 firebolt)·다른 LEt·열거순서 잔여] A11Y 펄스 연결: traits::apply_a11y_entry를 에피소드 시계에 연결(.03 war3map.j:62354, .05 :62387, .15 :62396,
   사거리 875 :62380, 10번째마다 I3o 폭발 :15484-15489 = 350000×yto(1,1.5) CHAOS + A04M 스택). → trait 해소.
3. story_portal Def5: ATTACK_TYPE_NORMAL 스크립트 피해 616곳과 엔진 피해 능력(Apxf, Aroc, AHbh, Aspo, Aliq, AIfb,
   Atdg, ACbz, ACfb, AEfk, AHtc, AHtb, AOws, AOeq, ANcs, Afod)이 스테이지에 닿는지 — 닿으면 Def5로 모델링, 안 닿으면
   코드 경로를 실행하는 테스트로 증명. 패싱(wpm)은 근거와 함께 EngineApprox.
3b. [공통 차단 요인] 세 게이트 모두 맵의 유닛 스펠 본문(수백 개)을 포트가 실행하지 않는 것이 원인이다(포트는 고정 proc 표 SKILL_ROWS+trait 트랙만 실행).
   advance의 GetHeroStatBJ 공식 약 45곳, trait의 다른 LEt(A04M) 약 60곳, story_portal의 Def5 출처가 모두 이 층에 있다. 스테이지는 Player(5) 소유(:34048)라 IsUnitEnemy 필터에 걸린다.
4. 게이트가 비면 쉬움을 0초기화로 학습(학습 2000..=2999, 선택 4000..=4019, 홀드아웃 1회 평가). 곡선과 클리어율 보고.
5. 보통 진입 전 50라운드 보스 스탯/스폰을 war3map.j/w3u로 핀 검증.
6. interaction:* / fuse_output:* / state:* / obs:* 관측 특징의 숨은 상태 누출 감사.
7. 이후 커리큘럼대로 승급하며 진행. 막히면 게이트를 약화하지 말고 무엇이 빠졌는지 정확히 보고.

보고 형식: 단계별 변경 파일, 테스트 수, 센서스, 게이트 목록, 학습 곡선/클리어율(시드 대역 명시), 남은 차단 요인.
```
## Checkpoint 15 (2026-11-15 KST): spell layer, batch 1

* Design and inventory: `notes/SPELL_LAYER_20261115.md`. The map's own JASS is interpreted
  (`jass_vm.rs`); `spell.rs` bridges it to the episode. No hand-written handler logic.
* The map's `main` builds the dispatch (272 on-attack triggers; `ILt` on `Player(5)` stage and `Player(6)` lane).
* 20 of 272 on-attack handlers run in the autonomous profile (lane and stage, `Def5` on the stage);
  252 remain (dummy-cast `h0F5` pattern, timers, group enumeration, `GetRandomReal`, delayed point damage).
* Compat goldens unchanged; gate unchanged `["advance","story_portal","trait"]`; census unchanged (65: 35/10/18/2).
* Next: depth-1/2 handlers (21 unported): group enumeration plus alliance, then the timer queue, then the dummy-cast model.
## Checkpoint 17 (2026-11-15 KST): dummy casts and buffs

* `config` -> `main` -> `koo` start order; final alliances follow the map.
* Dummy-caster model: `IssueTargetOrder` for `Awfb` (0-damage stun with missile travel), `AUfa`, `Ablo` and `Aslo`, with w3a level data. Categorised targets-allowed (Hive 370653). Buffs live on lane units and the army. The A11Y negative strip removes landed negatives.
* Dispatched 48/272 (static 32, sample-clean 47). Easy-reachable 35/145. Tests 748/0/68.
* Census and gate unchanged. Owed cp16 citations are paid in `docs/engine-external-evidence.md`.
* Next:
  * damage-bearing bases (`AUcs`, `ANfl`, Awfb with damage);
  * a real unit-event dispatch for `TriggerRegisterUnitEvent` (36);
  * `GetUnitCurrentOrder` (29) needs an engine-external source for the army's order.

## Checkpoint 18 (2026-11-15, batch A-C)

- Ranking: 194 of the 225 not-clean handlers carry LEt, GetHeroStatBJ or ATTACK_TYPE_NORMAL terms, so nearly all are Def5-relevant. The top scores are h09N, H0B4, h059, H05N/H0A5, H095, H08U/H0C1, h0CJ, H0BY and H090.
- Ported: hero life/mana pools (Warsmash + map Misc), GetHero* natives, StringHash (SStrHash2), start locations, sound no-ops, GetSoundFileDuration=0, GetLocalPlayer=Player(0), MathRound (tie unsupported), and UNARMED_PARENTS for dummies.
- Coverage: 54/272 sample-clean (was 47); static 33 (+h05J); 55 dispatch, 217 remain. Newly clean: H08W, h03J, h05G, h05J, h05S, h05V, h072.
- Lane-tick pins: timers now also run for H08W, h03J, h05S and h05V; buffs now include h05G (Awfb stun) and h072 (Aslo slow).
- Tests: 751 passed / 0 failed / 68 ignored.
- Next: TriggerRegisterUnitEvent dispatch (43 handlers blocked; DAMAGED with GetEventDamage/Source, ISSUED_ORDER), GetUnitCurrentOrder (33), SetUnitUserData on world units (10), timer SetUnitX (8), OrderId (7), GetUnitPropWindow (6; all 8 writes are inside handlers), and the AUin/AUcs/ACfl/AOcl/ANfl/nonzero-Awfb dummy bases.
## Checkpoint 22 (2026-11-15): unit events, body state, capability gate

- `Caps` gate so the 400-dispatch sample and `SAMPLED_CLEAN` stay exactly as measured: `Caps::PINNED`
  is the default, `LAYER_CAPS` is what the layer dispatches with, and the checkpoint-22 natives are
  answered only under `Caps::CP22` (`on_attack_with`/`run_timers_with`/`on_unit_event`).
- Implemented: `TriggerRegisterUnitEvent` + `Exec::unit_triggers`/`fire_unit_event`, the event data in
  `EventCtx` and the natives `GetEventDamage`, `GetEventDamageSource`, `GetIssuedOrderId`,
  `GetOrderTargetUnit`, `GetOrderPointX/Y`, `GetOrderedUnit`; `SetUnitUserData`/`GetUnitUserData` on a
  world body (carried back as `Effect::UserData` into `EpisodeState::spell_user_data`); `SetUnitX`/
  `SetUnitY` and `GetUnitCurrentOrder` on a script dummy; `GetUnitMoveSpeed` from the type's own `umvs`.
- New tests: the pinned-configuration pin, the pinned-refusal pin, per-unit event registration, the
  order-event data sum, the dummy/body split for position/user-data, and move speed. Plus the ignored
  `spell_cp22_report` that measures the sample under `Caps::CP22`.
- Not done, with reasons in `SPELL_LAYER_20261115.md`: wiring DAMAGED into the episode (needs the
  script's own body creation, `Z7F` :34047), `GetUnitPropWindow` (`ucpt` units unresolved), and the
  damage bases (data measured and recorded; area/chain selection would change episode numbers and
  cannot be validated without the suite).
- Done since this line was written: the sample was measured through CI (73 handlers, 19 more than
  checkpoint 16), `SAMPLED_CLEAN` holds that set, `LAYER_CAPS` is `Caps::CP22`, and `or-ordr-core` is
  304 passed / 0 failed / 3 ignored. The one rerun command is
  `cargo test -p or-ordr-core --lib spell_cp22_report -- --ignored --nocapture` (both caps side by
  side).
- Next: let `Z7F` (`:34047`) create the stage body so its `EVENT_UNIT_DAMAGED` trigger is the map's
  own; then the damage bases (`AUcs`/`ACfl`/`AOcl`, and `Awfb` with damage), whose `war3map.w3a` rows
  are recorded in `SPELL_LAYER_20261115.md` checkpoint 22.
