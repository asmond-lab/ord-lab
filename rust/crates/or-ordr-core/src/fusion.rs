//! 조합 (combination) recipes parsed from `war3map-recovered.j`.
//!
//! This is a faithful port of `ordr/fusion.py`. The map writes one recipe as three JASS
//! `Save*` calls in a `dTt`-style init block:
//!
//! ```text
//! call SaveBoolean(ok,$<key>,1,true)
//! set Hj=$<key>
//! call SaveInteger(Ik,Hj,Bj,$<result>)   ...
//! call SaveInteger(Qk,Hj,Bj,<count>)
//! call SaveInteger(qj,Hj,dj,$<kind>)     ...
//! call SaveInteger(sk,Hj,dj,$?<value>)
//! call SaveInteger(fj,Hj,dj,<count>)     ...
//! ```
//!
//! The three regexes below are the whole format; every capture is a JASS literal, so the
//! parsers decode the same way the oracle does. Three details are load-bearing and each one
//! already cost a real bug in the Python:
//!
//! * `fj` accepts hex (`$1388`, `$2710`, `$7530`). A decimal-only capture silently drops the
//!   entire requirement row of 25 GOLD rows, making 15 recipes craftable for 0 gold
//!   (225,000 gold restored by [`jass_int`]).
//! * [`usable`] is a *kind* filter, not a money check: it stays 234 recipes before and after
//!   the hex fix, so the gold totals in the tests are the only thing pinning the trap.
//! * [`needs`] charges `IFCT` as lumber `n + lumber_inflation` (the map's `WNo :32092` spends
//!   `wj + Lv[p]` at `:32096` `(xNo+Lv[NNo])`, and `Lv` grows by `Pv = 5` per application at
//!   `:57282` `set Pv[Aoo]=5`), while `GOLD` is gold-only and
//!   `WOOD` is wood-only.
//!
//! `PICK` is accepted by the kind filter, but its own check is not free: `Zxo` :34938-:34948 fails
//! unless the spell target carries `A800` (`:34942` `if GetUnitAbilityLevel(gxo,Xxo)==0 then`). That
//! is a conditional check, not a pass check, so it lives in [`CONDITIONAL_CHECKS`] and
//! [`cast_checks_ok`] evaluates it; the simulator's `fuse:<ability>` token carries no target yet,
//! which is why the env still cannot run the check. `RDUN` has no `tk` filter at all: its 14 rows
//! pass for free and spend nothing (`TriggerEvaluate(null)` in `lBo`), and its keys are not
//! abilities, so the kind filter excludes the 14 RDUN recipes from the simulator's recipe space.
//!
//! [`usable_gated`] keeps `SKPT`/`RMAX`/`ITEM` recipes out of [`usable`]. [`is_gated_recipe`] and
//! [`gated_castable`] are the port of the oracle's gated path (`episode.gated_recipes()` and
//! `env._gated_ok`, `oracle/frozen_sources/ordr/env.py` lines 978-1000): they make those recipes
//! reachable without widening the default [`usable`] list, so the compat goldens do not move.
//!
//! [`recipe_cast_times`] reads the `acas` cast time (`acas@1`) from `war3map.w3a`. On this map 146 of
//! the 267 recipe abilities declare 0.06 s, 4 declare 10.0 s, and the other 117 declare none (0.0).

use std::collections::{BTreeMap, BTreeSet};

use serde::ser::SerializeSeq;
use serde::{Serialize, Serializer};
use thiserror::Error;

use crate::objects::{parse_w3a, ObjectError, ObjectTable};
use crate::unpack::{h, jass_int, HexError, JassIntError};

/// Requirement kinds the simulator consumes (see `needs`).
pub const MODELED: &[&str] = &["UNIT", "GOLD", "WOOD", "CHCT", "IFCT"];
/// Requirement kinds that only render on the 조합 board.
pub const DISPLAY_ONLY: &[&str] = &["UPUN"];
/// Check-only kinds the kind filter accepts without a spend: `KING` (`vxo` :74416) and `UBAN`
/// (`Wxo` :32690) are real map checks whose truth value is read from the env's mode state.
pub const PASS_CHECKS: &[&str] = &["KING", "UBAN"];
/// Check-only kinds the kind filter accepts but whose value is not constant: `PICK` needs the cast's
/// target to carry [`PICK_TARGET_ABILITY`] (`Zxo` :34938-:34948).
pub const CONDITIONAL_CHECKS: &[&str] = &["PICK"];
/// Ability a `PICK` target must carry (`Zxo` :34942 `if GetUnitAbilityLevel(gxo,Xxo)==0 then`).
pub const PICK_TARGET_ABILITY: &str = "A800";
/// Fusions capped at 1 per player under `autonomous` (`iGt :54883`, `q8o :65311`, `R7o :25803`).
pub const FUSED_ONCE_ABILITIES: [&str; 3] = ["IM05", "ET04", "A10V"];
/// `CHCT` recipes whose carrier ability requires `areq = R00G` (R15+) (`war3map.w3a`).
pub const CHCT_R00G_ABILITIES: [&str; 4] = ["A0K2", "A0K3", "A0K4", "A0K6"];
/// Player-state kinds reachable only through a round/trait-aware gate.
pub const GATED: &[&str] = &["SKPT", "RMAX", "ITEM"];
/// Kinds that only feed the recipe board and have no handler at all.
pub const BOARD_ONLY: &[&str] = &["SPEC", "GREN"];

/// Lumber inflation step `Pv[p]` (`:57282` `set Pv[Aoo]=5`): `WNo :32097` adds it after every
/// IFCT application (`:32097` `set Lv[NNo]=Lv[NNo]+Pv[NNo]`).
pub const IFCT_LV_STEP: i64 = 5;

/// One requirement row: `<kind, value, count>`.
///
/// Serialises as the golden fixture's three-element array `[kind, value, count]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Req {
    /// Requirement kind (a four-character hex tag decoded as latin-1, e.g. `GOLD`).
    pub kind: String,
    /// Decoded rawcode for `UNIT`/`UPUN` (8 hex digits), otherwise the literal source token.
    pub value: String,
    /// `fj` count, decoded by [`jass_int`].
    pub count: i64,
    /// `true` when the `fj` literal was written `$`-prefixed hex (25 GOLD rows on this map).
    /// Not part of the wire shape, it only lets the CLI pin the regression.
    pub hex_literal: bool,
}

impl Serialize for Req {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(3))?;
        seq.serialize_element(&self.kind)?;
        seq.serialize_element(&self.value)?;
        seq.serialize_element(&self.count)?;
        seq.end()
    }
}

/// One recipe: its produced units/abilities and the requirements that gate it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Recipe {
    /// `(result rawcode, count)` pairs in script order.
    pub results: Vec<(String, i64)>,
    /// Requirement rows in script order.
    pub req: Vec<Req>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FusionError {
    #[error("recipe rawcode {0:?} is not valid hexadecimal")]
    Rawcode(#[from] HexError),
    #[error("recipe count literal is not a JASS integer")]
    Count(#[from] JassIntError),
}

/// `true` when `kind` is consumed by the simulator.
pub fn is_modeled(kind: &str) -> bool {
    MODELED.contains(&kind)
}

/// Python's `usable(recipe)`.
///
/// Every requirement kind must be modelled, display-only, or a pass-check, and the recipe must
/// produce something. This is a structural filter: it does not look at gold, wood, charges or
/// player state.
pub fn usable(recipe: &Recipe) -> bool {
    !recipe.results.is_empty()
        && recipe.req.iter().all(|row| {
            is_modeled(&row.kind)
                || DISPLAY_ONLY.contains(&row.kind.as_str())
                || is_check(&row.kind)
        })
}

/// The kind filter's check set: the constant checks plus the conditional ones. Keeping the
/// conditional kind here is what holds `usable()` at 234 recipes; it does not claim the check is
/// always true.
fn is_check(kind: &str) -> bool {
    PASS_CHECKS.contains(&kind) || CONDITIONAL_CHECKS.contains(&kind)
}

fn is_gated(kind: &str) -> bool {
    GATED.contains(&kind)
}

/// Python's `usable_gated(recipe)`: only `SKPT`/`RMAX`/`ITEM` keep it out of [`usable`].
pub fn usable_gated(recipe: &Recipe) -> bool {
    let kinds: Vec<&str> = recipe.req.iter().map(|row| row.kind.as_str()).collect();
    let allowed = |kind: &str| {
        is_modeled(kind) || DISPLAY_ONLY.contains(&kind) || is_check(kind) || is_gated(kind)
    };
    !recipe.results.is_empty()
        && kinds.iter().all(|kind| allowed(kind))
        && kinds.iter().any(|kind| is_gated(kind))
}

/// `PICK`'s own check: does the candidate target carry [`PICK_TARGET_ABILITY`]?
///
/// `Zxo` :34938-:34948 runs on the recipe cast with `GetSpellTargetUnit()`; `:34942` rejects when
/// the target's level of the recipe ability is zero, i.e. the target must itself be an `A800`
/// carrier (the fourteen RDUN results).
pub fn pick_target_ok(target_has_pick_ability: bool) -> bool {
    target_has_pick_ability
}

/// `true` when the recipe carries a `PICK` requirement row.
pub fn requires_pick(recipe: &Recipe) -> bool {
    recipe.req.iter().any(|row| row.kind == "PICK")
}

/// `true` when `ability` is capped at one fusion per player (`iGt :54883`, `q8o :65311`, `R7o :25803`).
pub fn is_fused_once_capped(ability: &str) -> bool {
    FUSED_ONCE_ABILITIES.contains(&ability)
}

/// `true` when `ability` is a `CHCT` fusion whose carrier ability has `areq = R00G` (R15+).
pub fn requires_r00g_gate(ability: &str) -> bool {
    CHCT_R00G_ABILITIES.contains(&ability)
}

/// Effective count of `raw` for `ability`, accounting for `ET02` (`KNo :18314-18318`) where
/// `H099` and `H0B2` alias `H08T` under `autonomous`.
pub fn et02_have_count(
    ability: &str,
    raw: &str,
    have: &BTreeMap<String, i64>,
    autonomous: bool,
) -> i64 {
    if autonomous && ability == "ET02" && raw == "H08T" {
        have.get("H08T").copied().unwrap_or(0)
            + have.get("H099").copied().unwrap_or(0)
            + have.get("H0B2").copied().unwrap_or(0)
    } else {
        have.get(raw).copied().unwrap_or(0)
    }
}

/// The checks a cast must pass that this module can decide.
///
/// `KING`/`UBAN` remain the env's mode-state checks ([`PASS_CHECKS`]); `PICK` is false unless the
/// target carries `A800`. A recipe without a `PICK` row is unaffected by the target.
pub fn cast_checks_ok(recipe: &Recipe, target_has_pick_ability: bool) -> bool {
    !requires_pick(recipe) || pick_target_ok(target_has_pick_ability)
}

/// Player state the oracle's gated path reads (`env._gated_ok`,
/// `oracle/frozen_sources/ordr/env.py` lines 978-1000): resources, the CHCT counter, 특성포인트
/// FOOD_USED, the round, the IFCT inflation, the autonomous profile, the held 조합 아이템 flags,
/// `Nv` and the KING block.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GateState<'a> {
    pub gold: i64,
    pub lumber: i64,
    /// `res[chct]` charges (`Cxo` :8803).
    pub charges: i64,
    /// 특성포인트 FOOD_USED (`yxo` :78728), spent by `SNo` :27490.
    pub traits: i64,
    /// Current round (`Txo` :29168 `if Dk>Mxo then`).
    pub round: i64,
    /// Per-player IFCT inflation `Lv[p]` (`:57282` `set Pv[Aoo]=5`).
    pub lumber_inflation: i64,
    /// The oracle gates `ITEM` only on the autonomous profile.
    pub autonomous: bool,
    /// `vN` held 조합 아이템 flags (`rxo` :69224-:69236); `None` means none held.
    pub item_flags: Option<&'a BTreeSet<String>>,
    /// `Nv[p]` (`Teo` :28756 `if Nv[GetPlayerId(ceo)]==0 then`).
    pub nv: i64,
    /// The mode's KING block (`vxo` :74416), true when `vv==1` or `vv>0` with a top-tier unit:
    /// a gated recipe that carries a `KING` row is refused while this holds.
    pub king_blocked: bool,
}

/// `episode.gated_recipes()`'s filter: a gated recipe that can actually craft, i.e. at least one
/// UNIT row and every result present in the unit table. Kept separate from [`usable`] so the default
/// env recipe list is unchanged.
pub fn is_gated_recipe(recipe: &Recipe, unit_exists: impl Fn(&str) -> bool) -> bool {
    if !usable_gated(recipe) {
        return false;
    }
    let (units, _gold, _wood) = needs(recipe, 0);
    !units.is_empty() && recipe.results.iter().all(|(raw, _)| unit_exists(raw))
}

/// `env._gated_ok`: every gate the oracle applies to one gated recipe (resources, CHCT, UNIT rows,
/// `SKPT`, `RMAX`, KING, `ITEM` flags and `Nv`). Returns the recipe when it is castable now.
pub fn gated_castable<'a>(
    gated: &'a [(String, Recipe)],
    ability: &str,
    state: &GateState<'_>,
    have: &BTreeMap<String, i64>,
) -> Option<&'a Recipe> {
    let recipe = gated
        .iter()
        .find(|(id, _)| id == ability)
        .map(|(_, recipe)| recipe)?;
    if !usable_gated(recipe) {
        return None;
    }
    let (needed, gold, wood) = needs(recipe, state.lumber_inflation);
    if gold > state.gold || wood > state.lumber || state.charges < charge_need(recipe) {
        return None;
    }
    if needed
        .iter()
        .any(|(raw, count)| et02_have_count(ability, raw, have, state.autonomous) < *count)
    {
        return None;
    }
    let skpt = skpt_need(recipe);
    if skpt != 0 && state.traits < skpt {
        return None;
    }
    if rmax_round(recipe).is_some_and(|rmax| state.round > rmax) {
        return None;
    }
    if state.king_blocked && recipe.req.iter().any(|row| row.kind == "KING") {
        return None;
    }
    let items = crate::item_flags::item_need(recipe);
    if !items.is_empty() {
        let none = BTreeSet::new();
        let flags = state.item_flags.unwrap_or(&none);
        if !state.autonomous || !crate::item_flags::check(flags, &items) {
            return None;
        }
    }
    if !crate::item_flags::nv_gate_ok(ability, state.nv) {
        return None;
    }
    Some(recipe)
}

/// `env._available_gated`: every gated recipe whose gate passes, in `gated` order.
pub fn available_gated(
    gated: &[(String, Recipe)],
    state: &GateState<'_>,
    have: &BTreeMap<String, i64>,
) -> Vec<String> {
    gated
        .iter()
        .filter(|(ability, _)| gated_castable(gated, ability, state, have).is_some())
        .map(|(ability, _)| ability.clone())
        .collect()
}

/// 특성포인트 (FOOD_USED) one application needs and spends :
/// `:78728` `set bxo=bxo-GetPlayerState(Kxo,PLAYER_STATE_RESOURCE_FOOD_USED)` needs it, and
/// `:27490` `GetPlayerState(nNo,PLAYER_STATE_RESOURCE_FOOD_USED)-CNo` spends it.
pub fn skpt_need(recipe: &Recipe) -> i64 {
    sum_kind(recipe, "SKPT")
}

/// Last round at which the recipe may run (`Txo :29168 if Dk>Mxo`), or `None`.
pub fn rmax_round(recipe: &Recipe) -> Option<i64> {
    recipe
        .req
        .iter()
        .filter(|row| row.kind == "RMAX")
        .map(|row| row.count)
        .min()
}

/// CHCT charges one application spends :
/// `:8798` `function Cxo takes nothing returns nothing` checks the charge, and
/// `:62878` `set Kp[tNo]=Kp[tNo]-fxo` spends it.
pub fn charge_need(recipe: &Recipe) -> i64 {
    sum_kind(recipe, "CHCT")
}

/// Number of IFCT requirement rows; each runs `cxo`/`WNo` once per application.
pub fn ifct_rows(recipe: &Recipe) -> i64 {
    recipe.req.iter().filter(|row| row.kind == "IFCT").count() as i64
}

fn sum_kind(recipe: &Recipe, kind: &str) -> i64 {
    recipe
        .req
        .iter()
        .filter(|row| row.kind == kind)
        .map(|row| row.count)
        .sum()
}

/// Units, gold and wood one application consumes.
///
/// `IFCT` is lumber-only and costs `count + lumber_inflation` (the map's own inflation counter);
/// `GOLD` adds gold only, `WOOD` adds wood only.
pub fn needs(recipe: &Recipe, lumber_inflation: i64) -> (BTreeMap<String, i64>, i64, i64) {
    let mut units: BTreeMap<String, i64> = BTreeMap::new();
    let mut gold = 0i64;
    let mut wood = 0i64;
    for row in &recipe.req {
        match row.kind.as_str() {
            "UNIT" => *units.entry(row.value.clone()).or_insert(0) += row.count,
            "GOLD" => gold += row.count,
            "WOOD" => wood += row.count,
            "IFCT" => wood += row.count + lumber_inflation,
            _ => {}
        }
    }
    (units, gold, wood)
}

/// [`needs`] as a predicate: `(every UNIT row is covered by `have`, gold, wood)`.
///
/// The mask asks this for every recipe on every build, and `needs` answers it by building a
/// `BTreeMap` of rawcodes - 232 recipes, one heap block and one `String` clone each, three times a
/// decision step (observe, legal list, and `executable`'s own mask). The rows are the same and so
/// is the arithmetic: `GOLD`/`WOOD`/`IFCT` add to the same two counters, and a rawcode required by
/// more than one `UNIT` row is summed before it is compared, exactly as the map's own `entry(..)
/// .or_insert(0) += count` collapses it.
pub fn requirements_met(
    recipe: &Recipe,
    lumber_inflation: i64,
    have: &BTreeMap<String, i64>,
) -> (bool, i64, i64) {
    let mut gold = 0i64;
    let mut wood = 0i64;
    for row in &recipe.req {
        match row.kind.as_str() {
            "GOLD" => gold += row.count,
            "WOOD" => wood += row.count,
            "IFCT" => wood += row.count + lumber_inflation,
            _ => {}
        }
    }
    let mut units_ok = true;
    for (index, row) in recipe.req.iter().enumerate() {
        if row.kind != "UNIT" {
            continue;
        }
        // The first row carrying a rawcode answers for all of its rows; later ones are duplicates.
        if recipe.req[..index]
            .iter()
            .any(|earlier| earlier.kind == "UNIT" && earlier.value == row.value)
        {
            continue;
        }
        let needed: i64 = recipe.req[index..]
            .iter()
            .filter(|later| later.kind == "UNIT" && later.value == row.value)
            .map(|later| later.count)
            .sum();
        if have.get(&row.value).copied().unwrap_or(0) < needed {
            units_ok = false;
            break;
        }
    }
    (units_ok, gold, wood)
}

/// Ability id -> CHCT charges one application spends (only recipes that carry a CHCT row).
pub fn recipe_charges(recipes: &BTreeMap<String, Recipe>) -> BTreeMap<String, i64> {
    recipes
        .iter()
        .filter(|(_, recipe)| charge_need(recipe) != 0)
        .map(|(ability, recipe)| (ability.clone(), charge_need(recipe)))
        .collect()
}

/// CHCT charges `ability` costs; `0` for every recipe without a CHCT requirement.
pub fn charge_cost(recipes: &BTreeMap<String, Recipe>, ability: &str) -> i64 {
    recipes.get(ability).map_or(0, charge_need)
}

/// `acas` cast time at ability level 1: the `war3map.w3a` field `acas@1`, widened from the stored
/// `f32`. `0.0` when the ability declares no cast time (the map's default).
pub fn cast_time(abilities: &ObjectTable, ability: &str) -> f64 {
    f64::from(abilities.real_field(ability, "acas@1").unwrap_or(0.0))
}

/// Cast time of every recipe ability, keyed by ability id.
pub fn recipe_cast_times(
    abilities: &ObjectTable,
    recipes: &BTreeMap<String, Recipe>,
) -> BTreeMap<String, f64> {
    recipes
        .keys()
        .map(|ability| (ability.clone(), cast_time(abilities, ability)))
        .collect()
}

/// [`recipe_cast_times`] straight from `war3map.w3a` bytes.
pub fn parse_recipe_cast_times(
    w3a: &[u8],
    recipes: &BTreeMap<String, Recipe>,
) -> Result<BTreeMap<String, f64>, ObjectError> {
    let abilities = parse_w3a(w3a)?;
    Ok(recipe_cast_times(&abilities, recipes))
}
/// Parse every recipe in the recovered script, keyed by its ability id.
///
/// Matches `ordr/fusion.py`'s three regexes byte for byte, including the lazy body and its
/// lookahead, the hex-capable `fj` capture, and the `UNIT`/`UPUN` rawcode decode.
pub fn parse_recipes(text: &str) -> Result<BTreeMap<String, Recipe>, FusionError> {
    let mut out = BTreeMap::new();
    let mut pos = 0usize;
    while let Some(rel) = text[pos..].find("call SaveBoolean(ok,$") {
        let start = pos + rel;
        let Some((key_hex, body_start)) = match_recipe_head(text, start) else {
            pos = start + 1;
            continue;
        };
        let Some(body_end) = recipe_body_end(text, body_start) else {
            // No delimiter follows, so this candidate and every later one fail the lookahead.
            break;
        };
        let body = &text[body_start..body_end];
        let mut results = Vec::new();
        find_all_results(body, &mut results)?;
        let mut req = Vec::new();
        find_all_requirements(body, &mut req)?;
        out.insert(h(key_hex)?, Recipe { results, req });
        pos = body_end;
    }
    Ok(out)
}

/// One `call SaveBoolean(ok,$<key>,1,true)\nset Hj=$<key>\n` head.
fn match_recipe_head(text: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    let mut i = start + "call SaveBoolean(ok,$".len();
    let key_start = i;
    if !take_word8(bytes, &mut i) {
        return None;
    }
    let key = &text[key_start..i];
    if !text[i..].starts_with(",1,true)\nset Hj=$") {
        return None;
    }
    i += ",1,true)\nset Hj=$".len();
    if !take_word8(bytes, &mut i) || !text[i..].starts_with('\n') {
        return None;
    }
    Some((key, i + 1))
}

/// Body end: the lookahead `(?=call SaveBoolean(ok,|\nendfunction)` keeps the delimiter.
fn recipe_body_end(text: &str, body_start: usize) -> Option<usize> {
    let rest = &text[body_start..];
    match (
        rest.find("call SaveBoolean(ok,"),
        rest.find("\nendfunction"),
    ) {
        (Some(a), Some(b)) => Some(body_start + a.min(b)),
        (Some(a), None) => Some(body_start + a),
        (None, Some(b)) => Some(body_start + b),
        (None, None) => None,
    }
}

/// `SaveInteger(Ik,Hj,Bj,$(\w{8}))\ncall SaveInteger(Qk,Hj,Bj,(\d+))`
fn find_all_results(body: &str, out: &mut Vec<(String, i64)>) -> Result<(), FusionError> {
    const HEAD: &str = "SaveInteger(Ik,Hj,Bj,$";
    const MID: &str = ")\ncall SaveInteger(Qk,Hj,Bj,";
    let bytes = body.as_bytes();
    let mut pos = 0usize;
    while let Some(rel) = body[pos..].find(HEAD) {
        let start = pos + rel;
        let mut i = start + HEAD.len();
        let raw_start = i;
        if !take_word8(bytes, &mut i) {
            pos = start + 1;
            continue;
        }
        let raw = &body[raw_start..i];
        if !body[i..].starts_with(MID) {
            pos = start + 1;
            continue;
        }
        i += MID.len();
        let digits_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == digits_start || !body[i..].starts_with(')') {
            pos = start + 1;
            continue;
        }
        // `(\d+)` is a bare decimal literal, which is exactly `jass_int`'s non-`$` branch.
        out.push((h(raw)?, jass_int(&body[digits_start..i])?));
        pos = i + 1;
    }
    Ok(())
}

/// `SaveInteger(qj,Hj,dj,$(\w{8}))\ncall SaveInteger(sk,Hj,dj,\$?(\w+))\ncall
/// SaveInteger(fj,Hj,dj,(\$?[0-9a-fA-F]+))`
fn find_all_requirements(body: &str, out: &mut Vec<Req>) -> Result<(), FusionError> {
    const HEAD: &str = "SaveInteger(qj,Hj,dj,$";
    const MID: &str = ")\ncall SaveInteger(sk,Hj,dj,";
    const TAIL: &str = ")\ncall SaveInteger(fj,Hj,dj,";
    let bytes = body.as_bytes();
    let mut pos = 0usize;
    while let Some(rel) = body[pos..].find(HEAD) {
        let start = pos + rel;
        let mut i = start + HEAD.len();
        let kind_start = i;
        if !take_word8(bytes, &mut i) {
            pos = start + 1;
            continue;
        }
        let kind_hex = &body[kind_start..i];
        if !body[i..].starts_with(MID) {
            pos = start + 1;
            continue;
        }
        i += MID.len();
        if bytes.get(i) == Some(&b'$') {
            i += 1;
        }
        let value_start = i;
        while i < bytes.len() && is_word(bytes[i]) {
            i += 1;
        }
        if i == value_start || !body[i..].starts_with(TAIL) {
            pos = start + 1;
            continue;
        }
        let value = &body[value_start..i];
        i += TAIL.len();
        let literal_start = i;
        if bytes.get(i) == Some(&b'$') {
            i += 1;
        }
        let digits_start = i;
        while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
            i += 1;
        }
        if i == digits_start || !body[i..].starts_with(')') {
            pos = start + 1;
            continue;
        }
        // The capture is `\$?[0-9a-fA-F]+`; the optional `$` is part of it.
        let count_literal = &body[literal_start..i];
        let kind = h(kind_hex)?;
        let decoded = if (kind == "UNIT" || kind == "UPUN") && value.len() == 8 {
            h(value)?
        } else {
            value.to_owned()
        };
        out.push(Req {
            kind,
            value: decoded,
            count: jass_int(count_literal)?,
            hex_literal: count_literal.starts_with('$'),
        });
        pos = i + 1;
    }
    Ok(())
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn take_word8(bytes: &[u8], index: &mut usize) -> bool {
    let end = *index + 8;
    if end > bytes.len() || !bytes[*index..end].iter().all(|&byte| is_word(byte)) {
        return false;
    }
    *index = end;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One recipe block in the map's own shape.
    fn block(key: &str, rows: &[(&str, &str, &str)], results: &[(&str, &str)]) -> String {
        let mut text = format!("call SaveBoolean(ok,${key},1,true)\nset Hj=${key}\n");
        for (raw, count) in results {
            text.push_str(&format!(
                "call SaveInteger(Ik,Hj,Bj,${raw})\ncall SaveInteger(Qk,Hj,Bj,{count})\n"
            ));
        }
        for (kind, value, count) in rows {
            text.push_str(&format!(
                "call SaveInteger(qj,Hj,dj,${kind})\ncall SaveInteger(sk,Hj,dj,${value})\ncall SaveInteger(fj,Hj,dj,{count})\n"
            ));
        }
        text.push_str("endfunction\n");
        text
    }

    #[test]
    fn parses_a_body_and_decodes_unit_rawcodes() {
        let text = block(
            "41303035",
            &[("554e4954", "6830324b", "1"), ("574f4f44", "574f4f44", "3")],
            &[("68303353", "1")],
        );
        let recipes = parse_recipes(&text).expect("valid script");
        assert_eq!(recipes.len(), 1);
        let recipe = &recipes["A005"];
        assert_eq!(recipe.results, vec![("h03S".to_owned(), 1)]);
        assert_eq!(
            recipe.req,
            vec![
                Req {
                    kind: "UNIT".into(),
                    value: "h02K".into(),
                    count: 1,
                    hex_literal: false,
                },
                Req {
                    kind: "WOOD".into(),
                    // WOOD keeps the literal hex token, it is not a rawcode.
                    value: "574f4f44".into(),
                    count: 3,
                    hex_literal: false,
                },
            ]
        );
    }

    #[test]
    fn hex_fj_is_decoded_as_hex_not_skipped() {
        // The regression that made 15 recipes free: a decimal-only capture loses these rows.
        let text = block(
            "41303043",
            &[("474f4c44", "474f4c44", "$1388")],
            &[("6830334d", "1")],
        );
        let recipes = parse_recipes(&text).expect("valid script");
        let recipe = &recipes["A00C"];
        assert_eq!(recipe.req.len(), 1, "the $hex row must not disappear");
        assert_eq!(recipe.req[0].count, 5000);
        assert!(recipe.req[0].hex_literal);
        let (_, gold, wood) = needs(recipe, 0);
        assert_eq!((gold, wood), (5000, 0));
        // A bare decimal literal stays decimal even though `1388` is valid hex.
        let text = block(
            "41303044",
            &[("474f4c44", "474f4c44", "1388")],
            &[("6830334d", "1")],
        );
        let recipes = parse_recipes(&text).expect("valid script");
        assert_eq!(recipes["A00D"].req[0].count, 1388);
    }

    #[test]
    fn usable_is_a_kind_filter() {
        let modeled = Recipe {
            results: vec![("h".into(), 1)],
            req: vec![Req {
                kind: "GOLD".into(),
                value: "GOLD".into(),
                count: 5000,
                hex_literal: true,
            }],
        };
        assert!(usable(&modeled));
        let rmax = Recipe {
            req: vec![Req {
                kind: "RMAX".into(),
                value: "RMAX".into(),
                count: 5,
                hex_literal: false,
            }],
            ..modeled.clone()
        };
        assert!(!usable(&rmax));
        assert!(usable_gated(&rmax));
        assert!(!usable_gated(&modeled));
        // RDUN has no handler at all in the map, so it is never a pass-check.
        let rdun = Recipe {
            req: vec![Req {
                kind: "RDUN".into(),
                value: "RDUN".into(),
                count: 1,
                hex_literal: false,
            }],
            ..modeled
        };
        assert!(!usable(&rdun));
        assert!(!usable_gated(&rdun));
        assert!(recipe_charges(&BTreeMap::new()).is_empty());
        assert_eq!(charge_cost(&BTreeMap::new(), "A005"), 0);
    }

    #[test]
    fn ifct_is_lumber_only_and_inflates() {
        let recipe = Recipe {
            results: vec![("h".into(), 1)],
            req: vec![
                Req {
                    kind: "IFCT".into(),
                    value: "IFCT".into(),
                    count: 10,
                    hex_literal: false,
                },
                Req {
                    kind: "GOLD".into(),
                    value: "GOLD".into(),
                    count: 7,
                    hex_literal: false,
                },
                Req {
                    kind: "WOOD".into(),
                    value: "WOOD".into(),
                    count: 2,
                    hex_literal: false,
                },
            ],
        };
        let (units, gold, wood) = needs(&recipe, 0);
        assert!(units.is_empty());
        assert_eq!((gold, wood), (7, 12));
        let (_, gold, wood) = needs(&recipe, 15);
        assert_eq!((gold, wood), (7, 27));
        assert_eq!(ifct_rows(&recipe), 1);
        assert_eq!(rmax_round(&recipe), None);
    }

    #[test]
    fn a_trailing_recipe_without_a_body_delimiter_does_not_parse() {
        // The oracle's lookahead is mandatory: no `SaveBoolean`/`endfunction` means no match.
        let text = "call SaveBoolean(ok,$41303035,1,true)\nset Hj=$41303035\n";
        assert!(parse_recipes(text).expect("no hex error").is_empty());
    }

    fn req(kind: &str, value: &str, count: i64) -> Req {
        Req {
            kind: kind.to_owned(),
            value: value.to_owned(),
            count,
            hex_literal: false,
        }
    }

    #[test]
    fn pick_is_conditional_not_a_pass_check() {
        let pick = Recipe {
            results: vec![("h06T".to_owned(), 1)],
            req: vec![req("PICK", "41383030", 1)],
        };
        // The kind filter still keeps the recipe: that is what holds `usable()` at 234.
        assert!(usable(&pick));
        assert!(CONDITIONAL_CHECKS.contains(&"PICK"));
        assert!(!PASS_CHECKS.contains(&"PICK"), "PICK is not unconditional");
        assert!(requires_pick(&pick));
        assert!(!pick_target_ok(false));
        assert!(pick_target_ok(true));
        assert!(!cast_checks_ok(&pick, false));
        assert!(cast_checks_ok(&pick, true));
        let plain = Recipe {
            results: pick.results.clone(),
            req: vec![req("GOLD", "GOLD", 5000)],
        };
        assert!(!requires_pick(&plain));
        assert!(cast_checks_ok(&plain, false));
    }

    #[test]
    fn gated_castable_reads_every_gate() {
        let recipe = Recipe {
            results: vec![("h08Q".to_owned(), 1)],
            req: vec![
                req("UNIT", "h02X", 1),
                req("GOLD", "GOLD", 5000),
                req("WOOD", "WOOD", 5),
                req("SKPT", "SKPT", 4),
            ],
        };
        assert!(usable_gated(&recipe));
        assert!(is_gated_recipe(&recipe, |raw| raw == "h08Q"));
        assert!(!is_gated_recipe(&recipe, |_| false));
        let gated = vec![("A18P".to_owned(), recipe)];
        let have = BTreeMap::from([("h02X".to_owned(), 1)]);
        let mut state = GateState {
            gold: 5000,
            lumber: 5,
            traits: 4,
            ..GateState::default()
        };
        assert!(gated_castable(&gated, "A18P", &state, &have).is_some());
        assert_eq!(available_gated(&gated, &state, &have), vec!["A18P"]);
        state.traits = 3;
        assert!(gated_castable(&gated, "A18P", &state, &have).is_none());
        state.traits = 4;
        state.gold = 4999;
        assert!(gated_castable(&gated, "A18P", &state, &have).is_none());
        state.gold = 5000;
        assert!(gated_castable(&gated, "A18P", &state, &BTreeMap::new()).is_none());
        // A plain recipe is not gated, so the gate never offers it.
        assert!(gated_castable(&gated, "A00D", &state, &have).is_none());
    }
}
