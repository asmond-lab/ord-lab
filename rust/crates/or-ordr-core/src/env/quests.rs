//! The quest, exchange, and trait-token handlers, with the quest table they read.

use super::*;

pub(crate) type QuestRow = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    i64,
    i64,
    bool,
);

/// `episode.QUEST_SPECS`: (abilities, types, select wisps, lumber, needs hero).
pub(crate) const QUEST_SPECS: &[QuestRow] = &[
    ("Q001", &["A907"], &[], 1, 0, false),
    ("Q002", &["A0QH"], &[], 1, 0, false),
    ("Q017", &["A909"], &[], 0, 5, false),
    ("Q008", &["A07O"], &[], 2, 0, true),
    ("Q009", &["A905"], &[], 2, 0, false),
    ("Q010", &["A906"], &[], 2, 0, false),
    ("Q003", &[], &["h067", "h08O", "H0BK"], 3, 0, false),
];

pub(crate) fn quest_met(state: &EpisodeState, code: &str) -> bool {
    // `fjF` :51989-:52005: `Q001` (`오늘만산다`) completes on `qt[djF] >= 11`, the select-wisp use
    // count. `QIo` :24937-:24960: `Q002` (`목재수집`) completes on `EJ[FIo] >= 9`. Both are counters,
    // not army abilities, so the table-driven check below can never satisfy them.
    match code {
        "Q001" => return state.qt >= 11,
        "Q002" => return state.lumber_gathered >= 9,
        _ => {}
    }
    let Some((_, abilities, types, _, _, needs_hero)) =
        QUEST_SPECS.iter().find(|row| row.0 == code)
    else {
        return false;
    };
    state.army.units.iter().any(|unit| {
        if types.contains(&unit.raw.as_str()) {
            return true;
        }
        let abis = state.map.unit_abilities(&unit.raw);
        if abilities
            .iter()
            .any(|ability| abis.iter().any(|a| a == ability))
        {
            return !*needs_hero || is_hero_unit(state, &unit.raw);
        }
        false
    })
}

/// Hero predicate. The installed WC3 base data settles this: `upro` is non-empty on exactly 123
/// units; `upra` (Primary) and the numeric `ustr` field are the identical 123; `uhab` covers only
/// 103 units (it misses 20 campaign story heroes), and `AInv` 121 (a strict subset), so neither can
/// be the predicate. `utyp` has no hero bit (it is a comma list of Mechanical/undead/...). The
/// map's own hero test only ever sees A07O carriers - 60 units, 58 uppercase H0xx with `upro` plus
/// h04S/h04O without - and this proxy agrees with the measured set on all 60.
pub(crate) fn is_hero_unit(state: &EpisodeState, raw: &str) -> bool {
    match state.map.field(raw, "upro") {
        Some(crate::objects::FieldValue::Str(text)) => !text.is_empty(),
        Some(crate::objects::FieldValue::Int(value)) => *value != 0,
        Some(crate::objects::FieldValue::Float(value)) => *value != 0.0,
        None => false,
    }
}

/// `env._quest` + `env._quest_tick` in the compat profile.
/// `env._quest` + `env._quest_tick` in the compat profile. The seven QUEST_SPECS entries below
/// are the oracle's full table (the other Q000/Q004-Q016 codes are quest_state listeners, which
/// compat never deals). Map: t5t :4906 deal, Dgo :4888 assign body, completions on QI/QF/yk.
pub(crate) fn quest(state: &mut EpisodeState, code: &str) {
    if !QUEST_SPECS.iter().any(|row| row.0 == code) || state.quests.contains_key(code) {
        return;
    }
    let active = state.quests.values().filter(|s| *s == "active").count();
    if active >= 3 {
        return;
    }
    state.quests.insert(code.to_owned(), "active".to_owned());
    for (code, state_name) in state.quests.clone() {
        if state_name != "active" || !quest_met(state, &code) {
            continue;
        }
        state.quests.insert(code.clone(), "done".to_owned());
        if let Some((_, _, _, wisps, lumber, _)) = QUEST_SPECS.iter().find(|row| row.0 == code) {
            if *lumber != 0 {
                state.lumber += *lumber as i32;
            }
            state.select_wisps += *wisps as i32;
        }
        state.quests_done += 1;
        state.quest_log.push(code);
    }
}

// ---------------------------------------------------------------------------
// exchanges
// ---------------------------------------------------------------------------

/// `env.EXCHANGE`: ability -> 콤푸 cost.
pub(crate) const EXCHANGE: [(&str, i64); 7] = [
    ("A0CI", 1),
    ("A0EZ", 3),
    ("A0DB", 3),
    ("A0IY", 5),
    ("A0JR", 2),
    ("A0BV", 6),
    ("A0MA", 20),
];

/// Map: Kdt(12) dispatch :83323-:83329; Vio :31533, ico :55043, Eco :10472, pco :64489,
/// qio :66255, kco :56989, sco :69835. A0JR/A0BV/A0MA re-checked against `env._exchange`.
pub(crate) fn exchange(state: &mut EpisodeState, ability: &str) {
    let Some((_, cost)) = EXCHANGE.iter().find(|(name, _)| *name == ability) else {
        return;
    };
    let Some(kompu) = state.kompu else {
        return;
    };
    if kompu < *cost {
        return;
    }
    state.kompu = Some(kompu - cost);
    match ability {
        "A0CI" => {
            let value = mto(state, 1, 10);
            if value >= 6 {
                state.gold += 5000;
            } else if value >= 2 {
                grant_e0ix(state, 1);
            } else {
                state.select_wisps += 1;
            }
        }
        "A0EZ" => state.lumber += mto(state, 1, 2) as i32,
        "A0DB" => {
            let value = mto(state, 1, 100);
            state.select_wisps += if value <= 35 { 2 } else { 1 };
        }
        "A0IY" => {
            let unit = state.make_unit("h060");
            state.army.add(unit).expect("exchange h060");
        }
        "A0JR" => {
            if state.dig_stack < 10 {
                state.dig_stack += 1;
            }
            state.exchange_used.insert("A0JR".to_owned());
        }
        "A0BV" => {
            if state.unique_dig_stack < 10 {
                state.unique_dig_stack += 1;
            }
            state.exchange_used.insert("A0BV".to_owned());
        }
        "A0MA" => {
            let pool = state.map.h0aw_pool.clone();
            let index = mto(state, 0, 13) as usize;
            let raw = pool
                .get(index)
                .cloned()
                .unwrap_or_else(|| "h06G".to_owned());
            let mut unit = state.make_unit(&raw);
            unit.abilities.insert("A0YZ".to_owned());
            state.army.add(unit).expect("exchange A0MA");
            let token = state.make_unit("h06G");
            state.army.add(token).expect("exchange token");
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// traits
// ---------------------------------------------------------------------------

/// `env._use_trait` with the map's own handler table.
///
/// The oracle's `_use_trait` applies only the three hand-read `unit_state.SUPPORTED_TRAITS` spells
/// and the two Nv setters (`ordr/traits.py` `TRAIT_HANDLERS` is exposed but env never calls it).
/// Compat stays exactly on that path. The autonomous profile additionally runs all 60 `Kdt(12)`
/// rows through [`crate::traits::TraitBook::apply_use`]: the body's ability writes, the unit its
/// body re-creates (`cSo` :37952-:37953, `hbt` :53970-:53971, `G2o` :13151/:13163, `xPt`
/// :76877-:76878), the unit its body summons (`A19C` :55025, `A0SO` :61817, `A0VO` :10353,
/// `A0PF`, `A1AQ`), the cast removal it performs (`HFo` :14459, `Aio` :6352) and the `Aio` tail
/// (`hio` :6324-:6338). `j9F` :55668-:55669 kills the caster after summoning `h0BM`, so that row
/// is treated as a re-creation.
pub(crate) fn use_trait(state: &mut EpisodeState, token: &str) {
    let Some(rest) = token.strip_prefix("trait:") else {
        return;
    };
    let Some((spell, uid)) = rest.split_once('@') else {
        return;
    };
    let Ok(uid) = uid.parse::<u32>() else {
        return;
    };

    // `env._use_trait`'s first branch: A186 (WxF :32666-:32680) and A0DE (nmo :62047-:62065) are
    // Nv setters, not rows of the ability table. A186 disables itself for the whole player
    // (:32677); A0DE removes itself from the casting unit (:62061).
    if crate::item_flags::nv_trait(spell).is_some() {
        let Some(applied) = state
            .army
            .get(uid)
            .and_then(|unit| crate::item_flags::apply_nv_trait(spell, &unit.ability_levels))
        else {
            return;
        };
        if let Some(unit) = state.army.get_mut(uid) {
            unit.ability_levels
                .insert(applied.ability.to_owned(), applied.level);
            if !applied.player_wide {
                unit.removed.insert(spell.to_owned());
            }
        }
        if applied.player_wide {
            state.player_disabled_abilities.insert(spell.to_owned());
        }
        state.nv = crate::item_flags::NV_AFTER_TRAIT;
        state.traits -= crate::item_flags::NV_TRAIT_COST;
        return;
    }

    let map = state.map;
    if state.config.profile == "autonomous" && map.traits.handler(spell).is_some() {
        // `CQF` (`A0RS`, :8192-:8218): `PC`, `XC` and `SetHeroXP` run before the body's
        // `UnitAddAbility(A0RU)` (:8214), so they go ahead of `apply_use`'s writes. `apply_use`
        // fails only on an unknown spell or a non-caster, the same test made here.
        if spell == "A0RS"
            && state
                .army
                .get(uid)
                .is_some_and(|unit| map.traits.can_use(unit, spell, traits::TRAIT_COST_POINTS))
        {
            cqf_dismisses_the_seaking(state);
            state.hero_cqf(uid);
        }
        // `TWF` :28630-:28648: `SetHeroXP(unit, GetHeroXP(unit)+3000)` (:28641-:28642) before the
        // body's `IncUnitAbilityLevel` writes (:28643-:28644).
        if map
            .traits
            .handler(spell)
            .is_some_and(|handler| handler.handler == "TWF")
            && state
                .army
                .get(uid)
                .is_some_and(|unit| map.traits.can_use(unit, spell, traits::TRAIT_COST_POINTS))
        {
            state.hero_add_xp(uid, 3000.0);
        }
        let plan = match state.army.get_mut(uid) {
            Some(unit) => match map.traits.apply_use(unit, spell) {
                Ok(plan) => plan,
                Err(_) => return,
            },
            None => return,
        };
        let lifecycle = traits::handler_lifecycle(&map.script, plan.handler_line, spell);
        // FOUNDATION checkpoint 12: `U6o` (:29489-:29512) sets `Hk` to the caster (:29503) and
        // runs `TriggerExecute(tn)` (:29504) = `o3o` (:62346), whose phase 0 arms the first timer
        // `.03` later (:62354). The episode clock then drives it in `RoundCombat::run_a11y`.
        if plan.handler == "U6o" {
            state.a11y_casters.push(crate::episode::A11yCaster {
                uid,
                pulse: traits::A11yPulse::default(),
                due: state.game_time + crate::episode::A11Y_FIRST_DELAY,
            });
        }
        if plan.handler == "Aio" {
            if let Some(unit) = state.army.get_mut(uid) {
                traits::a0te_hio(unit);
            }
        }
        // `CreateUnitAtLoc(GetOwningPlayer(trigger),...)` after `RemoveUnit(trigger)` is a
        // re-creation: the sim keeps the uid and takes the new raw's own stats and static
        // abilities, then replays the body's writes, which run **after** the create
        // (`cSo` :37953 then :37962; `G2o` :13151 then :13157-:13159).
        if plan.replaces_unit || lifecycle.kills_caster {
            if let Some(raw) = plan.creates.first() {
                let copies_hero = HERO_COPY_HANDLERS.contains(&plan.handler.as_str());
                recreate_unit(state, uid, raw, copies_hero);
                if let Some(unit) = state.army.get_mut(uid) {
                    traits::write_use(unit, &plan, lifecycle.removes_cast);
                }
            }
        } else {
            // `CreateUnit(GetTriggerPlayer(),...)` / `CreateUnitAtLoc(owner,...)` without a
            // RemoveUnit is a summon owned by the player (`A19C` :55025, `A1AQ`, `A0SO` :61817,
            // `A0VO` :10353, `A0PF`), so it joins the army exactly like a wisp does.
            for raw in &plan.creates {
                let unit = state.make_unit(raw);
                state.army.add(unit).expect("trait-created unit");
            }
        }
        if lifecycle.removes_cast {
            if let Some(unit) = state.army.get_mut(uid) {
                unit.removed.insert(spell.to_owned());
            }
        }
        if lifecycle.writes_nv {
            // `nmo` :62058: the A04E body also raises the ET02 command gate, which is outside the
            // parsed ability table. The oracle keys the same write on A0DE/H08Z (`NV_TRAITS`).
            state.nv = crate::item_flags::NV_AFTER_TRAIT;
        }
        state.traits -= i64::from(plan.cost_points);
        return;
    }

    let Some(unit) = state.army.get_mut(uid) else {
        return;
    };
    if traits::apply_trait(unit, spell).is_ok() {
        state.traits -= i64::from(traits::TRAIT_COST_POINTS);
    }
}
