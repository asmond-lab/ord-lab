//! The layer's tests: capability tables, order ids, the handler envelope, and the sampled
//! natives.

use super::*;
use crate::episode::MapData;
use crate::rng::SharedOi;

fn layer_for_tests() -> &'static SpellLayer {
    MapData::global().expect("map").spell_layer().expect("spell layer")
}

/// FOUNDATION checkpoint 18: `GetSoundFileDuration` is answered with 0 because its value
/// cannot reach the simulation: the script calls it once (`DGo` :4183), its local feeds only
/// `SetSoundDuration`, and no site reads a sound duration back.
#[test]
fn the_sound_duration_feeds_only_the_sound() {
    let script = &MapData::global().expect("map").script;
    assert_eq!(script.matches("GetSoundFileDuration(").count(), 1);
    assert_eq!(script.matches("GetSoundDuration(").count(), 0);
    let call = script.find("local integer wGo=GetSoundFileDuration(YGo)").expect("DGo");
    let body = &script[call..call + script[call..].find("endfunction").expect("end")];
    let uses: Vec<&str> = body.lines().skip(1).filter(|l| l.contains("wGo")).map(str::trim).collect();
    assert_eq!(uses, ["call SetSoundDuration(fC,wGo)", "call SetSoundDuration(fC,wGo)"]);
}

/// FOUNDATION checkpoint 18: `StringHash` matches the engine values measured in Hive thread
/// 331097 ("StringHash ASM dump"): case- and slash-insensitive, 0 for the empty string.
#[test]
fn string_hash_matches_the_measured_engine_values() {
    use crate::jass_vm::string_hash;
    assert_eq!(string_hash("case"), Some(1_865_766_789));
    assert_eq!(string_hash("CASE"), Some(1_865_766_789));
    assert_eq!(string_hash("path/to"), Some(-1_197_512_958));
    assert_eq!(string_hash("path\\to"), Some(-1_197_512_958));
    assert_eq!(string_hash("\""), Some(633_424_007));
    assert_eq!(string_hash(""), Some(0));
    assert_eq!(string_hash("\u{44f}"), None, "multi-byte hashing changed in 1.30/1.31");
}

/// FOUNDATION checkpoint 18: `config`'s start locations reach the world host: `Player(0)` is
/// assigned location 0 at (-3776, 4480) (`:84095`, `:84104`).
#[test]
fn config_start_locations_are_recorded() {
    let layer = layer_for_tests();
    assert_eq!(layer.init.player_starts.get(&0), Some(&0));
    assert_eq!(layer.init.player_starts.get(&5), Some(&5));
    assert_eq!(layer.init.start_locs.get(&0), Some(&(-3776.0, 4480.0)));
    assert_eq!(layer.init.start_locs.get(&8), Some(&(-3456.0, -9728.0)));
}

/// `main` runs to completion and leaves the map's dispatch exactly as the script builds it:
/// one `OcF` trigger per army unit type in hashtable `b`, and `ILt`'s single
/// `EVENT_PLAYER_UNIT_ATTACKED` trigger on `Player(5)` and `Player(6)` whose condition is `tLt`.
#[test]
fn main_builds_the_maps_on_attack_dispatch() {
    let layer = layer_for_tests();
    assert_eq!(layer.handlers.len(), 272);
    assert_eq!(layer.attack_triggers[0], layer.attack_triggers[1]);
    assert_eq!(layer.attack_triggers[0].len(), 1);
    let trig = layer.attack_triggers[0][0];
    let Some(HandleObj::Trigger(t)) = layer.init.handles.get(trig as usize) else { panic!("trigger") };
    let Some(HandleObj::BoolExpr(crate::jass_vm::BoolExpr::Func(f))) = t.conditions.first().and_then(|c| c.handle()).and_then(|h| layer.init.handles.get(h as usize)) else {
        panic!("condition")
    };
    let cond = &layer.prog.funcs[*f as usize];
    assert_eq!((cond.name.as_str(), cond.line), ("tLt", 70779));
    // `Z7F` :34048 creates the stage at `GetRectCenterX/Y(Oc)`.
    assert_eq!(layer.stage_xy, (-6768.0, -5072.0));
    let h013 = &layer.handlers["h013"];
    assert_eq!((h013.name.as_str(), h013.line), ("S2o", 27158));
}

/// The map's `Mto` (`:4111-:4119`), interpreted with single-precision reals, draws the same
/// values as the port's `SharedOi::mto` on the `Mto(1,100)` band the handlers use.
#[test]
fn the_interpreted_mto_matches_the_shared_oi_stream() {
    struct NoWorld;
    impl Host for NoWorld {
        fn native(&mut self, _: &mut Exec, _: &mut VmState, name: &str, _: &[Value]) -> Result<Value, VmError> {
            Err(VmError::Unsupported(name.to_owned()))
        }
    }
    let layer = layer_for_tests();
    let mut vm = (*layer.init).clone();
    let mto = layer.prog.func("Mto").expect("Mto");
    let mut oi = SharedOi::new(4242);
    vm.set_global(&layer.prog, "OI", Value::Int(oi.state()));
    for _ in 0..10_000 {
        let got = Exec { prog: &layer.prog }.call(&mut NoWorld, &mut vm, mto, vec![Value::Int(1), Value::Int(100)]).expect("Mto");
        assert_eq!(got, Value::Int(oi.mto(1, 100)));
    }
    assert_eq!(vm.global(&layer.prog, "OI"), Some(Value::Int(oi.state())));
}

/// Inventory dump for notes/SPELL_LAYER_20261115.md: one line per handler with the reasons
/// it is not yet ported. `cargo test -p or-ordr-core --lib spell_inventory -- --ignored --nocapture`.
#[test]
#[ignore]
fn spell_inventory_report() {
    let layer = layer_for_tests();
    for h in layer.handlers.values() {
        println!("SPELLINV\t{}\t{}\t{}\t{}\t{}", h.unit, h.name, h.line, h.ported(), h.missing.join(";"));
    }
    // Dummy abilities and their w3a bases (diagnostic; absolute unpack path is this machine's).
    let dir = std::env::var("ORDLAB_UNPACK").unwrap_or_else(|_| r"C:\Users\123\OmO Projects\ord-lab\scratch\ab_frozen\waves\ordr-2331-rules\unpack".to_owned());
    if let Ok(bytes) = std::fs::read(std::path::Path::new(&dir).join("war3map.w3a")) {
        if let Ok(table) = crate::objects::parse_w3a(&bytes) {
            let map = MapData::global().expect("map");
            // Abilities handlers add (UnitAddAbility literals) with their w3a base, and the
            // order strings they issue, counted per handler closure.
            let mut adds: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            let mut orders: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for h in layer.handlers.values() {
                let (reach, _) = layer.prog.reachable(&layer.init, h.func);
                for f in reach {
                    for s in &layer.prog.funcs[f as usize].body {
                        walk_calls(&layer.prog, s, &mut |name, args| {
                            if name == "UnitAddAbility" {
                                if let Some(Expr::Lit(Value::Int(a))) = args.get(1) {
                                    let raw = rawcode(*a);
                                    let base = table.get(&raw).map(|e| e.original.clone()).unwrap_or_else(|| "?".into());
                                    adds.entry(format!("{raw}<{base}>")).or_default().insert(h.unit.clone());
                                }
                            }
                            if name.starts_with("Issue") {
                                if let Some(Expr::Lit(Value::Str(o))) = args.get(1) {
                                    orders.entry(o.to_string()).or_default().insert(h.unit.clone());
                                }
                            }
                        });
                    }
                }
            }
            for (k, v) in &adds {
                println!("SPELLADD\t{k}\t{}", v.len());
            }
            for (k, v) in &orders {
                println!("SPELLORDER\t{k}\t{}", v.len());
            }
            for u in std::env::var("ORDLAB_LIFEROWS").unwrap_or_default().split(',').filter(|u| !u.is_empty()) {
                let t = |f: &str| map.text(u, f);
                println!("LIFEROW\t{u}\t{:?}\tuhpm={}\tuhpr={}\tuhrt={}\tustr={}\tustp={}", map.parent(u), t("uhpm"), t("uhpr"), t("uhrt"), t("ustr"), t("ustp"));
            }
            for d in ["h0F5", "h0C5"] {
                let t = |f: &str| map.text(d, f);
                println!("SPELLCASTER\t{d}\tuaen={}\tua1b={}\tumvs={}\tucpt={}\tumvr={}\tutar={}\tuabi={}\tumpm={}\tumpi={}", t("uaen"), t("ua1b"), t("umvs"), t("ucpt"), t("umvr"), t("utar"), t("uabi"), t("umpm"), t("umpi"));
            }
            for (p, q) in [(4, 0), (0, 4), (4, 6), (4, 5), (0, 6), (5, 6)] {
                println!("SPELLALLY\t{p}\t{q}\t{}", layer.init.is_ally(p, q));
            }
            let mut seen = BTreeSet::new();
            for func in &layer.prog.funcs {
                for s in &func.body {
                    walk_calls(&layer.prog, s, &mut |name, args| {
                        if matches!(name, "CreateUnit" | "CreateUnitAtLoc") {
                            if let Some(Expr::Lit(Value::Int(t))) = args.get(1) {
                                if !layer.inert_types.contains(t) && seen.insert(*t) {
                                    let raw = rawcode(*t);
                                    let abil: Vec<String> = map
                                        .text(&raw, "uabi")
                                        .split(',')
                                        .map(str::trim)
                                        .filter(|a| !a.is_empty() && *a != "Aloc" && *a != "Avul")
                                        .map(|a| format!("{a}<{}>", table.get(a).map(|e| e.original.as_str()).unwrap_or("?")))
                                        .collect();
                                    println!("SPELLDUMMY\t{raw}\t{:?}\t{}", map.parent(&raw), abil.join(","));
                                }
                            }
                        }
                    });
                }
            }
        }
    }
    for (n, c) in &layer.init_natives {
        if n.contains("Alliance") || n.contains("Force") || n.contains("Ally") || n.contains("Team") {
            println!("SPELLINIT\t{n}\t{c}");
        }
    }
    for (unit, native) in [("h071", "GetClickedButton"), ("h071", "CreateTimer"), ("h09K", "GetClickedButton"), ("h0BC", "GetClickedButton")] {
        let h = &layer.handlers[unit];
        println!("SPELLPATH\t{unit}\t{native}\t{:?}", layer.prog.reach_path(&layer.init, h.func, native));
    }
}

/// A small fixed world for sampling a handler: the attacker beside two lane bodies, the
/// stage at `Oc`. Positions are lane-scale (the lane path is far from `Oc`).
pub(super) fn sample_world(layer: &SpellLayer, attacker: &str, on_stage: bool) -> Vec<WorldUnit> {
    let map = MapData::global().expect("map");
    let lane_raw = map.round_unit(1).unwrap_or_default();
    let (sx, sy) = layer.stage_xy;
    let (ax, ay) = if on_stage { (sx - 100.0, sy) } else { (2000.0, 0.0) };
    let mut att_abil = BTreeMap::new();
    for a in map.text(attacker, "uabi").split(',').map(str::trim).filter(|a| !a.is_empty()) {
        att_abil.insert(type_id(a), 1);
    }
    let unit = |body: Body, key: u64, raw: &str, owner: i32, x: f32, y: f32, abilities: BTreeMap<i32, i32>, order: Option<i32>| {
        // FOUNDATION checkpoint 48: the armour the sample presents is the lane model's own number
        // for a lane row and the stage row for the stage, so a handler reading `BlzGetUnitArmor`
        // gets the same kind of value the episode gives it. An army body stays unpriced.
        let armor = match body {
            Body::Lane(_) => Some(
                map.real_or(raw, "udef", 0.0)
                    + map.ladder_armor(
                        crate::spell::A04M,
                        abilities.get(&crate::spell::A04M).copied().unwrap_or(0).max(0) as u32,
                    ),
            ),
            Body::Stage => Some(map.real_or(raw, "udef", 0.0)),
            Body::Army(_) => None,
        };
        WorldUnit {
        body,
        key,
        type_id: type_id(raw),
        owner,
        x,
        y,
        facing: 0.0,
        life: 5.0e6,
        max_life: 5.0e6,
        life_known: true,
        abilities: abilities.into(),
        classes: map.spell_classes(raw),
        mana: Some((10.0, 200.0)),
        buffs: BTreeMap::new(),
        hero: None,
        user_data: 0,
        // FOUNDATION checkpoint 26: only the attacker of a dispatch claims an order
        // (`WorldUnit::order`); every other body in the sample refuses the read.
        order,
        order_target: None,
        move_speed: map.spell_move_speed(raw),
        acquire_range: map.spell_acquire_range(raw),
        prop_window: map.spell_prop_window(raw),
        prop_window_default: map.spell_prop_window_degrees(raw),
        armor,
        }
    };
    let lane_abil = BTreeMap::from([(type_id("A901"), 1), (type_id("A11S"), 21)]);
    let stage_abil = BTreeMap::from([(type_id("A904"), 1), (type_id("A04Q"), 21)]);
    let mut att = unit(Body::Army(1), body_key(Body::Army(1)), attacker, 0, ax, ay, att_abil, Some(0));
    att.mana = map.spell_mana(attacker).map(|(i, m, _)| (i as f32, m as f32));
    att.hero = map.hero_stats(attacker).map(|h| (h.level as i32, [h.attribute(0), h.attribute(1), h.attribute(2)]));
    match map.spell_life(attacker) {
        Some((max, _)) => (att.life, att.max_life) = (max as f32, max as f32),
        None => att.life_known = false,
    }
    let no_mana = |mut u: WorldUnit| {
        u.mana = None;
        u
    };
    vec![
        att,
        no_mana(unit(Body::Lane(0), lane_key(0, 1), &lane_raw, 6, 2100.0, 0.0, lane_abil.clone(), None)),
        no_mana(unit(Body::Lane(1), lane_key(1, 2), &lane_raw, 6, 2150.0, 50.0, lane_abil, None)),
        // The stage body never moves, so "no order" is the whole claim.
        no_mana(unit(Body::Stage, body_key(Body::Stage), crate::story::STAGES[0].unit, 5, sx, sy, stage_abil, Some(0))),
    ]
}

/// Sample one handler `n` times per target (lane, stage) with fresh `OI` seeds, running the
/// timers it starts for 30 s of game time after each attack. Returns (clean attacks, rolled
/// back natives with counts, runtime errors).
/// FOUNDATION checkpoint 22: the sample is taken under the configuration the layer dispatches
/// with (`SpellLayer::caps`), so `SAMPLED_CLEAN` describes what the episode actually runs.
pub(super) fn sample_handler(layer: &SpellLayer, unit: &str, n: u32) -> (u32, BTreeMap<String, u32>, Vec<String>) {
    sample_handler_with(layer, layer.caps, unit, n)
}

/// [`sample_handler`] under an explicit [`Caps`] (FOUNDATION checkpoint 22).
pub(super) fn sample_handler_with(layer: &SpellLayer, caps: Caps, unit: &str, n: u32) -> (u32, BTreeMap<String, u32>, Vec<String>) {
    sample_handler_window(layer, caps, unit, n, SAMPLE_WINDOW)
}

/// [`Self::sample_handler_with`] with an explicit timer window, so a report can re-check a
/// handler at the length checkpoint 32 used.
pub(super) fn sample_handler_window(layer: &SpellLayer, caps: Caps, unit: &str, n: u32, window: f64) -> (u32, BTreeMap<String, u32>, Vec<String>) {
    // FOUNDATION checkpoint 29: the clamp each row's `SetUnitAbilityLevel` uses comes from
    // `war3map.w3a` (`A04M` 76, `A04N` 11, `A04O` 11, `A04P` 41, `A04Q` 41, `A04R` 26, `A11S` 46) rather than a literal here, so the
    // sample and the episode clamp alike.
    let max_level = layer.body_ability_levels.clone();
    let mut clean = 0;
    let mut rolled = BTreeMap::new();
    let mut errors = Vec::new();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    // Both targets, each with the army's mana at its initial value and at its maximum (the
    // episode regenerates mana between attacks, so a handler's full-mana branch must be seen).
    for (on_stage, full) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut units = sample_world(layer, unit, on_stage);
        if full {
            for u in units.iter_mut().filter(|u| matches!(u.body, Body::Army(_))) {
                if let Some((_, max)) = u.mana {
                    u.mana = Some((max, max));
                }
            }
        }
        let target = if on_stage { Body::Stage } else { Body::Lane(0) };
        let mut vm = (*layer.init).clone();
        for i in 0..n {
            let mut oi = 1 + (i as i32).wrapping_mul(7_919_123).rem_euclid(2_000_000_000);
            let now = f64::from(i) * 40.0;
            let d = layer.on_attack_with(caps, &mut vm, &units, target, &max_level, &mut oi, now, &mut rng);
            let mut ok = d.unsupported.is_none() && d.error.is_none();
            if let Some(u) = d.unsupported {
                *rolled.entry(u).or_insert(0) += 1;
            }
            if let Some(e) = d.error {
                errors.push(e);
            }
            let mut tt = now;
            // FOUNDATION checkpoint 33: the timer window is six seconds of game time, and it runs
            // only while the dispatch is still clean.
            //
            // The window was 30 s through checkpoint 32. That was affordable while a machine died
            // at its first unmodelled native; the null-location answer of this checkpoint lets
            // machines run to their own end, and a stage cadence of 0.02-0.05 s then costs up to
            // 1,500 callbacks per dispatch - 400 dispatches per handler, 272 handlers, two
            // columns, which put the sample over half an hour. Six seconds still spans every
            // stage the map's machines have (a 2 s channel plus its impact plus the aftermath),
            // and a dispatch that rolls back stops the pump at once, so the set a handler is
            // judged on is unchanged: a handler counted clean here is one whose whole readable
            // path completed in every sampled dispatch. What the shorter window can no longer see
            // is a rollback that would only be reached after six seconds, so the newly-clean
            // handlers were re-sampled at 30 s as well (see the checkpoint-33 note).
            while ok && tt < now + window && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(caps, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                for u in td.rolled_back {
                    ok = false;
                    *rolled.entry(format!("timer:{u}")).or_insert(0) += 1;
                }
                if let Some(e) = td.error {
                    ok = false;
                    errors.push(format!("timer: {e}"));
                }
            }
            if ok {
                clean += 1;
            }
        }
    }
    (clean, rolled, errors)
}

/// Coverage report: `cargo test -p or-ordr-core --lib spell_coverage -- --ignored --nocapture`.
#[test]
#[ignore]
fn spell_coverage_report() {
    let layer = layer_for_tests();
    for h in layer.handlers.values() {
        let (clean, rolled, errors) = sample_handler(layer, &h.unit, 100);
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCOV\t{}\t{}\t{}\t{}\t{}\t{}", h.unit, h.name, clean, rolled.join(";"), errors.len(), errors.first().cloned().unwrap_or_default());
    }
}

/// Batch 1 is the set of handlers whose every reachable world native is modelled.
#[test]
fn batch_one_ports_exactly_the_fully_modelled_handlers() {
    let layer = layer_for_tests();
    let ported: Vec<&str> = layer.handlers.values().filter(|h| h.ported()).map(|h| h.unit.as_str()).collect();
    for h in layer.handlers.values().filter(|h| h.ported()) {
        assert!(h.world.iter().all(|n| WORLD_NATIVES.contains(&n.as_str())), "{} {:?}", h.unit, h.world);
    }
    let why: Vec<(&str, &Vec<String>)> = layer.handlers.values().filter(|h| !h.ported()).map(|h| (h.unit.as_str(), &h.missing)).collect();
    let _ = why;
    // Checkpoint 16 (timers, alliances, GetRandomReal, group enumeration, unit state) widens
    // the static set from 20 to 28; checkpoint 17 (dummy orders, `h0F5`/`h0C5` inert) to 32.
    assert_eq!(
        ported,
        [
            "H09C", "h00W", "h013", "h01L", "h01S", "h01W", "h025", "h026", "h028", "h02H",
            "h02I", "h02K", "h02L", "h02R", "h034", "h03H", "h03I", "h03K", "h03U", "h045",
            "h04H", "h055", "h05H", "h05J", "h06N", "h073", "h07G", "h07N", "h086", "h08H", "h0A7",
            "h0BJ", "h0CA"
        ]
    );
    // `OYo` creates `e00K`, whose own `uabi` adds `A089`: an unmodelled dummy ability.
    assert!(!layer.handlers["h00P"].ported());
    assert!(!layer.handlers["h014"].ported(), "XMt adds A08O to an h0F5 dummy");
    assert!(layer.handlers["h02K"].ported(), "ybt's GetRandomReal is modelled");
}

/// FOUNDATION checkpoint 17: targets allowed per Hive thread 370653 (AND across categories,
/// OR within one, defaults when a category is empty), read from the caster owner's side.
#[test]
fn targets_allowed_follow_the_categorised_flags() {
    let unit = |owner: i32, classes: &[&str]| WorldUnit {
        body: Body::Army(1),
        key: 1,
        type_id: 0,
        owner,
        x: 0.0,
        y: 0.0,
        facing: 0.0,
        life: 1.0,
        max_life: 1.0,
        life_known: true,
        abilities: BTreeMap::new().into(),
        classes: classes.iter().map(|c| (*c).to_owned()).collect(),
        mana: None,
        buffs: BTreeMap::new(),
        hero: None,
        user_data: 0,
        order: None,
        order_target: None,
        move_speed: None,
        acquire_range: None,
        prop_window: None,
        prop_window_default: None,
        armor: None,
    };
    let words = |s: &str| s.split(',').map(str::to_owned).collect::<Vec<_>>();
    let a096 = words("air,invulnerable,organic,self,neutral,ground,friend,player");
    // An allied, invulnerable, organic ground unit passes; a vulnerable one does not
    // (`invulnerable` alone replaces the `vulnerable` default).
    assert_eq!(targets_allow(&a096, 4, &unit(0, &["targ:ground", "invulnerable"]), true, true), Ok(true));
    assert_eq!(targets_allow(&a096, 4, &unit(0, &["targ:ground"]), true, true), Ok(false));
    // An enemy fails the alliance category; a mechanical body fails `organic`.
    assert_eq!(targets_allow(&a096, 4, &unit(6, &["targ:ground", "invulnerable"]), false, true), Ok(false));
    assert_eq!(targets_allow(&a096, 4, &unit(0, &["targ:ground", "invulnerable", "mechanical"]), true, true), Ok(false));
    // Base `Awfb`: an enemy organic ground unit, alive; not a structure, not a dead one.
    let awfb = words("air,ground,organic,enemy,neutral");
    assert_eq!(targets_allow(&awfb, 4, &unit(6, &["targ:ground"]), false, true), Ok(true));
    assert_eq!(targets_allow(&awfb, 4, &unit(6, &["targ:structure"]), false, true), Ok(false));
    assert_eq!(targets_allow(&awfb, 4, &unit(6, &["targ:ground"]), false, false), Ok(false));
    // No targeted-as class, or an unknown word, is unmodelled.
    assert!(targets_allow(&awfb, 4, &unit(6, &[]), false, true).is_err());
    assert!(targets_allow(&words("ground,frobnicate"), 4, &unit(6, &["targ:ground"]), false, true).is_err());
}

/// FOUNDATION checkpoint 20, order ids: the encoding has to be injective, because that is the
/// only property the script can observe.
///
/// common.j gives `OrderId` an engine-table value (`OrderId("humanbuild") == 851995`), and the
/// port has no such table. Every use in this map is an equality test against another
/// `OrderId(...)` or against `GetIssuedOrderId()` (`:5233`), so two different order strings
/// must never read the same id, and no name may fold to 0 and match every unmatched order.
#[test]
fn order_ids_never_merge_two_different_orders() {
    let strings = [
        "attack",
        "attackground",
        "slow",
        "stop",
        "smart",
        "move",
        "holdposition",
        "patrol",
        "bloodlust",
        "frostarmor",
        "firebolt",
        "dreadlordinferno",
    ];
    for (index, first) in strings.iter().enumerate() {
        assert_ne!(order_id(first), 0, "{first} must have an id");
        for second in &strings[index + 1..] {
            assert_ne!(
                order_id(first),
                order_id(*second),
                "{first} and {second} read the same order id"
            );
        }
    }
    // The six generic orders come from the registered engine source, not from a hash.
    // `docs/engine-external-evidence.md` `engine-external:jassdoc-order-ids`.
    for (order, id) in [
        ("stop", 851_972),
        ("holdposition", 851_993),
        ("move", 851_986),
        ("smart", 851_971),
        ("patrol", 851_990),
        ("attack", 851_983),
    ] {
        assert_eq!(order_id(order), id, "{order} must keep the engine's id");
    }
    // `UnitId` keeps the rawcode encoding (`UnitId2String(FourCC("hfoo"))` in common.j), so
    // a four-byte name is its rawcode and anything shorter has no unit id at all.
    assert_eq!(unit_id("hfoo"), type_id("hfoo"));
    assert_eq!(unit_id("slow"), type_id("slow"), "`slow` is four bytes");
    assert_eq!(unit_id("use"), 0, "three bytes is shorter than a rawcode");
    // Blizzard.j `String2OrderIdBJ` only reaches the unit-id step when the order id is 0.
    assert_eq!(string2_order_id("slow"), order_id("slow"));
    assert_eq!(string2_order_id("hfoo"), order_id("hfoo"));
}

/// `main` is the map's initialisation, and common.j marks `OrderId` there: "Do not use this in a
/// global initialisation (map init) as it returns 0 there".
#[test]
fn the_order_natives_answer_zero_during_map_init() {
    let mut host = InitHost { natives: BTreeMap::new() };
    let prog = Program::parse(&[("test", "globals\n    integer i\nendglobals\n")]).expect("program");
    let mut vm = VmState::new(&prog);
    let mut ex = Exec { prog: &prog };
    let who = Value::Str(Arc::from("attack"));
    for native in ["OrderId", "String2OrderIdBJ"] {
        let value = host
            .native(&mut ex, &mut vm, native, &[who.clone()])
            .expect("permissive host");
        assert_eq!(value, Value::Int(0), "{native} at init");
    }
    let text = host
        .native(&mut ex, &mut vm, "OrderId2String", &[Value::Int(851_983)])
        .expect("permissive host");
    assert_eq!(text, Value::Str(Arc::from("")), "OrderId2String at init");
}

/// FOUNDATION checkpoint 17: the castable dummy abilities read from `war3map.w3a`, with the
/// CASC base filling what the map leaves alone (`A04K` keeps the base `Dur` 2).
#[test]
fn dummy_cast_specs_come_from_the_map_data() {
    let layer = layer_for_tests();
    let a0f1 = &layer.casts[&type_id("A0F1")];
    assert_eq!((a0f1.kind, a0f1.order.as_str()), (CastKind::Bloodlust, "bloodlust"));
    let l = &a0f1.levels[0];
    assert_eq!((l.data_a, l.data_b, l.dur, l.cost, l.range, l.buff), (4.0, 0.0, 3.0, 0.0, 9999.0, type_id("B02H")));
    let a04k = &layer.casts[&type_id("A04K")];
    assert_eq!((a04k.kind, a04k.missile_speed), (CastKind::Firebolt, Some(99999.0)));
    assert_eq!((a04k.levels[0].data_a, a04k.levels[0].dur, a04k.levels[0].hero_dur), (0.0, 2.0, 1.0));
    assert_eq!(a04k.levels[0].targets, ["air", "ground", "organic", "enemy", "neutral"]);
    let a148 = &layer.casts[&type_id("A148")];
    assert_eq!((a148.kind, a148.levels.len(), a148.levels[0].data_a, a148.levels[0].data_b), (CastKind::FrostArmor, 1, 3.5, 0.0));
    // FOUNDATION checkpoint 55: `A069` is an `ANst` row, which the port casts now - a stampede whose
    // `Nst3` is 0, i.e. a cast that changes no number - and `A0GF` is an `AOae` row, still not a
    // castable base.
    let a069 = &layer.casts[&type_id("A069")];
    assert_eq!((a069.kind, a069.order.as_str(), a069.levels[0].data_a), (CastKind::Stampede, "stampede", 0.0));
    assert_eq!(a069.levels[0].targets, ["structure", "air", "debris", "enemies", "neutral", "ground"]);
    assert!(!layer.casts.contains_key(&type_id("A0GF")));
}

/// The undo journal restores every write of a rolled-back dispatch: handles, hashtable
/// entries and the free list.
#[test]
fn a_rolled_back_journal_leaves_the_interpreter_untouched() {
    let layer = layer_for_tests();
    let mut vm = (*layer.init).clone();
    let (handles, tables, free) = (vm.handles.len(), vm.tables.len(), vm.free.clone());
    let key = (1u32 | crate::jass_vm::TABLE_STORE_HANDLE, 7, 9);
    vm.begin();
    let h = vm.alloc(HandleObj::Location(1.0, 2.0));
    vm.table_insert(key, Value::Handle(h));
    vm.release(h);
    vm.rollback();
    assert_eq!((vm.handles.len(), vm.tables.len(), vm.free.clone()), (handles, tables, free));
    assert!(!vm.tables.contains_key(&key));
}

/// A hashtable keeps integer, real, boolean, string and handle values apart; every handle
/// type shares one store.
#[test]
fn hashtable_stores_are_separate_per_value_kind() {
    use crate::jass_vm::table_store;
    let stores: Vec<u32> = ["SaveInteger", "LoadReal", "HaveSavedBoolean", "SaveStr", "HaveSavedString", "LoadUnitHandle", "SaveBooleanExprHandle", "RemoveSavedHandle"]
        .iter()
        .map(|n| table_store(n) >> 28)
        .collect();
    assert_eq!(stores, [0, 1, 2, 3, 3, 4, 4, 4]);
}

/// `main`'s `SetPlayerAlliance` calls leave the army (`Player(0)`) an enemy of the lane
/// (`Player(6)`) and the stage (`Player(5)`), which `IsUnitEnemy` filters read.
#[test]
fn main_leaves_the_army_an_enemy_of_the_lane_and_the_stage() {
    let layer = layer_for_tests();
    assert!(layer.init.is_ally(0, 0));
    assert!(!layer.init.is_ally(0, 5) && !layer.init.is_ally(0, 6));
    // `config` teams (`:84135`-) then `koo` at 0.02 s: the dummy owner `Player(4)` treats the
    // user as an ally and the lane/stage owners as enemies; 5 and 6 stay allied.
    assert!(layer.init.is_ally(4, 0));
    assert!(!layer.init.is_ally(4, 5) && !layer.init.is_ally(4, 6) && !layer.init.is_ally(6, 4));
    assert!(layer.init.is_ally(5, 6) && layer.init.is_ally(6, 5));
}

/// Army life and mana pools: non-hero types only (an upper-case rawcode is a hero to the
/// engine); `h02U` counts attacks in its life (40 max, 0.5/s `always` regeneration).
#[test]
fn army_life_and_mana_pools_follow_the_unit_data() {
    let map = MapData::global().expect("map");
    assert_eq!(map.spell_life("h02U"), Some((40.0, 0.5)));
    // FOUNDATION checkpoint 18: heroes too (this map's StrHitPointBonus/StrRegenBonus/IntManaBonus are 0):
    // H08E own uhpm 40 / uhpr 0.5 (uhrt from parent hrif: always); H09B own umpm 140, umpi/umpr from hrif (0).
    assert_eq!(map.spell_life("H08E"), Some((40.0, 0.5)));
    assert_eq!(map.spell_mana("H09B"), Some((0.0, 140.0, 0.0)));
    assert_eq!(map.spell_mana("H05N"), Some((0.0, 135.0, 0.0)), "Hvwd parent, own umpi/umpm/umpr");
    assert_eq!(map.spell_life("H05N"), Some((100.0, 0.25)), "Hvwd base life");
}

/// Checkpoint 16 dynamic gating: every handler dispatches, and a path that reaches an
/// unmodelled native is rolled back. Sampled over 100 attacks on a lane row and 100 on the
/// stage, each with the army's mana at its initial value and at its maximum (timers run 30 s\r
/// after each), exactly these handlers never roll back, and no handler
/// raises a runtime fault.
#[test]
fn sampled_dispatch_is_clean_for_exactly_these_handlers() {
    let layer = layer_for_tests();
    let mut clean = Vec::new();
    for h in layer.handlers.values() {
        let (ok, _, errors) = sample_handler(layer, &h.unit, 100);
        assert!(errors.is_empty(), "{} {:?}", h.unit, errors.first());
        if ok == 400 {
            clean.push(h.unit.as_str());
        }
    }
    assert_eq!(clean, SAMPLED_CLEAN);
    for h in layer.handlers.values().filter(|h| h.ported()) {
        assert!(layer.enabled(&h.unit), "{}", h.unit);
    }
}

/// A [`WorldHost`] over a fixed world, for the checkpoint-22 unit tests. The caller keeps
/// `unit_types` and `max_level` alive so the borrows can be made.
fn world_host<'a>(
    layer: &'a SpellLayer,
    units: &'a [WorldUnit],
    unit_types: &'a BTreeMap<i32, &'static str>,
    max_level: &'a BTreeMap<i32, i32>,
    rng: &'a mut dyn FnMut() -> f64,
    caps: Caps,
) -> WorldHost<'a> {
    WorldHost {
        units,
        max_level,
        effects: Vec::new(),
        dropped_army_hits: 0,
        unit_types,
        inert: &layer.inert_types,
        rng,
        mana_set: BTreeMap::new(),
        life_set: BTreeMap::new(),
        casts: &layer.casts,
        kits: &layer.dummy_kits,
        morphs: &layer.morphs,
        forms: &layer.forms,
        buff_set: BTreeMap::new(),
        prop_window_set: BTreeMap::new(), facing_set: BTreeMap::new(),
        caps,
        stage_index: None,
        order_names: &layer.order_names,
        berserks: &layer.berserks,
        bashes: &layer.bashes,
        orbs: &layer.orbs,
        phoenix_fires: &layer.phoenix_fires,
        auras: &layer.auras, self_auras: &layer.self_auras,
        collisions: &layer.collisions,
        speeds: &layer.speeds,
        order_only_kits: &layer.order_only_kits,
        noop_kits: &layer.noop_kits,
        order_only_rows: &layer.order_only_rows,
        upgrades: &layer.upgrades,
        armed: &layer.armed,
        armed_ordered: BTreeSet::new(),
    }
}

/// FOUNDATION checkpoint 22: `SAMPLED_CLEAN` is measured under the configuration the layer
/// dispatches with, the extended static set only adds natives, and the pinned configuration still
/// exists as the default (so a revert is one line).
#[test]
fn the_layer_dispatches_under_the_caps_the_sample_uses() {
    let layer = layer_for_tests();
    assert_eq!(layer.caps, LAYER_CAPS, "the episode dispatches under LAYER_CAPS");
    assert_eq!(Caps::default(), Caps::PINNED, "the pinned configuration is the conservative default");
    // FOUNDATION checkpoint 54: the layer dispatches under the checkpoint-54 set, whose two new
    // fields are the friendly attack-speed aura and the two regeneration auras - both read where the
    // port prices a body's swing or its pool, neither of which changes a dispatch's **answer**, so
    // the 400-dispatch sample is unchanged (`SAMPLED_CLEAN` 259, same order).
    assert_eq!(LAYER_CAPS, Caps::CP55);
    let ext = world_natives_cp24();
    let mut unique = ext.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ext.len(), "world_natives_cp24 repeats a name");
    for name in WORLD_NATIVES.iter().chain(CP22_NATIVES.iter()).chain(CP23_NATIVES.iter()).chain(CP24_NATIVES.iter()) {
        assert!(ext.contains(name), "{name} is missing from the extended set");
    }
    for name in world_natives_cp23() {
        assert!(ext.contains(&name), "{name} is missing from the checkpoint-24 set");
    }
    // FOUNDATION checkpoint 25: the same for the order-id set, one link further out.
    let cp25 = world_natives_cp25();
    let mut cp25_unique = cp25.clone();
    cp25_unique.sort_unstable();
    cp25_unique.dedup();
    assert_eq!(cp25_unique.len(), cp25.len(), "world_natives_cp25 repeats a name");
    for name in world_natives_cp24() {
        assert!(cp25.contains(&name), "{name} is missing from the checkpoint-25 set");
    }
    for name in CP25_NATIVES {
        assert!(cp25.contains(name), "{name} is missing from the checkpoint-25 set");
    }
    // FOUNDATION checkpoint 26: the acquisition-range name, one link further out still.
    let cp26 = world_natives_cp26();
    let mut cp26_unique = cp26.clone();
    cp26_unique.sort_unstable();
    cp26_unique.dedup();
    assert_eq!(cp26_unique.len(), cp26.len(), "world_natives_cp26 repeats a name");
    for name in world_natives_cp25() {
        assert!(cp26.contains(&name), "{name} is missing from the checkpoint-26 set");
    }
    for name in CP26_NATIVES {
        assert!(cp26.contains(name), "{name} is missing from the checkpoint-26 set");
    }
    for h in layer.handlers.values() {
        assert!(!h.ported() || h.ported_cp22(), "{} {:?}", h.unit, h.missing_cp22);
        assert!(!h.ported_cp22() || h.ported_cp23(), "{} {:?}", h.unit, h.missing_cp23);
        assert!(!h.ported_cp23() || h.ported_cp24(), "{} {:?}", h.unit, h.missing_cp24);
        assert!(!h.ported_cp24() || h.ported_cp25(), "{} {:?}", h.unit, h.missing_cp25);
        assert!(!h.ported_cp25() || h.ported_cp26(), "{} {:?}", h.unit, h.missing_cp26);
    }
    // FOUNDATION checkpoint 27: no new native name (the metamorphosis cast rides
    // `IssueImmediateOrder` and `IssueImmediateOrderById`, both already listed), so the chain's
    // last link is the same name set as checkpoint 26.
    let cp27 = world_natives_cp27();
    assert_eq!(cp27, cp26, "checkpoint 27 adds no native name");
    for name in CP27_NATIVES {
        assert!(cp27.contains(name), "{name} is missing from the checkpoint-27 set");
    }
    // FOUNDATION checkpoint 28: the prop-window pair, one link further out.
    let cp28 = world_natives_cp28();
    let mut cp28_unique = cp28.clone();
    cp28_unique.sort_unstable();
    cp28_unique.dedup();
    assert_eq!(cp28_unique.len(), cp28.len(), "world_natives_cp28 repeats a name");
    for name in world_natives_cp27() {
        assert!(cp28.contains(&name), "{name} is missing from the checkpoint-28 set");
    }
    for name in CP28_NATIVES {
        assert!(cp28.contains(name), "{name} is missing from the checkpoint-28 set");
    }
    // FOUNDATION checkpoint 29: the default-value pair. Its other two answers (`A04P`/`A04R`/
    // `A11S` writes and a body's pause) add no name: `UnitAddAbility`/`SetUnitAbilityLevel` are in
    // `WORLD_NATIVES` and `PauseUnit`/`BlzPauseUnitEx` in `CP23_NATIVES`.
    let cp29 = world_natives_cp29();
    let mut cp29_unique = cp29.clone();
    cp29_unique.sort_unstable();
    cp29_unique.dedup();
    assert_eq!(cp29_unique.len(), cp29.len(), "world_natives_cp29 repeats a name");
    for name in world_natives_cp28() {
        assert!(cp29.contains(&name), "{name} is missing from the checkpoint-29 set");
    }
    for name in CP29_NATIVES {
        assert!(cp29.contains(name), "{name} is missing from the checkpoint-29 set");
    }
    // FOUNDATION checkpoint 30: the two level natives, one link further out. Its `AUin` answer
    // adds no name (`IssuePointOrder`/`IssuePointOrderLoc` are already in `WORLD_NATIVES`).
    let cp30 = world_natives_cp30();
    let mut cp30_unique = cp30.clone();
    cp30_unique.sort_unstable();
    cp30_unique.dedup();
    assert_eq!(cp30_unique.len(), cp30.len(), "world_natives_cp30 repeats a name");
    for name in world_natives_cp29() {
        assert!(cp30.contains(&name), "{name} is missing from the checkpoint-30 set");
    }
    for name in CP30_NATIVES {
        assert!(cp30.contains(name), "{name} is missing from the checkpoint-30 set");
    }
    // FOUNDATION checkpoint 31 added no name; checkpoint 32 adds `IsUnitInRangeLoc`, and its
    // other two answers widen natives already listed.
    let cp32 = world_natives_cp32();
    let mut cp32_unique = cp32.clone();
    cp32_unique.sort_unstable();
    cp32_unique.dedup();
    assert_eq!(cp32_unique.len(), cp32.len(), "world_natives_cp32 repeats a name");
    for name in world_natives_cp30() {
        assert!(cp32.contains(&name), "{name} is missing from the checkpoint-32 set");
    }
    for name in CP32_NATIVES {
        assert!(cp32.contains(name), "{name} is missing from the checkpoint-32 set");
    }
    assert!(!WORLD_NATIVES.contains(&"IsUnitInRangeLoc"), "checkpoint 32 answers it behind its cap, not in the pinned set");
    // FOUNDATION checkpoint 33: the player-state pair, one link further out. Its other answer
    // (`UnitAddAbility` of an order-only row on a dummy) widens a native already listed.
    let cp33 = world_natives_cp33();
    let mut cp33_unique = cp33.clone();
    cp33_unique.sort_unstable();
    cp33_unique.dedup();
    assert_eq!(cp33_unique.len(), cp33.len(), "world_natives_cp33 repeats a name");
    for name in world_natives_cp32() {
        assert!(cp33.contains(&name), "{name} is missing from the checkpoint-33 set");
    }
    for name in CP33_NATIVES {
        assert!(cp33.contains(name), "{name} is missing from the checkpoint-33 set");
    }
    assert!(!WORLD_NATIVES.contains(&"GetPlayerState"), "checkpoint 33 answers it behind its cap");
    assert!(!WORLD_NATIVES.contains(&"SetPlayerState"), "checkpoint 33 answers it behind its cap");
    // FOUNDATION checkpoint 34: the item-charges pair and the dummy speed write, one link
    // further out. Its other two answers widen natives already listed (`GetUnitMoveSpeed`,
    // `CreateUnit*`).
    let cp34 = world_natives_cp34();
    let mut cp34_unique = cp34.clone();
    cp34_unique.sort_unstable();
    cp34_unique.dedup();
    assert_eq!(cp34_unique.len(), cp34.len(), "world_natives_cp34 repeats a name");
    for name in world_natives_cp33() {
        assert!(cp34.contains(&name), "{name} is missing from the checkpoint-34 set");
    }
    for name in CP34_NATIVES {
        assert!(cp34.contains(name), "{name} is missing from the checkpoint-34 set");
    }
    assert!(!WORLD_NATIVES.contains(&"GetItemCharges"), "checkpoint 34 answers it behind its cap");
    assert!(!WORLD_NATIVES.contains(&"SetItemCharges"), "checkpoint 34 answers it behind its cap");
    assert!(!WORLD_NATIVES.contains(&"SetUnitMoveSpeed"), "checkpoint 34 answers it behind its cap");
    // FOUNDATION checkpoint 35: the same for the tech pair and its write, one link further out.
    let cp35 = world_natives_cp35();
    let mut cp35_unique = cp35.clone();
    cp35_unique.sort_unstable();
    cp35_unique.dedup();
    assert_eq!(cp35_unique.len(), cp35.len(), "world_natives_cp35 repeats a name");
    for name in world_natives_cp34() {
        assert!(cp35.contains(&name), "{name} is missing from the checkpoint-35 set");
    }
    for name in CP35_NATIVES {
        assert!(cp35.contains(name), "{name} is missing from the checkpoint-35 set");
        assert!(!WORLD_NATIVES.contains(name), "checkpoint 35 answers it behind its cap");
    }
    // FOUNDATION checkpoint 39: the by-id location order, one link further out.
    let cp39 = world_natives_cp39();
    let mut cp39_unique = cp39.clone();
    cp39_unique.sort_unstable();
    cp39_unique.dedup();
    assert_eq!(cp39_unique.len(), cp39.len(), "world_natives_cp39 repeats a name");
    for name in world_natives_cp38() {
        assert!(cp39.contains(&name), "{name} is missing from the checkpoint-39 set");
    }
    for name in CP39_NATIVES {
        assert!(cp39.contains(name), "{name} is missing from the checkpoint-39 set");
        assert!(!WORLD_NATIVES.contains(name), "checkpoint 39 answers it behind its cap");
    }
    let pinned: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported()).map(|h| h.unit.as_str()).collect();
    let extended: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported_cp22()).map(|h| h.unit.as_str()).collect();
    let widest: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported_cp23()).map(|h| h.unit.as_str()).collect();
    let latest: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported_cp24()).map(|h| h.unit.as_str()).collect();
    let order: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported_cp25()).map(|h| h.unit.as_str()).collect();
    assert!(pinned.is_subset(&extended) && extended.is_subset(&widest) && widest.is_subset(&latest));
    assert!(latest.is_subset(&order), "the order-id set is the widest of the chain");
    let widest: BTreeSet<&str> = layer.handlers.values().filter(|h| h.ported_cp26()).map(|h| h.unit.as_str()).collect();
    assert!(order.is_subset(&widest), "the checkpoint-26 set is the widest of the chain");
}

/// FOUNDATION checkpoint 22: under the pinned caps every checkpoint-22 answer stays shut, which
/// is what keeps the 400-dispatch sample where it was measured. The two natives that predate
/// checkpoint 22 (`SetUnitUserData`, `GetUnitCurrentOrder`) keep their pinned answers.
#[test]
fn the_checkpoint_22_natives_are_unanswered_under_the_pinned_caps() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::PINNED);
    let mut ex = Exec { prog: &layer.prog };
    for name in CP22_NATIVES {
        let answer = host.native(&mut ex, &mut vm, name, &[]);
        match answer {
            // `SetUnitUserData` predates checkpoint 22 with a dummy-only answer, and with no
            // unit argument it answers without touching one. Every other name stays unmodelled
            // under the pinned caps, `GetUnitCurrentOrder` included (it had no pinned answer at
            // all).
            Ok(_) if *name == "SetUnitUserData" => {}
            Ok(value) => panic!("{name} answered {value:?} under the pinned caps"),
            Err(VmError::Unsupported(reached)) => assert_eq!(reached, *name),
            Err(e) => panic!("{name} faulted under the pinned caps: {e}"),
        }
    }
}

/// FOUNDATION checkpoint 25: the order-id family answers under `Caps::CP25` and stays shut under
/// the pinned caps, which is what keeps the 400-dispatch sample where checkpoint 24 measured it.
/// The *values* are checkpoint 21's encoding (`order_ids_never_merge_two_different_orders`), so
/// this pins the runtime arm: before this batch the natives were in [`WORLD_NATIVES`] with no arm
/// and every dispatch that reached one rolled back.
#[test]
fn the_order_id_natives_answer_only_under_the_checkpoint_25_caps() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let text = |s: &str| Value::Str(Arc::from(s));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP25);
    // `OrderId` (common.j :1749): the engine's table where `engine-external:jassdoc-order-ids`
    // registers the order, and the checkpoint-21 encoding everywhere else.
    assert_eq!(host.native(&mut ex, &mut vm, "OrderId", &[text("attack")]).expect("OrderId"), Value::Int(851_983));
    assert_eq!(host.native(&mut ex, &mut vm, "OrderId", &[text("bloodlust")]).expect("OrderId"), Value::Int(order_id("bloodlust")));
    assert_eq!(host.native(&mut ex, &mut vm, "UnitId", &[text("hfoo")]).expect("UnitId"), Value::Int(type_id("hfoo")));
    // `String2OrderIdBJ` (Blizzard.j :7636-7653) is the order id first; the checkpoint-21
    // encoding never answers 0, so the unit-id step stays the documented fallback rather than a
    // live one (`String2OrderIdBJ("hfoo")` is `OrderId("hfoo")` here, not `UnitId("hfoo")`).
    assert_eq!(host.native(&mut ex, &mut vm, "String2OrderIdBJ", &[text("stop")]).expect("String2OrderIdBJ"), Value::Int(851_972));
    assert_eq!(host.native(&mut ex, &mut vm, "String2OrderIdBJ", &[text("hfoo")]).expect("String2OrderIdBJ"), Value::Int(string2_order_id("hfoo")));
    // common.j :1772 / :1790: after the map is loaded both `*2String` natives are documented to
    // return null, and `OrderId2String` returns the empty string for an id with no text form.
    assert_eq!(host.native(&mut ex, &mut vm, "OrderId2String", &[Value::Int(851_983)]).expect("OrderId2String"), text(""));
    assert_eq!(host.native(&mut ex, &mut vm, "UnitId2String", &[Value::Int(type_id("hfoo"))]).expect("UnitId2String"), text(""));
    // The by-id forms decode an id the port itself handed out; `attack` is a registered engine
    // order with no point form the port models, so the call answers the way its string
    // counterpart does with no caster: false. (Since FOUNDATION checkpoint 30 the point form is
    // routed as its string counterpart - the map's `dreadlordinferno` casts are all
    // `IssuePointOrderById` - where checkpoints 25-29 refused it outright.)
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderById", &[Value::Null, Value::Int(851_983)]).expect("IssuePointOrderById"),
        Value::Bool(false)
    );
    // FOUNDATION checkpoint 27 routes the immediate form as its string counterpart (a world body
    // answers `metamorphosis` and `holdposition`), so with no caster it answers the way
    // `IssueImmediateOrder` does: no unit, no order, false.
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrderById", &[Value::Null, Value::Int(851_983)]).expect("IssueImmediateOrderById"),
        Value::Bool(false)
    );
    // The script's own literals decode too, so an `OrderId("frostarmor")` the map passes to the
    // by-id form names the ability the port models (the sample's remaining by-id rollbacks are
    // exactly `frostarmor` and `bloodlust`).
    assert_eq!(layer.order_names.get(&order_id("frostarmor")).map(String::as_str), Some("frostarmor"));
    assert_eq!(layer.order_names.get(&order_id("bloodlust")).map(String::as_str), Some("bloodlust"));
    // The six engine orders come from the registered table, not from a literal.
    assert_eq!(layer.order_names.get(&851_983).map(String::as_str), Some("attack"));
    // An id the map never writes is not decoded, so the by-id form refuses it.
    assert!(layer.order_names.get(&12345).is_none());
    match host.native(&mut ex, &mut vm, "IssueTargetOrderById", &[Value::Null, Value::Int(12345)]) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("IssueTargetOrderById of an unwritten id: {other:?}"),
    }
    // A registered id with a null caster answers the way the string form does (no unit, no cast).
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrderById", &[Value::Null, Value::Int(851_983)]).expect("by id"),
        Value::Bool(false)
    );
    let mut pinned = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::PINNED);
    for name in CP25_NATIVES {
        match pinned.native(&mut ex, &mut vm, name, &[]) {
            Err(VmError::Unsupported(reached)) => assert_eq!(reached, *name),
            other => panic!("{name} under the pinned caps: {other:?}"),
        }
    }
}

/// FOUNDATION checkpoint 26: a world body answers its current order and the script's
/// `holdposition` is recorded, and both stay shut under the checkpoint-25 caps (which is what
/// keeps the 400-dispatch sample where checkpoint 25 measured it).
///
/// The value 0 for the attacker is not a placeholder: the port issues no attack order to a
/// body, and the engine answers 0 for an attack made on acquisition
/// (`engine-external:hive-getunitcurrentorder`, whose own test prints
/// `GetUnitCurrentOrder(GetAttacker())` inside `EVENT_PLAYER_UNIT_ATTACKED`).
#[test]
fn a_body_answers_the_order_the_script_wrote_and_nothing_else() {
    let layer = layer_for_tests();
    let mut units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
    let mut ex = Exec { prog: &layer.prog };
    let hold = Value::Str(Arc::from("holdposition"));
    {
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP26);
        // The attacker holds no order the port could report, so it answers 0.
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitCurrentOrder", &[Value::Handle(army)]).expect("order"), Value::Int(0));
        // `fPt` (:5224) then issues `holdposition`; the order is recorded for the body.
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), hold.clone()]).expect("holdposition"),
            Value::Bool(true)
        );
        assert_eq!(host.effects, [Effect::Order { target: Body::Army(1), key: body_key(Body::Army(1)), id: 851_993, goal: None }]);
        // A lane row walks under the lane model, so an order to it is not claimed.
        for (name, args) in [
            ("GetUnitCurrentOrder", vec![Value::Handle(lane)]),
            ("IssueImmediateOrder", vec![Value::Handle(lane), hold.clone()]),
        ] {
            match host.native(&mut ex, &mut vm, name, &args) {
                Err(VmError::Unsupported(_)) => {}
                other => panic!("{name} on a lane row: {other:?}"),
            }
        }
        // The stage never moves, so "no order" is the whole claim it makes.
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitCurrentOrder", &[Value::Handle(stage)]).expect("stage order"), Value::Int(0));
        // Every other order form on a body is still unmodelled: the reachable `attack` branch of
        // `fPt` would need a per-body chase the port does not have.
        match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[Value::Handle(army), Value::Str(Arc::from("attack")), Value::Handle(lane)]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("attack order to a body: {other:?}"),
        }
    }
    // An army body the episode is walking under the player's own order answers nothing: the
    // engine would report that order's id, and the port does not hold it.
    units[0].order = None;
    {
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP26);
        match host.native(&mut ex, &mut vm, "GetUnitCurrentOrder", &[Value::Handle(army)]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("order of a moved body: {other:?}"),
        }
    }
    // Under the checkpoint-25 caps a body's order stays unmodelled, which is what keeps the
    // pinned sample where it was measured.
    units[0].order = Some(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP25);
    for (name, args) in [
        ("GetUnitCurrentOrder", vec![Value::Handle(army)]),
        ("IssueImmediateOrder", vec![Value::Handle(army), hold]),
    ] {
        match host.native(&mut ex, &mut vm, name, &args) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("{name} under the checkpoint-25 caps: {other:?}"),
        }
    }
}

/// FOUNDATION checkpoint 27: a world body answers `metamorphosis` with the `AEme` row its own
/// abilities carry, and the cast is a **type swap** - the other form of that row's pair, for the
/// row's `ahdu` seconds (4.0 on `A0ON`), with the row's mana cost paid.
///
/// `H091` is the `Eme1` side of `A0ON@1` and `H0B6` the `Emeu` side (both carry the row, which is
/// why the map's own table `Co` :85544-:85550 and `Zco` :13080-:13106 is a symmetric pair). A
/// second cast from the form swaps back, and the VM's own unit carries the swap so a read later
/// in the same dispatch - `xPF`'s `GetUnitTypeId(BcF)` at :76821, say - sees the form.
#[test]
fn a_body_swaps_to_the_other_form_of_its_metamorphosis_row() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "H091", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let key = body_key(Body::Army(1));
    let mut ex = Exec { prog: &layer.prog };
    let morph = Value::Str(Arc::from(MORPH_ORDER));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP27);
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph.clone()]).expect("cast"),
        Value::Bool(true)
    );
    assert_eq!(
        host.effects,
        [Effect::Morph { target: Body::Army(1), key, from: type_id("H091"), to: type_id("H0B6"), until: Some(4.0) }]
    );
    assert_eq!(
        host.native(&mut ex, &mut vm, "GetUnitTypeId", &[Value::Handle(army)]).expect("type"),
        Value::Int(type_id("H0B6"))
    );
    // The form's own `uabi` is what the unit carries now; `H0B6` still names the pair's row.
    assert_eq!(
        host.native(&mut ex, &mut vm, "GetUnitAbilityLevel", &[Value::Handle(army), Value::Int(type_id("A0ON"))]).expect("level"),
        Value::Int(1)
    );
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph]).expect("cast back"),
        Value::Bool(true)
    );
    assert_eq!(
        host.effects[1],
        Effect::Morph { target: Body::Army(1), key, from: type_id("H0B6"), to: type_id("H091"), until: Some(4.0) },
        "a body back on the other side of the pair"
    );
    assert_eq!(
        host.native(&mut ex, &mut vm, "GetUnitTypeId", &[Value::Handle(army)]).expect("type"),
        Value::Int(type_id("H091"))
    );
}

/// FOUNDATION checkpoint 27: the row's mana cost. `A15F` (the `g6o` `:52419` machine's row) costs
/// 130 and its carrier `H0BL` has a 130 maximum, so the cast is the unit's whole pool: with less
/// mana the order is refused (the engine's answer for an order a unit cannot perform, which is
/// why the script's own mana counter gates the cast) and nothing is emitted; with enough it pays
/// the cost through `SetUnitState`'s channel ([`Effect::Mana`]).
#[test]
fn a_metamorphosis_cast_pays_the_rows_mana_cost() {
    let layer = layer_for_tests();
    let mut units = sample_world(layer, "H0BL", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let key = body_key(Body::Army(1));
    let mut ex = Exec { prog: &layer.prog };
    let morph = Value::Str(Arc::from(MORPH_ORDER));
    // `H0BL` starts at 0 mana (`umpi` 0), so the order cannot be paid.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP27);
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph.clone()]).expect("short"),
        Value::Bool(false)
    );
    assert!(host.effects.is_empty(), "a refused order changes nothing");
    units[0].mana = Some((130.0, 130.0));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP27);
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph]).expect("paid"),
        Value::Bool(true)
    );
    assert_eq!(
        host.effects,
        [
            Effect::Mana { target: Body::Army(1), value: 0.0 },
            Effect::Morph { target: Body::Army(1), key, from: type_id("H0BL"), to: type_id("H0BO"), until: Some(7.0) },
        ]
    );
}

/// FOUNDATION checkpoint 27: what the cast refuses to claim. A body without an `AEme` row cannot
/// perform the order (the engine answers false for an ability it does not have), a body whose
/// type is neither side of its row's pair is unmodelled rather than guessed, and under the
/// checkpoint-26 caps the whole order stays unmodelled - which is what keeps the pinned sample
/// where checkpoint 26 measured it.
#[test]
fn a_metamorphosis_cast_claims_nothing_it_cannot_read() {
    let layer = layer_for_tests();
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let morph = Value::Str(Arc::from(MORPH_ORDER));
    // `h013` carries no `AEme` row.
    let plain = sample_world(layer, "h013", false);
    let handles = SpellLayer::present(&mut vm, &plain);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    {
        let mut host = world_host(layer, &plain, &unit_types, &max_level, &mut rng, Caps::CP27);
        assert_eq!(
            host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph.clone()]).expect("no ability"),
            Value::Bool(false)
        );
        assert!(host.effects.is_empty());
    }
    // A body that carries the row but is neither of its two forms.
    let mut odd = sample_world(layer, "H091", false);
    odd[0].type_id = type_id("h013");
    let handles = SpellLayer::present(&mut vm, &odd);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    {
        let mut host = world_host(layer, &odd, &unit_types, &max_level, &mut rng, Caps::CP27);
        match host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph.clone()]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("a type outside its pair: {other:?}"),
        }
    }
    // Under the checkpoint-26 caps the order is not answered at all.
    let units = sample_world(layer, "H091", false);
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP26);
    match host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), morph]) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("metamorphosis under the checkpoint-26 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 28: the propulsion window the engine reports is the type's own
/// `war3map.w3u` `uprw` (degrees) or, when the row leaves it alone, its `w3u` parent's
/// `propWin` ([`crate::unit::BASE_PROP_WINDOW_ROWS`], `UnitData.slk`, which is 60° for 731 of
/// its 836 rows and 61° for the 76 `u`-prefixed undead ones). Checkpoints 22 and 23 read the
/// field `ucpt` as the window; `ucpt` is the unit's **cast point** (0.0-0.225 s here, beside
/// `ucbs`, the cast backswing), and the window is `uprw`.
#[test]
fn the_prop_window_is_the_types_uprw_or_its_parents_propwin() {
    let map = MapData::global().expect("map");
    // `h013` overrides no window; its parent `hrif` is the 60° base row.
    assert!(map.field("h013", "uprw").is_none());
    assert_eq!(map.spell_prop_window("h013"), Some(60.0f32.to_radians()));
    // ... and what it does carry as `ucpt` is a cast point, not an angle: `UnitMetaData.slk`
    // (`theQuazz/wc3-devkit@d1d0ba87` `tools/widgetizer/Input/UnitMetaData.slk`) maps `uprw` to
    // `UnitData`'s `propWin` and `ucpt` to `UnitWeapons`, and its values here are 0.0-0.225 s.
    assert!(map.field("h013", "uprw").is_none() && map.field("h013", "ucpt").is_some());
    let ucpt = map.real_or("h013", "ucpt", -1.0);
    assert!((0.0..1.0).contains(&ucpt), "ucpt {ucpt} is an animation timing");
    // The map's own overrides are degrees: 65° for 89 types, 180° for 3, 1° for 1.
    assert_eq!(map.spell_prop_window("o032"), Some(65.0f32.to_radians()));
    // The undead base row is the one parent that is not 60°.
    assert_eq!(crate::unit::BASE_PROP_WINDOW_ROWS.len(), 16);
    assert_eq!(crate::unit::base_prop_window("ushd"), Some(61.0));
    // The stage body's type has no row of its own either: its parent `nfgo` decides.
    assert_eq!(map.spell_prop_window(crate::story::STAGES[0].unit), Some(60.0f32.to_radians()));
    assert_eq!(map.spell_prop_window("nope"), None, "a type that is not in the .w3u");
}

/// FOUNDATION checkpoint 28: `GetUnitPropWindow` answers the body's window in radians and
/// `SetUnitPropWindow` lands on the body as [`Effect::PropWindow`], which the same dispatch then
/// reads back. The map's own write is `SetUnitPropWindowBJ(u,64.)` - 64° as the native takes it -
/// and its next guard is `GetUnitPropWindow(u)*bj_RADTODEG != 64.`, i.e. the type's own window
/// (65° for the lane type, 60° for the stage's base row) on a body nothing has written.
#[test]
fn a_bodys_prop_window_is_read_and_the_scripts_write_lands_on_it() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
    let mut ex = Exec { prog: &layer.prog };
    let map = MapData::global().expect("map");
    // The lane row is the round-1 lane type (`mv[1]` = `o00I`), which carries its own `uprw`
    // 65°; the stage is `n000`, whose parent `nfgo` gives the 60° base row. Both are degrees in
    // the .w3u and radians at the native, so the read converts once.
    let lane_window = map.spell_prop_window(&map.round_unit(1).expect("lane type")).expect("lane window");
    assert_eq!(lane_window, 65.0f32.to_radians());
    {
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP28);
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitPropWindow", &[Value::Handle(lane)]).expect("window"),
            Value::Real(lane_window),
            "the lane row's own uprw"
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitPropWindow", &[Value::Handle(stage)]).expect("window"),
            Value::Real(60.0f32.to_radians()),
            "the stage body stands in its parent's base row"
        );
        // `call SetUnitPropWindowBJ(pBt,64.)`: Blizzard.j :8380-:8390 clamps and converts.
        let busy = Value::Real(64f32.to_radians());
        host.native(&mut ex, &mut vm, "SetUnitPropWindow", &[Value::Handle(lane), busy.clone()]).expect("write");
        assert_eq!(host.effects, [Effect::PropWindow { target: Body::Lane(0), key: lane_key(0, 1), value: 64f32.to_radians() }]);
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitPropWindow", &[Value::Handle(lane)]).expect("re-read"),
            busy,
            "the write is the next read's answer, the value the map's guard tests against 64"
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitPropWindow", &[Value::Handle(stage)]).expect("the other body"),
            Value::Real(60.0f32.to_radians()),
            "a write to one body says nothing about another"
        );
    }
    // Under the checkpoint-27 configuration the pair is not answered at all.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP27);
    match host.native(&mut ex, &mut vm, "GetUnitPropWindow", &[Value::Handle(lane)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "GetUnitPropWindow"),
        other => panic!("the prop window under the checkpoint-27 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 29: the default-value pair answers the unit **type**'s own row -
/// `GetUnitDefaultAcquireRange` the `uacq`/base weapon row `GetUnitAcquireRange` already
/// resolves (the port models no `SetUnitAcquireRange`, so the two agree here), and
/// `GetUnitDefaultPropWindow` that same `uprw`/`propWin` in **degrees**, the odd unit of the
/// prop-window API. The map's two reads (`:36777`, `:74648`) turn the range into a spawn-row
/// index, so the number matters.
#[test]
fn the_default_values_are_the_types_own_row() {
    let map = MapData::global().expect("map");
    // `h013` carries its own `uacq` 485 and inherits its 60° `propWin` from `hrif`; a type that
    // overrides neither reads the base row (`hrif` acquisition 600, `nfgo` 60°).
    assert_eq!(map.spell_acquire_range("h013"), Some(485.0));
    assert_eq!(map.spell_prop_window_degrees("h013"), Some(60.0));
    assert!(map.field("n000", "uacq").is_none());
    assert_eq!(map.spell_acquire_range("n000"), Some(650.0), "the stage's `nfgo` weapon row");
    // An own `uprw` override wins: `o032` carries 65°.
    assert_eq!(map.spell_prop_window_degrees("o032"), Some(65.0));

    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", true);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
    let mut ex = Exec { prog: &layer.prog };
    let lane_range = units.iter().find(|u| u.body == Body::Lane(0)).and_then(|u| u.acquire_range).expect("lane range");
    let stage_window = units.iter().find(|u| u.body == Body::Stage).and_then(|u| u.prop_window_default).expect("stage window");
    assert_eq!(stage_window, 60.0, "the stage's `nfgo` parent row");
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP29);
    assert_eq!(
        host.native(&mut ex, &mut vm, "GetUnitDefaultAcquireRange", &[Value::Handle(lane)]).expect("range"),
        Value::Real(lane_range)
    );
    assert_eq!(
        host.native(&mut ex, &mut vm, "GetUnitDefaultPropWindow", &[Value::Handle(stage)]).expect("window"),
        Value::Real(stage_window)
    );
    // Under the checkpoint-28 caps neither is answered.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP28);
    match host.native(&mut ex, &mut vm, "GetUnitDefaultAcquireRange", &[Value::Handle(lane)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "GetUnitDefaultAcquireRange"),
        other => panic!("the default range under the checkpoint-28 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 29: the three level-carrying rows a handler writes on a world body
/// (`A04P`, `A04R`, `A11S`). Each one's script role is its level, so the answer is the level
/// itself: `UnitAddAbility` lands level 1 once, `SetUnitAbilityLevel` clamps to the row's `alev`
/// and a read answers what was written. The clamp is the map's own (`war3map.w3a`: 41, 26, 46),
/// not a number chosen here.
#[test]
fn a_body_ability_write_is_a_level_the_script_can_read_back() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    assert_eq!(max_level.get(&A04P), Some(&41), "A04P `alev`");
    assert_eq!(max_level.get(&A04R), Some(&26), "A04R `alev`");
    assert_eq!(max_level.get(&A11S), Some(&46), "A11S `alev`");
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let key = body_key(Body::Army(1));
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP29);
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(army), Value::Int(A04P)]).expect("add"),
        Value::Bool(true)
    );
    assert_eq!(host.effects, [Effect::Level { target: Body::Army(1), key, ability: A04P, level: 1 }]);
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(army), Value::Int(A04P)]).expect("again"),
        Value::Bool(false),
        "the engine answers false for an ability the unit already has"
    );
    assert_eq!(
        host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(army), Value::Int(A04P), Value::Int(99)]).expect("level"),
        Value::Int(41),
        "a level write is clamped to the row's `alev`"
    );
    assert_eq!(
        host.native(&mut ex, &mut vm, "GetUnitAbilityLevel", &[Value::Handle(army), Value::Int(A04P)]).expect("read"),
        Value::Int(41)
    );
    assert_eq!(
        host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(army), Value::Int(A04R), Value::Int(3)]).expect("absent"),
        Value::Int(0),
        "a body without the ability has no level to write"
    );
    // A lane row already carries `A11S` (the round stamp), so adding it answers false and the
    // level write lands on the level it has.
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(lane), Value::Int(A11S)]).expect("lane add"),
        Value::Bool(false)
    );
    assert_eq!(
        host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(lane), Value::Int(A11S), Value::Int(30)]).expect("lane level"),
        Value::Int(30)
    );
    // Under the checkpoint-28 caps the three rows stay unmodelled, which is what keeps that
    // checkpoint's sample where it was measured.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP28);
    match host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(army), Value::Int(A04R)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "UnitAddAbility A04R on a world unit"),
        other => panic!("a checkpoint-29 write under the checkpoint-28 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 29: a world body's `PauseUnit`/`BlzPauseUnitEx` is accepted and claims
/// nothing. The map's GX phase machines pause the body a spell's animation machine owns and
/// unpause it at phase 4; the port has no per-body activity gate for a pause to switch off (the
/// lane damage is not per-attack - the residual checkpoint 28 recorded for the prop window), and
/// no script site reads a body's pause state, so nothing is stored and a rolled-back dispatch
/// cannot leave a body frozen. `IsUnitPaused` stays unmodelled and `ShowUnit` of a body stays
/// refused: hiding one would take a simulated body out of the world.
#[test]
fn a_bodys_pause_is_accepted_and_claims_nothing() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", true);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP29);
    assert_eq!(
        host.native(&mut ex, &mut vm, "PauseUnit", &[Value::Handle(army), Value::Bool(true)]).expect("pause"),
        Value::Null
    );
    assert_eq!(
        host.native(&mut ex, &mut vm, "BlzPauseUnitEx", &[Value::Handle(stage), Value::Bool(false)]).expect("unpause"),
        Value::Null
    );
    assert!(host.effects.is_empty(), "a pause changes no number the port holds");
    match host.native(&mut ex, &mut vm, "IsUnitPaused", &[Value::Handle(army)]) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("a body's pause state read: {other:?}"),
    }
    match host.native(&mut ex, &mut vm, "ShowUnit", &[Value::Handle(army), Value::Bool(false)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "ShowUnit of a world unit"),
        other => panic!("ShowUnit on a body: {other:?}"),
    }
    // Under the checkpoint-28 caps a body's pause is still refused.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP28);
    match host.native(&mut ex, &mut vm, "PauseUnit", &[Value::Handle(army), Value::Bool(true)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "PauseUnit of a world unit"),
        other => panic!("a body's pause under the checkpoint-28 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 28: `MathRound` answers an exact half rather than refusing it. The
/// engine's own tie rule is still unevidenced (checkpoint 18 held the native back for exactly
/// that reason), so the answer is safe only because of where this script's values can go: all
/// six call sites compute `K*255*0.01`, clamp the result to 0..255 and pass it as the **alpha**
/// of `SetUnitVertexColor`, a presentation write the port models as a no-op and nothing reads
/// back. This test pins all six: a seventh site, or one whose value reaches a number, would make
/// the answer a different claim.
#[test]
fn the_math_round_sites_feed_only_the_vertex_colour() {
    let script = &MapData::global().expect("map").script;
    let sites: Vec<usize> = script.match_indices("MathRound(").map(|(at, _)| at).collect();
    assert_eq!(sites.len(), 6, "the script's MathRound sites");
    for at in sites {
        let start = script[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = script[at..].find('\n').map_or(script.len(), |i| at + i);
        let line = &script[start..end];
        // `set FYt=MathRound(tYt)` - the integer local the site writes.
        let local = line
            .starts_with("set ")
            .then(|| line["set ".len()..].split('=').next())
            .flatten()
            .unwrap_or_else(|| panic!("site shape: {line}"));
        let rest = &script[end..];
        let stop = rest.find("endfunction").unwrap_or(rest.len());
        let body = &rest[..stop];
        assert!(body.contains(format!("if {local}<0 then").as_str()), "{line}");
        assert!(body.contains(format!("elseif {local}>$ff then").as_str()), "{line}");
        let call = body.find("call SetUnitVertexColor(").unwrap_or_else(|| panic!("no vertex colour after {line}"));
        let call_line = &body[call..body[call..].find('\n').map_or(body.len(), |i| call + i)];
        assert!(call_line.ends_with(format!(",{local})").as_str()), "{call_line}");
    }
}

/// FOUNDATION checkpoint 25: JASS variable names are case-sensitive, so the map's `rv` (:640)
/// and `Rv` (:641) are two globals and `set rv=rv+1` at the end of each spawn function cannot
/// move the `A04Q` level. The parser has always resolved names this way; checkpoint 24 recorded
/// the opposite, so this test pins the property the correction rests on.
///
/// The reading is not merely legal, it is the only one the map admits: of its 4,032 global
/// names, 1,327 collide when case is folded and 630 of those collisions are pairs of different
/// types (`a` boolean / `A` hashtable, `p` boolean / `P` integer, `t` hashtable / `T` trigger),
/// and one slot cannot hold both. The script's own logic agrees: `rv` is the stage counter the
/// round-35 defeat check reads (:62255-:62291 `if rv<=9` ...), which could never hold if `rv`
/// started at `Rv`'s 21.
#[test]
fn globals_that_differ_only_in_case_are_different_globals() {
    let layer = layer_for_tests();
    let script = &MapData::global().expect("map").script;
    assert!(script.contains("integer rv=0"), "the spawn counter declaration");
    assert!(script.contains("integer Rv=21"), "the A04Q level declaration");
    let index = |name: &str| *layer.prog.global_index.get(name).expect(name) as usize;
    let ty = |name: &str| layer.prog.globals[index(name)].ty;
    for (lower, upper) in [("a", "A"), ("p", "P"), ("t", "T"), ("rv", "Rv")] {
        assert_eq!(layer.prog.globals[index(lower)].name, lower);
        assert_eq!(layer.prog.globals[index(upper)].name, upper);
        assert_ne!(index(lower), index(upper), "{lower} and {upper} share one slot, which is a case-folding lookup");
    }
    // The three pairs the count above leans on, by declaration: one slot cannot hold both.
    assert_ne!(ty("a"), ty("A"), "boolean vs hashtable");
    assert_ne!(ty("p"), ty("P"), "boolean vs integer");
    assert_eq!(ty("rv"), ty("Rv"), "both counters are integers; the slot is what differs");
}

/// FOUNDATION checkpoint 22: a trigger registered on one unit (`TriggerRegisterUnitEvent`, the
/// registration `ht` `:12327` and the stage/creep damage meters make) runs from that unit's
/// event and from no other, with `GetEventDamage`, `GetEventDamageSource` and `GetTriggerUnit`
/// carrying the event data. The action damages `GetEventDamageSource()` (the stage body) by
/// `GetEventDamage()`, so the amount and the source are both visible in one effect.
#[test]
fn a_unit_event_runs_only_the_triggers_registered_on_that_unit() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let prog = Program::parse(&[(
        "t.j",
        "function ondamage takes nothing returns nothing\n\
             call UnitDamageTarget(GetTriggerUnit(),GetEventDamageSource(),GetEventDamage(),false,false,0,0,null)\n\
             endfunction\n",
    )])
    .expect("program");
    let undamaged = layer.init.global(&layer.prog, "EVENT_UNIT_DAMAGED").map(|v| v.int()).expect("EVENT_UNIT_DAMAGED");
    let mut vm = VmState::new(&prog);
    let handles = SpellLayer::present(&mut vm, &units);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let action = prog.func("ondamage").expect("action");
    vm.alloc(HandleObj::Trigger(crate::jass_vm::TriggerObj {
        enabled: true,
        actions: vec![action],
        unit_events: vec![(lane, undamaged)],
        ..Default::default()
    }));
    // The registration is on the lane body only.
    assert_eq!(Exec::unit_triggers(&vm, lane, undamaged).len(), 1);
    assert!(Exec::unit_triggers(&vm, army, undamaged).is_empty());
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
    let ctx = EventCtx { trigger_unit: Some(lane), damage: 250.0, damage_source: Some(stage), ..Default::default() };
    let fired = Exec { prog: &prog }.fire_unit_event(&mut host, &mut vm, lane, undamaged, ctx).expect("dispatch");
    assert_eq!(fired, 1);
    assert_eq!(host.effects, [Effect::Damage { target: Body::Stage, amount: 250.0, attack: 0, damage: 0 }]);
    // The same event on another unit runs nothing.
    let other = EventCtx { trigger_unit: Some(army), damage: 250.0, damage_source: Some(stage), ..Default::default() };
    let fired = Exec { prog: &prog }.fire_unit_event(&mut host, &mut vm, army, undamaged, other).expect("dispatch");
    assert_eq!(fired, 0);
    assert_eq!(host.effects.len(), 1);
}

/// FOUNDATION checkpoint 22: an issued order event carries its order id, its target unit and its
/// point (`GetIssuedOrderId` :15185, `GetOrderTargetUnit` :15296, `GetOrderPointX/Y` :15203), and
/// `GetOrderedUnit` is the event's unit (common.j :15045). The action sums the three reads into
/// the damage it deals, so one number pins all four.
#[test]
fn an_issued_order_event_carries_its_order_target_and_point() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let prog = Program::parse(&[(
        "t.j",
        "function onorder takes nothing returns nothing\n\
             call UnitDamageTarget(GetOrderedUnit(),GetOrderTargetUnit(),GetOrderPointX()+GetOrderPointY()+I2R(GetIssuedOrderId()),false,false,0,0,null)\n\
             endfunction\n",
    )])
    .expect("program");
    let issued = layer.init.global(&layer.prog, "EVENT_UNIT_ISSUED_ORDER").map(|v| v.int()).expect("EVENT_UNIT_ISSUED_ORDER");
    let mut vm = VmState::new(&prog);
    let handles = SpellLayer::present(&mut vm, &units);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
    let action = prog.func("onorder").expect("action");
    vm.alloc(HandleObj::Trigger(crate::jass_vm::TriggerObj {
        enabled: true,
        actions: vec![action],
        unit_events: vec![(lane, issued)],
        ..Default::default()
    }));
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
    let ctx = EventCtx { trigger_unit: Some(lane), order: 4, order_target: Some(stage), order_point: Some((1.5, 2.5)), ..Default::default() };
    let fired = Exec { prog: &prog }.fire_unit_event(&mut host, &mut vm, lane, issued, ctx).expect("dispatch");
    assert_eq!(fired, 1);
    assert_eq!(host.effects, [Effect::Damage { target: Body::Stage, amount: 8.0, attack: 0, damage: 0 }]);
}

/// FOUNDATION checkpoint 22: a script dummy is the VM's own unit, so `SetUnitX`/`SetUnitY` move
/// it and its `SetUnitUserData` slot is its own (common.j :16905/:16920, :19426). A world body
/// refuses a script move and an order read: its position and its order are the episode's. The
/// one checkpoint-22 answer that is allowed on a body is the user-data write (it changes no unit
/// number); `a_body_user_data_write_is_carried_back_as_an_effect` pins that side.
#[test]
fn a_dummy_moves_and_keeps_its_own_user_data_while_a_body_refuses() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let player = vm.player(0);
    let inert = *layer.inert_types.iter().next().expect("an inert dummy type");
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
    let mut ex = Exec { prog: &layer.prog };
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(inert), Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("dummy");
    assert!(dummy.handle().is_some());
    host.native(&mut ex, &mut vm, "SetUnitX", &[dummy.clone(), Value::Real(123.0)]).expect("SetUnitX");
    host.native(&mut ex, &mut vm, "SetUnitY", &[dummy.clone(), Value::Real(-45.0)]).expect("SetUnitY");
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitX", &[dummy.clone()]).expect("GetUnitX"), Value::Real(123.0));
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitY", &[dummy.clone()]).expect("GetUnitY"), Value::Real(-45.0));
    host.native(&mut ex, &mut vm, "SetUnitUserData", &[dummy.clone(), Value::Int(7)]).expect("user data");
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitUserData", &[dummy.clone()]).expect("GetUnitUserData"), Value::Int(7));
    // A dummy the port never ordered has no current order.
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitCurrentOrder", &[dummy.clone()]).expect("order"), Value::Int(0));
    for (name, args) in [
        ("SetUnitX", vec![Value::Handle(army), Value::Real(0.0)]),
        ("GetUnitCurrentOrder", vec![Value::Handle(army)]),
    ] {
        match host.native(&mut ex, &mut vm, name, &args) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("{name} on a world body: {other:?}"),
        }
    }
}

/// FOUNDATION checkpoint 22: a `SetUnitUserData` write on a world body comes back as
/// [`Effect::UserData`] (the episode stores it in `EpisodeState::spell_user_data`), and the read
/// inside the same dispatch sees the new value. Under the pinned caps the write is still refused.
#[test]
fn a_body_user_data_write_is_carried_back_as_an_effect() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    {
        let mut rng = || 0.5;
        let mut pinned = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::PINNED);
        let mut ex = Exec { prog: &layer.prog };
        match pinned.native(&mut ex, &mut vm, "SetUnitUserData", &[Value::Handle(lane), Value::Int(12)]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("pinned write on a body: {other:?}"),
        }
    }
    let mut rng = || 0.5;
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
    let mut ex = Exec { prog: &layer.prog };
    host.native(&mut ex, &mut vm, "SetUnitUserData", &[Value::Handle(lane), Value::Int(12)]).expect("write");
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitUserData", &[Value::Handle(lane)]).expect("read"), Value::Int(12));
    assert_eq!(host.effects, [Effect::UserData { target: Body::Lane(0), key: lane_key(0, 1), value: 12 }]);
}

/// FOUNDATION checkpoint 22: `GetUnitMoveSpeed` reads the type's own `umvs` (`war3map.w3u`; the
/// line units h001-h009 carry 522, `docs/engine-external-evidence.md` Step43). A body whose type
/// does not override `umvs` (the stage bodies `n000`, the same missing-base-row gap as the wave
/// units' attack range) and a body the port has slowed are unmodelled rather than guessed.
#[test]
fn move_speed_comes_from_the_types_own_umvs() {
    let map = MapData::global().expect("map");
    assert_eq!(map.spell_move_speed("h013"), Some(522.0));
    assert_eq!(map.spell_move_speed(crate::story::STAGES[0].unit), None);
    let layer = layer_for_tests();
    let mut units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let army_key = body_key(Body::Army(1));
    {
        let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
        let handles = SpellLayer::present(&mut vm, &units);
        let army = handles[&army_key].handle().expect("army handle");
        let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
        let mut rng = || 0.5;
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
        let mut ex = Exec { prog: &layer.prog };
        assert_eq!(host.native(&mut ex, &mut vm, "GetUnitMoveSpeed", &[Value::Handle(army)]).expect("speed"), Value::Real(522.0));
        match host.native(&mut ex, &mut vm, "GetUnitMoveSpeed", &[Value::Handle(stage)]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("a type with no umvs: {other:?}"),
        }
    }
    // The port holds the slow itself (`spell_move_slow`), so the base value would be wrong.
    units[0].buffs.insert(type_id("B000"), Buff { kind: BuffKind::Slow { move_speed: 0.6, attack_speed: 0.0 }, level: 1, from: 0.0, until: 1.0e9 });
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&army_key].handle().expect("army handle");
    let mut rng = || 0.5;
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP22);
    let mut ex = Exec { prog: &layer.prog };
    match host.native(&mut ex, &mut vm, "GetUnitMoveSpeed", &[Value::Handle(army)]) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("a slowed body: {other:?}"),
    }
}

/// FOUNDATION checkpoint 34: the base `spd` rows ([`crate::unit::BASE_SPEED_ROWS`]) behind a
/// type that leaves `umvs` alone. The stage bodies (`n000`.., parent `nfgo`) inherit a
/// building's empty speed - the row stores `isbldg 1` and no number - and the parent rows are
/// what `GetUnitMoveSpeed` then answers: 0.0 for the building row, 350 for the two hero bases,
/// and the eleven mobile rows in between.
#[test]
fn a_type_without_umvs_reads_its_parents_spd_row() {
    let map = MapData::global().expect("map");
    // Own `umvs` still wins (checkpoint 22's answer, unchanged).
    assert_eq!(map.spell_move_speed("h013"), Some(522.0));
    assert_eq!(map.spell_move_speed_resolved("h013"), Some(522.0));
    // The stage: no `umvs`, parent `nfgo`, whose `UnitBalance.slk` `spd` cell is empty.
    let stage = crate::story::STAGES[0].unit;
    assert_eq!(map.parent(stage), Some("nfgo"));
    assert_eq!(map.spell_move_speed(stage), None);
    assert_eq!(map.spell_move_speed_resolved(stage), Some(0.0));
    assert_eq!(crate::unit::base_speed("nfgo"), Some(0.0));
    assert_eq!(crate::unit::base_speed("Hvwd"), Some(350.0));
    assert_eq!(crate::unit::base_speed("ushd"), Some(350.0));
    assert_eq!(crate::unit::base_speed("hpea"), Some(190.0));
    assert_eq!(crate::unit::base_speed("nfro"), Some(100.0));
    assert_eq!(crate::unit::base_speed("otbk"), Some(270.0));
    // Every dash row is a building row; every number row is not.
    for (parent, speed) in crate::unit::BASE_SPEED_ROWS {
        let dash = matches!(*parent, "hbla" | "hhou" | "hvlt" | "ncp2" | "nfgo");
        assert_eq!(*speed == 0.0, dash, "{parent}");
    }
}

/// FOUNDATION checkpoint 34: `GetUnitMoveSpeed` answers the parent row under
/// [`Caps::speed_base`] (the stage reads 0.0), `SetUnitMoveSpeed` of a script dummy is
/// accepted and read by nothing while a world body still refuses, and the item-charges pair
/// answers the engine's null reading (Hive 352363: charges of no item evaluate as 0).
#[test]
fn checkpoint_34_answers_the_base_row_the_dummy_speed_write_and_the_null_charges() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", true);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP34);
    let mut ex = Exec { prog: &layer.prog };
    // The stage's parent `nfgo` stores no `spd`; the engine's answer for it is 0.
    assert_eq!(
        host.native(&mut ex, &mut vm, "GetUnitMoveSpeed", &[Value::Handle(stage)]).expect("speed"),
        Value::Real(0.0)
    );
    // The charges pair over a null item.
    assert_eq!(host.native(&mut ex, &mut vm, "GetItemCharges", &[Value::Null]).expect("charges"), Value::Int(0));
    assert_eq!(host.native(&mut ex, &mut vm, "SetItemCharges", &[Value::Null, Value::Int(3)]).expect("write"), Value::Null);
    // A dummy write is accepted; a world write still refuses.
    let mut vm2 = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles2 = SpellLayer::present(&mut vm2, &units);
    let inert = *layer.inert_types.iter().next().expect("an inert dummy type");
    let dummy = vm2.new_unit(crate::jass_vm::VmUnit { type_id: inert, owner: 0, ..Default::default() });
    let mut rng = || 0.5;
    let mut host2 = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP34);
    let mut ex2 = Exec { prog: &layer.prog };
    host2.native(&mut ex2, &mut vm2, "SetUnitMoveSpeed", &[dummy, Value::Real(522.0)]).expect("dummy write accepted");
    let stage2 = handles2[&body_key(Body::Stage)].handle().expect("stage handle");
    match host2.native(&mut ex2, &mut vm2, "SetUnitMoveSpeed", &[Value::Handle(stage2), Value::Real(522.0)]) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("a world write: {other:?}"),
    }
    // Under CP33 (and every earlier configuration) the three answers stay shut.
    let mut rng = || 0.5;
    let mut host3 = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP33);
    let mut ex3 = Exec { prog: &layer.prog };
    match host3.native(&mut ex3, &mut vm, "GetItemCharges", &[Value::Null]) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("under cp33: {other:?}"),
    }
}

/// FOUNDATION checkpoint 34: the pin behind the `SetUnitMoveSpeed` admission - every
/// `GetUnitMoveSpeed` site in the map's own script reads a **world body**, never a script
/// dummy, so a dummy's speed is read by nothing. The nine sites read either a hashtable slot
/// the dispatch stored a world body in (`BBF(as,1,GetTriggerUnit())`, :4399) or the unit a
/// group enumeration offers (enumeration offers only the simulated bodies).
#[test]
fn every_move_speed_read_site_targets_a_world_body() {
    let script = MapData::global().expect("map").script.clone();
    let mut sites = 0;
    for (index, _) in script.match_indices("GetUnitMoveSpeed(") {
        let arg = &script[index + "GetUnitMoveSpeed(".len()..];
        let world_body = arg.starts_with("LoadUnitHandle(KR,0,as*$1f4+1)") || arg.starts_with("GetEnumUnit()");
        assert!(world_body, "site at byte {index} reads {:#?}", arg.split(')').next());
        sites += 1;
    }
    assert_eq!(sites, 9, "the nine reads the checkpoint recorded");
}

/// FOUNDATION checkpoint 34: the stat-free kit table. Every row in these kits is an `AId1`
/// whose every level's `Idef` is 0 - the attachment-art carrier the visual dummies hang on
/// themselves - beside the trivial `Aloc`/`Avul` pair. A kit with any row that carries a data
/// field stays out (`e099`'s `A097` is an `AHbz` Blizzard row: the map zeroed its damage, but
/// the row is still an active; `h088`'s `A0D9` is an `AIsx` row whose `Isx1` is 4.0).
#[test]
fn stat_free_kits_are_exactly_the_zero_idef_rows() {
    let map = MapData::global().expect("map");
    let noop = map.spell_noop_kits();
    let id = |raw: &str| type_id(raw);
    for raw in ["e0N6", "e0N0", "e0EB", "e0MB", "e0HQ", "h0C7"] {
        assert!(noop.contains_key(&id(raw)), "{raw} should be admitted");
    }
    for raw in ["e099", "h088", "h086", "e0FY", "h04O"] {
        assert!(!noop.contains_key(&id(raw)), "{raw} should stay refused");
    }
}

/// FOUNDATION checkpoint 23: under the pinned caps every checkpoint-23 answer stays shut, which
/// is what keeps the checkpoint-22 sample reproducible for the two-step.
#[test]
fn the_checkpoint_23_natives_are_unanswered_under_the_pinned_caps() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::PINNED);
    let mut ex = Exec { prog: &layer.prog };
    for name in CP23_NATIVES {
        match host.native(&mut ex, &mut vm, name, &[]) {
            Err(VmError::Unsupported(reached)) => assert_eq!(reached, *name),
            other => panic!("{name} answered {other:?} under the pinned caps"),
        }
    }
}

/// FOUNDATION checkpoint 23: a script dummy is the VM's own unit, so it can die, leave the world
/// and carry the fly height the script gives it (common.j :16810, :16820, :17084). A world
/// body's death, removal, freeze, visibility and height belong to the episode, so all of them
/// stay unmodelled on one.
#[test]
fn a_dummy_dies_is_removed_and_falls_while_a_body_refuses() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let player = vm.player(0);
    let dead = layer.init.global(&layer.prog, "UNIT_TYPE_DEAD").map(|v| v.int()).expect("UNIT_TYPE_DEAD");
    let inert = *layer.inert_types.iter().next().expect("an inert dummy type");
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP23);
    let mut ex = Exec { prog: &layer.prog };
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(inert), Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("dummy");
    assert_eq!(host.native(&mut ex, &mut vm, "IsUnitType", &[dummy.clone(), Value::Int(dead)]).expect("alive"), Value::Bool(false));
    host.native(&mut ex, &mut vm, "KillUnit", &[dummy.clone()]).expect("KillUnit");
    assert_eq!(host.native(&mut ex, &mut vm, "IsUnitType", &[dummy.clone(), Value::Int(dead)]).expect("dead"), Value::Bool(true));
    // The dummy's fly height is what the script last wrote (`:13743` reads it back to keep the
    // arc going); it starts at 0.
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitFlyHeight", &[dummy.clone()]).expect("height"), Value::Real(0.0));
    host.native(&mut ex, &mut vm, "SetUnitFlyHeight", &[dummy.clone(), Value::Real(250.0), Value::Real(0.0)]).expect("SetUnitFlyHeight");
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitFlyHeight", &[dummy.clone()]).expect("height"), Value::Real(250.0));
    // A pause and a hide are recorded nowhere (nothing in the script reads either back).
    host.native(&mut ex, &mut vm, "PauseUnit", &[dummy.clone(), Value::Bool(true)]).expect("PauseUnit");
    host.native(&mut ex, &mut vm, "BlzPauseUnitEx", &[dummy.clone(), Value::Bool(true)]).expect("BlzPauseUnitEx");
    host.native(&mut ex, &mut vm, "ShowUnit", &[dummy.clone(), Value::Bool(false)]).expect("ShowUnit");
    host.native(&mut ex, &mut vm, "RemoveUnit", &[dummy.clone()]).expect("RemoveUnit");
    assert!(vm.unit(&dummy).expect("dummy").removed, "a removed dummy leaves the world");
    for name in ["KillUnit", "RemoveUnit", "PauseUnit", "BlzPauseUnitEx", "ShowUnit", "GetUnitFlyHeight"] {
        let args = if name == "GetUnitFlyHeight" { vec![Value::Handle(army)] } else { vec![Value::Handle(army), Value::Bool(true)] };
        match host.native(&mut ex, &mut vm, name, &args) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("{name} on a world body: {other:?}"),
        }
    }
}

/// FOUNDATION checkpoint 23: `IsUnitOwnedByPlayer` (common.j :18556) is the owner comparison the
/// port already holds; the army is `Player(0)`, the lane `Player(6)` and the stage `Player(5)`.
#[test]
fn ownership_is_the_owner_comparison() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
    let (p0, p5) = (vm.player(0), vm.player(5));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP23);
    let mut ex = Exec { prog: &layer.prog };
    assert_eq!(host.native(&mut ex, &mut vm, "IsUnitOwnedByPlayer", &[Value::Handle(army), p0.clone()]).expect("owner"), Value::Bool(true));
    assert_eq!(host.native(&mut ex, &mut vm, "IsUnitOwnedByPlayer", &[Value::Handle(army), p5.clone()]).expect("other"), Value::Bool(false));
    assert_eq!(host.native(&mut ex, &mut vm, "IsUnitOwnedByPlayer", &[Value::Handle(stage), p5.clone()]).expect("stage"), Value::Bool(true));
    // A null unit is owned by nobody.
    assert_eq!(host.native(&mut ex, &mut vm, "IsUnitOwnedByPlayer", &[Value::Null, p0]).expect("null"), Value::Bool(false));
}

/// FOUNDATION checkpoint 23: the camera-noise natives and `QueueUnitAnimation` are the client's
/// own view, answered with nothing; under the pinned caps they stay unmodelled.
#[test]
fn the_camera_and_the_queued_animation_are_presentation() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP23);
    let mut ex = Exec { prog: &layer.prog };
    for name in ["CameraSetSourceNoise", "CameraSetTargetNoise"] {
        assert_eq!(host.native(&mut ex, &mut vm, name, &[Value::Real(3.0), Value::Real(4.0)]).expect(name), Value::Null);
    }
    for name in ["CameraSetSourceNoiseEx", "CameraSetTargetNoiseEx"] {
        assert_eq!(host.native(&mut ex, &mut vm, name, &[Value::Real(3.0), Value::Real(4.0), Value::Bool(true)]).expect(name), Value::Null);
    }
    assert_eq!(
        host.native(&mut ex, &mut vm, "QueueUnitAnimation", &[Value::Handle(army), Value::Str(Arc::from("stand"))]).expect("QueueUnitAnimation"),
        Value::Null
    );
}

/// FOUNDATION checkpoint 24: under the pinned caps every checkpoint-24 answer stays shut, which
/// is what keeps the earlier samples reproducible for the two-step.
#[test]
fn the_checkpoint_24_natives_are_unanswered_under_the_pinned_caps() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::PINNED);
    let mut ex = Exec { prog: &layer.prog };
    for name in CP24_NATIVES {
        match host.native(&mut ex, &mut vm, name, &[]) {
            Err(VmError::Unsupported(reached)) => assert_eq!(reached, *name),
            other => panic!("{name} answered {other:?} under the pinned caps"),
        }
    }
}

/// FOUNDATION checkpoint 24: the script's own spawn function (`Z7F` :34047-:34062) is what
/// creates the stage body the episode simulates. `CreateUnit(Player(5),'n000',…)` interns the
/// presented body's handle instead of making a dummy, the two ability writes are answered, and
/// the `EVENT_UNIT_DAMAGED` trigger the function registers on that handle is the map's own
/// (`MCt` = `b7F`, `:81121` inside `mrF`, called from `main` :81169). Under the checkpoint-23
/// caps the same call is unmodelled, which is the two-step's pinned side.
#[test]
fn the_script_creates_the_stage_body_and_registers_its_damage_event() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", true);
    let max_level = BTreeMap::from([(A04M, 41), (A04Q, 41)]);
    let mut seed = 0x1234_5678u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    // The pinned side: without `Caps::stage_script` the stage type is not a dummy the port may
    // create, so the spawn cannot run.
    {
        let mut vm = (*layer.init).clone();
        let mut oi = 12_345;
        let d = layer.run_stage_spawn(Caps::CP23, &mut vm, &units, &max_level, 0, &mut oi, 0.0, &mut rng);
        assert_eq!(d.unsupported.as_deref(), Some("dummy n000 carries abilities"));
        let stage = SpellLayer::body_handle(&mut vm, &units, stage_body_key(0)).expect("stage handle");
        assert!(
            Exec::unit_triggers(&vm, stage, layer.damaged).is_empty(),
            "a rolled-back spawn registers nothing"
        );
    }
    let mut vm = (*layer.init).clone();
    let mut oi = 12_345;
    let d = layer.run_stage_spawn(Caps::CP24, &mut vm, &units, &max_level, 0, &mut oi, 0.0, &mut rng);
    assert!(d.unsupported.is_none(), "{:?}", d.unsupported);
    assert!(d.error.is_none(), "{:?}", d.error);
    assert_eq!(d.fired, 1, "the spawn function ran to its end");
    let stage = SpellLayer::body_handle(&mut vm, &units, stage_body_key(0)).expect("stage handle");
    let triggers = Exec::unit_triggers(&vm, stage, layer.damaged);
    assert_eq!(triggers.len(), 1, "one damage trigger, registered on the body the script created");
    let Some(HandleObj::Trigger(t)) = vm.handles.get(triggers[0] as usize) else { panic!("trigger") };
    let condition = t.conditions.first().and_then(|c| c.handle()).and_then(|h| vm.handles.get(h as usize));
    let Some(HandleObj::BoolExpr(crate::jass_vm::BoolExpr::Func(f))) = condition else { panic!("condition") };
    assert_eq!(layer.prog.funcs[*f as usize].name, "b7F");
    // The map's `Rv` is 21 after `main` (the difficulty block `:5001`), which is exactly the
    // level `spell_world` presents the body with (`story::rv_level`), so the script's own
    // `UnitAddAbility(A904)` answers false (the body already has it) and
    // `SetUnitAbilityLevel(…,A04Q,21)` writes the level it already has: no effect to apply.
    assert_eq!(vm.global(&layer.prog, "Rv").map(|v| v.int()), Some(21));
    assert_eq!(vm.global(&layer.prog, "rv").map(|v| v.int()), Some(1), "the spawn's `set rv=rv+1`");
    assert!(d.effects.is_empty(), "the script writes what the body already carries: {:?}", d.effects);
    assert!(
        SpellLayer::present(&mut vm, &units).contains_key(&stage_body_key(0)),
        "the body stays presented under the script's own key"
    );
    // Residual, pinned with numbers: `rv` and `Rv` are two globals in the engine too. The map
    // declares both (:640 `integer rv=0`, :641 `integer Rv=21`), and its own logic needs them
    // apart: `rv` is the stage counter the round-35 defeat check reads (:62255-:62291
    // `if rv<=9` / `<=11` / `<=12` / `<=13`), which can never hold if `rv` starts at `Rv`'s 21.
    // JASS variable names are case-sensitive (warcraft.wiki.gg `JASS`: "unlike that language
    // [Delphi], it is case sensitive"; `docs/engine-external-evidence.md`
    // `engine-external:jass-case-sensitive`), which is also the only reading the map's globals
    // block admits: 630 of its 1,327 case-colliding names are pairs of *different* types (`a`
    // boolean vs `A` hashtable, `t` hashtable vs `T` trigger), and one slot cannot hold both.
    // So `Rv` stays 21 and every stage body carries `A04Q` at 21 - the level `story::rv_level`
    // presents and `story::stage_damage` scales by. Checkpoint 24 recorded the opposite (that
    // the engine merges the two and stage k would carry 21+k); checkpoint 25 corrected it.
    let mut second = sample_world(layer, "h013", true);
    for u in second.iter_mut().filter(|u| matches!(u.body, Body::Stage)) {
        u.key = stage_body_key(1);
        u.type_id = type_id(crate::story::STAGES[1].unit);
    }
    let d1 = layer.run_stage_spawn(Caps::CP24, &mut vm, &second, &max_level, 1, &mut oi, 0.0, &mut rng);
    assert!(d1.unsupported.is_none() && d1.error.is_none(), "{:?} {:?}", d1.unsupported, d1.error);
    assert!(d1.effects.is_empty(), "{:?}", d1.effects);
    assert_eq!(vm.global(&layer.prog, "Rv").map(|v| v.int()), Some(21), "`rv` and `Rv` are separate slots here");
    assert_eq!(vm.global(&layer.prog, "rv").map(|v| v.int()), Some(2));
}

/// FOUNDATION checkpoint 24: a stage hit now fires the trigger the map registered on that body.
/// The meter `b7F` reads the event data (`GetEventDamage` :15724, `GetEventDamageSource` :15731)
/// and adds the amount to `lY` (`:36286`, "set lY=lY+GetEventDamage()"), so one number pins that
/// the event carries the hit's amount. Its `wY[GetPlayerId]` branch needs `GetPlayerController`
/// (:18690), which is the checkpoint-24 native.
#[test]
fn a_stage_hit_fires_the_script_registered_damage_event() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", true);
    let max_level = BTreeMap::from([(A04M, 41), (A04Q, 41)]);
    let mut seed = 0xabcdef01u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut vm = (*layer.init).clone();
    let mut oi = 12_345;
    let spawned = layer.run_stage_spawn(Caps::CP24, &mut vm, &units, &max_level, 0, &mut oi, 0.0, &mut rng);
    assert!(spawned.unsupported.is_none() && spawned.error.is_none(), "{:?} {:?}", spawned.unsupported, spawned.error);
    let stage = SpellLayer::body_handle(&mut vm, &units, stage_body_key(0)).expect("stage handle");
    let army = SpellLayer::body_handle(&mut vm, &units, body_key(Body::Army(1))).expect("army handle");
    let before = vm.global(&layer.prog, "lY").map(|v| v.real()).unwrap_or(0.0);
    let ctx = EventCtx { trigger_unit: Some(stage), damage: 250.0, damage_source: Some(army), ..Default::default() };
    let d = layer.on_unit_event(Caps::CP24, &mut vm, &units, &max_level, stage, layer.damaged, ctx, &mut oi, 0.5, &mut rng);
    assert!(d.unsupported.is_none(), "{:?}", d.unsupported);
    assert!(d.error.is_none(), "{:?}", d.error);
    assert_eq!(d.fired, 1, "the body's own trigger ran");
    let after = vm.global(&layer.prog, "lY").map(|v| v.real()).unwrap_or(0.0);
    assert!((after - before - 250.0).abs() < 1e-3, "lY {before} -> {after}");
    // Under the checkpoint-23 caps the same event reaches `GetPlayerController` and rolls back.
    let mut vm = (*layer.init).clone();
    let mut oi = 12_345;
    let _ = layer.run_stage_spawn(Caps::CP24, &mut vm, &units, &max_level, 0, &mut oi, 0.0, &mut rng);
    let stage = SpellLayer::body_handle(&mut vm, &units, stage_body_key(0)).expect("stage handle");
    let army = SpellLayer::body_handle(&mut vm, &units, body_key(Body::Army(1))).expect("army handle");
    let ctx = EventCtx { trigger_unit: Some(stage), damage: 250.0, damage_source: Some(army), ..Default::default() };
    let d = layer.on_unit_event(Caps::CP23, &mut vm, &units, &max_level, stage, layer.damaged, ctx, &mut oi, 0.5, &mut rng);
    assert_eq!(d.unsupported.as_deref(), Some("GetPlayerController"));
}

/// FOUNDATION checkpoint 23: the trigger object is the VM's own, so `TriggerAddAction` and
/// `TriggerAddCondition` return the `triggeraction`/`triggercondition` the map stores, and
/// `TriggerRemoveAction`/`TriggerRemoveCondition`/`DestroyTrigger` take it away again
/// (common.j :15809-:15849, :13959; map sites :70256, :36622-:36625, :25155-:25156).
#[test]
fn a_trigger_action_and_condition_can_be_removed_and_the_trigger_destroyed() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::from([(A04M, 41)]);
    let mut rng = || 0.5;
    let prog = Program::parse(&[(
        "common.j",
        COMMON_J,
    ), ("Blizzard.j", BLIZZARD_J), ("t.j", "globals\n    integer hits=0\n    integer gates=0\nendglobals\n\
             function act takes nothing returns nothing\n    set hits=hits+1\nendfunction\n\
             function gate takes nothing returns boolean\n    set gates=gates+1\n    return true\nendfunction\n\
             function run takes nothing returns nothing\n\
             local trigger t=CreateTrigger()\n\
             local triggercondition c=TriggerAddCondition(t,Condition(function gate))\n\
             call TriggerEvaluate(t)\n\
             call TriggerRemoveCondition(t,c)\n\
             call TriggerEvaluate(t)\n\
             local triggeraction a=TriggerAddAction(t,function act)\n\
             call TriggerExecute(t)\n\
             call TriggerRemoveAction(t,a)\n\
             call TriggerExecute(t)\n\
             call TriggerAddAction(t,function act)\n\
             call DestroyTrigger(t)\n\
             call TriggerExecute(t)\n\
             endfunction\n")])
    .expect("program");
    let mut vm = VmState::new(&prog);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP23);
    let mut ex = Exec { prog: &prog };
    let run = prog.func("run").expect("run");
    ex.call(&mut host, &mut vm, run, Vec::new()).expect("run");
    let hits = vm.global(&prog, "hits").map(|v| v.int()).expect("hits");
    let gates = vm.global(&prog, "gates").map(|v| v.int()).expect("gates");
    // The condition ran once (the second evaluate had it removed); the action ran once (the
    // second execute had it removed, the third had the trigger destroyed with it).
    assert_eq!((hits, gates), (1, 1));
}

/// FOUNDATION checkpoint 24 report: the 400-dispatch sample under [`Caps::CP24`] next to the
/// checkpoint-23 one, per handler, plus what the stage script does. `cargo test -p or-ordr-core
/// --lib spell_cp24_report -- --ignored --nocapture`
#[test]
#[ignore]
fn spell_cp24_report() {
    let layer = layer_for_tests();
    for h in layer.handlers.values() {
        let (cp23, _, _) = sample_handler_with(layer, Caps::CP23, &h.unit, 100);
        let (cp24, rolled, errors) = sample_handler_with(layer, Caps::CP24, &h.unit, 100);
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!(
            "SPELLCP24\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            h.unit,
            h.name,
            h.line,
            cp23,
            cp24,
            errors.len(),
            h.ported_cp24(),
            h.missing_cp24.join(";"),
            rolled.join(";")
        );
    }
    // The map state the spawn functions read: the difficulty setup `A5t` (:4916) is reached
    // through the dialog code variable `Gpt` (:80807), so the port never runs it.
    for name in ["Rv", "dS", "HS", "OI"] {
        println!("SPELLCP24GLOBAL\t{name}\t{:?}", layer.init.global(&layer.prog, name));
    }
    let _units = sample_world(layer, "h013", true);
    let max_level = BTreeMap::from([(A04M, 41), (A04Q, 41)]);
    let mut seed = 0x5eedu64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut vm = (*layer.init).clone();
    let mut oi = 4_242;
    for index in 0..crate::story::STAGES.len() {
        let mut units = sample_world(layer, "h013", true);
        for u in units.iter_mut().filter(|u| matches!(u.body, Body::Stage)) {
            u.key = stage_body_key(index);
            u.type_id = type_id(crate::story::STAGES[index].unit);
        }
        let d = layer.run_stage_spawn(Caps::CP24, &mut vm, &units, &max_level, index, &mut oi, 0.0, &mut rng);
        let triggers = SpellLayer::body_handle(&mut vm, &units, stage_body_key(index));
        let triggers = triggers.map(|stage| Exec::unit_triggers(&vm, stage, layer.damaged).len());
        println!(
            "SPELLCP24STAGE\t{}\t{}\t{:?}\t{:?}\t{:?}\t{:?}\tRv={:?}\trv={:?}",
            index,
            crate::story::STAGES[index].spawn_fn,
            d.fired,
            triggers,
            d.unsupported,
            d.error,
            vm.global(&layer.prog, "Rv").map(|v| v.int()),
            vm.global(&layer.prog, "rv").map(|v| v.int())
        );
        for effect in &d.effects {
            println!("SPELLCP24EFFECT\t{index}\t{effect:?}");
        }
    }
    let units = sample_world(layer, "h013", true);
    let stage = SpellLayer::body_handle(&mut vm, &units, stage_body_key(0)).expect("stage handle");
    let army = SpellLayer::body_handle(&mut vm, &units, body_key(Body::Army(1))).expect("army handle");
    let before = vm.global(&layer.prog, "lY").map(|v| v.real()).unwrap_or(0.0);
    let ctx = EventCtx { trigger_unit: Some(stage), damage: 1234.0, damage_source: Some(army), ..Default::default() };
    let d = layer.on_unit_event(Caps::CP24, &mut vm, &units, &max_level, stage, layer.damaged, ctx, &mut oi, 1.0, &mut rng);
    let after = vm.global(&layer.prog, "lY").map(|v| v.real()).unwrap_or(0.0);
    println!("SPELLCP24EVENT\t{:?}\t{:?}\t{}\t{}\t{}\t{:?}", d.unsupported, d.error, d.fired, before, after, d.effects);
}

/// FOUNDATION checkpoint 23 coverage report: the 400-dispatch sample under [`Caps::CP23`] next to
/// the checkpoint-22 one, per handler. `cargo test -p or-ordr-core --lib spell_cp23_report --
/// --ignored --nocapture`
#[test]
#[ignore]
fn spell_cp23_report() {
    let layer = layer_for_tests();
    for h in layer.handlers.values() {
        let (cp22, _, _) = sample_handler_with(layer, Caps::CP22, &h.unit, 100);
        let (cp23, rolled, errors) = sample_handler_with(layer, Caps::CP23, &h.unit, 100);
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!(
            "SPELLCP23\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            h.unit,
            h.name,
            h.line,
            cp22,
            cp23,
            errors.len(),
            h.ported_cp23(),
            h.missing_cp23.join(";"),
            rolled.join(";")
        );
    }
}

/// FOUNDATION checkpoint 33 report: the 400-dispatch sample under [`Caps::CP33`] next to
/// [`Caps::CP32`], the census of the rollbacks that remain, and - for each handler still short
/// of 400 - the JASS line its first rollback stops at, so a later batch can go straight to the
/// call site.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp33_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp33_report() {
    let layer = layer_for_tests();
    let mut clean32: Vec<&str> = Vec::new();
    let mut clean33: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut lines = String::new();
    for h in layer.handlers.values() {
        let (cp32, _, _) = sample_handler_with(layer, Caps::CP32, &h.unit, 100);
        let (cp33, rolled, errors) = sample_handler_with(layer, Caps::CP33, &h.unit, 100);
        if cp32 == 400 {
            clean32.push(h.unit.as_str());
        }
        if cp33 == 400 {
            clean33.push(h.unit.as_str());
        }
        if cp33 != 400 {
            for key in rolled.keys() {
                *census.entry(key.clone()).or_insert(0) += 1;
            }
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            lines.push_str(&format!(
                "SPELLCP33\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                h.unit,
                h.name,
                h.line,
                cp32,
                cp33,
                errors.len(),
                errors.first(),
                rolled.join(";")
            ));
        }
    }
    let added: Vec<&str> = clean33.iter().copied().filter(|u| !clean32.contains(u)).collect();
    let dropped: Vec<&str> = clean32.iter().copied().filter(|u| !clean33.contains(u)).collect();
    let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    println!(
        "SPELLCP33ALL clean32={} clean33={} added={added:?} dropped={dropped:?} census={}",
        clean32.len(),
        clean33.len(),
        census.join(" | ")
    );
    print!("{lines}");
}

/// FOUNDATION checkpoint 34 report: the 400-dispatch sample under [`Caps::CP34`] next to
/// [`Caps::CP33`], the census of the rollbacks that remain, and - for each handler still short
/// of 400 - the JASS line its first rollback stops at.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp34_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp34_report() {
    let layer = layer_for_tests();
    let mut clean33: Vec<&str> = Vec::new();
    let mut clean34: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut lines = String::new();
    for h in layer.handlers.values() {
        let (cp33, _, _) = sample_handler_with(layer, Caps::CP33, &h.unit, 100);
        let (cp34, rolled, errors) = sample_handler_with(layer, Caps::CP34, &h.unit, 100);
        if cp33 == 400 {
            clean33.push(h.unit.as_str());
        }
        if cp34 == 400 {
            clean34.push(h.unit.as_str());
        }
        if cp34 != 400 {
            for key in rolled.keys() {
                *census.entry(key.clone()).or_insert(0) += 1;
            }
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            lines.push_str(&format!(
                "SPELLCP34\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                h.unit,
                h.name,
                h.line,
                cp33,
                cp34,
                errors.len(),
                errors.first(),
                rolled.join(";")
            ));
        }
    }
    let added: Vec<&str> = clean34.iter().copied().filter(|u| !clean33.contains(u)).collect();
    let dropped: Vec<&str> = clean33.iter().copied().filter(|u| !clean34.contains(u)).collect();
    let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    println!(
        "SPELLCP34ALL clean33={} clean34={} added={added:?} dropped={dropped:?} census={}",
        clean33.len(),
        clean34.len(),
        census.join(" | ")
    );
    print!("{lines}");
}

/// FOUNDATION checkpoint 37 report: the 400-dispatch sample under [`Caps::CP37`] next to
/// [`Caps::CP36`], the census of the rollbacks that remain, the JASS line each remaining handler
/// stops at, and - for each handler the configuration newly finishes - which answer it needed.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp37_report -- --ignored --nocapture
/// ```
///
/// The knobs are the checkpoint-36 probe's, under its own prefix: `CP37_SHORT_ONLY=1` visits only
/// the handlers [`SAMPLED_CLEAN`] does not already hold, `CP37_FROM`/`CP37_TO` bound the visited
/// handlers by index and `CP37_ATTR=1` adds the per-answer attribution. With no knob set the run
/// is the whole sample.
#[test]
#[ignore]
fn spell_cp37_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP37_FROM", 0), env_num("CP37_TO", usize::MAX));
    let short_only = std::env::var("CP37_SHORT_ONLY").is_ok();
    let clean_only = std::env::var("CP37_CLEAN_ONLY").is_ok();
    let one_column = std::env::var("CP37_ONE").is_ok();
    let attr = std::env::var("CP37_ATTR").is_ok();
    let whole = from == 0 && to == usize::MAX && !short_only;
    let mut clean36: Vec<&str> = Vec::new();
    let mut clean37: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if clean_only && !SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp36 = if one_column { 0 } else { sample_handler_with(layer, Caps::CP36, &h.unit, 100).0 };            let (cp37, rolled, errors) = sample_handler_with(layer, Caps::CP37, &h.unit, 100);
        if cp36 == 400 {
            clean36.push(h.unit.as_str());
        }
        if cp37 == 400 {
            clean37.push(h.unit.as_str());
            if cp36 != 400 {
                added.push(h.unit.as_str());
                println!("SPELLCP37ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp36, cp37);
                if attr {
                    for (label, caps) in [
                        ("motion", Caps { body_motion: false, ..Caps::CP37 }),
                        ("stacks", Caps { lane_stacks: false, ..Caps::CP37 }),
                        ("facing", Caps { facing_ex: false, unit_look: false, ..Caps::CP37 }),
                        ("none", Caps::CP36),
                    ] {
                        let (n, _, _) = sample_handler_with(layer, caps, &h.unit, 100);
                        println!("SPELLCP37ATTR\t{}\t{}\t{}", h.unit, label, n);
                    }
                }
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP37, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP37, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP37\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp36, cp37, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean36.iter().copied().filter(|u| !clean37.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP37ALL clean36={} clean37={} added={added:?} dropped={dropped:?} census={}",
            clean36.len(),
            clean37.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP37SLICE from={from} to={to} short_only={short_only} clean37={} added={added:?} census={census:?}", clean37.len());
    }
}

/// FOUNDATION checkpoint 38 report: the 400-dispatch sample under [`Caps::CP38`] next to
/// [`Caps::CP37`], the census of the rollbacks that remain, the JASS line each remaining handler
/// stops at, and - for each handler the configuration newly finishes - which answer it needed.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp38_report -- --ignored --nocapture
/// ```
///
/// The knobs are the checkpoint-37 probe's, under its own prefix: `CP38_SHORT_ONLY=1` visits only
/// the handlers [`SAMPLED_CLEAN`] does not already hold, `CP38_FROM`/`CP38_TO` bound the visited
/// handlers by index and `CP38_ATTR=1` adds the per-answer attribution. With no knob set the run is
/// the whole sample.
#[test]
#[ignore]
fn spell_cp38_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP38_FROM", 0), env_num("CP38_TO", usize::MAX));
    let short_only = std::env::var("CP38_SHORT_ONLY").is_ok();
    let one_column = std::env::var("CP38_ONE").is_ok();
    let attr = std::env::var("CP38_ATTR").is_ok();
    let whole = from == 0 && to == usize::MAX && !short_only;
    let mut clean37: Vec<&str> = Vec::new();
    let mut clean38: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp37 = if one_column { 0 } else { sample_handler_with(layer, Caps::CP37, &h.unit, 100).0 };
        let (cp38, rolled, errors) = sample_handler_with(layer, Caps::CP38, &h.unit, 100);
        if cp37 == 400 {
            clean37.push(h.unit.as_str());
        }
        if cp38 == 400 {
            clean38.push(h.unit.as_str());
            if cp37 != 400 {
                added.push(h.unit.as_str());
                println!("SPELLCP38ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp37, cp38);
                if attr {
                    for (label, caps) in [
                        ("buff", Caps { buff_count: false, ..Caps::CP38 }),
                        ("text", Caps { text_tag: false, ..Caps::CP38 }),
                        ("aura", Caps { armor_aura: false, ..Caps::CP38 }),
                        ("none", Caps::CP37),
                    ] {
                        let (n, _, _) = sample_handler_with(layer, caps, &h.unit, 100);
                        println!("SPELLCP38ATTR\t{}\t{}\t{}", h.unit, label, n);
                    }
                }
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP38, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP38, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP38\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp37, cp38, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean37.iter().copied().filter(|u| !clean38.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP38ALL clean37={} clean38={} added={added:?} dropped={dropped:?} census={}",
            clean37.len(),
            clean38.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP38SLICE from={from} to={to} short_only={short_only} clean38={} added={added:?} census={census:?}", clean38.len());
    }
}

/// FOUNDATION checkpoint 36 report: the 400-dispatch sample under [`Caps::CP36`] next to
/// [`Caps::CP35`], the census of the rollbacks that remain, the JASS line each remaining handler
/// stops at, and - for each handler the configuration newly finishes - which of the three answers
/// it needed.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp36_report -- --ignored --nocapture
/// ```
///
/// The sample is deterministic (one `OI` seed per dispatch index, the same fresh world per
/// target), so a partial run measures the same numbers the full one would. Two environment knobs
/// exist so the authoring host - which has less memory than a runner - can take it in slices:
/// `CP36_SHORT_ONLY=1` visits only the handlers [`SAMPLED_CLEAN`] does not already hold (a
/// handler the checkpoint-35 set holds cannot call one of these three natives without rolling
/// back, so its path is unchanged), and `CP36_FROM`/`CP36_TO` bound the visited handlers by
/// index. `CP36_ATTR=1` adds the per-answer attribution. With no knob set the run is the whole
/// sample.
#[test]
#[ignore]
fn spell_cp36_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP36_FROM", 0), env_num("CP36_TO", usize::MAX));
    let short_only = std::env::var("CP36_SHORT_ONLY").is_ok();
    let attr = std::env::var("CP36_ATTR").is_ok();
    let whole = from == 0 && to == usize::MAX && !short_only;
    let mut clean35: Vec<&str> = Vec::new();
    let mut clean36: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let (cp35, _, _) = sample_handler_with(layer, Caps::CP35, &h.unit, 100);
        let (cp36, rolled, errors) = sample_handler_with(layer, Caps::CP36, &h.unit, 100);
        if cp35 == 400 {
            clean35.push(h.unit.as_str());
        }
        if cp36 == 400 {
            clean36.push(h.unit.as_str());
            if cp35 != 400 {
                added.push(h.unit.as_str());
                println!("SPELLCP36ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp35, cp36);
                if attr {
                    for (label, caps) in [
                        ("null", Caps { body_show: false, body_facing: false, ..Caps::CP36 }),
                        ("show", Caps { null_create: false, body_facing: false, ..Caps::CP36 }),
                        ("facing", Caps { null_create: false, body_show: false, ..Caps::CP36 }),
                        ("none", Caps::CP35),
                    ] {
                        let (n, _, _) = sample_handler_with(layer, caps, &h.unit, 100);
                        println!("SPELLCP36ATTR\t{}\t{}\t{}", h.unit, label, n);
                    }
                }
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP36, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP36, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP36\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp35, cp36, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean35.iter().copied().filter(|u| !clean36.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP36ALL clean35={} clean36={} added={added:?} dropped={dropped:?} census={}",
            clean35.len(),
            clean36.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP36SLICE from={from} to={to} short_only={short_only} short={} clean36={} added={added:?} census={:?}",
            clean35.len() + clean36.len() - added.len(), clean36.len(), census);
    }
}

/// FOUNDATION checkpoint 35 report: the 400-dispatch sample under [`Caps::CP35`] next to
/// [`Caps::CP34`], the census of the rollbacks that remain, the JASS line each remaining handler
/// first stops at, and - for each handler the configuration newly finishes - which of the three
/// answers it needed.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp35_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp35_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut clean34: Vec<&str> = Vec::new();
    let mut clean35: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut lines = String::new();
    for h in layer.handlers.values() {
        let (cp34, _, _) = sample_handler_with(layer, Caps::CP34, &h.unit, 100);
        let (cp35, rolled, errors) = sample_handler_with(layer, Caps::CP35, &h.unit, 100);
        if cp34 == 400 {
            clean34.push(h.unit.as_str());
        }
        if cp35 == 400 {
            clean35.push(h.unit.as_str());
        }
        if cp35 != 400 {
            for key in rolled.keys() {
                *census.entry(key.clone()).or_insert(0) += 1;
            }
            let units = sample_world(layer, &h.unit, false);
            let mut vm = (*layer.init).clone();
            let mut oi = 1;
            let d = layer.on_attack_with(Caps::CP35, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
            let (mut where_, mut line) = ("attack", vm.line);
            if d.unsupported.is_none() && d.error.is_none() {
                let mut tt = 0.0;
                while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                    tt += 0.1;
                    let td = layer.run_timers_with(Caps::CP35, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                    if td.rolled_back.first().is_some() {
                        where_ = "timer";
                        line = vm.line;
                        break;
                    }
                }
            }
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            lines.push_str(&format!("SPELLCP35\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n", h.unit, h.name, h.line, cp34, cp35, where_, line, errors.first(), rolled.join(";")));
        }
    }
    let added: Vec<&str> = clean35.iter().copied().filter(|u| !clean34.contains(u)).collect();
    let dropped: Vec<&str> = clean34.iter().copied().filter(|u| !clean35.contains(u)).collect();
    let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    println!("SPELLCP35ALL clean34={} clean35={} added={added:?} dropped={dropped:?} census={}", clean34.len(), clean35.len(), census.join(" | "));
    print!("{lines}");
    // Which of the three answers each newly clean handler needed.
    for unit in added.iter() {
        for (label, caps) in [
            ("tech", Caps { thunderbolt: false, carrion_wave: false, ..Caps::CP35 }),
            ("bolt", Caps { tech_reads: false, carrion_wave: false, ..Caps::CP35 }),
            ("wave", Caps { tech_reads: false, thunderbolt: false, ..Caps::CP35 }),
            ("none", Caps::CP34),
        ] {
            let (n, rolled, _) = sample_handler_with(layer, caps, unit, 100);
            let keys: Vec<&String> = rolled.keys().collect();
            println!("CP35ATTR\t{unit}\t{label}\t{n}\t{keys:?}");
        }
    }
}

/// FOUNDATION checkpoint 22 coverage report: the 400-dispatch sample under [`Caps::CP22`], the
/// configuration checkpoint 22 measured [`SAMPLED_CLEAN`] under, printed per handler next to the
/// pinned measurement so a native's effect on the set is one run away.
/// `cargo test -p or-ordr-core --lib spell_cp22_report -- --ignored --nocapture`
#[test]
#[ignore]
fn spell_cp22_report() {
    let layer = layer_for_tests();
    for h in layer.handlers.values() {
        let (pinned, _, _) = sample_handler_with(layer, Caps::PINNED, &h.unit, 100);
        let (cp22, rolled, errors) = sample_handler_with(layer, Caps::CP22, &h.unit, 100);
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!(
            "SPELLCP22\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            h.unit,
            h.name,
            h.line,
            pinned,
            cp22,
            errors.len(),
            h.ported_cp22(),
            h.missing_cp22.join(";"),
            rolled.join(";")
        );
    }
}

/// FOUNDATION checkpoint 25 coverage report: the 400-dispatch sample under [`Caps::CP25`]
/// against the pinned and checkpoint-24 columns, with every rollback that is still hit.
/// `cargo test -p or-ordr-core --lib spell_cp25_report -- --ignored --nocapture`
#[test]
#[ignore]
fn spell_cp25_report() {
    let layer = layer_for_tests();
    for h in layer.handlers.values() {
        let (cp24, _, _) = sample_handler_with(layer, Caps::CP24, &h.unit, 100);
        let (cp25, rolled, errors) = sample_handler_with(layer, Caps::CP25, &h.unit, 100);
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!(
            "SPELLCP25\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            h.unit,
            h.name,
            h.line,
            cp24,
            cp25,
            errors.len(),
            h.ported_cp25(),
            h.missing_cp25.join(";"),
            rolled.join(";")
        );
    }
}

/// FOUNDATION checkpoint 26 report: the same 400-dispatch sample under [`Caps::CP26`] next to
/// [`Caps::CP25`], with the rollbacks that remain.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp26_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp26_report() {
    let layer = layer_for_tests();
    let mut clean25: Vec<&str> = Vec::new();
    let mut clean26: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut lines = String::new();
    for h in layer.handlers.values() {
        let (cp25, _, _) = sample_handler_with(layer, Caps::CP25, &h.unit, 100);
        let (cp26, rolled, errors) = sample_handler_with(layer, Caps::CP26, &h.unit, 100);
        if cp25 == 400 {
            clean25.push(h.unit.as_str());
        }
        if cp26 == 400 {
            clean26.push(h.unit.as_str());
        }
        if cp26 != 400 {
            for key in rolled.keys() {
                *census.entry(key.clone()).or_insert(0) += 1;
            }
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            lines.push_str(&format!(
                "SPELLCP26\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                h.unit,
                h.name,
                h.line,
                cp25,
                cp26,
                errors.len(),
                errors.first(),
                rolled.join(";")
            ));
        }
    }
    let added: Vec<&str> = clean26.iter().copied().filter(|u| !clean25.contains(u)).collect();
    let dropped: Vec<&str> = clean25.iter().copied().filter(|u| !clean26.contains(u)).collect();
    let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    println!(
        "SPELLCP26 clean25={} clean26={} added={added:?} dropped={dropped:?} census={}",
        clean25.len(),
        clean26.len(),
        census.join(" | ")
    );
    print!("{lines}");
}

/// FOUNDATION checkpoint 29 report: the same 400-dispatch sample under [`Caps::CP29`] next to
/// [`Caps::CP28`], with the rollbacks that remain.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp29_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp29_report() {
    let layer = layer_for_tests();
    let mut clean28: Vec<&str> = Vec::new();
    let mut clean29: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut lines = String::new();
    for h in layer.handlers.values() {
        let (cp28, _, _) = sample_handler_with(layer, Caps::CP28, &h.unit, 100);
        let (cp29, rolled, errors) = sample_handler_with(layer, Caps::CP29, &h.unit, 100);
        if cp28 == 400 {
            clean28.push(h.unit.as_str());
        }
        if cp29 == 400 {
            clean29.push(h.unit.as_str());
        }
        if cp29 != 400 {
            for key in rolled.keys() {
                *census.entry(key.clone()).or_insert(0) += 1;
            }
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            lines.push_str(&format!(
                "SPELLCP29\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                h.unit,
                h.name,
                h.line,
                cp28,
                cp29,
                errors.len(),
                errors.first(),
                rolled.join(";")
            ));
        }
    }
    let added: Vec<&str> = clean29.iter().copied().filter(|u| !clean28.contains(u)).collect();
    let dropped: Vec<&str> = clean28.iter().copied().filter(|u| !clean29.contains(u)).collect();
    let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    println!(
        "SPELLCP29 clean28={} clean29={} added={added:?} dropped={dropped:?} census={}",
        clean28.len(),
        clean29.len(),
        census.join(" | ")
    );
    print!("{lines}");
}

/// FOUNDATION checkpoint 28 report: the same 400-dispatch sample under [`Caps::CP28`] next to
/// [`Caps::CP27`], with the rollbacks that remain.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp28_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp28_report() {
    let layer = layer_for_tests();
    let mut clean27: Vec<&str> = Vec::new();
    let mut clean28: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut lines = String::new();
    for h in layer.handlers.values() {
        let (cp27, _, _) = sample_handler_with(layer, Caps::CP27, &h.unit, 100);
        let (cp28, rolled, errors) = sample_handler_with(layer, Caps::CP28, &h.unit, 100);
        if cp27 == 400 {
            clean27.push(h.unit.as_str());
        }
        if cp28 == 400 {
            clean28.push(h.unit.as_str());
        }
        if cp28 != 400 {
            for key in rolled.keys() {
                *census.entry(key.clone()).or_insert(0) += 1;
            }
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            lines.push_str(&format!(
                "SPELLCP28\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                h.unit,
                h.name,
                h.line,
                cp27,
                cp28,
                errors.len(),
                errors.first(),
                rolled.join(";")
            ));
        }
    }
    let added: Vec<&str> = clean28.iter().copied().filter(|u| !clean27.contains(u)).collect();
    let dropped: Vec<&str> = clean27.iter().copied().filter(|u| !clean28.contains(u)).collect();
    let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    println!(
        "SPELLCP28 clean27={} clean28={} added={added:?} dropped={dropped:?} census={}",
        clean27.len(),
        clean28.len(),
        census.join(" | ")
    );
    print!("{lines}");
}

/// FOUNDATION checkpoint 27 coverage report: the same 400-dispatch sample under [`Caps::CP27`]
/// next to [`Caps::CP26`], with the rollbacks that remain.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp27_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp27_report() {
    let layer = layer_for_tests();
    let mut clean26: Vec<&str> = Vec::new();
    let mut clean27: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut lines = String::new();
    for h in layer.handlers.values() {
        let (cp26, _, _) = sample_handler_with(layer, Caps::CP26, &h.unit, 100);
        let (cp27, rolled, errors) = sample_handler_with(layer, Caps::CP27, &h.unit, 100);
        if cp26 == 400 {
            clean26.push(h.unit.as_str());
        }
        if cp27 == 400 {
            clean27.push(h.unit.as_str());
        }
        if cp27 != 400 {
            for key in rolled.keys() {
                *census.entry(key.clone()).or_insert(0) += 1;
            }
            let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
            lines.push_str(&format!(
                "SPELLCP27\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
                h.unit,
                h.name,
                h.line,
                cp26,
                cp27,
                errors.len(),
                errors.first(),
                rolled.join(";")
            ));
        }
    }
    let added: Vec<&str> = clean27.iter().copied().filter(|u| !clean26.contains(u)).collect();
    let dropped: Vec<&str> = clean26.iter().copied().filter(|u| !clean27.contains(u)).collect();
    let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    println!(
        "SPELLCP27 clean26={} clean27={} added={added:?} dropped={dropped:?} census={}",
        clean26.len(),
        clean27.len(),
        census.join(" | ")
    );
    print!("{lines}");
}

/// FOUNDATION checkpoint 30: `targets allowed` reads every parent's `targType` from the CASC
/// `UnitData.slk` column ([`crate::unit::BASE_TARGETED_AS_ROWS`]). `Hvwd` - the parent of every
/// `H###` hero body - is the one the inline list had left out, which is why a cast at a hero body
/// answered `target's targeted-as is unknown` and `H0BX`/`H0BY` stopped there.
#[test]
fn every_parent_answers_its_unit_data_targeted_as_word() {
    assert_eq!(crate::unit::BASE_TARGETED_AS_ROWS.len(), 16);
    assert_eq!(crate::unit::base_targeted_as("Hvwd"), Some("ground"));
    assert_eq!(crate::unit::base_targeted_as("hbla"), Some("structure"));
    assert_eq!(crate::unit::base_targeted_as("nope"), None);
    let map = MapData::global().expect("map");
    // The four bodies whose handlers cast at a world unit.
    for raw in ["H0BX", "H0BY", "H090", "h02U"] {
        assert!(map.spell_classes(raw).contains("targ:ground"), "{raw} {raw}");
    }
    // A type's own `utar` still wins over its parent's word, and may name two.
    assert!(map.spell_classes("h088").contains("targ:air") && map.spell_classes("h088").contains("targ:ground"));
    // The dummy types name `air` themselves.
    assert!(map.spell_classes("e068").contains("targ:air") && !map.spell_classes("e068").contains("targ:ground"));
}

/// FOUNDATION checkpoint 30: the bear-form pair `lXt`/`Fgt` add and remove in two consecutive
/// statements. The add lands the row at level 1, the remove takes it away, and the body's own
/// `uabi` row `A0V8` starts where the engine starts it (level 1), so the script's
/// `IncUnitAbilityLevel` reaches the 2 its `==2` tests look for.
#[test]
fn the_bear_form_pair_adds_and_removes_a_row_on_a_body() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "H0BX", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army");
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP30);
    fn level(host: &mut WorldHost, ex: &mut Exec, vm: &mut VmState, unit: u32, ability: i32) -> Value {
        host.native(ex, vm, "GetUnitAbilityLevel", &[Value::Handle(unit), Value::Int(ability)]).expect("level")
    }
    assert_eq!(level(&mut host, &mut ex, &mut vm, army, A0V2), Value::Int(0), "neither body's uabi names the pair");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(army), Value::Int(A0V2)]).expect("add"), Value::Bool(true));
    assert_eq!(level(&mut host, &mut ex, &mut vm, army, A0V2), Value::Int(1));
    assert_eq!(host.native(&mut ex, &mut vm, "UnitRemoveAbility", &[Value::Handle(army), Value::Int(A0V2)]).expect("remove"), Value::Bool(true));
    assert_eq!(level(&mut host, &mut ex, &mut vm, army, A0V2), Value::Int(0), "the pair leaves the body as it was");
    // The second removal finds nothing to remove (common.j :18739 returns false then).
    assert_eq!(host.native(&mut ex, &mut vm, "UnitRemoveAbility", &[Value::Handle(army), Value::Int(A0V2)]).expect("remove"), Value::Bool(false));
    assert!(host.effects.iter().any(|e| matches!(e, Effect::Level { ability, level: 1, .. } if *ability == A0V2)));
    assert!(host.effects.iter().any(|e| matches!(e, Effect::Level { ability, level: 0, .. } if *ability == A0V2)));
    // `A0V8` is in `H0BX`'s own `uabi` (level 1), and the handler's increment makes it 2.
    assert_eq!(level(&mut host, &mut ex, &mut vm, army, A0V8), Value::Int(1));
    assert_eq!(host.native(&mut ex, &mut vm, "IncUnitAbilityLevel", &[Value::Handle(army), Value::Int(A0V8)]).expect("inc"), Value::Int(2));
    assert_eq!(level(&mut host, &mut ex, &mut vm, army, A0V8), Value::Int(2), "the branch `Fgt`/`lXt` test for");
    // `A0V9` is write-only; `SetUnitAbilityLevel` clamps to the row's `alev` 3.
    assert_eq!(
        host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(army), Value::Int(A0V9), Value::Int(9)]).expect("level"),
        Value::Int(3)
    );
    // Under the checkpoint-29 caps neither native answers at all.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP29);
    match host.native(&mut ex, &mut vm, "UnitRemoveAbility", &[Value::Handle(army), Value::Int(A0V2)]) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("remove under the checkpoint-29 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 30: an `AUin` point cast, the map's `dreadlordinferno` dummy. All 96 of
/// the map's `AUin` rows set damage 0, impact delay 0 and a 0.01 s summon of `h0C5`, so what the
/// cast does is stun every enemy body in its `aare` for `adur` (`ahdu` on a hero).
#[test]
fn an_inferno_point_cast_stuns_the_enemies_in_its_area() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let cast = layer.casts.get(&type_id("A0Q6")).expect("A0Q6").clone();
    assert_eq!((cast.kind, cast.order.as_str()), (CastKind::Inferno, "dreadlordinferno"));
    let lv = &cast.levels[0];
    assert_eq!((lv.data_a, lv.impact_delay, lv.area), (0.0, 0.0, 650.0));
    assert!((lv.dur - 1.6).abs() < 1e-6 && (lv.hero_dur - 0.32).abs() < 1e-6);
    assert_eq!(lv.summon, type_id("h0C5"));
    let lane = units.iter().find(|u| u.body == Body::Lane(0)).expect("lane");
    let (x, y) = (lane.x, lane.y);
    // `CreateUnitAtLoc(go,$65303638,...)`: a `Player(4)` dummy at the point, holding the row.
    let dummy = vm.new_unit(VmUnit {
        type_id: type_id("e068"),
        owner: 4,
        x,
        y,
        facing: 0.0,
        abilities: BTreeMap::from([(type_id("A0Q6"), 1)]).into(),
        ..Default::default()
    });
    let args = [dummy, Value::Str(Arc::from("dreadlordinferno")), Value::Real(x), Value::Real(y)];
    let before = vm.handles.len();
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP30);
    assert_eq!(host.native(&mut ex, &mut vm, "IssuePointOrder", &args).expect("cast"), Value::Bool(true));
    // Both lane rows are inside 650 of the point and are enemies of `Player(4)`; the army is its
    // ally and the stage is out of range.
    let stuns: Vec<(u64, f64)> = host.effects.iter().filter_map(|e| match e {
        Effect::Buff { key, id: 0, buff, .. } if matches!(buff.kind, BuffKind::Stun) => Some((*key, buff.until - buff.from)),
        _ => None,
    }).collect();
    assert_eq!(stuns.len(), 2, "{stuns:?}");
    assert_eq!(stuns.iter().map(|(k, _)| *k).collect::<BTreeSet<_>>(), BTreeSet::from([lane_key(0, 1), lane_key(1, 2)]));
    assert!(stuns.iter().all(|(_, secs)| (*secs - 1.6).abs() < 1e-4));
    assert!(vm.handles.len() > before, "the row's `h0C5` summon");
    // Under the checkpoint-29 caps the cast is not answered.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP29);
    match host.native(&mut ex, &mut vm, "IssuePointOrder", &args) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("inferno under the checkpoint-29 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 30 report: the same 400-dispatch sample under [`Caps::CP30`] next to
/// [`Caps::CP29`], with the rollbacks that remain.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp30_report -- --ignored --nocapture
/// ```
///
/// The checkpoint-29 column is not checkpoint 29's 92: the ability tables are not behind a
/// [`Caps`] field, so the 34 dummy types whose only ability is an `AUin` row open in both
/// columns (see the [`SAMPLED_CLEAN`] note).
#[test]
#[ignore]
fn spell_cp30_report() {
    let layer = layer_for_tests();
    let mut clean29: Vec<&str> = Vec::new();
    let mut clean30: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut lines = String::new();
    for h in layer.handlers.values() {
        let (cp29, _, _) = sample_handler_with(layer, Caps::CP29, &h.unit, 100);
        let (cp30, rolled, errors) = sample_handler_with(layer, Caps::CP30, &h.unit, 100);
        if cp29 == 400 {
            clean29.push(h.unit.as_str());
        }
        if cp30 == 400 {
            clean30.push(h.unit.as_str());
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        lines.push_str(&format!(
            "CP30\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\n",
            h.unit,
            h.name,
            h.line,
            cp29,
            cp30,
            errors.len(),
            errors.first(),
            rolled.join(";")
        ));
    }
    let added: Vec<&str> = clean30.iter().copied().filter(|u| !clean29.contains(u)).collect();
    let dropped: Vec<&str> = clean29.iter().copied().filter(|u| !clean30.contains(u)).collect();
    let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    println!(
        "SPELLCP30 clean29={} clean30={} added={added:?} dropped={dropped:?} census={}",
        clean29.len(),
        clean30.len(),
        census.join(" | ")
    );
    print!("{lines}");
}

/// FOUNDATION checkpoint 31: a body's own `Absk` row is what a `berserk` order casts. The map's
/// shape is `UnitAddAbility(u,A0A1)` one statement before `IssueImmediateOrder(u,"berserk")`
/// (`:58497-:58499`, and `:64824-:64830` in the same function's other branch), and the row's own
/// numbers are the `bsk3` damage-taken increase for its `adur` seconds.
#[test]
fn a_berserk_order_lands_the_absks_damage_taken() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "H0BX", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
    let order = || Value::Str(Arc::from("berserk"));
    // A body that does not carry an `Absk` row does not answer the order: the engine refuses a
    // cast for an ability the unit does not have (the rule `metamorphosis` already follows).
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), order()]).expect("no row"),
        Value::Bool(false)
    );
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(army), Value::Int(A0A1)]).expect("add"), Value::Bool(true));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), order()]).expect("cast"),
        Value::Bool(true)
    );
    let landed: Vec<(i32, Buff)> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Buff { id, buff, .. } if matches!(buff.kind, BuffKind::Berserk { .. }) => Some((*id, *buff)),
            _ => None,
        })
        .collect();
    assert_eq!(landed.len(), 1, "{landed:?}");
    assert_eq!(landed[0].0, type_id("B06J"), "the row's own `abuf`");
    assert_eq!(landed[0].1.kind, BuffKind::Berserk { damage_taken: 0.1 }, "A0A1's `bsk3`");
    assert!((landed[0].1.until - landed[0].1.from - 300.0).abs() < 1e-6, "A0A1's `adur`");
    // Under the checkpoint-30 caps the cast is not answered at all.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP30);
    match host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[Value::Handle(army), order()]) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("berserk under the checkpoint-30 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 31: `stop` is the engine's "stop current action"
/// (`docs/engine-external-evidence.md` `engine-external:jassdoc-order-ids`, `Stop current action
/// aka "stop", 851972`), so a dummy the port gave no movement order answers it and its recorded
/// order is cleared. `Mko` (:20748) is the script's own use, the order at :20757: a player short
/// of trait points has the unit's order cancelled.
#[test]
fn a_stop_order_cancels_the_order_and_nothing_else() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
    let player = vm.player(4);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("dummy");
    let stop = || Value::Str(Arc::from("stop"));
    assert_eq!(host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[dummy.clone(), stop()]).expect("stop"), Value::Bool(true));
    assert!(host.effects.is_empty(), "a dummy's stop changes no number: {:?}", host.effects);
    // Under the checkpoint-30 caps it is still the refused base order.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP30);
    match host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[dummy, stop()]) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("stop under the checkpoint-30 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 31: the map's aura carrier is a `h0F5` dummy at a point, an `AOae` row
/// written onto it and a `UnitApplyTimedLife` (`:23556-:23558` for `A0SK`), so the port keeps an
/// area that expires with the dummy rather than a buff on whatever stood inside it then.
#[test]
fn an_aoae_row_on_a_timed_dummy_is_an_aura_area() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let row = type_id("A0SK");
    let spec = *layer.auras.get(&row).expect("A0SK is an admitted dummy aura");
    assert_eq!(spec.radius, 800.0, "the row's own `aare`");
    assert!((spec.move_speed + 0.1).abs() < 1e-6 && spec.attack_speed == 0.0, "{spec:?}");
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
    let player = vm.player(4);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
        .expect("carrier");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(row)]).expect("aura row"), Value::Bool(true));
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitApplyTimedLife", &[dummy, Value::Int(type_id("Bwhe")), Value::Real(2.0)]).expect("timed life"),
        Value::Null
    );
    host.collect_auras(&vm).expect("auras");
    let sources: Vec<AuraSource> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Aura { source, .. } => Some(*source),
            _ => None,
        })
        .collect();
    assert_eq!(sources.len(), 1, "{sources:?}");
    assert_eq!((sources[0].x, sources[0].y, sources[0].radius), (100.0, 50.0, 800.0));
    assert!(sources[0].covers(300.0, 50.0, 1.0) && !sources[0].covers(1000.0, 50.0, 1.0), "the row's radius");
    assert!(sources[0].active(1.9) && !sources[0].active(2.1), "the dummy's timed life");
}

/// FOUNDATION checkpoint 31: the three unit types whose whole kit is one admitted aura row are
/// dummies the port can place (`e03Y` `A045`, `e00K` `A089`, `e03U` `A0J0`). A type that also
/// carries an unmodelled row stays out - `e0AE`'s `A0VM` is a friendly `AOae` buff aura, and
/// `e05Q`'s `A05X` is an `ANab` (Acid Bomb) cast the port does not model.
///
/// FOUNDATION checkpoint 38: `e03D` joins them - its two rows are an `AUin` cast and an `AHad`
/// armour aura, both of which the layer now admits - and an `AHad` row is in the aura table with
/// its own `Had1` (a negative armour delta) while an `AOae` one keeps a zero `armor`.
///
/// FOUNDATION checkpoint 39: `e05Q` is placed too, but through the *order-only* table rather than
/// this one - its `A05X` is an `ANab` (Acid Bomb) active, which checkpoint 39 admits as a row that
/// does nothing until ordered and refuses at the order. Its `A05Y` armour aura is still the row the
/// type is a carrier for.
#[test]
fn a_unit_whose_kit_is_one_aura_row_is_a_dummy_the_port_places() {
    let map = MapData::global().expect("map");
    let kits = map.spell_dummy_kits();
    assert_eq!(kits.get(&type_id("e03Y")), Some(&vec![type_id("A045")]));
    assert_eq!(kits.get(&type_id("e00K")), Some(&vec![type_id("A089")]));
    assert_eq!(kits.get(&type_id("e03U")), Some(&vec![type_id("A0J0")]));
    assert_eq!(kits.get(&type_id("e03D")), Some(&vec![type_id("A157"), type_id("A0GU")]));
    // FOUNDATION checkpoint 54: `e0AE`'s `A0VM` is a **friendly attack-speed** `AOae` row
    // (`Oae1` 0, `Oae2` 0.25, `aare` 800, `atar` self+friend), which the aura table now admits, so
    // the type is a placed carrier and its kit is that one row.
    assert_eq!(kits.get(&type_id("e0AE")), Some(&vec![type_id("A0VM")]), "e0AE");
    // FOUNDATION checkpoint 45: `e05Q` moves from the order-only table to this one - its `A05X` is an
    // `ANab` (Acid Bomb) cast the port now prices, so the kit is a modelled cast beside the `A05Y`
    // armour aura it is a carrier for.
    assert_eq!(
        kits.get(&type_id("e05Q")),
        Some(&vec![type_id("A05Y"), type_id("A05X")]),
        "the armour carrier and the acid cast it also carries"
    );
    let friendly = map.dummy_auras[&type_id("A0VM")];
    assert_eq!(
        (friendly.move_speed, friendly.attack_speed, friendly.radius),
        (0.0, 0.25, 800.0),
        "a friendly attack-speed aura: {friendly:?}"
    );
    // A **self-only** row stays out of the area table: `A1CU` is the carrier's own swing.
    assert!(!map.dummy_auras.contains_key(&type_id("A1CU")), "A1CU reaches only its carrier");
    assert!(map.self_auras.contains_key(&type_id("A1CU")), "A1CU is the self-aura row");
    assert!(!kits.contains_key(&type_id("h076")), "an `AHad` row on an armed `hrif` child is not a kit");
    // The two payload channels are disjoint: an `AOae` row carries the slow, an `AHad` row armour.
    let slow = map.dummy_auras[&type_id("A0SK")];
    assert_eq!((slow.armor, slow.attack_speed), (0.0, 0.0), "{slow:?}");
    let armor = map.dummy_auras[&type_id("A0GN")];
    assert_eq!((armor.armor, armor.move_speed, armor.radius), (-15.0, 0.0, 600.0), "{armor:?}");
}

/// FOUNDATION checkpoint 38: an `AHad` carrier is the same shape of dummy as the `AOae` one
/// (`h0F5` at a point, the row written onto it, a timed life), and the area it leaves carries the
/// row's `Had1` as its armour channel. `p6o` `:64066` writes `A0GN` (-15, `aare` 600) exactly this
/// way, `SVo` `:27581` `A0H9` (-20, 450).
#[test]
fn an_ahad_row_on_a_timed_dummy_is_an_armor_aura_area() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let row = type_id("A0GN");
    let spec = *layer.auras.get(&row).expect("A0GN is an admitted armour aura");
    assert_eq!((spec.armor, spec.move_speed, spec.radius), (-15.0, 0.0, 600.0), "{spec:?}");
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP38);
    let player = vm.player(4);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
        .expect("carrier");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(row)]).expect("aura row"), Value::Bool(true));
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitApplyTimedLife", &[dummy.clone(), Value::Int(type_id("Bwhe")), Value::Real(3.0)]).expect("timed life"),
        Value::Null
    );
    host.collect_auras(&vm).expect("auras");
    let sources: Vec<AuraSource> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Aura { source, .. } => Some(*source),
            _ => None,
        })
        .collect();
    assert_eq!(sources.len(), 1, "{sources:?}");
    assert_eq!(sources[0].armor, -15.0, "{sources:?}");
    assert!(sources[0].covers(300.0, 50.0, 1.0) && !sources[0].covers(1000.0, 50.0, 1.0), "the row's radius");
    assert!(sources[0].active(2.9) && !sources[0].active(3.1), "the dummy's timed life");
    // Under the checkpoint-37 caps the write is the refusal it was: the armour channel is its own field.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP37);
    match host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy, Value::Int(row)]) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("A0GN under the checkpoint-37 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 38: `UnitCountBuffsEx` (common.j :18888) counts the buffs a body carries
/// under the criteria its own note (:18873-:18882) lists, and never removes one - `@bug` :18884
/// records that its criteria differ from `UnitRemoveBuffsEx`'s, which is the removing call. The
/// map's one call site (`Y4o` :33422, `UnitCountBuffsExBJ(EITHER, EITHER, G4o, true, true)`) scales
/// a hit by `500000 + 50000 * count`.
#[test]
fn the_buff_count_answers_the_polarity_filter_and_removes_nothing() {
    let layer = layer_for_tests();
    let mut world = sample_world(layer, "h013", false);
    let buff = |kind: BuffKind, from: f64, until: f64| Buff { kind, level: 1, from, until };
    world[0].buffs.insert(0, buff(BuffKind::Stun, 0.0, 5.0));
    world[0].buffs.insert(type_id("B06J"), buff(BuffKind::Berserk { damage_taken: 0.1 }, 0.0, 5.0));
    world[0].buffs.insert(type_id("BUfa"), buff(BuffKind::FrostArmor { armor: 5.0 }, 0.0, 5.0));
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &world);
    let mut ex = Exec { prog: &layer.prog };
    let u = *vm.host_units.get(&world[0].key).expect("the body's handle");
    vm.now = 1.0;
    let mut host = world_host(layer, &world, &unit_types, &max_level, &mut rng, Caps::CP38);
    let call = |host: &mut WorldHost<'_>, ex: &mut Exec<'_>, vm: &mut VmState, pos: bool, neg: bool, magic: bool, physical: bool| {
        host.native(
            ex,
            vm,
            "UnitCountBuffsEx",
            &[Value::Handle(u), Value::Bool(pos), Value::Bool(neg), Value::Bool(magic), Value::Bool(physical), Value::Bool(true), Value::Bool(true), Value::Bool(false)],
        )
    };
    // Both polarities (the map's own call): all three.
    assert_eq!(call(&mut host, &mut ex, &mut vm, true, true, false, false).expect("count"), Value::Int(3));
    // Neither flag: the same, `both false` includes everything.
    assert_eq!(call(&mut host, &mut ex, &mut vm, false, false, false, false).expect("count"), Value::Int(3));
    // Positive only: the frost armour buff (`BUfa`).
    assert_eq!(call(&mut host, &mut ex, &mut vm, true, false, false, false).expect("count"), Value::Int(1));
    // Negative only: the stun (id 0) and the berserk mark.
    assert_eq!(call(&mut host, &mut ex, &mut vm, false, true, false, false).expect("count"), Value::Int(2));
    // Both physical and magical: common.j :18863 says that includes no buff at all.
    assert_eq!(call(&mut host, &mut ex, &mut vm, true, true, true, true).expect("count"), Value::Int(0));
    // The count removes nothing: the same store answers the same number again.
    assert_eq!(call(&mut host, &mut ex, &mut vm, true, true, false, false).expect("count"), Value::Int(3));
    assert_eq!(world[0].buffs.len(), 3);
    // Past every buff's expiry (the dispatch clock is the buff's own clock) the answer is 0.
    vm.now = 6.0;
    assert_eq!(call(&mut host, &mut ex, &mut vm, true, true, false, false).expect("count"), Value::Int(0));
    vm.now = 1.0;
    // `autoDispel` is the one narrowing the port cannot evaluate, so it rolls back.
    match host.native(
        &mut ex,
        &mut vm,
        "UnitCountBuffsEx",
        &[Value::Handle(u), Value::Bool(true), Value::Bool(true), Value::Bool(false), Value::Bool(false), Value::Bool(true), Value::Bool(true), Value::Bool(true)],
    ) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("autoDispel: {other:?}"),
    }
    // Under the checkpoint-37 caps the native is not answered at all.
    let mut host = world_host(layer, &world, &unit_types, &max_level, &mut rng, Caps::CP37);
    match call(&mut host, &mut ex, &mut vm, true, true, false, false) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("UnitCountBuffsEx under the checkpoint-37 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 38: the floating-text family is presentation. `CreateTextTag` answers a
/// handle, every setter answers nothing, and common.j declares no reader of any of it.
#[test]
fn the_text_tag_family_is_presentation() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP38);
    let tag = host.native(&mut ex, &mut vm, "CreateTextTag", &[]).expect("a text tag");
    assert!(tag.handle().is_some(), "{tag:?}");
    for name in ["SetTextTagText", "SetTextTagPos", "SetTextTagPosUnit", "SetTextTagColor", "SetTextTagVelocity", "SetTextTagVisibility", "SetTextTagSuspended", "SetTextTagPermanent", "SetTextTagAge", "SetTextTagLifespan", "SetTextTagFadepoint"] {
        let args = [tag.clone(), Value::Real(1.0), Value::Real(2.0), Value::Real(3.0), Value::Real(4.0), Value::Int(0), Value::Str(Arc::from("x"))];
        assert_eq!(host.native(&mut ex, &mut vm, name, &args).expect(name), Value::Null, "{name}");
    }
    assert_eq!(host.native(&mut ex, &mut vm, "DestroyTextTag", &[tag.clone()]).expect("destroy"), Value::Null);
    assert!(host.effects.is_empty(), "a text tag changes no simulated number: {:?}", host.effects);
    // The whole family is one `Caps` field: under checkpoint 37 it is the refusal it was.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP37);
    match host.native(&mut ex, &mut vm, "CreateTextTag", &[]) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("CreateTextTag under the checkpoint-37 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 38: `UNIT_TYPE_SAPPER` (common.j :4687, `ConvertUnitType(17)`) is a
/// `war3map.w3u` `utyp` word the map writes on 56 of its 1,408 types, so `IsUnitType` answers it
/// from the class set the world presents. `mJF` `:60532` is the machine that tests it.
#[test]
fn is_unit_type_answers_the_sapper_word() {
    let layer = layer_for_tests();
    let map = MapData::global().expect("map");
    let sappers = map.units.keys().filter(|raw| map.spell_classes(raw).contains("sapper")).count();
    assert_eq!(sappers, 56, "the map's own `utyp` word");
    let unit_types = layer.unit_types();
    let sapper = layer.init.global(&layer.prog, "UNIT_TYPE_SAPPER").map(|v| v.int()).expect("UNIT_TYPE_SAPPER");
    assert_eq!(unit_types.get(&sapper), Some(&"sapper"), "the table has the word");
    let units = sample_world(layer, "h013", false);
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP38);
    let u = *vm.host_units.get(&units[0].key).expect("the body's handle");
    // `h013` is not a sapper; the answer is its class set's, not a guess.
    assert_eq!(host.native(&mut ex, &mut vm, "IsUnitType", &[Value::Handle(u), Value::Int(sapper)]).expect("sapper"), Value::Bool(false));
}

/// FOUNDATION checkpoint 32: `IsUnitInRangeLoc(u, loc, d)` is true when the unit's origin is
/// within `d` **plus the unit's own collision size** of the location, so the same point is in
/// range for a 15-radius body and out of range for a zero-radius projectile dummy. The radius is
/// the type's own `ucol` (a body: 15), `0` for the `ewsp`-child dummies the script chases, and
/// the parent's `UnitBalance.slk` `collision` when the row writes none (`hfoo` 31).
#[test]
fn the_range_native_adds_the_units_own_collision_size() {
    let layer = layer_for_tests();
    let map = MapData::global().expect("map");
    assert_eq!(map.spell_collision("e032"), Some(0.0), "the projectile dummy the 60-unit test chases");
    assert_eq!(map.spell_collision("e01J"), Some(0.0));
    assert_eq!(map.spell_collision("h0A1"), Some(15.0), "a body's own `ucol`");
    // `h0C8` is one of the 22 types whose row leaves `ucol` alone: its parent's `collision`.
    assert_eq!(map.spell_collision("h0C8"), Some(32.0), "a `hrif` child with no `ucol`");
    // An in-place entry (`hpea`'s parent is itself) whose standard row is not one of the 16
    // bases the map's own types derive from has no row here: the read rolls back rather than
    // guessing the standard unit's collision.
    assert_eq!(map.spell_collision("hpea"), None, "an in-place entry off the 16 bases");
    assert_eq!(map.spell_collision("zzzz"), None, "a type with no row and no known parent");

    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let wide = vm.new_unit(VmUnit { type_id: type_id("h0A1"), owner: 4, x: 0.0, y: 0.0, facing: 0.0, ..Default::default() });
    let narrow = vm.new_unit(VmUnit { type_id: type_id("e032"), owner: 4, x: 0.0, y: 0.0, facing: 0.0, ..Default::default() });
    let unknown = vm.new_unit(VmUnit { type_id: type_id("zzzz"), owner: 4, x: 0.0, y: 0.0, facing: 0.0, ..Default::default() });
    let near = Value::Handle(vm.alloc(HandleObj::Location(74.0, 0.0)));
    let edge = Value::Handle(vm.alloc(HandleObj::Location(76.0, 0.0)));
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP32);
    let range = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, unit: &Value, loc: &Value| {
        host.native(ex, vm, "IsUnitInRangeLoc", &[unit.clone(), loc.clone(), Value::Real(60.0)])
    };
    // 74 <= 60 + 15, and 76 > 75: the collision term is the difference between the two bodies.
    assert_eq!(range(&mut host, &mut vm, &mut ex, &wide, &near).expect("74 within 75"), Value::Bool(true));
    assert_eq!(range(&mut host, &mut vm, &mut ex, &wide, &edge).expect("76 past 75"), Value::Bool(false));
    assert_eq!(range(&mut host, &mut vm, &mut ex, &narrow, &near).expect("74 past 60"), Value::Bool(false));
    match range(&mut host, &mut vm, &mut ex, &unknown, &near) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("no collision size"), "{why}"),
        other => panic!("a type with no radius: {other:?}"),
    }
    // FOUNDATION checkpoint 33: a null location is the map origin, the same reading every
    // other location native gives it. The wide body stands at (0,0), so the origin test is true.
    assert_eq!(range(&mut host, &mut vm, &mut ex, &wide, &Value::Null).expect("the origin"), Value::Bool(true));
    // Under the checkpoint-31 caps the native is not answered at all.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
    match range(&mut host, &mut vm, &mut ex, &wide, &near) {
        Err(VmError::Unsupported(_)) => {}
        other => panic!("IsUnitInRangeLoc under the checkpoint-31 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 32: `GetHeroStr/Agi/Int(u, true)` answers the base attribute because
/// this map holds no attribute-bonus source at all.
///
/// The three sources the engine's `includeBonuses` reads are pinned empty here over the map's
/// own files: no `war3map.w3a` row derives from an attribute-bonus base (`AIam`/`AIsm`/`AIi*`/
/// `Aamk`), no `war3map.w3t` item sets an attribute field (`Istr`/`Iagi`/`Iint`), and the script
/// calls none of `SetHeroStr`/`SetHeroAgi`/`SetHeroInt`. An attribute item or skill added later
/// would need its own term here.
///
/// `ModifyHeroStat` is **not** a bonus source: its 24 sites (8 x the three stats) either set a
/// unit's three attributes to another hero's (`bj_MODIFYMETHOD_SET`: `:13154-:13156`,
/// `:21883-:21885`, `:28833`, `:37956`, `:53974`, `:70069`, `:76881`) or add ten
/// (`:5402-:5404`, `AIF`), and both forms of the reads see a base-attribute change.
#[test]
fn no_source_in_the_map_adds_a_hero_attribute_bonus() {
    let map = MapData::global().expect("map");
    for call in ["SetHeroStr(", "SetHeroAgi(", "SetHeroInt("] {
        assert_eq!(map.script.matches(call).count(), 0, "{call}");
    }
    assert_eq!(map.script.matches("ModifyHeroStat(").count(), 24, "the base-attribute writes");
    let Some(unpack) = unpack_dir() else {
        eprintln!("SKIP no_source_in_the_map_adds_a_hero_attribute_bonus: unpack missing");
        return;
    };
    let abilities = crate::objects::parse_w3a(&std::fs::read(unpack.join("war3map.w3a")).expect("w3a")).expect("w3a");
    const ATTRIBUTE_BASES: &[&str] = &[
        "AIa1", "AIa3", "AIa4", "AIa6", "AIam", "AIaz", "AIgm", "AIi1", "AIi3", "AIi4", "AIi6",
        "AIim", "AInm", "AIs1", "AIs3", "AIs4", "AIs6", "AIsm", "AItm", "Aamk",
    ];
    let bonus_rows: Vec<&str> = abilities
        .entries
        .iter()
        .filter(|entry| ATTRIBUTE_BASES.contains(&entry.original.as_str()))
        .map(|entry| entry.new_id.as_str())
        .collect();
    assert!(bonus_rows.is_empty(), "attribute-bonus rows in w3a: {bonus_rows:?}");
    let items = crate::objects::parse_w3t(&std::fs::read(unpack.join("war3map.w3t")).expect("w3t")).expect("w3t");
    let attribute_fields = ["Istr", "Iagi", "Iint", "istr", "iagi", "iint", "str", "agi", "int"];
    let items_with_attributes: Vec<&str> = items
        .entries
        .iter()
        .filter(|entry| attribute_fields.iter().any(|field| entry.fields.contains_key(*field)))
        .map(|entry| entry.new_id.as_str())
        .collect();
    assert!(items_with_attributes.is_empty(), "items with an attribute field: {items_with_attributes:?}");
    // Every one of the 15 items derives from the charge-counter `soul` row.
    assert!(items.entries.iter().all(|entry| entry.original == "soul"), "an item off another base");
}

/// FOUNDATION checkpoint 32: the bonus form answers the base value (the map has no bonus
/// source), the reading body must still be a hero, and the checkpoint-31 caps keep refusing it.
#[test]
fn hero_stat_bonus_reads_answer_the_base_and_only_under_the_new_caps() {
    let layer = layer_for_tests();
    // `H09E` is a hero type, so the sample's attacker carries hero state.
    let units = sample_world(layer, "H09E", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = Value::Handle(handles[&body_key(Body::Army(1))].handle().expect("army handle"));
    let plain = Value::Handle(handles[&lane_key(0, 1)].handle().expect("lane handle"));
    let mut ex = Exec { prog: &layer.prog };
    let base = units.iter().find(|u| matches!(u.body, Body::Army(_))).and_then(|u| u.hero).expect("hero state");
    let read = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, name: &str, unit: &Value, bonus: bool| {
        host.native(ex, vm, name, &[unit.clone(), Value::Bool(bonus)])
    };
    for (name, index) in [("GetHeroStr", 0usize), ("GetHeroAgi", 1), ("GetHeroInt", 2)] {
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP32);
        assert_eq!(read(&mut host, &mut vm, &mut ex, name, &army, true).expect("with bonuses"), Value::Int(base.1[index] as i32));
        assert_eq!(read(&mut host, &mut vm, &mut ex, name, &army, false).expect("without"), Value::Int(base.1[index] as i32));
        // A body with no hero state still refuses both forms.
        match read(&mut host, &mut vm, &mut ex, name, &plain, true) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("without hero state"), "{why}"),
            other => panic!("{name} of a lane row: {other:?}"),
        }
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
        match read(&mut host, &mut vm, &mut ex, name, &army, true) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("with bonuses"), "{why}"),
            other => panic!("{name} with bonuses under the checkpoint-31 caps: {other:?}"),
        }
    }
}

/// FOUNDATION checkpoint 32: `e01J` (`A0MN` `AHtb` + `A0TP` `AUcs`) is a dummy the port can
/// place - eight of its ten handler sites only scale, float and time-limit it - and the one thing
/// it can be ordered to do, `carrionswarm`, is refused rather than answered `false` (the wave's
/// 6000 damage must not be dropped silently). A type whose kit carries a passive row stays out:
/// `e099`'s `A0ZQ` is an `AId1` armour bonus, `h07G`'s `A090` an `Aimp`.
#[test]
fn a_dummy_carrying_an_order_only_active_is_placed_but_its_cast_is_refused() {
    let layer = layer_for_tests();
    let map = MapData::global().expect("map");
    let kits = map.spell_order_only_kits();
    // FOUNDATION checkpoint 35: `e01J`'s two rows are both castable bases now (`A0MN` an `AHtb`
    // stun, `A0TP` an `AUcs` wave), so the type is admitted by the *castable* kit table instead
    // - the same creation, one table over - and no order-only row is left in it.
    assert_eq!(map.spell_dummy_kits().get(&type_id("e01J")), Some(&vec![type_id("A0MN"), type_id("A0TP")]));
    assert!(!kits.contains_key(&type_id("e01J")), "both of e01J's rows are castable bases now");
    assert_eq!(kits.get(&type_id("e0HU")), None, "e0HU's A0SI is an AUcs row");
    // FOUNDATION checkpoint 39: `e03T` (`A0AX` an `ACpa` Parasite) and `e051` (`A0MP` an `Aprg`
    // purge) join the table - both rows are actives the port refuses to cast, so the carrier is
    // placeable and each order for its row is refused. What still stays out is a kit with a row
    // that acts **without** an order: `h07G`'s `A090` an `Aimp` row on an armed `hrif` child (whose
    // payload is its own auto-attack), `h06N` an armed child with no ability at all.
    //
    // FOUNDATION checkpoint 40: `e099` is placed now - its `A0ZQ` is an `AId1` row whose every
    // level writes `Idef` 0 (stat-free), and a stat-free `AId1` row is inert wherever it sits, so
    // the kit is `A097` (an `AHbz` order-only active) plus an inert row. Its `blizzard` order is
    // what refuses, not its creation.
    assert_eq!(kits.get(&type_id("e03T")), Some(&vec![type_id("A0AX"), type_id("A0AV"), type_id("A0AW")]), "the ACpa kit is placed now");
    // FOUNDATION checkpoint 52: `e051`'s `A0MP` is an `Aprg` row the port prices as a cast, and
    // `e099`'s `A097` an `AHbz` one, so both types are cast kits now - the creation is the same,
    // one table over, and the kit is what the type carries.
    assert!(!kits.contains_key(&type_id("e051")), "e051 is a cast kit now");
    assert_eq!(map.spell_dummy_kits().get(&type_id("e051")), Some(&vec![type_id("A0MP")]), "the purge cast alone");
    assert!(!kits.contains_key(&type_id("e099")), "e099 is a cast kit now");
    assert_eq!(map.spell_dummy_kits().get(&type_id("e099")), Some(&vec![type_id("A097"), type_id("A0ZQ")]), "the blizzard cast beside a stat-free row");
    // The same rule places every other type whose kit is an admitted active beside a stat-free
    // `AId1` row. None of them is created by a sampled handler; the list is what the rule admits.
    // FOUNDATION checkpoint 48: `h06P` leaves this table for the cast-kit one - its `A07D` is an
    // `Asds` (Self-Destruct) row the port now prices, so the carrier is a cast dummy.
    // FOUNDATION checkpoint 55: `h089` leaves this list for the cast-kit table - its `A0BZ` is an
    // `ANcs` row the port prices now (`cluster_rockets`), so the carrier is a cast dummy.
    for placed in ["o032", "o031", "o02E"] {
        assert!(kits.contains_key(&type_id(placed)), "{placed} is a mixed kit the rule places");
    }
    assert!(!kits.contains_key(&type_id("h089")), "h089 is a cast kit now");
    assert_eq!(map.spell_dummy_kits().get(&type_id("h089")), Some(&vec![type_id("A0BZ")]), "the cluster rockets alone");
    // FOUNDATION checkpoint 52: `e09A`'s `A0I9` is an `AHbz` row the port prices as a (zero-damage)
    // cast, so the type is a cast kit now.
    assert!(!kits.contains_key(&type_id("e09A")), "e09A is a cast kit now");
    assert_eq!(map.spell_dummy_kits().get(&type_id("e09A")), Some(&vec![type_id("A0I9")]), "the blizzard cast alone");
    assert!(!kits.contains_key(&type_id("h06P")), "h06P is a cast kit now");
    assert_eq!(map.spell_dummy_kits().get(&type_id("h06P")), Some(&vec![type_id("A07D")]), "the self-destruct alone");
    // FOUNDATION checkpoint 45: `e08B` leaves this table for the cast-kit one - its only row is
    // `A0S7`, an `ANab` (Acid Bomb) cast the port now prices (`pSo` writes it onto the paper doll).
    assert!(!kits.contains_key(&type_id("e08B")), "e08B is a cast kit now");
    assert_eq!(map.spell_dummy_kits().get(&type_id("e08B")), Some(&vec![type_id("A0S7")]), "the acid cast alone");
    for refused in ["h07G", "h06N"] {
        assert!(!kits.contains_key(&type_id(refused)), "{refused}");
        assert!(!map.spell_dummy_kits().contains_key(&type_id(refused)), "{refused}");
    }
    assert_eq!(map.order_only_rows.get(&type_id("A0AX")).map(String::as_str), Some("parasite"));
    assert_eq!(map.order_only_rows.get(&type_id("A0MP")).map(String::as_str), Some("purge"));
    assert_eq!(map.order_only_rows.get(&type_id("A0TP")).map(String::as_str), Some("carrionswarm"));
    assert_eq!(map.order_only_rows.get(&type_id("A0MN")).map(String::as_str), Some("thunderbolt"));

    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let player = vm.player(4);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP32);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("e01J")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
        .expect("the carrier is placed");
    let point = Value::Handle(vm.alloc(HandleObj::Location(100.0, 50.0)));
    match host.native(&mut ex, &mut vm, "IssuePointOrder", &[dummy.clone(), Value::Str(Arc::from("carrionswarm")), point.clone()]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
        other => panic!("carrionswarm: {other:?}"),
    }
    match host.native(&mut ex, &mut vm, "IssuePointOrder", &[dummy.clone(), Value::Str(Arc::from("thunderbolt")), point]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
        other => panic!("thunderbolt: {other:?}"),
    }
    // Under the checkpoint-31 caps the order is the pre-checkpoint-32 rollback (the cap is what
    // makes the two bases answerable), and the type is still placed - its kit is two castable
    // rows, which is the checkpoint-17 table that was never behind a `Caps` field (the shape the
    // checkpoint-30 `AUin` rows had).
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP31);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e01J")), Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("a kit of castable rows is the checkpoint-17 admission");
    for order in ["carrionswarm", "thunderbolt"] {
        match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from(order)), Value::Null]) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{order}: {why}"),
            other => panic!("{order} under the checkpoint-31 caps: {other:?}"),
        }
    }
}

/// FOUNDATION checkpoint 39: `IssuePointOrderByIdLoc` (common.j :19093) is the by-id point order
/// whose point arrives as a **location handle**. Three handlers stopped at it (`h00R` :26269,
/// `h029` :55348, `h04B` :11827) and two of the three then order a `carrionswarm` - a gap of the
/// port's, not a refusal the map earned. The answer decodes the id exactly as the three older by-id
/// forms do and routes to `IssuePointOrderLoc`, whose point arm the wave and the inferno already
/// read a handle from. Under the checkpoint-38 caps the native keeps the bare-name refusal.
#[test]
fn the_by_id_location_order_decodes_to_the_location_form() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", true);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(4);
    let point = Value::Handle(vm.alloc(HandleObj::Location(-100.0, 0.0)));
    // `e03E` carries `A0H1` (Ucs1 0): the wave that lands nothing, so the only question here is
    // whether the *order* reaches the wave arm at all.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP39);
    let quiet = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("e03E")), Value::Real(-100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e03E is placed");
    let wave = order_id("carrionswarm");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderByIdLoc", &[quiet.clone(), Value::Int(wave), point.clone()]).expect("the by-id location order"),
        Value::Bool(true),
        "the id is decoded and the wave arm answers it"
    );
    assert!(host.effects.is_empty(), "{:?}", host.effects);
    assert_eq!(vm.unit(&quiet).map(|u| u.order), Some(wave), "the dummy's order is recorded");
    // An order the port cannot give a dummy keeps its refusal, now through the string form.
    match host.native(&mut ex, &mut vm, "IssuePointOrderByIdLoc", &[quiet.clone(), Value::Int(order_id("move")), point.clone()]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("move to a dummy"), "{why}"),
        other => panic!("move: {other:?}"),
    }
    // Under the checkpoint-38 caps the native has no arm at all.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP38);
    match host.native(&mut ex, &mut vm, "IssuePointOrderByIdLoc", &[quiet, Value::Int(wave), point]) {
        Err(VmError::Unsupported(why)) => assert_eq!(why, "IssuePointOrderByIdLoc"),
        other => panic!("under the checkpoint-38 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 39: an aura row on a dummy with **no** timed life. Checkpoints 31 and 38
/// refused the carrier as "an unbounded area ... invented"; the engine's bound is the carrier's own
/// life, so the port answers `until` = `f64::INFINITY` - the engine's answer stated exactly, with
/// no duration guessed. The map has three such carriers (`h00P` `OYo` :22944's `A089`, `h02P` `oYo`
/// :63024's `A045`, `h03W` `GhF` :13955's `A0GU`), and a checkpoint-38 host keeps refusing them.
#[test]
fn an_aura_carrier_without_a_timed_life_lasts_for_the_episode() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let row = type_id("A0SK");
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP39);
    let player = vm.player(4);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
        .expect("carrier");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(row)]).expect("aura row"), Value::Bool(true));
    host.collect_auras(&vm).expect("the carrier lives while the episode does");
    let sources: Vec<AuraSource> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Aura { source, .. } => Some(*source),
            _ => None,
        })
        .collect();
    assert_eq!(sources.len(), 1, "{sources:?}");
    assert_eq!(sources[0].until, f64::INFINITY);
    assert!(sources[0].active(1.0e9), "no timed life, so no expiry");
    assert_eq!((sources[0].x, sources[0].y, sources[0].radius), (100.0, 50.0, 800.0));
    // Under the checkpoint-38 caps the same carrier is the checkpoint-31 refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP38);
    host.effects.clear();
    match host.collect_auras(&vm) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("no timed life"), "{why}"),
        other => panic!("under the checkpoint-38 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 39: the actives the map's **dummy kits** carry. A unit carrying an active
/// does nothing until it is ordered (the checkpoint-31 `Amrf` reading and checkpoint-32's rule), so
/// placing such a dummy changes no number, and every order naming one of its rows is refused rather
/// than answered `false` - which would tell the script a cast had happened. Each name below is the
/// script's own order site.
#[test]
fn every_admitted_active_row_names_the_order_its_script_write_uses() {
    let map = MapData::global().expect("map");
    let rows: [(&str, &str); 14] = [
        ("A0Q0", "stampede"),
        ("A0AX", "parasite"),
        ("A054", "chainlightning"),
        ("A08L", "fanofknives"),
        ("A097", "blizzard"),
        ("A0MP", "purge"),
        ("A05V", "howlofterror"),
        ("A05X", "acidbomb"),
        ("A10I", "faeriefire"),
        ("A075", "roar"),
        ("A000", "clusterrockets"),
        ("A03A", "selfdestruct"),
        ("A065", "impale"),
        ("A0YU", "silence"),
    ];
    for (row, order) in rows {
        assert_eq!(map.order_only_rows.get(&type_id(row)).map(String::as_str), Some(order), "{row}");
    }
    // A row that acts **without** an order stays out of the table: `Apxf` (Phoenix Fire) fires by
    // itself, and these seven write a stat the moment the unit is created (`AIsx` attack speed,
    // `AIcb` item damage, `AId1` armour/art).
    assert_eq!(map.order_only_rows.get(&type_id("A0FE")), None, "Apxf is passive, not order-only");
    for row in ["A13T", "A13I", "A0D9", "A0ZM", "A0ZL", "A1CX", "A0ZQ"] {
        assert!(!map.order_only_rows.contains_key(&type_id(row)), "{row} is a stat row, not an active");
    }
    // The kits the table now places are the `ewsp` children whose whole kit is one of these rows.
    // FOUNDATION checkpoint 52: the three `Aprg` carriers (`e051`, `e05S`, `e05T`) leave this table
    // for the cast-kit one - a purge is a cast the port prices now ([`Caps::purge`]).
    for placed in ["e03T"] {
        assert!(map.spell_order_only_kits().contains_key(&type_id(placed)), "{placed}");
    }
    // FOUNDATION checkpoint 55: `e0FY`'s `A0Q0` (an `ANst` stampede) and `e0MC`'s `A0YU` (an `ANsi`
    // silence) are casts the port prices now, so both types are cast kits - the creation is the
    // same, one table over.
    for moved in ["e0FY", "e0MC"] {
        assert!(!map.spell_order_only_kits().contains_key(&type_id(moved)), "{moved} is a cast kit now");
        assert!(map.spell_dummy_kits().contains_key(&type_id(moved)), "{moved} is a cast kit now");
    }
    for moved in ["e051", "e05S", "e05T"] {
        assert!(!map.spell_order_only_kits().contains_key(&type_id(moved)), "{moved} is a cast kit now");
        assert!(map.spell_dummy_kits().contains_key(&type_id(moved)), "{moved} is a cast kit now");
    }
    // FOUNDATION checkpoint 45: the four kits whose whole kit is one of the rows this checkpoint
    // prices leave this table for the cast-kit one (`e05N`'s `A05V`, `e05P`'s `A05X`, `e0LE`'s
    // `A10I` and `e050`'s `A075`), and `e05Q`/`e08B` with them.
    for placed in ["e05N", "e05P", "e0LE", "e050", "e05Q", "e08B"] {
        assert!(!map.spell_order_only_kits().contains_key(&type_id(placed)), "{placed} is a cast kit now");
        assert!(map.spell_dummy_kits().contains_key(&type_id(placed)), "{placed} is a cast kit now");
    }
    // An armed `hrif` child is never a kit: its payload is its own auto-attack, which the port does
    // not model, so placing one would drop it.
    for armed in ["h077", "h078", "h079", "h0A9", "h076", "h0CP"] {
        assert!(!map.spell_order_only_kits().contains_key(&type_id(armed)), "{armed}");
    }
    // FOUNDATION checkpoint 50: `h056` and `h0CG` are `uaen` 0 `hrif` children whose kit is one
    // `AHpx` ("Blood Mage - Phoenix", order `summonphoenix`) plus a marker, so they are order-only
    // kits now - the first is the decoy `cHo` :37775/:37804 builds and never orders, the second the
    // one `sct` :69863's machine builds.
    for placed in ["h056", "h0CG"] {
        assert!(map.spell_order_only_kits().contains_key(&type_id(placed)), "{placed}");
    }
    assert_eq!(map.order_only_rows.get(&type_id("A080")).map(String::as_str), Some("summonphoenix"));
    assert_eq!(map.order_only_rows.get(&type_id("A10P")).map(String::as_str), Some("summonphoenix"));
}

/// FOUNDATION checkpoint 33: `GetPlayerState`/`SetPlayerState` own the two money counters of a
/// player's purse, refuse every other `playerstate`, and roll back like any other write.
///
/// The store is the VM's (`VmState::player_states`): a counter nothing wrote reads 0, a write is
/// what a later read answers, and a rolled-back dispatch leaves the store as it was. The two ids
/// are common.j's (`:3366` `PLAYER_STATE_RESOURCE_GOLD = ConvertPlayerState(1)`, `:3371`
/// `.._LUMBER = 2`); `PLAYER_STATE_RESOURCE_FOOD_USED` (`:3386`, `ConvertPlayerState(5)`) is the
/// engine's own count of a player's units, not a script counter, and keeps refusing.
#[test]
fn the_player_state_pair_owns_the_two_money_counters() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let player = vm.player(4);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP33);
    let read = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, state: i32| {
        host.native(ex, vm, "GetPlayerState", &[vm.player(4), Value::Int(state)])
    };
    let write = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, state: i32, value: i32| {
        host.native(ex, vm, "SetPlayerState", &[vm.player(4), Value::Int(state), Value::Int(value)])
    };
    assert_eq!(read(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_GOLD).expect("unwritten"), Value::Int(0));
    assert_eq!(write(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_GOLD, 500).expect("write"), Value::Null);
    assert_eq!(read(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_GOLD).expect("gold"), Value::Int(500));
    assert_eq!(write(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_LUMBER, 7).expect("write"), Value::Null);
    assert_eq!(read(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_LUMBER).expect("lumber"), Value::Int(7));
    // The write is carried to the episode, which owns `Player(0)`'s purse.
    assert!(host.effects.contains(&Effect::PlayerState { player: 4, state: PLAYER_STATE_RESOURCE_GOLD, value: 500 }), "{:?}", host.effects);
    // Any other state is refused on both sides, with the number in the reason.
    const FOOD_USED: i32 = 5;
    match read(&mut host, &mut vm, &mut ex, FOOD_USED) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("state 5"), "{why}"),
        other => panic!("GetPlayerState of food used: {other:?}"),
    }
    match write(&mut host, &mut vm, &mut ex, FOOD_USED, 3) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("state 5"), "{why}"),
        other => panic!("SetPlayerState of food used: {other:?}"),
    }
    // A rolled-back dispatch leaves the purse as it was.
    vm.begin();
    assert_eq!(write(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_GOLD, 900).expect("write"), Value::Null);
    vm.rollback();
    assert_eq!(read(&mut host, &mut vm, &mut ex, PLAYER_STATE_RESOURCE_GOLD).expect("gold"), Value::Int(500));
    // Under the checkpoint-32 caps neither native is answered.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP32);
    for name in CP33_NATIVES {
        match host.native(&mut ex, &mut vm, name, &[player.clone(), Value::Int(PLAYER_STATE_RESOURCE_GOLD)]) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("{name} under the checkpoint-32 caps: {other:?}"),
        }
    }
}

/// FOUNDATION checkpoint 33: a null location reads as the map origin - `GetLocationX`/
/// `GetLocationY` answer 0 - and `GetUnitLoc` of a null unit answers a null location, which is
/// what the map's machine stores hold when their slot was never written.
#[test]
fn a_null_location_reads_as_the_map_origin() {
    let prog = Program::parse(&[(
        "t.j",
        "globals\n    location p = null\nendglobals\nfunction f takes nothing returns real\n    return GetLocationX(p) + GetLocationY(p) * 2.\nendfunction\n",
    )])
    .expect("program");
    let mut vm = VmState::new(&prog);
    let mut host = InitHost { natives: BTreeMap::new() };
    let mut ex = Exec { prog: &prog };
    prog.init_globals(&mut host, &mut vm).expect("globals");
    let f = prog.func("f").expect("f");
    assert_eq!(ex.call(&mut host, &mut vm, f, vec![]).expect("null reads"), Value::Real(0.0));

    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP33);
    // The position of a null unit is a null location (Hive 274152), not a fault.
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitLoc", &[Value::Null]).expect("null unit"), Value::Null);
}

/// FOUNDATION checkpoint 36: a creation at a location handle that holds no object. The engine
/// keeps the unit and puts it at the map's centre (Hive 352045: "when you attempt to create a Unit
/// at a Point that doesn't exist ... it'll instead default to the center of the map. This is a
/// safety precaution that ensures that you always Create the unit"), so the dummy exists at the
/// same origin a null location reads as (checkpoint 33). Under the checkpoint-35 caps the call
/// keeps its refusal.
#[test]
fn a_null_location_still_creates_the_dummy() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let player = vm.player(6);
    let args = [player.clone(), Value::Int(type_id("e01J")), Value::Null, Value::Real(270.0)];
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
    match host.native(&mut ex, &mut vm, "CreateUnitAtLoc", &args) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "CreateUnitAtLoc of a null location"),
        other => panic!("a null creation under the checkpoint-35 caps: {other:?}"),
    }
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
    let handle = host.native(&mut ex, &mut vm, "CreateUnitAtLoc", &args).expect("null creation");
    let dummy = vm.unit(&handle).expect("the dummy exists");
    assert_eq!((dummy.x, dummy.y, dummy.facing), (0.0, 0.0, 270.0));
    assert_eq!(dummy.type_id, type_id("e01J"));
    assert_eq!(dummy.owner, 6);
    // A location that holds a point is unchanged: the dummy lands where the point is.
    let point = vm.alloc(HandleObj::Location(-6768.0, -5072.0));
    let args = [player, Value::Int(type_id("e01J")), Value::Handle(point), Value::Real(90.0)];
    let handle = host.native(&mut ex, &mut vm, "CreateUnitAtLoc", &args).expect("a real point");
    let dummy = vm.unit(&handle).expect("the dummy exists");
    assert_eq!((dummy.x, dummy.y, dummy.facing), (-6768.0, -5072.0, 90.0));
}

/// FOUNDATION checkpoint 36: `ShowUnit` of a world body. The map pauses a body and hides it while
/// a spell's animation owns it (`:54367`-`:54368`), and the port has no visibility state to switch
/// and no site that reads one back, so the call is accepted and stores nothing - the shape
/// checkpoint 29's body pause took. A kill or a removal of a body still refuses.
#[test]
fn a_body_show_is_accepted_and_the_kill_still_refuses() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let mut ex = Exec { prog: &layer.prog };
    let args = [Value::Handle(lane), Value::Bool(false)];
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
    match host.native(&mut ex, &mut vm, "ShowUnit", &args) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "ShowUnit of a world unit"),
        other => panic!("a body's hide under the checkpoint-35 caps: {other:?}"),
    }
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
    assert_eq!(host.native(&mut ex, &mut vm, "ShowUnit", &args).expect("hide"), Value::Null);
    assert_eq!(host.native(&mut ex, &mut vm, "ShowUnit", &[Value::Handle(lane), Value::Bool(true)]).expect("show"), Value::Null);
    assert!(host.effects.is_empty(), "a show stores nothing: {:?}", host.effects);
    // The body's death stays unmodelled.
    for name in ["KillUnit", "RemoveUnit"] {
        match host.native(&mut ex, &mut vm, name, &[Value::Handle(lane)]) {
            Err(VmError::Unsupported(message)) => assert_eq!(message, format!("{name} of a world unit")),
            other => panic!("{name} of a body: {other:?}"),
        }
    }
}

/// FOUNDATION checkpoint 36: a facing written to a world body is answered for the rest of the
/// dispatch and carried to the episode, exactly as checkpoint 28 carries a body's prop window.
/// Under the checkpoint-35 caps the write keeps its refusal.
#[test]
fn a_body_facing_write_is_read_back_and_carried() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let key = lane_key(0, 1);
    let mut ex = Exec { prog: &layer.prog };
    let args = [Value::Handle(lane), Value::Real(137.0), Value::Real(0.5)];
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
    match host.native(&mut ex, &mut vm, "SetUnitFacingTimed", &args) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "SetUnitFacingTimed of a world unit"),
        other => panic!("a body's facing under the checkpoint-35 caps: {other:?}"),
    }
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
    assert_eq!(host.native(&mut ex, &mut vm, "SetUnitFacingTimed", &args).expect("turn"), Value::Null);
    assert_eq!(
        host.native(&mut ex, &mut vm, "GetUnitFacing", &[Value::Handle(lane)]).expect("facing"),
        Value::Real(137.0)
    );
    assert_eq!(host.effects, [Effect::Facing { target: Body::Lane(0), key, value: 137.0 }]);
    // Another body is untouched: it keeps the facing the sample world gave it.
    let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitFacing", &[Value::Handle(stage)]).expect("stage facing"), Value::Real(0.0));
    // A script dummy's write is the VM's own, unchanged by this checkpoint.
    let dummy = vm.new_unit(VmUnit { type_id: type_id("e01J"), owner: 6, ..Default::default() });
    host.native(&mut ex, &mut vm, "SetUnitFacing", &[dummy.clone(), Value::Real(20.0)]).expect("dummy turn");
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitFacing", &[dummy]).expect("dummy facing"), Value::Real(20.0));
}

/// FOUNDATION checkpoint 37: `SetUnitX`/`SetUnitY` of an **army body**. The write is real motion
/// (`cFo` :37719 steps the attacker 200 units behind its target), so it lands on the body's own
/// coordinate and comes back as [`Effect::Position`]; a lane row's one-number track and the
/// stage's fixed point keep refusing. Under the checkpoint-36 caps every body still refuses.
#[test]
fn an_army_body_is_moved_where_the_script_puts_it() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army_key = body_key(Body::Army(1));
    let army = handles[&army_key].handle().expect("army handle");
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
    let (x0, y0) = (units[0].x, units[0].y);
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
    match host.native(&mut ex, &mut vm, "SetUnitX", &[Value::Handle(army), Value::Real(-300.0)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "SetUnitX on a world unit"),
        other => panic!("a body's move under the checkpoint-36 caps: {other:?}"),
    }
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP37);
    host.native(&mut ex, &mut vm, "SetUnitX", &[Value::Handle(army), Value::Real(-300.0)]).expect("move x");
    host.native(&mut ex, &mut vm, "SetUnitY", &[Value::Handle(army), Value::Real(47.0)]).expect("move y");
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitX", &[Value::Handle(army)]).expect("x"), Value::Real(-300.0));
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitY", &[Value::Handle(army)]).expect("y"), Value::Real(47.0));
    assert_eq!(
        host.effects,
        [
            Effect::Position { target: Body::Army(1), key: army_key, x: -300.0, y: y0 },
            Effect::Position { target: Body::Army(1), key: army_key, x: -300.0, y: 47.0 },
        ]
    );
    let _ = x0;
    // A lane row walks a one-number track and the stage stands at the layer's own point: both
    // keep refusing, and each refusal names the body so a later census can tell them apart.
    for (handle, what) in [(lane, "lane"), (stage, "stage")] {
        match host.native(&mut ex, &mut vm, "SetUnitY", &[Value::Handle(handle), Value::Real(1.0)]) {
            Err(VmError::Unsupported(message)) => assert_eq!(message, format!("SetUnitY on a {what} body")),
            other => panic!("a {what} body's move: {other:?}"),
        }
    }
    // A script dummy is the VM's own unit, unchanged by this checkpoint.
    let dummy = vm.new_unit(VmUnit { type_id: type_id("e01J"), owner: 6, ..Default::default() });
    host.native(&mut ex, &mut vm, "SetUnitX", &[dummy.clone(), Value::Real(11.0)]).expect("dummy move");
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitX", &[dummy]).expect("dummy x"), Value::Real(11.0));
}

/// FOUNDATION checkpoint 37: `BlzSetUnitFacingEx` - "Same as `SetUnitFacing`, but turns the unit
/// around immediately" (common.j :28738, note at :16945) - on a world body, and the
/// `SetUnitLookAt`/`ResetUnitLookAt` pair that carries no number at all.
#[test]
fn a_body_turns_without_the_turn_animation_and_a_bone_look_stores_nothing() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let key = lane_key(0, 1);
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
    let turn = [Value::Handle(lane), Value::Real(251.0)];
    match host.native(&mut ex, &mut vm, "BlzSetUnitFacingEx", &turn) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "BlzSetUnitFacingEx"),
        other => panic!("the immediate turn under the checkpoint-36 caps: {other:?}"),
    }
    let look = [
        Value::Handle(lane),
        Value::Str("bone_head".into()),
        Value::Handle(lane),
        Value::Real(100.0),
        Value::Real(0.0),
        Value::Real(0.0),
    ];
    for name in ["SetUnitLookAt", "ResetUnitLookAt"] {
        match host.native(&mut ex, &mut vm, name, &look) {
            Err(VmError::Unsupported(native)) => assert_eq!(native, name),
            other => panic!("{name} under the checkpoint-36 caps: {other:?}"),
        }
    }
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP37);
    assert_eq!(host.native(&mut ex, &mut vm, "BlzSetUnitFacingEx", &turn).expect("turn"), Value::Null);
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitFacing", &[Value::Handle(lane)]).expect("facing"), Value::Real(251.0));
    assert_eq!(host.effects, [Effect::Facing { target: Body::Lane(0), key, value: 251.0 }]);
    for name in ["SetUnitLookAt", "ResetUnitLookAt"] {
        assert_eq!(host.native(&mut ex, &mut vm, name, &look).expect(name), Value::Null);
    }
    assert_eq!(host.effects.len(), 1, "a bone look stores nothing: {:?}", host.effects);
}

/// FOUNDATION checkpoint 37: the ladder rows `lEt` (`:9947`), `HEt` (`:12233`) and `OUt`
/// (`:8512`) stack on a world body are levels the port keeps, and their numbers are map data -
/// `Idef` per level for `A04N`/`A04O`/`A04P`, `isr2` for `A04R`, and the `Aegr` columns for
/// `A04Q`. Under the checkpoint-36 caps every one of them still refuses.
#[test]
fn a_lane_rows_stack_rows_are_levels_the_damage_model_reads() {
    let layer = layer_for_tests();
    let map = MapData::global().expect("map");
    // The rows' own numbers, from `war3map.w3a`: 0 at level 1, then the ladder.
    assert_eq!(map.ladder_armor(A04N, 0), 0.0);
    assert_eq!(map.ladder_armor(A04N, 1), 0.0);
    assert_eq!(map.ladder_armor(A04N, 2), -3.0);
    assert_eq!(map.ladder_armor(A04N, 11), -30.0);
    assert_eq!(map.ladder_armor(A04O, 2), -70.0);
    assert_eq!(map.ladder_armor(A04O, 11), -115.0);
    assert_eq!(map.ladder_armor(A04P, 2), -1.0);
    assert_eq!(map.ladder_armor(A04P, 41), -40.0);
    assert_eq!(map.a04r_taken(1), 0.0);
    assert_eq!(map.a04r_taken(26), -0.25);
    // `A04Q`'s columns: `Def1` is 1.0 at every level, `Def5` ramps 0.75 -> 1.15 over the 41 rows.
    assert_eq!(crate::story::a04q_damage_scale(1, crate::story::IncomingAttack::Piercing), 1.0);
    assert_eq!(crate::story::a04q_magic_taken(1), 0.75);
    assert_eq!(crate::story::a04q_magic_taken(41), f64::from(1.15f32));
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let key = lane_key(0, 1);
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP36);
    match host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(lane), Value::Int(A04N)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, format!("UnitAddAbility {} on a world unit", rawcode(A04N))),
        other => panic!("an `A04N` write under the checkpoint-36 caps: {other:?}"),
    }
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP37);
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(lane), Value::Int(A04N)]).expect("add"), Value::Bool(true));
    // `lEt`: add at level 1, then `SetUnitAbilityLevel(current + 1)` = 2.
    assert_eq!(host.native(&mut ex, &mut vm, "GetUnitAbilityLevel", &[Value::Handle(lane), Value::Int(A04N)]).expect("level"), Value::Int(1));
    host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(lane), Value::Int(A04N), Value::Int(2)]).expect("stack");
    host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(lane), Value::Int(A04Q), Value::Int(3)]).expect("absent row");
    assert_eq!(
        host.effects,
        [
            Effect::Level { target: Body::Lane(0), key, ability: A04N, level: 1 },
            Effect::Level { target: Body::Lane(0), key, ability: A04N, level: 2 },
        ],
        "a level write to a row the row does not carry is the engine's 0"
    );
    // `A04Q` at level 1 then 2 - the `OUt` shape.
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[Value::Handle(lane), Value::Int(A04Q)]).expect("add a04q"), Value::Bool(true));
    assert_eq!(host.effects.last(), Some(&Effect::Level { target: Body::Lane(0), key, ability: A04Q, level: 1 }));
    // The level clamps to the row's `alev` (`A04N` 11, `A04Q` 41).
    assert_eq!(max_level.get(&A04N), Some(&11));
    assert_eq!(max_level.get(&A04O), Some(&11));
}

/// FOUNDATION checkpoint 36: the premise behind answering `ShowUnit` of a world body with nothing
/// stored - the script has no reader of a unit's visibility at all.
#[test]
fn no_site_reads_a_units_visibility() {
    let script = &MapData::global().expect("map").script;
    for native in ["IsUnitHidden", "IsUnitVisible", "IsUnitDetected", "IsUnitFogged", "IsVisibleToPlayer"] {
        assert_eq!(script.matches(native).count(), 0, "{native}");
    }
    // The hides the census hits are the body's own phase machines (`:54368` hides the body and
    // `:54392` shows it again), which is what makes the call answerable with nothing stored.
    assert!(script.lines().nth(54367).expect("line").contains("ShowUnit(LoadUnitHandle(KR,0,as*$1f4),false)"));
    assert!(script.lines().nth(54391).expect("line").contains("ShowUnit(LoadUnitHandle(KR,0,as*$1f4),true)"));
}

/// FOUNDATION checkpoint 33: a runtime `UnitAddAbility` of an order-only row on a script dummy
/// is admitted (`jko` :21551-:21555, `DJF` :18186-:18188), and every order that names the row is
/// still refused rather than answered `false`.
#[test]
fn a_dummy_takes_an_order_only_row_and_its_order_stays_refused() {
    let layer = layer_for_tests();
    assert_eq!(layer.order_only_rows.get(&type_id("A0PW")).map(String::as_str), Some("innerfire"));
    assert_eq!(layer.order_only_rows.get(&type_id("A0PU")).map(String::as_str), Some("rejuvination"));
    assert_eq!(layer.order_only_rows.get(&type_id("A0TP")).map(String::as_str), Some("carrionswarm"));
    // The map defines no `A0ZZ` row at all: it stays out, so its write keeps refusing.
    assert!(!layer.order_only_rows.contains_key(&type_id("A0ZZ")));

    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let player = vm.player(4);
    let handles = SpellLayer::present(&mut vm, &units);
    let target = Value::Handle(handles[&body_key(Body::Army(1))].handle().expect("army handle"));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP33);
    // `jko` :21550 creates the per-player helper `h068` (an `hrif` child, `uaen` 0, `uabi`
    // `Aloc,Avul`): inert, so the creation is admitted.
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h068")), Value::Real(-9440.0), Value::Real(4488.0), Value::Real(0.0)])
        .expect("h068 is placed");
    for row in ["A0PW", "A0PU"] {
        assert_eq!(
            host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id(row))]).expect(row),
            Value::Bool(true),
            "{row}"
        );
        assert_eq!(
            host.native(&mut ex, &mut vm, "GetUnitAbilityLevel", &[dummy.clone(), Value::Int(type_id(row))]).expect(row),
            Value::Int(1),
            "{row} reads back"
        );
    }
    // `A0ZZ` has no row in this map: the write is not admitted.
    match host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A0ZZ"))]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("A0ZZ on a dummy"), "{why}"),
        other => panic!("A0ZZ: {other:?}"),
    }
    // The order each row exists for is refused, not answered false.
    for order in ["innerfire", "rejuvination"] {
        match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from(order)), target.clone()]) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{order}: {why}"),
            other => panic!("{order}: {other:?}"),
        }
    }
    // Under the checkpoint-32 caps the write is refused.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP32);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h068")), Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h068");
    match host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy, Value::Int(type_id("A0PW"))]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("A0PW on a dummy"), "{why}"),
        other => panic!("A0PW under the checkpoint-32 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 35: the tech pair answers the player's levels in the map's own
/// `war3map.w3q` upgrades - `GetPlayerTechCount` the level ("0 if the player has not researched
/// the upgrade at all", common.j :19703), `GetPlayerTechResearched` the same lookup as a boolean
/// (Blizzard.j `InitSummonableCaps` uses it as "has this upgrade"; `open-realm`'s `t_jass_map.c`
/// asserts the pair over one store, level 2 true and level 0 false) - and a write is what a later
/// read answers, journaled like every other write.
#[test]
fn the_tech_pair_answers_a_players_upgrade_levels() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let player = vm.player(4);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
    let id = type_id("R00R");
    let count = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, p: Value, specific: bool, id: i32| {
        host.native(ex, vm, "GetPlayerTechCount", &[p, Value::Int(id), Value::Bool(specific)])
    };
    let researched = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, p: Value, specific: bool, id: i32| {
        host.native(ex, vm, "GetPlayerTechResearched", &[p, Value::Int(id), Value::Bool(specific)])
    };
    let write = |host: &mut WorldHost<'_>, vm: &mut VmState, ex: &mut Exec<'_>, p: Value, id: i32, level: i32| {
        host.native(ex, vm, "SetPlayerTechResearched", &[p, Value::Int(id), Value::Int(level)])
    };
    // An upgrade nothing granted reads 0 (count) and false (researched).
    assert_eq!(count(&mut host, &mut vm, &mut ex, player.clone(), true, id).expect("unwritten"), Value::Int(0));
    assert_eq!(researched(&mut host, &mut vm, &mut ex, player.clone(), true, id).expect("unwritten"), Value::Bool(false));
    // A write is what the next read answers, both flags the same (no `udep` in this map).
    assert_eq!(write(&mut host, &mut vm, &mut ex, player.clone(), id, 2).expect("write"), Value::Null);
    assert_eq!(count(&mut host, &mut vm, &mut ex, player.clone(), true, id).expect("level"), Value::Int(2));
    assert_eq!(count(&mut host, &mut vm, &mut ex, player.clone(), false, id).expect("level"), Value::Int(2));
    assert_eq!(researched(&mut host, &mut vm, &mut ex, player.clone(), true, id).expect("level"), Value::Bool(true));
    // The write is carried to the episode, which owns `Player(0)`'s upgrade table.
    assert!(
        host.effects.contains(&Effect::Tech { player: 4, upgrade: id, level: 2 }),
        "{:?}",
        host.effects
    );
    // A level set back to 0 answers false (the `t_jass_map.c` round trip).
    assert_eq!(write(&mut host, &mut vm, &mut ex, player.clone(), id, 0).expect("write"), Value::Null);
    assert_eq!(researched(&mut host, &mut vm, &mut ex, player.clone(), false, id).expect("cleared"), Value::Bool(false));
    // A rolled-back dispatch leaves the table as it was.
    vm.begin();
    assert_eq!(write(&mut host, &mut vm, &mut ex, player.clone(), id, 7).expect("write"), Value::Null);
    vm.rollback();
    assert_eq!(count(&mut host, &mut vm, &mut ex, player.clone(), true, id).expect("level"), Value::Int(0));
    // A rawcode the map does not define as an upgrade is not answered on either side: for a unit
    // type the same native counts the units a player owns (common.j :19704).
    let unit_type = type_id("h013");
    for name in ["GetPlayerTechCount", "GetPlayerTechResearched"] {
        match host.native(&mut ex, &mut vm, name, &[player.clone(), Value::Int(unit_type), Value::Bool(true)]) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("h013"), "{name}: {why}"),
            other => panic!("{name} of a unit type: {other:?}"),
        }
    }
    match write(&mut host, &mut vm, &mut ex, player.clone(), unit_type, 1) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("h013"), "{why}"),
        other => panic!("SetPlayerTechResearched of a unit type: {other:?}"),
    }
    // A non-player is refused rather than stored under a key no player has.
    for name in ["GetPlayerTechCount", "GetPlayerTechResearched", "SetPlayerTechResearched"] {
        let args = [Value::Null, Value::Int(id), Value::Bool(true)];
        match host.native(&mut ex, &mut vm, name, &args) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("non-player"), "{name}: {why}"),
            other => panic!("{name} of a non-player: {other:?}"),
        }
    }
    // Under the checkpoint-34 caps none of the three is answered.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP34);
    for name in CP35_NATIVES {
        let args = [player.clone(), Value::Int(id)];
        match host.native(&mut ex, &mut vm, name, &args) {
            Err(VmError::Unsupported(_)) => {}
            other => panic!("{name} under the checkpoint-34 caps: {other:?}"),
        }
    }
}

/// FOUNDATION checkpoint 35: an `AUcs` row whose `Ucs1` is 0 lands nothing and answers true; a
/// row with any damage refuses (the wave's channel geometry and damage typing are not modelled),
/// and under the checkpoint-34 caps both keep the checkpoint-32 refusal.
#[test]
fn a_zero_damage_carrion_swarm_lands_nothing() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", true);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let point = Value::Handle(vm.alloc(HandleObj::Location(-100.0, 0.0)));
    // `e03E` carries `A0H1` (Ucs1 0, Ucs2 70000000): a wave that deals no damage.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
    let quiet = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("e03E")), Value::Real(-100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e03E is placed");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[quiet.clone(), Value::Str(Arc::from("carrionswarm")), point.clone()]).expect("quiet wave"),
        Value::Bool(true)
    );
    // Nothing landed: no damage, no buff.
    assert!(host.effects.is_empty(), "{:?}", host.effects);
    // `e01J` carries `A0TP` (Ucs1 6000): the wave's damage is not modelled.
    let loud = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e01J")), Value::Real(-100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e01J is placed");
    match host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[loud.clone(), Value::Str(Arc::from("carrionswarm")), point.clone()]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("carrionswarm damage"), "{why}"),
        other => panic!("carrionswarm: {other:?}"),
    }
    // Under the checkpoint-34 caps both are the checkpoint-32 refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP34);
    for dummy in [quiet, loud] {
        match host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[dummy, Value::Str(Arc::from("carrionswarm")), point.clone()]) {
            Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
            other => panic!("carrionswarm under the checkpoint-34 caps: {other:?}"),
        }
    }
}

/// FOUNDATION checkpoint 35: `specificonly` selects whether dependency equivalents count
/// (`udep`, common.j :19720-:19724). No `war3map.w3q` row of this map writes `udep` at all, so
/// the flag cannot change an answer here - and every rawcode the script's tech reads name is one
/// of the table's 110 upgrades, which is what the world host's refusal of anything else rests on.
#[test]
fn no_upgrade_in_the_map_has_dependency_equivalents() {
    let map = MapData::global().expect("map");
    let udep = "udep".to_owned();
    let with_equivalents: Vec<&String> = map
        .upgrades
        .w3q
        .entries
        .iter()
        .filter(|(_, entry)| entry.fields.keys().any(|(field, _)| *field == udep))
        .map(|(id, _)| id)
        .collect();
    assert!(with_equivalents.is_empty(), "{with_equivalents:?}");
    // The script's own read sites: 24 distinct rawcodes, every one an upgrade of the table.
    let mut named: Vec<String> = Vec::new();
    let rest = map.script.as_str();
    for needle in ["GetPlayerTechCount(", "GetPlayerTechResearched("] {
        let mut from = 0;
        while let Some(at) = rest[from..].find(needle) {
            let start = from + at + needle.len();
            let tail = &rest[start..];
            let Some(comma) = tail.find(",$") else { break };
            let raw = &tail[comma + 2..];
            let code = raw.get(..8).filter(|c| c.chars().all(|ch| ch.is_ascii_hexdigit()));
            if let Some(code) = code {
                let id = crate::unpack::h(code).expect("rawcode");
                if !named.contains(&id) {
                    named.push(id);
                }
            }
            from = start;
        }
    }
    assert_eq!(named.len(), 24, "{named:?}");
    let upgrades = map.spell_upgrades();
    for id in &named {
        assert!(upgrades.contains(&type_id(id)), "{id} is not an upgrade of the w3q table");
    }
}

/// FOUNDATION checkpoint 40: a `thunderbolt` row that **carries** damage lands it on the target,
/// with the ability-damage typing `engine-external:ability-damage-type` registers - `ATTACK_TYPE_NORMAL`
/// (the "Spells" column, common.j :27294) and the base's own damage type (`Sonic` for `AHtb`,
/// common.j :2313 / Hive 316271). Under the checkpoint-39 caps the same row keeps the checkpoint-35
/// refusal, so the checkpoint-39 column of a measurement does not move.
#[test]
fn a_bolt_that_carries_damage_lands_it_on_its_target() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", true);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let handles = SpellLayer::present(&mut vm, &units);
    let stage = Value::Handle(handles[&body_key(Body::Stage)].handle().expect("stage handle"));
    let player = vm.player(0);
    // `e02Q` carries `A0DR`, an `AHtb` row whose `Htb1` is 1.0: a bolt with damage. It is created on
    // the stage's own point so the cast has no missile to fly (the base's `amsp` is not in the map's
    // table, and a bolt that has to travel without one stays refused).
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP40);
    let (sx, sy) = layer.stage_xy;
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e02Q")), Value::Real(sx), Value::Real(sy), Value::Real(0.0)])
        .expect("e02Q is placed");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from("thunderbolt")), stage.clone()]).expect("thunderbolt"),
        Value::Bool(true)
    );
    let hit = host
        .effects
        .iter()
        .find_map(|e| match e {
            Effect::Damage { target: Body::Stage, amount, attack, damage } => Some((*amount, *attack, *damage)),
            _ => None,
        })
        .expect("the bolt's damage landed");
    assert_eq!(hit, (1.0, ATTACK_TYPE_SPELLS, DAMAGE_TYPE_SONIC), "{:?}", host.effects);
    // The stun the same row carries still lands (its `adur`/`ahdu` are 0.01).
    assert!(host.effects.iter().any(|e| matches!(e, Effect::Buff { target: Body::Stage, .. })), "{:?}", host.effects);
    // Under the checkpoint-39 caps the bolt's damage is the checkpoint-35 refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP39);
    let player = vm.player(0);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e02Q")), Value::Real(sx), Value::Real(sy), Value::Real(0.0)])
        .expect("e02Q is placed");
    match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy, Value::Str(Arc::from("thunderbolt")), stage]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("thunderbolt damage"), "{why}"),
        other => panic!("thunderbolt under the checkpoint-39 caps: {other:?}"),
    }
    // The two bases' damage types are the ones their engine rows carry (Hive 316271's table):
    // `Awfb` fire, `AHtb`/`AUcs` sonic.
    assert_eq!(CastKind::Firebolt.ability_damage_type(), DAMAGE_TYPE_FIRE);
    assert_eq!(CastKind::Thunderbolt.ability_damage_type(), DAMAGE_TYPE_SONIC);
    assert_eq!(CastKind::CarrionSwarm.ability_damage_type(), DAMAGE_TYPE_SONIC);
    assert_ne!(DAMAGE_TYPE_SONIC, crate::episode::SPELL_DAMAGE_TYPE_NORMAL, "an ability's damage never takes armour");
}

/// FOUNDATION checkpoint 40: the `AUcs` wave sweeps its channel - the segment from the caster toward
/// the ordered point for `Ucs3`, its radius growing from `aare` to `Ucs4` - and lands `Ucs1` on every
/// body it covers, once each. `e01J`'s `A0TP` is 6000 damage, 1050 out, 250 wide at the caster and
/// 375 at the far end (its `Ucs2` cap is 70,000,000, so the bound never bites).
#[test]
fn the_carrion_wave_sweeps_the_bodies_its_channel_covers() {
    let layer = layer_for_tests();
    let mut units = sample_world(layer, "h013", false);
    // The two lane rows only: the stage and the army body are outside this test's question.
    units.retain(|u| matches!(u.body, Body::Lane(_)));
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP40);
    // A quarter of the way down the lane from the first row, aimed at it: the corridor runs
    // 2050 -> 3100 along +x, 250 wide at the caster and 375 at the far end. The first row (2100, 0)
    // sits on the axis and the second (2150, 50) is 50 off it, inside the widening radius.
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("e01J")), Value::Real(2050.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e01J is placed");
    let point = Value::Handle(vm.alloc(HandleObj::Location(2100.0, 0.0)));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[dummy.clone(), Value::Str(Arc::from("carrionswarm")), point]).expect("the wave"),
        Value::Bool(true)
    );
    let mut hits: Vec<(Body, f32, i32, i32)> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Damage { target, amount, attack, damage } => Some((*target, *amount, *attack, *damage)),
            _ => None,
        })
        .collect();
    hits.sort_by_key(|(body, ..)| match body {
        Body::Lane(index) => *index,
        _ => usize::MAX,
    });
    assert_eq!(hits, vec![(Body::Lane(0), 6000.0, ATTACK_TYPE_SPELLS, DAMAGE_TYPE_SONIC), (Body::Lane(1), 6000.0, ATTACK_TYPE_SPELLS, DAMAGE_TYPE_SONIC)], "{:?}", host.effects);
    // The channel is `Ucs3` long: aimed at the same point from 1000 units further back, the wave
    // ends at 2050 and neither row is inside it.
    host.effects.clear();
    let far = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("e01J")), Value::Real(1000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e01J is placed again");
    let point = Value::Handle(vm.alloc(HandleObj::Location(2100.0, 0.0)));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[far.clone(), Value::Str(Arc::from("carrionswarm")), point]).expect("the wave"),
        Value::Bool(true)
    );
    assert!(host.effects.is_empty(), "the channel stopped short: {:?}", host.effects);
    // A wave ordered onto the caster's own point runs along the caster's facing - the shape four of
    // the map's six sites use (the dummy is created facing `GetUnitFacing(attacker)`, then ordered to
    // cast at its own location). The dummy created at (2050, 0) faces 0 = +x, so the same two rows
    // are covered as when the point named the first of them.
    host.effects.clear();
    let own = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("e01J")), Value::Real(2050.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e01J is placed facing east");
    let point = Value::Handle(vm.alloc(HandleObj::Location(2050.0, 0.0)));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[own.clone(), Value::Str(Arc::from("carrionswarm")), point]).expect("the wave"),
        Value::Bool(true)
    );
    let swept: Vec<Body> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Damage { target, .. } => Some(*target),
            _ => None,
        })
        .collect();
    assert_eq!(swept, vec![Body::Lane(0), Body::Lane(1)], "{:?}", host.effects);
    // Under the checkpoint-39 caps the same cast is the checkpoint-35 refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP39);
    let player = vm.player(0);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e01J")), Value::Real(2050.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e01J is placed");
    let point = Value::Handle(vm.alloc(HandleObj::Location(2100.0, 0.0)));
    match host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[dummy, Value::Str(Arc::from("carrionswarm")), point]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("carrionswarm damage"), "{why}"),
        other => panic!("carrionswarm under the checkpoint-39 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 35: an `AHtb` row is the zero-damage stun the `Awfb` arm already knows -
/// `Htb1` 0 on every map row, the row's `adur`/`ahdu` the stun's length - so a dummy ordered
/// `thunderbolt` lands it instead of rolling the machine back. Under the checkpoint-34 caps the
/// order keeps the checkpoint-32 refusal (the same string, so the census does not move).
#[test]
fn an_ahtb_thunderbolt_lands_the_zero_damage_stun() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", true);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let handles = SpellLayer::present(&mut vm, &units);
    let stage = Value::Handle(handles[&body_key(Body::Stage)].handle().expect("stage handle"));
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP35);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e01J")), Value::Real(-100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("the carrier is placed");
    match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from("thunderbolt")), stage.clone()]) {
        Ok(Value::Bool(true)) => {}
        other => panic!("thunderbolt: {other:?}"),
    }
    let stun = host
        .effects
        .iter()
        .find_map(|e| match e {
            Effect::Buff { target: Body::Stage, id: 0, buff, .. } => Some(*buff),
            _ => None,
        })
        .expect("the stage is stunned");
    assert_eq!(stun.kind, BuffKind::Stun);
    assert!((stun.until - stun.from - 2.0).abs() < 1e-4, "{stun:?}");
    // A point order for a unit-target cast is rejected, not refused.
    let point = Value::Handle(vm.alloc(HandleObj::Location(0.0, 0.0)));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrder", &[dummy.clone(), Value::Str(Arc::from("thunderbolt")), point]).expect("point order"),
        Value::Bool(false)
    );
    // Under the checkpoint-34 caps the order is the checkpoint-32 refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP34);
    match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy, Value::Str(Arc::from("thunderbolt")), stage]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
        other => panic!("thunderbolt under the checkpoint-34 caps: {other:?}"),
    }
}

/// The unpack directory the map's own object files are read from (`war3map.w3a`/`w3t`), the same
/// upward walk `crate::objects`' tests do.
fn unpack_dir() -> Option<std::path::PathBuf> {
    let mut starts: Vec<std::path::PathBuf> = Vec::new();
    starts.push(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        let mut here = start;
        loop {
            let candidate = here.join("waves/ordr-2331-rules/unpack");
            if candidate.join("war3map.w3u").is_file() {
                return Some(candidate);
            }
            if !here.pop() {
                break;
            }
        }
    }
    None
}

/// FOUNDATION checkpoint 39 report: the 400-dispatch sample under [`Caps::CP39`] next to
/// [`Caps::CP38`], with the rollbacks that remain and the JASS line each remaining handler stops at.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp39_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp39_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP39_FROM", 0), env_num("CP39_TO", usize::MAX));
    let short_only = std::env::var("CP39_SHORT_ONLY").is_ok();
    let whole = from == 0 && to == usize::MAX && !short_only;
    let mut clean38: Vec<&str> = Vec::new();
    let mut clean39: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp38 = sample_handler_with(layer, Caps::CP38, &h.unit, 100).0;
        let (cp39, rolled, errors) = sample_handler_with(layer, Caps::CP39, &h.unit, 100);
        if cp38 == 400 {
            clean38.push(h.unit.as_str());
        }
        if cp39 == 400 {
            clean39.push(h.unit.as_str());
            if cp38 != 400 {
                added.push(h.unit.as_str());
                println!("SPELLCP39ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp38, cp39);
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP39, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP39, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP39\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp38, cp39, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean38.iter().copied().filter(|u| !clean39.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP39ALL clean38={} clean39={} added={added:?} dropped={dropped:?} census={}",
            clean38.len(),
            clean39.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP39SLICE from={from} to={to} short_only={short_only} clean39={} added={added:?} census={census:?}", clean39.len());
    }
}


/// FOUNDATION checkpoint 40 report: the 400-dispatch sample under [`Caps::CP40`] next to
/// [`Caps::CP40`], with the rollbacks that remain and the JASS line each remaining handler stops at.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp40_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp40_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP40_FROM", 0), env_num("CP40_TO", usize::MAX));
    let short_only = std::env::var("CP40_SHORT_ONLY").is_ok();
    let clean_only = std::env::var("CP40_CLEAN_ONLY").is_ok();
    let whole = from == 0 && to == usize::MAX && !short_only;
    let mut clean_prev: Vec<&str> = Vec::new();
    let mut clean_now: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if clean_only && !SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp_prev = sample_handler_with(layer, Caps::CP39, &h.unit, 100).0;
        let (cp_now, rolled, errors) = sample_handler_with(layer, Caps::CP40, &h.unit, 100);
        if cp_prev == 400 {
            clean_prev.push(h.unit.as_str());
        }
        if cp_now == 400 {
            clean_now.push(h.unit.as_str());
            if cp_prev != 400 {
                added.push(h.unit.as_str());
                println!("SPELLCP40ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp_prev, cp_now);
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP40, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP40, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP40\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp_prev, cp_now, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean_prev.iter().copied().filter(|u| !clean_now.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP40ALL clean_prev={} clean_now={} added={added:?} dropped={dropped:?} census={}",
            clean_prev.len(),
            clean_now.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP40SLICE from={from} to={to} short_only={short_only} clean_now={} added={added:?} census={census:?}", clean_now.len());
    }
}

// ---------------------------------------------------------------------------
// FOUNDATION checkpoint 44: the player's hero group, and the mass `A04M` write
// ---------------------------------------------------------------------------

/// One army body of the checkpoint-44 sample, standing at `x` with the class set and the rows the
/// test needs (`A07O`, the hero class).
fn cp44_body(uid: u32, x: f32, hero: bool, a07o: bool) -> WorldUnit {
    let layer = layer_for_tests();
    let mut units = sample_world(layer, "h05C", false);
    let mut u = units.remove(0);
    u.body = Body::Army(uid);
    u.key = body_key(Body::Army(uid));
    u.x = x;
    u.y = 0.0;
    u.classes.clear();
    if hero {
        u.classes.insert("hero".to_owned());
    }
    u.abilities.clear();
    if a07o {
        u.abilities.insert(A07O, 1);
    }
    u
}

/// The A04M level writes a `bFF` body (`LEt(GetEnumUnit(),2)`, `:36648-:36650`) landed, in order:
/// the add at level 1, then `SetUnitAbilityLevel(current + 2)`.
fn a04m_writes(host: &WorldHost) -> Vec<(Body, i32)> {
    host.effects
        .iter()
        .filter_map(|e| match e {
            Effect::Level { target, ability, level, .. } if *ability == A04M => Some((*target, *level)),
            _ => None,
        })
        .collect()
}

/// FOUNDATION checkpoint 44: `cO[gv[0]]` is presented as the group `xWo` (`:77018-:77025`) fills -
/// a `Player(0)` body that carries `A07O` **and** is a hero - at the slot the map's own pool
/// allocator `K6F` hands out. The two tests `xWo` makes are applied separately: a hero without
/// `A07O` is out, and a non-hero with `A07O` is out. Under the checkpoint-40 configuration the
/// group is not presented at all, so the answer sits behind its own field.
#[test]
fn the_hero_group_is_xwos_a07o_hero_rule_presented_to_the_vm() {
    let layer = layer_for_tests();
    let units = vec![
        cp44_body(1, 2000.0, true, true),
        cp44_body(2, 2010.0, true, false),
        cp44_body(3, 2020.0, false, true),
        cp44_body(4, 2030.0, true, true),
    ];
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    for (caps, expected) in [(Caps::CP44, Some(vec![1u32, 4])), (Caps::CP40, None)] {
        let mut vm = (*layer.init).clone();
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, caps);
        let handles = SpellLayer::present(&mut vm, &units);
        layer.seed_hero_group(&mut host, &mut vm, &units).expect("seed");
        let slot = vm.global_elem(&layer.prog, "gv", 0).expect("gv").int();
        let Some(expected) = expected else {
            assert_eq!(slot, 0, "checkpoint 40 does not allocate the slot");
            assert!(vm.global_elem(&layer.prog, "cO", 0).is_some_and(|v| v.handle().is_none()), "cO[0] stays null");
            continue;
        };
        assert!(slot > 0, "K6F allocated a slot");
        let group = vm.global_elem(&layer.prog, "cO", slot).expect("cO");
        let members = vm.group_units(&group).expect("a group").to_vec();
        let want: Vec<u32> = expected
            .iter()
            .map(|uid| handles[&body_key(Body::Army(*uid))].handle().expect("handle"))
            .collect();
        assert_eq!(members, want, "only the A07O heroes of Player(0)");
    }
}

/// FOUNDATION checkpoint 44: with the group presented, the map's own `ForGroup(cO[gv[p]], body)`
/// walks it - here `bFF` (`:36648`, the `LEt(GetEnumUnit(),2)` callback five `hft` sites pass), which
/// lands `A04M` on every member. This is the write the audit called "not modelled: the group it
/// walks is empty in the port"; the group is what `xWo` gives, and the level lands.
#[test]
fn for_group_over_the_seeded_hero_group_writes_a04m_on_every_member() {
    let layer = layer_for_tests();
    let units = vec![
        cp44_body(1, 2000.0, true, true),
        cp44_body(2, 2010.0, true, false),
        cp44_body(4, 2030.0, true, true),
    ];
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = (*layer.init).clone();
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP44);
    SpellLayer::present(&mut vm, &units);
    layer.seed_hero_group(&mut host, &mut vm, &units).expect("seed");
    let slot = vm.global_elem(&layer.prog, "gv", 0).expect("gv").int();
    let group = vm.global_elem(&layer.prog, "cO", slot).expect("cO");
    let callback = layer.prog.func("bFF").expect("bFF");
    Exec { prog: &layer.prog }
        .run_native(&mut host, &mut vm, "ForGroup", vec![group, Value::Code(callback)])
        .expect("ForGroup");
    assert_eq!(
        a04m_writes(&host),
        [(Body::Army(1), 1), (Body::Army(1), 3), (Body::Army(4), 1), (Body::Army(4), 3)],
        "the add at level 1, then current + 2, on the same two heroes the group holds"
    );
}

/// FOUNDATION checkpoint 44: `hft` (`:6134-:6137`) - the map's `GroupEnumUnitsInRangeOfLoc`
/// into a pooled group followed by `ForGroup` over it - walks the **presented** world, so its
/// `A04M` write lands on every body inside the radius. It is not the hero group at any point: the
/// slot is a fresh one from the map's own `K6F`, and the enumeration fills it from the bodies the
/// episode simulates (`hft`'s own two lines). This is the mechanism the trait entry's mass-write
/// residual named as missing; what blocks its sites is upstream of it, not the enumeration.
#[test]
fn hft_walks_the_presented_bodies_and_its_a04m_write_lands_on_them() {
    let layer = layer_for_tests();
    // The sample world: the army body at (2000,0), two lane rows at (2100,0) and (2150,50), the
    // stage far away at the layer's stage point.
    let units = sample_world(layer, "h05C", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = (*layer.init).clone();
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP44);
    SpellLayer::present(&mut vm, &units);
    let k6f = layer.prog.func("K6F").expect("K6F");
    let hft = layer.prog.func("hft").expect("hft");
    let callback = layer.prog.func("bFF").expect("bFF");
    let slot = Exec { prog: &layer.prog }.call(&mut host, &mut vm, k6f, Vec::new()).expect("K6F").int();
    assert!(slot > 0, "a fresh pooled slot");
    let centre = Value::Handle(vm.alloc(crate::jass_vm::HandleObj::Location(2000.0, 0.0)));
    Exec { prog: &layer.prog }
        .call(&mut host, &mut vm, hft, vec![Value::Int(slot), Value::Real(700.0), centre, Value::Null, Value::Code(callback)])
        .expect("hft");
    assert_eq!(
        a04m_writes(&host),
        [
            (Body::Army(1), 1),
            (Body::Army(1), 3),
            (Body::Lane(0), 1),
            (Body::Lane(0), 3),
            (Body::Lane(1), 1),
            (Body::Lane(1), 3),
        ],
        "every presented body within 700, the army body included, and nothing outside it (the stage)"
    );
}

/// FOUNDATION checkpoint 44 report: the 400-dispatch sample under [`Caps::CP44`] next to
/// [`Caps::CP40`], with the rollbacks that remain and the JASS line each remaining handler stops at.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp44_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp44_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP44_FROM", 0), env_num("CP44_TO", usize::MAX));
    let n = env_num("CP44_N", 100) as u32;
    let short_only = std::env::var("CP44_SHORT_ONLY").is_ok();
    let whole = from == 0 && to == usize::MAX && !short_only;
    let mut clean_prev: Vec<&str> = Vec::new();
    let mut clean_now: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp_prev = sample_handler_with(layer, Caps::CP40, &h.unit, n).0;
        let (cp_now, rolled, errors) = sample_handler_with(layer, Caps::CP44, &h.unit, n);
        if cp_prev == 4 * n {
            clean_prev.push(h.unit.as_str());
        }
        if cp_now == 4 * n {
            clean_now.push(h.unit.as_str());
            if cp_prev != 4 * n {
                added.push(h.unit.as_str());
                println!("SPELLCP44ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp_prev, cp_now);
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP44, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP44, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP44\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp_prev, cp_now, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean_prev.iter().copied().filter(|u| !clean_now.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP44ALL clean_prev={} clean_now={} added={added:?} dropped={dropped:?} census={}",
            clean_prev.len(),
            clean_now.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP44SLICE from={from} to={to} short_only={short_only} clean_now={} added={added:?} census={census:?}", clean_now.len());
    }
}

/// FOUNDATION checkpoint 45 report: the 400-dispatch sample under [`Caps::CP45`] next to
/// [`Caps::CP44`], with the rollbacks that remain and the JASS line each remaining handler stops at.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp45_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp45_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP45_FROM", 0), env_num("CP45_TO", usize::MAX));
    let n = env_num("CP45_N", 100) as u32;
    let short_only = std::env::var("CP45_SHORT_ONLY").is_ok();
    let whole = from == 0 && to == usize::MAX && !short_only;
    let mut clean_prev: Vec<&str> = Vec::new();
    let mut clean_now: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp_prev = sample_handler_with(layer, Caps::CP44, &h.unit, n).0;
        let (cp_now, rolled, errors) = sample_handler_with(layer, Caps::CP45, &h.unit, n);
        if cp_prev == 4 * n {
            clean_prev.push(h.unit.as_str());
        }
        if cp_now == 4 * n {
            clean_now.push(h.unit.as_str());
            if cp_prev != 4 * n {
                added.push(h.unit.as_str());
                println!("SPELLCP45ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp_prev, cp_now);
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP45, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP45, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP45\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp_prev, cp_now, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean_prev.iter().copied().filter(|u| !clean_now.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP45ALL clean_prev={} clean_now={} added={added:?} dropped={dropped:?} census={}",
            clean_prev.len(),
            clean_now.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP45SLICE from={from} to={to} short_only={short_only} clean_now={} added={added:?} census={census:?}", clean_now.len());
    }
}

/// FOUNDATION checkpoint 45: `AEfk`'s Fan of Knives - an **immediate** radial cast from the map's own
/// site shape (`xRo` :76961-:76972: an `h0F5`, `UnitAddAbility(A08L)`, `IssueImmediateOrderById
/// fanofknives`) - damages every enemy inside `aare` and nothing on the caster's own side. `A08L`'s
/// row is `Efk1` 1500, `Efk3` 7 targets, `Efk2` 800,000,000 (a bound no cast of it can reach) at
/// `aare` 1150, and its damage type is the engine's `Enhanced` (armour-bypassing).
#[test]
fn a_fan_of_knives_casts_its_row_damage_on_the_enemies_inside_its_radius() {
    use crate::spell::{DAMAGE_TYPE_ENHANCED, CastKind};
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP45);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A08L"))]).expect("the row"), Value::Bool(true));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[dummy.clone(), Value::Str(Arc::from("fanofknives"))]).expect("fanofknives"),
        Value::Bool(true)
    );
    let mut hits: Vec<(Body, f32, i32, i32)> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Damage { target, amount, attack, damage } => Some((*target, *amount, *attack, *damage)),
            _ => None,
        })
        .collect();
    hits.sort_by_key(|(body, ..)| match body {
        Body::Lane(index) => *index,
        _ => usize::MAX,
    });
    assert_eq!(
        hits,
        vec![
            (Body::Lane(0), 1500.0, ATTACK_TYPE_SPELLS, DAMAGE_TYPE_ENHANCED),
            (Body::Lane(1), 1500.0, ATTACK_TYPE_SPELLS, DAMAGE_TYPE_ENHANCED),
        ],
        "the two enemies inside 1150, and not the army body on the caster's own side: {:?}",
        host.effects
    );
    assert_eq!(CastKind::FanOfKnives.ability_damage_type(), DAMAGE_TYPE_ENHANCED);
    assert_ne!(DAMAGE_TYPE_ENHANCED, crate::episode::SPELL_DAMAGE_TYPE_NORMAL, "Fan of Knives bypasses armour");
    // Under the checkpoint-44 caps the same order keeps the checkpoint-32 refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP44);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A08L"))]).expect("the row"), Value::Bool(true));
    match host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[dummy, Value::Str(Arc::from("fanofknives"))]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("fanofknives"), "{why}"),
        other => panic!("fanofknives under the checkpoint-44 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 45: `AOcl`'s Chain Lightning (`IEo` :15868-:15879: an `h0F5` given `A054`,
/// ordered `chainlightning` at the body it attacked). `A054` is `Ocl1` 6000, `Ocl2` 8 targets,
/// `Ocl3` -0.1 - a **negative** reduction, so each jump is 1.1x the last: 6000, then 6600.
#[test]
fn a_chain_lightning_jumps_through_the_bodies_its_row_names() {
    use crate::spell::{DAMAGE_TYPE_LIGHTNING, CastKind};
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP45);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A054"))]).expect("the row"), Value::Bool(true));
    let target = vm.host_units.get(&crate::spell::lane_key(0, 1)).copied().map(Value::Handle).expect("the presented row");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from("chainlightning")), target]).expect("chainlightning"),
        Value::Bool(true)
    );
    let hits: Vec<(Body, f32, i32, i32)> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Damage { target, amount, attack, damage } => Some((*target, *amount, *attack, *damage)),
            _ => None,
        })
        .collect();
    assert_eq!(
        hits,
        vec![
            (Body::Lane(0), 6000.0, ATTACK_TYPE_SPELLS, DAMAGE_TYPE_LIGHTNING),
            (Body::Lane(1), 6600.0, ATTACK_TYPE_SPELLS, DAMAGE_TYPE_LIGHTNING),
        ],
        "the ordered body then the one jump its `aare` reaches, at `1 - Ocl3` = 1.1: {:?}",
        host.effects
    );
    assert_eq!(CastKind::ChainLightning.ability_damage_type(), DAMAGE_TYPE_LIGHTNING);
}

/// FOUNDATION checkpoint 45: `ANab`'s Acid Bomb (`h0AH` `DCo` :9042-:9067 / `h0AI` `pSo`
/// :64254-:64338, both through a paper doll carrying `A0S7`). `A0S7` is `Nab4` 80,000 impact,
/// `Nab5` 80,000 a tick every `Nab6` 0.27 s for `adur` 2.7, and `Nab3` 25 armour removed for the same
/// duration - three effects from one cast, with no armour on the damage (`Shadow Strike`).
#[test]
fn an_acid_cast_lands_its_impact_its_armour_cut_and_a_tick_channel() {
    use crate::spell::{BuffKind, CastKind, DAMAGE_TYPE_SHADOW_STRIKE};
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP45);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A0S7"))]).expect("the row"), Value::Bool(true));
    let target = vm.host_units.get(&crate::spell::lane_key(0, 1)).copied().map(Value::Handle).expect("the presented row");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy, Value::Str(Arc::from("acidbomb")), target]).expect("acidbomb"),
        Value::Bool(true)
    );
    let impact: Vec<(Body, f32, i32, i32)> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Damage { target, amount, attack, damage } => Some((*target, *amount, *attack, *damage)),
            _ => None,
        })
        .collect();
    assert_eq!(impact, vec![(Body::Lane(0), 80_000.0, ATTACK_TYPE_SPELLS, DAMAGE_TYPE_SHADOW_STRIKE)], "{:?}", host.effects);
    let cut = host
        .effects
        .iter()
        .find_map(|e| match e {
            Effect::Buff { target: Body::Lane(0), buff, .. } if matches!(buff.kind, BuffKind::Armor { .. }) => Some(*buff),
            _ => None,
        })
        .expect("the armour cut landed");
    assert_eq!(cut.kind, BuffKind::Armor { delta: -25.0 });
    assert!((cut.until - 2.7).abs() < 1e-5, "{cut:?}");
    let dot = host
        .effects
        .iter()
        .find_map(|e| match e {
            Effect::Dot { target: Body::Lane(0), interval, amount, .. } => Some((*interval, *amount)),
            _ => None,
        })
        .expect("the tick channel opened");
    assert_eq!(dot.0, f64::from(0.27_f32));
    assert_eq!(dot.1, 80_000.0);
    assert_eq!(CastKind::AcidBomb.ability_damage_type(), DAMAGE_TYPE_SHADOW_STRIKE);
}

/// FOUNDATION checkpoint 45: `Afae`'s Faerie Fire (`h06X` `ipo` :55413-:55423, an `e0LE` ordered
/// `faeriefire` by id). `A10I` - the map's only `Afae` row - is `Fae1` 50 armour removed for `adur`
/// 60, and no damage at all.
#[test]
fn a_faerie_fire_removes_the_rows_defense_for_its_duration() {
    use crate::spell::BuffKind;
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP45);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A10I"))]).expect("the row"), Value::Bool(true));
    let target = vm.host_units.get(&crate::spell::lane_key(1, 2)).copied().map(Value::Handle).expect("the presented row");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy, Value::Str(Arc::from("faeriefire")), target]).expect("faeriefire"),
        Value::Bool(true)
    );
    let buff = host
        .effects
        .iter()
        .find_map(|e| match e {
            Effect::Buff { target: Body::Lane(1), buff, .. } => Some(*buff),
            _ => None,
        })
        .expect("the defence cut landed");
    assert_eq!(buff.kind, BuffKind::Armor { delta: -50.0 });
    assert!((buff.until - 60.0).abs() < 1e-5, "{buff:?}");
    assert!(
        !host.effects.iter().any(|e| matches!(e, Effect::Damage { .. })),
        "faerie fire deals no damage: {:?}",
        host.effects
    );
}

/// FOUNDATION checkpoint 45: `Acht`'s Howl of Terror and `Aroa`'s Roar (`h03E` `XEo` :32831-:32857
/// and `h036` `b9F` :36351-:36369) - one number, `Roa1`, as a damage-dealt fraction on the bodies the
/// row's `atar` names inside `aare`.
///
/// The map's howl rows name `self,friend,player` in their `atar` and write a **negative** `Roa1`
/// (`A0MU`: -0.33 at 900 for 4.5 s), so the buff lands on the caster's own side only - the army body.
/// Its roar row (`A0LS`: +0.6 at 900 for 40 s) names `enemies` too and still lands on the army body
/// alone: both rows also name `invulnerable`, which *replaces* the vulnerability category's default
/// (`targets_allow`), and the map's army types carry `invulnerable` in their own `targ` words
/// (`h013`: `giant`, `invulnerable`, `targ:ground`) while every lane row is vulnerable. So the
/// fraction moves the army's own attack and nothing else, which is the only place the port computes
/// a damage-dealt number at all.
#[test]
fn a_howl_and_a_roar_land_their_damage_fraction_on_the_bodies_they_name() {
    use crate::spell::BuffKind;
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP45);
    let howl = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[howl.clone(), Value::Int(type_id("A0MU"))]).expect("the row"), Value::Bool(true));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[howl, Value::Str(Arc::from("howlofterror"))]).expect("howlofterror"),
        Value::Bool(true)
    );
    let landed: Vec<(Body, BuffKind, f64)> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Buff { target, buff, .. } => Some((*target, buff.kind, buff.until)),
            _ => None,
        })
        .collect();
    assert_eq!(
        landed,
        vec![(Body::Army(1), BuffKind::Damage { fraction: -0.33 }, 4.5)],
        "the caster's own side inside 900, and nothing else: {:?}",
        host.effects
    );
    // The roar names the enemies too, so the same shape lands on all three bodies - and its fraction
    // is the positive one the row writes.
    host.effects.clear();
    let roar = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed again");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[roar.clone(), Value::Int(type_id("A0LS"))]).expect("the row"), Value::Bool(true));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[roar, Value::Str(Arc::from("roar"))]).expect("roar"),
        Value::Bool(true)
    );
    let landed: Vec<(Body, BuffKind, f64)> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Buff { target, buff, .. } => Some((*target, buff.kind, buff.until)),
            _ => None,
        })
        .collect();
    assert_eq!(
        landed,
        vec![(Body::Army(1), BuffKind::Damage { fraction: 0.6 }, 40.0)],
        "the row's `invulnerable` word admits the army body and not a vulnerable lane row: {:?}",
        host.effects
    );
}

/// FOUNDATION checkpoint 46: `ACac` (Command Aura) on a timed dummy is a **damage** aura. The map's
/// site is `gJo` (:52700-:52712): a `h0F5` dummy at the attacker's own point, `UnitAddAbility(A0QD)`
/// and a 5 s timed life. `A0QD` writes `Cac1` 0.2 at `aare` 825 on `atar`
/// `air,invulnerable,organic,self,ground,vulnerable,friend`, which is the carrier's own side's
/// damage-dealt fraction - the channel checkpoint 45's `BuffKind::Damage` already carries.
///
/// Under the checkpoint-45 caps the write keeps its refusal, and under the checkpoint-46 caps it is
/// an `AuraSource` with `damage` 0.2 that covers 825 around the dummy.
#[test]
fn an_acac_row_on_a_timed_dummy_is_a_damage_aura() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let row = type_id("A0QD");
    let spec = *layer.auras.get(&row).expect("A0QD is an admitted command aura");
    assert_eq!((spec.radius, spec.damage), (825.0, 0.2), "the row's own `aare` and `Cac1`");
    assert_eq!((spec.move_speed, spec.attack_speed, spec.armor), (0.0, 0.0, 0.0), "one channel per base");
    let mut ex = Exec { prog: &layer.prog };
    let mut old = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP45);
    let player = vm.player(4);
    let dummy = old
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
        .expect("carrier");
    match old.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy, Value::Int(row)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "UnitAddAbility A0QD on a dummy"),
        other => panic!("the command row under the checkpoint-45 caps: {other:?}"),
    }
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP46);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
        .expect("carrier");
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(row)]).expect("command row"),
        Value::Bool(true)
    );
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitApplyTimedLife", &[dummy, Value::Int(type_id("Bwhe")), Value::Real(5.0)]).expect("timed life"),
        Value::Null
    );
    host.collect_auras(&vm).expect("auras");
    let sources: Vec<AuraSource> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Aura { source, .. } => Some(*source),
            _ => None,
        })
        .collect();
    assert_eq!(sources.len(), 1, "{sources:?}");
    assert_eq!((sources[0].x, sources[0].y, sources[0].radius), (100.0, 50.0, 825.0));
    assert!((sources[0].damage - f64::from(0.2f32)).abs() < 1e-9, "the carrier's side deals 20% more inside it: {}", sources[0].damage);
    assert!(sources[0].covers(900.0, 50.0, 1.0) && !sources[0].covers(1000.0, 50.0, 1.0), "the row's radius");
    assert!(sources[0].active(4.9) && !sources[0].active(5.1), "the dummy's timed life");
}

/// FOUNDATION checkpoint 46: `holdposition` on a **script dummy** - the order `fPt` (:5224-:5239)
/// gives the `h0F5` dummy `XVt` (:33104-:33156) creates through
/// `fPt(PVt,cVt,GetUnitCurrentOrder(iVt))`. Checkpoint 26's rule for a world body holds unchanged (a
/// held unit stands and still attacks what is in range, and the port models no chase to cancel); the
/// order is recorded on the VM's dummy so a later `GetUnitCurrentOrder` answers it. Under the
/// checkpoint-45 caps the order keeps refusing.
#[test]
fn a_hold_position_on_a_dummy_is_recorded_and_changes_no_number() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP46);
    let player = vm.player(4);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(200.0), Value::Real(100.0), Value::Real(0.0)])
        .expect("dummy");
    let hold = Value::Str(Arc::from("holdposition"));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[dummy.clone(), hold.clone()]).expect("holdposition"),
        Value::Bool(true)
    );
    assert_eq!(
        host.native(&mut ex, &mut vm, "GetUnitCurrentOrder", &[dummy.clone()]).expect("the order read"),
        Value::Int(order_id("holdposition")),
        "the order the script wrote is what the engine would answer"
    );
    assert!(host.effects.is_empty(), "a dummy's hold changes no number: {:?}", host.effects);
    let mut old = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP45);
    let player = vm.player(4);
    let dummy = old
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("dummy");
    match old.native(&mut ex, &mut vm, "IssueImmediateOrder", &[dummy, hold]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "IssueImmediateOrder holdposition to a dummy"),
        other => panic!("holdposition under the checkpoint-45 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 46: `KillUnit` of a **lane row** (common.j :16810, "Kills the unit"). The
/// engine sets the unit's life to 0 and the death is its own - no killer, no bounty - and the port's
/// lane death route *is* that write, `Effect::Life` 0 (which the caller's death handling picks up).
/// An army body and the stage keep refusing: neither has a death route in the port.
#[test]
fn a_kill_unit_of_a_lane_row_is_the_lane_death_route() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP46);
    assert_eq!(host.native(&mut ex, &mut vm, "KillUnit", &[Value::Handle(lane)]).expect("kill"), Value::Null);
    assert_eq!(host.effects, vec![Effect::Life { target: Body::Lane(0), value: 0.0 }], "the row's death route");
    match host.native(&mut ex, &mut vm, "KillUnit", &[Value::Handle(army)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "KillUnit of an army body"),
        other => panic!("an army body's kill: {other:?}"),
    }
    let mut old = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP45);
    match old.native(&mut ex, &mut vm, "KillUnit", &[Value::Handle(lane)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "KillUnit of a world unit"),
        other => panic!("the lane row's kill under the checkpoint-45 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 46 report: the 400-dispatch sample under [`Caps::CP46`] next to
/// [`Caps::CP45`], with the rollbacks that remain and the JASS line each remaining handler stops at.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp46_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp46_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP46_FROM", 0), env_num("CP46_TO", usize::MAX));
    let n = env_num("CP46_N", 100) as u32;
    let short_only = std::env::var("CP46_SHORT_ONLY").is_ok();
    let whole = from == 0 && to == usize::MAX && !short_only;
    let mut clean_prev: Vec<&str> = Vec::new();
    let mut clean_now: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp_prev = sample_handler_with(layer, Caps::CP45, &h.unit, n).0;
        let (cp_now, rolled, errors) = sample_handler_with(layer, Caps::CP46, &h.unit, n);
        if cp_prev == 4 * n {
            clean_prev.push(h.unit.as_str());
        }
        if cp_now == 4 * n {
            clean_now.push(h.unit.as_str());
            if cp_prev != 4 * n {
                added.push(h.unit.as_str());
                println!("SPELLCP46ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp_prev, cp_now);
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP46, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP46, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP46\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp_prev, cp_now, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean_prev.iter().copied().filter(|u| !clean_now.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP46ALL clean_prev={} clean_now={} added={added:?} dropped={dropped:?} census={}",
            clean_prev.len(),
            clean_now.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP46SLICE from={from} to={to} short_only={short_only} clean_now={} added={added:?} census={census:?}", clean_now.len());
    }
}

#[test]
#[ignore]
fn temp_dump_unit_kits() {
    use crate::objects::parse_w3a;
    let map = MapData::global().expect("map");
    let types: Vec<String> = std::env::var("TYPES").unwrap_or_default().split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
    let path = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../waves/ordr-2331-rules/unpack/war3map.w3a"));
    let table = parse_w3a(&std::fs::read(path).expect("w3a")).expect("parse");
    for t in &types {
        println!("TYPE {} uabi={:?}", t, map.units.get(t).and_then(|f| f.get("uabi")).map(|v| format!("{v:?}")));
        if let Some(crate::objects::ObjectEntry { original, fields, .. }) = table.entries.iter().find(|e| &e.new_id == t) {
            println!("  ROW {} original={} {:?}", t, original, fields);
        }
    }
}

#[test]
#[ignore]
fn temp_dump_rows() {
    use crate::objects::parse_w3a;
    let rows: Vec<String> = std::env::var("ROWS").unwrap_or_default().split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
    let path = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../waves/ordr-2331-rules/unpack/war3map.w3a"));
    let table = parse_w3a(&std::fs::read(path).expect("w3a")).expect("parse");
    for r in &rows {
        match table.entries.iter().find(|e| &e.new_id == r) {
            Some(e) => println!("ROW {} original={} {:?}", r, e.original, e.fields),
            None => println!("ROW {} absent from w3a", r),
        }
    }
}

/// FOUNDATION checkpoint 46: a **slice** of `sampled_dispatch_is_clean_for_exactly_these_handlers`,
/// so the 272 x 400 run can be executed on a box that kills processes after a few minutes. It
/// measures exactly what the pin measures - `sample_handler(layer, unit, 100)` under [`LAYER_CAPS`],
/// i.e. 100 attacks on a lane row and 100 on the stage, each at initial and at full army mana - over
/// the handlers `[CP46_FROM, CP46_TO)` in the layer's own order, and asserts for each one that no
/// dispatch raised an error and that its clean/not-clean outcome is the one `SAMPLED_CLEAN` records.
///
/// ```text
/// CP46_FROM=0 CP46_TO=25 cargo test -p or-ordr-core --lib spell_cp46_pin_slice -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp46_pin_slice() {
    let layer = layer_for_tests();
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP46_FROM", 0), env_num("CP46_TO", usize::MAX));
    let mut index = 0usize;
    let mut measured = 0usize;
    let mut clean = Vec::new();
    for h in layer.handlers.values() {
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        measured += 1;
        let (ok, _, errors) = sample_handler(layer, &h.unit, 100);
        assert!(errors.is_empty(), "{} {:?}", h.unit, errors.first());
        let was = SAMPLED_CLEAN.contains(&h.unit.as_str());
        assert_eq!(ok == 400, was, "{} measured {ok} of 400, SAMPLED_CLEAN says clean={was}", h.unit);
        if ok == 400 {
            clean.push(h.unit.as_str());
        }
    }
    println!("SPELLCP46PIN from={from} to={to} measured={measured} clean={} order_ok={}", clean.len(), clean.windows(2).all(|w| SAMPLED_CLEAN.iter().position(|u| *u == w[0]) < SAMPLED_CLEAN.iter().position(|u| *u == w[1])));
}

/// FOUNDATION checkpoint 47 report: the 400-dispatch sample under [`Caps::CP47`] next to
/// [`Caps::CP46`], with the rollbacks that remain and the JASS line each remaining handler stops at.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp47_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp47_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP47_FROM", 0), env_num("CP47_TO", usize::MAX));
    let n = env_num("CP47_N", 100) as u32;
    let short_only = std::env::var("CP47_SHORT_ONLY").is_ok();
    let whole = from == 0 && to == usize::MAX && !short_only;
    let mut clean_prev: Vec<&str> = Vec::new();
    let mut clean_now: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp_prev = sample_handler_with(layer, Caps::CP46, &h.unit, n).0;
        let (cp_now, rolled, errors) = sample_handler_with(layer, Caps::CP47, &h.unit, n);
        if cp_prev == 4 * n {
            clean_prev.push(h.unit.as_str());
        }
        if cp_now == 4 * n {
            clean_now.push(h.unit.as_str());
            if cp_prev != 4 * n {
                added.push(h.unit.as_str());
                println!("SPELLCP47ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp_prev, cp_now);
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP47, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP47, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP47\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp_prev, cp_now, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean_prev.iter().copied().filter(|u| !clean_now.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP47ALL clean_prev={} clean_now={} added={added:?} dropped={dropped:?} census={}",
            clean_prev.len(),
            clean_now.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP47SLICE from={from} to={to} short_only={short_only} clean_now={} added={added:?} census={census:?}", clean_now.len());
    }
}

/// FOUNDATION checkpoint 49: a **slice** of `sampled_dispatch_is_clean_for_exactly_these_handlers`,
/// so the 272 x 400 run can be executed on a box that kills processes after a few minutes. It
/// measures exactly what the pin measures - `sample_handler(layer, unit, 100)` under [`LAYER_CAPS`],
/// i.e. 100 attacks on a lane row and 100 on the stage, each at initial and at full army mana - over
/// the handlers `[CP49_FROM, CP49_TO)` in the layer's own order, and asserts for each one that no
/// dispatch raised an error and that its clean/not-clean outcome is the one `SAMPLED_CLEAN` records.
///
/// ```text
/// CP49_FROM=0 CP49_TO=25 cargo test -p or-ordr-core --lib spell_cp49_pin_slice -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp49_pin_slice() {
    let layer = layer_for_tests();
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP49_FROM", 0), env_num("CP49_TO", usize::MAX));
    let mut index = 0usize;
    let mut measured = 0usize;
    let mut clean = Vec::new();
    for h in layer.handlers.values() {
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        measured += 1;
        let (ok, _, errors) = sample_handler(layer, &h.unit, 100);
        assert!(errors.is_empty(), "{} {:?}", h.unit, errors.first());
        let was = SAMPLED_CLEAN.contains(&h.unit.as_str());
        assert_eq!(ok == 400, was, "{} measured {ok} of 400, SAMPLED_CLEAN says clean={was}", h.unit);
        if ok == 400 {
            clean.push(h.unit.as_str());
        }
    }
    println!("SPELLCP49PIN from={from} to={to} measured={measured} clean={} order_ok={}", clean.len(), clean.windows(2).all(|w| SAMPLED_CLEAN.iter().position(|u| *u == w[0]) < SAMPLED_CLEAN.iter().position(|u| *u == w[1])));
}

/// FOUNDATION checkpoint 50: the 272 x 400 pin, run in slices so a single process does not have to
/// hold the whole sample. Each handler's measured outcome must agree with its [`SAMPLED_CLEAN`]
/// membership, no dispatch may raise an error, and the clean handlers must appear in the list's own
/// order. The full single-process run is
/// `sampled_dispatch_is_clean_for_exactly_these_handlers`; this is the same measurement in pieces.
///
/// ```text
/// CP50_FROM=0 CP50_TO=25 cargo test -p or-ordr-core --lib spell_cp50_pin_slice -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp50_pin_slice() {
    let layer = layer_for_tests();
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP50_FROM", 0), env_num("CP50_TO", usize::MAX));
    let mut index = 0usize;
    let mut measured = 0usize;
    let mut clean = Vec::new();
    for h in layer.handlers.values() {
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        measured += 1;
        let (ok, _, errors) = sample_handler(layer, &h.unit, 100);
        assert!(errors.is_empty(), "{} {:?}", h.unit, errors.first());
        let was = SAMPLED_CLEAN.contains(&h.unit.as_str());
        assert_eq!(ok == 400, was, "{} measured {ok} of 400, SAMPLED_CLEAN says clean={was}", h.unit);
        if ok == 400 {
            clean.push(h.unit.as_str());
        }
    }
    println!("SPELLCP50PIN from={from} to={to} measured={measured} clean={} order_ok={}", clean.len(), clean.windows(2).all(|w| SAMPLED_CLEAN.iter().position(|u| *u == w[0]) < SAMPLED_CLEAN.iter().position(|u| *u == w[1])));
}


/// FOUNDATION checkpoint 48 report: the 400-dispatch sample under [`Caps::CP48`] next to
/// [`Caps::CP47`], with the rollbacks that remain and the JASS line each remaining handler stops at.
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_cp48_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp48_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP48_FROM", 0), env_num("CP48_TO", usize::MAX));
    let n = env_num("CP48_N", 100) as u32;
    let short_only = std::env::var("CP48_SHORT_ONLY").is_ok();
    let whole = from == 0 && to == usize::MAX && !short_only;
    let mut clean_prev: Vec<&str> = Vec::new();
    let mut clean_now: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp_prev = sample_handler_with(layer, Caps::CP47, &h.unit, n).0;
        let (cp_now, rolled, errors) = sample_handler_with(layer, Caps::CP48, &h.unit, n);
        if cp_prev == 4 * n {
            clean_prev.push(h.unit.as_str());
        }
        if cp_now == 4 * n {
            clean_now.push(h.unit.as_str());
            if cp_prev != 4 * n {
                added.push(h.unit.as_str());
                println!("SPELLCP48ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp_prev, cp_now);
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP48, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP48, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP48\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp_prev, cp_now, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean_prev.iter().copied().filter(|u| !clean_now.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP48ALL clean_prev={} clean_now={} added={added:?} dropped={dropped:?} census={}",
            clean_prev.len(),
            clean_now.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP48SLICE from={from} to={to} short_only={short_only} clean_now={} added={added:?} census={census:?}", clean_now.len());
    }
}

/// FOUNDATION checkpoint 49 report: the 400-dispatch sample under [`Caps::CP49`] next to
/// [`Caps::CP48`]. `CP49_ONLY` limits the run to a comma-separated list of handler keys, so a
/// checkpoint's own walls can be re-measured without the whole 272-handler table.
///
/// ```text
/// CP49_SHORT_ONLY=1 CP49_N=100 cargo test -p or-ordr-core --lib spell_cp49_report -- --ignored --nocapture
/// CP49_ONLY=h02N,h05A CP49_N=100 cargo test -p or-ordr-core --lib spell_cp49_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp49_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP49_FROM", 0), env_num("CP49_TO", usize::MAX));
    let n = env_num("CP49_N", 100) as u32;
    let short_only = std::env::var("CP49_SHORT_ONLY").is_ok();
    let only: Option<Vec<String>> = std::env::var("CP49_ONLY").ok().map(|v| v.split(',').map(|s| s.trim().to_owned()).collect());
    let whole = from == 0 && to == usize::MAX && !short_only && only.is_none();
    let mut clean_prev: Vec<&str> = Vec::new();
    let mut clean_now: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if let Some(only) = &only {
            if !only.iter().any(|u| u == &h.unit) {
                continue;
            }
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp_prev = sample_handler_with(layer, Caps::CP48, &h.unit, n).0;
        let (cp_now, rolled, errors) = sample_handler_with(layer, Caps::CP49, &h.unit, n);
        if cp_prev == 4 * n {
            clean_prev.push(h.unit.as_str());
        }
        if cp_now == 4 * n {
            clean_now.push(h.unit.as_str());
            if cp_prev != 4 * n {
                added.push(h.unit.as_str());
                println!("SPELLCP49ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp_prev, cp_now);
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP49, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP49, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP49\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp_prev, cp_now, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean_prev.iter().copied().filter(|u| !clean_now.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP49ALL clean_prev={} clean_now={} added={added:?} dropped={dropped:?} census={}",
            clean_prev.len(),
            clean_now.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP49SLICE from={from} to={to} short_only={short_only} clean_now={} added={added:?} census={census:?}", clean_now.len());
    }
}

/// FOUNDATION checkpoint 50 report: the 400-dispatch sample under [`Caps::CP50`] next to
/// [`Caps::CP49`]. `CP50_ONLY` limits the run to a comma-separated list of handler keys, so a
/// checkpoint's own walls can be re-measured without the whole 272-handler table.
///
/// ```text
/// CP50_SHORT_ONLY=1 CP50_N=100 cargo test -p or-ordr-core --lib spell_cp50_report -- --ignored --nocapture
/// CP50_ONLY=h02N,h05A CP50_N=100 cargo test -p or-ordr-core --lib spell_cp50_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp50_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP50_FROM", 0), env_num("CP50_TO", usize::MAX));
    let n = env_num("CP50_N", 100) as u32;
    let short_only = std::env::var("CP50_SHORT_ONLY").is_ok();
    let only: Option<Vec<String>> = std::env::var("CP50_ONLY").ok().map(|v| v.split(',').map(|s| s.trim().to_owned()).collect());
    let whole = from == 0 && to == usize::MAX && !short_only && only.is_none();
    let mut clean_prev: Vec<&str> = Vec::new();
    let mut clean_now: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if let Some(only) = &only {
            if !only.iter().any(|u| u == &h.unit) {
                continue;
            }
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp_prev = sample_handler_with(layer, Caps::CP49, &h.unit, n).0;
        let (cp_now, rolled, errors) = sample_handler_with(layer, Caps::CP50, &h.unit, n);
        if cp_prev == 4 * n {
            clean_prev.push(h.unit.as_str());
        }
        if cp_now == 4 * n {
            clean_now.push(h.unit.as_str());
            if cp_prev != 4 * n {
                added.push(h.unit.as_str());
                println!("SPELLCP50ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp_prev, cp_now);
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP50, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP50, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP50\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp_prev, cp_now, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean_prev.iter().copied().filter(|u| !clean_now.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP50ALL clean_prev={} clean_now={} added={added:?} dropped={dropped:?} census={}",
            clean_prev.len(),
            clean_now.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP50SLICE from={from} to={to} short_only={short_only} clean_now={} added={added:?} census={census:?}", clean_now.len());
    }
}

/// FOUNDATION checkpoint 52: an `Aprg` row a script dummy carries answers `purge` with the dispel
/// loop and - on a **hostile** body only - the row's own slow: `A0MP` writes `Prg1` 6, `Prg3` 0,
/// `Prg4`/`Prg5` 0.5 and `adur`/`ahdu` 2.25, so the initial reduction is `1 - 1/6` and the buff's
/// window is 2.25 s (`engine-external:purge`).
#[test]
fn a_purge_casts_the_rows_own_slow_on_a_hostile_body() {
    use crate::spell::{BuffKind, CastKind};
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let handles = SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP52);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("e051")), Value::Real(2010.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e051 is a purge kit");
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from("purge")), Value::Handle(lane)]).expect("purge"),
        Value::Bool(true)
    );
    let buffs: Vec<crate::spell::Buff> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Buff { buff, .. } => Some(*buff),
            _ => None,
        })
        .collect();
    assert_eq!(buffs.len(), 1, "one buff, the purge slow: {:?}", host.effects);
    match buffs[0].kind {
        BuffKind::Purge { initial, pause } => {
            assert!((initial - (1.0 - 1.0 / 6.0)).abs() < 1e-5, "`Prg1` 6 is a remaining-speed divisor: {initial}");
            assert!((pause - 0.5).abs() < 1e-6, "`Prg4` 0.5 s: {pause}");
        }
        other => panic!("the purge's own kind: {other:?}"),
    }
    assert!((buffs[0].until - buffs[0].from - 2.25).abs() < 1e-6, "`adur` 2.25 s: {buffs:?}");
    // The dispel loop is recorded beside it (both polarities).
    assert!(
        host.effects.iter().any(|e| matches!(e, Effect::Unbuff { positive: true, negative: true, .. })),
        "the strip: {:?}",
        host.effects
    );
    assert_eq!(CastKind::Purge.order(), "purge");
    // Under the checkpoint-50 caps the same order keeps the checkpoint-32 refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP50);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e051")), Value::Real(2010.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e051 is placed");
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy, Value::Str(Arc::from("purge")), Value::Handle(lane)]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
        other => panic!("under the checkpoint-50 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 52: `IssuePointOrderLoc(u,"move",loc)` on a script dummy walks it at its
/// own speed (`Caps::dummy_march`), so a later `GetUnitX` reads the marching position - the map's
/// `e0J8` wave body (`:7957`) is given `SetUnitMoveSpeed(u,522)` and a 1 s timed life, i.e. 522
/// units of travel.
#[test]
fn a_move_order_walks_a_script_dummy_at_its_own_speed() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP52);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(1000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    assert_eq!(host.native(&mut ex, &mut vm, "SetUnitMoveSpeed", &[dummy.clone(), Value::Real(522.0)]).expect("speed"), Value::Null);
    let at = vm.alloc(HandleObj::Location(1000.0, 2000.0));
    let read = |vm: &mut VmState, host: &mut crate::spell::WorldHost, name: &str| -> f32 {
        let mut ex2 = Exec { prog: &layer.prog };
        host.native(&mut ex2, vm, name, &[dummy.clone()]).map(|v| v.real()).expect(name)
    };
    assert!((read(&mut vm, &mut host, "GetUnitX") - 1000.0).abs() < 1e-3, "the dummy starts where it was made");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[dummy.clone(), Value::Str(Arc::from("move")), Value::Handle(at)]).expect("the move order"),
        Value::Bool(true)
    );
    assert_eq!(vm.marches.len(), 1, "one walk recorded");
    // Half a second later the walk has covered 261 units of the 2,000.
    vm.advance_marches(0.5);
    assert!((read(&mut vm, &mut host, "GetUnitX") - 1000.0).abs() < 1e-3, "x does not move on a straight north walk");
    let y = read(&mut vm, &mut host, "GetUnitY");
    assert!((y - 261.0).abs() < 1e-3, "522 units/s for 0.5 s: {y}");
}

/// FOUNDATION checkpoint 52: the 272 x 400 pin, run in slices so a single process does not have to
/// hold the whole sample. Each handler's measured outcome must agree with its [`SAMPLED_CLEAN`]
/// membership, no dispatch may raise an error, and the clean handlers must appear in the list's own
/// order.
///
/// ```text
/// CP52_FROM=0 CP52_TO=20 cargo test -p or-ordr-core --lib spell_cp52_pin_slice -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp52_pin_slice() {
    let layer = layer_for_tests();
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP52_FROM", 0), env_num("CP52_TO", usize::MAX));
    let mut index = 0usize;
    let mut measured = 0usize;
    let mut clean = Vec::new();
    for h in layer.handlers.values() {
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        measured += 1;
        let (ok, _, errors) = sample_handler(layer, &h.unit, 100);
        assert!(errors.is_empty(), "{} {:?}", h.unit, errors.first());
        let was = SAMPLED_CLEAN.contains(&h.unit.as_str());
        assert_eq!(ok == 400, was, "{} measured {ok} of 400, SAMPLED_CLEAN says clean={was}", h.unit);
        if ok == 400 {
            clean.push(h.unit.as_str());
        }
    }
    println!("SPELLCP52PIN from={from} to={to} measured={measured} clean={} order_ok={}", clean.len(), clean.windows(2).all(|w| SAMPLED_CLEAN.iter().position(|u| *u == w[0]) < SAMPLED_CLEAN.iter().position(|u| *u == w[1])));
}

/// FOUNDATION checkpoint 54 report: the 400-dispatch sample under the layer's own caps
/// ([`LAYER_CAPS`], checkpoint 54), one line per handler, in the layer's own order.
///
/// The whole table does not fit one process on this machine, so the report is sliced with
/// `CP54_FROM`/`CP54_TO` (handler indices) and the lines are collected across the slices:
///
/// ```text
/// CP54_FROM=0 CP54_TO=40 CP54_N=100 cargo test -p or-ordr-core --lib spell_cp54_report -- --ignored --nocapture
/// ```
///
/// `CP54H <unit> <ok> <dispatches> <rollbacks>` per handler, where `ok` is the clean count out of
/// `4 * CP54_N` (two targets x the army's mana at its initial value and at its maximum).
#[test]
#[ignore]
fn spell_cp54_report() {
    let layer = layer_for_tests();
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
    };
    let n: u32 = env_num("CP54_N", 100) as u32;
    let (from, to) = (env_num("CP54_FROM", 0), env_num("CP54_TO", usize::MAX));
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if index < from || index >= to {
            index += 1;
            continue;
        }
        let at = index;
        index += 1;
        let (ok, rb, errors) = sample_handler(layer, &h.unit, n);
        println!(
            "CP54H {at} {} {ok}/{} rb={rb:?} errors={:?}",
            h.unit,
            n * 4,
            errors.first()
        );
    }
    println!("CP54SLICE from={from} to={to} n={n}");
}

/// FOUNDATION checkpoint 52: the layer's own handler order, printed as one line, so the pinned
/// [`SAMPLED_CLEAN`] list can be written in exactly the order the pin expects (the pin walks the
/// layer's order and requires the array's positions to increase).
///
/// ```text
/// cargo test -p or-ordr-core --lib spell_handler_order -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_handler_order() {
    let layer = layer_for_tests();
    let names: Vec<&str> = layer.handlers.values().map(|h| h.unit.as_str()).collect();
    println!("SPELLORDER {}", names.join(","));
}

/// FOUNDATION checkpoint 52 report: the 400-dispatch sample under [`Caps::CP52`] next to
/// [`Caps::CP50`]. `CP52_ONLY` limits the run to a comma-separated list of handler keys.
///
/// ```text
/// CP52_SHORT_ONLY=1 CP52_N=100 cargo test -p or-ordr-core --lib spell_cp52_report -- --ignored --nocapture
/// CP52_ONLY=h040,H090 CP52_N=100 cargo test -p or-ordr-core --lib spell_cp52_report -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn spell_cp52_report() {
    let layer = layer_for_tests();
    let max_level = layer.body_ability_levels.clone();
    let mut seed = 0x2545_f491u64;
    let mut rng = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let env_num = |name: &str, default: usize| {
        std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
    };
    let (from, to) = (env_num("CP52_FROM", 0), env_num("CP52_TO", usize::MAX));
    let n = env_num("CP52_N", 100) as u32;
    let short_only = std::env::var("CP52_SHORT_ONLY").is_ok();
    let only: Option<Vec<String>> = std::env::var("CP52_ONLY").ok().map(|v| v.split(',').map(|s| s.trim().to_owned()).collect());
    let whole = from == 0 && to == usize::MAX && !short_only && only.is_none();
    let mut clean_prev: Vec<&str> = Vec::new();
    let mut clean_now: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut census: BTreeMap<String, u32> = BTreeMap::new();
    let mut index = 0usize;
    for h in layer.handlers.values() {
        if short_only && SAMPLED_CLEAN.contains(&h.unit.as_str()) {
            continue;
        }
        if let Some(only) = &only {
            if !only.iter().any(|u| u == &h.unit) {
                continue;
            }
        }
        if index < from || index >= to {
            index += 1;
            continue;
        }
        index += 1;
        let cp_prev = sample_handler_with(layer, Caps::CP50, &h.unit, n).0;
        let (cp_now, rolled, errors) = sample_handler_with(layer, Caps::CP52, &h.unit, n);
        if cp_prev == 4 * n {
            clean_prev.push(h.unit.as_str());
        }
        if cp_now == 4 * n {
            clean_now.push(h.unit.as_str());
            if cp_prev != 4 * n {
                added.push(h.unit.as_str());
                println!("SPELLCP52ADDED\t{}\t{}\t{}\t{} -> {}", h.unit, h.name, h.line, cp_prev, cp_now);
            }
            continue;
        }
        for key in rolled.keys() {
            *census.entry(key.clone()).or_insert(0) += 1;
        }
        let units = sample_world(layer, &h.unit, false);
        let mut vm = (*layer.init).clone();
        let mut oi = 1;
        let d = layer.on_attack_with(Caps::CP52, &mut vm, &units, Body::Lane(0), &max_level, &mut oi, 0.0, &mut rng);
        let (mut where_, mut line) = ("attack", vm.line);
        if d.unsupported.is_none() && d.error.is_none() {
            let mut tt = 0.0;
            while tt < SAMPLE_WINDOW && SpellLayer::pending(&vm) {
                tt += 0.1;
                let td = layer.run_timers_with(Caps::CP52, &mut vm, &units, tt, &max_level, &mut oi, &mut rng);
                if td.rolled_back.first().is_some() {
                    where_ = "timer";
                    line = vm.line;
                    break;
                }
            }
        }
        let rolled: Vec<String> = rolled.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("SPELLCP52\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}", h.unit, h.name, h.line, cp_prev, cp_now, where_, line, errors.first(), rolled.join(";"));
    }
    if whole {
        let dropped: Vec<&str> = clean_prev.iter().copied().filter(|u| !clean_now.contains(u)).collect();
        let census: Vec<String> = census.iter().map(|(k, v)| format!("{k}:{v}")).collect();
        println!(
            "SPELLCP52ALL clean_prev={} clean_now={} added={added:?} dropped={dropped:?} census={}",
            clean_prev.len(),
            clean_now.len(),
            census.join(" | ")
        );
    } else {
        println!("SPELLCP52SLICE from={from} to={to} short_only={short_only} clean_now={} added={added:?} census={census:?}", clean_now.len());
    }
}

/// FOUNDATION checkpoint 48: `BlzGetUnitArmor` (common.j :27000) answers the lane model's own total
/// armour - the number every damage site reduces with ([`EpisodeState::lane_armor`]) - and refuses an
/// **army** body, whose defence the port prices nowhere. Under the checkpoint-47 caps the native is
/// not answered at all (the same bare name every earlier measurement records).
#[test]
fn the_armour_getter_answers_the_lane_models_number_and_refuses_an_army_body() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let expected = units.iter().find(|u| u.body == Body::Lane(0)).and_then(|u| u.armor).expect("the row is priced");
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP48);
    assert_eq!(
        host.native(&mut ex, &mut vm, "BlzGetUnitArmor", &[Value::Handle(lane)]).expect("the row's armour"),
        Value::Real(expected as f32)
    );
    match host.native(&mut ex, &mut vm, "BlzGetUnitArmor", &[Value::Handle(army)]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("does not price"), "{why}"),
        other => panic!("an army body's armour: {other:?}"),
    }
    // A script unit is the other read the port cannot state: its armour would be its type's `udef`
    // through a base-SLK fallback the port's rows do not carry.
    let player = vm.player(4);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    match host.native(&mut ex, &mut vm, "BlzGetUnitArmor", &[dummy]) {
        Err(VmError::Unsupported(why)) => assert_eq!(why, "BlzGetUnitArmor of a script unit"),
        other => panic!("a script unit's armour: {other:?}"),
    }
    // Under the checkpoint-47 caps the native keeps its bare-name refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP47);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    match host.native(&mut ex, &mut vm, "BlzGetUnitArmor", &[Value::Handle(lane)]) {
        Err(VmError::Unsupported(why)) => assert_eq!(why, "BlzGetUnitArmor"),
        other => panic!("under the checkpoint-47 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 48: an `Asds` row on a script dummy and the `selfdestruct` order it
/// answers. The payload is the blast around the **caster** (`Dda2` 10000 inside `Dda1` 500 on the
/// map's `A03A`), so the enemy bodies standing at the dummy's own point take it and nothing else
/// does; the damage is `ATTACK_TYPE_NORMAL` (spells) with `DAMAGE_TYPE_DEMOLITION`, and the caster
/// kills itself (`CAbilityKaboom.doEffect`).
#[test]
fn a_self_destruct_row_lands_its_full_damage_on_the_bodies_around_the_caster() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let player = vm.player(4);
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    // The map's `AWF` :5976-:5979 creates the `h06O` carrier and orders it at the body it attacks.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP48);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h06O")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h06O is placed");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from("selfdestruct")), Value::Handle(lane)]).expect("the order"),
        Value::Bool(true)
    );
    let hits: Vec<(Body, f32, i32, i32)> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            crate::spell::Effect::Damage { target, amount, attack, damage } => Some((*target, *amount, *attack, *damage)),
            _ => None,
        })
        .collect();
    // The two lane rows stand at (2100,0) and (2150,50): both inside 500, the army body (allied) and
    // the stage (far away) not.
    assert_eq!(hits.len(), 2, "{hits:?}");
    for (target, amount, attack, damage) in &hits {
        assert!(matches!(target, Body::Lane(_)), "{hits:?}");
        assert_eq!(*amount, 10000.0);
        assert_eq!(*attack, crate::spell::ATTACK_TYPE_SPELLS);
        assert_eq!(*damage, crate::spell::DAMAGE_TYPE_DEMOLITION);
    }
    assert!(vm.unit(&dummy).expect("the caster").dead, "the caster kills itself");
    // A carrier standing away from every body lands nothing at all.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP48);
    let far = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h06O")), Value::Real(-4000.0), Value::Real(-4000.0), Value::Real(0.0)])
        .expect("h06O is placed");
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrder", &[far, Value::Str(Arc::from("selfdestruct")), Value::Handle(lane)]).expect("the order"),
        Value::Bool(true)
    );
    assert!(host.effects.iter().all(|e| !matches!(e, crate::spell::Effect::Damage { .. })), "no body in range, no hit");
    // Under the checkpoint-47 caps the cast keeps the census's refusal string.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP47);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h06O")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h06O is placed");
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy, Value::Str(Arc::from("selfdestruct")), Value::Handle(lane)]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
        other => panic!("under the checkpoint-47 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 47: an `AUsl` row a script dummy carries answers the `sleep` order with a
/// stun of the row's own `Usl1` seconds. The map's `A0CA` writes `Usl1` 2.75 (and `adur`/`ahdu` the
/// same number), so the buff that lands lasts 2.75 s on a non-hero body; the wake rule - the buff
/// ends on the first damage the body takes - is the episode's (`EpisodeState::note_hit`), because it
/// is the engine's `CUnitDefaultSleepListener` (`engine-external:sleep`).
#[test]
fn a_sleep_row_casts_a_stun_whose_duration_is_its_own_usl1() {
    use crate::spell::{BuffKind, CastKind};
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let handles = SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP47);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A0CA"))]).expect("the sleep row"),
        Value::Bool(true)
    );
    // The map's `A6F` :5299 and `n7o` :61384 both order it at the body the attack event presents.
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from("sleep")), Value::Handle(army)]).expect("sleep"),
        Value::Bool(true)
    );
    let buffs: Vec<crate::spell::Buff> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Buff { buff, .. } => Some(*buff),
            _ => None,
        })
        .collect();
    assert_eq!(buffs.len(), 1, "one buff, the sleep: {:?}", host.effects);
    assert!(matches!(buffs[0].kind, BuffKind::Sleep), "the sleep is its own kind: {:?}", buffs[0].kind);
    assert!((buffs[0].until - buffs[0].from - 2.75).abs() < 1e-6, "`Usl1` 2.75 s: {buffs:?}");
    assert_eq!(CastKind::Sleep.order(), "sleep");
    assert_eq!(CastKind::Sleep.ability_damage_type(), 0, "a sleep deals no damage");
    // Under the checkpoint-46 caps the same row keeps the checkpoint-32 refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP46);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    match host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy, Value::Int(type_id("A0CA"))]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "UnitAddAbility A0CA on a dummy"),
        other => panic!("the checkpoint-46 refusal: {other:?}"),
    }
}

/// FOUNDATION checkpoint 47: an `AHbh` row written onto an armed script dummy rides on that dummy's
/// own swing. The map's `QWF` (:25135) gives the `h06N` dummy `A0CX` (`Hbh1` 50 %, `Hbh3` 0,
/// `adur` 0.5) and orders it at the body it was built for, so the order's channel carries the proc's
/// four numbers (`engine-external:bash`).
#[test]
fn a_bash_row_on_an_armed_dummy_rides_on_its_swing() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let handles = SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP47);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h06N")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h06N is an armed type");
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A0CX"))]).expect("the bash row"),
        Value::Bool(true)
    );
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from("attack")), Value::Handle(lane)]).expect("the attack order"),
        Value::Bool(true)
    );
    let bash = host
        .effects
        .iter()
        .find_map(|e| match e {
            Effect::ScriptAttack { bashes, .. } => Some(bashes.clone()),
            _ => None,
        })
        .expect("an attack channel")
        .into_iter()
        .next()
        .expect("the proc it carries");
    assert_eq!((bash.chance, bash.bonus, bash.multiplier, bash.duration), (50.0, 0.0, 0.0, 0.5));
    assert!(bash.pure_stun(), "`A0CX` is a stun with no damage term");
    // A row that carries damage is not admitted as a write: no map row of that shape is written by
    // a handler, and the bonus number's own damage type would be the carrier's attack.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP47);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h06N")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h06N");
    match host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy, Value::Int(type_id("A07E"))]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "UnitAddAbility A07E on a dummy"),
        other => panic!("the damaging bash row: {other:?}"),
    }
}

/// FOUNDATION checkpoint 47: an `AHbn` row answers `banish` with the engine's **ethereal** state -
/// `Hbn1` 0.2 off the movement speed for `adur` (3600 s on the map's `A0SG`) - and the state's
/// damage table is read where the port prices a hit on the body (`engine-external:banish`).
#[test]
fn a_banish_row_lands_the_ethereal_state_and_its_damage_table() {
    use crate::spell::{BuffKind, CastKind};
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let handles = SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP47);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A0SG"))]).expect("the banish row"),
        Value::Bool(true)
    );
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy.clone(), Value::Str(Arc::from("banish")), Value::Handle(army)]).expect("banish"),
        Value::Bool(true)
    );
    let buff = host
        .effects
        .iter()
        .find_map(|e| match e {
            Effect::Buff { buff, .. } => Some(*buff),
            _ => None,
        })
        .expect("the ethereal buff");
    assert!(matches!(buff.kind, BuffKind::Ethereal { move_speed } if (move_speed - 0.2).abs() < 1e-6), "{:?}", buff.kind);
    assert!((buff.until - buff.from - 3600.0).abs() < 1e-3, "`adur` 3600 s: {buff:?}");
    assert_eq!(CastKind::Banish.order(), "banish");
}

/// FOUNDATION checkpoint 47: an `Apxf` row written onto a script dummy with a timed life becomes a
/// self-fired channel (`WorldHost::collect_phoenix_fires`) - the shape `XMt` (:33030-:33040) builds:
/// a `h0F5` dummy at the attacker's point, `A08O`, then a 1.2 s timed life. The row's own numbers
/// (`pxf1` 250, `aare` 800, `acdn` 0.2) are what the channel carries; without a timed life, or with
/// a `pxf2` the implementation does not use, the write and the collection keep refusing.
#[test]
fn a_phoenix_fire_row_on_a_dummy_becomes_a_self_fired_channel() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP47);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A08O"))]).expect("the phoenix row"),
        Value::Bool(true)
    );
    // A carrier with no timed life is refused rather than given an unbounded fire: nothing in the
    // engine ends it and the episode's horizon would be the port's choice, not the map's.
    match host.collect_phoenix_fires(&vm) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "phoenix fire A08O on a dummy with no timed life"),
        other => panic!("the unbounded carrier: {other:?}"),
    }
    assert!(host.effects.iter().all(|e| !matches!(e, Effect::PhoenixFire { .. })), "no life, no channel");
    // The engine's `UnitApplyTimedLife` is what bounds the fire.
    assert_eq!(
        host.native(&mut ex, &mut vm, "UnitApplyTimedLife", &[dummy.clone(), Value::Int(type_id("BTLF")), Value::Real(1.2)]).expect("timed life"),
        Value::Null
    );
    host.collect_phoenix_fires(&vm).expect("the channel");
    let channel = host
        .effects
        .iter()
        .find_map(|e| match e {
            Effect::PhoenixFire { amount, radius, interval, from, until, .. } => Some((*amount, *radius, *interval, *from, *until)),
            _ => None,
        })
        .expect("one self-fired channel");
    assert!((channel.0 - 250.0).abs() < 1e-6 && (channel.1 - 800.0).abs() < 1e-6 && (channel.2 - 0.2).abs() < 1e-6, "{channel:?}");
    assert!((channel.4 - channel.3 - 1.2).abs() < 1e-6, "bounded by the timed life");
    // Under the checkpoint-46 caps the write keeps the checkpoint-32 refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP46);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("h0F5 is placed");
    match host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy, Value::Int(type_id("A08O"))]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "UnitAddAbility A08O on a dummy"),
        other => panic!("the checkpoint-46 refusal: {other:?}"),
    }
}



/// FOUNDATION checkpoint 49: a `SetUnitAbilityLevel` of a row the body does **not** carry is the
/// engine's own no-op. common.j :17788 says the level natives "cannot be used to add/learn or
/// remove/unlearn an ability", so a write to an absent row changes nothing and answers 0 - the same
/// number `GetUnitAbilityLevel` already gives. The map's one site is
/// `SetUnitAbilityLevelSwapped($41497372 = AIsr, u, level+3)` (:33913), and no body of this map
/// carries `AIsr`: the map's only `war3map.w3a` entry with that id is the base of its copy `A04R`
/// (`alev` 26), and `war3map.w3u` holds no `AIsr` at all (105 `A04R`). Under the checkpoint-48 caps
/// the write is the bare refusal.
#[test]
fn a_level_write_to_a_row_the_body_does_not_carry_is_the_engines_no_op() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let mut ex = Exec { prog: &layer.prog };
    let aisr = Value::Int(type_id("AIsr"));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP49);
    assert_eq!(
        host.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(army), aisr.clone(), Value::Int(4)])
            .expect("the write is the no-op"),
        Value::Int(0)
    );
    assert!(host.effects.is_empty(), "a no-op changes no number: {:?}", host.effects);
    assert_eq!(
        host.native(&mut ex, &mut vm, "GetUnitAbilityLevel", &[Value::Handle(army), aisr.clone()]).expect("the read"),
        Value::Int(0),
        "the read answers the level the write left - 0, the same number the no-op returned"
    );
    let mut old = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP48);
    match old.native(&mut ex, &mut vm, "SetUnitAbilityLevel", &[Value::Handle(army), aisr, Value::Int(4)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "SetUnitAbilityLevel AIsr on a world unit"),
        other => panic!("the write under the checkpoint-48 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 49: a `dreadlordinferno` point order beyond the row's `aran` is not a
/// refused order in the engine - the caster walks into range and casts on arrival (Warsmash
/// `CAbstractRangedBehavior.isWithinRange` over `canReach(target, ability.getCastRange())`, with
/// `CBehaviorMoveIntoRangeFor` moving the unit). The port charges the walk as a straight line at the
/// caster's own `umvs` and lands the row's stun at the arrival time; a caster whose speed resolves
/// to 0 never arrives and the cast never happens.
#[test]
fn an_inferno_ordered_past_its_range_walks_in_and_lands_at_the_arrival() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let Some((id, spec)) = layer
        .casts
        .iter()
        .find(|(_, s)| s.kind == CastKind::Inferno && {
            let lv = &s.levels[0];
            lv.cost == 0.0 && lv.impact_delay == 0.0 && lv.data_a == 0.0 && lv.area > 0.0 && lv.dur > 0.0 && lv.range > 0.0
        })
        .map(|(id, s)| (*id, s.clone()))
    else {
        panic!("the map ships no admissible inferno row");
    };
    let _ = id;
    let (ty, speed) = layer
        .speeds
        .iter()
        .find(|(_, s)| **s > 10.0)
        .map(|(k, v)| (*k, f64::from(*v)))
        .expect("a type with a walk speed");
    let walk = 2.0;
    let point = (2100.0f32, 0.0f32);
    let lv = &spec.levels[0];
    let start = point.0 - (lv.range + (speed * walk) as f32);
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let dummy = vm.new_unit(VmUnit { type_id: ty, owner: 4, x: start, y: 0.0, timed_life: Some(60.0), ..Default::default() });
    let _ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP49);
    assert_eq!(
        host.inferno(&mut vm, &dummy, "dreadlordinferno", &spec, 1, &[dummy.clone(), Value::Null, Value::Real(point.0), Value::Real(point.1)])
            .expect("the order walks in"),
        Value::Bool(true)
    );
    let buffs: Vec<(Body, crate::spell::Buff)> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Buff { target, buff, .. } => Some((*target, *buff)),
            _ => None,
        })
        .collect();
    assert!(!buffs.is_empty(), "the blast lands on the bodies inside aare: {:?}", host.effects);
    for (target, buff) in &buffs {
        assert!(buff.from >= walk - 1e-9, "{target:?} lands at the arrival, not at the order: {buff:?}");
        assert!((buff.until - buff.from - f64::from(lv.dur)).abs() < 1e-6);
    }
    // A caster that cannot move never arrives: the order is accepted and nothing lands.
    let far = point.0 - lv.range - 50_000.0;
    let still = vm.new_unit(VmUnit { type_id: type_id("h04V"), owner: 4, x: far, y: 0.0, timed_life: Some(60.0), ..Default::default() });
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP49);
    assert_eq!(
        host.inferno(&mut vm, &still, "dreadlordinferno", &spec, 1, &[still.clone(), Value::Null, Value::Real(point.0), Value::Real(point.1)])
            .expect("a 0-speed caster keeps the order"),
        Value::Bool(true)
    );
    assert!(host.effects.is_empty(), "a body that cannot walk never casts: {:?}", host.effects);
    // And under the checkpoint-48 caps the same out-of-range order is the bare refusal.
    let mut old = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP48);
    match old.inferno(&mut vm, &dummy, "dreadlordinferno", &spec, 1, &[dummy.clone(), Value::Null, Value::Real(point.0), Value::Real(point.1)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "dreadlordinferno out of range"),
        other => panic!("the out-of-range cast under the checkpoint-48 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 49: `KillUnit` of an **army body** is a death, the shape the lane row got
/// at checkpoint 46. The map's own handlers kill the attacker that fired them (`rTt` :68517 - the
/// sacrifice mechanic - and `nUF` :61738 through `Ag`), and common.j :16810 has one meaning for
/// every unit. The port's army carries no life of its own, so the kill is `Effect::Life` 0, which
/// the episode turns into the unit leaving the army (`EpisodeState::reap_army_dead`). The stage body
/// keeps refusing: killing it is the story's own path.
#[test]
fn a_kill_unit_of_an_army_body_is_the_units_death() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let army = handles[&body_key(Body::Army(1))].handle().expect("army handle");
    let stage = handles[&body_key(Body::Stage)].handle().expect("stage handle");
    let mut ex = Exec { prog: &layer.prog };
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP49);
    assert_eq!(host.native(&mut ex, &mut vm, "KillUnit", &[Value::Handle(army)]).expect("kill"), Value::Null);
    assert_eq!(
        host.effects,
        vec![Effect::Life { target: Body::Army(1), value: 0.0 }],
        "the army body's death route"
    );
    match host.native(&mut ex, &mut vm, "KillUnit", &[Value::Handle(stage)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "KillUnit of the stage body"),
        other => panic!("the stage's kill: {other:?}"),
    }
    let mut old = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP48);
    match old.native(&mut ex, &mut vm, "KillUnit", &[Value::Handle(army)]) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "KillUnit of an army body"),
        other => panic!("the army body's kill under the checkpoint-48 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 49: an armed script dummy the handler never orders is no longer a rollback.
/// Warsmash's `CUnit.autoAcquireAttackTargets` over `AutoAttackTargetFinderEnum` walks the world's
/// unit list and attacks the **first** body that is not allied, not dead, not invulnerable, not
/// sleeping and inside `uacq` - it never compares distances. The port takes the same
/// first-in-presentation-order candidate and charges the tests it can state; checkpoint 56 closed the
/// last of them, the weapon's `targs1` list.
#[test]
fn an_unordered_armed_dummy_acquires_the_first_candidate_inside_its_acquire_range() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let handles = SpellLayer::present(&mut vm, &units);
    let player = vm.player(4);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP49);
    let mut ex = Exec { prog: &layer.prog };
    let _ = &handles;
    // `h05D` is one of the nine armed `hrif` children the port prices; it is created at the lane
    // rows' own point and never ordered.
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h05D")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("an armed dummy is placed");
    let _ = dummy;
    let state = vm.clone();
    host.check_armed(&state).expect("the acquisition is not a rollback");
    let channels: Vec<(Body, u64)> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::ScriptAttack { target, type_id, .. } => Some((*target, u64::from(*type_id as u32))),
            _ => None,
        })
        .collect();
    assert_eq!(channels.len(), 1, "one dummy, one target: {:?}", host.effects);
    // The sample world is [army(1), lane 0, lane 1, stage]. The army body comes first in the
    // presentation, but it carries `Avul` (`spell_classes` marks it invulnerable) and Warsmash's
    // enum skips an invulnerable unit, so the first candidate is the lane row standing on the
    // dummy's own point - the map's whole player army is `Avul`, which is why the engine's
    // acquisition never picks one.
    assert_eq!(channels[0].0, Body::Lane(0), "the first admissible body the presentation hands over");
    // Under the checkpoint-48 caps the same dispatch is the fail-closed rollback it was.
    let mut old = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP48);
    old.native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h05D")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("an armed dummy is placed");
    match old.check_armed(&vm) {
        Err(VmError::Unsupported(name)) => assert_eq!(name, "armed dummy h05D never ordered to attack"),
        other => panic!("the unordered dummy under the checkpoint-48 caps: {other:?}"),
    }
}

/// Checkpoint 56: the engine's own acquisition asks the **weapon** what it may hit
/// (`unit.canBeTargetedBy(..., attack.getTargetsAllowed())`, Warsmash
/// `AutoAttackTargetFinderEnum`), and the list is the base row's `targs1`
/// ([`crate::unit::BASE_WEAPON_TARGETS`]). The port did not apply it, so a body the weapon's own
/// list excludes could be taken.
///
/// The sample's two lane rows are re-classified as the one category no `hrif`-child weapon names
/// (`wall`: `hrif`, `hfoo`, `ogru`, `nfgo` and `otbk` all leave it out and only `Hvwd` carries it) and
/// as plain `ground`. The first body in presentation order is therefore inadmissible and the dummy
/// takes the second; without the list it would take the first, which is the reading the checkpint-49
/// test still pins for a ground row.
#[test]
fn an_armed_dummy_acquires_only_the_bodies_its_weapon_lists() {
    let layer = layer_for_tests();
    let map = MapData::global().expect("map");
    let h05d = map.armed.get(&type_id("h05D")).cloned().expect("an armed hrif child");
    assert!(h05d.targets.iter().any(|word| word == "ground"), "hrif names ground");
    assert!(h05d.targets.iter().any(|word| word == "air"), "hrif names air");
    assert!(!h05d.targets.iter().any(|word| word == "wall"), "hrif does not name wall");

    let mut units = sample_world(layer, "h013", false);
    for body in units.iter_mut() {
        match body.body {
            Body::Lane(0) => body.classes = BTreeSet::from(["targ:wall".to_owned()]).into(),
            Body::Lane(1) => body.classes = BTreeSet::from(["targ:ground".to_owned()]).into(),
            _ => {}
        }
    }
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(4);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP55);
    let mut ex = Exec { prog: &layer.prog };
    host.native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h05D")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("an armed dummy is placed");
    let state = vm.clone();
    host.check_armed(&state).expect("the acquisition is not a rollback");
    let targets: Vec<Body> = host
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::ScriptAttack { target, .. } => Some(*target),
            _ => None,
        })
        .collect();
    assert_eq!(targets, [Body::Lane(1)], "the wall body is not a target this weapon names: {:?}", host.effects);
}

/// FOUNDATION checkpoint 50: the two **visibility** bases a script dummy's kit carries - `Agho`
/// ("Ghost") and `Apiv` ("Permanent Invisibility") - are admitted as markers whose only modelled
/// field is `Gho1` (`ABILITY_BLF_AUTO_ACQUIRE_ATTACK_TARGETS`, vendor/common.j :10340;
/// `AbilityMetaData.slk` `data` 1, `type` bool, `useSpecific` exactly `Agho,Apiv`).
///
/// `h04O` is the map's shape: an armed `hrif` child (38,000 damage at 0.33 s and 1,100 range) whose
/// `A0DA` is an `Apiv` row writing `Gho1` 0, so the engine never gives it a target of its own -
/// `h067`/`h0AF` (`vUF` :73878) build it and never order it, and with this reading its 38,000 damage
/// is exactly zero on that path instead of a rollback. `h05J`'s bare `Agho` (the stock row, which
/// the map does not override) leaves acquisition on, so its swings are the ones its `attack` order
/// starts.
#[test]
fn the_visibility_rows_read_their_auto_acquire_boolean() {
    let layer = layer_for_tests();
    let map = MapData::global().expect("map");
    let armed = |raw: &str| map.armed.get(&type_id(raw)).cloned().unwrap_or_else(|| panic!("{raw} is an armed dummy"));
    assert!(!armed("h04O").auto_acquire, "`A0DA` writes `Gho1` 0");
    assert_eq!(armed("h04O").dmg, 38_000, "the weapon is still the type's own");
    assert!(armed("h05J").auto_acquire, "a bare `Agho` leaves the base row's `Gho1` 1");
    assert!(armed("h088").auto_acquire, "a type with no visibility row is unchanged");

    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let player = vm.player(4);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP50);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h04O")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
        .expect("the h04O trap is placed");
    let _ = dummy;
    host.check_armed(&vm).expect("an armed dummy whose rows say `Gho1` 0 never acquires");
    assert!(
        !host.effects.iter().any(|e| matches!(e, Effect::ScriptAttack { .. })),
        "no swing channel: {:?}",
        host.effects
    );
}

/// FOUNDATION checkpoint 50: an `AHbh` row's four numbers are resolved **base-then-row** - a
/// `war3map.w3a` entry stores only its modifications - so `A07E` (`Hbh3` 172,500 and no `Hbh1`)
/// procs on the base row's 20 % and `A13P` (`Hbh1` 50, `adur` 0.5) carries the base row's 25 bonus
/// damage. Read from CASC `AbilityData.slk`'s `AHbh` row (`DataA1` 20, `DataB1` 0, `DataC1` 25,
/// `Dur1` 2, `HeroDur1` 1), the sheet `engine-external:ability-data-rows` registers.
#[test]
fn a_bash_rows_numbers_come_from_its_base_row_first() {
    let map = MapData::global().expect("map");
    let bash = |raw: &str| map.bashes.get(&type_id(raw)).copied().unwrap_or_else(|| panic!("{raw} is an `AHbh` row"));
    let a07e = bash("A07E");
    assert_eq!((a07e.chance, a07e.bonus, a07e.duration), (20.0, 172_500.0, 0.0), "the row writes `Hbh3` and `adur` 0 only");
    let a0cx = bash("A0CX");
    assert_eq!((a0cx.chance, a0cx.bonus, a0cx.duration), (50.0, 0.0, 0.5), "the row writes `Hbh1`, `Hbh3` 0 and `adur`");
    let a13p = bash("A13P");
    assert_eq!((a13p.chance, a13p.bonus, a13p.duration), (20.0, 30_000.0, 1.5), "no `Hbh1`: the base row's 20 %");
    let a0j4 = bash("A0J4");
    assert_eq!((a0j4.chance, a0j4.bonus, a0j4.multiplier, a0j4.duration), (10.0, 102_500.0, 0.0, 0.6));
    let a0nm = bash("A0NM");
    assert_eq!((a0nm.chance, a0nm.multiplier, a0nm.bonus, a0nm.duration), (20.0, 1.5, 0.0, 0.0), "a multiplier-only proc");

    // The write gate: `A0CX`'s pure-stun shape is admitted under both checkpoints, a
    // damage-carrying row only under checkpoint 50's `Caps::bash_damage`.
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let player = vm.player(4);
    for (caps, ok) in [(Caps::CP47, false), (Caps::CP50, true)] {
        let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, caps);
        let dummy = host
            .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
            .expect("h0F5 is placed");
        let answer = host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy, Value::Int(type_id("A0J4"))]);
        assert_eq!(answer.is_ok(), ok, "{caps:?}: {answer:?}");
    }
}

/// FOUNDATION checkpoint 50: an `Apxf` row in a **kit** is a payload the port prices (the self-fired
/// volley), and a carrier the script gives no timed life fires to the episode's horizon - the
/// reading checkpoint 44's `dummy_attack` and checkpoint 39's aura carrier already take. `e01C` is
/// the map's shape: `RGo` :25932 creates it, plays its death animation and never walks, kills or
/// expires it.
#[test]
fn a_phoenix_fire_carrier_with_no_timed_life_fires_to_the_horizon() {
    let layer = layer_for_tests();
    let map = MapData::global().expect("map");
    assert_eq!(map.spell_dummy_kits().get(&type_id("e01C")), Some(&vec![type_id("A0FE")]), "the volley is the kit's whole payload");
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = BTreeMap::new();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    SpellLayer::present(&mut vm, &units);
    let mut ex = Exec { prog: &layer.prog };
    let player = vm.player(4);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP50);
    host.native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("e01C")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
        .expect("the carrier is placed");
    host.collect_phoenix_fires(&vm).expect("a carrier with no timed life fires to the horizon");
    let fire = host
        .effects
        .iter()
        .find_map(|e| match e {
            Effect::PhoenixFire { until, amount, interval, radius, .. } => Some((*until, *amount, *interval, *radius)),
            _ => None,
        })
        .expect("one volley channel");
    assert!(fire.0.is_infinite(), "no timed life means the episode's horizon");
    assert_eq!((fire.1, fire.3), (1250.0, 1000.0), "`pxf1`, `aare`");
    assert!((fire.2 - 0.09).abs() < 1e-6, "`acdn` 0.09");
    // The checkpoint-49 caps keep the refusal they measured.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP49);
    host.native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e01C")), Value::Real(100.0), Value::Real(50.0), Value::Real(0.0)])
        .expect("the creation is admitted from checkpoint 50's kit table");
    match host.collect_phoenix_fires(&vm) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("no timed life"), "{why}"),
        other => panic!("the checkpoint-49 refusal: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// FOUNDATION checkpoint 55: the last thirteen walls' payloads
// (`docs/engine-external-evidence.md` `engine-external:stampede`, `:cluster-rockets`,
// `:silence-flags`, `:blizzard-waves`, `:battle-roar`, `:forked-lightning`, `:multiboard-item`,
// `:attack-order`).
// ---------------------------------------------------------------------------

/// FOUNDATION checkpoint 55: `stampede` is a **point** cast whose beasts are presentation. All four
/// `ANst` rows the map casts write `Nst3` 0, so the cast answers true and changes no number (the
/// shape the zero-damage blizzard already has) - `e0FY` carries `A0Q0`, and `A069` is the row
/// `RQF` writes onto a fresh `h0F5` before ordering it at its own point.
#[test]
fn a_stampede_cast_answers_true_and_changes_no_number() {
    use crate::spell::CastKind;
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let point = Value::Handle(vm.alloc(HandleObj::Location(2100.0, 0.0)));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP55);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("e0FY")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e0FY carries A0Q0, a stampede kit");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[dummy.clone(), Value::Str(Arc::from("stampede")), point.clone()]).expect("stampede"),
        Value::Bool(true)
    );
    assert!(host.effects.is_empty(), "a zero-damage stampede lands nothing: {:?}", host.effects);
    // `A069`'s own numbers, read from the map row: `Nst3` 0, `adur` 2.0, `aare` 750.
    let spec = &layer.casts[&type_id("A069")];
    assert_eq!((spec.kind, spec.order.as_str()), (CastKind::Stampede, "stampede"));
    assert_eq!((spec.levels[0].data_a, spec.levels[0].dur, spec.levels[0].area), (0.0, 2.0, 750.0));
    // Under the checkpoint-54 caps the same order keeps the checkpoint-32 refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP54);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e0FY")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e0FY is placed");
    match host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[dummy, Value::Str(Arc::from("stampede")), point]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
        other => panic!("under the checkpoint-54 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 55: `clusterrockets` is a damage **budget per interval** with a first-wave
/// stun. `A0ST` writes `Ncs1` 0 and `adur` 1.0 (a one-second stun and no damage); `A0TZ` writes
/// `Ncs1` 10, `Ncs2` 0.06, `Ncs4` 10 and `Ncs6` 1.0 (ten damage per interval, capped at ten, over a
/// one-second sequence) and `adur` 0, so it stuns nobody. The rocket count `Ncs3` multiplies nothing.
#[test]
fn cluster_rockets_lands_its_first_wave_stun_and_the_interval_budget() {
    use crate::spell::{BuffKind, CastKind};
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let point = Value::Handle(vm.alloc(HandleObj::Location(2100.0, 0.0)));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP55);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("the generic dummy");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A0ST"))]).expect("A0ST"), Value::Bool(true));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[dummy.clone(), Value::Str(Arc::from("clusterrockets")), point.clone()]).expect("rockets"),
        Value::Bool(true)
    );
    // The sample's two lane rows are **air** (`o00I`'s `utar` is `air` alone), and the source states
    // that air victims "can take damage when allowed by `targs` but are not stunned" - so the
    // one-second stun lands on nobody here and `Ncs1` 0 deals nothing.
    assert!(
        !host.effects.iter().any(|e| matches!(e, Effect::Buff { .. }) || matches!(e, Effect::Dot { .. })),
        "an air-only field takes neither the stun nor the damage: {:?}",
        host.effects
    );
    // The same row against the **stage** body (`targ:ground`) lands the stun and still no damage.
    let stage_units = sample_world(layer, "h013", true);
    let (sx, sy) = layer.stage_xy;
    let mut host = world_host(layer, &stage_units, &unit_types, &max_level, &mut rng, Caps::CP55);
    let point = Value::Handle(vm.alloc(HandleObj::Location(sx, sy)));
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(sx), Value::Real(sy), Value::Real(0.0)])
        .expect("the generic dummy");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A0ST"))]).expect("A0ST"), Value::Bool(true));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[dummy, Value::Str(Arc::from("clusterrockets")), point.clone()]).expect("rockets"),
        Value::Bool(true)
    );
    let buffs: Vec<_> = host.effects.iter().filter_map(|e| match e { Effect::Buff { buff, .. } => Some(*buff), _ => None }).collect();
    assert_eq!(buffs.len(), 1, "one stun on the ground body: {:?}", host.effects);
    assert!(matches!(buffs[0].kind, BuffKind::Stun), "{:?}", buffs[0]);
    assert!((buffs[0].until - buffs[0].from - 1.0).abs() < 1e-6, "`adur` 1.0 s: {:?}", buffs[0]);
    assert!(!host.effects.iter().any(|e| matches!(e, Effect::Dot { .. })), "`Ncs1` 0 deals no damage: {:?}", host.effects);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP55);
    let lane_point = Value::Handle(vm.alloc(HandleObj::Location(2100.0, 0.0)));
    // `A0TZ`: ten per interval over a one-second window, no stun.
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("the generic dummy");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A0TZ"))]).expect("A0TZ"), Value::Bool(true));
    host.effects.clear();
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[dummy, Value::Str(Arc::from("clusterrockets")), lane_point]).expect("rockets"),
        Value::Bool(true)
    );
    assert!(!host.effects.iter().any(|e| matches!(e, Effect::Buff { .. })), "`adur` 0 stuns nobody: {:?}", host.effects);
    let dots: Vec<_> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Dot { amount, interval, from, until, damage, .. } => Some((*amount, *interval, *from, *until, *damage)),
            _ => None,
        })
        .collect();
    assert!(!dots.is_empty(), "ten damage per interval on the bodies in 400: {:?}", host.effects);
    // A wave's `Ncs1` 10 * n would overspend the `Ncs4` 10 budget as soon as two bodies are inside,
    // so the engine divides the budget across them ("damage is scaled to this budget"): 10 / n each.
    let count = dots.len();
    let split = 10.0 / count as f32;
    for (amount, interval, from, until, damage) in dots {
        assert!((amount - split).abs() < 1e-6, "`Ncs1` 10 held to the `Ncs4` 10 budget over {count} bodies: {amount}");
        assert!((interval - 0.06).abs() < 1e-6, "`Ncs2` 0.06: {interval}");
        assert!((until - from - 1.0).abs() < 1e-6, "`Ncs6` 1.0: {until} - {from}");
        // Hive 316271's per-base table puts Cluster Rockets under `Force` (17).
        assert_eq!(damage, crate::spell::DAMAGE_TYPE_FORCE);
    }
    assert_eq!(layer.casts[&type_id("A0TZ")].kind, CastKind::ClusterRockets);
}

/// FOUNDATION checkpoint 55: `silence`'s `Nsi1` is a **flag set**, and the map's `A0YU` writes 0 -
/// no channel blocked - with `Nsi3` 0.2 for 3.25 s on the bodies its base `targs1` allows (enemies).
/// So the cast's whole payload is a fifth more movement speed (`engine-external:silence-flags`).
#[test]
fn a_silence_without_flags_gives_its_targets_the_speed_fraction() {
    use crate::spell::{BuffKind, CastKind};
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let point = Value::Handle(vm.alloc(HandleObj::Location(2100.0, 0.0)));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP55);
    // `e0MC` carries `A0YU` beside `A16W`, `Aloc` and `Avul`.
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("e0MC")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("e0MC is a silence kit");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderByIdLoc", &[dummy, Value::Int(order_id("silence")), point]).expect("silence"),
        Value::Bool(true)
    );
    let buffs: Vec<_> = host.effects.iter().filter_map(|e| match e { Effect::Buff { buff, .. } => Some(*buff), _ => None }).collect();
    // Both lane rows stand inside the 600 the row covers, and the base `targs1` names enemies -
    // the two bodies the map's own filter allows.
    assert_eq!(buffs.len(), 2, "both lane rows: {:?}", host.effects);
    match buffs[0].kind {
        BuffKind::Speed { move_speed, attack_speed } => {
            assert!((move_speed - 0.2).abs() < 1e-6, "`Nsi3` 0.2: {move_speed}");
            assert_eq!(attack_speed, 0.0, "`Nsi4` is unwritten on A0YU");
        }
        other => panic!("the silence's own kind: {other:?}"),
    }
    assert!((buffs[0].until - buffs[0].from - 3.25).abs() < 1e-6, "`adur` 3.25: {:?}", buffs[0]);
    let spec = &layer.casts[&type_id("A0YU")];
    assert_eq!((spec.kind, spec.levels[0].data_a, spec.levels[0].move_speed_delta), (CastKind::Silence, 0.0, 0.2));
}

/// FOUNDATION checkpoint 55: a blizzard whose waves **carry damage** - `A03N` writes `Hbz1` 2 waves
/// of `Hbz2` 4,000, `acas` 0.1 apart, capped per wave by `Hbz6` 7,000,000 and 0 on a building
/// (`Hbz4`), over every body in 800 because the base's `targs1` is `_`
/// (`engine-external:blizzard-waves`).
#[test]
fn a_damaging_blizzard_lands_its_waves_at_the_abilitys_cast_time() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let point = Value::Handle(vm.alloc(HandleObj::Location(2100.0, 0.0)));
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP55);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(2100.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("the generic dummy");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A03N"))]).expect("A03N"), Value::Bool(true));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssuePointOrderLoc", &[dummy, Value::Str(Arc::from("blizzard")), point]).expect("blizzard"),
        Value::Bool(true)
    );
    let dots: Vec<_> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Dot { target, amount, interval, from, until, damage, .. } => Some((*target, *amount, *interval, *until, *from, *damage)),
            _ => None,
        })
        .collect();
    assert!(!dots.is_empty(), "two waves of 4,000 on the bodies in 800: {:?}", host.effects);
    for (target, amount, interval, until, from, damage) in dots {
        assert!((amount - 4000.0).abs() < 1e-6, "`Hbz2` 4,000: {amount}");
        assert!((interval - 0.1).abs() < 1e-6, "`acas` 0.1 is the inter-wave interval: {interval}");
        assert!((until - from - 0.2).abs() < 1e-6, "`Hbz1` 2 waves at 0.1 s: {until} - {from}");
        assert_eq!(damage, crate::spell::DAMAGE_TYPE_COLD, "Hive 316271 puts Blizzard under `Cold`");
        assert!(matches!(target, Body::Lane(_)), "the two lane rows are the targets: {target:?}");
    }
    // The army body inside 800 is **invulnerable** (`h013`'s `utyp`), and the base row's `targs1` is
    // `_`, whose `vulnerable` default excludes it - so no army hit is priced and none is dropped.
    assert_eq!(host.dropped_army_hits, 0, "an invulnerable body is not a target of `_`");
}

/// FOUNDATION checkpoint 55: `battleroar` is a **flat** damage increase (`Nbr1`), not a fraction:
/// `A0SL` writes 70,000 for 3.5 s inside 99,999 on the caster's own ground bodies
/// (`tar` `invulnerable,sapper,ground,player`) - the army body, which is the body whose attack this
/// port computes (`engine-external:battle-roar`).
#[test]
fn a_battle_roar_adds_its_flat_damage_to_the_casters_own_bodies() {
    use crate::spell::BuffKind;
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP55);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("the generic dummy");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A0SL"))]).expect("A0SL"), Value::Bool(true));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[dummy, Value::Str(Arc::from("battleroar"))]).expect("battleroar"),
        Value::Bool(true)
    );
    // The row's own `atar` is `invulnerable,sapper,ground,player`: the categorised check requires the
    // **sapper** class (a named word is a required one), and no body the sample presents is a sapper -
    // so nothing the port simulates is targeted here.
    assert!(host.effects.is_empty(), "the map's own filter admits no presented body: {:?}", host.effects);
    // A body the row does name - invulnerable, sapper, ground, the caster's own - takes the flat
    // 70,000. The body is crafted because no army type of the map is a sapper (`h013`'s classes are
    // `giant`, `invulnerable` and `targ:ground`).
    let mut sapper_units = sample_world(layer, "h013", false);
    let mut sapper = sapper_units[1].clone();
    sapper.body = Body::Army(7);
    sapper.key = body_key(Body::Army(7));
    sapper.owner = 0;
    sapper.classes = ["sapper".to_owned(), "invulnerable".to_owned(), "targ:ground".to_owned()].into_iter().collect();
    sapper_units.push(sapper);
    let player = vm.player(0);
    let mut host = world_host(layer, &sapper_units, &unit_types, &max_level, &mut rng, Caps::CP55);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("the generic dummy");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A0SL"))]).expect("A0SL"), Value::Bool(true));
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueImmediateOrder", &[dummy, Value::Str(Arc::from("battleroar"))]).expect("battleroar"),
        Value::Bool(true)
    );
    let buffs: Vec<_> = host.effects.iter().filter_map(|e| match e { Effect::Buff { buff, .. } => Some(*buff), _ => None }).collect();
    assert_eq!(buffs.len(), 1, "the one body the row names: {:?}", host.effects);
    match buffs[0].kind {
        BuffKind::FlatDamage { amount } => assert!((amount - 70_000.0).abs() < 1e-3, "`Nbr1` 70,000 flat: {amount}"),
        other => panic!("the roar's own kind: {other:?}"),
    }
    assert!((buffs[0].until - buffs[0].from - 3.5).abs() < 1e-6, "`adur` 3.5: {:?}", buffs[0]);
}

/// FOUNDATION checkpoint 55: `forkedlightning` is the carrion wave's corridor with a **target
/// count** where its data-B sits: `A086` writes `Ocl1` 1,500, `Ocl2` 4, `Ucs3` 1,700 and `Ucs4`
/// 500, so the wave runs 1,700 from the caster toward the ordered body's point and hits at most four
/// organic bodies once each (`engine-external:forked-lightning`).
#[test]
fn a_forked_wave_hits_each_body_in_its_corridor_once() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let handles = SpellLayer::present(&mut vm, &units);
    let player = vm.player(0);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP55);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player.clone(), Value::Int(type_id("h0F5")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("the generic dummy");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A086"))]).expect("A086"), Value::Bool(true));
    let lane = handles[&lane_key(0, 1)].handle().expect("lane handle");
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy, Value::Str(Arc::from("forkedlightning")), Value::Handle(lane)]).expect("fork"),
        Value::Bool(true)
    );
    let hits: Vec<(Body, f32, i32)> = host
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Damage { target, amount, attack: _, damage } => Some((*target, *amount, i32::from(*damage))),
            _ => None,
        })
        .map(|(b, a, d)| (b, a, d))
        .collect();
    // Both lane rows stand in the widening corridor (the near half-width is the base's 125, the far
    // one `Ucs4` 500 at the 1,700 mark), and `Ocl2` 4 leaves both of them in.
    assert_eq!(hits.len(), 2, "both lane rows: {:?}", host.effects);
    assert_eq!(hits[0].0, Body::Lane(0));
    assert!(hits.len() as f32 <= layer.casts[&type_id("A086")].levels[0].max_targets, "`Ocl2` bounds the count");
    for (_, amount, damage) in &hits {
        assert!((*amount - 1500.0).abs() < 1e-6, "`Ocl1` 1,500: {hits:?}");
        assert_eq!(*damage, crate::spell::DAMAGE_TYPE_LIGHTNING, "Hive 316271's `Lightning` row names Forked Lightning");
    }
    // Under the checkpoint-54 caps the same order keeps the checkpoint-32 refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP54);
    let dummy = host
        .native(&mut ex, &mut vm, "CreateUnit", &[player, Value::Int(type_id("h0F5")), Value::Real(2000.0), Value::Real(0.0), Value::Real(0.0)])
        .expect("the generic dummy");
    assert_eq!(host.native(&mut ex, &mut vm, "UnitAddAbility", &[dummy.clone(), Value::Int(type_id("A086"))]).expect("A086"), Value::Bool(true));
    match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[dummy, Value::Str(Arc::from("forkedlightning")), Value::Handle(lane)]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("does not model"), "{why}"),
        other => panic!("under the checkpoint-54 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 55: `MultiboardGetItem` is a **view**, not a number - a new handle per
/// call over a cell that lives on the board (common.j :23455: \"Acquires and returns a new handle
/// for the multiboard cell\", \"The handle is different even if you retrieve the same cell\") - and
/// the family's writes and reads are presentation, so `h040`'s own timer machine runs to its end
/// (`engine-external:multiboard-item`).
#[test]
fn a_multiboard_item_is_a_new_view_handle_per_call() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", false);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    SpellLayer::present(&mut vm, &units);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP55);
    let board = Value::Handle(vm.alloc(HandleObj::Opaque("multiboard".to_owned())));
    let first = host.native(&mut ex, &mut vm, "MultiboardGetItem", &[board.clone(), Value::Int(1), Value::Int(2)]).expect("get");
    let second = host.native(&mut ex, &mut vm, "MultiboardGetItem", &[board.clone(), Value::Int(1), Value::Int(2)]).expect("get");
    assert!(first.handle().is_some() && second.handle().is_some());
    assert_ne!(first.handle(), second.handle(), "a new handle per call, even for the same cell");
    assert_eq!(host.native(&mut ex, &mut vm, "MultiboardSetItemValue", &[first.clone(), Value::Str(Arc::from("x"))]).expect("set"), Value::Null);
    assert_eq!(host.native(&mut ex, &mut vm, "MultiboardReleaseItem", &[first]).expect("release"), Value::Null);
    assert!(host.effects.is_empty(), "a view changes no body and no number: {:?}", host.effects);
    // Under the checkpoint-54 caps the read keeps the bare-name refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP54);
    match host.native(&mut ex, &mut vm, "MultiboardGetItem", &[board, Value::Int(0), Value::Int(0)]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("MultiboardGetItem"), "{why}"),
        other => panic!("under the checkpoint-54 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 55: `IssueTargetOrder(body,"attack",target)` on a **world body** carries the
/// explicit `goalentity` the engine keeps while it is legal (`engine-external:attack-order`). The
/// order becomes the body's current order with that target; no number moves, because the port's army
/// attacks its lane target on its own tick.
#[test]
fn an_attack_order_to_a_world_body_keeps_its_target() {
    let layer = layer_for_tests();
    let units = sample_world(layer, "h013", true);
    let unit_types = layer.unit_types();
    let max_level = layer.body_ability_levels.clone();
    let mut rng = || 0.5;
    let mut vm = VmState::new(&Program::parse(&[("t.j", "")]).expect("program"));
    let mut ex = Exec { prog: &layer.prog };
    let handles = SpellLayer::present(&mut vm, &units);
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP55);
    let army = handles[&body_key(Body::Army(1))].clone();
    let stage = handles[&body_key(Body::Stage)].clone();
    assert_eq!(
        host.native(&mut ex, &mut vm, "IssueTargetOrderById", &[army.clone(), Value::Int(order_id("attack")), stage.clone()]).expect("attack"),
        Value::Bool(true)
    );
    match host.effects.as_slice() {
        [Effect::Order { target, id, goal, .. }] => {
            assert_eq!((*target, *id), (Body::Army(1), order_id("attack")));
            assert_eq!(*goal, Some(Body::Stage), "the explicit goalentity");
        }
        other => panic!("one order, its target beside it: {other:?}"),
    }
    assert_eq!(vm.unit(&army).and_then(|u| u.order_target), Some(body_key(Body::Stage)));
    // Under the checkpoint-54 caps the order keeps its refusal.
    let mut host = world_host(layer, &units, &unit_types, &max_level, &mut rng, Caps::CP54);
    match host.native(&mut ex, &mut vm, "IssueTargetOrder", &[army, Value::Str(Arc::from("attack")), stage]) {
        Err(VmError::Unsupported(why)) => assert!(why.contains("to a world unit"), "{why}"),
        other => panic!("under the checkpoint-54 caps: {other:?}"),
    }
}

/// FOUNDATION checkpoint 55: the two buff readers the new payloads land on - a signed speed fraction
/// (`ANsi`'s `Nsi3`) and a flat damage amount (`ANbr`'s `Nbr1`). Distinct ids add, and a positive
/// fraction is a speedup, so it composes with the slows instead of cancelling them.
#[test]
fn the_speed_fraction_and_the_flat_damage_are_read_beside_the_slows() {
    use crate::spell::BuffKind;
    let layer = layer_for_tests();
    let mut state = crate::episode::EpisodeState::new(crate::episode::EpisodeConfig::default());
    let key = crate::spell::body_key(Body::Army(1));
    let buff = |kind, _id: i32| crate::spell::Buff { kind, level: 1, from: 0.0, until: 10.0 };
    state.spell_buffs.entry(key).or_default().insert(type_id("B05L"), buff(BuffKind::Speed { move_speed: 0.2, attack_speed: 0.0 }, 0));
    state.spell_buffs.entry(key).or_default().insert(type_id("B062"), buff(BuffKind::FlatDamage { amount: 70_000.0 }, 0));
    state.spell_buffs.entry(key).or_default().insert(type_id("Bslo"), buff(BuffKind::Slow { move_speed: 0.5, attack_speed: 0.0 }, 0));
    assert!((state.spell_speed_delta(key, 5.0) - 0.2).abs() < 1e-6);
    assert!((state.spell_flat_damage(key, 5.0) - 70_000.0).abs() < 1e-3);
    assert!((state.spell_move_slow(key, 5.0) - 0.5).abs() < 1e-6, "the slow is its own reader");
    assert_eq!(state.spell_speed_delta(key, 11.0), 0.0, "past the buff's window");
    assert_eq!(state.spell_flat_damage(key, 11.0), 0.0);
    let _ = layer;
}

/// Regression test for the 5-10 minute YDWE/EPTS `Lr` listener-chain explosion (`update 11` &
/// `update 16`, e.g. `slot=52, seed=2253`): `pfF` (`:86498`) schedules `yaF` (`:78381`) on a `0.0s`
/// timer at the end of `main` to append the epilogue action `yBF` (`:77898`) to all 358 YDWE
/// triggers in `AX[0..WX]`. Without `yBF`, `KBF`'s saved outer instance frame `tX[as]` was never
/// popped back to `as = 0`, causing two alternating `h09X` army units attacking faster than `1.0s`
/// to endlessly re-enter `inst = 4` (`GX[4] == 0`), reset `Fg[4]` (`1.0s` expiry), and leak a new
/// `HbF` node into `Lr[0, stage_handle_id]` on every swing (`bDt`'s `O(K^2)` loop).
#[test]
fn ydwe_triggers_have_ybf_epilogue_and_alternating_h09x_attacks_do_not_leak_lr_nodes() {
    let layer = layer_for_tests();
    assert_eq!(layer.init.global(&layer.prog, "CX"), Some(Value::Bool(true)));
    assert_eq!(layer.init.global(&layer.prog, "WX"), Some(Value::Int(0)));
    let sf_h = layer
        .init
        .global(&layer.prog, "sF")
        .and_then(|v| v.handle())
        .expect("sF trigger handle");
    let Some(HandleObj::Trigger(sf_tr)) = layer.init.handles.get(sf_h as usize) else {
        panic!("sF must be a trigger");
    };
    let action_names: Vec<&str> = sf_tr
        .actions
        .iter()
        .map(|&f| layer.prog.funcs[f as usize].name.as_str())
        .collect();
    assert_eq!(action_names, vec!["KBF", "IHt", "yBF"]);

    let mut vm = (*layer.init).clone();
    let base = sample_world(layer, "h09X", true);
    let mut att2 = base[0].clone();
    att2.body = Body::Army(2);
    att2.key = body_key(Body::Army(2));
    // Give both `h09X` units full mana so `oHt`'s mana/cooldown checks exercise `sF -> IHt`.
    let mut units_a = vec![base[0].clone(), att2.clone()];
    units_a[0].mana = Some((500.0, 500.0));
    units_a[1].mana = Some((500.0, 500.0));
    units_a.extend_from_slice(&base[1..]);
    let mut units_b = vec![units_a[1].clone(), units_a[0].clone()];
    units_b.extend_from_slice(&base[1..]);

    let max_level = layer.body_ability_levels.clone();
    let mut oi = 123_456i32;
    let mut rng = || 0.01;
    let spawn = layer.run_stage_spawn(layer.caps, &mut vm, &units_a, &max_level, 0, &mut oi, 0.0, &mut rng);
    assert!(spawn.unsupported.is_none() && spawn.error.is_none(), "{spawn:?}");
    let stage_h = vm.host_units[&stage_body_key(0)];
    let stage_hid = crate::jass_vm::HANDLE_BASE + stage_h as i32;
    let lr_h = vm.global(&layer.prog, "Lr").and_then(|v| v.handle()).expect("Lr");

    let count_lr_chain = |vm: &VmState| -> usize {
        let mut cur = vm.tables.get(&(lr_h, 0, stage_hid)).map(Value::int).unwrap_or(0);
        let mut n = 0usize;
        while cur != 0 && n < 200 {
            cur = vm.global_elem(&layer.prog, "Zr", cur).map(|v| v.int()).unwrap_or(0);
            n += 1;
        }
        n
    };

    let mut now = 0.2f64;
    let mut peak_chain = 0usize;
    for step in 0..40 {
        let world = if step % 2 == 0 { &units_a } else { &units_b };
        let _ = layer.run_timers(&mut vm, world, now, &max_level, &mut oi, &mut rng);
        let d = layer.on_attack(&mut vm, world, Body::Stage, &max_level, &mut oi, now, &mut rng);
        assert!(d.unsupported.is_none() && d.error.is_none(), "{d:?}");
        assert_eq!(
            vm.global(&layer.prog, "as"),
            Some(Value::Int(0)),
            "yBF epilogue must restore `as` to 0 after every top-level trigger"
        );
        let attacker_h = vm.host_units[&world[0].key];
        let ctx = EventCtx {
            trigger_unit: Some(stage_h),
            damage: 100.0,
            damage_source: Some(attacker_h),
            ..Default::default()
        };
        let ev = layer.on_unit_event(
            layer.caps,
            &mut vm,
            world,
            &max_level,
            stage_h,
            layer.damaged,
            ctx,
            &mut oi,
            now,
            &mut rng,
        );
        assert!(ev.unsupported.is_none() && ev.error.is_none(), "{ev:?}");
        peak_chain = peak_chain.max(count_lr_chain(&mut vm));
        now += 0.2;
    }
    assert!(
        peak_chain <= 4,
        "alternating h09X attacks must never accumulate unbounded Lr nodes: peak_chain={peak_chain}"
    );
}

/// If a YDWE spell-instance timer `Fg[edf]` ever hits an unmodelled native and is disarmed by
/// `run_timers_with`, `KaF(edf)` cleans up any `Lr`/`KX` listeners registered by that instance so
/// orphaned nodes cannot remain in `Lr`.
#[test]
fn rolled_back_ydwe_instance_timer_cleans_up_its_lr_listener_via_kaf() {
    let layer = layer_for_tests();
    let mut vm = (*layer.init).clone();
    let mut units = sample_world(layer, "h09X", true);
    units[0].mana = Some((500.0, 500.0));
    let max_level = layer.body_ability_levels.clone();
    let mut oi = 77_777i32;
    let mut rng = || 0.01;
    let _ = layer.run_stage_spawn(layer.caps, &mut vm, &units, &max_level, 0, &mut oi, 0.0, &mut rng);
    let stage_h = vm.host_units[&stage_body_key(0)];
    let stage_hid = crate::jass_vm::HANDLE_BASE + stage_h as i32;
    let lr_h = vm.global(&layer.prog, "Lr").and_then(|v| v.handle()).expect("Lr");

    let d = layer.on_attack(&mut vm, &units, Body::Stage, &max_level, &mut oi, 1.0, &mut rng);
    assert!(d.unsupported.is_none() && d.error.is_none(), "{d:?}");
    assert_ne!(
        vm.tables.get(&(lr_h, 0, stage_hid)).map(Value::int).unwrap_or(0),
        0,
        "IHt must register an HbF listener on the stage"
    );

    // Locate the armed instance timer `Fg[edf]` and point its callback to `a8F` (which calls the
    // unmodelled UI native `GetPlayerSlotState`) to force a timer rollback at `t = 2.5s`.
    let bs = vm.global(&layer.prog, "BS").and_then(|v| v.handle()).expect("BS");
    let inst_timer = vm
        .armed
        .iter()
        .copied()
        .find(|&t| {
            let edf = vm
                .tables
                .get(&(bs, 0, crate::jass_vm::HANDLE_BASE + t as i32))
                .map(Value::int)
                .unwrap_or(0);
            edf > 0 && vm.global_elem(&layer.prog, "Fg", edf) == Some(Value::Handle(t))
        })
        .expect("armed YDWE instance timer Fg[edf]");
    let cam_fn = layer
        .prog
        .func("CameraResetSmoothingFactorBJ")
        .expect("CameraResetSmoothingFactorBJ");
    if let Some(HandleObj::Timer(tm)) = vm.handles.get_mut(inst_timer as usize) {
        tm.func = Some(cam_fn);
    }

    let td = layer.run_timers(&mut vm, &units, 2.5, &max_level, &mut oi, &mut rng);
    assert!(
        td.rolled_back.iter().any(|n| n == "CameraSetSmoothingFactor"),
        "expected timer rollback on CameraSetSmoothingFactor, got {:?}",
        td.rolled_back
    );
    assert!(!vm.armed.contains(&inst_timer), "failed timer must be disarmed");
    assert_eq!(
        vm.tables.get(&(lr_h, 0, stage_hid)).map(Value::int).unwrap_or(0),
        0,
        "KaF cleanup must unlink the orphaned HbF listener from Lr"
    );
}
