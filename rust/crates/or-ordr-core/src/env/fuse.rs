//! Fusion: the recipe gates, the greedy order, `fuse_one`, and the counters it increments.

use super::*;

/// Under `autonomous`, a `PICK` recipe (`axo :36121-36124`) requires at least one `A800`-carrying
/// unit remaining in `state.army.units` after consuming the recipe's `UNIT` rows.
pub(crate) fn pick_remaining_a800_ok(
    state: &EpisodeState,
    recipe: &crate::fusion::Recipe,
) -> bool {
    if state.config.profile != "autonomous" || !crate::fusion::requires_pick(recipe) {
        return true;
    }
    let total_a800 = state
        .army
        .units
        .iter()
        .filter(|unit| unit.has_ability(crate::fusion::PICK_TARGET_ABILITY))
        .count() as i64;
    let (needed, _, _) = crate::fusion::needs(recipe, 0);
    let mut consumed_a800 = 0i64;
    for (raw, count) in &needed {
        if *count <= 0 {
            continue;
        }
        consumed_a800 += state
            .army
            .units
            .iter()
            .filter(|unit| &unit.raw == raw)
            .take(*count as usize)
            .filter(|unit| unit.has_ability(crate::fusion::PICK_TARGET_ABILITY))
            .count() as i64;
    }
    total_a800 - consumed_a800 >= 1
}

/// Autonomous-only recipe gates: 1-per-player fusion caps, `CHCT` `R00G` (R15+) gate, and `PICK`
/// second `A800` unit remainder check.
pub(crate) fn autonomous_recipe_blocked(
    state: &EpisodeState,
    ability: &str,
    recipe: &crate::fusion::Recipe,
) -> bool {
    if state.config.profile != "autonomous" {
        return false;
    }
    if crate::fusion::is_fused_once_capped(ability) && state.fused_once.contains(ability) {
        return true;
    }
    if crate::fusion::requires_r00g_gate(ability)
        && !(state.mission_techs.contains("R00G") || state.round >= 15)
    {
        return true;
    }
    !pick_remaining_a800_ok(state, recipe)
}

/// `env._can_fuse`.
pub fn can_fuse(state: &EpisodeState) -> bool {
    let plan_levels = crate::episode::prospective_levels(state.map, &state.levels, state.have_r00h);
    let mut have: BTreeMap<String, i64> = BTreeMap::new();
    for unit in &state.army.units {
        *have.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    for (ability, recipe) in &state.map.recipes {
        let (units_ok, gold, wood) = crate::fusion::requirements_met(recipe, 0, &have);
        let wood_cost = wood_cost(state, ability, wood);
        if !units_ok
            || gold > i64::from(state.gold)
            || wood_cost > i64::from(state.lumber)
            || state.chct < state.map.recipe_charges.get(ability).copied().unwrap_or(0)
            || king_blocked_recipe(state, recipe)
            || autonomous_recipe_blocked(state, ability, recipe)
        {
            continue;
        }
        // Only a recipe that passed every gate needs its unit map, for the dps gain below.
        let (needed, _, _) = crate::fusion::needs(recipe, 0);
        let mut gain = 0.0f64;
        for (raw, count) in &recipe.results {
            gain += crate::episode::unit_dps(state.map, raw, &plan_levels) * *count as f64;
        }
        for (raw, count) in &needed {
            gain -= crate::episode::unit_dps(state.map, raw, &plan_levels) * *count as f64;
        }
        if gain > 0.0 {
            return true;
        }
    }
    false
}

pub(crate) fn wood_cost(state: &EpisodeState, ability: &str, base: i64) -> i64 {
    let rows = state.map.recipe_ifct.get(ability).copied().unwrap_or(0);
    let mut extra = 0i64;
    let mut current = state.ifct_lv;
    for _ in 0..rows {
        extra += current;
        current += 5;
    }
    base + extra
}

/// `env._fuse`: greedy 조합 at prospective upgrade levels.
pub fn greedy_fuse(state: &mut EpisodeState) -> i64 {
    let autonomous = state.config.profile == "autonomous";
    let mut done = 0;
    loop {
        let plan_levels =
            crate::episode::prospective_levels(state.map, &state.levels, state.have_r00h);
        let mut have: BTreeMap<String, i64> = BTreeMap::new();
        for unit in &state.army.units {
            *have.entry(unit.raw.clone()).or_insert(0) += 1;
        }
        let mut best: Option<(f64, String)> = None;
        for (ability, recipe) in &state.map.recipes {
            if autonomous
                && (king_blocked_recipe(state, recipe)
                    || autonomous_recipe_blocked(state, ability, recipe))
            {
                continue;
            }
            let (needed, gold, wood) = crate::fusion::needs(recipe, 0);
            let wood_cost = wood_cost(state, ability, wood);
            if gold > i64::from(state.gold)
                || wood_cost > i64::from(state.lumber)
                || state.chct < state.map.recipe_charges.get(ability).copied().unwrap_or(0)
                || needed
                    .iter()
                    .any(|(raw, count)| have.get(raw).copied().unwrap_or(0) < *count)
            {
                continue;
            }
            let mut gain = 0.0f64;
            for (raw, count) in &recipe.results {
                gain += crate::episode::unit_dps(state.map, raw, &plan_levels) * *count as f64;
            }
            for (raw, count) in &needed {
                gain -= crate::episode::unit_dps(state.map, raw, &plan_levels) * *count as f64;
            }
            if gain > 0.0 && best.as_ref().is_none_or(|(score, _)| gain > *score) {
                best = Some((gain, ability.clone()));
            }
        }
        let Some((_, ability)) = best else {
            return done;
        };
        if fuse_one(state, &ability) == 0 {
            return done;
        }
        if autonomous {
            on_fusion(state, &ability);
        }
        done += 1;
    }
}

/// `env._fuse_recipe`: one named recipe plus the xWo counter update.
pub fn fuse_recipe(state: &mut EpisodeState, ability: &str) -> i64 {
    // `env._fuse_recipe` calls `_ensure_ids()` before touching the army.
    state.ensure_ids();
    // `Teo` captures the 니카 hero at the TOP of its body (`:28750-:28761`), before it runs the
    // recipe (`:28775` `if not l0t() then`), so the snapshot is taken here and not after the result exists.
    // Only the autonomous profile runs it: `compat` keeps the frozen oracle, whose fusion produces
    // a plain unit.
    if ability == "ET02" && state.config.profile == "autonomous" {
        state.teo_capture();
    }
    let applied = fuse_one(state, ability);
    if applied == 1 {
        on_fusion(state, ability);
    }
    applied
}

pub(crate) fn on_fusion(state: &mut EpisodeState, ability: &str) {
    let recipe = state
        .map
        .recipes
        .iter()
        .chain(state.map.gated_recipes.iter())
        .find(|(id, _)| id == ability)
        .map(|(_, recipe)| recipe.clone());
    let Some(recipe) = recipe else {
        return;
    };
    let results = recipe.results.clone();
    let Some((first_raw, _)) = results.first() else {
        return;
    };
    if let Some(counter) = classify(state, first_raw) {
        *state.fusion_counters.entry(counter).or_insert(0) += 1;
    }
    let point_value = state.map.int_or(first_raw, "upoi", 0);
    let av = match state.navigation.as_deref() {
        Some("일석이조") => 1,
        Some("긴급소집") => 2,
        Some("특성공학") => 3,
        _ => 0,
    };
    if (av == 1 || av == 3) && point_value > 100 {
        grant_e0ix(state, if av == 1 { 2 } else { 1 });
    }
    let unit = state.make_unit(first_raw);
    if top_tier_abilities(state, &unit) {
        if top_tier(state, &unit) {
            state.top_tier += 1;
        }
        if state.vv == 3 {
            if let Some(created) = state
                .army
                .units
                .iter_mut()
                .rev()
                .find(|candidate| candidate.raw == *first_raw)
            {
                created.abilities.insert("A0IW".to_owned());
                created.abilities.insert("A0VQ".to_owned());
            }
        }
    }
    // `Teo`'s restore half (`:28832-:28835`): the fusion result `Zeo` takes the captured snapshot's
    // XP and attributes (`SetHeroXP`, `ModifyHeroStat ... SET`). The capture itself ran before the
    // recipe ([`fuse_recipe`]).
    if state.config.profile == "autonomous" {
        if ability == "ET02" {
            state.teo_restore_into(first_raw.as_str());
        }
        match ability {
            // Buggy (`:34022`): `set Tp[Xut]=Tp[Xut]+.3`
            "ET05" => state.line_gold_mult += 0.3,
            // Robin (`:10654`) / Oden (`:73772`): `set JO=true`
            "TR02" | "ET10" => state.ponegryph_decoder_present = true,
            // Kizaru (`:65668`): `set qN[VSo]=3`
            "TR11" => state.clone_stacks = 3,
            // Vegapunk (`:30298-30299`): `set AJ[nhF]=1`, `set JO=true`
            "TR30" => {
                state.hero_aj = state.hero_aj.max(1);
                state.ponegryph_decoder_present = true;
            }
            _ => {}
        }
    }
}

pub(crate) fn classify(state: &EpisodeState, raw: &str) -> Option<String> {
    let unit = state.make_unit(raw);
    if unit.has_ability("A07O") && is_hero_unit(state, raw) {
        return Some("Uv".to_owned());
    }
    for (ability, name) in [
        ("A905", "dp"),
        ("A906", "Dp"),
        ("A907", "tv"),
        ("A909", "sv"),
        ("A910", "Bp"),
        ("A912", "fp"),
        ("A07N", "Hp"),
    ] {
        if unit.has_ability(ability) {
            return Some(name.to_owned());
        }
    }
    if ["h05S", "h07N", "h05W", "h0CK"].contains(&raw) {
        return Some("bp".to_owned());
    }
    None
}

pub(crate) fn top_tier(state: &EpisodeState, unit: &Attacker) -> bool {
    top_tier_abilities(state, unit) && unit.raw != "H0BK" && unit.raw != "h057"
}

/// `episode.fuse_one`: apply exactly one recipe by ability id.
pub fn fuse_one(state: &mut EpisodeState, ability: &str) -> i64 {
    let mut have: BTreeMap<String, i64> = BTreeMap::new();
    for unit in &state.army.units {
        *have.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    let recipe = state
        .map
        .recipes
        .iter()
        .find(|(id, _)| id == ability)
        .map(|(_, recipe)| (recipe.clone(), false))
        .or_else(|| {
            state
                .map
                .gated_recipes
                .iter()
                .find(|(id, _)| id == ability)
                .map(|(_, recipe)| (recipe.clone(), true))
        });
    let Some((recipe, gated)) = recipe else {
        return 0;
    };
    if autonomous_recipe_blocked(state, ability, &recipe) {
        return 0;
    }
    let autonomous = state.config.profile == "autonomous";
    // A gated recipe is only reachable through `env._gated_ok`; enforce the same gate here so a
    // direct `fuse:<ability>` cannot bypass it.
    if gated
        && crate::fusion::gated_castable(
            &state.map.gated_recipes,
            ability,
            &gate_state(state),
            &have,
        )
        .is_none()
    {
        return 0;
    }
    let (needed, gold, wood) = crate::fusion::needs(&recipe, 0);
    let wood_cost = wood_cost(state, ability, wood);
    let charge = state.map.recipe_charges.get(ability).copied().unwrap_or(0);
    if gold > i64::from(state.gold)
        || wood_cost > i64::from(state.lumber)
        || state.chct < charge
        || needed.iter().any(|(raw, count)| {
            crate::fusion::et02_have_count(ability, raw, &have, autonomous) < *count
        })
    {
        return 0;
    }
    state.gold -= gold as i32;
    state.lumber -= wood_cost as i32;
    let rows = state.map.recipe_ifct.get(ability).copied().unwrap_or(0);
    state.ifct_lv += 5 * rows;
    if charge > 0 {
        state.chct -= charge;
    }
    for (raw, count) in &needed {
        for _ in 0..*count {
            let index = if autonomous && ability == "ET02" && raw == "H08T" {
                state
                    .army
                    .units
                    .iter()
                    .position(|unit| unit.raw == "H08T")
                    .or_else(|| state.army.units.iter().position(|unit| unit.raw == "H099"))
                    .or_else(|| state.army.units.iter().position(|unit| unit.raw == "H0B2"))
            } else {
                state.army.units.iter().position(|unit| &unit.raw == raw)
            };
            if let Some(index) = index {
                state.army.units.remove(index);
            }
        }
    }
    // `jNo :55768`: sacrifice one remaining `A800`-carrying `PICK` target unit.
    if autonomous && crate::fusion::requires_pick(&recipe) {
        if let Some(index) = state
            .army
            .units
            .iter()
            .position(|unit| unit.has_ability(crate::fusion::PICK_TARGET_ABILITY))
        {
            state.army.units.remove(index);
        }
    }
    for (raw, count) in &recipe.results {
        for _ in 0..*count {
            let unit = state.make_unit(raw);
            state.grant_army_unit(unit).expect("fusion output");
        }
    }
    if autonomous && crate::fusion::is_fused_once_capped(ability) {
        state.fused_once.insert(ability.to_owned());
    }
    let mut delta = match ability {
        "IM04" => 20,
        "TR05" => 10,
        "TR29" => -10,
        _ => 0,
    };
    // Under `autonomous`, `grant_army_unit` already applies `fNo` (`:51647-51660`) `+10` on any
    // `h041`/`h048` army entry; keep the fusion-only delta for `compat` golden-replay parity.
    if state.config.profile != "autonomous" {
        for (raw, count) in &recipe.results {
            delta += match raw.as_str() {
                "h041" | "h048" => 10 * *count,
                _ => 0,
            };
        }
    }
    state.a11s_level += delta;
    // `fZt` (`:51918`, `:51941`): Brook (`TR12`) adds `+3` to `Iv` (line magic defense -3%).
    if ability == "TR12" {
        state.iv[0] += 3;
    }
    if gated {
        // `env._gated_ok` spends the gate the oracle does: 특성포인트 (`SNo` :27490), the held 조합
        // 아이템 flag (`bvo` :73821-:73824) and the Nv write (`Teo` :28787).
        state.traits -= crate::fusion::skpt_need(&recipe);
        crate::item_flags::spend(
            &mut state.item_flags,
            &crate::item_flags::item_need(&recipe),
        );
        if let Some(nv) = crate::item_flags::nv_after_fusion(ability) {
            state.nv = nv;
            if nv == 2 {
                state.clear_gorosei();
            }
        }
    }
    1
}

// ---------------------------------------------------------------------------
// mask / execution
// ---------------------------------------------------------------------------

pub(crate) fn is_common(raw: &str) -> bool {
    crate::episode::UV_RAWS.contains(&raw)
}
