

=========================================================
FAMILY berry_shop   fidelity=Partial   items=5
=========================================================

--- item[0] (933 chars) ---
"out-of-episode (:8280-:8293 gate, :9145 name source, :85582-:85679 literal table, :84789/:84813-:84819 kind 2, :35344/:35360/:35380 purchase branches; pinned by test berry::the_cet_tier_cannot_change_a_purchase): registered-account tier cet :8280-:8293 / oIo :8263-:8279 is UNMODELABLE, not approximated: AO[p] is GetPlayerName(Player(p)) :9145, and oIo compares it by exact string with the compile-time literal name/tier table the map writes at :85582-:85679; there is no save code, name hash or game cache behind it, so no simulator run has a tier. The gate cannot widen the shop: all five ids it guards are dE[id][3]=2 (:84789 for id 41, :84813-:84819 for 46-49), and aDo has purchase branches only for kind 0 (:35344) and kind 1 (:35360), with no kind-2 branch before :35380, so a kind-2 title spends nothing whether or not cet passes. Only the title equip path Qao :15656 and the VIP skin unlock Uao :9514-:9516 read the tier",

--- item[1] (668 chars) ---
"out-of-episode (:6082-:6092 the treasure-locator sweep names every remaining `AE`/`pE` point to all players as a hint string, which changes no number the episode reads; pinned by test berry::the_ritual_payout_is_the_only_observable_effect): the 포네그리프 ritual is implemented end to end - `berry::ponegryph_admit` (:77108-:77160 check order), `ponegryph_duration` (:77152 50 s with a decoder, :77155 150 s without), `ponegryph_payout` (:6071-:6077 one berry per connected player under the `Pp` gate at :6069), `ponegryph_unlocked_after` (:6109 `jj` is spent on success), the region entry `ei` :81332 gated in `env::parse_glyph`, and the death abort `vao` :73979-:73998",

--- item[2] (590 chars) ---
"out-of-episode (:62562-:62574 is implemented end to end in `env::open_treasure_box` and `EpisodeState::apply_one_piece_auras` - `up[p]` decrement, the ten-berry payout via `berry::one_piece_reward`, `A0KV` into `item_flags`, `A0KU` into `item_auras`, `A0KT`/`A0KS`/`A0KR` into `item_aura_extents`, `lp` into `a11s_level`, `Iv` into `iv`; the only thing left is the three extra treasure SPAWN POINTS (`q5o=3`, :62576-:62588) which append to the map's `AE`/`pE` hint list and change no number the episode reads, pinned by test berry::the_one_piece_reward_is_the_whole_zero_transition): 원피스",

--- item[3] (361 chars) ---
"out-of-episode (:51359 slot restore, :51352 save-code gate, :51269/:51307 POINT parse, :28398-:28412 splitter; pinned by test berry::save_code_and_point_boxes_have_no_input_path): save-code load :51359 / POINT boxes :51269/:51307: the simulator has no save-code, account or reward-box path, so `berry::save_code_berries`/`point_box_berries` have no call site",

--- item[4] (307 chars) ---
"out-of-episode (:35344/:35360/:35380 the `aDo` grant arms; :84789/:84813-:84819 the `dE` kind column; pinned by test berry::skin_unlock_is_cosmetic_only): skin effect - the `Dlo` unlock is modelled and the `klo` frame refresh plus the `ft[]` ability stamp are cosmetic presentation with no gameplay value",


=========================================================
FAMILY trait   fidelity=Partial   items=4
=========================================================

--- item[0] (892 chars) ---
"out-of-episode (:62346-:62399 `o3o` is a `GX[as]` phase machine whose per-tick cadence is engine-side - `apply_a11y_entry` dispatches one entry at a time and the 0.05/0.15 s spacing is registered as engine-external in `notes/trait.md` under `engine-external:a11y-o3o-timer-cadence`; pinned by traits::a11y_pulse_is_the_o3o_phase_machine): the `A11Y` spell-effect body IS modelled - `U6o` (:29489-:29512) runs `TriggerExecute(tn)` before its own writes, the action is `o3o` (:82242/:82244 with `U5=function o3o` at :80189), both effect phases enumerate 875 under `Condition(PH)` = `F3o` (:11173, enemy, `A04M` level 41+, turn speed != .49), phase 1 (`N3o` :20994-:21014) adds `A11Z`, `UnitRemoveBuffs` and a `berserk` order, every tenth entry adds the yaw draw plus the `y6o` blast group at 350000 CHAOS/NORMAL, and phase 2 (`A3o` :4629-:4639) firebolts `B07S` carriers and locks turn speed",

--- item[1] (757 chars) ---
"out-of-episode (:35311-:35328 `aCo` is transcribed as `traits::aco_grants` and pinned by traits::aco_grants_match_the_body; the `AEme` morphs only call `UnitMakeAbilityPermanent`, and the `A0RU` `ModifyHeroStat` +10 STR/AGI/INT at hero 20 is hero attribute state the `Attacker` does not carry, registered as engine-external): all 24 granted abilities are classified 4 (a) / 4 (b) / 16 (c) in `notes/trait.md` and machine-checked by traits::every_grant_carries_an_a_b_c_verdict, which asserts each row's snippet occurs on its cited line of the recovered script; the (a) rows are `A0D6`, `A0PQ`, `A0S7` and `A0S8`, pinned by traits::a0s7_dot_decodes_the_ability_row, traits::a0pq_and_a0d6_decode_their_rows and traits::a0s8_rider_matches_the_map_arithmetic",

--- item[2] (502 chars) ---
"out-of-episode (:27634 the `$30d40 + (A04M level - 1) * $2710` rider is kept signed because `GetUnitAbilityLevel` reads 0 when absent, so the absent-`A0S8` case really produces 190000; pinned by traits::a0s8_rider_matches_the_map_arithmetic): the 34 state_only rows' grants/increments/summons all execute through `MapData::traits` -> `TraitBook::apply_use` plus `env::use_trait`'s create/replace branch, and the four decodable effects above now change modelled numbers instead of only granting state",

--- item[3] (549 chars) ---
"out-of-episode (:64272 the 14.25% roll is `if Mto(1,$190)<=57 then` inside `pSo`, registered on the unit by `OcF($68304149,Q4)` at :81793 rather than through `Kdt(12)`, and :64339 sits in the `else` of `if dCo then` where `dCo=false` at :64276 is the ABSENT-`A0S8` case; pinned by traits::the_a0s8_attack_proc_is_the_h0ai_unit_rule_not_the_trait): the seven TRAIT_SKILLS rows carry their decoded numbers and no new proc follows from them, because `trait_procs` reads only the chance/damage/radius/hits keys and none of those rows has a chance key",


=========================================================
FAMILY story_portal   fidelity=Partial   items=2
=========================================================

--- item[0] (664 chars) ---
"out-of-episode (:68981/:68984 the `hc` tag anchor, `:81290` `Sc` with no order site, and ordr/portals.py:149 straight_line_not_pathing; pinned by pathing::the_four_measured_legs_are_the_grid_numbers): story travel is a straight-line model by the oracle's own choice - `story::story_engage_seconds` divides the cited rect-centre distance (2,766.5159695063587 = `lc`->`Sc` 2,336.0 at :81242/:81290 plus `jc`->`Oc` 430.5159695063587 at :81286/:81295) by the slowest `umvs`, and `path_cells` has 0 call sites in `episode.rs`; `STORY_SPLIT` is unreachable at Easy by map condition (ordr/episode.py:269 has no Easy key and :2102 tests membership in exactly that dict)",

--- item[1] (598 chars) ---
"out-of-episode (:5103-:5105 the stage hits arrive as `IncomingAttack::Piercing`/`Other` from `ua1t`, and the only `IncomingAttack::Magic` construction in executable code is `episode.rs:5130`, the `attacker_skill` trait-proc branch inside `RoundCombat::tick`, never a map ability cast; every other mention is a `match` arm, a `#[cfg(test)]` body or prose; pinned by story_combat::no_split_factor_sends_every_idle_unit_to_the_story): no map-sourced magic-damage source exists for `Def5`, so the level-scaled spell/Magic multiplier decoded in `story::apply_a04q` cannot be exercised by any map cast",


=========================================================
FAMILY hidden   fidelity=Partial   items=1
=========================================================

--- item[0] (962 chars) ---
"out-of-episode (:4070-:4077 `ScF` is `TriggerRegisterEnterRegion`, and `:83451` `call ScF(ei,gNt)` hands the engine a PER-ENTERING-UNIT dispatch over `ei` :81332; the port has one `army_xy` anchor, so `env::parse_glyph_admitted` gates the region correctly but the decoder is chosen by the mask rather than by whichever unit walked in - the engine owns that dispatch, pinned by test env::handler_tests::parse_glyph_needs_the_anchor_inside_region_ei): 히든미션 is implemented end to end - `UO` is `EpisodeState::shared_missions` (7 hidden-target deaths via `HIDDEN_UO_MISSIONS`) plus the eighth body `lOF` (:58663), whose `Jp >= 2*SS+6` gate (:58667, `SS`=4 at :934) is charged by `hidden::treasure_walk` on each `AE`/`pE` find (:22707), fed by the treasure-map append (:62582-:62584); `iEt` (:7695) unlocks the glyph, `env::parse_glyph` runs `berry::ponegryph_admit` and the channel, and `env::finish_glyph_channel` pays `Aao` (:6060-:6078) and spends `jj` (:6109)",


=========================================================
FAMILY navi:gPo:2   fidelity=Partial   items=2
=========================================================

--- item[0] (560 chars) ---
"out-of-episode (:57268 `Iv` starts 26 and every one of its seven reads feeds `H9F` :8456-:8461, which only adds and levels `$41303451` = `A0VN`; the port's own `war3map.w3a` decode shows `A0VN` is base `Aimp` with exactly seven UI/name fields and no data field, and the whole script holds only 2 `UnitAddAbility`, 16 `SetUnitAbilityLevel` and 2 `==0` guards for that raw with no level consumer; pinned by berry::iv_reaches_only_the_data_free_aimp_row_a0vn): the `Iv` write at :62574 cannot change a modelled number, so no magic-resistance input was invented",

--- item[1] (824 chars) ---
"out-of-episode (:23214-:23244 the `uyo` 꾸러미상자 body IS a real map rule and is now transcribed as `berry::bundle_box_open` - the ten `A14A..A14J` casts map to `AI02/AI00/AI01/AI03/AI18/AI21/AI17/AI19/AI16/AI20` via `berry::bundle_box_item`, the claim finds the raw in `pN`/`AN` at :23221 and swap-removes it at :23223, `hv+1` lands at :23239 and 4 lumber at :23276, and the `-1` refusal at :23228 returns `None`; pinned by berry::the_bundle_box_casts_match_the_a149_spellbook_and_the_unique_pool and berry::tests::the_bundle_box_grants_only_a_live_unique_pool_entry). The remaining step is `env` wiring: it needs `entity::H0BR_RAW` (the only `A149` carrier per `war3map.w3u`) plus an `ActionKind::OpenBundle` / `open_bundle:<cast>` token, neither of which exists yet, and both live in files this catalog change does not own",


=========================================================
FAMILY move_stop   fidelity=Partial   items=1
=========================================================

--- item[0] (920 chars) ---
"out-of-episode (:68981 `GetRectCenterX(hc)` under the `SetTextTagText` at :68984 is a TEXT TAG anchor, and `Sc` :81290 has zero order sites, so the two broken legs `Sc -> hc` and `Oc -> lc` were never a travel path; the walk-ok grid is the engine's own 2-bit-per-cell `war3map.wpm` at 1/4 tile resolution read by the engine pathfinder, registered as engine-external for this family, and pinned by pathing::the_lane_can_walk_to_the_story_entry_but_not_to_the_exit): pathing is engine-side - `pathing::PathGrid` parses the 768x768 grid (589,824 cells, 114,332 walkable at `NO_WALK=0x02`, 98 4-connected components whose top four are the lanes) and the port walks a straight line, which is the oracle's own model; per-unit positions are now `Attacker::position` fed by `unit::advance_positions` from `episode::advance_army_order`, so `move:<uid>:<target>` and `stop:<uid>` are offered by the mask and dispatched per unit",


=========================================================
FAMILY navi:UPo:1   fidelity=Partial   items=1
=========================================================

--- item[0] (166 chars) ---
"compat only: auto-fuse paths (the bare `fuse` token is gated on control_mode == \"legacy\" at env.rs mask and dispatch, so it cannot arise in a policy-profile run)",


=========================================================
FAMILY fuse_recipe   fidelity=EngineApprox   items=1
=========================================================

--- item[0] (319 chars) ---
"engine cast timeline: `MapData::recipe_cast_times` reads `acas@1` for all 267 recipe abilities (150 declare it - 146 at 0.06 s and 4 at 10.0 s - while 117 declare none), but the env's `fuse:` action has no clock to hold a cast open and applies the recipe instantaneously, so every declared casting time is uncharged.",
