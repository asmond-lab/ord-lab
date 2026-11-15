# Design: in-round decision stepping (time/space) — refactor of current round combat (2026-11-08 KST)

Status: DESIGN ONLY (no code). Grounded in the current tree; does not change the approved direction.

## What exists (actual code)
- `ordr/episode.py::simulate_round_combat(ctx)` (~line 1038) already runs an internal clock: `length=round_seconds(r)`,
  `t` advanced by `ctx.dt` (env `reset(dt=0.1)`), spawns appended every `SPAWN_TICK`, lane units carry a path
  parameter (`pos_at(u[3])`), attackers loop per unit with cooldowns, boss/story/aura handling, loss check.
- `EpisodeEnv._advance()` calls it once per round, so the policy only acts at round boundaries
  (`attack_in_range_lane: folded_into_advance`).
- Damage per attacker is computed by unit TYPE (`unit_dps(raw)`, `trait_procs(rank=1)`); no per-attacker ability
  levels, positions of own units, or orders.

## Refactor (no fake ticks)
1. Split `simulate_round_combat` into `begin_round(ctx) -> RoundState` (spawn list, boss, story setup — run ONCE),
   `run_until(state, t_stop)` (the existing while-loop body, unchanged maths), `end_round(state)` (rewards,
   loss, income — run ONCE). Invariant test: begin+run_until(length)+end == current function, bit-identical on
   TRAIN seeds 1000–1004 (transition parity), so rewards/spawns are never repeated.
2. Decision points are EVENTS, not a fixed 1 s: next spawn tick (`SPAWN_TICK`), boss spawn, round end,
   unit death/creation, and an upper bound derived from the map's periodic timers (e.g. the 1.0 s story timers
   `TimerStart(...,1.,true,...)` and the 0.25 s damage-tracker timers) — chosen per state, logged in provenance.
3. Per-attacker state: `Attacker` gains `abilities: dict[raw->level]`, `order`, `location` (lane slot / story /
   portal-transit), so trait use (60 map entries, `ordr/trait_use.py`) can change ONE unit's ability levels and
   combat reads them (requires `skills.py` to look up rank per attacker instead of `trait_procs(1)`).
4. Unit-set commands as policy actions: `cmd:<order>:<unit-set-id>` with sets defined by observable attributes
   (raw, location, tier) — `lane_hold`, `story_portal` (user-observed: attack immediately after portal; must be
   re-positioned on return), `return_lane`. Pathing: only map rect/portal coordinates already cited
   (`portals.py`); straight-line walk at `umvs` stays an explicit assumption track; terrain/collision unknown.
5. Native auto-attack stays native inside `run_until`; no auto-plan/teacher in the policy path.
6. Observation adds in-round time, lane occupancy, boss HP fraction, per-location army summary, trait points.

## Verification gates
Transition parity test (step 1) before any new behaviour; invalid in-round action atomicity; per-attacker trait
effect tests vs cited w3a tooltip numbers; manifest coverage update. No training until gates pass.
