//! The step itself: research, shaping potential, and `apply_action_with`'s token dispatch.

use super::*;

pub(crate) fn research(state: &mut EpisodeState, uid: &str) {
    let autonomous = state.config.profile == "autonomous";
    if autonomous {
        if let Some(lab) = crate::upgrades::lab_research(uid) {
            if state.techs.contains(lab.id)
                || i64::from(state.gold) < lab.gold
                || i64::from(state.lumber) < lab.wood
            {
                return;
            }
            state.gold -= lab.gold as i32;
            state.lumber -= lab.wood as i32;
            state.techs.insert(lab.id.to_owned());
            state.levels.0.insert(lab.id.to_owned(), 1);
            if lab.is_regen {
                let aura = state
                    .map
                    .regen_aura_rows
                    .get(lab.aura_ability)
                    .copied()
                    .unwrap_or_else(|| match lab.aura_ability {
                        "A0PA" => crate::episode::DataRegenAura {
                            mana_regen: 0.0,
                            life_regen: 0.45,
                            radius: 99_999.0,
                            self_only: false,
                            not_self: false,
                        },
                        _ => crate::episode::DataRegenAura {
                            mana_regen: 0.80,
                            life_regen: 0.0,
                            radius: 99_999.0,
                            self_only: false,
                            not_self: false,
                        },
                    });
                if !state
                    .item_regen_auras
                    .iter()
                    .any(|(id, _)| id == lab.aura_ability)
                {
                    state
                        .item_regen_auras
                        .push((lab.aura_ability.to_owned(), aura));
                }
            } else {
                let row = state
                    .map
                    .aura_ext_rows
                    .get(lab.aura_ability)
                    .copied()
                    .unwrap_or_else(|| match lab.aura_ability {
                        "A0P8" => (
                            crate::episode::DataAuraExtent {
                                damage_taken: 0.12,
                                ..crate::episode::DataAuraExtent::default()
                            },
                            99_999.0,
                        ),
                        _ => (
                            crate::episode::DataAuraExtent {
                                movement_speed: -0.10,
                                targets_enemies: true,
                                ..crate::episode::DataAuraExtent::default()
                            },
                            1850.0,
                        ),
                    });
                if !state
                    .item_aura_extents
                    .iter()
                    .any(|(id, _, _)| id == lab.aura_ability)
                {
                    state
                        .item_aura_extents
                        .push((lab.aura_ability.to_owned(), row.0, row.1));
                }
            }
            state.researched += 1;
            if let Some(rc) = state.rc.as_mut() {
                rc.researched += 1;
            }
            return;
        }
    }
    let level = state.levels.get(uid);
    if autonomous {
        let have_r00h = state
            .rc
            .as_ref()
            .map_or(state.have_r00h, |rc| rc.have_r00h());
        if !state
            .map
            .upgrades
            .can_research(uid, level, have_r00h)
            .unwrap_or(false)
        {
            return;
        }
    }
    let Ok((gold, wood)) = state.map.upgrades.next_cost_for(uid, level, autonomous) else {
        return;
    };
    if autonomous && (i64::from(state.gold) < gold || i64::from(state.lumber) < wood) {
        return;
    }
    state.gold -= gold as i32;
    state.lumber -= wood as i32;
    state.map.upgrades.research(uid, &mut state.levels).ok();
    state.researched += 1;
    if let Some(rc) = state.rc.as_mut() {
        rc.researched += 1;
    }
}

/// `env._step_impl` for the round-mode surface.
///
/// Implemented: every [`ActionKind`] variant with a dispatch arm. Refused: `Wait` (event-mode
/// stepping is not ported), which returns `accepted=false` with `info="unmodelled:wait"`.
/// `Move`/`Stop` are both accepted and are not equivalent: `Stop` clears `army_order`, which stops
/// the `army_xy` anchor and is therefore visible to every gate that reads it; `Move` writes only
/// `Attacker::position`, which no episode number reads (see [`MODELLED_SCOPE_GAPS`]).
/// `QuestSwap` is a faithful no-op in compat, where the oracle has no `quest_state`, and stays out
/// of the mask.
/// Potential for potential-based shaping, read from map data only.
///
/// Terms, each traceable to the map or to the port's own reading of it:
///
/// - **army damage**: `Attacker::dmg` is the unit's `ua1b` base attack (see the field's own
///   docstring in `unit.rs`), i.e. the map's per-unit damage field, and this is the same quantity
///   `linear::army_power` sums. Log-scaled because the spread between a tier-1 body and a fused
///   top unit is orders of magnitude, and a linear potential would make one late purchase dominate
///   the entire episode's gradient.
/// - **spent gold**: `EpisodeState::gold` is the map's player gold. Unspent gold is worth nothing
///   to the win: `lead_findings_20261113.md` §1 records the GOLD-FIRST failure, where the run
///   advanced past every shop and died holding 7,292-14,240 unspent gold. Measuring *spent* rather
///   than held gold is what makes that failure visible to the gradient.
/// - **round progress**: the episode ends at `end_round()`, so surviving rounds is progress, and a
///   potential that ignores it rewards a rich army that dies at round 5 equally to one that reaches
///   round 40.
///
/// This is not a strategy encoded as a bonus: no term names a unit, a shop, a research or an order.
/// It is the map's own damage field and gold counter, normalised so each term lies in `[0, 1]`.
pub(crate) fn shape_potential(state: &EpisodeState) -> f32 {
    let damage: f64 = state.army.units.iter().map(|unit| unit.dmg.max(0) as f64).sum();
    let army = ((1.0 + damage).log10() / 8.0) as f32;
    // Gold is i32 and the map's own top price is far below 1e7, so the clamp cannot bind on a real
    // episode; it exists so a malformed state cannot produce an infinite potential.
    let spent = (crate::episode::START_GOLD - state.gold).max(0) as f64;
    let economy = ((1.0 + spent).log10() / 8.0) as f32;
    let rounds = if state.end_round() == 0 {
        0.0
    } else {
        state.round.min(state.end_round()) as f32 / state.end_round() as f32
    };
    (army + economy + rounds) / 3.0
}

pub fn apply_action(state: &mut EpisodeState, action: &Action) -> StepOutcome {
    apply_action_with(state, action, None)
}

/// [`apply_action`] plus the autonomous profile's dealt quest state.
pub fn apply_action_with(
    state: &mut EpisodeState,
    action: &Action,
    dealt: Option<&mut QuestState>,
) -> StepOutcome {
    let mut dealt = dealt;
    let token = action.token.as_str();
    if action.kind == ActionKind::Wait {
        // Decoded but not implemented: the map's wait advances to the next cast/cooldown event,
        // and that clock event set (game_clock cast specs, pending casts) is not ported. A wait
        // that advances without a clock event would invent semantics, so it refuses explicitly.
        return StepOutcome {
            reward: 0.0,
            done: state.terminated(),
            info: "unmodelled:wait".to_owned(),
            accepted: false,
        };
    }
    let accepted = executable_with(state, token, dealt.as_deref());
    if !accepted {
        return StepOutcome {
            reward: 0.0,
            done: state.terminated(),
            info: format!("rejected:{token}"),
            accepted: false,
        };
    }
    let was_terminal = state.terminated();
    // Seed the shaping potential from the state *before* the action dispatches. Doing it here
    // rather than lazily inside the reward block is what makes the first shaped step report
    // `phi(s_1) - phi(s_0)`; computing it after dispatch loses that delta and breaks telescoping.
    if state.config.shaping && state.shape_previous.is_none() {
        state.shape_previous = Some(shape_potential(state));
    }
    match action.kind {
        ActionKind::Noop => {}
        ActionKind::Advance => advance(state),
        // The map has no story-attack input: the stage body takes the army's swings inside the
        // round's timer loops, and the oracle env keeps this token UNKNOWN and never executes it
        // (`ordr/action_interface.py`, `ordr/env.py:10`). `build_mask` closes the family and
        // `executable_with` refuses it before this match, so the arm is unreachable; it stays
        // empty rather than inventing damage the map's cooldown clock never grants.
        ActionKind::StoryAttack => {}
        ActionKind::Fuse => {
            let fused = if let Some(ability) = token.strip_prefix("fuse:") {
                // Enforced again at execution: the mask cannot carry a cast target.
                let legal = recipe_of(state, ability).is_some_and(|recipe| {
                    crate::fusion::cast_checks_ok(recipe, pick_target_available(state))
                });
                if !legal {
                    return rejected(state, token);
                }
                fuse_recipe(state, ability)
            } else {
                greedy_fuse(state)
            };
            state.fusions += fused;
            state.fuses_this_round += fused;
        }
        ActionKind::Research => {
            if let Some(uid) = token.strip_prefix("research:") {
                research(state, uid);
            }
        }
        ActionKind::BuySupply => {
            if state.config.profile == "autonomous" {
                if state.graduated
                    || state.stock_supply <= 0
                    || state.h0ax_stock <= 0
                    || state.gold < 100
                {
                    return rejected(state, token);
                }
                state.stock_supply -= 1;
                state.h0ax_stock -= 1;
            } else {
                state.stock_supply -= 1;
            }
            // w3u h0AX ugol=100, OCF :22435 +30g refund = -70g net.
            state.gold -= 70;
            let raw = supply_pick(&mut state.rng);
            let unit = state.make_unit(&raw);
            state.army.add(unit).expect("supply unit");
        }
        ActionKind::BuyH0Ax => {
            if state.config.profile == "autonomous" {
                if state.graduated
                    || state.stock_supply <= 0
                    || state.h0ax_stock <= 0
                    || state.gold < 100
                {
                    return rejected(state, token);
                }
                state.stock_supply -= 1;
                state.h0ax_stock -= 1;
            } else {
                state.h0ax_stock -= 1;
            }
            state.gold -= 70;
            let raw = roll_h0ax(&mut state.rng);
            let unit = state.make_unit(&raw);
            state.army.add(unit).expect("h0AX unit");
        }
        ActionKind::BuyH0Az => {
            if state.high == 7 {
                state.high_t = 0.0;
            }
            state.high -= 1;
            state.gold -= 500;
            let won = high_gamble(&mut state.rng);
            state.gold += won as i32;
            state.high_won += won;
            if state.high_won >= 35_000 {
                state.graduated = true;
            }
        }
        ActionKind::BuyWood => {
            state.wood_stock -= 1;
            // w3u h0AK ugol=10000
            state.gold -= 10_000;
            state.lumber += 1;
        }
        ActionKind::BuyRare => buy_rare(state),
        ActionKind::Fortune => fortune(state),
        ActionKind::BuyH06F => buy_h06f(state),
        ActionKind::BuyH0Al => buy_h0al(state),
        ActionKind::BuyH0Aw => {
            // step36: in the autonomous profile buy_h0aw is the same wnF handler as isekai_gamble.
            if state.config.profile == "autonomous" {
                isekai_gamble(state);
            } else {
                buy_h0aw(state);
            }
        }
        ActionKind::Gamble => {
            let (gold, wood, kind) = match token {
                "gamble_h06C" => (1000, 2, "h06C"),
                "gamble_h06D" => (2000, 4, "h06D"),
                "gamble_h069" => (500, 1, "h069"),
                // w3u h06B ugol=200
                // w3u h06B ulum=1
                _ => (200, 1, "h06B"),
            };
            state.gold -= gold;
            state.lumber -= wood;
            match kind {
                "h06B" => {
                    // dnF :49515-:49560 (`:49516 set PE[DnF]=PE[DnF]+1`).
                    *state.counts.entry("PE".to_owned()).or_insert(0) += 1;
                    let picked = gamble_pick(&mut state.rng, state.map);
                    if let Some(raw) = picked {
                        let unit = state.make_unit(&raw);
                        state.grant_army_unit(unit).expect("gamble unit");
                    } else {
                        state.gamble_fails += 1;
                        // `OLo` :22502 gates `Q004` on `opo($51303034, pLo, vLo)` when quests are
                        // dealt; the un-dealt compat fallback runs only when `dealt.is_none()`.
                        if dealt.is_none() && state.gamble_fails >= 4 && !state.gamble_fail_done {
                            state.gamble_fail_done = true;
                            state.missions_done += 1;
                            let pool = state.map.pool("KE");
                            let raw = state.rng.choice(&pool);
                            let unit = state.make_unit(&raw);
                            state.army.add(unit).expect("gamble consolation");
                        }
                    }
                }
                "h06C" => {
                    // ICF :15612 `set rE[qnF]=rE[qnF]+1`; :15613-:15614: +1 콤푸 on every h06C train under PPo:3, before the fail roll.
                    *state.counts.entry("rE".to_owned()).or_insert(0) += 1;
                    if state.pv == 3 {
                        state.kompu = Some(state.kompu.unwrap_or(0) + 1);
                    }
                    // ICF :15617-:15632
                    let mut picked = None;
                    if state.rng.randint(1, 100) <= 30 {
                        state.mid_gamble_fails += 1;
                        // `sXo` :69784 gates `Q005` on `opo($51303035, QXo, IXo)` when quests are dealt.
                        if dealt.is_none() && state.mid_gamble_fails >= 4 && !state.mid_fail_done {
                            state.mid_fail_done = true;
                            state.missions_done += 1;
                        }
                    } else if state.rng.randint(1, 1000) <= 45 {
                        picked = Some("h060".to_owned());
                    } else {
                        let pool = state.map.pool("JU");
                        picked = Some(state.rng.choice(&pool));
                    }
                    if let Some(raw) = picked {
                        let unit = state.make_unit(&raw);
                        state.grant_army_unit(unit).expect("h06C unit");
                    }
                }
                "h06D" => {
                    // YnF :33798 `set EE[GnF]=EE[GnF]+1`; :33799-:33840
                    *state.counts.entry("EE".to_owned()).or_insert(0) += 1;
                    let pv = state.pv;
                    let mut branch = "fail";
                    let mut picked = None;
                    if state.rng.randint(1, 100) > 30 {
                        if pv != 1 && state.rng.randint(1, 100) <= 4 {
                            picked = Some("h05X".to_owned());
                            branch = "h05X";
                        } else {
                            let xn = if pv == 1 { 0 } else { 50 };
                            let pool = state.map.pool(if state.rng.randint(1, 100) <= xn {
                                branch = "EU";
                                "EU"
                            } else {
                                branch = "CU";
                                "CU"
                            });
                            picked = Some(state.rng.choice(&pool));
                        }
                    }
                    if let Some(raw) = picked {
                        let mut unit = state.make_unit(&raw);
                        if branch == "CU" {
                            unit.abilities.insert("A0YE".to_owned());
                        }
                        state.grant_army_unit(unit).expect("h06D unit");
                    } else {
                        state.high_gamble_fails += 1;
                        // :33801 always creates the 행운의 토큰; :33804-:33808 adds one more and
                        // +1 lumber only under pv==2.
                        let token = state.make_unit("h06G");
                        state.grant_army_unit(token).expect("h06G token");
                        if pv == 2 {
                            state.lumber += 1;
                            let bonus = state.make_unit("h06G");
                            state.grant_army_unit(bonus).expect("h06G bonus token");
                        }
                        // `vso` :74361 gates `Q006` on `opo($51303036, Aso, pso)` when quests are dealt.
                        if dealt.is_none() && state.high_gamble_fails >= 4 && !state.high_fail_done
                        {
                            state.high_fail_done = true;
                            state.missions_done += 1;
                            let n_u = state.rng.randint(1, 100) <= 99;
                            let pool = state.map.pool(if n_u { "nU" } else { "kU" });
                            let raw = state.rng.choice(&pool);
                            let unit = state.make_unit(&raw);
                            state.grant_army_unit(unit).expect("h06D fail reward");
                        }
                    }
                }
                "h069" => {
                    // mnF :61122-:61130
                    let raw = if state.rng.randint(1, 100) <= 55 {
                        "h00H"
                    } else {
                        "h010"
                    };
                    let mut unit = state.make_unit(raw);
                    if state.config.profile == "autonomous" && raw == "h00H" {
                        unit.abilities.insert("A09G".to_owned());
                    }
                    state.army.add(unit).expect("h069 unit");
                }
                _ => {}
            }
        }
        // w5o :74464-:74471: +1 select wisp and +1 lumber; registration :83548.
        ActionKind::SellShip => {
            if let Some(index) = state.army.units.iter().position(|unit| unit.raw == "h060") {
                state.army.units.remove(index);
                state.lumber += 1;
                state.select_wisps += 1;
                state.ships_sold += 1;
            }
        }
        ActionKind::Recycle => {
            let victim = token
                .strip_prefix("recycle:")
                .and_then(|uid| uid.parse().ok());
            recycle(state, victim);
        }
        ActionKind::Sell => {
            let parts: Vec<&str> = token.split(':').collect();
            if parts.len() == 3 {
                if let Ok(uid) = parts[2].parse::<u32>() {
                    sell(state, parts[1], uid);
                }
            }
        }
        ActionKind::Search => search(state),
        ActionKind::Dig => dig(state),
        ActionKind::UniqueDig => unique_dig(state),
        ActionKind::OpenChest => {
            // The body is killed first (`:62554-:62555`); the branch then pays on its own.
            let _ = open_treasure_box(state, 0);
        }
        ActionKind::OpenBundle => {
            let cast = token.strip_prefix("open_bundle:").unwrap_or("");
            open_bundle(state, cast);
        }
        ActionKind::ParseGlyph => parse_glyph(state),
        ActionKind::KcCast => kc_cast(state, token),
        ActionKind::Mission => {
            if let Some(ticket) = token.strip_prefix("mission:") {
                state.buy_mission(ticket);
            }
        }
        // CKt :8135-:8157 (e018 handlers): select_wisps -1, unit created, qt +1.
        ActionKind::SelectWisp => {
            state.select_wisps -= 1;
            let raw = if let Some(raw) = token.strip_prefix("select_wisp:") {
                raw.to_owned()
            } else {
                choose_common(state)
            };
            let unit = state.make_unit(&raw);
            state.army.add(unit).expect("select wisp unit");
            state.selects_used += 1;
            state.qt += 1;
        }
        ActionKind::Reroll => {
            let uid = action.uid_argument().unwrap_or(0);
            let Some(index) = state.army.units.iter().position(|unit| unit.uid == uid) else {
                return rejected(state, token);
            };
            let source = state.army.units.remove(index);
            let cost = if state.pv == 2 { 0 } else { 2 };
            state.rare_reroll_charges -= 1;
            state.lumber -= cost;
            let raw = loop {
                let index = state.rng.randint(0, 41) as usize;
                let candidate = state.map.oo.get(index).cloned().unwrap_or_default();
                if candidate != source.raw {
                    break candidate;
                }
            };
            let mut unit = state.make_unit(&raw);
            unit.abilities.insert("A0YE".to_owned());
            state.grant_army_unit(unit).expect("reroll unit");
        }
        ActionKind::IsekaiReroll => {
            let uid = action.uid_argument().unwrap_or(0);
            // The handler refuses in three cases (no such uid, no `A0YZ`, no token under pv!=2);
            // a refusal leaves the army untouched, so the token reports `rejected:` rather than
            // accepting an action that changed nothing.
            if !isekai_reroll(state, uid) {
                return rejected(state, token);
            }
        }
        ActionKind::Exchange => {
            if let Some(ability) = token.strip_prefix("exchange:") {
                exchange(state, ability);
            }
        }
        ActionKind::Trait => {
            // The oracle refuses an unknown track by raising inside `spells_for_track`; the port
            // reports no keys instead. Nv, map-table spells, and non-4pt traits are the autonomous additions.
            let known = token
                .strip_prefix("trait:")
                .and_then(|rest| rest.split_once('@'))
                .map(|(spell, _)| spell)
                .is_some_and(|spell| {
                    crate::item_flags::nv_trait(spell).is_some()
                        || (state.config.profile == "autonomous"
                            && (state.map.traits.handler(spell).is_some()
                                || matches!(
                                    spell,
                                    "A14Q" | "A14R" | "A14U" | "A0FO" | "A114"
                                )))
                });
            if trait_track(state).is_none() && !known {
                return rejected(state, token);
            }
            use_trait(state, token);
        }
        // Pqt :24731 / :80596 (A0VD): two e0IX and 1 lumber -> 1 trait point (10s CD).
        ActionKind::TraitEngineering => {
            if state.config.profile == "autonomous"
                && state.game_time + 1e-9 < state.trait_eng_ready_at
            {
                return rejected(state, token);
            }
            state.held_wisps -= 2;
            state.lumber -= 1;
            state.traits += 1;
            if state.config.profile == "autonomous" {
                state.trait_eng_ready_at = state.game_time + 10.0;
            }
        }
        ActionKind::Ascend => {
            if !ascend(state) {
                return rejected(state, token);
            }
        }
        ActionKind::OpenWisp => {
            state.held_wisps -= 1;
            let raw = state.wisp_pick();
            let unit = state.make_unit(&raw);
            state.army.add(unit).expect("open wisp unit");
        }
        // Rqt :22047-:22073: e0HP consumed, tO[Mto(0,12)] created, JQ reset; body activation at :35827.
        ActionKind::OpenEvolution => state.open_evolution(),
        ActionKind::OpenE017 => {
            state.held_e017 -= 1;
            let pool = state.map.pool("KE");
            let raw = state.rng.choice(&pool);
            let unit = state.make_unit(&raw);
            state.grant_army_unit(unit).expect("open e017");
        }
        ActionKind::OpenE019 => {
            state.held_e019 -= 1;
            let raw = if mto(state, 1, 100) <= 99 {
                let pool = state.map.pool("HE");
                let raw = state.rng.choice(&pool);
                let mut unit = state.make_unit(&raw);
                unit.abilities.insert("A0YE".to_owned());
                unit
            } else {
                let pool = state.map.pool("VE");
                let raw = state.rng.choice(&pool);
                state.make_unit(&raw)
            };
            state.grant_army_unit(raw).expect("open e019");
        }
        ActionKind::OpenE016 => {
            state.held_e016 -= 1;
            let pool = state.map.pool("oS");
            let raw = state.rng.choice(&pool);
            let unit = state.make_unit(&raw);
            state.grant_army_unit(unit).expect("open e016");
        }
        ActionKind::OpenE015 => {
            state.held_e015 -= 1;
            let pool = state.map.pool("cW");
            let raw = state.rng.choice(&pool);
            let unit = state.make_unit(&raw);
            state.grant_army_unit(unit).expect("open e015");
        }
        ActionKind::OpenE01A => {
            state.held_e01a -= 1;
            if let Some(rect) = token.strip_prefix("open_e01A:") {
                open_e01a(state, rect);
            }
        }
        ActionKind::Navigate => navigate(state, token),
        // RcF :26724-:26755: clone an own special unit and spend one A09C charge.
        ActionKind::Wildcard => {
            let uid = action.uid_argument().unwrap_or(0);
            let Some(unit) = state.army.get(uid) else {
                return rejected(state, token);
            };
            if !is_special(state, &unit.raw) {
                return rejected(state, token);
            }
            let raw = unit.raw.clone();
            let clone = state.make_unit(&raw);
            state.grant_army_unit(clone).expect("wildcard clone");
            state.wildcard_charges -= 1;
        }
        // RcF :26749 clones a Player(7) board unit (:26741 legality); one charge spent.
        ActionKind::WildcardBoard => {
            if let Some(raw) = token.strip_prefix("wildcard_board:") {
                let clone = state.make_unit(raw);
                state.grant_army_unit(clone).expect("wildcard board clone");
                state.wildcard_charges -= 1;
            }
        }
        ActionKind::Warehouse => warehouse(state, token),
        ActionKind::BerryShop => berry_shop(state, token),
        ActionKind::Alchemy => alchemy(state, token),
        ActionKind::Quest => {
            if let Some(code) = token.strip_prefix("quest:") {
                quest(state, code);
            }
        }
        ActionKind::QuestSwap => {
            // `B1t` :6636-:6660 (sync QUST_INDX :83982): the guard at :6645 rejects before any
            // draw; an accepted swap draws `Mto(0,a1t)` at :6652 and only then returns the old
            // code to the pool (:6656-:6657). The stream is the shared `OI` (`Mto` :4111).
            if let (Some(dealt), Some(slot)) = (dealt.as_mut(), token.strip_prefix("quest_swap:")) {
                if let Ok(slot) = slot.parse::<usize>() {
                    dealt.swap(&mut state.shared, slot, state.round, 0);
                }
                state.archaeologist_assigned[0] = (0..crate::quest::SLOTS)
                    .any(|s| dealt.slot(0, s) == Some(crate::nav::ARCHAEOLOGIST_QUEST));
                state.oi = state.shared.state();
            }
        }

        ActionKind::Hidden => {
            if let Some(name) = token.strip_prefix("hidden:") {
                hidden(state, name);
            }
        }
        ActionKind::IsekaiGamble => isekai_gamble(state),
        ActionKind::AttackOrder | ActionKind::PatrolOrder | ActionKind::SmartOrder => {
            // Movement only: the army walks a straight line to the ordered point at the slowest
            // mobile `umvs`. Attack acquisition, the patrol return leg and smart's contextual
            // resolution are not modelled and are stated in the audit residual.
            let kind = match action.kind {
                ActionKind::AttackOrder => crate::episode::OrderKind::Attack,
                ActionKind::PatrolOrder => crate::episode::OrderKind::Patrol,
                _ => crate::episode::OrderKind::Smart,
            };
            if let Some(point) = parse_order_point(token) {
                state.issue_army_order(kind, point);
            }
        }
        ActionKind::Move | ActionKind::Stop => {
            // Under `autonomous`, `move:<uid>:<entry|exit|oc|start>` queues a walked polyline on
            // `war3map.wpm` at the unit's `umvs` instead of teleporting `unit.position` in 0.0s,
            // and `stop:<uid>` halts that unit's walk; `compat` preserves exact oracle behavior.
            let Some(uid) = action.uid_argument() else {
                return rejected(state, token);
            };
            let Some(unit_index) = state.army.units.iter().position(|unit| unit.uid == uid) else {
                return rejected(state, token);
            };
            let autonomous = state.config.profile == "autonomous";
            if autonomous {
                let u = &state.army.units[unit_index];
                if u.has_ability("A0TJ") || state.map.umvs_or(&u.raw, 0.0) <= 0.0 {
                    return rejected(state, token);
                }
            }
            let mut parts = token.split(':');
            parts.next();
            parts.next();
            if action.kind == ActionKind::Stop {
                let removed_unit = state.unit_move_orders.remove(&uid).is_some();
                if !removed_unit || state.army_order.is_some() {
                    state.army_order = None;
                }
                return StepOutcome {
                    reward: 0.0,
                    done: state.terminated(),
                    info: format!("accepted:{token}"),
                    accepted: true,
                };
            }
            let Some(name) = parts.next() else {
                return rejected(state, token);
            };
            let Some(index) = MOVE_TARGETS.iter().position(|target| *target == name) else {
                return rejected(state, token);
            };
            let destination = ARMY_ORDER_POINTS[index];
            if autonomous {
                let start = state.army.units[unit_index].position;
                let points = state
                    .map
                    .pathing()
                    .and_then(|grid| grid.walk_route(start, destination))
                    .map(|route| route.points)
                    .unwrap_or_else(|| vec![start, destination]);
                let key = crate::spell::body_key(crate::spell::Body::Army(uid));
                state.spell_body_orders.remove(&key);
                state.spell_body_order_goals.remove(&key);
                state.unit_move_orders.insert(uid, points);
            } else if let Some(unit) = state.army.units.get_mut(unit_index) {
                unit.position = destination;
            }
        }
        ActionKind::Cast => {
            // FOUNDATION checkpoint 57: `cast:<uid>[:<ability>]` records the player's order for the
            // army body; the round serves it on the engine's terms
            // (`episode::RoundCombat::run_army_kit`). An order naming a row the body does not carry
            // is refused rather than silently retargeted.
            let mut parts = token.split(':');
            parts.next();
            let uid = parts.next().and_then(|uid| uid.parse::<crate::unit::UnitId>().ok());
            let ability = parts.next();
            let Some(uid) = uid else {
                return rejected(state, token);
            };
            if !state.order_army_cast(uid, ability) {
                return rejected(state, token);
            }
        }
        ActionKind::CombineToken => combine_token(state),
        ActionKind::LumberGamble => lumber_gamble(state),
        ActionKind::ConvertDig => convert_dig(state),
        ActionKind::BundleGold => bundle_gold(state),
        ActionKind::UseItem => {
            if let Some(id) = token.strip_prefix("use_item:") {
                use_dig_item(state, id);
            }
        }
        ActionKind::Wait => {
            return rejected(state, token);
        }
    }

    // `env._quest_slot_done` (:64634 `opo`): a dealt slot whose requirement the army now meets
    // completes on the spot and pays its reward. Without this the slot stays open forever, so no
    // player ever reaches `Q001`/`Q009`/`Q010`/`Q017` and the top-tier abilities A905/A906/A907/
    // A909 never exist. The oracle drives this from a periodic trigger; here every step rechecks.
    if let Some(dealt) = dealt.as_mut() {
        for slot in 0..crate::quest::SLOTS {
            let Some(code) = dealt.slot(0, slot) else {
                continue;
            };
            if !dealt.opo(code, 0, slot) || !quest_met(state, code) {
                continue;
            };
            if dealt.complete(code, 0) {
                apply_quest_reward(state, code);
                state.quests.insert(code.to_owned(), "done".to_owned());
                state.quests_done += 1;
                state.quest_log.push(code.to_owned());
            }
        }
    }
    if state.config.profile == "autonomous" {
        // env._stamp_commons: every created common carries A07Y (or A0TJ when Ao is on).
        let tag = if state.ao { "A0TJ" } else { "A07Y" };
        for unit in &mut state.army.units {
            if is_common(&unit.raw) && !unit.has_ability("A07Y") && !unit.has_ability("A0TJ") {
                unit.abilities.insert(tag.to_owned());
            }
        }
    }
    // The map's own reward is terminal-only (+/-1 on the transition, 0.0 on every other step).
    // Shaping is added on top of it and never replaces it: `terminated`, `lost` and the win
    // predicate are read exactly as above, so a shaped run and an unshaped run agree on every
    // outcome and differ only in the gradient the learner sees.
    let map_reward = if !was_terminal && state.terminated() {
        if state.lost {
            -1.0
        } else {
            1.0
        }
    } else {
        0.0
    };
    let mut reward = map_reward;
    if state.config.shaping {
        // Potential-based shaping with a discount of 1: `r' = r + phi(s') - phi(s)`. Because the
        // correction telescopes over an episode, the return of any trajectory equals the map's own
        // return shifted by a constant that depends only on the endpoints, so this cannot make a
        // losing policy look better than a winning one in the limit.
        let previous = state.shape_previous.unwrap_or_else(|| shape_potential(state));
        let current = shape_potential(state);
        reward = map_reward + current - previous;
        state.shape_previous = Some(current);
    }
    // `k9o` :56382-:56391 runs on the game-end trigger behind `if bs then return` (:56370-:56373),
    // and the terminal transition below is that one-shot: every later step refuses before dispatch.
    if !was_terminal && state.terminated() && !state.lost {
        grant_clear_berries(state, dealt.as_deref());
    }
    state.status = if state.lost {
        EpisodeStatus::Lost
    } else if state.round >= state.end_round() {
        EpisodeStatus::Cleared
    } else {
        EpisodeStatus::Running
    };
    StepOutcome {
        reward,
        done: state.terminated(),
        info: format!("accepted:{token}"),
        accepted: true,
    }
}

pub(crate) fn rejected(state: &EpisodeState, token: &str) -> StepOutcome {
    StepOutcome {
        reward: 0.0,
        done: state.terminated(),
        info: format!("rejected:{token}"),
        accepted: false,
    }
}
