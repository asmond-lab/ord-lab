//! Does spending on `buy_rare` (5,000 gold, the `nU` pool) beat letting the gold sit?
//!
//! The round-50 residue band is 13-18% of 20.8M and 9 of 96 losses are under 10%, so the gate needs
//! roughly a 16% damage gain. Gold flow shows the policy never buys a rare unit on argmax while peak
//! gold reaches 10,612, so this forces a `buy_rare` whenever it is affordable and compares residue.
use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy};
use or_ordr_learn::sim::{Lcg, Sim};

const BOSS50_HP: f64 = 20_800_000.0;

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

fn run(seed: u64, policy: &LinearSoftmaxPolicy, rng: &mut Lcg, force_rare: bool) -> (bool, f64, i32, i32, bool) {
    let mut env = EpisodeEnv::new(order_config(seed));
    Sim::reset(&mut env, seed);
    let mut rare_buys = 0i32;
    let mut shop_buys = 0i32;
    for _ in 0..12_000 {
        let legal: Vec<ActionId> = Sim::legal_actions(&mut env);
        if legal.is_empty() {
            break;
        }
        let forced = if force_rare {
            legal
                .iter()
                .position(|a| a.as_str() == "buy_h0az")
                .or_else(|| {
                    legal
                        .iter()
                        .position(|a| a.as_str() == "buy_rare")
                        .filter(|_| env.state.gold >= 5000)
                })
        } else {
            None
        };
        let token = if let Some(index) = forced {
            legal[index].clone()
        } else {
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
            legal[best].clone()
        };
        if token.as_str() == "buy_rare" {
            rare_buys += 1;
        }
        if token.as_str() == "buy_h0az" {
            shop_buys += 1;
        }
        let step = Sim::step(&mut env, token);
        if step.done {
            let left = env.state.boss_hp_left.unwrap_or(0.0).max(0.0);
            return (step.info.won, left, rare_buys, shop_buys, env.state.graduated);
        }
    }
    (false, env.state.boss_hp_left.unwrap_or(0.0).max(0.0), rare_buys, shop_buys, env.state.graduated)
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_force_rare() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");

    let mut results: std::collections::BTreeMap<u64, Vec<(bool, bool, f64)>> =
        std::collections::BTreeMap::new();
    for force in [false, true] {
        let mut rng = Lcg::new(99);
        let mut wins = 0;
        let mut left = 0.0;
        let mut buys = 0i32;
        let mut closest = f64::INFINITY;
        let mut shops = 0i32;
        let mut graduated = 0usize;
        let _ = &results;
        for seed in 600..620u64 {
            let (won, l, b, s, g) = run(seed, &policy, &mut rng, force);
            shops += s;
            graduated += usize::from(g);
            results.entry(seed).or_insert_with(Vec::new).push((force, won, 100.0 * l / BOSS50_HP));
            wins += usize::from(won);
            left += l;
            buys += b;
            closest = closest.min(100.0 * l / BOSS50_HP);
        }
        println!(
            "force_shop={force:<5} wins={wins}/20 mean_residue={:>5.1}% closest={closest:>5.2}% rare_buys={buys} shop_buys={shops} graduated={graduated}/20",
            100.0 * (left / 20.0) / BOSS50_HP
        );
    }
    println!("per-seed residue (no shop -> with shop):");
    let (mut better, mut worse) = (0, 0);
    for (seed, rows) in &results {
        if let [(false, _, a), (true, _, b)] = rows.as_slice() {
            let gain = a - b;
            if gain > 0.5 { better += 1; }
            if gain < -0.5 { worse += 1; }
            println!("  seed {seed}: {a:>6.2}% -> {b:>6.2}%  ({gain:+.2}%p)");
        }
    }
    println!("improved {better}/20, worse {worse}/20");
}
