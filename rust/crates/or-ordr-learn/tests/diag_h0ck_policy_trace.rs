use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_learn::linear::{feature_vector, LinearSoftmaxPolicy};
use or_ordr_learn::sim::Sim;

fn normal_config(seed: u64) -> EpisodeConfig {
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
fn check_h0ck_under_normal_config() {
    let text = std::fs::read_to_string("C:/Users/123/OmO Projects/ord-lab/rust/notes/ck_norm13.json")
        .expect("policy");
    let policy = LinearSoftmaxPolicy::from_json(&text).expect("parse");
    for seed in [646u64, 650, 600] {
        let mut sim = EpisodeEnv::new(normal_config(seed));
        Sim::reset(&mut sim, seed);
        let mut guard = 0;
        let mut ever_events: Vec<String> = Vec::new();
        let mut previous: Vec<String> =
            sim.state.army.units.iter().map(|u| u.raw.clone()).collect();
        while !sim.state.terminated() && guard < 900 {
            guard += 1;
            let observation = Sim::observe(&mut sim);
            let actions = Sim::legal_actions(&mut sim);
            if actions.is_empty() {
                break;
            }
            let phis: Vec<Vec<f64>> = actions
                .iter()
                .map(|action| feature_vector(&observation, action).to_vec())
                .collect();
            let pick = policy.act_argmax(&phis).expect("argmax");
            let token = actions[pick].as_str().to_owned();
            let before_round = sim.state.round;
            let before_wood = sim.state.lumber;
            Sim::step(&mut sim, actions[pick].clone());
            let now: Vec<String> = sim.state.army.units.iter().map(|u| u.raw.clone()).collect();
            let mut prev = previous.clone();
            let mut added = Vec::new();
            for raw in &now {
                if let Some(index) = prev.iter().position(|p| p == raw) {
                    prev.remove(index);
                } else {
                    added.push(raw.clone());
                }
            }
            if added.iter().any(|r| r == "h023") {
                println!(
                    "  seed {seed} H023 ADDED round {before_round} action={token} wood={} added={added:?}",
                    sim.state.lumber
                );
            }
            if added.iter().any(|r| r == "h0CK") {
                ever_events.push(format!(
                    "round {before_round} wood_before={before_wood} action={token} added={added:?}"
                ));
            }
            previous = now;
        }
        println!(
            "seed {seed}: steps={guard} round={} lost={} gold={} wood={} h0CK_events={:?}",
            sim.state.round,
            sim.state.lost,
            sim.state.gold,
            sim.state.lumber,
            ever_events
        );
    }
}
