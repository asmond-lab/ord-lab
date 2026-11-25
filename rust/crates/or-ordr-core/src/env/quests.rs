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

/// `episode.QUEST_SPECS`: (code, abilities, types, select wisps, lumber, needs hero).
///
/// Map quest handlers (`war3map-recovered.j`):
/// - `Q001` (`fjF` :51986-:52006, `오늘만산다`): `qt[djF] >= 11` (:51995) -> `XEt(Player(djF), 3)` (:52004).
/// - `Q002` (`QIo` :24933-:24952, `목재수집`): `EJ[FIo] >= 9` (:24938) -> `Z6F(Player(FIo), 3)` (:24947).
/// - `Q003` (`pro` :64960-:64976, `도박중독`): `PE[Wro] >= 4 && rE[Wro] >= 4 && EE[Wro] >= 4` (:64966) -> `XEt(Player(Wro), 2)` (:64974).
/// - `Q004` (`OLo` :22499-:22515, `도박실패(하급)`): `LE[pLo] >= 4` (:22505) -> `mUt(Player(pLo), 1)` (:22513).
/// - `Q005` (`sXo` :69781-:69797 / `FXo` :69773-:69780, `도박실패(중급)`): `rE[QXo] - RE[QXo] >= 4` (:69787) -> `FXo(QXo)` (:69795, `wW` `A09C` +1).
/// - `Q006` (`vso` :74358-:74374 / `gUt` :74353-:74357, `도박실패(고급)`): `UE[Aso] >= 4` (:74364) -> `gUt(Player(Aso), 1)` (:74372).
/// - `Q007` (`SGo` :27388-:27406, `MVP 선정`): `Xv[CGo] >= 4` (:27393) -> `XEt(Player(CGo), 1)` (:27401).
/// - `Q008` (`GWF` :13876-:13892, `유닛조합(초월)`): `A07O` + hero (:13882) -> `XEt(Player(hWF), 2)` (:13890).
/// - `Q009` (`vAo` :73535-:73551, `유닛조합(불멸)`): `A905` (:73541) -> `XEt(Player(AAo), 2)` (:73549).
/// - `Q010` (`WHt` :32010-:32026, `유닛조합(영원)`): `A906` (:32016) -> `XEt(Player(xHt), 2)` (:32024).
/// - `Q011` (`yUo` :78232-:78248, `유닛조합(제한)`): `A907` (:78238) -> `XEt(Player(KUo), 1)` (:78246).
/// - `Q012` (`FAo` :11738-:11754, `유닛조합(왜곡)`): `A0QH` (:11744) -> `XEt(Player(tAo), 1)` (:11752).
/// - `Q013` (`Kpo` :18739-:18755, `유닛조합(아이템)`): `h067`/`h08O`/`H0BK` (:18745) -> `XEt(Player(epo), 3)` (:18753).
/// - `Q014` (`IVo` :16042-:16058 / `oVo` :16038-:16041, `콰트로`): `Ev[FVo] >= 4` (:16048) -> `oVo(FVo)` (:16056, `wW` `A0X0` level 2).
/// - `Q015` (`UjF` :30400-:30416 / `CjF` :30397-:30399, `트리플`): `Ev[SjF] >= 3` (:30406) -> `CjF(SjF)` (:30414, +1 trait point).
/// - `Q016` (`Cdo` :8652-:8671, `리사이클`): `Wo[ndo] >= 9` (:8657) -> `XEt(Player(ndo), 2)` (:8666).
/// - `Q017` (`ppo` :64846-:64862, `유닛조합(신비)`): `A909` (:64852) -> `Z6F(Player(Wpo), 5)` (:64860).
pub(crate) const QUEST_SPECS: &[QuestRow] = &[
    ("Q001", &[], &[], 3, 0, false),
    ("Q002", &[], &[], 0, 3, false),
    ("Q017", &["A909"], &[], 0, 5, false),
    ("Q008", &["A07O"], &[], 2, 0, true),
    ("Q009", &["A905"], &[], 2, 0, false),
    ("Q010", &["A906"], &[], 2, 0, false),
    ("Q003", &[], &[], 2, 0, false),
    ("Q004", &[], &[], 0, 0, false),
    ("Q005", &[], &[], 0, 0, false),
    ("Q006", &[], &[], 0, 0, false),
    ("Q007", &[], &[], 1, 0, false),
    ("Q011", &["A907"], &[], 1, 0, false),
    ("Q012", &["A0QH"], &[], 1, 0, false),
    ("Q013", &[], &["h067", "h08O", "H0BK"], 3, 0, false),
    ("Q014", &[], &[], 0, 0, false),
    ("Q015", &[], &[], 0, 0, false),
    ("Q016", &[], &[], 2, 0, false),
];

pub(crate) fn quest_met(state: &EpisodeState, code: &str) -> bool {
    match code {
        // `pkF` :64631-:64647: `Q000` (`고고학자`) completes on `hv[WkF] >= 2` (:64637).
        "Q000" => return state.hv[0] >= crate::nav::ARCHAEOLOGIST_UNIQUES,
        // `fjF` :51986-:52006: `Q001` (`오늘만산다`) completes on `Dk < 15 and qt[djF] >= 11` (:51992, :51995).
        "Q001" => {
            return if state.config.profile == "autonomous" {
                state.round < 15 && state.qt >= 11
            } else {
                state.qt >= 11
            };
        }
        // `QIo` :24933-:24952: `Q002` (`목재수집`) completes on `EJ[FIo] >= 9` (:24938).
        "Q002" => return state.lumber_gathered >= 9,
        // `pro` :64960-:64976: `Q003` (`도박중독`) completes on `PE[Wro] >= 4 and rE[Wro] >= 4 and EE[Wro] >= 4` (:64966).
        // `PE` is incremented on every `h06B` gamble (`dnF` :49516), `rE` on `h06C` (`ICF` :15612), `EE` on `h06D` (`YnF` :33798).
        "Q003" => {
            let pe = state
                .counts
                .get("PE")
                .copied()
                .unwrap_or(0)
                .max(state.gamble_fails);
            let re = state
                .counts
                .get("rE")
                .copied()
                .unwrap_or(0)
                .max(state.mid_gamble_fails);
            let ee = state
                .counts
                .get("EE")
                .copied()
                .unwrap_or(0)
                .max(state.high_gamble_fails);
            return pe >= 4 && re >= 4 && ee >= 4;
        }
        // `OLo` :22499-:22515: `Q004` (`도박실패(하급)`) completes on `LE[pLo] >= 4` (:22505).
        "Q004" => return state.gamble_fails >= 4,
        // `sXo` :69781-:69797: `Q005` (`도박실패(중급)`) completes on `rE[QXo] - RE[QXo] >= 4` (:69787).
        "Q005" => return state.mid_gamble_fails >= 4,
        // `vso` :74358-:74374: `Q006` (`도박실패(고급)`) completes on `UE[Aso] >= 4` (:74364).
        "Q006" => return state.high_gamble_fails >= 4,
        // `SGo` :27388-:27406: `Q007` (`MVP 선정`) completes on `Xv[CGo] >= 4` (:27393).
        // `Xv[TY]` is incremented by 1 on each story stage completion (`L7F` :71394, `s1F` :63944, `u1F` :17786, `v5F` :7639, ...).
        // `story_rv` starts at 1 on stage-0 spawn (:34059) and rises by 1 per stage kill (`story_on_kill`).
        "Q007" => {
            let xv = state.counts.get("Xv").copied().unwrap_or(0);
            return xv >= 4
                || state.story_rv >= 5
                || (state.story_stage >= 4
                    && (state.story_stage as usize) < crate::story::STAGES.len());
        }
        // `IVo` :16042-:16058: `Q014` (`콰트로`) completes on `Ev[FVo] >= 4` (:16048).
        "Q014" => return state.top_tier >= 4,
        // `UjF` :30400-:30416: `Q015` (`트리플`) completes on `Ev[SjF] >= 3` (:30406).
        "Q015" => return state.top_tier >= 3,
        // `Cdo` :8652-:8671: `Q016` (`리사이클`) completes on `Wo[ndo] >= 9` (:8657).
        "Q016" => return state.recycled >= 9,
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

/// Apply the exact map payout and one-shot latches for a completed quest `code`.
pub(crate) fn apply_quest_reward(state: &mut EpisodeState, code: &str) {
    if let Some((_, _, _, wisps, lumber, _)) = QUEST_SPECS.iter().find(|row| row.0 == code) {
        if *lumber != 0 {
            state.lumber += *lumber as i32;
        }
        if *wisps != 0 {
            state.select_wisps += *wisps as i32;
        }
    }
    match code {
        // `NkF` :64627-:64630 (`pkF` :64645): `XEt(2)` + `yEt(1)`, idempotent via `archaeologist_done`.
        "Q000" => pay_archaeologist(state, 0),
        // `OLo` :22505-:22514: `set HW[pLo]=false`, `call mUt(Player(pLo),1)` (`e017`).
        "Q004" => {
            if !state.gamble_fail_done {
                state.gamble_fail_done = true;
                state.missions_done += 1;
                if state.config.profile == "autonomous" {
                    state.held_e017 += 1;
                } else {
                    let pool = state.map.pool("KE");
                    let raw = state.rng.choice(&pool);
                    let unit = state.make_unit(&raw);
                    state.army.add(unit).expect("gamble consolation");
                }
            }
        }
        // `sXo` :69787-:69796 / `FXo` :69773-:69780: `set XA[QXo]=false`, add/inc `$41303943` (`A09C`) on `wW[QXo]`.
        "Q005" => {
            if !state.mid_fail_done {
                state.mid_fail_done = true;
                state.missions_done += 1;
                state.wildcard_charges += 1;
                *state
                    .ww_ability_levels
                    .entry("A09C".to_owned())
                    .or_insert(0) += 1;
            }
        }
        // `vso` :74364-:74373 / `gUt` :74353-:74357: `set Lx[Aso]=false`, `call gUt(Player(Aso),1)` (`e019`).
        "Q006" => {
            if !state.high_fail_done {
                state.high_fail_done = true;
                state.missions_done += 1;
                if state.config.profile == "autonomous" {
                    state.held_e019 += 1;
                } else {
                    let n_u = state.rng.randint(1, 100) <= 99;
                    let pool = state.map.pool(if n_u { "nU" } else { "kU" });
                    let raw = state.rng.choice(&pool);
                    let unit = state.make_unit(&raw);
                    state.grant_army_unit(unit).expect("h06D fail reward");
                }
            }
        }
        // `IVo` :16056 / `oVo` :16038-:16041: `mkF(wW[tVo],$41305830,true)` + `SetUnitAbilityLevel(wW[tVo],$41305830,2)`.
        "Q014" => {
            state.ww_ability_levels.insert("A0X0".to_owned(), 2);
        }
        // `UjF` :30414 / `CjF` :30397-:30399: `+1` `PLAYER_STATE_RESOURCE_FOOD_USED` (trait point).
        "Q015" => {
            state.traits += 1;
        }
        // `Cdo` :8658: `set zW[ndo]=false` (wisps already paid via `QUEST_SPECS`).
        "Q016" => {
            state.recycle_done = true;
        }
        _ => {}
    }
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
        apply_quest_reward(state, &code);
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
        if state.traits < crate::item_flags::NV_TRAIT_COST
            || state.player_disabled_abilities.contains(spell)
        {
            return;
        }
        let Some(applied) = state
            .army
            .get(uid)
            .filter(|unit| unit.has_ability(spell) && !unit.removed.contains(spell))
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
    if state.config.profile == "autonomous" {
        match spell {
            // `DhF` `:9651-:9679`: `A12M` increments `A0LE` and branches on its new level `whf`.
            "A12M" => {
                if state.traits < i64::from(traits::TRAIT_COST_POINTS)
                    || state.player_disabled_abilities.contains("A12M")
                {
                    return;
                }
                let Some(unit) = state.army.get_mut(uid) else {
                    return;
                };
                if unit.uid == 0
                    || !unit.has_ability("A12M")
                    || unit.removed.contains("A12M")
                {
                    return;
                }
                let whf = {
                    let level = unit.ability_levels.entry("A0LE".to_owned()).or_insert(1);
                    *level += 1;
                    *level
                };
                let mut disable_a0ld = false;
                match whf {
                    3 => {
                        let level = unit.ability_levels.entry("A0L9".to_owned()).or_insert(1);
                        *level += 1;
                    }
                    5 => {
                        unit.abilities.insert("A0LF".to_owned());
                        unit.ability_levels.entry("A0LF".to_owned()).or_insert(1);
                    }
                    7 => {
                        let level = unit.ability_levels.entry("A0LC".to_owned()).or_insert(1);
                        *level += 1;
                    }
                    10 => {
                        unit.ability_levels.insert("A0LF".to_owned(), 2);
                        disable_a0ld = true;
                    }
                    _ => {}
                }
                unit.removed.insert("A12M".to_owned());
                if disable_a0ld {
                    state.player_disabled_abilities.insert("A0LD".to_owned());
                }
                state.traits -= i64::from(traits::TRAIT_COST_POINTS);
                return;
            }
            // `Mko` `:20748-:20781`: `A1AQ` increments `A0RM`/`A0RO` on `h07I` and creates/levels `h04V` (`A0RL`).
            "A1AQ" => {
                if state.traits < i64::from(traits::TRAIT_COST_POINTS)
                    || state.player_disabled_abilities.contains("A1AQ")
                {
                    return;
                }
                let Some(unit) = state.army.get_mut(uid) else {
                    return;
                };
                if unit.uid == 0
                    || !unit.has_ability("A1AQ")
                    || unit.removed.contains("A1AQ")
                {
                    return;
                }
                *unit.ability_levels.entry("A0RM".to_owned()).or_insert(1) += 1;
                *unit.ability_levels.entry("A0RO".to_owned()).or_insert(1) += 1;
                unit.removed.insert("A1AQ".to_owned());
                if let Some(dummy) = state.army.units.iter_mut().find(|u| u.raw == "h04V") {
                    dummy.abilities.insert("A0RL".to_owned());
                    let lv = dummy.ability_levels.entry("A0RL".to_owned()).or_insert(1);
                    *lv += 1;
                } else {
                    let mut dummy = state.make_unit("h04V");
                    dummy.abilities.insert("A0RL".to_owned());
                    dummy.ability_levels.insert("A0RL".to_owned(), 2);
                    state.grant_army_unit(dummy).expect("A1AQ h04V");
                }
                state.traits -= i64::from(traits::TRAIT_COST_POINTS);
                return;
            }
            // `QhF` `:25285-:25345`: Vegapunk satellites `A14Q` (`H0AB`) / `A14R` (`H0AE`) on `H0AA`.
            "A14Q" | "A14R" => {
                if state.player_disabled_abilities.contains(spell)
                    || !state
                        .army
                        .get(uid)
                        .is_some_and(|u| u.uid > 0 && u.raw == "H0AA")
                {
                    return;
                }
                let aj = state.hero_aj.max(1);
                let trait_cost = 2 * aj;
                let wood_cost = 7 * aj;
                if state.traits < trait_cost || i64::from(state.lumber) < wood_cost {
                    return;
                }
                state.traits -= trait_cost;
                state.lumber -= wood_cost as i32;
                let summon_raw = if spell == "A14Q" { "H0AB" } else { "H0AE" };
                let summon = state.make_unit(summon_raw);
                let idx = state.army.units.len();
                state.grant_army_unit(summon).expect("vegapunk summon");
                state.ensure_ids();
                let summon_uid = state.army.units[idx].uid;
                state.hero_group.insert(summon_uid);
                state.player_disabled_abilities.insert(spell.to_owned());
                state.hero_vegapunk_summon();
                return;
            }
            // `QhF` `:25305-:25338`: Vegapunk York `A14U` (`H0AM`) on `H0AA`.
            "A14U" => {
                if state.player_disabled_abilities.contains("A14U")
                    || !state.army.get(uid).is_some_and(|u| {
                        u.uid > 0 && u.raw == "H0AA" && u.has_ability("A14U")
                    })
                    || state.traits < 4
                {
                    return;
                }
                state.traits -= 4;
                let summon = state.make_unit("H0AM");
                let idx = state.army.units.len();
                state.grant_army_unit(summon).expect("vegapunk H0AM");
                state.ensure_ids();
                let summon_uid = state.army.units[idx].uid;
                state.hero_group.insert(summon_uid);
                state.player_disabled_abilities.insert("A14U".to_owned());
                state.hero_wj += 2;
                return;
            }
            // `TSo` `:28572-:28585`: `H08J` `A0FO` spends 1 trait -> `clone_stacks += 1`.
            "A0FO" => {
                if state.traits < 1
                    || state.player_disabled_abilities.contains("A0FO")
                    || !state.army.get(uid).is_some_and(|u| {
                        u.uid > 0 && u.has_ability("A0FO") && !u.removed.contains("A0FO")
                    })
                {
                    return;
                }
                state.traits -= 1;
                state.clone_stacks += 1;
                return;
            }
            // `out` `:63456` / `Fut` `:12915`: `h08S` `A114` spends 1 trait, clones first owned `A912` with `A115`, removes caster.
            "A114" => {
                if state.traits < 1
                    || state.player_disabled_abilities.contains("A114")
                    || !state.army.get(uid).is_some_and(|u| {
                        u.uid > 0 && u.has_ability("A114") && !u.removed.contains("A114")
                    })
                {
                    return;
                }
                let Some(target_raw) = state
                    .army
                    .units
                    .iter()
                    .find(|u| u.uid != uid && u.raw != "h08S" && u.has_ability("A912"))
                    .map(|u| u.raw.clone())
                else {
                    return;
                };
                state.traits -= 1;
                let mut clone = state.make_unit(&target_raw);
                clone.abilities.insert("A115".to_owned());
                state.grant_army_unit(clone).expect("A114 clone");
                if let Some(pos) = state.army.units.iter().position(|u| u.uid == uid) {
                    state.army.units.remove(pos);
                }
                return;
            }
            _ => {}
        }
    }
    if state.config.profile == "autonomous" && map.traits.handler(spell).is_some() {
        if state.traits < i64::from(traits::TRAIT_COST_POINTS)
            || state.player_disabled_abilities.contains(spell)
            || !state
                .army
                .get(uid)
                .is_some_and(|unit| map.traits.can_use(unit, spell, state.traits as u32))
        {
            return;
        }
        // `CQF` (`A0RS`, :8192-:8218): `PC`, `XC` and `SetHeroXP` run before the body's
        // `UnitAddAbility(A0RU)` (:8214), so they go ahead of `apply_use`'s writes.
        if spell == "A0RS" {
            cqf_dismisses_the_seaking(state);
            state.hero_cqf(uid);
        }
        // `TWF` :28630-:28648: `SetHeroXP(unit, GetHeroXP(unit)+3000)` (:28641-:28642) before the
        // body's `IncUnitAbilityLevel` writes (:28643-:28644).
        if map
            .traits
            .handler(spell)
            .is_some_and(|handler| handler.handler == "TWF")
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
        // `Tso` :29056 removes `A0PE` (점 치기) from casting `H094` when summoning `h08L`.
        if plan.handler == "Tso" {
            if let Some(unit) = state.army.get_mut(uid) {
                unit.removed.insert("A0PE".to_owned());
                unit.abilities.remove("A0PE");
            }
        }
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
                state.grant_army_unit(unit).expect("trait-created unit");
            }
        }
        if lifecycle.removes_cast {
            if let Some(unit) = state.army.get_mut(uid) {
                unit.removed.insert(spell.to_owned());
            }
        }
        for disabled in &plan.disables {
            state.player_disabled_abilities.insert(disabled.clone());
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
