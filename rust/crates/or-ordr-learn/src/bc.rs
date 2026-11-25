//! Replay-driven behaviour cloning (BC) for the linear softmax policy.
//!
//! # What this is for
//!
//! Fifteen real Nightmare(이세계) clears sit in `replays/nightmare_isekai_clears/`. A replay cannot
//! be replayed step by step here -- the map reads the engine RNG (`GetRandomInt`) and a `.w3g` does
//! not carry that seed -- but it does carry a **time-stamped order log**. This module turns that log
//! into a supervised target and trains the *same* [`LinearSoftmaxPolicy`] against it by softmax
//! cross-entropy (NLL) gradient descent. Every weight is learned from data; nothing is hand-written,
//! encoded from a designer's opinion, or shaped by a reward term.
//!
//! # Why this is a separate entry point
//!
//! `FOUNDATION 2026-11-15` pins the pure-RL contract in `tests/learning_contract.rs`: the reward is
//! the map's win/loss only, CEM starts from the zero mean, and the CLI's `train` path carries no
//! starting policy. This module does not touch any of that. It is reached only through its own
//! subcommand (`train-bc`), it starts from the zero policy like `train` does, and its supervision is
//! a replay order distribution rather than a return. The pure RL path keeps rolling out from zero and
//! taking the map's own +1/-1; a checkpoint this module writes is a normal policy JSON, so
//! `eval --policy` measures it under the unchanged contract.
//!
//! # The pipeline
//!
//! 1. **Timeline.** `replay_probe::timeline` extracts `(time_ms, player, order)` from a `.w3g`. This
//!    module takes those as [`ReplayOrder`]s, so nothing here parses a file and the learner keeps its
//!    dependency policy (no parser crate).
//! 2. **Round buckets.** The map's clock is `episode.rs::round_seconds` (35 s per round, 60 s on the
//!    boss rounds that are multiples of ten), so a command time maps to the round the clearer was
//!    playing. Each round's orders are counted and ranked, and the round's **priority sequence** (the
//!    order of first appearance) is kept beside the counts.
//! 3. **Matching.** At a simulator decision the observation gives the round exactly; the corpus gives
//!    that round's ranked orders; the round's orders are mapped to simulator action tokens
//!    ([`OrderMap`]) and the highest-ranked token that is *legal right now* is the label. A round the
//!    corpus never reached falls back to the nearest recorded round inside `bucket_window`, then to
//!    the corpus-wide bucket.
//! 4. **Update.** `dL/dw = sum_i (p_i - y_i) * phi_i` for the legal rows, so the descent step is
//!    `sum_i (y_i - p_i) * phi_i`, applied through [`LinearSoftmaxPolicy::apply_gradient`] (which
//!    refuses a non-finite result and restores the previous weights).
//! 5. **Trajectory.** The labelled action is taken when it is legal (teacher forcing, which is what
//!    makes the run's gold flow follow the clearer's), otherwise the policy's argmax is taken so the
//!    episode keeps moving. Only `advance` plays a round, so a state that repeats twice without
//!    changing forces `advance` outright -- the same failure mode `reinforce::rollout_argmax`
//!    documents. The forcing is unconditional rather than a tie-break: a learned preference for an
//!    action that leaves every tracked field untouched (`story_attack`, `move:*`, `stop:*`) would
//!    otherwise sit in round 1 for the whole decision budget, and round 1 is where no corpus order
//!    is legal yet.
//!
//! # What a BC checkpoint is not
//!
//! It is not a promotion result. A clear rate must still come from `eval` on the holdout band; BC
//! only changes where the weights start before that evaluation (and, optionally, before a REINFORCE
//! fine-tune through `train-bc-ft`).

use std::collections::BTreeMap;

use or_ordr_core::episode::round_seconds;
use serde::Serialize;

use crate::curriculum::validate_seeds;
use crate::linear::{
    compute_state_features, ActionId, LinearSoftmaxPolicy, Observation, ReplayBuildPlanSet,
};
use crate::sim::Sim;
use crate::LearnError;

/// Default neighbourhood, in rounds, searched when a round has no recorded order.
pub const DEFAULT_BUCKET_WINDOW: u32 = 3;
/// Default BC epochs over the train seeds.
pub const DEFAULT_BC_EPOCHS: usize = 4;
/// Default BC learning rate. The update is one SGD step per labelled decision, not a batch average,
/// so this is deliberately far below the REINFORCE `4.0` (`reinforce::LEARNING_RATE`).
pub const DEFAULT_BC_LEARNING_RATE: f64 = 0.05;
/// Default decision budget per episode; the map's own `max_steps` (2500) is the ceiling, not the plan.
pub const DEFAULT_BC_DECISIONS: usize = 512;
/// Highest round the map can reach; a command time past the whole clock clamps here.
pub const ROUND_CAP: u32 = 66;
/// Default probability mass reserved for `"advance"` during primary-action decisions in
/// [`RoundBucket::soft_primary_or_advance`]. Suppressed to `0.0` whenever an urgent wisp/chest
/// action (`open_wisp`, `open_evolution`, `select_wisp:*`, `open_chest`) is legal.
pub const DEFAULT_ADVANCE_RESERVE: f32 = 0.01;

fn is_urgent_open_action(token: &str) -> bool {
    matches!(token, "open_wisp" | "open_evolution" | "open_chest")
        || token.starts_with("select_wisp:")
}

fn is_instant_value_action(token: &str) -> bool {
    is_urgent_open_action(token)
        || matches!(token, "open_e017" | "open_e016" | "open_e019" | "open_e015")
        || token.starts_with("fuse:")
        || token.starts_with("mission:")
}

// ---------------------------------------------------------------------------------------------
// Timeline
// ---------------------------------------------------------------------------------------------

/// One order from a replay: when it happened, who issued it, and its rawcode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReplayOrder {
    pub time_ms: u32,
    pub player_id: u8,
    pub order: String,
}

/// One replay's orders, in command order.
///
/// Three channels ride here, and only the first is on by default:
///
/// * `orders` — the shop/research/item rawcodes the bucket has always read (10,111 on the committed
///   corpus), and the numeric unit orders under `--unit-orders`;
/// * `abilities` — the command-card presses, as the ability id that was pressed (`A05D`, `A09G`),
///   empty unless the caller fills it. §12 of `rust/notes/REPLAY_BC_20261115.md` shows why they are
///   a separate channel: a press carries no rawcode order of its own, so nothing in `OrderMap` could
///   ever name one until [`ABILITY_ORDERS`] was written.
/// * `army` — the player's own unit orders, already labelled by [`army_order_label`] (`smart:entry`,
///   `holdposition`), empty unless the caller fills it. They are a third channel for the same reason
///   the presses are a second one: the raw label (`smart`) names no action, and which action it names
///   depends on a target point the bucket does not carry (§14).
///
/// Keeping the second and third channels empty is what keeps every earlier BC number identical: the
/// buckets fold `orders`, and only a caller that fills `abilities` or `army` adds another set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplayTimeline {
    /// Where the records came from (a file name, usually).
    pub source: String,
    pub orders: Vec<ReplayOrder>,
    /// Pressed abilities, in command order: the same shape as `orders`, with the ability id in
    /// `order`. Empty by default; see [`Self::with_abilities`].
    pub abilities: Vec<ReplayOrder>,
    /// Unit orders, in command order: the same shape as `orders`, with the label
    /// [`army_order_label`] derived from the order id and its target (`smart:entry`). Empty by
    /// default; see [`Self::with_army_orders`].
    pub army: Vec<ReplayOrder>,
}

impl ReplayTimeline {
    pub fn new(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            orders: Vec::new(),
            abilities: Vec::new(),
            army: Vec::new(),
        }
    }

    /// Build a timeline from extracted `(time_ms, player_id, order)` rows.
    pub fn from_orders(source: impl Into<String>, orders: Vec<ReplayOrder>) -> Self {
        Self {
            source: source.into(),
            orders,
            abilities: Vec::new(),
            army: Vec::new(),
        }
    }

    /// Attach the command-card presses: `(time_ms, player_id, ability_id)` rows.
    ///
    /// Opt-in, because feeding them changes the corpus the buckets see. The committed 10,111-order
    /// baseline is `from_orders` alone; `--ability-orders` is the caller that fills this in.
    pub fn with_abilities(mut self, abilities: Vec<ReplayOrder>) -> Self {
        self.abilities = abilities;
        self
    }

    /// Attach the player's own unit orders: `(time_ms, player_id, label)` rows, each label produced
    /// by [`army_order_label`] from one numeric order record.
    ///
    /// Opt-in like [`Self::with_abilities`]: `--army-orders` is the caller that fills this in, and a
    /// timeline that leaves it empty is the same event set every earlier number was measured on.
    pub fn with_army_orders(mut self, army: Vec<ReplayOrder>) -> Self {
        self.army = army;
        self
    }

    /// Every channel in command order, abilities and then unit orders after the rawcodes (the order
    /// they were extracted in).
    pub fn all_orders(&self) -> impl Iterator<Item = &ReplayOrder> {
        self.orders
            .iter()
            .chain(self.abilities.iter())
            .chain(self.army.iter())
    }

    /// Highest command time, i.e. a lower bound on the file's game length.
    pub fn duration_ms(&self) -> u32 {
        self.all_orders()
            .map(|order| order.time_ms)
            .max()
            .unwrap_or(0)
    }

    /// Orders per player slot.
    pub fn player_counts(&self) -> BTreeMap<u8, usize> {
        let mut counts: BTreeMap<u8, usize> = BTreeMap::new();
        for order in self.all_orders() {
            *counts.entry(order.player_id).or_insert(0) += 1;
        }
        counts
    }

    /// The slot that issued the most orders; ties resolve to the smaller slot.
    pub fn dominant_player(&self) -> Option<u8> {
        let mut best: Option<(u8, usize)> = None;
        for (player, count) in self.player_counts() {
            match best {
                None => best = Some((player, count)),
                Some((_, best_count)) if count > best_count => best = Some((player, count)),
                Some(_) => {}
            }
        }
        best.map(|(player, _)| player)
    }

    /// This timeline restricted to one slot (`None` keeps everything).
    pub fn for_player(&self, player: Option<u8>) -> Self {
        fn keep(order: &ReplayOrder, player: Option<u8>) -> bool {
            player.is_none_or(|player| order.player_id == player)
        }
        Self {
            source: self.source.clone(),
            orders: self
                .orders
                .iter()
                .filter(|order| keep(order, player))
                .cloned()
                .collect(),
            abilities: self
                .abilities
                .iter()
                .filter(|order| keep(order, player))
                .cloned()
                .collect(),
            army: self
                .army
                .iter()
                .filter(|order| keep(order, player))
                .cloned()
                .collect(),
        }
    }
}

/// The round a command time was played in, on the map's own clock (`episode.rs::round_seconds`:
/// 35 s per round, 60 s on the boss rounds that are multiples of ten).
///
/// Round 1 starts at game time 0, which is what `EpisodeState::default` holds, so both sides of the
/// match count from the same place. A time past the whole clock clamps to [`ROUND_CAP`].
pub fn estimated_round(time_ms: u32) -> u32 {
    let target = u64::from(time_ms);
    let mut elapsed_ms = 0u64;
    for round in 1..=ROUND_CAP {
        elapsed_ms += u64::from(round_seconds(round)) * 1000;
        if target < elapsed_ms {
            return round;
        }
    }
    ROUND_CAP
}

/// How a round's orders are ordered when the bucket is asked for a preference.
///
/// The corpus counts *clicks*, and a clear's early rounds are click spam on one cheap shop row
/// (`h06F`: 3,089 orders, 10-41 per replay per round, while the map can sell about four a round), so
/// frequency ranks the spam first. These are the three honest ways to rank the same recorded orders;
/// none of them invents an order the corpus did not issue.
///
/// Measured on the committed corpus they change nothing end to end (all three label the same decisions
/// and reach the same rounds; `rust/notes/REPLAY_BC_20261115.md` §9): the label is the
/// highest-ranked order whose action is legal *right now*, so the ranking can only decide in a state
/// where two of the round's orders are legal at once, and in the rounds the clone survives the spam
/// row leads every one of the three rankings anyway. `Count` is therefore still the default; the
/// modes exist so the question can be re-tested when the simulator's shop timing changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BucketRanking {
    /// Total issues across the corpus. The original ranking: frequency, spam included.
    #[default]
    Count,
    /// Replays that issued the order in that round, at most one each: breadth, not volume.
    Replay,
    /// The order in which the round's orders first appeared: the round's priority sequence.
    Sequence,
}

impl BucketRanking {
    /// The spelling the CLI accepts, and the one reports print.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Count => "count",
            Self::Replay => "replay",
            Self::Sequence => "sequence",
        }
    }

    /// Parse the CLI spelling; unknown names are refused rather than defaulted.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "count" => Some(Self::Count),
            "replay" => Some(Self::Replay),
            "sequence" => Some(Self::Sequence),
            _ => None,
        }
    }
}

/// One round's order distribution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoundBucket {
    /// The round this bucket is for; `0` is the corpus-wide bucket.
    pub round: u32,
    pub total: usize,
    /// Distinct orders, most issued first. Ties break on the rawcode so a run is reproducible.
    pub ranked: Vec<(String, usize)>,
    /// The same orders, most *replays* that issued them first: one replay counts once per round, so
    /// a replay that clicked one row forty times does not outrank fourteen replays that bought it
    /// once. Ties break on first appearance in the round's sequence.
    pub breadth: Vec<(String, usize)>,
    /// The same orders in the order the corpus first issued them: the round's priority sequence.
    pub sequence: Vec<String>,
}

impl RoundBucket {
    pub fn is_empty(&self) -> bool {
        self.total == 0
    }

    /// The rank of one rawcode, or `None` when the bucket never issued it.
    pub fn rank_of(&self, order: &str) -> Option<usize> {
        self.ranked.iter().position(|(raw, _)| raw == order)
    }

    /// True when at least one order this bucket issued maps to a simulator action. A bucket that
    /// holds none cannot label a decision no matter what is legal.
    pub fn holds_mapped_order(&self, map: &OrderMap) -> bool {
        self.ranked
            .iter()
            .any(|(order, _count)| map.lookup(order).is_some())
    }

    /// Soft target distribution over `legal` derived from this bucket's order counts.
    ///
    /// Matches [`OrderTier::Primary`] orders first and falls back to [`OrderTier::Movement`] only
    /// when zero primary orders match any legal action. Each matching order contributes weight
    /// `(count as f64).powf(power)` split evenly across every legal action that matches its mapped
    /// pattern (so a wildcard over 20 units does not outweigh a single-slot shop buy). Returns
    /// `(legal_index, probability)` pairs sorted by index with non-zero probabilities summing to
    /// `1.0`, or `None` when nothing matches.
    pub fn soft_distribution(
        &self,
        map: &OrderMap,
        legal: &[ActionId],
        power: f64,
    ) -> Option<Vec<(usize, f32)>> {
        if legal.is_empty() || !power.is_finite() {
            return None;
        }
        let collect = |tier: OrderTier| -> Option<Vec<(usize, f32)>> {
            let mut weights = vec![0.0f64; legal.len()];
            let mut matched_any = false;
            for (order, count) in &self.ranked {
                if *count == 0 {
                    continue;
                }
                if map.tier(order).unwrap_or(OrderTier::Primary) != tier {
                    continue;
                }
                let Some(mapped) = map.lookup(order) else {
                    continue;
                };
                let matching: Vec<usize> = legal
                    .iter()
                    .enumerate()
                    .filter_map(|(index, action)| {
                        token_matches(&mapped, action.as_str()).then_some(index)
                    })
                    .collect();
                if matching.is_empty() {
                    continue;
                }
                let weight = (*count as f64).powf(power);
                if !weight.is_finite() || weight <= 0.0 {
                    continue;
                }
                let share = weight / (matching.len() as f64);
                for index in matching {
                    weights[index] += share;
                }
                matched_any = true;
            }
            if !matched_any {
                return None;
            }
            let total: f64 = weights.iter().sum();
            if !total.is_finite() || total <= 0.0 {
                return None;
            }
            let dist: Vec<(usize, f32)> = weights
                .into_iter()
                .enumerate()
                .filter_map(|(index, weight)| {
                    if weight > 0.0 {
                        let prob = (weight / total) as f32;
                        (prob > 0.0).then_some((index, prob))
                    } else {
                        None
                    }
                })
                .collect();
            (!dist.is_empty()).then_some(dist)
        };
        collect(OrderTier::Primary).or_else(|| collect(OrderTier::Movement))
    }

    /// Soft target distribution over `legal` for Replay-DAgger behaviour cloning that matches
    /// **only** [`OrderTier::Primary`] orders (never [`OrderTier::Movement`] `stop:*` / `move:*`)
    /// and reserves tail probability mass for `"advance"` only when no urgent wisp/chest action is
    /// open.
    ///
    /// * When one or more [`OrderTier::Primary`] orders in this bucket match `legal`, their
    ///   normalized weights `q_primary` (using `(count as f64).powf(power)` split evenly across
    ///   matching legal indices) are scaled by `1.0 - effective_reserve` and `"advance"` (if
    ///   present in `legal` and `effective_reserve > 0.0`) receives `effective_reserve`.
    ///   `effective_reserve` is forced to `0.0` whenever `open_wisp`, `open_evolution`,
    ///   `select_wisp:*`, or `open_chest` is in `legal`.
    /// * When zero [`OrderTier::Primary`] orders match `legal`:
    ///   - If `"open_wisp"` is in `legal`, labels `Some(vec![(open_wisp_idx, 1.0)])` directly.
    ///   - Otherwise, if any instant-value wisp/chest/item/fusion/mission action (`open_evolution`,
    ///     `open_chest`, `open_e017`, `open_e016`, `open_e019`, `open_e015`, `select_wisp:*`,
    ///     `fuse:*`, `mission:*`) is in `legal`, returns `None` (unlabelled step — never labels
    ///     `"advance"` while instant-value actions remain available).
    ///   - Otherwise (all primary and instant-value actions are exhausted), returns
    ///     `Some(vec![(advance_idx, 1.0)])` if `"advance"` is in `legal`, or `None` otherwise.
    pub fn soft_primary_or_advance(
        &self,
        map: &OrderMap,
        legal: &[ActionId],
        power: f64,
        advance_reserve: f32,
    ) -> Option<Vec<(usize, f32)>> {
        self.soft_primary_or_advance_impl(map, legal, power, advance_reserve, None)
    }

    /// Observation-aware variant of [`Self::soft_primary_or_advance`] that also skips
    /// `warehouse:store:*`, `warehouse:take:*`, `warehouse:ao_toggle` (which human replays spam for
    /// screen tidiness, but which strip common units from lane combat in the simulator),
    /// `alchemy:*` (which human replays cast selectively on unwanted rare/unique units, whereas
    /// unconditional Replay-DAgger mass teaches the policy to decompose its own army), and
    /// `research:<uid>` matches when the current army in `observation` owns zero units benefiting
    /// from `<uid>`.
    pub fn soft_primary_or_advance_obs(
        &self,
        map: &OrderMap,
        observation: &Observation,
        legal: &[ActionId],
        power: f64,
        advance_reserve: f32,
    ) -> Option<Vec<(usize, f32)>> {
        self.soft_primary_or_advance_impl(map, legal, power, advance_reserve, Some(observation))
    }

    fn soft_primary_or_advance_impl(
        &self,
        map: &OrderMap,
        legal: &[ActionId],
        power: f64,
        advance_reserve: f32,
        observation: Option<&Observation>,
    ) -> Option<Vec<(usize, f32)>> {
        if legal.is_empty() || !power.is_finite() || !advance_reserve.is_finite() {
            return None;
        }
        let has_urgent_open = legal
            .iter()
            .any(|action| is_urgent_open_action(action.as_str()));
        let reserve = if has_urgent_open {
            0.0
        } else {
            advance_reserve.clamp(0.0, 1.0)
        };
        let advance_idx = legal.iter().position(|action| action.as_str() == "advance");

        let mut weights = vec![0.0f64; legal.len()];
        let mut matched_any = false;
        for (order, count) in &self.ranked {
            if *count == 0 {
                continue;
            }
            if map.tier(order).unwrap_or(OrderTier::Primary) != OrderTier::Primary {
                continue;
            }
            let Some(mapped) = map.lookup(order) else {
                continue;
            };
            let matching: Vec<usize> = legal
                .iter()
                .enumerate()
                .filter_map(|(index, action)| {
                    let token = action.as_str();
                    if !token_matches(&mapped, token) {
                        return None;
                    }
                    if let Some(obs) = observation {
                        if token.starts_with("warehouse:store:")
                            || token.starts_with("warehouse:take:")
                            || token == "warehouse:ao_toggle"
                            || token.starts_with("alchemy:")
                            || token.starts_with("quest_swap:")
                            || token.starts_with("berry_shop:")
                        {
                            return None;
                        }
                        if let Some(uid) = token.strip_prefix("research:") {
                            if !crate::linear::research_benefits_army(uid, obs) {
                                return None;
                            }
                        }
                    }
                    Some(index)
                })
                .collect();
            if matching.is_empty() {
                continue;
            }
            let weight = (*count as f64).powf(power);
            if !weight.is_finite() || weight <= 0.0 {
                continue;
            }
            let share = weight / (matching.len() as f64);
            for index in matching {
                weights[index] += share;
            }
            matched_any = true;
        }

        let total: f64 = weights.iter().sum();
        if !matched_any || !total.is_finite() || total <= 0.0 {
            if let Some(open_wisp_idx) = legal
                .iter()
                .position(|action| action.as_str() == "open_wisp")
            {
                return Some(vec![(open_wisp_idx, 1.0)]);
            }
            if legal
                .iter()
                .any(|action| is_instant_value_action(action.as_str()))
            {
                return None;
            }
            return advance_idx.map(|idx| vec![(idx, 1.0)]);
        }

        let primary_scale = if advance_idx.is_some() && reserve > 0.0 {
            1.0 - f64::from(reserve)
        } else {
            1.0
        };
        let mut probs: Vec<f32> = weights
            .into_iter()
            .map(|weight| {
                if weight > 0.0 {
                    ((weight / total) * primary_scale) as f32
                } else {
                    0.0
                }
            })
            .collect();
        if let Some(idx) = advance_idx {
            if reserve > 0.0 {
                probs[idx] += reserve;
            }
        }
        let dist: Vec<(usize, f32)> = probs
            .into_iter()
            .enumerate()
            .filter_map(|(index, prob)| (prob > 0.0).then_some((index, prob)))
            .collect();
        (!dist.is_empty()).then_some(dist)
    }
}

/// Where a decision's bucket came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BucketSource {
    /// The round the decision was played in.
    Round,
    /// A recorded round within `bucket_window` of it.
    Neighbour,
    /// No recorded round was near enough: the corpus-wide bucket answered.
    Corpus,
}

#[derive(Debug, Clone, Default)]
struct BucketAccumulator {
    counts: BTreeMap<String, usize>,
    /// Replays that issued the order at least once, and the last replay counted for it, so one
    /// replay's repeated clicks in a round add one to the breadth no matter how many they were.
    replays: BTreeMap<String, usize>,
    last_replay: BTreeMap<String, usize>,
    sequence: Vec<String>,
    total: usize,
}

impl BucketAccumulator {
    fn add(&mut self, order: &str, replay: usize) {
        let entry = self.counts.entry(order.to_owned()).or_insert(0);
        if *entry == 0 {
            self.sequence.push(order.to_owned());
        }
        *entry += 1;
        if self.last_replay.insert(order.to_owned(), replay) != Some(replay) {
            *self.replays.entry(order.to_owned()).or_insert(0) += 1;
        }
        self.total += 1;
    }

    fn finish(&self, round: u32) -> RoundBucket {
        let mut ranked: Vec<(String, usize)> = self
            .counts
            .iter()
            .map(|(order, count)| (order.clone(), *count))
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let first_seen: BTreeMap<&str, usize> = self
            .sequence
            .iter()
            .enumerate()
            .map(|(index, order)| (order.as_str(), index))
            .collect();
        let mut breadth: Vec<(String, usize)> = self
            .replays
            .iter()
            .map(|(order, count)| (order.clone(), *count))
            .collect();
        breadth.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| {
                    first_seen
                        .get(a.0.as_str())
                        .cmp(&first_seen.get(b.0.as_str()))
                })
                .then_with(|| a.0.cmp(&b.0))
        });
        RoundBucket {
            round,
            total: self.total,
            ranked,
            breadth,
            sequence: self.sequence.clone(),
        }
    }
}

/// Which of a timeline's three channels an order came from, so the report can count each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OrderChannel {
    Rawcode,
    Ability,
    Army,
}

/// The corpus, bucketed by estimated round.
#[derive(Debug, Clone)]
pub struct TimelineBuckets {
    pub buckets: BTreeMap<u32, RoundBucket>,
    /// Every order in the corpus: the fallback when a round has none.
    pub global: RoundBucket,
    /// Timelines folded in.
    pub replays: usize,
    /// Order events used (after the player filter).
    pub orders: usize,
    /// Of those, the command-card presses (`ReplayTimeline::abilities`). Zero unless the caller
    /// filled that channel, so a default run reports the same `orders` it always did.
    pub ability_orders: usize,
    /// Of those, the player's own unit orders (`ReplayTimeline::army`). Zero unless the caller filled
    /// that channel.
    pub army_orders: usize,
    /// Events per slot before the player filter, so a report can show whose log this is.
    pub players: BTreeMap<u8, usize>,
}

impl TimelineBuckets {
    /// Fold every timeline into round buckets.
    ///
    /// `player` selects one slot; `None` uses each timeline's own dominant slot, because a replay of
    /// a team map holds every player's commands and only one of them is the clearer this simulator
    /// models (`or-ordr-core` simulates player 0's lane).
    pub fn from_timelines(timelines: &[ReplayTimeline], player: Option<u8>) -> Self {
        let mut per_round: BTreeMap<u32, BucketAccumulator> = BTreeMap::new();
        let mut global = BucketAccumulator::default();
        let mut players: BTreeMap<u8, usize> = BTreeMap::new();
        let mut orders = 0usize;
        let mut ability_orders = 0usize;
        let mut army_orders = 0usize;
        for (replay, timeline) in timelines.iter().enumerate() {
            let channel = player.or_else(|| timeline.dominant_player());
            for (order, source) in timeline
                .orders
                .iter()
                .map(|order| (order, OrderChannel::Rawcode))
                .chain(timeline.abilities.iter().map(|order| (order, OrderChannel::Ability)))
                .chain(timeline.army.iter().map(|order| (order, OrderChannel::Army)))
            {
                *players.entry(order.player_id).or_insert(0) += 1;
                if let Some(channel) = channel {
                    if order.player_id != channel {
                        continue;
                    }
                }
                per_round
                    .entry(estimated_round(order.time_ms))
                    .or_default()
                    .add(&order.order, replay);
                global.add(&order.order, replay);
                orders += 1;
                match source {
                    OrderChannel::Rawcode => {}
                    OrderChannel::Ability => ability_orders += 1,
                    OrderChannel::Army => army_orders += 1,
                }
            }
        }
        let buckets = per_round
            .into_iter()
            .map(|(round, accumulator)| (round, accumulator.finish(round)))
            .collect();
        Self {
            buckets,
            global: global.finish(0),
            replays: timelines.len(),
            orders,
            ability_orders,
            army_orders,
            players,
        }
    }

    /// The bucket for `round`, or the nearest recorded round within `window` (earlier rounds win a
    /// tie), or `None`.
    pub fn at(&self, round: u32, window: u32) -> Option<&RoundBucket> {
        if let Some(bucket) = self.buckets.get(&round) {
            return Some(bucket);
        }
        for distance in 1..=window {
            if let Some(bucket) = round
                .checked_sub(distance)
                .and_then(|candidate| self.buckets.get(&candidate))
            {
                return Some(bucket);
            }
            if let Some(bucket) = round
                .checked_add(distance)
                .and_then(|candidate| self.buckets.get(&candidate))
            {
                return Some(bucket);
            }
        }
        None
    }

    /// The bucket the trainer should use for a round: the round itself, else its neighbourhood, else
    /// the corpus-wide bucket.
    pub fn target_bucket(&self, round: u32, window: u32) -> Option<&RoundBucket> {
        self.resolve_bucket(round, window)
            .map(|(bucket, _source)| bucket)
    }

    /// [`Self::target_bucket`] with where the bucket came from, so a report can say whether a
    /// decision was labelled from its own round, from a neighbouring round, or from the corpus.
    pub fn resolve_bucket(&self, round: u32, window: u32) -> Option<(&RoundBucket, BucketSource)> {
        if let Some(bucket) = self.buckets.get(&round) {
            return Some((bucket, BucketSource::Round));
        }
        for distance in 1..=window {
            if let Some(bucket) = round
                .checked_sub(distance)
                .and_then(|candidate| self.buckets.get(&candidate))
            {
                return Some((bucket, BucketSource::Neighbour));
            }
            if let Some(bucket) = round
                .checked_add(distance)
                .and_then(|candidate| self.buckets.get(&candidate))
            {
                return Some((bucket, BucketSource::Neighbour));
            }
        }
        (!self.global.is_empty()).then_some((&self.global, BucketSource::Corpus))
    }

    /// Orders the map has an action for, with how often the corpus issued them.
    pub fn mapped_orders(&self, map: &OrderMap) -> BTreeMap<String, usize> {
        let mut mapped = BTreeMap::new();
        for (order, count) in &self.global.ranked {
            if map.lookup(order).is_some() {
                mapped.insert(order.clone(), *count);
            }
        }
        mapped
    }

    /// Orders no action covers: the list a `--order-map` extension is written from.
    pub fn unmapped_orders(&self, map: &OrderMap) -> BTreeMap<String, usize> {
        let mut unmapped = BTreeMap::new();
        for (order, count) in &self.global.ranked {
            if map.lookup(order).is_none() {
                unmapped.insert(order.clone(), *count);
            }
        }
        unmapped
    }

    /// Soft target distribution over `legal` for `round`, falling back within `window` and then to
    /// the corpus-wide bucket ([`Self::target_bucket`]).
    ///
    /// Unlike hard top-1 [`label_index`], this preserves probability mass across all legal actions
    /// that match the round's recorded orders (tempered by `power`), splitting wildcard order
    /// weights evenly across matching legal indices and keeping [`OrderTier::Primary`] strictly
    /// ahead of [`OrderTier::Movement`].
    pub fn soft_distribution(
        &self,
        round: u32,
        map: &OrderMap,
        legal: &[ActionId],
        window: u32,
        power: f64,
    ) -> Option<Vec<(usize, f32)>> {
        self.target_bucket(round, window)?
            .soft_distribution(map, legal, power)
    }

    /// Soft target distribution over `legal` for `round` that matches **only**
    /// [`OrderTier::Primary`] orders (never [`OrderTier::Movement`] `stop:*` / `move:*`), reserves
    /// `advance_reserve` probability mass for `"advance"` during primary decisions (suppressed to
    /// `0.0` whenever wisps/chests are open), and falls back to `"advance"` only when zero primary
    /// and zero instant-value wisp/chest/item/fusion/mission actions remain in `legal`.
    pub fn soft_primary_or_advance(
        &self,
        round: u32,
        map: &OrderMap,
        legal: &[ActionId],
        window: u32,
        power: f64,
        advance_reserve: f32,
    ) -> Option<Vec<(usize, f32)>> {
        self.target_bucket(round, window)?
            .soft_primary_or_advance(map, legal, power, advance_reserve)
    }

    /// Observation-aware variant of [`Self::soft_primary_or_advance`] that reads `round` from
    /// `observation`, skips `warehouse:store:*` / `warehouse:take:*` / `warehouse:ao_toggle` and
    /// `alchemy:*`, and skips `research:<uid>` orders when `observation.army` owns zero units
    /// benefiting from `<uid>`.
    pub fn soft_primary_or_advance_obs(
        &self,
        observation: &Observation,
        map: &OrderMap,
        legal: &[ActionId],
        window: u32,
        power: f64,
        advance_reserve: f32,
    ) -> Option<Vec<(usize, f32)>> {
        let round = observation.round.max(0.0) as u32;
        self.target_bucket(round, window)?
            .soft_primary_or_advance_obs(map, observation, legal, power, advance_reserve)
    }

    /// Mode-aware, trajectory-breadth-calibrated Replay-DAgger target distribution over `legal`.
    ///
    /// Resolves three projection mismatches between `.w3g` order timelines and `EpisodeEnv`:
    /// 1. **Mode compatibility**: in `mode == "off"`, skips Isekai-ticket casino navigation
    ///    branches (`navi:PPo:1`, `navi:PPo:2`) whose ticket/reroll mechanics are inactive.
    /// 2. **Corpus-wide lookup for state-contingent completions (`navi:*`, `fuse:*`, `trait:*`)**:
    ///    multiplayer clock drift scatters Round-20 `NAVI_*IDX` events across rounds 20..30, and
    ///    RNG-gated unit fusions (`ET`/`IM`/`TR`/`IF`/`YY`/`A0..`) occur in whichever round their
    ///    ingredients complete rather than a fixed round number. Querying `self.global.breadth`
    ///    labels them immediately whenever their prerequisites become legal.
    /// 3. **Empirical per-trajectory breadth (`breadth / replays`) for repeatable round orders**:
    ///    prevents a small minority of players spam-clicking `gamble_h06B` 30x in one round from
    ///    turning a `5%..15%` corpus action into a `99%` forced lumber drain over `"advance"`.
    #[allow(clippy::too_many_arguments)]
    pub fn soft_primary_or_advance_for_mode(
        &self,
        observation: &Observation,
        map: &OrderMap,
        legal: &[ActionId],
        window: u32,
        power: f64,
        advance_reserve: f32,
        mode: &str,
    ) -> Option<Vec<(usize, f32)>> {
        if legal.is_empty() || !power.is_finite() || !advance_reserve.is_finite() {
            return None;
        }
        for urgent_single in [
            "open_wisp",
            "open_chest",
            "open_evolution",
            "open_e015",
            "open_e019",
            "open_e017",
            "open_e016",
        ] {
            if let Some(idx) = legal.iter().position(|a| a.as_str() == urgent_single) {
                return Some(vec![(idx, 1.0)]);
            }
        }
        // `open_e01A:<mc|Gc|rc>` (초월 위습): `.w3g` files do not record wisp-circle walks, and
        // ALL 30 `TR` (초월) recipes require `h04S` (초월쿠마, granted only by `open_e01A:Gc`).
        // Take `open_e01A:Gc` whenever `h04S` is not yet held and `KING` (`TR`) is unblocked;
        // once `h04S` is already on the board or `KING` is capped (`vv > 0 && top_tier >= 1`),
        // take `open_e01A:rc` (`h05X` + `h060`, unlocking `ET` 영원 recipes).
        if legal.iter().any(|a| a.as_str().starts_with("open_e01A:")) {
            let have_kuma = observation.army.iter().any(|r| r == "h04S");
            let king_blocked = (observation.vv - 1.0).abs() < 1e-6
                || (observation.vv > 0.5 && observation.top_tier >= 1.0);
            let preferred = if !have_kuma && !king_blocked {
                "open_e01A:Gc"
            } else {
                "open_e01A:rc"
            };
            if let Some(idx) = legal.iter().position(|a| a.as_str() == preferred) {
                return Some(vec![(idx, 1.0)]);
            }
        }
        let has_held_open_or_choice = legal.iter().any(|action| {
            let tok = action.as_str();
            is_urgent_open_action(tok)
                || tok.starts_with("open_e01A")
                || matches!(tok, "open_e015" | "open_e016" | "open_e017" | "open_e019")
        });
        let reserve = if has_held_open_or_choice {
            0.0
        } else {
            advance_reserve.clamp(0.0, 1.0)
        };
        let advance_idx = legal.iter().position(|action| action.as_str() == "advance");
        let is_off_mode = mode.eq_ignore_ascii_case("off");

        let normalize_with_reserve = |weights: Vec<f64>, adv_prob: f32| -> Option<Vec<(usize, f32)>> {
            let total: f64 = weights.iter().sum();
            if !total.is_finite() || total <= 0.0 {
                return None;
            }
            let eff_adv = if advance_idx.is_some() {
                adv_prob.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let primary_scale = (1.0 - f64::from(eff_adv)).max(0.0);
            let mut probs: Vec<f32> = weights
                .into_iter()
                .map(|w| {
                    if w > 0.0 {
                        ((w / total) * primary_scale) as f32
                    } else {
                        0.0
                    }
                })
                .collect();
            if let Some(idx) = advance_idx {
                if eff_adv > 0.0 {
                    probs[idx] += eff_adv;
                }
            }
            let dist: Vec<(usize, f32)> = probs
                .into_iter()
                .enumerate()
                .filter_map(|(i, p)| (p > 0.0).then_some((i, p)))
                .collect();
            (!dist.is_empty()).then_some(dist)
        };

        // 1. Round-20+ navigation choice from corpus-wide breadth (mode-filtered: in `mode == "off"`
        // exclude `PPo:1`/`PPo:2` isekai-only branches AND `gPo:1..3` `vv > 0` single-carry caps so
        // `UPo:1` 일석이조 / `UPo:2` 긴급소집 / `PPo:3` 환전소 keep unlimited `TR`/`IM`/`IF`/`ET` open).
        if legal.iter().any(|a| a.as_str().starts_with("navi:")) {
            let mut weights = vec![0.0f64; legal.len()];
            let mut matched = false;
            for (order, breadth) in &self.global.breadth {
                if *breadth == 0 {
                    continue;
                }
                let Some(mapped) = map.lookup(order) else {
                    continue;
                };
                if !mapped.starts_with("navi:") {
                    continue;
                }
                if is_off_mode
                    && matches!(
                        mapped.as_str(),
                        "navi:PPo:1" | "navi:PPo:2" | "navi:PPo:3" | "navi:gPo:1"
                    )
                {
                    continue;
                }
                let matching: Vec<usize> = legal
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| {
                        let tok = a.as_str();
                        if is_off_mode
                            && matches!(
                                tok,
                                "navi:PPo:1" | "navi:PPo:2" | "navi:PPo:3" | "navi:gPo:1"
                            )
                        {
                            return None;
                        }
                        token_matches(&mapped, tok).then_some(i)
                    })
                    .collect();
                if matching.is_empty() {
                    continue;
                }
                let w = (*breadth as f64).powf(power);
                if w.is_finite() && w > 0.0 {
                    let share = w / (matching.len() as f64);
                    for i in matching {
                        weights[i] += share;
                    }
                    matched = true;
                }
            }
            if matched {
                if let Some(dist) = normalize_with_reserve(weights, 0.0) {
                    return Some(dist);
                }
            }
        }

        // 2. Corpus-attested endgame gated culminations (`ET`/`IM`/`TR`/`IF`), then map-native
        // `Kdt(12)` carry traits (`trait:<spell>@<uid>` on Legendary/`YY`/`IF`/`TR`/`IM`/`ET`
        // units), then single unified `fuse:*` pass softly boosted on tree-completing/advancing
        // slots (`1047`, `1074`, `1076`) and softly discounted only when stealing from a >65%
        // complete high-tier recipe (`1075`) while blocking x3+ low-tier duplicate hoarding.
        let state_feats_lazy = std::cell::OnceCell::new();
        let get_state_feats = || state_feats_lazy.get_or_init(|| compute_state_features(observation));
        for pass in [0u8, 1, 2] {
            if pass == 1 {
                let mut trait_weights = vec![0.0f64; legal.len()];
                let mut any_carry_trait = false;
                for (i, a) in legal.iter().enumerate() {
                    let tok = a.as_str();
                    let Some(rest) = tok.strip_prefix("trait:") else {
                        continue;
                    };
                    let Some((_spell, uid)) = rest.split_once('@') else {
                        continue;
                    };
                    let (max_dmg, depth) = match observation.unit(uid) {
                        Some(unit) => (
                            crate::linear::shown_damage(&unit.raw, observation).1,
                            crate::linear::unit_depth(&unit.raw),
                        ),
                        None => (0.0, 4.0),
                    };
                    let w = (1.0 + 0.5 * depth + max_dmg / 50_000.0).powi(2);
                    if w.is_finite() && w > 0.0 {
                        trait_weights[i] = w;
                        any_carry_trait = true;
                    }
                }
                if any_carry_trait {
                    if let Some(dist) = normalize_with_reserve(trait_weights, 0.0) {
                        return Some(dist);
                    }
                }
                continue;
            }

            let mut weights = vec![0.0f64; legal.len()];
            let mut matched = false;
            for (order, breadth) in &self.global.breadth {
                if *breadth == 0 {
                    continue;
                }
                let Some(mapped) = map.lookup(order) else {
                    continue;
                };
                if !mapped.starts_with("fuse:") {
                    continue;
                }
                let is_top_gated = mapped
                    .strip_prefix("fuse:")
                    .is_some_and(|r| {
                        r.starts_with("ET")
                            || r.starts_with("IM")
                            || r.starts_with("TR")
                            || r.starts_with("IF")
                    });
                let family_ok = match pass {
                    0 => is_top_gated,
                    _ => !is_top_gated,
                };
                if !family_ok {
                    continue;
                }
                let matching: Vec<(usize, f64)> = legal
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| {
                        let tok = a.as_str();
                        if !token_matches(&mapped, tok) {
                            return None;
                        }
                        if pass == 0 {
                            return Some((i, 1.0));
                        }
                        let sf = get_state_feats();
                        if crate::linear::fuse_creates_excess_low_duplicate(sf, observation, tok) {
                            return None;
                        }
                        let fv = crate::linear::feature_vector_with_state_str(sf, observation, tok);
                        let feeds_high = fv[1047];
                        let advances = fv[1074];
                        let steals = fv[1075];
                        let completes_high = fv[1076];
                        let shred = fv[1079];
                        let tree_boost = 1.0
                            + 3.0 * completes_high
                            + 1.5 * advances
                            + 0.8 * feeds_high
                            + 0.5 * shred;
                        let steal_discount = if steals > 0.70 && completes_high <= 1e-6 {
                            (1.0 - 0.65 * steals).max(0.30)
                        } else {
                            1.0
                        };
                        Some((i, tree_boost * steal_discount))
                    })
                    .collect();
                if matching.is_empty() {
                    continue;
                }
                let w_base = (*breadth as f64).powf(power);
                if w_base.is_finite() && w_base > 0.0 {
                    let share = w_base / (matching.len() as f64);
                    for (i, mult) in matching {
                        weights[i] += share * mult;
                    }
                    matched = true;
                }
            }
            if matched {
                let pass_reserve = if pass == 0 { 0.0 } else { reserve };
                if let Some(dist) = normalize_with_reserve(weights, pass_reserve) {
                    return Some(dist);
                }
            }
        }

        // 2.5. Markov `select_wisp:<raw>` supervision directly over the policy's own pinned feature
        // slots (`1043` `held_frac`, `1045` `completes_recipe`, `1046` `high_recipe_gain`, `1073`
        // `tree:select_wisp_demand`) so `PolicyValueNet` learns dynamic recipe-completing wisp picks
        // instead of collapsing onto 1-2 static common raws.
        if legal.iter().any(|a| a.as_str().starts_with("select_wisp:")) {
            let state_feats = compute_state_features(observation);
            let mut weights = vec![0.0f64; legal.len()];
            let mut any_sw = false;
            for (i, a) in legal.iter().enumerate() {
                let tok = a.as_str();
                if !tok.starts_with("select_wisp:") {
                    continue;
                }
                let fv = crate::linear::feature_vector_with_state_str(&state_feats, observation, tok);
                let held_frac = fv[1043];
                let completes = fv[1045];
                let high_gain = fv[1046];
                let demand = fv[1073];
                let scarcity = (2.0 - held_frac).max(0.0);
                let score = 4.5 * completes + 3.5 * demand + 2.0 * high_gain + 0.8 * scarcity;
                let w = (0.05 + score).powi(4);
                if w.is_finite() && w > 0.0 {
                    weights[i] = w;
                    any_sw = true;
                }
            }
            if any_sw {
                if let Some(dist) = normalize_with_reserve(weights, 0.0) {
                    return Some(dist);
                }
            }
        }

        // 2.8. When `observation.army` already holds 100% of the unit ingredients of a lumber- or
        // gold-costing recipe (`3`-wood Legendary `A0..`, `IF..`, `5`-wood Restricted `A02O`/`A0S0`,
        // `10`-wood `A0K4`, `TR..`/`IM..`/`ET..`), buy lumber immediately if affordable (`buy_wood`)
        // or conserve lumber/gold across repeatable shop/research actions for 1-2 rounds so the
        // completed Legendary/Restricted/Random recipe can actually fuse instead of having its wood
        // drained every round by 1-wood gambles/upgrades.
        let ready_deficit = crate::linear::unit_ready_resource_deficit(observation);
        let hold_wood_for_ready = ready_deficit.is_some_and(|(w, _)| observation.wood + 1e-6 < w);
        let hold_gold_for_ready = ready_deficit.is_some_and(|(_, g)| observation.gold + 1e-6 < g);
        if hold_wood_for_ready && !hold_gold_for_ready {
            if let Some(bw_idx) = legal.iter().position(|a| a.as_str() == "buy_wood") {
                let (_, g_need) = ready_deficit.unwrap_or((0.0, 0.0));
                if observation.gold - 10_000.0 + 1e-6 >= g_need {
                    return Some(vec![(bw_idx, 1.0)]);
                }
            }
        }

        // 3. Per-round repeatable primary actions (`buy_*`, `gamble_*`, `research:*`, `search`,
        // etc.) weighted by trajectory breadth, with `"advance"` receiving the empirical fraction
        // of corpus trajectories `1 - sum_matched_breadth / replays` that took none of them.
        let round = observation.round.max(0.0) as u32;
        let bucket = self.target_bucket(round, window)?;
        let mut weights = vec![0.0f64; legal.len()];
        let mut matched_any = false;
        let mut matched_breadth_sum = 0usize;
        for (order, breadth) in &bucket.breadth {
            if *breadth == 0 {
                continue;
            }
            if map.tier(order).unwrap_or(OrderTier::Primary) != OrderTier::Primary {
                continue;
            }
            let Some(mapped) = map.lookup(order) else {
                continue;
            } ;
            if mapped.starts_with("navi:")
                || mapped.starts_with("fuse:")
                || mapped.starts_with("trait:")
            {
                continue;
            }
            let matching: Vec<usize> = legal
                .iter()
                .enumerate()
                .filter_map(|(index, action)| {
                    let token = action.as_str();
                    if !token_matches(&mapped, token) {
                        return None;
                    }
                    if token.starts_with("warehouse:store:")
                        || token.starts_with("warehouse:take:")
                        || token == "warehouse:ao_toggle"
                        || token.starts_with("alchemy:")
                        || token.starts_with("quest_swap:")
                        || token.starts_with("berry_shop:")
                    {
                        return None;
                    }
                    if hold_wood_for_ready || hold_gold_for_ready {
                        let (g_cost, w_cost) = crate::linear::action_cost(token, observation);
                        if (hold_wood_for_ready && w_cost > 0.0)
                            || (hold_gold_for_ready && g_cost > 0.0)
                        {
                            return None;
                        }
                    }
                    if let Some(uid) = token.strip_prefix("research:") {
                        if !crate::linear::research_benefits_army(uid, observation) {
                            return None;
                        }
                    }
                    Some(index)
                })
                .collect();
            if matching.is_empty() {
                continue;
            }
            let weight = (*breadth as f64).powf(power);
            if !weight.is_finite() || weight <= 0.0 {
                continue;
            }
            let share = weight / (matching.len() as f64);
            for index in matching {
                weights[index] += share;
            }
            matched_breadth_sum += *breadth;
            matched_any = true;
        }

        if !matched_any {
            if legal.iter().any(|action| {
                let tok = action.as_str();
                is_instant_value_action(tok) || tok.starts_with("open_e01A")
            }) {
                return None;
            }
            return advance_idx.map(|idx| vec![(idx, 1.0)]);
        }

        let corpus_n = (self.replays.max(1)) as f64;
        let active_frac = (matched_breadth_sum as f64 / corpus_n).clamp(0.0, 1.0);
        let empirical_adv = if has_held_open_or_choice {
            0.0
        } else {
            ((1.0 - active_frac) as f32).max(reserve)
        };
        normalize_with_reserve(weights, empirical_adv)
    }

    /// Build coherent per-trajectory `.w3g` build plans from `timelines`.
    pub fn build_coherent_plans(
        timelines: &[ReplayTimeline],
        map: &OrderMap,
        player: Option<u8>,
    ) -> ReplayBuildPlanSet {
        let mut sequences = Vec::with_capacity(timelines.len());
        for timeline in timelines {
            let channel = player.or_else(|| timeline.dominant_player());
            let mut timed_fuses: Vec<(u32, String)> = timeline
                .all_orders()
                .filter_map(|order| {
                    if let Some(ch) = channel {
                        if order.player_id != ch {
                            return None;
                        }
                    }
                    let mapped = map.lookup(&order.order)?;
                    let ab = mapped.strip_prefix("fuse:")?.to_owned();
                    Some((order.time_ms, ab))
                })
                .collect();
            timed_fuses.sort_by_key(|(t, _)| *t);
            if !timed_fuses.is_empty() {
                sequences.push(timed_fuses.into_iter().map(|(_, ab)| ab).collect());
            }
        }
        ReplayBuildPlanSet::from_fusion_sequences(&sequences)
    }

    /// Merge empirical fusion recipe breadths (`ability -> clear_count`) extracted from human
    /// `unit-count-0` clear rosters into `self.global.breadth` so `soft_coherent_for_mode` and
    /// `soft_primary_or_advance_for_mode` cover all `ET`/`IM`/`TR`/`IF`/`YY` and support recipes.
    pub fn augment_fusion_breadth(&mut self, recipe_breadth: &BTreeMap<String, usize>) {
        let mut by_order: BTreeMap<String, usize> = self.global.breadth.iter().cloned().collect();
        for (ab, &cnt) in recipe_breadth {
            if cnt == 0 {
                continue;
            }
            let entry = by_order.entry(ab.clone()).or_insert(0);
            *entry = (*entry).saturating_add(cnt);
            if !self.global.sequence.iter().any(|s| s == ab) {
                self.global.sequence.push(ab.clone());
            }
        }
        let mut merged: Vec<(String, usize)> = by_order.into_iter().collect();
        merged.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        self.global.breadth = merged;
    }

    /// Coherent per-trajectory Replay-DAgger target distribution over `legal` that aligns every
    /// `fuse:*`, `open_e01A:*`, `select_wisp:*`, and lumber-reserve decision with the single
    /// `.w3g` clearer plan in `plans` best matching `observation.army` (falling back to
    /// [`Self::soft_primary_or_advance_for_mode`] when `plans` is empty).
    #[allow(clippy::too_many_arguments)]
    pub fn soft_coherent_for_mode(
        &self,
        plans: &ReplayBuildPlanSet,
        observation: &Observation,
        map: &OrderMap,
        legal: &[ActionId],
        window: u32,
        power: f64,
        advance_reserve: f32,
        mode: &str,
    ) -> Option<Vec<(usize, f32)>> {
        if plans.is_empty() {
            return self.soft_primary_or_advance_for_mode(
                observation,
                map,
                legal,
                window,
                power,
                advance_reserve,
                mode,
            );
        }
        if legal.is_empty() || !power.is_finite() || !advance_reserve.is_finite() {
            return None;
        }
        // Pop deterministic single-button free wisps/chests BEFORE spending `select_wisp:*`.
        for urgent_single in [
            "open_wisp",
            "open_chest",
            "open_evolution",
            "open_e019",
            "open_e017",
            "open_e016",
            "open_e015",
        ] {
            if let Some(idx) = legal.iter().position(|a| a.as_str() == urgent_single) {
                return Some(vec![(idx, 1.0)]);
            }
        }

        let has_held_open_or_choice = legal.iter().any(|action| {
            let tok = action.as_str();
            is_urgent_open_action(tok) || tok.starts_with("open_e01A")
        });
        let reserve = if has_held_open_or_choice {
            0.0
        } else {
            advance_reserve.clamp(0.0, 1.0)
        };
        let advance_idx = legal.iter().position(|action| action.as_str() == "advance");
        let is_off_mode = mode.eq_ignore_ascii_case("off");

        let normalize_with_reserve =
            |weights: Vec<f64>, adv_prob: f32| -> Option<Vec<(usize, f32)>> {
                let total: f64 = weights.iter().sum();
                if !total.is_finite() || total <= 0.0 {
                    return None;
                }
                let eff_adv = if advance_idx.is_some() {
                    adv_prob.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let primary_scale = (1.0 - f64::from(eff_adv)).max(0.0);
                let mut probs: Vec<f32> = weights
                    .into_iter()
                    .map(|w| {
                        if w > 0.0 {
                            ((w / total) * primary_scale) as f32
                        } else {
                            0.0
                        }
                    })
                    .collect();
                if let Some(idx) = advance_idx {
                    if eff_adv > 0.0 {
                        probs[idx] += eff_adv;
                    }
                }
                let dist: Vec<(usize, f32)> = probs
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, p)| (p > 0.0).then_some((i, p)))
                    .collect();
                (!dist.is_empty()).then_some(dist)
            };

        // 1. Round-20+ navigation choice from corpus-wide breadth (mode-filtered).
        if legal.iter().any(|a| a.as_str().starts_with("navi:")) {
            let mut weights = vec![0.0f64; legal.len()];
            let mut matched = false;
            for (order, breadth) in &self.global.breadth {
                if *breadth == 0 {
                    continue;
                }
                let Some(mapped) = map.lookup(order) else {
                    continue;
                };
                if !mapped.starts_with("navi:") {
                    continue;
                }
                if is_off_mode && matches!(mapped.as_str(), "navi:PPo:1" | "navi:PPo:2") {
                    continue;
                }
                let matching: Vec<usize> = legal
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| {
                        let tok = a.as_str();
                        if is_off_mode && matches!(tok, "navi:PPo:1" | "navi:PPo:2") {
                            return None;
                        }
                        token_matches(&mapped, tok).then_some(i)
                    })
                    .collect();
                if matching.is_empty() {
                    continue;
                }
                let w = (*breadth as f64).powf(power);
                if w.is_finite() && w > 0.0 {
                    let share = w / (matching.len() as f64);
                    for i in matching {
                        weights[i] += share;
                    }
                    matched = true;
                }
            }
            if matched {
                if let Some(dist) = normalize_with_reserve(weights, 0.0) {
                    return Some(dist);
                }
            }
        }

        // 2. Coherent per-trajectory `fuse:*`, `open_e01A:*`, and `select_wisp:*` supervision.
        let mut needed_wood = 0.0f64;
        if let Some(coh) = plans.evaluate(observation, legal, power, |ability| {
            self.global
                .breadth
                .iter()
                .find_map(|(ord, br)| {
                    (ord == ability
                        || map
                            .lookup(ord)
                            .and_then(|m| m.strip_prefix("fuse:").map(|s| s == ability))
                            .unwrap_or(false))
                    .then_some(*br)
                })
                .unwrap_or(0)
        }) {
            needed_wood = coh.reserve_wood;
            if let Some((weights, zero_adv)) = coh.action_weights {
                let adv_p = if zero_adv { 0.0 } else { reserve };
                if let Some(dist) = normalize_with_reserve(weights, adv_p) {
                    return Some(dist);
                }
            }
        }

        // 3. Corpus-attested `trait:*` actions from `self.global.breadth`.
        if legal.iter().any(|a| a.as_str().starts_with("trait:")) {
            let mut weights = vec![0.0f64; legal.len()];
            let mut matched = false;
            for (order, breadth) in &self.global.breadth {
                if *breadth == 0 {
                    continue;
                }
                let Some(mapped) = map.lookup(order) else {
                    continue;
                };
                if !mapped.starts_with("trait:") {
                    continue;
                }
                let matching: Vec<usize> = legal
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| token_matches(&mapped, a.as_str()).then_some(i))
                    .collect();
                if !matching.is_empty() {
                    let w = (*breadth as f64).powf(power);
                    if w.is_finite() && w > 0.0 {
                        let share = w / (matching.len() as f64);
                        for i in matching {
                            weights[i] += share;
                        }
                        matched = true;
                    }
                }
            }
            if matched {
                if let Some(dist) = normalize_with_reserve(weights, reserve) {
                    return Some(dist);
                }
            }
        }

        // 4. Per-round repeatable primary actions (`buy_*`, `gamble_*`, `research:*`, `search`,
        // etc.), conserving lumber while `observation.wood < needed_wood` for the active `.w3g`
        // plan's uncompleted `IF`/`IM`/`ET` recipe.
        let hold_lumber = needed_wood > 0.0 && observation.wood + 1e-6 < needed_wood;
        let round = observation.round.max(0.0) as u32;
        let bucket = self.target_bucket(round, window)?;
        let mut weights = vec![0.0f64; legal.len()];
        let mut matched_any = false;
        let mut matched_breadth_sum = 0usize;
        for (order, breadth) in &bucket.breadth {
            if *breadth == 0 {
                continue;
            }
            if map.tier(order).unwrap_or(OrderTier::Primary) != OrderTier::Primary {
                continue;
            }
            let Some(mapped) = map.lookup(order) else {
                continue;
            };
            if mapped.starts_with("navi:")
                || mapped.starts_with("fuse:")
                || mapped.starts_with("trait:")
            {
                continue;
            }
            let matching: Vec<usize> = legal
                .iter()
                .enumerate()
                .filter_map(|(index, action)| {
                    let token = action.as_str();
                    if !token_matches(&mapped, token) {
                        return None;
                    }
                    if token.starts_with("warehouse:store:")
                        || token.starts_with("warehouse:take:")
                        || token == "warehouse:ao_toggle"
                        || token.starts_with("alchemy:")
                        || token.starts_with("quest_swap:")
                        || token.starts_with("berry_shop:")
                    {
                        return None;
                    }
                    if hold_lumber
                        && matches!(
                            token,
                            "gamble"
                                | "gamble_h06B"
                                | "gamble_h069"
                                | "gamble_h06C"
                                | "gamble_h06D"
                        )
                    {
                        return None;
                    }
                    if let Some(uid) = token.strip_prefix("research:") {
                        if !crate::linear::research_benefits_army(uid, observation) {
                            return None;
                        }
                    }
                    Some(index)
                })
                .collect();
            if matching.is_empty() {
                continue;
            }
            let weight = (*breadth as f64).powf(power);
            if !weight.is_finite() || weight <= 0.0 {
                continue;
            }
            let share = weight / (matching.len() as f64);
            for index in matching {
                weights[index] += share;
            }
            matched_breadth_sum += *breadth;
            matched_any = true;
        }

        if !matched_any {
            if legal.iter().any(|action| {
                let tok = action.as_str();
                tok.starts_with("select_wisp:") || tok.starts_with("open_e01A") || tok.starts_with("mission:")
            }) {
                return None;
            }
            return advance_idx.map(|idx| vec![(idx, 1.0)]);
        }

        let corpus_n = (self.replays.max(1)) as f64;
        let active_frac = (matched_breadth_sum as f64 / corpus_n).clamp(0.0, 1.0);
        let empirical_adv = if has_held_open_or_choice {
            0.0
        } else {
            ((1.0 - active_frac) as f32).max(reserve)
        };
        normalize_with_reserve(weights, empirical_adv)
    }

    /// Summary of how many distinct orders and total events in this corpus map under `map`, broken
    /// out by total mapped/unmapped plus fusion and trait coverage.
    pub fn matched_order_stats(&self, map: &OrderMap) -> MatchedOrderStats {
        let mut stats = MatchedOrderStats::default();
        for (order, count) in &self.global.ranked {
            match map.lookup(order) {
                Some(mapped) => {
                    stats.mapped_distinct += 1;
                    stats.mapped_events += *count;
                    if let Some(recipe) = mapped.strip_prefix("fuse:") {
                        stats.fusion_distinct += 1;
                        stats.fusion_events += *count;
                        if recipe.starts_with("TR") {
                            stats.tr_distinct += 1;
                            stats.tr_events += *count;
                        } else if recipe.starts_with("IM") {
                            stats.im_distinct += 1;
                            stats.im_events += *count;
                        } else if recipe.starts_with("ET") {
                            stats.et_distinct += 1;
                            stats.et_events += *count;
                        } else if recipe.starts_with("IF") {
                            stats.if_distinct += 1;
                            stats.if_events += *count;
                        } else if recipe.starts_with("YY") {
                            stats.yy_distinct += 1;
                            stats.yy_events += *count;
                        }
                    } else if mapped.starts_with("trait:") {
                        stats.trait_distinct += 1;
                        stats.trait_events += *count;
                    } else if mapped.starts_with("navi:") {
                        stats.navi_distinct += 1;
                        stats.navi_events += *count;
                    }
                }
                None => {
                    stats.unmapped_distinct += 1;
                    stats.unmapped_events += *count;
                }
            }
        }
        stats
    }
}

/// Coverage breakdown of a [`TimelineBuckets`] corpus under a given [`OrderMap`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MatchedOrderStats {
    pub mapped_distinct: usize,
    pub mapped_events: usize,
    pub unmapped_distinct: usize,
    pub unmapped_events: usize,
    pub fusion_distinct: usize,
    pub fusion_events: usize,
    pub tr_distinct: usize,
    pub tr_events: usize,
    pub im_distinct: usize,
    pub im_events: usize,
    pub et_distinct: usize,
    pub et_events: usize,
    pub if_distinct: usize,
    pub if_events: usize,
    pub yy_distinct: usize,
    pub yy_events: usize,
    pub trait_distinct: usize,
    pub trait_events: usize,
    pub navi_distinct: usize,
    pub navi_events: usize,
}

// ---------------------------------------------------------------------------------------------
// Order -> action mapping
// ---------------------------------------------------------------------------------------------

/// Maps a replay order rawcode to a simulator action token.
///
/// The table is the shop the map itself gates (`or-ordr-core/src/env/mask.rs::build_mask_with`): the
/// cheap gamble item `h06F` is `buy_h06f`, the four gamble tiers are `gamble_h06B`/`h06C`/`h06D`/
/// `h069`, the high shop is `buy_h0az`, the ticket `h0AW` is `buy_h0aw`, the trait purchase is
/// `buy_h0al`, and any research id `R###` is `research:R###`.
///
/// This is deliberately **not** `replay_prior::action_for_order`: that table is pinned by its own
/// tests and maps `h06B` to `buy_h0aw`, which is not the action that buys `h06B`. A caller may extend
/// or override any entry (`--order-map`), which is how an unmapped rawcode a first run reports gets
/// covered without a rebuild.
///
/// # The 미션 shop
///
/// `H0AO`, `H0AP`, `H0AQ`, `H0AR`, `H0AS`, `H0AT` and `H0AU` are the seven 단발 mission tickets the
/// 미션 shop `h07A` sells, and each maps to `mission:<ticket>`, the action family
/// `or-ordr-core::mission` implements:
///
/// * `war3map.w3u` `h07A` carries `useu` (units sold) `H0AS,H0AU,H0AP,H0AR,H0AT,H0AO,H0AQ` -- exactly
///   these seven -- and `war3map.wts` names them 미션 - 바제스 처치 (`H0AO`), 거프 저지 (`H0AP`),
///   폭군 와포루 처치 (`H0AQ`), 피카 처치 (`H0AR`), 그림자를 흡수한 모리아 처치 (`H0AS`), 클리크
///   제압 (`H0AT`) and 깅 제압 (`H0AU`).
/// * Each is registered as a sold unit: the seven `call Kdt(13,...)` rows at :83354-:83360 bind
///   `H0AU`/`H0AT`/`H0AQ`/`H0AP`/`H0AO`/`H0AS`/`H0AR` in that order (`$4830414f` = `H0AO` is the
///   fifth, :83358), and the handler (e.g. `pNt=function jZo` :80637, body :55781-:55788) hides and
///   kills the ticket and calls `YZo`.
/// * `YZo` :8561-:8614 is the mission body: it creates the target unit for `Player(6)` at the centre
///   of the buyer's lane rect (`cJ[mZo]`), arms a 60 s deadline (`TimerStart(Gg[uZo],60.,false,ql)`)
///   and a 0.5 s ticker (`TimerStart(mg[uZo],.5,true,fl)`), and the reward conditions pay from the
///   `Kdt(15,...)` rows (:83347-:83353).
/// * `ugol` on all seven is 0, `usma` is 1 and `usrg` is 3600, so a ticket is free, one-shot, and
///   replenishes an hour of game time later -- the shop's own "이 미션은 한번만 수행할 수 있습니다".
///
/// A purchase is therefore a real, free, one-shot *mission* command -- spawn a boss into your own
/// lane, kill it inside 60 s for gold, lumber, wisps, trait points or a dig stack -- and
/// `or-ordr-core::mission` models it end to end: the spawn, the deadline, the 0.5 s payout poll and
/// the five researches that decide when the shop offers it. These rows are why a BC run over the
/// committed corpus no longer reports them as `unmapped_orders` (they were 216 of its 10,111 orders,
/// 2.1%).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderMap {
    entries: BTreeMap<String, (String, OrderTier)>,
}

/// The default table, taken from the shops `build_mask_with` gates and the handlers behind them.
pub const SIMULATOR_ORDERS: [(&str, &str); 19] = [
    ("h06F", "buy_h06f"),
    ("h06B", "gamble_h06B"),
    ("h06C", "gamble_h06C"),
    ("h06D", "gamble_h06D"),
    ("h069", "gamble_h069"),
    ("H0AZ", "buy_h0az"),
    ("H0AX", "buy_h0ax"),
    ("H0AW", "buy_h0aw"),
    ("h06G", "buy_h0aw"),
    ("H0AL", "buy_h0al"),
    // `env.rs` `ActionKind::BuyWood`: w3u h0AK ugol=10000, one lumber per purchase.
    ("h0AK", "buy_wood"),
    // `env.rs::buy_rare`: w3u H0B0 ugol=5000, the rare-shop unit.
    ("H0B0", "buy_rare"),
    // The 미션 shop `h07A`'s seven `useu` rows; see the type's doc comment.
    ("H0AO", "mission:H0AO"),
    ("H0AP", "mission:H0AP"),
    ("H0AQ", "mission:H0AQ"),
    ("H0AR", "mission:H0AR"),
    ("H0AS", "mission:H0AS"),
    ("H0AT", "mission:H0AT"),
    ("H0AU", "mission:H0AU"),
];

/// The ability buttons whose cast the simulator already implements, as `(ability id, action)`.
///
/// §12.4 of `rust/notes/REPLAY_BC_20261115.md` counted 18,763 command-card presses over 231 ability
/// ids and found **2,813** of them (15.0 %) name one of five action families this port models. This
/// is that table, and every row is read from the handler `Kdt(12, ...)` binds the id to in
/// `war3map-recovered.j`, not from the ability's name:
///
/// | ability | presses | handler | the body that decides the row | token |
/// |---|---|---|---|---|
/// | `A05D` | 1,547 | `Sxt`→`eqo` | `bqt(p, GetSpellTargetLoc(), …, "보물찾기", true)` (:50985-:50992) → `xjF` (:22702), the treasure chest the port's `search` implements | `search` |
/// | `A09G` | 682 | `cWt`→`G5o` | `ShowUnit`+`KillUnit` the sold unit, `Wo[p]+1` (:13251-:13270): the common sale | `recycle:` |
/// | `A0BA` | 196 | `LWt`→`V5o` | 판매::특별 — the same body, one random wisp (:31016-:31024) | `sell:special:` |
/// | `A0B8` | 95 | `PWt`→`s9F` | 판매::안흔함 — one random wisp plus a lumber roll (:69309-:69321) | `sell:uncommon:` |
/// | `AG01` | 120 | `Xxt`→`jyo` | `Ov[p]-1` stack, `Mto(1,100)<=90` normal/unique draw, `jv`/`hv` counters (:56151-:56185) | `dig` |
/// | `A0KQ` | 103 | `gWt`→`o9F` | the `h075` bounty chest, the only `A0KQ` carrier (:62547-:62595) | `open_chest` |
/// | `A082` | 70 | `Oxt`→`dwt` | one `PLAYER_STATE_RESOURCE_FOOD_USED` → one 선택위습 (:49752-:49765) | `kc_cast:A082` |
///
/// Three of these need the family form in [`token_matches`], because the port names a sale by the
/// unit it consumes (`recycle:<uid>`, `sell:special:<uid>`) and a replay cannot say which unit was
/// pressed (§12.2: a net tag is a handle, not a type). The row therefore names the family prefix and
/// the matcher accepts any legal token that starts with it.
///
/// Two rows correct guesses in §12.4 rather than repeat them, and the handlers are why:
///
/// * `AG01` is **not** `unique_dig`. `jyo` (:56151) takes the 1-100 roll and the normal pool first,
///   which is `env::dig` (`events.rs:525`, citing `:56185`) — the same body. The unique-only button
///   is `AG20`→`Uyo` (:30898), the family whose zero-stack branch at :30904 is the sentinel.
/// * `A082` is **not** the `trait:` family either. `dwt` is the KC shop's trait-point→wisp cast, and
///   the port's name for exactly that cast is `kc_cast:A082` (`mask.rs:374`, gated on 80 mana).
///   `trait:<spell>@<uid>` is the `Kdt(12)` trait-spell table, a different handler set; the
///   trait-engineering row at :5721 is the *research* that unlocks this cast, not the cast.
///
/// The table is deliberately **not** part of [`OrderMap::simulator`]: the committed corpus carries no
/// ability order at all (§12.5), so adding rows there would only change `len()` and the
/// `--order-map` contract while labelling nothing. A run opts in with
/// [`OrderMap::simulator_with_abilities`] and a timeline that fills `ReplayTimeline::abilities`.
pub const ABILITY_ORDERS: [(&str, &str); 7] = [
    ("A05D", "search"),
    ("A09G", "recycle:"),
    ("A0BA", "sell:special:"),
    ("A0B8", "sell:uncommon:"),
    ("AG01", "dig"),
    ("A0KQ", "open_chest"),
    ("A082", "kc_cast:A082"),
];

/// Additional verified modeled ability buttons beyond [`ABILITY_ORDERS`], read directly from
/// `or-ordr-core/src/env/mask.rs`, `step.rs`, `events.rs`, `quests.rs`, `subsystems.rs`, `berry.rs`
/// and `nav.rs`.
///
/// Kept separate from [`ABILITY_ORDERS`] so [`OrderMap::simulator_with_abilities`] and all existing
/// corpus/contract baselines stay byte-identical; opt in via
/// [`OrderMap::extend_with_fusions_and_traits`] or [`OrderMap::simulator_full`].
pub const EXTENDED_ABILITY_ORDERS: &[(&str, &str)] = &[
    // 도움소 (KC) casts (`mask.rs:460-517`, `events.rs:367-480`). `A082` lives in `ABILITY_ORDERS`.
    ("A081", "kc_cast:A081:*:*"),
    ("A07W", "kc_cast:A07W:*:*"),
    ("A07T", "kc_cast:A07T:*:*"),
    ("A07U", "kc_cast:A07U:*:*"),
    ("A095", "kc_cast:A095:*:*"),
    ("A07X", "kc_cast:A07X:*:*"),
    ("A0BZ", "kc_cast:A0BZ:*:*"),
    ("A0UY", "kc_cast:A0UY"),
    // Warehouse store / take (`mask.rs:410-420`, `subsystems.rs:30-61`).
    ("A07Y", "warehouse:store:"),
    ("A0TJ", "warehouse:take:"),
    // Rerolls & wildcard (`mask.rs:605-633`, `step.rs:347-375, 460-473`).
    ("A0YE", "reroll:"),
    ("A0YZ", "isekai_reroll:"),
    ("A09C", "wildcard:"),
    // Alchemy decomposition (`mask.rs:568-580`, `subsystems.rs:66-90`).
    ("A0J2", "alchemy:"),
    // Remaining sell abilities (`mask.rs:133, 366-370, 748-760`, `step.rs:293-301`).
    ("A0B9", "sell:rare:"),
    ("A080", "sell:loot:"),
    ("A0BB", "sell_ship"),
    // 꾸러미상자 spellbook `A149` and its ten casts `A14A..A14J` (`mask.rs:542-551`, `berry.rs:428`).
    ("A149", "open_bundle:"),
    ("A14A", "open_bundle:A14A"),
    ("A14B", "open_bundle:A14B"),
    ("A14C", "open_bundle:A14C"),
    ("A14D", "open_bundle:A14D"),
    ("A14E", "open_bundle:A14E"),
    ("A14F", "open_bundle:A14F"),
    ("A14G", "open_bundle:A14G"),
    ("A14H", "open_bundle:A14H"),
    ("A14I", "open_bundle:A14I"),
    ("A14J", "open_bundle:A14J"),
    // Ascend (`EZt` :10338), Fortune (`Vso` :31721 `A0PE`), TraitEngineering (`Pqt` :24731).
    ("A0VO", "ascend"),
    ("A0PE", "fortune"),
    ("A0VD", "trait_engineering"),
    // Wave 4 economy / active dig item casts (`dvF` :49677, `Mpo` :20893, `Nbo` :21630, `Kdt(12)` :83295-:83299).
    ("A0K9", "combine_token"),
    ("A0KP", "convert_dig"),
    ("A0KA", "bundle_gold"),
    ("AI11", "use_item:AI11"),
    ("AI12", "use_item:AI12"),
    ("AI16", "use_item:AI16"),
    ("AI17", "use_item:AI17"),
    ("AI21", "use_item:AI21"),
    // Normal dig stack buttons 2..10 (`jyo` :56151, `:83302-:83310`; `AG01` is in `ABILITY_ORDERS`,
    // `AG00` is the zero-stack failure sentinel).
    ("AG02", "dig"),
    ("AG03", "dig"),
    ("AG04", "dig"),
    ("AG05", "dig"),
    ("AG06", "dig"),
    ("AG07", "dig"),
    ("AG08", "dig"),
    ("AG09", "dig"),
    ("AG10", "dig"),
    // Unique dig stack buttons 1..10 (`Uyo` :30898, `nav.rs::UNIQUE_DIG_USES`; `AG20` is the
    // zero-stack failure sentinel).
    ("AG21", "unique_dig"),
    ("AG22", "unique_dig"),
    ("AG23", "unique_dig"),
    ("AG24", "unique_dig"),
    ("AG25", "unique_dig"),
    ("AG26", "unique_dig"),
    ("AG27", "unique_dig"),
    ("AG28", "unique_dig"),
    ("AG29", "unique_dig"),
    ("AG30", "unique_dig"),
    // 콤푸 exchanges (`mask.rs:402-408`, `quests.rs::EXCHANGE`).
    ("A0CI", "exchange:A0CI"),
    ("A0EZ", "exchange:A0EZ"),
    ("A0DB", "exchange:A0DB"),
    ("A0IY", "exchange:A0IY"),
    ("A0JR", "exchange:A0JR"),
    ("A0BV", "exchange:A0BV"),
    ("A0MA", "exchange:A0MA"),
];

/// Synchronized custom-UI triggers (`Action::BlzSync` `0x78` decoded by
/// `replay_probe::timeline::decode_blz_sync`) whose map handlers (`AcF`,
/// `war3map-recovered.j:4049-4053`) map 1:1 to simulator actions:
///
/// * `NAVI_1IDX:1..3` (`HPo` `:14555`, `:82725`) -> `navi:UPo:1..3`;
/// * `NAVI_2IDX:1..3` (`qPo` `:65569`, `:82727`) -> `navi:gPo:1..3`;
/// * `NAVI_3IDX:1..3` (`oLo` `:62805`, `:82729`) -> `navi:PPo:1..3`;
/// * `NAVI_4IDX:1..3` (`ILo` `:15968`, `:82731`) -> `navi:CPo:1..3`;
/// * `NAVI_5IDX` (`ALo` `:5878`, `:82733`) -> `navi:random`;
/// * `QUST_INDX:0..2` (`B1t` `:6636`, `:83065`) -> `quest_swap:0..2`.
pub const SYNC_ORDERS: &[(&str, &str)] = &[
    ("NAVI_1IDX:1", "navi:UPo:1"),
    ("NAVI_1IDX:2", "navi:UPo:2"),
    ("NAVI_1IDX:3", "navi:UPo:3"),
    ("NAVI_2IDX:1", "navi:gPo:1"),
    ("NAVI_2IDX:2", "navi:gPo:2"),
    ("NAVI_2IDX:3", "navi:gPo:3"),
    ("NAVI_3IDX:1", "navi:PPo:1"),
    ("NAVI_3IDX:2", "navi:PPo:2"),
    ("NAVI_3IDX:3", "navi:PPo:3"),
    ("NAVI_4IDX:1", "navi:CPo:1"),
    ("NAVI_4IDX:2", "navi:CPo:2"),
    ("NAVI_4IDX:3", "navi:CPo:3"),
    ("NAVI_5IDX", "navi:random"),
    ("QUST_INDX:0", "quest_swap:0"),
    ("QUST_INDX:1", "quest_swap:1"),
    ("QUST_INDX:2", "quest_swap:2"),
];

// ---------------------------------------------------------------------------------------------
// The player's own unit orders
// ---------------------------------------------------------------------------------------------

/// How close a numeric order's target has to be to one of the port's four army order points to be
/// read as aimed at it, in map units.
///
/// The four points are the centres of the map's own lane rects (`Dc` 128 × 64 at `:81241`, `lc`,
/// `Sc`, and the start location), so a click anywhere inside one is within ~72 units of its centre and
/// 100 covers the rect with margin. The points are 575 units apart at their closest (start to `oc`),
/// so no two of them can claim the same click.
pub const ARMY_REGION_TOLERANCE: f64 = 100.0;

/// The numeric order ids that name a **move** the port models, in the replay's own spelling
/// (`OrderId2String`).
///
/// The committed corpus issues `smart` (26,404 records) and never the standard `move`/`AImove` ids
/// (§11: `0xD0012` and `0xD0014`, 0 records each); they are listed because the mapping is the same one
/// and a corpus recorded against another client can issue them.
///
/// `attack` (`0xD000F`, 3,683 records) is deliberately **not** here, and §14 has the number that
/// decides it: 3,308 of those records name a unit object (attack-that-unit, which the port does not
/// model), and the 1,141 that land within tolerance of `entry` are the creeps' own position at the
/// lane's fight — a region label would claim "attack-move to entry" for a click on the creep standing
/// there. `patrol` is 9 records and the map never issues it (`grep -c 'OrderId("patrol")'` = 0).
pub const ARMY_MOVE_ORDERS: [&str; 3] = ["smart", "move", "AImove"];

/// The numeric order ids that name a **stop**, in the replay's own spelling.
///
/// `stop` (`0xD0004`, 339 records) is the command card's stop; `holdposition` (`0xD0019`, 3,330) is
/// the hold the map itself uses for a station (`fPt`'s `holdposition`, cited at
/// `episode/state.rs:2133`) and the one `A0JE`'s handler issues. The port has one family for both —
/// `stop:<uid>`, which clears `army_order` (`env/step.rs:530`) and is therefore the only player action
/// in this group that a gate can see.
pub const ARMY_STOP_ORDERS: [&str; 2] = ["stop", "holdposition"];

/// The unit-order rows of the table: `label -> action token`, every one [`OrderTier::Movement`].
///
/// A row's **label** is what [`army_order_label`] builds from one replay record, which is why the
/// movement rows read like the replay (`smart:entry`, `holdposition`) rather than like the port. Five
/// of them need [`token_matches`]' `*` segment: `move:<uid>:<entry|exit|oc|start>` names the unit it
/// walks, and no action token can hold the per-game net tag §12 gives as that unit's only identity.
///
/// What is deliberately absent, and why (§14):
///
/// * `attack:*` — `attack:<x>:<y>` is only offered under `EpisodeConfig::order_actions`, and the
///   records do not survive the region test (see [`ARMY_MOVE_ORDERS`]).
/// * `cast:*` — the army's order-only actives (`A0EQ` and the five other carriers `army_kit` prices)
///   are also behind `order_actions`, and the corpus presses them **once** in 18,763 presses.
/// * the ability-mirror ids (`waterelemental` 1,919, `summonphoenix` 1,178, `roar` 1,109, ...): those
///   numeric records are the `order_id` slot of a press the ability channel already carries, and
///   `summonphoenix` is the sharpest case — §12.4 counted 1,178 presses over eight buttons issuing it,
///   the same 1,178 the numeric channel decoded, so a row here would count one click twice.
pub const UNIT_ORDERS: [(&str, &str); 14] = [
    ("stop", "stop:"),
    ("holdposition", "stop:"),
    ("smart:entry", "move:*:entry"),
    ("smart:exit", "move:*:exit"),
    ("smart:oc", "move:*:oc"),
    ("smart:start", "move:*:start"),
    ("move:entry", "move:*:entry"),
    ("move:exit", "move:*:exit"),
    ("move:oc", "move:*:oc"),
    ("move:start", "move:*:start"),
    ("AImove:entry", "move:*:entry"),
    ("AImove:exit", "move:*:exit"),
    ("AImove:oc", "move:*:oc"),
    ("AImove:start", "move:*:start"),
];

/// The label one numeric order record becomes, or `None` when the port has no action for it.
///
/// `order` is `replay_probe::timeline::OrderEvent::order` (the order string the game reports),
/// `target` its decoded position and `object` its object tag (`[u32::MAX; 2]` on a ground click).
///
/// A stop is labelled by its own name. A move keeps its name and gains the region its target landed
/// in (`smart:entry`), because the port's token is per region (`move:<uid>:entry`) and the region is
/// the only part of the target a fixed action vocabulary can hold. A click that names a unit is not a
/// move: §11 measured 2,041 of the corpus' 26,404 `smart` records carrying a unit tag, and those are
/// an interaction with that unit, not an order to walk to where it stands.
pub fn army_order_label(
    order: &str,
    target: Option<[f32; 2]>,
    object: Option<[u32; 2]>,
) -> Option<String> {
    if ARMY_STOP_ORDERS.contains(&order) {
        return Some(order.to_owned());
    }
    if !ARMY_MOVE_ORDERS.contains(&order) {
        return None;
    }
    if matches!(object, Some(tag) if tag != [u32::MAX; 2]) {
        return None;
    }
    let region = army_region(target?, ARMY_REGION_TOLERANCE)?;
    Some(format!("{order}:{region}"))
}

/// The name of the army order point `target` lands on, or `None` when it is not within `tolerance`
/// of any of them.
///
/// The names and the points are read from the simulator's own tables (`env::MOVE_TARGETS` and
/// `env::ARMY_ORDER_POINTS` are index-aligned), so a row here cannot drift from the mask that offers
/// the tokens.
pub fn army_region(target: [f32; 2], tolerance: f64) -> Option<&'static str> {
    let mut best: Option<(&'static str, f64)> = None;
    for (name, (x, y)) in or_ordr_core::env::MOVE_TARGETS
        .iter()
        .zip(or_ordr_core::env::ARMY_ORDER_POINTS)
    {
        let distance = ((f64::from(target[0]) - x).powi(2) + (f64::from(target[1]) - y).powi(2))
            .sqrt();
        if distance > tolerance {
            continue;
        }
        if best.is_none_or(|(_, best)| distance < best) {
            best = Some((name, distance));
        }
    }
    best.map(|(name, _)| name)
}

/// What a table row is allowed to label.
///
/// The corpus issues two very different kinds of order, and a round ranks them by count: a `smart`
/// click is 26,404 of its 40,019 numeric records, so a table that ranked movement and purchases
/// together would let right-clicks outrank every shop row the map sells. The tier separates them
/// without throwing the movement orders away:
///
/// * [`OrderTier::Primary`] — a purchase, a research, an ability cast: an order that spends
///   something. Read first, exactly as before.
/// * [`OrderTier::Movement`] — a unit order (`move:<uid>:<region>`, `stop:<uid>`). Read only where no
///   primary row is legal.
///
/// The consequence is the property the measurement rests on: **a movement row can only add a label,`
/// never replace one**, so every decision the earlier table labelled keeps its label and the gain is
/// counted straight off `BcEpochReport::labelled`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum OrderTier {
    #[default]
    Primary,
    Movement,
}

/// True when a table value names a legal action token.
///
/// Three forms, and only the first is a button:
///
/// * an exact token matches itself (`buy_h06f`, `search`, `move:*:entry` is **not** one of these);
/// * a value that ends with `:` is a **family**: it names every token that starts with it
///   (`recycle:` covers `recycle:12`, `sell:special:` covers `sell:special:7`);
/// * a value with a `*` segment matches any non-empty argument in that position (`move:*:entry`
///   covers `move:12:entry`; `kc_cast:A081:*:*` covers `kc_cast:A081:-4960.0:5632.0`); a segment
///   ending in `*` matches any non-empty suffix after its prefix (`trait:A0BS@*` covers
///   `trait:A0BS@7`).
///
/// The family and the wildcard are two spellings of the same problem — a replay cannot supply an
/// argument the token needs. A sale needs the uid of the unit it consumes, which the press does not
/// carry (§12.2: a net tag is a handle, not a type), and a move needs the uid of the unit that was
/// ordered (§14: the selection stream names it, but as a per-game handle no action token can hold).
/// No legal token ends with `:` on its own (`Action::from_token` refuses `recycle:` as a missing
/// argument) and none carries a `*`, so neither form can be mistaken for a button.
pub fn token_matches(mapped: &str, action: &str) -> bool {
    match mapped.strip_suffix(':') {
        Some(prefix) => {
            action
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with(':') && rest.len() > 1)
        }
        None if mapped.contains('*') => {
            let mut want = mapped.split(':');
            let mut got = action.split(':');
            loop {
                match (want.next(), got.next()) {
                    (Some(want), Some(got)) => {
                        if want == "*" {
                            if got.is_empty() {
                                return false;
                            }
                        } else if let Some(prefix) = want.strip_suffix('*') {
                            if !got.starts_with(prefix) || got.len() <= prefix.len() {
                                return false;
                            }
                        } else if want != got {
                            return false;
                        }
                    }
                    (None, None) => return true,
                    // Different argument counts: `move:*:entry` is not `move:12`.
                    _ => return false,
                }
            }
        }
        None => mapped == action,
    }
}

/// True when `id` is a modelled research rawcode: either a numbered research (`R` + digit + two
/// alphanumerics, e.g. `R000`, `R00H`) or one of the four `h06S` Lab researches (`Rhra`, `Rhfc`,
/// `Rhgb`, `Rhpt`).
fn is_research_rawcode(id: &str) -> bool {
    let bytes = id.as_bytes();
    (bytes.len() == 4
        && bytes[0] == b'R'
        && bytes[1].is_ascii_digit()
        && bytes[2..].iter().all(|byte| byte.is_ascii_alphanumeric()))
        || matches!(id, "Rhra" | "Rhfc" | "Rhgb" | "Rhpt")
}

impl Default for OrderMap {
    fn default() -> Self {
        Self::simulator()
    }
}

impl OrderMap {
    /// The built-in table.
    pub fn simulator() -> Self {
        Self {
            entries: SIMULATOR_ORDERS
                .iter()
                .map(|(order, action)| {
                    ((*order).to_owned(), ((*action).to_owned(), OrderTier::Primary))
                })
                .collect(),
        }
    }

    /// The built-in table plus [`ABILITY_ORDERS`]: the opt-in table for a run that feeds the
    /// command-card presses (`--ability-orders`).
    pub fn simulator_with_abilities() -> Self {
        let mut map = Self::simulator();
        for (ability, action) in ABILITY_ORDERS {
            map.insert(ability, action);
        }
        map
    }

    /// The built-in table plus [`UNIT_ORDERS`]: the opt-in table for a run that feeds the player's
    /// own unit orders (`--army-orders`).
    pub fn simulator_with_unit_orders() -> Self {
        let mut map = Self::simulator();
        for (label, action) in UNIT_ORDERS {
            map.insert_movement(label, action);
        }
        map
    }

    /// Both opt-in tables: what a run with `--ability-orders --army-orders` reads.
    pub fn simulator_with_all_orders() -> Self {
        let mut map = Self::simulator_with_abilities();
        for (label, action) in UNIT_ORDERS {
            map.insert_movement(label, action);
        }
        map
    }

    /// Extend this table with [`EXTENDED_ABILITY_ORDERS`], fusion recipe abilities (`ab ->
    /// fuse:<ab>`), and trait cast abilities (`ab -> trait:<ab>@*`, matching
    /// `or-ordr-core/src/env/mask.rs`'s `trait:<spell>@<uid>` tokens).
    ///
    /// Existing entries (including dedicated rows from [`EXTENDED_ABILITY_ORDERS`] such as
    /// `A0VO -> ascend`) are preserved if a fusion or trait list also mentions the same id.
    pub fn extend_with_fusions_and_traits(
        &mut self,
        fusion_abilities: impl IntoIterator<Item = String>,
        trait_abilities: impl IntoIterator<Item = String>,
    ) {
        for (ability, action) in EXTENDED_ABILITY_ORDERS {
            self.insert(*ability, *action);
        }
        for (sync_key, action) in SYNC_ORDERS {
            self.insert(*sync_key, *action);
        }
        for ability in fusion_abilities {
            self.entries
                .entry(ability.clone())
                .or_insert_with(|| (format!("fuse:{ability}"), OrderTier::Primary));
        }
        for ability in trait_abilities {
            self.entries
                .entry(ability.clone())
                .or_insert_with(|| (format!("trait:{ability}@*"), OrderTier::Primary));
        }
    }

    /// Full replay-supervision table: [`Self::simulator_with_all_orders`] extended with
    /// [`EXTENDED_ABILITY_ORDERS`], every fusion recipe ability, and every trait cast ability.
    pub fn simulator_full(
        fusion_abilities: impl IntoIterator<Item = String>,
        trait_abilities: impl IntoIterator<Item = String>,
    ) -> Self {
        let mut map = Self::simulator_with_all_orders();
        map.extend_with_fusions_and_traits(fusion_abilities, trait_abilities);
        map
    }

    /// An empty table, then [`Self::insert`] each entry. Tests and `--order-map` use this.
    pub fn empty() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let mut map = Self::empty();
        for (order, action) in pairs {
            map.insert(order, action);
        }
        map
    }

    /// One primary row: the order is read with every other decisive order.
    pub fn insert(&mut self, order: impl Into<String>, action: impl Into<String>) {
        self.entries
            .insert(order.into(), (action.into(), OrderTier::Primary));
    }

    /// One movement row: read only where no primary row is legal ([`OrderTier`]).
    pub fn insert_movement(&mut self, order: impl Into<String>, action: impl Into<String>) {
        self.entries
            .insert(order.into(), (action.into(), OrderTier::Movement));
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The tier of a table row, or `None` when the table does not name the order.
    pub fn tier(&self, order: &str) -> Option<OrderTier> {
        self.entries.get(order).map(|(_, tier)| *tier)
    }

    /// True when some replay order could name this action token: an explicit entry produces it, or
    /// it has the `research:<id>` shape [`Self::lookup`] builds for any modelled research rawcode.
    pub fn action_is_reachable(&self, action: &str) -> bool {
        if self
            .entries
            .values()
            .any(|(mapped, _tier)| token_matches(mapped, action))
        {
            return true;
        }
        let Some(id) = action.strip_prefix("research:") else {
            return false;
        };
        is_research_rawcode(id)
    }

    /// True when `order`'s action names the legal token `action` — an exact token, or a family the
    /// action falls into ([`token_matches`]).
    pub fn order_matches(&self, order: &str, action: &str) -> bool {
        self.lookup(order)
            .is_some_and(|mapped| token_matches(&mapped, action))
    }

    /// The action for one rawcode: an exact entry, then a case-insensitive one, then a modelled
    /// research rawcode (`R` + digit + two alphanumerics such as `R000`/`R00H`, or the four `h06S`
    /// Lab researches `Rhra`/`Rhfc`/`Rhgb`/`Rhpt` -> `research:<id>`). Other `R`+letter orders stay
    /// unmapped.
    pub fn lookup(&self, order: &str) -> Option<String> {
        if let Some((action, _tier)) = self.entries.get(order) {
            return Some(action.clone());
        }
        if let Some((_, (action, _tier))) = self
            .entries
            .iter()
            .find(|(candidate, _)| candidate.eq_ignore_ascii_case(order))
        {
            return Some(action.clone());
        }
        if is_research_rawcode(order) {
            return Some(format!("research:{order}"));
        }
        None
    }
}

// ---------------------------------------------------------------------------------------------
// Training
// ---------------------------------------------------------------------------------------------

/// How a BC run is configured.
#[derive(Debug, Clone, PartialEq)]
pub struct BcConfig {
    /// Passes over the seed list; the weights carry over between epochs.
    pub epochs: usize,
    /// One SGD step per labelled decision.
    pub learning_rate: f64,
    /// Simulator seeds. The learning contract's train split (`2000..3000`) is enforced.
    pub seeds: Vec<u64>,
    /// Hard step ceiling per episode (the runner budget; a stop is truncation, not an outcome).
    pub max_steps: usize,
    /// Decision ceiling per episode: the BC loop stops here even when the map has not.
    pub max_decisions: usize,
    /// Neighbourhood, in rounds, used when a round has no recorded order.
    pub bucket_window: u32,
    /// Weight decay (L2), applied as `-weight_decay * w` on the descent direction.
    pub weight_decay: f64,
    /// One replay slot per timeline; `None` uses each timeline's dominant slot.
    pub player: Option<u8>,
    /// How a round's orders are ranked into the label preference ([`BucketRanking`]).
    pub bucket_ranking: BucketRanking,
    pub order_map: OrderMap,
}

impl Default for BcConfig {
    fn default() -> Self {
        Self {
            epochs: DEFAULT_BC_EPOCHS,
            learning_rate: DEFAULT_BC_LEARNING_RATE,
            seeds: Vec::new(),
            max_steps: 2500,
            max_decisions: DEFAULT_BC_DECISIONS,
            bucket_window: DEFAULT_BUCKET_WINDOW,
            weight_decay: 0.0,
            player: None,
            bucket_ranking: BucketRanking::default(),
            order_map: OrderMap::simulator(),
        }
    }
}

/// Why a decision went unlabelled, counted per epoch.
///
/// The stages are the ones a decision actually passes through in [`train_bc`], so the counters are
/// mutually exclusive on the way in and exhaustive on the way out: every `unlabelled` decision lands
/// in exactly one of the three drop rows, and within `mapped_but_illegal_now` in exactly one of the
/// two legality rows. A run therefore names its own bottleneck instead of leaving a 1.4% label rate
/// to guesswork:
///
/// * every drop in `bucket_without_mapped_order` is a **corpus/table** gap (the round's orders have
///   no action, so `--order-map` or a new action family is the fix);
/// * every drop in `mapped_but_illegal_now_without_any_mapped_legal` is a **state** gap (the bucket
///   named actions the simulator could afford and the state offered none of them, which is the
///   economy, stock or gate side);
/// * every drop in `mapped_but_illegal_now_with_other_mapped_legal` is a **timing** gap (the state
///   offered a mapped action, just not one this round's bucket ranks), and
///   `corpus_bucket_would_have_labelled` measures how many of the drops widening the source would
///   recover.
///
/// The three rows say *that* something was refused; `illegal_orders_by_round` says **what** was
/// refused, which is the pair a core-rule fix is written from, and `decisions_by_round` is the
/// denominator that turns the count into a rate. An epoch whose `unlabelled_by_round` is `{2: 61}`
/// and whose `decisions_by_round` is `{2: 63}` lost that round; the same count against 400 decisions
/// would not matter. Neither row changes what is trained -- they are read from the same decision the
/// counters already sit at -- so a run's weights are identical with or without them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LabelDropReport {
    /// Decisions with no bucket at all. The corpus-wide bucket is non-empty whenever the corpus is,
    /// so this stays zero unless the corpus drained; it is counted so that a future change to the
    /// fallback cannot hide behind the other rows.
    pub no_bucket: usize,
    /// Decisions whose bucket held orders but not one of them maps to a simulator action: an
    /// `unmapped_order` drop.
    pub bucket_without_mapped_order: usize,
    /// Decisions whose bucket held mapped orders but none of their tokens was legal at the decision:
    /// a `mapped_but_illegal_now` drop.
    pub mapped_but_illegal_now: usize,
    /// Of [`Self::mapped_but_illegal_now`], the decisions where the legal set did offer a mapped
    /// action (so the state was buyable, but not this round's order): a timing drop.
    pub mapped_but_illegal_now_with_other_mapped_legal: usize,
    /// Of [`Self::mapped_but_illegal_now`], the decisions where the legal set offered no mapped
    /// action at all (only `advance`/`noop`-shaped rows): a state drop.
    pub mapped_but_illegal_now_without_any_mapped_legal: usize,
    /// Decisions whose bucket was the round's own (`BucketSource::Round`).
    pub bucket_round: usize,
    /// Decisions whose bucket was a neighbouring round (`BucketSource::Neighbour`).
    pub bucket_neighbour: usize,
    /// Decisions whose bucket was the corpus-wide one (`BucketSource::Corpus`).
    pub bucket_corpus: usize,
    /// Decisions the round's bucket could not label while the corpus-wide bucket could have: the
    /// measured size of the timing window, and what falling back to the corpus would recover.
    pub corpus_bucket_would_have_labelled: usize,
    /// Unlabelled decisions per round, so a run shows where in the map the drops sit.
    pub unlabelled_by_round: BTreeMap<u32, usize>,
    /// Every decision the label stage saw, per round: the denominator for
    /// [`Self::unlabelled_by_round`], so a round that lost one decision and a round that lost all
    /// of them do not read alike.
    pub decisions_by_round: BTreeMap<u32, usize>,
    /// Per round, the corpus rawcodes whose mapped action was illegal at a `mapped_but_illegal_now`
    /// drop, counted once per dropped decision. This is the row that names the bottleneck: `h06F`
    /// under round 3 says the cheap shop's stock was the wall, `R00F` says the research cap was,
    /// and the rawcode is what the mask, the shop row and the cost table are read against.
    ///
    /// A decision can contribute several rawcodes (the round's bucket ranked them all and every one
    /// was refused), so this map sums to more than the drop count; it is a set per decision, never a
    /// second count of decisions.
    pub illegal_orders_by_round: BTreeMap<u32, BTreeMap<String, usize>>,
}

impl LabelDropReport {
    /// Every decision that reached the label stage without a label.
    pub fn dropped(&self) -> usize {
        self.no_bucket + self.bucket_without_mapped_order + self.mapped_but_illegal_now
    }

    /// One epoch's drops as readable text: `r<round>=dropped/total [orderxcount ...]`.
    ///
    /// The counters say *that* a round lost decisions; this says **how much of the round** and
    /// **which corpus order** the state refused, ordered by how many decisions hit it. `r2=61/63
    /// [R00Fx50 h06Fx39]` names the research cap and the cheap shop's stock as the walls, in the
    /// round they were hit, which is the line a core batch is read from. The rounds keep the map's
    /// order, so two runs of the same corpus line up.
    pub fn round_summary(&self) -> String {
        let rounds: Vec<String> = self
            .unlabelled_by_round
            .iter()
            .map(|(round, dropped)| {
                // A round whose decisions were never counted still reports its drops rather than
                // dividing by zero.
                let total = self.decisions_by_round.get(round).copied().unwrap_or(*dropped);
                let refused = self
                    .illegal_orders_by_round
                    .get(round)
                    .map(|orders| {
                        let mut rows: Vec<(&String, &usize)> = orders.iter().collect();
                        rows.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
                        let listed: Vec<String> = rows
                            .iter()
                            .map(|(order, count)| format!("{order}x{count}"))
                            .collect();
                        format!(" [{}]", listed.join(" "))
                    })
                    .unwrap_or_default();
                format!("r{round}={dropped}/{total}{refused}")
            })
            .collect();
        rounds.join(" ")
    }

    /// Fold one episode's counters into an epoch total. The per-round map is summed, not replaced,
    /// so an epoch reports where in the map every dropped decision sat.
    pub fn absorb(&mut self, other: &LabelDropReport) {
        self.no_bucket += other.no_bucket;
        self.bucket_without_mapped_order += other.bucket_without_mapped_order;
        self.mapped_but_illegal_now += other.mapped_but_illegal_now;
        self.mapped_but_illegal_now_with_other_mapped_legal +=
            other.mapped_but_illegal_now_with_other_mapped_legal;
        self.mapped_but_illegal_now_without_any_mapped_legal +=
            other.mapped_but_illegal_now_without_any_mapped_legal;
        self.bucket_round += other.bucket_round;
        self.bucket_neighbour += other.bucket_neighbour;
        self.bucket_corpus += other.bucket_corpus;
        self.corpus_bucket_would_have_labelled += other.corpus_bucket_would_have_labelled;
        for (round, count) in &other.unlabelled_by_round {
            *self.unlabelled_by_round.entry(*round).or_insert(0) += count;
        }
        for (round, count) in &other.decisions_by_round {
            *self.decisions_by_round.entry(*round).or_insert(0) += count;
        }
        for (round, orders) in &other.illegal_orders_by_round {
            let entry = self.illegal_orders_by_round.entry(*round).or_default();
            for (order, count) in orders {
                *entry.entry(order.clone()).or_insert(0) += count;
            }
        }
    }
}

/// Classify one unlabelled decision and count it.
fn count_drop(
    drops: &mut LabelDropReport,
    dataset: &TimelineBuckets,
    resolved: Option<(&RoundBucket, BucketSource)>,
    map: &OrderMap,
    legal: &[ActionId],
    round: u32,
    ranking: BucketRanking,
) {
    *drops.unlabelled_by_round.entry(round).or_insert(0) += 1;
    let Some((bucket, source)) = resolved else {
        drops.no_bucket += 1;
        return;
    };
    if !bucket.holds_mapped_order(map) {
        drops.bucket_without_mapped_order += 1;
        return;
    }
    drops.mapped_but_illegal_now += 1;
    if legal
        .iter()
        .any(|action| map.action_is_reachable(action.as_str()))
    {
        drops.mapped_but_illegal_now_with_other_mapped_legal += 1;
    } else {
        drops.mapped_but_illegal_now_without_any_mapped_legal += 1;
    }
    // The rawcodes the round asked for and the state refused. Each one is counted once for this
    // decision however often the corpus issued it, so the number is "decisions that hit this wall",
    // which is comparable across rounds; the corpus frequency is `RoundBucket::ranked`'s job.
    let refused = drops.illegal_orders_by_round.entry(round).or_default();
    for (order, _count) in &bucket.ranked {
        if map.lookup(order).is_none() {
            continue;
        }
        if !legal
            .iter()
            .any(|action| map.order_matches(order, action.as_str()))
        {
            *refused.entry(order.clone()).or_insert(0) += 1;
        }
    }
    if source != BucketSource::Corpus && label_index(&dataset.global, map, legal, ranking).is_some()
    {
        drops.corpus_bucket_would_have_labelled += 1;
    }
}

/// One epoch's numbers: the cross-entropy the run is minimising, and how much of it was labelable.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BcEpochReport {
    pub epoch: usize,
    /// Decisions taken in the simulator.
    pub decisions: usize,
    /// Decisions whose round bucket offered a legal label (these are the ones that update).
    pub labelled: usize,
    /// Decisions with no legal label; they move the episode but not the weights.
    pub unlabelled: usize,
    /// Decisions the simulator accepted.
    pub accepted: usize,
    /// Episodes that ended in a clear (reported, never a BC objective).
    pub clears: usize,
    /// Mean cross-entropy over the labelled decisions.
    pub mean_nll: f64,
    /// Mean probability the policy gave the label before each update.
    pub mean_target_probability: f64,
    /// Share of labelled decisions where the argmax was already the label.
    pub accuracy: f64,
    /// `|w|` at the end of the epoch.
    pub param_l2: f64,
    /// Why the unlabelled decisions were unlabelled, by stage.
    pub label_drops: LabelDropReport,
    /// Labels per corpus row, most issued row first when printed: which order named each labelled
    /// decision. A widened table is judged from this — a purchase label and a movement label cost the
    /// same decision, so the count alone cannot say what the clone learned.
    pub label_orders: BTreeMap<String, usize>,
}

/// A whole BC run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BcReport {
    pub replays: usize,
    pub orders: usize,
    /// Of `orders`, the command-card presses. `0` on a run that did not feed them.
    pub ability_orders: usize,
    /// Of `orders`, the player's own unit orders. `0` on a run that did not feed them.
    pub army_orders: usize,
    pub rounds: usize,
    pub mapped_orders: BTreeMap<String, usize>,
    pub unmapped_orders: BTreeMap<String, usize>,
    pub epochs: Vec<BcEpochReport>,
}

impl BcReport {
    /// Total decisions that updated the weights.
    pub fn labelled(&self) -> usize {
        self.epochs.iter().map(|epoch| epoch.labelled).sum()
    }

    /// Total decisions the rollouts took (labelled and not), so a caller can read the label rate.
    pub fn decisions(&self) -> usize {
        self.epochs.iter().map(|epoch| epoch.decisions).sum()
    }
}

/// One episode of a BC rollout, as the action sequence it drove the simulator with.
///
/// This is the exchange format between the two BC lanes. The neural lane's dataset (`train-mlp
/// --bc-dataset`) carries action tokens only and re-simulates them, because a decision's feature
/// rows are 1,043 floats per legal action and the simulator is the cheaper — and single — source of
/// them. So exactly this crosses the lane boundary: the token taken at each decision, in order, plus
/// which of those decisions were replay labels rather than filler.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BcRollout {
    pub seed: u64,
    /// One action token per decision, in the order the simulator was driven.
    pub actions: Vec<String>,
    /// `true` where `actions[i]` is the replay label for that decision, `false` where the action
    /// only kept the episode moving (the policy's argmax, or a forced `advance`). A consumer that
    /// imitates this sequence must not treat filler as a supervised target.
    pub labelled: Vec<bool>,
    /// The map round of each decision.
    pub rounds: Vec<u32>,
    /// Decisions that ended in a clear (reported, never a BC objective).
    pub clears: usize,
}

impl BcRollout {
    /// Decisions that carried a replay label.
    pub fn label_count(&self) -> usize {
        self.labelled
            .iter()
            .filter(|labelled| **labelled)
            .count()
    }
}

/// One episode's outcome, as [`roll_episode`] returns it.
#[derive(Debug, Default)]
struct EpisodeRoll {
    actions: Vec<String>,
    labelled: Vec<bool>,
    rounds: Vec<u32>,
    decisions: usize,
    labelled_count: usize,
    accepted: usize,
    clears: usize,
    nll_total: f64,
    probability_total: f64,
    hits: usize,
    /// Labels per corpus row: which order produced each labelled decision.
    label_orders: BTreeMap<String, usize>,
    drops: LabelDropReport,
}

/// The checks `train_bc` and [`collect_rollouts`] share, then the bucketed corpus they both read.
fn prepare_dataset(
    timelines: &[ReplayTimeline],
    config: &BcConfig,
) -> Result<TimelineBuckets, LearnError> {
    if config.seeds.is_empty() {
        return Err(LearnError::BadEpisodeCount(0));
    }
    if !(config.learning_rate.is_finite() && config.learning_rate > 0.0) {
        return Err(LearnError::Contract(format!(
            "BC learning rate {} is not a positive finite number",
            config.learning_rate
        )));
    }
    if !(0.0..1.0).contains(&config.weight_decay) {
        return Err(LearnError::Contract(format!(
            "BC weight decay {} must be in [0, 1)",
            config.weight_decay
        )));
    }
    // The same seed discipline every other learner entry point carries: BC rolls out the simulator,
    // so it may only touch the train split (`2000..3000`) and never a contaminated range.
    validate_seeds(&config.seeds, Some(&crate::curriculum::TRAIN_SPLIT)).map_err(|error| {
        match error {
            crate::curriculum::CurriculumError::BadSeed { seed, reason } => {
                LearnError::SeedRefused { seed, reason }
            }
            other => LearnError::Contract(format!("BC seeds rejected: {other}")),
        }
    })?;
    let dataset = TimelineBuckets::from_timelines(timelines, config.player);
    if dataset.orders == 0 {
        return Err(LearnError::Replay(
            "the replay corpus holds no order: nothing to clone".to_owned(),
        ));
    }
    let mapped = dataset.mapped_orders(&config.order_map);
    if mapped.is_empty() {
        let unmapped = dataset.unmapped_orders(&config.order_map);
        let examples: Vec<&str> = unmapped
            .keys()
            .take(8)
            .map(|order| order.as_str())
            .collect();
        return Err(LearnError::Replay(format!(
            "no replay order maps to a simulator action ({} distinct orders, e.g. {examples:?}); \
             extend the table with --order-map",
            unmapped.len()
        )));
    }
    Ok(dataset)
}

/// Drive one episode of the BC rollout and return what it did.
///
/// `learn` applies the cross-entropy step at every labelled decision — what `train_bc` does, so its
/// trajectory follows the policy it is training. With `learn` off the policy is left untouched,
/// which is how a finished clone is played out for export. Either way the policy's own argmax picks
/// the unlabelled decisions, and a state that repeats twice is forced onto `advance`.
fn roll_episode<S: Sim>(
    policy: &mut LinearSoftmaxPolicy,
    dataset: &TimelineBuckets,
    config: &BcConfig,
    sim: &mut S,
    learn: bool,
) -> Result<EpisodeRoll, LearnError> {
    let mut roll = EpisodeRoll::default();
    let mut steps = 0usize;
    let mut previous_key: Option<ObservationKey> = None;
    let mut repeat = 0usize;

    loop {
        if steps >= config.max_steps || steps >= config.max_decisions {
            break;
        }
        let observation = sim.observe();
        let legal = sim.legal_actions();
        if legal.is_empty() {
            return Err(LearnError::EmptyActions);
        }
        let round = observation.round.max(0.0) as u32;
        // One state block per decision; the rows are stack arrays, and both the softmax and
        // the cross-entropy gradient below read them through `AsRef<[f64]>`.
        let state = compute_state_features(&observation);
        let phis = state.vectors(&observation, legal.iter());
        let (scores, probabilities) = policy.probabilities(&phis)?;

        *roll.drops.decisions_by_round.entry(round).or_insert(0) += 1;
        let resolved = dataset.resolve_bucket(round, config.bucket_window);
        match resolved {
            Some((_, BucketSource::Round)) => roll.drops.bucket_round += 1,
            Some((_, BucketSource::Neighbour)) => roll.drops.bucket_neighbour += 1,
            Some((_, BucketSource::Corpus)) => roll.drops.bucket_corpus += 1,
            None => {}
        }
        let label = resolved.and_then(|(bucket, _source)| {
            label_index(bucket, &config.order_map, &legal, config.bucket_ranking)
        });
        if label.is_none() {
            count_drop(
                &mut roll.drops,
                dataset,
                resolved,
                &config.order_map,
                &legal,
                round,
                config.bucket_ranking,
            );
        }

        if let Some(label) = &label {
            let index = label.index;
            let probability = probabilities[index].max(1e-12);
            roll.nll_total += -probability.ln();
            roll.probability_total += probability;
            roll.labelled_count += 1;
            *roll.label_orders.entry(label.order.clone()).or_insert(0) += 1;
            if argmax(&scores) == index {
                roll.hits += 1;
            }
            if learn {
                let mut gradient = vec![0.0f64; policy.weights.len()];
                for (candidate, phi) in phis.iter().enumerate() {
                    let coefficient = if candidate == index {
                        1.0 - probabilities[candidate]
                    } else {
                        -probabilities[candidate]
                    };
                    for (slot, value) in phi.iter().enumerate() {
                        gradient[slot] += coefficient * value;
                    }
                }
                if config.weight_decay > 0.0 {
                    for (slot, weight) in policy.weights.iter().enumerate() {
                        gradient[slot] -= config.weight_decay * weight;
                    }
                }
                policy.apply_gradient(&gradient, config.learning_rate)?;
            }
        }

        // Take the label when it is legal (teacher forcing), else the policy's own argmax so
        // the trajectory keeps moving. Only `advance` plays a round, so a state that repeats
        // twice without changing forces it -- and forces it outright, not on a score tie:
        // a learned preference for an action that leaves every observed field untouched
        // (`story_attack`, `move:*`, `stop:*`, `select_wisp:*`) otherwise spends the whole
        // decision budget in round 1, where no corpus order is legal, which is exactly what
        // the first measured run did (4,037 of 4,096 decisions unlabelled, all in round 1).
        let key = ObservationKey::of(&observation);
        repeat = if previous_key.as_ref() == Some(&key) {
            repeat + 1
        } else {
            0
        };
        previous_key = Some(key);
        let forced = repeat >= 2;
        let chosen = legal[choose_action(label.as_ref().map(|label| label.index), forced, &scores, &legal)]
            .clone();
        if forced {
            repeat = 0;
        }
        roll.actions.push(chosen.as_str().to_owned());
        // A label the stall guard overrode is not a label: the replay never ordered the `advance`
        // that played the round, so a consumer must not be told it did.
        roll.labelled.push(!forced && label.is_some());
        roll.rounds.push(round);
        let step = sim.step(chosen);
        steps += 1;
        roll.decisions += 1;
        if step.info.accepted {
            roll.accepted += 1;
        }
        if step.info.won {
            roll.clears += 1;
        }
        if step.done {
            break;
        }
    }
    Ok(roll)
}

/// Play the corpus out under a finished clone and return every episode's action sequence.
///
/// The policy is not updated: this is the export half of the BC -> neural-lane bridge, so what it
/// records is what the clone actually does on the train seeds. The trajectories are the same
/// teacher-forced ones `train_bc` walks (the label when it is legal, else the policy's argmax, with
/// a stalled state forced onto `advance`), so replaying the tokens through the same simulator
/// reconstructs the same states — which is all `train-mlp --bc-dataset` needs.
pub fn collect_rollouts<S, F>(
    policy: &LinearSoftmaxPolicy,
    timelines: &[ReplayTimeline],
    config: &BcConfig,
    mut make_sim: F,
) -> Result<Vec<BcRollout>, LearnError>
where
    S: Sim,
    F: FnMut(u64) -> S,
{
    let dataset = prepare_dataset(timelines, config)?;
    let mut frozen = policy.clone();
    let mut rollouts = Vec::with_capacity(config.seeds.len());
    for seed in &config.seeds {
        let mut sim = make_sim(*seed);
        sim.reset(*seed);
        let roll = roll_episode(&mut frozen, &dataset, config, &mut sim, false)?;
        if roll.actions.is_empty() {
            continue;
        }
        rollouts.push(BcRollout {
            seed: *seed,
            actions: roll.actions,
            labelled: roll.labelled,
            rounds: roll.rounds,
            clears: roll.clears,
        });
    }
    Ok(rollouts)
}

/// Clone the policy from a replay corpus.
///
/// Starts from `LinearSoftmaxPolicy::new()`'s weights only if the caller passes such a policy; the
/// supplied policy is updated in place, so a caller that wants a documented zero start (the CLI
/// does) passes a fresh one. The simulator is built per seed through `make_sim`, exactly like
/// `eval::run_training_capped`, so the same backend seam serves both.
pub fn train_bc<S, F>(
    policy: &mut LinearSoftmaxPolicy,
    timelines: &[ReplayTimeline],
    config: &BcConfig,
    mut make_sim: F,
) -> Result<BcReport, LearnError>
where
    S: Sim,
    F: FnMut(u64) -> S,
{
    if config.epochs == 0 {
        return Err(LearnError::BadPassCount(0));
    }
    let dataset = prepare_dataset(timelines, config)?;

    let mut epochs = Vec::with_capacity(config.epochs);
    for epoch in 0..config.epochs {
        let mut decisions = 0usize;
        let mut labelled = 0usize;
        let mut accepted = 0usize;
        let mut clears = 0usize;
        let mut nll_total = 0.0f64;
        let mut probability_total = 0.0f64;
        let mut hits = 0usize;
        let mut label_orders: BTreeMap<String, usize> = BTreeMap::new();
        let mut drops = LabelDropReport::default();

        for seed in &config.seeds {
            let mut sim = make_sim(*seed);
            sim.reset(*seed);
            // One episode, updating the weights as it goes: the step's gradient is applied before
            // the next decision is scored, exactly as the single-loop version did.
            let roll = roll_episode(policy, &dataset, config, &mut sim, true)?;
            decisions += roll.decisions;
            labelled += roll.labelled_count;
            accepted += roll.accepted;
            clears += roll.clears;
            nll_total += roll.nll_total;
            probability_total += roll.probability_total;
            hits += roll.hits;
            for (order, count) in &roll.label_orders {
                *label_orders.entry(order.clone()).or_insert(0) += count;
            }
            drops.absorb(&roll.drops);
        }

        let param_l2 = policy
            .weights
            .iter()
            .map(|weight| weight * weight)
            .sum::<f64>()
            .sqrt();
        epochs.push(BcEpochReport {
            epoch,
            decisions,
            labelled,
            unlabelled: decisions - labelled,
            accepted,
            clears,
            mean_nll: if labelled == 0 {
                0.0
            } else {
                nll_total / labelled as f64
            },
            mean_target_probability: if labelled == 0 {
                0.0
            } else {
                probability_total / labelled as f64
            },
            accuracy: if labelled == 0 {
                0.0
            } else {
                hits as f64 / labelled as f64
            },
            param_l2,
            label_orders,
            label_drops: drops,
        });
    }

    Ok(BcReport {
        replays: dataset.replays,
        orders: dataset.orders,
        ability_orders: dataset.ability_orders,
        army_orders: dataset.army_orders,
        rounds: dataset.buckets.len(),
        mapped_orders: dataset.mapped_orders(&config.order_map),
        unmapped_orders: dataset.unmapped_orders(&config.order_map),
        epochs,
    })
}

/// The order a decision is labelled by: the legal action it names, and the corpus row that named it.
///
/// The row is carried out of [`label_index`] so the epoch report can say *which* replay order every
/// label came from (`label_orders`) — without it a run cannot tell a purchase label from a movement
/// one, which is the whole question a widened table is asked (§14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// Index into the decision's legal list.
    pub index: usize,
    /// The bucket row (a rawcode, an ability id, or a unit-order label) that produced it.
    pub order: String,
}

/// The legal action the bucket prefers: the highest-ranked order whose action is legal right now.
///
/// `ranking` decides what "highest" means (see [`BucketRanking`]); the choice only reorders the
/// rawcodes the round actually issued, so a mode can change *which* legal purchase is imitated but
/// never invents an order the corpus did not issue.
///
/// Two tiers, read in order ([`OrderTier`]): every [`OrderTier::Primary`] row is tried first and the
/// [`OrderTier::Movement`] rows only where none of them is legal. The first pass is what the table did
/// before movement rows existed, so a table without them labels exactly what it labelled before, and
/// a table with them can only add.
fn label_index(
    bucket: &RoundBucket,
    map: &OrderMap,
    legal: &[ActionId],
    ranking: BucketRanking,
) -> Option<Label> {
    let ranked: Vec<&str> = match ranking {
        BucketRanking::Count => bucket
            .ranked
            .iter()
            .map(|(order, _count)| order.as_str())
            .collect(),
        BucketRanking::Replay => bucket
            .breadth
            .iter()
            .map(|(order, _count)| order.as_str())
            .collect(),
        BucketRanking::Sequence => bucket.sequence.iter().map(String::as_str).collect(),
    };
    let pick = |tier: OrderTier| -> Option<Label> {
        ranked
            .iter()
            .filter(|order| map.tier(order).unwrap_or(OrderTier::Primary) == tier)
            .find_map(|order| {
                legal
                    .iter()
                    .position(|action| map.order_matches(order, action.as_str()))
                    .map(|index| Label {
                        index,
                        order: (*order).to_owned(),
                    })
            })
    };
    pick(OrderTier::Primary).or_else(|| pick(OrderTier::Movement))
}

fn argmax(scores: &[f64]) -> usize {
    let mut best = 0usize;
    for (index, score) in scores.iter().enumerate() {
        if *score > scores[best] {
            best = index;
        }
    }
    best
}

/// The index `advance` occupies in the legal list, so a stalled state can force the round to play.
/// When `advance` is not legal nothing can play it, so the score argmax stands.
fn advance_index(scores: &[f64], legal: &[ActionId]) -> usize {
    match legal.iter().position(|action| action.as_str() == "advance") {
        Some(index) => index,
        None => argmax(scores),
    }
}

/// The action one decision takes: the forced `advance` when the state has repeated twice, else the
/// teacher-forced label, else the policy's argmax (with a tie broken toward `advance`).
fn choose_action(label: Option<usize>, forced: bool, scores: &[f64], legal: &[ActionId]) -> usize {
    if forced {
        return advance_index(scores, legal);
    }
    match label {
        Some(index) => index,
        None => argmax_with_advance(scores, legal),
    }
}

/// The argmax with a tie broken toward `advance`, the only action that plays a round.
fn argmax_with_advance(scores: &[f64], legal: &[ActionId]) -> usize {
    let mut best: Option<usize> = None;
    for (index, score) in scores.iter().enumerate() {
        match best {
            None => best = Some(index),
            Some(current) => {
                let better = *score > scores[current]
                    || (*score == scores[current]
                        && advance_rank(legal[index].as_str())
                            < advance_rank(legal[current].as_str()));
                if better {
                    best = Some(index);
                }
            }
        }
    }
    best.unwrap_or(0)
}

fn advance_rank(token: &str) -> u8 {
    if token == "advance" {
        0
    } else {
        1
    }
}

/// The part of an observation a repeated action would have to move: the economy a purchase moves,
/// the round clock, and the army/wisp/fusion counters.
///
/// Timers (`combat_time`, `on_cooldown`, `pending_casts`) and the story body (`story_stage`,
/// `story_hp_frac`) are deliberately *not* tracked. They move without opening a single label -- the
/// corpus never orders `story_attack` or a cast, and no round is played -- so treating them as "the
/// state moved" disarms the stall guard exactly where it is needed: measured on the committed
/// corpus, a policy that learned to prefer `story_attack` spent 504 of 512 decisions in round 1,
/// damaging the story body, and never reached a round where a replay order is legal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ObservationKey {
    round: u32,
    gold: i64,
    wood: i64,
    deaths: i64,
    army_size: i64,
    line_count: i64,
    fusions_total: i64,
    held_wisps: i64,
}

impl ObservationKey {
    fn of(observation: &Observation) -> Self {
        Self {
            round: observation.round.max(0.0) as u32,
            gold: observation.gold as i64,
            wood: observation.wood as i64,
            deaths: observation.deaths as i64,
            army_size: observation.army_size as i64,
            line_count: observation.line_count as i64,
            fusions_total: observation.fusions_total as i64,
            held_wisps: observation.held_wisps as i64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{StepInfo, StepResult};

    /// The legal index [`label_index`] picked, for the tests that are about *which token* is
    /// labelled rather than which corpus row named it.
    fn picked(
        bucket: &RoundBucket,
        map: &OrderMap,
        legal: &[ActionId],
        ranking: BucketRanking,
    ) -> Option<usize> {
        label_index(bucket, map, legal, ranking).map(|label| label.index)
    }

    /// A simulator with a fixed observation and a fixed legal list, used to prove the update.
    struct ScriptSim {
        observation: Observation,
        legal: Vec<ActionId>,
    }

    impl ScriptSim {
        fn new() -> Self {
            Self {
                observation: Observation {
                    round: 1.0,
                    ..Observation::default()
                },
                legal: vec![
                    ActionId::from("noop"),
                    ActionId::from("buy_h06f"),
                    ActionId::from("advance"),
                ],
            }
        }

        /// A simulator fixed at `round` with exactly this legal list: the fixture a drop counter is
        /// read from.
        fn with_legal(round: f64, legal: &[&str]) -> Self {
            Self {
                observation: Observation {
                    round,
                    ..Observation::default()
                },
                legal: legal.iter().map(|token| ActionId::from(*token)).collect(),
            }
        }
    }

    impl Sim for ScriptSim {
        fn observe(&mut self) -> Observation {
            self.observation.clone()
        }

        fn legal_actions(&mut self) -> Vec<ActionId> {
            self.legal.clone()
        }

        fn step(&mut self, _action: ActionId) -> StepResult {
            StepResult {
                reward: 0.0,
                done: false,
                info: StepInfo {
                    accepted: true,
                    won: false,
                    lost: false,
                },
            }
        }

        fn reset(&mut self, _seed: u64) {}
    }

    fn corpus(orders: &[(u32, u8, &str)]) -> Vec<ReplayTimeline> {
        vec![ReplayTimeline::from_orders(
            "fixture",
            orders
                .iter()
                .map(|(time_ms, player_id, order)| ReplayOrder {
                    time_ms: *time_ms,
                    player_id: *player_id,
                    order: (*order).to_owned(),
                })
                .collect(),
        )]
    }

    fn toy_config() -> BcConfig {
        BcConfig {
            epochs: 12,
            learning_rate: 2.0,
            seeds: vec![2000],
            max_steps: 64,
            max_decisions: 32,
            bucket_window: 2,
            weight_decay: 0.0,
            player: None,
            bucket_ranking: BucketRanking::Count,
            order_map: OrderMap::simulator(),
        }
    }

    /// The command time round `round` starts at, on the map's own clock.
    fn round_start_ms(round: u32) -> u32 {
        (1..round)
            .map(|earlier| or_ordr_core::episode::round_seconds(earlier) * 1000)
            .sum()
    }

    /// A one-epoch run whose every decision sits at one round, for reading the drop counters.
    fn drop_run(
        orders: &[(u32, u8, &str)],
        round: f64,
        legal: &[&str],
    ) -> (BcReport, BcEpochReport) {
        let timelines = corpus(orders);
        let config = BcConfig {
            epochs: 1,
            learning_rate: 2.0,
            seeds: vec![2000],
            max_steps: 16,
            max_decisions: 4,
            bucket_window: 2,
            weight_decay: 0.0,
            player: None,
            bucket_ranking: BucketRanking::Count,
            order_map: OrderMap::simulator(),
        };
        let mut policy = LinearSoftmaxPolicy::new();
        let report = train_bc(&mut policy, &timelines, &config, |_seed| {
            ScriptSim::with_legal(round, legal)
        })
        .expect("BC run");
        let epoch = report.epochs[0].clone();
        (report, epoch)
    }

    // ---- round bucketing ---------------------------------------------------------------------

    #[test]
    fn command_time_maps_to_the_map_round_clock() {
        // Round 1..9 are 35 s each, and the round-ten boss round is 60 s (`round_seconds`).
        assert_eq!(estimated_round(0), 1);
        assert_eq!(estimated_round(34_999), 1);
        assert_eq!(estimated_round(35_000), 2);
        assert_eq!(estimated_round(315_000), 10);
        assert_eq!(estimated_round(374_999), 10);
        assert_eq!(estimated_round(375_000), 11);
        // Past the whole clock the estimate clamps instead of running away.
        assert_eq!(estimated_round(u32::MAX), ROUND_CAP);
    }

    #[test]
    fn an_order_lands_in_the_round_it_was_issued_in() {
        let timelines = corpus(&[(1_000, 0, "h06F"), (40_000, 0, "h06F"), (40_001, 0, "H0AZ")]);
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        assert_eq!(buckets.buckets.len(), 2);
        assert_eq!(buckets.buckets[&1].ranked, vec![("h06F".to_owned(), 1)]);
        // Both orders were issued once: the tie breaks on the rawcode (uppercase first), while the
        // sequence keeps the order the replay actually issued them in.
        assert_eq!(
            buckets.buckets[&2].ranked,
            vec![("H0AZ".to_owned(), 1), ("h06F".to_owned(), 1)]
        );
        assert_eq!(buckets.buckets[&2].sequence, vec!["h06F", "H0AZ"]);
        assert_eq!(buckets.orders, 3);
    }

    #[test]
    fn the_most_issued_order_ranks_first_and_ties_break_on_the_rawcode() {
        let timelines = corpus(&[
            (0, 0, "H0AZ"),
            (1, 0, "h06F"),
            (2, 0, "h06F"),
            (3, 0, "R000"),
        ]);
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let bucket = &buckets.buckets[&1];
        assert_eq!(bucket.ranked[0], ("h06F".to_owned(), 2));
        // `H0AZ` and `R000` are tied at one: the rawcode decides, not the file order.
        assert_eq!(bucket.ranked[1], ("H0AZ".to_owned(), 1));
        assert_eq!(bucket.ranked[2], ("R000".to_owned(), 1));
        assert_eq!(bucket.rank_of("R000"), Some(2));
        assert_eq!(bucket.rank_of("h06B"), None);
        assert!(!bucket.is_empty());
    }

    #[test]
    fn a_missing_round_falls_back_to_its_neighbourhood_then_to_the_corpus() {
        let timelines = corpus(&[(0, 0, "h06F"), (140_000, 0, "H0AZ")]);
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        assert!(buckets.buckets.contains_key(&1));
        assert!(buckets.buckets.contains_key(&5));
        // Round 3 has no entry; one round of slack does not reach either side.
        assert!(buckets.at(3, 1).is_none());
        // Two rounds of slack reaches round 1 first (earlier wins a tie).
        assert_eq!(buckets.at(3, 2).map(|bucket| bucket.round), Some(1));
        assert_eq!(buckets.at(5, 0).map(|bucket| bucket.round), Some(5));
        // Round 60 is past the corpus, so the corpus-wide bucket answers.
        let fallback = buckets.target_bucket(60, 3).expect("global fallback");
        assert_eq!(fallback.round, 0);
        assert_eq!(fallback.total, 2);
    }

    #[test]
    fn only_the_clearers_slot_is_bucketed() {
        let timelines = corpus(&[
            (0, 0, "h06F"),
            (1, 1, "h06B"),
            (2, 1, "h06B"),
            (3, 1, "h06B"),
        ]);
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        assert_eq!(buckets.players.get(&1), Some(&3));
        assert_eq!(buckets.orders, 3, "the dominant slot 1 is the clearer");
        assert_eq!(buckets.buckets[&1].ranked, vec![("h06B".to_owned(), 3)]);
        let forced = TimelineBuckets::from_timelines(&timelines, Some(0));
        assert_eq!(forced.orders, 1);
        assert_eq!(forced.buckets[&1].ranked, vec![("h06F".to_owned(), 1)]);
    }

    // ---- order mapping -----------------------------------------------------------------------

    #[test]
    fn the_built_in_table_maps_the_shops_the_mask_gates() {
        let map = OrderMap::simulator();
        assert_eq!(map.lookup("h06F").as_deref(), Some("buy_h06f"));
        assert_eq!(map.lookup("h06B").as_deref(), Some("gamble_h06B"));
        assert_eq!(map.lookup("h069").as_deref(), Some("gamble_h069"));
        assert_eq!(map.lookup("H0AZ").as_deref(), Some("buy_h0az"));
        assert_eq!(map.lookup("H0AW").as_deref(), Some("buy_h0aw"));
        assert_eq!(map.lookup("H0AL").as_deref(), Some("buy_h0al"));
        // Measured on the committed corpus (`replay-timeline`): 198 h0AK and 55 H0B0 orders.
        assert_eq!(map.lookup("h0AK").as_deref(), Some("buy_wood"));
        assert_eq!(map.lookup("H0B0").as_deref(), Some("buy_rare"));
        // Research tokens are `research:<id>` for numbered `R` + digit + two alphanumerics and
        // the four `h06S` Lab researches (`Rhra`, `Rhfc`, `Rhgb`, `Rhpt`).
        assert_eq!(map.lookup("R000").as_deref(), Some("research:R000"));
        assert_eq!(map.lookup("R00H").as_deref(), Some("research:R00H"));
        assert_eq!(map.lookup("Rhra").as_deref(), Some("research:Rhra"));
        assert_eq!(map.lookup("Rhfc").as_deref(), Some("research:Rhfc"));
        assert_eq!(map.lookup("Rhgb").as_deref(), Some("research:Rhgb"));
        assert_eq!(map.lookup("Rhpt").as_deref(), Some("research:Rhpt"));
        assert_eq!(
            map.lookup("Rhxx"),
            None,
            "non-Lab R+letter fourccs stay unmapped"
        );
        assert_eq!(map.lookup("A0IW"), None);
        assert_eq!(map.lookup("h06FF"), None);
        // A case-insensitive entry is still found, so a lower/upper mix does not silently drop.
        assert_eq!(map.lookup("h0az").as_deref(), Some("buy_h0az"));
    }

    #[test]
    fn an_extension_entry_overrides_the_built_in_table() {
        let mut map = OrderMap::simulator();
        map.insert("h06F", "gamble_h06B");
        map.insert("h0ZZ", "buy_h0ax");
        assert_eq!(map.lookup("h06F").as_deref(), Some("gamble_h06B"));
        assert_eq!(map.lookup("h0ZZ").as_deref(), Some("buy_h0ax"));
        assert_eq!(map.len(), SIMULATOR_ORDERS.len() + 1);
        assert!(OrderMap::empty().is_empty());
    }

    #[test]
    fn an_unmapped_corpus_is_refused_rather_than_silently_trained_on() {
        let config = BcConfig {
            order_map: OrderMap::empty(),
            ..toy_config()
        };
        let timelines = corpus(&[(0, 0, "h06F")]);
        let mut policy = LinearSoftmaxPolicy::new();
        let error =
            train_bc(&mut policy, &timelines, &config, |_seed| ScriptSim::new()).unwrap_err();
        assert!(matches!(error, LearnError::Replay(_)), "{error:?}");
    }

    // ---- the ability channel ------------------------------------------------------------------

    #[test]
    fn the_ability_rows_are_opt_in_and_leave_the_default_table_alone() {
        let plain = OrderMap::simulator();
        assert_eq!(plain.len(), SIMULATOR_ORDERS.len());
        for (ability, _name) in ABILITY_ORDERS {
            assert_eq!(
                plain.lookup(ability),
                None,
                "{ability} must stay out of the default table"
            );
        }
        let with = OrderMap::simulator_with_abilities();
        assert_eq!(with.len(), SIMULATOR_ORDERS.len() + ABILITY_ORDERS.len());
        assert_eq!(with.lookup("A05D").as_deref(), Some("search"));
        assert_eq!(with.lookup("A09G").as_deref(), Some("recycle:"));
        assert_eq!(with.lookup("A0BA").as_deref(), Some("sell:special:"));
        assert_eq!(with.lookup("A0B8").as_deref(), Some("sell:uncommon:"));
        assert_eq!(with.lookup("AG01").as_deref(), Some("dig"));
        assert_eq!(with.lookup("A0KQ").as_deref(), Some("open_chest"));
        assert_eq!(with.lookup("A082").as_deref(), Some("kc_cast:A082"));
        // Every value names a token the learner accepts: an exact one as itself, a family one once a
        // uid is appended (the token a family stands for always carries one).
        for (ability, action) in ABILITY_ORDERS {
            let probe = if action.ends_with(':') {
                format!("{action}1")
            } else {
                action.to_owned()
            };
            assert!(
                crate::action_supported(&probe),
                "{ability} -> {action} is not a token the simulator knows"
            );
        }
    }

    #[test]
    fn a_family_row_names_every_legal_token_of_that_family_and_no_other() {
        assert!(token_matches("search", "search"));
        assert!(!token_matches("search", "dig"));
        assert!(token_matches("recycle:", "recycle:7"));
        assert!(
            !token_matches("recycle:", "recycle"),
            "the bare recycle is the bulk token, not a per-unit sale"
        );
        assert!(token_matches("sell:special:", "sell:special:7"));
        assert!(
            !token_matches("sell:special:", "sell:rare:7"),
            "the rarity is part of the family"
        );

        let map = OrderMap::simulator_with_abilities();
        assert!(map.order_matches("A0BA", "sell:special:12"));
        assert!(!map.order_matches("A0BA", "sell:uncommon:12"));
        assert!(map.order_matches("A09G", "recycle:3"));
        assert!(!map.order_matches("A05D", "dig"));
        assert!(
            map.action_is_reachable("sell:special:12"),
            "the drop report has to see a family row as reachable"
        );

        // A family row labels the decision exactly where the uid-bearing token is legal.
        let bucket = RoundBucket {
            round: 1,
            total: 2,
            ranked: vec![("A0BA".to_owned(), 1), ("A09G".to_owned(), 1)],
            breadth: vec![("A0BA".to_owned(), 1), ("A09G".to_owned(), 1)],
            sequence: vec!["A0BA".to_owned(), "A09G".to_owned()],
        };
        let legal = vec![
            ActionId::from("advance"),
            ActionId::from("recycle:3"),
            ActionId::from("sell:special:12"),
        ];
        assert_eq!(
            picked(&bucket, &map, &legal, BucketRanking::Count),
            Some(2),
            "A0BA ranks first and its family is legal"
        );
        let only_recycle = vec![ActionId::from("advance"), ActionId::from("recycle:3")];
        assert_eq!(
            picked(&bucket, &map, &only_recycle, BucketRanking::Count),
            Some(1)
        );
    }

    #[test]
    fn the_press_channel_is_empty_until_the_caller_fills_it() {
        let plain = corpus(&[(0, 0, "h06F")]);
        let buckets = TimelineBuckets::from_timelines(&plain, None);
        assert_eq!(buckets.orders, 1);
        assert_eq!(buckets.ability_orders, 0, "the default corpus is unchanged");

        let pressed = vec![plain[0].clone().with_abilities(vec![ReplayOrder {
            time_ms: 40_000,
            player_id: 0,
            order: "A05D".to_owned(),
        }])];
        let buckets = TimelineBuckets::from_timelines(&pressed, None);
        assert_eq!(buckets.orders, 2);
        assert_eq!(buckets.ability_orders, 1);
        assert_eq!(buckets.buckets[&2].ranked, vec![("A05D".to_owned(), 1)]);
        assert!(buckets
            .mapped_orders(&OrderMap::simulator_with_abilities())
            .contains_key("A05D"));
        assert!(
            !buckets
                .mapped_orders(&OrderMap::simulator())
                .contains_key("A05D"),
            "without the ability rows the press is the unmapped order it was"
        );
        // A slot filter applies to both channels.
        let other = pressed[0]
            .clone()
            .with_abilities(vec![ReplayOrder {
                time_ms: 50_000,
                player_id: 1,
                order: "A09G".to_owned(),
            }]);
        assert_eq!(other.for_player(Some(0)).abilities.len(), 0);
        assert_eq!(other.for_player(Some(1)).abilities.len(), 1);
        assert_eq!(other.for_player(Some(0)).orders.len(), 1);
    }

    // ---- training ----------------------------------------------------------------------------

    #[test]
    fn the_label_is_the_highest_ranked_order_that_is_legal() {
        let bucket = RoundBucket {
            round: 1,
            total: 3,
            ranked: vec![
                ("h06F".to_owned(), 2),
                ("H0AZ".to_owned(), 1),
                ("A0IW".to_owned(), 1),
            ],
            breadth: vec![
                ("H0AZ".to_owned(), 1),
                ("h06F".to_owned(), 1),
                ("A0IW".to_owned(), 1),
            ],
            sequence: vec!["h06F".to_owned(), "H0AZ".to_owned(), "A0IW".to_owned()],
        };
        let map = OrderMap::simulator();
        let legal = vec![
            ActionId::from("noop"),
            ActionId::from("buy_h0az"),
            ActionId::from("advance"),
        ];
        // `h06F` is not legal right now, `H0AZ` is, `A0IW` has no action.
        assert_eq!(
            picked(&bucket, &map, &legal, BucketRanking::Count),
            Some(1)
        );
        let nothing_legal = vec![ActionId::from("noop"), ActionId::from("advance")];
        assert_eq!(
            picked(&bucket, &map, &nothing_legal, BucketRanking::Count),
            None
        );
    }

    #[test]
    fn the_ranking_mode_decides_which_recorded_order_is_preferred() {
        // A round where one replay clicked `h06F` twelve times and two replays researched `R00F`
        // once each: count ranks the spam first, replay-breadth ranks the research first, and the
        // sequence keeps the round's first purchase first.
        let timelines = vec![
            ReplayTimeline::from_orders(
                "clicker",
                (0..12u32)
                    .map(|step| ReplayOrder {
                        time_ms: step * 1_000,
                        player_id: 0,
                        order: "h06F".to_owned(),
                    })
                    .chain(std::iter::once(ReplayOrder {
                        time_ms: 20_000,
                        player_id: 0,
                        order: "R00F".to_owned(),
                    }))
                    .collect(),
            ),
            ReplayTimeline::from_orders(
                "researcher",
                vec![ReplayOrder {
                    time_ms: 21_000,
                    player_id: 0,
                    order: "R00F".to_owned(),
                }],
            ),
        ];
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let bucket = &buckets.buckets[&1];
        assert_eq!(bucket.ranked[0], ("h06F".to_owned(), 12));
        assert_eq!(bucket.ranked[1], ("R00F".to_owned(), 2));
        // Two replays issued `R00F` in this round, one issued `h06F`; the tighter tie breaks on
        // first appearance (`h06F` came first).
        assert_eq!(bucket.breadth[0], ("R00F".to_owned(), 2));
        assert_eq!(bucket.breadth[1], ("h06F".to_owned(), 1));
        assert_eq!(bucket.sequence, vec!["h06F", "R00F"]);

        let map = OrderMap::simulator();
        let legal = vec![ActionId::from("buy_h06f"), ActionId::from("research:R00F")];
        assert_eq!(
            picked(bucket, &map, &legal, BucketRanking::Count),
            Some(0)
        );
        assert_eq!(
            picked(bucket, &map, &legal, BucketRanking::Replay),
            Some(1)
        );
        assert_eq!(
            picked(bucket, &map, &legal, BucketRanking::Sequence),
            Some(0)
        );
        // The mode only reorders what the round issued, so every mode agrees once only one order
        // is legal.
        let only_research = vec![ActionId::from("research:R00F")];
        for ranking in [
            BucketRanking::Count,
            BucketRanking::Replay,
            BucketRanking::Sequence,
        ] {
            assert_eq!(picked(bucket, &map, &only_research, ranking), Some(0));
        }
    }

    // ---- the unit-order channel ----------------------------------------------------------------

    #[test]
    fn the_unit_order_rows_are_movement_rows_and_the_default_table_has_none() {
        let plain = OrderMap::simulator();
        for (label, _action) in UNIT_ORDERS {
            assert_eq!(
                plain.lookup(label),
                None,
                "{label} must stay out of the default table"
            );
            assert_eq!(plain.tier(label), None);
        }
        let with = OrderMap::simulator_with_unit_orders();
        assert_eq!(with.len(), SIMULATOR_ORDERS.len() + UNIT_ORDERS.len());
        for (label, action) in UNIT_ORDERS {
            assert_eq!(with.lookup(label).as_deref(), Some(action));
            assert_eq!(
                with.tier(label),
                Some(OrderTier::Movement),
                "{label} must never outrank a purchase"
            );
        }
        // The two opt-in tables compose, and neither leaves a third behind.
        let all = OrderMap::simulator_with_all_orders();
        assert_eq!(
            all.len(),
            SIMULATOR_ORDERS.len() + ABILITY_ORDERS.len() + UNIT_ORDERS.len()
        );
        assert_eq!(all.tier("A05D"), Some(OrderTier::Primary));
        assert_eq!(all.tier("h06F"), Some(OrderTier::Primary));
        assert_eq!(all.tier("holdposition"), Some(OrderTier::Movement));
    }

    #[test]
    fn every_unit_order_row_names_a_token_the_simulator_dispatches() {
        // The `*` segment stands for the uid no replay can supply (§14), and the family form needs
        // one appended; the probe fills whichever the row uses.
        for (label, action) in UNIT_ORDERS {
            let probe = if action.ends_with(':') {
                format!("{action}1")
            } else {
                action.replacen('*', "1", 1)
            };
            assert!(
                crate::action_supported(&probe),
                "{label} -> {action} is not a token the simulator knows"
            );
        }
    }

    #[test]
    fn a_move_label_needs_a_ground_click_on_one_of_the_four_points() {
        let ground = Some([u32::MAX; 2]);
        // The four `ARMY_ORDER_POINTS`, read from the simulator, so the test cannot drift from it.
        let points = or_ordr_core::env::ARMY_ORDER_POINTS;
        for (index, name) in or_ordr_core::env::MOVE_TARGETS.iter().enumerate() {
            let target = [points[index].0 as f32, points[index].1 as f32];
            assert_eq!(
                army_order_label("smart", Some(target), ground).as_deref(),
                Some(format!("smart:{name}").as_str())
            );
        }
        // A click on a unit is an interaction, not a move (§11: 2,041 of `smart`'s 26,404).
        assert_eq!(
            army_order_label("smart", Some([points[0].0 as f32, points[0].1 as f32]), Some([7, 9])),
            None
        );
        // A free coordinate is not one of the port's four points, and the tolerance is bounded.
        assert_eq!(army_order_label("smart", Some([0.0, 0.0]), ground), None);
        assert_eq!(
            army_order_label("smart", Some([points[0].0 as f32 + 99.0, points[0].1 as f32]), ground)
                .as_deref(),
            Some("smart:entry")
        );
        assert_eq!(
            army_order_label(
                "smart",
                Some([points[0].0 as f32 + 200.0, points[0].1 as f32]),
                ground
            ),
            None
        );
        // An order the port has no family for is not labelled at all — not lumped onto a move.
        assert_eq!(
            army_order_label("attack", Some([points[0].0 as f32, points[0].1 as f32]), ground),
            None,
            "an attack click lands at the fight, not at a destination (§14)"
        );
        assert_eq!(army_order_label("waterelemental", None, None), None);
        assert_eq!(army_order_label("smart", None, ground), None);
    }

    #[test]
    fn a_stop_is_labelled_by_its_own_name_and_needs_no_target() {
        assert_eq!(
            army_order_label("holdposition", None, None).as_deref(),
            Some("holdposition")
        );
        assert_eq!(army_order_label("stop", None, None).as_deref(), Some("stop"));
        for (label, _action) in UNIT_ORDERS {
            if label.starts_with("stop") || label == "holdposition" {
                continue;
            }
            assert!(
                label.contains(':'),
                "{label} is a region label and has to name its region"
            );
        }
    }

    #[test]
    fn the_wildcard_row_names_one_argument_and_nothing_else() {
        assert!(token_matches("move:*:entry", "move:7:entry"));
        assert!(!token_matches("move:*:entry", "move:7:exit"));
        assert!(
            !token_matches("move:*:entry", "move:7"),
            "a different argument count is a different token"
        );
        assert!(!token_matches("move:*:entry", "stop:7"));
        assert!(
            !token_matches("move:*:entry", "move:7:entry:extra"),
            "the wildcard is one segment, not a prefix"
        );
        let map = OrderMap::simulator_with_unit_orders();
        assert!(map.order_matches("smart:oc", "move:12:oc"));
        assert!(!map.order_matches("smart:oc", "move:12:start"));
        assert!(map.order_matches("holdposition", "stop:12"));
        assert!(map.action_is_reachable("move:3:exit"));
        assert!(map.action_is_reachable("stop:3"));
    }

    #[test]
    fn a_movement_row_only_fills_where_no_primary_row_is_legal() {
        // `smart` outranks nothing: the round issued 12 `smart:entry` clicks and one `h06F`, and the
        // purchase is labelled while it is legal, the move only once it is not.
        let bucket = RoundBucket {
            round: 1,
            total: 13,
            ranked: vec![("smart:entry".to_owned(), 12), ("h06F".to_owned(), 1)],
            breadth: vec![("smart:entry".to_owned(), 12), ("h06F".to_owned(), 1)],
            sequence: vec!["smart:entry".to_owned(), "h06F".to_owned()],
        };
        let map = OrderMap::simulator_with_unit_orders();
        let both = vec![
            ActionId::from("advance"),
            ActionId::from("move:5:entry"),
            ActionId::from("buy_h06f"),
        ];
        let label = label_index(&bucket, &map, &both, BucketRanking::Count).expect("a label");
        assert_eq!(label.order, "h06F");
        assert_eq!(both[label.index].as_str(), "buy_h06f");
        let move_only = vec![ActionId::from("advance"), ActionId::from("move:5:entry")];
        let label = label_index(&bucket, &map, &move_only, BucketRanking::Count).expect("a label");
        assert_eq!(label.order, "smart:entry");
        assert_eq!(move_only[label.index].as_str(), "move:5:entry");
        // Without the movement rows the same state is unlabelled, which is exactly what the tier
        // promises: the rows can only add.
        assert_eq!(
            picked(&bucket, &OrderMap::simulator(), &move_only, BucketRanking::Count),
            None
        );
    }

    #[test]
    fn the_army_channel_is_empty_until_the_caller_fills_it() {
        let plain = corpus(&[(0, 0, "h06F")]);
        assert_eq!(TimelineBuckets::from_timelines(&plain, None).army_orders, 0);

        let with_army = vec![plain[0].clone().with_army_orders(vec![ReplayOrder {
            time_ms: 40_000,
            player_id: 0,
            order: "holdposition".to_owned(),
        }])];
        let buckets = TimelineBuckets::from_timelines(&with_army, None);
        assert_eq!(buckets.orders, 2);
        assert_eq!(buckets.army_orders, 1);
        assert_eq!(buckets.ability_orders, 0);
        assert_eq!(buckets.buckets[&2].ranked, vec![("holdposition".to_owned(), 1)]);
        assert!(buckets
            .mapped_orders(&OrderMap::simulator_with_unit_orders())
            .contains_key("holdposition"));
        // The channel counts as an order for the slot census and the slot filter, like the others.
        let other = vec![plain[0].clone().with_army_orders(vec![ReplayOrder {
            time_ms: 50_000,
            player_id: 1,
            order: "stop".to_owned(),
        }])];
        let filtered = TimelineBuckets::from_timelines(&other, Some(0));
        assert_eq!(filtered.army_orders, 0, "slot 1 is not the clearer here");
    }

    #[test]
    fn the_epoch_report_says_which_order_named_each_label() {
        // One labelled decision from `h06F`, then a state with no legal purchase at all: the only
        // label left is the movement row's.
        let timelines = corpus(&[(0, 0, "h06F")]);
        let config = BcConfig {
            order_map: OrderMap::simulator_with_unit_orders(),
            seeds: vec![2000],
            epochs: 1,
            ..toy_config()
        };
        let mut policy = LinearSoftmaxPolicy::new();
        let sim = |_seed: u64| ScriptSim::with_legal(1.0, &["noop", "buy_h06f", "advance"]);
        let report = train_bc(&mut policy, &timelines, &config, sim).expect("a run");
        assert_eq!(
            report.epochs[0].label_orders.get("h06F").copied(),
            Some(report.epochs[0].labelled),
            "every label this state has comes from the one purchase row"
        );
        assert!(report.epochs[0].labelled > 0);
        assert_eq!(report.army_orders, 0, "the corpus carries no unit order here");
    }

    #[test]
    fn the_default_ranking_is_the_recorded_count() {
        assert_eq!(BucketRanking::default(), BucketRanking::Count);
        assert_eq!(BcConfig::default().bucket_ranking, BucketRanking::Count);
        assert_eq!(BucketRanking::parse("replay"), Some(BucketRanking::Replay));
        assert_eq!(
            BucketRanking::parse("sequence"),
            Some(BucketRanking::Sequence)
        );
        assert_eq!(BucketRanking::parse("fancy"), None);
        assert_eq!(BucketRanking::Replay.as_str(), "replay");
    }

    #[test]
    fn training_drives_the_cross_entropy_down_toward_the_label() {
        let timelines = corpus(&[(0, 0, "h06F")]);
        let config = toy_config();
        let mut policy = LinearSoftmaxPolicy::new();
        let report =
            train_bc(&mut policy, &timelines, &config, |_seed| ScriptSim::new()).expect("BC run");
        assert_eq!(report.epochs.len(), config.epochs);
        let first = &report.epochs[0];
        let last = report.epochs.last().expect("epochs");
        assert!(first.labelled > 0, "the fixture must be labelled");
        assert_eq!(first.labelled + first.unlabelled, first.decisions);
        assert!(
            last.mean_nll < first.mean_nll,
            "NLL must fall: {} -> {}",
            first.mean_nll,
            last.mean_nll
        );
        assert!(
            last.mean_target_probability > 0.9,
            "the label probability must be learned: {} -> {}",
            first.mean_target_probability,
            last.mean_target_probability
        );

        // And the finished policy prefers the label at the same observation.
        let mut sim = ScriptSim::new();
        let observation = sim.observe();
        let legal = sim.legal_actions();
        let state = compute_state_features(&observation);
        let phis = state.vectors(&observation, legal.iter());
        let index = policy.act_argmax(&phis).expect("argmax");
        assert_eq!(legal[index].as_str(), "buy_h06f");
    }

    #[test]
    fn a_bc_run_starts_from_zero_and_moves_only_by_gradient() {
        let timelines = corpus(&[(0, 0, "h06F")]);
        let mut policy = LinearSoftmaxPolicy::new();
        assert!(policy.weights.iter().all(|weight| *weight == 0.0));
        train_bc(&mut policy, &timelines, &toy_config(), |_seed| {
            ScriptSim::new()
        })
        .expect("BC run");
        assert!(
            policy.weights.iter().any(|weight| *weight != 0.0),
            "the run must have moved the weights"
        );
    }

    #[test]
    fn bc_refuses_an_empty_corpus_and_a_contaminated_seed() {
        let mut policy = LinearSoftmaxPolicy::new();
        let empty: Vec<ReplayTimeline> = Vec::new();
        let error =
            train_bc(&mut policy, &empty, &toy_config(), |_seed| ScriptSim::new()).unwrap_err();
        assert!(matches!(error, LearnError::Replay(_)), "{error:?}");

        let timelines = corpus(&[(0, 0, "h06F")]);
        let mut held_out = toy_config();
        held_out.seeds = vec![3000];
        let error =
            train_bc(&mut policy, &timelines, &held_out, |_seed| ScriptSim::new()).unwrap_err();
        assert!(
            matches!(error, LearnError::SeedRefused { seed: 3000, .. }),
            "{error:?}"
        );

        let mut no_epoch = toy_config();
        no_epoch.epochs = 0;
        let error =
            train_bc(&mut policy, &timelines, &no_epoch, |_seed| ScriptSim::new()).unwrap_err();
        assert!(matches!(error, LearnError::BadPassCount(0)), "{error:?}");
    }

    #[test]
    fn a_tie_breaks_toward_advance_so_the_round_can_play() {
        let legal = vec![
            ActionId::from("noop"),
            ActionId::from("buy_h06f"),
            ActionId::from("advance"),
        ];
        let scores = vec![0.0, 0.0, 0.0];
        assert_eq!(argmax(&scores), 0);
        assert_eq!(argmax_with_advance(&scores, &legal), 2);
        let weighted = vec![1.0, 2.0, 0.5];
        assert_eq!(argmax_with_advance(&weighted, &legal), 1);
    }

    #[test]
    fn a_repeated_state_forces_advance_even_over_a_label_and_a_higher_score() {
        let legal = vec![
            ActionId::from("noop"),
            ActionId::from("buy_h06f"),
            ActionId::from("advance"),
        ];
        // Forced: `advance` wins outright, so neither a label (index 1) nor a higher score keeps the
        // episode in a state that has already repeated twice.
        let scores = vec![0.0, 9.0, 0.0];
        assert_eq!(choose_action(Some(1), true, &scores, &legal), 2);
        // Not forced: the label, then the argmax.
        assert_eq!(choose_action(Some(1), false, &scores, &legal), 1);
        assert_eq!(choose_action(None, false, &scores, &legal), 1);
        assert_eq!(choose_action(None, false, &[0.0, 0.0, 0.0], &legal), 2);
        // With `advance` absent nothing can play the round, so the argmax stands.
        let no_advance = vec![ActionId::from("noop"), ActionId::from("buy_h06f")];
        assert_eq!(choose_action(None, true, &[1.0, 4.0], &no_advance), 1);
        assert_eq!(advance_index(&[1.0, 4.0], &no_advance), 1);
        assert_eq!(advance_index(&scores, &legal), 2);
    }

    #[test]
    fn the_repeat_key_ignores_a_timer_and_the_story_body() {
        let base = Observation {
            round: 1.0,
            ..Observation::default()
        };
        // The economy and the clock are what the guard watches.
        let mut richer = base.clone();
        richer.gold = 40.0;
        assert_ne!(ObservationKey::of(&base), ObservationKey::of(&richer));
        // A timer and a story body moving are not progress the corpus can label, so they must not
        // keep the round from playing.
        let mut moved = base.clone();
        moved.combat_time = 7.5;
        moved.story_hp_frac = 0.5;
        moved.story_stage = 3.0;
        moved.pending_casts = 2.0;
        assert_eq!(ObservationKey::of(&base), ObservationKey::of(&moved));
    }

    // ---- label-drop counters -----------------------------------------------------------------

    #[test]
    fn resolve_bucket_says_where_the_bucket_came_from() {
        let timelines = corpus(&[(0, 0, "h06F"), (round_start_ms(6), 0, "H0AZ")]);
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let (bucket, source) = buckets.resolve_bucket(1, 2).expect("round bucket");
        assert_eq!(bucket.round, 1);
        assert_eq!(source, BucketSource::Round);
        // Round 2 is unrecorded but round 1 is one step away.
        let (bucket, source) = buckets.resolve_bucket(2, 2).expect("neighbour bucket");
        assert_eq!(bucket.round, 1);
        assert_eq!(source, BucketSource::Neighbour);
        // Round 60 is past every recorded round: the corpus-wide bucket answers, exactly as
        // `target_bucket` always did.
        let (bucket, source) = buckets.resolve_bucket(60, 2).expect("corpus bucket");
        assert_eq!(bucket.round, 0);
        assert_eq!(source, BucketSource::Corpus);
        assert!(std::ptr::eq(
            bucket,
            buckets.target_bucket(60, 2).expect("target_bucket agrees")
        ));
    }

    // ---- rollout export (the bridge to the neural lane) --------------------------------------

    /// A simulator whose state is a function of the actions it was given: legality depends only on
    /// the state, so a recorded sequence replays identically.
    ///
    /// `advance` plays a round (`gold` unchanged), a purchase costs 100 gold; the shop closes once
    /// the gold is gone and the map ends after round 4.
    struct StairSim {
        round: u32,
        gold: f64,
    }

    impl StairSim {
        fn new() -> Self {
            Self {
                round: 1,
                gold: 500.0,
            }
        }
    }

    impl Sim for StairSim {
        fn observe(&mut self) -> Observation {
            Observation {
                round: f64::from(self.round),
                gold: self.gold,
                ..Observation::default()
            }
        }

        fn legal_actions(&mut self) -> Vec<ActionId> {
            let mut legal = vec![ActionId::from("advance")];
            if self.gold >= 100.0 {
                legal.push(ActionId::from("buy_h06f"));
            }
            legal
        }

        fn step(&mut self, action: ActionId) -> StepResult {
            if action.as_str() == "advance" {
                self.round += 1;
            } else {
                self.gold -= 100.0;
            }
            let done = self.round > 4;
            StepResult {
                reward: 0.0,
                done,
                info: StepInfo {
                    accepted: true,
                    won: done,
                    lost: false,
                },
            }
        }

        fn reset(&mut self, _seed: u64) {
            *self = Self::new();
        }
    }

    fn export_config(seeds: Vec<u64>) -> BcConfig {
        BcConfig {
            epochs: 4,
            learning_rate: 2.0,
            seeds,
            max_steps: 32,
            max_decisions: 32,
            bucket_window: 2,
            weight_decay: 0.0,
            player: None,
            bucket_ranking: BucketRanking::Count,
            order_map: OrderMap::simulator(),
        }
    }

    #[test]
    fn an_exported_rollout_replays_back_without_an_illegal_token() {
        let timelines = corpus(&[(0, 0, "h06F")]);
        let config = export_config(vec![2000, 2001]);
        let mut policy = LinearSoftmaxPolicy::new();
        train_bc(&mut policy, &timelines, &config, |_seed| StairSim::new()).expect("BC run");
        let rollouts =
            collect_rollouts(&policy, &timelines, &config, |_seed| StairSim::new()).expect("export");
        assert_eq!(rollouts.len(), 2, "one rollout per seed");
        for rollout in &rollouts {
            assert!(!rollout.actions.is_empty());
            assert_eq!(rollout.actions.len(), rollout.labelled.len());
            assert_eq!(rollout.actions.len(), rollout.rounds.len());
            // The corpus ordered `h06F` in round 1 and the shop is open there, so the clone takes it
            // until the gold runs out; the round still has to be played, which is the filler.
            assert!(rollout.label_count() > 0, "the corpus label must be taken");
            assert!(
                rollout.actions.iter().any(|token| token == "advance"),
                "a round has to play: {:?}",
                rollout.actions
            );
            // Replay the tokens through a fresh simulator of the same rules: every one is legal at
            // its decision, which is exactly the property `train-mlp --bc-dataset` relies on.
            let mut sim = StairSim::new();
            sim.reset(rollout.seed);
            for (step, token) in rollout.actions.iter().enumerate() {
                let legal = sim.legal_actions();
                assert!(
                    legal.iter().any(|action| action.as_str() == token),
                    "step {step} of seed {} drove {token:?} out of {:?}",
                    rollout.seed,
                    legal.iter().map(|action| action.as_str()).collect::<Vec<_>>()
                );
                let outcome = sim.step(legal.iter().find(|a| a.as_str() == token).unwrap().clone());
                if outcome.done {
                    break;
                }
            }
        }
    }

    #[test]
    fn collecting_leaves_the_policy_exactly_as_it_was() {
        let timelines = corpus(&[(0, 0, "h06F")]);
        let config = export_config(vec![2000, 2001]);
        let mut policy = LinearSoftmaxPolicy::new();
        train_bc(&mut policy, &timelines, &config, |_seed| StairSim::new()).expect("BC run");
        let before = policy.weights.clone();
        let rollouts =
            collect_rollouts(&policy, &timelines, &config, |_seed| StairSim::new()).expect("export");
        assert_eq!(policy.weights, before, "the export must not train");
        let decisions: usize = rollouts.iter().map(|rollout| rollout.actions.len()).sum();
        let labels: usize = rollouts.iter().map(|rollout| rollout.label_count()).sum();
        assert!(labels <= decisions);
    }

    #[test]
    fn an_export_refuses_a_contaminated_seed_like_the_training_run_does() {
        let timelines = corpus(&[(0, 0, "h06F")]);
        let config = export_config(vec![3000]);
        let policy = LinearSoftmaxPolicy::new();
        let error = collect_rollouts(&policy, &timelines, &config, |_seed| StairSim::new())
            .unwrap_err();
        assert!(
            matches!(error, LearnError::SeedRefused { seed: 3000, .. }),
            "{error:?}"
        );
    }

    #[test]
    fn a_research_token_counts_as_a_reachable_action() {
        let map = OrderMap::simulator();
        assert!(map.action_is_reachable("buy_h06f"));
        assert!(map.action_is_reachable("buy_rare"));
        assert!(map.action_is_reachable("research:R000"));
        assert!(map.action_is_reachable("research:R00H"));
        assert!(map.action_is_reachable("research:Rhra"));
        assert!(map.action_is_reachable("research:Rhfc"));
        assert!(map.action_is_reachable("research:Rhgb"));
        assert!(map.action_is_reachable("research:Rhpt"));
        assert!(!map.action_is_reachable("research:Rhxx"));
        assert!(!map.action_is_reachable("advance"));
        assert!(!map.action_is_reachable("noop"));
        assert!(!map.action_is_reachable("select_wisp:h06A"));
    }

    #[test]
    fn drop_counters_name_a_state_that_offers_nothing_the_corpus_bought() {
        // The corpus only ever bought `h06F`, and this state can neither afford it nor do anything
        // but advance: the drop is the state's, not the bucket's.
        let (report, epoch) = drop_run(&[(0, 0, "h06F")], 2.0, &["noop", "advance"]);
        let drops = &epoch.label_drops;
        assert_eq!(epoch.labelled, 0);
        assert_eq!(drops.bucket_without_mapped_order, 0);
        assert_eq!(drops.mapped_but_illegal_now, epoch.unlabelled);
        assert_eq!(
            drops.mapped_but_illegal_now_without_any_mapped_legal,
            epoch.unlabelled
        );
        assert_eq!(drops.mapped_but_illegal_now_with_other_mapped_legal, 0);
        // Round 2 is unrecorded, so round 1 answers two rounds away.
        assert_eq!(drops.bucket_neighbour, epoch.decisions);
        assert_eq!(drops.corpus_bucket_would_have_labelled, 0);
        assert_eq!(drops.dropped(), epoch.unlabelled);
        assert_eq!(report.epochs.len(), 1);
    }

    #[test]
    fn drop_counters_name_a_timing_window_that_is_too_narrow() {
        // Round 40's own bucket holds `H0AZ` only, while the state offers `buy_h06f`: the label
        // existed in the corpus, in a round this bucket does not rank.
        let orders = [(0, 0, "h06F"), (round_start_ms(40), 0, "H0AZ")];
        let (_, epoch) = drop_run(&orders, 40.0, &["noop", "buy_h06f", "advance"]);
        let drops = &epoch.label_drops;
        assert_eq!(epoch.labelled, 0);
        assert_eq!(drops.bucket_round, epoch.decisions);
        assert_eq!(drops.mapped_but_illegal_now, epoch.unlabelled);
        assert_eq!(
            drops.mapped_but_illegal_now_with_other_mapped_legal,
            epoch.unlabelled
        );
        assert_eq!(drops.mapped_but_illegal_now_without_any_mapped_legal, 0);
        // And the counter says the corpus-wide bucket would have labelled every one of them.
        assert_eq!(drops.corpus_bucket_would_have_labelled, epoch.unlabelled);
    }

    #[test]
    fn drop_counters_name_an_unmapped_bucket() {
        // Round 40's bucket holds one order the table has no action for, so no legality can save it.
        let orders = [(0, 0, "h06F"), (round_start_ms(40), 0, "A0IW")];
        let (_, epoch) = drop_run(&orders, 40.0, &["noop", "buy_h06f", "advance"]);
        let drops = &epoch.label_drops;
        assert_eq!(epoch.labelled, 0);
        assert_eq!(drops.bucket_without_mapped_order, epoch.unlabelled);
        assert_eq!(drops.mapped_but_illegal_now, 0);
        assert_eq!(drops.no_bucket, 0);
        assert_eq!(drops.dropped(), epoch.unlabelled);
    }

    #[test]
    fn a_round_the_corpus_never_reached_is_counted_as_the_corpus_bucket() {
        // Round 60 is outside both the corpus and the window, so the corpus-wide bucket answers and
        // no round-specific widening is implied.
        let (_, epoch) = drop_run(&[(0, 0, "h06F")], 60.0, &["noop", "advance"]);
        let drops = &epoch.label_drops;
        assert_eq!(drops.bucket_corpus, epoch.decisions);
        assert_eq!(drops.bucket_round, 0);
        assert_eq!(drops.bucket_neighbour, 0);
        assert_eq!(drops.no_bucket, 0, "the corpus bucket always exists");
        assert_eq!(drops.corpus_bucket_would_have_labelled, 0);
    }

    #[test]
    fn a_labelled_decision_is_not_counted_as_a_drop() {
        let (_, epoch) = drop_run(&[(0, 0, "h06F")], 1.0, &["noop", "buy_h06f", "advance"]);
        assert_eq!(epoch.labelled, epoch.decisions);
        assert_eq!(epoch.unlabelled, 0);
        let drops = &epoch.label_drops;
        assert_eq!(drops.dropped(), 0);
        assert_eq!(drops.bucket_round, epoch.decisions);
        assert!(drops.unlabelled_by_round.is_empty());
        // The denominator is counted for every decision, labelled or not, and nothing was refused.
        assert_eq!(
            drops.decisions_by_round,
            BTreeMap::from([(1, epoch.decisions)])
        );
        assert!(drops.illegal_orders_by_round.is_empty());
    }

    #[test]
    fn the_drop_report_names_the_order_and_the_round_it_was_refused_in() {
        // The corpus' round-1 bucket holds `h06F` twice and `H0AZ` once; the state is at round 2 and
        // affords neither. Round 2 is unrecorded, so the neighbour answers, and the refusals are
        // counted against the round the *decision* was played in -- which is the round whose state
        // the next core fix is read against.
        let orders = [(0, 0, "h06F"), (1_000, 0, "h06F"), (2_000, 0, "H0AZ")];
        let (_, epoch) = drop_run(&orders, 2.0, &["noop", "advance"]);
        let drops = &epoch.label_drops;
        assert_eq!(drops.mapped_but_illegal_now, epoch.unlabelled);
        assert_eq!(
            drops.decisions_by_round,
            BTreeMap::from([(2, epoch.decisions)]),
            "every decision sat in round 2"
        );
        assert_eq!(
            drops.illegal_orders_by_round,
            BTreeMap::from([(
                2,
                BTreeMap::from([
                    ("h06F".to_owned(), epoch.decisions),
                    ("H0AZ".to_owned(), epoch.decisions),
                ])
            )]),
            "each refused rawcode is counted once per dropped decision, not once per corpus order"
        );
    }

    #[test]
    fn an_unmapped_rawcode_is_never_listed_as_a_refused_order() {
        // `A0IW` has no action, so it is a corpus gap and not a state refusal: the bucket row counts
        // it and the refused-order row must stay empty rather than blame the shop for it.
        let (_, epoch) = drop_run(&[(0, 0, "h06F"), (1_000, 0, "A0IW")], 1.0, &["noop", "advance"]);
        let drops = &epoch.label_drops;
        assert_eq!(drops.mapped_but_illegal_now, epoch.unlabelled);
        assert_eq!(
            drops.illegal_orders_by_round,
            BTreeMap::from([(
                1,
                BTreeMap::from([("h06F".to_owned(), epoch.unlabelled)])
            )])
        );

        // A bucket with nothing mappable is the other row and leaves the refused-order row empty:
        // round 40's bucket holds `A0IW` alone, so the label was lost to the corpus, not to the state.
        let (_, unmapped_only) =
            drop_run(&[(0, 0, "h06F"), (round_start_ms(40), 0, "A0IW")], 40.0, &["noop", "advance"]);
        assert_eq!(unmapped_only.label_drops.bucket_without_mapped_order, unmapped_only.unlabelled);
        assert!(unmapped_only
            .label_drops
            .illegal_orders_by_round
            .is_empty());
    }

    #[test]
    fn an_epoch_sums_the_per_round_rows_across_its_episodes() {
        let timelines = corpus(&[(0, 0, "h06F"), (1_000, 0, "H0AZ")]);
        let config = BcConfig {
            epochs: 1,
            learning_rate: 2.0,
            seeds: vec![2000, 2001],
            max_steps: 16,
            max_decisions: 4,
            bucket_window: 2,
            weight_decay: 0.0,
            player: None,
            bucket_ranking: BucketRanking::Count,
            order_map: OrderMap::simulator(),
        };
        let mut policy = LinearSoftmaxPolicy::new();
        let report = train_bc(&mut policy, &timelines, &config, |_seed| {
            ScriptSim::with_legal(2.0, &["noop", "advance"])
        })
        .expect("BC run");
        let epoch = &report.epochs[0];
        let drops = &epoch.label_drops;
        assert_eq!(drops.decisions_by_round.get(&2), Some(&epoch.decisions));
        assert_eq!(
            drops.illegal_orders_by_round[&2].get("h06F"),
            Some(&epoch.unlabelled),
            "one entry per dropped decision across both seeds"
        );
        assert_eq!(drops.illegal_orders_by_round[&2].get("H0AZ"), Some(&epoch.unlabelled));
    }

    #[test]
    fn the_round_summary_names_the_rate_and_the_refused_orders() {
        let drops = LabelDropReport {
            unlabelled_by_round: BTreeMap::from([(2, 61), (3, 51)]),
            decisions_by_round: BTreeMap::from([(1, 60), (2, 63), (3, 54)]),
            illegal_orders_by_round: BTreeMap::from([
                (
                    2,
                    BTreeMap::from([
                        ("h06F".to_owned(), 39),
                        ("R00F".to_owned(), 50),
                        ("h0AX".to_owned(), 29),
                    ]),
                ),
                (
                    3,
                    BTreeMap::from([("h06F".to_owned(), 44), ("R00F".to_owned(), 46)]),
                ),
            ]),
            ..LabelDropReport::default()
        };
        // Counted per dropped decision and ordered by how many decisions hit the rawcode, then by
        // rawcode, so two runs of the same corpus print the same line.
        assert_eq!(
            drops.round_summary(),
            "r2=61/63 [R00Fx50 h06Fx39 h0AXx29] r3=51/54 [R00Fx46 h06Fx44]"
        );
    }

    #[test]
    fn a_round_summary_without_a_denominator_or_a_refusal_still_prints() {
        let drops = LabelDropReport {
            unlabelled_by_round: BTreeMap::from([(5, 2), (6, 1)]),
            decisions_by_round: BTreeMap::from([(6, 9)]),
            ..LabelDropReport::default()
        };
        assert_eq!(drops.round_summary(), "r5=2/2 r6=1/9");
        assert_eq!(LabelDropReport::default().round_summary(), "");
    }

    // ---- extended ability orders, fusions, traits, and soft-label distributions ---------------

    #[test]
    fn extended_ability_orders_are_disjoint_and_supported_by_the_simulator() {
        let existing = OrderMap::simulator_with_all_orders();
        for (ability, action) in EXTENDED_ABILITY_ORDERS {
            assert_eq!(
                existing.lookup(ability),
                None,
                "{ability} in EXTENDED_ABILITY_ORDERS must not duplicate an existing table row"
            );
            let probe = if *action == "open_bundle:" {
                "open_bundle:A14A".to_owned()
            } else if action.ends_with(':') {
                format!("{action}1")
            } else if action.contains('*') {
                action.replace('*', "0.0")
            } else {
                (*action).to_owned()
            };
            assert!(
                crate::action_supported(&probe),
                "{ability} -> {action} (probe {probe}) is not supported by the learner"
            );
            assert!(
                token_matches(action, &probe),
                "{ability} -> {action} must match its own probe token {probe}"
            );
        }
    }

    #[test]
    fn simulator_full_maps_fusions_traits_and_extended_abilities_to_exact_mask_tokens() {
        let map = OrderMap::simulator_full(
            vec!["A00D".to_owned(), "A005".to_owned()],
            vec!["A0BS".to_owned(), "A0RN".to_owned(), "A0VO".to_owned()],
        );
        // Existing tables remain untouched.
        assert_eq!(OrderMap::simulator().len(), SIMULATOR_ORDERS.len());
        assert_eq!(
            OrderMap::simulator_with_abilities().len(),
            SIMULATOR_ORDERS.len() + ABILITY_ORDERS.len()
        );
        assert_eq!(
            OrderMap::simulator_with_unit_orders().len(),
            SIMULATOR_ORDERS.len() + UNIT_ORDERS.len()
        );
        assert_eq!(
            OrderMap::simulator_with_all_orders().len(),
            SIMULATOR_ORDERS.len() + ABILITY_ORDERS.len() + UNIT_ORDERS.len()
        );

        // Fusion ability matches `fuse:<ability>` exactly.
        assert_eq!(map.lookup("A00D").as_deref(), Some("fuse:A00D"));
        assert!(map.order_matches("A00D", "fuse:A00D"));
        assert!(!map.order_matches("A00D", "fuse:A005"));
        assert!(map.action_is_reachable("fuse:A00D"));

        // Trait ability matches `trait:<spell>@<uid>` (exact `mask.rs` format).
        assert_eq!(map.lookup("A0BS").as_deref(), Some("trait:A0BS@*"));
        assert!(map.order_matches("A0BS", "trait:A0BS@7"));
        assert!(map.order_matches("A0BS", "trait:A0BS@42"));
        assert!(!map.order_matches("A0BS", "trait:A0BS@"));
        assert!(!map.order_matches("A0BS", "trait:A0BS"));
        assert!(!map.order_matches("A0BS", "trait:A0RN@7"));
        assert!(map.action_is_reachable("trait:A0BS@7"));

        // Dedicated extended ability `A0VO -> ascend` is preserved even when `A0VO` also appears in
        // `trait_abilities`.
        assert_eq!(map.lookup("A0VO").as_deref(), Some("ascend"));
        assert!(map.order_matches("A0VO", "ascend"));

        // Extended abilities match their exact `mask.rs` tokens.
        assert!(map.order_matches("A081", "kc_cast:A081:-4960.0:5632.0"));
        assert!(map.order_matches("A07W", "kc_cast:A07W:-4960.0:5632.0"));
        assert!(map.order_matches("A07T", "kc_cast:A07T:-4960.0:5632.0"));
        assert!(map.order_matches("A0UY", "kc_cast:A0UY"));
        assert!(!map.order_matches("A081", "kc_cast:A081"));
        assert!(map.order_matches("A07Y", "warehouse:store:11"));
        assert!(map.order_matches("A0TJ", "warehouse:take:11"));
        assert!(map.order_matches("A0YE", "reroll:3"));
        assert!(map.order_matches("A0YZ", "isekai_reroll:3"));
        assert!(map.order_matches("A0J2", "alchemy:5"));
        assert!(map.order_matches("A149", "open_bundle:A14A"));
        assert!(map.order_matches("A14A", "open_bundle:A14A"));
        assert!(map.order_matches("AG21", "unique_dig"));
        assert!(map.order_matches("A0DB", "exchange:A0DB"));
        assert!(map.order_matches("A0PE", "fortune"));
        assert_eq!(map.lookup("A0P5"), None);
        assert!(map.order_matches("A095", "kc_cast:A095:-4960.0:5632.0"));
        assert!(map.order_matches("A07X", "kc_cast:A07X:-4960.0:5632.0"));
        assert!(map.order_matches("A0K9", "combine_token"));
        assert!(map.order_matches("A0KP", "convert_dig"));
        assert!(map.order_matches("A0KA", "bundle_gold"));
        for item in ["AI11", "AI12", "AI16", "AI17", "AI21"] {
            let token = format!("use_item:{item}");
            assert!(map.order_matches(item, &token));
            assert!(map.action_is_reachable(&token));
        }
        for lab in ["Rhra", "Rhfc", "Rhgb", "Rhpt"] {
            let token = format!("research:{lab}");
            assert_eq!(map.lookup(lab).as_deref(), Some(token.as_str()));
            assert!(map.order_matches(lab, &token));
            assert!(map.action_is_reachable(&token));
            assert!(crate::action_supported(&token));
        }
    }

    #[test]
    fn soft_distribution_shares_normalized_mass_across_matching_legal_actions() {
        // Round 1 has 9 clicks on `h06F` and 1 click on `H0AZ`, plus an unmapped `A0IW`.
        let mut orders = Vec::new();
        for i in 0..9 {
            orders.push((i * 100, 0, "h06F"));
        }
        orders.push((1_000, 0, "H0AZ"));
        orders.push((1_100, 0, "A0IW"));
        let timelines = corpus(&orders);
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let map = OrderMap::simulator();
        let legal = vec![
            ActionId::from("advance"),
            ActionId::from("buy_h06f"),
            ActionId::from("buy_h0az"),
            ActionId::from("noop"),
        ];

        // power = 1.0 -> 9/10 and 1/10.
        let dist = buckets
            .soft_distribution(1, &map, &legal, 3, 1.0)
            .expect("soft distribution");
        assert_eq!(dist.len(), 2);
        assert_eq!(dist[0].0, 1);
        assert_eq!(dist[1].0, 2);
        assert!((dist[0].1 - 0.9).abs() < 1e-6, "got {:?}", dist);
        assert!((dist[1].1 - 0.1).abs() < 1e-6, "got {:?}", dist);
        let sum: f32 = dist.iter().map(|(_, p)| *p).sum();
        assert!((sum - 1.0).abs() < 1e-6, "sum={sum}");

        // power = 0.5 -> sqrt(9) = 3 vs sqrt(1) = 1 -> 0.75 and 0.25.
        let tempered = buckets
            .soft_distribution(1, &map, &legal, 3, 0.5)
            .expect("tempered distribution");
        assert!((tempered[0].1 - 0.75).abs() < 1e-6, "got {:?}", tempered);
        assert!((tempered[1].1 - 0.25).abs() < 1e-6, "got {:?}", tempered);

        // power = 0.0 -> uniform 0.5 / 0.5 over distinct matching orders.
        let uniform = buckets
            .soft_distribution(1, &map, &legal, 3, 0.0)
            .expect("uniform distribution");
        assert!((uniform[0].1 - 0.5).abs() < 1e-6, "got {:?}", uniform);
        assert!((uniform[1].1 - 0.5).abs() < 1e-6, "got {:?}", uniform);

        // Nothing legal -> None.
        let only_advance = vec![ActionId::from("advance"), ActionId::from("noop")];
        assert_eq!(
            buckets.soft_distribution(1, &map, &only_advance, 3, 1.0),
            None
        );
    }

    #[test]
    fn soft_distribution_splits_wildcard_weight_evenly_across_matching_uids() {
        // Equal counts (10 each) for `h06F` (1 legal token) and `A07Y` (`warehouse:store:` matching
        // 5 legal units): `buy_h06f` must get 0.5 and each of the 5 store tokens must get 0.1.
        let mut orders = Vec::new();
        for i in 0..10 {
            orders.push((i * 100, 0, "h06F"));
        }
        let abilities: Vec<ReplayOrder> = (0..10)
            .map(|i| ReplayOrder {
                time_ms: i * 100 + 50,
                player_id: 0,
                order: "A07Y".to_owned(),
            })
            .collect();
        let timelines = vec![corpus(&orders)[0].clone().with_abilities(abilities)];
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let map = OrderMap::simulator_full(Vec::new(), Vec::new());

        let legal = vec![
            ActionId::from("advance"),
            ActionId::from("warehouse:store:1"),
            ActionId::from("warehouse:store:2"),
            ActionId::from("warehouse:store:3"),
            ActionId::from("warehouse:store:4"),
            ActionId::from("warehouse:store:5"),
            ActionId::from("buy_h06f"),
        ];
        let dist = buckets
            .soft_distribution(1, &map, &legal, 3, 1.0)
            .expect("wildcard split distribution");
        assert_eq!(dist.len(), 6);
        // Sorted by legal index: indices 1..=5 each get 0.1, index 6 gets 0.5.
        for &(idx, prob) in &dist[..5] {
            assert!((1..=5).contains(&idx));
            assert!((prob - 0.1).abs() < 1e-6, "idx {idx} prob {prob}");
        }
        assert_eq!(dist[5].0, 6);
        assert!((dist[5].1 - 0.5).abs() < 1e-6, "shop prob {}", dist[5].1);
        let sum: f32 = dist.iter().map(|(_, p)| *p).sum();
        assert!((sum - 1.0).abs() < 1e-6, "sum={sum}");
    }

    #[test]
    fn soft_distribution_gives_primary_tier_strict_precedence_over_movement() {
        // 20 movement clicks (`smart:entry`) vs 1 purchase (`h06F`) in round 1.
        let timelines = vec![ReplayTimeline::from_orders(
            "fixture",
            vec![ReplayOrder {
                time_ms: 1_000,
                player_id: 0,
                order: "h06F".to_owned(),
            }],
        )
        .with_army_orders(
            (0..20)
                .map(|i| ReplayOrder {
                    time_ms: i * 100,
                    player_id: 0,
                    order: "smart:entry".to_owned(),
                })
                .collect(),
        )];
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let map = OrderMap::simulator_with_all_orders();

        // When both primary and movement are legal, ONLY primary gets mass.
        let both = vec![
            ActionId::from("move:1:entry"),
            ActionId::from("move:2:entry"),
            ActionId::from("buy_h06f"),
        ];
        let dist_both = buckets
            .soft_distribution(1, &map, &both, 3, 1.0)
            .expect("primary wins");
        assert_eq!(dist_both, vec![(2, 1.0f32)]);

        // When zero primary orders are legal, movement splits evenly across matching units.
        let move_only = vec![
            ActionId::from("advance"),
            ActionId::from("move:1:entry"),
            ActionId::from("move:2:entry"),
        ];
        let dist_move = buckets
            .soft_distribution(1, &map, &move_only, 3, 1.0)
            .expect("movement fallback");
        assert_eq!(dist_move.len(), 2);
        assert_eq!(dist_move[0].0, 1);
        assert_eq!(dist_move[1].0, 2);
        assert!((dist_move[0].1 - 0.5).abs() < 1e-6);
        assert!((dist_move[1].1 - 0.5).abs() < 1e-6);
    }

    #[test]
    fn soft_distribution_and_stats_cover_fusions_and_traits() {
        let timelines = vec![ReplayTimeline::from_orders("fixture", Vec::new()).with_abilities(
            vec![
                ReplayOrder {
                    time_ms: 1_000,
                    player_id: 0,
                    order: "A00D".to_owned(),
                },
                ReplayOrder {
                    time_ms: 2_000,
                    player_id: 0,
                    order: "A00D".to_owned(),
                },
                ReplayOrder {
                    time_ms: 3_000,
                    player_id: 0,
                    order: "A0BS".to_owned(),
                },
                ReplayOrder {
                    time_ms: 4_000,
                    player_id: 0,
                    order: "ZZZZ".to_owned(),
                },
            ],
        )];
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let map = OrderMap::simulator_full(vec!["A00D".to_owned()], vec!["A0BS".to_owned()]);

        let stats = buckets.matched_order_stats(&map);
        assert_eq!(
            stats,
            MatchedOrderStats {
                mapped_distinct: 2,
                mapped_events: 3,
                unmapped_distinct: 1,
                unmapped_events: 1,
                fusion_distinct: 1,
                fusion_events: 2,
                trait_distinct: 1,
                trait_events: 1,
                ..MatchedOrderStats::default()
            }
        );

        let legal = vec![
            ActionId::from("advance"),
            ActionId::from("fuse:A00D"),
            ActionId::from("trait:A0BS@3"),
            ActionId::from("trait:A0BS@9"),
        ];
        // A00D has count 2 (weight 2), A0BS has count 1 (weight 1 split across 2 uids = 0.5 each).
        // Total = 3 -> fuse:A00D = 2/3, trait:A0BS@3 = 1/6, trait:A0BS@9 = 1/6.
        let dist = buckets
            .soft_distribution(1, &map, &legal, 3, 1.0)
            .expect("fusion + trait distribution");
        assert_eq!(dist.len(), 3);
        assert_eq!(dist[0].0, 1);
        assert_eq!(dist[1].0, 2);
        assert_eq!(dist[2].0, 3);
        assert!((dist[0].1 - (2.0 / 3.0)).abs() < 1e-6, "got {:?}", dist);
        assert!((dist[1].1 - (1.0 / 6.0)).abs() < 1e-6, "got {:?}", dist);
        assert!((dist[2].1 - (1.0 / 6.0)).abs() < 1e-6, "got {:?}", dist);
        let sum: f32 = dist.iter().map(|(_, p)| *p).sum();
        assert!((sum - 1.0).abs() < 1e-6, "sum={sum}");

        // Corpus fallback when querying a round far past recorded rounds.
        let fallback = buckets
            .soft_distribution(60, &map, &legal, 2, 1.0)
            .expect("corpus fallback");
        assert_eq!(fallback, dist);
    }

    #[test]
    fn simulator_full_maps_fusions_traits_and_extended_abilities_on_nightmare_corpus() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("replays/nightmare_isekai_clears");
        if !dir.is_dir() {
            return;
        }
        let Ok(map_data) = or_ordr_core::episode::MapData::global() else {
            return;
        };
        let fusion_abilities: Vec<String> = map_data
            .recipes
            .iter()
            .chain(map_data.gated_recipes.iter())
            .map(|(ab, _)| ab.clone())
            .collect();
        let trait_abilities: Vec<String> = map_data
            .traits
            .spells()
            .map(str::to_owned)
            .chain(
                or_ordr_core::item_flags::NV_TRAITS
                    .iter()
                    .map(|t| t.spell.to_owned()),
            )
            .chain(
                or_ordr_core::traits::SUPPORTED_TRAITS
                    .iter()
                    .map(|t| t.spell.to_owned()),
            )
            .collect();

        let base_map = OrderMap::simulator_with_all_orders();
        let full_map = OrderMap::simulator_full(fusion_abilities, trait_abilities);

        let files = replay_probe::timeline::replay_files(&dir).expect("corpus directory");
        let mut timelines = Vec::new();
        for file in files {
            let Ok(raw) = replay_probe::timeline::parse_file(&file) else {
                continue;
            };
            let orders: Vec<ReplayOrder> = raw
                .events
                .iter()
                .filter(|event| event.is_rawcode())
                .map(|event| ReplayOrder {
                    time_ms: event.time_ms,
                    player_id: event.player_id,
                    order: event.order.clone(),
                })
                .collect();
            let mut abilities: Vec<ReplayOrder> = raw
                .ability_orders()
                .into_iter()
                .chain(raw.trigger_orders())
                .map(|(time_ms, player_id, order)| ReplayOrder {
                    time_ms,
                    player_id,
                    order,
                })
                .collect();
            abilities.sort_by_key(|row| row.time_ms);
            timelines.push(
                ReplayTimeline::from_orders(file.display().to_string(), orders)
                    .with_abilities(abilities),
            );
        }
        if timelines.is_empty() {
            return;
        }

        // Measure across all slots (raw ability channel census) and clearer-slot buckets.
        let clearer_buckets = TimelineBuckets::from_timelines(&timelines, None);
        let base_stats = clearer_buckets.matched_order_stats(&base_map);
        let full_stats = clearer_buckets.matched_order_stats(&full_map);

        let mut ext_distinct = 0usize;
        let mut ext_events = 0usize;
        for (order, count) in &clearer_buckets.global.ranked {
            if EXTENDED_ABILITY_ORDERS
                .iter()
                .any(|(ab, _)| ab == &order.as_str())
            {
                ext_distinct += 1;
                ext_events += *count;
            }
        }
        println!(
            "nightmare corpus (clearer slot, {} replays): base mapped={}/{} -> full mapped={}/{} \
             (fusions: {} ids / {} events, traits: {} ids / {} events, extended: {} ids / {} events, \
             unmapped: {} ids / {} events)",
            clearer_buckets.replays,
            base_stats.mapped_distinct,
            base_stats.mapped_events,
            full_stats.mapped_distinct,
            full_stats.mapped_events,
            full_stats.fusion_distinct,
            full_stats.fusion_events,
            full_stats.trait_distinct,
            full_stats.trait_events,
            ext_distinct,
            ext_events,
            full_stats.unmapped_distinct,
            full_stats.unmapped_events,
        );

        // Also count across ALL players' ability presses (matching §12.4's all-slot press census).
        let mut all_press_counts: BTreeMap<String, usize> = BTreeMap::new();
        for timeline in &timelines {
            for ab in &timeline.abilities {
                *all_press_counts.entry(ab.order.clone()).or_insert(0) += 1;
            }
        }
        let (mut all_fusion_ids, mut all_fusion_ev) = (0usize, 0usize);
        let (mut all_trait_ids, mut all_trait_ev) = (0usize, 0usize);
        let (mut all_ext_ids, mut all_ext_ev) = (0usize, 0usize);
        let (mut all_base_ab_ids, mut all_base_ab_ev) = (0usize, 0usize);
        for (ab, count) in &all_press_counts {
            if ABILITY_ORDERS.iter().any(|(id, _)| id == &ab.as_str()) {
                all_base_ab_ids += 1;
                all_base_ab_ev += *count;
            } else if EXTENDED_ABILITY_ORDERS
                .iter()
                .any(|(id, _)| id == &ab.as_str())
            {
                all_ext_ids += 1;
                all_ext_ev += *count;
            } else if let Some(mapped) = full_map.lookup(ab) {
                if mapped.starts_with("fuse:") {
                    all_fusion_ids += 1;
                    all_fusion_ev += *count;
                } else if mapped.starts_with("trait:") {
                    all_trait_ids += 1;
                    all_trait_ev += *count;
                }
            }
        }
        println!(
            "nightmare corpus (all slots, ability presses): base_ability={} ids/{} presses, \
             extended={} ids/{} presses, fusions={} ids/{} presses, traits={} ids/{} presses",
            all_base_ab_ids,
            all_base_ab_ev,
            all_ext_ids,
            all_ext_ev,
            all_fusion_ids,
            all_fusion_ev,
            all_trait_ids,
            all_trait_ev,
        );

        assert!(
            full_stats.mapped_distinct > base_stats.mapped_distinct,
            "simulator_full must map strictly more distinct orders than simulator_with_all_orders"
        );
        assert!(
            full_stats.mapped_events > base_stats.mapped_events,
            "simulator_full must map strictly more events than simulator_with_all_orders"
        );
        assert!(full_stats.fusion_distinct > 0, "corpus must map fusion abilities");
        assert!(full_stats.tr_distinct > 0, "corpus must map TR01..TR30 fusions");
        assert!(full_stats.im_distinct > 0, "corpus must map IM01..IM12 fusions");
        assert!(full_stats.et_distinct > 0, "corpus must map ET01..ET12 fusions");
        assert!(full_stats.if_distinct > 0, "corpus must map IF01..IF06 fusions");
        assert!(full_stats.yy_distinct > 0, "corpus must map YY01..YY25 fusions");
        assert!(full_stats.navi_distinct > 0, "corpus must map BlzSync NAVI_*IDX navigations");
        assert!(ext_distinct > 0, "corpus must map extended abilities");

        // Every single `OCF_CHAT_FUSIONS` recipe rawcode must map under `simulator_full` to `fuse:<id>`,
        // and every `SYNC_ORDERS` row must map to a valid simulator action token.
        for (chat, recipe) in replay_probe::timeline::OCF_CHAT_FUSIONS {
            assert_eq!(
                full_map.lookup(recipe).as_deref(),
                Some(format!("fuse:{recipe}").as_str()),
                "ocF chat {chat:?} -> {recipe} must map to fuse:{recipe}"
            );
        }
        for (sync_key, expected_token) in SYNC_ORDERS {
            assert_eq!(
                full_map.lookup(sync_key).as_deref(),
                Some(*expected_token),
                "BlzSync {sync_key} must map to {expected_token}"
            );
            assert!(
                crate::action_supported(expected_token),
                "SYNC_ORDERS token {expected_token} must be supported by EpisodeEnv"
            );
        }
    }

    #[test]
    fn soft_primary_or_advance_reserves_advance_mass_and_never_falls_back_to_movement() {
        let timelines = vec![ReplayTimeline::from_orders(
            "fixture",
            vec![
                ReplayOrder {
                    time_ms: 1_000,
                    player_id: 0,
                    order: "h06F".to_owned(),
                },
                ReplayOrder {
                    time_ms: 1_100,
                    player_id: 0,
                    order: "h06F".to_owned(),
                },
                ReplayOrder {
                    time_ms: 1_200,
                    player_id: 0,
                    order: "h06F".to_owned(),
                },
                ReplayOrder {
                    time_ms: 1_300,
                    player_id: 0,
                    order: "H0AZ".to_owned(),
                },
            ],
        )
        .with_army_orders(vec![
            ReplayOrder {
                time_ms: 1_500,
                player_id: 0,
                order: "holdposition".to_owned(),
            },
            ReplayOrder {
                time_ms: 1_600,
                player_id: 0,
                order: "smart:entry".to_owned(),
            },
        ])];
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let map = OrderMap::simulator_with_all_orders();

        // When primary actions are legal (and no urgent wisp/chest action is open), movement is
        // ignored, primary weights (0.75, 0.25) are scaled by (1.0 - 0.01) = 0.99, and "advance"
        // receives `DEFAULT_ADVANCE_RESERVE` (0.01).
        let legal_with_primary = vec![
            ActionId::from("advance"),
            ActionId::from("buy_h06f"),
            ActionId::from("buy_h0az"),
            ActionId::from("stop:1"),
            ActionId::from("move:1:entry"),
        ];
        let dist = buckets
            .soft_primary_or_advance(
                1,
                &map,
                &legal_with_primary,
                3,
                1.0,
                DEFAULT_ADVANCE_RESERVE,
            )
            .expect("primary with advance reserve");
        assert_eq!(dist.len(), 3, "stop:1 and move:1:entry must get zero mass: {dist:?}");
        assert_eq!(dist[0].0, 0);
        assert!((dist[0].1 - 0.01).abs() < 1e-6, "got {dist:?}");
        assert_eq!(dist[1].0, 1);
        assert!((dist[1].1 - 0.75 * 0.99).abs() < 1e-6, "got {dist:?}");
        assert_eq!(dist[2].0, 2);
        assert!((dist[2].1 - 0.25 * 0.99).abs() < 1e-6, "got {dist:?}");
        let sum: f32 = dist.iter().map(|(_, p)| *p).sum();
        assert!((sum - 1.0).abs() < 1e-6, "sum={sum}");

        // When zero primary actions and zero instant-value actions are legal (spending is done for
        // the round), it NEVER falls back to `OrderTier::Movement` (`stop:1` / `move:1:entry`); it
        // labels pure `"advance"`.
        let exhausted_primary = vec![
            ActionId::from("noop"),
            ActionId::from("stop:1"),
            ActionId::from("move:1:entry"),
            ActionId::from("advance"),
        ];
        let adv_only = buckets
            .soft_primary_or_advance(
                1,
                &map,
                &exhausted_primary,
                3,
                1.0,
                DEFAULT_ADVANCE_RESERVE,
            )
            .expect("advance when primary exhausted");
        assert_eq!(adv_only, vec![(3, 1.0f32)]);
    }

    #[test]
    fn soft_primary_or_advance_never_labels_advance_with_open_wisp_or_fusions_and_filters_empty_research()
    {
        let timelines = vec![ReplayTimeline::from_orders(
            "fixture",
            vec![
                ReplayOrder {
                    time_ms: 1_000,
                    player_id: 0,
                    order: "h06F".to_owned(),
                },
                ReplayOrder {
                    time_ms: 1_200,
                    player_id: 0,
                    order: "R015".to_owned(),
                },
            ],
        )];
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let map = OrderMap::simulator_with_all_orders();

        // 1. When an urgent open action (`open_wisp`, `open_evolution`, `select_wisp:*`,
        // `open_chest`) is legal alongside a matched primary action, `"advance"` gets 0.0 mass.
        for urgent in ["open_wisp", "open_evolution", "select_wisp:h06A", "open_chest"] {
            let legal = vec![
                ActionId::from("advance"),
                ActionId::from("buy_h06f"),
                ActionId::from(urgent),
            ];
            let dist = buckets
                .soft_primary_or_advance(1, &map, &legal, 3, 1.0, DEFAULT_ADVANCE_RESERVE)
                .expect("primary with urgent open");
            assert_eq!(
                dist,
                vec![(1, 1.0f32)],
                "advance must receive 0.0 mass while {urgent} is legal: {dist:?}"
            );
        }

        // 2. When NO replay order matches `legal`, `open_wisp` is labelled directly (1.0) instead
        // of falling back to `"advance"`.
        let with_open_wisp = vec![
            ActionId::from("advance"),
            ActionId::from("open_wisp"),
            ActionId::from("stop:1"),
        ];
        assert_eq!(
            buckets.soft_primary_or_advance(
                1,
                &map,
                &with_open_wisp,
                3,
                1.0,
                DEFAULT_ADVANCE_RESERVE
            ),
            Some(vec![(1, 1.0f32)])
        );

        // 3. When NO replay order matches `legal` and any instant-value wisp/chest/item/fusion/
        // mission action is legal (without `open_wisp`), returns `None` — NEVER pure `"advance"`.
        for instant in [
            "open_evolution",
            "open_chest",
            "open_e017",
            "open_e016",
            "open_e019",
            "open_e015",
            "select_wisp:h06A",
            "fuse:A005",
            "mission:Q001",
        ] {
            let legal = vec![
                ActionId::from("advance"),
                ActionId::from(instant),
                ActionId::from("noop"),
            ];
            assert_eq!(
                buckets.soft_primary_or_advance(1, &map, &legal, 3, 1.0, DEFAULT_ADVANCE_RESERVE),
                None,
                "must NOT label advance while {instant} is still legal"
            );
        }

        // 4. `soft_primary_or_advance_obs` skips `research:R015` when the army owns 0 units
        // benefiting from R015, and matches it when `h05B` is owned.
        let legal_research = vec![ActionId::from("advance"), ActionId::from("research:R015")];
        let empty_army_obs = Observation {
            round: 1.0,
            army: vec!["h001".to_owned()],
            ..Observation::default()
        };
        assert_eq!(
            buckets.soft_primary_or_advance_obs(
                &empty_army_obs,
                &map,
                &legal_research,
                3,
                1.0,
                DEFAULT_ADVANCE_RESERVE,
            ),
            Some(vec![(0, 1.0f32)]),
            "useless research:R015 must be filtered when army has 0 affected units"
        );
        let affected_army_obs = Observation {
            round: 1.0,
            army: vec!["h05B".to_owned()],
            ..Observation::default()
        };
        let matched = buckets
            .soft_primary_or_advance_obs(
                &affected_army_obs,
                &map,
                &legal_research,
                3,
                1.0,
                DEFAULT_ADVANCE_RESERVE,
            )
            .expect("R015 must match when h05B is in army");
        assert_eq!(matched.len(), 2);
        assert_eq!(matched[0].0, 0);
        assert!((matched[0].1 - 0.01).abs() < 1e-6);
        assert_eq!(matched[1].0, 1);
        assert!((matched[1].1 - 0.99).abs() < 1e-6);
    }

    #[test]
    fn soft_primary_or_advance_obs_skips_warehouse_while_keeping_real_primaries_and_non_obs_unchanged()
    {
        let timelines = vec![ReplayTimeline::from_orders(
            "fixture",
            vec![
                ReplayOrder {
                    time_ms: 1_000,
                    player_id: 0,
                    order: "h06F".to_owned(),
                },
                ReplayOrder {
                    time_ms: 1_100,
                    player_id: 0,
                    order: "A005".to_owned(),
                },
            ],
        )
        .with_abilities(vec![
            ReplayOrder {
                time_ms: 1_200,
                player_id: 0,
                order: "A07Y".to_owned(),
            },
            ReplayOrder {
                time_ms: 1_250,
                player_id: 0,
                order: "A07Y".to_owned(),
            },
            ReplayOrder {
                time_ms: 1_300,
                player_id: 0,
                order: "A0TJ".to_owned(),
            },
            ReplayOrder {
                time_ms: 1_350,
                player_id: 0,
                order: "A0AO".to_owned(),
            },
        ])];
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let mut map = OrderMap::simulator_with_all_orders();
        map.extend_with_fusions_and_traits(["A005".to_owned()], std::iter::empty());
        map.insert("A0AO", "warehouse:ao_toggle");

        let obs = Observation {
            round: 1.0,
            ..Observation::default()
        };

        // 1. With real primary actions (`buy_h06f`, `fuse:A005`) alongside warehouse actions,
        // `soft_primary_or_advance_obs` assigns ZERO mass to `warehouse:*` and keeps all primary
        // mass on `buy_h06f` and `fuse:A005` (+ advance reserve).
        let legal_mixed = vec![
            ActionId::from("advance"),
            ActionId::from("buy_h06f"),
            ActionId::from("fuse:A005"),
            ActionId::from("warehouse:store:1"),
            ActionId::from("warehouse:take:2"),
            ActionId::from("warehouse:ao_toggle"),
        ];
        let obs_dist = buckets
            .soft_primary_or_advance_obs(&obs, &map, &legal_mixed, 3, 1.0, DEFAULT_ADVANCE_RESERVE)
            .expect("obs dist with real primaries");
        assert_eq!(
            obs_dist.len(),
            3,
            "warehouse actions must get 0 mass under soft_primary_or_advance_obs: {obs_dist:?}"
        );
        assert_eq!(obs_dist[0].0, 0);
        assert!((obs_dist[0].1 - 0.01).abs() < 1e-6);
        assert_eq!(obs_dist[1].0, 1);
        assert!((obs_dist[1].1 - 0.5 * 0.99).abs() < 1e-6);
        assert_eq!(obs_dist[2].0, 2);
        assert!((obs_dist[2].1 - 0.5 * 0.99).abs() < 1e-6);

        // 2. When ONLY warehouse actions + `advance` are legal, `soft_primary_or_advance_obs`
        // skips the warehouse orders and falls back cleanly to pure `"advance"`.
        let legal_wh_only = vec![
            ActionId::from("advance"),
            ActionId::from("warehouse:store:1"),
            ActionId::from("warehouse:take:2"),
            ActionId::from("warehouse:ao_toggle"),
        ];
        assert_eq!(
            buckets.soft_primary_or_advance_obs(
                &obs,
                &map,
                &legal_wh_only,
                3,
                1.0,
                DEFAULT_ADVANCE_RESERVE,
            ),
            Some(vec![(0, 1.0f32)]),
            "warehouse-only legal set must fall back to advance under _obs"
        );

        // 3. Non-obs `soft_primary_or_advance` stays unchanged and still matches `warehouse:*`.
        let non_obs_dist = buckets
            .soft_primary_or_advance(1, &map, &legal_wh_only, 3, 1.0, DEFAULT_ADVANCE_RESERVE)
            .expect("non-obs dist still matches warehouse orders");
        assert_eq!(
            non_obs_dist.len(),
            4,
            "non-obs soft_primary_or_advance must keep matching warehouse actions: {non_obs_dist:?}"
        );
        assert!(non_obs_dist.iter().any(|&(idx, p)| idx == 1 && p > 0.0));
        assert!(non_obs_dist.iter().any(|&(idx, p)| idx == 2 && p > 0.0));
        assert!(non_obs_dist.iter().any(|&(idx, p)| idx == 3 && p > 0.0));
    }

    #[test]
    fn soft_primary_or_advance_obs_skips_alchemy_while_keeping_real_primaries_and_non_obs_unchanged()
    {
        let timelines = vec![ReplayTimeline::from_orders(
            "fixture",
            vec![
                ReplayOrder {
                    time_ms: 1_000,
                    player_id: 0,
                    order: "h06F".to_owned(),
                },
                ReplayOrder {
                    time_ms: 1_100,
                    player_id: 0,
                    order: "A005".to_owned(),
                },
            ],
        )
        .with_abilities(vec![
            ReplayOrder {
                time_ms: 1_200,
                player_id: 0,
                order: "A0J2".to_owned(),
            },
            ReplayOrder {
                time_ms: 1_250,
                player_id: 0,
                order: "A0J2".to_owned(),
            },
        ])];
        let buckets = TimelineBuckets::from_timelines(&timelines, None);
        let mut map = OrderMap::simulator_with_all_orders();
        map.extend_with_fusions_and_traits(["A005".to_owned()], std::iter::empty());

        let obs = Observation {
            round: 1.0,
            ..Observation::default()
        };

        // 1. With real primary actions (`buy_h06f`, `fuse:A005`) alongside `alchemy:*`,
        // `soft_primary_or_advance_obs` assigns ZERO mass to `alchemy:*` and keeps all primary
        // mass on `buy_h06f` and `fuse:A005` (+ advance reserve).
        let legal_mixed = vec![
            ActionId::from("advance"),
            ActionId::from("buy_h06f"),
            ActionId::from("fuse:A005"),
            ActionId::from("alchemy:7"),
            ActionId::from("alchemy:12"),
        ];
        let obs_dist = buckets
            .soft_primary_or_advance_obs(&obs, &map, &legal_mixed, 3, 1.0, DEFAULT_ADVANCE_RESERVE)
            .expect("obs dist with real primaries");
        assert_eq!(
            obs_dist.len(),
            3,
            "alchemy actions must get 0 mass under soft_primary_or_advance_obs: {obs_dist:?}"
        );
        assert_eq!(obs_dist[0].0, 0);
        assert!((obs_dist[0].1 - 0.01).abs() < 1e-6);
        assert_eq!(obs_dist[1].0, 1);
        assert!((obs_dist[1].1 - 0.5 * 0.99).abs() < 1e-6);
        assert_eq!(obs_dist[2].0, 2);
        assert!((obs_dist[2].1 - 0.5 * 0.99).abs() < 1e-6);

        // 2. When ONLY `alchemy:*` + `advance` are legal, `soft_primary_or_advance_obs` skips
        // `alchemy:*` and falls back cleanly to pure `"advance"`.
        let legal_alchemy_only = vec![
            ActionId::from("advance"),
            ActionId::from("alchemy:7"),
            ActionId::from("alchemy:12"),
        ];
        assert_eq!(
            buckets.soft_primary_or_advance_obs(
                &obs,
                &map,
                &legal_alchemy_only,
                3,
                1.0,
                DEFAULT_ADVANCE_RESERVE,
            ),
            Some(vec![(0, 1.0f32)]),
            "alchemy-only legal set must fall back to advance under _obs"
        );

        // 3. Non-obs `soft_primary_or_advance` stays unchanged and still matches `alchemy:*`.
        let non_obs_dist = buckets
            .soft_primary_or_advance(
                1,
                &map,
                &legal_alchemy_only,
                3,
                1.0,
                DEFAULT_ADVANCE_RESERVE,
            )
            .expect("non-obs dist still matches alchemy orders");
        assert_eq!(
            non_obs_dist.len(),
            3,
            "non-obs soft_primary_or_advance must keep matching alchemy actions: {non_obs_dist:?}"
        );
        assert!(non_obs_dist.iter().any(|&(idx, p)| idx == 1 && p > 0.0));
        assert!(non_obs_dist.iter().any(|&(idx, p)| idx == 2 && p > 0.0));
    }
}
