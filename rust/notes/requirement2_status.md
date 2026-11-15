# Requirement (2): scenario tests assert the map's actual numbers

Re-measured 2026-11-13, after the wisp/gate repairs and the citation fix.

## The measurement

```
$ cd rust && cargo test --release -p or-ordr-core --test scenarios
test result: ok. 282 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

**282 tests, 0 failed, 0 ignored.** The "0 ignored" is the load-bearing part: every map-dependent
test in this target skips with a message when the unpack is absent (`ORDR_UNPACK`), so a suite
that silently skipped would report `0 passed, N ignored`. It reported 282 passed, which means the
unpack at `waves/ordr-2331-rules/unpack/` was present and every assertion actually ran.

## What the 282 cover

27 modules under `tests/scenarios/`, each asserting values re-derived from the map rather than
copied:

| area | what is pinned |
|---|---|
| `fusion` | recipe rows, the `usable()` gate, the 225,000 / 200,000 gold totals, the 25 hex-`fj` rows, `IFCT` inflation, `CHCT`/`SKPT`/`RMAX` |
| `upgrades` | `war3map.w3q` rows, `next_cost`, `can_research`, the MSF cascades, 28 start levels, the `A5t` line-tech table |
| `units` | the `w3u` weapon rows (`h011`/`h05P`/`h08A`), base-SLK rows, armor and A11S curves, round/boss id tables |
| `clock` | `round_seconds`, per-difficulty line limits, the `.5 s` spawn budget, the evolution timer (101st `0.02 s` callback), the 32-member `hQ` pool |
| `nav` | `alo_roll` draw sequences, KC mana, the round-24 timeout, A0II, the royal proc, bounty pity, unique dig, alchemy ingredients in script order |
| `story`/`story_combat`/`story_rewards` | stage HP, the deadline chain, and every bonus value re-derived from its cited line |
| `berry`, `hidden`, `item_flags`, `quest`, `quest_swap`, `wildcard`, `traits`, `a0ii`, `kc_cast`, `kc_casts`, `resources`, `autonomous_actions`, `entity`, `pathing`, `unique_dig`, `wiring` | per-module cites and the values they name |

Every assertion names its source as `war3map-recovered.j:LINE`, a `war3map.w3q`/`w3u` rawcode +
field, or the Python test it was ported from.

## The limit of this evidence

These tests prove the simulator's constants and closed-form functions match the cited lines. They
do **not** prove the end-to-end episode behaves as the map does - that is requirement (3)'s job, and
that is where the honest number is still 0/100. A green scenario suite is necessary evidence for
requirement (2) and is not evidence of a working policy.

Two tests are structural rather than numeric, and are labelled as such in their own docstrings:
`wildcard::every_module_cite_verifies_on_its_cited_line` and
`story_rewards::every_bonus_citation_verifies_and_rederives_the_row` re-read citations through the
auditor. They are stronger than a line-exists check (they re-derive the value) but they are not
independent of the citation the code carries.
