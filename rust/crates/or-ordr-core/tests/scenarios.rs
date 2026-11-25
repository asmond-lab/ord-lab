//! Requirement (2): scenario tests that assert the map's **actual numbers**.
//!
//! The Python oracle pins cited map values in its 1,730-test suite; those pins are the evidence
//! that the simulator computes what the map says. This target ports the pins the Rust simulator
//! can check today, grouped by the module they exercise:
//!
//! * [`fusion`] - recipe rows, the `usable()` gate, the 225,000 / 200,000 gold totals, the 25
//!   hex-`fj` rows, `IFCT` inflation, `CHCT`/`SKPT`/`RMAX`.
//! * [`upgrades`] - `war3map.w3q` rows, `next_cost`, `can_research`, the MSF cascades, 28 start
//!   levels, the `A5t` line-tech table.
//! * [`units`] - the `w3u` weapon rows (`h011`/`h05P`/`h08A`), base-SLK rows, armor and A11S curves,
//!   the round/boss id tables.
//! * [`clock`] - `round_seconds`, the per-difficulty line limits, the `.5 s` spawn budget, the
//!   evolution timer (101st `0.02 s` callback) and the 32-member `hQ` pool.
//! * [`nav`] - `alo_roll` draw sequences, KC mana, the round-24 timeout, A0II, the royal proc,
//!   bounty pity, unique dig, and alchemy ingredients in script order.
//! * [`mission`] - the 미션 shop `h07A`'s seven tickets: the w3u/wts rows, the boss stats `YZo`
//!   creates, the 60 s deadline with its 0.5 s poll, the five researches that open the shop, and
//!   the rewards the handlers pay.
//!
//! Every map-dependent test skips with a message when the unpack (`waves/`) is absent, like
//! `citation_parity.rs`; set `ORDR_UNPACK` to point at an unpack elsewhere. Each assertion names
//! its source: `war3map-recovered.j:LINE`, a `war3map.w3q`/`w3u` rawcode + field, or the Python
//! test it was ported from.

#[path = "scenarios/a0ii.rs"]
mod a0ii;
#[path = "scenarios/alchemy.rs"]
mod alchemy;
#[path = "scenarios/audit_catalog.rs"]
mod audit_catalog;
#[path = "scenarios/autonomous_actions.rs"]
mod autonomous_actions;
#[path = "scenarios/berry.rs"]
mod berry;
#[path = "scenarios/bounty.rs"]
mod bounty;
#[path = "scenarios/carbon_parity.rs"]
mod carbon_parity;
#[path = "scenarios/clock.rs"]
mod clock;
#[path = "scenarios/entity.rs"]
mod entity;
#[path = "scenarios/fusion.rs"]
mod fusion;
#[path = "scenarios/hidden.rs"]
mod hidden;
#[path = "scenarios/item_flags.rs"]
mod item_flags;
#[path = "scenarios/kc_cast.rs"]
mod kc_cast;
#[path = "scenarios/kc_casts.rs"]
mod kc_casts;
#[path = "scenarios/mission.rs"]
mod mission;
#[path = "scenarios/nav.rs"]
mod nav;
#[path = "scenarios/pathing.rs"]
mod pathing;
#[path = "scenarios/quest.rs"]
mod quest;
#[path = "scenarios/quest_swap.rs"]
mod quest_swap;
#[path = "scenarios/resources.rs"]
mod resources;
#[path = "scenarios/story.rs"]
mod story;
#[path = "scenarios/story_combat.rs"]
mod story_combat;
#[path = "scenarios/story_rewards.rs"]
mod story_rewards;
#[path = "scenarios/traits.rs"]
mod traits;
#[path = "scenarios/unique_dig.rs"]
mod unique_dig;
#[path = "scenarios/units.rs"]
mod units;
#[path = "scenarios/upgrades.rs"]
mod upgrades;
#[path = "scenarios/wave4_economy.rs"]
mod wave4_economy;
#[path = "scenarios/wave4_fusion_lab.rs"]
mod wave4_fusion_lab;
#[path = "scenarios/wave4_kc_traits.rs"]
mod wave4_kc_traits;
#[path = "scenarios/wildcard.rs"]
mod wildcard;
#[path = "scenarios/wiring.rs"]
mod wiring;
