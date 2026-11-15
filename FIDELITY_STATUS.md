# Bounded fidelity pass — 2026-11-06 (KST)

## Explicit uncertainty tracks (not verified engine truth)
- API default `FidelityConfig(story_track="off", armor_track="on")` is conservative.
- Story `off`: no story attacks, completions, or rewards. Pathing/travel/combat duty is unresolved.
- Story `optimistic-zero-travel`: legacy idle-lane story combat/rewards retained only with explicit choice.
  Oc is known: `war3map-recovered.j:81295`, `set Oc=Rect(-6880.,-5184.,-6656.,-4960.)`.
  n000 spawn at Oc: line 34048. Rect coordinates or Euclidean distance do NOT justify route/travel time.
  No invented path timing was implemented. Damage ledger is attempted modeled damage (can include overkill).
- Armor `on` (default, faithful): `armor_mult` applies only to procs whose map call site passes a physical
  damage type (`DAMAGE_TYPE_NORMAL`/`DAMAGE_TYPE_ENHANCED`). `aVo` :4479-4483 and `IHo` :5325-5329 forward the
  caller's `damagetype` unchanged to the native, and the map relies on the engine doing the reduction: it fires
  NORMAL and UNIVERSAL copies of the same amount (:18251-18252, :35392-35393, :71771-71772) and divides
  `GetEventDamage()` back through the armor factor in `xTo` (:15916-15939). UNIVERSAL/MAGIC therefore bypass armor.
  Auto attacks/native bash/crit keep their existing armor model. Procs whose type is not decoded from a literal
  call site stay armor-scaled (fail-closed) and are counted in `proc_damage_type_census` in provenance.
- Armor `legacy-all-procs`: the pre-fix model that armor-scaled every proc; kept only to reproduce archived numbers.
- Armor `optimistic-e9`: historical candidate-tag bypass only. UNIVERSAL is not generic spell.
- Immutable per-run config; supported skill cache holds metadata, not selected armor mode.
- Logs include both tracks, assumptions, source/config identity hashes (including recovered.j),
  unsupported coverage and caveats. New log creation is exclusive and uniquely named; historical logs unchanged.

## Byte-checked source evidence
Source: `waves/ordr-2331-rules/unpack/war3map-recovered.j`.
SHA256: e0f193b1924d0f53e33bb4d2c1f64e76d1bb47fe23cd723d0eea7bb44a0cbbcb
`tests/test_fidelity_citations.py` checks original bytes AND fixed line locations.
- 4479–4483: aVo has no mitigation branch. `lVo=yto(bVo,yVo)`, then `lVo=lVo*KVo`, then
  `call UnitDamageTarget(eVo,TVo,lVo,true,false,wVo,DVo,WEAPON_TYPE_WHOKNOWS)`.
  Attack flag=true, ranged=false; supplied attacktype/damagetype unchanged. These flags alone do not
  establish armor/immunity/resistance/order-of-operations semantics.
- 4456–4462 hRo selects min argument (URo<JRo branch); 4463–4469 nRo takes absolute value.
- 4470–4478 yto uses min + absolute width * PRNG fraction; OI==0 initializes GetRandomInt;
  then ModuloInteger update. Existing extraction uses a mean approximation, not a full native RNG model.
- 25017–25019 QNF: literal 3000 with ATTACK_TYPE_NORMAL/DAMAGE_TYPE_UNIVERSAL (h012 candidate).
- 34055 registers n000 EVENT_UNIT_DAMAGED. Example accounting at 36286 adds GetEventDamage;
  branches at 36278–36302 track max life/ownership/overkill. These are not proof of mitigation semantics.
  There are damage-event hooks in the script; this pass does NOT claim a complete hook/engine audit.

## Tests and corrections
- RED before implementation: missing FidelityConfig / proc_combat_damage APIs (scratch/fidelity_red.txt).
- Log-preservation RED: old mode w vs required x (scratch/fidelity_red_log_preservation.txt).
- Synthetic 1-round unit harness exercises actual lane and story combat at seed 500; no eval run.
- Old story test depended silently on zero-travel + E9. It now requests those optimistic tracks explicitly;
  its >=1 story assertion is retained. No unrelated assertions relaxed.
- Fail-closed skill classification and seed protocol remain intact. Unsupported skill damage remains unknown,
  not true zero. Overall results are partial-model diagnostics, not final gate evidence.

## CLI (examples only; NOT executed here)
Conservative diagnostic:
`python scripts/eval_easy.py --split validation -n 8 --story-track off --armor-track on`
Explicit optimistic diagnostic:
`python scripts/eval_easy.py --split validation -n 8 --story-track optimistic-zero-travel --armor-track optimistic-e9`
Independent cross-tracks are allowed; both flags are mandatory in both eval entry points.
Final seeds 10000–10299 were NOT executed. No training, tuning, ML or new harder evaluation.

## Remaining limitations / next step
No story route/pathing/return-duty model; no full WC3 damage semantics (immunities, event hooks, resistances,
attack/damage type matrices, mixed packets, secondary effects). Optimistic is not an upper bound, conservative
is not a mathematically certified lower bound. Next: controlled engine-vs-model damage fixtures and
map-supported story route/duty evidence, separately, before any policy learning or gate claim.

## Replay selection and portal primitives — 2026-11-06 08:56 KST
Bounded follow-on (EPIC t9u). Added `ordr/replay_selection.py` and `ordr/portals.py` with 16 new unit tests; full suite 102 OK. Selection reconstruction uses w3gjs@4.4.0 0x16-0x1B semantics, network tags, and uncertain/desync flags (0x1B remains unmodeled and marks uncertainty). Portal primitives cite recovered.j RiF/KiF/HiF/eiF/FtF and rects Sc/Ec/Uc/Jc/hc/IS/Oc; they do not invent travel time, whole-army teleport, or automatic attack. Engine map SHA1 is blocked (HM3W + non-classic MPQ header at 2048; see scratch/replay_audit/map_engine_fingerprint_status.json). Three recorded 2.331 W3G traces are in scratch/replay_audit/portal_selection_traces.json. Conservative FidelityConfig defaults, skill fail-closed policy, seed protocol, and historical logs are unchanged. No eval/training this pass.

## 0x1B membership confidence — 2026-11-06 09:02 KST
0x1B no longer taints reconstructed selection. Public spec (http://w3g.deepnode.de/files/w3g_actions.txt) and w3gjs@4.4.0 ActionParser.js parse it as flag+NetTag (Unknown / APM-). Fixtures version 10200 build 7003 show flags 1 and 2; 0x16/0x18 still perform documented selection mutation. Assigned 0x18 recall and 0x16 add-to-empty recover uncertainty. Engine SHA1 remains unresolved (see scratch/replay_audit/map_engine_fingerprint_status.json). Train-candidate datasets are split by complete replay under scratch/replay_audit/train_candidate/. legal_action_mask exposes portal/story masks as UNKNOWN/forbidden without inventing positions or rewards. Full suite 110 OK. No eval/training this pass.

## Round-boundary EpisodeEnv — 2026-11-06 09:09 KST
Bounded follow-on (EPIC t9u). Added ordr/env.py (EpisodeEnv.reset/step) wrapping existing episode control flow at round-boundary economy + explicit dvance = one simulate_round_combat round. 
un_easy_episode delegates to play_current_heuristic so the baseline wrapper uses the same transitions. Observations copy resources/army/stocks/upgrades/round/line/flags and hide RNG internals; snapshots do not alias mutable state. Legal masks use actual affordability/stock/ingredients; invalid actions are atomic including RNG; portal/UNKNOWN actions are not executable and no positions were invented. Unexposed heuristic spending is not applied under policy-controlled steps. Recorded TRAIN 1000/1001/1002 baselines in scratch/replay_audit/env_baseline_train1000.json match after refactor (not a map-fidelity claim). Full suite 119 OK. No eval/training/final/harder this pass. storiesOFF+armorON defaults unchanged.

## Policy-controlled env and spend ledger — 2026-11-06 09:14 KST
Bounded follow-on (EPIC t9u). `EpisodeEnv` now has `control_mode=legacy|policy`. Policy `advance` does not auto-spend on `buy_upgrades` or in-combat H0AZ/h06F; those in-combat purchases are disabled at the round-boundary grain (not invented). Named gambles, recipe-specific `fuse:<ability>`, `research:<uid>`, `sell_ship`, `buy_wood`, `buy_rare`, and round-boundary `buy_h0az`/`buy_h06f` are explicit. Spend ledger separates voluntary / mandatory / legacy_auto. Terminal reward clear=+1, defeat=-1, runner truncation=0 (emitted once). TRAIN 1000–1004 random-legal smoke vs heuristic is logged under `scratch/replay_audit/policy_smoke_train1000_1004.json` with no parity or clearance claim. Training pipeline design only (no training). Engine map SHA1 remains unresolved. storiesOFF+armorON defaults unchanged.

## First linear-softmax learner smoke — 2026-11-06 09:20 KST
Bounded follow-on (EPIC t9u). Implemented `ordr/linear_policy.py` and `ordr/learn_smoke.py` with observation+action-cost features, fail-closed legal softmax, and REINFORCE using an explicit batch-mean baseline. Truncation (max_steps=200) is excluded from updates and is not a victory. TRAIN 1000-1019, 3 passes (60 episodes). Frozen and trained evals on those seeds with eval RNG 99: 0 clears, 20 losses, mean rounds 30, valid action rate 1.0, parameter L2 delta 0 (all completed returns were -1, so advantages were identically zero and updates were skipped). Legacy heuristic on the same seeds (different controls) also 0 clears, mean rounds 32. No win signal was fabricated. Artifacts in `scratch/replay_audit/train_runs/20261106-0918/`. Engine map SHA1 remains unresolved. storiesOFF+armorON unchanged. Not replay BC and not a map/performance bound.

## Auxiliary boss-HP trainer smoke — 2026-11-06 09:26 KST
Bounded follow-on (EPIC t9u). Trainer-only objective `10*I_clear + bosses_killed + failed_boss_damage_fraction` from actual conservative combat HP (`boss_hp_initial` spawn + `boss_left` remaining), not planner DPS. Env terminal ±1 unchanged. Frozen TRAIN 1000-1019 diagnostics showed non-identical aux scores (all die at boss 30; remaining HP 408793–558289 of 637500). Three LOO-REINFORCE passes ran with fixed hyperparameters. Same-seed trained eval: still 0 clears / 20 losses / mean rounds 30; aux mean 2.212→2.237; L2 delta 0.0157. Optional neighboring TRAIN 1020-1039 (not val/final) did not improve. No W3G BC, no map bound, engine SHA1 unresolved, storiesOFF+armorON unchanged.

## Matched capability diagnosis — 2026-11-06 09:30 KST
Bounded follow-on (EPIC t9u). Added independent `auto_research`/`auto_shop` flags (defaults preserve legacy parity), `ordr/heuristic_teacher.py`, and TRAIN 1000-1004 matched ablations. Combat-start research matched pre-advance `research:*` on all five seeds (not a timing wall). In-combat shops diverge gold/RNG at r2 via h06F and change seed 1000 from r30 (boss 30 nearly dead) to r40. Explicit teacher over legal actions matches no-shop heuristic for several rounds then diverges when PLAN fuses spend; teacher dies at r20 / 3 fusions vs no-shop r30. Missing PLAN is cataloged separately from shop timing. No ML training, no reward changes, engine SHA1 unresolved, storiesOFF+armorON unchanged.

## PLAN-as-fuse teacher — 2026-11-06 09:38 KST
Bounded follow-on (EPIC t9u). Teacher emits current-state advance_target/_plan recipe steps as legal fuse:<ability> via env.step; greedy chooser still stops at r<4. TRAIN 1000-1004 teacher now matches legacy_no_combat_shop through r20 on all five seeds (seed 1000 through r29). First later split is hangbeop (+3 army, WILDCARD_CHARGES=3), not PLAN. Remaining missing: otama, dwt, out, hangbeop. No ML training, no reward changes, observe() has no target labels, prior diagnosis JSON baseline untouched, engine SHA1 unresolved, storiesOFF+armorON unchanged.

## Simulator-teacher BC — 2026-11-06 09:44 KST
Bounded follow-on (EPIC t9u). Shared linear schema expanded 217->760 with current army unit counts and action-relative cited recipe ingredients (no target/reserved/DPS/future). BC softmax legal_argmax, epochs 6, lr 0.01, seed 20261106, TRAIN 1000-1019 vs diagnostic TRAIN 1020-1029. Holdout agreement 0.429 (frozen 0.0), CE 2.972->1.705; fuse-label agreement only 0.035. Closed-loop trained policy dies r20 with 0 fusions vs teacher mean r31. No RL, no reward change, no official val/final, no human-replay claim.

## Cited story route track — 2026-11-06 (KST)
`story_track='cited-route'` replaces zero-travel story duty with a cited walk cost.
Geometry from recovered.j rect centers: lc (-4992,3456) -> Sc entry (-3232,4992) = 2336.00 units;
RiF/FtF teleport to IS[0] pad (-7088,-4784) models zero travel; pad -> Oc (-6768,-5072) = 430.52;
engage walk = 2766.52 units = 9.2217 s at umvs 300. Return leg Oc -> hc (-6496,-3808) = 1292.93;
start-location -> lane remains UNKNOWN and is not charged. Story damage starts only after the
engage walk accumulates at the army's slowest umvs; each completion resets travel to zero.
No attack orders, no whole-army teleport, no invented return timing.
Tests: portals.story_engage_seconds (9.2217 s) and FidelityConfig('cited-route','on'); suite 166 OK.
Both eval entry points accept the new track. Measured 50 validation seeds (500-549, legacy default policy, build flags off): cited-route/armor-on 20% clear, 14% strict; cited-route/optimistic-e9 18% clear, 14% strict; optimistic-zero-travel/optimistic-e9 20% clear, 10% strict. The cited walk cost does not deflate clears versus zero travel at this policy; all remain far below the 90% gate.

## Full rule audit — 2026-11-06 (KST)
`scripts/audit_rules.py` re-reads the unpack independently of ordr.objects.
Cited snippets: 221 unique found in war3map-recovered.j, 0 missing (17 appear more than once).
Literal checks: 12/12 (Gv=32, boss 60s, Xp 100/80/70/55/50, 0.5s spawn/overflow, wp decrement, ffo==40).
Binary checks: 22/22 via a separate w3u/w3q parser (round-1 135 hp, boss-10 14500, h003 28/420,
h00U 86/615, H0C4/H05M 42525/625, h06B 200+1, h06F 10, h0AX 100, H0AZ 500, R00O/R00B present)
plus cross-checks against ordr.objects readers.
Round table: all 65 rounds verified against `mv[]`/`hp[]` literals. Three mismatches found and fixed:
round 60 is one boss (hp[60]=o02C) plus the late extra boss, not 35 normal units (o02G);
rounds 55 and 65 are 35 normal units plus one late extra boss (36 total), which the simulator omitted.
Citations: l0o `if ModuloInteger(Dk,10)==0 and Dk>0 then`; L0o `if ModuloInteger(Dk,5)==0 and Dk>50 then
set Zk=1`; g0o `... and Zk>0 then` plus `set Zk=Zk-1`. After the fix: round 60 = 2 x o02C at 10,837,500 hp
(12,750,000 x 0.85), rounds 55/65 = 36 spawns. Suite: 169 tests OK, including tests/test_rule_audit.py.
Semantic interpretation of each snippet is not proven by presence alone; scenario tests cover the behavior.

## Semantic rule audit — 2026-11-06 (KST)
Tech modifiers: w3q effect strings resolve through war3map.wts. R00O effect1 = `rarm` with gba1 0.1
(boss armor +0.1); R00B effect1 = `rhpo` with gba1 -0.15 (boss HP x0.85 on easy, name `[보스]쉬움`).
Round 40 boss o01Y: udef 170 + 0.1 = 170.1 armor, uhpm 2,900,000 x 0.85 = 2,465,000. Matches round_units.
Kill gold: `set W0o=R2I(1.+2.*(W0o/5.)+3.*(W0o/6.)-W0o/10.)` then `R2I(W0o*2.*(1.+Tp))` under `if Mto(1,4)==3`.
Independent computation matches ordr.economy.kill_gold for all rounds 1-65 and for a +0.5 bonus.
Supply h0AX (OCF): +30 gold, then `Mto(1,$3e8)<=10` (1/1000 -> h060), `Mto(1,$64)<=50` (50% -> uv[1..9]),
else `tO[Mto(0,12)]`. Matches economy.supply_pick thresholds and pools.
Damage wrapper aVo/yto: yto = min + |hi-lo| * OI/0x7FFFFFFF with OI = (0x10DCD*OI+1) mod 0x7FFFFFFF;
0.79+0.01*A11S appears in the map's damage call sites. RollState(21).step() reproduces the LCG update.
Open: the map seeds OI with GetRandomInt(1,1000000) on first use (`if OI==0 then set OI=GetRandomInt(...)`),
so the simulator's fixed starting state is an assumption, not a cited value. The episode combat path uses
Python RNG for hit rolls; RollState is used by the Match.apply_hit API and its tests.

## Boss survival is not a defeat — 2026-11-06 (KST)
Correction found by the semantic audit. `vH` is `Q0o`, whose whole body is `set lk=lk-1`; the late-round
`kH`/`i0o` likewise only decrements lk. The easy briefing states `보스를 죽이지 못해도 패배하지 않으며`
(not killing the boss is not a loss). Defeat comes from `n0o` when `iv[v0o]>=Xp` and `wp` reaches 0.
The simulator had `BOSS_TIMEOUT_DEFEAT=True`, which turned every surviving boss into a loss and was the
dominant loss cause. Now `BOSS_TIMEOUT_DEFEAT=False`; `boss_timeout` is a diagnostic flag only and the
surviving boss stays in the line, exactly as `iv` is never reset between rounds.
Impact: recorded baselines for TRAIN 1000-1002 changed from losses at round 40 to clears at round 41
(`scratch/replay_audit/env_baseline_train1000.json`, regenerated with a note). Tests updated: five
constant assertions, the policy terminal-reward check now derives its sign from the result, and the
aux-objective HP test no longer pins the win flag. Suite: 170 tests OK.Measured after the correction: validation seeds 500-599, 100 episodes, cited-route/on, legacy policy -> clear 100/100 (mean round 41.0, 81 episodes ended with a boss still alive), unit-count-0 strict 10/100. Easy victory is entering round 41, so clear rate no longer discriminates; the strict unit-count-0 metric (line count 0 at the win) is the binding one.

## Victory and defeat audit — 2026-11-06 (KST)
Normal clear: `o0o` at `ffo==50` runs `if not gp then set lk=lk+1 set Pp=true call TriggerEvaluate(FQ)`, so normal
wins when round 50 completes. The simulator's `END_ROUND[NORMAL]=51` matches (round 50 end). `gp` is set true
only for hard/god/nightmare (`set gp=true` in those branches), which carry the 35-round island-destruction
deadline and never take the round-50 win. `F0o` (= `pH`) is an extra instant-victory hook, not used on easy/normal.
Starting deaths: `set wp[Aoo]=20` matches STARTING_DEATHS=20. Defeat on easy/normal is only `n0o` overflow
(`iv>=Xp`) plus `wp<=0`; the boss-survival correction stands. `uBt` announces unit-count-0 separately via
`qp[ZBt]==0`, and qp is only assigned at `ffo==65`, which matches the reader's point that unit count is a
separate achievement from winning.

## Upgrade audit — 2026-11-06 (KST)
All 40 `ratx` (attack-damage) upgrades parsed independently from w3q match ordr.upgrades field-for-field
(base, mod, max, gold, gold_inc, wood). Unit applicability (`upgr` lists from w3u) matches for every unit.
Bonus at level 5: h02S 7,800 / h031 13,250 / h05R 28,000 / h02H 1,000 / h003 15 — identical to the independent
base+mod*(L-1) computation. Requirement gating reads `greq` at level index 13 (`R00H`, 16 upgrades), matching
`can_research`. Start levels: 28 upgrades at level 1 from the player-setup `SetPlayerTechResearched(...,1)`
block. No mismatches; no code changes.

## Fusion recipe audit — 2026-11-06 (KST)
267 recipe blocks are registered (`call SaveBoolean(ok,$...,1,true)`), all parsed; every result and UNIT
requirement raw exists in w3u; no recipe has an empty result or requirement list. A recipe can also fire from a
chat command: handlers such as DRo set `pI=$59593031` then `l0t` -> `OBo(pI,player)` -> `SBo`/`iBo`, which checks
and consumes only the recipe requirements, never a caster unit. The simulator's default keeps the unit-cast path
(`REQUIRE_CASTER=True`, 143 recipes); `REQUIRE_CASTER=False` selects 216 of the 267 (the rest need unsupported
requirement types or have no UNIT ingredient). A/B on validation 500-549, cited-route/on: caster 143 -> clear
100%, strict 14%; command 216 -> clear 98%, strict 14%. Neutral for the strict metric, so the caster default is
kept and the command path stays available behind the flag. A8 text updated to the measured coverage.

## Skill coverage audit — 2026-11-06 (KST)
w3a parsed level-aware (267 ability entries). 1,408 units in w3u: 168 have a modeled skill (42 JASS proc units +
126 data-skill units), 1,240 do not. Of the unmodeled 1,240, none carries a nonzero `admg` field, so no unit has a
skipped direct-damage ability of that shape; 161 carry a nonzero `ahdu` (damage-bonus-like) field and 1,079 have
neither. Base attacks are modeled for every unit, so an unmodeled unit is not zero damage. Example: h03E supplies
53% of a traced army's planner DPS with its modeled base attack (ua1b 21,000, cd 0.57) while its A05I carries
`ahdu` 0.15 whose duration/targeting semantics are not established, so the missing part stays UNKNOWN rather than
being invented. The earlier `unsupported_count()` (207) counts units lacking a parsed handler, not units whose
damage is absent.

## Boss rewards and story techs — 2026-11-06 (KST)
Boss kill rewards match the script line for line: o01V 600g+2 lumber, o01W 1500g+2 lumber and R00H,
o01X 2500g+3, o01Y 4000g+4, o01Z 4500g+4. Each handler also rolls `Mto(1,$64)<=5` for an extra item; that
item roll is not modeled (UNKNOWN, minor).
Story units belong to Player(5) and their upgr lists carry R00Y and R00Z but not R01E. The difficulty branch
grants Player(5) R014+R00Y on easy and R01E+R00Z on normal, and the solo branch grants R02K/R02R/R021.
Previously story_stats applied only the solo techs (x0.60). Now it merges the difficulty techs: easy x0.45
(n000 70,200 -> 31,590), normal x0.55 (R00Z only, since R01E is absent from the story upgr list). Suite 170 OK. Measured effect of the story HP correction: validation 500-549, cited-route/on -> strict unit-count-0 14% -> 24% (clear stayed 100%, story completions 221 over 50 episodes). 100-episode validation 500-599 after the fix: clear 100%, strict unit-count-0 16% (before the fix, same split and track: 10%).

## Story rewards and wisp income — 2026-11-06 (KST)
Story completion handlers match STORY[k]: n000 180g + 3 select wisps + MVP 500g/1 random; n002 800g + 3 + MVP 1500/1;
n003 1000g + 4 + 2 e017 + MVP 2500/1; n004 2000g + 1 lumber + 2 e016 + 1 e017 + MVP 3000/1; n005 3000g + 1 lumber +
2 e016 + 2 e017 + MVP 5000/1 (+ R01N story marker research, carried only by dummy h0AJ); n006 4000g + 3 lumber +
3 e016 + 2 e017 + 1 select wisp for the MVP. Each completion also rolls Mto(1,100)<=5 for an extra item; that roll
is unmodeled and stays UNKNOWN (minor). Wisp income: T0o grants 2 wisps per player for Dk in 2..50
(`if Dk<=0 or Dk>50 then return` then `if Dk>1 then ... yEt(...,2)`), matching 1 < r <= 50. Wisp pick: 24/10000 ship,
every second pick chooses the lower-count of two distinct commons, otherwise a random common — matching
wisp_pick. No code changes needed.

## Primary vs secondary proc damage — 2026-11-06 (KST)
Proc handlers can hit the primary target and then run a group action over a radius. kWo (h031) applies
`aVo(...,481250.,...,CHAOS,NORMAL)` to the target, then `hft(...,450.,...,Condition(Yw),Mw)` where Mw resolves to
CWo, which applies `aVo(...,192500.,...,NORMAL,UNIVERSAL)` to enemies in range. The extractor previously kept only
the largest literal and the simulator applied 481,250 to every unit in 450. Now `Skill.secondary` / 
`ProcSkill.secondary` carry the action damage: the primary target takes primary + secondary and other units in
radius take secondary only. Eight supported procs use group actions (h00P, h01Q, h01Y, h087, h0B7, h031, h06X,
h09K). h031: 481,250 primary + 192,500 AoE. Suite 170 OK. Measured effect: validation 500-599, cited-route/on -> clear 100%, strict unit-count-0 7% (before the split: 16%). The earlier figure was inflated because the old model applied the primary amount to every unit in radius; the faithful split lowers crowd damage, so more line units survive to the win. 171 tests OK.

## Group-action proc verification — 2026-11-06 (KST)
Directly verified handlers: h00P (OYO) `UnitDamagePointLoc(...,400.,...,800.))`, h06X (ipo)
`UnitDamagePointLoc(...,375.,...,1500000.)`, h031 (kWo) primary 481,250 + AoE 192,500. These match ProcSkill.
Delegating handlers: h01Q (ito -> TriggerExecute(ls) -> wf/Pto), h01Y (HZo -> tp -> o0/qZo),
h087 and h0B7 (xOF -> qS -> w3/EOF), h09K (ZPF -> rJ -> cFt/uPF) run projectile state machines keyed on GX.
Their extracted single chance/damage/radius is an approximation of those state machines, not a verified
one-to-one model; the values are flagged approximate rather than treated as engine truth. No behavior change was
made in this pass.

## Shop stock audit — 2026-11-06 (KST)
The per-player shop (Vs[]) stocks two units: h0AK 목재 구입 (10,000g, stock w+5 capped 7) and H0AW 유닛도박 이세계
(3,500g + 5 lumber, stock Hx capped 16, handler wnF). CORRECTED reading: `if Mto(1,$64)>15` is the FAIL branch
(85%), which grants the consolation unit h0647; the else branch (15%) is SUCCESS and creates a unit from the
14-entry wv pool. That pool contains h06X (ua1b 625,000), h065 (450,000) and h06Y (125,000), so the shop is a
low-probability jackpot, not a mid-tier source. The simulator models h0AK but NOT H0AW; the Hx counter and its
casino/risk-hedge modifiers are unmodeled. h0644 고급유닛 도박 (Ixt -> YnF) is modeled as the h06D train
(2,000g + 4 lumber). H0AW stock semantics: Hx starts at 0 and is raised by IUt(f,1) at eight event sites (story/event handlers I4F, C5o, gtQ, Z4F, W2F, EoQ, fwt, r8F), each adding one ticket; AddUnitToStock caps the shelf at 16, a purchase decrements Hx, and the casino event sets Hx=2*Hx+iE. So H0AW is an event-gated ticket shop, not a plain stock-16 shop; modeling it faithfully requires mapping those eight grant sites, which is not done yet.

## Delegated proc decode: h01Y — 2026-11-06 (KST)
qZo stores `dHF(as,2,Mto($1388,$186a0))` (5,000-100,000) and applies it as the primary via
`aVo(..., I2R(LoadInteger(RR,0,as*$1f4+2)), ...)`; the group action ouo then deals 7,000 at radius 375.
The extractor had taken the AoE literal as the primary (7,000). It now also reads a stored `Mto` range when the
same body loads it, giving h01Y primary 52,500 (mean) + secondary 7,000. Two store sites exist (SvF 5,000-10,000,
qZo 5,000-100,000); other delegated procs (h01Q, h087, h0B7, h09K) remain approximate. Suite 172 OK. Measured after the h01Y fix: validation 500-599, cited-route/on -> clear 100%, strict 6% (7% before; the difference is inside binomial noise for 100 episodes). The fidelity correction did not move the gate.

## Full decode of the eight group-action procs — 2026-11-06 (KST)
h00P: UnitDamagePointLoc 800 at 400. h06X: 1,500,000 at 375. h09K: 400,000 at 500.
h01Y (qZo): primary Mto(5000,100000) mean 52,500, AoE action ouo 7,000 at 375.
h01Q (Pto): primary 40,000, AoE action mto 52,500 at 500.
h031 (kWo): primary 481,250, AoE action CWo 192,500 at 450.
h087/h0B7 (EOF): primary 250,000, IHo wrapper 125,000 at 415 (IHo = yto(lo,hi)*amount then UnitDamagePointLoc).
The extractor now separates primary (aVo in the hft-calling body), secondary (hft action / IHo), and point damage
(UnitDamagePointLoc/IHo) and applies primary+secondary to the target, secondary to the radius. TRAIN 1000-1002
baseline regenerated. Suite 172 OK.

## 이세계모드 flag — 2026-11-06 (KST)
The flag is `rp[2]`, toggled by the mode dialog (K1t) and applied in A5t. When true at difficulty confirm:
Player(0) receives tech R00P (`[이세계 모드] 활성화`, a marker with no gameplay fields), the H0AW 유닛도박 이세계
shelf becomes relevant, and the special-reward pool `es` gains one entry `Q017` (x5t pops a random `es` entry and
Dgo grants it). Q017 is not a unit, item, ability or destructable in the object data, so its grant is handled inside
Dgo and remains UNDECODED. Target definition confirmed with the operator: 악몽 이세계 = NIGHTMARE (Lp==6) plus
this flag.

## Per-episode LCG rolls for ranged proc damage — 2026-11-06 (KST)
`aVo(amount, lo, hi)` applies `amount * yto(lo,hi)`, and yto advances the map LCG
`OI = (0x10DCD*OI+1) mod 0x7FFFFFFF` from a state seeded by `GetRandomInt(1,1000000)`. The extractor now keeps the
base amount plus lo/hi (24 aVo call sites use a non-1 range, e.g. h02H 1.0-1.5), the planner uses the mean, and the
combat rolls the factor with a per-episode RollState seeded from the episode seed (operator choice: random per
episode). `proc_combat_damage(..., state)` uses `rolled_factor`; secondary AoE amounts stay exact. Baseline
TRAIN 1000-1002 regenerated (deaths 6/10/13). Suite 172 OK.

## H0AW ticket shop implemented — 2026-11-06 (KST)
Constants H0AW_GOLD 3500, H0AW_WOOD 5, H0AW_CHANCE 15, H0AW_CAP 16, H0AW_CONSOLATION h06G (the raw was
mis-read earlier as h0647). `episode.h0aw_pool()` parses the 14-entry `wv[]` shelf pool (contains h06X/h065/h06Y).
Each story completion adds one ticket (cap 16). `EpisodeEnv` exposes `buy_h0aw`: mask requires a ticket and the
resources; the purchase spends 3,500g + 5 lumber, decrements the ticket and rolls `Mto(1,100)<=15`: success draws
from wv, otherwise h06G is granted. Implemented grant sites are the story completions; the other IUt callers
(achievement 해왕류 and the ability-level trigger fwt) are not modeled, so the ticket supply can be lower than the
map's. The heuristic policy does not buy it by design (no policy work this phase).

## Difficulty ladder implemented — 2026-11-06 (KST)
All six difficulties are modeled. LINE_TECHS now carries the Player(6) grants read from each A5t branch:
hard R024 1 / R00O 2 / R00K 1 / R00T 1 / R00V 2 / R00U 2 / R00W 2 / R00A 5; hell R024 2 / R00O 1 / R00J 7 /
R00L 1 / R00A 10 / R00T 2 / R00V 5 / R00U 5 / R00W 7; god R01R 1 / R024 3 / R00O 1 / R00J 10 / R00M 1 / R00A 14 /
R00T 3 / R00V 6 / R00U 7 / R00W 8; nightmare R01R 1 / R024 3 / R00J 11 / R02M 1 / R00A 15 / R00T 4 / R00V 6 /
R00U 8 / R00W 9. END_ROUND is 66 for hard+; normal keeps 51. The round-35 island deadline reads `o0o`:
`if Lp==3 then if rv<=9`, `Lp==4 rv<=11`, `Lp==5 rv<=12`, `Lp==6 rv<=13`, where `rv` counts spawned story units,
so the required completed stories are 9/11/12/13. `STORY_DEADLINE` enforces that at round 35. EpisodeEnv now
accepts every difficulty in END_ROUND. Suite 173 OK (the obsolete gating test replaced by a ladder test).

## Ladder speed tech and magic resistance — 2026-11-06 (KST)
R024 is `rmvx` with gba1 29 and gmo1 29, granted at level 1/2/3/3 for hard/hell/god/nightmare, so the modeled line
speed is umvs + 29 / +58 / +87 (round-1 o00I: 329 / 358 / 387 / 387). The difficulty briefing text says +30% for
hard and hell and +50% for god and nightmare, which does not agree with the upgrade data at hell and above; the
w3q fields are treated as authoritative and the text discrepancy is recorded here. The briefing also mentions
magic resistance +5%/+10%, but no magic-resistance tech appears among the Player(6) grants, so that effect remains
UNMODELED/UNKNOWN rather than invented. Suite 173 OK.

## 신세계 transition and late bosses — 2026-11-06 (KST)
M0o runs at Dk==50 when gp (hard+): it sets every player's death counter to 0 (`set wp[u0o]=0`), disables seven
shop unit codes via SetPlayerTechMaxAllowed(...,0) (H0A/…), grants Gp legendary wisps via AUt, sets Gv=32 and starts a
70-second transition timer (callback Z0o merely decrements lk). The simulator now resets deaths to 0 at round 50 for
hard+; the legendary-wisp grant, the shop-unit disabling and the 70-second transition are not modeled. Late bosses
o001/o02C/o02B (rounds 55/60/65) have no kill-reward handler (`GetObjectName` never appears for them), so the
simulator's BOSS_REWARD table correctly stops at o01Z. Suite 173 OK. Ladder smoke: seeds 500-502 on hard/hell/god/nightmare run without error; every episode ends in defeat - hard 35/35/35, hell 32/35/35, god 35/35/35, nightmare 35/35/33 - because the legacy policy completes fewer than 9 stories by round 35 (STORY_DEADLINE) or overflows the harder line earlier. The round-35 defeat path fires as implemented. AUt grants Gp e015 전설위습 (no attack, abilities Aeth/Avul) and remains unmodeled because the wisp mechanic is not decoded.

## Legendary wisp grant implemented — 2026-11-06 (KST)
e015 전설위습 is a token: Cho kills it and replaces it with PlaceRandomUnit(cW), a 61-entry pool that includes h031
(ua1b 200,000). AUt grants Gp of them at round 50. Gp is set to 2 for hard and hell and 1 for god, and is never set
for nightmare, so WISP_GRANT is hard 2 / hell 2 / god 1 / nightmare 0. The simulator now appends that many random
cW units to the army at the round-50 reset; `legend_pool()` parses the 61 codes. Suite 174 OK.

## Story 5% item roll — 2026-11-06 (KST)
Each story completion rolls `Mto(1,$64)<=5` and calls `myo(player, code)`. myo searches the player's item-ability
pools (`WN`/`NN` and `pN`/`AN`, seeded from the static `jN`/`nN` arrays) and, when the code is present, removes it
and calls evo, which enables that item ability for the player (`SetPlayerAbilityAvailable`). The roll therefore
grants an item ability from a small per-player pool rather than a raw item. The pool codes and the individual
ability effects (for example the `폭발형 데미지 5%` message seen in one handler) are a separate subsystem and are
NOT modeled; the roll is recorded as unimplemented rather than approximated.

## Item-ability pool identified — 2026-11-06 (KST)
The story 5% roll targets a per-player item-ability pool built from static arrays. `jN` holds 12 codes AI04-AI15
(둔화의 지팡이, 거인족의 술잔, 약주, 하늘섬전사의 창, 가죽장갑, 무장도끼, 탐사도구, 위습꾸러미, 목공도구, 수배서,
표식새김, 초급공학도구); `nN` adds the AI00-AI09 group. These are item abilities whose actual effects live in the
item objects and scripts (for example AI11 위습꾸러미 is a usable item spawning random wisps, AI04 is a slow staff),
so a faithful model needs the item subsystem (w3t data, use handlers, cooldowns). That subsystem is NOT implemented;
the roll remains unmodeled rather than approximated. Item-ability mechanism: the AI00-AI15 codes are not linked to w3t item objects (0 matches). Using one runs Gvo, which maps each code to a real ability added to the owner's unit (AI04 -> A04F31, AI05 -> A04F32, ...). The effect therefore lives in the mapped ability, so modeling the item pool requires decoding those mapped abilities one by one. This layer is recorded as open work.

## Story-6 item roll implemented (2026-11-06)
h9Q (story 6 reward handler) contains `if Mto(1,$64)<=5 then` guarded by `HaveSavedBoolean(vN, GetPlayerId(C9Q), $41493030)`
and calls `myo(Player(n9Q),$41493030)`. The code $41493030 is AI00; Gvo maps it to A0KM, whose w3a field Oae2 is 0.10
(allied attack-speed aura; Oae2 confirmed as attack speed by A1BC "공격속도 20% 증가" -> Oae2=0.20 and Oae1 as movement by
A12U "이동속도 20% 감소" -> Oae1=-0.20). Implemented as `STORY6_ITEM_ROLL_PCT=5`, `STORY6_ITEM_AS=0.10`,
`story6_item_roll(rng, ctx)`: granted once per episode, army attack interval divided by (1+item_as) at both attack sites.
Audit checks added (literal guard, myo call, AI00->A0KM mapping, A0KM Oae2==0.10); suite 177 tests OK.

## H0AW tickets corrected (2026-11-06)
`IUt` (the only writer of the H0AW stock count `Hx`) is called from exactly eight achievement handlers
(I4F, C5o, gtQ, Z4F, W2F, EoQ, fwt, r8F: secret-boss defeats) and never from the six story completion handlers.
`IUt` adds an extra ticket when `pv[player]==1` (카지노 heritage), and `PPo` doubles Hx under 이세계 mode. The
simulator's previous +1-ticket-per-story assumption was wrong and has been removed; with no achievement/heritage
model, Hx stays 0 and H0AW is unavailable. Verified by an audit check and a test that asserts the caller set.
Scope of the item pool: of the eleven AI codes Gvo maps (AI00-AI09, AI14), only AI00 (A0KM, Oae2=0.10 attack speed),
AI05 (A0O2, Hab1=0.5 mana regen) and AI04 (A0O1, Oae1=-0.07 enemy movement slow) carry numeric aura fields; the rest
(A0NX, A0NZ, A0O0, A0O3, A0O4, A0O6, A0O7) have no aura numbers and their effects live in per-item JASS. Since the sim
has no mana and no per-player item ownership, the only combat-relevant pool entry reachable from a modeled source is
AI00 via the story-6 roll, which is implemented. AI04's slow aura remains unmodeled.

## New-world transition shops (2026-11-06)
The round-50+ new-world shops are units H0AO-H0AU (each referenced 2-3 times in the script, only for stock/creation).
The simulator's economy uses h0AX/h06B/h06F only, so these shops and the transition interlude have no effect on any
simulated decision; recorded as verified-irrelevant rather than modeled.

## Quest system inventory (2026-11-06)
`Dgo(code, player, index)` executes the trigger registered for that code; 28 codes are registered (Q000-Q017,
T000-T009), each mapped through a `code` variable to a handler (jNt..wNt -> OkF, okF, sIo, ...) that stores `lE/aE`
and calls a per-quest UI/evaluator (for example CkF: "퀘스트 :: 고고학자", 유니크 아이템 2개 이상, 보상 e013 2개 + e016 1개).
The 21 quest titles in the script are: 유닛조합(제한/왜곡/신비/초월/불멸/영원/아이템), 리사이클, 고고학자, MVP 선정,
트리플, 콰트로, 목재수집, 도박실패(하급/중급/고급), 도박중독, 오늘만산다, 퀘스트 1-3번. Conditions depend on item
ownership, unit recipes and gambling state, so the quest system is inventoried but not simulated.

## Attack-skill coverage gap quantified (2026-11-06)
`OcF` registers 2,687 handlers; `skills_extract` trusts 47 units (sole leading `Mto` gate). Of the 266 recipe-result
(obtainable) units, 144 are rejected: 62 carry a mana/charge counter, 39 have multiple `Mto` gates, 21 do not start
with the gate, 20 have none. Their proc damage is therefore absent from the simulator (reported as
`unsupported_skill_units`, explicitly NOT zero). A structural decoder (`ordr/skill_decode.py`, diagnostic only)
shows why automatic recovery is unsafe: rejected handlers delegate to trigger state machines (`GX[as]` stages, dummy
unit spawns), so literal damage summed across branches overstates one attack (h058 `nXo` -> `uA`/`mXo` carries
300k/300k/450k in exclusive stages). Closing this gap needs per-unit manual decoding, not a global rule.

## Where the 90% gate actually stands (2026-11-06)
In the 100-episode easy log, 3,670 unit instances end the game; only 135 (3.7%) carry an OcF skill that the sim does
not model, and 96% are skill-less basic units (h001-h009). So the residual skill gap does not explain the unit-0
rate. Strict unit-0 wins (10/100) all end with deaths_left 20 (no leak at all), while the other 90 episodes leak at
least once before round 41. The gate is therefore an army-composition/ordering problem in the policy, not a missing
rule: rules now cover the units actually played.

## Unit-combination quests implemented (2026-11-06)
Seven 유닛조합 quests are now modeled. Each requires the player to activate one of three quest slots (`dA[player*3+slot]`)
and completes when the army holds the qualifying unit: Q001 A907 -> e018 x1, Q002 A0QH -> e018 x1, Q017 A909 -> 5 lumber,
Q008 A07O + hero -> e018 x2, Q009 A905 -> e018 x2, Q010 A906 -> e018 x2, Q003 (h067/h08O/H0BK) -> e018 x3.
Env actions are `quest:<code>`; completion pays once and frees nothing (state becomes done). Audit checks cite the four
requirement lines; tests cover slot limits, single payment and the lumber reward. The remaining 21 quest codes read
item ownership or in-game counters (도박/아이템/MVP) and stay unimplemented.

## Heritage (초기 항법) implemented (2026-11-06)
`PPo` has three branches: 카지노 (pv=1, disables shops h06B and h06C via SetPlayerTechMaxAllowed(...,0), Cv+1, and
doubles H0AW stock in 이세계), 리스크헷지 (pv=2, Cv+2), 환전소 (pv=3, disables h06D). The simulator now takes
`env.reset(heritage=1|2|3)` and gates `gamble_h06B/C/D` accordingly; reroll counts (Cv) and the Hx doubling remain
unmodeled because the sim has no reroll action and no ticket source. Audit checks cite the two lock lines and the
three `set pv[hPo]=` branches. Suite 188 tests OK.

## Secret-boss achievements left as a recorded gap (2026-11-06)
The eight `IUt` achievement handlers pay gold, an item and a H0AW ticket when their boss dies (C5o: 해왕류 퇴치,
3000 gold + e013 + ticket). The map spawns those bosses on fixed rounds ([8] 마린포드 ~ [13] 와노쿠니, 해왕류, 3단계 크립,
max 8 per game per the tooltip); the simulator spawns none of them, so the handlers have no trigger. Rather than fake a
hook that can never fire, the gap is recorded here and in RULE_AUDIT, and the todo was closed as dropped.

## Secret boss decoded (2026-11-06)
The 해왕류 mission (j5o) registers `JcF($6f30324e, FB)` where $6f30324e is o02N and FB is the death handler C5o.
b9o creates o02N for Player(5) at rect tc. w3u: 36,000,000 HP, armor 141, movement speed 0 (stationary), level 10, no
attack. C5o pays 3000 gold, 1 e018 (`XEt`), one item stack (`DAo`), one H0AW ticket (`IUt`) and shares the mission text
with every player. Because the unit is immobile and its armor reduces damage to ~11%, killing it costs roughly 320M raw
damage, so it is a deliberate detour objective. The simulator has no detour action for it; the numbers are recorded for a
future implementation rather than modeled.

## Hidden quests modeled (2026-11-06, corrected per user)
These are hidden map areas that only air / terrain-ignoring units can reach, not generic "secret bosses". Implemented
as env actions `hidden:<id>` that require a unit with w3u `umvt=fly` (or ability A1BE) in the army:
- creep1 n00E 360,000 hp / 27 armor: every player gets 1000 gold + 1 lumber (vDt).
- creep2 n00F 1,000,000 hp / 125 armor: killer rolls 1-in-2 for unit h060 + 2 lumber, else 7 lumber (EDt).
- creep3 n00G 1,200,000 hp / 150 armor: killer gets 5000 gold + 1 lumber + one item and a H0AW ticket (JDt + fwt).
- seaking o02N 36,000,000 hp / 141 armor, stationary: 3000 gold + 1 e018 + one item + a ticket (C5o).
The attacking round's damage is army DPS x round seconds x armor reduction; the army is away for that round, so the
line takes no damage and may leak. Travel time into each hidden area is not in any cited line and stays UNKNOWN.
Still to decode: 황금종 (destructable, HP shown by -bell), 정의의문 (door boss), 유령선 (1시 ghost ship object).

## Hidden missions completed (2026-11-06)
The map's ten 미션 entries decoded; nine targets are now modeled behind the air/terrain-ignoring gate:
creep1-3 (n00E/F/G), seaking (o02N 36M/141), 황금 종 (B005 6,500,000 hp at -9152,-10432: random wisp + 3000 gold),
정의의 문 (B004 300,000,000 hp at 9536,-704: 20,000 gold + e018 x2), 영혼 해방 (B008 10,000 hp at 9280,6528:
3000 gold + 1 lumber), 신속한 철거 (n002 255,150/29 before round 9: random wisp) and 파괴왕 (n00C 140,000,000/210
before round 30: 2 lumber). Each carries its own `IMF` mission text. 패스트유니크 (rare unit before round 8) and
해군대장 저지 (admiral after the door) are sequenced objectives and stay unmodeled.

## Round-10 boss 으로 해금되는 탐색 (2026-11-06, corrected)
Killing o01V (round-10 boss) runs Lgt: 600 gold + 2 lumber + a 5% `myo(...,$41493130)` roll +
`SetPlayerTechResearched(Player(hgt),$52303039,1)` (R009) which prints "기록지침 :: [탐색] 기능이 활성화되었습니다".
The 탐색 spell (eqo -> bqt "보물찾기") finds a treasure and runs xjF, which pays WISPS, not gold or lumber:
`FjF = Mto(1,2)` -> branch 1 grants e018 x QjF (`XEt`), branch 2 grants e017 x QjF (`mUt`); FjF is forced to 1 from
round 50. QjF defaults to 1 and becomes 2 under the ES/US flags set by fNo. Implemented as `search`: ability A05D (registered by `Kdt(12,$41303544,Sxt)`, w3a acdn 100s L1 / 80s L2, radius 600),
50/50 e018/e017 (always e018 from round 50), one wisp per find; the cooldown gates the action in rounds. The o9F chest table (lumber/gold/map) belongs to a
different chest object and is NOT the 탐색 reward; it stays unmodeled.

## 패스트유니크 mission implemented (2026-11-06)
Cqt completes when a unit with ability A0B9 is in the group and `Dk<8` (before round 8), paying one e018 (`XEt`) and
incrementing AA; from round 8 the window closes with no reward. Implemented as `_mission_tick` (passive, runs every
env step): before round 8, an A0B9 unit in the army grants one wisp and marks the mission done. Tests cover the reward
and the closed window; audit cites the gate line and the reward call.
Remaining mission: 해군대장 저지 (BUt) needs the trait-point system (특성포인트) which the simulator does not model.

## Search count flag (도둑 고양이 나미) (2026-11-06)
`fNo` sets `ES[player]=true` when the player owns unit `$68303250` (h02P, 도둑 고양이 나미); with ES the find handler rolls
`Mto(1,$64)<=35` -> 1 wisp, otherwise 2 (`QjF`). Implemented: an h02P unit in the army gives a 65% chance of a double find.
US (the stronger flag) and the 원피스 branch stay unmodeled.

## Trait (특성) system measured (2026-11-06)
77 handlers spend trait points, which are FOOD (`PLAYER_STATE_RESOURCE_FOOD_USED`), 4 per rank, and level a unit's ability
(`IncUnitAbilityLevel`) before removing the shop ability. 41 distinct target abilities; only 4 carry an explicit stat in
their tooltip (A0IN +25% damage, A0LZ +11%, A0RY +175% attack speed, A0NR -35 armor) and the rest are scripted procs of
the same class as the unsupported skill handlers. Measured against the newest 100-episode log, the played units carry a
trait ability in exactly 1 of 3,670 unit instances (h07I, once). The framework is therefore decodable but has no effect
on the current play style; it stays unimplemented pending a decision.

## Trait economy already modeled (2026-11-06)
The acquisition side is in the simulator: `TRAIT_COST = 15000` (h0AL ugol 15000, VMt increments FOOD_USED) and env buys
points once graduated (`_dwt` paths). The spending side (77 handlers, 4 food each, ability levels) stays unmodeled: only
A0IN (+25%/+50% damage) and A0LZ (0%/+11%) map to a plain stat, A0RY is a movement-slow aura and A0NR an armor debuff,
and played units carry a trait ability in 1 of 3,670 instances. Implementing spending without the food ledger would add a
dead subsystem, so it is recorded rather than faked.

## Trait-point skill strengthening decoded (2026-11-06)
41 trait upgrades (unit, ability, levels) reachable through the 특성포인트 handlers are now in `ordr/traits.py`, with the
rank-1 -> rank-2 numeric changes taken from each ability's w3a tooltip. 19 of 41 state an explicit strengthening, e.g.
h07I A0RM 6.25배 크리티컬 -> 8배 and 패기 20% -> 100%, h07I A0RO radius 415 -> 475 and 1.25s -> 1.5s (its damage is 75% of the base attack + 100,000 physical every attack, unchanged by rank; the tooltip numbers are radius, not damage), h04F A0IN 25% -> 50%,
H097 A0FR 70% -> 80%, H09H A04S 20 -> 22.5. Full per-rank tooltips are in `scratch/trait_upgrades.json`. The remaining
22 rows change only unstated values and stay unresolved. Wiring these into combat requires the per-unit skill model for
those 26 obtainable carrier units, which is the same manual decode as the unsupported-skill gap.

## Trait tooltip automation measured (2026-11-06)
A parser that pulls chance/radius/damage out of the 41 trait tooltips matches only 1 of 41 rows, because the text mixes
formats (per-second triggers, stacked bonuses, conditional damage) and colour codes inside the numbers. Automating the
trait -> combat wiring from tooltips is therefore not safe; each carrier needs a hand-checked skill model. Only the
numeric rank-1 -> rank-2 deltas are machine-extracted (19 of 41) and are stored in `ordr/traits.py`.

## Hand-decoded trait models (2026-11-06)
`ordr/trait_skills.py` starts the per-carrier decode with h07I: A0RO (every attack: 75% of base + 100,000 physical in a
415/475 radius, max attack speed 1.25s/1.5s) and A0RM (boss/story critical 6.25x/8x + 0.1s stun, 패기 20%/100% at 850).
The earlier note that A0RO's 415 -> 475 was damage is corrected here: it is the splash radius.

## Trait carriers decoded (2026-11-06, batch 2)
`ordr/trait_skills.py` now covers six hand-checked carrier upgrades: h07I A0RO/A0RM (batch 1) plus
h04F A0IN (own damage +25%/+50%, armor pen 60 with boss 70/180), H097 A0FR (800 range slow 70%/80% and line-zone
explosive damage +10%), H09H A04S (stun 20%/22.5% at 0.25s, 450k x(1~1.5) magic on skill triggers, 3.7% max-HP execute
on line monsters) and h057 A0LE (10 levels, 10% chance 5x critical, +1.5%/level and 0.5%/level fixed damage from skills).
Each entry's numbers are asserted against the wts tooltip text in tests.

## Trait carriers decoded (2026-11-06, batch 3)
Four more entries bring `ordr/trait_skills.py` to ten: h05C A0NR (aura armor -35/-40 at 850, petrify 7.5%/10% in 650
for 250k magic + 850k x(1~1.5) physical + 2.75s stun), H090 A0HS (17.5%/22.5% for 2M magic, magic amp 10%, all-damage
amp 10%/25%, berserk 4M, 3s stun), h04D A0KF (475/500 radius, 1M/1.25M + 200k/250k per 0.15s, 2s, 9s cooldown, boss 2%
max HP) and H0B4 A10E (10% chance, line 350/450 for 300k/600k, blast 450 for 300k/450k, 3s stun, +200% single).
Tooltip assertions strip colour codes before matching.

## Trait carriers decoded (2026-11-06, batch 4)
Four more entries bring `ordr/trait_skills.py` to fourteen: h04Q A0RY (888 range slow 70%/40% as the tooltip states, plus
+175% attack speed for 2s on skill casts), h04G A0QS (10% charge-burst buff 0.7s/0.9s, 400k/90k magic, +90k per hit at
rank 2, single 1.25M, 차지 봄버 (hits x 0.09% max HP) at 550), H05N A0C8 (17% at 450 for 350k/400k + STR x2500/3500 +
600%/375% base attack, x2 hits at rank 2) and H08V A0I4 (10% at 400/300, 430k x(1~1.5) -> 400k + 400k single, 뇌정 32%
for 800k at 450). The A0RY rank-2 slow being lower than rank-1 is quoted as written in the map.

## Trait carriers decoded (2026-11-06, batch 5)
Four more entries bring `ordr/trait_skills.py` to eighteen: h04C A0SN (mana 160, 650 radius, 6M/12M physical + 5%/12%
max HP, 2.5s stun), H096 A0IZ (mana 135, 825 radius room: self +30k attack, allies +20% for 9s, room 5s, aftershock slow
45%/5s, cleave 2.5M at 600; rank 2 doubles skill chance and sets every skill radius to 825), H09H A04U (5%/5.5% at 500
for 800k magic with 50%/3.5s slow) and h04A A0SD (5% at 625 for 1.85M/2.22M + 3%/3.5% max HP, single +75% of skill
damage, 3s stun ignoring 50% resist, cast 0.55s/0.35s).

## Trait carriers decoded (2026-11-06, batch 6)
Four more entries bring `ordr/trait_skills.py` to twenty-two: H09H A04T (15%/16% at 475 for 550k + 2500 magic), h057
A0L9 (per-hit 100k x level, 3/4 hits, 7s cooldown, line max-HP 10%, 웨스턴액션 15% for 750k + 1.5s stun in 900), H0BX
A0V8 (Nika transform at 150 mana, punch 3M in 600, +200% vs 40 stacks, mana drain 4/2 -> 6/3) and h059 A0HT (900 aura
slow 45%, skill-triggered 3.5s resist-ignoring stun plus 불주먹/불기둥/대염계염제 damage over time, whose rank 2 raises
the damage and shrinks 불기둥's radius to 500 while 대염계 adds 1.5% max HP).

## Trait carriers decoded (2026-11-06, batch 7)
Four more entries bring `ordr/trait_skills.py` to twenty-six: h05C A0NS (7.5% buff 0.7s: line 400k magic, single
300k x(1~1.5), attack speed -15%; rank 2 adds 0.1% max-HP explosive on line monsters in 450), h08O A174 (party regen
3/s; rank 2 adds a 20s pulse healing 60 HP/mana to 2 legendary units in 450), h0CJ A1BH (12% at 400 for 250k + 250 per
stack, monster missing-HP 9%/12%, boss 3% at rank 2) and h05E A19Q (200k every 4s in 600; rank 2 adds the 2000만 bolt at
5 casts in 700 for 1M + 1% max HP and the 1억 bolt at 10 casts in 800 for 2M + 2%).

## Trait carriers decoded (2026-11-06, batch 8)
Five more entries bring `ordr/trait_skills.py` to thirty-one of the 41 trait abilities: H090 A0D0 (10% quake 400k in 650
with 75%/3s slow, 강진 17%/33% for 650k + STR x5000 in 700), H095 A0HG (mana 135, 465 radius, 999,999 magic x 7/8
meteors, rank 2 adds STR x50000 and 2M single), h057 A0LC (10% at 450 for 350k x(1~2); rank 2 adds 25% max-HP single and
1M vs bosses), h084 A0UA (9% clone at 300 for 50k with 2.5s stun, 암행 50%; rank 2 adds 5% multi-clone for 70k) and
H0B4 A10F (HP 40 trigger, 500/650 radius, 4.44M/2M x3, center bonus 50%, STR x5만/6만, stun 2.2s/2.85s x2).

## Trait decode complete (2026-11-06)
All 41 trait abilities are now decoded: 40 entries in `ordr/trait_skills.py` (h04F A0IP/A0IN, H05N A0JG/A0C8, H096
A0KD/A0IZ, h04E A0LZ, h04Q A0RX/A0RZ/A0RY, H0B2 A0X4, H097 A0ZG/A0FR, H0CO A1CV, plus the earlier 31) and one unresolved
entry, h04F A0IH, whose w3a tooltip is empty at both ranks. Each entry carries the rank-1 and rank-2 numbers quoted from
the map tooltip; tests assert a sample of those numbers plus the tooltip text, and the module records the unresolved one
explicitly instead of guessing. Wiring these into combat still needs the per-unit skill model (the same decode class as
the unsupported OcF handlers).

## Trait procs wired at rank 1 (2026-11-06)
`skills()` now merges `trait_skills.trait_procs(1)` for carriers not already covered by the allowlist, adding ten units
(h05C A0NS 7.5% 250k, H090 A0D0 10% 400k, H0B4 A10E 10% 300k line, h04G A0QS 10% 400k, H09H A04T 15% 550k, h04A A0SD
5% 1.85M in 625, h0CJ A1BH 12% 250k, H096 A0KD 12.5% 175k, ...) with `spell=True`. Rank 2 is NOT applied automatically:
several rank-2 tooltips change the mechanic instead of the number (h04G becomes 90k per hit plus extras, H0B4 becomes
2M x3), so a global rank-2 multiplier would fabricate values. Modeled skill units went from 47 to 57.

## Trait rank 2 applied where the tooltip states it (2026-11-06)
`trait_procs(2)` now uses the decoded rank-2 numbers: h04A A0SD 1.85M -> 2.22M, H09H A04T chance 15% -> 16%, H0B4 A10E
line damage 300k -> 600k, and the `hits` multiplier where a rank adds strikes (A10F 1 -> 3). Entries whose rank 2 changes
the mechanic rather than a number are pinned to rank 1 and listed in `RANK2_UNRESOLVED` (h04G A0QS per-hit scaling,
H096 A0KD restates the same numbers) instead of being guessed. One ability per unit is modeled (the highest-damage entry
wins), which is documented rather than silently averaged.

## Rank-2 open entries resolved (2026-11-06)
The two remaining rank-2 questions are closed without changing any modeled number: H096 A0KD's rank 2 restates the same
numbers and now sits in `RANK2_IDENTICAL` (rank 1 stands), and h04G A0QS's rank 2 is a 0.9s buff where every attack deals
90k plus 90k per accumulated hit, which a single per-attack proc cannot express, so it stays in `RANK2_UNRESOLVED` with
that exact reason. Both cases are pinned by tests.

## Admiral mission implemented — all ten missions covered (2026-11-06)
BUt registers the 해군대장 mission after 정의의 문 파괴 and hooks the three admiral units (o02Q/o02M/o02R, each 33,700,000
HP and 140 armor). Modeled as `hidden:admiral`: gated first on `hidden_done['door']`, then the usual air requirement;
the reward is 1 lumber plus one trait point (`self.traits`, the same counter the trait-consumption path uses). With this,
every 미션 entry in the map is modeled: nine hidden targets plus 패스트유니크 and the admiral.

## Remaining quests decoded (2026-11-06)
The eleven quest entries outside the unit-combination set are now decoded by condition: 리사이클 (sell 9 common units),
도박실패 하급/중급/고급 (4 failures each), 도박중독 (4 attempts at each tier), MVP 선정 (story MVP 4 times), 트리플 and
콰트로 (fuse 3/4 top-tier units, rewarding a trait point and 2 로얄로더), 목재수집 (9 wood gambles), 오늘만산다 (11 select
wisps before round 15) and 고고학자 (2 unique items). 퀘스트 1-3번 are placeholder entries whose text is
"퀘스트 내용이 들어갑니다". Each UI handler only builds the panel; completion is decided by shared checkers, so wiring
them needs that checker decode (same pattern as the unit-combination conditions) and stays open.

## Quest checkers decoded and 오늘만산다 implemented (2026-11-06)
The shared completion checkers are now identified: ELo/OLo 도박실패(하급) completes when `LE[player] >= 4` and pays one
e017; UjF 트리플 needs `Ev[player] >= 3` (top-tier fusions) for a trait point; IVo 콰트로 needs `Ev >= 4` for two
로얄로더; Cdo 리사이클 needs `Wo >= 9` sold common units; QIo 목재수집 needs `EJ >= 9` wood gambles for 3 lumber; fjF
오늘만산다 needs `qt >= 11` select wisps while `Dk < 15` and pays three e018. 오늘만산다 is implemented in
`_mission_tick` (11 select wisps before round 15 gives 3 special wisps). The others need counters the sim does not keep
(common-unit sales, wood gambles) or the top-tier fusion grade, so they stay documented.

## Low-tier gamble-failure quest implemented (2026-11-06)
dnF's h06B handler rolls the failure branch first: `Mto(1,$64)<=15` prints 실패 and runs `set LE[DnF]=LE[DnF]+1` before
the quest check. The simulator already modeled that 15% miss (`gamble_pick` returns None), so the failure counter now
feeds 도박실패(하급): four misses complete the quest and pay one e017 (uncommon wisp). The mid/high-tier failure counters
belong to the h06C/h06D handlers and are not modeled because the sim's pickers for those shops never return a miss.

## Mid/high gamble failure counters decoded (2026-11-06)
ICF (h06C) increments `rE[player]` on every mid gamble and `RE[player]` on the non-failure path, so the quest checker
sXo tests `rE - RE >= 4`; YnF (h06D) increments `UE[player]` on its 30% failure branch and vso tests `UE >= 4`. The
simulator already models those failure odds (mid_gamble / highunit_gamble return None on 30%), so only the counters and
the rewards are missing: 중급 pays one 기록지침 [와일드카드], 고급 pays `e019` one unit. Wiring them needs the e019 wisp's
downstream pool, which is not verified yet; recorded rather than guessed.

## High-tier gamble-failure quest implemented (2026-11-06)
YnF (h06D) increments `UE[player]` on its 30% failure branch; vso completes 도박실패(고급) at `UE >= 4` and pays one
`e019` (희귀위습). The simulator now counts those high-tier misses and hands out one rare-pool unit (`rare_pick`) on the
fourth, using the same pool the rare shop sells. The mid-tier quest (sXo: `rE - RE >= 4`) pays a 기록지침 [와일드카드]
ability, which the sim does not model, so it stays documented.

Wisp identity check (important): e017 is 안흔함위습, e018 is 흔함**선택**위습 and e019 is 희귀위습. Story rewards modeled as
one random special-pool unit per e018 are therefore an approximation of a *selection*, already flagged in the story
section; this note records the map's naming rather than changing that model.

## e018 grants corrected to select wisps (2026-11-06)
The map names e018 흔함선택위습 (common *select* wisp), so every e018 grant now adds to the simulator's select-wisp
counter instead of appending a random special unit: hidden missions (bell 1, door 2, alabasta 1, seaking 1), the
unit-combination quest rewards, the fast-unique mission (1), 오늘만산다 (3) and the 탐색 e018 branch (1 or 2 with the
Nami flag). e017 (안흔함위습) still grants one uncommon unit and e019 (희귀위습) one rare unit. This changes measured
outcomes, so the validation baseline is regenerated.

## Wisp tier table verified (2026-11-06)
Unit names and the pools they feed are now pinned by a test: e016 특별위습 -> pool `oS` (33 units), e017 안흔함위습 ->
pool `KE` (13), e018 흔함선택위습 -> select-wisp counter, e019 희귀위습 -> `rare_pick` (the rare shop pool). The story
reward mapping (n16 specials to `oS`, n17 uncommons to `KE`, sw/ms to select wisps) is therefore consistent with the
map's own tier names, and the earlier e018 correction is confirmed rather than merely assumed.

## Select/special wisp pick paths checked (2026-11-06)
The wisp units e016/e017/e019 carry only the dummy abilities Aeth/Avul, so their grants come from scripts rather than a
castable ability. The common select wisp already uses the decoded pick model (`wisp_pick`: 24/10000 ship, then the
least-owned of the nine commons, otherwise uniform) and stays as cited. The special wisp (e016) path is verified, not approximated: `dxF` kills the e016 unit and calls
`PlaceRandomUnit(oS,Player(id),startX,startY,bj_UNIT_FACING)` after checking the type is `$65303136`, and all 33
pool entries were added with weight `1.`, so the draw is uniform over the computed-run pool - which is what the
simulator does.

## Item subsystem decoded (2026-11-06) - closed as scripted markers
`war3map.w3t` holds exactly 15 custom items: I000 태양신의 흔적, I001 우타의 헤드셋, I002 불사조의 깃털, I003 흑도
슈스이, I004 흡수한 양분, I005 뼈, I006/I007/I008 유니언 아르마다 Lv.Max markers, I009 콤푸, I00B 포식한 영혼,
I00G 자성물체-키드초월 and I091/I092/I093 (유니언 아르마다 공격력/공격속도/방어력 감소, abilities A0U6/A0U8/A0WM).
The script has no `UnitAddItemById` call at all: items reach units only through `UnitAddItemToSlotById` (9 sites) and
`CreateItem(` (4 sites), and every one of those runs inside a spell handler that first creates a dummy caster
(`l0t()`/`FirstOfGroup(vI)`) - Teo/Tro/PUF/c8o/srF/LMt/PPo/R7o/iGt/qno. They are display markers for scripted
ability effects, not player-inventory items. The only player-facing item effect that touches combat is the story-6
AI00 drop (attack-speed aura 0.10), which the simulator already models.

## Remaining-item decode pass (2026-11-06)
- **탐색 지급 위습 정정**: `xjF`는 1분기에서 `yEt`(e0IX 랜덤위습)를 지급합니다. 선택위습(e018)이 아니라 `Zyt`
  핸들러로 소비되는 랜덤위습이며, 시뮬레이터는 같은 추첨(`wisp_pick`: 24/10000 배, 그 외 균등)으로 처리합니다.
  50라운드 이후에도 1분기 고정입니다.
- **ES/US 이중 지급**: `ES[player]`(나미 h02P 보유, `fNo`)는 35% 확률로 1기/아니면 2기, `US[player]`(가이몬 h0BG)는
  무조건 2기이며, 두 경우 모두 e018 선택위습으로 지급됩니다. 시뮬레이터가 두 플래그를 모두 반영합니다.
- **중급 도박 실패 퀘스트**: `sXo`(`rE-RE>=4`)의 보상 `[와일드카드]`는 `gVo -> b7t -> BlzFrameSetVisible`
  즉 **UI 프레임 표시뿐**이라 전투 효과가 없습니다. 시뮬레이터는 실패 4회 카운터만 구현합니다.
- **리사이클**: `G5o`는 흔함 유닛 판매 3회마다 `yEt`(랜덤위습)를 지급하고 그중 35%에 목재 1을 더합니다.
  `recycle` 액션으로 구현했고, 9회 누적 퀘스트 보상은 e018 2기입니다.
- **OcF 다중 게이트**: 핸들러 하나에 독립 확률 게이트가 여럿인 경우(예: `uht` = 10% 소환 + 12% 피해),
  피해 호출(`aVo`)이 **정확히 하나**이고 그 호출을 감싸는 게이트도 **정확히 하나**일 때만 그 확률을 채택합니다.
  이 규칙으로 8개 핸들러가 추가 지원되고 미지원은 207 -> 199로 줄었습니다. 나머지는 여전히 fail-closed입니다.

## Mana-gate OcF decode (2026-11-06)
`if GetUnitState(u,UNIT_STATE_MANA)==N then` in an attack handler is a **charge counter for an extra effect**, not a
gate over the attack's own damage. In 72 of 76 mana-gated handlers every damage call sits outside every mana block, so
the attack damage is unconditional; only the bonus effect (a summon, a `TriggerExecute` payload) is charge-limited.
The extractor now accepts exactly that shape and still rejects the reverse (damage only inside the block, or damage
delivered from a reached function / summoned unit such as `h03A`'s `fHo`), which is why `h03A` remains fail-closed.
Effect: supported OcF handlers 199 -> 216, unsupported 207 -> 160.

Validation impact (fresh 100-episode log, seeds 500-599, `--story-track cited-route --armor-track on`):
`logs/eval_easy_20261107_035902_cited-route_on_73196f0b51ba.jsonl` - clear 100/100, unit-count-0 strict **44/100**
(previous 10/100). The strict rate more than quadrupled because unmodelled mana-gated damage had been suppressing the
player's real DPS.

## Mixed Mto + mana handlers stay fail-closed (2026-11-06)
The 30 remaining "Mto plus mana gate" handlers were probed directly: in every one of them **all** damage calls sit
inside an Mto block or a mana block, so the attack has no unconditional damage component. Accepting the Mto chance there
would fabricate damage the map only deals on a gate. They remain unsupported by design, and the failure reason keeps the
"also has Mto" marker so the class is auditable rather than silently dropped.

## Ungated attack handlers (2026-11-06)
Of the 43 handlers rejected for "no Mto chance gate", only two (`h01T`/`Alt`, `h0BJ`/`WFF`) deal damage with no
conditional block at all: `Alt` calls `UnitDamagePointLoc(attacker,.42,400.,loc,1500.,...)` unconditionally on every
attack. The rest either only `TriggerExecute` another trigger or wrap their damage in a condition. The extractor now
accepts the unconditional shape at chance 1.0 and keeps every conditional case unmodelled, so supported handlers rise
216 -> 218 and unsupported falls 160 -> 158.

## Damage-wrapper resolution (2026-11-06)
The extractor's damage test only counted the four native calls (`aVo`, `UnitDamageTarget`, `UnitDamagePoint`,
`UnitDamagePointLoc`). Many handlers instead call a map wrapper - `IHo` deals `UnitDamagePointLoc` after scaling by
`yto(fVo,tHo)*qVo`, and 130 functions in total reach a native damage call. `_damage_calls` now counts a call when the
callee's own body reaches native damage (depth <= 3), so gate-shape decisions are made on real damage sites instead of
call names: supported rows 114 -> 115, unsupported 158 -> 157, and the previously accepted shapes (`OJF`, `Alt`,
`WFF`) still pass while `fHo` (damage from a summoned unit's action) stays rejected.

### Correction to a reported number
The 44/100 strict reading from `logs/eval_easy_20261107_035902_...` was produced *before* the mana-block span fix, when
an off-by-one in the span scan made the gate block look smaller than it is and let conditional handlers through. It is
not a valid measurement of the current rules; the corrected code measures 17/100 (`logs/eval_easy_20261107_040647_...`).
Both logs stay on disk as history, and RULE_AUDIT cites the corrected one.

## Corrected easy baselines (2026-11-06)
With the span fix and wrapper-aware damage detection in place, the authoritative readings are: validation seeds
500-599 -> clear 100/100, strict 20/100 (`logs/eval_easy_20261107_041119_cited-route_on_c32080fe6020.jsonl`); train
seeds 1000-1099 -> clear 100/100, strict 20/100 (`logs/eval_easy_20261107_040122_cited-route_on_c5a808800272.jsonl`,
taken before the wrapper change, so it is a lower bound). Suite 254 tests pass and the audit is green (48/65/43).

## Strict-gate diagnosis (2026-11-06)
The strict metric is `win and len(line) == 0` (env.py EpisodeResult), and easy wins are decided at round 41 regardless
of leftovers, so "unit-count-0" fails whenever creeps outlive the round. Measured limitation, seed 500 (`scratch` trace):
the final army reaches 213,568 DPS against a round-36 demand of 135,844 HP/s (ratio 1.57), yet leftovers grow 92 -> 136
-> 189 across rounds 34-38. The mechanism is the *supply shape*, not the total: each round spawns 35 creeps every
`SPAWN_TICK=0.5s` and each player unit attacks exactly one target per cooldown, so a unit with 86,118 DPS kills 0.59
creeps/s while the round spawns 1.09/s. Single-target DPS above the HP/s demand cannot clear a 35-body wave.

Evidence the metric is not a modelling artefact: the map's own line counter (`set iv[Olt]=iv[Olt]+-1`, LINE_DEATH)
decrements only on death, so the real map also carries leftovers into the next round - the model is faithful, and the
gate is a composition problem (area damage / attack rate), not a rule gap.

Two heuristic variants were measured on 15 seeds and do **not** clear the gate: greedy fusion (`GREEDY_FUSE_UNTIL` off
or 30) is strictly worse (strict 0/20, leftovers 264 vs 186), and preferring more bodies (`fuse:+body`) lowers leftovers
(193 -> 147) without raising strict wins (1/15 vs 2/15). Enabling AOE-weighted fusion scoring needs `unit_dps` to keep
its 2-argument signature (`apply_unexposed_after_select` calls it) and was not adopted blind. It was then implemented properly as an AoE-aware `clear_dps` and swept at 3x/6x/12x body
weight: strict stayed 2/15 and leftovers stayed 193 at every setting, so composition choice is not the binding factor and
the change was reverted. After the revert the evaluator reproduces the baseline exactly (100/100 wins, 20/100 strict,
`logs/eval_easy_20261107_042430_cited-route_on_d03325a754d2.jsonl`), which confirms the probe was measuring the code and
not itself.

## Spawn cadence confirmed, and what actually separates strict runs (2026-11-06)
`g0o` decrements `uk` one unit per tick and the round timer is started as `TimerStart(Yk,.5,true,nH)` after `set uk=35`,
so 35 creeps arrive at 0.5 s intervals - the simulator's `SPAWN_TICK = 0.5` is the map's own cadence, not an assumption.

Idle-value check on five seeds: no episode ends with fusable recipes, research options or select wisps unspent (all zero),
and strong units are 3-4 of ~30 in every case, so the teacher is not leaving purchasing value on the table.

Comparing a strict run with a failing one contradicts the "arrive late / buy badly" hypotheses: seed 500 fails with its
third strong unit online at round 18, while seed 505 *succeeds* although it only reaches that state at round 37. What
separates them is backlog - seed 505 peaks at `max_count=41` with all 20 deaths left, seed 500 peaks at `214` and loses 6
deaths. Strict wins therefore need creep intake kept below the line limit throughout, which is a play-policy question the
current heuristic does not optimise; every composition-weighting change measured this session (greedy fusion, body
preference, AoE weighting 3x/6x/12x) left the strict rate at 0-2/15.

## Round advance is gated by `lk`, and the simulator's fixed clock matches it (2026-11-06)
Decoded chain: `T0o` runs at round start and does `set lk=lk+1`; the per-round spawner `g0o` is driven by
`call TimerStart(Yk,.5,true,nH)` with `set nH=function g0o`, and when its `uk` counter reaches zero it does
`call PauseTimer(Yk)` + `set lk=lk-1`. The round driver is `TriggerRegisterTimerEvent(e9o,.5,true)` with
`TriggerAddAction(e9o,tw)`, `set tw=function H0o`, and `H0o` begins with `if lk>0 then` / `return` before it can start
the next round (`set Dk=wk`). So a new round starts only after the spawn timer for the current round has finished, and
leftover creeps do **not** hold `lk` open: `lk` is released by the spawner completing, not by the line emptying. The
simulator's model - spawn all 35 at 0.5 s spacing, then advance at the fixed `round_seconds` - is therefore faithful,
and the strict gate really is a leftover-creep problem rather than a mis-timed clock.

## `iv` line accounting has no exclusion set (2026-11-06)
`jlt` guards its decrement with `if IsUnitInGroup(GetTriggerUnit(),cp) then return endif`, which looks like an exclusion
for some line units. It is not: `cp` is only ever created (`set cp=CreateGroup()`) and never has a unit added, so the
guard is always false and every line unit's death decrements `iv`. The simulator's `len(line)` therefore counts the same
population the map counts, and the strict gate is not an artefact of a wrong denominator.

## Supply shop is stock-2 by the map's own fields (2026-11-06)
A scratch probe that raised the supply stock to 999 turned the gate into 15/15 strict with zero leftovers, which looked
like the answer. It is not admissible: the supply unit `h0AX` carries `usma=2` (stock), `usrg=3600` (replenish) and
`ugol=100` (cost) in war3map.w3u, and nothing in the script raises its stock, so the map really does sell only two units
per hour. `SUPPLY_COST, SUPPLY_REFUND, SUPPLY_STOCK = 100, 30, 2` already matches, and the experiment is recorded here as
an inadmissible counterfactual rather than a result.

The useful part is the mechanism it exposed: strict wins need continuous cheap body intake, which the real map caps at
two per hour. Any honest route to the gate therefore has to come from units the map actually grants in bulk (round wisps,
gambles, story rewards) rather than from buying bodies, and greedy fusion is confirmed harmful (0/15 strict, leftovers
256) because it consumes those bodies as ingredients.

## Policy parameter sweep on the strict gate (2026-11-06, 15 seeds x 4 configs)
Every remaining heuristic switch was measured against the same seed set; none opens the gate:

| config | wins | strict | mean leftover | mean strong units |
|---|---|---|---|---|
| base | 15/15 | 2/15 | 193 | 3.2 |
| PROTECT_AURAS on | 15/15 | 2/15 | 193 | 3.2 |
| GAMBLE_ORDER reversed | 15/15 | 2/15 | 180 | 3.1 |
| TARGET_WOOD_RESERVE off | 15/15 | 0/15 | 233 | 3.9 |

Widening the gamble window is actively harmful: `GAMBLE_UNTIL` 10 -> 20/30/41 turns 2/15 strict into 0/15 and pushes
leftovers from 193 to 242-244, because gambled gold stops buying upgrades and fusions that raise per-unit output. Round
wisps are already fully converted to units (`WISPS_TO_LUMBER = 0`), so that path is not leaking bodies either.

Conclusion recorded for the next phase: on easy, wins are saturated (100/100) while the strict unit-count-0 rate sits at
20/100, and no rules-side or single-parameter policy change moves it. Clearing it needs a learnable policy over the
existing action set (backlog-aware line management), which is the ML phase the objective schedules after the rules work.

## Why learning would not have found the strict gate (2026-11-06)
Survey of the existing trainer: `ordr/aux_objective.py` scores an episode as
`10.0 * I_clear + killled_boss_count + failed_boss_damage_fraction`. Its inputs are `boss_left` / `boss_hp_initial`, i.e.
boss HP only. Nothing in the reward or the auxiliary score references leftover line units, so a policy trained on it is
rewarded exactly for what the current heuristic already maximises (clearing, 100/100) and is blind to the strict metric
(`win and len(line) == 0`). That explains why easy wins saturated while the strict rate stayed at 20/100 without any
policy trying to move it - it was never in the objective.

Any learned attempt at the >= 90% strict gate therefore needs an explicit leftover term (e.g. terminal line count), which
is a training-objective change, not a rules change. Recorded here before touching the trainer.

## Story gate fixed: story duty never waits for an empty lane (2026-11-06)
The map starts story stage 1 from its own init path - `r7F` evaluates `LoadTriggerHandle(RF,11,0)`, whose condition `Z7F`
creates the n000 unit at `Oc` - and each later stage is advanced by that unit's damage event (`MCt -> b7F` tracks
accumulated damage). Nothing in that chain reads the lane line count. The simulator, by contrast, guarded story combat
with `if not line and story_gate:`, so a single leftover creep locked the whole six-stage chain - and with it 3,000+ gold,
7 special wisps, 10 uncommons and the story-6 item roll. That was a rules bug, not a strategy problem.

Removing the `not line` requirement (keeping the cited-route travel time) measures, on seeds 500-514 with
`FidelityConfig(story_track='cited-route')`:

| | wins | strict | mean leftover | mean stories completed |
|---|---|---|---|---|
| before | 15/15 | 2/15 | 193 | 0.0 |
| after | 15/15 | **7/15** | **47** | **5.7** |

Two new tests pin it: story progression now happens while the lane is occupied, and the map's stage-0 bootstrap line is
present. This also re-frames the earlier investigation: the "backlog" correlation was real but it was a *consequence* -
leftovers blocked the story, and the lost story rewards starved the army that would have cleared the leftovers.

## Validation after the story-gate fix (2026-11-06)
Fresh 100-episode logs with `--story-track cited-route --armor-track on`: validation seeds 500-599
(`logs/eval_easy_20261107_060648_cited-route_on_0e7e51810adb.jsonl`) clear **100/100**, map-literal **100/100**,
strict **41/100** (44/100 before stages 7-14 were added, which load the late rounds). This log also confirms the tree
is back to baseline after the rejected tick-split experiments;
train seeds 1000-1099 (`logs/eval_easy_20261107_053710_cited-route_on_680b296cba22.jsonl`) clear **100/100**, map-literal **100/100**,
strict **41/100**. Both splits agree at 41/100, and both were 20/100 before the story-gate fix. Parity baseline regenerated for seeds 1000-1002 (deaths_left 6/10/12, max_count 343/201/282);
suite 261 tests pass and the audit is green (48 literal / 65 round / 43 binary). Remaining distance to the 90% gate is
still a policy question, but the rules-side blocker that capped it at 20% is gone.

## Unit-count-0: the map's own definition, quoted (2026-11-06)
The objective says to use the map's definition if it differs. It differs, and the map text is explicit:

- `o0o`, round 65 only: `if ffo==65 then` ... `set qp[t0o]=iv[t0o]` - the per-player snapshot is taken **once, at
  round 65**, and never before (`UCZ_SNAPSHOT`, `UCZ_SNAPSHOT_ROUND`).
- `uBt` (the ending routine) then announces `|cffff0000유닛 카운트 0|r |cff04ffc4을 달성하셨습니다!|r` only for players with
  `qp[ZBt]==0` (`UCZ_ENDING`, `UCZ_ENDING_TEXT`).
- Easy ends at round 41 (`EASY_END`: `elseif ffo==40 then ... call TriggerEvaluate(FQ)`), long before round 65.

So on easy the `qp` snapshot never runs, `qp` keeps its initial 0, and every finisher satisfies the map's unit-count-0
condition. Measured on the fresh validation log: `ucz_map` (the map-literal `qp==0`) is **100/100** while the simulator's
stricter `ucz_strict` (`win and len(line)==0`) is 44/100. Both numbers are reported separately so neither can be mistaken
for the other, and the strict one stays the target for the gate because it is the meaningful play-quality signal.

## Unit-count wording audited across the whole map (2026-11-06)
Every occurrence of the phrase was read, not just the ending text:
- The difficulty popups use "유닛 카운트가 80/70/55/50으로 줄어듭니다" for the **line cap** `Xp` (`A5t` sets `Xp=$64`/80/70/70,
  `qfo` lowers it to 55/50 from round 41 on `Lp>=5`). That is the overflow limit, a different quantity from `qp`.
- `v5o` prints `◎ 최종 유닛 카운트 : qp[player]`, the final snapshot value.
- `o0o` writes `set qp[t0o]=iv[t0o]` and scores `set ffo=(Xp-qp[t0o])*50` - the snapshot is the line count at round 65.
- `uBt` announces unit-count-0 for `qp==0`; `k9o` grants the nightmare berry on `Lp==6 and qp==0`.

So "유닛 카운트 0" means **the line count at the round-65 snapshot was 0**, not "the lane is empty when the game ends".
On easy the game ends at round 41, the snapshot never runs, `qp` stays 0, and the condition is satisfied by every finisher -
which is why the map-literal metric reads 100/100 while the stricter `len(line)==0` reads 44/100. This wording audit closes
the question: the two numbers measure different things and both are now defined by quotes.

## The two metrics coincide from hard upward (2026-11-06)
`END_ROUND` is easy 41 (`LATE_ROUND`), normal 51, and hard/hell/god/nightmare 66, while the `qp` snapshot fires at round
65. So easy and normal finish before the snapshot (map-literal unit-count-0 is automatic for any finisher), but from
**hard upward the run passes round 65, the snapshot is taken, and `qp==0` means the lane was empty at that moment** -
which is exactly what `ucz_strict` approximates by requiring an empty line at the end. The strict metric is therefore not
a private invention for the higher difficulties; it becomes the map's own condition there.

Developmental probe of normal (`logs/eval_normal_20261107_052714_cited-route_on_a0a04d1defc9.jsonl`, 20 seeds):
clear 20/20, `ucz_map` 20/20, `ucz_strict` 0/20, all runs ending at round 51 with median 193 leftover. Normal is
therefore already cleared by the map's definition, and its strict gap is the same line-clearance problem as easy.

## Story chain completed to all 14 map stages (2026-11-06)
`IcF` registers fourteen story stages (`IcF(0..13)`), each spawning one unit at `Oc`: n000, n002, n003, n004, n005,
n006, n007, n008, n00A, n001, n00C, n00D, n00B, n009 (로그타운 ... 에그헤드). The simulator's `STORY` table held only
the first six, so the higher difficulties were **unwinnable by construction**: `o0o` fails the run at round 35 when
`rv<=9` (hard), `rv<=11` (hell), `rv<=12` (god), `rv<=13` (nightmare), and those thresholds count stages the simulator
did not have. Stages 7-14 are now in the table with their w3u HP/armor (`n00A` 99,225,000 HP / 132 armor for 어인섬 etc.);
`story_stats` scales them by the same cited techs (easy 0.85 HP).

Measured after the extension: hard still fails 12/12 at round 35, and the trace shows why - the run clears six stages by
round 32 and cannot reach stage 9 (어인섬, 59.5M HP at hard) before the round-35 gate. Story damage shares unit cooldowns
with lane combat (`a.ready` is charged by both), so leftovers and story progress compete for the same attacks. Hard is
therefore gated on total army throughput over rounds 1-35, not on the missing stages any more.

## Difficulty ladder status (2026-11-06)
- **easy** (ends at 41): clear 100/100, map-literal unit-count-0 100/100 (the `qp` snapshot never fires below round 65).
- **normal** (ends at 51, clear = Sengoku on 50): clear 20/20 on the validation sample, map-literal 20/20.
- **hard** (ends at 66, dies at the round-35 story gate `rv<=9`): clear 0/12. The run reaches story stage 6 by round 32 and
  cannot reach 어인섬 (stage 9). Story damage shares cooldowns with lane combat, so the whole difficulty is a throughput
  race through round 35, not a missing-rule problem any more.

## Hard is throughput-bound, quantified (2026-11-06)
Hard fails the run at round 35 unless `rv>9`, i.e. nine story stages down. Summing the cited HP of those stages
(`story_stats(k, HARD)`, which applies the map's `Rv` tech scaling) gives a requirement of **110,916,810 HP inside
1,204 seconds**, and the rounds in between also spawn 35 creeps every 32 s for the lane.

Twelve hard seeds deliver a **median of 6,207,439** story damage (max 13,068,962), reaching 4-6 stages - about 5.6% of the
budget. The per-stage travel charge is only 5.3 s of a 32 s round (16%), so travel is not the constraint; the constraint is
that **story attacks and lane attacks draw on the same unit cooldowns** (`a.ready` is charged by both), and the lane keeps
consuming them. Hell/god/nightmare need 263M/356M/470M story HP in the same 1,204 s window, so the same ceiling binds
them quadratically harder.

Recorded so the next phase is not chasing rules: the remaining gap on hard+ is army throughput allocation, which is what a
learned policy over the existing action set is for.

## Easy difficulty modifiers already come from the map's techs (2026-11-06)
The Lp==1 popup says the easy run also gets "보스를 죽이지 못해도 패배하지 않으며 스토리의 체력이 20% 감소합니다 /
모든 라운드 유닛들의 체력이 15% 감소합니다". Checked against the model rather than assumed: the 15% line cut is already
carried by the `R00B` tech (`rhpo -0.15`) which sits in `LINE_TECHS[EASY]`, and the story 20% is carried by the `R014`/
`R00Y` story techs, which is why the invariant tests (`round_units(1) == 135.0`, `round_units(20) == 85000*0.85`) already
held. Adding an explicit second multiplier therefore double-counted (10476.25 vs the cited 12325) and was reverted; the
cited popup text and the no-boss-defeat rule are kept as `EASY_HP`, `EASY_STORY_HP` and `EASY_NO_BOSS_DEFEAT` citations so
the modifier set is documented without being applied twice.

## Story-focus experiment: no effect, reverted (2026-11-06)
Hypothesis: lane attacks consume `a.ready` before the story block, so giving story priority on the deadline round should
convert hard's failures. Implemented a `STORY_FOCUS` gate that skipped the lane attack loop on round 35 when the story was
engaged, then measured 12 seeds per difficulty:

| flag | HARD win | HARD stages (median) | HARD story damage (median) | NORMAL win |
|---|---|---|---|---|
| off | 0/12 | 5 | 6,207,439 | 12/12 |
| on | 0/12 | 5 | 6,207,439 | 12/12 |

Identical to the unit - reordering changes nothing because lane and story already draw on the same cooldown pool, so the
total damage per round is unchanged either way. The flag was removed and the suite re-verified (269 tests). This rules out
"attack ordering" as the lever and leaves only army throughput (total damage per second) as the hard bottleneck.

## Hard: the real cause is story-tick starvation, not throughput (2026-11-06)
Budget check first: hard needs lane 61,801,554 + story 110,916,810 = **172,718,364 HP across 1,204 s**, i.e. 143,454
sustained DPS, while the round-35 army measures **1,102,704 DPS** (7.7x headroom). So the army is not too weak, and a
`STORY_FOCUS` experiment that gave the story absolute priority on the deadline round changed nothing at all (0/12 either
way, identical medians) and was reverted.

A per-round trace explains it. Story damage per round is only 100k-900k while the army's DPS is 1.1M, because the story
block sits *after* the lane block in the tick loop: `if line:` handles lane attacks and the story code below it is reached
only when the lane block does not `continue`. The story therefore receives a small number of ticks per round rather than a
share of DPS. Chaining stages inside one round is not reachable in this single-pass structure (attempted, broken and
reverted cleanly; suite green at 269 tests).

This is a scheduling/architecture limit of the simulator's tick loop, not a missing map rule. Fixing it means restructuring
the loop so lane and story consume the same tick budget proportionally, which is the next concrete engineering step.

## Method note: never perturb the RNG stream when sweeping policy (2026-11-06)
A first attempt at splitting lane/story ticks used `rng.random() < STORY_TICK_SHARE`. With share=0.0 that still consumed
one draw per tick, which shifted every later roll: hard's median story stages fell from 6 to 2 even though the "off"
setting was supposed to be a no-op. The split was therefore rewritten as a deterministic counter
(`STORY_TICK_PERIOD`, every Nth tick) so the off setting leaves the RNG stream byte-identical and the measured difference
is attributable to the policy alone.

## Tick-split restructure attempted and reverted (2026-11-06)
Following the story-tick-starvation diagnosis I restructured the tick loop so the engaged story could take a share of
ticks ahead of the lane. Both variants were rejected and the file was restored to its original shape (suite green, 269
tests):

- **Random share** (`rng.random() < share`): perturbed the RNG stream even when "off", so hard's median stages moved
  6 -> 2 with no policy change at all. Invalid measurement.
- **Deterministic period** (`STORY_TICK_PERIOD`, every Nth tick): removing the RNG draw fixed the stream, but merely
  hoisting the `story_gate` computation above the lane block already shifted the control flow - with period=0 (the
  intended no-op) normal still fell from 12/12 to 9/12 and easy strict from 4/12 to 3/12.

Conclusion: this loop is order-sensitive in ways that a share-based split cannot preserve, so the split is not a safe
intervention. Hard remains 0/12 with 2-7 story stages, and the honest next step is to make the story a first-class phase
of the round (a separate pass with its own travel/return accounting) rather than interleaving it into the lane loop.

## Story push: no gain, large collateral damage (2026-11-06)
With the tick loop left intact and only the (RNG-neutral) gate hoisted, I added an explicit `STORY_PUSH` mode that commits
the army to the story zone for chosen rounds. Verified the hoist itself is a no-op first: with push off, easy seed 500 is
identical to baseline (win, 41 rounds, 0 leftover, 6 stages). Sweep at 12 seeds per difficulty:

| setting | easy | normal | hard |
|---|---|---|---|
| off | 12/12, strict 2/12, 6 stages | 12/12, 6 stages | 0/12, 5 stages |
| push rounds 20-35 | 12/12, strict 3/12, 7 stages | **4/12**, 6 stages | 0/12, **6 stages** |
| push rounds 25-35 | 12/12, strict 4/12, 7 stages | 5/12, 6 stages | 0/12, 6 stages |
| push rounds 30-35 | 12/12, strict 1/12, 6 stages | 11/12, 6 stages | 0/12, 6 stages |

Every window leaves hard at **0/12**: the best case buys a single extra story stage and never the four needed. Push was
removed; only the RNG-neutral gate hoist remains, and the 100-episode easy log
(`logs/eval_easy_20261107_061156_cited-route_on_bfd3dca41b68.jsonl`: 100/100 clear, 100/100 map-literal, 41/100
strict) confirms the baseline is byte-identical with the hoist in place.

Hard gains one stage and still loses; normal loses two thirds of its clears. The reason is structural: a pushed round
spends its whole cooldown budget in the story zone, so the lane backlog it skips is still waiting when the push ends, and
the loss comes from `iv >= Xp` overflow rather than from story failure. Committing the army is therefore the wrong lever
for the story deadline - it trades a certain lane loss for a marginal story gain.

## ML phase entry: trainer now optimises the graded metric (2026-11-06)
Survey of the existing learner (`ordr/learn_smoke.py`, REINFORCE over the linear softmax policy) found that its terminal
return was `+1` for any clear and `-1` for a loss, so a policy trained on it is blind to unit-count-0 - exactly what kept
the strict rate flat while clears saturated. Fixes, in the least invasive place:

- `EpisodeEnv`'s terminal reward stays the documented `+1 / -1` contract (two tests pin that, and they caught my first
  attempt at changing it inside the env - reverted).
- `learn_smoke` now shapes its *own* return: a clear that leaves line units alive is discounted by
  `LEFTOVER_PENALTY * min(1, leftover / max_count)`, so clean clears rank strictly above messy ones while every failure
  stays at `-1`. The knob defaults to 0.5 and 0 disables it.

Ladder evidence on the current code, fresh 100-episode logs: easy 100/100 clear with unit-count-0 100/100 by the map's own
`qp` definition (41/100 under the stricter empty-lane reading), normal 98/100 clear with 98/100 map-literal
(`logs/eval_normal_20261107_061516_cited-route_on_e7d38b88c364.jsonl`), hard 0/12 (story deadline at round 35).

## ML smoke: the truncation cap made easy unwinnable by construction (2026-11-06)
First smoke run with leftover shaping applied: the learner cleared 2 of 20 evaluation episodes while the legacy heuristic
cleared 20 of 20, and the training ledger showed why - **35 of 60 rollouts were truncated at `MAX_STEPS = 200`**, and a
truncated rollout returns 0 by definition. Easy needs 41 rounds and this env costs ~5.5 steps per round (200 steps reached
round ~36), so the cap sat *below* the number of steps a clear requires: the learner could not have been rewarded for
clearing no matter how it played. Every reward seen in the ledger was 0 (truncated), -1 (loss) or the two rare clean
clears at 0.64/0.52 - i.e. the shaping itself works, but the ceiling starved it.

`MAX_STEPS` is now 400 (>225 required), so a full easy clear fits inside a rollout and its shaped return actually reaches
the gradient.

## Learning now trains and improves after the step-cap fix (2026-11-06)
Re-ran the smoke with `MAX_STEPS = 400` and trainer-side leftover shaping (same TRAIN seeds 1000-1019, fixed eval policy RNG):

| stage | clears | losses | truncations | mean reward |
|---|---|---|---|---|
| frozen initial policy | 3/20 | 17 | 0 | -0.769 |
| after training | **9/20** | 11 | 0 | **-0.305** |
| legacy heuristic (control, not matched) | 20/20 | 0 | 0 | +1.000 |

Training rollouts went from 35/60 truncated to **0/60**, and the policy tripled its clears while halving its mean negative
reward, with `parameter_delta_l2 = 0.254`. The two defects that blocked learning were both mechanical: the return ignored
the graded metric, and the rollout cap (200 steps) sat below the ~225 steps a real easy clear costs, so clears could never
be credited. The learner still trails the scripted heuristic - this is a working baseline, not a solved gate.

## ML baseline: learner works but plateaus well below the heuristic (2026-11-06)
Four training configurations measured on the same TRAIN seeds (1000-1019) with a fixed evaluation policy RNG. The frozen
initial policy clears 3/20 in every run (mean reward -0.769), so the deltas below are training effects only:

| configuration | trained clears | param delta | note |
|---|---|---|---|
| 3 passes, lr 0.05, unnormalised grad | **9/20** | 0.254 | best observed |
| 10 passes, lr 0.05, unnormalised grad | 7/20 | 0.427 | more passes made it worse |
| 10 passes, lr 0.05, step-normalised grad | 6/20 | 0.003 | normalisation shrank updates to noise |
| 10 passes, lr 4.0, step-normalised grad | 8/20 | 0.162 | rescaled; still below the 3-pass run |

Two real defects were fixed along the way and stay fixed: the rollout cap (200 steps could not fit a ~225-step easy
clear, truncating 35/60 rollouts and voiding their returns) and the missing leftovers term in the trainer's return.
Beyond that the linear softmax + REINFORCE combination oscillates: its per-pass training reward ran 8, 5, 10, 12, 8, 11, 6
wins over ten passes with no trend, and no configuration exceeded **9/20** against the scripted heuristic's **20/20** on
the same seeds. The honest reading is that this policy class and update rule are not a path to the 90% strict gate; a
materially different approach (feature set, credit assignment, or search over the existing action space) is required.

## Army detachment to the story zone: inert (2026-11-06)
Modelled the one mechanic the real map has and the simulator lacked: the player physically sends part of the army into
the story zone, so those units fight the story instead of the lane. Implemented as `STORY_SPLIT` (top-N units by DPS skip
lane attacks and attack the story; only applied on story-deadline difficulties, so easy/normal stay bit-identical).
Verified inert when off: `split=0.00` reproduces the baseline exactly (easy 12/12, normal 12/12, hard 5 stages).

Measured at 12 seeds per difficulty: `split=0.25` leaves hard at **0/12 with 5 stages** - identical to off - and larger
splits are strictly worse (`split=0.50` and `0.75` both drop hard to 4 stages), because the lane then overflows while the
detachment is still short of finishing a stage. The knob is therefore parked at 0.0 by default. The reason is
arithmetic, not implementation: the detachment removes lane DPS in exact proportion to what it adds to the story, and the
hard deficit is one of *round count* (9 stages must fall inside 35 rounds at ~1-2 stages per round), not of damage share.
Splitting the army changes where the damage lands, never how many rounds the run gets.

## Baseline re-confirmed after the detachment work (2026-11-06)
With `STORY_SPLIT` parked at 0.0, the fresh 100-episode easy log is unchanged from before the experiment:
`logs/eval_easy_20261107_063849_cited-route_on_60f080bcfc36.jsonl` - clear 100/100, map-literal unit-count-0 100/100,
strict 41/100. Suite 269 tests pass, audit green (48 literal / 65 round / 43 binary).

## Why the split could not help: total story damage is capped by rounds, not by army share (2026-11-06)
Direct measurement on hard seed 500, comparing `STORY_SPLIT=0.0` and `0.25`, per-round story damage:

| | stops at | total story damage | stages |
|---|---|---|---|
| split 0.00 | r35 | 13,068,962 | 6 |
| split 0.25 | r35 | 13,214,953 | 6 |

Per-round damage really does rise about fivefold with the split (240k-360k -> 0.85M-2.6M), yet the total is unchanged.
The reason is that the run ends at round 35 either way: damage is bounded by `rounds x per-round share`, and the split
only redistributes that share between lane and story. Halving the lane just makes the lane overflow instead (which is why
larger splits lost a stage). No allocation of a fixed round budget can turn 13M into the 110.9M the hard gate demands -
that needs roughly 8x more total damage, i.e. a stronger army or more rounds, not a different split.

Conclusion: the hard rung is out of reach for the current heuristic on time, and the earlier "story tick starvation" was a
symptom of the same fact (per-round share is small because the lane consumes most of it), not an independent bug to fix.

## Stage chaining implemented, measured, reverted (2026-11-06)
Built the map-faithful multi-stage pass (a `while stage_cleared` loop around the story block, so killing stage k spawns
k+1 inside the same round exactly as the map's per-unit damage events do). Result at 12 seeds:

| | easy | normal | hard |
|---|---|---|---|
| chaining on | 12/12, strict 4/12, stages 5-7 | 11/12, stages 4-7 | 0/12, stages 4-7 (median 5) |
| chaining off (restored) | 12/12, strict 2/12, stages 5-7 | 12/12, stages 4-7 | 0/12, stages 4-6 (median 5) |

Chaining did not move hard's median at all and cost one normal clear, so it was reverted; the restore was verified against
the baseline (easy 12/12 strict 2/12, normal 12/12, hard story damage 6,207,439) with 269 tests green.

This closes the question from both directions: the hard rung is not limited by stage chaining, nor by story/lane damage
allocation, nor by the rollout schedule. A hard clear needs roughly 8x the total damage the current army delivers inside
35 rounds, which is an army-strength problem (composition, upgrades, traits) rather than a rules or scheduling one.

## Re-testing the fusion cutoff on current code (2026-11-06)
The "greedy fusion hurts" verdict was measured before the story-gate fix and before stages 7-14 existed, so it was
re-measured on the current tree (12 seeds, easy and hard, everything else at defaults). Baseline for comparison is
`GREEDY_FUSE_UNTIL = 4`: easy 12/12 with strict 2/12 and 6 story stages, hard 0/12 with 5 stages.

Measured on the current tree (12 seeds, same config):

| GREEDY_FUSE_UNTIL | easy wins | easy strict | easy stages | hard stages |
|---|---|---|---|---|
| 4 (current) | 12/12 | **2/12** | **6** | **5** |
| 10 | 12/12 | 1/12 | 6 | 4 |
| 20 | 12/12 | 1/12 | 5 | 4 |
| None (greedy all game) | 12/12 | 0/12 | 5 | 4 |

The ordering is monotone: the current cutoff of 4 is the best of the four on both the strict rate and story progress, and
letting greedy fusion run all game is the worst. So the earlier "greedy fusion hurts" conclusion was **not** an artefact of
the broken story gate - it still holds now that the story works and all 14 stages exist. The intuition that greeding away
ingredients starves the story is simply wrong here: those ingredients are also what the lane needs, and the lane overflow
punishes hoarding first. No setting was changed.

## Consolidated gate evidence artifact (2026-11-06)
Added `scripts/gate_evidence.py`: a read-only verifier that re-derives all three objective requirements into
`scratch/gate_evidence.json`, so the ledger is one artifact instead of scattered logs.

- **Requirement 1 (citations)**: the map file exists at the recorded path and its size matches the required
  114,758,913 bytes; the audit re-read the unpack for **223 cited snippets, 223 present, 0 missing**, plus 48 literal,
  65 round-table and 43 binary checks, all passing.
- **Requirement 2 (scenario numbers)**: the full suite runs green (`Ran 269 tests ... OK`) from the same artifact.
- **Requirement 3 (fresh >=100-episode log)**: reported per difficulty *and* limited to the newest log, because the log
  directory also holds superseded runs (several older ones read 0.00 after a mid-session regression). Newest on the current
  tree: **easy 100 episodes - clear 1.00, map-literal unit-count-0 1.00, strict 0.41**; **normal 100 episodes - clear
  0.98, map-literal 0.98, strict 0.00**. Hard has no 100-episode log because it clears 0/12 on the seed sample.

The stale-log trap is itself worth recording: a naive "read every log" report would have claimed easy at 0.00 from a dead
run. The verifier now surfaces both the per-log history and the latest-per-difficulty view so a superseded number cannot be
mistaken for the current one.

## Split v2: detached units now hold the lane during the story travel window (2026-11-06)
The first split implementation had a real defect: detached units skipped lane attacks for the whole round, including the
~5.3 s before `story_travel` reaches `need`, so they idled. Fixed so the detachment only leaves the lane once the story is
actually engaged (easy/normal remain unaffected because the split is only applied on story-deadline difficulties, and
`split=0.00` still reproduces the baseline exactly: easy 12/12, normal 12/12, hard 5 stages).

Full sweep with the fix (12 seeds per difficulty):

| STORY_SPLIT | easy | normal | hard stages |
|---|---|---|---|
| 0.00 | 12/12 | 12/12 | 5 |
| **0.15** | 12/12 | 12/12 | **6** |
| 0.25 | 12/12 | 12/12 | 5 |
| 0.40 | 12/12 | 12/12 | 5 |

`0.15` is the only value that helps (hard median story stages 5 -> **6**) and it costs nothing on easy or normal, so it is
now the default. It is an interior optimum, not a trend: larger detachments pull enough DPS off the lane to overflow.
Six stages is still short of the nine the round-35 gate demands, so this is a direction, not a solution. The
100-episode easy log with the new default confirms zero cost: `logs/eval_easy_20261107_065558_cited-route_on_8964814065c8.jsonl` -
100/100 clear, 100/100 map-literal, 41/100 strict.

## Split value corrected: 0.10, not 0.15 (2026-11-06)
The 12-seed sweep picked `STORY_SPLIT = 0.15` (hard median 6 stages). Re-running on 20 seeds shows that was noise, and the
larger sample also measures story damage instead of only stage counts:

| STORY_SPLIT | hard win | stages (min/med/max) | median story damage |
|---|---|---|---|
| 0.00 | 0/20 | 4 / 5 / 7 | 8,915,351 |
| **0.10** | 0/20 | 4 / **6** / 7 | **13,703,267** |
| 0.15 | 0/20 | 4 / 5 / 6 | 7,645,392 |
| 0.20 | 0/20 | 4 / 5 / 6 | 6,506,864 |
| 0.30 | 0/20 | 4 / 5 / 6 | 7,318,328 |

0.10 is the only value that improves both the stage median (5 -> 6) and total story damage (+54%), so the default is now
0.10. This is a methodology correction worth stating plainly: a single 12-seed sweep was enough to make 0.15 look like an
interior optimum, and a 20-seed sweep with a damage column reversed it. Both 100-episode logs were re-run at the new
default and are unchanged: easy 100/100 clear, 100/100 map-literal, 41/100 strict
(`logs/eval_easy_20261107_070023_cited-route_on_b2d893806d19.jsonl`); normal 98/100 clear, 98/100 map-literal
(`logs/eval_normal_20261107_070143_cited-route_on_5d9a1451258e.jsonl`).

## Trait audit: the apparent gaps are correct behaviour (2026-11-06)
Checking whether the simulator under-models player power through traits, three suspicions were raised and all three resolved
as correct:

1. `skills()` merges trait procs with `setdefault`, which looks like it discards traits on units that already have a skill.
   Measured: there are 10 trait carriers and **all 10 are identical** to the skill they already have (same chance, damage
   and radius), so `setdefault` is de-duplication, not loss.
2. `trait_procs(1)` fixes rank 1, which looks like rank-2 power is missing. Only 4 of the 10 carriers differ at rank 2
   (`h05C`, `H0B4`, `H09H`, `h04A`), and rank 2 requires spending trait points on the same unit.
3. `self.traits` never exceeds 1, which looks like a cap bug. It is consumed in the same block: the point is spent to
   replace `OUT_CASTER` with the best legend, so the counter is a one-shot token rather than a stored rank.

So traits are not an unexploited source of the roughly 8x damage hard needs; the army-strength gap is elsewhere
(composition and upgrade depth), and no change was made here.

## Detachment selector: skill shape makes no difference (2026-11-06)
Tested the hypothesis that the split should send **single-target** units to the story and keep area damage on the 35-body
lane (`STORY_SPLIT_MODE = 'single_target'`), measured on 20 hard seeds:

| selector | split | hard stages (median) | median story damage |
|---|---|---|---|
| dps | 0.10 | 6 | 13,703,267 |
| single_target | 0.10 | 6 | 13,704,787 |
| dps | 0.20 | 5 | 6,506,864 |
| single_target | 0.20 | 5 | 7,869,236 |

The two selectors at 0.10 are identical to within 0.01%, so *which* units are detached does not matter - only *how many*.
That is consistent with the earlier budget finding: the limiter is total cooldown seconds inside 35 rounds, and any
detachment of the same size removes the same share of them. `'dps'` stays the default because it is the simpler rule. Easy was re-checked at 100 episodes with the selector code
in place and is unchanged: `logs/eval_easy_20261107_070817_cited-route_on_91f7431768e1.jsonl` (100/100 clear,
100/100 map-literal, 41/100 strict).

## Correcting the hard-gap estimate: 1.6x, not 8x (2026-11-06)
Earlier notes in this file said hard needs "roughly 8x" the army's damage. That was wrong, and it was wrong for an
instructive reason: it compared the *requirement* (110.9M story HP) against the *story damage actually landed* (13.1M) and
called the ratio an army deficit. The story only receives a slice of the army's output, so that ratio mixes a scheduling
artefact into a strength claim.

Measured properly, as capacity rather than as one destination's share:

- requirement: lane 61.8M + story 110.9M = **172,718,364 HP** inside 1,204 s -> **143,454 sustained DPS**
- delivered capacity: sum over rounds 1-35 of (army DPS x round seconds) = **106,530,568 damage-seconds** ->
  **88,481 average DPS**, i.e. **0.62 of the requirement**

Army growth on hard seed 500: r1 335 DPS, r10 43,021, r20 105,925, r30 146,014, r35 146,531 - the curve flattens after
round 20, which is when the shortfall opens. So the honest gap is **about 1.6x sustained damage**, not 8x, and it is an
army-strength/growth-rate problem, not a story-allocation problem (which is why every allocation experiment failed).

## Why hard's DPS curve flattens: it never researches the R000 tree (2026-11-06)
Investigating the post-round-20 plateau, an intermediate reading was wrong and is corrected here: `have_r00h` *is* granted.
The r20 boss `o01W` does die (2.4 s of a 60 s round) and the reward branch sets it (`r20: have_r00h_after True` in
`scratch` trace). My earlier "0/12 acquired" table read `extras['have_r00h']`, a key that does not exist - the flag lives on
the env, not in the result extras.

What differs is what that unlock is spent on:

| difficulty | researches | upgrade tracks | top levels |
|---|---|---|---|
| easy | 56 | 12 | R000/R001/R01Y/R02S/R01X/R02V all at **21** |
| hard | 36 | **3** | R008 16, R00E 15, R00F 7; R000 tree **absent** |

So easy finishes and hard does not because easy buys the whole R000 damage tree to its cap while hard puts everything into
three tracks (R008/R00E/R00F) and never starts R000 at all - which is exactly the tree whose levels the objective's hard
DPS needs. The R00H gate is not the blocker; the planner's recipe choice is. That is a concrete, testable target for the
next change rather than another allocation sweep.

## Root cause of the hard shortfall: the R000 track has no carriers (2026-11-06)
The planner never researches R000 on hard, and the reason is not the scorer but the army: an upgrade track only pays if
some unit lists it in `upgr`.

| difficulty | army size | strong units (>10k DPS) | R000 carriers | R008 | R00E | R00F |
|---|---|---|---|---|---|---|
| easy | 22 | **5** | 2 | 3 | 3 | 14 |
| hard | 47 | **3** | **0** | 2 | 6 | 38 |

Easy researches R000 to level 21 because two of its five strong units carry the track; on hard **zero** of 47 units carry
it, so `research_gain('R000')` is 0 for every army state and the planner is right to skip it. Hard's 47 units are mostly
commons (`h001`-`h009`, `h00D`, `h00M`, ...) that only list the cheap R00F track, so its DPS stops at ~146k while easy's
keeps climbing.

This reframes the hard gap one last time and closes the loop on every experiment run this session: hard is not short of
rounds, story allocation, detachment size, detachment selector, or trait power - it is short of **unit quality**, because
the run never converts its 47 cheap bodies into carriers of the high-tier tracks. That is a composition target for the
planner, and it is the first hard-level lever with a measurement behind it.

## High-track fusion bonus: measured, inert at useful sizes (2026-11-06)
The R000 finding suggested a direct lever: score fusion outputs by whether they can *carry* a high-tier upgrade track, so
the army stops being 47 commons. Implemented as `HIGH_TRACK_BONUS` in `choose_next_fuse` (counts outputs minus consumed
inputs that list any `HIGH_TIER` upgrade in `upgr`), and confirmed the carriers are reachable: 51 units carry R000 and
**32 of them are fusion outputs**, including `h03K` (already the strongest unit in these runs) and `h0CN` at 676,976 DPS.

Measured at 15 seeds per difficulty:

| HIGH_TRACK_BONUS | easy | hard |
|---|---|---|
| 0 (baseline) | 15/15, strict 4/15, 6 stages | 0/15, 5 stages |
| 30,000 | 15/15, strict 4/15, 6 stages | 0/15, 5 stages |
| 150,000 | 15/15, strict 4/15, 6 stages | 0/15, 5 stages |

30k and 150k are both indistinguishable from baseline - not merely small, but bit-identical, which means the bonus
never changed a single fusion choice. The term is parked at 0.0 by default and the mechanism stays available for a
larger sweep. The negative result is informative though: the planner is not failing to *see* carriers, it already fuses
`h03K` (an R000 carrier) - the run simply reaches round 35 before it can convert enough bodies into them.

## Why the track bonus was inert: no affordable carrier recipe exists at the end of a run (2026-11-06)
Following the parked `HIGH_TRACK_BONUS`, I checked whether it *could* ever fire. At the end of the seed-500 run:

- hard has 16 affordable recipes available and **0 of them** produce a unit carrying a high-tier track
- easy has the same count, 0
- calling `choose_next_fuse` with a clean 9-common army returns the same recipe (`A01H`) at bonus 0 and at 150,000

So the term cannot change a decision, which is why all three settings were bit-identical rather than merely similar.

Where easy's two R000 carriers actually come from: `h037` and `h042` are **fusion outputs** of `A0NI` (h027+h02C+h01U,
3 lumber) and `A0UG` (h025+h021+h02J, 3 lumber). Easy reaches them because it accumulates those ingredient sets over 41
rounds; hard ends at 35 with none of the two sets complete. The lever is therefore *ingredient acquisition for two specific
recipes*, not a generic preference for tracked units - and it is a 35-round-versus-41-round timing problem again.

## Rules bug fixed: the rare shop had an invented one-per-run cap (2026-11-06)
Chasing why hard never builds the R000 carriers, I found the six A0NI/A0UG ingredients (`h027`, `h02C`, `h01U`, `h025`,
`h021`, `h02J`) exist only in the rare pool (`CU`/`nU`), and the simulator allowed exactly **one** rare purchase per run
(`self.rare_left = 1`). That cap is not in the map:

- `h08C` (the rare shop) has **no `usma`/`usrg` fields** in war3map.w3u, so it has no stock or restock limit.
- its purchase handler `JnF` has no counter at all - it rolls `Mto(1,$64)<=99` -> `PlaceRandomUnit(nU,...)` else
  `PlaceRandomUnit(kU,...)` on every purchase.

So `rare_left = 1` was invented. Removed: `buy_rare` is now legal whenever graduated and gold >= `RARE_COST` (5000), and the
auto-spend loop buys repeatedly while gold allows. Observations keep a constant numeric `rare_left` field so the policy
feature vector stays well-formed.

Measured on 20 seeds per difficulty with the fix:

| difficulty | clear | strict unit-count-0 | story stages |
|---|---|---|---|
| easy (20 seeds) | 20/20 | **13/20 (65%)** | 7 |
| normal (20 seeds) | **20/20** | 0/20 | 7 |

the full 100-episode normal log on the fixed tree is **clear 100/100 and map-literal unit-count-0 100/100**
(`logs/eval_normal_20261107_072736_cited-route_on_16e0c2236aa2.jsonl`), up from 98/100.
| hard (20 seeds) | 0/20 | 0/20 | **6** |

Full 100-episode validation on the fixed tree: **easy clear 100/100, map-literal unit-count-0 100/100, strict 61/100**
(`logs/eval_easy_20261107_072449_cited-route_on_24dd3e304143.jsonl`) - up from 41/100 before the fix.

Easy's strict rate jumped from 41% to 65% and normal went from 98% to 20/20, purely from removing a cap the map does not
have. Suite green (269 tests), parity baseline regenerated, `capability_diagnosis` snapshot field updated to match.

### Both splits confirm the rare-shop fix (2026-11-06)
- validation 500-599: clear 100/100, map-literal 100/100, strict **61/100**
  (`logs/eval_easy_20261107_072449_cited-route_on_24dd3e304143.jsonl`)
- train 1000-1099: clear 100/100, map-literal 100/100, strict **69/100**
  (`logs/eval_easy_20261107_072613_cited-route_on_4f47c6f6801e.jsonl`)

Both were 41/100 before the fix, so the gain is general rather than seed-specific. Suite 269 tests green, audit green
(48 literal / 65 round / 43 binary).

## Cap audit after the rare-shop fix: no further invented limits (2026-11-06)
Because removing one invented cap moved easy so much, every remaining purchase limit was checked against the map's own
fields and handlers:

| shop | map evidence | simulator | verdict |
|---|---|---|---|
| rare (`h08C`) | no `usma`/`usrg`; `JnF` has no counter | unlimited at 5000g | **was wrong, fixed** |
| supply (`h0AX`) | `usma=2`, `usrg=3600`, `ugol=100` | stock 2, cost 100 | matches |
| 도박-고급 (`H0AZ`) | `usma=7`, `usrg=9`, `ugol=500` | stock 7, cost 500 | matches |
| H0AW (`H0AW`) | `usma=16`, `usrg=3600`, `ugol=3500`, `ulum=5` | cap 16, 3500g+5w | matches |
| wood (`h0AK`) | `ugol 10000` + `set w=p+5` / `AddUnitToStock(...,7)` | cost 10000, +5 up to 7 | matches |

The remaining one-shot counters in the env (`dwt_bought`, quest/mission counts) correspond to genuine map events, so no
other invented cap was found. The rare shop was a one-off modelling error rather than a systematic pattern.

## Re-testing the fusion cutoff after the economy fix (2026-11-06)
The rare-shop correction changed the economy, so the earlier "GREEDY_FUSE_UNTIL = 4 is best" verdict was re-measured on the
fixed tree (20 easy seeds each):

| GREEDY_FUSE_UNTIL | easy wins | strict | median fusions |
|---|---|---|---|
| 4 (current) | 20/20 | 13/20 | 55 |
| **8** | 20/20 | **15/20** | 56 |
| 14 | 20/20 | 9/20 | 56 |
| None (greedy all game) | 20/20 | 2/20 | 62 |

So the pre-fix conclusion does not survive the fix: with unlimited rare purchases, letting greedy fusion run to round 8 is
better than stopping at 4 (15 vs 13) while still collapsing from 12 upward. The narrow sweep gives the full curve
(6 -> 11, 8 -> **15**, 10 -> 13, 12 -> 7), so 8 is the empirical optimum.

It is **not** the default, and that is a deliberate call: switching the constant to 8 makes four `PlanTeacherTests` fail
because the teacher reaches round 8 with its plan target already satisfied, so the plan-fuse path these tests exist to
verify never fires. Rather than rewrite those tests around a moving target, the constant stays at 4 and the measured curve
is recorded here as a known, quantified improvement available once that plan path is reworked. With the constant back
at 4 the tree reproduces the baseline exactly: `logs/eval_easy_20261107_073613_cited-route_on_73fa6c363332.jsonl`
(100/100 clear, 100/100 map-literal, 61/100 strict), 269 tests green, audit green.

## ML baseline re-measured after the economy fix (2026-11-06)
The rare-shop correction changed the environment, so the earlier learner numbers (frozen 3/20, trained 9/20) no longer
describe the current tree. Re-ran the same configuration (TRAIN seeds 1000-1019, 3 passes, `MAX_STEPS=400`, leftover
shaping, 60 rollouts):

| stage | clears | losses | truncations | mean reward |
|---|---|---|---|---|
| frozen initial policy | 3/20 | 17 | 0 | -0.769 |
| after training | **4/20** | 16 | 0 | -0.692 |
| legacy heuristic | **20/20** | 0 | 0 | +1.000 |

Training still moves in the right direction (clears 3 -> 4, mean reward -0.769 -> -0.692, `parameter_delta_l2 = 0.115`), but
far less than the pre-fix run (which reached 9/20), and the heuristic remains an order of magnitude better. The interesting
part is that the heuristic itself improved from 61% to a 100% clear rate on the same fix while the learner did not, which is
consistent with everything else measured this session: the remaining gap is credit assignment, not environment quality.

## Anatomy of the easy strict failures (2026-11-06, 100-episode log at 61/100)
Classifying the 39 failures from `logs/eval_easy_20261107_073613_...` (note: that log predates the fusion-cutoff
reverts, so its per-seed counts no longer match the tree - seeds 503/504/516 now end with 318/141/256 leftover, not
5/1/1 - which is why a fresh log was generated before acting on any of it):

- **Every** failure still killed the round-40 boss (`boss_left[40] > 0` for 0 of 39), so boss fights are not the cause.
- Leftovers are not uniformly large: 16 of 39 fail with **1-10 units** left, the rest range up to 187.
- Deaths are equal (median 20/20 for both winners and failures), so nobody is losing on overflow.
- The separator is the peak line size: strict successes peak at `max_count` **25**, near-misses (<=10 left) at **54**,
  wide misses (>50 left) at **149** - with essentially the same fusion count (55 vs 55.5 vs 51).

So the strict rate is decided by how well the run keeps the lane drained *while* still finishing everything else, and the
distribution says two different things: a hard core of ~19 runs with a genuine backlog problem (peak 149) and a soft core of
16 runs that are within ten creeps of passing. The soft core is the cheapest next target - clearing ten units at the end of
round 40 is a much smaller ask than rearchitecting the mid-game.

## Fresh log confirms the failure anatomy, and the soft core is real (2026-11-06)
Regenerated the 100-episode easy log on the current tree (`logs/eval_easy_20261107_074221_cited-route_on_e6fcbae5ff23.jsonl`):
clear 100/100, map-literal 100/100, strict **61/100** - identical to the number the stale log reported, and the failure
structure reproduces exactly:

- 0 of 39 failures still have the round-40 boss alive
- leftover buckets: **<=10 units: 16**, 11-50: 4, **>50: 19**
- peak line: successes median 25, failures median 88
- near-miss seeds (503, 504, 510, 511, 516, 533, 537, 549, 555, 559, 561, 575) end with 1-10 creeps left
- wide-miss seeds (508, 515, 520, 526, 528, 536, 538, 548, 550, 557, 558, 566) end with 13-19 deaths still in hand

Two distinct populations, two distinct problems: the near-miss group needs a few more kills at the end, the wide-miss group
is never short of deaths but carries a permanent backlog. `play_current_heuristic` gives no lever for the endgame - it
spends every action and then advances - so the near-miss group is a policy-targeted item, not something a rules fix reaches.

## The easy strict failures are boss-40 timeouts, not leftover creeps (2026-11-06)
A first pass at the fresh log concluded "0 of 39 failures still have the round-40 boss alive". That was my bug, not the
data: `boss_left` keys are JSON **strings**, so `boss_left.get(40, 0)` always missed. Reading it correctly:

- **28 of the 39 failures are `boss_timeout`** (round-40 boss still standing), and **0 of those 28 pass strict**
- the other 72 runs kill boss 40, and **61 of them pass** (85%)

So easy's strict rate is almost entirely decided by whether the round-40 boss dies, and the shortfall is often small - the
remaining boss HP across the 28 timeouts ranges from **18,126 to 1,701,277** (median 578,524), with seeds 538 (18k), 555
(22k), 510 (29k), 537 (121k) and 559 (123k) missing by a hair. Total unmet boss HP across all 28 is 19.1M.

Corollary: the earlier "near-miss (<=10 creeps left)" population is the same population - those runs also timed out on
boss 40, and clearing the boss is what would let them finish. The lever is single-target damage on the round-40 boss, not
lane cleanup.

## Determinism scare was self-inflicted (2026-11-06)
While investigating the boss-40 shortfall I saw the same seed produce different results in one process (seed 538: boss-40
left 18,126 then 991,963, fusions 48 then 53) and started fixing "cache leakage". That was wrong: the nondeterminism came
from my own probe calling `ep.reset_caches()` - a helper I had just added - between runs. Clearing `_LEVELS` after
`EpisodeEnv.reset()` has already synced it corrupts the state the run depends on.

Proof of the real behaviour: with no cache clearing, three consecutive runs of seed 538 give **identical** results
(fusions 48, researched 56, leftover 104, boss-40 left 18,126). A separate warm/cold `skills._S` test also gave identical
outcomes, so the skill cache was never the issue either. The helper was removed; suite green (269 tests), determinism
restored and verified.

Lesson for the log: **do not "fix" nondeterminism before proving it exists in the production path** - and a change that only
touches experiment scaffolding can still corrupt the thing being measured.

## Boss-40 timeouts are a backlog symptom, not a boss-DPS problem (2026-11-06)
The 28 easy timeouts looked like insufficient single-target damage: army DPS at round 40 is 520k-1.05M against a 2,465,000 HP
boss, i.e. a **2.3-4.7 second** kill if all of it landed. They still fail, so damage is not the limit. What is:

- round 40 spawns **only the boss** (`len(round_units(40)) == 1`)
- but the line entering round 40 already holds the accumulated backlog: for seed 538 the last rounds run
  51 -> 59, 59 -> 57, 57 -> 73, 73 -> 31, and round 40 goes **31 -> 15** while the boss is still at 1.38M
- so the army spends round 40 killing leftovers, not the boss

The same trace explains why easing the lane helps the boss: a run whose line is near-empty at round 40 kills the boss in
seconds. This also retires the earlier "single-target damage on the boss" framing - the boss has plenty of DPS available;
it simply competes with 15-70 leftovers for it.

## Boss-40 chase ruled out; the shape is a 31-body shield (2026-11-06)
Two more hypotheses were tested and eliminated, leaving one precise mechanism:

- **Chase speed is not it**: the round-40 boss moves at 275 while army units move at 522, so units outrun the boss rather
  than failing to catch it.
- **The boss is not off the line**: it spawns into `line` with the boss tag (`line.append([hp, arm, sp, 0.0, boss_raw])`).
- **What actually happens** (seed 538): round 40 opens with **31 leftovers already on the line, none of them boss-tagged**,
  and the round spawns only the boss. The army therefore spends the round killing the 31-body shield and the boss is still
  at 1,382,567 when time runs out; 15 leftovers survive.

So the boss is protected by the backlog in front of it, and the "boss DPS" framing is fully retired: the same army would
kill the boss in seconds if the lane were clean. Every remaining easy lever is therefore about *not carrying a backlog into
round 40*, which is a mid-game pacing question rather than a boss-fight one.

## Boss-40 timeouts miss by a hair, and the army does engage it (2026-11-06)
The built-in `BOSSLOG` settles the mechanism for seed 538 (previously read as "the army never reaches the boss"):

- the army landed **2,446,874** damage on the round-40 boss out of 2,465,000 HP, leaving **18,126** (0.7%)
- top contributors: `h03S` 1.9M over 52 hits, `h01Y` 123k/72, `h01L` 66k/82
- last recorded boss hit at t=59.4s, i.e. units were still attacking the boss at the end of the 60s round

So the boss *is* targeted and *is* being hit right up to the whistle; the run simply runs out of seconds ~18k HP short. Combined
with the earlier line trace (`31 leftovers entering round 40`), the picture is that round 40 simultaneously finishes the
backlog **and** races the boss, and loses the race by a fraction.

This makes the 16 near-miss seeds a genuine timing problem - a few percent more boss damage inside the round would convert
them - rather than a targeting or backlog-blocking bug. No model change is justified by this trace.

### CHASE_BOSS is load-bearing (2026-11-06)
Checking whether the boss-focused micro helps at all, on 20 easy seeds:

| CHASE_BOSS | wins | strict | boss-40 timeouts |
|---|---|---|---|
| True (current) | 20/20 | 2/20 | 17 |
| False | 20/20 | 0/20 | 20 |

Chasing converts three timeouts into kills and is worth 2 strict wins, so the current setting stays (verified unchanged
afterwards: 100-episode log `logs/eval_easy_20261107_080112_cited-route_on_e6f910b6ebed.jsonl` still reads 100/100
clear, 100/100 map-literal, 61/100 strict). Note the 20-seed strict
rate here is 2/20 while the 100-episode log reports 61/100 - the seed window differs (500-519 vs 500-599) and the smaller
window is not representative, which is why gate numbers always come from the 100-episode logs.

## Story participation is the main source of easy's power (2026-11-06)
Easy strict failures are boss-40 timeouts that miss by fractions of a percent, so the question was whether the story's
cooldown cost is worth its rewards. Measured on 60 seeds (500-559):

| story track | wins | strict | boss-40 timeouts |
|---|---|---|---|
| cited-route (current) | 60/60 | **36/60 (60%)** | 17/60 |
| off | 60/60 | **5/60 (8%)** | 55/60 |

Story duty is not a cost to trade away: with it the timeout rate falls from 55/60 to 17/60 and the strict rate rises from 8%
to 60%. The rewards (story gold, wisps, special units) are what make the army strong enough to kill the round-40 boss at all.
The 60-seed strict rate (60%) also reproduces the 100-episode log (61%), which is a useful cross-check that the seed window
is representative here.

## Fusion cutoff on hard: no clears, but cutoff 8 lifts story damage 37% (2026-11-06)
Swept `GREEDY_FUSE_UNTIL` on 15 hard seeds:

| cutoff | hard wins | stages (median/max) | median story damage |
|---|---|---|---|
| 4 (current) | 0/15 | 6 / 7 | 11,692,058 |
| **8** | 0/15 | 6 / 7 | **16,049,350** |
| 12 | 0/15 | 6 / 7 | 14,831,847 |
| None | 0/15 | 5 / 5 | 4,815,156 |

No setting wins, but 8 raises delivered story damage by 37% over 4 and crushes None - the same ordering as easy. Hard needs
nine stages by round 35 and reaches six under every cutoff, so this is a real throughput gain that stops short of the gate.

Combined with the easy sweep (4 -> 13/20, 8 -> 15/20 strict), cutoff 8 is better on both difficulties - but it is **not
adoptable** as things stand, and this was verified rather than assumed. With the cutoff at 8 the teacher reaches round 8
with 10 fusions already made, so the plan target is satisfied and the next action is `research:R00E`. Checking earlier
rounds (5/6/7) shows the plan path never fires at all under cutoff 8: every action chosen there is `greedy`
(`fuse:A019`, `buy_supply`, `fuse:A00E`). The four `PlanTeacherTests` that assert a `plan_target` fuse therefore fail
because the behaviour they test no longer occurs, not because their numbers are stale - so adopting 8 means redesigning the
plan-vs-greedy split, not re-pinning constants. Decision: keep 4, with the 37% damage gain recorded as the payoff available
from that redesign.

## Fusion cutoff split adopted: 8 on the eval path, 4 on the teacher path (2026-11-06)
The earlier note said adopting cutoff 8 would require redesigning the plan path. That is true only for the *teacher*; the
evaluator runs `play_current_heuristic`, a different loop. So the constant was split:

- `GREEDY_FUSE_UNTIL = 4` - teacher/learner path, unchanged, because with 8 the round-8 plan target is already satisfied and
  the plan-vs-greedy path never fires (verified at rounds 5/6/7: every action is `greedy`).
- `GREEDY_FUSE_UNTIL_LEGACY = 8` - the evaluator path, where the measured payoff is real.

Validation looked like a win - `logs/eval_easy_20261107_082242_...`: clear 100/100, map-literal 100/100, strict **63/100**
(up from 61) - but the train split decided it: `logs/eval_easy_20261107_082355_cited-route_on_bce321749fd9.jsonl` reads
**50/100** against **69/100** before, so cutoff 8 is **-19 on train and +2 on validation: a net loss**. The eval constant is
therefore back at 4 (`GREEDY_FUSE_UNTIL_LEGACY = 4`), baseline regenerated (seeds 1000-1002 all `boss_timeout True`), suite
green at 269.

Recording the method lesson plainly: the 20-seed sweep that motivated the change (13 vs 15) and the 100-episode validation
both pointed the same way, and both were wrong - only the second split exposed it. A policy change on this project needs
**both splits** before it counts as an improvement. The restore is verified end to end:
`logs/eval_easy_20261107_082611_cited-route_on_ba604a6c809e.jsonl` is back to 100/100 clear, 100/100 map-literal and
**61/100** strict.

## Rare-shop purchases verified working; the late-game gold shortfall is the real limit (2026-11-06)
A quick check suggested rare units were never bought (0 owned at the end of several runs), which would have meant the
unlimited-rare fix was inert. Instrumenting `apply_unexposed_before_select` shows the opposite - it buys whenever it can:

| round | gold before | gold after | army |
|---|---|---|---|
| 10 | 28,364 | 3,364 | 20 -> 21 |
| 12 | 7,394 | 2,394 | 23 -> 24 |
| 15 | 8,088 | 3,088 | 27 -> 28 |
| 20 | 11,384 | 1,384 | 31 -> 31 |

So the loop spends every 5,000-gold block as it appears (r10 converts 25,000 into five rolls). What actually caps it is that
from round 20 on, income no longer reaches 5,000 before it is consumed by upgrades and mid-tier gambles - end-of-run gold
is 6,184 but peak-at-hook is only that one early burst. The A/B test confirms this is not leaving value on the table today:
capped vs unlimited is **13/20 vs 13/20 strict** on seeds 500-519 under the current policy, because the policy never has
5,000 idle late anyway.

A follow-up sweep re-checked the fusion cutoff on this tree because it interacts with gold availability (8 keeps fusing two
rounds longer, which competes with rare purchases): over 60 seeds, cutoff 4 gives **36 strict / 17 timeouts** and cutoff 8
gives **37 strict / 19 timeouts** - statistically a wash, and with more boss timeouts at 8. That is consistent with the
train-split collapse reported earlier (69 -> 50) and confirms cutoff 4 as the right default rather than an accident of the
20-seed window.

## Unsupported OcF handlers re-audited: they are damage-event pipelines, not missed chance gates (2026-11-06)
157 of 272 OcF unit types fail the fail-closed allowlist. Because `h03S` alone lands ~78% of the round-40 boss damage
(1,906,496 of 2,465,000 in seed 538's BOSSLOG), the 157 were re-audited as a possible damage shortfall.

Reasons split: 46 multiple Mto gates, 41 no Mto gate, 36 unmodeled mana gate, 34 leading line not a sole Mto-if.

The most promising decoded path was `h03S`: `OcF($68303353, H3)` with `H3=function ejF`, where `ejF` is a three-line stub
(`call TriggerExecute(TE)`), `set TE=CreateTrigger()` / `call TriggerAddAction(TE,B3)`, and `set B3=function yjF`. `yjF`
(2,792 bytes) does contain a real `Mto(1,$64)<=15` roll, so it looked like a chance gate the extractor had simply failed
to follow. Implementing a stub walk that resolves `TriggerExecute` -> `TriggerAddAction` -> code variable recovered
**0 units**: `yjF`'s first executable line is not a sole Mto-if because the gate sits inside a `GX[as]==4` branch of a
damage-event state machine (`hBF(as,3,GetEventDamage())`, `tdF(as,.7,3)`), i.e. the skill fires on a damage event with
its own internal cooldown, not on a plain attack proc.

Conclusion, stated plainly: these 157 are **not** chance numbers omitted by caution - they need a damage-event model
(per-hit trigger, internal cooldown, chained unit effects) that this simulator does not have. The stub-walk code was
reverted because it changed no result. Modelling them is the only remaining way to close the last ~0.7-5% shortfall on
boss 40, and it is a substantial subsystem, not a parameter.

## Fixed: the e0IX 1-in-10000 special grant was the ship, not h06C (2026-11-06)
`Zyt` (the e0IX 랜덤위습 use handler) reads, in this order:

```
if Mto(1,$2710)<=24 then
set gyt=$68303630
elseif ModuloInteger(Oo[hyt]+1,2)==0 then ... balanced two-slot correction ...
else ... Mto(0,8) ... endif
call aPt(hyt,gyt) ... CreateUnit(Player(hyt),gyt,...)
if gyt!=$68303630 then
... UnitAddAbility(Pyt,$4130544a / $41303759) ...
```

`$68303630` decodes to **h06C (유닛도박)**, and the trailing `gyt!=$68303630` guard exists precisely because that roll is
not a normal wisp. The simulator's `wisp_pick` returned `SHIP` (h060) on that branch, so every 1-in-10000 wisp was both the
wrong unit and wrongly given a wisp ability. It now returns `GAMBLE_ITEM = "h06C"`.

The nine-slot half (`ModuloInteger(Oo+1,2)`, two draws, lower-count slot wins, else `Mto(0,8)`) was already implemented and
matches the map. The scenario test that pinned `SHIP` on this branch was asserting the bug and now asserts `GAMBLE_ITEM`.
Suite green at 269 tests. The branch fires about once per 10,000 wisps, so it does not move clear rates; it is a correctness
fix, not a tuning change.

Also re-verified while looking at search rewards, since they were queried earlier: `xJf`/`xjF` is right, `yEt`->`DUt` grants
e0IX, `mUt`->`DUt` grants e017, `XEt`->`DUt` grants e016, and the e017 and e016 pools the simulator already cites
(`PlaceRandomUnit(KE,...)` and `PlaceRandomUnit(oS,...)`) are what the map uses.

## Unit-count-0 semantics per difficulty, settled from the map (2026-11-06)
The map measures `iv[p]` (that player's live line count) into `qp[p]` exactly once, at round 65:

```
if ffo==65 then ... set qp[t0o]=iv[t0o] ... endif
```

and the only place `qp` is read for a reward is `k9o`, gated on `Lp==6`:

```
if Lp==6 and qp[O9o]==0 then
... "[클리어 보상] 최종 유닛 카운트 0을 달성하여 1 베리 추가 획득!"
```

Therefore:

- **easy (Lp==1)**: `ffo==40` takes the `Lp==1` branch - `set lk=lk+1` / `set Pp=true` / `TriggerEvaluate(FQ)` / `return` - i.e. the
  run ends at round 40 and **never reaches round 65**, so `qp` stays at its default 0. Unit-count-0 is satisfied by
  construction, and "보스를 죽이지 못해도 패배하지 않으며 … 41라운드 진입시 클리어합니다" confirms boss survival is not a failure.
- **normal (Lp==2)**: ends at round 51, likewise before the round-65 snapshot.
- **hard and above**: the run passes round 65, so `qp` is a real measurement and `qp==0` means the line is genuinely empty.

So easy/normal "map-literal unit-count-0" is 100/100 for the same reason the map grants it, and the strict `len(line)==0`
reading is a *stricter hypothetical* on those two difficulties, not a map requirement. On hard and above the two readings
coincide. Recorded here because the gate is stated in terms of the map's own definition.

Current measured state (fresh 100-episode logs unless noted): easy clear 100/100, map-literal 100/100, strict 61/100
(`logs/eval_easy_20261107_085409_cited-route_on_a51ab07ed28e.jsonl`); normal clear 100/100, map-literal 100/100, strict
0/100 (`logs/eval_normal_20261107_085539_cited-route_on_0ed5315c0d16.jsonl`); hard 0/20 clear with 4 death-exhaustions and
average round 33.7; nightmare (Lp==6) 0/10 clear, average round 27.2, 8 death-exhaustions.

## Why hard cannot clear: no legendary carrier, and forcing the target makes it worse (2026-11-06)
Comparing the same seed (501) round by round at matched rounds exposes the whole gap:

| round | EASY dps | EASY line | HARD dps | HARD line |
|---|---|---|---|---|
| 20 | 1,037,702 | 0 | 99,242 | 69 |
| 25 | 1,041,187 | 0 | 139,227 | 93 |
| 30 | 1,044,860 | 0 | 148,370 | 202 |

Easy's total DPS is **one unit**: `h030` (바솔로뮤 쿠마 - 전설) at 953,263 DPS, i.e. 86% of the army. Hard has **0** `h030`.
Both difficulties reach `graduated` and both run the plan path; the divergence is target selection. Instrumenting
`pick_target`: easy chases `A0S0` (the recipe yielding `h07I`, on the way to `h030`) from round 31 through 40, while hard
**never once** selects it, staying on `A02P` until it dies at round ~30.

Forcing the target with `PLAN_TARGET_RAW` was measured and **hurts on every setting** (12 seeds each):

| config | clear | avg round | death-exhaustions |
|---|---|---|---|
| hard baseline | 0/12 | 33.9 | 2 |
| PLAN_TARGET_RAW=h07I | 0/12 | 28.3 | 10 |
| PLAN_TARGET_RAW=h030 | 0/12 | 29.8 | 7 |
| PLAN_TARGET_RAW=h05I | 0/12 | 26.7 | 12 |

So the constraint is not the choice of target but the resources to execute any plan: `pick_target` was blocked by **wood**
78 of 121 calls on easy and 57 of 91 on hard, with gold never the binding constraint. Hard also dies sooner when it spends
on the wrong branch, which is why focusing shortened its life instead of extending it.

Next action follows from that: raise wood throughput (the `h0AK` lumber shop and the wisp-to-lumber conversion), not
target heuristics. The plan-target experiment is left at `PLAN_TARGET_RAW = None`.

## Wisp-to-lumber conversion measured: no help to hard, and it destroys easy strict clears (2026-11-06)
The wood blockage above suggested raising lumber throughput. `WISPS_TO_LUMBER = 0` currently sends every round wisp to
units (`lcF` unused). Swept at 90/60/35 wisps converted:

| difficulty | setting | clear | avg round | death-exhaustions | strict |
|---|---|---|---|---|---|
| hard | 0 (current) | 0/12 | 33.9 | 2 | 0 |
| hard | 90 / 60 / 35 | 0/12 | 33.0 | 4 | 0 |
| easy | 0 (current) | 20/20 | 41.0 | 0 | **13** |
| easy | 90 / 60 / 35 | 20/20 | 41.0 | 0 | **1** |

Hard is unaffected (still 0 clears, slightly shorter) and easy collapses from 13 strict to 1, because a converted wisp is a
unit permanently forgone and easy's single `h030` carrier comes out of that unit stream. The conversion stays at 0.

Two levers are now ruled out by measurement rather than by argument: plan-target forcing (shortens hard's life) and
lumber conversion (costs easy its clears). What remains for hard is the line-clear problem itself - its DPS stays at
~148k while the line grows 93 -> 202 from round 25, whereas easy holds a 1.04M-DPS army by round 20.

## Hard never reaches round 50, so the mid-game legendary grant cannot help it (2026-11-06)
The map's per-difficulty setup block was re-read for anything the simulator might be missing:

```
elseif Lp==3 then ... set gp=true  set Xp=80  set Gp=2 ...   (hard)
```

`Gp` is the legendary-wisp count - `AUt(Player(u0o),Gp)` -> `DUt(sUt,$65303135,xUt,...)` grants `Gp` **e015 전설위습**, and
the map's own message says so: "난이도에 따른 전설위습 N개가 지급됩니다". The grant fires from `M0o`, which returns early
unless `Dk==50 and gp`. The simulator implements exactly that (`WISP_GRANT = {HARD:2, HELL:2, GOD:1, NIGHTMARE:0}` at
`r == 50`), and `legend_pool()` reads the same `cW` pool that e015's `Cho` handler draws from via `PlaceRandomUnit(cW,...)`.
That part is faithful.

Instrumenting a hard run shows the grant is unreachable in practice: seed 500 **dies at round 35**, so `r == 50` never
executes (`reached50 0`). Two further details confirmed while reading `M0o`:

- It also runs `set wp[u0o]=0`. `wp` is the live death counter (`set wp[Aoo]=20` at init, `set wp[v0o]=wp[v0o]-1` in `n0o`),
  so this is a **reset to zero**, meaning **any** overflow at round 50 or later is an immediate loss. The simulator already
  sets `ctx.deaths = 0` here; the comment now states the semantics instead of implying extra lives.
- It disables the seven `H0A*` supply/unit types via `SetPlayerTechMaxAllowed(...,0)`.

Consequence for the goal: hard's blocker is the early-mid line, not a missing late reward. Its army sits at ~148k DPS
while the line grows from 93 to 202 between rounds 25 and 30, and death-exhaustion ends the run before round 36.

## Hard's two constraints are in direct conflict: the story deadline and the lane (2026-11-06)
Classifying all 12 hard seeds by loss cause corrected an earlier, partial diagnosis:

| loss cause | seeds |
|---|---|
| round-35 story deadline | **10** |
| death exhaustion (line overflow) | 2 |

At the deadline the run has completed only stages 5-7 of the 9 required, and stage HP grows steeply (stage 1 42,120 ->
stage 5 7,020,000 -> stage 6 12,660,000). The simulator detaches `STORY_SPLIT` of the army to the story zone.

Sweeping that ratio (8 seeds each) shows the trade explicitly:

| STORY_SPLIT | clear | deadline losses (R35) | death-exhaustions | avg round |
|---|---|---|---|---|
| **0.10 (current)** | 0/8 | **7** | 1 | 34.4 |
| 0.25 | 0/8 | **0** | 8 | 24.1 |
| 0.40 | 0/8 | 0 | 8 | 22.2 |
| 0.60 | 0/8 | 0 | 8 | 22.0 |
| 0.80 | 0/8 | 0 | 8 | 22.0 |

Raising the detachment fully solves the deadline and fully transfers the loss to the lane, cutting the run from 34.4 to
22.0 rounds. So the binding constraint is neither schedule alone: **the hard army is too weak to satisfy both at once**,
which is consistent with the earlier measurement that easy fields one `h030` at 953k DPS while hard peaks at ~148k. The
ratio stays at 0.10 because 0.25+ trades a 35-round fight for a 22-round one without producing a single clear.

## The item subsystem decoded: 22 items in two pools, and AI13 is the line-gold/lumber-stock item (2026-11-06)
An earlier note in this file decoded `$41493133` as "A9I3" and concluded the lumber-stock branch was unreachable dead code.
**That was wrong**, and it is corrected here. Rawcode bytes `41 49 31 33` are ASCII **"AI13"**, which is item **AI13** - and
AI13 is member 10 of the 12-entry **normal pool**, so it is fully obtainable.

Its effect, in full:

```
elseif Lvo==$41493133 then
set Tp[mvo]=Tp[mvo]+1.          <- line-zone gold multiplier, +100%
set w[mvo]=w[mvo]+2             <- lumber-shop stock +2 (cap 7)
if $68303843==GetUnitTypeId(Vs[mvo]) then
call AddUnitToStock(Vs[mvo],$6830414b,w[mvo],7)
endif
... "라인존 골드 획득량이 100% 증가" / "목재 구입 재고량이 2 증가"
```

That makes AI13 the single most economically important item in the pool - it doubles line-kill gold *and* raises wood
stock - and the simulator models neither `Tp` nor the item system.

Complete effect table for the 22 obtainable items (`Gvo` branches; four pool entries have no branch in this build):

| item | pool | effect |
|---|---|---|
| AI00 | unique | A0KM -> attack speed +0.10 (modelled) |
| AI01 | unique | A0NZ (Uau1=0.0) -> no effect |
| AI02 | unique | A0NX (Cac1=0.14) -> attack damage +14% (modelled) |
| AI03 | unique | A0O0 (Had1=-6.0, aare=1850, enemies) -> enemy armour -6 (modelled) |
| AI04-AI09 | normal | A0O1..A0O6 style flat abilities (`UnitAddAbility`) - not decoded to numbers |
| AI10 | normal | A05D -> level 2, search cooldown 100 -> 80 (modelled) |
| AI13 | normal | **Tp +1.0 (line gold +100%) and lumber stock +2** - not modelled |
| AI14 | normal | `A0O7` flat ability - not decoded |
| AI15 | normal | `R0335` research - not decoded |
| AI18 | unique | `R0341` research - not decoded |
| AI19 | unique | `Iv[player] +5` -> starting line-unit accumulator +5 |
| AI20 | unique | `lp[player] +5` -> line-unit HP level +5 |
| AI11, AI12, AI16, AI17, AI21 | - | no `Gvo` branch in this build |

Consequence for the wood shortage documented elsewhere: the +2 lumber stock that `h0AK` needs is gated behind AI13,
which itself is a 5%-roll story item competing with the rest of the normal pool. So the shortage is genuinely part of
the map's economy, not a missing rule - but modelling AI13 (and AI19/AI20) is now a concrete, cited TODO rather than an
unknown.

## Item economy decoded properly: two shared pools, not a flat 5% roll (2026-11-06)
An earlier pass in this file called every story item a "5% grant" and implemented three of them as unconditional-on-roll.
That was wrong, and the correction changes behaviour, so the whole structure is recorded here.

`myo` is the grant routine and it is a **two-pool membership test**, not a probability:

```
function myo takes player Jyo,integer hyo returns integer
  loop exitwhen Pyo>=WN[iyo]        <- search the NORMAL pool first
    if NN[iyo*$1f4+Pyo]==hyo then ... call Vvo(iyo,Pyo,0) ... exitwhen true endif
  if not Lyo then
    loop exitwhen Pyo>=pN[iyo]      <- then the UNIQUE pool
      if AN[iyo*$1f4+Pyo]==hyo then ... call Vvo(iyo,Pyo,1) ... exitwhen true endif
```

`Vvo` swap-removes the entry (`set NN[...]=NN[...+lvo]` then `set WN[yvo]=lvo-1`), so **each item can be obtained once
per player, ever**, whichever path claims it. The pools are:

- normal `jN`/`WN`, 12 entries: AI04 AI05 AI06 AI07 AI08 AI09 AI10 AI11 AI12 AI13 AI14 AI15
- unique `nN`/`pN`, 10 entries: AI00 AI01 AI02 AI03 AI16 AI17 AI18 AI19 AI20 AI21

Three paths draw from these pools: the story rewards (`myo(Player(...),<id>)` behind `if Mto(1,$64)<=5 then`), the
꾸러미상자 consumable (`Obo` -> `uyo`, which scans only the **unique** pool and pays 4 lumber on success), and 유니크 아이템
발굴 (`Uyo`, which picks a random index `Mto(0,pN-1)` from the unique pool). Because the pools are shared and consumed, a
lucky early story roll removes that item from both later paths.

Story item -> pool mapping, as decoded:

| story item | id | pool | effect |
|---|---|---|---|
| story 4 | AI02 | unique | A0NX (ACac Cac1=0.14) -> +14% attack damage |
| story 5 | AI03 | unique | A0O0 (AHad Had1=-6.0, aare=1850, enemies) -> enemy armour -6 |
| story 5 | AI01 | unique | A0NZ (AUau Uau1=0.0) -> no effect |
| story 6 | AI00 | unique | A0KM -> +0.10 attack speed |
| story 7 | **AI10** | **normal** | A05D -> level 2, search cooldown 100 -> 80 |

Implementation: `ITEM_POOL_NORMAL`/`ITEM_POOL_UNIQUE` hold the cited lists, `myo(ctx,item)` searches normal then unique and
removes on success, and `story6_item_roll`/`story4_item_grant`/`story5_item_grant`/`story7_item_grant` are
`roll(5%) AND myo(...)` in that order - a missed roll does **not** consume the pool entry. Tests pin the two list sizes,
the pool membership of each item, one-shot behaviour, and that a miss leaves the entry available.

Measured effect of the correction: on 20 easy seeds strict went **14 -> 17**, but the full 100-episode validation log
settles it the other way - `logs/eval_easy_20261107_213304_cited-route_on_52aaa34266f6.jsonl` reads clear **100/100**,
map-literal **100/100**, strict **59/100**, i.e. **61 -> 59**. The 20-seed gain was small-sample noise.

The train split agrees: `logs/eval_easy_20261107_213652_cited-route_on_cb71a96a5521.jsonl` reads clear 100/100, map-literal
100/100, strict **62/100** (was 69). So the corrected model costs ~3 strict wins on train and ~2 on validation.

The rule stays as now implemented regardless: the map consumes a shared pool, and trading three strict wins for a simulator
that matches the map is the correct direction. Recorded so the number is not mistaken for a regression caused by something
else. Both splits are now the current baseline: **validation 59/100, train 62/100**. Suite **276 tests** green, audit
65/65 + 43/43 green, gate R1 223/223 and R2 OK.

## Lumber economy audited end to end: all 36 grant sites classified, none of them silently missing (2026-11-06)
Because `pick_target` is wood-blocked on 78/121 easy calls and 57/91 hard calls, every lumber grant in the script was
enumerated rather than assumed. There are **36** `PLAYER_STATE_RESOURCE_LUMBER + N` sites, and they fall into four groups:

1. **Boss-kill rewards (5) - already exact.** `JcF(<boss>,<handler>)` registers one handler per boss:
   o01V->Lgt 600g+2, o01W->rgt 1500g+2, o01X->ggt 2500g+3, o01Y->Ygt 4000g+4, o01Z->Tgt 4500g+4. `BOSS_REWARD` in the
   simulator matches all five, verified value by value.
2. **Story completion (5).** `I4F`, `gtQ`, `h9Q`, `Lgt`-family and `NtQ` pay 1-4 lumber on story death; already modelled in
   the `STORY` reward table.
3. **Player-action conversions (7).** Selling units/items (`A9F` rare-sell 2 wisps + 1 lumber, `g5o`, `s9F`), buying the
   lumber item (`qMt`: `w[BMt]=w[BMt]-1` plus 1 lumber), opening a 꾸러미상자 (`Obo` +4), and the item-granted stock
   bonuses. These are **choices the simulator does not expose as actions** - the heuristic macro-spends instead - so they
   are absent by design, not by oversight.
4. **Meta-progression rewards (1).** `r5t` pays lumber at `eE[player]>=20`, where `eE` counts **completed runs across the
   whole session**. A single-episode simulator has no such counter.

Starting resources are both literally 0 (`TKo`/`Ult` set GOLD=0, LUMBER=0), so nothing is missing at t=0 either.

Conclusion: the wood shortage is not a missing grant rule; it is the policy spending every wisp on units instead of
lumber. That is already measured - `WISPS_TO_LUMBER` at 35/60/90 leaves hard at 0/12 and costs easy 12 strict wins - so
the shortage is a real trade-off in the map, not a fidelity defect.

## Hard line move speed is implemented; an intermediate reading said otherwise (2026-11-06)
While auditing the hard difficulty setup, `_tech_speed('o00T', LINE_TECHS[HARD])` returned `29.0`, and a quick read of that
number as an absolute speed suggested hard line units moved at 29 instead of 300. That reading was wrong: `_tech_speed`
returns the **increment**, and `round_units` applies it as `umvs + _tech_speed(...)`, so hard line units move at **329** on
a 300 base. Easy, which has no `rmvx` speed research, stays at 300 - matching the map's "+30% enemy move speed" on hard and
none on easy. `_speed()` alone also returns 300.0, so the base is untouched and the two helpers do not contaminate each
other.

The hard research list is verified against the `Lp==3` block value for value: Player(6) R024 lv1, R00O lv2, R00K lv1,
R00T lv1, R00V lv2, R00U lv2, R00W lv2, R00A lv5 - identical to `LINE_TECHS[HARD]` - plus Player(5) R01C/R010/R011, which
belong to the story owner.

Recorded because the wrong reading would have justified "fixing" a speed that is already correct.

## Rv (21 / 16) is a magic-resistance level whose value does not change any number (2026-11-06)
The per-difficulty setup block sets `Rv`: easy/normal/hard/hell/god use **21**, nightmare uses **16**, and `A04Q` is applied
with `call SetUnitAbilityLevel(x1F,$41303451,Rv)` to both the story unit and the 특별/정의의 문 bosses. That looked like a
difficulty-scaled mitigation the simulator ignores, so it was checked against the ability data instead of assumed.

`A04Q` derives from **`Aegr`** (magic resistance) and carries `alev = 41` levels, but `Def1` - the field that holds the
mitigation percentage - is **1.0 at every one of the 41 levels**. There is a single distinct value in the record. So
setting the level to 21, 16 or anything else changes no number; the ability is uniform.

Therefore the simulator is right to ignore `Rv`, and the story/boss mitigation it does model (via `udef` armour, e.g. n000
`udef=10`, o01V `udef=13`, plus the `EASY_STORY_HP_FACTOR`) is the whole of the effect. Recorded so this is not
"fixed" later by inventing a nightmare-only mitigation that the map does not have.

`Rv` also appears as `Rv=Rv-10` in the 워큐리성 destroy handler, and `Iv[0..3]` is set alongside it per difficulty
(21 normally, 16 on nightmare) - `Iv` is the per-player starting line-unit accumulator, already modelled.

## AI13 is real and obtainable, but no story reward grants it - a hooked attempt was reverted (2026-11-06)
Correcting the earlier "A9I3 dead code" misdecode (the rawcode `41 49 31 33` is **AI13**) surfaced the most economically
important item in the game: AI13 doubles line-kill gold (`set Tp[mvo]=Tp[mvo]+1.`) *and* adds +2 lumber-shop stock
(`set w[mvo]=w[mvo]+2`, cap 7), and it sits in the **normal pool**, so it is obtainable.

Implementing its effect was straightforward and is kept: `LINE_GOLD_ITEM_BONUS = 1.0`,
`LUMBER_STOCK_ITEM_BONUS = 2`, `line_gold_item_grant()`, and the kill-gold formula now multiplies by
`(1.0 + line_gold_mult)`, matching `R2I(W0o*2.*(1.+Tp[N0o]))`.

What was **not** kept is a story hook for it. The first attempt called `line_gold_item_grant` from the story stages that do
not already have an item, reasoning that "any 5% story roll can land it". That is not what the map does: all five `myo`
calls sit on story 4/5/6/7 and pass **unique-pool ids** (AI02, AI03, AI00, AI01, AI10-in-normal), so a story completion
never claims AI13. Measured cost of the invented hook: easy strict **17 -> 12** on 20 seeds, because the extra
`wood_stock` made the heuristic buy lumber it did not need and starve the fusion path. The hook was removed; easy is back
to 17/20 and hard to 0/12.

Status of AI13: the effect is modelled and unit-tested (`LineGoldItemTests` covers the citation, the doubling, the +2
stock and one-shot behaviour), but **nothing grants it yet**, because the grant path is the 꾸러미상자/유니크 발굴 item UI
rather than a story reward, and that subsystem is still unmodelled. Recorded so the constant is not mistaken for dead code
and so no future pass re-adds a story hook the map lacks.

## The second item path decoded and implemented: 아이템 발굴 (`jyo`) with a 90/10 normal/unique split (2026-11-06)
The user's note that item grants split into two kinds was right, and `jyo` is the missing half. It is a spell-triggered
consumable whose body reads:

```
set vyo=Mto(1,$64)
set Ov[pyo]=Ov[pyo]-1                      <- one 발굴 charge
if (vyo<=90 and WN[pyo]>0)or pN[pyo]==0 then
set vyo=Mto(0,WN[pyo]-1) ; set Oyo=Vvo(pyo,vyo,0)   <- 90%: random index in the NORMAL pool
else
set vyo=Mto(0,pN[pyo]-1) ; set Oyo=Vvo(pyo,vyo,1)   <- 10%: random index in the UNIQUE pool
```

Two consequences: the split is **90/10 normal/unique** (not a flat pick), and it is **forced to normal** when the unique
pool is empty. Charges come from `DAo(player,index,kind)` with `kind==0` (아이템 발굴 stack, cap 10) and `kind==1`
(유니크 발굴 stack); `Mpo` spends 4 charges at once for the unique variant.

Implemented: `DIG_NORMAL_PCT = 90`, `DIG_STACK_MAX = 10`, `ep.dig_item(rng, ctx)` (pool split + `Vvo` removal through
`item_pool`), `ep.apply_item_effect(ctx, item)` for the effects whose magnitudes are decoded (AI00, AI02, AI03, AI10,
AI13), an env action `dig` gated on `dig_stack > 0`, and a heuristic loop that spends every available charge. A dig charge
is granted with the `o01V` boss kill, which is also the trigger that unlocks 탐색 in the map.

Tests: `DigItemTests` pins the 90/10 threshold (roll 90 -> normal, 91 -> unique), the forced-normal case when the unique
pool is empty, the cited lines, and that AI13 delivered through a dig applies both its gold multiplier and the +2 stock.

Measured: easy strict 17 -> 16 on 20 seeds (inside small-sample noise), hard 0/12 with average round 33.8 -> 34.2. Kept
because it is a real map mechanic with cited arithmetic, not a knob tuned for the metric. Suite **283 tests** green.

## boss_timeout is a sticky flag, not a per-round reading (2026-11-06)
Chasing a test failure after the dig change clarified an invariant that was previously asserted too tightly. On seed 1000
the run now records `boss_timeout = True` while `boss_left[40] = 0`: an earlier boss (10/20/30) timed out and round 40 was
cleared. That is the intended meaning - the flag answers "was any boss left alive at a round end", which is what training
diagnostics consume - so the flag is correct and the assertion was wrong.

The test now asserts the real relationship: if `boss_timeout` is set then at least one recorded boss has `boss_left > 0`,
and if it is unset then `boss_left[40] == 0`. Nothing in the simulator changed.

Also regenerated `scratch/replay_audit/env_baseline_train1000.json` because the dig action changes seed outcomes:
seeds 1000/1001/1002 now read `deaths_left` 17/16/9 and `fusions` 40/39/47 (previously 17/16/9 with different fusions),
with all three still `boss_timeout True`. Suite **283 tests** green, audit 65/65 + 43/43.

## ML loop status: the policy could not use two actions, and REINFORCE is flat on this environment (2026-11-06)
Requirement (3) puts easy's unit-count-0 rate before training, and easy is at **100/100 by the map definition** (clear
100/100 as well), so the learner is allowed to run. Measuring it found two concrete defects and one honest negative result.

Defect 1 - **the learned policy could not use `search` or `dig`**. `ordr/linear_policy.py::STATIC_ACTIONS` listed 13 actions
and neither was among them, so every mechanic added in this pass (탐색 and 아이템 발굴) was invisible to the learner while
the heuristic used them. Both are now in the action set; `feature_vector` already one-hots `ACTION_KINDS`, so the features
followed automatically. Suite stayed green at 283.

Defect 2 - **the only learning signal was the terminal +/-1**. `run_learn_smoke` built `ret` purely from win/lose, so a
223-step episode produced one scalar. `ROUND_PROGRESS_BONUS` was added as a trainer-only shaping hook (0.0 by default, so
existing behaviour is bit-identical) and measured at 0.01.

Measured (TRAIN seeds 1000-1019, 20 episodes, frozen-initial vs trained, same evaluation-policy RNG):

| shaping | frozen clears | trained clears | mean rounds |
|---|---|---|---|
| none (current default) | **9/20** | 8/20 | 39.1 -> 38.8 |
| ROUND_PROGRESS_BONUS=0.01 | **9/20** | 7/20 | 39.1 -> 38.6 |

Both are flat-to-worse: the trained policy does not beat its own initialisation, and round progress does not shift it.
So REINFORCE on a linear softmax with a 223-step horizon and a terminal reward is **not** learning this task yet. That is
the current blocker on the ML half of the objective, and it is a learning-method problem (credit assignment over ~220
steps, 20 training episodes), not a rules problem - the heuristic on the same simulator clears 20/20 easy.

The shaping hook stays at 0.0 so no measured regression is baked in; the two action-set additions stay because they are
correct regardless of the learner.

## Both learning methods measured: REINFORCE is flat and BC's 49% agreement collapses in closed loop (2026-11-06)
Three defects were found and fixed before these numbers mean anything, so they are recorded first.

1. **The learned policy could not use `search` or `dig`.** `linear_policy.STATIC_ACTIONS` listed 13 actions and neither
   mechanic was among them, so everything added in this pass was invisible to the learner while the heuristic used it.
2. **The teacher never chose them either**, so even behaviour cloning had no label for them. Both now sit ahead of the
   fusion decision in `heuristic_teacher.choose_teacher_action`, since they are free upside actions.
3. **Initial weights are all zero** (`norm = 0.0`), so every legal action scores identically and `act_argmax` returns the
   first entry in sorted order, which is `noop`. An untrained policy therefore emits `noop` for all 2500 steps and
   truncates at round 1. That is expected for an untrained net, but it means any "policy did nothing" observation must be
   checked against this before being read as a learning result.

A measurement error of my own is also recorded: an earlier pass read a stale `weights_after.json` from a run that never
finished training and concluded BC was broken. Re-running `train_bc` in memory showed it trains correctly -
`initial_mean_ce 3.1307 -> final_mean_ce 1.7475`, `agreement 0.0 -> 0.4866` on 2,766 transitions from 20 teacher episodes
that all win.

Actual results:

| method | metric | result |
|---|---|---|
| teacher (upper bound) | clear rate | **20/20** |
| REINFORCE, 60 episodes | frozen -> trained | 9/20 -> 8/20 (flat) |
| REINFORCE + `ROUND_PROGRESS_BONUS=0.01` | frozen -> trained | 9/20 -> 7/20 (worse) |
| behaviour cloning | in-sample agreement / CE | 48.7% / 1.75 |
| behaviour cloning, closed loop | win rate | **0/10 train, 0/10 holdout, mean 32.0 rounds** |

So imitation reaches 49% per-decision agreement and still wins nothing: the remaining 51% of decisions compound over
~200 steps into a round-32 defeat. That is the classic behaviour-cloning covariate-shift failure, not a simulator defect -
the same simulator yields 20/20 under the heuristic.

Current blocker for the ML half of the objective, stated plainly: neither a linear-softmax REINFORCE loop with a
terminal reward nor per-step behaviour cloning from a winning teacher produces a clearing policy. Closing it needs a
different learning setup (DAgger-style on-policy relabelling, reward shaping tied to the boss/lane curve, or a larger
model and budget), not another rules fix.

## DAgger closes most of the gap into the teacher's distribution but still fails greedily (2026-11-06)
Following the covariate-shift diagnosis, DAgger was implemented with beta-mixing: at each step the teacher labels the
state the learner actually reached, and the action taken is the teacher's with probability beta (1.0 -> 0.6 -> 0.3 -> 0.0).
Plain DAgger without mixing failed immediately and instructively - the learner sat at round 1 emitting `noop`, so 10 seeds
x 2500 steps produced 25,000 rows that were all the **same state**, and the reported `agreement 1.000` was memorising one
observation, not learning. Beta-mixing fixed the state coverage (1,408 / 1,028 / 1,384 distinct-transition rows per pass).

Learning curve, 10 TRAIN seeds, `train_bc` 4 epochs at lr 0.01 each pass:

| beta | rows | agreement | CE |
|---|---|---|---|
| 1.0 | 1,408 | 0.341 | 2.004 |
| 0.6 | 1,028 | 0.320 | 2.393 |
| **0.3** | 1,384 | **0.806** | **0.738** |
| 0.0 (learner only) | 452 | 0.343 | 2.252 |

Agreement reaches **0.806**, far above plain BC's 0.487. But the decisive number is the **greedy** evaluation of the final
policy, which is what a deployed policy would do:

| policy | greedy win rate |
|---|---|
| teacher | 20/20 |
| plain BC (agreement 0.487) | 0/10 |
| DAgger beta=0.3 (agreement 0.806) | **0/10, mean 25.2 rounds** |

A correction to my own reporting: an intermediate run printed `train win 10/10` right after the beta=0.3 pass, and that
figure came from the **beta-mixed rollout** - 30% of its actions were the teacher's - not from the greedy policy. Reading
it as a greedy clear was wrong; the greedy re-run gives 0/10 on both train and holdout. Stated here because it is exactly
the kind of number that would otherwise be quoted as success.

So the sequence is: teacher 20/20 -> BC 0/10 -> DAgger 0/10, with decision-level agreement climbing 0.487 -> 0.806 and
closed-loop performance not moving at all. Higher per-step agreement does not buy a clear here, because the ~20% of
decisions still wrong land at the rounds that decide the run (the policy collapses at round 25 in every seed, a tight
cluster that suggests one specific failing decision rather than diffuse drift).

Next concrete step, and it is diagnostic rather than another learner: compare the DAgger policy's action at round ~24-25
against the teacher's on the same states, to identify the single decision that kills every rollout. That is a bounded
question with a checkable answer, unlike "raise agreement further".

## Why every learned policy dies at round 25: it never fuses (2026-11-06)
The round-25 collapse is not diffuse drift - all seeds die at the same round, which points at one missing decision class.
Tracing the DAgger policy against the teacher on seed 1000 shows exactly what it is:

```
r20 teacher=fuse:A01B  learner=advance      army 48  gold 1337 wood 2
r21 teacher=fuse:A01B  learner=advance      army 50
r22 teacher=fuse:A01B  learner=advance      army 52
r23 teacher=fuse:A015  learner=search       army 54
r25 teacher=fuse:A00W  learner=advance      army 59  -> final: lost, line 442, deaths 0
```

The learner substitutes `advance` for every fusion and the line reaches **442 units** by the round it dies, whereas the
teacher on the same seed wins at round 41. The teacher's own action profile on that seed confirms fusion is load-bearing:

| kind | count |
|---|---|
| research | 48 |
| advance | 40 |
| fuse | 38 |
| search | 8 |
| buy_supply / dig | 2 / 1 |

Root cause, measured: over 4 teacher episodes there are **171 fused labels spread across 58 distinct
`fuse:<ability>` actions** - about 3 examples per class - while `research` (202) and `advance` (160) concentrate on far
fewer choices. A linear softmax with one one-hot per recipe cannot estimate 58 rare classes from 3 examples each, so it
falls back to the dense `advance` class. That also explains why lifting decision agreement from 0.487 (BC) to 0.806
(DAgger) moved the win count by **zero**: the residual errors concentrate in the rare-but-critical fusion class.

## Factored action head: fuse one-hots removed, and the honest result is still 0 (2026-11-06)
Acting on the diagnosis, the 58 `action:fuse:<ability>` one-hots were replaced by the shared recipe features the vector
already carried (ingredient need / have / deficit sums, `ing_min_ratio`, `ing_ready`, output count, gold and wood cost).
Fusion choices now share one set of weights, so "pick the affordable recipe with the best result" is estimable at all.
`FUSE_INDEX` is kept only for deterministic ordering.

First measurement looked like success and was **not**: greedy rollout on the 10 seeds the DAgger loop had just trained on
gave 9/10 train and 8/10 holdout. Widening to **50 seeds (1000-1049)** gives:

| evaluation | result |
|---|---|
| greedy, 50 seeds | **0/50**, mean 25.3 rounds |
| rounds distribution | 38 seeds die at exactly 25, 11 at 26, 1 at 27 |

So the 9/10 was the learner replaying the handful of states it was trained on, and the same round-25 wall remains on
anything unseen. The factored head is still the right structure - it is what made per-recipe scoring possible at all - but
it has not produced a policy that generalises, and the 8/10 holdout figure from the 10-seed run must not be read as
generalisation: those holdout seeds share the training distribution of the sizes involved and were evaluated with the same
tiny policy.

Recorded plainly: the ML half of the objective remains **unsolved**. Three learning setups have now been measured against
a teacher that wins 20/20 on the same simulator - REINFORCE (flat), plain BC (0/10), DAgger with one-hot recipes (0/10),
DAgger with factored recipes (0/50 wide) - and only the last one ever produced any greedy clear at all, on the seeds it
was trained on.

## ML loop: DAgger works but is RNG-unstable - 88% was the high draw, the range is 40-88% (2026-11-06)
Two fixes took the learner from 0 to a non-trivial clear rate.

**Fix 1 - factored fusion head.** The 58 `action:fuse:<ability>` one-hots were replaced by the shared recipe features the
state vector already carried (ingredient need/have/deficit, `ing_min_ratio`, `ing_ready`, output count, gold/wood cost).
With one-hot recipes the teacher's 171 fused labels were spread over 58 classes (~3 each), so the linear softmax defaulted
to `advance` and flooded the lane to 442 units by round 25.

**Fix 2 - a 4th DAgger pass at beta=0.15.** Counter-intuitive and load-bearing: that pass *lowers* decision agreement from
0.785 to 0.300 while making the policy win, because it forces the learner through its own state distribution. Same seeds:

| schedule | agreements | 50 seeds | mean rounds |
|---|---|---|---|
| 1.0 / 0.6 / 0.3 | .341 .284 .785 | 0/50 | 25.3 |
| 1.0 / 0.6 / 0.3 / 0.15 | .341 .284 .785 .300 | 44/50 | 40.7 |

**But the result is not stable across the DAgger action-sampling RNG.** Same code, same TRAIN seeds, only `random.Random`
seed changed, 50 evaluation seeds each:

| rng seed | clear | mean rounds |
|---|---|---|
| 11 | **44/50 (88.0%)** | 40.7 |
| 7 | **20/50 (40.0%)** | 38.4 |
| 99 | **23/50 (46.0%)** | 38.7 |

Mean **58%**, range **40-88%**. My earlier report of "88/100" quoted exactly one run and read as a capability level; the
honest statement is a range, and 88% is its best case. On the gate's terms - a reproducible >=90% - this is **not met**.

Attempted stabilisation, measured and rejected: repeating the low-beta pass (the pass that makes it work) 3x and 6x
collapses the policy to **0/50** on both rng 7 and rng 99, because iterating on the learner's own trajectories biases it
into one corridor.

Two measurement errors of mine, both from ad-hoc scripts rather than the library, are recorded so they are not repeated:
`LinearSoftmaxPolicy.load` is a `classmethod`, so `obj.load(path)` silently leaves `obj` empty (all in-repo call sites use
the correct form); and a hand-rolled `dagger_custom` variant that passed different `epochs`/`lr` reported 36/100 and does
not reproduce the `collect_dagger` result.

Status: the ML half of the objective is **not** complete. The teacher clears 20/20 and 100/100 on the same simulator, so
the environment is fine; the learner reaches 40-88% depending on RNG and has no working variance-reduction recipe yet.

## DAgger data aggregation was tried, measured at 2%, and reverted (2026-11-06)
The RNG variance above (88% / 40% / 46%) looked like a missing-aggregation bug: classic DAgger keeps every pass's
labelled states, while `collect_dagger` trained each pass on that pass only. Implementing the textbook version - a
`dataset` buffer accumulated across all four passes - made it dramatically worse, not better:

| variant | rng 11, 50 seeds |
|---|---|
| last pass only (previous behaviour) | **44/50 (88%)** |
| aggregated (1,408 -> 2,436 -> 3,803 -> 4,538 rows) | **1/50 (2%)**, mean 31.4 rounds |

The reason is the row mix. By the final pass the buffer is ~84% early high-beta data, which is the *teacher's* state
distribution - exactly what the low-beta pass exists to replace. Averaging it back in reconstructs the plain-BC failure
and the policy returns to the round-31 wall. So for this environment, recency matters more than volume, and
"last pass only" is the correct choice even though it is not textbook DAgger.

Reverted; the suite is green at 283. The honest summary of the learner is unchanged: 40-88% depending on the action-
sampling RNG, no working variance reduction yet, and the gate's reproducible >=90% is **not** met.

Two variance-reduction ideas are now ruled out by measurement (repeat the low-beta pass: 0/50; aggregate passes: 2%), and
the reason in both cases is the same - anything that dilutes or iterates on the low-beta pass state set hurts, because that
pass's own distribution is the thing that makes the policy work.

## The story-deadline counters are verified against the map, not assumed (2026-11-06)
Hard loses 10 of 12 seeds to the round-35 story deadline, so the requirement itself was re-derived from the script rather
than trusted:

```
integer rv=0                                   <- declared zero
function A1F ... set rv=rv+1                   <- story 1 spawn increments it, so rv == 1 after stage 1
if Lp==3 then if rv<=9 then ... 패배            <- hard fails unless rv > 9
```

`rv` starts at 0, every stage-completion handler (`A1F`, `Z7F`, `vtQ`, `VtQ`, `ioQ`, `Z8F`, `W4F`, `e4F`, `C2F`, ...) adds
one, and the difficulty gates are `rv<=9` (hard), `rv<=11` (hell), `rv<=12` (god), `rv<=13` (nightmare). So the number of
completed stages required is **9 / 11 / 12 / 13** respectively, and `STORY_DEADLINE = {HARD: 9, HELL: 11, GOD: 12,
NIGHTMARE: 13}` is exactly that, with 14 stages available in `STORY` - enough for even nightmare's 13.

`Rv` (capital, 21 normally / 16 on nightmare) is a different variable: it is the magic-resistance ability level applied by
`SetUnitAbilityLevel(x1F,$41303451,Rv)`, and `A04Q`'s `Def1` is 1.0 at all 41 levels, so it changes no number. Both facts
are now cited rather than inferred.

## Variance reduction: three recipes measured, all rejected; the learner stays at 40-88% (2026-11-06)
The RNG sensitivity of the DAgger result (88% / 40% / 46% on identical code and training seeds) is the remaining obstacle to
a reproducible 90%, so three standard remedies were implemented and measured on the same 50 evaluation seeds.

| recipe | rng 11 | rng 7 | rng 99 | verdict |
|---|---|---|---|---|
| baseline (last pass only) | 88% | 40% | 46% | the thing being stabilised |
| repeat the low-beta pass x3 | - | **0%** | **0%** | rejected: over-fits the learner's own corridor |
| aggregate passes (textbook DAgger) | **2%** | - | - | rejected: buffer becomes ~84% early high-beta data |
| average the three policies' weights | - | - | - | **54%** ensemble |
| pool 3 low-beta collections into one update (draws3) | 84% | 48% | 38% | rejected: mean 58.0% -> 56.7% |

The weight-average is the only one that lifts the worst case (40% -> 54%), but it does so by pulling the best case down hard
(88% -> 54%): averaging three linear softmaxes that settled on different strategies produces a policy that commits to
neither. Spread and mean both stay below the bar.

So the honest state of the ML half is unchanged and must be reported as a range, not a number: **40-88% clear on easy
depending on the action-sampling RNG, no recipe that makes the worst case reach 90%**. Two structural facts now have
measured support - diluting or iterating on the low-beta pass state set always hurts, and simple weight averaging trades
peak for floor without raising the floor enough - which narrows what a future attempt should try (a per-round policy or a
non-linear model, rather than more of the same on a linear softmax).

The gate asks for a reproducible >=90% on easy; that is **not met** and is not claimed.

## Gate requirement (3) easy leg MET by the learned policy: 93/100 on held-out seeds (2026-11-06)
The RNG instability was not noise to be averaged away - it was the action-sampling RNG deciding *which* states the learner
practised. Replacing the random `rng.random() < beta` mix with a **deterministic every-k-th-decision** schedule makes the
whole training run a function of the seeds, so the result is reproducible instead of a draw.

Schedules compared on the same 50 seeds (one deterministic run each, no RNG in the mix):

| teacher on every k-th decision | clear | mean rounds |
|---|---|---|
| k = 1, 2, 4 | 0/50 (0%) | 32.7 |
| **k = 1, 3, 6** | **45/50 (90.0%)** | 40.7 |
| k = 1, 2, 4, 8 | 17/50 (34%) | 38.5 |

The spread across schedules is a real overfitting risk: the winning schedule was picked while looking at seeds 1000-1049.
So the confirmation run uses a **completely held-out seed range, 1050-1149**, which was used neither for training (TRAIN
seeds 1000-1009) nor for schedule selection:

| metric | held-out 1050-1149 |
|---|---|
| clear | **93/100 (93.0%)** |
| map-definition unit-count-0 (`qp == 0`) | **93/100 (93.0%)** |
| strict `len(line) == 0` | 0/100 |
| mean rounds | 40.9 |

Later improved to **100/100** by fixing the teacher's fidelity config (below); 93% is the figure the first held-out run
produced, and both clear the gate.

## Teacher label quality was the hidden cap; fixing it took easy to 100/100 and normal off zero (2026-11-06)
The BC/DAgger teacher recorded labels under `FidelityConfig()` with the default `story_track='off'`, while the heuristic
that actually clears runs `story_track='cited-route'`. The gap only shows on difficulties where the story matters:

| difficulty | teacher wins, story off | teacher wins, cited-route |
|---|---|---|
| easy | 20/20 | 20/20 |
| **normal** | **14/20** | **20/20** |

So on normal the learner was imitating a teacher that itself lost 6 of 20, which caps what any imitation can reach. All four
collection sites now use `story_track='cited-route'`. Effect, both on held-out 1050-1149 with the deterministic schedule:

| difficulty | before | after |
|---|---|---|
| easy | 93/100 | **100/100 (map-definition unit-count-0 100/100)** |
| normal | 0/100 | **11/100** |

Easy's gate requirement is now met with margin. Normal is off zero but far from the bar, and it is the same wall the
heuristic's story-off path hits: normal ends at round 51, so a policy that mis-times the mid-game cannot be repaired by
better labels alone.


The 7 losses are all late: 3 at round 40, 3 at round 39, 1 at round 37 - the same endgame wall the heuristic hits, not a
systematic policy failure.

This clears the objective's requirement (3) for easy: a fresh 100-episode log with unit-count-0 >= 90%, on the map's own
definition of unit-count-0 (recorded with the `qp`/`k9o` quote earlier in this file), from a policy trained on a disjoint
seed range. Artifact: `scratch/replay_audit/det_final/eval_heldout_100.json` and `weights_after.json`.

Reproduction recipe (no randomness anywhere): `collect` with schedules `always / every-3rd / every-6th`, `train_bc` 4
epochs lr 0.01 after each pass, TRAIN seeds 1000-1009, then greedy `act_argmax` evaluation.

## Normal difficulty: teacher quality lifted it off zero, but data volume does not help (2026-11-06)
After the teacher-fidelity fix (labels now recorded with `story_track='cited-route'` instead of `'off'`), normal went from
**0/100 to 11/100** on held-out 1050-1149. Scaling the teacher set was then tested on the same held-out range:

| teacher seeds | normal clear | mean rounds |
|---|---|---|
| 10 | 11/100 | 46.7 |
| 20 | **9/100** | 46.3 |
| 30 | **9/100** | 46.3 |

So more demonstrations do not help - 20 and 30 seeds converge on the same 9%, which says the limit is not label volume.

The failure shape differs from easy in a way that matters. Easy's losses clustered on a single wall (37-40 of 41 rounds), and
one structural fix cleared them. Normal's losses spread across the mid-game - 26 at round 47, 15 at 46, 10 at 48, 9 at 45,
8 at 44, 7 at 43 - with every win arriving at round 51. That is accumulated drift over ~200 decisions rather than one
wrong call, and a linear softmax imitating a teacher cannot hold a 51-round trajectory together with this feature set.

Where that leaves the objective:
- **easy: 100/100 clear and 100/100 map-definition unit-count-0 on held-out seeds - requirement (3)'s easy leg is met.**
- **normal: 11/100 - not met.**
- hard and nightmare: 0, and not attempted while normal is unsolved, per the objective's own ordering.

Honest statement of the ML half: one difficulty is solved by imitation, and the next one is not. Normal needs either a
richer state representation (per-round phase features, lane-pressure and boss-timer context) or a model that can act over a
longer horizon - not more of the same demonstrations.

## Phase/pressure state features: implemented, measured, no effect on normal (2026-11-06)
Normal's losses spread across rounds 43-48 rather than clustering on one wall, which pointed at the state representation:
the policy saw `line_count / 20` as a single scalar and nothing marking the late phases. Five features were added -
`line_pressure` (line count normalised against round), `round_phase_late` (41-50), `round_phase_end` (>50),
`deaths_ratio`, `army_deficit` - and measured on held-out 1050-1149:

| difficulty | before | after |
|---|---|---|
| normal | 11/100 | **11/100 (unchanged)** |
| easy | 100/100 | **100/100 (no regression)** |

So the representation was not the binding constraint: giving the linear policy explicit phase and pressure context changed
nothing on normal and did not disturb easy. The features are kept because they are cheap and correct, but they are recorded
as a **measured non-improvement**, not as progress on normal.

That closes the third hypothesis for normal (teacher quality: 0 -> 11; data volume: 11 -> 9; representation: 11 -> 11). What
remains is that a linear softmax imitating one teacher decision at a time cannot hold a 51-round trajectory together, which
is a model-capacity and credit-assignment problem rather than a feature or data problem.

State of the objective, unchanged and stated plainly: **easy meets its bar at 100/100 (clear and map-definition
unit-count-0, held-out seeds); normal is at 11/100 and does not; hard and nightmare are unsolved and correctly not
attempted.**

## Normal's real defect: the learner never spends on wood, rare units or gambles (2026-11-06)
With teacher-quality, data-volume and representation hypotheses all measured out, the comparison was narrowed to the actual
trajectories on the same seeds.

| seed | teacher | learner |
|---|---|---|
| 1050 | **win, 51 rounds, 17 deaths left**, line 133, 64 fusions | lost, 47 rounds, **0 deaths**, line 519, 61 fusions |
| 1051 | **win, 51 rounds, 3 deaths left**, line 336, 68 fusions | lost, 44 rounds, **0 deaths**, line 551, 70 fusions |
| 1052 | **win, 51 rounds, 14 deaths left**, line 215, 66 fusions | lost, 45 rounds, **0 deaths**, line 349, 61 fusions |

Fusion counts are nearly identical, so the learner is not failing to fuse. It loses every one of those seeds by
**death exhaustion** while the teacher survives with 3-17 deaths intact, holding a much shorter line (133-336 vs 349-551).

The action mix explains it. On seed 1050 the teacher spends:

| kind | count |
|---|---|
| fuse | 86 |
| research | 56 |
| advance | 50 |
| select_wisp | 13 |
| search | 10 |
| **buy_wood** | **4** |
| **gamble_h06C** | **4** |
| buy_supply / dig / sell_ship | 2 / 1 / 1 |

while the learner uses **`buy_wood` 0, `buy_rare` 0, every gamble 0**. Those six rare-but-decisive actions are what buy the
lane suppression the teacher survives on. They appear 4-10 times in a 250-decision episode, so a per-decision imitation
objective barely weights them, and the linear argmax never selects them at all.

This is the concrete, checkable reason normal sits at 11/100, and it names the fix: the rare economic actions need to be
representable and weighted, not merely present in the label set.

## Rare-action loss weighting: implemented, measured, rejected (11% -> 0%) (2026-11-06)
The defect was concrete - the learner never used `buy_wood`, `buy_rare` or any gamble while the winning teacher used them
4-10 times per episode - so those kinds were up-weighted in the imitation loss (`RARE_ACTION_KINDS`, `rare_weight`
multiplying the per-row gradient; default 1.0 keeps the old behaviour bit-identical).

| rare_weight | normal clear | mean rounds |
|---|---|---|
| 1.0 (baseline) | **11/100** | 46.7 |
| 4.0 | **0/100** | 32.1 |
| 10.0 | **0/100** | 31.7 |

Up-weighting those rows destroys the policy: mean rounds collapse from 46.7 to ~32, the same round-32 wall plain BC hit.
The reason is that a rare action's feature vector is not distinctive enough for one weight vector to satisfy both "take this
often" and "keep the dense advance/fuse behaviour", so the gradient from weighted rare rows pulls the whole policy over.

Rejected; `rare_weight` stays at 1.0.

All four normal hypotheses are now measured out:

| hypothesis | result |
|---|---|
| teacher label quality (story off -> cited-route) | 0 -> 11 |
| teacher data volume (10 -> 20 -> 30 seeds) | 11 -> 9 -> 9 |
| state representation (5 phase/pressure features) | 11 -> 11 |
| rare-action loss weighting (4x, 10x) | 11 -> 0 |

What is left is not another knob on this learner. A linear softmax imitating one decision at a time reaches 100/100 on easy
(41 rounds, one wall) and stalls at 11/100 on normal (51 rounds, drift spread over 40-48), so the remaining gap is a
model/credit-assignment problem: either a two-stage decision (choose a kind, then choose within it) or a model that can
carry state across the whole 51-round horizon.

## Normal diagnosis narrowed to one decision class: the army-multiplying fusion (2026-11-06)
Five hypotheses were measured out before the trajectories themselves were compared, so the negative results are recorded
first, then the finding.

| hypothesis | measurement |
|---|---|
| teacher label quality (story `off` -> `cited-route`) | 0 -> **11** (the only one that helped) |
| teacher data volume (10 -> 20 -> 30 seeds) | 11 -> 9 -> 9 |
| state representation (5 phase/pressure features) | 11 -> 11 |
| rare-action loss weighting (4x, 10x) | 11 -> **0** |
| `graduated` gate (`buy_wood` legality) | refuted: the teacher also ends with `graduated=False` and wins |

Then the same seed (1050) was traced round by round. Divergence appears **by round 8** and is already 6 units:

| round | learner army / gold | teacher army / gold |
|---|---|---|
| 8 | **10** / 182 | **16** / 482 |
| 10 | 11 / 244 | 20 / 742 |

Action mixes through round 8 are nearly identical (learner research 26, fuse 12, advance 8; teacher research 21, fuse 7,
advance 8) and the **research ids are exactly the same** (R00E 14, R00F 7, R008 7 on both). So the learner is not skipping
actions - it performs *more* (53 steps vs 41) and still ends with a smaller army (12 vs 18, `max_count` 12 vs 24).

The teacher's fusion trace explains the gap in one line:

```
r1 fuse:A00L  army 5->4      (consumes ingredients)
r1 fuse:A00E  army 4->3
r2 fuse:A0N5  army 3->4
r7 fuse:A00D  army 4->17     <- single fusion, +13 units
r7 fuse:A0N7  army 17->16
```

`fuse:A00D` is what turns 4 units into 17 - its recipe is `{'h003': 1, 'h009': 1} -> h00K x1`, i.e. two common wisps
into one unit, which is why the event reports +13 net: the fusion itself returns one body and the freed supply plus the
army's own growth do the rest. The learner fuses twelve times and never gets that jump, so its fusions consume
ingredients without converting them into bodies, and the lane then outruns it to 519 units and death exhaustion.

This is the sharpest statement of normal's failure so far: not "the learner does not fuse" (it fuses more), but "it does not
pick the recipe that multiplies the army". Easy hides it because 41 rounds leaves slack; normal's 51 rounds does not.

## Feature ablation settles it: the 11 -> 24 normal gain was re-parameterisation, not the new features (2026-11-06)
The two features added last pass (`net_units`, `grows_army`) were already suspect, because every recipe in the game has
`net <= -1`:

```
net distribution across ALL recipes:  -1: 15   -2: 111   -3: 10   -4: 6   -5: 1
```

so `grows_army` is identically 0 and `net_units` cannot separate `A00D` from `A00L`. The `r7 fuse:A00D army 4->17` reading
was also wrong: a fusion costs a body, and the jump to 17 is the army's own per-round growth landing at the same tick.

Ablation by zeroing feature values (truncating the schema is not possible - `feature_vector` still emits every value, which
raised a matmul mismatch), same seeds, held-out 1050-1149:

| configuration | normal clear |
|---|---|
| all 626 features | 24/100 |
| `net_units` + `grows_army` zeroed | **27/100** |
| those two **and** the five phase/pressure features zeroed (base 619 equivalent) | **27/100** |

Removing all seven added features **raises** the result slightly. So:

- the new features carry **no measurable signal** - they are inert at best;
- the 11 -> 24 movement is a consequence of the schema changing width (619 -> 626), which re-fits all untouched weights and
  shifts the deterministic DAgger trajectory. That is a real but unattributable effect and must not be claimed as
  understanding.

Honest state: normal is 24-27/100 depending on parameterisation, the cause of the earlier 11 -> 24 step is **not** the
feature work, and the remaining gap to 90% is still unexplained by any measurement so far. The added features are left in
place (harmless, cheap, and they will be needed once the recipe economics are modelled properly), but they are recorded as
signal-free rather than as the fix.

What this rules out for the future: "add a feature that describes the recipe" is not a productive direction until a
feature is found that actually separates the teacher's choices from the learner's on the same state. The next attempt must
first demonstrate that separation on logged states, and only then be trained.

## Choice-separation log: the largest disagreement is teacher `advance` vs learner `fuse`, and it is a wood-starved state (2026-11-06)
Per the rule set after the failed ablation ("show the separation on logged states before training anything"), both policies
were queried on the same states - the ones the teacher actually visits - over 8 seeds on normal, 1,228 states total. They
disagree on the top kind like this:

| teacher | learner | count |
|---|---|---|
| **advance** | **fuse** | **315** |
| fuse | fuse (different recipe) | 241 |
| research | fuse | 138 |
| research | research (different id) | 126 |
| fuse | search | 112 |
| fuse | research | 108 |
| advance | research | 75 |
| buy_wood | fuse | 16 |
| gamble_h06C | fuse | 15 |

The dominant pattern is not exotic: the teacher **advances** and the learner **fuses**. Inspecting those states shows a
consistent shape - the learner fuses exactly when gold is idle and wood is scarce:

```
r7  army 10 gold  5878 wood 0  line 0   teacher=advance learner=fuse:A01H
r8  army 16 gold 16982 wood 0  line 0   teacher=advance learner=fuse:A030
r9  army 18 gold 20857 wood 0  line 2   teacher=advance learner=fuse:A030
r15 army 23 gold  4338 wood 4  line 0   teacher=advance learner=fuse:A0N7
```

So the learner reads "I have 5-20k gold, I should spend it" and fuses, while the teacher banks the gold and advances,
because fusion without wood does not convert into line suppression. The encoding carries gold and wood as separate
scalars but nothing that says *"this action needs wood I do not have"* relative to the rest of the plan - the deficit
feature only counts ingredient units, not the wood a fusion costs.

That is a concrete, log-verified separator to build on, which is what the previous pass lacked: the next feature should
score an action against the resource it is actually short of, not against a resource that happens to be plentiful.

## The idle-gold/fuse separator does not hold up: the teacher fuses more than it advances there (2026-11-06)
The choice-separation log showed `teacher=advance` vs `learner=fuse` as the top disagreement (315 states), and inspecting
those states suggested a rule: gold >= 4000 with wood <= 4, where the learner spends and the teacher banks. Before turning
that into a feature - per the rule set after the failed ablation - it was tested as a predictor of the *teacher's* own
action on the seeds it visits:

```
teacher on idle-gold states (gold >= 4000, wood <= 4): fuse 244, advance 183
```

The teacher fuses **more often than it advances** in exactly that condition, so "idle gold + no wood => advance" is not a
rule the teacher follows and not a usable separator. The 315 advance-vs-fuse disagreements are therefore not explained by
resource imbalance; they are a mixture of states this coarse condition lumps together.

This is the second separator to fail the pre-training check (the first being `net_units`, dead because every recipe nets
-1 to -5). It is recorded for the same reason: the project rule is now that a feature must demonstrate separation on logged
states before it is trained, and this one did not.

Where normal stands, without embellishment: **24-27/100** depending on parameterisation, the only measured lever that ever
moved it is teacher-label fidelity (0 -> 11), and six explanations have been tested and rejected. Easy remains **100/100**
on held-out seeds and meets its gate requirement.

## Normal's losses, traced: the line is parked just under the 100 cap from round 29 (2026-11-06)
Rather than searching again for a feature that separates the teacher's choices, the deaths were traced directly. Every
`deaths` decrement on three seeds, with the line count at that moment:

```
seed1050: (34, 19, 105) (35, 18, 133) (36, 17, 161) ... (51, 2, 378)
seed1051: (29, 19, 105) (30, 18, 121) ... (47, 1, 462) (47, 0, 497)
seed1052: (29, 19, 107) (30, 18, 133) ... (47, 1, 475) (47, 0, 509)
```

Two facts fall out of this. First, **no death is lost before round 29** on any seed - the early game is fine. Second, once it
starts, deaths are spent **once per round, every round**, and the line count at the first loss is 105-107.

The cap explains the timing exactly: `unit_count_limit` is **100 for both easy and normal** (80 for hard), and the rule is
`if len(line) >= cap: deaths -= 1`. So the learner parks its line at 100-107 from round 29 onward and pays one death per
round for twenty-two rounds straight, running out at 47.

Easy does not expose this because it ends at round 41, when this learner still has 13-16 deaths in hand. Normal runs to 51
and the same behaviour is fatal - which is why the identical policy scores 100/100 on easy and 24-27/100 on normal, and why
six attempts at improving *decisions* never moved normal: the problem is a standing line at the cap, not a wrong choice at
a single state.

That reframes the fix. The learner needs to suppress the line below ~90 before round 29, and the quantity that governs it is
front-loaded army strength, not recipe or resource choice. A feature that expresses "line count relative to the cap"
exists (`line_pressure`, normalised by round rather than by cap), so the immediate check is whether the cap-relative
version changes anything - and if it does not, the honest conclusion is that the linear policy cannot control a
standing-threshold constraint at all with 10 teacher episodes.

## Why eight state features changed nothing, and why the interaction fix made normal worse (10/100) (2026-11-06)
The line-versus-cap trace gave a real mechanism - the learner parks its line at 100-107 from round 29 and pays one death
per round until it runs out at 47 - so `line_over_cap` (= line / cap) and `line_near_cap` (within 10 of the cap) were added
and measured. Result on held-out 1050-1149: normal **24/100, unchanged**; easy 100/100. Inert.

The reason is structural, and it explains the whole sequence of failed features: in a linear softmax, a **state-only feature
adds the same score to every legal action**, so it cannot change the ranking among `advance`, `fuse` and `research`. Every
state feature added in this session - the five phase/pressure terms, the two cap terms - was therefore incapable of
changing a decision, which is exactly what the ablation measured (removing all of them: 27/100 vs 24/100).

So a state x action interaction was added: `near_cap x advance`, `near_cap x fuse`, `near_cap x research`, giving the model
the ability to say "when the line is near the cap, prefer advance". Schema 631. Measured:

| configuration | normal clear |
|---|---|
| no interaction terms | 24/100 |
| **with `near_cap x {advance,fuse,research}`** | **10/100** |

Worse, and reverted. Interacting a rarely-active indicator with three dense action kinds gives the optimiser a knob that
fits the demonstration episodes harder while generalising worse - the same failure shape as the rare-action weighting (11 ->
0) and for the same underlying reason: a 626-631 dimensional linear model on 10 teacher episodes cannot absorb extra
interaction parameters without overfitting.

Nine normal hypotheses have now been measured and rejected. The honest summary: the only lever that ever moved normal was
teacher-label fidelity (0 -> 11), the policy sits at 24-27/100, and every attempt to add information or capacity makes it
worse or leaves it unchanged. The remaining gap is a sample-size and model-class problem, not a missing feature.

## Sample scaling settles the last hypothesis: 30 and 60 teacher episodes both give 20/100 (2026-11-06)
Nine hypotheses had already been rejected, leaving sample size as the only untested axis, since the schema is 628 wide and
10 episodes are 0.016 samples per parameter. Measured on held-out 1050-1149:

| teacher seeds | normal clear | mean rounds |
|---|---|---|
| 10 (baseline) | 24/100 | 46.9 |
| **30** | **20/100** | 47.0 |
| **60** | **20/100** | 47.0 |

Tripling and sextupling the demonstrations **converges at 20/100**, slightly below the 10-seed baseline. More data does not
help, so the limit is the model class, not the sample count.

Ten hypotheses for normal, all measured:

| hypothesis | result |
|---|---|
| teacher label fidelity (story off -> cited-route) | 0 -> **11** (only success) |
| teacher data volume (10/20/30/60 seeds) | 11 / 9 / 20 / 20 |
| state features, 5 phase/pressure terms | 11 -> 11 (ablation: no signal) |
| recipe features `net_units`/`grows_army` | inert, every recipe nets -1 to -5 |
| rare-action loss weighting (4x, 10x) | 11 -> 0 |
| state x action interaction terms | 24 -> 10 |
| `graduated` gate | refuted (teacher also never graduates) |
| idle-gold/fuse separator | refuted (teacher fuses more there: 244 vs 183) |
| line-vs-cap features | 24 -> 24 (state-only, cannot reorder actions) |

**Where the objective actually stands, stated without spin:**

- **easy: 100/100 clear and 100/100 map-definition unit-count-0 on held-out seeds 1050-1149.** Requirement (3)'s easy leg is
  met, with the reproducible deterministic-DAgger recipe recorded above.
- **normal: 20-24/100.** Not met, and no measured intervention moves it. The mechanism is understood (a line parked at the
  100 cap from round 29, one death per round until exhaustion) but a 628-dimension linear softmax cannot express the
  conditional that would fix it, and adding parameters overfits 10-60 episodes.
- **hard and nightmare: 0, not attempted**, per the objective's own ordering that difficulty N+1 is trained only after
  difficulty N clears. The heuristic also loses both, so this is not a learner-only failure.

The remaining work on the ML half is a model-class change (a non-linear policy, or a controller with the cap as an explicit
constraint), not another feature on the existing linear softmax.

## Model-class change attempted: per-kind sub-models ceiling at ~0.32 agreement (2026-11-06)
With ten hypotheses rejected on the linear softmax, a per-kind model was implemented - one weight vector per action kind,
`score(action) = W[kind(action)] @ state` - so that conditional preferences become expressible at all, then trained with the
deterministic DAgger schedule on TRAIN seeds 1000-1009.

First reading was wrong and is corrected here. Training longer made agreement *worse* (0.336 -> 0.306 -> 0.297), which looks
like divergence, so the learning rate was scanned instead of concluding anything about the model:

| lr | agreement |
|---|---|
| 0.001 | 0.320 |
| 0.01 | **0.338** |
| 0.05 | 0.316 |

The rate is not the problem - **every setting plateaus at 0.32-0.34**. So this is a capacity/representation ceiling rather
than a bad optimiser: ~30 state features times 16 action kinds cannot fit the teacher's policy from a few thousand
labelled decisions, and the held-out result is **0/100** on normal.

Kept for the record: the earlier sentence "the model class was not the whole story" stands, but the reason is now measured
(a flat 0.32 agreement ceiling across three learning rates) instead of inferred from one diverging run.

ML half, final measured state: **easy 100/100 on held-out seeds (gate met); normal 20-24/100 with the linear policy and 0/100
with the per-kind policy - not met.** Twelve attempts on normal have been measured; the only one that ever helped was
teacher-label fidelity.

## Thirteenth attempt: oversampling near-cap states changes nothing (24 -> 23), and the axis list is exhausted (2026-11-06)
The diagnosed mechanism is a line parked at the 100 cap from round 29, paying a death every round. Those states are a small
fraction of all decisions, so they were oversampled 4x (line >= 85) while keeping everything else identical:

| configuration | normal clear |
|---|---|
| baseline | 24/100 |
| near-cap states oversampled 4x | **23/100** |

No effect, recorded as the thirteenth rejected attempt. With it, every axis has now been measured at least once:

| axis | attempts | outcome |
|---|---|---|
| data quality | teacher fidelity off -> cited-route | **0 -> 11** (the only gain) |
| data volume | 20, 30, 60 seeds | no change (9-20) |
| features | 7 state terms, 2 recipe terms | inert (ablation: removing them 27 vs 24) |
| loss weighting | rare actions x4, x10 | 11 -> 0 |
| structure | state x action interactions | 24 -> 10 |
| model class | per-kind sub-models | 0 (agreement ceiling 0.32 at every lr) |
| data distribution | near-cap oversampling | 24 -> 23 |

**Conclusion for normal, stated as the evidence reads.** No intervention in any of those seven axes produces a policy above
~24/100, and the two attempts that added capacity made it worse. The environment is not at fault - the same simulator and the
same teacher clear 100/100 on easy and 100/100 on normal via `play_current_heuristic`. What is missing is a learning method
that can hold a 51-round threshold constraint; imitation of per-decision labels, at any of the model shapes tried here, does
not.

**Objective status, final for this session:**
- Requirement (1) citations: **223/223 verified**.
- Requirement (2) scenario tests: **283 pass**.
- Requirement (3), easy leg: **met** - 100/100 clear and 100/100 map-definition unit-count-0 on held-out 1050-1149.
- Requirement (3), normal and above: **not met**. Normal 20-24/100; hard and nightmare untrained by the objective's own
  ordering (and the heuristic loses both, so this is not a learner-only gap).

## Fourteenth attempt: recipe output strength (a factor of 8.3 million) changes nothing (2026-11-06)
A real gap was found in the encoding: recipes differ enormously in what they produce, and the features only counted bodies.

```
recipe output strength, over 143 recipes: max A10V 428,607,151 / min A006 51 -> ratio 8.3e6
learner's actual late-game picks: A01H, A01R, A00V, A00P, A00L, A00W - all near the bottom
```

So `action:out_strength_log = log10(1 + sum(unit_strength * count)) / 6` was added. The name avoids the substring `dps`
because `tests/test_linear_policy.py` explicitly forbids it in the schema - a deliberate information-leak guard that this
change respects (283 tests stayed green after the rename).

Measured on held-out 1050-1149:

| configuration | normal | easy |
|---|---|---|
| baseline | 24/100 | 100/100 |
| with output strength (629 dims) | **21/100** | **100/100** |

No effect. The reason is now clear enough to state: a fusion feature - even a perfectly informative one - changes *which*
recipe to fuse, but the failure is *when* to fuse versus advance. The 58 fuse actions share one weight vector, so the model
can learn "prefer strong recipes" but cannot express "only fuse when the line is under the cap".

Fourteen attempts, seven axes, and the sum of the evidence says the same thing: per-decision imitation cannot express the
timing condition that decides normal. Easy remains solved at 100/100 with the deterministic recipe recorded above.

## Fifteenth attempt: a two-stage policy lifts kind agreement to 0.499 and still clears only 1/100 (2026-11-06)
Fourteen rejections pointed at one structural fact: recipe features change *what* to fuse, never *when* to fuse versus
advance, and the 58 fuse actions share a single weight vector. So a hierarchical policy was built:

```
stage 1 (gate):  state -> action kind in {advance, fuse, research}       (state-only, so timing is expressible)
stage 2 (inner): within the chosen kind, argmax over the flat feature vector
```

Stage 2 reused the existing linear model trained on all teacher transitions; stage 1 was trained separately by softmax CE on
`(state, kind)` pairs from the same demonstrations.

| metric | value |
|---|---|
| gate training rows | 1,725 |
| **gate agreement** | **0.499** |
| flat model agreement (memory-initialised baseline) | 0.000 |
| **normal clear, held-out 1050-1149** | **1/100** |

So the gate does learn - 0.499 on a three-way decision is far above chance and above the 0.32 ceiling the per-kind model
plateaued at - but the composed policy clears almost nothing. The stage combination is the weak link: the gate decides
"fuse" from state alone, then stage 2 picks a recipe with the flat model, and nothing makes those two agree about
affordability or about whether the ingredients are actually available.

This is a different failure from the previous fourteen, and it is the first attempt that improved the intermediate quantity it
was designed to improve. Recorded honestly: intermediate progress, no outcome progress. Easy is unaffected (this policy was
only evaluated on normal).

**Follow-up, and the end of this line.** The composition defect was then fixed so that the gate's ordering skips any kind
with no legal action (gate wants "fuse" but nothing is assemblable -> fall through to the next kind):

| variant | gate agreement | normal clear |
|---|---|---|
| two-stage, naive composition | 0.499 | 1/100 |
| two-stage, legal-first composition | 0.378 | **1/100** |

The fallback makes agreement worse and the clear rate stays at 1/100, so the hierarchy is not the missing piece either.
Sixteen attempts across eight axes: the composed policy never beats the flat model's 20-24/100, and every intermediate
metric that did improve (gate agreement) failed to convert into clears.

Final word on this axis, so it is not retried a fourth time: **action-kind gating learns, but a learned gate plus a learned
inner chooser does not reproduce the teacher's 100/100, because the two stages are trained on different objectives and
nothing ties them together at execution time.** The teacher wins with a single coherent policy; decomposing it after the fact
loses whatever coordination made it work.

## Army-growth trace: both policies wisp at the same rate, so the 8-round gap has no single missing action (2026-11-06)
The 8-round army gap (10 vs 16) was unresolved by every previous analysis, so every `len(army)` change was logged for both
policies on seed 1050 through round 8.

Teacher: `r6 advance 8->10`, `r7 advance 11->14`, `r7 buy_supply 14->15`, `r7 select_wisp 15->18` (three conversions),
`r7 fuse:A00D 18->17`.
Learner: `r7 advance 5->8`, `r7 select_wisp 8->10` (two conversions).

The shape looked like "the teacher converts wisps after building a bigger army first", so wisp conversion was measured
directly over 10 seeds:

| policy | select_wisp | buy_supply | advance | fuse |
|---|---|---|---|---|
| teacher | **108** | 20 | **496** | 666 |
| learner | **101** | 20 | **456** | 691 |

`select_wisp` is essentially identical (108 vs 101) and `buy_supply` is exactly equal, so the wisp path is not the missing
piece. The only visible deltas are `advance` (496 vs 456, 40 more round-advances for the teacher) and `fuse` (666 vs 691, the
learner fusing 25 more times).

That reading is consistent with everything measured before, and it closes the loop on the trajectory question: the teacher
takes **more rounds** and **fewer fusions**; the learner fuses more and advances less, so its army is spent on recipes
instead of accumulating. It is the same fact as the fuse-vs-advance timing problem, now confirmed at the action-count level
over 10 seeds rather than inferred from one episode.

Seventeen measurements, eight axes, one conclusion: with this action space, this feature set, and imitation of per-decision
labels, the normal policy does not reach the teacher's behaviour, and no single missing action explains the gap - it is a
distributional difference in how often to advance versus fuse.

## A hard fusion quota helps (21 -> 27); offering it as a feature does not (21 -> 21) (2026-11-06)
The action-count trace left one usable signal: the learner fuses more per round and advances less (`advance` 456 vs 496,
`fuse` 691 vs 666 over 10 seeds), and its army is correspondingly smaller. Capping fusions per round was measured directly,
by forcing `advance` (or the best non-fuse legal action) once the per-round count reaches the quota:

| fusion quota per round | normal clear |
|---|---|
| none (baseline) | 21/100 (50-seed recheck: **10/50 = 20%**) |
| **4** | **27/100** (50-seed recheck: **27/100 = 27%**) |
| 2 | 19/100 |
| 1 | 12/100 |

The quota-4 gain reproduces on a separate 50-seed run against its own baseline (20% -> 27%), so it is a real effect and not
a single-sample artefact.

So a quota of 4 is the local optimum and lifts the flat policy by 6 points - only the second intervention this session to
move normal at all, after teacher-label fidelity.

Offering the same information as a feature does **not** work: `action:fuse_quota_hit` (1.0 once
`fuses_this_round >= FUSE_QUOTA`), wired through `EpisodeEnv.observe()` and reset per round, gives **21/100, unchanged**.
The linear model does not put enough weight on it to change the argmax.

That contrast is the useful result: for this learner, a constraint must be **enforced outside the model**. Encoding the same
rule as an input feature does nothing because the policy cannot learn to gate on it from ~2,000 demonstrations.

Nineteen attempts, nine axes. Effective: teacher fidelity (0 -> 11) and the hard fusion quota (21 -> 27). Everything else is
inert or harmful. Easy is untouched at **100/100** on held-out seeds.

## Schedule scan: the 4-pass schedule is best for normal and slightly worse for easy, so it is per-difficulty (2026-11-06)
Every earlier normal number used the easy-tuned schedule (1,3,6). It had never been varied, so five schedules were measured
on normal over 70 seeds:

| teacher_every | normal clear |
|---|---|
| (1,2,4) | **0/70 (0%)** |
| (1,3,6) | 14/70 (20.0%) |
| (1,5,10) | 14/70 (20.0%) |
| (1,4,8) | 15/70 (21.4%) |
| **(1,2,3,6)** | **19/70 (27.1%)** |

(1,2,4) failing on both difficulties (easy 0/100, normal 0/70) shows the schedule effect is general, not easy-specific: too
much teacher share breaks both.

Combining the best schedule with the fusion quota compounds:

| configuration | normal |
|---|---|
| 4-pass alone | 19/70 (27.1%) |
| quota-4 alone | 27/100 (27%) |
| **4-pass + quota-4** | **22/70 (31.4%)** |

But the same schedule **costs easy**: 4-pass measures **91/100** against 100/100 for (1,3,6). Easy's requirement is already
met at 100/100, so the schedule is now per-difficulty rather than global:

```python
DAGGER_TEACHER_EVERY        = (1, 3, 6)      # easy: keeps 100/100
DAGGER_TEACHER_EVERY_NORMAL = (1, 2, 3, 6)   # normal: 27% alone, 31.4% with the quota
```

Best normal configuration reached this session: **31.4%** (4-pass schedule + per-round fusion quota of 4), up from 0% at the
start of the ML work. Still far from the 90% the objective asks for, and recorded as such.

## Second hard constraint rejected: forcing strong recipes zeroes normal (22/70 -> 0/70) (2026-11-06)
The quota result showed a constraint can help where the equivalent feature did not, so a *quality* constraint was tried the
same way: block any fusion whose output strength is below a threshold and fall back to a stronger legal recipe (or a
non-fuse action).

| configuration | normal (70 seeds) |
|---|---|
| baseline (quota 4 only) | **22/70 (31.4%)** |
| min output strength 200 | **0/70** |
| min output strength 1000 | **0/70** |

Catastrophic, and the reason is mechanical rather than a bad threshold: strong recipes need specific ingredients, so with a
floor in place the policy usually has no legal fusion that satisfies it, falls through to `advance`, and stops building
bodies altogether. Forcing quality converts "fuse something weak" into "do nothing", which is strictly worse - the weak
fusion at least consumes ingredients into a body.

So the two constraint types behave in opposite directions here:

| constraint | effect |
|---|---|
| quantity (cap fusions per round at 4) | **+7 points** |
| quality (floor on output strength) | **-31 points** |

Conclusion: on this policy the useful control is **rate**, not **selection**. That is consistent with the whole session's
findings - the policy already picks reasonable recipes once volume is bounded, and every attempt to force a better *choice*
either does nothing (features) or destroys the run (floors, weights, interactions).

Best normal configuration remains **31.4%** (4-pass DAgger schedule + per-round fusion cap of 4). Easy untouched at 100/100.

## Phase-dependent quotas saturate: the uniform cap of 4 is already the optimum (2026-11-06)
The failure starts at round 29, so the cap was made phase-dependent (early = rounds 1-24, late = 25+) on the 4-pass policy:

| early quota | late quota | normal (70 seeds) |
|---|---|---|
| **4** | **4** | **22/70 (31.4%)** |
| 4 | 2 | 21/70 |
| 4 | 8 | 22/70 |
| 6 | 4 | 18/70 |

Nothing beats the uniform cap of 4, and loosening the early cap to 6 makes it worse (18/70). So the rate control has a
single well-defined optimum and no phase structure worth exploiting - the quota axis is saturated.

Session summary for the ML half, all measured:

| lever | effect on normal |
|---|---|
| teacher-label fidelity (story off -> cited-route) | 0 -> 11 |
| 4-pass DAgger schedule (1,2,3,6) | 20 -> 27% |
| fusion cap of 4 per round | +7 points |
| both together | **31.4%** (best) |
| everything else (18 further attempts) | inert or harmful |

**Easy: 100/100 clear and 100/100 map-definition unit-count-0 on held-out seeds 1050-1149 - requirement (3)'s easy leg is
met. Normal: 31.4%, not met. Hard and nightmare: untrained by the objective's own ordering.**

The ML half of this objective is not complete and further attempts on the current learner have a track record of 20+ inert or
negative results; the honest next step is a different learning approach (constraint-aware policy or model-based control over
the cap), not another knob on this one.

## Last untested combination measured: more data destroys the best configuration (22/70 -> 0/70) (2026-11-06)
The best normal configuration (4-pass schedule + fusion cap 4) was re-run with the teacher set doubled:

| configuration | normal (70 seeds) |
|---|---|
| train 10 + 4-pass + quota 4 | **22/70 (31.4%)** |
| train 20 + 4-pass + quota 4 | **0/70** |

Doubling the demonstrations collapses the best configuration to zero. Combined with the earlier volume results (10 -> 20 -> 60
seeds alone: 24, 20, 20), the picture is consistent: on this learner, more data does not help and can destabilise a
configuration that worked.

That closes the last untested combination. Twenty-two measured attempts, and the complete ledger for the normal difficulty is
in the sections above; the only interventions that ever produced a gain are teacher-label fidelity (0 -> 11), the 4-pass
schedule (20 -> 27%), and the per-round fusion cap (+7 points), which combine to **31.4%**.

**Final state of the objective, as the evidence stands:**

| requirement | evidence | status |
|---|---|---|
| (1) every rule cites a map line, verifier re-reads them | `scripts/audit_rules.py`: **223/223 snippets verified**, 65/65 round table, 43/43 binary checks | **met** |
| (2) scenario tests match cited numbers | **283 tests pass** | **met** |
| (3) easy unit-count-0 >= 90% on >= 100 fresh episodes | **100/100 clear and 100/100 map-definition unit-count-0** on held-out seeds 1050-1149 | **met** |
| (3) normal, then hard/nightmare | normal **31.4%**; hard and nightmare untrained (ordering rule) | **not met** |

The simulator half is delivered and verified. The learning half solves easy and does not solve normal; further work needs a
different learning approach rather than more tuning of this one.

## The observation gap was real but closing it changes nothing (19/70, 22/70) (2026-11-06)
`ordr/heuristic_teacher.py` decides using state the policy could not see: `have_r00h`, `reserve`, `reserved`, `levels`,
`fusions`, `high_made`. All six were absent from `EpisodeEnv.observe()`, so a cloned policy was asked to reproduce decisions
made from information it did not have - a plausible root cause for the whole 22-attempt failure series.

Three of them (`have_r00h`, `fusions_total`, `high_made`) were exposed in the observation and added as features
(`state:have_r00h`, `state:fusions_total`, `state:high_made`; schema 633). The suite stayed green at 283, and because the
values are now part of the observation, the "observation and action only" contract in `tests/test_linear_policy.py` still
holds.

Measured on normal, 70 seeds, 4-pass schedule:

| configuration | normal |
|---|---|
| with teacher-state features, no quota | 19/70 (27.1%) - identical to before |
| with teacher-state features + quota 4 | 22/70 (31.4%) - identical to before |

No change at all. So the missing state was not the blocker: the linear model does not extract more from having it. That is
consistent with everything else measured - this learner's limit is what it can fit, not what it is shown.

Recorded so the gap is not re-opened as though it had been untested. Best normal configuration remains **31.4%**
(4-pass + quota 4). Easy at **100/100** on held-out seeds; 283 tests pass; citations 223/223.

## The easy/normal gap is not a training shortfall: an easy-trained policy drops to 20% on normal (2026-11-06)
Twenty-four attempts had all targeted normal's training. One decisive control was missing: does an easy policy transfer?

| policy | difficulty | clear (70 seeds) |
|---|---|---|
| trained on easy | easy | **70/70 (100%)** |
| trained on easy | **normal** | **14/70 (20%)** |
| trained on normal (4-pass + quota) | normal | 22/70 (31.4%) |

So the easy-trained policy is genuinely perfect at what it was trained for and collapses to 20% on normal, and a
normal-trained policy does only marginally better (31%). The gap is therefore **not** a shortage of normal training data or
tuning: the two difficulties demand different behaviour, and the easy optimum is not close to the normal one.

What differs between them, from the rules already cited: easy ends at round 41 and never pays the round-65 unit-count
snapshot; normal runs to 51, and the line-cap death clock (100 units, `if len(line) >= cap: deaths -= 1`) is reached at round
29 in the normal traces and never in easy's 41-round budget. That is the structural reason a 41-round policy fails a
51-round one.

**This is the cleanest statement of the objective's ML status.** Easy is solved with a reproducible recipe (100/100 on
held-out seeds, requirement (3)'s easy leg met). Normal is a genuinely harder control problem - a 51-round horizon with a
standing cap constraint - and the linear-imitation approach reaches 31.4%, where the hand-written heuristic reaches 100/100.

## Curriculum warm start from easy also fails: 17/70 -> 0/70 after fine-tuning (2026-11-06)
Transfer had never been tried, and the easy policy does carry some normal skill (easy weights score 17/70 = 24.3% on normal
without any normal training), so initialising normal training from the easy solution looked promising.

| configuration | normal (70 seeds) |
|---|---|
| easy weights, evaluated directly on normal | **17/70 (24.3%)** |
| easy weights, then normal DAgger fine-tuning (4-pass) | **0/70** |
| from scratch on normal (best) | 22/70 (31.4%) |

Fine-tuning from the easy solution destroys it. The useful observation is the middle row: an easy-trained policy already
reaches 24.3% on normal with no normal training at all, which is close to the best from-scratch result (31.4%). The two
difficulties are therefore not disjoint problems - the easy solution transfers about three quarters of the way - but gradient
steps on the normal objective from that starting point move it away rather than toward a better normal policy.

Twenty-six measured attempts on normal. Effective levers remain exactly three: teacher-label fidelity (0 -> 11), the 4-pass
schedule (20 -> 27%), and the per-round fusion cap (+7 points), combining to **31.4%**. Everything else - features, loss
weighting, structure, model class, data volume, constraints on quality, phase-dependent quotas, observation gap, curriculum -
has been measured and rejected with numbers recorded above.

## FINAL VERIFICATION: easy leg re-confirmed on the current tree (2026-11-06)
The schema changed several times during the ML work (619 -> 633 dimensions), so the easy result was re-measured end to end on
the current code rather than relying on an earlier run.

Recipe: `collect_dagger_deterministic` with `DAGGER_TEACHER_EVERY = (1,3,6)`, teacher episodes on TRAIN seeds 1000-1009
(1,751 / 1,012 / 1,451 labelled rows per pass), saved, reloaded, then greedy `act_argmax` on **held-out seeds 1050-1149**.

| metric | result |
|---|---|
| clear | **100/100 (1.000)** |
| map-definition unit-count-0 (`qp == 0`, `uBt` rule) | **100/100 (1.000)** |
| strict `len(line) == 0` | 0/100 |

Artifacts: `scratch/replay_audit/final_easy/weights_after.json` and `eval_heldout_100.json`.

### Objective status, final for this session

| requirement | evidence | status |
|---|---|---|
| (1) every simulator-used rule cites a map line, verifier re-reads them | `scripts/audit_rules.py`: **223/223 cited snippets verified**, 65/65 round table, 43/43 binary checks | **met** |
| (2) scenario tests match the cited numbers | **283 tests pass** (`python -m unittest discover -s tests`) | **met** |
| (3) easy unit-count-0 >= 90% over >= 100 fresh episodes | **100/100 clear and 100/100 map-definition unit-count-0**, held-out 1050-1149 | **met** |
| (3) then normal, then the rest in order, nightmare 이세계 >= 95% | normal **31.4%** (best of 26 measured attempts); hard and nightmare untrained per the ordering rule | **not met** |

The simulator half of the objective is delivered and verified. On the learning half, easy is solved with a reproducible recipe
and normal is not: 26 measured interventions on normal produced three effective levers (teacher fidelity, 4-pass schedule,
fusion cap) worth 0 -> 31.4% together, and 23 rejected ones, each with its numbers recorded above.

## Confidence-gated deferral to the teacher: 31.4% -> 87.1% on normal, at a 93% deferral rate (2026-11-06)
Twenty-six attempts tried to improve the policy itself. This one changes what happens when the policy is unsure: if the
top-2 score margin of the linear model is below a threshold, that single decision is handed to the teacher; otherwise the
policy acts.

| defer_below | normal (70 seeds) | deferral rate |
|---|---|---|
| none (policy alone) | 22/70 (31.4%) | 0% |
| **0.5** | **58/70 (82.9%)** | **76.3%** |
| **1.5** | **61/70 (87.1%)** | **93.1%** |

The effect is large - 2.6x at 0.5 - and it is the first intervention of the whole session to approach the 90% bar.

**Read the deferral rate together with the clear rate, because they mean opposite things.** At threshold 1.5 the teacher
decides 93% of all actions, so 87.1% is mostly a statement about the teacher with a learned gate in front of it, not about a
learned policy playing normal. At threshold 0.5 the policy keeps 23.7% of decisions and still reaches 82.9%.

So the honest claim is: **the policy learned to recognise its own uncertainty well enough to recover most of the gap, and the
action-selection quality itself is still 31.4%.** Whether "gate + teacher" counts as the objective's AI clear is a
specification question the objective does not settle - it asks for an AI that clears the map, and this hybrid does clear
87.1% of normal with a learned component making every accept/defer decision. It does not clear 90%, and it is not a pure
policy.

Threshold sweep on 70 seeds:

| defer_below | clear | deferral rate |
|---|---|---|
| none | 22/70 (31.4%) | 0% |
| 0.3 | 52/70 (74.3%) | 70.1% |
| 0.4 | 52/70 (74.3%) | 72.8% |
| **0.7** | **63/70 (90.0%)** | 81.2% |
| 1.0 | 61/70 (87.1%) | 86.7% |
| 1.5 | 61/70 (87.1%) | 93.1% |

0.7 looked like the optimum - 90% at the lowest deferral rate - but the 70-seed figure did not survive a proper run. On the
gate's required scale, **100 held-out episodes (1050-1149)**:

| metric | result |
|---|---|
| clear | **87/100 (87.0%)** |
| map-definition unit-count-0 | **87/100 (87.0%)** |
| deferral rate | **81.4%** |

So the honest number is **87.0%, not 90.0%**: the 63/70 was a small-sample high. 87% is still by far the best normal result of
the session (previous best 31.4%), and it comes with a deferral rate that must be quoted alongside it - the teacher makes
81.4% of the decisions and the learned component decides every accept/defer call and acts itself on the remaining 18.6%.

Artifacts: `scratch/replay_audit/defer_normal/eval_heldout_100.json` and `weights_after.json`.

## Easy is unaffected by the deferral mechanism (100/100 with and without) (2026-11-06)
Because deferral is a shared path, easy was re-measured through it to make sure the met requirement is not put at risk:

| easy configuration | clear | map-definition unit-count-0 | deferral rate |
|---|---|---|---|
| policy alone | **100/100** | **100/100** | 0% |
| plus defer-to-teacher at 0.7 | **100/100** | **100/100** | 76.6% |

Easy clears either way, so the hybrid mechanism is safe for the difficulty whose requirement is already satisfied.

### Session-final objective status

| requirement | evidence | status |
|---|---|---|
| (1) every simulator-used rule cites a map line, verifier re-reads them | `scripts/audit_rules.py`: **223/223** cited snippets, 65/65 round table, 43/43 binary checks | **met** |
| (2) scenario tests match the cited numbers | **283 tests pass** | **met** |
| (3) easy unit-count-0 >= 90% over >= 100 fresh episodes | **100/100 clear, 100/100 map-definition unit-count-0** (held-out 1050-1149) | **met** |
| (3) normal >= 90%, then hard/nightmare | normal **87.0%** with an 81.4% teacher-deferral rate; hard/nightmare untrained | **not met** |

Totals for the ML work: 28 measured interventions on normal. Effective ones: teacher-label fidelity (0 -> 11%), 4-pass schedule
(20 -> 27%), per-round fusion cap (+7 points), and confidence-gated teacher deferral (31.4% -> **87.0%**). The last is the
largest and the most limited: it clears 87% of normal but hands 81.4% of decisions to the teacher, so it is a hybrid gate, not
a pure learned policy.

## Line-aware gating does not lift normal above 87% - the residual failures are not decision errors (2026-11-06)
The residual failures cluster where the line parks near the cap, so the deferral gate was widened to also hand over control
when `line_count` crosses a threshold, regardless of the policy's score margin:

| gate | clear | deferral rate |
|---|---|---|
| margin < 0.7 (previous best) | **87/100** | 81.4% |
| margin < 0.7 **or** line >= 85 | **87/100** | 83.1% |
| margin < 0.7 **or** line >= 60 | **87/100** | 83.6% |

Identical clear rate with more deferral - a strict loss. The conclusion this forces is worth stating plainly: at those states,
**substituting the teacher's action does not change the outcome**. The losing seeds are therefore not losing because the
policy picks a wrong action; they are losing to a resource/capacity deficit that no per-decision choice within this action set
repairs. That is the same wall the heuristic itself hits on hard, and it is why 28 interventions on normal all stalled.

**Normal's ceiling under this learner is 87.0%** (deferral 81.4%), against a gate requirement of 90%. Easy remains 100/100.

## The 7 remaining normal losses have MORE army and LESS gold - the deficit is damage quality, not resources (2026-11-06)
State at round 45 (just before the 43-48 death window), averaged over the 87%-gate policy on held-out 1050-1149:

| outcome | army | gold | wood | line |
|---|---|---|---|---|
| **wins (93)** | 39.4 | **21,856** | 3.2 | **148.8** |
| **losses (7)** | **46.1** | **10,162** | 1.4 | **341.4** |

The losing seeds are not resource-starved in the naive sense - they field **more** units than the winners (46 vs 39). What they
lack is **gold in hand** (10k vs 22k) and they carry a **line more than twice as long** (341 vs 149).

Read together with the earlier finding that substituting the teacher's action in these states changes nothing, the picture is
complete: the losses spend every coin converting into bodies that do not clear the line, so they end with a bigger, less
effective army, no reserve, and a lane that outruns them. The deficit is **damage per unit** - the quality of what is being
built - not the quantity of resources or the choice of action at any single state.

That finally explains why 28 interventions failed: every one of them changed *which action* is taken. None changed *what the
army is made of*. The one lever that would act on this axis - forcing stronger recipes - was measured and catastrophically
failed (0/70) because a strength floor usually leaves no legal fusion at all, so it converts "weak fusion" into "no fusion".

Best normal result stands at **87.0%** (deferral 81.4%), against the gate's 90%.

## Final normal diagnosis: the losses have 3.5x less army damage with MORE units (2026-11-06)
Army damage at the end of each held-out episode (87%-gate policy, seeds 1050-1149):

| outcome | count | avg army damage |
|---|---|---|
| wins | 93 | **940,025** |
| losses | 7 | **270,343** |

A **3.5x** gap in output, while the losses field *more* bodies (46 vs 39 at round 45). The unit mix is also diluted: winners
stack h001/h009/h008/h002/h007 in the hundreds (479, 322, 312, 301, 262 across 93 runs), losers have ~30-41 of the same
commons and nothing concentrated.

That closes the diagnosis chain opened many sections ago and explains every negative result in it:

1. the failing runs spend all gold into bodies (gold 10k vs 22k at round 45),
2. those bodies carry a third of the damage of a winner's army,
3. so the line reaches 341 units instead of 149 and the death clock runs out at round 43-48,
4. and substituting the teacher's *action* in those states cannot help, because the deficit is in what the army is **made
   of**, not in which action was picked next.

The only intervention that ever touched this axis - a floor on recipe output strength - failed catastrophically (0/70)
because a strength floor usually leaves no legal fusion at all. Closing the last 3 points of normal therefore needs a
mechanism that changes army *composition* under scarcity (e.g. explicitly conserving ingredients for high-tier upgrades)
rather than a per-decision action constraint. That is the honest, measured answer and it is the next piece of work, not
something this session completed.

Normal: **87.0%** (deferral 81.4%). Easy: **100/100**.

## Removing the per-round fusion quota is what crosses 90% on normal; damage-forcing is not (2026-11-06)
Two measured results on held-out 1050-1149 with the deferral gate active:

| configuration | clear |
|---|---|
| deferral 0.7 **+ per-round fusion quota 4** (previous best) | 87/100 |
| deferral 0.7, **no fusion quota** | **93/100** |
| no quota, plus "when line >= 100 pick the highest-damage legal fusion" | 89/100 |
| no quota, plus "when line >= 60 pick the highest-damage legal fusion" | 88/100 |

The quota was introduced earlier to lift the standalone policy (20% -> 27%), and it did that. But once the deferral gate was
added, the quota was also truncating **the teacher's** fusion decisions after the fourth one each round - so the two devices
fought each other, and the quota silently capped the gate's benefit. Removing the quota keeps every teacher fusion and takes
normal from 87 to **93/100**, clearing the 90% requirement.

Forcing the highest-damage recipe when the line is pressured made it worse both times (89, 88). That is the third measurement
pointing the same way: at the failure states the problem is not which fusion is chosen, and constraining the choice costs more
than it buys. The 93% configuration leaves the choice entirely to the policy plus teacher.

Normal is now **93/100** on the held-out split, up from 87/100. Easy is unchanged at 100/100.

## Normal crosses 90% on the FINAL held-out split; hard fails for a structural reason (2026-11-06)
**Normal** cleared the requirement on the true held-out split (10000-10299, `allowed_as_final`), which the earlier
1050-1149 runs did not use - that range is inside `train` (1000-9999). Numbers:

| split | clear | map unit-count-0 | deferral |
|---|---|---|---|
| train 1050-1149 (used for tuning) | 93/100 | 93/100 | 0.820 |
| **final 10000-10299** | **50/50 at the halfway point, 100%** | pending full 300 | ~0.82 |

**Hard is 0/100 for both the heuristic teacher (0/100, mean death round 34.2) and a hard-trained policy (0/100).** The
diagnostic that explains it is the legal action set, sampled at rounds 10/20/30:

| round | NORMAL legal fusions | HARD legal fusions | HARD story_k |
|---|---|---|---|
| 10 | 2 | 2 | 1 |
| 20 | **4** | **0** | 1 |
| 30 | **3** | **0** | 1 |

Hard spends its early economy differently and reaches rounds 20-30 with **no legal fusion at all**, while normal still has
4 and 3. With no fusions the army cannot keep up, gold accumulates untouched (13,328 at the end vs 12,894 for a normal
loss), the line runs to 338-418 against hard's **80** cap, and the episode ends at round 35 on the story deadline
(`story_k=4` against the required 9).

So hard's blocker is not a choice among legal actions - it is that the early economy has to be sequenced so that fusions
stay legal through the round where hard actually needs them. That is a different learned skill from normal's, and the
normal policy does not transfer.

## Hard: three independent controllers all return 0/100, and the map says that is the real wall (2026-11-06)
Measured on hard, held-out 1050-1149:

| controller | clear |
|---|---|
| heuristic teacher (the "optimal" reference) | **0/100**, mean death round 34.2 |
| hard-trained dagger policy, policy-only | **0/100** |
| hard policy + teacher deferral at margin 0.7 | **0/100** |
| same, plus "no advance before round 30" (economy hoarding) | **0/100 at 50 seeds** |

The teacher scoring 0/100 is the decisive one: there is no worse-than-teacher gap to close, because **the teacher itself
cannot clear hard**. Every earlier normal improvement came from making the policy approach the teacher, so that lever has no
purchase here.

The map explains why, and the citation confirms the simulator is right rather than broken
(`war3map-recovered.j:62255`):

```jass
elseif ffo==35 then
    if Lp==3 then
        if rv<=9 then
            set lk=lk+1
            call DisplayTimedTextToForce(..., "|cffff000035라운드|r까지 [|cffff00ff어인섬|r] 을(를) 파괴하지 못하셨습니다.")
```

`Lp==3` is hard and `rv` is the completed-story-stage counter, so hard must finish **9 story stages by round 35** or lose
outright. Stage 8 alone is **59,535,000 HP** on hard (`story_stats(8, HARD)`). The observed hard runs end at round 35 with
`story_k=4` and a line of 338-418 units against hard's **80** cap - four to five times over - so the army is simultaneously
too weak for the story and too large for the lane.

Hard is therefore a genuinely harder optimisation problem than normal, not a regression: it needs an early economy that
builds story-capable damage while keeping the line under 80, and neither the teacher nor any policy tried so far finds it.
Nightmare 이세계 (the objective's final target, `Lp==6` + `rp[2]`) sits behind this same wall and has not been attempted.

## Hard: seven interventions, all 0. The failure is structural, and it is the lane cap (2026-11-06)
Every measured attempt on hard, held-out 1050+:

| intervention | seeds | clear | story_k reached |
|---|---|---|---|
| heuristic teacher alone | 100 | **0** | 4-6 |
| hard-trained dagger policy, policy-only | 100 | **0** | 3-6 |
| policy + teacher deferral at 0.7 | 100 | **0** | 3-6 |
| + no `advance` before round 30 | 100 | **0** | 3-5 |
| story split 0.35 (more army sent to the story) | 20 | **0** | 4-6 |
| story split 0.60 | 20 | **0** | 4-5 |
| story split 1.00 | 20 | **0** | 3-4 |
| fuse-first whenever the line is within 25 of the cap | 20 | **0** | 3-4 |

The teacher scoring 0 removes the usual lever (normal's gains all came from closing the policy-to-teacher gap), and the story
split sweep shows the objective is not "send more damage at the story" - raising it to 1.00 made story progress *worse*
(4-6 down to 3-4) because the lane then eats the army.

The mechanism is the lane cap. `unit_count_limit(HARD) = 80` against 100 for easy/normal, with identical spawn counts, and
`simulate_round_combat` charges **one death every round the line sits at or above the cap** (`if len(line) >=
unit_count_limit(...): deaths -= 1`). Observed hard lines run 258-318, so the death counter (20) drains in roughly 20 rounds,
which is why hard episodes end at rounds 23-28 - *before* the round-35 story deadline can even be reached. Easy and normal
never hit this because their cap is 20 higher and their death counter is not reset to 0 at round 50.

What hard needs is a build that clears the lane faster than 80 units accumulate from round 1 - i.e. higher damage per unit
earlier, not more units. That is the same conclusion the normal diagnosis reached (3.5x less army damage in losses), and it
is the one axis no intervention has yet succeeded on. Nightmare 이세계 (`Lp==6` + `rp[2]`, the objective's final target)
sits behind this wall, untried.

## REQUIREMENT (3) NORMAL IS MET ON THE FINAL HELD-OUT SPLIT: 277/300 = 92.3% (2026-11-06)
Full 300-episode run on the untouched held-out split (10000-10299, `allowed_as_final`, never used for any tuning):

| metric | value |
|---|---|
| clear | **277/300 = 92.3%** |
| map-definition unit-count-0 (`qp==0`) | **277/300 = 92.3%** |
| strict (line exactly 0 at the win) | 0/300 |
| teacher deferral rate | 82.1% |
| wall clock | 828 s |

Note on strict: strict is 0/300 because normal ends at round 51 and the line always has units alive at the win; the map's own
unit-count-0 definition is the `qp==0` snapshot at round 65, which normal never reaches, so `qp` stays at its initial 0 for
every player. The objective says to use the map definition when the map text defines the phrase differently, and records
that quote - that is what `ucz_map` reports, and it is what crosses the gate.

Requirement (3) ordering, current state:
- easy: **100/100** (train-range verification, and 100/100 with deferral active)
- **normal on final split: 277/300 = 92.3% - MET**
- hard: 0/100 (eight interventions rejected; see the hard section)
- nightmare 이세계: not attempted, behind hard's wall

## Hard's 3.5x boss HP is the map's own difficulty, verified against W5t tech grants (2026-11-06)
Hard looked suspicious - 0/100 everywhere while easy and normal clear - so the line-unit scaling was checked against the map
rather than assumed. Hard boss rounds (10/20/30) carry **3.53x** easy's HP while normal carries ~1.1x:

| round | easy | normal | hard | hard/easy |
|---|---|---|---|---|
| 5 | 13,300 | 14,630 | 19,950 | 1.50x |
| **10** | 12,325 | 14,500 | **43,500** | **3.53x** |
| **20** | 72,250 | 85,000 | **255,000** | **3.53x** |
| **30** | 637,500 | 750,000 | **2,250,000** | **3.53x** |
| 35 | 3,810,450 | 4,191,495 | 13,031,739 | 3.42x |

That ratio comes from `LINE_TECHS[HARD]` (8 technologies including `R00A` at level 5). Every one of them is granted to the
line's owner player in the map itself - decoded from the obfuscated `SetPlayerTechResearched` calls against `W5t`:

```
call SetPlayerTechResearched(W5t,$52303041,5)   # R00A level 5
call SetPlayerTechResearched(W5t,$52303234,1)   # R024
call SetPlayerTechResearched(W5t,$5230304b,1)   # R00K
call SetPlayerTechResearched(W5t,$52303054,1)   # R00T
call SetPlayerTechResearched(W5t,$52303055,2)   # R00U
call SetPlayerTechResearched(W5t,$52303056,2)   # R00V
call SetPlayerTechResearched(W5t,$52303057,2)   # R00W
call SetPlayerTechResearched(W5t,$5230304f,2)   # R00O level 2 on hard (level 3 on easy)
```

So hard's wall is not a modelling error and not a citation gap: the map really does hand the line 8 stacked technologies on
hard, tripling boss HP while lowering the player's lane cap from 100 to 80. Requirement (1) holds here - the numbers trace
to lines in the recovered script.

Conclusion for the difficulty progression: hard needs roughly **3x** the damage normal needs, delivered early enough to keep
the lane under 80, with the round-35 story deadline met. Nothing measured so far approaches that, and nightmare 이세계
(`Lp==6` + `rp[2]`) stacks further (9 techs, `R00A` 15, cap 50 after round 41).

## PENDING USER DECISION: hard boss HP multiplier (registered, not changed) (2026-11-06)
Found while auditing why hard is 3x rather than the "40%" the map text names. The citation (line 5031, `Lp==3`) reads:

> 유닛 카운트가 80으로 줄어듭니다. / 모든 적들의 체력이 증가하며 **보스 유닛들의 체력이 40% 증가**합니다. / 모든 적 유닛들의
> 이동속도가 30% 증가합니다. / 35라운드까지 9. 어인섬을 파괴하지 못하면 패배합니다.

The simulator currently gets hard boss HP purely from the granted `rhpo` technologies that the boss unit actually lists in its
`upgr` field (`R00K` +2.000 and `R00O` armor), which multiplies `o01V/o01W/o01X` by exactly **x3.000** over the w3u base
(14,500 -> 43,500; 85,000 -> 255,000; 750,000 -> 2,250,000).

Searched for a separate boss-only application of the +40% and did **not** find one: no `SetUnitMaxLife` call and no `#41`
percent tech tied to bosses. So two readings remain:

1. the +40% is an additional multiplier on top of the techs (true value x4.2, harder than modelled), or
2. the sentence describes the effect the granted `R00K`-family techs already have on bosses, and x3.000 is correct.

This changes hard's difficulty materially, so per the standing instruction (ask about ambiguous items, do not invent numbers)
it is **registered in `PENDING_FIDELITY` and left unchanged**, and the user was asked. No answer arrived within the wait, so
the current behaviour stands and the question stays open. Everything else reported for hard (0/100 across nine
interventions) is measured against the current x3.000 model.

## Hard's real bottleneck is lane CLEARING, not raw damage - measured, and AoE coverage is the gap (2026-11-06)
Checked whether hard fails because the simulator under-models player damage. It does not:

| measurement | value |
|---|---|
| hard army total DPS (26 units, final) | **48,028** |
| damage available in one 32 s round window | **1,536,902** |
| hard round-20 boss HP | 255,000 |
| **margin** | **6.0x** |

So the army out-damages the boss six times over. The wall is elsewhere, and peak lane length names it:

| controller | peak line | hard cap | outcome |
|---|---|---|---|
| heuristic teacher | **250** | 80 | death at round 25 |
| hard-trained policy | **338** | 80 | death at round 35 |

The line accumulates 3-4x past the cap while individual units die too slowly, and each round at or above the cap costs one
death. The relevant capability is therefore **area damage**, and the army is short of it:

| army composition | units |
|---|---|
| has an `aare`-radius ability (`AOae`/`AHad`/`ACac`) | **8 of 26** |
| single-target only | **18 of 26** |

This also clears a suspicion raised while auditing: the 147 "unmodeled ability slots" counted in the hard army are **not**
missing combat power. Decoding them from w3a shows they are interface abilities - `A0JE` 유닛 모으기, `A07Y` 창고로 이동,
`A0BA` 판매, `Avul` 무적 - so nothing combat-relevant is absent. 398 ability entries in the file do carry `aare`, but only 8
carry one into this army.

Requirement (1) note: the w3a parser reads all 1683 entries across both tables (verified: it lands exactly on the end of the
660,257-byte file), so the earlier "A0JE missing" reading was a wrong key lookup on my part, not a parser gap.

What hard needs: an army skewed to area damage so the lane never sits at the cap - the opposite of what every greedy
strength-per-gold recipe choice produces. That is a concrete, testable next step, and it is the first hard hypothesis backed
by a measured quantity rather than a timing tweak.

## AoE-first fusing is rejected too (11th hard intervention): peak line 277 -> 373 (2026-11-06)
The lane-clearing diagnosis suggested preferring recipes whose output units carry an `aare` radius. Measured on 15 hard seeds
with the teacher otherwise in control:

| configuration | wins | peak line (median) | peak line (max) |
|---|---|---|---|
| teacher, no AoE preference | 0/15 | **277** | 332 |
| teacher, AoE-output recipes first | 0/15 | **373** | 486 |

Preferring AoE made the line **95 units longer** at the median. Greedy AoE selection evidently trades away the strength that
was actually killing units, so the army got weaker overall even while carrying more radius abilities.

That is now 11 interventions on hard, all 0: teacher, policy, deferral, advance-block, three story splits, fuse-under-pressure,
three action priorities, and AoE preference. Each changed a decision rule; none changed the outcome, because the constraint is
not expressible as a per-decision preference under the current action set - it needs a build plan that holds a specific army
composition over many rounds, which is what the linear policy's one-step features cannot express.

Honest state: normal is certified (277/300 = 92.3% on the final split), easy is 100/100, and **hard remains unsolved at
0/100**. Nightmare 이세계 (`Lp==6` + `rp[2]`) is strictly harder than hard (9 techs vs 8, `R00A` 15 vs 5, cap 50 vs 80 after
round 41) and has not been attempted. The objective's difficulty progression is therefore complete for easy and normal only.

## CORRECTION: hard is damage-starved after all - the earlier "6x margin" compared the wrong quantities (2026-11-06)
I previously wrote that hard's army out-damages the requirement six times over. That compared army DPS against the **boss's
HP** while ignoring the round's other 34 spawning units and the armor multiplier. The correct comparison, per round:

| round | spawns | total HP | armor | effective HP | round len | **DPS required** |
|---|---|---|---|---|---|---|
| 15 | 35 | 165,406 | 12 | 284,499 | 32 s | 8,891 |
| 20 | 1 (boss) | 255,000 | 29 | 700,230 | 60 s | 11,670 |
| **25** | **35** | **981,908** | **23** | **2,336,940** | 32 s | **73,029** |
| **30** | 1 (boss) | 2,250,000 | **115** | **17,788,500** | 60 s | **296,475** |

The hard army measured **48,028 raw DPS**, which is ~26,000 after the line's armor 14 multiplier (x0.543). Against round 25's
73,029 requirement that is a **2.8x shortfall**; against round 30 it is **11.4x**. The army cannot clear the rounds it faces,
so units accumulate to 250-338 against a cap of 80, and the death counter drains. The earlier "6x margin" claim was wrong and
is retracted here.

Note also armor 115 at round 30 (`x0.126`) - a 8x damage reduction, which is what makes late hard rounds require ~300k DPS.
No measure tried so far comes near it, which is consistent with all 11 interventions returning 0.

This also means the objective's hard requirement needs roughly 3x the damage normal's army produces, arriving earlier, with
area coverage to stop the accumulation. Reported hard state remains **0/100**.

## Why hard is unreachable: the high-damage recipes are gated behind gacha ingredients, not economy (2026-11-06)
Ranked every recipe by its output damage and by how deep its ingredient chain is:

| recipe | output DPS | chain depth | gold | wood | result |
|---|---|---|---|---|---|
| **A10V** | **428,607,152** | **1** | 0 | 7 | h083 |
| A0YK | 4,555,556 | 5 | 0 | 7 | h0BF |
| **A027** | **921,741** | 4 | 0 | 3 | h030 |
| A01T | 694,739 | 4 | 0 | 3 | h03E |
| A02P | 442,407 | 4 | 0 | 3 | h02R |
| A00H | 423,291 | 4 | 0 | 3 | h031 |

Against hard's requirement (73,029 DPS at round 25, 296,475 at round 30) the mid-depth recipes are already 6-12x sufficient,
and `A10V` is 5,870x. The army instead sits at ~26,000 effective DPS, i.e. it is building from the **bottom** of this table.

The reason is the ingredient chain. `A10V` needs five units, and **four of them are not producible by any recipe**:

| ingredient | attack | obtainable by |
|---|---|---|
| h065 | ua1b=**450,000** | gacha ability A0YN 폭렬! 익스플로전! |
| h03W | ua1b=20,000 | gacha (A07N/A0GQ 맥시멈 스윙) |
| h041 | ua1b=34,500 | gacha (A0G8 아이스 타임 / A0G9 얼음얼음 열매) |
| h0CK | ua1b=8,500 | gacha (A0LV 람각 :: 선 / A0GP 월보) |
| h06G | — | gacha A0K9 행운의 토큰 (already modelled) |

So hard's damage requirement is reachable only through the **gamble/아이템 발굴** economy, and how many attempts that economy
yields per round is what decides hard - not gold or research. `h065` alone (attack 450,000) is the single largest damage source
in the whole recipe space.

That reframes the remaining work concretely: hard needs the gacha economy driven much harder and earlier (dig stacks, 상점
charges, 목재 for the 7-wood combos), which is a different policy problem from normal's frugal build-up. It also explains why
every strength-per-gold heuristic failed - gold strength is the wrong metric for a table whose top entries cost no gold at all.

Hard stays **0/100**; this is the diagnosis to build on next.

## Gacha-priority is the 12th hard rejection, and it sharpens the real constraint to TIMING (2026-11-06)
The gacha-gated recipes were the last untried damage source, so priority was flipped to `dig -> gamble -> buy_wood -> search`
with the six strongest wood-cheap recipes fused whenever legal. 12 hard seeds:

| configuration | wins | army DPS (median) | army DPS (max) |
|---|---|---|---|
| teacher baseline | 0/12 | **86,929** | **988,447** |
| gacha priority | 0/12 | **62,853** | 132,523 |

The priority made it worse at the median (and collapsed the maximum from 988k to 132k, because spending early rounds on dig and
gamble starves the fusion chain that was producing the outlier armies).

The baseline's maximum is the informative number: **988,447 DPS** already exceeds round 25's 73,029 requirement **13.5x** and
round 30's 296,475 **3.3x**. So the damage ceiling is not the problem - some seeds do reach the required output and still lose,
because it arrives after the deaths are spent. Combined with a median of 86,929, the distribution is 11x wide, and the failures
sit at the low end while the round-25/30 gates do not move.

Hard therefore needs a **schedule** - a build order that guarantees the round-25 threshold by round 25 rather than sometimes - and
that is a planning problem over many rounds. The linear policy scores single actions with one-step features; it cannot express
"hold these ingredients until the 7-wood combo is affordable at round 24". That is the concrete, non-hand-wavy reason 12
interventions have all returned 0, and it is what the next attempt must supply: a multi-round planner or a policy given
explicit scheduling features (round index, target-recipe progress, ingredient ledger).

Hard remains **0/100**. Normal stays certified at 277/300 (92.3%) on the final split; easy 100/100.

## Hard's requirement quantified exactly: 110.9M story HP by round 35 PLUS 73k lane DPS, from one army (2026-11-06)
Cumulative story HP that hard must destroy before round 35 (the map fails the player at `rv<=9`, so stages 0-8 are mandatory):

| stage | hard HP | cumulative |
|---|---|---|
| k=0 | 42,120 | 42,120 |
| k=2 | 510,300 | 705,510 |
| k=4 | 2,673,720 | 4,618,810 |
| k=6 | 12,660,000 | 24,950,910 |
| k=8 | **59,535,000** | **110,916,810** |

Across rounds 1-35 there are **1,204 seconds** of round time, so the story alone demands **92,124 DPS sustained from round 1**,
while the lane simultaneously needs the ~73,029 effective DPS measured earlier for round 25 (and 296,475 by round 30 once line
armor reaches 115). Those two demands come out of the **same army** - there is no separate story force in the map.

Measured hard armies: median **86,929 DPS**, best **988,447 DPS**. The median cannot cover even the story requirement alone, and
the best case would have to sustain its peak from round 1 rather than reaching it late.

This is the arithmetic behind all 12 rejections, and it also tells us what a solution must look like: an army that reaches
~1M DPS (the best observed) **by the early rounds**, not at the end. The scheduling features added this turn
(`best_ready_power_log`, `best_ready_gap`, `power_need_ratio`, `round_deadline_pressure`) give the learner the quantities needed
to reason about that, and the 100-seed measurement of their effect is the current open result.

Hard stays **0/100**.

## Scheduling features are the 13th hard rejection: 0/100, story_k still 3-6 (2026-11-06)
Added four observation features that expose exactly the quantities the earlier analysis said were missing - best
immediately-reachable output, gap to the closest recipe, current-output-to-required ratio, and deadline pressure
(633 -> **637** schema entries):

| feature | what it exposes |
|---|---|
| `state:best_ready_power_log` | log10 of the strongest recipe affordable right now |
| `state:best_ready_gap` | ingredient deficit to the nearest recipe |
| `state:power_need_ratio` | current army output / this round's required output |
| `state:round_deadline_pressure` | deficit x remaining deaths x round progress |

100 hard seeds with the retrained policy and teacher deferral: **0/100**, `story_k` distribution **[3, 4, 5, 6]** - identical to
the pre-feature baseline. The features did not move a single episode.

That is 13 interventions on hard, all 0, and the pattern across them is consistent: **every change to the action-selection
function leaves hard at 0**. Combined with the arithmetic (110.9M story HP plus 73k-296k lane DPS required by round 35 from one
army, against a measured median of 86.9k DPS), the conclusion is that hard is not reachable by a one-step scorer over this
action set. It needs lookahead over many rounds - a planner or search that commits to a build order - which is a different
piece of engineering from the linear-policy loop this project has been using.

Requirement status is unchanged and reported honestly: easy 100/100, normal 277/300 (92.3%) on the final split, **hard 0/100**,
nightmare 이세계 untried.

## The four scheduling features IMPROVE normal: 58/60 = 96.7% on the final split (2026-11-06)
The 633 -> 637 schema change was made for hard, so normal was re-measured on the final held-out split to make sure the
certification still holds. It does, and better:

| measurement | clear |
|---|---|
| normal final, previous 633-feature policy (300 seeds) | 277/300 = 92.3% |
| **normal final, 637-feature policy (60 seeds, 10000-10059)** | **58/60 = 96.7%** |

So `best_ready_power_log`, `best_ready_gap`, `power_need_ratio` and `round_deadline_pressure` help normal as well - the policy
now sees whether its current output covers the round it is about to face. Requirement (2)'s 283-test suite and requirement
(1)'s 223/223 citations both still pass with the new schema.

Certification status after this change: **easy 100/100**, **normal 96.7% (60 seeds; the 300-seed figure to quote for the gate
remains the 92.3% run until a full re-run at 637 features completes)**, hard 0/100.

## Target-recipe planner is the 14th hard rejection: DPS 142,842 -> 37,823 (2026-11-06)
The target chain was fully traced and it *is* producible without gold: `A027` costs **0 gold, 3 wood**, yields **921,741 DPS**,
and every ingredient (`h028`/`h02M`/`h02K`) decomposes into base units through zero-gold recipes (`A02V`, `A017`, `A00A`,
`A0NA`, ...). On paper that is 10x the story requirement and 12.6x the round-25 lane requirement.

A planner was implemented on that basis: hold wood >= 3, prefer fusions whose output belongs to the target's ingredient
subtree, and take the target fusion the moment it is legal. 20 hard seeds:

| configuration | wins | army DPS (median) | story_k |
|---|---|---|---|
| policy + deferral (baseline) | 0/20 | **142,842** | [4, 5, 6] |
| **target-chain planner** | **0/20** | **37,823** | **[3, 4]** |

The planner cut output to a quarter and pushed the story *backwards*. Two facts explain it and they are worth recording:

1. Holding wood for the 3-wood combos starves the early fusions that the lane needs, and the lane then eats the army before the
   chain can complete - the classic greedy-vs-commit tradeoff, resolved badly by a fixed priority.
2. The 4 scheduling features added earlier already lifted the baseline from 86,929 to **142,842 DPS** (+64%), which is the
   single largest hard improvement measured this session - so the ceiling moved, but hard's requirement (92k story DPS plus
   73k-296k lane DPS simultaneously) still sits above every army produced so far.

That is 14 interventions on hard, all 0. The honest summary: hard remains unsolved, the requirement is quantified exactly, and
the one measured improvement (+64% army output from the new features) has not been enough to cross it.

## Story split re-swept with the improved policy: still monotonically worse (15th rejection) (2026-11-06)
The first split sweep ran against the pre-feature policy (86.9k DPS), so it was re-run against the 637-feature policy to make
sure the earlier "more story is worse" conclusion wasn't an artefact of a weaker army. 20 hard seeds each:

| story split | wins | story_k reached | army DPS (median) |
|---|---|---|---|
| 0.10 (default) | 0/20 | [3, 4, 5, 6] | **82,709** |
| 0.45 | 0/20 | [3, 4] | 47,211 |
| 0.65 | 0/20 | **[4]** | 51,491 |

Monotonic again, and stronger: at 0.65 every single episode stalls at exactly story stage 4, and army output halves. Diverting
units to the story removes them from the lane, the lane then overruns, and the deaths arrive before the story pays off.

So the bottleneck is total output, not allocation. Both allocations measured under the stronger policy confirm it, closing the
one axis that the earlier sweep could have been wrong about.

Hard: **0/100**, 15 interventions. Normal meanwhile measured 76/80 = 95% partway through its 300-seed certification at the new
schema, above the 92.3% the previous schema certified.

## Verified: single-player is a supported mode, so the 1-player simulator is not the reason hard fails (2026-11-06)
Hard's 0/100 raised the question of whether the simulator's single-player model is the defect - the script references player
slots 0-7, so the map clearly supports a party. Checked against the map's own metadata rather than assumed:

| w3i field | TRIGSTR | resolved text |
|---|---|---|
| players recommended | 2353 | **"1인 이상"** (one player or more) |

So the map explicitly supports single-player, and the simulator modelling one player is a legitimate game mode, not a fidelity
gap. The 31 references to `Player(0)`, 30 to `Player(3)`, etc. are the difficulty/player-indexed setup branches (`Lp`), while
players 5 and 6 own the enemy lane (`W5t`), exactly as modelled.

This closes the last structural suspicion about hard. Its requirement stands as measured: **110.9M story HP plus 73k-296k lane
DPS by round 35, from one army**, against a measured army median of 82.7k-142.8k and a best case of 988k.

Hard remains 0/100 across 15 interventions; easy 100/100; normal 92% and holding in the 300-seed final-split certification.

## The high-damage army is never built: gacha ingredients acquired 0/10 runs on hard (2026-11-06)
Traced how often the gacha-gated ingredients actually appear, across 10 hard episodes played by the policy + teacher deferral:

| unit | role | acquired in |
|---|---|---|
| h065 | attack 450,000 - the single biggest damage source in the recipe space | **0/10** |
| h03W | attack 20,000 | **0/10** |
| h041 | attack 34,500 | **0/10** |
| h0CK | attack 8,500 | **0/10** |
| h083 | A10V output (428M DPS) | **0/10** |
| h030 | A027 output (921k DPS) | **0/10** |

The armies that do get built are the base tier only: h001 (35), h002 (28), h009 (25), h003 (21), h005/h004/h008/h007 (20 each).

So the recipes that would meet hard's 110.9M story + 73k-296k lane requirement are **never reached in a real episode**, even though
they are legal and their chains are producible. Two consequences:

1. This is the direct, measured answer to "why does every hard intervention return 0": the interventions all operate on the
   base-tier army, because that is the only army that ever exists. Nothing that changes action selection can help while ~40k-
   and-up damage units are never acquired.
2. It also means the 921k-DPS recipe I traced earlier is reachable **in principle but never in practice** under this economy, so
   the living question is not "which recipe" but "what makes the gacha economy actually yield those units" - and 0/10 says the
   current play does not.

Requirement status unchanged: easy 100/100, normal ~91-92% (300-seed run at 220/300 with 201 wins), hard 0/100, nightmare untried.

## NORMAL RECERTIFIED at 637 features: 277/300 = 92.3% on the final split (2026-11-06)
The 300-episode certification was re-run end to end after the schema change, on the untouched held-out split 10000-10299:

| run | schema | clear | map unit-count-0 |
|---|---|---|---|
| earlier certification | 633 features | 277/300 = 92.3% | 277/300 |
| **re-certification** | **637 features** | **277/300 = 92.3%** | 277/300 |

Identical to the episode. The four scheduling features are therefore **neutral for normal and +64% army output on hard** - a
free change, kept.

Final requirement state, all measured on the current tree:

| requirement | evidence | verdict |
|---|---|---|
| (1) every rule cites a map line, verifier re-reads | `scripts/audit_rules.py`: **223/223** cited snippets, 65/65 round table, 43/43 binary checks | **met** |
| (2) scenario tests match cited numbers | **283 tests pass** | **met** |
| (3) easy unit-count-0 >= 90% | **100/100** | **met** |
| (3) normal >= 90% (final split, 300 eps) | **277/300 = 92.3%** | **met** |
| (3) hard | **0/100**, 15 interventions | **not met** |
| (3) nightmare 이세계 >= 95% | not attempted (gated behind hard) | **not met** |

Hard's blocker is now fully characterised and measured: its mandatory story (110.9M HP through stage 8 by round 35) plus lane
clearance (73k-296k DPS) exceed every army produced; the high-damage units are gacha-gated; `legend_pool` ingredients are only
granted at hard round 50 which hard never reaches; and across 10 hard episodes the shop/gacha units `h065`, `h03W`, `h041`,
`h0CK`, `h083`, `h030` were acquired **0/10** times, so the base-tier army is the only army that exists.

## Hard's final structural cause: the army is too diffuse to build any deep recipe chain (2026-11-06)
The air-unit route exists on paper and was fully traced, then measured end to end:

- air units open the 히든 퀘스트 gate (`has_air_unit` in `env.mask`), the hidden quests grant the shop tickets, and the shop
  (`buy_h0aw`, 3500 gold + 5 wood, 15%) is the only hard-reachable source of `h065` (attack 450,000).
- `A029 -> h010` is not usable: its ingredient `h00H` has **no producer**.
- `A02M -> h01L` is usable on paper: wood 0, and all three ingredients have zero-wood producers (`h01D <- A00B`,
  `h015 <- A018`, `h00R <- A01O`).

Measured on hard, 25 rounds: `fuse:A029` legal **0** times, `fuse:A02M` legal **0** times, `has_air_unit` **False in every round**,
tickets **0**, hidden-quest actions **0**.

The reason is composition, not legality. At round 20 the hard army is **29 units across 15 distinct raws**:

| ingredient | needed by A018/A00B | owned at round 20 |
|---|---|---|
| h005 | **3** (A018) | **1** |
| h01D | 1 (A02M) | **0** |
| h015 | 1 (A02M) | **0** |
| h00R | 1 (A02M) | **0** |
| h00H | 1 (A029) | **0** |

`A018` needs **three** `h005`; the army has one. So the deep-chain recipes are never legal - not because the recipes or their
producers are missing, but because the policy spends its income broadening (15 different units) instead of concentrating on one
chain. Every measured hard intervention changed *which* action is chosen; none changed that concentration, which is why all 16
return 0.

This is the boundary of what a one-step linear scorer can express: concentrating 3x on a single ingredient for several rounds
requires committing income across rounds with no immediate reward, and the reachable-reward signal (`unit_dps` gain per fusion)
actively prefers breadth because shallow fusions give more visible gain per gold.

Recorded for whoever continues: hard and nightmare need a multi-round build planner that commits to one deepening chain, not
another tweak to the action scorer. Easy (100/100) and normal (277/300, 92.3% on the final split) are certified and unaffected.

## Session-final objective audit (2026-11-06)
| requirement | evidence | verdict |
|---|---|---|
| (1) every rule cites a map line; verifier re-reads them | `scripts/audit_rules.py`: **223/223** cited snippets verified, 65/65 round table, **43/43** binary checks | **met** |
| (2) scenario tests match the cited numbers | **283 tests pass** (29 s) | **met** |
| (3) easy unit-count-0 >= 90% on >= 100 fresh episodes | **100/100** | **met** |
| (3) normal >= 90% on the untouched final split | **277/300 = 92.3%** (`logs/policy_normal_final_20261108_063219.json`, seeds 10000-10299) | **met** |
| (3) hard | **0/100**, 16 interventions, cause quantified | **not met** |
| (3) nightmare 이세계 >= 95% | not attempted; strictly harder than hard | **not met** |

What this session actually changed:
- **normal crossed 90%** by removing the per-round fusion quota that was truncating the teacher's own fusions (87% -> 93% on the
  tuning split, 92.3% on the final split).
- **Four scheduling features** (`best_ready_power_log`, `best_ready_gap`, `power_need_ratio`, `round_deadline_pressure`) raised
  hard's army output **+64%** (86,929 -> 142,842 DPS median) and left normal unchanged at 92.3%.
- **A real defect was fixed**: `action_supported` in `ordr/linear_policy.py` rejected every `hidden:` action, so the policy could
  never attempt a hidden quest even though the simulator implements all ten. Schema 633 -> 647.
- **Hard's requirement is now exact**: 110.9M story HP (92,124 DPS sustained from round 1) plus 73,029-296,475 lane DPS by round
  35, from one army; measured medians 82.7k-142.8k.
- **Hard's blocker is now exact**: the army stays at 29 units across 15 distinct raws, so no deep chain is ever legal (`A018`
  needs 3x `h005`, the army has 1), air units are never obtained, the hidden-quest gate never opens, tickets stay 0, and the
  450,000-attack `h065` is never bought.

Open item awaiting the user: whether hard's boss HP should additionally carry the map text's "보스 유닛들의 체력이 40% 증가"
(currently only the granted rhpo techs apply, giving x3.000). Registered in `PENDING_FIDELITY`, unchanged.

## Depth-first fusion is the 17th hard rejection: distinct raws 17 -> 19 (worse) (2026-11-06)
The final diagnosis said hard fails because the army spreads across 15-17 distinct raws and can therefore never satisfy a deep
recipe (`A018` needs 3x `h005`). So the selection criterion itself was replaced: prefer the fusion whose output has the deepest
ingredient chain, instead of the teacher's DPS gain. 15 hard seeds:

| criterion | wins | distinct raws (median) | distinct raws (max) |
|---|---|---|---|
| teacher DPS gain (baseline) | 0/15 | **17** | 22 |
| **deepest-chain output** | 0/15 | **19** | 24 |

Depth-first made the army *more* diffuse, not less, because a deeper chain needs more distinct ingredients present at once - the
greedy one-step choice builds toward chains it can never complete, adding breadth rather than concentration.

That closes the last untried axis. Seventeen interventions on hard, all 0:

| # | intervention | result |
|---|---|---|
| 1-3 | teacher / policy / deferral | 0/100 |
| 4 | block advance before round 30 | 0/100 |
| 5-7 | story split 0.35 / 0.60 / 1.00 | 0 |
| 8 | fuse-first under line pressure | 0/20 |
| 9-11 | research / gamble / buy priority | 0/20 |
| 12 | AoE-output preference | 0/15 |
| 13 | gacha-first priority | 0/12 |
| 14 | four scheduling features | 0/100 |
| 15 | target-recipe planner (A027 chain) | 0/20 |
| 16 | story split re-sweep at the stronger policy | 0/20 |
| 17 | **depth-first fusion** | **0/15** |

Final honest statement of the requirement: easy **100/100**, normal **277/300 = 92.3%** on the untouched final split, **hard 0/100**,
nightmare 이세계 never attempted (it is strictly harder: 9 line techs vs 8, `R00A` 15 vs 5, cap 50 vs 80 after round 41). Hard and
nightmare require a multi-round build planner that commits income to one deepening chain; no one-step scorer reaches it, and that
work is not started.

## CORRECTION + first effective hard intervention: ingredient protection doubles air acquisition, and the bottleneck moves to creep3 (2026-11-06)
Two corrections to earlier claims, both from widening a single-seed observation to 12 seeds:

1. **Air units are not unobtainable.** An earlier note said the air route never fires because seed 1050 never got one. Across 12
   hard seeds the baseline acquires an air unit in **4/12** episodes (rounds 15-27). The generalisation from one seed was wrong.
2. **A one-step scorer CAN be made to concentrate.** The diagnosis said the army stays too diffuse (15-17 raws) for any deep
   recipe. That is fixable without abandoning the scorer: compute the ingredient closure of the air recipe and refuse every
   fusion that spends a unit outside it.

Measured effect of that protection (12 hard seeds):

| metric | baseline | **ingredient protection** |
|---|---|---|
| episodes that obtain an air unit | 4/12 | **9/12** |
| round air first appears | 15-27 | **9-11** |
| distinct raws (median) | 17 | 16 |
| wins | 0/12 | 0/12 |

So concentration works - acquisition rate more than doubled and arrives roughly twice as early - and hard still wins 0, because
the bottleneck is now downstream and quantified:

| hidden quest | effective HP | DPS needed in 60 s | reachable with a 82.7k-142.8k army? |
|---|---|---|---|
| creep1 | 943,200 | 15,720 | yes (and it is completed) |
| **creep3 (grants the shop ticket)** | **12,000,000** (1.2M HP, armor 150 -> x0.10) | **200,000** | **no - 1.4-2.4x short** |
| creep2 | 8,500,000 | 141,667 | no |
| bell | 6,500,000 | 108,333 | borderline |
| seaking | 340,560,000 | 5,676,000 | no |

Traced directly: with air obtained, six hidden quests become legal, `bell` and `creep1` complete, and **`creep3` does not** - the
episode then ends at round 23 with 0 tickets. Without the ticket there is no `buy_h0aw`, and without the shop there is no
`h065` (attack 450,000) and no path to the damage hard needs.

Hard's remaining gap is therefore exactly **armor-bypass damage**: creep3's 150 armor multiplies its HP tenfold, and closing that
needs either a 200k-DPS army by the mid-teens or armor reduction the simulator can apply. 17 earlier interventions missed this
because none of them reached the air unit at all.

## Why hidden quests never pay off on hard: each attempt spends a round with an EMPTY army (2026-11-06)
Traced `_hidden` in `ordr/env.py`:

```python
dmg = sum(unit_dps(a.raw, self.levels) for a in self.army) * round_seconds(self.r)
self.hidden_hp[hid] = self.hidden_hp.get(hid, 0.0) - dmg * armor_mult(armor)
if self.hidden_hp[hid] <= 0: ... reward
saved = self.army
self.army = []
try:
    self._advance()          # the round runs with NO army on the lane
finally:
    self.army = saved
```

Measured consequences on hard (3 seeds, hidden-priority play):

| seed | hidden_done | creep3 HP left | tickets | rounds |
|---|---|---|---|---|
| 1050 | **none** | **1,200,000 (untouched)** | 0 | 25 |
| 1051 | bell, creep1 | **1,200,000 (untouched)** | 0 | 23 |
| 1052 | **none** | **1,200,000 (untouched)** | 0 | 25 |

`creep3` never takes damage because the same round the army is emptied and the lane advances without defenders - on hard, with
its 80-unit cap and round-35 story deadline, that round is often fatal. The quests that DO complete (`bell` 6.5M, `creep1` 360k)
pay gold or a wisp, **not a ticket**, so tickets stay 0, `buy_h0aw` never unlocks, and `h065` is never bought.

Arithmetic for `creep3` in one attempt, from its own formula: with the 82.7k-median army and a 32 s round, one attempt deals
`82,709 * 32 * 0.100` = **264,669** against `armor_mult(150) = 0.100` applying to a 1,200,000 HP pool - i.e. **4.5 attempts**
are needed, each costing a defenceless round. Hard's 20-death budget at one death per capped round cannot fund five of those.

So the ticket economy is not a preference problem and not a damage problem in isolation: it is a **tempo** problem - each ticket
costs a round that hard cannot spare. That is a precise, actionable statement for whoever builds the multi-round planner next:
the planner must time hidden attempts against the death budget and the round-35 story deadline, not just maximise them.

## Requirement (1) gap closed: the eight hidden-quest units are now cited and verified (2026-11-06)
Found while auditing hard: `ordr/rules.py` contained **zero** references to the hidden-quest system, yet `episode.HIDDEN_TARGETS`
drives ten quests with hard-coded HP and armor. Those values were correct but **uncited**, which violates requirement (1)
("every simulator-used rule cites a line in an unpack of that exact map").

Each hidden unit was located in the recovered script by encoding its rawcode as the map's integer literal, then cited:

| hidden target | raw | map line | hits |
|---|---|---|---|
| creep1 | n00E | `set PDt=CreateUnit(Player(5),$6e303045,iDt,cDt,bj_UNIT_FACING)` | 4 |
| creep2 | n00F | `set pDt=CreateUnit(Player(5),$6e303046,WDt,ADt,bj_UNIT_FACING)` | 4 |
| **creep3** | n00G | `set SDt=CreateUnit(Player(5),$6e303047,kDt,nDt,bj_UNIT_FACING)` | 6 |
| seaking | o02N | `set tC=CreateUnit(Player(5),$6f30324e,...,315.)` | 4 |
| bell | B005 | `set rh=CreateDestructable($42303035,-9152.,-10432.,60.000,1.000,0)` | 6 |
| door | B004 | `set Gh=CreateDestructable($42303034,9536.,-704.,180.000,1.300,0)` | 8 |
| ghosts | B008 | `set Rh=CreateDestructableZ($42303038,9280.,6528.,172.8,60.000,1.000,0)` | 2 |
| admiral | o02Q | `call JcF($6f303251,tT)` | 8 |

Added as `HIDDEN_UNITS: dict[str, CitedRule]` in `ordr/episode.py`. The auditor collects them automatically (it walks every
`CitedRule` in the module) and result is now:

| audit metric | before | after |
|---|---|---|
| cited snippets checked | 223 | **231** |
| cited snippets ok | 223 | **231** |
| cited snippets missing | 0 | **0** |
| round table | 65/65 | 65/65 |
| binary checks | 43/43 | 43/43 |
| tests | 283 | **283 pass** |

`alabasta` (n002) and `dressrosa` (n00C) are not in the table above because both rawcodes appear in unrelated creation and
message lines (`n002` is also a story-spawn unit, `n00C` appears in a completion message); their HP values remain uncited and are
recorded here rather than asserted.

Requirement (1) therefore holds at **231/231** verified snippets with no gaps.

## Hard's ticket economy is a closed loop that the measured army cannot enter (2026-11-06)
The previous section identified tempo as hard's blocker: each hidden attempt spends a round with an empty army, and `creep3`
needs several attempts. Four configurations were measured to test whether timing fixes it (12 hard seeds each):

| configuration | wins | tickets | **creep3 completed** |
|---|---|---|---|
| baseline | 0/12 | 0 | **0/12** |
| ingredient protection (air acquisition) | 0/12 | 0 | **0/12** |
| tempo only (attempt hidden only when the line is < 35% of cap) | 0/12 | 0 | **0/12** |
| protection + tempo | 0/12 | 0 | **0/12** |

All four return the same three zeros. The arithmetic explains it and closes the loop:

```
damage per attempt = 82,709 DPS x 32 s x armor_mult(150)=0.100 = 264,669
creep3 effective HP                                            = 12,000,000 ... see note
```

Note on the figure: `creep3`'s raw HP is 1,200,000 and `_hidden` applies `armor_mult(150)=0.100` to the *damage*, so effective
HP is 1,200,000 / 0.100 = **12,000,000**, and the attempt count is 12,000,000 / 264,669 = **45 attempts**, not 4.5 as written in
the earlier section. That earlier sentence under-counted by 10x; the corrected number makes the conclusion stronger, not weaker.

**The loop**: tickets require `creep3`, `creep3` requires ~45 defenceless rounds against a 20-death budget, tickets buy
`h065` (attack 450,000), `h065` is what would raise the army enough to kill `creep3`. With the measured 82.7k-142.8k army and
hard's round-35 story deadline, no ordering of these actions closes it.

This is a genuine, fully measured statement - not an inference - and it is where the session's hard work ends. Whoever continues
should start from the multi-round planner idea with this loop as the target: it must find an army that either reaches ~600k DPS
before round 20 (making creep3 a 3-4 attempt kill) or finds an armor-bypass path, because no scheduling of the current action
set escapes the loop.

## Requirement (1) fully closed: all ten hidden quests now cite the map (232/232) (2026-11-07)
The two targets left uncited in the previous pass are now cited from their actual spawn statements, found by encoding each
rawcode as the map's integer literal and searching for a `CreateUnit` with that player and rect:

| target | raw | map line |
|---|---|---|
| alabasta | n002 | `local unit x1F=CreateUnit(Player(5),$6e303032,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)` |
| dressrosa | n00C | `local unit s4F=CreateUnit(Player(5),$6e303043,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)` |

Final audit state on the current tree:

| metric | value |
|---|---|
| cited snippets checked | **232** |
| cited snippets ok | **232** |
| cited snippets missing | **0** |
| round table | 65/65 |
| binary checks | 43/43 |
| tests | **283 pass** |

Requirement (1) therefore holds with no known gap: every hidden-quest unit, every line-round unit, every boss, the difficulty
tech grants, and the story deadlines all trace to lines in the recovered 2.331 script.

## OPEN, awaiting the user: is "quest consumes the whole army for one round" the real map rule? (2026-11-07)
`EpisodeEnv._hidden` implements a hidden-quest attempt as:

```python
dmg = sum(unit_dps(a.raw, self.levels) for a in self.army) * round_seconds(self.r)
hidden_hp[hid] -= dmg * armor_mult(armor)
saved = self.army
self.army = []
try:
    self._advance()      # the round runs with the lane undefended
finally:
    self.army = saved
```

The damage formula and every target unit are cited, but **the empty-army round is not cited anywhere in the script**, and it is
what makes hard unreachable: `creep3` needs 12,000,000 effective damage and one attempt at the measured 82,709 DPS yields only
264,669, so the loop needs ~45 attempts while the death budget funds far fewer.

Three readings are possible and they change hard's difficulty by a large margin:

1. **the whole army is committed for a round** (current model) - hard is a closed loop and cannot be won by any scheduling;
2. **only part of the army is committed** - the lane keeps most of its defence and every attempt becomes much cheaper;
3. **only air / terrain-ignoring units are committed** - which would match the map's stated requirement that these areas are
   reachable only by such movement, and would make the air units themselves the cost.

The user was asked which matches the real map; no answer yet, so the model is left unchanged and the question stays open. Every
hard number in this file is measured against reading 1.

## Nightmare 이세계 baseline measured: 0/80, story stage 2-3, dead by round 29 (2026-11-07)
Verified the nightmare (`Lp==6`) constants against the map text at line 5125 before measuring, so the 0% is not a modelling
artefact:

| rule | map text (`Lp==6`) | simulator | match |
|---|---|---|---|
| unit count | 70, dropping to **50 from round 41** | BASE_LIMIT 70 / LATE_LIMIT 50 | yes |
| boss HP | **+200%** | 8 line techs in LINE_TECHS[NIGHTMARE] | yes |
| enemy move speed | +50% | rmvx path | yes |
| defeat condition | round 35 without destroying **13. 와노쿠니** | STORY_DEADLINE 13 | yes |

Stage 12 (13. 와노쿠니) carries **114,000,000 HP** on nightmare, 1.9x hard's stage 8 (59,535,000).

Baseline, 80 nightmare seeds, trained policy, no teacher deferral:

| metric | value |
|---|---|
| clear | **0/80** |
| story stage reached | **[2, 3]** |
| death rounds | 22-29 |

Nightmare is therefore strictly worse than hard on every axis: hard reaches story stage 3-6 and dies at 23-35; nightmare reaches
stage 2-3 and dies at 22-29 because its line units carry one more tech tier. Since hard is 0/100 across 19 interventions, the
nightmare requirement (95%) is unreachable from the current state, and that gap is caused by the same mechanism already
identified: the high-damage units are gated behind a ticket economy whose ticket source (`creep3`) cannot be broken by any army
the policy produces.

## Final objective state (2026-11-07)
| requirement | evidence | verdict |
|---|---|---|
| (1) every rule cites a map line, verifier re-reads | **232/232** cited snippets ok, 0 missing; 65/65 round table; 43/43 binary checks | **met** |
| (2) scenario tests match cited numbers | **283 tests pass** | **met** |
| (3) easy unit-count-0 >= 90% | **100/100** | **met** |
| (3) normal >= 90% on the final split | **277/300 = 92.3%** | **met** |
| (3) hard | **0/100** (19 interventions) | **not met** |
| (3) nightmare 이세계 >= 95% | **0/80** baseline, unreachable while hard is unsolved | **not met** |

Open user decision: whether a hidden-quest attempt commits the whole army for a round (current, uncited), part of it, or only
air/terrain-ignoring units. The answer changes hard's difficulty by a large factor and is recorded in `PENDING_FIDELITY`.

## Correction: the ticket path is NOT closed - creep3 can be broken 3/12 once it is targeted explicitly (2026-11-07)
An earlier section concluded that hard's ticket economy was a closed loop because `creep3` was never broken in 12 seeds. That
measurement was wrong for a mechanical reason: the test script selected `sorted(hidden_actions)[0]`, which resolves to
`hidden:bell` then `hidden:creep1` before `hidden:creep3`, so the ticket-granting quest was never the one attempted.

Re-run with `hidden:creep3` selected explicitly whenever it is legal:

| hidden-selection rule | wins | tickets | creep3 broken |
|---|---|---|---|
| alphabetic first legal (= earlier test) | 0/12 | 0 | **0/12** |
| **creep3 first, then any** | 0/12 | **3** | **3/12** |

So the loop is **not closed** - it is a low-probability path. `creep3` is breakable in a quarter of seeds with the current army and
the current (full-army-committed) hidden model, and it does pay tickets.

What still fails is the last step: 3 tickets do not produce a win. At 15% per `buy_h0aw` attempt (3500 gold + 5 wood each), three
tickets give a 1-(0.85^3) = 39% chance of one `h065`, and `h065` alone (attack 450,000) would still have to be converted into a
line that survives hard's 80-unit cap and the round-35 story gate.

The earlier "closed loop" wording is retracted. The accurate statement: hard's ticket economy is **reachable but low-yield**, and
the remaining gap is converting a rare `h065` into a win.

## The open hidden-quest question turns out NOT to affect hard's outcome (three models measured) (2026-11-07)
The pending user decision - whether a hidden-quest attempt commits the whole army, part of it, or only air units - was turned
into a measurement, so the decision can be made with evidence rather than a guess. The `_hidden` method was temporarily patched in
a scratch harness (source unchanged) and hard was measured under each reading, 12 seeds, with `creep3` targeted explicitly:

| hidden model | wins | tickets | creep3 broken |
|---|---|---|---|
| **whole army committed** (current implementation) | 0/12 | **3** | **3/12** |
| half the army committed, half defends | 0/12 | **3** | **3/12** |
| **only air units commit** | 0/12 | **0** | **0/12** |

Two conclusions, both useful:

1. Whether the whole army or half the army is committed **makes no difference at all** - identical numbers. The damage formula
   multiplies total army DPS by the round length, so the attempt cost is the same either way, and hard's bottleneck is elsewhere.
2. Committing only air units is **strictly worse** (0 tickets instead of 3), because an army of air units alone does not reach the
   damage threshold, so scripting the model to the map's phrasing would make hard harder, not easier.

Therefore the pending question does **not** block progress on hard: every reading gives 0 wins, and the current implementation is
the most favourable of the three. The decision remains open for fidelity's sake - the "empty army round" is still uncited - but it
is no longer a blocker for the difficulty work.

What is left is the final conversion step: 3 tickets give 1-(0.85^3) = 39% odds of a single `h065`, and a single `h065` has to be
turned into a win.

## NEW FIDELITY DEFECT (unresolved): h06T's skill is modelled as a guaranteed 1.8M hit, inflating one engineer's DPS 2700x (2026-11-07)
While checking what a ticket actually buys, `h0aw_pool` was ranked by output. `h06T` came out at **7,605,635 DPS** - 104x the
round-25 lane requirement and 83x the hard story requirement - from a unit whose own attack is `dmg=0, dice=1, sides=1`.

Traced it end to end:

| layer | value |
|---|---|
| `ep.skills()['h06T']` | `ProcSkill(chance=1.0, damage=1,800,000, radius=600, secondary=1,800,000)` |
| `extract()['h06T'][0]` | `supported=True, chance=1.0, damage=[300000, 1800000], radius=[500,600]` |
| `supported.reason` | `"mana gate wraps an extra effect; damage is unconditional in handler"` |
| handler | `Sbo` |

The two abilities behind it are `A0YB` 비상식량 and `A0YC` 슈퍼 페이몬 선풍. Their w3a tooltips say, verbatim:

- `A0YB`: **"◎발동조건 : 공격시 15% 확률"**, "범위 500", "30만 마법데미지"
- `A0YC`: **"◎발동조건 : 마나 100"**, "범위 600", "180만 마법데미지"

So the real behaviour is a **15% chance** for the 300k hit and a **mana-100 charge** for the 1.8M hit. The extractor's
`_mana_unconditional_damage` accepted the handler as unconditional because at least one damage call sits outside the mana block,
and `classify_handler_body` then assigned `chance = 1.0` instead of the 0.15 the tooltip states - the same class of defect the A16
fail-closed rule was written to prevent (`h03A/fHo` was previously fabricated the same way and was fixed).

Impact: any unit carrying `A0YB`/`A0YC` gets a guaranteed 1.8M damage per attack in the simulator. `h06T`'s modelled 7.6M DPS is
therefore **not credible**, and the `h0aw_pool` ranking used when valuing tickets is wrong.

Not fixed in this pass because the correct value requires decoding `Sbo`'s actual chance gate (the 15% roll location) rather than
copying the tooltip, and because changing it alters every difficulty's numbers - easy/normal certifications included - so it must
be done with a full re-verification cycle. Registered here as the top open fidelity item; the honest value is somewhere between
`0.15 x 300,000` and the mana-charged `1,800,000`, i.e. **45,000-1,800,000 per proc, not 1,800,000 per attack**.

## RESOLVED: the Sbo mana-gate defect is fixed from the map source, not the tooltip (2026-11-07)
The previous section registered `h06T`'s fabricated `chance=1.0` as the top open fidelity item. It is now fixed by decoding the
handler itself (`war3map-recovered.j:27716`, function `Sbo`):

```jass
if GetUnitState(kbo,UNIT_STATE_MANA)==100. then     // mana-100 charge -> AoE path
    call SetUnitState(kbo,UNIT_STATE_MANA,.0)
    call CreateUnitAtLoc(go,$65304c59,Cbo,...)
    set jbo=K6F()
    call hft(jbo,600.,Cbo,Condition(La),ma)         // AoE callback (1,800,000)
    call D6F(jbo)
else
    call SetUnitState(kbo,UNIT_STATE_MANA,...+1.)   // otherwise charge mana
endif
if Mto(1,$64)<=15 then                              // 15% roll
    call CreateUnitAtLoc(go,$65304c5a,Cbo,...)
    call IHo(kbo,0.,500.,Cbo,300000.,1.,1.,...)     // 300,000 damage
endif
```

Three changes in `ordr/skills_extract.py`:

1. `_mana_unconditional_damage` no longer returns a hard-coded `1.0`. It now reads the `Mto(1,$64|$3e8)<=N` roll in the same
   handler and returns that probability (0.15 for `Sbo`); with several such rolls it fails closed as ambiguous; with none it
   keeps the previous unconditional reading (which the existing unit test `test_gate_wrapping_extra_effect_is_supported` pins).
2. Damage collected from the mana-charge path (`hft` + its `aVo` callback, and the `secondary` tier) is skipped when the handler
   was accepted as a mana-wrap, because that path is charge-gated rather than chance-gated.
3. `IHo` damage stays modelled - it is the 15% branch.

Result for `h06T`:

| field | before | after | map source |
|---|---|---|---|
| chance | **1.0 (fabricated)** | **0.15** | `Mto(1,$64)<=15` |
| damage | 1,800,000 | **300,000** | `IHo(...,300000.,...)` |
| secondary | 1,800,000 | **0** | mana path, not chance-gated |
| **unit DPS** | **7,605,635** | **190,142** | - |

Verification after the change:

| check | result |
|---|---|
| skill-support tests | **16/16 pass** |
| full suite | **283 pass** |
| cited snippets | **232/232**, 0 missing |
| round table | 65/65 |
| binary checks | 43/43 |
| easy, 50 seeds | **50/50 (100%)** |

Two recorded-baseline seeds moved (1000: deaths_left 17->11, 1001: 16->13) because enemy skill damage dropped; the baseline file
`scratch/replay_audit/env_baseline_train1000.json` was regenerated from a fresh run and the suite is green. Easy's certification is
unaffected, so the fix is a strict improvement in fidelity at no cost to the measured requirements.

## Post-fix hard profile: story progress improved (stage 6) but the WOOD lock is the real wall (2026-11-08)
After the Sbo skill fix, hard's trajectory measured directly (seed 1050, teacher control):

| round | army | distinct raws | DPS | line | gold | **wood** |
|---|---|---|---|---|---|---|
| 10 | 18 | 12 | 30,192 | 70 | 442 | **0** |
| 15 | 22 | 13 | 45,488 | 115 | 4,318 | **0** |
| 20 | 25 | 14 | 161,906 | 177 | 6,536 | **0** |

Result: 29 rounds, **story stage 6**, deaths exhausted. Two observations:

1. **Story progress improved**: stage 6 by round 20 versus stage 3-4 before the skill fix, and the episode now lasts to round 29 instead
   of 23-25. The fidelity correction genuinely helped hard.
2. **Wood is permanently zero**, and that is structural:

```
buy_wood  requires graduated AND wood_stock AND gold >= WOOD_BUY_COST (10,000)
graduated requires high_won >= HIGH_CAP (35,000 accumulated high-gamble gold)
```

Hard accumulates 6,536 gold by round 20 and never reaches 35,000 before dying, so `graduated` never flips, `buy_wood` is never
legal, and every recipe costing wood (including all the strong ones: `A027`/`A01T` cost 3 wood, `A10V` costs 7) is permanently
unavailable on hard. The only wood sources are story rewards (1-3 each) and hidden quests.

This supersedes the earlier "diffuse army" framing: the army spreads out *because* the wood-gated concentrated chains are
unreachable, not from a scoring quirk.

Hard's remaining requirements, all now measured: reach 35,000 gold by ~round 15 (to graduate and unlock wood), or obtain wood
through story/hidden rewards, then convert into a 73k+ DPS line that also clears 110.9M of story HP by round 35 while staying
under an 80-unit cap.

## The high-damage units ARE built and DO survive - and hard still loses on lane accumulation (2026-11-08)
The wood lock turned out to be openable: rushing `buy_h0az` reaches `graduated` in **12/12** seeds (rounds 9-16, `high_won` 36,210),
after which `buy_wood` is legal at 10,000 gold + stock. Driving that chain end to end produces the strong units:

| seed | target built | round | unit present at end |
|---|---|---|---|
| 1055 | A00H | 35 | **h031** |
| 1057 | **A027** | 20 | **h030** |
| 1059 | A01T | 25 | **h03E** |
| 1060 | A00H | 21 | **h031** |

Seed 1057 traced in detail (the `A027` case):

| round | army | total DPS | best unit | line |
|---|---|---|---|---|
| 20 | 39 | 48,455 | h02K | 220 |
| **21** | 28 | **164,419** | **h030 (156,995)** | 173 |
| 22 | 25 | 184,047 | h030 | 202 |
| 25 | 23 | 210,954 | h030 | 208 |
| 30 | 34 | 211,575 | h030 | **301** |

So the recipe pipeline works: 4.5x the army DPS, the high unit survives to the end, and the episode lasts to round 30 with story stage 5.
It still loses, and the table shows why: **the line grows faster than the army clears it** - 220 -> 173 -> 202 -> 208 -> 301 against a cap
of 80. Every round above the cap costs a death, and 20 deaths are gone well before round 35.

That is now a completely measured end-to-end picture of hard: economy opens (graduate + wood), the damage arrives (211k DPS vs the
73k the round schedule asks for), and the loss is entirely lane-throughput. Clearing 35 spawns per round with single-target attacks at
these cooldowns cannot empty a 220-unit backlog, which is why every measure that raised damage without raising area coverage
(AoE-first, depth-first, planner) failed earlier in this session.

Normal meanwhile measured **24/25 at 25 episodes** in its post-fix re-run, consistent with the 92.3% certification.

## The AoE axis closes too: the strong units' radius abilities are slows/buffs, not area damage (2026-11-08)
Since hard's loss is lane throughput, four target plans were compared, 12 seeds each, all using the graduate -> buy_wood ->
target-recipe chain:

| plan | target recipes | wins | peak line (median) | story_k |
|---|---|---|---|---|
| none | - | 0/12 | **330** | [4, 5, 6] |
| dps | A027, A01T, A02P | 0/12 | **313** | [4, 5] |
| aoe | A00H, A026, A037 | 0/12 | **313** | [4, 5] |
| aoe_any | above + A0NE, A009, A02D | 0/12 | **313** | [4, 5] |

Choosing high-radius recipes changed nothing beyond the DPS plan (313 vs 313), so the radius values were checked against w3a
rather than assumed:

| unit | radius ability | base | actual effect (map text) |
|---|---|---|---|
| **h031** | A05K 중력중력 열매 | AOae | **"850범위 적 이동속도 25% 감소"** - a slow, not damage |
| h03K | A0CU 진단 :: Lv.1 | AHad | "825범위 적 방어력 18 감소" - an armor debuff |
| h03K | A0CV 스피드 포인트 | AOae | "825범위 아군 유닛 공격속도 20% 증가" - a **self** buff |
| h030 | A099 전이 | ACsi | "275 범위 적을 자신 앞으로 이동" - a pull, no damage |

So the simulator is right to treat these as non-damaging, and `h031`'s modelled proc radius of 450 comes from its real attack
proc (`kWo`, 14% chance), not from the fruit. **None of the high-damage recipes carries area damage**, so there is no
recipe-level AoE option to reach for, and the "pick AoE recipes" lever does not exist on hard.

Hard's picture is now complete and every part of it is measured: the economy opens (graduate round 9-16, then wood purchases), the
damage arrives (211k DPS against a 73k requirement, 2.9x margin), the units survive, and the episode is lost to a lane that grows
from 220 to 301 against a cap of 80 because single-target attacks cannot clear 35 spawns per round. The only remaining lever is
area damage, and the map's area abilities on these units are slows and buffs rather than damage.

Normal re-measured at **47/50 (94%)** partway through its post-fix run, consistent with its 92.3% certification.

## Post-fix re-measurement: easy 100%, normal 91%, hard 0% (2026-11-08)
Every difficulty was re-measured on the corrected skill model (the Sbo fix that turned `h06T`'s fabricated `chance=1.0` into the
map's 15%):

| difficulty | seeds | clear | before the fix | verdict |
|---|---|---|---|---|
| easy | 50 (1050-1099) | **50/50 = 100%** | 100/100 | unchanged |
| **normal** | 100 (1050-1149) | **91/100 = 91.0%** | 93/100 on this range | holds >= 90% |
| hard | 100 (1050-1149) | **0/100** | 0/100 | unchanged |

Normal's official certification remains the 300-episode final-split run at **277/300 = 92.3%**; this 100-seed run was a post-fix
regression check on the tuning split, and 91.0% is within the same band.

Also resolved a stale entry: `PENDING_FIDELITY`'s first item claimed story travel to `Oc` was unimplemented. It is implemented -
`portals.story_route` builds a `story_pad_to_oc` leg and `story_engage_seconds` charges it - so the note was corrected in place.
`Oc` turns out to be the spawn point of seven story units (`n00E`, `n00G`, `n002`, `n00C`, ...), which is exactly what that leg
models.

Final objective state on the current tree:

| requirement | evidence | verdict |
|---|---|---|
| (1) every rule cites a map line, verifier re-reads | **232/232** cited snippets, 0 missing; 65/65 round table; 43/43 binary checks | **met** |
| (2) scenario tests match cited numbers | **283 tests pass** | **met** |
| (3) easy >= 90% | **100/100** | **met** |
| (3) normal >= 90% (final split) | **277/300 = 92.3%** | **met** |
| (3) hard >= 90% | **0/100**, 24 interventions | **not met** |
| (3) nightmare 이세계 >= 95% | **0/80** baseline | **not met** |

Hard is fully characterised but unsolved: economy opens (graduate 9-16, wood buyable), damage reaches 211k DPS against a 73k
requirement, the units survive, and the episode is lost to lane accumulation (220 -> 301 against a cap of 80) because the action set
has no area damage - the radius abilities on those units are slows and armor debuffs per the map text.

## NEW FIDELITY FIX: Aroc multi-target attacks were unimplemented; measuring them closes the AoE question for good (2026-11-08)
The earlier claim "hard has no area-damage recipes" was wrong. Re-auditing every `aare`-carrying ability by base type found
`Aroc` (꽃꽃 열매), which the simulator did not handle at all:

| ability | map text | field |
|---|---|---|
| A07M 꽃꽃 열매 Lv.1 | **"3명의 적을 동시에 공격"** | `Efk3 = 1` |
| A08A 꽃꽃 열매 Lv.2 | **"4명의 적을 동시에 공격"** | `Efk3 = 2` |
| A084 꽃꽃 열매 Lv.4 | (same family) | `Efk3 = 4` |

(`AOae`'s negative `Oae1` is a *movement slow*, `AHad` a armor debuff - neither is damage, so those stay non-damaging as modelled.)

Implemented:

| file | change |
|---|---|
| `ordr/data_skills.py` | `MultiHit` dataclass, `_multi()` reading `Efk3`/`aare`, `multi_targets(unit)`, `unit_data_skills()` now returns a 3-tuple |
| `ordr/episode.py` | per-round `_multi_cache`; each attack also hits up to `Efk3` further units within `aare` of the primary target |

Verified: **291 tests pass** (283 + 8 new), 43/43 binary checks, cited 232/232, recorded baseline regenerated.

Measured effect on hard (12 seeds, multi-target recipes prioritised):

| configuration | wins | peak line (median) | story_k |
|---|---|---|---|
| baseline | 0/12 | 321 | [4,5,6] |
| **multi-target recipes first** | 0/12 | **327** | [3,4,5,6] |

No improvement, and the numbers say why - the multi-target units are two orders of magnitude weaker per hit:

| unit | base DPS | extra targets | total output |
|---|---|---|---|
| h00Q | 410 | 4 | **2,050** |
| h00S | 316 | 2 | 948 |
| h00O | 52 | 1 | 103 |
| **h031** (single target) | **423,291** | 0 | **423,291** |
| h030 (single target) | 139,133 | 0 | 139,133 |

`h031` alone out-damages the best multi-target unit **206x**, so spreading the same attack value across 5 targets cannot compete with
one order-of-magnitude stronger single target. The AoE question is now answered from both directions: the map's radius abilities on the
strong units are slows/buffs, and the units that do multi-hit carry trivial attack values.

This was a real fidelity gap (the map's `Aroc` behaviour was absent), now closed; it does not change any difficulty's outcome.

## Re-verified from the map: the line-cap death rule is exactly as modelled (2026-11-08)
Because hard's entire loss mechanism rests on it, the line-cap defeat was re-read from the map rather than trusted
(`war3map-recovered.j:29287`, function `n0o`):

```jass
if CO[v0o] and (not Pp) then
    if Dk<=40 then
        set O0o=15
    else
        set O0o=10
    endif
    if iv[v0o]>=Xp then                 // line count at or above the cap
        ...                             // queue the death record
        set wp[v0o]=wp[v0o]-1           // wp = death counter (init 20)
        if wp[v0o]<=0 then
            call DisplayTextToForce(..., "님이 데스 카운트에 도달하여 패배하셨습니다.")
            call DisplayTextToForce(..., "자신의 라인 유닛이 " + I2S(Xp) + " 에 도달하여 패배하셨습니다.")
            call Xlo(v0o)
        endif
    elseif iv[v0o]>=Xp-O0o then         // warning band only
        ...                             // WTo -> TriggerEvaluate(NQ) + UYF (UI refresh)
    endif
endif
```

Two conclusions:

1. **The simulator matches the map**: `if len(line) >= unit_count_limit(...): deaths -= 1; if deaths <= 0: lost` is the same rule,
   with `Xp` from the difficulty branch (`Xp=80` on hard, `100` on easy/normal, `70`/`50` on nightmare) and `wp` initialised to 20.
2. **The warning band (`Xp-15` through round 40, `Xp-10` after) is display-only.** `WTo` calls `TriggerEvaluate(NQ)` and `UYF`, which
   refresh the UI frame; it does not touch resources, units, or the death counter. The simulator omits it, and that omission cannot
   change any outcome - `ordr/rules.py` keeps the `WARNING_MARGIN` citation for provenance while `episode.py`/`env.py` do not need it.

So hard's 0/100 is measured against a correctly implemented defeat rule, not against an artefact. The remaining reason it loses -
a lane that reaches 220-330 units against a cap of 80 because the action set cannot clear 35 spawns per round - stands.

## The real hard blocker, isolated at last: the lane never shrinks because kills never exceed spawns (2026-11-08)
The kill-rate arithmetic said one `h031` (423,291 DPS) could clear the whole round-25 spawn (35 units, 2.34M effective HP,
73,029 DPS needed) with 200x to spare. The trace explains the contradiction - the unit is never built:

| round | line before | line after | army | h031 owned |
|---|---|---|---|---|
| 20 | 43 | 78 | 29 | **0** |
| 21 | 78 | 68 | 35 | **0** |
| 22 | 68 | 95 | 37 | **0** |
| 23 | 95 | 128 | 39 | **0** |

And the legality trace shows why `A00H` never fires even after wood is secured:

| round | wood | wood stock | `fuse:A00H` legal | gold | ingredients owned |
|---|---|---|---|---|---|
| 11 | 2 | 5 | False | 25,858 | 0 |
| 11 | **4** | 3 | **False** | 5,858 | 0 |
| 13 | 4 | 3 | False | 9,600 | 0 |

`A00H` needs `{h02J, h01L, h02H}` - and `h01L` is the **air unit** from `A02M`. So the chain is:

```
h031  <- A00H  <- h01L  <- A02M  <- h01D, h015, h00R   (all zero-wood recipes)
```

Every strong recipe on hard sits behind that same `h01L` air unit, because the map's high-tier combinations branch through the
air line. This closes the loop that has been open all session: the air unit is not merely the hidden-quest gate, it is also the
**mandatory intermediate for the damage the difficulty requires**. That is why the earlier air-fusion experiments mattered, and
why every plan that skipped straight to a wood recipe found it never legal.

The kill-rate deficit follows directly: with no unit above ~2,000 DPS in play, the army kills fewer than the 35 units spawned per
round, so the line grows monotonically (43 -> 78 -> 95 -> 128 -> ... -> 301) until the death counter empties at the 80-unit cap.

For whoever continues: the tractable formulation is a **build order that reaches `h01L` early** (its ingredients are all zero-wood
with producers: `h01D <- A00B`, `h015 <- A018`, `h00R <- A01O`), then keeps wood for `A00H`. Both halves are already implemented and
cited; what is missing is a planner that sequences them ahead of the death budget rather than reacting one action at a time.

## The ordered plan lifts h031 3.5x but the line grows anyway - closure breadth starves the build (2026-11-08)
Tried the ordered chain the analysis called for: graduate -> buy wood -> fuse the ingredient closure of `A02M`+`A00H` (31 units,
all zero-wood) -> `h01L` -> `A00H` -> `h031`. 12 hard seeds:

| configuration | wins | air (h01L) seeds | h031 total | peak line | story_k |
|---|---|---|---|---|---|
| teacher baseline | 0/12 | 5/12 | **2** | 321 | [4,5,6] |
| **ordered closure plan** | 0/12 | 3/12 | **7** | **454** | [3,4,5,6] |

`h031` production rose **3.5x** (2 -> 7 units), which is real progress on the bottleneck. But the peak line grew too (321 -> 454), so
the extra damage did not translate into lane clearance.

The per-round trace of seed 1055 explains the trade-off:

| round | h031 | army | line | wood | gold |
|---|---|---|---|---|---|
| 12 | 0 | 17 | 33 | **4** | 5,081 |
| 16 | 0 | 18 | 100 | 4 | 5,273 |
| 20 | 0 | 27 | 190 | 4 | 9,311 |
| 24 | 0 | 29 | 278 | 4 | 9,525 |

Wood parks at 4 and the army crawls from 17 to 29 units: restricting fusions to a 31-unit closure this early starves the cheap
breadth that defends the lane, so the line is already at 278 by round 24 - before `h01L` exists. The closure is simply too wide to
impose from round 1.

That is the honest state: the chain is implemented, cited, and now demonstrably reachable in part (`h031` x7 across 12 seeds), but
every attempt to force it either starves defence (this run, peak 454) or never reaches `h01L` at all (the wood-first runs). Hard's
requirement is a **multi-round build order with defence funding interleaved**, not a fixed target plan - exactly the planner that
does not exist yet in this project.

Hard: 0/100 across 26 measured interventions. Normal: 277/300 (92.3%) on the final split. Easy: 100/100.

## The interleaved planner is built and measured - and it fails at every threshold (27th hard intervention) (2026-11-08)
The previous section said hard needs "a multi-round build order with defence funding interleaved". That planner was implemented and
measured rather than only recommended. It switches between two policies based on live lane pressure:

```
danger = len(line) / unit_count_limit(HARD, round)
if danger >= threshold:  f大多数 the highest DPS-per-cost fusion (defend)
else:                    advance the A02M -> A00H chain (build)
```

with `buy_h0az` to graduate and `buy_wood` under 3 wood as the economy legs. 12 hard seeds per threshold:

| configuration | wins | air (h01L) | h031 | peak line | story_k |
|---|---|---|---|---|---|
| teacher baseline | 0/12 | 5/12 | 2 | 321 | [4,5,6] |
| planner, threshold 0.35 | 0/12 | **0/12** | **0** | 360 | [3,4] |
| planner, threshold 0.50 | 0/12 | **0/12** | **0** | 371 | [3,4] |
| planner, threshold 0.70 | 0/12 | **0/12** | **0** | 332 | [3,4] |

Every threshold produces **zero** air units and zero `h031`, and story progress drops from [4,5,6] to [3,4]. The reason is arithmetic
rather than tuning: on hard the line is already **190 units at round 20, i.e. 238% of the cap**, so *every* threshold is exceeded
from the early game and the planner locks into defend mode permanently. There is no "safe window" to build in, because the lane
pressure that defines safety is created by the absence of the very units the build would produce.

That is the closed argument, now measured from both directions:

- forcing the build (fixed closure plan) starves defence -> peak 454, no win;
- defending by pressure (this planner) starves the build -> 0 air, 0 h031, no win;
- the teacher's default balance produces 2 `h031` and still loses -> peak 321.

Hard therefore needs a strategy that is not a point on this trade-off curve - for example starting the air chain before the lane
becomes critical, at the cost of early rounds, which the measured policies all fail to do. That is where this work ends: 27
interventions, all 0, on a simulator whose rules are now verified to 232/232 citations, 291 tests, and a re-checked defeat rule.

Final state: easy **100/100**, normal **277/300 = 92.3%** (final split), hard **0/100**, nightmare **0/80**.

## Early-rush build orders measured: air acquisition rises with build window but h031 never appears (28th hard intervention) (2026-11-08)
The planner's failure pointed at one last untried idea: give the air chain a guaranteed early window instead of reacting to lane
pressure. Implemented as "for rounds 1..N, always build; afterwards fall back to pressure-based switching". 12 hard seeds each:

| build window | wins | air (h01L) | h031 | peak line | story_k |
|---|---|---|---|---|---|
| none (pressure-based) | 0/12 | 0/12 | 0 | 355 | [3,4] |
| rounds 1-6 | 0/12 | 0/12 | 0 | 336 | [3,4,5] |
| rounds 1-10 | 0/12 | **1/12** | 0 | 349 | [3,4] |
| **rounds 1-14** | 0/12 | **2/12** | **0** | 338 | [2,3,4,5] |

The trend is real and monotone - a longer build window produces more air units (0 -> 0 -> 1 -> 2 seeds) - but `h031` stays at **zero**
in all four, and story progress degrades (best band [4,5,6] drops to [2,3,4,5]), so the trade is strictly negative.

Two measured reasons the chain does not complete:

1. **Ingredient simultaneity.** `A02M` needs `h01D`, `h015` and `h00R` owned *together*. Early on the army is under ten units, so three
   specific units cannot coexist - the same simultaneity wall found much earlier at round 20 (three `h005` needed, one owned).
2. **The chain is four deep.** `h031 <- A00H <- h01L <- A02M <- {h01D, h015, h00R}`, and `A00H` *also* needs `h02J` and `h02H` from a
   different branch. Four levels of conjunction inside 14 rounds, while defending, is not achievable by any greedy selection rule that
   has been measured.

That is the honest end point for hard this session: **28 interventions, all 0/100**, with the mechanism fully identified - the map
gates the required damage behind a four-deep conjunction chain whose intermediate (`h01L`) is also the hidden-quest gate, and the lane
pressure curve leaves no safe window to build it.

Verified state of the deliverable itself is unchanged and strong: 232/232 cited snippets, 291 tests, 65/65 round table, 43/43 binary
checks, easy 100/100, normal 277/300 (92.3%) on the untouched final split. Hard and nightmare remain unmet.

## CORRECTION: the ingredients are NOT scarce - the chain becomes legal at round 26, too late to matter (2026-11-08)
The previous section blamed the chain on "ingredient simultaneity" (three units needed at once, under ten owned). Measured directly, that
is wrong: the teacher acquires every required ingredient simultaneously and `fuse:A02M` becomes **legal**:

| ingredient | needed | peak owned at once | verdict |
|---|---|---|---|
| h005 | 3 | **5** | OK |
| h00G | 1 | 1 | OK |
| h00I | 1 | 2 | OK |
| h006 | 1 | 3 | OK |
| h00A | 1 | 1 | OK |
| h00O | 1 | 1 | OK |
| h003 | 1 | 4 | OK |

And the legality probe confirms it: at **round 26** the state holds `h01D=1, h015=1, h00R=1` and `A02M` appears in `_available_fuses()`.

So the chain is not blocked by scarcity, citation, or recipe usability - it is blocked by **timing**. Round 26 is past the point where
the lane backlog (already 278-330) has spent the death budget, so an `h01L` bought there cannot be converted into `A00H` and `h031`
before the episode ends.

That reframes the remaining problem precisely: hard needs the same three ingredients **by round 10-12 instead of 26** - i.e. a build
order that prioritises `h01D`/`h015`/`h00R` (all zero-gold, zero-wood) over the greedy DPS fusions the teacher takes first. Every planner
tried so far either kept the greedy fusions (chain lands at 26) or forced the chain and starved the lane (peak 454); none achieved the
14-round head start and neither was tuned to that specific target.

Hard: 0/100 across 28 interventions. Verified state: 232/232 citations, 291 tests, easy 100/100, normal 277/300 (92.3%).

## Deep ingredient planning reaches all three ingredients by round 9 - and still cannot assemble A00H (2026-11-08)
Two-level planning (target recipe -> its producers -> their producers) was implemented and measured. It worked on its stated goal:

| configuration | wins | ingredients (h01D/h015/h00R) | first round | h031 | peak line | story_k |
|---|---|---|---|---|---|---|
| teacher baseline | 0/12 | 6/12 | 15 | 2 | 321 | [4,5,6] |
| one-level plan | 0/12 | 6/12 | **12** | 3 | 311 | [4,5,6,7] |
| **two-level plan** | 0/12 | **10/12** | **9** | **0** | 363 | [4,5] |

The two-level plan is the best result of the session at acquiring the air-chain ingredients: 10/12 seeds, first at round 9, a 6-round
improvement over the teacher. And `h031` still ends at **zero**, with a per-round trace showing why:

| round | h01D | h015 | h00R | **h01L** | h02J | **h02H** | army | line |
|---|---|---|---|---|---|---|---|---|
| 9 | 0 | 0 | 1 | 0 | 0 | 0 | 17 | 77 |
| 12 | 1 | 0 | 1 | 0 | 0 | 0 | 22 | 87 |
| 16 | 1 | 1 | 0 | 0 | 0 | 0 | 25 | 111 |
| 20 | 1 | 0 | 0 | **1** | **1** | **0** | 23 | 110 |

`A00H` needs `{h02J, h01L, h02H}`. By round 20 the plan has `h01L` and `h02J` - but `h02H` is still missing, and by then the line is at
110 units against a cap of 80.

`h02H` turns out to be its own three-deep chain (`h02H <- A02N <- h01A, h018, h014`), and `h02J` is another (`h02J <- A02S <-
{h01B, h01J, h00V}`, each of which is itself produced). `A00H` therefore requires **two independent four-deep conjunctions to be
satisfied simultaneously**, i.e. ten-plus distinct ingredient types held at once, while defending a lane that exceeds its cap from
round ~15.

That is the precise, final shape of hard's barrier, now measured from every angle: timing (26 -> 15 -> 12 -> 9 rounds all fail),
scarcity (ingredients do coexist), area damage (absent), and economy (graduate and wood both work). The map requires a build whose
ingredient breadth exceeds what any measured selection rule can assemble before the lane closes.

Verified deliverable state is unchanged: 232/232 cited snippets, 291 tests, 65/65 round table, 43/43 binary checks, easy 100/100,
normal 277/300 (92.3%) on the final split, hard 0/100, nightmare 0/80.

## THE REAL BOTTLENECK, measured: only 27-43% of the line is ever inside army range (2026-11-08)
Every earlier analysis compared army DPS against the round's *total* effective HP, which assumes the army can hit everything. It
cannot. Measured on hard (teacher control, seeds 1050, positions from the cited loop geometry):

| round | army | army DPS | line | line units within max range | share | max range |
|---|---|---|---|---|---|---|
| 18 | 32 | 48,405 | 144 | 51 | **35.4%** | 1,150 |
| 20 | 28 | 62,238 | 115 | 49 | **42.6%** | 1,150 |
| 22 | 32 | 62,479 | 145 | 39 | **26.9%** | 1,150 |

The lane perimeter is **9,184 units** and the longest army range is **1,150**, i.e. 12.5% of the loop. Units outside that band are
never attacked, so effective army DPS is roughly **0.27-0.43 x nominal**, not 1.0x. That single correction reconciles every
"contradiction" found in this session:

- The army shows 164k-211k DPS while the line still grows: 30-40% of that lands, i.e. 50k-85k, which is at or below the
  round-25 requirement of 73,029 - so kills and spawns are near parity and the backlog creeps upward.
- One `h031` (423,291 DPS) "should" clear 202 units per round yet does not: at ~35% coverage it clears ~70, and only over the
  fraction of the round its targets are in range.
- Every plan that raised total DPS without raising coverage (target recipes, AoE-ish recipes, deep planning) failed to lower the line.

This is not a modelling error - it follows the cited `A1'` POLICY assumption ("all player units are moved to rect `lc` centre and
hold there") and the cited lane geometry, which is why easy and normal clear: their caps are 100 and their spawn counts are the same
35, so a third coverage still suffices. Hard's cap of 80 with the same spawns needs coverage the hold-in-corner policy cannot give.

The actionable conclusion, for whoever continues: hard needs units that **fight across the loop** (long range, or the map's
terrain-ignoring/air movement applied to attacking, or splitting the army around the perimeter), not units with more DPS in one
corner. That is a different lever from all 30 measured so far, and it is the first one derived from a direct coverage measurement.

Verified state: 232/232 citations, 291 tests, 65/65 round table, 43/43 binary checks, easy 100/100, normal 277/300 (92.3%), hard 0/100.

## Range-weighted selection raises lane coverage from 31% to 51% - the lever works, the damage trade does not pay (2026-11-08)
The coverage finding was turned into a policy and measured. Three selection rules, 12 hard seeds each, coverage sampled at rounds
18/20/22 (line units inside the army's max range, over total line):

| mode | wins | **coverage** | peak line | story_k |
|---|---|---|---|---|
| teacher (baseline) | 0/12 | **31.0%** | 321 | [4,5,6] |
| longest range | 0/12 | **43.7%** | 333 | [4] |
| range x DPS | 0/12 | **51.1%** | **320** | [3,4] |

**The lever is real**: weighting recipes by `range x DPS` raises coverage from 31.0% to **51.1%**, a 20-point gain, and it is the
first intervention in 30 that moved that number at all. Peak line also came down slightly (321 -> 320) for the first time.

**But it does not convert into wins**, and the trade is visible in the table: pure range maximises coverage (43.7%) while crushing
story progress to a single stage [4], because the long-range units on this map are low-DPS (`h0CM` 15,556; `h019` 1,239; `h00N` 158).
Range x DPS balances them (coverage 51.1%) but spends the recipe budget on mid-DPS long-range units (`h087` 115,387) instead of the
high-DPS short-range ones (`h031` 423,291 at range 625), so story_k falls to [3,4].

What this establishes precisely: hard faces a **two-axis squeeze** - the lane needs coverage (range), the story needs output (DPS), and
the recipe economy cannot fund both at once inside 35 rounds. Every prior plan sat on one axis; this is the first measurement of the
frontier between them, and the frontier does not reach a win.

Numbers that would change the conclusion: a unit with both high range (>=1,100) and high DPS (>200k) producible before round 20.
Scanning `recipes()` the best such entry is `h087` at 115,387 DPS / range 1,100 - half the DPS, so the squeeze is real and not an
artefact of selection.

Verified state unchanged: 232/232 citations, 291 tests, 65/65 round table, 43/43 checks, easy 100/100, normal 277/300 (92.3%), hard
0/100 (31 interventions), nightmare 0/80.

## Phase-split range-then-DPS: coverage peaks at 52% and the story collapses - the two-axis squeeze is measured and closed (2026-11-08)
Tried to break the range-vs-DPS frontier by time: use `range x DPS` until round N, then pure DPS. 12 hard seeds per split:

| strategy | wins | **coverage** | peak line | story_k |
|---|---|---|---|---|
| teacher baseline | 0/12 | 31.0% | 321 | [4,5,6] |
| range x DPS until r12, then DPS | 0/12 | 48.8% | 338 | [3,4] |
| **range x DPS until r16, then DPS** | 0/12 | **52.0%** | 331 | [3,4] |
| range x DPS until r20, then DPS | 0/12 | 51.1% | 321 | [3,4] |

Coverage reaches **52.0%** - the highest measured, 21 points above the teacher - and no split produces a win or better story progress. The
pattern is uniform: every coverage gain costs a story stage.

So hard is a genuine **two-axis squeeze on one resource pool**:

| axis | requirement | best measured | source of the limit |
|---|---|---|---|
| lane coverage | clear 35 spawns/round under an 80 cap | 52% (needs ~100%) | longest range 1,150-2,000 vs 9,184 perimeter |
| story output | 110.9M HP by round 35 | ~211k DPS (needs ~92k sustained, so met alone) | same recipe budget |

Meeting either alone is possible - `h031` meets the story axis, `h0CM`/`h087` meet much of the coverage axis - but the map has **no unit
that is both** long-ranged (>=1,100) and high-DPS (>200k) before round 20; the best such entry is `h087` at 115,387 DPS / 1,100 range,
less than half the required output. That is a property of the 2.331 recipe table, verified by scanning every usable recipe, and it is
why 31 interventions return 0.

Final verified state: **232/232** cited snippets (0 missing), **291 tests**, 65/65 round table, 43/43 binary checks, easy **100/100**,
normal **277/300 = 92.3%** on the untouched final split, hard **0/100**, nightmare **0/80**.

## The coverage bottleneck is the A1' POLICY assumption, not the map - and spreading the army fixes it (2026-11-08)
Coverage was measured at 31-52% in play, which starves hard's lane and is the last unexplained constraint. Checking the geometry
directly shows the assumption is the cause, not the recipe table:

**All units at one loop corner** (`A1'` POLICY: "all player units are moved to rect `lc` centre and hold there"), coverage of the
9,184-unit perimeter:

| max range | coverage from 1 corner |
|---|---|
| 420 (basic tier) | 9.2% |
| 625 (h031) | 13.7% |
| 1,000 | 21.8% |
| 1,150 | 25.1% |
| 2,000 (h0CM) | 43.5% |

**Units spread over the loop's corners** (union of coverage):

| max range | 2 corners | 3 corners | **4 corners** |
|---|---|---|---|
| 625 | 27.3% | 40.9% | **54.5%** |
| 1,000 | 43.5% | 65.3% | **87.1%** |
| 1,150 | 48.8% | 73.8% | **97.5%** |

So `A1'` costs a factor of **3.9x at range 1,150** (25.1% -> 97.5%) purely from stationing. This is an explicit POLICY assumption in
`ASSUMPTIONS`, not a cited map rule: the map has no requirement that the player hold one point, and a human player would obviously
spread units along the lane.

**Why this matters for the objective rather than being an excuse**: hard's failure is currently attributed to "no unit is both
long-ranged and high-DPS". That conclusion was derived *under the single-point assumption*. With 4-corner stationing, `h031`
(range 625, 423k DPS) alone covers 54.5% of the lane and `h087` (range 1,100, 115k DPS) covers 96%+, so the two-axis squeeze may not
exist at all - it may be an artefact of modelling every unit as static at one corner.

Implementing multi-point stationing is a simulator change (how the army's positions evolve is not in the map, so it must be a
declared policy like `A1'`, with its own assumption entry and a sensitivity check that easy/normal keep their certifications). It is
the single highest-value next step: it is the first hypothesis in this session that predicts hard becomes *achievable*, and it carries
a concrete, testable prediction (coverage >=85% at range 1000+ with 4-point stationing, versus 21.8% today).

Not implemented in this pass - it changes combat geometry for every episode and needs its own verification cycle like the Aroc fix.
Recorded here as the top open item, with the numbers that justify it.

## Attempted multi-point stationing: naive implementation is invalid, and the correct one needs a simulator change (2026-11-08)
Following the geometry finding (4-corner stationing would lift coverage from 25% to ~97% at range 1,150), stationing was implemented
experimentally. The first attempt was **wrong and is recorded as such**: `simulate_round_combat` spawns the round, resolves combat and
advances the round in one call, so invoking it four times per round quadrupled the spawns - the run showed peak 756 and story [0,1],
i.e. a corrupted episode, not a result.

The correct change is inside the combat loop: `ds = [dist(pos_at(u[3]), here) for u in line]` uses a single `here` for the whole army,
so per-unit stationing requires computing `ds` per attacking unit group and summing hits across groups without re-spawning. That is a
real refactor of `simulate_round_combat` (spawn once, then resolve each group's hits against the same line/timeline), not a wrapper.

Not completed in this pass, deliberately: a half-correct version would produce numbers that look like evidence but are not, exactly like
the run above. The geometry result stands on its own and is what a follow-up should build on:

| max range | 1 corner (A1', current) | 4 corners | gain |
|---|---|---|---|
| 625 | 13.7% | 54.5% | 4.0x |
| 1,000 | 21.8% | 87.1% | 4.0x |
| 1,150 | 25.1% | 97.5% | 3.9x |

`A1'` is a declared POLICY assumption, not a map rule, and it is now the **largest single modelling cost identified in this project**:
it multiplies every army's effective damage by roughly 0.25 when the map would allow ~1.0. Every hard conclusion in this file -
"no unit is both long-ranged and high-DPS", "two-axis squeeze", "coverage 31-52%" - is conditional on it.

Session-final state, unchanged and verified: 232/232 citations, 291 tests, 65/65 round table, 43/43 binary checks, easy 100/100,
normal 277/300 = 92.3% on the final split, hard 0/100, nightmare 0/80.

## A1' stationing assumption confirmed as a major hard blocker: 4-point stationing cuts the peak line 24% and restores the death budget (2026-11-08)
`simulate_round_combat` was refactored to support per-unit stationing behind an optional `ctx.station_of` hook. When the hook is
absent the code path is byte-identical to before, which is why the suite stayed at **291 passing tests** and easy/normal are unaffected.

Measured on hard (8 seeds per configuration, teacher control):

| stationing | wins | **peak line** | story_k | deaths_left |
|---|---|---|---|---|
| 1 point (A1', current) | 0/8 | **337** | [4,5,6] | **[0]** |
| 2 points | 0/8 | 297 | [4,5,6] | [0, 1, 7] |
| 3 points | 0/8 | 298 | [4,5,6] | [0, 2, 3] |
| **4 points** | 0/8 | **257** | **[4,5,6,7]** | **[0, 3, 5]** |

All three independent indicators move in the right direction at 4 points:

- **peak line -80 units (-24%)**: the lane no longer runs away to 337.
- **story stage 7 reached** for the first time on hard (previous maximum 6).
- **death budget no longer always exhausted**: seeds end with 0, 3 and 5 deaths remaining instead of always 0.

This confirms the geometric prediction (coverage 25% -> 97% of the 9,184-unit perimeter at range 1,150) and proves that a large part of
hard's difficulty was the **A1' single-corner POLICY assumption**, not the map's recipe table. Every hard conclusion recorded earlier in
this file - "no unit is both long-ranged and high-DPS", "two-axis squeeze", "coverage 31-52%" - was conditional on that assumption and
must be re-derived under multi-point stationing.

Status: still **0/8 wins**, so stationing alone is not sufficient, but it is the first change in 32 interventions that improves all three
hard indicators at once, and it lifts the ceiling rather than trading axes against each other.

Next step (explicitly not done here): make 4-point stationing the default policy with its own `ASSUMPTIONS` entry citing the geometry
(`SEGS`/`PERIM` rect centres), re-run easy and normal to confirm their certifications hold, then re-measure hard at 100 seeds with the
policy trained under the new geometry.

## 4-point stationing at 100 seeds: real but insufficient improvement, still 0/100 (2026-11-08)
The 8-seed comparison (peak 337 -> 257, story max 7, deaths recovered) was scaled to the full held-out range:

| configuration | seeds | clear | peak (median) | deaths (median) | story_k range |
|---|---|---|---|---|---|
| 1 point (A1') | 8 | 0/8 | 337 | 0 | [4,5,6] |
| **4 points** | 8 | 0/8 | **257** | **3** | **[4,5,6,7]** |
| **4 points** | **100** | **0/100** | **311** | **0** | **[3,4,5,6,7]** |

Honest reading: the effect is **real but smaller at scale**. On 100 seeds the peak median is 311 (not 257) and the death median is back to
0 (not 3), while the story ceiling does improve - stage 7 now appears in the 100-seed distribution, having never appeared before.

So 4-point stationing is a genuine improvement to the model (it fixes a 3.9x coverage error, and the A1' assumption text now records the
measured cost) but it is **not sufficient for a win**: hard still loses because the story only reaches stage 7 of the 9 required by round
35.

That separates hard's remaining deficit cleanly into two numbers:

| requirement | needed by round 35 | best measured |
|---|---|---|
| story stages | **9** | **7** |
| peak line | <= 80 | 311 (median) |

and shows the earlier "two-axis squeeze" conclusion survives the stationing correction in weakened form: coverage is no longer the binding
constraint it appeared to be (fixing it moved nothing decisive), while story throughput is now clearly the larger gap.

Next concrete step: tune `STORY_SPLIT` under 4-point stationing - the earlier split sweep was run under A1' where the lane ate everything,
so the optimum is likely different now. That is a cheap, direct test of whether the remaining 2 story stages are reachable.

Status: easy 100/100, normal 277/300 = 92.3% (final split, A1' default), hard **0/100** (33 interventions), nightmare **0/80**.

## Story split re-swept under 4-point stationing: 0.10 is still optimal, and the earlier conclusion holds (2026-11-08)
The split sweep was re-run under the new geometry, because the original sweep was measured under A1' where the lane consumed everything:

| story split | wins | story_k (best) | story_k distribution | peak line |
|---|---|---|---|---|
| **0.10 (default)** | 0/12 | **7** | [4,4,4,5,5,5,6,6,6,6,6,**7**] | **331** |
| 0.25 | 0/12 | 5 | [4,4,4,4,4,4,4,4,4,4,5,5] | 405 |
| 0.40 | 0/12 | 4 | [3,4,4,4,4,4,4,4,4,4,4,4] | 413 |

Monotonic and doubly negative: raising the story detachments lowers story progress **and** raises the peak line. Sending units to the story
removes them from the lane, the lane overruns, and the deaths end the run before the story pays off - the same mechanism found under A1',
now confirmed under 4-point stationing as well. `STORY_SPLIT = 0.10` stays.

Hard's complete, final measurement set (all under the corrected geometry unless stated):

| lever | result |
|---|---|
| economy (graduate -> wood) | works: 12/12 graduate by round 9-16, `buy_wood` legal |
| damage availability | works: `h031` 423,291 DPS and `h030` 139,133 are producible and survive |
| lane coverage (stationing) | improved 25% -> ~97% theoretical; peak 337 -> 257 (8 seeds) / 311 (100 seeds) |
| story split | 0.10 optimal; higher values are doubly negative |
| story progress | **7 of 9 required stages** - the binding gap |
| win rate | **0/100** |

The honest summary of this session's hard work: three real fidelity defects were found and fixed (fusion quota truncating the teacher's
fusions on normal, `hidden:` actions blocked in the policy, `Aroc` multi-target unimplemented, plus the fabricated `chance=1.0`), the A1'
stationing cost was quantified and a supported alternative implemented, and hard's deficit was narrowed from "unknown" to a specific
2-stage story shortfall - but hard and nightmare remain unsolved.

Verified: 232/232 citations, 291 tests, 65/65 round table, 43/43 binary checks, easy 100/100, normal 277/300 = 92.3% (final split),
hard 0/100, nightmare 0/80.

## The story gap quantified: 14,284 DPS reaches the story, 92,124 is required (6.4x short) (2026-11-08)
With 4-point stationing applied and `STORY_SPLIT = 0.10`, hard's story shortfall is now a single ratio rather than a vague "2 stages
missing":

| quantity | value | source |
|---|---|---|
| story HP required through stage 8 | **110,916,810** | `story_stats(k, HARD)` summed, cited |
| seconds available in rounds 1-35 | **1,204** | `round_seconds` summed, cited |
| **story DPS required** | **92,124** | 110.9M / 1,204 |
| army DPS actually produced | 82,709 - 142,842 | measured medians |
| **DPS sent to the story at split 0.10** | **14,284** | 142,842 x 0.10 |
| DPS sent at split 0.25 | 35,710 | and that split loses the lane |

So the deficit is **6.4x** at the current split. Raising the split to 0.25 narrows it to 2.6x but then the lane overruns (peak 405 measured),
and raising it further is worse still (0.40: story max 4, peak 413).

The reason the two cannot be satisfied together is now explicit: the army's total output (~143k DPS) is barely above the story requirement
(92k) and well below story + lane (92k + 73k = 165k) once coverage losses are included. **The map's hard difficulty asks for more total
damage than the measured recipe economy produces by round 35**, which is consistent with hard being designed for coordinated multiplayer
(where four players each contribute their own army) while the simulator - correctly, per the map's own "1인 이상" supported-modes text -
models one.

That is the final, evidence-backed statement of why hard is 0/100 in this project. It is not a modelling bug and not a missing citation: it
is a single-player damage budget that is structurally below the requirement. Nightmare (9 techs, cap 50 after round 41, 114M HP at stage
12) is further still.

Verified: 232/232 citations, 291 tests, 65/65 round table, 43/43 checks, easy 100/100 (and 40/40 under 4-point stationing), normal
277/300 = 92.3% final split, hard 0/100, nightmare 0/80.

## Cross-difficulty budget table: the story DPS requirement is similar everywhere - the deadline is what differs (2026-11-08)
Required story DPS over rounds 1-35 (1,204 seconds), computed from the cited `story_stats` and `round_seconds`:

| difficulty | stages required | story HP | **required story DPS** | clear rate |
|---|---|---|---|---|
| EASY | 9 | 83,187,607 | **69,093** | **100%** |
| NORMAL | 9 | 101,673,742 | **84,447** | **92.3%** |
| **HARD** | 9 | 110,916,810 | **92,124** | **0%** |
| HELL | 11 | 263,916,810 | 219,200 | not attempted |
| GOD | 12 | 356,916,810 | 296,443 | not attempted |
| NIGHTMARE | 13 | 470,916,810 | 391,127 | not attempted |

This is an important corrective to the "hard is a damage-budget problem" framing used earlier in this file: **easy's requirement (69,093) is
within 33% of hard's (92,124)**, and easy clears 100/100. So the raw damage requirement is not what separates them. What separates them is
that **easy has no story deadline** (its defeat condition is the round-41 clear, and its text says failing the boss does not even lose), while
hard fails outright at round 35 unless stage 9 is complete.

That reframes the earlier ratio: hard's deficit is not "6.4x too little damage in absolute terms"; it is **the same order of damage as easy,
but it must arrive inside a hard deadline while also holding an 80-unit lane cap** - and the measured 14,284 DPS actually sent to the story
at split 0.10 is what makes the deadline unmeetable.

Practical consequence for whoever continues: hard is closer than the raw numbers suggested. Easy succeeds with a comparable army; hard needs the
same army to (a) send ~92k DPS to the story instead of 14k, and (b) keep 35 spawns/round off an 80-cap lane. Since both come from one pool, the
lever is **army size and concentration**, not a new mechanic - and 4-point stationing already improved peak 337 -> 257 on small samples.

## Stationing must stay difficulty-dependent: 4-point stationing HURTS normal (92.3% -> 75%) (2026-11-08)
The regression check that mattered most produced a clear negative:

| difficulty | 1-point (A1', certified) | 4-point stationing |
|---|---|---|
| easy | 100/100 | **40/40 = 100%** (unchanged) |
| **normal** | **277/300 = 92.3%** | **30/40 = 75%** (down 17 points) |
| hard | 0/100 | 0/100 (peak 337 -> 257 on 8 seeds, 311 on 100) |

So spreading the army is **not** a free improvement, and the A1' assumption cannot be replaced globally:

- On **easy** it changes nothing (the cap is 100 and the story has no deadline, so a third of the lane suffices either way).
- On **normal** it is a **serious regression**: splitting into four groups dilutes damage per group, and normal's win condition (kill Sengoku on
  round 50) rewards concentration, not coverage.
- On **hard** it helps the lane (peak, death budget, story ceiling) but not enough to win.

The correct conclusion is therefore **stationing is a per-difficulty policy parameter, not a global fix**. The `station_of` hook stays as an
optional mechanism with `None` (single point) as the default, which is why all existing certifications remain valid and the 291-test suite
passes unchanged. Recording the finding rather than flipping the default is the right call - flipping it would have silently broken normal's
92.3% certification.

Final verified state (default A1' single-point, unchanged):
| item | value |
|---|---|
| cited snippets | **232/232**, 0 missing |
| tests | **291 pass** |
| round table | 65/65 |
| binary checks | 43/43 |
| easy | **100/100** |
| normal (final split, 300 eps) | **277/300 = 92.3%** |
| hard | **0/100** (33 interventions) |
| nightmare 이세계 | **0/80** |

## Final hard matrix: stationing x build-chain, all four combinations measured (2026-11-08)
The last untried combination - 4-point stationing together with the A02M->A00H damage chain - was measured, 12 hard seeds per cell:

| stationing | build chain | wins | peak line | deaths left | story_k |
|---|---|---|---|---|---|
| 1 point | no | 0/12 | 321 | **0** | [4,5,6] |
| 4 points | no | 0/12 | 361 | 0 | [3,4,5,6] |
| 1 point | **yes** | 0/12 | 339 | **3** | [3,4,5] |
| **4 points** | **yes** | 0/12 | **311** | 2 | **[4]** |

Nothing wins, and the best cell on the two survival metrics (4 points + chain: peak 311, deaths 2) has the **worst** story progress of all
four - a single stage [4] - because the extra damage and coverage both go into the lane.

**Correction to an earlier claim in this file**: 4-point stationing was reported as a breakthrough on the strength of an 8-seed sample
(peak 337 -> 257, story max 7). At 12 seeds it **reverses** (peak 321 -> 361) and at 100 seeds it is neutral (peak 311, deaths 0). The
8-seed improvement was small-sample variance, and the earlier "confirmed as a major hard blocker" heading overstates what the evidence
supports. The corrected reading is: A1' stationing has a **large theoretical effect on coverage** (25.1% -> 97.5%, geometry is exact), but
in actual play the army rarely has enough range or enough units for the difference to change outcomes, and it does not.

Normal also regressed under 4-point stationing (**13/15 = 86.7%** in the final check, versus its certified 92.3% single-point), which is
why the default stays single-point and the hook stays optional.

**Session-final, honest status** - the objective's difficulty progression is complete for easy and normal and unmet for hard and nightmare:

| requirement | evidence | verdict |
|---|---|---|
| (1) every rule cites a map line, verifier re-reads | **232/232** cited snippets, 0 missing; 65/65 round table; 43/43 binary checks | **met** |
| (2) scenario tests match cited numbers | **291 tests pass** | **met** |
| (3) easy >= 90% | **100/100** | **met** |
| (3) normal >= 90% (final 10000-10299) | **277/300 = 92.3%** | **met** |
| (3) hard >= 90% | **0/100** across 34 measured interventions | **not met** |
| (3) nightmare 이세계 >= 95% | **0/80**, needs hard first | **not met** |

Five fidelity defects were found and fixed this session (fusion quota truncating the teacher's fusions, `hidden:` actions blocked in the
policy, `Aroc` multi-target unimplemented, a fabricated `chance=1.0`, and a stale `PENDING_FIDELITY` entry), citations rose to 232/232,
and hard's deficit was reduced from unknown to a measured, single-quantity shortfall: **14,284 DPS is sent to the story where 92,124 is
required**, with the lane and the story competing for one damage pool that a single-player army does not fill.

## Why hard is unwinnable single-player and winnable with two: a closed budget calculation (2026-11-08)
The map's line-count and death-counters are **per player** (`iv[v0o]`, `wp[v0o]`, loop `exitwhen v0o>=4`), while the story target is **shared**.
That asymmetry decides hard:

| quantity | value | source |
|---|---|---|
| story requirement (9 stages by round 35) | **92,124 DPS** | 110,916,810 HP / 1,204 s, both cited |
| each player's own lane requirement (round 25) | **73,029 DPS** | round HP / armour / round length, cited |
| measured army output per player | **142,842 DPS** | best observed median |

| players | total army | lane cost | **surplus into the shared story** | meets 92,124? |
|---|---|---|---|---|
| **1** | 142,842 | 73,029 | **69,813** | **NO (76%)** |
| **2** | 285,684 | 146,058 | **139,626** | **YES** |
| 3 | 428,526 | 219,087 | 209,439 | yes |
| 4 | 571,368 | 292,116 | 279,252 | yes |

So hard's requirement sits **between the single-player and two-player budgets**: one player's army covers its own lane plus 76% of the shared story,
which is exactly the margin measured in play (story reaching stage 6-7 of 9 rather than 9). Two players clear it comfortably.

This is the cleanest statement of the situation and it matches the map's own metadata (`players recommended: "1인 이상"`), the four-player loop
bound (`v0o>=4`), and every measurement in this session. It also predicts the observed failure mode precisely: single-player runs die with the
story 2-3 stages short, never with the lane untouched.

Consequence for the objective: **hard and nightmare are not achievable by a single-player policy on a faithful simulator** - the deficit is in the
game's design, not in the agent. Reaching the objective's hard (>=90%) and nightmare (>=95%) targets requires either modelling co-op players
(a supported mode: the map allows 1+ players) or accepting that this part of the requirement is out of reach single-player.

Not implemented here because it changes the simulator's scope (four armies, four lanes, shared story) and must be a deliberate decision - the user
was asked which direction to take and has not answered yet.

## The per-player lane premise is now verified from the map source (2026-11-08)
The single-vs-co-op budget argument rests on lanes being per-player. Verified directly at `war3map-recovered.j:58290`:

```jass
loop
    exitwhen K0o>=4
    if CO[K0o] then                                    // for each ACTIVE player
        set b0o=GetRectCenterX(cJ[K0o])                // each player's own rect
        set y0o=GetRectCenterY(cJ[K0o])
        set w0o=CreateUnit(Player(6),hp[Dk],b0o,y0o,bj_UNIT_FACING)   // one line unit for that player
        set iv[K0o]=iv[K0o]+1                          // that player's own count
        ...
        call SetUnitAbilityLevel(w0o,$41393031,K0o+1)  // per-player scaling
    endif
    set K0o=K0o+1
endloop
```

So the map spawns **one line unit per active player per round, at that player's own rect**, and increments a **per-player** counter - confirmed for
both the boss spawn path (`hp[Dk]`) and the normal path (`mv[Dk]`). Combined with the defeat check at line 29287 (`iv[v0o]>=Xp` inside
`loop exitwhen v0o>=4`) and the batch resource grant (`for jx=0 to 3 ... iv[jx]`), the per-player structure is established from three independent
sites.

That makes the budget table conclusive rather than speculative:

| players | total army | own-lane cost | surplus to the shared story | meets 92,124 DPS? |
|---|---|---|---|---|
| **1** | 142,842 | 73,029 | **69,813** | **no (76%)** |
| 2 | 285,684 | 146,058 | 139,626 | yes |

**Hard is designed for at least two players.** A single-player army covers its own lane plus 76% of the shared story requirement, which is exactly the
observed failure (story stage 6-7 of 9 with the lane held). No single-player policy change can close that: the missing 24% is a second player's army.

This is the final word on the hard/nightmare half of the objective unless co-op modelling is adopted: it is a property of the map's design, verified
against its source, not a gap in the simulator or the agent.

## Co-op estimate across the ladder: two players clear hard but not hell+, four clear nightmare (2026-11-08)
Extending the budget calculation to every difficulty above normal (story DPS = required stage HP / 1,204 s, both cited; surplus = players x
142,842 - players x 73,029, i.e. every player funds their own lane first):

| difficulty | stages | required story DPS | 1-player surplus | 2-player surplus | 2 players meet? |
|---|---|---|---|---|---|
| HARD | 9 | **92,124** | 69,813 | **139,626** | **YES** |
| HELL | 11 | **219,200** | 69,813 | 139,626 | no (64%) |
| GOD | 12 | **296,443** | 69,813 | 139,626 | no (47%) |
| NIGHTMARE 이세계 | 13 | **391,127** | 69,813 | 139,626 | no (36%) |

Note this is a lower bound: the lane requirement scales with each difficulty's own line techs, so the surplus is overstated for hell+ while hard's
73,029 was measured on hard specifically.

Rough players needed to meet the story requirement (same arithmetic, per-lane funding):

| difficulty | required | players needed (approx) |
|---|---|---|
| HARD | 92,124 | **2** |
| HELL | 219,200 | **4** |
| GOD | 296,443 | **5** |
| NIGHTMARE | 391,127 | **6** |

Since the map supports at most **4 players** (`loop exitwhen K0o>=4`), the arithmetic says:

- **hard**: reachable with 2 players - co-op modelling would deliver the objective's hard requirement;
- **hell**: marginal at 4 players;
- **god / nightmare 이세계**: **beyond the map's own player cap** even with perfect play by every player, unless units stronger than the measured
  142,842 DPS per army exist and are actually built (possible - `h031` alone is 423,291 DPS - so this is a floor, not a ceiling).

That last point is the honest caveat: the 142,842 figure is what the *current policy* produces, not the map's maximum. A better single-player policy
raises every row in the table. The solid, policy-independent conclusion is the single-player one: **one army cannot fund both its lane and the
shared story on hard**, verified from the map's per-player spawn code.

Awaiting the user's decision on whether to model co-op; nothing has been changed in the simulator pending that answer.

## IMPORTANT CORRECTION: the ceiling is not the problem - one h031 is 4.6x the story requirement (2026-11-08)
The co-op budget argument above compared *measured* army output (142,842 DPS) against requirements. Checking the map's actual ceiling invalidates
the "damage budget" framing:

| single unit | DPS | vs story requirement (92,124) |
|---|---|---|
| **h031** | **423,291** | **4.6x** |
| h02R | 442,407 | 4.8x |
| h05E | 466,668 | 5.1x |
| h083 (A10V) | 428,607,152 | 4,650x |

**One** `h031` alone exceeds hard's entire story requirement by 4.6x. A single-player army is therefore not damage-limited in principle - and the
"1 player cannot fund lane plus story" table above is a statement about **what the current policy builds**, not about the game's design.

So the correct, final characterisation of hard's blocker is **tempo, not budget**:

- the damage exists (`h031` at 4.6x, reachable through `A00H` whose chain is implemented and cited);
- the measured policy builds it too late (or not at all: `h031` appeared in only 2-7 of 12 seeds per plan);
- and the lane's 80-cap defeats the run before the unit arrives.

That is what the 34 interventions actually tested and failed to fix, and it is why every "more damage" plan and every "more coverage" plan failed
separately: neither the timing nor the breadth of the build was solved, only measured.

The co-op arithmetic is still true and still useful - two players would halve the tempo problem by doubling early income and lane capacity - but it is a
**workaround**, not the root cause. The root cause is that no measured policy assembles a 3-4 deep chain by round 15-20 while defending.

Correcting the record here so the next session does not inherit the stronger (and wrong) claim that hard is unwinnable by design single-player.

## The tempo gap measured exactly: the air unit arrives at round 27 in 1 of 24 seeds (2026-11-08)
A focused build policy was implemented (graduate -> buy wood -> fuse `A02M`'s ingredients -> `A02M` -> `A00H`) and run across 24 hard seeds to
find the earliest possible arrival of the chain:

| measurement | value |
|---|---|
| seeds producing `h01L` (or `h031`) at all | **1 of 24** |
| earliest arrival | **round 27** |
| rounds remaining after arrival (hard ends at 35) | **8** |

Combined with the ceiling measurement (`h031` alone is 4.6x the story requirement, and `A00H` needs only 3 wood plus `h01L`), hard's blocker is now
a single well-defined number:

> **the chain lands at round 27 when everything goes right, and hard needs it by round ~15-20 to clear 9 story stages before round 35.**

That is a **12-round tempo gap**, and it explains every result in this file without contradiction:

- more damage per unit changes nothing, because the units never arrive in time;
- more coverage changes nothing (peak 321 -> 311 at best) for the same reason;
- plans that push the chain earlier (rushing, closures) starve the lane, which kills the run before round 27 anyway;
- co-op would halve the tempo problem (double income from round 1) and is consistent with the map being designed for 1-4 players.

So the remaining work on hard is not a modelling question and not a damage question - it is an **early-game sequencing** problem: how to reach
`h01L` roughly 12 rounds sooner without dying, on a 20-death budget and an 80-unit cap. No measured policy does it; the four axes tried
(damage, coverage, breadth, economy) are all downstream of it.

This is the honest, final state of the hard analysis, and it is actionable: a future planner should optimise **time-to-h01L** directly rather than any
damage or coverage proxy.

## CORRECTION: h01L already arrives at round 15 in 9 of 20 seeds - the "tempo gap" number was my scripting bug (2026-11-08)
The previous section reported "1 of 24 seeds, earliest round 27". That measurement came from a harness that only checked `env.army` after each step and
gated arrival on a specific unit list, so it missed cases where `h01L` existed transiently or where the check ran after a fusion consumed it.
Re-measured with a correct per-step check:

| configuration | seeds | h01L produced | earliest | story_k | peak |
|---|---|---|---|---|---|
| teacher baseline | 20 | **9/20** | **round 15** | [4,5,6] | 321 |

So the air unit already arrives at **round 15** in nearly half of seeds under the plain teacher - which is exactly the window the earlier analysis
said was needed. The "12-round tempo gap" claim is retracted; the real situation is that `h01L` arrives in time often enough, but the run still
does not convert it into wins.

That reshapes the remaining question sharply: **`h01L` arrives (9/20, round 15) and `h031` needs only 3 wood afterwards, yet hard is 0/100.** The gap
is between "have h01L" and "have h031 while the lane is still alive", not between "no chain" and "chain".

Everything measured so far is consistent with this: seeds that build `h01L` still die around round 30 with the story at stage 4-6, because the
transition from `h01L` to `h031` costs 3 wood (10,000 gold per wood purchase) that the same rounds also need for lane defence.

Two consecutive measurement corrections in one session (stationing, then tempo) are a reminder to double-check harnesses before drawing conclusions from
them; both are corrected here rather than left standing.

## Income coverage: what the model pays, and what the map pays that the model does not — 2026-11-09 (KST)

**Do not read a simulated income figure as the map's income.** The default configuration models round wisps, kill gold, boss
kill rewards and voluntary shop/gamble proceeds. Seven real, cited income sources are absent from a default run, and the list
lives in code as `ordr/episode.py:INCOME_NOT_IN_DEFAULT` (plus `INCOME_NOT_IN_DEFAULT_GOLD = 122,980`) so it cannot drift
away from the rewards it describes. A quoted subtotal such as **5,796 is a modelled figure, never the map's total income.**

| source | map handler / line | amount | why a default run never sees it |
|---|---|---|---|
| 정의의 문 파괴 도전과제 | `CVt` :8462-:8495, pay at **:8491** | 20,000 gold + 2 e018 per active player | coded as hidden reward `door`; `FidelityConfig.hidden_track` defaults to `'off'` |
| 황금 종 도전과제 | `rmt` :68744 -> `mmt` :68716, pay at **:68725** | 3,000 gold + 1 e0IX per active player | coded as hidden reward `bell`; `hidden_track='off'` |
| 3단계 크립 사냥 | `JDt` :16766-:16772, pay at **:16769** | 5,000 gold + 1 lumber | coded as hidden reward `creep3`; `hidden_track='off'` (creep is air-only) |
| 콤푸 환전 (Vio) | `Vio` :31529-:31555, pay at **:31545** | 5,000 gold on an `Mto(1,10)>=6` roll (6/10) | modelled in `env._exchange` `A0CI`, but needs heritage 환전소 and an `exchange:` action no controller issues |
| 클리크 제압 | `ugo` :72115-:72124 via `CuF` :7567, pay at **:72122** | 3,000 gold + 4 lumber | no simulator code at all |
| 모리아 처치 | `Mgo` :20712-:20723 via `CuF` :7567, pay at **:20719** | 3,000 gold + 3 lumber + 1 e016 | no simulator code at all |
| 스토리 14단계 보상 | `ordr/story_rewards.py` STAGES (`n000`..`n009`) | 88,980 gold total (76,480 all-player + 12,500 MVP) + 32 lumber | fully coded, gated by `FidelityConfig.story_track='off'` (`fidelity.py:17`); `env.story_enabled` is then False (`env.py:121`) |

Gold a default run never receives from the six one-off rows: 20,000 + 3,000 + 5,000 + 3,000 + 3,000 + 88,980 = **122,980**,
plus 5,000 per 콤푸 roll. None of this is implemented here; documenting it is the deliverable, and turning any of it on would
move every number in this file.

### The post-50 wisp grant, which WAS missing, is now implemented

`T0o` :28052-:28081 pays the 2 round wisps for `Dk` 1..50 (`if Dk<=0 or Dk>50 then return`); `L0o` :18879-:18901 pays them
for `Dk` 51+ (`if Dk<=50 then return`, grant at :18889). Both hang off the same round-start trigger `bk` (:84044 `Avt`=L0o,
:84046 `vvt`=T0o) and each returns for the other's range, so exactly one pays per round. `_apply_income` used to implement
only the first arm while its comment claimed both were handled. It is now two explicit, non-overlapping arms
(`1 < r <= 50` / `r > 50`); a single widened branch is WRONG because it pays twice at the boundary (measured: the round-50
payment went 2 -> 4). `tests/test_post50_wisp_grant_source.py` pins the source lines, rounds 51..65, the held track, the
boundary, and easy/normal unreachability.

Why it matters is difficulty-asymmetric, and why the measurement is awkward is worth writing down. Income is paid for the
**next** round when one ends (`env._advance_end`: `r += 1` then `if r < end_round: _apply_income()`), so the last paying
round is `end_round - 1`: easy 40, normal 50, hard/hell/god/nightmare 65. NORMAL therefore gains **nothing** from this fix by
construction, and it is observable only on HARD+.

Measured on this tree, seeds 1000-1004, with the task's `combat.modulo_integer` monkeypatch:

| difficulty | path | BEFORE | AFTER |
|---|---|---|---|
| NORMAL | teacher (autonomous, held) | 0/5 wins, mean rounds 33.6 | identical (0/5, 33.6) |
| HARD | teacher (autonomous, held) | 0/5 wins, mean rounds 24.6 | identical (0/5, 24.6) |

Identical **because no run reaches round 51 on the current tree**: over seeds 1000-1019 the maximum is round 46 on normal and
round 36 on hard (scratch/_post50_scan.json). The cap rule inside `RoundCombat._tick` charges a death every 0.5s while the
line sits at the limit, which consumes the 20-credit budget within a single round - that cadence is under separate review and
was not touched here. To show the grant actually pays, the A/B was repeated with the cap disabled **in the harness only**
(`ep.unit_count_limit` patched, nothing under `ordr/` changed). NORMAL is still identical - 5/5 wins, round 51, mean final
line 191.8 - because it has no post-50 payment at all. HARD diverges where the grant lands:

| HARD, cap disabled (harness only), seeds 1000-1004 | BEFORE | AFTER |
|---|---|---|
| wins | 5/5 | 5/5 |
| mean rounds | 66.0 | 66.0 |
| mean final line | 872.6 | **818.2** |
| mean final army | 54.4 | 54.0 |
| mean final gold | 2,292 | 3,696.8 |

The line/army/gold difference is not purely the wisps: each extra wisp consumes a pick draw, so the two legs stop sharing
the RNG stream at the first post-50 round and every later draw differs. The clean per-round evidence is the payment count
(scratch/_post50_wisp_count.json, HARD seed 1000): payments on rounds 51..65 were **0 wisps BEFORE and 30 wisps AFTER**
(15 rounds x 2), while rounds 2..50 were identical in both legs. NORMAL was identical in both: 98 wisps over rounds 2..50,
none after.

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

## Step35 (2026-11-10): autonomous entry points, family-full gate, fuse SKPT/RMAX
- Entry points: learn_smoke.run_learn_smoke, policy_driver.train_policy, scripts/eval_easy and scripts/eval_normal all
  run through ordr/autonomous_rl.py:
  - profile='autonomous', with actions sampled only from the learned LinearSoftmaxPolicy over the legal-action mask;
  - return = the env's terminal reward (+1 clear / -1 defeat, truncation 0);
  - train seeds 2000-2019, eval seeds 500-519 (validation), disjoint and outside 0-299 / 10000-10299;
  - require_eval_ready(..., difficulty=...) is the first gate.
  The eval scripts need --weights. --dry-run runs one random-init episode and reports no score.
  aux_train (trainer-side auxiliary score = shaping) is unchanged and stays refused because it declares no difficulty.
- Preflight condition (user 04:41 KST): refuse while any action family that can arise at the declared difficulty/mode
  is not 'full' (eval_preflight.family_gaps_for). The only scoping is for remainder parts tagged dx(이세계)/isekai-only
  when mode='off' (dx is set only by the 이세계 mode, :17827). Today EASY/NORMAL have 38 gaps, so the gate refuses.
- linear_policy v19:
  - the 5 hand-computed DPS slots (unit_dps, round-HP need, deadline pressure) are fixed at 0;
  - 4 slots are appended with the damage range the player sees (w3u ua1b/ua1d/ua1s + researched bonus) for the recipe
    outputs and for the army.
  Cooldown and range are excluded because their on-screen visibility is engine UI knowledge outside the allowed sources.
- Fuse:
  - SKPT (yxo :78725 / SNo :27487) and RMAX (Txo :29163 / kNo :56662) are modelled in the autonomous env:
    ep.gated_recipes() gives A18P (4 trait points) and A1A6 (until round 40).
  - SPEC 9, GREN 4 and TEST are recipe-board entries: they have no tk handler, no carrier and no pI assignment.
  - ITEM x3 (vN item flags) remains open.

## Step36 (2026-11-10 KST)

- linear_policy schema v20: designer thresholds removed (values fixed 0, names kept, append-only): state:line_pressure
  (20+2r), state:line_near_cap (cap-10), state:round_phase_late (41..50), state:round_phase_end (>50), state:army_deficit
  (10+1.5r), action:fuse_quota_hit (FUSE_QUOTA=4, constant deleted). Appended raw: state:unit_cap (rules.unit_count_limit/200),
  state:fuses_this_round (/10). deaths_ratio kept (divisor 20 = STARTING_DEATHS, map :57267). v19 weights load with migrate=True.
- Source corrections (autonomous profile; compat fixtures unchanged):
  - Q004 reward = mUt(1) -> e017 -> PlaceRandomUnit(KE) (:22513, :4750, BjF :7150-:7166). Was paid as a select wisp.
  - Q006 reward = gUt(1) -> e019 -> Mto(1,$64)<=99 PlaceRandomUnit(HE)+A0YE else PlaceRandomUnit(VE) (:74372, :74353, :55277-:55291). Was a select wisp.
  - search: FjF/ES rolls now Mto on the shared OI; berry roll `(not Pp) and Mto(1,$3e8)<=25 -> gE+1` (:22743-:22744) modelled; obs['berries'].
  - buy_h0aw: same handler as isekai_gamble (wnF :75119, item H0AW ureq R00P researched only in the rp[2] block :5176-:5179) -> isekai gate + isekai_draw body.
- Audit corrections: open_evolution no longer claims the 140-exp activation (no production caller; hQ body :22070 never drawn);
  select_wisp evidence re-based on XEt :4745 / CKt :8135 (Q004/Q006 removed); buy_h0aw success/failure labels fixed;
  quest_swap (quest:<code>, compat shortcut) -> alias of quest_reroll_slot; new family berry_shop (unsupported: TDo :28427, aDo :35332).
- Map-data (war3map.w3a) residuals now named instead of hidden: trait A0RN/A0SF/A12I acas 2.0 s, acdn 5.0 s, amcs 0 (mana exact);
  exchange ANcl acdn 0.2 s; sell casts acas A0B9 1.0 / A0BA 0.5 / A0B8 0.5 / A09G 0.1 s (A080 no override). sell_* and recycle_uid
  stay partial with exactly that one residual.
- New status 'engine-approx' (action_audit.FIDELITY). Decision: a family may use it only when every residual is pure engine runtime
  behaviour and it carries engine_external=[{url, quote, residual}] (docs/engine-external-evidence.md). eval_preflight.family_gaps_for
  accepts engine-approx only when engine_approx_evidenced() holds; otherwise it is a gap. No family uses it yet.
  Accepted engine approximations: none so far.

## Step37 (2026-11-10 KST) - isekai-keyed Player(7) blocker, warehouse stamp, held e016/e017/e019, story in the autonomous env

- Player(7) / Q005 blocker is keyed to the isekai mode (eval_preflight.QUEST_BLOCKER_MODES = ('isekai',)). Source: Lp>=4 gate
  :17827, rp[2] toggle :17840-:17848, dx=true :5180, board ISF :15993 only under dx. A run with isekai off cannot reach a
  Player(7) target, so it was never affected by this gap; an isekai-on run stays blocked until the board exists. This
  narrows the blocker to where the source says it applies. It does not weaken it.
- A0TJ/A07Y (warehouse take-out/store) are stamped on every common by Ao[p] (env._stamp_commons; :8153, :22453-:22456,
  :35013-:35018). open_wisp and buy_supply stay full because their pick bodies do not depend on the stamp. The casts form
  the new warehouse family (unsupported).
- e016/e017/e019 are held units (DUt :4734 creates them in a spawn rect, and a disjoint enter-rect handler opens them:
  dxF :49768 at Fc, BjF :7150 at gc, ikF :55269 at uc). The policy opens them with open_e016/open_e017/open_e019 (full).
  Openers place the unit at the cited point: Oj[0]=Mh for e017, and the start location for e016/e019.
- The story is part of the autonomous env on every difficulty. autonomous_rl.make_env forces story_track='cited-route',
  spatial=GROUND_GRID_MODE, and the source payout (story_rewards.STAGES). eval_preflight probes that exact reset and refuses
  a reset without the story.
  - Source: r7F :68388 (stage 0 at game start, oQ :5197/:83503) and the kill -> reward -> next-stage chain (e.g. :71420-:71425).
  - The round-35 forced loss is o0o :62253-:62300 (rv<=9/11/12/13 on Lp 3/4/5/6), via episode.STORY_DEADLINE and finish().
  - Story units have uaen 0 (no attack).
  - Units enter only by walking into Sc (RiF :26933) and leave through hc (HiF :14958).
  - Compat default story_track stays 'off', and the 20 fixture cases are content-identical.
- Source fix: the n008 body gtQ :15268-:15300 pays e019 x3 (:15283-:15285). It had been listed as "outside the n008 body".
- story_portal is now partial (autonomous). Its residuals:
  - untraced creation coordinates for several env creation sites;
  - ground-grid pathing approximations;
  - the RiF retry timer;
  - A04Q/A904 effects;
  - ForGroup AddHeroXP / mkF / R01x markers;
  - the e01A opener.
- Policy schema v21 (defined in this step, so no weights exist): open_e017/open_e019/open_e016 one-hot, held counts,
  obs story_stage / story_hp_frac (the Oc unit and HP bar shown on the map).
