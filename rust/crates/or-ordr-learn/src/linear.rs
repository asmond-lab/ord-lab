//! Linear softmax policy over the v29 feature schema and the map's action catalogue.
//!
//! The *action* is encoded in the feature vector, not in a separate weight row: one weights vector
//! scores every legal action. Feature values come only from the current observation and the
//! action's own identity/cited cost. No future rolls, no plan targets, no DPS.
//!
//! # Slots 0..1016: the oracle block
//!
//! The first 1,016 slots reproduce `ordr/linear_policy.py` value for value, which is what
//! `tests::the_feature_vector_matches_the_python_golden` pins against `feature_golden.json`. That
//! block puts every observation scalar into every action's vector, so softmax treats it as a shared
//! constant and cancels it: no action in the oracle block can condition on state.
//!
//! # Slots 1016..: the Rust interaction block
//!
//! [`INTERACTION_TERMS`] appends `resource x action` products so a scarce resource raises only the
//! logit of the action that spends it. This is a deliberate departure from the oracle: with the
//! oracle block alone a policy cannot learn that holding 34 wisps means "open a wisp", because the
//! wisp count is identical in every action's vector. The golden stays pinned to the 1,016 oracle
//! slots and the interaction block is verified separately.
//!
//! # Known oracle defect: the name list does not describe the value layout
//!
//! `feature_schema()` in `ordr/linear_policy.py` places the 262 `state:unit:*` names before the
//! `action:kind:*` block, but `feature_vector()` writes the 18 action-kind one-hots first and the
//! 262 army counts 48 slots later. The result vector is still 1,016 long and the learning is
//! positional, so training works; the names are simply misaligned with the values for indices
//! 49..359. This port reproduces the *values* exactly (the learned quantity) and keeps the oracle
//! name list verbatim (the checkpoint identifier). Do not "fix" either side: either change breaks
//! checkpoint compatibility.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

use or_ordr_core::episode::Difficulty;
use serde::{Deserialize, Serialize};

use crate::sha256;
use crate::LearnError;

/// Number of feature values: the oracle's 1,016 slots plus the Rust interaction block (19) plus
/// the strictly-appended tail block (107 = 14 historical + 24 v4 zero-blindspot + 6 v5 recursive
/// combination-tree + 35 v6 exhaustive map-native unit-card & skill specs + 4 v7 Rule 9-4
/// endgame-clock & final-stretch line pressure + 24 v8 Wave-4 state & action features, total 1,142).
pub const FEATURE_WIDTH: usize = 1016 + INTERACTION_TERMS.len() + 107;

/// State x action terms the oracle has no slot for. Each entry is `(resource, scale, action)`;
/// an action ending in `*` matches by prefix. Without these, every observation scalar reaches
/// softmax as a shared constant and cancels, so the policy cannot see a scarce resource.
///
/// `trait_points / 4.0` is the one row whose divisor is a VERIFIED COST rather than a spread.
/// Four points is what `EZt` :10343-:10355 charges (`:10355` subtracts exactly `4`, and
/// `TRAIT_COST_POINTS` is 4 at :62062), so the term reads 1.0 exactly when `ascend` is affordable
/// and 0.75/0.5/0.25 at 3/2/1 points - the gradient the search needs to buy the missing points.
/// The reachable stock is small and bounded: `buy_h0al` pays 1 (stock is 1 at reset,
/// `episode.rs` `h0al_stock = 1`, never replenished), `navi:UPo:3` pays 1 once (`UPo` :5725),
/// `hidden:admiral` pays 1, and `trait_engineering` (`Pqt` :24761) pays 1 per 2 held wisps + 1
/// lumber. Easy earns two held wisps a round for 41 rounds plus story wisps (the seed-2000 run ends
/// holding 35), so the engineering loop alone can reach ~40-45 points late - `clamp_top(...,2.0)`
/// keeps that band below the ceiling until 8 points. A saturating divisor would flatten 1..4 into
/// one value and erase exactly the affordable/not-affordable step this action turns on.
pub const INTERACTION_TERMS: [(&str, f64, &str); 19] = [
    // 60, not 20: the value is `clamp_top(held_wisps / scale, 2.0)`, so a divisor of 20 saturated at
    // 40 and 34/40/90 wisps all read 2.0. Easy grants two wisps a round for 41 rounds plus story
    // wisps, so the reachable stock is ~0-90; 60 keeps the term rising across that whole band
    // (34 -> 0.57, 40 -> 0.67, 90 -> 1.50) and never hits the ceiling where the logit stops growing.
    ("held_wisps", 60.0, "open_wisp"),
    ("select_wisps", 10.0, "select_wisp*"),
    ("gold", 100.0, "buy_supply"),
    ("gold", 2000.0, "buy_wood"),
    ("gold", 3000.0, "buy_h0az"),
    ("gold", 100.0, "buy_h06f"),
    ("wood", 20.0, "buy_supply"),
    ("line_count", 20.0, "advance"),
    ("army_size", 50.0, "fuse*"),
    ("boss", 1.0, "fuse*"),
    ("boss", 1.0, "advance"),
    ("high_made", 3.0, "fuse*"),
    ("fusions_total", 20.0, "fuse*"),
    ("select_wisps", 10.0, "quest_swap*"),
    ("wood", 20.0, "quest_swap*"),
    ("kompu", 3.0, "exchange:A0DB"),
    ("high_stock", 3.0, "buy_h0az"),
    // Four points is the `EZt` :10355 cost, so this term is 1.0 exactly at affordability.
    // 14 is the story's stage count, so the term reads 0.0 at the start and 1.0 once every stage is
    // cleared. Without it `observation.story_stage` reaches no feature at all: the policy cannot see
    // that the story is stalled at stage 4, and the story pays 76,480 gold plus 32 lumber across its
    // fourteen rows - the funding the top-tier recipes need.
    //
    // The token is `story_attack`, not `advance`: a stage advances only when its body dies
    // (`episode.rs` pays `pay_story_reward(killed)` then `story_spawn(killed + 1)` inside the
    // `story_hp <= 0` branch), so `advance` moves the lane and never the story.
    ("story_stage", 14.0, "story_attack"),
    ("trait_points", 4.0, "ascend"),
    // NOTE: a 20th row cannot simply be appended here. `FeatureSchema::v28` emits the interaction
    // names first and the seven `fuse_output`/`select_wisp` tail slots after them, and `from_json`
    // accepts an old checkpoint only when its names are a strict PREFIX of the new schema. Adding a
    // row mid-list (or here, before the tail) reorders the fingerprint and rejects `ck_norm16`.
    // The gold-affordability term therefore lives in `FUSE_GOLD_SLOT` after the tail instead.
];

/// Compile-time pin: the frozen schema is 1,016 wide. Changing the constant without updating this
/// assertion (and the oracle-generated schema) cannot compile.
const _: () = assert!(
    FEATURE_WIDTH >= 1016,
    "FEATURE_SCHEMA_V29 keeps the oracle block"
);
const _: () = assert!(
    FEATURE_WIDTH == 1016 + INTERACTION_TERMS.len() + 107,
    "feature_vector returns [f64; FEATURE_WIDTH]"
);
/// `linear_policy.SCHEMA_VERSION`.
pub const SCHEMA_VERSION: u32 = 30;
/// The first ten slots, in order: `round/50, gold/1000, wood/20, deaths/20, army_size/50,
/// stock_supply/2, select_wisps/10, wood_stock/5, rare_left/1, line_count/20`.
pub const STATE_SCALARS: [(&str, f64); 10] = [
    ("round", 50.0),
    ("gold", 1000.0),
    ("wood", 20.0),
    ("deaths", 20.0),
    ("army_size", 50.0),
    ("stock_supply", 2.0),
    ("select_wisps", 10.0),
    ("wood_stock", 5.0),
    ("rare_left", 1.0),
    ("line_count", 20.0),
];

/// One action in the map's own dispatch form (`advance`, `fuse:A005`, `wildcard:7`, ...), exactly
/// as `env.step` receives it. The simulator's `step` consumes one of these.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ActionId(String);

impl ActionId {
    pub fn new(action: impl Into<String>) -> Self {
        Self(action.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ActionId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl std::fmt::Display for ActionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A unit the player owns, as `env.observe()['units']` exposes it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UnitObs {
    pub id: u32,
    pub raw: String,
    #[serde(default)]
    pub ability_levels: BTreeMap<String, u32>,
    pub speed: f64,
    pub in_story: bool,
    pub order_move: bool,
}

/// One quest slot, as `env.observe()['quest_slots']` exposes it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuestSlot {
    pub slot: u8,
    pub code: String,
    pub done: bool,
}

/// The observation the feature builder consumes: exactly the fields `feature_vector` reads, in the
/// shape of contract section D, with the string-keyed parts given typed fields.
///
/// The learner never reads anything else: no environment internals, no future rolls, no hidden
/// state. A simulator fills this from its own observation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Observation {
    pub difficulty: Difficulty,
    pub round: f64,
    pub gold: f64,
    pub wood: f64,
    pub deaths: f64,
    pub army_size: f64,
    pub stock_supply: f64,
    pub select_wisps: f64,
    pub wood_stock: f64,
    pub rare_left: f64,
    pub line_count: f64,
    pub line_armor_max: f64,
    pub graduated: bool,
    /// `state.high`: the high-shop gamble stock. `buy_h0az` is masked out at zero.
    pub high_stock: f64,
    /// `high_won`: running high-gamble total; `graduated` fires at 35,000.
    pub high_won: f64,
    pub have_r00h: bool,
    pub fusions_total: f64,
    pub fusion_counters: std::collections::BTreeMap<String, i64>,
    pub high_made: f64,
    pub fuses_this_round: f64,
    pub ifct_lv: f64,
    pub upgrades: BTreeMap<String, u32>,
    /// Rawcodes of the army, in the environment's list order.
    pub army: Vec<String>,
    pub boss: bool,
    pub phase_combat: bool,
    pub combat_time: f64,
    pub combat_length: f64,
    pub units: Vec<UnitObs>,
    pub held_wisps: f64,
    pub navigation: String,
    pub trait_points: f64,
    /// `ships_sold`: `h060` sales, the only guaranteed lumber source (`env.rs:2998`).
    pub ships_sold: f64,
    pub wildcard_charges: f64,
    pub rare_reroll_charges: f64,
    pub pv: i64,
    /// `sum(obs['fusion_counters'].values())`.
    pub fusion_counters_total: f64,
    pub kompu: f64,
    pub top_tier: f64,
    pub vv: f64,
    pub unique_dig_stack: f64,
    pub quest_swap_used: bool,
    /// `qt[p]`: select-wisp uses so far, the counter `Q001` completes on.
    pub qt: f64,
    /// `EJ[p]` from `QIo` :24937: lumber picked up, the counter `Q002` (`목재수집`) completes on.
    pub lumber_gathered: f64,
    pub quest_slots: Vec<QuestSlot>,
    pub recycle_count: f64,
    pub held_e017: f64,
    pub held_e019: f64,
    pub held_e016: f64,
    pub held_e01a: f64,
    pub story_stage: f64,
    pub story_hp_frac: f64,
    pub pending_casts: f64,
    pub on_cooldown: f64,
    pub casting_uids: Vec<u32>,
    pub item_flags: Vec<String>,
    pub nv: f64,
    pub ao: bool,
    pub berries: f64,
    /// `boss_timeout`: a boss row was still on the line when its round ended, which `Vfo`
    /// (:31503-:31515) turns into an elimination. This is the defeat cause the difficulty ladder
    /// hits from normal up, where the boss rounds are the only rounds a full line never explains;
    /// it is observation-only and is not a feature, so adding it cannot move a policy's score.
    pub boss_timeout: bool,
    pub boss_hp_left: Option<f64>,
    /// The boss's full health bar for the round that timed out, so `boss_hp_left` can be read as a
    /// fraction instead of a raw number the learner would have to know the table for.
    pub boss_max_hp: f64,
    /// `(auto-attack, proc)` damage the army dealt to the final boss row this episode.
    /// Observation-only: it is not a feature, so adding it cannot move a policy's score.
    #[serde(default)]
    pub boss_auto_damage: f64,
    #[serde(default)]
    pub boss_proc_damage: f64,
    /// `state.h0aw_tickets`: 이세계 ticket count (needed for `buy_h0aw` / `isekai_gamble`).
    #[serde(default)]
    pub h0aw_tickets: f64,
    /// `state.held_e015`: held `e015` wisps opened by `open_e015`.
    #[serde(default)]
    pub held_e015: f64,
    /// Egghead (`n009`) urgency derived strictly from map-visible timers (`0.0` idle, `0.5` armed,
    /// `0.5..=1.0` over the 240 s kill deadline once live).
    #[serde(default)]
    pub story_egghead_urgency: f64,
    /// Normal dig luck stack (`state.normal_dig_stack`).
    #[serde(default)]
    pub dig_stack: f64,
    /// Number of active/equipped help/dig items (`state.active_items.len()`).
    #[serde(default)]
    pub active_items_count: f64,
    /// Helpshop KC mana (`state.kc_mana`).
    #[serde(default)]
    pub kc_mana: f64,
    /// Vegapunk Lab passive stack (`state.hero_aj`).
    #[serde(default)]
    pub hero_aj: f64,
}

impl Observation {
    /// Rawcode -> count, in the army list's order of first appearance.
    pub fn army_counts(&self) -> BTreeMap<String, u32> {
        let mut counts: BTreeMap<String, u32> = BTreeMap::new();
        for raw in &self.army {
            *counts.entry(raw.clone()).or_insert(0) += 1;
        }
        counts
    }

    pub(crate) fn unit(&self, id: &str) -> Option<&UnitObs> {
        let uid: u32 = id.parse().ok()?;
        self.units.iter().find(|unit| unit.id == uid)
    }
}

// ---------------------------------------------------------------------------------------------
// Embedded oracle tables
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RawRecipe {
    needs: BTreeMap<String, i64>,
    gold: f64,
    wood: f64,
    outputs: Vec<(String, i64)>,
}

#[derive(Debug, Deserialize)]
struct RawTables {
    schema: Vec<String>,
    schema_sha256: String,
    unit_catalog: Vec<String>,
    upgrade_keys: Vec<String>,
    fuse_catalog: Vec<String>,
    research_catalog: Vec<String>,
    hidden_catalog: Vec<String>,
    action_kinds: Vec<String>,
    select_raws: Vec<String>,
    exchange_spells: Vec<String>,
    exchange_spells_v25: Vec<String>,
    nv_trait_actions: Vec<String>,
    trait_spells: Vec<String>,
    recipes: HashMap<String, RawRecipe>,
    recipe_costs: HashMap<String, [f64; 2]>,
    unit_stats: HashMap<String, [f64; 3]>,
    upgrade_bonus: HashMap<String, Vec<(String, f64, f64)>>,
    supported_traits: HashMap<String, Vec<String>>,
    oo: Vec<String>,
    board_index: HashMap<String, i64>,
    costs: HashMap<String, f64>,
    ifct_lv_step: f64,
    ifct_rows: HashMap<String, u32>,
    research_cost: HashMap<String, [f64; 3]>,
}

/// Recipe data the fuse features need.
#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub needs: BTreeMap<String, i64>,
    pub gold: f64,
    pub wood: f64,
    pub outputs: Vec<(String, i64)>,
}

/// Precomputed static recipe metadata for map-visible combination-tree features.
#[derive(Debug, Clone)]
struct RecipeMeta {
    ability: String,
    needs: Vec<(String, u32)>,
    need_sum: f64,
    output_strength: f64,
    output_potential: f64,
}

impl RecipeMeta {
    #[inline]
    fn need_for(&self, raw: &str) -> u32 {
        self.needs
            .iter()
            .find(|(unit_raw, _)| unit_raw == raw)
            .map(|(_, qty)| *qty)
            .unwrap_or(0)
    }
}

const MAX_TREE_DEPTH: usize = 6;
const TREE_PROTECT_THRESHOLD: f64 = 0.45;
const TREE_STEP_THRESHOLD: f64 = 0.50;
const TREE_TOP_TARGETS: usize = 6;
const TREE_BITSET_WORDS: usize = 8; // 512 bits; learner_v28 has ~268 distinct recipe units.

/// Compact fixed-size bitset over dense combination-tree unit IDs (`0..num_units`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct UnitBitset([u64; TREE_BITSET_WORDS]);

impl UnitBitset {
    #[inline]
    fn set(&mut self, id: usize) {
        self.0[id >> 6] |= 1u64 << (id & 63);
    }

    #[inline]
    fn contains(&self, id: usize) -> bool {
        (self.0[id >> 6] & (1u64 << (id & 63))) != 0
    }

    #[inline]
    fn union_with(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(other.0.iter()) {
            *a |= *b;
        }
    }

    #[inline]
    fn overlaps(&self, other: &Self) -> bool {
        self.0
            .iter()
            .zip(other.0.iter())
            .any(|(&a, &b)| (a & b) != 0)
    }

    #[inline]
    fn for_each_set(&self, mut f: impl FnMut(usize)) {
        for (word_idx, &word) in self.0.iter().enumerate() {
            let mut w = word;
            let base = word_idx << 6;
            while w != 0 {
                let tz = w.trailing_zeros() as usize;
                f(base + tz);
                w &= w - 1;
            }
        }
    }
}

/// One precomputed high-tier target recipe (`dps >= 25k`, `%HP boss proc`, or `armor_shred >= 40`).
#[derive(Debug, Clone)]
struct HighTarget {
    out_id: usize,
    needs: Vec<(usize, u32)>,
    tier_weight: f64,
    is_legend_or_boss_pct: bool,
    is_mythic: bool,
    total_base_units: f64,
    subtree_mask: UnitBitset,
}

/// Precomputed recursive combination-tree ("조합도우미") index, built once in [`tables()`].
#[derive(Debug)]
struct ComboTree {
    num_units: usize,
    unit_id_by_raw: HashMap<String, usize>,
    /// Deterministic canonical producer recipe direct needs `(unit_id, qty)` per unit ID.
    canonical_producer: Vec<Option<Vec<(usize, u32)>>>,
    /// Leaf-equivalent base cost of unit `u` when evaluated at recursion depth `0..=MAX_TREE_DEPTH`.
    base_cost_by_depth: [Vec<f64>; MAX_TREE_DEPTH + 1],
    /// Height from unit `u` to its deepest leaf (`> MAX_TREE_DEPTH` if cyclic or deeper than cap).
    unit_height: Vec<u8>,
    /// Bitset of `u` and all units in `u`'s canonical recipe subtree.
    unit_subtree_mask: Vec<UnitBitset>,
    /// Tier weight for `u` if `u` itself qualifies as a high-tier target.
    unit_high_tier_weight: Vec<Option<f64>>,
    /// All high-tier target recipes in deterministic ability-id order.
    high_targets: Vec<HighTarget>,
}

/// Per-decision recursive combination-tree summary, computed ONCE in [`compute_state_features`].
#[derive(Debug, Clone)]
struct TreeState {
    closest_legend_completion: f64,
    closest_mythic_completion: f64,
    missing_demand: Vec<f64>,
    protected_priority: Vec<f64>,
    protected_needed: Vec<u32>,
    direct_high_step_half: UnitBitset,
    top_targets: Vec<(usize, f64)>,
}

const AURA_MASK_WORDS: usize = 4; // 256 bits; ample for distinct AHad / AOae / ACac / AHab / AUau IDs.

/// Compact fixed-size bitmask over distinct non-stacking aura ability IDs for O(1) checks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct AuraMask([u64; AURA_MASK_WORDS]);

impl AuraMask {
    #[inline]
    fn set(&mut self, id: usize) {
        if id < AURA_MASK_WORDS * 64 {
            self.0[id >> 6] |= 1u64 << (id & 63);
        }
    }

    #[inline]
    fn contains(&self, id: usize) -> bool {
        id < AURA_MASK_WORDS * 64 && (self.0[id >> 6] & (1u64 << (id & 63))) != 0
    }
}

/// Pure map-visible unit-card & skill specs derived once from `MapData::global()` (`war3map.w3u`,
/// `war3map.w3a`, `skills`, and `war3map-recovered.j` `OcF` handlers + `AEme` morph union) in
/// [`tables()`]. Zero per-step parsing and zero strategy hardcoding.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct UnitCardSpec {
    stun_power: f64,
    slow_power: f64,
    aoe_line_clear: f64,
    is_magic_or_univ: bool,
    proc_armor_shred: f64,
    as_buff_credit: f64,
    dmg_buff_credit: f64,
    magic_amp: f64,
    all_dmg_amp: f64,
    pct_hp_or_execute: f64,
    single_hit_burst: f64,
    uses_mana: bool,
    economy_skill: bool,
    is_air: bool,
    is_hero_xp: bool,
    range_norm: f64,
    speed_norm: f64,
    raw_speed: f64,
}

impl UnitCardSpec {
    /// Union across `AEme` metamorphosis `(normal, alternate)` forms so base forms expose the
    /// alternate form's skills/auras/damage profile.
    fn union_with(&mut self, other: Self) {
        self.stun_power = self.stun_power.max(other.stun_power);
        self.slow_power = self.slow_power.max(other.slow_power);
        self.aoe_line_clear = self.aoe_line_clear.max(other.aoe_line_clear);
        self.is_magic_or_univ |= other.is_magic_or_univ;
        self.proc_armor_shred = self.proc_armor_shred.max(other.proc_armor_shred);
        self.as_buff_credit = self.as_buff_credit.max(other.as_buff_credit);
        self.dmg_buff_credit = self.dmg_buff_credit.max(other.dmg_buff_credit);
        self.magic_amp = self.magic_amp.max(other.magic_amp);
        self.all_dmg_amp = self.all_dmg_amp.max(other.all_dmg_amp);
        self.pct_hp_or_execute = self.pct_hp_or_execute.max(other.pct_hp_or_execute);
        self.single_hit_burst = self.single_hit_burst.max(other.single_hit_burst);
        self.uses_mana |= other.uses_mana;
        self.economy_skill |= other.economy_skill;
        self.is_air |= other.is_air;
        self.is_hero_xp |= other.is_hero_xp;
        self.range_norm = self.range_norm.max(other.range_norm);
        self.speed_norm = self.speed_norm.max(other.speed_norm);
        self.raw_speed = self.raw_speed.max(other.raw_speed);
    }
}

/// Per-decision army synergy summary, computed ONCE in [`compute_state_features`].
#[derive(Debug, Clone, Copy, Default)]
struct ArmySynergy {
    owned_shred_abilities: AuraMask,
    owned_as_auras: AuraMask,
    owned_dmg_auras: AuraMask,
    owned_mana_regen_auras: AuraMask,
    owned_hp_regen_auras: AuraMask,
    army_stun_power: f64,
    army_slow_power: f64,
    army_aoe_dps_frac: f64,
    army_physical_dps_frac: f64,
    army_proc_armor_shred: f64,
    army_as_aura: f64,
    army_dmg_aura: f64,
    army_magic_amp: f64,
    army_all_dmg_amp: f64,
    army_burst_power: f64,
    army_mana_regen: f64,
    army_mana_users_frac: f64,
    army_hp_regen_aura: f64,
    has_air_unit: f64,
    army_min_speed: f64,
}

/// Oracle-derived tables, parsed once.
#[derive(Debug)]
struct Tables {
    schema: Vec<String>,
    schema_sha256: String,
    schema_index: HashMap<String, usize>,
    unit_catalog: Vec<String>,
    upgrade_keys: Vec<String>,
    fuse_index: HashMap<String, usize>,
    research_catalog: Vec<String>,
    hidden_catalog: Vec<String>,
    research_index: HashMap<String, usize>,
    hidden_index: HashMap<String, usize>,
    action_kinds: Vec<String>,
    select_raws: Vec<String>,
    exchange_spells: Vec<String>,
    exchange_spells_v25: Vec<String>,
    nv_trait_actions: Vec<String>,
    trait_spells: Vec<String>,
    recipes: HashMap<String, Recipe>,
    recipe_costs: HashMap<String, [f64; 2]>,
    unit_stats: HashMap<String, [f64; 3]>,
    unit_potentials: HashMap<String, f64>,
    recipe_metas: Vec<RecipeMeta>,
    recipes_by_need: HashMap<String, Vec<usize>>,
    combo_tree: ComboTree,
    upgrade_bonus: HashMap<String, Vec<(String, f64, f64)>>,
    research_targets: HashMap<String, Vec<(String, f64, f64)>>,
    /// Map-visible `AHad` enemy armor-reduction auras per unit rawcode: `(ability_id, positive_shred)`.
    armor_shred_auras: HashMap<String, Vec<(String, f64)>>,
    /// Precomputed deduplicated `(bit_id, positive_shred)` per unit for O(1) bitmask checks (includes `AEme` morph union).
    armor_shred_bits: HashMap<String, Vec<(usize, f64)>>,
    /// Precomputed deduplicated `(bit_id, as_bonus)` per unit for distinct `AOae` attack-speed auras.
    as_aura_bits: HashMap<String, Vec<(usize, f64)>>,
    /// Precomputed deduplicated `(bit_id, dmg_pct)` per unit for distinct `ACac` % damage auras.
    dmg_aura_bits: HashMap<String, Vec<(usize, f64)>>,
    /// Precomputed deduplicated `(bit_id, mana_per_sec)` per unit for distinct `AHab` brilliance auras.
    mana_regen_aura_bits: HashMap<String, Vec<(usize, f64)>>,
    /// Precomputed deduplicated `(bit_id, life_regen_pct)` per unit for distinct `AUau` unholy auras.
    hp_regen_aura_bits: HashMap<String, Vec<(usize, f64)>>,
    /// Precomputed pure map-visible unit-card & skill specs (`stun`, `slow`, `aoe`, `magic/univ`, amps, burst, mana, regen, econ, air, hero, range/speed).
    unit_card_specs: HashMap<String, UnitCardSpec>,
    /// Units with a map-visible %HP boss-proc skill (e.g. `h0CK`, 2.5% boss current HP UNIVERSAL).
    boss_pct_units: HashSet<String>,
    /// Base `ua1b` damage for units outside the frozen 262-unit `unit_stats` table (used by
    /// `alchemy:unit_dps_norm` without altering slots `0..1049`).
    extra_unit_base_dps: HashMap<String, f64>,
    supported_traits: HashMap<String, String>,
    oo: HashSet<String>,
    board_index: HashMap<String, i64>,
    costs: HashMap<String, f64>,
    ifct_lv_step: f64,
    ifct_rows: HashMap<String, u32>,
    research_cost: HashMap<String, [f64; 3]>,
}

const EXTRA_ACTIONS: [&str; 2] = ["buy_h0ax", "buy_h0al"];
/// Actions the mask can offer that have no slot of their own anywhere in the schema.
///
/// [`EXTRA_ACTIONS`] must stay at two, so `buy_h0aw` cannot join it: those two names are one-hot
/// slots inside the golden-pinned 1,016 values, and a third entry would shift every later block.
/// It does not need a slot to be learnable, because its price already reaches the shared
/// `action:gold_cost`/`action:wood_cost` rows through [`action_cost`]: 3,500 gold and 5 lumber
/// against `buy_h0ax`'s 100, so the policy can tell the two purchase rows apart. Without this
/// entry the mask offered the ticket (`env.rs` `build_mask` `h0aw_tickets > 0`), the decoder
/// accepted it (`ActionKind::BuyH0Aw`), and the learner silently refused it: a legal purchase the
/// policy could never make.
const UNSLOTTED_ACTIONS: [&str; 1] = ["buy_h0aw"];
/// Actions the policy may choose that have no slot in the frozen 1,016-value oracle block.
///
/// [`EXTRA_ACTIONS`] must not grow: those two names are one-hot slots inside the golden-pinned
/// 1,016 values, so a third entry shifts every later block and breaks `feature_golden.json`.
/// `ascend` is conditioned by its own interaction row (`interaction:trait_points:ascend`), which is
/// where its signal lives, so it only needs the vocabulary gate here. `story_attack` is the same
/// shape: its signal is `interaction:story_stage:story_attack`.
const VOCAB_ONLY_ACTIONS: [&str; 2] = ["ascend", "story_attack"];
const NAVI_ACTIONS: [&str; 4] = [
    "navi:UPo:3",
    "trait_engineering",
    "open_wisp",
    "open_evolution",
];
const HELD_ITEM_ACTIONS: [&str; 3] = ["open_e017", "open_e019", "open_e016"];
const E015_ACTION: &str = "open_e015";
const FORTUNE_ACTION: &str = "fortune";
const CLOCK_ACTION: &str = "wait";
const E01A_ACTIONS: [&str; 3] = ["open_e01A:mc", "open_e01A:Gc", "open_e01A:rc"];
/// The 미션 shop `h07A`'s seven tickets (`crate::mission`), offered as `mission:<ticket>`.
///
/// They have no slot in the frozen 1,016-value oracle block, so they join the vocabulary gate the
/// same way `ascend` and `story_attack` do: [`is_vocab_action`] must accept them or the mask would
/// offer a purchase the learner silently refuses. Their price is zero (`war3map.w3u` `ugol=0` on
/// every ticket), so [`action_cost`] adds no cost row for them.
const MISSION_ACTIONS: [&str; 7] = [
    "mission:H0AS",
    "mission:H0AU",
    "mission:H0AP",
    "mission:H0AR",
    "mission:H0AT",
    "mission:H0AO",
    "mission:H0AQ",
];
const ITEM_FLAG_IDS: [&str; 3] = ["AI00", "AI01", "AI02"];
const MOVE_TARGETS: [&str; 4] = ["entry", "exit", "oc", "start"];

fn compute_unit_potentials(
    recipes: &HashMap<String, Recipe>,
    stats: &HashMap<String, [f64; 3]>,
) -> HashMap<String, f64> {
    fn walk(
        unit: &str,
        recipes: &HashMap<String, Recipe>,
        stats: &HashMap<String, [f64; 3]>,
        memo: &mut HashMap<String, f64>,
        depth: usize,
    ) -> f64 {
        if let Some(cached) = memo.get(unit) {
            return *cached;
        }
        if depth > 8 {
            return stats.get(unit).map(|row| row[0]).unwrap_or(0.0);
        }
        let own = stats.get(unit).map(|row| row[0]).unwrap_or(0.0);
        memo.insert(unit.to_owned(), own);
        let mut best = own;
        for recipe in recipes.values() {
            if !recipe.needs.contains_key(unit) {
                continue;
            }
            for (out, _) in &recipe.outputs {
                best = best.max(walk(out, recipes, stats, memo, depth + 1));
            }
        }
        memo.insert(unit.to_owned(), best);
        best
    }
    let mut keys: Vec<&String> = stats.keys().collect();
    keys.sort();
    let mut built = HashMap::new();
    for raw in keys {
        walk(raw, recipes, stats, &mut built, 0);
    }
    built
}

/// Static MSF research cascade table from `war3map-recovered.j::function MSF` (used as fallback
/// when the unpacked map directory is absent; live `MapData::global().upgrades.cascades` is read
/// directly when available).
const MSF_RESEARCH_CASCADES: &[(&str, &[&str])] = &[
    (
        "R000",
        &["R02V", "R01X", "R01J", "R01Z", "R02B", "R02S", "R01Y", "R001"],
    ),
    ("R002", &["R023", "R020"]),
    ("R003", &["R00C", "R005", "R02W", "R00D", "R02J"]),
    ("R004", &["R022", "R006", "R02Q", "R01T", "R01U"]),
];

/// Static fallback `AHad` enemy armor-reduction table extracted from `war3map.w3a`/`war3map.w3u`
/// (`MapData::global().auras` is preferred when available).
const FALLBACK_ARMOR_SHRED_AURAS: &[(&str, &[(&str, f64)])] = &[
    ("H08E", &[("A0B0", 45.0)]),
    ("H091", &[("A0OI", 50.0)]),
    ("H092", &[("A0M4", 35.0)]),
    ("H093", &[("A0OI", 50.0)]),
    ("H094", &[("A0PK", 25.0)]),
    ("H098", &[("A0B0", 45.0)]),
    ("H09B", &[("A0OS", 8.0), ("A0OR", 22.0)]),
    ("H09C", &[("A0OS", 8.0), ("A0OR", 22.0)]),
    ("H09D", &[("A0CF", 60.0)]),
    ("H09F", &[("A0QE", 30.0)]),
    ("H0AB", &[("A034", 40.0)]),
    ("H0B6", &[("A0OI", 50.0)]),
    ("H0BD", &[("A12A", 25.0)]),
    ("H0BE", &[("A12A", 25.0)]),
    ("H0BK", &[("A0UL", 35.0)]),
    ("H0BL", &[("A15G", 35.0)]),
    ("H0BO", &[("A15G", 35.0)]),
    ("H0BT", &[("A0QE", 30.0)]),
    ("H0BZ", &[("A12A", 25.0)]),
    ("H0C0", &[("A12A", 25.0)]),
    ("e03D", &[("A0GU", 18.0)]),
    ("e05Q", &[("A05Y", 10.0)]),
    ("e0CO", &[("A05Y", 10.0)]),
    ("h016", &[("A08N", 3.0)]),
    ("h01E", &[("A0EO", 3.0)]),
    ("h01U", &[("A0FM", 10.0)]),
    ("h02O", &[("A0AP", 33.0)]),
    ("h02W", &[("A09K", 10.0), ("A09J", 45.0)]),
    ("h02Z", &[("A09H", 12.0)]),
    ("h038", &[("A08U", 30.0)]),
    ("h03A", &[("A06Q", 20.0)]),
    ("h03B", &[("A06I", 15.0), ("A06H", 45.0)]),
    ("h03F", &[("A060", 20.0)]),
    ("h03H", &[("A08W", 25.0)]),
    ("h03K", &[("A0CU", 18.0)]),
    ("h03M", &[("A0DN", 20.0)]),
    ("h03N", &[("A0GJ", 25.0)]),
    ("h03O", &[("A0DF", 11.0)]),
    ("h03S", &[("A06E", 27.0)]),
    ("h03T", &[("A0G4", 18.0)]),
    ("h03U", &[("A0BE", 20.0)]),
    ("h03Y", &[("A0DF", 11.0)]),
    ("h043", &[("A0GW", 25.0)]),
    ("h045", &[("A0H5", 12.0)]),
    ("h049", &[("A0J7", 20.0)]),
    ("h04A", &[("A0SB", 45.0)]),
    ("h04J", &[("A0JP", 60.0)]),
    ("h04U", &[("A0T9", 15.0)]),
    ("h05A", &[("A0NJ", 30.0)]),
    ("h05B", &[("A0TN", 35.0)]),
    ("h05C", &[("A0NR", 35.0)]),
    ("h05F", &[("A031", 25.0)]),
    ("h05I", &[("A0TF", 38.0)]),
    ("h05L", &[("A0FW", 10.0)]),
    ("h05Q", &[("A0LM", 25.0)]),
    ("h05V", &[("A14K", 40.0)]),
    ("h05W", &[("A0R8", 11.0)]),
    ("h070", &[("A0YX", 15.0)]),
    ("h076", &[("A0DF", 11.0)]),
    ("h07I", &[("A0VR", 30.0)]),
    ("h083", &[("A0X8", 20.0)]),
    ("h08L", &[("A0PM", 7.0)]),
    ("h08Q", &[("A0MZ", 25.0)]),
    ("h09R", &[("A0XD", 25.0)]),
    ("h09U", &[("A0NR", 35.0)]),
    ("h09X", &[("A132", 5.0)]),
    ("h0A0", &[("A146", 20.0)]),
    ("h0A2", &[("A0W2", 44.0)]),
    ("h0A3", &[("A13U", 35.0)]),
    ("h0AH", &[("A132", 5.0)]),
    ("h0AV", &[("A09P", 45.0)]),
    ("h0B9", &[("A0BU", 5.0)]),
    ("h0CM", &[("A0HK", 22.0)]),
];

const FALLBACK_BOSS_PCT_UNITS: &[&str] = &["h0CK"];

/// Build `research_targets` with full MSF upgrade-cascade expansion.
///
/// When `parent` triggers cascaded child upgrades (e.g. `R000` -> 8 children, `R002` -> 2,
/// `R003` -> 5, `R004` -> 5), researching one level of `parent` increments both `parent` and every
/// cascaded child by +1 level (`or_ordr_core::upgrades::UpgradeTable::research`), so each affected
/// unit receives the summed `(base, per_level)` delta across `[parent] + children` while being
/// counted once in `research:army_affected_count`.
fn build_expanded_research_targets(
    direct: &HashMap<String, Vec<(String, f64, f64)>>,
    cascades: &HashMap<String, Vec<String>>,
) -> HashMap<String, Vec<(String, f64, f64)>> {
    let mut parents: BTreeSet<&str> = BTreeSet::new();
    for uid in direct.keys() {
        parents.insert(uid.as_str());
    }
    for uid in cascades.keys() {
        parents.insert(uid.as_str());
    }
    let mut expanded: HashMap<String, Vec<(String, f64, f64)>> = HashMap::new();
    for parent in parents {
        let mut uid_chain: Vec<&str> = vec![parent];
        if let Some(children) = cascades.get(parent) {
            for child in children {
                if !uid_chain.contains(&child.as_str()) {
                    uid_chain.push(child.as_str());
                }
            }
        }
        let mut per_unit: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        for uid in uid_chain {
            if let Some(entries) = direct.get(uid) {
                for (unit_raw, base, per_level) in entries {
                    let slot = per_unit.entry(unit_raw.clone()).or_insert((0.0, 0.0));
                    slot.0 += *base;
                    slot.1 += *per_level;
                }
            }
        }
        if !per_unit.is_empty() {
            let rows = per_unit
                .into_iter()
                .map(|(unit_raw, (base, per_level))| (unit_raw, base, per_level))
                .collect();
            expanded.insert(parent.to_owned(), rows);
        }
    }
    expanded
}

fn distinct_armor_shred(
    raw: &str,
    armor_shred_auras: &HashMap<String, Vec<(String, f64)>>,
) -> f64 {
    let Some(auras) = armor_shred_auras.get(raw) else {
        return 0.0;
    };
    let mut seen: Vec<(&str, f64)> = Vec::new();
    for (ability, shred) in auras {
        if let Some(slot) = seen.iter_mut().find(|(id, _)| *id == ability.as_str()) {
            slot.1 = slot.1.max(*shred);
        } else {
            seen.push((ability.as_str(), *shred));
        }
    }
    seen.iter().map(|(_, shred)| *shred).sum()
}

#[inline]
fn high_target_tier_weight(dps: f64, is_boss_pct: bool, armor_shred: f64) -> Option<f64> {
    if dps >= 100_000.0 || is_boss_pct {
        Some(1.0)
    } else if dps >= 25_000.0 {
        Some(0.75)
    } else if armor_shred >= 40.0 {
        Some(0.6)
    } else {
        None
    }
}

fn reaches_unit(
    start: usize,
    target: usize,
    depth: usize,
    visited: &UnitBitset,
    canonical_producer: &[Option<Vec<(usize, u32)>>],
) -> bool {
    if start == target {
        return true;
    }
    if depth >= MAX_TREE_DEPTH || visited.contains(start) {
        return false;
    }
    let Some(needs) = canonical_producer[start].as_deref() else {
        return false;
    };
    let mut next_vis = *visited;
    next_vis.set(start);
    needs
        .iter()
        .any(|&(v, _)| reaches_unit(v, target, depth + 1, &next_vis, canonical_producer))
}

fn calc_base_cost(
    u: usize,
    depth: usize,
    visited: &UnitBitset,
    canonical_producer: &[Option<Vec<(usize, u32)>>],
) -> f64 {
    if depth >= MAX_TREE_DEPTH || visited.contains(u) {
        return 1.0;
    }
    let Some(needs) = canonical_producer[u].as_deref() else {
        return 1.0;
    };
    let mut next_vis = *visited;
    next_vis.set(u);
    let sum: f64 = needs
        .iter()
        .map(|&(v, q)| f64::from(q) * calc_base_cost(v, depth + 1, &next_vis, canonical_producer))
        .sum();
    sum.max(1.0)
}

fn calc_height_and_mask(
    u: usize,
    visited: &UnitBitset,
    canonical_producer: &[Option<Vec<(usize, u32)>>],
) -> (u8, UnitBitset) {
    if visited.contains(u) {
        return ((MAX_TREE_DEPTH + 1) as u8, UnitBitset::default());
    }
    let mut mask = UnitBitset::default();
    mask.set(u);
    let Some(needs) = canonical_producer[u].as_deref() else {
        return (0, mask);
    };
    let mut next_vis = *visited;
    next_vis.set(u);
    let mut max_child_height = 0u8;
    for &(v, _) in needs {
        let (ch, cm) = calc_height_and_mask(v, &next_vis, canonical_producer);
        max_child_height = max_child_height.max(ch);
        mask.union_with(&cm);
    }
    let height = max_child_height
        .saturating_add(1)
        .min((MAX_TREE_DEPTH + 1) as u8);
    (height, mask)
}

fn collect_subtree_mask(
    u: usize,
    depth: usize,
    visited: &UnitBitset,
    canonical_producer: &[Option<Vec<(usize, u32)>>],
    out_mask: &mut UnitBitset,
) {
    out_mask.set(u);
    if depth >= MAX_TREE_DEPTH || visited.contains(u) {
        return;
    }
    let Some(needs) = canonical_producer[u].as_deref() else {
        return;
    };
    let mut next_vis = *visited;
    next_vis.set(u);
    for &(v, _) in needs {
        collect_subtree_mask(v, depth + 1, &next_vis, canonical_producer, out_mask);
    }
}

fn build_combo_tree(
    sorted_abilities: &[&String],
    recipes: &HashMap<String, Recipe>,
    unit_stats: &HashMap<String, [f64; 3]>,
    extra_unit_base_dps: &HashMap<String, f64>,
    armor_shred_auras: &HashMap<String, Vec<(String, f64)>>,
    boss_pct_units: &HashSet<String>,
    select_raws: &[String],
) -> ComboTree {
    let mut all_units: BTreeSet<String> = BTreeSet::new();
    for raw in select_raws {
        all_units.insert(raw.clone());
    }
    for &ability in sorted_abilities {
        let recipe = &recipes[ability];
        for (raw, &qty) in &recipe.needs {
            if qty > 0 {
                all_units.insert(raw.clone());
            }
        }
        if let Some((out_raw, _)) = recipe.outputs.first() {
            all_units.insert(out_raw.clone());
        }
    }

    let unit_raws: Vec<String> = all_units.into_iter().collect();
    let num_units = unit_raws.len();
    assert!(
        num_units <= TREE_BITSET_WORDS * 64,
        "combo tree unit count {num_units} exceeds bitset capacity {}",
        TREE_BITSET_WORDS * 64
    );
    let unit_id_by_raw: HashMap<String, usize> = unit_raws
        .iter()
        .enumerate()
        .map(|(id, raw)| (raw.clone(), id))
        .collect();

    let unit_dps = |raw: &str| -> f64 {
        unit_stats
            .get(raw)
            .map(|stats| stats[0])
            .or_else(|| extra_unit_base_dps.get(raw).copied())
            .unwrap_or(0.0)
    };

    let mut unit_high_tier_weight: Vec<Option<f64>> = Vec::with_capacity(num_units);
    for raw in &unit_raws {
        let dps = unit_dps(raw);
        let is_boss_pct = boss_pct_units.contains(raw);
        let shred = distinct_armor_shred(raw, armor_shred_auras);
        unit_high_tier_weight.push(high_target_tier_weight(dps, is_boss_pct, shred));
    }

    // Group candidate recipes by output unit ID in deterministic lowest-ability-id order.
    let mut candidates_by_out: Vec<Vec<Vec<(usize, u32)>>> = vec![Vec::new(); num_units];
    for &ability in sorted_abilities {
        let recipe = &recipes[ability];
        let Some((out_raw, _)) = recipe.outputs.first() else {
            continue;
        };
        let out_id = unit_id_by_raw[out_raw];
        let needs: Vec<(usize, u32)> = recipe
            .needs
            .iter()
            .filter(|(_, &qty)| qty > 0)
            .map(|(raw, &qty)| (unit_id_by_raw[raw], qty as u32))
            .collect();
        if !needs.is_empty() && !needs.iter().any(|&(id, _)| id == out_id) {
            candidates_by_out[out_id].push(needs);
        }
    }

    let mut canonical_producer: Vec<Option<Vec<(usize, u32)>>> = vec![None; num_units];
    for (out_id, candidates) in candidates_by_out.into_iter().enumerate() {
        for needs in candidates {
            let mut vis = UnitBitset::default();
            vis.set(out_id);
            let creates_cycle = needs
                .iter()
                .any(|&(v, _)| reaches_unit(v, out_id, 1, &vis, &canonical_producer));
            if !creates_cycle {
                canonical_producer[out_id] = Some(needs);
                break;
            }
        }
    }

    let base_cost_by_depth: [Vec<f64>; MAX_TREE_DEPTH + 1] = std::array::from_fn(|depth| {
        let empty = UnitBitset::default();
        (0..num_units)
            .map(|u| calc_base_cost(u, depth, &empty, &canonical_producer))
            .collect()
    });

    let mut unit_height: Vec<u8> = Vec::with_capacity(num_units);
    let mut unit_subtree_mask: Vec<UnitBitset> = Vec::with_capacity(num_units);
    let empty = UnitBitset::default();
    for u in 0..num_units {
        let (h, m) = calc_height_and_mask(u, &empty, &canonical_producer);
        unit_height.push(h);
        unit_subtree_mask.push(m);
    }

    let mut high_targets: Vec<HighTarget> = Vec::new();
    for &ability in sorted_abilities {
        let recipe = &recipes[ability];
        let Some((out_raw, _)) = recipe.outputs.first() else {
            continue;
        };
        let dps = unit_dps(out_raw);
        let is_boss_pct = boss_pct_units.contains(out_raw);
        let shred = distinct_armor_shred(out_raw, armor_shred_auras);
        let Some(tier_weight) = high_target_tier_weight(dps, is_boss_pct, shred) else {
            continue;
        };
        let out_id = unit_id_by_raw[out_raw];
        let needs: Vec<(usize, u32)> = recipe
            .needs
            .iter()
            .filter(|(_, &qty)| qty > 0)
            .map(|(raw, &qty)| (unit_id_by_raw[raw], qty as u32))
            .collect();
        if needs.is_empty() {
            continue;
        }
        let mut vis = UnitBitset::default();
        vis.set(out_id);
        let total_base_units = needs
            .iter()
            .map(|&(v, q)| f64::from(q) * calc_base_cost(v, 1, &vis, &canonical_producer))
            .sum::<f64>()
            .max(1.0);
        let mut subtree_mask = UnitBitset::default();
        for &(v, _) in &needs {
            collect_subtree_mask(v, 1, &vis, &canonical_producer, &mut subtree_mask);
        }
        high_targets.push(HighTarget {
            out_id,
            needs,
            tier_weight,
            is_legend_or_boss_pct: dps >= 25_000.0 || is_boss_pct,
            is_mythic: dps >= 100_000.0,
            total_base_units,
            subtree_mask,
        });
    }

    ComboTree {
        num_units,
        unit_id_by_raw,
        canonical_producer,
        base_cost_by_depth,
        unit_height,
        unit_subtree_mask,
        unit_high_tier_weight,
        high_targets,
    }
}

#[derive(Debug, Default)]
struct OcfSummary {
    dt_normal_count: u32,
    dt_magic_or_univ_count: u32,
    has_aoe: bool,
    has_let: bool,
    has_het: bool,
    has_small_let: bool,
    has_out_lower: bool,
    has_out_upper: bool,
    has_qet: bool,
    has_egf: bool,
    has_pct_hp: bool,
    uses_mana: bool,
    has_economy: bool,
    max_single_hit_dmg: f64,
    referenced_ids: Vec<String>,
}

fn decode_fourcc_hex(hex8: &str) -> Option<String> {
    if hex8.len() != 8 {
        return None;
    }
    let val = u32::from_str_radix(hex8, 16).ok()?;
    decode_fourcc_u32(val)
}

fn decode_fourcc_u32(val: u32) -> Option<String> {
    let bytes = val.to_be_bytes();
    if bytes.iter().all(|b| b.is_ascii_graphic()) {
        std::str::from_utf8(&bytes).ok().map(str::to_owned)
    } else {
        None
    }
}

fn is_jass_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn jass_identifiers(s: &str) -> impl Iterator<Item = &str> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    std::iter::from_fn(move || {
        while i < bytes.len() && !is_jass_ident(bytes[i]) {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        let start = i;
        while i < bytes.len() && is_jass_ident(bytes[i]) {
            i += 1;
        }
        Some(&s[start..i])
    })
}

fn extract_max_literal_damage(line: &str) -> f64 {
    // Scan `aVo(..., <amount>, ...)` or `UnitDamageTarget(..., <amount>, ...)` for real literals.
    let mut best = 0.0f64;
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            let mut has_dot = false;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                if bytes[i] == b'.' {
                    has_dot = true;
                }
                i += 1;
            }
            if has_dot {
                let prev_ok = start == 0 || !is_jass_ident(bytes[start - 1]);
                let next_ok = i == bytes.len() || !is_jass_ident(bytes[i]);
                if prev_ok && next_ok {
                    if let Ok(v) = line[start..i].parse::<f64>() {
                        if v.is_finite() && v > best && v <= 50_000_000.0 {
                            best = v;
                        }
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    best
}

fn analyze_ocf_scripts(
    map: &or_ordr_core::episode::MapData,
) -> HashMap<String, OcfSummary> {
    use std::collections::VecDeque;

    let script = &map.script;
    let mut fns: HashMap<&str, &str> = HashMap::with_capacity(4096);
    let mut var_to_fn: HashMap<&str, &str> = HashMap::with_capacity(2500);
    let mut trig_to_fns: HashMap<&str, Vec<&str>> = HashMap::with_capacity(1024);
    let mut unit_to_roots: HashMap<String, Vec<&str>> = HashMap::with_capacity(300);
    let mut ability_to_roots: HashMap<String, Vec<&str>> = HashMap::with_capacity(128);

    let mut cur_fn: Option<(&str, usize)> = None;
    let base_ptr = script.as_ptr() as usize;

    for raw_line in script.lines() {
        let line = raw_line.trim();
        let line_start = raw_line.as_ptr() as usize - base_ptr;
        let line_end = line_start + raw_line.len();

        if let Some(rest) = line.strip_prefix("function ") {
            if let Some(name) = rest.split_whitespace().next() {
                cur_fn = Some((name, line_start));
            }
        } else if line == "endfunction" {
            if let Some((name, start)) = cur_fn.take() {
                fns.insert(name, &script[start..line_end]);
            }
        }

        // `set <var>=function <fn>`
        if let Some(rest) = line.strip_prefix("set ") {
            if let Some((lhs, rhs)) = rest.split_once("=function ") {
                let var = lhs.trim();
                let fn_name = rhs.trim();
                if !var.is_empty() && !fn_name.is_empty() {
                    var_to_fn.insert(var, fn_name);
                }
            }
        }

        // `call TriggerAddAction(<trig>,<act>)`
        if let Some(idx) = line.find("TriggerAddAction(") {
            let after = &line[idx + "TriggerAddAction(".len()..];
            if let Some(close) = after.find(')') {
                if let Some((t, a)) = after[..close].split_once(',') {
                    let trig = t.trim();
                    let act = a.trim().strip_prefix("function ").unwrap_or(a.trim()).trim();
                    if !trig.is_empty() && !act.is_empty() {
                        trig_to_fns.entry(trig).or_default().push(act);
                    }
                }
            }
        }

        // `call OcF($XXXXXXXX,<var>)`
        if let Some(idx) = line.find("call OcF($") {
            let after = &line[idx + "call OcF($".len()..];
            if after.len() >= 10 {
                if let Some((hex8, rest)) = after.split_once(',') {
                    if let Some(close) = rest.find(')') {
                        let var = rest[..close].trim();
                        if let Some(unit_raw) = decode_fourcc_hex(hex8.trim()) {
                            unit_to_roots.entry(unit_raw).or_default().push(var);
                        }
                    }
                }
            }
        }

        // `call Kdt(12,$XXXXXXXX,<var>)` — unit active spell / trait handler registrations.
        if let Some(idx) = line.find("call Kdt(12,$") {
            let after = &line[idx + "call Kdt(12,$".len()..];
            if after.len() >= 10 {
                if let Some((hex8, rest)) = after.split_once(',') {
                    if let Some(close) = rest.find(')') {
                        let var = rest[..close].trim();
                        if let Some(ab_raw) = decode_fourcc_hex(hex8.trim()) {
                            ability_to_roots.entry(ab_raw).or_default().push(var);
                        }
                    }
                }
            }
        }
    }

    // Shared sell / recycle / reroll / exchange / system `Kdt(12)` buttons carried in `uabi`
    // across hundreds of units: never attach their script bodies to unit combat/economy specs.
    const EXCLUDED_KDT12_ABILITIES: &[&str] = &[
        // Sell / recycle / consume-self buttons
        "A0B8", "A0B9", "A0BA", "A0BB", "A080", "A09G", "A0SF", "A0KQ", "A0K9", "A0KA",
        // Reroll / alchemy / exchange / dig / search / shop / upgrade-token buttons
        "A0YE", "A0YZ", "A0BV", "A0MA", "A07U", "A0CI", "A0EZ", "A05D", "AG01", "A0DI", "A0LQ",
        "A0YO", "A0KB", "A0KC", "A10P", "A10V", "A0N2", "A0G7", "A0LD", "AI12", "A12N", "A12O",
        "A12Q", "A12R", "A14A", "A14B", "A14C", "A14D", "A14E", "A14F", "A14G", "A14H", "A14I",
        "A14J",
    ];

    // Attach `Kdt(12)` active spell handlers carried in each unit's own `uabi` list, excluding
    // shared sell/recycle/reroll/exchange/system buttons and 4-point trait buttons (`FOOD_USED`).
    for unit_raw in map.units.keys() {
        for ab in map.unit_abilities(unit_raw) {
            if EXCLUDED_KDT12_ABILITIES.contains(&ab.as_str()) {
                continue;
            }
            if let Some(vars) = ability_to_roots.get(&ab) {
                for &v in vars {
                    let fn_name = var_to_fn.get(v).copied().unwrap_or(v);
                    let is_trait_or_sell = fns.get(fn_name).is_some_and(|body| {
                        body.contains("PLAYER_STATE_RESOURCE_FOOD_USED")
                    });
                    if !is_trait_or_sell {
                        unit_to_roots.entry(unit_raw.clone()).or_default().push(v);
                    }
                }
            }
        }
    }

    // Resolve `trig_to_fns` action variables through `var_to_fn`.
    let mut resolved_trig: HashMap<&str, Vec<&str>> = HashMap::with_capacity(trig_to_fns.len());
    for (trig, acts) in trig_to_fns {
        let mut out = Vec::with_capacity(acts.len());
        for act in acts {
            out.push(var_to_fn.get(act).copied().unwrap_or(act));
        }
        resolved_trig.insert(trig, out);
    }

    const STOP_FNS: &[&str] = &[
        "LEt", "lEt", "HEt", "oUt", "OUt", "qEt", "EGF", "IHo", "aVo", "CuF", "Z6F", "Mto", "yto",
        "K6F", "D6F", "eBF", "BBF", "jBF", "dHF", "hft", "IdF", "tdF", "hBF", "aHF", "SBF", "JBF",
        "cBF", "pBF",
    ];
    let is_stop = |name: &str| STOP_FNS.contains(&name);

    let mut out: HashMap<String, OcfSummary> = HashMap::with_capacity(unit_to_roots.len());
    for (unit_raw, root_vars) in unit_to_roots {
        let mut visited: HashSet<&str> = HashSet::new();
        let mut queue: VecDeque<&str> = VecDeque::new();
        for v in root_vars {
            let fn_name = var_to_fn.get(v).copied().unwrap_or(v);
            if fns.contains_key(fn_name) {
                queue.push_back(fn_name);
            }
        }

        let mut summary = OcfSummary::default();
        let mut ref_set: HashSet<String> = HashSet::new();

        while let Some(fn_name) = queue.pop_front() {
            if visited.len() >= 80 || !visited.insert(fn_name) {
                continue;
            }
            if fn_name == "EGF" {
                summary.has_egf = true;
            }
            let Some(&body) = fns.get(fn_name) else {
                continue;
            };
            for raw_line in body.lines() {
                let line = raw_line.trim();

                if line.contains("DAMAGE_TYPE_NORMAL") {
                    summary.dt_normal_count += 1;
                }
                if line.contains("DAMAGE_TYPE_UNIVERSAL") || line.contains("DAMAGE_TYPE_MAGIC") {
                    summary.dt_magic_or_univ_count += 1;
                }
                if line.contains("IHo(")
                    || line.contains("UnitDamagePoint")
                    || line.contains("GroupEnumUnitsInRange")
                    || line.contains("hft(")
                {
                    summary.has_aoe = true;
                }
                if line.contains("LEt(") {
                    summary.has_let = true;
                }
                if line.contains("HEt(") {
                    summary.has_het = true;
                }
                if line.contains("lEt(") {
                    summary.has_small_let = true;
                }
                if line.contains("oUt(") {
                    summary.has_out_lower = true;
                }
                if line.contains("OUt(") {
                    summary.has_out_upper = true;
                }
                if line.contains("qEt(") {
                    summary.has_qet = true;
                }
                if line.contains("EGF(") {
                    summary.has_egf = true;
                }
                if line.contains("UNIT_STATE_LIFE)*")
                    || line.contains("UNIT_STATE_MAX_LIFE)*")
                    || line.contains("UNIT_STATE_LIFE) *")
                    || line.contains("UNIT_STATE_MAX_LIFE) *")
                {
                    summary.has_pct_hp = true;
                }
                if line.contains("UNIT_STATE_MANA") {
                    summary.uses_mana = true;
                }
                let is_positive_resource_grant = line.contains("SetPlayerState")
                    && (line.contains("PLAYER_STATE_RESOURCE_GOLD")
                        || line.contains("PLAYER_STATE_RESOURCE_LUMBER"))
                    && line.contains('+');
                let is_helper_grant = (line.contains("CuF(") || line.contains("Z6F("))
                    && !line.contains(",-");
                if is_positive_resource_grant || is_helper_grant {
                    summary.has_economy = true;
                }
                if line.contains("aVo(") || line.contains("UnitDamageTarget(") {
                    let hit = extract_max_literal_damage(line);
                    if hit > summary.max_single_hit_dmg {
                        summary.max_single_hit_dmg = hit;
                    }
                }

                // Collect `$XXXXXXXX` rawcodes (abilities / dummy units).
                let mut scan = line;
                while let Some(pos) = scan.find('$') {
                    let after = &scan[pos + 1..];
                    if after.len() >= 8 {
                        let hex8 = &after[..8];
                        let boundary_ok = after.len() == 8
                            || !after.as_bytes()[8].is_ascii_hexdigit();
                        if boundary_ok {
                            if let Some(code) = decode_fourcc_hex(hex8) {
                                let b0 = code.as_bytes()[0];
                                if matches!(b0, b'A' | b'e' | b'h' | b'H') {
                                    ref_set.insert(code);
                                }
                            }
                        }
                    }
                    scan = &scan[pos + 1..];
                }

                // Expand `TriggerExecute(<trig>)`.
                if let Some(pos) = line.find("TriggerExecute(") {
                    let after = &line[pos + "TriggerExecute(".len()..];
                    if let Some(close) = after.find(')') {
                        let trig = after[..close].trim();
                        if let Some(targets) = resolved_trig.get(trig) {
                            for &cfn in targets {
                                if !visited.contains(cfn) && !is_stop(cfn) && fns.contains_key(cfn)
                                {
                                    queue.push_back(cfn);
                                }
                            }
                        }
                    }
                }

                // Expand callback code-variables on lines calling `hft` / `ForGroup` / `TimerStart` / `Condition` / `Filter`.
                if line.contains("hft(")
                    || line.contains("ForGroup(")
                    || line.contains("TimerStart(")
                    || line.contains("Condition(")
                    || line.contains("Filter(")
                    || line.contains("TriggerAddAction(")
                {
                    for ident in jass_identifiers(line) {
                        if let Some(&cfn) = var_to_fn.get(ident) {
                            if !visited.contains(cfn) && !is_stop(cfn) && fns.contains_key(cfn) {
                                queue.push_back(cfn);
                            }
                        }
                    }
                }

                // Expand direct calls AND expression calls like `rLF(GetPlayerId(...))` (dummy factories).
                let bytes = line.as_bytes();
                let mut i = 0usize;
                while i < bytes.len() {
                    if is_jass_ident(bytes[i]) {
                        let start = i;
                        while i < bytes.len() && is_jass_ident(bytes[i]) {
                            i += 1;
                        }
                        if i < bytes.len() && bytes[i] == b'(' {
                            let callee = &line[start..i];
                            if !visited.contains(callee)
                                && !is_stop(callee)
                                && fns.contains_key(callee)
                            {
                                queue.push_back(callee);
                            }
                        }
                    } else {
                        i += 1;
                    }
                }
            }
        }

        summary.referenced_ids = ref_set.into_iter().collect();
        out.insert(unit_raw, summary);
    }

    out
}

#[derive(Default)]
struct DerivedUnitAuras {
    as_auras: Vec<(String, f64)>,
    dmg_auras: Vec<(String, f64)>,
    mana_regen_auras: Vec<(String, f64)>,
    hp_regen_auras: Vec<(String, f64)>,
}

fn push_aura_entry(entries: &mut Vec<(String, f64)>, ab: &str, val: f64) {
    if val <= 0.0 {
        return;
    }
    if let Some(slot) = entries.iter_mut().find(|(id, _)| id == ab) {
        slot.1 = slot.1.max(val);
    } else {
        entries.push((ab.to_owned(), val));
    }
}

#[derive(Default)]
struct W3aAuraMeta {
    mana_auras: HashMap<String, f64>,
    life_auras: HashMap<String, f64>,
    /// `AOae`/`ACac` rows that only buff the carrier itself (`aare <= 50` or `atar` self-only
    /// without `friend`/`player`/`allies`): credit `as_buff_credit`/`dmg_buff_credit`, not team auras.
    self_only_auras: HashSet<String>,
    /// `AOae`/`ACac` rows targeting `enemies`/`enemy`: never admit into friendly `as_auras`/`dmg_auras`.
    enemy_auras: HashSet<String>,
    /// `ACac` rows with `Ear4 != 0` (flat damage bonus, not `%` multiplier).
    flat_cmd_auras: HashSet<String>,
    /// Ability IDs with positive level-1 mana cost (`amcs > 0`).
    mana_cost_abilities: HashSet<String>,
}

fn load_w3a_aura_meta() -> W3aAuraMeta {
    use or_ordr_core::objects::{parse_w3a, ObjectValue};
    use std::path::PathBuf;

    let mut meta = W3aAuraMeta::default();

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(env_dir) = std::env::var("OR_ORDR_MAP_UNPACK") {
        roots.push(PathBuf::from(env_dir));
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));

    let w3a_path = roots.into_iter().find_map(|start| {
        for anc in start.ancestors() {
            let direct = anc.join("war3map.w3a");
            if direct.is_file() {
                return Some(direct);
            }
            let nested = anc
                .join("waves")
                .join("ordr-2331-rules")
                .join("unpack")
                .join("war3map.w3a");
            if nested.is_file() {
                return Some(nested);
            }
        }
        None
    });

    let Some(path) = w3a_path else {
        return meta;
    };
    let Ok(bytes) = std::fs::read(path) else {
        return meta;
    };
    let Ok(table) = parse_w3a(&bytes) else {
        return meta;
    };

    let field_f64_lv1 = |fields: &BTreeMap<String, ObjectValue>, prefix: &str| -> Option<f64> {
        let lv1 = format!("{prefix}@1");
        let v = fields.get(&lv1).or_else(|| fields.get(prefix))?;
        match *v {
            ObjectValue::Real(x) | ObjectValue::Unreal(x) => Some(f64::from(x)),
            ObjectValue::Int(x) => Some(f64::from(x)),
            _ => None,
        }
    };
    fn field_str_lv1<'a>(
        fields: &'a BTreeMap<String, ObjectValue>,
        prefix: &str,
    ) -> Option<&'a str> {
        let lv1 = format!("{prefix}@1");
        let v = fields.get(&lv1).or_else(|| fields.get(prefix))?;
        match v {
            ObjectValue::String(s) => Some(s.as_str()),
            _ => None,
        }
    }
    let parse_atar = |atar: Option<&str>| -> Vec<String> {
        atar.unwrap_or("")
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect()
    };

    // Enemy/boss-only HP regen auras (Gorosei R51+ / R55+ bosses): never admit as player team auras.
    const ENEMY_REGEN_AURAS: &[&str] = &["A0Z2", "A0Z3", "A12E"];

    for entry in &table.entries {
        let id = if entry.modified && !entry.new_id.trim_matches('\0').is_empty() {
            entry.new_id.as_str()
        } else {
            entry.original.as_str()
        };
        if field_f64_lv1(&entry.fields, "amcs").is_some_and(|cost| cost > 0.0) {
            meta.mana_cost_abilities.insert(id.to_owned());
        }
        let tokens = parse_atar(field_str_lv1(&entry.fields, "atar"));
        let targets_enemy = tokens.iter().any(|t| t == "enemies" || t == "enemy");
        let targets_none = tokens.iter().any(|t| t == "none");
        let targets_ally = tokens
            .iter()
            .any(|t| matches!(t.as_str(), "friend" | "player" | "allies"));
        let targets_self = tokens.iter().any(|t| t == "self");
        let aare = field_f64_lv1(&entry.fields, "aare");

        match entry.original.as_str() {
            "AHab" => {
                let friendly = !targets_enemy
                    && !targets_none
                    && (tokens.is_empty() || targets_ally || targets_self);
                if friendly {
                    if let Some(v) = field_f64_lv1(&entry.fields, "Hab1") {
                        if v > 0.0 {
                            meta.mana_auras.insert(id.to_owned(), v);
                        }
                    }
                }
            }
            "AUau" => {
                let friendly = !ENEMY_REGEN_AURAS.contains(&id)
                    && !targets_enemy
                    && !targets_none
                    && (tokens.is_empty() || targets_ally || targets_self);
                if friendly {
                    if let Some(v) = field_f64_lv1(&entry.fields, "Uau2") {
                        if v > 0.0 {
                            meta.life_auras.insert(id.to_owned(), v);
                        }
                    }
                }
            }
            "AOae" | "ACac" => {
                if targets_enemy {
                    meta.enemy_auras.insert(id.to_owned());
                } else if aare.is_some_and(|r| r <= 50.0) || (targets_self && !targets_ally) {
                    meta.self_only_auras.insert(id.to_owned());
                }
                if entry.original == "ACac"
                    && field_f64_lv1(&entry.fields, "Ear4").is_some_and(|f| f != 0.0)
                {
                    meta.flat_cmd_auras.insert(id.to_owned());
                }
            }
            _ => {}
        }
    }
    meta
}

fn derive_unit_card_spec(
    map: &or_ordr_core::episode::MapData,
    unit_raw: &str,
    ocf: Option<&OcfSummary>,
    w3a_meta: &W3aAuraMeta,
) -> (UnitCardSpec, DerivedUnitAuras) {
    use or_ordr_core::spell::{type_id, CastKind};

    let abilities = map.unit_abilities(unit_raw);
    let mut auras = DerivedUnitAuras::default();

    // Collect ability IDs directly on the unit PLUS abilities/dummies referenced by its JASS `OcF` handler.
    let mut all_ability_ids: Vec<(String, bool)> = abilities
        .iter()
        .map(|ab| (ab.clone(), false))
        .collect();
    if let Some(ocf) = ocf {
        for code in &ocf.referenced_ids {
            let b0 = code.as_bytes()[0];
            if b0 == b'A' {
                all_ability_ids.push((code.clone(), true));
            } else if map.units.contains_key(code) {
                for dummy_ab in map.unit_abilities(code) {
                    all_ability_ids.push((dummy_ab, true));
                }
            }
        }
    }

    // 1. Stun / bash / sleep / purge CC power in [0.0, 1.0].
    let mut stun = 0.0f64;
    // 2. Movement-slow power in [0.0, 1.0].
    let mut slow = 0.0f64;
    // 3. AoE / splash / multi / DoT line-clear power in [0.0, 1.0].
    let mut aoe = 0.0f64;
    // 4. Proc armor shred, buffs, amps, burst, mana/HP regen, economy.
    let mut proc_shred = 0.0f64;
    let mut as_buff = 0.0f64;
    let mut dmg_buff = 0.0f64;
    let mut magic_amp = 0.0f64;
    let mut all_dmg_amp = 0.0f64;
    let mut burst = 0.0f64;
    let mut economy = false;
    let mut is_air = map.text(unit_raw, "umvt").eq_ignore_ascii_case("fly");
    let mut is_hero_xp = unit_raw
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_uppercase);

    // Direct `aura_extents` (`AOae` AS/slow + `ACac` % damage aura).
    if let Some(extents) = map.aura_extents.get(unit_raw) {
        for (ab, ext, radius) in extents {
            if ext.movement_speed < 0.0 {
                slow = slow.max((-ext.movement_speed / 0.50).clamp(0.0, 1.0));
            }
            if ext.targets_enemies || w3a_meta.enemy_auras.contains(ab) {
                continue;
            }
            let is_self_only =
                ext.self_only || w3a_meta.self_only_auras.contains(ab) || *radius <= 50.0;
            if ext.attack_speed > 0.0 && *radius > 0.0 {
                if is_self_only {
                    as_buff = as_buff.max((ext.attack_speed / 0.60).clamp(0.0, 1.0));
                } else {
                    push_aura_entry(&mut auras.as_auras, ab, ext.attack_speed);
                }
            }
            let is_flat_cmd =
                ext.flat_damage > 0.0 || w3a_meta.flat_cmd_auras.contains(ab) || ext.damage_taken >= 100.0;
            if is_flat_cmd && (ext.flat_damage > 0.0 || ext.damage_taken > 0.0) {
                // Flat `Ear4=1` Command Aura (e.g. H098 A0AY +20k, h05A A0NL +10k).
                dmg_buff = dmg_buff.max(0.35);
            } else if ext.damage_taken > 0.0 && *radius > 0.0 {
                if is_self_only {
                    dmg_buff = dmg_buff.max((ext.damage_taken / 0.60).clamp(0.0, 1.0));
                } else {
                    push_aura_entry(&mut auras.dmg_auras, ab, ext.damage_taken);
                }
            }
        }
    }

    let has_mana_pool = map.spell_mana(unit_raw).is_some_and(|(_, max, _)| max > 0.0);
    let mut has_mana_costing_cast = false;

    for (ab, from_ocf) in &all_ability_ids {
        if !*from_ocf {
            if has_mana_pool && w3a_meta.mana_cost_abilities.contains(ab) {
                has_mana_costing_cast = true;
            }
            if ab == "A1BE" {
                is_air = true;
            }
            if ab == "A07O" {
                is_hero_xp = true;
            }
            if ab == "A0II" && unit_raw == "h0C8" {
                aoe = aoe.max(1.0);
            }
        }
        if ab == "A0VF" || ab == "A11Y" {
            stun = stun.max(1.0);
            if ab == "A11Y" {
                // H0BL `A11Y` applies `A11Z` (+50% ALL damage taken!).
                all_dmg_amp = all_dmg_amp.max(1.25);
            }
            continue;
        }
        if ab == "A04P" && *from_ocf {
            proc_shred = proc_shred.max(40.0 / 60.0);
        }
        if ab == "A0KS" {
            if let Some((ext, _)) = map.aura_ext_rows.get("A0KS") {
                if ext.movement_speed < 0.0 {
                    slow = slow.max((-ext.movement_speed / 0.50).clamp(0.0, 1.0));
                }
            } else {
                slow = slow.max(0.6);
            }
        }

        if let Some(&hab1) = w3a_meta.mana_auras.get(ab) {
            push_aura_entry(&mut auras.mana_regen_auras, ab, hab1);
        }
        if let Some(&uau2) = w3a_meta.life_auras.get(ab) {
            push_aura_entry(&mut auras.hp_regen_auras, ab, uau2);
        }
        let tid = type_id(ab);
        if let Some(bash) = map.bashes.get(&tid) {
            if bash.chance > 0.0 && bash.duration > 0.05 {
                let expected = (f64::from(bash.chance) / 100.0) * f64::from(bash.duration);
                let power = if expected >= 0.30 { 1.0 } else { 0.5 };
                stun = stun.max(power);
            }
            if !*from_ocf {
                // High crit multiplier or big flat hit bonus on army unit `AHbh`.
                let mult = f64::from(bash.multiplier);
                let bonus = f64::from(bash.bonus);
                if mult >= 3.0 {
                    burst = burst.max(((mult - 2.0) / 8.0).clamp(0.4, 1.0));
                }
                if bonus >= 100_000.0 {
                    burst = burst.max((bonus / 500_000.0).clamp(0.35, 1.0));
                }
            }
        }
        if let Some(aura) = map.dummy_auras.get(&tid) {
            if aura.move_speed < 0.0 {
                slow = slow.max((-f64::from(aura.move_speed) / 0.50).clamp(0.0, 1.0));
            }
            if aura.attack_speed > 0.0 {
                push_aura_entry(&mut auras.as_auras, ab, f64::from(aura.attack_speed));
            }
            if aura.damage > 0.0 && aura.damage < 100.0 {
                push_aura_entry(&mut auras.dmg_auras, ab, f64::from(aura.damage));
            }
            if aura.mana_regen > 0.0 {
                push_aura_entry(&mut auras.mana_regen_auras, ab, f64::from(aura.mana_regen));
            }
            if aura.life_regen > 0.0 {
                push_aura_entry(&mut auras.hp_regen_auras, ab, f64::from(aura.life_regen));
            }
            if *from_ocf && aura.armor < 0.0 {
                proc_shred = proc_shred.max((-f64::from(aura.armor) / 60.0).clamp(0.0, 1.5));
            }
        }
        if let Some(bsk) = map.berserks.get(&tid) {
            if let Some(lvl) = bsk.levels.first() {
                if lvl.damage_taken > 0.0 {
                    all_dmg_amp = all_dmg_amp.max((f64::from(lvl.damage_taken) * 2.5).clamp(0.35, 1.5));
                }
            }
        }
        if let Some(cast) = map.casts.get(&tid) {
            if let Some(lvl) = cast.levels.first() {
                if !*from_ocf && has_mana_pool && lvl.cost > 0.0 {
                    has_mana_costing_cast = true;
                }
                if !lvl.targets.iter().any(|t| t == "none") {
                    match cast.kind {
                        CastKind::Firebolt
                        | CastKind::Thunderbolt
                        | CastKind::Inferno
                        | CastKind::ClusterRockets => {
                            if lvl.dur > 0.05 {
                                stun = stun.max(if lvl.dur >= 1.0 { 1.0 } else { 0.5 });
                            }
                            if matches!(cast.kind, CastKind::Inferno | CastKind::ClusterRockets) {
                                aoe = aoe.max(1.0);
                            }
                        }
                        CastKind::Sleep => {
                            let dur = lvl.stun_duration.max(lvl.dur);
                            if dur > 0.05 {
                                stun = stun.max(if dur >= 1.5 { 1.0 } else { 0.5 });
                            }
                        }
                        CastKind::Purge => {
                            if lvl.pause > 0.05 {
                                stun = stun.max(if lvl.pause >= 1.0 { 1.0 } else { 0.5 });
                            } else if lvl.dur > 0.05 {
                                stun = stun.max(0.5);
                            }
                            if lvl.dur > 0.05 {
                                slow = slow.max(0.5);
                            }
                        }
                        CastKind::Slow if lvl.data_a > 0.0 => {
                            slow = slow.max((f64::from(lvl.data_a) / 0.50).clamp(0.0, 1.0));
                        }
                        CastKind::Silence if lvl.move_speed_delta < 0.0 => {
                            slow =
                                slow.max((-f64::from(lvl.move_speed_delta) / 0.50).clamp(0.0, 1.0));
                        }
                        CastKind::Banish => {
                            if lvl.move_speed_slow > 0.0 {
                                slow = slow
                                    .max((f64::from(lvl.move_speed_slow) / 0.50).clamp(0.0, 1.0));
                            }
                            // EtherealDamageBonus = 1.66 (+66% magic/spell damage taken!).
                            magic_amp = magic_amp.max(1.25);
                        }
                        CastKind::AcidBomb | CastKind::FaerieFire => {
                            if lvl.armor_cut > 0.0 {
                                proc_shred = proc_shred
                                    .max((f64::from(lvl.armor_cut) / 60.0).clamp(0.25, 1.5));
                            } else {
                                proc_shred = proc_shred.max(0.35);
                            }
                        }
                        CastKind::Bloodlust => {
                            as_buff = as_buff.max(0.25);
                        }
                        CastKind::Roar | CastKind::HowlOfTerror => {
                            if lvl.damage_fraction > 0.0 {
                                dmg_buff = dmg_buff.max(0.25);
                            }
                        }
                        CastKind::BattleRoar => {
                            if lvl.data_a > 0.0 {
                                dmg_buff = dmg_buff.max(0.25);
                            }
                        }
                        CastKind::CarrionSwarm
                        | CastKind::FanOfKnives
                        | CastKind::ChainLightning
                        | CastKind::ForkedLightning
                        | CastKind::SelfDestruct
                        | CastKind::Blizzard => {
                            aoe = aoe.max(1.0);
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    if let Some(actives) = map.army_actives.get(unit_raw) {
        for active in actives {
            if !active.targets.iter().any(|t| t == "none") && active.stun > 0.05 {
                stun = stun.max(if active.stun >= 1.0 { 1.0 } else { 0.5 });
            }
        }
    }

    // Crit/bonus from `map.hits` (covers `AHbh` rows on army units).
    if let Some(hits) = map.hits.get(unit_raw) {
        for hit in hits {
            if hit.mult >= 3.0 {
                burst = burst.max(((hit.mult - 2.0) / 8.0).clamp(0.4, 1.0));
            }
            if hit.bonus >= 100_000.0 {
                burst = burst.max((hit.bonus / 500_000.0).clamp(0.35, 1.0));
            }
        }
    }

    // AoE from splash / skills / multi-shot / orb-of-fire / phoenix-fire / Aliq-Aspo DoT.
    let splash = map
        .real_or(unit_raw, "ua1f", 0.0)
        .max(map.real_or(unit_raw, "ua1h", 0.0))
        .max(map.real_or(unit_raw, "ua1q", 0.0));
    if splash >= 200.0 {
        aoe = aoe.max(1.0);
    } else if splash > 0.0 {
        aoe = aoe.max(0.5);
    }
    if let Some(skill) = map.skills.get(unit_raw) {
        if skill.radius >= 300.0 {
            aoe = aoe.max(1.0);
        } else if skill.radius > 0.0 {
            aoe = aoe.max(0.5);
        }
    }
    if let Some(&(targets, radius)) = map.multis.get(unit_raw) {
        if targets >= 3 && radius > 0.0 {
            aoe = aoe.max(1.0);
        } else if targets >= 1 && radius > 0.0 {
            aoe = aoe.max(0.5);
        }
    }
    if let Some(orbs) = map.army_orb_fires.get(unit_raw) {
        for orb in orbs {
            if orb.radius >= 200.0 {
                aoe = aoe.max(1.0);
            } else if orb.radius > 0.0 {
                aoe = aoe.max(0.5);
            }
        }
    }
    if let Some(phoenixes) = map.army_phoenix.get(unit_raw) {
        for fire in phoenixes {
            if fire.damage > 0.0 && fire.radius >= 300.0 {
                aoe = aoe.max(1.0);
            } else if fire.damage > 0.0 && fire.radius > 0.0 {
                aoe = aoe.max(0.5);
            }
        }
    }
    let has_aliq_aspo = map
        .army_abilities
        .get(unit_raw)
        .is_some_and(|rows| !rows.is_empty());
    if has_aliq_aspo {
        aoe = aoe.max(0.5);
    }

    // JASS `OcF` skill-derived signals.
    let mut pct_hp_or_exec = 0.0f64;
    let mut uses_mana = has_mana_costing_cast;
    let mut is_magic_or_univ = has_aliq_aspo;

    if let Some(skill) = map.skills.get(unit_raw) {
        let is_mag_dt = |dt: Option<&str>| {
            dt.is_some_and(|s| s.contains("UNIVERSAL") || s.contains("MAGIC"))
        };
        if skill.boss_pct > 0.0 {
            pct_hp_or_exec = pct_hp_or_exec.max(1.0);
            is_magic_or_univ = true;
        }
        if is_mag_dt(skill.damage_type.as_deref()) || is_mag_dt(skill.secondary_type.as_deref()) {
            is_magic_or_univ = true;
        }
    }

    if let Some(ocf) = ocf {
        if ocf.has_aoe {
            aoe = aoe.max(1.0);
        }
        // Magic/Universal vs Physical split: magic/universal dominates when universal/magic hits exceed physical hits.
        if ocf.dt_magic_or_univ_count > ocf.dt_normal_count {
            is_magic_or_univ = true;
        } else if ocf.dt_normal_count > 0 && ocf.dt_normal_count >= ocf.dt_magic_or_univ_count {
            is_magic_or_univ = false;
        }
        if ocf.has_het {
            // Kaido `A04O` ladder reaches -115 armor!
            proc_shred = proc_shred.max(1.5);
        }
        if ocf.has_let {
            // `A04M` ladder reaches -48..-75 armor.
            proc_shred = proc_shred.max(0.8);
        }
        if ocf.has_small_let {
            proc_shred = proc_shred.max(0.5);
        }
        if ocf.has_out_lower {
            // `oUt` / `A04R` magic amp.
            magic_amp = magic_amp.max(0.8);
        }
        if ocf.has_out_upper {
            // `OUt` / `A04Q` (+15% magic taken).
            magic_amp = magic_amp.max(0.9);
        }
        if ocf.has_qet {
            // `qEt` / `A11S` (+25% ALL damage taken).
            all_dmg_amp = all_dmg_amp.max(1.0);
        }
        if ocf.has_pct_hp {
            pct_hp_or_exec = pct_hp_or_exec.max(1.0);
        }
        if ocf.has_egf {
            // Instant execute (`h02S`, `h049`, `h05B`).
            pct_hp_or_exec = pct_hp_or_exec.max(1.5);
            burst = burst.max(1.25);
        }
        if ocf.max_single_hit_dmg >= 250_000.0 {
            // Single-hit burst scaling (e.g. `h03M` 사보 히든 5,000,000 burst vs Burgess `o00J`!).
            let scaled = ((ocf.max_single_hit_dmg / 250_000.0).log10() / (5_000_000.0f64 / 250_000.0).log10())
                .clamp(0.0, 1.0);
            burst = burst.max(0.6 + 0.9 * scaled);
        }
        if ocf.uses_mana {
            uses_mana = true;
        }
        if ocf.has_economy {
            economy = true;
        }
    }

    let range_norm = (map.real_or(unit_raw, "ua1r", 0.0) / 2000.0).clamp(0.0, 1.5);
    let raw_speed = map
        .spell_move_speed_resolved(unit_raw)
        .map(f64::from)
        .unwrap_or(0.0);
    let speed_norm = if raw_speed > 0.0 {
        ((raw_speed - 350.0) / 172.0).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let spec = UnitCardSpec {
        stun_power: stun.clamp(0.0, 1.0),
        slow_power: slow.clamp(0.0, 1.0),
        aoe_line_clear: aoe.clamp(0.0, 1.0),
        is_magic_or_univ,
        proc_armor_shred: proc_shred.clamp(0.0, 1.5),
        as_buff_credit: as_buff.clamp(0.0, 1.0),
        dmg_buff_credit: dmg_buff.clamp(0.0, 1.0),
        magic_amp: magic_amp.clamp(0.0, 1.5),
        all_dmg_amp: all_dmg_amp.clamp(0.0, 1.5),
        pct_hp_or_execute: pct_hp_or_exec.clamp(0.0, 1.5),
        single_hit_burst: burst.clamp(0.0, 1.5),
        uses_mana,
        economy_skill: economy,
        is_air,
        is_hero_xp,
        range_norm,
        speed_norm,
        raw_speed,
    };
    (spec, auras)
}

fn union_aura_maps(map: &mut HashMap<String, Vec<(String, f64)>>, a: &str, b: &str) -> bool {
    let entries_a = map.get(a).cloned().unwrap_or_default();
    let entries_b = map.get(b).cloned().unwrap_or_default();
    if entries_a.is_empty() && entries_b.is_empty() {
        return false;
    }
    let mut merged = Vec::with_capacity(entries_a.len() + entries_b.len());
    for (ab, val) in &entries_a {
        push_aura_entry(&mut merged, ab, *val);
    }
    for (ab, val) in &entries_b {
        push_aura_entry(&mut merged, ab, *val);
    }
    merged.sort_by(|x, y| x.0.cmp(&y.0));
    let mut norm_a = entries_a;
    norm_a.sort_by(|x, y| x.0.cmp(&y.0));
    let mut norm_b = entries_b;
    norm_b.sort_by(|x, y| x.0.cmp(&y.0));
    if merged == norm_a && merged == norm_b {
        return false;
    }
    map.insert(a.to_owned(), merged.clone());
    map.insert(b.to_owned(), merged);
    true
}

fn build_aura_bits(
    aura_map: &HashMap<String, Vec<(String, f64)>>,
) -> HashMap<String, Vec<(usize, f64)>> {
    let mut distinct_abilities: BTreeSet<&str> = BTreeSet::new();
    for entries in aura_map.values() {
        for (ab, _) in entries {
            distinct_abilities.insert(ab.as_str());
        }
    }
    assert!(
        distinct_abilities.len() <= AURA_MASK_WORDS * 64,
        "distinct aura ability count {} exceeds bitmask capacity {}",
        distinct_abilities.len(),
        AURA_MASK_WORDS * 64
    );
    let bit_by_ability: HashMap<&str, usize> = distinct_abilities
        .into_iter()
        .enumerate()
        .map(|(id, ab)| (ab, id))
        .collect();

    let mut out: HashMap<String, Vec<(usize, f64)>> = HashMap::with_capacity(aura_map.len());
    for (unit_raw, entries) in aura_map {
        let mut dedup: Vec<(usize, f64)> = Vec::new();
        for (ab, val) in entries {
            let bit_id = bit_by_ability[ab.as_str()];
            if let Some(slot) = dedup.iter_mut().find(|(id, _)| *id == bit_id) {
                slot.1 = slot.1.max(*val);
            } else {
                dedup.push((bit_id, *val));
            }
        }
        if !dedup.is_empty() {
            out.insert(unit_raw.clone(), dedup);
        }
    }
    out
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let raw: RawTables = serde_json::from_str(include_str!("../data/learner_v28.json"))
            .expect("the embedded learner tables are generated from the oracle and must parse");
        let index = |names: &[String]| {
            names
                .iter()
                .enumerate()
                .map(|(index, name)| (name.clone(), index))
                .collect::<HashMap<_, _>>()
        };
        let mut direct_targets: HashMap<String, Vec<(String, f64, f64)>> = HashMap::new();
        let mut cascades_map: HashMap<String, Vec<String>> = HashMap::new();
        let mut armor_shred_auras: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        let mut v6_shred_auras: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        let mut as_auras: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        let mut dmg_auras: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        let mut mana_regen_auras: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        let mut hp_regen_auras: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        let mut boss_pct_units: HashSet<String> = HashSet::new();
        let mut extra_unit_base_dps: HashMap<String, f64> = HashMap::new();
        let mut unit_card_specs: HashMap<String, UnitCardSpec> = HashMap::new();

        if let Ok(map) = or_ordr_core::episode::MapData::global() {
            let ocf_summaries = analyze_ocf_scripts(map);
            let w3a_meta = load_w3a_aura_meta();
            for (unit_raw, ups) in &map.upgrades.applies {
                if unit_raw.trim_matches('\0').trim().is_empty() {
                    continue;
                }
                for uid in ups {
                    if let Some(ratx) = map.upgrades.ratx.get(uid) {
                        direct_targets
                            .entry(uid.clone())
                            .or_default()
                            .push((unit_raw.clone(), ratx.base, ratx.increment));
                    }
                }
            }
            for (parent, children) in &map.upgrades.cascades {
                cascades_map.insert(parent.clone(), children.clone());
            }
            for (unit_raw, auras) in &map.auras {
                if unit_raw.trim_matches('\0').trim().is_empty() {
                    continue;
                }
                let entries: Vec<(String, f64)> = auras
                    .iter()
                    .filter(|aura| aura.armor < 0.0)
                    .map(|aura| (aura.ability.clone(), -aura.armor))
                    .collect();
                if !entries.is_empty() {
                    armor_shred_auras.insert(unit_raw.clone(), entries.clone());
                    v6_shred_auras.insert(unit_raw.clone(), entries);
                }
            }
            for (unit_raw, skill) in &map.skills {
                if skill.boss_pct > 0.0 {
                    boss_pct_units.insert(unit_raw.clone());
                }
            }
            for unit_raw in map.units.keys() {
                if !raw.unit_stats.contains_key(unit_raw) {
                    let base_dmg = map.real_or(unit_raw, "ua1b", 0.0);
                    if base_dmg > 0.0 {
                        extra_unit_base_dps.insert(unit_raw.clone(), base_dmg);
                    }
                }
                let (spec, derived_auras) = derive_unit_card_spec(
                    map,
                    unit_raw,
                    ocf_summaries.get(unit_raw),
                    &w3a_meta,
                );
                if spec != UnitCardSpec::default() {
                    unit_card_specs.insert(unit_raw.clone(), spec);
                }
                if !derived_auras.as_auras.is_empty() {
                    as_auras.insert(unit_raw.clone(), derived_auras.as_auras);
                }
                if !derived_auras.dmg_auras.is_empty() {
                    dmg_auras.insert(unit_raw.clone(), derived_auras.dmg_auras);
                }
                if !derived_auras.mana_regen_auras.is_empty() {
                    mana_regen_auras.insert(unit_raw.clone(), derived_auras.mana_regen_auras);
                }
                if !derived_auras.hp_regen_auras.is_empty() {
                    hp_regen_auras.insert(unit_raw.clone(), derived_auras.hp_regen_auras);
                }
            }
            // Fixed-point symmetric `AEme` metamorphosis union for v6 specs + v6 aura maps
            // (keeps legacy `0..1079` `armor_shred_auras` / `boss_pct_units` prefix bit-identical
            // to v5 checkpoints while closing multi-hop morph chains on v6 slots `1079..1114`).
            let mut morph_pairs: Vec<(String, String)> = Vec::new();
            for morph in map.morphs.values() {
                for lvl in &morph.levels {
                    let Some(normal) = decode_fourcc_u32(lvl.normal as u32) else {
                        continue;
                    };
                    let Some(alt) = decode_fourcc_u32(lvl.alternate as u32) else {
                        continue;
                    };
                    if normal != alt {
                        morph_pairs.push((normal, alt));
                    }
                }
            }
            loop {
                let mut changed = false;
                for (normal, alt) in &morph_pairs {
                    let old_n = unit_card_specs.get(normal).copied().unwrap_or_default();
                    let old_a = unit_card_specs.get(alt).copied().unwrap_or_default();
                    let mut merged = old_n;
                    merged.union_with(old_a);
                    if merged != UnitCardSpec::default() && (merged != old_n || merged != old_a) {
                        unit_card_specs.insert(normal.clone(), merged);
                        unit_card_specs.insert(alt.clone(), merged);
                        changed = true;
                    }
                    changed |= union_aura_maps(&mut v6_shred_auras, normal, alt);
                    changed |= union_aura_maps(&mut as_auras, normal, alt);
                    changed |= union_aura_maps(&mut dmg_auras, normal, alt);
                    changed |= union_aura_maps(&mut mana_regen_auras, normal, alt);
                    changed |= union_aura_maps(&mut hp_regen_auras, normal, alt);
                }
                if !changed {
                    break;
                }
            }
        } else {
            for (unit_raw, rows) in &raw.upgrade_bonus {
                for (uid, base, per_level) in rows {
                    direct_targets
                        .entry(uid.clone())
                        .or_default()
                        .push((unit_raw.clone(), *base, *per_level));
                }
            }
            for &(parent, children) in MSF_RESEARCH_CASCADES {
                cascades_map.insert(
                    parent.to_owned(),
                    children.iter().map(|c| (*c).to_owned()).collect(),
                );
            }
            for &(unit_raw, auras) in FALLBACK_ARMOR_SHRED_AURAS {
                let entries: Vec<(String, f64)> = auras
                    .iter()
                    .map(|(ab, shred)| ((*ab).to_owned(), *shred))
                    .collect();
                armor_shred_auras.insert(unit_raw.to_owned(), entries.clone());
                v6_shred_auras.insert(unit_raw.to_owned(), entries);
            }
            for &unit_raw in FALLBACK_BOSS_PCT_UNITS {
                boss_pct_units.insert(unit_raw.to_owned());
                unit_card_specs.insert(
                    unit_raw.to_owned(),
                    UnitCardSpec {
                        is_magic_or_univ: true,
                        pct_hp_or_execute: 1.0,
                        ..UnitCardSpec::default()
                    },
                );
            }
        }
        let armor_shred_bits = build_aura_bits(&v6_shred_auras);
        let as_aura_bits = build_aura_bits(&as_auras);
        let dmg_aura_bits = build_aura_bits(&dmg_auras);
        let mana_regen_aura_bits = build_aura_bits(&mana_regen_auras);
        let hp_regen_aura_bits = build_aura_bits(&hp_regen_auras);
        let research_targets = build_expanded_research_targets(&direct_targets, &cascades_map);
        let recipes: HashMap<String, Recipe> = raw
            .recipes
            .into_iter()
            .map(|(ability, recipe)| {
                (
                    ability,
                    Recipe {
                        needs: recipe.needs,
                        gold: recipe.gold,
                        wood: recipe.wood,
                        outputs: recipe.outputs,
                    },
                )
            })
            .collect();
        let unit_potentials = compute_unit_potentials(&recipes, &raw.unit_stats);
        let mut sorted_abilities: Vec<&String> = recipes.keys().collect();
        sorted_abilities.sort();
        let mut recipe_metas: Vec<RecipeMeta> = Vec::with_capacity(sorted_abilities.len());
        let mut recipes_by_need: HashMap<String, Vec<usize>> = HashMap::new();
        for &ability in &sorted_abilities {
            let recipe = &recipes[ability];
            let needs: Vec<(String, u32)> = recipe
                .needs
                .iter()
                .filter(|(_, &qty)| qty > 0)
                .map(|(unit_raw, &qty)| (unit_raw.clone(), qty as u32))
                .collect();
            let need_sum: f64 = needs.iter().map(|(_, qty)| f64::from(*qty)).sum();
            let out_raw = recipe.outputs.first().map(|(unit_raw, _)| unit_raw.as_str());
            let output_strength = out_raw
                .and_then(|unit_raw| raw.unit_stats.get(unit_raw))
                .map(|stats| stats[0])
                .unwrap_or(0.0);
            let output_potential = out_raw
                .and_then(|unit_raw| unit_potentials.get(unit_raw).copied())
                .unwrap_or(0.0);
            let meta_index = recipe_metas.len();
            for (unit_raw, _) in &needs {
                recipes_by_need
                    .entry(unit_raw.clone())
                    .or_default()
                    .push(meta_index);
            }
            recipe_metas.push(RecipeMeta {
                ability: ability.clone(),
                needs,
                need_sum,
                output_strength,
                output_potential,
            });
        }
        let combo_tree = build_combo_tree(
            &sorted_abilities,
            &recipes,
            &raw.unit_stats,
            &extra_unit_base_dps,
            &armor_shred_auras,
            &boss_pct_units,
            &raw.select_raws,
        );
        Tables {
            schema_index: index(&raw.schema),
            schema: raw.schema,
            schema_sha256: raw.schema_sha256,
            fuse_index: index(&raw.fuse_catalog),
            research_index: index(&raw.research_catalog),
            hidden_index: index(&raw.hidden_catalog),
            research_catalog: raw.research_catalog,
            hidden_catalog: raw.hidden_catalog,
            unit_catalog: raw.unit_catalog,
            upgrade_keys: raw.upgrade_keys,
            action_kinds: raw.action_kinds,
            select_raws: raw.select_raws,
            exchange_spells: raw.exchange_spells,
            exchange_spells_v25: raw.exchange_spells_v25,
            nv_trait_actions: raw.nv_trait_actions,
            trait_spells: raw.trait_spells,
            recipes,
            recipe_costs: raw.recipe_costs,
            unit_stats: raw.unit_stats,
            unit_potentials,
            recipe_metas,
            recipes_by_need,
            combo_tree,
            upgrade_bonus: raw.upgrade_bonus,
            research_targets,
            armor_shred_auras,
            armor_shred_bits,
            as_aura_bits,
            dmg_aura_bits,
            mana_regen_aura_bits,
            hp_regen_aura_bits,
            unit_card_specs,
            boss_pct_units,
            extra_unit_base_dps,
            supported_traits: raw
                .supported_traits
                .into_iter()
                .filter_map(|(spell, spec): (String, Vec<String>)| {
                    spec.get(2).map(|ability| (spell, ability.clone()))
                })
                .collect::<HashMap<_, _>>(),
            oo: raw.oo.into_iter().collect(),
            board_index: raw.board_index,
            costs: raw.costs,
            ifct_lv_step: raw.ifct_lv_step,
            ifct_rows: raw.ifct_rows,
            research_cost: raw.research_cost,
        }
    })
}

/// Ordered feature names of the frozen v28 schema (the checkpoint identifier).
pub fn schema_names() -> &'static [String] {
    &tables().schema
}

/// Index of a feature name in the v28 schema.
pub fn feature_index(name: &str) -> Option<usize> {
    tables().schema_index.get(name).copied()
}

/// `sha256(json.dumps(list(FEATURE_SCHEMA)))` from the oracle.
pub fn schema_sha256() -> &'static str {
    &tables().schema_sha256
}

/// Python's `json.dumps(list(schema))`: `["a", "b"]` with `", "` separators and ASCII output.
pub fn python_schema_json(names: &[String]) -> String {
    let mut out = String::from("[");
    for (index, name) in names.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push('"');
        for character in name.chars() {
            match character {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                    out.push_str(&format!("\\u{:04x}", c as u32));
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }
    out.push(']');
    out
}

/// Ordered feature names with a stable fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureSchema {
    pub names: Vec<String>,
}

impl Default for FeatureSchema {
    fn default() -> Self {
        Self::v28()
    }
}

impl FeatureSchema {
    pub fn new(names: Vec<String>) -> Self {
        Self { names }
    }

    /// The frozen v28 schema (1,016 names) plus the Rust interaction names.
    pub fn v28() -> Self {
        let mut names = schema_names().to_vec();
        for (resource, _, action) in INTERACTION_TERMS {
            names.push(format!("interaction:{resource}:{action}"));
        }
        for name in [
            "fuse_output:strength",
            "fuse_output:strong",
            "fuse_output:strength_log",
            "fuse_output:affordable",
            "fuse_output:net_sign",
            "fuse_output:potential",
            "select_wisp:held_frac",
            // Appended after the historical tail so every earlier name stays a strict prefix.
            "fuse_output:gold_affordable",
            "research:army_affected_count",
            "research:army_dmg_gain_log",
            "select_wisp:completes_recipe",
            "select_wisp:high_recipe_gain",
            "fuse:feeds_high_recipe",
            "fuse:breaks_near_high_recipe",
            // 1049..1073: v4 zero-blindspot map-visible tail features (strictly appended after 1048).
            "action:kind:open_chest",
            "action:kind:mission",
            "action:kind:kc_cast",
            "action:kind:alchemy",
            "action:kind:open_e015",
            "action:kind:fortune",
            "action:kind:isekai_reroll",
            "action:kind:buy_h0aw",
            "action:kind:unique_dig",
            "action:kind:open_bundle",
            "action:kind:parse_glyph",
            "action:kind:trait_any",
            "fuse:boss_pct_proc",
            "fuse:armor_shred",
            "alchemy:unit_dps_norm",
            "alchemy:unit_in_high_recipe",
            "state:line_armor_max",
            "state:army_armor_shred",
            "state:has_boss_pct_unit",
            "state:story_r35_deficit",
            "state:r35_rounds_left",
            "state:egghead_urgency",
            "state:h0aw_tickets",
            "state:held_e015",
            // 1073..1079: v5 recursive combination-tree ("조합도우미") tail features (strictly appended after 1072).
            "tree:select_wisp_demand",
            "tree:fuse_advances_closest_high",
            "tree:fuse_steals_from_closest_high",
            "tree:fuse_completes_or_steps_high",
            "state:closest_legend_completion",
            "state:closest_mythic_completion",
            // 1079..1114: v6 exhaustive map-native unit-card & skill specs (strictly appended after 1078).
            "fuse:new_armor_shred",
            "fuse:stun_power",
            "fuse:slow_power",
            "fuse:aoe_line_clear",
            "fuse:is_magic_or_univ",
            "state:army_stun_power",
            "state:army_slow_power",
            "state:army_aoe_dps_frac",
            "state:army_physical_dps_frac",
            "fuse:proc_armor_shred",
            "state:army_proc_armor_shred",
            "fuse:new_as_aura",
            "state:army_as_aura",
            "fuse:new_dmg_aura",
            "state:army_dmg_aura",
            "fuse:magic_amp",
            "state:army_magic_amp",
            "fuse:all_dmg_amp",
            "state:army_all_dmg_amp",
            "fuse:pct_hp_or_execute",
            "fuse:single_hit_burst",
            "state:army_burst_power",
            "fuse:mana_regen_aura",
            "state:army_mana_regen",
            "fuse:uses_mana",
            "state:army_mana_users_frac",
            "fuse:hp_regen_aura",
            "state:army_hp_regen_aura",
            "fuse:economy_skill",
            "fuse:is_air",
            "state:has_air_unit",
            "fuse:is_hero_xp",
            "fuse:range_norm",
            "fuse:speed_norm",
            "state:army_min_speed",
            // 1114..1118: v7 Rule 9-4 endgame-clock & final-stretch line pressure (strictly appended after 1113).
            "state:end_rounds_left",
            "state:end_proximity_flag",
            "state:end_line_pressure",
            "state:end_final_line",
            // 1118..1142: v8 Wave-4 state & action features (strictly appended after 1117).
            "state:dig_stack",
            "state:active_items_count",
            "state:kc_mana",
            "state:hero_aj",
            "state:lab_upgrades_frac",
            "state:wave4_item_flags_frac",
            "state:lucky_token_count",
            "action:kind:combine_token",
            "action:kind:lumber_gamble",
            "action:kind:convert_dig",
            "action:kind:bundle_gold",
            "action:kind:use_item",
            "use_item:item_kind",
            "research:lab_ra",
            "research:lab_fc",
            "research:lab_gb",
            "research:lab_pt",
            "trait:vegapunk_a14q",
            "trait:vegapunk_a14r",
            "trait:vegapunk_a14u",
            "trait:clone_a0fo",
            "trait:clone_a114",
            "kc_cast:mana_cost_norm",
            "kc_cast:mana_affordable",
        ] {
            names.push(name.to_owned());
        }
        Self { names }
    }

    pub fn index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|entry| entry == name)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// `sha256(json.dumps(list(names)))`, the oracle's checkpoint fingerprint.
    pub fn fingerprint(&self) -> String {
        sha256::hex(python_schema_json(&self.names).as_bytes())
    }

    /// True when this is the frozen v28 schema, value for value.
    pub fn is_v28(&self) -> bool {
        self.names == schema_names()
    }
}

// ---------------------------------------------------------------------------------------------
// Feature extraction
// ---------------------------------------------------------------------------------------------

fn clamp_top(value: f64, top: f64) -> f64 {
    value.min(top)
}

/// `rules.unit_count_limit`: the line unit cap the player sees.
pub fn line_limit(difficulty: Difficulty, round: u32) -> u32 {
    let base = match difficulty {
        Difficulty::Easy | Difficulty::Normal => 100,
        Difficulty::Hard => 80,
        Difficulty::Hell | Difficulty::God | Difficulty::Nightmare => 70,
    };
    if round >= 41 {
        match difficulty {
            Difficulty::God => 55,
            Difficulty::Nightmare => 50,
            _ => base,
        }
    } else {
        base
    }
}

fn cap_for(observation: &Observation) -> f64 {
    line_limit(observation.difficulty, observation.round as u32) as f64
}

fn upgrade_level(observation: &Observation, uid: &str) -> f64 {
    observation.upgrades.get(uid).copied().unwrap_or(0) as f64
}

/// `upgrades.bonus(raw, levels)`: researched attack-damage bonus shown on the unit card.
fn upgrade_bonus(raw: &str, observation: &Observation) -> f64 {
    let Some(rows) = tables().upgrade_bonus.get(raw) else {
        return 0.0;
    };
    let mut total = 0.0;
    for (uid, base, per_level) in rows {
        let level = observation.upgrades.get(uid).copied().unwrap_or(0);
        if level > 0 {
            total += base + per_level * f64::from(level - 1);
        }
    }
    total
}

/// `(min, max)` attack damage the unit card shows: `ua1b+ua1d .. ua1b+ua1d*ua1s` plus researched bonus.
pub fn shown_damage(raw: &str, observation: &Observation) -> (f64, f64) {
    let stats = tables()
        .unit_stats
        .get(raw)
        .copied()
        .unwrap_or([0.0, 0.0, 0.0]);
    let (dmg, dice, sides) = (stats[0], stats[1], stats[2]);
    let bonus = upgrade_bonus(raw, observation);
    (dmg + dice + bonus, dmg + dice * sides + bonus)
}

fn damage_sum<'a>(
    pairs: impl Iterator<Item = (&'a String, f64)>,
    observation: &Observation,
) -> (f64, f64) {
    let mut low = 0.0;
    let mut high = 0.0;
    for (raw, count) in pairs {
        let (minimum, maximum) = shown_damage(raw, observation);
        low += minimum * count;
        high += maximum * count;
    }
    (
        (1.0 + low.max(0.0)).log10() / 7.0,
        (1.0 + high.max(0.0)).log10() / 7.0,
    )
}

/// Map-visible action cost `(gold, wood)` at this observation.
/// Summed base damage of the army, which is what separates twenty low-tier bodies from a few fused
/// ones. Percentile-free: the tables' first `unit_stats` slot is the base damage.
pub fn army_power(army: &[String]) -> f64 {
    let tables = tables();
    army.iter()
        .map(|raw| {
            tables
                .unit_stats
                .get(raw)
                .map(|stats| stats[0])
                .unwrap_or(0.0)
        })
        .sum()
}

pub fn unit_potential(raw: &str) -> f64 {
    tables().unit_potentials.get(raw).copied().unwrap_or(0.0)
}

pub fn unit_depth(raw: &str) -> f64 {
    static DEPTH: OnceLock<HashMap<String, f64>> = OnceLock::new();
    let table = DEPTH.get_or_init(|| {
        let tables = tables();
        let mut depth: HashMap<String, f64> = HashMap::new();
        for raw in tables.select_raws.iter() {
            depth.insert(raw.clone(), 0.0);
        }
        for _ in 0..12 {
            let mut changed = false;
            for recipe in tables.recipes.values() {
                if !recipe.needs.keys().all(|need| depth.contains_key(need)) {
                    continue;
                }
                let next = recipe
                    .needs
                    .keys()
                    .filter_map(|need| depth.get(need).copied())
                    .fold(0.0f64, f64::max)
                    + 1.0;
                for (out, _) in &recipe.outputs {
                    let slot = depth.entry(out.clone()).or_insert(f64::INFINITY);
                    if next < *slot {
                        *slot = next;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        depth
    });
    table.get(raw).copied().unwrap_or(0.0)
}

pub fn army_depth_max(army: &[String]) -> f64 {
    army.iter().map(|raw| unit_depth(raw)).fold(0.0, f64::max)
}

pub fn army_depth_deep(army: &[String]) -> f64 {
    army.iter().filter(|raw| unit_depth(raw) >= 3.0).count() as f64
}

pub fn unit_demand(raw: &str) -> f64 {
    static DEMAND: OnceLock<HashMap<String, f64>> = OnceLock::new();
    let table = DEMAND.get_or_init(|| {
        let tables = tables();
        let mut demand: HashMap<String, f64> = HashMap::new();
        for recipe in tables.recipes.values() {
            for need in recipe.needs.keys() {
                *demand.entry(need.clone()).or_insert(0.0) += 1.0;
            }
        }
        demand
    });
    table.get(raw).copied().unwrap_or(0.0)
}

pub fn army_demand(army: &[String]) -> f64 {
    army.iter().map(|raw| unit_demand(raw)).sum()
}

pub fn army_potential(army: &[String]) -> f64 {
    army.iter().map(|raw| unit_potential(raw)).sum()
}

pub fn army_strong(army: &[String]) -> f64 {
    let tables = tables();
    army.iter()
        .filter(|raw| {
            tables
                .unit_stats
                .get(*raw)
                .is_some_and(|stats| stats[0] >= 6_000.0)
        })
        .count() as f64
}

pub fn army_top(army: &[String]) -> f64 {
    let tables = tables();
    army.iter()
        .filter_map(|raw| tables.unit_stats.get(raw).map(|stats| stats[0]))
        .fold(0.0, f64::max)
}

fn parse_trait_spell(action: &str) -> Option<&str> {
    let rest = action.strip_prefix("trait:")?;
    if let Some((spell, _uid)) = rest.split_once('@') {
        Some(spell)
    } else if let Some((_uid, spell)) = rest.split_once(':') {
        Some(spell)
    } else {
        None
    }
}

fn kc_cast_ability_and_cost(action: &str) -> Option<(&str, f64)> {
    let rest = action.strip_prefix("kc_cast:")?;
    let ability = rest.split(':').next()?;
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
        _ => return None,
    };
    Some((ability, cost))
}

pub fn action_cost(action: &str, observation: &Observation) -> (f64, f64) {
    let tables = tables();
    let cost = |name: &str| tables.costs.get(name).copied().unwrap_or(0.0);
    match action {
        "buy_supply" => (cost("SUPPLY_COST"), 0.0),
        "gamble_h06B" | "gamble" => (cost("GAMBLE_GOLD"), cost("GAMBLE_WOOD")),
        "gamble_h06C" => (cost("MID_GOLD"), cost("MID_WOOD")),
        "gamble_h06D" => (cost("HIGHU_GOLD"), cost("HIGHU_WOOD")),
        "gamble_h069" => (cost("ABSALOM_GOLD"), cost("ABSALOM_WOOD")),
        "buy_wood" => (cost("WOOD_BUY_COST"), 0.0),
        "buy_rare" => (cost("RARE_COST"), 0.0),
        "buy_h0az" => (cost("HIGH_COST"), 0.0),
        "buy_h06f" => (cost("CHEAP_COST"), 0.0),
        "buy_h0ax" => (cost("H0AX_COST"), 0.0),
        "buy_h0al" => (cost("H0AL_COST"), 0.0),
        // `env::buy_h0aw` / `isekai_gamble`: `state.gold -= 3500`, `state.lumber -= 5` (`OCF`
        // :22436-:22459). The learner tables carry no `costs` row for either, so the two numbers
        // are written here rather than left at 0.0, which would have made both look free.
        "buy_h0aw" | "isekai_gamble" => (3_500.0, 5.0),
        "trait_engineering" => (0.0, 1.0),
        // `war3map.w3u` gives every 미션 ticket `ugol=0`: the shop charges nothing for one, and the
        // run's own limit is the ticket stock (`usma=1`), which the mask enforces.
        action if action.starts_with("mission:") => (0.0, 0.0),
        _ => {
            if let Some(ability) = action.strip_prefix("fuse:") {
                let cost = tables
                    .recipe_costs
                    .get(ability)
                    .copied()
                    .unwrap_or([0.0, 0.0]);
                let (gold, wood) = (cost[0], cost[1]);
                let rows = tables.ifct_rows.get(ability).copied().unwrap_or(0);
                let mut current = observation.ifct_lv;
                let mut extra = 0.0;
                for _ in 0..rows {
                    extra += current;
                    current += tables.ifct_lv_step;
                }
                (gold, wood + extra)
            } else if let Some(uid) = action.strip_prefix("research:") {
                if let Some(lab) = or_ordr_core::upgrades::lab_research(uid) {
                    (lab.gold as f64, lab.wood as f64)
                } else {
                    let level = upgrade_level(observation, uid);
                    let row = tables
                        .research_cost
                        .get(uid)
                        .copied()
                        .unwrap_or([0.0, 0.0, 0.0]);
                    (row[0] + row[1] * level, row[2])
                }
            } else if matches!(parse_trait_spell(action), Some("A14Q" | "A14R")) {
                (0.0, 7.0 * observation.hero_aj.max(1.0))
            } else {
                (0.0, 0.0)
            }
        }
    }
}

/// Returns `true` when `research:<uid>` benefits at least one unit currently in `observation.army`
/// according to the map's static `war3map.w3q` `upgrade_bonus` table, or when `uid` has no
/// per-unit entry in `research_targets` (e.g. non-unit-damage global upgrades).
pub fn research_benefits_army(uid: &str, observation: &Observation) -> bool {
    let tables = tables();
    let Some(targets) = tables.research_targets.get(uid) else {
        return true;
    };
    targets
        .iter()
        .any(|(raw, _, _)| observation.army.iter().any(|unit| unit == raw))
}

/// `kc_cast:<ability>` (a self cast) or `kc_cast:<ability>:<x>:<y>` (a point cast).
///
/// `env.rs` emits both shapes for the 도움소 casts (`A0BZ` nuke, `A07W`/`A081`/`A07T`/`A07U` point
/// casts, `A0UY` mana potion, `A082`) and `ActionKind::KcCast` decodes both. The ability is a
/// four-character rawcode; a point cast carries the map's own aim point formatted `{:.1}`, so the
/// two numbers have to parse. There is no ability table for these in the learner data, so this
/// checks the shape and leaves which abilities exist to the mask, which is the authority for
/// legality.
fn kc_cast_supported(rest: &str) -> bool {
    let parts: Vec<&str> = rest.split(':').collect();
    match parts.as_slice() {
        [ability] => ability.len() == 4,
        [ability, x, y] => ability.len() == 4 && x.parse::<f32>().is_ok() && y.parse::<f32>().is_ok(),
        _ => false,
    }
}

/// Fail-closed filter identical to `linear_policy.action_supported`, extended with the token
/// families the script actually emits.
///
/// # Why the extensions exist
///
/// The list was lifted from the Python oracle's `action_supported`, whose vocabulary predates the
/// `autonomous` profile. The port emits and decodes more than that list knows, so `prioritize` - the
/// only place the learner builds its legal set - deleted legal actions before the policy ever saw
/// them. `examples/learner_reach_probe.rs` measures it: `kc_cast:*` (eight aims x five abilities)
/// and `alchemy:*` were dropped at every state, and `wisp_probe`'s winning priority order cannot be
/// replayed against the filtered list. This is not the feature-collapse defect priced in
/// `notes/MODELLED_SCOPE_GAPS.md` (collapsing options did not change the win rate); a dropped token
/// is not a collapsed one, it is unreachable, and no weight can bring it back.
///
/// Deliberately still refused: `gamble`. The mask offers it next to `gamble_h06B` as the same shop
/// row (`env.rs` inserts both from one `gamble("h06B", 200, 1)` call), and `gamble_h06B` is the
/// canonical token - it carries the `action:kind:gamble_h06B` slot while `gamble` has no slot at
/// all. Keeping both would double that shop's share of the softmax without adding a decision.
pub fn action_supported(action: &str) -> bool {
    let tables = tables();
    if let Some(rest) = action.strip_prefix("kc_cast:") {
        return kc_cast_supported(rest);
    }
    if let Some(uid) = action.strip_prefix("alchemy:") {
        return uid.parse::<u32>().is_ok();
    }
    if let Some(cast) = action.strip_prefix("open_bundle:") {
        // `berry::BUNDLE_BOX_SPELLS` is the map's own ten-cast list (`uyo` :23214-:23246).
        return or_ordr_core::berry::BUNDLE_BOX_SPELLS
            .iter()
            .any(|(id, _)| *id == cast);
    }
    if let Some(tid) = action.strip_prefix("berry_shop:title:") {
        return tid
            .parse::<i64>()
            .is_ok_and(|tid| or_ordr_core::berry::BERRY_TITLE_COSTS.iter().any(|(id, _)| *id == tid));
    }
    if let Some(code) = action.strip_prefix("quest:") {
        // The quest catalogue is `env::QUEST_SPECS`, which is private to core; the mask only emits
        // a code it holds, so a non-empty code is the shape check here.
        return !code.is_empty();
    }
    if matches!(
        action,
        "open_chest" | "unique_dig" | "parse_glyph" | "combine_token" | "lumber_gamble" | "convert_dig" | "bundle_gold"
    ) {
        return true;
    }
    if let Some(item) = action.strip_prefix("use_item:") {
        return matches!(item, "AI11" | "AI12" | "AI16" | "AI17" | "AI21");
    }
    if let Some(raw) = action.strip_prefix("select_wisp:") {
        return tables.select_raws.iter().any(|candidate| candidate == raw);
    }
    if matches!(
        action,
        "navi:UPo:1"
            | "navi:UPo:2"
            | "navi:UPo:3"
            | "navi:PPo:1"
            | "navi:PPo:2"
            | "navi:PPo:3"
            | "navi:gPo:1"
            | "navi:gPo:2"
            | "navi:gPo:3"
            | "navi:CPo:1"
            | "navi:CPo:2"
            | "navi:CPo:3"
            | "navi:random"
            | "warehouse:ao_toggle"
            | "sell_ship"
    ) {
        return true;
    }
    if let Some(spell) = action.strip_prefix("fuse:") {
        return tables.fuse_index.contains_key(spell);
    }
    if let Some(spell) = action.strip_prefix("exchange:") {
        return tables
            .exchange_spells_v25
            .iter()
            .any(|candidate| candidate == spell);
    }
    if action.starts_with("warehouse:store:")
        || action.starts_with("warehouse:take:")
        || action.starts_with("berry_shop:skin:")
    {
        return true;
    }
    if let Some(raw) = action.strip_prefix("wildcard_board:") {
        return tables.board_index.contains_key(raw);
    }
    if let Some(name) = action.strip_prefix("hidden:") {
        return tables.hidden_index.contains_key(name);
    }
    if let Some(uid) = action.strip_prefix("recycle:") {
        return uid.parse::<u32>().is_ok();
    }
    if let Some(rest) = action.strip_prefix("sell:") {
        let parts: Vec<&str> = rest.split(':').collect();
        return parts.len() == 2
            && ["rare", "special", "uncommon", "loot"].contains(&parts[0])
            && parts[1].parse::<u32>().is_ok();
    }
    if let Some(slot) = action.strip_prefix("quest_swap:") {
        return matches!(slot, "0" | "1" | "2");
    }
    if let Some(rest) = action.strip_prefix("move:") {
        let parts: Vec<&str> = rest.split(':').collect();
        return parts.len() == 2
            && parts[0].parse::<u32>().is_ok()
            && MOVE_TARGETS.contains(&parts[1]);
    }
    if let Some(uid) = action.strip_prefix("stop:") {
        return uid.parse::<u32>().is_ok();
    }
    if let Some(uid) = action
        .strip_prefix("wildcard:")
        .or_else(|| action.strip_prefix("reroll:"))
        .or_else(|| action.strip_prefix("isekai_reroll:"))
    {
        return uid.parse::<u32>().is_ok();
    }
    if let Some(rest) = action.strip_prefix("trait:") {
        // `mask.rs` emits `trait:<4cc_spell>@<uid>` for all 60 Kdt(12) map traits (including
        // `A11Y`) and Nv traits; also accept `trait:<uid>:<4cc_spell>` while staying fail-closed
        // on malformed tokens such as `trait:NOPE:7`.
        if let Some((spell, uid)) = rest.split_once('@') {
            return spell.len() == 4
                && spell.bytes().all(|b| b.is_ascii_alphanumeric())
                && uid.parse::<u32>().is_ok();
        }
        if let Some((uid, spell)) = rest.split_once(':') {
            return uid.parse::<u32>().is_ok()
                && spell.len() == 4
                && spell.bytes().all(|b| b.is_ascii_alphanumeric());
        }
        return false;
    }
    if tables.action_kinds.iter().any(|kind| kind == action)
        || EXTRA_ACTIONS.contains(&action)
        || UNSLOTTED_ACTIONS.contains(&action)
        || VOCAB_ONLY_ACTIONS.contains(&action)
        || NAVI_ACTIONS.contains(&action)
        || HELD_ITEM_ACTIONS.contains(&action)
        || MISSION_ACTIONS.contains(&action)
        || action == E015_ACTION
        || action == FORTUNE_ACTION
        || E01A_ACTIONS.contains(&action)
        || action == CLOCK_ACTION
    {
        return true;
    }
    if let Some(ability) = action.strip_prefix("fuse:") {
        return tables.fuse_index.contains_key(ability);
    }
    if let Some(uid) = action.strip_prefix("research:") {
        return matches!(uid, "Rhra" | "Rhfc" | "Rhgb" | "Rhpt")
            || tables.research_index.contains_key(uid);
    }
    false
}

/// `linear_policy.policy_legal_actions`'s ordering key. Numeric and textual keys never mix within
/// one priority class, matching Python's tuple comparison.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum SortKey {
    Number(i64),
    Text(String),
}

fn sort_key(action: &str) -> (u8, SortKey) {
    let tables = tables();
    let number = |value: i64| (0u8, SortKey::Number(value));
    if let Some(index) = tables.action_kinds.iter().position(|kind| kind == action) {
        return number(index as i64);
    }
    if let Some(index) = EXTRA_ACTIONS.iter().position(|name| *name == action) {
        return number((tables.action_kinds.len() + index) as i64);
    }
    if let Some(index) = NAVI_ACTIONS.iter().position(|name| *name == action) {
        return number((tables.action_kinds.len() + EXTRA_ACTIONS.len() + index) as i64);
    }
    if let Some(name) = action.strip_prefix("hidden:") {
        let index = tables
            .hidden_index
            .get(name)
            .copied()
            .unwrap_or(1_000_000_000);
        return (1, SortKey::Number(index as i64));
    }
    if let Some(ability) = action.strip_prefix("fuse:") {
        let index = tables
            .fuse_index
            .get(ability)
            .copied()
            .unwrap_or(1_000_000_000);
        return (2, SortKey::Number(index as i64));
    }
    if let Some(uid) = action.strip_prefix("research:") {
        let index = tables
            .research_index
            .get(uid)
            .copied()
            .unwrap_or(1_000_000_000);
        return (3, SortKey::Number(index as i64));
    }
    if let Some(rest) = action.strip_prefix("trait:") {
        return (5, SortKey::Text(rest.to_owned()));
    }
    if action == "navi:UPo:2" {
        return (0, SortKey::Number(1_000_000));
    }
    if action == "navi:UPo:1" {
        return (0, SortKey::Number(1_000_010));
    }
    if let Some(digit) = action.strip_prefix("navi:PPo:") {
        if let Ok(level) = digit.parse::<i64>() {
            return (0, SortKey::Number(1_000_000 + level));
        }
    }
    if let Some(index) = HELD_ITEM_ACTIONS.iter().position(|name| *name == action) {
        return (0, SortKey::Number(1_000_020 + index as i64));
    }
    if action == E015_ACTION {
        return (0, SortKey::Number(1_000_024));
    }
    if action == FORTUNE_ACTION {
        return (0, SortKey::Number(1_000_060));
    }
    if action == CLOCK_ACTION {
        return (0, SortKey::Number(1_000_040));
    }
    if let Some(index) = E01A_ACTIONS.iter().position(|name| *name == action) {
        return (0, SortKey::Number(1_000_050 + index as i64));
    }
    if let Some(index) = MISSION_ACTIONS.iter().position(|name| *name == action) {
        return (13, SortKey::Number(index as i64));
    }
    if action.starts_with("exchange:") {
        return (10, SortKey::Text(action.to_owned()));
    }
    if let Some(uid) = action.strip_prefix("recycle:") {
        return (11, SortKey::Number(uid.parse().unwrap_or(0)));
    }
    if let Some(rest) = action.strip_prefix("sell:") {
        let parts: Vec<&str> = rest.split(':').collect();
        return (
            11,
            SortKey::Number(parts.get(1).and_then(|uid| uid.parse().ok()).unwrap_or(0)),
        );
    }
    if let Some(slot) = action.strip_prefix("quest_swap:") {
        return (12, SortKey::Number(slot.parse().unwrap_or(0)));
    }
    if let Some(digit) = action.strip_prefix("navi:CPo:") {
        if let Ok(level) = digit.parse::<i64>() {
            return (0, SortKey::Number(1_000_030 + level));
        }
    }
    if let Some(digit) = action.strip_prefix("navi:gPo:") {
        if let Ok(level) = digit.parse::<i64>() {
            return (0, SortKey::Number(1_000_020 + level));
        }
    }
    if let Some(raw) = action.strip_prefix("wildcard_board:") {
        let index = tables
            .board_index
            .get(raw)
            .copied()
            .unwrap_or(1_000_000_000);
        return (7, SortKey::Number(1000 + index));
    }
    if let Some(uid) = action.strip_prefix("wildcard:") {
        return (7, SortKey::Number(uid.parse().unwrap_or(0)));
    }
    if let Some(uid) = action.strip_prefix("reroll:") {
        return (8, SortKey::Number(uid.parse().unwrap_or(0)));
    }
    if action.starts_with("move:") || action.starts_with("stop:") {
        return (9, SortKey::Text(action.to_owned()));
    }
    if let Some(raw) = action.strip_prefix("select_wisp:") {
        let index = tables
            .select_raws
            .iter()
            .position(|candidate| candidate == raw)
            .map(|index| index as i64)
            .unwrap_or(99);
        return (6, SortKey::Number(index));
    }
    (4, SortKey::Text(action.to_owned()))
}

/// Canonical priority-ordered legal action list for an observation.
pub fn prioritize(actions: impl IntoIterator<Item = ActionId>) -> Vec<ActionId> {
    let mut seen = HashSet::new();
    let mut unique: Vec<ActionId> = actions
        .into_iter()
        .filter(|action| action_supported(action.as_str()))
        .filter(|action| seen.insert(action.clone()))
        .collect();
    unique.sort_by_cached_key(|action| sort_key(action.as_str()));
    unique
}

/// One probe observation, with everything a state-x-action row reads either off or on.
///
/// `Observation::default()` is the all-zero state. `rich = true` turns on each resource the
/// interaction block multiplies, one unit whose `id` is 1 (the uid every probe action names) and a
/// non-empty army, so a row that is `resource * action` shows its nonzero side instead of hiding
/// at zero.
fn probe_observation(rich: bool) -> Observation {
    let mut observation = Observation::default();
    if !rich {
        return observation;
    }
    let tables = tables();
    let raw = tables
        .unit_catalog
        .first()
        .cloned()
        .unwrap_or_else(|| "h000".to_owned());
    observation.gold = 4_000.0;
    observation.wood = 20.0;
    observation.held_wisps = 60.0;
    observation.select_wisps = 5.0;
    observation.line_count = 10.0;
    observation.army_size = 30.0;
    observation.wildcard_charges = 2.0;
    observation.rare_left = 2.0;
    observation.boss = true;
    observation.high_made = 3.0;
    observation.fusions_total = 30.0;
    observation.kompu = 10.0;
    observation.high_stock = 2.0;
    observation.trait_points = 3.0;
    observation.story_stage = 7.0;
    observation.ifct_lv = 1.0;
    observation.army = vec![raw.clone()];
    observation.units = vec![UnitObs {
        id: 1,
        raw,
        ability_levels: BTreeMap::new(),
        speed: 320.0,
        in_story: true,
        order_move: true,
    }];
    observation.casting_uids = vec![1];
    observation
}

/// One action per token family the mask can emit, so a probe row exists for every action shape.
fn probe_actions() -> Vec<String> {
    let tables = tables();
    let mut actions: Vec<String> = Vec::new();
    actions.extend(tables.action_kinds.iter().cloned());
    actions.extend(EXTRA_ACTIONS.iter().map(|name| (*name).to_owned()));
    actions.extend(UNSLOTTED_ACTIONS.iter().map(|name| (*name).to_owned()));
    actions.extend(VOCAB_ONLY_ACTIONS.iter().map(|name| (*name).to_owned()));
    actions.extend(NAVI_ACTIONS.iter().map(|name| (*name).to_owned()));
    actions.extend(HELD_ITEM_ACTIONS.iter().map(|name| (*name).to_owned()));
    actions.extend(MISSION_ACTIONS.iter().map(|name| (*name).to_owned()));
    actions.extend(E01A_ACTIONS.iter().map(|name| (*name).to_owned()));
    actions.push(E015_ACTION.to_owned());
    actions.push(FORTUNE_ACTION.to_owned());
    actions.push(CLOCK_ACTION.to_owned());
    actions.push("navi:random".to_owned());
    actions.push("warehouse:ao_toggle".to_owned());
    actions.push("select_wisp".to_owned());
    for raw in &tables.select_raws {
        actions.push(format!("select_wisp:{raw}"));
    }
    for name in &tables.hidden_catalog {
        actions.push(format!("hidden:{name}"));
    }
    for ability in tables.fuse_index.keys() {
        actions.push(format!("fuse:{ability}"));
    }
    for uid in &tables.research_catalog {
        actions.push(format!("research:{uid}"));
    }
    for spell in &tables.exchange_spells_v25 {
        actions.push(format!("exchange:{spell}"));
    }
    for spell in &tables.trait_spells {
        actions.push(format!("trait:{spell}@1"));
    }
    for spell in &tables.nv_trait_actions {
        actions.push(format!("trait:{spell}@1"));
    }
    for raw in tables.board_index.keys() {
        actions.push(format!("wildcard_board:{raw}"));
    }
    for token in [
        "wildcard:1",
        "reroll:1",
        "isekai_reroll:1",
        "recycle:1",
        "stop:1",
        "move:1:oc",
        "sell:rare:1",
        "quest_swap:0",
        "quest_swap:1",
        "quest_swap:2",
        "warehouse:store:1",
        "warehouse:take:1",
        "berry_shop:skin:h003:1",
        "berry_shop:title:39",
        "kc_cast:A0BZ:0.0:0.0",
        "kc_cast:A0UY",
        "kc_cast:A095:0.0:0.0",
        "kc_cast:A07X:0.0:0.0",
        "kc_cast:A07W:0.0:0.0",
        "kc_cast:A07T:0.0:0.0",
        "kc_cast:A07U:0.0:0.0",
        "kc_cast:A081:0.0:0.0",
        "kc_cast:A082",
        "alchemy:1",
        "open_chest",
        "open_bundle:A14A",
        "unique_dig",
        "parse_glyph",
        "combine_token",
        "lumber_gamble",
        "convert_dig",
        "bundle_gold",
        "use_item:AI11",
        "use_item:AI12",
        "use_item:AI16",
        "use_item:AI17",
        "use_item:AI21",
        "research:Rhra",
        "research:Rhfc",
        "research:Rhgb",
        "research:Rhpt",
        "quest:Q003",
        "trait:A11Y@1",
        "trait:1:A11Y",
        "trait:A14Q@1",
        "trait:A14R@1",
        "trait:A14U@1",
        "trait:A0FO@1",
        "trait:A114@1",
    ] {
        actions.push(token.to_owned());
    }
    actions
}

/// Every feature slot whose value can depend on which legal action the policy picks.
///
/// # What this measures
///
/// Softmax sees one row per legal action. A slot that holds the same value in every row adds the
/// same constant to every logit, so it cancels: no weight on it can reorder two actions. A large
/// part of the first 1,016 oracle slots is that kind - every observation scalar, and the 262-slot
/// army-count block, are copied into every action's row - so `cem`'s Gaussian draw over all
/// `FEATURE_WIDTH` slots spends that share of its noise on dimensions no weight can use. This
/// function names the slots that are *not*: the ones where some pair of action rows disagrees.
///
/// It is derived from the feature map alone - the layout, the catalogues the one-hots are cut from,
/// and one action per token family - so it needs no episode, no walk and no policy. That matters:
/// the project contract forbids fixing the CEM search range with a known policy or a walk, and a
/// name-derived mask is not trustworthy either (the oracle name list is documented as misaligned
/// with the value layout in this module's own docs).
///
/// Both probes are used: the all-zero state and a state with every interaction resource turned on.
/// A `resource * action` row is 0 for every action in the first and nonzero for its own action in
/// the second, so the union over the two covers it.
///
/// # What it does not prove
///
/// A slot outside the result is action-independent *for these probe observations*. A resource that
/// only the live game can raise would hide its row, so the set is offered as an opt-in search
/// scope (`CemConfig::action_scoped`) and the training path keeps the full-width default.
pub fn action_dependent_slots() -> &'static [usize] {
    static SLOTS: OnceLock<Vec<usize>> = OnceLock::new();
    SLOTS.get_or_init(|| {
        let actions = probe_actions();
        let mut union: BTreeSet<usize> = BTreeSet::new();
        for rich in [false, true] {
            let observation = probe_observation(rich);
            let rows: Vec<Vec<f64>> = actions
                .iter()
                .map(|action| feature_values(&observation, action))
                .collect();
            let Some(first) = rows.first() else {
                continue;
            };
            for slot in 0..first.len() {
                if rows.iter().skip(1).any(|row| row[slot] != first[slot]) {
                    union.insert(slot);
                }
            }
        }
        union.into_iter().collect()
    })
}

#[allow(clippy::too_many_arguments)]
fn match_needs(
    combo: &ComboTree,
    needs: &[(usize, u32)],
    mult: u32,
    depth: usize,
    visited: &UnitBitset,
    army_mask: &UnitBitset,
    scratch: &mut [u32],
    consumed: &mut [u32],
    touched: &mut Vec<usize>,
    missing_mask: &mut UnitBitset,
) -> f64 {
    let mut covered = 0.0f64;
    let mut to_expand: [(usize, u32); 16] = [(0, 0); 16];
    let mut expand_len = 0usize;
    let mut overflow_expand: Vec<(usize, u32)> = Vec::new();

    // First pass: greedily consume already-owned units at this level top-down.
    for &(u, q) in needs {
        let need = q.saturating_mul(mult);
        if need == 0 {
            continue;
        }
        let have = scratch[u].min(need);
        if have > 0 {
            if consumed[u] == 0 {
                touched.push(u);
            }
            scratch[u] -= have;
            consumed[u] += have;
            let unit_cost = if usize::from(combo.unit_height[u]) <= MAX_TREE_DEPTH {
                combo.base_cost_by_depth[depth][u]
            } else {
                calc_base_cost(u, depth, visited, &combo.canonical_producer)
            };
            covered += f64::from(have) * unit_cost;
        }
        let rem = need - have;
        if rem > 0 {
            missing_mask.set(u);
            if expand_len < to_expand.len() {
                to_expand[expand_len] = (u, rem);
                expand_len += 1;
            } else {
                overflow_expand.push((u, rem));
            }
        }
    }

    // Second pass: recurse into canonical sub-recipes for missing copies.
    if depth < MAX_TREE_DEPTH {
        let expand_one = |u: usize,
                          rem: u32,
                          scratch: &mut [u32],
                          consumed: &mut [u32],
                          touched: &mut Vec<usize>,
                          missing_mask: &mut UnitBitset|
         -> f64 {
            if visited.contains(u) {
                return 0.0;
            }
            let Some(sub_needs) = combo.canonical_producer[u].as_deref() else {
                return 0.0;
            };
            // O(1) bitset shortcut when no owned unit exists anywhere in u's canonical subtree.
            if depth + usize::from(combo.unit_height[u]) <= MAX_TREE_DEPTH
                && !army_mask.overlaps(&combo.unit_subtree_mask[u])
            {
                missing_mask.union_with(&combo.unit_subtree_mask[u]);
                return 0.0;
            }
            let mut next_vis = *visited;
            next_vis.set(u);
            match_needs(
                combo,
                sub_needs,
                rem,
                depth + 1,
                &next_vis,
                army_mask,
                scratch,
                consumed,
                touched,
                missing_mask,
            )
        };
        for &(u, rem) in &to_expand[..expand_len] {
            covered += expand_one(u, rem, scratch, consumed, touched, missing_mask);
        }
        for &(u, rem) in &overflow_expand {
            covered += expand_one(u, rem, scratch, consumed, touched, missing_mask);
        }
    }
    covered
}

fn insert_top_target(top: &mut Vec<(usize, f64)>, target_idx: usize, completion: f64) {
    let pos = top
        .iter()
        .position(|&(idx, comp)| {
            completion > comp + 1e-12 || ((completion - comp).abs() <= 1e-12 && target_idx < idx)
        })
        .unwrap_or(top.len());
    if pos < TREE_TOP_TARGETS {
        top.insert(pos, (target_idx, completion));
        if top.len() > TREE_TOP_TARGETS {
            top.pop();
        }
    }
}

fn compute_tree_state(counts: &BTreeMap<String, u32>) -> TreeState {
    let combo = &tables().combo_tree;
    let n = combo.num_units;
    let mut missing_demand = vec![0.0f64; n];
    let mut protected_priority = vec![0.0f64; n];
    let mut protected_needed = vec![0u32; n];
    let mut direct_high_step_half = UnitBitset::default();
    let mut top_targets: Vec<(usize, f64)> = Vec::with_capacity(TREE_TOP_TARGETS);

    if counts.is_empty() {
        return TreeState {
            closest_legend_completion: 0.0,
            closest_mythic_completion: 0.0,
            missing_demand,
            protected_priority,
            protected_needed,
            direct_high_step_half,
            top_targets,
        };
    }

    let mut base_counts = vec![0u32; n];
    let mut army_mask = UnitBitset::default();
    for (raw, &qty) in counts {
        if qty > 0 {
            if let Some(&uid) = combo.unit_id_by_raw.get(raw) {
                base_counts[uid] = qty;
                army_mask.set(uid);
            }
        }
    }

    let mut scratch = base_counts.clone();
    let mut consumed = vec![0u32; n];
    let mut touched: Vec<usize> = Vec::with_capacity(32);
    let mut closest_legend_completion = 0.0f64;
    let mut closest_mythic_completion = 0.0f64;

    for (target_idx, target) in combo.high_targets.iter().enumerate() {
        if !army_mask.overlaps(&target.subtree_mask) {
            continue;
        }
        let mut vis = UnitBitset::default();
        vis.set(target.out_id);
        let mut missing_mask = UnitBitset::default();
        let covered = match_needs(
            combo,
            &target.needs,
            1,
            1,
            &vis,
            &army_mask,
            &mut scratch,
            &mut consumed,
            &mut touched,
            &mut missing_mask,
        );
        let completion = (covered / target.total_base_units.max(1.0)).clamp(0.0, 1.0);
        if completion > 0.0 {
            if target.is_legend_or_boss_pct && completion > closest_legend_completion {
                closest_legend_completion = completion;
            }
            if target.is_mythic && completion > closest_mythic_completion {
                closest_mythic_completion = completion;
            }
            let prio = (completion * target.tier_weight).clamp(0.0, 1.0);
            if completion >= 1.0 - 1e-12 {
                missing_mask.set(target.out_id);
            }
            missing_mask.for_each_set(|u| {
                if prio > missing_demand[u] {
                    missing_demand[u] = prio;
                }
            });
            if completion >= TREE_PROTECT_THRESHOLD {
                for &u in &touched {
                    let qty = consumed[u];
                    if prio > protected_priority[u] + 1e-12 {
                        protected_priority[u] = prio;
                        protected_needed[u] = qty;
                    } else if (prio - protected_priority[u]).abs() <= 1e-12
                        && qty > protected_needed[u]
                    {
                        protected_needed[u] = qty;
                    }
                }
            }
            if completion >= TREE_STEP_THRESHOLD {
                for &(need_id, need_qty) in &target.needs {
                    if base_counts[need_id] < need_qty {
                        direct_high_step_half.set(need_id);
                    }
                }
            }
            insert_top_target(&mut top_targets, target_idx, completion);
        }
        for &u in &touched {
            scratch[u] = base_counts[u];
            consumed[u] = 0;
        }
        touched.clear();
    }

    TreeState {
        closest_legend_completion,
        closest_mythic_completion,
        missing_demand,
        protected_priority,
        protected_needed,
        direct_high_step_half,
        top_targets,
    }
}

#[derive(Debug, Clone)]
struct ReplayGoalItem {
    out_id: usize,
    qty: u32,
    needs: Vec<(usize, u32)>,
    unit_base_cost: f64,
    wood_cost: f64,
    is_ifct: bool,
    is_king: bool,
    is_apex: bool,
}

#[derive(Debug, Clone)]
struct ReplayBuildPlan {
    goals: Vec<ReplayGoalItem>,
}

#[derive(Debug, Clone)]
pub(crate) struct CoherentEval {
    /// `(unnormalized_weights_over_legal, suppress_advance_reserve)` when a coherent build step
    /// (`fuse:*`, `open_e01A:*`, or `select_wisp:*`) is ready now.
    pub action_weights: Option<(Vec<f64>, bool)>,
    /// Lumber required by the active `.w3g` plan's uncompleted apex recipes (`IF` / `IM` / `ET`).
    pub reserve_wood: f64,
}

fn parse_rfc4180_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' => in_quotes = true,
                ',' => {
                    row.push(std::mem::take(&mut field));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    if row.len() > 1 || row.first().is_some_and(|s| !s.is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    if row.len() > 1 || row.first().is_some_and(|s| !s.is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                _ => field.push(c),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        if row.len() > 1 || row.first().is_some_and(|s| !s.is_empty()) {
            rows.push(row);
        }
    }
    rows
}

/// True when `action` (`fuse:<ability>`) produces a non-apex intermediate Special/Rare unit
/// (`unit_height >= 2` and `unit_high_tier_weight.is_none()`) of which `observation.army` already
/// holds at least one copy (`counts >= 1`).
pub fn fuse_creates_excess_low_duplicate(
    state: &StateFeatures,
    observation: &Observation,
    action: &str,
) -> bool {
    let Some(ab) = action.strip_prefix("fuse:") else {
        return false;
    };
    if ab.starts_with("ET")
        || ab.starts_with("IM")
        || ab.starts_with("TR")
        || ab.starts_with("IF")
        || ab.starts_with("YY")
    {
        return false;
    }
    let tables = tables();
    let combo = &tables.combo_tree;
    let Some(recipe) = tables.recipes.get(ab) else {
        return false;
    };
    let Some((out_raw, q)) = recipe.outputs.first() else {
        return false;
    };
    if *q <= 0 {
        return false;
    }
    let Some(&out_id) = combo.unit_id_by_raw.get(out_raw) else {
        return false;
    };
    if combo.unit_high_tier_weight[out_id].is_some() || combo.unit_height[out_id] < 2 {
        return false;
    }
    if state.tree.missing_demand[out_id] > 1e-6 {
        return false;
    }
    let owned = state.counts.get(out_raw).copied().unwrap_or(0);
    let _ = observation;
    owned >= 2
}

/// If `observation.army` already holds 100% of the unit ingredients for at least one non-copy
/// recipe (`3`-wood Legendary `A0..`, `IF..`, `5`-wood Restricted `A02O`/`A0S0`, `10`-wood `A0K4`,
/// `TR..`/`IM..`/`ET..`) whose only unmet requirement is lumber or gold, return `(wood_need,
/// gold_need)` of the closest such recipe.
pub fn unit_ready_resource_deficit(observation: &Observation) -> Option<(f64, f64)> {
    let tables = tables();
    let counts = observation.army_counts();
    let king_blocked_all = (observation.vv - 1.0).abs() < 1e-6;
    let king_cap_one = observation.vv > 0.5 && !king_blocked_all;
    let owned_king = observation.top_tier.round().max(0.0) as u32;
    let ifct_lv = observation.ifct_lv.max(0.0);
    let mut best: Option<(f64, f64, f64)> = None;
    for (ab, recipe) in &tables.recipes {
        if matches!(
            ab.as_str(),
            "A0QG" | "A19S" | "A19T" | "A19U" | "A19V" | "A19W"
        ) || recipe.needs.is_empty()
        {
            continue;
        }
        let is_king = ab.starts_with("TR") || ab.starts_with("IM");
        if is_king && (king_blocked_all || (king_cap_one && owned_king >= 1)) {
            continue;
        }
        let w_need = if ab.starts_with("IF") {
            recipe.wood.max(0.0) + ifct_lv
        } else {
            recipe.wood.max(0.0)
        };
        let g_need = recipe.gold.max(0.0);
        if w_need <= 0.0 && g_need <= 0.0 {
            continue;
        }
        let units_ready = recipe
            .needs
            .iter()
            .all(|(raw, &q)| q <= 0 || counts.get(raw).copied().unwrap_or(0) >= q as u32);
        if !units_ready {
            continue;
        }
        let short_wood = observation.wood + 1e-6 < w_need;
        let short_gold = observation.gold + 1e-6 < g_need;
        if !short_wood && !short_gold {
            continue;
        }
        let w_gap = (w_need - observation.wood).max(0.0);
        let g_gap = ((g_need - observation.gold).max(0.0)) / 5000.0;
        let dist = w_gap + g_gap;
        if best.as_ref().is_none_or(|&(bd, _, _)| dist < bd) {
            best = Some((dist, w_need, g_need));
        }
    }
    best.map(|(_, w, g)| (w, g))
}

/// Set of coherent endgame team build plans extracted directly from `.w3g` clear trajectories.
#[derive(Debug, Clone, Default)]
pub struct ReplayBuildPlanSet {
    plans: Vec<ReplayBuildPlan>,
}

impl ReplayBuildPlanSet {
    pub fn len(&self) -> usize {
        self.plans.len()
    }

    pub fn is_empty(&self) -> bool {
        self.plans.is_empty()
    }

    pub fn extend(&mut self, other: Self) {
        self.plans.extend(other.plans);
    }

    /// Parse real human `unit-count-0` (`유닛카운트 == "0"`) clear rosters from `ord-recommend-*.csv`
    /// paired with `ord-units.csv` (`이름` -> little-endian 4-char WC3 rawcode `코드[::-1]`),
    /// returning `(deduplicated_top_plans, ancestor_recipe_breadth)`.
    pub fn from_combo_csv(
        combo_csv: &std::path::Path,
        units_csv: &std::path::Path,
        max_plans: usize,
    ) -> Result<(Self, BTreeMap<String, usize>), String> {
        let tables = tables();
        let combo = &tables.combo_tree;

        // Map each output rawcode to its canonical non-copy fusion recipe ability.
        let mut producer_by_raw: BTreeMap<String, String> = BTreeMap::new();
        for (ab, recipe) in &tables.recipes {
            if matches!(
                ab.as_str(),
                "A0QG" | "A19S" | "A19T" | "A19U" | "A19V" | "A19W"
            ) {
                continue;
            }
            for (out_raw, q) in &recipe.outputs {
                if *q > 0 {
                    producer_by_raw
                        .entry(out_raw.clone())
                        .or_insert_with(|| ab.clone());
                }
            }
        }

        let units_text = std::fs::read_to_string(units_csv)
            .map_err(|e| format!("failed to read {}: {e}", units_csv.display()))?;
        let unit_rows = parse_rfc4180_csv(units_text.trim_start_matches('\u{feff}'));
        if unit_rows.len() < 2 {
            return Err(format!("{} has no unit rows", units_csv.display()));
        }
        let u_hdr = &unit_rows[0];
        let name_col = u_hdr
            .iter()
            .position(|h| h.trim() == "이름")
            .ok_or_else(|| format!("{} missing 이름 column", units_csv.display()))?;
        let code_col = u_hdr
            .iter()
            .position(|h| h.trim() == "코드")
            .ok_or_else(|| format!("{} missing 코드 column", units_csv.display()))?;

        let mut name_to_raw: BTreeMap<String, String> = BTreeMap::new();
        for row in unit_rows.iter().skip(1) {
            let Some(name) = row.get(name_col).map(|s| s.trim()) else {
                continue;
            };
            let Some(code_field) = row.get(code_col).map(|s| s.trim()) else {
                continue;
            };
            if name.is_empty() || code_field.is_empty() || code_field == "RANDOM" {
                continue;
            }
            let mut chosen: Option<String> = None;
            for part in code_field.split('|') {
                let p = part.trim().trim_end_matches('_');
                if p.len() == 4 && p.is_ascii() {
                    let rev: String = p.chars().rev().collect();
                    let craftable = producer_by_raw.contains_key(&rev);
                    let known = combo.unit_id_by_raw.contains_key(&rev);
                    if craftable {
                        chosen = Some(rev);
                        break;
                    } else if known || chosen.is_none() {
                        chosen = Some(rev);
                    }
                }
            }
            if let Some(raw) = chosen {
                name_to_raw.insert(name.to_owned(), raw);
            }
        }

        let combo_text = std::fs::read_to_string(combo_csv)
            .map_err(|e| format!("failed to read {}: {e}", combo_csv.display()))?;
        let combo_rows = parse_rfc4180_csv(combo_text.trim_start_matches('\u{feff}'));
        if combo_rows.len() < 2 {
            return Err(format!("{} has no combo rows", combo_csv.display()));
        }
        let c_hdr = &combo_rows[0];
        let uc_col = c_hdr
            .iter()
            .position(|h| h.trim() == "유닛카운트")
            .ok_or_else(|| format!("{} missing 유닛카운트 column", combo_csv.display()))?;
        let comp_col = c_hdr
            .iter()
            .position(|h| h.trim() == "유닛구성")
            .ok_or_else(|| format!("{} missing 유닛구성 column", combo_csv.display()))?;

        let mut recipe_breadth: BTreeMap<String, usize> = BTreeMap::new();
        let mut plan_buckets: BTreeMap<Vec<(usize, u32)>, (usize, usize, ReplayBuildPlan)> =
            BTreeMap::new();

        fn collect_ancestor_recipes(
            raw: &str,
            producer_by_raw: &BTreeMap<String, String>,
            recipes: &HashMap<String, Recipe>,
            visited: &mut std::collections::BTreeSet<String>,
        ) {
            let Some(ab) = producer_by_raw.get(raw) else {
                return;
            };
            if !visited.insert(ab.clone()) {
                return;
            }
            if let Some(recipe) = recipes.get(ab) {
                for (in_raw, &q) in &recipe.needs {
                    if q > 0 {
                        collect_ancestor_recipes(in_raw, producer_by_raw, recipes, visited);
                    }
                }
            }
        }

        for (row_idx, row) in combo_rows.iter().skip(1).enumerate() {
            let Some(uc) = row.get(uc_col).map(|s| s.trim()) else {
                continue;
            };
            if uc != "0" {
                continue;
            }
            let Some(comp) = row.get(comp_col).map(|s| s.trim()) else {
                continue;
            };
            if comp.is_empty() {
                continue;
            }
            let mut roster: BTreeMap<String, u32> = BTreeMap::new();
            for entry in comp.split(" / ") {
                let entry = entry.trim();
                if entry.is_empty() {
                    continue;
                }
                let (base_name, mult) = match entry.rsplit_once(" x") {
                    Some((lhs, rhs)) if !rhs.is_empty() && rhs.chars().all(|c| c.is_ascii_digit()) => {
                        let m = rhs.parse::<u32>().unwrap_or(1).max(1);
                        (lhs.trim(), m)
                    }
                    _ => (entry, 1),
                };
                if let Some(raw) = name_to_raw.get(base_name) {
                    *roster.entry(raw.clone()).or_insert(0) += mult;
                }
            }
            if roster.is_empty() {
                continue;
            }

            let mut row_recipes = std::collections::BTreeSet::new();
            let mut goals = Vec::new();
            for (out_raw, count) in &roster {
                collect_ancestor_recipes(
                    out_raw,
                    &producer_by_raw,
                    &tables.recipes,
                    &mut row_recipes,
                );
                let Some(ab) = producer_by_raw.get(out_raw) else {
                    continue;
                };
                let Some(&out_id) = combo.unit_id_by_raw.get(out_raw) else {
                    continue;
                };
                let is_apex = ab.starts_with("ET")
                    || ab.starts_with("IM")
                    || ab.starts_with("TR")
                    || ab.starts_with("IF");
                // Include both apex carries (`ET`/`IM`/`TR`/`IF`) and every craftable Special/Rare/
                // Legendary/`YY` support (`unit_height >= 2`, e.g. armor-shred, slow, stun, aura).
                if !is_apex
                    && combo.unit_high_tier_weight[out_id].is_none()
                    && combo.unit_height[out_id] < 2
                {
                    continue;
                }
                let Some(recipe) = tables.recipes.get(ab) else {
                    continue;
                };
                let needs: Vec<(usize, u32)> = recipe
                    .needs
                    .iter()
                    .filter_map(|(raw, &q)| {
                        (q > 0)
                            .then(|| combo.unit_id_by_raw.get(raw).map(|&id| (id, q as u32)))
                            .flatten()
                    })
                    .collect();
                if needs.is_empty() {
                    continue;
                }
                let mut vis = UnitBitset::default();
                vis.set(out_id);
                let unit_base_cost = needs
                    .iter()
                    .map(|&(v, q)| {
                        f64::from(q) * calc_base_cost(v, 1, &vis, &combo.canonical_producer)
                    })
                    .sum::<f64>()
                    .max(1.0);
                let is_ifct = ab.starts_with("IF");
                let is_king = ab.starts_with("TR") || ab.starts_with("IM");
                goals.push(ReplayGoalItem {
                    out_id,
                    qty: (*count).min(3),
                    needs,
                    unit_base_cost,
                    wood_cost: recipe.wood.max(0.0),
                    is_ifct,
                    is_king,
                    is_apex,
                });
            }
            for ab in row_recipes {
                *recipe_breadth.entry(ab).or_insert(0) += 1;
            }
            goals.sort_by(|a, b| {
                b.is_apex
                    .cmp(&a.is_apex)
                    .then_with(|| b.unit_base_cost.total_cmp(&a.unit_base_cost))
                    .then_with(|| a.out_id.cmp(&b.out_id))
            });
            if !goals.is_empty() {
                let sig: Vec<(usize, u32)> = goals.iter().map(|g| (g.out_id, g.qty)).collect();
                let entry = plan_buckets
                    .entry(sig)
                    .or_insert_with(|| (0, row_idx, ReplayBuildPlan { goals }));
                entry.0 += 1;
            }
        }

        let mut ranked_plans: Vec<(usize, usize, ReplayBuildPlan)> =
            plan_buckets.into_values().collect();
        ranked_plans.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let cap = if max_plans == 0 {
            ranked_plans.len()
        } else {
            max_plans
        };
        let plans = ranked_plans
            .into_iter()
            .take(cap)
            .map(|(_, _, p)| p)
            .collect();
        Ok((Self { plans }, recipe_breadth))
    }

    /// Reconstruct each trajectory's final board carries & high-tier supports by simulating its
    /// chronological `fuse:<ability>` sequence on `tables().recipes`.
    pub(crate) fn from_fusion_sequences(sequences: &[Vec<String>]) -> Self {
        let tables = tables();
        let combo = &tables.combo_tree;
        let mut plans = Vec::new();

        for seq in sequences {
            if seq.is_empty() {
                continue;
            }
            let mut net: BTreeMap<String, (i64, String)> = BTreeMap::new();
            for ab in seq {
                if matches!(
                    ab.as_str(),
                    "A0QG" | "A19S" | "A19T" | "A19U" | "A19V" | "A19W"
                ) {
                    continue;
                }
                let Some(recipe) = tables.recipes.get(ab) else {
                    continue;
                };
                for (in_raw, &q) in &recipe.needs {
                    if q > 0 {
                        if let Some(entry) = net.get_mut(in_raw) {
                            entry.0 = (entry.0 - q).max(0);
                        }
                    }
                }
                for (out_raw, q) in &recipe.outputs {
                    if *q > 0 {
                        let entry = net
                            .entry(out_raw.clone())
                            .or_insert_with(|| (0, ab.clone()));
                        entry.0 += *q;
                        entry.1 = ab.clone();
                    }
                }
            }

            let mut goals = Vec::new();
            for (out_raw, (count, ab)) in net {
                if count <= 0 {
                    continue;
                }
                let Some(&out_id) = combo.unit_id_by_raw.get(&out_raw) else {
                    continue;
                };
                let is_apex = ab.starts_with("ET")
                    || ab.starts_with("IM")
                    || ab.starts_with("TR")
                    || ab.starts_with("IF");
                if !is_apex && combo.unit_high_tier_weight[out_id].is_none() {
                    continue;
                }
                let Some(recipe) = tables.recipes.get(&ab) else {
                    continue;
                };
                let needs: Vec<(usize, u32)> = recipe
                    .needs
                    .iter()
                    .filter_map(|(raw, &q)| {
                        (q > 0)
                            .then(|| combo.unit_id_by_raw.get(raw).map(|&id| (id, q as u32)))
                            .flatten()
                    })
                    .collect();
                if needs.is_empty() {
                    continue;
                }
                let mut vis = UnitBitset::default();
                vis.set(out_id);
                let unit_base_cost = needs
                    .iter()
                    .map(|&(v, q)| {
                        f64::from(q) * calc_base_cost(v, 1, &vis, &combo.canonical_producer)
                    })
                    .sum::<f64>()
                    .max(1.0);
                let is_ifct = ab.starts_with("IF");
                let is_king = ab.starts_with("TR") || ab.starts_with("IM");
                goals.push(ReplayGoalItem {
                    out_id,
                    qty: (count as u32).min(3),
                    needs,
                    unit_base_cost,
                    wood_cost: recipe.wood.max(0.0),
                    is_ifct,
                    is_king,
                    is_apex,
                });
            }

            goals.sort_by(|a, b| {
                b.is_apex
                    .cmp(&a.is_apex)
                    .then_with(|| b.unit_base_cost.total_cmp(&a.unit_base_cost))
                    .then_with(|| a.out_id.cmp(&b.out_id))
            });
            if goals.iter().any(|g| g.is_apex) {
                plans.push(ReplayBuildPlan { goals });
            }
        }

        Self { plans }
    }

    pub(crate) fn evaluate<F>(
        &self,
        observation: &Observation,
        legal: &[ActionId],
        power: f64,
        fuse_breadth: F,
    ) -> Option<CoherentEval>
    where
        F: Fn(&str) -> usize,
    {
        if self.plans.is_empty() {
            return None;
        }
        let tables = tables();
        let combo = &tables.combo_tree;
        let n = combo.num_units;
        let mut base_counts = vec![0u32; n];
        for raw in &observation.army {
            if let Some(&uid) = combo.unit_id_by_raw.get(raw) {
                base_counts[uid] += 1;
            }
        }

        let king_blocked_all = (observation.vv - 1.0).abs() < 1e-6;
        let king_cap_one = observation.vv > 0.5 && !king_blocked_all;
        let owned_king = observation.top_tier.round().max(0.0) as u32;
        let ifct_lv = observation.ifct_lv.max(0.0);

        let mut scratch = vec![0u32; n];
        let mut consumed = vec![0u32; n];
        let mut touched: Vec<usize> = Vec::with_capacity(32);

        let mut score_plan = |plan: &ReplayBuildPlan,
                              counts: &[u32]|
         -> (f64, f64, f64, bool, UnitBitset) {
            scratch.copy_from_slice(counts);
            let mut king_used = owned_king;
            let mut total_weighted = 0.0f64;
            let mut completed_weighted = 0.0f64;
            let mut rem_goals: Vec<(&ReplayGoalItem, u32, f64)> =
                Vec::with_capacity(plan.goals.len());

            for g in &plan.goals {
                let allowed_qty = if g.is_king {
                    if king_blocked_all {
                        0
                    } else if king_cap_one {
                        1u32.saturating_sub(king_used)
                    } else {
                        g.qty
                    }
                } else {
                    g.qty
                };
                if allowed_qty == 0 {
                    continue;
                }
                if g.is_king {
                    king_used = king_used.saturating_add(allowed_qty);
                }
                let mult_w = if g.is_apex { 1.5 } else { 1.0 };
                total_weighted += f64::from(allowed_qty) * g.unit_base_cost * mult_w;
                let owned = scratch[g.out_id].min(allowed_qty);
                scratch[g.out_id] -= owned;
                completed_weighted += f64::from(owned) * g.unit_base_cost * mult_w;
                if owned < allowed_qty {
                    rem_goals.push((g, allowed_qty - owned, mult_w));
                }
            }

            let mut missing_mask = UnitBitset::default();
            let mut needed_wood = 0.0f64;
            let mut covered_weighted = 0.0f64;
            let has_uncompleted = !rem_goals.is_empty();

            let mut army_mask = UnitBitset::default();
            for (u, &q) in scratch.iter().enumerate() {
                if q > 0 {
                    army_mask.set(u);
                }
            }

            for (g, rem_qty, mult_w) in rem_goals.into_iter().take(6) {
                if g.is_apex {
                    let w_need = if g.is_ifct {
                        3.0 + ifct_lv
                    } else {
                        g.wood_cost
                    };
                    if w_need > needed_wood {
                        needed_wood = w_need;
                    }
                }
                missing_mask.set(g.out_id);
                let mut vis = UnitBitset::default();
                vis.set(g.out_id);
                touched.clear();
                let cov = match_needs(
                    combo,
                    &g.needs,
                    rem_qty,
                    1,
                    &vis,
                    &army_mask,
                    &mut scratch,
                    &mut consumed,
                    &mut touched,
                    &mut missing_mask,
                );
                if !touched.is_empty() {
                    for &u in &touched {
                        consumed[u] = 0;
                    }
                    army_mask = UnitBitset::default();
                    for (u, &q) in scratch.iter().enumerate() {
                        if q > 0 {
                            army_mask.set(u);
                        }
                    }
                }
                covered_weighted += cov * mult_w;
            }

            let progress = completed_weighted + covered_weighted;
            let ratio = if total_weighted > 0.0 {
                progress / total_weighted
            } else {
                0.0
            };
            (progress, ratio, needed_wood, has_uncompleted, missing_mask)
        };

        let mut best: Option<(usize, f64, f64, f64, bool, UnitBitset)> = None;
        for (idx, plan) in self.plans.iter().enumerate() {
            let (prog, ratio, wood, has_uncomp, mask) = score_plan(plan, &base_counts);
            if prog <= 0.0 && ratio <= 0.0 && !has_uncomp {
                continue;
            }
            let better = match &best {
                None => true,
                Some((_, _, best_ratio, _, best_uncomp, _)) => {
                    (has_uncomp && !*best_uncomp)
                        || (has_uncomp == *best_uncomp && ratio > *best_ratio + 1e-12)
                }
            };
            if better {
                best = Some((idx, prog, ratio, wood, has_uncomp, mask));
            }
        }

        let (best_idx, pre_prog, _pre_ratio, reserve_wood, _has_uncomp, missing_mask) = best?;
        let best_plan = &self.plans[best_idx];
        let protect_active = pre_prog > 0.0;

        // 1. Coherent `fuse:<ability>` step:
        //    - Pass A (`in_plan = true`): output unit is in `missing_mask` of `best_plan` and
        //      executing it preserves/advances `best_plan` (`post_prog >= pre_prog`).
        //    - Pass B (`in_plan = false`, spare-unit tempo fusions): corpus-attested `fuse:*`
        //      (`fuse_breadth(ability) > 0`) that consumes ZERO reserved ingredients of `best_plan`
        //      (`post_prog >= pre_prog`), spends no reserved lumber, and avoids piling duplicate
        //      Rare+ units (`unit_height >= 2` requires `base_counts[out_id] == 0`), keeping early-
        //      and mid-game combat tempo strong while `best_plan` assembles.
        if legal.iter().any(|a| a.as_str().starts_with("fuse:")) {
            let mut post_counts = base_counts.clone();
            for in_plan_pass in [true, false] {
                let mut weights = vec![0.0f64; legal.len()];
                let mut any_fuse = false;
                for (idx, action) in legal.iter().enumerate() {
                    let Some(ability) = action.as_str().strip_prefix("fuse:") else {
                        continue;
                    };
                    let Some(recipe) = tables.recipes.get(ability) else {
                        continue;
                    };
                    let Some((out_raw, _)) = recipe.outputs.first() else {
                        continue;
                    };
                    let Some(&out_id) = combo.unit_id_by_raw.get(out_raw) else {
                        continue;
                    };
                    let in_plan = missing_mask.contains(out_id);
                    if in_plan_pass != in_plan {
                        continue;
                    }
                    let breadth = fuse_breadth(ability);
                    if !in_plan {
                        if breadth == 0 {
                            continue;
                        }
                        if combo.unit_height[out_id] >= 2 && base_counts[out_id] >= 1 {
                            continue;
                        }
                        let w_cost = if ability.starts_with("IF") {
                            3.0 + ifct_lv
                        } else {
                            recipe.wood.max(0.0)
                        };
                        if w_cost > 0.0
                            && reserve_wood > 0.0
                            && observation.wood - w_cost + 1e-6 < reserve_wood
                        {
                            continue;
                        }
                    }
                    post_counts.copy_from_slice(&base_counts);
                    let mut valid = true;
                    for (in_raw, &q) in &recipe.needs {
                        if q > 0 {
                            if let Some(&in_id) = combo.unit_id_by_raw.get(in_raw) {
                                if post_counts[in_id] < q as u32 {
                                    valid = false;
                                    break;
                                }
                                post_counts[in_id] -= q as u32;
                            }
                        }
                    }
                    if !valid {
                        continue;
                    }
                    for (o_raw, q) in &recipe.outputs {
                        if *q > 0 {
                            if let Some(&o_id) = combo.unit_id_by_raw.get(o_raw) {
                                post_counts[o_id] += *q as u32;
                            }
                        }
                    }
                    let (post_prog, _, _, _, _) = score_plan(best_plan, &post_counts);
                    if (in_plan || protect_active) && post_prog + 1e-9 < pre_prog {
                        continue;
                    }
                    let is_apex = ability.starts_with("ET")
                        || ability.starts_with("IM")
                        || ability.starts_with("TR")
                        || ability.starts_with("IF");
                    let gain = (post_prog - pre_prog).max(0.0);
                    let w = if is_apex {
                        10.0 + gain
                    } else if in_plan {
                        (1.0 + gain + (breadth as f64) * 0.1).powf(power.max(0.5))
                    } else {
                        (breadth as f64).powf(power)
                    };
                    if w.is_finite() && w > 0.0 {
                        weights[idx] = w;
                        any_fuse = true;
                    }
                }
                if any_fuse {
                    return Some(CoherentEval {
                        action_weights: Some((weights, false)),
                        reserve_wood,
                    });
                }
            }
        }

        // 2. Coherent `open_e01A:<mc|Gc|rc>` choice aligned with `best_plan`.
        if legal.iter().any(|a| a.as_str().starts_with("open_e01A:")) {
            let mut weights = vec![0.0f64; legal.len()];
            let mut any_e01a = false;
            let mut post_counts = base_counts.clone();
            for (idx, action) in legal.iter().enumerate() {
                let grants: &[&str] = match action.as_str() {
                    "open_e01A:Gc" => &["h04S"],
                    "open_e01A:mc" => &["h0BR"],
                    "open_e01A:rc" => &["h05X", "h060"],
                    _ => continue,
                };
                post_counts.copy_from_slice(&base_counts);
                let mut in_mask = false;
                for &g_raw in grants {
                    if let Some(&gid) = combo.unit_id_by_raw.get(g_raw) {
                        post_counts[gid] += 1;
                        if missing_mask.contains(gid) {
                            in_mask = true;
                        }
                    }
                }
                let (post_prog, _, _, _, _) = score_plan(best_plan, &post_counts);
                let delta = post_prog - pre_prog;
                if delta > 1e-9 || in_mask {
                    weights[idx] = delta.max(1.0);
                    any_e01a = true;
                }
            }
            if any_e01a {
                return Some(CoherentEval {
                    action_weights: Some((weights, true)),
                    reserve_wood,
                });
            }
        }

        // 3. Coherent `select_wisp:<raw>` choice: pick common wisps that strictly advance
        // `best_plan`'s uncompleted `.w3g` recipes (`tree:select_wisp_demand` alignment).
        if legal.iter().any(|a| a.as_str().starts_with("select_wisp:")) {
            let mut weights = vec![0.0f64; legal.len()];
            let mut any_delta = false;
            let mut post_counts = base_counts.clone();
            for (idx, action) in legal.iter().enumerate() {
                let Some(raw) = action.as_str().strip_prefix("select_wisp:") else {
                    continue;
                };
                let Some(&raw_id) = combo.unit_id_by_raw.get(raw) else {
                    continue;
                };
                post_counts.copy_from_slice(&base_counts);
                post_counts[raw_id] += 1;
                let (post_prog, _, _, _, _) = score_plan(best_plan, &post_counts);
                let delta = post_prog - pre_prog;
                if delta > 1e-9 {
                    weights[idx] = delta.powf(power.max(0.5));
                    any_delta = true;
                }
            }
            if !any_delta {
                for (idx, action) in legal.iter().enumerate() {
                    let Some(raw) = action.as_str().strip_prefix("select_wisp:") else {
                        continue;
                    };
                    if let Some(&raw_id) = combo.unit_id_by_raw.get(raw) {
                        if missing_mask.contains(raw_id) {
                            weights[idx] = 1.0;
                            any_delta = true;
                        }
                    }
                }
            }
            if any_delta {
                return Some(CoherentEval {
                    action_weights: Some((weights, true)),
                    reserve_wood,
                });
            }
        }

        Some(CoherentEval {
            action_weights: None,
            reserve_wood,
        })
    }
}

#[inline]
fn accumulate_distinct_aura(
    raw: &str,
    bits_map: &HashMap<String, Vec<(usize, f64)>>,
    mask: &mut AuraMask,
    sum: &mut f64,
) {
    if let Some(bits) = bits_map.get(raw) {
        for &(bit_id, val) in bits {
            if !mask.contains(bit_id) {
                mask.set(bit_id);
                *sum += val;
            }
        }
    }
}

#[inline]
fn marginal_aura_gain_unit(
    raw: &str,
    bits_map: &HashMap<String, Vec<(usize, f64)>>,
    owned: AuraMask,
) -> f64 {
    let mut seen_mask = owned;
    let mut added = 0.0f64;
    if let Some(bits) = bits_map.get(raw) {
        for &(bit_id, val) in bits {
            if !seen_mask.contains(bit_id) {
                seen_mask.set(bit_id);
                added += val;
            }
        }
    }
    added
}

#[inline]
fn marginal_aura_gain(
    outputs: &[(String, i64)],
    bits_map: &HashMap<String, Vec<(usize, f64)>>,
    owned: AuraMask,
) -> f64 {
    if outputs.is_empty() {
        return 0.0;
    }
    let mut seen_mask = owned;
    let mut added = 0.0f64;
    for (raw, _) in outputs {
        if let Some(bits) = bits_map.get(raw) {
            for &(bit_id, val) in bits {
                if !seen_mask.contains(bit_id) {
                    seen_mask.set(bit_id);
                    added += val;
                }
            }
        }
    }
    added
}

fn compute_army_synergy(counts: &BTreeMap<String, u32>) -> ArmySynergy {
    if counts.is_empty() {
        return ArmySynergy::default();
    }
    let tables = tables();
    let mut owned_shred_abilities = AuraMask::default();
    let mut owned_as_auras = AuraMask::default();
    let mut owned_dmg_auras = AuraMask::default();
    let mut owned_mana_regen_auras = AuraMask::default();
    let mut owned_hp_regen_auras = AuraMask::default();

    let mut stun_sum = 0.0f64;
    let mut slow_sum = 0.0f64;
    let mut proc_shred_sum = 0.0f64;
    let mut as_aura_sum = 0.0f64;
    let mut dmg_aura_sum = 0.0f64;
    let mut magic_amp_sum = 0.0f64;
    let mut all_dmg_amp_sum = 0.0f64;
    let mut burst_sum = 0.0f64;
    let mut mana_regen_sum = 0.0f64;
    let mut hp_regen_sum = 0.0f64;

    let mut total_dps = 0.0f64;
    let mut aoe_dps = 0.0f64;
    let mut physical_dps = 0.0f64;
    let mut total_units = 0.0f64;
    let mut mana_units = 0.0f64;
    let mut has_air = false;
    let mut min_speed = f64::INFINITY;

    for (raw, &qty) in counts {
        if qty == 0 {
            continue;
        }
        if let Some(bits) = tables.armor_shred_bits.get(raw) {
            for &(bit_id, _) in bits {
                owned_shred_abilities.set(bit_id);
            }
        }
        accumulate_distinct_aura(raw, &tables.as_aura_bits, &mut owned_as_auras, &mut as_aura_sum);
        accumulate_distinct_aura(raw, &tables.dmg_aura_bits, &mut owned_dmg_auras, &mut dmg_aura_sum);
        accumulate_distinct_aura(
            raw,
            &tables.mana_regen_aura_bits,
            &mut owned_mana_regen_auras,
            &mut mana_regen_sum,
        );
        accumulate_distinct_aura(
            raw,
            &tables.hp_regen_aura_bits,
            &mut owned_hp_regen_auras,
            &mut hp_regen_sum,
        );

        let spec = tables
            .unit_card_specs
            .get(raw)
            .copied()
            .unwrap_or_default();
        let q = f64::from(qty);
        total_units += q;
        stun_sum += spec.stun_power * q;
        // Distinct slow units/auras (duplicate copies of the same slow aura do not stack).
        slow_sum += spec.slow_power;
        proc_shred_sum += spec.proc_armor_shred * q;
        magic_amp_sum += spec.magic_amp * q;
        all_dmg_amp_sum += spec.all_dmg_amp * q;
        burst_sum += spec.single_hit_burst.max(spec.pct_hp_or_execute) * q;
        if spec.uses_mana {
            mana_units += q;
        }
        if spec.is_air {
            has_air = true;
        }
        if spec.raw_speed > 0.0 && spec.raw_speed < min_speed {
            min_speed = spec.raw_speed;
        }
        let dps = tables
            .unit_stats
            .get(raw)
            .map(|stats| stats[0])
            .or_else(|| tables.extra_unit_base_dps.get(raw).copied())
            .unwrap_or(0.0);
        if dps > 0.0 {
            let unit_total = dps * q;
            total_dps += unit_total;
            if spec.aoe_line_clear > 0.0 {
                aoe_dps += unit_total;
            }
            if !spec.is_magic_or_univ {
                physical_dps += unit_total;
            }
        }
    }

    let denom = total_dps.max(1.0);
    let unit_denom = total_units.max(1.0);
    let army_min_speed = if min_speed.is_finite() {
        ((min_speed - 350.0) / 172.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ArmySynergy {
        owned_shred_abilities,
        owned_as_auras,
        owned_dmg_auras,
        owned_mana_regen_auras,
        owned_hp_regen_auras,
        army_stun_power: clamp_top(stun_sum / 4.0, 1.5),
        army_slow_power: clamp_top(slow_sum / 3.0, 1.5),
        army_aoe_dps_frac: (aoe_dps / denom).clamp(0.0, 1.0),
        army_physical_dps_frac: (physical_dps / denom).clamp(0.0, 1.0),
        army_proc_armor_shred: clamp_top(proc_shred_sum / 3.0, 1.5),
        army_as_aura: clamp_top(as_aura_sum / 1.5, 1.5),
        army_dmg_aura: clamp_top(dmg_aura_sum / 1.5, 1.5),
        army_magic_amp: clamp_top(magic_amp_sum / 2.0, 1.5),
        army_all_dmg_amp: clamp_top(all_dmg_amp_sum / 2.0, 1.5),
        army_burst_power: clamp_top(burst_sum / 3.0, 1.5),
        army_mana_regen: clamp_top(mana_regen_sum / 8.0, 1.5),
        army_mana_users_frac: (mana_units / unit_denom).clamp(0.0, 1.0),
        army_hp_regen_aura: clamp_top(hp_regen_sum / 5.0, 1.5),
        has_air_unit: if has_air { 1.0 } else { 0.0 },
        army_min_speed,
    }
}

/// The observation-only part of the feature map, computed once per decision step.
///
/// Before this type existed, `feature_vector` rebuilt every observation-derived slot for every
/// legal action: one `army_counts()` `BTreeMap`, four `unit_catalog` sweeps, the upgrade sweep and
/// the army damage sum, repeated per action. Those slots hold the SAME value in every action's row
/// (softmax cancels a constant), so the repetition could not change a decision - it only cost time.
/// On a real step the legal list is tens of actions wide, so that block was the majority of the
/// feature cost.
///
/// A `StateFeatures` is that block, filled once. [`StateFeatures::vector`] starts from the template
/// and writes only the action slots, and every existing entry point
/// ([`feature_vector`], [`super::bc`], [`super::cem`], [`super::reinforce`], `or-ordr-mlp`) agrees
/// with it bit for bit: `tests::the_state_features_path_matches_the_stateless_path` pins the two
/// paths together on every action form.
#[derive(Debug, Clone)]
pub struct StateFeatures {
    template: [f64; FEATURE_WIDTH],
    counts: BTreeMap<String, u32>,
    interactions: [f64; INTERACTION_TERMS.len()],
    tree: TreeState,
    synergy: ArmySynergy,
}

impl StateFeatures {
    /// The template every action's row starts from: state slots filled, action slots zero.
    pub fn template(&self) -> &[f64; FEATURE_WIDTH] {
        &self.template
    }

    /// The army composition the state pass measured, reused by the action slots.
    pub fn army_counts(&self) -> &BTreeMap<String, u32> {
        &self.counts
    }

    /// Up to 6 closest high-tier combination targets `(target_index, completion)` in this state.
    pub fn top_high_targets(&self) -> &[(usize, f64)] {
        &self.tree.top_targets
    }

    /// One action's vector: the state template plus the action slots, on the stack.
    pub fn vector(&self, observation: &Observation, action: &str) -> [f64; FEATURE_WIDTH] {
        let mut out = self.template;
        self.fill_action(observation, action, &mut out);
        out
    }

    /// Writes [`StateFeatures::vector`]'s result into `out` instead of returning it.
    ///
    /// The template is copied in first, so `out` may be any buffer: this is the self-contained
    /// in-place form, no heap block either way.
    #[inline]
    pub fn fill_vector(
        &self,
        observation: &Observation,
        action: &str,
        out: &mut [f64; FEATURE_WIDTH],
    ) {
        *out = self.template;
        self.fill_action(observation, action, out);
    }

    /// Writes one action's row into `out`, which must already hold [`StateFeatures::template`].
    ///
    /// This is the form a scoring loop over a step's legal actions wants: the `FEATURE_WIDTH` state
    /// slots are identical in every action's row and the action pass never writes them, so one
    /// buffer seeded from the template serves every action - one `8 KB` copy per decision instead of
    /// one per action, and no allocation at all.
    #[inline]
    pub fn fill_action(
        &self,
        observation: &Observation,
        action: &str,
        out: &mut [f64; FEATURE_WIDTH],
    ) {
        let filled = fill::<true>(
            observation,
            &self.counts,
            &self.interactions,
            &self.tree,
            &self.synergy,
            action,
            out,
        );
        debug_assert_eq!(filled, FEATURE_WIDTH, "the action pass fills every slot");
    }

    /// Every row a policy needs for one decision: one state pass, then one action pass per action.
    ///
    /// The rows are `[f64; FEATURE_WIDTH]` arrays rather than `Vec<f64>`, so scoring a step does not
    /// allocate a heap block per legal action.
    pub fn vectors<'a>(
        &self,
        observation: &Observation,
        actions: impl IntoIterator<Item = &'a ActionId>,
    ) -> Vec<[f64; FEATURE_WIDTH]> {
        actions
            .into_iter()
            .map(|action| self.vector(observation, action.as_str()))
            .collect()
    }
}

/// Compute the observation-only block once for a decision step.
pub fn compute_state_features(observation: &Observation) -> StateFeatures {
    let counts = observation.army_counts();
    let mut interactions = [0.0; INTERACTION_TERMS.len()];
    for (index, (resource, scale, _token)) in INTERACTION_TERMS.iter().enumerate() {
        interactions[index] = clamp_top(interaction_amount(resource, observation) / scale, 2.0);
    }
    let tree = compute_tree_state(&counts);
    let synergy = compute_army_synergy(&counts);
    let mut template = [0.0; FEATURE_WIDTH];
    let filled = fill::<false>(
        observation,
        &counts,
        &interactions,
        &tree,
        &synergy,
        "",
        &mut template,
    );
    debug_assert_eq!(filled, FEATURE_WIDTH, "the state pass fills every slot");
    StateFeatures {
        template,
        counts,
        interactions,
        tree,
        synergy,
    }
}

/// [`feature_vector`] for a step whose state block is already computed.
#[inline]
pub fn feature_vector_with_state(
    state: &StateFeatures,
    observation: &Observation,
    action: &ActionId,
) -> [f64; FEATURE_WIDTH] {
    state.vector(observation, action.as_str())
}

/// [`feature_vector_with_state`] for the learner's internal string callers.
#[inline]
pub fn feature_vector_with_state_str(
    state: &StateFeatures,
    observation: &Observation,
    action: &str,
) -> [f64; FEATURE_WIDTH] {
    state.vector(observation, action)
}

/// [`feature_vector_with_state`] written into a caller-owned buffer: no allocation, no return copy.
#[inline]
pub fn fill_feature_vector_with_state(
    state: &StateFeatures,
    observation: &Observation,
    action: &ActionId,
    out: &mut [f64; FEATURE_WIDTH],
) {
    state.fill_vector(observation, action.as_str(), out);
}

/// [`fill_state_features`]: compute the state block once and write its template into `out`.
///
/// `out` then holds what [`StateFeatures::vector`] starts every action's row from, and passing the
/// same buffer to [`StateFeatures::fill_action`] (or [`fill_action_slots_with_state`]) overwrites
/// only the action slots, which is what a scoring loop over one step's legal actions needs.
pub fn fill_state_features(
    observation: &Observation,
    out: &mut [f64; FEATURE_WIDTH],
) -> StateFeatures {
    let state = compute_state_features(observation);
    *out = state.template;
    state
}

/// [`StateFeatures::fill_action`] for a caller that also holds the action as a string.
#[inline]
pub fn fill_action_slots_with_state(
    state: &StateFeatures,
    observation: &Observation,
    action: &str,
    out: &mut [f64; FEATURE_WIDTH],
) {
    state.fill_action(observation, action, out);
}

/// The exact `ordr.linear_policy.feature_vector`, as a fixed-size array.
///
/// `FEATURE_WIDTH` is part of the return type, so every call site is checked by the compiler: a
/// schema edit that changes the width cannot compile, not merely fail a test.
#[inline]
pub fn feature_vector(observation: &Observation, action: &ActionId) -> [f64; FEATURE_WIDTH] {
    feature_vector_str(observation, action.as_str())
}

/// [`feature_vector`] for the learner's internal string callers.
///
/// One vector in isolation still needs the state block, so this is the single-shot form. A loop over
/// a step's legal actions should use [`compute_state_features`] plus
/// [`feature_vector_with_state`].
#[inline]
pub fn feature_vector_str(observation: &Observation, action: &str) -> [f64; FEATURE_WIDTH] {
    compute_state_features(observation).vector(observation, action)
}

fn feature_values(observation: &Observation, action: &str) -> Vec<f64> {
    feature_vector_str(observation, action).to_vec()
}

/// `resource` of one [`INTERACTION_TERMS`] row, before its scale and the action's hit factor.
fn interaction_amount(resource: &str, observation: &Observation) -> f64 {
    match resource {
        "held_wisps" => observation.held_wisps,
        "story_stage" => observation.story_stage,
        "select_wisps" => observation.select_wisps,
        "gold" => observation.gold / 100.0,
        "wood" => observation.wood,
        "line_count" => observation.line_count,
        "army_size" => observation.army_size,
        "wildcard_charges" => observation.wildcard_charges,
        "rare_left" => observation.rare_left,
        "boss" => {
            if observation.boss {
                1.0
            } else {
                0.0
            }
        }
        "high_made" => observation.high_made,
        "fusions_total" => observation.fusions_total,
        "kompu" => observation.kompu,
        "high_stock" => observation.high_stock,
        "trait_points" => observation.trait_points,
        other => unreachable!("unknown interaction resource {other}"),
    }
}

/// 1.0 when `action` is the row's action (or starts with its `*` prefix), else 0.0.
#[inline]
fn interaction_hit(token: &str, action: &str) -> f64 {
    if action == token
        || token
            .strip_suffix('*')
            .is_some_and(|prefix| action.starts_with(prefix))
    {
        1.0
    } else {
        0.0
    }
}

/// Total unit-material deficit across all required ingredients of a recipe.
#[inline]
fn recipe_deficit(meta: &RecipeMeta, counts: &BTreeMap<String, u32>) -> u32 {
    meta.needs
        .iter()
        .map(|(raw, need)| need.saturating_sub(counts.get(raw).copied().unwrap_or(0)))
        .sum()
}

/// Fraction of a recipe's unit materials already held, in `[0.0, 1.0]`.
#[inline]
fn recipe_completion_ratio(meta: &RecipeMeta, deficit: u32) -> f64 {
    ((meta.need_sum - f64::from(deficit)) / meta.need_sum.max(1.0)).clamp(0.0, 1.0)
}

/// Required `story_rv` (`observation.story_stage`) to survive the round-35 story deadline
/// (`o0o` :62255 `rv<=9`, :62267 `rv<=11`, :62279 `rv<=12`, :62291 `rv<=13`).
#[inline]
fn story_r35_required(difficulty: Difficulty) -> Option<f64> {
    match difficulty {
        Difficulty::Easy | Difficulty::Normal => None,
        Difficulty::Hard => Some(10.0),
        Difficulty::Hell => Some(12.0),
        Difficulty::God => Some(13.0),
        Difficulty::Nightmare => Some(14.0),
    }
}

/// One pass over the frozen layout.
///
/// `ACTION_PASS = false` writes the observation-only slots and leaves every action slot at zero;
/// `ACTION_PASS = true` writes ONLY the action slots into a template that already holds the state
/// values. The two passes walk one layout, so a slot cannot move between them; the const parameter
/// also makes the unused half of every `state!`/`act!` dead code, so the expensive state work
/// (`army_counts` consumers, the damage sums, the label `format!`s) is never evaluated twice.
fn fill<const ACTION_PASS: bool>(
    observation: &Observation,
    counts: &BTreeMap<String, u32>,
    interactions: &[f64; INTERACTION_TERMS.len()],
    tree: &TreeState,
    synergy: &ArmySynergy,
    action: &str,
    out: &mut [f64; FEATURE_WIDTH],
) -> usize {
    let tables = tables();
    // Nothing below reads `action` unless it is writing an action slot; the state pass sees "".
    let action = if ACTION_PASS { action } else { "" };
    let mut at = 0usize;
    macro_rules! state {
        ($value:expr) => {{
            if !ACTION_PASS {
                out[at] = $value;
            }
            at += 1;
        }};
    }
    macro_rules! act {
        ($value:expr) => {{
            if ACTION_PASS {
                out[at] = $value;
            }
            at += 1;
        }};
    }

    // 10 state scalars.
    for (name, scale) in STATE_SCALARS {
        state!({
            let raw = match name {
                "round" => observation.round,
                "gold" => observation.gold,
                "wood" => observation.wood,
                "deaths" => observation.deaths,
                "army_size" => observation.army_size,
                "stock_supply" => observation.stock_supply,
                "select_wisps" => observation.select_wisps,
                "wood_stock" => observation.wood_stock,
                "rare_left" => observation.rare_left,
                "high_made" => observation.high_made,
                "kompu" => observation.kompu,
                "high_stock" => observation.high_stock,
                "high_won" => observation.high_won,
                "fusions_total" => observation.fusions_total,
                "boss" => {
                    if observation.boss {
                        1.0
                    } else {
                        0.0
                    }
                }
                "line_count" => observation.line_count,
                other => unreachable!("unknown state scalar {other}"),
            };
            raw / scale
        });
    }

    // STATE_RAW: seven slots, four of them deprecated v20 (always 0).
    let cap = cap_for(observation);
    state!(0.0); // deprecated v20: line_pressure
    state!({
        let line = observation.line_count;
        if cap > 0.0 {
            (line / cap).min(1.0)
        } else {
            0.0
        }
    });
    state!(0.0); // deprecated v20: line_near_cap
    state!(0.0); // deprecated v20: round_phase_late
    state!(0.0); // deprecated v20: round_phase_end
    state!(((20.0 - observation.deaths) / 20.0).max(0.0));
    state!(0.0); // deprecated v20: army_deficit
                 // `graduated` is a gate, not a reward: it opens `buy_wood`/`buy_rare` and closes `buy_h0az`, so a
                 // shared scalar here teaches the policy to avoid the flag while the real decision belongs to the
                 // per-action masks. Emitting 0 keeps the slot (checkpoint layout) and removes the incentive.
    state!(0.0);
    state!(if observation.have_r00h { 1.0 } else { 0.0 });
    state!(clamp_top(observation.fusions_total / 100.0, 1.0));
    state!(clamp_top(observation.high_made / 5.0, 1.0));
    for uid in &tables.upgrade_keys {
        state!(upgrade_level(observation, uid) / 20.0);
    }

    let kind = if action.starts_with("fuse:") {
        "fuse"
    } else if action.starts_with("research:") {
        "research"
    } else {
        action
    };
    for name in &tables.action_kinds {
        act!(if name.as_str() == kind { 1.0 } else { 0.0 });
    }

    let hidden_target = if ACTION_PASS {
        action.strip_prefix("hidden:")
    } else {
        None
    };
    if let Some(target) = hidden_target {
        for name in &tables.hidden_catalog {
            act!(if name == target { 1.0 } else { 0.0 });
        }
    } else {
        if ACTION_PASS {
            out[at..at + tables.hidden_catalog.len()].fill(0.0);
        }
        at += tables.hidden_catalog.len();
    }
    let research_target = if ACTION_PASS {
        action.strip_prefix("research:")
    } else {
        None
    };
    if let Some(target) = research_target {
        for uid in &tables.research_catalog {
            act!(if uid == target { 1.0 } else { 0.0 });
        }
    } else {
        if ACTION_PASS {
            out[at..at + tables.research_catalog.len()].fill(0.0);
        }
        at += tables.research_catalog.len();
    }

    // Everything the fuse block needs, resolved once for this action: the state pass sees no action
    // and therefore the empty recipe, which is exactly what the original code did with "".
    let empty_needs = BTreeMap::new();
    let empty_outputs: Vec<(String, i64)> = Vec::new();
    let (needs, outputs) = if ACTION_PASS {
        match action.strip_prefix("fuse:") {
            Some(ability) => match tables.recipes.get(ability) {
                Some(recipe) => (&recipe.needs, recipe.outputs.as_slice()),
                None => (&empty_needs, empty_outputs.as_slice()),
            },
            None => (&empty_needs, empty_outputs.as_slice()),
        }
    } else {
        (&empty_needs, empty_outputs.as_slice())
    };
    let (gold_cost, wood_cost) = if ACTION_PASS {
        action_cost(action, observation)
    } else {
        (0.0, 0.0)
    };
    act!(gold_cost / 1000.0);
    act!(wood_cost / 20.0);
    for raw in &tables.unit_catalog {
        state!(f64::from(counts.get(raw).copied().unwrap_or(0)) / 10.0);
    }

    // `Iterator::sum::<f64>()` folds from `-0.0`, not `0.0`, so an empty `needs` would make this
    // slot `-0.0` and shift the sign of `net_units`. The explicit `0.0` keeps the slot bit-identical
    // to the pre-refactor vector (`0.0`, not `-0.0`).
    let need_sum: f64 = if needs.is_empty() {
        0.0
    } else {
        needs.values().map(|count| *count as f64).sum()
    };
    let have_sum: f64 = needs
        .keys()
        .map(|raw| f64::from(counts.get(raw).copied().unwrap_or(0)))
        .sum();
    let deficit: f64 = needs
        .iter()
        .map(|(raw, need)| (need - i64::from(counts.get(raw).copied().unwrap_or(0))).max(0) as f64)
        .sum();
    let (min_ratio, ready) = if needs.is_empty() {
        (0.0, 0.0)
    } else {
        let mut minimum = f64::INFINITY;
        for (raw, need) in needs {
            if *need != 0 {
                let ratio = f64::from(counts.get(raw).copied().unwrap_or(0)) / (*need as f64);
                minimum = minimum.min(ratio);
            }
        }
        let minimum = if minimum.is_finite() { minimum } else { 0.0 };
        (minimum, if deficit <= 0.0 { 1.0 } else { 0.0 })
    };
    let out_sum: f64 = outputs.iter().map(|(_, count)| *count as f64).sum();
    let net_units = out_sum - need_sum;
    act!(need_sum / 10.0);
    act!(have_sum / 10.0);
    act!(deficit / 10.0);
    act!(min_ratio);
    act!(ready);
    act!(out_sum / 10.0);
    act!(net_units / 5.0);
    act!(if net_units > 0.0 { 1.0 } else { 0.0 });
    act!(0.0); // deprecated v19: action:out_strength_log
    act!(0.0); // deprecated v20: action:fuse_quota_hit
    if needs.is_empty() {
        if ACTION_PASS {
            out[at..at + 2 * tables.unit_catalog.len()].fill(0.0);
        }
        at += 2 * tables.unit_catalog.len();
    } else {
        for raw in &tables.unit_catalog {
            act!(needs.get(raw).copied().unwrap_or(0) as f64 / 10.0);
        }
        for raw in &tables.unit_catalog {
            act!(if needs.contains_key(raw) {
                f64::from(counts.get(raw).copied().unwrap_or(0)) / 10.0
            } else {
                0.0
            });
        }
    }
    for _ in 0..4 {
        act!(0.0); // deprecated v19
    }
    for name in EXTRA_ACTIONS {
        act!(if action == name { 1.0 } else { 0.0 });
    }

    state!(if observation.phase_combat { 1.0 } else { 0.0 });
    state!(if observation.phase_combat && observation.combat_length > 0.0 {
        observation.combat_time / observation.combat_length
    } else {
        0.0
    });

    // Trait features (v4/v5): action kind, points, which trait, target's observed state only.
    let points = clamp_top(observation.trait_points / 4.0, 2.0);
    let trait_split = if ACTION_PASS {
        action
            .strip_prefix("trait:")
            .and_then(|rest| rest.split_once('@'))
    } else {
        None
    };
    if let Some((spell, uid)) = trait_split {
        act!(1.0);
        act!(0.0);
        act!(0.0);
        state!(points);
        for name in &tables.trait_spells {
            act!(if name.as_str() == spell { 1.0 } else { 0.0 });
        }
        let supported = tables.supported_traits.get(spell);
        let (same, level) = match (observation.unit(uid), supported) {
            (Some(unit), Some(ability)) => {
                let same = observation
                    .units
                    .iter()
                    .filter(|candidate| candidate.raw == unit.raw)
                    .count();
                let level = unit.ability_levels.get(ability).copied().unwrap_or(1);
                (clamp_top(same as f64 / 10.0, 2.0), f64::from(level) / 2.0)
            }
            _ => (0.0, 0.0),
        };
        act!(same);
        act!(level);
    } else {
        act!(0.0);
        act!(0.0);
        act!(0.0);
        state!(points);
        // The same 3 trait-spell slots and 2 target slots as the `Some` arm, all zero: the arms
        // must consume the same width or every later slot shifts.
        for _ in 0..5 {
            act!(0.0);
        }
    }

    for name in NAVI_ACTIONS {
        act!(if action == name { 1.0 } else { 0.0 });
    }
    state!(clamp_top(observation.held_wisps / 20.0, 2.0));
    state!(if observation.navigation == "특성공학" {
        1.0
    } else {
        0.0
    });

    let pick = if ACTION_PASS {
        action.strip_prefix("select_wisp:")
    } else {
        None
    };
    act!(if pick.is_some() { 1.0 } else { 0.0 });
    for raw in &tables.select_raws {
        act!(if pick == Some(raw.as_str()) { 1.0 } else { 0.0 });
    }

    act!(if action == "navi:UPo:2" { 1.0 } else { 0.0 });
    let wild = ACTION_PASS
        && (action.starts_with("wildcard:") || action.starts_with("wildcard_board:"));
    act!(if wild { 1.0 } else { 0.0 });
    state!(clamp_top(observation.wildcard_charges / 3.0, 2.0));
    act!({
        let mut same = 0.0;
        if let Some(uid) = action.strip_prefix("wildcard:") {
            if let Some(target) = observation.unit(uid) {
                let count = observation
                    .units
                    .iter()
                    .filter(|candidate| candidate.raw == target.raw)
                    .count();
                same = clamp_top(count as f64 / 10.0, 2.0);
            }
        }
        same
    });

    act!(if action == "navi:PPo:1" { 1.0 } else { 0.0 });
    act!(if action == "navi:PPo:2" { 1.0 } else { 0.0 });
    let ppo = matches!(action, "navi:PPo:1" | "navi:PPo:2");
    act!(if ppo {
        clamp_top(observation.rare_reroll_charges / 5.0, 2.0)
    } else {
        0.0
    });
    act!(if action == "gamble_h06D" && observation.pv == 1 {
        1.0
    } else {
        0.0
    });
    act!(if action == "gamble_h06D" && observation.pv == 2 {
        1.0
    } else {
        0.0
    });

    let reroll = if ACTION_PASS {
        action.strip_prefix("reroll:")
    } else {
        None
    };
    act!(if reroll.is_some() { 1.0 } else { 0.0 });
    act!({
        let mut inside = 0.0;
        if let Some(uid) = reroll {
            if let Some(target) = observation.unit(uid) {
                inside = if tables.oo.contains(&target.raw) {
                    1.0
                } else {
                    0.0
                };
            }
        }
        inside
    });
    act!(if reroll.is_some() {
        clamp_top(observation.rare_reroll_charges / 5.0, 2.0)
    } else {
        0.0
    });
    act!(if reroll.is_some() && observation.pv == 2 {
        1.0
    } else {
        0.0
    });
    act!({
        let mut same = 0.0;
        if let Some(uid) = reroll {
            if let Some(target) = observation.unit(uid) {
                let count = observation
                    .units
                    .iter()
                    .filter(|candidate| candidate.raw == target.raw)
                    .count();
                same = clamp_top(count as f64 / 10.0, 2.0);
            }
        }
        same
    });

    let move_parsed: Option<(bool, &str, Option<&str>)> = if ACTION_PASS {
        if let Some(rest) = action.strip_prefix("move:") {
            rest.split_once(':')
                .filter(|(_, tail)| !tail.contains(':'))
                .map(|(uid, target)| (false, uid, Some(target)))
        } else {
            action
                .strip_prefix("stop:")
                .filter(|uid| !uid.contains(':'))
                .map(|uid| (true, uid, None))
        }
    } else {
        None
    };
    for target in MOVE_TARGETS {
        act!(if move_parsed.is_some_and(|(is_stop, _, t)| !is_stop && t == Some(target)) {
            1.0
        } else {
            0.0
        });
    }
    act!(if move_parsed.is_some_and(|(is_stop, _, _)| is_stop) {
        1.0
    } else {
        0.0
    });
    let (speed, story, order_move) = match move_parsed {
        Some((_, uid, _)) => match observation.unit(uid) {
            Some(unit) => (
                clamp_top(unit.speed / 522.0, 2.0),
                if unit.in_story { 1.0 } else { 0.0 },
                if unit.order_move { 1.0 } else { 0.0 },
            ),
            None => (0.0, 0.0, 0.0),
        },
        None => (0.0, 0.0, 0.0),
    };
    act!(speed);
    act!(story);
    act!(order_move);

    act!(if action == "navi:UPo:1" { 1.0 } else { 0.0 });
    state!(clamp_top(observation.fusion_counters_total / 10.0, 2.0));
    state!(if observation.navigation == "일석이조" {
        1.0
    } else {
        0.0
    });

    act!(if action == "navi:PPo:3" { 1.0 } else { 0.0 });
    let exchange_spell = if ACTION_PASS {
        action.strip_prefix("exchange:")
    } else {
        None
    };
    if let Some(target) = exchange_spell {
        for spell in &tables.exchange_spells {
            act!(if spell == target { 1.0 } else { 0.0 });
        }
    } else {
        if ACTION_PASS {
            out[at..at + tables.exchange_spells.len()].fill(0.0);
        }
        at += tables.exchange_spells.len();
    }
    state!(clamp_top(observation.kompu / 20.0, 2.0));
    state!(if observation.navigation == "환전소" {
        1.0
    } else {
        0.0
    });

    for key in ["navi:gPo:1", "navi:gPo:2", "navi:gPo:3"] {
        act!(if action == key { 1.0 } else { 0.0 });
    }
    state!(clamp_top(observation.top_tier / 2.0, 2.0));
    state!(observation.vv / 3.0);

    for key in ["navi:CPo:1", "navi:CPo:2", "navi:CPo:3"] {
        act!(if action == key { 1.0 } else { 0.0 });
    }
    state!(clamp_top(observation.unique_dig_stack / 10.0, 2.0));
    state!(if matches!(
        observation.navigation.as_str(),
        "최대출력" | "연금술" | "역발상"
    ) {
        1.0
    } else {
        0.0
    });

    let recycle = if ACTION_PASS {
        action.strip_prefix("recycle:")
    } else {
        None
    };
    act!(if recycle.is_some() { 1.0 } else { 0.0 });
    act!(if recycle.is_some() {
        (observation.recycle_count as i64).rem_euclid(3) as f64 / 2.0
    } else {
        0.0
    });
    act!({
        let mut same = 0.0;
        if let Some(uid) = recycle {
            if let Some(target) = observation.unit(uid) {
                let count = observation
                    .units
                    .iter()
                    .filter(|candidate| candidate.raw == target.raw)
                    .count();
                same = clamp_top(count as f64 / 10.0, 2.0);
            }
        }
        same
    });

    let quest_swap = if ACTION_PASS {
        action.strip_prefix("quest_swap:")
    } else {
        None
    };
    act!(if quest_swap.is_some() { 1.0 } else { 0.0 });
    state!(if observation.quest_swap_used { 1.0 } else { 0.0 });
    state!(observation
        .quest_slots
        .iter()
        .filter(|slot| slot.done)
        .count() as f64
        / 3.0);
    act!(if quest_swap.is_some() {
        ((10.0 - observation.round) / 10.0).max(0.0)
    } else {
        0.0
    });
    let slot = if ACTION_PASS {
        quest_swap.and_then(|text| text.parse::<u8>().ok())
    } else {
        None
    };
    let shown = slot.and_then(|slot| {
        observation
            .quest_slots
            .iter()
            .find(|candidate| candidate.slot == slot)
    });
    act!(slot.map_or(0.0, |slot| f64::from(slot) / 2.0));
    act!(shown.map_or(0.0, |shown| {
        let digits = shown.code.chars().skip(1).collect::<String>();
        digits.parse::<f64>().unwrap_or(0.0) / 17.0
    }));

    let (output_low, output_high) = if ACTION_PASS && !outputs.is_empty() {
        damage_sum(
            outputs.iter().map(|(raw, count)| (raw, *count as f64)),
            observation,
        )
    } else {
        (0.0, 0.0)
    };
    act!(output_low);
    act!(output_high);
    let (army_low, army_high) = if ACTION_PASS {
        (0.0, 0.0)
    } else {
        damage_sum(
            counts.iter().map(|(raw, count)| (raw, f64::from(*count))),
            observation,
        )
    };
    state!(army_low);
    state!(army_high);

    state!(cap / 200.0);
    state!(observation.fuses_this_round / 10.0);

    for name in HELD_ITEM_ACTIONS {
        act!(if action == name { 1.0 } else { 0.0 });
    }
    state!(clamp_top(observation.held_e017 / 10.0, 2.0));
    state!(clamp_top(observation.held_e019 / 10.0, 2.0));
    state!(clamp_top(observation.held_e016 / 10.0, 2.0));
    state!(observation.story_stage / 14.0);
    state!(observation.story_hp_frac);

    act!(if action == CLOCK_ACTION { 1.0 } else { 0.0 });
    state!(clamp_top(observation.pending_casts / 5.0, 2.0));
    state!(clamp_top(observation.on_cooldown / 10.0, 2.0));
    act!({
        let target = action
            .split_once('@')
            .map(|(_, rest)| rest)
            .unwrap_or_else(|| action.rsplit(':').next().unwrap_or(""));
        let target_uid = target.parse::<u32>().ok();
        if target_uid.is_some_and(|uid| observation.casting_uids.contains(&uid)) {
            1.0
        } else {
            0.0
        }
    });
    for name in E01A_ACTIONS {
        act!(if action == name { 1.0 } else { 0.0 });
    }
    state!(clamp_top(observation.held_e01a / 10.0, 2.0));

    for flag in ITEM_FLAG_IDS {
        state!(if observation.item_flags.iter().any(|item| item == flag) {
            1.0
        } else {
            0.0
        });
    }
    state!(clamp_top(observation.nv / 2.0, 2.0));
    let trait_spell = if ACTION_PASS {
        action
            .strip_prefix("trait:")
            .and_then(|rest| rest.split_once('@'))
            .map(|(spell, _)| spell)
    } else {
        None
    };
    for name in &tables.nv_trait_actions {
        act!(if trait_spell == Some(name.as_str()) {
            1.0
        } else {
            0.0
        });
    }

    act!(if action == "navi:random" { 1.0 } else { 0.0 });
    for key in ["exchange:A0BV", "exchange:A0MA"] {
        act!(if action == key { 1.0 } else { 0.0 });
    }
    act!(if action.starts_with("warehouse:store:") {
        1.0
    } else {
        0.0
    });
    act!(if action.starts_with("warehouse:take:") {
        1.0
    } else {
        0.0
    });
    act!(if action == "warehouse:ao_toggle" {
        1.0
    } else {
        0.0
    });
    state!(if observation.ao { 1.0 } else { 0.0 });
    act!(if action.starts_with("berry_shop:skin:") {
        1.0
    } else {
        0.0
    });
    state!(clamp_top(observation.berries / 150.0, 1.0));
    act!(if action.starts_with("hidden:") { 1.0 } else { 0.0 });

    // Interaction block: state x action. The oracle's 1,016 slots put every observation scalar in
    // every action's vector, so softmax cancels it and no action can condition on state. These slots
    // multiply a scarce resource by the action that spends it; the resource half was measured once
    // in the state pass.
    for (index, (_resource, _scale, token)) in INTERACTION_TERMS.iter().enumerate() {
        act!(interactions[index] * interaction_hit(token, action));
    }
    let fuse_output = if ACTION_PASS {
        action
            .strip_prefix("fuse:")
            .and_then(|ability| tables.recipes.get(ability))
            .and_then(|recipe| recipe.outputs.first())
            .map(|(raw, _)| raw.as_str())
    } else {
        None
    };
    let output_strength = fuse_output
        .and_then(|raw| tables.unit_stats.get(raw))
        .map(|stats| stats[0])
        .unwrap_or(0.0);
    act!((output_strength / 625_000.0).min(1.0));
    act!(if output_strength >= 25_000.0 { 1.0 } else { 0.0 });
    act!((output_strength / 1_000.0).max(0.0).log10().max(0.0) / 3.0);
    act!(min_ratio.clamp(0.0, 1.0));
    act!(net_units.signum());
    let output_potential = fuse_output.map(unit_potential).unwrap_or(0.0);
    act!((output_potential / 625_000.0).min(1.0));

    // `select_wisp:held_frac`: how much of THIS raw the army already holds, so the choice can
    // depend on the current composition instead of on one fixed preference.
    //
    // The nine `select_wisp:raw:*` slots alone are pure action identifiers: 1.0 for their own row
    // and 0.0 for every other row, identical at every state. A softmax over them can therefore
    // only learn one constant ordering, and a measured normal run did exactly that - it issued
    // `select_wisp:h006` 227 times and no other raw once. That is enough to pick a favourite and
    // useless for building a recipe, which needs a different common at different times.
    //
    // `army_counts` is the material the player holds right now, and the map's even-round
    // `wisp_pick` (`episode.rs:4210-4239`) only tops up the SHARED DRAW counts, not the army, so a
    // unit spent by a fusion is never replaced by the balancing draw. Holding the wanted common is
    // therefore the scarce thing, and this slot is the only feature that reports it per action.
    act!({
        let held_for_action = action
            .strip_prefix("select_wisp:")
            .map(|raw| f64::from(counts.get(raw).copied().unwrap_or(0)))
            .unwrap_or(0.0);
        clamp_top(held_for_action / 1.0, 2.0)
    });
    // `fuse_output:gold_affordable`: the fusion's own gold price measured against the gold on hand.
    //
    // Every other fusion slot reports the MATERIAL side - `min_ratio`, `ready`, `deficit` all read
    // `army_counts` - so "materials complete, cannot pay" and "can fuse this instant" produced the
    // same vector. That is exactly the normal-difficulty wall: the r50 boss takes 99.9% of its
    // damage from `boss_proc_damage` (`episode.rs:1646`, `h0CK`'s `LIFE * 0.025`), `h0CK` is carried
    // by 16/18 wins and 0/82 losses, and the `A0K6` recipe that makes it costs 5000 gold while a
    // winning run ends on 4921..5515 and a losing one on 200..1356. `action_cost` already resolves
    // that 5000 for `fuse:<ability>`; no feature ever multiplied it by the balance.
    //
    // `clamp_top(x, 1.0)` saturates at affordable, matching `the_ascend_interaction_is_affordable_at_four`'s
    // step reading: the useful distinction is binary (can pay now / cannot), and above 1.0 the
    // surplus is already captured by the plain `gold` state scalar.
    act!({
        let fuse_gold_cost = action
            .strip_prefix("fuse:")
            .map(|_| action_cost(action, observation).0)
            .unwrap_or(0.0)
            .max(0.0);
        if fuse_gold_cost <= 0.0 {
            0.0
        } else {
            (observation.gold / fuse_gold_cost).clamp(0.0, 1.0)
        }
    });

    // `research:army_affected_count` and `research:army_dmg_gain_log`: map-visible army impact of
    // researching one more level of `research:<uid>`, derived solely from `observation.army`,
    // `observation.upgrades`, and the static `war3map.w3q` unit-card bonus table (`upgrade_bonus`).
    let (research_affected, research_gain_log) = if ACTION_PASS {
        if let Some(uid) = action.strip_prefix("research:") {
            let current_level = observation.upgrades.get(uid).copied().unwrap_or(0);
            let mut affected_units = 0u64;
            let mut total_gain = 0.0f64;
            if let Some(targets) = tables.research_targets.get(uid) {
                for (raw, base, per_level) in targets {
                    let c = counts.get(raw).copied().unwrap_or(0);
                    if c > 0 {
                        affected_units += u64::from(c);
                        let delta = if current_level == 0 {
                            *base
                        } else {
                            *per_level
                        };
                        total_gain += f64::from(c) * delta;
                    }
                }
            }
            let affected = clamp_top(affected_units as f64 / 10.0, 2.0);
            let gain_log = if total_gain > 0.0 {
                (1.0 + total_gain).log10() / 5.0
            } else {
                0.0
            };
            (affected, gain_log)
        } else {
            (0.0, 0.0)
        }
    } else {
        (0.0, 0.0)
    };
    act!(research_affected);
    act!(research_gain_log);

    // Combination-tree (조합표) action features (slots 1045..1048): derived strictly from the
    // player's visible army (`observation.army` -> `counts`) and the static in-game combination
    // table (`tables.recipes` & `tables.unit_stats`).
    let (wisp_completes_recipe, wisp_high_recipe_gain) = if ACTION_PASS {
        if let Some(raw) = action.strip_prefix("select_wisp:") {
            let have_raw = counts.get(raw).copied().unwrap_or(0);
            let mut completes = 0usize;
            let mut max_gain = 0.0f64;
            if let Some(indices) = tables.recipes_by_need.get(raw) {
                for &idx in indices {
                    let meta = &tables.recipe_metas[idx];
                    let need_for_raw = meta.need_for(raw);
                    if have_raw < need_for_raw {
                        let deficit = recipe_deficit(meta, counts);
                        if deficit == 1 {
                            completes += 1;
                        }
                        if meta.output_potential >= 25_000.0 {
                            let new_ratio =
                                recipe_completion_ratio(meta, deficit.saturating_sub(1));
                            let gain =
                                new_ratio * (meta.output_potential / 625_000.0).clamp(0.0, 1.0);
                            if gain > max_gain {
                                max_gain = gain;
                            }
                        }
                    }
                }
            }
            (
                clamp_top(completes as f64 / 5.0, 2.0),
                max_gain.clamp(0.0, 2.0),
            )
        } else {
            (0.0, 0.0)
        }
    } else {
        (0.0, 0.0)
    };
    act!(wisp_completes_recipe);
    act!(wisp_high_recipe_gain);

    let fuse_feeds_high = if ACTION_PASS {
        if let Some(out_raw) = fuse_output {
            let have_out = counts.get(out_raw).copied().unwrap_or(0);
            let mut best = 0.0f64;
            if let Some(indices) = tables.recipes_by_need.get(out_raw) {
                for &idx in indices {
                    let meta = &tables.recipe_metas[idx];
                    let need_for_out = meta.need_for(out_raw);
                    if have_out < need_for_out
                        && (meta.output_strength >= 25_000.0 || meta.output_potential >= 70_000.0)
                    {
                        let deficit = recipe_deficit(meta, counts);
                        let new_ratio = recipe_completion_ratio(meta, deficit.saturating_sub(1));
                        if new_ratio > best {
                            best = new_ratio;
                        }
                    }
                }
            }
            best
        } else {
            0.0
        }
    } else {
        0.0
    };
    act!(fuse_feeds_high);

    let fuse_breaks_near_high = if ACTION_PASS {
        if let Some(ability) = action.strip_prefix("fuse:") {
            let mut breaks = false;
            'check_break: for (need_raw, need_qty) in needs {
                if *need_qty <= 0 {
                    continue;
                }
                let remaining = counts
                    .get(need_raw)
                    .copied()
                    .unwrap_or(0)
                    .saturating_sub(*need_qty as u32);
                if let Some(other_indices) = tables.recipes_by_need.get(need_raw) {
                    for &idx in other_indices {
                        let other = &tables.recipe_metas[idx];
                        if other.ability == ability || other.output_strength <= output_strength {
                            continue;
                        }
                        let other_need_for_raw = other.need_for(need_raw);
                        if remaining < other_need_for_raw
                            && recipe_completion_ratio(other, recipe_deficit(other, counts)) >= 0.5
                        {
                            breaks = true;
                            break 'check_break;
                        }
                    }
                }
            }
            if breaks { 1.0 } else { 0.0 }
        } else {
            0.0
        }
    } else {
        0.0
    };
    act!(fuse_breaks_near_high);

    // 1049..1061: explicit action-kind discriminators for previously all-zero action families.
    act!(if action == "open_chest" { 1.0 } else { 0.0 });
    act!(if action.starts_with("mission:") {
        1.0
    } else {
        0.0
    });
    act!(if action.starts_with("kc_cast:") {
        1.0
    } else {
        0.0
    });
    act!(if action.starts_with("alchemy:") {
        1.0
    } else {
        0.0
    });
    act!(if action == "open_e015" { 1.0 } else { 0.0 });
    act!(if action == "fortune" { 1.0 } else { 0.0 });
    act!(if action.starts_with("isekai_reroll:") {
        1.0
    } else {
        0.0
    });
    act!(if action == "buy_h0aw" { 1.0 } else { 0.0 });
    act!(if action == "unique_dig" { 1.0 } else { 0.0 });
    act!(if action.starts_with("open_bundle:") {
        1.0
    } else {
        0.0
    });
    act!(if action == "parse_glyph" { 1.0 } else { 0.0 });
    act!(if action.starts_with("trait:") {
        1.0
    } else {
        0.0
    });

    // 1061..1063: combat-role visibility on fusion outputs (%HP boss-proc & AHad armor shred).
    act!(if !outputs.is_empty()
        && outputs
            .iter()
            .any(|(raw, _)| tables.boss_pct_units.contains(raw))
    {
        1.0
    } else {
        0.0
    });
    act!({
        if outputs.is_empty() {
            0.0
        } else {
            let mut seen: Vec<(&str, f64)> = Vec::new();
            for (raw, _) in outputs {
                if let Some(auras) = tables.armor_shred_auras.get(raw) {
                    for (ability, shred) in auras {
                        if let Some(slot) = seen.iter_mut().find(|(id, _)| *id == ability.as_str())
                        {
                            slot.1 = slot.1.max(*shred);
                        } else {
                            seen.push((ability.as_str(), *shred));
                        }
                    }
                }
            }
            let total: f64 = seen.iter().map(|(_, shred)| *shred).sum();
            (total / 60.0).clamp(0.0, 1.0)
        }
    });

    // 1063..1065: destructive-action unit value (`alchemy:<uid>` and `sell:<tier>:<uid>`).
    let destroy_unit_raw: Option<&str> = if ACTION_PASS {
        let target_uid = action.strip_prefix("alchemy:").or_else(|| {
            action.strip_prefix("sell:").and_then(|rest| {
                let mut parts = rest.split(':');
                let _tier = parts.next()?;
                let uid = parts.next()?;
                if parts.next().is_none() {
                    Some(uid)
                } else {
                    None
                }
            })
        });
        target_uid
            .and_then(|uid| observation.unit(uid))
            .map(|unit| unit.raw.as_str())
    } else {
        None
    };
    act!({
        match destroy_unit_raw {
            Some(raw) => {
                let dps = tables
                    .unit_stats
                    .get(raw)
                    .map(|stats| stats[0])
                    .or_else(|| tables.extra_unit_base_dps.get(raw).copied())
                    .unwrap_or(0.0);
                (dps / 625_000.0).clamp(0.0, 1.0)
            }
            None => 0.0,
        }
    });
    act!({
        match destroy_unit_raw {
            Some(raw) => {
                let have = counts.get(raw).copied().unwrap_or(0);
                let mut breaks_high = false;
                if have > 0 {
                    if let Some(indices) = tables.recipes_by_need.get(raw) {
                        for &idx in indices {
                            let meta = &tables.recipe_metas[idx];
                            if meta.output_potential < 25_000.0 {
                                continue;
                            }
                            let need = meta.need_for(raw);
                            if have <= need {
                                let deficit = recipe_deficit(meta, counts);
                                let ratio = recipe_completion_ratio(meta, deficit);
                                let after = recipe_completion_ratio(meta, deficit + 1);
                                if ratio >= 0.5 && after < ratio {
                                    breaks_high = true;
                                    break;
                                }
                            }
                        }
                    }
                }
                if breaks_high {
                    1.0
                } else {
                    0.0
                }
            }
            None => 0.0,
        }
    });

    // 1065..1073: map-visible combat-role, difficulty-deadline, and ticket/wisp state scalars.
    state!(clamp_top(observation.line_armor_max.max(0.0) / 400.0, 1.5));
    state!({
        let mut seen: Vec<(&str, f64)> = Vec::new();
        for raw in counts.keys() {
            if let Some(auras) = tables.armor_shred_auras.get(raw) {
                for (ability, shred) in auras {
                    if let Some(slot) = seen.iter_mut().find(|(id, _)| *id == ability.as_str()) {
                        slot.1 = slot.1.max(*shred);
                    } else {
                        seen.push((ability.as_str(), *shred));
                    }
                }
            }
        }
        let total: f64 = seen.iter().map(|(_, shred)| *shred).sum();
        clamp_top(total / 200.0, 1.5)
    });
    state!(if counts
        .keys()
        .any(|raw| tables.boss_pct_units.contains(raw))
    {
        1.0
    } else {
        0.0
    });
    state!({
        match story_r35_required(observation.difficulty) {
            Some(req) if observation.round <= 35.0 => {
                ((req - observation.story_stage).max(0.0) / 14.0).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    });
    state!({
        if story_r35_required(observation.difficulty).is_some() && observation.round <= 35.0 {
            ((35.0 - observation.round).max(0.0) / 35.0).clamp(0.0, 1.0)
        } else {
            0.0
        }
    });
    state!(observation.story_egghead_urgency.clamp(0.0, 1.0));
    state!(clamp_top(observation.h0aw_tickets / 5.0, 2.0));
    state!(clamp_top(observation.held_e015 / 3.0, 2.0));

    // 1073..1079: v5 recursive combination-tree ("조합도우미") tail features.
    // All expensive multi-hop tree matching ran once in `compute_state_features` -> `tree`;
    // each action row below performs only O(1) lookups.
    let (tree_wisp_demand, tree_fuse_advances, tree_fuse_steals, tree_fuse_steps) = if ACTION_PASS {
        let combo = &tables.combo_tree;
        let wisp_demand = action
            .strip_prefix("select_wisp:")
            .and_then(|raw| combo.unit_id_by_raw.get(raw).copied())
            .map(|uid| tree.missing_demand[uid].clamp(0.0, 1.0))
            .unwrap_or(0.0);

        let (fuse_advances, fuse_steals, fuse_steps) = if let Some(out_raw) = fuse_output {
            let out_id = combo.unit_id_by_raw.get(out_raw).copied();
            let direct_tier_w = out_id.and_then(|id| combo.unit_high_tier_weight[id]);
            let demand = out_id
                .map(|id| tree.missing_demand[id].clamp(0.0, 1.0))
                .unwrap_or(0.0);
            let advances = match direct_tier_w {
                Some(tw) => tw.max(demand).clamp(0.0, 1.0),
                None => demand,
            };
            let mut max_stolen = 0.0f64;
            for (in_raw, &need_qty) in needs {
                if need_qty <= 0 {
                    continue;
                }
                if let Some(&in_id) = combo.unit_id_by_raw.get(in_raw) {
                    let prot_needed = tree.protected_needed[in_id];
                    if prot_needed > 0 {
                        let prot_prio = tree.protected_priority[in_id];
                        if prot_prio > advances + 1e-9 {
                            let have = counts.get(in_raw).copied().unwrap_or(0);
                            let after = have.saturating_sub(need_qty as u32);
                            if after < prot_needed && prot_prio > max_stolen {
                                max_stolen = prot_prio;
                            }
                        }
                    }
                }
            }
            let steps = if direct_tier_w.is_some() {
                1.0
            } else if out_id.is_some_and(|id| tree.direct_high_step_half.contains(id)) {
                (0.5 * demand).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (advances, max_stolen.clamp(0.0, 1.0), steps)
        } else {
            (0.0, 0.0, 0.0)
        };
        (wisp_demand, fuse_advances, fuse_steals, fuse_steps)
    } else {
        (0.0, 0.0, 0.0, 0.0)
    };
    act!(tree_wisp_demand);
    act!(tree_fuse_advances);
    act!(tree_fuse_steals);
    act!(tree_fuse_steps);
    state!(tree.closest_legend_completion.clamp(0.0, 1.0));
    state!(tree.closest_mythic_completion.clamp(0.0, 1.0));

    // 1079..1114: v6 exhaustive map-native unit-card & skill specs.
    // All army-level synergy aggregation ran once in `compute_state_features` -> `synergy`;
    // each action row below performs only O(1) bitmask and hash lookups with zero heap allocation.
    let acquired_unit: Option<&str> = if ACTION_PASS {
        outputs
            .first()
            .map(|(raw, _)| raw.as_str())
            .or_else(|| action.strip_prefix("select_wisp:"))
            .or_else(|| action.strip_prefix("wildcard_board:"))
    } else {
        None
    };
    let v6_spec = if ACTION_PASS {
        acquired_unit
            .and_then(|raw| tables.unit_card_specs.get(raw).copied())
            .unwrap_or_default()
    } else {
        UnitCardSpec::default()
    };
    let (
        fuse_new_shred,
        fuse_new_as_aura,
        fuse_new_dmg_aura,
        fuse_mana_regen_aura,
        fuse_hp_regen_aura,
    ) = if ACTION_PASS && (!outputs.is_empty() || acquired_unit.is_some()) {
        let gain = |bits_map: &HashMap<String, Vec<(usize, f64)>>, owned: AuraMask| -> f64 {
            if !outputs.is_empty() {
                marginal_aura_gain(outputs, bits_map, owned)
            } else if let Some(raw) = acquired_unit {
                marginal_aura_gain_unit(raw, bits_map, owned)
            } else {
                0.0
            }
        };
        let shred = (gain(&tables.armor_shred_bits, synergy.owned_shred_abilities) / 60.0)
            .clamp(0.0, 1.0);
        let as_added = gain(&tables.as_aura_bits, synergy.owned_as_auras);
        let as_val = ((as_added / 0.60).max(v6_spec.as_buff_credit)).clamp(0.0, 1.5);
        let dmg_added = gain(&tables.dmg_aura_bits, synergy.owned_dmg_auras);
        let dmg_val = ((dmg_added / 0.60).max(v6_spec.dmg_buff_credit)).clamp(0.0, 1.5);
        let mana_added = gain(&tables.mana_regen_aura_bits, synergy.owned_mana_regen_auras);
        let mana_val = (mana_added / 5.0).clamp(0.0, 1.5);
        let hp_added = gain(&tables.hp_regen_aura_bits, synergy.owned_hp_regen_auras);
        let hp_val = (hp_added / 3.0).clamp(0.0, 1.5);
        (shred, as_val, dmg_val, mana_val, hp_val)
    } else {
        (0.0, 0.0, 0.0, 0.0, 0.0)
    };
    let is_acquired_action = ACTION_PASS && acquired_unit.is_some();
    act!(fuse_new_shred);
    act!(if is_acquired_action { v6_spec.stun_power } else { 0.0 });
    act!(if is_acquired_action { v6_spec.slow_power } else { 0.0 });
    act!(if is_acquired_action { v6_spec.aoe_line_clear } else { 0.0 });
    act!(if is_acquired_action && v6_spec.is_magic_or_univ { 1.0 } else { 0.0 });
    state!(synergy.army_stun_power);
    state!(synergy.army_slow_power);
    state!(synergy.army_aoe_dps_frac);
    state!(synergy.army_physical_dps_frac);
    act!(if is_acquired_action { v6_spec.proc_armor_shred } else { 0.0 });
    state!(synergy.army_proc_armor_shred);
    act!(fuse_new_as_aura);
    state!(synergy.army_as_aura);
    act!(fuse_new_dmg_aura);
    state!(synergy.army_dmg_aura);
    act!(if is_acquired_action { v6_spec.magic_amp } else { 0.0 });
    state!(synergy.army_magic_amp);
    act!(if is_acquired_action { v6_spec.all_dmg_amp } else { 0.0 });
    state!(synergy.army_all_dmg_amp);
    act!(if is_acquired_action { v6_spec.pct_hp_or_execute } else { 0.0 });
    act!(if is_acquired_action { v6_spec.single_hit_burst } else { 0.0 });
    state!(synergy.army_burst_power);
    act!(fuse_mana_regen_aura);
    state!(synergy.army_mana_regen);
    act!(if is_acquired_action && v6_spec.uses_mana { 1.0 } else { 0.0 });
    state!(synergy.army_mana_users_frac);
    act!(fuse_hp_regen_aura);
    state!(synergy.army_hp_regen_aura);
    act!(if is_acquired_action && v6_spec.economy_skill { 1.0 } else { 0.0 });
    act!(if is_acquired_action && v6_spec.is_air { 1.0 } else { 0.0 });
    state!(synergy.has_air_unit);
    act!(if is_acquired_action && v6_spec.is_hero_xp { 1.0 } else { 0.0 });
    act!(if is_acquired_action { v6_spec.range_norm } else { 0.0 });
    act!(if is_acquired_action { v6_spec.speed_norm } else { 0.0 });
    state!(synergy.army_min_speed);

    // 1114..1118: v7 Rule 9-4 endgame-clock & final-stretch line pressure (strictly appended after 1113).
    let (end_rounds_left, end_proximity_flag, end_line_pressure, end_final_line) = if !ACTION_PASS {
        let final_round: f64 = match observation.difficulty {
            Difficulty::Easy => 41.0,
            Difficulty::Normal => 51.0,
            _ => 66.0,
        };
        let rounds_to_end = (final_round - observation.round).max(0.0);
        let rounds_left = (rounds_to_end / 16.0).clamp(0.0, 1.0);
        let proximity = if rounds_to_end <= 6.0 { 1.0 } else { 0.0 };
        let line_frac = if cap > 0.0 {
            (observation.line_count / cap).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let line_pressure = line_frac * (1.0 - rounds_left);
        let final_line = if rounds_to_end <= 2.0 { line_frac } else { 0.0 };
        (rounds_left, proximity, line_pressure, final_line)
    } else {
        (0.0, 0.0, 0.0, 0.0)
    };
    state!(end_rounds_left);
    state!(end_proximity_flag);
    state!(end_line_pressure);
    state!(end_final_line);

    // 1118..1142: v8 Wave-4 state & action features (strictly appended after 1117).
    const LAB_RESEARCH_IDS: [&str; 4] = ["Rhra", "Rhfc", "Rhgb", "Rhpt"];
    const WAVE4_ITEM_FLAG_IDS: [&str; 18] = [
        "AI04", "AI05", "AI06", "AI07", "AI08", "AI09", "AI10", "AI11", "AI12", "AI13", "AI14",
        "AI15", "AI16", "AI17", "AI18", "AI19", "AI20", "AI21",
    ];
    state!((observation.dig_stack / 10.0).clamp(0.0, 1.0));
    state!((observation.active_items_count / 5.0).clamp(0.0, 1.0));
    state!((observation.kc_mana / 10_000.0).clamp(0.0, 1.0));
    state!((observation.hero_aj / 4.0).clamp(0.0, 2.0));
    state!(if ACTION_PASS {
        0.0
    } else {
        let done = LAB_RESEARCH_IDS
            .iter()
            .filter(|id| observation.upgrades.get(**id).copied().unwrap_or(0) > 0)
            .count();
        done as f64 / LAB_RESEARCH_IDS.len() as f64
    });
    state!(if ACTION_PASS {
        0.0
    } else {
        let held = WAVE4_ITEM_FLAG_IDS
            .iter()
            .filter(|id| observation.item_flags.iter().any(|flag| flag == *id))
            .count();
        held as f64 / WAVE4_ITEM_FLAG_IDS.len() as f64
    });
    state!(if ACTION_PASS {
        0.0
    } else {
        clamp_top(f64::from(counts.get("h06G").copied().unwrap_or(0)) / 6.0, 2.0)
    });

    act!(if action == "combine_token" { 1.0 } else { 0.0 });
    act!(if action == "lumber_gamble" { 1.0 } else { 0.0 });
    act!(if action == "convert_dig" { 1.0 } else { 0.0 });
    act!(if action == "bundle_gold" { 1.0 } else { 0.0 });
    let use_item_id = if ACTION_PASS {
        action.strip_prefix("use_item:")
    } else {
        None
    };
    act!(if use_item_id.is_some() { 1.0 } else { 0.0 });
    act!(match use_item_id {
        Some("AI11") => 0.2,
        Some("AI12") => 0.4,
        Some("AI16") => 0.6,
        Some("AI17") => 0.8,
        Some("AI21") => 1.0,
        _ => 0.0,
    });
    let lab_id = if ACTION_PASS {
        action.strip_prefix("research:")
    } else {
        None
    };
    act!(if lab_id == Some("Rhra") { 1.0 } else { 0.0 });
    act!(if lab_id == Some("Rhfc") { 1.0 } else { 0.0 });
    act!(if lab_id == Some("Rhgb") { 1.0 } else { 0.0 });
    act!(if lab_id == Some("Rhpt") { 1.0 } else { 0.0 });
    let wave4_trait = if ACTION_PASS {
        parse_trait_spell(action)
    } else {
        None
    };
    act!(if wave4_trait == Some("A14Q") { 1.0 } else { 0.0 });
    act!(if wave4_trait == Some("A14R") { 1.0 } else { 0.0 });
    act!(if wave4_trait == Some("A14U") { 1.0 } else { 0.0 });
    act!(if wave4_trait == Some("A0FO") { 1.0 } else { 0.0 });
    act!(if wave4_trait == Some("A114") { 1.0 } else { 0.0 });
    let (kc_cost_norm, kc_affordable) = if ACTION_PASS {
        if let Some((ability, cost)) = kc_cast_ability_and_cost(action) {
            let norm = (cost / 700.0).clamp(0.0, 1.0);
            let aff = if cost <= 0.0 {
                if ability == "A0UY" {
                    1.0
                } else {
                    0.0
                }
            } else {
                (observation.kc_mana / cost).clamp(0.0, 1.0)
            };
            (norm, aff)
        } else if action.starts_with("alchemy:") {
            (0.0, (observation.kc_mana / 100.0).clamp(0.0, 1.0))
        } else {
            (0.0, 0.0)
        }
    } else {
        (0.0, 0.0)
    };
    act!(kc_cost_norm);
    act!(kc_affordable);

    // The recipe-nearness signal was tried and removed. Forcing the map's own `choose_common` ranking
    // on the held policy measured 18/100 -> 8/100 over seeds 600-699 (4 gained, 14 lost, 1,121
    // overrides), so the pick is not what separates wins from losses and the slot stays out.

    at
}

// ---------------------------------------------------------------------------------------------
// Policy
// ---------------------------------------------------------------------------------------------

/// Policy parameters: one `f64` per feature slot, `weights.len() == FEATURE_WIDTH`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinearSoftmaxPolicy {
    pub schema: FeatureSchema,
    pub weights: Vec<f64>,
}

impl Default for LinearSoftmaxPolicy {
    fn default() -> Self {
        Self::new()
    }
}

impl LinearSoftmaxPolicy {
    /// Uniform-initialised (all-zero) policy over the frozen schema.
    pub fn new() -> Self {
        Self {
            schema: FeatureSchema::v28(),
            weights: vec![0.0; FEATURE_WIDTH],
        }
    }

    /// Validate a weight vector against the frozen schema.
    pub fn with_weights(weights: Vec<f64>) -> Result<Self, LearnError> {
        if weights.len() != FEATURE_WIDTH {
            return Err(LearnError::Dimension {
                weights: weights.len(),
                schema: FEATURE_WIDTH,
            });
        }
        Ok(Self {
            schema: FeatureSchema::v28(),
            weights,
        })
    }

    /// Raw score `w . phi` for one feature row.
    pub fn score(&self, features: &[f64]) -> Result<f64, LearnError> {
        if features.len() != self.schema.len() {
            return Err(LearnError::FeatureMismatch {
                features: features.len(),
                schema: self.schema.len(),
            });
        }
        if self.weights.len() != self.schema.len() {
            return Err(LearnError::ActionMismatch {
                actions: self.schema.len(),
                weights: self.weights.len(),
            });
        }
        Ok(self
            .weights
            .iter()
            .zip(features)
            .map(|(weight, value)| weight * value)
            .sum())
    }

    /// Softmax over the legal-action feature rows, with the oracle's uniform fallback.
    ///
    /// A row only has to be `AsRef<[f64]>`, so a step scored from [`StateFeatures`] can pass
    /// `&[[f64; FEATURE_WIDTH]]` (stack rows, one allocation for the whole step) instead of
    /// materialising a `Vec<f64>` per legal action. The existing `&[Vec<f64>]` call sites are
    /// unchanged.
    pub fn probabilities<T: AsRef<[f64]>>(
        &self,
        phis: &[T],
    ) -> Result<(Vec<f64>, Vec<f64>), LearnError> {
        if phis.is_empty() {
            return Err(LearnError::EmptyActions);
        }
        let scores = phis
            .iter()
            .map(|row| self.score(row.as_ref()))
            .collect::<Result<Vec<_>, _>>()?;
        let maximum = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let exps: Vec<f64> = scores.iter().map(|score| (score - maximum).exp()).collect();
        let total: f64 = exps.iter().sum();
        let probabilities = if !total.is_finite() || total <= 0.0 {
            vec![1.0 / phis.len() as f64; phis.len()]
        } else {
            exps.iter().map(|value| value / total).collect()
        };
        Ok((scores, probabilities))
    }

    /// Deterministic legal argmax; ties resolve to the first row (the oracle's `argmax` rule).
    pub fn act_argmax<T: AsRef<[f64]>>(&self, phis: &[T]) -> Result<usize, LearnError> {
        let (scores, _) = self.probabilities(phis)?;
        let mut best = 0;
        for (index, score) in scores.iter().enumerate() {
            if *score > scores[best] {
                best = index;
            }
        }
        Ok(best)
    }

    /// Sample one action from the softmax. `uniform` is a uniform draw in `[0, 1)`; the mapping is
    /// `rng.choices`' cumulative-weight bisect, so a seeded RNG replays identically.
    pub fn sample<T: AsRef<[f64]>>(
        &self,
        phis: &[T],
        uniform: f64,
    ) -> Result<(usize, f64, Vec<f64>), LearnError> {
        let (_, probabilities) = self.probabilities(phis)?;
        let total: f64 = probabilities.iter().sum();
        let target = uniform.clamp(0.0, 1.0) * total;
        let mut cumulative = 0.0;
        let mut index = probabilities.len() - 1;
        for (candidate, probability) in probabilities.iter().enumerate() {
            cumulative += probability;
            if cumulative > target {
                index = candidate;
                break;
            }
        }
        let log_prob = probabilities[index].max(1e-12).ln();
        Ok((index, log_prob, probabilities))
    }

    /// One raw gradient step: `w += lr * grad`. Non-finite results are rejected, never stored.
    pub fn apply_gradient(
        &mut self,
        gradient: &[f64],
        learning_rate: f64,
    ) -> Result<f64, LearnError> {
        if gradient.len() != self.weights.len() {
            return Err(LearnError::Dimension {
                weights: gradient.len(),
                schema: self.weights.len(),
            });
        }
        let before = self.weights.clone();
        let mut delta = 0.0;
        for (weight, grad) in self.weights.iter_mut().zip(gradient) {
            *weight += learning_rate * grad;
            delta += (learning_rate * grad) * (learning_rate * grad);
        }
        if self.weights.iter().any(|weight| !weight.is_finite()) {
            self.weights = before;
            return Err(LearnError::NonFiniteWeights);
        }
        Ok(delta.sqrt())
    }

    /// Checkpoint payload, field-for-field with `LinearSoftmaxPolicy.save`.
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            weights: self.weights.clone(),
            feature_schema: self.schema.names.clone(),
            dim: self.weights.len(),
            schema_version: SCHEMA_VERSION,
            schema_sha256: self.schema.fingerprint(),
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&self.checkpoint())
    }

    /// Load a checkpoint against the frozen schema.
    ///
    /// An older checkpoint whose schema is a strict PREFIX of the current one is padded with 0.0
    /// instead of rejected. A zero weight makes a new feature slot contribute nothing, so a padded
    /// policy scores every action exactly as it did before the slot existed - the load is lossless
    /// and no prior training run is thrown away when the schema grows. A checkpoint that is not a
    /// prefix (different names, or longer than current) is still rejected, so no silent migration
    /// can reorder existing weights.
    pub fn from_json(text: &str) -> Result<Self, LearnError> {
        let checkpoint: Checkpoint = serde_json::from_str(text)
            .map_err(|error| LearnError::BadCheckpoint(error.to_string()))?;
        let current = FeatureSchema::v28();
        if checkpoint.dim != checkpoint.weights.len() {
            return Err(LearnError::Dimension {
                weights: checkpoint.weights.len(),
                schema: checkpoint.dim,
            });
        }
        let prefix = current.names.starts_with(&checkpoint.feature_schema);
        if !prefix {
            return Err(LearnError::SchemaMismatch {
                expected: current.fingerprint(),
                found: checkpoint.schema_sha256,
            });
        }
        let mut weights = checkpoint.weights;
        if weights.len() != FEATURE_WIDTH {
            if weights.len() > FEATURE_WIDTH {
                return Err(LearnError::Dimension {
                    weights: weights.len(),
                    schema: FEATURE_WIDTH,
                });
            }
            weights.resize(FEATURE_WIDTH, 0.0);
        }
        Self::with_weights(weights)
    }
}

/// On-disk checkpoint shape (the Python oracle's `weights` JSON).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub weights: Vec<f64>,
    pub feature_schema: Vec<String>,
    pub dim: usize,
    pub schema_version: u32,
    pub schema_sha256: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Leakage check: the feature vector may read only state the player already holds.
    ///
    /// `boss_timeout` is future information in the strict sense: `Vfo` sets it at a round boundary
    /// when a boss row was still alive, so it describes a round that has already ENDED and is a
    /// terminal-ish diagnostic, not something a player sees while choosing. No slot may read it.
    ///
    /// `story_stage` and `combat_length` are deliberately NOT in this list: both are live state the
    /// player sees (`story_stage` is the stage counter `rv`, and `story_attack` is the action that
    /// advances it), so a feature may legitimately condition on them.
    #[test]
    fn no_feature_reads_the_round_boundary_diagnostic() {
        let base = rich_observation();
        let mut flagged = base.clone();
        flagged.boss_timeout = !base.boss_timeout;

        for action in [
            "advance",
            "story_attack",
            "fuse:A00D",
            "select_wisp:h006",
            "research:R015",
        ] {
            assert_eq!(
                fv(&base, action),
                fv(&flagged, action),
                "`{action}` must not read the round-boundary `boss_timeout` flag"
            );
        }
    }

    /// The observation carries no seed, so no feature can key on it.
    ///
    /// `Observation` is built from `EpisodeState`; the reward tests in `or-ordr-core` pin that the
    /// state never stores `config.seed`. This test pins the learner side of the same rule: two
    /// observations that differ only in a field the map never exposes must produce one vector.
    #[test]
    fn the_feature_vector_is_a_pure_function_of_the_observation() {
        let observation = rich_observation();
        let again = observation.clone();
        assert_eq!(
            fv(&observation, "fuse:A00D"),
            fv(&again, "fuse:A00D"),
            "the vector must not depend on call order or hidden global state"
        );
    }

    /// String-action convenience for the oracle-shaped tests below.
    fn fv(observation: &Observation, action: &str) -> Vec<f64> {
        feature_vector(observation, &ActionId::from(action)).to_vec()
    }

    fn rich_observation() -> Observation {
        Observation {
            difficulty: Difficulty::Hard,
            round: 37.0,
            gold: 4321.0,
            wood: 17.0,
            deaths: 12.0,
            army_size: 7.0,
            stock_supply: 1.0,
            select_wisps: 2.0,
            wood_stock: 1.0,
            rare_left: 2.0,
            line_count: 9.0,
            line_armor_max: 0.0,
            graduated: false,
            have_r00h: true,
            fusions_total: 31.0,
            fusion_counters: std::collections::BTreeMap::new(),
            high_made: 2.0,
            fuses_this_round: 2.0,
            ifct_lv: 0.0,
            upgrades: [("R000".to_owned(), 3), ("R002".to_owned(), 1)]
                .into_iter()
                .collect(),
            army: vec![
                "h001".to_owned(),
                "h002".to_owned(),
                "h002".to_owned(),
                "h003".to_owned(),
                "h003".to_owned(),
                "h003".to_owned(),
                "h003".to_owned(),
            ],
            phase_combat: true,
            combat_time: 3.0,
            combat_length: 32.0,
            units: vec![
                UnitObs {
                    id: 7,
                    raw: "h002".to_owned(),
                    ability_levels: [("A0RN".to_owned(), 2)].into_iter().collect(),
                    speed: 320.0,
                    in_story: true,
                    order_move: true,
                },
                UnitObs {
                    id: 9,
                    raw: "h002".to_owned(),
                    ability_levels: BTreeMap::new(),
                    speed: 270.0,
                    in_story: false,
                    order_move: false,
                },
            ],
            held_wisps: 3.0,
            boss: false,
            qt: 0.0,
            lumber_gathered: 0.0,
            high_stock: 0.0,
            high_won: 0.0,
            navigation: "최대출력".to_owned(),
            trait_points: 2.0,
            ships_sold: 0.0,
            wildcard_charges: 2.0,
            rare_reroll_charges: 4.0,
            pv: 1,
            fusion_counters_total: 8.0,
            kompu: 4.0,
            top_tier: 1.0,
            vv: 2.0,
            unique_dig_stack: 3.0,
            quest_swap_used: true,
            quest_slots: vec![
                QuestSlot {
                    slot: 0,
                    code: "Q003".to_owned(),
                    done: true,
                },
                QuestSlot {
                    slot: 1,
                    code: "Q011".to_owned(),
                    done: false,
                },
                QuestSlot {
                    slot: 2,
                    code: "Q005".to_owned(),
                    done: false,
                },
            ],
            recycle_count: 5.0,
            held_e017: 1.0,
            held_e019: 0.0,
            held_e016: 2.0,
            held_e01a: 1.0,
            story_stage: 3.0,
            story_hp_frac: 0.42,
            pending_casts: 2.0,
            on_cooldown: 4.0,
            casting_uids: vec![7, 9],
            item_flags: vec!["AI01".to_owned()],
            nv: 1.0,
            ao: true,
            berries: 55.0,
            boss_timeout: false,
            boss_hp_left: None,
            boss_max_hp: 0.0,
            boss_auto_damage: 0.0,
            boss_proc_damage: 0.0,
            h0aw_tickets: 0.0,
            held_e015: 0.0,
            story_egghead_urgency: 0.0,
            dig_stack: 0.0,
            active_items_count: 0.0,
            kc_mana: 0.0,
            hero_aj: 0.0,
        }
    }

    #[derive(Deserialize)]
    struct Golden {
        schema_sha256: String,
        width: usize,
        positions: BTreeMap<String, usize>,
        cases: Vec<GoldenCase>,
    }

    #[derive(Deserialize)]
    struct GoldenCase {
        obs: Observation,
        action: String,
        features: Vec<f64>,
    }

    /// The per-step state block must be invisible in the values: every action form, both probe
    /// observations and the rich observation, bit for bit.
    ///
    /// `feature_vector` is the compatibility surface (one vector, stateless). `StateFeatures` is
    /// what a scoring loop uses (state block once, then one action pass per legal action). If the
    /// two ever disagree, a policy would be scored on a different map than the one CEM, REINFORCE,
    /// BC or the MLP lane train against, so the equality is asserted on the values themselves.
    #[test]
    fn the_state_features_path_matches_the_stateless_path() {
        let actions = probe_actions();
        assert!(actions.len() > 100, "the probe list covers every action family");
        for observation in [
            Observation::default(),
            probe_observation(true),
            rich_observation(),
        ] {
            let state = compute_state_features(&observation);
            // The template is the state pass alone: every action slot stays at its zero.
            assert_eq!(state.template().len(), FEATURE_WIDTH);
            for action in &actions {
                let stateless = feature_vector_str(&observation, action);
                let with_state =
                    feature_vector_with_state_str(&state, &observation, action);
                assert_eq!(
                    stateless, with_state,
                    "`{action}` must not depend on how the state block was computed"
                );
                assert_eq!(
                    stateless,
                    feature_vector(&observation, &ActionId::from(action.as_str())),
                    "`{action}` through the typed entry point"
                );
            }
            // The batched form a scoring loop builds: one row per action, in order.
            let typed: Vec<ActionId> = actions.iter().map(|a| ActionId::from(a.as_str())).collect();
            let rows = state.vectors(&observation, typed.iter());
            assert_eq!(rows.len(), actions.len());
            for (row, action) in rows.iter().zip(actions.iter()) {
                assert_eq!(row.as_slice(), feature_vector_str(&observation, action).as_slice());
            }
        }
    }

    /// The in-place forms write exactly the array forms' values, including through one reused
    /// buffer across a whole step's legal actions.
    ///
    /// `fill_action` relies on one property that a reader cannot see from its signature: the action
    /// pass never writes a state slot. A scoring loop seeds a buffer from the template once and then
    /// fills every action into it, so if any action slot overlapped a state slot - or the action pass
    /// skipped a slot - the second action's row would carry the first action's value. These
    /// assertions are what keeps that true: every action form, against the returned-array path.
    #[test]
    fn the_in_place_fills_write_the_same_row_as_the_returning_forms() {
        let actions = probe_actions();
        for observation in [
            Observation::default(),
            probe_observation(true),
            rich_observation(),
        ] {
            let mut reused = [0.0f64; FEATURE_WIDTH];
            let state = fill_state_features(&observation, &mut reused);
            assert_eq!(reused, *state.template(), "the template is what is seeded");
            for action in &actions {
                let typed = ActionId::from(action.as_str());
                let returned = feature_vector_with_state(&state, &observation, &typed);
                // One buffer, never re-seeded: the action pass must overwrite its own slots only.
                fill_action_slots_with_state(&state, &observation, action, &mut reused);
                assert_eq!(reused, returned, "`{action}` through the reused buffer");
                // The self-contained form starts from whatever the caller's buffer holds.
                let mut scratch = [f64::NAN; FEATURE_WIDTH];
                fill_feature_vector_with_state(&state, &observation, &typed, &mut scratch);
                assert_eq!(scratch, returned, "`{action}` through the self-contained fill");
            }
        }
    }

    /// A state block is measured once, so the template must be a pure function of the observation.
    #[test]
    fn the_state_template_is_a_pure_function_of_the_observation() {
        let observation = rich_observation();
        let first = compute_state_features(&observation);
        let second = compute_state_features(&observation.clone());
        assert_eq!(first.template(), second.template());
        assert_eq!(first.army_counts(), second.army_counts());
        // And the state pass leaves the action slots alone: two different actions must still differ.
        assert_ne!(
            feature_vector_with_state(&first, &observation, &ActionId::from("advance")),
            feature_vector_with_state(&first, &observation, &ActionId::from("buy_supply")),
            "the action pass must write the action slots"
        );
    }

    #[test]
    fn the_feature_vector_matches_the_python_golden() {
        // 71 (observation, action) pairs produced by the oracle's `feature_vector`, spanning all
        // 55 action forms plus a minimal, a mid-game and a rich observation. This pins the value
        // layout slot by slot, including every append-only block and every deprecated zero.
        let golden: Golden =
            serde_json::from_str(include_str!("../data/feature_golden.json")).expect("golden");
        // The golden pins the oracle's 1,016-slot block. The Rust interaction block lives past it.
        assert_eq!(golden.width, 1016);
        assert_eq!(golden.schema_sha256, schema_sha256());
        for (name, position) in &golden.positions {
            assert_eq!(feature_index(name), Some(*position), "{name}");
        }
        assert!(!golden.cases.is_empty());
        for case in &golden.cases {
            let vector = fv(&case.obs, &case.action);
            assert_eq!(
                vector.len(),
                case.features.len() + INTERACTION_TERMS.len() + 107,
                "width for {}",
                case.action
            );
            for (slot, (rust, python)) in vector.iter().zip(case.features.iter()).enumerate() {
                // Deliberate bug-fix divergence from the frozen Python oracle: `isekai_gamble`
                // costs 3,500 gold and 5 lumber (`mask.rs` / `OCF`), whereas the oracle omitted it
                // from `action_cost` and emitted 0.0 in slots 95 (cost_gold) and 96 (cost_wood).
                if case.action == "isekai_gamble" && slot == 95 {
                    assert!((*rust - 3.5).abs() <= 1e-9, "isekai_gamble gold cost slot 95: {rust}");
                    continue;
                }
                if case.action == "isekai_gamble" && slot == 96 {
                    assert!((*rust - 0.25).abs() <= 1e-9, "isekai_gamble wood cost slot 96: {rust}");
                    continue;
                }
                assert!(
                    (rust - python).abs() <= 1e-9,
                    "slot {slot} for `{}`: rust {rust} python {python}",
                    case.action
                );
            }
            for (offset, (resource, _scale, token)) in INTERACTION_TERMS.iter().enumerate() {
                let slot = 1016 + offset;
                let prefix = token.strip_suffix('*');
                let applies = case.action == *token
                    || prefix.is_some_and(|prefix| case.action.starts_with(prefix));
                if !applies {
                    assert_eq!(
                        vector[slot], 0.0,
                        "{resource}:{} must stay zero",
                        case.action
                    );
                }
            }
        }
    }

    #[test]
    fn the_schema_is_the_frozen_v28_schema() {
        assert_eq!(FEATURE_WIDTH, 1016 + INTERACTION_TERMS.len() + 107);
        assert_eq!(FEATURE_WIDTH, 1142);
        assert_eq!(schema_names().len(), 1016);
        assert_eq!(FeatureSchema::v28().len(), FEATURE_WIDTH);
        assert_eq!(
            schema_sha256(),
            "128caff701ec83ab9452afd251e2ac0c861d154928e85d50756b73bec17c8f70"
        );
        assert_eq!(schema_names()[1015], "action:kind:hidden");
        assert_eq!(
            FeatureSchema::v28().names[1016],
            "interaction:held_wisps:open_wisp"
        );
    }

    #[test]
    fn the_ascend_interaction_is_affordable_at_four() {
        // `EZt` :10355 charges exactly four points, so the divisor is the cost, not a spread: the
        // term reads 1.0 at affordability and 0.0 with no points, which is the step the action needs.
        let mut none = rich_observation();
        none.trait_points = 0.0;
        let mut four = rich_observation();
        four.trait_points = 4.0;

        let slot = 1016
            + INTERACTION_TERMS
                .iter()
                .position(|(_, _, token)| *token == "ascend")
                .expect("the ascend row exists");
        assert_eq!(
            FeatureSchema::v28().names[slot],
            "interaction:trait_points:ascend",
            "the ascend row sits where the schema recorded it"
        );
        let broke = fv(&none, "ascend");
        let affordable = fv(&four, "ascend");
        assert_eq!(broke[slot], 0.0, "zero points must not afford the cast");
        assert_eq!(affordable[slot], 1.0, "four points reads exactly 1.0");
        assert_ne!(broke, affordable, "the observation must move the feature");

        // The row is gated on its own action: no other token may pick up the points.
        for action in ["advance", "noop", "fuse:A005", "trait_engineering"] {
            assert_eq!(
                fv(&four, action)[slot],
                0.0,
                "{action} must not carry the ascend interaction"
            );
        }
        // Three points is below the cost and must read strictly under 1.0, so the search still sees
        // how far it is from affording the cast.
        let mut three = rich_observation();
        three.trait_points = 3.0;
        let partial = fv(&three, "ascend")[slot];
        assert!(
            partial > 0.0 && partial < 1.0,
            "three points must read strictly between 0 and 1, got {partial}"
        );
    }

    #[test]
    fn the_held_wisp_interaction_separates_thirty_four_from_forty() {
        // Easy grants two wisps per round for 41 rounds plus story wisps, so `held_wisps` reaches
        // ~90 when the policy never opens one. The divisor was 20.0 with a hard clamp at 2.0, which
        // put 34 and 40 both at 2.0: the feature was flat across the whole band the runs live in,
        // so `open_wisp`'s logit could not grow as the stock piled up. 60.0 keeps it rising.
        let mut low = rich_observation();
        low.held_wisps = 34.0;
        let mut high = rich_observation();
        high.held_wisps = 40.0;

        let low_open = fv(&low, "open_wisp");
        let high_open = fv(&high, "open_wisp");
        let slot = 1016;
        assert_eq!(
            FeatureSchema::v28().names[slot],
            "interaction:held_wisps:open_wisp",
            "slot 1016 is the held-wisp/open_wisp interaction"
        );
        assert!(
            (low_open[slot] - 34.0 / 60.0).abs() < 1e-12,
            "34 wisps must read as 0.567, not the 2.0 clamp: {}",
            low_open[slot]
        );
        assert!(
            high_open[slot] > low_open[slot] + 0.05,
            "40 must outrank 34 by a real margin: {} vs {}",
            high_open[slot],
            low_open[slot]
        );
        // The term is gated on the action, so another action carries none of it.
        assert_eq!(fv(&high, "advance")[slot], 0.0);
    }

    #[test]
    fn the_ten_scalars_are_at_positions_zero_through_nine() {
        let observation = rich_observation();
        let vector = fv(&observation, "advance");
        let expected = [
            37.0 / 50.0,
            4321.0 / 1000.0,
            17.0 / 20.0,
            12.0 / 20.0,
            7.0 / 50.0,
            1.0 / 2.0,
            2.0 / 10.0,
            1.0 / 5.0,
            2.0 / 1.0,
            9.0 / 20.0,
        ];
        assert_eq!(&vector[..10], &expected[..]);
        for (index, (name, scale)) in STATE_SCALARS.iter().enumerate() {
            let name_index = schema_names()
                .iter()
                .position(|entry| entry == &format!("state:{name}"))
                .expect("state scalar has a schema name");
            assert_eq!(name_index, index);
            assert_eq!(
                vector[index],
                match *name {
                    "round" => observation.round,
                    "gold" => observation.gold,
                    "wood" => observation.wood,
                    "deaths" => observation.deaths,
                    "army_size" => observation.army_size,
                    "stock_supply" => observation.stock_supply,
                    "select_wisps" => observation.select_wisps,
                    "wood_stock" => observation.wood_stock,
                    "rare_left" => observation.rare_left,
                    "line_count" => observation.line_count,
                    other => panic!("unexpected scalar {other}"),
                } / scale
            );
        }
    }

    #[test]
    fn every_vector_is_exactly_the_pinned_width() {
        let observation = rich_observation();
        for action in [
            "noop",
            "advance",
            "fuse:A005",
            "research:R000",
            "hidden:door",
            "trait:A0RN@7",
            "wildcard_board:h01K",
            "wait",
            "navi:CPo:2",
        ] {
            assert_eq!(fv(&observation, action).len(), FEATURE_WIDTH);
        }
        assert_eq!(fv(&Observation::default(), "advance").len(), FEATURE_WIDTH);
    }

    #[test]
    fn the_width_is_enforced_by_the_feature_vector_type() {
        // `FEATURE_WIDTH` is part of the return type: an edit that changes the schema width
        // fails to compile at every call site instead of only failing a test.
        let vector: [f64; FEATURE_WIDTH] =
            feature_vector(&Observation::default(), &ActionId::from("advance"));
        assert_eq!(
            std::mem::size_of_val(&vector),
            FEATURE_WIDTH * std::mem::size_of::<f64>()
        );
    }

    #[test]
    fn deprecated_slots_are_zero_for_every_legal_action() {
        // V19/V20 deprecated names must keep their positions and carry 0.0.
        let observation = rich_observation();
        let deprecated = [
            "state:line_pressure",
            "state:line_near_cap",
            "state:round_phase_late",
            "state:round_phase_end",
            "state:army_deficit",
            "state:best_ready_power_log",
            "state:best_ready_gap",
            "state:power_need_ratio",
            "state:round_deadline_pressure",
            "action:out_strength_log",
            "action:fuse_quota_hit",
        ];
        for action in ["noop", "advance", "fuse:A005"] {
            let vector = fv(&observation, action);
            for name in deprecated {
                let index = feature_index(name).expect(name);
                assert_eq!(vector[index], 0.0, "{name} at {index} for {action}");
            }
        }
    }

    #[test]
    fn wildcard_board_counts_as_wild() {
        let observation = Observation::default();
        let board = fv(&observation, "wildcard_board:h01K");
        let unit = fv(&observation, "wildcard:7");
        // The `wildcard:` aggregate slot is the 17th value of the v8 block.
        let schema_index = feature_index("action:kind:wildcard").expect("wildcard slot");
        // The oracle only names `action:kind:wildcard`; the value lives where the vector writes it.
        let _ = schema_index;
        let wild_offset = 49 + 18 + 10 + 18 + 2 + 262 + 10 + 262 + 262 + 4 + 2 + 2 + 9 + 6 + 10 + 1;
        assert_eq!(board[wild_offset], 1.0);
        assert_eq!(unit[wild_offset], 1.0);
    }

    #[test]
    fn action_priority_matches_the_oracle() {
        let actions = vec![
            ActionId::from("wildcard:9"),
            ActionId::from("wildcard_board:h01K"),
            ActionId::from("advance"),
            ActionId::from("fuse:A005"),
            ActionId::from("fuse:A006"),
            ActionId::from("hidden:door"),
            ActionId::from("research:R000"),
            ActionId::from("navi:PPo:2"),
            ActionId::from("exchange:A0CI"),
            ActionId::from("recycle:9"),
            ActionId::from("recycle:2"),
            ActionId::from("advance"),
            ActionId::from("wait"),
            ActionId::from("select_wisp:h003"),
        ];
        let ordered: Vec<String> = prioritize(actions)
            .into_iter()
            .map(|action| action.as_str().to_owned())
            .collect();
        assert_eq!(ordered[0], "advance");
        assert_eq!(ordered[1], "navi:PPo:2");
        assert_eq!(ordered[2], "wait");
        assert_eq!(ordered[3], "hidden:door");
        assert_eq!(ordered[4], "fuse:A005");
        assert_eq!(ordered[5], "fuse:A006");
        assert_eq!(ordered[6], "research:R000");
        assert_eq!(ordered[7], "select_wisp:h003");
        assert!(ordered.contains(&"wildcard:9".to_owned()));
        let board_index = ordered
            .iter()
            .position(|action| action.starts_with("wildcard_board:"))
            .expect("board action survives");
        let unit_index = ordered
            .iter()
            .position(|action| action == "wildcard:9")
            .expect("wildcard action survives");
        // `wildcard:<uid>` is (7, uid) and `wildcard_board:<raw>` is (7, 1000 + board index).
        assert!(unit_index < board_index);
        assert_eq!(
            ordered
                .iter()
                .filter(|action| action.as_str() == "advance")
                .count(),
            1,
            "duplicates are removed"
        );
        assert_eq!(ordered[ordered.len() - 1], "recycle:9");
        assert!(
            ordered
                .iter()
                .position(|action| action == "exchange:A0CI")
                .expect("exchange")
                < ordered
                    .iter()
                    .position(|action| action == "recycle:2")
                    .expect("recycle")
        );
    }

    #[test]
    fn every_action_the_mask_can_offer_is_supported() {
        // `NAVI_ACTIONS` feeds the feature block and the core mask, but `action_supported` gates the
        // POLICY's own vocabulary. `navi:UPo:3` sat in the first two and not the third, so the mask
        // offered the engineering navigation and the policy could never pick it: trait points stayed
        // at zero for the whole session and `top-tier made` could not move.
        for action in NAVI_ACTIONS {
            assert!(
                action_supported(action),
                "{action} is offered by the mask but missing from the policy vocabulary"
            );
        }
        assert!(
            action_supported("sell_ship"),
            "the only guaranteed lumber source must be selectable"
        );
        for action in ["navi:UPo:3", "navi:PPo:3", "navi:CPo:3", "navi:random"] {
            assert!(action_supported(action), "{action}");
        }
    }

    #[test]
    fn two_recipes_that_differ_only_in_their_output_are_told_apart() {
        let tables = tables();
        let observation = Observation::default();
        let mut distinct = 0usize;
        let mut seen: Vec<Vec<f64>> = Vec::new();
        for ability in tables.fuse_index.keys().take(40) {
            let vector = feature_values(&observation, &format!("fuse:{ability}"));
            if !seen.iter().any(|prior| prior == &vector) {
                distinct += 1;
                seen.push(vector);
            }
        }
        assert!(
            distinct > 1,
            "forty recipes produced {distinct} distinct vectors, so the policy cannot tell them apart"
        );
    }

    #[test]
    fn every_recipe_in_the_catalog_is_selectable() {
        let tables = tables();
        assert!(
            tables.fuse_index.len() > 100,
            "the catalog holds hundreds of recipes, so the index must too"
        );
        let missing: Vec<&String> = tables
            .fuse_index
            .keys()
            .filter(|ability| !action_supported(&format!("fuse:{ability}")))
            .collect();
        assert!(
            missing.is_empty(),
            "{} recipes are in the catalog but not the policy vocabulary: {:?}",
            missing.len(),
            &missing[..missing.len().min(8)]
        );
    }

    #[test]
    fn unsupported_actions_are_rejected() {
        for action in [
            // The alias half of the `h06B` shop row: `gamble_h06B` carries the identity slot, so
            // the alias must stay out or the shop would be offered twice (see `action_supported`).
            "gamble",
            "fuse:NOTARECIPE",
            "research:NOPE",
            "hidden:nope",
            "select_wisp:zzz",
            "exchange:NOPE",
            "move:7:nowhere",
            "stop:x",
            "recycle:x",
            "sell:nope:7",
            "sell:rare",
            "sell:rare:nope",
            "trait:NOPE:7",
            "wildcard_board:nope",
            // The extended families stay fail-closed on a malformed token.
            "kc_cast",
            "kc_cast:",
            "kc_cast:A0BZ:",
            "kc_cast:A0BZ:x:0.0",
            "kc_cast:A0BZ:1.0",
            "kc_cast:TOOLONG:1.0:2.0",
            "alchemy:uid",
            "open_bundle:NOPE",
            "berry_shop:title:41",
            "berry_shop:title:x",
            "quest:",
        ] {
            assert!(!action_supported(action), "{action} must be unsupported");
        }
        for action in [
            "advance",
            "buy_supply",
            "fuse:A005",
            "research:R000",
            "hidden:door",
            "select_wisp:h003",
            "exchange:A0MA",
            "move:7:oc",
            "stop:7",
            "recycle:7",
            "sell:rare:7",
            "trait:A0RN@7",
            "wildcard_board:h01K",
            "wait",
            "open_e01A:mc",
            "story_attack",
        ] {
            assert!(action_supported(action), "{action} must be supported");
        }
    }

    /// Every token family the autonomous mask emits is in the policy's vocabulary.
    ///
    /// This is the reachability contract, and it fails for the same reason the `NAVI_ACTIONS` test
    /// above does: a token the mask offers, the decoder accepts and the filter refuses is not a
    /// slow choice, it is an impossible one. The shapes below are copied from `env.rs`'s
    /// `build_mask` (`kc_cast:A0BZ:{:.1}:{:.1}`, `alchemy:<uid>`, `open_bundle:<cast>`,
    /// `berry_shop:title:<tid>`, `quest:<code>`, and the three single tokens).
    #[test]
    fn every_script_cast_and_item_family_is_selectable() {
        let mut positive: Vec<String> = vec![
            "open_chest".to_owned(),
            "unique_dig".to_owned(),
            "parse_glyph".to_owned(),
            "alchemy:7".to_owned(),
            "buy_h0aw".to_owned(),
            "quest:Q003".to_owned(),
        ];
        for ability in ["A0BZ", "A07W", "A081", "A07T", "A07U"] {
            for step in 0..8 {
                let x = f64::from(step) * 900.0;
                positive.push(format!("kc_cast:{ability}:{x:.1}:0.0"));
            }
        }
        for ability in ["A0UY", "A082"] {
            positive.push(format!("kc_cast:{ability}"));
        }
        for (cast, _) in or_ordr_core::berry::BUNDLE_BOX_SPELLS {
            positive.push(format!("open_bundle:{cast}"));
        }
        for (tid, _) in or_ordr_core::berry::BERRY_TITLE_COSTS {
            positive.push(format!("berry_shop:title:{tid}"));
        }
        for action in &positive {
            assert!(
                action_supported(action),
                "{action} is offered by the mask but missing from the policy vocabulary"
            );
        }
        // `prioritize` is where the drop happens: every one of them has to survive it too, and
        // the order has to be deterministic (the textual class sorts by the whole token).
        let ordered = prioritize(positive.iter().map(|token| ActionId::new(token.as_str())));
        assert_eq!(ordered.len(), positive.len(), "prioritize dropped a legal token");
        let mut again = ordered.clone();
        again.sort_by_cached_key(|action| sort_key(action.as_str()));
        assert_eq!(again, ordered, "the priority key must be a total order");
    }

    /// The scope `CemConfig::action_scoped` hands the search is a reduction, and it keeps every
    /// slot that can separate two actions.
    #[test]
    fn the_action_dependent_slots_drop_the_shared_constant_block() {
        let slots = action_dependent_slots();
        assert!(!slots.is_empty(), "a scope that names nothing is not a search");
        assert!(
            slots.len() < FEATURE_WIDTH,
            "the scope must be narrower than the width"
        );
        assert!(slots.windows(2).all(|pair| pair[0] < pair[1]), "sorted");
        assert!(slots.iter().all(|slot| *slot < FEATURE_WIDTH));
        // The ten state scalars are copied into every action's row, so they cancel in softmax.
        for slot in 0..10 {
            assert!(
                !slots.contains(&slot),
                "slot {slot} is a shared state scalar and cannot reorder two actions"
            );
        }
        // The `action:kind:advance` one-hot (49 + 1) is what separates `advance` from the rest.
        assert!(slots.contains(&50), "the advance one-hot must be in scope");
        // Every interaction row is `resource * action`, so it is action-dependent by construction.
        for slot in 1016..1016 + INTERACTION_TERMS.len() {
            assert!(slots.contains(&slot), "interaction slot {slot} must be in scope");
        }
    }

    /// `buy_h0aw`'s price is the only signal it has, so a wrong pair makes the row look free.
    #[test]
    fn the_h0aw_ticket_costs_what_the_episode_charges() {
        let observation = Observation::default();
        assert_eq!(action_cost("buy_h0aw", &observation), (3_500.0, 5.0));
        // It differs from both sibling purchases in the shared cost slot, which is what makes the
        // row distinguishable without a one-hot of its own.
        assert_ne!(
            action_cost("buy_h0aw", &observation),
            action_cost("buy_h0ax", &observation)
        );
        let rich = rich_observation();
        assert_ne!(
            feature_values(&rich, "buy_h0aw"),
            feature_values(&rich, "buy_h0ax"),
            "the ticket row must not be the `buy_h0ax` row"
        );
    }
    #[test]
    fn the_story_interaction_uses_the_attack_token_not_advance() {
        // The story advances by killing the body, not by `advance`: `episode.rs` pays
        // `pay_story_reward(killed)` and spawns `killed + 1` only inside the `story_hp <= 0`
        // branch of `damage_story_at`. A row gated on `advance` therefore never supplied the
        // signal the policy needed to attack the stage, so the term was dead weight.
        let slot = 1016
            + INTERACTION_TERMS
                .iter()
                .position(|(_, _, token)| *token == "story_attack")
                .expect("the story row must name the attack token");
        assert_eq!(
            FeatureSchema::v28().names[slot],
            "interaction:story_stage:story_attack"
        );
        let observation = rich_observation();
        assert!(
            observation.story_stage > 0.0,
            "the fixture must have a stage"
        );
        assert!(
            fv(&observation, "story_attack")[slot] > 0.0,
            "the story term must fire on the attack token"
        );
        assert_eq!(
            fv(&observation, "advance")[slot],
            0.0,
            "`advance` must not carry the story term: it cannot damage the body"
        );
        // The divisor stays 14, so the term reaches exactly 1.0 on the last living stage.
        let mut last = observation.clone();
        last.story_stage = 14.0;
        assert!((fv(&last, "story_attack")[slot] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn softmax_is_normalised_and_excludes_nonfinite_totals() {
        let policy = LinearSoftmaxPolicy::new();
        let phis = vec![
            fv(&rich_observation(), "advance"),
            fv(&rich_observation(), "noop"),
        ];
        let (_, probabilities) = policy.probabilities(&phis).expect("softmax");
        assert!((probabilities.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        assert!(probabilities.iter().all(|value| *value > 0.0));
    }

    #[test]
    fn checkpoint_round_trips_and_rejects_a_foreign_schema() {
        let policy = LinearSoftmaxPolicy::new();
        let text = policy.to_json().expect("checkpoint");
        let loaded = LinearSoftmaxPolicy::from_json(&text).expect("load");
        assert_eq!(loaded.weights, policy.weights);
        assert_eq!(
            loaded.schema.fingerprint(),
            FeatureSchema::v28().fingerprint()
        );

        let wrong = text.replace(&format!("\"dim\": {FEATURE_WIDTH}"), "\"dim\": 2");
        assert!(LinearSoftmaxPolicy::from_json(&wrong).is_err());

        // A shorter PREFIX of the schema loads with the missing slots zero-filled, so growing the
        // schema cannot throw away a trained policy. The padded policy must score exactly as the
        // original did, which is what makes the migration lossless.
        let mut checkpoint: Checkpoint = serde_json::from_str(&text).expect("checkpoint");
        checkpoint.feature_schema.truncate(FEATURE_WIDTH - 1);
        checkpoint.weights.truncate(FEATURE_WIDTH - 1);
        checkpoint.dim = FEATURE_WIDTH - 1;
        let padded = LinearSoftmaxPolicy::from_json(&serde_json::to_string(&checkpoint).expect("json"))
            .expect("prefix load");
        assert_eq!(padded.weights.len(), FEATURE_WIDTH);
        assert_eq!(padded.weights[FEATURE_WIDTH - 1], 0.0);

        // A schema whose names are not a prefix of the current one is still rejected.
        let mut foreign: Checkpoint = serde_json::from_str(&text).expect("checkpoint");
        foreign.feature_schema[0] = "not:a:real:slot".to_owned();
        assert!(LinearSoftmaxPolicy::from_json(&serde_json::to_string(&foreign).expect("json")).is_err());
    }

    #[test]
    fn action_cost_uses_the_cited_tables() {
        let observation = rich_observation();
        assert_eq!(action_cost("buy_supply", &observation), (100.0, 0.0));
        assert_eq!(action_cost("gamble_h06D", &observation), (2000.0, 4.0));
        // R000 is a researchable upgrade with 3 levels already invested.
        let (gold, wood) = action_cost("research:R000", &observation);
        assert!(gold > 0.0 && gold.is_finite());
        assert!(wood >= 0.0);
    }

    #[test]
    fn research_army_features_reflect_visible_army_and_upgrade_bonus() {
        let schema = FeatureSchema::v28();
        assert_eq!(schema.names[1043], "research:army_affected_count");
        assert_eq!(schema.names[1044], "research:army_dmg_gain_log");

        // Without any R015-affected unit (e.g. h05B absent), both slots are 0.0.
        let absent = Observation {
            army: vec!["h001".to_owned(), "h002".to_owned()],
            ..Observation::default()
        };
        let v_absent = fv(&absent, "research:R015");
        assert_eq!(v_absent[1043], 0.0);
        assert_eq!(v_absent[1044], 0.0);

        // With one h05B present (war3map.w3q gives R015 base=2500, per_level=2500), both slots are positive.
        let present = Observation {
            army: vec!["h05B".to_owned()],
            ..Observation::default()
        };
        let v_present = fv(&present, "research:R015");
        assert!((v_present[1043] - 0.1).abs() < 1e-12);
        let expected_gain = (1.0f64 + 2500.0).log10() / 5.0;
        assert!((v_present[1044] - expected_gain).abs() < 1e-12);
        assert!(v_present[1043] > 0.0 && v_present[1044] > 0.0);

        // With 25 copies of h05B, count clamps at 2.0 while total gain scales with unit count.
        let many = Observation {
            army: vec!["h05B".to_owned(); 25],
            upgrades: [("R015".to_owned(), 2)].into_iter().collect(),
            ..Observation::default()
        };
        let v_many = fv(&many, "research:R015");
        assert_eq!(v_many[1043], 2.0);
        let expected_many_gain = (1.0f64 + 25.0 * 2500.0).log10() / 5.0;
        assert!((v_many[1044] - expected_many_gain).abs() < 1e-12);

        // Non-research actions carry 0.0 in both slots even when h05B is in the army.
        for action in ["advance", "fuse:A005", "buy_supply", "noop"] {
            let v_other = fv(&present, action);
            assert_eq!(v_other[1043], 0.0, "{action} slot 1043 must be 0.0");
            assert_eq!(v_other[1044], 0.0, "{action} slot 1044 must be 0.0");
        }
    }

    #[test]
    fn combo_tree_select_wisp_features_measure_recipe_completion_and_high_gain() {
        let schema = FeatureSchema::v28();
        assert_eq!(schema.names[1045], "select_wisp:completes_recipe");
        assert_eq!(schema.names[1046], "select_wisp:high_recipe_gain");

        let tables = tables();
        // Find a real recipe that requires a selectable wisp rawcode and has high potential.
        let (target_raw, target_meta) = tables
            .select_raws
            .iter()
            .find_map(|raw| {
                tables.recipes_by_need.get(raw).and_then(|indices| {
                    indices
                        .iter()
                        .map(|&idx| &tables.recipe_metas[idx])
                        .find(|meta| meta.output_potential >= 25_000.0 && meta.need_sum >= 2.0)
                        .map(|meta| (raw.clone(), meta))
                })
            })
            .expect("some recipe using a select_raw has output_potential >= 25_000");

        // Populate every ingredient of `target_meta` except 1 copy of `target_raw`, so picking
        // `select_wisp:<target_raw>` leaves deficit 0 (immediately completes the recipe).
        let mut army = Vec::new();
        for (raw, qty) in &target_meta.needs {
            let count = if raw == &target_raw {
                qty.saturating_sub(1)
            } else {
                *qty
            };
            for _ in 0..count {
                army.push(raw.clone());
            }
        }
        let one_shy = Observation {
            army,
            ..Observation::default()
        };
        let action = format!("select_wisp:{target_raw}");
        let v_one_shy = fv(&one_shy, &action);
        assert!(
            v_one_shy[1045] > 0.0,
            "1 unit shy of {} must raise select_wisp:completes_recipe > 0 (got {})",
            target_meta.ability,
            v_one_shy[1045]
        );
        let expected_gain_floor =
            1.0 * (target_meta.output_potential / 625_000.0).clamp(0.0, 1.0);
        assert!(
            v_one_shy[1046] >= expected_gain_floor - 1e-12 && v_one_shy[1046] <= 2.0,
            "select_wisp:high_recipe_gain {} must be >= {expected_gain_floor}",
            v_one_shy[1046]
        );

        // Verify the exact value against an independent loop over tables.recipe_metas.
        let counts = one_shy.army_counts();
        let mut expected_completes = 0usize;
        let mut expected_max_gain = 0.0f64;
        for meta in &tables.recipe_metas {
            let need = meta.need_for(&target_raw);
            let have = counts.get(&target_raw).copied().unwrap_or(0);
            if need > 0 && have < need {
                let deficit = recipe_deficit(meta, &counts);
                if deficit == 1 {
                    expected_completes += 1;
                }
                if meta.output_potential >= 25_000.0 {
                    let ratio = recipe_completion_ratio(meta, deficit - 1);
                    let gain = ratio * (meta.output_potential / 625_000.0).clamp(0.0, 1.0);
                    expected_max_gain = expected_max_gain.max(gain);
                }
            }
        }
        assert!(
            (v_one_shy[1045] - clamp_top(expected_completes as f64 / 5.0, 2.0)).abs() < 1e-12
        );
        assert!((v_one_shy[1046] - expected_max_gain.clamp(0.0, 2.0)).abs() < 1e-12);

        // Non-select_wisp actions must always read 0.0 in slots 1045 and 1046.
        for other in ["advance", "fuse:A005", "research:R015", "buy_supply", "noop"] {
            let v_other = fv(&one_shy, other);
            assert_eq!(v_other[1045], 0.0, "{other} slot 1045 must be 0.0");
            assert_eq!(v_other[1046], 0.0, "{other} slot 1046 must be 0.0");
        }
    }

    #[test]
    fn combo_tree_fuse_feeds_and_breaks_high_recipe_features() {
        let schema = FeatureSchema::v28();
        assert_eq!(schema.names[1047], "fuse:feeds_high_recipe");
        assert_eq!(schema.names[1048], "fuse:breaks_near_high_recipe");

        let tables = tables();

        // 1) Find an intermediate fusion recipe whose output feeds a high-tier recipe
        //    (output_strength >= 25_000 || output_potential >= 70_000).
        let (mid_ability, mid_out, high_meta) = tables
            .recipe_metas
            .iter()
            .find_map(|mid| {
                let out_raw = tables.recipes[&mid.ability]
                    .outputs
                    .first()
                    .map(|(r, _)| r.clone())?;
                let indices = tables.recipes_by_need.get(&out_raw)?;
                let high = indices
                    .iter()
                    .map(|&idx| &tables.recipe_metas[idx])
                    .find(|m| m.output_strength >= 25_000.0 || m.output_potential >= 70_000.0)?;
                Some((mid.ability.clone(), out_raw, high))
            })
            .expect("some intermediate fusion feeds a high-tier recipe");

        // Hold all other ingredients of `high_meta` except `mid_out`, so fusing `mid_ability`
        // pushes `high_meta` to 1.0 completion ratio.
        let mut feed_army = Vec::new();
        for (raw, qty) in &high_meta.needs {
            if raw != &mid_out {
                for _ in 0..*qty {
                    feed_army.push(raw.clone());
                }
            }
        }
        let feed_obs = Observation {
            army: feed_army,
            ..Observation::default()
        };
        let feed_action = format!("fuse:{mid_ability}");
        let v_feed = fv(&feed_obs, &feed_action);
        assert!(
            v_feed[1047] > 0.0,
            "intermediate fusion {mid_ability} feeding {} must have slot 1047 > 0 (got {})",
            high_meta.ability,
            v_feed[1047]
        );
        // When we hold all other ingredients and need_for(mid_out) == 1, new_completion_ratio == 1.0.
        if high_meta.need_for(&mid_out) == 1 {
            assert!((v_feed[1047] - 1.0).abs() < 1e-12);
        }

        // Non-fuse actions carry 0.0 in slots 1047 and 1048.
        for other in ["advance", "select_wisp:h003", "research:R015", "noop"] {
            let v_other = fv(&feed_obs, other);
            assert_eq!(v_other[1047], 0.0, "{other} slot 1047 must be 0.0");
            assert_eq!(v_other[1048], 0.0, "{other} slot 1048 must be 0.0");
        }

        // 2) Find a (weak, strong) pair sharing an ingredient `shared_raw` where
        //    `strong.output_strength > weak.output_strength` and `strong.need_sum >= 2.0`.
        let (weak_meta, strong_meta, shared_raw) = tables
            .recipe_metas
            .iter()
            .find_map(|weak| {
                weak.needs.iter().find_map(|(raw, _)| {
                    tables.recipes_by_need.get(raw).and_then(|indices| {
                        indices
                            .iter()
                            .map(|&idx| &tables.recipe_metas[idx])
                            .find(|other| {
                                other.ability != weak.ability
                                    && other.output_strength > weak.output_strength
                                    && other.need_sum >= 2.0
                                    && other.need_for(raw) <= weak.need_for(raw)
                            })
                            .map(|other| (weak, other, raw.clone()))
                    })
                })
            })
            .expect("some weaker recipe shares an ingredient with a stronger recipe");

        // Build an army where `strong_meta` has all its ingredients (completion_ratio == 1.0 >= 0.5),
        // and `shared_raw` count equals `weak_meta.need_for(shared_raw)` (so fusing `weak_meta`
        // drops remaining `shared_raw` to 0 < `strong_meta.need_for(shared_raw)`).
        let weak_need_shared = weak_meta.need_for(&shared_raw);
        let mut break_army = Vec::new();
        for (raw, qty) in &strong_meta.needs {
            let count = if raw == &shared_raw {
                weak_need_shared
            } else {
                *qty
            };
            for _ in 0..count {
                break_army.push(raw.clone());
            }
        }
        let break_obs = Observation {
            army: break_army,
            ..Observation::default()
        };
        let weak_action = format!("fuse:{}", weak_meta.ability);
        let v_break = fv(&break_obs, &weak_action);
        assert_eq!(
            v_break[1048], 1.0,
            "fusing {} must flag cannibalization of stronger near-complete recipe {}",
            weak_meta.ability, strong_meta.ability
        );

        // If we hold abundant copies of every ingredient in `weak_meta.needs`, executing
        // `weak_meta` leaves plenty for every other recipe, so slot 1048 must be 0.0.
        let mut surplus_obs = break_obs.clone();
        for (raw, _) in &weak_meta.needs {
            for _ in 0..20 {
                surplus_obs.army.push(raw.clone());
            }
        }
        assert_eq!(
            fv(&surplus_obs, &weak_action)[1048],
            0.0,
            "surplus ingredients must not flag cannibalization"
        );

        // Leak check: flipping `boss_timeout` on active combo-tree states must not change any slot.
        let mut break_flagged = break_obs.clone();
        break_flagged.boss_timeout = !break_obs.boss_timeout;
        assert_eq!(fv(&break_obs, &weak_action), fv(&break_flagged, &weak_action));
        let mut feed_flagged = feed_obs.clone();
        feed_flagged.boss_timeout = !feed_obs.boss_timeout;
        assert_eq!(fv(&feed_obs, &feed_action), fv(&feed_flagged, &feed_action));
    }

    #[test]
    fn v4_zero_blindspot_action_kinds_are_distinct_and_nonzero() {
        let schema = FeatureSchema::v28();
        let expected_names = [
            (1049, "action:kind:open_chest"),
            (1050, "action:kind:mission"),
            (1051, "action:kind:kc_cast"),
            (1052, "action:kind:alchemy"),
            (1053, "action:kind:open_e015"),
            (1054, "action:kind:fortune"),
            (1055, "action:kind:isekai_reroll"),
            (1056, "action:kind:buy_h0aw"),
            (1057, "action:kind:unique_dig"),
            (1058, "action:kind:open_bundle"),
            (1059, "action:kind:parse_glyph"),
            (1060, "action:kind:trait_any"),
            (1061, "fuse:boss_pct_proc"),
            (1062, "fuse:armor_shred"),
            (1063, "alchemy:unit_dps_norm"),
            (1064, "alchemy:unit_in_high_recipe"),
            (1065, "state:line_armor_max"),
            (1066, "state:army_armor_shred"),
            (1067, "state:has_boss_pct_unit"),
            (1068, "state:story_r35_deficit"),
            (1069, "state:r35_rounds_left"),
            (1070, "state:egghead_urgency"),
            (1071, "state:h0aw_tickets"),
            (1072, "state:held_e015"),
        ];
        for (idx, name) in expected_names {
            assert_eq!(schema.names[idx], name, "slot {idx} schema name");
        }

        let obs = Observation::default();
        let state = compute_state_features(&obs);
        let template = state.template();
        for (slot, &val) in template.iter().enumerate().take(1065).skip(1049) {
            assert_eq!(
                val, 0.0,
                "action slot {slot} must be 0.0 in state pass template"
            );
        }

        let actions = [
            (1049, "open_chest"),
            (1050, "mission:H0AP"),
            (1051, "kc_cast:A081:0:0"),
            (1052, "alchemy:7"),
            (1053, "open_e015"),
            (1054, "fortune"),
            (1055, "isekai_reroll:7"),
            (1056, "buy_h0aw"),
            (1057, "unique_dig"),
            (1058, "open_bundle:A14A"),
            (1059, "parse_glyph"),
            (1060, "trait:7:A11Y"),
        ];
        let mut rows: Vec<(&str, Vec<f64>)> = Vec::new();
        for (slot, action) in actions {
            let v = fv(&obs, action);
            assert_eq!(v[slot], 1.0, "{action} must set slot {slot} = 1.0");
            for (other_slot, _) in actions {
                if other_slot != slot {
                    assert_eq!(
                        v[other_slot], 0.0,
                        "{action} must leave slot {other_slot} = 0.0"
                    );
                }
            }
            // Must differ from the zero-action state template (non-zero action delta).
            assert_ne!(
                v.as_slice(),
                template.as_slice(),
                "{action} must produce a non-zero action vector"
            );
            rows.push((action, v));
        }
        // Every pair of these 12 actions must produce strictly distinct vectors.
        for i in 0..rows.len() {
            for j in (i + 1)..rows.len() {
                assert_ne!(
                    rows[i].1, rows[j].1,
                    "`{}` and `{}` collapsed to identical vectors",
                    rows[i].0, rows[j].0
                );
            }
        }
        // `mask.rs` format `trait:A11Y@7` also sets slot 1060.
        assert_eq!(fv(&obs, "trait:A11Y@7")[1060], 1.0);
    }

    #[test]
    fn action_supported_accepts_all_map_traits_and_isekai_gamble_cost_is_fixed() {
        let obs = Observation::default();
        assert_eq!(action_cost("isekai_gamble", &obs), (3_500.0, 5.0));
        assert_eq!(
            action_cost("isekai_gamble", &obs),
            action_cost("buy_h0aw", &obs)
        );

        for token in [
            "trait:7:A11Y",
            "trait:A11Y@7",
            "trait:A0RN@7",
            "trait:A186@1",
            "trait:A0DE@1",
            "trait:A0WS@42",
            "trait:A19C@12",
            "trait:A0RS@5",
        ] {
            assert!(action_supported(token), "{token} must be supported");
        }
        if let Ok(map) = or_ordr_core::episode::MapData::global() {
            let mut count = 0usize;
            for spell in map.traits.spells() {
                let token = format!("trait:{spell}@7");
                assert!(
                    action_supported(&token),
                    "map trait {token} must not be dropped"
                );
                count += 1;
            }
            assert!(count >= 50, "expected full Kdt(12) trait table, got {count}");
        }
        for bad in ["trait:", "trait:NOPE:7", "trait:A11Y@", "trait:A11Y@xyz", "trait:TOOLONG@7"] {
            assert!(!action_supported(bad), "{bad} must be rejected");
        }
    }

    #[test]
    fn research_cascade_expansion_covers_cascaded_child_units() {
        let tables = tables();
        if or_ordr_core::episode::MapData::global().is_ok() {
            let r000 = tables.research_targets.get("R000").expect("R000");
            let r002 = tables.research_targets.get("R002").expect("R002");
            let r003 = tables.research_targets.get("R003").expect("R003");
            let r004 = tables.research_targets.get("R004").expect("R004");
            assert_eq!(r000.len(), 87, "R000 cascade must cover 87 units");
            assert_eq!(r002.len(), 26, "R002 cascade must cover 26 units");
            assert_eq!(r003.len(), 68, "R003 cascade must cover 68 units");
            assert_eq!(r004.len(), 33, "R004 cascade must cover 33 units");
        }

        // Verify a child-only unit (affected by R001, which cascades from R000) benefits from R000.
        let r001_targets = tables.research_targets.get("R001").expect("R001");
        let (child_unit, _, _) = r001_targets.first().expect("R001 has units");
        let obs = Observation {
            army: vec![child_unit.clone()],
            ..Observation::default()
        };
        assert!(
            research_benefits_army("R000", &obs),
            "R000 must benefit cascaded R001 unit {child_unit}"
        );
        let v = fv(&obs, "research:R000");
        assert!(
            (v[1043] - 0.1).abs() < 1e-12,
            "research:army_affected_count must count cascaded child unit once, got {}",
            v[1043]
        );
        assert!(
            v[1044] > 0.0,
            "research:army_dmg_gain_log must reflect cascaded child damage gain"
        );
    }

    #[test]
    fn combat_role_alchemy_and_difficulty_state_tail_features_work() {
        let tables = tables();

        // 1) h0CK (A0K6) boss %HP proc visibility on fuse and army state.
        let base_obs = Observation::default();
        let v_h0ck_fuse = fv(&base_obs, "fuse:A0K6");
        assert_eq!(v_h0ck_fuse[1061], 1.0, "fuse:A0K6 (h0CK) sets fuse:boss_pct_proc");
        assert_eq!(v_h0ck_fuse[1067], 0.0, "state:has_boss_pct_unit is 0 without h0CK");
        assert_eq!(fv(&base_obs, "fuse:A005")[1061], 0.0);

        let with_h0ck = Observation {
            army: vec!["h0CK".to_owned()],
            ..Observation::default()
        };
        assert_eq!(fv(&with_h0ck, "advance")[1067], 1.0);

        // 2) Armor shred visibility on fuse and distinct-aura deduplication on army state.
        let shred_ability = tables
            .recipes
            .iter()
            .find_map(|(ab, rec)| {
                let out = rec.outputs.first().map(|(r, _)| r.as_str())?;
                (tables.armor_shred_auras.contains_key(out)).then(|| (ab.clone(), out.to_owned()))
            })
            .expect("some fuse outputs an AHad armor-shred unit");
        let v_shred_fuse = fv(&base_obs, &format!("fuse:{}", shred_ability.0));
        assert!(
            v_shred_fuse[1062] > 0.0 && v_shred_fuse[1062] <= 1.0,
            "fuse:{} ({}) must set fuse:armor_shred > 0 (got {})",
            shred_ability.0,
            shred_ability.1,
            v_shred_fuse[1062]
        );

        // H091 (A0OI=-50) + H093 (same A0OI=-50) + H09D (A0CF=-60) => distinct total = 110.0.
        let shred_army = Observation {
            army: vec![
                "H091".to_owned(),
                "H091".to_owned(),
                "H093".to_owned(),
                "H09D".to_owned(),
            ],
            line_armor_max: 200.0,
            ..Observation::default()
        };
        let v_shred_state = fv(&shred_army, "advance");
        assert!((v_shred_state[1065] - 0.5).abs() < 1e-12, "200/400 = 0.5");
        assert!(
            (v_shred_state[1066] - 110.0 / 200.0).abs() < 1e-12,
            "distinct AHad shred must be 110/200 = 0.55, got {}",
            v_shred_state[1066]
        );

        // 3) alchemy:unit_dps_norm and alchemy:unit_in_high_recipe for alchemy:<uid> & sell:<tier>:<uid>.
        let (target_raw, high_meta) = tables
            .recipe_metas
            .iter()
            .find_map(|meta| {
                if meta.output_potential < 25_000.0 || meta.need_sum < 2.0 {
                    return None;
                }
                let (raw, _) = meta.needs.first()?;
                tables
                    .unit_stats
                    .get(raw)
                    .filter(|s| s[0] > 0.0)
                    .map(|_| (raw.clone(), meta))
            })
            .expect("some high-potential recipe has a positive-dps ingredient");

        let mut high_army = Vec::new();
        for (raw, qty) in &high_meta.needs {
            for _ in 0..*qty {
                high_army.push(raw.clone());
            }
        }
        let alchemy_obs = Observation {
            army: high_army,
            units: vec![UnitObs {
                id: 7,
                raw: target_raw.clone(),
                ..UnitObs::default()
            }],
            ..Observation::default()
        };
        let expected_dps = (tables.unit_stats[&target_raw][0] / 625_000.0).clamp(0.0, 1.0);
        for token in ["alchemy:7", "sell:rare:7"] {
            let v = fv(&alchemy_obs, token);
            assert!(
                (v[1063] - expected_dps).abs() < 1e-12,
                "{token} alchemy:unit_dps_norm mismatch: {} vs {expected_dps}",
                v[1063]
            );
            assert_eq!(
                v[1064], 1.0,
                "{token} removing ingredient of complete high recipe must flag 1064"
            );
        }
        // Adding surplus copies means removing one copy no longer lowers the recipe ratio.
        let mut surplus_alchemy = alchemy_obs.clone();
        for _ in 0..20 {
            surplus_alchemy.army.push(target_raw.clone());
        }
        assert_eq!(fv(&surplus_alchemy, "alchemy:7")[1064], 0.0);
        assert_eq!(fv(&alchemy_obs, "advance")[1063], 0.0);
        assert_eq!(fv(&alchemy_obs, "advance")[1064], 0.0);

        // 4) Difficulty R35 deadline, Egghead urgency, h0aw_tickets, held_e015.
        let nm_obs = Observation {
            difficulty: Difficulty::Nightmare,
            round: 21.0,
            story_stage: 7.0,
            story_egghead_urgency: 0.75,
            h0aw_tickets: 3.0,
            held_e015: 2.0,
            ..Observation::default()
        };
        let v_nm = fv(&nm_obs, "advance");
        assert!((v_nm[1068] - (14.0 - 7.0) / 14.0).abs() < 1e-12);
        assert!((v_nm[1069] - (35.0 - 21.0) / 35.0).abs() < 1e-12);
        assert!((v_nm[1070] - 0.75).abs() < 1e-12);
        assert!((v_nm[1071] - 3.0 / 5.0).abs() < 1e-12);
        assert!((v_nm[1072] - 2.0 / 3.0).abs() < 1e-12);

        // Easy / Normal or post-R35 must have 0.0 for R35 deficit and rounds left.
        let easy_obs = Observation {
            difficulty: Difficulty::Easy,
            round: 21.0,
            story_stage: 0.0,
            ..Observation::default()
        };
        assert_eq!(fv(&easy_obs, "advance")[1068], 0.0);
        assert_eq!(fv(&easy_obs, "advance")[1069], 0.0);
        let post_r35 = Observation {
            difficulty: Difficulty::Nightmare,
            round: 36.0,
            story_stage: 10.0,
            ..Observation::default()
        };
        assert_eq!(fv(&post_r35, "advance")[1068], 0.0);
        assert_eq!(fv(&post_r35, "advance")[1069], 0.0);

        // 5) FeatureRows state vs action invariant: slots 1065..=1072 identical across all actions.
        let state = compute_state_features(&nm_obs);
        for action in ["advance", "open_chest", "alchemy:7", "fuse:A0K6", "trait:A11Y@7"] {
            let row = state.vector(&nm_obs, action);
            assert_eq!(&row[1065..=1072], &state.template()[1065..=1072]);
        }

        // 6) Leak check: flipping boss_timeout must not change any of the 1,073+ slots.
        let mut nm_flagged = nm_obs.clone();
        nm_flagged.boss_timeout = !nm_obs.boss_timeout;
        for action in ["open_chest", "alchemy:7", "fuse:A0K6", "trait:A11Y@7"] {
            assert_eq!(fv(&nm_obs, action), fv(&nm_flagged, action));
        }
    }

    #[test]
    fn v5_recursive_combo_tree_features_work_across_multihop_chains() {
        let schema = FeatureSchema::v28();
        let expected_names = [
            (1073, "tree:select_wisp_demand"),
            (1074, "tree:fuse_advances_closest_high"),
            (1075, "tree:fuse_steals_from_closest_high"),
            (1076, "tree:fuse_completes_or_steps_high"),
            (1077, "state:closest_legend_completion"),
            (1078, "state:closest_mythic_completion"),
        ];
        for (idx, name) in expected_names {
            assert_eq!(schema.names[idx], name, "slot {idx} schema name");
        }

        let tables = tables();
        let select_set: HashSet<&str> = tables.select_raws.iter().map(String::as_str).collect();
        let mut producer_by_out: BTreeMap<&str, (&str, &Recipe)> = BTreeMap::new();
        let mut sorted_abilities: Vec<&String> = tables.recipes.keys().collect();
        sorted_abilities.sort();
        for ability in sorted_abilities {
            let recipe = &tables.recipes[ability];
            if let Some((out, _)) = recipe.outputs.first() {
                producer_by_out
                    .entry(out.as_str())
                    .or_insert((ability.as_str(), recipe));
            }
        }

        // 1) Find a real 3-hop Mythic/Transcend (>= 100k DPS) chain:
        //    high_ab(high_out) -> mid1_ab(mid1_out) -> mid2_ab(mid2_out) -> common_c
        let (high_ab, high_out, mid1_ab, mid1_out, mid2_ab, mid2_out, common_c) = producer_by_out
            .iter()
            .find_map(|(&out, &(ab, rec))| {
                let dps = tables.unit_stats.get(out).map(|s| s[0]).unwrap_or(0.0);
                if dps < 100_000.0 {
                    return None;
                }
                for (n1, &q1) in &rec.needs {
                    if q1 <= 0 {
                        continue;
                    }
                    let Some(&(ab1, r1)) = producer_by_out.get(n1.as_str()) else {
                        continue;
                    };
                    for (n2, &q2) in &r1.needs {
                        if q2 <= 0 {
                            continue;
                        }
                        let Some(&(ab2, r2)) = producer_by_out.get(n2.as_str()) else {
                            continue;
                        };
                        for (c, &qc) in &r2.needs {
                            if qc > 0 && select_set.contains(c.as_str()) {
                                return Some((
                                    ab.to_owned(),
                                    out.to_owned(),
                                    ab1.to_owned(),
                                    n1.clone(),
                                    ab2.to_owned(),
                                    n2.clone(),
                                    c.clone(),
                                ));
                            }
                        }
                    }
                }
                None
            })
            .expect("learner_v28 must contain a 3-hop >= 100k DPS chain ending in a select_wisp common");

        // Build an army owning ALL other pieces of the 3-hop chain except one copy of `common_c`.
        let high_rec = &tables.recipes[&high_ab];
        let mid1_rec = &tables.recipes[&mid1_ab];
        let mid2_rec = &tables.recipes[&mid2_ab];
        let mut almost_army: Vec<String> = Vec::new();
        for (raw, &qty) in &high_rec.needs {
            let count = if raw == &mid1_out { qty - 1 } else { qty };
            for _ in 0..count.max(0) {
                almost_army.push(raw.clone());
            }
        }
        for (raw, &qty) in &mid1_rec.needs {
            let count = if raw == &mid2_out { qty - 1 } else { qty };
            for _ in 0..count.max(0) {
                almost_army.push(raw.clone());
            }
        }
        for (raw, &qty) in &mid2_rec.needs {
            let count = if raw == &common_c { qty - 1 } else { qty };
            for _ in 0..count.max(0) {
                almost_army.push(raw.clone());
            }
        }

        let obs_almost = Observation {
            army: almost_army.clone(),
            ..Observation::default()
        };
        let state_almost = compute_state_features(&obs_almost);
        assert!(
            !state_almost.top_high_targets().is_empty(),
            "top_high_targets must record active high-tier targets"
        );

        // 1a) `tree:select_wisp_demand` (1073) must be strictly higher for the 3-hop missing
        //     common `common_c` than for an unrelated common not needed by this chain.
        let v_wisp_needed = fv(&obs_almost, &format!("select_wisp:{common_c}"));
        let unrelated_common = tables
            .select_raws
            .iter()
            .find(|raw| {
                raw.as_str() != common_c.as_str()
                    && fv(&obs_almost, &format!("select_wisp:{raw}"))[1073] < v_wisp_needed[1073]
            })
            .expect("some select_wisp common has lower demand than the 3-hop missing common");
        let v_wisp_unrelated = fv(&obs_almost, &format!("select_wisp:{unrelated_common}"));
        assert!(
            v_wisp_needed[1073] > 0.85,
            "3-hop missing common {common_c} for {high_out} must have high demand (got {})",
            v_wisp_needed[1073]
        );
        assert!(
            v_wisp_needed[1073] > v_wisp_unrelated[1073],
            "needed common {common_c} ({}) must outrank unrelated common {unrelated_common} ({})",
            v_wisp_needed[1073],
            v_wisp_unrelated[1073]
        );
        // Non-select_wisp actions must have 0.0 in slot 1073.
        assert_eq!(fv(&obs_almost, "advance")[1073], 0.0);
        assert_eq!(fv(&obs_almost, &format!("fuse:{mid2_ab}"))[1073], 0.0);

        // 1b) `tree:fuse_advances_closest_high` (1074) > 0 for stepping-stone fusions `mid2_ab`
        //     and `mid1_ab`, and `tree:fuse_completes_or_steps_high` (1076) > 0 for 1-step `mid1_ab`
        //     and == 1.0 for direct high-tier `high_ab`.
        let v_mid2 = fv(&obs_almost, &format!("fuse:{mid2_ab}"));
        let v_mid1 = fv(&obs_almost, &format!("fuse:{mid1_ab}"));
        let v_high = fv(&obs_almost, &format!("fuse:{high_ab}"));
        assert!(
            v_mid2[1074] > 0.85,
            "2-hop stepping stone fuse:{mid2_ab} -> {mid2_out} must advance high target (got {})",
            v_mid2[1074]
        );
        assert!(
            v_mid1[1074] > 0.85,
            "1-hop stepping stone fuse:{mid1_ab} -> {mid1_out} must advance high target (got {})",
            v_mid1[1074]
        );
        assert!(
            (v_mid1[1076] - 0.5 * v_mid1[1074]).abs() < 1e-12 && v_mid1[1076] > 0.4,
            "1-step sub-recipe fuse:{mid1_ab} must report 0.5 * missing_demand (got {})",
            v_mid1[1076]
        );
        assert_eq!(v_high[1074], 1.0, "direct >= 100k target fusion has tier_weight 1.0");
        assert_eq!(v_high[1076], 1.0, "direct >= 100k target fusion sets slot 1076 = 1.0");
        // Boss-%HP unit h0CK (A0K6) is also a direct high-tier target with tier_weight 1.0.
        let v_h0ck = fv(&obs_almost, "fuse:A0K6");
        assert_eq!(v_h0ck[1074], 1.0);
        assert_eq!(v_h0ck[1076], 1.0);

        // 1c) Add `common_c` so the 3-hop chain is 100% covered in leaves:
        //     `fuse:{mid2_ab}` advances the chain -> steals (1075) MUST be 0.0!
        //     An unrelated sideways fusion consuming one of the owned pieces -> steals (1075) > 0.0!
        let mut full_leaf_army = almost_army.clone();
        full_leaf_army.push(common_c.clone());
        let obs_full = Observation {
            army: full_leaf_army,
            ..Observation::default()
        };
        let v_mid2_full = fv(&obs_full, &format!("fuse:{mid2_ab}"));
        assert!(
            (v_mid2_full[1074] - 1.0).abs() < 1e-12,
            "stepping-stone fuse:{mid2_ab} must have advances == 1.0 when leaves complete (got {})",
            v_mid2_full[1074]
        );
        assert_eq!(
            v_mid2_full[1075], 0.0,
            "stepping-stone fuse:{mid2_ab} advancing the chain must NOT flag stealing"
        );

        let owned_set: HashSet<&str> = obs_full.army.iter().map(String::as_str).collect();
        let sideways_ab = tables
            .recipes
            .iter()
            .find_map(|(ab, rec)| {
                if ab == &mid2_ab || ab == &mid1_ab || ab == &high_ab {
                    return None;
                }
                let uses_owned = rec
                    .needs
                    .iter()
                    .any(|(raw, &q)| q > 0 && owned_set.contains(raw.as_str()));
                if !uses_owned {
                    return None;
                }
                let row = fv(&obs_full, &format!("fuse:{ab}"));
                (row[1074] < 0.9 && row[1075] > 0.9).then(|| ab.clone())
            })
            .expect("some unrelated sideways fusion steals an owned piece from the 3-hop chain");
        let v_sideways = fv(&obs_full, &format!("fuse:{sideways_ab}"));
        assert!(
            v_sideways[1075] > 0.9,
            "sideways fuse:{sideways_ab} must flag high steal penalty (got {})",
            v_sideways[1075]
        );
        // Adding surplus copies of every input of `sideways_ab` clears the steal penalty.
        let mut surplus_obs = obs_full.clone();
        for (raw, &qty) in &tables.recipes[&sideways_ab].needs {
            if qty > 0 {
                for _ in 0..20 {
                    surplus_obs.army.push(raw.clone());
                }
            }
        }
        assert_eq!(
            fv(&surplus_obs, &format!("fuse:{sideways_ab}"))[1075],
            0.0,
            "surplus ingredients must clear tree:fuse_steals_from_closest_high"
        );

        // 2) Monotonicity of `state:closest_legend_completion` (1077) and
        //    `state:closest_mythic_completion` (1078) as pieces are added incrementally.
        let mut partial_army = Vec::new();
        let mut prev_legend = 0.0f64;
        let mut prev_mythic = 0.0f64;
        for (raw, &qty) in &high_rec.needs {
            for _ in 0..qty.max(0) {
                partial_army.push(raw.clone());
                let obs_step = Observation {
                    army: partial_army.clone(),
                    ..Observation::default()
                };
                let row = fv(&obs_step, "advance");
                assert!(
                    row[1077] >= prev_legend - 1e-12,
                    "closest_legend_completion must be monotonic: {} -> {}",
                    prev_legend,
                    row[1077]
                );
                assert!(
                    row[1078] >= prev_mythic - 1e-12,
                    "closest_mythic_completion must be monotonic: {} -> {}",
                    prev_mythic,
                    row[1078]
                );
                prev_legend = row[1077];
                prev_mythic = row[1078];
            }
        }
        assert!((prev_legend - 1.0).abs() < 1e-12, "full mythic ingredients yield legend completion 1.0");
        assert!((prev_mythic - 1.0).abs() < 1e-12, "full mythic ingredients yield mythic completion 1.0");

        // Also check monotonicity on a pure Legend (25k <= dps < 100k) target.
        let legend_rec = tables
            .recipes
            .values()
            .find(|rec| {
                rec.outputs.first().is_some_and(|(out, _)| {
                    let dps = tables.unit_stats.get(out).map(|s| s[0]).unwrap_or(0.0);
                    (25_000.0..100_000.0).contains(&dps)
                })
            })
            .expect("learner_v28 has a Legend (25k..100k) recipe");
        let mut leg_army = Vec::new();
        let mut prev_leg = 0.0f64;
        for (raw, &qty) in &legend_rec.needs {
            for _ in 0..qty.max(0) {
                leg_army.push(raw.clone());
                let obs_step = Observation {
                    army: leg_army.clone(),
                    ..Observation::default()
                };
                let leg_comp = fv(&obs_step, "advance")[1077];
                assert!(
                    leg_comp >= prev_leg - 1e-12,
                    "legend completion must increase monotonically: {prev_leg} -> {leg_comp}"
                );
                prev_leg = leg_comp;
            }
        }
        assert!((prev_leg - 1.0).abs() < 1e-12, "complete legend recipe reaches 1.0");

        // 3) FeatureRows state/action pass invariant on slots 1073..=1078.
        let state_full = compute_state_features(&obs_full);
        for slot in 1073..=1076 {
            assert_eq!(
                state_full.template()[slot],
                0.0,
                "action slot {slot} must be 0.0 in state pass template"
            );
        }
        let mut reused = *state_full.template();
        for action in [
            "advance".to_owned(),
            format!("select_wisp:{common_c}"),
            format!("fuse:{mid2_ab}"),
            format!("fuse:{mid1_ab}"),
            format!("fuse:{high_ab}"),
            format!("fuse:{sideways_ab}"),
        ] {
            let row = state_full.vector(&obs_full, &action);
            assert_eq!(&row[1077..=1078], &state_full.template()[1077..=1078]);
            state_full.fill_action(&obs_full, &action, &mut reused);
            assert_eq!(reused, row, "reused buffer fill_action mismatch for {action}");
        }

        // 4) Leak check: flipping `boss_timeout` must not change any of the 1,079 slots.
        let mut flagged = obs_full.clone();
        flagged.boss_timeout = !obs_full.boss_timeout;
        for action in [
            format!("select_wisp:{common_c}"),
            format!("fuse:{mid2_ab}"),
            format!("fuse:{sideways_ab}"),
            "advance".to_owned(),
        ] {
            assert_eq!(fv(&obs_full, &action), fv(&flagged, &action));
        }

        // 5) Strict-prefix checkpoint upgrade: a v4 (1073-wide) checkpoint loads cleanly with
        //    0.0 padding on slots 1073..=1078.
        let mut v4_ckpt = LinearSoftmaxPolicy::new().checkpoint();
        v4_ckpt.feature_schema.truncate(1073);
        v4_ckpt.weights = vec![0.25; 1073];
        v4_ckpt.dim = 1073;
        v4_ckpt.schema_sha256 = FeatureSchema::new(v4_ckpt.feature_schema.clone()).fingerprint();
        let upgraded = LinearSoftmaxPolicy::from_json(
            &serde_json::to_string(&v4_ckpt).expect("serialize v4 ckpt"),
        )
        .expect("v4 checkpoint must upgrade cleanly to current FEATURE_WIDTH");
        assert_eq!(upgraded.weights.len(), FEATURE_WIDTH);
        assert_eq!(&upgraded.weights[1073..1079], &[0.0; 6]);
    }

    #[test]
    fn v6_unit_card_synergy_specs_work() {
        let schema = FeatureSchema::v28();
        let expected_names = [
            (1079, "fuse:new_armor_shred"),
            (1080, "fuse:stun_power"),
            (1081, "fuse:slow_power"),
            (1082, "fuse:aoe_line_clear"),
            (1083, "fuse:is_magic_or_univ"),
            (1084, "state:army_stun_power"),
            (1085, "state:army_slow_power"),
            (1086, "state:army_aoe_dps_frac"),
            (1087, "state:army_physical_dps_frac"),
            (1088, "fuse:proc_armor_shred"),
            (1089, "state:army_proc_armor_shred"),
            (1090, "fuse:new_as_aura"),
            (1091, "state:army_as_aura"),
            (1092, "fuse:new_dmg_aura"),
            (1093, "state:army_dmg_aura"),
            (1094, "fuse:magic_amp"),
            (1095, "state:army_magic_amp"),
            (1096, "fuse:all_dmg_amp"),
            (1097, "state:army_all_dmg_amp"),
            (1098, "fuse:pct_hp_or_execute"),
            (1099, "fuse:single_hit_burst"),
            (1100, "state:army_burst_power"),
            (1101, "fuse:mana_regen_aura"),
            (1102, "state:army_mana_regen"),
            (1103, "fuse:uses_mana"),
            (1104, "state:army_mana_users_frac"),
            (1105, "fuse:hp_regen_aura"),
            (1106, "state:army_hp_regen_aura"),
            (1107, "fuse:economy_skill"),
            (1108, "fuse:is_air"),
            (1109, "state:has_air_unit"),
            (1110, "fuse:is_hero_xp"),
            (1111, "fuse:range_norm"),
            (1112, "fuse:speed_norm"),
            (1113, "state:army_min_speed"),
        ];
        for (idx, name) in expected_names {
            assert_eq!(schema.names[idx], name, "slot {idx} schema name");
        }

        // 1) `fuse:new_armor_shred` (1079):
        let empty = Observation::default();
        let v_tr23_empty = fv(&empty, "fuse:TR23");
        let v_tr20_empty = fv(&empty, "fuse:TR20");
        let v_a02g_empty = fv(&empty, "fuse:A02G");
        assert!(
            (v_tr23_empty[1079] - 50.0 / 60.0).abs() < 1e-12,
            "empty army: fuse:TR23 (H091, A0OI=-50) must give 50/60, got {}",
            v_tr23_empty[1079]
        );
        assert!(
            (v_tr20_empty[1079] - 30.0 / 60.0).abs() < 1e-12,
            "empty army: fuse:TR20 (H09B, A0OS+A0OR=-30) must give 30/60, got {}",
            v_tr20_empty[1079]
        );
        assert!(
            (v_a02g_empty[1079] - 1.0).abs() < 1e-12,
            "empty army: fuse:A02G (h03B, A06I+A06H=-60) must give 1.0, got {}",
            v_a02g_empty[1079]
        );

        let owns_h091 = Observation {
            army: vec!["H091".to_owned()],
            ..Observation::default()
        };
        assert_eq!(fv(&owns_h091, "fuse:TR23")[1079], 0.0);
        assert!((fv(&owns_h091, "fuse:TR20")[1079] - 30.0 / 60.0).abs() < 1e-12);
        assert!((fv(&owns_h091, "fuse:A02G")[1079] - 1.0).abs() < 1e-12);

        let owns_h093 = Observation {
            army: vec!["H093".to_owned()],
            ..Observation::default()
        };
        assert_eq!(fv(&owns_h093, "fuse:TR23")[1079], 0.0);

        let owns_h09c = Observation {
            army: vec!["H09C".to_owned()],
            ..Observation::default()
        };
        assert_eq!(fv(&owns_h09c, "fuse:TR20")[1079], 0.0);
        assert!((fv(&owns_h09c, "fuse:TR23")[1079] - 50.0 / 60.0).abs() < 1e-12);

        // Non-acquisition actions always report 0.0 for all v6 action slots.
        let v6_action_slots = [
            1079, 1080, 1081, 1082, 1083, 1088, 1090, 1092, 1094, 1096, 1098, 1099, 1101, 1103,
            1105, 1107, 1108, 1110, 1111, 1112,
        ];
        for non_acq in ["advance", "open_wisp", "research:R000"] {
            let v = fv(&empty, non_acq);
            for &slot in &v6_action_slots {
                assert_eq!(
                    v[slot], 0.0,
                    "{non_acq} must leave action slot {slot} at 0.0"
                );
            }
        }

        // 2) Real ORDR 2.331 skill-derived specs across all 35 v6 slots.
        if or_ordr_core::episode::MapData::global().is_ok() {
            // H09B (TR20): stun=1.0, AoE=1.0, physical (0.0).
            assert_eq!(v_tr20_empty[1080], 1.0, "H09B stun_power must be 1.0");
            assert_eq!(v_tr20_empty[1082], 1.0, "H09B aoe_line_clear must be 1.0");
            assert_eq!(v_tr20_empty[1083], 0.0, "H09B is physical-leaning (0.0)");

            // H097 (TR24, 아오키지 초월): slow=1.0, AoE=1.0, magic/univ=1.0, all_dmg_amp (`qEt`) > 0.
            let v_h097 = fv(&empty, "fuse:TR24");
            assert_eq!(v_h097[1081], 1.0, "H097 slow_power must be 1.0");
            assert_eq!(v_h097[1082], 1.0, "H097 aoe_line_clear must be 1.0");
            assert_eq!(v_h097[1083], 1.0, "H097 is UNIVERSAL magic/univ (1.0)");
            assert!(v_h097[1096] >= 1.0, "H097 must carry qEt all_dmg_amp, got {}", v_h097[1096]);

            // h03M (YY11, 사보 히든): 5M single-hit burst against Burgess (o00J), %HP proc, magic/univ AoE!
            let v_sabo = fv(&empty, "fuse:YY11");
            assert!(
                v_sabo[1099] >= 1.4,
                "h03M (사보 히든) 5M burst must give high single_hit_burst, got {}",
                v_sabo[1099]
            );
            assert!(
                v_sabo[1098] >= 1.0,
                "h03M must have pct_hp_or_execute >= 1.0, got {}",
                v_sabo[1098]
            );
            assert_eq!(v_sabo[1083], 1.0, "h03M is magic/univ");
            assert_eq!(v_sabo[1082], 1.0, "h03M is AoE");

            // h07M (IM11, 카이도 불멸): HEt/lEt stacking armor shred (-70..-115)!
            let v_kaido = fv(&empty, "fuse:IM11");
            assert!(
                v_kaido[1088] >= 1.0,
                "h07M (카이도) must have high proc_armor_shred, got {}",
                v_kaido[1088]
            );

            // h02S (A0NH, 조로 전설): EGF execute -> pct_hp_or_execute == 1.5, burst >= 1.25!
            let v_zoro = fv(&empty, "fuse:A0NH");
            assert!(v_zoro[1098] >= 1.5, "h02S EGF execute must give pct_hp_or_execute=1.5");
            assert!(v_zoro[1099] >= 1.25, "h02S EGF execute must give single_hit_burst>=1.25");

            // 마뎀증: H08V (TR01, 나미 oUt), h05E (A1A5, 에넬 OUt), h0C2 (A0QG, 유지로 Banish).
            assert!(fv(&empty, "fuse:TR01")[1094] > 0.0, "H08V (oUt) must have magic_amp > 0");
            assert!(fv(&empty, "fuse:A1A5")[1094] > 0.0, "h05E (OUt) must have magic_amp > 0");
            assert!(fv(&empty, "fuse:A0QG")[1094] > 0.0, "h0C2 (Banish) must have magic_amp > 0");

            // 받뎀증: H0BL (TR17, 료쿠규 A11Y/A11Z +50%).
            assert!(fv(&empty, "fuse:TR17")[1096] >= 1.0, "H0BL (A11Y) must have all_dmg_amp >= 1.0");

            // Distinct-ID 공속 오라 & 공격력 오라 non-duplicate check (H091 TR23: +40% AS A0OJ, +40% DMG A0OK/OL).
            assert!(v_tr23_empty[1090] > 0.5, "H091 empty army new_as_aura must be > 0.5, got {}", v_tr23_empty[1090]);
            assert!(v_tr23_empty[1092] > 0.5, "H091 empty army new_dmg_aura must be > 0.5, got {}", v_tr23_empty[1092]);
            assert_eq!(fv(&owns_h091, "fuse:TR23")[1090], 0.0, "duplicate H091 AS aura must drop to 0.0");
            assert_eq!(fv(&owns_h091, "fuse:TR23")[1092], 0.0, "duplicate H091 DMG aura must drop to 0.0");
            // Distinct h04J (IM01, 로져 +60% DMG) and h05A (ET05, 버기 +60% AS) still read full value when H091 is owned!
            assert!(fv(&owns_h091, "fuse:IM01")[1092] >= 0.9, "h04J distinct DMG aura must stay >= 0.9");
            assert!(fv(&owns_h091, "fuse:ET05")[1090] >= 0.9, "h05A distinct AS aura must stay >= 0.9");

            // 마젠 오라 (`AHab`): H08Y (TR27, 프랑키 +5/s), h03V (IF01, 코알라 +3.25/s).
            assert!(fv(&empty, "fuse:TR27")[1101] >= 0.9, "H08Y AHab +5/s must give mana_regen_aura >= 0.9");
            assert!(fv(&empty, "fuse:IF01")[1101] >= 0.5, "h03V AHab +3.25/s must give mana_regen_aura >= 0.5");

            // 체젠 오라 (`AUau`): h08O (A011, 마르코 +300%), h07I (A0S0, 카타쿠리 +285%).
            assert!(fv(&empty, "fuse:A011")[1105] >= 0.9, "h08O AUau must give hp_regen_aura >= 0.9");
            assert!(fv(&empty, "fuse:A0S0")[1105] >= 0.8, "h07I AUau must give hp_regen_aura >= 0.8");

            // 경제 스킬: H08V (TR01, 나미 on-attack gold/lumber) fires economy_skill=1.0,
            // while H09A (TR22, 징베 A0P5 is +3.0/s mana regen AHab aura!) must NOT be flagged
            // as economy_skill and instead reports mana_regen_aura > 0.5.
            assert_eq!(fv(&empty, "fuse:TR01")[1107], 1.0, "H08V gold/lumber proc must set economy_skill=1.0");
            assert_eq!(fv(&empty, "fuse:TR22")[1107], 0.0, "H09A A0P5 is mana regen aura, NOT economy_skill");
            assert!(
                fv(&empty, "fuse:TR22")[1101] >= 0.5,
                "H09A A0P5 +3.0/s AHab aura must report mana_regen_aura >= 0.5, got {}",
                fv(&empty, "fuse:TR22")[1101]
            );
            // Finding #13: sellable/trait units must NOT be falsely marked economy_skill!
            let economy_units: Vec<&String> = tables()
                .unit_card_specs
                .iter()
                .filter(|(_, s)| s.economy_skill)
                .map(|(k, _)| k)
                .collect();
            assert!(
                economy_units.iter().any(|u| u.as_str() == "H08V")
                    && economy_units.iter().any(|u| u.as_str() == "H08B")
                    && economy_units.iter().any(|u| u.as_str() == "h0AC"),
                "genuine economy units H08V/H08B/h0AC must be detected; got {economy_units:?}"
            );
            assert!(
                economy_units.len() <= 20,
                "sell/trait Kdt(12) buttons must not pollute economy_skill (got {} units: {economy_units:?})",
                economy_units.len()
            );
            assert_eq!(fv(&empty, "fuse:TR23")[1107], 0.0, "H091 is not an economy unit");
            assert_eq!(fv(&empty, "fuse:TR20")[1107], 0.0, "H09B is not an economy unit");

            // Finding #15: enemy AUau auras (A0Z2/A0Z3) must not enter w3a_meta.life_auras,
            // self-only AOae auras (A1CU/A0I1/A0I5/A0XK/A0Z4/A1BE) must not enter team as_auras,
            // and non-AUau units with uhpr > 0.5 must not falsely get 0.2 in fuse:hp_regen_aura.
            let meta = load_w3a_aura_meta();
            assert!(!meta.life_auras.contains_key("A0Z2"), "enemy A0Z2 must be excluded from life_auras");
            assert!(!meta.life_auras.contains_key("A0Z3"), "enemy A0Z3 must be excluded from life_auras");
            for self_aura in ["A1CU", "A0I1", "A0I5", "A0XK", "A0Z4", "A1BE"] {
                assert!(
                    meta.self_only_auras.contains(self_aura),
                    "self-only AOae/ACac {self_aura} must be classified as self_only_auras"
                );
            }
            // Flat `Ear4=1` ACac (H098 A0AY +20k, h05A A0NL +10k) grants dmg_buff_credit >= 0.35
            // and never pollutes team dmg_auras with 20,000x %.
            let h098_spec = tables()
                .unit_card_specs
                .get("H098")
                .expect("H098 unit_card_spec");
            assert!(
                h098_spec.dmg_buff_credit >= 0.35,
                "H098 flat A0AY must report dmg_buff_credit >= 0.35, got {}",
                h098_spec.dmg_buff_credit
            );
            let h05a_spec = tables()
                .unit_card_specs
                .get("h05A")
                .expect("h05A unit_card_spec");
            assert!(
                h05a_spec.dmg_buff_credit >= 0.35,
                "h05A flat A0NL must report dmg_buff_credit >= 0.35, got {}",
                h05a_spec.dmg_buff_credit
            );
            // Finding #16: non-fuse acquisition actions (`select_wisp:<raw>`, `wildcard_board:<raw>`)
            // score v6_spec on the acquired unit!
            let v_sw_h001 = fv(&empty, "select_wisp:h001");
            assert!(
                v_sw_h001[1111] > 0.0,
                "select_wisp:h001 must score range_norm on slot 1111, got {}",
                v_sw_h001[1111]
            );
            let v_wb_h091 = fv(&empty, "wildcard_board:H091");
            assert!(
                (v_wb_h091[1079] - 50.0 / 60.0).abs() < 1e-12,
                "wildcard_board:H091 must score marginal armor shred (50/60) on slot 1079, got {}",
                v_wb_h091[1079]
            );
            assert!(
                v_wb_h091[1090] > 0.5 && v_wb_h091[1092] > 0.5,
                "wildcard_board:H091 must score AS and DMG aura gains on slots 1090/1092"
            );

            // 공중 & 영웅 경험치: H08U (TR16, 시라호시).
            let v_shirahoshi = fv(&empty, "fuse:TR16");
            assert_eq!(v_shirahoshi[1108], 1.0, "H08U must set is_air=1.0");
            assert_eq!(v_shirahoshi[1110], 1.0, "H08U must set is_hero_xp=1.0");

            // 변신 (`AEme`) 스펙 통합: H09E (TR04) inherits H09D's -60 AHad armor shred!
            assert!(
                (fv(&empty, "fuse:TR04")[1079] - 1.0).abs() < 1e-12,
                "H09E (morphs to H09D) must inherit H09D's -60 AHad shred via AEme union, got {}",
                fv(&empty, "fuse:TR04")[1079]
            );

            // Army-level state summaries:
            let mixed_army = Observation {
                army: vec![
                    "H09B".to_owned(),
                    "H09B".to_owned(),
                    "H097".to_owned(),
                    "H097".to_owned(),
                    "H091".to_owned(),
                    "h001".to_owned(),
                ],
                ..Observation::default()
            };
            // Pure 2x H09B (stun 1.0 each) => 2.0 / 4.0 = 0.5; adding 2x H097 (freeze stun!) raises it further.
            let two_h09b = Observation {
                army: vec!["H09B".to_owned(), "H09B".to_owned()],
                ..Observation::default()
            };
            assert!(
                (fv(&two_h09b, "advance")[1084] - 0.5).abs() < 1e-12,
                "2x H09B stun must be 0.5, got {}",
                fv(&two_h09b, "advance")[1084]
            );
            // 2 copies of H097 share one slow aura => counted once: 1.0 / 3.0.
            let two_h097 = Observation {
                army: vec!["H097".to_owned(), "H097".to_owned()],
                ..Observation::default()
            };
            assert!(
                (fv(&two_h097, "advance")[1085] - 1.0 / 3.0).abs() < 1e-12,
                "2x H097 duplicate slow must count once (1/3), got {}",
                fv(&two_h097, "advance")[1085]
            );
            let v_mixed = fv(&mixed_army, "advance");
            assert!(v_mixed[1084] >= 0.5);
            assert!(v_mixed[1085] >= 1.0 / 3.0);
            assert!(v_mixed[1086] > 0.0 && v_mixed[1086] < 1.0);
            assert!(v_mixed[1087] > 0.0 && v_mixed[1087] < 1.0);
            assert!(v_mixed[1091] > 0.0, "H091 army_as_aura must be > 0");
            assert!(v_mixed[1093] > 0.0, "H091 army_dmg_aura must be > 0");
            assert!(v_mixed[1097] > 0.0, "H097 army_all_dmg_amp must be > 0");
            assert!(v_mixed[1104] > 0.0, "army_mana_users_frac must be > 0");
            assert!(v_mixed[1113] > 0.0, "army_min_speed must be > 0");

            let pure_magic = Observation {
                army: vec!["H097".to_owned()],
                ..Observation::default()
            };
            let v_pm = fv(&pure_magic, "advance");
            assert!((v_pm[1086] - 1.0).abs() < 1e-12);
            assert_eq!(v_pm[1087], 0.0);

            let pure_phys = Observation {
                army: vec!["h001".to_owned()],
                ..Observation::default()
            };
            let v_pp = fv(&pure_phys, "advance");
            assert_eq!(v_pp[1086], 0.0);
            assert!((v_pp[1087] - 1.0).abs() < 1e-12);

            // 3) FeatureRows state/action pass invariant across ALL slots 1079..=1113.
            let state = compute_state_features(&mixed_army);
            for &slot in &v6_action_slots {
                assert_eq!(
                    state.template()[slot],
                    0.0,
                    "action slot {slot} must be 0.0 in state pass template"
                );
            }
            let v6_state_slots = [
                1084, 1085, 1086, 1087, 1089, 1091, 1093, 1095, 1097, 1100, 1102, 1104, 1106, 1109,
                1113,
            ];
            let mut reused = *state.template();
            for action in [
                "advance",
                "fuse:TR23",
                "fuse:TR20",
                "fuse:TR24",
                "fuse:YY11",
                "fuse:IM11",
                "fuse:TR04",
                "select_wisp:h001",
                "wildcard_board:H091",
                "open_wisp",
            ] {
                let row = state.vector(&mixed_army, action);
                for &slot in &v6_state_slots {
                    assert_eq!(row[slot], state.template()[slot]);
                }
                state.fill_action(&mixed_army, action, &mut reused);
                assert_eq!(reused, row, "reused buffer fill_action mismatch for {action}");
            }

            // 4) Leak check: flipping `boss_timeout` must not change any of the 1,114 slots.
            let mut flagged = mixed_army.clone();
            flagged.boss_timeout = !mixed_army.boss_timeout;
            for action in ["advance", "fuse:TR23", "fuse:YY11", "fuse:TR24", "fuse:IM11"] {
                assert_eq!(fv(&mixed_army, action), fv(&flagged, action));
            }
        }

        // 5) Strict-prefix checkpoint upgrade: a v5 (1079-wide) checkpoint loads cleanly with
        //    0.0 padding on slots 1079..=1141.
        let mut v5_ckpt = LinearSoftmaxPolicy::new().checkpoint();
        v5_ckpt.feature_schema.truncate(1079);
        v5_ckpt.weights = vec![0.25; 1079];
        v5_ckpt.dim = 1079;
        v5_ckpt.schema_sha256 = FeatureSchema::new(v5_ckpt.feature_schema.clone()).fingerprint();
        let upgraded = LinearSoftmaxPolicy::from_json(
            &serde_json::to_string(&v5_ckpt).expect("serialize v5 ckpt"),
        )
        .expect("v5 (1079) checkpoint must upgrade cleanly to 1142");
        assert_eq!(upgraded.weights.len(), 1142);
        assert_eq!(&upgraded.weights[0..1079], &[0.25; 1079]);
        assert_eq!(&upgraded.weights[1079..1142], &[0.0; 63]);
    }

    #[test]
    fn v7_endgame_clock_features_work_and_do_not_leak() {
        let schema = FeatureSchema::v28();
        let expected_names = [
            (1114, "state:end_rounds_left"),
            (1115, "state:end_proximity_flag"),
            (1116, "state:end_line_pressure"),
            (1117, "state:end_final_line"),
        ];
        for (idx, name) in expected_names {
            assert_eq!(schema.names[idx], name, "slot {idx} schema name");
        }

        let obs_hard_65 = Observation {
            difficulty: Difficulty::Hard,
            round: 65.0,
            line_count: 40.0,
            ..Observation::default()
        };
        let cap_hard_65 = cap_for(&obs_hard_65);
        assert!(cap_hard_65 > 0.0);
        let line_frac = (40.0 / cap_hard_65).clamp(0.0, 1.0);
        let state = compute_state_features(&obs_hard_65);
        let tmpl = state.template();
        assert!((tmpl[1114] - 1.0 / 16.0).abs() < 1e-12);
        assert_eq!(tmpl[1115], 1.0);
        assert!((tmpl[1116] - line_frac * (1.0 - 1.0 / 16.0)).abs() < 1e-12);
        assert!((tmpl[1117] - line_frac).abs() < 1e-12);

        // State-only invariance across actions and `fill_action`.
        let mut reused = *state.template();
        for action in ["advance", "fuse:A005", "open_wisp"] {
            let row = state.vector(&obs_hard_65, action);
            assert_eq!(&row[1114..1118], &tmpl[1114..1118]);
            state.fill_action(&obs_hard_65, action, &mut reused);
            assert_eq!(reused, row, "reused buffer fill_action mismatch for {action}");
        }

        // Round schedule check across Easy (41), Normal (51), and Hard (66).
        for (diff, rnd, exp_left, exp_prox, exp_final_nonzero) in [
            (Difficulty::Easy, 35.0, 6.0 / 16.0, 1.0, false),
            (Difficulty::Normal, 50.0, 1.0 / 16.0, 1.0, true),
            (Difficulty::Hard, 60.0, 6.0 / 16.0, 1.0, false),
            (Difficulty::Hard, 35.0, 1.0, 0.0, false),
        ] {
            let obs = Observation {
                difficulty: diff,
                round: rnd,
                line_count: 40.0,
                ..Observation::default()
            };
            let v = feature_vector(&obs, &ActionId::from("advance"));
            assert!((v[1114] - exp_left).abs() < 1e-12, "{diff:?} r{rnd}");
            assert_eq!(v[1115], exp_prox, "{diff:?} r{rnd}");
            if exp_final_nonzero {
                assert!(v[1117] > 0.0, "{diff:?} r{rnd}");
            } else {
                assert_eq!(v[1117], 0.0, "{diff:?} r{rnd}");
            }
        }

        // Leak check: flipping `boss_timeout` must not alter any of the 1,118 slots.
        let mut leaked = obs_hard_65.clone();
        leaked.boss_timeout = !obs_hard_65.boss_timeout;
        for action in ["advance", "fuse:A005", "open_wisp"] {
            let aid = ActionId::from(action);
            assert_eq!(
                feature_vector(&obs_hard_65, &aid),
                feature_vector(&leaked, &aid)
            );
        }

        // Strict-prefix upgrade: a v6 (1114-wide) checkpoint upgrades cleanly to 1142.
        let mut v6_ckpt = LinearSoftmaxPolicy::new().checkpoint();
        v6_ckpt.feature_schema.truncate(1114);
        v6_ckpt.weights = vec![0.125; 1114];
        v6_ckpt.dim = 1114;
        v6_ckpt.schema_sha256 = FeatureSchema::new(v6_ckpt.feature_schema.clone()).fingerprint();
        let upgraded = LinearSoftmaxPolicy::from_json(
            &serde_json::to_string(&v6_ckpt).expect("serialize v6 ckpt"),
        )
        .expect("v6 (1114) checkpoint must upgrade cleanly to 1142");
        assert_eq!(upgraded.weights.len(), 1142);
        assert_eq!(&upgraded.weights[0..1114], &[0.125; 1114]);
        assert_eq!(&upgraded.weights[1114..1142], &[0.0; 28]);
    }

    #[test]
    fn v8_wave4_features_separate_all_new_actions_and_do_not_leak() {
        let schema = FeatureSchema::v28();
        let expected_names = [
            (1118, "state:dig_stack"),
            (1119, "state:active_items_count"),
            (1120, "state:kc_mana"),
            (1121, "state:hero_aj"),
            (1122, "state:lab_upgrades_frac"),
            (1123, "state:wave4_item_flags_frac"),
            (1124, "state:lucky_token_count"),
            (1125, "action:kind:combine_token"),
            (1126, "action:kind:lumber_gamble"),
            (1127, "action:kind:convert_dig"),
            (1128, "action:kind:bundle_gold"),
            (1129, "action:kind:use_item"),
            (1130, "use_item:item_kind"),
            (1131, "research:lab_ra"),
            (1132, "research:lab_fc"),
            (1133, "research:lab_gb"),
            (1134, "research:lab_pt"),
            (1135, "trait:vegapunk_a14q"),
            (1136, "trait:vegapunk_a14r"),
            (1137, "trait:vegapunk_a14u"),
            (1138, "trait:clone_a0fo"),
            (1139, "trait:clone_a114"),
            (1140, "kc_cast:mana_cost_norm"),
            (1141, "kc_cast:mana_affordable"),
        ];
        assert_eq!(expected_names.len(), 24);
        for (idx, name) in expected_names {
            assert_eq!(schema.names[idx], name, "slot {idx} schema name");
        }

        // Strict-prefix upgrade from v7 (1118-wide) checkpoint.
        let mut v7_ckpt = LinearSoftmaxPolicy::new().checkpoint();
        v7_ckpt.feature_schema.truncate(1118);
        v7_ckpt.weights = vec![0.375; 1118];
        v7_ckpt.dim = 1118;
        v7_ckpt.schema_sha256 = FeatureSchema::new(v7_ckpt.feature_schema.clone()).fingerprint();
        let upgraded = LinearSoftmaxPolicy::from_json(
            &serde_json::to_string(&v7_ckpt).expect("serialize v7 ckpt"),
        )
        .expect("v7 (1118) checkpoint must upgrade cleanly to 1142");
        assert_eq!(upgraded.weights.len(), 1142);
        assert_eq!(&upgraded.weights[0..1118], &[0.375; 1118]);
        assert_eq!(&upgraded.weights[1118..1142], &[0.0; 24]);

        let obs = Observation {
            dig_stack: 5.0,
            active_items_count: 3.0,
            kc_mana: 450.0,
            hero_aj: 2.0,
            upgrades: [("Rhra".to_owned(), 1), ("Rhpt".to_owned(), 1)]
                .into_iter()
                .collect(),
            item_flags: vec!["AI05".to_owned(), "AI09".to_owned(), "AI16".to_owned()],
            army: vec!["h06G".to_owned(); 3],
            ..rich_observation()
        };

        // State slots 1118..1125 reflect Wave-4 state and stay invariant across actions.
        let state = compute_state_features(&obs);
        let tmpl = state.template();
        assert!((tmpl[1118] - 0.5).abs() < 1e-12);
        assert!((tmpl[1119] - 0.6).abs() < 1e-12);
        assert!((tmpl[1120] - 0.045).abs() < 1e-12);
        assert!((tmpl[1121] - 0.5).abs() < 1e-12);
        assert!((tmpl[1122] - 0.5).abs() < 1e-12);
        assert!((tmpl[1123] - 3.0 / 18.0).abs() < 1e-12);
        assert!((tmpl[1124] - 0.5).abs() < 1e-12);
        for (offset, &val) in tmpl[1125..1142].iter().enumerate() {
            let slot = 1125 + offset;
            assert_eq!(val, 0.0, "action slot {slot} must be 0 in state template");
        }

        // Action costs for Lab research and Vegapunk traits.
        assert_eq!(action_cost("research:Rhra", &obs), (15_000.0, 1.0));
        assert_eq!(action_cost("research:Rhfc", &obs), (15_000.0, 2.0));
        assert_eq!(action_cost("research:Rhgb", &obs), (25_000.0, 2.0));
        assert_eq!(action_cost("research:Rhpt", &obs), (25_000.0, 3.0));
        assert_eq!(action_cost("trait:A14Q@1", &obs), (0.0, 14.0));
        assert_eq!(action_cost("trait:A14R@1", &obs), (0.0, 14.0));

        // Pairwise separation across ALL Wave-4 actions and `fill_action` consistency.
        let wave4_actions = [
            "combine_token",
            "lumber_gamble",
            "convert_dig",
            "bundle_gold",
            "use_item:AI11",
            "use_item:AI12",
            "use_item:AI16",
            "use_item:AI17",
            "use_item:AI21",
            "research:Rhra",
            "research:Rhfc",
            "research:Rhgb",
            "research:Rhpt",
            "trait:A14Q@1",
            "trait:A14R@1",
            "trait:A14U@1",
            "trait:A0FO@1",
            "trait:A114@1",
            "kc_cast:A0UY",
            "kc_cast:A082",
            "kc_cast:A081:0.0:0.0",
            "kc_cast:A07W:0.0:0.0",
            "kc_cast:A07U:0.0:0.0",
            "kc_cast:A095:0.0:0.0",
            "kc_cast:A07T:0.0:0.0",
            "kc_cast:A0BZ:0.0:0.0",
            "kc_cast:A07X:0.0:0.0",
            "alchemy:1",
        ];
        let mut rows = Vec::with_capacity(wave4_actions.len());
        let mut reused = *state.template();
        for &action in &wave4_actions {
            let row = state.vector(&obs, action);
            assert_eq!(&row[1118..1125], &tmpl[1118..1125], "state slots changed for {action}");
            state.fill_action(&obs, action, &mut reused);
            assert_eq!(reused, row, "fill_action mismatch for {action}");
            rows.push(row);
        }
        for i in 0..wave4_actions.len() {
            for j in (i + 1)..wave4_actions.len() {
                assert_ne!(
                    rows[i], rows[j],
                    "Wave-4 actions `{}` and `{}` collapsed to identical feature vectors",
                    wave4_actions[i], wave4_actions[j]
                );
            }
        }

        // Prefix 0..1118 invariance when Wave-4-only scalars (`dig_stack`, `active_items_count`,
        // `kc_mana`) vary.
        let mut obs_w4_scalars = rich_observation();
        obs_w4_scalars.dig_stack = 9.0;
        obs_w4_scalars.active_items_count = 4.0;
        obs_w4_scalars.kc_mana = 1234.0;
        let base_rich = rich_observation();
        for action in [
            "advance",
            "combine_token",
            "research:Rhra",
            "trait:A14Q@1",
            "kc_cast:A095:0.0:0.0",
        ] {
            let v_a = fv(&base_rich, action);
            let v_b = fv(&obs_w4_scalars, action);
            assert_eq!(
                &v_a[..1118],
                &v_b[..1118],
                "slots 0..1118 must be bit-identical for {action} when Wave-4 non-cost scalars change"
            );
        }
        // Varying `hero_aj` preserves `0..1118` for all actions except `trait:A14Q`/`A14R`'s own
        // `action:wood_cost` slot (96), which scales as `7 * hero_aj.max(1) / 20`.
        let mut obs_aj = base_rich.clone();
        obs_aj.hero_aj = 3.0;
        for action in ["advance", "combine_token", "research:Rhra", "kc_cast:A095:0.0:0.0"] {
            assert_eq!(&fv(&base_rich, action)[..1118], &fv(&obs_aj, action)[..1118]);
        }
        let v_a14q_base = fv(&base_rich, "trait:A14Q@1");
        let v_a14q_aj = fv(&obs_aj, "trait:A14Q@1");
        assert!((v_a14q_base[96] - 0.35).abs() < 1e-12);
        assert!((v_a14q_aj[96] - 1.05).abs() < 1e-12);
        for slot in (0..1118).filter(|&s| s != 96) {
            assert_eq!(v_a14q_base[slot], v_a14q_aj[slot], "slot {slot} changed on hero_aj");
        }

        // Zero leakage: flipping boss_timeout / boss_hp_left / boss_auto_damage / boss_proc_damage
        // must not change any of the 1,142 slots.
        let mut leaked = obs.clone();
        leaked.boss_timeout = !obs.boss_timeout;
        leaked.boss_hp_left = Some(999_999.0);
        leaked.boss_auto_damage = 12_345.0;
        leaked.boss_proc_damage = 67_890.0;
        for &action in &wave4_actions {
            assert_eq!(
                fv(&obs, action),
                fv(&leaked, action),
                "hidden diagnostic leaked into {action}"
            );
        }
    }
}
