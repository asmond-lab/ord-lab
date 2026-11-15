# FOUNDATION 2026-11-15 — ORD LAB baseline before the DeepSeek/OmO handoff

Truth source: `C:\Users\123\Documents\Warcraft III\Maps\Download\ORDR_S2_2.331[R].w3x` (unpack at
`../waves/ordr-2331-rules/unpack`) plus accepted engine-external evidence (`../docs/engine-external-evidence.md`).
Backups: every overwritten file is in `scratch/ordlab_backup_20261115/<path>`; SHA256/mtime before and after are in
`scratch/ordlab_backup_20261115/MANIFEST.tsv`. Nothing was deleted; one stale test was moved to
`scratch/archive_20261115/or-ordr-learn-tests/diag_common_need_counterfactual.rs`. No git writes.

## 1. Checkpoints and test counts (`cargo test --workspace`)

| CP | change | result | log |
|---|---|---|---|
| 1 | green baseline: archived the non-compiling `tests/diag_common_need_counterfactual.rs` | 700 passed / 0 failed / 65 ignored | `scratch/ordlab_backup_20261115/test_cp1.log` |
| 2-3 | audit catalog honesty + engine-residual reclassification (`crates/or-ordr-core/src/audit.rs`, `../docs/engine-external-evidence.md`, learn `curriculum.rs` gate tests) | 700 / 0 / 65 | `test_cp2.log`, `test_cp2b.log` |
| 4 | learning contract in code (learn `curriculum.rs`, `eval.rs`, `lib.rs`, `Cargo.toml`, `tests/eval_contract.rs`, new `tests/learning_contract.rs`; cli `main.rs`) | 714 / 0 / 66 | `test_cp4.log` |
| 7 | story_portal / trait closure attempt: `MapData::attack_type` (ua1t else parent base type, `unit.rs::BASE_ATTACK_TYPE_ROWS`), new pin `no_unit_attacks_the_stage_with_a_magic_attack_type`, `advance` demoted to Partial, residuals rewritten (section 2b) | 715 / 0 / 66 | `test_cp7.log` |
| 8 | quarantine: 14 hand-policy/shaping examples require `--features diagnostic`; CLI CEM designer scope removed (`search_slots = None`); 2 new contract tests | 717 / 0 / 66 | `test_cp8.log` |
| 11 | hero model: `misc.rs` (war3mapMisc), `hero.rs` (`HeroStats`), `Attacker::hero`, hero damage/attack speed in autonomous lane+story combat, CQF/AIF/TWF/AA tails/group XP/re-create copies (section 7) | 728 / 0 / 66 | `scratch/test_cp11.log` |
| 12 | A11Y pulse wired: `RoundCombat::run_a11y`, `LaneRow::a04m`, `MapData::a04m_idef`, A04M Idef in autonomous lane armour (section 7) | 730 / 0 / 66 | `scratch/test_cp12.log` |
| 13a | story_portal Def5 generic attack-type mapping `story::incoming_for_attack_type` (section 7) | **730 / 0 / 66** | `scratch/test_cp13a.log` |

The pin helpers in `crates/or-ordr-core/tests/scenarios` silently return when the unpack is missing; on this host the
unpack exists, so the pins ran. Do not read a green run on another host as proof without the unpack.

## 2. Audit catalog census and the Easy gate

Census (65 families) `Full / Partial / EngineApprox / Alias`:
- before: **35 / 11 / 17 / 2**, 18 engine-external entries, Easy Off gate `[]` (Easy looked trainable).
- after:  **35 / 9 / 19 / 2**, 22 engine-external entries, Easy Off gate **`["story_portal", "trait"]`** at every difficulty.

What changed and why:
- `hidden` → **EngineApprox**. Residual: region-entry dispatch is engine runtime (the engine fires the `ei`
  enter-region event per entering unit; the port gates `env::parse_glyph` on the single army anchor). Evidence:
  jassdoc `common.j` `TriggerRegisterEnterRegion` (commit 509c14dd…), quote "Units can enter a region by walking,
  being dispositioned by other game mechanisms, or programmatically (`SetUnitX`, `SetUnitY`, `SetUnitPosition`),
  or when they are created." Previously tagged out-of-episode, which hid it from the gate.
- `move_stop` → **EngineApprox**. Residuals: engine pathfinding over `war3map.wpm` (port: straight polyline at the
  slowest `umvs`) and engine order semantics for `attack`/`patrol`/`smart` (acquire range, chase, patrol return).
  Evidence: W3X format doc (wpm is the pathing file since 1.30) + jassdoc acquire-range / prop-window entries.
- `story_portal` → **Partial (blocking)**. The Def5 portal pin is a script-only scan; the residual is real map
  logic, not engine runtime, so it cannot be EngineApprox.
- `trait` → **Partial (blocking)**. `notes/trait.md` had called the cadence engine-external; the timeouts are map
  literals in `war3map.j`, and hero stat effects are not fully ported.
- `berry_shop`, `navi` reasons fixed (reason text now matches `remaining`; a treasure item that was already
  implemented was removed from `berry_shop` remaining). Gate doc comment now says 2 Off families (was "8").
- No family was promoted to Full in this pass (none earned it with a `:LINE` reason and empty remaining).

Gate checks (unchanged strength): `engine_approx_evidenced` requires the URL in the evidence doc, every remaining item
inside a doc residual, and a verbatim quote; `out_of_episode_is_pinned` requires `:line` + a listed pin test.

**Blocked for Easy training** (superseded by 2b: now 3 families). Implement from `war3map.j` with `:LINE` cites and
pins, then promote. Do not weaken the gate.

## 2b. Checkpoint 7 — honest closure attempt (result: still blocking)

Census now **35 / 10 / 18 / 2**; Easy Off gate **`["advance", "story_portal", "trait"]`** (pinned in
`audit.rs` `EXPECTED_OFF_GAPS` and learn `curriculum.rs` `HONEST_OFF_GAPS`).

- **Closed (object data):** stage hits from unit attacks. `ua1t` is only written for overridden rows; the rest inherit
  the parent's base `atkType1` (CASC 3.0.1.24371 `Units/UnitWeapons.slk`, local extraction
  `../scratch/step43/wc3data`, mirror `theQuazz/wc3-devkit@d1d0ba87`). `MapData::attack_type` resolves both; the pin
  proves no unit row resolves to `magic`, 157 parent-resolved `pierce` rows, and A04Q Def1 = 1.0 at levels 1..=41
  (Piercing == Other numerically). The old "Def5 has no episode effect" pin was a script grep and its conclusion was
  wrong — it is replaced.
- **story_portal still open:** "Def5 spell damage at the stage unmodelled". jassdoc `common.j`: "Spell-damage is
  `ATTACK_TYPE_NORMAL`." Of 1,080 script damage calls 616 use `ATTACK_TYPE_NORMAL` (389 CHAOS, 21 PIERCE, 21 MELEE,
  18 SIEGE, 12 HERO, 3 parameter). Army units also carry engine damage abilities (Apxf, Aroc, AHbh, Aspo, Aliq, AIfb,
  Atdg, ACbz, ACfb, AEfk, AHtc, AHtb, AOws, AOeq, ANcs, Afod). Only the trait-proc branch applies Def5 today. Each
  source must either be modelled with Def5 at the stage or proven unreachable by a test that runs the code path.
  Pathing (`wpm`) remains a separate residual (EngineApprox-eligible with evidence).
- **trait still open:** "A11Y pulse not wired into the episode" — `traits::apply_a11y_entry` has no caller outside
  `traits.rs`. Map literals: `NdF` .03 (`war3map.j:62354`), `tdF` .05 (`:62387`), `tdF` .15 (`:62396`) → 0.20 s
  cycle, blast every 10th entry (~2.0 s) on every enemy within 875 (`:62380`); `I3o` `:15484-:15489` = 350000 ×
  yto(1,1.5) CHAOS plus an A04M stack; N3o/A3o marks. Plus "hero attribute writes unmodelled" (see advance).
- **advance demoted EngineApprox → Partial:** the hero attribute model is absent (no core reader of w3u
  `ustr/uagi/uint/ustp/uagp/uinp/upra`); script writes `ModifyHeroStat` ×24, `AddHeroXP` ×15, `SetHeroXP` ×9,
  `SetPlayerHandicapXP` ×1. Engine constants (CASC `Units/MiscGame.txt`): StrAttackBonus 1.0, StrHitPointBonus 25,
  AgiDefenseBonus 0.30, AgiDefenseBase −2, AgiAttackSpeedBonus 0.02, IntManaBonus 15, MaxHeroLevel 10 — these
  must be registered in `../docs/engine-external-evidence.md` before use.

## 3. Learning contract (enforced in code, `tests/learning_contract.rs`)

1. **Reward = win/loss only.** `check_win_loss_reward` refuses any training return outside `{-1,0,+1}` (0 when
   truncated) in `run_training_capped`. `cem_score` is exactly `(strict*(n+1)+wins)/(n*(n+1))`; the boss-progress
   tie-break was removed. `cem_score_shaped` (+`last_round_of`) only compiles with the non-default
   `diagnostic` feature; `run_cem_training(shaped=true)` returns `LearnError::Contract`. CLI `--shaping` removed;
   `shaping` is fixed `false` in `run_train`.
2. **Zero init only.** `run_cem_training` refuses `initial_mean`; CLI `--init-policy` and `--replay-prior` removed
   (`seeded_weights = None`).
3. **Ordering.** `require_ordered_start(.., allow_unordered=true)` → `LearnError::Contract`; CLI `--allow-unordered`
   removed from train and eval. A prior stage counts only if its summary is exactly the holdout
   (`seed_start 3000`, `episodes 20`, `summary_is_on_the_holdout`) and `unordered == false`.
4. **Seed bands** (`curriculum.rs`): `TRAIN_SPLIT 2000..3000`; `SELECTION_SPLIT 4000..4020`
   (= `eval::VALIDATION_BAND`, compile-time pinned); holdout `HOLDOUT_SEEDS 3000..=3019` = `VALIDATION_SPLIT`
   (promotion evals only); `FORBIDDEN_SEED_RANGES [0..300, 500..700, 10000..10300]` refused by every validator;
   `SummaryRecord.forbidden_ranges` is now `[[0,299],[500,699],[10000,10299]]`. CEM scores candidates on the run's own
   validated train seeds (was the fixed 2400..2419 band). CLI defaults: `eval --seed-start 3000 --episodes 20`,
   `play --seed 2000`, `train --seed-start 2000`.
5. **Observation features** pinned: 1043 names, fingerprint `86b1997a…f2b9`; list and open audit items in
   `notes/OBSERVATION_FEATURES_20261115.md`.
6. CLI help fixed: `cem` described as clears-then-wins on train seeds; the CEM end line says "train-seed fitness, not a
   holdout clear rate". The "ordr not landed" help text no longer exists in the source (nothing to fix).

The `diagnostic` feature is off by default and never enabled by the CLI; nothing built with it is evidence.

## 4. Invalidated evidence

`../INVALID-EVIDENCE.md` section 5 lists every Easy 100% / Normal / Hard log made with shaping, hand/encoded init,
replay prior, `600..699` selection or unordered runs, plus the artifacts that must not seed future runs.

## 4b. Checkpoint 8 — quarantine and the CEM scope

- `crates/or-ordr-learn/Cargo.toml`: `[[example]] required-features = ["diagnostic"]` for cem_bootstrap, family_cem,
  family_needle, induced_family_needle, learner_reach_probe, order_minimality, policy_trace, priority_encode,
  scope_coverage, shaping_signal, token_value, ucz_probe, ucz_round40_check, wisp_probe. Only `skin_ft_abilities`
  (pure data probe) builds by default. `cargo test --workspace` does not build the gated ones; with
  `--features diagnostic --examples` they still compile.
- Test `every_policy_example_requires_the_diagnostic_feature` fails on any new ungated example (and on the ungated one
  if it starts using weights/shaping/priority markers). Test `the_cli_train_path_has_no_prior_shaping_or_designer_scope`
  pins the CLI: no init-policy / replay-prior / allow-unordered / shaping fields, `seeded_weights = None`,
  `search_slots = None`, no example module names.
- **CEM `search_slots` removed** (decided by the contract). The old block chose CEM's search space with a scripted walk
  preferring `open_wisp` → `advance` → `buy_*`/`fuse:*`/`select_wisp:*`/`research:*`, then widened it with slot
  families tuned against the hand-encoded `ck_probe_encoded` policy and Normal runs. Out-of-scope slots are pinned to
  0.0, so that walk decided which policies CEM could reach — a strategy prior. CEM now searches every slot
  (`CemConfig::search_slots: None`). Cost: noise on inert slots; if a scope is needed later it must come from the
  feature schema alone (e.g. slots that are constant across actions by construction), never from a walk or a
  known-good policy. `sigma_ceiling = max(sigma, default)` is a plain hyperparameter and stays.

## 5. Smoke

`or-ordr-cli train --difficulty easy --algorithm cem --seed-start 2000 --episodes 4 --generations 1 ...` (train seeds
only) → refused by the family gate: `2 families not full at this difficulty: story_portal, trait`
(`scratch/foundation_smoke_20261115/smoke_train.log`). This is the correct outcome; no holdout seed was touched.
CP9 (after CP7/8): `train --difficulty easy --seed-start 2000 --episodes 20 --algorithm cem --generations 5 --backend
ordr` → refused: `3 families not full at this difficulty: advance, story_portal, trait`
(`scratch/foundation_smoke_20261115/smoke_train_cp9.log`). No curve or clear rate exists yet; none was faked.
The library path (bandit sim) trains from zero under the contract (`a_zero_init_cem_run_on_train_seeds_is_accepted`).

## 7. Checkpoints 11-13 (ORD LAB direct work, 2026-11-15 09:24-10:30 KST)

Census after each: **35 / 10 / 18 / 2**; Easy Off gate unchanged **`["advance", "story_portal", "trait"]`**.

**Engine constants: the map overrides MiscGame.** Section 2b and the old handoff listed CASC `Units/MiscGame.txt`
values (StrAttackBonus 1.0, AgiAttackSpeedBonus 0.02, MaxHeroLevel 10, ...). The map's own `war3mapMisc.txt`
overrides them and is now the source (`crates/or-ordr-core/src/misc.rs`): StrAttackBonus **800**,
AgiAttackSpeedBonus **0.01**, DefenseArmor **0.02**, MaxHeroLevel **24**, NeedHeroXP 33,75,116,152 with A=1.03 B=15,
HeroExpRange 0, Chaos damage row >= 0.5. Fields the map does not override fall back to MiscGame (registered in
`../docs/engine-external-evidence.md`, "Foundation checkpoint 11").

CP11 hero model (`advance` still Partial, `trait` hero-write residual closed):
- hero iff the rawcode's first letter is uppercase (Hive quote in the evidence doc); attribute = start +
  trunc((L-1)*gain) + permanent; primary damage trunc(primary*800); attack speed += AGI*0.01 (Warsmash
  `CAbilityHero.java` quoted). Autonomous profile only; compat golden unchanged.
- XP flows ported with cites: CQF :8192-:8218 (PC, 270*AA, AA=-11, seaking dismissal), AIF :5394-:5411, AA tails
  (C5o :7725, HUt :14656, fwt :52192, lOF :58690, ...), group XP seaking +325 / admiral +600, lane death p0o/h0o
  :63866/:53501, stage 12 W2F/m2F :29420/:59124 +300, a2F/N7F +300, TWF :28641 +3000, re-create copies
  (G2o/Nlo/cSo/hbt/srF/xPt).
- Test change (not a weakening): `tests/scenarios/a0ii.rs` counter/A0IW tests read one isolated attack window
  (`one_attack`) instead of a whole round, because the DefenseArmor 0.02 change moved whole-round outcomes; the
  counter expectation is `[1,2,3,0,1]`.
- `advance` residuals left: GetHeroStatBJ spell formulas (:6576, :8719, :68789 ...), proc/hidden damage vs stock
  armour, QhF/Mgo/Teo/Cqt, cO group membership approximated by A07O, AIF per level, SetHeroXP raise-only,
  non-hero-parent heroes start at 0.

CP12 A11Y pulse (`trait` still Partial): `env::use_trait` starts o3o on U6o (:29503-:29504); `run_a11y` runs
.03/.05/.15 (:62354/:62387/:62396), range 875 from LC, blast every 10th phase-1 entry (:62361) = 350000*yto(1,1.5)
CHAOS (:15487) with one A04M stack per target (LEt :5994-:5999, first stack = level 2; Idef from w3a).
Tests: `a04m_stacks_follow_let_and_the_w3a_idef_row`, `the_a11y_trait_drives_the_o3o_pulse_through_the_combat_clock`.
Residual: F3o effects at A04M >= 41 (A11Z berserk/B07S damage-taken, h056 firebolt + .49 turn lock), other LEt
A04M writers, blast enumeration order, timer expiries applied at the next combat tick.

CP13a Def5: `story::incoming_for_attack_type` maps `pierce`->Def1, `magic`/`spells`->Def5 for the army stage hit
(no row resolves to magic today, so no output change). Only three paths reach `damage_story_at` (army hit, trait
proc, `env::story_attack`); the 616 ATTACK_TYPE_NORMAL script sites and 16 engine damage abilities remain
unmodelled against the stage -> `story_portal` stays Partial.

## 8. tmo.gg read-only cross-check (build-helper 61708, fetched 2026-11-15 ~10:00 KST)

Read-only comparison; **no tmo value entered the simulator or any test**. Data: the page's Next.js payload
(312 entries: units, items, meta rows; tmo stores rawcodes byte-reversed and some rows under synthetic
`unit_<ts>_<n>` ids whose `codes[0]` is the real rawcode). Files: `scratch/tmo_crosscheck/tmo_units_61708.tsv`
(parsed tmo), `compare.tsv` (names/recipes), `stats.tsv` (ability numbers). Probe: `scratch/foundation_probe`
(`src/main.rs` = stats probe; recipe probe saved as `src/main_tmo_recipes.rs.txt`).

Recipes (map side = `fusion::parse_recipes` UNIT/ITEM/GREN/PICK rows; UPUN excluded because it lists products):
- 227 match exactly; 0 extraction bugs found.
- 14 apparent mismatches all resolve to map indirections, not bugs:
  - ITEM rows: A011 `AI02` = tmo I00Y (불사조의 깃털), ET07 `AI00` = I00H, ET02 `AI01` = I007.
  - GREN row on SPH1-4 = tmo "그린블러드"; PICK `A800` on A19S-A19W = tmo "랜덤유닛" (h06G token matches).
  - Group keys: ET02 `UNIT H08T` is a group of H099/H0B2 (:18314-:18315), so tmo's two 니카 rows (H099 or H0B2)
    agree; TR30 `UNIT h0AN` is the group the S-unit spawns join (:11950-:11954, h0A3 created at :11958), so tmo's
    h0A3 agrees.
- 15 tmo recipes have no fusion recipe in the map because the script creates them elsewhere: commons h001-h009
  (wisp draw), H0BT (:70052 spell-target transform), H093 (:53971 hbt re-create), h09Q (:13102), H09G (:13151 G2o),
  h0BM (:55664 j9F). These are the trait/re-create paths already modelled.
- 22 tmo rows have no w3u entry: items (I00H, I007, I00Y, AI03-AI09, AI14 are w3t items) and meta rows
  (RANDOM, 랜덤유닛, 풀이감/풀방깍 summaries, `_H0BK` alternate recipe row). Not extraction gaps.

Ability numbers (single-field match of tmo's value against any w3a field of the unit's `uabi`, +/- and /100):
- armour reduction 53/64 found, slow 50/58, attack-speed 20/25, damage 16/28; tmo "스턴" (39 of 44 not found) is a
  derived rating, not a w3a field, so it is not comparable.
- Not found by single-field match (likely stacked abilities, script effects, items in w3t, or tmo-internal
  inconsistency where tmo's own name and ability fields disagree; none is evidence of an extraction bug yet):
  H0BT 깍48 (tmo name says 42), h081 깍40/이감20 (name says 46), H094 깍32/이감7, H09B 깍30, h049 깍25, h05A 깍41/공증78,
  h05C 깍45, `_H0BK` 깍35/공속25, H09I 이감27, H0B4 이감33, h083 이감30, H0BD 이감-10, h02K 공증32, h0A0 공증55,
  H091 공증80, h08Q 공증33, h04E/h0BM 공증33, h02W 공속5, h072 공속20, o02E/o031/o032 (difficulty-modifier rows).
  Follow-up if needed: sum all stacking auras/levels per unit before calling any of these a bug.

## 9. Checkpoint 14 (C/D/E) - 2026-11-15 10:35-10:55 KST

- **C (advance)**: two residuals closed with engine evidence and a pin, both already matching the port:
  `SetHeroXP` raise-only and the level event once per level crossed (Warsmash `CAbilityHero.setXp` /
  `levelUpHero`, commit f9e0aeed, registered in `../docs/engine-external-evidence.md`; pin
  `env::handler_tests::a_multi_level_gain_matches_the_stepwise_aif_and_set_hero_xp_never_lowers`).
  Side finding confirmed faithful: a hero **without** `A0RU` gets `AIF`'s +10 STR/AGI/INT on every level-up at 20+
  (`SetUnitAbilityLevel` on a missing ability is a no-op, so the `<2` guard never closes); the port does the same.
  Still open (large): about 45 `GetHeroStatBJ` hero-spell formulas (list: :6204, :6576, :6610, :8719, :8947, :9895,
  :15036, :17578, :17611, :18222-:18223, :18398, :21717, :23600, :24925, :25208, :32555, :34384, :34701, :35176,
  :35461, :36994-:36996, :51857, :52651, :54075, :57058, :59006, :62121, :64924, :68789, :70574, :70710, :72167,
  :74014, :74211, :74295, :76669, :76726) - these spells are not modelled at all (the port's procs are the fixed
  `SKILL_ROWS`/trait rows), so closing needs whole-spell models, not a stat term; proc armour typing; QhF/Mgo
  (Moria kill :20712)/Teo (:28832, under the `uQ` branch)/Cqt (fast-unique achievement :8764); cO enrolment event;
  non-hero-parent start 0 (Warsmash `CUnitData` reads `getFieldAsInteger(STR, 0)`; "-" parsing not yet quoted).
  `advance` also keeps its two uacq acquisition residuals.
- **D (trait)**: A11Y phase effects now modelled (autonomous only; compat goldens unchanged):
  `LaneRow::a11y: A11yMarks {berserk_until, stunned_until, turn_locked}`. Phase 1 `N3o` (:20994-:21014) berserks
  an `F3o`-admitted body (`A04M` 41+, not turn-locked): `A11Z` `adur` 300 (w3a), damage taken x(1+0.5) where 0.5 =
  CASC 3.0.1.24371 `Absk` `DataC1` in `_Balance/Custom_V0`/`V1` (`episode::A11Z_DAMAGE_TAKEN`; base layer 0.4).
  Phase 2 `A3o` (:4629-:4639): the `D6o` dummy `h04V`'s `A0VF` (`Awfb`, 0 damage, `adur` 500, range/missile 99999)
  stuns the B07S body (unless `mechanical`; base `Awfb` targets `organic`) and locks its turn speed. Stunned
  bodies do not walk; the x1.5 applies to lane hits, blasts and `env::damage_point`. Marks use the timer-expiry
  time. Pin: `env::handler_tests::a11y_phase_effects_berserk_stun_and_lock_a_deep_armour_break_body`.
  Still open: ~60 other `LEt` A04M writers (and A04M-scaled damage beside them) in unmodelled unit spells; blast
  enumeration order (documented in jassdoc :13241, not modelled); blast HP lands at the next tick (<= dt).
  Since checkpoint 17 the `UnitRemoveBuffs` negative strip is meaningful: it removes landed negative dummy-cast
  buffs (stun, slow) and the phase-2 stun (common.j :18761; polarity engine-approx).
- **E (story_portal)**: analysis only. The stage body is owned by `Player(5)` (`Z7F` :34048), so every
  `IsUnitEnemy` filter in the army's spell bodies admits it; the map's attack-proc spells fire on the army's
  attacks on the stage too. Closing Def5 therefore needs the unit-spell bodies themselves (the same missing layer
  as `advance`'s ~45 `GetHeroStatBJ` formulas and `trait`'s ~60 `LEt` writers), not a stage-only patch.
  The 16 engine damage abilities still need a per-ability cast-path audit (passive on-attack vs. script-ordered).
- **Common blocker for all three gates**: the port runs a fixed proc table (`SKILL_ROWS` + the trait track),
  not the map's unit spell bodies. That layer is the next real work item; it is large (hundreds of bodies).
- Tests: **732 / 0 / 66** (`scratch/test_cp14d2.log`); census 35/10/18/2; gate `["advance","story_portal","trait"]`.
  F (Easy training) not started: the gate is not empty.

## 6. Handoff to DeepSeek/OmO (final)

Paste-ready team-lead prompt (Korean): `notes/HANDOFF_PROMPT_20261115.md`.

Order of work:
1. **Hero attribute + XP model** (closes `advance`, part of `trait`): w3u base/per-level attributes, primary attribute,
   kill XP, scripted ModifyHeroStat/AddHeroXP/SetHeroXP/SetPlayerHandicapXP; MiscGame constants registered as
   engine-external evidence first. Pins with `:LINE`.
2. **A11Y pulse wiring** (`trait`): drive `apply_a11y_entry` from the episode clock at .03/.05/.15, 875 range, A04M
   stacks, I3o blast. Pin against `war3map.j:62354-62396`, `:15484-15489`.
3. **story_portal Def5**: model or code-path-prove every ATTACK_TYPE_NORMAL script site and engine damage ability
   that can hit the stage; pathing as EngineApprox with evidence.
4. Promote each family only when `remaining` is empty, `full_is_earned` passes and the census test is updated —
   never by editing the gate.
5. **From-zero Easy** under the contract: zero init, ±1 reward, train `2000..=2999`, select on `4000..=4019`, one
   ordered eval on `3000..=3019`. CEM now searches all slots; REINFORCE needs exploration, not shaping.
6. **Normal r50 boss verification** (pins) before any Normal training.
7. Feature leak audit of `interaction:*` / `fuse_output:*` / `state:*` / `obs:*` (`notes/OBSERVATION_FEATURES_20261115.md`).

Forbidden remain: D:\ORDLab, randy-pick, old maps/wiki, OmO/opencode DB/session files, git writes, UI automation,
shaping, teachers, hand or encoded policies (diagnostic examples are not evidence), imitation priors, seeds
`0..300`/`500..700`/`10000..10300`, and evaluating on `3000..=3019` more than once per promotion decision.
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

## Checkpoint 19 (2026-11-15, 학습 계약 배선)
- 학습 경로 시드 계약을 `curriculum::validate_seeds`로 배선했다. 이전에는 이 검사가 라이브러리에만 있었고 CLI `train`/`eval`은 `seed_start`를 그대로 썼으므로, 오염 시드(0..300, 500..700, 10000..10300)와 홀드아웃 밖 시드로도 실행이 가능했다. 이제 `eval`은 `VALIDATION_SPLIT`(3000..3020), `train`은 `TRAIN_SPLIT`(2000..3000)만 받고, 검사는 fidelity 게이트보다 먼저 실행되어 bad seed가 다른 사유에 가려지지 않는다.
- 확인한 실제 동작: `train --seed-start 0` → "contaminated range 0..300...", `train --seed-start 3000` → "outside 2000..3000", `eval --seed-start 0` → 동일, `eval --seed-start 2995` → "outside 3000..3020", `eval --seed-start 3019 --episodes 2` → seed 3020에서 거부. 즉 밴드 경계가 정확히 3000..3019다.
- 특성 누설 검사 2개 추가(`or-ordr-learn`, `linear::tests`): `no_feature_reads_the_round_boundary_diagnostic`는 `boss_timeout`을 뒤집어도 특성 벡터가 동일함을 고정하고, `the_feature_vector_is_a_pure_function_of_the_observation`는 호출 순서·전역 상태 의존이 없음을 고정한다. `story_stage`/`combat_length`는 플레이어가 보는 현재 상태이므로 의도적으로 제외했다(첫 시도에서 이 둘을 미래 필드로 분류했다가 테스트가 잡아냈다).
- 광폭화 스폰 규칙 확정: `g0o` 0.5초 레인 타이머가 `Xk`를 세고, `Xk==15` && `gk<=4`에서 라운드 유닛과 **같은 raw**를 하나 더 만든다(:52274-:52280). `uk=35`(:18899)가 매 라운드 리셋하므로 라운드당 1기, 최대 5기이며 **easy/normal 포함 전 난이도**에 적용된다. w3a 실측: `A08R`은 base `Absk`에 `bsk1@1=0`/`bsk2@1=0`(피해·이속 변화 없음), `A901`/`A902`/`A903`/`A11S`는 base `AId1`에 `Idef@1=0`(방어력 0), 즉 easy/normal에서 수치 효과가 없고 순수하게 1기 추가다. `A08S`(ACnr, `Oar1@1=1000000`)/`A128`(1200000)/`A12E`(500000)와 `A08T`/`A0RT`/`A0RR`(ACav)는 `Lp` 5/6 전용이라 easy/normal은 취하지 않는다.
- 광폭화는 **아직 시뮬레이터에 넣지 않았다**. `round_spawn_units`에 1기를 더하면 `env::tests` 스냅샷 5개와 `golden-episodes`가 깨지는데, Python 오라클이 이 규칙을 모델링하지 않기 때문이다(실측: 36 vs 35로 5개 테스트 실패, 되돌림). 규칙을 넣으려면 오라클을 같은 변경에서 먼저 고쳐야 한다. 현재 갭은 `tests/berserk_spawn_pins.rs`의 `the_simulator_does_not_yet_add_the_berserk_body`가 드러내고 있다.
- Tests: 757 passed / 0 failed / 68 ignored (751 → 757: 누설 2 + 광폭화 핀 4 `berserk_spawn_pins.rs`, dump_berserk.rs 스캐폴딩 삭제).
- Easy 게이트는 여전히 3개 family(`advance`, `story_portal`, `trait`)가 막고 있어 학습은 시작되지 않았다.
