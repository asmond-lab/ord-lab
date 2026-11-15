//! Which army units the normal policy actually fields carry an armour-reduction ability.
//!
//! The round-50 boss has armour 350, which cuts incoming damage to 4.55%; the map registers 72 aura
//! armour-reduction abilities (`UTo` school 1) plus 6 proc ones (school 4) but the simulator has no
//! armour-reduction code at all. This lists the final army rawcodes and marks the ones the community
//! build helper tags `방어력 감소`, so the damage gap can be attributed to a missing unit or a
//! missing rule.
use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy};
use or_ordr_learn::sim::{Lcg, Sim};
use std::collections::BTreeMap;

fn order_config(seed: u64) -> EpisodeConfig {
    EpisodeConfig {
        difficulty: Difficulty::Normal,
        seed,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        ..EpisodeConfig::default()
    }
}

/// Rawcodes the tmo.gg build helper tags as `방어력 감소`, lowered to the four-char form the w3u
/// table uses (`MC0h` -> `MC0h`; the site writes the last char in either case).
const ARMOR_REDUCE_RAW: &[&str] = &[
    "L80h", "Y70H", "610h", "E10h", "AI03", "AI14", "X90h", "L50h", "U10h", "MC0h", "H30h",
    "S30h", "F30h", "O20h", "A30h", "K30h", "B30h", "830h", "HA0h", "N30h", "M30h", "340h",
    "T30h", "540h", "W20h", "Z20h", "Y30h", "O30h", "W50h", "U30h", "V50h", "U40h", "0A0h",
    "3A0h", "LB0H", "890H", "DB0H", "490H", "B90H", "290H", "190H", "F90H", "TB0H", "BA0H",
    "A40h", "J40h", "C40h", "180h", "940h", "I70h", "Q80h", "F50h", "I50h", "B50h", "A50h",
    "KB0H", "C50h", "070h", "2A0h", "380h", "R90h", "Q50h",
];

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_army_armor_reduce() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for seed in 600..606u64 {
        let mut rng = Lcg::new(99);
        let mut env = EpisodeEnv::new(order_config(seed));
        Sim::reset(&mut env, seed);
        for _ in 0..12_000 {
            let legal: Vec<ActionId> = Sim::legal_actions(&mut env);
            if legal.is_empty() {
                break;
            }
            let observation = Sim::observe(&mut env);
            let phis: Vec<Vec<f64>> = legal
                .iter()
                .map(|a| or_ordr_learn::linear::feature_vector_str(&observation, a.as_str()).to_vec())
                .collect();
            let (_i, _, probs) = policy.sample(&phis, rng.next_f64()).expect("sample");
            let best = probs
                .iter()
                .enumerate()
                .fold((0usize, f64::NEG_INFINITY), |acc, (i, p)| {
                    if *p > acc.1 { (i, *p) } else { acc }
                })
                .0;
            let step = Sim::step(&mut env, legal[best].clone());
            if step.done {
                break;
            }
        }
        for unit in &env.state.army.units {
            *counts.entry(unit.raw.clone()).or_insert(0) += 1;
        }
    }

    let mut rows: Vec<(usize, String)> = counts.into_iter().map(|(k, v)| (v, k)).collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    println!("final-army rawcodes over 6 normal runs (unit instances):");
    let mut reduce_instances = 0usize;
    for (count, raw) in &rows {
        let tagged = ARMOR_REDUCE_RAW
            .iter()
            .any(|t| t.eq_ignore_ascii_case(raw));
        if tagged {
            reduce_instances += count;
        }
        println!("  {raw:<6} {count:>4} {}", if tagged { "<- ARMOR REDUCE" } else { "" });
    }
    let total: usize = rows.iter().map(|(c, _)| c).sum();
    println!(
        "\narmour-reduce unit instances: {reduce_instances}/{total} distinct rawcodes: {}",
        rows.len()
    );
}