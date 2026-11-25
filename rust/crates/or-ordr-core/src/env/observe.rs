//! What the environment shows and gates: [`Observation`], [`UnitObs`], the mask shape, and
//! the [`EpisodeEnv`] wrapper whose `state` the step mutates.

use super::*;

/// The action mask: `(token, allowed|unavailable)` pairs in the oracle's insertion order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mask {
    pub entries: Vec<(String, String)>,
    /// Allowed tokens, in the same order they were inserted.
    pub actions: Vec<String>,
}

impl Mask {
    pub(crate) fn insert(&mut self, key: impl Into<String>, status: &str) {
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
    pub(crate) fn deal_quests(&mut self) {
        self.quest = (self.state.config.profile == "autonomous").then(|| {
            QuestState::deal_cited(
                &mut self.state.shared,
                crate::quest::PLAYERS,
                self.state.config.mode == "isekai",
            )
        });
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
        // `reset` is where the difficulty meets the config, so it is also where a `mode` the map
        // cannot offer at that difficulty would first become reachable: the 이세계 toggle opens
        // only from 신 (`audit::ISEKAI_FROM`). Debug builds stop here; every caller that faces a
        // user (`or-ordr-cli`) refuses the pair first with a message.
        debug_assert!(
            self.state.config.validate().is_ok(),
            "invalid episode config: {:?}",
            self.state.config.validate()
        );
        self.state.reset(seed);
        self.deal_quests();
        self.history.clear();
        self.observe()
    }

    pub fn observe(&mut self) -> Observation {
        // The mask first: `_mask_impl` is where `_ensure_ids()` runs, so the `units` below carry
        // their assigned ids. `observe_without_mask` does the same call for itself.
        let mask = self.mask();
        let mut observation = self.observation_fields();
        observation.available = mask.actions;
        observation.mask = mask.entries;
        observation
    }

    /// [`observe`] without the two mask-shaped fields (`available`, `mask`), which are left empty.
    ///
    /// The learner reads the typed scalars and the unit list and takes its action list from
    /// [`EpisodeEnv::mask`] separately, so the mask `observe` used to build was thrown away: two
    /// full builds per decision (this one and `mask()`), a whole 232-recipe availability sweep and
    /// the per-unit order/berry/trait rows each time, for two fields no consumer reads.
    ///
    /// `_ensure_ids()` still runs first, exactly as `mask()` does it, so the uids in `units` are the
    /// same ones the mask would have assigned: this is the same observation minus the key list, not
    /// an earlier or later view of the state.
    pub fn observe_without_mask(&mut self) -> Observation {
        self.state.ensure_ids();
        self.observation_fields()
    }

    /// The state-derived fields of an observation. No mask, no id assignment: the caller has done
    /// both.
    fn observation_fields(&self) -> Observation {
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
                    in_story: self.state.unit_at_oc(unit),
                    order_move: self.state.unit_move_orders.contains_key(&unit.uid),
                })
                .collect(),
            available: Vec::new(),
            mask: Vec::new(),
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
        build_allowed_with(&mut self.state, self.quest.as_ref())
    }

    pub fn make_unit(&self, raw: &str) -> Attacker {
        self.state.make_unit(raw)
    }
}

// ---------------------------------------------------------------------------
// draw helpers (compat: Python rng; autonomous: shared source OI)
// ---------------------------------------------------------------------------
