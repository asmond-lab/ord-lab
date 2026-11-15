# Autonomous-profile gap list (sizing, not implementation)

Status: **not implemented**. `IMPLEMENTED_PROFILE = "compat"`. This note sizes the next large piece:
making the Rust `EpisodeEnv` run `profile="autonomous"` with `control_mode="policy"`,
`auto_research=false`, `auto_shop=false`, `wisp_track="held"` (and, for movement, `spatial=GROUND_GRID_MODE`).

Line numbers are the live `ordr/` tree on 2026-11-10 and drift under concurrent edits; the quoted
branch text is the anchor. `ordr/episode.py` has only **one** direct profile branch (story rewards);
the rest of its autonomous behaviour arrives through `ctx` hooks and state, not `if profile == ...`.

## 0. The correction that motivates this note

Typed wisp selection is **not** a missing mask line in Rust. The oracle itself splits it by profile:

```python
# ordr/env.py:787  (compat)
'select_wisp': 'allowed' if (not terminated and self.select_wisps > 0) else 'unavailable',

# ordr/env.py:833-837  (autonomous)
if self.profile == 'autonomous':
    mask['select_wisp'] = 'unavailable'
    for raw in ep.UV:
        mask[f'select_wisp:{raw}'] = 'allowed' if (not terminated and self.select_wisps > 0) else 'unavailable'
```

`episode.UV = ["h003","h002","h001","h007","h004","h008","h005","h009","h006"]` (9 keys).
Rust's `build_mask` is the compat mask, so `select_wisp:<raw>` cannot appear until the autonomous
profile exists. The same is true for `move`/`stop`: the oracle only inserts those keys under
`spatial` (which the reset gate allows only for autonomous).

## 1. Every autonomous-profile branch

### `ordr/env.py`

| line | branch | what it does | state it needs |
|---:|---|---|---|
| 53 | `if self.profile == 'autonomous': self._stamp_commons()` in `reset` | stamps every common with `A0TJ` (Ao on) else `A07Y` after setup | `army`, `ao`, `ep.UV` |
| 94-99 | reset validation | autonomous requires `control_mode='policy'`, `auto_research=False`, `auto_shop=False`, `FidelityConfig(wisp_track='held')` | config/profile |
| 102-103 | `if spatial and profile != 'autonomous': raise` | spatial is autonomous-only | `spatial` |
| 117-121 | `self.cast_clock = profile == 'autonomous' and step_mode == 'event'` | enables the w3a cast/cooldown clock and the `cast_tick` hook | `game_t0`, `pending_casts`, `cooldowns`, `cast_log` |
| 153 | `elif profile == 'autonomous': yto_state = QS.GuardedRollState(_oi0)` | fail-closed shared OI (raises out of range) | shared OI state, derivation `_oi0` |
| 160 | initial five wisps get `_apt_spawn` coordinates | creation point for every initial common | `world`, `aPt` offsets |
| 271 | `quest_state = QS.QuestState(...) if profile == 'autonomous' else None` | source quest deal/reroll/assign/slots; calls `_on_quest_assigned` | `QuestState`, `on_assign`, shared OI |
| 473-475 | `_shop_spawn` returns unless autonomous | sets creation coordinates for shop units (`uv` branch, `Oj[p]`, start) | `world`, `JO_OFFSETS`, rects |
| 485-487 | `_apt_spawn` returns unless autonomous | sets `aPt` creation coordinates | `world`, `JO_OFFSETS`, rects |
| 638-643 | `_autonomy()` observation flags | `env_chooses_select_wisp_unit = not auto`; reports profile/auto flags | profile/config |
| 793-796 | `buy_h0aw` mask | autonomous requires `isekai` (same `wnF` input as `isekai_gamble`) | `isekai`, `h0aw_tickets` |
| 833-843 | mask autonomous block | bare `select_wisp` unavailable + 9 typed keys; bare `recycle` unavailable + `recycle:<uid>` for `A09G`; all `quest:<code>` unavailable; `quest_swap:<slot>` | `select_wisps`, `army`, `quest_state` |
| 915-921 | mask `open_e017/e019/e016/e01A:<rect>` | held units opened by the player | `held_e017/e019/e016/e01A`, `E01A_RECTS` |
| 928-932 | mask Nv-setting traits | `trait:A186@uid` / `trait:A0DE@uid` via `item_flags.nv_trait_usable` | `item_flags`, `nv`, `traits` |
| 1002 | `_gated_ok` ITEM rows | ITEM requirements are checked only in autonomous (`IF.check`) | `item_flags` |
| 1065-1067 | after every successful step, `_stamp_commons()` | keeps `A07Y`/`A0TJ` on every common created by the action | `army`, `ao` |
| 1207-1209 | `buy_h0aw` dispatch | autonomous runs `_isekai_gamble()` (shared OI, `pv`/`Bx` hedge) | `isekai`, `pv`, `isekai_bx`, `isekai_rolls` |
| 1309 | `reroll:<uid>` pick | autonomous uses `rare_reroll_pick_mto` | shared OI |
| 1348 | `open_evolution` unit pick | autonomous uses `evolution_pick_mto` | shared OI |
| 1350-1352 | `open_evolution` spawn | `OJ0_XY`, order `none` | `world`, `OJ0_XY` |
| 1356-1361 | `open_evolution` body | draws the `hQ` body and sets its activation timer/xy | evolution body/timer state, `EV.draw_body` |
| 1685-1687 | `search`, `branch != 1` | autonomous holds `e017` units (`held_e017 += count`); compat appends `KE` immediately | `held_e017` |
| 1694-1695 | `search` berry roll | autonomous runs `_mto(1,1000) <= 25` and adds a berry; compat never does | `berries`, shared OI |
| 1771-1789 | `_gamble_pick` | autonomous routes `h06B/h06C/h06D` Mto draws to the shared OI (`gamble_pick_mto`, `mid_gamble_mto`, `highunit_gamble_branch_mto`), keeping only `choice` on the Python rng | shared OI, `pv`, `_last_grant` |
| 1883 | `_fuse_recipe` caster xy | autonomous resolves the caster position and spawns outputs there | `world` |
| 1904-1905 | `_fuse_recipe` output spawn | each new output gets `(cxy, csrc, 'none')` | `world` |
| 2236 | `_src()` | `QS.SourceDraw(yto_state, rng)` vs `rng` | shared OI |
| 2240-2241 | `_wisp_pick` | `wisp_pick_mto` vs `wisp_pick(rng)` | shared OI, `counts`, `picks` |
| 2246-2248 | `_mto` | `QS.mto(yto_state, lo, hi)` vs `rng.randint` | shared OI |
| 2437-2438 | `apply_unexposed_before_select` | refuses legacy heuristic spending in autonomous | profile |
| 2465-2466 | `apply_unexposed_after_select` | same refusal | profile |

### `ordr/episode.py`

| line | branch | what it does | state it needs |
|---:|---|---|---|
| 2420-2429 | `_source_story_reward`, `if getattr(ctx, 'profile') == 'autonomous'` | story stage rewards pay `e016/e017/e019/e01A` as **held** units (`ctx.held_*`); compat pays them immediately as army units / select wisps | `held_e016/e017/e019/e01A`, `select_wisps`, `pending_wisps` |
| 2073-2074 | `auto_research` / `auto_shop` defaults | derived from `ctx.control_mode != "policy"`; autonomous/policy must be false | `control_mode`, config |
| 2143-2152 | `RoundCombat` ctx hooks | `cast_tick` (event clock), `spatial_tick`, `spatial_skip`, `spatial_known_xy` are looked up dynamically; absent in compat | cast clock + world state |
| 2192 | `station_of` hook | spatial lane station instead of `here` | `world` |
| 2311-2334 | story hooks | `spatial_story_xy`, `spatial_known_xy`, `spatial_story_mode`, `story_attrib`, `story_counters` | spatial/story state |

## 2. What compat does differently (compat-only behaviour)

- **Profile gate:** Rust's `IMPLEMENTED_PROFILE = "compat"`; compat is the default config. Python's
  `reset` accepts both profiles, but only compat is exercised by layer3/layer4.
- **Compat defaults:** `control_mode='legacy'`, `auto_research/auto_shop=True`, `wisp_track='auto-open'`.
- **Bare wisp choice:** compat emits `select_wisp` and `_select_wisp` chooses a common itself (`ep.choose_common`). Autonomous emits `select_wisp:<raw>` and the policy picks; bare key unavailable.
- **Bare recycle:** compat emits `recycle` and `_recycle` picks the first common. Autonomous emits `recycle:<uid>` for units carrying `A09G`; bare unavailable.
- **Quests:** compat emits `quest:<code>` (accept-any, `self.quests` map); autonomous emits no `quest:<code>`, deals 3 slots at reset, and emits `quest_swap:<slot>` until round 10.
- **Automation:** compat `auto_research`/`auto_shop` run research, H0AZ/h06F shops inside `RoundCombat`; autonomous turns them off, so the policy must issue every purchase/research.
- **RNG:** compat uses CPython `random.Random` for `_mto`, `_wisp_pick`, gamble picks, rerolls, evolution picks. Autonomous uses the shared map OI (`QS.GuardedRollState` + `mto`) for every Mto site, keeping `choice()` on the Python rng.
- **Wisp track:** compat `auto-open` resolves pending wisps immediately; autonomous requires `held`, so income/search/story rewards stay in `held_wisps` until `open_wisp`.
- **World/spatial:** compat has no `world`/positions; `station_of` is the abstract `here`. Autonomous optionally builds a per-uid world (`world.py`) with `aPt`/shop spawn points, waypoints, portal rects, exact `move`/`stop` orders and tick displacement.
- **Commons stamp:** compat does not stamp `A07Y`; autonomous stamps every common after reset and after every step, which is what makes `warehouse:store/take` legal.
- **ITEM recipes:** `_gated_ok` checks ITEM requirements only in autonomous; compat leaves them ungated/unavailable.
- **Story/hidden tracks:** config-level, not profile-level, but autonomous production sets `story_track` on and `held` wisps; compat golden uses both off.
- **Cast clock:** only `profile='autonomous' and step_mode='event'`; compat and round mode complete casts instantly.
- **Unexposed heuristic spending:** `apply_unexposed_before/after_select` mutate the army in compat; they raise in autonomous.

## 3. Dependency order to expose `select_wisp:<raw>` and `move`/`stop`

### A. `select_wisp:<raw>` (smaller)

1. **Profile/config plumbing** — accept `profile='autonomous'` in Rust `EpisodeConfig` validation, require `control_mode='policy'`, `auto_research=false`, `auto_shop=false`, `wisp_track='held'`. Do not change the compat default.
2. **Mask branch** — replace the bare `select_wisp` key with `select_wisp` unavailable + one `select_wisp:<raw>` per `ep.UV` when `select_wisps > 0`; mirror the 9-key order.
3. **Handler** — Rust already parses `select_wisp:<raw>` and decrements `select_wisps`; confirm it uses the raw (not `choose_common`) and runs `_e018_used` (qt + Q001 completion).
4. **State that feeds legality** — `select_wisps > 0` already exists. In autonomous the sources are the same e018/quest rewards, but `wisp_track='held'` changes how *income* wisps are held; it does not change `select_wisps`. So the typed mask can land before the world/spatial work.
5. **Observation** — `_autonomy()` must report `env_chooses_select_wisp_unit=False`; add the `autonomy` block to `Observation` if the learner consumes it.

Minimum for the mask key: steps 1-2. Minimum for a correct step: 1-3. Steps 4-5 are needed for the episode to behave, not for the key to exist.

### B. `move`/`stop` (larger)

1. **Profile + spatial gate** — same profile plumbing, plus `spatial = GROUND_GRID_MODE` allowed only for autonomous.
2. **World state** — `Option<World>` with per-uid `{xy, source, state: known|known_moved|unknown, order: none|move|stop|holdposition, in_story, path}`; `_sync_world` consumes the one-shot `_spawn`; `drop_missing` on every step; monotone uid.
3. **Creation points** — `_apt_spawn`, `_shop_spawn`, `_start_xy`, `OJ0_XY`, `JO_OFFSETS`; compat leaves `_spawn` unused.
4. **Pathing/rects** — port `ordr/world.py` and `ordr/portals.py` primitives: `start_locations`, `rects`, `waypoints`, `advance_along`, `segment_rect_entry`, `portal_enter/return`, `motion_fields.umvs`. This is the bulk of the new map-cited code.
5. **Mask** — `_spatial_mask`: `move:<uid>:<entry|exit|oc|start>` when the position is known, `umvs > 0`, and a waypoint exists; `stop:<uid>` when `order == 'move'`.
6. **Handler** — `_spatial_step` sets order/path; no displacement until ticks; `move`/`stop` also call `_ensure_ids` and, in event mode, cancel pending casts for that caster.
7. **RoundCombat hooks** — `spatial_tick`, `station_of`, `spatial_skip`, `spatial_known_xy`, `spatial_story_xy`, `spatial_story_mode`, `story_attrib`, `story_counters`; attacks/skips/story must read the world position instead of the abstract station.
8. **Event clock (if event mode)** — `cast_tick`, `game_t0`, `pending_casts`, `cooldowns`, `cast_log`, `wait`; move/stop cancel by caster uid.

Order: 1-6 for a legal `move`/`stop` action; 7 is required for combat to agree with the oracle; 8 only if event mode is in scope.

## 4. Sizing

### ActionKind variants

`or-ordr-core` has 41 `ActionKind` variants. **17 directly change** under autonomous vs compat:

`BuyH0Aw`, `Recycle` (bare vs `:<uid>`), `SelectWisp` (bare vs `:<raw>`), `Reroll`, `OpenEvolution`, `OpenE017`, `OpenE019`, `OpenE016`, `OpenE01A`, `Trait` (Nv traits), `Quest`, `QuestSwap`, `Search`, `Fuse` (policy/gated), `Gamble` (shared-OI picks), `Move`, `Stop`.

`Wait` is a separate event-mode dependency (not a profile branch). Another ~10 variants depend on autonomous-only state/mask but keep their handler body: `Advance` (cast clock/spatial), `Wildcard`/`WildcardBoard` (charges/board; already compat-legal when charged), `Exchange` (A0MA/kompu), `Warehouse` (A07Y stamp), `BerryShop` (berries from search), `OpenWisp` (held track), `Sell`/`SellShip`/`Dig`/purchases (same body, different mask/automation).

### State fields

New Rust fields (Python has them; Rust does not):

1. `quest_state: Option<QuestState>` (deal/reroll/slots/assign listeners)
2. `world: Option<World>`
3. `spatial: bool` / mode
4. `pending_casts: Vec<PendingCast>`
5. `cooldowns: BTreeMap<(String, String), f64>`
6. `cast_log: Vec<CastEntry>`
7. `game_t0: f64`
8. `spatial_story_mode`
9. `story_attrib: Vec<...>`
10. `story_counters: {spatial, legacy_abstract}`

Existing and reusable: `held_wisps`, `held_e017/e019/e016/e01a`, `berries`, `item_flags`, `evolution` lanes, `vv`, `kompu`, `top_tier`, `navigation`, `select_wisps`, `traits`, `rare_reroll_charges`, `wildcard_charges`.

### New map citations

No new oracle evidence is needed; the citations already exist in `ordr/`, but Rust must carry them:

- `world.py` / `portals.py`: `aPt` :8119-:8134, `JO_OFFSETS` :85291-:85310, `uW[0]=gh` :85923/:81197, `Oj[p]=Mh` :58193/:81193, region rects (`Oc` :81295, entry/exit), `wpm`/`w3e` pathing, `RiF`/`HiF` portal handlers :26941/:79661/:18616.
- `game_clock.py`: `acas`/`acdn` from war3map.w3a, `ucpt` from w3u, `SPELL_EFFECT` `gdt :53120` / `Kdt(12)` registrations, `game_t0 += round_seconds` in `_advance_end`.
- `quest_source.py`: `t5t :4906` / `x5t :4898` deal, `B1t :6636` swap, slot/assign bodies.
- `story_rewards.py`: `DUt :4734-:4743` held `e016/e017/e019/e01A`.
- `unit_state.py` / `item_flags.py`: Nv traits `A186` :32674 / `A0DE` :62058, ITEM gates `rxo :69229`.

## 5. Risk list and isolation

| risk | why | isolation |
|---|---|---|
| Moving compat outcomes | any change to `build_mask`, `ensure_ids`, `Army::add`, or the tick loop can move layer3/layer4 | keep `profile='compat'` the default; every new branch behind `if state.config.profile == "autonomous"`; run `golden-episodes` and `golden-actions` after every step |
| `select_wisp` mask regression | replacing the bare key globally would hide compat's key | branch the two forms exactly as `env.py:787` / `:833-837`; add a mask test for both profiles |
| Event clock changing round combat | `cast_tick` runs inside `_tick`; `game_t0`/cooldowns are time-based | enable only for `profile='autonomous' && step_mode='event'`; compat keeps no hook (the current `ctx.cast_tick` pattern) |
| Shared OI vs Python rng | `GuardedRollState` has range asserts and a different stream source | add a `roll_source`/guarded flag; compat keeps `RollState` + `rng.randint`; assert layer3/layer4 byte parity |
| QuestState replacing the compat map | compat's `quest:<code>` accept-any is tested | keep `quests` for compat; add `quest_state` only when autonomous; do not share the completion path without a profile test |
| World state affecting lane combat | `station_of`/`spatial_skip` change target selection | `world = None` in compat, `station_of = here`; add a compat test that `round_spawns`/line damage are unchanged |
| Held wisps changing income | autonomous requires `held`, so income/search rewards stop auto-opening | gate on `wisp_track`, not profile; add a held-track unit test for `open_wisp` |
| UID timing re-regression | the uid fix is the newest parity invariant | keep the lazy-uid test; do not let `World`/`QuestState` call `Army::add` with an assigned id |
| `IMPLEMENTED_PROFILE` flag | flipping it early makes production claim autonomous before it is complete | leave `"compat"` until every layer4/autonomous fixture passes; add a second fixture for autonomous (new file, never edit layer3/4) |

The compat gate should mirror the clock isolation: one `EpisodeConfig.profile` switch, compat as the
default, and **separate fixtures** (`golden_actions.json` for compat, a future `golden_actions_auto.json`
for autonomous). Do not add autonomous episodes to the existing layer4; a compat failure must stay
unambiguous.

## 6. Verification hooks already available

- `golden-episodes`: 5/5 compat layer3 episodes.
- `golden-actions`: 13/13 compat layer4 episodes, 1,091/1,091 steps, 0 divergences.
- `env::handler_tests::observe_twice_returns_identical_observation`: a second `observe()` is
  idempotent; no id is allocated twice.
- `env::handler_tests::mask_assigns_ids_lazily_in_army_order`: the lazy-uid rule.
- `env::handler_tests::mid_gamble_pays_one_kompu_under_pp3`: the last compat divergence.
