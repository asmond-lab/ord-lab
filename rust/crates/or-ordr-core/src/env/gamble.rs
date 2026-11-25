//! The isekai gamble, the high-shop draw it feeds, and the miss table that decides what a
//! failed pull pays.

use super::*;

/// `env._open_e01A`. Map: ScF :83770-:83772; unit handlers BjF :7150, ikF :55269, dxF :49768.
pub(crate) fn open_e01a(state: &mut EpisodeState, rect: &str) {
    let raws: &[&str] = match rect {
        "mc" => &["h0BR"],
        "Gc" => &["h04S"],
        "rc" => &["h05X", "h060"],
        _ => return,
    };
    for raw in raws {
        let unit = state.make_unit(raw);
        state.army.add(unit).expect("e01A unit");
    }
}

/// `uyo` `:23214-:23246`, driven through the `A149` spellbook `Obo` `:23252-:23271`.
///
/// The wrapper kills the box on success (:23273) and pays 4 lumber (:23276); a refusal (`-1` at
/// :23228) leaves the box in place and pays nothing. Both outcomes are modelled: the box is removed
/// only when `berry::bundle_box_open` returns a claim.
pub(crate) fn open_bundle(state: &mut EpisodeState, cast: &str) {
    let Some(requested) = crate::berry::bundle_box_item(cast) else {
        return;
    };
    let Some(index) = state
        .army
        .units
        .iter()
        .position(|unit| unit.raw == crate::entity::H0BR_RAW)
    else {
        return;
    };
    // `hv[Ryo]`: the solo player is index 0, the same convention every other per-player counter
    // in this port uses (`state.hv` is `[u32; 4]`, one entry per active player).
    let Some(claim) =
        crate::berry::bundle_box_open(requested, &mut state.item_pool_unique, state.hv[0])
    else {
        // :23228 the pool no longer holds this entry: `-1`, no `hv` bump, no lumber, box stays.
        return;
    };
    state.hv[0] = claim.hv_after;
    state.lumber += claim.lumber as i32;
    state.item_flags.insert(requested.to_owned());
    apply_item_effect(state, requested);
    pay_archaeologist(state, 0);
    // :23273 the wrapper kills the box it opened. Only after the claim, so a refusal keeps it.
    state.army.units.remove(index);
}

/// `Nbo` `:21630-:21642`: `A0KA` consumes 1 `h0BR` and pays `Mto(15000, 30000)` gold
/// and `Mto(14, 20)` lumber.
pub(crate) fn bundle_gold(state: &mut EpisodeState) {
    if state.config.profile != "autonomous" {
        return;
    }
    let Some(index) = state
        .army
        .units
        .iter()
        .position(|unit| unit.raw == crate::entity::H0BR_RAW)
    else {
        return;
    };
    state.army.units.remove(index);
    state.gold += mto(state, 15_000, 30_000) as i32;
    state.lumber += mto(state, 14, 20) as i32;
}

/// `dvF` `:49677-:49751`: `A0K9` removes 3 `h06G` tokens and rolls `mto(1, 100)`:
/// `<= 80` -> `held_e016 += 1`, else `held_e019 += 1`.
pub(crate) fn combine_token(state: &mut EpisodeState) {
    if state.config.profile != "autonomous" {
        return;
    }
    let count = state.army.units.iter().filter(|u| u.raw == "h06G").count();
    if count < 3 {
        return;
    }
    let mut removed = 0;
    state.army.units.retain(|u| {
        if removed < 3 && u.raw == "h06G" {
            removed += 1;
            false
        } else {
            true
        }
    });
    if mto(state, 1, 100) <= 80 {
        state.held_e016 += 1;
    } else {
        state.held_e019 += 1;
    }
}

// ---------------------------------------------------------------------------
// wildcards
// ---------------------------------------------------------------------------

/// `wildcard_board.BOARD` (Hv board targets, USF :29747-:30089).
pub(crate) const WILDCARD_BOARD: [&str; 32] = [
    "h01K", "h00Q", "h00B", "h00P", "h00S", "h00R", "h00W", "h00T", "h00U", "h017", "h016", "h015",
    "h014", "h013", "h01F", "h012", "h011", "h00Z", "h00Y", "h00X", "h018", "h019", "h01C", "h00V",
    "h01A", "h01B", "h01D", "h01E", "h01H", "h01G", "h01J", "h01I",
];

pub(crate) fn is_special(state: &EpisodeState, raw: &str) -> bool {
    raw == "h01C" || raw == "h015" || state.map.unit_abilities(raw).iter().any(|a| a == "A0BA")
}

/// `isekai_draw` (wnF :75128-:75157); every draw is the shared map OI.
pub(crate) fn isekai_gamble(state: &mut EpisodeState) {
    let map = state.map;
    state.h0aw_tickets -= 1;
    state.gold -= 3500;
    state.lumber -= 5;
    state.isekai_rolls += 1;
    let pv = state.pv;
    let mut bx = state.isekai_bx;
    let knf = 15 + if pv == 2 { bx } else { 0 };
    if shared_mto(state, 1, 100) > knf {
        if pv == 2 {
            bx += 15;
        }
        state.isekai_bx = bx;
        if pv == 1 && shared_mto(state, 1, 2) == 1 {
            let index = shared_mto(state, 0, 41) as usize;
            let raw = map
                .oo
                .get(index)
                .cloned()
                .unwrap_or_else(|| "h06G".to_owned());
            let mut unit = state.make_unit(&raw);
            unit.abilities.insert("A0YE".to_owned());
            state.grant_army_unit(unit).expect("isekai casino unit");
        } else {
            let unit = state.make_unit("h06G");
            state.grant_army_unit(unit).expect("isekai consolation");
        }
    } else {
        state.isekai_bx = 0;
        let index = shared_mto(state, 0, 13) as usize;
        let raw = map
            .h0aw_pool
            .get(index)
            .cloned()
            .unwrap_or_else(|| "h06G".to_owned());
        state.isekai_successes += 1;
        let mut unit = state.make_unit(&raw);
        unit.abilities.insert("A0YZ".to_owned());
        state.grant_army_unit(unit).expect("isekai unit");
    }
}

/// `RCF` `:25858-:25895` via `Kdt(12,$4130595a,TWt)` `:83557` (`set TWt=function RCF` `:80715`):
/// the 이세계 리롤 (A0YZ) cast on the unit that carries the ability.
///
/// The body, in the map's order:
///
/// 1. `if pv[hCF]!=2 then set GCF=true` (:25869-:25871): the 행운의 토큰 cost is skipped only under
///    리스크헷지 (`PPo` :5599 `set pv[hPo]=2`).
/// 2. `GroupEnumUnitsOfPlayer(cO[JCF],Player(hCF),Filter(Zd))` + `Pbo` (:25873-:25875): the count
///    is the player's living `h06G` units (`ZCF` :34129-:34131 tests the raw and `life>.405`).
///    Zero tokens is the error branch: `필요 개수 : 1개`, `stop` (:25877-:25880).
/// 3. `tso(ebo(JCF))` + `D6F(JCF)` (:25881-:25882): one random token is killed (`tso` :5239 is
///    `ShowUnit(false)`+`KillUnit`).
/// 4. `ShowUnit(false)`+`KillUnit` the caster itself (:25884-:25886).
/// 5. `loop set JCF=Mto(0,13) exitwhen wv[JCF]!=PCF` (:25887-:25890): redraw the 이세계 pool until
///    the result differs from the caster's own raw, then `CreateUnit` it at the caster's point
///    with `holdposition` (:25891-:25893). The new unit does **not** get `A0YZ`, so a grant is one
///    reroll.
///
/// Cost and outcome are both `H0AW`-independent: the ability arrives on an 이세계 pool unit
/// (`wnF` success :75155) or on the 환전소 draw (`sco` :69848), which is the only reason this is
/// 이세계 content.
///
/// Returns `true` when the cast ran, `false` for each of the handler's three refusals.
pub(crate) fn isekai_reroll(state: &mut EpisodeState, uid: u32) -> bool {
    let Some(index) = state.army.units.iter().position(|unit| unit.uid == uid) else {
        return false;
    };
    if !state.army.units[index].has_ability("A0YZ") {
        return false;
    }
    // :25869-:25882 the token is required and consumed unless pv==2; `h06G` is the 행운의 토큰.
    let mut token = None;
    if state.pv != 2 {
        match state.army.units.iter().position(|unit| unit.raw == "h06G") {
            Some(index) => token = Some(index),
            None => return false,
        }
    }
    let source = state.army.units.remove(index);
    if let Some(remove) = token {
        let remove = if remove > index { remove - 1 } else { remove };
        state.army.units.remove(remove);
    }
    let pool = state.map.h0aw_pool.clone();
    let raw = loop {
        let index = shared_mto(state, 0, 13) as usize;
        let candidate = pool
            .get(index)
            .cloned()
            .unwrap_or_else(|| "h06G".to_owned());
        if candidate != source.raw {
            break candidate;
        }
    };
    let unit = state.make_unit(&raw);
    state.grant_army_unit(unit).expect("isekai reroll unit");
    true
}

// ---------------------------------------------------------------------------
// fusion tables
// ---------------------------------------------------------------------------

pub(crate) fn is_high(state: &EpisodeState, raw: &str) -> bool {
    let high: BTreeSet<&str> = ["R000", "R002", "R003", "R004"]
        .into_iter()
        .chain(
            ["R000", "R002", "R003", "R004"]
                .iter()
                .filter_map(|key| state.map.upgrades.cascades.get(*key))
                .flatten()
                .map(String::as_str),
        )
        .collect();
    state
        .map
        .upgrades
        .applies
        .get(raw)
        .is_some_and(|ids| ids.iter().any(|id| high.contains(id.as_str())))
}

pub(crate) fn high_miss(state: &EpisodeState, have: &mut BTreeMap<String, i64>) -> i64 {
    let mut best = 99i64;
    for (_, recipe) in &state.map.recipes {
        if !recipe.results.iter().any(|(raw, _)| is_high(state, raw)) {
            continue;
        }
        let (needed, _, _) = crate::fusion::needs(recipe, 0);
        let mut copy = have.clone();
        let mut missing = 0i64;
        for (raw, count) in &needed {
            missing += miss(state, raw, &mut copy, 4) * *count;
        }
        best = best.min(missing);
    }
    best
}

pub(crate) fn miss(state: &EpisodeState, raw: &str, have: &mut BTreeMap<String, i64>, depth: i64) -> i64 {
    if have.get(raw).copied().unwrap_or(0) > 0 {
        *have.get_mut(raw).unwrap() -= 1;
        return 0;
    }
    if depth == 0 {
        return 1;
    }
    let mut best = 1i64;
    for (_, recipe) in &state.map.recipes {
        if !recipe.results.iter().any(|(out, _)| out == raw) {
            continue;
        }
        let (needed, _, _) = crate::fusion::needs(recipe, 0);
        let mut copy = have.clone();
        let mut total = 0i64;
        for (ingredient, count) in &needed {
            total += miss(state, ingredient, &mut copy, depth - 1) * *count;
        }
        if total < best {
            best = total;
            *have = copy;
        }
    }
    best
}

/// `episode.choose_common`: mirrors `_miss` / `high_miss` / `choose_common` exactly, including
/// the UV order and the first-minimum tie-break of Python's `min(UV, key=score)`.
pub(crate) fn choose_common(state: &EpisodeState) -> String {
    let mut have: BTreeMap<String, i64> = BTreeMap::new();
    for unit in &state.army.units {
        *have.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    let mut best: Option<(i64, i64, String)> = None;
    for candidate in crate::episode::UV_RAWS {
        let mut copy = have.clone();
        *copy.entry(candidate.to_owned()).or_insert(0) += 1;
        let score = (
            high_miss(state, &mut copy),
            have.get(candidate).copied().unwrap_or(0),
        );
        if best.as_ref().is_none_or(|(miss, count, _)| {
            score.0 < *miss || (score.0 == *miss && score.1 < *count)
        }) {
            best = Some((score.0, score.1, (*candidate).to_owned()));
        }
    }
    best.map(|(_, _, raw)| raw)
        .unwrap_or_else(|| "h003".to_owned())
}
