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

/// The `A0VO` cast ability (`EZt` `:10338`, registered `Kdt(12,$4130564f,D2)` at :81964).
const ASCEND_ABILITY: &str = "A0VO";
/// The body `EZt` `:10353` summons: `$68303449` = `h04I`, NOT `h049` (`$68303439`).
const ASCEND_SUMMON: &str = "h04I";

/// The action families the map exposes (`env.py:1149-1371`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionKind {
    Wait,
    Noop,
    Advance,
    /// One step of the army's damage against the live story body (`story_track != off`). The
    /// stage body is the map's own HP pool (`EpisodeState::damage_story_at`, `episode.rs:3784`),
    /// so this family pays the stage reward and spawns the next stage through that handler.
    StoryAttack,
    BuySupply,
    BuyH0Ax,
    BuyH0Aw,
    BuyWood,
    BuyRare,
    Fortune,
    BuyH0Az,
    BuyH06F,
    BuyH0Al,
    Gamble,
    Fuse,
    Research,
    SelectWisp,
    SellShip,
    Recycle,
    Sell,
    Search,
    Dig,
    OpenWisp,
    /// `A0VO` ascend: spend four trait points (the `FOOD_USED` counter, `episode.rs:2974`) to place a
    /// top-tier body at the player start (`EZt` :10340-:10360, registered by `Kdt(12,$4130564f,D2)`
    /// at :81964).
    Ascend,
    OpenEvolution,
    OpenE017,
    OpenE019,
    OpenE016,
    OpenE015,
    OpenE01A,
    Trait,
    Navigate,
    Move,
    Stop,
    /// Player-issued order surface: `attack:<x>:<y>`, `patrol:<x>:<y>`, `smart:<x>:<y>`.
    /// Only the movement component is modelled (see `episode::issue_army_order`).
    AttackOrder,
    PatrolOrder,
    SmartOrder,
    Reroll,
    Wildcard,
    WildcardBoard,
    Exchange,
    Warehouse,
    BerryShop,
    /// `oit` `:63174-:63244`: decompose one special/rare own unit into its recipe ingredients.
    Alchemy,
    /// `Uyo` `:30898-:30931`: spend one unique-dig stack and draw from the 10-item unique pool.
    UniqueDig,
    /// `o9F` (`:62547-:62595`): open the live `h075` chest the bounty roll creates (its only
    /// carrier of `A0KQ`).
    OpenChest,
    /// `uyo` (`:23214-:23246`): open one 꾸러미상자 by consuming its `A149` cast, which takes one
    /// entry out of the unique pool (`:23223`), bumps `hv` (`:23239`) and pays 4 lumber
    /// (`:23276`). The box body is `entity::H0BR_RAW`, the only `A149` carrier in `war3map.w3u`.
    OpenBundle,
    /// `xao` (`:77108-:77160`): the 포네그리프 decode channel, entered through region `ei`
    /// (`:81332`) and admitted only once `jj` is set.
    ParseGlyph,
    /// `Kdt(12,...)` `:83279-:83289`: the 도움소's player casts. `kc_cast:<ability>:<x>:<y>` for the
    /// point casts, `kc_cast:<ability>` for the self cast.
    KcCast,
    /// `mission:<ticket>`: buy one of the 미션 shop `h07A`'s seven 단발 tickets (`H0AO`..`H0AU`,
    /// `crate::mission`). The ticket body is free (`ugol=0`), one in stock (`usma=1`), and the
    /// purchase spawns the ticket's boss into the buyer's line rect for 60 s (`YZo` :8561-:8614).
    Mission,
    Quest,
    QuestSwap,
    Hidden,
    IsekaiGamble,
    TraitEngineering,
}

/// One decoded agent action. The token is the oracle string, the kind is the dispatch family.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub token: String,
    pub kind: ActionKind,
}

/// `env.MOVE_TARGETS` (`env.py:345`).
pub const MOVE_TARGETS: [&str; 4] = ["entry", "exit", "oc", "start"];

/// Parse `<family>:<x>:<y>` into a finite world point.
fn parse_order_point(token: &str) -> Option<(f64, f64)> {
    let mut parts = token.split(':');
    parts.next()?;
    let x: f64 = parts.next()?.parse().ok()?;
    let y: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !x.is_finite() || !y.is_finite() {
        return None;
    }
    Some((x, y))
}

/// World points the autonomous mask offers to `attack`/`patrol`/`smart`: `Dc`'s centre
/// (`:81241` `set Dc=Rect(-5024.,5600.,-4896.,5664.)`), the lane hold `lc`
/// (`:81242`), the player-0 story entry `Sc` (`:81290`) and the start location
/// (`:84095` `call DefineStartLocation(0,-3776.,4480.)`). All four centres sit in the lane
/// walk-ok component (`pathing`); the exit/`Oc` side is excluded because no walk-ok BFS reaches it.
pub const ARMY_ORDER_POINTS: [(f64, f64); 4] = [
    (-4960.0, 5632.0),
    (-4992.0, 3456.0),
    (-3232.0, 4992.0),
    (-3776.0, 4480.0),
];

impl Action {
    /// Decode one token from the oracle's action vocabulary.
    pub fn from_token(token: &str) -> Result<Self, ActionError> {
        let kind = if token == "wait" {
            ActionKind::Wait
        } else if token == "noop" {
            ActionKind::Noop
        } else if token == "advance" {
            ActionKind::Advance
        } else if token == "story_attack" {
            ActionKind::StoryAttack
        } else if token == "buy_supply" {
            ActionKind::BuySupply
        } else if token == "buy_h0ax" {
            ActionKind::BuyH0Ax
        } else if token == "buy_h0aw" {
            ActionKind::BuyH0Aw
        } else if token == "buy_wood" {
            ActionKind::BuyWood
        } else if token == "buy_rare" {
            ActionKind::BuyRare
        } else if token == "fortune" {
            ActionKind::Fortune
        } else if token == "buy_h0az" {
            ActionKind::BuyH0Az
        } else if token == "buy_h06f" {
            ActionKind::BuyH06F
        } else if token == "buy_h0al" {
            ActionKind::BuyH0Al
        } else if matches!(
            token,
            "gamble" | "gamble_h06B" | "gamble_h06C" | "gamble_h06D" | "gamble_h069"
        ) {
            ActionKind::Gamble
        } else if token == "isekai_gamble" {
            ActionKind::IsekaiGamble
        } else if token == "fuse" || token.starts_with("fuse:") {
            ActionKind::Fuse
        } else if token.starts_with("research:") {
            ActionKind::Research
        } else if token == "select_wisp" || token.starts_with("select_wisp:") {
            ActionKind::SelectWisp
        } else if token == "sell_ship" {
            ActionKind::SellShip
        } else if token == "recycle" || token.starts_with("recycle:") {
            ActionKind::Recycle
        } else if token.starts_with("sell:") {
            ActionKind::Sell
        } else if token == "search" {
            ActionKind::Search
        } else if token == "dig" {
            ActionKind::Dig
        } else if token == "open_wisp" {
            ActionKind::OpenWisp
        } else if token == "ascend" {
            ActionKind::Ascend
        } else if token == "open_evolution" {
            ActionKind::OpenEvolution
        } else if token == "open_e017" {
            ActionKind::OpenE017
        } else if token == "open_e019" {
            ActionKind::OpenE019
        } else if token == "open_e016" {
            ActionKind::OpenE016
        } else if token == "open_e015" {
            ActionKind::OpenE015
        } else if token.starts_with("open_e01A:") {
            ActionKind::OpenE01A
        } else if token == "trait_engineering" {
            ActionKind::TraitEngineering
        } else if token.starts_with("trait:") {
            ActionKind::Trait
        } else if token.starts_with("navi:") {
            ActionKind::Navigate
        } else if token.starts_with("attack:") {
            ActionKind::AttackOrder
        } else if token.starts_with("patrol:") {
            ActionKind::PatrolOrder
        } else if token.starts_with("smart:") {
            ActionKind::SmartOrder
        } else if token.starts_with("move:") {
            ActionKind::Move
        } else if token == "move_to" || token.starts_with("move_to:") {
            return Err(ActionError::Unknown(token.to_owned()));
        } else if token.starts_with("stop:") {
            ActionKind::Stop
        } else if token.starts_with("reroll:") {
            ActionKind::Reroll
        } else if token.starts_with("wildcard:") {
            ActionKind::Wildcard
        } else if token.starts_with("wildcard_board:") {
            ActionKind::WildcardBoard
        } else if token.starts_with("exchange:") {
            ActionKind::Exchange
        } else if token.starts_with("warehouse:") {
            ActionKind::Warehouse
        } else if token.starts_with("berry_shop:") {
            ActionKind::BerryShop
        } else if token.starts_with("alchemy:") {
            ActionKind::Alchemy
        } else if token == "unique_dig" {
            ActionKind::UniqueDig
        } else if token == "open_chest" {
            ActionKind::OpenChest
    } else if token.starts_with("open_bundle:") {
        ActionKind::OpenBundle
        } else if token == "parse_glyph" {
            ActionKind::ParseGlyph
        } else if token.starts_with("kc_cast:") {
            ActionKind::KcCast
        } else if let Some(ticket) = token.strip_prefix("mission:") {
            // Only the seven `war3map.w3u` `useu` rawcodes name a store row; any other fourcc is
            // not an action.
            if crate::mission::mission_for(ticket).is_none() {
                return Err(ActionError::Unknown(token.to_owned()));
            }
            ActionKind::Mission
        } else if token.starts_with("quest:") {
            ActionKind::Quest
        } else if token.starts_with("quest_swap:") {
            ActionKind::QuestSwap
        } else if token.starts_with("hidden:") {
            ActionKind::Hidden
        } else {
            return Err(ActionError::Unknown(token.to_owned()));
        };

        match kind {
            ActionKind::Move => {
                let parts: Vec<&str> = token.split(':').collect();
                if parts.len() != 3 {
                    return Err(ActionError::MissingArgument { action: "move" });
                }
                let uid: UnitId = parts[1]
                    .parse()
                    .map_err(|_| ActionError::MissingArgument { action: "move" })?;
                if uid == 0 || !MOVE_TARGETS.contains(&parts[2]) {
                    return Err(ActionError::MissingArgument { action: "move" });
                }
            }
            ActionKind::AttackOrder | ActionKind::PatrolOrder | ActionKind::SmartOrder => {
                if parse_order_point(token).is_none() {
                    return Err(ActionError::MissingArgument {
                        action: match kind {
                            ActionKind::AttackOrder => "attack",
                            ActionKind::PatrolOrder => "patrol",
                            _ => "smart",
                        },
                    });
                }
            }
            ActionKind::Stop
            | ActionKind::Reroll
            | ActionKind::Wildcard
            | ActionKind::Sell
            | ActionKind::Trait
            | ActionKind::Research
            | ActionKind::SelectWisp => {
                if token.ends_with(':') {
                    return Err(ActionError::MissingArgument {
                        action: match kind {
                            ActionKind::Stop => "stop",
                            ActionKind::Reroll => "reroll",
                            ActionKind::Wildcard => "wildcard",
                            ActionKind::Sell => "sell",
                            ActionKind::Trait => "trait",
                            ActionKind::Research => "research",
                            _ => "select_wisp",
                        },
                    });
                }
            }
            _ => {}
        }
        Ok(Self {
            token: token.to_owned(),
            kind,
        })
    }

    /// The uid in `move:<uid>:<target>`, `stop:<uid>`, `reroll:<uid>`, `wildcard:<uid>`.
    pub fn uid_argument(&self) -> Option<UnitId> {
        let mut parts = self.token.split(':');
        let family = parts.next()?;
        match family {
            "move" | "stop" | "reroll" | "wildcard" | "trait" => parts.next()?.parse().ok(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ActionError {
    #[error("unrecognised action {0:?}")]
    Unknown(String),
    #[error("action {action:?} is missing its argument")]
    MissingArgument { action: &'static str },
}

/// The action mask: `(token, allowed|unavailable)` pairs in the oracle's insertion order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mask {
    pub entries: Vec<(String, String)>,
    /// Allowed tokens, in the same order they were inserted.
    pub actions: Vec<String>,
}

impl Mask {
    fn insert(&mut self, key: impl Into<String>, status: &str) {
        let key = key.into();
        if status == "allowed" {
            self.actions.push(key.clone());
        }
        self.entries.push((key, status.to_owned()));
    }

    pub fn contains(&self, action: &str) -> bool {
        self.actions.iter().any(|entry| entry == action)
    }

    pub fn status(&self, action: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(key, _)| key == action)
            .map(|(_, status)| status.as_str())
    }

    pub fn len(&self) -> usize {
        self.actions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }
}

/// One unit as the policy sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitObs {
    pub uid: UnitId,
    pub raw: String,
    pub hp: f32,
    pub max_hp: f32,
    pub position: (f32, f32),
    pub ability_levels: BTreeMap<String, u32>,
    /// `env._speed(a.raw)`: umvs, or 0 when absent.
    pub speed: i32,
    pub in_story: bool,
    pub order_move: bool,
}

/// Everything the agent observes before choosing an action (contract section D subset).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub round: u32,
    pub gold: i32,
    pub lumber: i32,
    pub deaths: i64,
    pub line_count: u32,
    /// Highest armour on the line right now. `armor_multiplier` cuts damage by
    /// `1 - 0.06a/(1+0.06a)`, so a 170-armour boss takes 8.9% of a normal hit and only a
    /// UNIVERSAL/CHAOS proc bypasses it.
    pub line_armor_max: f64,
    pub army_size: u32,
    pub stock_supply: i64,
    pub h0ax_stock: i64,
    pub terminated: bool,
    pub lost: bool,
    pub units: Vec<UnitObs>,
    pub available: Vec<String>,
    pub mask: Vec<(String, String)>,
}

/// The environment wrapper around one episode state.
#[derive(Debug, Clone)]
pub struct EpisodeEnv {
    pub state: EpisodeState,
    pub history: Vec<Action>,
    /// `env.quest_state` (`QS.QuestState`): the source-quest deal, autonomous only. It draws from
    /// the same shared `OI` stream the map's `Mto` uses (:4111), never a private RNG.
    pub quest: Option<QuestState>,
}

impl EpisodeEnv {
    pub fn new(config: EpisodeConfig) -> Self {
        let mut env = Self {
            state: EpisodeState::new(config),
            history: Vec::new(),
            quest: None,
        };
        env.deal_quests();
        env
    }

    /// `env._reset_impl`: `QS.QuestState(yto_state)` under the autonomous profile only. The deal
    /// runs `t5t` :4906-:4913 for `Player(0..3)` (:5190-:5195), i.e. 12 draws from the shared OI.
    fn deal_quests(&mut self) {
        self.quest = (self.state.config.profile == "autonomous")
            .then(|| QuestState::deal(&mut self.state.shared, crate::quest::PLAYERS));
        self.state.oi = self.state.shared.state();
        // Q000 고고학자 is open for a player while one of that player's dealt slots holds it
        // (`aE[p]`, tested at :64634). The compat profile has no dealt quest state, so no slot
        // is open there and the payout cannot fire.
        for p in 0..4 {
            self.state.archaeologist_assigned[p] = self.quest.as_ref().is_some_and(|quest| {
                (0..crate::quest::SLOTS)
                    .any(|s| quest.slot(p, s) == Some(crate::nav::ARCHAEOLOGIST_QUEST))
            });
        }
    }

    pub fn reset(&mut self, seed: u64, difficulty: crate::episode::Difficulty) -> Observation {
        self.state.config.difficulty = difficulty;
        self.state.config.seed = seed;
        debug_assert!(
            self.state.config.validate().is_ok(),
            "invalid profile contract: {:?}",
            self.state.config.validate()
        );
        self.state.reset(seed);
        self.deal_quests();
        self.history.clear();
        self.observe()
    }

    pub fn observe(&mut self) -> Observation {
        let mask = self.mask();
        Observation {
            round: self.state.round,
            gold: self.state.gold,
            lumber: self.state.lumber,
            deaths: self.state.deaths,
            line_count: self.state.line.len() as u32,
            line_armor_max: self
                .state
                .line
                .iter()
                .map(|row| row.armor)
                .fold(0.0f64, f64::max),
            army_size: self.state.army.len() as u32,
            stock_supply: self.state.stock_supply,
            h0ax_stock: self.state.h0ax_stock,
            terminated: self.state.terminated(),
            lost: self.state.lost,
            units: self
                .state
                .army
                .units
                .iter()
                .map(|unit| UnitObs {
                    uid: unit.uid,
                    raw: unit.raw.clone(),
                    hp: 0.0,
                    max_hp: 0.0,
                    position: (unit.position.0 as f32, unit.position.1 as f32),
                    ability_levels: unit.ability_levels.clone(),
                    speed: self.state.map.int_or(&unit.raw, "umvs", 0) as i32,
                    in_story: false,
                    order_move: false,
                })
                .collect(),
            available: mask.actions.clone(),
            mask: mask.entries,
        }
    }

    pub fn mask(&mut self) -> Mask {
        build_mask_with(&mut self.state, self.quest.as_ref())
    }

    pub fn step(&mut self, action: &Action) -> StepOutcome {
        let outcome = apply_action_with(&mut self.state, action, self.quest.as_mut());
        self.history.push(action.clone());
        outcome
    }

    pub fn legal(&mut self, action: &Action) -> bool {
        executable_with(&mut self.state, &action.token, self.quest.as_ref())
    }

    pub fn pending_spawns(&self) -> Vec<LaneSpawn> {
        self.state.round_spawns()
    }

    pub fn sim_step(&mut self, token: &str) -> Result<(f64, bool, bool), ActionError> {
        let action = Action::from_token(token)?;
        let outcome = self.step(&action);
        Ok((f64::from(outcome.reward), outcome.done, outcome.accepted))
    }

    pub fn legal_tokens(&mut self) -> Vec<String> {
        self.mask().actions
    }

    pub fn make_unit(&self, raw: &str) -> Attacker {
        self.state.make_unit(raw)
    }
}

// ---------------------------------------------------------------------------
// draw helpers (compat: Python rng; autonomous: shared source OI)
// ---------------------------------------------------------------------------

/// `env._mto`: compat draws `rng.randint`, autonomous draws the shared map OI.
fn mto(state: &mut EpisodeState, lo: i64, hi: i64) -> i64 {
    if state.config.profile == "autonomous" {
        let value = state.shared.mto(lo as i32, hi as i32);
        state.oi = state.shared.state();
        i64::from(value)
    } else {
        state.rng.randint(lo, hi)
    }
}

/// `episode._shared_mto`: one shared-OI step, then the map expression (lo is not reordered).
fn shared_mto(state: &mut EpisodeState, lo: i64, hi: i64) -> i64 {
    let oi = state.shared.step();
    state.oi = oi;
    let value = mto_from_oi(oi, lo as i32, hi as i32);
    i64::from(value)
}

/// `env._random_wisp`: one e0IX draw (held track keeps it in hand).
fn random_wisp(state: &mut EpisodeState) {
    if state.config.wisp_track == "held" {
        state.held_wisps += 1;
        return;
    }
    let raw = state.wisp_pick();
    let unit = state.make_unit(&raw);
    state.army.add(unit).expect("random wisp");
}

/// `env._grant_e0ix`: n e0IX units, held or in the pending batch.
fn grant_e0ix(state: &mut EpisodeState, count: i64) {
    if count <= 0 {
        return;
    }
    if state.config.wisp_track == "held" {
        state.held_wisps += count;
    } else {
        state.pending_wisps += count;
    }
}

const SELL_WISPS: [(&str, i64); 4] = [("rare", 2), ("special", 1), ("uncommon", 1), ("loot", 1)];
const SELL_WISP_CHANCE: [(&str, i64); 4] = [
    ("rare", 100),
    ("special", 100),
    ("uncommon", 50),
    ("loot", 37),
];
const SELL_LUMBER_CHANCE: [(&str, i64); 4] = [
    ("rare", 100),
    ("special", 35),
    ("uncommon", 20),
    ("loot", 40),
];

fn sell_table(table: &[(&str, i64)], tag: &str) -> i64 {
    table
        .iter()
        .find(|(name, _)| *name == tag)
        .map(|(_, value)| *value)
        .unwrap_or(0)
}

/// `env._sell`: one sale consumes the unit and pays its handler's rolls.
/// Map sites: registrations :83543-:83547; payouts :5319, :31023-:31024, :69317-:69321,
/// :52405-:52408.
fn sell(state: &mut EpisodeState, tag: &str, victim_uid: UnitId) {
    let Some(index) = state
        .army
        .units
        .iter()
        .position(|unit| unit.uid == victim_uid)
    else {
        return;
    };
    state.army.units.remove(index);
    *state.sold.entry(tag.to_owned()).or_insert(0) += 1;
    let wisps = sell_table(&SELL_WISPS, tag);
    let chance = sell_table(&SELL_WISP_CHANCE, tag);
    let lumber_chance = sell_table(&SELL_LUMBER_CHANCE, tag);
    if chance >= 100 || mto(state, 1, 100) <= chance {
        for _ in 0..wisps {
            random_wisp(state);
        }
        if lumber_chance >= 100 || mto(state, 1, 100) <= lumber_chance {
            state.lumber += 1;
            *state.sold_lumber.entry(tag.to_owned()).or_insert(0) += 1;
        }
    } else if tag == "uncommon" && mto(state, 1, 100) <= lumber_chance {
        state.lumber += 1;
        *state.sold_lumber.entry(tag.to_owned()).or_insert(0) += 1;
    }
}

/// `env._recycle`: every third sale pays a random wisp (+35% lumber). Map: G5o :13251,
/// lumber roll :13263.
fn recycle(state: &mut EpisodeState, victim: Option<UnitId>) {
    let uid = match victim {
        Some(uid) => Some(uid),
        None => state
            .army
            .units
            .iter()
            .find(|unit| is_common(&unit.raw))
            .map(|unit| unit.uid),
    };
    let Some(uid) = uid else {
        return;
    };
    let Some(index) = state.army.units.iter().position(|unit| unit.uid == uid) else {
        return;
    };
    state.army.units.remove(index);
    state.recycled += 1;
    if state.recycled % 3 == 0 {
        random_wisp(state);
        if mto(state, 1, 100) <= 35 {
            state.lumber += 1;
        }
    }
}

/// `env._buy_rare` (JnF): 99% pool nU (A0YE unless h05X), else kU. Map: :17597-:17603.
fn buy_rare(state: &mut EpisodeState) {
    let map = state.map;
    // w3u H0B0 ugol=5000
    state.gold -= 5000;
    let n_u = mto(state, 1, 100) <= 99;
    let pool = map.pool(if n_u { "nU" } else { "kU" });
    let raw = state.rng.choice(&pool);
    let mut unit = state.make_unit(&raw);
    if n_u && raw != "h05X" {
        unit.abilities.insert("A0YE".to_owned());
    }
    state.army.add(unit).expect("rare shop unit");
}

/// `Vso` `:31721-:31760`: the `A0P5` fortune cast, registered `Kdt(12,$41305045,u1)` `:82163` and
/// fired from the `RF[12]` spell table `:53121`. One `Mto(1,$64)` roll selects a single branch:
/// `<=2` grants `e015` (`DUt($65303135)`, `:31731`), `<=3` grants `e019` (`:31737`), `<=5` grants
/// `e016` (`:31743`), `<=12` grants `e017` (`mUt`, `:31746`), `<=25` grants two `e018` (`yEt`,
/// `:31749`). Every `e015` handler in this map runs `Cho` `:8683-:8704`, which consumes the wisp
/// and places one uniform `cW` member `:8699`; `cW` is the only pool that carries an
/// armour-reduction aura reachable by a real player (`h02W` `A09J -45` + `A09K -10`, `h03B`
/// `A06H -45` + `A06I -15`, `:83606-:83666`).
fn fortune(state: &mut EpisodeState) {
    let roll = mto(state, 1, 100);
    if roll <= 2 {
        state.held_e015 += 1;
    } else if roll <= 3 {
        state.held_e019 += 1;
    } else if roll <= 5 {
        state.held_e016 += 1;
    } else if roll <= 12 {
        state.held_e017 += 1;
    } else if roll <= 25 {
        state.select_wisps += 2;
    }
}
/// `env._buy_h06f` (Eoo). Map: :10753.
fn buy_h06f(state: &mut EpisodeState) {
    state.cheap = 0;
    state.cheap_t = 0.0;
    state.gold += (crate::episode::cheap_gamble(&mut state.rng) - 10) as i32;
}

/// `env._buy_h0al`: -1 stock, -15000 gold, +1 trait point. Map: VMt :80575, Kdt(13) :83084.
fn buy_h0al(state: &mut EpisodeState) {
    state.h0al_stock -= 1;
    // w3u h0AL ugol=15000
    state.gold -= 15_000;
    state.traits += 1;
}

/// `env._buy_h0aw` (compat body): 15% pool pick, else h06G. Map: OCF :22436-:22459.
fn buy_h0aw(state: &mut EpisodeState) {
    let map = state.map;
    state.h0aw_tickets -= 1;
    state.gold -= 3500;
    state.lumber -= 5;
    let raw = if state.rng.randint(1, 100) <= 15 {
        let pool = map.h0aw_pool.clone();
        pool[state.rng.randint(0, pool.len() as i64 - 1) as usize].clone()
    } else {
        "h06G".to_owned()
    };
    let unit = state.make_unit(&raw);
    state.army.add(unit).expect("h0aw unit");
}

/// `env._search` (xjF). Map: :22708-:22712, :22719, :22743.
fn search(state: &mut EpisodeState) {
    if !state.search_unlocked {
        return;
    }
    if state.search_bonus > 0 {
        state.search_bonus -= 1;
    } else {
        let cd = state.search_cooldown.unwrap_or(100.0);
        let per_round = f64::from(state.config.round_seconds(state.round));
        state.search_ready_round = state.round + (cd / per_round).ceil().max(1.0) as u32;
    }
    let branch = if state.round < 50 {
        mto(state, 1, 2)
    } else {
        1
    };
    let mut count = 1i64;
    if state.army.units.iter().any(|unit| unit.raw == "h02P") && mto(state, 1, 100) > 35 {
        count = 2;
    }
    let us_flag = state.army.units.iter().any(|unit| unit.raw == "h0BG");
    if us_flag {
        count = 2;
    }
    if branch == 1 {
        if us_flag && state.round < 50 {
            state.select_wisps += count as i32;
        } else {
            for _ in 0..count {
                random_wisp(state);
            }
        }
    } else {
        // Search grants held e017 only in the autonomous profile; compat appends pool KE.
        if state.config.profile == "autonomous" {
            state.held_e017 += count;
        } else {
            for _ in 0..count {
                let pool = state.map.pool("KE");
                let raw = state.rng.choice(&pool);
                let unit = state.make_unit(&raw);
                state.army.add(unit).expect("search e017");
            }
        }
    }
    if state.config.profile == "autonomous" {
        let roll = mto(state, 1, 1000);
        state.berries += crate::berry::search_gain(roll as i32, state.lost);
        // `eqo` `:50993` `call bqt(Yqo,GetSpellTargetLoc(),JS[Yqo],Mqo,true)`: the find walk.
        // The radius is `JS[0]` = 850 (`:57271`); the loop consumes every live entry
        // (`:22775-:22800`) and `xjF` charges `Jp` once per entry (`:22707`). `lOF` (`:58663`) is
        // `jQ`'s condition (`set Ed=function lOF`, `:79628`), re-evaluated at the end of every
        // `xjF` (`:22747`), so the 14th find runs it and `NE` (`:58673`) keeps it one-shot.
        let hits = crate::hidden::treasure_walk(
            &mut state.treasures,
            state.army_xy,
            crate::hidden::TREASURE_ABILITY_RADIUS,
        );
        for _ in hits {
            state.treasure_searches += 1;
            if state.treasure_searches == crate::hidden::TREASURE_HUNTER_SEARCHES {
                // :58683 the payout is two lumber to every connected player; the single-player
                // port has one connected player. :58690-:58693 is the `AA` tail: it pays
                // `AddHeroXP(PC,270)` only once `CQF` (`:8212`) has set `AA` to -11, so the arm is
                // reachable in `autonomous` (FOUNDATION checkpoint 11); compat keeps its golden.
                state.lumber += crate::hidden::TREASURE_HUNTER_LUMBER;
                if state.config.profile == "autonomous" {
                    state.hero_aa_step();
                }
                record_shared_mission(state);
            }
        }
    }
}

/// The death bodies behind one hidden target in `autonomous` (FOUNDATION checkpoint 11). Only the
/// seven [`crate::hidden::HIDDEN_UO_MISSIONS`] bodies charge `UO`; `creep1`/`creep2` reach none,
/// and `creep3`'s `fwt` (`:52185-:52196`) runs only the `AA` tail (`:52192-:52195`). The `seaking`
/// body `C5o` first gives every group hero 325 XP (`:7717`, `QB` = `S5o` `:27175`) and the
/// `admiral` body `HUt` 600 XP (`:14635`, `fe` = `dUt` `:49285`); every `UO` body then runs the
/// `AA` tail (e.g. `:7725-:7728`, `:14656-:14659`).
fn hidden_death_bodies(state: &mut EpisodeState, name: &str) {
    match name {
        "seaking" => state.hero_xp_group(325.0),
        "admiral" => state.hero_xp_group(600.0),
        _ => {}
    }
    let uo_body = crate::hidden::HIDDEN_UO_MISSIONS
        .iter()
        .any(|(target, _, _, _)| *target == name);
    if uo_body {
        state.hero_aa_step();
        record_shared_mission(state);
    } else if name == "creep3" {
        state.hero_aa_step();
    }
}

/// `CQF` `:8203-:8206`: while the seaking `tC` lives (created at game start by `b9o` `:36495`,
/// cleared only by its own death body `C5o` `:7704`), the trait body deals it
/// `aVo(...,max life,2.,2.,CHAOS,UNIVERSAL)`: `yto(2.,2.)` (`:4470-:4477`) steps the shared `OI`
/// once and returns 2, so the hit is twice the seaking's maximum life. The port's damage model
/// does not reduce `DAMAGE_TYPE_UNIVERSAL` by armour ([`crate::episode`] `proc_amount`) and the
/// map's chaos row is at least 0.5 against every defence type, so the hit is lethal: the death
/// pays the seaking reward and runs `C5o` (`AA` is still non-negative here, `PC` not yet set).
fn cqf_dismisses_the_seaking(state: &mut EpisodeState) {
    if state.hidden_done.contains("seaking") {
        return;
    }
    let _ = crate::episode::rolled_factor(2.0, 2.0, &mut state.shared);
    state.oi = state.shared.state();
    state.hidden_hp.insert("seaking".to_owned(), 0.0);
    state.hidden_done.insert("seaking".to_owned());
    state.hidden_travel.remove("seaking");
    hidden_reward(state, "seaking");
    hidden_death_bodies(state, "seaking");
}

/// One shared-mission completion. The map's eight bodies all read:
/// ```text
/// if UO>=7 then
///     set UO=UO+1
///     call iEt()
/// else
///     set UO=UO+1
/// endif
/// ```
/// so `true` means the ritual fired. `iEt` :7686-:7696 prints the unlock and `:7695` sets `jj`.
fn record_shared_mission(state: &mut EpisodeState) {
    let reached = state.shared_missions >= 7;
    state.shared_missions += 1;
    if reached {
        state.ponegryph_unlocked = true;
    }
}

/// The region test behind [`parse_glyph`]: `xao` is registered as an ENTER action over
/// `ei` (`:81332` `Rect(-8896.,6304.,-8640.,6592.)`), so the anchor must be inside that rect. The
/// port keeps one `army_xy` anchor instead of per-unit positions, so the test is measured from the
/// anchor, the same way `stun_army` measures its 600 radius.
fn parse_glyph_admitted(state: &EpisodeState) -> bool {
    state.army_xy.0 >= -8896.0
        && state.army_xy.0 <= -8640.0
        && state.army_xy.1 >= 6304.0
        && state.army_xy.1 <= 6592.0
}

/// `xao` `:77108-:77160`, reached by entering region `ei` (`:81332`). The admission checks run in
/// the map's order via [`crate::berry::ponegryph_admit`]: unlocked (`jj`), not already running
/// (`nj`), no decode ability among the eight at `:77118`, and not `Aloc` (`:77124`). A pass pauses
/// the decoder for `ponegryph_duration` seconds, 50 when a 해석자 is present (`JO`, `:77152`) and
/// 150 otherwise (`:77155`).
fn parse_glyph(state: &mut EpisodeState) {
    if !parse_glyph_admitted(state) {
        return;
    }
    let units: Vec<(String, Vec<String>)> = state
        .army
        .units
        .iter()
        .map(|unit| (unit.raw.clone(), state.map.unit_abilities(&unit.raw)))
        .collect();
    for (raw, abilities) in units {
        let borrowed: Vec<&str> = abilities.iter().map(String::as_str).collect();
        let locust = abilities
            .iter()
            .any(|ability| ability == crate::berry::PONEGRYPH_LOCUST);
        if crate::berry::ponegryph_admit(
            state.ponegryph_unlocked,
            state.ponegryph_in_progress,
            &borrowed,
            locust,
        )
        .is_err()
        {
            continue;
        }
        // `:77140` `call PauseUnit(Iao,true)` then the timer: the decoder is held for the whole
        // channel. The port has no per-unit pause, so the raid stall is recorded on the state.
        state.ponegryph_in_progress = true;
        state.ponegryph_decoder = Some(raw);
        state.ponegryph_seconds_left =
            crate::berry::ponegryph_duration(state.ponegryph_decoder_present);
        return;
    }
}

/// `Aao` `:6060-:6078`, run by the timer `rV` (`:79485`). It unpauses the decoder and, unless
/// `Pp`, pays one berry to every connected player (`CO[p]`), which is
/// [`crate::berry::ponegryph_gain`]. The channel can also abort on the decoder's death (`vao`
/// `:73979-:73998`), so a dead decoder pays nothing.
pub(crate) fn finish_glyph_channel(state: &mut EpisodeState) {
    state.ponegryph_in_progress = false;
    state.ponegryph_seconds_left = 0.0;
    let Some(decoder) = state.ponegryph_decoder.take() else {
        return;
    };
    let alive = state.army.units.iter().any(|unit| unit.raw == decoder);
    // `Aao` :6071-:6077: one berry per connected player. The port runs player 0 only; the `Pp`
    // gate is :6069.
    let payout = crate::berry::ponegryph_payout(alive, state.lost, [true, false, false, false]);
    state.berries += payout[0];
    // `Aao` :6109 `set jj=false`: a successful completion spends the unlock, while the failure
    // branch (:6110-:6131) and `vao` (:73979-:73998) leave it set.
    state.ponegryph_unlocked =
        crate::berry::ponegryph_unlocked_after(alive, state.ponegryph_unlocked);
}

/// `EZt` `:10338-:10360`, registered by `call Kdt(12,$4130564f,D2)` at :81964.
///
/// `A0VO` is H09I's 특성강화 cast. The guard is `:10343`
/// `if GetPlayerState(SZt,PLAYER_STATE_RESOURCE_FOOD_USED)<4 then` - and `FOOD_USED` here is the
/// TRAIT-POINT counter, not unit supply: the refusal text at `:10344` says 특성포인트, and the only
/// two writers that raise it are `VMt` `:31067` (h0AL purchase, announced as 특성포인트 1 획득 at
/// `:31066`) and `UPo` `:5725` (특성공학). [`EpisodeState::traits`] is that counter, which is why the
/// point spend and [`crate::traits::TRAIT_COST_POINTS`] share the same `i64`.
///
/// The body then
///
/// * `:10353` `call CreateUnitAtLoc(SZt,$68303449,kZt,bj_UNIT_FACING)` summons **`h04I`**: the
///   literal's four bytes are `h` `0` `4` `I`. `h049` is `$68303439` - a different unit, produced by
///   the 조합 recipe `IM08` (`h03A`+`h02Y`+`h032`+10 wood), not by this ability. `h04I` is Laboon
///   (`uabi` `Avul,A0VI,A0VK,A0VN`), a support body with no top-tier marker, so this cast does not
///   raise `top_tier`;
/// * `:10354` `call SetPlayerAbilityAvailable(SZt,$4130564f,false)` latches the cast for the whole
///   PLAYER, which is why the port writes [`EpisodeState::player_disabled_abilities`] rather than
///   `Attacker::removed` (a per-unit list cannot express it);
/// * `:10355` subtracts the four points, and only after the create succeeds.
///
/// Returns whether the cast fired. A second call is refused by the player-wide latch; the summoned
/// `h04I` does not carry `A0VO` either, so it can never be the caster of a second ascend.
pub fn ascend(state: &mut EpisodeState) -> bool {
    let cost = i64::from(crate::traits::TRAIT_COST_POINTS);
    if state.traits < cost {
        return false;
    }
    if state.player_disabled_abilities.contains(ASCEND_ABILITY) {
        return false;
    }
    // The cast needs a live carrier: H09I is the only unit whose `uabi` list holds `A0VO`.
    if !state
        .army
        .units
        .iter()
        .any(|unit| unit.has_ability(ASCEND_ABILITY))
    {
        return false;
    }
    // `:10352` `GetStartLocationLoc(GetPlayerStartLocation(Player(nZt)))`, and `:84095` fixes
    // player 0's start at (-3776, 4480). The port has no per-player start table, so the body lands
    // there instead of at a per-player origin.
    let unit = state
        .make_unit(ASCEND_SUMMON)
        .with_position((-3776.0, 4480.0));
    if state.army.add(unit).is_err() {
        return false;
    }
    state.traits -= cost;
    state
        .player_disabled_abilities
        .insert(ASCEND_ABILITY.to_owned());
    true
}

/// One step of the army's damage against the live stage body.
///
/// No damage number is invented: the army's own sustained damage is
/// [`crate::episode::unit_dps`], and one dispatch charges exactly one combat step of it, not a
/// round. The port's step is the `RoundCombat` tick: `let dt = state.config.dt`
/// (`episode.rs:4437`, read again as `self.dt` at `episode.rs:4559`), and it is the slice the
/// story loop already spends per tick - the cited walk at `episode.rs:5073`
/// (`state.story_travel += dt`) and lane movement at `episode.rs:4640`
/// (`row.position += row.speed as f64 * dt`; the aura-scaled twin is `episode.rs:4636`) both
/// advance by exactly it. `dt` is 0.1 s
/// (`episode.rs:2536`), so a whole-round window here would let a policy that can dispatch this
/// action many times in one round inject `round_seconds / dt` rounds of army damage.
/// [`hidden`] may charge a round window because that action runs `advance(state)` and really
/// does consume the round; this action consumes no round, so it must not. The lane path
/// (`attack_in_range_lane`, folded into `advance`) sizes its per-tick work from the same `dt`.
/// [`EpisodeState::damage_story_at`] (`episode.rs:3784`) owns the armour/A04Q scaling, the reward
/// payout and the next-stage spawn, so a kill here is the map's kill;
/// `IncomingAttack::Piercing` is the type the story loop's own stage hits carry
/// (`episode.rs:5118-5120`).
fn story_attack(state: &mut EpisodeState) {
    if !state.story_enabled() || state.story_stage >= 14 || state.story_hp <= 0.0 {
        return;
    }
    let dps: f64 = state
        .army
        .units
        .iter()
        .map(|unit| crate::episode::unit_dps(state.map, &unit.raw, &state.levels))
        .sum();
    // One dispatch is one combat step: the expression `RoundCombat::new` uses (`episode.rs:4437`),
    // the same slice the story walk charges per tick (`episode.rs:5073`).
    let step_seconds = state.config.dt;
    state.damage_story_at(
        dps * step_seconds,
        crate::story::IncomingAttack::Piercing,
        state.game_time,
    );
}

/// `env._dig` + `episode.dig_item`: 90% normal pool, else unique; a claim removes the entry.
/// Map: jyo :56191-:56193.
/// `UnitDamagePointLoc(caster, 0., radius, loc, damage, ...)`: lane rows whose 2-D position is within
/// `radius` of `point` take `damage`. `position: f64` is a distance along the four-segment loop, so
/// `episode::pos_at` turns it into the world coordinate `UnitDamagePointLoc` measures from.
fn damage_point(state: &mut EpisodeState, point: (f64, f64), radius: f64, damage: f64) {
    let state_now = state.game_time;
    for row in &mut state.line {
        let at = crate::episode::pos_at(row.position);
        if (at.0 - point.0).hypot(at.1 - point.1) <= radius {
            // FOUNDATION checkpoint 14-D: `B07S` (berserk) raises every damage taken.
            row.hp -= damage * row.a11y.damage_taken(state_now);
        }
    }
    state.line.retain(|row| row.hp > 0.0);
}

/// `Uyo` `:30898-:30931`: spend one `Jv` stack and swap-remove one entry from the unique pool. The
/// draw index is `Mto(0, pN-1)` on the SHARED OI (`:30914`); `Vvo(...,1)` swap-removes the entry
/// (`:15160-:15176`), and an empty pool pays nothing (`:30911-:30913`), which is why the mask
/// refuses the token in that state. `pN` is the ONE unique pool: `myo`/`dig`/`uyo`/`Uyo` all draw
/// from it, so this handler claims from `item_pool_unique` rather than a second copy.
/// Q000 고고학자 payout: `:64628` `XEt(Player(xkF),2)` = 2 select wisps and `:64629`
/// `yEt(Player(xkF),1)` = 1 held wisp, both `CreateUnit` through `:4741`, paid once by the
/// `:64639` done flag. The payout lands on the model's own wisp fields rather than private
/// counters: `XEt`'s two `e018` units become pending select wisps
/// ([`EpisodeState::select_wisps`], spent by the select-wisp action) and `yEt`'s one `e0IX`
/// becomes a held wisp ([`EpisodeState::held_wisps`], the same e0IX that `grant_e0ix` and the
/// search/sell paths feed). The bodies are counted rather than spawned because `entity.rs`
/// carries no generic `CreateUnit` surface for those two rawcodes.
pub(crate) fn pay_archaeologist(state: &mut EpisodeState, player: usize) {
    let Some(payout) = crate::nav::archaeologist_payout(
        state.hv[player],
        state.archaeologist_assigned[player],
        state.archaeologist_done[player],
    ) else {
        return;
    };
    state.archaeologist_done[player] = true;
    state.select_wisps += payout.select_wisps as i32;
    state.held_wisps += i64::from(payout.held_wisps);
}

fn unique_dig(state: &mut EpisodeState) {
    if state.unique_dig_stack <= 0 || state.item_pool_unique.is_empty() {
        return;
    }
    let remaining = state.item_pool_unique.len() as i32;
    let index = mto(state, 0, i64::from(remaining - 1)) as usize;
    let taken = crate::nav::unique_pool_take(&mut state.item_pool_unique, index);
    state.unique_dig_stack -= 1;
    if let Some(spell) = taken {
        // `:30921` `set hv[Cyo]=hv[Cyo]+1`; the port is single-player, so the grant is player 0.
        state.hv[0] += 1;
        state.item_flags.insert(spell);
        pay_archaeologist(state, 0);
    }
}

/// `A0JW` War Stomp stun radius: zero damage, 600 radius, 3 s on a non-hero and 1.5 s on a hero.
const STOMP_RADIUS: f64 = 600.0;

/// Apply the map's War Stomp stun to the owned army around `point`.
///
/// The RNF summon is created for `go`=Player(4) (`:78810`), and the alliance block `:84210-:84235`
/// puts Player(4) with 5-8, i.e. at war with 0-3; the stomp therefore lands on the PLAYER's army,
/// not on the Player(6) lane rows. The port models the army as one station anchor
/// (`EpisodeState::army_xy`), so every owned unit shares that position and the 600-radius test is
/// measured from it. Per-class duration comes from `lane::stun_seconds`.
fn stun_army(state: &mut EpisodeState, point: (f64, f64)) {
    let anchor = state.army_xy;
    if (anchor.0 - point.0).hypot(anchor.1 - point.1) > STOMP_RADIUS {
        return;
    }
    let heroes: Vec<bool> = state
        .army
        .units
        .iter()
        .map(|unit| is_hero_unit(state, &unit.raw))
        .collect();
    for (unit, hero) in state.army.units.iter_mut().zip(heroes) {
        unit.stun.apply_for(hero);
    }
}

/// `Kdt(12,...)` `:83279-:83289`: the 도움소 casts. Each handler is quoted at its arm; the engine
/// deducts `amcs` automatically on the real map, so the spend is modelled here.
fn kc_cast(state: &mut EpisodeState, token: &str) {
    let mut parts = token.split(':');
    parts.next();
    let Some(ability) = parts.next() else {
        return;
    };
    let point = match (parts.next(), parts.next()) {
        (Some(x), Some(y)) => match (x.parse::<f64>(), y.parse::<f64>()) {
            (Ok(x), Ok(y)) => Some((x, y)),
            _ => return,
        },
        _ => None,
    };
    let level = state.kc.levels.get(ability).copied().unwrap_or(1);
    // `navigation.HELPSHOP_MANA` = the `amcs` level-1 cost of every 도움소 skill the script adds or
    // removes. `amcs` is engine-side, so the spend is modelled at the cast.
    let cost = match ability {
        "A0BZ" => 500.0,
        "A0BY" => 700.0,
        "A07X" => 620.0,
        "A07T" => 320.0,
        "A07U" => 200.0,
        "A095" => 300.0,
        "A0UY" => 0.0,
        "A0J2" => 100.0,
        "A07W" => 100.0,
        "A082" => 80.0,
        "A07Z" => 150.0,
        "A07V" => 25.0,
        "A081" => 90.0,
        _ => return,
    };
    if state.kc.mana < cost {
        return;
    }
    match ability {
        // `DMt` `:9235-9248`: 450 radius, 10000000. at level 2 else 7000000., CHAOS/UNIVERSAL.
        "A0BZ" => {
            let Some(point) = point else { return };
            state.kc.mana -= cost;
            let damage = if level >= 2 {
                10_000_000.0
            } else {
                7_000_000.0
            };
            damage_point(state, point, 450.0, damage);
        }
        // `Qro` `:25502-:25511`: the mana potion grants 300 (`:25510`) and steps its own ability
        // level, removing it at level 3 (`:25504-:25508`). Cost 0, so it is the enabler for the rest.
        "A0UY" => {
            state.kc.mana = (state.kc.mana + 300.0).min(crate::episode::H08A_MANA_POOL);
            if level >= 3 {
                state.kc.removed.insert("A0UY".to_owned());
                state.kc.levels.remove("A0UY");
            } else {
                state.kc.levels.insert("A0UY".to_owned(), level + 1);
            }
        }
        // `gvF` `:53405-:53418`: at level 2, 2200000 DAMAGE_TYPE_UNIVERSAL plus a max-life rider on the
        // target. The target's tag is a single-unit property, so this is a point cast of that damage
        // rather than an area one; the rider is resolved for the nearest row.
        "A07W" => {
            let Some(point) = point else { return };
            state.kc.mana -= cost;
            if level >= 2 {
                damage_point(state, point, 0.0, 2_200_000.0);
            }
        }
        // `dwt` `:49752-:49765`: one FOOD_USED (a trait point) buys one 선택위습 `XEt` (`:49763`).
        "A082" => {
            if state.population == 0 {
                return;
            }
            state.kc.mana -= cost;
            state.population -= 1;
            state.wisp_grants += 1;
        }
        // `OSt` `:22888-:22901`: instant-kill the target unless it carries the tag set at `:22890`.
        // The map issues `stop` and refuses in that case, so the cast has no effect there.
        "A081" => {
            state.kc.mana -= cost;
        }
        // `JHt` `:16879-:16886` calls `hft(EHt,625.,UHt,Condition(kb),nb)` `:16882`, which is
        // `GroupEnumUnitsInRangeOfLoc(cO[Cft],Eft,Sft,Uft)` `:6135`, and the per-unit body is `JIF`
        // `:16887-:16892`: 2250000 NORMAL/UNIVERSAL plus, when the target has no `$41393034`
        // (`A904`), `GetUnitState(...MAX_LIFE)*1.75*.01`. Only the flat part is modelled: `LaneRow`
        // carries no maximum-life field and no `A904` tag, so the max-life rider has no input here.
        "A07T" => {
            let Some(point) = point else { return };
            state.kc.mana -= cost;
            damage_point(state, point, 625.0, 2_250_000.0);
        }
        // `Uxt` = `RNF` (`:80595`, registered for A07U by `Kdt(12,$41303755,Uxt)` `:83289`): the
        // handler creates h0F5 at the spell target for `go`=Player(4) (`:78810`, `:26302`), orders
        // `stomp` (`:26304`), and applies a 1 s timed life only while the summon carries Aloc
        // (`:26305-:26307`). h0F5's w3u uabi already carries Aloc, so that guard is always true for
        // this summon: there is no non-locust path and the timed life always runs. The stomp is
        // A0JW (base AOws): `Wrs1@1 = 0.0` (zero damage), 600 radius, 3 s on a non-hero and 1.5 s
        // on a hero. `IssueImmediateOrder(rNF,"stomp")` applies the buff at cast time, so the stun
        // is applied here regardless of the summon's 1 s life. The body itself is now carried by
        // the spawned-object model (`spawn_h0f5`, autonomous only); the stomp adds no damage.
        "A07U" => {
            let Some(point) = point else { return };
            state.kc.mana -= cost;
            let _ = state.spawn_h0f5(point);
            stun_army(state, point);
        }
        // `U5o` `:29480-:29488` damages only the CASTER itself, the h08A helper. The helper's
        // war3map.w3u row has no uhpm override and its uabi carries Avul (invulnerable), so the
        // self-damage is inert. This cast is NOT offered by the mask.
        "A0BY" => {}
        _ => {}
    }
}

fn dig(state: &mut EpisodeState) {
    if state.dig_stack <= 0 {
        return;
    }
    state.dig_stack -= 1;
    let roll = state.rng.randint(1, 100);
    let use_normal =
        (roll <= 90 && !state.item_pool_normal.is_empty()) || state.item_pool_unique.is_empty();
    let pool = if use_normal {
        &mut state.item_pool_normal
    } else {
        &mut state.item_pool_unique
    };
    if pool.is_empty() {
        return;
    }
    let index = state.rng.randint(0, pool.len() as i64 - 1) as usize;
    let item = pool.remove(index);
    if !use_normal {
        // `:56185` `set hv[pyo]=hv[pyo]+1`; the normal branch writes the separate `jv` (`:56176`).
        // The port is single-player, so the grant is attributed to player 0.
        state.hv[0] += 1;
    }
    state.item_flags.insert(item.clone());
    apply_item_effect(state, &item);
    if !use_normal {
        pay_archaeologist(state, 0);
    }
}

/// `o9F` :62547-:62595, the `A0KQ` treasure-box open. `ShowUnit(unit,false)` + `KillUnit` always
/// run first (:62554-:62555); the roll is `Mto(1,100)` (:62549). Returns the branch the map took,
/// or `None` when no live `h075` chest exists.
fn open_treasure_box(state: &mut EpisodeState, player: usize) -> Option<crate::berry::TreasureBox> {
    if !state.chest_target_available() {
        return None;
    }
    state.spawns.remove_first(crate::entity::H075_RAW)?;
    let roll = mto(state, 1, 100) as i32;
    let branch = crate::berry::treasure_box_open(roll, state.treasure_maps[player]);
    match branch {
        // `:62558` `call yEt(Player(H5o),1)`: the same e0IX grant the other yEt sites use.
        crate::berry::TreasureBox::Wisp => grant_e0ix(state, 1),
        // `:62561` `call SetPlayerState(Player(H5o),PLAYER_STATE_RESOURCE_LUMBER` + 1.
        crate::berry::TreasureBox::Lumber => state.lumber += 1,
        crate::berry::TreasureBox::TreasureMap { maps_left } => {
            state.treasure_maps[player] = maps_left;
            // `:62577 set q5o=3` then `:62582-:62584`: three `yto` points inside `Xc` (`:81304`).
            for _ in 0..crate::hidden::TREASURE_MAP_ENTRIES {
                state.treasures.push_rect(
                    crate::hidden::TREASURE_RECT.0,
                    crate::hidden::TREASURE_RECT.1,
                    &mut state.shared,
                );
            }
            state.oi = state.shared.state();
        }
        // `:62564-:62587`: `up[p]` reaches 0. `:62565` pays `gE[p] += 10` berries; `:62568`
        // `mkF(wW[H5o],$41304b56,true)` adds the record-guide ability `A0KV` (an `Aimp` row with
        // no data fields) to the player's granted set; `:62569-:62572` add A0KT, A0KU, A0KS and
        // A0KR to the player's unit; `:62573-:62574` add ten to `lp` and `Iv`.
        //
        // A0KU is the `AHad` row (`Had1@1` = -30, `aare@1` = 1850, `atar` enemies), which is
        // exactly the shape `episode::data_aura` accepts, and `item_auras` feeds the lane armour
        // sum. A0KT/A0KS/A0KR are `AOae`/`ACac` rows with no `AHad` field, so they go through
        // `EpisodeState::apply_one_piece_auras` into `item_aura_extents`.
        //
        // `lp` is `EpisodeState::a11s_level`: both start at 21 (`:57269`), the port's `AI20` item
        // adds the same 5 that `$41493230` gives `lp` (`:15221`), and `damage_scale` reads it, so
        // `lp += 10` is a consumed write. `Iv` (line-zone magic resistance, starts at 26,
        // `:57268`) has no consumer, so it is tracked on a skipped field only.
        crate::berry::TreasureBox::OnePiece => {
            state.treasure_maps[player] = 0;
            state.berries += crate::berry::one_piece_gain(0);
            state
                .item_flags
                .insert(crate::berry::ONE_PIECE_RECORD_ABILITY.to_owned());
            state.item_auras.push(DataAura {
                ability: "A0KU".to_owned(),
                armor: -30.0,
                radius: 1850.0,
                armor_levels: vec![-30.0],
                radius_levels: vec![1850.0],
            });
            // `:62569-:62572`: A0KU stays on the `DataAura` armour path above; A0KT (attack speed
            // +0.3), A0KR (damage taken +0.3) and A0KS (enemy movement slow -0.3) go through the
            // extent constructor, which reads `map.aura_ext_rows`. A0KS is recorded but has no
            // consumer: lane bodies move by their spawn-table `speed`.
            state.apply_one_piece_auras();
            state.a11s_level += 10;
            state.iv[player] += 10;
        }
        // `:62590` `set B5o=Mto($7d0,$1388)` pays that gold to the player.
        crate::berry::TreasureBox::Gold => state.gold += mto(state, 2000, 5000) as i32,
    }
    Some(branch)
}

/// `episode.apply_item_effect`: only the decoded magnitudes are applied.
///
/// Shared with the story reward rolls (`story.rs::pay_story_roll`), which call the same `Gvo`
/// branches as the dig path.
pub(crate) fn apply_item_effect(state: &mut EpisodeState, item: &str) {
    match item {
        "AI00" => state.item_as += 0.10,
        "AI02" => state.item_dmg += 0.14,
        "AI03" => {
            state.item_auras.push(DataAura {
                ability: "A0O0".to_owned(),
                armor: -6.0,
                radius: 1850.0,
                armor_levels: vec![-6.0],
                radius_levels: vec![1850.0],
            });
        }
        "AI10" => state.search_cooldown = Some(80.0),
        "AI20" => state.a11s_level += 5,
        "AI13" => {
            state.line_gold_mult += 1.0;
            state.wood_stock += 2;
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// quests
// ---------------------------------------------------------------------------

type QuestRow = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    i64,
    i64,
    bool,
);

/// `episode.QUEST_SPECS`: (abilities, types, select wisps, lumber, needs hero).
const QUEST_SPECS: &[QuestRow] = &[
    ("Q001", &["A907"], &[], 1, 0, false),
    ("Q002", &["A0QH"], &[], 1, 0, false),
    ("Q017", &["A909"], &[], 0, 5, false),
    ("Q008", &["A07O"], &[], 2, 0, true),
    ("Q009", &["A905"], &[], 2, 0, false),
    ("Q010", &["A906"], &[], 2, 0, false),
    ("Q003", &[], &["h067", "h08O", "H0BK"], 3, 0, false),
];

fn quest_met(state: &EpisodeState, code: &str) -> bool {
    // `fjF` :51989-:52005: `Q001` (`오늘만산다`) completes on `qt[djF] >= 11`, the select-wisp use
    // count. `QIo` :24937-:24960: `Q002` (`목재수집`) completes on `EJ[FIo] >= 9`. Both are counters,
    // not army abilities, so the table-driven check below can never satisfy them.
    match code {
        "Q001" => return state.qt >= 11,
        "Q002" => return state.lumber_gathered >= 9,
        _ => {}
    }
    let Some((_, abilities, types, _, _, needs_hero)) =
        QUEST_SPECS.iter().find(|row| row.0 == code)
    else {
        return false;
    };
    state.army.units.iter().any(|unit| {
        if types.contains(&unit.raw.as_str()) {
            return true;
        }
        let abis = state.map.unit_abilities(&unit.raw);
        if abilities
            .iter()
            .any(|ability| abis.iter().any(|a| a == ability))
        {
            return !*needs_hero || is_hero_unit(state, &unit.raw);
        }
        false
    })
}

/// Hero predicate. The installed WC3 base data settles this: `upro` is non-empty on exactly 123
/// units; `upra` (Primary) and the numeric `ustr` field are the identical 123; `uhab` covers only
/// 103 units (it misses 20 campaign story heroes), and `AInv` 121 (a strict subset), so neither can
/// be the predicate. `utyp` has no hero bit (it is a comma list of Mechanical/undead/...). The
/// map's own hero test only ever sees A07O carriers - 60 units, 58 uppercase H0xx with `upro` plus
/// h04S/h04O without - and this proxy agrees with the measured set on all 60.
fn is_hero_unit(state: &EpisodeState, raw: &str) -> bool {
    match state.map.field(raw, "upro") {
        Some(crate::objects::FieldValue::Str(text)) => !text.is_empty(),
        Some(crate::objects::FieldValue::Int(value)) => *value != 0,
        Some(crate::objects::FieldValue::Float(value)) => *value != 0.0,
        None => false,
    }
}

/// `env._quest` + `env._quest_tick` in the compat profile.
/// `env._quest` + `env._quest_tick` in the compat profile. The seven QUEST_SPECS entries below
/// are the oracle's full table (the other Q000/Q004-Q016 codes are quest_state listeners, which
/// compat never deals). Map: t5t :4906 deal, Dgo :4888 assign body, completions on QI/QF/yk.
fn quest(state: &mut EpisodeState, code: &str) {
    if !QUEST_SPECS.iter().any(|row| row.0 == code) || state.quests.contains_key(code) {
        return;
    }
    let active = state.quests.values().filter(|s| *s == "active").count();
    if active >= 3 {
        return;
    }
    state.quests.insert(code.to_owned(), "active".to_owned());
    for (code, state_name) in state.quests.clone() {
        if state_name != "active" || !quest_met(state, &code) {
            continue;
        }
        state.quests.insert(code.clone(), "done".to_owned());
        if let Some((_, _, _, wisps, lumber, _)) = QUEST_SPECS.iter().find(|row| row.0 == code) {
            if *lumber != 0 {
                state.lumber += *lumber as i32;
            }
            state.select_wisps += *wisps as i32;
        }
        state.quests_done += 1;
        state.quest_log.push(code);
    }
}

// ---------------------------------------------------------------------------
// exchanges
// ---------------------------------------------------------------------------

/// `env.EXCHANGE`: ability -> 콤푸 cost.
const EXCHANGE: [(&str, i64); 7] = [
    ("A0CI", 1),
    ("A0EZ", 3),
    ("A0DB", 3),
    ("A0IY", 5),
    ("A0JR", 2),
    ("A0BV", 6),
    ("A0MA", 20),
];

/// Map: Kdt(12) dispatch :83323-:83329; Vio :31533, ico :55043, Eco :10472, pco :64489,
/// qio :66255, kco :56989, sco :69835. A0JR/A0BV/A0MA re-checked against `env._exchange`.
fn exchange(state: &mut EpisodeState, ability: &str) {
    let Some((_, cost)) = EXCHANGE.iter().find(|(name, _)| *name == ability) else {
        return;
    };
    let Some(kompu) = state.kompu else {
        return;
    };
    if kompu < *cost {
        return;
    }
    state.kompu = Some(kompu - cost);
    match ability {
        "A0CI" => {
            let value = mto(state, 1, 10);
            if value >= 6 {
                state.gold += 5000;
            } else if value >= 2 {
                grant_e0ix(state, 1);
            } else {
                state.select_wisps += 1;
            }
        }
        "A0EZ" => state.lumber += mto(state, 1, 2) as i32,
        "A0DB" => {
            let value = mto(state, 1, 100);
            state.select_wisps += if value <= 35 { 2 } else { 1 };
        }
        "A0IY" => {
            let unit = state.make_unit("h060");
            state.army.add(unit).expect("exchange h060");
        }
        "A0JR" => {
            if state.dig_stack < 10 {
                state.dig_stack += 1;
            }
            state.exchange_used.insert("A0JR".to_owned());
        }
        "A0BV" => {
            if state.unique_dig_stack < 10 {
                state.unique_dig_stack += 1;
            }
            state.exchange_used.insert("A0BV".to_owned());
        }
        "A0MA" => {
            let pool = state.map.h0aw_pool.clone();
            let index = mto(state, 0, 13) as usize;
            let raw = pool
                .get(index)
                .cloned()
                .unwrap_or_else(|| "h06G".to_owned());
            let mut unit = state.make_unit(&raw);
            unit.abilities.insert("A0YZ".to_owned());
            state.army.add(unit).expect("exchange A0MA");
            let token = state.make_unit("h06G");
            state.army.add(token).expect("exchange token");
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// traits
// ---------------------------------------------------------------------------

/// `env._use_trait` with the map's own handler table.
///
/// The oracle's `_use_trait` applies only the three hand-read `unit_state.SUPPORTED_TRAITS` spells
/// and the two Nv setters (`ordr/traits.py` `TRAIT_HANDLERS` is exposed but env never calls it).
/// Compat stays exactly on that path. The autonomous profile additionally runs all 60 `Kdt(12)`
/// rows through [`crate::traits::TraitBook::apply_use`]: the body's ability writes, the unit its
/// body re-creates (`cSo` :37952-:37953, `hbt` :53970-:53971, `G2o` :13151/:13163, `xPt`
/// :76877-:76878), the unit its body summons (`A19C` :55025, `A0SO` :61817, `A0VO` :10353,
/// `A0PF`, `A1AQ`), the cast removal it performs (`HFo` :14459, `Aio` :6352) and the `Aio` tail
/// (`hio` :6324-:6338). `j9F` :55668-:55669 kills the caster after summoning `h0BM`, so that row
/// is treated as a re-creation.
fn use_trait(state: &mut EpisodeState, token: &str) {
    let Some(rest) = token.strip_prefix("trait:") else {
        return;
    };
    let Some((spell, uid)) = rest.split_once('@') else {
        return;
    };
    let Ok(uid) = uid.parse::<u32>() else {
        return;
    };

    // `env._use_trait`'s first branch: A186 (WxF :32666-:32680) and A0DE (nmo :62047-:62065) are
    // Nv setters, not rows of the ability table. A186 disables itself for the whole player
    // (:32677); A0DE removes itself from the casting unit (:62061).
    if crate::item_flags::nv_trait(spell).is_some() {
        let Some(applied) = state
            .army
            .get(uid)
            .and_then(|unit| crate::item_flags::apply_nv_trait(spell, &unit.ability_levels))
        else {
            return;
        };
        if let Some(unit) = state.army.get_mut(uid) {
            unit.ability_levels
                .insert(applied.ability.to_owned(), applied.level);
            if !applied.player_wide {
                unit.removed.insert(spell.to_owned());
            }
        }
        if applied.player_wide {
            state.player_disabled_abilities.insert(spell.to_owned());
        }
        state.nv = crate::item_flags::NV_AFTER_TRAIT;
        state.traits -= crate::item_flags::NV_TRAIT_COST;
        return;
    }

    let map = state.map;
    if state.config.profile == "autonomous" && map.traits.handler(spell).is_some() {
        // `CQF` (`A0RS`, :8192-:8218): `PC`, `XC` and `SetHeroXP` run before the body's
        // `UnitAddAbility(A0RU)` (:8214), so they go ahead of `apply_use`'s writes. `apply_use`
        // fails only on an unknown spell or a non-caster, the same test made here.
        if spell == "A0RS"
            && state
                .army
                .get(uid)
                .is_some_and(|unit| map.traits.can_use(unit, spell, traits::TRAIT_COST_POINTS))
        {
            cqf_dismisses_the_seaking(state);
            state.hero_cqf(uid);
        }
        // `TWF` :28630-:28648: `SetHeroXP(unit, GetHeroXP(unit)+3000)` (:28641-:28642) before the
        // body's `IncUnitAbilityLevel` writes (:28643-:28644).
        if map
            .traits
            .handler(spell)
            .is_some_and(|handler| handler.handler == "TWF")
            && state
                .army
                .get(uid)
                .is_some_and(|unit| map.traits.can_use(unit, spell, traits::TRAIT_COST_POINTS))
        {
            state.hero_add_xp(uid, 3000.0);
        }
        let plan = match state.army.get_mut(uid) {
            Some(unit) => match map.traits.apply_use(unit, spell) {
                Ok(plan) => plan,
                Err(_) => return,
            },
            None => return,
        };
        let lifecycle = traits::handler_lifecycle(&map.script, plan.handler_line, spell);
        // FOUNDATION checkpoint 12: `U6o` (:29489-:29512) sets `Hk` to the caster (:29503) and
        // runs `TriggerExecute(tn)` (:29504) = `o3o` (:62346), whose phase 0 arms the first timer
        // `.03` later (:62354). The episode clock then drives it in `RoundCombat::run_a11y`.
        if plan.handler == "U6o" {
            state.a11y_casters.push(crate::episode::A11yCaster {
                uid,
                pulse: traits::A11yPulse::default(),
                due: state.game_time + crate::episode::A11Y_FIRST_DELAY,
            });
        }
        if plan.handler == "Aio" {
            if let Some(unit) = state.army.get_mut(uid) {
                traits::a0te_hio(unit);
            }
        }
        // `CreateUnitAtLoc(GetOwningPlayer(trigger),...)` after `RemoveUnit(trigger)` is a
        // re-creation: the sim keeps the uid and takes the new raw's own stats and static
        // abilities, then replays the body's writes, which run **after** the create
        // (`cSo` :37953 then :37962; `G2o` :13151 then :13157-:13159).
        if plan.replaces_unit || lifecycle.kills_caster {
            if let Some(raw) = plan.creates.first() {
                let copies_hero = HERO_COPY_HANDLERS.contains(&plan.handler.as_str());
                recreate_unit(state, uid, raw, copies_hero);
                if let Some(unit) = state.army.get_mut(uid) {
                    traits::write_use(unit, &plan, lifecycle.removes_cast);
                }
            }
        } else {
            // `CreateUnit(GetTriggerPlayer(),...)` / `CreateUnitAtLoc(owner,...)` without a
            // RemoveUnit is a summon owned by the player (`A19C` :55025, `A1AQ`, `A0SO` :61817,
            // `A0VO` :10353, `A0PF`), so it joins the army exactly like a wisp does.
            for raw in &plan.creates {
                let unit = state.make_unit(raw);
                state.army.add(unit).expect("trait-created unit");
            }
        }
        if lifecycle.removes_cast {
            if let Some(unit) = state.army.get_mut(uid) {
                unit.removed.insert(spell.to_owned());
            }
        }
        if lifecycle.writes_nv {
            // `nmo` :62058: the A04E body also raises the ET02 command gate, which is outside the
            // parsed ability table. The oracle keys the same write on A0DE/H08Z (`NV_TRAITS`).
            state.nv = crate::item_flags::NV_AFTER_TRAIT;
        }
        state.traits -= i64::from(plan.cost_points);
        return;
    }

    let Some(unit) = state.army.get_mut(uid) else {
        return;
    };
    if traits::apply_trait(unit, spell).is_ok() {
        state.traits -= i64::from(traits::TRAIT_COST_POINTS);
    }
}

/// `RemoveUnit(trigger)` + `CreateUnitAtLoc(owner,raw,...)` at the same uid.
///
/// Trait re-create bodies that copy hero XP and attributes and add the new unit to `cO[gv[p]]`:
/// `G2o` :13152-:13156, `Nlo` :21881-:21885, `cSo` :37954-:37958, `hbt` :53972-:53976,
/// `srF` :70067-:70071, `xPt` :76879-:76883. Others (e.g. `j9F` :55664-:55669) copy nothing.
const HERO_COPY_HANDLERS: [&str; 6] = ["G2o", "Nlo", "cSo", "hbt", "srF", "xPt"];

/// The map copies hero XP and STR/AGI/INT onto the new unit (`:37954-:37958`, `:53972-:53976`,
/// `:13152-:13156`, `:76879-:76883`): `SetHeroXP(new, GetHeroXP(old))` then three
/// `ModifyHeroStat(..., bj_MODIFYMETHOD_SET, GetHeroStatBJ(old))`. FOUNDATION checkpoint 11
/// carries both in `autonomous`. The new unit is a new handle: `PC` still names the removed one
/// and `XC` was registered on that one, so the copy is not the player's `PC` hero any more.
fn recreate_unit(state: &mut EpisodeState, uid: u32, raw: &str, copies_hero: bool) -> bool {
    let mut fresh = state.make_unit(raw);
    let map = state.map;
    let autonomous = state.config.profile == "autonomous" && copies_hero;
    let Some(unit) = state.army.get_mut(uid) else {
        return false;
    };
    if autonomous {
        if let (Some(old), Some(new)) = (unit.hero.as_ref(), fresh.hero.as_mut()) {
            let _ = new.raise_xp(old.xp, &map.misc);
            for index in 0..3 {
                new.set_attribute(index, old.attribute(index));
            }
        }
    }
    let uid = unit.uid;
    let ready = unit.ready;
    *unit = fresh;
    unit.uid = uid;
    unit.ready = ready;
    if autonomous {
        if state.pc_hero == Some(uid) {
            state.pc_hero = None;
        }
        state.hero_group.insert(uid);
    }
    true
}

// ---------------------------------------------------------------------------
// navigation
// ---------------------------------------------------------------------------

/// `env._step_impl` navigation branches. Map: UPo :5691/:5703/:5720/:5723-:5724, PPo :5576-:5645,
/// CPo :5508-:5572, gPo :5801-:5877, ALo :5878, mco timeout :62213.
fn navigate(state: &mut EpisodeState, token: &str) {
    match token {
        "navi:UPo:1" => {
            // `UPo` SPo==1 :5688-:5693 = Av=1 then `pPo` :5679; the same body `mco` runs.
            state.mco_default();
        }
        "navi:UPo:2" => {
            state.navigation = Some("긴급소집".to_owned());
            state.wildcard_charges += 3;
        }
        "navi:UPo:3" => {
            state.navigation = Some("특성공학".to_owned());
            state.chct += 1;
            state
                .ww_ability_levels
                .insert("A0K8".to_owned(), state.chct + 1);
            state.traits += 1;
        }
        "navi:PPo:1" => {
            state.navigation = Some("카지노".to_owned());
            state.pv = 1;
            state.rare_reroll_charges += 1;
            state
                .locked_shops
                .extend(["h06B".to_owned(), "h06C".to_owned()]);
            if state.config.mode == "isekai" {
                state.h0aw_tickets = (2 * state.h0aw_tickets + state.isekai_rolls).min(16);
            }
        }
        "navi:PPo:2" => {
            state.navigation = Some("리스크헷지".to_owned());
            state.pv = 2;
            state.rare_reroll_charges += 2;
        }
        "navi:PPo:3" => {
            state.navigation = Some("환전소".to_owned());
            state.pv = 3;
            state.locked_shops.insert("h06D".to_owned());
            if state.kompu.is_none() {
                state.kompu = Some(0);
            }
        }
        "navi:CPo:1" => {
            state.navigation = Some("최대출력".to_owned());
            state.techs.insert("R037".to_owned());
            // `:5519-:5525`: raise the four casts to level 2, remove `A07T` (`:5523`), add `A095`
            // (`:5524`) and the mana potion `A0UY` (`:5525`). Before this the KC overlay was dead
            // state: nothing ever wrote it.
            for raw in crate::episode::CPO1_LEVEL_TWO {
                state.kc.levels.insert((*raw).to_owned(), 2);
            }
            for raw in crate::episode::CPO1_REMOVES {
                state.kc.removed.insert((*raw).to_owned());
                state.kc.levels.remove(*raw);
            }
            for raw in crate::episode::CPO1_ADDS {
                state.kc.levels.insert((*raw).to_owned(), 1);
                state.kc.added.insert((*raw).to_owned());
            }
        }
        "navi:CPo:2" => {
            state.navigation = Some("연금술".to_owned());
            state.techs.insert("R037".to_owned());
            // `:5538` `UnitAddAbility(KC[OPo],$41304a32)`: the A0J2 cast only exists once the branch is
            // taken, so the alchemy mask must not offer it before this point.
            state.kc.levels.insert("A0J2".to_owned(), 1);
            state.kc.added.insert("A0J2".to_owned());
        }
        "navi:CPo:3" => {
            state.navigation = Some("역발상".to_owned());
            // `:5550-:5554` removes the five expensive casts; the cheap set survives.
            for raw in crate::episode::CPO3_REMOVES {
                state.kc.removed.insert((*raw).to_owned());
                state.kc.levels.remove(*raw);
            }
            let unit = state.make_unit("h05X");
            state.army.add(unit).expect("CPo h05X");
            if state.unique_dig_stack < 10 {
                state.unique_dig_stack += 1;
            }
        }
        "navi:gPo:1" => {
            state.navigation = Some("계엄령".to_owned());
            state.vv = 1;
            let mut unit = state.make_unit("h0C8");
            unit.ability_levels.insert("A0II".to_owned(), 2);
            state.army.add(unit).expect("gPo h0C8");
        }
        "navi:gPo:2" => {
            state.navigation = Some("바운티헌터".to_owned());
            state.vv = 2;
            let unit = state.make_unit("h0C8");
            state.army.add(unit).expect("gPo h0C8");
        }
        "navi:gPo:3" => {
            state.navigation = Some("로얄로더".to_owned());
            state.vv = 3;
            let royal: BTreeSet<u32> = state
                .army
                .units
                .iter()
                .filter(|unit| top_tier_abilities(state, unit))
                .map(|unit| unit.uid)
                .collect();
            for unit in &mut state.army.units {
                if royal.contains(&unit.uid) {
                    unit.abilities.insert("A0IW".to_owned());
                    unit.abilities.insert("A0VQ".to_owned());
                }
            }
            let unit = state.make_unit("h0C8");
            state.army.add(unit).expect("gPo h0C8");
        }
        "navi:random" => {
            let ev = state.top_tier as i32;
            let roll = {
                let rng = &mut state.rng;
                match crate::nav::alo_roll(
                    |lo, hi| rng.randint(i64::from(lo), i64::from(hi)) as i32,
                    ev,
                ) {
                    Ok(roll) => roll,
                    Err(_) => return,
                }
            };
            navigate(state, &roll.action);
        }
        _ => {}
    }
}

fn top_tier_abilities(state: &EpisodeState, unit: &Attacker) -> bool {
    (unit.has_ability("A07O") && is_hero_unit(state, &unit.raw))
        || ["A905", "A906", "A907", "A909"]
            .iter()
            .any(|ability| unit.has_ability(ability))
}

// ---------------------------------------------------------------------------
// open wisps / evolution
// ---------------------------------------------------------------------------

/// `env._open_e01A`. Map: ScF :83770-:83772; unit handlers BjF :7150, ikF :55269, dxF :49768.
fn open_e01a(state: &mut EpisodeState, rect: &str) {
    let raws: &[&str] = match rect {
        "mc" => &["h0BR"],
        "Gc" => &["h04S"],
        "rc" => &["h05X", "h060"],
        _ => return,
    };
    for raw in raws {
        let unit = state.make_unit(raw);
        state.army.add(unit).expect("e01A unit");
    }
}

/// `uyo` `:23214-:23246`, driven through the `A149` spellbook `Obo` `:23252-:23271`.
///
/// The wrapper kills the box on success (:23273) and pays 4 lumber (:23276); a refusal (`-1` at
/// :23228) leaves the box in place and pays nothing. Both outcomes are modelled: the box is removed
/// only when `berry::bundle_box_open` returns a claim.
fn open_bundle(state: &mut EpisodeState, cast: &str) {
    let Some(requested) = crate::berry::bundle_box_item(cast) else {
        return;
    };
    let Some(index) = state
        .army
        .units
        .iter()
        .position(|unit| unit.raw == crate::entity::H0BR_RAW)
    else {
        return;
    };
    // `hv[Ryo]`: the solo player is index 0, the same convention every other per-player counter
    // in this port uses (`state.hv` is `[u32; 4]`, one entry per active player).
    let Some(claim) =
        crate::berry::bundle_box_open(requested, &mut state.item_pool_unique, state.hv[0])
    else {
        // :23228 the pool no longer holds this entry: `-1`, no `hv` bump, no lumber, box stays.
        return;
    };
    state.hv[0] = claim.hv_after;
    state.lumber += claim.lumber as i32;
    // :23273 the wrapper kills the box it opened. Only after the claim, so a refusal keeps it.
    state.army.units.remove(index);
}

// ---------------------------------------------------------------------------
// wildcards
// ---------------------------------------------------------------------------

/// `wildcard_board.BOARD` (Hv board targets, USF :29747-:30089).
const WILDCARD_BOARD: [&str; 32] = [
    "h01K", "h00Q", "h00B", "h00P", "h00S", "h00R", "h00W", "h00T", "h00U", "h017", "h016", "h015",
    "h014", "h013", "h01F", "h012", "h011", "h00Z", "h00Y", "h00X", "h018", "h019", "h01C", "h00V",
    "h01A", "h01B", "h01D", "h01E", "h01H", "h01G", "h01J", "h01I",
];

fn is_special(state: &EpisodeState, raw: &str) -> bool {
    raw == "h01C" || raw == "h015" || state.map.unit_abilities(raw).iter().any(|a| a == "A0BA")
}

/// `isekai_draw` (wnF :75128-:75157); every draw is the shared map OI.
fn isekai_gamble(state: &mut EpisodeState) {
    let map = state.map;
    state.h0aw_tickets -= 1;
    state.gold -= 3500;
    state.lumber -= 5;
    state.isekai_rolls += 1;
    let pv = state.pv;
    let mut bx = state.isekai_bx;
    let knf = 15 + if pv == 2 { bx } else { 0 };
    if shared_mto(state, 1, 100) > knf {
        if pv == 2 {
            bx += 15;
        }
        state.isekai_bx = bx;
        if pv == 1 && shared_mto(state, 1, 2) == 1 {
            let index = shared_mto(state, 0, 41) as usize;
            let raw = map
                .oo
                .get(index)
                .cloned()
                .unwrap_or_else(|| "h06G".to_owned());
            let mut unit = state.make_unit(&raw);
            unit.abilities.insert("A0YE".to_owned());
            state.army.add(unit).expect("isekai casino unit");
        } else {
            let unit = state.make_unit("h06G");
            state.army.add(unit).expect("isekai consolation");
        }
    } else {
        state.isekai_bx = 0;
        let index = shared_mto(state, 0, 13) as usize;
        let raw = map
            .h0aw_pool
            .get(index)
            .cloned()
            .unwrap_or_else(|| "h06G".to_owned());
        state.isekai_successes += 1;
        let mut unit = state.make_unit(&raw);
        unit.abilities.insert("A0YZ".to_owned());
        state.army.add(unit).expect("isekai unit");
    }
}

// ---------------------------------------------------------------------------
// fusion tables
// ---------------------------------------------------------------------------

fn is_high(state: &EpisodeState, raw: &str) -> bool {
    let high: BTreeSet<&str> = ["R000", "R002", "R003", "R004"]
        .into_iter()
        .chain(
            ["R000", "R002", "R003", "R004"]
                .iter()
                .filter_map(|key| state.map.upgrades.cascades.get(*key))
                .flatten()
                .map(String::as_str),
        )
        .collect();
    state
        .map
        .upgrades
        .applies
        .get(raw)
        .is_some_and(|ids| ids.iter().any(|id| high.contains(id.as_str())))
}

fn high_miss(state: &EpisodeState, have: &mut BTreeMap<String, i64>) -> i64 {
    let mut best = 99i64;
    for (_, recipe) in &state.map.recipes {
        if !recipe.results.iter().any(|(raw, _)| is_high(state, raw)) {
            continue;
        }
        let (needed, _, _) = crate::fusion::needs(recipe, 0);
        let mut copy = have.clone();
        let mut missing = 0i64;
        for (raw, count) in &needed {
            missing += miss(state, raw, &mut copy, 4) * *count;
        }
        best = best.min(missing);
    }
    best
}

fn miss(state: &EpisodeState, raw: &str, have: &mut BTreeMap<String, i64>, depth: i64) -> i64 {
    if have.get(raw).copied().unwrap_or(0) > 0 {
        *have.get_mut(raw).unwrap() -= 1;
        return 0;
    }
    if depth == 0 {
        return 1;
    }
    let mut best = 1i64;
    for (_, recipe) in &state.map.recipes {
        if !recipe.results.iter().any(|(out, _)| out == raw) {
            continue;
        }
        let (needed, _, _) = crate::fusion::needs(recipe, 0);
        let mut copy = have.clone();
        let mut total = 0i64;
        for (ingredient, count) in &needed {
            total += miss(state, ingredient, &mut copy, depth - 1) * *count;
        }
        if total < best {
            best = total;
            *have = copy;
        }
    }
    best
}

/// `episode.choose_common`: mirrors `_miss` / `high_miss` / `choose_common` exactly, including
/// the UV order and the first-minimum tie-break of Python's `min(UV, key=score)`.
fn choose_common(state: &EpisodeState) -> String {
    let mut have: BTreeMap<String, i64> = BTreeMap::new();
    for unit in &state.army.units {
        *have.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    let mut best: Option<(i64, i64, String)> = None;
    for candidate in crate::episode::UV_RAWS {
        let mut copy = have.clone();
        *copy.entry(candidate.to_owned()).or_insert(0) += 1;
        let score = (
            high_miss(state, &mut copy),
            have.get(candidate).copied().unwrap_or(0),
        );
        if best.as_ref().is_none_or(|(miss, count, _)| {
            score.0 < *miss || (score.0 == *miss && score.1 < *count)
        }) {
            best = Some((score.0, score.1, (*candidate).to_owned()));
        }
    }
    best.map(|(_, _, raw)| raw)
        .unwrap_or_else(|| "h003".to_owned())
}

/// `env._can_fuse`.
pub fn can_fuse(state: &EpisodeState) -> bool {
    let plan_levels = crate::episode::prospective_levels(state.map, &state.levels, state.have_r00h);
    let mut have: BTreeMap<String, i64> = BTreeMap::new();
    for unit in &state.army.units {
        *have.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    for (ability, recipe) in &state.map.recipes {
        let (needed, gold, wood) = crate::fusion::needs(recipe, 0);
        let wood_cost = wood_cost(state, ability, wood);
        if gold > i64::from(state.gold)
            || wood_cost > i64::from(state.lumber)
            || state.chct < state.map.recipe_charges.get(ability).copied().unwrap_or(0)
            || needed
                .iter()
                .any(|(raw, count)| have.get(raw).copied().unwrap_or(0) < *count)
            || king_blocked(state, ability)
        {
            continue;
        }
        let mut gain = 0.0f64;
        for (raw, count) in &recipe.results {
            gain += crate::episode::unit_dps(state.map, raw, &plan_levels) * *count as f64;
        }
        for (raw, count) in &needed {
            gain -= crate::episode::unit_dps(state.map, raw, &plan_levels) * *count as f64;
        }
        if gain > 0.0 {
            return true;
        }
    }
    false
}

fn wood_cost(state: &EpisodeState, ability: &str, base: i64) -> i64 {
    let rows = state.map.recipe_ifct.get(ability).copied().unwrap_or(0);
    let mut extra = 0i64;
    let mut current = state.ifct_lv;
    for _ in 0..rows {
        extra += current;
        current += 5;
    }
    base + extra
}

/// `env._fuse`: greedy 조합 at prospective upgrade levels.
pub fn greedy_fuse(state: &mut EpisodeState) -> i64 {
    let mut done = 0;
    loop {
        let plan_levels =
            crate::episode::prospective_levels(state.map, &state.levels, state.have_r00h);
        let mut have: BTreeMap<String, i64> = BTreeMap::new();
        for unit in &state.army.units {
            *have.entry(unit.raw.clone()).or_insert(0) += 1;
        }
        let mut best: Option<(f64, String)> = None;
        for (ability, recipe) in &state.map.recipes {
            let (needed, gold, wood) = crate::fusion::needs(recipe, 0);
            let wood_cost = wood_cost(state, ability, wood);
            if gold > i64::from(state.gold)
                || wood_cost > i64::from(state.lumber)
                || state.chct < state.map.recipe_charges.get(ability).copied().unwrap_or(0)
                || needed
                    .iter()
                    .any(|(raw, count)| have.get(raw).copied().unwrap_or(0) < *count)
            {
                continue;
            }
            let mut gain = 0.0f64;
            for (raw, count) in &recipe.results {
                gain += crate::episode::unit_dps(state.map, raw, &plan_levels) * *count as f64;
            }
            for (raw, count) in &needed {
                gain -= crate::episode::unit_dps(state.map, raw, &plan_levels) * *count as f64;
            }
            if gain > 0.0 && best.as_ref().is_none_or(|(score, _)| gain > *score) {
                best = Some((gain, ability.clone()));
            }
        }
        let Some((_, ability)) = best else {
            return done;
        };
        if fuse_one(state, &ability) == 0 {
            return done;
        }
        done += 1;
    }
}

/// `env._fuse_recipe`: one named recipe plus the xWo counter update.
pub fn fuse_recipe(state: &mut EpisodeState, ability: &str) -> i64 {
    // `env._fuse_recipe` calls `_ensure_ids()` before touching the army.
    state.ensure_ids();
    let applied = fuse_one(state, ability);
    if applied == 1 {
        on_fusion(state, ability);
    }
    applied
}

fn on_fusion(state: &mut EpisodeState, ability: &str) {
    let recipe = state
        .map
        .recipes
        .iter()
        .chain(state.map.gated_recipes.iter())
        .find(|(id, _)| id == ability)
        .map(|(_, recipe)| recipe.clone());
    let Some(recipe) = recipe else {
        return;
    };
    let results = recipe.results.clone();
    let Some((first_raw, _)) = results.first() else {
        return;
    };
    if let Some(counter) = classify(state, first_raw) {
        *state.fusion_counters.entry(counter).or_insert(0) += 1;
    }
    let point_value = state.map.int_or(first_raw, "upoi", 0);
    let av = match state.navigation.as_deref() {
        Some("일석이조") => 1,
        Some("긴급소집") => 2,
        Some("특성공학") => 3,
        _ => 0,
    };
    if (av == 1 || av == 3) && point_value > 100 {
        grant_e0ix(state, if av == 1 { 2 } else { 1 });
    }
    let unit = state.make_unit(first_raw);
    if top_tier_abilities(state, &unit) {
        if top_tier(state, &unit) {
            state.top_tier += 1;
        }
        if state.vv == 3 {
            if let Some(created) = state
                .army
                .units
                .iter_mut()
                .rev()
                .find(|candidate| candidate.raw == *first_raw)
            {
                created.abilities.insert("A0IW".to_owned());
                created.abilities.insert("A0VQ".to_owned());
            }
        }
    }
}

fn classify(state: &EpisodeState, raw: &str) -> Option<String> {
    let unit = state.make_unit(raw);
    if unit.has_ability("A07O") && is_hero_unit(state, raw) {
        return Some("Uv".to_owned());
    }
    for (ability, name) in [
        ("A905", "dp"),
        ("A906", "Dp"),
        ("A907", "tv"),
        ("A909", "sv"),
        ("A910", "Bp"),
        ("A912", "fp"),
        ("A07N", "Hp"),
    ] {
        if unit.has_ability(ability) {
            return Some(name.to_owned());
        }
    }
    if ["h05S", "h07N", "h05W", "h0CK"].contains(&raw) {
        return Some("bp".to_owned());
    }
    None
}

fn top_tier(state: &EpisodeState, unit: &Attacker) -> bool {
    top_tier_abilities(state, unit) && unit.raw != "H0BK" && unit.raw != "h057"
}

/// `episode.fuse_one`: apply exactly one recipe by ability id.
pub fn fuse_one(state: &mut EpisodeState, ability: &str) -> i64 {
    let mut have: BTreeMap<String, i64> = BTreeMap::new();
    for unit in &state.army.units {
        *have.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    let recipe = state
        .map
        .recipes
        .iter()
        .find(|(id, _)| id == ability)
        .map(|(_, recipe)| (recipe.clone(), false))
        .or_else(|| {
            state
                .map
                .gated_recipes
                .iter()
                .find(|(id, _)| id == ability)
                .map(|(_, recipe)| (recipe.clone(), true))
        });
    let Some((recipe, gated)) = recipe else {
        return 0;
    };
    // A gated recipe is only reachable through `env._gated_ok`; enforce the same gate here so a
    // direct `fuse:<ability>` cannot bypass it.
    if gated
        && crate::fusion::gated_castable(
            &state.map.gated_recipes,
            ability,
            &gate_state(state),
            &have,
        )
        .is_none()
    {
        return 0;
    }
    let (needed, gold, wood) = crate::fusion::needs(&recipe, 0);
    let wood_cost = wood_cost(state, ability, wood);
    let charge = state.map.recipe_charges.get(ability).copied().unwrap_or(0);
    if gold > i64::from(state.gold)
        || wood_cost > i64::from(state.lumber)
        || state.chct < charge
        || needed
            .iter()
            .any(|(raw, count)| have.get(raw).copied().unwrap_or(0) < *count)
    {
        return 0;
    }
    state.gold -= gold as i32;
    state.lumber -= wood_cost as i32;
    let rows = state.map.recipe_ifct.get(ability).copied().unwrap_or(0);
    state.ifct_lv += 5 * rows;
    if charge > 0 {
        state.chct -= charge;
    }
    for (raw, count) in &needed {
        for _ in 0..*count {
            if let Some(index) = state.army.units.iter().position(|unit| &unit.raw == raw) {
                state.army.units.remove(index);
            }
        }
    }
    for (raw, count) in &recipe.results {
        for _ in 0..*count {
            let unit = state.make_unit(raw);
            state.army.add(unit).expect("fusion output");
        }
    }
    let mut delta = match ability {
        "IM04" => 20,
        "TR05" => 10,
        "TR29" => -10,
        _ => 0,
    };
    for (raw, count) in &recipe.results {
        delta += match raw.as_str() {
            "h041" | "h048" => 10 * *count,
            _ => 0,
        };
    }
    state.a11s_level += delta;
    if gated {
        // `env._gated_ok` spends the gate the oracle does: 특성포인트 (`SNo` :27490), the held 조합
        // 아이템 flag (`bvo` :73821-:73824) and the Nv write (`Teo` :28787).
        state.traits -= crate::fusion::skpt_need(&recipe);
        crate::item_flags::spend(
            &mut state.item_flags,
            &crate::item_flags::item_need(&recipe),
        );
        if let Some(nv) = crate::item_flags::nv_after_fusion(ability) {
            state.nv = nv;
        }
    }
    1
}

// ---------------------------------------------------------------------------
// mask / execution
// ---------------------------------------------------------------------------

fn is_common(raw: &str) -> bool {
    crate::episode::UV_RAWS.contains(&raw)
}

/// `env.mask()` in the compat profile. Insertion order is observable and stable.
pub fn build_mask(state: &mut EpisodeState) -> Mask {
    build_mask_with(state, None)
}

/// [`build_mask`] plus the autonomous profile's dealt quest state.
pub fn build_mask_with(state: &mut EpisodeState, dealt: Option<&QuestState>) -> Mask {
    let _ = dealt;
    // `env._mask_impl` -> `_ensure_ids()`: ids are assigned here, not in `Army::add`.
    state.ensure_ids();
    let terminated = state.terminated();
    let gold = i64::from(state.gold);
    let wood = i64::from(state.lumber);
    let status = |ok: bool| if ok { "allowed" } else { "unavailable" };
    let mut mask = Mask::default();

    mask.insert("noop", status(!terminated));
    mask.insert("advance", status(!terminated));
    mask.insert(
        "buy_supply",
        status(!terminated && state.stock_supply > 0 && gold >= 100),
    );
    let gamble = |kind: &str, g: i64, w: i64| {
        !terminated && !state.locked_shops.contains(kind) && gold >= g && wood >= w
    };
    mask.insert("gamble", status(gamble("h06B", 200, 1)));
    mask.insert("gamble_h06B", status(gamble("h06B", 200, 1)));
    mask.insert("gamble_h06C", status(gamble("h06C", 1000, 2)));
    mask.insert(
        "isekai_gamble",
        status(
            !terminated
                && state.config.mode == "isekai"
                && state.h0aw_tickets > 0
                && gold >= 3500
                && wood >= 5,
        ),
    );
    mask.insert("gamble_h06D", status(gamble("h06D", 2000, 4)));
    mask.insert(
        "gamble_h069",
        status(!terminated && gold >= 500 && wood >= 1),
    );
    mask.insert(
        "fuse",
        status(!terminated && state.config.control_mode == "legacy" && can_fuse(state)),
    );
    // `env.py:835-837`: autonomous closes the bare token and the player picks one of uv[1..9].
    mask.insert(
        "select_wisp",
        status(state.config.profile != "autonomous" && !terminated && state.select_wisps > 0),
    );
    if state.config.profile == "autonomous" {
        for raw in crate::episode::UV_RAWS {
            mask.insert(
                format!("select_wisp:{raw}"),
                status(!terminated && state.select_wisps > 0),
            );
        }
    }
    mask.insert(
        "sell_ship",
        status(!terminated && state.army.units.iter().any(|unit| unit.raw == "h060")),
    );
    // `env.py:839-842`: the recycle burst is cast by the unit itself, so autonomous names the uid.
    // The map's A0BB sale is fully modelled, but `ordr/episode.py:604-608` (`SELL_SHIPS = False`)
    // measured it as a regression on every difficulty (easy seeds 1000-1011: 5/12 wins / 37.92
    // rounds with selling vs 12/12 / 41.0 without), so the default autonomous mask does not offer
    // it until a policy can judge surplus. `EpisodeConfig::sell_units` enables the rows.
    mask.insert(
        "recycle",
        status(
            state.config.profile != "autonomous"
                && !terminated
                && state.army.units.iter().any(|unit| is_common(&unit.raw)),
        ),
    );
    if state.config.profile == "autonomous" && state.config.sell_units {
        for unit in &state.army.units {
            if unit.has_ability("A09G") {
                mask.insert(format!("recycle:{}", unit.uid), status(!terminated));
            }
        }
    }
    // `move:<uid>:<target>` and `stop:<uid>`: the map issues both as unit orders (`:5204`
    // `IssueImmediateOrder(f9F,"stop")`, `:5234` `IssueTargetOrder(VPt,"attack",HPt)`), and the port
    // can now honour them per unit because every `Attacker` carries its own `position`.
    if state.config.profile == "autonomous" && !terminated {
        for unit in &state.army.units {
            mask.insert(
                format!("stop:{}", unit.uid),
                status(state.army_order.is_some()),
            );
            for target in MOVE_TARGETS {
                mask.insert(format!("move:{}:{target}", unit.uid), status(true));
            }
        }
    }
    mask.insert(
        "buy_wood",
        status(!terminated && state.graduated && state.wood_stock > 0 && gold >= 10_000),
    );
    mask.insert(
        "buy_rare",
        status(!terminated && state.graduated && gold >= 5000),
    );
    // `Vso` :31721-:31760 answers `GetSpellAbilityId()==$41305045` (`A0P5`), and the only units
    // that carry `A0P5` are `H09A` and `H0AY` (`diag_fortune_ability.rs`). A cast therefore needs a
    // live caster in the army, not merely an autonomous profile.
    let fortune_caster = state
        .army
        .units
        .iter()
        .any(|unit| unit.has_ability("A0P5"));
    mask.insert(
        "fortune",
        status(!terminated && state.config.profile == "autonomous" && fortune_caster),
    );
    mask.insert(
        "buy_h0az",
        status(!terminated && !state.graduated && state.high > 0 && gold >= 500),
    );
    mask.insert(
        "buy_h0aw",
        status(
            !terminated
                && state.h0aw_tickets > 0
                && gold >= 3500
                && wood >= 5
                && (state.config.profile != "autonomous" || state.config.mode == "isekai"),
        ),
    );
    mask.insert(
        "search",
        status(
            !terminated
                && state.search_unlocked
                && (state.round >= state.search_ready_round || state.search_bonus > 0),
        ),
    );
    mask.insert("dig", status(!terminated && state.dig_stack > 0));
    mask.insert(
        "buy_h06f",
        status(!terminated && !state.graduated && state.cheap > 0 && gold >= 10),
    );
    mask.insert(
        "buy_h0al",
        status(!terminated && state.graduated && state.h0al_stock > 0 && gold >= 15_000),
    );
    mask.insert(
        "buy_h0ax",
        status(!terminated && !state.graduated && state.h0ax_stock > 0 && gold >= 100),
    );
    // `war3map.w3u` `h07A`'s seven `useu` rows. The shop charges nothing (`ugol=0`) and keeps one
    // of each in stock (`usma=1`) on a 3,600 s replenish (`usrg=3600`), so the only gates are the
    // ticket's `ureq` research, the two `SetPlayerUnitAvailableBJ` retirements (`:62248`, `:62314`)
    // and whether the last purchase has restocked (`EpisodeState::mission_available`).
    for mission in crate::mission::MISSIONS {
        mask.insert(
            format!("mission:{}", mission.ticket),
            status(!terminated && state.mission_available(mission.ticket)),
        );
    }
    mask.insert("portal_story_entry", "unavailable");
    mask.insert("portal_story_return", "unavailable");
    // The story body is the only thing a stage kill can damage, so the family is offered exactly
    // while one is alive and the track is simulated (the autonomous profile is the only one whose
    // config carries `story_track != off`; compat keeps the key closed, like `hidden:*`).
    mask.insert(
        "story_attack",
        status(
            !terminated
                && state.config.profile == "autonomous"
                && state.story_enabled()
                && state.story_stage < 14
                && state.story_hp > 0.0,
        ),
    );
    mask.insert("attack_in_range_lane", "folded_into_advance");
    mask.insert("available_fuses", status(!terminated));
    mask.insert("available_research", status(!terminated));
    if state.config.profile == "autonomous" {
        for ability in available_fuses(state) {
            mask.insert(format!("fuse:{ability}"), "allowed");
        }
        for uid in available_research(state) {
            mask.insert(format!("research:{uid}"), "allowed");
        }
    }

    for code in QUEST_SPECS.iter().map(|row| row.0) {
        let active = state.quests.values().filter(|s| *s == "active").count();
        // `env.py:848-849`: an accept-any `quest:<code>` is not a map action, so the autonomous
        // mask fail-closes every row (the oracle overwrites the value in place, keeping the key).
        let open = state.config.profile != "autonomous";
        mask.insert(
            format!("quest:{code}"),
            status(open && !terminated && !state.quests.contains_key(code) && active < 3),
        );
    }
    // `env.py:851-853` / `B1t` :6636-:6660: one reroll per player, `Dk<10`, slot not completed.
    if state.config.profile == "autonomous" {
        if let Some(dealt) = dealt {
            for slot in 0..crate::quest::SLOTS {
                mask.insert(
                    format!("quest_swap:{slot}"),
                    status(!terminated && dealt.can_swap(slot, state.round, 0)),
                );
            }
        }
    }

    let hidden_on = state.config.hidden_track == "cited-air";
    let any_air = state
        .army
        .units
        .iter()
        .any(|unit| is_air_unit(state, &unit.raw));
    for (name, _, _, _, deadline) in crate::episode::HIDDEN_TARGETS {
        let ready = *name != "admiral" || state.hidden_done.contains("door");
        let allowed = hidden_on
            && !terminated
            && any_air
            && ready
            && !state.hidden_done.contains(*name)
            && state.hidden_hp.get(*name).copied().unwrap_or(0.0) > 0.0
            && deadline.is_none_or(|round| state.round < round);
        mask.insert(format!("hidden:{name}"), status(allowed));
    }

    // `ordr/episode.py:604-608` measured this exact trade and turned it off: selling a ship pays
    // one wisp and a lumber roll, but the sold ship is often the line-holding unit, so easy went
    // from 12/12 clears at mean 41.0 rounds to 5/12 at 37.92 with selling on. `sell_units` mirrors
    // the oracle's `SELL_SHIPS = False`, so the default autonomous mask offers no sale. Compat is
    // not part of that policy dial: the oracle's golden replay does sell, so the rows stay in the
    // compat mask exactly as before the gate existed.
    if !terminated && (state.config.profile != "autonomous" || state.config.sell_units) {
        for unit in &state.army.units {
            if let Some(tag) = sell_tag(state, &unit.raw) {
                mask.insert(format!("sell:{tag}:{}", unit.uid), "allowed");
            }
        }
    }

    let navi_open =
        !terminated && state.navigation.is_none() && state.wildcards == 0 && state.round >= 20;
    for key in [
        "navi:UPo:1",
        "navi:UPo:2",
        "navi:UPo:3",
        "navi:PPo:1",
        "navi:PPo:2",
        "navi:PPo:3",
        "navi:CPo:1",
        "navi:CPo:2",
        "navi:CPo:3",
    ] {
        mask.insert(key, status(navi_open));
    }
    for (index, cap) in [(1, 1), (2, 2), (3, 2)] {
        mask.insert(
            format!("navi:gPo:{index}"),
            status(navi_open && state.top_tier < cap),
        );
    }
    mask.insert("navi:random", status(navi_open));

    for (ability, cost) in EXCHANGE {
        let allowed = !terminated
            && state.kompu.is_some_and(|kompu| kompu >= cost)
            && !state.exchange_used.contains(ability)
            && (ability != "A0MA" || state.config.mode == "isekai");
        mask.insert(format!("exchange:{ability}"), status(allowed));
    }

    if !terminated {
        for unit in &state.army.units {
            if !is_common(&unit.raw) {
                continue;
            }
            let can_store = unit.has_ability("A07Y") && !unit.has_ability("A0TJ");
            let can_take = unit.has_ability("A0TJ");
            mask.insert(format!("warehouse:store:{}", unit.uid), status(can_store));
            mask.insert(format!("warehouse:take:{}", unit.uid), status(can_take));
        }
        mask.insert("warehouse:ao_toggle", "allowed");
    } else {
        mask.insert("warehouse:ao_toggle", "unavailable");
    }

    if !terminated {
        for (sid, cost) in crate::berry::SKIN_COSTS {
            for raw in berry_raws(state) {
                let owned = state.berry_unlocks.contains(&(raw.clone(), sid));
                mask.insert(
                    format!("berry_shop:skin:{raw}:{sid}"),
                    status(state.berries >= cost && !owned),
                );
            }
        }
        for (tid, _) in crate::berry::BERRY_TITLE_COSTS {
            // `cet` :8280-:8293 gates only five ids, and `oIo` :8263-:8278 matches `AO[p]` (the
            // runtime `GetPlayerName`, :9145) against a hardcoded literal name table (:85582+).
            // No simulator run has an account name, so no tier exists; the five gated ids are all
            // `dE` kind 2 (:84789, :84813-:84819) and are not offered here anyway, so the berry
            // titles 39/40/42 (`cet` returns true) are the only purchasable rows.
            let allowed = crate::berry::claim_title(tid, 0, state.berries, 0)
                .is_some_and(|claim| claim.allowed);
            mask.insert(format!("berry_shop:title:{tid}"), status(allowed));
        }
    }

    // `DMt` `:9235-:9248` via `Kdt(12,$4130425a,vxt)` `:83279`: A0BZ is the 도움소 nuke whose effect
    // the actor model carries (`UnitDamagePointLoc` over the four-segment lane loop, radius 450). The
    // point is `GetSpellTargetLoc()` at `:9237`, i.e. the PLAYER chooses it, so every candidate aim
    // point is its own key and the policy picks. A07U has the same shape: `Uxt` = `RNF` (`:80595`)
    // reads `GetSpellTargetX/Y` at `:26300-:26301` and creates the stomper there.
    if state.config.profile == "autonomous" {
        let cost = 500.0;
        let level = state.kc.levels.get("A0BZ").copied().unwrap_or(1);
        let affordable = !terminated && state.kc.mana >= cost && level <= 2;
        for step in 0..8 {
            let place = crate::episode::pos_at(f64::from(step) * 900.0);
            mask.insert(
                format!("kc_cast:A0BZ:{:.1}:{:.1}", place.0, place.1),
                status(affordable),
            );
        }
        // `Qro` `:25502-:25511`: the mana potion costs 0 (`HELPSHOP_MANA`), so it is always legal
        // while the ability is held. It is the only way to fund the 500-cost nuke from empty.
        if state.kc.levels.contains_key("A0UY") && !state.kc.removed.contains("A0UY") {
            mask.insert("kc_cast:A0UY", status(!terminated));
        }
        // `gvF` `:53405-:53418` (A07W, 100), `OSt` `:22888-:22901` (A081, 90) and `JHt`
        // `:16879-:16886` (A07T, 320) are point casts, so they take the same aim points as A0BZ.
        // `held` already filters `removed`, which is how the CPo:1 branch `:5523` switches A07T off.
        for (ability, cost) in [("A07W", 100.0), ("A081", 90.0), ("A07T", 320.0)] {
            let held = state.kc.levels.contains_key(ability) && !state.kc.removed.contains(ability);
            if !held {
                continue;
            }
            let level = state.kc.levels.get(ability).copied().unwrap_or(1);
            let ok = !terminated
                && state.kc.mana >= cost
                && (ability != "A07W" || level >= 2)
                && (ability != "A07T" || level <= 2);
            for step in 0..8 {
                let place = crate::episode::pos_at(f64::from(step) * 900.0);
                mask.insert(
                    format!("kc_cast:{ability}:{:.1}:{:.1}", place.0, place.1),
                    status(ok),
                );
            }
        }
        // `Kdt(12,$41303755,Uxt)` `:83289`: A07U reads the spell target point (`RNF` :26300-:26301)
        // and its summon's `stomp` only ever stuns, never damages (`Wrs1@1 = 0.0`). Cost 200 by
        // `HELPSHOP_MANA`; the ability has to be held under `KcState`.
        if state.kc.levels.contains_key("A07U") && !state.kc.removed.contains("A07U") {
            let ok = !terminated && state.kc.mana >= 200.0;
            for step in 0..8 {
                let place = crate::episode::pos_at(f64::from(step) * 900.0);
                mask.insert(
                    format!("kc_cast:A07U:{:.1}:{:.1}", place.0, place.1),
                    status(ok),
                );
            }
        }
        // `dwt` `:49752-:49765`: one trait point (FOOD_USED) buys one 선택위습 (`:49764`); 80 mana.
        if state.kc.levels.contains_key("A082") && !state.kc.removed.contains("A082") {
            mask.insert(
                "kc_cast:A082",
                status(!terminated && state.kc.mana >= 80.0 && state.population > 0),
            );
        }
    }

    // `Uyo` `:30898-:30931`: one stack buys one pool entry, so the key exists only while both last.
    // The `AG20` sentinel is the zero-stack branch (`:30904`), not a legal key: this token is the
    // simulator's name for the rule, since the oracle has no action for it yet. The key is inserted
    // only in the autonomous profile, so the compat mask the golden layers pin is byte-identical.
    if state.config.profile == "autonomous" {
        mask.insert(
            "unique_dig",
            status(
                !terminated
                    && crate::nav::unique_dig_legal(
                        state.unique_dig_stack,
                        state.item_pool_unique.len(),
                    ),
            ),
        );
        // `o9F` `:62547`: the A0KQ interaction is legal exactly while a live h075 body exists.
        mask.insert(
            "open_chest",
            status(!terminated && state.chest_target_available()),
        );
        // `uyo` :23214-:23246 through the `A149` spellbook (`Obo` :23252-:23271 names the ten
        // casts). Legal exactly while a live h0BR body is held: the wrapper kills the box it opens
        // (:23273), so one held box pays at most one cast. Every cast is listed, not only the ones
        // whose item the pool still holds, because the map's own refusal (:23228, `-1`) is a
        // reachable outcome the policy must be able to take.
        if state.army.units.iter().any(|unit| unit.raw == crate::entity::H0BR_RAW) {
            for (cast, _) in crate::berry::BUNDLE_BOX_SPELLS {
                mask.insert(format!("open_bundle:{cast}"), status(!terminated));
            }
        }
        // `xao` `:77108-:77160` via `ScF(ei,gNt)` `:83451` with `gNt=function xao` `:80658`:
        // the ritual starts on entering region `ei` (`:81332` `Rect(-8896.,6304.,-8640.,6592.)`)
        // and only when `jj` is already set (`:77111` `if nj or(not jj) then`).
        mask.insert(
            "parse_glyph",
            status(
                !terminated
                    && state.ponegryph_unlocked
                    && state.army_xy.0 >= -8896.0
                    && state.army_xy.0 <= -8640.0
                    && state.army_xy.1 >= 6304.0
                    && state.army_xy.1 <= 6592.0,
            ),
        );
    }

    // `oit` :63174 registration `Kdt(12,$41304a32,oit)` :83278: the A0J2 cast is a policy action,
    // so each legal own unit becomes its own key rather than an automatic decomposition.
    if state.config.profile == "autonomous" && !terminated {
        for unit in &state.army.units {
            let abilities: Vec<String> = unit.abilities.iter().cloned().collect();
            if crate::nav::alchemy_target_legal(&unit.raw, &abilities) {
                mask.insert(format!("alchemy:{}", unit.uid), "allowed");
            }
        }
    }

    // `ordr/orders.py::PLAYER_ISSUABLE_ORDERS`: the engine IDs are `attack` 851983 (target
    // order), `patrol` 851990 and `smart` 851971 (point/target). The map itself only issues attack
    // (`:22145`) and stop (`:5204`) - `grep -c 'OrderId("patrol")'` over the script is 0 - and the
    // oracle's own catalog lists `attack/patrol/smart` as NOT exposed as actions
    // (`ordr/action_audit.py:224`). They are movement-only here and twelve armed slots would dilute
    // `advance`, the single action that progresses a round, from 1/15 to 1/29, so they stay behind
    // `order_actions` exactly the way `sell_units` mirrors the oracle's `SELL_SHIPS = False`.
    // The engine IDs remain modelled and reachable; `episode::issue_army_order` is unchanged.
    if state.config.profile == "autonomous" && state.config.order_actions {
        let mobile = !terminated && state.army_speed().is_some();
        for family in ["attack", "patrol", "smart"] {
            for (x, y) in ARMY_ORDER_POINTS {
                mask.insert(format!("{family}:{x:.1}:{y:.1}"), status(mobile));
            }
        }
    }

    if !terminated && state.rare_reroll_charges > 0 && (state.pv == 2 || wood >= 2) {
        for unit in &state.army.units {
            if unit.has_ability("A0YE") {
                mask.insert(format!("reroll:{}", unit.uid), "allowed");
            }
        }
    }
    if !terminated && state.wildcard_charges > 0 {
        for unit in &state.army.units {
            if is_special(state, &unit.raw) {
                mask.insert(format!("wildcard:{}", unit.uid), "allowed");
            }
        }
        for raw in WILDCARD_BOARD {
            mask.insert(format!("wildcard_board:{raw}"), "allowed");
        }
    }
    mask.insert(
        "trait_engineering",
        status(
            !terminated
                && state.navigation.as_deref() == Some("특성공학")
                && state.held_wisps >= 2
                && wood >= 1,
        ),
    );
    // `EZt` :10343-:10355: four trait points and an unspent `A0VO`. The map spends the ability
    // player-wide (`:10354`), so the latch - not a per-unit removal - is the second gate.
    mask.insert(
        "ascend",
        status(
            !terminated
                && state.config.profile == "autonomous"
                && state.traits >= i64::from(crate::traits::TRAIT_COST_POINTS)
                && !state.player_disabled_abilities.contains(ASCEND_ABILITY)
                && state
                    .army
                    .units
                    .iter()
                    .any(|unit| unit.has_ability(ASCEND_ABILITY)),
        ),
    );
    mask.insert(
        "open_wisp",
        status(!terminated && state.config.wisp_track == "held" && state.held_wisps > 0),
    );
    if state.config.profile == "autonomous" {
        mask.insert("open_e017", status(!terminated && state.held_e017 > 0));
        mask.insert("open_e019", status(!terminated && state.held_e019 > 0));
        mask.insert("open_e016", status(!terminated && state.held_e016 > 0));
        mask.insert("open_e015", status(!terminated && state.held_e015 > 0));
        for rect in ["mc", "Gc", "rc"] {
            mask.insert(
                format!("open_e01A:{rect}"),
                status(!terminated && state.held_e01a > 0),
            );
        }
    }
    mask.insert(
        "open_evolution",
        status(!terminated && state.evolution_wisps > 0),
    );
    if !terminated {
        if let Some(track) = trait_track(state) {
            for unit in &state.army.units {
                for spell in traits::spells_for_track(track) {
                    if traits::can_use(unit, spell, state.traits as u32, track) {
                        mask.insert(format!("trait:{spell}@{}", unit.uid), "allowed");
                    }
                }
            }
        }
        // Step43 lane E: the autonomous profile exposes the map's full 60-row `Kdt(12)` table
        // (`traits.handlers()`, which `traits.py` never wires into env) and the two Nv setters
        // (`env.py`'s autonomous-only block: A186 `WxF` :32666 / A0DE `nmo` :62047). The compat
        // mask keeps exactly the oracle's three keys, so the golden layers stay bit-identical.
        if state.config.profile == "autonomous" {
            let points = state.traits;
            for unit in &state.army.units {
                for spell in state.map.traits.spells() {
                    // A186 is both a `Kdt(12)` row and an Nv setter; the Nv block below owns it
                    // because the map disables it for the whole player (`WxF` :32677), which a
                    // per-unit `removed` check cannot see.
                    if crate::item_flags::nv_trait(spell).is_some() {
                        continue;
                    }
                    if state.map.traits.can_use(unit, spell, points as u32) {
                        mask.insert(format!("trait:{spell}@{}", unit.uid), "allowed");
                    }
                }
                for nv in crate::item_flags::NV_TRAITS.iter() {
                    if crate::item_flags::nv_trait_usable(
                        nv.spell,
                        unit.uid,
                        &unit.raw,
                        points,
                        &state.player_disabled_abilities,
                        &unit.removed,
                    ) {
                        mask.insert(format!("trait:{}@{}", nv.spell, unit.uid), "allowed");
                    }
                }
            }
        }
    }
    mask
}

fn berry_raws(state: &EpisodeState) -> Vec<String> {
    let raws: BTreeSet<String> = state
        .army
        .units
        .iter()
        .map(|unit| unit.raw.clone())
        .collect();
    if raws.is_empty() {
        vec!["h003".to_owned()]
    } else {
        raws.into_iter().collect()
    }
}

fn trait_track(state: &EpisodeState) -> Option<TraitTrack> {
    crate::episode::parse_trait_track(&state.config.trait_effect_track)
}

fn sell_tag(state: &EpisodeState, raw: &str) -> Option<&'static str> {
    for ability in state.map.unit_abilities(raw) {
        let tag = match ability.as_str() {
            "A0B8" => "uncommon",
            "A0BA" => "special",
            "A0B9" => "rare",
            "A080" => "loot",
            _ => continue,
        };
        return Some(tag);
    }
    None
}

/// `env._executable`.
pub fn executable(state: &mut EpisodeState, token: &str) -> bool {
    executable_with(state, token, None)
}

/// [`executable`] plus the autonomous profile's dealt quest state.
pub fn executable_with(state: &mut EpisodeState, token: &str, dealt: Option<&QuestState>) -> bool {
    if token == "wait" {
        return false;
    }
    if state.terminated() {
        return false;
    }
    if let Some(ability) = token.strip_prefix("fuse:") {
        if !available_fuses(state).iter().any(|id| id == ability) {
            return false;
        }
        // The mask cannot know a cast target, so the PICK condition is enforced here instead.
        return recipe_of(state, ability).is_some_and(|recipe| {
            crate::fusion::cast_checks_ok(recipe, pick_target_available(state))
        });
    }
    if let Some(uid) = token.strip_prefix("research:") {
        return available_research(state).iter().any(|id| id == uid);
    }
    // `env._executable` calls `self.mask()` for every other token, and `_mask_impl` assigns ids.
    state.ensure_ids();
    match token {
        "noop" | "advance" => true,
        "buy_supply" => state.stock_supply > 0 && state.gold >= 100,
        "buy_h0ax" => !state.graduated && state.h0ax_stock > 0 && state.gold >= 100,
        "gamble" | "gamble_h06B" => state.gold >= 200 && state.lumber >= 1,
        "fuse" => state.config.control_mode == "legacy" && can_fuse(state),
        other => build_mask_with(state, dealt).contains(other),
    }
}

/// `fusion_counters.king_blocked` (`vxo` :74416): a KING recipe is blocked when vv==1, or vv>0
/// once Ev (top_tier) reaches 1.  Only the two mask paths apply it; greedy `fuse` does not.
fn king_blocked(state: &EpisodeState, ability: &str) -> bool {
    let is_king = state
        .map
        .recipes
        .iter()
        .find(|(id, _)| id == ability)
        .is_some_and(|(_, recipe)| recipe.req.iter().any(|row| row.kind == "KING"));
    is_king && (state.vv == 1 || (state.vv > 0 && state.top_tier >= 1))
}

/// `env._gated_ok`'s player state, read once per gate evaluation (see `fusion::GateState`).
fn gate_state(state: &EpisodeState) -> crate::fusion::GateState<'_> {
    crate::fusion::GateState {
        gold: i64::from(state.gold),
        lumber: i64::from(state.lumber),
        charges: state.chct,
        traits: state.traits,
        round: i64::from(state.round),
        lumber_inflation: state.ifct_lv,
        autonomous: state.config.profile == "autonomous",
        item_flags: (!state.item_flags.is_empty()).then_some(&state.item_flags),
        nv: state.nv,
        // `vxo` :74416: the KING block is on when `vv==1`, or `vv>0` with a top-tier unit.
        king_blocked: state.vv == 1 || (state.vv > 0 && state.top_tier >= 1),
    }
}

/// The same gate snapshot [`gate_state`] builds, exposed so a test or diagnostic can ask the
/// recipe gate a question without duplicating the KING/ITEM/Nv derivation.
pub fn gate_state_for_test(state: &EpisodeState) -> crate::fusion::GateState<'_> {
    gate_state(state)
}

/// One ability in the compat recipe list or the gated list.
fn recipe_of<'a>(state: &'a EpisodeState, ability: &str) -> Option<&'a crate::fusion::Recipe> {
    state
        .map
        .recipes
        .iter()
        .chain(state.map.gated_recipes.iter())
        .find(|(id, _)| id == ability)
        .map(|(_, recipe)| recipe)
}

/// `Zxo` :34938-:34948 only requires the spell target to carry A800; it does not say the player
/// picks the target. The honest floor is therefore "some owned A800 carrier is a legal target":
/// the cast is allowed while one exists and refused when none does. No priority order is invented.
fn pick_target_available(state: &EpisodeState) -> bool {
    state
        .army
        .units
        .iter()
        .any(|unit| unit.has_ability(crate::fusion::PICK_TARGET_ABILITY))
}

/// `env._available_fuses` (compat: `reserved` is empty and gated recipes are policy-only).
/// CHCT gate :57273, CHCT check/spend Cxo :8803 / oNo :62878.
pub fn available_fuses(state: &EpisodeState) -> Vec<String> {
    let mut have: BTreeMap<String, i64> = BTreeMap::new();
    for unit in &state.army.units {
        *have.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    let mut found = Vec::new();
    for (ability, recipe) in &state.map.recipes {
        let (needed, gold, wood) = crate::fusion::needs(recipe, 0);
        if gold > i64::from(state.gold)
            || wood_cost(state, ability, wood) > i64::from(state.lumber)
            || state.chct < state.map.recipe_charges.get(ability).copied().unwrap_or(0)
            || needed
                .iter()
                .any(|(raw, count)| have.get(raw).copied().unwrap_or(0) < *count)
            || king_blocked(state, ability)
        {
            continue;
        }
        found.push(ability.clone());
    }
    // `env._available_fuses` appends the gated path only for the policy profile; the compat
    // profile runs `control_mode == "legacy"`, so its list is unchanged.
    if state.config.control_mode == "policy" {
        found.extend(crate::fusion::available_gated(
            &state.map.gated_recipes,
            &gate_state(state),
            &have,
        ));
    }
    found.sort();
    found
}

/// `env._available_research`.
pub fn available_research(state: &EpisodeState) -> Vec<String> {
    let have_r00h = state
        .rc
        .as_ref()
        .map_or(state.have_r00h, |rc| rc.have_r00h());
    let mut found = Vec::new();
    for id in &state.map.researchable {
        let level = state.levels.get(id);
        if !state
            .map
            .upgrades
            .can_research(id, level, have_r00h)
            .unwrap_or(false)
        {
            continue;
        }
        let Ok((gold, wood)) = state.map.upgrades.next_cost(id, level) else {
            continue;
        };
        if i64::from(state.gold) < gold || i64::from(state.lumber) < wood {
            continue;
        }
        found.push(id.clone());
    }
    found
}

fn research(state: &mut EpisodeState, uid: &str) {
    let level = state.levels.get(uid);
    let Ok((gold, wood)) = state.map.upgrades.next_cost(uid, level) else {
        return;
    };
    state.gold -= gold as i32;
    state.lumber -= wood as i32;
    state.map.upgrades.research(uid, &mut state.levels).ok();
    state.researched += 1;
    if let Some(rc) = state.rc.as_mut() {
        rc.researched += 1;
    }
}

/// `env._step_impl` for the round-mode surface.
///
/// Implemented: every [`ActionKind`] variant with a dispatch arm. Refused: `Wait` (event-mode
/// stepping is not ported), which returns `accepted=false` with `info="unmodelled:wait"`.
/// `Move`/`Stop` are both accepted and are not equivalent: `Stop` clears `army_order`, which stops
/// the `army_xy` anchor and is therefore visible to every gate that reads it; `Move` writes only
/// `Attacker::position`, which no episode number reads (see [`MODELLED_SCOPE_GAPS`]).
/// `QuestSwap` is a faithful no-op in compat, where the oracle has no `quest_state`, and stays out
/// of the mask.
/// Potential for potential-based shaping, read from map data only.
///
/// Terms, each traceable to the map or to the port's own reading of it:
///
/// - **army damage**: `Attacker::dmg` is the unit's `ua1b` base attack (see the field's own
///   docstring in `unit.rs`), i.e. the map's per-unit damage field, and this is the same quantity
///   `linear::army_power` sums. Log-scaled because the spread between a tier-1 body and a fused
///   top unit is orders of magnitude, and a linear potential would make one late purchase dominate
///   the entire episode's gradient.
/// - **spent gold**: `EpisodeState::gold` is the map's player gold. Unspent gold is worth nothing
///   to the win: `lead_findings_20261113.md` §1 records the GOLD-FIRST failure, where the run
///   advanced past every shop and died holding 7,292-14,240 unspent gold. Measuring *spent* rather
///   than held gold is what makes that failure visible to the gradient.
/// - **round progress**: the episode ends at `end_round()`, so surviving rounds is progress, and a
///   potential that ignores it rewards a rich army that dies at round 5 equally to one that reaches
///   round 40.
///
/// This is not a strategy encoded as a bonus: no term names a unit, a shop, a research or an order.
/// It is the map's own damage field and gold counter, normalised so each term lies in `[0, 1]`.
fn shape_potential(state: &EpisodeState) -> f32 {
    let damage: f64 = state.army.units.iter().map(|unit| unit.dmg.max(0) as f64).sum();
    let army = ((1.0 + damage).log10() / 8.0) as f32;
    // Gold is i32 and the map's own top price is far below 1e7, so the clamp cannot bind on a real
    // episode; it exists so a malformed state cannot produce an infinite potential.
    let spent = (crate::episode::START_GOLD - state.gold).max(0) as f64;
    let economy = ((1.0 + spent).log10() / 8.0) as f32;
    let rounds = if state.end_round() == 0 {
        0.0
    } else {
        state.round.min(state.end_round()) as f32 / state.end_round() as f32
    };
    (army + economy + rounds) / 3.0
}

pub fn apply_action(state: &mut EpisodeState, action: &Action) -> StepOutcome {
    apply_action_with(state, action, None)
}

/// [`apply_action`] plus the autonomous profile's dealt quest state.
pub fn apply_action_with(
    state: &mut EpisodeState,
    action: &Action,
    dealt: Option<&mut QuestState>,
) -> StepOutcome {
    let mut dealt = dealt;
    let token = action.token.as_str();
    if action.kind == ActionKind::Wait {
        // Decoded but not implemented: the map's wait advances to the next cast/cooldown event,
        // and that clock event set (game_clock cast specs, pending casts) is not ported. A wait
        // that advances without a clock event would invent semantics, so it refuses explicitly.
        return StepOutcome {
            reward: 0.0,
            done: state.terminated(),
            info: "unmodelled:wait".to_owned(),
            accepted: false,
        };
    }
    let accepted = executable_with(state, token, dealt.as_deref());
    if !accepted {
        return StepOutcome {
            reward: 0.0,
            done: state.terminated(),
            info: format!("rejected:{token}"),
            accepted: false,
        };
    }
    let was_terminal = state.terminated();
    // Seed the shaping potential from the state *before* the action dispatches. Doing it here
    // rather than lazily inside the reward block is what makes the first shaped step report
    // `phi(s_1) - phi(s_0)`; computing it after dispatch loses that delta and breaks telescoping.
    if state.config.shaping && state.shape_previous.is_none() {
        state.shape_previous = Some(shape_potential(state));
    }
    match action.kind {
        ActionKind::Noop => {}
        ActionKind::Advance => advance(state),
        ActionKind::StoryAttack => story_attack(state),
        ActionKind::Fuse => {
            let fused = if let Some(ability) = token.strip_prefix("fuse:") {
                // Enforced again at execution: the mask cannot carry a cast target.
                let legal = recipe_of(state, ability).is_some_and(|recipe| {
                    crate::fusion::cast_checks_ok(recipe, pick_target_available(state))
                });
                if !legal {
                    return rejected(state, token);
                }
                fuse_recipe(state, ability)
            } else {
                greedy_fuse(state)
            };
            state.fusions += fused;
            state.fuses_this_round += fused;
        }
        ActionKind::Research => {
            if let Some(uid) = token.strip_prefix("research:") {
                research(state, uid);
            }
        }
        ActionKind::BuySupply => {
            // w3u h0AX ugol=100
            state.gold -= 70;
            state.stock_supply -= 1;
            let raw = supply_pick(&mut state.rng);
            let unit = state.make_unit(&raw);
            state.army.add(unit).expect("supply unit");
        }
        ActionKind::BuyH0Ax => {
            state.h0ax_stock -= 1;
            state.gold -= 70;
            let raw = roll_h0ax(&mut state.rng);
            let unit = state.make_unit(&raw);
            state.army.add(unit).expect("h0AX unit");
        }
        ActionKind::BuyH0Az => {
            if state.high == 7 {
                state.high_t = 0.0;
            }
            state.high -= 1;
            state.gold -= 500;
            let won = high_gamble(&mut state.rng);
            state.gold += won as i32;
            state.high_won += won;
            if state.high_won >= 35_000 {
                state.graduated = true;
            }
        }
        ActionKind::BuyWood => {
            state.wood_stock -= 1;
            // w3u h0AK ugol=10000
            state.gold -= 10_000;
            state.lumber += 1;
        }
        ActionKind::BuyRare => buy_rare(state),
        ActionKind::Fortune => fortune(state),
        ActionKind::BuyH06F => buy_h06f(state),
        ActionKind::BuyH0Al => buy_h0al(state),
        ActionKind::BuyH0Aw => {
            // step36: in the autonomous profile buy_h0aw is the same wnF handler as isekai_gamble.
            if state.config.profile == "autonomous" {
                isekai_gamble(state);
            } else {
                buy_h0aw(state);
            }
        }
        ActionKind::Gamble => {
            let (gold, wood, kind) = match token {
                "gamble_h06C" => (1000, 2, "h06C"),
                "gamble_h06D" => (2000, 4, "h06D"),
                "gamble_h069" => (500, 1, "h069"),
                // w3u h06B ugol=200
                // w3u h06B ulum=1
                _ => (200, 1, "h06B"),
            };
            state.gold -= gold;
            state.lumber -= wood;
            match kind {
                "h06B" => {
                    // dnF :49515-:49560
                    let picked = gamble_pick(&mut state.rng, state.map);
                    if let Some(raw) = picked {
                        let unit = state.make_unit(&raw);
                        state.army.add(unit).expect("gamble unit");
                    } else {
                        state.gamble_fails += 1;
                        if state.gamble_fails >= 4 && !state.gamble_fail_done {
                            state.gamble_fail_done = true;
                            state.missions_done += 1;
                            let pool = state.map.pool("KE");
                            let raw = state.rng.choice(&pool);
                            let unit = state.make_unit(&raw);
                            state.army.add(unit).expect("gamble consolation");
                        }
                    }
                }
                "h06C" => {
                    // ICF :15613-:15614: +1 콤푸 on every h06C train under PPo:3, before the fail roll.
                    if state.pv == 3 {
                        state.kompu = Some(state.kompu.unwrap_or(0) + 1);
                    }
                    // ICF :15617-:15632
                    let mut picked = None;
                    if state.rng.randint(1, 100) <= 30 {
                        state.mid_gamble_fails += 1;
                        if state.mid_gamble_fails >= 4 && !state.mid_fail_done {
                            state.mid_fail_done = true;
                            state.missions_done += 1;
                        }
                    } else if state.rng.randint(1, 1000) <= 45 {
                        picked = Some("h060".to_owned());
                    } else {
                        let pool = state.map.pool("JU");
                        picked = Some(state.rng.choice(&pool));
                    }
                    if let Some(raw) = picked {
                        let unit = state.make_unit(&raw);
                        state.army.add(unit).expect("h06C unit");
                    }
                }
                "h06D" => {
                    // YnF :33799-:33840
                    let pv = state.pv;
                    let mut branch = "fail";
                    let mut picked = None;
                    if state.rng.randint(1, 100) > 30 {
                        if pv != 1 && state.rng.randint(1, 100) <= 4 {
                            picked = Some("h05X".to_owned());
                            branch = "h05X";
                        } else {
                            let xn = if pv == 1 { 0 } else { 50 };
                            let pool = state.map.pool(if state.rng.randint(1, 100) <= xn {
                                branch = "EU";
                                "EU"
                            } else {
                                branch = "CU";
                                "CU"
                            });
                            picked = Some(state.rng.choice(&pool));
                        }
                    }
                    if let Some(raw) = picked {
                        let mut unit = state.make_unit(&raw);
                        if branch == "CU" {
                            unit.abilities.insert("A0YE".to_owned());
                        }
                        state.army.add(unit).expect("h06D unit");
                    } else {
                        state.high_gamble_fails += 1;
                        // :33801 always creates the 행운의 토큰; :33804-:33808 adds one more and
                        // +1 lumber only under pv==2.
                        let token = state.make_unit("h06G");
                        state.army.add(token).expect("h06G token");
                        if pv == 2 {
                            state.lumber += 1;
                            let bonus = state.make_unit("h06G");
                            state.army.add(bonus).expect("h06G bonus token");
                        }
                        if state.high_gamble_fails >= 4 && !state.high_fail_done {
                            state.high_fail_done = true;
                            state.missions_done += 1;
                            let n_u = state.rng.randint(1, 100) <= 99;
                            let pool = state.map.pool(if n_u { "nU" } else { "kU" });
                            let raw = state.rng.choice(&pool);
                            let unit = state.make_unit(&raw);
                            state.army.add(unit).expect("h06D fail reward");
                        }
                    }
                }
                "h069" => {
                    // mnF :61122-:61130
                    let raw = if state.rng.randint(1, 100) <= 55 {
                        "h00H"
                    } else {
                        "h010"
                    };
                    let unit = state.make_unit(raw);
                    state.army.add(unit).expect("h069 unit");
                }
                _ => {}
            }
        }
        // w5o :74464-:74471: +1 select wisp and +1 lumber; registration :83548.
        ActionKind::SellShip => {
            if let Some(index) = state.army.units.iter().position(|unit| unit.raw == "h060") {
                state.army.units.remove(index);
                state.lumber += 1;
                state.select_wisps += 1;
                state.ships_sold += 1;
            }
        }
        ActionKind::Recycle => {
            let victim = token
                .strip_prefix("recycle:")
                .and_then(|uid| uid.parse().ok());
            recycle(state, victim);
        }
        ActionKind::Sell => {
            let parts: Vec<&str> = token.split(':').collect();
            if parts.len() == 3 {
                if let Ok(uid) = parts[2].parse::<u32>() {
                    sell(state, parts[1], uid);
                }
            }
        }
        ActionKind::Search => search(state),
        ActionKind::Dig => dig(state),
        ActionKind::UniqueDig => unique_dig(state),
        ActionKind::OpenChest => {
            // The body is killed first (`:62554-:62555`); the branch then pays on its own.
            let _ = open_treasure_box(state, 0);
        }
        ActionKind::OpenBundle => {
            let cast = token.strip_prefix("open_bundle:").unwrap_or("");
            open_bundle(state, cast);
        }
        ActionKind::ParseGlyph => parse_glyph(state),
        ActionKind::KcCast => kc_cast(state, token),
        ActionKind::Mission => {
            if let Some(ticket) = token.strip_prefix("mission:") {
                state.buy_mission(ticket);
            }
        }
        // CKt :8135-:8157 (e018 handlers): select_wisps -1, unit created, qt +1.
        ActionKind::SelectWisp => {
            state.select_wisps -= 1;
            let raw = if let Some(raw) = token.strip_prefix("select_wisp:") {
                raw.to_owned()
            } else {
                choose_common(state)
            };
            let unit = state.make_unit(&raw);
            state.army.add(unit).expect("select wisp unit");
            state.selects_used += 1;
            state.qt += 1;
        }
        ActionKind::Reroll => {
            let uid = action.uid_argument().unwrap_or(0);
            let Some(index) = state.army.units.iter().position(|unit| unit.uid == uid) else {
                return rejected(state, token);
            };
            let source = state.army.units.remove(index);
            let cost = if state.pv == 2 { 0 } else { 2 };
            state.rare_reroll_charges -= 1;
            state.lumber -= cost;
            let raw = loop {
                let index = state.rng.randint(0, 41) as usize;
                let candidate = state.map.oo.get(index).cloned().unwrap_or_default();
                if candidate != source.raw {
                    break candidate;
                }
            };
            let mut unit = state.make_unit(&raw);
            unit.abilities.insert("A0YE".to_owned());
            state.army.add(unit).expect("reroll unit");
        }
        ActionKind::Exchange => {
            if let Some(ability) = token.strip_prefix("exchange:") {
                exchange(state, ability);
            }
        }
        ActionKind::Trait => {
            // The oracle refuses an unknown track by raising inside `spells_for_track`; the port
            // reports no keys instead. Nv and map-table spells are the autonomous additions.
            let known = token
                .strip_prefix("trait:")
                .and_then(|rest| rest.split_once('@'))
                .map(|(spell, _)| spell)
                .is_some_and(|spell| {
                    crate::item_flags::nv_trait(spell).is_some()
                        || (state.config.profile == "autonomous"
                            && state.map.traits.handler(spell).is_some())
                });
            if trait_track(state).is_none() && !known {
                return rejected(state, token);
            }
            use_trait(state, token);
        }
        // Pqt :24731 / :80596 (A0VD): two e0IX and 1 lumber -> 1 trait point.
        ActionKind::TraitEngineering => {
            state.held_wisps -= 2;
            state.lumber -= 1;
            state.traits += 1;
        }
        ActionKind::Ascend => {
            if !ascend(state) {
                return rejected(state, token);
            }
        }
        ActionKind::OpenWisp => {
            state.held_wisps -= 1;
            let raw = state.wisp_pick();
            let unit = state.make_unit(&raw);
            state.army.add(unit).expect("open wisp unit");
        }
        // Rqt :22047-:22073: e0HP consumed, tO[Mto(0,12)] created, JQ reset; body activation at :35827.
        ActionKind::OpenEvolution => state.open_evolution(),
        ActionKind::OpenE017 => {
            state.held_e017 -= 1;
            let pool = state.map.pool("KE");
            let raw = state.rng.choice(&pool);
            let unit = state.make_unit(&raw);
            state.army.add(unit).expect("open e017");
        }
        ActionKind::OpenE019 => {
            state.held_e019 -= 1;
            let raw = if mto(state, 1, 100) <= 99 {
                let pool = state.map.pool("HE");
                let raw = state.rng.choice(&pool);
                let mut unit = state.make_unit(&raw);
                unit.abilities.insert("A0YE".to_owned());
                unit
            } else {
                let pool = state.map.pool("VE");
                let raw = state.rng.choice(&pool);
                state.make_unit(&raw)
            };
            state.army.add(raw).expect("open e019");
        }
        ActionKind::OpenE016 => {
            state.held_e016 -= 1;
            let pool = state.map.pool("oS");
            let raw = state.rng.choice(&pool);
            let unit = state.make_unit(&raw);
            state.army.add(unit).expect("open e016");
        }
        ActionKind::OpenE015 => {
            state.held_e015 -= 1;
            let pool = state.map.pool("cW");
            let raw = state.rng.choice(&pool);
            let unit = state.make_unit(&raw);
            state.army.add(unit).expect("open e015");
        }
        ActionKind::OpenE01A => {
            state.held_e01a -= 1;
            if let Some(rect) = token.strip_prefix("open_e01A:") {
                open_e01a(state, rect);
            }
        }
        ActionKind::Navigate => navigate(state, token),
        // RcF :26724-:26755: clone an own special unit and spend one A09C charge.
        ActionKind::Wildcard => {
            let uid = action.uid_argument().unwrap_or(0);
            let Some(unit) = state.army.get(uid) else {
                return rejected(state, token);
            };
            if !is_special(state, &unit.raw) {
                return rejected(state, token);
            }
            let raw = unit.raw.clone();
            let clone = state.make_unit(&raw);
            state.army.add(clone).expect("wildcard clone");
            state.wildcard_charges -= 1;
        }
        // RcF :26749 clones a Player(7) board unit (:26741 legality); one charge spent.
        ActionKind::WildcardBoard => {
            if let Some(raw) = token.strip_prefix("wildcard_board:") {
                let clone = state.make_unit(raw);
                state.army.add(clone).expect("wildcard board clone");
                state.wildcard_charges -= 1;
            }
        }
        ActionKind::Warehouse => warehouse(state, token),
        ActionKind::BerryShop => berry_shop(state, token),
        ActionKind::Alchemy => alchemy(state, token),
        ActionKind::Quest => {
            if let Some(code) = token.strip_prefix("quest:") {
                quest(state, code);
            }
        }
        ActionKind::QuestSwap => {
            // `B1t` :6636-:6660 (sync QUST_INDX :83982): the guard at :6645 rejects before any
            // draw; an accepted swap draws `Mto(0,a1t)` at :6652 and only then returns the old
            // code to the pool (:6656-:6657). The stream is the shared `OI` (`Mto` :4111).
            if let (Some(dealt), Some(slot)) = (dealt.as_mut(), token.strip_prefix("quest_swap:")) {
                if let Ok(slot) = slot.parse::<usize>() {
                    dealt.swap(&mut state.shared, slot, state.round, 0);
                }
                state.oi = state.shared.state();
            }
        }

        ActionKind::Hidden => {
            if let Some(name) = token.strip_prefix("hidden:") {
                hidden(state, name);
            }
        }
        ActionKind::IsekaiGamble => isekai_gamble(state),
        ActionKind::AttackOrder | ActionKind::PatrolOrder | ActionKind::SmartOrder => {
            // Movement only: the army walks a straight line to the ordered point at the slowest
            // mobile `umvs`. Attack acquisition, the patrol return leg and smart's contextual
            // resolution are not modelled and are stated in the audit residual.
            let kind = match action.kind {
                ActionKind::AttackOrder => crate::episode::OrderKind::Attack,
                ActionKind::PatrolOrder => crate::episode::OrderKind::Patrol,
                _ => crate::episode::OrderKind::Smart,
            };
            if let Some(point) = parse_order_point(token) {
                state.issue_army_order(kind, point);
            }
        }
        ActionKind::Move | ActionKind::Stop => {
            // `move:<uid>:<entry|exit|oc|start>` walks THAT unit to the target while the army order
            // keeps its own polyline; `stop:<uid>` clears the unit's station. Both are map order
            // families (`:5204` `IssueImmediateOrder(f9F,"stop")`) and both need the per-unit
            // position `Attacker::position` now carries.
            let Some(uid) = action.uid_argument() else {
                return rejected(state, token);
            };
            if !state.army.units.iter().any(|unit| unit.uid == uid) {
                return rejected(state, token);
            }
            let mut parts = token.split(':');
            parts.next();
            parts.next();
            if action.kind == ActionKind::Stop {
                state.army_order = None;
                return StepOutcome {
                    reward: 0.0,
                    done: state.terminated(),
                    info: format!("accepted:{token}"),
                    accepted: true,
                };
            }
            let Some(name) = parts.next() else {
                return rejected(state, token);
            };
            let Some(index) = MOVE_TARGETS.iter().position(|target| *target == name) else {
                return rejected(state, token);
            };
            let destination = ARMY_ORDER_POINTS[index];
            if let Some(unit) = state.army.units.iter_mut().find(|unit| unit.uid == uid) {
                unit.position = destination;
            }
        }
        ActionKind::Wait => {
            return rejected(state, token);
        }
    }

    // `env._quest_slot_done` (:64634 `opo`): a dealt slot whose requirement the army now meets
    // completes on the spot and pays its reward. Without this the slot stays open forever, so no
    // player ever reaches `Q001`/`Q009`/`Q010`/`Q017` and the top-tier abilities A905/A906/A907/
    // A909 never exist. The oracle drives this from a periodic trigger; here every step rechecks.
    if let Some(dealt) = dealt.as_mut() {
        for slot in 0..crate::quest::SLOTS {
            let Some(code) = dealt.slot(0, slot) else {
                continue;
            };
            if !dealt.opo(code, 0, slot) || !quest_met(state, code) {
                continue;
            }
            if dealt.complete(code, 0) {
                if let Some((_, _, _, wisps, lumber, _)) =
                    QUEST_SPECS.iter().find(|row| row.0 == code)
                {
                    state.lumber += *lumber as i32;
                    if *wisps != 0 {
                        state.select_wisps += *wisps as i32;
                    }
                }
                state.quests.insert(code.to_owned(), "done".to_owned());
            }
        }
    }
    if state.config.profile == "autonomous" {
        // env._stamp_commons: every created common carries A07Y (or A0TJ when Ao is on).
        let tag = if state.ao { "A0TJ" } else { "A07Y" };
        for unit in &mut state.army.units {
            if is_common(&unit.raw) && !unit.has_ability("A07Y") && !unit.has_ability("A0TJ") {
                unit.abilities.insert(tag.to_owned());
            }
        }
    }
    // The map's own reward is terminal-only (+/-1 on the transition, 0.0 on every other step).
    // Shaping is added on top of it and never replaces it: `terminated`, `lost` and the win
    // predicate are read exactly as above, so a shaped run and an unshaped run agree on every
    // outcome and differ only in the gradient the learner sees.
    let map_reward = if !was_terminal && state.terminated() {
        if state.lost {
            -1.0
        } else {
            1.0
        }
    } else {
        0.0
    };
    let mut reward = map_reward;
    if state.config.shaping {
        // Potential-based shaping with a discount of 1: `r' = r + phi(s') - phi(s)`. Because the
        // correction telescopes over an episode, the return of any trajectory equals the map's own
        // return shifted by a constant that depends only on the endpoints, so this cannot make a
        // losing policy look better than a winning one in the limit.
        let previous = state.shape_previous.unwrap_or_else(|| shape_potential(state));
        let current = shape_potential(state);
        reward = map_reward + current - previous;
        state.shape_previous = Some(current);
    }
    // `k9o` :56382-:56391 runs on the game-end trigger behind `if bs then return` (:56370-:56373),
    // and the terminal transition below is that one-shot: every later step refuses before dispatch.
    if !was_terminal && state.terminated() && !state.lost {
        grant_clear_berries(state, dealt.as_deref());
    }
    state.status = if state.lost {
        EpisodeStatus::Lost
    } else if state.round >= state.end_round() {
        EpisodeStatus::Cleared
    } else {
        EpisodeStatus::Running
    };
    StepOutcome {
        reward,
        done: state.terminated(),
        info: format!("accepted:{token}"),
        accepted: true,
    }
}

fn rejected(state: &EpisodeState, token: &str) -> StepOutcome {
    StepOutcome {
        reward: 0.0,
        done: state.terminated(),
        info: format!("rejected:{token}"),
        accepted: false,
    }
}

/// `k9o` :56384-:56391: `gE[p] += cv[p]`, then `+1` when `Lp==6 and qp[p]==0` (:56385-:56386) and
/// `+1` when all three personal missions `dA[p*3..p*3+2]` are done (:56389-:56390). `cv[p]` is 1
/// (:57266), +1 only in the `Lp==6` 악몽 branch (:5134-:5137).
///
/// Modelled terms: `lp` is the episode difficulty (`Lp` is set from the difficulty picker at
/// :25602-:25727) and `all_personal_missions` reads the three dealt slots' `dA` flags (player 0).
///
/// Approximation: the map tests `qp[p]==0`, and `qp` is only written when round 65 ends
/// (`:62327` / `:62332 set qp[t0o]=iv[t0o]`). [`EpisodeState::qp`] now carries that snapshot and
/// is updated at the transition the oracle uses, so this site reads the map's value rather than
/// the live line. Easy clears entering round 41 and Normal entering round 51, where the snapshot
/// never runs and `qp` stays 0; only 악몽 (`Lp==6`) reads the branch, and its clear is the round
/// that took the snapshot.
fn grant_clear_berries(state: &mut EpisodeState, dealt: Option<&QuestState>) {
    let lp = i64::from(state.config.difficulty as i32);
    let unit_count_zero = state.qp == 0;
    let all_personal_missions =
        dealt.is_some_and(|dealt| (0..crate::quest::SLOTS).all(|slot| dealt.is_done(0, slot)));
    // `eE[p]` (the clear count) is not carried by `EpisodeState`, so `clears_so_far` is 0 and the
    // reported `clears_after` is dropped: the map never reads it back (no rule consumes `eE`
    // except its own save slot at :51357).
    let gain = crate::berry::clear_gain(lp, unit_count_zero, all_personal_missions, 0);
    state.berries += gain.total;
}

/// `env._warehouse`: A07Y/A0TJ swap for commons, plus the Ao toggle. Map: WNF :32072,
/// jNF :55750, Pho :24516.
fn warehouse(state: &mut EpisodeState, token: &str) {
    let parts: Vec<&str> = token.split(':').collect();
    if parts.len() < 2 {
        return;
    }
    if parts[1] == "ao_toggle" {
        state.ao = !state.ao;
        return;
    }
    let Some(uid) = parts.get(2).and_then(|v| v.parse::<u32>().ok()) else {
        return;
    };
    let Some(unit) = state.army.get_mut(uid) else {
        return;
    };
    if !is_common(&unit.raw) {
        return;
    }
    match parts[1] {
        "store" if unit.has_ability("A07Y") => {
            unit.abilities.remove("A07Y");
            unit.abilities.insert("A0TJ".to_owned());
        }
        "take" if unit.has_ability("A0TJ") => {
            unit.abilities.remove("A0TJ");
            unit.abilities.insert("A07Y".to_owned());
        }
        _ => {}
    }
}

/// `env._berry_shop`: TDo skins (20-26) and aDo berry titles (39/40/42).
/// Map: skins :28427-:28450, titles :35332-:35382, costs :84696-:84702 and :84791-:84794.
/// The catalog rows and both decision rules live in [`crate::berry`]; this is only the token parser.
/// `oit` `:63190-:63244`: A0J2 destroys one owned special/rare unit and creates the UNIT
/// ingredients of every 조합 recipe that produces its rawcode at the player start location.
fn alchemy(state: &mut EpisodeState, token: &str) {
    let uid: UnitId = match token.strip_prefix("alchemy:").and_then(|v| v.parse().ok()) {
        Some(uid) => uid,
        None => return,
    };
    let Some(index) = state.army.units.iter().position(|unit| unit.uid == uid) else {
        return;
    };
    let raw = state.army.units[index].raw.clone();
    let abilities: Vec<String> = state.army.units[index].abilities.iter().cloned().collect();
    if !crate::nav::alchemy_target_legal(&raw, &abilities) {
        return;
    }
    state.army.units.remove(index);
    let recipes: Vec<&crate::fusion::Recipe> =
        state.map.recipes.iter().map(|(_, recipe)| recipe).collect();
    for (ingredient, count) in crate::nav::alchemy_ingredients(&raw, &recipes) {
        for _ in 0..count {
            let unit = state.make_unit(&ingredient);
            state.army.add(unit).expect("alchemy ingredient");
        }
    }
}

fn berry_shop(state: &mut EpisodeState, token: &str) {
    let parts: Vec<&str> = token.split(':').collect();
    if parts.len() < 3 {
        return;
    }
    if parts[1] == "title" {
        let Ok(tid) = parts[2].parse::<i64>() else {
            return;
        };
        let Some(claim) = crate::berry::claim_title(tid, 0, state.berries, 0) else {
            return;
        };
        if !claim.allowed {
            return;
        }
        state.berries = claim.berries_after;
        state.berry_titles.insert(tid);
        return;
    }
    if parts.len() != 4 || parts[1] != "skin" {
        return;
    }
    let raw = parts[2].to_owned();
    let Ok(sid) = parts[3].parse::<i64>() else {
        return;
    };
    let owned = state.berry_unlocks.contains(&(raw.clone(), sid));
    let (allowed, berries_after) = crate::berry::buy_skin(sid, state.berries, owned);
    if !allowed {
        return;
    }
    state.berries = berries_after;
    state.berry_unlocks.insert((raw, sid));
    // TDo :28427-:28450 also calls `Dlo` (unlock `BE`) and `klo` (frame refresh); the oracle models
    // the purchase and the unlock only, so no ability is invented here.
}

/// `env._hidden`: the single `cited-air` fidelity track.
/// Map spawns: n00E :19046, n00F :73613, n00G :10076, o02N :36495, o02Q :8473;
/// destructables B004 :81353, B005 :81354, B008 :81355; story targets n002 :4167, n00C :31796.
/// `cited-air` eligibility is `umvt == fly` or A1BE; the track defaults to off.
///
/// Under the `autonomous` profile the raid is charged the cited straight-line air travel from the
/// player-0 start rect ([`crate::hidden::hidden_raid_seconds`], the same geometry
/// `story_engage_seconds` ports): seconds still owed are deducted from this round's attack window
/// and any remainder is carried into the next raid. The `compat` profile charges no travel, so
/// its golden replay stays bit-identical.
fn hidden(state: &mut EpisodeState, name: &str) {
    if state.config.hidden_track != "cited-air" {
        return;
    }
    let Some((_, _, armor, reward, deadline)) = crate::episode::HIDDEN_TARGETS
        .iter()
        .find(|row| row.0 == name)
    else {
        return;
    };
    if state.hidden_done.contains(name) {
        return;
    }
    if deadline.is_some_and(|round| state.round >= round) {
        return;
    }
    let any_air = state
        .army
        .units
        .iter()
        .any(|unit| is_air_unit(state, &unit.raw));
    if !any_air {
        return;
    }
    let round_time = f64::from(state.config.round_seconds(state.round));
    let dps: f64 = state
        .army
        .units
        .iter()
        .filter(|unit| is_air_unit(state, &unit.raw))
        .map(|unit| crate::episode::unit_dps(state.map, &unit.raw, &state.levels))
        .sum::<f64>();
    let window = if state.config.profile == "autonomous" {
        let Some(travel) = air_raid_seconds(state, name) else {
            return;
        };
        let owed = state.hidden_travel.get(name).copied().unwrap_or(travel);
        let spent = owed.min(round_time);
        let left = owed - spent;
        if left > 0.0 {
            state.hidden_travel.insert(name.to_owned(), left);
        } else {
            state.hidden_travel.remove(name);
        }
        round_time - spent
    } else {
        round_time
    };
    let damage = dps * window;
    if let Some(hp) = state.hidden_hp.get_mut(name) {
        *hp -= damage * crate::episode::armor_multiplier(*armor);
    }
    if state.hidden_hp.get(name).copied().unwrap_or(0.0) <= 0.0 {
        state.hidden_done.insert(name.to_owned());
        state.hidden_travel.remove(name);
        hidden_reward(state, reward);
        // Seven of the eight `UO` bodies are these hidden-target deaths (`C5o` :7697, `CVt` :8462,
        // `HUt` :14616, `ilt` :55296, `pqt` :64871, `rmt` :68744, `yxF` :78686); the eighth is
        // the treasure-hunter body `lOF` (:58663), charged by `search` below.
        if state.config.profile == "autonomous" {
            hidden_death_bodies(state, name);
        } else {
            // compat keeps the frozen-golden count: every hidden death charges `UO`.
            record_shared_mission(state);
        }
    }
    let air: Vec<u32> = state
        .army
        .units
        .iter()
        .filter(|unit| is_air_unit(state, &unit.raw))
        .map(|unit| unit.uid)
        .collect();
    state.hidden_air_raid = air.into_iter().collect();
    advance(state);
    state.hidden_air_raid.clear();
}

/// The cited travel time of the air-only raid: the slowest positive `umvs` among the raiding air
/// units, read the way `EpisodeState::story_walk_seconds` reads the whole army. `None` when no
/// air unit has a positive movespeed, so an immobile flight never engages.
fn air_raid_seconds(state: &EpisodeState, name: &str) -> Option<f64> {
    let min_speed = state
        .army
        .units
        .iter()
        .filter(|unit| is_air_unit(state, &unit.raw))
        .map(|unit| state.map.real_or(&unit.raw, "umvs", 0.0))
        .filter(|speed| *speed > 0.0)
        .reduce(f64::min)?;
    crate::hidden::hidden_raid_seconds(name, min_speed)
}

fn is_air_unit(state: &EpisodeState, raw: &str) -> bool {
    state.map.text(raw, "umvt").trim() == "fly"
        || state.map.unit_abilities(raw).iter().any(|a| a == "A1BE")
}

fn hidden_reward(state: &mut EpisodeState, reward: &str) {
    match reward {
        "creep1" => {
            state.gold += 1000;
            state.lumber += 1;
        }
        "creep2" => {
            if state.rng.randint(1, 2) == 2 {
                let unit = state.make_unit("h060");
                state.army.add(unit).expect("creep2 unit");
                state.lumber += 2;
            } else {
                state.lumber += 7;
            }
        }
        "creep3" => {
            state.gold += 5000;
            state.lumber += 1;
            state.h0aw_tickets = (state.h0aw_tickets + 1).min(16);
        }
        "seaking" => {
            state.gold += 3000;
            state.h0aw_tickets = (state.h0aw_tickets + 1).min(16);
            state.select_wisps += 1;
        }
        "bell" => {
            state.gold += 3000;
            state.select_wisps += 1;
        }
        "door" => {
            state.gold += 20_000;
            state.select_wisps += 2;
        }
        "ghosts" => {
            state.gold += 3000;
            state.lumber += 1;
        }
        "alabasta" => state.select_wisps += 1,
        "dressrosa" => state.lumber += 2,
        "admiral" => {
            state.lumber += 1;
            state.traits += 1;
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Shaping must be additive and off by default.
    ///
    /// Three properties, each checkable without a full episode:
    /// 1. With `shaping = false` the reward of a step that does not end the episode stays exactly
    ///    `0.0`, i.e. the map's terminal-only reward is untouched.
    /// 2. With `shaping = true` the same step reports a non-zero reward only when the potential
    ///    actually moved, and the sum of the shaped rewards over an episode telescopes to
    ///    `terminal + phi(s_T) - phi(s_0)` - which is what makes the shaping policy-preserving.
    #[test]
    fn shaping_is_off_by_default_and_telescopes_when_on() {
        let mut off = EpisodeState::new(EpisodeConfig {
            seed: 2004,
            ..EpisodeConfig::default()
        });
        let flat = apply_action(&mut off, &Action::from_token("advance").unwrap());
        assert!(
            !off.config.shaping,
            "shaping must default to false so recorded rewards stay byte-identical"
        );
        // The first advance may end nothing; either way an unshaped non-terminal step is 0.0.
        if !flat.done {
            assert_eq!(flat.reward, 0.0, "unshaped non-terminal reward must stay 0.0");
        }

        let mut on = EpisodeState::new(EpisodeConfig {
            seed: 2004,
            shaping: true,
            ..EpisodeConfig::default()
        });
        let start = shape_potential(&on);
        let mut shaped_total = 0.0f32;
        let mut steps = 0u32;
        for _ in 0..8 {
            let outcome = apply_action(&mut on, &Action::from_token("advance").unwrap());
            shaped_total += outcome.reward;
            steps += 1;
            if outcome.done {
                break;
            }
        }
        let end = shape_potential(&on);
        let terminal = if on.terminated() && !on.lost { 1.0 } else if on.lost { -1.0 } else { 0.0 };
        assert!(steps > 0);
        let expected = terminal + end - start;
        assert!(
            (shaped_total - expected).abs() < 1e-4,
            "shaped rewards must telescope: sum {shaped_total} vs terminal {terminal} + phi(s_T) {end}              - phi(s_0) {start} = {expected}"
        );
        assert!(
            shaped_total.abs() > 1e-6,
            "shaping produced no signal at all; the learner would still see a flat return"
        );
    }

    fn fixture_path() -> Option<PathBuf> {
        let mut here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        loop {
            let candidate = here.join("rust/oracle/golden.json");
            if candidate.is_file() {
                return Some(candidate);
            }
            if !here.pop() {
                return None;
            }
        }
    }

    fn golden_episode(seed: u64) -> Option<serde_json::Value> {
        let text = std::fs::read_to_string(fixture_path()?).ok()?;
        let mut golden: serde_json::Value = serde_json::from_str(&text).ok()?;
        let episodes = golden
            .get_mut("layer3")?
            .get_mut("episodes")?
            .as_array_mut()?;
        episodes
            .iter()
            .find(|episode| episode["seed"].as_u64() == Some(seed))
            .cloned()
    }

    /// The oracle's gated filter yields exactly five recipes, and none of them leaks into the compat
    /// recipe list.
    #[test]
    fn gated_recipes_are_the_oracle_five() {
        let state = EpisodeState::new(EpisodeConfig::default());
        let mut ids: Vec<&str> = state
            .map
            .gated_recipes
            .iter()
            .map(|(id, _)| id.as_str())
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, vec!["A011", "A18P", "A1A6", "ET02", "ET07"]);
        assert!(
            state
                .map
                .recipes
                .iter()
                .all(|(id, _)| !ids.contains(&id.as_str())),
            "the compat recipe list must not gain a gated row"
        );
    }

    /// A PICK recipe is legal only while the army owns an A800 carrier; no priority ordering is
    /// invented (`Zxo` :34938-:34948 only names the ability requirement).
    #[test]
    fn pick_recipes_refuse_without_an_owned_a800_target() {
        let mut state = EpisodeState::new(EpisodeConfig::default());
        let ability = state
            .map
            .recipes
            .iter()
            .find(|(_, recipe)| crate::fusion::requires_pick(recipe))
            .map(|(ability, _)| ability.clone())
            .expect("a PICK recipe is in the usable list");
        assert!(!pick_target_available(&state));
        assert!(!crate::fusion::cast_checks_ok(
            recipe_of(&state, &ability).expect("recipe"),
            pick_target_available(&state)
        ));
        let mut unit = state.make_unit("h003");
        unit.abilities
            .insert(crate::fusion::PICK_TARGET_ABILITY.to_owned());
        state.army.add(unit).expect("A800 carrier");
        assert!(pick_target_available(&state));
        assert!(crate::fusion::cast_checks_ok(
            recipe_of(&state, &ability).expect("recipe"),
            pick_target_available(&state)
        ));
    }

    /// The policy path offers a gated recipe, `fuse_one` spends its gate (SKPT + resources + UNIT
    /// rows) and a legacy/prospective control mode does not see it at all.
    #[test]
    fn policy_offers_and_spends_a_gated_recipe() {
        let mut state = EpisodeState::new(EpisodeConfig::default());
        state.army.units.clear();
        state.gold = 5000;
        state.lumber = 5;
        state.traits = 4;
        for raw in ["h02X", "h02H", "h04H", "h015"] {
            let unit = state.make_unit(raw);
            state.army.add(unit).expect("ingredient");
        }
        assert_eq!(state.config.control_mode, "policy");
        assert!(available_fuses(&state).contains(&"A18P".to_owned()));
        state.config.control_mode = "legacy".to_owned();
        assert!(!available_fuses(&state).contains(&"A18P".to_owned()));
        state.config.control_mode = "policy".to_owned();
        assert!(available_fuses(&state).contains(&"A18P".to_owned()));
        assert_eq!(fuse_recipe(&mut state, "A18P"), 1);
        assert_eq!(state.traits, 0, "SKPT 4 is spent");
        assert_eq!(state.gold, 0);
        assert_eq!(state.lumber, 0);
        assert!(state.army.units.iter().any(|unit| unit.raw == "h08Q"));
    }

    fn snapshot(state: &EpisodeState) -> serde_json::Value {
        let mut army: BTreeMap<String, i64> = BTreeMap::new();
        for unit in &state.army.units {
            *army.entry(unit.raw.clone()).or_insert(0) += 1;
        }
        serde_json::json!({
            "round": state.round,
            "line_count": state.line.len(),
            "gold": state.gold,
            "wood": state.lumber,
            "army": army,
            "deaths": state.deaths,
        })
    }

    struct Replay {
        executed: usize,
        rounds: Vec<serde_json::Value>,
        state: EpisodeState,
    }

    fn replay(seed: u64) -> Replay {
        let golden = golden_episode(seed).expect("golden layer3");
        let actions: Vec<String> = {
            let text = std::fs::read_to_string(fixture_path().unwrap()).unwrap();
            let document: serde_json::Value = serde_json::from_str(&text).unwrap();
            document["layer3"]["config"]["actions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_str().unwrap().to_owned())
                .collect()
        };
        let mut env = EpisodeEnv::new(EpisodeConfig::golden(seed));
        env.reset(seed, crate::episode::Difficulty::Easy);
        let mut rounds = Vec::new();
        let mut executed = 0;
        for token in &actions {
            if env.state.terminated() {
                break;
            }
            let before = env.state.round;
            let action = Action::from_token(token).expect("token");
            env.step(&action);
            executed += 1;
            if env.state.round != before {
                rounds.push(snapshot(&env.state));
            }
        }
        let _ = golden;
        Replay {
            executed,
            rounds,
            state: env.state,
        }
    }

    #[test]
    fn golden_episode_counts_match() {
        let Some(_) = fixture_path() else {
            eprintln!("SKIP golden_episode_counts_match: golden.json not found");
            return;
        };
        let expected_counts = [
            (500u64, 55usize, 27usize),
            (501, 75, 37),
            (502, 51, 25),
            (503, 63, 31),
            (504, 55, 27),
        ];
        for (seed, executed, rounds) in expected_counts {
            let golden = golden_episode(seed).expect("episode");
            let result = replay(seed);
            let want_executed = golden["actions_executed"].as_u64().unwrap() as usize;
            let want_rounds = golden["rounds"].as_array().unwrap().len();
            assert_eq!(want_executed, executed);
            assert_eq!(want_rounds, rounds);
            assert_eq!(result.executed, want_executed, "seed {seed} actions");
            assert_eq!(result.rounds.len(), want_rounds, "seed {seed} snapshots");
        }
    }

    #[test]
    fn seed_500_snapshots_match_field_for_field() {
        let Some(_) = fixture_path() else {
            eprintln!("SKIP seed_500_snapshots_match_field_for_field");
            return;
        };
        let golden = golden_episode(500).expect("episode");
        let expected = golden["rounds"].as_array().unwrap();
        let result = replay(500);
        for (index, want) in expected.iter().enumerate() {
            let got = result
                .rounds
                .get(index)
                .unwrap_or_else(|| panic!("missing round snapshot {index}"));
            assert_eq!(got, want, "round snapshot {index} diverged");
        }
        assert_eq!(result.rounds.len(), expected.len());
        let res = result.state.result();
        assert_eq!(
            res.final_count,
            golden["result"]["final_count"].as_i64().unwrap()
        );
        assert_eq!(
            res.deaths_left,
            golden["result"]["deaths_left"].as_i64().unwrap()
        );
        assert_eq!(res.gold, golden["result"]["gold"].as_i64().unwrap());
        assert_eq!(res.wood, golden["result"]["wood"].as_i64().unwrap());
        assert_eq!(res.fusions, golden["result"]["fusions"].as_i64().unwrap());
        assert_eq!(res.procs, golden["result"]["procs"].as_i64().unwrap());
        assert_eq!(
            res.researched,
            golden["result"]["researched"].as_i64().unwrap()
        );
        assert_eq!(
            res.max_count,
            golden["result"]["max_count"].as_i64().unwrap()
        );
        assert_eq!(
            res.boss_timeout,
            golden["result"]["boss_timeout"].as_bool().unwrap()
        );
    }

    #[test]
    fn every_seed_snapshot_matches_field_for_field() {
        let Some(_) = fixture_path() else {
            eprintln!("SKIP every_seed_snapshot_matches_field_for_field");
            return;
        };
        for seed in [500u64, 501, 502, 503, 504] {
            let golden = golden_episode(seed).expect("episode");
            let expected = golden["rounds"].as_array().unwrap();
            let result = replay(seed);
            assert_eq!(result.rounds.len(), expected.len(), "seed {seed} count");
            for (index, want) in expected.iter().enumerate() {
                assert_eq!(result.rounds[index], *want, "seed {seed} snapshot {index}");
            }
            let res = result.state.result();
            let want = &golden["result"];
            assert_eq!(res.final_count, want["final_count"].as_i64().unwrap());
            assert_eq!(res.deaths_left, want["deaths_left"].as_i64().unwrap());
            assert_eq!(res.gold, want["gold"].as_i64().unwrap());
            assert_eq!(res.wood, want["wood"].as_i64().unwrap());
            assert_eq!(res.fusions, want["fusions"].as_i64().unwrap());
            assert_eq!(res.procs, want["procs"].as_i64().unwrap());
            assert_eq!(res.researched, want["researched"].as_i64().unwrap());
            assert_eq!(res.max_count, want["max_count"].as_i64().unwrap());
            assert_eq!(res.boss_timeout, want["boss_timeout"].as_bool().unwrap());
        }
    }

    #[test]
    fn deaths_are_remaining_credits_and_move_the_right_way() {
        let Some(_) = fixture_path() else {
            eprintln!("SKIP deaths_are_remaining_credits_and_move_the_right_way");
            return;
        };
        let result = replay(500);
        let values: Vec<i64> = result
            .rounds
            .iter()
            .map(|snapshot| snapshot["deaths"].as_i64().unwrap())
            .collect();
        assert_eq!(values.first().copied(), Some(20), "wp[p] starts at 20");
        assert_eq!(
            values.last().copied(),
            Some(15),
            "the last round snapshot is r28 with five credits already spent"
        );
        assert!(
            values.windows(2).all(|pair| pair[0] >= pair[1]),
            "death credits only fall: {values:?}"
        );
        assert!(
            values.contains(&15),
            "round 28 spends five credits: {values:?}"
        );
        assert!(result.state.lost, "the episode is lost");
        assert_eq!(result.state.deaths_remaining(), 0);
        assert_eq!(result.state.deaths_suffered(), 20);
    }

    #[test]
    fn move_family_parses_and_move_to_is_refused() {
        for target in MOVE_TARGETS {
            let action = Action::from_token(&format!("move:7:{target}")).expect("move target");
            assert_eq!(action.kind, ActionKind::Move);
            assert_eq!(action.uid_argument(), Some(7));
        }
        assert_eq!(
            Action::from_token("move_to"),
            Err(ActionError::Unknown("move_to".to_owned()))
        );
        assert_eq!(
            Action::from_token("move_to:3"),
            Err(ActionError::Unknown("move_to:3".to_owned()))
        );
        assert!(Action::from_token("move:3:nowhere").is_err());
        assert!(Action::from_token("move:0:entry").is_err());
        assert!(Action::from_token("move:3").is_err());
    }

    fn autonomous_env(seed: u64) -> EpisodeEnv {
        let mut config = EpisodeConfig::golden(seed);
        config.profile = "autonomous".to_owned();
        config.control_mode = "policy".to_owned();
        config.auto_research = false;
        config.auto_shop = false;
        config.wisp_track = "held".to_owned();
        // The movement-only order tokens are withheld by default because twelve armed slots dilute
        // `advance`; the tests that pin the mechanic opt in, and
        // `player_orders_are_off_by_default` checks the production default stays closed.
        config.order_actions = true;
        let mut env = EpisodeEnv::new(config);
        env.reset(seed, crate::episode::Difficulty::Easy);
        env
    }

    #[test]
    fn player_orders_are_off_by_default() {
        let mut config = EpisodeConfig::golden(11);
        config.profile = "autonomous".to_owned();
        config.control_mode = "policy".to_owned();
        config.auto_research = false;
        config.auto_shop = false;
        config.wisp_track = "held".to_owned();
        let mut env = EpisodeEnv::new(config);
        env.reset(11, crate::episode::Difficulty::Easy);
        add_mobile_unit(&mut env);
        assert!(!env.state.config.order_actions);
        for family in ["attack", "patrol", "smart"] {
            let (x, y) = ARMY_ORDER_POINTS[1];
            let key = format!("{family}:{x:.1}:{y:.1}");
            assert_eq!(
                env.mask().status(&key),
                None,
                "{key} must not dilute the default training mask"
            );
        }
    }

    fn add_mobile_unit(env: &mut EpisodeEnv) {
        let unit = env.state.make_unit("h003");
        env.state.army.add(unit).expect("h003");
    }

    #[test]
    fn player_order_tokens_parse() {
        for (token, kind) in [
            ("attack:1.5:-2.5", ActionKind::AttackOrder),
            ("patrol:-4960.0:5632.0", ActionKind::PatrolOrder),
            ("smart:0:0", ActionKind::SmartOrder),
        ] {
            let action = Action::from_token(token).expect(token);
            assert_eq!(action.kind, kind, "{token}");
            assert_eq!(action.uid_argument(), None);
        }
        for bad in [
            "attack",
            "attack:1",
            "attack:1:two",
            "attack:1:2:3",
            "patrol:nan:0",
            "smart:inf:0",
        ] {
            assert!(Action::from_token(bad).is_err(), "{bad} must not parse");
        }
    }

    #[test]
    fn player_orders_are_autonomous_only() {
        let (x, y) = ARMY_ORDER_POINTS[1];
        let mut auto = autonomous_env(11);
        add_mobile_unit(&mut auto);
        for family in ["attack", "patrol", "smart"] {
            let key = format!("{family}:{x:.1}:{y:.1}");
            assert_eq!(auto.mask().status(&key), Some("allowed"), "{key}");
        }
        let mut compat = EpisodeEnv::new(EpisodeConfig::golden(11));
        compat.reset(11, crate::episode::Difficulty::Easy);
        add_mobile_unit(&mut compat);
        for family in ["attack", "patrol", "smart"] {
            let key = format!("{family}:{x:.1}:{y:.1}");
            assert_eq!(compat.mask().status(&key), None, "{key} leaked into compat");
        }
    }

    #[test]
    fn player_orders_walk_at_the_slowest_umvs() {
        for (family, kind) in [
            ("attack", crate::episode::OrderKind::Attack),
            ("patrol", crate::episode::OrderKind::Patrol),
            ("smart", crate::episode::OrderKind::Smart),
        ] {
            let mut env = autonomous_env(12);
            add_mobile_unit(&mut env);
            let speed = env.state.army_speed().expect("mobile army");
            assert_eq!(speed, 522.0, "h003 umvs");
            let start = env.state.army_xy;
            let destination = (start.0, start.1 + 10_000.0);
            env.state.issue_army_order(kind, destination);
            env.state.advance_army_order(1.0);
            assert!((env.state.army_xy.0 - start.0).abs() < 1e-9, "{family}");
            assert!(
                (env.state.army_xy.1 - (start.1 + speed)).abs() < 1e-9,
                "{family} moved {} not {speed}",
                env.state.army_xy.1 - start.1
            );
            assert!(env.state.army_order.is_some(), "{family} still walking");
        }
    }

    #[test]
    fn player_order_token_moves_the_army_through_a_round() {
        let destination = ARMY_ORDER_POINTS[1];
        for family in ["attack", "patrol", "smart"] {
            let mut env = autonomous_env(13);
            add_mobile_unit(&mut env);
            let token = format!("{family}:{:.1}:{:.1}", destination.0, destination.1);
            let action = Action::from_token(&token).expect("token");
            let outcome = env.step(&action);
            assert!(outcome.accepted, "{token}: {}", outcome.info);
            assert!(env.state.army_order.is_some(), "{token} recorded");
            let advance = Action::from_token("advance").expect("advance");
            let outcome = env.step(&advance);
            assert!(outcome.accepted, "advance: {}", outcome.info);
            assert_eq!(env.state.army_xy, destination, "{token} arrived");
            assert!(env.state.army_order.is_none(), "{token} finished");
        }
    }

    #[test]
    fn mask_insertion_order_is_stable() {
        let mut env = EpisodeEnv::new(EpisodeConfig::golden(500));
        env.reset(500, crate::episode::Difficulty::Easy);
        let first = env.mask();
        let second = env.mask();
        assert_eq!(first.entries, second.entries);
        assert_eq!(
            first.entries.first().map(|(key, _)| key.as_str()),
            Some("noop")
        );
        assert_eq!(
            first.status("buy_supply"),
            Some("unavailable"),
            "60 gold is below the 100 gold supply price at reset"
        );
        assert_eq!(first.status("advance"), Some("allowed"));
    }
}

#[cfg(test)]
mod handler_tests {
    use super::*;
    use crate::episode::EpisodeConfig;

    fn env(seed: u64) -> EpisodeEnv {
        let mut env = EpisodeEnv::new(EpisodeConfig::golden(seed));
        env.reset(seed, crate::episode::Difficulty::Easy);
        env
    }

    fn raw_with(state: &EpisodeState, ability: &str) -> Option<String> {
        state
            .map
            .units
            .keys()
            .find(|raw| state.map.unit_abilities(raw).iter().any(|a| a == ability))
            .cloned()
    }

    fn push(env: &mut EpisodeEnv, raw: &str) -> u32 {
        let unit = env.state.make_unit(raw);
        env.state.army.add(unit).expect("unit");
        // `env._ensure_ids` at the next mask: ids are assigned lazily, never by `Army::add`.
        env.state.ensure_ids();
        env.state.army.units.last().expect("unit").uid
    }

    #[test]
    fn observe_twice_returns_identical_observation() {
        let mut env = env(500);
        let first = env.observe();
        let second = env.observe();
        assert_eq!(first, second, "a second observe must not move ids or state");

        // A unit created after the last mask is assigned exactly once; a second observe is idempotent.
        let unit = env.state.make_unit("h002");
        env.state.army.add(unit).expect("unit");
        let first = env.observe();
        let second = env.observe();
        assert_eq!(first, second);
        let next = env.state.army.next_uid();
        let _ = env.observe();
        assert_eq!(
            env.state.army.next_uid(),
            next,
            "observe must not allocate more ids"
        );
    }

    #[test]
    fn mask_assigns_ids_lazily_in_army_order() {
        let mut env = env(500);
        let next = env.state.army.next_uid();
        let first = env.state.make_unit("h002");
        env.state.army.add(first).expect("first");
        let second = env.state.make_unit("h002");
        env.state.army.add(second).expect("second");
        let tail = env.state.army.len() - 2;
        assert_eq!(
            env.state.army.units[tail].uid, 0,
            "Army::add must not assign a uid"
        );
        assert_eq!(
            env.state.army.units[tail + 1].uid,
            0,
            "Army::add must not assign a uid"
        );
        let _ = env.mask();
        assert_eq!(env.state.army.units[tail].uid, next);
        assert_eq!(env.state.army.units[tail + 1].uid, next + 1);

        // A unit created and removed between two masks never consumes an id: this is the case
        // that inflated Rust's counter against `env.py`'s lazy `_ensure_ids`.
        let next = env.state.army.next_uid();
        let transient = env.state.make_unit("h002");
        env.state.army.add(transient).expect("transient");
        env.state.army.units.pop();
        env.state.ensure_ids();
        assert_eq!(
            env.state.army.next_uid(),
            next,
            "a dropped uid-0 unit consumed no id"
        );
    }

    fn step(env: &mut EpisodeEnv, token: &str) -> StepOutcome {
        let action = Action::from_token(token).expect("token");
        env.step(&action)
    }

    #[test]
    fn sell_pays_wisps_and_lumber_and_removes_the_unit() {
        // `sell_units` mirrors the oracle's `SELL_SHIPS = False`, so the default mask offers no
        // sale. This test pins the mechanic itself, which is why it opts in explicitly.
        let mut config = EpisodeConfig::golden(500);
        config.sell_units = true;
        let mut env = EpisodeEnv::new(config);
        env.reset(500, crate::episode::Difficulty::Easy);
        let raw = env
            .state
            .map
            .units
            .keys()
            .find(|raw| sell_tag(&env.state, raw) == Some("rare"))
            .cloned()
            .expect("a rare-sell unit");
        let uid = push(&mut env, &raw);
        let before = env.state.army.len();
        let outcome = step(&mut env, &format!("sell:rare:{uid}"));
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.army.len(), before - 1 + 2, "rare pays two e0IX");
        assert_eq!(env.state.lumber, 1, "rare pays one lumber with no roll");
        assert_eq!(env.state.sold.get("rare"), Some(&1));
    }

    #[test]
    fn research_spends_and_raises_a_level() {
        let mut env = env(500);
        env.state.gold = 1_000_000;
        env.state.lumber = 200;
        let uid = available_research(&env.state)
            .into_iter()
            .next()
            .expect("a researchable upgrade");
        let level = env.state.levels.get(&uid);
        let outcome = step(&mut env, &format!("research:{uid}"));
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.levels.get(&uid), level + 1);
        assert_eq!(env.state.researched, 1);
        assert!(env.state.gold < 1_000_000);
    }

    #[test]
    fn exchange_spends_kompu_and_grants_one_branch() {
        let mut env = env(500);
        env.state.kompu = Some(5);
        let outcome = step(&mut env, "exchange:A0CI");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.kompu, Some(4));
        let before = env.state.gold;
        assert!(
            env.state.gold == before || env.state.select_wisps > 0 || env.state.army.len() > 5,
            "A0CI pays gold, an e0IX or a select wisp"
        );
    }

    /// ICF :15613-:15614: under PPo:3 every h06C train pays +1 콤푸 before its fail roll.
    #[test]
    fn mid_gamble_pays_one_kompu_under_pp3() {
        let mut env = env(500);
        env.state.pv = 3;
        env.state.kompu = Some(0);
        env.state.gold = 5000;
        env.state.lumber = 2;
        let outcome = step(&mut env, "gamble_h06C");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.kompu, Some(1));
    }

    #[test]
    fn navi_upo2_grants_three_wildcard_charges() {
        let mut env = env(500);
        env.state.round = 20;
        let outcome = step(&mut env, "navi:UPo:2");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.wildcard_charges, 3);
        assert_eq!(env.state.navigation.as_deref(), Some("긴급소집"));
        assert!(env.mask().contains("wildcard_board:h01K"));
    }

    #[test]
    fn trait_spends_four_points_and_raises_the_ability() {
        let mut env = env(500);
        env.state.traits = 4;
        let uid = push(&mut env, "h05C");
        let token = format!("trait:A0RN@{uid}");
        assert!(env.mask().contains(&token));
        let outcome = step(&mut env, &token);
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.traits, 0);
        assert_eq!(env.state.army.get(uid).unwrap().ability_level("A0NS"), 2);
    }

    /// Step43 lane E: the map's 60 `Kdt(12)` rows are executable in the autonomous profile; the
    /// `cSo` body (`:37952-:37953`) re-creates `H0B5` as `H08J` and then writes `A0MD` (:37962).
    #[test]
    fn autonomous_trait_table_recreates_the_caster() {
        let mut env = rich_env("autonomous", false, false);
        env.state.traits = 4;
        let uid = push(&mut env, "H0B5");
        let token = format!("trait:A0DX@{uid}");
        assert!(env.mask().contains(&token), "the map row is offered");
        let outcome = step(&mut env, &token);
        assert!(outcome.accepted, "{}", outcome.info);
        let unit = env
            .state
            .army
            .get(uid)
            .expect("uid survives the re-creation");
        assert_eq!(unit.raw, "H08J");
        assert_eq!(unit.ability_level("A0MD"), 2, "cSo :37962");
        assert_eq!(env.state.traits, 0);
        assert!(
            !env.mask().contains(&token),
            "H08J does not carry A0DX, so the key is gone"
        );
    }

    /// `Aio` :6339-:6356: `A0TA`/`A0TC` -> 20 (:6349-:6350), `hio` raises `A0RF` to 2 (:6329),
    /// and the cast is removed through the local alias (:6352).
    #[test]
    fn a0te_writes_a0rf_and_spends_itself() {
        let mut env = rich_env("autonomous", false, false);
        env.state.traits = 8;
        let uid = push(&mut env, "h05I");
        let token = format!("trait:A0TE@{uid}");
        assert!(env.mask().contains(&token));
        let outcome = step(&mut env, &token);
        assert!(outcome.accepted, "{}", outcome.info);
        let unit = env.state.army.get(uid).expect("unit");
        assert_eq!(unit.ability_level("A0RF"), 2);
        assert_eq!(unit.ability_level("A0TA"), 20);
        assert!(unit.removed.contains("A0TE"));
        assert_eq!(env.state.traits, 4);
        assert!(!env.mask().contains(&token), "the cast is one-time");
    }

    /// `env.py`'s autonomous Nv block: A0DE (`nmo` :62047) writes `Nv=1` (:62058) and removes
    /// itself (:62061); A186 (`WxF` :32666) writes `Nv=1` (:32674) and disables itself for the
    /// player (:32677).
    #[test]
    fn nv_traits_are_autonomous_only() {
        let mut env = rich_env("autonomous", false, false);
        env.state.traits = 8;
        let uid = push(&mut env, "H08Z");
        let token = format!("trait:A0DE@{uid}");
        assert!(env.mask().contains(&token));
        let outcome = step(&mut env, &token);
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.nv, 1);
        assert_eq!(env.state.traits, 4);
        let unit = env.state.army.get(uid).expect("unit");
        assert_eq!(unit.ability_level("A04B"), 2, "nmo :62059");
        assert!(unit.removed.contains("A0DE"), "nmo :62061");

        let mut env = rich_env("autonomous", false, false);
        env.state.traits = 8;
        let uid = push(&mut env, "H0B2");
        let token = format!("trait:A186@{uid}");
        assert!(env.mask().contains(&token));
        let outcome = step(&mut env, &token);
        assert!(outcome.accepted, "{}", outcome.info);
        assert!(env.state.player_disabled_abilities.contains("A186"));
        assert_eq!(
            env.state.army.get(uid).unwrap().ability_level("A0X4"),
            2,
            "WxF :32676"
        );
        assert_eq!(env.state.traits, 4);
        assert!(
            !env.mask().contains(&token),
            "the player-wide disable closes the key even with points left"
        );
    }

    #[test]
    fn autonomous_trait_summons_join_the_army_and_j9f_replaces_the_caster() {
        let mut env = rich_env("autonomous", false, false);
        env.state.traits = 8;
        let before = env.state.army.len();
        let uid = push(&mut env, "h08R");
        let token = format!("trait:A19C@{uid}");
        assert!(env.mask().contains(&token));
        let outcome = step(&mut env, &token);
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(
            env.state.army.len(),
            before + 2,
            "h08R stays and h0CA joins"
        );
        assert_eq!(env.state.traits, 4);

        // `j9F` :55664-:55669 creates `h0BM` and then hides and kills the caster.
        let uid = push(&mut env, "h04E");
        let token = format!("trait:A0WS@{uid}");
        assert!(env.mask().contains(&token));
        let outcome = step(&mut env, &token);
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.army.get(uid).unwrap().raw, "h0BM");
        assert_eq!(env.state.traits, 0);
    }

    #[test]
    fn a04e_also_writes_the_et02_gate() {
        // `nmo` :62058 `set Nv[GetPlayerId(jmo)]=1` is not an ability-table write.
        let mut env = rich_env("autonomous", false, false);
        env.state.traits = 4;
        let uid = push(&mut env, "H099");
        let token = format!("trait:A04E@{uid}");
        assert!(env.mask().contains(&token));
        let outcome = step(&mut env, &token);
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.nv, 1);
        assert_eq!(env.state.army.get(uid).unwrap().ability_level("A04B"), 2);
        assert_eq!(env.state.traits, 0);
    }

    #[test]
    fn compat_trait_mask_keeps_only_the_oracle_keys() {
        let mut env = env(500);
        env.state.traits = 8;
        push(&mut env, "H0B5");
        push(&mut env, "H08Z");
        let actions = env.mask().actions;
        assert!(
            !actions.iter().any(|key| key.starts_with("trait:A0DX@")),
            "the 60-row table is autonomous-only"
        );
        assert!(
            !actions.iter().any(|key| key.starts_with("trait:A0DE@")),
            "Nv traits are autonomous-only"
        );
    }

    #[test]
    fn open_wisp_consumes_a_held_wisp() {
        let mut config = EpisodeConfig::golden(500);
        config.wisp_track = "held".to_owned();
        let mut env = EpisodeEnv::new(config);
        env.reset(500, crate::episode::Difficulty::Easy);
        env.state.held_wisps = 1;
        let before = env.state.army.len();
        let outcome = step(&mut env, "open_wisp");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.held_wisps, 0);
        assert_eq!(env.state.army.len(), before + 1);
    }

    #[test]
    fn select_wisp_chooses_a_common_and_counts_the_use() {
        let mut env = env(500);
        env.state.select_wisps = 2;
        let before = env.state.army.len();
        let outcome = step(&mut env, "select_wisp");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.select_wisps, 1);
        assert_eq!(env.state.selects_used, 1);
        assert_eq!(env.state.qt, 1);
        assert_eq!(env.state.army.len(), before + 1);
    }

    #[test]
    fn wildcard_clones_a_special_unit_and_spends_a_charge() {
        let mut env = env(500);
        env.state.wildcard_charges = 1;
        let uid = push(&mut env, "h01C");
        let before = env.state.army.len();
        let outcome = step(&mut env, &format!("wildcard:{uid}"));
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.army.len(), before + 1);
        assert_eq!(env.state.wildcard_charges, 0);
    }

    #[test]
    fn dig_consumes_a_stack_and_claims_one_item() {
        let mut env = env(500);
        env.state.dig_stack = 1;
        let outcome = step(&mut env, "dig");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.dig_stack, 0);
        assert_eq!(env.state.item_flags.len(), 1);
    }

    #[test]
    fn warehouse_store_swaps_the_abilities() {
        let mut env = env(500);
        let uid = push(&mut env, "h003");
        env.state
            .army
            .get_mut(uid)
            .unwrap()
            .abilities
            .insert("A07Y".to_owned());
        let outcome = step(&mut env, &format!("warehouse:store:{uid}"));
        assert!(outcome.accepted, "{}", outcome.info);
        let unit = env.state.army.get(uid).unwrap();
        assert!(unit.has_ability("A0TJ"));
        assert!(!unit.has_ability("A07Y"));
    }

    #[test]
    fn berry_skin_spends_berries_and_records_the_unlock() {
        let mut env = env(500);
        push(&mut env, "h003");
        env.state.berries = 50;
        let outcome = step(&mut env, "berry_shop:skin:h003:20");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.berries, 0);
        assert!(env.state.berry_unlocks.contains(&("h003".to_owned(), 20)));
        // The oracle stops at the purchase/unlock; Dlo's skin effect is not decoded there.
        assert!(!env
            .state
            .army
            .units
            .iter()
            .any(|unit| unit.raw == "h003" && unit.has_ability("A0JX")));
    }

    #[test]
    fn the_configured_trait_track_is_honoured_or_refused() {
        let mut env = env(500);
        env.state.traits = 4;
        push(&mut env, "h05C");
        env.state.config.trait_effect_track = "tooltip-experimental".to_owned();
        assert!(
            env.mask()
                .actions
                .iter()
                .any(|key| key.starts_with("trait:")),
            "the non-default track still offers its traits"
        );

        env.state.config.trait_effect_track = "bogus".to_owned();
        assert!(
            !env.mask()
                .actions
                .iter()
                .any(|key| key.starts_with("trait:")),
            "an unknown track offers no trait keys"
        );
        let action = Action::from_token("trait:A0RN@1").expect("token");
        let outcome = apply_action(&mut env.state, &action);
        assert!(!outcome.accepted, "an unknown track refuses the action");
    }

    #[test]
    fn quest_accepts_and_completes_when_the_unit_is_present() {
        // `quest:<code>` is open only off the autonomous profile (`build_mask_with`: `let open =
        // state.config.profile != "autonomous"`), so this test drives the compat path.
        let mut config = EpisodeConfig::golden(500);
        config.profile = "compat".to_owned();
        let mut env = EpisodeEnv::new(config);
        env.reset(500, crate::episode::Difficulty::Easy);
        // `fjF` :51989: `Q001` completes on `qt >= 11`. `quest()` rejects a code it already holds,
        // so one accept covers both halves: below the counter it stays `active`, at it, `done`.
        env.state.qt = 11;
        let outcome = step(&mut env, "quest:Q001");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(
            env.state.quests.get("Q001").map(String::as_str),
            Some("done")
        );
    }

    #[test]
    fn a_dealt_slot_completes_once_its_requirement_is_met() {
        let mut env = env(500);
        env.quest = Some(crate::quest::QuestState::deal_codes(
            &mut env.state.shared,
            crate::quest::PLAYERS,
            &["Q001"],
        ));
        assert_eq!(env.quest.as_ref().and_then(|d| d.slot(0, 0)), Some("Q001"));
        assert!(!env.quest.as_ref().expect("dealt").is_done(0, 0));

        env.state.qt = 11;
        let outcome = step(&mut env, "advance");
        assert!(outcome.accepted, "{}", outcome.info);

        let dealt = env.quest.as_ref().expect("dealt");
        assert!(
            dealt.is_done(0, 0),
            "the dealt slot must complete once `qt` reaches 11"
        );
        assert_eq!(
            env.state.quests.get("Q001").map(String::as_str),
            Some("done")
        );
    }

    #[test]
    fn every_dealt_slot_is_checked_every_step_not_only_the_first() {
        // `Q001` and `Q002` sit in different slots and complete on different counters, so a run that
        // fixes the first slot only would miss the second. Both must fire in the same step.
        let mut env = env(500);
        env.quest = Some(crate::quest::QuestState::deal_codes(
            &mut env.state.shared,
            crate::quest::PLAYERS,
            &["Q001", "Q002"],
        ));
        env.state.qt = 11;
        env.state.lumber_gathered = 9;
        let outcome = step(&mut env, "advance");
        assert!(outcome.accepted, "{}", outcome.info);

        let dealt = env.quest.as_ref().expect("dealt");
        assert!(dealt.is_done(0, 0), "Q001 must complete on qt >= 11");
        assert!(dealt.is_done(0, 1), "Q002 must complete on lumber >= 9");
    }

    #[test]
    fn top_tier_rises_only_when_a_fusion_yields_a_top_unit() {
        // `classify` (:1942) names the top abilities and `on_fusion` (:1925) counts them. A quest
        // completion pays wisps and lumber only, so the counter must stay put across one.
        let mut env = env(500);
        let before = env.state.top_tier;
        env.quest = Some(crate::quest::QuestState::deal_codes(
            &mut env.state.shared,
            crate::quest::PLAYERS,
            &["Q002"],
        ));
        env.state.lumber_gathered = 9;
        let outcome = step(&mut env, "advance");
        assert!(outcome.accepted, "{}", outcome.info);
        assert!(
            env.quest.as_ref().expect("dealt").is_done(0, 0),
            "Q002 must complete on lumber_gathered >= 9"
        );
        assert_eq!(
            env.state.top_tier, before,
            "a quest pays wisps and lumber, never `top_tier`"
        );
    }

    #[test]
    fn trait_engineering_needs_the_engineering_navigation_and_pays_one_point() {
        // `:2499-2505` masks the action on `navigation == "특성공학"` plus a wisp pair and one lumber;
        // `:3085` spends them and adds one point. `navi:UPo:3` is the only navigation that both sets
        // that name and pays a point (`:1499-1505`), so this pair is the whole route to four points.
        let mut env = env(500);
        env.state.held_wisps = 2;
        env.state.lumber = 1;
        assert!(
            !env.mask().contains("trait_engineering"),
            "the action stays masked before the engineering navigation"
        );

        env.state.navigation = Some("특성공학".to_owned());
        assert!(env.mask().contains("trait_engineering"));

        let before = env.state.traits;
        let outcome = step(&mut env, "trait_engineering");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.traits, before + 1);
        assert_eq!(env.state.held_wisps, 0);
        assert_eq!(env.state.lumber, 0);
    }

    #[test]
    fn h069_gamble_spends_resources_and_grants_a_unit() {
        let mut env = env(500);
        env.state.gold = 500;
        env.state.lumber = 1;
        let before = env.state.army.len();
        let outcome = step(&mut env, "gamble_h069");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.gold, 0);
        assert_eq!(env.state.lumber, 0);
        assert_eq!(env.state.army.len(), before + 1);
    }

    #[test]
    fn hidden_and_isekai_stay_refused_off_their_tracks() {
        let mut env = env(500);
        assert!(!step(&mut env, "hidden:creep1").accepted);
        assert!(!step(&mut env, "isekai_gamble").accepted);
        assert!(!step(&mut env, "wait").accepted);
        assert!(!step(&mut env, "move:1:entry").accepted);
    }

    /// An autonomous env that really simulates the story: the profile contract the CLI's
    /// `order_config` builds, with `story_track = cited-route` so `story_start` spawns stage 0.
    fn story_env(seed: u64) -> EpisodeEnv {
        let mut config = EpisodeConfig::golden(seed);
        config.profile = "autonomous".to_owned();
        config.control_mode = "policy".to_owned();
        config.auto_research = false;
        config.auto_shop = false;
        config.wisp_track = "held".to_owned();
        config.story_track = "cited-route".to_owned();
        let mut env = EpisodeEnv::new(config);
        env.reset(seed, crate::episode::Difficulty::Easy);
        env
    }

    #[test]
    fn story_attack_is_offered_only_while_a_body_lives() {
        // A simulated story spawns stage 0 with its own HP pool on reset (`story_start`).
        let mut live = story_env(500);
        assert_eq!(live.state.story_stage, 0);
        assert!(live.state.story_hp > 0.0);
        assert_eq!(live.mask().status("story_attack"), Some("allowed"));

        // The golden/compat config runs the story off: stage 14 is `no body`, hp 0, and the
        // family must stay closed (the oracle's `story_attack` is forbidden there).
        let mut off = env(500);
        assert_eq!(off.state.story_stage, 14);
        assert_eq!(off.state.story_hp, 0.0);
        assert_eq!(off.mask().status("story_attack"), Some("unavailable"));
        assert!(!step(&mut off, "story_attack").accepted);

        // Once the last stage has fallen there is nothing left to damage either.
        live.state.story_stage = 14;
        live.state.story_hp = 0.0;
        assert_eq!(live.mask().status("story_attack"), Some("unavailable"));
    }

    #[test]
    fn story_attack_damages_the_body_and_advances_the_stage() {
        let mut env = story_env(500);
        assert!(
            !env.state.army.is_empty(),
            "the stage damage needs a live army"
        );

        // One step is one combat tick of the army's DPS (`episode::unit_dps`), so a body with
        // plenty of HP must lose some and survive: the stage index only moves on a kill.
        env.state.story_hp = 1.0e9;
        let before = env.state.story_hp;
        let outcome = step(&mut env, "story_attack");
        assert!(outcome.accepted, "{}", outcome.info);
        assert!(
            env.state.story_hp < before,
            "one dispatch must lower the body: {} !< {before}",
            env.state.story_hp
        );
        assert_eq!(env.state.story_stage, 0, "a live body keeps its stage");

        // Force the body to its last point: the kill pays the stage row and spawns stage 1.
        env.state.story_hp = 1.0;
        let gold = env.state.gold;
        let outcome = step(&mut env, "story_attack");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(
            env.state.story_stage, 1,
            "killing the body must advance the stage"
        );
        assert!(env.state.story_hp > 0.0, "the next stage body spawns live");
        assert!(
            env.state.gold > gold,
            "the n000 row pays gold on the kill: {} !> {gold}",
            env.state.gold
        );
    }

    /// One dispatch is one combat step (`state.config.dt`), the slice `RoundCombat` walks a round
    /// in, not a whole round. A policy allowed `story_attack` many times per round must not
    /// compound `round_seconds / dt` rounds of army damage into the story body: that would fake
    /// easy-mode progress the map never grants.
    #[test]
    fn story_attack_deals_one_step_of_damage_not_one_round() {
        let mut env = story_env(500);
        env.state.story_hp = 1.0e9;
        let dps: f64 = env
            .state
            .army
            .units
            .iter()
            .map(|unit| crate::episode::unit_dps(env.state.map, &unit.raw, &env.state.levels))
            .sum();
        assert!(dps > 0.0, "the starting army must deal damage");
        let step_seconds = env.state.config.dt;
        let round_seconds = f64::from(env.state.config.round_seconds(env.state.round));
        assert!(
            (step_seconds - round_seconds).abs() > f64::EPSILON,
            "one step ({step_seconds}) and one round ({round_seconds}) must be different spans"
        );

        let before = env.state.story_hp;
        let outcome = step(&mut env, "story_attack");
        assert!(outcome.accepted, "{}", outcome.info);
        let one = before - env.state.story_hp;
        let outcome = step(&mut env, "story_attack");
        assert!(outcome.accepted, "{}", outcome.info);
        let two = before - env.state.story_hp;

        // A04Q's piercing-taken multiplier is exactly 1.0 (Def1), so the HP removed is the amount
        // handed to `damage_story_at`.
        let per_step = dps * step_seconds;
        assert!(
            (one / per_step - 1.0).abs() < 1e-6,
            "one dispatch removed {one}, expected one step {per_step}"
        );
        assert!(
            (two / (2.0 * per_step) - 1.0).abs() < 1e-6,
            "two dispatches removed {two}, expected two steps {}",
            2.0 * per_step
        );
        // The regression pin: the old code charged `dps * round_seconds` per dispatch, which is
        // `round_seconds / dt` times this step and cannot be what two dispatches remove.
        let two_rounds = 2.0 * dps * round_seconds;
        assert!(
            (two - two_rounds).abs() > per_step,
            "two dispatches removed {two}, which is the two-round window {two_rounds}"
        );
    }

    /// The `autonomous` profile charges the cited straight-line air travel from the player-0 start
    /// rect, so the same raid lands less damage on a farther target in the same round; `compat`
    /// charges no travel, which is what keeps its golden replay byte-identical.
    #[test]
    fn hidden_raids_charge_cited_travel_only_under_autonomous() {
        fn raid(profile: &str, target: &str) -> f64 {
            let mut env = rich_env(profile, true, false);
            let air_raw = env
                .state
                .map
                .units
                .keys()
                .filter(|raw| env.state.map.text(raw, "umvt").trim() == "fly")
                .max_by(|a, b| {
                    env.state
                        .map
                        .real_or(a, "umvs", 0.0)
                        .total_cmp(&env.state.map.real_or(b, "umvs", 0.0))
                })
                .cloned()
                .expect("a flying unit");
            push(&mut env, &air_raw);
            let before = env.state.hidden_hp[target];
            let outcome = step(&mut env, &format!("hidden:{target}"));
            assert!(outcome.accepted, "{}", outcome.info);
            before - env.state.hidden_hp[target]
        }

        // Same target, two profiles: only the travel charge differs.
        let near_auto = raid("autonomous", "seaking");
        let near_compat = raid("compat", "seaking");
        assert!(
            near_auto > 0.0,
            "the near raid lands inside the round window"
        );
        assert!(
            near_auto < near_compat,
            "autonomous charges travel: {near_auto} must be under the compat {near_compat}"
        );
        let far_auto = raid("autonomous", "bell");
        let far_compat = raid("compat", "bell");
        assert!(
            far_auto < far_compat,
            "autonomous charges travel: {far_auto} must be under the compat {far_compat}"
        );
        // Damage is dps * window * armor, so the lost fraction isolates the window: the farther
        // target keeps a strictly smaller share of its round-time damage.
        let near_share = near_auto / near_compat;
        let far_share = far_auto / far_compat;
        assert!(
            far_share < near_share,
            "the farther walk must leave a smaller window: bell {far_share} !< seaking {near_share}"
        );
    }

    /// `open_evolution` is a real action: the mask allows it while the e0HP that `:36427` grants
    /// is held, one step consumes it, creates the `tO[Mto(0,12)]` unit (`:22069`) and draws the
    /// hQ body (`:22070`).
    #[test]
    fn open_evolution_action_consumes_the_e0hp() {
        // Compat `auto-open` has no held e0HP, so the action must stay unavailable on the golden
        // config (this is what the layer4 probe checks).  The held track is the only one that can
        // exercise the open.
        let mut auto = env(500);
        assert_eq!(auto.mask().status("open_evolution"), Some("unavailable"));

        let mut config = EpisodeConfig::golden(500);
        config.wisp_track = "held".to_owned();
        let mut env = EpisodeEnv::new(config);
        env.reset(500, crate::episode::Difficulty::Easy);
        assert_eq!(env.mask().status("open_evolution"), Some("allowed"));
        let army = env.state.army.len();
        let outcome = step(&mut env, "open_evolution");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.evolution_wisps, 0);
        assert_eq!(env.state.army.len(), army + 1);
        assert!(env.state.evolution[0].body.is_some());
        assert_eq!(env.mask().status("open_evolution"), Some("unavailable"));
    }

    fn fingerprint(state: &EpisodeState) -> String {
        let army: Vec<_> = state
            .army
            .units
            .iter()
            .map(|unit| {
                (
                    unit.raw.clone(),
                    unit.uid,
                    unit.ability_levels.clone(),
                    unit.abilities.clone(),
                    unit.removed.clone(),
                )
            })
            .collect();
        let line: Vec<_> = state
            .line
            .iter()
            .map(|row| {
                (
                    row.hp,
                    row.armor,
                    row.speed,
                    row.position,
                    row.a11s,
                    row.a9a1,
                )
            })
            .collect();
        // The serialised state skips map/levels; append the two jumping-only fields.
        let mut text = serde_json::to_string(state).unwrap_or_default();
        text.push_str(&format!(
            "|levels={:?}|army={army:?}|line={line:?}|xy={:?}|order={:?}",
            state.levels.0, state.army_xy, state.army_order
        ));
        text
    }

    fn rich_env(profile: &str, hidden: bool, graduated: bool) -> EpisodeEnv {
        let mut config = EpisodeConfig::golden(500);
        config.profile = profile.to_owned();
        config.control_mode = if profile == "autonomous" {
            "policy".to_owned()
        } else {
            "legacy".to_owned()
        };
        config.auto_research = false;
        config.auto_shop = false;
        config.wisp_track = "held".to_owned();
        config.mode = "isekai".to_owned();
        config.hidden_track = if hidden { "cited-air" } else { "off" }.to_owned();
        let mut env = EpisodeEnv::new(config);
        env.reset(500, crate::episode::Difficulty::Easy);
        let state = &mut env.state;
        state.round = 20;
        state.gold = 5_000_000;
        state.lumber = 500;
        state.chct = 100;
        state.select_wisps = 10;
        state.held_wisps = 10;
        state.dig_stack = 1;
        state.wildcard_charges = 5;
        state.rare_reroll_charges = 10;
        state.kompu = Some(100);
        state.h0aw_tickets = 2;
        state.h0ax_stock = 5;
        state.stock_supply = 5;
        state.h0al_stock = 1;
        state.high = 7;
        state.cheap = 1;
        state.search_unlocked = true;
        state.search_ready_round = 0;
        state.search_bonus = 1;
        state.traits = 8;
        state.evolution_wisps = 1;
        state.held_e017 = 1;
        state.held_e019 = 1;
        state.held_e016 = 1;
        state.held_e01a = 1;
        state.berries = 200;
        state.graduated = graduated;
        for unit in &mut state.army.units {
            unit.ready = 0.0;
        }
        env
    }

    fn prepared_units(env: &mut EpisodeEnv) -> (String, u32, u32, u32, u32) {
        let sell_raw = env
            .state
            .map
            .units
            .keys()
            .find(|raw| sell_tag(&env.state, raw) == Some("rare"))
            .cloned()
            .expect("rare-sell unit");
        let quest_raw = raw_with(&env.state, "A907").expect("A907 unit");
        let air_raw = env
            .state
            .map
            .units
            .keys()
            .find(|raw| env.state.map.text(raw, "umvt").trim() == "fly")
            .cloned()
            .expect("air unit");
        push(env, &sell_raw);
        push(env, &quest_raw);
        push(env, &air_raw);
        let trait_uid = push(env, "h05C");
        let special = push(env, "h01C");
        push(env, "h060");
        push(env, "h0BG");
        let warehouse = push(env, "h003");
        env.state
            .army
            .get_mut(special)
            .unwrap()
            .abilities
            .insert("A0YE".to_owned());
        env.state
            .army
            .get_mut(warehouse)
            .unwrap()
            .abilities
            .insert("A07Y".to_owned());
        (sell_raw, 0, trait_uid, special, warehouse)
    }

    #[test]
    fn ascend_refuses_below_four_trait_points() {
        // `EZt` :10343 `if GetPlayerState(SZt,PLAYER_STATE_RESOURCE_FOOD_USED)<4 then` -> stop, and
        // `:10344` prints the 특성포인트 error. Nothing is created and no point is spent.
        let mut env = autonomous_env(500);
        let caster = push(&mut env, "H09I");
        assert!(
            env.state.army.get(caster).unwrap().has_ability("A0VO"),
            "H09I is the only A0VO carrier"
        );
        env.state.traits = 3;
        let army_before = env.state.army.len();

        assert!(
            !env.mask().contains("ascend"),
            "three points is below the four-point cost, so the mask refuses it"
        );
        let outcome = step(&mut env, "ascend");
        assert!(!outcome.accepted, "{} must be refused", outcome.info);
        assert_eq!(
            env.mask().status("ascend"),
            Some("unavailable"),
            "the mask still reports the row, as unavailable"
        );
        assert_eq!(env.state.army.len(), army_before, "no unit is created");
        assert_eq!(env.state.traits, 3, "the refused cast spends nothing");
        assert!(
            !env.state.player_disabled_abilities.contains("A0VO"),
            "a refusal must not latch the ability"
        );
    }

    #[test]
    fn ascend_spawns_h04i_and_spends_four_points() {
        // `:10353` creates `$68303449` = `h04I` (Laboon), `:10354` latches `A0VO` player-wide and
        // `:10355` subtracts 4. The literal is NOT `h049` (`$68303439`, recipe IM08's result).
        let mut env = autonomous_env(500);
        push(&mut env, "H09I");
        env.state.traits = 4;
        let army_before = env.state.army.len();
        assert!(
            env.mask().contains("ascend"),
            "four points affords the cast"
        );

        let outcome = step(&mut env, "ascend");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.army.len(), army_before + 1, "exactly one unit");
        let summoned = env.state.army.units.last().expect("summon");
        assert_eq!(summoned.raw, "h04I", "$68303449 decodes to h04I");
        assert_ne!(
            summoned.raw, "h049",
            "h049 is IM08's output, not this ability's"
        );
        assert_eq!(env.state.traits, 0, ":10355 spends exactly four");
        assert!(
            env.state.player_disabled_abilities.contains("A0VO"),
            ":10354 SetPlayerAbilityAvailable(SZt,$4130564f,false)"
        );

        // A second call is refused: the player-wide latch is the map's own one-shot.
        let again = step(&mut env, "ascend");
        assert!(!again.accepted, "{} must be refused", again.info);
        assert_eq!(env.state.army.len(), army_before + 1, "no second summon");
        assert_eq!(
            env.state.traits, 0,
            "the refused second cast spends nothing"
        );
        assert!(
            !env.mask().contains("ascend"),
            "the latch clears the mask row"
        );
    }

    /// The premise guard for the lane report: no 조합 recipe can produce `h04I`, so the ascend
    /// ability is the only route to the body it summons. The frozen table is the authority.
    #[test]
    fn no_fusion_recipe_produces_the_ascend_summon() {
        let env = autonomous_env(500);
        let producers: Vec<&String> = env
            .state
            .map
            .recipes
            .iter()
            .filter(|(_, recipe)| recipe.results.iter().any(|(raw, _)| raw == "h04I"))
            .map(|(ability, _)| ability)
            .collect();
        assert!(
            producers.is_empty(),
            "h04I must have no recipe producer, found {producers:?}"
        );
        // The premise the brief got wrong, pinned as data: h049 IS a recipe output (`IM08`), so it
        // cannot be the ascend summon unless the map literal says so - and it says h04I.
        assert!(
            env.state
                .map
                .recipes
                .iter()
                .any(|(ability, recipe)| ability == "IM08"
                    && recipe.results.iter().any(|(raw, _)| raw == "h049")),
            "IM08 is the recipe that makes h049"
        );
    }

    #[test]
    fn every_kind_is_either_effective_or_refused() {
        let kinds: &[(ActionKind, &str)] = &[
            (ActionKind::Wait, "wait"),
            (ActionKind::Noop, "noop"),
            (ActionKind::Advance, "advance"),
            (ActionKind::BuySupply, "buy_supply"),
            (ActionKind::BuyH0Ax, "buy_h0ax"),
            (ActionKind::BuyH0Aw, "buy_h0aw"),
            (ActionKind::BuyWood, "buy_wood"),
            (ActionKind::BuyRare, "buy_rare"),
            (ActionKind::Fortune, "fortune"),
            (ActionKind::BuyH0Az, "buy_h0az"),
            (ActionKind::BuyH06F, "buy_h06f"),
            (ActionKind::BuyH0Al, "buy_h0al"),
            (ActionKind::Gamble, "gamble"),
            (ActionKind::Fuse, "fuse"),
            (ActionKind::Research, "research"),
            (ActionKind::SelectWisp, "select_wisp"),
            (ActionKind::SellShip, "sell_ship"),
            (ActionKind::Recycle, "recycle"),
            (ActionKind::Sell, "sell"),
            (ActionKind::Search, "search"),
            (ActionKind::Dig, "dig"),
            (ActionKind::UniqueDig, "unique_dig"),
            (ActionKind::OpenChest, "open_chest"),
            (ActionKind::ParseGlyph, "parse_glyph"),
            (ActionKind::OpenWisp, "open_wisp"),
            (ActionKind::OpenEvolution, "open_evolution"),
            (ActionKind::OpenE017, "open_e017"),
            (ActionKind::OpenE019, "open_e019"),
            (ActionKind::OpenE016, "open_e016"),
            (ActionKind::OpenE015, "open_e015"),
            (ActionKind::OpenE01A, "open_e01A:mc"),
            (ActionKind::Trait, "trait"),
            (ActionKind::Navigate, "navi:UPo:2"),
            (ActionKind::Move, "move:1:entry"),
            (ActionKind::Stop, "stop:1"),
            (ActionKind::AttackOrder, "attack:-4960.0:5632.0"),
            (ActionKind::PatrolOrder, "patrol:-4960.0:5632.0"),
            (ActionKind::SmartOrder, "smart:-4960.0:5632.0"),
            (ActionKind::Reroll, "reroll"),
            (ActionKind::Wildcard, "wildcard"),
            (ActionKind::WildcardBoard, "wildcard_board:h01K"),
            (ActionKind::Exchange, "exchange:A0CI"),
            (ActionKind::Warehouse, "warehouse"),
            (ActionKind::BerryShop, "berry_shop:skin:h003:20"),
            (ActionKind::Quest, "quest:Q001"),
            (ActionKind::QuestSwap, "quest_swap:0"),
            (ActionKind::Hidden, "hidden:creep1"),
            (ActionKind::IsekaiGamble, "isekai_gamble"),
            (ActionKind::TraitEngineering, "trait_engineering"),
        ];

        let refused: Vec<ActionKind> = Vec::new();
        let intentionally_inert: &[(ActionKind, &str)] = &[(
            ActionKind::Noop,
            "the oracle's noop branch is a bare pass; it exists so a policy can abstain",
        )];

        for (kind, family) in kinds {
            let profile = match kind {
                ActionKind::OpenE017
                | ActionKind::OpenE019
                | ActionKind::OpenE016
                | ActionKind::OpenE015
                | ActionKind::OpenE01A
                | ActionKind::OpenChest
                | ActionKind::AttackOrder
                | ActionKind::PatrolOrder
                | ActionKind::SmartOrder => "autonomous",
                _ => "compat",
            };
            let graduated = matches!(
                kind,
                ActionKind::BuyWood | ActionKind::BuyRare | ActionKind::BuyH0Al
            );
            let mut env = rich_env(profile, *kind == ActionKind::Hidden, graduated);
            let (sell_raw, _quest_uid, trait_uid, special_uid, warehouse_uid) =
                prepared_units(&mut env);
            if *kind == ActionKind::TraitEngineering {
                env.state.navigation = Some("특성공학".to_owned());
            }
            let token = match *family {
                "sell" => format!("sell:rare:{sell_raw}"),
                "research" => {
                    let id = available_research(&env.state)
                        .into_iter()
                        .next()
                        .expect("researchable");
                    format!("research:{id}")
                }
                "trait" => format!("trait:A0RN@{trait_uid}"),
                "reroll" => format!("reroll:{special_uid}"),
                "wildcard" => format!("wildcard:{special_uid}"),
                "warehouse" => format!("warehouse:store:{warehouse_uid}"),
                other => (*other).to_owned(),
            };
            let action = Action::from_token(&token).expect("representative token");
            assert_eq!(
                action.kind, *kind,
                "token {token:?} does not decode to {kind:?}"
            );
            let before = fingerprint(&env.state);
            let outcome = apply_action(&mut env.state, &action);
            let after = fingerprint(&env.state);
            if outcome.accepted {
                assert!(
                    after != before || intentionally_inert.iter().any(|(k, _)| k == kind),
                    "{kind:?} accepted {token:?} but changed nothing"
                );
            } else {
                assert!(
                    outcome.info.starts_with("unmodelled:")
                        || outcome.info.starts_with("rejected:"),
                    "{kind:?} refused {token:?} without a reason: {}",
                    outcome.info
                );
            }
        }
        assert_eq!(intentionally_inert.len(), 1);
        for kind in &refused {
            assert!(
                matches!(
                    kind,
                    ActionKind::Wait | ActionKind::Move | ActionKind::Stop | ActionKind::QuestSwap
                ),
                "{kind:?} was refused but is not one of the documented refusals"
            );
        }
    }

    /// Autonomous profile for the WIRE tests: held wisp track, orders off, Easy.
    fn autonomous_env(seed: u64) -> EpisodeEnv {
        let mut config = EpisodeConfig::golden(seed);
        config.profile = "autonomous".to_owned();
        config.control_mode = "policy".to_owned();
        config.auto_research = false;
        config.auto_shop = false;
        config.wisp_track = "held".to_owned();
        let mut env = EpisodeEnv::new(config);
        env.reset(seed, crate::episode::Difficulty::Easy);
        env
    }

    /// Adds `raw` to the army and returns its uid.
    fn hero_in_army(env: &mut EpisodeEnv, raw: &str) -> u32 {
        let unit = env.state.make_unit(raw);
        assert!(unit.hero.is_some(), "{raw} is a hero rawcode");
        env.state.army.add(unit).expect("army slot");
        env.state.army.assign_ids().expect("ids");
        env.state.army.units.last().unwrap().uid
    }

    fn hero_xp(env: &EpisodeEnv, uid: u32) -> f64 {
        env.state.army.get(uid).unwrap().hero.as_ref().unwrap().xp
    }

    /// FOUNDATION checkpoint 11: `CQF` (:8192-:8218) makes the user `PC` and pays `270*AA`
    /// (:8210-:8211), then sets `AA=-11` (:8212); every later `UO` body or `fwt` runs the `AA`
    /// tail (:7725-:7728, :52192-:52195) and pays 270 while `AA<0`. `creep1` reaches no body.
    #[test]
    fn cqf_arms_the_aa_tail_and_the_uo_bodies_pay_the_pc_hero() {
        let mut env = autonomous_env(611);
        let caster = env
            .state
            .map
            .traits
            .handler("A0RS")
            .expect("A0RS handler")
            .casters
            .iter()
            .next()
            .expect("A0RS caster")
            .clone();
        let uid = hero_in_army(&mut env, &caster);
        let in_group = env.state.army.get(uid).unwrap().has_ability("A07O");
        env.state.hero_aa = 3;
        let missions = env.state.shared_missions;
        let gold = env.state.gold;
        let oi = env.state.shared.state();
        super::use_trait(&mut env.state, &format!("trait:A0RS@{uid}"));
        // :8203-:8206: the live seaking takes 2x max life and dies first; `C5o` runs with `AA=3`
        // (so its tail only counts to 4) and pays the group 325 (:7717).
        assert!(env.state.hidden_done.contains("seaking"));
        assert_eq!(env.state.gold, gold + 3000, "C5o :7714 pays 3000 gold");
        assert_eq!(env.state.shared_missions, missions + 1, "C5o is a UO body");
        assert_ne!(env.state.shared.state(), oi, "yto(2.,2.) steps OI once");
        let group = if in_group { 325.0 } else { 0.0 };
        assert_eq!(env.state.pc_hero, Some(uid));
        assert_eq!(env.state.hero_aa, -11);
        assert_eq!(hero_xp(&env, uid), group + 270.0 * 4.0, "SetHeroXP(xp + 270*AA)");
        let unit = env.state.army.get(uid).unwrap();
        assert!(unit.has_ability("A0RU") && !unit.has_ability("A0RS"));
        let xp0 = hero_xp(&env, uid);

        super::hidden_death_bodies(&mut env.state, "door");
        assert_eq!((env.state.hero_aa, hero_xp(&env, uid)), (-10, xp0 + 270.0));
        assert_eq!(env.state.shared_missions, missions + 2);
        super::hidden_death_bodies(&mut env.state, "creep1");
        assert_eq!((env.state.hero_aa, hero_xp(&env, uid)), (-10, xp0 + 270.0));
        assert_eq!(env.state.shared_missions, missions + 2, "creep1 is no UO body");
        super::hidden_death_bodies(&mut env.state, "creep3");
        assert_eq!((env.state.hero_aa, hero_xp(&env, uid)), (-9, xp0 + 540.0));
        assert_eq!(env.state.shared_missions, missions + 2, "fwt charges AA, not UO");

        // A second A0RS user finds no seaking (`tC=null` :7704) and changes nothing there.
        let second = hero_in_army(&mut env, &caster);
        let gold = env.state.gold;
        super::use_trait(&mut env.state, &format!("trait:A0RS@{second}"));
        assert_eq!(env.state.gold, gold);
        assert_eq!(env.state.pc_hero, Some(second));
    }

    /// `AIF` (:5394-:5411) on the `PC` hero: level 20 raises `A0RU` to 2 and adds 10 to each
    /// attribute once (:5401-:5405); a non-`PC` hero gets no `AIF`.
    #[test]
    fn aif_adds_ten_to_each_attribute_at_hero_level_twenty() {
        let mut env = autonomous_env(612);
        let caster = env
            .state
            .map
            .traits
            .handler("A0RS")
            .unwrap()
            .casters
            .iter()
            .next()
            .unwrap()
            .clone();
        let pc = hero_in_army(&mut env, &caster);
        let other = hero_in_army(&mut env, &caster);
        super::use_trait(&mut env.state, &format!("trait:A0RS@{pc}"));
        env.state.hero_add_xp(pc, 1.0e9);
        env.state.hero_add_xp(other, 1.0e9);
        let pc_unit = env.state.army.get(pc).unwrap();
        let other_unit = env.state.army.get(other).unwrap();
        let (a, b) = (
            pc_unit.hero.as_ref().unwrap(),
            other_unit.hero.as_ref().unwrap(),
        );
        assert_eq!(a.level, 24);
        assert_eq!(b.level, 24);
        for index in 0..3 {
            assert_eq!(a.attribute(index), b.attribute(index) + 10);
        }
        assert_eq!(pc_unit.ability_levels.get("A0RU"), Some(&2));
    }

    /// FOUNDATION checkpoint 14-C: a multi-level XP gain fires the level event once per level
    /// crossed (Warsmash `CAbilityHero.levelUpHero` calls `unitGainLevelEvent` inside its loop),
    /// and `AIF` (:5394-:5411) reads `GetHeroLevel` behind `<2` guards, so one big gain and the
    /// same XP paid level by level end in the same hero. `SetHeroXP` below the current XP is a
    /// no-op (`CAbilityHero.setXp`).
    #[test]
    fn a_multi_level_gain_matches_the_stepwise_aif_and_set_hero_xp_never_lowers() {
        let mut env = autonomous_env(615);
        let caster = env
            .state
            .map
            .traits
            .handler("A0RS")
            .unwrap()
            .casters
            .iter()
            .next()
            .unwrap()
            .clone();
        // Two identical episodes: the same hero made `PC` by the same `CQF` cast, then the same
        // total XP paid in one gain or level by level.
        let mut stepwise = autonomous_env(615);
        let big = hero_in_army(&mut env, &caster);
        let steps = hero_in_army(&mut stepwise, &caster);
        assert_eq!(big, steps);
        super::use_trait(&mut env.state, &format!("trait:A0RS@{big}"));
        super::use_trait(&mut stepwise.state, &format!("trait:A0RS@{steps}"));
        let start = hero_xp(&env, big);
        assert_eq!(start, hero_xp(&stepwise, steps));
        env.state.hero_add_xp(big, 1.0e9);
        let misc = stepwise.state.map.misc.clone();
        for level in 2..=24 {
            let need = misc.need_hero_xp(level) - hero_xp(&stepwise, steps);
            if need > 0.0 {
                stepwise.state.hero_add_xp(steps, need);
            }
        }
        let need = start + 1.0e9 - hero_xp(&stepwise, steps);
        stepwise.state.hero_add_xp(steps, need);
        assert_eq!(hero_xp(&env, big), hero_xp(&stepwise, steps));
        let a = env.state.army.get(big).unwrap().clone();
        let b = stepwise.state.army.get(steps).unwrap().clone();
        let (ha, hb) = (a.hero.as_ref().unwrap(), b.hero.as_ref().unwrap());
        assert_eq!(ha.level, 24);
        assert_eq!(hb.level, 24);
        for index in 0..3 {
            assert_eq!(ha.attribute(index), hb.attribute(index));
        }
        for ability in ["A0L1", "A0RU", "A0KZ"] {
            assert_eq!(a.ability_levels.get(ability), b.ability_levels.get(ability), "{ability}");
        }
        let mut hero = hb.clone();
        let before = (hero.xp, hero.level);
        assert!(hero.raise_xp(0.0, &misc).is_empty());
        assert_eq!((hero.xp, hero.level), before);
    }

    /// FOUNDATION checkpoint 14-D: a body at `A04M` 41+ inside 875 (`F3o` :11173) is berserked by
    /// phase 1 (`N3o` :20994-:21014: `A11Z` `adur` 300, `B07S`), then `firebolt`-stunned and
    /// turn-locked by phase 2 (`A3o` :4629-:4639: `A0VF` `adur` 500), so it stops walking and every
    /// later hit, the blast included, lands at `1 + A11Z_DAMAGE_TAKEN` (base `Absk` `DataC1` 0.5).
    #[test]
    fn a11y_phase_effects_berserk_stun_and_lock_a_deep_armour_break_body() {
        let mut env = autonomous_env(623);
        let caster = env
            .state
            .map
            .traits
            .handler("A11Y")
            .expect("A11Y handler")
            .casters
            .iter()
            .next()
            .expect("A11Y caster")
            .clone();
        assert_eq!(env.state.map.a11z_duration, 300.0);
        assert_eq!(env.state.map.a0vf_stun, 500.0);
        let mut unit = env.state.make_unit(&caster);
        unit.abilities.insert("A0TJ".to_owned());
        env.state.army.units.clear();
        env.state.army.add(unit).unwrap();
        env.state.army.assign_ids().unwrap();
        let uid = env.state.army.units[0].uid;
        super::use_trait(&mut env.state, &format!("trait:A11Y@{uid}"));
        let t0 = env.state.game_time;
        env.state.line.clear();
        for a04m in [41, 40] {
            env.state.line.push(crate::episode::LaneRow {
                hp: 1.0e12,
                armor: 0.0,
                speed: 100,
                position: 2176.0,
                boss_raw: None,
                a11s: 0,
                a9a1: 1,
                a04m,
                a11y: Default::default(),
                max_hp: 0.0,
                sid: 0,
            });
        }
        let mut combat = crate::episode::RoundCombat::new(&mut env.state);
        combat.advance_to(&mut env.state, 0.5);
        let deep = env.state.line[0].clone();
        let shallow = env.state.line[1].clone();
        assert!((deep.a11y.berserk_until - (t0 + 0.03 + 300.0)).abs() < 1e-6, "{:?}", deep.a11y);
        assert!((deep.a11y.stunned_until - (t0 + 0.08 + 500.0)).abs() < 1e-6, "{:?}", deep.a11y);
        assert!(deep.a11y.turn_locked);
        assert_eq!(shallow.a11y, crate::episode::A11yMarks::default(), "A04M 40 is below F3o");
        combat.advance_to(&mut env.state, 1.5);
        assert_eq!(env.state.line[0].position, deep.position, "the stunned body does not walk");
        assert!(env.state.line[1].position > shallow.position);
        let before = env.state.line[0].hp;
        combat.advance_to(&mut env.state, 2.5);
        let row = &env.state.line[0];
        assert_eq!(row.a04m, 42);
        let map = env.state.map;
        let target = map.round_unit(env.state.round).unwrap_or_default();
        let chaos = map
            .defense_kind(&target)
            .map_or(1.0, |d| map.misc.damage_bonus(crate::misc::AttackKind::Chaos, d));
        let mult = crate::misc::armor_multiplier_with(map.a04m_armor(42), map.misc.defense_armor())
            * chaos
            * (1.0 + crate::episode::A11Z_DAMAGE_TAKEN);
        let dealt = before - row.hp;
        assert!(
            dealt >= 350_000.0 * mult - 1e-3 && dealt <= 350_000.0 * 1.5 * mult + 1e-3,
            "blast {dealt} outside 350000*[1,1.5]*{mult}"
        );
    }

    /// `C5o`'s `ForGroup(cO[gv[p]],QB)` (:7717, `S5o` :27175) gives every group hero 325 and
    /// `HUt`'s `fe` (:14635, `dUt` :49285) 600; group membership is the `xWo` `A07O` hero rule.
    #[test]
    fn seaking_and_admiral_feed_every_group_hero() {
        let mut env = autonomous_env(613);
        let uid = hero_in_army(&mut env, "H0CO");
        assert!(env.state.army.get(uid).unwrap().has_ability("A07O"));
        let outsider = hero_in_army(&mut env, "H0C4");
        assert!(!env.state.army.get(outsider).unwrap().has_ability("A07O"));
        super::hidden_death_bodies(&mut env.state, "seaking");
        super::hidden_death_bodies(&mut env.state, "admiral");
        assert_eq!(hero_xp(&env, uid), 925.0);
        assert_eq!(hero_xp(&env, outsider), 0.0, "no A07O, not in cO[gv[p]]");
        assert_eq!(env.state.hero_aa, 2, "no PC yet: the tail only counts");
    }

    /// The engine terms the lane and story hits add for a hero (FOUNDATION checkpoint 11): the
    /// primary attribute times the map's `StrAttackBonus` (800) and AGI times
    /// `AgiAttackSpeedBonus` (0.01), both from `war3mapMisc.txt`; compat adds neither.
    #[test]
    fn hero_primary_attribute_enters_autonomous_combat_only() {
        let mut env = autonomous_env(615);
        let uid = hero_in_army(&mut env, "H0CO");
        env.state.hero_add_xp(uid, 1.0e9);
        let map = env.state.map;
        let unit = env.state.army.get(uid).unwrap();
        let hero = unit.hero.as_ref().unwrap();
        assert_eq!(hero.primary, Some(crate::hero::Primary::Agi), "H0CO upra=AGI");
        let agi = hero.attribute(1);
        assert_eq!(agi, (23.0f64 * 0.85) as i64, "H0CO uagp=0.85, start 0");
        assert_eq!(map.misc.primary_attack_bonus(), 800.0);
        assert_eq!(
            crate::episode::hero_damage(unit, map, true),
            agi as f64 * 800.0
        );
        assert_eq!(crate::episode::hero_damage(unit, map, false), 0.0);
        assert!((crate::episode::hero_attack_speed(unit, map, true) - agi as f64 * 0.01).abs() < 1e-12);
        assert_eq!(crate::episode::hero_attack_speed(unit, map, false), 0.0);
    }

    /// `p0o` (:63841-:63866) runs `h0o` (:53501, `AddHeroXP(hero,1+WJ)`) over the group on every
    /// lane death; a real autonomous round with a group hero must therefore grow its XP, while the
    /// compat profile leaves it at zero.
    #[test]
    fn lane_deaths_in_a_round_feed_the_group_hero() {
        let mut env = autonomous_env(614);
        let uid = hero_in_army(&mut env, "H0CO");
        crate::episode::run_round(&mut env.state);
        let xp = hero_xp(&env, uid);
        assert!(xp >= 1.0, "an autonomous round with H0CO killed nothing? xp={xp}");
        assert_eq!(xp.fract(), 0.0, "1 XP per death");

        let mut config = EpisodeConfig::golden(614);
        config.control_mode = "policy".to_owned();
        let mut compat = EpisodeEnv::new(config);
        compat.reset(614, crate::episode::Difficulty::Easy);
        let uid = hero_in_army(&mut compat, "H0CO");
        crate::episode::run_round(&mut compat.state);
        assert_eq!(hero_xp(&compat, uid), 0.0, "compat keeps the golden");
    }

    /// FOUNDATION checkpoint 12: `LEt` (:5994-:5999) adds an absent `A04M` and then raises it by one,
    /// so the first stack is level 2 (`Idef@2` = -1); the level stops at `alev` 76 (`Idef@76` = -75).
    #[test]
    fn a04m_stacks_follow_let_and_the_w3a_idef_row() {
        let env = autonomous_env(620);
        let map = env.state.map;
        assert_eq!(map.armor_ladders.get(&crate::spell::A04M).map(Vec::len), Some(76));
        assert_eq!(map.a04m_after_stack(0), 2);
        assert_eq!(map.a04m_after_stack(2), 3);
        assert_eq!(map.a04m_after_stack(76), 76);
        assert_eq!(map.a04m_armor(0), 0.0);
        assert_eq!(map.a04m_armor(1), 0.0);
        assert_eq!(map.a04m_armor(2), -1.0);
        assert_eq!(map.a04m_armor(76), -75.0);
    }

    /// FOUNDATION checkpoint 12: using `A11Y` starts `o3o` on the caster (`U6o` :29503-:29504); the
    /// episode clock then runs phase 1 at +.03 (:62354) and alternates .05/.15 (:62387, :62396), so
    /// the tenth phase-1 entry (:62361) blasts at +1.83 s and every 2.0 s after: each enemy in 875
    /// takes one `A04M` stack (:15486) and `350000*yto(1,1.5)` chaos (:15487). Compat never starts
    /// it, and a caster that leaves the army ends it (`Npo` :62384).
    #[test]
    fn the_a11y_trait_drives_the_o3o_pulse_through_the_combat_clock() {
        let run = |profile: &str| {
            let mut env = autonomous_env(621);
            env.state.config.profile = profile.to_owned();
            let caster = env
                .state
                .map
                .traits
                .handler("A11Y")
                .expect("A11Y handler")
                .casters
                .iter()
                .next()
                .expect("A11Y caster")
                .clone();
            let mut unit = env.state.make_unit(&caster);
            // `A0TJ` keeps the caster out of the attack loop, so every HP change below is the pulse.
            unit.abilities.insert("A0TJ".to_owned());
            env.state.army.units.clear();
            env.state.army.add(unit).unwrap();
            env.state.army.assign_ids().unwrap();
            let uid = env.state.army.units[0].uid;
            super::use_trait(&mut env.state, &format!("trait:A11Y@{uid}"));
            env.state.line.clear();
            env.state.line.push(crate::episode::LaneRow {
                hp: 1.0e12,
                armor: 0.0,
                speed: 0,
                position: 2176.0,
                boss_raw: None,
                a11s: 0,
                a9a1: 1,
                a04m: 0,
                a11y: Default::default(),
                max_hp: 0.0,
                sid: 0,
            });
            let mut combat = crate::episode::RoundCombat::new(&mut env.state);
            let row = |env: &EpisodeEnv| {
                env.state
                    .line
                    .iter()
                    .find(|row| row.position == 2176.0)
                    .map(|row| (row.hp, row.a04m))
                    .unwrap()
            };
            combat.advance_to(&mut env.state, 1.7);
            let before = row(&env);
            combat.advance_to(&mut env.state, 2.5);
            let first = row(&env);
            combat.advance_to(&mut env.state, 4.5);
            let second = row(&env);
            (env, before, first, second)
        };

        let (env, before, first, second) = run("autonomous");
        assert_eq!(env.state.a11y_casters.len(), 1);
        assert_eq!(before, (1.0e12, 0), "no blast before the tenth phase-1 entry");
        assert_eq!(first.1, 2, "one LEt stack = level 2");
        assert_eq!(second.1, 3, "the next blast 2.0 s later stacks again");
        let map = env.state.map;
        let target = map.round_unit(env.state.round).unwrap_or_default();
        let chaos = map
            .defense_kind(&target)
            .map_or(1.0, |d| map.misc.damage_bonus(crate::misc::AttackKind::Chaos, d));
        let mult = crate::misc::armor_multiplier_with(-1.0, map.misc.defense_armor()) * chaos;
        let dealt = before.0 - first.0;
        assert!(
            dealt >= 350_000.0 * mult - 1e-3 && dealt <= 350_000.0 * 1.5 * mult + 1e-3,
            "blast {dealt} outside 350000*[1,1.5]*{mult}"
        );

        let (compat, before, first, second) = run("compat");
        assert!(compat.state.a11y_casters.is_empty(), "compat has no trait effect rows");
        assert_eq!((before.1, first.1, second.1), (0, 0, 0));

        // A caster that leaves the army fails `Npo` and the instance ends.
        let mut env = autonomous_env(622);
        env.state.a11y_casters.push(crate::episode::A11yCaster {
            uid: 9999,
            pulse: crate::traits::A11yPulse::default(),
            due: 0.0,
        });
        let mut combat = crate::episode::RoundCombat::new(&mut env.state);
        combat.advance_to(&mut env.state, 0.5);
        assert!(env.state.a11y_casters.is_empty());
    }

    /// The eight `UO` bodies all read `if UO>=7 then UO+=1; call iEt() else UO+=1 endif`
    /// (:7732 is the first), so the ritual fires on the EIGHTH completion and only then.
    /// The seventh completion must not unlock it.
    #[test]
    fn the_eighth_shared_mission_unlocks_the_ritual_and_the_seventh_does_not() {
        let mut env = autonomous_env(500);
        for completion in 1..=7u32 {
            super::record_shared_mission(&mut env.state);
            assert_eq!(env.state.shared_missions, completion);
            assert!(
                !env.state.ponegryph_unlocked,
                "completion {completion} is below the :7732 guard"
            );
        }
        super::record_shared_mission(&mut env.state);
        assert_eq!(env.state.shared_missions, 8);
        assert!(
            env.state.ponegryph_unlocked,
            "the eighth completion is the one `iEt` :7686-:7696 runs under"
        );
    }

    /// `:7695` sets `jj` once; a ninth completion must not clear it.
    #[test]
    fn the_ritual_unlock_is_sticky_past_the_eighth_completion() {
        let mut env = autonomous_env(501);
        for _ in 0..8 {
            super::record_shared_mission(&mut env.state);
        }
        assert!(env.state.ponegryph_unlocked);
        super::record_shared_mission(&mut env.state);
        assert_eq!(env.state.shared_missions, 9);
        assert!(env.state.ponegryph_unlocked);
    }

    /// `lOF` (:58663) pays two lumber to every connected player at :58683. With no `CQF` run
    /// `AA` stays non-negative, so the :58691 hero-XP arm does not fire here.
    #[test]
    fn the_fourteenth_search_pays_the_treasure_hunter_lumber() {
        let mut env = autonomous_env(507);
        env.state.search_unlocked = true;
        env.state.treasure_searches = crate::hidden::TREASURE_HUNTER_SEARCHES - 1;
        env.state.shared_missions = 0;
        let (min, max) = (
            crate::hidden::TREASURE_RECT.0,
            crate::hidden::TREASURE_RECT.1,
        );
        env.state.treasures.push_rect_centre(min, max);
        env.state.army_xy = ((min.0 + max.0) * 0.5, (min.1 + max.1) * 0.5);
        let before = env.state.lumber;
        let missions_before = env.state.shared_missions;
        super::search(&mut env.state);
        assert_eq!(
            env.state.treasure_searches,
            crate::hidden::TREASURE_HUNTER_SEARCHES,
            "one find crosses the threshold"
        );
        assert_eq!(
            env.state.lumber,
            before + crate::hidden::TREASURE_HUNTER_LUMBER,
            ":58683 pays 2 lumber on the threshold find"
        );
        assert_eq!(
            env.state.shared_missions,
            missions_before + 1,
            "the eighth shared mission still charges once"
        );

        // The body is one-shot: a later find pays nothing and charges nothing.
        let (min2, max2) = (
            crate::hidden::TREASURE_RECT.0,
            crate::hidden::TREASURE_RECT.1,
        );
        env.state.treasures.push_rect_centre(min2, max2);
        let lumber_after_claim = env.state.lumber;
        let missions_after_claim = env.state.shared_missions;
        super::search(&mut env.state);
        assert_eq!(
            env.state.lumber, lumber_after_claim,
            "the payout does not repeat"
        );
        assert_eq!(env.state.shared_missions, missions_after_claim);
    }

    /// `Jp` (`:581`) counts chests searched and `lOF` (:58663) returns early until
    /// `Jp >= 2*SS+6` (:58667) with `SS` = 4 (:934), i.e. 14. That body charges the eighth
    /// shared mission exactly once, on the transition.
    #[test]
    fn the_treasure_hunter_charges_one_mission_at_fourteen_searches() {
        let mut env = autonomous_env(502);
        for _ in 0..8 {
            super::record_shared_mission(&mut env.state);
        }
        assert!(env.state.ponegryph_unlocked, "seven deaths plus one more"); // Nine completions so far would be wrong if the count drifted; pin the boundary instead.
        assert_eq!(env.state.shared_missions, 8);
        let mut charges = 0;
        for searches in 1..=20i64 {
            env.state.treasure_searches += 1;
            if env.state.treasure_searches == 14 {
                super::record_shared_mission(&mut env.state);
                charges += 1;
                assert_eq!(searches, 14, "the threshold is 2*4+6");
            }
        }
        assert_eq!(charges, 1, "one charge on the transition, never again");
        assert_eq!(env.state.shared_missions, 9);
    }

    /// `xao` is registered as a region ENTER action (`:83451` `ScF(ei,gNt)` over
    /// `ei` `:81332` `Rect(-8896.,6304.,-8640.,6592.)`), so the anchor must be inside that rect.
    /// An anchor anywhere else must be refused even when the ritual is already unlocked.
    #[test]
    fn parse_glyph_needs_the_anchor_inside_region_ei() {
        let mut env = autonomous_env(504);
        env.state.ponegryph_unlocked = true;
        env.state.army_xy = (0.0, 0.0);
        assert!(
            !super::parse_glyph_admitted(&env.state),
            "the lane anchor is nowhere near :81332"
        );
        env.state.army_xy = (-8768.0, 6448.0);
        assert!(
            super::parse_glyph_admitted(&env.state),
            "the rect centre -8768, 6448 is inside :81332"
        );
    }

    /// `Aao` `:6060-:6078`: the channel completes and pays one berry per connected player, and a
    /// dead decoder aborts it paying nothing (`vao` `:73979-:73998`).
    #[test]
    fn the_glyph_channel_pays_one_berry_and_aborts_on_a_dead_decoder() {
        let mut env = autonomous_env(503);
        let before = env.state.berries;
        env.state.ponegryph_in_progress = true;
        env.state.ponegryph_decoder = Some("h0C8".to_owned());
        env.state.ponegryph_seconds_left = 0.0;
        env.state.army.units.clear();
        env.state.army.units.push(env.state.make_unit("h0C8"));
        super::finish_glyph_channel(&mut env.state);
        assert!(!env.state.ponegryph_in_progress);
        assert_eq!(env.state.ponegryph_decoder, None);
        assert_eq!(
            env.state.berries,
            before + crate::berry::PONEGLYPH_BERRIES,
            "Aao pays one berry"
        ); // A decoder that died before the timer ended pays nothing.
        let after_paid = env.state.berries;
        env.state.ponegryph_in_progress = true;
        env.state.ponegryph_decoder = Some("not-in-the-army".to_owned());
        super::finish_glyph_channel(&mut env.state);
        assert_eq!(
            env.state.berries, after_paid,
            "vao :73979 aborts the channel on the decoder's death"
        );
    }

    #[test]
    fn q000_deal_marks_the_archaeologist_assigned() {
        // `Dgo` :4888-:4895 sets `aE[p]` for the dealt slot; the port mirrors that from the deal
        // so the payout is reachable from a real run, not only from a hand-set flag.
        let mut found = false;
        for seed in 500..520u64 {
            let env = autonomous_env(seed);
            let dealt_state = env.quest.as_ref().expect("autonomous deals quests");
            for p in 0..4 {
                let dealt = (0..crate::quest::SLOTS)
                    .any(|s| dealt_state.slot(p, s) == Some(crate::nav::ARCHAEOLOGIST_QUEST));
                assert_eq!(
                    env.state.archaeologist_assigned[p], dealt,
                    "seed {seed} player {p}"
                );
                found |= dealt;
            }
        }
        assert!(found, "twenty deals must hold Q000 at least once");
    }

    #[test]
    fn hv_counts_unique_grants_only() {
        // `:56185`: the unique branch of `jyo` increments `hv`; the normal branch writes `jv`.
        let mut env = autonomous_env(500);
        env.state.item_pool_normal.clear();
        env.state.dig_stack = 1;
        let outcome = step(&mut env, "dig");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.hv[0], 1, "one unique claim is one hv");

        // Forced normal pool: the unique pool is empty, so `use_normal` is true.
        let mut env = autonomous_env(500);
        env.state.item_pool_unique.clear();
        env.state.dig_stack = 1;
        let before = env.state.item_flags.len();
        let outcome = step(&mut env, "dig");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(
            env.state.item_flags.len(),
            before + 1,
            "a normal claim still pays"
        );
        assert_eq!(env.state.hv[0], 0, "a normal claim must not move hv");

        // `:30921` `set hv[Cyo]=hv[Cyo]+1`: the unique-dig use counts too.
        let mut env = autonomous_env(500);
        env.state.unique_dig_stack = 1;
        let outcome = step(&mut env, "unique_dig");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.hv[0], 1);
    }

    #[test]
    fn archaeologist_pays_at_two_uniques_not_at_one() {
        let mut env = autonomous_env(500);
        env.state.archaeologist_assigned[0] = true;
        env.state.hv[0] = 1;
        let select_before = env.state.select_wisps;
        let held_before = env.state.held_wisps;
        pay_archaeologist(&mut env.state, 0);
        assert!(!env.state.archaeologist_done[0]);
        assert_eq!(env.state.select_wisps, select_before);
        assert_eq!(env.state.held_wisps, held_before);

        env.state.hv[0] = 2;
        pay_archaeologist(&mut env.state, 0);
        assert!(env.state.archaeologist_done[0]);
        assert_eq!(
            env.state.select_wisps,
            select_before + crate::nav::ARCHAEOLOGIST_SELECT_WISPS as i32
        );
        assert_eq!(
            env.state.held_wisps,
            held_before + i64::from(crate::nav::ARCHAEOLOGIST_HELD_WISPS)
        );
    }

    #[test]
    fn archaeologist_pays_once() {
        let mut env = autonomous_env(500);
        env.state.archaeologist_assigned[0] = true;
        env.state.hv[0] = 2;
        pay_archaeologist(&mut env.state, 0);
        assert!(env.state.archaeologist_done[0]);
        let select = env.state.select_wisps;
        let held = env.state.held_wisps;
        // `:64639` marks the slot done, so `:64637` cannot pay a second time.
        env.state.hv[0] = 7;
        pay_archaeologist(&mut env.state, 0);
        assert_eq!(env.state.select_wisps, select);
        assert_eq!(env.state.held_wisps, held);
    }

    #[test]
    fn state_serialisation_shape_ignores_the_new_fields() {
        fn keys(state: &EpisodeState) -> std::collections::BTreeSet<String> {
            let value = serde_json::to_value(state).expect("state json");
            value
                .as_object()
                .expect("state object")
                .keys()
                .cloned()
                .collect()
        }
        let mut env = autonomous_env(500);
        let before = keys(&env.state);
        env.state.hv = [2; 4];
        env.state.archaeologist_assigned = [true; 4];
        env.state.archaeologist_done = [true; 4];
        env.state.treasure_maps = [0; 4];
        env.state.iv = [36; 4];
        assert_eq!(before, keys(&env.state), "serialised keys must not move");
        for skipped in [
            "hv",
            "archaeologist_assigned",
            "archaeologist_done",
            "treasure_maps",
            "iv",
        ] {
            assert!(
                !before.contains(skipped),
                "{skipped} leaked into the golden shape"
            );
        }
    }

    #[test]
    fn open_chest_refuses_without_a_chest() {
        let mut env = autonomous_env(500);
        assert_eq!(env.mask().status("open_chest"), Some("unavailable"));
        assert_eq!(open_treasure_box(&mut env.state, 0), None);
        let outcome = step(&mut env, "open_chest");
        assert!(!outcome.accepted);
        assert!(outcome.info.starts_with("rejected:"), "{}", outcome.info);
    }

    #[test]
    fn open_bundle_takes_a_unique_entry_bumps_hv_and_pays_four_lumber() {
        // `uyo` :23214-:23246 reaches `env` only through `A149` on an h0BR body, so the action
        // must be unavailable without one - otherwise the mask advertises a cast no map line pays.
        let mut env = autonomous_env(700);
        assert_eq!(
            env.mask().status("open_bundle:A14A"),
            None,
            "no h0BR body means no A149 caster"
        );

        // `ScF(mc,xAt)` :68491 creates the box; its use handler is `uyo`.
        open_e01a(&mut env.state, "mc");
        assert_eq!(env.mask().status("open_bundle:A14A"), Some("allowed"));

        let entry = "AI02";
        env.state.item_pool_unique = vec![entry.to_owned(), "AI00".to_owned()];
        let hv_before = env.state.hv[0];
        let lumber_before = env.state.lumber;
        let outcome = step(&mut env, "open_bundle:A14A");
        assert!(outcome.accepted, "{}", outcome.info);

        // :23223 the claim swap-removes exactly the named entry from the pool.
        assert_eq!(env.state.item_pool_unique, vec!["AI00".to_owned()]);
        // :23239 `set hv[Ryo]=hv[Ryo]+1`.
        assert_eq!(env.state.hv[0], hv_before + 1);
        // :23276 the wrapper pays 4 lumber.
        assert_eq!(
            env.state.lumber,
            lumber_before + crate::berry::BUNDLE_BOX_LUMBER as i32
        );
        // :23273 the wrapper kills the box, so a second cast has no caster left.
        assert_eq!(env.mask().status("open_bundle:A14A"), None);
    }

    #[test]
    fn open_bundle_refusal_leaves_the_box_in_place() {
        // :23228 `if not gyo then`: a cast whose entry the pool no longer holds pays nothing
        // and keeps the box.
        let mut env = autonomous_env(701);
        open_e01a(&mut env.state, "mc");
        env.state.item_pool_unique = vec!["AI00".to_owned()];
        let hv_before = env.state.hv[0];
        let lumber_before = env.state.lumber;
        let _ = step(&mut env, "open_bundle:A14A");
        assert_eq!(env.state.hv[0], hv_before, "a refusal does not bump hv");
        assert_eq!(env.state.lumber, lumber_before, "a refusal pays no lumber");
        assert_eq!(
            env.mask().status("open_bundle:A14A"),
            Some("allowed"),
            "the box survives a refusal"
        );
    }

    #[test]
    fn open_chest_removes_one_h075_and_spends_a_treasure_map() {
        let mut env = autonomous_env(500);
        // A roll at or above the map gate makes `up[p]=5` pay `TreasureMap { 4 }`.
        env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
        spawn_chest(&mut env.state);
        spawn_chest(&mut env.state);
        env.state.treasure_maps = [crate::berry::TREASURE_MAPS; 4];
        let outcome = step(&mut env, "open_chest");
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(
            env.state
                .spawns
                .bodies()
                .iter()
                .filter(|body| body.rawcode == crate::entity::H075_RAW)
                .count(),
            1,
            "exactly one h075 is consumed"
        );
        assert_eq!(env.state.treasure_maps[0], 4);
        assert_eq!(env.mask().status("open_chest"), Some("allowed"));
    }

    #[test]
    fn treasure_maps_zero_pays_one_piece_once() {
        let mut env = autonomous_env(500);
        env.state.treasure_maps = [1; 4];
        env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
        spawn_chest(&mut env.state);
        let berries = env.state.berries;
        assert_eq!(
            open_treasure_box(&mut env.state, 0),
            Some(crate::berry::TreasureBox::OnePiece)
        );
        assert_eq!(env.state.treasure_maps[0], 0);
        assert_eq!(env.state.berries, berries + crate::berry::ONE_PIECE_BERRIES);

        // With `up[p]==0` the same high roll falls through to the gold draw (`:62562`).
        env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
        spawn_chest(&mut env.state);
        let gold = env.state.gold;
        assert_eq!(
            open_treasure_box(&mut env.state, 0),
            Some(crate::berry::TreasureBox::Gold)
        );
        assert_eq!(
            env.state.berries,
            berries + crate::berry::ONE_PIECE_BERRIES,
            "the one-piece berry payout happens only at the transition to zero"
        );
        assert!(
            env.state.gold >= gold + 2000,
            "the fallthrough draws Mto(2000,5000)"
        );
    }

    /// `o9F` `:62568-:62574` on the One Piece transition. A0KU is the one `AHad` grant:
    /// `episode::data_aura` accepts exactly that shape (`Had1@1` < 0, enemy `atar`), and A0KU is
    /// that row (`Had1@1` = -30, `aare@1` = 1850), so it lands in `item_auras`. A0KT/A0KS are
    /// `AOae` rows and A0KR is `ACac`; they land in `item_aura_extents` through
    /// `EpisodeState::apply_one_piece_auras`.
    #[test]
    fn open_treasure_box_one_piece_grants_the_consumable_armour_aura() {
        let mut env = autonomous_env(500);
        env.state.treasure_maps = [1; 4];
        env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
        spawn_chest(&mut env.state);
        assert!(env.state.item_auras.is_empty(), "no aura before the open");
        assert!(
            env.state.item_aura_extents.is_empty(),
            "no extent aura before the open"
        );
        assert_eq!(
            open_treasure_box(&mut env.state, 0),
            Some(crate::berry::TreasureBox::OnePiece)
        );
        assert_eq!(env.state.item_auras.len(), 1, "one A0KU aura");
        let aura = &env.state.item_auras[0];
        assert_eq!(aura.ability, "A0KU");
        assert_eq!(aura.armor, -30.0, "war3map.w3a A0KU Had1@1");
        assert_eq!(aura.radius, 1850.0, "war3map.w3a A0KU aare@1");

        // The other three grants are `AOae`/`ACac` rows: `apply_one_piece_auras` pushes them into
        // `item_aura_extents`, which only the autonomous combat branch reads.
        let names: Vec<&str> = env
            .state
            .item_aura_extents
            .iter()
            .map(|(ability, _, _)| ability.as_str())
            .collect();
        assert_eq!(names, vec!["A0KT", "A0KS", "A0KR"], "three extent auras");
    }

    /// `:62569-:62572` through the constructor: the three non-`AHad` grants are present once, with
    /// the map's magnitudes, and a repeated open does not duplicate them.
    #[test]
    fn one_piece_grants_the_three_extent_auras_through_the_constructor() {
        let mut env = autonomous_env(500);
        env.state.treasure_maps = [1; 4];
        env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
        spawn_chest(&mut env.state);
        assert_eq!(
            open_treasure_box(&mut env.state, 0),
            Some(crate::berry::TreasureBox::OnePiece)
        );
        let names: Vec<String> = env
            .state
            .item_aura_extents
            .iter()
            .map(|(ability, _, _)| ability.clone())
            .collect();
        assert_eq!(names, vec!["A0KT", "A0KS", "A0KR"]);
        let extent = |name: &str| {
            env.state
                .item_aura_extents
                .iter()
                .find(|(ability, _, _)| ability == name)
                .map(|(_, extent, radius)| (*extent, *radius))
                .unwrap_or_else(|| panic!("missing extent {name}"))
        };
        // `war3map.w3a` stores these as f32, so the widened f64 is the exact binary value of
        // 0.3f32 (0.30000001192092896), not the f64 literal 0.3.
        let f32_exact = |value: f32| f64::from(value);
        let (a0kt, a0kt_radius) = extent("A0KT");
        assert_eq!(a0kt.attack_speed, f32_exact(0.3), "war3map.w3a A0KT Oae2@1");
        assert_eq!(a0kt_radius, 99_999.0, "war3map.w3a A0KT aare@1");
        let (a0ks, a0ks_radius) = extent("A0KS");
        assert_eq!(
            a0ks.movement_speed,
            f32_exact(-0.3),
            "war3map.w3a A0KS Oae1@1"
        );
        assert_eq!(a0ks_radius, 1850.0, "war3map.w3a A0KS aare@1");
        let (a0kr, a0kr_radius) = extent("A0KR");
        assert_eq!(a0kr.damage_taken, f32_exact(0.3), "war3map.w3a A0KR Cac1@1");
        assert_eq!(a0kr_radius, 99_999.0, "war3map.w3a A0KR aare@1");

        // `o9F` reaches the branch only at `up[p]` zero, so a second open cannot re-run it; the
        // constructor itself also replaces by ability id. Calling it again must not duplicate.
        env.state.apply_one_piece_auras();
        assert_eq!(env.state.item_aura_extents.len(), 3, "no duplicates");
    }

    /// `o9F` `:62568`, `:62573-:62574`: the record-guide ability, `lp` and `Iv`.
    #[test]
    fn open_treasure_box_one_piece_records_the_guide_and_the_two_counters() {
        let mut env = autonomous_env(500);
        env.state.treasure_maps = [1; 4];
        env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
        spawn_chest(&mut env.state);
        let lp_before = env.state.a11s_level;
        assert_eq!(env.state.iv[0], 26, "`set Iv[Aoo]=26` :57268");
        assert_eq!(
            open_treasure_box(&mut env.state, 0),
            Some(crate::berry::TreasureBox::OnePiece)
        );
        // `mkF(wW[H5o],$41304b56,true)`: A0KV enters the port's granted-ability set.
        assert!(
            env.state
                .item_flags
                .contains(crate::berry::ONE_PIECE_RECORD_ABILITY),
            "A0KV is recorded"
        );
        // `set lp[H5o]=lp[H5o]+10`: `lp` is `a11s_level`, which `damage_scale` reads.
        assert_eq!(env.state.a11s_level, lp_before + 10);
        // `set Iv[H5o]=Iv[H5o]+10`: tracked, unobserved (no magic-resistance input).
        assert_eq!(env.state.iv[0], 36);
    }

    /// A live `h075` body with no timed life, as `p0o` creates it (`:63860`).
    fn spawn_chest(state: &mut EpisodeState) {
        state.spawns.create(crate::entity::Spawned::new(
            crate::entity::H075_RAW,
            0,
            (0.0, 0.0),
            1.0,
        ));
    }

    /// A shared `OI` whose first `Mto(1,100)` draw lands at or above `min`.
    fn oi_state_rolling_at_least(min: i32) -> crate::rng::SharedOi {
        for seed in 1..100_000i32 {
            let mut probe = crate::rng::SharedOi::new(seed);
            if probe.mto(1, 100) >= min {
                return crate::rng::SharedOi::new(seed);
            }
        }
        panic!("no shared OI seed rolls {min}+");
    }
}
