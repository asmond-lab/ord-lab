//! Which feature slots carry the identity of the tokens a clearing policy must pick?
//!
//! `cem.rs` restricts its Gaussian draw to `search_slots`, and it forces every slot outside that
//! set to exactly `0.0` in the mean before sampling. So a token whose only handle is a slot outside
//! the scope can never be preferred over `advance` -- the search is not slow, it is unable to reach
//! that token at all. This probe answers the question directly: for each named token, which slot
//! is `1.0` for it and `0.0` for every other legal action, and is that slot inside the scope the
//! CLI currently computes?
//!
//! Run: `cargo run --release -p or-ordr-learn --example scope_coverage`

use std::collections::BTreeSet;

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{feature_vector, ActionId, Observation};
use or_ordr_learn::Sim;

fn probe_config(seed: u64) -> EpisodeConfig {
    EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        wisp_track: "held".to_owned(),
        ..EpisodeConfig::default()
    }
}

/// The CLI's own scope computation, reproduced so this probe measures what the run measures.
fn cli_scope() -> Vec<usize> {
    let mut groups: Vec<Vec<Vec<f64>>> = Vec::new();
    for seed in 2000u64..2008 {
        let mut sim = EpisodeEnv::new(probe_config(seed));
        Sim::reset(&mut sim, seed);
        for _ in 0..400 {
            let observation: Observation = Sim::observe(&mut sim);
            let legal = Sim::legal_actions(&mut sim);
            if legal.is_empty() {
                break;
            }
            let rows: Vec<Vec<f64>> = legal
                .iter()
                .map(|action| feature_vector(&observation, action).to_vec())
                .collect();
            groups.push(rows);
            let index = legal
                .iter()
                .position(|action| action.as_str() == "open_wisp")
                .or_else(|| {
                    legal
                        .iter()
                        .position(|action| action.as_str() == "advance")
                })
                .or_else(|| {
                    legal.iter().position(|action| {
                        let token = action.as_str();
                        token.starts_with("buy_")
                            || token.starts_with("fuse:")
                            || token.starts_with("select_wisp:")
                            || token.starts_with("research:")
                    })
                })
                .unwrap_or(legal.len() / 2);
            let action = legal[index].clone();
            if Sim::step(&mut sim, action).done {
                break;
            }
        }
    }
    or_ordr_learn::cem::discriminative_slots(groups.iter().map(|g| g.as_slice()))
}

fn main() {
    let scope = cli_scope();
    let in_scope: BTreeSet<usize> = scope.iter().copied().collect();
    println!("scope: {} slots", scope.len());
    println!("scope slots: {:?}", scope);
    for slot in [50usize, 127, 128, 130, 132, 133, 134, 1016] {
        println!("  slot {slot:>4}: {}", if in_scope.contains(&slot) { "IN scope" } else { "OUT" });
    }

    // The observation a policy actually faces at the start of an easy episode.
    let mut sim = EpisodeEnv::new(probe_config(2000));
    Sim::reset(&mut sim, 2000);
    let observation: Observation = Sim::observe(&mut sim);
    let legal: Vec<ActionId> = Sim::legal_actions(&mut sim);
    println!("legal actions at round 1: {}", legal.len());

    // A token is individually addressable when some slot is 1.0 for it and 0.0 for every other
    // legal action. Compare each row against the whole legal set, slot by slot.
    let rows: Vec<(String, Vec<f64>)> = legal
        .iter()
        .map(|action| (action.as_str().to_owned(), feature_vector(&observation, action).to_vec()))
        .collect();

    let mut report: Vec<(String, Vec<usize>)> = Vec::new();
    for (index, (token, row)) in rows.iter().enumerate() {
        let unique: Vec<usize> = (0..row.len())
            .filter(|&slot| {
                row[slot] != 0.0
                    && rows.iter().enumerate().all(|(other, (_, other_row))| {
                        other == index || other_row[slot] == 0.0
                    })
            })
            .collect();
        report.push((token.clone(), unique));
    }

    let wanted = [
        "advance",
        "open_wisp",
        "buy_h0ax",
        "buy_h0aw",
        "buy_supply",
        "buy_wood",
        "open_evolution",
        "story_attack",
    ];
    println!("\ntoken                     unique-slots        in-scope?");
    for token in wanted {
        let Some((_, slots)) = report.iter().find(|(name, _)| name == token) else {
            println!("{token:<24}  (not legal at round 1)");
            continue;
        };
        let covered = slots.iter().filter(|slot| in_scope.contains(slot)).count();
        println!(
            "{token:<24}  {:>3} slot(s) {:>8}  {} of {} in scope",
            slots.len(),
            format!("{:?}", &slots.iter().take(3).collect::<Vec<_>>()),
            covered,
            slots.len()
        );
    }

    // Round 1 does not offer the economy tokens at all, so the decisive question has to be asked at
    // a state where they are legal. Walk one episode and, at every step, record for each token that
    // is legal right now: its unique identity slots, and whether any of them is inside the scope.
    println!("\nwalk: token -> unique slots (first observed state where it is legal)");
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut walk = EpisodeEnv::new(probe_config(2000));
    Sim::reset(&mut walk, 2000);
    for _ in 0..400 {
        let observation: Observation = Sim::observe(&mut walk);
        let legal = Sim::legal_actions(&mut walk);
        if legal.is_empty() {
            break;
        }
        let rows: Vec<(String, Vec<f64>)> = legal
            .iter()
            .map(|action| {
                (
                    action.as_str().to_owned(),
                    feature_vector(&observation, action).to_vec(),
                )
            })
            .collect();
        for (index, (token, row)) in rows.iter().enumerate() {
            if !token.starts_with("open_wisp")
                && !token.starts_with("buy_")
                && !token.starts_with("fuse:")
                && !token.starts_with("select_wisp:")
            {
                continue;
            }
            if !seen.insert(token.clone()) {
                continue;
            }
            let unique: Vec<usize> = (0..row.len())
                .filter(|&slot| {
                    row[slot] != 0.0
                        && rows.iter().enumerate().all(|(other, (_, other_row))| {
                            other == index || other_row[slot] == 0.0
                        })
                })
                .collect();
            let covered = unique.iter().filter(|slot| in_scope.contains(slot)).count();
            println!(
                "  {token:<22} {:>3} slot(s) {:>10}  {} in scope",
                unique.len(),
                format!("{:?}", &unique.iter().take(3).collect::<Vec<_>>()),
                covered
            );
        }
        let index = legal
            .iter()
            .position(|action| action.as_str() == "open_wisp")
            .or_else(|| {
                legal
                    .iter()
                    .position(|action| action.as_str() == "advance")
            })
            .unwrap_or(legal.len() / 2);
        let action = legal[index].clone();
        if Sim::step(&mut walk, action).done {
            break;
        }
    }

    // How many of the legal actions at round 1 are individually addressable inside the scope at all?
    let addressable = report
        .iter()
        .filter(|(_, slots)| slots.iter().any(|slot| in_scope.contains(slot)))
        .count();
    println!(
        "\nround-1 legal actions with at least one in-scope identity slot: {addressable} of {}",
        report.len()
    );
    let advance_slots: Vec<usize> = report
        .iter()
        .find(|(name, _)| name == "advance")
        .map(|(_, slots)| slots.clone())
        .unwrap_or_default();
    println!("advance identity slots: {:?}", advance_slots);
    println!(
        "advance slots in scope: {}",
        advance_slots.iter().filter(|slot| in_scope.contains(slot)).count()
    );
}