# Post-snapshot delta: oracle golden vs. final Python tree

The oracle was generated at **2026-11-10 10:37** from the sources pinned in `freeze.json`
and now belongs to `golden.json` alone. Python is retired once the Rust port passes; the
tree kept moving afterwards, so this file records the gap between the two. It is the Rust
to-do list beyond byte-parity: **match `golden.json` first, then implement these deltas.**

Snapshot manifest: `snapshot.json` (final archive, 37 files, 12,503 LOC).
Provenance manifest: `freeze.json` (36 present files, 12,412 LOC; `ordr/rule_check.py` absent).
Byte-exact frozen copies of the six drifted modules: `frozen_sources/ordr/` (hashes equal
`freeze.json`), so the golden's inputs survive independently of `ordr/`.

Each delta below was produced by diffing the frozen module against the current one, not by
guessing from commit messages. The frozen copies are the `*.pre_step43_*` backups in `ordr/`,
which hash-match `freeze.json` exactly.

| file | frozen sha256 (12) | current sha256 (12) | one-line delta |
| --- | --- | --- | --- |
| `ordr/env.py` | `f82c62cea85d` | `19d8e4fbe342` | `wildcard_board` support: import, 32 `wildcard_board:<raw>` mask keys, a `wildcard_board:` step branch that clones a board raw, and the `spend_wildcard` guard now accepts board targets; reroll caster-death comment expanded. |
| `ordr/episode.py` | `4ca36d454029` | `060136de417c` | Unit-data sentinels `UA1R_MISSING=0.0` / `UA1B_MISSING=0` plus `missing_weapon_fields()` registry (same numbers as the old `or 0` fallback); new A25 assumption, A23 wording, `lCF` docstring line cites. |
| `ordr/navigation.py` | `06a688bfd87c` | `3273f48761c2` | `navi:UPo:2` status `partial` -> `full`; its residual text becomes "Player(7) Hv board from USF modelled as `wildcard_board:<raw>`". |
| `ordr/linear_policy.py` | `851f1bc97ee1` | `3aab1cbc00e4` | `wildcard_board:` is a legal action, has a priority slot (7, 1000+board index), and counts as `wild` in the feature vector (board clones do not look up an owned unit). |
| `ordr/game_clock.py` | `44d87c0db241` | `740d2edb6abc` | `cast_spec` maps `wildcard_board:` to the same `('A09C','wW')` key as `wildcard:`, so both share A09C's 5.0 s cooldown. |
| `ordr/action_audit.py` | `bdfb4d78c63d` | `630b295f787f` | `normalize` recognises `wildcard_board:<raw>`; `wildcard` joins `STEP38_CLOCK_FAMILIES`; new `ADVANCE_ENGINE_EXTERNAL` table; `wildcard` and `advance` relabelled `partial` -> `engine-approx`; reroll / quest_reroll_slot reasons extended. |

## Golden impact (measured, not assumed)

`python rust/oracle/golden.py --check-layers`:

- `layer2` - OK, 0 differences.
- `layer3` - OK, 0 differences (seeds 500-504, 96 actions).
- `layer1` - 6 differences, all inside `action_families`:
  - `advance` fidelity `partial` -> `engine-approx`, residual rewritten (action_audit).
  - `navi:UPo:2` fidelity `partial` -> `full`, residual removed (navigation).
  - `wildcard` fidelity `partial` -> `engine-approx`, residual rewritten (action_audit).

So exactly two modules are behaviour-changing on a golden-covered path, and only for the
layer1 label projection of three families:

- `ordr/action_audit.py` - the labels are fixture content (`golden.py` projects
  `stable_id`, `fidelity`, `remaining_unmodelled`), so the golden records the older labels.
- `ordr/navigation.py` - `CHOICES` supplies the `navi:*` family rows, so `navi:UPo:2`'s
  status is fixture content too.

Neither changes simulator number-crunching. The Rust port matches the golden's older
labels, then applies the new ones as an explicit, reviewed delta (Rust output must declare
which label set it emits).

`env`, `episode`, `linear_policy` and `game_clock` add or annotate the new
`wildcard_board:<raw>` action and the weapon sentinels. The golden's action list never
contains a wildcard, board, reroll or trait action, and `make_attacker` returns identical
values for absent fields, so layer2 and layer3 are untouched - proven by the byte-identical
reproduction above, not inferred from the diff.

## Rust to-do beyond byte-parity

1. Add the `wildcard_board:<raw>` action: mask (32 `Hv` raws from `wildcard_board.BOARD`),
   handler (CreateUnit at player start + holdposition, consume one A09C charge), legality
   (`world`/`spend_wildcard`), `game_clock` cast spec sharing A09C's 5.0 s cooldown.
2. Add `UA1R_MISSING`/`UA1B_MISSING` semantics (absent w3u field -> documented sentinel,
   never an inherited base-SLK value) and expose the missing-field registry.
3. Adopt the post-snapshot labels: `advance` and `wildcard` = `engine-approx`,
   `navi:UPo:2` = `full`, with `ADVANCE_ENGINE_EXTERNAL` evidence attached.
