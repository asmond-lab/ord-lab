//! The spell layer's whole integration with the round: the world snapshot, effect
//! application, on-attack dispatch, the layer timers, and the stage hooks.

use super::*;

impl RoundCombat {
    pub(crate) fn ensure_lane_armors(&mut self, state: &EpisodeState, now: f64) {
        if !self.lane_armors_valid
            || self.lane_armors_at != now
            || self.lane_armors_cache.len() != state.line.len()
        {
            self.lane_armors_cache = state.lane_armors_all(self.map, now);
            self.lane_armors_at = now;
            self.lane_armors_valid = true;
        }
    }

    pub(crate) fn collect_regen_carriers<'a>(
        state: &'a EpisodeState,
        map: &'a MapData,
    ) -> Vec<(u32, (f64, f64), bool, &'a [(String, DataRegenAura)])> {
        if state.config.profile != "autonomous" {
            return Vec::new();
        }
        let mut out = Vec::new();
        for carrier in &state.army.units {
            if carrier.has_ability("A0TJ")
                || state.hidden_air_raid.contains(&carrier.uid)
                || (carrier.uid != 0
                    && (state
                        .hidden_return_until
                        .get(&carrier.uid)
                        .copied()
                        .unwrap_or(0.0)
                        > 1e-9
                        || state
                            .unit_story_return
                            .get(&carrier.uid)
                            .copied()
                            .unwrap_or(0.0)
                            > 1e-9))
            {
                continue;
            }
            if let Some(rows) = map.unit_regen_auras.get(&carrier.raw) {
                out.push((
                    carrier.uid,
                    state.army_unit_pos(carrier),
                    state.unit_at_oc(carrier),
                    rows.as_slice(),
                ));
            }
        }
        out
    }

    fn build_army_world_unit(
        state: &EpisodeState,
        map: &MapData,
        index: usize,
        at: (f64, f64),
        facing: f64,
        now: f64,
        regen_carriers: &[(u32, (f64, f64), bool, &[(String, DataRegenAura)])],
    ) -> crate::spell::WorldUnit {
        use crate::spell::{body_key, type_id, Body, WorldUnit};
        fn record_max<'a>(seen: &mut Vec<(&'a str, f64)>, ab: &'a str, val: f64) {
            if val <= 0.0 {
                return;
            }
            if let Some(slot) = seen.iter_mut().find(|(id, _)| *id == ab) {
                if val > slot.1 {
                    slot.1 = val;
                }
            } else {
                seen.push((ab, val));
            }
        }
        let unit = &state.army.units[index];
        let key = body_key(Body::Army(unit.uid));
        let form = state.spell_morph_now(key, now);
        let raw = state.spell_morph_raw(key, &unit.raw, now);
        let meta = map.spell_static.get(raw.as_str());
        let classes = match (meta, unit.hero.is_some()) {
            (Some(m), true) => m.classes_hero.clone(),
            (Some(m), false) => m.classes_base.clone(),
            (None, true) => {
                let mut c = map.spell_classes(&raw);
                c.insert("hero".to_owned());
                c
            }
            (None, false) => map.spell_classes(&raw),
        };
        let life_row = match unit.hero.as_ref() {
            Some(hero) => map.spell_life_hero(&raw, hero),
            None => map.spell_life(&raw),
        };
        let life = life_row.map(|(max, base_regen)| {
            if let Some(&(cur, last_at)) = state.spell_life.get(&unit.uid) {
                let mut aura_regen: f64 = if state.spell_auras.is_empty() {
                    0.0
                } else {
                    state
                        .spell_auras
                        .values()
                        .filter(|a| a.covers(at.0, at.1, now))
                        .map(|a| a.life_regen)
                        .sum()
                };
                if state.config.profile == "autonomous"
                    && (!state.item_regen_auras.is_empty() || !regen_carriers.is_empty())
                {
                    let mut seen: Vec<(&str, f64)> = Vec::new();
                    for (ab, aura) in &state.item_regen_auras {
                        if aura.life_regen > 0.0
                            && !aura.self_only
                            && dist((at.0, at.1), LC) <= aura.radius
                        {
                            record_max(&mut seen, ab, aura.life_regen);
                        }
                    }
                    let receiver_oc = state.unit_at_oc(unit);
                    for &(c_uid, cpos, carrier_oc, rows) in regen_carriers {
                        let same = c_uid != 0 && unit.uid == c_uid;
                        for (ab, aura) in rows {
                            if aura.life_regen <= 0.0 {
                                continue;
                            }
                            if aura.self_only && !same {
                                continue;
                            }
                            if aura.not_self && same {
                                continue;
                            }
                            if !same && carrier_oc != receiver_oc {
                                continue;
                            }
                            if aura.self_only
                                || carrier_oc
                                || dist((at.0, at.1), cpos) <= aura.radius
                            {
                                record_max(&mut seen, ab, aura.life_regen);
                            }
                        }
                    }
                    for (_, val) in seen {
                        aura_regen += val;
                    }
                }
                let cur_now = (cur + (base_regen + aura_regen) * (now - last_at).max(0.0)).min(max);
                (cur_now as f32, max as f32)
            } else {
                (max as f32, max as f32)
            }
        });
        let mana = map.spell_mana(&raw).and_then(|(_, max, base_regen)| {
            let &(cur, last_at) = state.spell_mana.get(&unit.uid)?;
            let int_regen = unit
                .hero
                .as_ref()
                .map_or(0.0, |h| h.attribute(2) as f64 * map.misc.int_regen_bonus());
            let mut aura_regen: f64 = if state.spell_auras.is_empty() {
                0.0
            } else {
                state
                    .spell_auras
                    .values()
                    .filter(|a| a.covers(at.0, at.1, now))
                    .map(|a| a.mana_regen)
                    .sum()
            };
            if state.config.profile == "autonomous"
                && (!state.item_regen_auras.is_empty() || !regen_carriers.is_empty())
            {
                let mut seen: Vec<(&str, f64)> = Vec::new();
                for (ab, aura) in &state.item_regen_auras {
                    if aura.mana_regen > 0.0
                        && !aura.self_only
                        && dist((at.0, at.1), LC) <= aura.radius
                    {
                        record_max(&mut seen, ab, aura.mana_regen);
                    }
                }
                let receiver_oc = state.unit_at_oc(unit);
                for &(c_uid, cpos, carrier_oc, rows) in regen_carriers {
                    let same = c_uid != 0 && unit.uid == c_uid;
                    for (ab, aura) in rows {
                        if aura.mana_regen <= 0.0 {
                            continue;
                        }
                        if aura.self_only && !same {
                            continue;
                        }
                        if aura.not_self && same {
                            continue;
                        }
                        if !same && carrier_oc != receiver_oc {
                            continue;
                        }
                        if aura.self_only
                            || carrier_oc
                            || dist((at.0, at.1), cpos) <= aura.radius
                        {
                            record_max(&mut seen, ab, aura.mana_regen);
                        }
                    }
                }
                for (_, val) in seen {
                    aura_regen += val;
                }
            }
            let cur_now =
                (cur + (base_regen + int_regen + aura_regen) * (now - last_at).max(0.0)).min(max);
            Some((cur_now as f32, max as f32))
        });
        let buffs = state.spell_buffs_now(key, now);
        let has_nonzero_buff = buffs.keys().any(|&id| id != 0);
        let extra_levels = state.spell_ability_levels.get(&key);
        let abilities: crate::jass_vm::AbilityMap = if form.is_none()
            && unit.ability_levels.is_empty()
            && !has_nonzero_buff
            && extra_levels.is_none()
        {
            match meta {
                Some(m) => m.uabi_arc.clone(),
                None => map.spell_uabi(&raw).into(),
            }
        } else {
            let mut ab: BTreeMap<i32, i32> = match form.and_then(|form| map.forms.get(&form)) {
                Some(form_abilities) => form_abilities.clone(),
                None => map.spell_uabi(&raw),
            };
            ab.extend(unit.ability_levels.iter().map(|(id, level)| (type_id(id), *level as i32)));
            ab.extend(buffs.iter().filter(|(id, _)| **id != 0).map(|(id, b)| (*id, b.level)));
            if let Some(levels) = extra_levels {
                ab.extend(levels.iter().map(|(id, level)| (*id, *level)));
            }
            ab.into()
        };
        let final_facing = state
            .spell_facings
            .get(&key)
            .copied()
            .unwrap_or(facing as f32);
        WorldUnit {
            body: Body::Army(unit.uid),
            key,
            type_id: type_id(&raw),
            owner: 0,
            x: at.0 as f32,
            y: at.1 as f32,
            facing: final_facing,
            life: life.map_or(1.0, |l| l.0),
            max_life: life.map_or(1.0, |l| l.1),
            life_known: life.is_some(),
            abilities,
            classes,
            mana,
            buffs,
            hero: unit
                .hero
                .as_ref()
                .map(|h| (h.level as i32, [h.attribute(0), h.attribute(1), h.attribute(2)])),
            user_data: state.spell_user_data.get(&key).copied().unwrap_or(0),
            order: if state.army_order.is_none() {
                Some(state.spell_body_orders.get(&key).copied().unwrap_or(0))
            } else {
                None
            },
            order_target: if state.army_order.is_none() {
                state.spell_body_order_goals.get(&key).copied()
            } else {
                None
            },
            move_speed: map.spell_move_speed(&raw),
            acquire_range: map.spell_acquire_range(&raw),
            prop_window: state.spell_prop_now(map, key, &raw),
            prop_window_default: map.spell_prop_window_degrees(&raw),
            armor: None,
        }
    }

    pub(crate) fn spell_world_single_attacker(
        &self,
        state: &EpisodeState,
        army_index: usize,
        target: crate::spell::Body,
        layer: &crate::spell::SpellLayer,
        now: f64,
    ) -> crate::spell::WorldUnit {
        use crate::spell::Body;
        let stage_xy = (f64::from(layer.stage_xy.0), f64::from(layer.stage_xy.1));
        let attacker = &state.army.units[army_index];
        let at = match target {
            Body::Stage => stage_xy,
            _ => attacker.position,
        };
        let aim = match target {
            Body::Lane(i) => state.line.get(i).map(|row| pos_at(row.position)).unwrap_or(at),
            _ => stage_xy,
        };
        let facing = (aim.1 - at.1).atan2(aim.0 - at.0).to_degrees();
        let regen_carriers = if state.spell_life.contains_key(&attacker.uid)
            || state.spell_mana.contains_key(&attacker.uid)
        {
            Self::collect_regen_carriers(state, self.map)
        } else {
            Vec::new()
        };
        Self::build_army_world_unit(state, self.map, army_index, at, facing, now, &regen_carriers)
    }

    /// FOUNDATION checkpoints 15-16: the bodies the spell layer sees. With an attacker, `units[0]`
    /// is that unit (standing at the stage on the story path, facing its target); then the rest of
    /// the army (`Player(0)`), every lane row (`Player(6)`) and the stage body (`Player(5)`)
    /// while it stands. Without one (timer callbacks) every army unit stands at its position.
    pub(crate) fn spell_world(
        &self,
        state: &EpisodeState,
        attack: Option<(usize, crate::spell::Body)>,
        layer: &crate::spell::SpellLayer,
        now: f64,
    ) -> Vec<crate::spell::WorldUnit> {
        use crate::spell::{lane_key, type_id, Body, WorldUnit};
        let map = self.map;
        let stage_xy = (f64::from(layer.stage_xy.0), f64::from(layer.stage_xy.1));
        let stage_up = state.story_enabled() && (0..14).contains(&state.story_stage) && state.story_pending < 0;
        let regen_carriers = Self::collect_regen_carriers(state, map);
        let mut units = Vec::with_capacity(
            state.army.units.len() + state.line.len() + usize::from(stage_up),
        );
        if let Some((army_index, target)) = attack {
            let attacker = &state.army.units[army_index];
            let at = match target {
                Body::Stage => stage_xy,
                _ => attacker.position,
            };
            let aim = match target {
                Body::Lane(i) => state.line.get(i).map(|row| pos_at(row.position)).unwrap_or(at),
                _ => stage_xy,
            };
            let facing = (aim.1 - at.1).atan2(aim.0 - at.0).to_degrees();
            units.push(Self::build_army_world_unit(
                state,
                map,
                army_index,
                at,
                facing,
                now,
                &regen_carriers,
            ));
        }
        for index in 0..state.army.units.len() {
            if attack.map(|(a, _)| a) == Some(index) {
                continue;
            }
            units.push(Self::build_army_world_unit(
                state,
                map,
                index,
                state.army.units[index].position,
                0.0,
                now,
                &regen_carriers,
            ));
        }
        let lane_raw = self.lane_raw;
        let owned_lane_armors;
        let lane_armors: &[f64] = if self.lane_armors_valid
            && self.lane_armors_at == now
            && self.lane_armors_cache.len() == state.line.len()
        {
            &self.lane_armors_cache
        } else {
            owned_lane_armors = state.lane_armors_all(map, now);
            &owned_lane_armors
        };
        for (index, row) in state.line.iter().enumerate() {
            // The row's own raw, borrowed from the line (the lane's is the round's): the
            // presentation used to build a `String` per row per decision.
            let raw = row.boss_raw.as_deref().unwrap_or(lane_raw);
            // FOUNDATION checkpoint 52: the row's presented point, the track number plus any offset
            // a script `SetUnitX`/`SetUnitY` wrote ([`EpisodeState::lane_point`]).
            let (x, y) = state.lane_point(index);
            let row_key = lane_key(index, row.sid);
            let buffs = state.spell_buffs_now(row_key, now);
            let has_nonzero_buff = buffs.keys().any(|&id| id != 0);
            let extra_levels = state.spell_ability_levels.get(&row_key);
            let has_a11p = map
                .spell_static
                .get(raw)
                .is_some_and(|m| m.uabi.contains_key(&crate::spell::A11P));
            let abilities: crate::jass_vm::AbilityMap = if row.a11s <= 0
                && !has_a11p
                && !row.is_mission
                && !row.is_enraged
                && row.boss_raw.is_none()
                && row.a04q == 0
                && row.a04m == 0
                && !has_nonzero_buff
                && extra_levels.is_none()
                && (row.a9a1 == 0 || row.a9a1 == 1)
            {
                layer.plain_lane_abilities[row.a9a1 as usize].clone()
            } else {
                let mut abilities = BTreeMap::new();
                abilities.insert(type_id("A901"), i32::from(row.a9a1));
                if row.a11s > 0 {
                    abilities.insert(type_id("A11S"), effective_a11s_level(row.a11s) as i32);
                }
                if has_a11p {
                    abilities.insert(crate::spell::A11P, 1);
                }
                if row.is_mission {
                    abilities.insert(type_id("A911"), i32::from(row.a9a1));
                } else if row.is_enraged {
                    abilities.insert(type_id("A903"), i32::from(row.a9a1));
                    abilities.insert(type_id("A08R"), 1);
                    match state.config.difficulty {
                        Difficulty::God => {
                            abilities.insert(type_id("A08T"), 1);
                            abilities.insert(type_id("A08S"), 1);
                        }
                        Difficulty::Nightmare => {
                            abilities.insert(type_id("A0RT"), 1);
                            abilities.insert(type_id("A128"), 1);
                        }
                        _ => {}
                    }
                } else if row.boss_raw.is_some() {
                    abilities.insert(type_id("A902"), i32::from(row.a9a1));
                    if row.has_boss_auras {
                        abilities.insert(type_id("A0RR"), 1);
                        abilities.insert(type_id("A12E"), 1);
                    }
                }
                if row.a04q > 0 {
                    abilities.insert(crate::spell::A04Q, row.a04q as i32);
                }
                if row.a04m > 0 {
                    abilities.insert(crate::spell::A04M, row.a04m as i32);
                }
                abilities.extend(buffs.iter().filter(|(id, _)| **id != 0).map(|(id, b)| (*id, b.level)));
                if let Some(levels) = extra_levels {
                    for (id, level) in levels {
                        if *level <= 0 {
                            abilities.remove(id);
                        } else {
                            abilities.insert(*id, *level);
                        }
                    }
                }
                abilities.into()
            };
            let classes = match (map.spell_static.get(raw), row.is_enraged) {
                (Some(m), true) => m.classes_sapper.clone(),
                (Some(m), false) => m.classes_base.clone(),
                (None, true) => {
                    let mut c = map.spell_classes(raw);
                    c.insert("sapper".to_owned());
                    c
                }
                (None, false) => map.spell_classes(raw),
            };
            let row_facing = state.spell_facings.get(&row_key).copied().unwrap_or(0.0);
            units.push(WorldUnit {
                body: Body::Lane(index),
                key: row_key,
                type_id: type_id(raw),
                owner: 6,
                x: x as f32,
                y: y as f32,
                facing: row_facing,
                life: row.hp as f32,
                life_known: true,
                max_life: if row.max_hp > 0.0 { row.max_hp } else { row.hp } as f32,
                abilities,
                classes,
                mana: None,
                buffs,
                hero: None,
                user_data: state.spell_user_data.get(&row_key).copied().unwrap_or(0),
                // A lane row walks under the lane model, not under an order: no claim.
                order: None,
                order_target: None,
                move_speed: map.spell_move_speed(raw),
                acquire_range: map.spell_acquire_range(raw),
                prop_window: state.spell_prop_now(map, row_key, raw),
                prop_window_default: map.spell_prop_window_degrees(raw),
                // FOUNDATION checkpoint 48: the row's total armour, the same sum every damage site
                // reduces with and `BlzGetUnitArmor` answers.
                armor: Some(lane_armors[index]),
            });
        }
        if stage_up {
            let index = state.story_stage as usize;
            let raw = crate::story::STAGES[index].unit;
            let stage_key = crate::spell::stage_body_key(index);
            let mut abilities = BTreeMap::new();
            // `Z7F` `:34050-:34051`: A904, then A04Q at live `Rv`.
            abilities.insert(type_id("A904"), 1);
            abilities.insert(type_id("A04Q"), state.effective_rv() as i32);
            let buffs = state.spell_buffs_now(stage_key, now);
            abilities.extend(buffs.iter().filter(|(id, _)| **id != 0).map(|(id, b)| (*id, b.level)));
            if let Some(levels) = state.spell_ability_levels.get(&stage_key) {
                abilities.extend(levels.iter().map(|(id, level)| (*id, *level)));
            }
            let stage_facing = state.spell_facings.get(&stage_key).copied().unwrap_or(0.0);
            units.push(WorldUnit {
                body: Body::Stage,
                // One key per stage body: a later stage is a new unit (`Z7F` creates each).
                key: stage_key,
                type_id: type_id(raw),
                owner: 5,
                x: stage_xy.0 as f32,
                y: stage_xy.1 as f32,
                facing: stage_facing,
                life: state.story_hp as f32,
                life_known: true,
                max_life: state.story_stats(index).0 as f32,
                abilities: abilities.into(),
                classes: map.spell_classes(raw),
                mana: None,
                buffs,
                hero: None,
                user_data: state.spell_user_data.get(&stage_key).copied().unwrap_or(0),
                // The stage body never moves, so "no order" is the whole claim.
                order: Some(state.spell_body_orders.get(&stage_key).copied().unwrap_or(0)),
                order_target: state.spell_body_order_goals.get(&stage_key).copied(),
                move_speed: map.spell_move_speed(raw),
                acquire_range: map.spell_acquire_range(raw),
                prop_window: state.spell_prop_now(map, stage_key, raw),
                prop_window_default: map.spell_prop_window_degrees(raw),
                // FOUNDATION checkpoint 48: the stage's live effective armour (`stage_armor`).
                armor: Some(state.stage_armor(map, now)),
            });
        }
        units
    }

    /// Apply a dispatch's effects: lane damage joins `lane` (the caller lands it), stage damage
    /// goes through `damage_story_at` (Def5 for spells/magic, Def1 for pierce), `A04M` writes land
    /// on the row.
    ///
    /// FOUNDATION checkpoint 51: the return value says whether a stage hit in this batch killed the
    /// live stage body. The round's own stage loop has to know - a completion ends the tick's story
    /// phase - and an army body's ability hit goes through this same function (one a cast's damage
    /// takes), so the answer cannot be a side effect the caller guesses at.
    pub(crate) fn spell_apply(&mut self, state: &mut EpisodeState, effects: Vec<crate::spell::Effect>, lane: &mut BTreeMap<usize, f64>, now: f64, label: &str, source: Option<usize>) -> bool {
        use crate::spell::{Body, Effect};
        let map = self.map;
        let lane_raw = self.lane_raw;
        let mut stage_killed = false;
        for effect in effects {
            match effect {
                Effect::Damage { target: Body::Lane(index), amount, attack, damage } => {
                    if state.line.get(index).is_some() {
                        self.ensure_lane_armors(state, now);
                        let key = crate::spell::lane_key(index, state.line[index].sid);
                        let armor = self.lane_armors_cache[index];
                        // FOUNDATION checkpoint 37: `A04Q` (`Iv` magic resist/amp) and `A04R`
                        // (`AIsr` `1.0 - isr2`, negative `isr2` = magic amplification).
                        let incoming = spell_incoming(attack);
                        let taken = state.lane_taken_scale(map, index, incoming);
                        // FOUNDATION checkpoint 31: a body's own `berserk` buff raises what it
                        // takes, the way the A11Y machine's `A11Z` mark does for the same base.
                        let scale = 1.0 + state.spell_damage_increase(key, now);
                        // FOUNDATION checkpoint 47: an ethereal body's damage-taken table, and the
                        // sleep wake rule (a body that is hit is no longer asleep).
                        let ethereal = state.spell_ethereal_taken(map, key, now, spell_attack_kind(attack), damage);
                        if state.note_hit(key) {
                            self.story_world_valid = false;
                        }
                        // The row's own raw, borrowed at the use site (the lane's is the round's)
                        // so `note_hit` above can take the state mutably.
                        let raw = state.line[index].boss_raw.as_deref().unwrap_or(lane_raw);
                        *lane.entry(index).or_insert(0.0) += spell_damage(map, amount, attack, damage, raw, armor) * scale * taken * ethereal;
                    }
                }
                Effect::Damage { target: Body::Stage, amount, attack, damage } => {
                    if (0..14).contains(&state.story_stage) {
                        let raw = crate::story::STAGES[state.story_stage as usize].unit;
                        let key = crate::spell::stage_body_key(state.story_stage as usize);
                        let scale = 1.0 + state.spell_damage_increase(key, now);
                        let ethereal = state.spell_ethereal_taken(map, key, now, spell_attack_kind(attack), damage);
                        // `ATTACK_TYPE_NORMAL` is the spell type and `ATTACK_TYPE_MAGIC` magic:
                        // both take `Def5` and `A04R`; `ATTACK_TYPE_PIERCE` takes `Def1`.
                        let incoming = match spell_attack_kind(attack) {
                            Some(crate::misc::AttackKind::Spells | crate::misc::AttackKind::Magic) => crate::story::IncomingAttack::Magic,
                            Some(crate::misc::AttackKind::Pierce) => crate::story::IncomingAttack::Piercing,
                            _ => crate::story::IncomingAttack::Other,
                        };
                        let a04r = state.stage_a04r_scale(map, incoming);
                        if state.note_hit(key) {
                            self.story_world_valid = false;
                        }
                        let dealt = spell_damage(map, amount, attack, damage, raw, state.stage_armor(map, now)) * scale * ethereal * a04r;
                        // FOUNDATION checkpoint 24: the damage event comes first (the body's own
                        // script subscription), with the raw dispatched amount.
                        self.spell_stage_damaged(state, source, f64::from(amount), now);
                        if state.damage_story_at(dealt, incoming, now) {
                            stage_killed = true;
                            self.story_world_valid = false;
                        }
                    }
                }
                Effect::Life { target: Body::Lane(index), value } => {
                    self.story_world_valid = false;
                    if let Some(row) = state.line.get_mut(index) {
                        row.hp = f64::from(value);
                        // A zero entry routes the row through the caller's death handling.
                        lane.entry(index).or_insert(0.0);
                    }
                }
                Effect::Life { target: Body::Army(uid), value } => {
                    self.story_world_valid = false;
                    state.spell_life.insert(uid, (f64::from(value), now));
                    // FOUNDATION checkpoint 49: a 0 life here is `KillUnit` of an army body
                    // (`Caps::army_kill`) - `SetUnitState` refuses a non-positive army life ("a
                    // kill is not modelled" before this checkpoint), so no other writer can reach
                    // this arm with 0. The death is the unit leaving the army, applied before the
                    // next tick's attacks ([`EpisodeState::reap_army_dead`]).
                    if value <= 0.0 {
                        state.army_dead.insert(uid);
                    }
                }
                Effect::Mana { target: Body::Army(uid), value } => {
                    self.story_world_valid = false;
                    state.spell_mana.insert(uid, (f64::from(value), now));
                }
                // Checkpoint 56: a script hit on a non-hero **army** body. The pool is the map's own
                // `uhpm` (`MapData::spell_life`, the same row the presentation reads), reduced by the
                // one damage rule every hit shares (`spell_damage`: the attack-type x defence-type
                // row, then armour when the damage type is `DAMAGE_TYPE_NORMAL`). An army body's
                // *armour* is a number the port prices nowhere - no lane row deals it damage - so the
                // armour term is 0, which leaves the map's `DefenseArmor` multiplier at 1.0; a body
                // that reaches 0 leaves the army before the next tick's attacks, exactly like the
                // `KillUnit` route ([`EpisodeState::reap_army_dead`]).
                Effect::Damage { target: Body::Army(uid), amount, attack, damage } => {
                    let Some(raw) = state.army.get(uid).map(|unit| unit.raw.clone()) else { continue };
                    // No `uhpm` row for this type: there is no pool to reduce, and inventing one is
                    // the one thing this arm must not do. The presentation refuses the same row
                    // (`life_known` false), so the host counts the hit as dropped instead of
                    // reaching this arm.
                    //
                    // Checkpoint 58: a hero body's pool is the hero model's, through the same row
                    // with the STR terms ([`MapData::spell_life_hero`]).
                    let hero = state.army.get(uid).and_then(|unit| unit.hero.clone());
                    let row = match &hero {
                        Some(hero) => map.spell_life_hero(&raw, hero),
                        None => map.spell_life(&raw),
                    };
                    let Some((max, _regen)) = row else { continue };
                    let current = state.spell_life.get(&uid).copied().unwrap_or((max, now)).0;
                    let dealt = spell_damage(map, amount, attack, damage, &raw, 0.0);
                    let left = (current - dealt).max(0.0);
                    self.story_world_valid = false;
                    state.spell_life.insert(uid, (left, now));
                    if left <= 0.0 {
                        state.army_dead.insert(uid);
                    }
                }
                // FOUNDATION checkpoint 17: a dummy cast's buff, active from its landing time. A
                // stun or slow on a lane row is read by the walk (`spell_stunned`/`spell_move_slow`).
                Effect::Buff { key, id, buff, .. } => {
                    self.story_world_valid = false;
                    state.spell_buffs.entry(key).or_default().insert(id, buff);
                    self.lane_armors_valid = false;
                }
                // FOUNDATION checkpoint 44: an armed script dummy's `attack` order. The channel is
                // kept on the episode's clock (`run_script_attackers`), and the first swing is due
                // at the order's own time - it lands on the next combat tick (<= dt later), the
                // granularity checkpoint 31 recorded for a blast's HP change.
                Effect::ScriptAttack { unit, type_id, x, y, target, until, dmg, dice, sides, interval, self_attack_speed, range, bashes, orb, ordered } => {
                    // FOUNDATION checkpoint 53: the dummy's own pools start where the map starts
                    // them, in the store the presented body reads ([`Self::script_attacker_unit`]) -
                    // the type's initial mana and full life - unless a handler already wrote them
                    // (`SetUnitState` on the dummy inside the dispatch that made the order).
                    let raw = crate::spell::rawcode(type_id);
                    let present = crate::episode::script_body(unit);
                    if let Some((init, _, _)) = map.spell_mana(&raw) {
                        state.spell_mana.entry(present).or_insert((init, now));
                    }
                    if let Some((max, _)) = map.spell_life_start(&raw) {
                        state.spell_life.entry(present).or_insert((max, now));
                    }
                    let target_sid = match target {
                        Body::Lane(index) => state.line.get(index).map(|row| row.sid).unwrap_or(0),
                        _ => 0,
                    };
                    state.script_attackers.push(ScriptAttacker {
                        unit,
                        type_id,
                        x: f64::from(x),
                        y: f64::from(y),
                        target,
                        target_sid,
                        next: now,
                        until,
                        interval: interval.max(0.01),
                        self_attack_speed,
                        range: f64::from(range),
                        dmg,
                        dice,
                        sides,
                        bashes,
                        orb,
                        ordered,
                    });
                }
                // FOUNDATION checkpoint 47: an `Apxf` row a script dummy carries - the self-fired
                // volley, charged on the episode's clock from one `acdn` after the write until the
                // carrier's timed life ends (`run_phoenix_fires`).
                Effect::PhoenixFire { unit, type_id, x, y, radius, from, until, interval, amount } => {
                    if amount > 0.0 && interval > 0.0 && radius > 0.0 && until > from {
                        state.spell_phoenix.push(PhoenixFire {
                            unit,
                            type_id,
                            x: f64::from(x),
                            y: f64::from(y),
                            radius: f64::from(radius),
                            next: from + interval,
                            until,
                            interval,
                            amount,
                        });
                    }
                }
                // FOUNDATION checkpoint 31: a script dummy's aura. The dummy is not a body, so what
                // the episode keeps is the area (`spell_auras`, keyed by the dummy's identity) and
                // the lane walk reads it for whatever is inside it while it lasts.
                Effect::Aura { unit, source } => {
                    self.story_world_valid = false;
                    state.spell_auras.insert(unit, source);
                    self.lane_armors_valid = false;
                }
                // FOUNDATION checkpoint 45: an ability's damage over time (`ANab`'s `Nab5` every
                // `Nab6`). The engine's DoT is a per-unit effect, so the episode keeps the channel
                // and charges one tick per interval on the combat clock; the first tick is one
                // interval after the cast and the last one at or before `until`.
                Effect::Dot { target, key, from, until, interval, amount, attack, damage } => {
                    if interval > 0.0 && amount > 0.0 && until > from {
                        state.spell_dots.push(SpellDot {
                            target,
                            key,
                            next: from + interval,
                            until,
                            interval,
                            amount,
                            attack,
                            damage,
                        });
                    }
                }
                // FOUNDATION checkpoint 33: a `SetPlayerState` write to a money counter. The purse
                // the episode owns is `Player(0)`'s ([`Body::Army`]'s owner), which is what
                // [`Self::spell_on_attack`] presents into the VM before the dispatch; a write to any
                // other player is the map's own computer player's purse and no episode number reads
                // it. Gold is the episode's `gold`; lumber its `lumber`.
                Effect::PlayerState { player: 0, state: slot, value } => match slot {
                    crate::spell::PLAYER_STATE_RESOURCE_GOLD => state.gold = value,
                    crate::spell::PLAYER_STATE_RESOURCE_LUMBER => state.lumber = value,
                    _ => {}
                },
                // Every other player's purse is the map's own.
                Effect::PlayerState { .. } => {}
                // FOUNDATION checkpoint 35: `SetPlayerTechResearched` on `Player(0)` - the episode's
                // own upgrade levels, the table its attack-damage bonus reads
                // (`map.upgrades.bonus(raw, levels)`). A write to any other player's table is the
                // map's own (the stage's and the lane's starting techs).
                Effect::Tech { player: 0, upgrade, level } => {
                    self.techs_synced = false;
                    state.levels.0.insert(crate::spell::rawcode(upgrade), i64::from(level));
                }
                Effect::Tech { .. } => {}
                // FOUNDATION checkpoint 22: `SetUnitUserData` on a world body. The slot changes no
                // unit number (common.j :19417); the map keeps per-player tallies in `oM[...]`
                // indexed by it (the 13 damage meters of checkpoint 20).
                Effect::UserData { key, value, .. } => {
                    self.story_world_valid = false;
                    state.spell_user_data.insert(key, value);
                }
                // FOUNDATION checkpoint 26: `IssueImmediateOrder(body,"holdposition")` from `fPt`
                // (`:5224`). The engine keeps it as the body's current order; the port records it
                // per body so a later `GetUnitCurrentOrder` answers it (`spell_body_orders`).
                // FOUNDATION checkpoint 55: an `attack` order's explicit `goalentity` is kept beside
                // the id (`spell_body_order_goals`), and an order without one clears the goal the
                // previous one had - the engine's order replaces the last.
                Effect::Order { key, id, goal, .. } => {
                    self.story_world_valid = false;
                    state.spell_body_orders.insert(key, id);
                    match goal {
                        Some(body) => {
                            state.spell_body_order_goals.insert(key, crate::spell::body_key(body));
                        }
                        None => {
                            state.spell_body_order_goals.remove(&key);
                        }
                    }
                }
                // FOUNDATION checkpoint 28: `SetUnitPropWindow(u, radians)` on a world body. The
                // map's only write is 64° (`SetUnitPropWindowBJ(u,64.)`, `:7755` and 7 more) as its
                // own busy flag; the episode keeps the value so the next attack's guard reads it.
                Effect::PropWindow { key, value, .. } => {
                    self.story_world_valid = false;
                    state.spell_prop_windows.insert(key, value);
                }
                // FOUNDATION checkpoint 36: `SetUnitFacing`/`SetUnitFacingTimed` on a world body. The
                // map turns a body toward a spell's own direction while the animation runs, so the
                // value is kept per body and `spell_world` presents it to the next dispatch.
                Effect::Facing { key, value, .. } => {
                    self.story_world_valid = false;
                    state.spell_facings.insert(key, value);
                }
                // FOUNDATION checkpoint 37: `SetUnitX`/`SetUnitY` on an army body. The engine moves
                // the unit (`common.j` :16905: "This is a low level call and ignores all pathing"),
                // so the episode moves the unit's own station - the coordinate `spell_world` presents
                // and the point its walk continues from - instead of keeping a presentation value
                // beside it. The write is refused for a lane row and the stage ([`Caps::body_motion`]),
                // whose positions are the lane track and the stage point.
                Effect::Position { target: Body::Army(uid), x, y, .. } => {
                    self.story_world_valid = false;
                    if let Some(unit) = state.army.get_mut(uid) {
                        unit.position = (f64::from(x), f64::from(y));
                    }
                    self.lane_armors_valid = false;
                }
                Effect::Position { target: Body::Lane(index), key, x, y } => {
                    self.story_world_valid = false;
                    if let Some(row) = state.line.get(index) {
                        let p = pos_at(row.position);
                        state.spell_offsets.insert(key, (f64::from(x) - p.0, f64::from(y) - p.1));
                    }
                    self.lane_armors_valid = false;
                }
                // FOUNDATION checkpoint 24: the stage body's two ability writes are its own spawn
                // function's (`Z7F` `:34051-:34052`), and the body is already presented with them
                // (`spell_world`: `A904` 1, `A04Q` `story::rv_level`), so the write is answered and
                // changes nothing: the map's `Rv` (the `A04Q` level, 21 or 16 on nightmare) is the
                // level the body already carries. FOUNDATION checkpoint 25 checked the premise: the
                // map's `rv` (:640) is the spawn counter and a *different* global, so `set
                // rv=rv+1` at the end of each spawn function does not move `Rv`. See
                // `engine-external:jass-case-sensitive`.
                Effect::Level { target: Body::Stage, ability, .. } if ability == crate::spell::A904 || ability == crate::spell::A04Q => {}
                // FOUNDATION checkpoint 29: an ability level written on a world body. The level is
                // kept per body key so a later `GetUnitAbilityLevel` answers it, and the two rows the
                // lane model reads land on their row field as well: `A04M`'s armour ladder (`LEt`,
                // checkpoint 12) and `A11S`, the row's damage-taken ability (`damage_scale`). `A04P`
                // and `A04R` keep only the level: their own engine effects (a second armour ladder,
                // the `isr2` magic-damage ladder) are residuals of this checkpoint, recorded in the
                // notes, not terms of the lane model.
                Effect::Level { target, key, ability, level } => {
                    self.story_world_valid = false;
                    state.spell_ability_levels.entry(key).or_default().insert(ability, level);
                    self.lane_armors_valid = false;
                    if let Body::Lane(index) = target {
                        if let Some(row) = state.line.get_mut(index) {
                            if ability == crate::spell::A04M {
                                row.a04m = level.max(0) as u32;
                            } else if ability == crate::spell::A11S {
                                row.a11s = i64::from(level).max(0);
                            }
                        }
                    }
                }
                // FOUNDATION checkpoint 27: a `metamorphosis` cast swapped the body's type. The
                // episode keeps the form and presents it until it expires (or for good, when the
                // row's `ahdu` is 0 - `MorphForm::until` is then `None`).
                Effect::Morph { key, from, to, until, .. } => {
                    self.story_world_valid = false;
                    state.spell_morphs.insert(key, crate::spell::MorphForm { type_id: to, back_to: from, until });
                }
                // `UnitRemoveBuffs(u, false, true)`: the landed negative buffs go, a lane row's
                // `A0VF` stun with them; a bolt still in flight lands afterwards.
                // FOUNDATION checkpoint 52: a purge strips **both** polarities (the engine's dispel
                // loop), so a `positive: true` strip drops the buffs whose polarity is the body's
                // own good - the shape `UnitRemoveBuffs(u,true,false)` would ask for, which the
                // port's own arm refuses because it holds no positive buff it can name.
                Effect::Unbuff { target, key, positive: true, negative: false } => {
                    self.story_world_valid = false;
                    if let Some(m) = state.spell_buffs.get_mut(&key) {
                        m.retain(|_, b| !(!b.kind.negative() && b.from <= now));
                    }
                    self.lane_armors_valid = false;
                    let _ = target;
                }
                Effect::Unbuff { target, key, negative: true, .. } => {
                    self.story_world_valid = false;
                    if let Some(m) = state.spell_buffs.get_mut(&key) {
                        m.retain(|_, b| !(b.kind.negative() && b.from <= now));
                    }
                    self.lane_armors_valid = false;
                    if let Body::Lane(index) = target {
                        if let Some(row) = state.line.get_mut(index) {
                            row.a11y.stunned_until = row.a11y.stunned_until.min(now);
                        }
                    }
                }
                other => state.spell_errors.push(format!("{label}: unapplied {other:?}")),
            }
        }
        stage_killed
    }

    /// FOUNDATION checkpoint 53: the body a **swinging script dummy** is presented as - its own type,
    /// its own point and facing, its own pools, and the rows a handler has written on it.
    ///
    /// The engine has one rule here and it is not dummy-specific: an attack raises
    /// `EVENT_UNIT_ATTACKED` with `GetAttacker()` the unit that swung, whoever owns it, and the map's
    /// on-attack trigger for the type fires with the target as `GetTriggerUnit()`. The port already
    /// presents that pair for an army attacker ([`Self::spell_world`]); what was missing was a
    /// presentation for a body the script itself created, which lives in the VM as a script unit and
    /// has no `Body` of its own.
    ///
    /// The presentation is a device, and is named as one: the dummy stands at `channel.x`/`channel.y`
    /// (the point the script created it at; the port gives it no walk) and its body is
    /// [`crate::episode::script_body`] - an army-shaped id derived from its VM unit index, which no army
    /// unit of the episode can hold. That is what lets a write to the dummy land in the episode's own
    /// stores (`spell_mana`/`spell_life` per presented id, `spell_ability_levels` per body key) without
    /// pretending the dummy is a lane row or the stage. A write that names an *army* number the port
    /// keeps (a position, a buff) lands on that id and reaches no real unit, which is the honest
    /// answer: the port has no army body for this unit.
    ///
    /// The pools start where the map starts them: `spell_mana`'s initial value is the type's own
    /// `umpi` (the map uses mana as a swing counter - `cHo` fires at 115, `VPF` at 120, `sct` at 75 -
    /// so the start value, not the maximum, is the counter's zero) and life is the type's own maximum,
    /// moved by any `SetUnitState` the body itself writes.
    pub(crate) fn script_attacker_unit(
        &self,
        state: &EpisodeState,
        channel: &ScriptAttacker,
        target: crate::spell::Body,
        map: &MapData,
        now: f64,
    ) -> crate::spell::WorldUnit {
        use crate::spell::{body_key, Body, WorldUnit};
        let uid = crate::episode::script_body(channel.unit);
        let key = body_key(Body::Army(uid));
        let raw = crate::spell::rawcode(channel.type_id);
        let mut abilities: BTreeMap<i32, i32> = map.spell_uabi(&raw);
        if let Some(levels) = state.spell_ability_levels.get(&key) {
            abilities.extend(levels.iter().map(|(id, level)| (*id, *level)));
        }
        let buffs = state.spell_buffs_now(key, now);
        abilities.extend(buffs.iter().filter(|(id, _)| **id != 0).map(|(id, b)| (*id, b.level)));
        // FOUNDATION checkpoint 54: the two friendly regeneration auras a carrier holds cover the
        // carrier itself (`atar` names `self`), so its own pool reads include them - a `Hab1` row is
        // a flat mana per second and a `Uau2` row a fraction of the body's own rate. The map's
        // `h08M` carries both, and its life counter is what `sct` reads (`== 45.`), so the term has
        // to be in the same number the handler sees.
        let aura_mana = state.spell_aura_mana_regen(channel.x, channel.y, now);
        let aura_life = state.spell_aura_life_regen(channel.x, channel.y, now);
        let mana = map.spell_mana(&raw).map(|(init, max, regen)| {
            let (value, at) = state.spell_mana.get(&uid).copied().unwrap_or((init, now));
            (((value + (regen + aura_mana) * (now - at).max(0.0)).min(max)) as f32, max as f32)
        });
        let life = map.spell_life_start(&raw).map(|(max, regen)| {
            let (value, at) = state.spell_life.get(&uid).copied().unwrap_or((max, now));
            ((value + (regen + aura_life) * (now - at).max(0.0)).min(max) as f32, max as f32)
        });
        let life_known = life.is_some();
        let (life, max_life) = life.unwrap_or((1.0, 1.0));
        let (x, y) = (channel.x as f32, channel.y as f32);
        let (tx, ty) = match target {
            Body::Lane(index) => state.line.get(index).map(|_| state.lane_point(index)).unwrap_or((channel.x, channel.y)),
            _ => (channel.x, channel.y),
        };
        let facing = (ty as f32 - y).atan2(tx as f32 - x).to_degrees();
        WorldUnit {
            body: Body::Army(uid),
            key,
            type_id: channel.type_id,
            owner: 0,
            x,
            y,
            facing,
            life,
            max_life,
            life_known,
            abilities: abilities.into(),
            classes: map.spell_classes(&raw),
            mana,
            buffs,
            hero: map.hero_stats(&raw).map(|h| (h.level as i32, [h.attribute(0), h.attribute(1), h.attribute(2)])),
            user_data: state.spell_user_data.get(&key).copied().unwrap_or(0),
            // The script's own `attack` order (`851983`) is the order this body was given.
            order: Some(851983),
            order_target: None,
            move_speed: map.spell_move_speed(&raw),
            acquire_range: map.spell_acquire_range(&raw),
            prop_window: state.spell_prop_now(map, key, &raw),
            prop_window_default: map.spell_prop_window_degrees(&raw),
            // A script unit's defence is its type's `udef` through a base-SLK fallback the port does
            // not hold (checkpoint 48's own refusal), so the read stays unmodelled.
            armor: None,
        }
    }

    /// FOUNDATION checkpoint 53: fire the map's on-attack handler for the type of a **script dummy's**
    /// swing, the way [`Self::spell_on_attack`] fires it for an army body's.
    ///
    /// Returns whether the handler ran to completion on modelled natives. A path that reaches an
    /// unmodelled native is rolled back (`spell_rollbacks`) and the caller leaves the swing as the
    /// plain weapon hit it was - the fail-closed rule the army dispatch has always used, so a
    /// handler's payload is never half-applied.
    fn sync_clone_stacks(
        vm: &mut crate::jass_vm::VmState,
        layer: &crate::spell::SpellLayer,
        clone_stacks: i64,
    ) {
        let qn = clone_stacks.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        vm.set_global_elem(&layer.prog, "qN", 0, crate::jass_vm::Value::Int(qn));
    }

    pub(crate) fn spell_script_on_attack(
        &mut self,
        state: &mut EpisodeState,
        channel: &ScriptAttacker,
        target: crate::spell::Body,
        hits: &mut BTreeMap<usize, f64>,
        now: f64,
    ) -> bool {
        use crate::spell::Effect;
        if state.config.profile != "autonomous" || !crate::spell::LAYER_CAPS.dummy_on_attack {
            return false;
        }
        let map = self.map;
        let Ok(layer) = map.spell_layer() else {
            return false;
        };
        let raw = crate::spell::rawcode(channel.type_id);
        let Some(handler) = layer.handlers.get(&raw) else {
            return false;
        };
        if !layer.enabled(&raw) {
            return false;
        }
        if state.shared.state() == 0 {
            return false;
        }
        state.spell_mana_init(map, now);
        state.spell_life_init(map, now);
        let attacker = self.script_attacker_unit(state, channel, target, map, now);
        let owned_units;
        let units: &[crate::spell::WorldUnit] = if self.story_world_caching {
            self.refresh_story_world_cache(state, layer, now);
            self.attack_world_scratch.clear();
            self.attack_world_scratch
                .reserve(1 + self.story_world_cache.len());
            self.attack_world_scratch.push(attacker);
            self.attack_world_scratch
                .extend_from_slice(&self.story_world_cache);
            &self.attack_world_scratch
        } else {
            let mut v = self.spell_world(state, None, layer, now);
            v.insert(0, attacker);
            owned_units = v;
            &owned_units
        };
        let max_level = &layer.body_ability_levels;
        let mut oi = state.shared.state();
        let vm_was_none = state.spell_vm.is_none();
        let vm = std::sync::Arc::make_mut(state.spell_vm.get_or_insert_with(|| layer.init.clone()));
        if vm_was_none && state.config.clear_count != 0 {
            let cc = state
                .config
                .clear_count
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            vm.set_global_elem(&layer.prog, "eE", 0, crate::jass_vm::Value::Int(cc));
        }
        vm.player_states.insert((0, crate::spell::PLAYER_STATE_RESOURCE_GOLD), state.gold);
        vm.player_states.insert((0, crate::spell::PLAYER_STATE_RESOURCE_LUMBER), state.lumber);
        if vm_was_none || !self.techs_synced {
            for (id, level) in &state.levels.0 {
                vm.player_techs.insert((0, crate::spell::type_id(id)), *level as i32);
            }
            self.techs_synced = true;
        }
        Self::sync_clone_stacks(vm, layer, state.clone_stacks);
        let rng = &mut state.rng;
        let mut draw = || rng.random();
        let dispatch = layer.on_attack(vm, units, target, max_level, &mut oi, now, &mut draw);
        state.spell_dispatches += 1;
        if let Some(native) = dispatch.unsupported {
            *state.spell_rollbacks.entry(native).or_insert(0) += 1;
            return false;
        }
        state.shared = SharedOi::new(oi);
        if let Some(error) = dispatch.error {
            state.spell_errors.push(format!("{raw} {} :{} (script swing): {error}", handler.name, handler.line));
            return false;
        }
        if dispatch.effects.iter().any(|e| matches!(e, Effect::Damage { .. })) {
            state.procs += 1;
        }
        let label = format!("{raw} {} (script swing)", handler.name);
        // The attacker is a script unit, not an army body: no army index reaches the applier, so a
        // write a handler aims at its own army keeps the applier's own refusal for it.
        self.spell_apply(state, dispatch.effects, hits, now, &label, None);
        true
    }

    /// FOUNDATION checkpoints 15-16: run the attacker type's own on-attack handler (`tLt`
    /// `:70779` via `ILt` `:85273-:85278`) in the map interpreter. Returns true when the handler
    /// ran to completion on modelled natives, so the caller skips the fixed `SKILL_ROWS` proc; a
    /// path that reaches an unmodelled native is rolled back (counted in `spell_rollbacks`) and
    /// the fixed proc runs as before.
    pub(crate) fn spell_on_attack(
        &mut self,
        state: &mut EpisodeState,
        army_index: usize,
        target: crate::spell::Body,
        hits: &mut BTreeMap<usize, f64>,
        now: f64,
    ) -> bool {
        use crate::spell::Effect;
        if state.config.profile != "autonomous" {
            return false;
        }
        let map = self.map;
        let Ok(layer) = map.spell_layer() else {
            return false;
        };
        let raw = state.army.units[army_index].raw.clone();
        // FOUNDATION checkpoint 27: an attacker in a live `metamorphosis` form is that form's type,
        // so the map's own `tLt` lookup (`:70779`, by the attacker's type id) answers the form's
        // handler.
        let key = crate::spell::body_key(crate::spell::Body::Army(state.army.units[army_index].uid));
        let raw = state.spell_morph_raw(key, &raw, now);
        let Some(handler) = layer.handlers.get(&raw) else {
            return false;
        };
        if !layer.enabled(&raw) {
            return false;
        }
        // `Mto` (`:4114`) would draw the engine's `GetRandomInt` on OI == 0; not modelled.
        if state.shared.state() == 0 {
            return false;
        }
        state.spell_mana_init(map, now);
        state.spell_life_init(map, now);
        let owned_units;
        let units: &[crate::spell::WorldUnit] = if self.story_world_caching {
            self.refresh_story_world_cache(state, layer, now);
            let att_unit = self.spell_world_single_attacker(state, army_index, target, layer, now);
            self.attack_world_scratch.clear();
            self.attack_world_scratch.reserve(self.story_world_cache.len());
            self.attack_world_scratch.push(att_unit);
            if army_index < self.story_world_cache.len() {
                self.attack_world_scratch
                    .extend_from_slice(&self.story_world_cache[..army_index]);
                self.attack_world_scratch
                    .extend_from_slice(&self.story_world_cache[army_index + 1..]);
            }
            &self.attack_world_scratch
        } else {
            owned_units = self.spell_world(state, Some((army_index, target)), layer, now);
            &owned_units
        };
        let max_level = &layer.body_ability_levels;
        let mut oi = state.shared.state();
        let vm_was_none = state.spell_vm.is_none();
        let vm = std::sync::Arc::make_mut(state.spell_vm.get_or_insert_with(|| layer.init.clone()));
        if vm_was_none && state.config.clear_count != 0 {
            let cc = state
                .config
                .clear_count
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            vm.set_global_elem(&layer.prog, "eE", 0, crate::jass_vm::Value::Int(cc));
        }
        // FOUNDATION checkpoint 33: the purse a dispatch reads is the episode's own. The map's player
        // 0 is the army's owner (`spell_world` presents it that way), so `GetPlayerState(Player(0),…)`
        // must answer the episode's gold and lumber, and `SetPlayerState`'s write lands back on them
        // through [`Effect::PlayerState`] in `spell_apply`.
        vm.player_states.insert((0, crate::spell::PLAYER_STATE_RESOURCE_GOLD), state.gold);
        vm.player_states.insert((0, crate::spell::PLAYER_STATE_RESOURCE_LUMBER), state.lumber);
        // FOUNDATION checkpoint 35: the same presentation for the tech table. The levels the episode
        // owns (`LevelState`: the map's own start-level function's grants plus every research the
        // episode ran) are what `GetPlayerTechCount(Player(0), id, flag)` must answer, and a write
        // comes back through [`Effect::Tech`].
        if vm_was_none || !self.techs_synced {
            for (id, level) in &state.levels.0 {
                vm.player_techs.insert((0, crate::spell::type_id(id)), *level as i32);
            }
            self.techs_synced = true;
        }
        Self::sync_clone_stacks(vm, layer, state.clone_stacks);
        let rng = &mut state.rng;
        let mut draw = || rng.random();
        let dispatch = layer.on_attack(vm, units, target, max_level, &mut oi, now, &mut draw);
        state.spell_dispatches += 1;
        if let Some(native) = dispatch.unsupported {
            *state.spell_rollbacks.entry(native).or_insert(0) += 1;
            return false;
        }
        state.shared = SharedOi::new(oi);
        if let Some(error) = dispatch.error {
            state.spell_errors.push(format!("{raw} {} :{}: {error}", handler.name, handler.line));
            return false;
        }
        if dispatch.effects.iter().any(|e| matches!(e, Effect::Damage { .. })) {
            state.procs += 1;
        }
        let label = format!("{raw} {}", handler.name);
        self.spell_apply(state, dispatch.effects, hits, now, &label, Some(army_index));
        true
    }

    /// FOUNDATION checkpoint 16: fire the spell layer's timers and delayed point damage due by
    /// game time `self.round_game_t0 + t`, then land their lane damage (row deaths handled as in
    /// the attack loop). Runs before the lane attacks of the tick.
    pub(crate) fn spell_timers(&mut self, state: &mut EpisodeState, t: f64) {
        if state.config.profile != "autonomous" {
            return;
        }
        match state.spell_vm.as_deref() {
            Some(vm) if crate::spell::SpellLayer::pending(vm) => {}
            _ => return,
        }
        let map = self.map;
        let Ok(layer) = map.spell_layer() else {
            return;
        };
        let now = self.round_game_t0 + t;
        state.spell_mana_init(map, now);
        state.spell_life_init(map, now);
        // Fast path: when the hero group slot `gv[0]` is already allocated and no armed timer or
        // delayed `UnitDamagePoint` is due at `now` (~90% of combat ticks), advance any marching
        // dummies and clock without rebuilding the full `spell_world` / `VmUnit` snapshot.
        let can_skip_snapshot = state.spell_vm.as_deref().is_some_and(|vm| {
            let gv_ready = vm
                .global_elem(&layer.prog, "gv", 0)
                .map_or(true, |v| v.int() != 0);
            gv_ready && !crate::spell::SpellLayer::has_due(vm, now)
        });
        if can_skip_snapshot {
            if let Some(arc) = state.spell_vm.as_mut() {
                let vm = std::sync::Arc::make_mut(arc);
                vm.advance_marches(now);
                vm.now = vm.now.max(now);
            }
            return;
        }
        self.refresh_story_world_cache(state, layer, now);
        let max_level = &layer.body_ability_levels;
        let mut oi = state.shared.state();
        let Some(arc) = state.spell_vm.as_mut() else { return };
        let vm = std::sync::Arc::make_mut(arc);
        // FOUNDATION checkpoint 33: the same presentation a dispatch gets (see `spell_on_attack`).
        vm.player_states.insert((0, crate::spell::PLAYER_STATE_RESOURCE_GOLD), state.gold);
        vm.player_states.insert((0, crate::spell::PLAYER_STATE_RESOURCE_LUMBER), state.lumber);
        // FOUNDATION checkpoint 35: and the same tech presentation.
        if !self.techs_synced {
            for (id, level) in &state.levels.0 {
                vm.player_techs.insert((0, crate::spell::type_id(id)), *level as i32);
            }
            self.techs_synced = true;
        }
        Self::sync_clone_stacks(vm, layer, state.clone_stacks);
        let rng = &mut state.rng;
        let mut draw = || rng.random();
        let dispatch = layer.run_timers(vm, &self.story_world_cache, now, max_level, &mut oi, &mut draw);
        state.shared = SharedOi::new(oi);
        state.spell_timer_fires += u64::from(dispatch.fired);
        for native in dispatch.rolled_back {
            *state.spell_rollbacks.entry(format!("timer:{native}")).or_insert(0) += 1;
        }
        if let Some(error) = dispatch.error {
            state.spell_errors.push(format!("timer: {error}"));
        }
        let mut lane = BTreeMap::new();
        self.spell_apply(state, dispatch.effects, &mut lane, now, "timer", None);
        let mut indices: Vec<usize> = lane.keys().copied().collect();
        indices.sort_unstable_by(|a, b| b.cmp(a));
        for index in indices {
            let amount = lane[&index] * state.line[index].a11y.damage_taken(now);
            state.combat_log.push(crate::lane::CombatHit { attacker: 0, target: index as u32, damage: amount as f32 });
            state.line[index].hp -= amount;
            if state.line[index].hp <= 0.0 {
                self.story_world_valid = false;
                self.lane_armors_valid = false;
                let dead = state.line.remove(index);
                self.lane_row_died(state, &dead, t);
            } else if self.story_world_valid {
                let slot = state.army.units.len() + index;
                if let Some(u) = self.story_world_cache.get_mut(slot) {
                    u.life = state.line[index].hp as f32;
                    if state.line[index].max_hp <= 0.0 {
                        u.max_life = state.line[index].hp as f32;
                    }
                }
            }
        }
    }

    /// FOUNDATION checkpoint 24: run the map's own stage-spawn function for the body the episode
    /// just brought up (`STAGES[index].spawn_fn`, `Z7F` :34047 for `n000`). `story_spawn` cannot do
    /// it (no game clock, no VM at reset), so it leaves `spell_stage_script` and the first combat
    /// tick spends it here - before that tick's lane attacks, so the body's script-created
    /// `EVENT_UNIT_DAMAGED` subscription exists before any hit can land on it.
    pub(crate) fn refresh_story_world_cache(
        &mut self,
        state: &EpisodeState,
        layer: &crate::spell::SpellLayer,
        now: f64,
    ) {
        let stage_up =
            state.story_enabled() && (0..14).contains(&state.story_stage) && state.story_pending < 0;
        if !self.story_world_valid
            || self.story_world_at != now
            || self.story_world_cache.len()
                != state.army.units.len() + state.line.len() + usize::from(stage_up)
        {
            self.ensure_lane_armors(state, now);
            self.story_world_cache = self.spell_world(state, None, layer, now);
            self.story_world_at = now;
            self.story_world_valid = true;
            return;
        }
        if stage_up {
            let stage_key = crate::spell::stage_body_key(state.story_stage as usize);
            if let Some(last) = self.story_world_cache.last_mut() {
                if last.body == crate::spell::Body::Stage && last.key == stage_key {
                    last.life = state.story_hp as f32;
                    return;
                }
            }
        } else if self
            .story_world_cache
            .last()
            .is_none_or(|u| u.body != crate::spell::Body::Stage)
        {
            return;
        }
        self.ensure_lane_armors(state, now);
        self.story_world_cache = self.spell_world(state, None, layer, now);
        self.story_world_at = now;
        self.story_world_valid = true;
    }

    pub(crate) fn spell_stage_spawn(&mut self, state: &mut EpisodeState, t: f64) {
        if state.config.profile != "autonomous" {
            return;
        }
        let Some(index) = state.spell_stage_script else {
            return;
        };
        if !(0..14).contains(&state.story_stage) || state.story_stage as usize != index || state.story_pending >= 0 {
            return;
        }
        let map = self.map;
        let Ok(layer) = map.spell_layer() else {
            return;
        };
        state.spell_stage_script = None;
        self.story_world_valid = false;
        let now = self.round_game_t0 + t;
        state.spell_mana_init(map, now);
        state.spell_life_init(map, now);
        let units = self.spell_world(state, None, layer, now);
        let max_level = &layer.stage_ability_levels;
        let mut oi = state.shared.state();
        let Some(arc) = state.spell_vm.as_mut() else {
            return;
        };
        let vm = std::sync::Arc::make_mut(arc);
        let rng = &mut state.rng;
        let mut draw = || rng.random();
        let dispatch = layer.run_stage_spawn(layer.caps, vm, &units, max_level, index, &mut oi, now, &mut draw);
        state.shared = SharedOi::new(oi);
        if let Some(native) = dispatch.unsupported {
            *state.spell_rollbacks.entry(format!("stage-spawn:{native}")).or_insert(0) += 1;
            return;
        }
        if let Some(error) = dispatch.error {
            state.spell_errors.push(format!("stage {index} spawn: {error}"));
            return;
        }
        let mut lane = BTreeMap::new();
        self.spell_apply(state, dispatch.effects, &mut lane, now, "stage spawn", None);
        if !lane.is_empty() {
            state.spell_errors.push(format!("stage {index} spawn: damage to the lane"));
        }
        // Did the script actually register a damage subscription on the body it created?
        let key = crate::spell::stage_body_key(index);
        let mut subscribed = false;
        if let Some(vm) = state.spell_vm.as_deref() {
            if let Some(&handle) = vm.host_units.get(&key) {
                subscribed = !crate::jass_vm::Exec::unit_triggers(vm, handle, layer.damaged).is_empty();
            }
        }
        state.spell_stage_subscribed = subscribed;
    }

    /// FOUNDATION checkpoint 24: fire the live stage body's `EVENT_UNIT_DAMAGED` subscription - the
    /// one its own spawn function registered on that exact handle (`Z7F` :34055,
    /// `TriggerRegisterUnitEvent` :4166-) - with the hit's amount and the attacking army unit as the
    /// damage source. It runs before the hit is applied, the way the engine's damage event does.
    ///
    /// A dispatch that reaches an unmodelled native is rolled back as always and counted under
    /// `stage:<native>`; its effects are applied through `spell_apply`, and a damage they deal to the
    /// stage does not open a second event (`spell_stage_event_open`).
    pub(crate) fn spell_stage_damaged(&mut self, state: &mut EpisodeState, source: Option<usize>, amount: f64, now: f64) {
        if state.config.profile != "autonomous" || state.spell_stage_event_open || !state.spell_stage_subscribed {
            return;
        }
        if !(0..14).contains(&state.story_stage) || state.story_pending >= 0 {
            return;
        }
        let map = self.map;
        let Ok(layer) = map.spell_layer() else {
            return;
        };
        let index = state.story_stage as usize;
        let attacker = source.and_then(|i| state.army.units.get(i).map(|u| u.uid));
        state.spell_mana_init(map, now);
        state.spell_life_init(map, now);
        let uncached_units;
        let units: &[crate::spell::WorldUnit] = if self.story_world_caching {
            self.refresh_story_world_cache(state, layer, now);
            &self.story_world_cache
        } else {
            uncached_units = self.spell_world(state, None, layer, now);
            &uncached_units
        };
        let max_level = &layer.stage_ability_levels;
        let mut oi = state.shared.state();
        let Some(arc) = state.spell_vm.as_mut() else {
            return;
        };
        let vm = std::sync::Arc::make_mut(arc);
        Self::sync_clone_stacks(vm, layer, state.clone_stacks);
        let stage_key = crate::spell::stage_body_key(index);
        let attacker_key = attacker.map(|uid| crate::spell::body_key(crate::spell::Body::Army(uid)));
        let need_pre_intern = !vm.host_units.contains_key(&stage_key)
            || attacker_key.is_some_and(|k| !vm.host_units.contains_key(&k));
        if need_pre_intern {
            crate::spell::SpellLayer::present_fast(vm, units);
        }
        let Some(&stage) = vm.host_units.get(&stage_key) else {
            return;
        };
        let attacker_handle = attacker_key.and_then(|k| vm.host_units.get(&k).copied());
        let rng = &mut state.rng;
        let mut draw = || rng.random();
        let ctx = crate::jass_vm::EventCtx {
            trigger_unit: Some(stage),
            damage: amount as f32,
            damage_source: attacker_handle,
            ..Default::default()
        };
        let dispatch = layer.on_unit_event(layer.caps, vm, units, max_level, stage, layer.damaged, ctx, &mut oi, now, &mut draw);
        state.shared = SharedOi::new(oi);
        state.spell_stage_events += 1;
        if let Some(native) = dispatch.unsupported {
            *state.spell_rollbacks.entry(format!("stage:{native}")).or_insert(0) += 1;
            return;
        }
        if let Some(error) = dispatch.error {
            state.spell_errors.push(format!("stage damage event: {error}"));
            return;
        }
        state.spell_stage_event_open = true;
        let mut lane = BTreeMap::new();
        self.spell_apply(state, dispatch.effects, &mut lane, now, "stage event", source);
        state.spell_stage_event_open = false;
        if !lane.is_empty() {
            state.spell_errors.push("stage damage event: damage to the lane".to_owned());
        }
    }
}
