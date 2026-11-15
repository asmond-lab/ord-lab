# TRAIN lane: CEM search on Easy

## Harness as it exists (read, not modified)

`cem_score` (`crates/or-ordr-learn/src/eval.rs:1272`) is the only fitness:

    wins/count + bonus*(1-0.85) + min(reach_raw,1)*0.85

where `bonus = bonus_of(reach*3 + strength) * 0.9`, `bonus_of(x) = x/(x+1)*0.9`,
`reach_raw = mean_rounds/41` cubed, and `strength` is a weighted sum of army/power,
deaths credit, line occupancy, strong units, demand, story stage, fusion count, high_made,
lumber gathered, quest counters, graduated and trait points. A single win (1.0) outranks the
whole bonus block (hard cap 0.9).

`run_cem` (`cem.rs:96`) is textbook CEM: sample `population` Gaussian candidates around
`mean` with `sigma`, score each, keep the best `elite_frac` (rounded, min 1), refit mean and
sigma from them (`sigma >= sigma_floor`), and return the **best vector ever scored**, not the
final mean.

## Two harness defects found (not modified)

1. `train --algorithm cem` defaults to `--backend bandit`: it searches against
   `BanditSim`, a three-armed toy, and still prints `cem trained on Easy ...`.
   `--backend ordr` is required to touch the map.
2. `run_cem_training` (`eval.rs:1525`) ignores `spec.seeds` for scoring and hardcodes
   `VALIDATION_BAND = 600..=619` as the candidate panel: "Score every candidate on the same
   fixed holdout band". That makes 600..619 a *training* set for this trainer, and leaves the
   promotion holdout contaminated for any checkpoint it produces.

Because of (2) I did not use `train` for the search. The driver calls the same library
pieces the trainer calls (`cem::sample_candidate`, `cem::refit`, `eval::cem_score`) with
the panel set to TRAIN seeds 2000.., keeping 600..619 untouched.
