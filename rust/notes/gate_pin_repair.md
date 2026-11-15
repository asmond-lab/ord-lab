# Gate pin repair (2026-11-13)

## Honest gate count

| | before | after |
|---|---|---|
| `family_gaps_for(Easy, Mode::Off)` | `[]` (reported 0) | `["berry_shop", "navi:gPo:2", "story_portal"]` (honest 3) |
| `EXPECTED_OFF_GAPS` | `[]` | `["berry_shop", "navi:gPo:2", "story_portal"]` |
| `require_eval_ready(_, Mode::Off)` | `Ok(())` for every difficulty | `Err(FamiliesNotReady)` naming the three |

The project status changes from **"gate green"** to **"gate has 3 open families"**. That is the
correct status: five residuals had scoped real gaps away, and two of them cited tests that do not
exist.

## What was broken

`out_of_episode_is_pinned(item: &str) -> bool` certified an `out-of-episode` tag with two substring
tests:

```rust
let has_line = item.contains(':') && item.split(':').nth(1)
    .is_some_and(|r| r.chars().next().is_some_and(|c| c.is_ascii_digit()));
let has_pin = item.contains("test ") || item.contains("tests ") || item.contains("::");
has_line && has_pin
```

Any string containing `:123` and `::` passed, and the pin name was never resolved. Of the 6 pin
names the catalog cited at the time, two existed nowhere in the tree:

* `berry::skin_unlock_is_cosmetic_only`
* `berry::the_ritual_payout_is_the_only_observable_effect`

## What changed

### 1. The pin is parsed and resolved, not substring-matched

* `VERIFIED_PINS: &[&str]` — an explicit registry of the 17 pin names the catalog may cite.
* `cited_pins(item) -> Vec<&str>` — extracts the name immediately after `pinned by `
  (optionally `pinned by test `), plus names joined by `, ` / ` and `. It stops there, so an
  unrelated `berry::ponegryph_admit` or `env::parse_glyph` in the same sentence cannot satisfy the
  pin. This was the hole the first draft of the fix left open.
* `out_of_episode_is_pinned` now returns true only when the residual has the tag, a `:line`
  reference, a non-empty pin list, and **every** parsed pin is in `VERIFIED_PINS`.

### 2. The registry is self-checking

`audit::pin_registry_tests::every_registered_pin_exists_as_a_test_function` resolves each pin's
module prefix to an `include_str!`-embedded source file and asserts `fn <name>(` appears in it.
A name cannot be satisfied by a file that merely exists on the test host; the bytes are fixed at
build time.

Proof it fails on a fabricated name — `berry::skin_unlock_is_cosmetic_only` temporarily added to
`VERIFIED_PINS`:

```
$ cargo test -p or-ordr-core --lib every_registered_pin_exists_as_a_test_function
test audit::pin_registry_tests::every_registered_pin_exists_as_a_test_function ... FAILED
---- audit::pin_registry_tests::every_registered_pin_exists_as_a_test_function stdout ----
thread 'audit::pin_registry_tests::every_registered_pin_exists_as_a_test_function' panicked
  at crates\or-ordr-core\src\audit.rs:1044:13:
berry::skin_unlock_is_cosmetic_only is registered as a pin but no
`fn skin_unlock_is_cosmetic_only(` exists in berry's source
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 256 filtered out
```

The name was then removed and the suite returns green.

`audit::pin_registry_tests::a_forged_pin_fails_even_when_real_test_names_appear_in_prose` pins the
adversarial case directly: a residual whose `pinned by` name is fabricated but whose prose mentions
three real test paths must still fail the predicate.

### 3. The two forged citations

**`berry_shop`[4] — was pinned by `berry::skin_unlock_is_cosmetic_only`.**
The claim "the `klo` frame refresh plus the `ft[]` ability stamp are cosmetic presentation with no
gameplay value" was half false. Map evidence:

* `klo` (:16190-:16209) is UI. Its loop sits under `if GetLocalPlayer()==Player(plo)` (:16194);
  `gKF` (:16186-:16188) and `RKF` (:16176-:16178) are each two calls; `e7t` (:6920-:6922) is
  `BlzFrameSetText`, `b7t` (:6933-:6935) is `BlzFrameSetVisible`. Verified: no shared state changes.
* `ft[]` is **not** cosmetic. `MkF` (:25438-:25454) calls `UnitAddAbility` at :25449 and
  `UnitMakeAbilityPermanent` at :25450, and the skin purchase reaches it: `TDo` -> `cSF`
  (:28420-:28426) -> `QU`=`rd`=`QnF` (:85683, :79638) -> `MkF` (:25470).

Resolution: the residual was split in two. The `klo` half keeps the tag and now cites a real test,
`berry::the_klo_frame_refresh_is_ui_only` (written; asserts the guard, that every `call` in `klo`
is a frame helper, and that `e7t`/`b7t` are one `BlzFrameSet*` call each). The `ft[]` half is a new
**untagged** residual, so it blocks. Six of the seven raws (:84689-:84694) are map-defined `AId1`
rows whose only data field is `Idef@1 = 0`, but `ft[5] = $4158595a` = `AXYZ` occurs nowhere in
`war3map.w3a`, `war3map.w3u` or `war3map.w3t` — the map's own bytes do not describe that ability, so
the grant is not proven harmless.

**`berry_shop`[1] — was pinned by `berry::the_ritual_payout_is_the_only_observable_effect`.**
Verified :6082-:6092: the sweep reads `AE`/`pE`, writes `WE[]` via `AddSpecialEffectLoc` with the
`Etc Quest To Me.mdx` model (a client-side effect), and ends on one `DisplayTimedTextToForce`. No
numeric write. The only other `WE[]` accesses in the whole script are the destroy/re-add pair at
:22784-:22795. The tag is therefore earned; the fake pin was replaced by the test the name claimed,
now written: `berry::the_ritual_payout_is_the_only_observable_effect` asserts the `Pp` gate and the
one-berry payout at :6069/:6074, then pins every line of the sweep to the display/effect-only set.

### 4. The other three residuals that scoped real gaps away

* `berry_shop`[2] — the claim was simply wrong. The three extra treasure spawn points ARE modelled:
  `env::open_treasure_box` pushes `TREASURE_MAP_ENTRIES` rects (env.rs:1230-1236),
  `hidden::treasure_walk` charges `treasure_searches`, and the `2*SS+6 = 14` gate (env.rs:792,
  map :58667) pays 2 lumber to every connected player at :58683. Untagged. It now blocks: a real
  modelling fact that contradicts `hidden`[0].
* `navi:gPo:2`[1] — its own text said the action "needs `ActionKind::OpenBundle` ... neither of
  which exists yet", i.e. it was never out of episode. Untagged; blocks. `open_bundle` was **not**
  wired in this task.
* `story_portal`[1] — `:5103-:5105` is `SetPlayerTechResearched` inside `A5t`, a research block,
  and `ua1t` occurs 0 times in the script (it is a `w3u` field read at episode.rs:5117). Untagged;
  blocks. No better line was cited because none was verified.

### 5. Stale prose that was also fixed

* `env::MODELLED_SCOPE_GAPS` said "move/stop refuse". False. `Move` is accepted and writes
  `unit.position` (env.rs:3383); `Stop` clears `army_order` (env.rs:3367), which stops the
  `army_xy` anchor that `parse_glyph_admitted`, `stun_army` and the treasure search all read. So
  `Stop` is modelled and observable; only `Move` is inert. The constant and both `apply_action`
  docs now say that. Nothing reads the constant, so no behaviour moved.
* The `env.rs` doc above `_step_impl` claimed 40 of 43 actions and that Move/Stop return
  `accepted=false`. Corrected to the actual surface.

## Tests updated (they asserted the old dishonest behaviour)

| test | why |
|---|---|
| `audit::fidelity_gate_tests::require_eval_ready_passes_every_difficulty_with_no_open_gap` | renamed to `..._refuses_..._with_the_honest_gaps`; the gate must refuse while three families block |
| `audit::fidelity_gate_tests::easy_off_gaps_are_empty_after_every_family_is_settled` | renamed to `..._are_the_honest_three` |
| `curriculum::tests::gaps_come_from_the_audit_catalog` | now expects three families and that promotion is blocked at a perfect rate |
| `curriculum::tests::stage_gaps_names_the_open_family` | now expects the three ids instead of `[]` |
| `curriculum::tests::audit_preflight_passes_easy_because_no_family_blocks` | renamed to `audit_preflight_refuses_easy_and_names_the_blocking_families` |
| `curriculum::tests::learn_gap_count_equals_the_rust_catalog` | Easy is no longer empty |
| `curriculum::tests::the_preflight_reports_the_catalogs_answer_not_a_constant` | compares ids instead of asserting empty |
| `curriculum::tests::real_catalog_refuses_easy_and_names_a_measured_family` | the real catalog now refuses with `NotReady` at every difficulty |
| `curriculum::tests::evaluate_stage_runs_when_the_catalog_has_no_gap` | uses `evaluate_stage_gated` with an injected empty gate: the test is about the runner, not the catalog |
| `curriculum::tests::run_curriculum_walks_stages_when_the_catalog_has_no_gap` | same, via `run_curriculum_gated` |
| `or-ordr-cli::the_family_gate_reports_the_catalog_and_has_no_bypass` | a refusal must now name every gap |

No test was deleted or skipped. No exemption was added.

## Final counts

All commands run from `rust/` on 2026-11-13, after the last edit.

| command | exit | result lines |
|---|---|---|
| `cargo build --release -p or-ordr-learn` | 0 | `Finished release profile in 8.42s` |
| `cargo test -p or-ordr-core --lib` | 0 | 257 passed, 0 failed |
| `cargo test -p or-ordr-core` | 0 | 257 + 4 + 282 passed, 0 failed |
| `cargo build --release -p or-ordr-cli` | 0 | — |
| `cargo test --workspace --release` | 0 | 3 + 257 + 4 + 282 + 120 + 25 passed, 0 failed |

Per-crate `test result:` lines from `cargo test --workspace --release`:

```
test result: ok. 3 passed;   0 failed   (or-ordr-cli, main.rs)
test result: ok. 257 passed; 0 failed   (or-ordr-core, lib)
test result: ok. 4 passed;   0 failed   (or-ordr-core, citation_parity)
test result: ok. 282 passed; 0 failed   (or-ordr-core, scenarios)
test result: ok. 120 passed; 0 failed   (or-ordr-learn, lib)
test result: ok. 25 passed;  0 failed   (or-ordr-learn, eval_contract)
test result: ok. 0 passed;   0 failed   (replay_probe, doc-tests)
```

One note on the release run: the first attempt failed with `LNK1104: cannot open file
...\target\release\examples\family_needle.exe` while a stray `family_needle.exe` from an earlier
session (PID 74468) held the file. It is a file lock, not a code failure. After that process exited
the same command completed with exit 0.

### Gate vectors, as reported by the code

```
EASY/Off gaps: 3 ["berry_shop", "navi:gPo:2", "story_portal"]
```

`EXPECTED_OFF_GAPS: [&str; 3] = ["berry_shop", "navi:gPo:2", "story_portal"]`.

Easy/Isekai is the 3 above plus `ISEKAI_ONLY_GAPS` (4: `buy_h0aw`, `fuse`, `navi:PPo:1`,
`navi:PPo:2`) plus `COMPAT_SCOPED_GAPS` (1: `navi:UPo:1`) = 8, matching the audit's independent
count. `isekai_adds_exactly_four_families` passes because it asserts the *added* set
(`ISEKAI_ONLY_GAPS.len() + COMPAT_SCOPED_GAPS.len()` = 5) rather than an absolute total, which is
why the earlier expectation that it would need updating was wrong - it did not encode the old
dishonest count of 0 at all.

### Residual tags, before and after

| family | residual | before | after |
|---|---|---|---|
| `berry_shop` | [1] ritual sweep | tagged, fake pin | tagged, real pin (test written) |
| `berry_shop` | [2] treasure spawn points | tagged, false claim | untagged, corrected, blocks |
| `berry_shop` | [4] skin unlock | tagged, fake pin | split: `klo` tagged + real pin; `ft[]` untagged, blocks |
| `navi:gPo:2` | [1] bundle box | tagged, self-contradicting | untagged, blocks |
| `story_portal` | [1] magic damage | tagged, cites non-evidence | untagged, blocks |

Five unearned tags across three families, exactly as the audit found.

## Untouched

Map file, `ordr/` (frozen Python oracle) and eval logs were not modified. No game rule or constant
was tuned.
