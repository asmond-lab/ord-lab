import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

new_line = (
    '            "out-of-episode (:62562-:62574 is implemented end to end in `env::open_treasure_box` '
    'and `EpisodeState::apply_one_piece_auras` - `up[p]` decrement, the ten-berry payout via '
    '`berry::one_piece_reward`, `A0KV` into `item_flags`, `A0KU` into `item_auras`, `A0KT`/`A0KS`/'
    '`A0KR` into `item_aura_extents`, `lp` into `a11s_level`, `Iv` into `iv`; the only thing left '
    'is the three extra treasure SPAWN POINTS (`q5o=3`, :62576-:62588) which append to the map\'s '
    '`AE`/`pE` hint list and change no number the episode reads, pinned by test '
    'berry::the_one_piece_reward_is_the_whole_zero_transition): 원피스",'
)

lines[259] = new_line

io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("rewrote 260")
