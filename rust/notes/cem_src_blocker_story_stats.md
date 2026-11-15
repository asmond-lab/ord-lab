# src/ defect: story_stats(14) panics once the Easy story is complete

**Not fixed here.** Reported, per the lane's rule that a `src/` edit stops and reports first.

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
