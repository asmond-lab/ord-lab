# `story_portal` residual closure

Family: `story_portal` (`rust/crates/or-ordr-core/src/story.rs`, the story half of `episode.rs`).
Reconciled against `waves/ordr-2331-rules/unpack/war3map-recovered.j` (recovered script, 1-based
lines) and the frozen oracle `ordr/`. Every claim below names the line it rests on.

## Classification rule

| class | meaning | consequence |
|---|---|---|
| (a) | map rule that affects episode outcome | implement in the port, pin with a test |
| (b) | engine behaviour (war3, not the map) | register the engine-external source; family becomes `EngineApprox` |
| (c) | no episode effect, or no source exists | `out-of-episode`, with the line proof plus a test pinning it |

## Verdicts

| # | residual | class | evidence | pinning test |
|---|---|---|---|---|
| 1 | travel geometry (pathing vs straight line) | (b) | `ordr/portals.py:149` `'straight_line_not_pathing': True`; map grid is engine-side, 98 walk-ok components | `story_combat::the_route_is_the_map_rect_centres_and_measures_2766_5`, `pathing::the_walk_ok_cells_form_98_components_and_four_lanes_of_7948` |
| 2 | `Def5` magic-taken multiplier has no map ability cast | (c) | one `IncomingAttack::Magic` construction in all of `src/` (`episode.rs:5130`), inside the `attacker_skill` trait-proc branch; none from a map cast. Enumerated below | `story::tests::the_ramp_hits_the_published_anchors`, `story::tests::piercing_is_untouched_and_magic_scales`, `story::the_stage_body_applies_a04q_def1_and_def5` |
| 3 | `STORY_SPLIT` unit selection | (c) at Easy | `ordr/episode.py:269` `STORY_DEADLINE` = Hard/Hell/God/Nightmare only; `:2102` gates the split on `difficulty in STORY_DEADLINE` | `story_combat::no_split_factor_sends_every_idle_unit_to_the_story` |
| 4 | stage bodies, `A904`/`A04Q` level, rewards, round-35 deadline | (a) | `:34048` spawn, `:34051-:34052` / `:34067-:34068` level writes, `:62253-:62300` deadline | `story_combat::the_whole_chain_pays_the_python_total_on_easy`, `story_rewards::a_full_clear_pays_the_all_and_mvp_rows`, `episode::tests::round_35_deadline_eliminates_hard_and_up_only` |

## Residual 1 - travel: (b), and the model is the oracle's own choice

The port does **not** path this travel, and that is not a port shortcut. `ordr/portals.py` is the
oracle's route table, and it carries the declaration in its own return value:

```text
:149        'straight_line_not_pathing': True,
:150        'models_attack': False,
```

Two legitimate walked legs are straight lines between cited rect centres - `lc -> Sc` (2,336.0,
`:81242`/`:81290`) and `jc -> Oc` (430.5159695063587, `:81286`/`:81295`) - and the two `FtF`
teleports are charged at zero (`ordr/portals.py`: `entry_region_to_story_pad` and
`exit_region_to_start_location` both `'teleport': True`). `story::story_engage_seconds` divides
that 2,766.5159695063587 by the slowest positive `umvs`; `pathing::path_cells` is not called from
`episode.rs` at all.

So the residual is not "the port failed to path": it is that real engine pathing is (b) engine
behaviour, and even if it were modelled the map's walk-ok grid splits the story geometry into
different components (`Sc -> hc` and `Oc -> lc` both `None`, measured in
`pathing::the_four_measured_legs_are_the_grid_numbers`). The wpm/w3e grid is the *reason* the
straight-line model is the honest one; it does not replace it.

The engine-external registration for that grid (URL, verbatim quote, residual, version risk) is
written once in `notes/move_stop.md` under `engine-external:war3map-wpm-pathing-grid` - it is the
same wpm page and the same residual, so it is not duplicated here.

## Residual 2 - `Def5` has no map-cast source: (c)

`A04Q` is fully decoded from `war3map.w3a`: `Def1` is 1.0 at every level, `Def5` runs 0.75 at level
1 to 1.15 at level 41 in 0.01 steps, `Def2`/`Def7`/`Def8` are single 0.0 rows. `Def1` scales
piercing-taken, `Def5` scales spell/Magic-taken.

The question is which simulated hits arrive as `IncomingAttack::Magic`. Full enumeration:

```text
$ grep -rn 'IncomingAttack::Magic' crates/or-ordr-core/src/
episode.rs:5130:   state.damage_story_at(proc, IncomingAttack::Magic, now);
story.rs:1386:     IncomingAttack::Magic => a04q_magic_taken(level),
story.rs:1527:     (apply_a04q(1000.0, 16, IncomingAttack::Magic) - 899.999_976_158_142_1).abs()
story.rs:1531:     assert!((apply_a04q(400.0, 1, IncomingAttack::Magic) - 300.0).abs() < 1e-6);
story.rs:1532:     assert!(apply_a04q(400.0, 41, IncomingAttack::Magic) > 400.0);
audit.rs:817:      "...the only `IncomingAttack::Magic` call is the `attacker_skill` trait-proc branch..."
```

Classified by kind:

| site | kind | is it a map ability cast? |
|---|---|---|
| `episode.rs:5130` | the **only** construction of a `Magic` hit in executable code | **No.** It is inside `RoundCombat::tick` (`episode.rs:4541`), in the `attacker_skill(&state.army.units[army_index], &map.skills, trait_track)` branch - a trait proc (`ordr/traits.py`), not `UnitDamageTarget`/`aVo` from a map ability body |
| `story.rs:1386` | a `match` arm in `a04q_damage_scale` | No - it is the consumer, not a producer |
| `story.rs:1527`, `:1531`, `:1532` | `#[cfg(test)] mod tests`, `piercing_is_untouched_and_magic_scales` | No - unit tests of the multiplier |
| `audit.rs:817` | a `remaining:` prose string | No |

The story body's own damage arrives as `IncomingAttack::Piercing` or `Other`, decided from
`ua1t` at `episode.rs:5103-5105`:

```rust
let attack = if map.text(&raw, "ua1t") == "pierce" {
    IncomingAttack::Piercing
} else {
    IncomingAttack::Other
};
```

`grep -rn 'IncomingAttack::Magic' ...` finds no second construction, so **no map ability cast
produces a Magic hit**: there is no map-sourced spell damage aimed at the story body, and no
`war3map.j` line that could supply one. That is class (c): the branch exists, is decoded, is
tested, and no input the simulator can reach feeds it. It is not missing work and it does not
weaken a golden.

What this does *not* say: it does not say the trail-proc hits never happen. They do - they are
`IncomingAttack::Magic`, so they already charge `Def5`, at the live `Rv` (21 on Easy, 16 on
Nightmare). See `story::tests::the_ramp_hits_the_published_anchors` and
`story::the_stage_body_applies_a04q_def1_and_def5`.

## Residual 3 - `STORY_SPLIT` is unreachable at Easy: (c)

`STORY_SPLIT` is a **policy dial**, not a map rule - the oracle labels it so:

```text
:283 STORY_SPLIT_MODE = 'dps'  # 'dps' | 'single_target' (sends non-AoE units to the story, keeps AoE on the lane)
:284 STORY_SPLIT = 0.10  # best on a 20-seed sweep: hard median story stage 5 -> 6 and 8.9M -> 13.7M story damage
```

and it is gated twice:

```text
:2102        if STORY_SPLIT > 0 and self.story_enabled and self.story_k < len(STORY) and difficulty in STORY_DEADLINE:
:269 STORY_DEADLINE = {Difficulty.HARD: 9, Difficulty.HELL: 11, Difficulty.GOD: 12, Difficulty.NIGHTMARE: 13}
```

`STORY_DEADLINE` has no `Easy` and no `Normal` key, and `:2102` tests membership in exactly that
dict, so the split branch cannot execute on Easy **by map condition** (Easy is `Lp=1`,
`:25602` `set Lp=1`). At Easy the rule is "every idle unit whose shared `a.ready` clock is free
hits the stage", which is what `story_combat::no_split_factor_sends_every_idle_unit_to_the_story`
pins: ten idle units must credit ten hits, and a 10% selection would credit far fewer.

The port therefore applies no split factor, and the comment at `story.rs:49-50` and the
`story_combat` module docs record why. On Hard+ the dial exists in the oracle only; it is not a
map rule, and porting it would be inventing a tuning knob.

## Residual 4 - what is implemented: (a)

For completeness, the (a) half is closed and stays closed:

- `r7F`/`Z7F` stage spawn at `Oc` (`:34048`, `:34059`).
- `A904` add + `A04Q` level `Rv` at every stage body (`:34051-:34052`, `:34067-:34068`).
- Stage rewards from `STORY_REWARDS` (e.g. `L7F` `:71398-:71409`, `U2F` `:29447-:29476`).
- Round-35 deadline at `:62253-:62300`, gated to Hard+ and to a running story track
  (`episode.rs` `advance_end`), pinned by
  `episode::tests::round_35_deadline_eliminates_hard_and_up_only`.

## What this lane changes about the family

Nothing in `story_portal` is promoted by this note: residuals 1 and 4 are unchanged, residual 2 is
(c) with the enumeration above, and residual 3 is (c) at Easy. The note's job is to record that the
`Def5` gap is a **missing producer, not missing logic**, so the family's partial status is
evidence-based rather than a to-do.

`story_portal` does share the new per-unit station work from `notes/move_stop.md` - residual 3
there (per-unit positions) is the same state a future "physically send part of the army into the
story zone" policy would need, and `unit::Attacker::position` is now available for it. That does
not change any story number today: the port still applies no split factor at Easy.
