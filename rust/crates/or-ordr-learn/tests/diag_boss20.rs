//! Does a trained policy kill the round-20 boss (`o01W`), the only site that sets `have_r00h`?
//!
//! `boss_reward` maps `o01W` to `(1500, 2, Some("R00H"))` and `episode.rs:5118` gates level 13+ of
//! every `req13` upgrade on that flag, so the 20-round boss is the entire route to `R000` level 13+
//! (+7,250 attack per level, cap 21). This probe reports, per boss round, whether the boss died and
//! how much of its bar was left, on the eval's own argmax selection.
use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{ActionId, LinearSoftmaxPolicy};
use or_ordr_learn::sim::{Lcg, Sim};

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

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_boss20() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notes/ck_norm10.json");
    let text = std::fs::read_to_string(&path).expect("policy file");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("policy");

    let mut rng = Lcg::new(99);
    let mut had_r00h = 0usize;
    let mut wins = 0usize;
    let mut boss20_line: Vec<String> = Vec::new();
    let seeds: Vec<u64> = (600..620u64).collect();

    for seed in seeds.iter().copied() {
        let mut env = EpisodeEnv::new(order_config(seed));
        Sim::reset(&mut env, seed);
        let mut seen_round20 = false;
        let mut max_round = 0u32;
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
            let (_index, _, probs) = policy.sample(&phis, rng.next_f64()).expect("sample");
            let best = probs
                .iter()
                .enumerate()
                .fold((0usize, f64::NEG_INFINITY), |acc, (i, p)| {
                    if *p > acc.1 { (i, *p) } else { acc }
                })
                .0;
            let step = Sim::step(&mut env, legal[best].clone());
            max_round = max_round.max(env.state.round);
            if !seen_round20 && env.state.round > 20 {
                seen_round20 = true;
                let left = env.state.boss_hp_left.unwrap_or(f64::NAN);
                let max_hp = env.state.boss_max_hp;
                boss20_line.push(format!(
                    "seed {seed}: boss_hp_left={left:.0}/{max_hp:.0} ({}%)",
                    if max_hp > 0.0 {
                        format!("{:.0}", 100.0 * left / max_hp)
                    } else {
                        "n/a".to_owned()
                    }
                ));
            }
            if step.done {
                wins += usize::from(step.info.won);
                break;
            }
        }
        if env.state.have_r00h {
            had_r00h += 1;
        }
        let _ = max_round;
    }

    println!("wins={wins}/20  had_r00h={had_r00h}/20");
    for line in &boss20_line {
        println!("  {line}");
    }
}
