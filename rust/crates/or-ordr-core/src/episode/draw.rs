//! The draw helpers the environment shares: wisp picks, the supply and gamble tables, the
//! armour and damage multipliers, and the shared `OI` roll.

use super::*;

// ---------------------------------------------------------------------------
// draw helpers shared with env
// ---------------------------------------------------------------------------

/// `episode.wisp_pick(rng, counts, picks)` — the compat path, `PyRandom`-backed.
pub fn wisp_pick(
    rng: &mut PyRandom,
    counts: &mut BTreeMap<String, i64>,
    picks: &mut i64,
    special: &str,
) -> String {
    const PO: [&str; 9] = [
        "h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006",
    ];
    if rng.randint(1, 10_000) <= 24 {
        return special.to_owned();
    }
    let pick = if (*picks + 1) % 2 == 0 {
        let first = rng.randint(0, 8) as usize;
        let mut second = rng.randint(0, 8) as usize;
        while second == first {
            second = rng.randint(0, 8) as usize;
        }
        let a = PO[first];
        let b = PO[second];
        if counts.get(a).copied().unwrap_or(0) <= counts.get(b).copied().unwrap_or(0) {
            a
        } else {
            b
        }
    } else {
        PO[rng.randint(0, 8) as usize]
    };
    *counts.entry(pick.to_owned()).or_insert(0) += 1;
    *picks += 1;
    pick.to_owned()
}

/// `Zyt` `:34977-:35006` on the shared `OI`: `episode.wisp_pick_mto`.
///
/// `Mto` (`:4111-:4119`) takes two bounds and no player argument, so every call steps the single
/// global `OI` stream. The draw sequence is drawn in exact map order: the `Mto(1,$2710)` special gate
/// first (always one draw, `:34977`), then the parity branch — odd `Oo+1` takes one `Mto(0,8)`
/// (`:35002`), even takes two (`:34981-:34982`) plus one per `Gyt==ryt` retry (`:34985`).
pub fn wisp_pick_shared(
    shared: &mut SharedOi,
    counts: &mut BTreeMap<String, i64>,
    picks: &mut i64,
    special: &str,
) -> String {
    const PO: [&str; 9] = [
        "h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006",
    ];
    if shared.mto(1, 10_000) <= 24 {
        return special.to_owned();
    }
    let pick = if (*picks + 1) % 2 == 0 {
        let first = shared.mto(0, 8) as usize;
        let mut second = shared.mto(0, 8) as usize;
        while second == first {
            second = shared.mto(0, 8) as usize;
        }
        let a = PO[first];
        let b = PO[second];
        if counts.get(a).copied().unwrap_or(0) <= counts.get(b).copied().unwrap_or(0) {
            a
        } else {
            b
        }
    } else {
        PO[shared.mto(0, 8) as usize]
    };
    *counts.entry(pick.to_owned()).or_insert(0) += 1;
    *picks += 1;
    pick.to_owned()
}

pub(crate) const EVOLUTION_TABLE: [&str; 13] = [
    "h00M", "h00A", "h00O", "h00C", "h00D", "h00I", "h00N", "h00E", "h00G", "h00J", "h00K", "h00L",
    "h00F",
];
/// `episode.UV`: the nine commons (also `episode.PO`).
pub const UV_RAWS: [&str; 9] = [
    "h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006",
];
pub(crate) const UV: [&str; 9] = [
    "h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006",
];
pub(crate) const TO: [&str; 13] = [
    "h00M", "h00A", "h00O", "h00C", "h00D", "h00I", "h00N", "h00E", "h00G", "h00J", "h00K", "h00L",
    "h00F",
];

/// `episode.supply_pick`.
pub fn supply_pick(rng: &mut PyRandom) -> String {
    if rng.randint(1, 1000) <= 10 {
        return "h060".to_owned();
    }
    if rng.randint(1, 100) <= 50 {
        return UV[(rng.randint(1, 9) - 1) as usize].to_owned();
    }
    TO[rng.randint(0, 12) as usize].to_owned()
}

/// `shop_h062.roll_h0ax`.
pub fn roll_h0ax(rng: &mut PyRandom) -> String {
    if rng.randint(1, 1000) <= 10 {
        return "h060".to_owned();
    }
    if rng.randint(1, 100) <= 50 {
        return UV[(rng.randint(1, 9) - 1) as usize].to_owned();
    }
    TO[rng.randint(0, 12) as usize].to_owned()
}

/// `episode.gamble_pick` (dnF / h06B).
pub fn gamble_pick(rng: &mut PyRandom, pools: &MapData) -> Option<String> {
    if rng.randint(1, 100) <= 15 {
        return None;
    }
    if rng.randint(1, 100) <= 2 {
        return Some("h060".to_owned());
    }
    if rng.randint(1, 100) <= 50 {
        return Some(UV[(rng.randint(1, 9) - 1) as usize].to_owned());
    }
    Some(rng.choice(&pools.pool("UU")))
}

/// `episode.high_gamble` (Loo / H0AZ).
pub fn high_gamble(rng: &mut PyRandom) -> i64 {
    if rng.randint(1, 100) > 30 {
        rng.randint(500, 4500)
    } else {
        rng.randint(300, 400)
    }
}

/// `episode.cheap_gamble` (Eoo / h06F).
pub fn cheap_gamble(rng: &mut PyRandom) -> i64 {
    if rng.randint(1, 100) > 25 {
        rng.randint(10, 50)
    } else {
        rng.randint(3, 5)
    }
}

/// `episode.armor_mult`.
pub fn armor_multiplier(armor: f64) -> f64 {
    if armor >= 0.0 {
        1.0 - (0.06 * armor) / (1.0 + 0.06 * armor)
    } else {
        2.0 - 0.94_f64.powf(-armor)
    }
}

/// `combat.damage_scale`.
pub fn damage_scale(a11s_level: i64) -> f64 {
    0.79 + 0.01 * a11s_level as f64
}

/// `FidelityConfig.trait_effect_track`: the two tracks the oracle accepts (`None` is a refusal).
pub fn parse_trait_track(name: &str) -> Option<TraitTrack> {
    match name {
        "verified" => Some(TraitTrack::Verified),
        "tooltip-experimental" => Some(TraitTrack::TooltipExperimental),
        _ => None,
    }
}

/// `combat.effective_a11s_level`.
pub fn effective_a11s_level(level: i64) -> i64 {
    level.clamp(0, 46)
}

/// `combat.rolled_factor`: one shared-OI step, `start + span * (oi / 0x7FFFFFFF)`.
pub fn rolled_factor(low: f64, high: f64, oi: &mut SharedOi) -> f64 {
    let start = if low < high { low } else { high };
    let mut span = high - low;
    if span < 0.0 {
        span = -span;
    }
    let step = oi.step();
    start + span * (f64::from(step) / f64::from(crate::rng::ROLL_MODULUS))
}
