//! Diagnostic: where the gold goes on a winning normal run versus a losing one.
//!
//! Measured on `logs/norm_n16_100.jsonl`: every one of the 18 wins ends with 4,921..5,515 gold and
//! every one of the 82 losses ends with 1,356 or less, with the same fusion counts (80 vs 82) and
//! the same army size. The win/loss split therefore is not about doing more fusions; it is about a
//! 5,000-gold reservation for the `A00C` recipe surviving until it can be spent. This prints the
//! gold balance, the recipe availability and the carried `h023`/`h0CK` at every round boundary for
//! one win seed and one loss seed, so the difference can be attributed to a round rather than to
//! the end-state totals alone.

use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeState};
use or_ordr_core::env::{Action, ActionKind};

fn held(state: &EpisodeState, raw: &str) -> usize {
    state.army.units.iter().filter(|u| u.raw == raw).count()
}

fn seed_win_loss() -> (u64, u64) {
    let (mut win, mut loss) = (0u64, 0u64);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../logs/norm_n16_100.jsonl");
    if let Ok(text) = std::fs::read_to_string(path) {
        for line in text.lines() {
            let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            if value.get("kind").and_then(|v| v.as_str()) != Some("episode") {
                continue;
            }
            let seed = value.get("seed").and_then(|v| v.as_u64()).unwrap_or(0);
            let won = value.get("win").and_then(|v| v.as_bool()).unwrap_or(false);
            if won && win == 0 {
                win = seed;
            }
            if !won && loss == 0 {
                loss = seed;
            }
        }
    }
    (win, loss)
}

#[test]
#[ignore = "manual diagnostic; run with --ignored"]
fn diag_gold_flow() {
    let (win_seed, loss_seed) = seed_win_loss();
    println!("win seed {win_seed} / loss seed {loss_seed}");
    for (tag, seed) in [("WIN", win_seed), ("LOSS", loss_seed)] {
        if seed == 0 {
            println!("{tag}: no seed found in the log");
            continue;
        }
        println!("\n=== {tag} seed {seed} ===");
        let mut state = EpisodeState::new(EpisodeConfig {
            difficulty: Difficulty::Normal,
            max_rounds: 66,
            ..EpisodeConfig::default()
        });
        state.reset(seed);
        let mut last_round = 0;
        for step in 0..2_000u32 {
            if state.terminated() {
                break;
            }
            let gold = state.gold;
            let wood = state.lumber;
            let h023 = held(&state, "h023");
            let h0ck = held(&state, "h0CK");
            if state.round != last_round {
                println!(
                    "  step {step:>4} round {:>2} gold {gold:>5} wood {wood:>3} h023 {h023} h0CK {h0ck} line {}",
                    state.round,
                    state.line.len()
                );
                last_round = state.round;
            }
            let action = Action {
                token: "advance".to_owned(),
                kind: ActionKind::Advance,
            };
            let _ = state.step(&action);
        }
    }
}
