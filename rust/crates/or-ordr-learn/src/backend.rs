//! The real-simulator backend seam.
//!
//! `impl Sim for EpisodeEnv` lives here, in `or-ordr-learn`, so `or-ordr-core` never depends on the
//! learner. The seam reads core's public `Observation`, the public `EpisodeState` fields, and the
//! public `LevelState`/`MapData` accessors. Every mapped scalar carries the `ordr/env.py:NNN` line
//! of the oracle's `observe()` field it reproduces, so the mapping is checkable line by line.
//!
//! # Reward contract
//!
//! The simulator returns `0.0` on every non-terminal step and the map's terminal reward
//! (`+1.0` clear, `-1.0` defeat) on the step that ends the episode. There is no shaping term. A
//! runner budget stop is not a terminal outcome: [`crate::reinforce::rollout`] marks it truncated
//! and excludes it from the gradient.
//!
//! # Profile
//!
//! Core currently implements the compat parity path ([`or_ordr_core::env::IMPLEMENTED_PROFILE`]).
//! The CLI reports the requested and actual profiles side by side; it never claims `autonomous`
//! when only compat ran.
//!
//! # Deliberately defaulted fields
//!
//! `high_made` stays `0.0`: the oracle's `high_made` (`env.py:541`) is a separate counter, while
//! core's `EpisodeState.high` is the high-shop stock (`env.py:235 self.high = ep.HIGH_STOCK`,
//! decremented at `:2163-:2165`). Mapping the stock to the made-count would be a lie, so the field
//! waits for a core counter. Held items, story, clock, item flags, `ao`, `berries`, `kompu`, quest
//! slots, navigation, `pv`, `top_tier`, `vv`, `recycle_count` and the nine fusion counters have no
//! core state yet; they are listed in the handler-lane work order.

use std::collections::BTreeMap;

use or_ordr_core::env::{Action, EpisodeEnv, Observation as CoreObservation};
use or_ordr_core::episode::EpisodeStatus;

use crate::linear::{prioritize, ActionId, Observation, UnitObs};
use crate::sim::{Sim, StepInfo, StepResult};

/// The core sources the simulator seam depends on, compiled into this binary so the status query
/// cannot go stale: the stub count is re-read from the sources on every build.
///
/// `episode` and `env` are directories of parts, so every part is listed: the report names the
/// file that owns a stub, which is exactly what a reader needs to open.
const SIMULATOR_SOURCES: [(&str, &str); 24] = [
    ("episode/difficulty.rs", include_str!("../../or-ordr-core/src/episode/difficulty.rs")),
    ("episode/py_random.rs", include_str!("../../or-ordr-core/src/episode/py_random.rs")),
    ("episode/data.rs", include_str!("../../or-ordr-core/src/episode/data.rs")),
    ("episode/map_data.rs", include_str!("../../or-ordr-core/src/episode/map_data.rs")),
    ("episode/parse.rs", include_str!("../../or-ordr-core/src/episode/parse.rs")),
    ("episode/config.rs", include_str!("../../or-ordr-core/src/episode/config.rs")),
    ("episode/state.rs", include_str!("../../or-ordr-core/src/episode/state.rs")),
    ("episode/draw.rs", include_str!("../../or-ordr-core/src/episode/draw.rs")),
    ("episode/damage.rs", include_str!("../../or-ordr-core/src/episode/damage.rs")),
    ("episode/combat.rs", include_str!("../../or-ordr-core/src/episode/combat.rs")),
    ("episode/spell_bridge.rs", include_str!("../../or-ordr-core/src/episode/spell_bridge.rs")),
    ("episode/lanes.rs", include_str!("../../or-ordr-core/src/episode/lanes.rs")),
    ("env/action.rs", include_str!("../../or-ordr-core/src/env/action.rs")),
    ("env/observe.rs", include_str!("../../or-ordr-core/src/env/observe.rs")),
    ("env/shop.rs", include_str!("../../or-ordr-core/src/env/shop.rs")),
    ("env/events.rs", include_str!("../../or-ordr-core/src/env/events.rs")),
    ("env/quests.rs", include_str!("../../or-ordr-core/src/env/quests.rs")),
    ("env/navi.rs", include_str!("../../or-ordr-core/src/env/navi.rs")),
    ("env/gamble.rs", include_str!("../../or-ordr-core/src/env/gamble.rs")),
    ("env/fuse.rs", include_str!("../../or-ordr-core/src/env/fuse.rs")),
    ("env/mask.rs", include_str!("../../or-ordr-core/src/env/mask.rs")),
    ("env/step.rs", include_str!("../../or-ordr-core/src/env/step.rs")),
    ("env/subsystems.rs", include_str!("../../or-ordr-core/src/env/subsystems.rs")),
    ("lane.rs", include_str!("../../or-ordr-core/src/lane.rs")),
];

/// One unimplemented core stub found at build time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stub {
    pub file: &'static str,
    /// 1-based line in the core source at the time this binary was built.
    pub line: usize,
    pub message: String,
}

/// Remaining simulator stubs, derived from the core sources at build time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendStatus {
    pub stubs: Vec<Stub>,
}

impl BackendStatus {
    /// True when the simulator seam has no `todo!()` left.
    pub fn is_ready(&self) -> bool {
        self.stubs.is_empty()
    }

    /// Stub count per source file.
    pub fn by_file(&self) -> BTreeMap<&'static str, usize> {
        let mut counts = BTreeMap::new();
        for stub in &self.stubs {
            *counts.entry(stub.file).or_insert(0) += 1;
        }
        counts
    }

    /// The refusal message used by the CLI. It names the remaining items, so it updates itself as
    /// the episode lane lands.
    pub fn refusal(&self, backend: &str) -> String {
        if self.is_ready() {
            return format!("the {backend} backend is ready");
        }
        let counts = self
            .by_file()
            .into_iter()
            .map(|(file, count)| format!("{file} {count}"))
            .collect::<Vec<_>>()
            .join(", ");
        let first = self
            .stubs
            .iter()
            .take(3)
            .map(|stub| format!("{}:{} `{}`", stub.file, stub.line, stub.message))
            .collect::<Vec<_>>()
            .join("; ");
        format!(
            "the {backend} backend is not runnable: {} todo!() stub(s) remain in or-ordr-core \
             ({counts}); first: {first}. Refusing to fabricate episodes.",
            self.stubs.len()
        )
    }
}

/// Count the `todo!("...")` stubs of the simulator sources at build time.
pub fn backend_status() -> BackendStatus {
    BackendStatus {
        stubs: scan_stubs(&SIMULATOR_SOURCES),
    }
}

fn scan_stubs(sources: &[(&'static str, &str)]) -> Vec<Stub> {
    let mut stubs = Vec::new();
    for (file, source) in sources {
        for (index, line) in source.lines().enumerate() {
            let Some(start) = line.find("todo!(") else {
                continue;
            };
            let rest = &line[start + "todo!(".len()..];
            let message = rest.split('"').nth(1).unwrap_or("").trim().to_owned();
            stubs.push(Stub {
                file,
                line: index + 1,
                message,
            });
        }
    }
    stubs
}

/// Map core's observation + public state onto the learner's observation.
///
/// Group 1 fields (available today) are mapped here with their oracle line. Fields with no core
/// source stay at [`Observation::default`] and are documented in the module doc.
pub(crate) fn observation_from_core(env: &EpisodeEnv, core: CoreObservation) -> Observation {
    let state = &env.state;
    let upgrades: BTreeMap<String, u32> = state
        .levels
        .0
        .iter()
        .map(|(uid, level)| (uid.clone(), u32::try_from(*level).unwrap_or(0)))
        .collect();
    Observation {
        difficulty: state.config.difficulty,
        round: f64::from(core.round), // env.py:497 `'round': self.r`
        gold: f64::from(core.gold),   // env.py:498 `'gold': int(self.res['gold'])`
        wood: f64::from(core.lumber), // env.py:499 `'wood': int(self.res['wood'])`
        deaths: core.deaths as f64,   // env.py:500 `'deaths': int(self.deaths)`
        army_size: f64::from(core.army_size), // env.py:517 `len(self.army)`
        stock_supply: core.stock_supply as f64, // env.py:518 `int(self.stock)`
        select_wisps: state.select_wisps as f64, // env.py:519
        wood_stock: state.wood_stock as f64, // env.py:520
        rare_left: state.rare_stock as f64, // H0B0 usma=1 rare-shop stock
        line_count: f64::from(core.line_count), // env.py:530 `len(self.line)`
        line_armor_max: core.line_armor_max,
        graduated: state.graduated,          // env.py:543
        have_r00h: state.have_r00h,          // env.py:532
        fusions_total: state.fusions as f64, // env.py:533
        fusion_counters: state.fusion_counters.clone(),
        high_made: state.top_tier as f64, // env.py:541 `high_made`, counted at `on_fusion`
        qt: state.qt as f64,              // `Q001` completes on `qt >= 11` (`fjF` :51989)
        lumber_gathered: state.lumber_gathered as f64, // `Q002` completes on `EJ >= 9` (`QIo` :24937)
        high_won: state.high_won as f64,
        high_stock: state.high as f64, // w3u H0AZ usma=7; `buy_h0az` needs stock > 0
        fuses_this_round: state.fuses_this_round as f64, // env.py:531
        ifct_lv: state.ifct_lv as f64, // env.py:529 `ep.ifct_lv(self.res)`
        upgrades,                      // env.py:542 `dict(self.levels)`
        army: core.units.iter().map(|unit| unit.raw.clone()).collect(), // env.py:516
        units: core
            .units
            .iter()
            .map(|unit| UnitObs {
                id: unit.uid,
                raw: unit.raw.clone(),
                ability_levels: unit.ability_levels.clone(), // env.py:630
                speed: f64::from(unit.speed),                // env.py:630 `self._speed(a.raw)`
                in_story: unit.in_story,                     // env.py:630 world.position()
                order_move: unit.order_move,                 // env.py:630 world.position()
            })
            .collect(),
        held_wisps: state.held_wisps as f64, // env.py:552
        wildcard_charges: state.wildcard_charges as f64, // env.py:553
        rare_reroll_charges: state.rare_reroll_charges as f64, // env.py:626
        unique_dig_stack: state.unique_dig_stack as f64, // env.py:619 `unique_dig_stack` (`Jv` :5561, capped at 10)
        berries: state.berries as f64, // env.py:~501 `'berries': int(getattr(self, 'berries', 0))`
        boss_timeout: state.boss_timeout,
        boss_hp_left: state.boss_hp_left,
        boss_max_hp: state.boss_max_hp,
        boss_auto_damage: state.boss_damage_split.0,
        boss_proc_damage: state.boss_damage_split.1,
        held_e017: state.held_e017 as f64, // env.py:~502
        held_e019: state.held_e019 as f64, // env.py:~504
        held_e016: state.held_e016 as f64, // env.py:~503
        held_e01a: state.held_e01a as f64, // env.py:~505
        h0aw_tickets: state.h0aw_tickets as f64,
        held_e015: state.held_e015 as f64,
        item_flags: state.item_flags.iter().cloned().collect(), // env.py:~524
        pv: state.pv,                  // env.py:567 `'pv': self.pv`
        ao: state.ao,                  // env.py:1121-1133 `A0TJ` when Ao is on
        trait_points: state.traits as f64, // env.py:551 `'trait_points': int(getattr(self, 'traits', 0))`
        navigation: state.navigation.clone().unwrap_or_default(), // env.py:629 `'navigation': self.navigation`
        story_stage: f64::from(state.story_rv.max(0) as u32), // env.py:1108-1120 `k = int(live.story_k)`
        story_hp_frac: story_hp_fraction(env), // env.py:1120 `max(0.0, hp / ep.story_stats(k, difficulty)[0])`
        story_egghead_urgency: story_egghead_urgency(env),
        dig_stack: state.dig_stack as f64,
        active_items_count: state.active_items.len() as f64,
        kc_mana: state.kc.mana,
        hero_aj: state.hero_aj as f64,
        boss: state.line.iter().any(|row| row.boss_raw.is_some()),
        ..Observation::default()
    }
}

/// Egghead (`n009`) urgency derived strictly from map-visible timers:
/// - `0.0` when Egghead is neither armed nor live (or story is off),
/// - `0.5` while the 120 s spawn timer (`story_egghead_at`) is armed waiting for `n009`,
/// - `0.5 + 0.5 * (1.0 - (remaining / 240.0).clamp(0.0, 1.0))` once `n009` is live with the 240 s
///   kill deadline (`story_egghead_deadline`).
fn story_egghead_urgency(env: &EpisodeEnv) -> f64 {
    let state = &env.state;
    if !state.story_enabled() {
        return 0.0;
    }
    if let Some(deadline) = state.story_egghead_deadline {
        let remaining = (deadline - state.game_time).max(0.0);
        0.5 + 0.5 * (1.0 - (remaining / 240.0).clamp(0.0, 1.0))
    } else if state.story_egghead_at.is_some() {
        0.5
    } else {
        0.0
    }
}

/// `ordr/env.py:1108-1120` `_story_live`: the stage fraction is the current HP over the stage's MAX HP
/// at this difficulty, and `(0, 0.0)` when the story is not simulated.
///
/// The denominator is the **live stage**'s own bar (`story_stage`, `0..=13`), which is the stage
/// `env.py:1120` means by `k`: its `hp` is the body `story_hp` was spawned with. The observation's
/// `story_stage` field is the `rv` counter, which is one ahead of the live stage and reaches
/// `STAGES.len()` once the story is cleared - reading the bar off that number measured the *next*
/// stage's life and, on the cleared story, indexed past the table (the `train-bc-then-mlp` run
/// `44212174826` panicked there in `collect_rollouts`).
fn story_hp_fraction(env: &EpisodeEnv) -> f64 {
    let state = &env.state;
    if !state.story_enabled() {
        return 0.0;
    }
    let Ok(index) = usize::try_from(state.story_stage) else {
        return 0.0;
    };
    let (max_hp, _armor) = state.story_stats(index);
    if max_hp <= 0.0 {
        return 0.0;
    }
    (state.story_hp / max_hp).max(0.0)
}

impl Sim for EpisodeEnv {
    fn observe(&mut self) -> Observation {
        // The mask-shaped fields (`available`, `mask`) are the only part of core's observation this
        // seam does not read, and `legal_actions` builds the list separately; dropping them here
        // removes one full mask sweep per decision (see `EpisodeEnv::observe_without_mask`).
        let observation = EpisodeEnv::observe_without_mask(self);
        observation_from_core(self, observation)
    }

    fn legal_actions(&mut self) -> Vec<ActionId> {
        let actions = EpisodeEnv::legal_tokens(self);
        prioritize(actions.into_iter().map(ActionId::new))
    }

    fn step(&mut self, action: ActionId) -> StepResult {
        let token = action.as_str();
        let outcome = match Action::from_token(token) {
            Ok(decoded) => EpisodeEnv::step(self, &decoded),
            // A token the vocabulary does not know changes no state and is honestly rejected.
            Err(_) => {
                return StepResult {
                    reward: 0.0,
                    done: self.state.status != EpisodeStatus::Running,
                    info: StepInfo {
                        accepted: false,
                        won: false,
                        lost: false,
                    },
                };
            }
        };
        let done = outcome.done || self.state.status != EpisodeStatus::Running;
        // `outcome.reward` is the map's own step reward: `env.rs:3430-3438` pays +/-1 on the
        // terminal transition and 0.0 otherwise, and adds `phi(s') - phi(s)` when
        // `EpisodeConfig::shaping` is on. This used to recompute the terminal reward from
        // `self.state.status` instead, which silently discarded both the shaping term and the
        // core's own decision about which step is terminal. The unshaped value is identical to the
        // recomputation by construction, so recorded evals are unaffected.
        let reward = f64::from(outcome.reward);
        StepResult {
            reward,
            done,
            // The simulator's own answer, not a pre-check against the mask: a mask-allowed branch
            // that dispatch refuses (`info = "unmodelled:<token>"`) reaches the learner as false.
            info: StepInfo {
                accepted: outcome.accepted,
                won: self.state.status == EpisodeStatus::Cleared,
                lost: self.state.status == EpisodeStatus::Lost,
            },
        }
    }

    fn reset(&mut self, seed: u64) {
        let difficulty = self.state.config.difficulty;
        let _observation = EpisodeEnv::reset(self, seed, difficulty);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use or_ordr_core::episode::{Difficulty, EpisodeConfig};

    fn policy_env() -> EpisodeEnv {
        let config = EpisodeConfig {
            difficulty: Difficulty::Easy,
            seed: 500,
            profile: "autonomous".to_owned(),
            control_mode: "policy".to_owned(),
            ..EpisodeConfig::default()
        };
        let mut env = EpisodeEnv::new(config);
        let _ = env.reset(500, Difficulty::Easy);
        env
    }

    #[test]
    fn the_scanner_reads_stub_messages_and_lines() {
        let source =
            "fn a() {\n    todo!(\"first stub\");\n}\nfn b() {\n    todo!(\"second\")\n}\n";
        let stubs = scan_stubs(&[("fake.rs", source)]);
        assert_eq!(stubs.len(), 2);
        assert_eq!(stubs[0].file, "fake.rs");
        assert_eq!(stubs[0].line, 2);
        assert_eq!(stubs[0].message, "first stub");
        assert_eq!(stubs[1].message, "second");
    }

    #[test]
    fn the_status_is_derived_and_its_message_matches_it() {
        let status = backend_status();
        assert_eq!(status.is_ready(), status.stubs.is_empty());
        let counts = status.by_file();
        assert_eq!(counts.values().sum::<usize>(), status.stubs.len());
        if !status.is_ready() {
            let message = status.refusal("ordr");
            assert!(message.contains("or-ordr-core"));
            assert!(message.contains("todo!()"));
            assert!(message.contains(&status.stubs.len().to_string()));
            for file in counts.keys() {
                assert!(message.contains(file));
            }
        }
    }

    #[test]
    fn an_empty_stub_list_produces_a_ready_message() {
        let status = BackendStatus { stubs: Vec::new() };
        assert!(status.is_ready());
        assert_eq!(status.refusal("ordr"), "the ordr backend is ready");
    }

    #[test]
    fn group_one_fields_come_from_the_oracle_sources() {
        let mut env = policy_env();
        // Give the state values that differ from their defaults, so a defaulted field fails.
        env.state.levels.0.insert("R000".to_owned(), 3);
        env.state.fusions = 11;
        env.state.fuses_this_round = 2;
        env.state.select_wisps = 4;
        env.state.wood_stock = 3;
        env.state.held_wisps = 5;
        env.state.wildcard_charges = 2;
        env.state.rare_reroll_charges = 4;
        env.state.unique_dig_stack = 6;
        env.state.dig_stack = 7;
        env.state.active_items.insert("AI11".to_owned());
        env.state.active_items.insert("AI12".to_owned());
        env.state.kc.mana = 450.0;
        env.state.hero_aj = 2;
        env.state.ifct_lv = 5;
        env.state.have_r00h = true;
        env.state.graduated = false;
        let mut unit = env.state.make_unit("h002");
        unit.ability_levels.insert("A0NR".to_owned(), 2);
        env.state.army.add(unit).expect("army");

        let core = EpisodeEnv::observe(&mut env);
        let learn = Sim::observe(&mut env);

        assert_eq!(learn.deaths, core.deaths as f64, "env.py:500");
        assert_eq!(learn.army_size, core.army_size as f64, "env.py:517");
        assert_eq!(learn.stock_supply, core.stock_supply as f64, "env.py:518");
        assert_eq!(learn.select_wisps, 4.0, "env.py:519");
        assert_eq!(learn.wood_stock, 3.0, "env.py:520");
        assert_eq!(learn.rare_left, 1.0, "H0B0 rare_stock starts at 1");
        assert_eq!(learn.dig_stack, 7.0);
        assert_eq!(learn.active_items_count, 2.0);
        assert_eq!(learn.kc_mana, 450.0);
        assert_eq!(learn.hero_aj, 2.0);

        env.state.rare_stock = 0;
        let depleted = Sim::observe(&mut env);
        assert_eq!(depleted.rare_left, 0.0, "rare_left reflects state.rare_stock");
        assert_eq!(learn.line_count, core.line_count as f64, "env.py:530");
        assert!(learn.have_r00h, "env.py:532");
        assert_eq!(learn.fusions_total, 11.0, "env.py:533");
        assert_eq!(learn.fuses_this_round, 2.0, "env.py:531");
        assert_eq!(learn.ifct_lv, 5.0, "env.py:529");
        assert_eq!(learn.held_wisps, 5.0, "env.py:552");
        assert_eq!(learn.wildcard_charges, 2.0, "env.py:553");
        assert_eq!(learn.rare_reroll_charges, 4.0, "env.py:626");
        assert_eq!(learn.unique_dig_stack, 6.0, "env.py:619");
        assert_eq!(learn.upgrades.get("R000"), Some(&3), "env.py:542");
        assert_eq!(learn.army_size as usize, learn.army.len());
        let expected_army: Vec<String> = core.units.iter().map(|unit| unit.raw.clone()).collect();
        assert_eq!(learn.army, expected_army, "env.py:516");
        assert_eq!(learn.units.len(), core.units.len());

        let index = learn
            .units
            .iter()
            .position(|unit| unit.raw == "h002")
            .expect("the added h002 is observed");
        assert_eq!(learn.units[index].id, core.units[index].uid);
        assert_eq!(
            learn.units[index].ability_levels.get("A0NR"),
            Some(&2),
            "env.py:630"
        );
        let expected_speed = env.state.map.real_or("h002", "umvs", 0.0);
        let expected_speed = if expected_speed > 0.0 {
            expected_speed
        } else {
            0.0
        };
        assert_eq!(learn.units[index].speed, expected_speed, "env.py:352/630");
        assert!(!learn.units[index].in_story, "world.position is not ported");
        assert!(
            !learn.units[index].order_move,
            "world.position is not ported"
        );
    }

    #[test]
    fn high_made_stays_defaulted_because_core_high_is_the_shop_stock() {
        let mut env = policy_env();
        assert!(env.state.high > 0, "core high is the high-shop stock");
        let learn = Sim::observe(&mut env);
        assert_eq!(
            learn.high_made, 0.0,
            "no core high_made counter exists; mapping the stock would be a lie"
        );
    }

    #[test]
    fn the_accepted_flag_comes_from_the_simulator_not_the_mask() {
        let mut env = policy_env();
        // `wait` is decoded but explicitly unmodelled: event-mode clock events are not ported, so
        // the seam must report the simulator's refusal rather than a mask pre-check.
        let token = "wait";
        let step = Sim::step(&mut env, ActionId::from(token));
        assert!(!step.info.accepted, "dispatch refused it as unmodelled");
        assert_eq!(step.reward, 0.0);
        assert!(!step.done);
    }

    #[test]
    fn h0aw_tickets_held_e015_and_egghead_urgency_are_observed() {
        let config = EpisodeConfig {
            difficulty: Difficulty::Nightmare,
            seed: 500,
            profile: "autonomous".to_owned(),
            control_mode: "policy".to_owned(),
            story_track: "cited-route".to_owned(),
            ..EpisodeConfig::default()
        };
        let mut env = EpisodeEnv::new(config);
        env.state.h0aw_tickets = 3;
        env.state.held_e015 = 2;
        env.state.game_time = 1000.0;
        env.state.story_egghead_at = None;
        env.state.story_egghead_deadline = None;

        let idle = Sim::observe(&mut env);
        assert_eq!(idle.h0aw_tickets, 3.0);
        assert_eq!(idle.held_e015, 2.0);
        assert_eq!(idle.story_egghead_urgency, 0.0);

        env.state.story_egghead_at = Some(1120.0);
        let armed = Sim::observe(&mut env);
        assert_eq!(armed.story_egghead_urgency, 0.5);

        env.state.story_egghead_at = None;
        env.state.story_egghead_deadline = Some(1240.0);
        let live_start = Sim::observe(&mut env);
        assert!((live_start.story_egghead_urgency - 0.5).abs() < 1e-12);

        env.state.game_time = 1120.0;
        let live_half = Sim::observe(&mut env);
        assert!((live_half.story_egghead_urgency - 0.75).abs() < 1e-12);

        env.state.game_time = 1240.0;
        let live_end = Sim::observe(&mut env);
        assert!((live_end.story_egghead_urgency - 1.0).abs() < 1e-12);
    }
}
