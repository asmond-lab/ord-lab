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
fn diag_a12c_materials() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");
    let mut rng = Lcg::new(99);
    let mut env = EpisodeEnv::new(config(600));
    Sim::reset(&mut env, 600);
    let mut best_gold = 0i32;
    let mut best_lumber = 0i32;
    for _ in 0..12_000 {
        let legal: Vec<ActionId> = Sim::legal_actions(&mut env);
        if legal.is_empty() {
            break;
        }
        if env.state.round == 40 {
            best_gold = best_gold.max(env.state.gold);
            best_lumber = best_lumber.max(env.state.lumber);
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
    println!("best gold by round 40: {best_gold}, best lumber: {best_lumber}");
    println!("final gold={} lumber={}", env.state.gold, env.state.lumber);
    for raw in ["h06W", "h0AH", "h030", "h06G"] {
        let count = env.state.army.units.iter().filter(|u| u.raw == raw).count();
        println!("material {raw}: {count} in final army");
    }
    println!("vv={} top_tier={}", env.state.vv, env.state.top_tier);
    println!("gated recipes available now: {:?}", {
        let mut have: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
        for unit in &env.state.army.units {
            *have.entry(unit.raw.clone()).or_insert(0) += 1;
        }
        let gs = or_ordr_core::env::gate_state_for_test(&env.state);
        let mut v = or_ordr_core::fusion::available_gated(&env.state.map.gated_recipes, &gs, &have);
        v.retain(|id| id == "A12C");
        v
    });
}