//! The berry, warehouse, alchemy, and hidden subsystems the step reaches.

use super::*;

/// `k9o` :56384-:56391: `gE[p] += cv[p]`, then `+1` when `Lp==6 and qp[p]==0` (:56385-:56386) and
/// `+1` when all three personal missions `dA[p*3..p*3+2]` are done (:56389-:56390). `cv[p]` is 1
/// (:57266), +1 only in the `Lp==6` 악몽 branch (:5134-:5137).
///
/// Modelled terms: `lp` is the episode difficulty (`Lp` is set from the difficulty picker at
/// :25602-:25727) and `all_personal_missions` reads the three dealt slots' `dA` flags (player 0).
///
/// Approximation: the map tests `qp[p]==0`, and `qp` is only written when round 65 ends
/// (`:62327` / `:62332 set qp[t0o]=iv[t0o]`). [`EpisodeState::qp`] now carries that snapshot and
/// is updated at the transition the oracle uses, so this site reads the map's value rather than
/// the live line. Easy clears entering round 41 and Normal entering round 51, where the snapshot
/// never runs and `qp` stays 0; only 악몽 (`Lp==6`) reads the branch, and its clear is the round
/// that took the snapshot.
pub(crate) fn grant_clear_berries(state: &mut EpisodeState, dealt: Option<&QuestState>) {
    let lp = i64::from(state.config.difficulty as i32);
    let unit_count_zero = state.qp == 0;
    let all_personal_missions =
        dealt.is_some_and(|dealt| (0..crate::quest::SLOTS).all(|slot| dealt.is_done(0, slot)));
    let clears_so_far = state.config.clear_count.max(0);
    let gain =
        crate::berry::clear_gain(lp, unit_count_zero, all_personal_missions, clears_so_far);
    state.berries += gain.total;
}

/// `env._warehouse`: A07Y/A0TJ swap for commons, plus the Ao toggle. Map: WNF :32072,
/// jNF :55750, Pho :24516.
pub(crate) fn warehouse(state: &mut EpisodeState, token: &str) {
    let parts: Vec<&str> = token.split(':').collect();
    if parts.len() < 2 {
        return;
    }
    if parts[1] == "ao_toggle" {
        state.ao = !state.ao;
        return;
    }
    let Some(uid) = parts.get(2).and_then(|v| v.parse::<u32>().ok()) else {
        return;
    };
    let Some(unit) = state.army.get_mut(uid) else {
        return;
    };
    if !is_common(&unit.raw) {
        return;
    }
    match parts[1] {
        "store" if unit.has_ability("A07Y") => {
            unit.abilities.remove("A07Y");
            unit.abilities.insert("A0TJ".to_owned());
        }
        "take" if unit.has_ability("A0TJ") => {
            unit.abilities.remove("A0TJ");
            unit.abilities.insert("A07Y".to_owned());
        }
        _ => {}
    }
}

/// `env._berry_shop`: TDo skins (20-26) and aDo berry titles (39/40/42).
/// Map: skins :28427-:28450, titles :35332-:35382, costs :84696-:84702 and :84791-:84794.
/// The catalog rows and both decision rules live in [`crate::berry`]; this is only the token parser.
/// `oit` `:63190-:63244`: A0J2 destroys one owned special/rare unit and creates the UNIT
/// ingredients of every 조합 recipe that produces its rawcode at the player start location.
pub(crate) fn alchemy(state: &mut EpisodeState, token: &str) {
    let uid: UnitId = match token.strip_prefix("alchemy:").and_then(|v| v.parse().ok()) {
        Some(uid) => uid,
        None => return,
    };
    if !state.kc.levels.contains_key("A0J2")
        || state.kc.removed.contains("A0J2")
        || state.kc.mana < 100.0
        || state.kc.cooldowns.get("A0J2").copied().unwrap_or(0.0) > state.game_time + 1e-9
    {
        return;
    }
    let Some(index) = state.army.units.iter().position(|unit| unit.uid == uid) else {
        return;
    };
    let raw = state.army.units[index].raw.clone();
    let abilities: Vec<String> = state.army.units[index].abilities.iter().cloned().collect();
    if !crate::nav::alchemy_target_legal(&raw, &abilities) {
        return;
    }
    state.kc.mana -= 100.0;
    state
        .kc
        .cooldowns
        .insert("A0J2".to_owned(), state.game_time + 5.0);
    state.army.units.remove(index);
    let recipes: Vec<&crate::fusion::Recipe> =
        state.map.recipes.iter().map(|(_, recipe)| recipe).collect();
    for (ingredient, count) in crate::nav::alchemy_ingredients(&raw, &recipes) {
        for _ in 0..count {
            let unit = state.make_unit(&ingredient);
            state.army.add(unit).expect("alchemy ingredient");
        }
    }
}

pub(crate) fn berry_shop(state: &mut EpisodeState, token: &str) {
    let parts: Vec<&str> = token.split(':').collect();
    if parts.len() < 3 {
        return;
    }
    if parts[1] == "title" {
        let Ok(tid) = parts[2].parse::<i64>() else {
            return;
        };
        if state.config.profile == "autonomous" && state.berry_titles.contains(&tid) {
            return;
        }
        let Some(claim) =
            crate::berry::claim_title(tid, state.config.clear_count.max(0), state.berries, 0)
        else {
            return;
        };
        if !claim.allowed {
            return;
        }
        state.berries = claim.berries_after;
        state.berry_titles.insert(tid);
        return;
    }
    if parts.len() != 4 || parts[1] != "skin" {
        return;
    }
    let raw = parts[2].to_owned();
    let Ok(sid) = parts[3].parse::<i64>() else {
        return;
    };
    let owned = state.berry_unlocks.contains(&(raw.clone(), sid));
    let (allowed, berries_after) = crate::berry::buy_skin(sid, state.berries, owned);
    if !allowed {
        return;
    }
    state.berries = berries_after;
    state.berry_unlocks.insert((raw, sid));
    // TDo :28427-:28450 also calls `Dlo` (unlock `BE`) and `klo` (frame refresh); the oracle models
    // the purchase and the unlock only, so no ability is invented here.
}

/// `env._hidden`: the single `cited-air` fidelity track.
/// Map spawns: n00E :19046, n00F :73613, n00G :10076, o02N :36495, o02Q :8473;
/// destructables B004 :81353, B005 :81354, B008 :81355; story targets n002 :4167, n00C :31796.
/// `cited-air` eligibility is `umvt == fly` or A1BE; the track defaults to off.
///
/// Under the `autonomous` profile the raid is charged the cited straight-line air travel from the
/// player-0 start rect ([`crate::hidden::hidden_raid_seconds`], the same geometry
/// `story_engage_seconds` ports): seconds still owed are deducted from this round's attack window
/// and any remainder is carried into the next raid. The `compat` profile charges no travel, so
/// its golden replay stays bit-identical.
pub(crate) fn hidden_target_allowed(state: &EpisodeState, name: &str) -> bool {
    if state.config.profile == "autonomous" {
        match name {
            // `pqt` :64871 (Stage 1 `n002`) & `ilt` :55296 (Stage 10 `n00C`) fire on Story death,
            // never as standalone `hidden:*` raids.
            "alabasta" | "dressrosa" => false,
            "creep2" => state.hidden_done.contains("creep1"),
            "creep3" => state.hidden_done.contains("creep2"),
            "admiral" => state.hidden_done.contains("door"),
            _ => true,
        }
    } else {
        name != "admiral" || state.hidden_done.contains("door")
    }
}

pub(crate) fn is_air_unit_for(state: &EpisodeState, unit: &Attacker) -> bool {
    if state.config.profile != "autonomous" {
        return is_air_unit(state, &unit.raw);
    }
    !unit.has_ability("A0TJ")
        && state.map.unit_is_armed(&unit.raw)
        && state.map.umvs_or(&unit.raw, 0.0) > 0.0
        && is_air_unit(state, &unit.raw)
}

pub(crate) fn is_blink_unit(state: &EpisodeState, unit: &Attacker) -> bool {
    !unit.has_ability("A0TJ")
        && state.map.unit_is_armed(&unit.raw)
        && state.map.umvs_or(&unit.raw, 0.0) > 0.0
        && state
            .map
            .blink_abilities
            .iter()
            .any(|ab| unit.has_ability(ab))
}

pub(crate) fn raider_eligible(state: &EpisodeState, name: &str, unit: &Attacker) -> bool {
    if state.config.profile == "autonomous" && name == "ghosts" {
        is_blink_unit(state, unit)
    } else {
        is_air_unit_for(state, unit)
    }
}

pub(crate) fn autonomous_raid_dps(
    state: &EpisodeState,
    name: &str,
    target_raw: &str,
    armor: f64,
) -> f64 {
    let map = state.map;
    let cut = crate::misc::armor_multiplier_with(armor, map.misc.defense_armor());
    let trait_track = crate::episode::parse_trait_track(&state.config.trait_effect_track)
        .unwrap_or(TraitTrack::Verified);
    let no_procs = matches!(
        name,
        "door" | "bell" | "ghosts" | "creep1" | "creep2" | "creep3"
    );
    state
        .army
        .units
        .iter()
        .filter(|unit| raider_eligible(state, name, unit))
        .map(|unit| {
            let bonus = map.upgrades.bonus(&unit.raw, &state.levels);
            let ub_as = map.upgrades.attack_speed_bonus(&unit.raw, &state.levels);
            let avg_dice = unit.dice as f64 * (unit.sides + 1) as f64 / 2.0;
            let white = unit.dmg as f64
                + bonus
                + crate::episode::hero_damage(unit, map, true)
                + avg_dice;
            let green = if unit.has_ability("A0VQ") {
                25_000.0
            } else {
                0.0
            } + crate::episode::army_orb_bonus(map, &unit.raw);
            let pct_white = state.item_dmg + state.gorosei_player_damage();
            let (mult, hit_bonus) = crate::episode::expected_mult(map, &unit.raw);
            let swing = (white * (1.0 + pct_white).max(0.0) + green) * mult + hit_bonus;
            let aura_as = crate::episode::hero_attack_speed(unit, map, true)
                + ub_as
                + state.gorosei_player_as();
            let interval = crate::episode::attack_interval(
                unit,
                unit.cd,
                state.item_as,
                aura_as,
                0.0,
                true,
            )
            .max(0.01);
            let phys_dps = (swing / interval) * map.type_multiplier(&unit.raw, target_raw) * cut;
            let proc_dps = if no_procs {
                0.0
            } else if let Some(skill) =
                crate::traits::attacker_skill(unit, &map.skills, trait_track)
            {
                let mean = (skill.lo + skill.hi) / 2.0;
                let ak = skill
                    .attack
                    .as_deref()
                    .and_then(crate::misc::AttackKind::from_jass);
                let tm = map.type_multiplier_kind(ak, target_raw);
                let expected_hit = crate::episode::proc_amount_typed_for(
                    skill.damage * mean + skill.flat,
                    armor,
                    skill.damage_type.as_deref(),
                    map.misc.defense_armor(),
                    tm,
                    true,
                );
                skill.chance * expected_hit / interval
            } else {
                0.0
            };
            phys_dps + proc_dps
        })
        .sum()
}

pub(crate) fn hidden(state: &mut EpisodeState, name: &str) {
    if state.config.hidden_track != "cited-air" {
        return;
    }
    let Some((_, _, armor, reward, deadline)) = crate::episode::HIDDEN_TARGETS
        .iter()
        .find(|row| row.0 == name)
    else {
        return;
    };
    if !hidden_target_allowed(state, name) {
        return;
    }
    if state.hidden_done.contains(name) {
        return;
    }
    if deadline.is_some_and(|round| state.round >= round) {
        return;
    }
    let raiders: Vec<UnitId> = state
        .army
        .units
        .iter()
        .filter(|unit| raider_eligible(state, name, unit))
        .map(|unit| unit.uid)
        .collect();
    if raiders.is_empty() {
        return;
    }
    let round_time = f64::from(state.config.round_seconds(state.round));
    let autonomous = state.config.profile == "autonomous";
    if !autonomous {
        let policy = state.weapon_policy();
        let dps: f64 = state
            .army
            .units
            .iter()
            .filter(|unit| is_air_unit(state, &unit.raw))
            .map(|unit| crate::episode::unit_dps_with(state.map, &unit.raw, &state.levels, policy))
            .sum();
        let cut = crate::episode::armor_multiplier(*armor);
        if let Some(hp) = state.hidden_hp.get_mut(name) {
            *hp -= dps * round_time * cut;
        }
        if state.hidden_hp.get(name).copied().unwrap_or(0.0) <= 0.0 {
            state.hidden_done.insert(name.to_owned());
            state.hidden_travel.remove(name);
            hidden_reward(state, reward);
            record_shared_mission(state);
        }
        state.hidden_air_raid = raiders.into_iter().collect();
        advance(state);
        state.hidden_air_raid.clear();
        return;
    }

    let Some(travel) = air_raid_seconds(state, name) else {
        return;
    };
    if state.hidden_active_target.as_deref() != Some(name) {
        state.hidden_travel.retain(|k, _| k == name);
        state.hidden_active_target = Some(name.to_owned());
    }
    let extra_return = raiders
        .iter()
        .filter_map(|uid| state.hidden_return_until.remove(uid))
        .fold(0.0f64, f64::max);
    let owed = state.hidden_travel.get(name).copied().unwrap_or(travel) + extra_return;
    let spent = owed.min(round_time);
    let left = owed - spent;
    if left > 0.0 {
        state.hidden_travel.insert(name.to_owned(), left);
    } else {
        state.hidden_travel.remove(name);
    }
    let window = round_time - spent;
    let target_raw = crate::hidden::target_raw(name).unwrap_or_default();
    let target_regen = state
        .map
        .spell_life(target_raw)
        .map(|(_, regen)| regen)
        .unwrap_or(0.0);
    let max_hp = state.hidden_max_hp(name);
    let dps = autonomous_raid_dps(state, name, target_raw, *armor);
    let mut killed = false;
    let mut finish_t = round_time;
    if let Some(hp) = state.hidden_hp.get_mut(name) {
        if *hp > 0.0 && *hp < max_hp && target_regen > 0.0 {
            *hp = (*hp + target_regen * spent).min(max_hp);
        }
        if window > 0.0 {
            let net_dps = dps - target_regen;
            if net_dps > 0.0 {
                let ttk = *hp / net_dps;
                if ttk <= window + 1e-9 {
                    *hp = 0.0;
                    killed = true;
                    finish_t = spent + ttk;
                } else {
                    *hp -= net_dps * window;
                }
            } else if *hp < max_hp {
                *hp = (*hp - net_dps * window).min(max_hp);
            }
        }
    }

    state.hidden_air_raid = raiders.iter().copied().collect();
    advance(state);
    state.hidden_air_raid.clear();

    if killed {
        if finish_t + travel > round_time + 1e-9 {
            let rem = (finish_t + travel) - round_time;
            for uid in raiders {
                if uid != 0 {
                    state.hidden_return_until.insert(uid, rem);
                }
            }
        }
        state.hidden_travel.remove(name);
        state.hidden_active_target = None;
        if !state.lost {
            state.hidden_done.insert(name.to_owned());
            hidden_reward(state, reward);
            hidden_death_bodies(state, name);
        }
    }
}

/// The cited travel time of the raid: the slowest positive `umvs` among eligible raiders
/// (`is_blink_unit` for `ghosts`, `is_air_unit_for` otherwise), read the way
/// `EpisodeState::story_walk_seconds` reads the whole army. Under `autonomous`, `creep1/2/3` all
/// spawn in Player 0's `YW[0] = bh` rect (`-8448, -7552`).
pub(crate) fn air_raid_seconds(state: &EpisodeState, name: &str) -> Option<f64> {
    let min_speed = state
        .army
        .units
        .iter()
        .filter(|unit| raider_eligible(state, name, unit))
        .map(|unit| state.map.real_or(&unit.raw, "umvs", 0.0))
        .filter(|speed| *speed > 0.0)
        .reduce(f64::min)?;
    let route_name = if state.config.profile == "autonomous"
        && matches!(name, "creep1" | "creep2" | "creep3")
    {
        "creep1"
    } else {
        name
    };
    crate::hidden::hidden_raid_seconds(route_name, min_speed)
}

pub(crate) fn is_air_unit(state: &EpisodeState, raw: &str) -> bool {
    state.map.text(raw, "umvt").trim() == "fly"
        || state.map.unit_abilities(raw).iter().any(|a| a == "A1BE")
}

pub(crate) fn hidden_reward(state: &mut EpisodeState, reward: &str) {
    let autonomous = state.config.profile == "autonomous";
    match reward {
        "creep1" => {
            state.gold += 1000;
            state.lumber += 1;
        }
        "creep2" => {
            if state.rng.randint(1, 2) == 2 {
                let unit = state.make_unit("h060");
                state.army.add(unit).expect("creep2 unit");
                state.lumber += 2;
            } else {
                state.lumber += 7;
            }
        }
        "creep3" => {
            state.gold += 5000;
            state.lumber += 1;
            // `fwt` :52191 `call IUt(qwt,1)` and `JDt :16771` `call DAo(Player,1,0)`.
            state.grant_h0aw_tickets(1);
            if autonomous {
                state.dig_stack = (state.dig_stack + 1).min(10);
            }
        }
        "seaking" => {
            // `C5o` :7714-7718 (`+3000g`, `select_wisps += 1`, `IUt(1)`) + `w3u` `o02N.ubba = 5000`
            // + `DAo(1)` dig stack.
            state.gold += if autonomous { 8000 } else { 3000 };
            state.grant_h0aw_tickets(1);
            state.select_wisps += 1;
            if autonomous {
                state.dig_stack = (state.dig_stack + 1).min(10);
            }
        }
        "bell" => {
            state.gold += 3000;
            if autonomous {
                // `rmt :68755 -> mmt :68724`: `yEt(1)` (random pending wisp), NOT `XEt` select wisp.
                state.pending_wisps += 1;
                state.dig_stack = (state.dig_stack + 1).min(10);
                if mto(state, 1, 100) <= 5 {
                    let _ = claim_myo(state, "AI01");
                }
            } else {
                state.select_wisps += 1;
            }
        }
        "door" => {
            state.gold += 20_000;
            state.select_wisps += 2;
            if autonomous {
                state.dig_stack = (state.dig_stack + 1).min(10);
            }
        }
        "ghosts" => {
            state.gold += 3000;
            state.lumber += 1;
            if autonomous {
                state.dig_stack = (state.dig_stack + 1).min(10);
            }
        }
        "alabasta" => state.select_wisps += 1,
        "dressrosa" => state.lumber += 2,
        "admiral" => {
            state.lumber += 1;
            state.traits += 1;
            if autonomous {
                // `CVt :8463-8477` + `HUt :14636-14642`: random 1..=3 admiral dummy grants
                // permanent global `A0KX` (`+4% AS`), `A0KW` (`+5% dmg`), or `A0KY` (`-7% enemy MS`).
                let ab = match mto(state, 1, 3) {
                    1 => "A0KX",
                    2 => "A0KW",
                    _ => "A0KY",
                };
                if let Some(&(ext, rad)) = state.map.aura_ext_rows.get(ab) {
                    if !state.item_aura_extents.iter().any(|(id, _, _)| id == ab) {
                        state.item_aura_extents.push((ab.to_owned(), ext, rad));
                    }
                }
            }
        }
        _ => {}
    }
}
