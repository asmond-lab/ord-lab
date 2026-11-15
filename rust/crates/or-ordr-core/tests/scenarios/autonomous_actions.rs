//! The autonomous mask must carry one key per *available action*, not only the flag keys.
//!
//! `ordr/env_smoke.py:28-40` (`legal_actions`, imported by `ordr/linear_policy.py:16`) expands
//! `mask['available_fuses']` into `fuse:<ability>` tokens and `mask['available_research']` into
//! `research:<uid>` tokens. `ordr/env.py:807-808` stores those two entries as *lists*.
//!
//! The Rust `Mask` stores a status string per key, so `available_fuses` alone can never be
//! expanded by the learner: `or-ordr-learn/src/backend.rs` maps `mask.actions` (allowed keys
//! only) through `prioritize`. Without per-action keys the policy can never name a fusion, and
//! the bare `fuse` token is legacy-only (`ordr/env.py:786`), so `policy` mode could not fuse at
//! all. `build_mask` now emits the per-action keys under the autonomous profile only, after every
//! pre-existing insert, so the compat mask stays byte-identical.
//!
//! The reset state has 60 gold and no wood, so no recipe is affordable there; these tests equip
//! the army with a recipe's own ingredients first.

use or_ordr_core::env::{available_fuses, available_research, Action, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig};

/// A recipe the test can actually satisfy at seed 500: every row is a `UNIT` row, the gold and
/// wood costs are zero, no CHCT charge and no IFCT lumber row, and every ingredient rawcode
/// builds. Returned as `(ability, ingredients)`.
fn affordable_recipe(env: &EpisodeEnv) -> (String, Vec<String>) {
    let map = env.state.map;
    for (ability, recipe) in &map.recipes {
        let (needed, gold, wood) = or_ordr_core::fusion::needs(recipe, 0);
        if gold != 0
            || wood != 0
            || map.recipe_charges.get(ability).copied().unwrap_or(0) != 0
            || map.recipe_ifct.get(ability).copied().unwrap_or(0) != 0
        {
            continue;
        }
        if recipe.req.iter().any(|row| row.kind != "UNIT") {
            continue;
        }
        let mut ingredients = Vec::new();
        let mut buildable = true;
        for (raw, count) in &needed {
            if map.make_attacker(raw).is_err() {
                buildable = false;
                break;
            }
            for _ in 0..*count {
                ingredients.push(raw.clone());
            }
        }
        if buildable && !ingredients.is_empty() {
            return (ability.clone(), ingredients);
        }
    }
    panic!("no purely-UNIT recipe with zero cost in the embedded map data");
}

fn env_with_recipe(profile: &str) -> (EpisodeEnv, String) {
    let mut config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 500,
        ..EpisodeConfig::default()
    };
    config.profile = profile.to_owned();
    config.control_mode = if profile == "autonomous" {
        "policy".to_owned()
    } else {
        "legacy".to_owned()
    };
    let mut env = EpisodeEnv::new(config);
    env.reset(500, Difficulty::Easy);
    let (ability, ingredients) = affordable_recipe(&env);
    // Ingredients for the chosen recipe, plus headroom so nothing else gates the recipe.
    env.state.gold = 60_000;
    env.state.lumber = 500;
    for raw in ingredients {
        let unit = env.state.make_unit(&raw);
        env.state.army.add(unit).expect("ingredient unit");
    }
    (env, ability)
}

#[test]
fn the_default_autonomous_mask_does_not_offer_recycle() {
    // `ordr/episode.py:604-608` (`SELL_SHIPS = False`): selling measured a regression on every
    // difficulty, so the oracle leaves it off and the default autonomous mask must not offer it.
    let mut env = EpisodeEnv::new(EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 500,
        ..EpisodeConfig::default()
    });
    env.reset(500, Difficulty::Easy);
    assert!(!env.state.config.sell_units, "selling defaults off");
    let mut unit = env.state.make_unit("h00H");
    unit.abilities.insert("A09G".to_owned());
    env.state.army.add(unit).expect("sell-capable unit");
    let mask = env.mask();
    assert!(
        !mask
            .entries
            .iter()
            .any(|(key, _)| key.starts_with("recycle:")),
        "the default autonomous mask must not offer the A0BB sale; keys: {:?}",
        mask.actions
    );
}

#[test]
fn sell_units_offers_recycle_rows_and_the_sale_still_pays() {
    let mut env = EpisodeEnv::new(EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 500,
        sell_units: true,
        ..EpisodeConfig::default()
    });
    env.reset(500, Difficulty::Easy);
    for _ in 0..3 {
        let mut unit = env.state.make_unit("h00H");
        unit.abilities.insert("A09G".to_owned());
        env.state.army.add(unit).expect("sell-capable unit");
    }
    let mask = env.mask();
    let sellable: Vec<u32> = env
        .state
        .army
        .units
        .iter()
        .filter(|unit| unit.raw == "h00H" && unit.has_ability("A09G"))
        .map(|unit| unit.uid)
        .collect();
    assert_eq!(sellable.len(), 3, "three A09G carriers were seeded");
    for uid in &sellable {
        let key = format!("recycle:{uid}");
        assert!(
            mask.contains(&key),
            "sell_units must offer {key}; keys: {:?}",
            mask.actions
        );
        assert_eq!(mask.status(&key), Some("allowed"));
    }

    let held = env.state.held_wisps;
    for uid in &sellable {
        let action = Action::from_token(&format!("recycle:{uid}")).expect("recycle token");
        env.step(&action);
    }
    assert_eq!(env.state.recycled, 3, "every sale increments the counter");
    assert_eq!(
        env.state.held_wisps,
        held + 1,
        "the third sale pays one random wisp"
    );
    assert!(
        env.state
            .army
            .units
            .iter()
            .filter(|unit| unit.raw == "h00H")
            .all(|unit| !unit.has_ability("A09G")),
        "the sold units leave the army"
    );
}

#[test]
fn autonomous_mask_expands_available_fuses_into_action_keys() {
    let (mut env, ability) = env_with_recipe("autonomous");
    assert_eq!(env.state.config.control_mode, "policy");

    let available = available_fuses(&env.state);
    assert!(
        available.contains(&ability),
        "the equipped ingredients must make {ability} available, got {available:?}"
    );

    let mask = env.mask();
    let key = format!("fuse:{ability}");
    assert!(
        mask.contains(&key),
        "autonomous mask must carry {key}; allowed keys: {:?}",
        mask.actions
    );
    assert_eq!(mask.status(&key), Some("allowed"));
    // One key per available fusion, all of them allowed, in `available_fuses` order.
    for found in &available {
        assert!(
            mask.contains(&format!("fuse:{found}")),
            "missing fuse:{found} from the autonomous mask"
        );
    }
    // The flag key is retained for compat with the golden fixtures.
    assert_eq!(mask.status("available_fuses"), Some("allowed"));
}

#[test]
fn autonomous_mask_expands_available_research_into_action_keys() {
    let (mut env, _) = env_with_recipe("autonomous");
    let available = available_research(&env.state);
    assert!(
        !available.is_empty(),
        "60000 gold and 500 wood must afford at least one research"
    );
    let mask = env.mask();
    for uid in &available {
        let key = format!("research:{uid}");
        assert!(
            mask.contains(&key),
            "autonomous mask must carry {key}; allowed keys: {:?}",
            mask.actions
        );
        assert_eq!(mask.status(&key), Some("allowed"));
    }
    assert_eq!(mask.status("available_research"), Some("allowed"));
}

#[test]
fn compat_mask_has_no_per_action_keys_and_keeps_bare_fuse() {
    let (mut env, ability) = env_with_recipe("compat");
    assert_eq!(env.state.config.profile, "compat");
    assert_eq!(env.state.config.control_mode, "legacy");

    // The oracle's `_available_fuses` is profile-independent, so the recipe is available here too.
    assert!(available_fuses(&env.state).contains(&ability));

    let mask = env.mask();
    assert_eq!(
        mask.status(&format!("fuse:{ability}")),
        None,
        "compat output is pinned by layer3/layer4; no per-action key may appear"
    );
    assert!(
        !mask.entries.iter().any(|(key, _)| key.starts_with("fuse:")),
        "no fuse:<ability> key may appear in the compat mask"
    );
    assert!(
        !mask
            .entries
            .iter()
            .any(|(key, _)| key.starts_with("research:")),
        "no research:<id> key may appear in the compat mask"
    );
    // The flag keys stay, with their original status value.
    assert_eq!(mask.status("available_fuses"), Some("allowed"));
    assert_eq!(mask.status("available_research"), Some("allowed"));
    // Legacy keeps the bare greedy `fuse` token; `policy` mode does not (ordr/env.py:786).
    assert_eq!(mask.status("fuse"), Some("allowed"));
}

#[test]
fn mask_fuse_and_research_keys_track_the_available_lists() {
    // Acceptance probe: at reset the autonomous mask legitimately carries no `fuse:` key, because
    // the 60-gold / 0-wood start cannot afford a recipe. The invariant is that the mask carries
    // exactly one key per entry of `available_fuses` / `available_research`, at every state.
    let mut env = EpisodeEnv::new(EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 500,
        ..EpisodeConfig::default()
    });
    env.reset(500, Difficulty::Easy);
    assert_eq!(env.state.config.profile, "autonomous");
    assert_eq!(env.state.config.control_mode, "policy");

    let mask = env.mask();
    let fuse_keys: Vec<String> = mask
        .entries
        .iter()
        .filter(|(key, _)| key.starts_with("fuse:"))
        .map(|(key, _)| key.clone())
        .collect();
    let research_keys: Vec<String> = mask
        .entries
        .iter()
        .filter(|(key, _)| key.starts_with("research:"))
        .map(|(key, _)| key.clone())
        .collect();
    println!(
        "seed 500 reset (round {}): available_fuses={} fuse_keys={} research_keys={} first 10: {:?}",
        env.state.round,
        available_fuses(&env.state).len(),
        fuse_keys.len(),
        research_keys.len(),
        &fuse_keys[..fuse_keys.len().min(10)]
    );
    assert_eq!(fuse_keys.len(), available_fuses(&env.state).len());
    assert_eq!(research_keys.len(), available_research(&env.state).len());

    // With resources and the recipe ingredients the same invariant must hold with a non-zero count.
    let (mut stocked, ability) = env_with_recipe("autonomous");
    let mask = stocked.mask();
    let fuse_keys: Vec<String> = mask
        .entries
        .iter()
        .filter(|(key, _)| key.starts_with("fuse:"))
        .map(|(key, _)| key.clone())
        .collect();
    println!(
        "stocked state: fuse_keys={} first 10: {:?}",
        fuse_keys.len(),
        &fuse_keys[..fuse_keys.len().min(10)]
    );
    assert!(fuse_keys.contains(&format!("fuse:{ability}")));
    assert_eq!(fuse_keys.len(), available_fuses(&stocked.state).len());
}

#[test]
fn policy_mode_refuses_bare_fuse_and_accepts_the_named_recipe() {
    let (mut env, ability) = env_with_recipe("autonomous");
    let mask = env.mask();
    // ordr/env.py:786: bare `fuse` is allowed only when control_mode == 'legacy'.
    assert_eq!(
        mask.status("fuse"),
        Some("unavailable"),
        "policy mode must not advertise the bare greedy fuse token"
    );
    let named = format!("fuse:{ability}");
    assert_eq!(mask.status(&named), Some("allowed"));

    // Dispatch agrees with the mask: the named recipe is executable, the bare token is not.
    assert!(or_ordr_core::env::executable(&mut env.state, &named));
    assert!(!or_ordr_core::env::executable(&mut env.state, "fuse"));
}
