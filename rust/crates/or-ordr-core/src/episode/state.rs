//! [`EpisodeState`]: every counter the round mutates, its defaults, and the accessors and
//! helpers the rest of the module calls.

use super::*;

/// Mutable episode state. `map` is process-wide, immutable data and is not serialised.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpisodeState {
    pub config: EpisodeConfig,
    pub round: u32,
    pub gold: i32,
    pub lumber: i32,
    pub chct: i64,
    pub population: u32,
    pub status: EpisodeStatus,
    /// Raw shared-OI state, mirroring the LCG inside `shared`.
    pub oi: i32,
    pub army: Army,
    /// Army station for the player-issued order tokens. The port has no per-unit traced creation
    /// coordinate, so `attack`/`patrol`/`smart` move this one anchor: it starts at `Dc`'s centre
    /// (`:81241` `set Dc=Rect(-5024.,5600.,-4896.,5664.)`, the player-0 line spawn) and walks the
    /// map's own walk grid at the slowest mobile `umvs` ([`EpisodeState::issue_army_order`]). Not
    /// serialised: no golden snapshot carries it.
    #[serde(skip)]
    pub army_xy: (f64, f64),
    /// Live army-wide order, or `None` while the army holds station.
    #[serde(skip)]
    pub army_order: Option<ArmyOrder>,
    /// `phi(s)` of the state as the previous step left it, for potential-based shaping.
    ///
    /// `None` means "no previous potential", which is the reset state and the state carried by any
    /// deserialised snapshot; the first shaped step then reports the full `phi(s) - phi(s_0)` change
    /// rather than losing it. Not serialised: shaping is a training signal, never part of the map
    /// state, and a golden snapshot must not depend on whether shaping was on.
    #[serde(skip)]
    pub shape_previous: Option<f32>,
    #[serde(skip, default = "default_map")]
    pub map: &'static MapData,
    pub rng: PyRandom,
    #[serde(skip, default = "default_shared")]
    pub shared: SharedOi,
    pub line: Vec<LaneRow>,
    /// `qp[p]`: the end-of-round-65 snapshot of the line count (`set qp[t0o]=iv[t0o]`, :62332),
    /// written only when the round becomes 66. Below that it keeps the reset default 0, which is
    /// also the value the oracle reads on Easy/Normal (`env.py` `self.qp`), so both agree.
    #[serde(default)]
    pub qp: i64,
    /// Remaining death credits - NOT deaths suffered. Initialised to 20 (`set wp[Aoo]=20`, :57267);
    /// `n0o` spends one credit per over-cap 0.5 s evaluation (:29318) and loses at zero
    /// (:29319-:29322). The Python observation key is also named `deaths` while carrying this
    /// remaining count (`env.py:500`), and `golden.json` snapshots it, so the value must stay.
    pub deaths: i64,
    /// Credits actually spent, independent of [`EpisodeState::deaths`]. One increment per over-cap
    /// evaluation that spends a credit (`:29318`); the round-50 `set wp[u0o]=0` reset (:19859)
    /// rewinds `deaths` but never this counter, so `deaths_suffered()` stays correct.
    #[serde(default)]
    pub deaths_lost: i64,
    /// Story-destruction counter `rv` (`integer rv=0`, :640), compared at the round-35 deadline
    /// (:62255/:62267/:62279/:62291). Incremented by the stage-spawn bodies (:34059, :4178,
    /// :28094, :61322, :51212, :33487, :74390, :31776, :55377, :34075, :31807, :49825, :7518)
    /// and by the n00B completion `U2F` (:29454).
    #[serde(default)]
    pub story_rv: i64,
    /// Live stage index 0..=13; 14 means no story body. Stage 13 is the Egghead (`n009`), which
    /// only exists on God/Nightmare after the 120 s `O2F` timer (`:22351-:22359`).
    #[serde(default = "story_done")]
    pub story_stage: i64,
    #[serde(default)]
    pub story_hp: f64,
    /// Damage credited to the live body this stage, before `A04Q`: the map's per-player
    /// `wY`/`LM`/`te` accumulation and `b7F` clamp. The completion payout uses it for the
    /// contribution threshold (`story.rs::threshold_sm`, `v5F` :7612-:7617). It resets on every
    /// spawn; overkill is clamped in [`crate::story`] just like `story_stage_dmg0`.
    #[serde(default)]
    pub story_credit: f64,
    #[serde(default)]
    pub story_armor: f64,
    /// `13` while waiting for the Egghead spawn (`O2F`), `-1` otherwise.
    #[serde(default = "story_pending_none")]
    pub story_pending: i64,
    /// Game time of the 120 s Egghead appearance (`:29474` `TimerStart(ug[E2F],120.,false,rCt)`).
    #[serde(default)]
    pub story_egghead_at: Option<f64>,
    /// Game time of the 240 s Egghead kill deadline (`:38676` `TimerStart(uY,240.,false,uCt)`).
    #[serde(default)]
    pub story_egghead_deadline: Option<f64>,
    /// Seconds the army has spent walking to the stage (`ctx.story_travel`,
    /// `ordr/episode.py:2186`). Charged while a body is alive and the track is `cited-route`; reset
    /// to `0.0` on every completion (`ordr/episode.py:2362`, `:2449`). The own-tick accumulator is
    /// the oracle's single context-wide float, so it survives the round boundary.
    #[serde(default)]
    pub story_travel: f64,
    pub lost: bool,
    pub boss_timeout: bool,
    /// Boss HP left standing when a boss round ended in a timeout, `None` otherwise. Diagnostics
    /// only: it separates "the army never reached the boss" (residue is the full bar) from "the army
    /// shorted the kill by a little" (residue is small), which the `boss_timeout` flag alone cannot.
    pub boss_hp_left: Option<f64>,
    /// The boss's full health bar for the round that timed out; `0.0` when no boss stood.
    pub boss_max_hp: f64,
    pub max_count: i64,
    pub procs: i64,
    pub researched: i64,
    pub fusions: i64,
    pub fuses_this_round: i64,
    pub high: i64,
    pub high_t: f64,
    pub high_won: i64,
    pub cheap: i64,
    pub cheap_t: f64,
    pub graduated: bool,
    pub have_r00h: bool,
    /// FOUNDATION checkpoint 49: the army bodies a dispatch killed (`Caps::army_kill`), waiting for
    /// the round to drop them. A kill cannot be applied where it lands - the attack loop indexes
    /// `army.units` by position while it dispatches - so the uid is recorded and
    /// [`EpisodeState::reap_army_dead`] removes it before the next tick's attacks. The one-tick delay
    /// is the granularity checkpoint 31 recorded for a blast's HP change. Not serialised: no golden
    /// snapshot carries it.
    #[serde(skip)]
    pub army_dead: BTreeSet<UnitId>,
    /// FOUNDATION checkpoint 57: the standing `cast:<uid>` order a player issued this turn, one per
    /// body. The round serves it at the first tick where the body is alive, not stunned and the
    /// row's `acdn` is up (the engine runs an order-only ability from an order, so the port keeps
    /// the order rather than inventing an auto-cast cadence). Not serialised: no golden snapshot
    /// carries it and no compat run can set it.
    #[serde(skip)]
    pub army_cast_orders: BTreeMap<UnitId, String>,
    /// FOUNDATION checkpoint 57: the army's own kit clocks - one entry per (body, ability) for the
    /// order-only actives' `acdn`, the phoenix-fire volleys' `acdn` and the tornado's 1 s pulse.
    /// Game time, like [`EpisodeState::game_time`]. Not serialised.
    #[serde(skip)]
    pub army_kit_next: BTreeMap<(UnitId, String), f64>,
    #[serde(skip)]
    pub levels: LevelState,
    pub a11s_level: i64,
    pub counts: BTreeMap<String, i64>,
    pub picks: i64,
    pub pending_wisps: i64,
    pub stock_supply: i64,
    pub h0ax_stock: i64,
    pub h0al_stock: i64,
    pub wood_stock: i32,
    pub select_wisps: i32,
    pub held_wisps: i64,
    pub evolution_wisps: i64,
    /// `JQ[Vdt]` / `UQ[Vdt]` / `CQ[Vdt]` and the 0.02 s timer slot, one entry per `Vdt` (`ddt`
    /// `:49370-:49407`). `Vdt = A9A1 level - 1` (`:49371`, `:49377`); the tag is stamped at creation.
    pub evolution: [EvolutionLane; EVOLUTION_LANES],
    pub game_time: f64,
    pub gamble_fails: i64,
    pub gamble_fail_done: bool,
    pub high_gamble_fails: i64,
    pub high_fail_done: bool,
    pub mid_gamble_fails: i64,
    pub mid_fail_done: bool,
    pub missions_done: i64,
    pub today_only_done: bool,
    pub fast_unique_done: bool,
    pub rare_reroll_charges: i64,
    pub wildcard_charges: i64,
    pub dig_stack: i64,
    pub search_unlocked: bool,
    pub search_ready_round: u32,
    pub search_bonus: i64,
    /// Remaining `H0B0` (`buy_rare`, `usma=1`, `usrg=3600`) stock for the episode.
    #[serde(skip, default)]
    pub rare_stock: i64,
    /// Per-caster next-ready `game_time` for `A0PE` (`fortune`, `acdn=88.0`).
    #[serde(skip, default)]
    pub fortune_ready_at: BTreeMap<UnitId, f64>,
    /// Next-ready `game_time` for `A05D` (`search`, `acdn=100.0`/`80.0` with `AI10`).
    #[serde(skip, default)]
    pub search_ready_at: f64,
    pub item_dmg: f64,
    pub item_as: f64,
    /// Item-granted auras (dig AI03); inserted before army auras like Python.
    pub item_auras: Vec<DataAura>,
    /// `AOae` / `ACac` grants ([`DataAuraExtent`]) with their ability id and radius, from the One
    /// Piece box. Kept apart from `item_auras` so [`DataAura`] stays the 3-field literal `env.rs`
    /// builds; the autonomous combat model reads it, nothing in the compat path does.
    #[serde(skip)]
    pub item_aura_extents: Vec<(String, DataAuraExtent, f64)>,
    /// Friendly `AHab` / `AUau` regeneration auras granted by player items (`AI05` `A0O2`,
    /// `AI06` `A0O3`, etc.). Runtime-only so serialized state stays unchanged.
    #[serde(skip)]
    pub item_regen_auras: Vec<(String, DataRegenAura)>,
    /// Live combat positions of army units synced from `RoundCombat::bpos` during ticks, used by
    /// `lane_armor` / regen aura radius tests so moving units project auras from their live point.
    #[serde(skip)]
    pub army_live_pos: BTreeMap<u32, (f64, f64)>,
    /// Gorosei drawn at start on God/Nightmare (`ZQ` `Mto(1,3)` `:36501/:36524`):
    /// `0` = none, `1` = Warcury (`o02E`), `2` = Saturn (`o031`), `3` = Nusjuro (`o032`).
    #[serde(skip)]
    pub gorosei_drawn: u8,
    /// Active Gorosei curse (`uQ` in `Fft` `:12485-12574`, cleared by `Teo` Nika `ET02` `:28787-28830`).
    #[serde(skip)]
    pub gorosei_active: u8,
    /// Delta applied to Story Stage `Rv` (`A04Q` level) by Warcury (`-10` God / `-15` Nightmare).
    #[serde(skip)]
    pub story_rv_delta: i32,
    /// Units currently detached into a hidden mission (skip lane attacks).
    pub hidden_air_raid: BTreeSet<UnitId>,
    /// Active hidden raid target name (autonomous: clearing/switching clears `hidden_travel`).
    #[serde(skip)]
    pub hidden_active_target: Option<String>,
    /// Remaining return-flight seconds into next round for air/blink raiders.
    #[serde(skip)]
    pub hidden_return_until: BTreeMap<UnitId, f64>,
    /// Active per-unit walked polylines issued by `move:<uid>:<target>`.
    #[serde(skip)]
    pub unit_move_orders: BTreeMap<UnitId, Vec<(f64, f64)>>,
    /// Per-unit Story walk progress (`Oc`), persisted across rounds under `autonomous`.
    #[serde(skip)]
    pub unit_story_travel: BTreeMap<UnitId, f64>,
    /// Per-unit remaining return-walk seconds from `Oc` back to `LC`.
    #[serde(skip)]
    pub unit_story_return: BTreeMap<UnitId, f64>,
    /// Live combat engine in event step mode.
    #[serde(skip)]
    pub rc: Option<Box<RoundCombat>>,
    pub line_gold_mult: f64,
    /// `res['ifct_lv']`: only recipes with an IFCT row advance it.
    pub ifct_lv: i64,
    pub navigation: Option<String>,
    pub pv: i64,
    pub vv: i64,
    pub top_tier: i64,
    pub top_tier_ability_level: i64,
    pub ww_ability_levels: BTreeMap<String, i64>,
    /// `Yp[p]` I009 charges; `None` means PPo:3 has not been chosen.
    pub kompu: Option<i64>,
    pub exchange_used: BTreeSet<String>,
    pub locked_shops: BTreeSet<String>,
    pub h0aw_tickets: i64,
    pub isekai_bx: i64,
    pub isekai_rolls: i64,
    pub isekai_successes: i64,
    pub unique_dig_stack: i64,
    /// Unique-pool item acquisitions for the Q000 고고학자 quest, per player. The map's
    /// `integer array hv` (`:633`) is written only on a unique-pool grant (`:15254`, `:23239`,
    /// `:30921`, `:56185`); the normal-pool branch writes the separate array `jv` (`:56176`).
    #[serde(skip)]
    pub hv: [u32; 4],
    /// The Q000 quest is open for this player (`:64634` tests the quest flag).
    #[serde(skip)]
    pub archaeologist_assigned: [bool; 4],
    /// The Q000 payout already ran (`:64639` sets the done flag so `:64637` pays once).
    #[serde(skip)]
    pub archaeologist_done: [bool; 4],
    /// `up[p]` treasure maps left, initialised to 5 (`:57281` `set up[Aoo]=5`); `o9F` is its only
    /// writer (`:62563`).
    #[serde(skip)]
    pub treasure_maps: [i64; 4],
    /// `Iv[p]` line-zone magic-resistance points (`set Iv[Aoo]=26` `:57268`, `o9F` adds 10 at the
    /// One Piece branch `:62574`). Tracked but unobserved: the port has no magic-resistance
    /// input, so nothing reads it. Skipped from the serialised fingerprint.
    #[serde(skip)]
    pub iv: [i64; 4],
    /// `pN[player]` / `AN[player*500+i]` (`:72413`, `Vvo :15160-15176`): the unique item pool, one
    /// entry consumed by every `unique_dig` use. Empty means the cast pays nothing (`:30911`).
    pub unique_pool: Vec<String>,
    /// FOOD_USED / 특성포인트.
    pub traits: i64,
    /// `Nv[p]` (`WxF` :32674 / `nmo` :62058 write 1; `Teo` :28787 writes 2). Only the Nv-gated
    /// ET02 recipe reads it, and only the Nv traits write it.
    #[serde(default)]
    pub nv: i64,
    /// `SetPlayerAbilityAvailable(p,ability,false)` writes (`WxF` :32677 disables `A186` for the
    /// whole player, unlike the per-unit `removed` list).
    #[serde(default)]
    pub player_disabled_abilities: BTreeSet<String>,
    pub wildcards: i64,
    pub fusion_counters: BTreeMap<String, i64>,
    pub kc: KcState,
    pub techs: BTreeSet<String>,
    pub held_e017: i64,
    pub held_e019: i64,
    pub held_e016: i64,
    pub held_e015: i64,
    pub held_e01a: i64,
    pub quests: BTreeMap<String, String>,
    pub quests_done: i64,
    pub quest_log: Vec<String>,
    pub hidden_hp: BTreeMap<String, f64>,
    pub hidden_done: BTreeSet<String>,
    /// `UO` (`:682`): the shared-mission counter the eight achievement bodies increment. Each
    /// body is `if UO>=7 then UO+=1; call iEt() else UO+=1 endif`, so the ritual fires on the
    /// EIGHTH completion and the counter keeps rising past seven. Skipped from the serialised
    /// fingerprint so the `compat` golden replay keeps its exact bytes.
    #[serde(skip, default)]
    pub shared_missions: u32,
    /// `AA[p]` (init 0 `:57283`): the hero-XP mission counter. Every `UO` body and `fwt`
    /// add one and pay `AddHeroXP(PC[p],270)` while it is negative; `CQF` (`:8212`) sets it
    /// to -11. FOUNDATION checkpoint 11; skipped from the fingerprint like `shared_missions`.
    #[serde(skip, default)]
    pub hero_aa: i64,
    /// `WJ[p]` (init 0): the per-kill hero-XP coefficient `h0o` (`:53501`
    /// `AddHeroXP(GetEnumGroup, 1+WJ[p])`) reads. Its only writer is `QhF`'s tail (`:25335`
    /// `set WJ[GetPlayerId(lJF)]=WJ[GetPlayerId(lJF)]+2`), so a Vegapunk summons body raises the
    /// per-kill grant from 1 to 3 on the crew's next kills. FOUNDATION checkpoint 50.
    #[serde(skip, default)]
    pub hero_wj: i64,
    /// `AJ[p]`: the Vegapunk summon count `QhF` charges its own food/lumber gate against
    /// (`:25294` `set thF=2*AJ[GetPlayerId(lJF)]` food and `:25301` `set ohF=7*AJ[GetPlayerId(lJF)]`
    /// lumber, raised by `:25337`). Runtime-only.
    #[serde(skip, default)]
    pub hero_aj: i64,
    /// The `Teo` snapshot: `:28743-:28751` captures the first `H099`/`H0B2`/`H0B3` hero's
    /// current STR/AGI/INT (`GetHeroStatBJ(...,false)`) and XP the first time the 니카 `ET02`
    /// fusion runs, and `:28832-:28835` re-applies that snapshot to the unit the fusion created
    /// (`SetHeroXP`, `ModifyHeroStat ... SET`). Runtime-only, and `None` until the first capture.
    #[serde(skip, default)]
    pub teo_restore: Option<TeoRestore>,
    /// `PC[p]` (`CQF` `:8207`): the hero that used `A0RS`; `XC`/`AIF` is registered on it.
    #[serde(skip, default)]
    pub pc_hero: Option<u32>,
    /// Uids the trait re-create bodies put into `cO[gv[p]]` directly (`:13153`, `:37955`,
    /// `:53973`, `:76880`), on top of the `xWo` `A07O` hero rule.
    #[serde(skip, default)]
    pub hero_group: BTreeSet<u32>,
    /// Live `o3o` instances started by the `A11Y` trait (`U6o` :29503-:29504), FOUNDATION
    /// checkpoint 12. Runtime-only like the hero state.
    #[serde(skip, default)]
    pub a11y_casters: Vec<A11yCaster>,
    /// FOUNDATION checkpoint 44: the attack channels of script dummies an armed type was created for
    /// and ordered to attack (`Effect::ScriptAttack`). Runtime-only, like the a11y instances: the
    /// golden round snapshots are scalars and must not gain a key.
    #[serde(skip, default)]
    pub script_attackers: Vec<ScriptAttacker>,
    /// FOUNDATION checkpoint 45: the damage-over-time channels an ability cast started
    /// ([`crate::spell::Effect::Dot`]). Runtime-only like the attack channels above.
    #[serde(skip, default)]
    pub spell_dots: Vec<SpellDot>,
    /// FOUNDATION checkpoint 47: the **self-fired volleys** of an `Apxf` row a script dummy carries
    /// ([`PhoenixFire`], [`crate::spell::Effect::PhoenixFire`]). The engine's ability needs no order,
    /// so the episode keeps the carrier's point and cadence and charges a volley per `acdn` on its
    /// own clock. Runtime-only like the channels above.
    #[serde(skip, default)]
    pub spell_phoenix: Vec<PhoenixFire>,
    /// FOUNDATION checkpoint 15: the map's interpreter state (`crate::spell`), cloned from the
    /// post-`main` snapshot on the first on-attack dispatch. Autonomous only, runtime-only.
    #[serde(skip, default)]
    pub spell_vm: Option<std::sync::Arc<crate::jass_vm::VmState>>,
    /// On-attack handlers the spell layer ran, and the ones that stopped on an unmodelled path.
    #[serde(skip, default)]
    pub spell_dispatches: u64,
    #[serde(skip, default)]
    pub spell_errors: Vec<String>,
    /// FOUNDATION checkpoint 16: dispatches rolled back because the executed path reached an
    /// unmodelled native, keyed by that native (the fixed proc row ran instead).
    #[serde(skip, default)]
    pub spell_rollbacks: BTreeMap<String, u64>,
    /// Timer and delayed-damage callbacks the spell layer ran on the game clock.
    #[serde(skip, default)]
    pub spell_timer_fires: u64,
    /// Lane spawn counter for [`LaneRow::sid`].
    #[serde(skip, default)]
    pub lane_sid: u64,
    /// The 미션 shop's live purchases (`crate::mission`): one row per ticket bought and not yet
    /// resolved. Runtime-only, like every other body the port spawns: the golden round snapshots
    /// are scalars and must not gain a key (`the_spawn_model_is_invisible_to_the_serialised_state`).
    #[serde(skip, default)]
    pub missions: Vec<MissionRun>,
    /// `war3map.w3u` `usrg=3600` on a ticket: the game time it returns to stock after a purchase.
    /// `usma=1` is the one-shot the tip calls "이 미션은 한번만 수행할 수 있습니다", and 3,600 s of
    /// game time is past the end of every run.
    #[serde(skip, default)]
    pub mission_restock_at: BTreeMap<String, f64>,
    /// The researches the mission gates read that no existing field records: `R00G` (round start
    /// 15, `:66170`), `R00I` (round end 30, `:62247`), `R018` (round end 40, `:62313`) and `R01S`
    /// (the `n00D` story completion, `:28325`). `R00H` is [`EpisodeState::have_r00h`], the field the
    /// round-20 boss already writes. `EpisodeState::techs` is serialised, so these live here.
    #[serde(skip, default)]
    pub mission_techs: BTreeSet<String>,
    /// `SetPlayerUnitAvailableBJ(ticket,false,Player(p))` (`:62248` retires `H0AQ`, `:62314` retires
    /// `H0AO`): the shop stops offering the ticket for the rest of the game.
    #[serde(skip, default)]
    pub mission_retired: BTreeSet<String>,
    /// Army mana the spell layer tracks: uid -> (mana, game time it was exact). Regeneration
    /// accrues from that time at the type's `umpr`, capped at `umpm`.
    #[serde(skip, default)]
    pub spell_mana: BTreeMap<u32, (f64, f64)>,
    /// FOUNDATION checkpoint 16: army unit life (value, game time) for life-as-counter handlers.
    #[serde(skip, default)]
    pub spell_life: BTreeMap<u32, (f64, f64)>,
    /// FOUNDATION checkpoint 22: the `SetUnitUserData` slot of each world body, by world key
    /// (`crate::spell::body_key` / `lane_key`). The slot changes no unit number (common.j :19417);
    /// the map uses it as an array index (the 13 damage meters of checkpoint 20), so it is kept
    /// per body exactly as read and written.
    #[serde(skip, default)]
    pub spell_user_data: BTreeMap<u64, i32>,
    /// FOUNDATION checkpoint 26: the order the map's own script has written to each world body, by
    /// world key (`crate::spell::body_key` / `lane_key`). The map's only such write is `fPt`'s
    /// `IssueImmediateOrder(attacker,"holdposition")` (`:5224`) at the end of the metamorphosis
    /// handlers; the engine keeps it as the unit's current order, so it is stored per body and
    /// answered by `GetUnitCurrentOrder`. A player order clears it ([`EpisodeState::issue_army_order`]).
    #[serde(skip, default)]
    pub spell_body_orders: BTreeMap<u64, i32>,
    /// FOUNDATION checkpoint 55: the **target** of the order the script last wrote to a world body,
    /// by world key - `IssueTargetOrder(attacker,"attack",target)`'s explicit `goalentity`
    /// (`engine-external:attack-order`: "The explicit `goalentity` remains the target while legal").
    /// Kept beside [`Self::spell_body_orders`], cleared with it by a player order, and presented to
    /// the next dispatch so the VM's own unit carries the same pair.
    #[serde(skip, default)]
    pub spell_body_order_goals: BTreeMap<u64, u64>,
    /// FOUNDATION checkpoint 28: each world body's `SetUnitPropWindow` value, in radians, by world
    /// key. The map writes 64° through `SetUnitPropWindowBJ` while a scripted animation runs and
    /// tests `GetUnitPropWindow*RADTODEG != 64.` before starting one, so the value has to survive
    /// between attacks; a body the script never wrote keeps its type's own window.
    #[serde(skip, default)]
    pub spell_prop_windows: BTreeMap<u64, f32>,
    /// FOUNDATION checkpoint 36: each world body's `SetUnitFacing`/`SetUnitFacingTimed` value, in
    /// degrees, by world key. The map turns a body toward a spell's own direction while that spell's
    /// animation runs, so the value has to survive between dispatches; `spell_world` presents it and
    /// a body the script never wrote keeps the facing the episode's geometry gives it.
    #[serde(skip, default)]
    pub spell_facings: BTreeMap<u64, f32>,
    /// FOUNDATION checkpoint 52: the across-track offset each **lane row** carries, by
    /// `crate::spell::lane_key`. A lane row's position is one number on the lane track
    /// (`pos_at`); the map moves a body it holds **off** that track (`WMF` :32054-:32057 steps it
    /// by a per-tick delta, a knockback/slide), so the port keeps the row's track number and this
    /// offset and answers every position read from the pair ([`Self::lane_point`]). A row the script
    /// never moved has no entry and stands exactly where the lane model puts it.
    #[serde(skip, default)]
    pub spell_offsets: BTreeMap<u64, (f64, f64)>,
    /// FOUNDATION checkpoint 29: the ability levels a dispatch wrote on a world body, by world key
    /// and ability (`UnitAddAbility`/`SetUnitAbilityLevel` of [`crate::spell::A04P`],
    /// [`crate::spell::A04R`] and [`crate::spell::A11S`]). Each of those rows exists in the script
    /// only as a level it reads back, so the level has to survive between attacks; `spell_world`
    /// merges it into the body's abilities. A lane row's `A04M` and `A11S` writes also land on the
    /// row itself (`LaneRow::a04m`, `LaneRow::a11s`), which is where the port's lane damage model
    /// reads them.
    #[serde(skip, default)]
    pub spell_ability_levels: BTreeMap<u64, BTreeMap<i32, i32>>,
    /// FOUNDATION checkpoint 27: the live `metamorphosis` form of each world body, by world key
    /// (`crate::spell::body_key`). A body whose form has expired is presented as its own type again
    /// (`MorphForm::active`), so nothing has to clear the entry.
    #[serde(skip, default)]
    pub spell_morphs: BTreeMap<u64, crate::spell::MorphForm>,
    /// FOUNDATION checkpoint 17: dummy-cast buffs by world key (`crate::spell::body_key` /
    /// `lane_key`) and buff id; expired entries are ignored on read.
    #[serde(skip, default)]
    pub spell_buffs: BTreeMap<u64, BTreeMap<i32, crate::spell::Buff>>,
    /// FOUNDATION checkpoint 31: the areas a script dummy's `AOae` row holds, by the dummy's VM
    /// identity (`crate::spell::AuraSource`). An aura is re-applied by the engine to whatever is
    /// inside its `aare` while the carrier lives, so the port keeps the area rather than a buff on
    /// the units that were inside it when the cast happened; expired entries are ignored on read.
    #[serde(skip, default)]
    pub spell_auras: BTreeMap<u64, crate::spell::AuraSource>,
    /// FOUNDATION checkpoint 24: the stage body whose script spawn function (`STAGES[k].spawn_fn`,
    /// `Z7F` :34047) has not run yet. `story_spawn` sets it; the next combat tick spends it, because
    /// a reset has neither a game clock nor a VM.
    #[serde(skip, default)]
    pub spell_stage_script: Option<usize>,
    /// FOUNDATION checkpoint 24: `EVENT_UNIT_DAMAGED` dispatches the stage body's own script
    /// subscription ran (the registration is the spawn function's, `:34055`).
    #[serde(skip, default)]
    pub spell_stage_events: u64,
    /// FOUNDATION checkpoint 24: the live stage body carries a script-registered
    /// `EVENT_UNIT_DAMAGED` trigger, so a hit has something to fire. A body whose spawn function
    /// rolled back has none, and the port then fires nothing rather than inventing a subscription;
    /// the flag keeps a hit from building the world when there is nothing to run.
    #[serde(skip, default)]
    pub spell_stage_subscribed: bool,
    /// FOUNDATION checkpoint 24: a stage damage event is being applied, so a damage effect it
    /// produces must not open another one.
    #[serde(skip, default)]
    pub spell_stage_event_open: bool,
    /// `Jp` (`:581`): chests searched, the counter `lOF` (`:58663`) gates on
    /// `if Jp<2*SS+6 then return` (`:58667`). `SS` is 4 (`:934`), so the eighth increment site
    /// needs 14 searches. Skipped from the serialised fingerprint for the same reason.
    #[serde(skip, default)]
    pub treasure_searches: i64,
    /// `AE`/`pE` with `vE` as the append cursor (`:977-:979`): buried treasure points. Appended
    /// three at a time by the treasure-map branch (`:62582-:62584`) and consumed by the `xjF`
    /// walk (`:22775-:22783`); `Jp` is charged once per consumed entry (`:22707`).
    #[serde(skip, default)]
    pub treasures: crate::hidden::TreasureList,
    /// `jj` (`:7695` inside `iEt`): true once the eighth shared mission completes, which is the
    /// only way the 포네그리프 ritual `xao` (`:80658`) stops returning early (`:77111`).
    #[serde(skip, default)]
    pub ponegryph_unlocked: bool,
    /// `nj` (`:77112`): a decode channel is running, and the map refuses a second one.
    #[serde(skip, default)]
    pub ponegryph_in_progress: bool,
    /// `Cj` (`:77141`): the unit paused for the channel.
    #[serde(skip, default)]
    pub ponegryph_decoder: Option<String>,
    /// `Sj`'s remaining seconds: 50 when a 해석자 is present (`JO`, `:77152`), else 150 (`:77155`).
    #[serde(skip, default)]
    pub ponegryph_seconds_left: f64,
    /// `JO` (`:77151`): a 해석자 unit is on the field, which halves the channel.
    #[serde(skip, default)]
    pub ponegryph_decoder_present: bool,
    /// Seconds of cited air travel still owed per hidden target, charged only under the
    /// `autonomous` profile (`env::hidden`). Skipped from the serialised fingerprint so the
    /// `compat` golden replay keeps its exact bytes.
    #[serde(skip, default)]
    pub hidden_travel: BTreeMap<String, f64>,
    /// `Zp[N0o]` (`:63858-:63863`): the p0o bounty pity counter, keyed by ability level - 1.
    /// It grows by `BOUNTY_PITY_STEP` on a failed roll and resets on a success.
    #[serde(default)]
    pub bounty_pity: BTreeMap<u32, i32>,
    /// Successful p0o bounty rolls. Each one creates the `h075` unit (`:63860`), which is the only
    /// carrier of `A0KQ` and therefore the only way a simulated treasure box can be opened.
    #[serde(default)]
    pub bounties: i64,
    /// Live spawned bodies: the h0F5 summon `RNF` creates and the h075 chest a bounty success
    /// creates. Not serialised, so the golden round snapshot's shape cannot move.
    #[serde(skip, default)]
    pub spawns: crate::entity::Spawns,
    /// Wave 4: one-shot active dig items currently held (`AI11`/`AI12`/`AI16`/`AI17`/`AI21`).
    #[serde(skip, default)]
    pub active_items: BTreeSet<String>,
    /// Wave 4: next-ready `game_time` for `A0VD` (`trait_engineering`, 10.0s cooldown).
    #[serde(skip, default)]
    pub trait_eng_ready_at: f64,
    /// Wave 4: per-unit next-ready `game_time` for `h089` (`AI21`) `A0BZ` lv3 (150.0s CD).
    #[serde(skip, default)]
    pub h089_a0bz_ready_at: BTreeMap<UnitId, f64>,
    /// Wave 4: `Np[p]` one-time `+0.6` kill-gold multiplier latch for `h02P`.
    #[serde(skip, default)]
    pub nami_tp_applied: bool,
    /// Wave 4: `qN[p]` clone stacks initialized by `TR11` (`:65668`, 3) and raised by `A0FO` (`TSo :28583`).
    #[serde(skip, default)]
    pub clone_stacks: i64,
    /// Wave 4: uid of the decoder unit currently paused on `parse_glyph`.
    #[serde(skip, default)]
    pub ponegryph_decoder_uid: Option<UnitId>,
    /// Wave 4: 1-per-player fusion latch for `IM05`, `ET04`, `A10V`.
    #[serde(skip, default)]
    pub fused_once: BTreeSet<String>,
    /// `dwt` `:49752-:49765`: one FOOD_USED (a trait point) buys one 선택위습 `XEt` (`:49764`). One trait point
    /// (FOOD_USED, `:49760-:49762`) buys one.
    #[serde(default)]
    pub wisp_grants: i64,
    pub berries: i64,
    pub berry_unlocks: BTreeSet<(String, i64)>,
    pub berry_titles: BTreeSet<i64>,
    pub item_pool_normal: Vec<String>,
    pub item_pool_unique: Vec<String>,
    pub item_flags: BTreeSet<String>,
    pub search_cooldown: Option<f64>,
    pub recycled: i64,
    pub recycle_done: bool,
    pub sold: BTreeMap<String, i64>,
    pub sold_lumber: BTreeMap<String, i64>,
    /// `EJ[p]` from `QIo` :24937: lumber the player has picked up, which `Q002` (`목재수집`) counts.
    pub lumber_gathered: i64,
    pub ships_sold: i64,
    pub selects_used: i64,
    pub qt: i64,
    pub ao: bool,
    /// Torrent-style world position bookkeeping is not modelled; the move family stays refused.
    /// Every hit the last [`run_round`] applied, for `lane::resolve_round`.
    #[serde(skip)]
    pub combat_log: Vec<crate::lane::CombatHit>,
    /// Boss damage split for the round-50 diagnosis: `(auto-attack damage, proc damage)` dealt to
    /// any line row carrying a `boss_raw` stamp. Cleared at the start of every round and copied to
    /// the episode result at `finish()`, so a log row shows where the last boss round's damage came
    /// from. Diagnostic only: nothing reads it back into the simulation.
    pub boss_damage_split: (f64, f64),
    pub history: Vec<String>,
}

pub(crate) fn default_map() -> &'static MapData {
    match MapData::global() {
        Ok(data) => data,
        Err(error) => panic!("map data unavailable while deserialising: {error}"),
    }
}

pub(crate) fn story_done() -> i64 {
    14
}

pub(crate) fn story_pending_none() -> i64 {
    -1
}

pub(crate) fn default_shared() -> SharedOi {
    SharedOi::new(1)
}

/// `Player(5)` techs researched at start (`r7F` `:68388-:68410` solo trio + `A5t` `:5008-:5141`
/// difficulty pair), shared by `story_stats` and `hidden_hp`.
pub fn player5_techs(difficulty: Difficulty) -> [(&'static str, f64); 5] {
    let (diff_a, diff_b) = match difficulty {
        Difficulty::Easy => ("R01D", "R00Y"),
        Difficulty::Normal => ("R01E", "R00Z"),
        Difficulty::Hard => ("R01C", "R010"),
        Difficulty::Hell => ("R01B", "R011"),
        Difficulty::God | Difficulty::Nightmare => ("R01A", "R012"),
    };
    [
        ("R02K", 1.0),
        ("R02R", 1.0),
        ("R021", 1.0),
        (diff_a, 1.0),
        (diff_b, 1.0),
    ]
}

/// Full `Player(5)` techs including `b9o :36558-36569` solo (`M9o==1`) and difficulty (`Lp>=3`)
/// techs (`R01H`/`R01I`/`R01F`/`R02N`, `R02I`, `R02Y`) under `autonomous`.
pub fn player5_techs_for(difficulty: Difficulty, autonomous: bool) -> Vec<(&'static str, f64)> {
    let mut out = player5_techs(difficulty).to_vec();
    if !autonomous {
        return out;
    }
    match difficulty {
        Difficulty::Hard => out.push(("R01H", 1.0)),
        Difficulty::Hell => out.push(("R01I", 1.0)),
        Difficulty::God => out.push(("R01F", 1.0)),
        Difficulty::Nightmare => out.push(("R02N", 1.0)),
        Difficulty::Easy | Difficulty::Normal => {}
    }
    out.push(("R02I", 1.0));
    out.push(("R02Y", 1.0));
    out
}

/// Initial `Iv[0..4]` (`A04Q` line magic resist/amp level): `:57268` `26` (Easy..Hard),
/// `:5062/:5095` `21` (Hell/God), `:5130` `16` (Nightmare).
pub fn initial_iv(difficulty: Difficulty) -> [i64; 4] {
    let v = match difficulty {
        Difficulty::Easy | Difficulty::Normal | Difficulty::Hard => 26,
        Difficulty::Hell | Difficulty::God => 21,
        Difficulty::Nightmare => 16,
    };
    [v; 4]
}

fn initial_hidden_hp(
    map: &MapData,
    difficulty: Difficulty,
    autonomous: bool,
) -> BTreeMap<String, f64> {
    let techs = player5_techs_for(difficulty, autonomous);
    HIDDEN_TARGETS
        .iter()
        .map(|(name, hp, _, _, _)| {
            let scaled = if autonomous {
                if let Some(raw) = crate::hidden::target_raw(name) {
                    let (hp_mult, _) = map.tech_mods_with(raw, &techs, true);
                    *hp * hp_mult
                } else {
                    *hp
                }
            } else {
                *hp
            };
            ((*name).to_owned(), scaled)
        })
        .collect()
}

/// The `Teo` (니카 `ET02`) hero snapshot: the STR/AGI/INT and XP `:28766-:28777` captures and
/// `:28832-:28835` re-applies.
///
/// `GetHeroStatBJ(bj_HEROSTAT_*, unit, false)` reads the attribute *without* the ability bonuses, so
/// `attrs` holds the three totals the hero had ([`crate::hero::HeroStats::attribute`]), and `xp` is
/// `GetHeroXP`'s value. `ModifyHeroStat(..., SET, v)` writes the total, which is
/// [`crate::hero::HeroStats::set_attribute`]; `SetHeroXP` only raises, which is
/// [`crate::hero::HeroStats::raise_xp`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TeoRestore {
    pub xp: f64,
    pub attrs: [i64; 3],
}

/// Terminal summary of one episode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpisodeResult {
    pub seed: u64,
    pub difficulty: Difficulty,
    pub rounds_cleared: u32,
    pub status: EpisodeStatus,
    pub reward: f32,
    pub win: bool,
    pub final_count: i64,
    pub deaths_left: i64,
    pub ucz_map: bool,
    pub ucz_strict: bool,
    pub max_count: i64,
    pub gold: i64,
    pub wood: i64,
    pub fusions: i64,
    pub procs: i64,
    pub researched: i64,
    pub high_made: i64,
    pub boss_timeout: bool,
    /// `(auto-attack, proc)` damage the army dealt to a boss row during the episode, accumulated
    /// in `run_round`. Diagnostic only: it never feeds back into the simulation.
    pub boss_damage_split: (f64, f64),
    pub units: Vec<String>,
}

/// One transition's outcome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepOutcome {
    pub reward: f32,
    pub done: bool,
    pub info: String,
    pub accepted: bool,
}

/// Starting gold granted by the launch handler `b9o` (:36379-:36595), which runs for every active
/// player as the game starts. `b9o` adds 50 gold at the difficulty confirmation:
/// `:36405 call SetPlayerState(g9o,Z9o,GetPlayerState(g9o,Z9o)+50)` with
/// `:36397 set Z9o=PLAYER_STATE_RESOURCE_GOLD`, and the companion
/// `:36400 call SetPlayerState(g9o,Y9o,GetPlayerState(g9o,Y9o)+50)` only raises the
/// `PLAYER_STATE_GOLD_GATHERED` statistic. The solo branch adds 10 more:
/// `:36577 call SetPlayerState(g9o,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(g9o,PLAYER_STATE_RESOURCE_GOLD)+10)`,
/// announced at :36575 `추가로 |cffffd70010 골드|r를 획득합니다!`. Total 50 + 10 = 60, which is the
/// oracle's `START_GOLD` (`ordr/episode.py:49`, solo player).
///
/// No line of `b9o` grants lumber. The lumber arm at
/// `:36401 elseif Z9o==PLAYER_STATE_RESOURCE_LUMBER then` is dead because :36397 fixes `Z9o` to
/// gold, and the only lumber statement in the handler adds to the gathered statistic.
pub const START_GOLD: i32 = 60;

/// Starting lumber: see [`START_GOLD`] - the launch handler grants none.
pub const START_LUMBER: i32 = 0;

impl EpisodeState {
    pub fn new(config: EpisodeConfig) -> Self {
        let map = default_map();
        let mut state = Self {
            unique_pool: crate::nav::UNIQUE_ITEM_POOL
                .iter()
                .map(|item| (*item).to_owned())
                .collect(),
            config: config.clone(),
            round: 1,
            gold: START_GOLD,
            lumber: START_LUMBER,
            chct: 0,
            population: 0,
            status: EpisodeStatus::Running,
            oi: 0,
            army: Army::new(),
            army_xy: DC,
            army_order: None,
            shape_previous: None,
            map,
            rng: PyRandom::new(0),
            shared: SharedOi::new(1),
            line: Vec::new(),
            qp: 0,
            deaths: 0,
            deaths_lost: 0,
            story_rv: 0,
            story_stage: 14,
            story_hp: 0.0,
            story_credit: 0.0,
            story_armor: 0.0,
            story_pending: -1,
            story_egghead_at: None,
            story_egghead_deadline: None,
            story_travel: 0.0,
            lost: false,
            boss_timeout: false,
            boss_hp_left: None,
            boss_max_hp: 0.0,
            max_count: 0,
            procs: 0,
            researched: 0,
            fusions: 0,
            fuses_this_round: 0,
            high: 0,
            high_t: 0.0,
            high_won: 0,
            cheap: 0,
            cheap_t: 0.0,
            graduated: false,
            have_r00h: false,
            army_dead: BTreeSet::new(),
            army_cast_orders: BTreeMap::new(),
            army_kit_next: BTreeMap::new(),
            levels: LevelState::default(),
            a11s_level: 21,
            counts: BTreeMap::new(),
            picks: 0,
            pending_wisps: 0,
            stock_supply: 0,
            h0ax_stock: 0,
            h0al_stock: 0,
            wood_stock: 0,
            select_wisps: 0,
            held_wisps: 0,
            evolution_wisps: 0,
            evolution: Default::default(),
            game_time: 0.0,
            gamble_fails: 0,
            gamble_fail_done: false,
            high_gamble_fails: 0,
            high_fail_done: false,
            mid_gamble_fails: 0,
            mid_fail_done: false,
            missions_done: 0,
            today_only_done: false,
            fast_unique_done: false,
            rare_reroll_charges: 2,
            wildcard_charges: 0,
            dig_stack: 0,
            search_unlocked: false,
            search_ready_round: 0,
            search_bonus: 0,
            rare_stock: 1,
            fortune_ready_at: BTreeMap::new(),
            search_ready_at: 0.0,
            item_dmg: 0.0,
            item_as: 0.0,
            item_auras: Vec::new(),
            item_aura_extents: Vec::new(),
            item_regen_auras: Vec::new(),
            army_live_pos: BTreeMap::new(),
            gorosei_drawn: 0,
            gorosei_active: 0,
            story_rv_delta: 0,
            hidden_air_raid: BTreeSet::new(),
            hidden_active_target: None,
            hidden_return_until: BTreeMap::new(),
            unit_move_orders: BTreeMap::new(),
            unit_story_travel: BTreeMap::new(),
            unit_story_return: BTreeMap::new(),
            rc: None,
            line_gold_mult: 0.0,
            ifct_lv: 0,
            navigation: None,
            pv: 0,
            vv: 0,
            top_tier: 0,
            top_tier_ability_level: 0,
            ww_ability_levels: BTreeMap::new(),
            kompu: None,
            exchange_used: BTreeSet::new(),
            locked_shops: BTreeSet::new(),
            h0aw_tickets: 0,
            isekai_bx: 0,
            isekai_rolls: 0,
            isekai_successes: 0,
            unique_dig_stack: 0,
            hv: [0; 4],
            archaeologist_assigned: [false; 4],
            archaeologist_done: [false; 4],
            treasure_maps: [5; 4],
            iv: initial_iv(config.difficulty),
            traits: 0,
            nv: 0,
            player_disabled_abilities: BTreeSet::new(),
            wildcards: 0,
            fusion_counters: BTreeMap::new(),
            kc: KcState::default(),
            techs: BTreeSet::new(),
            held_e017: 0,
            held_e019: 0,
            held_e016: 0,
            held_e015: 0,
            held_e01a: 0,
            quests: BTreeMap::new(),
            quests_done: 0,
            quest_log: Vec::new(),
            hidden_hp: initial_hidden_hp(map, config.difficulty, config.profile == "autonomous"),
            hidden_done: BTreeSet::new(),
            shared_missions: 0,
            hero_aa: 0,
            hero_wj: 0,
            hero_aj: 0,
            teo_restore: None,
            pc_hero: None,
            hero_group: BTreeSet::new(),
            a11y_casters: Vec::new(),
            script_attackers: Vec::new(),
            spell_dots: Vec::new(),
            spell_phoenix: Vec::new(),
            spell_vm: None,
            spell_dispatches: 0,
            spell_errors: Vec::new(),
            spell_rollbacks: BTreeMap::new(),
            spell_timer_fires: 0,
            lane_sid: 0,
            missions: Vec::new(),
            mission_restock_at: BTreeMap::new(),
            mission_techs: BTreeSet::new(),
            mission_retired: BTreeSet::new(),
            spell_mana: BTreeMap::new(),
            spell_life: BTreeMap::new(),
            spell_user_data: BTreeMap::new(),
            spell_body_orders: BTreeMap::new(),
            spell_body_order_goals: BTreeMap::new(),
            spell_prop_windows: BTreeMap::new(),
            spell_facings: BTreeMap::new(),
            spell_offsets: BTreeMap::new(),
            spell_ability_levels: BTreeMap::new(),
            spell_morphs: BTreeMap::new(),
            spell_buffs: BTreeMap::new(),
            spell_auras: BTreeMap::new(),
            spell_stage_script: None,
            spell_stage_events: 0,
            spell_stage_subscribed: false,
            spell_stage_event_open: false,
            treasure_searches: 0,
            treasures: crate::hidden::TreasureList::new(),
            ponegryph_unlocked: false,
            ponegryph_in_progress: false,
            ponegryph_decoder: None,
            ponegryph_seconds_left: 0.0,
            ponegryph_decoder_present: false,
            hidden_travel: BTreeMap::new(),
            bounty_pity: BTreeMap::new(),
            bounties: 0,
            spawns: crate::entity::Spawns::default(),
            active_items: BTreeSet::new(),
            trait_eng_ready_at: 0.0,
            h089_a0bz_ready_at: BTreeMap::new(),
            nami_tp_applied: false,
            clone_stacks: 0,
            ponegryph_decoder_uid: None,
            fused_once: BTreeSet::new(),
            wisp_grants: 0,
            berries: 0,
            berry_unlocks: BTreeSet::new(),
            berry_titles: BTreeSet::new(),
            item_pool_normal: ITEM_POOL_NORMAL.iter().map(|s| (*s).to_owned()).collect(),
            item_pool_unique: ITEM_POOL_UNIQUE.iter().map(|s| (*s).to_owned()).collect(),
            item_flags: BTreeSet::new(),
            search_cooldown: None,
            recycled: 0,
            recycle_done: false,
            sold: BTreeMap::new(),
            sold_lumber: BTreeMap::new(),
            lumber_gathered: 0,
            ships_sold: 0,
            selects_used: 0,
            qt: 0,
            ao: false,
            combat_log: Vec::new(),
            boss_damage_split: (0.0, 0.0),
            history: Vec::new(),
        };
        state.reset(config.seed);
        state
    }

    /// `EpisodeEnv._reset_impl` for the compat profile: RNGs, five initial wisps, resources.
    pub fn reset(&mut self, seed: u64) {
        let config = self.config.clone();
        let _map = self.map;
        self.config.seed = seed;
        self.rng = PyRandom::new(seed);
        let oi_seed =
            PyRandom::new((seed.wrapping_mul(2_654_435_761)) & 0xffff_ffff).randint(1, 1_000_000);
        self.shared = SharedOi::new(oi_seed as i32);
        self.oi = self.shared.state();
        self.round = 1;
        // `:36405` (+50, every active player) and `:36577` (+10, solo branch) in `b9o`.
        self.gold = START_GOLD;
        self.lumber = START_LUMBER;
        self.chct = 2;
        self.status = EpisodeStatus::Running;
        self.army = Army::new();
        self.army_xy = DC;
        self.shape_previous = None;
        self.army_order = None;
        self.line.clear();
        self.qp = 0;
        self.deaths = 20;
        self.deaths_lost = 0;
        self.story_rv = 0;
        self.story_stage = 14;
        self.story_hp = 0.0;
        self.story_credit = 0.0;
        self.story_armor = 0.0;
        self.story_pending = -1;
        self.story_egghead_at = None;
        self.story_egghead_deadline = None;
        self.story_travel = 0.0;
        // FOUNDATION checkpoint 24: the stage script state follows the story track's own reset;
        // `story_start` re-marks stage 0 with its spawn after this.
        self.spell_stage_script = None;
        self.spell_stage_subscribed = false;
        self.spell_stage_event_open = false;
        self.lost = false;
        self.boss_timeout = false;
        self.max_count = 0;
        self.procs = 0;
        self.researched = 0;
        self.fusions = 0;
        self.fuses_this_round = 0;
        self.high = 7;
        self.high_t = 0.0;
        self.high_won = 0;
        self.cheap = 1;
        self.cheap_t = 0.0;
        self.graduated = false;
        self.have_r00h = false;
        self.army_dead.clear();
        // Checkpoint 57: the army kit's standing orders and clocks are episode state of their own and
        // start empty (a reset re-runs the map from round 1).
        self.army_cast_orders.clear();
        self.army_kit_next.clear();
        self.levels = LevelState(self.map.upgrades.start_levels.clone());
        self.a11s_level = 21;
        self.counts.clear();
        self.picks = 0;
        self.pending_wisps = 0;
        self.stock_supply = 2;
        self.h0ax_stock = 2;
        self.h0al_stock = 1;
        self.wood_stock = 5;
        self.select_wisps = 0;
        self.held_wisps = 0;
        // `b9o` :36427 `call DUt(Player(r9o),$65304850,1,GetRectCenterX(Kc),GetRectCenterY(Kc),bj_UNIT_FACING)`: every player starts with one
        // e0HP 진화체위습, and this is the script's only grant site.  Only the `held` wisp track keeps it:
        // the auto-open track (`compat`) hands e0IX out immediately and has no held e0HP (`env.py` reset).
        self.evolution_wisps = if self.config.wisp_track == "held" {
            1
        } else {
            0
        };
        self.evolution = Default::default();
        self.game_time = 0.0;
        self.gamble_fails = 0;
        self.gamble_fail_done = false;
        self.high_gamble_fails = 0;
        self.high_fail_done = false;
        self.mid_gamble_fails = 0;
        self.mid_fail_done = false;
        self.missions_done = 0;
        self.today_only_done = false;
        self.fast_unique_done = false;
        self.rare_reroll_charges = 2;
        self.wildcard_charges = 0;
        self.dig_stack = 0;
        self.search_unlocked = false;
        self.search_ready_round = 0;
        self.search_bonus = 0;
        self.rare_stock = 1;
        self.fortune_ready_at.clear();
        self.search_ready_at = 0.0;
        self.population = 0;
        self.boss_hp_left = None;
        self.boss_max_hp = 0.0;
        self.item_dmg = 0.0;
        self.item_as = 0.0;
        self.item_auras.clear();
        self.item_aura_extents.clear();
        self.item_regen_auras.clear();
        self.army_live_pos.clear();
        self.gorosei_drawn = 0;
        self.gorosei_active = 0;
        self.story_rv_delta = 0;
        self.hidden_air_raid.clear();
        self.hidden_active_target = None;
        self.hidden_return_until.clear();
        self.unit_move_orders.clear();
        self.unit_story_travel.clear();
        self.unit_story_return.clear();
        self.rc = None;
        self.line_gold_mult = 0.0;
        self.ifct_lv = 0;
        self.navigation = None;
        self.pv = 0;
        self.vv = 0;
        self.top_tier = 0;
        self.top_tier_ability_level = 0;
        self.ww_ability_levels.clear();
        self.kompu = None;
        self.exchange_used.clear();
        self.locked_shops.clear();
        self.h0aw_tickets = 0;
        self.isekai_bx = 0;
        self.isekai_rolls = 0;
        self.isekai_successes = 0;
        self.unique_dig_stack = 0;
        self.hv = [0; 4];
        self.archaeologist_assigned = [false; 4];
        self.archaeologist_done = [false; 4];
        self.treasure_maps = [5; 4];
        self.iv = initial_iv(self.config.difficulty);
        self.unique_pool = crate::nav::UNIQUE_ITEM_POOL
            .iter()
            .map(|item| (*item).to_owned())
            .collect();
        self.traits = 0;
        self.nv = 0;
        self.player_disabled_abilities.clear();
        self.wildcards = 0;
        self.fusion_counters.clear();
        self.kc = KcState::default();
        if self.config.profile == "autonomous" {
            self.kc.mana = 15.0;
        }
        self.techs.clear();
        // The 미션 shop's runtime state: a fresh episode owns no ticket, no live boss and none of
        // the researches the shop gates on.
        self.missions.clear();
        self.mission_restock_at.clear();
        self.mission_techs.clear();
        self.mission_retired.clear();
        self.held_e017 = 0;
        self.held_e019 = 0;
        self.held_e016 = 0;
        self.held_e015 = 0;
        self.held_e01a = 0;
        self.quests.clear();
        self.quests_done = 0;
        self.quest_log.clear();
        self.hidden_hp = initial_hidden_hp(
            self.map,
            self.config.difficulty,
            self.config.profile == "autonomous",
        );
        self.hidden_done.clear();
        self.shared_missions = 0;
        self.hero_aa = 0;
        self.hero_wj = 0;
        self.hero_aj = 0;
        self.teo_restore = None;
        self.pc_hero = None;
        self.hero_group.clear();
        self.a11y_casters.clear();
        self.script_attackers.clear();
        self.spell_dots.clear();
        self.spell_phoenix.clear();
        self.spell_vm = None;
        self.spell_dispatches = 0;
        self.spell_errors.clear();
        self.spell_rollbacks.clear();
        self.spell_timer_fires = 0;
        self.lane_sid = 0;
        self.spell_mana.clear();
        self.spell_life.clear();
        self.spell_user_data.clear();
        self.spell_body_orders.clear();
        self.spell_body_order_goals.clear();
        self.spell_prop_windows.clear();
        self.spell_facings.clear();
        self.spell_offsets.clear();
        self.spell_ability_levels.clear();
        self.spell_morphs.clear();
        self.spell_buffs.clear();
        self.spell_auras.clear();
        self.spell_stage_events = 0;
        self.bounty_pity.clear();
        self.bounties = 0;
        self.spawns = crate::entity::Spawns::default();
        self.active_items.clear();
        self.trait_eng_ready_at = 0.0;
        self.h089_a0bz_ready_at.clear();
        self.nami_tp_applied = false;
        self.clone_stacks = 0;
        self.ponegryph_decoder_uid = None;
        self.fused_once.clear();
        self.wisp_grants = 0;
        self.lumber_gathered = 0;
        self.treasure_searches = 0;
        self.treasures = crate::hidden::TreasureList::new();
        self.ponegryph_unlocked = false;
        self.ponegryph_in_progress = false;
        self.ponegryph_decoder = None;
        self.ponegryph_seconds_left = 0.0;
        self.ponegryph_decoder_present = false;
        self.hidden_travel.clear();
        self.berries = 0;
        self.berry_unlocks.clear();
        self.berry_titles.clear();
        self.item_pool_normal = ITEM_POOL_NORMAL.iter().map(|s| (*s).to_owned()).collect();
        self.item_pool_unique = ITEM_POOL_UNIQUE.iter().map(|s| (*s).to_owned()).collect();
        self.item_flags.clear();
        self.search_cooldown = None;
        self.recycled = 0;
        self.recycle_done = false;
        self.sold.clear();
        self.sold_lumber.clear();
        self.ships_sold = 0;
        self.selects_used = 0;
        self.qt = 0;
        self.ao = false;
        self.combat_log.clear();
        self.history.clear();
        self.config = config;
        self.config.seed = seed;
        // Five starting `e0IX` (랜덤위습, wts STRING 848) via `DUt` (`:4734-:4744`) at `:36426`
        // inside `b9o` (`:36379`); each is replaced immediately by `Zyt` (`:34969-:35011`).
        // `env.py:159` is the oracle's mirror of the same grant.
        for _ in 0..5 {
            let raw = self.wisp_pick();
            let unit = self.make_unit(&raw);
            self.army.add(unit).expect("fresh army");
        }
        self.income();
        self.story_start();
    }

    /// `AddHeroXP(unit,amount,true)` on army unit `uid` (FOUNDATION checkpoint 11). Every level
    /// crossed fires `EVENT_UNIT_HERO_LEVEL`; the map's only listener is `XC` (`AIF`
    /// `:5394-:5411`, action `:82011-:82012`), registered on the `PC` hero alone by `CQF`
    /// (`:8209`). A non-hero or a missing uid takes nothing.
    pub fn hero_add_xp(&mut self, uid: u32, amount: f64) {
        if let Some(index) = self.army.units.iter().position(|unit| unit.uid == uid) {
            self.hero_add_xp_at(index, amount);
        }
    }

    /// [`Self::hero_add_xp`] by army index: units created during a round still carry uid 0
    /// until the next `assign_ids`, so group loops address units by position.
    pub(crate) fn hero_add_xp_at(&mut self, index: usize, amount: f64) {
        let map = self.map;
        let Some(unit) = self.army.units.get_mut(index) else {
            return;
        };
        let is_pc = unit.uid != 0 && self.pc_hero == Some(unit.uid);
        let Some(hero) = unit.hero.as_mut() else {
            return;
        };
        let levels = hero.add_xp(amount, &map.misc);
        if is_pc {
            for level in levels {
                hero_level_aif(unit, level);
            }
        }
    }

    /// `ForGroup(cO[gv[p]], ...AddHeroXP...)`: every army hero in the player's hero group. The
    /// group is filled by `xWo` (`:77021-:77025`: `A07O` and `UNIT_TYPE_HERO`) and by the
    /// re-create copies (`:13153`, `:37955`, `:53973`, `:76880`), so membership here is "a hero
    /// carrying `A07O`".
    pub fn hero_xp_group(&mut self, amount: f64) {
        let members: Vec<usize> = self
            .army
            .units
            .iter()
            .enumerate()
            .filter(|(_, unit)| {
                unit.hero.is_some()
                    && (unit.has_ability("A07O")
                        || (unit.uid != 0 && self.hero_group.contains(&unit.uid)))
            })
            .map(|(index, _)| index)
            .collect();
        for index in members {
            self.hero_add_xp_at(index, amount);
        }
    }

    /// The shared tail of the `UO` bodies and `fwt` (e.g. `:52192-:52195`):
    /// `set AA=AA+1` then `if AA<0 then call AddHeroXP(PC,$10e,true)`.
    pub fn hero_aa_step(&mut self) {
        self.hero_aa += 1;
        if self.hero_aa < 0 {
            if let Some(pc) = self.pc_hero {
                self.hero_add_xp(pc, 270.0);
            }
        }
    }

    /// `QhF`'s tail (`:25335-:25337`), the only writer of `WJ`:
    /// `set WJ[GetPlayerId(lJF)]=WJ[GetPlayerId(lJF)]+2` and
    /// `set AJ[GetPlayerId(lJF)]=AJ[GetPlayerId(lJF)]+1`.
    ///
    /// The food/lumber gate the body checks first (`:25294-:25313`: `2*AJ[p]` food and `7*AJ[p]`
    /// lumber for the 릴리스/아틀라스 rows) is the caller's, since it is the price of the summon the
    /// ability casts; this method is the counter side only. `WJ` is what `h0o` (`:53501`) reads, so
    /// every later lane kill pays the group `1+WJ`
    /// ([`crate::episode`]'s `RoundCombat` p0o branch).
    pub fn hero_vegapunk_summon(&mut self) {
        self.hero_wj += 2;
        self.hero_aj += 1;
    }

    /// `Teo`'s capture half (`:28743-:28751`): once, from the first `H099`/`H0B2`/`H0B3` hero the
    /// player owns, take `GetHeroXP` and `GetHeroStatBJ(..., false)` for STR/AGI/INT.
    ///
    /// The map's `geo` boolean is what makes it once-only: the later casts of 니카 re-apply the very
    /// first snapshot, even after the captured unit is gone. The engine's
    /// `GroupEnumUnitsOfPlayer` order is not registered, so the port takes the first such hero in
    /// army order and records that as the residual.
    pub fn teo_capture(&mut self) {
        if self.teo_restore.is_some() {
            return;
        }
        const TEO_TYPES: [&str; 3] = ["H099", "H0B2", "H0B3"];
        let Some(hero) = self
            .army
            .units
            .iter()
            .filter(|unit| TEO_TYPES.contains(&unit.raw.as_str()))
            .find_map(|unit| unit.hero.as_ref())
        else {
            return;
        };
        self.teo_restore = Some(TeoRestore {
            xp: hero.xp,
            attrs: [hero.attribute(0), hero.attribute(1), hero.attribute(2)],
        });
    }

    /// `Teo`'s restore half (`:28832-:28835`): `SetHeroXP(Zeo, Xeo, false)` and one
    /// `ModifyHeroStat(..., SET, value)` per attribute on the unit the fusion produced.
    ///
    /// `Zeo` is `FirstOfGroup(vI)`, the unit the recipe creation body just made, so the caller names
    /// it by its rawcode and this takes the army's last unit of that type (the one `fuse_one`
    /// appended). Uids are assigned lazily ([`crate::unit::Army::assign_ids`]), so a rawcode is the
    /// only handle a just-created unit has.
    pub fn teo_restore_into(&mut self, raw: &str) {
        let Some(snapshot) = self.teo_restore else {
            return;
        };
        let misc = self.map.misc.clone();
        let Some(unit) = self
            .army
            .units
            .iter_mut()
            .rev()
            .find(|unit| unit.raw == raw)
        else {
            return;
        };
        let Some(hero) = unit.hero.as_mut() else {
            return;
        };
        // Both natives are `SetHeroXP`/`ModifyHeroStat`; neither fires the level event `XC` the
        // trait body registers (`:8209` registers it on the `CQF` caster only), so no `AIF` runs.
        hero.raise_xp(snapshot.xp, &misc);
        for (index, value) in snapshot.attrs.iter().enumerate() {
            hero.set_attribute(index, *value);
        }
    }

    /// `CQF` `:8192-:8218` (the `A0RS` trait body) before its ability writes: `PC=unit` (`:8207`),
    /// `XC` registered (`:8209`), `SetHeroXP(unit, GetHeroXP + 270*AA)` (`:8210-:8211`), `AA=-11`
    /// (`:8212`). The `UnitAddAbility(A0RU)` / `UnitRemoveAbility(A0RS)` / FOOD writes that follow
    /// are the generic trait plan's.
    pub fn hero_cqf(&mut self, uid: u32) {
        if self.army.get(uid).and_then(|unit| unit.hero.as_ref()).is_none() {
            return;
        }
        self.pc_hero = Some(uid);
        let xp = self
            .army
            .get(uid)
            .and_then(|unit| unit.hero.as_ref())
            .map_or(0.0, |hero| hero.xp);
        let target = xp + 270.0 * self.hero_aa as f64;
        if target > xp {
            self.hero_add_xp(uid, target - xp);
        }
        self.hero_aa = -11;
    }

    /// `episode.make_attacker` against the loaded map, under the profile's weapon policy.
    ///
    /// The compat profile keeps the frozen oracle's `or 0` reading (`h011`/`h05P` carry the
    /// `UA1R_MISSING`/`UA1B_MISSING` sentinels and the golden replay stays bit-identical). A
    /// policy run resolves an absent `ua1b`/`ua1r` through the unit's `w3u` parent, which is what
    /// the installed game does: `h011` (parent `hrif`) fights at the base row's 400 range with its
    /// own 400 damage, and `h05P` takes the parent's 16 damage and 400 range. Every other weapon
    /// field (`ua1d`/`ua1s`/`ua1c`) keeps the documented A9 defaults either way.
    pub fn make_unit(&self, raw: &str) -> Attacker {
        let policy = self.weapon_policy();
        self.map
            .make_attacker_with(raw, policy)
            .unwrap_or_else(|error| panic!("make_attacker({raw}): {error}"))
            .with_position(self.army_xy)
    }

    /// The weapon policy the profile reads every `w3u` weapon field under: the installed engine's
    /// parent chain for `autonomous`, the frozen oracle's sentinel for `compat`.
    ///
    /// Every place that prices a *unit's own attack* (a lane body's queue, [`Self::make_unit`], the
    /// hidden air raid's DPS, the story body's DPS) reads the same policy, so the same unit cannot
    /// attack at one damage on the lane and another in a raid.
    pub fn weapon_policy(&self) -> WeaponPolicy {
        if self.config.profile == "autonomous" {
            WeaponPolicy::ParentChain
        } else {
            WeaponPolicy::PythonCompat
        }
    }

    // -----------------------------------------------------------------------
    // 미션 shop `h07A` (`crate::mission`)
    // -----------------------------------------------------------------------

    /// True when the player owns `tech`: `R00H` is [`Self::have_r00h`] (the round-20 boss `o01W`'s
    /// `rgt` :68643-:68662), the other four mission researches are [`Self::mission_techs`].
    pub fn mission_tech(&self, tech: &str) -> bool {
        match tech {
            "R00H" => self.have_r00h,
            other => self.mission_techs.contains(other),
        }
    }

    /// Whether the shop offers `ticket` right now: `SetPlayerUnitAvailableBJ` has not retired it
    /// (`:62248`, `:62314`), the ticket's `ureq` research is owned, and the `usma=1` stock has been
    /// replenished (`usrg=3600`, so one purchase per run).
    pub fn mission_available(&self, ticket: &str) -> bool {
        let Some(mission) = crate::mission::mission_for(ticket) else {
            return false;
        };
        if self.mission_retired.contains(ticket) {
            return false;
        }
        if !self.mission_tech(mission.activation_tech) {
            return false;
        }
        let restock = self
            .mission_restock_at
            .get(ticket)
            .copied()
            .unwrap_or(f64::NEG_INFINITY);
        self.game_time + 1e-9 >= restock
    }

    /// `YZo` :8561-:8614: create the ticket's boss for `Player(6)` at the centre of the buyer's line
    /// rect (`:8581` `CreateUnit(Player(6),GZo,RZo,XZo,270.)`, the rect being `cJ[0]=Dc`,
    /// `:58161`/`:81241`), stamp it `A901` at level 1 (`:8592-:8593`, the tag every Player(6) lane
    /// body carries) and arm both timers (`:8611-:8612`).
    ///
    /// Returns false when the shop would not sell the ticket, which is the same condition the mask
    /// reads. The reward is not paid here: `cZo` pays it 0-0.5 s after the boss dies.
    pub fn buy_mission(&mut self, ticket: &str) -> bool {
        if !self.mission_available(ticket) {
            return false;
        }
        let Some(mission) = crate::mission::mission_for(ticket) else {
            return false;
        };
        let armed = self.config.profile == "autonomous";
        let Ok((_, base_hp, armor, speed)) =
            self.map
                .spawn_row_for(mission.boss, self.config.difficulty, armed)
        else {
            return false;
        };
        let hp = if armed {
            base_hp + self.gorosei_flat_hp(mission.boss)
        } else {
            base_hp
        };
        self.lane_sid += 1;
        let sid = self.lane_sid;
        self.line.push(LaneRow {
            hp,
            armor,
            speed,
            // `GetRectCenterX/Y(cJ[mZo])` is `Dc`'s centre for player 0, which is the loop's
            // distance 0 (`episode::pos_at(0.0)`), the point the wave spawns at.
            position: 0.0,
            // `YZo` (`:8581-8599`) spawns `mission.boss` with `A911` (`#미션유닛`), `H9F(gZo, Iv)`,
            // and leaves `A11S` at level 1 (does not set `A11S` to `lp`).
            boss_raw: Some(mission.boss.to_owned()),
            a11s: 1,
            a9a1: LANE_ZERO_TAG,
            a04m: 0,
            a11y: Default::default(),
            max_hp: hp,
            // Checkpoint 59: the same own rate the lane's own spawn path reads.
            regen: if armed {
                self.map
                    .spell_life(mission.boss)
                    .map(|(_, regen)| regen)
                    .unwrap_or(0.0)
            } else {
                0.0
            },
            sid,
            is_mission: true,
            is_enraged: false,
            a04q: if armed { self.iv[0] } else { 0 },
            has_boss_auras: false,
        });
        self.mission_restock_at
            .insert(ticket.to_owned(), self.game_time + crate::mission::RESTOCK_SECONDS);
        self.missions.push(MissionRun {
            ticket: ticket.to_owned(),
            boss: mission.boss.to_owned(),
            sid,
            deadline: self.game_time + crate::mission::DEADLINE_SECONDS,
            next_tick: self.game_time + crate::mission::TICKER_SECONDS,
        });
        true
    }

    /// The reward condition's pays (`crate::mission::cites`): `CuF` gold, `Z6F` lumber,
    /// `XEt`/`yEt`/`mUt`/`hUt` wisps through [`Self::pay_reward_grant`], `YbF` trait points and
    /// `DAo(Player,1,0)` one 아이템 발굴 stack.
    pub fn pay_mission_reward(&mut self, ticket: &str) -> bool {
        let Some(mission) = crate::mission::mission_for(ticket) else {
            return false;
        };
        self.pay_reward_grant(mission.grant);
        self.traits += i64::from(mission.trait_points);
        if mission.dig > 0 {
            self.dig_stack = (self.dig_stack + i64::from(mission.dig)).min(10);
        }
        // `Mgo`'s tail (`:20722` `call ForGroup(cO[gv[Ygo]],dl)`): 250 XP to every hero of the
        // player's group. Only 모리아's ticket carries the body.
        if mission.group_xp > 0.0 {
            self.hero_xp_group(mission.group_xp);
        }
        true
    }

    /// One step of every live mission's two map timers, at game time `now`.
    ///
    /// `Gg` (60 s, one-shot) is `LZo` (`:19406-:19417`): if the boss still lives (`Npo`, `:19408`)
    /// it is removed and `cg` is set (`:19414`), which stops the ticker from paying. `mg` (0.5 s,
    /// repeating) is `cZo` (`:37987-:38020`): it returns while the boss lives (`:37991`) and pays the
    /// reward condition once (`:38011`). Both timers are due at t = 60.0; the expiry was registered
    /// first (`:8611` before `:8612`), so a boss that died at or before 60 s pays and one that is
    /// still alive fails.
    ///
    /// Returns the rows the deadline killed, so the caller can run the death handlers a `KillUnit`
    /// would (`lane_row_died`: the kill-gold roll and `p0o`).
    pub fn mission_tick(&mut self, now: f64) -> Vec<LaneRow> {
        let mut killed = Vec::new();
        if self.missions.is_empty() {
            return killed;
        }
        let mut index = 0;
        while index < self.missions.len() {
            let (sid, mut deadline, mut next_tick) = {
                let mission = &self.missions[index];
                (mission.sid, mission.deadline, mission.next_tick)
            };
            let mut resolved = false;
            loop {
                let expiry_due = now + 1e-9 >= deadline;
                let tick_due = now + 1e-9 >= next_tick;
                if !expiry_due && !tick_due {
                    break;
                }
                let alive = self.line.iter().any(|row| row.sid == sid);
                if expiry_due && (!tick_due || deadline <= next_tick) {
                    // `LZo` is one-shot: it fires at the deadline and never again.
                    if alive {
                        if let Some(position) = self.line.iter().position(|row| row.sid == sid) {
                            killed.push(self.line.remove(position));
                        }
                        resolved = true;
                        break;
                    }
                    deadline = f64::INFINITY;
                } else {
                    next_tick += crate::mission::TICKER_SECONDS;
                    if !alive {
                        let ticket = self.missions[index].ticket.clone();
                        self.pay_mission_reward(&ticket);
                        resolved = true;
                        break;
                    }
                }
            }
            if resolved {
                self.missions.remove(index);
            } else {
                let mission = &mut self.missions[index];
                mission.deadline = deadline;
                mission.next_tick = next_tick;
                index += 1;
            }
        }
        killed
    }

    /// `env._wisp_pick`: one `Zyt` open. `Zyt` `:34977-:35006` draws the global `Mto`, which is the
    /// shared `OI` LCG (`:4111-:4119`, no player parameter), so `autonomous` steps `self.shared`.
    /// `compat` keeps the frozen-golden `PyRandom` stream.
    pub fn wisp_pick(&mut self) -> String {
        // Zyt (:34977-:34978): the 1-in-10000 `e0IX` special is `$68303630` = `h060` (선박, wts STRING
        // 15411). `compat` keeps `h06C` because the frozen golden fixtures were recorded against
        // `ordr/episode.py:542-543`'s documented known-wrong decode; `autonomous` uses the map's ship.
        let special = if self.config.profile == "compat" {
            "h06C"
        } else {
            "h060"
        };
        if self.config.profile == "autonomous" {
            let pick =
                wisp_pick_shared(&mut self.shared, &mut self.counts, &mut self.picks, special);
            self.oi = self.shared.state();
            pick
        } else {
            wisp_pick(&mut self.rng, &mut self.counts, &mut self.picks, special)
        }
    }

    /// `env._apply_income` for the auto-open wisp track (WISPS_TO_LUMBER = 0).
    pub fn income(&mut self) {
        if self.round > 1 {
            // `T0o` (`:28052-:28062`, `Dk` 1..50 only) and `L0o` (`:18879-:18889`, `Dk` > 50 only)
            // are disjoint and both pay `yEt(Player,2)`; `yEt` (`:4755-:4758`) is
            // `DUt(eEt,$65304958,TEt,...)`, i.e. two more `e0IX` wisps per round.
            self.pending_wisps += 2;
        }
        if self.config.wisp_track == "held" {
            self.held_wisps += self.pending_wisps;
            self.pending_wisps = 0;
        }
        while self.pending_wisps > 0 {
            self.pending_wisps -= 1;
            // WISPS_TO_LUMBER = 0: every round wisp becomes a unit.
            let raw = self.wisp_pick();
            let unit = self.make_unit(&raw);
            self.army.add(unit).expect("fresh army");
        }
    }

    /// `o9F` `:62569-:62572`: the One Piece box grants the player A0KT, A0KU, A0KS and A0KR.
    ///
    /// A0KU is the `AHad` armour row `env` already pushes into [`Self::item_auras`]. The other three
    /// are `AOae` / `ACac` rows: A0KT is the `Oae2` +0.3 attack-speed buff at `aare` 99999, A0KS the
    /// `Oae1` -0.3 enemy movement slow at 1850, and A0KR the `Cac1` +0.3 damage buff at 99999.
    /// Magnitudes and radii are read from [`MapData::aura_ext_rows`] (`war3map.w3a`), never restated
    /// here, and the grants go into [`Self::item_aura_extents`], which only the autonomous combat
    /// model reads.
    pub fn apply_one_piece_auras(&mut self) {
        for ability in ["A0KT", "A0KS", "A0KR"] {
            let Some((extent, radius)) = self.map.aura_ext_rows.get(ability).copied() else {
                continue;
            };
            // Same replace rule the round applies: one row per ability id, first position kept.
            if let Some(slot) = self
                .item_aura_extents
                .iter_mut()
                .find(|(name, _, _)| name == ability)
            {
                slot.1 = extent;
                slot.2 = radius;
            } else {
                self.item_aura_extents
                    .push((ability.to_owned(), extent, radius));
            }
        }
    }

    /// `ddt` `:49370-:49407`: one A9A1-tagged Player(6) line death pays one exp to its own lane.
    ///
    /// The gate order is the script's: tag 0 returns (`:49374-:49376`); a lane whose `UQ[Vdt]` is
    /// null returns (`:49378-:49380`); an activated lane returns (`:49381-:49383`); then `JQ[Vdt]+1`
    /// (`:49384`). Activation is `if JQ[Vdt]==$8c` (`:49385`) - equality, and the `CQ` guard stops
    /// any later gain, so 140 is also the cap.
    pub fn evolution_kill(&mut self, tag_level: u8) {
        let now = self.game_time;
        self.evolution_kill_at(tag_level, now);
    }

    /// [`Self::evolution_kill`] with the game time at the death, so a timer started mid-round keeps
    /// its real 2.02 s offset instead of the round-start clock.
    pub fn evolution_kill_at(&mut self, tag_level: u8, now: f64) {
        let Some(index) = evolution_lane(tag_level) else {
            return;
        };
        let lane = &mut self.evolution[index];
        if lane.body.is_none() || lane.activated {
            return;
        }
        lane.exp += 1;
        if lane.exp == EVOLUTION_EXP_TARGET {
            lane.activated = true;
            // `TimerStart(Jg[Bdt],.02,true,Mb)` (`:49403`): the replacement is the 101st callback.
            lane.timer = Some(EvolutionTimer::start(now));
        }
    }

    /// Run every due evolution timer callback at `now`; the 101st replaces the paused body.
    pub fn advance_evolution_to(&mut self, now: f64) {
        for index in 0..EVOLUTION_LANES {
            let Some(mut timer) = self.evolution[index].timer else {
                continue;
            };
            timer.advance_to(now);
            if !timer.replacement_due() {
                self.evolution[index].timer = Some(timer);
                continue;
            }
            // `adt` `:35822-:35830`: hide/kill `UQ[Vdt]`, then
            // `:35827 set bj_lastCreatedUnit=CreateUnit(Player(wdt),GetUnitTypeId(UQ[wdt]),Ddt,ldt,bj_UNIT_FACING)`.
            if let Some(raw) = self.evolution[index].body.take() {
                let unit = self.make_unit(&raw);
                self.army.add(unit).expect("evolution body replacement");
            }
            self.evolution[index].timer = None;
        }
    }

    /// Advance the lanes to the model's game clock (used at the round-end increment).
    pub fn advance_evolution(&mut self) {
        let now = self.game_time;
        self.advance_evolution_to(now);
    }

    /// `RNF` `:26299-:26309`: create the `$68304635` (h0F5) body at the spell target.
    ///
    /// `CreateUnit(go,$68304635,mNF,GNF,bj_UNIT_FACING)` (`:26302`) uses `go` = Player(4)
    /// (`:78810`); `UnitAddAbility(rNF,$41304a57)` (`:26303`) adds A0JW; the row's w3u `uabi`
    /// already carries Aloc, so the `UnitApplyTimedLife(rNF,$42487765,1.)` guard at `:26305` is
    /// always true and the body lives exactly 1 second. The stomp order (`:26304`) is applied by
    /// the caller at cast time, so no order state is kept on the body.
    ///
    /// Returns the body index, or `None` off the autonomous profile.
    pub fn spawn_h0f5(&mut self, point: (f64, f64)) -> Option<usize> {
        if self.config.profile != "autonomous" {
            return None;
        }
        let mut abilities = self.map.unit_abilities(crate::entity::H0F5_RAW);
        abilities.push(crate::entity::A0JW.to_owned());
        let hp = self.map.real_or(crate::entity::H0F5_RAW, "uhpm", 0.0);
        Some(self.spawns.create(crate::entity::Spawned {
            rawcode: crate::entity::H0F5_RAW.to_owned(),
            owner: crate::entity::RNF_OWNER,
            position: point,
            remaining_life: Some(crate::entity::H0F5_TIMED_LIFE),
            abilities,
            hp,
            amov_stripped: None,
        }))
    }

    /// `p0o` `:63860`: create the `$68303735` (h075) chest for the map's `N0o` player index.
    ///
    /// `CreateUnit(Player(N0o),$68303735,GetRectCenterX(vj[N0o]),GetRectCenterY(vj[N0o]),270.)`
    /// at `:63860`, then `UnitRemoveAbility(bj_lastCreatedUnit,$416d6f76)` at `:63861`. Nothing in
    /// `p0o` gives the chest a timed life, so `remaining_life` is `None`; the open handler's own
    /// `ShowUnit`/`KillUnit` (`:62554-:62555`) is the only removal.
    ///
    /// Returns the body index, or `None` off the autonomous profile or for a player index the
    /// `vj` table does not have.
    pub fn spawn_bounty_chest(&mut self, player: u32) -> Option<usize> {
        if self.config.profile != "autonomous" {
            return None;
        }
        let position = *crate::entity::VJ_CENTRES.get(player as usize)?;
        let abilities = self.map.unit_abilities(crate::entity::H075_RAW);
        let hp = self.map.real_or(crate::entity::H075_RAW, "uhpm", 0.0);
        Some(self.spawns.create(crate::entity::Spawned {
            rawcode: crate::entity::H075_RAW.to_owned(),
            owner: player,
            position,
            remaining_life: None,
            abilities,
            hp,
            amov_stripped: Some(true),
        }))
    }

    /// Whether a live `$68303735` (h075) body exists for the `A0KQ` chest interaction `o9F`
    /// (`:62547-:62566`). The berry layer opens the box by reading [`EpisodeState::chest_target`]
    /// and then removing it from [`EpisodeState::spawns`].
    pub fn chest_target_available(&self) -> bool {
        self.spawns.find(crate::entity::H075_RAW).is_some()
    }

    /// The live h075 body behind [`EpisodeState::chest_target_available`].
    pub fn chest_target(&self) -> Option<&crate::entity::Spawned> {
        self.spawns.find(crate::entity::H075_RAW)
    }

    /// FOUNDATION checkpoint 16: start tracking the mana of army units the spell layer has not
    /// seen yet, at their type's initial mana (`umpi`) at game time `now`.
    pub fn spell_mana_init(&mut self, map: &MapData, now: f64) {
        for unit in &self.army.units {
            if !self.spell_mana.contains_key(&unit.uid) {
                if let Some((init, _, _)) = map.spell_mana(&unit.raw) {
                    self.spell_mana.insert(unit.uid, (init, now));
                }
            }
        }
    }

    /// FOUNDATION checkpoint 16: start tracking army unit life (spawned at full life) for the
    /// spell layer's `GetUnitState`/`SetUnitState` counters.
    ///
    /// FOUNDATION checkpoint 58: a **hero** army body starts at the hero model's pool - its type's
    /// `uhpm` plus `StrHitPointBonus * STR` ([`MapData::spell_life_hero`]) - so a script hit on one
    /// has the same number a script-visible read answers.
    pub fn spell_life_init(&mut self, map: &MapData, now: f64) {
        for unit in &self.army.units {
            if !self.spell_life.contains_key(&unit.uid) {
                let row = match &unit.hero {
                    Some(hero) => map.spell_life_hero(&unit.raw, hero),
                    None => map.spell_life(&unit.raw),
                };
                if let Some((max, _)) = row {
                    self.spell_life.insert(unit.uid, (max, now));
                }
            }
        }
    }

    /// Current (life, max life) of army unit `uid` at game time `now`.
    ///
    /// FOUNDATION checkpoint 54: a **friendly** life-regeneration aura covering the body scales its
    /// own rate by `1 + Uau2` ([`Self::spell_aura_life_regen`]); the map's carriers are
    /// `Uau2` 2.0, i.e. three times a body's own `uhpr` while it stands in the aura.
    ///
    /// FOUNDATION checkpoint 58: `hero` is the body's own hero state, so a hero's pool and rate
    /// carry the hero model's STR terms ([`MapData::spell_life_hero`]); a non-hero body passes
    /// `None` and reads its type row.
    pub fn spell_life_now(&self, map: &MapData, uid: u32, raw: &str, x: f64, y: f64, now: f64, hero: Option<&crate::hero::HeroStats>) -> Option<(f32, f32)> {
        let (max, regen) = match hero {
            Some(hero) => map.spell_life_hero(raw, hero)?,
            None => map.spell_life(raw)?,
        };
        // WC3 `AUau` default `Uau3 == 0` is flat HP/s added to the body's own `uhpr` (`regen + aura_life`).
        let regen = regen + self.spell_aura_life_regen_for(x, y, now, Some(uid));
        let (life, at) = *self.spell_life.get(&uid)?;
        Some(((life + regen * (now - at).max(0.0)).min(max) as f32, max as f32))
    }

    /// FOUNDATION checkpoint 27: the unit type world key `key` currently *is* - its own type, or
    /// the other form of an `AEme` row while a `metamorphosis` cast of its is live. `0` when the
    /// body has no type the episode knows (nothing to present).
    pub fn spell_morph_now(&self, key: u64, now: f64) -> Option<i32> {
        self.spell_morphs.get(&key).filter(|morph| morph.active(now)).map(|morph| morph.type_id)
    }

    /// FOUNDATION checkpoint 28: world body `key`'s propulsion window in radians - the value the
    /// script last wrote with `SetUnitPropWindow`, else its type's own (`MapData::spell_prop_window`,
    /// the `uprw` of `raw` or its parent's `propWin`). `raw` is the body's presented type, so a live
    /// morph reads its form's window ([`Self::spell_morph_raw`]).
    pub fn spell_prop_now(&self, map: &MapData, key: u64, raw: &str) -> Option<f32> {
        self.spell_prop_windows.get(&key).copied().or_else(|| map.spell_prop_window(raw))
    }

    /// FOUNDATION checkpoint 27: the rawcode key `key` is presented as at `now` - the morph's form
    /// while it is live, else `raw` (the body's own type). Every script-visible read of the body's
    /// type, abilities, classes, pools, speed, acquisition range and on-attack handler goes through
    /// this, so a morph is one answer in one place.
    pub fn spell_morph_raw(&self, key: u64, raw: &str, now: f64) -> String {
        match self.spell_morph_now(key, now) {
            Some(form) => crate::spell::rawcode(form),
            None => raw.to_owned(),
        }
    }

    /// FOUNDATION checkpoint 17: the dummy-cast buffs on world key `key` still active at `now`.
    ///
    /// This copies them into a fresh `BTreeMap`. Callers that only read one field use
    /// [`Self::spell_buffs_at`], which borrows instead: the combat tick reads a row's buffs two or
    /// three times per tick (stun, slow, speed, ethereal), so the copy was one heap block per row
    /// per tick per reader, on the round's innermost loop.
    pub fn spell_buffs_now(&self, key: u64, now: f64) -> BTreeMap<i32, crate::spell::Buff> {
        self.spell_buffs_at(key, now).map(|(id, b)| (*id, *b)).collect()
    }

    /// The buffs on world key `key` still active at `now`, borrowed, in buff-id order.
    ///
    /// The same rows and the same order [`Self::spell_buffs_now`] returns, without the map.
    pub fn spell_buffs_at(
        &self,
        key: u64,
        now: f64,
    ) -> impl Iterator<Item = (&i32, &crate::spell::Buff)> {
        self.spell_buffs
            .get(&key)
            .into_iter()
            .flat_map(|buffs| buffs.iter())
            .filter(move |(_, buff)| buff.active(now))
    }

    /// Whether world key `key` carries an active dummy-cast stun at `now`. A **sleep** is a stun
    /// (FOUNDATION checkpoint 47): the engine's `CAbilitySleep` applies the same `SLEEPING` state a
    /// stun is and only its wake rule differs, so every reader of a stun reads a sleep too.
    pub fn spell_stunned(&self, key: u64, now: f64) -> bool {
        !self.spell_buffs.is_empty()
            && self
                .spell_buffs_at(key, now)
                .any(|(_, b)| matches!(b.kind, crate::spell::BuffKind::Stun | crate::spell::BuffKind::Sleep))
    }

    /// FOUNDATION checkpoint 47: world key `key` took a hit. The engine's sleep ends the moment its
    /// target is damaged (Warsmash `CUnitDefaultSleepListener` removes every `SLEEPING` state-mod
    /// buff on any damage), so this drops the body's sleeping buffs. Called wherever the port lands
    /// damage on a body it damages.
    pub fn note_hit(&mut self, key: u64) -> bool {
        if self.spell_buffs.is_empty() {
            return false;
        }
        if let Some(buffs) = self.spell_buffs.get_mut(&key) {
            let before = buffs.len();
            buffs.retain(|_, b| !matches!(b.kind, crate::spell::BuffKind::Sleep));
            return buffs.len() != before;
        }
        false
    }

    /// FOUNDATION checkpoint 47: whether world key `key` carries the **ethereal** state at `now`
    /// (an `AHbn` banish), and if so the movement-speed fraction the row takes off it.
    pub fn spell_ethereal(&self, key: u64, now: f64) -> Option<f32> {
        if self.spell_buffs.is_empty() {
            return None;
        }
        self.spell_buffs_at(key, now).find_map(|(_, b)| match b.kind {
            crate::spell::BuffKind::Ethereal { move_speed } => Some(move_speed),
            _ => None,
        })
    }

    /// FOUNDATION checkpoint 47: the factor an **ethereal** body's incoming hit is scaled by - the
    /// engine's `EtherealDamageBonus` table (Warsmash `CUnitDefaultEtherealDamageModListener`):
    ///
    /// * a hit whose damage type is `DAMAGE_TYPE_NORMAL` deals **nothing** unless its attack type is
    ///   Magic (`setBaseDamage(0)`, `setBonusDamage(0)`, `setDamageMultiplier(0)`);
    /// * a Magic attack takes the table's `MAGIC` column, a Spells one its `SPELLS` column (1.66
    ///   each on the stock row the map does not override -
    ///   [`crate::misc::GameplayConstants::ethereal_bonus`]);
    /// * every other hit is unchanged.
    ///
    /// A body that is not ethereal answers 1.0, so the call sites can multiply unconditionally.
    pub fn spell_ethereal_taken(
        &self,
        map: &crate::episode::MapData,
        key: u64,
        now: f64,
        attack: Option<crate::misc::AttackKind>,
        damage: i32,
    ) -> f64 {
        use crate::misc::AttackKind;
        if self.spell_ethereal(key, now).is_none() {
            return 1.0;
        }
        if damage == crate::episode::SPELL_DAMAGE_TYPE_NORMAL && attack != Some(AttackKind::Magic) {
            return 0.0;
        }
        let (magic, spells) = map.misc.ethereal_bonus();
        match attack {
            Some(AttackKind::Magic) => magic,
            Some(AttackKind::Spells) => spells,
            _ => 1.0,
        }
    }

    /// The movement-speed reduction of the active `Aslo` buffs on world key `key` at `now`
    /// (distinct buff ids add; one id holds one cast).
    pub fn spell_move_slow(&self, key: u64, now: f64) -> f64 {
        if self.spell_buffs.is_empty() {
            return 0.0;
        }
        self.spell_buffs_at(key, now)
            .map(|(_, b)| match b.kind {
                // FOUNDATION checkpoint 47: an ethereal body moves at `1 - Hbn1` - the same
                // fraction channel the `Aslo` slow uses, so one reader covers both.
                crate::spell::BuffKind::Slow { move_speed, .. } => f64::from(move_speed),
                crate::spell::BuffKind::Ethereal { move_speed } => f64::from(move_speed),
                // FOUNDATION checkpoint 52: an `Aprg` purge - a full stop for its `pause` window,
                // then the row's initial reduction lerped back to 0 over the rest of the buff
                // (`engine-external:purge`).
                crate::spell::BuffKind::Purge { initial, pause } => {
                    let elapsed = (now - b.from).max(0.0);
                    let duration = (b.until - b.from).max(0.0);
                    let pause = f64::from(pause);
                    if elapsed <= pause || duration <= pause {
                        1.0
                    } else {
                        let t = ((elapsed - pause) / (duration - pause)).clamp(0.0, 1.0);
                        f64::from(initial) * (1.0 - t)
                    }
                }
                _ => 0.0,
            })
            .sum()
    }

    /// The damage-taken increase of the `Absk` buffs active on world key `key` at `now`: what a
    /// body's `berserk` cast adds to every hit it takes (FOUNDATION checkpoint 31). Distinct buff
    /// ids add, like the slow reader above.
    pub fn spell_damage_increase(&self, key: u64, now: f64) -> f64 {
        if self.spell_buffs.is_empty() {
            return 0.0;
        }
        self.spell_buffs_at(key, now)
            .map(|(_, b)| match b.kind {
                crate::spell::BuffKind::Berserk { damage_taken } => f64::from(damage_taken),
                _ => 0.0,
            })
            .sum()
    }

    /// FOUNDATION checkpoint 45: the armour a body's own **buff** removes or grants - `ANab`'s `Nab3`
    /// and `Afae`'s `Fae1`, which the engine applies as a negative armour buff for the ability's
    /// duration ([`crate::spell::BuffKind::Armor`]). Read wherever the port prices a body's armour,
    /// beside the row's own ladder and any script dummy's aura covering it.
    pub fn spell_buff_armor(&self, key: u64, now: f64) -> f64 {
        if self.spell_buffs.is_empty() {
            return 0.0;
        }
        self.spell_buffs_at(key, now)
            .map(|(_, b)| match b.kind {
                crate::spell::BuffKind::Armor { delta } => f64::from(delta),
                _ => 0.0,
            })
            .sum()
    }

    /// FOUNDATION checkpoint 45: the **damage-dealt** fraction of the buffs active on world key
    /// `key` at `now`, added to `1` where the port computes that body's own attack damage
    /// (`Acht`/`Aroa`'s `Roa1`, [`crate::spell::BuffKind::Damage`]). Distinct buff ids add, the same
    /// way the damage-taken reader above does. Only an army body's attack is a number the port
    /// computes; a lane row's own attack is not modelled (the port's lane bodies take every hit and
    /// deal none), so a buff this reader would apply to one changes nothing - a residual, recorded
    /// in the checkpoint-45 note rather than silently dropped.
    pub fn spell_damage_dealt(&self, key: u64, now: f64) -> f64 {
        if self.spell_buffs.is_empty() {
            return 0.0;
        }
        self.spell_buffs_at(key, now)
            .map(|(_, b)| match b.kind {
                crate::spell::BuffKind::Damage { fraction } => f64::from(fraction),
                _ => 0.0,
            })
            .sum()
    }

    /// FOUNDATION checkpoint 55: the **signed** movement-speed fraction of the buffs active on world
    /// key `key` at `now`, added to the speed the lane walk already computes (`ANsi`'s `Nsi3`,
    /// [`crate::spell::BuffKind::Speed`]). Distinct buff ids add, the way the readers above do; a
    /// positive value is a speedup (the map's `A0YU` is +0.2) and a negative one a slow, so it
    /// composes with - rather than replaces - the `Slow`/`Ethereal` reduction `spell_move_slow`
    /// answers.
    pub fn spell_speed_delta(&self, key: u64, now: f64) -> f64 {
        if self.spell_buffs.is_empty() {
            return 0.0;
        }
        self.spell_buffs_at(key, now)
            .map(|(_, b)| match b.kind {
                crate::spell::BuffKind::Speed { move_speed, .. } => f64::from(move_speed),
                _ => 0.0,
            })
            .sum()
    }

    /// FOUNDATION checkpoint 55: the **flat** attack-damage increase of the buffs active on world key
    /// `key` at `now` (`ANbr`'s `Nbr1`, [`crate::spell::BuffKind::FlatDamage`]) - the number the
    /// engine adds to the body's own swing damage, not a fraction of it. Read where the port computes
    /// an army body's own attack, beside [`Self::spell_damage_dealt`]'s fraction.
    pub fn spell_flat_damage(&self, key: u64, now: f64) -> f64 {
        if self.spell_buffs.is_empty() {
            return 0.0;
        }
        self.spell_buffs_at(key, now)
            .map(|(_, b)| match b.kind {
                crate::spell::BuffKind::FlatDamage { amount } => f64::from(amount),
                _ => 0.0,
            })
            .sum()
    }

    /// The movement-speed delta of every script dummy's aura covering `(x, y)` at `now`
    /// (FOUNDATION checkpoint 31). Auras add, the same way the item aura extents do.
    pub fn spell_aura_move(&self, x: f64, y: f64, now: f64) -> f64 {
        if self.spell_auras.is_empty() {
            return 0.0;
        }
        self.spell_auras
            .values()
            .filter(|a| a.covers(x, y, now))
            .map(|a| a.move_speed)
            .sum()
    }

    /// The armour delta of every script dummy's aura covering `(x, y)` at `now` - an `AHad` carrier's
    /// `Had1` (FOUNDATION checkpoint 38). Negative on every row the map ships (an armour-break aura),
    /// so a body inside one takes `armor + delta` at the port's armour reads. Distinct carriers add,
    /// the same way the movement slows above do.
    pub fn spell_aura_armor(&self, x: f64, y: f64, now: f64) -> f64 {
        if self.spell_auras.is_empty() {
            return 0.0;
        }
        self.spell_auras
            .values()
            .filter(|a| a.covers(x, y, now))
            .map(|a| a.armor)
            .sum()
    }

    /// FOUNDATION checkpoint 48: the **one** number the port prices a lane row's defence with - the
    /// row's own `udef`-derived armour, every armour ladder it carries (`A04M` on the row's own
    /// level, `A04N`/`A04O`/`A04P` on the levels the script wrote), a cast's armour-cut buff
    /// (`ANab`'s `Nab3`, `Afae`'s `Fae1`) and every script dummy's `AHad` aura covering the body's
    /// own point.
    ///
    /// Before this checkpoint each site that priced a hit carried its own copy of part of that sum:
    /// the army's lane hit knew `A04M`, a cast's armour buff and a dummy's aura; the armed dummy's
    /// swing knew the aura and the buff; the acid's tick knew only `A04M`; and `spell_bridge`'s lane
    /// hit carried all five terms. Two sources on one tick could therefore hit the same body at two
    /// different armours - a port defect, not a map number. The sum lives here once, and
    /// [`Self::body_armor`] (`BlzGetUnitArmor`'s answer) reads the same function, which is what the
    /// engine's own getter is: the value the armour reduction uses, not a presentation copy of it.
    /// FOUNDATION checkpoint 52: the point a lane row is presented at - its track position
    /// (`pos_at`) plus the across-track offset a script `SetUnitX`/`SetUnitY` left on it
    /// ([`Self::spell_offsets`]). Every site that measures to the row (a cast's distance, an
    /// aura's coverage, a swung dummy's range) reads this pair, so the script's own arithmetic on
    /// `GetUnitX`/`GetUnitY` stays exact.
    pub fn lane_point(&self, index: usize) -> (f64, f64) {
        let Some(row) = self.line.get(index) else { return pos_at(0.0) };
        let p = pos_at(row.position);
        let (dx, dy) = self
            .spell_offsets
            .get(&crate::spell::lane_key(index, row.sid))
            .copied()
            .unwrap_or((0.0, 0.0));
        (p.0 + dx, p.1 + dy)
    }

    /// Effective lane-combat position of an army unit: live combat position (`army_live_pos`) if
    /// moved during the current round, else `unit.position` if explicitly placed away from the
    /// spawn anchor `army_xy`, else the lane anchor `LC`.
    pub fn army_unit_pos(&self, unit: &Attacker) -> (f64, f64) {
        if let Some(&p) = self.army_live_pos.get(&unit.uid) {
            return p;
        }
        if unit.position != (0.0, 0.0) && unit.position != self.army_xy {
            unit.position
        } else {
            LC
        }
    }

    /// Helper: live ability level of an army unit, honoring both script `spell_ability_levels`
    /// writes and the unit's own `ability_levels` map (defaulting to 1).
    pub fn army_ability_level(&self, unit: &Attacker, ability: &str) -> u32 {
        let key = crate::spell::body_key(crate::spell::Body::Army(unit.uid));
        if let Some(level) = self
            .spell_ability_levels
            .get(&key)
            .and_then(|m| m.get(&crate::spell::type_id(ability)))
            .copied()
        {
            return level.max(1) as u32;
        }
        unit.ability_level(ability)
    }

    /// Add `unit` to the player's army, applying `fNo` (`:51647-51660`) `lp += 10` on `h041`/`h048`
    /// entry under `autonomous` (so non-fused `e015`/`e019`/`h06D` draws match WC3), plus
    /// Ponegryph decoder (`JO`), Vegapunk `AJ`, and `h02P` `Tp[p]` tracking.
    pub fn grant_army_unit(
        &mut self,
        unit: Attacker,
    ) -> Result<UnitId, crate::unit::ArmyError> {
        let is_lp_unit = matches!(unit.raw.as_str(), "h041" | "h048");
        let is_decoder = matches!(unit.raw.as_str(), "H098" | "H0AA" | "h08R");
        let is_vegapunk = unit.raw == "H0AA";
        let is_nami = unit.raw == "h02P";
        let uid = self.army.add(unit)?;
        if self.config.profile == "autonomous" {
            if is_lp_unit {
                self.a11s_level += 10;
            }
            if is_decoder {
                self.ponegryph_decoder_present = true;
            }
            if is_vegapunk {
                self.hero_aj = self.hero_aj.max(1);
            }
            if is_nami && !self.nami_tp_applied {
                self.nami_tp_applied = true;
                self.line_gold_mult += 0.6;
            }
        }
        Ok(uid)
    }

    /// Whether a lane row still carries an enraged aura (`A08S`/`A08T`/`A128`/`A0RT`), allowing
    /// script `UnitRemoveAbility` (`:64815-64820`) to strip it via `spell_ability_levels` == 0.
    pub(crate) fn lane_enraged_aura_active(&self, index: usize, ability: i32) -> bool {
        let Some(row) = self.line.get(index) else {
            return false;
        };
        if !row.is_enraged {
            return false;
        }
        let key = crate::spell::lane_key(index, row.sid);
        match self
            .spell_ability_levels
            .get(&key)
            .and_then(|m| m.get(&ability))
            .copied()
        {
            Some(lv) => lv > 0,
            None => true,
        }
    }

    /// Activate the round-50 New World Gorosei curse (`Fft` `:12432-12574`) on God/Nightmare
    /// unless Nika (`nv == 2`) is already on the board (`Emet` banishes Gorosei at `:12447`).
    pub fn activate_gorosei(&mut self) {
        if self.config.profile != "autonomous"
            || !matches!(self.config.difficulty, Difficulty::God | Difficulty::Nightmare)
            || self.nv == 2
            || self.gorosei_active != 0
        {
            return;
        }
        let which = if self.gorosei_drawn != 0 {
            self.gorosei_drawn
        } else {
            let drawn = self.shared.mto(1, 3) as u8;
            self.gorosei_drawn = drawn;
            drawn
        };
        self.gorosei_active = which;
        let nightmare = self.config.difficulty == Difficulty::Nightmare;
        match which {
            // Warcury (`o02E`, `:12485-12517`): Rv/Iv -= 10 (God) or -15 (Nightmare).
            1 => {
                let delta = if nightmare { 15 } else { 10 };
                self.story_rv_delta -= delta;
                for iv in &mut self.iv {
                    *iv -= i64::from(delta);
                }
            }
            // Saturn (`o031`, `:12518-12548`): lp -= 7 (God) or -10 (Nightmare).
            2 => {
                let delta = if nightmare { 10 } else { 7 };
                self.a11s_level -= delta;
            }
            // Nusjuro (`o032`, `:12549-12573`): aura/tech only (read dynamically via helpers).
            _ => {}
        }
    }

    /// Clear active Gorosei curse when Nika (`ET02`) is fused (`Teo` `:28787-28830`).
    pub fn clear_gorosei(&mut self) {
        if self.gorosei_active == 0 {
            return;
        }
        let nightmare = self.config.difficulty == Difficulty::Nightmare;
        match self.gorosei_active {
            1 => {
                let delta = if nightmare { 15 } else { 10 };
                self.story_rv_delta += delta;
                for iv in &mut self.iv {
                    *iv += i64::from(delta);
                }
            }
            2 => {
                let delta = if nightmare { 10 } else { 7 };
                self.a11s_level += delta;
            }
            _ => {}
        }
        self.gorosei_active = 0;
    }

    /// Gorosei `R00S` (lane creep) and `R01W` (boss) flat HP tech levels (`:12499-12572`).
    pub fn gorosei_hp_tech_levels(&self) -> (u32, u32) {
        if self.config.profile != "autonomous" || self.gorosei_active == 0 {
            return (0, 0);
        }
        let nightmare = self.config.difficulty == Difficulty::Nightmare;
        match (self.gorosei_active, nightmare) {
            (1, false) => (5, 15),
            (1, true) => (10, 25),
            (2, false) => (5, 5),
            (2, true) => (10, 10),
            (3, false) => (15, 5),
            (3, true) => (25, 10),
            _ => (0, 0),
        }
    }

    /// Flat HP bonus from active Gorosei `R00S`/`R01W` for a spawned `Player(6)` unit.
    pub fn gorosei_flat_hp(&self, raw: &str) -> f64 {
        let (r00s, r01w) = self.gorosei_hp_tech_levels();
        self.map.gorosei_flat_hp(raw, r00s, r01w)
    }

    /// Global enemy armor bonus from Warcury `A13D` (`+10` God / `+15` Nightmare).
    pub fn gorosei_enemy_armor(&self) -> f64 {
        if self.config.profile != "autonomous" || self.gorosei_active != 1 {
            return 0.0;
        }
        if self.config.difficulty == Difficulty::Nightmare {
            15.0
        } else {
            10.0
        }
    }

    /// Global enemy HP/s regen from `GF`'s `A0Z2`/`A0Z3` lv2-3 under Gorosei (`:12502-12568`).
    pub fn gorosei_enemy_regen(&self) -> f64 {
        if self.config.profile != "autonomous" || self.gorosei_active == 0 {
            return 0.0;
        }
        let nightmare = self.config.difficulty == Difficulty::Nightmare;
        match (self.gorosei_active, nightmare) {
            (1 | 3, false) => 250_000.0,
            (1 | 3, true) => 500_000.0,
            (2, false) => 500_000.0,
            (2, true) => 900_000.0,
            _ => 0.0,
        }
    }

    /// Global `GF` enemy move speed bonus (`A0Z1` +12% Hell, `A0Z2`/`A0Z3` +25% God/Nightmare,
    /// plus Nusjuro `A13F` +10% God / +15% Nightmare).
    pub fn gf_enemy_speed(&self) -> f64 {
        if self.config.profile != "autonomous" {
            return 0.0;
        }
        let base = match self.config.difficulty {
            Difficulty::Hell => 0.12,
            Difficulty::God | Difficulty::Nightmare => 0.25,
            _ => 0.0,
        };
        let nusjuro = if self.gorosei_active == 3 {
            if self.config.difficulty == Difficulty::Nightmare {
                0.15
            } else {
                0.10
            }
        } else {
            0.0
        };
        base + nusjuro
    }

    /// Global player attack-damage penalty from Saturn `A13G` (`-20%` God / `-30%` Nightmare).
    pub fn gorosei_player_damage(&self) -> f64 {
        if self.config.profile != "autonomous" || self.gorosei_active != 2 {
            return 0.0;
        }
        if self.config.difficulty == Difficulty::Nightmare {
            -0.30
        } else {
            -0.20
        }
    }

    /// Global player attack-speed penalty from Nusjuro `A13E` (`-10%` God / `-15%` Nightmare).
    pub fn gorosei_player_as(&self) -> f64 {
        if self.config.profile != "autonomous" || self.gorosei_active != 3 {
            return 0.0;
        }
        if self.config.difficulty == Difficulty::Nightmare {
            -0.15
        } else {
            -0.10
        }
    }

    /// Live Story Stage `Rv` (`A04Q` level), incorporating Warcury's `-10` / `-15` modifier.
    pub fn effective_rv(&self) -> u32 {
        let base = crate::story::rv_level(self.config.difficulty) as i32;
        (base + self.story_rv_delta).max(1) as u32
    }

    /// Combined `A04Q` (line `Iv` magic resist/amp) and `A04R` (`AIsr` `1.0 - isr2` magic amp)
    /// multiplier on lane row `index`.
    pub fn lane_taken_scale(
        &self,
        map: &MapData,
        index: usize,
        incoming: IncomingAttack,
    ) -> f64 {
        let Some(row) = self.line.get(index) else {
            return 1.0;
        };
        let key = crate::spell::lane_key(index, row.sid);
        let levels = self.spell_ability_levels.get(&key);
        let a04q = levels
            .and_then(|m| m.get(&crate::spell::A04Q))
            .copied()
            .unwrap_or(row.a04q as i32)
            .max(0) as u32;
        let mut taken = if a04q == 0 {
            1.0
        } else {
            crate::story::a04q_damage_scale(a04q, incoming)
        };
        if incoming == IncomingAttack::Magic {
            let a04r = levels
                .and_then(|m| m.get(&crate::spell::A04R))
                .copied()
                .unwrap_or(0)
                .max(0) as u32;
            // WC3 `AIsr`: damage_taken = 1.0 - isr2 (negative isr2 = magic amplification).
            taken *= 1.0 - map.a04r_taken(a04r);
        }
        taken
    }

    /// Base + difficulty-scaled max HP of hidden target `name` (mirrors [`initial_hidden_hp`]).
    pub fn hidden_max_hp(&self, name: &str) -> f64 {
        let Some((_, hp, _, _, _)) = HIDDEN_TARGETS.iter().find(|row| row.0 == name) else {
            return 0.0;
        };
        if self.config.profile == "autonomous" {
            if let Some(raw) = crate::hidden::target_raw(name) {
                let techs = player5_techs_for(self.config.difficulty, true);
                let (hp_mult, _) = self.map.tech_mods_with(raw, &techs, true);
                return *hp * hp_mult;
            }
        }
        *hp
    }

    /// Whether `unit` is currently stationed at the Story Stage (`Oc`) under `autonomous`.
    pub fn unit_at_oc(&self, unit: &Attacker) -> bool {
        if self.config.profile != "autonomous"
            || !self.story_enabled()
            || self.story_stage >= 14
            || self.story_pending >= 0
        {
            return false;
        }
        if unit.has_ability("A0TJ")
            || self.hidden_air_raid.contains(&unit.uid)
            || !self.map.unit_is_armed(&unit.raw)
            || self.map.umvs_or(&unit.raw, 0.0) <= 0.0
        {
            return false;
        }
        if unit.uid != 0
            && (self
                .hidden_return_until
                .get(&unit.uid)
                .copied()
                .unwrap_or(0.0)
                > 1e-9
                || self
                    .unit_story_return
                    .get(&unit.uid)
                    .copied()
                    .unwrap_or(0.0)
                    > 1e-9)
        {
            return false;
        }
        let Some(need) = self.story_walk_seconds() else {
            return false;
        };
        if self.unit_story_travel.is_empty() {
            return self.story_travel + 1e-9 >= need;
        }
        if unit.uid != 0 {
            self.unit_story_travel
                .get(&unit.uid)
                .copied()
                .unwrap_or(0.0)
                + 1e-9
                >= need
        } else {
            self.story_travel + 1e-9 >= need
        }
    }

    /// Whether `unit` is absent from the lane (`A0TJ` warehouse, hidden raid, returning, or at `Oc`).
    pub fn unit_unavailable_for_lane(&self, unit: &Attacker) -> bool {
        if self.config.profile != "autonomous" {
            return false;
        }
        unit.has_ability("A0TJ")
            || (self.ponegryph_in_progress
                && self
                    .ponegryph_decoder_uid
                    .is_some_and(|d| d != 0 && d == unit.uid))
            || self.hidden_air_raid.contains(&unit.uid)
            || (unit.uid != 0
                && (self
                    .hidden_return_until
                    .get(&unit.uid)
                    .copied()
                    .unwrap_or(0.0)
                    > 1e-9
                    || self
                        .unit_story_return
                        .get(&unit.uid)
                        .copied()
                        .unwrap_or(0.0)
                        > 1e-9))
            || self.unit_at_oc(unit)
    }

    /// `A04R` (`AIsr` `1.0 - isr2`) magic amplification multiplier on the live Story Stage.
    pub fn stage_a04r_scale(&self, map: &MapData, incoming: IncomingAttack) -> f64 {
        if incoming != IncomingAttack::Magic || !(0..14).contains(&self.story_stage) {
            return 1.0;
        }
        let key = crate::spell::stage_body_key(self.story_stage as usize);
        let a04r = self
            .spell_ability_levels
            .get(&key)
            .and_then(|m| m.get(&crate::spell::A04R))
            .copied()
            .unwrap_or(0)
            .max(0) as u32;
        1.0 - map.a04r_taken(a04r)
    }

    pub fn lane_armor(&self, map: &MapData, index: usize, now: f64) -> f64 {
        let Some(row) = self.line.get(index) else { return 0.0 };
        let key = crate::spell::lane_key(index, row.sid);
        let level_of = |id: i32| {
            self.spell_ability_levels
                .get(&key)
                .and_then(|levels| levels.get(&id))
                .copied()
                .unwrap_or(0)
                .max(0) as u32
        };
        let p = self.lane_point(index);
        let mut total = row.armor
            + map.ladder_armor(crate::spell::A04M, row.a04m)
            + map.ladder_armor(crate::spell::A04N, level_of(crate::spell::A04N))
            + map.ladder_armor(crate::spell::A04O, level_of(crate::spell::A04O))
            + map.ladder_armor(crate::spell::A04P, level_of(crate::spell::A04P))
            + map.ladder_armor(crate::spell::A11P, level_of(crate::spell::A11P))
            + self.spell_buff_armor(key, now);
        if self.config.profile == "autonomous" {
            // Army + item + dummy `AHad` armor shred (effective 900.0 default radius, `atar`
            // `sapper`/`nonsapper`/`nonancient` target filter, deduplicated by WC3 `abuf` buff id
            // so shared-buff auras never stack; synthetic buff==0 dummies use distinct keys).
            let target_raw = row
                .boss_raw
                .as_deref()
                .unwrap_or_else(|| map.round_unit(self.round).unwrap_or_default());
            let target_classes = map.spell_classes(target_raw);
            let is_sapper = row.is_enraged || target_classes.contains("sapper");
            let is_ancient = target_classes.contains("ancient");
            let mut seen: Vec<(i64, f64)> = Vec::new();
            fn record_min(seen: &mut Vec<(i64, f64)>, buff_key: i64, val: f64) {
                if let Some(slot) = seen.iter_mut().find(|(id, _)| *id == buff_key) {
                    if val < slot.1 {
                        slot.1 = val;
                    }
                } else {
                    seen.push((buff_key, val));
                }
            }
            let aura_allows = |aura: &DataAura| -> bool {
                (!aura.requires_sapper || is_sapper)
                    && (!aura.excludes_sapper || !is_sapper)
                    && (!aura.excludes_ancient || !is_ancient)
            };
            for aura in &self.item_auras {
                if aura_allows(aura) && dist(p, LC) <= aura_effective_radius(aura, 1) {
                    let key_id = if aura.buff != 0 {
                        i64::from(aura.buff)
                    } else {
                        i64::from(crate::spell::type_id("BHad"))
                    };
                    record_min(&mut seen, key_id, aura_level_value(aura, 1));
                }
            }
            for carrier in &self.army.units {
                if self.unit_unavailable_for_lane(carrier) {
                    continue;
                }
                let Some(rows) = map.auras.get(&carrier.raw) else {
                    continue;
                };
                let cpos = self.army_unit_pos(carrier);
                for aura in rows {
                    if !aura_allows(aura) {
                        continue;
                    }
                    let level = self.army_ability_level(carrier, &aura.ability);
                    let radius = aura_effective_radius(aura, level);
                    if dist(p, cpos) <= radius {
                        let key_id = if aura.buff != 0 {
                            i64::from(aura.buff)
                        } else {
                            i64::from(crate::spell::type_id("BHad"))
                        };
                        record_min(&mut seen, key_id, aura_level_value(aura, level));
                    }
                }
            }
            for (&dummy_id, aura) in &self.spell_auras {
                if aura.armor != 0.0 && aura.covers(p.0, p.1, now) {
                    let key_id = if aura.buff != 0 {
                        i64::from(aura.buff)
                    } else {
                        -1 - (dummy_id as i64)
                    };
                    record_min(&mut seen, key_id, aura.armor);
                }
            }
            for (_, val) in seen {
                total += val;
            }
            // Enemy friendly armor auras (`A0RR` +10 on R55/60/65 bosses, `A08T` +5 on God
            // enraged creeps, `A0RT` +10 on Nightmare enraged creeps, 900 radius, non-stacking).
            let mut has_a0rr = false;
            let mut has_a08t = false;
            let mut has_a0rt = false;
            let diff = self.config.difficulty;
            for (j, other) in self.line.iter().enumerate() {
                if !other.has_boss_auras && !other.is_enraged {
                    continue;
                }
                if dist(p, self.lane_point(j)) > 900.0 {
                    continue;
                }
                if other.has_boss_auras {
                    has_a0rr = true;
                }
                if other.is_enraged {
                    if diff == Difficulty::God
                        && self.lane_enraged_aura_active(j, crate::spell::type_id("A08T"))
                    {
                        has_a08t = true;
                    } else if diff == Difficulty::Nightmare
                        && self.lane_enraged_aura_active(j, crate::spell::type_id("A0RT"))
                    {
                        has_a0rt = true;
                    }
                }
            }
            if has_a0rr {
                total += 10.0;
            }
            if has_a08t {
                total += 5.0;
            }
            if has_a0rt {
                total += 10.0;
            }
            // Gorosei Warcury `A13D` global enemy armor (+10 God / +15 Nightmare).
            total += self.gorosei_enemy_armor();
        } else {
            total += self.spell_aura_armor(p.0, p.1, now);
        }
        total
    }

    /// Batched [`Self::lane_armor`] for every live row in `self.line` at `now`, precomputing
    /// active `AHad` and enemy boss/enraged aura carriers once per snapshot instead of re-scanning
    /// the entire army and lane for each of the 40 lane rows inside `spell_world`.
    pub fn lane_armors_all(&self, map: &MapData, now: f64) -> Vec<f64> {
        let len = self.line.len();
        if len == 0 {
            return Vec::new();
        }
        let autonomous = self.config.profile == "autonomous";
        let mut item_ahad: Vec<(f64, i64, f64, bool, bool, bool)> = Vec::new();
        let mut army_ahad: Vec<((f64, f64), f64, i64, f64, bool, bool, bool)> = Vec::new();
        let mut dummy_ahad: Vec<(u64, &crate::spell::AuraSource)> = Vec::new();
        let mut enemy_auras: Vec<((f64, f64), bool, bool, bool)> = Vec::new();
        let default_bhad = i64::from(crate::spell::type_id("BHad"));
        let gorosei = if autonomous {
            for aura in &self.item_auras {
                let key_id = if aura.buff != 0 {
                    i64::from(aura.buff)
                } else {
                    default_bhad
                };
                item_ahad.push((
                    aura_effective_radius(aura, 1),
                    key_id,
                    aura_level_value(aura, 1),
                    aura.requires_sapper,
                    aura.excludes_sapper,
                    aura.excludes_ancient,
                ));
            }
            for carrier in &self.army.units {
                if self.unit_unavailable_for_lane(carrier) {
                    continue;
                }
                let Some(rows) = map.auras.get(&carrier.raw) else {
                    continue;
                };
                let cpos = self.army_unit_pos(carrier);
                for aura in rows {
                    let level = self.army_ability_level(carrier, &aura.ability);
                    let radius = aura_effective_radius(aura, level);
                    let key_id = if aura.buff != 0 {
                        i64::from(aura.buff)
                    } else {
                        default_bhad
                    };
                    army_ahad.push((
                        cpos,
                        radius,
                        key_id,
                        aura_level_value(aura, level),
                        aura.requires_sapper,
                        aura.excludes_sapper,
                        aura.excludes_ancient,
                    ));
                }
            }
            for (&dummy_id, aura) in &self.spell_auras {
                if aura.armor != 0.0 && aura.active(now) {
                    dummy_ahad.push((dummy_id, aura));
                }
            }
            let diff = self.config.difficulty;
            let a08t_id = crate::spell::type_id("A08T");
            let a0rt_id = crate::spell::type_id("A0RT");
            for (j, other) in self.line.iter().enumerate() {
                if !other.has_boss_auras && !other.is_enraged {
                    continue;
                }
                let is_a08t = other.is_enraged
                    && diff == Difficulty::God
                    && self.lane_enraged_aura_active(j, a08t_id);
                let is_a0rt = other.is_enraged
                    && diff == Difficulty::Nightmare
                    && self.lane_enraged_aura_active(j, a0rt_id);
                if other.has_boss_auras || is_a08t || is_a0rt {
                    enemy_auras.push((self.lane_point(j), other.has_boss_auras, is_a08t, is_a0rt));
                }
            }
            self.gorosei_enemy_armor()
        } else {
            0.0
        };

        fn record_min(seen: &mut Vec<(i64, f64)>, buff_key: i64, val: f64) {
            if let Some(slot) = seen.iter_mut().find(|(id, _)| *id == buff_key) {
                if val < slot.1 {
                    slot.1 = val;
                }
            } else {
                seen.push((buff_key, val));
            }
        }

        let round_raw = map.round_unit(self.round).unwrap_or_default();
        let mut seen: Vec<(i64, f64)> =
            Vec::with_capacity(item_ahad.len() + army_ahad.len() + dummy_ahad.len());
        let mut out = Vec::with_capacity(len);
        for (index, row) in self.line.iter().enumerate() {
            let key = crate::spell::lane_key(index, row.sid);
            let levels = self.spell_ability_levels.get(&key);
            let level_of = |id: i32| {
                levels
                    .and_then(|m| m.get(&id))
                    .copied()
                    .unwrap_or(0)
                    .max(0) as u32
            };
            let p = self.lane_point(index);
            let mut total = row.armor
                + map.ladder_armor(crate::spell::A04M, row.a04m)
                + map.ladder_armor(crate::spell::A04N, level_of(crate::spell::A04N))
                + map.ladder_armor(crate::spell::A04O, level_of(crate::spell::A04O))
                + map.ladder_armor(crate::spell::A04P, level_of(crate::spell::A04P))
                + map.ladder_armor(crate::spell::A11P, level_of(crate::spell::A11P))
                + self.spell_buff_armor(key, now);
            if autonomous {
                let target_raw = row.boss_raw.as_deref().unwrap_or(round_raw);
                let target_classes = map.spell_classes(target_raw);
                let is_sapper = row.is_enraged || target_classes.contains("sapper");
                let is_ancient = target_classes.contains("ancient");
                let allows = |req_s: bool, exc_s: bool, exc_a: bool| -> bool {
                    (!req_s || is_sapper) && (!exc_s || !is_sapper) && (!exc_a || !is_ancient)
                };
                seen.clear();
                for &(radius, buff_key, val, req_s, exc_s, exc_a) in &item_ahad {
                    if allows(req_s, exc_s, exc_a) && dist(p, LC) <= radius {
                        record_min(&mut seen, buff_key, val);
                    }
                }
                for &(cpos, radius, buff_key, val, req_s, exc_s, exc_a) in &army_ahad {
                    if allows(req_s, exc_s, exc_a) && dist(p, cpos) <= radius {
                        record_min(&mut seen, buff_key, val);
                    }
                }
                for &(dummy_id, aura) in &dummy_ahad {
                    if aura.covers(p.0, p.1, now) {
                        let key_id = if aura.buff != 0 {
                            i64::from(aura.buff)
                        } else {
                            -1 - (dummy_id as i64)
                        };
                        record_min(&mut seen, key_id, aura.armor);
                    }
                }
                for &(_, val) in &seen {
                    total += val;
                }
                let mut has_a0rr = false;
                let mut has_a08t = false;
                let mut has_a0rt = false;
                for &(epos, boss_aura, a08t, a0rt) in &enemy_auras {
                    if dist(p, epos) > 900.0 {
                        continue;
                    }
                    has_a0rr |= boss_aura;
                    has_a08t |= a08t;
                    has_a0rt |= a0rt;
                }
                if has_a0rr {
                    total += 10.0;
                }
                if has_a08t {
                    total += 5.0;
                }
                if has_a0rt {
                    total += 10.0;
                }
                total += gorosei;
            } else {
                total += self.spell_aura_armor(p.0, p.1, now);
            }
            out.push(total);
        }
        out
    }

    /// Effective armor of the live Story Stage body (`Body::Stage`) at `now`.
    ///
    /// Under `compat`, returns raw `self.story_armor` so golden replays stay bit-identical.
    /// Under `autonomous`, folds `A04M..A04P` and `A11P` ladders, `BuffKind::Armor`, dummy + army
    /// + item `AHad` auras deduplicated by WC3 `abuf`, and Gorosei Warcury armor.
    pub fn stage_armor(&self, map: &MapData, now: f64) -> f64 {
        if self.config.profile != "autonomous" || !(0..14).contains(&self.story_stage) {
            return self.story_armor;
        }
        let index = self.story_stage as usize;
        let key = crate::spell::stage_body_key(index);
        let level_of = |ab: i32| -> u32 {
            self.spell_ability_levels
                .get(&key)
                .and_then(|m| m.get(&ab))
                .copied()
                .unwrap_or(0)
                .max(0) as u32
        };
        let p = crate::story::STORY_OC_CENTER;
        let mut total = self.story_armor
            + map.ladder_armor(crate::spell::A04M, level_of(crate::spell::A04M))
            + map.ladder_armor(crate::spell::A04N, level_of(crate::spell::A04N))
            + map.ladder_armor(crate::spell::A04O, level_of(crate::spell::A04O))
            + map.ladder_armor(crate::spell::A04P, level_of(crate::spell::A04P))
            + map.ladder_armor(crate::spell::A11P, level_of(crate::spell::A11P))
            + self.spell_buff_armor(key, now)
            + self.gorosei_enemy_armor();

        let stage_raw = crate::story::STAGES[index].unit;
        let stage_classes = map.spell_classes(stage_raw);
        let is_sapper = stage_classes.contains("sapper");
        let is_ancient = stage_classes.contains("ancient");
        let aura_allows = |aura: &DataAura| -> bool {
            (!aura.requires_sapper || is_sapper)
                && (!aura.excludes_sapper || !is_sapper)
                && (!aura.excludes_ancient || !is_ancient)
        };
        let default_bhad = i64::from(crate::spell::type_id("BHad"));
        let engaged = if self.unit_story_travel.is_empty() {
            self.story_walk_seconds()
                .is_some_and(|need| self.story_travel + 1e-9 >= need)
        } else {
            self.army.units.iter().any(|u| self.unit_at_oc(u))
        };
        let mut seen: Vec<(i64, f64)> = Vec::new();
        fn record_min(seen: &mut Vec<(i64, f64)>, buff_key: i64, val: f64) {
            if let Some(slot) = seen.iter_mut().find(|(id, _)| *id == buff_key) {
                if val < slot.1 {
                    slot.1 = val;
                }
            } else {
                seen.push((buff_key, val));
            }
        }
        if engaged {
            for aura in &self.item_auras {
                if aura_allows(aura) && aura_effective_radius(aura, 1) > 0.0 {
                    let key_id = if aura.buff != 0 {
                        i64::from(aura.buff)
                    } else {
                        default_bhad
                    };
                    record_min(&mut seen, key_id, aura_level_value(aura, 1));
                }
            }
        }
        for carrier in &self.army.units {
            if carrier.has_ability("A0TJ")
                || self.hidden_air_raid.contains(&carrier.uid)
                || (carrier.uid != 0
                    && (self
                        .hidden_return_until
                        .get(&carrier.uid)
                        .copied()
                        .unwrap_or(0.0)
                        > 1e-9
                        || self
                            .unit_story_return
                            .get(&carrier.uid)
                            .copied()
                            .unwrap_or(0.0)
                            > 1e-9))
            {
                continue;
            }
            let Some(rows) = map.auras.get(&carrier.raw) else {
                continue;
            };
            let carrier_oc = self.unit_at_oc(carrier);
            let cpos = self.army_unit_pos(carrier);
            for aura in rows {
                if !aura_allows(aura) {
                    continue;
                }
                let level = self.army_ability_level(carrier, &aura.ability);
                let radius = aura_effective_radius(aura, level);
                if radius > 0.0 && (carrier_oc || dist(p, cpos) <= radius) {
                    let key_id = if aura.buff != 0 {
                        i64::from(aura.buff)
                    } else {
                        default_bhad
                    };
                    record_min(&mut seen, key_id, aura_level_value(aura, level));
                }
            }
        }
        for (&dummy_id, aura) in &self.spell_auras {
            if aura.armor != 0.0 && aura.covers(p.0, p.1, now) {
                let key_id = if aura.buff != 0 {
                    i64::from(aura.buff)
                } else {
                    -1 - (dummy_id as i64)
                };
                record_min(&mut seen, key_id, aura.armor);
            }
        }
        for (_, val) in seen {
            total += val;
        }
        total
    }

    /// FOUNDATION checkpoint 48: the armour `BlzGetUnitArmor` (common.j :27000) answers for a body -
    /// [`Self::lane_armor`] for a lane row, [`Self::stage_armor`] for the stage body, and `None`
    /// for an army body.
    ///
    /// An army body's defence is a number the port prices **nowhere**: a lane row deals no damage in
    /// the port's model (the lane bodies take every hit and deal none, the residual checkpoints 44-47
    /// record), so no site reads an army body's armour and there is no reading of the map's own rows
    /// for the port to answer from. `None` keeps such a read unmodelled instead of inventing the
    /// number.
    pub fn body_armor(&self, map: &MapData, body: crate::spell::Body, now: f64) -> Option<f64> {
        match body {
            crate::spell::Body::Lane(index) => self.line.get(index).map(|_| self.lane_armor(map, index, now)),
            crate::spell::Body::Stage => Some(self.stage_armor(map, now)),
            crate::spell::Body::Army(_) => None,
        }
    }

    /// The damage-dealt fraction of every script dummy's aura covering `(x, y)` at `now` - an `ACac`
    /// carrier's `Cac1` (FOUNDATION checkpoint 46). Positive on every admitted row (a buff to the
    /// carrier's own side), so a body inside one deals `1 + fraction` of its attack. Distinct
    /// carriers add, the same way the armour deltas above do. Read where the port prices an attack
    /// on the carrier's own side - an army body's own attack and a script dummy's swing; a lane
    /// row's own attack is no number the port computes (the checkpoint-45 residual).
    pub fn spell_aura_damage(&self, x: f64, y: f64, now: f64) -> f64 {
        if self.spell_auras.is_empty() {
            return 0.0;
        }
        self.spell_auras
            .values()
            .filter(|a| a.covers(x, y, now))
            .map(|a| a.damage)
            .sum()
    }

    /// FOUNDATION checkpoint 54: the attack-speed fraction of every **friendly** aura covering
    /// `(x, y)` at `now` - an `AOae` row whose `Oae1` is 0 and whose `Oae2` is positive on an `atar`
    /// naming `friend`/`self` (the map's `A0J8` 0.45 inside 825, `A10J` 0.3 inside 800 and `A0D1`
    /// 0.15 inside 1,250). Read where the port prices a body on the carrier's own side: an army
    /// body's attack cadence (`attack_interval`'s `aura_as`) and the carrier's own swing
    /// (`WorldHost::attack`, from the rows the type carries), and a script dummy's swing step
    /// ([`Self::spell_aura_attack_speed_but`], checkpoint 58). A lane row is not a body these rows
    /// name - their `atar` is `friend`/`self` and a row is an enemy of every carrier - so no enemy
    /// shape is admitted.
    pub fn spell_aura_attack_speed(&self, x: f64, y: f64, now: f64) -> f64 {
        self.spell_aura_attack_speed_but(x, y, now, None)
    }

    /// FOUNDATION checkpoint 58: the same sum **without** the aura carried by the VM unit `except`.
    ///
    /// A script dummy's swing is priced from its own rows
    /// ([`crate::spell::Caps::friendly_attack_aura`]'s carrier term, which counts a friendly `AOae`
    /// row the carrier itself holds). The same row is also registered as an area at the carrier's
    /// own point, so a body standing inside its own area would be counted twice if the two reads
    /// were added; the episode's swing step excludes its own carrier for exactly that reason, and
    /// every other friendly carrier's area lands on it the way the engine applies one aura to every
    /// body its `atar` names.
    pub fn spell_aura_attack_speed_but(&self, x: f64, y: f64, now: f64, except: Option<u64>) -> f64 {
        if self.spell_auras.is_empty() {
            return 0.0;
        }
        self.spell_auras
            .iter()
            .filter(|(unit, a)| Some(**unit) != except && a.covers(x, y, now))
            .map(|(_, a)| a.attack_speed)
            .sum()
    }

    /// Flat HP/s regeneration of every friendly `AUau` aura covering `(x, y)` at `now`
    /// (`Uau2`, `Uau3 == 0`), summing script dummies plus (under `autonomous`) item and army
    /// `AUau` carriers, deduplicated by ability id and respecting `self_only`/`not_self`.
    pub fn spell_aura_life_regen(&self, x: f64, y: f64, now: f64) -> f64 {
        self.spell_aura_life_regen_for(x, y, now, None)
    }

    pub fn spell_aura_life_regen_for(
        &self,
        x: f64,
        y: f64,
        now: f64,
        receiver_uid: Option<u32>,
    ) -> f64 {
        let mut total: f64 = self
            .spell_auras
            .values()
            .filter(|a| a.covers(x, y, now))
            .map(|a| a.life_regen)
            .sum();
        if self.config.profile == "autonomous" {
            let mut seen: Vec<(&str, f64)> = Vec::new();
            fn record_max<'a>(seen: &mut Vec<(&'a str, f64)>, ab: &'a str, val: f64) {
                if val <= 0.0 {
                    return;
                }
                if let Some(slot) = seen.iter_mut().find(|(id, _)| *id == ab) {
                    if val > slot.1 {
                        slot.1 = val;
                    }
                } else {
                    seen.push((ab, val));
                }
            }
            for (ab, aura) in &self.item_regen_auras {
                if aura.life_regen > 0.0 && !aura.self_only && dist((x, y), LC) <= aura.radius {
                    record_max(&mut seen, ab, aura.life_regen);
                }
            }
            let at_oc_query =
                dist((x, y), crate::story::STORY_OC_CENTER) < dist((x, y), LC);
            for carrier in &self.army.units {
                if carrier.has_ability("A0TJ")
                    || self.hidden_air_raid.contains(&carrier.uid)
                    || (carrier.uid != 0
                        && (self
                            .hidden_return_until
                            .get(&carrier.uid)
                            .copied()
                            .unwrap_or(0.0)
                            > 1e-9
                            || self
                                .unit_story_return
                                .get(&carrier.uid)
                                .copied()
                                .unwrap_or(0.0)
                                > 1e-9))
                {
                    continue;
                }
                let carrier_oc = self.unit_at_oc(carrier);
                let Some(rows) = self.map.unit_regen_auras.get(&carrier.raw) else {
                    continue;
                };
                let cpos = self.army_unit_pos(carrier);
                for (ab, aura) in rows {
                    if aura.life_regen <= 0.0 {
                        continue;
                    }
                    let same = carrier.uid != 0 && receiver_uid == Some(carrier.uid);
                    if aura.self_only && !same {
                        continue;
                    }
                    if aura.not_self && same {
                        continue;
                    }
                    if !same && carrier_oc != at_oc_query {
                        continue;
                    }
                    if aura.self_only || carrier_oc || dist((x, y), cpos) <= aura.radius {
                        record_max(&mut seen, ab, aura.life_regen);
                    }
                }
            }
            for (_, val) in seen {
                total += val;
            }
        }
        total
    }

    /// Flat mana/s regeneration of every friendly `AHab` aura covering `(x, y)` at `now` (`Hab1`),
    /// summing script dummies plus (under `autonomous`) item and army `AHab` carriers, deduplicated
    /// by ability id and respecting `self_only`/`not_self` (`A0E3` excludes its carrier).
    pub fn spell_aura_mana_regen(&self, x: f64, y: f64, now: f64) -> f64 {
        self.spell_aura_mana_regen_for(x, y, now, None)
    }

    pub fn spell_aura_mana_regen_for(
        &self,
        x: f64,
        y: f64,
        now: f64,
        receiver_uid: Option<u32>,
    ) -> f64 {
        let mut total: f64 = self
            .spell_auras
            .values()
            .filter(|a| a.covers(x, y, now))
            .map(|a| a.mana_regen)
            .sum();
        if self.config.profile == "autonomous" {
            let mut seen: Vec<(&str, f64)> = Vec::new();
            fn record_max<'a>(seen: &mut Vec<(&'a str, f64)>, ab: &'a str, val: f64) {
                if val <= 0.0 {
                    return;
                }
                if let Some(slot) = seen.iter_mut().find(|(id, _)| *id == ab) {
                    if val > slot.1 {
                        slot.1 = val;
                    }
                } else {
                    seen.push((ab, val));
                }
            }
            for (ab, aura) in &self.item_regen_auras {
                if aura.mana_regen > 0.0 && !aura.self_only && dist((x, y), LC) <= aura.radius {
                    record_max(&mut seen, ab, aura.mana_regen);
                }
            }
            let at_oc_query =
                dist((x, y), crate::story::STORY_OC_CENTER) < dist((x, y), LC);
            for carrier in &self.army.units {
                if carrier.has_ability("A0TJ")
                    || self.hidden_air_raid.contains(&carrier.uid)
                    || (carrier.uid != 0
                        && (self
                            .hidden_return_until
                            .get(&carrier.uid)
                            .copied()
                            .unwrap_or(0.0)
                            > 1e-9
                            || self
                                .unit_story_return
                                .get(&carrier.uid)
                                .copied()
                                .unwrap_or(0.0)
                                > 1e-9))
                {
                    continue;
                }
                let carrier_oc = self.unit_at_oc(carrier);
                let Some(rows) = self.map.unit_regen_auras.get(&carrier.raw) else {
                    continue;
                };
                let cpos = self.army_unit_pos(carrier);
                for (ab, aura) in rows {
                    if aura.mana_regen <= 0.0 {
                        continue;
                    }
                    let same = carrier.uid != 0 && receiver_uid == Some(carrier.uid);
                    if aura.self_only && !same {
                        continue;
                    }
                    if aura.not_self && same {
                        continue;
                    }
                    if !same && carrier_oc != at_oc_query {
                        continue;
                    }
                    if aura.self_only || carrier_oc || dist((x, y), cpos) <= aura.radius {
                        record_max(&mut seen, ab, aura.mana_regen);
                    }
                }
            }
            for (_, val) in seen {
                total += val;
            }
        }
        total
    }

    /// The attack speed bonus of army unit `uid`'s active `Ablo` buffs at `now` (distinct buff
    /// ids add; one id holds one cast).
    pub fn spell_attack_speed(&self, uid: u32, now: f64) -> f64 {
        self.spell_buffs_at(crate::spell::body_key(crate::spell::Body::Army(uid)), now)
            .map(|(_, b)| match b.kind {
                crate::spell::BuffKind::Bloodlust { attack_speed } => f64::from(attack_speed),
                // FOUNDATION checkpoint 55: an `ANsi` row's `Nsi4` - the signed attack-speed
                // fraction beside the movement one (`A0YU` writes both 0/0.2, so this term is 0 on
                // the map's only silence; it is read here so a row that carries one is not dropped).
                crate::spell::BuffKind::Speed { attack_speed, .. } => f64::from(attack_speed),
                _ => 0.0,
            })
            .sum()
    }

    /// Current (mana, max mana) of army unit `uid` at game time `now`. `int` is a hero's current
    /// INT: the engine regenerates `umpr + IntRegenBonus * INT` per second (Warsmash `CUnit`
    /// :1063, `CAbilityHero` :406; FOUNDATION checkpoint 18). Engine-approx residual: an INT change
    /// since the pool's last write is applied to the whole interval.
    ///
    /// FOUNDATION checkpoint 54: a **friendly** mana-regeneration aura covering the body adds its
    /// `Hab1` per second ([`Self::spell_aura_mana_regen`]); the map's carrier is `Hab1` 1.75.
    pub fn spell_mana_now(&self, map: &MapData, uid: u32, raw: &str, x: f64, y: f64, now: f64, int: Option<i64>) -> Option<(f32, f32)> {
        let (_, max, regen) = map.spell_mana(raw)?;
        let regen = regen
            + int.map_or(0.0, |int| int as f64 * map.misc.int_regen_bonus())
            + self.spell_aura_mana_regen_for(x, y, now, Some(uid));
        let (mana, at) = *self.spell_mana.get(&uid)?;
        Some(((mana + regen * (now - at).max(0.0)).min(max) as f32, max as f32))
    }

    /// Story track enabled by the fidelity config (`off` is the oracle/golden path).
    pub fn story_enabled(&self) -> bool {
        self.config.story_track != "off"
    }

    /// `story_stats`: `n*` HP/armor from w3u plus the Player(5) techs `r7F` researches. The solo
    /// techs are `STORY_SOLO_TECHS = {R02K, R02R, R021}` and easy/normal add `R014/R00Y` or
    /// `R01E/R00Z` (`ordr/episode.py:871-872`, :929-934); `r7F` runs the three solo techs at
    /// `:68388-:68410`.
    ///
    /// `index` is a **live stage** ([`Self::story_stage`], `0..=13`). Past the table - the cleared
    /// story, where `story_stage` and the `rv` counter both read `STAGES.len()`, and no body is
    /// standing - the call answers the absent body's numbers (`0.0, 0.0`) instead of indexing off
    /// the end: every caller already treats a non-positive max life as "no bar to measure"
    /// ([`Self::story_threshold_met`], `or-ordr-learn`'s stage fraction).
    pub fn story_stats(&self, index: usize) -> (f64, f64) {
        let Some(stage) = STAGES.get(index) else {
            return (0.0, 0.0);
        };
        let raw = stage.unit;
        let autonomous = self.config.profile == "autonomous";
        let techs = player5_techs_for(self.config.difficulty, autonomous);
        let (hp_mult, armor_add) = self.map.tech_mods_with(raw, &techs, autonomous);
        (
            self.map.real_or(raw, "uhpm", 0.0) * hp_mult,
            self.map.real_or(raw, "udef", 0.0) + armor_add,
        )
    }

    /// Spawn stage `index` at `Oc`: the body exists from this moment (`:34048` and the other
    /// `CreateUnit(Player(5),$6e30...,GetRectCenter(Oc),...)` lines).
    ///
    /// FOUNDATION checkpoint 24: the body's own creator is the map's spawn function
    /// (`STAGES[index].spawn_fn`), which cannot run here - a reset has no game clock and no VM. So the
    /// marker is left and the next combat tick runs the script ([`RoundCombat::spell_stage_spawn`]).
    pub(crate) fn story_spawn(&mut self, index: usize) {
        let (hp, armor) = self.story_stats(index);
        self.story_stage = index as i64;
        self.story_hp = hp;
        self.story_credit = 0.0;
        self.story_armor = armor;
        self.story_pending = -1;
        self.spell_stage_script = Some(index);
        self.spell_stage_subscribed = false;
    }

    /// FOUNDATION checkpoint 49: drop the army bodies a dispatch killed. `KillUnit` of an army body
    /// (`Caps::army_kill`) is a real death in the engine - common.j :16810, and the map's own `rTt`
    /// kills the attacker that fired it - and the port's army carries no life of its own, so the
    /// death is the unit leaving the army. The uid is recorded where the kill lands and removed here,
    /// before the next tick's attacks: the attack loop holds `army.units` positions for the whole
    /// tick, so it cannot be shortened under itself.
    pub fn reap_army_dead(&mut self) {
        if self.army_dead.is_empty() {
            return;
        }
        let dead = std::mem::take(&mut self.army_dead);
        self.army.units.retain(|unit| !dead.contains(&unit.uid));
        // Checkpoint 57: a dead body's standing cast order and kit clocks go with it, so a later body
        // that happens to reuse the id is not handed an order it never received.
        self.army_cast_orders.retain(|uid, _| !dead.contains(uid));
        self.army_kit_next.retain(|(uid, _), _| !dead.contains(uid));
        self.hidden_return_until.retain(|uid, _| !dead.contains(uid));
        self.unit_move_orders.retain(|uid, _| !dead.contains(uid));
        self.unit_story_travel.retain(|uid, _| !dead.contains(uid));
        self.unit_story_return.retain(|uid, _| !dead.contains(uid));
    }

    /// Slowest positive `umvs` in the army (`env._speed` per unit): the order walk moves the army
    /// at the pace of its slowest mobile unit, the same rule [`EpisodeState::story_walk_seconds`]
    /// uses. `None` when the army is empty or every unit is immobile.
    pub fn army_speed(&self) -> Option<f64> {
        self.army
            .units
            .iter()
            .map(|unit| self.map.real_or(&unit.raw, "umvs", 0.0))
            .filter(|speed| *speed > 0.0)
            .reduce(f64::min)
    }

    /// Issue an army-wide `attack`/`patrol`/`smart` order. Only the movement component is
    /// modelled: the army walks from its current station to the requested point along the map's own
    /// walk grid (`war3map.wpm`, [`crate::pathing::PathGrid::walk_route`]), at the slowest mobile
    /// `umvs`. No combat, no patrol return leg and no smart contextual resolution is claimed.
    ///
    /// The walk is the grid's corner-safe route, not the straight chord: the engine routes a ground
    /// unit over the walk-ok cells (the format page's own words: only `war3map.wpm` is used for
    /// pathing), while the chord crosses cells the map marks `no walk`. On this map the difference is
    /// real - `Dc` to the start location is 1,652.0 units straight over 16 deep-water cells and
    /// 1,873.5 walked (+13.4%),
    /// `lc` to `Sc` 2,336.0 against 2,491.8 (`pathing::the_routed_walk_is_the_grid_corridor`).
    /// The route stays `None` when the destination is off the grid or in another walk-ok component;
    /// the order then keeps the straight leg, which is the behaviour the port had before the grid
    /// and the only honest fallback while the engine's own repath for an unreachable order is
    /// uncited. The order's polyline is always `[station, ...corners, destination]`, so
    /// [`EpisodeState::advance_army_order`] and `unit::advance_positions` keep their contract that
    /// `points[0]` is the walker's current position.
    ///
    /// The per-unit `move:<uid>`/`stop:<uid>` tokens are oracle-only and stay refused here. The
    /// map has no player army-order record to transcribe: its only order-id reads are
    /// `:6050` `if GetIssuedOrderId()==OrderId("stop") then` and `:6053
    /// if GetIssuedOrderId()==OrderId("smart") then` inside the cast-effect body `AZt` (`:6036`),
    /// plus three order captures (`:10812` `set yR[SqF]=GetIssuedOrderId()`, `:23586`
    /// `set yR[vqF]=GetIssuedOrderId()`, `:58247` `set yR[jqF]=GetIssuedOrderId()`) that feed the
    /// cast clock. The one order-driven re-target helper, `fPt` (`:5224`), compares
    /// its `BPt` argument with `OrderId("attack")`/`OrderId("smart")` (`:5233`) and is called only
    /// from cast handlers with a stored cast slot, never from lane combat. The map also issues
    /// `patrol` nowhere. One station anchor therefore cannot express a per-unit order: the port
    /// keeps no per-unit traced position, and inventing one stationary point per unit would not be
    /// a map rule either.
    pub fn issue_army_order(&mut self, kind: OrderKind, destination: (f64, f64)) {
        if self.army_speed().is_none() {
            return;
        }
        // FOUNDATION checkpoint 26: a new order replaces whatever the script last wrote to a body
        // (`fPt`'s `holdposition`), the way the engine replaces a unit's current order.
        let keys: Vec<u64> = self.army.units.iter().map(|u| crate::spell::body_key(crate::spell::Body::Army(u.uid))).collect();
        for key in keys {
            self.spell_body_orders.remove(&key);
            self.spell_body_order_goals.remove(&key);
        }
        let points = self
            .map
            .pathing()
            .and_then(|grid| grid.walk_route(self.army_xy, destination))
            .map(|route| route.points)
            .unwrap_or_else(|| vec![self.army_xy, destination]);
        self.army_order = Some(ArmyOrder {
            kind,
            destination,
            points,
        });
    }

    /// Advance the live order by one combat tick at the slowest mobile `umvs`. On arrival the
    /// order ends and the army holds the destination as its new station (the engine's own
    /// behaviour on order completion is not cited, so no `stop` order is claimed).
    pub fn advance_army_order(&mut self, dt: f64) {
        if let Some(order) = self.army_order.clone() {
            if let Some(speed) = self.army_speed() {
                let (_xy, _rest, _visited) = advance_along(self.army_xy, &order.points, speed * dt);
                self.army_xy = _xy;
                // Each unit walks the same polyline from its OWN position (`unit::advance_positions`), so
                // the anchor above and the per-unit stations advance on one rule and cannot drift.
                let rest =
                    crate::unit::advance_positions(&mut self.army.units, &order.points, speed, dt);
                if rest.len() <= 1 {
                    self.army_xy = order.destination;
                    self.army_order = None;
                } else {
                    self.army_order = Some(ArmyOrder {
                        points: rest,
                        ..order
                    });
                }
            } else {
                self.army_order = None;
            }
        }
        if !self.unit_move_orders.is_empty() {
            let orders = std::mem::take(&mut self.unit_move_orders);
            let min_spd = self.map.misc.min_unit_speed();
            let max_spd = self.map.misc.max_unit_speed();
            for (uid, points) in orders {
                let Some(unit) = self.army.units.iter_mut().find(|u| u.uid == uid) else {
                    continue;
                };
                if unit.has_ability("A0TJ") {
                    continue;
                }
                let raw_spd = self.map.umvs_or(&unit.raw, 0.0);
                if raw_spd <= 0.0 {
                    continue;
                }
                let speed = raw_spd.clamp(min_spd, max_spd);
                let (next_xy, rest, _) = advance_along(unit.position, &points, speed * dt);
                if rest.len() <= 1 {
                    unit.position = *points.last().unwrap_or(&next_xy);
                } else {
                    unit.position = next_xy;
                    self.unit_move_orders.insert(uid, rest);
                }
                self.army_live_pos.insert(uid, unit.position);
            }
        }
    }

    /// `story_walk_seconds(army)` (`ordr/episode.py:1954-1960`): the slowest positive `umvs` in the
    /// army decides the walk, and an army with no mobile unit never engages (`None`).
    ///
    /// Read fresh each round, like `self.story_need` (`ordr/episode.py:2095`), so a slow unit bought
    /// after the round starts is not retro-charged.
    pub fn story_walk_seconds(&self) -> Option<f64> {
        let min_speed = if self.config.profile == "autonomous" {
            // Exclude non-combat bundle boxes (`h0BR`, `umvs=300`), warehoused commons (`A0TJ`),
            // hidden raiders, unarmed helpers, and immobile/totem/stand bodies (`umvs <= 50`)
            // when mobile combatants exist, falling back to `0 < umvs <= 50` among eligible units.
            let eligible = |unit: &&Attacker| {
                !unit.has_ability("A0TJ")
                    && !self.hidden_air_raid.contains(&unit.uid)
                    && unit.raw != crate::entity::H0BR_RAW
                    && self.map.unit_is_armed(&unit.raw)
            };
            self.army
                .units
                .iter()
                .filter(eligible)
                .map(|unit| self.map.umvs_or(&unit.raw, 0.0))
                .filter(|speed| *speed > 50.0)
                .reduce(f64::min)
                .or_else(|| {
                    self.army
                        .units
                        .iter()
                        .filter(eligible)
                        .map(|unit| self.map.umvs_or(&unit.raw, 0.0))
                        .filter(|speed| *speed > 0.0)
                        .reduce(f64::min)
                })?
        } else {
            self.army
                .units
                .iter()
                .map(|unit| self.map.umvs_or(&unit.raw, 0.0))
                .filter(|speed| *speed > 0.0)
                .reduce(f64::min)?
        };
        // `story_walk_distance` is precomputed once in `MapData::load` (`2,922.3465` over
        // `war3map.wpm`, or the `2,766.5160` chord fallback when no grid is loaded).
        (min_speed > 0.0).then(|| self.map.story_walk_distance / min_speed)
    }

    /// `r7F` at game start (`:5197`, handler `Z7F` :34047-:34062): spawn `n000` and pay the first
    /// `set rv=rv+1` (`:34059`). Only runs when the story track is enabled.
    pub fn story_start(&mut self) {
        if !self.story_enabled() {
            return;
        }
        self.story_rv = 1;
        self.story_spawn(0);
    }

    /// FOUNDATION checkpoint 51: start (or refresh) an army body's own ability **channel** on `key` -
    /// the row's per-second damage for the row's duration, one tick per [`ArmyAbilityHit::interval`],
    /// as the map's own ability damage (`Aliq`'s fire, `Aspo`'s slow poison; both armour-bypassing).
    /// The channel is the same [`SpellDot`] a scripted cast's DoT starts, so the lane row, the stage
    /// and the death/shift bookkeeping are all the ones
    /// [`crate::episode::RoundCombat::run_spell_dots`] already handles.
    ///
    /// A second application **refreshes** the channel instead of stacking: each base names one buff
    /// for the body it lands on (`war3map.w3a` `abuf`, `B00E` for liquid fire and `B02K,B02J` for slow
    /// poison), and the engine keeps one copy of a buff per body. So a hit while the channel runs
    /// replaces the one already on that body for the same damage type - the two bases' channels are
    /// kept apart by their damage type, which is what the buff ids separate them by too.
    pub fn army_ability_channel(
        &mut self,
        key: u64,
        target: crate::spell::Body,
        hit: &ArmyAbilityHit,
        now: f64,
    ) {
        self.spell_dots
            .retain(|dot| !(dot.key == key && dot.damage == hit.damage));
        self.spell_dots.push(SpellDot {
            target,
            key,
            next: now + hit.interval,
            until: now + hit.duration,
            interval: hit.interval,
            amount: hit.amount as f32,
            attack: crate::spell::ATTACK_TYPE_SPELLS,
            damage: hit.damage,
        });
    }

    /// Apply one hit to the live story body. The body receives `A04Q`'s damage-taken multiplier at
    /// the live `Rv` (`SetUnitAbilityLevel(x,$41303451,Rv)` at every spawn); `rv_level` is 21 on
    /// Lp 1-5 (`:5001`, `:5061`, `:5094`) and 16 on nightmare (`:5129`).
    pub fn damage_story_at(&mut self, amount: f64, attack: IncomingAttack, now: f64) -> bool {
        if !self.story_enabled() || self.lost || self.story_stage >= 14 || self.story_pending >= 0 {
            return false;
        }
        let rv = self.effective_rv();
        // The map credits the raw `GetEventDamage` (`b7F` :36286-36301); overkill is clamped at
        // payout, so the running total is kept uncapped here like `episode.story_damage`.
        self.story_credit += amount;
        self.story_hp -= crate::story::stage_damage(amount, rv, attack);
        if self.story_hp > 0.0 {
            return false;
        }
        self.story_hp = 0.0;
        let killed = self.story_stage;
        // The stage body's death handler pays its full reward (`story_rewards.STAGES[k]`; e.g.
        // `L7F` :71398-71409 for n000). `pay_story_reward`
        // gates on `pays_stage_table`, so an off/legacy track pays nothing.
        self.pay_story_reward(killed as usize);
        if self.config.profile == "autonomous" && self.config.hidden_track == "cited-air" {
            // `pqt` :64871 (Stage 1 `n002`, `Dk < 9`) & `ilt` :55296 (Stage 10 `n00C`, `Dk < 30`)
            // are Story-kill shared missions, never separate air raids.
            if killed == 1 && self.round < 9 && !self.hidden_done.contains("alabasta") {
                self.hidden_done.insert("alabasta".to_owned());
                self.hidden_hp.insert("alabasta".to_owned(), 0.0);
                self.pending_wisps += 1;
                self.hero_aa_step();
                crate::env::record_shared_mission(self);
            } else if killed == 10 && self.round < 30 && !self.hidden_done.contains("dressrosa") {
                self.hidden_done.insert("dressrosa".to_owned());
                self.hidden_hp.insert("dressrosa".to_owned(), 0.0);
                self.lumber += 2;
                self.dig_stack = (self.dig_stack + 1).min(10);
                self.hero_aa_step();
                crate::env::record_shared_mission(self);
            }
        }
        // `T5F` `:70465` grants `R01N` on killing Stage 4 (`n005` 스릴러바크), unlocking `h069` &
        // `H0B0` (`buy_rare`); `Z4F` `:28325` grants `R01S` on Stage 11 (`n00D`), unlocking `H0AS`.
        if crate::story::STAGES[killed as usize].unit == "n005" {
            self.mission_techs.insert("R01N".to_owned());
        }
        if killed == 11 {
            self.mission_techs.insert("R01S".to_owned());
            if self.config.profile == "autonomous"
                && crate::story::pays_stage_table(&self.config.story_track)
            {
                self.traits += 1;
            }
        }
        // `ctx.story_travel = 0.0` at every completion (`ordr/episode.py:2362`, `:2449`): the next
        // stage body is a fresh walk from the lane waypoint.
        self.story_travel = 0.0;
        self.unit_story_travel.clear();
        match killed {
            0..=11 => {
                // The next spawn body pays its own `set rv=rv+1` (STAGES[k+1].rv_line).
                self.story_rv += 1;
                self.story_spawn(killed as usize + 1);
            }
            12 => {
                // `U2F` calls `W2F` (:29452), whose `ForGroup(cO[gv[F2F]],LCt)` (:29420, `LCt` =
                // `m2F` :59124) gives every group hero 300 XP (FOUNDATION checkpoint 11).
                if self.config.profile == "autonomous" {
                    self.hero_xp_group(300.0);
                }
                // `U2F` :29447-:29476: n00B completion pays `rv+1` (:29454); Lp>=5 then starts the
                // 120 s Egghead appearance timer (:29469-:29474); Lp 3/4 have no Egghead.
                self.story_rv += 1;
                if matches!(
                    self.config.difficulty,
                    Difficulty::God | Difficulty::Nightmare
                ) {
                    self.story_stage = 13;
                    self.story_pending = 13;
                    self.story_egghead_at = Some(now + 120.0);
                } else {
                    self.story_stage = 14;
                }
            }
            13 => {
                // `a2F`'s `ForGroup(cO[gv[K2F]],XCt)` (:65197, `XCt` = `N7F` :21016): 300 XP to
                // every group hero (FOUNDATION checkpoint 11).
                if self.config.profile == "autonomous" {
                    self.hero_xp_group(300.0);
                }
                // `q2F` :65214-:65220 -> `a2F` :65124-:65136 pauses/destroys the 240 s timer.
                self.story_stage = 14;
                self.story_egghead_at = None;
                self.story_egghead_deadline = None;
            }
            _ => unreachable!("story_stage checked above"),
        }
        true
    }

    /// Egghead timers: `O2F` spawns `n009` after 120 s (`:22351-:22359`) and starts the 240 s
    /// kill deadline (`:38671-:38676`); `x7F` (:76598-:76609) eliminates all players on timeout.
    pub fn story_tick(&mut self, now: f64) {
        if !self.story_enabled() || self.lost {
            return;
        }
        if self.story_pending == 13 {
            if let Some(at) = self.story_egghead_at {
                if now + 1e-9 >= at {
                    self.story_spawn(13);
                    self.story_egghead_at = None;
                    self.story_egghead_deadline = Some(now + 240.0);
                }
            }
        }
        if let Some(deadline) = self.story_egghead_deadline {
            if now + 1e-9 >= deadline {
                self.lost = true;
                self.status = EpisodeStatus::Lost;
            }
        }
    }

    /// `Rqt` `:22047-:22094`: consumes one e0HP, creates `tO[Mto(0,12)]` and draws the `hQ` body.
    ///
    /// `qdt` is the ability holder's player id (`:22048
    /// local integer qdt=GetPlayerId(GetOwningPlayer(GetTriggerUnit()))`); the env models one
    /// player, so this opens lane 0.
    pub fn open_evolution(&mut self) {
        if self.evolution_wisps <= 0 {
            return;
        }
        self.evolution_wisps -= 1;
        // `:22069 call CreateUnit(Player(qdt),tO[Mto(0,12)],GetRectCenterX(Oj[qdt]),GetRectCenterY(Oj[qdt]),bj_UNIT_FACING)`: the
        // shared map OI, not the engine RNG.
        let index = if self.config.profile == "autonomous" {
            self.shared.mto(0, 12)
        } else {
            self.rng.randint(0, 12) as i32
        };
        let raw = EVOLUTION_TABLE[index as usize];
        let unit = self.make_unit(raw);
        self.army.add(unit).expect("evolution unit");
        // `:22070 set UQ[qdt]=PlaceRandomUnit(hQ,Player(PLAYER_NEUTRAL_PASSIVE),tqt,oqt,bj_UNIT_FACING)`:
        // one engine draw over the 32-member pool in add order (`:83572-:83603`, every weight 1.).
        let body = self.rng.choice(&self.map.pool("hQ"));
        // `:22077 set JQ[qdt]=0` only: the open body never writes `CQ`, and the script's only two
        // `CQ` writes (`:30470`, `:49386`) both set it true, so a re-opened lane stays blocked.
        let activated = self.evolution[0].activated;
        self.evolution[0] = EvolutionLane {
            exp: 0,
            body: Some(body),
            activated,
            timer: None,
        };
    }

    /// `Ult` `:30458-:30492`, the player-elimination teardown: kill `UQ`, set `CQ`, reset `JQ`.
    ///
    /// The map destroys no pending timer here, so `timer` is left untouched (contract section 6).
    pub fn evolution_eliminate(&mut self, lane: usize) {
        let Some(state) = self.evolution.get_mut(lane) else {
            return;
        };
        state.body = None;
        state.activated = true;
        state.exp = 0;
    }

    /// `IUt` `:4645-:4650`: the 이세계 뽑기 ticket grant, and the 카지노 bonus inside it.
    ///
    /// ```text
    /// function IUt takes integer FUt,integer QUt returns nothing
    /// if pv[FUt]==1 then
    /// set QUt=QUt+1
    /// endif
    /// set Hx[FUt]=Hx[FUt]+QUt
    /// call AddUnitToStock(Vs[FUt],$48304157,Hx[FUt],16)
    /// endfunction
    /// ```
    ///
    /// `pv==1` is the 카지노 navigation (`PPo` :5580 `set pv[hPo]=1`), so every `IUt` grants one
    /// more ticket while that 항법 is active; that is the `IUt` half of the `navi:PPo:1` family.
    /// The eight call sites are the six story-stage bodies (`I4F` :4830, `gtQ` :15287, `Z4F`
    /// :28326, `W2F` :29421, `EoQ` :38338, `r8F` :71501) plus the two hidden-target rewards
    /// (`C5o` :7718 해왕류, `fwt` :52191); `episode::pay_story_reward` and
    /// `env::hidden_death_bodies` are the two port paths that run them.
    ///
    /// `Hx` is the shop's `currentStock` and the native's third argument is taken as given, so the
    /// counter is not saturated here: the `16` is `stockMax` (`war3map.w3u H0AW usma=16`, the
    /// ceiling the shop replenishes *to*), and `usrg=3600` (an hour of game time) is out of reach
    /// of a run by the same arithmetic the `h0AX` row records (41 rounds x 30 s).
    pub fn grant_h0aw_tickets(&mut self, amount: i64) -> i64 {
        let granted = if self.pv == 1 { amount + 1 } else { amount };
        self.h0aw_tickets += granted;
        granted
    }

    /// `UPo` SPo==1 (`:5688-:5693`) and `mco` (`:62207-:62222`): `Av=1` then the `pPo` retro grant
    /// (`:5679-:5685`), one e0IX per counted 조합 in the nine `xWo` counters. The round-end `o0o`
    /// hook calls this for a player who never picked a 항법 (`:62234-:62242`).
    pub fn mco_default(&mut self) {
        self.navigation = Some("일석이조".to_owned());
        let retro: i64 = self.fusion_counters.values().sum();
        if retro <= 0 {
            return;
        }
        if self.config.wisp_track == "held" {
            self.held_wisps += retro;
        } else {
            self.pending_wisps += retro;
        }
    }

    /// Remaining death credits (`wp[p]`). Named for the map's counter, not for deaths suffered.
    pub fn deaths_remaining(&self) -> i64 {
        self.deaths
    }

    /// Deaths actually suffered this episode: credits spent, not credits remaining.
    pub fn deaths_suffered(&self) -> i64 {
        self.deaths_lost
    }

    /// `env._ensure_ids`: assign ids to every uid-0 unit in army order.
    ///
    /// Python defers this to `mask()` / `observe()` / `_fuse_recipe`; [`Army::add`] is a plain
    /// append so a unit created and removed between two masks never consumes an id.
    pub fn ensure_ids(&mut self) {
        self.army.assign_ids().expect("unit ids");
    }

    /// `env.terminated`.
    pub fn terminated(&self) -> bool {
        self.lost || self.round >= self.end_round()
    }

    /// `episode.END_ROUND[difficulty]`.
    pub fn end_round(&self) -> u32 {
        match self.config.difficulty {
            Difficulty::Easy => 41,
            Difficulty::Normal => 51,
            _ => 66,
        }
    }

    pub fn step(&mut self, action: &Action) -> StepOutcome {
        crate::env::apply_action(self, action)
    }

    pub fn round_spawns(&self) -> Vec<LaneSpawn> {
        self.map
            .round_spawns(self.round, self.config.difficulty)
            .unwrap_or_default()
    }

    pub fn result(&self) -> EpisodeResult {
        let win = !self.lost && self.round >= self.end_round();
        let status = if self.lost {
            EpisodeStatus::Lost
        } else if win {
            EpisodeStatus::Cleared
        } else {
            EpisodeStatus::Running
        };
        EpisodeResult {
            seed: self.config.seed,
            difficulty: self.config.difficulty,
            rounds_cleared: self.round,
            status,
            reward: if self.lost {
                -1.0
            } else if win {
                1.0
            } else {
                0.0
            },
            win,
            final_count: self.line.len() as i64,
            deaths_left: self.deaths,
            ucz_map: win && self.qp == 0,
            ucz_strict: win && self.line.is_empty(),
            max_count: self.max_count,
            gold: i64::from(self.gold),
            wood: i64::from(self.lumber),
            fusions: self.fusions,
            procs: self.procs,
            researched: self.researched,
            high_made: 0,
            boss_timeout: self.boss_timeout,
            boss_damage_split: self.boss_damage_split,
            units: self
                .army
                .units
                .iter()
                .map(|unit| unit.raw.clone())
                .collect(),
        }
    }
}
