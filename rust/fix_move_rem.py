import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

move_stop = (
    '            "out-of-episode (:68981 `GetRectCenterX(hc)` under the `SetTextTagText` at :68984 is '
    "a TEXT TAG anchor, and `Sc` :81290 has zero order sites, so the two broken legs `Sc -> hc` and "
    "`Oc -> lc` were never a travel path; the walk-ok grid is the engine's own 2-bit-per-cell "
    '`war3map.wpm` at 1/4 tile resolution read by the engine pathfinder, registered as '
    'engine-external for this family, and pinned by '
    'pathing::the_lane_can_walk_to_the_story_entry_but_not_to_the_exit): pathing is engine-side - '
    '`pathing::PathGrid` parses the 768x768 grid (589,824 cells, 114,332 walkable at `NO_WALK=0x02`, '
    "98 4-connected components whose top four are the lanes) and the port walks a straight line, "
    "which is the oracle's own model; per-unit positions are now `Attacker::position` fed by "
    '`unit::advance_positions` from `episode::advance_army_order`, so `move:<uid>:<target>` and '
    '`stop:<uid>` are offered by the mask and dispatched per unit",'
)

lines[504] = move_stop
io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("move_stop rewritten, quotes", move_stop.count('"'))
