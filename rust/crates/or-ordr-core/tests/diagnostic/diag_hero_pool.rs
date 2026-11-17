//! Which of the map's rows are hero ids, what pool the port can price for each, and where the
//! `trait` residual's "a hero army body's pool is kept nowhere" actually bites.
//!
//! Prints, for every upper-case rawcode in `war3map.w3u`: its `w3u` parent, whether
//! [`MapData::spell_life`] answers for it (the type row behind the hero's level), its `ustr` and the
//! map's `StrHitPointBonus`/`StrRegenBonus`, and the pools that hold it (so a body a player can own
//! is told apart from a script-only row).

use or_ordr_core::episode::MapData;
use std::path::PathBuf;

const POOLS: [&str; 14] = [
    "DQ", "nU", "kU", "EU", "CU", "SU", "UU", "JU", "hQ", "cW", "oS", "KE", "HE", "VE",
];

fn unpack() -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../waves/ordr-2331-rules/unpack"
    ))
}

#[ignore = "manual diagnostic; run with --ignored --nocapture"]
#[test]
fn diag_hero_pool() {
    let dir = unpack();
    let map = MapData::load(&dir).expect("unpack");
    println!(
        "StrHitPointBonus={} StrRegenBonus={} IntManaBonus={}",
        map.misc.str_hit_point_bonus(),
        map.misc.str_regen_bonus(),
        map.misc.int_mana_bonus()
    );
    let heroes: Vec<&String> = map
        .units
        .keys()
        .filter(|raw| raw.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
        .collect();
    println!("hero-shaped rows: {}", heroes.len());
    let mut no_life = 0;
    let mut no_hero_stats = 0;
    for raw in &heroes {
        let parent = map.parent(raw).unwrap_or("-");
        let life = map.spell_life(raw);
        let stats = map.hero_stats(raw);
        if life.is_none() {
            no_life += 1;
        }
        if stats.is_none() {
            no_hero_stats += 1;
        }
        let pools: Vec<&str> = POOLS
            .iter()
            .copied()
            .filter(|name| map.pool(name).iter().any(|member| member == *raw))
            .collect();
        let ustr = map.real_or(raw, "ustr", f64::NAN);
        let uhpm = map.real_or(raw, "uhpm", f64::NAN);
        println!(
            "{raw} parent={parent} life={life:?} stats={} ustr={ustr} uhpm={uhpm} pools={pools:?}",
            stats.is_some()
        );
    }
    println!("\nrows with no spell_life row: {no_life}");
    println!("rows with no hero_stats: {no_hero_stats}");

    let raw = map.round_ids.get(&1).cloned().unwrap_or_default();
    println!(
        "round-1 lane unit {raw}: parent={:?} life={:?} uhpr={} uhpm={} ua1d={:?}",
        map.parent(&raw),
        map.spell_life(&raw),
        map.real_or(&raw, "uhpr", f64::NAN),
        map.real_or(&raw, "uhpm", f64::NAN),
        map.field(&raw, "ua1d")
    );
}
