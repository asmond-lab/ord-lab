# Action inventory audit (Step 23, 2026-11-09)

Generator: `ordr/action_audit.py` (`python ordr/action_audit.py <out.json>`), version `action_audit/1 (step 23)`.
Output: `scratch/step23/action_audit.json` (double-run identical, sha16 63eef5b2c31f03fa). Tests: `tests/test_action_audit.py`.

## Axes (kept separate)
- `candidate_kind`: source-side kind (player_choice, spell_cast, shop_purchase, ...).
- `impl_label`: code/catalog label (implemented / partial / unsupported / exposed / disabled).
- `fidelity`: audit judgement (full / partial / unsupported / unknown / passive / alias). `full` needs `full_evidence`; none qualifies now.
- source_groups (extractor regex hits) are `auto-candidate`, never verified. `complete_claim` = false; no completion %.

## Measured (this run)
- Source auto-candidates (recovered.j regex): chat_command 91 records (196 alias strings), spell_reaction 131, map_issued_order 58,
  event_registration 35, research_reaction 8, order_reaction 2, dialog_button 2; engine built-ins listed 10; sync registrations 29
  (CODE_LOAD/LADD/SAVE x4 each + CMBT_INDX = unknown).
- Audit families: 52 (partial 23, unknown 25, unsupported 4, full 0). Profiles: autonomous 49 families, compat 27, spatial_experimental 1.
- Probe rows 607 over 8 probe states (natural + labelled fixture); unclassified env families 0.
- Policy gaps (env mask allowed, action_supported False): `fuse` (legacy compat key), `recycle`, `quest:Q001/Q002/Q003/Q008/Q009/Q010/Q017` -> AUDIT ISSUE (not fixed this step).

## Why partial (examples)
- navi:UPo:2 긴급소집: catalog 'implemented', but Player(7) wildcard targets and FXo (:69773) +1 grants not modelled.
- exchange:A0CI: cost/roll/grant per Vio, but build phase only (engine mid-combat sync not modelled) and I009 item not modelled.
- trait:<spell>@<uid>: point cost + ability increments, but cast time/mana/cooldown not modelled.

## Limits
Dynamic registrations outside extractor regexes, engine default commands, sync payload variants, base SLK absent; families not
body-rechecked this step are `unknown` (shop/gamble/research/select/open/quest).

## Top priorities
1. Natural economy path (wood/h06C) blocks new choice effects in TRAIN (steps 20-22 evidence).
2. Re-audit 25 `unknown` families' bodies (map-evidence completeness) + fix 3 policy-gap families (quest swap / recycle / legacy fuse).
3. Combat/temporal: trait & KC cast time/mana/cooldown, bounty kill roll, mid-combat sync for exchange/navi.

## 2026-11-09 Step 30 정정 (현재 상태; 위의 step 23 기록은 역사값으로 보존)
- 현재 generator 버전 `action_audit/7 (step 29)`. 위 "natural + labelled fixture" 표기는 **틀렸다**: step 28 이후 autonomous probe 7종은 모두 TEST-ONLY `TestArithmeticRoll` fixture 위에서 돈다.
- probe rows 663 = autonomous `fixture:test-arithmetic-roll` / `roll_source='test-fixture'` 595행 + compat `natural` / `compat-unguarded` 68행.
- `production_integration`: TRAIN 1000–1004 production autonomous reset 5개 모두 **BLOCKED** (`InvalidSimulation`, shared OI out of range; ModuloInteger/int32 의미가 engine 의존). 자연 autonomous reset 성공 probe 없음.
- `policy_gaps=0`, coverage, probe_rows는 **fixture 조건부**이며 source-verified가 아니다. `rng_fidelity='blocked'`는 family fidelity(partial 25 / unknown 24 / unsupported 5)와 별도 축. 완성률 없음.
- 설계 경계: `ordr/action_audit.py`는 시험 모듈 `tests/test_wildcard_autonomy.auto_env`를 import한다(ordr 중 유일). audit는 검사 전용이며 학습/평가 env를 대체하지 않는다. 학습/평가 진입점은 `ordr/eval_preflight.require_eval_ready`로 차단된다(현재 전부 거부).
