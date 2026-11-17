//! Manual diagnostics, behind one opt-in test target.
//!
//! Every sibling file here was a standalone `tests/diag_*.rs` target. Cargo compiles a test target per
//! file, so the workspace built and linked 64 extra binaries for tests that all carry
//! `#[ignore = "manual diagnostic"]` and never run in `cargo test --workspace`. They are kept
//! (they are the measurements behind the notes and the spell-layer checkpoints) but collected into
//! this single target, which only builds with `--features diagnostic`:
//!
//! ```text
//! cargo test -p or-ordr-core --features diagnostic --test diagnostic -- --ignored --nocapture
//! ```
//!
//! The contract targets (`scenarios`, `citation_parity`, `berserk_spawn_pins`, `bc_contract`,
//! `eval_contract`, `learning_contract`) stay separate and unchanged; nothing here asserts anything
//! the contracts depend on.

mod diag_a00c_parse;
mod diag_army_actives;
mod diag_army_active_carriers;
mod diag_armor_ability_rows;
mod diag_armor_carriers;
mod diag_attacker_resolved;
mod diag_aura_carrier_pools;
mod diag_boss;
mod diag_boss50_hp;
mod diag_cao_auras;
mod diag_chain_abilities;
mod diag_end_round_lane;
mod diag_fortune_ability;
mod diag_fortune_action;
mod diag_fortune_payout;
mod diag_gold;
mod diag_hero_pool;
mod diag_h0ck_paths;
mod diag_lane_row_terms;
mod diag_line_techs;
mod diag_material_sources;
mod diag_pool_aura_reach;
mod diag_pool_auras;
mod diag_pool_inventory;
mod diag_recipe_a1rc;
mod diag_recipe_detail;
mod diag_research;
mod diag_school1_origins;
mod diag_sources;
mod diag_spawn50;
mod diag_state50;
mod diag_tech_fields;
mod diag_unit_specs;
mod diag_uptime;
