//! A per-round guard against a deterministic policy settling into a free-action loop.
//!
//! # The failure it exists for
//!
//! A round's decision budget (`reinforce::RepeatWatch::MAX_SAME_ROUND = 400`) bounds how many
//! decisions one round may take, and the round clock plays the round when the budget is spent. That
//! guard alone does not stop a policy from *spending* the budget on a loop, and run #44219973651
//! measured exactly that: `eval-mlp` at 6,000 steps truncated 15 of 20 episodes at round 15 with
//! `forced_advances = 14`, because the greedy policy never chose `advance` itself, and its own
//! action dump spent 79,562 of 99,855 decisions (79.7%) on one token while `warehouse:store:35` /
//! `warehouse:take:35` traded a body back and forth 1,069 / 1,068 times.
//!
//! # What is counted
//!
//! A decision is identified by `(the round, the state key, the token)`. The key is a projection of
//! the observation - the resources and counters a legal action can move - so a token chosen twice
//! from the same key inside one round is the same decision taken twice. [`MAX_TAKES`] is the
//! third: once a `(key, token)` pair has been taken that many times in the round, that token is
//! blocked *at that key* until the round advances. Nothing is blocked globally, so a genuinely
//! productive action - a purchase that spends gold, a fusion that changes the army, a research that
//! raises a level - moves the key and keeps its freedom.
//!
//! Two shapes are caught by the same rule, which is why one counter is enough:
//!
//! * the stationary loop (`story_attack` ×400 at one key, `move:*`, `stop:*`), and
//! * the net-zero cycle (`store` at key K, `take` at key K', `store` at K, ...), where each token
//!   returns to a key it has already seen.
//!
//! # The 창고 round trip, which needs its own rule
//!
//! Run #44262291808 measured a third shape the key counter cannot see, and it became the whole
//! loop once `story_attack` was closed: `warehouse:store:35` / `warehouse:take:35` traded one body
//! back and forth 10,305 / 10,304 times, 82.6% of the run's decisions, and the policy walked the
//! whole army (`store:1`, `take:1`, `store:2`, `take:2`, ...) so every token in the cycle was
//! distinct and each was taken only twice — invisible to a `(key, token)` counter.
//!
//! The pair is provably net-zero, not merely repetitive: `env::subsystems::warehouse` swaps one
//! body's `A07Y` for `A0TJ` and back, and nothing else in the step reads either ability except the
//! lane-combat skip, so a `store:N` followed by a `take:N` inside one round leaves the round in the
//! state it started in. Blocking the second half therefore removes no reachable round-end state —
//! the body can still be left in the 창고 or left in the lane, it just cannot be both in one round.
//! The ledger is per round, so a body stored in one round can be taken back in the next, which is
//! what the map's own `Ao` auto-take does.
//!
//! That per-round rule alone leaves the slower version of the same loop, measured on the same
//! checkpoint with it in place: the policy stores the army in one round and takes it back in the
//! next, 35.6% of the eval's decisions (79.6% before the rule). So [`MAX_STORES`] also counts each
//! body's stores across the whole episode and blocks the third. The direction that is never limited
//! is `take` — the one that returns a body to the lane — so the guard cannot leave an army inside
//! the 창고, and a body that has been in and out twice has made its shelters.
//!
//! `warehouse:ao_toggle` is the same shape at a smaller scale: the flip moves no field the
//! [`DecisionKey`] carries, so a second flip from the same key returns the flag to the value the
//! first one found. It is allowed once per key instead of twice; a unit created in between (the
//! only reader of the flag, `env::step`'s `_stamp_commons`) moves the key, so `Ao` on → buy → `Ao`
//! off keeps its freedom.
//!
//! What is left to the round budget on purpose is the position walk (`move:1:oc`, `move:2:start`,
//! `stop:3`, ...): a unit order's end state is the *last* order given, so blocking the second order
//! for a body would make the guard choose the unit's position rather than remove a loop. A "this
//! state has answered 17 times" rule was measured against that shape and rejected: it cut the
//! policy's own shop phase short (argmax clears 5/20 -> 2/20 and rounds played by the clock 49 ->
//! 492 on run #44219973651's checkpoint), which distorts the measurement instead of fixing the
//! loop.
//!
//! The key deliberately leaves out the fields a free action would move without progress - the story
//! body's HP, the in-round clock, pending casts - for the reason `bc::ObservationKey` records: a key
//! that notices those disarms itself exactly where the loop lives.
//!
//! # Who asks
//!
//! The MLP argmax lane: `eval-mlp`, `train-mlp --dump-actions`, and every place `run_episode` runs a
//! deterministic policy (`or-ordr-mlp/src/ppo.rs`). The other two lanes keep their own guards, on
//! purpose: `reinforce::rollout_argmax` proves its loop by the round (the linear lane's `RepeatWatch`)
//! and `bc::roll_episode` forces `advance` after a repeated state key. The BC lane's own contract
//! counts labelled decisions across corpora (`tests/bc_ability_corpus.rs`), so a second trajectory-
//! changing rule there would be measured by that test rather than by the loop it removes.
//!
//! [`Self::blocked`] is asked before a *policy* choice; the caller then takes its own best allowed
//! action instead, and marks the step as not the policy's (in the MLP lane `StepSample::forced`), so
//! a step the guard took can never be cloned or trained on.

use std::collections::{BTreeMap, BTreeSet};

use crate::linear::Observation;

/// The part of an observation repeated decisions would have to move.
///
/// Every field is a map-side resource or counter a legal action can change: gold and lumber (the
/// shops, the gambles, the digs), deaths and the line (combat), the army (buy/fuse/recycle/store),
/// held wisps and trait points, total research upgrade levels, held special wisps
/// (`e016`/`e017`/`e019`/`e01a`), `kompu`, and rare-reroll / wildcard charges. Untracked on
/// purpose:
///
/// * the in-round clock, pending casts and the story body's HP - the fields a free action moves by
///   itself (`bc::ObservationKey` records the same reasoning), and
/// * `fusions_total`, a cumulative counter that rises on *every* accepted fusion. Keeping it made a
///   measured loop look like progress: on run #44219973651's checkpoint, seed 4005 fused `A018`
///   (3 `h005` -> `h015`) 2,800 times in 19 rounds with the army size, gold and wood frozen at
///   16 / 25 / 1, and only the counter moving - so every attempt was a "new state" the guard could
///   not see. What a fusion really changed is the army and the resources, and those are already
///   here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DecisionKey {
    round: u32,
    gold: i64,
    wood: i64,
    deaths: i64,
    army_size: i64,
    line_count: i64,
    held_wisps: i64,
    trait_points: i64,
    high_stock: i64,
    dig_stack: i64,
    normal_dig_stack: u32,
    upgrades_total: u32,
    held_e017: i64,
    held_e019: i64,
    held_e016: i64,
    held_e01a: i64,
    kompu: i64,
    rare_reroll_charges: i64,
    wildcard_charges: i64,
}

impl DecisionKey {
    pub fn of(observation: &Observation) -> Self {
        Self {
            round: observation.round.max(0.0) as u32,
            gold: observation.gold as i64,
            wood: observation.wood as i64,
            deaths: observation.deaths as i64,
            army_size: observation.army_size as i64,
            line_count: observation.line_count as i64,
            held_wisps: observation.held_wisps as i64,
            trait_points: observation.trait_points as i64,
            high_stock: observation.high_stock as i64,
            dig_stack: observation.unique_dig_stack as i64,
            normal_dig_stack: observation.dig_stack.round().max(0.0) as u32,
            upgrades_total: observation.upgrades.values().copied().sum::<u32>(),
            held_e017: observation.held_e017 as i64,
            held_e019: observation.held_e019 as i64,
            held_e016: observation.held_e016 as i64,
            held_e01a: observation.held_e01a as i64,
            kompu: observation.kompu as i64,
            rare_reroll_charges: observation.rare_reroll_charges as i64,
            wildcard_charges: observation.wildcard_charges as i64,
        }
    }
}

/// Key projection trait so [`LoopWatch`] can inspect whether the player still holds unopened
/// wisps before allowing a round-ending `hidden:*` raid.
pub trait GuardKey: Ord + Clone {
    fn held_wisps(&self) -> i64 {
        0
    }
}

impl GuardKey for DecisionKey {
    fn held_wisps(&self) -> i64 {
        self.held_wisps
    }
}

/// How many times one `(key, token)` pair may be taken inside a round before the token is blocked at
/// that key.
///
/// Two, not one: the key is a projection, so two states that share it can still differ in a field it
/// does not carry (a research level, a warehouse slot, the RNG stream), and a token taken twice may
/// be doing real work. The third take from a key that has already answered the same way twice is the
/// loop the measurement shows, and it costs at most two wasted decisions per cycle before the guard
/// speaks - against a budget of 400.
pub const MAX_TAKES: u32 = 2;

/// How many times one body may be put into the 창고 in one episode. Two shelters is the most a
/// single body can plausibly need in one game (each round is 30 s of map time and the army changes
/// by buying and fusing, not by shuffling), and a third store is the policy passing time: on run
/// #44262291808's checkpoint the per-round ledger alone still left the army going in for one round
/// and out the next, 35.6% of the eval's decisions. `take` is deliberately not limited — it is the
/// direction that puts a body back in the lane.
pub const MAX_STORES: u32 = 2;

/// Maximum total unit positioning orders (`move:*`, `stop:*`, `attack:*`, `patrol:*`, `smart:*`)
/// allowed across the whole army inside one round, independent of [`DecisionKey`].
///
/// Only a unit's final position/stop before `advance` affects combat, and changing `gold` or
/// `army_size` via a shop purchase or fusion must not reset positioning allowances across a 20-unit
/// army.
pub const MAX_ROUND_POSITION_ORDERS: u32 = 16;

/// Maximum times one `hidden:<target>` raid may be launched in one episode.
///
/// Because `env::subsystems::hidden` immediately calls `advance(state)` (pulling all air units off
/// the lane for that round and ending the round's shop/wisp/fusion phase), an under-powered air
/// raid against a high-HP target (`hidden:door` at 300,000,000 HP) that does not kill the target
/// otherwise repeats at step 1 of every subsequent round (`R11..R35`), skipping `open_wisp` and
/// `fuse:*` for the rest of the episode while `LoopWatch::begin` clears the round table on each
/// forced round advance. Allowing `4` raids per target supports multi-round kills on Hell/God/
/// Nightmare while still blocking indefinite multi-round `hidden:door` loops.
pub const MAX_HIDDEN_RAIDS_PER_TARGET: u32 = 4;

/// How a token may be taken from one key inside a round: `warehouse:ao_toggle` returns the flag to
/// where it was on the second flip, so one is all a key gets. Every other token keeps [`MAX_TAKES`].
fn limit(token: &str) -> u32 {
    if token == "warehouse:ao_toggle" {
        1
    } else {
        MAX_TAKES
    }
}

/// Parsed unit positioning order, tracked per round independent of the state key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PositionOrder<'a> {
    Move(&'a str),
    Stop(&'a str),
    Point,
}

fn position_order(token: &str) -> Option<PositionOrder<'_>> {
    let mut parts = token.split(':');
    match parts.next()? {
        "move" => {
            let uid = parts.next()?;
            let _region = parts.next()?;
            if uid.is_empty() {
                None
            } else {
                Some(PositionOrder::Move(uid))
            }
        }
        "stop" => {
            let uid = parts.next()?;
            if uid.is_empty() || parts.next().is_some() {
                None
            } else {
                Some(PositionOrder::Stop(uid))
            }
        }
        "attack" | "patrol" | "smart" => {
            let _x = parts.next()?;
            let _y = parts.next()?;
            Some(PositionOrder::Point)
        }
        _ => None,
    }
}

/// Free actions capped at [`MAX_TAKES`] per round independent of [`DecisionKey`], so spending gold
/// mid-round does not re-open them.
fn is_round_capped_free_action(token: &str) -> bool {
    matches!(token, "noop" | "story_attack")
}

/// The `(direction, body)` of a `warehouse:store:<uid>` / `warehouse:take:<uid>` token.
///
/// The parse is on the token text rather than on a number because the guard is generic over the
/// observation: it must be able to read a token without knowing the environment's id type.
fn warehouse_move(token: &str) -> Option<(&str, &str)> {
    let mut parts = token.split(':');
    if parts.next() != Some("warehouse") {
        return None;
    }
    let direction = parts.next()?;
    if direction != "store" && direction != "take" {
        return None;
    }
    Some((direction, parts.next()?))
}

/// Why a token is not the policy's to take from a key, if it is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The token is the policy's to take.
    Open,
    /// This key has already answered this token as often as [`limit`] allows in this round.
    Repeated,
    /// The token would undo this round's own move of the same 창고 body, put a body into the 창고
    /// for the third time in the episode, or flip the `Ao` flag a second time from a key the first
    /// flip did not move.
    Reversal,
}

impl Verdict {
    pub fn is_open(self) -> bool {
        matches!(self, Verdict::Open)
    }
}

/// The per-round `(key, token)` counter, the per-round 창고 ledger, and the episode's store count.
/// Generic over the key so a lane that already carries its own projection can reuse the guard
/// without translating it.
#[derive(Debug, Clone)]
pub struct LoopWatch<K> {
    round: u32,
    taken: BTreeMap<K, BTreeMap<String, u32>>,
    /// Bodies stored in this round and bodies taken out of the 창고 in this round, by id. A `take`
    /// of a body in `stored` (or a `store` of one in `taken`) is this round's own round trip.
    stored: BTreeSet<String>,
    taken_out: BTreeSet<String>,
    /// How often each body has been put into the 창고 **in this episode**: the round boundary does
    /// not clear it, because the loop it bounds is the one that crosses rounds ([`MAX_STORES`]).
    stored_episode: BTreeMap<String, u32>,
    /// How often each `hidden:<target>` raid has been launched **in this episode**, capped at
    /// [`MAX_HIDDEN_RAIDS_PER_TARGET`].
    hidden_episode: BTreeMap<String, u32>,
    /// Units that have already been given a `move:<uid>:*` order in this round (independent of `K`).
    moved_units: BTreeSet<String>,
    /// Units that have already been given a `stop:<uid>` order in this round (independent of `K`).
    stopped_units: BTreeSet<String>,
    /// Total positioning orders (`move:*`, `stop:*`, `attack:*`, `patrol:*`, `smart:*`) taken in
    /// this round across the whole army (independent of `K`), capped at [`MAX_ROUND_POSITION_ORDERS`].
    position_orders: u32,
    /// Per-round takes of free non-state-moving actions (`noop`, `story_attack`) independent of `K`.
    round_free_takes: BTreeMap<String, u32>,
}

impl<K> Default for LoopWatch<K> {
    fn default() -> Self {
        Self {
            round: 0,
            taken: BTreeMap::new(),
            stored: BTreeSet::new(),
            taken_out: BTreeSet::new(),
            stored_episode: BTreeMap::new(),
            hidden_episode: BTreeMap::new(),
            moved_units: BTreeSet::new(),
            stopped_units: BTreeSet::new(),
            position_orders: 0,
            round_free_takes: BTreeMap::new(),
        }
    }
}

impl<K: Ord + Clone> LoopWatch<K> {
    /// Start the decision at `round`, clearing the counters when the clock moved.
    pub fn begin(&mut self, round: u32) {
        if round != self.round {
            self.round = round;
            self.taken.clear();
            self.stored.clear();
            self.taken_out.clear();
            self.moved_units.clear();
            self.stopped_units.clear();
            self.position_orders = 0;
            self.round_free_takes.clear();
        }
    }

    /// True once this token is not the policy's to take from this key any more.
    pub fn blocked(&self, key: &K, token: &str) -> bool
    where
        K: GuardKey,
    {
        !self.verdict(key, token).is_open()
    }

    /// Why the token is blocked, so a caller can report which rule fired.
    pub fn verdict(&self, key: &K, token: &str) -> Verdict
    where
        K: GuardKey,
    {
        if let Some((direction, body)) = warehouse_move(token) {
            let reverses = if direction == "store" {
                // A body already out this round, or one that has used up its shelters in this game.
                self.taken_out.contains(body)
                    || self.stored_episode.get(body).copied().unwrap_or(0) >= MAX_STORES
            } else {
                self.stored.contains(body)
            };
            if reverses {
                return Verdict::Reversal;
            }
        }
        if let Some(target) = token.strip_prefix("hidden:") {
            if key.held_wisps() > 0
                || self.hidden_episode.get(target).copied().unwrap_or(0)
                    >= MAX_HIDDEN_RAIDS_PER_TARGET
            {
                return Verdict::Repeated;
            }
        }
        if let Some(order) = position_order(token) {
            if self.position_orders >= MAX_ROUND_POSITION_ORDERS {
                return Verdict::Repeated;
            }
            match order {
                PositionOrder::Move(uid) if self.moved_units.contains(uid) => {
                    return Verdict::Repeated;
                }
                PositionOrder::Stop(uid) if self.stopped_units.contains(uid) => {
                    return Verdict::Repeated;
                }
                _ => {}
            }
        }
        if is_round_capped_free_action(token)
            && self.round_free_takes.get(token).copied().unwrap_or(0) >= MAX_TAKES
        {
            return Verdict::Repeated;
        }
        if self.takes(key, token) >= limit(token) {
            return Verdict::Repeated;
        }
        Verdict::Open
    }

    /// How many times `token` has been taken from `key` in this round.
    pub fn takes(&self, key: &K, token: &str) -> u32 {
        self.taken
            .get(key)
            .and_then(|tokens| tokens.get(token))
            .copied()
            .unwrap_or(0)
    }

    /// Count one decision.
    pub fn record(&mut self, key: &K, token: &str) {
        *self
            .taken
            .entry(key.clone())
            .or_default()
            .entry(token.to_owned())
            .or_insert(0) += 1;
        if let Some((direction, body)) = warehouse_move(token) {
            if direction == "store" {
                self.stored.insert(body.to_owned());
                *self.stored_episode.entry(body.to_owned()).or_insert(0) += 1;
            } else {
                self.taken_out.insert(body.to_owned());
            }
        }
        if let Some(target) = token.strip_prefix("hidden:") {
            *self.hidden_episode.entry(target.to_owned()).or_insert(0) += 1;
        }
        if let Some(order) = position_order(token) {
            self.position_orders += 1;
            match order {
                PositionOrder::Move(uid) => {
                    self.moved_units.insert(uid.to_owned());
                }
                PositionOrder::Stop(uid) => {
                    self.stopped_units.insert(uid.to_owned());
                }
                PositionOrder::Point => {}
            }
        }
        if is_round_capped_free_action(token) {
            *self.round_free_takes.entry(token.to_owned()).or_insert(0) += 1;
        }
    }

    /// The decisions this round has taken so far (for a report that wants to show the guard worked).
    pub fn len(&self) -> usize {
        self.taken
            .values()
            .flat_map(|tokens| tokens.values())
            .map(|count| *count as usize)
            .sum()
    }

    /// Round-scoped: the episode's store counts are not part of it, because a body's shelters are
    /// not what a round boundary ends.
    pub fn is_empty(&self) -> bool {
        self.taken.is_empty()
            && self.stored.is_empty()
            && self.taken_out.is_empty()
            && self.moved_units.is_empty()
            && self.stopped_units.is_empty()
            && self.position_orders == 0
            && self.round_free_takes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(round: u32, gold: i64, army: i64) -> DecisionKey {
        DecisionKey {
            round,
            gold,
            wood: 0,
            deaths: 0,
            army_size: army,
            line_count: 0,
            held_wisps: 0,
            trait_points: 0,
            high_stock: 0,
            dig_stack: 0,
            normal_dig_stack: 0,
            upgrades_total: 0,
            held_e017: 0,
            held_e019: 0,
            held_e016: 0,
            held_e01a: 0,
            kompu: 0,
            rare_reroll_charges: 0,
            wildcard_charges: 0,
        }
    }

    #[test]
    fn the_third_take_of_one_token_at_one_key_is_blocked() {
        let mut watch = LoopWatch::default();
        let k = key(3, 100, 5);
        watch.begin(3);
        assert!(!watch.blocked(&k, "story_attack"));
        watch.record(&k, "story_attack");
        watch.record(&k, "story_attack");
        assert_eq!(watch.takes(&k, "story_attack"), MAX_TAKES);
        assert!(
            watch.blocked(&k, "story_attack"),
            "400 free dispatches start with the third"
        );
    }

    #[test]
    fn a_token_that_moves_the_state_keeps_its_freedom() {
        let mut watch = LoopWatch::default();
        watch.begin(3);
        for gold in (100..110).rev() {
            let k = key(3, gold, 5);
            assert!(!watch.blocked(&k, "buy_supply"), "gold moved: {gold}");
            watch.record(&k, "buy_supply");
        }
    }

    #[test]
    fn a_store_take_pair_is_one_way_per_round() {
        let mut watch = LoopWatch::default();
        watch.begin(7);
        let stored = key(7, 0, 35);
        assert!(
            watch.verdict(&stored, "warehouse:store:35").is_open(),
            "storing a body is the policy's own choice"
        );
        watch.record(&stored, "warehouse:store:35");
        assert_eq!(
            watch.verdict(&stored, "warehouse:take:35"),
            Verdict::Reversal,
            "taking the same body back is the round trip, at any key and at any count"
        );
        // The other bodies keep their freedom: the guard removes a round trip, it does not retire
        // the 창고 for the round.
        assert!(watch.verdict(&stored, "warehouse:store:36").is_open());
        // And the reverse direction reads the same way.
        let elsewhere = key(7, 40, 35);
        watch.record(&elsewhere, "warehouse:take:9");
        assert_eq!(
            watch.verdict(&elsewhere, "warehouse:store:9"),
            Verdict::Reversal
        );
        assert!(watch.verdict(&elsewhere, "warehouse:store:10").is_open());
    }

    /// The ledger is this round's: the map's own `Ao` takes a stored body back out on a later round,
    /// so a round boundary releases the pair. What the boundary does not release is the body's own
    /// count of shelters ([`MAX_STORES`]).
    #[test]
    fn the_next_round_releases_the_round_trip() {
        let mut watch = LoopWatch::default();
        watch.begin(7);
        let k = key(7, 0, 35);
        watch.record(&k, "warehouse:store:35");
        assert!(watch.blocked(&k, "warehouse:take:35"));
        watch.begin(8);
        assert!(watch.verdict(&k, "warehouse:take:35").is_open());
    }

    /// The slower loop the per-round rule leaves: store the army in one round, take it back in the
    /// next. A body gets [`MAX_STORES`] shelters per episode, and `take` is never limited, so the
    /// guard cannot leave the body inside the 창고.
    #[test]
    fn a_body_gets_two_shelters_per_episode_and_takes_are_never_limited() {
        let mut watch = LoopWatch::default();
        let mut in_warehouse = false;
        let mut stores = 0;
        for round in 5..=11u32 {
            watch.begin(round);
            let k = key(round, 0, 12);
            if in_warehouse {
                let take = "warehouse:take:4";
                assert!(
                    watch.verdict(&k, take).is_open(),
                    "round {round}: taking a body out is never what the guard blocks"
                );
                watch.record(&k, take);
                in_warehouse = false;
            } else {
                let store = "warehouse:store:4";
                if watch.verdict(&k, store).is_open() {
                    watch.record(&k, store);
                    stores += 1;
                    in_warehouse = true;
                    assert_eq!(
                        watch.verdict(&k, "warehouse:take:4"),
                        Verdict::Reversal,
                        "round {round}: and it cannot come straight back out"
                    );
                }
            }
        }
        assert_eq!(stores, MAX_STORES, "the third shelter is the loop");
        assert!(!in_warehouse, "a body is never left inside by the guard");
    }

    /// One flip per key: the flag returns to where it was on the second, and only a unit created in
    /// between (which moves the key) buys another flip.
    #[test]
    fn the_ao_flag_takes_one_flip_per_key() {
        let mut watch = LoopWatch::default();
        watch.begin(3);
        let k = key(3, 100, 5);
        assert!(watch.verdict(&k, "warehouse:ao_toggle").is_open());
        watch.record(&k, "warehouse:ao_toggle");
        assert_eq!(
            watch.verdict(&k, "warehouse:ao_toggle"),
            Verdict::Repeated,
            "a second flip from the same key is the first flip undone"
        );
        let after_buy = key(3, 90, 6);
        assert!(
            watch.verdict(&after_buy, "warehouse:ao_toggle").is_open(),
            "a unit created between the flips moved the key"
        );
        // A token that does move the key keeps the wider allowance.
        assert!(watch.verdict(&k, "research:R00F").is_open());
        watch.record(&k, "research:R00F");
        assert!(watch.verdict(&k, "research:R00F").is_open());
    }

    /// The measured shape of run #44262291808: the policy walks the whole army, `store:1`, `take:1`,
    /// `store:2`, `take:2` ..., so no `(key, token)` pair ever repeats and the counter above stays
    /// silent. The ledger stops each body's own round trip instead.
    #[test]
    fn the_walk_through_the_army_loses_its_return_half() {
        let mut watch = LoopWatch::default();
        watch.begin(7);
        let stored = key(7, 0, 35);
        let taken = key(7, 0, 36);
        for body in 1..=12 {
            let store = format!("warehouse:store:{body}");
            let take = format!("warehouse:take:{body}");
            assert!(
                watch.verdict(&stored, &store).is_open(),
                "the walk's store half is a fresh token: {store}"
            );
            watch.record(&stored, &store);
            assert_eq!(
                watch.verdict(&taken, &take),
                Verdict::Reversal,
                "the walk's return half is a round trip: {take}"
            );
        }
        // On the next round the bodies that are still stored can come back out, one by one.
        watch.begin(8);
        for body in 1..=12 {
            let take = format!("warehouse:take:{body}");
            assert!(watch.verdict(&taken, &take).is_open(), "round 8: {take}");
            watch.record(&taken, &take);
        }
    }

    #[test]
    fn the_next_round_clears_every_counter() {
        let mut watch = LoopWatch::default();
        let k = key(3, 100, 5);
        watch.begin(3);
        for _ in 0..MAX_TAKES {
            watch.record(&k, "story_attack");
        }
        assert!(watch.blocked(&k, "story_attack"));
        watch.begin(4);
        assert!(!watch.blocked(&k, "story_attack"));
        assert!(watch.is_empty());
    }

    /// The measured loop: a fusion that leaves the army and the resources where they were must not
    /// look like a new decision just because the fusion counter moved.
    #[test]
    fn the_key_ignores_the_cumulative_fusion_counter() {
        let mut observation = Observation {
            round: 5.0,
            army_size: 16.0,
            ..Observation::default()
        };
        let before = DecisionKey::of(&observation);
        observation.fusions_total = 2_800.0;
        assert_eq!(DecisionKey::of(&observation), before);
    }

    #[test]
    fn the_key_ignores_the_story_body_and_the_in_round_clock() {
        let before = DecisionKey {
            ..key(3, 100, 5)
        };
        let observation = Observation {
            round: 3.0,
            gold: 100.0,
            army_size: 5.0,
            story_stage: 4.0,
            story_hp_frac: 0.2,
            combat_time: 12.0,
            ..Observation::default()
        };
        assert_eq!(DecisionKey::of(&observation), before);
    }

    /// Changing `DecisionKey` mid-round (e.g. via a shop purchase or fusion that moves `gold` and
    /// `army_size`) must not re-open `move:<uid>:*` or `stop:<uid>` beyond 1 move and 1 stop per
    /// unit per round, must cap total army positioning orders at [`MAX_ROUND_POSITION_ORDERS`],
    /// and must cap `noop` and `story_attack` at [`MAX_TAKES`] per round.
    #[test]
    fn changing_decision_key_mid_round_does_not_reopen_positioning_or_free_actions() {
        let mut watch = LoopWatch::default();
        watch.begin(5);

        let k1 = key(5, 500, 10);
        let k2 = key(5, 400, 11);
        let k3 = key(5, 300, 12);

        // Unit 1 takes 1 move and 1 stop at key k1.
        assert_eq!(watch.verdict(&k1, "move:1:oc"), Verdict::Open);
        watch.record(&k1, "move:1:oc");
        assert_eq!(
            watch.verdict(&k1, "move:1:entry"),
            Verdict::Repeated,
            "second move for unit 1 in the same round is blocked even to another region"
        );
        // Even after gold and army_size change (k2), unit 1 still cannot move again in round 5.
        assert_eq!(
            watch.verdict(&k2, "move:1:oc"),
            Verdict::Repeated,
            "changing DecisionKey must not re-open move:1:*"
        );
        assert_eq!(
            watch.verdict(&k2, "move:1:start"),
            Verdict::Repeated,
            "changing DecisionKey must not re-open move:1:* to a new region"
        );

        // Unit 1 can still take its 1 stop in round 5, and then stop:1 is locked for the round.
        assert_eq!(watch.verdict(&k2, "stop:1"), Verdict::Open);
        watch.record(&k2, "stop:1");
        assert_eq!(watch.verdict(&k2, "stop:1"), Verdict::Repeated);
        assert_eq!(
            watch.verdict(&k3, "stop:1"),
            Verdict::Repeated,
            "changing DecisionKey must not re-open stop:1"
        );

        // Free actions `noop` and `story_attack` are capped at MAX_TAKES per round across keys.
        watch.record(&k1, "noop");
        watch.record(&k2, "noop");
        assert_eq!(
            watch.verdict(&k3, "noop"),
            Verdict::Repeated,
            "changing DecisionKey must not re-open noop past MAX_TAKES in the same round"
        );
        watch.record(&k1, "story_attack");
        watch.record(&k2, "story_attack");
        assert_eq!(
            watch.verdict(&k3, "story_attack"),
            Verdict::Repeated,
            "changing DecisionKey must not re-open story_attack past MAX_TAKES in the same round"
        );

        // We have already used 2 positioning orders (`move:1:oc` and `stop:1`). Spend the
        // remaining `MAX_ROUND_POSITION_ORDERS - 2` across distinct units and fresh keys.
        for unit in 2..=(MAX_ROUND_POSITION_ORDERS - 1) {
            let fresh_key = key(5, 500 - i64::from(unit) * 10, 10 + i64::from(unit));
            let token = format!("stop:{unit}");
            assert_eq!(
                watch.verdict(&fresh_key, &token),
                Verdict::Open,
                "positioning order for unit {unit} is within MAX_ROUND_POSITION_ORDERS"
            );
            watch.record(&fresh_key, &token);
        }
        // Now `position_orders == MAX_ROUND_POSITION_ORDERS` (16): any further positioning order
        // (`stop:*`, `move:*`, `attack:*`, `patrol:*`, `smart:*`) is blocked even on a brand-new
        // unit and brand-new key.
        let k_after = key(5, 10, 20);
        assert_eq!(watch.verdict(&k_after, "stop:20"), Verdict::Repeated);
        assert_eq!(watch.verdict(&k_after, "move:20:entry"), Verdict::Repeated);
        assert_eq!(
            watch.verdict(&k_after, "attack:-4960.0:5632.0"),
            Verdict::Repeated
        );
        assert_eq!(
            watch.verdict(&k_after, "patrol:-4960.0:5632.0"),
            Verdict::Repeated
        );
        assert_eq!(
            watch.verdict(&k_after, "smart:-4960.0:5632.0"),
            Verdict::Repeated
        );

        // Productive actions remain open at the new key.
        assert_eq!(watch.verdict(&k_after, "buy_h06f"), Verdict::Open);

        // Advancing to round 6 clears the per-unit, per-round positioning, and free-action caps.
        watch.begin(6);
        assert!(watch.is_empty());
        let k_next = key(6, 10, 20);
        assert_eq!(watch.verdict(&k_next, "move:1:oc"), Verdict::Open);
        assert_eq!(watch.verdict(&k_next, "stop:1"), Verdict::Open);
        assert_eq!(watch.verdict(&k_next, "stop:20"), Verdict::Open);
        assert_eq!(watch.verdict(&k_next, "noop"), Verdict::Open);
        assert_eq!(watch.verdict(&k_next, "story_attack"), Verdict::Open);
    }

    #[test]
    fn hidden_raids_wait_for_open_wisp_and_are_capped_per_target_per_episode() {
        let mut watch = LoopWatch::default();
        watch.begin(11);
        let mut with_wisps = key(11, 500, 12);
        with_wisps.held_wisps = 2;
        assert_eq!(
            watch.verdict(&with_wisps, "hidden:door"),
            Verdict::Repeated,
            "round-ending hidden:* raid must wait until held_wisps == 0"
        );
        let no_wisps = key(11, 500, 14);
        assert_eq!(watch.verdict(&no_wisps, "hidden:door"), Verdict::Open);
        watch.record(&no_wisps, "hidden:door");
        // Subsequent raids up to `MAX_HIDDEN_RAIDS_PER_TARGET` (4) are allowed on later rounds,
        // after which `hidden:door` stays capped for the rest of the episode while other targets
        // remain open once wisps are opened.
        for offset in 1..MAX_HIDDEN_RAIDS_PER_TARGET {
            let round = 11 + offset;
            watch.begin(round);
            let k_no_wisps = key(round, 500, 14);
            assert_eq!(watch.verdict(&k_no_wisps, "hidden:door"), Verdict::Open);
            watch.record(&k_no_wisps, "hidden:door");
        }
        let capped_round = 11 + MAX_HIDDEN_RAIDS_PER_TARGET;
        watch.begin(capped_round);
        let r_capped = key(capped_round, 500, 14);
        assert_eq!(watch.verdict(&r_capped, "hidden:door"), Verdict::Repeated);
        assert_eq!(watch.verdict(&r_capped, "hidden:ghosts"), Verdict::Open);
    }

    #[test]
    fn normal_dig_stack_advances_decision_key_and_prevents_false_stall() {
        assert_eq!(MAX_ROUND_POSITION_ORDERS, 16);
        assert_eq!(MAX_HIDDEN_RAIDS_PER_TARGET, 4);

        let mut watch = LoopWatch::default();
        watch.begin(6);
        let mut obs = Observation {
            round: 6.0,
            gold: 100.0,
            army_size: 8.0,
            dig_stack: 5.0,
            ..Observation::default()
        };
        let initial = DecisionKey::of(&obs);
        for expected_stack in (1..=5).rev() {
            let k = DecisionKey::of(&obs);
            assert_eq!(
                watch.verdict(&k, "dig"),
                Verdict::Open,
                "dig at normal_dig_stack={expected_stack} must stay open"
            );
            watch.record(&k, "dig");
            obs.dig_stack = f64::from(expected_stack - 1);
            assert_ne!(DecisionKey::of(&obs), k);
        }
        assert_ne!(DecisionKey::of(&obs), initial);
    }

    #[test]
    fn decision_key_tracks_zero_cost_progress_counters() {
        let base = Observation {
            round: 4.0,
            gold: 100.0,
            army_size: 8.0,
            ..Observation::default()
        };
        let base_key = DecisionKey::of(&base);

        // Free lv0 research (`upgrades`), held special wisps (`e016`/`e017`/`e019`/`e01a`),
        // `kompu` exchanges, and reroll/wildcard charges must each advance `DecisionKey` so
        // productive 0-cost or same-army-size actions do not falsely trip `MAX_TAKES`.
        let mut with_upgrade = base.clone();
        with_upgrade.upgrades.insert("R002".to_owned(), 1);
        assert_ne!(DecisionKey::of(&with_upgrade), base_key);

        let mut with_e017 = base.clone();
        with_e017.held_e017 = 1.0;
        assert_ne!(DecisionKey::of(&with_e017), base_key);

        let mut with_e019 = base.clone();
        with_e019.held_e019 = 1.0;
        assert_ne!(DecisionKey::of(&with_e019), base_key);

        let mut with_e016 = base.clone();
        with_e016.held_e016 = 1.0;
        assert_ne!(DecisionKey::of(&with_e016), base_key);

        let mut with_e01a = base.clone();
        with_e01a.held_e01a = 1.0;
        assert_ne!(DecisionKey::of(&with_e01a), base_key);

        let mut with_kompu = base.clone();
        with_kompu.kompu = 2.0;
        assert_ne!(DecisionKey::of(&with_kompu), base_key);

        let mut with_reroll = base.clone();
        with_reroll.rare_reroll_charges = 1.0;
        assert_ne!(DecisionKey::of(&with_reroll), base_key);

        let mut with_wildcard = base.clone();
        with_wildcard.wildcard_charges = 1.0;
        assert_ne!(DecisionKey::of(&with_wildcard), base_key);

        // Verify a 3-step chain of 0-cost upgrades stays open because each step moves `DecisionKey`.
        let mut watch = LoopWatch::default();
        watch.begin(4);
        let mut obs = base;
        for lv in 0..3u32 {
            let k = DecisionKey::of(&obs);
            assert_eq!(watch.verdict(&k, "research:R002"), Verdict::Open);
            watch.record(&k, "research:R002");
            obs.upgrades.insert("R002".to_owned(), lv + 1);
        }
    }
}
