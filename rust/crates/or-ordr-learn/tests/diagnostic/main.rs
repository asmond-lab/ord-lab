//! Manual diagnostics, behind one opt-in test target.
//!
//! Every sibling file here was a standalone `tests/diag_*.rs` target. Cargo compiles a test target per
//! file, so the workspace built and linked 64 extra binaries for tests that all carry
//! `#[ignore = "manual diagnostic"]` and never run in `cargo test --workspace`. They are kept
//! (they are the measurements behind the notes and the spell-layer checkpoints) but collected into
//! this single target, which only builds with `--features diagnostic`:
//!
//! ```text
//! cargo test -p or-ordr-learn --features diagnostic --test diagnostic -- --ignored --nocapture
//! ```
//!
//! The contract targets (`scenarios`, `citation_parity`, `berserk_spawn_pins`, `bc_contract`,
//! `eval_contract`, `learning_contract`) stay separate and unchanged; nothing here asserts anything
//! the contracts depend on.

mod diag_a00c_availability;
mod diag_a00c_materials;
mod diag_a01a_materials;
mod diag_a12c_materials;
mod diag_a12c_reach;
mod diag_army_armor;
mod diag_aura_carriers;
mod diag_aura_damage;
mod diag_boss20;
mod diag_boss_damage;
mod diag_boss_rounds;
mod diag_buy_choices;
mod diag_chosen;
mod diag_collapse;
mod diag_collapse_price;
mod diag_cycle_materials;
mod diag_force_rare;
mod diag_gold_flow;
mod diag_gold_flow_rounds;
mod diag_gold_policy_trace;
mod diag_h023_route;
mod diag_h0az_legal;
mod diag_h0ck_chain;
mod diag_h0ck_policy_trace;
mod diag_h0ck_route;
mod diag_levels;
mod diag_miss_gain_scan;
mod diag_miss_gain_signal;
mod diag_round50;
mod diag_select_wisp_offer;
mod diag_shop_cadence;
mod diag_strict_vs_win;
mod diag_wisp_actions;
mod diag_wisp_pending;
