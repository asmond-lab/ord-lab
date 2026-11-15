# Plan: action entry-point extractor (sub-project 1) — 2026-11-08 KST

Reuse: `ordr.objects.UNPACK`, `ordr.objects.read_unit_fields` (w3u/w3t, non-leveled v2),
`ordr.objects.jass_rawcode`; env mask from `ordr.env.EpisodeEnv.mask()`; `ordr.linear_policy`
(`STATIC_ACTIONS`, `FUSE_INDEX`, `RESEARCH_INDEX`, `action_supported`); `ordr.policy_driver` (deferral).
New leveled parser for w3a/w3d/w3q (adds level+datapointer ints), verified to consume the whole file.

Files (new only; env/episode/bc untouched):
- `ordr/action_inventory.py`: `extract_script(text, source)`, `extract_objects(units, items, abilities, upgrades)`,
  `engine_candidates()`, `build_inventory(...)`, `env_manifest()`, `coverage(inventory, manifest)`.
- `scripts/action_inventory.py`: CLI -> `scratch/action_inventory/{inventory,env_manifest,coverage}.json`
  (deterministic, sorted, sha256 of every input).
- `tests/test_action_inventory.py`: small JASS/object fixtures.

Steps (TDD): 1 write fixture tests (RED) 2 implement script extractor 3 object extractor + leveled parser
4 env manifest/coverage 5 CLI on real map 6 full suite with source hashes before/after.

Classification rules: chat registrations via any wrapper that forwards a string to
TriggerRegisterPlayerChatEvent -> one instance per distinct handler, strings as aliases. `IssueXOrder`
calls are MAP_ISSUED (never player). Functions registering >=20 distinct event types = event library
boilerplate. Ability/research/sold comparisons = SCRIPT_REACTION candidates (callback evidence only).
No commit: user's tree is entirely uncommitted; committing would stage their work.

## Execution log / updated milestones (2026-11-08 KST)
- M1 done (11:42): extractor + inventory + coverage (`ordr/action_inventory.py`, `scripts/action_inventory.py`).
- M2 done (12:52): `buy_h0ax` (h062 sells h0AX, OCF callback) in env step/mask (`ordr/shop_h062.py`).
- M3 done (13:2x): policy catalog v2 — `EXTRA_ACTIONS` appended after every v1 feature (v1 indices/meaning
  unchanged), `schema_version`/`schema_sha256` saved, v1 weights rejected unless `load(path, migrate=True)`
  (zero-padded, v1 scores proven identical in tests). `buy_h0ax` selectable end-to-end by policy.
- M4 done: `buy_h0al` (h08C sells h0AL, VMt: trait point +1); graduation shop swap cited (Loo: tso(h062), create h08C),
  which upgrades the h0AX "not graduated" gate from assumption to cited. buy_rare provenance -> H0B0 (JnF).
- Next: (a) trait-point spending actions (consumer of traits) from map; (b) h07A H0AO–H0AU (gold 0, tech-max gated)
  callback trace; (c) chat handler classification (info/system/combination/unknown) as observation-equivalent
  where informational; (d) time/position stepper plan: replace round-boundary `advance` with fixed dt ticks
  using existing `ep.simulate_round_combat` internals, unit-set commands {lane, story_portal, hold} first.
Selectable-by-policy != map-fidelity-complete: initial stock (usst inherited) and RNG stream remain assumptions.

## Execution log (13:xx KST) — trait milestone
- Trait points = PLAYER_STATE_RESOURCE_FOOD_USED. Gains: h0AL (VMt +1) and ~10 other +1 sites (not traced).
- Use: 60 map handlers via spell dispatch `RF,12` (`Kdt(12,$spell,var)`), each: FOOD_USED<4 -> stop+error,
  inc/add abilities on caster, remove cast ability (one-time per unit), FOOD_USED-4. Casters from w3u uabi (60/60).
  `ordr/trait_use.py` + `tests/test_trait_use.py`. NOT wired into env: combat has no per-attacker ability levels,
  so a trait-use action would be a no-op success (forbidden). Blocked on in-round/per-attacker refactor (design doc).
- h07A H0AO–H0AU = boss challenge summons (YZo(player, boss)), not traits; added as inventory category.
- Next: implement design step 1 (transition-parity split of simulate_round_combat), then per-attacker abilities,
  then trait-use actions.

## 2026-11-08 Round combat split (in-round stepping step 1)
- Plan: move the simulate_round_combat body as-is into `episode.RoundCombat` (constructor = round start, `advance_to(t)`, `finish()`). Keep the tick grid, operation order and RNG order unchanged; ctx scalars are written back only in finish. The wrapper keeps the same API.
- Ground truth: generated with the pre-refactor episode.py (16644053aae4) by `tests/fixtures/round_split_groundtruth_gen.py`: TRAIN 1000-1004 easy legacy/policy, normal/hard legacy, empty army; 13 cases, 150 rounds; two runs gave the same hash.
- Result: wrapper parity and arbitrary-partition parity (0/0.05/0.1/0.3/1/7.3/25s plus repeated same-time calls) both match the ground truth; full suite 336 OK. Re-generating the ground truth with the post-change code (5711839caba7) also matches.
- Contract: advance_to(0) is a no-op; the same target again is a no-op; a past target raises ValueError; a target past the end is clamped; advance/finish after finish raises RuntimeError; finish before the loop ends raises RuntimeError; boss_left is written only in finish; the r35 story-deadline abort ends at construction.
- Correction: the earlier report's "you must buy h0AL 4 times to use a trait" is wrong. Verified only: trait use costs 4 (FOOD_USED<4 stops it; -4 on use). h0AL is one of several acquisition paths (stock 1, restock 3600).
- Follow-up (not done): (1) wire decision points into env (an action mask between advance_to calls; in-combat shop/research stays off until authorized); (2) per-attacker ability-level state, then trait-use 60; (3) spatial/unit commands.

## 2026-11-08 Event mode (in-round stepping step 2)
- `EpisodeEnv.reset(..., step_mode='round'|'event')`. Default is round (unchanged); event requires control_mode='policy'. observe/info reports step_mode/phase/combat_time/combat_length/next_event/combat_supported_actions in event mode only.
- Decision points: `ep.DECISION_INTERVAL=5.0`s grid plus round end. This is a model choice, not a map rule.
- Supported mid-combat actions: `advance`, `research:<uid>` (same cost/conditions as build phase; completes instantly; WC3 research time not modeled; experimental). Every other action is masked unavailable and rejected with no state change, reason `not_supported_in_combat`.
- Sync strategy: res/levels/army/line are the same objects as ctx. Mid-combat research increments `RoundCombat.researched` and clears the `ub` cache; R00H availability reads `rc.have_r00h`.
- Quest/mission ticks run once at round end (parity with round mode). There is no truncation/max_steps (none existed before). 0-time research is bounded by resources/levels.
- Policy schema v3 = v2 + ('obs:in_combat','obs:combat_time_frac'). v1/v2 migration is explicit and zero-padded.
- Boundary regression GT (pre-refactor 16644053aae4): auto_shop/auto_research on/off, spawn check at limit / below limit, r35 deadline, r50 reset.
- Not yet: mid-combat unit purchases (spawn position/attack timing unverified), trait use, per-unit abilities, unit commands/spatial, a map-grounded decision event basis.

## 2026-11-08 Unit identity + trait-use (step 3)
- `ordr/unit_state.py` (sole responsibility): Attacker gains uid (no RNG; make_attacker counter), ability_levels, removed. All three are compare=False, so legacy equality is unchanged. A directly constructed Attacker has uid=0 and can never be a target. Fused/created units are new objects with new ids, so ability state never moves across types.
- Supported traits: A0RN(h05C: A0NS,A0NR+1), A0SF(h04A: A0SD+1), A12I(H0B4: A10E,A10F+1). handler_ok checks the handler: trigger unit only, removes the cast ability, -4, no CreateUnit/RemoveUnit. Base level 1 comes from uabi. Rank-2 values are TRAIT_SKILLS (tooltip-decoded), not engine-verified.
- Combat: `attacker_skill(a, skills())` uses the per-unit rank-2 proc. RNG draw count is unchanged; no retroactive effect.
- env: `trait:<spell>@<uid>` mask/step for build and event combat. observe gets units[id,raw,ability_levels] and trait_points.
- policy v4: action:kind:trait, trait:proc_ev_gain, trait:radius_gain, obs:trait_points (target-type features; no uid weights).
- Unsupported 57: per-row reasons via unit_state.unsupported_reasons (no_rank_model 47, adds_ability_without_level_model 22, no_proc_in_model 16, replaces_unit 10 (incl. A04X), etc.).
- Next: model rank-2 for add-ability types; unit-replacement traits (A04X etc.: new-unit identity and XP/stat transfer); verify the cast timing/mana/cooldown fields.

## 2026-11-08 Trait fidelity / identity correction (step 4)
- Identity: make_attacker uid=0; EpisodeEnv assigns ids per episode (`unit_state.assign_ids`, before observe/mask). Same seed + same trace gives the same ids; envs are independent; reset restarts ids; duplicate objects raise RuntimeError. Attacker is `eq=False` (identity equality) so remove() never takes another unit with equal-looking state.
- Effect separation: TRAIT_EFFECT. A0RN = partial_script_verified (xQo:76918 chance 75+25*(lvl-1)/1000; A0NS lvl2 hft(450) and the base radius/IHo mismatch are not modelled). A0SF (KHt:18125 vs yHt:78012: scale 1.5 to 0.75, tooltip disagrees) and A12I (mno:61136 branches, LoadReal multipliers not traced) = unverified.
- FidelityConfig.trait_effect_track: 'verified' (default; exposes only A0RN, chance only) / 'tooltip-experimental' (trait_procs(2)).
- Policy v5: the v4 gain slots become deprecated:* fixed at 0; observable trait:spell:* / target_same_raw_count / target_proc_ability_level appended. v4 is rejected without migrate; migrate zeroes the deprecated weights. v1-v3 prefixes and migration kept.
- Point path (not implemented, not a natural episode): FOOD_USED+ sites: UPo:5725 (heritage choice 3 "특성공학" +1), Pqt:24761 ("특성공학": 2 units + 1 lumber, +1), HUt:14633 (challenge), Z4F:28319, CjF:30398, VMt:31067 (h0AL), r5t:66092 (clear-count reward), YbF:18584 (+n helper). Next: trace Pqt conditions/registration and the env heritage path.

## 2026-11-08 항법 특성공학 point path (step 5)
- 항법 entry points: HPo (NAVI_1IDX, :14555, UPo direct choice), ALo (NAVI_5IDX random, :5878, Mto category+choice), ILo (:15979 CPo), oLo (:62816 PPo), qPo (:65579 gPo; no DW set). All reject Dk<20; HPo/ILo/oLo/ALo set DW (one-time). Implemented only `navi:UPo:3` (특성공학: FOOD_USED+1, A0VD added, A082 disabled, A0K8 level unmodelled). Other choices are not modelled (not illegal).
- `trait_engineering` = A0VD (Kdt(12,$41305644) :83290 -> Pqt :24731): >=2 live e0IX (Uqt :30496) and lumber>=1 -> remove 2 e0IX, lumber-1, FOOD_USED+1, repeatable. Build phase only. Cast time/mana/cooldown not modelled.
- FidelityConfig.wisp_track: auto-open (legacy default, parity) / held (e0IX kept; `open_wisp` = the existing Zyt pick). Under held, the Pqt random pick among identical e0IX draws no env RNG.
- Natural result (TRAIN 1000, advance/open_wisp sequence): r20 navi +1, Pqt x2 = 3 points (only 2 lumber); the run then loses at r23-24 (no research/fusion). 4 points were not reached naturally. A separate fixture (+1 lumber, seeded h05C) reaches the 4th point and the A0RN cast.
- Policy v6: navi/trait_engineering/open_wisp kind + obs:held_wisps, obs:navi_trait_engineering appended; v5 migration explicit.
- Next: natural lumber sources (boss rewards, recycle 35%, buy_wood after graduation) in the same sequence; model the other 항법 choices; fix the h05C rank-1 proc model (radius 650, IHo 850k).

## 2026-11-08 Autonomous profile + 항법 catalog (step 6)
- `reset(profile='autonomous')`: requires policy, auto_research/shop off, wisp_track='held' (otherwise ValueError). The plain select_wisp (env choose_common recipe heuristic) is unavailable; the player picks from 9 `select_wisp:<uv>` options. observe['autonomy'] records auto_open/auto_plan/teacher/auto_spend/env_choice; only game-native automation (combat auto-attack, income) remains.
- Compat default unchanged (auto-open, choose_common) and observe reports it as hidden automation. Legacy fixtures keep their config, parity True.
- Invariant: held + opening income wisps right after each advance == legacy auto-open ground truth exactly (policy cases). No e0IX in army; held count = 2*(r-1).
- 항법 catalog (ordr/navigation.py): NAVI_1..5IDX sync UI (AcF :4035, BlzTriggerRegisterPlayerSyncEvent). 12 choices + random. Only UPo:3 implemented; 11 + random unsupported (reasons recorded; untraced effects not turned into no-ops). qPo/gPo is also one-time via gPo setting DW itself.
- Policy v7: select_wisp_pick + uv raw one-hot appended; v6 migration explicit.
- Coverage: scratch/action_inventory/coverage_step6.json.

## Step 7 (UPo:2 긴급소집 + A09C wildcard)
- RED 6F/3E -> GREEN; full suite 397 OK; boundary/split parity True; sync registry 29 (navi 5, unknown 24); diffs in scratch/wildcard/.

## 공간 제어 후속 계획 (step 8 기록, 미구현)
현황 확인: episode.pos_at(s)는 player-0 loop(Dc->lc->ac->Vc rect 중심, 실제 맵 좌표)의 1차원 둘레 매개변수 위치만 계산한다.
적 유닛은 이 선 위에만 있고, 아군은 고정 station(lc 코너 / ctx.station_of)이며 2D 자유 이동·pathing은 없다. 새 좌표는 만들지 않는다.
1. 추출: war3map.w3r rect / war3map.j enter-region 체인, 시작 위치(GetPlayerStartLocation), w3u umvs/urng/ucol, w3e/wpm pathing 격자 읽기 전용 파서 (출처 line/hash 기록).
2. 연결: 기존 portals.story_route(story_pad_to_oc) 경로를 같은 좌표계에 올리고 portal_story_entry/return을 UNKNOWN에서 조건부로 풀 근거(Ct/lA) 추적.
3. 액션: move/holdposition/attack 대상은 맵 rect/유닛 id 단위의 이산 선택부터 (연속 좌표 X), 이동시간 = 거리/umvs, pathing 미검증 구간은 mask off.
4. 테스트: 기존 boundary/split parity 유지, 좌표 출처 line 인용 테스트, 미검증 경로 mask 금지 테스트.

## Step 8 (도박광 PPo:1/PPo:2 partial, sync 의미분류, runner budget, policy v9)
- RED 3F/8E -> GREEN 13; full suite 410 OK; boundary/split parity True.
- sync 29: navi 5, game_choice 1(QUST), item_purchase 2, settings 4, pure_ui 4, unknown 13 (CMBT 1 + CODE_* 12). effect_verified 0.
- h05C rank-1 proc mismatch(반경 650, IHo 850k 누락) 여전히 미수정.

## Step 9 (A: h05C xQo 정정, B: A0YE 희귀 리롤)
- A: SCRIPT_PROCS h05C = chance 75/1000, r650, 850000*yto(1,1.5) + 250000 flat, 1 roll/proc. 기존 fixture 20 cases 불변(h05C 미포함). 영향 예: TRAIN1000 r15 +h05C 1회 라운드 old n_line0/gold242 -> new n_line1/gold216 (scratch/h05c/affected_case_train1000.txt).
  미모델: Wx 게이트(draw1), mana 175->xx, B04I->Nx, dreadlordinferno 더미, bloodlust(draw4), UnitDamagePointLoc 대상 필터, attack/damage type 방어 의미, h09U(:82317 같은 xQo).
- B: reroll:<uid> (SPELL_EFFECT->gdt->Kdt(12,A0YE)->lCF). A0YE 부여: YnF CU, JnF nU(h05X 제외), 리롤 결과. 미모델 부여 경로: ikF HE(:55287), wnF 이세계(:75140), JnF 외 h06D 미션 보상.
- RED/GREEN, full 425 OK, parity 불변.
- 공간 준비: 다음 단계는 w3r rect/start location 파서(읽기 전용)부터.

## Step 10 (공간 기반 1단계: geometry provenance + uid 위치 상태 + 개별 포탈 전이 primitive)
- 입력 실존: w3e(v11, 193x193, origin -12800,-13312), wpm(v0 768x768 32px cell, 경로탐색 없음), w3i, doo(v8, 1525 doodads 미파싱), mmp, shd, recovered.j. w3r/war3mapUnits.doo 없음.
- Rect 143개(JASS), DefineStartLocation 9개. world.World: uid별 known_created/known_transition/known_fixture/unknown.
- env 생성좌표: h06D(YnF), wildcard(RcF) = P0 start (-3776,4480) holdposition; reroll = caster 위치 상속(unknown이면 unknown); 그 외 unknown; 라운드 해결 후 전부 unknown.
- portal_enter/return: 단일 uid, rect 안 known 위치 + Ct/lA known 0 필요, FtF snap + stop. env mask 추가 없음(production portal 액션 0).
- 다음: (1) start->Sc(거리 ~747) 이동 = move order + wpm 통행 셀 + umvs(w3u 수정값만; 기본 SLK 없음) 검증 필요 (2) env Ct/lA 추적 (3) 라운드 중 위치 갱신은 이벤트 5초 grid 한계 (4) doo 파서.

## Step 11 (ground-grid-experimental 이동, opt-in)
- reset(spatial='ground-grid-experimental'): autonomous + round mode 전용. wpm bit0x02=비통행, row0=남쪽(포맷 가정; 인용 지점 walkable 일치로 근거), 4-연결 BFS, 점 유닛.
- 액션: move:<uid>:{entry,exit,oc,start}, stop:<uid>. 위치 known + w3u umvs 있음 + 경로 있음일 때만. 0시간 발행; advance의 round_seconds만큼 이동.
- 이동/스토리 유닛은 그 라운드 lane 전투 제외. lane 전투 유닛 위치는 unknown(추상).
- Sc 진입 시 RiF 자동(Ct=0,lA=0 필요; Ct: l0o/g0o/vlt/Vfo, lA: YZo/H0AO..H0AU 미노출), hc 진입 시 HiF.
- 미지원: 스토리 전투/보상, doo 나무·충돌·유닛폭, event 모드 이동, 다중 uid 명령, KMo 재시도.

## Step 12 (spatial tick 동기화, opt-in)
- RoundCombat._tick 훅: ctx.spatial_tick(rc,t,dt)(공격 전 이동, RNG 없음), ctx.spatial_skip(a)(이동중/스토리 유닛 lane 공격 제외), ctx.station_of(a)=known 위치 또는 here(unknown 추상).
- event 모드 move/stop(0시간 발행). Sc/hc 진입은 tick 내 선분-사각형 교차로 감지, FtF 후 stop, 남은 이동 취소. 차단 시 KMo(:26941) 재시도 미추적 -> 계속 걷기.
- Ct 전투 중 = 살아있는 boss_raw 수(일반 라운드 0), boss_timeout/종료 -> None fail-closed. r>50 %5 보스 None.
- 한계: 보스 라운드 chase(A21)는 here 기준 bpos 사용(known 위치 미반영), 스토리 전투/보상 없음, 목표 4종, 단일 uid.

## Step 13 (보스 추격 known 위치 + RiF 차단 KMo)
- KMo(:4152) = 타이머 풀 할당, RiF 차단(:26940) TimerStart(KMo,0.,false,tq) one-shot 0초, tq=KiF(:79661) 메시지+Uqo 재활용(:18616-18619). 재시도 없음 -> 영역 이탈 후 재진입 필요. RNG 없음.
- 보스 라운드 A21 추격: known 위치 유닛은 자동 추격 없음, 현재 위치에서 사거리 안일 때만 공격(계약, 근거 없는 native 추격 미주장). unknown 유닛은 기존 추상 A21. 이동/스토리 유닛 공격 0.
- 474 tests OK, 20 fixture diff 0.

## Step 14 (Oc 스토리 적: 포탈 진입 유닛의 실제 위치 기반 전투)
- 원문: Z7F :34048 CreateUnit(Player(5),n000,GetRectCenter(Oc)) (IcF(0,aNt) :83504, r7F :68391); 모든 단계 Oc 중심 단일 개체 (A1F n002 :4167). 데미지 트리거 b7F :36268 = MVP 기여 wY만; 1초 타이머 j7F :55646 = 클리어점수 aY만(미모델). 사망 Zdt :34570 -> RF,9,타입 -> u7F (JcF :83505) -> L7F :71349-71431 보상(전원 180골드+XEt 3, n7F 각 yEt 1, MVP CuF 500+yEt 1) -> RF,11,1 :71425 다음 단계 즉시 생성. 같은 단계 재등장 없음. n000/n002 w3u 공격·이동 필드 없음(반격 없음, 고정). A904/A04Q(Rv) 효과 미상.
- 구현(spatial 켜짐 + story_track 켜짐에서만): in_story & 정지 & known xy가 Oc 중심까지 중심거리<=사거리면 0.1s 틱에서 기존 스토리 공격/보상 블록 공유. 이동 중 공격 없음. known 유닛은 hidden gate 제외, unknown 유닛은 legacy hidden 유지. story_attrib로 출처 기록.
- 4 패드 중심->Oc 중심 최대 <525 (h06D 사거리 525-650): 포탈 직후 공격 가능(사용자 관찰과 일치; 충돌/획득범위 미검증).
- 484 tests OK, 20 fixture diff 0. TRAIN 1000-1004 짧은 trace: 1001은 h06D 실패로 생략, 나머지 teacher 0, 1.7s 첫 타격; 1000/1003 1단계 처치는 hidden(unknown 유닛) 기여 포함.

## Step 15 (spatial story exclusivity, 보상 원문 대응, 적 데이터 정정)
- spatial 모드 env.spatial_story_mode='exclusive': Oc 단일 개체에 대한 legacy abstract(hidden) 타격 경로 0, known/정지/사거리 내 유닛만. story_attrib (uid, src, t, mode), story_counters{spatial, legacy_abstract}. 비spatial/compat 불변.
- 보상: L7F :71349-71414 (+180 CO 전원 :71399, XEt 3 e018), n7F :71407 / H7F :63957 / c1F :17800 전원 yEt 1 (legacy STORY 행에 누락 -> exclusive 모드에서만 pending_wisps +1 교정), MVP CuF 500 + yEt 1; MY=0(:1817) MY<=wY(:71386) -> 단일 P0가 기여 0이라도 MVP. Xv/MEt 점수 미모델, 멀티 MVP 미모델.
- 정정: Step 14 "반격 없음/고정"은 오류(w3u는 base nfgo 위 수정분만, base SLK 맵에 없음) -> 공격/이동 unknown. A04Q base Aegr (Def5 0.75..1.15, 41레벨, Rv init 21 :641), A904 base AId1: 효과 unknown, HP/방어는 ground truth 아님.
- 492 tests OK, 20 fixture diff 0. TRAIN 1000-1004 entry->exit trace legacy_abstract 0 (1001 h06D 실패로 없음).

## Step 16 (스토리 1~14단계 원문 보상 + 기여도 임계)
- ordr/story_rewards.py: 14단계 표(전원/임계/MVP/5% 아이템/미모델) + 순수함수 credit_damage(b7F clamp), threshold_sm(1:20,2:30,3:25,4:20), contribution_pct(분모0->None), threshold_met(>=), mvp_index(MY<=wY, 동률 뒤 슬롯). 표: docs/superpowers/plans/2026-11-09-story-reward-source-map.md.
- spatial exclusive 모드에서만 적용(RoundCombat._source_story_reward). legacy 행/compat 불변. 교정: 4~14 임계 보너스(yEt 또는 목재), 7~14단계 보상(legacy 0), IUt 티켓, 아이템 위치(AI02는 gtQ k7, AI10은 스토리 아님).
- 미모델: e019/e01A/h05Y, tech R01N/O/P/Q/S, ForGroup LCt/XCt, mkF A13A, MEt 점수, Xv, 멀티플레이어, lY rescale.
- 504 tests OK (492+12), 20 fixture diff 0. TRAIN 자연 trace: 1000/1003만 1단계 처치(contribution 100%, L7F 보상), 4단계 이후는 HP fixture 테스트로만 검증.

## Step 17 (navi:UPo:1 일석이조)
- 원문: UPo SPo==1 :5687-5698 (Av=1, pPo :5679 소급 yEt(9 카운터 합)); 카운터 선언 :600-631, 쓰기는 xWo :77014-77067의 +1뿐(감소/리셋 없음). xWo는 l0t :4332 Fusion -> TriggerEvaluate(QI) :4351, QI 조건 순서 xWo(:83017) -> Pco(:83322). FirstOfGroup(vI) 1기만 분류(A07O+hero->Uv, A905 dp, A906 Dp, A907 tv, A909 sv, A910 Bp, A912 fp, A07N Hp, Zv h05S/h07N/h05W/h0CK :13592 -> bp). Pco :24486: Av∈{1,3} & point value>100 -> yEt 1, Av==1 +1. mco :62205 미선택 시 기본 일석이조(미모델). RNG 없음.
- 구현: ordr/fusion_counters.py (테스트 먼저 RED), env fusion_counters/_on_fusion(policy fuse:<ab> 경로)/_grant_e0ix/navi:UPo:1, observe fusion_counters + story_reward_contract(legacy-compat-not-source-verified / source-partial). UPo:3도 Pco 기본 yEt 1 받음(원문).
- 미지원: compat 자동 조합 경로 카운트, 스크립트 추가 능력(A910 w3u 0), mco 타임아웃, 타 플레이어, hero 판정은 엔진 관례 가정.
- 514 tests OK (504+10), 20 fixture diff 0. 자연 TRAIN 1000-1004 r20 선택: 자연 조합 0회라 소급 0 (fixture 테스트만 증가 검증).

## Step 18 (UPo:1 partial 라벨, policy v12, 자연 조합 trace)
- navi:UPo:1 -> 'partial': xnF/pnF(:18315-18317)가 분류 전 붙이는 능력 미추적(정적 w3u uabi), hero 판정 가정, compat 자동 조합 미카운트, mco 미모델. observe fusion_counter_contract 추가. Pco(Av=3) 동일 한계.
- policy v12 (append-only): UPO1_FEATURES = action:kind:navi:UPo:1, obs:fusion_counter_total(현재 합/10), obs:navi_iseogi. action_supported에 UPo:1 추가(v11에서는 정책이 UPo:1을 고를 수 없었음). v11 migrate=True 점수 동일, argmax UPo:1 테스트.
- 기존 테스트 기대값 5곳 조정(UPo:1 implemented->partial 목록, v11 스키마 테스트를 역사 상수 FEATURE_SCHEMA_V11 기준으로).
- 자연 trace v1은 테스트 규칙 버그(fuse 합법성은 mask['available_fuses'] 리스트)로 조합 0; v2에서 TRAIN 1000-1004 각 27-29회 자연 조합, r20 UPo:1 소급 0, 후속 조합 2-6회 yEt 0. 원인: 자연 조합 결과 36종 모두 카운트 능력 없음/포인트 70-90 (전체 143 레시피 첫 결과 중 카운트 대상 fp40/tv7/sv8). fixture만으로 증가 검증.
- 522 tests OK, 20 fixture diff 0.

## Step 19 log (2026-11-09)
- Source: KNo :18313-18319 CreateUnit -> pnF/xnF group bookkeeping only (no ability ops). QI conds before xWo (yUo..Kpo) read-only; dco after Pco. Counted-id writes only USF on Player(7) (A905/A906/A907/A910); no Remove/SetLevel/SetUnitPointValue. A910 -> Bp unreachable from fusion.
- Impl: unit_state.has_ability (removed > level0 > overlay > w3u), FC.classify_unit, FC.QI_SOURCE, env._on_fusion classifies actual new attacker; UPo:1 stays partial (hero assumption, mco, compat, other players).
- Tests: RED 7 (F1 E5) -> GREEN 7; 2 Step18 label asserts updated to source-traced facts (not weakened). Suite 529 OK; fixtures boundary 7 / split 13 diff 0.
- Natural trace: not regenerated (no Step18 generator script saved); fresh fusion units carry no overlay, so classification == static path -> counters stay 0 as in Step18.
- Hashes: env 68576E02A257, unit_state 83EE5EC68F19, fusion_counters 18D1100F9338, navigation 0E5604F91BD8.

## Step 20 log (2026-11-09)
- A replay: scratch/step20/replay.py (TEST-ONLY; auto_env EASY/HELD/policy/autonomous/round; reset(seed) + recorded actions, no injection). TRAIN 1000-1004: all actions accepted (98/98/99/100/98), 0 rejections, counters all 0, held 2, fusions 27/27/28/29/27 = Step18 record; deterministic twice; trace_sha 07b33c9247cb6eb0 identical pre/post Step20 code.
- B PPo:3 환전소 (partial): pv=3 :5619, h06D TechMax 0 :5620, h0BU Mp :5624 (non-combat), I009 Yp charges 0 :5631, A0MA off :5625 (dx off). Earn ICF :15613 +1 per h06C (before fail roll). exchange:A0CI(1: Mto(1,10) >=6 5000g / >=2 yEt1 / 1 e018) A0EZ(3: wood Mto(1,2)) A0DB(3: <=35 2 e018 else 1) A0IY(5: h060 at start, no RNG) A0JR(2: DAo normal dig +1, overflow no refund, one-time). Unsupported: A0BV (Jv unique dig), A0MA (sco/dx), dx stock branch.
- Policy v13 = V12 + PPO3_FEATURES (observed only). Tests RED 16 (F11 E4; 2 test-side index/name bugs fixed pre-GREEN) -> GREEN 16. 2 existing tests updated for design extension (schema 13, catalog partial +PPo:3). Suite 545 OK; fixtures 7/13 diff 0.
- Natural PPo:3 variant (UPo:1 -> PPo:3 in recorded list): accepted, 콤푸 0 all seeds (wood 0 -> h06C never affordable); exchanges unreachable naturally.

## Step 21 log (2026-11-09)
- Quality check: exchange:* mid-combat already fail-closed (mask combat filter + event 'not_supported_in_combat'); now tested + contract 'phase: build phase only'. A0IY spawn order 'none' verified via world position (known_created).
- gPo1-3 (partial): Ev = dco :49320 sole writer (monotonic fusion counter, not presence). Caps on choice (:5807 >=1, :5825/:5843 >=2), fail = no change. vv set; h0C8 into army at start (holdposition; A0II lv2 for gPo1). vxo KING check: vv1 blocks all KING recipes, vv2/3 block once Ev>=1. 로얄로더: lPo/gCo retro + dco future A0IW/A0VQ presence. Not modelled: ability effects, bounty p0o kill roll, yW/OcF hD, quests, ALo.
- Policy v14 = V13 + GPO_FEATURES (observed). RED 16 (F6 E9; 2 test accessor fixes pre-GREEN) -> GREEN 16. 4 existing tests updated for design extension. Suite 561 OK; fixtures 7/13 diff 0; Step20 replay sha unchanged 07b33c9247cb6eb0.
- Natural variant (UPo:1 -> gPo:i): choice accepted all seeds, h0C8 1, Ev 0, no KING fuse reachable; later recorded fuses rejected (state diverges: h0C8 changes combat RNG -> different wisp results), positions in gpo_variant.json.

## Step 22 log (2026-11-09)
- CPo1-3 (partial): ILo :15968 gates Dk<20/DW only. KC = h08A helper (b9o :36423), modelled as pure helper state (ordr/helper_kc.py: w3u baseline + overlay, removed never resurrects). CPo1 R037 flag + KC levels/remove/add; CPo2 R037 + A0J2; CPo3 KC removals, h05X into army (no order), Jv+1. Not modelled: KC casts/mana, R037 consumer, unique dig use, h05X/KC ability effects. ALo random untouched (unsupported).
- Policy v15 = V14 + CPO_FEATURES; argmax-executed test per choice; v14 migrate exact. RED 14 (F5 E7) -> GREEN 14. 5 existing tests updated for design extension. Suite 575 OK; fixtures 7/13 diff 0; Step20 replay sha 07b33c9247cb6eb0 unchanged.
- Natural (TEST-ONLY fixed rule on current mask, scratch/step22/natural_cpo.py): TRAIN 1000-1004 x CPo1-3 chosen r20, survive to r23, no loss. CPo1/2 identical to Step18 list (no branch); CPo3 first branch at idx 88-91 (h05X changes combat/fuse state). trace_sha 1550e956085a058c.

## Step 23 log (2026-11-09)
- Audit only (no runtime change: env 6695903574C4 / linear_policy 4493DC8EF14B / navigation 42044F0C4A26 unchanged). New ordr/action_audit.py + tests/test_action_audit.py (RED: import error -> GREEN 9; one real generator bug: duplicate stable_ids fuse/select_wisp fixed). Suite 584 OK. Existing extractor double-run identical (scratch/step23/inventory_run1/2).
- Results: 52 families (partial 23 / unknown 25 / unsupported 4 / full 0); sync 29; chat 91 records/196 aliases; policy gaps fuse/recycle/quest:* recorded as issue. Doc: docs/superpowers/plans/2026-11-09-action-audit.md.

## Step 24 (2026-11-09)
- economy ledger(step18 replay unexplained 0), autonomous quest:* unavailable (t5t/B1t source), recycle:<uid> policy+env, plain recycle compat-only, schema v16(v15 migrate), audit v2 double-run b75a25905d4c69c3 identical, suite 596 OK, fixtures 20 diff0, replay sha 07b33c9247cb6eb0 unchanged, natural_economy trace 974e58a3fc2864eb (1002 only A0CI exchange).

## Step 25 (2026-11-09)
- source quest map (scratch/step25/quest_handlers.txt): pool Q000..Q017 (18), x5t swap-remove, t5t slots 0..2, Player0..3 order, B1t once/player Dk<10 slot not done, draw-before-pushback, counters cumulative. Legacy QUEST_SPECS keys Q001/Q002/Q003 are known-wrong labels for Q011/Q012/Q013 (compat kept).
- ordr/quest_source.py (pure, own RNG domain, Mto LCG); env autonomous deal + quest_swap:<slot> + assigned-only once completion (Q001/Q008-13/Q016/Q017 modelled, Q004-6 gate-only, 6 unmodelled); policy v17 QUEST_SWAP_FEATURES (v16 migrate).
- suite 615 OK, fixtures 20 diff0, replay 07b33c9247cb6eb0 unchanged, audit v3 double b6e8a8948899b06a, natural v25 trace 5c9d1b8855d21d84; step24 seed1002 provenance: 5x h06C after PPo3 (pv3 ICF +1) -> 5x A0CI (step24 report said 1: corrected).

## Step 26 (2026-11-09)
- QUALITY DEFECT fixed: Step25 separate quest RNG removed; deal/reroll, recycle 35%, A0CI/A0EZ/A0DB draw the shared map OI (yto_state, Mto/yto one state). Other env draws still python random (scratch/step26/source_rng_map.txt) - no whole-engine order claim.
- Q001 qt = e018 uses (CKt :8143 + siblings, fjF via JcF(e018)), holding approximation compat-only; Q004-6 unpaid contract; exchange ledger (0,0) drop fixed; policy v18 QUEST_SLOT_FEATURES (slot index + shown code).
- suite/fixtures/replay/audit/natural v26 see scratch/step26.

## Step 27 (2026-11-09)
- source RNG table (scratch/step27/source_rng_table.txt): Zyt/dnF/ICF/YnF/JnF/mnF verified Mto (+PlaceRandomUnit native); call structure tests; NOT moved to shared OI (attempt broke 36 tests: OI modulo contract - ModuloInteger engine fn absent from map, ~50% negative OI; out-of-range Mto now counted, not clamped).
- Zyt special decode h060 (ship) in autonomous (legacy h06C compat known-wrong); replay 1003 changed by that one hit (07b33c -> 153667a9).
- qt chain: CKt qt+1 before KillUnit, fjF on DEATH event -> 11th use completes; engine dispatch timing unverified.
- 1003: test rule recycles army to 1-2 units, gold <1000 always -> h06C never allowed; lives 20->1.
- suite 642 OK, fixtures 20 diff0, audit v5 double 393d42a92118bce4, natural s27 6f56637c3624eaab (x2).

## Step 28 (2026-11-09)
- archive: only war3map-recovered.j as JASS (jass-found File00004007); no common.j/blizzard.j/custom ModuloInteger. math counterexamples: scratch/step28/math_counterexamples.txt.
- fail-closed: quest_source.InvalidSimulation + GuardedRollState (OI in [0,2^31-1)), mto range+OI check, pool index guard; env autonomous reset raises / step marks instance invalid; compat unguarded labelled not source-verified.
- production TRAIN 1000-1004 autonomous resets BLOCKED (invalid_traces.json). Autonomous unit tests now on explicit TestArithmeticRoll fixture (not map LCG).
- step25-27 natural traces: correction sidecars contaminated-by-out-of-range-rng. audit v6 rng_fidelity BLOCKED.
- static: Loo/Eoo/OCF verified Mto (not moved). suite 653 OK, fixtures 20 diff0.

## Step 29 log (2026-11-09)
- A: action_audit/7 — 모든 autonomous probe(7종, 595행) probe_kind='fixture:test-arithmetic-roll', roll_source='test-fixture'; compat 68행 'compat-unguarded'. production_integration: TRAIN 1000–1004 reset 전부 blocked(InvalidSimulation). summary.fixture_conditional: probe_rows/coverage/policy_gaps 는 fixture 조건부. rng_fidelity='blocked' 별도 축, 완성률 없음. 2회 생성 동일 (sha16 C34B07838AA1A644).
- B: TestArithmeticRoll 은 tests/ 에만 존재(정적 테스트). ordr 중 test 모듈 import 는 action_audit 뿐(라벨 표기). ordr/eval_preflight.require_source_verified 추가(test-fixture/compat/invalid/비 autonomous 거부) — 현재 통과 env 없음. bc/aux_train/learn_smoke __main__ 배선은 미구현(blocked contract). play_autonomous 결과에 roll_source, source_verified=False 추가.
- C: lcF :58917 Mto(1,$64)>33 → 목재+1 (공유 OI Mto, 정적 확인; env 미이전, 기본 WISPS_TO_LUMBER=0). lCF :58546–58548 loop Mto(0,41) exitwhen oO[w]!=bCF (Mto, 정적 확인). 초기 5 wisp: A5t 에서 생성 위치 미발견(yEt(_,5) 호출 없음) → unknown/blocked. A5t 순서: T000–T009 execute → aF/IQ evaluate(:5171/:5181) → t5t 퀘스트 배정(:5193) → TimerStart By=i1t (:5196) → oQ (:5197).
- D: 미착수.
- Suite 660 OK (테스트 수 ≠ fidelity). 학습/평가 미시작.

## Step 30 log (2026-11-09)
- 진입점 gate: ordr/eval_preflight.require_eval_ready(entry, purpose) — 실 production autonomous reset probe(1000–1004, fresh env) + FIDELITY_BLOCKERS(6항목) 둘 다 통과해야 함. bool/env/flag 우회 없음. 현재 전부 거부.
- 연결(첫 문장, dir/env/reset/fit/save 이전): bc.run_experiment, aux_train.run_aux_experiment, learn_smoke.run_learn_smoke (각 __main__ 포함), policy_driver.train_policy, capability_diagnosis.run_diagnosis, scripts/eval_easy.main, scripts/eval_normal.main (rc=3, episode·log 이전).
- 비연결(역할): unit/regression tests·helper, env_smoke, action_audit(검사 전용), gate_evidence(기존 로그 읽기), 내부 라이브러리 함수.
- Tests: tests/test_step30_entry_gate.py RED 8 (F1 E7) → GREEN 5 tests. test_fidelity_tracks forwarding test는 설계 변경으로 gate mock 추가(.orig/diff 보존). Suite 665 OK. 실제 CLI eval_easy/eval_normal rc=3, 새 로그 없음.
- Fixtures: 재생성 boundary 7 / split 13 diff 0 (scratch/step30/fixtures.txt).
- 167 inventory: scratch/step30/fixture_switch_inventory.csv; body 변경 11, 약화 후보 5 직접 대조; 156은 helper만 바뀌고 본문 미변경, 개별 미검토.
- audit v7 재생성 2회 동일 CA6C50024B53CF80 (step29 대비 차이는 테스트 파일 목록 2줄).

## Step 31 log (2026-11-09) — static source only
- A: 초기 5 wisp = b9o :36426 DUt(e0IX,5) (oQ, A5t :5197, quest deal :5193 이후, 난이도 분기 없음). env reset 즉시 5 변환/순서는 unverified model assumption. common pool po[0..8] :85473-:85481 = episode.PO 확인. 변질 mode cit 14 Mto(deal 이전), Lp 5/6 Mto(1,3)(wisp 생성 이후) 발견.
- B: Q002 = round-end(yk via H0o :14334) EJ>=9 (lcF :58916 wood-gamble 시도 누적, 게임 누적) → +3 lumber 1회. DisableTrigger 대상 engine 의존.
- C: A0BV kco: charges>=6, −6 후 DAo(+1 unique, cap 10 — cap 초과 시 차감만), 1회 사용. Uyo: Jv−1, hv+1, Mto(0,pN−1) shared OI. Q000: hv>=2.
- 코드 변경 없음 → suite/20 fixture 미실행 (baseline 665 / step30 diff 0 유지 주장 아님, 단지 미실행). 증거 json 2회 동일 8554CF78E21C0C49. 구현 fidelity 상승 없음, preflight/blockers 유지.
