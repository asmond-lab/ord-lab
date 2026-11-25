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
    if state.hidden_done.contains(name) {
        return;
    }
    if deadline.is_some_and(|round| state.round >= round) {
        return;
    }
    let any_air = state
        .army
        .units
        .iter()
        .any(|unit| is_air_unit(state, &unit.raw));
    if !any_air {
        return;
    }
    let round_time = f64::from(state.config.round_seconds(state.round));
    let autonomous = state.config.profile == "autonomous";
    let policy = state.weapon_policy();
    // The raid is the air units' own attack, so it is priced the way every other unit attack is:
    // each raider's `unit_dps` under the profile's weapon policy, times the map's
    // attack-type x defence-type row for its `ua1t` against the target's own `udty`
    // (`war3mapMisc` `DamageBonus*`, `MapData::type_multiplier`). `compat` keeps the frozen
    // oracle's terms exactly: the sentinel DPS and no typing (`? 1.0`), so the golden replay's
    // bytes do not move.
    let target_raw = crate::hidden::target_raw(name).unwrap_or_default();
    let dps: f64 = state
        .army
        .units
        .iter()
        .filter(|unit| is_air_unit(state, &unit.raw))
        .map(|unit| {
            let dps = crate::episode::unit_dps_with(state.map, &unit.raw, &state.levels, policy);
            if autonomous {
                dps * state.map.type_multiplier(&unit.raw, target_raw)
            } else {
                dps
            }
        })
        .sum::<f64>();
    let window = if state.config.profile == "autonomous" {
        let Some(travel) = air_raid_seconds(state, name) else {
            return;
        };
        let owed = state.hidden_travel.get(name).copied().unwrap_or(travel);
        let spent = owed.min(round_time);
        let left = owed - spent;
        if left > 0.0 {
            state.hidden_travel.insert(name.to_owned(), left);
        } else {
            state.hidden_travel.remove(name);
        }
        round_time - spent
    } else {
        round_time
    };
    let damage = dps * window;
    // The target's armour reduction at the map's own `DefenseArmor` (0.02, `war3mapMisc.txt`) for a
    // policy run: the same one constant every other damage site uses. `compat` keeps the engine's
    // stock 0.06 the frozen oracle read, so its golden replay stays bit-identical.
    let cut = if autonomous {
        crate::misc::armor_multiplier_with(*armor, state.map.misc.defense_armor())
    } else {
        crate::episode::armor_multiplier(*armor)
    };
    if let Some(hp) = state.hidden_hp.get_mut(name) {
        *hp -= damage * cut;
    }
    if state.hidden_hp.get(name).copied().unwrap_or(0.0) <= 0.0 {
        state.hidden_done.insert(name.to_owned());
        state.hidden_travel.remove(name);
        hidden_reward(state, reward);
        // Seven of the eight `UO` bodies are these hidden-target deaths (`C5o` :7697, `CVt` :8462,
        // `HUt` :14616, `ilt` :55296, `pqt` :64871, `rmt` :68744, `yxF` :78686); the eighth is
        // the treasure-hunter body `lOF` (:58663), charged by `search` below.
        if state.config.profile == "autonomous" {
            hidden_death_bodies(state, name);
        } else {
            // compat keeps the frozen-golden count: every hidden death charges `UO`.
            record_shared_mission(state);
        }
    }
    let air: Vec<u32> = state
        .army
        .units
        .iter()
        .filter(|unit| is_air_unit(state, &unit.raw))
        .map(|unit| unit.uid)
        .collect();
    state.hidden_air_raid = air.into_iter().collect();
    advance(state);
    state.hidden_air_raid.clear();
}

/// The cited travel time of the air-only raid: the slowest positive `umvs` among the raiding air
/// units, read the way `EpisodeState::story_walk_seconds` reads the whole army. `None` when no
/// air unit has a positive movespeed, so an immobile flight never engages.
pub(crate) fn air_raid_seconds(state: &EpisodeState, name: &str) -> Option<f64> {
    let min_speed = state
        .army
        .units
        .iter()
        .filter(|unit| is_air_unit(state, &unit.raw))
        .map(|unit| state.map.real_or(&unit.raw, "umvs", 0.0))
        .filter(|speed| *speed > 0.0)
        .reduce(f64::min)?;
    crate::hidden::hidden_raid_seconds(name, min_speed)
}

pub(crate) fn is_air_unit(state: &EpisodeState, raw: &str) -> bool {
    state.map.text(raw, "umvt").trim() == "fly"
        || state.map.unit_abilities(raw).iter().any(|a| a == "A1BE")
}

pub(crate) fn hidden_reward(state: &mut EpisodeState, reward: &str) {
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
            // `fwt` :52191 `call IUt(qwt,1)`.
            state.grant_h0aw_tickets(1);
        }
        "seaking" => {
            state.gold += 3000;
            // `C5o` :7718 `call IUt(n5o,1)`.
            state.grant_h0aw_tickets(1);
            state.select_wisps += 1;
        }
        "bell" => {
            state.gold += 3000;
            state.select_wisps += 1;
            // `rmt` :68755 -> `mmt` :68726 `call DAo(Player(imt),1,0)` (:5446-:5458 caps `Ov` at 10)
            // and :68727-:68738 `if Mto(1,$64)<=5 then ... call myo(Player(imt),$41493031) endif`.
            if state.config.profile == "autonomous" {
                state.dig_stack = (state.dig_stack + 1).min(10);
                if mto(state, 1, 100) <= 5 {
                    let _ = claim_myo(state, "AI01");
                }
            }
        }
        "door" => {
            state.gold += 20_000;
            state.select_wisps += 2;
        }
        "ghosts" => {
            state.gold += 3000;
            state.lumber += 1;
        }
        "alabasta" => state.select_wisps += 1,
        "dressrosa" => state.lumber += 2,
        "admiral" => {
            state.lumber += 1;
            state.traits += 1;
        }
        _ => {}
    }
}
