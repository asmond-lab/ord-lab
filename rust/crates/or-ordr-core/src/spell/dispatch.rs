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
        self.unit_types.clone()
    }

    /// Present the world units to the VM (interned by key, refreshed each call).
    pub(crate) fn present_fast(vm: &mut VmState, units: &[WorldUnit]) {
        for u in units {
            let order = u.order.unwrap_or(0);
            if let Some(&h) = vm.host_units.get(&u.key) {
                if let HandleObj::Unit(idx) = vm.handles[h as usize] {
                    let cur = &vm.units[idx as usize];
                    if cur.host_key == Some(u.key)
                        && cur.type_id == u.type_id
                        && cur.owner == u.owner
                        && cur.x == u.x
                        && cur.y == u.y
                        && cur.facing == u.facing
                        && cur.user_data == u.user_data
                        && !cur.removed
                        && cur.timed_life.is_none()
                        && cur.order == order
                        && cur.order_target == u.order_target
                        && cur.fly_height == 0.0
                        && cur.move_speed.is_none()
                        && !cur.dead
                        && cur.born == f64::NEG_INFINITY
                        && cur.abilities == u.abilities
                    {
                        continue;
                    }
                }
            }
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
                order,
                // FOUNDATION checkpoint 55: the order's explicit target, as the episode holds it
                // (`WorldUnit::order_target`); an order that named no body leaves it `None`.
                order_target: u.order_target,
                // A body's fly height is the episode's, not the VM's (checkpoint 23 refuses a
                // `GetUnitFlyHeight` read of one).
                fly_height: 0.0,
                // A world body's speed is the episode's (`WorldUnit::move_speed`); no script write
                // is held on the presented view.
                move_speed: None,
                dead: false,
                // A presented body is not a dummy the dispatch created: it is what stands in the
                // world, and the aura scan looks for the carriers a handler makes (checkpoint 31).
                born: f64::NEG_INFINITY,
            };
            vm.host_unit(u.key, view);
        }
    }

    #[cfg(test)]
    pub(crate) fn present(vm: &mut VmState, units: &[WorldUnit]) -> BTreeMap<u64, Value> {
        Self::present_fast(vm, units);
        units
            .iter()
            .filter_map(|u| vm.host_units.get(&u.key).map(|&h| (u.key, Value::Handle(h))))
            .collect()
    }

    /// The VM handle of the world body `key`, presenting the units first (the same interned handles
    /// [`Self::on_attack`] uses). FOUNDATION checkpoint 22.
    pub fn body_handle(vm: &mut VmState, units: &[WorldUnit], key: u64) -> Option<u32> {
        Self::present_fast(vm, units);
        vm.host_units.get(&key).copied()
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
        let unit_types = &self.unit_types;
        vm.now = vm.now.max(now);
        vm.begin();
        Self::present_fast(vm, units);
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: None, order_names: &self.order_names, berserks: &self.berserks, bashes: &self.bashes, orbs: &self.orbs, phoenix_fires: &self.phoenix_fires, auras: &self.auras, self_auras: &self.self_auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades, armed: &self.armed, armed_ordered: BTreeSet::new() };
        let attacker = units.first().and_then(|u| vm.host_units.get(&u.key).copied());
        let target_unit = units.iter().find(|u| u.body == target);
        let target_handle = target_unit.and_then(|u| vm.host_units.get(&u.key).copied());
        let owner = target_unit.map(|u| u.owner).unwrap_or(-1);
        vm.set_global(&self.prog, "OI", Value::Int(*oi));
        let ctx = EventCtx {
            attacker,
            trigger_unit: target_handle,
            ..Default::default()
        };
        vm.ops = 0;
        let triggers: &[u32] = match owner {
            5 => &self.attack_triggers[0],
            6 => &self.attack_triggers[1],
            _ => &[],
        };
        // FOUNDATION checkpoint 44: the player's hero group as a world snapshot, before the
        // handler runs (the map's own `xWo` fills it on entry, which is a moment before every one
        // of its readers).
        let r = match self.seed_hero_group(&mut host, vm, units) {
            Ok(()) => Exec { prog: &self.prog }.fire_triggers(&mut host, vm, triggers, self.attacked, owner, ctx),
            Err(e) => Err(e),
        };
        // FOUNDATION checkpoint 31: a dummy the handler left carrying an aura becomes an area.
        let r = match r {
            Ok(_) => host.collect_auras(vm).and_then(|_| host.collect_phoenix_fires(vm)).and_then(|_| host.check_armed(vm)),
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
        let unit_types = &self.unit_types;
        vm.now = vm.now.max(now);
        let mut out = Dispatch::default();
        let Some(spawn) = crate::story::STAGES.get(index).and_then(|s| self.prog.func(s.spawn_fn)) else {
            out.error = Some(format!("no spawn function for stage {index}"));
            return out;
        };
        vm.begin();
        Self::present_fast(vm, units);
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: Some(index), order_names: &self.order_names, berserks: &self.berserks, bashes: &self.bashes, orbs: &self.orbs, phoenix_fires: &self.phoenix_fires, auras: &self.auras, self_auras: &self.self_auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades, armed: &self.armed, armed_ordered: BTreeSet::new() };
        vm.set_global(&self.prog, "OI", Value::Int(*oi));
        vm.ops = 0;
        let r = match self.seed_hero_group(&mut host, vm, units) {
            Ok(()) => Exec { prog: &self.prog }.call(&mut host, vm, spawn, Vec::new()),
            Err(e) => Err(e),
        };
        let r = match r {
            Ok(_) => host.collect_auras(vm).and_then(|_| host.collect_phoenix_fires(vm)).and_then(|_| host.check_armed(vm)),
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
        let unit_types = &self.unit_types;
        vm.now = vm.now.max(now);
        vm.begin();
        Self::present_fast(vm, units);
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: None, order_names: &self.order_names, berserks: &self.berserks, bashes: &self.bashes, orbs: &self.orbs, phoenix_fires: &self.phoenix_fires, auras: &self.auras, self_auras: &self.self_auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades, armed: &self.armed, armed_ordered: BTreeSet::new() };
        vm.set_global(&self.prog, "OI", Value::Int(*oi));
        vm.ops = 0;
        let r = match self.seed_hero_group(&mut host, vm, units) {
            Ok(()) => Exec { prog: &self.prog }.fire_unit_event(&mut host, vm, unit, event, ctx),
            Err(e) => Err(e),
        };
        let r = match r {
            Ok(fired) => host.collect_auras(vm).and_then(|_| host.collect_phoenix_fires(vm)).map(|_| fired),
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

    /// FOUNDATION checkpoint 44: present `Player(0)`'s **hero group** - `cO[gv[0]]` - the way
    /// `xWo` (`:77014-:77026`) fills it, so `ForGroup(cO[gv[p]], body)` walks real members instead of
    /// an empty group.
    ///
    /// `xWo` is a unit-enters-region action (`TriggerRegisterEnterRegion` on `vI`, the map's own
    /// hero region): `local integer tWo=GetPlayerId(NI)` (**the entering unit's owner**),
    /// `GetUnitAbilityLevel(oWo,$4130374f)>0 and IsUnitType(oWo,UNIT_TYPE_HERO) and tWo<4`, then
    /// `if gv[tWo]==0 then set gv[tWo]=K6F()` and `GroupAddUnit(cO[gv[tWo]],oWo)`. The port does not
    /// dispatch region events, so the same membership is presented from the bodies the episode
    /// simulates, at the moment a dispatch starts:
    ///
    /// * the slot is the script's own: `gv[0]` when `xWo` already allocated one, else the number
    ///   `K6F` (:5781-:5799) returns - **the map's own pool allocator, called as the script calls
    ///   it**, not a slot this port invents, and it creates `cO[slot]` when that entry is still null
    ///   (`:5796-:5798`). A pool exhausted (`K6F` answering 0 at `:5795`) leaves the group
    ///   unallocated, exactly as the script's own `if e6F>$1ffe then set T6F=0` does;
    /// * the members are the presented bodies with `owner == 0` (`tWo<4` with the army on
    ///   `Player(0)`), a `hero` class ([`WorldUnit::classes`], the CASC-verified `upro` proxy of
    ///   `IsUnitType(u,UNIT_TYPE_HERO)`) and `A07O` at level 1 or more (`GetUnitAbilityLevel>0`),
    ///   tested in that order;
    /// * the group is **cleared and refilled** from that view on every call. The engine's group is
    ///   accumulated by enter events and `GroupRemoveUnit`s; the port has neither, so the honest
    ///   presentation of "who is in the group now" is the membership the rule gives for the bodies
    ///   that exist now - a unit the episode stopped simulating is not in it, and one it started
    ///   simulating is.
    ///
    /// Everything written here is journaled (`gv`, the group handle, the group's membership), so a
    /// dispatch that rolls back leaves the layer's state exactly as it was. The four re-create
    /// `GroupAddUnit`s (`:13153`, `:37955`, `:53973`, `:76880`) are the other half of the rule and are
    /// already the episode's own (`EpisodeState::hero_group`).
    pub(crate) fn seed_hero_group(&self, host: &mut WorldHost, vm: &mut VmState, units: &[WorldUnit]) -> Result<(), VmError> {
        if !host.caps.hero_group {
            return Ok(());
        }
        // A map without both globals is not this map; claiming a group there would be an invention.
        if self.prog.global_index.get("cO").is_none() || self.prog.global_index.get("gv").is_none() {
            return Ok(());
        }
        let mut slot = vm.global_elem(&self.prog, "gv", 0).map(|v| v.int()).unwrap_or(0);
        if slot == 0 {
            let Some(k6f) = self.prog.func("K6F") else { return Ok(()) };
            vm.ops = 0;
            slot = Exec { prog: &self.prog }.call(host, vm, k6f, Vec::new())?.int();
            if slot == 0 {
                return Ok(());
            }
            vm.set_global_elem(&self.prog, "gv", 0, Value::Int(slot));
        }
        let group = vm.global_elem(&self.prog, "cO", slot).unwrap_or(Value::Null);
        let Some(g) = group.handle() else { return Ok(()) };
        let mut buf = [0u32; 32];
        let mut len = 0usize;
        let mut overflow: Option<Vec<u32>> = None;
        for u in units {
            if u.owner != 0 {
                continue;
            }
            if u.abilities.get(&A07O).copied().unwrap_or(0) <= 0 {
                continue;
            }
            if !u.classes.contains("hero") {
                continue;
            }
            if let Some(&h) = vm.host_units.get(&u.key) {
                if let Some(v) = overflow.as_mut() {
                    if !v.contains(&h) {
                        v.push(h);
                    }
                } else if !buf[..len].contains(&h) {
                    if len < buf.len() {
                        buf[len] = h;
                        len += 1;
                    } else {
                        let mut v = Vec::with_capacity(64);
                        v.extend_from_slice(&buf[..len]);
                        v.push(h);
                        overflow = Some(v);
                    }
                }
            }
        }
        let slice: &[u32] = match overflow.as_deref() {
            Some(v) => v,
            None => &buf[..len],
        };
        let unchanged = matches!(vm.handles.get(g as usize), Some(HandleObj::Group(v)) if v.as_slice() == slice);
        if !unchanged {
            if let Some(HandleObj::Group(v)) = vm.handle_mut(g) {
                *v = match overflow {
                    Some(vec) => vec,
                    None => slice.to_vec(),
                };
            }
        }
        Ok(())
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

    /// Whether any armed timer or delayed `UnitDamagePoint` is actually due at or before `until`.
    pub fn has_due(vm: &VmState, until: f64) -> bool {
        vm.next_due(until).is_some() || vm.delayed.iter().any(|d| d.0 <= until + 1e-9)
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
        let unit_types = &self.unit_types;
        let mut out = Dispatch::default();
        let mut host = WorldHost { units, max_level, effects: Vec::new(), dropped_army_hits: 0, unit_types, inert: &self.inert_types, rng, mana_set: BTreeMap::new(), life_set: BTreeMap::new(), casts: &self.casts, kits: &self.dummy_kits, morphs: &self.morphs, forms: &self.forms, buff_set: BTreeMap::new(), prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(), caps, stage_index: None, order_names: &self.order_names, berserks: &self.berserks, bashes: &self.bashes, orbs: &self.orbs, phoenix_fires: &self.phoenix_fires, auras: &self.auras, self_auras: &self.self_auras, collisions: &self.collisions, speeds: &self.speeds, order_only_kits: &self.order_only_kits, noop_kits: &self.noop_kits, order_only_rows: &self.order_only_rows, upgrades: &self.upgrades, armed: &self.armed, armed_ordered: BTreeSet::new() };
        // FOUNDATION checkpoint 44: the hero group is part of the world snapshot, so it is
        // presented once for the whole call rather than inside a callback's journal. Its own
        // `begin`/`commit` means a failure leaves nothing behind and refuses the call the way a
        // rolled-back callback is refused (the same error channel, `rolled_back`/`error`).
        vm.begin();
        Self::present_fast(vm, units);
        let mut presented = true;
        match self.seed_hero_group(&mut host, vm, units) {
            Ok(()) => vm.commit(),
            Err(e) => {
                vm.rollback();
                match e {
                    VmError::Unsupported(n) => out.rolled_back.push(n),
                    e => out.error = Some(e.to_string()),
                }
                out.effects = host.effects;
                return out;
            }
        }
        // FOUNDATION checkpoint 52: every script dummy walking a `move` order is advanced to this
        // call's clock before any timer of it fires, so a `GetUnitX` inside a timer reads the place
        // the walk has reached (`Caps::dummy_march`).
        vm.advance_marches(until);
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
                Self::present_fast(vm, units);
                presented = true;
            }
            vm.set_global(&self.prog, "OI", Value::Int(*oi));
            vm.ops = 0;
            let mark = host.effects.len();
            let mut ex = Exec { prog: &self.prog };
            let (r, stop): (Result<(), VmError>, Option<u32>) = if use_delayed {
                let (i, due, _) = delayed.expect("delayed");
                let (_, _, args) = vm.remove_delayed(i);
                vm.now = vm.now.max(due);
                (host.native(&mut ex, vm, "UnitDamagePoint", &args).map(|_| ()), None)
            } else {
                let t = timer.map(|x| x.2);
                (ex.fire_next_timer(&mut host, vm, until).map(|_| ()), t)
            };
            let r = match r {
                Ok(()) => host.collect_auras(vm).and_then(|_| host.collect_phoenix_fires(vm)).and_then(|_| host.check_armed(vm)),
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
                    // Stop what failed so it does not fire again every tick. If the stopped
                    // timer was a YDWE spell-instance timer `Fg[edf]`, release the instance via
                    // `KaF(edf)` so any `HbF` (`Lr`) or `JHF` (`KX`) listeners registered in an
                    // earlier phase cannot remain orphaned in `Lr` after `Fg[edf]` is disarmed.
                    if let Some(t) = stop {
                        vm.armed.remove(&t);
                        if let Some(HandleObj::Timer(tm)) = vm.handles.get_mut(t as usize) {
                            tm.due = None;
                        }
                        if let (Some(bs), Some(kaf)) = (
                            vm.global(&self.prog, "BS").and_then(|v| v.handle()),
                            self.prog.func("KaF"),
                        ) {
                            let edf = vm
                                .tables
                                .get(&(bs, 0, crate::jass_vm::HANDLE_BASE + t as i32))
                                .map(Value::int)
                                .unwrap_or(0);
                            if edf > 0
                                && vm.global_elem(&self.prog, "Fg", edf) == Some(Value::Handle(t))
                            {
                                vm.begin();
                                vm.ops = 0;
                                match (Exec { prog: &self.prog }).call(
                                    &mut host,
                                    vm,
                                    kaf,
                                    vec![Value::Int(edf)],
                                ) {
                                    Ok(_) => vm.commit(),
                                    Err(_) => vm.rollback(),
                                }
                            }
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
