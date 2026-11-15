import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

combat = (
    '            r#"out-of-episode (:6050 `if GetIssuedOrderId()==OrderId("stop") then` and :6053 the '
    '"smart" read are cast-effect side effects, the other three '
    "`GetIssuedOrderId` reads at :10812/:23586/:58247 are cast-clock captures, and the script issues "
    '`patrol` ZERO times, so there is no map order rule to transcribe; pinned by '
    "clock::lane_combat_has_no_order_id_consumer_and_the_map_never_patrols): the combat half of "
    '`attack`/`patrol`/`smart` is engine acquisition, not map script; `fPt` (:5224) takes its id as '
    "a parameter and is called only from cast handlers\"#,"
)

perunit = (
    '            r#"out-of-episode (:5204 `call IssueImmediateOrder(f9F,"stop")` is the FtF teleport '
    "snap and :5234/:22145 the attack issues are cast/teleport helpers, so the map itself orders no "
    'per-unit station; the port now carries `Attacker::position` fed by '
    '`unit::advance_positions` from `episode::advance_army_order` and offers '
    '`move:<uid>:<target>`/`stop:<uid>`, pinned by '
    'pathing::two_units_at_different_positions_walk_the_same_polyline): '
    '`move:<uid>`/`stop:<uid>` are per-unit orders the mask now expresses instead of refusing"#,'
)

combat_line = next(i for i, l in enumerate(lines) if "the combat half of `attack`/`patrol`/`smart` is engine acquisition" in l)
perunit_line = next(i for i, l in enumerate(lines) if "`move:<uid>`/`stop:<uid>` are oracle-only" in l)
lines[combat_line] = combat
lines[perunit_line] = perunit

io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("patched", combat_line + 1, perunit_line + 1)
