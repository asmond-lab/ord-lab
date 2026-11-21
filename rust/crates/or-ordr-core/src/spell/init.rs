//! Running the map's `main` once: the initialisation host, the interpreter snapshot cached
//! in `LAYER`, and the literal-envelope walk that decides reachability.

use super::*;

/// The permissive host `main` runs under: world natives return their declared zero value,
/// `CreateUnit*` records a VM unit, and every call is counted for the audit.
pub(crate) struct InitHost {
    pub(crate) natives: BTreeMap<String, u32>,
}

impl Host for InitHost {
    fn native(&mut self, ex: &mut Exec, st: &mut VmState, name: &str, a: &[Value]) -> Result<Value, VmError> {
        *self.natives.entry(name.to_owned()).or_default() += 1;
        Ok(match name {
            "CreateUnit" | "CreateUnitAtLoc" => {
                let owner = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                st.new_unit(VmUnit { type_id: a.get(1).map(Value::int).unwrap_or(0), owner, ..Default::default() })
            }
            "CreateTimer" | "CreateRegion" | "CreateSound" | "AddSpecialEffect" | "CreateTextTag" | "CreateMultiboard" | "CreateLeaderboard"
            | "CreateQuest" | "DialogCreate" | "CreateTimerDialog" | "CreateFogModifierRect" | "CreateItem" => {
                Value::Handle(st.alloc(HandleObj::Opaque(name.to_owned())))
            }
            // `GetRandomInt(lo, hi)` during initialisation: the low bound. Nothing the on-attack
            // layer reads is drawn in `main` (the shared `OI` is synchronised from the episode).
            "GetRandomInt" | "GetRandomReal" => a.first().cloned().unwrap_or(Value::Int(0)),
            "SetPlayerController" => {
                // FOUNDATION checkpoint 24: the write lives on the state, so a dispatch can answer
                // `GetPlayerController` from it (the stage's damage meter asks).
                if let Some(p) = a.first().and_then(|p| st.player_index(p)) {
                    st.player_controllers.insert(p, a.get(1).map(Value::int).unwrap_or(0));
                }
                Value::Null
            }
            // FOUNDATION checkpoint 18: `config` defines the start locations (`:84095`-`:84103`) and
            // assigns them (`:84104`-`:84152`); the world host answers `GetPlayerStartLocation` and
            // `GetStartLocationX/Y/Loc` from these writes.
            // FOUNDATION checkpoint 18: `StringHash` ([`crate::jass_vm::string_hash`]); a non-ASCII
            // string keeps the permissive declared zero during initialisation (the 1.30+ multi-byte
            // rule is not modelled; the world host refuses it).
            "StringHash" => Value::Int(a.first().and_then(|s| crate::jass_vm::string_hash(&s.string())).unwrap_or(0)),
            // common.j `@bug Do not use this in a global initialisation (map init) as it returns 0
            // there.` - and the same note on `OrderId2String` says it returns null. `main` is the
            // map's initialisation, so this host answers the documented zero, not a computed id:
            // a global filled here must hold what the engine would have left in it.
            "OrderId" | "String2OrderIdBJ" | "UnitId" => Value::Int(0),
            "GetUnitCurrentOrder" | "GetIssuedOrderId" => Value::Int(0),
            "OrderId2String" | "UnitId2String" => Value::Str(Arc::from("")),
            "DefineStartLocation" => {
                st.start_locs.insert(a.first().map(Value::int).unwrap_or(-1), (a.get(1).map(Value::real).unwrap_or(0.0), a.get(2).map(Value::real).unwrap_or(0.0)));
                Value::Null
            }
            "SetPlayerStartLocation" => {
                if let Some(p) = a.first().and_then(|p| st.player_index(p)) {
                    st.player_starts.insert(p, a.get(1).map(Value::int).unwrap_or(-1));
                }
                Value::Null
            }
            // common.j `MAP_CONTROL_USER` = 0, `MAP_CONTROL_COMPUTER` = 1.
            "GetPlayerController" => {
                let p = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                Value::Enum(st.player_controllers.get(&p).copied().unwrap_or(0))
            }
            // FOUNDATION checkpoint 33: `main` is the only initialisation the port runs, so what it
            // writes to the player-state store is what a dispatch later reads; a state it does not
            // write reads 0 (`VmState::player_state`). Only the two money counters are owned by the
            // store ([`PLAYER_STATE_RESOURCE_GOLD`], `.._LUMBER`); every other state a dispatch keeps
            // refusing, and during `main` this permissive host leaves it at the layer's own write
            // like any other native it does not answer.
            "SetPlayerState" => {
                if let Some(p) = a.first().and_then(|p| st.player_index(p)) {
                    if let Some(state) = a.get(1).map(Value::int) {
                        st.set_player_state(p, state, a.get(2).map(Value::int).unwrap_or(0));
                    }
                }
                Value::Null
            }
            "GetPlayerState" => {
                let p = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                Value::Int(st.player_state(p, a.get(1).map(Value::int).unwrap_or(0)))
            }
            // FOUNDATION checkpoint 35: `main` writes a player's starting techs - the difficulty
            // block `:5009`-`:5120` sets `Player(5)`/`Player(6)`'s and `b9o` (:36400-:36530) the four
            // users' - so the store the initialisation host keeps is what a dispatch later reads
            // (`VmState::player_tech`). No id is filtered here: an id the map's `w3q` does not define
            // is one no dispatch answers for either (the world host refuses it), so a write to one is
            // simply never read.
            "SetPlayerTechResearched" => {
                if let Some(p) = a.first().and_then(|p| st.player_index(p)) {
                    let id = a.get(1).map(Value::int).unwrap_or(0);
                    st.set_player_tech(p, id, a.get(2).map(Value::int).unwrap_or(0));
                }
                Value::Null
            }
            "GetPlayerTechCount" => {
                let p = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                Value::Int(st.player_tech(p, a.get(1).map(Value::int).unwrap_or(0)))
            }
            "GetPlayerTechResearched" => {
                let p = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                Value::Bool(st.player_tech(p, a.get(1).map(Value::int).unwrap_or(0)) > 0)
            }
            // The simulator runs one user, `Player(0)`; computer slots are filled. common.j
            // `PLAYER_SLOT_STATE_EMPTY` = 0, `PLAYER_SLOT_STATE_PLAYING` = 1.
            "GetPlayerSlotState" => {
                let p = a.first().and_then(|p| st.player_index(p)).unwrap_or(-1);
                Value::Enum(i32::from(p == 0 || st.player_controllers.get(&p) == Some(&1)))
            }
            _ => ex.prog.native_default(name),
        })
    }
}

pub(crate) static LAYER: OnceLock<Result<SpellLayer, String>> = OnceLock::new();

/// The process-wide layer for `script` (the first caller's script wins; the simulator has one map).
/// `inert(type)` says whether a dummy unit type carries no gameplay ability.
#[allow(clippy::type_complexity)]
pub fn layer(script: &str, inert: &dyn Fn(&str) -> bool, tables: &dyn Fn() -> LayerTables) -> Result<&'static SpellLayer, String> {
    match LAYER.get_or_init(|| build(script, inert).map(|mut l| {
        let tables = tables();
        l.casts = tables.casts;
        l.dummy_kits = tables.dummy_kits;
        l.morphs = tables.morphs;
        l.forms = tables.forms;
        let mut stage_levels = tables.body_ability_levels.clone();
        stage_levels.insert(crate::spell::A04Q, crate::story::A04Q_LEVELS as i32);
        l.body_ability_levels = tables.body_ability_levels;
        l.stage_ability_levels = stage_levels;
        l.berserks = tables.berserks;
        l.bashes = tables.bashes;
        l.orbs = tables.orbs;
        l.phoenix_fires = tables.phoenix_fires;
        l.auras = tables.auras;
        l.self_auras = tables.self_auras;
        l.collisions = tables.collisions;
        l.speeds = tables.speeds;
        l.order_only_kits = tables.order_only_kits;
        l.noop_kits = tables.noop_kits;
        l.order_only_rows = tables.order_only_rows;
        l.upgrades = tables.upgrades;
        l.armed = tables.armed;
        l
    })) {
        Ok(l) => Ok(l),
        Err(e) => Err(e.clone()),
    }
}

/// The map-data tables the layer needs from `war3map.w3a`/`w3u` (FOUNDATION checkpoints 17 and 27).
#[derive(Debug, Clone, Default)]
pub struct LayerTables {
    pub casts: BTreeMap<i32, CastSpec>,
    pub dummy_kits: BTreeMap<i32, Vec<i32>>,
    pub morphs: BTreeMap<i32, MorphSpec>,
    pub forms: BTreeMap<i32, BTreeMap<i32, i32>>,
    /// FOUNDATION checkpoint 29: the `alev` of each ability a dispatch may level on a world body
    /// (`A04M` 76, `A04N` 11, `A04O` 11, `A04P` 41, `A04Q` 41, `A04R` 26, `A11S` 46), i.e. the clamp every host's `max_level` uses.
    pub body_ability_levels: BTreeMap<i32, i32>,
    /// FOUNDATION checkpoint 31: every `war3map.w3a` `Absk` row (`MapData::spell_berserks`).
    pub berserks: BTreeMap<i32, BerserkSpec>,
    /// FOUNDATION checkpoint 47: every `war3map.w3a` `AHbh` row (`MapData::spell_bashes`).
    pub bashes: BTreeMap<i32, BashSpec>,
    /// FOUNDATION checkpoint 50: every `war3map.w3a` `AIcb` row (`MapData::spell_orbs`).
    pub orbs: BTreeMap<i32, OrbSpec>,
    /// FOUNDATION checkpoint 47: every `war3map.w3a` `Apxf` row (`MapData::spell_phoenix_fires`).
    pub phoenix_fires: BTreeMap<i32, PhoenixFireSpec>,
    /// FOUNDATION checkpoint 31: the `AOae` rows an admitted dummy aura can be
    /// (`MapData::spell_dummy_auras`).
    pub auras: BTreeMap<i32, AuraSpec>,
    /// FOUNDATION checkpoint 52: the `AOae` rows whose only payload is an attack-speed gain on the
    /// carrier itself (`MapData::spell_self_auras`): row -> `Oae2` per level.
    pub self_auras: BTreeMap<i32, Vec<f32>>,
    /// FOUNDATION checkpoint 32: every unit type's collision size (`MapData::spell_collisions`).
    pub collisions: BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 34: every unit type's movement speed (`MapData::spell_speeds`).
    pub speeds: BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 34: dummy types whose kit carries only stat-free `AId1` rows
    /// (`MapData::spell_noop_kits`).
    pub noop_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 32: dummy types whose kit carries an order-only active
    /// (`MapData::spell_order_only_kits`).
    pub order_only_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 32: the order string of each such row (`MapData::spell_order_only_rows`).
    pub order_only_rows: BTreeMap<i32, String>,
    /// FOUNDATION checkpoint 44: script dummy types whose payload is their own auto-attack
    /// (`MapData::spell_armed_dummies`), with the weapon row the swing is priced from.
    pub armed: BTreeMap<i32, ArmedDummy>,
    /// FOUNDATION checkpoint 35: every rawcode the map's `war3map.w3q` defines as an **upgrade**
    /// (`MapData::spell_upgrades`), i.e. the ids a tech read may answer for. common.j's
    /// `GetPlayerTechCount` answers two different questions by the rawcode it is given - "For an
    /// upgrade: returns player's upgrade level ... For unit type: returns amount of units of this
    /// type" (:19703-:19704) - and the map's 110 upgrades are the only tech ids the port can price.
    pub upgrades: BTreeSet<i32>,
}

pub(crate) fn build(script: &str, inert: &dyn Fn(&str) -> bool) -> Result<SpellLayer, String> {
    let prog = Program::parse(&[("common.j", COMMON_J), ("Blizzard.j", BLIZZARD_J), ("war3map-recovered.j", script)]).map_err(|e| e.to_string())?;
    let mut st = VmState::new(&prog);
    let mut host = InitHost { natives: BTreeMap::new() };
    prog.init_globals(&mut host, &mut st).map_err(|e| format!("globals: {e}"))?;
    // The game runs the map script's `config` (players, teams and the force alliances,
    // `:84090`-) when the map loads, before `main`; FOUNDATION checkpoint 17 runs it first so
    // `SetPlayerTeam`/`SetPlayerAllianceStateAllyBJ` (team 0 = `Player(0..3)`, team 1 =
    // `Player(4..8)`) reach the alliance table that `IsUnitEnemy` and targets-allowed read.
    let config = prog.func("config").ok_or("no config")?;
    Exec { prog: &prog }.call(&mut host, &mut st, config, Vec::new()).map_err(|e| format!("config: {e}"))?;
    let main = prog.func("main").ok_or("no main")?;
    Exec { prog: &prog }.call(&mut host, &mut st, main, Vec::new()).map_err(|e| format!("main: {e}"))?;
    // `pfF` (`:86498-:86500`) schedules `yaF` (`:78381-:78394`, `Knt`) on a one-shot 0.0 s timer at
    // the tail of `main` to append the YDWE epilogue `yBF` (`:77898-:77907`, `YOt`) to every
    // state-machine trigger `kHF` queued in `AX[0..WX]` and set `CX = true`. Without `yBF`, `KBF`'s
    // saved `tX[as]` frame is never popped after a trigger body returns, leaving `as != 0` so repeat
    // dispatches of the same trigger reuse a live instance (`GX[as] == 0`), keep resetting `Fg[as]`
    // before expiry, and accumulate unbounded `HbF` listener chains in `Lr`.
    let yaf = prog.func("yaF").ok_or("no yaF")?;
    Exec { prog: &prog }.call(&mut host, &mut st, yaf, Vec::new()).map_err(|e| format!("yaF: {e}"))?;
    // `Noo` registers `koo` on a one-shot 0.02 s game timer (`:85366-:85368`); every episode
    // starts after it, so its game-start setup runs here. Among other things it allies the dummy
    // owner `go` = `Player(4)` (`:78810`) with each playing user (`:57210`-) and un-allies it from
    // `Player(5)`/`Player(6)` in both directions, which decides what the dummy casters may target.
    let koo = prog.func("koo").ok_or("no koo")?;
    Exec { prog: &prog }.call(&mut host, &mut st, koo, Vec::new()).map_err(|e| format!("koo: {e}"))?;
    st.ops = 0;
    let attacked = st.global(&prog, "EVENT_PLAYER_UNIT_ATTACKED").map(|v| v.int()).ok_or("EVENT_PLAYER_UNIT_ATTACKED")?;
    let damaged = st.global(&prog, "EVENT_UNIT_DAMAGED").map(|v| v.int()).ok_or("EVENT_UNIT_DAMAGED")?;
    let oc = st.global(&prog, "Oc").ok_or("Oc")?;
    let stage_xy = match oc.handle().and_then(|h| st.handles.get(h as usize)) {
        Some(HandleObj::Rect(x0, y0, x1, y1)) => ((x0 + x1) / 2.0, (y0 + y1) / 2.0),
        _ => return Err("Oc is not a rect after main".into()),
    };
    let b = st.global(&prog, "b").and_then(|v| v.handle()).ok_or("hashtable b")?;
    let mut handlers = BTreeMap::new();
    let mut rows: Vec<(i32, u32)> = st.tables.iter().filter(|(k, _)| k.0 == b | crate::jass_vm::TABLE_STORE_HANDLE && k.1 == 0).filter_map(|(k, v)| v.handle().map(|h| (k.2, h))).collect();
    rows.sort_unstable();
    for (ty, trig) in rows {
        let Some(HandleObj::Trigger(t)) = st.handles.get(trig as usize) else { continue };
        let funcs: Vec<FnId> = t
            .conditions
            .iter()
            .filter_map(|c| match c.handle().and_then(|h| st.handles.get(h as usize)) {
                Some(HandleObj::BoolExpr(crate::jass_vm::BoolExpr::Func(f))) => Some(*f),
                _ => None,
            })
            .collect();
        let Some(&func) = funcs.first() else { continue };
        let unit = rawcode(ty);
        let (reach, natives) = prog.reachable(&st, func);
        let world: Vec<String> = natives.iter().filter(|n| !is_core_native(n)).cloned().collect();
        let mut missing: Vec<String> = world.iter().filter(|n| !WORLD_NATIVES.contains(&n.as_str())).cloned().collect();
        let violations = literal_violations(&prog, &reach, inert);
        missing.extend(violations.clone());
        // FOUNDATION checkpoint 22: the same verdict with the checkpoint-22 natives on (reporting
        // only). The literal checks are identical, so this set is a subset of `missing`.
        let cp22 = world_natives_cp22();
        let mut missing_cp22: Vec<String> = world.iter().filter(|n| !cp22.contains(&n.as_str())).cloned().collect();
        missing_cp22.extend(violations.clone());
        // FOUNDATION checkpoint 23: the same again with the checkpoint-23 natives on.
        let cp23 = world_natives_cp23();
        let mut missing_cp23: Vec<String> = world.iter().filter(|n| !cp23.contains(&n.as_str())).cloned().collect();
        missing_cp23.extend(violations.clone());
        // FOUNDATION checkpoint 24: and with the checkpoint-24 natives on.
        let cp24 = world_natives_cp24();
        let mut missing_cp24: Vec<String> = world.iter().filter(|n| !cp24.contains(&n.as_str())).cloned().collect();
        missing_cp24.extend(violations.clone());
        // FOUNDATION checkpoint 25: and with the checkpoint-25 order-id natives on.
        let cp25 = world_natives_cp25();
        let mut missing_cp25: Vec<String> = world.iter().filter(|n| !cp25.contains(&n.as_str())).cloned().collect();
        missing_cp25.extend(violations.clone());
        // FOUNDATION checkpoint 26: and with the acquisition-range native on.
        let cp26 = world_natives_cp26();
        let mut missing_cp26: Vec<String> = world.iter().filter(|n| !cp26.contains(&n.as_str())).cloned().collect();
        missing_cp26.extend(violations.clone());
        if funcs.len() != 1 {
            missing.push(format!("{} conditions", funcs.len()));
            missing_cp22.push(format!("{} conditions", funcs.len()));
            missing_cp23.push(format!("{} conditions", funcs.len()));
            missing_cp24.push(format!("{} conditions", funcs.len()));
            missing_cp25.push(format!("{} conditions", funcs.len()));
            missing_cp26.push(format!("{} conditions", funcs.len()));
        }
        let f = &prog.funcs[func as usize];
        handlers.insert(unit.clone(), OnAttackHandler { unit, func, name: f.name.clone(), line: f.line, missing, world, missing_cp22, missing_cp23, missing_cp24, missing_cp25, missing_cp26 });
    }
    let attack_triggers = [Exec::player_unit_triggers(&st, attacked, 5), Exec::player_unit_triggers(&st, attacked, 6)];
    let mut inert_types = BTreeSet::new();
    for func in &prog.funcs {
        for s in &func.body {
            walk_calls(&prog, s, &mut |name, args| {
                if matches!(name, "CreateUnit" | "CreateUnitAtLoc") {
                    if let Some(Expr::Lit(Value::Int(t))) = args.get(1) {
                        if inert(&rawcode(*t)) {
                            inert_types.insert(*t);
                        }
                    }
                }
            });
        }
    }
    // Timers started from here on are the spell layer's own; the ones `main` started are not run.
    st.timers_live = true;
    let mut unit_types = BTreeMap::new();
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
        ("UNIT_TYPE_SAPPER", "sapper"),
    ] {
        if let Some(v) = st.global(&prog, name) {
            unit_types.insert(v.int(), class);
        }
    }
    let plain_lane_abilities = [
        crate::jass_vm::AbilityMap::from(BTreeMap::from([(type_id("A901"), 0)])),
        crate::jass_vm::AbilityMap::from(BTreeMap::from([(type_id("A901"), 1)])),
    ];
    Ok(SpellLayer { prog, init: Arc::new(st), handlers, attacked, damaged, init_natives: host.natives, stage_xy, attack_triggers, inert_types, casts: BTreeMap::new(), dummy_kits: BTreeMap::new(), morphs: BTreeMap::new(), forms: BTreeMap::new(), body_ability_levels: BTreeMap::new(), stage_ability_levels: BTreeMap::new(), unit_types, plain_lane_abilities, berserks: BTreeMap::new(), bashes: BTreeMap::new(), orbs: BTreeMap::new(), phoenix_fires: BTreeMap::new(), auras: BTreeMap::new(), self_auras: BTreeMap::new(), collisions: BTreeMap::new(), speeds: BTreeMap::new(), order_only_kits: BTreeMap::new(), order_only_rows: BTreeMap::new(), noop_kits: BTreeMap::new(), upgrades: BTreeSet::new(), armed: BTreeMap::new(), caps: LAYER_CAPS, order_names: order_names(script) })
}

/// Literal checks the static native set cannot express: created dummy types must be inert,
/// abilities written must be `A04M`, point damage must be undelayed.
pub(crate) fn literal_violations(prog: &Program, reach: &BTreeSet<FnId>, inert: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out = BTreeSet::new();
    for f in reach {
        let func = &prog.funcs[*f as usize];
        // The wrappers forward their parameters; their callers are checked instead.
        let wrapper = matches!(func.name.as_str(), "IHo" | "UnitDamagePointLoc" | "LEt");
        let mut visit = |name: &str, args: &[Expr]| {
            let lit = |i: usize| match args.get(i) {
                Some(Expr::Lit(v)) => Some(v.clone()),
                _ => None,
            };
            match name {
                "CreateUnit" | "CreateUnitAtLoc" => match lit(1) {
                    Some(Value::Int(t)) if inert(&rawcode(t)) => {}
                    Some(Value::Int(t)) => {
                        out.insert(format!("dummy {} carries abilities", rawcode(t)));
                    }
                    _ => {
                        out.insert("dummy type not literal".to_owned());
                    }
                },
                "UnitAddAbility" | "SetUnitAbilityLevel" if !wrapper => match lit(1) {
                    Some(Value::Int(a)) if a == A04M => {}
                    Some(Value::Int(a)) => {
                        out.insert(format!("{name} {}", rawcode(a)));
                    }
                    _ => {
                        out.insert(format!("{name} non-literal"));
                    }
                },
                "IHo" | "UnitDamagePointLoc" | "UnitDamagePoint" if !wrapper => match lit(1) {
                    Some(v) if v.real() == 0.0 => {}
                    _ => {
                        out.insert("delayed point damage".to_owned());
                    }
                },
                _ => {}
            }
        };
        for s in &func.body {
            walk_calls(prog, s, &mut visit);
        }
    }
    out.into_iter().collect()
}

pub(crate) fn walk_calls(prog: &Program, s: &Stmt, f: &mut dyn FnMut(&str, &[Expr])) {
    fn expr(prog: &Program, e: &Expr, f: &mut dyn FnMut(&str, &[Expr])) {
        match e {
            Expr::Call(c, args) => {
                f(&callee_name(prog, *c), args);
                args.iter().for_each(|a| expr(prog, a, f));
            }
            Expr::Index(_, x) | Expr::Not(x) | Expr::Neg(x) => expr(prog, x, f),
            Expr::Bin(_, a, b) => {
                expr(prog, a, f);
                expr(prog, b, f);
            }
            _ => {}
        }
    }
    match s {
        Stmt::Set(_, i, e, _, _) => {
            if let Some(i) = i {
                expr(prog, i, f);
            }
            expr(prog, e, f);
        }
        Stmt::Call(c, args, _) => {
            f(&callee_name(prog, *c), args);
            args.iter().for_each(|a| expr(prog, a, f));
        }
        Stmt::If(arms, els, _) => {
            for (c, b) in arms {
                expr(prog, c, f);
                b.iter().for_each(|s| walk_calls(prog, s, f));
            }
            els.iter().for_each(|s| walk_calls(prog, s, f));
        }
        Stmt::Loop(b, _) => b.iter().for_each(|s| walk_calls(prog, s, f)),
        Stmt::ExitWhen(e, _) => expr(prog, e, f),
        Stmt::Return(e, _) => {
            if let Some(e) = e {
                expr(prog, e, f);
            }
        }
    }
}

pub(crate) fn callee_name(prog: &Program, c: crate::jass_vm::Callee) -> String {
    match c {
        crate::jass_vm::Callee::Func(f) => prog.funcs[f as usize].name.clone(),
        crate::jass_vm::Callee::Native(n) => prog.natives[n as usize].clone(),
    }
}
