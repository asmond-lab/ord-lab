# `hidden` residual closure

Family: `hidden` (`rust/crates/or-ordr-core/src/hidden.rs`).
Reconciled against `waves/ordr-2331-rules/unpack/war3map-recovered.j` (recovered script, 1-based
lines). Every claim below names the line it rests on.

## Classification rule

| class | meaning | consequence |
|---|---|---|
| (a) | map rule that affects episode outcome | implement in the port, pin with a test |
| (b) | engine behaviour (war3, not the map) | register the engine-external source; family becomes `EngineApprox` |
| (c) | no episode effect, or no source exists | `out-of-episode`, with the line proof plus a test pinning it |

## Verdicts

The blocker recorded in `audit.rs` was a missing counter: `lOF` (:58663) gates on
`if Jp<2*SS+6 then` (:58667) and nothing in the port incremented `Jp`. That counter's only
increment site is `xjF` (`set Jp=Jp+1`, :22707), the one-caller function reached from the
buried-treasure walk in `bqt` (:22780-:22783). The list it walks is appended by `o9F`
(:62582-:62584) and by `Vwt` (:66081-:66083). Both appends and the find predicate are now in
`hidden.rs`; the episode layer only has to call them.

| # | residual | class | evidence | pinning test |
|---|---|---|---|---|
| 1 | `AE`/`pE` append on a treasure map: `q5o=3` entries, each a uniform point inside the one map-wide rect `Xc` | (a) | :62577 `set q5o=3`, :62582 `set AE[vE]=yto(GetRectMinX(Xc),GetRectMaxX(Xc))`, :62583 `set pE[vE]=yto(GetRectMinY(Xc),GetRectMaxY(Xc))`, :62584 `set vE=vE+1`, :81304 `set Xc=Rect(-6016.,-2336.,3744.,6080.)`, :977 `real array AE`, :979 `integer vE=0` | `hidden::the_treasure_map_append_makes_three_entries_at_the_rect_centre`, `hidden::the_treasure_map_append_draws_inside_the_rect_off_the_shared_stream` |
| 2 | second append site, the round-10 refresh `Vwt(SS,...)`: `SS` entries through the same two `yto` draws | (a) | :66081-:66083 (identical pair), :66138 `call Vwt(SS,"(신세계 이전까지 매 10라운드마다 갱신)")`, :934 `integer SS=4` | `hidden::the_treasure_map_append_makes_three_entries_at_the_rect_centre` (same append), threshold row 6 |
| 3 | slot zeroing on a find and the both-zero liveness guard; `vE` never shrinks | (a) | :22778 `if (not(Zqt==0.))or(not(uqt==0.)) then`, :22781 `set AE[Kqt]=0.`, :22782 `set pE[Kqt]=0.`, :22783 `call xjF(Lqt,Zqt,uqt)` | `hidden::take_zeroes_one_slot_and_leaves_the_rest`, `hidden::a_zeroed_entry_is_skipped_by_the_liveness_guard` |
| 4 | `OjF` find predicate: an inclusive axis-aligned box, not a distance, radius `Gqt` | (a) | :22680 `function OjF takes real NjF,real WjF,real AjF,real pjF,real vjF returns boolean`, :22681 `return NjF>=AjF-vjF and NjF<=AjF+vjF and WjF>=pjF-vjF and WjF<=pjF+vjF`, radius 2000 at :22812 and :27155, `JS[p]` at :50993 with :57271 `set JS[Aoo]=850.` | `hidden::a_find_outside_the_predicate_returns_none` |
| 5 | `xjF` charges `Jp` once per consumed entry; the walk does not break on a hit | (a) | :22707 `set Jp=Jp+1`, :22775-:22800 the unbroken loop, :22783 the only `xjF` call | `hidden::fourteen_finds_is_the_lof_transition`, `hidden::one_walk_charges_every_entry_inside_the_box` |
| 6 | `lOF` gate `Jp>=2*SS+6`, one-shot | (a) | :581 `integer Jp=0`, :58667 `if Jp<2*SS+6 then`, :934 `integer SS=4`, SS growth at :36570 and :36582, latch at :58670-:58673 with `NE` set by `aOF` (:35440, registered at :80668 `set wNt=function aOF`), condition at :79628 `set Ed=function lOF` | `hidden::fourteen_finds_is_the_lof_transition`, `hidden::the_lof_gate_moves_with_ss` |
| 7 | `lOF` body beyond the `UO` increment: 2 lumber per connected player, `AA[p]+1`, hero XP below zero | (a), open in the env lane | :58679-:58686 (`+2` lumber per `CO[p]`), :58687-:58696 (`AA[wOF]=AA[wOF]+1` then `AddHeroXP(PC[wOF],$10e,true)` when negative), :58697 `if UO>=7 then` | `env::handler_tests::the_treasure_hunter_charges_one_mission_at_fourteen_searches` pins the `UO` half today |
| 8 | `xjF` reward bodies on each find: wisp / e01X / gold ability rolls, rare-item draw, berry draw | (a), reward draws modelled, find-time wiring open in the env lane | :22709 `set FjF=Mto(1,2)`, :22719 `if Mto(1,$64)<=35 then`, :22728-:22742 the three reward arms, :22743 `if (not Pp)and Mto(1,$3e8)<=25 then` | `berry::a_treasure_box_roll_matches_the_o9f_branches` (`o9F`), `wiring::berry_search_grant_is_the_module_rule` (`search_gain`, the :22743 draw) |
| 9 | glyph region ENTRY starts the decode channel, dispatched per entering unit | (b) engine | :81332 `set ei=Rect(-8896.,6304.,-8640.,6592.)` (the rect is a map rule and is implemented as `env::parse_glyph_admitted`), :83451 `call ScF(ei,gNt)`, :4070-:4077 `ScF` = `TriggerRegisterEnterRegion` | `env::handler_tests::parse_glyph_needs_the_anchor_inside_region_ei` |
| 10 | marker-effect passes over the live slots (`Aao` on ritual completion, `Nyt` on the reveal) | (c) | :6084-:6091, :6063-:6068, :6069-:6078 payouts are separate; :22307-:22314, :22298 `if not Pp then return` | `hidden::a_zeroed_entry_is_skipped_by_the_liveness_guard` (the guard both passes share; no counter effect) |

## Why the search body does not charge `Jp`

`env::search` mirrors `jyo` (:56151), the item-dig handler. `jyo` never touches `AE`, `pE`, `vE`
or `Jp`: its reward draws are `Vvo`/`wn`-style item grants, not `xjF`. The `Jp` charge belongs to
`bqt`, and `bqt` is reached from three places only:

* :22812 `call bqt(pQF,vQF,2000.,$12c,false)` (`OQF`, start location),
* :27155 `call bqt(n1t,C1t,2000.,$12c,false)` (`S1t`, start location),
* :50993 `call bqt(Yqo,GetSpellTargetLoc(),JS[Yqo],Mqo,true)` (`eqo`, the 탐색 ability).

The third is the one the simulator's `search` token stands in for, so the find walk is charged
there, never on the dig body.

## Where the fourteenth find lands

`xjF` ends with `call TriggerEvaluate(jQ)` (:22747). `jQ`'s condition is `Ed`, and
`set Ed=function lOF` (:79628) makes that condition `lOF` itself. So the sequence on a find is:
increment `Jp` (:22707), run the reward body, then evaluate `lOF`, which returns while
`Jp<2*SS+6` and otherwise runs once and clears `NE` (:58673). A monotone `Jp` plus the `NE` latch
is exactly the port's `treasure_searches += 1` followed by
`if treasure_searches == TREASURE_HUNTER_SEARCHES { record_shared_mission(state) }`: the equality
cannot fire twice and never fires below 14.

## Not modelled here

`WE[]` is an effect handle per slot (`:22784-:22786`, `:6087`, :22310). Effects have no episode
effect, which is why row 10 is (c) rather than a separate type.
