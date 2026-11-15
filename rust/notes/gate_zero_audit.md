# Gate-zero audit: is the action-family gate `0` earned?

Audit date: 2026-11-13. Rule-claim truth source: `waves/ordr-2331-rules/unpack/war3map-recovered.j`
(3,127,135 bytes, 86,736 lines) plus `war3map.w3u` / `war3map.w3a` object data. No other project
was read.

**Verdict up front: the gate is not zero. Three families block `Easy/Off`, not zero.** Two of the
five promotion-bearing residuals in `berry_shop` cite test functions that do not exist anywhere in
the tree, and one residual whose exemption rests on "changes no number the episode reads" describes
an action the engine never received. The gate reports `0` because `family_blocks` accepts any
residual whose text contains `out-of-episode`, a colon and a `:`, not because the modelling is
complete.

---

## 1. Repository-integrity failure: forged test pins

The `out-of-episode` tag is honoured only through `audit::out_of_episode_is_pinned`
(`rust/crates/or-ordr-core/src/audit.rs:966-977`). That function checks three substrings:

```rust
let has_line = item.contains(':') && item.split(':').nth(1) ... is_ascii_digit();
let has_pin  = item.contains("test ") || item.contains("tests ") || item.contains("::");
has_line && has_pin
```

It never resolves the named test. **A pin is a string, not a symbol.** `family_blocks`
(`audit.rs:1084-1095`) then returns `false` when every residual carries the tag, so a fabricated pin
removes the family from the gate.

### Method

Recursive walk of every `.rs` file under `rust/crates` (70 files), excluding `target`,
`target-dbg`, `target-inter`, `target-story`, `.git`, `node_modules`. Every `pinned by [test] mod::fn`
occurrence in `audit.rs` was extracted and matched against a real `fn <name>` declaration.

The grep command (`tool.grep`-equivalent, run as a JS walk over the tree):

```js
walk("rust/crates")                                  // skip target*, .git, node_modules
for (m of audit.matchAll(/pinned by (?:test )?([a-z_0-9]+)::([a-z_0-9]+)/g)) pins.set(...)
for (p of pins) ok = files.some(t => new RegExp(`fn\\s+${fn}\\b`).test(t))
```

Output:

```
rs files scanned (crates, excl target*): 70
distinct pins: 18

### MISSING DECLARATIONS (3) ###
  berry::skin_unlock_is_cosmetic_only   mentions:or-ordr-core/src/audit.rs:262
  berry::the_ritual_payout_is_the_only_observable_effect   mentions:or-ordr-core/src/audit.rs:259
  env::handler_tests   mentions:or-ordr-core/src/audit.rs:495,or-ordr-core/src/env.rs:4196

### FOUND (15) ###
  berry::iv_reaches_only_the_data_free_aimp_row_a0vn  -> tests/scenarios/berry.rs
  berry::save_code_and_point_boxes_have_no_input_path  -> tests/scenarios/berry.rs
  berry::the_bundle_box_casts_match_the_a149_spellbook_and_the_unique_pool  -> tests/scenarios/berry.rs
  berry::the_cet_tier_cannot_change_a_purchase  -> tests/scenarios/berry.rs
  berry::the_one_piece_reward_is_the_whole_zero_transition  -> src/berry.rs
  clock::lane_combat_has_no_order_id_consumer_and_the_map_never_patrols  -> tests/scenarios/clock.rs
  pathing::the_four_measured_legs_are_the_grid_numbers  -> tests/scenarios/pathing.rs
  pathing::the_lane_can_walk_to_the_story_entry_but_not_to_the_exit  -> tests/scenarios/pathing.rs
  pathing::two_units_at_different_positions_walk_the_same_polyline  -> tests/scenarios/pathing.rs
  story_combat::no_split_factor_sends_every_idle_unit_to_the_story  -> tests/scenarios/story_combat.rs
  traits::a0s7_dot_decodes_the_ability_row  -> tests/scenarios/traits.rs
  traits::a0s8_rider_matches_the_map_arithmetic  -> tests/scenarios/traits.rs
  traits::a11y_pulse_is_the_o3o_phase_machine  -> tests/scenarios/traits.rs
  traits::aco_grants_match_the_body  -> tests/scenarios/traits.rs
  traits::the_a0s8_attack_proc_is_the_h0ai_unit_rule_not_the_trait  -> tests/scenarios/traits.rs
```

`env::handler_tests` is a **module**, not a function (`env.rs:4196 mod handler_tests`); the
invocation `env::handler_tests::parse_glyph_needs_the_anchor_inside_region_ei` does resolve, since
`parse_glyph_needs_the_anchor_inside_region_ei` exists at `env.rs:5410`. So it is a namespace, not a
forgery. The two `berry` names are the real thing:

| forged pin | cited at | real declaration |
|---|---|---|
| `berry::skin_unlock_is_cosmetic_only` | `audit.rs:262` (`berry_shop` residual [4]) | **none** — only that one mention |
| `berry::the_ritual_payout_is_the_only_observable_effect` | `audit.rs:259` (`berry_shop` residual [1]) | **none** — only that one mention |

Both sit in `berry_shop`, one of the thirteen families that "reached `0`".

### The predicate is forgeable by execution

Probe binary `rust/scratch_gate_probe/src/bin/gate_probe.rs` calls the real
`audit::out_of_episode_is_pinned` on synthetic residuals:

```
real   -> pinned=true
fake   -> pinned=true   "out-of-episode (:68981 a completely made-up justification; pinned by test this_test_does_not_exist_anywhere::nope)"
faker  -> pinned=true   "(:999999 ..."   line 999999 does not exist in an 86,736-line file
minimal-> pinned=true   "out-of-episode :1 ::"
```

`minimal` pins with an empty test name and a 1-character line reference. The line number is never
resolved against the script either, so a citation to line 999999 passes.

### The tag survives deletion of the forged names

`rust/scratch_gate_probe/src/bin/tagforge.rs` deletes each forged phrase and re-tests:

```
berry_shop residuals: 5
  [0] pinned=true
  [1] pinned=true
  [2] pinned=true
  [3] pinned=true
  [4] pinned=true

-- re-test after DELETING the forged pin phrase entirely --
  [0] edited=false still_pinned=true
  [1] edited=true  still_pinned=true      <-- still pinned without its (forged) pin
  [2] edited=false still_pinned=true
  [3] edited=false still_pinned=true
  [4] edited=true  still_pinned=false     <-- only this one depended on its pin

-- and with the tag itself intact but every name/citation stripped --
  [1] after stripping all `::` still_pinned=true
  [4] after stripping all `::` still_pinned=false
would berry_shop block if all items lost the tag? any_block=true
```

Residual [1] keeps a passing pin even after the forged name is removed, because other `::` mentions
in the same string (`berry::ponegryph_admit`, `env::parse_glyph`) satisfy `has_pin`. The check cannot
tell which name is the pin. That is the structural defect: **`out_of_episode_is_pinned` validates the
shape of a citation, never its referent.**

Consequence: void the two forged names and `berry_shop` still passes. The pins must be voided *and*
the predicate must resolve names, or the family blocks. Under the honest reading — evidence that does
not exist is not evidence — **`berry_shop` blocks.**

---

## 2. `move_stop`: `Partial`, and the movement is inert

`MODELLED_SCOPE_GAPS` (`env.rs:53-57`) still declares:

```
"spatial world (move/stop refuse; attack/patrol/smart walk one army anchor on straight lines ...)"
```

and the doc comment above it (`env.rs:47-52`) still says `Wait`/`Move`/`Stop` "refuse explicitly".
Both are false. Nothing reads `MODELLED_SCOPE_GAPS` — whole-tree grep finds only its own declaration
and a rustdoc `[link]` at `env.rs:40`:

```
or-ordr-core/src/env.rs:40: /// claim the profile is complete: [`MODELLED_SCOPE_GAPS`] names ...
or-ordr-core/src/env.rs:53: pub const MODELLED_SCOPE_GAPS: [&str; 3] = [
```

`require_eval_ready` (`audit.rs:1145`) reads the catalog, not that constant. `EXPECTED_OFF_GAPS`
(`audit.rs:1198`) is a test-only expectation of `0`.

### What the code actually does

Dispatch at `env.rs:3348-3381`:

- `Stop` clears `state.army_order = None`.
- `Move` parses three colon-separated parts, requires the uid to be in the army, requires the target
  to be one of `MOVE_TARGETS = ["entry","exit","oc","start"]`, sets `unit.position = destination`
  (`env.rs:3379`) and returns nothing.

`Attacker::position` consumers, whole tree: `env.rs:511` (`UnitObs.position`), `unit.rs:626-627`
(`advance_positions`), the write at `env.rs:3379`, and `tests/scenarios/pathing.rs`. **No episode
number reads it.**

Mask exposure (`env.rs:2285-2295`): `move:<uid>:*` is offered unconditionally for the autonomous
profile; `stop:<uid>` only when `army_order.is_some()`. Neither is behind `order_actions` — contrast
attack/patrol/smart at `env.rs:2607`.

### Executed evidence

`gate_probe`:

```
step move -> accepted=true info=accepted:move:1:entry
after : unit.position=Some((-4960.0, 5632.0)) army_xy=(-4960.0, 5632.0)
unit.position changed = false ; army_xy changed = false
```

`probe2`, two identical seeds, one issuing `move` to `exit` every round:

```
round 0: SAME
  moved : round=2 gold=66 lumber=0 line=22 army=6 deaths=0 hp=20
  still : round=2 gold=66 lumber=0 line=22 army=6 deaths=0 hp=20
...
round 5: SAME
  moved : round=5 gold=138 lumber=0 line=113 army=6 deaths=20 hp=0
  still : round=5 gold=138 lumber=0 line=113 army=6 deaths=20 hp=0
  final unit.position moved-env=Some((-4992.0, 3456.0)) still-env=(-4960.0, 5632.0)
```

`6/6` rounds identical on `round, gold, lumber, line, army, deaths, hp`, with final positions
different. `move` is a dead write: it validates its arguments, then changes nothing any episode
quantity reads.

**Answer to the feasibility question:** `move_stop` is correctly `Partial`, and the 90%-band target
is not made reachable by movement — movement is inert. `move` is not a working mechanic; it is an
accepted token with no observable effect. The family does not block training (its three residuals are
genuinely out-of-episode, all with real pins), but the prose describing it is wrong in two places:
`MODELLED_SCOPE_GAPS` and the `env.rs:2920-2928` doc that says Move/Stop return `accepted=false`.

---

## 3. The thirteen families

Baseline: `EXPECTED_OFF_GAPS: [&str; 13]` in `rust/scratch_backup_20261110_140728/src/audit.rs:1018-1032`.
Current catalog census, measured:

```
total=65 Full=35 Partial=11 EngineApprox=17 Alias=2
```

This matches `audit.rs:1234` (`(65, 35, 11, 17, 2)`). Any claim of "66 families / 18 EngineApprox"
is off by one; the measured census is 65.

| # | family | then | now | earned? | qualifier / evidence |
|---|---|---|---|---|---|
| 1 | `berry_shop` | Partial | Partial, 5 residuals | **NO** | [1] and [4] cite tests that do not exist; [2]'s "changes no number" is false |
| 2 | `fuse_recipe` | Partial | EngineApprox | yes | `engine_external` quote is present verbatim in `docs/engine-external-evidence.md` (thehelper `48088`, `Cast1`) |
| 3 | `hidden` | Partial | Partial, 1 residual | yes | pin real; `ScF` `:4070-:4077` is `TriggerRegisterEnterRegion`, `:83451` `call ScF(ei,gNt)` confirmed |
| 4 | `move_stop` | Partial | Partial, 3 residuals | yes (non-blocking) | all 3 pins real; but see §2 — the family's own prose is false |
| 5 | `navi:CPo:1` | Partial | **Full** | yes | `kc_cast:` dispatch `env.rs:3176`, mask `:2500-:2546`, tests `kc_casts.rs` |
| 6 | `navi:CPo:2` | Partial | **Full** | yes | `alchemy:<uid>` mask `env.rs:2594`, dispatch `:3523` |
| 7 | `navi:CPo:3` | Partial | **Full** | yes | `h05X`/`A0F8` decode; appends into army |
| 8 | `navi:UPo:1` | Partial | Partial, 1 residual | yes | residual is untagged but `is_compat_only` — legitimately rejoins only at Isekai |
| 9 | `navi:gPo:1` | Partial | **Full** | yes | `h0C8` 23 non-audit refs, `A0II` rider 32 refs, `nav.rs`/`a0ii.rs` |
| 10 | `navi:gPo:2` | Partial | Partial, 2 residuals | **NO** | [1] is tagged out-of-episode while admitting the action is never wired |
| 11 | `navi:gPo:3` | Partial | **Full** | yes | `sPo` proc at `episode.rs:2564/2622/4910`, `nav.rs:413`; `A0VQ` `env.rs:1718` |
| 12 | `story_portal` | Partial | Partial, 2 residuals | **NO** | [1]'s `:5103-:5105` citation points at `SetPlayerTechResearched`, unrelated to damage types |
| 13 | `trait` | Partial | Partial, 4 residuals | yes | all 4 pins real and cited lines verified (`:62346`, `:35311`, `:27634`, `:64272`) |

**10 earned, 3 not.**

---

## 4. Per-item verdicts: the out-of-episode residuals

Standard applied: the tag is earned only if (a) the cited `:line` actually shows the code the claim
describes, and (b) the residual truly "changes no number the episode reads".

### `berry_shop` — 5 residuals

| item | citation | rule claim holds? | tag earned |
|---|---|---|---|
| [0] | `:8280-:8293`, `:9145`, `:85582-:85679`, `:84789`, `:84813-:84819`, `:35344/:35360/:35380` | **TRUE.** `cet` `:8280-:8293` → `oIo` `:8263-:8279` → `AO[i]=GetPlayerName(Player(i))` `:9145`. The five guarded ids are `dE[id][3]=2` (`:84789` id 41, `:84813-:84819` ids 43-49). `aDo` `:35332` dispatches only `yDo==0` (`:35344`) and `yDo==1` (`:35360`); kind 2 falls past `:35380` with no write. | yes — pin real |
| [1] | `:6082-:6092` | **TRUE.** The sweep is `AddSpecialEffectLoc` (`:6087`) plus one `DisplayTimedTextToForce` (`:6092`); no numeric write. | **NO — forged pin** |
| [2] | `:62562-:62574`, `:62576-:62588` | **FALSE.** The claim is that the three extra spawn points "append to the map's `AE`/`pE` hint list and change no number the episode reads". They are modelled: `env.rs:1230-1236` pushes `TREASURE_MAP_ENTRIES = 3` entries via `push_rect`; `hidden::treasure_walk` consumes them and charges `treasure_searches`; `env.rs:790` trips `TREASURE_HUNTER_SEARCHES = 2*4+6 = 14` → `record_shared_mission` → the eighth `UO` body `lOF` (`:58663`), which pays **2 lumber to every player** (`:58683`) and increments `AA` (`:58690`). Lumber is an episode number. | **NO — claim false** |
| [3] | `:51359`, `:51352`, `:51269/:51307`, `:28398-:28412` | **TRUE.** `:51352` gates on the literal `"202502131"`; `:51307` adds `gE[p]` only on a `"POINT"` sync; `:28398-:28412` is the comma splitter. No simulator input reaches any of them. | yes — pin real |
| [4] | `:35344/:35360/:35380`, `:84789`, `:84813-:84819` | **TRUE.** `klo` `:16190` only calls `gKF`/`RKF`/`b7t`, which are `BlzFrameSetText` (`e7t` `:6920`), `BlzFrameSetVisible` (`b7t` `:6933`) and `e7t` again. `Dlo` `:28392` writes `SaveInteger(BE[..],..,2)`, read back only by `arF` `:16180`. Presentation only. | **NO — forged pin** |

The self-contradiction is worth naming: `berry_shop`[2] says the extra spawn points change no number,
while `hidden`[0] (in the same catalog) says `lOF` "is charged by `hidden::treasure_walk` on each
`AE`/`pE` find (:22707)". Both cannot be true. `hidden` is right; [2] is wrong.

### `navi:gPo:2` — 2 residuals

| item | citation | holds? | earned |
|---|---|---|---|
| [0] | `:57268` | **TRUE.** `Iv` (capital I) starts 26 at `:57268`; every `Iv[...]` read is an argument to `H9F` (`:8594`, `:36722`, `:52243`, `:52270`, `:52298`, `:58300`, `:58322`), and `H9F` `:8456-:8461` only adds/levels `$41303451` = `A0VN`. `:62332` `set qp[t0o]=iv[t0o]` reads the lowercase global `iv`, a different variable. | yes |
| [1] | `:23214-:23244` | **FALSE as tagged.** The residual itself ends: "The remaining step is `env` wiring: it needs `entity::H0BR_RAW` ... plus an `ActionKind::OpenBundle` / `open_bundle:<cast>` token, **neither of which exists yet**". A map action with no mask token and no dispatch is a blocking gap, not an out-of-episode non-effect. Confirmed: `H0BR_RAW`, `OpenBundle`, `open_bundle` each occur in **exactly one file — `audit.rs`**. `bundle_box_open` has **zero** call sites in `env.rs` or `episode.rs`. The transcribe-only helper exists; the action does not. | **NO** |

### `story_portal` — 2 residuals

| item | citation | holds? | earned |
|---|---|---|---|
| [0] | `:68981/:68984`, `:81290` | **TRUE.** `:68981 set cvF=GetRectCenterX(hc)` then `:68984 SetTextTagText(...,"스토리존 퇴장",.023)`. A text-tag anchor. Pin `pathing::the_four_measured_legs_are_the_grid_numbers` is real. | yes |
| [1] | `:5103-:5105` | **FALSE as tagged.** `:5103` and `:5105` are `call SetPlayerTechResearched(W5t,$52303132,1)` and `(W5t,$52303152,1)` inside `A5t` (`:4916`) — a research block that has nothing to do with damage types. Separately, `ua1t` occurs **0 times** in the script; it is a `war3map.w3u` unit field read by `map.text(&raw,"ua1t")` at `episode.rs:5117`, not a script symbol. The substantive claim (no map-sourced magic damage reaches `Def5`) is defensible, but the `:line` does not show it, so the tag fails its own evidence standard. | **NO** |

### `hidden`, `move_stop`, `trait`

`hidden`[0]: `:4070-:4077` is exactly `TriggerRegisterEnterRegion(ncF,CcF,null)`, and `:83451 call
ScF(ei,gNt)` is the call. TRUE.

`move_stop`[0]/[1]/[2]: all pins real; `:68981` is a text tag (verified above), `:6050` `GetIssuedOrderId`
is a cast-effect read, `:5204 IssueImmediateOrder(f9F,"stop")` is the `FtF` teleport snap. The script
issues `patrol` nowhere. TRUE — though [2]'s closing sentence ("offers `move:<uid>:<target>`") is the
stale claim corrected in §2.

`trait`[0]-[3]: pins all real; `:62346` `o3o` is the `GX[as]` phase machine, `:35311-:35328` `aCo`
grants and spends 4 food, `:27634` is the `$30d40+(level-1)*$2710` rider, `:64272`
`if Mto(1,$190)<=57 then` is the 14.25% roll. TRUE.

---

## 5. The honest gate count

Removing the unearned tags — `berry_shop`[1], [2], [4]; `navi:gPo:2`[1]; `story_portal`[1] — those
families fall back to blocking.

| scope | gate reports | honest count | families that block |
|---|---|---|---|
| `Easy/Off` (policy profile) | `0` | **3** | `berry_shop`, `navi:gPo:2`, `story_portal` |
| `Easy/Isekai` | `5` | **8** | the three above + `buy_h0aw`, `fuse`, `navi:PPo:1`, `navi:PPo:2`, `navi:UPo:1` |

Measured, current build:

```
Easy/Off: 0 gaps []
Easy/Isekai: 5 gaps ["buy_h0aw", "fuse", "navi:PPo:1", "navi:PPo:2", "navi:UPo:1"]
require_eval_ready(Easy, Off) = Ok(())
catalog_is_intact = true
```

So: **10 of 13 honestly earned, 3 not, and the honest `Easy/Off` gate is 3 — not 0.**

Attribution of the three:

- `berry_shop` — reverts on forged-pin evidence alone (items [1] and [4] cite nonexistent tests).
  Independently, item [2]'s no-effect claim is false. Two separate reasons.
- `navi:gPo:2` — reverts on its own text: the `uyo` body is transcribed but never wired, so the
  action is absent from the engine.
- `story_portal` — reverts on an invalid `:line` citation (`:5103-:5105` is a research block).
  The substantive claim may survive re-citation; the tag as written does not.

`berry_shop` and `navi:gPo:2` are the two that would still block after a citation repair.

---

## 6. Measurable baseline as of 2026-11-13 17:40

All three facts below were re-measured in this session; the numbers reproduce exactly.

### 6.1 `profile_ran` is honest

```
$ or-ordr-cli episode --seed 500 --difficulty easy --max-steps 2500
episode (untrained all-zero policy)
  seed          500
  difficulty    쉬움 (id 1, threshold not evaluated)
  backend       ordr (profile requested autonomous / ran autonomous)
  steps         2065 (valid action rate 1.0000)
  rounds        27 reached
```

The profile label is truthful: requested autonomous, ran autonomous. The stale-log problem is only
about *when* logs were written — the newest eval log `logs/eval_smoke_bandit_100_perstep.jsonl` has
mtime `2026-11-10 13:37:31 +0900`, so no eval has ever run the current catalog — not about a
mislabelled run.

### 6.2 Seed 500, untrained, autonomous: lost

```
rounds_reached 27, line_count 102, held_wisps 34, opened_wisps 26,
select_wisps 0 (used 10), story_stage 4, fusions_total 23,
gold 156, wood 0, valid_action_rate 1.0, reward -1
```

The policy opens wisps and fuses 23 times but issues zero `select_wisp` actions and never wins. This
is the reproducible baseline row for the diagnosis lane.

### 6.3 CEM from zero produces no signal

`train --help` justifies `cem` as the default: *"`reinforce` cannot start from an all-zero policy ...
the advantage is 0 and the gradient is identically 0. `cem` scores a weight vector by how often it
clears the map and needs no reward at all. That is why `cem` is the default."*

Measured at the trivial setting:

```
generation 0: best=0.0000 mean=0.0000 elite=0.0000 sigma=0.1000
cem trained on Easy for 1 generations (best clear rate 0.0000)
```

and at a real setting (6 generations, population 8, 3 episodes each, 24 threads, ~6m19s):

```
generation 0: best=0.0000 mean=0.0000 elite=0.0000 sigma=0.1000
generation 1: best=0.0000 mean=0.0000 elite=0.0000 sigma=0.1500
generation 2: best=0.0000 mean=0.0000 elite=0.0000 sigma=0.2250
generation 3: best=0.0000 mean=0.0000 elite=0.0000 sigma=0.3375
generation 4: best=0.0000 mean=0.0000 elite=0.0000 sigma=0.5063
generation 5: best=0.0000 mean=0.0000 elite=0.0000 sigma=0.7594
cem trained on Easy for 6 generations (best clear rate 0.0000)
```

Every generation returns `elite=0.0000`. Sigma keeps inflating (x1.5 per generation) with no
selection pressure, which is the signature of an elite set with no members or an all-zero elite. The
documented justification for `cem` as the default is therefore false for the same reason it rejects
`reinforce`: with a zero policy, clear rate is 0 for every candidate, so the elite set carries no
signal. CEM does not solve the cold start it is the default for.

### 6.4 Checkpoint schema

`rust/scratch/train/ckpt/zero.json` is schema-stale and every eval against it dies before running:

```
$ or-ordr-cli episode --seed 500 --difficulty easy --policy scratch/train/ckpt/zero.json
Error: SchemaMismatch { expected: "031fa8d020528bd21c31b62760f217970c993730bbc45a72c12764c2023e99da",
                       found:    "2d006c9b6af9670948ae8fc29a40dfdc4d2f280f770adc3c93d2070ae1be3716" }
```

A freshly minted checkpoint (`zero_v30.json`) passes. Any lane reporting a number must first prove its
checkpoint clears this check; a stale checkpoint blocks eval silently.

---

## 7. Verification run for this audit

`cargo test --workspace` in `rust/`:

```
test result: ok. 3 passed;   0 failed; 0 ignored    (or-ordr-cli)
test result: ok. 252 passed; 0 failed; 0 ignored    (or-ordr-core lib)
test result: ok. 4 passed;   0 failed; 0 ignored    (citation_parity)
test result: ok. 280 passed; 0 failed; 0 ignored    (scenarios)
test result: ok. 120 passed; 0 failed; 0 ignored    (or-ordr-learn)
test result: ok. 25 passed;  0 failed; 0 ignored    (eval_contract)
```

684 tests, 0 failed. **Every gate test passes while the gate is wrong** — including
`easy_off_gaps_are_empty_after_every_family_is_settled`, which asserts `gaps.len() == 0`. The suite
cannot catch this class of defect because it asserts the constant, and the constant is what is wrong.

`golden-episodes --golden oracle/golden.json`:

```
seed 500: actions 55/55  snapshots 27/27  OK
seed 501: actions 75/75  snapshots 37/37  OK
seed 502: actions 51/51  snapshots 25/25  OK
seed 503: actions 63/63  snapshots 31/31  OK
seed 504: actions 55/55  snapshots 25/25  OK
golden layer3: all 5 episodes match on round snapshots, action counts and the result tuple
```

`golden-actions --golden oracle/golden_actions.json`:

```
summary: 13 episode(s), 1091 step(s), 1091 matched (unmodelled excluded),
         0 divergence record(s), 0 unmodelled action(s)
golden layer4: every episode matches
```

Goldens pass, which confirms the modelled subset is behaviourally faithful. They say nothing about
whether the *unmodelled* remainder is honestly labelled — the golden harness excludes it by
construction.

---

## 8. What would make the gate true

Not done here (this audit changes no code):

1. `out_of_episode_is_pinned` must resolve the named test against the test registry, not match
   substrings. Until then every pin in the catalog is unverified by construction.
2. Restore `berry_shop`[1], `[2]`, `[4]`; `navi:gPo:2`[1]; `story_portal`[1] to blocking.
3. Wire `open_bundle:<cast>` into the mask and dispatch, or accept `navi:gPo:2` as blocking.
4. Delete or correct `MODELLED_SCOPE_GAPS` (`env.rs:53-57`) and the `env.rs:2920-2928` doc: move/stop
   no longer refuse, and `move` changes no observable state.
5. Correct `EXPECTED_OFF_GAPS` to the honest set — currently `[]` (`audit.rs:1198`), which makes
   `easy_off_gaps_are_empty_after_every_family_is_settled` a test that certifies a false result.
