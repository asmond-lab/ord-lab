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
//! A third shape is left to the round budget on purpose: the warehouse trades `store:1`, `take:1`,
//! `store:2`, `take:2` ... through the whole army, so every token in the cycle is distinct and each
//! is taken only twice. A "this state has answered 17 times" rule was measured against that shape
//! and rejected: it cut the policy's own shop phase short (argmax clears 5/20 -> 2/20 and rounds
//! played by the clock 49 -> 492 on run #44219973651's checkpoint), which distorts the measurement
//! instead of fixing the loop. The cycle now costs at most two passes of the legal list per round,
//! and the round budget's `advance` ends the round as the map's timer would.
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

use std::collections::BTreeMap;

use crate::linear::Observation;

/// The part of an observation repeated decisions would have to move.
///
/// Every field is a map-side resource or counter a legal action can change: gold and lumber (the
/// shops, the gambles, the digs), deaths and the line (combat), the army (buy/fuse/recycle/store),
/// held wisps and trait points. Untracked on purpose:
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
        }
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

/// The per-round `(key, token)` counter. Generic over the key so a lane that already carries its own
/// projection can reuse the guard without translating it.
#[derive(Debug, Clone)]
pub struct LoopWatch<K> {
    round: u32,
    taken: BTreeMap<K, BTreeMap<String, u32>>,
}

impl<K> Default for LoopWatch<K> {
    fn default() -> Self {
        Self {
            round: 0,
            taken: BTreeMap::new(),
        }
    }
}

impl<K: Ord + Clone> LoopWatch<K> {
    /// Start the decision at `round`, clearing the counters when the clock moved.
    pub fn begin(&mut self, round: u32) {
        if round != self.round {
            self.round = round;
            self.taken.clear();
        }
    }

    /// True once this token has been taken [`MAX_TAKES`] times from this key in this round.
    pub fn blocked(&self, key: &K, token: &str) -> bool {
        self.takes(key, token) >= MAX_TAKES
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
    }

    /// The decisions this round has taken so far (for a report that wants to show the guard worked).
    pub fn len(&self) -> usize {
        self.taken
            .values()
            .flat_map(|tokens| tokens.values())
            .map(|count| *count as usize)
            .sum()
    }

    pub fn is_empty(&self) -> bool {
        self.taken.is_empty()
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
    fn a_store_take_cycle_returns_to_a_blocked_key() {
        let mut watch = LoopWatch::default();
        watch.begin(7);
        let stored = key(7, 0, 35);
        let taken = key(7, 0, 36);
        for _ in 0..2 {
            assert!(!watch.blocked(&stored, "warehouse:store:35"));
            watch.record(&stored, "warehouse:store:35");
            assert!(!watch.blocked(&taken, "warehouse:take:35"));
            watch.record(&taken, "warehouse:take:35");
        }
        assert!(watch.blocked(&stored, "warehouse:store:35"));
        assert!(watch.blocked(&taken, "warehouse:take:35"));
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
        let mut observation = Observation::default();
        observation.round = 5.0;
        observation.army_size = 16.0;
        let before = DecisionKey::of(&observation);
        observation.fusions_total = 2_800.0;
        assert_eq!(DecisionKey::of(&observation), before);
    }

    #[test]
    fn the_key_ignores_the_story_body_and_the_in_round_clock() {
        let before = DecisionKey {
            ..key(3, 100, 5)
        };
        let mut observation = Observation::default();
        observation.round = 3.0;
        observation.gold = 100.0;
        observation.army_size = 5.0;
        observation.story_stage = 4.0;
        observation.story_hp_frac = 0.2;
        observation.combat_time = 12.0;
        assert_eq!(DecisionKey::of(&observation), before);
    }
}
