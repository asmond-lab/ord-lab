import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

replacement_259 = (
    '            "out-of-episode (:6082-:6092 the treasure-locator sweep names every remaining '
    '`AE`/`pE` point to all players as a hint string, which changes no number the episode reads; '
    'pinned by test berry::the_ritual_payout_is_the_only_observable_effect): the 포네그리프 ritual '
    'is implemented end to end - `berry::ponegryph_admit` (:77108-:77160 check order), '
    '`ponegryph_duration` (:77152 50 s with a decoder, :77155 150 s without), `ponegryph_payout` '
    '(:6071-:6077 one berry per connected player under the `Pp` gate at :6069), '
    '`ponegryph_unlocked_after` (:6109 `jj` is spent on success), the region entry `ei` :81332 '
    'gated in `env::parse_glyph`, and the death abort `vao` :73979-:73998",'
)

replacement_262 = (
    '            "out-of-episode (:35344/:35360/:35380 the `aDo` grant arms; :84789/:84813-:84819 the '
    '`dE` kind column; pinned by test berry::skin_unlock_is_cosmetic_only): skin effect - the `Dlo` '
    'unlock is modelled and the `klo` frame refresh plus the `ft[]` ability stamp are cosmetic '
    'presentation with no gameplay value",'
)

changed = []
for index, new_text in ((258, replacement_259), (261, replacement_262)):
    lines[index] = new_text
    changed.append(index + 1)

io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("rewrote", changed)
