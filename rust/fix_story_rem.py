import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

travel = (
    '            "out-of-episode (:68981/:68984 the `hc` tag anchor, `:81290` `Sc` with no order '
    'site, and ordr/portals.py:149 straight_line_not_pathing; pinned by '
    'pathing::the_four_measured_legs_are_the_grid_numbers): story travel is a straight-line model '
    "by the oracle's own choice - `story::story_engage_seconds` divides the cited rect-centre "
    'distance (2,766.5159695063587 = `lc`->`Sc` 2,336.0 at :81242/:81290 plus `jc`->`Oc` '
    '430.5159695063587 at :81286/:81295) by the slowest `umvs`, and `path_cells` has 0 call sites '
    'in `episode.rs`; `STORY_SPLIT` is unreachable at Easy by map condition '
    '(ordr/episode.py:269 has no Easy key and :2102 tests membership in exactly that dict)",'
)

magic = (
    '            "out-of-episode (:5103-:5105 the stage hits arrive as `IncomingAttack::Piercing`/'
    '`Other` from `ua1t`, and the only `IncomingAttack::Magic` construction in executable code is '
    '`episode.rs:5130`, the `attacker_skill` trait-proc branch inside `RoundCombat::tick`, never a '
    'map ability cast; every other mention is a `match` arm, a `#[cfg(test)]` body or prose; '
    'pinned by story_combat::no_split_factor_sends_every_idle_unit_to_the_story): no map-sourced '
    'magic-damage source exists for `Def5`, so the level-scaled spell/Magic multiplier decoded in '
    '`story::apply_a04q` cannot be exercised by any map cast",'
)

start = next(i for i, l in enumerate(lines) if "story travel is a straight-line model" in l)
end = next(i for i, l in enumerate(lines) if "no map-sourced magic-damage source" in l)
lines[start] = travel
lines[end] = magic
io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("story", start + 1, end + 1, "quotes", travel.count('"'), magic.count('"'))
