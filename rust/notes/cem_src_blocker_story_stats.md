# src/ defect: story_stats(14) panics once the Easy story is complete

**Fixed 2026-11-18** - see [Fixed](#fixed-2026-11-18) at the end. The report below is kept as it
was written.

## Symptom

Any candidate that clears story stage 12 (`n00B`) panics on its next observation:

    thread 'unnamed' panicked at crates/or-ordr-core/src/episode.rs:3664:19:
    index out of bounds: the len is 14 but the index is 14

This aborted CEM generation 2 of my Phase D run (`scratch/train/run_d/stderr.log`).

## Minimal reproduction (no src/ edit)

    scratch/train/cem_driver (mode `panic_repro --seed 2000`)

    after reset: story_stage=0 story_rv=1 status=Running
    set story_stage=14 story_rv=14; calling Sim::observe()
    thread 'main' panicked at ...episode.rs:3664:19: index out of bounds: the len is 14 but the index is 14

## Exact path

1. `episode.rs:3828` (stage 12 completion, Easy branch): `self.story_stage = 14;`
   with `self.story_rv += 1` already applied at `:3813`, so `story_rv == 14`.
2. Next `Sim::observe` -> `backend.rs:197`: `story_stage: f64::from(state.story_rv...)`.
3. `backend.rs:210` inside `story_hp_fraction`:
   `state.story_stats(usize::try_from(state.story_rv.max(0))...)` -> `story_stats(14)`.
4. `episode.rs:3664`: `let raw = STAGES[index].unit;` on `pub const STAGES: [Stage; 14]`
   (`story.rs:86`), valid index 0..=13.

`EpisodeState::reset` (`episode.rs:3327`) also sets `story_stage = 14` but leaves
`story_rv = 0`, which is why the very first observation is safe.

## Why it blocks training, not just one run

Story stage 9 grants `e01a: 1`, and `h04S` - the single ingredient every TR01..TR30
recipe needs - has no other source. A policy that actually uses the top-tier branch must
complete stages 0..12, so it must hit this panic on the observation right after stage 12.
The top-tier route is therefore unmeasurable end-to-end until `story_stats` handles
`index == STAGES.len()`.

## Suggested fix (not applied)

`story_stats` should return `(0.0, 0.0)` for `index >= STAGES.len()`, matching
`story_hp_frac`'s own "story not live" convention; or `story_hp_fraction` should clamp
`story_rv` to `STAGES.len() - 1` before the lookup, or return 0.0 when
`story_stage >= 14`. Which one is right depends on what the map does after stage 12;
the oracle's `_story_live` (`ordr/env.py:1108-1120`) is the authority and should be
re-read before choosing.

## Fixed (2026-11-18)

The oracle answers the last question directly, so both halves are now pinned to it:

    k = int(getattr(live, 'story_k', 0))
    if k >= len(ep.STORY):
        return k, 0.0                      # ordr/env.py:1113-1115
    ... float(hp) / ep.story_stats(k, self.difficulty)[0]

`story_k` is the **live stage index**, not the `rv` counter: the episode writes it at the stage
spawn (`ordr/episode.py:2037 self.story_k = ctx.story_k`, then `:2327
story_hp, story_arm = story_stats(self.story_k, difficulty)`), and every story site guards with
`story_k < len(STORY)` (`:2102`, `:2182`, `:2318`). So `k >= len(STORY)` is the cleared story and
the fraction is `0.0`, and the denominator is the body the HP belongs to.

1. `EpisodeState::story_stats` is total: `index >= STAGES.len()` answers `(0.0, 0.0)`, which is what
   every caller already reads as "no bar" (`story_threshold_met` returns `false`).
2. `or-ordr-learn`'s `story_hp_fraction` divides by `story_stage` (the live index) instead of
   `story_rv`. Besides the panic at the end, `rv` is one ahead of the live stage, so the old code
   measured the live body's HP against the **next** stage's bar - a wrong denominator from stage 0
   until the last kill. The observation's `story_stage` field is still `rv` (the counter the map's
   round-35 deadline compares, `linear.rs`'s `/14.0`), because that is what it has always meant.
3. `rust/crates/or-ordr-learn/tests/story_observation.rs` pins the cleared story, the live-stage
   denominator and the `off` track.

Trigger: `train-bc-then-mlp` run `44212174826` (Easy/isekai, first official warm-start) panicked in
`collect_rollouts -> Sim::observe -> story_hp_fraction` on the observation after its BC epochs.
