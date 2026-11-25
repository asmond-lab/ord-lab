//! The in-round shop draws: the sell table (wisps and lumber), recycle, the rare shop, the
//! two fortune tickets, and the three single-item buys.

use super::*;

/// `env._mto`: compat draws `rng.randint`, autonomous draws the shared map OI.
pub(crate) fn mto(state: &mut EpisodeState, lo: i64, hi: i64) -> i64 {
    if state.config.profile == "autonomous" {
        let value = state.shared.mto(lo as i32, hi as i32);
        state.oi = state.shared.state();
        i64::from(value)
    } else {
        state.rng.randint(lo, hi)
    }
}

/// `episode._shared_mto`: one shared-OI step, then the map expression (lo is not reordered).
pub(crate) fn shared_mto(state: &mut EpisodeState, lo: i64, hi: i64) -> i64 {
    let oi = state.shared.step();
    state.oi = oi;
    let value = mto_from_oi(oi, lo as i32, hi as i32);
    i64::from(value)
}

/// `env._random_wisp`: one e0IX draw (held track keeps it in hand).
pub(crate) fn random_wisp(state: &mut EpisodeState) {
    if state.config.wisp_track == "held" {
        state.held_wisps += 1;
        return;
    }
    let raw = state.wisp_pick();
    let unit = state.make_unit(&raw);
    state.army.add(unit).expect("random wisp");
}

/// `env._grant_e0ix`: n e0IX units, held or in the pending batch.
pub(crate) fn grant_e0ix(state: &mut EpisodeState, count: i64) {
    if count <= 0 {
        return;
    }
    if state.config.wisp_track == "held" {
        state.held_wisps += count;
    } else {
        state.pending_wisps += count;
    }
}

pub(crate) const SELL_WISPS: [(&str, i64); 4] = [("rare", 2), ("special", 1), ("uncommon", 1), ("loot", 1)];
pub(crate) const SELL_WISP_CHANCE: [(&str, i64); 4] = [
    ("rare", 100),
    ("special", 100),
    ("uncommon", 50),
    ("loot", 37),
];
pub(crate) const SELL_LUMBER_CHANCE: [(&str, i64); 4] = [
    ("rare", 100),
    ("special", 35),
    ("uncommon", 20),
    ("loot", 40),
];

pub(crate) fn sell_table(table: &[(&str, i64)], tag: &str) -> i64 {
    table
        .iter()
        .find(|(name, _)| *name == tag)
        .map(|(_, value)| *value)
        .unwrap_or(0)
}

/// `env._sell`: one sale consumes the unit and pays its handler's rolls.
/// Map sites: registrations :83543-:83547; payouts :5319, :31023-:31024, :69317-:69321,
/// :52405-:52408.
pub(crate) fn sell(state: &mut EpisodeState, tag: &str, victim_uid: UnitId) {
    let Some(index) = state
        .army
        .units
        .iter()
        .position(|unit| unit.uid == victim_uid)
    else {
        return;
    };
    state.army.units.remove(index);
    *state.sold.entry(tag.to_owned()).or_insert(0) += 1;
    let wisps = sell_table(&SELL_WISPS, tag);
    let chance = sell_table(&SELL_WISP_CHANCE, tag);
    let lumber_chance = sell_table(&SELL_LUMBER_CHANCE, tag);
    if chance >= 100 || mto(state, 1, 100) <= chance {
        for _ in 0..wisps {
            random_wisp(state);
        }
        if lumber_chance >= 100 || mto(state, 1, 100) <= lumber_chance {
            state.lumber += 1;
            *state.sold_lumber.entry(tag.to_owned()).or_insert(0) += 1;
        }
    } else if tag == "uncommon" && mto(state, 1, 100) <= lumber_chance {
        state.lumber += 1;
        *state.sold_lumber.entry(tag.to_owned()).or_insert(0) += 1;
    }
}

/// `env._recycle`: every third sale pays a random wisp (+35% lumber). Map: G5o :13251,
/// lumber roll :13263.
pub(crate) fn recycle(state: &mut EpisodeState, victim: Option<UnitId>) {
    let uid = match victim {
        Some(uid) => Some(uid),
        None => state
            .army
            .units
            .iter()
            .find(|unit| is_common(&unit.raw))
            .map(|unit| unit.uid),
    };
    let Some(uid) = uid else {
        return;
    };
    let Some(index) = state.army.units.iter().position(|unit| unit.uid == uid) else {
        return;
    };
    state.army.units.remove(index);
    state.recycled += 1;
    if state.recycled % 3 == 0 {
        random_wisp(state);
        if mto(state, 1, 100) <= 35 {
            state.lumber += 1;
        }
    }
}

/// `env._buy_rare` (JnF): 99% pool nU (A0YE unless h05X), else kU. Map: :17597-:17603.
/// `war3map.w3u` `H0B0`: `ugol=5000, usma=1, usrg=3600, ureq=R01N` (once per game after Thriller Bark).
pub(crate) fn buy_rare(state: &mut EpisodeState) {
    if state.config.profile == "autonomous" {
        if state.rare_stock <= 0
            || !state.graduated
            || !state.mission_techs.contains("R01N")
            || state.gold < 5000
        {
            return;
        }
        state.rare_stock -= 1;
    }
    let map = state.map;
    // w3u H0B0 ugol=5000
    state.gold -= 5000;
    let n_u = mto(state, 1, 100) <= 99;
    let pool = map.pool(if n_u { "nU" } else { "kU" });
    let raw = state.rng.choice(&pool);
    let mut unit = state.make_unit(&raw);
    if n_u && raw != "h05X" {
        unit.abilities.insert("A0YE".to_owned());
    }
    state.grant_army_unit(unit).expect("rare shop unit");
}

/// `Vso` `:31721-:31760`: the `A0PE` (점 치기, `acdn=88.0`) fortune cast, registered
/// `Kdt(12,$41305045,u1)` `:82163` and carried ONLY by `H094` / `h08L`. Five sequential
/// independent `Mto(1,100)` rolls select a single payout (`e015`/`e019`/`e016`/`e017`/`yEt` 1x
/// random `e0IX`), followed by a `1/3` (`Mto(1,3)==2`) instant cooldown reset (`:31754-:31758`).
pub(crate) fn fortune(state: &mut EpisodeState) {
    if state.config.profile != "autonomous" {
        return;
    }
    let now = state.game_time;
    let Some(uid) = state
        .army
        .units
        .iter()
        .find(|unit| {
            unit.has_ability("A0PE")
                && !unit.removed.contains("A0PE")
                && state.fortune_ready_at.get(&unit.uid).copied().unwrap_or(0.0) <= now + 1e-9
        })
        .map(|unit| unit.uid)
    else {
        return;
    };
    if mto(state, 1, 100) <= 2 {
        state.held_e015 += 1;
    } else if mto(state, 1, 100) <= 3 {
        state.held_e019 += 1;
    } else if mto(state, 1, 100) <= 5 {
        state.held_e016 += 1;
    } else if mto(state, 1, 100) <= 12 {
        state.held_e017 += 1;
    } else if mto(state, 1, 100) <= 25 {
        random_wisp(state);
    }
    if mto(state, 1, 3) == 2 {
        state.fortune_ready_at.remove(&uid);
    } else {
        state.fortune_ready_at.insert(uid, now + 88.0);
    }
}
/// `env._buy_h06f` (Eoo). Map: :10753.
pub(crate) fn buy_h06f(state: &mut EpisodeState) {
    state.cheap = 0;
    state.cheap_t = 0.0;
    state.gold += (crate::episode::cheap_gamble(&mut state.rng) - 10) as i32;
}

/// `env._buy_h0al`: -1 stock, -15000 gold, +1 trait point. Map: VMt :80575, Kdt(13) :83084.
pub(crate) fn buy_h0al(state: &mut EpisodeState) {
    state.h0al_stock -= 1;
    // w3u h0AL ugol=15000
    state.gold -= 15_000;
    state.traits += 1;
}

/// `env._buy_h0aw` (compat body): 15% pool pick, else h06G. Map: OCF :22436-:22459.
pub(crate) fn buy_h0aw(state: &mut EpisodeState) {
    let map = state.map;
    state.h0aw_tickets -= 1;
    state.gold -= 3500;
    state.lumber -= 5;
    let raw = if state.rng.randint(1, 100) <= 15 {
        let pool = map.h0aw_pool.clone();
        pool[state.rng.randint(0, pool.len() as i64 - 1) as usize].clone()
    } else {
        "h06G".to_owned()
    };
    let unit = state.make_unit(&raw);
    state.grant_army_unit(unit).expect("h0aw unit");
}

/// `lcF` `:58903-:58929`: consume 1 held `e0IX`, increment `lumber_gathered` (`EJ[p]`, feeds `Q002`),
/// then `mto(1, 100) > 33` -> `+1` lumber, else `+75 * round` gold.
pub(crate) fn lumber_gamble(state: &mut EpisodeState) {
    if state.config.profile != "autonomous"
        || state.config.wisp_track != "held"
        || state.held_wisps < 1
    {
        return;
    }
    state.held_wisps -= 1;
    state.lumber_gathered += 1;
    if mto(state, 1, 100) > 33 {
        state.lumber += 1;
    } else {
        state.gold += 75 * state.round as i32;
    }
}
