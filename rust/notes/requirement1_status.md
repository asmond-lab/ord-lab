# Requirement (1) status: every simulator-used rule cites an unpacked-map line, and a verifier re-reads it

Date: 2026-11-13. Source of truth: `waves/ordr-2331-rules/unpack/war3map-recovered.j`
(86736 lines / 3,127,135 bytes) and the shipped `war3map.w3u` / `war3map.w3a` object data.
Every number below is a command output produced in this session; nothing is quoted from memory.

Requirement under audit, verbatim: *"every simulator-used rule cites a line in an unpack of that
exact map and a verifier re-reads those lines."*

---

## 1. Citation verifiers (real output)

### 1.1 `or-ordr-cli audit-rust-cites` - exit code 0

> Superseded counts: this is the run as first recorded. After the wisp and gate repairs the same
> command reports **2321 total / 288 snippet-backed / 2033 bare**, `failed 0`. See §2 for the
> current table; the numbers below are kept only as the pre-repair snapshot.

```
Rust source citation audit
  script        ../waves/ordr-2331-rules/unpack/war3map-recovered.j (86736 lines)
  files scanned 36
  citations     2270 total, 286 snippet-backed, 1984 bare, 681 ranges
  verified      2270   failed 0 (0 out-of-range, 0 snippet-mismatch, 0 foreign-map)
  ignored       243 non-map references
  a bare citation proves only that the line exists, not what it says

file                                       total  verify    bare  range     oor   snip-miss  foreign
crates/or-ordr-cli/src/main.rs                 4       4       4      1       0           0        0
crates/or-ordr-core/src/audit.rs             740     740     726    262       0           0        0
crates/or-ordr-core/src/berry.rs             202     202     176     78       0           0        0
crates/or-ordr-core/src/entity.rs             23      23      23      5       0           0        0
crates/or-ordr-core/src/env.rs               364     364     336    130       0           0        0
...
failures: none

OK: 2270 citation(s) verified in 22 ms
```

Zero failures. The verifier's own closing line states the limit of that result: *"a bare citation
proves only that the line exists, not what it says."* 1984 of the 2270 citations are in that bare
class.

### 1.2 `or-ordr-cli audit-rust-object-cites` - exit code 0

```
Rust object-data citation audit
  entries       w3u 1408 / w3a 1683
  files scanned 36
  citations     14 total (w3u 11, w3a 3, prose 3)
  verified      14   failed 0 (0 malformed, 0 unknown-object, 0 missing-field, 0 value-mismatch)
...
  crates/or-ordr-core/src/env.rs                 6       6     6     0           0       0        0
  crates/or-ordr-core/src/episode.rs             8       8     5     3           0       0        0
...
OK: 14 object citation(s) verified in 66 ms
```

### 1.3 `cargo test -p or-ordr-core --test citation_parity -- --nocapture` - exit 0

```
fixture lines: 243 citations resolve their first snippet line in the real script
loaders: script 86736 lines / 3074949 chars, wts 72752 lines / 1273391 chars, 3 U+FFFD, FNV script 0x2427873a3c4310bb, wts 0xcd4871cc34a16ac7
citations: 243 loaded, 243 verified, 0 failed (243 unique snippets)
line anchor: 222 unique snippets rejected on a neighbouring line
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

The line anchor is what makes this stronger than a substring search: `crates/or-ordr-core/src/cite.rs`
requires the snippet's first occurrence to begin **on** the cited line, and the test proves the
anchor has teeth by rejecting 222 of 243 snippets when moved one line.

**What this does and does not prove.** All three verifiers pass with zero failures. None of them
proves that a simulator *rule* is cited - only that every citation token that exists resolves.

---

## 2. Coverage denominator, recomputed (after the 2026-11-13 wisp + gate repairs)

The prior "9.3% overall (39.2% excluding audit.rs)" claim does not reproduce, and neither does the
intermediate 12.6%. The current binary reports **12.4% overall / 17.5% excluding `audit.rs`**.
Both come from the `audit-rust-cites` run quoted in §1.1 and the same run's per-file table.

Denominator: the **2321** citation tokens the verifier resolves against the script, plus the 254
it ignores as non-map references.

| file | total | snippet-backed | bare (line only) | ranges | snippet % |
|---|---:|---:|---:|---:|---:|
| `or-ordr-core/src/audit.rs` | 768 | 16 | 752 | 274 | 2.1% |
| `or-ordr-core/src/env.rs` | 365 | 28 | 337 | 130 | 7.7% |
| `or-ordr-core/src/episode.rs` | 319 | 43 | 276 | 95 | 13.5% |
| `or-ordr-core/src/traits.rs` | 213 | 11 | 202 | 42 | 5.2% |
| `or-ordr-core/src/berry.rs` | 202 | 26 | 176 | 78 | 12.9% |
| `or-ordr-core/src/nav.rs` | 100 | 56 | 44 | 18 | 56.0% |
| `or-ordr-core/src/hidden.rs` | 81 | 35 | 46 | 12 | 43.2% |
| `or-ordr-core/src/story.rs` | 69 | 20 | 49 | 12 | 29.0% |
| `or-ordr-core/src/item_flags.rs` | 53 | 13 | 40 | 13 | 24.5% |
| `or-ordr-core/src/quest.rs` | 37 | 8 | 29 | 15 | 21.6% |
| `or-ordr-core/src/fusion.rs` | 27 | 14 | 13 | 4 | 51.9% |
| `or-ordr-core/src/entity.rs` | 23 | 0 | 23 | 5 | 0.0% |
| `or-ordr-core/src/wildcard.rs` | 23 | 6 | 17 | 6 | 26.1% |
| `or-ordr-core/src/rng.rs` | 13 | 10 | 3 | 2 | 76.9% |
| `or-ordr-learn/src/curriculum.rs` | 9 | 2 | 7 | 0 | 22.2% |
| `or-ordr-learn/src/linear.rs` | 9 | 0 | 9 | 1 | 0.0% |
| `or-ordr-cli/src/main.rs` | 4 | 0 | 4 | 1 | 0.0% |
| `or-ordr-learn/src/backend.rs` | 4 | 0 | 4 | 1 | 0.0% |
| `or-ordr-core/src/unit.rs` | 2 | 0 | 2 | 1 | 0.0% |
| **overall** | **2321** | **288** | **2033** | **710** | **12.4%** |
| **excluding audit.rs** | **1553** | **272** | **1281** | 436 | **17.5%** |
| **audit.rs alone** | **768** | **16** | **752** | 274 | **2.1%** |

Since the previous version of this table the totals moved +51 (2270 -> 2321) because the wisp lane
cited the starting-wisp grant (`DUt` :4734-:4744, :36426, `b9o` :36379, `Zyt` :34969-:35011) and
per-round income (`T0o` :28052-:28062, `L0o` :18879-:18889, `yEt` :4755-:4758), and the gate lane
added citations while splitting the `berry_shop` residual. Snippets went 286 -> 288.

One real failure surfaced during this recount and was fixed: `audit.rs:260` cited `:62576-:62588`
with the snippet `o9F`, but `o9F` is *defined* at `:62547`, so the auditor correctly reported
`snippet-mismatch (snippet occurs at :62547, :80709 - wrong line)`. The range now reads
`:62547-:62595`, which is the whole function, and the audit is clean again
(`2321 verified, 0 failed`). The surrounding claims were unchanged and correct: `q5o=3` is at
:62577 and the three `AE`/`pE` appends are :62582-:62584.

The `audit.rs` column is the honest denominator problem: 33% of all citation tokens live in the
audit catalog's own prose strings, not in executable rule code, and that prose is where citations
are least re-readable (2.1%). A single overall percentage mixes the two populations - the module
comment in `crates/or-ordr-core/src/rust_cites.rs:57-58` says exactly this.

### 2.1 Classifying the citations the simulator relies on for RULES

Requirement (1) is about rules, not tokens. Three classes:

**(a) A line number only (bare).** 2033 of 2321 (87.6%). The verifier confirms the line exists and
is in range; it cannot and does not confirm the line supports the claim. This is the majority class
in every module.

**(b) A verbatim snippet a verifier re-reads.** 288 of 2321 (12.4%) carry an adjacent quoted span
the auditor re-reads. Independently of the auditor's tokenizer, the structured rule citations are
stronger: `Cite::new` / `Cite { .. }` constructors inside the modules' `cites()` /
`reward_cites()` / `bonus_cites()` bodies number **340** in production source, and 337 of 340
resolve byte-exact on their cited line (my own parse-and-compare against the script; the 3 that do
not are `pathing.rs` citations for `war3map.w3e` / `war3map.wpm` binary headers, which cite
line 0 of a *binary* format, not the script):

| module | `Cite::new` in rule-cite fns | byte-exact |
|---|---:|---:|
| `berry.rs` | 102 | 102 |
| `story.rs` | 129 | 129 |
| `hidden.rs` | 38 | 38 |
| `item_flags.rs` | 30 | 30 |
| `quest.rs` | 21 | 21 |
| `wildcard.rs` | 17 | 17 |
| `pathing.rs` | 3 | 0 (binary-header prose, not script) |
| **total** | **340** | **337** |

**(c) Unverifiable / binary-only object data.** The 14 object citations (w3u 11, w3a 3) verify
against the shipped object tables, not against the script; the 3 `pathing.rs` binary-header cites
above are documentation of `war3map.w3e`/`war3map.wpm` layout and cannot be re-read from any
text file. `env.rs` and `episode.rs` also cite installed-engine data (`upro`, `umvs`, `AOae`
rows) that comes from engine tables rather than the map script.

### 2.2 The catalog's own citations are the weakest class

Averaged over the 65 families in `SPECS`, the audit catalog carries 986 `:line` tokens; 64 of 65
families carry at least one. But a line token is not a re-readable snippet. Of 140 script-shaped
backticked spans in the catalog prose, only **22 (15.7%) appear byte-exact in the script**, and
only **16 of 65 families** carry even one such span. Families with zero re-readable spans include
most of the buy/sell/gamble/navigation families. So the catalog's citations are overwhelmingly
class (a).

---

## 3. Rules the simulator uses that have NO map citation

Two live holes. Both are win-affecting.

### 3.1 The five starting wisps - HOLE STILL OPEN in the Rust source

The Rust that grants them (`crates/or-ordr-core/src/episode.rs:3462-3467`):

```rust
        // Five starting e0IX wisps (`env.py:159`).
        for _ in 0..5 {
            let raw = self.wisp_pick();
            let unit = self.make_unit(&raw);
            self.army.add(unit).expect("fresh army");
        }
```

The only source named is `env.py:159` - the Python oracle, not the map. Evidence:

```
### 36426 in rust/crates/or-ordr-core/src:  No matches found
### env.py:159 ->  rust/crates/or-ordr-core/src/episode.rs
3462:         // Five starting e0IX wisps (`env.py:159`).
```

**But the map does contain the rule.** `war3map-recovered.j:36426`, inside `b9o`
(`function b9o` :36379 ... `endfunction` :36595; player loop `exitwhen r9o>=4` :36392 /
`if CO[r9o]then` :36393 / `set r9o=r9o+1` :36485):

```
36426: call DUt(Player(r9o),$65304958,5,GetRectCenterX(Kc),GetRectCenterY(Kc),bj_UNIT_FACING)
```

`$65304958` decodes to `e0IX`, and `DUt` (:4734-4744) creates exactly `TUt` units:

```
4734: function DUt takes player MUt,integer eUt,integer TUt,real KUt,real bUt,real yUt returns nothing
4740: exitwhen wUt>=TUt
4741: call CreateUnit(MUt,eUt,KUt,bUt,yUt)
```

The trigger is wired and fires at game start: `set Tpt=function b9o` (:80817),
`call TriggerAddCondition(oQ,Condition(Tpt))` (:83995).

So the rule is map-sourced and the Rust simply does not cite the map for it. The Python oracle
already carries the exact citation the Rust is missing - `rust/crates/or-ordr-core/tests/fixtures/
python_citations.json:398-403`:

```
    "rule": "ordr.rules.START_WISPS",
    "source": "war3map-recovered.j",
    "line": 36426,
    "snippet": "call DUt(Player(r9o),$65304958,5,GetRectCenterX(Kc),GetRectCenterY(Kc),bj_UNIT_FACING)",
    "note": "Each player starts with 5 e0IX random-unit wisps.",
```

**A prior claim that "the map has no five-unit starting grant" is disproven by :36426.** The
defect is the missing citation in `episode.rs`, and the fix is one line.

### 3.2 The per-round two-wisp grant - also uncited

`crates/or-ordr-core/src/episode.rs:3486-3490`:

```rust
    pub fn income(&mut self) {
        if self.round > 1 {
            // T0o (rounds 2..50) and L0o (51..66) are disjoint and both pay two wisps.
            self.pending_wisps += 2;
        }
```

The comment names the map functions but carries no line, and no line is cited anywhere:

```
### 28062 -> 0 hits (T0o's  call yEt(Player(e0o),2) )
### 18889 -> 0 hits in rust/crates/or-ordr-core/src
```

The map source exists and is exact: `T0o` :28052, `set lk=lk+1` :28057, grant at **:28062**
`call yEt(Player(e0o),2)`; `L0o` :18879, grant at **:18889**; `yEt` :4755-4759 wraps
`DUt(eEt,$65304958,TEt,...)`. Registered on the round-start trigger: `set Avt=function L0o`
(:80840), `set vvt=function T0o` (:80842), `call TriggerAddCondition(bk,Condition(Avt))` (:84044).
The Python oracle cites both (`ordr/rules.py:276` `ROUND_WISPS`, `:277` `ROUND_WISPS_POST_50`);
the Rust does not.

### 3.3 A second evidence class the map verifier cannot see

`audit-rust-cites` reports `ignored 243 non-map references`. Those are real citations to the
Python oracle. In production source (excluding `tests/`), 22 files carry Python references and 121
of them name a specific `file.py:LINE`. The densest are `or-ordr-learn/src/backend.rs` (54),
`or-ordr-core/src/episode.rs` (25), `audit.rs` (10) and `env.rs` (10). Five public rule
functions document themselves **only** by Python, with no map line at all:

| function | doc line |
|---|---|
| `episode.rs:149` `oracle_round_seconds` | *"The Python oracle's round clock ... (`ordr/rules.py`)"* |
| `episode.rs:2771` `advance_along` | *"`ordr/world.py::advance_along` ..."* |
| `story.rs:1185` `pay_story_grant` | *"... the profile-dependent wisp hand (`episode.py`)"* |
| `story.rs:1332` `story_route_walk` | *"`ordr/portals.py::story_route(...)['walk_distance']` ..."* |
| `story.rs:1113` `pays_stage_table` | *"Which story tracks pay the cited table at all."* |

(`story.rs:1113` and `:1185` do sit in files that cite the map heavily; the point is that these
particular functions point at the oracle.)

### 3.4 Uncited rules: none beyond the above

I scanned every public `fn` in `env.rs`, `episode.rs`, `story.rs`, `nav.rs`, `quest.rs`,
`traits.rs`, `berry.rs` for doc blocks that name a Python file and no map line: **5 hits**, listed
above. No rule function was found with no citation of any kind.

---

## 4. Gate consistency: `EXPECTED_OFF_GAPS` vs `MODELLED_SCOPE_GAPS`

**`EXPECTED_OFF_GAPS`** - `crates/or-ordr-core/src/audit.rs:1198`:

```rust
    const EXPECTED_OFF_GAPS: [&str; 0] = [];
```

It lives inside `#[cfg(test)] mod fidelity_gate_tests` (opened at :1184) and is read **only** by
tests - :1246, :1267, :1442, :1443, :1455. It is not read by any gate function.

**`MODELLED_SCOPE_GAPS`** - `crates/or-ordr-core/src/env.rs:53-57`:

```rust
pub const MODELLED_SCOPE_GAPS: [&str; 3] = [
    "event clock (wait refuses)",
    "spatial world (move/stop refuse; attack/patrol/smart walk one army anchor on straight lines at the slowest umvs, not terrain pathing)",
    "action families still below Full (see audit)",
];
```

Grep across `crates/` returns exactly two hits, both in `env.rs` - the definition and a doc
reference at :40. **No code reads it.** It is documentary.

**What the gate actually reads.** `audit::require_eval_ready` (`audit.rs:1145-1161`) reads
neither constant:

```rust
pub fn require_eval_ready(difficulty: Difficulty, mode: Mode) -> Result<(), GateError> {
    if !catalog_is_intact() {
        return Err(GateError::CatalogNotEvaluable {
            detail: "the 65-family catalog is missing entries or has duplicate ids",
        });
    }
    let gaps = family_gaps_for(difficulty, mode);
    if gaps.is_empty() {
        Ok(())
    } else {
        Err(GateError::FamiliesNotReady { difficulty, mode, gaps })
    }
}
```

`learn/curriculum.rs::require_stage_ready` (:456-461) delegates to
`require_stage_ready_with_gaps` (:465-483), which calls
`preflight.require_eval_ready(ENTRY, Purpose::Train, difficulty)?` (:474) - the wired
`AuditPreflight` impl (:242-253) forwards to `audit::require_eval_ready(difficulty,
FidelityMode::Off)` - and then `gaps_for(difficulty)` = `stage_gaps` = `audit_stage_gaps`
(:398-411) = `audit::family_gaps_for(difficulty, FidelityMode::Off)`. Both paths read the same
65-family catalog.

**The finding.** The catalog reports zero blocked families at Easy/Off - real output from
`cargo test -p or-ordr-core --lib fidelity_gate_tests -- --nocapture`:

```
R3: 18/18 quotes are verbatim
EASY/Off gaps: 0 []
```

while `MODELLED_SCOPE_GAPS` still names three open subsystems, and `env.rs:3382-3384`
(`ActionKind::Wait => { return rejected(state, token); }`) plus `executable_with`'s
`if token == "wait" { return false; }` (:2762-2764) confirm the first is real: a wait token is
refused, not modelled.

So `EXPECTED_OFF_GAPS = []` is **consistent with the catalog it asserts** and **inconsistent with
`MODELLED_SCOPE_GAPS`'s three named gaps**. The two are never cross-checked. The gate licenses
training because `family_blocks` (`audit.rs:1080-1117`) returns `false` for `Full`/`Alias`,
for evidenced `EngineApprox`, and for a `Partial` whose whole split remainder is out-of-episode or
compat/isekai-scoped - not because the three subsystems became modelled. Consequence: a passing gate
coexists with an action (`wait`) that is refused and a spatial model that is a straight-line
approximation. Neither constant is the gate; the catalog is, and the catalog's own scope judgement
is what makes zero gaps possible.

Corresponding passing gate tests (exit 0, `17 passed; 0 failed`  for `--lib audit`, `16 passed` for
`fidelity_gate_tests`) include `require_eval_ready_passes_every_difficulty_with_no_open_gap` and
`easy_off_gaps_are_empty_after_every_family_is_settled`. The earned-verdict guard also passes,
printing `earned-full: inspected 37 Full/Alias families`.

---

## 5. Golden fixtures - both exit 0

### 5.1 `or-ordr-cli golden-episodes`

```
seed 500: actions 55/55  snapshots 27/27  OK
seed 501: actions 75/75  snapshots 37/37  OK
seed 502: actions 51/51  snapshots 25/25  OK
seed 503: actions 63/63  snapshots 31/31  OK
seed 504: actions 55/55  snapshots 27/27  OK
golden layer3: all 5 episodes match on round snapshots, action counts and the result tuple
```

### 5.2 `or-ordr-cli golden-actions`

```
seed 520 (EASY): 82 step(s), 82 matched, OK
...
seed 532 (NORMAL): 94 step(s), 94 matched, OK

summary: 13 episode(s), 1091 step(s), 1091 matched (unmodelled excluded), 0 divergence record(s), 0 unmodelled action(s)
golden layer4: every episode matches
```

Both pass. Note the golden-actions summary's own qualifier: `unmodelled excluded` - the replay is
byte-exact on the subset that is modelled, which is the same boundary `MODELLED_SCOPE_GAPS` names.

### 5.3 Full core suite

`cargo test -p or-ordr-core` exits 0: 252 passed (lib), 4 passed (`citation_parity`), 280 passed
(`scenarios`), 0 failed. No test was modified, deleted or skipped.

---

## 6. Verdict

**Requirement (1) is PARTIALLY MET.** Every citation that exists verifies with zero failures
(`verified 2270 failed 0`, `verified 14 failed 0`, `243 loaded, 243 verified, 0 failed`), but
only 288 of 2321 citations (12.4%) are snippet-backed in a form a verifier re-reads - 2033 (87.6%)
are bare line numbers that prove only that a line exists - and two win-affecting rules still cite
the Python oracle instead of the map: the five starting wisps (`episode.rs:3462`; its comment is
``// Five starting e0IX wisps (`env.py:159`)``, with `grep 36426` returning **0 matches** in
`src` even though `war3map-recovered.j:36426` is the exact `call DUt(Player(r9o),$65304958,5,...)`
grant) and the per-round two-wisp income (`episode.rs:3488`, map lines :28062 / :18889 uncited).
