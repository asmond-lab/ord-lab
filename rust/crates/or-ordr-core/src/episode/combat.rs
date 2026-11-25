//! The round simulator: the tick's constants, `advance`/`run_round`, [`RoundCombat`]'s tick,
//! the a11y phase machine, the boss reward, and proc damage. Its spell half lives in
//! `spell_bridge` so the layer seam reads as one file.

use super::*;

// ---------------------------------------------------------------------------

/// The map's `.5` second clocks, none of which is a cast clock.
///
/// * `Tk` is the spawn countdown: `:28078` `set Tk=35` (or `1` on a boss round), consumed by
///   `l0o` at `:58286` `set Tk=Tk-1` and stopped at `:58279` `if Tk==0 then`.
/// * `Rk` is the round clock: `:16553` `call TriggerRegisterTimerEvent(Rk,.5,true)` runs
///   `jH`, bound at `:79521` `set jH=function n0o`; `n0o` (`:29287`) evaluates the line limit and
///   spends a death credit at `:29318` `set wp[v0o]=wp[v0o]-1`. It never fires a spell event.
/// * the evolution fade is the unrelated `.02` timer (`:49403`).
///
/// Casts are not timer-driven at all. The script registers one SPELL_EFFECT handler
/// (`:85466` `call TriggerRegisterAnyUnitEventBJ(mdt,EVENT_PLAYER_UNIT_SPELL_EFFECT)`, condition
/// `Yb`, bound at `:79185` `set Yb=function gdt`) and `gdt` (`:53120`) dispatches by ability id at
/// :53121 `call TriggerEvaluate(LoadTriggerHandle(RF,12,GetSpellAbilityId()))`. The landing time
/// (`acas` + `ucpt`) and the cooldown (`acdn`) come from `war3map.w3a`/`war3map.w3u` plus the
/// engine's own cast timeline, so no map timer can advance a pending cast. That engine timeline is
/// why `env::apply_action_with` refuses `wait`.
pub(crate) const SPAWN_TICK: f64 = 0.5;
pub(crate) const CHECK_DELAY: f64 = 0.5;
// w3u H0AZ usma=7
pub(crate) const HIGH_STOCK: i64 = 7;
// w3u H0AZ usrg=9
pub(crate) const HIGH_RESTOCK: f64 = 9.0;
// w3u H0AZ ugol=500
pub(crate) const HIGH_COST: i64 = 500;
pub(crate) const HIGH_CAP: i64 = 35_000;
// w3u h06F usrg=11
pub(crate) const CHEAP_RESTOCK: f64 = 11.0;
// w3u h06F ugol=10
pub(crate) const CHEAP_COST: i64 = 10;

pub(crate) const DC: (f64, f64) = (-4960.0, 5632.0);
pub(crate) const LC: (f64, f64) = (-4992.0, 3456.0);
pub(crate) const AC: (f64, f64) = (-2560.0, 3456.0);
pub(crate) const VC: (f64, f64) = (-2560.0, 5632.0);

pub(crate) fn loop_segments() -> [((f64, f64), (f64, f64)); 4] {
    [(DC, LC), (LC, AC), (AC, VC), (VC, DC)]
}

pub(crate) fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The `ATTACK_TYPE_*` constant a handler passed (`ConvertAttackType(n)`, common.j order).
pub(crate) fn spell_attack_kind(attack: i32) -> Option<crate::misc::AttackKind> {
    use crate::misc::AttackKind;
    Some(match attack {
        0 => AttackKind::Spells,
        1 => AttackKind::Normal,
        2 => AttackKind::Pierce,
        3 => AttackKind::Siege,
        4 => AttackKind::Magic,
        5 => AttackKind::Chaos,
        6 => AttackKind::Hero,
        _ => return None,
    })
}

/// `DAMAGE_TYPE_NORMAL` (`ConvertDamageType(4)`): the one damage type armour reduces. Hive "WC3's
/// Damage System": "Normal Physical ... takes Defense Value into account"; enhanced, universal
/// and magical damage types ignore it (Liquipedia "Damage Calculation" agrees for universal and
/// magic). FOUNDATION checkpoint 15.
pub(crate) const SPELL_DAMAGE_TYPE_NORMAL: i32 = 4;

/// FOUNDATION checkpoint 37: the `Aegr` row a JASS attack type takes - the same mapping the stage
/// body uses (`spell_damage`'s stage branch), so a lane row carrying `A04Q` is scaled by the same
/// `Def1`/`Def5` columns (base ability text: "damage taken from Piercing attacks ... and spells and
/// Magic attacks").
pub(crate) fn spell_incoming(attack: i32) -> crate::story::IncomingAttack {
    match spell_attack_kind(attack) {
        Some(crate::misc::AttackKind::Spells | crate::misc::AttackKind::Magic) => crate::story::IncomingAttack::Magic,
        Some(crate::misc::AttackKind::Pierce) => crate::story::IncomingAttack::Piercing,
        _ => crate::story::IncomingAttack::Other,
    }
}

/// FOUNDATION checkpoint 51: whether an army body's own ability hit can land on a body of `target_raw`.
///
/// The question is the script's own `atar` check ([`crate::spell::targets_allow_parts`]) asked over
/// object data instead of a [`crate::spell::WorldUnit`]: the target's `utar` words and `utyp` classes
/// ([`MapData::spell_classes`]) and its relation to the army. Both bodies an army body can strike -
/// the `Player(6)` lane line and the `Player(5)` stage - are enemies of `Player(0)` and alive; a word a
/// row writes that the categorised check does not know is refused (`false`), not guessed.
pub(crate) fn army_ability_allows(map: &MapData, hit: &ArmyAbilityHit, target_raw: &str) -> bool {
    let classes = map.spell_classes(target_raw);
    let targ: BTreeSet<&str> = classes
        .iter()
        .filter_map(|class| class.strip_prefix("targ:"))
        .collect();
    crate::spell::targets_allow_parts(&hit.targets, &targ, &classes, "enemy", true)
        .unwrap_or(false)
}

/// Triggered damage before the target's own damage-taken modifiers: the attack type against the
/// defence type (`DamageBonus*`), then armour when the damage type is `DAMAGE_TYPE_NORMAL`.
pub(crate) fn spell_damage(map: &MapData, amount: f32, attack: i32, damage: i32, target_raw: &str, armor: f64) -> f64 {
    let bonus = match (spell_attack_kind(attack), map.defense_kind(target_raw)) {
        (Some(kind), Some(defense)) => map.misc.damage_bonus(kind, defense),
        _ => 1.0,
    };
    let reduce = if damage == SPELL_DAMAGE_TYPE_NORMAL {
        crate::misc::armor_multiplier_with(armor, map.misc.defense_armor())
    } else {
        1.0
    };
    f64::from(amount) * bonus * reduce
}

/// One tick of the engine's own attack target step for a lane attacker (checkpoint 56).
///
/// The engine picks a target inside the unit's **acquisition** range (`uacq`) and attacks it from
/// inside its **attack** range (`ua1r`); when the acquisition range is the wider of the two it walks
/// the unit towards the target until the attack range covers it
/// (`engine-external:jassdoc-acquire-range`: "When acquisition range is greater than attack range,
/// the unit will attempt to move towards acquired targets, and then attack";
/// `engine-external:helper-uniteditor` names the same rule).
///
/// The port's lane model had only the second number: it took the nearest row and required it inside
/// `ua1r`, so a body whose `uacq` is wider never engaged a row between the two, and a body whose
/// `uacq` is narrower engaged rows the engine never gives it. This function is that whole step:
/// nearest row, the acquisition test, the walk `speed * dt` when the row is between the two, and the
/// attack on the tick the walk arrives.
///
/// `LaneStep.position` is the attacker's own point after the walk, which the round keeps per unit
/// ([`RoundCombat::bpos`]): the row's own point is the target, and the attacker stops `ua1r` short of
/// it, which is exactly the `canReach` boundary the engine's chase ends on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LaneStep {
    /// The row to attack this tick, `None` when the walk has not arrived.
    pub target: Option<usize>,
    /// The attacker's point after this tick's walk, `None` when it stood still.
    pub position: Option<(f64, f64)>,
}

pub(crate) fn lane_acquire(
    me: (f64, f64),
    rows: &[(f64, f64)],
    attack_range: f64,
    acquire_range: f64,
    speed: f64,
    dt: f64,
) -> LaneStep {
    // A body with no attack range has no engagement radius: the lane model reads `rng` as the
    // distance a swing needs, and a zero there is what the pre-checkpoint reading skipped on. It
    // must not turn into a walk to contact, or a story attacker (whose fixture sets `rng` 0 to keep
    // it out of the lane) would march down the lane instead of sailing for the stage.
    if attack_range <= 0.0 {
        return LaneStep { target: None, position: None };
    }
    let mut best: Option<(usize, f64)> = None;
    for (index, point) in rows.iter().enumerate() {
        let d = dist(me, *point);
        if best.is_none_or(|(_, best_d)| d < best_d) {
            best = Some((index, d));
        }
    }
    let Some((index, d)) = best else {
        return LaneStep { target: None, position: None };
    };
    if d > acquire_range {
        return LaneStep { target: None, position: None };
    }
    if d <= attack_range || d <= 0.0 {
        return LaneStep { target: Some(index), position: None };
    }
    let step = (speed * dt).min(d - attack_range);
    let point = rows[index];
    let moved = (me.0 + (point.0 - me.0) * step / d, me.1 + (point.1 - me.1) * step / d);
    let arrived = d - step <= attack_range + 1e-6;
    LaneStep {
        target: Some(index).filter(|_| arrived),
        position: Some(moved).filter(|_| step > 0.0),
    }
}

/// `episode.pos_at`.
pub fn pos_at(distance: f64) -> (f64, f64) {
    let segments = loop_segments();
    let perimeter: f64 = segments.iter().map(|(a, b)| dist(*a, *b)).sum();
    let mut s = distance % perimeter;
    for (a, b) in segments {
        let length = dist(a, b);
        if s <= length {
            let t = s / length;
            return (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        }
        s -= length;
    }
    DC
}

/// `EpisodeEnv._advance`: one whole round, then the round-end bookkeeping.
pub fn advance(state: &mut EpisodeState) {
    run_round(state);
    advance_end(state);
}

/// `RoundCombat` constructor + `advance_to(inf)` + `finish()` (round step mode).
pub fn run_round(state: &mut EpisodeState) {
    state.combat_log.clear();
    state.boss_damage_split = (0.0, 0.0);
    // `qfo` (`:66157`, round-start handler): `elseif Hfo==15 then` grants `R00G` to every player and
    // announces "깅 제압 미션 활성화" (`:66166-:66171`). `Dk` is the round about to be played, so the
    // 깅 ticket `H0AU` (w3u `ureq=R00G`) becomes purchasable from round 15 on.
    if state.round == 15 {
        state.mission_techs.insert("R00G".to_owned());
    }
    // `Sj`'s timer (`:77155`/`:77152`) runs on the map clock, so a round either finishes the
    // 포네그리프 channel or charges it. `Aao` (`:6060-:6078`) is the completion body.
    if state.ponegryph_in_progress {
        let round_seconds = f64::from(state.config.round_seconds(state.round));
        state.ponegryph_seconds_left -= round_seconds;
        if state.ponegryph_seconds_left <= 0.0 {
            crate::env::finish_glyph_channel(state);
        }
    }
    let mut combat = RoundCombat::new(state);
    combat.advance_to(state, f64::INFINITY);
    combat.finish(state);
}

/// One resumable combat round: `episode.RoundCombat`.
///
/// The constructor binds the army, resources and line by reference (Python shares those
/// containers live); every scalar the oracle only writes back in `finish()` is kept here until
/// then, so an event-mode observation between decisions sees exactly the oracle's values.
#[derive(Debug, Clone)]
pub(crate) struct ActiveAuraExtent {
    pub extent: DataAuraExtent,
    pub radius: f64,
    /// `None` = player item aura (`y[0]` at `LC`);
    /// `Some((army_index, uid, home_pos))` = army unit carrier (`army_index` is always unique even
    /// if lazy `uid == 0` has not yet been assigned via `assign_ids`).
    pub carrier: Option<(usize, UnitId, (f64, f64))>,
    /// Whether this carrier is currently stationed at `Oc` (zone isolation under `autonomous`).
    pub carrier_at_oc: bool,
}

#[derive(Debug, Clone)]
pub struct RoundCombat {
    pub(crate) map: &'static MapData,
    pub r: u32,
    pub(crate) difficulty: Difficulty,
    pub(crate) dt: f64,
    pub(crate) length: f64,
    /// Next tick time (the tick grid is t = 0, dt, 2dt, ...).
    pub t: f64,
    /// Latest advance_to target; targets may not go backwards.
    pub requested: f64,
    pub loop_done: bool,
    pub(crate) finished: bool,
    pub(crate) spawns: Vec<(String, f64, f64, i64)>,
    pub(crate) next_spawn: f64,
    pub(crate) spawn_i: usize,
    pub(crate) boss_raw: Option<String>,
    /// The boss's full health for this round, kept so `finish()` can report the remaining fraction
    /// instead of a raw HP number the learner has no table for.
    pub(crate) boss_max_hp: f64,
    pub(crate) check_t: f64,
    pub(crate) checked: bool,
    pub(crate) cap_t: f64,
    pub(crate) auto_shop: bool,
    pub(crate) multi_cache: BTreeMap<String, (i64, f64)>,
    pub(crate) auras: Vec<(String, DataAura)>,
    pub(crate) aura_extents: Vec<ActiveAuraExtent>,
    pub(crate) aura_dirty: bool,
    pub(crate) ub: BTreeMap<String, f64>,
    pub(crate) ub_as: BTreeMap<String, f64>,
    pub(crate) bpos: BTreeMap<UnitId, (f64, f64)>,
    pub(crate) max_count: i64,
    pub(crate) deaths: i64,
    pub(crate) deaths_lost: i64,
    pub(crate) lost: bool,
    pub(crate) high: i64,
    pub(crate) high_t: f64,
    pub(crate) high_won: i64,
    pub(crate) cheap: i64,
    pub(crate) cheap_t: f64,
    pub(crate) graduated: bool,
    pub(crate) have_r00h: bool,
    pub researched: i64,
    pub(crate) boss_timeout: bool,
    /// Game time at the round start, for the evolution timer's decision-point advances.
    pub round_game_t0: f64,
    /// `self.story_need` (`ordr/episode.py:2095`): the cited walk to the stage, snapshotted at round
    /// start from the slowest positive `umvs`. `None` when the track is not `cited-route` or no unit
    /// is mobile; the story phase then never engages.
    pub(crate) story_need: Option<f64>,
    /// Per-unit Story walk progress (parallel to `state.army.units`, under `autonomous`).
    pub(crate) unit_story_travel: Vec<f64>,
    /// Per-unit remaining return walk from `Oc` to `LC` (parallel to `state.army.units`).
    pub(crate) unit_story_return: Vec<f64>,
    /// Per-unit remaining return flight from hidden raid (parallel to `state.army.units`).
    pub(crate) unit_hidden_return: Vec<f64>,
    /// Whether each army unit is currently stationed at `Oc` (parallel to `state.army.units`).
    pub(crate) unit_at_oc: Vec<bool>,
    /// Per-tick flag set when `army_index` acted (chased or swung) on the lane.
    pub(crate) lane_acted: Vec<bool>,
    /// Tracks external `state.story_travel` mutations between `RoundCombat::new` and `tick()`.
    pub(crate) last_state_story_travel: f64,
    /// `mv[r]` for this round - the lane body's own raw, borrowed from the map table once at round
    /// start. Every attack site used to re-create it as a `String` (`map.round_unit(r)`) per hit,
    /// which is a heap allocation on the tick's hottest path for a value fixed for the whole round.
    pub(crate) lane_raw: &'static str,
    /// `FidelityConfig.trait_effect_track`, parsed once here instead of on every tick.
    pub(crate) trait_track: TraitTrack,
    /// Per-tick scratch (one allocation per round, not one per tick): the lane walk's
    /// `(scale, spell stun)` row.
    pub(crate) scales: Vec<(f64, bool)>,
    /// Per-tick scratch: every lane row's point (`pos_at`), read by the chase and acquisition
    /// steps.
    pub(crate) row_positions: Vec<(f64, f64)>,
    /// Per-tick scratch: every lane row's distance to `LC`.
    pub(crate) ds: Vec<f64>,
    /// Story-phase `WorldUnit` snapshot cache (`spell_world(state, None, ...)`), valid inside one
    /// tick's story loop while no `spell_apply` effect or `spell_user_data` write has occurred.
    pub(crate) story_world_caching: bool,
    pub(crate) story_world_valid: bool,
    pub(crate) story_world_at: f64,
    pub(crate) story_world_cache: Vec<crate::spell::WorldUnit>,
    pub(crate) attack_world_scratch: Vec<crate::spell::WorldUnit>,
    pub(crate) lane_armors_valid: bool,
    pub(crate) lane_armors_at: f64,
    pub(crate) lane_armors_cache: Vec<f64>,
    pub(crate) techs_synced: bool,
}

impl RoundCombat {
    /// `episode.RoundCombat.__init__` for the subset the compat profile reaches.
    pub fn new(state: &mut EpisodeState) -> Self {
        let map = state.map;
        let r = state.round;
        let difficulty = state.config.difficulty;
        let dt = state.config.dt;
        let length = f64::from(state.config.round_seconds(r));
        let spawns = match map.round_spawn_units_for(r, difficulty, state.config.profile == "autonomous") {
            Ok(spawns) => spawns,
            Err(error) => panic!("round {r} spawns: {error}"),
        };
        let n_spawn = spawns.len();
        let boss_raw = if (r <= 50 && r.is_multiple_of(10)) || (r > 50 && r.is_multiple_of(5)) {
            map.boss_ids.get(&r).cloned()
        } else {
            None
        };
        let check_t = SPAWN_TICK * (n_spawn as f64 + 1.0) + CHECK_DELAY;
        let auto_research = state.config.auto_research;
        let auto_shop = state.config.auto_shop;
        let mut researched = state.researched;
        if auto_research {
            researched += buy_upgrades(state);
        }
        // `self.story_need = story_walk_seconds(army) if story_track == 'cited-route' else None`
        // (`ordr/episode.py:2095`). The walk is measured at round start against the army that exists
        // then, exactly like the oracle (units bought mid-round are not retro-charged).
        let story_need = if state.config.story_track == "cited-route" {
            state.story_walk_seconds()
        } else {
            None
        };
        for attacker in &mut state.army.units {
            attacker.ready = 0.0;
            // The round clock `t` restarts at zero, so rebase an outstanding stun onto it rather than
            // dropping it: `remaining` is the duration the buff still owes, and a cast made between
            // rounds has to hold into this one. `ready` is reset, because it is the round's own
            // cooldown grid; a stun is a duration the map applied and is not.
            let remaining = attacker.stun.remaining(attacker.stun.now());
            attacker.stun = crate::lane::Stun::at(0.0);
            attacker.stun.apply(remaining);
        }
        let multi_cache: BTreeMap<String, (i64, f64)> = state
            .army
            .units
            .iter()
            .map(|unit| {
                (
                    unit.raw.clone(),
                    map.multis.get(&unit.raw).copied().unwrap_or((0, 0.0)),
                )
            })
            .collect();
        let lane_raw = map.round_unit(r).unwrap_or_default();
        let trait_track =
            parse_trait_track(&state.config.trait_effect_track).unwrap_or(TraitTrack::Verified);
        state.army_live_pos.clear();
        let armed_init = state.config.profile == "autonomous";
        let n_units = state.army.units.len();
        let mut unit_story_travel = vec![0.0; n_units];
        let mut unit_story_return = vec![0.0; n_units];
        let mut unit_hidden_return = vec![0.0; n_units];
        let mut unit_at_oc = vec![false; n_units];
        let lane_acted = vec![false; n_units];
        if armed_init {
            let max_saved = state
                .unit_story_travel
                .values()
                .copied()
                .fold(0.0f64, f64::max);
            let external_seed =
                state.unit_story_travel.is_empty() || state.story_travel > max_saved + 1e-6;
            let stage_open =
                state.story_enabled() && state.story_stage < 14 && state.story_pending < 0;
            for (i, u) in state.army.units.iter().enumerate() {
                let paused = state.ponegryph_in_progress
                    && state
                        .ponegryph_decoder_uid
                        .is_some_and(|d| d != 0 && d == u.uid);
                let eligible = !u.has_ability("A0TJ")
                    && !paused
                    && !state.hidden_air_raid.contains(&u.uid)
                    && map.unit_is_armed(&u.raw)
                    && map.umvs_or(&u.raw, 0.0) > 0.0;
                let travel = if !eligible {
                    0.0
                } else if external_seed || u.uid == 0 {
                    state.story_travel
                } else {
                    state.unit_story_travel.get(&u.uid).copied().unwrap_or(0.0)
                };
                let ret = if u.uid != 0 {
                    state.unit_story_return.get(&u.uid).copied().unwrap_or(0.0)
                } else {
                    0.0
                };
                let hret = if u.uid != 0 {
                    state.hidden_return_until.get(&u.uid).copied().unwrap_or(0.0)
                } else {
                    0.0
                };
                let at_oc = eligible
                    && stage_open
                    && ret <= 1e-9
                    && hret <= 1e-9
                    && story_need.is_some_and(|need| travel + 1e-9 >= need);
                unit_story_travel[i] = travel;
                unit_story_return[i] = ret;
                unit_hidden_return[i] = hret;
                unit_at_oc[i] = at_oc;
                if u.uid != 0 && external_seed && travel > 0.0 {
                    state.unit_story_travel.insert(u.uid, travel);
                }
            }
        }
        let last_state_story_travel = state.story_travel;
        let mut combat = Self {
            map,
            r,
            difficulty,
            dt,
            length,
            t: 0.0,
            requested: 0.0,
            loop_done: false,
            finished: false,
            spawns,
            next_spawn: SPAWN_TICK,
            spawn_i: 0,
            boss_raw,
            check_t,
            checked: false,
            cap_t: 0.0,
            auto_shop,
            multi_cache,
            auras: Vec::new(),
            aura_extents: Vec::new(),
            aura_dirty: true,
            ub: BTreeMap::new(),
            ub_as: BTreeMap::new(),
            bpos: BTreeMap::new(),
            max_count: state.max_count,
            deaths: state.deaths,
            deaths_lost: state.deaths_lost,
            lost: state.lost,
            high: state.high,
            high_t: state.high_t,
            high_won: state.high_won,
            cheap: state.cheap,
            cheap_t: state.cheap_t,
            graduated: state.graduated,
            have_r00h: state.have_r00h,
            researched,
            boss_timeout: state.boss_timeout,
            boss_max_hp: 0.0,
            round_game_t0: state.game_time,
            story_need,
            unit_story_travel,
            unit_story_return,
            unit_hidden_return,
            unit_at_oc,
            lane_acted,
            last_state_story_travel,
            lane_raw,
            trait_track,
            scales: Vec::new(),
            row_positions: Vec::new(),
            ds: Vec::new(),
            story_world_caching: false,
            story_world_valid: false,
            story_world_at: f64::NAN,
            story_world_cache: Vec::new(),
            attack_world_scratch: Vec::new(),
            lane_armors_valid: false,
            lane_armors_at: f64::NAN,
            lane_armors_cache: Vec::new(),
            techs_synced: false,
        };
        // Python is `if not (self.t < self.length)`. The NaN guard keeps that exact
        // three-valued behaviour while making the comparison explicit.
        if combat.t.is_nan() || combat.t >= combat.length {
            combat.loop_done = true;
        }
        combat
    }

    /// `advance_to`: run every remaining tick whose tick time is below min(t_stop, length).
    pub fn advance_to(&mut self, state: &mut EpisodeState, t_stop: f64) {
        if self.finished {
            panic!("round already finished");
        }
        if t_stop < self.requested {
            panic!("cannot advance backwards: {t_stop} < {}", self.requested);
        }
        self.requested = t_stop;
        self.techs_synced = false;
        while !self.loop_done && self.t < t_stop {
            if self.tick(state) {
                self.loop_done = true;
                break;
            }
            // Python: `if not (self.t < self.length)`. NaN counts as reached, like Python.
            if self.t.is_nan() || self.t >= self.length {
                self.loop_done = true;
            }
        }
    }

    /// Friendly `AOae`/`ACac` bonuses `(flat_damage, damage_pct, attack_speed)` covering attacker
    /// `(army_index, attacker_pos)` from `self.aura_extents`, honoring `targets_enemies`,
    /// `self_only`, `not_self`, carrier live position, and deduplicating by ability id (WC3
    /// non-stacking rule, deduplicated by WC3 `abuf` across army/item auras and `spell_auras`).
    fn friendly_aura_bonuses(
        &self,
        state: &EpisodeState,
        now: f64,
        army_index: usize,
        attacker_pos: (f64, f64),
        attacker_at_oc: bool,
    ) -> (f64, f64, f64) {
        if self.aura_extents.is_empty() && state.spell_auras.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        #[derive(Clone, Copy)]
        struct FriendlyAuraVal {
            flat_damage: f64,
            damage_taken: f64,
            attack_speed: f64,
        }
        let mut seen: Vec<(i64, FriendlyAuraVal)> = Vec::new();
        let mut record_max = |buff_key: i64, val: FriendlyAuraVal| {
            let mag = val.flat_damage.abs() + val.damage_taken.abs() + val.attack_speed.abs();
            if let Some(slot) = seen.iter_mut().find(|(id, _)| *id == buff_key) {
                let prev = slot.1.flat_damage.abs()
                    + slot.1.damage_taken.abs()
                    + slot.1.attack_speed.abs();
                if mag > prev {
                    slot.1 = val;
                }
            } else {
                seen.push((buff_key, val));
            }
        };
        for entry in &self.aura_extents {
            let ext = entry.extent;
            if ext.targets_enemies {
                continue;
            }
            if entry.carrier.is_some() && entry.carrier_at_oc != attacker_at_oc {
                continue;
            }
            let same_carrier = entry.carrier.map(|(idx, _, _)| idx) == Some(army_index);
            if ext.self_only && !same_carrier {
                continue;
            }
            if ext.not_self && same_carrier {
                continue;
            }
            if !ext.self_only {
                let cpos = match entry.carrier {
                    Some((_, cuid, home)) => {
                        if entry.carrier_at_oc {
                            crate::story::STORY_OC_CENTER
                        } else if cuid != 0 {
                            self.bpos.get(&cuid).copied().unwrap_or(home)
                        } else {
                            home
                        }
                    }
                    None => {
                        if attacker_at_oc {
                            crate::story::STORY_OC_CENTER
                        } else {
                            LC
                        }
                    }
                };
                if dist(attacker_pos, cpos) > entry.radius {
                    continue;
                }
            }
            let buff_key = if ext.buff != 0 {
                i64::from(ext.buff)
            } else {
                0
            };
            record_max(
                buff_key,
                FriendlyAuraVal {
                    flat_damage: ext.flat_damage,
                    damage_taken: ext.damage_taken,
                    attack_speed: ext.attack_speed,
                },
            );
        }
        for (&dummy_id, aura) in &state.spell_auras {
            if (aura.damage > 0.0 || aura.attack_speed > 0.0)
                && aura.covers(attacker_pos.0, attacker_pos.1, now)
            {
                let buff_key = if aura.buff != 0 {
                    i64::from(aura.buff)
                } else {
                    -1 - (dummy_id as i64)
                };
                record_max(
                    buff_key,
                    FriendlyAuraVal {
                        flat_damage: 0.0,
                        damage_taken: aura.damage,
                        attack_speed: aura.attack_speed,
                    },
                );
            }
        }
        let mut flat = 0.0;
        let mut dmg = 0.0;
        let mut aspd = 0.0;
        for (_, val) in seen {
            flat += val.flat_damage;
            dmg += val.damage_taken;
            aspd += val.attack_speed;
        }
        (flat, dmg, aspd)
    }

    /// Everything a lane body's death runs once it has left `state.line` (FOUNDATION checkpoint 12
    /// moved this out of the attack loop unchanged so the `A11Y` blast shares it): the evolution
    /// clock, the boss payout, the kill-gold roll and `p0o`.
    pub(crate) fn lane_row_died(&mut self, state: &mut EpisodeState, dead: &LaneRow, t: f64) {
        self.have_r00h |= on_lane_row_died(state, dead, self.r, self.round_game_t0 + t);
    }
}

/// Everything a lane body's death runs once it leaves `state.line`: evolution timer, boss payout,
/// kill-gold roll, `p0o` bounty roll, and per-kill hero XP. Returns whether this kill granted
/// `R00H` (`o01W` Round-20 boss).
pub(crate) fn on_lane_row_died(
    state: &mut EpisodeState,
    dead: &LaneRow,
    round: u32,
    now: f64,
) -> bool {
    let mut granted_r00h = false;
    let owner_rank = dead.a9a1;
    state.evolution_kill_at(dead.a9a1, now);
    if !dead.is_mission {
        if let Some(boss) = &dead.boss_raw {
            if let Some((gold, wood, tech)) = boss_reward(boss) {
                state.gold += gold as i32;
                state.lumber += wood as i32;
                if state.config.profile != "autonomous" {
                    state.lumber_gathered += wood;
                }
                granted_r00h |= tech == Some("R00H");
                if boss == "o01V" {
                    state.search_unlocked = true;
                    state.mission_techs.insert("R009".to_owned());
                    if state.config.profile == "autonomous" {
                        // `Lgt :19601-19612`: 5% (`Mto(1,100)<=5`) chance of `AI10` (`myo`),
                        // never an unconditional dig stack (`DAo`).
                        if crate::env::mto(state, 1, 100) <= 5 {
                            if let Some(idx) =
                                state.item_pool_unique.iter().position(|raw| raw == "AI10")
                            {
                                if let Some(item) =
                                    crate::nav::unique_pool_take(&mut state.item_pool_unique, idx)
                                {
                                    state.hv[0] += 1;
                                    state.item_flags.insert(item.clone());
                                    crate::env::apply_item_effect(state, &item);
                                    crate::env::pay_archaeologist(state, 0);
                                }
                            }
                        }
                    } else {
                        state.dig_stack = (state.dig_stack + 1).min(10);
                    }
                }
            }
        }
    }
    if state.config.profile == "autonomous" && dead.boss_raw.is_none() {
        if let Some(lane_raw) = state.map.round_ids.get(&round).map(String::as_str) {
            let ubba = state.map.int_or(lane_raw, "ubba", 0) as i32;
            state.gold += ubba;
        }
    }
    if state.rng.randint(1, 4) == 3 {
        let r_f = round as f64;
        let kill = (1.0 + 2.0 * (r_f / 5.0) + 3.0 * (r_f / 6.0) - r_f / 10.0) as i64;
        let kill = (kill as f64 * 2.0 * (1.0 + state.line_gold_mult)) as i64;
        state.gold += kill as i32;
    }
    // `p0o` `:63841-:63863` is a Player(6) unit-death event (`rF` registration
    // `:85458`), so `GetTriggerUnit()` (`:63842`) is the DYING LANE UNIT, not the
    // attacker. `:8592-8593` stamps every spawned body with `A901` at level
    // `mZo+1`, so `N0o = GetUnitAbilityLevel(x0o,$41393031)` (`:63843`) minus one
    // (`:63851`) is the OWNING PLAYER index, and `vv[N0o]==2` (`:63857`) is the
    // per-player gate. `Mto(1,$2710)<=1+Zp[N0o]` (`:63858`) resets the pity and
    // creates `$68303735`=`h075`; otherwise the counter grows by
    // `BOUNTY_PITY_STEP` (`:63863`).
    if state.config.profile == "autonomous" {
        // `:63857`: `if vv[N0o]==2 and GetUnitAbilityLevel(x0o,$41393133)==0 then`
        // Only players who selected 바운티헌터 (`navi:gPo:2`, `vv == 2`) roll `p0o` bounty chests,
        // and bodies carrying `$41393133` (`A913`) are excluded.
        let dead_raw = dead
            .boss_raw
            .as_deref()
            .or_else(|| state.map.round_ids.get(&round).map(String::as_str));
        let has_a913 = dead_raw
            .is_some_and(|raw| state.map.unit_abilities(raw).iter().any(|ab| ab == "A913"));
        if state.vv == 2 && !has_a913 {
            let owner_rank = u32::from(owner_rank);
            let pity = state.bounty_pity.get(&owner_rank).copied().unwrap_or(0);
            let roll = state.shared.mto(1, crate::nav::BOUNTY_DENOMINATOR);
            let result = crate::nav::bounty_roll(roll, pity);
            state.bounty_pity.insert(owner_rank, result.next_pity);
            if result.success {
                state.bounties += 1;
                // `:63851` `set N0o=N0o-1`: `a9a1` is the A901 level, so the
                // body's player index is the tag minus one and `vj[N0o]`
                // (`:63860`) indexes the four start rects from 0.
                let _ = state.spawn_bounty_chest(owner_rank.saturating_sub(1));
            }
        }
        // `:63866` `ForGroup(cO[gv[N0o]],OH)`, `OH` = `h0o` (`:53501`):
        // `AddHeroXP(hero, 1+WJ[p])` on every hero of the player's group. `WJ` has exactly one
        // writer, `QhF`'s tail (`:25335` `set WJ[GetPlayerId(lJF)]=WJ[GetPlayerId(lJF)]+2`), and
        // the port carries it as [`EpisodeState::hero_wj`], so the per-kill grant is the map's
        // 1+`WJ` and not a constant 1.
        state.hero_xp_group(1.0 + state.hero_wj as f64);
    }
    granted_r00h
}

impl RoundCombat {

    /// FOUNDATION checkpoint 44: charge every swing due on a script dummy's attack channel
    /// ([`ScriptAttacker`], created by [`crate::spell::Effect::ScriptAttack`]).
    ///
    /// The engine's attack loop for a unit the script owns: the swing lands at the order's own time
    /// and one per `interval` (`ua1c / (1 + Σ Isx1)`) after it, while the dummy's timed life holds
    /// and the target is inside `ua1r` of the point the dummy stands at. The damage is a lane body's
    /// auto-attack exactly: `ua1b` plus `ua1d` rolls of `ua1s`, reduced by the row's armour at the
    /// map's `DefenseArmor` (with its `A04M` ladder and any armour aura covering it), multiplied by
    /// the attack-type x defence-type table for the dummy's own `ua1t` and by the row's `A11S`
    /// damage-taken scale. A dummy that has nothing to hit keeps its next swing waiting (the engine
    /// does not spend a cooldown on a target outside range), which is also what stands in for the
    /// walk it would take to close the distance - the port has no walk for a script body.
    pub(crate) fn run_script_attackers(&mut self, state: &mut EpisodeState, t: f64) {
        if state.script_attackers.is_empty() {
            return;
        }
        let map = self.map;
        let now = self.round_game_t0 + t;
        let lane_raw = self.lane_raw;
        let mut lane: BTreeMap<usize, f64> = BTreeMap::new();
        let mut stage: f64 = 0.0;
        let mut stage_type: i32 = 0;
        state
            .script_attackers
            .retain(|c| now <= c.until + 1e-9 && c.next <= c.until + 1e-9 && c.next.is_finite());
        if !state
            .script_attackers
            .iter()
            .any(|c| c.next <= now + 1e-9)
        {
            return;
        }
        self.story_world_caching = true;
        self.story_world_valid = false;
        let mut live: Vec<ScriptAttacker> = Vec::with_capacity(state.script_attackers.len());
        // FOUNDATION checkpoint 47: the stuns a bash proc landed, and the bodies that took a hit.
        let mut stuns: BTreeMap<u64, crate::spell::Buff> = BTreeMap::new();
        // FOUNDATION checkpoint 50: the `AIcb` armour penalties an ordered orb swing left.
        let mut orbs: BTreeMap<u64, crate::spell::Buff> = BTreeMap::new();
        let mut woke: Vec<u64> = Vec::new();
        for mut channel in std::mem::take(&mut state.script_attackers) {
            if channel.next > now + 1e-9 {
                live.push(channel);
                continue;
            }
            let dummy_raw = crate::spell::rawcode(channel.type_id);
            loop {
                if channel.next > now + 1e-9 || channel.next > channel.until + 1e-9 {
                    break;
                }
                match channel.target {
                    crate::spell::Body::Lane(_) => {
                        let Some(index) = state.line.iter().position(|row| row.sid == channel.target_sid) else {
                            // The row is gone: the channel has no target and ends.
                            channel.next = f64::INFINITY;
                            break;
                        };
                        // FOUNDATION checkpoint 52: the row's presented point (its track number plus
                        // any offset a script position write left on it).
                        let p = state.lane_point(index);
                        let distance = dist((channel.x, channel.y), p);
                        if distance > channel.range {
                            // Out of range: the swing waits, the dummy does not chase.
                            break;
                        }
                        // FOUNDATION checkpoint 53: the map's own on-attack handler for the dummy's
                        // type fires on this swing, exactly as it does for an army body's attack
                        // ([`Self::spell_script_on_attack`]). What it lands is the body's payload -
                        // an `A04M`/`A04R` level write on the rows its own blast walks, an `aVo`
                        // damage on the row it hit, a buff - and it lands before the weapon swing
                        // below, which the engine charges on top of it. A dispatch that rolls back
                        // leaves the swing exactly as it was. The handler's damage goes into the
                        // same lane accumulator the swing does, so the row is hit once per tick.
                        if crate::spell::LAYER_CAPS.dummy_on_attack {
                            self.spell_script_on_attack(
                                state,
                                &channel,
                                crate::spell::Body::Lane(index),
                                &mut lane,
                                now,
                            );
                            // The dispatch may have killed the row it stood on: the lane map holds
                            // the damage and the death is applied after the loop, so the swing below
                            // still prices against the row as it stood.
                        }
                        let Some(row) = state.line.get(index) else {
                            channel.next = f64::INFINITY;
                            break;
                        };
                        // The row's own raw, borrowed (the lane's is the round's) rather than a
                        // `String` rebuilt on every swing of the channel.
                        let target_raw = row.boss_raw.as_deref().unwrap_or(lane_raw);
                        // FOUNDATION checkpoint 45-48: the row's armour is the one sum every site
                        // reads ([`EpisodeState::lane_armor`]): its own number, the
                        // `A04M`/`A04N`/`A04O`/`A04P` ladders, an `ANab`/`Afae` armour cut, and a
                        // dummy's `AHad` aura covering it.
                        self.ensure_lane_armors(state, now);
                        let armor = self.lane_armors_cache[index];
                        let mut base = channel.dmg as f64;
                        for _ in 0..channel.dice {
                            base += state.rng.randint(1, channel.sides) as f64;
                        }
                        // FOUNDATION checkpoint 50: an `AIcb` orb row adds its `Idic` to the swing
                        // itself (armour applies to it, the way it applies to the weapon's damage) -
                        // but only on a swing the script **ordered** (Hive 340840: an orb effect does
                        // not apply to an auto-acquired target).
                        if channel.ordered {
                            if let Some(orb) = channel.orb {
                                base += f64::from(orb.damage);
                            }
                        }
                        // FOUNDATION checkpoint 47: an ethereal row takes nothing from a swing
                        // (the attack is `DAMAGE_TYPE_NORMAL` with a non-magic attack type).
                        let ethereal = state.spell_ethereal_taken(map, crate::spell::lane_key(index, row.sid), now, None, crate::episode::SPELL_DAMAGE_TYPE_NORMAL);
                        let amount = base
                            * crate::misc::armor_multiplier_with(armor, map.misc.defense_armor())
                            * map.type_multiplier(&dummy_raw, target_raw)
                            * ethereal
                            // FOUNDATION checkpoint 46: an `ACac` command aura at the dummy's own
                            // stand buffs its swing the way it buffs an army body's attack.
                            * (1.0 + state.spell_aura_damage(f64::from(channel.x), f64::from(channel.y), now));
                        *lane.entry(index).or_insert(0.0) += amount;
                        // FOUNDATION checkpoint 47: the `AHbh` row the dummy carries rolls on this
                        // swing. The engine's pre-damage listener draws `[0,100)` against `Hbh1`
                        // and, on a proc, scales the swing by `1 + Hbh2`, adds `Hbh3` and stuns the
                        // body it hit for `adur`/`ahdu` (`engine-external:bash`).
                        for proc_ in channel.bashes.clone() {
                            if state.rng.random() * 100.0 < f64::from(proc_.chance) {
                                if proc_.bonus != 0.0 || proc_.multiplier != 0.0 {
                                    let extra = amount * f64::from(proc_.multiplier) + f64::from(proc_.bonus);
                                    *lane.entry(index).or_insert(0.0) += extra;
                                }
                                // A lane row is never a hero; its own `A04Q` ladder does not
                                // change that, so the non-hero duration is the row's.
                                let dur = proc_.duration;
                                if dur > 0.0 {
                                    let key = crate::spell::lane_key(index, row.sid);
                                    stuns.insert(
                                        key,
                                        crate::spell::Buff {
                                            kind: crate::spell::BuffKind::Stun,
                                            level: 1,
                                            from: now,
                                            until: now + f64::from(dur),
                                        },
                                    );
                                }
                            }
                        }
                        // FOUNDATION checkpoint 50: the same orb row leaves its `Iarp` armour penalty
                        // on the body it struck, for `adur` (a lane row is never a hero), the way an
                        // `ANab` cast leaves `Nab3` - one armour delta, refreshed rather than stacked
                        // (Hive 340840: "can't stack, it only refreshes the duration").
                        if channel.ordered {
                            if let Some(orb) = channel.orb.filter(|o| o.armor != 0.0) {
                                let dur = orb.duration;
                                if dur > 0.0 {
                                    orbs.insert(
                                        crate::spell::lane_key(index, row.sid),
                                        crate::spell::Buff {
                                            kind: crate::spell::BuffKind::Armor { delta: -orb.armor },
                                            level: 1,
                                            from: now,
                                            until: now + f64::from(dur),
                                        },
                                    );
                                }
                            }
                        }
                        // The row took a hit: a sleep on it ends (`note_hit`).
                        woke.push(crate::spell::lane_key(index, row.sid));
                    }
                    crate::spell::Body::Stage => {
                        if !(0..14).contains(&state.story_stage) || state.story_pending >= 0 {
                            channel.next = f64::INFINITY;
                            break;
                        }
                        let Ok(layer) = map.spell_layer() else {
                            channel.next = f64::INFINITY;
                            break;
                        };
                        let (sx, sy) = (f64::from(layer.stage_xy.0), f64::from(layer.stage_xy.1));
                        if dist((channel.x, channel.y), (sx, sy)) > channel.range {
                            break;
                        }
                        let index = state.story_stage as usize;
                        let raw = crate::story::STAGES[index].unit;
                        let mut base = channel.dmg as f64;
                        for _ in 0..channel.dice {
                            base += state.rng.randint(1, channel.sides) as f64;
                        }
                        let dealt = base
                            * crate::misc::armor_multiplier_with(state.stage_armor(map, now), map.misc.defense_armor())
                            * map.type_multiplier(&dummy_raw, raw)
                            * (1.0 + state.spell_aura_damage(f64::from(channel.x), f64::from(channel.y), now));
                        stage += dealt;
                        stage_type = channel.type_id;
                        woke.push(crate::spell::stage_body_key(index));
                    }
                    // The port never arms a channel at an army body (its target must be a body the
                    // spell layer presents as an enemy).
                    _ => {
                        channel.next = f64::INFINITY;
                        break;
                    }
                }
                // FOUNDATION checkpoint 58: the step is the weapon's own interval divided by the
                // attack-speed terms the engine applies to this body - its own rows
                // (`self_attack_speed`) and every friendly `AOae` area covering it, its own aura
                // excepted because that one is already in the first term.
                let aura_as = state.spell_aura_attack_speed_but(channel.x, channel.y, now, Some(channel.unit));
                channel.next += channel.interval / (1.0 + channel.self_attack_speed + aura_as);
            }
            if channel.next.is_finite() {
                live.push(channel);
            }
        }
        self.story_world_caching = false;
        self.story_world_valid = false;
        state.script_attackers = live;
        if !stuns.is_empty() || !orbs.is_empty() {
            self.lane_armors_valid = false;
        }
        for (key, buff) in stuns {
            state.spell_buffs.entry(key).or_default().insert(0, buff);
        }
        for (key, buff) in orbs {
            state.spell_buffs.entry(key).or_default().insert(0, buff);
        }
        for key in woke {
            state.note_hit(key);
        }
        let mut indices: Vec<usize> = lane.keys().copied().collect();
        indices.sort_unstable_by(|a, b| b.cmp(a));
        let mut dead: Vec<usize> = Vec::new();
        for index in indices {
            let amount = lane[&index] * state.line[index].a11y.damage_taken(now);
            state.combat_log.push(crate::lane::CombatHit { attacker: 0, target: index as u32, damage: amount as f32 });
            state.line[index].hp -= amount;
            if state.line[index].hp <= 0.0 {
                dead.push(index);
            }
        }
        if !dead.is_empty() {
            self.lane_armors_valid = false;
            self.story_world_valid = false;
        }
        for index in dead {
            let row = state.line.remove(index);
            self.lane_row_died(state, &row, t);
        }
        if stage > 0.0 {
            let incoming = crate::story::incoming_for_attack_type(&map.attack_type(&crate::spell::rawcode(stage_type)));
            state.damage_story_at(stage, incoming, now);
            self.sync_army_tracking(state.army.units.len());
        }
    }

    /// FOUNDATION checkpoint 47: charge every **self-fired volley** due on the combat clock
    /// ([`PhoenixFire`], created by [`crate::spell::Effect::PhoenixFire`] - the `Apxf` row the
    /// `h0F5` dummy `XMt` (:33030) builds carries).
    ///
    /// The engine's ability needs no order: every `acdn` it fires at **every** body inside `aare`
    /// that its `atar` allows (Warsmash `CAbilityPhoenixFire.onTick`), so the port lands one hit per
    /// volley on every lane row and on the stage inside the radius, priced as the carrier's own
    /// attack - its `ua1t` through the `w3u` parent chain against the target's defence type, the
    /// map's `DefenseArmor` on the armour term and `DAMAGE_TYPE_NORMAL` (the type that takes the
    /// armour). What it does not land is the hit on an **army body**: the carrier stands on the
    /// attacker's own point, which is inside its own radius, and the episode holds no army hit
    /// points (the same residual every script damage to an army body has - `dropped_army_hits`).
    pub(crate) fn run_phoenix_fires(&mut self, state: &mut EpisodeState, t: f64) {
        if state.spell_phoenix.is_empty() {
            return;
        }
        let now = self.round_game_t0 + t;
        state
            .spell_phoenix
            .retain(|c| c.next <= c.until + 1e-9 && c.next.is_finite());
        if !state.spell_phoenix.iter().any(|c| c.next <= now + 1e-9) {
            return;
        }
        let map = self.map;
        let lane_raw = self.lane_raw;
        let line_len = state.line.len();
        let row_pts: Vec<(f64, f64)> = state.line.iter().map(|row| pos_at(row.position)).collect();
        let row_keys: Vec<u64> = state
            .line
            .iter()
            .enumerate()
            .map(|(i, row)| crate::spell::lane_key(i, row.sid))
            .collect();
        self.ensure_lane_armors(state, now);
        let def_armor = map.misc.defense_armor();
        let armor_mults: Vec<f64> = self
            .lane_armors_cache
            .iter()
            .map(|&a| crate::misc::armor_multiplier_with(a, def_armor))
            .collect();
        let ethereals: Vec<f64> = row_keys
            .iter()
            .map(|&k| {
                state.spell_ethereal_taken(
                    map,
                    k,
                    now,
                    Some(crate::misc::AttackKind::Spells),
                    crate::spell::DAMAGE_TYPE_FIRE,
                )
            })
            .collect();
        let stage_info = if (0..14).contains(&state.story_stage) && state.story_pending < 0 {
            map.spell_layer().ok().map(|layer| {
                let idx = state.story_stage as usize;
                let s_raw = crate::story::STAGES[idx].unit;
                let s_key = crate::spell::stage_body_key(idx);
                let s_eth = state.spell_ethereal_taken(
                    map,
                    s_key,
                    now,
                    Some(crate::misc::AttackKind::Spells),
                    crate::spell::DAMAGE_TYPE_FIRE,
                );
                let s_armor = state.stage_armor(map, now);
                (
                    (f64::from(layer.stage_xy.0), f64::from(layer.stage_xy.1)),
                    s_raw,
                    s_key,
                    s_armor,
                    s_eth,
                )
            })
        } else {
            None
        };
        let stage_missing_layer = (0..14).contains(&state.story_stage)
            && state.story_pending < 0
            && stage_info.is_none();

        let mut lane_hits = vec![0.0f64; line_len];
        let mut lane_touched = vec![false; line_len];
        let mut row_woken = vec![false; line_len];
        let mut stage_woken = false;
        let mut stage: f64 = 0.0;

        let mut live: Vec<PhoenixFire> = Vec::with_capacity(state.spell_phoenix.len());
        for mut channel in std::mem::take(&mut state.spell_phoenix) {
            if channel.next > now + 1e-9 {
                live.push(channel);
                continue;
            }
            let cpos = (channel.x, channel.y);
            let rad = channel.radius;
            let mut best_dist = f64::INFINITY;
            let mut best_lane: Option<usize> = None;
            for (index, &pt) in row_pts.iter().enumerate() {
                let d = dist(cpos, pt);
                if d <= rad && d < best_dist {
                    best_dist = d;
                    best_lane = Some(index);
                }
            }
            let mut hit_stage = false;
            if !stage_missing_layer {
                if let Some((spos, ..)) = stage_info {
                    let d = dist(cpos, spos);
                    if d <= rad && d < best_dist {
                        best_lane = None;
                        hit_stage = true;
                    }
                }
            }
            loop {
                if channel.next > now + 1e-9 || channel.next > channel.until + 1e-9 {
                    break;
                }
                if let Some(index) = best_lane {
                    let target_raw = state.line[index].boss_raw.as_deref().unwrap_or(lane_raw);
                    let base = crate::episode::spell_damage(
                        map,
                        channel.amount,
                        crate::spell::ATTACK_TYPE_SPELLS,
                        crate::spell::DAMAGE_TYPE_FIRE,
                        target_raw,
                        self.lane_armors_cache[index],
                    );
                    let tk = state.lane_taken_scale(map, index, crate::story::IncomingAttack::Magic);
                    let inc = 1.0 + state.spell_damage_increase(row_keys[index], now);
                    lane_hits[index] += base * ethereals[index] * tk * inc;
                    lane_touched[index] = true;
                    if !row_woken[index] {
                        row_woken[index] = true;
                        state.note_hit(row_keys[index]);
                    }
                } else if hit_stage {
                    if let Some((_, s_raw, s_key, s_armor, s_eth)) = stage_info {
                        let base = crate::episode::spell_damage(
                            map,
                            channel.amount,
                            crate::spell::ATTACK_TYPE_SPELLS,
                            crate::spell::DAMAGE_TYPE_FIRE,
                            s_raw,
                            s_armor,
                        );
                        let s_tk = state.stage_a04r_scale(map, crate::story::IncomingAttack::Magic);
                        let s_inc = 1.0 + state.spell_damage_increase(s_key, now);
                        stage += base * s_eth * s_tk * s_inc;
                        if !stage_woken {
                            stage_woken = true;
                            state.note_hit(s_key);
                        }
                    }
                } else if stage_missing_layer {
                    break;
                }
                channel.next += channel.interval;
            }
            if channel.next <= channel.until + 1e-9 && channel.next.is_finite() {
                live.push(channel);
            }
        }
        state.spell_phoenix = live;
        let _ = def_armor;
        let _ = armor_mults;
        let mut dead: Vec<usize> = Vec::new();
        for index in (0..line_len).rev() {
            if !lane_touched[index] {
                continue;
            }
            let amount = lane_hits[index] * state.line[index].a11y.damage_taken(now);
            state.combat_log.push(crate::lane::CombatHit {
                attacker: 0,
                target: index as u32,
                damage: amount as f32,
            });
            state.line[index].hp -= amount;
            if state.line[index].hp <= 0.0 {
                dead.push(index);
            }
        }
        if !dead.is_empty() {
            self.lane_armors_valid = false;
            self.story_world_valid = false;
        }
        for index in dead {
            let row = state.line.remove(index);
            self.lane_row_died(state, &row, t);
        }
        if stage > 0.0 {
            state.damage_story_at(stage, crate::story::IncomingAttack::Magic, now);
            self.sync_army_tracking(state.army.units.len());
        }
    }

    /// FOUNDATION checkpoint 45: charge every damage-over-time tick due on the combat clock
    /// ([`SpellDot`], created by [`crate::spell::Effect::Dot`] - the `ANab` acid cast's `Nab5`
    /// every `Nab6` seconds).
    ///
    /// The engine's DoT is a per-unit effect the ability applies while its duration holds; the port
    /// keeps the channel and lands one hit per interval, from one interval after the cast until the
    /// cast's own `adur`/`ahdu` runs out. The damage goes through the same `spell_damage` path every
    /// other ability hit takes (the attack type `ATTACK_TYPE_NORMAL` with the ability's own damage
    /// type, which for `ANab` is `Shadow Strike` - armour-bypassing), against the row's `A11S`
    /// damage-taken scale and the stage's own damage meter. The channel is addressed by the body's
    /// world key, so a row that dies and shifts the line cannot take another row's ticks; a channel
    /// whose body is gone ends.
    pub(crate) fn run_spell_dots(&mut self, state: &mut EpisodeState, t: f64) {
        let map = self.map;
        let now = self.round_game_t0 + t;
        let lane_raw = self.lane_raw;
        let mut live: Vec<SpellDot> = Vec::new();
        for mut dot in std::mem::take(&mut state.spell_dots) {
            let mut alive = true;
            while dot.next <= now + 1e-9 && dot.next <= dot.until + 1e-9 {
                match dot.target {
                    crate::spell::Body::Lane(_) => {
                        let Some(index) = state.line.iter().position(|row| crate::spell::lane_key(0, row.sid) == dot.key) else {
                            alive = false;
                            break;
                        };
                        // FOUNDATION checkpoint 48: the row's armour, the one helper's number.
                        self.ensure_lane_armors(state, now);
                        let armor = self.lane_armors_cache[index];
                        // FOUNDATION checkpoint 47: the ethereal table and the sleep wake rule.
                        let ethereal = state.spell_ethereal_taken(map, dot.key, now, crate::episode::spell_attack_kind(dot.attack), dot.damage);
                        let taken = state.lane_taken_scale(map, index, spell_incoming(dot.attack));
                        state.note_hit(dot.key);
                        // The row's own raw, borrowed from the line (the lane's is the round's)
                        // instead of a `String` per tick of the channel.
                        let dealt = crate::episode::spell_damage(
                            map,
                            dot.amount,
                            dot.attack,
                            dot.damage,
                            state.line[index].boss_raw.as_deref().unwrap_or(lane_raw),
                            armor,
                        ) * state.line[index].a11y.damage_taken(now)
                            * ethereal
                            * taken;
                        state.line[index].hp -= dealt;
                        if state.line[index].hp <= 0.0 {
                            self.lane_armors_valid = false;
                            self.story_world_valid = false;
                            let row = state.line.remove(index);
                            self.lane_row_died(state, &row, t);
                        }
                    }
                    crate::spell::Body::Stage => {
                        if !(0..14).contains(&state.story_stage) || state.story_pending >= 0 {
                            alive = false;
                            break;
                        }
                        // FOUNDATION checkpoint 51: a channel is addressed by the body it was started
                        // on, and each stage spawn is its own body ([`crate::spell::stage_body_key`])
                        // - so a tick whose stage has since died does not land on the next one.
                        if crate::spell::stage_body_key(state.story_stage as usize) != dot.key {
                            alive = false;
                            break;
                        }
                        let raw = crate::story::STAGES[state.story_stage as usize].unit;
                        let ethereal = state.spell_ethereal_taken(map, dot.key, now, crate::episode::spell_attack_kind(dot.attack), dot.damage);
                        let incoming = spell_incoming(dot.attack);
                        let a04r = state.stage_a04r_scale(map, incoming);
                        state.note_hit(dot.key);
                        let dealt = crate::episode::spell_damage(map, dot.amount, dot.attack, dot.damage, raw, state.stage_armor(map, now)) * ethereal * a04r;
                        state.damage_story_at(dealt, incoming, now);
                        self.sync_army_tracking(state.army.units.len());
                    }
                    // FOUNDATION checkpoint 58: a tick channel on an **army** body. Checkpoint 56
                    // gave a non-hero army body its `uhpm` pool and this checkpoint the hero half, so
                    // a wave that lands on one (the map's damaging blizzard, `A03N`, has no target
                    // filter) reduces that pool with the same rule every script hit takes and drops
                    // the body at 0 through `army_dead`. A body the map prices no pool for ends the
                    // channel rather than being ticked for nothing.
                    crate::spell::Body::Army(uid) => {
                        let Some(raw) = state.army.get(uid).map(|unit| unit.raw.clone()) else {
                            alive = false;
                            break;
                        };
                        let hero = state.army.get(uid).and_then(|unit| unit.hero.clone());
                        let row = match &hero {
                            Some(hero) => map.spell_life_hero(&raw, hero),
                            None => map.spell_life(&raw),
                        };
                        let Some((max, _regen)) = row else {
                            alive = false;
                            break;
                        };
                        let ethereal = state.spell_ethereal_taken(map, dot.key, now, crate::episode::spell_attack_kind(dot.attack), dot.damage);
                        state.note_hit(dot.key);
                        // An army body's own armour is a number the port prices nowhere (no lane row
                        // deals it damage), so the armour term is 0 - the reading the one-hit arm in
                        // `spell_bridge` records.
                        let dealt = crate::episode::spell_damage(map, dot.amount, dot.attack, dot.damage, &raw, 0.0) * ethereal;
                        let (current, _at) = state.spell_life.get(&uid).copied().unwrap_or((max, now));
                        let left = (current - dealt).max(0.0);
                        state.spell_life.insert(uid, (left, now));
                        if left <= 0.0 {
                            state.army_dead.insert(uid);
                        }
                    }
                }
                dot.next += dot.interval;
            }
            if alive && dot.next <= dot.until + 1e-9 {
                live.push(dot);
            }
        }
        state.spell_dots = live;
    }

    /// FOUNDATION checkpoint 12: run every `o3o` timer expiry due by this tick's game time.
    ///
    /// Each expiry is one [`crate::traits::apply_a11y_entry`] call (`GX[as]` dispatch :62349,
    /// :62355, :62389) followed by the next timer (`.05` after phase 1 :62387, `.15` after phase 2
    /// :62396), so one cycle is .20 s and every tenth phase-1 entry blasts (:62361). The 875 radius
    /// (:62359, :62380, :62391) is measured from `LC`, the station the lane attacks measure from in
    /// this port. A blast runs `I3o` (:15484-:15489) on every enemy in range, in line order: one
    /// `A04M` stack (`LEt` :15486) and then `aVo(caster,target,350000.,1.,1.50,CHAOS,NORMAL)`
    /// (:15487), whose `yto` roll the entry already drew; `DAMAGE_TYPE_NORMAL` is reduced by armour
    /// (the row's armour plus its `A04M` `Idef`) at the map's `DefenseArmor`, and the chaos row of
    /// the map's damage table applies. A caster that left the army fails `Npo` (:62384, :62393) and
    /// its instance ends (`KaF`). Entries due between combat ticks run at the next tick.
    pub(crate) fn run_a11y(&mut self, state: &mut EpisodeState, t: f64) {
        let map = self.map;
        let now = self.round_game_t0 + t;
        let lane_raw = self.lane_raw;
        let mut casters = std::mem::take(&mut state.a11y_casters);
        casters.retain(|caster| state.army.get(caster.uid).is_some());
        for caster in &mut casters {
            while caster.due <= now + 1e-9 {
                // The expiry's own game time: marks and durations start there, not at the tick.
                let at = caster.due;
                let in_range: Vec<usize> = (0..state.line.len())
                    .filter(|&index| {
                        dist(pos_at(state.line[index].position), LC) <= crate::traits::A11Y_RADIUS
                    })
                    .collect();
                // Every lane body is an enemy of the caster's owner (`IsUnitEnemy` :11173, :77830).
                // FOUNDATION checkpoint 14-D: `B07S`, `A11Z` and the `.49` turn lock are the row's
                // `A11yMarks` (`A11Z` is added only together with the first `berserk`, :20998).
                let mut enemies: Vec<crate::traits::A11yTarget> = in_range
                    .iter()
                    .map(|&index| {
                        let marks = state.line[index].a11y;
                        crate::traits::A11yTarget {
                            is_enemy: true,
                            armor_break_level: state.line[index].a04m,
                            turn_speed_milli: if marks.turn_locked { 490 } else { 0 },
                            has_mark_buff: marks.berserk_until > at,
                            has_marker: marks.berserk_until > 0.0,
                        }
                    })
                    .collect();
                let phase_one = caster.pulse.phase == crate::traits::A11yPhase::One;
                // The `Condition(PH)` group runs before the blast (:62359 before :62361), on the
                // flags read above. Phase 1 `N3o` (:20994-:21014): a body without `B07S` gets `A11Z`,
                // loses its negative buffs (its stun: `A0VF` or a dummy `firebolt`) and casts `berserk`
                // (`A11Z` cost 0, cooldown 0) for `adur` seconds. Phase 2 `A3o` (:4629-:4639): a
                // `B07S` body is the `firebolt` target of `D6o`'s `h04V` (`A0VF` 0 damage, `adur`
                // stun, range and missile speed 99999, so it lands at once; base `Awfb` targets
                // need `organic`, which excludes `mechanical` bodies) and its turn speed is locked.
                for (slot, &index) in in_range.iter().enumerate() {
                    let target = enemies[slot];
                    if !target.admitted() {
                        continue;
                    }
                    let mechanical = map.is_mechanical(
                        state.line[index]
                            .boss_raw
                            .as_deref()
                            .unwrap_or(lane_raw),
                    );
                    let row_key = crate::spell::lane_key(index, state.line[index].sid);
                    if phase_one && !target.has_mark_buff {
                        // `UnitRemoveBuffs(s3o,false,true)` (:21005): the row's negative buffs
                        // go before `berserk` lands — the dummy-cast stuns (FOUNDATION checkpoint
                        // 17) and an `A0VF` stun that outlived its `B07S` (`adur` 500 > 300).
                        if let Some(m) = state.spell_buffs.get_mut(&row_key) {
                            m.retain(|_, b| !(b.kind.negative() && b.from <= at));
                        }
                    }
                    let marks = &mut state.line[index].a11y;
                    if phase_one {
                        if !target.has_mark_buff {
                            marks.stunned_until = marks.stunned_until.min(at);
                            marks.berserk_until = at + map.a11z_duration;
                        }
                    } else if target.has_mark_buff {
                        if !mechanical {
                            marks.stunned_until = at + map.a0vf_stun;
                        }
                        marks.turn_locked = true;
                    }
                }
                let entry = crate::traits::apply_a11y_entry(
                    &mut caster.pulse,
                    &mut state.shared,
                    &mut enemies,
                );
                state.oi = state.shared.state();
                if entry.blast {
                    let mut dead: Vec<usize> = Vec::new();
                    for (&index, blast) in in_range.iter().zip(&entry.blasts) {
                        state.line[index].a04m = map.a04m_after_stack(state.line[index].a04m);
                        // The row's own raw, borrowed (the lane's is the round's), priced here so
                        // no `String` is built per row of the blast - and before the row itself is
                        // taken mutably below.
                        let chaos = {
                            let target_raw = state.line[index]
                                .boss_raw
                                .as_deref()
                                .unwrap_or(lane_raw);
                            map.defense_kind(target_raw).map_or(1.0, |defense| {
                                map.misc
                                    .damage_bonus(crate::misc::AttackKind::Chaos, defense)
                            })
                        };
                        // FOUNDATION checkpoint 48: the row's armour after the stack this blast
                        // lands, from the one helper (the `A04N`/`A04O`/`A04P` ladders and any
                        // covering `AHad` aura included).
                        let armor = state.lane_armor(map, index, at);
                        let row = &mut state.line[index];
                        let amount = blast.damage
                            * crate::misc::armor_multiplier_with(armor, map.misc.defense_armor())
                            * chaos
                            * row.a11y.damage_taken(at);
                        row.hp -= amount;
                        state.combat_log.push(crate::lane::CombatHit {
                            attacker: 0,
                            target: index as u32,
                            damage: amount as f32,
                        });
                        if state.line[index].hp <= 0.0 {
                            dead.push(index);
                        }
                    }
                    dead.sort_unstable_by(|a, b| b.cmp(a));
                    for index in dead {
                        let row = state.line.remove(index);
                        self.lane_armors_valid = false;
                        self.story_world_valid = false;
                        self.lane_row_died(state, &row, t);
                    }
                }
                caster.due += if phase_one {
                    A11Y_AFTER_PHASE_ONE
                } else {
                    A11Y_AFTER_PHASE_TWO
                };
            }
        }
        // `use_trait` runs between rounds, so nothing joined the list while it was taken.
        casters.append(&mut state.a11y_casters);
        state.a11y_casters = casters;
    }

    /// Keeps the five army-indexed tracking vectors (`unit_story_travel`, `unit_story_return`,
    /// `unit_hidden_return`, `unit_at_oc`, `lane_acted`) aligned with `state.army.units.len()`.
    /// Mid-tick Story kills (such as `n00A` granting `h05Y`) or other army spawns can grow
    /// `state.army.units` after tick start; when lengths already match this is a no-op.
    pub(crate) fn sync_army_tracking(&mut self, units_len: usize) {
        if self.unit_story_travel.len() != units_len
            || self.unit_story_return.len() != units_len
            || self.unit_hidden_return.len() != units_len
            || self.unit_at_oc.len() != units_len
            || self.lane_acted.len() != units_len
        {
            self.unit_story_travel.resize(units_len, 0.0);
            self.unit_story_return.resize(units_len, 0.0);
            self.unit_hidden_return.resize(units_len, 0.0);
            self.unit_at_oc.resize(units_len, false);
            self.lane_acted.resize(units_len, false);
            self.aura_dirty = true;
            self.lane_armors_valid = false;
        }
    }

    /// One former loop iteration. Returns true on the in-loop loss break.
    pub(crate) fn tick(&mut self, state: &mut EpisodeState) -> bool {
        let map = self.map;
        let r = self.r;
        let difficulty = self.difficulty;
        let dt = self.dt;
        let t = self.t;
        let armed_tick = state.config.profile == "autonomous";
        if armed_tick && !state.army_dead.is_empty() {
            let mut w = 0usize;
            let len = self.unit_story_travel.len().min(state.army.units.len());
            for i in 0..len {
                if !state.army_dead.contains(&state.army.units[i].uid) {
                    self.unit_story_travel[w] = self.unit_story_travel[i];
                    self.unit_story_return[w] = self.unit_story_return[i];
                    self.unit_hidden_return[w] = self.unit_hidden_return[i];
                    self.unit_at_oc[w] = self.unit_at_oc[i];
                    w += 1;
                }
            }
            self.unit_story_travel.truncate(w);
            self.unit_story_return.truncate(w);
            self.unit_hidden_return.truncate(w);
            self.unit_at_oc.truncate(w);
            self.lane_acted.truncate(w);
        }
        // FOUNDATION checkpoint 49: the army bodies a dispatch killed leave the army here, before
        // this tick's attack loop takes its positions.
        state.reap_army_dead();
        self.sync_army_tracking(state.army.units.len());
        self.lane_acted.fill(false);
        let boss_blocks_story = armed_tick
            && (state
                .line
                .iter()
                .any(|row| row.boss_raw.is_some() || row.is_mission)
                || !state.missions.is_empty());
        if armed_tick {
            if state.story_travel > self.last_state_story_travel + 1e-6
                && state.story_enabled()
                && state.story_stage < 14
                && state.story_pending < 0
                && !boss_blocks_story
            {
                let seed_travel = state.story_travel;
                for (i, u) in state.army.units.iter().enumerate() {
                    let eligible = !u.has_ability("A0TJ")
                        && !state.hidden_air_raid.contains(&u.uid)
                        && map.unit_is_armed(&u.raw)
                        && map.umvs_or(&u.raw, 0.0) > 0.0;
                    if eligible {
                        self.unit_story_travel[i] = self.unit_story_travel[i].max(seed_travel);
                        if self.unit_story_return[i] <= 1e-9
                            && self.unit_hidden_return[i] <= 1e-9
                            && self
                                .story_need
                                .is_some_and(|need| self.unit_story_travel[i] + 1e-9 >= need)
                        {
                            self.unit_at_oc[i] = true;
                        }
                        if u.uid != 0 {
                            state
                                .unit_story_travel
                                .insert(u.uid, self.unit_story_travel[i]);
                        }
                    }
                }
                self.aura_dirty = true;
                self.lane_armors_valid = false;
                self.story_world_valid = false;
            }
            self.last_state_story_travel = state.story_travel;

            let mut return_changed = false;
            for (i, u) in state.army.units.iter().enumerate() {
                if self.unit_hidden_return[i] > 0.0 {
                    self.unit_hidden_return[i] = (self.unit_hidden_return[i] - dt).max(0.0);
                    if self.unit_hidden_return[i] <= 1e-9 {
                        self.unit_hidden_return[i] = 0.0;
                        return_changed = true;
                        if u.uid != 0 {
                            state.hidden_return_until.remove(&u.uid);
                        }
                    } else if u.uid != 0 {
                        state
                            .hidden_return_until
                            .insert(u.uid, self.unit_hidden_return[i]);
                    }
                }
                if self.unit_story_return[i] > 0.0 {
                    self.unit_story_return[i] = (self.unit_story_return[i] - dt).max(0.0);
                    if self.unit_story_return[i] <= 1e-9 {
                        self.unit_story_return[i] = 0.0;
                        return_changed = true;
                        if u.uid != 0 {
                            state.unit_story_return.remove(&u.uid);
                        }
                    } else if u.uid != 0 {
                        state
                            .unit_story_return
                            .insert(u.uid, self.unit_story_return[i]);
                    }
                }
            }
            let no_live_stage =
                !state.story_enabled() || state.story_stage >= 14 || state.story_pending >= 0;
            let lane_urgent = state.line.len() as u32 >= difficulty.line_limit(r) / 2;
            let min_spd = map.misc.min_unit_speed();
            let max_spd = map.misc.max_unit_speed();
            for (i, u) in state.army.units.iter().enumerate() {
                if !self.unit_at_oc[i] {
                    continue;
                }
                let lane_threat = u.rng > 0.0
                    && (lane_urgent || {
                        let reach = u.rng.max(
                            map.spell_acquire_range(&u.raw)
                                .map(f64::from)
                                .unwrap_or(0.0),
                        );
                        state
                            .line
                            .iter()
                            .any(|row| dist(pos_at(row.position), LC) <= reach)
                    });
                if boss_blocks_story || no_live_stage || lane_threat {
                    self.unit_at_oc[i] = false;
                    self.unit_story_travel[i] = 0.0;
                    let spd = map.umvs_or(&u.raw, 0.0).clamp(min_spd, max_spd);
                    let ret = if spd > 0.0 {
                        map.story_walk_distance / spd
                    } else {
                        0.0
                    };
                    self.unit_story_return[i] = ret;
                    if u.uid != 0 {
                        state.unit_story_travel.insert(u.uid, 0.0);
                        if ret > 1e-9 {
                            state.unit_story_return.insert(u.uid, ret);
                        }
                    }
                    return_changed = true;
                }
            }
            if return_changed {
                self.aura_dirty = true;
                self.lane_armors_valid = false;
                self.story_world_valid = false;
            }
        }
        // `UnitApplyTimedLife` runs on the game clock; the round tick is the clock the episode
        // charges bodies on (`entity::Spawns::tick`). Bodies created in this tick are charged
        // from the next one.
        state.spawns.tick(dt);
        // Parsed once at round start ([`Self::new`]): the track is a `FidelityConfig` field, not a
        // per-tick input, and this loop runs every `dt` of every round of every episode.
        let trait_track = self.trait_track;
        let lane_raw = self.lane_raw;
        while !self.spawns.is_empty() && self.next_spawn <= t {
            let (raw, base_hp, armor, speed) = self.spawns.remove(0);
            let armed_spawn = state.config.profile == "autonomous";
            let hp = if armed_spawn {
                base_hp + state.gorosei_flat_hp(&raw)
            } else {
                base_hp
            };
            let boss = if self.spawn_i == 0 {
                self.boss_raw.clone()
            } else {
                None
            };
            let has_boss_auras = armed_spawn && boss.is_some() && r > 50 && r.is_multiple_of(5);
            // The first spawn of a boss round is the boss itself, so its `hp` is the full bar the
            // `boss_progress` score term measures the residue against.
            if boss.is_some() {
                self.boss_max_hp = hp;
            }
            let own_regen = if armed_spawn {
                map.spell_life(&raw).map(|(_, regen)| regen).unwrap_or(0.0)
            } else {
                0.0
            };
            state.line.push(LaneRow {
                hp,
                armor,
                speed,
                position: 0.0,
                boss_raw: boss,
                a11s: state.a11s_level,
                // The env spawns only Player(6)'s lane 0, so the stamp is `mZo+1` with `mZo=0`
                // (`:8592-:8593`; the other stamp sites are `:36720-:36721`, `:52241-:52242`,
                // `:58298-:58299`).
                a9a1: LANE_ZERO_TAG,
                a04m: 0,
                a11y: Default::default(),
                max_hp: hp,
                regen: own_regen,
                sid: {
                    state.lane_sid += 1;
                    state.lane_sid
                },
                is_mission: false,
                is_enraged: false,
                a04q: if armed_spawn { state.iv[0] } else { 0 },
                has_boss_auras,
            });
            // `g0o` `:52274-52302`: on New World non-boss rounds (`Dk > 50 && Dk % 5 != 0`), at
            // `Xk == 15` (`spawn_i == 14`) an enraged creep (`A903`, `UNIT_TYPE_SAPPER`, `A08R`,
            // `A11S = 1`, plus God `A08T`/`A08S` or Nightmare `A0RT`/`A128`) spawns alongside the
            // 15th creep.
            if armed_spawn && r > 50 && !r.is_multiple_of(5) && self.spawn_i == 14 {
                let enraged_sid = {
                    state.lane_sid += 1;
                    state.lane_sid
                };
                let enraged_idx = state.line.len();
                state.line.push(LaneRow {
                    hp,
                    armor,
                    speed,
                    position: 0.0,
                    boss_raw: None,
                    a11s: 1,
                    a9a1: LANE_ZERO_TAG,
                    a04m: 0,
                    a11y: Default::default(),
                    max_hp: hp,
                    regen: own_regen,
                    sid: enraged_sid,
                    is_mission: false,
                    is_enraged: true,
                    a04q: state.iv[0],
                    has_boss_auras: false,
                });
                let key = crate::spell::lane_key(enraged_idx, enraged_sid);
                let now_enr = self.round_game_t0 + t;
                state.spell_buffs.entry(key).or_default().insert(
                    crate::spell::type_id("B013"),
                    crate::spell::Buff {
                        kind: crate::spell::BuffKind::Berserk { damage_taken: 0.5 },
                        level: 1,
                        from: now_enr,
                        until: now_enr + 300.0,
                    },
                );
            }
            self.spawn_i += 1;
            self.next_spawn += SPAWN_TICK;
        }

        // Checkpoint 59 + R55/60/65 `A12E` (+500k/s) + God/Nightmare enraged `A08S`/`A128`
        // (+1M/+1.2M/s) + Gorosei `A0Z2`/`A0Z3` lv2-3 global enemy regen.
        if state.config.profile == "autonomous" && !state.line.is_empty() {
            let gorosei_regen = state.gorosei_enemy_regen();
            let diff = state.config.difficulty;
            let any_aura_carrier = state
                .line
                .iter()
                .any(|row| row.has_boss_auras || (row.is_enraged && matches!(diff, Difficulty::God | Difficulty::Nightmare)));
            if any_aura_carrier {
                let positions: Vec<(f64, f64)> = (0..state.line.len())
                    .map(|i| state.lane_point(i))
                    .collect();
                let mut rates: Vec<f64> = Vec::with_capacity(state.line.len());
                for (i, row) in state.line.iter().enumerate() {
                    let p = positions[i];
                    let mut rate = row.regen + gorosei_regen;
                    let mut has_a12e = false;
                    let mut has_a08s = false;
                    let mut has_a128 = false;
                    for (j, other) in state.line.iter().enumerate() {
                        if !other.has_boss_auras && !other.is_enraged {
                            continue;
                        }
                        if dist(p, positions[j]) > 900.0 {
                            continue;
                        }
                        if other.has_boss_auras {
                            has_a12e = true;
                        }
                        if other.is_enraged {
                            if diff == Difficulty::God
                                && state.lane_enraged_aura_active(j, crate::spell::type_id("A08S"))
                            {
                                has_a08s = true;
                            } else if diff == Difficulty::Nightmare
                                && state.lane_enraged_aura_active(j, crate::spell::type_id("A128"))
                            {
                                has_a128 = true;
                            }
                        }
                    }
                    if has_a12e {
                        rate += 500_000.0;
                    }
                    if has_a08s {
                        rate += 1_000_000.0;
                    }
                    if has_a128 {
                        rate += 1_200_000.0;
                    }
                    rates.push(rate);
                }
                for (row, rate) in state.line.iter_mut().zip(rates) {
                    if rate <= 0.0 {
                        continue;
                    }
                    let cap = if row.max_hp > 0.0 { row.max_hp } else { row.hp };
                    row.hp = (row.hp + rate * dt).min(cap);
                }
            } else {
                for row in &mut state.line {
                    let rate = row.regen + gorosei_regen;
                    if rate <= 0.0 {
                        continue;
                    }
                    let cap = if row.max_hp > 0.0 { row.max_hp } else { row.hp };
                    row.hp = (row.hp + rate * dt).min(cap);
                }
            }
        }

        if !self.checked && t >= self.check_t {
            self.checked = true;
            self.max_count = self.max_count.max(state.line.len() as i64);
        }

        if t + 1e-9 >= self.cap_t {
            self.cap_t += SPAWN_TICK;
            if state.line.len() as u32 >= difficulty.line_limit(r) {
                self.deaths -= 1;
                self.deaths_lost += 1;
                if self.deaths <= 0 {
                    self.lost = true;
                    return true;
                }
            }
        }

        if !state.spell_auras.is_empty() {
            let now_tick = self.round_game_t0 + t;
            state.spell_auras.retain(|_, a| a.active(now_tick));
        }
        if state.config.profile == "autonomous" && !state.spell_buffs.is_empty() {
            let now_tick = self.round_game_t0 + t;
            let b06y = crate::spell::type_id("B06Y");
            let mut expired_b06y = false;
            state.spell_buffs.retain(|_, buffs| {
                if let Some(b) = buffs.get(&b06y) {
                    if b.until <= now_tick {
                        buffs.remove(&b06y);
                        expired_b06y = true;
                    }
                }
                !buffs.is_empty()
            });
            if expired_b06y {
                self.lane_armors_valid = false;
                self.story_world_valid = false;
            }
        }
        if self.aura_dirty && (!state.line.is_empty() || state.story_enabled()) {
            let map = self.map;
            self.auras.clear();
            self.aura_extents.clear();
            // Item auras (dig / story grants) precede the army auras in Python.
            for aura in &state.item_auras {
                if let Some(slot) = self
                    .auras
                    .iter_mut()
                    .find(|(name, _)| name == &aura.ability)
                {
                    slot.1 = aura.clone();
                } else {
                    self.auras.push((aura.ability.clone(), aura.clone()));
                }
            }
            for (_, extent, radius) in &state.item_aura_extents {
                self.aura_extents.push(ActiveAuraExtent {
                    extent: *extent,
                    radius: *radius,
                    carrier: None,
                    carrier_at_oc: false,
                });
            }
            let armed_aura = state.config.profile == "autonomous";
            for (carrier_idx, attacker) in state.army.units.iter().enumerate() {
                if armed_aura
                    && (attacker.has_ability("A0TJ")
                        || (state.ponegryph_in_progress
                            && state
                                .ponegryph_decoder_uid
                                .is_some_and(|d| d != 0 && d == attacker.uid))
                        || state.hidden_air_raid.contains(&attacker.uid)
                        || self.unit_hidden_return.get(carrier_idx).copied().unwrap_or(0.0) > 1e-9
                        || self.unit_story_return.get(carrier_idx).copied().unwrap_or(0.0) > 1e-9)
                {
                    continue;
                }
                let carrier_at_oc =
                    armed_aura && self.unit_at_oc.get(carrier_idx).copied().unwrap_or(false);
                if let Some(rows) = map.auras.get(&attacker.raw) {
                    if !carrier_at_oc {
                        for aura in rows {
                            // Python: self.auras[au.ability] = au - a repeated id overwrites
                            // the value and keeps the first insertion position.
                            if let Some(slot) = self
                                .auras
                                .iter_mut()
                                .find(|(name, _)| name == &aura.ability)
                            {
                                slot.1 = aura.clone();
                            } else {
                                self.auras.push((aura.ability.clone(), aura.clone()));
                            }
                        }
                    }
                }
                if let Some(rows) = map.aura_extents.get(&attacker.raw) {
                    for (ability, base_extent, base_radius) in rows {
                        let level = state.army_ability_level(attacker, ability);
                        let (extent, radius) = map
                            .aura_ext_at(ability, level)
                            .unwrap_or((*base_extent, *base_radius));
                        self.aura_extents.push(ActiveAuraExtent {
                            extent,
                            radius,
                            carrier: Some((
                                carrier_idx,
                                attacker.uid,
                                state.army_unit_pos(attacker),
                            )),
                            carrier_at_oc,
                        });
                    }
                }
                // Also capture any dynamically granted `AOae`/`ACac` ability in `ability_levels`
                // not already present in the unit's static `uabi` list.
                for (ability, &lv) in &attacker.ability_levels {
                    if map
                        .aura_extents
                        .get(&attacker.raw)
                        .is_some_and(|rows| rows.iter().any(|(ab, _, _)| ab == ability))
                    {
                        continue;
                    }
                    if let Some((extent, radius)) = map.aura_ext_at(ability, lv) {
                        self.aura_extents.push(ActiveAuraExtent {
                            extent,
                            radius,
                            carrier: Some((
                                carrier_idx,
                                attacker.uid,
                                state.army_unit_pos(attacker),
                            )),
                            carrier_at_oc,
                        });
                    }
                }
            }
            self.aura_dirty = false;
        }
        let gf_speed = state.gf_enemy_speed();
        let armed_move = state.config.profile == "autonomous";
        let (min_spd, max_spd) = (self.map.misc.min_unit_speed(), self.map.misc.max_unit_speed());
        if armed_move
            && (!state.item_aura_extents.is_empty()
                || !self.aura_extents.is_empty()
                || !state.spell_auras.is_empty()
                || gf_speed != 0.0)
        {
            let map = self.map;
            let now = self.round_game_t0 + t;
            self.scales.clear();
            for (index, row) in state.line.iter().enumerate() {
                let p = pos_at(row.position);
                let target_raw = row.boss_raw.as_deref().unwrap_or(self.lane_raw);
                let classes = map.spell_classes(target_raw);
                let is_sapper = row.is_enraged || classes.contains("sapper");
                let is_ancient = classes.contains("ancient");
                let mut slow_seen: Vec<(i64, f64)> = Vec::new();
                let mut record_min = |buff_key: i64, val: f64| {
                    if let Some(slot) = slow_seen.iter_mut().find(|(id, _)| *id == buff_key) {
                        if val < slot.1 {
                            slot.1 = val;
                        }
                    } else {
                        slow_seen.push((buff_key, val));
                    }
                };
                for entry in &self.aura_extents {
                    let ext = entry.extent;
                    if !ext.targets_enemies || ext.movement_speed >= 0.0 {
                        continue;
                    }
                    if entry.carrier_at_oc {
                        continue;
                    }
                    if (ext.requires_sapper && !is_sapper)
                        || (ext.excludes_sapper && is_sapper)
                        || (ext.excludes_ancient && is_ancient)
                    {
                        continue;
                    }
                    let cpos = entry.carrier.map_or(LC, |(_, cuid, home)| {
                        if cuid != 0 {
                            self.bpos.get(&cuid).copied().unwrap_or(home)
                        } else {
                            home
                        }
                    });
                    if dist(p, cpos) <= entry.radius {
                        let buff_key = if ext.buff != 0 { i64::from(ext.buff) } else { 0 };
                        record_min(buff_key, ext.movement_speed);
                    }
                }
                for (&dummy_id, aura) in &state.spell_auras {
                    if aura.move_speed < 0.0 && aura.covers(p.0, p.1, now) {
                        let buff_key = if aura.buff != 0 {
                            i64::from(aura.buff)
                        } else {
                            -1 - (dummy_id as i64)
                        };
                        record_min(buff_key, aura.move_speed);
                    }
                }
                let delta = gf_speed + slow_seen.iter().map(|(_, v)| *v).sum::<f64>();
                let key = crate::spell::lane_key(index, row.sid);
                let speed = state.spell_speed_delta(key, now);
                self.scales.push((
                    (1.0 + delta - state.spell_move_slow(key, now)) * (1.0 + speed),
                    state.spell_stunned(key, now),
                ));
            }
            for (row, &(scale, spell_stun)) in state.line.iter_mut().zip(self.scales.iter()) {
                if row.a11y.stunned(now) || spell_stun || row.speed <= 0 {
                    continue;
                }
                let moved_spd = (row.speed as f64 * scale).clamp(min_spd, max_spd);
                row.position += moved_spd * dt;
            }
        } else {
            let now = self.round_game_t0 + t;
            // FOUNDATION checkpoint 17: a dummy `slow` (autonomous only; the buffs exist only
            // there) scales the walk under the same floor as the aura branch.
            // Same scratch buffer as the aura branch above.
            self.scales.clear();
            for i in 0..state.line.len() {
                let (scale, spell_stun) = if state.spell_buffs.is_empty() {
                    (1.0, false)
                } else {
                    let key = crate::spell::lane_key(i, state.line[i].sid);
                    // FOUNDATION checkpoint 55: the same `ANsi` fraction in the branch that
                    // carries no auras.
                    let speed = state.spell_speed_delta(key, now);
                    if armed_move {
                        (
                            (1.0 - state.spell_move_slow(key, now)) * (1.0 + speed),
                            state.spell_stunned(key, now),
                        )
                    } else {
                        (
                            ((1.0 - state.spell_move_slow(key, now)) * (1.0 + speed)).max(0.1),
                            state.spell_stunned(key, now),
                        )
                    }
                };
                self.scales.push((scale, spell_stun));
            }
            for (row, &(scale, spell_stun)) in state.line.iter_mut().zip(self.scales.iter()) {
                if row.a11y.stunned(now) || spell_stun || row.speed <= 0 {
                    continue;
                }
                let moved_spd = if armed_move {
                    (row.speed as f64 * scale).clamp(min_spd, max_spd)
                } else {
                    row.speed as f64 * scale
                };
                row.position += moved_spd * dt;
            }
        }
        let moved_uids: Vec<UnitId> = if armed_tick && !state.unit_move_orders.is_empty() {
            state.unit_move_orders.keys().copied().collect()
        } else {
            Vec::new()
        };
        state.advance_army_order(dt);
        if !moved_uids.is_empty() {
            for uid in moved_uids {
                if let Some(u) = state.army.get(uid) {
                    self.bpos.insert(uid, u.position);
                }
            }
            self.aura_dirty = true;
            self.lane_armors_valid = false;
            self.story_world_valid = false;
        }
        if state.config.profile == "autonomous" && !state.a11y_casters.is_empty() {
            self.run_a11y(state, t);
        }

        // FOUNDATION checkpoint 16: spell-layer timers and delayed point damage due by now.
        // FOUNDATION checkpoint 24: a stage body the episode spawned runs the map's own spawn
        // function first, so its script subscription exists before this tick's attacks.
        self.story_world_caching = true;
        self.story_world_valid = false;
        self.lane_armors_valid = false;
        self.spell_stage_spawn(state, t);
        self.spell_timers(state, t);
        // FOUNDATION checkpoint 44: the swings of the script dummies an earlier dispatch armed and
        // ordered (their first swing is due at the order's own time, so it lands here, at most one
        // tick after the handler ran).
        let had_channels = !state.script_attackers.is_empty()
            || !state.spell_dots.is_empty()
            || !state.spell_phoenix.is_empty();
        if state.config.profile == "autonomous" && !state.script_attackers.is_empty() {
            self.run_script_attackers(state, t);
        }
        // FOUNDATION checkpoint 45: the damage-over-time channels an ability cast started
        // (`ANab`'s `Nab5` every `Nab6`), one tick per interval on the same clock.
        if state.config.profile == "autonomous" && !state.spell_dots.is_empty() {
            self.run_spell_dots(state, t);
        }
        // FOUNDATION checkpoint 47: the self-fired volleys of the `Apxf` rows a script dummy
        // carries (`XMt` :33030), on the same clock.
        if state.config.profile == "autonomous" && !state.spell_phoenix.is_empty() {
            self.run_phoenix_fires(state, t);
        }
        if had_channels {
            self.story_world_valid = false;
            self.lane_armors_valid = false;
        }
        if !state.line.is_empty() {
            self.story_world_caching = true;
            // Both vectors are the round's scratch ([`Self::ds`], [`Self::row_positions`]): the
            // lane phase removes a row from each as a body dies, so they are taken here, refilled
            // in place and handed back at the end of the lane phase instead of being re-created
            // every tick.
            let mut ds = std::mem::take(&mut self.ds);
            ds.clear();
            ds.extend(state.line.iter().map(|row| dist(pos_at(row.position), LC)));
            let chase = self.boss_raw.is_some();
            // Checkpoint 56: every row's point once per tick, for the chase step and for each
            // attacker's own acquisition step (the rows do not move inside one tick; a death lands
            // through `lane` at the end of it).
            let mut row_positions = std::mem::take(&mut self.row_positions);
            row_positions.clear();
            row_positions.extend(state.line.iter().map(|row| pos_at(row.position)));
            let mut boss_index: Option<usize> = if chase {
                state
                    .line
                    .iter()
                    .position(|row| !row.is_mission && row.boss_raw == self.boss_raw)
            } else {
                None
            };
            self.sync_army_tracking(state.army.units.len());
            let army_len = state.army.units.len();
            for army_index in 0..army_len {
                if state.line.is_empty() {
                    break;
                }
                let raw = state.army.units[army_index].raw.clone();
                let uid = state.army.units[army_index].uid;
                if state.army.units[army_index].has_ability("A0TJ")
                    || (armed_tick
                        && state.ponegryph_in_progress
                        && state
                            .ponegryph_decoder_uid
                            .is_some_and(|d| d != 0 && d == uid))
                {
                    continue;
                }
                if state.hidden_air_raid.contains(&uid) {
                    continue;
                }
                if armed_tick
                    && (self.unit_hidden_return[army_index] > 1e-9
                        || self.unit_story_return[army_index] > 1e-9
                        || self.unit_at_oc[army_index])
                {
                    continue;
                }
                // A stun's only observable effect in this port: the unit does not act this tick.
                // The map's War Stomp (`A0JW`, base `AOws`) suspends the target's actions for the
                // stun duration; nothing else about the unit changes here.
                //
                // FOUNDATION checkpoint 47: a dummy cast's stun or **sleep** on the body reads the
                // same way (`AUsl`'s sleep is the state a stun is), and an **ethereal** body cannot
                // attack at all (Warsmash `CUnitDefaultEtherealDamageModListener`'s state: a
                // banished unit "cannot attack"). Both are the buffs the dispatch landed under the
                // body's own world key.
                if state.army.units[army_index].stun.is_stunned(t) {
                    continue;
                }
                if !state.spell_buffs.is_empty() {
                    let key = crate::spell::body_key(crate::spell::Body::Army(uid));
                    let now = self.round_game_t0 + t;
                    if state.spell_stunned(key, now) || state.spell_ethereal(key, now).is_some() {
                        continue;
                    }
                }
                let target = if chase {
                    let me = self.bpos.get(&uid).copied().unwrap_or(LC);
                    let index = boss_index.unwrap_or_else(|| {
                        (0..state.line.len())
                            .min_by(|&a, &b| {
                                dist(row_positions[a], me)
                                    .partial_cmp(&dist(row_positions[b], me))
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            })
                            .unwrap_or(0)
                    });
                    let d = dist(me, row_positions[index]);
                    if d > state.army.units[army_index].rng {
                        let speed = map.real_or(&raw, "umvs", 0.0);
                        let step = (speed * dt).min(d - state.army.units[army_index].rng);
                        let target_xy = row_positions[index];
                        let next_pos = (
                            me.0 + (target_xy.0 - me.0) * step / d,
                            me.1 + (target_xy.1 - me.1) * step / d,
                        );
                        self.bpos.insert(uid, next_pos);
                        state.army_live_pos.insert(uid, next_pos);
                        self.lane_acted[army_index] = true;
                        if armed_tick {
                            self.unit_story_travel[army_index] = 0.0;
                            if uid != 0 {
                                state.unit_story_travel.insert(uid, 0.0);
                            }
                        }
                        if map.auras.contains_key(&raw) || map.unit_regen_auras.contains_key(&raw) {
                            self.story_world_valid = false;
                            self.lane_armors_valid = false;
                        }
                        if d - step > state.army.units[army_index].rng + 1e-6 {
                            continue;
                        }
                    }
                    if state.army.units[army_index].ready > t {
                        continue;
                    }
                    index
                } else {
                    if state.army.units[army_index].ready > t {
                        continue;
                    }
                    // Checkpoint 56: the autonomous profile runs the engine's own acquisition step;
                    // `compat` keeps the oracle's reading verbatim (`uacq` is not read, the attacker
                    // stands at `LC`, and the nearest row must be inside `ua1r`), so the golden
                    // replay is bit-identical by construction rather than by argument.
                    if state.config.profile != "autonomous" {
                        let index = (0..ds.len())
                            .min_by(|&a, &b| {
                                ds[a]
                                    .partial_cmp(&ds[b])
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            })
                            .unwrap_or(0);
                        if ds[index] > state.army.units[army_index].rng {
                            continue;
                        }
                        index
                    } else {
                        let attack_range = state.army.units[army_index].rng;
                        let me = self.bpos.get(&uid).copied().unwrap_or(LC);
                        let acquire_range = map
                            .spell_acquire_range(&raw)
                            .map(f64::from)
                            .unwrap_or(attack_range);
                        let step = lane_acquire(
                            me,
                            &row_positions,
                            attack_range,
                            acquire_range,
                            map.real_or(&raw, "umvs", 0.0),
                            dt,
                        );
                        if let Some(position) = step.position {
                            self.bpos.insert(uid, position);
                            state.army_live_pos.insert(uid, position);
                            self.lane_acted[army_index] = true;
                            if armed_tick {
                                self.unit_story_travel[army_index] = 0.0;
                                if uid != 0 {
                                    state.unit_story_travel.insert(uid, 0.0);
                                }
                            }
                            if map.auras.contains_key(&raw)
                                || map.unit_regen_auras.contains_key(&raw)
                            {
                                self.story_world_valid = false;
                                self.lane_armors_valid = false;
                            }
                        }
                        match step.target {
                            Some(index) => index,
                            None => continue,
                        }
                    }
                };
                self.lane_acted[army_index] = true;
                let armed = state.config.profile == "autonomous";
                if armed {
                    self.unit_story_travel[army_index] = 0.0;
                    if uid != 0 {
                        state.unit_story_travel.insert(uid, 0.0);
                    }
                }

                let bonus = *self
                    .ub
                    .entry(raw.clone())
                    .or_insert_with(|| map.upgrades.bonus(&raw, &state.levels));
                let ub_as = if armed {
                    *self
                        .ub_as
                        .entry(raw.clone())
                        .or_insert_with(|| map.upgrades.attack_speed_bonus(&raw, &state.levels))
                } else {
                    0.0
                };
                let dice = state.army.units[army_index].dice;
                let sides = state.army.units[army_index].sides;
                let mut white = state.army.units[army_index].dmg as f64 + bonus;
                white += hero_damage(&state.army.units[army_index], map, armed);
                for _ in 0..dice {
                    white += state.rng.randint(1, sides) as f64;
                }
                let now_hit = self.round_game_t0 + t;
                let attacker_pos = state.army_unit_pos(&state.army.units[army_index]);
                let (aura_flat, aura_dmg_pct, aura_as_ext) = if armed {
                    self.friendly_aura_bonuses(state, now_hit, army_index, attacker_pos, false)
                } else {
                    (0.0, 0.0, 0.0)
                };
                let proc_k = if armed {
                    map.misc.defense_armor()
                } else {
                    crate::misc::STOCK_DEFENSE_ARMOR
                };
                let (armor_factor, type_factor) = if armed {
                    self.ensure_lane_armors(state, now_hit);
                    let target_raw = state.line[target].boss_raw.as_deref().unwrap_or(lane_raw);
                    let armor = self.lane_armors_cache[target];
                    (
                        crate::misc::armor_multiplier_with(armor, map.misc.defense_armor()),
                        map.type_multiplier(&raw, target_raw),
                    )
                } else {
                    let mut army_aura_armor = 0.0;
                    for (aura_id, aura) in &self.auras {
                        if ds[target] > aura.radius {
                            continue;
                        }
                        let level = state.army.units[army_index]
                            .ability_levels
                            .get(aura_id)
                            .copied()
                            .unwrap_or(1);
                        army_aura_armor += aura_level_value(aura, level);
                    }
                    (armor_multiplier(state.line[target].armor + army_aura_armor), 1.0)
                };
                let dealt = state.spell_damage_dealt(
                    crate::spell::body_key(crate::spell::Body::Army(uid)),
                    now_hit,
                );
                let hit = if armed {
                    let mut green = if state.army.units[army_index].has_ability("A0VQ") {
                        25_000.0
                    } else {
                        0.0
                    };
                    green += state.spell_flat_damage(
                        crate::spell::body_key(crate::spell::Body::Army(uid)),
                        now_hit,
                    );
                    green += crate::episode::army_orb_bonus(map, &raw);
                    green += aura_flat;
                    let pct_white =
                        state.item_dmg + aura_dmg_pct + state.gorosei_player_damage() + dealt;
                    let mut total_atk = white * (1.0 + pct_white).max(0.0) + green;
                    let mut bash_bonus = 0.0;
                    if let Some(hits) = map.hits.get(&raw) {
                        for h in hits {
                            if state.rng.random() < h.chance {
                                if h.mult > 1.0 {
                                    total_atk *= h.mult;
                                }
                                bash_bonus += h.bonus;
                            }
                        }
                    }
                    (total_atk + bash_bonus) * armor_factor * type_factor
                } else {
                    let mut base = white;
                    if let Some(hits) = map.hits.get(&raw) {
                        for h in hits {
                            if state.rng.random() < h.chance {
                                base = base * h.mult + h.bonus;
                            }
                        }
                    }
                    let a11s_factor = damage_scale(effective_a11s_level(state.line[target].a11s));
                    base * armor_factor
                        * type_factor
                        * (1.0 + state.item_dmg)
                        * (1.0 + dealt)
                        * a11s_factor
                };
                let cd = state.army.units[army_index].cd;
                // FOUNDATION checkpoint 11: AGI times `AgiAttackSpeedBonus` (0.01) joins the sum.
                let mut aura_as = hero_attack_speed(&state.army.units[army_index], map, armed);
                if armed {
                    aura_as += ub_as + aura_as_ext + state.gorosei_player_as();
                }
                let spell_as = state.spell_attack_speed(state.army.units[army_index].uid, now_hit);
                let ready = attack_interval(
                    &state.army.units[army_index],
                    cd,
                    state.item_as,
                    aura_as,
                    spell_as,
                    armed,
                );
                state.army.units[army_index].ready = t + ready;

                let mut hits: BTreeMap<usize, f64> = BTreeMap::new();
                // The auto-attack share per target, kept apart from `hits` so the boss-damage split
                // below can tell a carried hit from a proc on the same row. Diagnostic only.
                let mut auto_hits: BTreeMap<usize, f64> = BTreeMap::new();
                let target_hit = if armed {
                    hit * (1.0
                        + state.spell_damage_increase(
                            crate::spell::lane_key(target, state.line[target].sid),
                            now_hit,
                        ))
                } else {
                    hit
                };
                hits.insert(target, target_hit);
                auto_hits.insert(target, target_hit);
                let (multi_targets, multi_radius) =
                    self.multi_cache.get(&raw).copied().unwrap_or((0, 0.0));
                if multi_targets > 0 && multi_radius > 0.0 {
                    let source = pos_at(state.line[target].position);
                    let mut extra = 0i64;
                    for (index, row) in state.line.iter().enumerate() {
                        if extra >= multi_targets {
                            break;
                        }
                        if index == target {
                            continue;
                        }
                        if dist(pos_at(row.position), source) <= multi_radius {
                            let h = if armed {
                                hit * (1.0
                                    + state.spell_damage_increase(
                                        crate::spell::lane_key(index, row.sid),
                                        now_hit,
                                    ))
                            } else {
                                hit
                            };
                            *hits.entry(index).or_insert(0.0) += h;
                            *auto_hits.entry(index).or_insert(0.0) += h;
                            extra += 1;
                        }
                    }
                }

                // FOUNDATION checkpoint 51: the body's own engine damage abilities (`Aliq` liquid
                // fire, `Aspo` slow poison). Each one is the ability's **own** damage - the attack
                // type `ATTACK_TYPE_NORMAL` with the base's damage type, which Hive 316271's tested
                // table puts outside `DAMAGE_TYPE_NORMAL` (armour-bypassing) - so it goes through
                // `spell_apply`, the one function a scripted cast's damage takes, and a per-second
                // shape becomes a channel on the struck body's key. `armed` is the same profile gate
                // every post-parity term in this loop carries.
                if armed {
                    for ability in map.army_abilities.get(&raw).into_iter().flatten() {
                        // The row's own raw, borrowed from the line (the lane's is the round's),
                        // and released before the channel below writes to the state.
                        let allowed = {
                            let target_raw = state.line[target]
                                .boss_raw
                                .as_deref()
                                .unwrap_or(lane_raw);
                            army_ability_allows(map, ability, target_raw)
                        };
                        if !allowed {
                            continue;
                        }
                        // Both priced bases are per-second channels (`ARMY_ABILITY_ROWS`); an
                        // instantaneous one would be a `spell_apply` of its own here.
                        let key = crate::spell::lane_key(target, state.line[target].sid);
                        state.army_ability_channel(
                            key,
                            crate::spell::Body::Lane(target),
                            ability,
                            self.round_game_t0 + t,
                        );
                    }
                    // FOUNDATION checkpoint 57: an orb's swing splashes its own `Idam` on the
                    // other enemies inside `aare` of the body it struck
                    // (`engine-external:orb-of-fire`). The amounts are already priced by the one
                    // damage rule (`spell_damage`), so they join `hits` beside the swing.
                    for (index, amount) in crate::episode::army_orb_splash(
                        map,
                        state,
                        &raw,
                        target,
                        self.round_game_t0 + t,
                        self.r,
                    ) {
                        let inc = 1.0
                            + state.spell_damage_increase(
                                crate::spell::lane_key(index, state.line[index].sid),
                                self.round_game_t0 + t,
                            );
                        *hits.entry(index).or_insert(0.0) += amount * inc;
                    }
                }

                // FOUNDATION checkpoint 15: a ported map handler replaces the fixed proc row.
                let spelled = self.spell_on_attack(
                    state,
                    army_index,
                    crate::spell::Body::Lane(target),
                    &mut hits,
                    self.round_game_t0 + t,
                );
                self.sync_army_tracking(state.army.units.len());
                if armed && raw == "h07I" {
                    sync_a0rl_bloodlust(state, uid, self.round_game_t0 + t, spelled);
                }
                let skill = if spelled {
                    None
                } else {
                    attacker_skill(&state.army.units[army_index], &map.skills, trait_track)
                };
                // `NPo GX==2..5` (`:21444-21501`) + `Vco` (`:31468-31484`): a `h0C8` carrier lands
                // the `A0II` rider on every attack as `ATTACK_TYPE_CHAOS` / `DAMAGE_TYPE_UNIVERSAL`,
                // with Lv.2 4th-hit `A0Q6` 650-AoE `1.6s` stun (`:21494`), synced with `UserData`.
                let carrier = &state.army.units[army_index];
                let rider_level =
                    if state.config.profile == "autonomous" && carrier.has_ability("A0II") {
                        carrier.ability_level("A0II")
                    } else {
                        0
                    };
                if rider_level > 0 {
                    let army_key = crate::spell::body_key(crate::spell::Body::Army(uid));
                    let hits_so_far = state
                        .spell_user_data
                        .get(&army_key)
                        .copied()
                        .map(|v| v.max(0) as u32)
                        .unwrap_or(state.army.units[army_index].a0ii_hits);
                    if let Some((radius, damage, next)) =
                        crate::nav::a0ii_rider(rider_level, hits_so_far)
                    {
                        state.army.units[army_index].a0ii_hits = next;
                        state.spell_user_data.insert(army_key, next as i32);
                        if self.story_world_valid {
                            if let Some(u) = self.story_world_cache.get_mut(army_index) {
                                u.user_data = next as i32;
                            }
                        }
                        let is_lv2_finisher = rider_level >= 2 && hits_so_far >= 3;
                        let point = pos_at(state.line[target].position);
                        let now_rider = self.round_game_t0 + t;
                        let mut stunned_indices: Vec<usize> = Vec::new();
                        for (index, row) in state.line.iter().enumerate() {
                            if dist(pos_at(row.position), point) > radius {
                                continue;
                            }
                            let row_raw = row.boss_raw.as_deref().unwrap_or(lane_raw);
                            let typed = map.type_multiplier_kind(
                                Some(crate::misc::AttackKind::Chaos),
                                row_raw,
                            );
                            let inc = 1.0
                                + state.spell_damage_increase(
                                    crate::spell::lane_key(index, row.sid),
                                    now_rider,
                                );
                            *hits.entry(index).or_insert(0.0) += proc_amount_typed_for(
                                damage,
                                row.armor,
                                Some("DAMAGE_TYPE_UNIVERSAL"),
                                proc_k,
                                typed,
                                true,
                            ) * inc;
                            if is_lv2_finisher {
                                stunned_indices.push(index);
                            }
                        }
                        // `Xco` `A0Q6` (`AUin`, `aare=650`, `adur=1.6s` on non-heroes).
                        for index in stunned_indices {
                            state.line[index].a11y.stunned_until =
                                state.line[index].a11y.stunned_until.max(now_rider + 1.6);
                        }
                    }
                }
                // `sPo` `:69668-:69690` via the royal attack: an `A0IW` carrier rolls `Mto(1,100)<=8`
                // (`:69683`) and pays 255000 flat or the cooldown slope, capped by `acd*255000/.38`
                // (`:69679-:69681`), as CHAOS/UNIVERSAL over 400 radius (`:69689`).
                let royal = &state.army.units[army_index];
                if state.config.profile == "autonomous" && royal.has_ability("A0IW") {
                    let roll = state.shared.mto(1, 100);
                    if roll <= crate::nav::ROYAL_PROC_PCT {
                        if let Some(damage) = crate::nav::royal_proc_damage(Some(royal.cd)) {
                            let point = pos_at(state.line[target].position);
                            for (index, row) in state.line.iter().enumerate() {
                                if dist(pos_at(row.position), point) > crate::nav::ROYAL_PROC_RADIUS
                                {
                                    continue;
                                }
                                // `sPo` `:69689` pays `IHo(...,ATTACK_TYPE_CHAOS,DAMAGE_TYPE_UNIVERSAL)`:
                                // the chaos row against the target's own defence type.
                                let raw = row.boss_raw.as_deref().unwrap_or(lane_raw);
                                let typed = map.type_multiplier_kind(
                                    Some(crate::misc::AttackKind::Chaos),
                                    raw,
                                );
                                let inc = 1.0
                                    + state.spell_damage_increase(
                                        crate::spell::lane_key(index, row.sid),
                                        self.round_game_t0 + t,
                                    );
                                *hits.entry(index).or_insert(0.0) += proc_amount_typed_for(
                                    damage,
                                    row.armor,
                                    Some("DAMAGE_TYPE_UNIVERSAL"),
                                    proc_k,
                                    typed,
                                    true,
                                ) * inc;
                            }
                        }
                    }
                }
                if let Some(skill) = skill {
                    if state.rng.random() < skill.chance {
                        state.procs += 1;
                        let count = state.line.len();
                        // Checkpoint 59: the attack-type x defence-type factor of every body this
                        // proc can land on, read once per proc (the indices are stable until the
                        // hits loop below removes a dead row). `compat` leaves every factor at
                        // 1.0, so its arithmetic is the frozen one bit for bit.
                        let factors = |kind: Option<&str>| -> Vec<f64> {
                            (0..count)
                                .map(|index| {
                                    if !armed {
                                        return 1.0;
                                    }
                                    let row_raw = state.line[index]
                                        .boss_raw
                                        .as_deref()
                                        .unwrap_or(lane_raw);
                                    let ak = kind.and_then(crate::misc::AttackKind::from_jass);
                                    let incoming = match ak {
                                        Some(
                                            crate::misc::AttackKind::Spells
                                            | crate::misc::AttackKind::Magic,
                                        ) => crate::story::IncomingAttack::Magic,
                                        Some(crate::misc::AttackKind::Pierce) => {
                                            crate::story::IncomingAttack::Piercing
                                        }
                                        _ => crate::story::IncomingAttack::Other,
                                    };
                                    map.type_multiplier_kind(ak, row_raw)
                                        * state.lane_taken_scale(map, index, incoming)
                                })
                                .collect()
                        };
                        let now_proc = self.round_game_t0 + t;
                        if armed {
                            self.ensure_lane_armors(state, now_proc);
                        }
                        let row_armors: Vec<f64> = (0..count)
                            .map(|index| {
                                if armed {
                                    self.lane_armors_cache[index]
                                } else {
                                    state.line[index].armor
                                }
                            })
                            .collect();
                        let primaries = factors(skill.attack.as_deref());
                        let secondaries = factors(skill.secondary_attack.as_deref());
                        let flats = factors(skill.flat_attack.as_deref());
                        if skill.radius != 0.0 && skill.roll_once {
                            let point = pos_at(state.line[target].position);
                            let inside: Vec<usize> = (0..count)
                                .filter(|&index| {
                                    dist(pos_at(state.line[index].position), point) <= skill.radius
                                })
                                .collect();
                            let armors: Vec<f64> = inside
                                .iter()
                                .map(|&index| row_armors[index])
                                .collect();
                            let factor = rolled_factor(skill.lo, skill.hi, &mut state.shared);
                            for (index, armor) in inside.iter().zip(armors) {
                                // `h05C`'s unscaled 250,000 point hit is its own call site
                                // (`:76935`, ATTACK_TYPE_NORMAL) beside the 850,000 CHAOS hit, so
                                // it takes its own factor. `compat` keeps the oracle's single sum,
                                // which is the same number when every factor is 1.0.
                                let amt = if armed && skill.flat != 0.0 {
                                    proc_amount_typed_for(
                                        skill.damage * factor,
                                        armor,
                                        skill.damage_type.as_deref(),
                                        proc_k,
                                        primaries[*index],
                                        armed,
                                    ) + proc_amount_typed_for(
                                        skill.flat,
                                        armor,
                                        skill.damage_type.as_deref(),
                                        proc_k,
                                        flats[*index],
                                        armed,
                                    )
                                } else {
                                    proc_amount_typed_for(
                                        skill.damage * factor + skill.flat,
                                        armor,
                                        skill.damage_type.as_deref(),
                                        proc_k,
                                        primaries[*index],
                                        armed,
                                    )
                                };
                                let inc = if armed {
                                    1.0 + state.spell_damage_increase(
                                        crate::spell::lane_key(*index, state.line[*index].sid),
                                        now_proc,
                                    )
                                } else {
                                    1.0
                                };
                                *hits.entry(*index).or_insert(0.0) += amt * inc;
                            }
                        } else if skill.radius != 0.0 {
                            let point = pos_at(state.line[target].position);
                            for (index, row) in state.line.iter().enumerate() {
                                if dist(pos_at(row.position), point) > skill.radius {
                                    continue;
                                }
                                let armor = row_armors[index];
                                let inc = if armed {
                                    1.0 + state.spell_damage_increase(
                                        crate::spell::lane_key(index, row.sid),
                                        now_proc,
                                    )
                                } else {
                                    1.0
                                };
                                if skill.secondary == 0.0 {
                                    *hits.entry(index).or_insert(0.0) += proc_combat_damage_typed_for(
                                        &skill,
                                        armor,
                                        &mut state.shared,
                                        proc_k,
                                        primaries[index],
                                        armed,
                                    ) * inc;
                                } else if index == target {
                                    *hits.entry(index).or_insert(0.0) += (proc_combat_damage_typed_for(
                                        &skill,
                                        armor,
                                        &mut state.shared,
                                        proc_k,
                                        primaries[index],
                                        armed,
                                    ) + proc_amount_typed_for(
                                        skill.secondary,
                                        armor,
                                        skill.secondary_type.as_deref(),
                                        proc_k,
                                        secondaries[index],
                                        armed,
                                    )) * inc;
                                } else {
                                    *hits.entry(index).or_insert(0.0) += proc_amount_typed_for(
                                        skill.secondary,
                                        armor,
                                        skill.secondary_type.as_deref(),
                                        proc_k,
                                        secondaries[index],
                                        armed,
                                    ) * inc;
                                }
                            }
                        } else {
                            let inc = if armed {
                                1.0 + state.spell_damage_increase(
                                    crate::spell::lane_key(target, state.line[target].sid),
                                    now_proc,
                                )
                            } else {
                                1.0
                            };
                            *hits.entry(target).or_insert(0.0) += proc_combat_damage_typed_for(
                                &skill,
                                row_armors[target],
                                &mut state.shared,
                                proc_k,
                                primaries[target],
                                armed,
                            ) * inc;
                        }
                        // `Vqt` `:31655` pays `UNIT_STATE_LIFE * .01 * 2.5` when the target carries
                        // `A902` (round boss), `A911` (mission boss), or `A903` (enraged creep).
                        if skill.boss_pct > 0.0 {
                            let pct_target = if armed
                                && (state.line[target].boss_raw.is_some()
                                    || state.line[target].is_mission
                                    || state.line[target].is_enraged)
                            {
                                Some(target)
                            } else {
                                boss_index
                            };
                            if let Some(boss) = pct_target {
                                let current = state.line[boss].hp;
                                if current > 0.0 {
                                    let inc = if armed {
                                        1.0 + state.spell_damage_increase(
                                            crate::spell::lane_key(boss, state.line[boss].sid),
                                            now_proc,
                                        )
                                    } else {
                                        1.0
                                    };
                                    *hits.entry(boss).or_insert(0.0) +=
                                        current * skill.boss_pct * flats[boss] * inc;
                                }
                            }
                        }
                    }
                }

                let mut indices: Vec<usize> = hits.keys().copied().collect();
                indices.sort_unstable_by(|a, b| b.cmp(a));
                for index in indices {
                    // FOUNDATION checkpoint 14-D: `B07S` (berserk) raises every damage taken.
                    let amount = hits[&index]
                        * state.line[index].a11y.damage_taken(self.round_game_t0 + t);
                    state.combat_log.push(crate::lane::CombatHit {
                        attacker: 0,
                        target: index as u32,
                        damage: amount as f32,
                    });
                    state.line[index].hp -= amount;
                    if !state.line[index].is_mission && state.line[index].boss_raw.is_some() {
                        let auto = auto_hits.get(&index).copied().unwrap_or(0.0);
                        let applied = amount.min(state.line[index].hp + amount);
                        let auto_share = if amount > 0.0 {
                            applied * (auto / amount).min(1.0)
                        } else {
                            0.0
                        };
                        state.boss_damage_split.0 += auto_share;
                        state.boss_damage_split.1 += applied - auto_share;
                    }
                    if state.line[index].hp <= 0.0 {
                        self.story_world_valid = false;
                        self.lane_armors_valid = false;
                        let dead = state.line.remove(index);
                        ds.remove(index);
                        row_positions.remove(index);
                        if chase {
                            boss_index = state
                                .line
                                .iter()
                                .position(|row| !row.is_mission && row.boss_raw == self.boss_raw);
                        }
                        self.lane_row_died(state, &dead, t);
                    } else if self.story_world_valid {
                        let slot = state.army.units.len() + index;
                        if let Some(u) = self.story_world_cache.get_mut(slot) {
                            u.life = state.line[index].hp as f32;
                            if state.line[index].max_hp <= 0.0 {
                                u.max_life = state.line[index].hp as f32;
                            }
                        }
                    }
                }
            }
            self.story_world_caching = false;
            self.story_world_valid = false;
            self.lane_armors_valid = false;
            self.ds = ds;
            self.row_positions = row_positions;
        }

        // Story track: timers run on game time, then the units whose cooldown is still idle after
        // the lane phase hit the stage body. Python's story loop runs after the lane loop, skips
        // `a.ready > t` (`ordr/episode.py:2330`) and shares the one `ready` clock with the lane, so
        // a unit that attacked the lane this tick cannot also attack the stage.
        // FOUNDATION checkpoint 57: whether the story contact is open this tick, hoisted so the
        // army's own kit (the `cast:<uid>` orders, the phoenix volleys) asks the same question the
        // swing arm asks.
        let mut story_contact = false;
        if state.story_enabled() {
            let now = self.round_game_t0 + t;
            state.story_tick(now);
            if state.lost {
                return true;
            }
            if armed_tick && (0..14).contains(&state.story_stage) && state.story_pending < 0 && state.story_hp > 0.0 {
                let stage_raw = STAGES[state.story_stage as usize].unit;
                let regen = map.spell_life(stage_raw).map(|(_, r)| r).unwrap_or(0.0);
                if regen > 0.0 {
                    let max_hp = state.story_stats(state.story_stage as usize).0;
                    if state.story_hp < max_hp {
                        state.story_hp = (state.story_hp + regen * dt).min(max_hp);
                    }
                }
            }
            // `ordr/episode.py:2181-2189`: the gate is computed once per tick, before the attack
            // loops. Under `autonomous`, track per-unit `Oc` walk & isolate `LC` vs `Oc`.
            self.sync_army_tracking(state.army.units.len());
            if armed_tick {
                let mut any_newly_at_oc = false;
                let mut max_travel = 0.0f64;
                if state.story_stage < 14 && state.story_pending < 0 {
                    if let Some(need) = self.story_need {
                        for (i, u) in state.army.units.iter().enumerate() {
                            let paused = state.ponegryph_in_progress
                                && state
                                    .ponegryph_decoder_uid
                                    .is_some_and(|d| d != 0 && d == u.uid);
                            let eligible = !u.has_ability("A0TJ")
                                && !paused
                                && !state.hidden_air_raid.contains(&u.uid)
                                && self.unit_hidden_return[i] <= 1e-9
                                && self.unit_story_return[i] <= 1e-9
                                && map.unit_is_armed(&u.raw)
                                && map.umvs_or(&u.raw, 0.0) > 0.0;
                            if eligible {
                                if !self.lane_acted[i] && !boss_blocks_story && !self.unit_at_oc[i] {
                                    self.unit_story_travel[i] += dt;
                                    if self.unit_story_travel[i] + 1e-9 >= need {
                                        self.unit_at_oc[i] = true;
                                        any_newly_at_oc = true;
                                    }
                                    if u.uid != 0 {
                                        state.unit_story_travel.insert(u.uid, self.unit_story_travel[i]);
                                    }
                                }
                                max_travel = max_travel.max(self.unit_story_travel[i]);
                            }
                        }
                    }
                }
                state.story_travel = max_travel;
                self.last_state_story_travel = max_travel;
                if any_newly_at_oc {
                    self.aura_dirty = true;
                    self.lane_armors_valid = false;
                    self.story_world_valid = false;
                }
                story_contact = state.story_stage < 14
                    && state.story_pending < 0
                    && self.unit_at_oc.iter().any(|&v| v);
            } else {
                let story_gate = if state.story_stage < 14 || state.story_pending >= 0 {
                    match self.story_need {
                        Some(need) => {
                            state.story_travel += dt;
                            state.story_travel + 1e-9 >= need
                        }
                        None => false,
                    }
                } else {
                    false
                };
                story_contact = story_gate && state.story_stage < 14 && state.story_pending < 0;
            }
            if story_contact {
                let tick_stage = state.story_stage;
                self.sync_army_tracking(state.army.units.len());
                let army_len = state.army.units.len();
                self.story_world_caching = true;
                self.story_world_valid = false;
                for army_index in 0..army_len {
                    if !story_phase_open(state, tick_stage) {
                        story_contact = false;
                        break;
                    }
                    let uid = state.army.units[army_index].uid;
                    if state.army.units[army_index].ready > t {
                        continue;
                    }
                    if state.army.units[army_index].stun.is_stunned(t) {
                        continue;
                    }
                    if state.hidden_air_raid.contains(&uid) {
                        continue;
                    }
                    if armed_tick && !self.unit_at_oc[army_index] {
                        continue;
                    }
                    if armed_tick
                        && (state.army.units[army_index].has_ability("A0TJ")
                            || (state.ponegryph_in_progress
                                && state
                                    .ponegryph_decoder_uid
                                    .is_some_and(|d| d != 0 && d == uid))
                            || !map.unit_is_armed(&state.army.units[army_index].raw))
                    {
                        continue;
                    }
                    if armed_tick && !state.spell_buffs.is_empty() {
                        let key = crate::spell::body_key(crate::spell::Body::Army(uid));
                        if state.spell_stunned(key, now) || state.spell_ethereal(key, now).is_some() {
                            continue;
                        }
                    }
                    let raw = state.army.units[army_index].raw.clone();
                    let bonus = *self
                        .ub
                        .entry(raw.clone())
                        .or_insert_with(|| map.upgrades.bonus(&raw, &state.levels));
                    let armed = state.config.profile == "autonomous";
                    let ub_as = if armed {
                        *self
                            .ub_as
                            .entry(raw.clone())
                            .or_insert_with(|| map.upgrades.attack_speed_bonus(&raw, &state.levels))
                    } else {
                        0.0
                    };
                    let dice = state.army.units[army_index].dice;
                    let sides = state.army.units[army_index].sides;
                    let attacker_pos = if armed {
                        crate::story::STORY_OC_CENTER
                    } else {
                        state.army_unit_pos(&state.army.units[army_index])
                    };
                    let (aura_flat, aura_dmg_pct, aura_as_ext) = if armed {
                        self.friendly_aura_bonuses(state, now, army_index, attacker_pos, true)
                    } else {
                        (0.0, 0.0, 0.0)
                    };
                    let mut white = state.army.units[army_index].dmg as f64 + bonus;
                    white += hero_damage(&state.army.units[army_index], map, armed);
                    for _ in 0..dice {
                        white += state.rng.randint(1, sides) as f64;
                    }
                    let dealt = state.spell_damage_dealt(
                        crate::spell::body_key(crate::spell::Body::Army(uid)),
                        now,
                    );
                    let (base, hit) = if armed && (0..14).contains(&state.story_stage) {
                        let stage_raw = STAGES[state.story_stage as usize].unit;
                        let mut green = if state.army.units[army_index].has_ability("A0VQ") {
                            25_000.0
                        } else {
                            0.0
                        };
                        green += state.spell_flat_damage(
                            crate::spell::body_key(crate::spell::Body::Army(uid)),
                            now,
                        );
                        green += crate::episode::army_orb_bonus(map, &raw);
                        green += aura_flat;
                        let pct_white =
                            state.item_dmg + aura_dmg_pct + state.gorosei_player_damage() + dealt;
                        let mut total_atk = white * (1.0 + pct_white).max(0.0) + green;
                        let mut bash_bonus = 0.0;
                        if let Some(hits) = map.hits.get(&raw) {
                            for h in hits {
                                if state.rng.random() < h.chance {
                                    if h.mult > 1.0 {
                                        total_atk *= h.mult;
                                    }
                                    bash_bonus += h.bonus;
                                }
                            }
                        }
                        let raw_swing = total_atk + bash_bonus;
                        let s_key = crate::spell::stage_body_key(state.story_stage as usize);
                        let hit_dmg = raw_swing
                            * crate::misc::armor_multiplier_with(
                                state.stage_armor(map, now),
                                map.misc.defense_armor(),
                            )
                            * map.type_multiplier(&raw, stage_raw)
                            * (1.0 + state.spell_damage_increase(s_key, now));
                        (raw_swing, hit_dmg)
                    } else {
                        let mut b = white;
                        if armed && state.army.units[army_index].has_ability("A0VQ") {
                            b += 25_000.0;
                        }
                        if armed {
                            b += state.spell_flat_damage(
                                crate::spell::body_key(crate::spell::Body::Army(uid)),
                                now,
                            );
                            b += crate::episode::army_orb_bonus(map, &raw);
                            b += aura_flat;
                        }
                        if let Some(hits) = map.hits.get(&raw) {
                            for h in hits {
                                if state.rng.random() < h.chance {
                                    b = b * h.mult + h.bonus;
                                }
                            }
                        }
                        (b, b * armor_multiplier(state.story_armor))
                    };
                    // `ua1t` override, else the parent's base `atkType1` (FOUNDATION 2026-11-15).
                    // FOUNDATION checkpoint 13: `Aegr`'s `Def5` is the Magic/spell multiplier (base
                    // ability text: "spells and Magic attacks"), so a `magic`/`spells` attack type
                    // takes it generically; no current row resolves to either
                    // (story_combat::no_unit_attacks_the_stage_with_a_magic_attack_type).
                    let attack = crate::story::incoming_for_attack_type(&map.attack_type(&raw));
                    // FOUNDATION checkpoint 24: the stage body's own damage event first (registered
                    // by its spawn function), then the hit. `base` is the attack's damage before
                    // this port's armour and type multipliers.
                    self.spell_stage_damaged(state, Some(army_index), base, now);
                    let mut killed = state.damage_story_at(hit, attack, now);
                    self.sync_army_tracking(state.army.units.len());
                    // FOUNDATION checkpoint 51: the body's own engine damage abilities are armed
                    // with the swing it just landed, on the body that swing struck. Their damage is
                    // ability damage (`ATTACK_TYPE_NORMAL`, the base's own damage type,
                    // armour-bypassing), so every tick reaches `damage_story_at` as the magic/spells
                    // column and is the first **map-data** source `A04Q`'s `Def5` ever scales at the
                    // stage. The channel itself is `run_spell_dots`' (`RoundCombat::tick`), one tick
                    // per second from one second after this hit.
                    if state.config.profile == "autonomous"
                        && (0..14).contains(&state.story_stage)
                    {
                        let stage_raw = STAGES[state.story_stage as usize].unit;
                        for ability in map.army_abilities.get(&raw).into_iter().flatten() {
                            if !army_ability_allows(map, ability, stage_raw) {
                                continue;
                            }
                            let key = crate::spell::stage_body_key(state.story_stage as usize);
                            state.army_ability_channel(key, crate::spell::Body::Stage, ability, now);
                        }
                    }
                    // `ordr/episode.py:2343`: the cooldown is spent before the proc roll, and it is
                    // the same `a.ready` the lane loop charged.
                    let cd = state.army.units[army_index].cd;
                    let mut story_aura_as = hero_attack_speed(
                        &state.army.units[army_index],
                        map,
                        armed,
                    );
                    if armed {
                        story_aura_as += ub_as + aura_as_ext + state.gorosei_player_as();
                    }
                    let ready = attack_interval(
                        &state.army.units[army_index],
                        cd,
                        state.item_as,
                        story_aura_as,
                        state.spell_attack_speed(state.army.units[army_index].uid, now),
                        armed,
                    );
                    state.army.units[army_index].ready = t + ready;
                    // `NPo` + `Vco` (`:31478-31481`): when `h0C8` hits a `A904` Story Stage body,
                    // the `A0II` rider fires at `0.33 * damage` (`ATTACK_TYPE_CHAOS`,
                    // `DAMAGE_TYPE_UNIVERSAL`, `IncomingAttack::Other`) and syncs `UserData`.
                    if !killed
                        && state.config.profile == "autonomous"
                        && state.army.units[army_index].has_ability("A0II")
                        && story_phase_open(state, tick_stage)
                    {
                        let rider_level = state.army.units[army_index].ability_level("A0II");
                        let army_key = crate::spell::body_key(crate::spell::Body::Army(uid));
                        let hits_so_far = state
                            .spell_user_data
                            .get(&army_key)
                            .copied()
                            .map(|v| v.max(0) as u32)
                            .unwrap_or(state.army.units[army_index].a0ii_hits);
                        if let Some((_, damage, next)) =
                            crate::nav::a0ii_rider(rider_level, hits_so_far)
                        {
                            state.army.units[army_index].a0ii_hits = next;
                            state.spell_user_data.insert(army_key, next as i32);
                            self.story_world_valid = false;
                            let stage_key =
                                crate::spell::stage_body_key(state.story_stage as usize);
                            let inc = 1.0 + state.spell_damage_increase(stage_key, now);
                            let stage_dmg = damage * 0.33 * inc;
                            self.spell_stage_damaged(state, Some(army_index), stage_dmg, now);
                            if state.damage_story_at(stage_dmg, IncomingAttack::Other, now) {
                                killed = true;
                            }
                            self.sync_army_tracking(state.army.units.len());
                        }
                    }
                    // `attacker_skill(a, skills(), config.trait_effect_track)`: the trait track is
                    // the same one the lane path resolves, not the raw type-level proc.
                    // FOUNDATION checkpoint 15: a ported map handler fires on the stage too
                    // (`ILt` registers `Player(5)`, `:85273`), replacing the fixed proc row.
                    let mut lane_side = BTreeMap::new();
                    let spelled = self.spell_on_attack(
                        state,
                        army_index,
                        crate::spell::Body::Stage,
                        &mut lane_side,
                        now,
                    );
                    self.sync_army_tracking(state.army.units.len());
                    if armed && raw == "h07I" {
                        sync_a0rl_bloodlust(state, uid, now, spelled);
                    }
                    if !lane_side.is_empty() {
                        state
                            .spell_errors
                            .push(format!("{raw}: stage-side handler reached the lane"));
                    }
                    let skill = if spelled {
                        None
                    } else {
                        attacker_skill(&state.army.units[army_index], &map.skills, trait_track)
                    };
                    if let Some(skill) = skill {
                        if state.rng.random() < skill.chance {
                            // FOUNDATION 2026-11-17: a story proc reduces with the same constant
                            // the stage hit above uses.
                            let proc_k = if armed {
                                map.misc.defense_armor()
                            } else {
                                crate::misc::STOCK_DEFENSE_ARMOR
                            };
                            if armed && (0..14).contains(&state.story_stage) {
                                let stage_raw = STAGES[state.story_stage as usize].unit;
                                let s_key = crate::spell::stage_body_key(state.story_stage as usize);
                                let ak = skill
                                    .attack
                                    .as_deref()
                                    .and_then(crate::misc::AttackKind::from_jass);
                                let incoming = match ak {
                                    Some(
                                        crate::misc::AttackKind::Spells
                                        | crate::misc::AttackKind::Magic,
                                    ) => IncomingAttack::Magic,
                                    Some(crate::misc::AttackKind::Pierce) => {
                                        IncomingAttack::Piercing
                                    }
                                    _ => IncomingAttack::Other,
                                };
                                let type_factor = map.type_multiplier_kind(ak, stage_raw);
                                let a04r = state.stage_a04r_scale(map, incoming);
                                let inc = 1.0 + state.spell_damage_increase(s_key, now);
                                let proc = proc_combat_damage_typed_for(
                                    &skill,
                                    state.stage_armor(map, now),
                                    &mut state.shared,
                                    proc_k,
                                    type_factor,
                                    true,
                                ) * a04r
                                    * inc;
                                self.spell_stage_damaged(state, Some(army_index), proc, now);
                                if state.damage_story_at(proc, incoming, now) {
                                    killed = true;
                                }
                            } else {
                                let proc = proc_combat_damage(
                                    &skill,
                                    state.story_armor,
                                    &mut state.shared,
                                    proc_k,
                                );
                                self.spell_stage_damaged(state, Some(army_index), proc, now);
                                state.damage_story_at(proc, IncomingAttack::Magic, now);
                            }
                            self.sync_army_tracking(state.army.units.len());
                        }
                    }
                    // `ordr/episode.py:2348-2352`, `:2374`: a completion ends the tick's story
                    // phase, so at most one stage falls per tick even with many idle attackers.
                    if killed || !story_phase_open(state, tick_stage) {
                        if armed {
                            self.unit_story_travel.fill(0.0);
                            self.unit_at_oc.fill(false);
                            state.unit_story_travel.clear();
                            state.story_travel = 0.0;
                            self.last_state_story_travel = 0.0;
                            self.aura_dirty = true;
                            self.lane_armors_valid = false;
                            self.story_world_valid = false;
                        }
                        break;
                    }
                }
                self.story_world_caching = false;
                self.story_world_valid = false;
            }
        }

        // FOUNDATION checkpoint 57: the army's own kit - the standing `cast:<uid>` orders, the
        // phoenix-fire volleys and the tornado's building-only pulse. `autonomous` only, so the
        // compat golden replay never reads it.
        self.run_army_kit(state, t, story_contact);
        self.sync_army_tracking(state.army.units.len());

        // In-combat shops.
        if !self.graduated {
            if self.high < HIGH_STOCK && t - self.high_t >= HIGH_RESTOCK {
                self.high += 1;
                self.high_t = t;
            }
            let high_unlocked = state.config.profile != "autonomous"
                || state.mission_techs.contains("R009")
                || state.search_unlocked;
            if self.auto_shop && high_unlocked && self.high > 0 && i64::from(state.gold) >= HIGH_COST {
                if self.high == HIGH_STOCK {
                    self.high_t = t;
                }
                self.high -= 1;
                state.gold -= HIGH_COST as i32;
                let won = high_gamble(&mut state.rng);
                state.gold += won as i32;
                self.high_won += won;
                if self.high_won >= HIGH_CAP {
                    self.graduated = true;
                }
            }
        }
        if !self.graduated && self.cheap < 1 && t - self.cheap_t >= CHEAP_RESTOCK {
            self.cheap = 1;
        }
        if self.auto_shop
            && !self.graduated
            && self.cheap > 0
            && i64::from(state.gold) >= CHEAP_COST
        {
            self.cheap = 0;
            self.cheap_t = t;
            state.gold += (cheap_gamble(&mut state.rng) - CHEAP_COST) as i32;
        }

        // The 미션 shop's two timers run on game time and poll the boss row, so they advance at
        // every tick like the map's `Gg`/`mg` timers. A row the 60 s deadline kills runs the same
        // death handlers a `KillUnit` would (`tso` `:19411` is `ShowUnit`+`KillUnit`).
        let now = self.round_game_t0 + t;
        for dead in state.mission_tick(now) {
            self.lane_row_died(state, &dead, t);
        }

        self.t = t + dt;
        // The stun shares the round clock: `is_stunned(t)` is read against the tick time, so every
        // army stun advances one `dt` per tick exactly like `ready`.
        for attacker in &mut state.army.units {
            attacker.stun.tick(dt);
        }
        // The map's 0.02 s activation timer runs on game time, so it is advanced at every simulated
        // tick (not only at the round boundary); the replacement joins the army at the next tick.
        state.advance_evolution_to(self.round_game_t0 + self.t);
        self.sync_army_tracking(state.army.units.len());
        false
    }

    /// `finish()`: write the round scalars back exactly once.
    pub fn finish(&mut self, state: &mut EpisodeState) {
        if self.finished {
            panic!("round already finished");
        }
        if !self.loop_done {
            panic!("finish() before the round loop completed");
        }
        self.finished = true;
        state.army_live_pos.clear();
        let length = self.length;
        if let Some(boss) = &self.boss_raw {
            let row = state
                .line
                .iter()
                .find(|row| !row.is_mission && row.boss_raw.as_deref() == Some(boss.as_str()));
            state.boss_hp_left = row.map(|row| row.hp);
            state.boss_max_hp = self.boss_max_hp;
            if state.boss_hp_left.is_some() {
                self.boss_timeout = true;
                // `Vfo` (:31503-:31515), a condition of the round-end trigger `yk` (:84031): on a
                // boss round every player whose `Ct` counter is still non-zero is eliminated
                // ("보스를 시간내에 잡지 못해 패배"). `Ct` is +1 at the boss spawn (:52235 /
                // :58292) and -1 only in the boss death handler (:74252, trigger `rF` :84032 /
                // :85458), so a boss row still in the line at round end is exactly `Ct != 0`.
                if !self.lost && !state.config.oracle_compat {
                    self.lost = true;
                }
            }
        }
        self.high_t -= length;
        self.cheap_t -= length;
        state.deaths = self.deaths;
        state.deaths_lost = self.deaths_lost;
        state.lost = self.lost;
        if self.lost {
            // `Ult` `:30458-:30492` runs for the eliminated player; player 0 is lane 0.
            state.evolution_eliminate(0);
        }
        state.boss_timeout = self.boss_timeout;
        state.max_count = self.max_count;
        state.high = self.high;
        state.high_t = self.high_t;
        state.high_won = self.high_won;
        state.cheap = self.cheap;
        state.cheap_t = self.cheap_t;
        state.graduated = self.graduated;
        state.have_r00h = self.have_r00h;
        state.researched = self.researched;
        if state.config.profile == "autonomous" {
            for (i, u) in state.army.units.iter().enumerate() {
                if u.uid == 0 {
                    continue;
                }
                if self.unit_story_travel.get(i).copied().unwrap_or(0.0) > 1e-9 {
                    state.unit_story_travel.insert(u.uid, self.unit_story_travel[i]);
                } else {
                    state.unit_story_travel.remove(&u.uid);
                }
                if self.unit_story_return.get(i).copied().unwrap_or(0.0) > 1e-9 {
                    state.unit_story_return.insert(u.uid, self.unit_story_return[i]);
                } else {
                    state.unit_story_return.remove(&u.uid);
                }
                if self.unit_hidden_return.get(i).copied().unwrap_or(0.0) > 1e-9 {
                    state.hidden_return_until.insert(u.uid, self.unit_hidden_return[i]);
                } else {
                    state.hidden_return_until.remove(&u.uid);
                }
            }
        }
    }

    /// The values the mask needs while a round is live (`available_research` reads them).
    pub fn have_r00h(&self) -> bool {
        self.have_r00h
    }
}

/// Whether this tick's story phase is still fighting the stage it started on (`tick_stage`).
///
/// A stage that falls anywhere inside the tick's army loop ends the phase: every completion resets
/// the walk and the next body is a fresh engagement (`ordr/episode.py:2348-2352`, `:2374`, at most
/// one stage falls per tick), and the last completion leaves `story_stage` at `STAGES.len()`, an
/// index nothing may read. Run #44464977752 (2026-11-19, `easy/off`, 16 episodes per update) read
/// `STAGES[14]` from the loop's armour scaling after the stage fell on a spell-side hit and the
/// process died with `index out of bounds: the len is 14 but the index is 14`.
pub(crate) fn story_phase_open(state: &EpisodeState, tick_stage: i64) -> bool {
    state.story_stage == tick_stage && state.story_pending < 0
}

pub(crate) fn boss_reward(boss: &str) -> Option<(i64, i64, Option<&'static str>)> {
    match boss {
        "o01V" => Some((600, 2, None)),
        "o01W" => Some((1500, 2, Some("R00H"))),
        "o01X" => Some((2500, 3, None)),
        "o01Y" => Some((4000, 4, None)),
        "o01Z" => Some((4500, 4, None)),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) fn proc_amount(amount: f64, armor: f64, damage_type: Option<&str>) -> f64 {
    proc_amount_with(
        amount,
        armor,
        damage_type,
        crate::misc::STOCK_DEFENSE_ARMOR,
    )
}

/// [`proc_amount`] with an explicit `DefenseArmor` constant.
///
/// The map's `war3mapMisc.txt` sets `DefenseArmor=0.02`, and the direct lane hit already reduces
/// with that constant ([`crate::misc::armor_multiplier_with`]). A policy run reduces a proc with
/// it too (FOUNDATION 2026-11-17): the engine's armour reduction is one rule whatever deals the
/// damage, so the stock 0.06 here was the port's own reading, not the map's. `compat` keeps the
/// stock constant to stay bit-identical to the frozen oracle.
/// The 1.0-factor form, kept for the tests that pin the armour switch on its own; the lane's own
/// procs now go through [`proc_amount_typed`] with their row's attack-type factor, which is 1.0
/// under `compat` and so the same number here.
#[cfg(test)]
pub(crate) fn proc_amount_with(
    amount: f64,
    armor: f64,
    damage_type: Option<&str>,
    k: f64,
) -> f64 {
    proc_amount_typed(amount, armor, damage_type, k, 1.0)
}

/// [`proc_amount_with`] with the attack-type x defence-type factor of the call site that pays it.
///
/// A JASS damage call names both types (`UnitDamageTarget`/`UnitDamagePointLoc` take an
/// `ATTACK_TYPE_*` and a `DAMAGE_TYPE_*`), and the engine applies the first against the target's
/// `udty` before the second decides whether armour reduces ([`crate::misc::GameplayConstants::damage_bonus`]).
/// [`MapData::type_multiplier_kind`] answers that factor for a call site's literal attack type and
/// the target body's own rawcode, and 1.0 when either side does not resolve. A proc row whose
/// call site is not identified keeps 1.0 - the run does not guess a type the map does not state.
/// `A0RL` (`B05S` +4.0 AS) sync/fallback for `h07I` + `h04V` (`Vko :31583-31591`, `Mko :20766-20774`).
/// When `spell_on_attack` ran `Vko` and a non-warehoused `h04V` carries `A0RL` >= lv2, extend the
/// freshly applied `B05S` duration to 1.5s; when `spell_on_attack` rolled back or could not run,
/// apply the 15% `A0RL` Bloodlust proc directly.
fn sync_a0rl_bloodlust(state: &mut EpisodeState, uid: UnitId, now: f64, spelled: bool) {
    let h04v_level = state
        .army
        .units
        .iter()
        .filter(|u| u.raw == "h04V" && !u.has_ability("A0TJ") && u.has_ability("A0RL"))
        .map(|u| u.ability_level("A0RL"))
        .max()
        .unwrap_or(0);
    let dur = if h04v_level >= 2 { 1.5 } else { 1.25 };
    let key = crate::spell::body_key(crate::spell::Body::Army(uid));
    let b05s = crate::spell::type_id("B05S");
    if spelled {
        if h04v_level >= 2 {
            if let Some(buff) = state
                .spell_buffs
                .get_mut(&key)
                .and_then(|m| m.get_mut(&b05s))
            {
                if (buff.from - now).abs() <= 1e-9 {
                    buff.level = h04v_level as i32;
                    buff.until = now + dur;
                }
            }
        }
        return;
    }
    let already_buffed = state
        .spell_buffs
        .get(&key)
        .and_then(|m| m.get(&b05s))
        .is_some_and(|b| b.active(now));
    if already_buffed {
        return;
    }
    let proc_hit = if state.shared.state() != 0 {
        state.shared.mto(1, 100) <= 15
    } else {
        state.rng.randint(1, 100) <= 15
    };
    if proc_hit {
        state.spell_buffs.entry(key).or_default().insert(
            b05s,
            crate::spell::Buff {
                kind: crate::spell::BuffKind::Bloodlust { attack_speed: 4.0 },
                level: h04v_level.max(1) as i32,
                from: now,
                until: now + dur,
            },
        );
    }
}

#[allow(dead_code)]
pub(crate) fn proc_amount_typed(
    amount: f64,
    armor: f64,
    damage_type: Option<&str>,
    k: f64,
    type_factor: f64,
) -> f64 {
    proc_amount_typed_for(amount, armor, damage_type, k, type_factor, false)
}

/// [`proc_amount_typed`] with `autonomous` armor-bypass semantics (`DAMAGE_TYPE_ENHANCED` bypasses
/// armor under `autonomous`, reducing only `DAMAGE_TYPE_NORMAL`).
pub(crate) fn proc_amount_typed_for(
    amount: f64,
    armor: f64,
    damage_type: Option<&str>,
    k: f64,
    type_factor: f64,
    autonomous: bool,
) -> f64 {
    let reduces = if autonomous {
        damage_type == Some("DAMAGE_TYPE_NORMAL")
    } else {
        damage_type.is_none()
            || damage_type == Some("DAMAGE_TYPE_NORMAL")
            || damage_type == Some("DAMAGE_TYPE_ENHANCED")
    };
    amount
        * type_factor
        * if reduces {
            crate::misc::armor_multiplier_with(armor, k)
        } else {
            1.0
        }
}

pub(crate) fn proc_combat_damage(
    skill: &ProcSkill,
    armor: f64,
    shared: &mut SharedOi,
    k: f64,
) -> f64 {
    proc_combat_damage_typed(skill, armor, shared, k, 1.0)
}

/// [`proc_combat_damage`] with the target body's attack-type x defence-type factor.
///
/// Checkpoint 59: a proc row's own call site names its `ATTACK_TYPE_*` (`SKILL_ROWS`), and the
/// engine multiplies by that attack type's row against the target's defence type before deciding
/// whether armour reduces. The factor belongs to the **body** the hit lands on, so the lane's AoE
/// procs read it per row; `1.0` is the compat reading (no type, no table).
#[allow(dead_code)]
pub(crate) fn proc_combat_damage_typed(
    skill: &ProcSkill,
    armor: f64,
    shared: &mut SharedOi,
    k: f64,
    type_factor: f64,
) -> f64 {
    proc_combat_damage_typed_for(skill, armor, shared, k, type_factor, false)
}

pub(crate) fn proc_combat_damage_typed_for(
    skill: &ProcSkill,
    armor: f64,
    shared: &mut SharedOi,
    k: f64,
    type_factor: f64,
    autonomous: bool,
) -> f64 {
    let factor = rolled_factor(skill.lo, skill.hi, shared);
    proc_amount_typed_for(
        skill.damage * factor,
        armor,
        skill.damage_type.as_deref(),
        k,
        type_factor,
        autonomous,
    )
}

/// `env._advance_end`: round increment then income for the next round.
pub fn advance_end(state: &mut EpisodeState) {
    if state.lost {
        return;
    }
    let played = state.round;
    // Round-35 story deadline (`o0o` `ffo==35`, `ffo=Dk` :62224; :62253-:62302). Easy and normal
    // have no branch; hard/hell/god/nightmare are eliminated at the END of round 35 unless `rv` has
    // passed 9/11/12/13. Only meaningful with the story simulated -- with the story off no stage is
    // ever cleared, so the check would be an unconditional round-35 loss (the oracle gates it the
    // same way, `ordr/episode.py:2035-2036`).
    if state.config.story_track != "off" && played == 35 {
        if let Some(threshold) = story_deadline(state.config.difficulty) {
            if state.story_rv <= threshold {
                state.lost = true;
                return;
            }
        }
    }
    state.round += 1;
    // The round-end handler's `ffo==30` and `ffo==40` branches (`o0o`, `:62245-:62250` and
    // `:62311-:62316`), keyed on the round just played: round 30 grants `R00I` (the 바제스 ticket
    // `H0AO`'s `ureq`) and retires `H0AQ` (`SetPlayerUnitAvailableBJ($48304151,false,...)`), round 40
    // grants `R018` (피카 `H0AR`'s) and retires `H0AO`. That is the tips' 와포루 `21 ~ 30 라운드` and
    // 바제스 `31 ~ 40 라운드`.
    match played {
        30 => {
            state.mission_techs.insert("R00I".to_owned());
            state.mission_retired.insert("H0AQ".to_owned());
        }
        40 => {
            state.mission_techs.insert("R018".to_owned());
            state.mission_retired.insert("H0AO".to_owned());
        }
        _ => {}
    }
    // `o0o` :62327 `if ffo==65 then` / :62332 `set qp[t0o]=iv[t0o]`: the line count is copied
    // into `qp` once, when the round just played was 65 and the next round is 66. The oracle
    // snapshots at the same point (`env.py` `self.r == UCZ_SNAPSHOT_DK + 1`), so the value both
    // sides read at the clear transition is identical.
    if state.round == 66 {
        state.qp = state.line.len() as i64;
    }
    state.fuses_this_round = 0;
    // The round's whole length has now elapsed on the game clock (evolution contract section 2).
    state.game_time += f64::from(state.config.round_seconds(played));
    state.advance_evolution();
    state.story_tick(state.game_time);
    // `qfo` (`:66170`) grants `R00G` on `bk` at round 15; also populate here on transitioning
    // 14 -> 15 so round-15 shop decisions (`gamble_h06D`, `mission:H0AU`) see `R00G` immediately.
    if state.round == 15 {
        state.mission_techs.insert("R00G".to_owned());
    }
    // `qfo` `:66137-:66139`: at rounds 10, 20, 30, 40, 50 (`Dk` divisible by 10, <=50), spawn `SS`
    // (`:934` 4 + `:36570` `M9o=1` = 5) buried treasures inside `Xc` (`Vwt :66077-:66087`).
    if state.config.profile == "autonomous" && matches!(state.round, 10 | 20 | 30 | 40 | 50) {
        for _ in 0..5 {
            state.treasures.push_rect(
                crate::hidden::TREASURE_RECT.0,
                crate::hidden::TREASURE_RECT.1,
                &mut state.shared,
            );
        }
        state.oi = state.shared.state();
    }
    // `qfo` (`:66148-:66190`, `:80830` on round-start trigger `bk` alongside `M0o` `:80841`):
    // - `Hfo == 10` calls `r5t(Player(0))` (`:66088-:66112`): +1 trait at `eE >= 5`, +1 `e0IX` wisp
    //   at `eE >= 10`, +1 trait at `eE >= 15`, +1 lumber at `eE >= 20`, +1 trait at `eE >= 25`.
    // - `Hfo == 31` calls `u5t(Player(0))` (`:66113-:66132`): +3 `e0IX` wisps at `eE >= 40`, else
    //   +2 at `eE >= 35`, else +1 at `eE >= 30`.
    let cc = state.config.clear_count;
    if cc > 0 {
        if state.round == 10 {
            if cc >= 5 {
                state.traits += 1;
            }
            if cc >= 10 {
                crate::env::grant_e0ix(state, 1);
            }
            if cc >= 15 {
                state.traits += 1;
            }
            if cc >= 20 {
                state.lumber += 1;
            }
            if cc >= 25 {
                state.traits += 1;
            }
        } else if state.round == 31 {
            if cc >= 40 {
                crate::env::grant_e0ix(state, 3);
            } else if cc >= 35 {
                crate::env::grant_e0ix(state, 2);
            } else if cc >= 30 {
                crate::env::grant_e0ix(state, 1);
            }
        }
    }
    // `M0o` (:19844-:19891, `:80841`, `:84045`): attached to round-END trigger `yk` (NOT `bk`), so
    // it fires after `Dk==50` (`played == 50`, post-Sengoku) when `gp` (`Lp>=3`): zeroes `wp` death
    // credits, retires `H0AO..H0AU`, grants `AUt(Player, Gp)` (`e015` legendary wisps: 2 Hard/Hell,
    // 1 God, 0 Nightmare), starts the 70 s New World countdown (`TimerStart(Mk,70.,false,CH)` :19888),
    // and on God/Nightmare triggers `Fft` Gorosei unless Nika (`nv == 2`) is built.
    let m0o_due = if state.config.oracle_compat {
        state.round == 50
    } else {
        played == 50
    };
    if m0o_due
        && matches!(
            state.config.difficulty,
            Difficulty::Hard | Difficulty::Hell | Difficulty::God | Difficulty::Nightmare
        )
    {
        state.deaths = 0;
        if state.config.profile == "autonomous" {
            for ticket in ["H0AO", "H0AP", "H0AQ", "H0AR", "H0AS", "H0AT", "H0AU"] {
                state.mission_retired.insert(ticket.to_owned());
            }
            let gp = match state.config.difficulty {
                Difficulty::Hard | Difficulty::Hell => 2,
                Difficulty::God => 1,
                _ => 0,
            };
            state.held_e015 += gp;
            if matches!(
                state.config.difficulty,
                Difficulty::God | Difficulty::Nightmare
            ) {
                state.activate_gorosei();
            }
            state.game_time += 70.0;
            state.advance_evolution();
            state.story_tick(state.game_time);
        }
    }
    // `o0o` `:62234-:62242`: `elseif ffo==24 then` with `if (not Wv[t0o])and CO[t0o]then call mco(t0o)`.
    // `mco` `:62207-:62222` sets Av=1 and pays the `pPo` retro grant `:5679-:5685`; a chosen 항법
    // (`navigation` Some) is `Wv` true, so it is skipped. It runs before the income pass, as in the
    // oracle's `_advance_end` (mco at `env.py:2418`, income after it).
    if played == crate::nav::TIMEOUT_ROUND && state.navigation.is_none() {
        state.mco_default();
    }
    if state.round < state.end_round() {
        state.income();
    }
    // `T0o`/`L0o` pay the 도움소's per-round mana (`:22162-:22164`); `kc_mana_gain` owns the formula.
    // `:22164` adds `sro` to the live value; only the per-grant `sro` is clamped, and the `if sro>$64
    // then set sro=$64` guard sits at `:22162`. The pool bound is the engine's `umpm`, which
    // `war3map.w3u` gives h08A as 10000.
    if let Some(gain) = crate::nav::kc_mana_gain("e0ix", Some(state.round)) {
        state.kc.mana = (state.kc.mana + gain).min(crate::episode::H08A_MANA_POOL);
    }
    // `h08A` passive mana regeneration (`umpr=0.30` * `1.70` when `R037`), plus `AI15` (`R035` +0.2/s)
    // and `AI18` (`R03A` +0.5/s) over the round just played, autonomous only so compat goldens are untouched.
    if state.config.profile == "autonomous" {
        let mut kc_rate = 0.30;
        if state.techs.contains("R037") {
            kc_rate *= 1.70;
        }
        if state.techs.contains("R035") {
            kc_rate += 0.2;
        }
        if state.techs.contains("R03A") {
            kc_rate += 0.5;
        }
        if kc_rate > 0.0 {
            let secs = f64::from(state.config.round_seconds(played));
            state.kc.mana = (state.kc.mana + kc_rate * secs).min(crate::episode::H08A_MANA_POOL);
        }
        // Hidden target cleanup & living target `uhpr` regen (`n00E` 200/s, `n00F` 25000/s, `n00G` 40000/s).
        let played_secs = f64::from(state.config.round_seconds(played));
        let active_target = if state.hidden_air_raid.is_empty() {
            if state.hidden_active_target.take().is_some() {
                state.hidden_travel.clear();
            }
            None
        } else {
            state.hidden_active_target.clone()
        };
        for (name, _, _, _, deadline) in crate::episode::HIDDEN_TARGETS {
            if state.hidden_done.contains(*name) || active_target.as_deref() == Some(*name) {
                continue;
            }
            if deadline.is_some_and(|d| played >= d) {
                continue;
            }
            let Some(raw) = crate::hidden::target_raw(name) else {
                continue;
            };
            let regen = state.map.spell_life(raw).map(|(_, r)| r).unwrap_or(0.0);
            if regen <= 0.0 {
                continue;
            }
            let max_hp = state.hidden_max_hp(name);
            if let Some(hp) = state.hidden_hp.get_mut(*name) {
                if *hp > 0.0 && *hp < max_hp {
                    *hp = (*hp + regen * played_secs).min(max_hp);
                }
            }
        }
    }
}

#[cfg(test)]
mod wave4_combat_tests {
    use super::*;

    #[test]
    fn proc_amount_typed_for_enhanced_bypasses_armor_only_in_autonomous() {
        let compat = proc_amount_typed_for(1000.0, 50.0, Some("DAMAGE_TYPE_ENHANCED"), 0.02, 1.0, false);
        let auto = proc_amount_typed_for(1000.0, 50.0, Some("DAMAGE_TYPE_ENHANCED"), 0.02, 1.0, true);
        let normal_auto = proc_amount_typed_for(1000.0, 50.0, Some("DAMAGE_TYPE_NORMAL"), 0.02, 1.0, true);
        assert!((compat - 500.0).abs() < 1e-9, "compat reduces ENHANCED by armor");
        assert!((auto - 1000.0).abs() < 1e-9, "autonomous ENHANCED bypasses armor");
        assert!((normal_auto - 500.0).abs() < 1e-9, "autonomous NORMAL still reduces by armor");
    }
}
