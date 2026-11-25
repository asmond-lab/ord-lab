//! Hero copies and navigation: the six hero-copy handlers, `navigate`, and the top-tier
//! ability refresh.

use super::*;

/// `RemoveUnit(trigger)` + `CreateUnitAtLoc(owner,raw,...)` at the same uid.
///
/// Trait re-create bodies that copy hero XP and attributes and add the new unit to `cO[gv[p]]`:
/// `G2o` :13152-:13156, `Nlo` :21881-:21885, `cSo` :37954-:37958, `hbt` :53972-:53976,
/// `srF` :70067-:70071, `xPt` :76879-:76883. Others (e.g. `j9F` :55664-:55669) copy nothing.
pub(crate) const HERO_COPY_HANDLERS: [&str; 6] = ["G2o", "Nlo", "cSo", "hbt", "srF", "xPt"];

/// The map copies hero XP and STR/AGI/INT onto the new unit (`:37954-:37958`, `:53972-:53976`,
/// `:13152-:13156`, `:76879-:76883`): `SetHeroXP(new, GetHeroXP(old))` then three
/// `ModifyHeroStat(..., bj_MODIFYMETHOD_SET, GetHeroStatBJ(old))`. FOUNDATION checkpoint 11
/// carries both in `autonomous`. The new unit is a new handle: `PC` still names the removed one
/// and `XC` was registered on that one, so the copy is not the player's `PC` hero any more.
pub(crate) fn recreate_unit(state: &mut EpisodeState, uid: u32, raw: &str, copies_hero: bool) -> bool {
    let mut fresh = state.make_unit(raw);
    let map = state.map;
    let autonomous = state.config.profile == "autonomous" && copies_hero;
    let Some(unit) = state.army.get_mut(uid) else {
        return false;
    };
    if autonomous {
        if let (Some(old), Some(new)) = (unit.hero.as_ref(), fresh.hero.as_mut()) {
            let _ = new.raise_xp(old.xp, &map.misc);
            for index in 0..3 {
                new.set_attribute(index, old.attribute(index));
            }
        }
    }
    let uid = unit.uid;
    let ready = unit.ready;
    *unit = fresh;
    unit.uid = uid;
    unit.ready = ready;
    if autonomous {
        if state.pc_hero == Some(uid) {
            state.pc_hero = None;
        }
        state.hero_group.insert(uid);
    }
    true
}

// ---------------------------------------------------------------------------
// navigation
// ---------------------------------------------------------------------------

/// `env._step_impl` navigation branches. Map: UPo :5691/:5703/:5720/:5723-:5724, PPo :5576-:5645,
/// CPo :5508-:5572, gPo :5801-:5877, ALo :5878, mco timeout :62213.
pub(crate) fn navigate(state: &mut EpisodeState, token: &str) {
    match token {
        "navi:UPo:1" => {
            // `UPo` SPo==1 :5688-:5693 = Av=1 then `pPo` :5679; the same body `mco` runs.
            state.mco_default();
        }
        "navi:UPo:2" => {
            state.navigation = Some("긴급소집".to_owned());
            state.wildcard_charges += 3;
        }
        "navi:UPo:3" => {
            state.navigation = Some("특성공학".to_owned());
            state.chct += 1;
            state
                .ww_ability_levels
                .insert("A0K8".to_owned(), state.chct + 1);
            state.traits += 1;
            if state.config.profile == "autonomous" {
                state.player_disabled_abilities.insert("A082".to_owned());
            }
        }
        "navi:PPo:1" => {
            state.navigation = Some("카지노".to_owned());
            state.pv = 1;
            state.rare_reroll_charges += 1;
            state
                .locked_shops
                .extend(["h06B".to_owned(), "h06C".to_owned()]);
            if state.config.mode == "isekai" {
                // `PPo` :5593-:5595 `set Hx[hPo]=2*Hx[hPo]+iE[hPo]` then
                // `AddUnitToStock(Vs[hPo],$48304157,Hx[hPo],16)`: the 카지노 항법 doubles the
                // accumulated tickets and adds every 이세계 draw so far, and the native takes the
                // counter as given (the 16 is `usma`, the shop's replenish ceiling).
                state.h0aw_tickets = 2 * state.h0aw_tickets + state.isekai_rolls;
            }
        }
        "navi:PPo:2" => {
            state.navigation = Some("리스크헷지".to_owned());
            state.pv = 2;
            state.rare_reroll_charges += 2;
        }
        "navi:PPo:3" => {
            state.navigation = Some("환전소".to_owned());
            state.pv = 3;
            state.locked_shops.insert("h06D".to_owned());
            if state.kompu.is_none() {
                state.kompu = Some(0);
            }
        }
        "navi:CPo:1" => {
            state.navigation = Some("최대출력".to_owned());
            state.techs.insert("R037".to_owned());
            // `:5519-:5525`: raise the four casts to level 2, remove `A07T` (`:5523`), add `A095`
            // (`:5524`) and the mana potion `A0UY` (`:5525`). Before this the KC overlay was dead
            // state: nothing ever wrote it.
            for raw in crate::episode::CPO1_LEVEL_TWO {
                state.kc.levels.insert((*raw).to_owned(), 2);
            }
            for raw in crate::episode::CPO1_REMOVES {
                state.kc.removed.insert((*raw).to_owned());
                state.kc.levels.remove(*raw);
            }
            for raw in crate::episode::CPO1_ADDS {
                state.kc.levels.insert((*raw).to_owned(), 1);
                state.kc.added.insert((*raw).to_owned());
            }
        }
        "navi:CPo:2" => {
            state.navigation = Some("연금술".to_owned());
            state.techs.insert("R037".to_owned());
            // `:5538` `UnitAddAbility(KC[OPo],$41304a32)`: the A0J2 cast only exists once the branch is
            // taken, so the alchemy mask must not offer it before this point.
            state.kc.levels.insert("A0J2".to_owned(), 1);
            state.kc.added.insert("A0J2".to_owned());
        }
        "navi:CPo:3" => {
            state.navigation = Some("역발상".to_owned());
            // `:5550-:5554` removes the five expensive casts; the cheap set survives.
            for raw in crate::episode::CPO3_REMOVES {
                state.kc.removed.insert((*raw).to_owned());
                state.kc.levels.remove(*raw);
            }
            let unit = state.make_unit("h05X");
            state.army.add(unit).expect("CPo h05X");
            if state.unique_dig_stack < 10 {
                state.unique_dig_stack += 1;
            }
        }
        "navi:gPo:1" => {
            state.navigation = Some("계엄령".to_owned());
            state.vv = 1;
            let mut unit = state.make_unit("h0C8");
            unit.ability_levels.insert("A0II".to_owned(), 2);
            state.army.add(unit).expect("gPo h0C8");
        }
        "navi:gPo:2" => {
            state.navigation = Some("바운티헌터".to_owned());
            state.vv = 2;
            let unit = state.make_unit("h0C8");
            state.army.add(unit).expect("gPo h0C8");
        }
        "navi:gPo:3" => {
            state.navigation = Some("로얄로더".to_owned());
            state.vv = 3;
            let royal: BTreeSet<u32> = state
                .army
                .units
                .iter()
                .filter(|unit| top_tier_abilities(state, unit))
                .map(|unit| unit.uid)
                .collect();
            for unit in &mut state.army.units {
                if royal.contains(&unit.uid) {
                    unit.abilities.insert("A0IW".to_owned());
                    unit.abilities.insert("A0VQ".to_owned());
                }
            }
            let unit = state.make_unit("h0C8");
            state.army.add(unit).expect("gPo h0C8");
        }
        "navi:random" => {
            let ev = state.top_tier as i32;
            let roll = {
                let rng = &mut state.rng;
                match crate::nav::alo_roll(
                    |lo, hi| rng.randint(i64::from(lo), i64::from(hi)) as i32,
                    ev,
                ) {
                    Ok(roll) => roll,
                    Err(_) => return,
                }
            };
            navigate(state, &roll.action);
            if state.config.profile == "autonomous" {
                match mto(state, 1, 3) {
                    1 => grant_e0ix(state, 1),
                    2 => state.lumber += 1,
                    3 => {
                        let unit = state.make_unit("h010");
                        state.grant_army_unit(unit).expect("navi:random h010");
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn top_tier_abilities(state: &EpisodeState, unit: &Attacker) -> bool {
    (unit.has_ability("A07O") && is_hero_unit(state, &unit.raw))
        || ["A905", "A906", "A907", "A909"]
            .iter()
            .any(|ability| unit.has_ability(ability))
}

// ---------------------------------------------------------------------------
// open wisps / evolution
// ---------------------------------------------------------------------------
