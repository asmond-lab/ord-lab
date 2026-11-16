//! The environment surface: observation, action mask and action dispatch.
//!
//! Actions keep the oracle's token vocabulary because the diff harness and the learner's feature
//! schema both consume those strings. `move_to` does not exist in the live tree: the move family
//! is `move:<uid>:<entry|exit|oc|start>` (`env.py:345`), and [`Action::from_token`] rejects
//! `move_to` exactly like the oracle has no such handler.
//!
//! The autonomous profile additionally exposes the three player-issued order tokens
//! `attack:<x>:<y>`, `patrol:<x>:<y>` and `smart:<x>:<y>`. Only their movement component is
//! modelled: one army station walks a straight line at the slowest mobile `umvs`. They are absent
//! from the compat mask, whose golden layers stay byte-identical.
//!
//! Every handler below ports its `env._step_impl` branch, including the RNG draw order. The
//! parity path (compat/legacy/round, mode off) exercises only `advance`, `fuse`, `buy_supply`,
//! `buy_h0ax` and `gamble`; a handler that changes any of those paths breaks `golden-episodes`.
//!
//! # Layout
//!
//! One file per rule family. The split is mechanical: every line of the old single file
//! lives in exactly one part, and this facade re-exports each part so every
//! `crate::env::X` path a caller already used still resolves.
//!
//! * [`action`] - The action vocabulary: the oracle's token strings, the three autonomous order
//!   tokens, [`Action`]'s parser and canonical token, and the error a bad token returns.
//! * [`observe`] - What the environment shows and gates: [`Observation`], [`UnitObs`], the mask
//!   shape, and the [`EpisodeEnv`] wrapper whose `state` the step mutates.
//! * [`shop`] - The in-round shop draws: the sell table (wisps and lumber), recycle, the rare shop,
//!   the two fortune tickets, and the three single-item buys.
//! * [`events`] - The one-shot map events: search, the glyph channel, the ascension, the story
//!   attack, the archaeologist, the unique dig, the stomp, the KC casts, dig, the treasure box, and
//!   the item effects.
//! * [`quests`] - The quest, exchange, and trait-token handlers, with the quest table they read.
//! * [`navi`] - Hero copies and navigation: the six hero-copy handlers, `navigate`, and the
//!   top-tier ability refresh.
//! * [`gamble`] - The isekai gamble, the high-shop draw it feeds, and the miss table that decides
//!   what a failed pull pays.
//! * [`fuse`] - Fusion: the recipe gates, the greedy order, `fuse_one`, and the counters it
//!   increments.
//! * [`mask`] - The action mask: `build_mask_with`, the per-family gates, and the availability
//!   lists the policy reads.
//! * [`step`] - The step itself: research, shaping potential, and `apply_action_with`'s token
//!   dispatch.
//! * [`subsystems`] - The berry, warehouse, alchemy, and hidden subsystems the step reaches.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::episode::{
    advance, gamble_pick, high_gamble, roll_h0ax, supply_pick, DataAura, EpisodeConfig,
    EpisodeState, EpisodeStatus, StepOutcome,
};
use crate::lane::LaneSpawn;
use crate::quest::QuestState;
use crate::rng::mto_from_oi;
use crate::traits::{self, TraitTrack};
use crate::unit::{Attacker, UnitId};

mod action;
mod observe;
mod shop;
mod events;
mod quests;
mod navi;
mod gamble;
mod fuse;
mod mask;
mod step;
mod subsystems;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod handler_tests;

// The public surface of the old single module, unchanged: a part's `pub` item is reachable
// at this path exactly as before.
pub use action::*;
pub use observe::*;
pub(crate) use shop::*;
pub use events::*;
pub(crate) use quests::*;
pub(crate) use navi::*;
pub(crate) use gamble::*;
pub use fuse::*;
pub use mask::*;
pub use step::*;
pub(crate) use subsystems::*;

/// The fidelity profile this core's episode lane models, and the exact scope it does NOT cover.
///
/// The profile is `autonomous`: the run really does use `control_mode="policy"` with
/// `auto_research`/`auto_shop` off, `wisp_track="held"`, a dealt quest state on the shared OI, and
/// the per-action keys the oracle emits (`select_wisp:<raw>`, `recycle:<uid>`, `quest_swap:<slot>`,
/// `fuse:<ability>`, `research:<id>`). `EpisodeConfig::validate` enforces that contract.
///
/// The CLI reports this string in every log so a reader can tell what ran. What it must NOT do is
/// claim the profile is complete: [`MODELLED_SCOPE_GAPS`] names the subsystems that are still absent,
/// and `audit::require_eval_ready` refuses training until those families reach `Full`.
pub const IMPLEMENTED_PROFILE: &str = "autonomous";

/// Subsystems an `autonomous` run does not yet model. Not a gate (the audit catalog is), only the
/// short list a log reader needs so `IMPLEMENTED_PROFILE` is never read as "complete".
///
/// `Wait` refuses explicitly. `wait` has no event clock: the map advances to the next
/// cast/cooldown event and that clock event set is not ported, so a wait would invent semantics.
/// `Move` and `Stop` are accepted. They are not equivalent: `Stop` clears `army_order`, so the
/// `army_xy` anchor stops advancing and every gate that reads it (`parse_glyph_admitted` :825 below,
/// the treasure search at `hidden::treasure_walk`, the stomp radius at `stun_army`) sees the halt.
/// `Move` writes only `Attacker::position`, and no episode number reads a per-unit position - every
/// positional rule is measured from the single `army_xy` anchor - so a `move` changes no outcome.
/// Three `attack`/`patrol`/`smart` move one army anchor on the oracle's straight-line geometry, not
/// WC3 terrain pathing (`pathing` shows the story legs do not all connect on the map's walk-ok
/// grid).
/// Story payouts are complete: `pay_story_reward` pays the `all` payload, the contribution
/// threshold, MVP, item rolls, `IUt` and `h05Y`.
pub const MODELLED_SCOPE_GAPS: [&str; 3] = [
    "event clock (wait refuses)",
    "spatial world (move writes only a per-unit station that nothing reads; stop halts the army anchor, which is modelled; attack/patrol/smart walk one army anchor on straight lines at the slowest umvs, not terrain pathing)",
    "action families still below Full (see audit)",
];
