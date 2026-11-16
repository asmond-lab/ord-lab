//! Dispatch: the registered on-attack triggers, and the `Dispatch` surface the episode
//! calls.

use super::*;

/// Result of one dispatch (an attack event, or the timers due in one combat tick).
#[derive(Debug, Default)]
pub struct Dispatch {
    pub effects: Vec<Effect>,
    pub dropped_army_hits: u32,
    /// A runtime fault (not an unmodelled native): the dispatch was rolled back.
    pub error: Option<String>,
    /// The unmodelled native the executed path reached; the dispatch was rolled back and left no
    /// trace in the VM (FOUNDATION checkpoint 16).
    pub unsupported: Option<String>,
    /// Timer and delayed-damage callbacks that ran and were kept.
    pub fired: u32,
    /// Callbacks rolled back, by native.
    pub rolled_back: Vec<String>,
}

impl SpellLayer {
    /// `UNIT_TYPE_*` enum values the bridge answers, read from common.j's globals.
    pub fn unit_types(&self) -> BTreeMap<i32, &'static str> {
        let mut out = BTreeMap::new();
        for (name, class) in [
            ("UNIT_TYPE_DEAD", "dead"),
            ("UNIT_TYPE_HERO", "hero"),
            ("UNIT_TYPE_ANCIENT", "ancient"),
            ("UNIT_TYPE_MECHANICAL", "mechanical"),
            ("UNIT_TYPE_STRUCTURE", "structure"),
            ("UNIT_TYPE_UNDEAD", "undead"),
            ("UNIT_TYPE_SUMMONED", "summoned"),
            ("UNIT_TYPE_GIANT", "giant"),
            ("UNIT_TYPE_TAUREN", "tauren"),
            // FOUNDATION checkpoint 38: `UNIT_TYPE_SAPPER` (common.j :4687
            // `ConvertUnitType(17)`). The map writes the word on 56 of its 1,408 types
            // (`war3map.w3u` `utyp`: mechanical 869, giant 341, sapper 56, ancient 31, undead 9 - the
            // five words the map uses, four of which the list above already answers), and
            // `mJF`'s machine (`:60532`) tests it before its mana-200 branch. The class set the world
            // presents is the type's own `utyp` words ([`crate::episode::MapData::spell_classes`]), so
            // the answer is that word.
            ("UNIT_TYPE_SAPPER", "sapper"),
        ] {
            if let Some(v) = self.init.global(&self.prog, name) {
                out.insert(v.int(), class);
            }
        }
        out
    }

    /// Present the world units to the VM (interned by key, refreshed each call).
    pub(crate) fn present(vm: &mut VmState, units: &[WorldUnit]) -> BTreeMap<u64, Value> {
        let mut handles = BTreeMap::new();
        for u in units {
            let view = VmUnit {
                host_key: None,
                type_id: u.type_id,
                owner: u.owner,
                x: u.x,
                y: u.y,
                facing: u.facing,
                abilities: u.abilities.clone(),
                // FOUNDATION checkpoint 22: the body's user-data slot as the episode holds it; a
                // write during the dispatch comes back as `Effect::UserData`.
                user_data: u.user_data,
                removed: false,
                timed_life: None,
                // FOUNDATION checkpoint 26: the order the episode can claim for this body
                // (`WorldUnit::order`); `None` keeps a read unmodelled.
                order: u.order.unwrap_or(0),
                // A body's fly height is the episode's, not the VM's (checkpoint 23 refuses a
                // `GetUnitFlyHeight` read of one).
                fly_height: 0.0,
                dead: false,
                // A presented body is not a dummy the dispatch created: it is what stands in the
                // world, and the aura scan looks for the carriers a handler makes (checkpoint 31).
                born: f64::NEG_INFINITY,
            };
            let h = vm.host_unit(u.key, view);
            handles.insert(u.key, h);
        }
        handles
    }

    /// The VM handle of the world body `key`, presenting the units first (the same interned handles
    /// [`Self::on_attack`] uses). FOUNDATION checkpoint 22.
    pub fn body_handle(vm: &mut VmState, units: &[WorldUnit], key: u64) -> Option<u32> {
        Self::present(vm, units).get(&key).and_then(Value::handle)
    }

    /// Fire `EVENT_PLAYER_UNIT_ATTACKED` for `attacker` hitting `target` (a lane row or the
    /// stage), with `units[0]` the attacker. `oi` is the shared `OI` before and after. The whole
    /// dispatch is journaled: a path that reaches an unmodelled native is rolled back.
    #[allow(clippy::too_many_arguments)]
    pub fn on_attack(
        &self,
        vm: &mut VmState,
        units: &[WorldUnit],
        target: Body,
        max_level: &BTreeMap<i32, i32>,
        oi: &mut i32,
        now: f64,
        rng: &mut dyn FnMut() -> f64,
    ) -> Dispatch {
        self.on_attack_with(self.caps, vm, units, target, max_level, oi, now, rng)
    }

    /// [`Self::on_attack`] under an explicit [`Caps`]. The episode uses [`Self::on_attack`]
    /// (`LAYER_CAPS`); the checkpoint-22 tests pass [`Caps::CP22`] so the extension can be measured
    /// without moving the pinned sample.
    #[allow(clippy::too_many_arguments)]
    pub fn on_attack_with(
        &self,
        caps: Caps,
        vm: &mut VmState,
        units: &[WorldUnit],
        target: Body,
        max_level: &BTreeMap<i32, i32>,
        oi: &mut i32,
        now: f64,
        rng: &mut dyn FnMut() -> f64,
    ) -> Dispatch {
        let unit_types = self.unit_types();
        vm.now = vm.now.max(now);
        vm.begin();
        let handles = Self::present(vm, units);
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types: &unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: None, order_names: &self.order_names, berserks: &self.berserks, auras: &self.auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades };
        let attacker = units.first().map(|u| handles[&u.key].clone());
        let target_unit = units.iter().find(|u| u.body == target);
        let target_handle = target_unit.and_then(|u| handles.get(&u.key)).cloned();
        let owner = target_unit.map(|u| u.owner).unwrap_or(-1);
        vm.set_global(&self.prog, "OI", Value::Int(*oi));
        let ctx = EventCtx {
            attacker: attacker.and_then(|v| v.handle()),
            trigger_unit: target_handle.and_then(|v| v.handle()),
            ..Default::default()
        };
        vm.ops = 0;
        let triggers: &[u32] = match owner {
            5 => &self.attack_triggers[0],
            6 => &self.attack_triggers[1],
            _ => &[],
        };
        let r = Exec { prog: &self.prog }.fire_triggers(&mut host, vm, triggers, self.attacked, owner, ctx);
        // FOUNDATION checkpoint 31: a dummy the handler left carrying an aura becomes an area.
        let r = match r {
            Ok(_) => host.collect_auras(vm),
            Err(e) => Err(e),
        };
        let mut out = Dispatch::default();
        match r {
            Ok(_) => {
                *oi = vm.global(&self.prog, "OI").map(|v| v.int()).unwrap_or(*oi);
                vm.commit();
                out.effects = host.effects;
                out.dropped_army_hits = host.dropped_army_hits;
            }
            Err(VmError::Unsupported(n)) => {
                vm.rollback();
                out.unsupported = Some(n);
            }
            Err(e) => {
                vm.rollback();
                out.error = Some(e.to_string());
            }
        }
        out
    }

    /// FOUNDATION checkpoint 24: run the map's own stage-spawn function for the body the episode has
    /// just brought up (`STAGES[index].spawn_fn`: `Z7F` :34047 for `n000`, `A1F` :4166 for `n002`,
    /// ...). The function is the script's, so it is what creates the body
    /// (`CreateUnit(Player(5),…)` adopts the presented stage - `Caps::stage_script`), writes its two
    /// abilities (`A904`, `A04Q`), starts its 1 s `KMo` timer, and registers
    /// `EVENT_UNIT_DAMAGED` on it (`:34055`): that registration is the subscription
    /// [`Self::on_unit_event`] then fires whenever the episode lands damage on that body.
    ///
    /// Journaled like every other entry point: a path that reaches an unmodelled native leaves the
    /// VM exactly as it was, so the body keeps the presentation `spell_world` gives it and has no
    /// script subscription. That is a rollback the episode records, never a silent half-spawn.
    #[allow(clippy::too_many_arguments)]
    pub fn run_stage_spawn(
        &self,
        caps: Caps,
        vm: &mut VmState,
        units: &[WorldUnit],
        max_level: &BTreeMap<i32, i32>,
        index: usize,
        oi: &mut i32,
        now: f64,
        rng: &mut dyn FnMut() -> f64,
    ) -> Dispatch {
        let unit_types = self.unit_types();
        vm.now = vm.now.max(now);
        let mut out = Dispatch::default();
        let Some(spawn) = crate::story::STAGES.get(index).and_then(|s| self.prog.func(s.spawn_fn)) else {
            out.error = Some(format!("no spawn function for stage {index}"));
            return out;
        };
        vm.begin();
        Self::present(vm, units);
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types: &unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: Some(index), order_names: &self.order_names, berserks: &self.berserks, auras: &self.auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades };
        vm.set_global(&self.prog, "OI", Value::Int(*oi));
        vm.ops = 0;
        let r = Exec { prog: &self.prog }.call(&mut host, vm, spawn, Vec::new());
        let r = match r {
            Ok(_) => host.collect_auras(vm),
            Err(e) => Err(e),
        };
        match r {
            Ok(_) => {
                *oi = vm.global(&self.prog, "OI").map(|v| v.int()).unwrap_or(*oi);
                vm.commit();
                out.effects = host.effects;
                out.dropped_army_hits = host.dropped_army_hits;
                out.fired = 1;
            }
            Err(VmError::Unsupported(native)) => {
                vm.rollback();
                out.unsupported = Some(native);
            }
            Err(e) => {
                vm.rollback();
                out.error = Some(e.to_string());
            }
        }
        out
    }

    /// Fire one unit event for the VM unit `unit` (`EVENT_UNIT_DAMAGED`,
    /// `EVENT_UNIT_ISSUED_ORDER`, ...) exactly as the engine's trigger dispatch does: every trigger
    /// registered on that unit for that event (`TriggerRegisterUnitEvent`, common.j :15715)
    /// evaluates its conditions, then runs its actions, with `ctx` carrying the event data
    /// (`GetEventDamage`, `GetEventDamageSource`, `GetIssuedOrderId`, ...). Journaled like
    /// [`Self::on_attack`]: a path that reaches an unmodelled native is rolled back whole.
    ///
    /// FOUNDATION checkpoint 22 added this and did not call it from the episode; checkpoint 24 does,
    /// for the stage. No path of the map registered a unit event on a body the port simulated until
    /// the script's own spawn functions ran: the stage and creep bodies get theirs from `Z7F`
    /// :34047-:34062, `A1F` :4166-:4175 and the `nyF` instance helper :7845-:7852. Checkpoint 24
    /// runs the stage spawn functions ([`Self::run_stage_spawn`]), so a stage hit now fires the
    /// trigger the map registered on that exact handle and nothing the port invented. The creep
    /// bodies (`A1F`/`C2F`'s lane half) are still not created by the script, so their registrations
    /// do not exist yet.
    #[allow(clippy::too_many_arguments)]
    pub fn on_unit_event(
        &self,
        caps: Caps,
        vm: &mut VmState,
        units: &[WorldUnit],
        max_level: &BTreeMap<i32, i32>,
        unit: u32,
        event: i32,
        ctx: EventCtx,
        oi: &mut i32,
        now: f64,
        rng: &mut dyn FnMut() -> f64,
    ) -> Dispatch {
        let unit_types = self.unit_types();
        vm.now = vm.now.max(now);
        vm.begin();
        Self::present(vm, units);
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types: &unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: None, order_names: &self.order_names, berserks: &self.berserks, auras: &self.auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades };
        vm.set_global(&self.prog, "OI", Value::Int(*oi));
        vm.ops = 0;
        let r = Exec { prog: &self.prog }.fire_unit_event(&mut host, vm, unit, event, ctx);
        let r = match r {
            Ok(fired) => host.collect_auras(vm).map(|_| fired),
            Err(e) => Err(e),
        };
        let mut out = Dispatch::default();
        match r {
            Ok(fired) => {
                *oi = vm.global(&self.prog, "OI").map(|v| v.int()).unwrap_or(*oi);
                vm.commit();
                out.fired = fired;
                out.effects = host.effects;
                out.dropped_army_hits = host.dropped_army_hits;
            }
            Err(VmError::Unsupported(n)) => {
                vm.rollback();
                out.unsupported = Some(n);
            }
            Err(e) => {
                vm.rollback();
                out.error = Some(e.to_string());
            }
        }
        out
    }

    /// Whether the episode dispatches `unit`'s handler (statically complete or in
    /// [`SAMPLED_CLEAN`]).
    pub fn enabled(&self, unit: &str) -> bool {
        self.handlers.get(unit).is_some_and(|h| h.ported()) || SAMPLED_CLEAN.contains(&unit)
    }

    /// Whether any timer or delayed damage is pending in `vm`.
    pub fn pending(vm: &VmState) -> bool {
        !vm.armed.is_empty() || !vm.delayed.is_empty()
    }

    /// Run every timer callback and delayed `UnitDamagePoint` due at or before `until`, in expiry
    /// order (ties in start order), each journaled on its own. A callback that reaches an
    /// unmodelled native is rolled back and its timer stopped (recorded, never silent).
    pub fn run_timers(&self, vm: &mut VmState, units: &[WorldUnit], until: f64, max_level: &BTreeMap<i32, i32>, oi: &mut i32, rng: &mut dyn FnMut() -> f64) -> Dispatch {
        self.run_timers_with(self.caps, vm, units, until, max_level, oi, rng)
    }

    /// [`Self::run_timers`] under an explicit [`Caps`] (see [`Self::on_attack_with`]).
    #[allow(clippy::too_many_arguments)]
    pub fn run_timers_with(&self, caps: Caps, vm: &mut VmState, units: &[WorldUnit], until: f64, max_level: &BTreeMap<i32, i32>, oi: &mut i32, rng: &mut dyn FnMut() -> f64) -> Dispatch {
        let unit_types = self.unit_types();
        let mut out = Dispatch::default();
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types: &unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: None, order_names: &self.order_names, berserks: &self.berserks, auras: &self.auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades };
        let mut presented = false;
        for _ in 0..100_000 {
            let timer = vm.next_due(until);
            let delayed = vm
                .delayed
                .iter()
                .enumerate()
                .filter(|(_, d)| d.0 <= until + 1e-9)
                .min_by(|a, b| a.1 .0.total_cmp(&b.1 .0).then(a.1 .1.cmp(&b.1 .1)))
                .map(|(i, d)| (i, d.0, d.1));
            let use_delayed = match (timer, delayed) {
                (None, None) => break,
                (Some(_), None) => false,
                (None, Some(_)) => true,
                (Some((td, ts, _)), Some((_, dd, ds))) => (dd, ds) < (td, ts),
            };
            vm.begin();
            if !presented {
                Self::present(vm, units);
                presented = true;
            }
            vm.set_global(&self.prog, "OI", Value::Int(*oi));
            vm.ops = 0;
            let mark = host.effects.len();
            let mut ex = Exec { prog: &self.prog };
            let (r, stop): (Result<(), VmError>, Option<u32>) = if use_delayed {
                let (i, due, _) = delayed.expect("delayed");
                let (_, _, args) = vm.delayed.remove(i);
                vm.now = vm.now.max(due);
                (host.native(&mut ex, vm, "UnitDamagePoint", &args).map(|_| ()), None)
            } else {
                let t = timer.map(|x| x.2);
                (ex.fire_next_timer(&mut host, vm, until).map(|_| ()), t)
            };
            let r = match r {
                Ok(()) => host.collect_auras(vm),
                Err(e) => Err(e),
            };
            match r {
                Ok(()) => {
                    *oi = vm.global(&self.prog, "OI").map(|v| v.int()).unwrap_or(*oi);
                    vm.commit();
                    out.fired += 1;
                }
                Err(e) => {
                    vm.rollback();
                    presented = false;
                    host.effects.truncate(mark);
                    match e {
                        VmError::Unsupported(n) => out.rolled_back.push(n),
                        e => out.error = Some(e.to_string()),
                    }
                    // Stop what failed so it does not fire again every tick.
                    if let Some(t) = stop {
                        vm.armed.remove(&t);
                        if let Some(HandleObj::Timer(tm)) = vm.handles.get_mut(t as usize) {
                            tm.due = None;
                        }
                    } else if let Some((i, _, _)) = delayed {
                        if i < vm.delayed.len() {
                            vm.delayed.remove(i);
                        }
                    }
                }
            }
        }
        vm.now = vm.now.max(until);
        out.effects = host.effects;
        out.dropped_army_hits = host.dropped_army_hits;
        out
    }
}
