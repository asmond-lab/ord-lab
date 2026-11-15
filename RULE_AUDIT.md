# ORDR 2.331 rule audit — consolidated report

Source of truth: `waves/ordr-2331-rules/unpack/` (unpack of `ORDR_S2_2.331[R].w3x`, 114758913 bytes).
Re-run: `python scripts/audit_rules.py` and `python -m unittest discover -s tests -p "test_*.py"`.

## Method

1. Presence: every `CitedRule` snippet must appear verbatim (UTF-8) in `war3map-recovered.j`.
2. Literals: timers, unit limits, spawn ticks, death decrement, easy-end branch.
3. Binary: `w3u`/`w3q` re-parsed by an independent reader in `scripts/audit_rules.py`, cross-checked against `ordr.objects`.
4. Round table: all 65 rounds compared against the `mv[]`/`hp[]` arrays, including spawn counts and boss composition.
5. Semantics: script functions read directly (tech effects via `war3map.wts`, kill gold, supply odds, story rewards, wisp income, victory/defeat, upgrades, recipes, procs).
6. Scenario tests: 171 tests, including `tests/test_rule_audit.py`, which fails if the audit fails.

## Status by system

| System | Evidence | Status |
|---|---|---|
| Citations (221 unique) | verbatim in `war3map-recovered.j` | VERIFIED (0 missing, 17 ambiguous positions) |
| Literals (12) | Gv=32, boss 60s, Xp 100/80/70/55/50, 0.5s timers, wp decrement, ffo==40 | VERIFIED |
| Binary core (22) | round-1 135 hp, boss-10 14500, h003 28/420, h00U 86/615, H0C4/H05M 42525/625, shop costs | VERIFIED |
| Round table (65) | `mv[]`/`hp[]`, boss composition, late extra boss | FIXED (rounds 55/60/65) |
| Difficulty limits | Lp branches → Xp, LATE_LIMIT 55/50; tech grants for all six difficulties | IMPLEMENTED |
| Boss defeat rule | `Q0o` only decrements lk; easy text "보스를 죽이지 못해도 패배하지 않으며" | FIXED (was a defeat) |
| Victory rules | easy at ffo==40, normal at ffo==50 with `not gp`, hard+ round-35 story deadline (9/11/12/13) | IMPLEMENTED |
| Starting deaths | `set wp[Aoo]=20` | VERIFIED |
| Tech modifiers | R00O armor +0.1, R00B hp −0.15 (easy), R00N/R00A (normal) | VERIFIED |
| Kill gold | formula + 25% roll, all rounds 1–65 and bonus | VERIFIED |
| Supply/gamble odds | 1/1000 ship, 50% commons, tO[0..12], h06F 10/50–3/5, H0AZ 500/4500–300/400 | VERIFIED |
| Story rewards (6) | completion handlers n000–n006, MVP, items, R01N marker | VERIFIED |
| Income NOT in a default run | door 20,000 / bell 3,000 / creep3 5,000 / Vio 5,000 / 클리크 3,000 / 모리아 3,000 / story 88,980 | DOCUMENTED (episode.INCOME_NOT_IN_DEFAULT; see FIDELITY_STATUS "Income coverage") |
| Story unit HP | solo techs plus Player(5) difficulty techs (easy ×0.45, normal ×0.55) | FIXED |
| Wisp income/pick | 2 per round rounds 2–50 (T0o) AND 51–66 (L0o :18889), 24/10000 ship, alternating least-count | VERIFIED (post-50 arm FIXED 2026-11-09) |
| Upgrades (40 ratx) | fields, applicability, bonus, costs, `greq` level-13 | VERIFIED |
| Recipes (267) | blocks, results/requirements in w3u, caster vs command path | VERIFIED (216 usable; 143 modeled by default) |
| Proc damage | h00P 800/400, h06X 1500000/375, h031 481250 + 192500 | FIXED (split) |
| Delegated procs (5) | h01Q, h01Y, h087, h0B7, h09K run projectile state machines | APPROXIMATE |
| Skills coverage | 1,408 units; no unsupported unit carries a nonzero `admg` | VERIFIED (bounds) |
| Shop stock | h0AK w+5/7; H0AW 3,500g+5 lumber, 15% success, wv pool | IMPLEMENTED (buy_h0aw; story-granted tickets) |
| Damage scale | 0.79+0.01×A11S = 1.0 at level 21 | VERIFIED (no effect on easy/normal) |

## Fixes applied

1. Rounds 55/60/65 composition: round 60 is boss+extra boss (2), rounds 55/65 are 35 normal + 1 extra boss (36).
2. Boss survival is not a defeat; survivors stay in the line and `iv` is never reset.
3. Story HP now includes the Player(5) difficulty techs (easy 0.45, normal 0.55 instead of 0.60).
4. Proc damage split into primary (target) and secondary (AoE action): h031 481,250 + 192,500.
5. Assumption text and A8 coverage corrected; baseline for TRAIN 1000–1002 regenerated with a note.

## Open unknowns (not invented, not silently dropped)

- H0AW stock: `Hx` starts at 0 and is raised only by `IUt`, which is called from eight achievement handlers
  (I4F, C5o, gtQ, Z4F, W2F, EoQ, fwt, r8F: secret-boss defeats) and by the 카지노 heritage setup (`PPo`, pv==1
  doubles the grant and the 이세계 mode doubles Hx). Story completions never call `IUt`; an earlier +1-per-story
  grant was removed. Neither the achievements nor the heritage choice are modeled, so Hx stays 0 and H0AW is
  unavailable in the simulator.
- Story-6 completion rolls `Mto(1,$64)<=5` and grants item $41493030 (AI00 -> A0KM, allied attack speed +10%, w3a Oae2=0.10); modeled and cited. The other four `myo` sites (AI01/AI02/AI03/AI10) are still not modeled.
- Five delegated procs (projectile state machines) use a single chance/damage/radius approximation.
- LCG state `OI` is seeded by `GetRandomInt(1,1000000)` in the map; the simulator's fixed seed is an assumption.
- Proc mitigation is now source-driven: armor applies only to procs whose map call site passes `DAMAGE_TYPE_NORMAL`
  (`aVo` :4479-4483 / `IHo` :5325-5329 forward the caller's damagetype; WC3 reduces physical damage only). 560 of
  701 `aVo` calls are `DAMAGE_TYPE_UNIVERSAL`. 54 modelled procs are UNIVERSAL, 10 NORMAL, 8 undecoded
  (tooltip-derived trait entries, still armor-scaled and listed in `tests/test_proc_armor_source.py`).
- Heritage (초기 항법): `PPo` has three branches (카지노 pv=1 disables h06B/h06C, 리스크헷지 pv=2 grants +2 rerolls,
  환전소 pv=3 disables h06D). The shop locks are modeled (`env.reset(heritage=1|2|3)`); the reroll counts (`Cv`) and
  the 이세계 Hx doubling are not modeled.
- Hidden quests (air / terrain-ignoring areas): nine targets are modeled as `hidden:<id>` actions gated on a
  `umvt=fly` (or A1BE) unit with each mission's own reward: creep1-3, seaking o02N, 황금 종 B005, 정의의 문 B004,
  영혼 해방 B008, 신속한 철거 n002 (round<9), 파괴왕 n00C (round<30). 패스트유니크 and 해군대장 저지 are sequenced
  objectives and stay unmodeled; so do the eight `IUt` achievement handlers other than C5o/fwt.
- Unit-combination quests: 28 codes registered (Q000-Q017, T000-T009); the seven 유닛조합 quests are modeled
  (Q001 A907, Q002 A0QH, Q017 A909, Q008 A07O+hero, Q009 A905, Q010 A906, Q003 types h067/h08O/H0BK) with
  `QUEST_SLOTS=3` and rewards e018 x1/x1/x2/x2/x2/x3 plus 5 lumber for Q017. The remaining quest codes
  (리사이클, 고고학자, 도박실패, MVP, 트리플/콰트로, 목재수집, 오늘만산다, 퀘스트 1-3) are not modeled because
  their conditions read item ownership or in-game counters the simulator does not track.

## Current measured performance

Easy, validation seeds 500–599, 100 episodes, `cited-route` + armor on, legacy policy:
clear 100/100, unit-count-0 (strict) 59/100 (`logs/eval_easy_20261107_213304_cited-route_on_52aaa34266f6.jsonl`).
The 90% unit-count-0 gate is not met; the gap is strategy, not rule coverage.

Train split (seeds 1000-1099), same config: clear 100/100, unit-count-0 (strict) 62/100 (`logs/eval_easy_20261107_213652_cited-route_on_cb71a96a5521.jsonl`). Both splits are measured with the two-pool item model: validation 59/100, train 62/100. The earlier 61/69 pair predates that correction and is no longer the current baseline.
(`logs/eval_easy_20261107_005444_cited-route_on_0a0a431385a5.jsonl`).

### Why strict unit-0 sits near 59/100 (updated 2026-11-06)
The failure mode is unchanged from the earlier 11/100 measurement: strict wins end with `final_count = 0` and
`deaths_left = 20` (no leak all game), while the losses end with a median of ~137 live line units and ~13 deaths left
(~7 leaks). What moves the number is the boss-40 clock, not a missing rule: 28 of 39 strict failures are boss-40 timeouts
where the last hit lands at t=59.4s against the 60s round budget with 0.7-5% of its HP left, and the cited boss HP
(2,900,000 x 0.85 = 2,465,000) matches the map, so the gap is engine-side damage, not a rule error. Current figures live
in FIDELITY_STATUS.md; this paragraph records the shape of the gap, not a rate.

## Changes since the last baseline (2026-11-06)
The OcF damage-gate rule and the search/recycle corrections change combat and reward flows, so the parity baseline
`scratch/replay_audit/env_baseline_train1000.json` was regenerated from the current simulator for seeds 1000-1002
(`deaths_left` 10/7/13, `max_count` 272/291/267). `scripts/audit_rules.py` remains green: 48 literal, 65 round,
43 binary checks.

## Engine-external evidence (step34, 2026-11-10)
These are the only sources outside the .w3x map and the recovered .j that the env relies on. The user approved
each one explicitly. Each is labelled `engine-external` wherever the code uses it. Full verbatim quotes and URLs:
`docs/engine-external-evidence.md`; machine-readable copy: `ordr/eval_preflight.py` `ENGINE_EXTERNAL_EVIDENCE`.

- **engine-external: PlaceRandomUnit draw model** (user decision t30, 04:00 KST). Sources:
  jassdoc common.j (https://github.com/lep/jassdoc/blob/master/common.j, commit 509c14dd), wc3c unit-pool thread
  (https://wc3c.hiveworkshop.com/showthread.php?t=97706) and Hive "random" thread
  (https://www.hiveworkshop.com/threads/random.286109/). Supported: weighted pick where weight scales linearly
  ("As far as I know" - hedged), the entry is not consumed (the map removes entries with UnitPoolRemoveUnitType),
  and the PRNG is one global engine stream that the map never seeds. Not established: the exact native stream or
  the SetRandomSeed internals. Model: an independent per-call draw over the full pool from the env's seeded rng.
  All of the map's adds use weight 1. Only the distribution is reproducible, not the per-seed sequence. The `rng`
  fidelity blocker is moved to `RESOLVED_BLOCKERS`. These are community sources, not Blizzard documentation.
- **engine-external: Blizzard.j ModuloInteger** (user decision 04:17 KST). The map calls ModuloInteger on 46 lines
  and never defines it. The current implementation follows canonical Blizzard.j (non-negative remainder). No
  behaviour change.
- **Q005 / Player(7) board scope** (user decision t30). The source of the RcF Player(7) target is the ISF :15993 board,
  which exists only in dx (isekai). Isekai needs Lp>=4 (:17827). The blocker is out of scope for EASY/NORMAL
  (`require_eval_ready(..., difficulty=EASY|NORMAL)` passes) and stays blocking for HARD and above, including
  NIGHTMARE and isekai.
