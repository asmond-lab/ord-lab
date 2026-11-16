//! `units-count`, `units-dump`, `fusion-dump`, `fusion-stats`, `upgrades-dump`: print the map's own
//! tables straight out of the unpacked object files.

use std::error::Error;
use std::path::Path;

use or_ordr_core::fusion::{
    ifct_rows, needs, parse_recipes, recipe_charges, rmax_round, skpt_need, usable, usable_gated,
};
use or_ordr_core::objects::{read_unit_entries, read_unit_fields, read_unit_fields_python_compat};
use or_ordr_core::upgrades::UpgradeTable;

use crate::common::read_text;

pub(crate) fn run_units_count(w3u: &Path) -> Result<(), Box<dyn Error>> {
    const NUL_KEY: &str = "\0\0\0\0";
    let bytes = std::fs::read(w3u)?;
    let entries = read_unit_entries(&bytes)?;
    let compat = read_unit_fields_python_compat(&bytes)?;
    let correct = read_unit_fields(&bytes)?;

    let in_place: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.new_id == NUL_KEY)
        .map(|entry| entry.original.as_str())
        .collect();
    let gained: Vec<&str> = correct
        .keys()
        .filter(|key| !compat.contains_key(key.as_str()))
        .map(String::as_str)
        .collect();
    let lost: Vec<&str> = compat
        .keys()
        .filter(|key| !correct.contains_key(key.as_str()))
        .map(String::as_str)
        .collect();

    println!("w3u: {} ({} bytes)", w3u.display(), bytes.len());
    println!("entries in file: {}", entries.len());
    println!("compat entries: {}", compat.len());
    println!(
        "compat null key: {}",
        presence(compat.contains_key(NUL_KEY))
    );
    println!("compat hpea: {}", presence(compat.contains_key("hpea")));
    println!("correct entries: {}", correct.len());
    println!(
        "correct null key: {}",
        presence(correct.contains_key(NUL_KEY))
    );
    println!("correct hpea: {}", presence(correct.contains_key("hpea")));
    println!("in-place entries: {}", in_place.len());
    println!("in-place rawcodes: {in_place:?}");
    println!("keys gained under correct keying: {}", gained.len());
    println!("gained rawcodes: {gained:?}");
    println!("keys lost under correct keying: {}", lost.len());
    println!("lost rawcodes: {lost:?}");
    Ok(())
}

pub(crate) fn presence(present: bool) -> &'static str {
    if present {
        "yes"
    } else {
        "no"
    }
}

pub(crate) fn run_fusion_dump(script: &Path, out: &Path) -> Result<(), Box<dyn Error>> {
    let recipes = parse_recipes(&read_text(script)?)?;
    let count = recipes.len();
    let document = serde_json::json!({"layer1": {"fusion_recipes": recipes}});
    std::fs::write(out, serde_json::to_vec(&document)?)?;
    println!("wrote {count} fusion recipes to {}", out.display());
    Ok(())
}

/// The counts that pin the fused table. The gold totals are the only numbers that catch a
/// parser silently dropping the 25 `$`-hex GOLD rows.
pub(crate) fn run_fusion_stats(script: &Path, w3u: &Path) -> Result<(), Box<dyn Error>> {
    let recipes = parse_recipes(&read_text(script)?)?;
    let units = read_unit_fields_python_compat(&std::fs::read(w3u)?)?;

    let rows: usize = recipes.values().map(|recipe| recipe.req.len()).sum();
    let usable_count = recipes.values().filter(|recipe| usable(recipe)).count();
    let mut gold_rows = 0usize;
    let mut gold_sum = 0i64;
    let mut hex_gold_rows = 0usize;
    for recipe in recipes.values() {
        for row in &recipe.req {
            if row.kind == "GOLD" {
                gold_rows += 1;
                gold_sum += row.count;
                if row.hex_literal {
                    hex_gold_rows += 1;
                }
            }
        }
    }

    // `episode.recipes()` with REQUIRE_CASTER=False: usable, non-empty UNIT rows, and every
    // result rawcode present in the w3u table.
    let mut episode_recipes = 0usize;
    let mut episode_gold = 0i64;
    for recipe in recipes.values() {
        if !usable(recipe) {
            continue;
        }
        let (recipe_units, gold, _wood) = needs(recipe, 0);
        if recipe_units.is_empty()
            || !recipe
                .results
                .iter()
                .all(|(raw, _)| units.contains_key(raw.as_str()))
        {
            continue;
        }
        episode_recipes += 1;
        episode_gold += gold;
    }

    let gated: Vec<&String> = recipes
        .iter()
        .filter(|(_, recipe)| usable_gated(recipe))
        .map(|(ability, _)| ability)
        .collect();
    let skpt: std::collections::BTreeMap<&String, i64> = recipes
        .iter()
        .filter(|(_, recipe)| skpt_need(recipe) != 0)
        .map(|(ability, recipe)| (ability, skpt_need(recipe)))
        .collect();
    let rmax: std::collections::BTreeMap<&String, i64> = recipes
        .iter()
        .filter_map(|(ability, recipe)| rmax_round(recipe).map(|round| (ability, round)))
        .collect();
    let ifct: std::collections::BTreeMap<&String, i64> = recipes
        .iter()
        .filter(|(_, recipe)| ifct_rows(recipe) != 0)
        .map(|(ability, recipe)| (ability, ifct_rows(recipe)))
        .collect();

    let stats = serde_json::json!({
        "recipes": recipes.len(),
        "requirement_rows": rows,
        "usable": usable_count,
        "gold_rows": gold_rows,
        "gold_sum": gold_sum,
        "hex_fj_gold_rows": hex_gold_rows,
        "episode_recipes": episode_recipes,
        "episode_gold_sum": episode_gold,
        "usable_gated": gated.len(),
        "gated_recipes": gated,
        "charges": recipe_charges(&recipes),
        "skpt": skpt,
        "rmax": rmax,
        "ifct_rows": ifct,
    });
    println!("{}", serde_json::to_string_pretty(&stats)?);
    Ok(())
}

pub(crate) fn run_upgrades_dump(
    w3q: &Path,
    w3u: &Path,
    script: &Path,
    wts: &Path,
    out: &Path,
) -> Result<(), Box<dyn Error>> {
    let units = read_unit_fields_python_compat(&std::fs::read(w3u)?)?;
    let table = UpgradeTable::load(
        &std::fs::read(w3q)?,
        &units,
        &read_text(script)?,
        &read_text(wts)?,
    )?;
    let count = table.len();
    let document = serde_json::json!({
        "layer1": {
            "upgrades_w3q": table.w3q.entries,
            "upgrades_derived": {
                "ratx": table.ratx,
                "applies": table.applies,
                "researchers": table.researchers,
                "cascades": table.cascades,
                "start_levels": table.start_levels,
            }
        }
    });
    std::fs::write(out, serde_json::to_vec(&document)?)?;
    println!("wrote {count} w3q upgrades to {}", out.display());
    Ok(())
}

pub(crate) fn run_units_dump(w3u: &Path, correct: bool, out: &Path) -> Result<(), Box<dyn Error>> {
    let bytes = std::fs::read(w3u)?;
    let units = if correct {
        read_unit_fields(&bytes)?
    } else {
        read_unit_fields_python_compat(&bytes)?
    };
    let count = units.len();
    let document = serde_json::json!({"layer1": {"units": units}});
    std::fs::write(out, serde_json::to_vec(&document)?)?;
    println!("wrote {count} units to {}", out.display());
    Ok(())
}
