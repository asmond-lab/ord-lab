# `move_stop` residual closure

Family: `move_stop` (`rust/crates/or-ordr-core/src/env.rs` action space, `episode.rs` order model,
`unit.rs` per-unit stations). Reconciled against
`waves/ordr-2331-rules/unpack/war3map-recovered.j` (recovered script, 1-based lines). Every claim
below names the line it rests on; the line text is quoted verbatim where the claim is a rule.

## Classification rule

| class | meaning | consequence |
|---|---|---|
| (a) | map rule that affects episode outcome | implement in the port, pin with a test |
| (b) | engine behaviour (war3, not the map) | register the engine-external source; family becomes `EngineApprox` |
| (c) | no episode effect, or no source exists | `out-of-episode`, with the line proof plus a test pinning it |

## Verdicts

| # | residual | class | evidence | pinning test |
|---|---|---|---|---|
| 1 | wpm/w3e pathing grid (walkability, cliff separation) | (b) | `war3map.wpm` 768x768 grid, `war3map.w3e` 193x193 tilepoints, 0 ramp tilepoints; engine-external block below | `pathing::the_grid_matches_the_measured_census`, `pathing::the_walk_ok_cells_form_98_components_and_four_lanes_of_7948` |
| 2 | engine collision-driven crossing of connected components | (b) | same grid: `Sc -> hc` and `Oc -> lc` both `None`; no map rule joins them | `pathing::the_four_measured_legs_are_the_grid_numbers` |
| 3 | combat half: acquisition / `patrol` / `smart` | (b) | map issues `patrol` **0** times (`grep -c -i patrol` = 0); the only `GetIssuedOrderId` reads are `:6050`, `:6053`, `:10812`, `:23586`, `:58247` | `clock::lane_combat_has_no_order_id_consumer_and_the_map_never_patrols` |
| 4 | per-unit positions (`move:<uid>` / `stop:<uid>`) | **(a)** | map-side: `:81241` `set Dc=Rect(-5024.,5600.,-4896.,5664.)` is one station; a per-unit order needs one station per unit. Solved this lane in `unit.rs` | `pathing::two_units_at_different_positions_walk_the_same_polyline`, `pathing::a_zero_speed_unit_does_not_move`, `pathing::the_remaining_polyline_shrinks_until_the_order_completes` |

Residual 4 was the only action-space gap. It is **(a)**: no engine behaviour is missing, the port
simply kept one `EpisodeState::army_xy` (`episode.rs:2812`) and let every unit share it. That is a
model gap in Rust, not a rule missing from the map, so it is closed by adding state and a pure walk
(`unit::Attacker::position`, `unit::advance_positions`) rather than by registering an engine source.

Residuals 1-3 are unchanged and stay (b). They are engine behaviour, so the family does not become
`Full` on this lane's evidence; residual 4 removing the (a) row is what the note records.

## Residual 1/2 - pathing and crossing: (b)

The map's own grid is measured, not assumed:

- `war3map.wpm` parses to 768x768 = 589,824 cells, 114,332 walkable at `NO_WALK = 0x02`
  (`pathing.rs`, `PathGrid::load`), with the real `w3e` origin `ox = -12800`, `oy = -13312`.
- The walkable cells form 98 4-connected components; the top four are 7,948 cells each - the four
  lanes. `lc` (`:81242`) and `Sc` (`:81290`) share a lane component; `hc` (`:81294`) and `Oc`
  (`:81295`) share another; the two pairs are in *different* components.
- `war3map.w3e` parses to 193x193 = 37,249 tilepoints and the ramp flag `0x10` is set on **0** of
  them, so no terrain rule joins the components the walk-ok grid separates.

What the port models: `pathing::path_cells(lc, Sc)` is a real 69-cell, 2,639.9-unit chain, and
`path_cells(hc, Oc)` is 41 cells / 1,399.3 units. What no Rust model can supply is the engine's
collision-driven crossing of the two remaining legs (`Sc -> hc`, `Oc -> lc` both `None`). That is
the (b) residual; it is not a rule error and no map line states a crossing.

### engine-external:war3map-wpm-pathing-grid

- URL: https://corepunch.github.io/open-realm/games/warcraft-3/file-formats/map/ (fetched
  2026-11-10 from this host, HTTP 200, 65,956 bytes)
- Verbatim (the `Pathing Map (war3map.wpm)` section, raw data): "A 2-bit-per-cell grid at 1/4 tile
  resolution. Each cell encodes walkability, flyability, buildability, and blight status. The
  Warcraft III pathfinder (`games/warcraft-3/game/g_pathing.c`) reads this map to determine which
  cells units can traverse."
- Residual it documents: walkability is a property of the map's own 2-bit cell grid read by the
  engine pathfinder, at 1/4 tile resolution - so a cell is walkable or not because of that grid,
  and the engine, not the script, decides how a unit crosses it.
- Residual it documents (verbatim, the sentence the Rust catalog carries): "walkability is the wpm
  2-bit-per-cell grid at 1/4 tile resolution read by the engine pathfinder: `pathing::PathGrid`
  parses that grid (768x768, 589,824 cells, 114,332 walkable at `NO_WALK=0x02`) and measures 98
  4-connected components, so two cited legs (`Sc -> hc`, `Oc -> lc`) have no chain and the crossing
  is an engine collision behaviour the port cannot derive from the map"
- Version risk: **version-silent**. The page documents the on-disk file format, not a Warcraft III
  patch, and states no engine version. It establishes the format and the engine reader, not
  Reforged navmesh/collision numbers; a later format revision could add cell bits, which is why the
  port pins the six observed flag values instead of assuming them.

Corroborating, secondary (grid geometry only): https://world-editor-tutorials.thehelper.net/pathmaps.php
(fetched 2026-11-10, HTTP 200, 25,249 bytes), verbatim: "Each pixel in the TGA file represents 32
grid units in the editor." That fixes the pathing-map resolution at 32 world units per editor grid
cell, which is the 4x the wpm's 1/4-tile cells imply.

## Residual 3 - the combat half: (b), closed as engine acquisition

`grep -c -i 'patrol' war3map-recovered.j` = **0**: the map never issues a patrol order. The five
`GetIssuedOrderId` reads are:

```text
:6050 if GetIssuedOrderId()==OrderId("stop") then
:6053 if GetIssuedOrderId()==OrderId("smart") then
:10812 set yR[SqF]=GetIssuedOrderId()
:23586 set yR[vqF]=GetIssuedOrderId()
:58247 set yR[jqF]=GetIssuedOrderId()
```

`:6050`/`:6053` sit inside the cast-effect body `AZt` and only set fly height / user data; the other
three are cast-clock captures. No lane-combat handler reacts to an order, so acquisition is engine
runtime and stays (b). The map's only own `stop` is the teleport snap
`:5204` `call IssueImmediateOrder(f9F,"stop")`.

The 0 `patrol` count is what the audit entry cites and what the family's combat residual rests on:
there is no order rule left to transcribe.

## Residual 4 - per-unit positions: (a), solved this lane

Before: one anchor, `episode.rs:2812` `pub army_xy: (f64, f64)`, walked by
`EpisodeState::advance_army_order` (`episode.rs:3720`) along `ArmyOrder::points` via
`advance_along` (`episode.rs:2771`). `env.rs:484` reported that single anchor as **every** unit's
`UnitObs.position`, so `move:<uid>`/`stop:<uid>` parsed (`env.rs:229`/`:234`, uid +
`MOVE_TARGETS`) but the dispatch refused them (`env.rs:3149`
`ActionKind::Move | ActionKind::Stop | ActionKind::Wait => return rejected(state, token)`). There
was no per-unit station for an order to move, so the action could not be expressed - an action-space
gap, class (a).

After (this lane, `unit.rs` only):

```rust
pub struct Attacker {
    // ...
    #[serde(skip)]
    pub position: (f64, f64),
}

impl Attacker {
    pub fn new_at(raw: impl Into<String>, dmg: i64, dice: i64, sides: i64,
                  cd: f64, rng: f64, position: (f64, f64)) -> Self;
    pub fn with_position(mut self, position: (f64, f64)) -> Self;
}

pub fn advance_positions(units: &mut [Attacker], points: &[(f64, f64)],
                         speed: f64, dt: f64) -> Vec<(f64, f64)>;
```

`advance_positions` walks each unit from **its own** station along the same polyline `advance_along`
uses (`crate::episode::advance_along` is `pub`, so it is reused rather than re-implemented), and
returns the army-wide remaining polyline computed from `points[0]` - i.e. the order's own clock is
unchanged. `speed == 0.0` or `dt == 0.0` moves nothing.

`position` is `#[serde(skip)]` exactly like `stun`: it is runtime-only, so no serialized episode
shape and no golden snapshot byte moves. `UnitObs.position` reads it (observation-only), which is
why the five compat goldens and 1,091 action goldens are byte-identical after this lane.

The test triple (`tests/scenarios/pathing.rs`, pure function, never `env`):

- `two_units_at_different_positions_walk_the_same_polyline` - two stations 5 units apart on one bent
  polyline end at different points, each exactly `speed * dt` of travel further, both still on the
  polyline; the returned army polyline is still measured from `points[0]`.
- `a_zero_speed_unit_does_not_move` - `speed = 0.0` and `dt = 0.0` both leave every station and the
  polyline untouched; an empty polyline moves nothing and does not panic.
- `the_remaining_polyline_shrinks_until_the_order_completes` - the returned polyline is monotone
  non-increasing in length, shrinks exactly once per waypoint reached (2), and ends as the single
  destination with every unit standing on it.

## What is still missing after this lane

The state and the walk exist; the env does not yet use them. The integration block in the lane
report names the three call sites (`env.rs:484`, the spawn sites in `episode.rs`, and
`advance_army_order`) plus the mask row. Until those land, `move:<uid>`/`stop:<uid>` are still
refused at `env.rs:3149`, so the family does **not** move to `Full` on this note alone - its
action-space residual is now solved in the model but not yet wired.
