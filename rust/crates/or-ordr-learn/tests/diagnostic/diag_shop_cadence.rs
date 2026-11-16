//! Is there a shop cadence better than "gamble every legal tick"?
//!
//! Forcing `buy_h0az` whenever legal reached `graduated` in 20/20 runs and cut the mean round-50
//! residue from 14.6% to 10.5%, but it spent 365 gambles and made 4 of 20 seeds worse. The cap fires
//! at 35,000 gross winnings, so the question is how many gambles per run actually maximise the win
//! count rather than the graduation rate.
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

fn run(seed: u64, policy: &LinearSoftmaxPolicy, rng: &mut Lcg, gambles: u32, rares: u32) -> (bool, f64) {
    let mut env = EpisodeEnv::new(order_config(seed));
    Sim::reset(&mut env, seed);
    let mut shop_buys = 0u32;
    let mut rare_buys = 0u32;
    for _ in 0..12_000 {
        let legal: Vec<ActionId> = Sim::legal_actions(&mut env);
        if legal.is_empty() {
            break;
        }
        let forced = legal
            .iter()
            .position(|a| a.as_str() == "buy_h0az")
            .filter(|_| shop_buys < gambles)
            .or_else(|| {
                legal
                    .iter()
                    .position(|a| a.as_str() == "buy_rare")
                    .filter(|_| rare_buys < rares && env.state.gold >= 5000)
            });
        let token = if let Some(index) = forced {
            let token = legal[index].clone();
            if token.as_str() == "buy_h0az" {
                shop_buys += 1;
            } else {
                rare_buys += 1;
            }
            token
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
        let step = Sim::step(&mut env, token);
        if step.done {
            let left = env.state.boss_hp_left.unwrap_or(0.0).max(0.0);
            return (step.info.won, left);
        }
    }
    (false, env.state.boss_hp_left.unwrap_or(0.0).max(0.0))
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_shop_cadence() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");

    for (gambles, rares) in [
        (0u32, 0u32),
        (19, 0),
        (19, 4),
        (25, 6),
        (40, 10),
        (1000, 1000),
    ] {
        let mut rng = Lcg::new(99);
        let mut wins = 0;
        let mut left = 0.0;
        let mut closest = f64::INFINITY;
        for seed in 600..640u64 {
            let (won, l) = run(seed, &policy, &mut rng, gambles, rares);
            wins += usize::from(won);
            left += l;
            closest = closest.min(100.0 * l / BOSS50_HP);
        }
        println!(
            "gambles={gambles:<5} rares={rares:<5} wins={wins:>2}/40 mean_residue={:>5.2}% closest={closest:>5.2}%",
            100.0 * (left / 40.0) / BOSS50_HP
        );
    }
}
