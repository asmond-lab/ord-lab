import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

new = (
    '            "out-of-episode (:4070-:4077 `ScF` is `TriggerRegisterEnterRegion`, and `:83451` '
    '`call ScF(ei,gNt)` hands the engine a PER-ENTERING-UNIT dispatch over `ei` :81332; the port '
    'has one `army_xy` anchor, so `env::parse_glyph_admitted` gates the region correctly but the '
    'decoder is chosen by the mask rather than by whichever unit walked in - the engine owns that '
    'dispatch, pinned by test env::handler_tests::parse_glyph_needs_the_anchor_inside_region_ei): '
    '히든미션 is implemented end to end - `UO` is `EpisodeState::shared_missions` (7 hidden-target '
    'deaths via `HIDDEN_UO_MISSIONS`) plus the eighth body `lOF` (:58663), whose `Jp >= 2*SS+6` '
    'gate (:58667, `SS`=4 at :934) is charged by `hidden::treasure_walk` on each `AE`/`pE` find '
    '(:22707), fed by the treasure-map append (:62582-:62584); `iEt` (:7695) unlocks the glyph, '
    '`env::parse_glyph` runs `berry::ponegryph_admit` and the channel, and '
    '`env::finish_glyph_channel` pays `Aao` (:6060-:6078) and spends `jj` (:6109)",'
)

lines[494] = new
io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("rewrote 495, quotes", new.count('"'))
