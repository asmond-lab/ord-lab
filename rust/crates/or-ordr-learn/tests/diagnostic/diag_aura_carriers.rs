//! Which `AHad` auras the round-50 army actually carries, and the armour each contributes.
use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy};
use or_ordr_learn::sim::{Lcg, Sim};

fn config(seed: u64) -> EpisodeConfig {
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

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_aura_carriers() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");
    let mut rng = Lcg::new(99);
    let mut env = EpisodeEnv::new(config(600));
    Sim::reset(&mut env, 600);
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

    println!("army aura table entries: {}", env.state.map.auras.len());
    let carriers = env
        .state
        .army
        .units
        .iter()
        .filter(|unit| env.state.map.auras.contains_key(&unit.raw))
        .count();
    println!("army units whose rawcode has an AHad aura row: {carriers}");
    for unit in &env.state.army.units {
        let Some(rows) = env.state.map.auras.get(&unit.raw) else { continue };
        for aura in rows {
            println!(
                "    {} {} armor={} radius={} levels={:?}",
                unit.raw, aura.ability, aura.armor, aura.radius, aura.armor_levels
            );
        }
    }
    println!("item auras held: {}", env.state.item_auras.len());
}