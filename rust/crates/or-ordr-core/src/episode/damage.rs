//! Damage and DPS arithmetic: expected multipliers, attack intervals, unit and proc DPS,
//! and the research gain a purchase would buy.

use super::*;

// ---------------------------------------------------------------------------
// damage / dps
// ---------------------------------------------------------------------------

pub fn expected_mult(map: &MapData, raw: &str) -> (f64, f64) {
    let mut mult = 1.0f64;
    let mut bonus = 0.0f64;
    if let Some(hits) = map.hits.get(raw) {
        for hit in hits {
            mult += hit.chance * (hit.mult - 1.0);
            bonus += hit.chance * hit.bonus;
        }
    }
    (mult, bonus)
}

/// The interval between two attacks by one attacker.
///
/// `war3map.w3a` A0IW and A0VI are both AIsx item attack-speed rows; their `Isx1@1` values are
/// 0.25 and 5.0, i.e. +25% and +500% attacks per second, so the interval divides by
/// `1 + item_as + Isx1`. `war3map.wts` STRING 11001 (A0QF's ubertip) states the unit's attack
/// speed is fixed at one per second and ignores every attack-speed increase or decrease, so a
/// carrier whose `uabi` names A0QF takes a flat 1.0 s instead. Both rules are engine data with no
/// script site and are gated to the autonomous profile, which keeps the compat golden replay
/// bit-identical.
/// `GetUnitAbilityLevel`: 0 when the unit lacks the ability.
pub(crate) fn script_ability_level(unit: &Attacker, ability: &str) -> u32 {
    if unit.has_ability(ability) {
        unit.ability_level(ability)
    } else {
        0
    }
}

/// `AIF` `:5394-:5411` for one `EVENT_UNIT_HERO_LEVEL` at `level`. `SetUnitAbilityLevel` on an
/// ability the unit lacks changes nothing, while the `ModifyHeroStat` adds still run.
pub(crate) fn hero_level_aif(unit: &mut Attacker, level: u32) {
    if level >= 16 && script_ability_level(unit, "A0L1") < 2 && unit.has_ability("A0L1") {
        unit.ability_levels.insert("A0L1".to_owned(), 2);
    }
    if level >= 20 && script_ability_level(unit, "A0RU") < 2 {
        if unit.has_ability("A0RU") {
            unit.ability_levels.insert("A0RU".to_owned(), 2);
        }
        if let Some(hero) = unit.hero.as_mut() {
            for index in 0..3 {
                hero.add_attribute(index, 10);
            }
        }
    }
    if level >= 24 && script_ability_level(unit, "A0KZ") < 2 && unit.has_ability("A0KZ") {
        unit.ability_levels.insert("A0KZ".to_owned(), 2);
    }
}

/// FOUNDATION checkpoint 11: the hero's primary-attribute attack bonus (autonomous only).
pub(crate) fn hero_damage(unit: &Attacker, map: &MapData, autonomous: bool) -> f64 {
    match (&unit.hero, autonomous) {
        (Some(hero), true) => hero.primary_damage(&map.misc),
        _ => 0.0,
    }
}

/// FOUNDATION checkpoint 11: the hero's AGI attack-speed fraction (autonomous only).
pub(crate) fn hero_attack_speed(unit: &Attacker, map: &MapData, autonomous: bool) -> f64 {
    match (&unit.hero, autonomous) {
        (Some(hero), true) => hero.attack_speed_bonus(&map.misc),
        _ => 0.0,
    }
}

/// `spell_as` is the unit's dummy-cast `Ablo` bonus (FOUNDATION checkpoint 17). While one is active
/// the summed bonus is held to the engine's [-0.9, 4] (Warsmash `CUnitAttack.java:186`); the clamp
/// is not applied to the other terms alone, so the autonomous profile's pre-checkpoint intervals
/// are unchanged (a recorded residual: `A0VI`'s +5 alone exceeds the engine cap).
pub(crate) fn attack_interval(unit: &Attacker, cd: f64, item_as: f64, aura_as: f64, spell_as: f64, autonomous: bool) -> f64 {
    if !autonomous {
        return cd / (1.0 + item_as);
    }
    if unit.has_ability("A0QF") {
        return 1.0;
    }
    let mut ability_as = 0.0;
    if unit.has_ability("A0IW") {
        ability_as += 0.25;
    }
    if unit.has_ability("A0VI") {
        ability_as += 5.0;
    }
    // WC3 CUnitAttack.java / MiscGame: total attack-speed bonus is clamped to [-80%, +400%].
    let bonus = (item_as + ability_as + aura_as + spell_as).clamp(-0.8, 4.0);
    cd / (1.0 + bonus)
}

pub fn expected_proc_dps(map: &MapData, raw: &str, cd: f64) -> f64 {
    let Some(skill) = map.skills.get(raw) else {
        return 0.0;
    };
    let mean = (skill.lo + skill.hi) / 2.0;
    let targets = if skill.radius != 0.0 { 3.0 } else { 1.0 };
    skill.chance * (skill.damage * mean + skill.flat) * targets / cd.max(0.01)
}

/// `episode.unit_dps`.
///
/// [`WeaponPolicy::PythonCompat`]: the frozen oracle's reading, kept for the `compat` golden.
pub fn unit_dps(map: &MapData, raw: &str, levels: &LevelState) -> f64 {
    unit_dps_with(map, raw, levels, WeaponPolicy::PythonCompat)
}

/// [`unit_dps`] under an explicit weapon policy.
///
/// The DPS is a *body's own attack*, so a policy run reads it exactly the way the lane body the
/// same unit attacks with is read ([`WeaponPolicy::ParentChain`]): an absent `ua1b`/`ua1d`/`ua1s`
/// resolves through the unit's `w3u` parent instead of the compat sentinel. The hidden air raid's
/// DPS and the story body's DPS are the two callers that name a policy (2026-11-17); `compat`
/// keeps [`unit_dps`] and stays bit-identical.
pub fn unit_dps_with(map: &MapData, raw: &str, levels: &LevelState, policy: WeaponPolicy) -> f64 {
    let attacker = map
        .make_attacker_with(raw, policy)
        .unwrap_or_else(|error| panic!("unit_dps({raw}): {error}"));
    let (mult, bonus) = expected_mult(map, raw);
    let average_dice = attacker.dice as f64 * (attacker.sides + 1) as f64 / 2.0;
    let base = attacker.dmg as f64 + map.upgrades.bonus(raw, levels) + average_dice;
    (base * mult + bonus) / attacker.cd.max(0.01) + expected_proc_dps(map, raw, attacker.cd)
}

/// `episode.prospective_levels`: every researchable upgrade raised to its reachable cap.
pub fn prospective_levels(map: &MapData, levels: &LevelState, have_r00h: bool) -> LevelState {
    let mut out = levels.clone();
    for id in &map.researchable {
        let Some(upgrade) = map.upgrades.ratx.get(id) else {
            continue;
        };
        let cap = if have_r00h || upgrade.req13.is_none() {
            upgrade.max
        } else {
            12
        };
        while out.get(id) < cap {
            map.upgrades.research(id, &mut out).ok();
        }
    }
    out
}

/// `episode.research_gain`.
pub fn research_gain(map: &MapData, army: &Army, id: &str, levels: &LevelState) -> f64 {
    let mut after = levels.clone();
    map.upgrades.research(id, &mut after).ok();
    let mut total = 0.0f64;
    for attacker in &army.units {
        total += (map.upgrades.bonus(&attacker.raw, &after)
            - map.upgrades.bonus(&attacker.raw, levels))
            / attacker.cd.max(0.01);
    }
    total
}

/// `episode.choose_next_upgrade` + `buy_upgrades` at a round start.
pub fn buy_upgrades(state: &mut EpisodeState) -> i64 {
    let map = state.map;
    let mut count = 0;
    loop {
        let mut best: Option<(f64, String, i64, i64)> = None;
        for id in &map.researchable {
            let level = state.levels.get(id);
            if !map
                .upgrades
                .can_research(id, level, state.have_r00h)
                .unwrap_or(false)
            {
                continue;
            }
            let Ok((gold, wood)) =
                map.upgrades
                    .next_cost_for(id, level, state.config.profile == "autonomous")
            else {
                continue;
            };
            if i64::from(state.gold) < gold || i64::from(state.lumber) < wood {
                continue;
            }
            let gain = research_gain(map, &state.army, id, &state.levels);
            if gain <= 0.0 {
                continue;
            }
            let score = gain / gold.max(1) as f64;
            if best
                .as_ref()
                .is_none_or(|(best_score, ..)| score > *best_score)
            {
                best = Some((score, id.clone(), gold, wood));
            }
        }
        let Some((_, id, gold, wood)) = best else {
            return count;
        };
        state.gold -= gold as i32;
        state.lumber -= wood as i32;
        map.upgrades.research(&id, &mut state.levels).ok();
        count += 1;
    }
}

// ---------------------------------------------------------------------------
// the round simulator
